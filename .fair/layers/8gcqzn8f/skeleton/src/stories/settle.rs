//! A tip that does not settle while a major row stands on a node the job
//! changed, and settles beside a disagreement row that is not major, driven
//! through the stories' host.

use fair_form::Format as _;

use super::note::UNCHECKED;
use super::results::{CHECK, checked, disagreement_on, passing};
use super::{
    DesignFile, EditKind, Given, Host, PROJECT, RepoPath, SUMMARY, Said, StatedTies, Story, ended,
    sent,
};
use crate::JobStands;

/// `PROJECT` with its declared check, and a third color.
fn with_blue() -> String {
    todo!()
}

/// The task of the summary layer hands back `text`.
fn hand_in(host: &mut Host<'_>, story: &Story, start: &crate::TaskStart, text: &str) {
    todo!()
}

/// A report of a major disagreement at `at`, in `text`, which only a person closes.
fn major_at(at: fair_project::FindingAt, text: &str) -> fair_project::Report<crate::RowId> {
    todo!()
}

#[test]
fn a_disagreement_row_on_a_changed_node_does_not_hold_the_settle_and_wakes_no_fix_run() {
    todo!()
}

#[test]
fn a_major_row_on_a_changed_node_holds_the_settle_and_wakes_no_fix_run() {
    todo!()
}

#[test]
fn a_major_row_stands_owing_beside_a_failed_check() {
    todo!()
}

/// The ids of the `unchanged:` rows the slot asks a person to decide.
fn unchanged_asked(host: &Host<'_>) -> Vec<crate::RowId> {
    todo!()
}

#[test]
fn a_persons_agree_on_an_unchanged_row_holds_while_its_rows_commit_lands_under_their_next_commit() {
    todo!()
}

/// The words a person reads of each fact the host was told that says the gaps.
fn gaps_said(host: &Host<'_>) -> Vec<String> {
    todo!()
}

/// What a reader of the status's JSON takes of it here.
#[derive(serde::Deserialize)]
struct Standing {
    gaps: Vec<String>,
}

/// The gaps the status holds at the head, as its JSON gives them.
fn gaps_standing(host: &Host<'_>, story: &Story) -> Vec<String> {
    todo!()
}

/// Commits a person's edit of a file no layer writes, which the reader reads as a technical change, and asserts the tip settles at it.
fn technical(host: &mut Host<'_>, story: &Story, path: &str, text: Option<&str>) {
    todo!()
}

#[test]
fn a_settle_says_the_gaps_in_the_tool_once_for_each_change_of_their_set() {
    todo!()
}

#[test]
fn a_gap_in_the_tool_opens_no_row_and_the_settle_says_it() {
    todo!()
}
