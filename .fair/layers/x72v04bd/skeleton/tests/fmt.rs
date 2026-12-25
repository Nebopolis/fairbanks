//! The `design fmt` command over design files on disk.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{By, Disk, Exit, Processes, Run, Runner as _, Scratch, WholeFile as _};

const LOOSE: &str = "# fair\nenum a = x|y\nfn f(v: a) → int = 1\n";

/// The longest a run of `design fmt` takes.
const BOUND: Duration = Duration::from_secs(60);

/// Whether `design fmt` of `dir` exited 0, with no file it writes past `limit` blocks when one is given; a crash fails the test, since a refused write exits 1.
fn fmt(dir: &Path, limit: Option<u32>) -> bool {
    todo!()
}

/// The text of the file at `path`.
fn read(path: &Path) -> String {
    todo!()
}

#[test]
fn a_file_that_cannot_be_written_leaves_every_file_as_it_was() {
    todo!()
}

/// The names in the folder `dir`, sorted.
fn names(dir: &Path) -> Vec<std::ffi::OsString> {
    todo!()
}

#[test]
fn a_check_names_the_rows_in_doubt_beside_the_files_it_would_change() {
    todo!()
}
