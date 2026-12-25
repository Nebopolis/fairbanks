//! The `accepted_tests` layer: crate-level budgeted test planning, blind test placement,
//! whole-suite adversarial patch review, judge rulings, and regression guarding. Works for both
//! fresh rebuilds and adopted crates with incumbent tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use fair_accept::{
    Failure, IntentStatus, ItemPath, PlacedSnapshots, Placement, RunOutcome, Scope, Statement,
    TestId, TestKind, TestPlan, TestTarget,
};
use fair_base::{
    Digest, Files, FilesAs as _, NodeKey, PartKey, RepoDir, RepoEntry, RepoPath, StatedSubject,
    Tier,
};
use fair_code::{CodeFiles, CodeItem, CodeItems, InPackage, ItemKind, ItemName, Manifest, Symbol};
use fair_lang::{Covering, DeliverableOf, LayerName, PlainFolder};
use fair_layer::{
    Accepting, AtLanding, BriefText, Direction as Carry, Findings, LandOver, Layer, LayerError,
    LayerFacts, Offered, OrderFacts, Over, Reads, RunsPrograms, RunsTasks, StageProgram, Steps,
    TaskOver, TaskWhy, Token, UnitKey, Units, Unrealized, Writing,
};
use fair_rust_tests::ACCEPTED_MODULE;

use crate::accounted::Taken;
use crate::oracle::verdict_row_key;
use crate::target::{VerifyFinding, code_folders};

mod briefs;
mod review;
mod steps;
mod wiring;

use review::{MAX_SEND_BACKS, SuiteReview};
pub(crate) use wiring::Wiring;

/// Files stored in `<verify>/accepted/<crate-slug>/`.
const PLAN_FILE: RepoPath = fair_base::fixed!(RepoPath, "plan.tsv");
const PLACED_FILE: RepoPath = fair_base::fixed!(RepoPath, "placed.tsv");
const REVIEW_FILE: RepoPath = fair_base::fixed!(RepoPath, "review.tsv");

/// Role briefs.
const PLANNER: &str = include_str!("accepted/planner.md");
const PLAN_REVIEWER: &str = include_str!("accepted/plan-reviewer.md");
const WRITER: &str = include_str!("accepted/writer.md");
const REVIEWER: &str = include_str!("accepted/reviewer.md");
const JUDGE: &str = include_str!("accepted/judge.md");
const PLANNER_COST: &str = include_str!("accepted/planner-cost.md");
const WRITER_COST: &str = include_str!("accepted/writer-cost.md");
const REVIEWER_COST: &str = include_str!("accepted/reviewer-cost.md");
const JUDGE_COST: &str = include_str!("accepted/judge-cost.md");

const SOURCE: RepoDir = fair_base::fixed!(RepoDir, "src");
const TESTS: RepoDir = fair_base::fixed!(RepoDir, "tests");
const COMPILE_FAIL: RepoDir = fair_base::fixed!(RepoDir, "tests/compile_fail");
const MANIFEST: RepoPath = fair_base::fixed!(RepoPath, "Cargo.toml");

pub(crate) struct Accepted(LayerFacts);

impl Accepted {
    pub(crate) fn new() -> Self {
        todo!()
    }
}

/// Lifecycle phase of one crate's test suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Phase {
    /// Draft or update `plan.tsv` (initial plan, plan-review revision, or stale design links).
    Plan,
    /// Review `plan.tsv` against design, budget, and incumbent retention.
    PlanReview,
    /// Write blind tests for `Planned` intents, or rework tests after judge rulings.
    Write,
    /// Pre-body interface tests are placed on skeleton stubs; parked until `bodies` lands.
    AwaitBodies,
    /// Counter the crate's active test suite with wrong and permitted patches.
    Review,
    /// Rule on real-code failures, surviving wrong patches, or false-reject permitted patches.
    Judge,
    /// A test failed on real code and the judge ruled the code at fault; parks behind code owner.
    Breaks,
    /// Send-backs exhausted with unresolved upheld problems.
    Exhausted,
    /// Plan reviewed, all intents `Accepted` or `Retained`, fresh against linked statements.
    Settled,
}

impl Phase {
    fn open(self) -> bool {
        todo!()
    }

    fn role_name(self) -> Option<&'static str> {
        todo!()
    }

    fn tier(self) -> Option<Tier> {
        todo!()
    }
}

/// One inline test file for an `Inline` intent inside a module's `accepted_tests` folder.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Inline {
    /// The production module source file declaring `#[cfg(test)] mod accepted_tests;`.
    pub(super) source: RepoPath,
    /// The listing file (`<mod>/accepted_tests.rs`).
    pub(super) listing: RepoPath,
    /// The intent's inline test file (`<mod>/accepted_tests/<intent>.rs`).
    pub(super) file: RepoPath,
    /// Rust module path prefix under the crate (for example `rows::accepted_tests::intent_a`).
    pub(super) module: String,
}

/// One Rust crate covered by a `deliver.verify` with `accepted_tests = true`.
pub(super) struct CrateSuite {
    pub(super) unit: UnitKey,
    pub(super) slug: String,
    /// Persisted folder `<verify>/accepted/<slug>`.
    pub(super) folder: RepoDir,
    /// Crate root folder (for example `crates/facts/fair-facts` or `alpha`).
    pub(super) code: RepoDir,
    /// Authoritative crate identifiers from `Cargo.toml` (`package.name`, `lib.name`) and folder
    /// basename, used to normalize redundant crate-name prefixes in draft plans and `written.tsv`.
    pub(super) crate_names: Vec<String>,
    /// Default crate test file name under `<code >/tests/` (for example `fair_facts_behavior.rs`).
    pub(super) test_file: RepoPath,
    pub(super) deliverable: NodeKey,
    pub(super) statements: Vec<Statement>,
    pub(super) nodes: BTreeSet<NodeKey>,
    pub(super) existing_tests: Vec<TestId>,
    pub(super) plan: Option<TestPlan>,
    pub(super) placed: PlacedSnapshots,
    review: SuiteReview,
    pub(super) inlines: BTreeMap<String, Inline>,
    /// `Inline` intents whose target private item is currently absent from `src/`.
    pub(super) missing_inlines: Vec<(String, ItemPath)>,
    pub(super) suite_digest: String,
    /// True before `module_map`/`skeleton` creates any production `.rs` file under `<code >/src/`.
    pub(super) cold_start: bool,
    /// Production `.rs` files under `<code >/src/` still carrying `// fair-skeleton-stub`.
    pub(super) stub_files: BTreeSet<RepoPath>,
    pub(super) phase: Phase,
    pub(super) guarding: Vec<TestId>,
}

impl CrateSuite {
    /// Whether the crate has not yet finished implementing production bodies (cold start before
    /// `skeleton`, or at least one production file still carries `// fair-skeleton-stub`).
    pub(super) fn has_skeleton_stubs(&self) -> bool {
        todo!()
    }

    /// Whether this crate is running pre-body planning or interface test placement on skeleton
    /// stubs, before `bodies` runs. Excludes `Phase::Breaks` so code breaks never cycle with
    /// `bodies` via `Token::Tests`.
    pub(super) fn pre_body_open(&self) -> bool {
        todo!()
    }
    pub(super) fn plan_file(&self) -> RepoPath {
        todo!()
    }

    pub(super) fn placed_file(&self) -> RepoPath {
        todo!()
    }

    pub(super) fn review_file(&self) -> RepoPath {
        todo!()
    }

    pub(super) fn dispute_dir(&self) -> RepoDir {
        todo!()
    }

    pub(super) fn disputed(&self, task: &TaskOver<'_, Shape>) -> bool {
        todo!()
    }

    /// Unique working folder for the current step so `steps_in_change` advances cleanly.
    pub(super) fn step(&self) -> Option<RepoDir> {
        todo!()
    }

    pub(super) fn step_file(&self, name: &RepoPath) -> RepoPath {
        todo!()
    }

    pub(super) fn has_cost_statement(&self) -> bool {
        todo!()
    }

    pub(super) fn krate_path(&self) -> PathBuf {
        todo!()
    }

    pub(super) fn active_tests(&self) -> Vec<TestId> {
        todo!()
    }

    /// Intents that must be written or reworked in the current `Phase::Write` turn.
    pub(super) fn write_targets(&self) -> Vec<String> {
        todo!()
    }
}

/// Shared source of truth for which intents require writing or rework in `Phase::Write`, used by
/// both `phase_of` and `CrateSuite::write_targets` so they never diverge.
fn pending_write_targets(
    plan: &TestPlan,
    review: &SuiteReview,
    has_skeleton_stubs: bool,
) -> Vec<String> {
    todo!()
}

/// All crates covered by a `deliver.verify` with `accepted_tests = true`.
pub(crate) struct Shape {
    pub(super) crates: Vec<CrateSuite>,
    pub(super) untied: Vec<Taken>,
    pub(super) all_code_dirs: Vec<RepoDir>,
}

/// Derives the crate's next phase strictly from its persisted artifacts, skeleton state, missing
/// inline targets, and current statements.
fn phase_of(
    plan: Option<&TestPlan>,
    statements: &[Statement],
    review: &SuiteReview,
    current_suite_digest: &str,
    has_skeleton_stubs: bool,
    has_missing_inlines: bool,
) -> Phase {
    todo!()
}

impl Layer for Accepted {
    type Shape = Shape;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<Shape, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, shape: &Shape, units: &mut Units) {
        todo!()
    }

    fn unrealized(
        &self,
        _: &Over<'_>,
        shape: &Shape,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        todo!()
    }

    fn at_land(
        &self,
        land: &LandOver<'_, Shape>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Shape>> {
        todo!()
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<Shape>> {
        todo!()
    }

    fn steps(&self, direction: Carry) -> Steps<'_, Shape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, Shape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        task: &TaskOver<'_, Shape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn check(&self, _: &Over<'_>, shape: &Shape, found: &mut Findings) -> Result<(), LayerError> {
        todo!()
    }
}

impl RunsTasks<Shape> for Accepted {
    fn no_question(&self, task: &TaskOver<'_, Shape>) -> Result<bool, LayerError> {
        todo!()
    }

    fn tier(&self, task: &TaskOver<'_, Shape>) -> Result<Option<Tier>, LayerError> {
        todo!()
    }

    fn order(
        &self,
        _: &Over<'_>,
        shape: &Shape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

impl RunsPrograms<Shape> for Accepted {
    fn programs(&self, shape: &Shape) -> Vec<StageProgram> {
        todo!()
    }

    fn reached(&self, shape: &Shape, nodes: &BTreeSet<NodeKey>) -> bool {
        todo!()
    }

    fn runs_on(&self, direction: Carry) -> bool {
        todo!()
    }

    fn judge(
        &self,
        over: &Over<'_>,
        shape: &Shape,
        outputs: &[(RepoPath, &std::path::Path)],
        stop: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

/// Guarding tests runnable at this revision: every guarding test once no skeleton stubs remain, or
/// in a mixed stub + real-body crate, only tests whose owning intent's tied items all live in
/// non-stub files (plus `CompileFail` checks).
fn runnable_guards_now(over: &Over<'_>, suite: &CrateSuite) -> Result<Vec<TestId>, LayerError> {
    todo!()
}

/// Whether `outcome` failed inside a file still carrying `// fair-skeleton-stub` (for example a
/// transitive `todo!()` call into a still-stubbed sibling module).
fn failure_hits_stub(suite: &CrateSuite, outcome: &RunOutcome) -> bool {
    todo!()
}

/// Matches a rustc panic location (`<path>:<line>:<col>`) emitted from a standalone crate, a
/// repo-root workspace, or a nested Cargo workspace against a repo-relative stub file path.
fn panic_path_matches_stub(crate_dir: &RepoDir, stub: &RepoPath, location: &str) -> bool {
    todo!()
}

pub(super) fn suites_of<'t>(task: &'t TaskOver<'_, Shape>) -> impl Iterator<Item = &'t CrateSuite> {
    todo!()
}

fn guarding_suites(shape: &Shape) -> impl Iterator<Item = &CrateSuite> {
    todo!()
}

pub(super) fn crate_scope(krate: &std::path::Path) -> Scope {
    todo!()
}

pub(super) fn crate_slug(dir: &RepoDir) -> String {
    todo!()
}

pub(super) fn crate_folder(verify: &RepoDir, code: &RepoDir) -> RepoDir {
    todo!()
}

pub(super) fn working(name: &str) -> RepoDir {
    todo!()
}

fn unit_of(slug: &str) -> UnitKey {
    todo!()
}

pub(super) fn read_plan(
    files: &dyn Files,
    folder: &RepoDir,
) -> Result<Option<TestPlan>, LayerError> {
    todo!()
}

pub(super) fn read_placed(
    files: &dyn Files,
    folder: &RepoDir,
) -> Result<PlacedSnapshots, LayerError> {
    todo!()
}

fn read_review(files: &dyn Files, folder: &RepoDir) -> Result<SuiteReview, LayerError> {
    todo!()
}

/// Resolved and unresolved `Placement::Inline` intents from a crate's `plan.tsv`.
#[derive(Default)]
pub(super) struct PlannedInlines {
    pub(super) resolved: BTreeMap<String, Inline>,
    pub(super) missing: Vec<(String, ItemPath)>,
}

/// Computes inline test file mappings for every `Placement::Inline` intent in `plan`, plus any
/// `(intent_id, item_path)` pairs whose target item is currently absent from the crate's code.
pub(super) fn plan_inlines(
    over: &Over<'_>,
    dir: &RepoDir,
    plan: &TestPlan,
) -> Result<PlannedInlines, LayerError> {
    todo!()
}

/// Returns `(cold_start, stub_files)`: `cold_start` is true when `<dir>/src/` has zero production
/// `.rs` files yet; `stub_files` holds every production `.rs` file carrying `// fair-skeleton-stub`.
fn crate_stub_state(
    over: &Over<'_>,
    dir: &RepoDir,
) -> Result<(bool, BTreeSet<RepoPath>), LayerError> {
    todo!()
}

pub(super) fn krate_text_of(dir: &RepoDir) -> &str {
    todo!()
}

pub(super) fn krate_path_of(dir: &RepoDir) -> PathBuf {
    todo!()
}

fn collect_crate_names(dir: &RepoDir, pkg_name: &str, lib_word: &str) -> Vec<String> {
    todo!()
}

pub(super) fn intent_module_ident(id: &str) -> String {
    todo!()
}

fn is_rust_keyword(word: &str) -> bool {
    todo!()
}

/// Discovers existing `#[test]` items across `<code >/tests/` and `<code >/src/` using `fair-code`,
/// skipping host-managed `accepted_tests` inline files and disambiguating `src/main.rs` submodules
/// in dual lib+bin crates.
pub(super) fn discover_existing_tests(
    over: &Over<'_>,
    dir: &RepoDir,
) -> Result<Vec<TestId>, LayerError> {
    todo!()
}

fn join_mod_prefix(prefix: &str, sym: &str) -> String {
    todo!()
}

fn integration_target_and_prefix(
    files: &dyn Files,
    dir: &RepoDir,
    under_tests: &str,
) -> Result<Option<(TestTarget, String)>, LayerError> {
    todo!()
}

fn src_target_and_prefix(
    dir: &RepoDir,
    path: &RepoPath,
    has_lib: bool,
    pkg_name: &str,
) -> Option<(TestTarget, String)> {
    todo!()
}

/// Deterministic digest over a plan's intents, the current source text of every active test
/// (including unwired inline test files) and the helpers those tests may call, in the crate at
/// `dir`, so post-settle edits of either wake review while unchanged second settles do zero work.
pub(super) fn compute_suite_digest(
    reading: &CodeFiles,
    files: &dyn Files,
    (dir, inlines): (&RepoDir, &BTreeMap<String, Inline>),
    plan: &TestPlan,
) -> Result<String, LayerError> {
    todo!()
}

/// What each file of the crate at `dir` holds beside its tests that a test of `targets` may call:
/// of a target's own file and an inline test file what no `#[test]` holds, of `src/` the same of
/// its test code, and the whole of a module in a folder of `tests/`. A file with none is left out.
fn test_helpers(
    reading: &CodeFiles,
    files: &dyn Files,
    (dir, inlines): (&RepoDir, &BTreeMap<String, Inline>),
    targets: &BTreeSet<&TestTarget>,
) -> Result<Vec<(RepoPath, String)>, LayerError> {
    todo!()
}

/// The definitions `code` holds beside `tests`, a line each: no import, module line, attribute, comment or lone brace.
pub(super) fn beside_tests(code: &str, tests: &[&str]) -> String {
    todo!()
}

/// The `#[test]` functions in `file` as `files` holds it.
pub(super) fn tests_in(
    reading: &CodeFiles,
    files: &dyn Files,
    file: &RepoPath,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

/// Reads the exact Rust source of `test` from `files` (handling both unwired inline test files
/// and every target/submodule layout in `files`, without falling back to pre-task files).
pub(super) fn test_source_in_files(
    reading: &CodeFiles,
    files: &dyn Files,
    inlines: &BTreeMap<String, Inline>,
    test: &TestId,
) -> Result<Option<String>, LayerError> {
    todo!()
}

fn crate_pkg_name(files: &dyn Files, dir: &RepoDir) -> Result<String, LayerError> {
    todo!()
}

fn crate_word(files: &dyn Files, dir: &RepoDir) -> Result<String, LayerError> {
    todo!()
}

#[cfg(test)]
mod tests;
