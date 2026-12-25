//! Per-crate review ledger (`review.tsv`): plan-review feedback, real-code failures, dispute
//! rulings, and whole-suite counterexample patches with judge verdicts.

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};
use std::path::PathBuf;

use fair_accept::{Direction, Failure, RunOutcome, TestId, TestTarget, Unrecorded, Verdict};
use fair_form::{Format, Print, Printer, Raw};

/// Version header of `review.tsv`.
const HEADER: &str = "# fair-review 1";
const META_PREFIX: &str = "# meta\t";

/// Maximum plan-review send-backs per planning cycle.
pub(super) const MAX_PLAN_SEND_BACKS: u8 = 1;
/// Maximum writer rework send-backs per review cycle.
pub(super) const MAX_SEND_BACKS: u8 = 1;

/// Outcome of running a counterexample patch against the crate's entire active test suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PatchOutcome {
    /// A wrong patch killed by one or more tests in the crate suite.
    Caught(Vec<TestId>),
    /// A wrong patch under which every test in the crate suite passed.
    Survived,
    /// A permitted patch under which every test in the crate suite passed.
    Clean,
    /// A permitted patch that caused one or more tests to fail (or fail to compile after `src` built).
    FalseReject(Vec<TestId>),
    /// The patch did not build (`src` indicates whether the crate's own `src` compiled).
    Unbuilt { src: bool, reason: String },
    /// The patch touched files outside `<crate>/src/` or touched test code.
    OutOfScope(String),
    /// The patch did not apply cleanly.
    Unapplied(String),
}

impl PatchOutcome {
    /// Whether this wrong patch applied, stayed in scope, compiled both `src` and tests, and
    /// actually executed the test suite (`Caught` or `Survived`).
    pub(super) fn tested_wrong(&self) -> bool {
        todo!()
    }

    /// Whether this outcome requires a judge ruling.
    pub(super) fn needs_judge(&self) -> bool {
        todo!()
    }
}

/// One counterexample patch run against the crate's active test suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SuiteCounter {
    pub(super) id: usize,
    pub(super) intent: String,
    pub(super) direction: Direction,
    pub(super) claim: String,
    pub(super) diff: String,
    pub(super) outcome: PatchOutcome,
    pub(super) verdict: Option<Verdict>,
}

impl SuiteCounter {
    /// Whether the judge upheld this counterexample as a real problem requiring writer rework. A
    /// slip the tests no longer compile under is still one, since no test ran against it.
    pub(super) fn upheld_problem(&self) -> bool {
        todo!()
    }
}

/// One test failure on the real code (or an upheld dispute ruling kept on a guarding test).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RealFailure {
    pub(super) intent: String,
    pub(super) test: TestId,
    pub(super) outcome: RunOutcome,
    pub(super) ruling: Option<Failure>,
}

/// Persisted review state for one crate under `<verify>/accepted/<crate-slug>/review.tsv`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SuiteReview {
    /// Monotonic count of accepted turns for this crate, ensuring unique step working folders.
    pub(super) turn: u32,
    pub(super) plan_rounds: u8,
    pub(super) plan_feedback: Option<String>,
    pub(super) pre_body_send_backs: u8,
    pub(super) send_backs: u8,
    pub(super) reviewed_digest: Option<String>,
    pub(super) failures: Vec<RealFailure>,
    pub(super) counters: Vec<SuiteCounter>,
    /// Upheld crate-wide (`*`) wrong slips carried across a bounded post-body plan revision
    /// (`revision: 0 -> 1`) so the next review mechanically verifies the revised suite kills them.
    pub(super) carried_slips: Vec<SuiteCounter>,
    /// Dispute rulings where the judge confirmed a guarding test checks the design (`test -> why`).
    pub(super) upheld_guards: Vec<(TestId, String)>,
}

impl SuiteReview {
    pub(super) fn has_code_break(&self) -> bool {
        todo!()
    }

    pub(super) fn unruled_failures(&self) -> Vec<&RealFailure> {
        todo!()
    }

    pub(super) fn unfounded_failures(&self) -> Vec<&RealFailure> {
        todo!()
    }

    pub(super) fn code_breaks(&self) -> Vec<&RealFailure> {
        todo!()
    }

    pub(super) fn unruled_counters(&self) -> Vec<&SuiteCounter> {
        todo!()
    }

    pub(super) fn upheld_problems(&self) -> Vec<&SuiteCounter> {
        todo!()
    }

    /// Tests directly blamed by an unfounded real-code failure (`Failure::Test`) or an upheld
    /// `FalseReject` permitted patch, which the writer is allowed to update or supersede.
    pub(super) fn reworkable_tests(&self) -> BTreeSet<TestId> {
        todo!()
    }

    pub(super) fn next_counter_id(&self) -> usize {
        todo!()
    }

    pub(super) fn guard_ruling(&self, test: &TestId) -> Option<&str> {
        todo!()
    }

    pub(super) fn record_guard_ruling(&mut self, test: TestId, why: String) {
        todo!()
    }
}

impl Format for SuiteReview {
    type Fault = Unrecorded;

    fn read(raw: Raw<'_>) -> Result<SuiteReview, Unrecorded> {
        todo!()
    }
}

impl Print for SuiteReview {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

fn parse_review_row(line: &str, review: &mut SuiteReview) -> Result<(), String> {
    todo!()
}

fn parse_meta(meta: &str, review: &mut SuiteReview) -> Result<(), String> {
    todo!()
}

fn format_test_id(test: &TestId) -> String {
    todo!()
}

fn parse_test_id(cell: &str) -> Result<TestId, String> {
    todo!()
}

fn format_test_list(tests: &[TestId]) -> String {
    todo!()
}

fn parse_test_list(cell: &str) -> Result<Vec<TestId>, String> {
    todo!()
}

fn format_patch_outcome(outcome: &PatchOutcome) -> String {
    todo!()
}

fn parse_patch_outcome(cell: &str) -> Result<PatchOutcome, String> {
    todo!()
}

fn format_run_outcome(outcome: &RunOutcome) -> String {
    todo!()
}

fn parse_run_outcome(cell: &str) -> Result<RunOutcome, String> {
    todo!()
}

fn parse_failure_ruling(raw_cell: &str) -> Result<Option<Failure>, String> {
    todo!()
}

fn parse_counter_verdict(direction: Direction, raw_cell: &str) -> Result<Option<Verdict>, String> {
    todo!()
}

fn escape(text: &str) -> String {
    todo!()
}

fn unescape(text: &str) -> Result<String, String> {
    todo!()
}

fn split_unescaped(text: &str, sep: char) -> Vec<&str> {
    todo!()
}

impl fmt::Display for PatchOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
