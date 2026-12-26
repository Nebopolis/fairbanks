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
        let mut facts = LayerFacts::new(fair_base::fixed!(LayerName, "accepted_tests"));
        facts.room = 1;
        facts.checks_written = true;
        facts.steps_in_change = true;
        facts.takes_findings = true;
        facts.rules_ahead = true;
        facts.reads_covered_inputs = true;
        Self(facts)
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
        !matches!(self, Phase::AwaitBodies | Phase::Settled | Phase::Exhausted)
    }

    fn role_name(self) -> Option<&'static str> {
        match self {
            Phase::Plan => Some("plan"),
            Phase::PlanReview => Some("plan-review"),
            Phase::Write => Some("writer"),
            Phase::Breaks => Some("breaks"),
            Phase::Review => Some("reviewer"),
            Phase::Judge => Some("judge"),
            Phase::AwaitBodies | Phase::Exhausted | Phase::Settled => None,
        }
    }

    fn tier(self) -> Option<Tier> {
        match self {
            Phase::Plan | Phase::PlanReview | Phase::Review | Phase::Judge => Some(Tier::STRONG),
            Phase::Write | Phase::Breaks => Some(Tier::STANDARD),
            Phase::AwaitBodies | Phase::Exhausted | Phase::Settled => None,
        }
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
        self.cold_start || !self.stub_files.is_empty()
    }

    /// Whether this crate is running pre-body planning or interface test placement on skeleton
    /// stubs, before `bodies` runs. Excludes `Phase::Breaks` so code breaks never cycle with
    /// `bodies` via `Token::Tests`.
    pub(super) fn pre_body_open(&self) -> bool {
        self.has_skeleton_stubs()
            && matches!(self.phase, Phase::Plan | Phase::PlanReview | Phase::Write)
    }
    pub(super) fn plan_file(&self) -> RepoPath {
        self.folder.join(&PLAN_FILE)
    }

    pub(super) fn placed_file(&self) -> RepoPath {
        self.folder.join(&PLACED_FILE)
    }

    pub(super) fn review_file(&self) -> RepoPath {
        self.folder.join(&REVIEW_FILE)
    }

    pub(super) fn dispute_dir(&self) -> RepoDir {
        self.folder.below(&working("dispute"))
    }

    pub(super) fn disputed(&self, task: &TaskOver<'_, Shape>) -> bool {
        task.facts().why.contains(&TaskWhy::Found) && !self.guarding.is_empty()
    }

    /// Unique working folder for the current step so `steps_in_change` advances cleanly.
    pub(super) fn step(&self) -> Option<RepoDir> {
        let role = self.phase.role_name()?;
        let name = format!("{role}-t{}", self.review.turn);
        Some(self.folder.below(&working(&name)))
    }

    pub(super) fn step_file(&self, name: &RepoPath) -> RepoPath {
        self.step()
            .unwrap_or_else(|| self.folder.clone())
            .join(name)
    }

    pub(super) fn has_cost_statement(&self) -> bool {
        self.statements.iter().any(|s| s.cost)
    }

    pub(super) fn krate_path(&self) -> PathBuf {
        krate_path_of(&self.code)
    }

    pub(super) fn active_tests(&self) -> Vec<TestId> {
        let Some(plan) = &self.plan else {
            return Vec::new();
        };
        plan.intents
            .iter()
            .filter(|i| i.status != IntentStatus::Planned)
            .flat_map(|i| i.tests.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Intents that must be written or reworked in the current `Phase::Write` turn.
    pub(super) fn write_targets(&self) -> Vec<String> {
        let Some(plan) = &self.plan else {
            return Vec::new();
        };
        pending_write_targets(plan, &self.review, self.has_skeleton_stubs())
    }
}

/// Shared source of truth for which intents require writing or rework in `Phase::Write`, used by
/// both `phase_of` and `CrateSuite::write_targets` so they never diverge.
fn pending_write_targets(
    plan: &TestPlan,
    review: &SuiteReview,
    has_skeleton_stubs: bool,
) -> Vec<String> {
    let allowed = |intent: &fair_accept::Intent| {
        !has_skeleton_stubs || matches!(intent.placement, Placement::Interface)
    };
    let mut ids: BTreeSet<String> = plan
        .intents
        .iter()
        .filter(|i| i.status == IntentStatus::Planned && allowed(i))
        .map(|i| i.id.clone())
        .collect();
    for failure in review.unfounded_failures() {
        if let Some(intent) = plan.intent(&failure.intent) {
            if allowed(intent) {
                ids.insert(failure.intent.clone());
            }
        } else {
            for intent in &plan.intents {
                if intent.tests.contains(&failure.test) && allowed(intent) {
                    ids.insert(intent.id.clone());
                }
            }
        }
    }
    if !has_skeleton_stubs {
        for problem in review.upheld_problems() {
            let mut matched_by_test = false;
            if let review::PatchOutcome::FalseReject(failing) = &problem.outcome {
                for intent in &plan.intents {
                    if failing.iter().any(|t| intent.tests.contains(t)) {
                        ids.insert(intent.id.clone());
                        matched_by_test = true;
                    }
                }
            }
            if matched_by_test {
                continue;
            }
            if plan.intent(&problem.intent).is_some() {
                ids.insert(problem.intent.clone());
            } else {
                // Crate-wide (`*`) upheld slip: allow reworking any currently `Placed` intent (or
                // fall back to the first non-retained interface intent / first intent).
                let placed_ids: Vec<String> = plan
                    .intents
                    .iter()
                    .filter(|i| i.status == IntentStatus::Placed)
                    .map(|i| i.id.clone())
                    .collect();
                if !placed_ids.is_empty() {
                    ids.extend(placed_ids);
                } else if let Some(first) = plan.intents.iter().find(|i| {
                    matches!(i.placement, Placement::Interface)
                        && i.status != IntentStatus::Retained
                }) {
                    ids.insert(first.id.clone());
                } else if let Some(first) = plan.intents.first() {
                    ids.insert(first.id.clone());
                }
            }
        }
    }
    ids.into_iter().collect()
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
    if review.has_code_break() {
        return Phase::Breaks;
    }
    let Some(plan) = plan else {
        return Phase::Plan;
    };
    if review.plan_feedback.is_some()
        || !plan.stale_intents(statements).is_empty()
        || !plan.stale_deferrals(statements).is_empty()
        || (!has_skeleton_stubs && has_missing_inlines)
    {
        return Phase::Plan;
    }
    if !plan.reviewed {
        return Phase::PlanReview;
    }
    if plan.intents.is_empty() {
        return Phase::Settled;
    }
    if has_skeleton_stubs {
        let has_interface_unfounded = review.unfounded_failures().iter().any(|f| {
            plan.intent(&f.intent)
                .is_some_and(|i| matches!(i.placement, Placement::Interface))
                || plan.intents.iter().any(|i| {
                    matches!(i.placement, Placement::Interface) && i.tests.contains(&f.test)
                })
        });
        if has_interface_unfounded && review.pre_body_send_backs >= MAX_SEND_BACKS {
            return Phase::Exhausted;
        }
        return if pending_write_targets(plan, review, true).is_empty() {
            Phase::AwaitBodies
        } else {
            Phase::Write
        };
    }
    if !review.unruled_failures().is_empty() {
        return Phase::Judge;
    }
    if !review.unfounded_failures().is_empty() {
        return if review.send_backs < MAX_SEND_BACKS {
            Phase::Write
        } else {
            Phase::Exhausted
        };
    }
    if !review.unruled_counters().is_empty() {
        return Phase::Judge;
    }
    if !review.upheld_problems().is_empty() {
        return if review.send_backs < MAX_SEND_BACKS {
            Phase::Write
        } else {
            Phase::Exhausted
        };
    }
    if !pending_write_targets(plan, review, false).is_empty() {
        return Phase::Write;
    }
    let has_placed = plan
        .intents
        .iter()
        .any(|intent| intent.status == IntentStatus::Placed);
    if has_placed || review.reviewed_digest.as_deref() != Some(current_suite_digest) {
        return Phase::Review;
    }
    Phase::Settled
}

impl Layer for Accepted {
    type Shape = Shape;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.0
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<Shape, LayerError> {
        let mut shape = Shape {
            crates: Vec::new(),
            untied: Vec::new(),
            all_code_dirs: Vec::new(),
        };
        let verify = own.deliverable();
        if !verify.truth(&fair_rust_tests::ACCEPTED_TESTS) {
            return Ok(shape);
        }
        let design = over.design();
        shape.all_code_dirs = code_folders(design).map(|(_, dir)| dir).collect();
        for (code, dir) in code_folders(design) {
            if !fair_rust_tests::covers(design, verify, code) {
                continue;
            }
            let taken = crate::accounted::statements_of(design, over.ties()?, code.key, &dir)?;
            let mut statements = Vec::new();
            let mut nodes = BTreeSet::new();
            let mut untied_nodes = BTreeSet::new();
            for one in taken {
                if one.statement.tied.is_empty() {
                    untied_nodes.insert(one.node);
                    shape.untied.push(one);
                } else {
                    nodes.insert(one.node);
                    statements.push(one.statement);
                }
            }
            let (cold_start, stub_files) = crate_stub_state(over, &dir)?;
            let has_skeleton_stubs = cold_start || !stub_files.is_empty();
            if statements.is_empty() {
                if !has_skeleton_stubs || untied_nodes.is_empty() {
                    continue;
                }
                nodes = untied_nodes;
            }
            let slug = crate_slug(&dir);
            let folder = crate_folder(own.ships(), &dir);
            let plan = read_plan(over.files(), &folder)?;
            let placed = read_placed(over.files(), &folder)?;
            let review = read_review(over.files(), &folder)?;
            let existing_tests = discover_existing_tests(over, &dir)?;
            let PlannedInlines {
                resolved: inlines,
                missing: missing_inlines,
            } = match &plan {
                Some(p) => plan_inlines(over, &dir, p)?,
                None => PlannedInlines::default(),
            };
            let suite_digest = match &plan {
                Some(p) => compute_suite_digest(over.reading(), over.files(), (&dir, &inlines), p)?,
                None => String::new(),
            };
            let phase = phase_of(
                plan.as_ref(),
                &statements,
                &review,
                &suite_digest,
                has_skeleton_stubs,
                !missing_inlines.is_empty(),
            );
            let unfounded: BTreeSet<TestId> = review
                .unfounded_failures()
                .into_iter()
                .map(|f| f.test.clone())
                .collect();
            let mut guarding = plan
                .as_ref()
                .map_or_else(Vec::new, |p| p.guarding_tests(&statements, true));
            guarding.retain(|test| !unfounded.contains(test));
            let pkg_name = crate_pkg_name(over.files(), &dir)?;
            let krate_word = crate_word(over.files(), &dir)?;
            let crate_names = collect_crate_names(&dir, &pkg_name, &krate_word);
            let test_file = format!("{krate_word}_behavior.rs")
                .parse::<RepoPath>()
                .unwrap_or(fair_base::fixed!(RepoPath, "behavior.rs"));
            shape.crates.push(CrateSuite {
                unit: unit_of(&slug),
                slug,
                folder,
                code: dir,
                crate_names,
                test_file,
                deliverable: code.key,
                statements,
                nodes,
                existing_tests,
                plan,
                placed,
                review,
                inlines,
                missing_inlines,
                suite_digest,
                cold_start,
                stub_files,
                phase,
                guarding,
            });
        }
        Ok(shape)
    }

    fn units(&self, _: &Over<'_>, shape: &Shape, units: &mut Units) {
        for suite in &shape.crates {
            let unit = units.unit(suite.unit.clone());
            if let Some(step) = suite.step() {
                unit.write(RepoEntry::Dir(step));
            }
            unit.write(RepoEntry::File(suite.plan_file()));
            unit.write(RepoEntry::File(suite.placed_file()));
            unit.write(RepoEntry::File(suite.review_file()));
            unit.grant(RepoEntry::Dir(suite.dispute_dir()));

            if matches!(suite.phase, Phase::Write | Phase::Breaks) {
                unit.write(RepoEntry::File(
                    suite.code.below(&TESTS).join(&suite.test_file),
                ));
                if suite.statements.iter().any(|s| s.compile_fail) {
                    unit.write(RepoEntry::Dir(suite.code.below(&COMPILE_FAIL)));
                }
                if suite.phase == Phase::Write && !suite.has_skeleton_stubs() {
                    for inline in suite.inlines.values() {
                        unit.write(RepoEntry::File(inline.file.clone()));
                    }
                }
                for dir in &shape.all_code_dirs {
                    unit.grant(RepoEntry::Dir(dir.below(&TESTS)));
                }
            }
            let state_line = format!(
                "{:?}\t{}\t{}\t{}\t{}",
                suite.phase,
                suite.has_skeleton_stubs(),
                suite.missing_inlines.len(),
                suite.suite_digest,
                suite.review.turn,
            );
            unit.stale_on(&Digest::of(state_line.as_bytes()));
            for stmt in &suite.statements {
                unit.stale_on(&Digest::of(
                    format!("{}\t{}", stmt.id, stmt.fingerprint).as_bytes(),
                ));
            }
        }
    }

    fn unrealized(
        &self,
        _: &Over<'_>,
        shape: &Shape,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        let mut lacks = Unrealized::default();
        for suite in shape.crates.iter().filter(|s| s.unit == *unit) {
            if suite.phase.open() {
                lacks.nodes.extend(suite.nodes.iter().copied());
            }
        }
        Ok(lacks)
    }

    fn at_land(
        &self,
        land: &LandOver<'_, Shape>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        // Stamp carried inputs at the landed revision once a crate reaches a parked or terminal
        // phase (`AwaitBodies`, `Exhausted`, `Settled`), avoiding an extra zero-worker commit.
        for suite in &land.shape().crates {
            if !suite.phase.open() && land.facts().tasked.contains(&suite.unit) {
                out.count_carried(suite.unit.clone());
            }
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Shape>> {
        Some(self)
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<Shape>> {
        Some(self)
    }

    fn steps(&self, direction: Carry) -> Steps<'_, Shape> {
        match direction {
            Carry::Carry | Carry::Finish => Steps::judgement(),
            Carry::Back | Carry::Import => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, Shape>) -> Result<BriefText, LayerError> {
        briefs::build_brief(task)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, Shape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        steps::accept_task(task, offered, out)
    }

    fn check(&self, _: &Over<'_>, shape: &Shape, found: &mut Findings) -> Result<(), LayerError> {
        for untied in &shape.untied {
            let id = &untied.statement.id;
            let text = match untied.ops.as_deref() {
                None => format!(
                    "No Rust item is tied to the statement `{id}`, so no test can claim it."
                ),
                Some([]) => format!(
                    "No Rust item is tied to the law `{id}`, and it reads no op the crate carries, so no test can claim it."
                ),
                Some(ops) => {
                    let ops: Vec<String> = ops.iter().map(|op| format!("`{op}`")).collect();
                    format!(
                        "No Rust item is tied to the law `{id}` or to the ops it reads, {}, so no test can claim it: tie each op to the item that carries it.",
                        ops.join(", ")
                    )
                }
            };
            found.finding_on(
                VerifyFinding::UntiedStatement.declared(),
                StatedSubject::row(verdict_row_key(id)),
                fair_base::said!(text.as_str()),
            );
        }
        for suite in &shape.crates {
            for failure in suite.review.code_breaks() {
                let Some(Failure::Code(why)) = &failure.ruling else {
                    continue;
                };
                let key = format!(
                    "{}#{}#{}:{}",
                    suite.slug, failure.intent, failure.test.target, failure.test.name
                );
                let msg = format!(
                    "The code of `{}` breaks test intent `{}`: the test `{}:{}` failed on it ({why}).",
                    suite.code, failure.intent, failure.test.target, failure.test.name
                );
                found.finding_on(
                    VerifyFinding::CodeBreaks.declared(),
                    StatedSubject::row(verdict_row_key(&key)),
                    fair_base::said!(msg.as_str()),
                );
            }
            if suite.phase == Phase::Exhausted {
                let mut detail = String::new();
                for failure in suite.review.unfounded_failures() {
                    if let Some(Failure::Test(why)) = &failure.ruling {
                        let _ = write!(
                            detail,
                            "\n`{}` (failed on real code): {why}",
                            failure.test.name
                        );
                    }
                }
                for problem in suite.review.upheld_problems() {
                    let _ = write!(
                        detail,
                        "\n[{}] {} patch on `{}`: {}",
                        problem.id, problem.direction, problem.intent, problem.claim
                    );
                }
                let msg = format!(
                    "The test suite of `{}` did not settle after its send-back:{detail}",
                    suite.code
                );
                found.finding_on(
                    VerifyFinding::Unaccepted.declared(),
                    StatedSubject::row(verdict_row_key(&suite.slug)),
                    fair_base::said!(msg.as_str()),
                );
            }
        }
        Ok(())
    }
}

impl RunsTasks<Shape> for Accepted {
    fn no_question(&self, task: &TaskOver<'_, Shape>) -> Result<bool, LayerError> {
        Ok(suites_of(task).all(|suite| {
            (suite.step().is_none() || suite.statements.is_empty()) && !suite.disputed(task)
        }))
    }

    fn tier(&self, task: &TaskOver<'_, Shape>) -> Result<Option<Tier>, LayerError> {
        Ok(suites_of(task)
            .filter_map(|suite| {
                if suite.disputed(task) {
                    Some(Tier::STRONG)
                } else {
                    suite.phase.tier()
                }
            })
            .max())
    }

    fn order(
        &self,
        _: &Over<'_>,
        shape: &Shape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let mut out = BTreeMap::new();
        for suite in &shape.crates {
            if !facts.units.contains(&suite.unit) {
                continue;
            }
            let key = PartKey::Section(suite.deliverable);
            if suite.pre_body_open() {
                // Pre-body fresh build: wait for compiling skeleton stubs, place blind interface
                // tests, and emit `Token::Tests` so `bodies` runs against them.
                out.insert(
                    suite.unit.clone(),
                    Reads {
                        needs: BTreeSet::from([Token::Skeleton(key.clone())]),
                        gives: BTreeSet::from([Token::Tests(key)]),
                    },
                );
                continue;
            }
            // Post-body / adopted: wait for `bodies` (`Token::Part`) during active test phases so
            // `Plan` sees current ties and `Write`/`Review` never run on a stale pre-`bodies`
            // tree. `AwaitBodies`, `Settled`, `Exhausted`, and `Breaks` omit `Token::Part` so
            // disputes on guarding/placed tests never form a cycle with `bodies`.
            if !matches!(
                suite.phase,
                Phase::Plan | Phase::PlanReview | Phase::Write | Phase::Review | Phase::Judge
            ) {
                continue;
            }
            out.insert(
                suite.unit.clone(),
                Reads {
                    needs: BTreeSet::from([Token::Part(key)]),
                    gives: BTreeSet::new(),
                },
            );
        }
        Ok(out)
    }
}

impl RunsPrograms<Shape> for Accepted {
    fn programs(&self, shape: &Shape) -> Vec<StageProgram> {
        let mut manifests: Vec<RepoPath> = guarding_suites(shape)
            .map(|suite| suite.code.join(&MANIFEST))
            .collect();
        manifests.dedup();
        manifests.into_iter().map(StageProgram::host).collect()
    }

    fn reached(&self, shape: &Shape, nodes: &BTreeSet<NodeKey>) -> bool {
        guarding_suites(shape).any(|suite| nodes.contains(&suite.deliverable))
    }

    fn runs_on(&self, direction: Carry) -> bool {
        matches!(direction, Carry::Carry | Carry::Finish)
    }

    fn judge(
        &self,
        over: &Over<'_>,
        shape: &Shape,
        outputs: &[(RepoPath, &std::path::Path)],
        stop: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        let ran = |suite: &&CrateSuite| {
            outputs
                .iter()
                .any(|(program, _)| *program == suite.code.join(&MANIFEST))
        };
        let active: Vec<&CrateSuite> = guarding_suites(shape).filter(ran).collect();
        let Some((_, meta)) = outputs.first().filter(|_| !active.is_empty()) else {
            return Ok(());
        };
        let copy;
        let workspace = if let Some(dir) = crate::adapters::parse_host_output_meta(meta).dir {
            dir
        } else {
            copy = steps::materialized(over, shape, over.files())?;
            copy.path().to_path_buf()
        };
        let workspace = workspace_at(over, &workspace).stopped_by(stop);
        for suite in active {
            if suite.cold_start {
                continue;
            }
            let runnable = runnable_guards_now(over, suite)?;
            if runnable.is_empty() {
                continue;
            }
            let scope = crate_scope(&suite.krate_path());
            let outcomes = if suite.stub_files.is_empty() {
                fair_accept::run(workspace, &runnable, None, &[scope])
            } else {
                fair_accept::run_on_stubs(workspace, &runnable, &[scope])
            };
            for (test, outcome) in outcomes {
                if outcome == RunOutcome::Passed {
                    continue;
                }
                if let RunOutcome::Unanswered(why) = outcome {
                    return Err(LayerError::unanswered(format!(
                        "`{}:{}`: {why}",
                        test.target, test.name
                    )));
                }
                if !suite.stub_files.is_empty() && failure_hits_stub(suite, &outcome) {
                    continue;
                }
                let told = briefs::failed_test_told(suite, &test, &outcome);
                found.finding(
                    VerifyFinding::AcceptedTestFails.declared(),
                    fair_base::said!(told.as_str()),
                );
            }
        }
        Ok(())
    }
}

/// Guarding tests runnable at this revision: every guarding test once no skeleton stubs remain, or
/// in a mixed stub + real-body crate, only tests whose owning intent's tied items all live in
/// non-stub files (plus `CompileFail` checks).
fn runnable_guards_now(over: &Over<'_>, suite: &CrateSuite) -> Result<Vec<TestId>, LayerError> {
    if suite.stub_files.is_empty() {
        return Ok(suite.guarding.clone());
    }
    let Some(plan) = &suite.plan else {
        return Ok(Vec::new());
    };
    let mut runnable = Vec::new();
    for test in &suite.guarding {
        if test.target == TestTarget::CompileFail {
            runnable.push(test.clone());
            continue;
        }
        let mut touches_stub = false;
        let mut has_item = false;
        for intent in plan.intents.iter().filter(|i| i.tests.contains(test)) {
            let mut items: Vec<&ItemPath> = intent.items.iter().collect();
            for stmt_id in intent.statements.keys() {
                if let Some(stmt) = suite.statements.iter().find(|s| s.id == *stmt_id) {
                    items.extend(stmt.tied.iter());
                }
            }
            for item in items {
                has_item = true;
                match fair_accept::item_file(over.reading(), item)? {
                    Some(file) if !suite.stub_files.contains(&file) => {}
                    _ => {
                        touches_stub = true;
                        break;
                    }
                }
            }
            if touches_stub {
                break;
            }
        }
        if has_item && !touches_stub {
            runnable.push(test.clone());
        }
    }
    Ok(runnable)
}

/// The workspace at `top`, whose cargo commands run as this machine runs each check of the project.
fn workspace_at<'a>(over: &Over<'a>, top: &'a std::path::Path) -> fair_accept::Workspace<'a> {
    fair_accept::Workspace::at(top)
        .with_env(over.check_env())
        .run_by(over.check_runner())
}

/// Whether `outcome` failed inside a file still carrying `// fair-skeleton-stub` (for example a
/// transitive `todo!()` call into a still-stubbed sibling module).
fn failure_hits_stub(suite: &CrateSuite, outcome: &RunOutcome) -> bool {
    let RunOutcome::Failed {
        site: Some(location),
    } = outcome
    else {
        return false;
    };
    suite
        .stub_files
        .iter()
        .any(|stub| panic_path_matches_stub(&suite.code, stub, location))
}

/// Matches a rustc panic location (`<path>:<line>:<col>`) emitted from a standalone crate, a
/// repo-root workspace, or a nested Cargo workspace against a repo-relative stub file path.
fn panic_path_matches_stub(crate_dir: &RepoDir, stub: &RepoPath, location: &str) -> bool {
    let Some(file) = location.rsplitn(3, ':').nth(2) else {
        return false;
    };
    if file.is_empty() {
        return false;
    }
    let stub_str = stub.as_str();
    if file == stub_str {
        return true;
    }
    let Some(prefix) = stub_str
        .strip_suffix(file)
        .and_then(|p| p.strip_suffix('/'))
    else {
        return false;
    };
    let crate_str = crate_dir.path_text();
    if crate_str.is_empty() {
        return prefix.is_empty();
    }
    prefix == crate_str
        || crate_str
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub(super) fn suites_of<'t>(task: &'t TaskOver<'_, Shape>) -> impl Iterator<Item = &'t CrateSuite> {
    let units = task.facts().units;
    task.shape()
        .crates
        .iter()
        .filter(move |suite| units.contains(&suite.unit))
}

fn guarding_suites(shape: &Shape) -> impl Iterator<Item = &CrateSuite> {
    shape
        .crates
        .iter()
        .filter(|s| !s.guarding.is_empty() && !s.cold_start)
}

pub(super) fn crate_scope(krate: &std::path::Path) -> Scope {
    Scope {
        kind: TestKind::Crate,
        items: vec![ItemPath {
            krate: krate.to_path_buf(),
            path: String::new(),
        }],
    }
}

pub(super) fn crate_slug(dir: &RepoDir) -> String {
    let text = dir.path_text();
    if text.is_empty() {
        return "_".to_owned();
    }
    text.chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => c,
            '/' => '+',
            _ => '-',
        })
        .collect()
}

pub(super) fn crate_folder(verify: &RepoDir, code: &RepoDir) -> RepoDir {
    verify
        .below(&working("accepted"))
        .below(&working(&crate_slug(code)))
}

pub(super) fn working(name: &str) -> RepoDir {
    RepoDir::named(name).unwrap_or(fair_base::fixed!(RepoDir, "accepted"))
}

fn unit_of(slug: &str) -> UnitKey {
    format!("accepted:{slug}")
        .parse::<UnitKey>()
        .unwrap_or(fair_base::fixed!(UnitKey, "accepted"))
}

pub(super) fn read_plan(
    files: &dyn Files,
    folder: &RepoDir,
) -> Result<Option<TestPlan>, LayerError> {
    let path = folder.join(&PLAN_FILE);
    files
        .read_as::<TestPlan>(&path)?
        .present()
        .map_err(|fault| LayerError::malformed(path, fault))
}

pub(super) fn read_placed(
    files: &dyn Files,
    folder: &RepoDir,
) -> Result<PlacedSnapshots, LayerError> {
    let path = folder.join(&PLACED_FILE);
    Ok(files
        .read_as::<PlacedSnapshots>(&path)?
        .present()
        .map_err(|fault| LayerError::malformed(path, fault))?
        .unwrap_or_default())
}

fn read_review(files: &dyn Files, folder: &RepoDir) -> Result<SuiteReview, LayerError> {
    let path = folder.join(&REVIEW_FILE);
    Ok(files
        .read_as::<SuiteReview>(&path)?
        .present()
        .map_err(|fault| LayerError::malformed(path, fault))?
        .unwrap_or_default())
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
    let mut out = BTreeMap::new();
    let mut missing = Vec::new();
    let mut used_names: BTreeMap<RepoPath, BTreeSet<String>> = BTreeMap::new();
    for intent in &plan.intents {
        let Placement::Inline(item) = &intent.placement else {
            continue;
        };
        let Some(source) = fair_accept::item_file(over.reading(), item)? else {
            missing.push((intent.id.clone(), item.clone()));
            continue;
        };
        let Some(place) = InPackage::within(dir, &source) else {
            missing.push((intent.id.clone(), item.clone()));
            continue;
        };
        let Some(listing) = place.child_file(dir, ACCEPTED_MODULE) else {
            missing.push((intent.id.clone(), item.clone()));
            continue;
        };
        let Some(listing_place) = InPackage::within(dir, &listing) else {
            missing.push((intent.id.clone(), item.clone()));
            continue;
        };
        let base_ident = intent_module_ident(&intent.id);
        let taken = used_names.entry(listing.clone()).or_default();
        let mut ident = base_ident.clone();
        let mut suffix = 2usize;
        while !taken.insert(ident.clone()) {
            ident = format!("{base_ident}_{suffix}");
            suffix += 1;
        }
        let Some(file) = listing_place.child_file(dir, &ident) else {
            missing.push((intent.id.clone(), item.clone()));
            continue;
        };
        let parent_mod = place.rust_module().to_string();
        let module = if parent_mod.is_empty() {
            format!("{ACCEPTED_MODULE}::{ident}")
        } else {
            format!("{parent_mod}::{ACCEPTED_MODULE}::{ident}")
        };
        out.insert(
            intent.id.clone(),
            Inline {
                source,
                listing,
                file,
                module,
            },
        );
    }
    Ok(PlannedInlines {
        resolved: out,
        missing,
    })
}

/// Returns `(cold_start, stub_files)`: `cold_start` is true when `<dir>/src/` has zero production
/// `.rs` files yet; `stub_files` holds every production `.rs` file carrying `// fair-skeleton-stub`.
fn crate_stub_state(
    over: &Over<'_>,
    dir: &RepoDir,
) -> Result<(bool, BTreeSet<RepoPath>), LayerError> {
    let reading = over.reading();
    let mut prod_count = 0usize;
    let mut stubs = BTreeSet::new();
    for path in over.files().paths(&dir.below(&SOURCE))? {
        if path.extension() != Some("rs") || fair_rust_tests::accepted_file(dir, &path) {
            continue;
        }
        prod_count += 1;
        if reading
            .read(&path)?
            .is_some_and(fair_code::ReadFile::is_skeleton_stub)
        {
            stubs.insert(path);
        }
    }
    Ok((prod_count == 0, stubs))
}

pub(super) fn krate_text_of(dir: &RepoDir) -> &str {
    let text = dir.path_text();
    if text.is_empty() { "." } else { text }
}

pub(super) fn krate_path_of(dir: &RepoDir) -> PathBuf {
    PathBuf::from(krate_text_of(dir))
}

fn collect_crate_names(dir: &RepoDir, pkg_name: &str, lib_word: &str) -> Vec<String> {
    let mut names = BTreeSet::new();
    for raw in [pkg_name, lib_word] {
        if !raw.is_empty() && raw != "." {
            names.insert(raw.to_owned());
            names.insert(raw.replace('-', "_"));
        }
    }
    if let Some(folder) = dir.path_text().rsplit('/').next()
        && !folder.is_empty()
        && folder != "."
    {
        names.insert(folder.to_owned());
        names.insert(folder.replace('-', "_"));
    }
    names.into_iter().collect()
}

pub(super) fn intent_module_ident(id: &str) -> String {
    let mut ident: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    while ident.contains("__") {
        ident = ident.replace("__", "_");
    }
    let trimmed = ident.trim_matches('_').to_owned();
    if trimmed.is_empty()
        || trimmed.starts_with(|c: char| c.is_ascii_digit())
        || is_rust_keyword(&trimmed)
    {
        format!("i_{trimmed}")
    } else {
        trimmed
    }
}

fn is_rust_keyword(word: &str) -> bool {
    matches!(
        word,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    )
}

/// Discovers existing `#[test]` items across `<code >/tests/` and `<code >/src/` using `fair-code`,
/// skipping host-managed `accepted_tests` inline files and disambiguating `src/main.rs` submodules
/// in dual lib+bin crates.
pub(super) fn discover_existing_tests(
    over: &Over<'_>,
    dir: &RepoDir,
) -> Result<Vec<TestId>, LayerError> {
    let krate = krate_path_of(dir);
    let lib_root = fair_base::fixed!(RepoPath, "src/lib.rs");
    let main_root = fair_base::fixed!(RepoPath, "src/main.rs");
    let has_lib = over.files().is_file(&dir.join(&lib_root))?;
    let has_main = over.files().is_file(&dir.join(&main_root))?;
    let pkg_name = crate_pkg_name(over.files(), dir)?;
    let mut found = BTreeSet::new();
    for path in over.files().paths(dir)? {
        if path.extension() != Some("rs") || fair_rust_tests::accepted_file(dir, &path) {
            continue;
        }
        let Some(within) = dir.holds(&path) else {
            continue;
        };
        let rel = within.as_str();
        if rel.starts_with("tests/compile_fail/") {
            continue;
        }
        let Some(read) = over.reading().read(&path)? else {
            continue;
        };
        let Some(items) = read.items() else {
            continue;
        };
        let test_syms: Vec<String> = items
            .every()
            .filter(|item| item.kind() == ItemKind::TEST)
            .filter_map(|item| Some(item.symbol()?.to_string()))
            .collect();
        if test_syms.is_empty() {
            continue;
        }
        if let Some(rest) = rel.strip_prefix("tests/") {
            let Some((target, prefix)) = integration_target_and_prefix(over.files(), dir, rest)?
            else {
                continue;
            };
            for sym in test_syms {
                let name = join_mod_prefix(&prefix, &sym);
                found.insert(TestId {
                    krate: krate.clone(),
                    target: target.clone(),
                    name,
                });
            }
        } else if rel.starts_with("src/") {
            let Some((default_target, prefix)) =
                src_target_and_prefix(dir, &path, has_lib, &pkg_name)
            else {
                continue;
            };
            let dual_submod =
                has_lib && has_main && default_target == TestTarget::Lib && rel != "src/lib.rs";
            for sym in test_syms {
                let name = join_mod_prefix(&prefix, &sym);
                let target = if dual_submod
                    && over
                        .reading()
                        .item_at_root(dir, &lib_root, &name)?
                        .is_none()
                    && over
                        .reading()
                        .item_at_root(dir, &main_root, &name)?
                        .is_some()
                {
                    TestTarget::Bin(pkg_name.clone())
                } else {
                    default_target.clone()
                };
                found.insert(TestId {
                    krate: krate.clone(),
                    target,
                    name,
                });
            }
        }
    }
    Ok(found.into_iter().collect())
}

fn join_mod_prefix(prefix: &str, sym: &str) -> String {
    if prefix.is_empty() {
        sym.to_owned()
    } else {
        format!("{prefix}::{sym}")
    }
}

fn integration_target_and_prefix(
    files: &dyn Files,
    dir: &RepoDir,
    under_tests: &str,
) -> Result<Option<(TestTarget, String)>, LayerError> {
    if let Some(stem) = under_tests.strip_suffix(".rs")
        && !stem.contains('/')
    {
        return Ok(Some((TestTarget::Test(stem.to_owned()), String::new())));
    }
    let Some((top, tail)) = under_tests.split_once('/') else {
        return Ok(None);
    };
    let main_rel = format!("tests/{top}/main.rs");
    let Ok(main_path) = main_rel.parse::<RepoPath>() else {
        return Ok(None);
    };
    if !files.is_file(&dir.join(&main_path))? {
        return Ok(None);
    }
    if tail == "main.rs" {
        return Ok(Some((TestTarget::Test(top.to_owned()), String::new())));
    }
    let sub = tail
        .strip_suffix("/mod.rs")
        .or_else(|| tail.strip_suffix(".rs"))
        .unwrap_or("")
        .replace('/', "::");
    Ok(Some((TestTarget::Test(top.to_owned()), sub)))
}

fn src_target_and_prefix(
    dir: &RepoDir,
    path: &RepoPath,
    has_lib: bool,
    pkg_name: &str,
) -> Option<(TestTarget, String)> {
    let within = dir.holds(path)?;
    let rel = within.as_str();
    if let Some(rest) = rel.strip_prefix("src/bin/") {
        if let Some(stem) = rest.strip_suffix(".rs")
            && !stem.contains('/')
        {
            return Some((TestTarget::Bin(stem.to_owned()), String::new()));
        }
        let (bin_name, tail) = rest.split_once('/')?;
        let prefix = if tail == "main.rs" {
            String::new()
        } else {
            tail.strip_suffix("/mod.rs")
                .or_else(|| tail.strip_suffix(".rs"))
                .unwrap_or("")
                .replace('/', "::")
        };
        return Some((TestTarget::Bin(bin_name.to_owned()), prefix));
    }
    let place = InPackage::within(dir, path)?;
    if !place.is_rust_source() {
        return None;
    }
    let target = if rel == "src/main.rs" || !has_lib {
        TestTarget::Bin(pkg_name.to_owned())
    } else {
        TestTarget::Lib
    };
    Some((target, place.rust_module().to_string()))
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
    let mut buf = String::new();
    let _ = writeln!(buf, "rev={}\tbudget={}", plan.revision, plan.budget);
    for intent in &plan.intents {
        let _ = writeln!(
            buf,
            "{}\t{}\t{}",
            intent.id, intent.placement, intent.summary
        );
        for (stmt, fp) in &intent.statements {
            let _ = writeln!(buf, "  stmt:{stmt}={fp}");
        }
        for test in &intent.tests {
            let src = test_source_in_files(reading, files, inlines, test)?.unwrap_or_default();
            let _ = writeln!(
                buf,
                "  test:{}:{}:{}={}",
                test.krate.display(),
                test.target,
                test.name,
                Digest::of(src.as_bytes())
            );
        }
    }
    let targets: BTreeSet<&TestTarget> = (plan.intents.iter())
        .flat_map(|intent| intent.tests.iter().map(|test| &test.target))
        .collect();
    for (path, helpers) in test_helpers(reading, files, (dir, inlines), &targets)? {
        let _ = writeln!(buf, "helpers:{path}={}", Digest::of(helpers.as_bytes()));
    }
    Ok(Digest::of(buf.as_bytes()).to_string())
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
    let unit = (targets.iter()).any(|at| matches!(at, TestTarget::Lib | TestTarget::Bin(_)));
    let tests = dir.below(&TESTS);
    let checks = dir.below(&COMPILE_FAIL);
    let mut held = Vec::new();
    let mut paths = files.paths(&tests)?;
    if unit {
        paths.extend(files.paths(&dir.below(&SOURCE))?);
    }
    for path in paths {
        if path.extension() != Some("rs") || checks.holds(&path).is_some() {
            continue;
        }
        if let Some(under) = tests.holds(&path) {
            let own = under.as_str().trim_end_matches(".rs");
            let own = own.strip_suffix("/main").unwrap_or(own);
            let is_target = |at: &&TestTarget| matches!(at, TestTarget::Test(file) if file == own);
            if !own.contains('/') && !targets.iter().any(is_target) {
                continue;
            }
        }
        let Some(read) = reading.read_in(&path, files)? else {
            continue;
        };
        let Some(text) = read.text() else { continue };
        let is_inline = inlines.values().any(|inline| inline.file == path);
        let code = if is_inline || tests.holds(&path).is_some() {
            text.to_owned()
        } else {
            let kept = read.strip_cfg_test().unwrap_or_default();
            let tests: Vec<&str> = (text.lines().zip(kept.lines()))
                .filter(|(line, kept)| line != kept)
                .map(|(line, _)| line)
                .collect();
            tests.join("\n")
        };
        let own: Vec<&str> = (read.items().into_iter())
            .flat_map(CodeItems::every)
            .filter(|item| item.kind() == ItemKind::TEST)
            .map(CodeItem::written)
            .collect();
        let helpers = beside_tests(&code, &own);
        if !helpers.is_empty() {
            held.push((path, helpers));
        }
    }
    Ok(held)
}

/// The definitions `code` holds beside `tests`, a line each: no import, module line, attribute, comment or lone brace.
pub(super) fn beside_tests(code: &str, tests: &[&str]) -> String {
    let mut code = code.to_owned();
    for test in tests {
        code = code.replacen(test, "", 1);
    }
    let mut held = String::new();
    let mut importing = false;
    for line in code.lines().map(str::trim) {
        if importing || line.starts_with("use ") || line.starts_with("pub use ") {
            importing = !line.ends_with(';');
            continue;
        }
        let is_frame = ["//", "#", "mod ", "pub mod "]
            .iter()
            .any(|start| line.starts_with(start));
        if !(line.is_empty() || line == "}" || is_frame) {
            held.push_str(line);
            held.push('\n');
        }
    }
    held
}

/// The `#[test]` functions in `file` as `files` holds it.
pub(super) fn tests_in(
    reading: &CodeFiles,
    files: &dyn Files,
    file: &RepoPath,
) -> Result<Vec<String>, LayerError> {
    let read = reading.read_in(file, files)?;
    let Some(items) = read.as_ref().and_then(fair_code::ReadFile::items) else {
        return Ok(Vec::new());
    };
    Ok(items
        .every()
        .filter(|item| item.kind() == ItemKind::TEST)
        .filter_map(|item| Some(item.symbol()?.to_string()))
        .collect())
}

/// Reads the exact Rust source of `test` from `files` (handling both unwired inline test files
/// and every target/submodule layout in `files`, without falling back to pre-task files).
pub(super) fn test_source_in_files(
    reading: &CodeFiles,
    files: &dyn Files,
    inlines: &BTreeMap<String, Inline>,
    test: &TestId,
) -> Result<Option<String>, LayerError> {
    if matches!(test.target, TestTarget::Lib | TestTarget::Bin(_)) {
        for inline in inlines.values() {
            let prefix = format!("{}::", inline.module);
            if let Some(local) = test.name.strip_prefix(&prefix)
                && let Ok(sym) = local.parse::<Symbol>()
                && let Some(read) = reading.read_in(&inline.file, files)?
                && let Some(item) = read.item(&ItemName::from(sym))
                && let Some(code) = item.code()
            {
                return Ok(Some(code.written().to_owned()));
            }
        }
    }
    Ok(fair_accept::test_source_in(reading, files, test)?)
}

fn crate_pkg_name(files: &dyn Files, dir: &RepoDir) -> Result<String, LayerError> {
    let manifest_path = dir.join(&MANIFEST);
    let manifest = files
        .read_as::<Manifest>(&manifest_path)?
        .present()
        .ok()
        .flatten();
    if let Some(name) = manifest.and_then(|m| m.package_name()) {
        return Ok(name.written().to_owned());
    }
    Ok(fair_rust_tests::slug_of_dir(dir))
}

fn crate_word(files: &dyn Files, dir: &RepoDir) -> Result<String, LayerError> {
    let manifest_path = dir.join(&MANIFEST);
    let manifest = files
        .read_as::<Manifest>(&manifest_path)?
        .present()
        .ok()
        .flatten();
    if let Some(name) = manifest.and_then(|m| m.crate_name()) {
        return Ok(name.as_str().to_owned());
    }
    Ok(fair_rust_tests::slug_of_dir(dir))
}

#[cfg(test)]
mod tests;
