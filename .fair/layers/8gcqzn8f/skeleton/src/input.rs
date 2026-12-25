//! What one task of a change sees, built once for each read of it: its layer over its deliverable at its input, the plan's facts of the task, and what the change gives it.

use std::collections::BTreeSet;

use fair_base::{NodeKey, Rename, RepoEntry, RepoPath};
use fair_layer::engine::{OfUnits, Revision, Stage, StageAt, StatedUnit as _, UnitPaths};
use fair_layer::{
    Found, HandEdit, RowAt, Stands, TaskFacts, Unit, UnitKey, UpstreamFinding, UpstreamHints,
    UpstreamSummary,
};
use fair_project::{Repository, Snapshot};
use fair_propagate::{RoutedRows, Row, RowUse, Rows, Work, Works};
use fair_schedule::{AuditTask, Plan, PlanTasks as _, TaskId};

use crate::change::{Change, InSlot};
use crate::engine::Indexes;
use crate::error::Carried;
use crate::state::{StateFoundKind, StateRead};
use crate::task::Tasks;
use crate::{CarryError, Engine, StateFound};
use fair_ties::{TiesAt, TiesEdit};

/// What a change gives each of its tasks beside its plan, each value read once for the change.
pub(crate) struct Context<'c> {
    change: &'c Change<Plan>,
    edits: Vec<HandEdit<'c>>,
    ties_edited: &'c TiesEdit,
    pub(crate) open: &'c Rows,
    removed: &'c [RepoPath],
    reworks: Vec<RepoPath>,
    stands: Stands,
    carried: Option<&'c BTreeSet<NodeKey>>,
    renamed: &'c [Rename],
    indexes: Indexes<'c>,
    /// The check findings the pages show.
    pub(crate) found: &'c Found,
    /// Read-only files of the change's parent commit for incremental transforms.
    base: Snapshot<'c>,
}

impl<'c> Context<'c> {
    /// What `change` gives its tasks, read through `read` (without touching `Accepts`).
    pub(crate) fn of_change(
        read: &StateRead<'c>,
        repository: &'c Repository,
        change: &'c Change<Plan>,
    ) -> Result<Context<'c>, CarryError> {
        todo!()
    }

    /// What the change in `read`'s slot gives task `task`, including its accepted commit.
    pub(crate) fn of(
        read: &StateRead<'c>,
        repository: &'c Repository,
        task: TaskId,
    ) -> Result<(Context<'c>, InSlot<'c>), CarryError> {
        todo!()
    }
}

/// What the engine's own part of a task's brief and its grant read beside the layer's: the task's work, its units as its layer states them at its input, the code index its result's reach reads, the open rows its units can act on, and the rows the edit under way moved that reach them.
pub(crate) struct TaskSeen<'a> {
    /// The plan's facts of the task.
    pub(crate) facts: TaskFacts<'a>,
    /// The code index of the tip the change began on, when the task's kind has one.
    pub(crate) index: Option<&'a fair_layer::Index>,
    /// The stage's work in the plan.
    pub(crate) work: &'a Work,
    /// The task's units as its layer states them over its input, the read its brief makes, so its
    /// grant holds what its brief names after results the plan did not reread moved them.
    pub(crate) stated: Vec<&'a Unit>,
    /// The open rows the task can act on, each id once.
    pub(crate) rows: Vec<&'a Row>,
    /// The rows the edit under way moved that reach the task's units: by the rows they read for a carry or import, by the rows they judge for a back or finish.
    pub(crate) ties_edited: RoutedRows,
}

impl TaskSeen<'_> {
    /// What the task's units write, as its layer states them at its input.
    pub(crate) fn outputs(&self) -> impl Iterator<Item = &RepoEntry> {
        todo!()
    }
}

/// Runs `then` with task `id`'s layer over its deliverable at `tree`, the project at the task's input with its stages, and what the task sees, the task one of `tasks` of `plan`.
pub(crate) fn with_input<T>(
    engine: &Engine,
    (plan, tasks): (&Plan, &Tasks),
    context: &Context<'_>,
    tree: &Snapshot<'_>,
    id: TaskId,
    then: impl FnOnce(&dyn StageAt, &TaskSeen<'_>, &Revision<'_>) -> Result<T, CarryError>,
) -> Result<T, CarryError> {
    todo!()
}

/// The files the place `at` cites: its path, or the code its node's ties name; none for a place that cites no code.
pub(crate) fn cited_paths<'a>(ties: &'a TiesAt, at: &'a RowAt) -> Vec<&'a RepoPath> {
    todo!()
}

/// Result of finding the deepest deliverable entry containing a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeepestMatch<'a> {
    /// Exact match against a single-file deliverable.
    File,
    /// Deepest enclosing directory shared by one or more directory deliverables.
    Dir(&'a fair_base::RepoDir),
}

/// Deliverable entry metadata precomputed once per `rows_of` or `RowPathResolver` call.
struct DeliverableEntry {
    key: NodeKey,
    entry: fair_base::RepoEntry,
}

impl DeliverableEntry {
    fn from_design(design: &fair_lang::Design) -> Vec<DeliverableEntry> {
        todo!()
    }

    fn dir_of(deliverables: &[DeliverableEntry], key: NodeKey) -> Option<&fair_base::RepoDir> {
        todo!()
    }

    /// Returns the deepest deliverable entry matching `path` (exact file match, else longest
    /// enclosing directory, independent of declaration order among co-located deliverables).
    fn deepest_for_path<'a>(
        deliverables: &'a [DeliverableEntry],
        path: &RepoPath,
    ) -> Option<DeepestMatch<'a>> {
        todo!()
    }
}

/// Precomputed kept-copy mapping for a `states_in_kept = true` stage.
struct KeptMapping {
    folder: fair_base::RepoDir,
    kept_dir: fair_base::RepoDir,
}

impl KeptMapping {
    fn for_stage(deliverables: &[DeliverableEntry], stage: &Stage) -> Option<KeptMapping> {
        todo!()
    }
}

/// Precomputed deliverable and kept-copy metadata reused across multiple `resolve` calls on one
/// stage (such as looping over reported rows in `sibling_seam_block`).
pub(crate) struct RowPathResolver {
    deliverables: Vec<DeliverableEntry>,
    kept: Option<KeptMapping>,
}

impl RowPathResolver {
    /// Precomputes deliverable entries and `states_in_kept` mapping for `target_stage`.
    pub(crate) fn for_stage(
        design: &fair_lang::Design,
        target_stage: Option<&Stage>,
    ) -> RowPathResolver {
        todo!()
    }

    /// Whether `path` satisfies `covered` directly or through this stage's `states_in_kept`
    /// mapping (`folder/rel` -> `kept_dir/rel`).
    pub(crate) fn path_in_set(&self, path: &RepoPath, covered: impl Fn(&RepoPath) -> bool) -> bool {
        todo!()
    }

    /// Whether a `CONCRETE_EDIT_NEEDED` row cites only paths in `handled` (directly or via
    /// `states_in_kept` mapping, covering the reporter's grant and `same_deliverable_sibling_paths`
    /// including cross-kind stages) or unwritten paths within the reporter's own deliverable.
    pub(crate) fn is_pure_sibling_seam(
        &self,
        works: &Works,
        stage: &Stage,
        direct: &[RepoPath],
        cited: &[RepoPath],
        handled: impl Fn(&RepoPath) -> bool,
    ) -> bool {
        todo!()
    }

    /// Resolves repository paths referenced by `row` on behalf of `reporter_stage` (the stage of
    /// the task that reported `row`, or `None` for open rows with no reporter).
    pub(crate) fn resolve(
        &self,
        ties: &TiesAt,
        reporter_stage: Option<&Stage>,
        row: &Row,
        include_related: bool,
    ) -> Vec<RepoPath> {
        todo!()
    }
}

/// Minimal reporter-stage identity needed to resolve bare relative path tokens.
struct ReporterRef {
    deliverable: NodeKey,
    kept_dir: Option<fair_base::RepoDir>,
}

impl ReporterRef {
    fn from_stage(stage: &Stage) -> ReporterRef {
        todo!()
    }
}

/// Chooses the deliverable folder against which bare relative path tokens in `row` may resolve.
/// When `reporter` is present, relative tokens resolve against the reporter's folder unless
/// `row.at()` explicitly targets a different non-root deliverable or another kept folder.
/// Matching compares deepest enclosing directories so co-located deliverables (such as a workspace
/// and code crate sharing one folder) never shadow each other, and a top-level workspace (`TOP`)
/// never swallows a member crate's bare crate-relative path (`src/a.rs`).
/// When `reporter` is `None` (a row from `context.open`), relative tokens resolve only when
/// `row.at()` carries positive deliverable evidence (its own path or a single-folder tied node).
fn resolve_folder_for_row<'a>(
    deliverables: &'a [DeliverableEntry],
    direct_paths: &[&RepoPath],
    reporter: Option<&ReporterRef>,
    target_kept: Option<&'a KeptMapping>,
    row: &Row,
) -> Option<&'a fair_base::RepoDir> {
    todo!()
}

/// Resolves candidate paths from precomputed `direct` paths, deliverables, reporter, and
/// `target_kept` metadata.
fn resolve_row_paths_from_direct(
    deliverables: &[DeliverableEntry],
    direct: &[&RepoPath],
    reporter: Option<&ReporterRef>,
    target_kept: Option<&KeptMapping>,
    row: &Row,
    include_related: bool,
) -> Vec<RepoPath> {
    todo!()
}

/// Internal path resolver using precomputed deliverables and kept-copy metadata. Returns
/// `(resolved_paths, at_had_direct_paths)`.
fn resolve_row_paths_with(
    deliverables: &[DeliverableEntry],
    ties: &TiesAt,
    reporter_stage: Option<&Stage>,
    target_kept: Option<&KeptMapping>,
    row: &Row,
    include_related: bool,
) -> (Vec<RepoPath>, bool) {
    todo!()
}

/// The rows of `open`, those at the change's input and those its tasks reported, a task of `units`
/// of `work` in `stage`, whose paths are `own`, can act on, each id and target set once and a later row with the same targets
/// in place of an earlier: deduplicated by id and targets first so a newer row superseding an older one never
/// leaves the superseded row behind, then filtered to those on an output they write (including
/// kept-copy mappings for `states_in_kept` stages and additional targeted paths on `concrete-edit-needed`
/// rows, resolved against the reporting task's deliverable), and those on a node whose code they
/// write, or a node that cites no code and they read.
fn rows_of<'r>(
    open: impl Iterator<Item = (Option<&'r Stage>, &'r Row)>,
    stage: &Stage,
    design: &fair_lang::Design,
    work: &Work,
    units: &[UnitKey],
    own: &UnitPaths<'_, OfUnits>,
    ties: &TiesAt,
) -> Vec<&'r Row> {
    todo!()
}

/// Collects typed accepted upstream worker summaries, resolved critic findings, and check/verify
/// outcomes for `own_stage.deliverable` from all earlier-rank accepted tasks of the same
/// deliverable and kind (including already-closed tiles and audit consolidators) plus accepted
/// verification-program tasks covering `own_stage.deliverable`, sorted deterministically by
/// `(accepted_at, task_id)`.
pub(crate) fn collect_upstream_hints(
    plan: &Plan,
    tasks: &Tasks,
    own_stage: &Stage,
    at: &Revision<'_>,
) -> UpstreamHints {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(raw: &str) -> fair_base::RepoDir {
        todo!()
    }

    fn path(raw: &str) -> RepoPath {
        todo!()
    }

    fn key(raw: &str) -> NodeKey {
        todo!()
    }

    #[test]
    fn deepest_deliverable_distinguishes_nested_deliverables_in_both_directions() {
        todo!()
    }

    #[test]
    fn resolve_folder_blocks_cross_deliverable_nested_kept_and_unanchored_open_rows() {
        todo!()
    }

    #[test]
    fn colocated_workspace_and_top_workspace_member_resolve_and_map_kept_copies() {
        todo!()
    }
}
