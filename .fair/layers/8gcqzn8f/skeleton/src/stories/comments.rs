//! End-to-end carry story for the post-`bodies` `comments` layer:
//! `bodies` (with deferred doc lints) -> `bodies` adversarial audit (`critic` -> `consolidate`
//! -> pass 2 `critic`) -> overlapping `deliver.page::document` (with `after_land` `outline.md`)
//! -> `comments` (`Transform` + `Judgement`, receiving `base_files` and `upstream_hints`)
//! -> strict `code_lint` + `doc` + `doctest` -> `land` -> `settle` -> incremental fixed point
//! -> single-module `Production` AST re-wake -> silent comment-only hand edit.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    Digest, FilesAs as _, InDeliverable, Name, PartKey, RepoDir, RepoEntry, RepoPath, Tier,
};
use fair_form::Whole;
use fair_lang::{
    CodeFolder, Covering, DeliverableOf, Extension, FieldType, HeadedFile, KindDecl, KindField,
    KindName, LayerName,
};
use fair_layer::{
    Accepting, AfterLanding, AnyKind, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding,
    Direction, HandEdit, LandOver, Layer, LayerError, LayerFacts, Offered, OrderFacts, Over,
    PartRead, Reads, ReadsEdits, ResultWakes, RunsTasks, StepName, Steps, Target, TargetKind,
    TaskOver, Token, Transform, Transforming, UnitKey, Units, Writing, Written,
};
use fair_project::{Diff, StatedTies};

use super::{Host, Story, ended, refusals, seam_report};
use crate::{Decided, Model, Rerun, SessionEnd, TaskHolder, TaskId, TaskStart, TaskWhy, Verdict};

static ADOPTED: KindField = KindField {
    name: fair_base::fixed!(Name, "adopted"),
    ty: FieldType::bool(false),
    about: "whether the deliverable runs post-bodies adversarial auditing",
};

static PKG_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "pkg"),
    about: "a multi-module Rust crate deliverable for comments pipeline stories",
    fields: &[&ADOPTED],
    scope: Covering,
    form: CodeFolder,
    codes: &[],
};

static PAGE_KIND: KindDecl<HeadedFile, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "page"),
    about: "an overlapping documentation page deliverable for comments ordering stories",
    fields: &[],
    scope: Covering,
    form: HeadedFile {
        extensions: &[fair_base::fixed!(Extension, "md")],
    },
    codes: &[],
};

/// Strips `//` comment lines and blank lines to isolate production tokens for the synthetic story.
fn prod_only(text: &str) -> String {
    todo!()
}

/// Deterministic production digest of a Rust file (ignoring `//` comments and blank lines).
fn prod_digest(text: &str) -> Digest {
    todo!()
}

struct PkgShape {
    folder: RepoDir,
    adopted: bool,
    modules: Vec<(fair_base::NodeKey, String)>,
}

fn pkg_shape(over: &Over<'_>, own: DeliverableOf<'_, CodeFolder, Covering>) -> PkgShape {
    todo!()
}

struct BodiesLayer {
    facts: LayerFacts,
}

impl Layer for BodiesLayer {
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

    fn audits(&self) -> Option<&dyn Audits<PkgShape>> {
        todo!()
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<PkgShape>> {
        todo!()
    }
}

impl RunsTasks<PkgShape> for BodiesLayer {
    fn order(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

impl ReadsEdits<PkgShape> for BodiesLayer {
    fn units_of_edit(
        &self,
        over: &Over<'_>,
        _shape: &PkgShape,
        edit: &HandEdit<'_>,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        todo!()
    }
}

impl Audits<PkgShape> for BodiesLayer {
    fn audits(&self, _over: &Over<'_>, shape: &PkgShape) -> bool {
        todo!()
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &PkgShape, path: &RepoPath) -> bool {
        todo!()
    }

    fn critic_brief(
        &self,
        _over: &Over<'_>,
        _shape: &PkgShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn consolidator_brief(
        &self,
        _over: &Over<'_>,
        _shape: &PkgShape,
        pass: u32,
        _files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

struct PageShape {
    page_path: RepoPath,
    covered_pkg: Option<fair_base::NodeKey>,
}

struct DocumentLayer {
    facts: LayerFacts,
}

impl Layer for DocumentLayer {
    type Shape = PageShape;
    type Form = HeadedFile;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedFile, Covering>,
    ) -> Result<PageShape, LayerError> {
        todo!()
    }

    fn units(&self, over: &Over<'_>, shape: &PageShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, PageShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, PageShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn after_land(
        &self,
        land: &LandOver<'_, PageShape>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<PageShape>> {
        todo!()
    }
}

impl RunsTasks<PageShape> for DocumentLayer {
    fn order(
        &self,
        _over: &Over<'_>,
        shape: &PageShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

struct CommentsShape {
    folder: RepoDir,
    files: Vec<InDeliverable>,
    prod_digests: BTreeMap<InDeliverable, Digest>,
    crate_prod_digest: Digest,
    page_vocab_digest: Digest,
    page_vocab_text: String,
    page_paths: Vec<RepoPath>,
    room: usize,
}

fn stamp_path(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    todo!()
}

fn dossier_path(over: &Over<'_>) -> RepoPath {
    todo!()
}

fn module_dossier_path(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    todo!()
}

fn dossier_path_for_task(
    over: &Over<'_>,
    shape: &CommentsShape,
    target_keys: &[UnitKey],
) -> RepoPath {
    todo!()
}

struct StoryDossierTransform {
    runs: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Transform<CommentsShape> for StoryDossierTransform {
    fn name(&self) -> StepName {
        todo!()
    }

    fn run(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

fn strip_story_file(
    repo_path: &RepoPath,
    body: &str,
    incremental: bool,
    base_files: Option<&dyn fair_base::Files>,
    stripped_hints: &mut Vec<String>,
) -> Result<String, LayerError> {
    todo!()
}

struct CommentsLayer {
    facts: LayerFacts,
    audited: bool,
    dossier_transform: StoryDossierTransform,
}

impl Layer for CommentsLayer {
    type Shape = CommentsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<CommentsShape, LayerError> {
        todo!()
    }

    fn units(&self, over: &Over<'_>, shape: &CommentsShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, CommentsShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, CommentsShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn at_land(
        &self,
        land: &LandOver<'_, CommentsShape>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<CommentsShape>> {
        todo!()
    }

    fn audits(&self) -> Option<&dyn Audits<CommentsShape>> {
        todo!()
    }
}

impl Audits<CommentsShape> for CommentsLayer {
    fn audits(&self, _over: &Over<'_>, _shape: &CommentsShape) -> bool {
        todo!()
    }

    fn policy(&self) -> AuditPolicy {
        todo!()
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &CommentsShape, path: &RepoPath) -> bool {
        todo!()
    }

    fn critic_brief(
        &self,
        _over: &Over<'_>,
        _shape: &CommentsShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn consolidator_brief(
        &self,
        _over: &Over<'_>,
        _shape: &CommentsShape,
        pass: u32,
        _files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

impl RunsTasks<CommentsShape> for CommentsLayer {
    fn order(
        &self,
        over: &Over<'_>,
        shape: &CommentsShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

struct CommentsStoryTarget {
    comments_room: usize,
    with_cross_mutator: bool,
    comments_audited: bool,
    dossier_runs: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Default for CommentsStoryTarget {
    fn default() -> CommentsStoryTarget {
        todo!()
    }
}

impl Target for CommentsStoryTarget {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

static HOOK_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "hook"),
    about: "a cross-deliverable mutator that runs after comments and edits pkg/src/alpha.rs",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: &[],
};

struct HookLayer {
    facts: LayerFacts,
}

impl Layer for HookLayer {
    type Shape = (RepoDir, Option<RepoPath>);
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<(RepoDir, Option<RepoPath>), LayerError> {
        todo!()
    }

    fn units(&self, over: &Over<'_>, (folder, _): &(RepoDir, Option<RepoPath>), units: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, (RepoDir, Option<RepoPath>)> {
        todo!()
    }

    fn brief(
        &self,
        task: &TaskOver<'_, (RepoDir, Option<RepoPath>)>,
    ) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<(RepoDir, Option<RepoPath>)>> {
        todo!()
    }
}

impl RunsTasks<(RepoDir, Option<RepoPath>)> for HookLayer {
    fn order(
        &self,
        _over: &Over<'_>,
        (_, stamp): &(RepoDir, Option<RepoPath>),
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

fn task_whys(host: &Host<'_>, task: TaskId) -> Vec<TaskWhy> {
    todo!()
}

fn working_by_layer(host: &Host<'_>, layer: &str) -> Vec<TaskStart> {
    todo!()
}

fn diff_of(story: &Story, entries: &[(&str, &str)]) -> Diff {
    todo!()
}

fn recorded_check_args(story: &Story) -> Vec<Vec<std::ffi::OsString>> {
    todo!()
}

fn drive_initial_bodies_and_audit(story: &Story, host: &mut Host<'_>) {
    todo!()
}

fn read_whole(story: &Story, commit: &fair_project::ReadCommit, path: &RepoPath) -> String {
    todo!()
}

fn drive_document_and_initial_comments(story: &Story, host: &mut Host<'_>) -> (RepoPath, usize) {
    todo!()
}

fn assert_strict_doc_and_doctest_runs(story: &Story, runs_before_comments: usize) {
    todo!()
}

fn drive_incremental_alpha_edit_and_comment_hand_edit(
    story: &Story,
    host: &mut Host<'_>,
    design: &str,
    dossier_repo: &RepoPath,
) {
    todo!()
}

#[test]
fn full_comments_pipeline_audit_doc_strict_gates_fixed_point_and_incremental_rewake() {
    todo!()
}

const STANDARD_DESIGN: &str = "# fair 1.0\n\
    via deliver.pkg { path = \"../pkg\", adopted = true }\n\
    deliver.page guide { path = \"../docs/guide.md\", covers = { alpha, beta } }\n\
    deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"pkg/Cargo.toml\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n\
    enum alpha = one | two\n\
    enum beta = red | blue\n";
const STANDARD_CARGO: &str = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn clean_comments_diff(story: &Story) -> Diff {
    todo!()
}

fn drive_document_only(story: &Story, host: &mut Host<'_>) {
    todo!()
}

#[test]
fn comments_kept_commit_baseline_prevents_bypass_and_allows_revert() {
    todo!()
}

fn comments_diff_v(story: &Story, tag: &str) -> Diff {
    todo!()
}

fn doc_and_doctest_failure_story() -> (Story, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    todo!()
}

#[test]
fn failing_doc_with_rustdocflags_and_failing_doctest_refuse_submit_and_settle() {
    todo!()
}

fn finish_multi_tile_root_and_check_siblings(
    story: &Story,
    host: &mut Host<'_>,
) -> (TaskStart, TaskStart) {
    todo!()
}

fn resolve_woken_root_and_beta_retry(story: &Story, host: &mut Host<'_>) {
    todo!()
}

#[test]
fn multi_tile_comments_isolates_root_avoids_overlap_and_routes_doc_failure_to_sibling() {
    todo!()
}

fn drive_comments_audit_and_check_consolidator(story: &Story, host: &mut Host<'_>) {
    todo!()
}

#[test]
fn comments_preserves_bodies_owner_supports_layer_scope_audit_consolidators_and_forced_fresh() {
    todo!()
}

fn drive_tie_only_bodies_rewake(host: &mut Host<'_>) {
    todo!()
}

#[test]
fn comments_rewakes_in_change_from_cross_deliverable_mutation_and_tie_only_bodies_update() {
    todo!()
}

#[test]
fn retry_without_kept_reruns_build_dossier_transform() {
    todo!()
}

fn drive_bodies_with_inline_test(story: &Story, host: &mut Host<'_>) {
    todo!()
}

fn assert_consolidator_refuses_code_edits_and_accepts_comment_edit(
    story: &Story,
    host: &mut Host<'_>,
    consol: &TaskStart,
) {
    todo!()
}

fn assert_post_comments_consolidation_fixed_point(story: &Story, host: &mut Host<'_>) {
    todo!()
}

fn assert_task_launch(start: &TaskStart, tier: Tier, omit_project_instructions: bool) {
    todo!()
}

#[test]
fn comments_one_pass_critic_enforces_same_code_fixed_point_and_no_re_strip() {
    todo!()
}

#[test]
fn comments_one_pass_critic_clean_and_unroutable_paths_end_without_consolidators() {
    todo!()
}

fn task_grant_strings(story: &Story, host: &Host<'_>, id: TaskId) -> Vec<String> {
    todo!()
}

fn drive_pkg_to_comments_consolidator_with_parallel_other(
    story: &Story,
    host: &mut Host<'_>,
) -> (fair_layer::engine::StageKey, TaskStart) {
    todo!()
}

#[test]
fn comments_one_pass_consolidator_reopens_audit_when_earlier_stage_wakes_during_consolidation() {
    todo!()
}

fn finish_woken_beta_and_cycle2_comments_critic(
    story: &Story,
    host: &mut Host<'_>,
    comments_stage: &fair_layer::engine::StageKey,
) {
    todo!()
}

#[test]
fn comments_accept_never_clears_bodies_code_finding() {
    todo!()
}

#[test]
fn comments_extra_grant_sibling_accept_does_not_drop_unseen_finding() {
    todo!()
}
