//! What the commands that read a design say of a folder that holds none, and
//! of an argument that matches nothing in the design they read.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

/// The longest a run of the binary takes.
const BOUND: Duration = Duration::from_secs(120);

const DESIGN: &str = "\
# fair 1.0
via deliver.code { path = \"..\" }
enum st = idle | busy
enum ev = go
record item { state: st }
var it: item
machine m over it.state on ev initial idle terminal busy otherwise refuse
  idle on go → busy
";

/// The words each op of `design` takes after its folder. An op with none is not here.
const WORDS: &[(&str, &[&str])] = &[
    ("add", &["m", "x"]),
    ("blind", &["copy"]),
    ("code_ties", &["src/lib.rs"]),
    ("compare", &["export", "m"]),
    ("confirm", &["m"]),
    ("diff", &["."]),
    ("explain", &["m"]),
    ("export", &["m"]),
    ("facts", &["m"]),
    ("grants", &["m"]),
    ("interface", &["."]),
    ("merge_files", &["a.fair", "b.fair"]),
    ("merge_sections", &["a", "b"]),
    ("move", &["m", "a.fair"]),
    ("refs", &["m"]),
    ("rename", &["m", "n"]),
    ("render", &["m", "--view", "design"]),
    ("render_interface", &["."]),
    ("resolve", &["m", "1"]),
    ("review", &["m", "--base", "."]),
    ("set", &["m", "1"]),
    ("settle", &["m", "fresh"]),
    ("show", &["m"]),
    ("split_at", &["a", "m", "b"]),
    ("split_file", &["a", "a.fair"]),
    ("tie", &["m", "src/lib.rs"]),
    ("ties", &["m"]),
    ("trace", &["m"]),
    ("unexport", &["m"]),
    ("untie", &["m", "src/lib.rs"]),
    ("view", &["m", "-"]),
];

fn write(at: &Path, text: &str) {
    todo!()
}

/// Whether `fairbanks ARGS` run in `dir` exited 0, and all it printed.
fn run(args: &[&str], dir: &Path) -> (bool, String) {
    todo!()
}

/// The project `real`, the folder `empty` and no folder `gone`.
fn folders() -> Scratch {
    todo!()
}

/// What `design --help` prints.
fn help() -> String {
    todo!()
}

/// A call of each op of `design` that `help` lists and that reads a design, with `@` for its folder.
fn calls(help: &str) -> Vec<Vec<&str>> {
    todo!()
}

#[test]
fn a_command_that_leaves_a_file_out_names_it_and_does_not_pass() {
    todo!()
}

#[test]
fn every_command_that_reads_a_design_refuses_a_folder_that_holds_none() {
    todo!()
}

#[test]
fn a_design_check_outside_a_repository_gives_no_verdict_where_there_is_no_design() {
    todo!()
}

#[test]
fn a_lift_starts_a_design_in_an_empty_folder_and_never_in_a_projects_own() {
    todo!()
}

#[test]
fn a_lift_names_what_it_leaves_out_and_normalize_takes_no_option_of_a_lift() {
    todo!()
}

#[test]
fn an_argument_that_matches_nothing_in_the_design_is_refused() {
    todo!()
}

#[test]
fn a_verify_counts_the_ways_a_trace_departs_apart_from_the_lines_it_cannot_read() {
    todo!()
}

#[test]
fn a_verify_that_asks_tlc_fails_where_tlc_does_not_run() {
    todo!()
}

#[cfg(target_os = "linux")]
#[test]
fn an_output_that_cannot_be_written_fails_with_its_own_code() {
    todo!()
}

#[test]
fn a_name_that_stands_in_a_file_left_out_is_refused_with_that_file() {
    todo!()
}

/// `machines` machines over one event enum, each stepping through eight states of its own on its own event.
fn stepping(machines: usize) -> String {
    todo!()
}

#[test]
fn a_joint_search_stopped_at_its_limit_does_not_pass() {
    todo!()
}
