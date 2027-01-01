// SPDX-License-Identifier: AGPL-3.0-or-later
//! The open API of spezado: HTTP and JSON on the device itself, described in OpenAPI, for the web app and the apps.
//! Resources are read, workflows and commands written; Server-Sent Events say when something changed. A device pairs
//! once with a code `spezado serve` shows and gets a token of its own, which can be revoked; tokens are stored as
//! their hash. Like every interface, it works through the workspace of `spezado-service` only.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use kernoid_codec::hex;
use kernoid_crypt::secret;
pub use kernoid_runtime::serve::shutdown_signal;
use kernoid_runtime::serve::{
    forwarded,
    gate::{self, Bodies, Gate},
    listener,
};
use serde::{Deserialize, Serialize};
use spezado_core::CommandError;
use spezado_service::{AppError, Workspace, new_id, today};
use tokio::sync::broadcast;
use tokio_rustls::TlsAcceptor;

mod assets;
pub mod dto;
mod filings;
mod invoices;
mod payroll;
mod records;
mod routes;
mod server;
mod sync;
mod tls;

pub use routes::ApiDoc;
pub use server::{Settings, serve_people};

/// The description of the API in OpenAPI, as pretty JSON – what `api/openapi.json` holds.
pub fn utoipa_openapi() -> String {
    use utoipa::OpenApi;
    ApiDoc::openapi().to_pretty_json().expect("the description in JSON")
}

/// Why the server could not run.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    /// The network or the runtime.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// What a server is told does not go.
    #[error("{0}")]
    Settings(String),
    /// Files of others would be read where the server runs, and one made for it could take it down.
    #[error("the program has to call spezado_service::work_apart() first in main")]
    NotApart,
}

/// Whether receipts are read in processes of their own: a server does not start otherwise.
fn apart() -> Result<(), ServeError> {
    if spezado_service::works_apart() { Ok(()) } else { Err(ServeError::NotApart) }
}

/// An answer that went wrong: a status and what to say.
#[derive(Debug)]
pub struct ApiError(StatusCode, String);

impl ApiError {
    /// A request that cannot be served as asked.
    pub fn bad(message: impl Into<String>) -> Self {
        ApiError(StatusCode::BAD_REQUEST, message.into())
    }

    fn not_found(message: impl Into<String>) -> Self {
        ApiError(StatusCode::NOT_FOUND, message.into())
    }

    fn unauthorised() -> Self {
        ApiError(StatusCode::UNAUTHORIZED, "pair this device first: POST /api/v1/pair".into())
    }
}

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        let status = match &error {
            AppError::UnknownBooks(_)
            | AppError::UnknownReport(_)
            | AppError::NoRules(_)
            | AppError::UnknownPerson(_) => StatusCode::NOT_FOUND,
            AppError::Command(CommandError::NotFounded) => StatusCode::NOT_FOUND,
            AppError::Store(_) | AppError::Write { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            AppError::FinTsNotRegistered | AppError::FinTsNotBuilt => StatusCode::NOT_IMPLEMENTED,
            AppError::Unconfirmed(_) => StatusCode::CONFLICT,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        ApiError(status, error.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(dto::Problem { error: self.1 })).into_response()
    }
}

/// A device paired with the API, as stored in the workspace.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DeviceRecord {
    id: String,
    name: String,
    hash: String,
    paired: String,
}

/// Where the paired devices are kept in the workspace.
const DEVICES: &str = "api-devices";

/// The largest file taken: invoices, photos, statements.
const MAX_FILE: usize = 32 * 1024 * 1024;

/// How long a pairing code is valid.
const PAIRING: Duration = Duration::from_secs(15 * 60);

/// The state of the server: the workspace, the code to pair with, and the stream of changes.
#[derive(Debug, Clone)]
pub struct Api {
    workspace: Arc<Mutex<Workspace>>,
    pairing: Arc<Mutex<Option<(String, Instant)>>>,
    changes: broadcast::Sender<dto::Change>,
    pending: Arc<Mutex<records::Pending>>,
    /// How people sign in, on a server; else devices pair.
    sign_in: Option<Arc<server::SignIn>>,
}

/// The hash a token is stored and found by.
fn hash(token: &str) -> String {
    hex::encode(secret::lookup_hash(token))
}

/// No randomness, no secrets.
fn no_randomness(error: secret::NoRandomness) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

impl Api {
    /// The API on a workspace.
    pub fn new(mut workspace: Workspace) -> Self {
        // A receipt is waited for without the workspace, which the others need meanwhile (`records::read_document`).
        workspace.receipt_patience(Duration::ZERO);
        let (changes, _) = broadcast::channel(64);
        Api {
            workspace: Arc::new(Mutex::new(workspace)),
            pairing: Arc::new(Mutex::new(None)),
            changes,
            pending: Arc::new(Mutex::new(Default::default())),
            sign_in: None,
        }
    }

    /// The API on the workspace of a server, for people who sign in.
    pub(crate) fn for_people(workspace: Workspace, sign_in: server::SignIn) -> Self {
        Api { sign_in: Some(Arc::new(sign_in)), ..Api::new(workspace) }
    }

    /// A new code to pair a device with, valid for a quarter of an hour; the one before stops being valid.
    pub fn pairing_code(&self) -> String {
        let code = secret::code(b"0123456789abcdef", 10).expect("the operating system's randomness");
        self.set_pairing_code(&code);
        code
    }

    /// A code to pair a device with, as given – by an app that starts spezado and pairs itself; valid like one made
    /// up, and the one before stops being valid.
    pub fn set_pairing_code(&self, code: &str) {
        *self.pairing.lock().expect("the pairing code") = Some((code.to_owned(), Instant::now() + PAIRING));
    }

    /// Runs `work` on the workspace, away from the server's threads – for the person who asks, on a server.
    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Workspace) -> Result<T, ApiError> + Send + 'static,
    ) -> Result<T, ApiError> {
        let workspace = self.workspace.clone();
        let who = server::WHO.try_with(Clone::clone).ok();
        tokio::task::spawn_blocking(move || {
            let mut workspace = workspace.lock().map_err(|_| ApiError::bad("the workspace failed earlier"))?;
            workspace.act_for(who);
            let done = work(&mut workspace);
            workspace.act_for(None);
            done
        })
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
    }

    /// Says that a set of books changed.
    fn changed(&self, books: &str) {
        let _ = self.changes.send(dto::Change { books: books.to_owned() });
    }

    fn devices(workspace: &Workspace) -> Result<Vec<DeviceRecord>, ApiError> {
        let stored = workspace.workspace_setting(DEVICES)?.unwrap_or_else(|| "[]".into());
        serde_json::from_str(&stored).map_err(|e| ApiError::bad(e.to_string()))
    }

    fn store_devices(workspace: &Workspace, devices: &[DeviceRecord]) -> Result<(), ApiError> {
        let json = serde_json::to_string(devices).map_err(|e| ApiError::bad(e.to_string()))?;
        Ok(workspace.set_workspace_setting(DEVICES, &json)?)
    }

    /// Exchanges the pairing code for a token of a new device; the code is used up.
    async fn pair(&self, request: dto::PairRequest) -> Result<dto::Paired, ApiError> {
        if self.sign_in.is_some() {
            return Err(ApiError(StatusCode::FORBIDDEN, "people sign in at this server, devices do not pair".into()));
        }
        {
            let mut pairing = self.pairing.lock().expect("the pairing code");
            match pairing.as_ref() {
                Some((code, until))
                    if secret::eq(code.to_lowercase().as_bytes(), request.code.trim().to_lowercase().as_bytes())
                        && Instant::now() < *until =>
                {
                    *pairing = None;
                }
                _ => return Err(ApiError(StatusCode::FORBIDDEN, "the code is not valid".into())),
            }
        }
        let token = secret::token().map_err(no_randomness)?;
        let device = DeviceRecord {
            id: new_id::<librotenado::DocumentId>().to_string(),
            name: request.name.trim().chars().take(80).collect(),
            hash: hash(&token),
            paired: today().to_string(),
        };
        let id = device.id.clone();
        self.run(move |workspace| {
            let mut devices = Api::devices(workspace)?;
            devices.push(device);
            Api::store_devices(workspace, &devices)
        })
        .await?;
        Ok(dto::Paired { token, device: id })
    }

    /// Whether a token is one of a paired device.
    async fn authorised(&self, token: String) -> bool {
        let hash = hash(&token);
        self.run(move |workspace| Ok(Api::devices(workspace)?.iter().any(|d| d.hash == hash))).await.unwrap_or(false)
    }
}

/// Lets through only requests with the token of a paired device – as `Authorization: Bearer`, or, for the stream of
/// events a browser opens without headers, as the query `token`; on a server, only those of people signed in.
async fn authorise(State(api): State<Api>, headers: HeaderMap, request: Request, next: Next) -> Response {
    if let Some(sign_in) = api.sign_in.clone() {
        return server::authorise(api, sign_in, request, next).await;
    }
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::to_owned);
    let query = request
        .uri()
        .query()
        .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("token=")).map(str::to_owned));
    let path = request.uri().path().to_owned();
    let token = bearer.or(if path.ends_with("/events") { query } else { None });
    match token {
        Some(token) if api.authorised(token.clone()).await => next.run(request).await,
        _ => ApiError::unauthorised().into_response(),
    }
}

/// The web app, built by `pnpm build` in `web/` and embedded into this crate; a build without it serves the API alone.
static WEB: kernoid_embed::Folder = kernoid_embed::folder!("web");

/// The licences of what others made and is in the web app; none in a build without it.
pub fn web_licenses() -> Option<&'static str> {
    WEB.get("licenses.txt").and_then(|file| std::str::from_utf8(file.data()).ok())
}

/// What the web app may load: itself only – no script, style, font or connection elsewhere, no frames.
const POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
font-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

/// A file of the web app; any other path is the app itself, which routes by the address.
async fn web_app(uri: axum::http::Uri, headers: axum::http::HeaderMap) -> Response {
    kernoid_embed::Web::new(&WEB, POLICY).not_built(NO_WEB_APP).answer(uri.path(), &headers)
}

/// The page shown where the web app is not built into the binary.
const NO_WEB_APP: &str = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>spezado</title>\
<body style=\"font-family:system-ui;max-width:40rem;margin:4rem auto;padding:0 1rem\"><h1>spezado</h1>\
<p>The API runs at <code>/api/v1</code>, described at <code>/api/v1/openapi.json</code>. This build has no web app.</p>";

/// The router: the API under `/api/v1`, and the web app around it.
pub fn router(api: Api) -> Router {
    let open = routes::open();
    let protected = routes::protected()
        .merge(records::routes())
        .merge(assets::routes())
        .merge(payroll::routes())
        .merge(invoices::routes())
        .merge(sync::routes())
        .merge(filings::routes())
        .merge(server::routes())
        .layer(axum::extract::DefaultBodyLimit::max(MAX_FILE))
        .route_layer(middleware::from_fn_with_state(api.clone(), authorise));
    let signing_in = server::signing_in(&api);
    Router::new()
        .nest("/api/v1", open.merge(protected).fallback(|| async { ApiError::not_found("no such route of the API") }))
        .fallback(web_app)
        .with_state(api)
        .merge(signing_in)
}

/// Where `serve` listens and what it tells: the address to open, the pairing code, and – with TLS – the fingerprint
/// of the certificate.
#[derive(Debug, Clone)]
pub struct Serving {
    /// The address to open, with the pairing code: `http://127.0.0.1:8048/#pair=…`, or with TLS
    /// `https://host:8443/#pair=…&fingerprint=sha256:…`.
    pub link: String,
    /// The pairing code.
    pub code: String,
    /// The fingerprint of the certificate, with TLS.
    pub fingerprint: Option<String>,
    /// Makes new pairing codes while the server runs.
    pub pairing: Pairing,
}

/// Makes new pairing codes for a running server – for a menu that pairs one more device.
#[derive(Debug, Clone)]
pub struct Pairing(Api);

impl Pairing {
    /// A new code, valid for a quarter of an hour; the one before stops being valid.
    pub fn new_code(&self) -> String {
        self.0.pairing_code()
    }
}

/// How long open requests may still take once the server is told to stop.
const GRACE: Duration = Duration::from_secs(5);

/// Bounds what one address of the network may ask: a code to pair with cannot be guessed, nor the memory filled.
fn gated(app: Router, known: forwarded::Listener) -> Router {
    let bodies = Bodies { most: MAX_FILE, memory: 8 * MAX_FILE, timeout: Duration::from_secs(5 * 60) };
    app.layer(middleware::from_fn_with_state(Arc::new(Gate::new(20, 200, bodies)), gate::layer))
        .layer(middleware::from_fn_with_state(known, forwarded::layer))
}

/// Serves the API and the web app for a workspace at `listen` until interrupted. On the device itself (a loopback
/// address) it speaks HTTP; to other devices only TLS, with a certificate of the workspace's own made for `host` –
/// the name other devices reach this one by. The pairing code is `pairing` when given, else made up. `ready` is told
/// what to show; the server stops gracefully when what `stop` makes completes – Ctrl-C on the command line, with
/// [`shutdown_signal`]. `stop` is called in the server's runtime, before `ready`. The program has to call
/// [`spezado_service::work_apart`] first in its `main`.
pub fn serve<S: Future<Output = ()> + Send + 'static>(
    workspace: Workspace,
    listen: SocketAddr,
    host: &str,
    pairing: Option<String>,
    ready: impl FnOnce(&Serving),
    stop: impl FnOnce() -> S,
) -> Result<(), ServeError> {
    apart()?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let tls = if listen.ip().is_loopback() { None } else { Some(tls::configuration(&workspace, host)?) };
    runtime.block_on(async move {
        let stop = stop();
        let api = Api::new(workspace);
        let code = match pairing {
            Some(code) => {
                api.set_pairing_code(&code);
                code
            }
            None => api.pairing_code(),
        };
        tokio::spawn(sync::every_minute(api.clone()));
        tokio::spawn(records::read_receipts(api.clone()));
        let listener = tokio::net::TcpListener::bind(listen).await?;
        let address = listener.local_addr()?;
        let mut app = router(api.clone());
        if tls.is_some() {
            let known = forwarded::Listener { trusted_proxies: vec![], headers: Default::default(), tls: true };
            app = gated(app, known);
        }
        let (acceptor, fingerprint) = tls.map(|(config, fingerprint)| (TlsAcceptor::from(config), fingerprint)).unzip();
        let link = match &fingerprint {
            None => format!("http://{address}/#pair={code}"),
            Some(fingerprint) => format!("https://{host}:{}/#pair={code}&fingerprint={fingerprint}", address.port()),
        };
        ready(&Serving { link, code, fingerprint, pairing: Pairing(api) });
        listener::serve(listener, acceptor, app, stop, GRACE).await?;
        Ok(())
    })
}

#[cfg(test)]
mod server_tests;
#[cfg(test)]
mod tests;
