//! `design tie` and `design untie` as a person runs them, on a design on disk
//! beside its crate: what the binary prints, how it exits and what
//! `meta/ties.tsv` holds after.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

const BOUND: Duration = Duration::from_secs(120);

const DESIGN: &str = "# fair 1.0\nvia deliver.code { path = \"../crates/app\" }\nfn double(n: int) → int = n + n\nfn triple(n: int) → int = n + n + n\n";

const LIB: &str =
    "pub fn double(n: i64) -> i64 { n + n }\npub fn triple(n: i64) -> i64 { n + n + n }\n";

const LIB_RS: &str = "crates/app/src/lib.rs";

/// A scratch project: the design folder whose code is the crate
/// `crates/app`, with the files `a.rs` to `d.rs` beside its `lib.rs`.
struct Project {
    top: Scratch,
}

impl Project {
    fn new() -> Project {
        todo!()
    }

    fn path(&self, path: &str) -> PathBuf {
        todo!()
    }

    fn write(&self, path: &str, text: &str) {
        todo!()
    }

    /// Whether `design OP DIR WORDS` passed, and what it printed, its answer before its refusal.
    fn design(&self, op: &str, words: &[&str]) -> (bool, String) {
        todo!()
    }

    /// The rows of the ties table, without its header.
    fn rows(&self) -> Vec<String> {
        todo!()
    }
}

#[test]
fn a_tie_writes_one_row_that_a_repeat_leaves_and_an_untie_removes() {
    todo!()
}

#[test]
fn the_rows_of_a_node_the_design_removed_are_untied_by_its_key() {
    todo!()
}

#[test]
fn a_tie_refuses_a_node_a_file_and_an_item_that_are_not_there() {
    todo!()
}

#[test]
fn a_rows_file_is_written_whole_or_not_at_all() {
    todo!()
}

#[test]
fn a_node_carried_by_more_than_three_files_is_warned_of_and_written() {
    todo!()
}
