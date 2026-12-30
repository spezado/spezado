// SPDX-License-Identifier: AGPL-3.0-or-later
//! Serving people instead of devices (`docs/server.md`): they sign in at an OpenID provider – a kernoid, or any other –
//! and see the books somebody let them into. What a request may do is decided in one place, [`allowed`], by the route it
//! matched; a route not named there is closed on a server.

use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{FromRequestParts, MatchedPath, Path as InPath, RawPathParams, Request, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{delete, get},
};
use kernoid_auth::{relying, relying::RelyingParty, sessions::MemorySessions, web::Auth};
use kernoid_runtime::{
    ForwardedHeaders, Secret, Tls,
    net::IpNet,
    serve::{certificates::FileCertificates, forwarded, https, listener},
};
use serde::Deserialize;
use spezado_service::{Author, Rights, ServerPerson, Workspace};
use tokio::sync::watch;
use tokio_rustls::TlsAcceptor;

use crate::{Api, ApiError, GRACE, ServeError, dto, gated, records, router, sync};

/// The prefix of the variables that override what the file says: `SPEZADO__PROVIDER__CLIENT_SECRET`.
const PREFIX: &str = "SPEZADO__";
/// Connections at once, in all and of one address.
const CONNECTIONS: (usize, usize) = (1000, 100);

tokio::task_local! {
    /// The person a request comes from, while it is answered.
    pub(crate) static WHO: Author;
}

/// What a server is told: a file in TOML.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Where people reach the server: `https://books.example.org`.
    pub public_url: String,
    /// The address to listen on.
    #[serde(default = "here")]
    pub listen: SocketAddr,
    /// The certificate and its key, unless a proxy has them.
    pub tls: Option<Tls>,
    /// The proxies whose headers about who asks are believed.
    #[serde(default)]
    pub trusted_proxies: Vec<IpNet>,
    /// The headers those proxies set.
    #[serde(default)]
    pub forwarded_headers: ForwardedHeaders,
    /// Where people sign in.
    pub provider: Provider,
}

fn here() -> SocketAddr {
    (Ipv4Addr::LOCALHOST, 8048).into()
}

/// The OpenID provider people sign in at.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    /// Its address, as it names itself: `https://id.example.org`.
    pub issuer: String,
    /// The server's application there. It sends people back to `<public_url>/auth/callback` and tells of a logout at
    /// `<public_url>/auth/backchannel-logout`.
    pub client_id: String,
    /// The application's secret.
    pub client_secret: Option<Secret>,
    /// What is asked for beside `openid`; the name, the address and kernoid's roles if not said.
    pub scopes: Option<Vec<String>>,
    /// The claim with the roles, at another provider than kernoid.
    pub roles_claim: Option<String>,
    /// The role that lets people in.
    pub role: Option<String>,
    /// Lets in everyone who can sign in there.
    #[serde(default)]
    pub everyone: bool,
    /// The provider may be at a private address, and without TLS.
    #[serde(default)]
    pub allow_private: bool,
}

fn refused(why: impl std::fmt::Display) -> ServeError {
    ServeError::Settings(why.to_string())
}

impl Settings {
    /// Reads the file, and the environment over it.
    pub fn load(path: &Path) -> Result<Self, ServeError> {
        Self::read(&kernoid_runtime::text_of(Some(path)).map_err(refused)?, std::env::vars())
    }

    /// Reads settings in TOML with variables over them.
    pub fn read(toml: &str, env: impl IntoIterator<Item = (String, String)>) -> Result<Self, ServeError> {
        let mut settings: Settings = kernoid_runtime::read(toml, env, PREFIX).map_err(refused)?;
        settings.public_url = settings.public_url.trim_end_matches('/').to_owned();
        let url = &settings.public_url;
        let host = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or_default();
        if host.is_empty() || host.contains(['/', '?', '#', '@', ' ']) {
            return Err(refused("public_url is scheme and host, like https://books.example.org"));
        }
        let private = settings.tls.is_some() || !settings.trusted_proxies.is_empty();
        if !private && !settings.listen.ip().is_loopback() {
            return Err(refused(
                "people sign in here, so it takes TLS: set [tls], or name the proxy that has it in trusted_proxies – or \
                 listen on 127.0.0.1 only, to try it out",
            ));
        }
        if private && !url.starts_with("https://") {
            return Err(refused("public_url begins with https://, since the server is reached over TLS"));
        }
        if settings.provider.role.is_some() == settings.provider.everyone {
            return Err(refused(
                "who may come in? provider.role names the role that lets people in, or provider.everyone = true lets in \
                 whoever can sign in there",
            ));
        }
        Ok(settings)
    }

    fn relying(&self) -> relying::Settings {
        let Provider { issuer, client_id, client_secret, scopes, roles_claim, allow_private, .. } =
            self.provider.clone();
        relying::Settings {
            issuer,
            client_id,
            client_secret: client_secret.map(|secret| secret.expose().to_owned()),
            redirect_uri: format!("{}/auth/callback", self.public_url),
            scopes: scopes
                .unwrap_or_else(|| ["profile", "email", relying::KERNOID_ROLES_SCOPE].map(str::to_owned).to_vec()),
            roles_claim,
            allow_private,
            trust_proxy: false,
        }
    }
}

/// How people come in.
#[derive(Debug, Clone)]
pub(crate) struct SignIn {
    auth: Auth,
    role: Option<String>,
}

impl SignIn {
    pub(crate) fn new(settings: &Settings) -> Result<Self, ServeError> {
        let relying = RelyingParty::new(settings.relying()).map_err(refused)?;
        // In memory: a restart of the server signs everybody out, and the provider in again.
        let auth =
            Auth::new(relying, Arc::new(MemorySessions::new())).with_after_logout(format!("{}/", settings.public_url));
        Ok(SignIn { auth, role: settings.provider.role.clone() })
    }

    /// Who sent a request; else the finished answer.
    #[allow(clippy::result_large_err, reason = "the error is the finished answer, built once on the error path")]
    async fn who(&self, api: &Api, method: &Method, headers: &HeaderMap) -> Result<ServerPerson, Response> {
        let principal = self.auth.principal(method, headers).await?;
        if self.role.as_ref().is_some_and(|role| !principal.has_role(role)) {
            let why = "this account may not use spezado here: its administrator gives it the role";
            return Err(ApiError(StatusCode::FORBIDDEN, why.into()).into_response());
        }
        let seen = api.run(move |workspace| {
            Ok(workspace.person_seen(&principal.subject, principal.name.as_deref(), principal.email.as_deref())?)
        });
        seen.await.map_err(IntoResponse::into_response)
    }
}

/// What a route asks of whoever is signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asks {
    /// Nothing more; what it answers is only theirs.
    SignedIn,
    /// Rights in the books it names.
    Books(Rights),
    /// It is the operator's, on the command line of the server.
    Closed,
}

/// What a route, as the router has it, asks for.
fn asks(method: &Method, route: &str) -> Asks {
    let reads = matches!(*method, Method::GET | Method::HEAD);
    let route = route.strip_prefix("/api/v1").unwrap_or(route);
    let Some(rest) = route.strip_prefix("/books/{books}") else {
        return match route {
            "/regions" | "/events" if reads => Asks::SignedIn,
            "/books" => Asks::SignedIn,
            "/adapters/{country}" if reads => Asks::SignedIn,
            _ => Asks::Closed,
        };
    };
    match rest.split('/').nth(1).unwrap_or_default() {
        // Which relays the server speaks to is its operator's to say.
        "sync" => Asks::Closed,
        "people" => Asks::Books(Rights::Manage),
        _ if reads => Asks::Books(Rights::Read),
        // What goes to an authority, and what opens a closed period.
        "filings" if rest.ends_with("/submit") => Asks::Books(Rights::Manage),
        "reopenings" => Asks::Books(Rights::Manage),
        _ => Asks::Books(Rights::Write),
    }
}

/// Lets a request of someone signed in through, if they may do what it asks for.
pub(crate) async fn authorise(api: Api, sign_in: Arc<SignIn>, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    let person = match sign_in.who(&api, &parts.method, &parts.headers).await {
        Ok(person) => person,
        Err(answer) => return answer,
    };
    let route = parts.extensions.get::<MatchedPath>().map(|route| route.as_str().to_owned()).unwrap_or_default();
    match asks(&parts.method, &route) {
        Asks::SignedIn => {}
        Asks::Closed => {
            let why = "on a server this is done on its command line, by whoever runs it";
            return ApiError(StatusCode::FORBIDDEN, why.into()).into_response();
        }
        Asks::Books(least) => {
            let params = RawPathParams::from_request_parts(&mut parts, &()).await.ok();
            let named = params.as_ref().and_then(|p| p.iter().find(|(name, _)| *name == "books")).map(|(_, id)| id);
            let books = named.and_then(|id| id.parse().ok());
            // Books somebody may not see are as if they were not there.
            let Some(rights) = books.and_then(|books| person.books.get(&books)) else {
                return ApiError::not_found("no such books").into_response();
            };
            if *rights < least {
                let why = match least {
                    Rights::Manage => "this takes the right to manage the books",
                    _ => "you may only read these books",
                };
                return ApiError(StatusCode::FORBIDDEN, why.into()).into_response();
            }
        }
    }
    let who = Author { account: person.account, name: person.name };
    WHO.scope(who, next.run(Request::from_parts(parts, body))).await
}

/// The routes of people: only a server has them.
pub(crate) fn routes() -> Router<Api> {
    Router::new()
        .route("/books/{books}/people", get(people).put(let_in))
        .route("/books/{books}/people/{account}", delete(take_out))
}

fn view(person: &ServerPerson, rights: Option<Rights>) -> dto::PersonView {
    dto::PersonView {
        account: person.account.clone(),
        name: person.name.clone(),
        address: person.address.clone(),
        rights: rights.map(rights_text),
    }
}

/// A right as the API writes it.
pub(crate) fn rights_text(rights: Rights) -> String {
    match rights {
        Rights::Read => "read",
        Rights::Write => "write",
        Rights::Manage => "manage",
    }
    .into()
}

/// Whether people sign in here, and who has: the first a web app asks.
#[utoipa::path(get, path = "/api/v1/session", responses((status = 200, body = dto::Session), (status = 403, body = dto::Problem)))]
pub(crate) async fn session(State(api): State<Api>, method: Method, headers: HeaderMap) -> Response {
    let Some(sign_in) = api.sign_in.clone() else {
        return Json(dto::Session { server: false, person: None }).into_response();
    };
    let person = match sign_in.who(&api, &method, &headers).await {
        Ok(person) => Some(view(&person, None)),
        Err(answer) if answer.status() == StatusCode::UNAUTHORIZED => None,
        Err(answer) => return answer,
    };
    Json(dto::Session { server: true, person }).into_response()
}

/// Who may do what in the books, on a server.
#[utoipa::path(get, path = "/api/v1/books/{books}/people", params(("books" = String, Path)),
    responses((status = 200, body = Vec<dto::PersonView>), (status = 404, body = dto::Problem)))]
pub(crate) async fn people(
    State(api): State<Api>,
    InPath(books): InPath<String>,
) -> Result<Json<Vec<dto::PersonView>>, ApiError> {
    api.run(move |workspace| {
        let books = crate::routes::books_id(&books)?;
        let people = workspace.people()?;
        let with = |person: &ServerPerson| person.books.get(&books).map(|rights| view(person, Some(*rights)));
        Ok(Json(people.iter().filter_map(with).collect()))
    })
    .await
}

/// Lets someone who has signed in at the server into the books, or changes what they may do there.
#[utoipa::path(put, path = "/api/v1/books/{books}/people", params(("books" = String, Path)), request_body = dto::LetIn,
    responses((status = 200), (status = 404, body = dto::Problem), (status = 422, body = dto::Problem)))]
pub(crate) async fn let_in(
    State(api): State<Api>,
    InPath(books): InPath<String>,
    Json(request): Json<dto::LetIn>,
) -> Result<Json<()>, ApiError> {
    let rights = match request.rights.as_str() {
        "read" => Rights::Read,
        "write" => Rights::Write,
        "manage" => Rights::Manage,
        _ => return Err(ApiError::bad("rights are read, write or manage")),
    };
    set(&api, books, request.person, Some(rights)).await
}

/// Takes someone out of the books.
#[utoipa::path(delete, path = "/api/v1/books/{books}/people/{account}",
    params(("books" = String, Path), ("account" = String, Path)),
    responses((status = 200), (status = 404, body = dto::Problem), (status = 422, body = dto::Problem)))]
pub(crate) async fn take_out(
    State(api): State<Api>,
    InPath((books, account)): InPath<(String, String)>,
) -> Result<Json<()>, ApiError> {
    set(&api, books, account, None).await
}

async fn set(api: &Api, books: String, who: String, rights: Option<Rights>) -> Result<Json<()>, ApiError> {
    let id = books.clone();
    api.run(move |workspace| Ok(workspace.set_rights(&crate::routes::books_id(&books)?, &who, rights)?)).await?;
    api.changed(&id);
    Ok(Json(()))
}

/// The rights a request has in every books it may see; `None` where devices ask, not people.
pub(crate) fn seen(workspace: &Workspace) -> Result<Option<BTreeMap<librotenado::BooksId, Rights>>, ApiError> {
    let Some(who) = workspace.acting() else { return Ok(None) };
    let person = workspace.people()?.into_iter().find(|person| person.account == who.account);
    Ok(Some(person.map(|person| person.books).unwrap_or_default()))
}

/// Serves people the API and the web app until `stop` completes. `ready` is told that the server listens. The program has
/// to call [`spezado_service::work_apart`] first in its `main`.
pub fn serve_people<S: Future<Output = ()> + Send + 'static>(
    workspace: Workspace,
    settings: &Settings,
    ready: impl FnOnce(),
    stop: impl FnOnce() -> S,
) -> Result<(), ServeError> {
    crate::apart()?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    runtime.block_on(async move {
        let stop = stop();
        let api = Api::for_people(workspace, SignIn::new(settings)?);
        let (over, mut told) = watch::channel(());
        let acceptor = match &settings.tls {
            Some(tls) => {
                let files = Arc::new(FileCertificates::load(&tls.certificate, &tls.key).map_err(refused)?);
                let mut until = over.subscribe();
                // A renewed certificate is taken without a restart.
                tokio::spawn(files.clone().keep_fresh(async move { _ = until.changed().await }));
                let config = https(|builder| Ok(builder.with_cert_resolver(files))).map_err(refused)?;
                Some(TlsAcceptor::from(config))
            }
            None => None,
        };
        let known = forwarded::Listener {
            trusted_proxies: settings.trusted_proxies.clone(),
            headers: settings.forwarded_headers,
            tls: acceptor.is_some(),
        };
        let app = gated(router(api.clone()), known);
        let listening = tokio::net::TcpListener::bind(settings.listen).await?;
        tokio::spawn(sync::every_minute(api.clone()));
        tokio::spawn(records::read_receipts(api));
        let limits = listener::Connections {
            total: CONNECTIONS.0,
            per_address: CONNECTIONS.1,
            proxies: settings.trusted_proxies.clone(),
            ..listener::Connections::default()
        };
        tokio::spawn(async move {
            stop.await;
            _ = over.send(());
        });
        ready();
        listener::serve_within(listening, acceptor, app, limits, async move { _ = told.changed().await }, GRACE)
            .await?;
        Ok(())
    })
}

/// The routes of signing in, `/auth/…`; none where devices pair.
pub(crate) fn signing_in(api: &Api) -> Router {
    api.sign_in.as_ref().map_or_else(Router::new, |sign_in| Auth::routes().with_state(sign_in.auth.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
        public_url = "https://books.example.org/"
        trusted_proxies = ["10.0.0.0/8"]
        [provider]
        issuer = "https://id.example.org"
        client_id = "spezado"
        role = "bookkeeper"
    "#;

    #[test]
    fn settings_are_read_and_checked() {
        let secret = [("SPEZADO__PROVIDER__CLIENT_SECRET".to_owned(), "hunter2".to_owned())];
        let settings = Settings::read(FILE, secret).unwrap();
        assert_eq!(settings.relying().redirect_uri, "https://books.example.org/auth/callback");
        assert_eq!(settings.relying().client_secret.as_deref(), Some("hunter2"));
        assert!(!format!("{settings:?}").contains("hunter2"));
        for bad in [
            FILE.replace("role = \"bookkeeper\"", ""),
            format!("{FILE}\neveryone = true"),
            FILE.replace("https://books", "http://books"),
            FILE.replace("example.org/\"", "example.org/spezado\""),
            FILE.replace("trusted_proxies = [\"10.0.0.0/8\"]", "listen = \"0.0.0.0:80\""),
        ] {
            assert!(Settings::read(&bad, []).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_route_nobody_named_is_closed() {
        let write = Asks::Books(Rights::Write);
        for (method, route, asked) in [
            (Method::GET, "/api/v1/books/{books}/journal", Asks::Books(Rights::Read)),
            (Method::POST, "/api/v1/books/{books}/bookings/simple", write),
            (Method::POST, "/api/v1/books/{books}/closings", write),
            (Method::POST, "/api/v1/books/{books}/filings/{filing}/submit", Asks::Books(Rights::Manage)),
            (Method::GET, "/api/v1/books/{books}/people", Asks::Books(Rights::Manage)),
            (Method::GET, "/api/v1/books/{books}/sync", Asks::Closed),
            (Method::POST, "/api/v1/sync/join", Asks::Closed),
            (Method::GET, "/api/v1/devices", Asks::Closed),
            (Method::PUT, "/api/v1/adapters/{country}", Asks::Closed),
            (Method::GET, "/api/v1/something-new", Asks::Closed),
            (Method::GET, "", Asks::Closed),
        ] {
            assert_eq!(asks(&method, route), asked, "{method} {route}");
        }
    }
}
