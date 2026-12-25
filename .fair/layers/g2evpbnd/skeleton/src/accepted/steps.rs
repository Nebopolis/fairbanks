//! Step acceptance handlers, parsers, and scratch-workspace patch execution for the crate-level
//! `accepted_tests` pipeline.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use fair_accept::{
    DeferKind, Deferral, Direction, Failure, Intent, IntentStatus, ItemPath, Patch,
    PlacedSnapshots, Placement, RunOutcome, TestId, TestKind, TestPlan, TestTarget, Verdict,
    Workspace, default_budget, stamp_statements,
};
use fair_base::{CitedText, Files, FilesAs as _, RepoDir, RepoPath, Unparsed};
use fair_form::Printout;
use fair_layer::{Accepting, LayerError, Offered, Over, TaskOver, Writing};
use fair_os::{Disk, Scratch, WholeFile as _};

use crate::suite::PlainText;

use super::briefs::ran_word;
use super::review::{MAX_PLAN_SEND_BACKS, PatchOutcome, RealFailure, SuiteCounter, SuiteReview};
use super::{
    CrateSuite, Phase, Shape, crate_scope, krate_text_of, suites_of, test_source_in_files, wiring,
};

const DRAFT_PLAN: RepoPath = fair_base::fixed!(RepoPath, "draft-plan.tsv");
const PLAN_REVIEW: RepoPath = fair_base::fixed!(RepoPath, "plan-review.tsv");
const WRITTEN: RepoPath = fair_base::fixed!(RepoPath, "written.tsv");
const VERDICTS: RepoPath = fair_base::fixed!(RepoPath, "verdicts.tsv");

pub(super) fn accept_task(
    task: &TaskOver<'_, Shape>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Refuses direct worker edits to host-managed state files (`plan.tsv`, `placed.tsv`, `review.tsv`).
fn direct_state_file_edits(suite: &CrateSuite, offered: &Offered<'_>) -> Vec<String> {
    todo!()
}

fn accept_plan(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    plan_slot: &mut Option<TestPlan>,
    review: &mut SuiteReview,
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

fn accept_plan_review(
    over: &Over<'_>,
    suite: &CrateSuite,
    files: &dyn Files,
    (plan_slot, placed, review): (
        &mut Option<TestPlan>,
        &mut PlacedSnapshots,
        &mut SuiteReview,
    ),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

fn accept_write(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    (plan_slot, placed, review): (
        &mut Option<TestPlan>,
        &mut PlacedSnapshots,
        &mut SuiteReview,
    ),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

fn finalize_post_body_write(
    workspace: Workspace<'_>,
    suite: &CrateSuite,
    plan: &TestPlan,
    review: &mut SuiteReview,
    tests_to_run: &[TestId],
    real_failures: Vec<RealFailure>,
) -> Vec<String> {
    todo!()
}

fn validate_write_outcomes(
    suite: &CrateSuite,
    written: &[WrittenEntry],
    other_active: &[TestId],
    outcomes: &BTreeMap<TestId, RunOutcome>,
    refused: &mut Vec<String>,
) {
    todo!()
}

/// Verifies untouched retained tests were neither removed nor edited, verifies non-targeted active
/// tests still exist, and returns those non-targeted active tests for regression checking.
fn check_preserved_tests(
    over: &Over<'_>,
    suite: &CrateSuite,
    files: &dyn Files,
    plan: &TestPlan,
    targets: &BTreeSet<String>,
    reworkable: &BTreeSet<TestId>,
    refused: &mut Vec<String>,
) -> Result<Vec<TestId>, LayerError> {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal write-acceptance helper"
)]
fn freeze_and_apply_written(
    over: &Over<'_>,
    suite: &CrateSuite,
    files: &dyn Files,
    written: &[WrittenEntry],
    tests_to_run: &[TestId],
    reworkable: &BTreeSet<TestId>,
    plan: &mut TestPlan,
    placed: &mut PlacedSnapshots,
) -> Result<(), LayerError> {
    todo!()
}

/// Gives each intent `written` names its tests there. A retained intent, and a planned one whose
/// other tests a dispute left standing, keeps each test but those of `reworkable`.
pub(super) fn apply_written(
    written: &[WrittenEntry],
    reworkable: &BTreeSet<TestId>,
    plan: &mut TestPlan,
) {
    todo!()
}

fn finalize_pre_body_write(
    targets: &BTreeSet<String>,
    tests_to_run: &[TestId],
    review: &mut SuiteReview,
) {
    todo!()
}

fn collect_real_failures(
    written: &[WrittenEntry],
    outcomes: &BTreeMap<TestId, RunOutcome>,
) -> Vec<RealFailure> {
    todo!()
}

fn replay_upheld(
    workspace: Workspace<'_>,
    suite: &CrateSuite,
    plan: &TestPlan,
    review: &SuiteReview,
) -> Vec<String> {
    todo!()
}

/// Returns a refusal when an applicable upheld patch is still undecided, or `None` when decided or
/// stale against `src/`.
pub(super) fn replay_upheld_refusal(
    problem: &SuiteCounter,
    outcome: &PatchOutcome,
) -> Option<String> {
    todo!()
}

fn accept_review(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    (plan_slot, review): (&mut Option<TestPlan>, &mut SuiteReview),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

/// A patch a reviewer wrote: its file, the intent it names, and what it changes.
type OfferedPatch = (RepoPath, String, Patch);

/// The patches a reviewer wrote in its folder `step`, each with its file and the intent it names, or why they are refused.
fn offered_patches(
    plan: &TestPlan,
    step: &RepoDir,
    files: &dyn Files,
) -> Result<Result<Vec<OfferedPatch>, Vec<String>>, LayerError> {
    todo!()
}

/// What tells a reviewer or writer that nothing says how the tests end under `patch`.
fn unanswered_patch(patch: &Patch, why: &str) -> String {
    todo!()
}

/// Refuses each patch that makes the change another one makes, whatever each claims.
pub(super) fn repeated_patches(parsed: &[OfferedPatch]) -> Vec<String> {
    todo!()
}

/// Replays any crate-wide (`*`) wrong slips carried across a bounded plan revision so a weak
/// revision cannot settle while the blind spot that triggered it still survives: a slip the tests
/// do not decide goes on as a counter of this review. Gives a refusal for each whose replay gave
/// no answer.
fn replay_carried_slips(
    workspace: Workspace<'_>,
    suite: &CrateSuite,
    active_tests: &[TestId],
    review: &mut SuiteReview,
    counters: &mut Vec<SuiteCounter>,
) -> Vec<String> {
    todo!()
}

/// The `RealFailure` rows of `ran`, how every active test ended on the unpatched workspace: one
/// that fails is routed to `Phase::Judge`, and one that is missing or does not build beside a
/// `src` that does is its own fault, routed directly to `Phase::Write`.
///
/// # Errors
/// The machine ended a run, or the crate's own `src` does not build. Neither is a test's fault, so
/// the review has nothing to judge and is refused.
pub(super) fn unpatched_failures(
    plan: &TestPlan,
    ran: Vec<(TestId, RunOutcome)>,
) -> Result<Vec<RealFailure>, Vec<String>> {
    todo!()
}

fn accept_judge(
    suite: &CrateSuite,
    files: &dyn Files,
    (plan_slot, review): (&mut Option<TestPlan>, &mut SuiteReview),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

/// Applies post-review judge outcomes to `plan` and `review`: settles `Placed` intents when zero
/// problems were upheld, or triggers one bounded post-body plan revision (`revision: 0 -> 1`) when
/// only crate-wide (`*`) wrong slips were upheld.
fn apply_judge_outcome(suite: &CrateSuite, plan: &mut TestPlan, review: &mut SuiteReview) {
    todo!()
}

/// Resolves `<target>:<name>` (or an unambiguous bare `<name>`) against `candidates`.
fn resolve_test_ref(krate: &Path, raw: &str, candidates: &[TestId]) -> Result<TestId, String> {
    todo!()
}

fn accept_dispute(
    suite: &CrateSuite,
    files: &dyn Files,
    plan_slot: &mut Option<TestPlan>,
    review: &mut SuiteReview,
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

fn rerun_breaking(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    review: &mut SuiteReview,
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

fn clear_step(
    suite: &CrateSuite,
    files: &dyn Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// How the crate's whole suite ends under `patch`; else why it gave no answer.
fn run_patch_on_suite(
    workspace: Workspace<'_>,
    krate: &Path,
    suite_tests: &[TestId],
    patch: &Patch,
) -> Result<PatchOutcome, String> {
    todo!()
}

/// What `results`, how each test ended under a patch of `direction`, say of the suite; else why
/// they say nothing, where the machine ended a test's run and no other test decides the patch.
pub(super) fn patch_outcome(
    direction: Direction,
    results: &[(TestId, RunOutcome)],
) -> Result<PatchOutcome, String> {
    todo!()
}

pub(super) fn materialized(
    over: &Over<'_>,
    shape: &Shape,
    files: &dyn Files,
) -> Result<Scratch, LayerError> {
    todo!()
}

fn copied(files: &dyn Files) -> Result<Scratch, LayerError> {
    todo!()
}

pub(super) fn parse_draft_plan(
    suite: &CrateSuite,
    text: &str,
    budget: usize,
) -> (TestPlan, Vec<String>) {
    todo!()
}

fn validate_inline_placements(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    plan: &mut TestPlan,
    refused: &mut Vec<String>,
) -> Result<(), LayerError> {
    todo!()
}

/// Parses a crate-local or explicit `<crate-dir>::<item>` reference. Treats `head::rest` as an
/// explicit crate path only when `head` is unambiguously a directory (`head == "."`,
/// `head.contains('/')`, or nested `krate_text` with `'/'`); single-segment prefixes stay bound
/// to `krate_text` so validation checks crate-local module items before stripping own crate names
/// or matching single-segment sibling crates.
pub(super) fn parse_crate_item(krate_text: &str, raw: &str) -> Result<ItemPath, String> {
    todo!()
}

/// Parses a `draft-plan.tsv` placement cell (`interface`, `inline:<module::item>`,
/// `inline:crate::<module::item>`, or `inline:<crate-dir>::<module::item>`), defaulting
/// crate-local inline paths to `krate_text`.
pub(super) fn parse_draft_placement(krate_text: &str, raw: &str) -> Result<Placement, String> {
    todo!()
}

/// Rebinds a single-segment `<sibling-dir>::<path>` scope item to its sibling crate when no
/// matching local item exists in `suite.code`.
pub(super) fn rebind_single_segment_sibling(
    krate_text: &str,
    all_code_dirs: &[RepoDir],
    path: &str,
) -> Option<ItemPath> {
    todo!()
}

fn validate_written_items(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    written: &mut [WrittenEntry],
    refused: &mut Vec<String>,
) -> Result<(), LayerError> {
    todo!()
}

/// Strips a redundant `<crate-name>::` or `<crate_ident>::` prefix matching any authoritative
/// crate name in `crate_names`.
pub(super) fn strip_crate_name_prefix<'a>(
    crate_names: &[String],
    path: &'a str,
) -> Option<&'a str> {
    todo!()
}

fn parse_draft_status(suite: &CrateSuite, id: &str, status: &str) -> Result<IntentStatus, String> {
    todo!()
}

fn parse_stmt_list(
    cell: &str,
    valid: &BTreeSet<&str>,
    row_id: &str,
    refused: &mut Vec<String>,
) -> Vec<String> {
    todo!()
}

/// Parses `<target>:<name>` where `<target>` is `lib`, `test:<stem>`, `bin:<name>`, or
/// `compile-fail`.
pub(super) fn parse_short_test_ref(krate: &Path, token: &str) -> Result<TestId, String> {
    todo!()
}

pub(super) struct WrittenEntry {
    pub(super) intent: String,
    pub(super) test: TestId,
    pub(super) items: Vec<ItemPath>,
}

fn parse_written(
    suite: &CrateSuite,
    plan: &TestPlan,
    targets: &BTreeSet<String>,
    text: &str,
) -> (Vec<WrittenEntry>, Vec<String>) {
    todo!()
}

fn validate_written_placement(
    suite: &CrateSuite,
    plan_intent: &Intent,
    target: &TestTarget,
    name: &str,
    line: &str,
) -> Result<(), String> {
    todo!()
}

pub(super) fn direction_of(path: &RepoPath) -> Option<Direction> {
    todo!()
}

pub(super) fn parse_patch(direction: Direction, text: &str) -> Result<(String, Patch), String> {
    todo!()
}

pub(super) enum ParsedVerdict {
    Real {
        test: String,
        call: String,
        why: String,
    },
    Counter {
        id: usize,
        call: String,
        why: String,
    },
}

pub(super) fn parse_verdict_line(line: &str) -> Result<ParsedVerdict, String> {
    todo!()
}
