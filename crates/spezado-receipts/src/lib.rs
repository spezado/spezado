// SPDX-License-Identifier: AGPL-3.0-or-later
//! The archive of receipts, on [aktujo](https://aktujo.dev): what is photographed or comes as a PDF is kept, read –
//! text layer or OCR –, recognised, found again by its words, and locked while the law wants it kept.
//!
//! Each set of books has a space of its own in the archive of the workspace. The archive stays on the device: the books
//! carry their originals themselves, encrypted, to every device that has them, and each fills its archive from there –
//! so that one invitation gives the books and their receipts.

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use aktujo_rules::{Recogniser, Rules};
use aktujo_service::{
    AppError, Document, Extraction, KeyError, KeyStore, Kind, NewFile, ReadState, Reader, Search, Value, Worker,
    Workspace,
};
pub use aktujo_service::{Sha256Hash, SpaceId, work_apart, works_apart};

mod vat;

pub use vat::Vat;

/// How often whoever waits for a file to be read looks whether it is.
const LOOK: Duration = Duration::from_millis(20);
/// How long a file that no books name is kept: a week, as long as spezado keeps what was read and not booked.
const UNBOOKED_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// Why the archive failed.
#[derive(Debug, thiserror::Error)]
#[error("the archive of receipts: {0}")]
pub struct ReceiptError(String);

impl From<AppError> for ReceiptError {
    fn from(error: AppError) -> Self {
        ReceiptError(error.to_string())
    }
}

/// What was read from a receipt: suggestions, each to be checked by a person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// Whether it calls itself an invoice; else it is a receipt.
    pub invoice: bool,
    /// Who wrote it.
    pub issuer: Option<String>,
    /// Its number.
    pub number: Option<String>,
    /// Its date, `YYYY-MM-DD`.
    pub date: Option<String>,
    /// The total in hundredths, and its currency.
    pub total: Option<(i128, String)>,
    /// How the total divides by rates of VAT; empty unless its parts add up to the total.
    pub vat: Vec<Vat>,
}

/// The kinds of documents recognised.
fn kinds() -> Vec<Kind> {
    serde_json::from_str(include_str!("kinds.json")).expect("the kinds of this build")
}

/// The media types that are read and kept in the archive: PDFs and pictures.
pub fn is_readable(media_type: &str) -> bool {
    matches!(media_type, "application/pdf" | "image/png" | "image/jpeg" | "image/tiff")
}

/// The one key of the archive, which its workspace keeps.
struct OneKey([u8; 32]);

impl KeyStore for OneKey {
    fn get(&self, _name: &str) -> Result<Option<[u8; 32]>, KeyError> {
        Ok(Some(self.0))
    }

    fn set(&self, _name: &str, _secret: &[u8; 32]) -> Result<(), KeyError> {
        Err(KeyError("the key of the archive is the workspace's".into()))
    }
}

/// Where files are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadIn {
    /// In a process of its own for each, with limits: the program itself, started again. It has to call [`work_apart`]
    /// first in its `main`, or the archive does not open.
    #[default]
    OwnProcess,
    /// Where the program runs, for tests: **a file made for it can take the program down**.
    ThisProcess,
}

/// The archive. What it takes in is read in the background, what takes long after the rest.
#[derive(Debug)]
pub struct Receipts {
    worker: Worker,
    archive: Arc<Mutex<Workspace>>,
}

/// Reading has ended when the archive closes, also where a runtime of tokio runs, as in the server: there the worker
/// alone would only be told to stop. The archive is a folder of this device's and needs no runtime, so nothing waits
/// for the other.
impl Drop for Receipts {
    fn drop(&mut self) {
        self.worker.stop();
    }
}

fn find<'a>(archive: &'a Workspace, space: &SpaceId, hash: &Sha256Hash) -> Result<Option<&'a Document>, ReceiptError> {
    let documents = archive.documents(space)?;
    Ok(documents.into_iter().find(|d| d.versions.iter().any(|v| v.original.hash == *hash)))
}

fn waiting(state: ReadState) -> bool {
    matches!(state, ReadState::Waiting | ReadState::Reading)
}

/// Looks until `done` or for as long as `patience`; whether it was done.
fn wait_until(patience: Duration, done: impl Fn() -> Result<bool, ReceiptError>) -> Result<bool, ReceiptError> {
    let start = Instant::now();
    loop {
        if done()? {
            return Ok(true);
        }
        if start.elapsed() >= patience {
            return Ok(false);
        }
        std::thread::sleep(LOOK);
    }
}

impl Receipts {
    /// Opens the archive in `folder`, or makes it, encrypted with `key`, and begins to read what waits.
    pub fn open(folder: &Path, key: [u8; 32], read_in: ReadIn) -> Result<Self, ReceiptError> {
        let reader = match read_in {
            ReadIn::OwnProcess => Reader::builtin()?,
            ReadIn::ThisProcess => Reader::in_process()?,
        };
        let archive = Arc::new(Mutex::new(Workspace::open(folder, &OneKey(key))?));
        Ok(Receipts { worker: Worker::start(archive.clone(), reader), archive })
    }

    fn archive(&self) -> MutexGuard<'_, Workspace> {
        self.archive.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The space of the books `books`; made if there is none.
    pub fn space(&self, books: &str) -> Result<SpaceId, ReceiptError> {
        let mut archive = self.archive();
        if let Some(space) = archive.spaces()?.into_iter().find(|s| s.name.as_deref() == Some(books)) {
            return Ok(space.id);
        }
        let space = archive.found_space(books)?;
        archive.import_kinds(&space, kinds())?;
        Ok(space)
    }

    /// Whether the archive holds a file.
    pub fn holds(&self, space: &SpaceId, hash: &Sha256Hash) -> Result<bool, ReceiptError> {
        Ok(find(&self.archive(), space, hash)?.is_some())
    }

    /// Takes a file into the archive, to be read; the same file twice is one document.
    pub fn take(&self, space: &SpaceId, name: &str, media_type: &str, bytes: &[u8]) -> Result<(), ReceiptError> {
        let name = if name.trim().is_empty() { "receipt" } else { name };
        {
            let mut archive = self.archive();
            let added = archive.add_document(space, NewFile { name, media_type, bytes })?;
            // One let go before and read in again.
            if archive.document(space, &added.document)?.trashed {
                archive.restore(space, &added.document)?;
            }
        }
        self.worker.wake();
        Ok(())
    }

    /// Whether the file `hash` waits to be read, or is being read.
    pub fn waits(&self, space: &SpaceId, hash: &Sha256Hash) -> Result<bool, ReceiptError> {
        let archive = self.archive();
        let Some(document) = find(&archive, space, hash)? else { return Ok(false) };
        Ok(waiting(archive.read_state(space, &document.id)?))
    }

    /// Reads what waits for at most `patience`; whether all is read. The rest is read in the background.
    pub fn read_all(&self, patience: Duration) -> Result<bool, ReceiptError> {
        self.worker.wake();
        wait_until(patience, || {
            let archive = self.archive();
            for space in archive.spaces()? {
                for document in archive.documents(&space.id)? {
                    if !document.trashed && waiting(archive.read_state(&space.id, &document.id)?) {
                        return Ok(false);
                    }
                }
            }
            Ok(true)
        })
    }

    /// What was recognised in the file `hash` with rates of VAT in percent that may apply, once it is read; none if it
    /// cannot be read, or not within `patience`.
    pub fn read(
        &self,
        space: &SpaceId,
        hash: &Sha256Hash,
        rates: &[u32],
        patience: Duration,
    ) -> Result<Option<Reading>, ReceiptError> {
        if !wait_until(patience, || Ok(!self.waits(space, hash)?))? {
            return Ok(None);
        }
        let archive = self.archive();
        let Some(document) = find(&archive, space, hash)? else { return Ok(None) };
        let text = archive.read_text(space, &document.id)?;
        Ok(text.filter(|text| text.words() > 0).map(|text| recognise(&text, rates)))
    }

    /// Locks a file that is kept for the books, with the reason shown. One locked already stays as it is.
    pub fn keep(&self, space: &SpaceId, hash: &Sha256Hash, reason: &str) -> Result<(), ReceiptError> {
        let mut archive = self.archive();
        if let Some(document) = find(&archive, space, hash)?
            && !document.is_locked()
        {
            let id = document.id.clone();
            archive.lock(space, &id, reason, Some(false))?;
        }
        Ok(())
    }

    /// Lets go of files taken in more than a week before `now_ms` and never locked: read, and not recorded in the books.
    pub fn sweep(&self, space: &SpaceId, now_ms: u64) -> Result<usize, ReceiptError> {
        let old = |d: &&Document| !d.is_locked() && d.added.wall_ms + UNBOOKED_MS < now_ms;
        let mut archive = self.archive();
        let ids: Vec<_> = archive.documents(space)?.into_iter().filter(old).map(|d| d.id.clone()).collect();
        for id in &ids {
            archive.trash(space, id)?;
            archive.purge(space, id)?;
        }
        Ok(ids.len())
    }

    /// The files whose name, fields or text hold `words` – aktujo's query language: `"two words"`, `-without`,
    /// `one OR other`, `issuer:city`, `date:2026-07` –, with the words around what was found.
    pub fn search(&self, space: &SpaceId, words: &str) -> Result<BTreeMap<Sha256Hash, String>, ReceiptError> {
        let search = Search { words: words.to_owned(), spaces: vec![space.clone()], ..Search::default() };
        let archive = self.archive();
        let mut found = BTreeMap::new();
        for hit in archive.search(&search)? {
            let hash = archive.document(space, &hit.document)?.versions[0].original.hash;
            found.insert(hash, hit.excerpt.iter().map(|part| part.text.as_str()).collect());
        }
        Ok(found)
    }
}

/// What a text says as a receipt.
fn recognise(text: &Extraction, rates: &[u32]) -> Reading {
    let kinds = kinds();
    let mut found = Rules::default().recognise(&kinds, text, None);
    if found.kind.is_none() {
        found = Rules::default().recognise(&kinds, text, Some("receipt"));
    }
    let value = |key: &str| found.fields.iter().find(|f| f.key == key).map(|f| &f.value);
    let words = |key: &str| match value(key) {
        Some(Value::Text(text)) => Some(text.clone()),
        _ => None,
    };
    let total = match value("total") {
        Some(Value::Money { amount, currency }) => vat::cents(amount).map(|cents| (cents, currency.clone())),
        _ => None,
    };
    Reading {
        invoice: found.kind.as_ref().is_some_and(|k| k.kind == "invoice"),
        issuer: words("issuer"),
        number: words("number"),
        date: match value("date") {
            Some(Value::Date(date)) => Some(date.clone()),
            _ => None,
        },
        vat: total.as_ref().map(|(total, _)| vat::divide(text, *total, rates)).unwrap_or_default(),
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server drops its workspace in its runtime, and the program ends after it.
    #[test]
    fn dropped_in_a_runtime_reading_has_ended_all_the_same() {
        let folder = std::env::temp_dir().join(format!("spezado-receipts-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let receipts = Receipts::open(&folder, [7; 32], ReadIn::ThisProcess).unwrap();
        let space = receipts.space("books").unwrap();
        receipts.take(&space, "photo.jpg", "image/jpeg", include_bytes!("../tests/data/receipt.jpg")).unwrap();
        let archive = Arc::downgrade(&receipts.archive);
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let context = runtime.enter();
        drop(receipts);
        assert!(archive.upgrade().is_none(), "nobody holds the archive any more");
        drop(context);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
