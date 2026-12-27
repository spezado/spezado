// SPDX-License-Identifier: AGPL-3.0-or-later
//! Starting from nothing, shared by `spezado` and `spezado-tray`: the workspace directory, a workspace for this device
//! if there is none, and the pairing code an app may give.

use std::path::{Path, PathBuf};

use kernoid_runtime::{
    error::{Context, Result},
    system,
};
use librotenado::PartyId;
use spezado_service::{KeyPlace, Workspace, new_id};

/// The workspace directory: the one given, else `SPEZADO_DIR`, else `spezado` in the data directory of the system.
pub fn directory(given: Option<PathBuf>) -> Result<PathBuf> {
    Ok(match given {
        Some(directory) => directory,
        None => match std::env::var_os("SPEZADO_DIR") {
            Some(directory) => directory.into(),
            None => system::data_dir().context("no data directory; give --dir")?.join("spezado"),
        },
    })
}

/// A workspace for this device in `directory`, if there is none yet.
pub fn ensure_workspace(directory: &Path) -> Result<()> {
    if !Workspace::exists(directory) {
        let device = format!("device-{}", uuid_suffix()).parse().expect("a valid device name");
        tell_key(&Workspace::create(directory, device)?, directory);
    }
    Ok(())
}

/// Says that the key of a workspace made just now is a file beside the books, if it is.
pub fn tell_key(workspace: &Workspace, directory: &Path) {
    if let Some(told) = key_beside(workspace.key_place(), directory) {
        eprintln!("{told}");
    }
}

fn key_beside(place: KeyPlace, directory: &Path) -> Option<String> {
    (place == KeyPlace::Workspace).then(|| {
        format!(
            "The key of this workspace is not in a key store but a file in {}: whoever has that folder can read the \
             books – protect it.",
            directory.display()
        )
    })
}

/// Says where a workspace of a version before 0.4 was left, when it was taken over just now.
pub fn tell_moved(workspace: &Workspace, directory: &Path) {
    if let Some(left) = workspace.moved() {
        eprintln!(
            "This workspace was taken over from an earlier version of spezado and is encrypted now. This device writes on \
             as {}. The old files are unencrypted, in {} – remove them once you have seen that your books are complete. \
             Books that were synchronised are on this device alone for now: `spezado sync start`, or an invitation from \
             a device that is.",
            workspace.device(),
            left.display()
        );
        tell_key(workspace, directory);
    }
}

/// A pairing code given in `SPEZADO_PAIRING_CODE` – by an app that starts `spezado serve` and pairs itself; at least
/// 16 letters, digits, `-` or `_`. In the environment rather than on the command line, where others could read it.
pub fn pairing_code_given() -> Result<Option<String>> {
    let Some(code) = std::env::var_os("SPEZADO_PAIRING_CODE") else { return Ok(None) };
    let code = code
        .into_string()
        .ok()
        .filter(|code| code.len() >= 16 && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    code.map(Some).context("SPEZADO_PAIRING_CODE: at least 16 letters, digits, - or _")
}

/// This computer's name, under which other devices find it.
pub fn host_name() -> String {
    system::host_name().unwrap_or_else(|| "localhost".to_owned())
}

/// Eight random hexadecimal digits, for a device name.
pub fn uuid_suffix() -> String {
    let id: PartyId = new_id();
    id.as_str()[id.as_str().len() - 8..].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_beside_the_books_is_told() {
        assert_eq!(key_beside(KeyPlace::Keychain, Path::new("books")), None);
        let told = key_beside(KeyPlace::Workspace, Path::new("books")).unwrap();
        assert!(told.contains("a file in books") && told.contains("protect it"), "{told}");
    }
}
