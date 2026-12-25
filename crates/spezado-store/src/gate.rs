// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way to a relay, open only while something is meant to go there: booking never waits for the network, what was
//! written goes with the next synchronisation.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use kernoid_spaces::transport::{Transport, default_transport};

pub(crate) struct Gate {
    transport: Arc<dyn Transport>,
    /// How many are using it now.
    open: AtomicUsize,
}

impl Gate {
    pub(crate) fn new() -> Self {
        Gate { transport: default_transport(), open: AtomicUsize::new(0) }
    }

    /// Opens it until what is returned is dropped.
    pub(crate) fn open(self: &Arc<Self>) -> Opened {
        self.open.fetch_add(1, Ordering::SeqCst);
        Opened(self.clone())
    }

    /// Opens it while `work` runs.
    pub(crate) fn with<T>(self: &Arc<Self>, work: impl FnOnce() -> T) -> T {
        let _open = self.open();
        work()
    }
}

/// An open gate; dropped, it closes.
pub(crate) struct Opened(Arc<Gate>);

impl Drop for Opened {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Transport for Gate {
    fn send(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), String> {
        if self.open.load(Ordering::SeqCst) == 0 {
            return Err("it waits for the next synchronisation".into());
        }
        self.transport.send(method, url, headers, body)
    }
}
