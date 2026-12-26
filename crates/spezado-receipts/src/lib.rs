// SPDX-License-Identifier: AGPL-3.0-or-later
//! The archive of receipts, on [aktujo](https://aktujo.dev): what is photographed or comes as a PDF is kept, read –
//! text layer or OCR –, recognised, found again by its words, and locked while the law wants it kept.
//!
//! Each set of books has a space of its own in the archive of the workspace. The archive stays on the device: the books
//! carry their originals themselves, encrypted, to every device that has them, and each fills its archive from there –
//! so that one invitation gives the books and their receipts.

use std::{collections::BTreeMap, path::Path, sync::Arc};

use aktujo_rules::{Recogniser, Rules};
use aktujo_service::{AppError, Document, KeyError, KeyStore, Kind, NewFile, ReadState, Search, Value, Workspace};
pub use aktujo_service::{Extraction, Job, Reader, Sha256Hash, SpaceId};

mod vat;

pub use vat::Vat;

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

/// The archive.
#[derive(Debug)]
pub struct Receipts {
    archive: Workspace,
    reader: Arc<Reader>,
}

impl Receipts {
    /// Opens the archive in `folder`, or makes it, encrypted with `key`.
    pub fn open(folder: &Path, key: [u8; 32]) -> Result<Self, ReceiptError> {
        Ok(Receipts { archive: Workspace::open(folder, &OneKey(key))?, reader: Arc::new(Reader::builtin()?) })
    }

    /// The space of the books `books`; made if there is none.
    pub fn space(&mut self, books: &str) -> Result<SpaceId, ReceiptError> {
        if let Some(space) = self.archive.spaces()?.into_iter().find(|s| s.name.as_deref() == Some(books)) {
            return Ok(space.id);
        }
        let space = self.archive.found_space(books)?;
        self.archive.import_kinds(&space, kinds())?;
        Ok(space)
    }

    /// What reads: shared, so that reading needs no hold of the archive.
    pub fn reader(&self) -> Arc<Reader> {
        self.reader.clone()
    }

    fn find(&self, space: &SpaceId, hash: &Sha256Hash) -> Result<Option<&Document>, ReceiptError> {
        let documents = self.archive.documents(space)?;
        Ok(documents.into_iter().find(|d| d.versions.iter().any(|v| v.original.hash == *hash)))
    }

    /// Whether the archive holds a file.
    pub fn holds(&self, space: &SpaceId, hash: &Sha256Hash) -> Result<bool, ReceiptError> {
        Ok(self.find(space, hash)?.is_some())
    }

    /// Takes a file into the archive; the same file twice is one document.
    pub fn take(&mut self, space: &SpaceId, name: &str, media_type: &str, bytes: &[u8]) -> Result<(), ReceiptError> {
        let name = if name.trim().is_empty() { "receipt" } else { name };
        let added = self.archive.add_document(space, NewFile { name, media_type, bytes })?;
        // One let go before and read in again.
        if self.archive.document(space, &added.document)?.trashed {
            self.archive.restore(space, &added.document)?;
        }
        Ok(())
    }

    /// The next file that waits to be read. Read it with [`Receipts::reader`], outside the archive, and hand the result
    /// to [`Receipts::finish`].
    pub fn next_to_read(&mut self) -> Result<Option<Job>, ReceiptError> {
        Ok(self.archive.next_to_read(self.reader.ocr())?)
    }

    /// Keeps what reading a file gave.
    pub fn finish(&mut self, job: Job, result: Result<Extraction, String>) -> Result<(), ReceiptError> {
        Ok(self.archive.finish_reading(job, result, &self.reader)?)
    }

    /// Whether the file `hash` waits to be read.
    pub fn waits(&self, space: &SpaceId, hash: &Sha256Hash) -> Result<bool, ReceiptError> {
        let Some(document) = self.find(space, hash)? else { return Ok(false) };
        Ok(matches!(self.archive.read_state(space, &document.id)?, ReadState::Waiting | ReadState::Reading))
    }

    /// Reads what waits until the file `hash` is read, and says what was recognised in it with rates of VAT in percent
    /// that may apply; none if it cannot be read.
    pub fn read(&mut self, space: &SpaceId, hash: &Sha256Hash, rates: &[u32]) -> Result<Option<Reading>, ReceiptError> {
        loop {
            let Some(document) = self.find(space, hash)? else { return Ok(None) };
            let id = document.id.clone();
            match self.archive.read_state(space, &id)? {
                ReadState::Done => {
                    let text = self.archive.read_text(space, &id)?;
                    return Ok(text.filter(|text| text.words() > 0).map(|text| recognise(&text, rates)));
                }
                ReadState::Failed => return Ok(None),
                ReadState::Waiting | ReadState::Reading => {}
            }
            let Some(job) = self.next_to_read()? else { return Ok(None) };
            let result = self.reader.read(&job);
            self.finish(job, result)?;
        }
    }

    /// Locks a file that is kept for the books, with the reason shown. One locked already stays as it is.
    pub fn keep(&mut self, space: &SpaceId, hash: &Sha256Hash, reason: &str) -> Result<(), ReceiptError> {
        if let Some(document) = self.find(space, hash)?
            && !document.is_locked()
        {
            let id = document.id.clone();
            self.archive.lock(space, &id, reason, Some(false))?;
        }
        Ok(())
    }

    /// Lets go of files taken in more than a week before `now_ms` and never locked: read, and not recorded in the books.
    pub fn sweep(&mut self, space: &SpaceId, now_ms: u64) -> Result<usize, ReceiptError> {
        let old = |d: &&Document| !d.is_locked() && d.added.wall_ms + UNBOOKED_MS < now_ms;
        let ids: Vec<_> = self.archive.documents(space)?.into_iter().filter(old).map(|d| d.id.clone()).collect();
        for id in &ids {
            self.archive.trash(space, id)?;
            self.archive.purge(space, id)?;
        }
        Ok(ids.len())
    }

    /// The files whose name, fields or text hold `words` – aktujo's query language: `"two words"`, `-without`,
    /// `one OR other`, `issuer:city`, `date:2026-07` –, with the words around what was found.
    pub fn search(&self, space: &SpaceId, words: &str) -> Result<BTreeMap<Sha256Hash, String>, ReceiptError> {
        let search = Search { words: words.to_owned(), spaces: vec![space.clone()], ..Search::default() };
        let mut found = BTreeMap::new();
        for hit in self.archive.search(&search)? {
            let hash = self.archive.document(space, &hit.document)?.versions[0].original.hash;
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
