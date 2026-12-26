//! `design confirm`, `design stale` and what `check design` says of them, as a person runs them on a design on disk beside its crate.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use fair_base::CheckEnd;
use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

const BOUND: Duration = Duration::from_secs(120);

const DESIGN: &str = "# fair 1.0
via deliver.code { path = \"../crates/app\" }
const Factor: int = 2
fn double(n: int) → int = n + Factor
  rule r_double must then result = n + Factor
fn quad(n: int) → int = double(double(n))
  rule r_quad must then result = double(double(n))
fn lone(n: int) → int = n
";

const LIB: &str = "pub const FACTOR: i64 = 2;
pub fn double(n: i64) -> i64 { let twice = n * FACTOR; twice.max(i64::MIN) }
pub fn quad(n: i64) -> i64 { double(double(n)) }
pub fn lone(n: i64) -> i64 { n }
";

const LIB_RS: &str = "crates/app/src/lib.rs";

/// A scratch project: the design folder whose code is the crate `crates/app`.
struct Project {
    top: Scratch,
}

impl Project {
    fn new() -> Project {
        todo!()
    }

    /// A project with `factor`, `double` and `lone` tied.
    fn tied() -> Project {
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

    /// Changes the one `from` of the library to `to`.
    fn change(&self, from: &str, to: &str) {
        todo!()
    }

    fn run(&self, words: &[&str]) -> (CheckEnd, String) {
        todo!()
    }

    /// Whether `design OP design WORDS` passed, and what it printed.
    fn design(&self, op: &str, words: &[&str]) -> (bool, String) {
        todo!()
    }

    fn passes(&self, op: &str, words: &[&str]) -> String {
        todo!()
    }

    fn fails(&self, op: &str, words: &[&str]) -> String {
        todo!()
    }

    fn check(&self) -> (CheckEnd, String) {
        todo!()
    }
}

/// The lines of `printed` that hold `word`.
fn holding<'a>(printed: &'a str, word: &str) -> Vec<&'a str> {
    todo!()
}

#[test]
fn a_changed_body_is_stale_until_confirmed_and_fails_no_check() {
    todo!()
}

/// The `ties.misnamed` line of the check once the rule that a test of `app.double` names reads as `rule`, which changes no verdict.
fn misnamed_once_the_rule_reads(rule: &str) -> String {
    todo!()
}

#[test]
fn a_test_reason_that_names_a_renamed_rule_is_a_gap_on_its_node() {
    todo!()
}

#[test]
fn a_test_reason_that_names_a_rule_stated_by_cases_says_where_they_begin() {
    todo!()
}

#[test]
fn comments_layout_and_place_in_the_file_leave_a_tie_current() {
    todo!()
}

#[test]
fn a_renamed_item_is_gone_and_not_also_stale() {
    todo!()
}

#[test]
fn the_rules_declared_inside_a_node_rest_on_it_once_each() {
    todo!()
}

#[test]
fn ties_nobody_confirmed_are_one_line_and_confirm_all_records_them() {
    todo!()
}

#[test]
fn a_confirm_that_records_nothing_fails() {
    todo!()
}

#[test]
fn a_list_of_nodes_is_recorded_in_one_run_and_a_bad_line_records_none_of_it() {
    todo!()
}

#[test]
fn only_a_node_named_whole_is_compared_and_until_it_or_its_code_changes() {
    todo!()
}

#[test]
fn the_next_write_drops_the_confirmation_of_a_tie_that_is_gone() {
    todo!()
}

#[test]
fn a_design_in_a_subfolder_ties_to_code_anywhere_in_its_repository() {
    todo!()
}

#[test]
fn stale_fails_where_a_deliverable_does_not_read() {
    todo!()
}

#[test]
fn stale_answers_a_design_with_no_ties_whose_code_is_not_written() {
    todo!()
}

#[test]
fn stale_lists_the_rules_design_reach_finds_most_rested_on_first() {
    todo!()
}

/// Keeps the design of `project` as it stands in the folder it names.
fn kept(project: &Project) -> &'static str {
    todo!()
}

#[test]
fn a_rework_accounts_for_the_code_of_each_node_it_took_away() {
    todo!()
}

#[test]
fn a_rework_lists_which_nodes_say_what_they_said() {
    todo!()
}

#[test]
fn an_edit_is_told_the_small_changes_it_left_unnoticed_itself() {
    todo!()
}
