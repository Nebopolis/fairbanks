//! A result accepted on its checks, and a worker's report on a placed node,
//! each driven through the stories' host.

use super::{Host, PROJECT, SUMMARY, Said, StatedTies, Story, Verdict, ended};
use fair_os::End;

/// The check the notes deliverable declares, which each result and each settle runs.
pub(super) const CHECK: &str =
    "deliver.check notes_check { program = \"check-notes\", args = [] }\n";

/// The files of a project that declares its check, and no extra node yet, beside `others`.
pub(super) fn checked(others: &[(String, String)]) -> Vec<(String, String)> {
    todo!()
}

/// A report of a disagreement at `at`, in `text`.
pub(super) fn disagreement_at(
    at: fair_project::FindingAt,
    text: &str,
) -> fair_project::Report<crate::RowId> {
    todo!()
}

/// `runs` passing runs of the declared check.
pub(super) fn passing(runs: usize) -> Vec<End> {
    todo!()
}

/// A report of a disagreement on the file `path`, in `text`.
pub(super) fn disagreement_on(path: &str, text: &str) -> fair_project::Report<crate::RowId> {
    todo!()
}

#[test]
fn a_result_whose_worker_closes_its_listed_row_is_accepted_with_no_review_and_the_row_closes() {
    todo!()
}

#[test]
fn a_result_whose_change_adds_a_node_with_no_rule_is_accepted_on_its_checks_with_no_review() {
    todo!()
}

/// A story whose design places `listed` in the list's file and `summed` in the summary's, whose first change landed, then a person's edit that adds a node, and the summary task it begins.
fn placing(story: &Story) -> (Host<'_>, crate::TaskStart) {
    todo!()
}

/// A design of two nodes the note target places in its files after a land.
fn placed_design() -> String {
    todo!()
}

/// A story over [`placed_design`], whose layers take findings as `findings` says.
fn placed_story(findings: super::note::Findings) -> Story {
    todo!()
}

/// What the engine told the reporting worker its last report came to.
fn reported_as(host: &Host<'_>) -> Option<crate::ReportOutcome> {
    todo!()
}

/// `task`'s worker reports a disagreement on the node `node`.
fn reporting(host: &mut Host<'_>, task: crate::TaskId, node: &str) {
    todo!()
}

#[test]
fn a_disagreement_on_a_node_placed_in_a_file_another_task_writes_opens_no_row_and_wakes_that_task()
{
    todo!()
}

#[test]
fn a_disagreement_on_a_node_placed_in_a_file_its_own_task_writes_is_refused_naming_the_file() {
    todo!()
}

#[test]
fn a_disagreement_on_a_node_placed_where_no_layer_takes_findings_opens_its_row() {
    todo!()
}
