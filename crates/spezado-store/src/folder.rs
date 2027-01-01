// SPDX-License-Identifier: AGPL-3.0-or-later
//! The files of a workspace: `workspace.json` – its format, its device, where its key is –, `books.sqlite`, encrypted
//! with SQLCipher, and `sealed/`, the originals, sealed. And the way from a workspace before 0.4, which kept
//! `spezado.sqlite` and `originals/` unencrypted.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use kernoid_codec::hex;
use kernoid_core::log::DeviceId;
use kernoid_crypt::keystore;
use kernoid_spaces::store::rusqlite::{Connection, OpenFlags, OptionalExtension};
use librotenado::{BooksId, ContentHash};
use serde::{Deserialize, Serialize};

use super::{Store, StoreError, refused};

const INFO: &str = "workspace.json";
pub(crate) const DATABASE: &str = "books.sqlite";
pub(crate) const ORIGINALS: &str = "sealed";
/// The key, where it is kept in the workspace.
const KEY: &str = "workspace.key";
/// What this version reads and writes.
const FORMAT: u32 = 1;
/// The service of the workspaces' keys in the key store of the system.
const SERVICE: &str = "spezado";

const OLD_DATABASE: &str = "spezado.sqlite";
const OLD_ORIGINALS: &str = "originals";
/// Where a workspace before 0.4 is left.
const LEFT: &str = "before-0.4";
/// Where the new one is made meanwhile.
const TAKING_OVER: &str = "taking-over";

/// Where the key of a workspace is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyPlace {
    /// In the key store of the operating system – the Keychain, the Credential Manager, the Secret Service: a copy of
    /// the workspace alone reads as noise.
    Keychain,
    /// In a file of the workspace, readable for its user alone – where there is no key store. Whoever has the folder
    /// can read the books.
    Workspace,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Folder {
    format: u32,
    pub device: DeviceId,
    pub key_in: KeyPlace,
    /// Under which name the key is in the key store.
    key: String,
}

pub(crate) fn exists(directory: &Path) -> bool {
    directory.join(INFO).exists() || directory.join(OLD_DATABASE).exists()
}

pub(crate) fn device_in(directory: &Path) -> Result<Option<DeviceId>, StoreError> {
    if directory.join(INFO).exists() {
        return Ok(Some(info(directory)?.device));
    }
    if directory.join(OLD_DATABASE).exists() {
        return Ok(Some(Old::open(directory)?.device));
    }
    Ok(None)
}

fn info(directory: &Path) -> Result<Folder, StoreError> {
    let path = directory.join(INFO);
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)
        .map_err(|e| StoreError::Folder(format!("{} cannot be read: {e}", path.display())))?;
    if value["format"].as_u64() != Some(FORMAT.into()) {
        return Err(StoreError::Folder(format!(
            "{} was made by another version of spezado (format {}, this one reads {FORMAT}); it was left as it is",
            directory.display(),
            value["format"]
        )));
    }
    serde_json::from_value(value).map_err(|e| StoreError::Folder(format!("{} cannot be read: {e}", path.display())))
}

/// The workspace in `directory` and the key of its database.
pub(crate) fn read(directory: &Path) -> Result<(Folder, [u8; 32]), StoreError> {
    let info = info(directory)?;
    let (kept, place) = match info.key_in {
        KeyPlace::Keychain => {
            let place = "the key store of this system";
            (keystore::get(SERVICE, &info.key).map_err(|e| StoreError::Folder(format!("{place}: {e}")))?, place.into())
        }
        KeyPlace::Workspace => {
            let path = directory.join(KEY);
            let text = match fs::read_to_string(&path) {
                Ok(text) => Some(text),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            };
            (text.and_then(|text| hex::decode(text.trim()).ok()), path.display().to_string())
        }
    };
    let secret = kept.and_then(|secret| secret.try_into().ok()).ok_or(StoreError::KeyMissing(place))?;
    Ok((info, secret))
}

/// Where a new key is once `keep` gave it to the key store and read it back. Only where there is no key store does it go
/// into the workspace: one that stayed locked, refused or failed is an error, as nobody agreed to a key beside the books.
fn place(secret: &[u8], keep: impl FnOnce() -> keystore::Result<Option<Vec<u8>>>) -> Result<KeyPlace, StoreError> {
    match keep() {
        Ok(Some(kept)) if kept == secret => Ok(KeyPlace::Keychain),
        Ok(_) => Err(StoreError::KeyRefused("the key store gave back something else".into())),
        Err(keystore::Error::Unreachable(_)) => Ok(KeyPlace::Workspace),
        Err(error) => Err(StoreError::KeyRefused(error.to_string())),
    }
}

/// The files of a new workspace, without its database; the key goes where it can be kept.
pub(crate) fn make(directory: &Path, device: DeviceId, key: KeyPlace) -> Result<(Folder, [u8; 32]), StoreError> {
    fs::create_dir_all(directory)?;
    let secret: [u8; 32] = kernoid_core::random();
    let name = format!("workspace {}", hex::encode(kernoid_core::random::<16>()));
    let key_in = match key {
        KeyPlace::Keychain => place(&secret, || {
            keystore::set(SERVICE, &name, &secret)?;
            // It is kept: a key store that goes away now is not one there never was.
            keystore::get(SERVICE, &name).map_err(|e| keystore::Error::Other(e.to_string()))
        })?,
        KeyPlace::Workspace => KeyPlace::Workspace,
    };
    if key_in == KeyPlace::Workspace {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(directory.join(KEY))?.write_all(hex::encode(secret).as_bytes())?;
    }
    let info = Folder { format: FORMAT, device, key_in, key: name };
    fs::write(directory.join(INFO), serde_json::to_vec_pretty(&info).expect("JSON"))?;
    Ok((info, secret))
}

/// A workspace of a version before 0.4, only read.
struct Old {
    connection: Connection,
    originals: PathBuf,
    device: DeviceId,
}

impl Old {
    fn open(directory: &Path) -> Result<Self, StoreError> {
        let connection = Connection::open_with_flags(directory.join(OLD_DATABASE), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let device: Option<String> = connection
            .query_row("SELECT value FROM settings WHERE books = '' AND key = 'device'", [], |row| row.get(0))
            .optional()?;
        let device = device
            .and_then(|device| device.parse().ok())
            .ok_or_else(|| StoreError::Folder(format!("{} names no device", directory.join(OLD_DATABASE).display())))?;
        Ok(Old { connection, originals: directory.join(OLD_ORIGINALS), device })
    }

    fn events(&self) -> Result<BTreeMap<BooksId, Vec<Vec<u8>>>, StoreError> {
        let mut statement = self.connection.prepare("SELECT books, canonical FROM events ORDER BY books, hash")?;
        let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)))?;
        let mut events: BTreeMap<BooksId, Vec<Vec<u8>>> = BTreeMap::new();
        for row in rows {
            let (books, canonical) = row?;
            let books = books.parse().map_err(|_| StoreError::Folder(format!("{books:?} is not books")))?;
            events.entry(books).or_default().push(canonical);
        }
        Ok(events)
    }

    fn settings(&self) -> Result<Vec<(String, String, String)>, StoreError> {
        let mut statement = self.connection.prepare("SELECT books, key, value FROM settings")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn originals(&self) -> Result<Vec<Vec<u8>>, StoreError> {
        let mut originals = Vec::new();
        if !self.originals.exists() {
            return Ok(originals);
        }
        for entry in fs::read_dir(&self.originals)? {
            let path = entry?.path();
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().replace('-', ":");
            let Ok(hash) = name.parse::<ContentHash>() else { continue };
            let bytes = fs::read(&path)?;
            if ContentHash::of(&bytes) != hash {
                return Err(StoreError::Damaged(hash));
            }
            originals.push(bytes);
        }
        Ok(originals)
    }
}

/// Takes over a workspace of a version before 0.4, if `directory` holds one: its books, originals and settings go into a
/// new one, event by event as they were; the device writes on under a new name, since its chain in the new streams begins
/// anew. The old files are moved aside, nothing is removed. How books were synchronised is not taken over: they
/// are on this device alone afterwards. Returns where the old files are.
pub(crate) fn take_over(directory: &Path, key: KeyPlace) -> Result<Option<PathBuf>, StoreError> {
    if !directory.join(OLD_DATABASE).exists() {
        return Ok(None);
    }
    if !directory.join(INFO).exists() {
        let old = Old::open(directory)?;
        let making = directory.join(TAKING_OVER);
        if making.exists() {
            // Of a try that broke off; the old workspace is whole.
            fs::remove_dir_all(&making)?;
        }
        let events = old.events()?;
        let name = next_name(&old.device)?;
        let mut store = Store::create(&making, name, key)?;
        for original in old.originals()? {
            store.put_original(&original)?;
        }
        for (books, events) in &events {
            let lines: Vec<&[u8]> = events.iter().map(Vec::as_slice).collect();
            store.import(books, &lines)?;
        }
        for (books, key, value) in old.settings()? {
            let books = if books.is_empty() { None } else { Some(books.parse().map_err(|_| refused(&books))?) };
            if !matches!(key.as_str(), "device" | "sync" | "joining") {
                store.set_setting(books.as_ref(), &key, &value)?;
            }
        }
        for (books, events) in &events {
            let whole = store.load(books)?;
            if whole.events.len() != events.len() {
                return Err(StoreError::Folder(format!(
                    "{} of {} events of the books {books} could be taken over; nothing was changed",
                    whole.events.len(),
                    events.len()
                )));
            }
        }
        drop((store, old));
        // The info last: with it, the new workspace is there.
        for name in [ORIGINALS, KEY, DATABASE, INFO] {
            if making.join(name).exists() {
                fs::rename(making.join(name), directory.join(name))?;
            }
        }
        fs::remove_dir_all(&making)?;
    }
    let left = directory.join(LEFT);
    fs::create_dir_all(&left)?;
    // The database last: while it is there, the move is not done.
    for name in [OLD_ORIGINALS, "spezado.sqlite-wal", "spezado.sqlite-shm", OLD_DATABASE] {
        if directory.join(name).exists() {
            fs::rename(directory.join(name), left.join(name))?;
        }
    }
    Ok(Some(left))
}

/// `laptop` → `laptop-2`.
fn next_name(device: &DeviceId) -> Result<DeviceId, StoreError> {
    let stem: String = device.as_str().chars().take(62).collect();
    format!("{stem}-2").parse().map_err(|_| StoreError::Folder(format!("no new name for the device {device}")))
}

#[cfg(test)]
mod tests {
    use super::{KeyPlace, StoreError, keystore::Error, place};

    #[test]
    fn the_key_is_beside_the_books_only_without_a_key_store() {
        let key = [7; 32];
        assert_eq!(place(&key, || Ok(Some(key.to_vec()))).unwrap(), KeyPlace::Keychain);
        for none in ["no bus", "no collection to keep a secret in"] {
            assert_eq!(place(&key, || Err(Error::Unreachable(none.into()))).unwrap(), KeyPlace::Workspace);
        }
        for failed in [
            Err(Error::Refused("it stayed locked".into())),
            Err(Error::Other("no secret in the answer".into())),
            Ok(None),
            Ok(Some(vec![1])),
        ] {
            let error = place(&key, || failed).unwrap_err();
            assert!(matches!(&error, StoreError::KeyRefused(_)) && error.to_string().contains("SPEZADO_KEYCHAIN=0"));
        }
    }
}
