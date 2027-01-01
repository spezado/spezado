// SPDX-License-Identifier: AGPL-3.0-or-later
//! The API through its router, without a network: pairing, a freelancer's bookings, reports, changes, its description.

use std::{fs, path::PathBuf};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use spezado_service::{ReadIn, Workspace};
use tower::ServiceExt;

use crate::{Api, router, utoipa_openapi};

/// A temporary directory, removed when dropped.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("spezado-api-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Sends a request; returns the status and the body as JSON (null when empty).
pub(crate) async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = match body {
        Some(body) => request.header(header::CONTENT_TYPE, "application/json").body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn setup() -> (Scratch, Api, Router) {
    let scratch = Scratch::new(&format!("{:?}", std::thread::current().id()).replace(['(', ')'], ""));
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    workspace.read_receipts_in(ReadIn::ThisProcess);
    let api = Api::new(workspace);
    let app = router(api.clone());
    (scratch, api, app)
}

async fn paired(api: &Api, app: &Router) -> String {
    let code = api.pairing_code();
    let (status, body) =
        send(app, Method::POST, "/api/v1/pair", None, Some(json!({"code": code, "name": "test"}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_code_given_pairs_once() {
    let (_scratch, api, app) = setup();
    api.set_pairing_code("app-made-code-0123456789");
    let pair = json!({"code": "app-made-code-0123456789", "name": "spezado app"});
    let (status, body) = send(&app, Method::POST, "/api/v1/pair", None, Some(pair.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(send(&app, Method::POST, "/api/v1/pair", None, Some(pair)).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn only_paired_devices_get_in() {
    let (_scratch, api, app) = setup();
    assert_eq!(send(&app, Method::GET, "/api/v1/books", None, None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(send(&app, Method::GET, "/api/v1/books", Some("guessed"), None).await.0, StatusCode::UNAUTHORIZED);
    let code = api.pairing_code();
    let wrong = send(&app, Method::POST, "/api/v1/pair", None, Some(json!({"code": "0000000000", "name": "x"}))).await;
    assert_eq!(wrong.0, StatusCode::FORBIDDEN);
    let (status, body) =
        send(&app, Method::POST, "/api/v1/pair", None, Some(json!({"code": code, "name": "Browser"}))).await;
    assert_eq!(status, StatusCode::OK);
    let token = body["token"].as_str().unwrap();
    let again = send(&app, Method::POST, "/api/v1/pair", None, Some(json!({"code": code, "name": "x"}))).await;
    assert_eq!(again.0, StatusCode::FORBIDDEN, "a code is used once");
    assert_eq!(send(&app, Method::GET, "/api/v1/books", Some(token), None).await, (StatusCode::OK, json!([])));
    // The description is open to anyone on the device; the web app around the API too.
    assert_eq!(send(&app, Method::GET, "/api/v1/openapi.json", None, None).await.0, StatusCode::OK);
    let devices = send(&app, Method::GET, "/api/v1/devices", Some(token), None).await.1;
    assert_eq!(devices[0]["name"], "Browser");
    let device = devices[0]["id"].as_str().unwrap();
    assert_eq!(
        send(&app, Method::DELETE, &format!("/api/v1/devices/{device}"), Some(token), None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        send(&app, Method::GET, "/api/v1/books", Some(token), None).await.0,
        StatusCode::UNAUTHORIZED,
        "revoked"
    );
}

#[tokio::test]
async fn the_trade_tax_multiplier_is_seen_and_changed_by_its_time() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let token = Some(token.as_str());
    let new = json!({
        "name": "Beispiel GmbH", "legal_form": "de-gmbh", "from": "2026-01-01", "accounting": "de-double-entry",
        "vat_scheme": "de-regular", "vat_basis": "accrual", "vat_period": "quarter", "chart": "de-skr04",
    });
    let (status, books) = send(&app, Method::POST, "/api/v1/books", token, Some(new)).await;
    assert_eq!(status, StatusCode::OK, "{books}");
    let path = format!("/api/v1/books/{}/trade-tax", books["id"].as_str().unwrap());
    let view = send(&app, Method::GET, &path, token, None).await.1;
    assert_eq!(
        (&view["multiplier"], &view["periods"][0]["multiplier"]),
        (&json!(null), &json!(null)),
        "none stated yet"
    );
    let first = json!({"from": "2026-01-01", "multiplier": 250});
    assert_eq!(send(&app, Method::PUT, &path, token, Some(first)).await.0, StatusCode::OK);
    let (status, view) = send(&app, Method::GET, &path, token, None).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!((&view["periods"][0]["to"], &view["periods"][0]["too_low_from"]), (&json!(null), &json!("2027-01-01")));
    assert_eq!(
        view["least"],
        json!([{"from": "2026-01-01", "multiplier": 200}, {"from": "2027-01-01", "multiplier": 280}])
    );

    let change = |multiplier| json!({"from": "2027-01-01", "multiplier": multiplier});
    let (status, problem) = send(&app, Method::PUT, &path, token, Some(change(279))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(problem["error"].as_str().unwrap().contains("280 %"), "{problem}");
    assert_eq!(send(&app, Method::PUT, &path, token, Some(change(300))).await.0, StatusCode::OK);
    let view = send(&app, Method::GET, &path, token, None).await.1;
    assert_eq!(
        view["periods"],
        json!([
            {"from": "2026-01-01", "to": "2026-12-31", "multiplier": 250, "too_low_from": null},
            {"from": "2027-01-01", "to": null, "multiplier": 300, "too_low_from": null},
        ])
    );
}

#[tokio::test]
async fn a_freelancer_books_and_reports_through_the_api() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let token = Some(token.as_str());
    let mut changes = api.changes.subscribe();
    let (status, books) = send(
        &app,
        Method::POST,
        "/api/v1/books",
        token,
        Some(json!({
            "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
            "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{books}");
    let id = books["id"].as_str().unwrap().to_owned();
    assert_eq!(changes.recv().await.unwrap().books, id, "a change is announced");
    let base = format!("/api/v1/books/{id}");

    let sale = json!({"date": "2026-02-10", "text": "Rechnung 1", "account": "8400", "gross": "1190.00", "tax": "de-out-19", "payment": "bank"});
    let (status, written) = send(&app, Method::POST, &format!("{base}/bookings/simple"), token, Some(sale)).await;
    assert_eq!(status, StatusCode::OK, "{written}");
    let lines = json!({"date": "2026-02-11", "text": "Papier", "lines": [
        {"account": "4930", "amount": "10.00", "tax": "de-in-19"}, {"account": "1576", "amount": "1.90", "tax": "de-in-19"},
        {"account": "1200", "amount": "-11.90"}]});
    assert_eq!(send(&app, Method::POST, &format!("{base}/bookings/lines"), token, Some(lines)).await.0, StatusCode::OK);
    let unbalanced = json!({"date": "2026-02-11", "text": "x", "lines": [{"account": "4930", "amount": "1.00"}]});
    let (status, problem) = send(&app, Method::POST, &format!("{base}/bookings/lines"), token, Some(unbalanced)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(problem["error"].as_str().is_some());

    let journal = send(&app, Method::GET, &format!("{base}/journal?year=2026&lang=en"), token, None).await.1;
    assert_eq!(journal.as_array().unwrap().len(), 2);
    assert_eq!(journal[0]["amount"], json!({"value": "1190.00", "currency": "EUR"}));
    assert_eq!(journal[0]["postings"][0]["number"], "8400");
    assert_eq!(journal[1]["postings"][0]["name"], "Office supplies");

    let overview = send(&app, Method::GET, &format!("{base}/overview?year=2026"), token, None).await.1;
    assert_eq!(overview["bank"]["value"], "1178.10");
    assert_eq!(
        (overview["income"]["value"].as_str(), overview["expenses"]["value"].as_str()),
        (Some("1000.00"), Some("10.00"))
    );

    let reports = send(&app, Method::GET, &format!("{base}/reports?year=2026"), token, None).await.1;
    assert_eq!(reports[0]["due"], "2026-04-10");
    let figures =
        send(&app, Method::GET, &format!("{base}/reports/de-ustva?from=2026-01-01&to=2026-03-31"), token, None).await.1;
    let field = |name: &str| {
        figures["fields"].as_array().unwrap().iter().find(|f| f["field"] == name).map(|f| f["amount"]["value"].clone())
    };
    assert_eq!((field("81"), field("66")), (Some(json!("1000.00")), Some(json!("1.90"))));
    assert!(figures["law"].as_str().unwrap().starts_with("spezado-law-de/"));

    let event = journal[1]["event"].as_str().unwrap();
    let reversal = json!({"event": event, "date": "2026-02-12", "text": "falsch"});
    assert_eq!(send(&app, Method::POST, &format!("{base}/reversals"), token, Some(reversal)).await.0, StatusCode::OK);
    assert_eq!(send(&app, Method::GET, &format!("{base}/review"), token, None).await.1, json!([]));
    assert_eq!(
        send(&app, Method::POST, &format!("{base}/closings"), token, Some(json!({"to": "2026-03-31"}))).await.0,
        StatusCode::OK
    );
    let late = json!({"date": "2026-03-01", "text": "spät", "account": "4930", "gross": "1.00", "payment": "cash"});
    assert_eq!(
        send(&app, Method::POST, &format!("{base}/bookings/simple"), token, Some(late)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let accounts = send(&app, Method::GET, &format!("{base}/accounts"), token, None).await.1;
    assert!(accounts.as_array().unwrap().iter().any(|a| a["number"] == "4920" && a["name"] == "Telefon"));
    let codes = send(&app, Method::GET, &format!("{base}/tax-codes"), token, None).await.1;
    assert_eq!(codes[0]["code"], "de-in-19");
    assert_eq!(
        send(&app, Method::GET, "/api/v1/books/nonsense/overview", token, None).await.0,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn a_vat_return_is_prepared_as_a_filing() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let token = Some(token.as_str());
    let setup = json!({
        "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
        "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
    });
    let books = send(&app, Method::POST, "/api/v1/books", token, Some(setup)).await.1;
    let base = format!("/api/v1/books/{}", books["id"].as_str().unwrap());
    let sale = json!({"date": "2026-02-10", "text": "Rechnung 1", "account": "8400", "gross": "1190.00", "tax": "de-out-19", "payment": "bank"});
    assert_eq!(send(&app, Method::POST, &format!("{base}/bookings/simple"), token, Some(sale)).await.0, StatusCode::OK);

    let prepare = json!({"report": "de-ustva", "from": "2026-01-01", "to": "2026-03-31"});
    let (status, filing) = send(&app, Method::POST, &format!("{base}/filings"), token, Some(prepare)).await;
    assert_eq!(status, StatusCode::OK, "{filing}");
    assert_eq!((filing["kind"].as_str(), filing["state"].as_str()), (Some("vat_return"), Some("prepared")));
    assert_eq!(filing["outdated"], false);
    assert!(
        filing["fields"].as_array().unwrap().iter().any(|f| f["field"] == "81" && f["amount"]["value"] == "1000.00")
    );
    let listed = send(&app, Method::GET, &format!("{base}/filings"), token, None).await.1;
    assert_eq!(listed.as_array().unwrap().len(), 1);

    // No adapter yet: the filing waits; an adapter is reached over HTTPS, or over HTTP on this device only.
    assert_eq!(
        send(&app, Method::GET, "/api/v1/adapters/DE", token, None).await.1,
        json!({"country": "DE", "url": null})
    );
    let plain = json!({"url": "http://example.org", "token": "secret"});
    assert_eq!(
        send(&app, Method::PUT, "/api/v1/adapters/DE", token, Some(plain)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let submit = format!("{base}/filings/{}/submit", filing["id"].as_str().unwrap());
    let (status, problem) = send(&app, Method::POST, &submit, token, Some(json!({"test": true}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(problem["error"], "no adapter set for DE");
}

#[test]
fn the_description_in_the_repository_is_current() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/openapi.json");
    let stored = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        stored.trim_end() == utoipa_openapi().trim_end(),
        "api/openapi.json is out of date – write it again with `cargo run -- openapi > api/openapi.json`"
    );
}

#[tokio::test]
async fn the_web_app_is_served_around_the_api() {
    let (_scratch, _api, app) = setup();
    for path in ["/", "/journal", "/anything/else"] {
        let response = app.clone().oneshot(Request::builder().uri(path).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let html = response.headers()[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/html");
        assert!(html, "{path}: the app, which routes by the address");
        if crate::WEB.get("index.html").is_some() {
            let policy = response.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
            assert!(policy.contains("default-src 'self'") && policy.contains("frame-ancestors 'none'"));
        }
    }
    let api =
        app.clone().oneshot(Request::builder().uri("/api/v1/nothing").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(api.status(), StatusCode::NOT_FOUND, "the API does not fall back to the app");
}

/// Sends bytes; returns the status and the body as JSON.
async fn upload(app: &Router, uri: &str, token: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(bytes.to_vec()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// Gets bytes; returns the status, the content type and the bytes.
async fn download(app: &Router, uri: &str, token: &str) -> (StatusCode, String, Vec<u8>) {
    let request = Request::builder()
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let kind = response.headers().get(header::CONTENT_TYPE).map(|v| v.to_str().unwrap().to_owned()).unwrap_or_default();
    (status, kind, response.into_body().collect().await.unwrap().to_bytes().to_vec())
}

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spezado-service/tests/data/");

#[tokio::test]
async fn documents_and_the_bank_through_the_api() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let (_, books) = send(
        &app,
        Method::POST,
        "/api/v1/books",
        Some(&token),
        Some(json!({
            "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
            "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
        })),
    )
    .await;
    let base = format!("/api/v1/books/{}", books["id"].as_str().unwrap());
    let get = |uri: String| {
        let (app, token) = (app.clone(), token.clone());
        async move { send(&app, Method::GET, &uri, Some(&token), None).await }
    };
    let post = |uri: String, body: Value| {
        let (app, token) = (app.clone(), token.clone());
        async move { send(&app, Method::POST, &uri, Some(&token), Some(body)).await }
    };

    // The bank: October in camt.053, three entries; the telephone by hand.
    let october = fs::read(format!("{DATA}statement-001.08.xml")).unwrap();
    let (status, imported) = upload(&app, &format!("{base}/bank/statements?name=oktober.xml"), &token, &october).await;
    assert_eq!((status, imported["entries"].as_u64()), (StatusCode::OK, Some(3)), "{imported}");
    let entries = get(format!("{base}/bank/entries")).await.1;
    let telephone = entries.as_array().unwrap().iter().find(|e| e["amount"]["value"] == "-59.50").unwrap().clone();
    let book = json!({"document": telephone["document"], "entry": telephone["entry"], "account": "4920", "tax": "de-in-19", "text": "Telefon"});
    assert_eq!(post(format!("{base}/bank/entries/book"), book).await.0, StatusCode::OK);
    // January in MT940: the telephone again, proposed as before and accepted.
    let january = fs::read(format!("{DATA}statement.mt940")).unwrap();
    upload(&app, &format!("{base}/bank/statements"), &token, &january).await;
    let entries = get(format!("{base}/bank/entries")).await.1;
    let again = entries.as_array().unwrap().iter().find(|e| e["amount"]["value"] == "-59.50").unwrap().clone();
    assert_eq!(again["suggestion"]["source"], "history");
    assert_eq!(again["suggestion"]["booking"]["postings"][0]["number"], "4920");
    let reference = json!({"document": again["document"], "entry": again["entry"]});
    assert_eq!(post(format!("{base}/bank/entries/accept"), reference).await.0, StatusCode::OK);
    assert_eq!(post(format!("{base}/bank/accept-all"), json!(null)).await, (StatusCode::OK, json!({"count": 0})));
    assert_eq!(post(format!("{base}/bank/fetch"), json!(null)).await.0, StatusCode::NOT_IMPLEMENTED);

    // An e-invoice: read, proposed, recorded with its booking dated when paid; its original comes back unchanged.
    let invoice = fs::read(format!("{DATA}01.01a-INVOICE_ubl.xml")).unwrap();
    let (status, read) =
        upload(&app, &format!("{base}/documents?name=invoice.xml&side=purchase"), &token, &invoice).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["document"]["number"], "123456XX");
    assert!(read["proposal"]["postings"].as_array().is_some_and(|p| p.len() >= 3));
    let pending = read["pending"].as_str().unwrap();
    let record = json!({"book": true, "date": "2026-10-01", "text": "Rechnung 123456XX"});
    assert_eq!(post(format!("{base}/documents/pending/{pending}"), record.clone()).await.0, StatusCode::OK);
    assert_eq!(post(format!("{base}/documents/pending/{pending}"), record).await.0, StatusCode::NOT_FOUND, "once");
    let documents = get(format!("{base}/documents")).await.1;
    let recorded = documents.as_array().unwrap().iter().find(|d| d["number"] == "123456XX").unwrap();
    assert_eq!(recorded["booked"], true);
    let (status, kind, bytes) =
        download(&app, &format!("{base}/documents/{}/original", recorded["id"].as_str().unwrap()), &token).await;
    assert_eq!((status, kind.as_str(), bytes == invoice), (StatusCode::OK, "application/xml", true));

    // A photo: filed alone, then a booking rests on it.
    let (_, photo) =
        upload(&app, &format!("{base}/documents?name=beleg.jpg"), &token, b"\xff\xd8\xff\xe0 a photo").await;
    assert!(photo["proposal"].is_null());
    post(format!("{base}/documents/pending/{}", photo["pending"].as_str().unwrap()), json!({"book": false})).await;
    let id = photo["document"]["id"].as_str().unwrap();
    let paper = json!({"date": "2026-10-20", "text": "Papier", "account": "4930", "gross": "11.90", "tax": "de-in-19", "payment": "cash", "documents": [id]});
    assert_eq!(post(format!("{base}/bookings/simple"), paper).await.0, StatusCode::OK);
    let journal = get(format!("{base}/journal?year=2026")).await.1;
    assert!(journal.as_array().unwrap().iter().any(|e| e["documents"] == json!([id])));

    // A photo of a receipt: read, proposed with its two rates of VAT, booked on another account, found by a word in it.
    let receipt = fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../spezado-receipts/tests/data/receipt.jpg")).unwrap();
    let (_, read) = upload(&app, &format!("{base}/documents?name=bon.jpg&payment=cash"), &token, &receipt).await;
    assert_eq!(read["reading"]["total"]["value"], "12.39", "{read}");
    assert_eq!((&read["document"]["date"], &read["reading"]["vat_read"]), (&json!("2026-11-04"), &json!(true)));
    let record = json!({"book": true, "account": "4930"});
    let pending = read["pending"].as_str().unwrap();
    assert_eq!(post(format!("{base}/documents/pending/{pending}"), record).await.0, StatusCode::OK);
    let journal = get(format!("{base}/journal?year=2026")).await.1;
    let booked =
        journal.as_array().unwrap().iter().find(|e| e["documents"] == json!([read["document"]["id"]])).unwrap();
    let lines: Vec<_> =
        booked["postings"].as_array().unwrap().iter().map(|p| (&p["number"], &p["amount"]["value"])).collect();
    let expected = [("4930", "3.28"), ("1576", "0.62"), ("4930", "7.93"), ("1571", "0.56"), ("1000", "-12.39")];
    assert_eq!(lines, expected.map(|(n, v)| (json!(n), json!(v))).iter().map(|(n, v)| (n, v)).collect::<Vec<_>>());
    let found = get(format!("{base}/documents?search=laugenbrezel")).await.1;
    assert_eq!(found.as_array().map(Vec::len), Some(1));
    assert_eq!((&found[0]["name"], &found[0]["keep_until"]), (&json!("bon.jpg"), &json!("2034-12-31")));
    assert_eq!(get(format!("{base}/documents?search=currywurst")).await.1, json!([]));

    // The data transfer of the GoBD as a ZIP file.
    let (status, kind, zip) = download(&app, &format!("{base}/gobd?from=2026-01-01&to=2026-12-31"), &token).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "application/zip"));
    assert!(zip.starts_with(b"PK") && zip.windows(9).any(|w| w == b"index.xml"));
}

#[tokio::test]
async fn opening_balances_through_the_api() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let (_, books) = send(
        &app,
        Method::POST,
        "/api/v1/books",
        Some(&token),
        Some(json!({
            "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
            "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
        })),
    )
    .await;
    let base = format!("/api/v1/books/{}", books["id"].as_str().unwrap());
    let (status, view) = send(&app, Method::GET, &format!("{base}/opening"), Some(&token), None).await;
    assert_eq!(
        (status, &view["start"], view["balances"].as_array().unwrap().len()),
        (StatusCode::OK, &json!("2026-01-01"), 0)
    );
    let opening = json!({"lines": [{"account": "1200", "amount": "3160.50"}, {"account": "1000", "amount": "0"}]});
    let (status, written) = send(&app, Method::POST, &format!("{base}/opening"), Some(&token), Some(opening)).await;
    assert_eq!(status, StatusCode::OK, "{written}");
    let (_, view) = send(&app, Method::GET, &format!("{base}/opening?lang=en"), Some(&token), None).await;
    assert_eq!(
        view["balances"],
        json!([{"account": view["balances"][0]["account"], "number": "1200", "name": "Bank", "amount": {"value": "3160.50", "currency": "EUR"}}])
    );
    let empty = json!({"lines": []});
    assert_eq!(
        send(&app, Method::POST, &format!("{base}/opening"), Some(&token), Some(empty)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn synchronisation_is_reported_and_refused_without_a_relay() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let (_, books) = send(
        &app,
        Method::POST,
        "/api/v1/books",
        Some(&token),
        Some(json!({
            "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
            "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
        })),
    )
    .await;
    let base = format!("/api/v1/books/{}/sync", books["id"].as_str().unwrap());
    let (status, view) = send(&app, Method::GET, &base, Some(&token), None).await;
    assert_eq!((status, view), (StatusCode::OK, json!({"relay": null})));
    assert_eq!(send(&app, Method::POST, &base, Some(&token), None).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    let join = json!({"invitation": "not an invitation"});
    assert_eq!(
        send(&app, Method::POST, "/api/v1/sync/join", Some(&token), Some(join)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn deadlines_change_through_the_api() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let (_, books) = send(
        &app,
        Method::POST,
        "/api/v1/books",
        Some(&token),
        Some(json!({
            "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
            "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
        })),
    )
    .await;
    let base = format!("/api/v1/books/{}/deadlines", books["id"].as_str().unwrap());
    let (_, before) = send(&app, Method::GET, &base, Some(&token), None).await;
    assert_eq!(before, json!({"from": null, "region": null, "vat_extended": false}));
    let change = json!({"from": "2026-01-01", "region": "DE-SN", "vat_extended": true});
    let (status, changed) = send(&app, Method::PUT, &base, Some(&token), Some(change.clone())).await;
    assert_eq!((status, changed), (StatusCode::OK, change));
    let (_, after) = send(&app, Method::GET, &base, Some(&token), None).await;
    assert_eq!((&after["region"], &after["vat_extended"]), (&json!("DE-SN"), &json!(true)));
    let wrong = json!({"region": "Sachsen", "vat_extended": false});
    assert_eq!(send(&app, Method::PUT, &base, Some(&token), Some(wrong)).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn invoices_through_the_api() {
    let (_scratch, api, app) = setup();
    let token = paired(&api, &app).await;
    let (_, books) = send(
        &app,
        Method::POST,
        "/api/v1/books",
        Some(&token),
        Some(json!({
            "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
            "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
        })),
    )
    .await;
    let base = format!("/api/v1/books/{}", books["id"].as_str().unwrap());
    assert_eq!(send(&app, Method::GET, &format!("{base}/invoicing/profile"), Some(&token), None).await.1, json!(null));
    let profile = json!({
        "name": "Ada Beispiel", "street": "Musterweg 1", "postcode": "10115", "city": "Berlin", "country": "DE",
        "vat_id": "DE123456789", "tax_number": null, "contact": "Ada Beispiel", "phone": "+49 30 1234567",
        "email": "ada@example.org", "iban": "DE02120300000000202051", "payment_days": 14, "prefix": "RE-",
    });
    assert_eq!(
        send(&app, Method::PUT, &format!("{base}/invoicing/profile"), Some(&token), Some(profile)).await.0,
        StatusCode::OK
    );
    let customer = json!({
        "name": "Kunde A GmbH", "street": "Hauptstraße 5", "postcode": "80331", "city": "München", "country": "DE",
        "email": "rechnung@kunde-a.example", "vat_id": null, "reference": null,
    });
    let (_, saved) = send(&app, Method::POST, &format!("{base}/customers"), Some(&token), Some(customer)).await;
    let (_, next) =
        send(&app, Method::GET, &format!("{base}/invoices/next-number?year=2026"), Some(&token), None).await;
    assert_eq!(next["number"], "RE-2026-001");
    let invoice = json!({
        "customer": saved["id"], "date": "2026-09-30", "delivery": null, "note": null,
        "lines": [{"name": "Honorar", "quantity": "20", "unit": "HUR", "price": "100.00", "tax": "de-out-19"}],
    });
    let (status, issued) = send(&app, Method::POST, &format!("{base}/invoices"), Some(&token), Some(invoice)).await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    assert_eq!((issued["number"].as_str(), issued["due"]["value"].as_str()), (Some("RE-2026-001"), Some("2380.00")));
    let (status, _, xml) =
        download(&app, &format!("{base}/documents/{}/original", issued["document"].as_str().unwrap()), &token).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(xml).unwrap().contains("RE-2026-001"));
    // As ZUGFeRD: a PDF.
    let invoice = json!({
        "customer": saved["id"], "date": "2026-10-01", "format": "zugferd",
        "lines": [{"name": "Honorar", "quantity": "1", "unit": "DAY", "price": "800.00", "tax": "de-out-19"}],
    });
    let (status, issued) = send(&app, Method::POST, &format!("{base}/invoices"), Some(&token), Some(invoice)).await;
    assert_eq!((status, issued["name"].as_str()), (StatusCode::OK, Some("RE-2026-002.pdf")), "{issued}");
    let (status, _, pdf) =
        download(&app, &format!("{base}/documents/{}/original", issued["document"].as_str().unwrap()), &token).await;
    assert_eq!(status, StatusCode::OK);
    assert!(pdf.starts_with(b"%PDF"));
}

#[test]
fn the_certificate_is_kept_for_its_host() {
    let scratch = Scratch::new("tls");
    let workspace =
        Workspace::create_with(&scratch.0, "server".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let (_, first) = crate::tls::configuration(&workspace, "spezado.test").unwrap();
    let (_, again) = crate::tls::configuration(&workspace, "spezado.test").unwrap();
    assert!(first.starts_with("sha256:") && first.len() == 7 + 64);
    assert_eq!(first, again, "the same certificate after a restart");
    let (_, other) = crate::tls::configuration(&workspace, "other.test").unwrap();
    assert_ne!(first, other, "a new one for another host name");
}

/// Writes an entry into books as if the clock of this device went a year fast, and synchronises them through a relay.
fn one_entry_a_year_ahead(directory: &std::path::Path, books: &librotenado::BooksId) -> Workspace {
    use librotenado::{Chart, Event, Hlc};
    let mut store = spezado_store::Store::open(directory, spezado_service::KeyPlace::Workspace).unwrap();
    let device = store.device().clone();
    let mut set = spezado_core::Books::from_events(store.load(books).unwrap().events);
    let person = serde_json::from_value(
        serde_json::json!({"id": spezado_service::new_id::<librotenado::PartyId>().as_str(), "name": "Bob"}),
    );
    let payload = set.decide(spezado_core::Command::DescribePerson(person.unwrap()), &Chart::v0_1()).unwrap();
    let (seq, prev) = set.events().chain_head(&device);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let time = Hlc { wall_ms: now + 365 * 24 * 60 * 60 * 1000, counter: 0, device };
    let (hash, _) = set.insert(Event { time, seq, prev, payload });
    store.append(&[(books.clone(), set.events().canonical(&hash).unwrap().to_vec())], None).unwrap();
    drop(store);
    let mut workspace = Workspace::open(directory).unwrap();
    let relay = kernoid_relay::testing::start(spezado_store::DOMAIN.scheme);
    workspace.start_sync(books, &relay, None, Some("Laptop")).unwrap();
    workspace
}

#[tokio::test]
async fn a_filing_with_a_warning_is_submitted_only_with_its_code() {
    let scratch = Scratch::new("confirm");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let ada: librotenado::PartyId = spezado_service::new_id();
    let person = serde_json::from_value(json!({"id": ada.as_str(), "name": "Ada"})).unwrap();
    let configuration = serde_json::from_value(json!({
        "owner": ada.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": "de-cash-basis", "vat": {"scheme": "de-regular", "basis": "cash", "period": "quarter"},
    }))
    .unwrap();
    let books = workspace.set_up(spezado_service::Party::Person(person), configuration).unwrap();
    drop(workspace);
    let directory = scratch.0.clone();
    let id = books.clone();
    // The relay's client waits for its answers: not on a thread of this runtime.
    let mut workspace = tokio::task::spawn_blocking(move || one_entry_a_year_ahead(&directory, &id)).await.unwrap();
    // Nobody listens there: what is confirmed gets as far as the adapter.
    workspace.set_adapter("DE".parse().unwrap(), "http://127.0.0.1:9", "a-token").unwrap();
    workspace.read_receipts_in(ReadIn::ThisProcess);
    let api = Api::new(workspace);
    let app = router(api.clone());
    let token = paired(&api, &app).await;
    let token = Some(token.as_str());

    let listed = send(&app, Method::GET, "/api/v1/books", token, None).await.1;
    assert_eq!(
        (&listed[0]["held_back"][0]["name"], &listed[0]["held_back"][0]["events"]),
        (&json!("Laptop"), &json!(1))
    );
    let base = format!("/api/v1/books/{books}/filings");
    let prepare = json!({"report": "de-ustva", "from": "2026-01-01", "to": "2026-03-31"});
    let filing = send(&app, Method::POST, &base, token, Some(prepare)).await.1;
    assert_eq!((&filing["held_back"], &filing["warning"]["held_back"][0]["name"]), (&json!(false), &json!("Laptop")));
    let submit = format!("{base}/{}/submit", filing["id"].as_str().unwrap());
    for body in [json!({}), json!({"test": false, "confirmed": "yes"})] {
        let (status, problem) = send(&app, Method::POST, &submit, token, Some(body)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{problem}");
    }
    let confirmed = json!({"confirmed": filing["warning"]["code"]});
    let (status, problem) = send(&app, Method::POST, &submit, token, Some(confirmed)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(problem["error"].as_str().unwrap().contains("127.0.0.1:9"), "{problem}");
    let listed = send(&app, Method::GET, &base, token, None).await.1;
    assert_eq!(listed[0]["confirmations"].as_array().unwrap().len(), 1, "kept before it was sent");
}
