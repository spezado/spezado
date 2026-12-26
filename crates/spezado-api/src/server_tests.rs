// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two people on one server, signed in at a provider in the test: each sees the books they were let into, may do there
//! what they were given, and what they write bears their name.

use std::sync::Arc;

use aws_lc_rs::{
    rand::SystemRandom,
    rsa::{KeyPair, KeySize},
    signature::{KeyPair as _, RSA_PKCS1_SHA256},
};
use axum::{
    Json, Router,
    http::{Method, StatusCode},
    routing::get,
};
use kernoid_codec::base64::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use spezado_service::{KeyPlace, Workspace};

use crate::{
    Api, router,
    server::{Settings, SignIn},
    tests::{Scratch, send},
};

/// A provider: its keys, and the access tokens it gives.
struct Provider {
    issuer: String,
    key: Arc<KeyPair>,
}

impl Provider {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer = format!("http://{}", listener.local_addr().unwrap());
        let key = Arc::new(KeyPair::generate(KeySize::Rsa2048).unwrap());
        let public = key.public_key();
        let keys = json!({ "keys": [{ "kty": "RSA", "kid": "k1", "use": "sig", "alg": "RS256",
            "n": URL_SAFE_NO_PAD.encode(public.modulus().big_endian_without_leading_zero()),
            "e": URL_SAFE_NO_PAD.encode(public.exponent().big_endian_without_leading_zero()) }] });
        let about = json!({ "issuer": issuer, "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/token"), "jwks_uri": format!("{issuer}/keys") });
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(async move || Json(about)))
            .route("/keys", get(async move || Json(keys)));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Provider { issuer, key }
    }

    fn token(&self, account: &str, role: &str) -> String {
        let now = jiff::Timestamp::now().as_second();
        let header = json!({ "alg": "RS256", "kid": "k1", "typ": "at+jwt" });
        let claims = json!({ "iss": self.issuer, "sub": account, "aud": "spezado", "client_id": "app", "iat": now,
            "exp": now + 300, "name": account, "email": format!("{account}@one.example"), "email_verified": true,
            "urn:kernoid:project:roles": { role: { "t": "One" } } });
        let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let input = format!("{}.{}", part(&header), part(&claims));
        let mut signature = vec![0; self.key.public_modulus_len()];
        self.key.sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), input.as_bytes(), &mut signature).unwrap();
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature))
    }
}

#[tokio::test]
async fn people_work_in_the_books_they_were_let_into() {
    let provider = Provider::start().await;
    let scratch = Scratch::new("people");
    let workspace = Workspace::create_with(&scratch.0, "server".parse().unwrap(), KeyPlace::Workspace).unwrap();
    let settings = format!(
        "public_url = \"http://books.localhost:8048\"\n[provider]\nissuer = \"{}\"\nclient_id = \"spezado\"\n\
         role = \"bookkeeper\"\nallow_private = true",
        provider.issuer
    );
    let settings = Settings::read(&settings, []).unwrap();
    let api = Api::for_people(workspace, SignIn::new(&settings).unwrap());
    let app = router(api.clone());
    let (ada, ben) = (provider.token("ada", "bookkeeper"), provider.token("ben", "bookkeeper"));
    let ask = async |method: Method, path: &str, token: &str, body: Option<Value>| {
        send(&app, method, &format!("/api/v1{path}"), Some(token).filter(|t| !t.is_empty()), body).await
    };

    // Nobody, somebody without the role, a pairing code: none of them comes in.
    assert_eq!(ask(Method::GET, "/session", "", None).await.1, json!({ "server": true, "person": null }));
    assert_eq!(ask(Method::GET, "/books", "", None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(ask(Method::GET, "/books", &provider.token("eve", "guest"), None).await.0, StatusCode::FORBIDDEN);
    let pair = json!({ "code": api.pairing_code(), "name": "x" });
    assert_eq!(ask(Method::POST, "/pair", "", Some(pair)).await.0, StatusCode::FORBIDDEN);

    // Ada sets up books: hers to manage, and nobody else sees them.
    assert_eq!(ask(Method::GET, "/session", &ada, None).await.1["person"]["address"], "ada@one.example");
    let set_up = json!({ "name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis",
        "vat_scheme": "de-regular", "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03",
        "vat_extended": false, "region": null });
    let (status, books) = ask(Method::POST, "/books", &ada, Some(set_up)).await;
    assert_eq!((status, &books["rights"]), (StatusCode::OK, &json!("manage")), "{books}");
    let of = |rest: &str| format!("/books/{}{rest}", books["id"].as_str().unwrap());
    assert_eq!(ask(Method::GET, "/books", &ben, None).await.1, json!([]));
    assert_eq!(ask(Method::GET, &of("/journal"), &ben, None).await.0, StatusCode::NOT_FOUND);
    // Written another way, it is the same route.
    let written = of("/journal").replace('-', "%2D");
    assert_eq!(ask(Method::GET, &written, &ben, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ask(Method::GET, &written, &ada, None).await.0, StatusCode::OK);

    // Ben may read, then write; managing stays Ada's.
    let let_in = |person: &str, rights: &str| Some(json!({ "person": person, "rights": rights }));
    let people = of("/people");
    assert_eq!(ask(Method::PUT, &people, &ada, let_in("cleo@one.example", "read")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ask(Method::PUT, &people, &ben, let_in("ben", "manage")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ask(Method::PUT, &people, &ada, let_in("Ben@one.example", "read")).await.0, StatusCode::OK);
    let entry = json!({ "date": "2026-10-01", "text": "Papier", "account": "4930", "tax": "de-in-19",
        "gross": "119.00", "payment": "bank" });
    let book = async |token: &str| ask(Method::POST, &of("/bookings/simple"), token, Some(entry.clone())).await;
    assert_eq!(ask(Method::GET, &of("/journal?year=2026"), &ben, None).await.1, json!([]));
    assert_eq!(book(&ben).await.0, StatusCode::FORBIDDEN);
    assert_eq!(ask(Method::PUT, &people, &ada, let_in("ben", "write")).await.0, StatusCode::OK);
    let (status, answer) = book(&ben).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, journal) = ask(Method::GET, &of("/journal?year=2026"), &ada, None).await;
    assert_eq!((journal[0]["by"].as_str(), journal[0]["text"].as_str()), (Some("ben"), Some("Papier")), "{journal}");
    assert_eq!(ask(Method::GET, &people, &ben, None).await.0, StatusCode::FORBIDDEN);

    // What is the operator's is closed, and the books keep a manager.
    assert_eq!(ask(Method::GET, &of("/sync"), &ada, None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(ask(Method::GET, "/devices", &ada, None).await.0, StatusCode::FORBIDDEN);
    let out = ask(Method::DELETE, &of("/people/ada"), &ada, None).await.0;
    assert_eq!(out, StatusCode::UNPROCESSABLE_ENTITY);

    // Taken out, Ben sees nothing more; who wrote what stays, also when the workspace is opened again.
    assert_eq!(ask(Method::DELETE, &of("/people/ben"), &ada, None).await.0, StatusCode::OK);
    assert_eq!(ask(Method::GET, "/books", &ben, None).await.1, json!([]));
    drop((app, api));
    let workspace = Workspace::open(&scratch.0).unwrap();
    let id = books["id"].as_str().unwrap().parse().unwrap();
    let authors = workspace.authors(&id).unwrap();
    assert_eq!(authors.values().filter(|author| author.account == "ben").count(), 1);
    assert!(authors.values().any(|author| author.account == "ada"));
}
