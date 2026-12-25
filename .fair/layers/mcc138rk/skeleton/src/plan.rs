use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_base::{Clock, NodeKey, PartKey, PartVersion, RepoPath, Versioned};
use fair_lang::{Described, KindName, Presence};
use fair_layer::engine::{Batch, Made as _, Revision, Stage, StageKey, StatedUnit as _};
use fair_layer::{
    CriticFinding, Direction, Index, OrderFacts, Reads, Runs, ShapeMoved, TaskFacts, TaskWhy,
    Token, UnitKey, Unrealized,
};
use fair_propagate::{
    CarryRecord, Edited, LayerUnit, Layers, RowUse, Scope, UnrealizedUnits, Work, WorkUnit, Works,
};
use fair_ties::TiesEdit;
use serde::{Deserialize, Serialize};

use crate::error::ScheduleFault;
use crate::tiles::{Measures, SavedTile, cut};
use crate::{PlanTile, ScheduleError, SettledTile, TileKey};

/// A task of a plan, by its place; a change's tasks keep their ids while it runs, across a restart too. Its one saved and sent form is its text, `t` and its number, which the protocol names a task by.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    fair_base::Numbered,
    fair_base::TextSchema,
)]
#[numbered(prefix = "t", what = "task's id")]
pub struct TaskId(usize);

/// Automatic post-carry adversarial audit or finding-scoped cross-tile consolidator payload
/// attached to a [`Task`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditTask {
    /// Read-only adversarial critic pass over an audited deliverable (`pass` is 1-indexed).
    Critic {
        /// 1-indexed critic round (1 = initial audit, 2 = post-pass-1 verification, etc.).
        pass: u32,
        /// How many consolidator passes have already run for this stage before this critic round.
        consolidator_passes: u32,
    },
    /// Finding-scoped cross-tile consolidator for one disjoint/bounded cluster of files.
    Consolidate {
        /// Consolidator pass number (`1..=AuditPolicy::max_consolidator_passes`).
        pass: u32,
        /// Exact sorted list of repository paths this consolidator may edit.
        files: Vec<RepoPath>,
        /// Blocking critic findings targeting this cluster.
        findings: Vec<CriticFinding>,
    },
}

/// One finding-scoped consolidator cluster ready to be added to a running [`Plan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsolidatorCluster {
    /// Exact sorted list of editable files for this cluster's write grant.
    pub files: Vec<RepoPath>,
    /// Blocking critic findings routed to this cluster.
    pub findings: Vec<CriticFinding>,
    /// Indices into earlier clusters in the same pass that share a file with this cluster (when
    /// merging would exceed the cluster size bound) so this cluster runs sequentially after them.
    pub wait_on: Vec<usize>,
}

/// One tile's share of one change, which a running change's saved plan holds as it stands, saved as its fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    tile: TileKey,
    stale: Vec<UnitKey>,
    deps: Vec<TaskId>,
    follows: bool,
    direction: Direction,
    changed: Vec<PartKey>,
    fresh: bool,
    forced: Vec<UnitKey>,
    why: Vec<TaskWhy>,
    shapes: Vec<ShapeMoved>,
    wide: bool,
    batch: Option<Batch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    audit: Option<AuditTask>,
}

impl Task {
    /// A task of `tile` that takes `stale` this way, waiting on nothing.
    fn on(tile: TileKey, stale: Vec<UnitKey>, direction: Direction, why: TaskWhy) -> Task {
        todo!()
    }

    /// The design nodes the change asks it to carry, each a keyed section node of its changed parts.
    pub fn changed_nodes(&self) -> impl Iterator<Item = fair_base::NodeKey> + '_ {
        todo!()
    }

    /// It holds no stale unit and follows an upstream task.
    #[must_use]
    pub fn follows(&self) -> bool {
        todo!()
    }

    /// Which way it moves content.
    #[must_use]
    pub fn direction(&self) -> Direction {
        todo!()
    }

    /// Why the plan gave it work.
    #[must_use]
    pub fn why(&self) -> &[TaskWhy] {
        todo!()
    }

    /// The batch of a pass it decides, for a pass's task.
    #[must_use]
    pub fn batch(&self) -> Option<&Batch> {
        todo!()
    }

    /// The key of the tile this task belongs to.
    #[must_use]
    pub fn tile_key(&self) -> &TileKey {
        todo!()
    }

    /// The post-carry audit or finding-scoped consolidator payload, when this task is one.
    #[must_use]
    pub fn audit(&self) -> Option<&AuditTask> {
        todo!()
    }

    /// Whether its accepted result opens its stage's audit: a carry that writes its units fresh and is no audit's task. A carry over code a carry wrote before changes only what its change edited, which a whole-crate audit would widen.
    #[must_use]
    pub fn earns_audit(&self) -> bool {
        todo!()
    }

    /// Builds the plan-owned fields of [`TaskFacts`] for this task over `units` and `parts`.
    #[must_use]
    pub fn facts<'a>(&'a self, units: &'a [UnitKey], parts: &'a [UnitKey]) -> TaskFacts<'a> {
        todo!()
    }
}

/// Where a task sits in its lifecycle as the schedule's dependency graph sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskSlot {
    /// Has not started yet; may gain waits and become ready once its dependencies close.
    Waiting,
    /// Started and still open; other tasks may wait on it.
    Active,
    /// Closed; tasks waiting on it are unblocked.
    Closed,
}

/// The schedule's dependency, tile, and readiness graph over a change's tasks: the sole minter of [`TaskId`] and the single owner of readiness and reverse-dependency indices.
#[derive(Clone, Debug, Default)]
pub struct TaskGraph {
    next_id: usize,
    tiles: BTreeMap<TaskId, TileKey>,
    deps: BTreeMap<TaskId, Vec<TaskId>>,
    waiting: BTreeSet<TaskId>,
    waiting_by_tile: BTreeMap<TileKey, BTreeSet<TaskId>>,
    open: BTreeSet<TaskId>,
    dependents: BTreeMap<TaskId, BTreeSet<TaskId>>,
    ready: BTreeSet<TaskId>,
}

impl TaskGraph {
    /// Builds a graph from existing tasks and their current lifecycle slots.
    #[must_use]
    pub fn from_tasks<'a>(
        entries: impl IntoIterator<Item = (TaskId, &'a Task, TaskSlot)>,
    ) -> TaskGraph {
        todo!()
    }

    /// Updates `id`'s lifecycle slot and refreshes readiness for `id` and any dependents whose blocker state changed.
    pub fn set_slot(&mut self, id: TaskId, slot: TaskSlot) {
        todo!()
    }

    /// Tasks ready to step (waiting with every dependency closed), in id order, in O(|ready|).
    #[must_use]
    pub fn ready_ids(&self) -> Vec<TaskId> {
        todo!()
    }

    /// Whether every task in the graph is closed, in O(1).
    #[must_use]
    pub fn all_closed(&self) -> bool {
        todo!()
    }

    /// Unclosed task ids in id order, in O(1).
    #[must_use]
    pub fn open_ids(&self) -> &BTreeSet<TaskId> {
        todo!()
    }

    /// Whether task `id` waits on task `on`, directly or through tasks between.
    #[must_use]
    pub fn waits_on(&self, id: TaskId, on: TaskId) -> bool {
        todo!()
    }

    /// If adding a wait edge `from -> to` (`from` waits on `to`) would form a cycle in the wait
    /// graph (direct `A <-> B` or transitive `A -> B -> C -> A`), returns the shortest cycle path
    /// `[from, to, ..., from]` in deterministic order.
    #[must_use]
    pub fn cycle_path(&self, from: TaskId, to: TaskId) -> Option<Vec<TaskId>> {
        todo!()
    }

    /// Mints the next monotonically increasing [`TaskId`].
    fn mint_id(&mut self) -> TaskId {
        todo!()
    }

    /// Registers a newly minted waiting task into all graph indices.
    fn register(&mut self, id: TaskId, tile: TileKey, deps: Vec<TaskId>) {
        todo!()
    }

    /// Records that `id` gained a dependency on `dep` and refreshes `id`'s readiness.
    fn add_dep(&mut self, id: TaskId, dep: TaskId) {
        todo!()
    }

    /// Removes `dep` from `id`'s dependencies and refreshes `id`'s readiness.
    fn remove_dep(&mut self, id: TaskId, dep: TaskId) {
        todo!()
    }

    /// Recomputes whether `id` is in `self.ready`.
    fn refresh_ready(&mut self, id: TaskId) {
        todo!()
    }

    /// All waiting task ids on `tile`, in id order.
    #[must_use]
    pub fn waiting_on_tile(&self, tile: &TileKey) -> Vec<TaskId> {
        todo!()
    }

    /// All tasks `id` waits on, directly or transitively.
    /// Every task `id` waits on, directly or transitively.
    #[must_use]
    pub fn upstream(&self, id: TaskId) -> BTreeSet<TaskId> {
        todo!()
    }

    /// All tasks that wait (directly or transitively) on any task in `seeds`.
    fn downstream_of(&self, seeds: impl IntoIterator<Item = TaskId>) -> BTreeSet<TaskId> {
        todo!()
    }
}

/// The tasks of a plan, which the plan holds none of: each task's entry under its id and the schedule's [`TaskGraph`] over them.
pub trait PlanTasks {
    /// Task `id`'s entry.
    fn task(&self, id: TaskId) -> Option<&Task>;
    /// The schedule's dependency and readiness graph over these tasks.
    fn graph(&self) -> &TaskGraph;
}

/// The tasks of a plan as a move changes them.
pub trait PlanTasksMut: PlanTasks {
    /// Task `id`'s entry, to move.
    fn task_mut(&mut self, id: TaskId) -> Option<&mut Task>;
    /// Stores `task` under `id`, minted and registered in `graph_mut` by the schedule.
    fn insert(&mut self, id: TaskId, task: Task);
    /// The schedule's dependency and readiness graph, to update.
    fn graph_mut(&mut self) -> &mut TaskGraph;
    /// The clock that counts the moves of the change the tasks are of, which counts a move of the plan's tiles too.
    fn clock(&mut self) -> &mut Clock;
}

/// Mints a new id, registers `task` in the schedule's graph, and stores it in `tasks`.
fn add_task(tasks: &mut impl PlanTasksMut, task: Task) -> TaskId {
    todo!()
}

/// Adds a wait of `task` of `tasks` on `on`, unless it would close a cycle or `task` started: the one way a wait is added, which only the plan's order and the waits a wake names take.
fn wait(tasks: &mut impl PlanTasksMut, task: TaskId, on: TaskId) {
    todo!()
}

/// Removes a wait of waiting `task` on `on` before re-linking fresh reads.
fn unwait(tasks: &mut impl PlanTasksMut, task: TaskId, on: TaskId) {
    todo!()
}

/// Adds a task of `tile`, holding `units`, for `why` waiting on `after`, to `tasks`: the plan's growth orders it.
fn born_task(
    tile: TileKey,
    units: Vec<UnitKey>,
    why: TaskWhy,
    after: &[TaskId],
    tasks: &mut impl PlanTasksMut,
) -> TaskId {
    todo!()
}

/// Read-only overlay over `base` used to dry-run `Plan::grow` + `Plan::wait_on` for cycle
/// detection before mutating real tasks or the real `TaskGraph`.
struct ShadowTasks<'a, T: PlanTasks> {
    base: &'a T,
    added: BTreeMap<TaskId, Task>,
    overrides: BTreeMap<TaskId, Task>,
    graph: TaskGraph,
    clock: Clock,
}

impl<'a, T: PlanTasks> ShadowTasks<'a, T> {
    fn new(base: &'a T) -> Self {
        todo!()
    }
}

impl<T: PlanTasks> PlanTasks for ShadowTasks<'_, T> {
    fn task(&self, id: TaskId) -> Option<&Task> {
        todo!()
    }

    fn graph(&self) -> &TaskGraph {
        todo!()
    }
}

impl<T: PlanTasks> PlanTasksMut for ShadowTasks<'_, T> {
    fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        todo!()
    }

    fn insert(&mut self, id: TaskId, task: Task) {
        todo!()
    }

    fn graph_mut(&mut self) -> &mut TaskGraph {
        todo!()
    }

    fn clock(&mut self) -> &mut Clock {
        todo!()
    }
}

/// The tasks of a plan not yet begun, in order: every task waits and is open. A plan not yet begun counts no move, so its clock is its own, and its begin counts its tiles.
#[derive(Clone, Debug, Default)]
pub struct NewTasks {
    tasks: BTreeMap<TaskId, Task>,
    graph: TaskGraph,
    clock: Clock,
}

impl NewTasks {
    /// `tasks`, in order.
    fn of(tasks: Vec<Task>) -> NewTasks {
        todo!()
    }

    /// Each task with its id, in order.
    pub fn iter(&self) -> impl Iterator<Item = (TaskId, &Task)> {
        todo!()
    }

    /// Whether it holds no task.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }
}

impl IntoIterator for NewTasks {
    type Item = (TaskId, Task);
    type IntoIter = std::collections::btree_map::IntoIter<TaskId, Task>;

    fn into_iter(self) -> Self::IntoIter {
        todo!()
    }
}

impl PlanTasks for NewTasks {
    fn task(&self, id: TaskId) -> Option<&Task> {
        todo!()
    }

    fn graph(&self) -> &TaskGraph {
        todo!()
    }
}

impl PlanTasksMut for NewTasks {
    fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        todo!()
    }

    fn insert(&mut self, id: TaskId, task: Task) {
        todo!()
    }

    fn graph_mut(&mut self) -> &mut TaskGraph {
        todo!()
    }

    fn clock(&mut self) -> &mut Clock {
        todo!()
    }
}

/// Where a wake went: into a task that had not started, or into a new task, which waits and runs apart like any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Woke {
    /// Into this task, which had not started.
    Joined(TaskId),
    /// Into this new task.
    Added(TaskId),
}

impl Woke {
    /// The task it woke.
    fn task(self) -> TaskId {
        todo!()
    }
}

/// What a result or a report adds to a running change's plan: the stages whose units read otherwise over it, with their work there; the units its rows brought into being; the units it wakes; and what their layers find the units it read lack over it, which sizes the tasks they join. Built only through [`Plan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grows {
    rereads: Vec<(Stage, Work)>,
    born: Vec<Born>,
    wakes: Vec<Wake>,
    lacks: Vec<(LayerUnit, Unrealized)>,
    /// Deliverables whose waiting tasks should re-read `Layer::order` over the new revision (for example, once a skeleton writes module files whose intra-crate imports order `bodies`).
    reorder: Vec<NodeKey>,
}

impl Grows {
    fn empty() -> Self {
        todo!()
    }

    /// Whether `self` carries no scheduled rereads, born tiles, wakes, lacks, or reorders.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Appends every entry from `other` into `self`.
    pub fn extend_from(&mut self, other: Grows) {
        todo!()
    }
}

/// What [`Grows`] adds to a plan with what each unit it adds and each waiting task's units give and need, read over the revision it was found over: the one value [`Plan::grow`] applies. Only [`Plan::grown`] makes one that adds anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Growth {
    grows: Grows,
    reads: BTreeMap<LayerUnit, Reads>,
    /// Units whose reads were recomputed over the wake's revision, so any absent from `reads` clear stale plan-time reads.
    evaluated: BTreeSet<LayerUnit>,
}

impl Default for Growth {
    fn default() -> Self {
        todo!()
    }
}

impl Growth {
    /// Whether it adds nothing to a plan.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Tile keys that this growth wakes as new or re-opened tasks.
    fn woken_tiles(&self) -> impl Iterator<Item = &TileKey> {
        todo!()
    }

    /// `(stage, unit)` pairs that this growth births as new tiles.
    fn born_units(&self) -> impl Iterator<Item = (&Stage, &UnitKey)> {
        todo!()
    }
}

/// What wakes more of a running change: units of one tile, with why, what it waits on and the task it runs ahead of, which then waits on it: its units join no task that waits on that one, and keep no wait on one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Wake {
    tile: TileKey,
    units: Vec<UnitKey>,
    changed: Vec<PartKey>,
    shapes: Vec<ShapeMoved>,
    why: TaskWhy,
    after: Vec<TaskId>,
    ahead: Option<TaskId>,
}

/// Units of a stage a result's rows brought into being while a change ran, which no tile of the plan holds, to carry in a tile of their own.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Born {
    stage: Stage,
    units: Vec<UnitKey>,
    why: TaskWhy,
    after: Vec<TaskId>,
}

/// When a tile whose open tasks all wait on a blocked task does the edit the blocked task asks of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerTurn {
    /// After the blocked task, reading the ask in its brief: the blocked task waits on nothing for it.
    After,
    /// Ahead of it: the units asked of are taken out of the tile's waiting tasks into a task the blocked task waits on.
    Ahead,
}

/// Outcome of planning upstream or sibling seam wakes for a blocked task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpstreamPlan {
    /// Tasks to grow and/or existing open tasks for the blocked task to wait on.
    Ready {
        /// New wake tasks to add to the plan (including re-opening already-settled tiles).
        growth: Growth,
        /// Tiles touched by this upstream growth.
        grew_tiles: Vec<TileKey>,
        /// Already-open tasks on target tiles to wait on.
        existing_deps: Vec<TaskId>,
    },
    /// Waiting on an already-open target task would close a cycle in the wait graph.
    Cycle(Vec<TaskId>),
}

/// What a plan is asked: the project before and now, the record, and what stands.
pub struct PlanAsk<'a> {
    /// The layers in use.
    pub layers: &'a Layers,
    /// The project at the change's input, with its stages.
    pub at: &'a Revision<'a>,
    /// What changed between the design before the change and the input's design, diffed once by the caller.
    pub changes: &'a [Described],
    /// The carry record at the input.
    pub record: &'a CarryRecord,
    /// The tiles the last plan settled.
    pub settled: &'a [SettledTile],
    /// The units that count as stale, as a cascade's edits force them.
    pub force: &'a BTreeSet<LayerUnit>,
    /// Plan only the tasks of this direction; `None` plans imports and carries.
    pub only: Option<Direction>,
    /// What the change's hand edits reach.
    pub edited: &'a Edited,
    /// Outputs no task may write, whose units stay stale.
    pub blocked: &'a BTreeSet<RepoPath>,
    /// Plan only what a scoped run needs.
    pub scope: Option<&'a Scope>,
    /// Design parts only a carry back changed.
    pub carried_back: &'a BTreeSet<PartKey>,
    /// The rows of the ties table the edit under way moved, from its start to the change's input: a person's, the follow's, and what earlier changes of the edit wrote, such as a back's stated rows. Each stales the units that read it through their inputs, and its node is a part that changed for the units it reaches by the rows they read.
    pub rows: &'a TiesEdit,
    /// The works over the table the edit began from, when it moved rows, whose units' nodes the rows reach as well, so a unit that lost a node hears why.
    pub was: Option<&'a Works>,
    /// Pre-existing stale/owed units at the edit's base that should stay skipped unless this edit reaches them.
    pub behind: Option<&'a BTreeSet<LayerUnit>>,
    /// Whether `behind` belongs to a cascade or pass and should also absorb quiet row-only lag.
    pub quiet_behind: bool,
    /// Every hand edit reads upstream.
    pub upstream: bool,
    /// Each kind's code index, which its layers' order reads; a restore reads none.
    pub indexes: &'a BTreeMap<KindName, &'a Index>,
    /// The hand-edited outputs a cascade's intents rework, whose writers across stages wait on the first of them.
    pub reworks: &'a [RepoPath],
    /// The nodes whose code waits on a person's agreement that it carries them as it stands, which make no unit unrealized.
    pub waits: &'a BTreeSet<NodeKey>,
}

/// What a plan read of the design, the record and its layers' measures, which it shares between the copies of it a read makes.
#[derive(Clone, Debug, Default)]
struct PlanRead {
    changed: BTreeSet<PartKey>,
    added: BTreeSet<PartKey>,
    quiet: BTreeMap<LayerUnit, fair_base::Digest>,
    held: BTreeSet<LayerUnit>,
    carried: BTreeSet<LayerUnit>,
    behind: BTreeSet<LayerUnit>,
    unrealized: UnrealizedUnits,
    waits: BTreeSet<NodeKey>,
    measures: Measures,
    auditing_stages: BTreeSet<StageKey>,
}

/// The work a change needs: each stage's work cut into tiles, read once, and the order of its tasks, which only the plan sets, by its one rule ([`Plan::waits`]), as it is made and as it grows. Its tasks are not its own: the engine holds each task's entry with its run, and the plan reads and moves them through the table it is given ([`PlanTasks`]). Its tiles are a versioned part, saved apart as they are held, which only a pass's batches move while the change runs; its works and reads are read again on restore. Every piece is shared, so a copy of it copies nothing.
#[derive(Clone, Debug)]
pub struct Plan {
    works: Arc<Works>,
    tiles: Versioned<PlanTiles>,
    /// Stable lookup from each tile's [`TileKey`] to its index in `tiles.tiles`.
    tiles_by_key: Arc<BTreeMap<TileKey, usize>>,
    /// Reverse index from each `(stage, unit)` to the tile keys holding it, for O(log N) lookup.
    tile_index: Arc<BTreeMap<LayerUnit, Vec<TileKey>>>,
    /// Number of tile entries examined by `tiles_of` since the last take.
    tile_walks: Arc<AtomicUsize>,
    read: Arc<PlanRead>,
    reads: Arc<BTreeMap<LayerUnit, Reads>>,
    reworks: Arc<Vec<RepoPath>>,
}

/// Builds the key-to-position and unit-to-tile-key indices over `tiles`.
fn build_tile_indices(
    tiles: &[PlanTile],
) -> (BTreeMap<TileKey, usize>, BTreeMap<LayerUnit, Vec<TileKey>>) {
    todo!()
}

/// A live plan's tiles, serialized as a saved plan.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct PlanTiles {
    tiles: Vec<PlanTile>,
}

/// A plan's tiles as a saved file holds them, before its stages are resolved against the layers in use and what it reads is read again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct SavedPlan {
    tiles: Vec<SavedTile>,
}

impl SavedPlan {
    /// The plan as it ran: these tiles, with each stage resolved against the layers in use, each stage's work (a pass batch's stage's among them), the parts the change asks to carry, the quiet units, the units no task may take and what each unit of `tasks` gives and needs read again from `ask`.
    ///
    /// # Errors
    /// A layer fails.
    pub fn restore(self, ask: &PlanAsk<'_>, tasks: &impl PlanTasks) -> Result<Plan, ScheduleError> {
        todo!()
    }
}

/// The sizes each stage's layer measured its units at, and what the plan reads of the design and the record, over pre-built `works`.
fn read_plan(
    ask: &PlanAsk<'_>,
    works: &Works,
) -> Result<(PlanRead, BTreeMap<PartKey, Presence>), ScheduleError> {
    todo!()
}

/// Stages in `works` whose layer opts into post-carry adversarial auditing at `at`.
fn auditing_stages_of(
    at: &Revision<'_>,
    works: &Works,
) -> Result<BTreeSet<StageKey>, ScheduleError> {
    todo!()
}

/// Whether `candidate` is `target` or an earlier-rank stage of the same deliverable and kind.
fn is_stage_or_earlier(candidate: &Stage, target: &Stage) -> bool {
    todo!()
}

/// Node in the temporary reachability graph used by [`Plan::unblocked_ready`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum BarrierNode {
    Task(TaskId),
    Stage(usize),
}

/// Whether `start` reaches `target` in `edges`.
fn can_reach(
    edges: &BTreeMap<BarrierNode, Vec<BarrierNode>>,
    start: BarrierNode,
    target: BarrierNode,
) -> bool {
    todo!()
}

/// Each part whose content changed in `changes`, with its presence.
fn presence(changes: &[Described]) -> BTreeMap<PartKey, Presence> {
    todo!()
}

/// The units of a work whose units read rows that lag their record though every part they read is as it was and no row the edit moved reaches them, past the units `behind` holds and those their layer finds `unrealized`, with each unit's input digest in `works`.
fn quiet(
    ask: &PlanAsk<'_>,
    works: &Works,
    presence: &BTreeMap<PartKey, Presence>,
    behind: &BTreeSet<LayerUnit>,
    unrealized: &UnrealizedUnits,
) -> BTreeMap<LayerUnit, fair_base::Digest> {
    todo!()
}

/// Whether no task may write unit `key` of `work`, which then stays stale.
fn blocked(work: &Work, key: &UnitKey, blocked: &BTreeSet<RepoPath>) -> bool {
    todo!()
}

/// Whether `edited` names unit `key` of `stage`, or an output of it.
fn writes_edited(stage: &Stage, work: &Work, key: &UnitKey, edited: &Edited) -> bool {
    todo!()
}

/// What a plan reads for one pass over the tiles.
struct Planning<'p> {
    ask: &'p PlanAsk<'p>,
    works: &'p Works,
    tiles: &'p [PlanTile],
    adopted: &'p BTreeSet<LayerUnit>,
    record: &'p CarryRecord,
    presence: &'p BTreeMap<PartKey, Presence>,
    unrealized: &'p UnrealizedUnits,
}

impl Planning<'_> {
    /// The tasks of the tiles that hold a unit of `wanted`, or of every tile without it, with the units they reach.
    fn tasks(&self, wanted: Option<&BTreeSet<LayerUnit>>) -> (Vec<Task>, BTreeSet<LayerUnit>) {
        todo!()
    }

    /// The work of `stage`.
    fn work(&self, stage: &Stage) -> Option<&Work> {
        todo!()
    }

    /// Why unit `key` of `stage` is stale, which it is only with a reason: its record lags its inputs, its layer finds it unrealized whatever the record says, a hand edit reaches it, or the change forces it.
    fn why_stale(&self, stage: &Stage, key: &UnitKey) -> Vec<TaskWhy> {
        todo!()
    }

    /// Why a task of `stage` that takes `stale` this way has work, each reason once.
    fn why_of(
        &self,
        stage: &Stage,
        units: &[UnitKey],
        follows: bool,
        direction: Direction,
    ) -> Vec<TaskWhy> {
        todo!()
    }

    /// Whether the change forces `at`.
    fn forced(&self, at: &LayerUnit) -> bool {
        todo!()
    }

    /// The design parts the units `stale` read that changed, in key order: a part read for its presence changed only when it is new, and a node of a row the edit moved that reaches the units by the rows they read changed.
    fn changed_parts(&self, work: &Work, stale: &[UnitKey]) -> Vec<PartKey> {
        todo!()
    }

    /// The units of the one task of a stage that carries back, for the first tile that holds one: those that write an output edited by hand.
    fn back_units(
        &self,
        tile: &PlanTile,
        work: &Work,
        backed: &mut BTreeSet<Stage>,
    ) -> Vec<UnitKey> {
        todo!()
    }

    /// The tasks of tile `index` after `tasks`, and the units a tile no unit of the scope is in holds back.
    fn tile_tasks(
        &self,
        index: usize,
        wanted_here: bool,
        tasks: &[Task],
        backed: &mut BTreeSet<Stage>,
    ) -> (Vec<Task>, Vec<UnitKey>) {
        todo!()
    }
}

/// Takes into `unrealized` what the layers of each unit of `lacks` find it lacks, beside the unshown nodes of `waits`.
fn read_lacks(
    unrealized: &mut UnrealizedUnits,
    lacks: &[(LayerUnit, Unrealized)],
    waits: &BTreeSet<NodeKey>,
) {
    todo!()
}

/// `units` cut in their order into the units of one carry task each, whole units within `room` of what `to_write` counts each must newly write; a unit past the room is a share alone, and no units are one share, a follower's.
fn shares(
    units: Vec<UnitKey>,
    room: usize,
    to_write: impl Fn(&UnitKey) -> usize,
) -> Vec<Vec<UnitKey>> {
    todo!()
}

/// Like [`shares`], but any unit for which `isolate` returns true (such as a parent/root module whose `Token::Content` needs depend on sibling modules) gets its own task share so it does not drag child modules behind its own waits.
fn shares_isolating(
    units: Vec<UnitKey>,
    room: usize,
    to_write: impl Fn(&UnitKey) -> usize,
    isolate: impl Fn(&UnitKey) -> bool,
) -> Vec<Vec<UnitKey>> {
    todo!()
}

/// A tile's outputs.
fn outputs_of<'w>(tile: &PlanTile, work: &'w Work) -> BTreeSet<&'w fair_base::RepoEntry> {
    todo!()
}

/// A tile's outputs and the entries it edits beside other tiles: what orders its task beside another of its stage.
fn written_of<'w>(tile: &PlanTile, work: &'w Work) -> BTreeSet<&'w fair_base::RepoEntry> {
    todo!()
}

/// `grows` reading `stage` as `now`, in place of any reading of it it held.
fn reread_in(grows: &mut Grows, stage: &Stage, now: Work) {
    todo!()
}

/// Whether `a` and `b`, tiles of `works`, are of one stage and share an output or an edited entry their tasks write: the one rule that orders a change's writers of one output, the later task waiting on the earlier, as the plan is made, as a wake adds a task and as a finish splits by tile.
fn write_together(works: &Works, a: &PlanTile, b: &PlanTile) -> bool {
    todo!()
}

/// Whether a unit of `tile` that `keep` keeps waits on or follows a unit `other` holds, of the same deliverable: what a task reads of an upstream tile, by its units' own declarations.
fn reads(
    works: &Works,
    (tile, keep): (&PlanTile, &dyn Fn(&UnitKey) -> bool),
    other: &PlanTile,
) -> bool {
    todo!()
}

/// Whether `token`, which a task needs, is given by a task whose tile has the outputs `outputs` or whose units' layers say they give `gives`: the content of an output the task writes is always given.
fn given(
    token: &Token,
    outputs: &BTreeSet<&fair_base::RepoEntry>,
    gives: &BTreeSet<&Token>,
) -> bool {
    todo!()
}

/// Each tile of every stage of `works`, sized by `measures`, keeping what `settled` settled, a deliverable's stages in the order their layers run, so a task comes after each task upstream of it whatever the layers are named.
fn tiles_of(works: &Works, measures: &Measures, settled: &[SettledTile]) -> PlanTiles {
    todo!()
}

impl Plan {
    /// The plan `ask` gives over `works`, with its tasks in their order.
    ///
    /// # Errors
    /// A layer fails.
    pub fn of(ask: &PlanAsk<'_>, works: Works) -> Result<(Plan, NewTasks), ScheduleError> {
        todo!()
    }

    /// The plan with `tasks` ordered over `ask`: what each task's units give and need read, then each task linked by the one rule.
    fn ordered(
        mut self,
        ask: &PlanAsk<'_>,
        mut tasks: NewTasks,
    ) -> Result<(Plan, NewTasks), ScheduleError> {
        todo!()
    }

    /// The plan of `works` with no task, to which a pass adds its batches.
    ///
    /// # Errors
    /// A layer fails while checking whether a stage audits.
    pub fn of_works(at: &Revision<'_>, works: Works) -> Result<Plan, ScheduleError> {
        todo!()
    }

    /// The works.
    #[must_use]
    pub fn works(&self) -> &Works {
        todo!()
    }

    /// The tiles, in order.
    #[must_use]
    pub fn tiles(&self) -> &[PlanTile] {
        todo!()
    }

    /// The tiles as a save writes them, which [`SavedPlan::restore`] reads back.
    #[must_use]
    pub fn saved(&self) -> &PlanTiles {
        todo!()
    }

    /// The version of the tiles' last move, which a save of them reads.
    #[must_use]
    pub fn tiles_at(&self) -> PartVersion {
        todo!()
    }

    /// Counts the tiles as moved by `clock`, as a change begins on the plan.
    pub fn begun(&mut self, clock: &mut Clock) {
        todo!()
    }

    /// The tile keyed by `key`.
    fn tile(&self, key: &TileKey) -> Option<&PlanTile> {
        todo!()
    }

    /// The tile of `task`.
    #[must_use]
    pub fn task_tile(&self, task: &Task) -> Option<&PlanTile> {
        todo!()
    }

    /// The tile of task `id` of `tasks`.
    #[must_use]
    pub fn tile_of(&self, id: TaskId, tasks: &impl PlanTasks) -> Option<&PlanTile> {
        todo!()
    }

    /// Whether task `id` still has work to run (has stale units or follows, and writes at least one unheld unit; audit tasks always have work).
    #[must_use]
    pub fn has_work(&self, id: TaskId, tasks: &impl PlanTasks) -> bool {
        todo!()
    }

    /// Every stale unit across all tasks in `tasks`, paired with its stage.
    #[must_use]
    pub fn stale_units(&self, tasks: &impl PlanTasks) -> BTreeSet<LayerUnit> {
        todo!()
    }

    /// The tile keys of `stage` that hold `unit`.
    fn tiles_of(&self, stage: &Stage, unit: &UnitKey) -> Vec<TileKey> {
        todo!()
    }

    /// Number of tile entries examined by `tiles_of` since the last take, resetting it to zero.
    #[must_use]
    pub fn take_tile_walks(&self) -> usize {
        todo!()
    }

    /// The units whose record lags though the change leaves what they read as it was, with their input digests at planning; the land counts them carried.
    #[must_use]
    pub fn quiet(&self) -> &BTreeMap<LayerUnit, fair_base::Digest> {
        todo!()
    }

    /// The units task `id` of `tasks` writes: a whole-tile task's tile units but those held, else its stale units.
    #[must_use]
    pub fn units_of(&self, id: TaskId, tasks: &impl PlanTasks) -> Vec<UnitKey> {
        todo!()
    }

    /// Whether a follower `id` of `tasks` may have work: a task it waits on changed one of its outputs among the files `changed`, or a row of `rows_moved` wakes the follower's own units by the one wake rule, [`RowUse::Wakes`].
    #[must_use]
    pub fn upstream_changed(
        &self,
        id: TaskId,
        changed: &BTreeSet<RepoPath>,
        rows_moved: &TiesEdit,
        tasks: &impl PlanTasks,
    ) -> bool {
        todo!()
    }

    /// Whether task `id`'s units hold the same reads in `self` and `other`.
    #[must_use]
    pub fn reads_match(&self, other: &Plan, id: TaskId, tasks: &impl PlanTasks) -> bool {
        todo!()
    }

    /// What opening a finding on `paths` from `after` adds to the plan: wakes each unheld unit writing one of `paths` whose layer takes findings, with `changed` as the design parts its change reads, skipping `after`'s own tile so a task never wakes itself; and whether it skipped a unit of that own tile.
    ///
    /// # Errors
    /// A layer fails.
    pub fn finding_growth(
        &self,
        at: &Revision<'_>,
        paths: &[RepoPath],
        changed: &[PartKey],
        after: TaskId,
        tasks: &impl PlanTasks,
    ) -> Result<(Growth, bool), ScheduleError> {
        todo!()
    }

    /// Filters `paths` to those written by another tile of `task`'s own deliverable and layer
    /// (`stage == own_tile.stage()`) OR by a cross-kind stage whose layer takes findings and is
    /// not structurally downstream of `task` (such as test-first `deliver.verify`'s `adapters`
    /// when `bodies` reports a test/adapter discrepancy) or rules ahead of it, whose unit is not
    /// held, excluding paths already covered by `grant`.
    #[must_use]
    pub fn same_deliverable_sibling_paths(
        &self,
        paths: &[RepoPath],
        task: TaskId,
        grant: &[fair_base::RepoEntry],
        tasks: &impl PlanTasks,
    ) -> Vec<RepoPath> {
        todo!()
    }

    /// Whether `path` is an actual `outputs` write (not an `extra_grants`-only path) of a non-own
    /// tile in `task`'s own stage or an unheld cross-kind `takes_findings` stage respecting the
    /// `runs_docs` boundary, so `rows_of` will deliver a reported row citing `path` to that owner.
    #[must_use]
    pub fn has_written_seam_owner(
        &self,
        path: &RepoPath,
        task: TaskId,
        tasks: &impl PlanTasks,
    ) -> bool {
        todo!()
    }

    /// Filters `paths` to those written as actual `outputs` (never `extra_grants`-only) by another
    /// tile that has not yet started working (either currently `Waiting` in `tasks` or newly woken
    /// / born in accept-time `growth`), whose stage takes findings, is unheld, belongs to the same
    /// deliverable or a different layer kind, and respects the `runs_docs` boundary (a doc-only
    /// stage never auto-clears a non-doc stage's code finding), excluding paths already covered by
    /// `grant`.
    #[must_use]
    pub fn intra_change_followup_paths(
        &self,
        paths: &[RepoPath],
        task: TaskId,
        grant: &[fair_base::RepoEntry],
        growth: &Growth,
        tasks: &impl PlanTasks,
    ) -> Vec<RepoPath> {
        todo!()
    }

    /// Candidate non-own sibling/upstream tile keys that [`Self::upstream_growth`] would target for
    /// `paths` raised by `task`.
    #[must_use]
    pub fn candidate_tiles_for_paths(
        &self,
        paths: &[RepoPath],
        task: TaskId,
        tasks: &impl PlanTasks,
    ) -> BTreeSet<TileKey> {
        todo!()
    }

    /// Whether `target_unit` on `target_tile` structurally depends on `task` (directly via
    /// token `needs`/`gives`, cross-tile reads, or an existing wait-graph edge from an open task
    /// on `target_tile` to `task`), so blocking `task` on `target_tile` would form a cycle.
    fn is_unit_downstream_of_task(
        &self,
        target_stage: &Stage,
        target_unit: &UnitKey,
        target_tile: &PlanTile,
        own_tile: &PlanTile,
        task: TaskId,
        tasks: &impl PlanTasks,
    ) -> bool {
        todo!()
    }

    /// Grows (or identifies already-open) upstream/sibling tasks for deliverables writing `paths`
    /// that blocked `blocked`, skipping tiles in `already_grew`. Checks the wait graph for direct
    /// or transitive cycles — including structural dependencies that would link newly woken
    /// already-settled tiles back to `blocked` — BEFORE returning `UpstreamPlan::Ready` so no task
    /// is ever minted on a cycle. A tile whose open tasks all wait on `blocked` takes its turn as
    /// `turn` says.
    ///
    /// # Errors
    /// A layer fails.
    pub fn upstream_growth(
        &self,
        at: &Revision<'_>,
        paths: &[RepoPath],
        blocked: TaskId,
        turn: OwnerTurn,
        already_grew: &BTreeSet<TileKey>,
        tasks: &impl PlanTasks,
    ) -> Result<UpstreamPlan, ScheduleError> {
        todo!()
    }

    /// Adds post-accept `Found` wakes for sibling tiles owning `paths` after `after` lands,
    /// sharing candidate selection with [`Self::upstream_growth`]. Used when running the cited
    /// sibling before `after` would form a dependency cycle because the sibling structurally
    /// depends on `after`, while `after` itself passed and can land first.
    pub fn add_downstream_sibling_wakes(
        &self,
        paths: &[RepoPath],
        after: TaskId,
        tasks: &impl PlanTasks,
        grows: &mut Grows,
    ) -> bool {
        todo!()
    }

    /// Adds post-accept `Found` wakes after `after` when every path in `paths` resolves to at
    /// least one non-own, unheld sibling tile admitted by `allow_tile`, returning the woken tiles.
    /// Returns `None` without mutating `grows` if `paths` is empty or any path has no admitted
    /// sibling tile.
    pub fn add_all_downstream_sibling_wakes(
        &self,
        paths: &[RepoPath],
        after: TaskId,
        tasks: &impl PlanTasks,
        allow_tile: impl Fn(&TileKey) -> bool,
        grows: &mut Grows,
    ) -> Option<Vec<TileKey>> {
        todo!()
    }

    /// Resolves `paths` to non-own, unheld `(tile, unit)` pairs on `takes_findings` stages via
    /// [`Self::upstream_candidates`].
    fn candidate_tile_units(
        &self,
        paths: &[RepoPath],
        own_stage: Option<&Stage>,
        own_tile: Option<&TileKey>,
    ) -> Vec<(TileKey, UnitKey)> {
        todo!()
    }

    /// Picks the stage units that should absorb a finding on `path` raised by `blocked_stage`:
    /// prefers a sibling tile of the same stage that writes `path` (or grants `path` when no unit
    /// of that stage declares `path` in `outputs`), then a `runs_docs` granter when
    /// `blocked_stage` runs docs, falling back to declaring writers.
    fn upstream_candidates<'a>(
        &'a self,
        blocked_stage: Option<&'a Stage>,
        own_tile: Option<&TileKey>,
        path: &RepoPath,
    ) -> Vec<(&'a Stage, &'a UnitKey)> {
        todo!()
    }

    /// Makes waiting task `task` wait on each task in `deps`, checking for cycles before adding any
    /// edge.
    ///
    /// # Errors
    /// Returns the shortest cycle path if any edge `task -> dep` would close a cycle.
    pub fn wait_on(
        &mut self,
        task: TaskId,
        deps: &[TaskId],
        tasks: &mut impl PlanTasksMut,
    ) -> Result<(), Vec<TaskId>> {
        todo!()
    }

    /// Queues `TaskWhy::Found` wakes ordered AFTER `after` for tiles of `target_stage` that own
    /// missing-coverage outputs (matching `deliverable_entry` or paths cited in `missing_lines`,
    /// or the sole tile of `target_stage` when it has only one tile). Returns `true` when at least
    /// one tile was queued so the submitting `after` task can defer `verify.coverage_missing`
    /// instead of deadlocking on unowned adapter coverage.
    pub fn add_stage_missing_coverage_wakes(
        &self,
        target_stage: &StageKey,
        deliverable_entry: Option<&fair_base::RepoEntry>,
        missing_lines: &[String],
        after: TaskId,
        grows: &mut Grows,
    ) -> bool {
        todo!()
    }

    /// When every path in `paths` is written by a cross-kind stage that takes findings (such as
    /// test-first `deliver.verify` `adapters` writing `<crate>/src/verify_*.rs` or `tests/*.rs`),
    /// queues one `TaskWhy::Found` wake on each of those tiles, holding every unit that writes one
    /// of `paths`, ordered AFTER `after` so `after` can accept its new shapes first and the
    /// cross-kind stage updates its files against the new shapes.
    pub fn add_cross_kind_finding_wakes(
        &self,
        paths: &[RepoPath],
        stage: &Stage,
        after: TaskId,
        grows: &mut Grows,
    ) -> bool {
        todo!()
    }

    /// Adds a shape wake for `unit` of `stage` after `after` to `grows`, returning `false` without adding if the unit is held.
    pub fn add_shape_wake(
        &self,
        grows: &mut Grows,
        stage: &Stage,
        unit: &UnitKey,
        shapes: &[ShapeMoved],
        after: TaskId,
    ) -> bool {
        todo!()
    }

    /// Adds reread works, born units, units gaining changed parts from `now` (and `own`, if reread), and units of `now` that no task of `tasks` holds and that their layer finds unrealized over `result`, the revision `now` was read at, to `grows`, skipping held units: the files a result places nodes in grow into the change that placed them.
    ///
    /// # Errors
    /// A layer fails.
    pub fn add_rereads(
        &self,
        grows: &mut Grows,
        (now, result): (&Works, &Revision<'_>),
        own: Option<(&Stage, Work)>,
        (why, after): (TaskWhy, TaskId),
        tasks: &impl PlanTasks,
    ) -> Result<(), ScheduleError> {
        todo!()
    }

    /// Adds reread work, newly appearing units, and wakes for existing non-held units of `stage`
    /// whose `inputs` digest changed relative to the plan's recorded work after `after` mutated
    /// files in `stage`'s deliverable.
    pub fn add_input_change_wakes(
        &self,
        grows: &mut Grows,
        stage: &Stage,
        now: Work,
        after: TaskId,
        tasks: &impl PlanTasks,
    ) {
        todo!()
    }

    /// Wakes each of `units`, the units the task `after` of `stage` carried, whose inputs its result moved, as `stage` reads `now` over `result`, by the rule [`Plan::add_input_change_wakes`] also reads, while its layer still finds it unrealized there and no waiting task of the change holds it already: the unit's next step joins the change after `after`.
    ///
    /// # Errors
    /// The layer fails.
    pub fn add_step_wakes(
        &self,
        grows: &mut Grows,
        (stage, now): (&Stage, Work),
        units: &[UnitKey],
        (after, result): (TaskId, &Revision<'_>),
        tasks: &impl PlanTasks,
    ) -> Result<(), ScheduleError> {
        todo!()
    }

    /// Wakes each unit of `stage` that `takes` takes, the plan records and `now` holds, which no person holds and whose inputs moved, on each tile of it where no carry task of it waits on `after` already: whether it woke one.
    fn wake_moved(
        &self,
        grows: &mut Grows,
        (stage, now): (&Stage, &Work),
        after: TaskId,
        tasks: &impl PlanTasks,
        takes: impl Fn(&UnitKey) -> bool,
    ) -> bool {
        todo!()
    }

    /// Moves every stage in `now` that reads differently than this plan has it.
    pub fn reread_all(&mut self, now: &Works) {
        todo!()
    }

    /// `grows` read over `at`, the revision it was found over, with what each unit it reads anew, wakes or brings into being and each unit of a task of `tasks` that has not started gives and needs: the growth [`Plan::grow`] applies.
    ///
    /// # Errors
    /// A layer fails.
    pub fn grown(
        &self,
        at: &Revision<'_>,
        grows: Grows,
        tasks: &impl PlanTasks,
    ) -> Result<Growth, ScheduleError> {
        todo!()
    }

    /// Applies `growth` to the plan of `tasks`: each stage moved to what it reads anew, a tile and a waiting task for each share of the units brought into being within their layer's task room, each wake joined to a task of its tile that has not started and holds its units or has room for them, or added as a task that waits, and each task the growth touched ordered by the plan's one rule, but for a task woken ahead of another, which keeps no wait on that one or on a task that waits on it. Gives the tasks woken.
    pub fn grow(&mut self, growth: Growth, tasks: &mut impl PlanTasksMut) -> Vec<TaskId> {
        todo!()
    }

    /// Whether `unit` needs a content token produced by another unit of `stage` that distinguishes
    /// it from sibling units in `tile_units` (requiring isolation into its own task share).
    fn unit_isolates_in_tile(
        &self,
        stage: &Stage,
        stage_work: Option<&Work>,
        tile_units: &[UnitKey],
        unit: &UnitKey,
    ) -> bool {
        todo!()
    }

    /// The task `wake` joins or adds, waiting on what the wake names. A task that held a unit of the wake and has no room for it gives it up, with the changed parts only it reads.
    fn woken(&self, mut wake: Wake, tasks: &mut impl PlanTasksMut) -> Woke {
        todo!()
    }

    /// The waiting tasks of `wake`'s tile that a wake may join: narrow carries (plus waiting
    /// `follows` placeholders when an `InputsChanged` wake identifies the exact stale units).
    fn joinable<'t>(wake: &Wake, tasks: &'t impl PlanTasks) -> Vec<(TaskId, &'t Task)> {
        todo!()
    }

    /// `wake` as wakes whose units one waiting task holds at most, so [`Plan::woken`] leaves no unit in two tasks: the first task that holds units of it keeps the ones no task holds beside its own, and each further one takes its own.
    fn by_holder(mut wake: Wake, tasks: &impl PlanTasks) -> Vec<Wake> {
        todo!()
    }

    /// The joinable task that holds a unit of `wake` already.
    fn holder(wake: &Wake, tasks: &impl PlanTasks) -> Option<TaskId> {
        todo!()
    }

    /// The task `wake` joins, if any: the joinable task that holds a unit of the wake while the wake's units are all it holds, or stay within its layer's task room there and it does not wait on the task the wake runs ahead of; else the first other joinable task that does not wait on that one and that they stay within the room of, by what `unrealized` counts each unit must newly write. A wake that adds no node joins the first.
    fn join_target(
        &self,
        wake: &Wake,
        tasks: &impl PlanTasks,
        unrealized: &UnrealizedUnits,
    ) -> Option<TaskId> {
        todo!()
    }

    /// Takes `wake`'s units out of task `holder` of `tasks`, with the changed parts only those units read: the parts it gives up.
    fn give_up(&self, holder: TaskId, wake: &Wake, tasks: &mut impl PlanTasksMut) -> Vec<PartKey> {
        todo!()
    }

    /// Adds tiles holding `born`'s units, cut by the one tiling rule, counted by `clock`, each returned with its key and units.
    fn born_tiles(&mut self, born: &Born, clock: &mut Clock) -> Vec<(TileKey, Vec<UnitKey>)> {
        todo!()
    }

    /// Orders task `id` among `tasks` using only structural dependencies (`needs_given`, batches, reworks, and cross-tile reads) without same-tile id tiebreakers, so dependency edges take precedence over creation order.
    fn link_structural(&self, id: TaskId, tasks: &mut impl PlanTasksMut) {
        todo!()
    }

    /// Orders task `id` among `tasks` by [`Plan::waits`], the one rule of a change's order: it waits on each open task it waits on, and each task that has not started that waits on it waits on it; a wait that would close a cycle is left out. Every path that adds a task or a unit's reads goes through it, so a task is ready only once each task it reads from closed.
    fn link(&self, id: TaskId, tasks: &mut impl PlanTasksMut) {
        todo!()
    }

    /// Whether task `a` of `tasks` waits on task `b`: a task of a pass's batch is waited on by each task whose work reads rows; a carry that does not follow waits on a task that gives what its units need; a task waits on an earlier task whose grant holds an output a cascade reworks that its own grant holds; else a task waits on an earlier task of its tile, a carry back on an earlier carry back, and, apart from carry backs, on a task whose tile holds a unit its tile's units wait on or follow, or on an earlier task that writes an output with it.
    fn waits(&self, a: TaskId, b: TaskId, tasks: &impl PlanTasks) -> bool {
        todo!()
    }

    fn waits_with(
        &self,
        a: TaskId,
        b: TaskId,
        tasks: &impl PlanTasks,
        same_tile_tiebreak: bool,
    ) -> bool {
        todo!()
    }

    /// Returns an empty [`Grows`] built by this plan, for callers that accumulate wakes or reorders.
    #[must_use]
    pub fn empty_grows(&self) -> Grows {
        todo!()
    }

    /// Returns a [`Grows`] marking waiting tasks of `deliverable` to re-read their layer's `order`.
    #[must_use]
    pub fn reorder_grows(&self, deliverable: NodeKey) -> Grows {
        todo!()
    }

    /// The units task `id` actually acts on for dependency checks: its `stale` units when non-empty, all units of its stage for stage-wide audit tasks whose `stale` is empty, falling back to its tile's units for `follows` and `batch` tasks.
    fn active_layer_units(&self, id: TaskId, tasks: &impl PlanTasks) -> Vec<LayerUnit> {
        todo!()
    }

    /// Whether task `b`, of tile `tile`, gives what a unit of task `a` needs, by the reads the plan keeps of their units and the content of the outputs `b` writes.
    fn needs_given(
        &self,
        a: TaskId,
        (b, tile): (TaskId, &PlanTile),
        tasks: &impl PlanTasks,
    ) -> bool {
        todo!()
    }

    /// Adds one task per batch to `tasks`, each staged under its batch's own stage, with `works`, each pass stage's work, and makes every open task of a work whose units read rows wait on them: the tasks added, which wait and run apart like any other.
    pub fn add_pass(
        &mut self,
        batches: Vec<Batch>,
        works: BTreeMap<Stage, Work>,
        tasks: &mut impl PlanTasksMut,
    ) -> Vec<TaskId> {
        todo!()
    }

    /// Whether task `id` blocks `stage` from starting or finishing its audit cycle: any non-back
    /// task belonging to `stage` or an earlier-rank stage of the same `(deliverable, kind)`.
    #[must_use]
    pub fn task_blocks_stage_audit(
        &self,
        id: TaskId,
        stage: &StageKey,
        tasks: &impl PlanTasks,
    ) -> bool {
        todo!()
    }

    /// Whether every non-back task in `tasks` belonging to `stage` or an earlier-rank stage of the
    /// same `(deliverable, kind)` is closed.
    #[must_use]
    pub fn stage_ready_for_audit(&self, stage: &StageKey, tasks: &impl PlanTasks) -> bool {
        todo!()
    }

    /// Stages in this plan that opted into post-carry auditing and currently hold an open
    /// non-audit forward-carry task in `tasks`.
    #[must_use]
    pub fn open_auditing_carry_stages(&self, tasks: &impl PlanTasks) -> BTreeSet<StageKey> {
        todo!()
    }

    /// Filters `ready` to tasks not blocked by any stage in `pending_stages`, adding provisional
    /// `task -> stage` barriers in deterministic `(TaskId, StageKey)` order over open `TaskGraph`
    /// edges plus virtual `stage -> open stage task` edges only when the barrier does not close a
    /// cycle.
    #[must_use]
    pub fn unblocked_ready(
        &self,
        mut ready: Vec<TaskId>,
        pending_stages: &BTreeSet<StageKey>,
        tasks: &impl PlanTasks,
    ) -> Vec<TaskId> {
        todo!()
    }

    /// Pending stage indices (other than `id`'s own stage) that `id` depends on via `TaskGraph`
    /// upstream edges or structural layer reads/tokens, in sorted stage index order.
    fn pending_dep_stages(
        &self,
        id: TaskId,
        stages: &[&StageKey],
        stage_index: &BTreeMap<&StageKey, usize>,
        tasks: &impl PlanTasks,
    ) -> Vec<usize> {
        todo!()
    }

    /// Whether `id` depends on `stage` either through existing `TaskGraph` dependencies or through
    /// structural layer reads/tokens.
    fn task_depends_on_stage(&self, id: TaskId, stage: &Stage, tasks: &impl PlanTasks) -> bool {
        todo!()
    }

    /// Whether `id` structurally depends on `stage` via `waits_on`/`follows` reads or `needs`/`gives`
    /// tokens (catching tasks grown after earlier tasks of `stage` already closed and audit tasks
    /// whose synthetic batch tile has no tile-level units).
    fn task_structurally_depends_on_stage(
        &self,
        id: TaskId,
        stage: &Stage,
        tasks: &impl PlanTasks,
    ) -> bool {
        todo!()
    }

    /// Wires each newly added audit task of `stage` as a dependency of every waiting non-audit
    /// carry task in `stage` and every waiting task outside `stage` that depends (directly,
    /// transitively, or structurally) on `stage`, skipping any edge that would close a cycle.
    fn wire_downstream_after_audit(
        &self,
        stage: &Stage,
        audit_tasks: &[TaskId],
        tasks: &mut impl PlanTasksMut,
    ) {
        todo!()
    }

    /// Adds a read-only adversarial critic task for `stage` on a fresh synthetic tile (scoped by
    /// `tag`, `round`, and `pass`) so it always launches in a brand-new worker session isolated
    /// from prior tasks and prior audit rounds, wiring it ahead of waiting same-stage carry tasks
    /// and downstream tasks that depend on `stage`.
    pub fn add_audit_critic(
        &mut self,
        stage: &StageKey,
        tag: &str,
        round: u32,
        pass: u32,
        consolidator_passes: u32,
        tasks: &mut impl PlanTasksMut,
    ) -> Option<TaskId> {
        todo!()
    }

    /// Adds one finding-scoped cross-tile consolidator task per cluster in `clusters` for `stage`,
    /// each on a fresh synthetic tile (scoped by `tag`, `round`, `pass`, and cluster index) with
    /// `stale` set to the stage's module units covering its cluster files and sequential `deps`
    /// for any `wait_on` edges, wiring each added consolidator ahead of waiting same-stage carry
    /// tasks and downstream tasks that depend on `stage`.
    pub fn add_audit_consolidators(
        &mut self,
        stage: &StageKey,
        tag: &str,
        round: u32,
        pass: u32,
        clusters: Vec<ConsolidatorCluster>,
        tasks: &mut impl PlanTasksMut,
    ) -> Vec<TaskId> {
        todo!()
    }

    /// Whether tasks `a` and `b` of `tasks` both hold in their grants an output the plan's cascade reworks: the writers of a reworked output across stages, where [`write_together`] orders the writers of one output within a stage.
    fn rework_together(&self, a: TaskId, b: TaskId, tasks: &impl PlanTasks) -> bool {
        todo!()
    }

    /// The units task `id` of `tasks` writes, each with its stage.
    fn layer_units_of(&self, id: TaskId, tasks: &impl PlanTasks) -> Vec<LayerUnit> {
        todo!()
    }

    /// Whether `now`, `stage`'s work over newer files, reads other than the plan has it, or states a unit it lacks.
    fn rereads(&self, stage: &Stage, now: &Work) -> bool {
        todo!()
    }

    /// The units `now`, `stage`'s work over newer files, states that the plan's work lacks: those a result's rows brought into being.
    fn born(&self, stage: &Stage, now: &Work) -> Vec<UnitKey> {
        todo!()
    }

    /// Each unit of `stage` that reads in `now`, its work read again over a result whose rows wake the work by [`RowUse::Wakes`], a part the change asks to carry it did not read in the plan, with those parts: the one way a result's rows wake a unit.
    fn gained(&self, stage: &Stage, now: &Work) -> Vec<(UnitKey, Vec<PartKey>)> {
        todo!()
    }

    /// Moves what each unit of `stage` reads, and its inputs, to what `now` says.
    fn reread(&mut self, stage: &Stage, now: &Work) {
        todo!()
    }

    /// The tiles as the next plan settles them: its own, over the tiles of `before` of each live stage it cut no tile of, as a pass's plan cuts none of the stages it plans, pruning tiles of removed stages. A tile of no units, such as an audit's or a batch's, cuts nothing of its stage.
    #[must_use]
    pub fn settled(&self, before: &[SettledTile]) -> Vec<SettledTile> {
        todo!()
    }
}

/// Extra woken units, reread stage works, and joined wake shapes passed when evaluating reads for a growth.
struct ReadOverlay<'a> {
    woken: &'a [((Stage, UnitKey), Vec<ShapeMoved>)],
    rereads: &'a [(Stage, Work)],
    joined_shapes: &'a [(TaskId, Vec<ShapeMoved>)],
}

impl ReadOverlay<'_> {
    /// An empty overlay for initial planning and restore.
    fn empty() -> Self {
        todo!()
    }
}

impl Plan {
    /// What each layer's `order` says of the units of `ids` among `tasks` and of `overlay.woken`, and the full set of units evaluated.
    fn reads_of(
        &self,
        at: &Revision<'_>,
        overlay: &ReadOverlay<'_>,
        indexes: &BTreeMap<KindName, &Index>,
        tasks: &impl PlanTasks,
        ids: Vec<TaskId>,
    ) -> Result<(BTreeMap<LayerUnit, Reads>, BTreeSet<LayerUnit>), ScheduleError> {
        todo!()
    }
}

/// Adds to `into` each of `more` it does not hold.
fn merge<T: PartialEq>(into: &mut Vec<T>, more: Vec<T>) {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::time::Duration;

    use fair_base::{InDeliverable, Name, PartKey, RepoDir, RepoEntry, RepoPath};
    use fair_form::Whole;
    use fair_lang::{
        CodeFolder, Covering, DeliverableOf, FieldType, KindDecl, KindField, KindName, LayerName,
    };
    use fair_layer::{
        AnyKind, Audits, BriefText, CriticFinding, Direction, Layer, LayerError, LayerFacts, Over,
        PartRead, RunsTasks, Steps, Target, TargetKind, TaskOver, Token, UnitKey, Units,
    };
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{Folder, GitCaller, Identity, Opening};
    use fair_propagate::{CarryRecord, Edited, LayerUnit, Layers, Works};
    use fair_ties::TiesEdit;

    use super::{
        ConsolidatorCluster, Grows, NewTasks, Plan, PlanAsk, PlanTasks, PlanTasksMut, TaskId,
        TaskSlot, Wake,
    };
    use fair_layer::TaskWhy;
    use fair_layer::engine::StageKey;

    static ADOPTED: KindField = KindField {
        name: fair_base::fixed!(Name, "adopted"),
        ty: FieldType::bool(false),
        about: "whether the deliverable runs post-bodies audits",
    };

    static PKG_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "pkg"),
        about: "test package deliverable for schedule audit tests",
        fields: &[&ADOPTED],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    struct PkgShape {
        folder: RepoDir,
        adopted: bool,
        nodes: Vec<(fair_base::NodeKey, String)>,
    }

    fn pkg_shape(over: &Over<'_>, own: DeliverableOf<'_, CodeFolder, Covering>) -> PkgShape {
        todo!()
    }

    struct BodiesLayer(LayerFacts);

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
    }

    impl RunsTasks<PkgShape> for BodiesLayer {}

    impl Audits<PkgShape> for BodiesLayer {
        fn audits(&self, _over: &Over<'_>, shape: &PkgShape) -> bool {
            todo!()
        }

        fn consolidator_path(&self, _over: &Over<'_>, shape: &PkgShape, path: &RepoPath) -> bool {
            todo!()
        }

        fn critic_brief(
            &self,
            _over: &Over<'_>,
            _shape: &PkgShape,
            _pass: u32,
            _brief: &mut BriefText,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn consolidator_brief(
            &self,
            _over: &Over<'_>,
            _shape: &PkgShape,
            _pass: u32,
            _files: &[RepoPath],
            _findings: &[CriticFinding],
            _brief: &mut BriefText,
        ) -> Result<(), LayerError> {
            todo!()
        }
    }

    struct DownstreamLayer {
        facts: LayerFacts,
        dir_prefix: &'static str,
        ext: &'static str,
        waits_layer: LayerName,
        waits_prefix: &'static str,
        waits_ext: &'static str,
    }

    impl Layer for DownstreamLayer {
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

    impl RunsTasks<PkgShape> for DownstreamLayer {}

    struct SkeletonLayer(LayerFacts);

    impl Layer for SkeletonLayer {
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

    impl RunsTasks<PkgShape> for SkeletonLayer {}

    static CHECKED_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "checked"),
        about: "test deliverable of another kind, whose stage takes findings",
        fields: &[&ADOPTED],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    struct TestTarget {
        with_skeleton: bool,
        with_downstream: bool,
        /// The size of a bodies tile, whose tasks hold one unit each.
        room: usize,
    }

    impl Target for TestTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    struct PlanFixture {
        _scratch: Scratch,
        layers: Layers,
        folder: Folder,
        plan: Plan,
        tasks: NewTasks,
    }

    impl PlanFixture {
        fn build(files: &[(&str, &str)], with_downstream: bool) -> Self {
            todo!()
        }

        fn build_with(files: &[(&str, &str)], with_skeleton: bool, with_downstream: bool) -> Self {
            todo!()
        }

        /// The plan of `files` whose bodies tiles hold every unit of their stage.
        fn whole_tiles(files: &[(&str, &str)]) -> Self {
            todo!()
        }

        fn of(files: &[(&str, &str)], target: TestTarget) -> Self {
            todo!()
        }

        fn tasks_in(&self, deliv_dir: &str, layer_name: &str) -> Vec<TaskId> {
            todo!()
        }

        fn stage_key(&self, deliv_name: &str, layer_name: &str) -> StageKey {
            todo!()
        }

        fn close(&mut self, id: TaskId) {
            todo!()
        }

        fn wake_unit(&mut self, id: TaskId, rel: &str) -> Vec<TaskId> {
            todo!()
        }

        /// The task of each waiting task that holds `rel`.
        fn holding(&self, rel: &str) -> Vec<TaskId> {
            todo!()
        }

        /// The units of `alpha`'s one tile as two waiting tasks, the second as a wake adds it while the first runs.
        fn halves(&mut self) -> [TaskId; 2] {
            todo!()
        }

        fn wake_units(&mut self, id: TaskId, rels: &[&str]) -> Vec<TaskId> {
            todo!()
        }
    }

    #[test]
    fn a_wake_of_units_two_waiting_tasks_hold_leaves_each_unit_in_one() {
        todo!()
    }

    #[test]
    fn a_finding_on_two_files_of_one_tile_wakes_the_unit_of_each() {
        todo!()
    }

    #[test]
    fn a_carry_waits_on_an_earlier_import_of_its_tile_that_needs_what_it_writes() {
        todo!()
    }

    #[test]
    fn an_audit_keeps_the_settled_tiles_of_the_stage_it_reads() {
        todo!()
    }

    fn dummy_cluster(paths: &[&str], wait_on: Vec<usize>) -> ConsolidatorCluster {
        todo!()
    }

    const TWO_PKG_FILES: &[(&str, &str)] = &[
        ("design/project.fair", "# fair 1.0\n"),
        (
            "design/alpha/alpha.fair",
            "# fair\nvia deliver.pkg { path = \"../alpha\", adopted = true }\nenum a1 = x | y\nenum a2 = p | q\n",
        ),
        (
            "design/beta/beta.fair",
            "# fair\nvia deliver.pkg { path = \"../beta\", adopted = false }\nenum b1 = m | n\n",
        ),
    ];

    #[test]
    fn stage_audit_queries_scope_closure_and_downstream_gating_per_stage() {
        todo!()
    }

    #[test]
    fn add_audit_critic_and_consolidators_wire_direct_and_transitive_downstream_without_cycles() {
        todo!()
    }

    #[test]
    fn unblocked_ready_skips_task_that_open_stage_task_waits_on() {
        todo!()
    }

    #[test]
    fn unblocked_ready_breaks_direct_two_stage_cross_dep_deadlock() {
        todo!()
    }

    #[test]
    fn unblocked_ready_breaks_mediated_two_stage_cross_dep_deadlock() {
        todo!()
    }

    #[test]
    fn add_audit_tasks_preserves_behavior_when_no_downstream_stage_exists() {
        todo!()
    }

    #[test]
    fn grow_links_newly_woken_downstream_task_behind_open_audit_task() {
        todo!()
    }

    #[test]
    fn same_stage_wake_and_upstream_growth_serialize_behind_open_consolidator() {
        todo!()
    }

    #[test]
    fn stage_ready_for_audit_waits_for_earlier_rank_same_deliverable_stage() {
        todo!()
    }

    #[test]
    fn of_works_populates_auditing_stages_and_consolidator_respects_upstream_audit() {
        todo!()
    }

    #[test]
    fn audit_critic_and_consolidator_wait_on_open_upstream_carry_tasks() {
        todo!()
    }
}
