//! Stories for automatic post-`bodies` adversarial critic and finding-scoped cross-tile
//! consolidator passes on `adopted = true` deliverables.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex};

use fair_base::{
    Codes, FilesAs as _, InDeliverable, Name, PartKey, RepoDir, RepoEntry, RepoPath, Tier,
};
use fair_form::{Format as _, Whole};
use fair_lang::{
    CodeFolder, Covering, DeliverableOf, FieldType, KindDecl, KindField, KindName, LayerName,
};
use fair_layer::{
    Accepting, AnyKind, Audits, BriefText, ChangedFiles, CriticFinding, Direction, Findings,
    HandEdit, Index, Layer, LayerError, LayerFacts, Offered, OrderFacts, Over, PartRead, Reads,
    ReadsEdits, Referrers, ResultWakes, RunsPrograms, RunsTasks, ShapeMoved, StageProgram, Steps,
    Target, TargetKind, TaskOver, Token, UnitKey, Units, Unrealized, Writing,
};
use fair_project::{Diff, StatedTies};

use super::{Host, Story, ended, refusals, seam_report};
use crate::{Said, SeatId, TaskId, TaskStart, TaskWhy, Verdict};

static ADOPTED: KindField = KindField {
    name: fair_base::fixed!(Name, "adopted"),
    ty: FieldType::bool(false),
    about: "whether the deliverable runs automatic post-bodies adversarial auditing",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "pkg")]
enum PkgFinding {
    /// Consolidated source file triggered a design check failure.
    #[codes(code = "broken_design", severity = Error)]
    BrokenDesign,
}

static PKG_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "pkg"),
    about: "a multi-module crate deliverable for critic and consolidator stories",
    fields: &[&ADOPTED],
    scope: Covering,
    form: CodeFolder,
    codes: PkgFinding::DECLARED,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "tests")]
enum TestsFinding {
    /// Full verification observed a test/body version mismatch.
    #[codes(code = "mismatch", severity = Error)]
    Mismatch,
    /// Full verification found what it does not check.
    #[codes(code = "unchecked", severity = Gap)]
    Unchecked,
}

static TESTS_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "tests"),
    about: "a covering verification suite owning crate tests/ for cross-stage gate stories",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: TestsFinding::DECLARED,
};

struct PkgShape {
    folder: RepoDir,
    adopted: bool,
    nodes: Vec<(fair_base::NodeKey, String)>,
}

fn pkg_shape(over: &Over<'_>, own: DeliverableOf<'_, CodeFolder, Covering>) -> PkgShape {
    todo!()
}

struct PkgBodiesLayer {
    facts: LayerFacts,
    wait_for_tests: bool,
}

impl Layer for PkgBodiesLayer {
    type Shape = PkgShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<PkgShape, LayerError> {
        todo!()
    }

    fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        _task: &TaskOver<'_, PkgShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
        todo!()
    }

    fn audits(&self) -> Option<&dyn Audits<PkgShape>> {
        todo!()
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<PkgShape>> {
        todo!()
    }

    fn check(
        &self,
        over: &Over<'_>,
        shape: &PkgShape,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn unrealized(
        &self,
        over: &Over<'_>,
        shape: &PkgShape,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        todo!()
    }
}

impl RunsTasks<PkgShape> for PkgBodiesLayer {
    fn order(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

struct PkgCommentsLayer(LayerFacts);

impl Layer for PkgCommentsLayer {
    type Shape = PkgShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<PkgShape, LayerError> {
        todo!()
    }

    fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
        todo!()
    }
}

impl RunsTasks<PkgShape> for PkgCommentsLayer {}

impl ReadsEdits<PkgShape> for PkgBodiesLayer {
    fn units_of_edit(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        todo!()
    }

    fn shapes(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        changed: ChangedFiles<'_>,
    ) -> Result<Vec<ShapeMoved>, LayerError> {
        todo!()
    }

    fn tracks_referrers(&self) -> bool {
        todo!()
    }

    fn referrers(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        shapes: &[ShapeMoved],
        _index: Option<&Index>,
    ) -> Result<Referrers, LayerError> {
        todo!()
    }
}

impl Audits<PkgShape> for PkgBodiesLayer {
    fn audits(&self, _over: &Over<'_>, shape: &PkgShape) -> bool {
        todo!()
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &PkgShape, path: &RepoPath) -> bool {
        todo!()
    }

    fn critic_brief(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn consolidator_brief(
        &self,
        _over: &Over<'_>,
        shape: &PkgShape,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

struct TestsShape {
    target_tests_dir: RepoDir,
    target_src_dir: RepoDir,
    pkg_src_files: Vec<RepoPath>,
    nodes: Vec<fair_base::NodeKey>,
}

#[derive(Clone)]
struct ProgramVerify {
    runs: Arc<Mutex<Vec<bool>>>,
    finds: Finds,
}

/// What full verification finds besides its run.
#[derive(Clone, Copy)]
enum Finds {
    /// Nothing.
    Nothing,
    /// A mismatch of the test's version with the body's.
    VersionMismatch,
    /// This gap, which only its judgement knows.
    Gap(&'static str),
}

struct TestsAdaptersLayer {
    facts: LayerFacts,
    writes_src: bool,
    after_bodies: bool,
    verify: Option<ProgramVerify>,
}

impl Layer for TestsAdaptersLayer {
    type Shape = TestsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        _own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<TestsShape, LayerError> {
        todo!()
    }

    fn units(&self, _over: &Over<'_>, shape: &TestsShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, TestsShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, TestsShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        _task: &TaskOver<'_, TestsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<TestsShape>> {
        todo!()
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<TestsShape>> {
        todo!()
    }
}

impl RunsPrograms<TestsShape> for TestsAdaptersLayer {
    fn programs(&self, _shape: &TestsShape) -> Vec<StageProgram> {
        todo!()
    }

    fn reached(&self, shape: &TestsShape, nodes: &BTreeSet<fair_base::NodeKey>) -> bool {
        todo!()
    }

    fn judge(
        &self,
        over: &Over<'_>,
        _shape: &TestsShape,
        outputs: &[(RepoPath, &Path)],
        _: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

impl RunsTasks<TestsShape> for TestsAdaptersLayer {
    fn order(
        &self,
        over: &Over<'_>,
        shape: &TestsShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TestsKind {
    #[default]
    None,
    TestsOnly,
    TestsAndSrc,
    AfterBodies,
}

struct PkgSkeletonLayer(LayerFacts);

impl Layer for PkgSkeletonLayer {
    type Shape = PkgShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<PkgShape, LayerError> {
        todo!()
    }

    fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
        todo!()
    }
}

impl RunsTasks<PkgShape> for PkgSkeletonLayer {}

#[derive(Clone, Copy, Default)]
enum PkgLayers {
    #[default]
    BodiesOnly,
    WithComments,
    SkeletonAndComments,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TargetChecks {
    #[default]
    None,
    Declared,
    DeclaredAndBodiesCompile,
    DeclaredWritten,
}

impl TargetChecks {
    fn runs_checks(self) -> bool {
        todo!()
    }

    fn bodies_runs_compile(self) -> bool {
        todo!()
    }
}

#[derive(Default)]
struct CriticTarget {
    tests: TestsKind,
    checks: TargetChecks,
    pkg_layers: PkgLayers,
    defers_doc_lints: bool,
    comments_runs_docs: bool,
    verify: Option<ProgramVerify>,
}

impl Target for CriticTarget {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

fn critic_story(design: &str, with_tests_kind: bool) -> Story {
    todo!()
}

fn critic_story_with_checks(
    design: &str,
    with_tests_kind: bool,
    with_checks: bool,
    runs: Vec<fair_os::End>,
) -> Story {
    todo!()
}

fn task_whys(host: &Host<'_>, task: TaskId) -> Vec<TaskWhy> {
    todo!()
}

fn working_with_why(host: &Host<'_>, why: TaskWhy) -> Option<TaskStart> {
    todo!()
}

fn grant_paths(host: &Host<'_>, task: TaskId) -> Vec<String> {
    todo!()
}

fn finish_initial_bodies(host: &mut Host<'_>) -> (BTreeSet<SeatId>, BTreeSet<String>) {
    todo!()
}

#[test]
fn critic_clean_verdict_settles_adopted_crate_in_zero_consolidator_passes() {
    todo!()
}

#[test]
fn critic_cross_tile_finding_spawns_scoped_consolidator_and_settles_on_pass_1() {
    todo!()
}

#[test]
fn critic_persistent_findings_stop_cleanly_at_two_pass_cap() {
    todo!()
}

#[test]
fn critic_skips_non_adopted_crates_cleanly() {
    todo!()
}

#[test]
fn critic_runs_in_fresh_session_isolated_from_bodies() {
    todo!()
}

#[test]
fn critic_consolidator_failing_design_check_is_refused_and_ignores_nonexistent_paths() {
    todo!()
}

#[test]
fn critic_consolidator_ignores_unrelated_and_preexisting_design_findings() {
    todo!()
}

#[test]
fn critic_parallel_consolidators_do_not_defer_checks() {
    todo!()
}

fn find_working_by_grant(host: &Host<'_>, predicate: impl Fn(&[String]) -> bool) -> TaskStart {
    todo!()
}

fn report_seam_and_hand(
    host: &mut Host<'_>,
    task: &TaskStart,
    target_path: &str,
    msg: &str,
    suggested: &str,
    diff: Diff,
) -> Verdict {
    todo!()
}

#[test]
fn track_c_a4_bodies_disagreement_wakes_adapters_and_sibling_src_seam_does_not() {
    todo!()
}

fn working_in_layer(host: &Host<'_>, layer_name: &str) -> Vec<TaskStart> {
    todo!()
}

fn accept_write(host: &mut Host<'_>, task: &TaskStart, path: &str, body: &str) {
    todo!()
}

fn accept_critic_finding(
    host: &mut Host<'_>,
    critic: &TaskStart,
    path: &str,
    msg: &str,
    fix: &str,
) {
    todo!()
}

#[test]
fn stage_scoped_critic_fires_while_independent_stage_remains_open() {
    todo!()
}

#[test]
fn downstream_stage_waits_through_upstream_critic_and_consolidator_rounds() {
    todo!()
}

#[test]
fn non_adopted_stage_does_not_block_downstream_tasks() {
    todo!()
}

#[test]
fn change_does_not_declare_done_while_audit_candidate_incomplete() {
    todo!()
}

fn tile_key_of(host: &Host<'_>, task: TaskId) -> fair_schedule::TileKey {
    todo!()
}

fn wake_via_finding(host: &mut Host<'_>, reporter: &TaskStart, target_path: &str) {
    todo!()
}

#[test]
fn open_earlier_rank_stage_delays_bodies_critic_until_closed() {
    todo!()
}

fn two_pkg_story(alpha_body: &str, beta_body: &str, pkg_layers: PkgLayers) -> Story {
    todo!()
}

#[test]
fn done_stage_reopens_and_reaudits_with_distinct_tile_key_after_wake() {
    todo!()
}

/// The first carry writes the adopted package's code fresh, and its accepted result opens the audit. A design edit after it lands carries that code again, and its accepted result opens none, so the change lands with no critic.
#[test]
fn a_carry_over_code_a_carry_wrote_before_opens_no_audit() {
    todo!()
}

#[test]
fn audit_cycle_cap_bounds_repeated_reaudits_and_restores_legacy_accepts() {
    todo!()
}

#[test]
fn same_stage_wake_during_critic_and_consolidator_serializes_and_reaudits() {
    todo!()
}

fn run_doc_deferral_story(defers_doc_lints: bool) -> (bool, Vec<Vec<std::ffi::OsString>>) {
    todo!()
}

#[test]
fn defers_doc_lints_sets_worker_context_and_relaxes_submit_checks_only() {
    todo!()
}

#[test]
fn comment_only_hand_edit_wakes_zero_carry_back_tasks_even_with_sibling_writer() {
    todo!()
}

#[test]
fn woken_adapters_defers_doc_lints_after_bodies_closes_while_settle_stays_strict() {
    todo!()
}

fn run_checks_written_doc_story(
    pkg_layers: PkgLayers,
    defers_doc_lints: bool,
) -> Vec<std::ffi::OsString> {
    todo!()
}

#[test]
fn checks_written_defers_doc_lints_only_while_deliverable_defers_docs() {
    todo!()
}

fn worker_plan(host: &Host<'_>, story: &Story, start: &TaskStart) -> crate::WorkerCheckPlan {
    todo!()
}

fn run_worker_verify(
    host: &Host<'_>,
    story: &Story,
    start: &TaskStart,
) -> (crate::WorkerCheckPlan, fair_run::CheckResult) {
    todo!()
}

fn runner_args(story: &Story) -> Vec<Vec<std::ffi::OsString>> {
    todo!()
}

fn spawn_consolidator_for_a(host: &mut Host<'_>, a_body: &str) -> TaskStart {
    todo!()
}

#[test]
fn post_bodies_adapters_runs_full_verification_while_comments_are_open() {
    todo!()
}

#[test]
fn a_gap_only_the_verification_runs_judgement_states_is_said_at_the_settle() {
    todo!()
}

#[test]
fn consolidator_seam_finding_parks_behind_compile_only_adapters_and_verifies_together() {
    todo!()
}

#[test]
fn consolidator_passing_on_cyclic_same_stage_seam_wakes_sibling_after_accept() {
    todo!()
}

#[test]
fn a_relaunched_consolidator_starts_from_its_kept_edits() {
    todo!()
}

#[test]
fn consolidator_empty_on_cyclic_same_stage_seam_accepts_and_wakes_sibling() {
    todo!()
}

#[test]
fn consolidator_disagreement_on_unrealized_node_in_own_grant_is_refused_as_placed() {
    todo!()
}

#[test]
fn consolidator_ignores_preexisting_ties_line_shifts_but_catches_new_regressions() {
    todo!()
}

fn deferred_consolidator_story(
    extra_alpha_items: &str,
    covers: &str,
    check_results: Vec<fair_os::End>,
    program_runs: Arc<Mutex<Vec<bool>>>,
) -> Story {
    todo!()
}

fn setup_deferred_consolidator(
    host: &mut Host<'_>,
    extra_tile: Option<(&str, &str)>,
) -> (TaskStart, TaskStart) {
    todo!()
}

#[test]
fn consolidator_defers_verify_while_waiting_non_audit_same_stage_carry_task_remains_open() {
    todo!()
}

#[test]
fn deferred_consolidator_wakes_closed_sibling_on_moved_shape_compile_error() {
    todo!()
}

/// A carry a finding wakes beside an open `Direction::Back` task of its own stage runs its checks rather than deferring them, so its failing check sends it back; it carries code a carry wrote before, so it opens no audit.
#[test]
fn a_carry_beside_an_open_back_task_does_not_defer_its_checks() {
    todo!()
}
