// SPDX-License-Identifier: AGPL-3.0-or-later
//! The command line, kept as test data, so that nothing people and scripts use goes or changes unnoticed.

use std::{ffi::OsString, fmt::Write as _};

use kernoid_runtime::cli::program;

use super::{Cli, arguments};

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
