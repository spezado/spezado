// SPDX-License-Identifier: AGPL-3.0-or-later
//! A relay for tests: kernoid's, in memory, where anyone may found a space of spezado's.

use std::{
    sync::{Arc, mpsc},
    thread,
};

use axum::http::{Extensions, HeaderMap};
use kernoid_db::{Db, sqlite::SqliteDb};
use kernoid_relay::{BoxFuture, Founder, Founders, Relay};
use spezado_store::DOMAIN;

/// No accounts: spaces are founded by anyone.
#[derive(Debug)]
struct Nobody;

impl Founders for Nobody {
    fn founder<'a>(&'a self, _: &'a Extensions, _: &'a HeaderMap) -> BoxFuture<'a, Option<Founder>> {
        Box::pin(async { None })
    }
}

/// Starts a relay on a free port of this machine and gives the address books are synchronised through. It runs on a
/// thread of its own until the process ends.
///
/// # Panics
///
/// When it cannot be started.
pub fn start() -> String {
    let (ready, address) = mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        runtime.block_on(async move {
            let db: Db = SqliteDb::in_memory().await.expect("a database in memory").into();
            kernoid_relay::migrate(&db).await.expect("the relay's tables");
            let relay = Relay::alone(db, &[DOMAIN.scheme.to_owned()], Some(uuid::Uuid::nil()), Arc::new(Nobody));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a free port");
            ready.send(listener.local_addr().expect("its address")).expect("the test waits");
            axum::serve(listener, kernoid_relay::router(relay)).await.expect("the relay runs");
        });
    });
    let address = address.recv().expect("the relay started");
    format!("http://{address}/relay/{}", DOMAIN.scheme)
}
