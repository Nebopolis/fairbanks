//! Brief builders for each role in the crate-level `accepted_tests` pipeline.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use fair_accept::{
    Failure, IntentStatus, MutantLimit, MutationReport, RunOutcome, TestId, Unmeasured, Unrun,
    default_budget,
};
use fair_base::{CitedText, RepoDir};
use fair_code::ItemKind;
use fair_layer::{BriefText, LayerError, Over, TaskOver};

use super::review::MAX_PLAN_SEND_BACKS;
use super::{
    CrateSuite, JUDGE, JUDGE_COST, PLAN_REVIEWER, PLANNER, PLANNER_COST, Phase, REVIEWER,
    REVIEWER_COST, SOURCE, Shape, TESTS, WRITER, WRITER_COST, suites_of, test_source_in_files,
};

/// Upper bound on `cargo-llvm-cov` execution when building a post-body `Review` brief.
const COVERAGE_BOUND: Duration = Duration::from_secs(120);
/// Upper bound on bounded `cargo-mutants` execution when building a post-body `Review` brief.
const MUTANTS_BOUND: Duration = Duration::from_secs(180);
/// Maximum number of uncovered files or surviving mutants printed in one `Review` brief.
const MAX_EVIDENCE_ITEMS: usize = 25;
/// Maximum number of item filters passed to `cargo-mutants -F` before falling back to file scope.
const MAX_MUTANT_ITEMS: usize = 24;

pub(super) fn build_brief(task: &TaskOver<'_, Shape>) -> Result<BriefText, LayerError> {
    todo!()
}

fn plan_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    todo!()
}

fn plan_review_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    todo!()
}

fn write_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    todo!()
}

fn push_write_feedback(suite: &CrateSuite, targets: &BTreeSet<String>, out: &mut String) {
    todo!()
}

fn breaks_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    todo!()
}

fn review_asks(over: &Over<'_>, suite: &CrateSuite, shape: &Shape) -> Result<String, LayerError> {
    todo!()
}

struct MechanicalEvidence {
    coverage: Result<Vec<Unrun>, Unmeasured>,
    mutation: Result<MutationReport, Unmeasured>,
}

/// Probes external coverage and mutation tools before materializing any scratch workspace, then
/// collects available mechanical evidence bounded to `suite`'s active files and items.
fn collect_mechanical_evidence(
    over: &Over<'_>,
    suite: &CrateSuite,
    shape: &Shape,
    changed_tests: &BTreeSet<TestId>,
) -> Result<MechanicalEvidence, LayerError> {
    todo!()
}

/// Builds a bounded `MutantLimit` scoped to the crate's own source files and file-local
/// functions/methods of newly placed or changed intents. Falls back to file-only scope (`items`
/// empty) whenever any focused item is a type/trait impl that does not map directly to a single
/// `cargo-mutants -F` function pattern.
fn mutant_limit_for_suite(
    over: &Over<'_>,
    suite: &CrateSuite,
    changed_tests: &BTreeSet<TestId>,
) -> Result<MutantLimit, LayerError> {
    todo!()
}

/// Formats a file-local Rust symbol from `fair-code` as a literal regex for `cargo-mutants -F`
/// when it is a free function or inherent method (`fn_name` or `Type::method`). Returns `None`
/// for non-function items (structs, enums, consts) and trait impl methods (`<Type as Trait>::m`)
/// so callers fall back to file-level `-f` scoping rather than matching zero mutants.
pub(super) fn mutant_symbol_pattern(kind: ItemKind, symbol: &str) -> Option<String> {
    todo!()
}

/// Formats coverage and mutation telemetry (or transparent unavailability notes) for a `Review`
/// brief.
pub(super) fn format_mechanical_evidence(
    coverage: &Result<Vec<Unrun>, Unmeasured>,
    mutation: &Result<MutationReport, Unmeasured>,
) -> String {
    todo!()
}

fn judge_asks(suite: &CrateSuite) -> String {
    todo!()
}

fn dispute_asks(suite: &CrateSuite) -> String {
    todo!()
}

pub(super) fn failed_test_told(suite: &CrateSuite, test: &TestId, outcome: &RunOutcome) -> String {
    todo!()
}

fn push_plan_summary(out: &mut String, plan: &fair_accept::TestPlan) {
    todo!()
}

fn push_statements(out: &mut String, statements: &[fair_accept::Statement]) {
    todo!()
}

/// Pushes stubbed production source of `dir` (`todo!()` bodies), omitting accepted inline tests.
fn push_source(over: &Over<'_>, dir: &RepoDir, out: &mut String) -> Result<(), LayerError> {
    todo!()
}

pub(super) fn ran_word(outcome: &RunOutcome) -> String {
    todo!()
}
