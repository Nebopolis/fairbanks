//! Crate-level budgeted test plans (`plan.tsv`): a compact set of behavioral test intents linked
//! to design statements as staling vocabulary rather than per-statement obligations, with explicit
//! support for adopted-crate retained tests and bounded post-body revision.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::PathBuf;
use std::str::FromStr;

use fair_base::Unparsed;
use fair_form::{Format, Print, Printer, Printout, Raw};

use crate::table::{entries, escape, fields, unescape};
use crate::{ItemPath, Statement, TestId, TestTarget, Unrecorded};

/// The version header of `plan.tsv`.
const HEADER: &str = "# fair-plan 1";
/// Prefix of the metadata line carrying crate budget, revision, and review state.
const META_PREFIX: &str = "# meta\t";
/// Column header comment written below the metadata line.
const COLUMNS: &str = "# kind\tid\tstatus\tplacement\tstatements\titems\ttests\tsummary";
/// Placeholder cell for unused columns on deferral rows.
const EMPTY_CELL: &str = "-";

/// Maximum post-body plan revisions allowed after the initial plan (0 = initial, 1 = revised).
pub const MAX_PLAN_REVISIONS: u8 = 1;

/// Computes a bounded default test budget for a crate given its design statement count and the
/// number of incumbent tests already present in an adopted crate.
///
/// Fresh crates (`existing_tests == 0`) target a compact suite proportional to the design surface
/// (at least 6, at most 36). Adopted crates preserve headroom for incumbent tests while leaving
/// room for targeted gap tests without forcing rewrites.
#[must_use]
pub fn default_budget(statements: usize, existing_tests: usize) -> usize {
    todo!()
}

/// Stamps the current fingerprints of `ids` from `statements`; IDs absent from `statements` are
/// omitted.
#[must_use]
pub fn stamp_statements<'a>(
    ids: impl IntoIterator<Item = &'a str>,
    statements: &[Statement],
) -> BTreeMap<String, String> {
    todo!()
}

/// Where tests fulfilling an intent live.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Placement {
    /// Public API / crate-level test (`tests/<file>.rs` or `compile-fail`), written blind to
    /// function bodies against the skeleton or stubbed interface.
    Interface,
    /// Inline test placed in the module defining a named private item, written only where a
    /// private-member test is simpler than driving through the public API.
    Inline(ItemPath),
}

impl fmt::Display for Placement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl FromStr for Placement {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<Placement, Unparsed> {
        todo!()
    }
}

/// Lifecycle state of one planned test intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntentStatus {
    /// Planned but not yet written.
    Planned,
    /// Tests written, compiled, and frozen in `placed.tsv`, awaiting bodies or post-body review.
    Placed,
    /// Incumbent test(s) from an adopted crate, kept in place and guarding immediately.
    Retained,
    /// Verified by adversarial review and judge, actively guarding the crate.
    Accepted,
}

impl IntentStatus {
    /// Whether this intent is settled and needs no further writer or review step unless staled.
    #[must_use]
    pub const fn is_settled(self) -> bool {
        todo!()
    }
}

impl fmt::Display for IntentStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl FromStr for IntentStatus {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<IntentStatus, Unparsed> {
        todo!()
    }
}

/// One budgeted test intent inside a crate's [`TestPlan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intent {
    /// Stable identifier unique within this crate's plan.
    pub id: String,
    /// Plain description of the behavior, edge case, invariant, or error path this intent checks.
    pub summary: String,
    /// Where its tests sit (`Interface` or `Inline(private_item)`).
    pub placement: Placement,
    /// Current lifecycle status.
    pub status: IntentStatus,
    /// Design statements linked to this intent (`statement_id -> fingerprint`) for targeted
    /// staleness when the design moves. Statements are vocabulary, not obligations.
    pub statements: BTreeMap<String, String>,
    /// Rust items in the crate exercised by this intent.
    pub items: BTreeSet<ItemPath>,
    /// Concrete test cases currently fulfilling this intent. Non-empty once `Placed`, `Retained`,
    /// or `Accepted`.
    pub tests: BTreeSet<TestId>,
}

/// Why a design area or set of statements is intentionally omitted from standalone intents.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeferKind {
    /// Observed sufficiently by the named intent's tests.
    CoveredBy(String),
    /// Enforced statically by Rust types or visibility so no compiling code can violate it.
    TypeHeld,
    /// Not directly observable by Rust tests at this layer.
    Unobservable,
    /// Lower priority than selected intents under the crate's test budget.
    OutOfBudget,
}

impl fmt::Display for DeferKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl FromStr for DeferKind {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<DeferKind, Unparsed> {
        todo!()
    }
}

/// Optional explicit note explaining why a group of statements needs no standalone intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deferral {
    /// Stable identifier unique among deferrals in this plan.
    pub id: String,
    /// Reason category.
    pub kind: DeferKind,
    /// Short rationale shown to plan reviewers.
    pub why: String,
    /// Linked statements (`statement_id -> fingerprint`) so a design edit stales the deferral.
    pub statements: BTreeMap<String, String>,
    /// Related Rust items, if any.
    pub items: BTreeSet<ItemPath>,
}

/// A crate's budgeted test plan (`plan.tsv`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestPlan {
    /// Target maximum number of tests for this crate.
    pub budget: usize,
    /// Plan revision count (`0` = initial plan, `1` = post-body revision).
    pub revision: u8,
    /// Whether plan review accepted this revision of the plan.
    pub reviewed: bool,
    /// Ordered behavioral test intents.
    pub intents: Vec<Intent>,
    /// Optional explicit deferrals for areas intentionally left without standalone intents.
    pub deferrals: Vec<Deferral>,
}

impl Default for TestPlan {
    fn default() -> TestPlan {
        todo!()
    }
}

impl TestPlan {
    /// Checks structural invariants on this plan, returning every violation found. A plan with none reads back as it was written.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        todo!()
    }

    /// Whether `plan.tsv` holds this plan whole.
    fn reads_back(&self) -> Result<(), String> {
        todo!()
    }

    /// Every structural invariant this plan breaks.
    fn broken_rules(&self) -> Vec<String> {
        todo!()
    }

    /// Whether a post-body revision is still within the plan revision budget.
    #[must_use]
    pub fn can_revise(&self) -> bool {
        todo!()
    }

    /// Distinct tests currently listed across all intents.
    #[must_use]
    pub fn distinct_tests(&self) -> BTreeSet<TestId> {
        todo!()
    }

    /// Projected suite size: distinct tests already named plus one slot per unplaced `Planned`
    /// intent that does not yet list tests.
    #[must_use]
    pub fn projected_size(&self) -> usize {
        todo!()
    }

    /// Intents whose linked statements changed fingerprint or were removed from `statements`.
    ///
    /// Statements not linked to any intent never stale an intent on their own.
    #[must_use]
    pub fn stale_intents(&self, statements: &[Statement]) -> Vec<String> {
        todo!()
    }

    /// Deferrals whose linked statements changed fingerprint or were removed from `statements`, or
    /// whose [`DeferKind::CoveredBy`] target intent is stale or missing.
    #[must_use]
    pub fn stale_deferrals(&self, statements: &[Statement]) -> Vec<String> {
        todo!()
    }

    /// Tests that actively guard the crate against regressions while code tasks run.
    ///
    /// Always includes tests of non-stale [`IntentStatus::Accepted`] and
    /// [`IntentStatus::Retained`] intents so adopted crates keep incumbent test protection
    /// immediately. When `include_placed` is `true`, also includes non-stale
    /// [`IntentStatus::Placed`] tests so `bodies` runs blind interface tests placed on the
    /// skeleton. Any test also listed by a stale intent is excluded so a moved design statement
    /// does not falsely block code updates.
    #[must_use]
    pub fn guarding_tests(&self, statements: &[Statement], include_placed: bool) -> Vec<TestId> {
        todo!()
    }

    /// All incumbent tests currently held under [`IntentStatus::Retained`] intents.
    #[must_use]
    pub fn retained_tests(&self) -> BTreeSet<TestId> {
        todo!()
    }

    /// Planned intents placed at the public interface that still need a writer pass.
    pub fn pending_interface(&self) -> impl Iterator<Item = &Intent> {
        todo!()
    }

    /// Planned intents placed inline on a private member that still need a writer pass.
    pub fn pending_inline(&self) -> impl Iterator<Item = &Intent> {
        todo!()
    }

    /// Whether this plan is completely settled against `statements`: reviewed, zero stale intents
    /// or deferrals, and every intent is either `Accepted` or `Retained`.
    #[must_use]
    pub fn is_settled(&self, statements: &[Statement]) -> bool {
        todo!()
    }

    /// Looks up an intent by its ID.
    #[must_use]
    pub fn intent(&self, id: &str) -> Option<&Intent> {
        todo!()
    }

    /// Mutably looks up an intent by its ID.
    #[must_use]
    pub fn intent_mut(&mut self, id: &str) -> Option<&mut Intent> {
        todo!()
    }
}

fn validate_meta(plan: &TestPlan, errors: &mut Vec<String>) {
    todo!()
}

fn validate_intent(intent: &Intent, errors: &mut Vec<String>) {
    todo!()
}

fn validate_defer(defer: &Deferral, errors: &mut Vec<String>) {
    todo!()
}

fn current_fingerprints(statements: &[Statement]) -> BTreeMap<&str, &str> {
    todo!()
}

fn links_moved(linked: &BTreeMap<String, String>, current: &BTreeMap<&str, &str>) -> bool {
    todo!()
}

impl Format for TestPlan {
    type Fault = Unrecorded;

    fn read(raw: Raw<'_>) -> Result<TestPlan, Unrecorded> {
        todo!()
    }
}

impl Print for TestPlan {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

fn parse_meta(meta: &str) -> Result<TestPlan, String> {
    todo!()
}

fn parse_intent(
    [id, status, placement, statements, items, tests, summary]: [&str; 7],
) -> Result<Intent, String> {
    todo!()
}

fn parse_defer([id, kind, statements, items, why]: [&str; 5]) -> Result<Deferral, String> {
    todo!()
}

fn format_statements(statements: &BTreeMap<String, String>) -> String {
    todo!()
}

fn parse_statements(cell: &str) -> Result<BTreeMap<String, String>, String> {
    todo!()
}

fn format_items(items: &BTreeSet<ItemPath>) -> String {
    todo!()
}

fn parse_items(cell: &str) -> Result<BTreeSet<ItemPath>, String> {
    todo!()
}

fn format_tests(tests: &BTreeSet<TestId>) -> String {
    todo!()
}

fn parse_tests(cell: &str) -> Result<BTreeSet<TestId>, String> {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;

    use fair_form::{Format as _, Printout};

    use super::{
        DeferKind, Deferral, Intent, IntentStatus, Placement, TestPlan, default_budget,
        stamp_statements,
    };
    use crate::{ItemPath, Statement, TestId, TestTarget};

    fn stmt(id: &str, fp: &str) -> Statement {
        todo!()
    }

    fn item(krate: &str, path: &str) -> ItemPath {
        todo!()
    }

    fn test_id(krate: &str, target: TestTarget, name: &str) -> TestId {
        todo!()
    }

    #[test]
    fn a_plan_its_file_would_not_read_back_is_not_valid() {
        todo!()
    }

    #[test]
    fn plan_round_trips_through_tsv_and_enforces_structural_invariants() {
        todo!()
    }

    #[test]
    fn staleness_tracks_linked_statements_shared_guards_and_covered_deferrals() {
        todo!()
    }

    #[test]
    fn invalid_plan_tsv_reports_line_numbers_and_rejects_silent_drops() {
        todo!()
    }
}
