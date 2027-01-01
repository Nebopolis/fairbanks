//! What one task of a change sees, built once for each read of it: its layer over its deliverable at its input, the plan's facts of the task, and what the change gives it.

use std::collections::{BTreeMap, BTreeSet};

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
        let edit = read.edit();
        let owed = (matches!(change.ask(), crate::Ask::Carry))
            .then_some(edit.owed.as_ref())
            .flatten();
        Ok(Context {
            change,
            edits: change.hand_edits(repository),
            ties_edited: change.ties_edited(repository)?,
            open: change.open_rows(repository)?,
            removed: owed.map_or(&[], |cascade| cascade.removed.as_slice()),
            reworks: (owed.into_iter())
                .flat_map(|cascade| cascade.intent.iter().map(|intent| intent.path.clone()))
                .collect(),
            stands: read.stands_of(change.ask()),
            carried: owed.map(|cascade| &cascade.carried),
            renamed: edit.editing.renamed(),
            found: read.found(),
            base: repository.at(&change.parent)?,
        })
    }

    /// What the change in `read`'s slot gives task `task`, including its accepted commit.
    pub(crate) fn of(
        read: &StateRead<'c>,
        repository: &'c Repository,
        task: TaskId,
    ) -> Result<(Context<'c>, InSlot<'c>), CarryError> {
        let slot = read
            .in_slot_for(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        let context = Context::of_change(read, repository, slot.change)?;
        Ok((context, slot))
    }
}

/// What the engine's own part of a task's brief and its grant read beside the layer's: the task's work, its units as its layer states them at its input, the open rows its units can act on, and the rows the edit under way moved that reach them.
pub(crate) struct TaskSeen<'a> {
    /// The plan's facts of the task.
    pub(crate) facts: TaskFacts<'a>,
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
        self.stated.iter().flat_map(|unit| unit.outputs())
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
    let staged = engine.read(tree.at()?, context.found);
    let read = (tree, &staged);
    with_read(engine, (plan, tasks), context, read, id, then)
}

/// [`with_input`] over `staged`, the one read of `tree` that several tasks share.
pub(crate) fn with_read<T>(
    engine: &Engine,
    (plan, tasks): (&Plan, &Tasks),
    context: &Context<'_>,
    (tree, staged): (&Snapshot<'_>, &Revision<'_>),
    id: TaskId,
    then: impl FnOnce(&dyn StageAt, &TaskSeen<'_>, &Revision<'_>) -> Result<T, CarryError>,
) -> Result<T, CarryError> {
    let task = tasks
        .task(id)
        .ok_or(CarryError(Carried::Nothing(StateFound(
            StateFoundKind::NoTask,
        ))))?;
    let tile = plan
        .tile_of(id, tasks)
        .ok_or(CarryError(Carried::Nothing(StateFound(
            StateFoundKind::NoTask,
        ))))?;
    let stage = tile.stage();
    let stage_at = (staged.stage(stage)).ok_or(CarryError(Carried::Nothing(StateFound(
        StateFoundKind::NoTask,
    ))))?;
    let work = (plan.works().get(stage)).ok_or(CarryError(Carried::Nothing(StateFound(
        StateFoundKind::NoTask,
    ))))?;
    let units = plan.units_of(id, tasks);
    let parts: Vec<UnitKey> = tile.parts().cloned().collect();
    let by = if task.direction().is_outward() {
        RowUse::Reads
    } else {
        RowUse::Judges
    };
    let own = work.paths_of(&units);
    let deliverable = plan.works().paths_of(stage.deliverable);
    let edits = own.edits(&context.edits);
    let empty_carried = BTreeSet::new();
    let removed = deliverable.paths(context.removed);
    let reworks = own.granted(&context.reworks);
    let renamed = deliverable.renames(context.renamed);
    // A node a person decides on waits for them, whichever task answered it.
    let record = context.change.input_record(engine, tree)?;
    let mut unchanged = record.unchanged(context.open, staged)?;
    unchanged.extend(
        (tasks.get(id).into_iter())
            .flat_map(|run| &run.rows)
            .filter_map(|row| Some(row.unchanged()?.0)),
    );
    let design = tree.at()?.design();
    let reported: Vec<NodeKey> = (tasks.get(id).into_iter())
        .flat_map(|run| &run.rows)
        .filter_map(|row| row.at().node())
        .collect();
    let compares: BTreeSet<NodeKey> = (task.batch().into_iter())
        .filter_map(fair_layer::engine::Batch::compares)
        .flat_map(BTreeMap::keys)
        .filter(|node| !(reported.iter()).any(|at| at == *node || design.declared_in(*at, **node)))
        .copied()
        .collect();
    let mut facts = task.facts(&units, &parts);
    facts.unchanged = &unchanged;
    facts.compares = &compares;
    facts.removed = &removed;
    facts.reworks = &reworks;
    facts.stands = &context.stands;
    facts.carried = context.carried.unwrap_or(&empty_carried);
    facts.renamed = &renamed;
    facts.edits = &edits;
    facts.reported = tasks.get(id).is_some_and(|run| !run.rows.is_empty());
    facts.base_files = Some(&context.base);
    let project = tree.at()?;
    let ties = project.ties_at().map_err(crate::trees::unreadable)?;
    let (_, at_input) = (stage_at.units())
        .map_err(|error| CarryError(Carried::Layer(stage.layer.name().clone(), error)))?;
    // Who questions a whole design or builds on it acts on each finding open on it, whatever its node's code.
    let whole = (task
        .batch()
        .and_then(fair_layer::engine::Batch::design_work))
    .filter(|work| !work.follows_code())
    .map(|_| crate::designing::OwnDesign::of(project.design(), stage.deliverable));
    let seen = TaskSeen {
        facts,
        work,
        stated: (units.iter())
            .filter_map(|key| at_input.get(key))
            .map(AsRef::as_ref)
            .collect(),
        rows: rows_of(
            context
                .open
                .iter()
                .map(|row| (None, row))
                .chain(tasks.reported_rows().map(|(reporter, row)| {
                    (
                        plan.tile_of(reporter, tasks)
                            .map(fair_schedule::PlanTile::stage),
                        row,
                    )
                })),
            stage,
            project.design(),
            work,
            &units,
            (&own, whole.as_ref()),
            ties,
        ),
        ties_edited: work.rows_of(&units, context.ties_edited, by),
    };
    then(stage_at.as_ref(), &seen, staged)
}

/// The files the place `at` cites: its path, or the code its node's ties name; none for a place that cites no code.
pub(crate) fn cited_paths<'a>(ties: &'a TiesAt, at: &'a RowAt) -> Vec<&'a RepoPath> {
    (at.path().into_iter())
        .chain(
            at.node()
                .into_iter()
                .flat_map(|key| ties.code_paths_of(key)),
        )
        .collect()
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
        design
            .deliverables()
            .iter()
            .map(|deliv| DeliverableEntry {
                key: deliv.key,
                entry: deliv.entry().clone(),
            })
            .collect()
    }

    fn dir_of(deliverables: &[DeliverableEntry], key: NodeKey) -> Option<&fair_base::RepoDir> {
        deliverables
            .iter()
            .find(|deliv| deliv.key == key)
            .and_then(|deliv| match &deliv.entry {
                fair_base::RepoEntry::Dir(dir) => Some(dir),
                fair_base::RepoEntry::File(_) => None,
            })
    }

    /// Returns the deepest deliverable entry matching `path` (exact file match, else longest
    /// enclosing directory, independent of declaration order among co-located deliverables).
    fn deepest_for_path<'a>(
        deliverables: &'a [DeliverableEntry],
        path: &RepoPath,
    ) -> Option<DeepestMatch<'a>> {
        let mut best: Option<&'a fair_base::RepoDir> = None;
        for deliv in deliverables {
            match &deliv.entry {
                fair_base::RepoEntry::File(file) if file == path => {
                    return Some(DeepestMatch::File);
                }
                fair_base::RepoEntry::Dir(dir)
                    if dir.holds(path).is_some()
                        && best.is_none_or(|prev| dir.lies_in(prev) && dir != prev) =>
                {
                    best = Some(dir);
                }
                _ => {}
            }
        }
        best.map(DeepestMatch::Dir)
    }
}

/// Precomputed kept-copy mapping for a `states_in_kept = true` stage.
struct KeptMapping {
    folder: fair_base::RepoDir,
    kept_dir: fair_base::RepoDir,
}

impl KeptMapping {
    fn for_stage(deliverables: &[DeliverableEntry], stage: &Stage) -> Option<KeptMapping> {
        if !stage.layer.facts().states_in_kept {
            return None;
        }
        let folder = DeliverableEntry::dir_of(deliverables, stage.deliverable)?.clone();
        Some(KeptMapping {
            folder,
            kept_dir: stage.kept(),
        })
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
        let deliverables = DeliverableEntry::from_design(design);
        let kept = target_stage.and_then(|stage| KeptMapping::for_stage(&deliverables, stage));
        RowPathResolver { deliverables, kept }
    }

    /// Whether `path` satisfies `covered` directly or through this stage's `states_in_kept`
    /// mapping (`folder/rel` -> `kept_dir/rel`).
    pub(crate) fn path_in_set(&self, path: &RepoPath, covered: impl Fn(&RepoPath) -> bool) -> bool {
        covered(path)
            || self.kept.as_ref().is_some_and(|kept| {
                kept.folder
                    .holds(path)
                    .is_some_and(|rel| covered(&kept.kept_dir.join(&rel)))
            })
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
        let handled_or_mapped = |path: &RepoPath| self.path_in_set(path, &handled);
        if !direct.is_empty() && !direct.iter().any(&handled_or_mapped) {
            return false;
        }
        let own_dir = DeliverableEntry::dir_of(&self.deliverables, stage.deliverable);
        for path in cited {
            if handled_or_mapped(path) {
                continue;
            }
            if !works.writers(path).is_empty() || !works.granters(path).is_empty() {
                return false;
            }
            match DeliverableEntry::deepest_for_path(&self.deliverables, path) {
                Some(DeepestMatch::File) => {
                    let is_own_file = self.deliverables.iter().any(|deliv| {
                        deliv.key == stage.deliverable
                            && matches!(&deliv.entry, RepoEntry::File(file) if file == path)
                    });
                    if !is_own_file {
                        return false;
                    }
                }
                Some(DeepestMatch::Dir(dir))
                    if *dir != fair_base::RepoDir::TOP && own_dir != Some(dir) =>
                {
                    return false;
                }
                Some(DeepestMatch::Dir(_)) | None => {}
            }
        }
        true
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
        resolve_row_paths_with(
            &self.deliverables,
            ties,
            reporter_stage,
            self.kept.as_ref(),
            row,
            include_related,
        )
        .0
    }
}

/// Minimal reporter-stage identity needed to resolve bare relative path tokens.
struct ReporterRef {
    deliverable: NodeKey,
    kept_dir: Option<fair_base::RepoDir>,
}

impl ReporterRef {
    fn from_stage(stage: &Stage) -> ReporterRef {
        ReporterRef {
            deliverable: stage.deliverable,
            kept_dir: stage.layer.facts().states_in_kept.then(|| stage.kept()),
        }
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
    if let Some(path) = row.at().path() {
        if let Some(rep) = reporter
            && rep
                .kept_dir
                .as_ref()
                .is_some_and(|kept| kept.holds(path).is_some())
        {
            return DeliverableEntry::dir_of(deliverables, rep.deliverable);
        }
        if reporter.is_none()
            && let Some(kept) = target_kept
            && kept.kept_dir.holds(path).is_some()
        {
            return Some(&kept.folder);
        }
        if fair_base::KeptFolder::of(path).is_some() {
            return None;
        }
        let deepest = DeliverableEntry::deepest_for_path(deliverables, path);
        if let Some(rep) = reporter {
            let rep_dir = DeliverableEntry::dir_of(deliverables, rep.deliverable)?;
            return match deepest {
                Some(DeepestMatch::Dir(dir))
                    if dir == rep_dir || *dir == fair_base::RepoDir::TOP =>
                {
                    Some(rep_dir)
                }
                Some(DeepestMatch::File | DeepestMatch::Dir(_)) => None,
                None => Some(rep_dir),
            };
        }
        return match deepest {
            Some(DeepestMatch::Dir(dir)) => Some(dir),
            Some(DeepestMatch::File) | None => None,
        };
    }
    if let Some(rep) = reporter {
        let rep_dir = DeliverableEntry::dir_of(deliverables, rep.deliverable)?;
        if !direct_paths.is_empty()
            && !direct_paths.iter().any(|path| {
                DeliverableEntry::deepest_for_path(deliverables, path)
                    == Some(DeepestMatch::Dir(rep_dir))
            })
        {
            return None;
        }
        Some(rep_dir)
    } else {
        let mut single: Option<&'a fair_base::RepoDir> = None;
        for path in direct_paths {
            let Some(DeepestMatch::Dir(dir)) =
                DeliverableEntry::deepest_for_path(deliverables, path)
            else {
                return None;
            };
            match single {
                None => single = Some(dir),
                Some(prev) if prev == dir => {}
                Some(_) => return None,
            }
        }
        single
    }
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
    let resolve_folder = resolve_folder_for_row(deliverables, direct, reporter, target_kept, row);
    let mut candidates: BTreeSet<RepoPath> = BTreeSet::new();
    let mut insert_path = |path: &RepoPath| {
        let is_bare_relative = resolve_folder.is_some_and(|dir| {
            *dir != fair_base::RepoDir::TOP
                && dir.holds(path).is_none()
                && fair_base::KeptFolder::of(path).is_none()
                && match DeliverableEntry::deepest_for_path(deliverables, path) {
                    None => true,
                    Some(DeepestMatch::Dir(found)) => *found == fair_base::RepoDir::TOP,
                    Some(DeepestMatch::File) => false,
                }
        });
        if is_bare_relative
            && let Some(dir) = resolve_folder
            && let Some(resolved) = dir.resolve_file(path.as_str())
        {
            candidates.insert(resolved);
            return;
        }
        candidates.insert(path.clone());
        if let Some(dir) = resolve_folder
            && let Some(resolved) = dir.resolve_file(path.as_str())
        {
            candidates.insert(resolved);
        }
    };
    for path in direct {
        insert_path(path);
    }
    if include_related && let Some(targets) = row.targets() {
        // Workers name repository paths, so use each exactly once even if two crates share a filename.
        candidates.extend(targets.iter().cloned());
    } else if include_related && row.kind().concrete_edit() {
        // Rows written before structured targets retain their historical routing.
        let mut prose_tokens = BTreeSet::new();
        let text = fair_base::Plainly(row.text()).to_string();
        let suggested = fair_base::Plainly(row.suggested()).to_string();
        crate::audit::collect_path_tokens(&text, &mut prose_tokens);
        crate::audit::collect_path_tokens(&suggested, &mut prose_tokens);
        for path in &prose_tokens {
            insert_path(path);
        }
    }
    if let Some(kept) = target_kept {
        let mapped: Vec<RepoPath> = candidates
            .iter()
            .filter_map(|path| {
                let rel = kept.folder.holds(path)?;
                let Some(DeepestMatch::Dir(deepest)) =
                    DeliverableEntry::deepest_for_path(deliverables, path)
                else {
                    return None;
                };
                (*deepest == kept.folder).then(|| kept.kept_dir.join(&rel))
            })
            .collect();
        candidates.extend(mapped);
    }
    candidates.into_iter().collect()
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
    let direct = cited_paths(ties, row.at());
    let at_has_paths = !direct.is_empty();
    let reporter = reporter_stage.map(ReporterRef::from_stage);
    let paths = resolve_row_paths_from_direct(
        deliverables,
        &direct,
        reporter.as_ref(),
        target_kept,
        row,
        include_related,
    );
    (paths, at_has_paths)
}

/// The rows of `open`, those at the change's input and those its tasks reported, a task of `units`
/// of `work` in `stage`, whose paths are `own`, can act on, each id and target set once and a later row with the same targets
/// in place of an earlier: deduplicated by id and targets first so a newer row superseding an older one never
/// leaves the superseded row behind, then filtered to those on an output they write (including
/// kept-copy mappings for `states_in_kept` stages and additional targeted paths on `concrete-edit-needed`
/// rows, resolved against the reporting task's deliverable), those on a node whose code they
/// write, or a node that cites no code and they read, and those on `whole`, the design a task
/// reads and answers for whole.
fn rows_of<'r>(
    open: impl Iterator<Item = (Option<&'r Stage>, &'r Row)>,
    stage: &Stage,
    design: &fair_lang::Design,
    work: &Work,
    units: &[UnitKey],
    (own, whole): (
        &UnitPaths<'_, OfUnits>,
        Option<&crate::designing::OwnDesign>,
    ),
    ties: &TiesAt,
) -> Vec<&'r Row> {
    // A new report at the same place can address different owners. Keep their
    // instructions separate, replacing a previous report only for the same targets.
    // A legacy row still supersedes another legacy row by id alone.
    let mut latest: Vec<(Option<&'r Stage>, &'r Row)> = Vec::new();
    for entry in open {
        let id = entry.1.id();
        match latest
            .iter_mut()
            .find(|(_, held)| held.id() == id && held.targets() == entry.1.targets())
        {
            Some(held) => *held = entry,
            None => latest.push(entry),
        }
    }
    let resolver = RowPathResolver::for_stage(design, Some(stage));
    let nodes: BTreeSet<NodeKey> = (units.iter())
        .flat_map(|unit| work.nodes_of(unit))
        .collect();
    let mut listed: Vec<&'r Row> = Vec::new();
    for (reporter_stage, row) in latest {
        let at = row.at();
        let (cited, at_has_paths) = resolve_row_paths_with(
            &resolver.deliverables,
            ties,
            reporter_stage,
            resolver.kept.as_ref(),
            row,
            row.kind().concrete_edit(),
        );
        let acts = cited.iter().any(|path| own.writes(path))
            || (!at_has_paths && at.node().is_some_and(|key| nodes.contains(&key)))
            || whole.is_some_and(|whole| whole.holds(row));
        if acts {
            listed.push(row);
        }
    }
    listed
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
    let deliverables = at.at().design().deliverables();
    let own_entry = deliverables
        .get(&own_stage.deliverable)
        .map(fair_lang::Deliverable::entry);
    let own_nodes: BTreeSet<NodeKey> = plan
        .works()
        .iter()
        .filter(|(stage, _)| stage.deliverable == own_stage.deliverable)
        .flat_map(|(_, work)| work.units().keys().flat_map(|unit| work.nodes_of(unit)))
        .collect();

    let mut accepted: Vec<(u64, TaskId, &crate::task::TaskRun, &Stage)> = Vec::new();
    for tile in plan.tiles() {
        let other_stage = tile.stage();
        let same_deliv_earlier = other_stage.deliverable == own_stage.deliverable
            && other_stage.layer.kind() == own_stage.layer.kind()
            && other_stage.layer.rank() < own_stage.layer.rank();
        let is_verify_runner = !same_deliv_earlier
            && other_stage.deliverable != own_stage.deliverable
            && at
                .stage(other_stage)
                .is_some_and(|stage_at| stage_at.is_program_runner());
        if !same_deliv_earlier && !is_verify_runner {
            continue;
        }
        let verify_covers_nodes = is_verify_runner
            && plan.works().get(other_stage).is_some_and(|other_work| {
                other_work
                    .units()
                    .keys()
                    .flat_map(|unit| other_work.nodes_of(unit))
                    .any(|node| node == own_stage.deliverable || own_nodes.contains(&node))
            });
        for (task_id, run) in tasks.accepted_on(tile.key()) {
            let matches = same_deliv_earlier
                || verify_covers_nodes
                || own_entry
                    .as_ref()
                    .is_some_and(|entry| run.written().iter().any(|path| entry.covers(path)));
            if matches {
                accepted.push((run.accepted_at.unwrap_or(0), task_id, run, other_stage));
            }
        }
    }
    accepted.sort_by_key(|(order, task_id, _, _)| (*order, *task_id));

    let mut hints = UpstreamHints::default();
    let mut seen_outcomes = BTreeSet::new();
    for (_, _, run, other_stage) in accepted {
        let layer_name = other_stage.layer.name();
        if !run.summary().to_string().trim().is_empty() {
            hints.summaries.push(UpstreamSummary {
                layer: layer_name.clone(),
                summary: run.summary().clone(),
            });
        }
        if let Some(AuditTask::Consolidate { findings, .. }) = run.entry().audit() {
            for finding in findings {
                hints.findings.push(UpstreamFinding {
                    layer: layer_name.clone(),
                    finding: finding.clone(),
                });
            }
        }
        for outcome in &run.verify_outcomes {
            let entry = outcome.to_upstream_check(layer_name.clone());
            if seen_outcomes.insert(entry.clone()) {
                hints.verify_outcomes.push(entry);
            }
        }
    }
    hints
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(raw: &str) -> fair_base::RepoDir {
        raw.parse().expect("dir")
    }

    fn path(raw: &str) -> RepoPath {
        raw.parse().expect("path")
    }

    fn key(raw: &str) -> NodeKey {
        raw.parse().expect("node key")
    }

    #[test]
    fn deepest_deliverable_distinguishes_nested_deliverables_in_both_directions() {
        let outer = key("aaaaaaaa");
        let inner = key("bbbbbbbb");
        let deliverables = vec![
            DeliverableEntry {
                key: outer,
                entry: fair_base::RepoEntry::Dir(dir("pkg/")),
            },
            DeliverableEntry {
                key: inner,
                entry: fair_base::RepoEntry::Dir(dir("pkg/sub/")),
            },
        ];

        let found_inner =
            DeliverableEntry::deepest_for_path(&deliverables, &path("pkg/sub/src/a.rs"))
                .expect("inner match");
        assert_eq!(found_inner, DeepestMatch::Dir(&dir("pkg/sub/")));

        let found_outer = DeliverableEntry::deepest_for_path(&deliverables, &path("pkg/src/a.rs"))
            .expect("outer match");
        assert_eq!(found_outer, DeepestMatch::Dir(&dir("pkg/")));
    }

    #[test]
    fn resolve_folder_blocks_cross_deliverable_nested_kept_and_unanchored_open_rows() {
        let outer = key("aaaaaaaa");
        let inner = key("bbbbbbbb");
        let deliverables = vec![
            DeliverableEntry {
                key: outer,
                entry: fair_base::RepoEntry::Dir(dir("pkg/")),
            },
            DeliverableEntry {
                key: inner,
                entry: fair_base::RepoEntry::Dir(dir("pkg/sub/")),
            },
        ];
        let outer_kept = KeptMapping {
            folder: dir("pkg/"),
            kept_dir: dir(".fair/layers/aaaaaaaa/skeleton/"),
        };
        let row_at = |at: RowAt| {
            fair_propagate::row_of_noted(&fair_layer::Noted::new(
                &fair_propagate::kinds::REPORTED,
                at,
                fair_base::ReportKind::CONCRETE_EDIT_NEEDED.into(),
                fair_base::said!("need src/a.rs"),
            ))
        };

        // context.open (reporter_stage = None) at `.` or bare relative `src/a.rs` has no positive
        // deliverable evidence, so resolve_folder stays None.
        assert_eq!(
            resolve_folder_for_row(
                &deliverables,
                &[],
                None,
                Some(&outer_kept),
                &row_at(RowAt::Nothing),
            ),
            None
        );
        assert_eq!(
            resolve_folder_for_row(
                &deliverables,
                &[&path("src/a.rs")],
                None,
                Some(&outer_kept),
                &row_at(RowAt::Path(path("src/a.rs"))),
            ),
            None
        );
        // Another deliverable's kept copy must not resolve into outer's folder.
        assert_eq!(
            resolve_folder_for_row(
                &deliverables,
                &[&path(".fair/layers/bbbbbbbb/skeleton/src/a.rs")],
                None,
                Some(&outer_kept),
                &row_at(RowAt::Path(path(".fair/layers/bbbbbbbb/skeleton/src/a.rs"))),
            ),
            None
        );
        // Own kept copy resolves to outer's folder; nested deliverable resolves to inner's folder.
        assert_eq!(
            resolve_folder_for_row(
                &deliverables,
                &[&path(".fair/layers/aaaaaaaa/skeleton/src/a.rs")],
                None,
                Some(&outer_kept),
                &row_at(RowAt::Path(path(".fair/layers/aaaaaaaa/skeleton/src/a.rs"))),
            ),
            Some(&dir("pkg/"))
        );
        assert_eq!(
            resolve_folder_for_row(
                &deliverables,
                &[&path("pkg/sub/src/a.rs")],
                None,
                Some(&outer_kept),
                &row_at(RowAt::Path(path("pkg/sub/src/a.rs"))),
            ),
            Some(&dir("pkg/sub/"))
        );
    }

    #[test]
    fn colocated_workspace_and_top_workspace_member_resolve_and_map_kept_copies() {
        let ws = key("aaaaaaaa");
        let code = key("bbbbbbbb");
        let member = key("cccccccc");
        let deliverables = vec![
            // Top-level workspace declared FIRST (shares folder with `code` if at TOP, and encloses `member`).
            DeliverableEntry {
                key: ws,
                entry: fair_base::RepoEntry::Dir(fair_base::RepoDir::TOP),
            },
            DeliverableEntry {
                key: code,
                entry: fair_base::RepoEntry::Dir(fair_base::RepoDir::TOP),
            },
            DeliverableEntry {
                key: member,
                entry: fair_base::RepoEntry::Dir(dir("crates/x/")),
            },
        ];
        // Co-located workspace + code at TOP: kept copy mapping still succeeds for `code` even
        // though `ws` was declared first on the same folder.
        let code_kept = KeptMapping {
            folder: fair_base::RepoDir::TOP,
            kept_dir: dir(".fair/layers/bbbbbbbb/skeleton/"),
        };
        let member_kept = KeptMapping {
            folder: dir("crates/x/"),
            kept_dir: dir(".fair/layers/cccccccc/skeleton/"),
        };
        let make_row = |at: RowAt, text: &str| {
            fair_propagate::row_of_noted(&fair_layer::Noted::new(
                &fair_propagate::kinds::REPORTED,
                at,
                fair_base::ReportKind::CONCRETE_EDIT_NEEDED.into(),
                fair_base::said!(text),
            ))
        };
        // Open row on root file maps into `code`'s kept dir despite `ws` being declared first.
        let root_path = path("src/root.rs");
        let paths = resolve_row_paths_from_direct(
            &deliverables,
            &[&root_path],
            None,
            Some(&code_kept),
            &make_row(RowAt::Path(root_path.clone()), "update src/root.rs"),
            true,
        );
        assert!(
            paths.contains(&path(".fair/layers/bbbbbbbb/skeleton/src/root.rs")),
            "{paths:?}"
        );
        // Member crate under TOP workspace: bare crate-relative `src/a.rs` is NOT swallowed by TOP
        // and maps into `crates/x/src/a.rs` + `.fair/layers/cccccccc/skeleton/src/a.rs`.
        let member_rep = ReporterRef {
            deliverable: member,
            kept_dir: Some(dir(".fair/layers/cccccccc/skeleton/")),
        };
        let rel_a = path("src/a.rs");
        let member_paths = resolve_row_paths_from_direct(
            &deliverables,
            &[&rel_a],
            Some(&member_rep),
            Some(&member_kept),
            &make_row(RowAt::Path(rel_a.clone()), "fix src/b.rs"),
            true,
        );
        assert!(
            member_paths.contains(&path("crates/x/src/a.rs"))
                && member_paths.contains(&path(".fair/layers/cccccccc/skeleton/src/a.rs"))
                && member_paths.contains(&path(".fair/layers/cccccccc/skeleton/src/b.rs")),
            "member crate under TOP workspace must resolve crate-relative paths: {member_paths:?}"
        );
        assert!(
            !member_paths.contains(&path("src/a.rs")) && !member_paths.contains(&path("src/b.rs")),
            "bare relative attached or prose paths must not leak as root paths: {member_paths:?}"
        );
        // When the TOP code crate reads that member's report, neither `src/a.rs` nor prose
        // `src/b.rs` may map into the TOP crate's kept dir.
        let root_view_paths = resolve_row_paths_from_direct(
            &deliverables,
            &[&rel_a],
            Some(&member_rep),
            Some(&code_kept),
            &make_row(RowAt::Path(rel_a.clone()), "fix src/b.rs"),
            true,
        );
        for leaked in [
            "src/a.rs",
            "src/b.rs",
            ".fair/layers/bbbbbbbb/skeleton/src/a.rs",
            ".fair/layers/bbbbbbbb/skeleton/src/b.rs",
        ] {
            assert!(
                !root_view_paths.contains(&path(leaked)),
                "member report leaked `{leaked}` into TOP code crate: {root_view_paths:?}"
            );
        }
    }
}
