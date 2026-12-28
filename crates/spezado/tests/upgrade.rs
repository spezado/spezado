// SPDX-License-Identifier: AGPL-3.0-or-later
//! A workspace the program of the release 0.3.0 wrote – bookings, a reversal, an e-invoice with its original, a closed
//! quarter –, opened by this one: it says the same of it as 0.3.0 did, event for event, and writes on.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/before-0.4");

/// A temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// What the program says, and what it says beside that.
fn spezado(folder: &Path, arguments: &[&str]) -> (String, String) {
    let ended = Command::new(env!("CARGO_BIN_EXE_spezado"))
        .arg("--dir")
        .arg(folder)
        .args(arguments)
        .env("SPEZADO_KEYCHAIN", "0")
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    let (said, beside) = (text(ended.stdout), text(ended.stderr));
    assert!(ended.status.success(), "{arguments:?}: {beside}");
    (said, beside)
}

#[test]
fn a_workspace_of_0_3_is_taken_over_whole() {
    let scratch = Scratch(std::env::temp_dir().join(format!("spezado-upgrade-{}", std::process::id())));
    let folder = &scratch.0;
    let _ = fs::remove_dir_all(folder);
    copy(&Path::new(DATA).join("workspace"), folder);
    let before = |what: &str| fs::read_to_string(format!("{DATA}/{what}.txt")).unwrap();

    let (journal, told) = spezado(folder, &["journal"]);
    assert!(told.contains("taken over") && told.contains("laptop-2") && told.contains("before-0.4"), "{told}");
    assert_eq!(journal, before("journal"));
    assert_eq!(spezado(folder, &["balance"]).0, before("balance"));
    // The events themselves, with their devices and stamps: nothing was written anew.
    let (events, told) = spezado(folder, &["export"]);
    assert_eq!((events, told), (before("export"), String::new()), "and it is told once");

    // The old files are aside, whole; what is there now is encrypted.
    let left = folder.join("before-0.4");
    assert!(!folder.join("spezado.sqlite").exists() && !folder.join("originals").exists());
    assert!(fs::read(left.join("spezado.sqlite")).unwrap().starts_with(b"SQLite format 3"));
    assert!(!fs::read(folder.join("books.sqlite")).unwrap().starts_with(b"SQLite format 3"));

    // It writes on, but not in the quarter 0.3 closed.
    let paper = |date| ["book", "--date", date, "--text", "Paper", "4930=12.40", "1200=-12.40"];
    let refused =
        Command::new(env!("CARGO_BIN_EXE_spezado")).arg("--dir").arg(folder).args(paper("2026-03-30")).output();
    assert!(!refused.unwrap().status.success(), "closed until 31 March");
    spezado(folder, &paper("2026-04-02"));
    let (journal, _) = spezado(folder, &["journal"]);
    assert!(journal.starts_with(&before("journal")) && journal.contains("2026-04-02  Paper"), "{journal}");
    let (review, _) = spezado(folder, &["check"]);
    assert!(!review.contains("sha256:"), "nothing to review: {review}");
}
