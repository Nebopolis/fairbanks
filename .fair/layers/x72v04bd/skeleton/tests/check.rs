//! `check design` as a person runs it: on the example projects the
//! repository ships, with `design fmt --check` on them, on a design of more
//! findings than an agent's excerpt keeps, whole and with `--cut`, and on a
//! repository whose design ties into a submodule.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use fair_base::{CheckEnd, Plainly};
use fair_carry::Target;
use fair_form::Whole;
use fair_os::{By, Disk, End, Exit, Processes, Run, Runner as _, Scratch, WholeFile as _};

/// Each example project folder, by its path from the repository top, and
/// whether its `check design` passes with zero warnings or leaves only
/// `steps.undecided` obligations.
const EXAMPLES: [(&str, bool); 1] = [("examples/todo", true)];

/// The longest a run of the binary over an example takes.
const BOUND: Duration = Duration::from_secs(120);

fn example(path: &str) -> PathBuf {
    todo!()
}

/// Copies `from` recursively into `to`, skipping nothing.
fn copy_tree(from: &Path, to: &Path) {
    todo!()
}

/// The todo example passes `check design` with zero errors and zero warnings,
/// its committed trace has no mismatch with its lifecycle model, which says what it left unchecked, and its probe holds; the fair-compact example checks with zero errors and emits only
/// `steps.undecided` on its per-element machine's work limit.
#[test]
fn every_example_checks_cleanly_in_canonical_form() {
    todo!()
}

/// What `check -C DIR design` exits with and prints of a copy of `dir` outside this repository, and what `design fmt --check` prints of its canonical form.
fn checked(dir: &Path) -> (CheckEnd, String) {
    todo!()
}

/// Runs the binary with `args`, to its end.
fn binary(args: &[&str], dir: &Path) -> End {
    todo!()
}

/// What a run printed on its standard output, whole.
fn out_of(end: &End) -> String {
    todo!()
}

/// Runs git in `dir`.
fn git(dir: &Path, args: &[&str]) {
    todo!()
}

/// Writes `text` at `path` under `dir`.
fn write(dir: &Path, path: &str, text: &str) {
    todo!()
}

/// A project whose ties table has 300 rows that do not read, each a finding.
fn many_findings() -> Scratch {
    todo!()
}

#[test]
fn a_person_reads_every_finding_in_text_and_in_json() {
    todo!()
}

#[test]
fn cut_prints_the_head_and_tail_of_the_findings_with_what_it_left_out() {
    todo!()
}

#[test]
fn ties_into_a_submodule_resolve_as_the_repositorys_own_and_one_not_here_is_a_finding() {
    todo!()
}

/// Work on a branch may delete and change what the design at the default branch exports.
#[test]
fn a_design_check_compares_with_no_other_version_of_the_design() {
    todo!()
}

#[test]
fn check_design_runs_in_a_tooled_worktree_before_start() {
    todo!()
}

/// A project below a repository's top is checked on its own design, and a check that finds no design gives no verdict.
#[test]
fn a_project_below_the_top_is_checked_on_its_own_design() {
    todo!()
}

#[test]
fn a_scoped_check_fails_where_the_ids_table_does_not_read() {
    todo!()
}

#[test]
fn a_scoped_check_fails_where_a_file_of_another_folder_does_not_read() {
    todo!()
}

static DECIDED: AtomicUsize = AtomicUsize::new(0);

fn counted(count: usize, one: &(dyn Fn(usize) + Sync)) {
    todo!()
}

#[test]
fn a_check_of_one_place_finds_what_the_whole_one_does_there_and_decides_no_goal_elsewhere() {
    todo!()
}

#[test]
fn plugin_protocol_mismatch_refuses_to_run() {
    todo!()
}
