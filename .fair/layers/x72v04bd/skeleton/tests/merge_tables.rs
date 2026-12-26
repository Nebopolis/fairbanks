//! Git's merge of a design's tables as a person meets it: two branches of a repository on disk, `git merge`, and the driver git runs from its config.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

const BOUND: Duration = Duration::from_secs(120);

const IDS: &str = "models/design/meta/ids.tsv";
const TIES: &str = "models/design/meta/ties.tsv";
const CONFIRMED: &str = "models/design/meta/confirmed.tsv";

/// The lines that give the tables to the driver, which `merge setup` prints.
const ATTRIBUTES: &str = "\
**/design/meta/ids.tsv merge=fair-table
**/design/meta/ties.tsv merge=fair-table
**/design/meta/confirmed.tsv merge=fair-table
";

/// A repository whose design folder, `models/design`, lies below its top.
struct Repo {
    top: Scratch,
}

impl Repo {
    /// One commit on `main`: a formatted design of the node `kept`, with `attributes` as its `.gitattributes`.
    fn new(attributes: &str) -> Repo {
        todo!()
    }

    /// One whose `.gitattributes` holds the lines `merge setup` gives, set up by it.
    fn set_up() -> Repo {
        todo!()
    }

    fn path(&self, path: &str) -> PathBuf {
        todo!()
    }

    fn write(&self, path: &str, text: &str) {
        todo!()
    }

    fn read(&self, path: &str) -> String {
        todo!()
    }

    /// Whether `program` passed, run at the top with this build of `fairbanks` first on its path, and all it printed.
    fn run(&self, program: &str, args: &[&str]) -> (bool, String) {
        todo!()
    }

    fn try_git(&self, args: &[&str]) -> (bool, String) {
        todo!()
    }

    fn git(&self, args: &[&str]) -> String {
        todo!()
    }

    fn fairbanks(&self, args: &[&str]) -> (bool, String) {
        todo!()
    }

    /// Commits every file, the design formatted.
    fn commit(&self) {
        todo!()
    }

    /// A commit of `files` on a new branch `name` of `main`.
    fn branch(&self, name: &str, files: &[(&str, &str)]) {
        todo!()
    }

    /// `git merge` of `theirs` into `ours`, both branches left as they were.
    fn merge(&self, ours: &str, theirs: &str) -> (bool, String) {
        todo!()
    }

    /// The id that the ids table gives the node `name`.
    fn id_of(&self, name: &str) -> String {
        todo!()
    }
}

fn confirmed(rows: &[&str]) -> String {
    todo!()
}

fn ties(rows: &[&str]) -> String {
    todo!()
}

const ONE: &str = "aaaaaaa1\tbbbbbbb1:src/lib.rs\tone\tcarries\tworker";
const TWO: &str = "aaaaaaa2\tbbbbbbb1:src/lib.rs\ttwo\tcarries\tworker";

#[test]
fn branches_that_each_add_rows_merge_in_either_order_to_tables_that_read() {
    todo!()
}

#[test]
fn a_confirmation_that_both_branches_made_is_dropped_and_its_node_named() {
    todo!()
}

#[test]
fn a_row_the_branches_changed_apart_is_a_conflict_that_names_it() {
    todo!()
}

#[test]
fn a_table_that_no_driver_merged_is_a_conflict_of_its_lines_and_never_one_side_alone() {
    todo!()
}

#[test]
fn a_write_of_the_design_sets_git_up_once_where_the_attributes_ask_for_it() {
    todo!()
}
