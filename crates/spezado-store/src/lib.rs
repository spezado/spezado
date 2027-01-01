// SPDX-License-Identifier: AGPL-3.0-or-later
//! Storage and synchronisation of spezado, on kernoid's spaces (`docs/sync.md`).
//!
//! Each set of books is a space: end-to-end encrypted, on this device alone until it is brought to a relay. A space of
//! books has two streams. The **books' stream** holds librotenado's events and nothing else. The **space stream** holds
//! what spezado needs to carry them ([`Carried`]): which stream the books are in, where the originals of documents are,
//! events taken over from elsewhere.
//!
//! On the device, a workspace is one database encrypted with SQLCipher and the originals beside it, each sealed with
//! its books' key. The database's key is in the key store of the operating system ([`KeyPlace`]). The store knows
//! nothing about accounting.

mod ahead;
mod folder;
mod sharing;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use kernoid_blob::FolderBlobs;
use kernoid_core::{
    SpaceId,
    log::{DeviceId, Event, Hlc},
};
use kernoid_crypt::{
    Domain,
    stream::{Roster, StreamId},
};
use kernoid_spaces::{
    SyncError,
    store::{
        Backend, Store as Database,
        rusqlite::{self, OptionalExtension, params},
        streams::Parent,
    },
    streams::Streams,
};
use librotenado::{BooksId, ContentHash, EventHash, EventSet};
use serde::{Deserialize, Serialize};

use folder::{DATABASE, ORIGINALS};

pub use ahead::{Ahead, HeldBack, Loaded};
pub use folder::KeyPlace;
pub use kernoid_crypt::RecoveryCode;
pub use sharing::{Member, Report, Rights, books_of_invitation};

/// What spezado's keys and signatures are made for: they open nothing of another program's.
pub const DOMAIN: Domain = Domain { label: "spezado/crypt", scheme: "spezado" };

/// Settings of spezado among those of the spaces.
const SETTING: &str = "spezado/";
/// How long a file that was read but not booked is kept, in seconds.
const STAGED: i64 = 7 * 24 * 60 * 60;

/// Why the store failed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The spaces: their database, the encryption, the relay.
    #[error(transparent)]
    Space(#[from] SyncError),
    /// The database.
    #[error("database: {0}")]
    Database(#[from] rusqlite::Error),
    /// The originals.
    #[error("originals: {0}")]
    Originals(#[from] kernoid_blob::BlobError),
    /// The file system.
    #[error("file system: {0}")]
    Io(#[from] std::io::Error),
    /// A stored event could not be read.
    #[error("stored event of books {books}: {error}")]
    Event {
        /// The books.
        books: BooksId,
        /// What was wrong.
        error: String,
    },
    /// A stored original does not have the hash it is stored under.
    #[error("the original {0} is damaged")]
    Damaged(ContentHash),
    /// The workspace's own files are not as they should be.
    #[error("{0}")]
    Folder(String),
    /// The key of the workspace is not where it was kept.
    #[error("the key of this workspace is not in {0} – without it the workspace cannot be read")]
    KeyMissing(String),
    /// The key store is there, but did not keep the key of a new workspace.
    #[error(
        "the key of the workspace could not be kept – {0}. No workspace was made; unlock the key store and try again. Or \
         start with SPEZADO_KEYCHAIN=0: the key is then a file in the workspace, and whoever has its folder can read the \
         books"
    )]
    KeyRefused(String),
    /// What was asked for does not go.
    #[error("{0}")]
    Refused(String),
}

impl From<kernoid_spaces::store::StoreError> for StoreError {
    fn from(error: kernoid_spaces::store::StoreError) -> Self {
        StoreError::Space(error.into())
    }
}

pub(crate) fn refused(message: impl std::fmt::Display) -> StoreError {
    StoreError::Refused(message.to_string())
}

/// What spezado writes into the space stream of books, beside the books themselves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Carried {
    /// The stream these books are in.
    BooksKept { books: BooksId, stream: StreamId },
    /// Where an original of the books is: the parts it is sealed in.
    OriginalKept { hash: ContentHash, parts: Vec<ContentHash> },
    /// Events of these books by devices that are not in the space – of a workspace before 0.4, or imported –, as JSON
    /// Lines in an original. The device that wrote this vouches for them; their hashes and chains stay as they were.
    EventsImported { parts: Vec<ContentHash> },
    /// What people call the device that wrote this.
    DeviceNamed { name: String },
    /// Who had the device that wrote this write these events: people on a server.
    WrittenFor { events: Vec<EventHash>, account: String, name: String },
}

/// A person a server writes for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    /// The identity of their account.
    pub account: String,
    /// Their name, as it was then.
    pub name: String,
}

/// Where one set of books is, read from its space stream.
#[derive(Debug, Clone)]
pub(crate) struct Kept {
    pub space: SpaceId,
    /// The books' stream.
    pub stream: StreamId,
    pub originals: BTreeMap<ContentHash, Vec<ContentHash>>,
    pub imported: Vec<Vec<ContentHash>>,
    pub names: BTreeMap<DeviceId, String>,
    /// For whom events were written, and the device that says so.
    pub authors: Arc<BTreeMap<EventHash, (DeviceId, Author)>>,
    /// What of this is dated too far ahead.
    pub ahead: Vec<Ahead>,
}

/// The store of a workspace.
pub struct Store {
    pub(crate) streams: Streams<Database>,
    pub(crate) books: BTreeMap<BooksId, Kept>,
    device: DeviceId,
    key: KeyPlace,
    moved: Option<PathBuf>,
    directory: PathBuf,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").field("device", &self.device).field("books", &self.books.len()).finish_non_exhaustive()
    }
}

impl Store {
    /// Whether `directory` holds a workspace – of this version, or of one before 0.4, which [`Store::open`] takes over.
    pub fn exists(directory: &Path) -> bool {
        folder::exists(directory)
    }

    /// The device of the workspace in `directory`, if there is one.
    pub fn device_in(directory: &Path) -> Result<Option<DeviceId>, StoreError> {
        folder::device_in(directory)
    }

    /// Makes a workspace in `directory` for `device`, its key kept in `key` – or, if the key store of the system does
    /// not take it, in the workspace.
    pub fn create(directory: &Path, device: DeviceId, key: KeyPlace) -> Result<Self, StoreError> {
        if let Some(device) = Self::device_in(directory)? {
            return Err(refused(format!("there is a workspace here already, of device {device}")));
        }
        let (info, secret) = folder::make(directory, device, key)?;
        Self::on(directory, info, &secret)
    }

    /// Opens the workspace in `directory`. One of a version before 0.4 is taken over first, its key kept in `key`; what
    /// it was is left beside it ([`Store::moved`]).
    pub fn open(directory: &Path, key: KeyPlace) -> Result<Self, StoreError> {
        let moved = folder::take_over(directory, key)?;
        let (info, secret) = folder::read(directory)?;
        Ok(Store { moved, ..Self::on(directory, info, &secret)? })
    }

    fn on(directory: &Path, info: folder::Folder, secret: &[u8; 32]) -> Result<Self, StoreError> {
        let database = Database::open_encrypted(&directory.join(DATABASE), secret)?;
        database.connection().execute_batch(
            "CREATE TABLE IF NOT EXISTS spezado_staged (
                hash TEXT PRIMARY KEY, bytes BLOB NOT NULL, at INTEGER NOT NULL
             ) STRICT;",
        )?;
        database.connection().execute("DELETE FROM spezado_staged WHERE at < ?1", [now_s() - STAGED])?;
        let blobs = Arc::new(FolderBlobs::open(&directory.join(ORIGINALS))?);
        // Booking never waits for the network: what was written goes with the next synchronisation.
        let streams = Streams::open(DOMAIN, info.device.clone(), database).with_blobs(blobs).sending_at_sync();
        let mut store = Store {
            streams,
            books: BTreeMap::new(),
            device: info.device,
            key: info.key_in,
            moved: None,
            directory: directory.to_path_buf(),
        };
        store.read_spaces()?;
        Ok(store)
    }

    /// Where a workspace of a version before 0.4 was left when it was taken over just now: unencrypted, to be removed
    /// by the person once the books are seen to be complete.
    pub fn moved(&self) -> Option<&Path> {
        self.moved.as_deref()
    }

    /// This device: the author of the events it writes.
    pub fn device(&self) -> &DeviceId {
        &self.device
    }

    /// The folder of the workspace.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Where the key of the workspace is.
    pub fn key_place(&self) -> KeyPlace {
        self.key
    }

    /// Reads anew what each space says about its books.
    pub(crate) fn read_spaces(&mut self) -> Result<(), StoreError> {
        let mut books: BTreeMap<BooksId, Kept> = BTreeMap::new();
        for space in self.streams.spaces()? {
            let Some((id, kept)) = self.read_space(&space)? else { continue };
            // Books here twice – of a workspace before 0.4 and joined since –: those at a relay.
            let local = self.streams.relay(&space)?.is_none();
            if !(local && books.contains_key(&id)) {
                books.insert(id, kept);
            }
        }
        self.books = books;
        Ok(())
    }

    /// What a space says about its books – with what it holds back, or books and originals would seem to be gone; none
    /// while it does not say which.
    pub(crate) fn read_space(&self, space: &SpaceId) -> Result<Option<(BooksId, Kept)>, StoreError> {
        let log = self.streams.log(space, &self.streams.space_stream(space)?)?;
        let ahead = ahead::of(&log.held_back);
        let log = log.all();
        let mut of = None;
        let (mut originals, mut imported) = (BTreeMap::new(), Vec::new());
        let (mut names, mut authors) = (BTreeMap::new(), BTreeMap::new());
        for (_, event) in log.ordered() {
            // What a later version writes is passed over.
            let Ok(carried) = event.payload::<Carried>() else { continue };
            match carried {
                // The first one counts: nobody moves the books of a space later.
                Carried::BooksKept { books, stream } => _ = of.get_or_insert((books, stream)),
                Carried::OriginalKept { hash, parts } => _ = originals.entry(hash).or_insert(parts),
                Carried::EventsImported { parts } => imported.push(parts),
                Carried::DeviceNamed { name } => _ = names.insert(event.device().clone(), name),
                Carried::WrittenFor { events, account, name } => {
                    for written in events {
                        let author = Author { account: account.clone(), name: name.clone() };
                        authors.entry(written).or_insert((event.device().clone(), author));
                    }
                }
            }
        }
        let authors = Arc::new(authors);
        Ok(of.map(|(books, stream)| {
            (books, Kept { space: space.clone(), stream, originals, imported, names, authors, ahead })
        }))
    }

    pub(crate) fn kept(&self, books: &BooksId) -> Result<&Kept, StoreError> {
        self.books.get(books).ok_or_else(|| refused(format!("no books {books} in the workspace")))
    }

    /// Writes something about books into their space stream, and notes it.
    pub(crate) fn carry(&mut self, space: &SpaceId, carried: &Carried) -> Result<(), StoreError> {
        let stream = self.streams.space_stream(space)?;
        self.streams.write(space, &stream, carried)?;
        Ok(())
    }

    /// The space of books, made if they are new: on this device alone.
    fn found(&mut self, books: &BooksId) -> Result<Kept, StoreError> {
        if let Some(kept) = self.books.get(books) {
            return Ok(kept.clone());
        }
        // The names of a roster are readable for its relay: this device's stays out of it.
        let (space, code) = self.streams.found_local(None, None)?;
        self.set_setting(None, &recovery_setting(&space), &code.to_string())?;
        let above = self.streams.space_stream(&space)?;
        let stream = self.streams.new_stream(&space, &Parent::Stream(above))?;
        self.carry(&space, &Carried::BooksKept { books: books.clone(), stream: stream.clone() })?;
        let kept = Kept {
            space,
            stream,
            originals: BTreeMap::new(),
            imported: vec![],
            names: BTreeMap::new(),
            authors: Arc::default(),
            ahead: vec![],
        };
        self.books.insert(books.clone(), kept.clone());
        Ok(kept)
    }

    /// The identities of all books in the store that have events.
    pub fn books(&self) -> impl Iterator<Item = &BooksId> {
        self.books.keys()
    }

    /// All events of a set of books: those of its stream and those taken over from elsewhere. An event that cannot be
    /// read is left out; the chain of its device then has a gap, which the review of the books names.
    ///
    /// Those dated too far ahead are among them, or the books would not add up, and are named apart; no clock follows them.
    pub fn load(&self, books: &BooksId) -> Result<Loaded, StoreError> {
        let kept = self.kept(books)?;
        let mut set = EventSet::new();
        let mut ahead = kept.ahead.clone();
        let mut latest: Option<Hlc> = None;
        let until = self.streams.relay(&kept.space)?.map(|_| ahead::limit());
        // Nobody speaks for a device of the space but itself.
        let roster = self.streams.roster(&kept.space)?;
        let own = devices_ever(&roster);
        for parts in &kept.imported {
            let bundle = self.streams.original(&kept.space, &kept.stream, parts)?;
            for line in bundle.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
                let Ok(event) = Event::read(line) else { continue };
                if own.contains(event.device()) {
                    continue;
                }
                // The space does not look into what was imported: the same limit for it.
                if until.is_some_and(|until| event.time.wall_ms > until) {
                    ahead.push(Ahead::new(ContentHash::of(line), &event.time));
                } else {
                    latest = latest.max(Some(event.time.clone()));
                }
                let _ = set.receive(line);
            }
        }
        let log = self.streams.log(&kept.space, &kept.stream)?;
        ahead.extend(ahead::of(&log.held_back));
        latest = latest.max(log.shown.latest().cloned());
        let log = log.all();
        for (hash, _) in log.ordered() {
            let _ = set.receive(log.canonical(&hash).expect("an event of the log"));
        }
        Ok(Loaded { events: set, latest, ahead })
    }

    /// Stores events this device wrote, each as `(books, canonical encoding)`, in one set of books or several, all or
    /// none. Books the store does not know are founded. The originals the events name are kept with their books. On a
    /// server, `author` is the person they are written for.
    pub fn append(&mut self, events: &[(BooksId, Vec<u8>)], author: Option<&Author>) -> Result<(), StoreError> {
        let mut batch = Vec::with_capacity(events.len());
        let mut written: BTreeMap<BooksId, Vec<EventHash>> = BTreeMap::new();
        for (books, canonical) in events {
            let kept = self.found(books)?;
            self.keep_originals(books, canonical)?;
            let event =
                Event::read(canonical).map_err(|e| StoreError::Event { books: books.clone(), error: e.to_string() })?;
            batch.push((kept.space, kept.stream, event));
            written.entry(books.clone()).or_default().push(ContentHash::of(canonical));
        }
        // Before the events: should this break off, a note names events that are not there, and none lacks its note.
        if let Some(author) = author {
            for (books, events) in written {
                self.note_author(&books, events, author)?;
            }
        }
        self.streams.write_events(&batch)?;
        self.forget_staged(events.iter().map(|(_, canonical)| canonical.as_slice()))
    }

    fn note_author(&mut self, books: &BooksId, events: Vec<EventHash>, author: &Author) -> Result<(), StoreError> {
        let Author { account, name } = author.clone();
        let space = self.kept(books)?.space.clone();
        self.carry(&space, &Carried::WrittenFor { events: events.clone(), account, name })?;
        let kept = self.books.get_mut(books).expect("kept");
        let authors = Arc::make_mut(&mut kept.authors);
        authors.extend(events.into_iter().map(|event| (event, (self.device.clone(), author.clone()))));
        Ok(())
    }

    /// For whom an event was written, as the device that wrote it says – none on a device of one's own.
    pub fn author(&self, books: &BooksId, event: &EventHash, device: &DeviceId) -> Option<&Author> {
        let (by, author) = self.books.get(books)?.authors.get(event)?;
        (by == device).then_some(author)
    }

    /// Takes over events of books that devices outside of their space wrote – exported from another workspace –, each in
    /// its canonical encoding. This device vouches for them.
    pub fn import(&mut self, books: &BooksId, events: &[&[u8]]) -> Result<(), StoreError> {
        if events.is_empty() {
            return Ok(());
        }
        let members = match self.books.get(books) {
            Some(kept) => devices_ever(&self.streams.roster(&kept.space)?),
            None => BTreeSet::new(),
        };
        for canonical in events {
            let event =
                Event::read(canonical).map_err(|e| StoreError::Event { books: books.clone(), error: e.to_string() })?;
            if *event.device() != self.device && members.contains(event.device()) {
                return Err(refused(format!(
                    "these events were written by {}, a device of these books: they come by synchronising",
                    event.device()
                )));
            }
            if *event.device() == self.device {
                return Err(refused(format!(
                    "these events were written by a device named {}, as this one is: import them into a workspace of \
                     another name (`spezado init --device <name>`)",
                    self.device
                )));
            }
        }
        let kept = self.found(books)?;
        for canonical in events {
            self.keep_originals(books, canonical)?;
        }
        let parts = self.streams.put_original(&kept.space, &kept.stream, &events.join(&b'\n'))?;
        self.carry(&kept.space, &Carried::EventsImported { parts: parts.clone() })?;
        self.books.get_mut(books).expect("just founded").imported.push(parts);
        self.forget_staged(events.iter().copied())
    }

    /// Keeps the originals an event names with its books: those read before, and those of other books here.
    fn keep_originals(&mut self, books: &BooksId, canonical: &[u8]) -> Result<(), StoreError> {
        for hash in named(canonical) {
            let kept = self.kept(books)?;
            if kept.originals.contains_key(&hash) {
                continue;
            }
            let (space, stream) = (kept.space.clone(), kept.stream.clone());
            let Some(bytes) = self.original(&hash)? else { continue };
            let parts = self.streams.put_original(&space, &stream, &bytes)?;
            self.carry(&space, &Carried::OriginalKept { hash, parts: parts.clone() })?;
            self.books.get_mut(books).expect("kept").originals.insert(hash, parts);
        }
        Ok(())
    }

    /// Forgets files that were read before and are kept with books now.
    fn forget_staged<'a>(&self, events: impl Iterator<Item = &'a [u8]>) -> Result<(), StoreError> {
        for hash in events.flat_map(named) {
            self.connection().execute("DELETE FROM spezado_staged WHERE hash = ?1", [hash.to_string()])?;
        }
        Ok(())
    }

    fn connection(&self) -> &rusqlite::Connection {
        self.streams.store().connection()
    }

    /// Keeps a file that was read until an event names it, which puts it with its books; one that is never booked is
    /// forgotten after a week. Returns its hash.
    pub fn put_original(&self, bytes: &[u8]) -> Result<ContentHash, StoreError> {
        let hash = ContentHash::of(bytes);
        if !self.books.values().any(|kept| kept.originals.contains_key(&hash)) {
            self.connection().execute(
                "INSERT INTO spezado_staged (hash, bytes, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (hash) DO UPDATE SET at = excluded.at",
                params![hash.to_string(), bytes, now_s()],
            )?;
        }
        Ok(hash)
    }

    /// The bytes of an original, if there is one here or at the relay of its books; checked against their hash.
    pub fn original(&self, hash: &ContentHash) -> Result<Option<Vec<u8>>, StoreError> {
        let staged = self
            .connection()
            .query_row("SELECT bytes FROM spezado_staged WHERE hash = ?1", [hash.to_string()], |row| row.get(0))
            .optional()?;
        let bytes: Vec<u8> = match staged {
            Some(bytes) => bytes,
            None => {
                let found = self.books.values().find_map(|kept| Some((kept, kept.originals.get(hash)?)));
                let Some((kept, parts)) = found else { return Ok(None) };
                self.streams.original(&kept.space, &kept.stream, parts)?
            }
        };
        if ContentHash::of(&bytes) != *hash {
            return Err(StoreError::Damaged(*hash));
        }
        Ok(Some(bytes))
    }

    /// A setting of a set of books, or of the workspace when `books` is none: on this device alone.
    pub fn setting(&self, books: Option<&BooksId>, key: &str) -> Result<Option<String>, StoreError> {
        let value = Backend::setting(self.streams.store(), None, &setting_key(books, key))?;
        Ok(value.filter(|value| !value.is_empty()))
    }

    /// Sets a setting of a set of books, or of the workspace when `books` is none; an empty value removes it.
    pub fn set_setting(&self, books: Option<&BooksId>, key: &str, value: &str) -> Result<(), StoreError> {
        Ok(Backend::set_setting(self.streams.store(), None, &setting_key(books, key), value)?)
    }
}

/// Seconds since 1970-01-01 UTC by the device's clock.
fn now_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

/// The names of all devices that are or were in a space.
fn devices_ever(roster: &Roster) -> BTreeSet<DeviceId> {
    let added = roster.records().iter().flat_map(|record| &record.add_devices);
    added.map(|device| device.device.clone()).collect()
}

fn setting_key(books: Option<&BooksId>, key: &str) -> String {
    format!("{SETTING}{}/{key}", books.map_or("", BooksId::as_str))
}

/// Where the recovery code of a space is kept until it is shown.
pub(crate) fn recovery_setting(space: &SpaceId) -> String {
    format!("recovery {space}")
}

/// The hashes a canonical event names, its predecessor's among them.
fn named(canonical: &[u8]) -> BTreeSet<ContentHash> {
    const PREFIX: &[u8] = b"\"sha256:";
    let mut hashes = BTreeSet::new();
    for at in canonical.windows(PREFIX.len()).enumerate().filter(|(_, w)| *w == PREFIX).map(|(at, _)| at + 1) {
        let hash = canonical.get(at..at + "sha256:".len() + 64).and_then(|text| std::str::from_utf8(text).ok());
        hashes.extend(hash.and_then(|text| text.parse::<ContentHash>().ok()));
    }
    hashes
}

#[cfg(test)]
mod tests;
