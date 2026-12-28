// SPDX-License-Identifier: AGPL-3.0-or-later
//! The command line, kept as test data, so that nothing people and scripts use goes or changes unnoticed.

use std::{ffi::OsString, fmt::Write as _, path::Path};

use kernoid_runtime::cli::program;
use spezado_service::{KeyPlace, Workspace};

use super::{Cli, arguments, licenses, not_opened};

/// Every command with its arguments, without `tray`, which only a build with that feature has.
fn outline() -> String {
    let all = program::<Cli>("spezado").outline();
    let mut command = "";
    let mut kept = String::new();
    for line in all.lines() {
        if !line.starts_with(' ') {
            command = line;
        }
        if command != "tray" {
            writeln!(kept, "{line}").unwrap();
        }
    }
    kept
}

/// What `line` is read as: words separated by spaces.
fn read(line: &str) -> String {
    match arguments(line.split(' ').filter(|word| !word.is_empty()).map(OsString::from).collect()) {
        Ok(read) => format!("{read:?}"),
        Err(stop) => format!("exit {}", stop.code),
    }
}

/// The command line as it is now, for `testdata/`: `UPDATE_TESTDATA=1 cargo test -p spezado command_line`.
#[test]
fn the_command_line_is_the_kept_one() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata");
    let (outlines, cases) = (format!("{folder}/command-line.txt"), format!("{folder}/command-line-cases.txt"));
    let kept = std::fs::read_to_string(&cases).unwrap();
    let mut now = String::new();
    for line in kept.lines() {
        match line.split_once('\t').map_or(line, |(arguments, _)| arguments) {
            comment if comment.starts_with('#') => writeln!(now, "{comment}").unwrap(),
            arguments => writeln!(now, "{arguments}\t{}", read(arguments)).unwrap(),
        }
    }
    if std::env::var_os("UPDATE_TESTDATA").is_some() {
        std::fs::write(&outlines, outline()).unwrap();
        std::fs::write(&cases, &now).unwrap();
    }
    assert_eq!(outline(), std::fs::read_to_string(&outlines).unwrap());
    for (kept, now) in kept.lines().zip(now.lines()) {
        assert_eq!(kept, now);
    }
}

#[test]
fn only_a_missing_workspace_is_to_be_created() {
    let folder = std::env::temp_dir().join(format!("spezado-not-opened-{}", std::process::id()));
    let told = |folder: &Path| format!("{:#}", not_opened(Workspace::open(folder).err().unwrap(), Path::new("books")));
    assert_eq!(told(&folder), "books – create one with `spezado init`: no workspace here yet");
    drop(Workspace::create_with(&folder, "laptop".parse().unwrap(), KeyPlace::Workspace).unwrap());
    std::fs::remove_file(folder.join("workspace.key")).unwrap();
    let without_key = told(&folder);
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(without_key.starts_with("books: the key of this workspace is not in "), "{without_key}");
}

#[test]
fn it_brings_the_licences_of_what_is_in_it() {
    let all = licenses();
    let has = |name: &str| all.lines().any(|line| line == name);
    for name in ["Rust's standard library", "tokio", "tract-core", "Domitian", "OpenSSL", "krilla"] {
        assert!(has(name), "{name}");
    }
    assert_eq!(has("svelte"), spezado_api::web_licenses().is_some());
}
