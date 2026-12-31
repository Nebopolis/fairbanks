use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_base::{Clock, NodeKey, PartKey, PartVersion, RepoPath, Versioned};
use fair_lang::{Described, Presence};
use fair_layer::engine::{Batch, Made as _, Revision, Stage, StageKey, StatedUnit as _};
use fair_layer::{
    CriticFinding, Direction, OrderFacts, Reads, Runs, ShapeMoved, TaskFacts, TaskWhy, Token,
    UnitKey, Unrealized,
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
        Task {
            tile,
            stale,
            deps: Vec::new(),
            follows: false,
            direction,
            changed: Vec::new(),
            fresh: false,
            forced: Vec::new(),
            why: vec![why],
            shapes: Vec::new(),
            wide: false,
            batch: None,
            audit: None,
        }
    }

    /// The design nodes the change asks it to carry, each a keyed section node of its changed parts.
    pub fn changed_nodes(&self) -> impl Iterator<Item = fair_base::NodeKey> + '_ {
        self.changed.iter().filter_map(PartKey::node)
    }

    /// It holds no stale unit and follows an upstream task.
    #[must_use]
    pub fn follows(&self) -> bool {
        self.follows
    }

    /// Which way it moves content.
    #[must_use]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Why the plan gave it work.
    #[must_use]
    pub fn why(&self) -> &[TaskWhy] {
        &self.why
    }

    /// The batch of a pass it decides, for a pass's task.
    #[must_use]
    pub fn batch(&self) -> Option<&Batch> {
        self.batch.as_ref()
    }

    /// The key of the tile this task belongs to.
    #[must_use]
    pub fn tile_key(&self) -> &TileKey {
        &self.tile
    }

    /// The post-carry audit or finding-scoped consolidator payload, when this task is one.
    #[must_use]
    pub fn audit(&self) -> Option<&AuditTask> {
        self.audit.as_ref()
    }

    /// Whether its accepted result, which `wrote` a file or none, opens its stage's audit: a carry that writes its units fresh and is no audit's task. A carry over code that stood changes only what its change edited, which a whole-crate audit would widen.
    #[must_use]
    pub fn earns_audit(&self, wrote: bool) -> bool {
        wrote && self.direction == Direction::Carry && self.fresh && self.audit.is_none()
    }

    /// Builds the plan-owned fields of `TaskFacts` for this task over `units` and `parts`.
    #[must_use]
    pub fn facts<'a>(&'a self, units: &'a [UnitKey], parts: &'a [UnitKey]) -> TaskFacts<'a> {
        let mut facts = TaskFacts::made((units, self.direction));
        facts.parts = parts;
        facts.stale = &self.stale;
        facts.changed = &self.changed;
        facts.fresh = self.fresh;
        facts.forced = &self.forced;
        facts.shapes = &self.shapes;
        facts.wide = self.wide;
        facts.why = &self.why;
        facts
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
        let mut graph = TaskGraph::default();
        for (id, task, slot) in entries {
            graph.next_id = graph.next_id.max(id.0.saturating_add(1));
            graph.tiles.insert(id, task.tile.clone());
            graph.deps.insert(id, task.deps.clone());
            for &dep in &task.deps {
                graph.dependents.entry(dep).or_default().insert(id);
            }
            match slot {
                TaskSlot::Waiting => {
                    graph.waiting.insert(id);
                    graph
                        .waiting_by_tile
                        .entry(task.tile.clone())
                        .or_default()
                        .insert(id);
                    graph.open.insert(id);
                }
                TaskSlot::Active => {
                    graph.open.insert(id);
                }
                TaskSlot::Closed => {}
            }
        }
        let waiting: Vec<TaskId> = graph.waiting.iter().copied().collect();
        for id in waiting {
            graph.refresh_ready(id);
        }
        graph
    }

    /// Updates `id`'s lifecycle slot and refreshes readiness for `id` and any dependents whose blocker state changed.
    pub fn set_slot(&mut self, id: TaskId, slot: TaskSlot) {
        let Some(tile) = self.tiles.get(&id).cloned() else {
            return;
        };
        let was_open = self.open.contains(&id);
        let is_waiting = matches!(slot, TaskSlot::Waiting);
        let is_open = !matches!(slot, TaskSlot::Closed);
        if is_waiting {
            self.waiting.insert(id);
            self.waiting_by_tile.entry(tile).or_default().insert(id);
        } else {
            self.waiting.remove(&id);
            if let Some(set) = self.waiting_by_tile.get_mut(&tile) {
                set.remove(&id);
                if set.is_empty() {
                    self.waiting_by_tile.remove(&tile);
                }
            }
        }
        if is_open {
            self.open.insert(id);
        } else {
            self.open.remove(&id);
        }
        self.refresh_ready(id);
        if was_open != is_open {
            let dependents: Vec<TaskId> = self
                .dependents
                .get(&id)
                .into_iter()
                .flatten()
                .copied()
                .collect();
            for dependent in dependents {
                self.refresh_ready(dependent);
            }
        }
    }

    /// Tasks ready to step (waiting with every dependency closed), in id order, in O(|ready|).
    #[must_use]
    pub fn ready_ids(&self) -> Vec<TaskId> {
        self.ready.iter().copied().collect()
    }

    /// The tasks of `among` that wait on nothing but closed tasks and one another, in id order, so one read can take them together.
    #[must_use]
    pub fn ready_together(&self, among: &BTreeSet<TaskId>) -> Vec<TaskId> {
        let held_back = |id: TaskId| {
            (self.upstream(id).iter()).any(|on| self.open.contains(on) && !among.contains(on))
        };
        (among.iter().copied())
            .filter(|id| self.waiting.contains(id) && !held_back(*id))
            .collect()
    }

    /// Whether every task in the graph is closed, in O(1).
    #[must_use]
    pub fn all_closed(&self) -> bool {
        self.open.is_empty()
    }

    /// Unclosed task ids in id order, in O(1).
    #[must_use]
    pub fn open_ids(&self) -> &BTreeSet<TaskId> {
        &self.open
    }

    /// Whether task `id` waits on task `on`, directly or through tasks between.
    #[must_use]
    pub fn waits_on(&self, id: TaskId, on: TaskId) -> bool {
        self.upstream(id).contains(&on)
    }

    /// If adding a wait edge `from -> to` (`from` waits on `to`) would form a cycle in the wait
    /// graph (direct `A <-> B` or transitive `A -> B -> C -> A`), returns the shortest cycle path
    /// `[from, to, ..., from]` in deterministic order.
    #[must_use]
    pub fn cycle_path(&self, from: TaskId, to: TaskId) -> Option<Vec<TaskId>> {
        if from == to {
            return Some(vec![from, to]);
        }
        let mut queue = std::collections::VecDeque::new();
        let mut prev: BTreeMap<TaskId, TaskId> = BTreeMap::new();
        let mut visited: BTreeSet<TaskId> = BTreeSet::new();
        visited.insert(to);
        queue.push_back(to);
        while let Some(curr) = queue.pop_front() {
            let Some(nexts) = self.deps.get(&curr) else {
                continue;
            };
            for &next in nexts {
                if next == from {
                    let mut chain = vec![from];
                    let mut cursor = curr;
                    while cursor != to {
                        chain.push(cursor);
                        let Some(&parent) = prev.get(&cursor) else {
                            break;
                        };
                        cursor = parent;
                    }
                    chain.push(to);
                    chain.push(from);
                    chain.reverse();
                    return Some(chain);
                }
                if visited.insert(next) {
                    prev.insert(next, curr);
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// Mints the next monotonically increasing [`TaskId`].
    fn mint_id(&mut self) -> TaskId {
        let id = TaskId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Registers a newly minted waiting task into all graph indices.
    fn register(&mut self, id: TaskId, tile: TileKey, deps: Vec<TaskId>) {
        self.next_id = self.next_id.max(id.0.saturating_add(1));
        for &dep in &deps {
            self.dependents.entry(dep).or_default().insert(id);
        }
        self.waiting.insert(id);
        self.waiting_by_tile
            .entry(tile.clone())
            .or_default()
            .insert(id);
        self.open.insert(id);
        self.tiles.insert(id, tile);
        self.deps.insert(id, deps);
        self.refresh_ready(id);
    }

    /// Records that `id` gained a dependency on `dep` and refreshes `id`'s readiness.
    fn add_dep(&mut self, id: TaskId, dep: TaskId) {
        let entry = self.deps.entry(id).or_default();
        if !entry.contains(&dep) {
            entry.push(dep);
            entry.sort_unstable();
        }
        self.dependents.entry(dep).or_default().insert(id);
        self.refresh_ready(id);
    }

    /// Removes `dep` from `id`'s dependencies and refreshes `id`'s readiness.
    fn remove_dep(&mut self, id: TaskId, dep: TaskId) {
        if let Some(entry) = self.deps.get_mut(&id) {
            entry.retain(|d| *d != dep);
        }
        if let Some(dependents) = self.dependents.get_mut(&dep) {
            dependents.remove(&id);
        }
        self.refresh_ready(id);
    }

    /// Recomputes whether `id` is in `self.ready`.
    fn refresh_ready(&mut self, id: TaskId) {
        let is_ready = self.waiting.contains(&id)
            && self.deps.get(&id).is_none_or(|deps| {
                deps.iter()
                    .all(|dep| !self.tiles.contains_key(dep) || !self.open.contains(dep))
            });
        if is_ready {
            self.ready.insert(id);
        } else {
            self.ready.remove(&id);
        }
    }

    /// All waiting task ids on `tile`, in id order.
    #[must_use]
    pub fn waiting_on_tile(&self, tile: &TileKey) -> Vec<TaskId> {
        self.waiting_by_tile
            .get(tile)
            .into_iter()
            .flatten()
            .copied()
            .collect()
    }

    /// All tasks `id` waits on, directly or transitively.
    /// Every task `id` waits on, directly or transitively.
    #[must_use]
    pub fn upstream(&self, id: TaskId) -> BTreeSet<TaskId> {
        let mut upstream = BTreeSet::new();
        let mut next: Vec<TaskId> = self.deps.get(&id).cloned().unwrap_or_default();
        while let Some(dep) = next.pop() {
            if upstream.insert(dep)
                && let Some(more) = self.deps.get(&dep)
            {
                next.extend(more);
            }
        }
        upstream
    }

    /// All tasks that wait (directly or transitively) on any task in `seeds`.
    fn downstream_of(&self, seeds: impl IntoIterator<Item = TaskId>) -> BTreeSet<TaskId> {
        let mut downstream = BTreeSet::new();
        let mut next: Vec<TaskId> = seeds.into_iter().collect();
        while let Some(id) = next.pop() {
            if let Some(dependents) = self.dependents.get(&id) {
                for &dependent in dependents {
                    if downstream.insert(dependent) {
                        next.push(dependent);
                    }
                }
            }
        }
        downstream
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
    let id = tasks.graph_mut().mint_id();
    tasks
        .graph_mut()
        .register(id, task.tile.clone(), task.deps.clone());
    tasks.insert(id, task);
    id
}

/// Adds a wait of `task` of `tasks` on `on`, unless it would close a cycle or `task` started: the one way a wait is added, which only the plan's order and the waits a wake names take.
fn wait(tasks: &mut impl PlanTasksMut, task: TaskId, on: TaskId) {
    let waiting = tasks.task(task).is_some() && tasks.graph().waiting.contains(&task);
    if task == on
        || !waiting
        || tasks.task(on).is_none()
        || tasks.graph().upstream(on).contains(&task)
    {
        return;
    }
    if let Some(entry) = tasks.task_mut(task)
        && !entry.deps.contains(&on)
    {
        entry.deps.push(on);
        entry.deps.sort_unstable();
        tasks.graph_mut().add_dep(task, on);
    }
}

/// Removes a wait of waiting `task` on `on` before re-linking fresh reads.
fn unwait(tasks: &mut impl PlanTasksMut, task: TaskId, on: TaskId) {
    if !tasks.graph().waiting.contains(&task) {
        return;
    }
    if let Some(entry) = tasks.task_mut(task) {
        entry.deps.retain(|d| *d != on);
    }
    tasks.graph_mut().remove_dep(task, on);
}

/// Adds a task of `tile`, holding `units`, for `why` waiting on `after`, to `tasks`: the plan's growth orders it.
fn born_task(
    tile: TileKey,
    units: Vec<UnitKey>,
    why: TaskWhy,
    after: &[TaskId],
    tasks: &mut impl PlanTasksMut,
) -> TaskId {
    let mut deps = after.to_vec();
    deps.sort_unstable();
    deps.dedup();
    add_task(
        tasks,
        Task {
            deps,
            ..Task::on(tile, units, Direction::Carry, why)
        },
    )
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
        Self {
            base,
            added: BTreeMap::new(),
            overrides: BTreeMap::new(),
            graph: base.graph().clone(),
            clock: Clock::default(),
        }
    }
}

impl<T: PlanTasks> PlanTasks for ShadowTasks<'_, T> {
    fn task(&self, id: TaskId) -> Option<&Task> {
        self.added
            .get(&id)
            .or_else(|| self.overrides.get(&id))
            .or_else(|| self.base.task(id))
    }

    fn graph(&self) -> &TaskGraph {
        &self.graph
    }
}

impl<T: PlanTasks> PlanTasksMut for ShadowTasks<'_, T> {
    fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        if self.added.contains_key(&id) {
            return self.added.get_mut(&id);
        }
        if !self.overrides.contains_key(&id) {
            let existing = self.base.task(id)?.clone();
            self.overrides.insert(id, existing);
        }
        self.overrides.get_mut(&id)
    }

    fn insert(&mut self, id: TaskId, task: Task) {
        self.added.insert(id, task);
    }

    fn graph_mut(&mut self) -> &mut TaskGraph {
        &mut self.graph
    }

    fn clock(&mut self) -> &mut Clock {
        &mut self.clock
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
        let tasks: BTreeMap<TaskId, Task> = tasks
            .into_iter()
            .enumerate()
            .map(|(at, task)| (TaskId(at), task))
            .collect();
        let graph = TaskGraph::from_tasks(
            tasks
                .iter()
                .map(|(&id, task)| (id, task, TaskSlot::Waiting)),
        );
        NewTasks {
            tasks,
            graph,
            clock: Clock::default(),
        }
    }

    /// Each task with its id, in order.
    pub fn iter(&self) -> impl Iterator<Item = (TaskId, &Task)> {
        self.tasks.iter().map(|(&id, task)| (id, task))
    }

    /// Whether it holds no task.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }
}

impl IntoIterator for NewTasks {
    type Item = (TaskId, Task);
    type IntoIter = std::collections::btree_map::IntoIter<TaskId, Task>;

    fn into_iter(self) -> Self::IntoIter {
        self.tasks.into_iter()
    }
}

impl PlanTasks for NewTasks {
    fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(&id)
    }

    fn graph(&self) -> &TaskGraph {
        &self.graph
    }
}

impl PlanTasksMut for NewTasks {
    fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.get_mut(&id)
    }

    fn insert(&mut self, id: TaskId, task: Task) {
        self.tasks.insert(id, task);
    }

    fn graph_mut(&mut self) -> &mut TaskGraph {
        &mut self.graph
    }

    fn clock(&mut self) -> &mut Clock {
        &mut self.clock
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
        match self {
            Woke::Joined(task) | Woke::Added(task) => task,
        }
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
        Self {
            rereads: Vec::new(),
            born: Vec::new(),
            wakes: Vec::new(),
            lacks: Vec::new(),
            reorder: Vec::new(),
        }
    }

    /// Whether `self` carries no scheduled rereads, born tiles, wakes, lacks, or reorders.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rereads.is_empty()
            && self.born.is_empty()
            && self.wakes.is_empty()
            && self.lacks.is_empty()
            && self.reorder.is_empty()
    }

    /// Whether `unit` of `stage`, which `tiles` hold, is born in it or wakes on one of them.
    fn has_appeared(&self, stage: &Stage, tiles: &[TileKey], unit: &UnitKey) -> bool {
        (self.born.iter()).any(|born| born.stage == *stage && born.units.contains(unit))
            || (self.wakes.iter())
                .any(|wake| tiles.contains(&wake.tile) && wake.units.contains(unit))
    }

    /// Appends every entry from `other` into `self`.
    pub fn extend_from(&mut self, other: Grows) {
        self.rereads.extend(other.rereads);
        self.born.extend(other.born);
        self.wakes.extend(other.wakes);
        self.lacks.extend(other.lacks);
        self.reorder.extend(other.reorder);
    }
}

/// What [`Grows`] adds to a plan, its new units cut into tiles whose keys are free there, with what each unit it adds and each waiting task's units give and need, read over the revision it was found over: the one value [`Plan::grow`] applies. Only [`Plan::grown`] makes one that adds anything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Growth {
    rereads: Vec<(Stage, Work)>,
    born: Vec<BornTile>,
    wakes: Vec<Wake>,
    lacks: Vec<(LayerUnit, Unrealized)>,
    reorder: Vec<NodeKey>,
    reads: BTreeMap<LayerUnit, Reads>,
    /// Units whose reads were recomputed over the wake's revision, so any absent from `reads` clear stale plan-time reads.
    evaluated: BTreeSet<LayerUnit>,
}

impl Growth {
    /// Whether it adds nothing to a plan.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rereads.is_empty()
            && self.born.is_empty()
            && self.wakes.is_empty()
            && self.reorder.is_empty()
    }

    /// Tile keys that this growth wakes as new or re-opened tasks.
    fn woken_tiles(&self) -> impl Iterator<Item = &TileKey> {
        self.wakes.iter().map(|wake| &wake.tile)
    }

    /// `(stage, unit)` pairs that this growth births as new tiles.
    fn born_units(&self) -> impl Iterator<Item = (&Stage, &UnitKey)> {
        (self.born.iter().map(|born| &born.tile))
            .flat_map(|tile| tile.units().iter().map(|unit| (tile.stage(), unit)))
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

/// One tile cut of the units of a [`Born`], with why they are carried and what each task of it waits on.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BornTile {
    tile: PlanTile,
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
    /// The units whose content stood before the change, by [`Works::stood`].
    stood: BTreeSet<LayerUnit>,
    behind: BTreeSet<LayerUnit>,
    unrealized: UnrealizedUnits,
    waits: BTreeSet<NodeKey>,
    measures: Measures,
    auditing_stages: BTreeSet<StageKey>,
}

/// The work a change needs: each stage's work cut into tiles, read once, and the order of its tasks, which only the plan sets, by its one rule (`Plan::waits`), as it is made and as it grows. Its tasks are not its own: the engine holds each task's entry with its run, and the plan reads and moves them through the table it is given ([`PlanTasks`]). Its tiles are a versioned part, saved apart as they are held, which only a pass's batches move while the change runs; its works and reads are read again on restore. Every piece is shared, so a copy of it copies nothing.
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

/// Refuses `added` where one of them has the key of a tile that differs from it, one `had` gives or one before it in `added`.
fn keys_free<'t>(
    had: impl Fn(&TileKey) -> Option<&'t PlanTile>,
    added: impl IntoIterator<Item = &'t PlanTile>,
) -> Result<(), ScheduleError> {
    let mut before: BTreeMap<&TileKey, &PlanTile> = BTreeMap::new();
    for tile in added {
        let other = had(tile.key()).or_else(|| before.insert(tile.key(), tile));
        if other.is_some_and(|other| other != tile) {
            return Err(ScheduleError(ScheduleFault::KeyTaken(tile.key().clone())));
        }
    }
    Ok(())
}

/// Builds the key-to-position and unit-to-tile-key indices over `tiles`.
fn build_tile_indices(
    tiles: &[PlanTile],
) -> (BTreeMap<TileKey, usize>, BTreeMap<LayerUnit, Vec<TileKey>>) {
    let mut by_key = BTreeMap::new();
    let mut by_unit: BTreeMap<LayerUnit, Vec<TileKey>> = BTreeMap::new();
    for (at, tile) in tiles.iter().enumerate() {
        let key = tile.key().clone();
        by_key.insert(key.clone(), at);
        let stage = tile.stage();
        for unit in tile.units() {
            by_unit
                .entry(LayerUnit::of(stage, unit.clone()))
                .or_default()
                .push(key.clone());
        }
    }
    (by_key, by_unit)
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
    /// A layer fails, or two saved tiles that differ have one key.
    pub fn restore(self, ask: &PlanAsk<'_>, tasks: &impl PlanTasks) -> Result<Plan, ScheduleError> {
        let mut works = Works::of(ask.at, &|layer| layer.runs() == Runs::Planned)?;
        if let Some(was) = ask.was {
            works.read_before(was);
        }
        let (read, _) = read_plan(ask, &works)?;
        let in_use = ask.layers.in_use();
        let mut tiles = Vec::with_capacity(self.tiles.len());
        for saved in self.tiles {
            if works.stage_of(&saved.0.stage).is_none()
                && let Some((stage, work)) = Work::at_key(ask.at, &saved.0.stage)?
            {
                works.insert(stage, work);
            }
            if let Some(tile) = saved.into_plan(in_use) {
                tiles.push(tile);
            }
        }
        keys_free(|_| None, &tiles)?;
        let (tiles_by_key, tile_index) = build_tile_indices(&tiles);
        let mut plan = Plan {
            works: Arc::new(works),
            tiles: Versioned::restored(PlanTiles { tiles }),
            tiles_by_key: Arc::new(tiles_by_key),
            tile_index: Arc::new(tile_index),
            tile_walks: Arc::new(AtomicUsize::new(0)),
            read: Arc::new(read),
            reads: Arc::new(BTreeMap::new()),
            reworks: Arc::new(ask.reworks.to_vec()),
        };
        let ids: Vec<TaskId> = tasks.graph().tiles.keys().copied().collect();
        let (reads, _) = plan.reads_of(ask.at, &ReadOverlay::empty(), tasks, ids)?;
        plan.reads = Arc::new(reads);
        Ok(plan)
    }
}

/// The sizes each stage's layer measured its units at, and what the plan reads of the design and the record, over pre-built `works`.
fn read_plan(
    ask: &PlanAsk<'_>,
    works: &Works,
) -> Result<(PlanRead, BTreeMap<PartKey, Presence>), ScheduleError> {
    let measures = Measures::of(ask.at, works, ask.settled)?;
    let presence = presence(ask.changes);
    let changed: BTreeSet<PartKey> = (presence.iter())
        .filter(|(_, presence)| !presence.is_removed())
        .map(|(key, _)| key.clone())
        .filter(|key| !ask.carried_back.contains(key))
        .collect();
    let added = (presence.iter())
        .filter(|(key, presence)| presence.is_added() && changed.contains(*key))
        .map(|(key, _)| key.clone())
        .collect();
    let unrealized = works.unrealized(ask.at, ask.waits)?;
    let quiet = match ask.behind.filter(|_| ask.quiet_behind) {
        Some(behind) => quiet(ask, works, &presence, behind, &unrealized),
        None => BTreeMap::new(),
    };
    let held = (works.iter())
        .flat_map(|(stage, work)| work.units().keys().map(move |unit| (stage, work, unit)))
        .filter(|(_, work, unit)| blocked(work, unit, ask.blocked))
        .map(|(stage, _, unit)| LayerUnit::of(stage, unit.clone()))
        .collect();
    let mut stood = BTreeSet::new();
    for (stage, work) in works.iter() {
        for unit in work.units().keys() {
            let at = LayerUnit::of(stage, unit.clone());
            if works.stood(&at, ask.record, ask.at.at().files())? {
                stood.insert(at);
            }
        }
    }
    let auditing_stages = auditing_stages_of(ask.at, works)?;
    let read = PlanRead {
        changed,
        added,
        quiet,
        held,
        stood,
        behind: ask.behind.cloned().unwrap_or_default(),
        unrealized,
        waits: ask.waits.clone(),
        measures,
        auditing_stages,
    };
    Ok((read, presence))
}

/// Stages in `works` whose layer opts into post-carry adversarial auditing at `at`.
fn auditing_stages_of(
    at: &Revision<'_>,
    works: &Works,
) -> Result<BTreeSet<StageKey>, ScheduleError> {
    let mut auditing_stages = BTreeSet::new();
    for (stage, _) in works.iter() {
        if stage.layer.has_audits()
            && let Some(stage_at) = at.stage(stage)
            && stage_at.audits().map_err(|error| {
                ScheduleError(ScheduleFault::Layer(stage.layer.name().clone(), error))
            })?
        {
            auditing_stages.insert(stage.key());
        }
    }
    Ok(auditing_stages)
}

/// Whether `candidate` is `target` or an earlier-rank stage of the same deliverable and kind.
fn is_stage_or_earlier(candidate: &Stage, target: &Stage) -> bool {
    candidate.deliverable == target.deliverable
        && candidate.layer.kind() == target.layer.kind()
        && candidate.layer.rank() <= target.layer.rank()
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
    if start == target {
        return true;
    }
    let mut visited = BTreeSet::new();
    let mut stack = vec![start];
    visited.insert(start);
    while let Some(node) = stack.pop() {
        if let Some(nexts) = edges.get(&node) {
            for &next in nexts {
                if next == target {
                    return true;
                }
                if visited.insert(next) {
                    stack.push(next);
                }
            }
        }
    }
    false
}

/// Each part whose content changed in `changes`, with its presence.
fn presence(changes: &[Described]) -> BTreeMap<PartKey, Presence> {
    changes
        .iter()
        .filter_map(Described::changed_presence)
        .collect()
}

/// The units of a work whose units read rows that lag their record though every part they read is as it was and no row the edit moved reaches them, past the units `behind` holds and those their layer finds `unrealized`, with each unit's input digest in `works`.
fn quiet(
    ask: &PlanAsk<'_>,
    works: &Works,
    presence: &BTreeMap<PartKey, Presence>,
    behind: &BTreeSet<LayerUnit>,
    unrealized: &UnrealizedUnits,
) -> BTreeMap<LayerUnit, fair_base::Digest> {
    let mut quiet = BTreeMap::new();
    for (stage, work) in works.iter() {
        if work.rows().reads.is_empty() {
            continue;
        }
        let reached = work.units_reached(ask.rows, RowUse::Reads);
        for key in work.units().keys() {
            let Some(inputs) = work.inputs(key) else {
                continue;
            };
            let at = LayerUnit::of(stage, key.clone());
            let lags = ask
                .record
                .part(&at)
                .is_some_and(|carried| carried != inputs);
            let same = !reached.contains(key)
                && (work.units().get(key)).is_none_or(|unit| {
                    // A watched file can change inputs independently of rows and design.
                    unit.stated().watched().is_empty()
                        && unit.reads_unchanged(presence, ask.carried_back)
                });
            if lags && same && !behind.contains(&at) && !unrealized.contains(&at) {
                quiet.insert(at, inputs);
            }
        }
    }
    quiet
}

/// Whether no task may write unit `key` of `work`, which then stays stale.
fn blocked(work: &Work, key: &UnitKey, blocked: &BTreeSet<RepoPath>) -> bool {
    (work.units().get(key)).is_some_and(|unit| blocked.iter().any(|path| unit.writes(path)))
}

/// Whether `edited` names unit `key` of `stage`, or an output of it.
fn writes_edited(stage: &Stage, work: &Work, key: &UnitKey, edited: &Edited) -> bool {
    let at = LayerUnit::of(stage, key.clone());
    edited.units.contains(&at)
        || (work.units().get(key))
            .is_some_and(|unit| edited.paths.iter().any(|path| unit.writes(path)))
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
    stood: &'p BTreeSet<LayerUnit>,
}

impl Planning<'_> {
    /// The tasks of the tiles that hold a unit of `wanted`, or of every tile without it, with the units they reach.
    fn tasks(&self, wanted: Option<&BTreeSet<LayerUnit>>) -> (Vec<Task>, BTreeSet<LayerUnit>) {
        let mut tasks: Vec<Task> = Vec::new();
        let mut reached = BTreeSet::new();
        let mut backed: BTreeSet<Stage> = BTreeSet::new();
        for (index, tile) in self.tiles.iter().enumerate() {
            let at = |unit: &UnitKey| LayerUnit::of(tile.stage(), unit.clone());
            let wanted_here =
                wanted.is_none_or(|w| tile.units().iter().any(|u| w.contains(&at(u))));
            let (planned, wants) = self.tile_tasks(index, wanted_here, &tasks, &mut backed);
            reached.extend(wants.iter().map(at));
            for task in planned {
                reached.extend(task.stale.iter().map(at));
                tasks.push(task);
            }
        }
        (tasks, reached)
    }

    /// The work of `stage`.
    fn work(&self, stage: &Stage) -> Option<&Work> {
        self.works.get(stage)
    }

    /// Why unit `key` of `stage` is stale, which it is only with a reason: its record lags its inputs, its layer finds it unrealized whatever the record says, a hand edit reaches it, or the change forces it.
    fn why_stale(&self, stage: &Stage, key: &UnitKey) -> Vec<TaskWhy> {
        let Some(work) = self.work(stage) else {
            return Vec::new();
        };
        let at = LayerUnit::of(stage, key.clone());
        let forced = self.forced(&at);
        let edited = writes_edited(stage, work, key, self.ask.edited);
        if self.ask.behind.is_some_and(|behind| behind.contains(&at))
            && !forced
            && !edited
            && work
                .units()
                .get(key)
                .is_none_or(|unit| unit.reads_unchanged(self.presence, &BTreeSet::new()))
            && !work
                .units_reached(self.ask.rows, RowUse::Reads)
                .contains(key)
        {
            return Vec::new();
        }
        let mut why = Vec::new();
        match (self.record.part(&at), work.inputs(key)) {
            (None, _) => why.push(TaskWhy::NotCarried),
            (Some(carried), Some(inputs)) if carried != inputs => {
                why.push(TaskWhy::InputsChanged);
            }
            _ => {}
        }
        if self.unrealized.contains(&at) {
            why.push(TaskWhy::Unrealized);
        }
        if edited {
            why.push(TaskWhy::HandEdit);
        }
        if forced {
            why.push(TaskWhy::Forced);
        }
        why
    }

    /// Why a task of `stage` that takes `stale` this way has work, each reason once.
    fn why_of(
        &self,
        stage: &Stage,
        units: &[UnitKey],
        follows: bool,
        direction: Direction,
    ) -> Vec<TaskWhy> {
        match direction {
            Direction::Carry if follows => vec![TaskWhy::Follows],
            Direction::Carry => {
                let why: BTreeSet<TaskWhy> = units
                    .iter()
                    .flat_map(|k| self.why_stale(stage, k))
                    .collect();
                why.into_iter().collect()
            }
            Direction::Import => vec![TaskWhy::Import],
            Direction::Back if self.ask.upstream => vec![TaskWhy::Upstream],
            Direction::Back | Direction::Finish => vec![TaskWhy::HandEdit],
        }
    }

    /// Whether the change forces `at`.
    fn forced(&self, at: &LayerUnit) -> bool {
        self.ask.force.contains(at) || self.ask.scope.is_some_and(|s| s.forced.contains(at))
    }

    /// The design parts the units `stale` read that changed, in key order: a part read for its presence changed only when it is new, and a node of a row the edit moved that reaches the units by the rows they read changed.
    fn changed_parts(&self, work: &Work, stale: &[UnitKey]) -> Vec<PartKey> {
        let mut changed: BTreeSet<PartKey> = (work.rows_of(stale, self.ask.rows, RowUse::Reads))
            .nodes()
            .into_iter()
            .map(PartKey::Section)
            .collect();
        changed.extend(work.changed_design_parts(stale, self.presence, self.ask.carried_back));
        changed.into_iter().collect()
    }

    /// The units of the one task of a stage that carries back, for the first tile that holds one: those that write an output edited by hand.
    fn back_units(
        &self,
        tile: &PlanTile,
        work: &Work,
        backed: &mut BTreeSet<Stage>,
    ) -> Vec<UnitKey> {
        if !tile.stage().layer.carries_back() {
            return Vec::new();
        }
        let takes = |key: &UnitKey| writes_edited(tile.stage(), work, key, self.ask.edited);
        if !tile.units().iter().any(takes) || !backed.insert(tile.stage().clone()) {
            return Vec::new();
        }
        work.units()
            .keys()
            .filter(|key| takes(key))
            .cloned()
            .collect()
    }

    /// The tasks of tile `index` after `tasks`, and the units of it to want from now on. A tile that nothing wants yet and that has units to import or to carry has no task: once it follows a carry, it is to be wanted for those of them that the plan is asked to import or to carry.
    fn tile_tasks(
        &self,
        index: usize,
        wanted_here: bool,
        tasks: &[Task],
        backed: &mut BTreeSet<Stage>,
    ) -> (Vec<Task>, Vec<UnitKey>) {
        let tile = &self.tiles[index];
        let Some(work) = self.work(tile.stage()) else {
            return (Vec::new(), Vec::new());
        };
        let at = |unit: &UnitKey| LayerUnit::of(tile.stage(), unit.clone());
        let planned_direction = |d: Direction| self.ask.only.is_none_or(|o| o == d);
        let back = if wanted_here {
            self.back_units(tile, work, backed)
        } else {
            Vec::new()
        };
        let (imports, units): (Vec<UnitKey>, Vec<UnitKey>) =
            (tile.units().iter().cloned()).partition(|key| self.adopted.contains(&at(key)));
        let stale: Vec<UnitKey> = (units.into_iter())
            .filter(|key| !blocked(work, key, self.ask.blocked))
            .filter(|key| !self.why_stale(tile.stage(), key).is_empty())
            .collect();
        let unblocked = |key: &UnitKey| !blocked(work, key, self.ask.blocked);
        let follows_a_carry = || {
            tasks.iter().any(|t| {
                // An import writes from outputs that stand, so nothing changes under a follower.
                !matches!(t.direction, Direction::Back | Direction::Import)
                    && self
                        .tiles
                        .iter()
                        .find(|other| *other.key() == t.tile)
                        .is_some_and(|other| reads(self.works, (tile, &unblocked), other))
            })
        };
        let takes_nothing = imports.is_empty() && stale.is_empty();
        if !wanted_here && !takes_nothing {
            let mut wants = Vec::new();
            if follows_a_carry() {
                if planned_direction(Direction::Import) {
                    wants.extend(imports);
                }
                if planned_direction(Direction::Carry) {
                    wants.extend(stale);
                }
            }
            return (Vec::new(), wants);
        }
        let follows = takes_nothing && follows_a_carry();
        let mut planned: Vec<Task> = Vec::new();
        let mut push = |stale: Vec<UnitKey>, follows: bool, direction: Direction| {
            let check_units = if stale.is_empty() {
                tile.units()
            } else {
                &stale[..]
            };
            let fresh =
                !check_units.is_empty() && !check_units.iter().any(|k| self.stood.contains(&at(k)));
            let changed = self.changed_parts(work, &stale);
            let forced = stale
                .iter()
                .filter(|k| self.forced(&at(k)))
                .cloned()
                .collect();
            planned.push(Task {
                why: self.why_of(tile.stage(), &stale, follows, direction),
                follows,
                changed,
                fresh,
                forced,
                ..Task::on(tile.key().clone(), stale, direction, TaskWhy::Follows)
            });
        };
        if !imports.is_empty() && planned_direction(Direction::Import) {
            push(imports, false, Direction::Import);
        }
        if (!stale.is_empty() || follows) && planned_direction(Direction::Carry) {
            let room = tile.stage().layer.facts().task_room;
            let to_write = |key: &UnitKey| self.unrealized.to_write(&at(key));
            for share in shares(stale, room, to_write) {
                push(share, follows, Direction::Carry);
            }
        }
        if !back.is_empty() && planned_direction(Direction::Back) {
            push(back, false, Direction::Back);
        }
        (planned, Vec::new())
    }
}

/// Takes into `unrealized` what the layers of each unit of `lacks` find it lacks, beside the unshown nodes of `waits`.
fn read_lacks(
    unrealized: &mut UnrealizedUnits,
    lacks: &[(LayerUnit, Unrealized)],
    waits: &BTreeSet<NodeKey>,
) {
    for (unit, lacks) in lacks {
        unrealized.read(unit.clone(), lacks, waits);
    }
}

/// `units` cut in their order into the units of one carry task each, whole units within `room` of what `to_write` counts each must newly write; a unit past the room is a share alone, and no units are one share, a follower's.
fn shares(
    units: Vec<UnitKey>,
    room: usize,
    to_write: impl Fn(&UnitKey) -> usize,
) -> Vec<Vec<UnitKey>> {
    shares_isolating(units, room, to_write, |_| false)
}

/// Like [`shares`], but any unit for which `isolate` returns true (such as a parent/root module whose `Token::Content` needs depend on sibling modules) gets its own task share so it does not drag child modules behind its own waits.
fn shares_isolating(
    units: Vec<UnitKey>,
    room: usize,
    to_write: impl Fn(&UnitKey) -> usize,
    isolate: impl Fn(&UnitKey) -> bool,
) -> Vec<Vec<UnitKey>> {
    if units.is_empty() {
        return vec![Vec::new()];
    }
    let mut shares: Vec<Vec<UnitKey>> = Vec::new();
    let mut load = 0_usize;
    let mut open_shared = false;
    for unit in units {
        let size = to_write(&unit);
        if isolate(&unit) {
            shares.push(vec![unit]);
            load = 0;
            open_shared = false;
            continue;
        }
        if open_shared
            && load.saturating_add(size) <= room
            && let Some(share) = shares.last_mut()
        {
            share.push(unit);
            load = load.saturating_add(size);
        } else {
            shares.push(vec![unit]);
            load = size;
            open_shared = true;
        }
    }
    shares
}

/// A tile's outputs.
fn outputs_of<'w>(tile: &PlanTile, work: &'w Work) -> BTreeSet<&'w fair_base::RepoEntry> {
    (tile.units().iter())
        .filter_map(|key| work.units().get(key))
        .flat_map(|unit| unit.stated().outputs())
        .collect()
}

/// A tile's outputs and the entries it edits beside other tiles: what orders its task beside another of its stage.
fn written_of<'w>(tile: &PlanTile, work: &'w Work) -> BTreeSet<&'w fair_base::RepoEntry> {
    (tile.units().iter())
        .filter_map(|key| work.units().get(key))
        .flat_map(|unit| unit.stated().outputs().iter().chain(unit.stated().edits()))
        .collect()
}

/// `grows` reading `stage` as `now`, in place of any reading of it it held.
fn reread_in(grows: &mut Grows, stage: &Stage, now: Work) {
    if let Some((_, existing)) = grows.rereads.iter_mut().find(|(s, _)| s == stage) {
        *existing = now;
    } else {
        grows.rereads.push((stage.clone(), now));
    }
}

/// Whether `a` and `b`, tiles of `works`, are of one stage and share an output or an edited entry their tasks write: the one rule that orders a change's writers of one output, the later task waiting on the earlier, as the plan is made, as a wake adds a task and as a finish splits by tile.
fn write_together(works: &Works, a: &PlanTile, b: &PlanTile) -> bool {
    a.stage() == b.stage()
        && (works.get(a.stage()))
            .is_some_and(|work| !written_of(a, work).is_disjoint(&written_of(b, work)))
}

/// Whether a unit of `tile` that `keep` keeps waits on or follows a unit `other` holds, of the same deliverable: what a task reads of an upstream tile, by its units' own declarations.
fn reads(
    works: &Works,
    (tile, keep): (&PlanTile, &dyn Fn(&UnitKey) -> bool),
    other: &PlanTile,
) -> bool {
    if other.stage().deliverable != tile.stage().deliverable {
        return false;
    }
    let Some(work) = works.get(tile.stage()) else {
        return false;
    };
    (tile.units().iter())
        .filter(|key| keep(key))
        .filter_map(|key| work.units().get(key))
        .map(WorkUnit::stated)
        .flat_map(|unit| unit.waits_on().iter().chain(unit.follows()))
        .any(|(layer, unit)| *layer == *other.stage().layer.name() && other.units().contains(unit))
}

/// Whether `token`, which a task needs, is given by a task whose tile has the outputs `outputs` or whose units' layers say they give `gives`: the content of an output the task writes is always given.
fn given(
    token: &Token,
    outputs: &BTreeSet<&fair_base::RepoEntry>,
    gives: &BTreeSet<&Token>,
) -> bool {
    gives.contains(token) || outputs.iter().any(|output| token.covered_by_output(output))
}

/// Each tile of every stage of `works`, sized by `measures`, keeping what `settled` settled, a deliverable's stages in the order their layers run, so a task comes after each task upstream of it whatever the layers are named.
fn tiles_of(works: &Works, measures: &Measures, settled: &[SettledTile]) -> PlanTiles {
    let mut stages: Vec<(&Stage, &Work)> = works.iter().collect();
    stages.sort_by_key(|(stage, _)| (stage.deliverable, stage.layer.rank()));
    let tiles = (stages.into_iter())
        .flat_map(|(stage, work)| cut(stage, work, measures, settled))
        .collect();
    PlanTiles { tiles }
}

impl Plan {
    /// The plan `ask` gives over `works`, with its tasks in their order.
    ///
    /// # Errors
    /// A layer fails, or two tiles that differ have one key.
    pub fn of(ask: &PlanAsk<'_>, works: Works) -> Result<(Plan, NewTasks), ScheduleError> {
        let (read, presence) = read_plan(ask, &works)?;
        let quiet: Vec<((Stage, UnitKey), fair_base::Digest)> = (read.quiet.iter())
            .filter_map(|(at, inputs)| {
                let stage = works.stage_of(&at.stage)?.clone();
                Some(((stage, at.unit.clone()), *inputs))
            })
            .collect();
        let record = ask
            .record
            .carried(&quiet, &BTreeMap::new(), &BTreeMap::new());
        let tiles = tiles_of(&works, &read.measures, ask.settled);
        keys_free(|_| None, &tiles.tiles)?;
        let adopted = works.adopted(&record, ask.at.at().files(), &read.unrealized)?;
        let planning = Planning {
            ask,
            works: &works,
            tiles: &tiles.tiles,
            adopted: &adopted,
            record: &record,
            presence: &presence,
            unrealized: &read.unrealized,
            stood: &read.stood,
        };
        let mut wanted = ask.scope.map(|scope| scope.units.clone());
        let tasks = loop {
            let (tasks, reached) = planning.tasks(wanted.as_ref());
            let grown = wanted.as_ref().map(|w| {
                let mut all = w.clone();
                all.extend(reached);
                works.upstream(all)
            });
            if grown == wanted {
                break tasks;
            }
            wanted = grown;
        };
        let (tiles_by_key, tile_index) = build_tile_indices(&tiles.tiles);
        let plan = Plan {
            works: Arc::new(works),
            tiles: Versioned::restored(tiles),
            tiles_by_key: Arc::new(tiles_by_key),
            tile_index: Arc::new(tile_index),
            tile_walks: Arc::new(AtomicUsize::new(0)),
            read: Arc::new(read),
            reads: Arc::new(BTreeMap::new()),
            reworks: Arc::new(ask.reworks.to_vec()),
        };
        plan.ordered(ask, NewTasks::of(tasks))
    }

    /// The plan with `tasks` ordered over `ask`: what each task's units give and need read, then each task linked by the one rule.
    fn ordered(
        mut self,
        ask: &PlanAsk<'_>,
        mut tasks: NewTasks,
    ) -> Result<(Plan, NewTasks), ScheduleError> {
        let ids: Vec<TaskId> = tasks.graph().tiles.keys().copied().collect();
        let (reads, _) = self.reads_of(ask.at, &ReadOverlay::empty(), &tasks, ids.clone())?;
        self.reads = Arc::new(reads);
        for &id in &ids {
            self.link_structural(id, &mut tasks);
        }
        for id in ids {
            self.link(id, &mut tasks);
        }
        Ok((self, tasks))
    }

    /// The plan of `works` with no task, to which a pass adds its batches.
    ///
    /// # Errors
    /// A layer fails while checking whether a stage audits.
    pub fn of_works(at: &Revision<'_>, works: Works) -> Result<Plan, ScheduleError> {
        let auditing_stages = auditing_stages_of(at, &works)?;
        Ok(Plan {
            works: Arc::new(works),
            tiles: Versioned::restored(PlanTiles::default()),
            tiles_by_key: Arc::new(BTreeMap::new()),
            tile_index: Arc::new(BTreeMap::new()),
            tile_walks: Arc::new(AtomicUsize::new(0)),
            read: Arc::new(PlanRead {
                auditing_stages,
                ..PlanRead::default()
            }),
            reads: Arc::new(BTreeMap::new()),
            reworks: Arc::new(Vec::new()),
        })
    }

    /// The works.
    #[must_use]
    pub fn works(&self) -> &Works {
        &self.works
    }

    /// The tiles, in order.
    #[must_use]
    pub fn tiles(&self) -> &[PlanTile] {
        &self.tiles.tiles
    }

    /// The tiles as a save writes them, which [`SavedPlan::restore`] reads back.
    #[must_use]
    pub fn saved(&self) -> &PlanTiles {
        &self.tiles
    }

    /// The version of the tiles' last move, which a save of them reads.
    #[must_use]
    pub fn tiles_at(&self) -> PartVersion {
        self.tiles.at()
    }

    /// Counts the tiles as moved by `clock`, as a change begins on the plan.
    pub fn begun(&mut self, clock: &mut Clock) {
        let _ = self.tiles.edit(clock);
    }

    /// The tile keyed by `key`.
    fn tile(&self, key: &TileKey) -> Option<&PlanTile> {
        let &at = self.tiles_by_key.get(key)?;
        self.tiles().get(at)
    }

    /// The tile of `task`.
    #[must_use]
    pub fn task_tile(&self, task: &Task) -> Option<&PlanTile> {
        let &at = self.tiles_by_key.get(&task.tile)?;
        self.tiles().get(at)
    }

    /// The tile of task `id` of `tasks`.
    #[must_use]
    pub fn tile_of(&self, id: TaskId, tasks: &impl PlanTasks) -> Option<&PlanTile> {
        self.tile(&tasks.task(id)?.tile)
    }

    /// Whether task `id` still has work to run (has stale units or follows, and writes at least one unheld unit; audit tasks always have work).
    #[must_use]
    pub fn has_work(&self, id: TaskId, tasks: &impl PlanTasks) -> bool {
        let Some(entry) = tasks.task(id) else {
            return false;
        };
        if entry.audit.is_some() {
            return true;
        }
        (!entry.stale.is_empty() || entry.follows) && !self.units_of(id, tasks).is_empty()
    }

    /// Every stale unit across all tasks in `tasks`, paired with its stage.
    #[must_use]
    pub fn stale_units(&self, tasks: &impl PlanTasks) -> BTreeSet<LayerUnit> {
        let mut units = BTreeSet::new();
        for &id in tasks.graph().tiles.keys() {
            let (Some(task), Some(tile)) = (tasks.task(id), self.tile_of(id, tasks)) else {
                continue;
            };
            let stage = tile.stage();
            units.extend(
                task.stale
                    .iter()
                    .map(|unit| LayerUnit::of(stage, unit.clone())),
            );
        }
        units
    }

    /// The tile keys of `stage` that hold `unit`.
    fn tiles_of(&self, stage: &Stage, unit: &UnitKey) -> Vec<TileKey> {
        let found = self.tile_index.get(&LayerUnit::of(stage, unit.clone()));
        self.tile_walks
            .fetch_add(found.map_or(1, Vec::len), Ordering::Relaxed);
        found.cloned().unwrap_or_default()
    }

    /// Number of tile entries examined by `tiles_of` since the last take, resetting it to zero.
    #[must_use]
    pub fn take_tile_walks(&self) -> usize {
        self.tile_walks.swap(0, Ordering::Relaxed)
    }

    /// The units whose record lags though the change leaves what they read as it was, with their input digests at planning; the land counts them carried.
    #[must_use]
    pub fn quiet(&self) -> &BTreeMap<LayerUnit, fair_base::Digest> {
        &self.read.quiet
    }

    /// The units task `id` of `tasks` writes: a whole-tile task's tile units but those held, else its stale units.
    #[must_use]
    pub fn units_of(&self, id: TaskId, tasks: &impl PlanTasks) -> Vec<UnitKey> {
        let Some(task) = tasks.task(id) else {
            return Vec::new();
        };
        let Some(tile) = self.tile(&task.tile) else {
            return task.stale.clone();
        };
        if task.direction.is_outward() && !task.wide && task.audit.is_none() {
            (tile.units().iter())
                .filter(|unit| {
                    let at = LayerUnit::of(tile.stage(), (*unit).clone());
                    task.stale.contains(unit) || !self.read.held.contains(&at)
                })
                .cloned()
                .collect()
        } else {
            task.stale.clone()
        }
    }

    /// Whether a follower `id` of `tasks` may have work: a task it waits on changed one of its outputs among the files `changed`, or a row of `rows_moved` wakes the follower's own units by the one wake rule, `RowUse::Wakes`.
    #[must_use]
    pub fn upstream_changed(
        &self,
        id: TaskId,
        changed: &BTreeSet<RepoPath>,
        rows_moved: &TiesEdit,
        tasks: &impl PlanTasks,
    ) -> bool {
        let woken = (self.tile_of(id, tasks)).is_some_and(|tile| {
            let stage = tile.stage();
            (self.works.get(stage)).is_some_and(|work| {
                if !work
                    .rows_of(tile.units(), rows_moved, RowUse::Wakes)
                    .is_empty()
                {
                    return true;
                }
                let shared_roles: BTreeSet<fair_ties::TieRole> = tasks
                    .graph()
                    .upstream(id)
                    .into_iter()
                    .filter_map(|dep| {
                        let dep_tile = self.tile_of(dep, tasks)?;
                        let dep_stage = dep_tile.stage();
                        (dep_stage.deliverable == stage.deliverable
                            && dep_stage.layer.kind() == stage.layer.kind()
                            && dep_stage.layer.rank() < stage.layer.rank())
                        .then_some(dep_stage)
                    })
                    .filter_map(|dep_stage| self.works.get(dep_stage))
                    .flat_map(|dep_work| {
                        work.rows()
                            .reads
                            .iter()
                            .copied()
                            .filter(|role| {
                                !work.rows().judges.contains(role)
                                    && dep_work.rows().may_write(*role)
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect();
                !shared_roles.is_empty()
                    && work
                        .rows_of(tile.units(), rows_moved, RowUse::Reads)
                        .has_role(&shared_roles)
            })
        });
        woken
            || tasks.graph().upstream(id).into_iter().any(|dep| {
                let Some(tile) = self.tile_of(dep, tasks) else {
                    return false;
                };
                (self.works.get(tile.stage())).is_some_and(|work| {
                    outputs_of(tile, work)
                        .iter()
                        .any(|output| changed.iter().any(|path| output.covers(path)))
                })
            })
    }

    /// Whether task `id`'s units hold the same reads in `self` and `other`.
    #[must_use]
    pub fn reads_match(&self, other: &Plan, id: TaskId, tasks: &impl PlanTasks) -> bool {
        (self.layer_units_of(id, tasks).iter())
            .all(|unit| self.reads.get(unit) == other.reads.get(unit))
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
        let own_tile = tasks.task(after).map(|task| &task.tile);
        let after_deliverable = self
            .tile_of(after, tasks)
            .map(|tile| tile.stage().deliverable);
        let mut grows = Grows::empty();
        let mut own = false;
        for (stage, unit) in paths.iter().flat_map(|path| self.works.writers(path)) {
            if !stage.layer.facts().takes_findings {
                continue;
            }
            if self.read.held.contains(&LayerUnit::of(stage, unit.clone())) {
                continue;
            }
            let same_deliv = after_deliverable == Some(stage.deliverable);
            for tile in self.tiles_of(stage, unit) {
                if own_tile == Some(&tile) {
                    own = true;
                    continue;
                }
                let already_waiting = tasks
                    .graph()
                    .waiting_on_tile(&tile)
                    .iter()
                    .any(|&id| tasks.task(id).is_some_and(|task| task.stale.contains(unit)));
                let wake_after = if same_deliv && !already_waiting {
                    vec![after]
                } else {
                    Vec::new()
                };
                grows.wakes.push(Wake {
                    tile,
                    units: vec![unit.clone()],
                    changed: changed.to_vec(),
                    shapes: Vec::new(),
                    why: TaskWhy::Found,
                    after: wake_after,
                    ahead: None,
                });
            }
        }
        Ok((self.grown(at, grows, tasks)?, own))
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
        let Some(own_tile) = self.tile_of(task, tasks) else {
            return Vec::new();
        };
        let own_key = own_tile.key();
        let own_stage = own_tile.stage();
        let mut out = Vec::new();
        for path in paths {
            if grant.iter().any(|entry| entry.covers(path)) {
                continue;
            }
            let mut targets = self.works.writers(path);
            if !targets.iter().any(|(stage, _)| *stage == own_stage) {
                for (stage, unit) in self.works.granters(path) {
                    if stage == own_stage {
                        targets.push((stage, unit));
                    }
                }
            }
            let has_target_writer = targets.into_iter().any(|(stage, unit)| {
                let same_stage = stage == own_stage;
                let cross_kind = stage.layer.kind() != own_stage.layer.kind();
                (same_stage || cross_kind)
                    && stage.layer.facts().takes_findings
                    && !self.read.held.contains(&LayerUnit::of(stage, unit.clone()))
                    && self.tiles_of(stage, unit).iter().any(|tile_key| {
                        if tile_key == own_key {
                            return false;
                        }
                        if cross_kind
                            && !stage.layer.facts().rules_ahead
                            && self.tile(tile_key).is_some_and(|target_tile| {
                                self.is_unit_downstream_of_task(
                                    stage,
                                    unit,
                                    target_tile,
                                    own_tile,
                                    task,
                                    tasks,
                                )
                            })
                        {
                            return false;
                        }
                        true
                    })
            });
            if has_target_writer && !out.contains(path) {
                out.push(path.clone());
            }
        }
        out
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
        let Some(own_tile) = self.tile_of(task, tasks) else {
            return false;
        };
        let own_key = own_tile.key();
        let own_stage = own_tile.stage();
        let own_runs_docs = own_stage.layer.facts().runs_docs;
        self.works.writers(path).into_iter().any(|(stage, unit)| {
            let same_stage = stage == own_stage;
            let cross_kind = stage.layer.kind() != own_stage.layer.kind();
            let doc_compatible = !stage.layer.facts().runs_docs || own_runs_docs;
            (same_stage || cross_kind)
                && doc_compatible
                && stage.layer.facts().takes_findings
                && !self.read.held.contains(&LayerUnit::of(stage, unit.clone()))
                && self
                    .tiles_of(stage, unit)
                    .iter()
                    .any(|tile_key| tile_key != own_key)
        })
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
        let Some(own_tile) = self.tile_of(task, tasks) else {
            return Vec::new();
        };
        let own_key = own_tile.key();
        let own_stage = own_tile.stage();
        let own_runs_docs = own_stage.layer.facts().runs_docs;
        let mut followup_tiles: BTreeSet<&TileKey> = tasks
            .graph()
            .waiting
            .iter()
            .filter(|&&waiting_id| waiting_id != task)
            .filter_map(|waiting_id| tasks.graph().tiles.get(waiting_id))
            .collect();
        followup_tiles.extend(growth.woken_tiles());
        let born_units: BTreeSet<(&Stage, &UnitKey)> = growth.born_units().collect();
        if followup_tiles.is_empty() && born_units.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for path in paths {
            if grant.iter().any(|entry| entry.covers(path)) {
                continue;
            }
            let has_followup = self.works.writers(path).into_iter().any(|(stage, unit)| {
                let same_deliverable = stage.deliverable == own_stage.deliverable;
                let cross_kind = stage.layer.kind() != own_stage.layer.kind();
                let doc_compatible = !stage.layer.facts().runs_docs || own_runs_docs;
                let scheduled = born_units.contains(&(stage, unit))
                    || self
                        .tiles_of(stage, unit)
                        .iter()
                        .any(|tile_key| tile_key != own_key && followup_tiles.contains(tile_key));
                (same_deliverable || cross_kind)
                    && doc_compatible
                    && stage.layer.facts().takes_findings
                    && !self.read.held.contains(&LayerUnit::of(stage, unit.clone()))
                    && scheduled
            });
            if has_followup && !out.contains(path) {
                out.push(path.clone());
            }
        }
        out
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
        let own_tile = tasks.task(task).map(|t| &t.tile);
        let own_stage = self.tile_of(task, tasks).map(PlanTile::stage);
        self.candidate_tile_units(paths, own_stage, own_tile)
            .into_iter()
            .map(|(tile, _)| tile)
            .collect()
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
        let target_key = target_tile.key();
        if tasks.graph().open.iter().any(|&open_id| {
            open_id != task
                && tasks.graph().tiles.get(&open_id) == Some(target_key)
                && tasks.graph().cycle_path(task, open_id).is_some()
        }) {
            return true;
        }
        if reads(&self.works, (target_tile, &|_| true), own_tile) {
            return true;
        }
        let target_lu = LayerUnit::of(target_stage, target_unit.clone());
        let Some(target_reads) = self.reads.get(&target_lu) else {
            return false;
        };
        if target_reads.needs.is_empty() {
            return false;
        }
        let own_outputs: BTreeSet<&fair_base::RepoEntry> = match self.works.get(own_tile.stage()) {
            None => BTreeSet::new(),
            Some(work) => match tasks.task(task).filter(|t| !t.stale.is_empty()) {
                Some(t) => t
                    .stale
                    .iter()
                    .filter_map(|key| work.units().get(key))
                    .flat_map(|unit| unit.stated().outputs())
                    .collect(),
                None => outputs_of(own_tile, work),
            },
        };
        let own_gives: BTreeSet<Token> = self
            .active_layer_units(task, tasks)
            .iter()
            .filter_map(|lu| self.reads.get(lu))
            .flat_map(|r| r.gives.iter().cloned())
            .collect();
        let own_gives_ref: BTreeSet<&Token> = own_gives.iter().collect();
        target_reads
            .needs
            .iter()
            .any(|need| given(need, &own_outputs, &own_gives_ref))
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
        let own_tile = tasks.task(blocked).map(|task| &task.tile);
        let blocked_stage = self.tile_of(blocked, tasks).map(PlanTile::stage);
        let mut grows = Grows::empty();
        let mut grew_tiles = Vec::new();
        let mut existing_deps = Vec::new();
        let mut seen_open = BTreeSet::new();
        let mut wakes_by_tile: BTreeMap<TileKey, Vec<UnitKey>> = BTreeMap::new();
        let mut ahead_tiles: BTreeSet<TileKey> = BTreeSet::new();
        for (tile, unit) in self.candidate_tile_units(paths, blocked_stage, own_tile) {
            if already_grew.contains(&tile) {
                continue;
            }
            let open: Vec<TaskId> = tasks
                .graph()
                .open
                .iter()
                .copied()
                .filter(|&id| id != blocked && tasks.graph().tiles.get(&id) == Some(&tile))
                .collect();
            let (downstream, upstream): (Vec<TaskId>, Vec<TaskId>) =
                (open.into_iter()).partition(|&id| tasks.graph().cycle_path(blocked, id).is_some());
            if !downstream.is_empty() && upstream.is_empty() {
                match turn {
                    OwnerTurn::After => continue,
                    OwnerTurn::Ahead => {
                        ahead_tiles.insert(tile.clone());
                    }
                }
            }
            if !upstream.is_empty() {
                if seen_open.insert(tile.clone()) {
                    existing_deps.extend(upstream);
                    grew_tiles.push(tile);
                }
                continue;
            }
            let units = wakes_by_tile.entry(tile.clone()).or_insert_with(|| {
                grew_tiles.push(tile);
                Vec::new()
            });
            if !units.contains(&unit) {
                units.push(unit);
            }
        }
        for (tile, units) in wakes_by_tile {
            grows.wakes.push(Wake {
                ahead: ahead_tiles.contains(&tile).then_some(blocked),
                tile,
                units,
                changed: Vec::new(),
                shapes: Vec::new(),
                why: TaskWhy::Found,
                after: Vec::new(),
            });
        }
        existing_deps.sort_unstable();
        existing_deps.dedup();
        let growth = self.grown(at, grows, tasks)?;
        if !growth.is_empty() {
            let mut sim_plan = self.clone();
            let mut sim_tasks = ShadowTasks::new(tasks);
            let mut sim_deps = sim_plan.grow(growth.clone(), &mut sim_tasks);
            sim_deps.extend(existing_deps.iter().copied());
            if let Err(cycle) = sim_plan.wait_on(blocked, &sim_deps, &mut sim_tasks) {
                return Ok(UpstreamPlan::Cycle(cycle));
            }
        }
        Ok(UpstreamPlan::Ready {
            growth,
            grew_tiles,
            existing_deps,
        })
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
        let own_tile = tasks.task(after).map(|task| &task.tile);
        let own_stage = self.tile_of(after, tasks).map(PlanTile::stage);
        let mut wakes_by_tile: BTreeMap<TileKey, Vec<UnitKey>> = BTreeMap::new();
        for (tile, unit) in self.candidate_tile_units(paths, own_stage, own_tile) {
            let units = wakes_by_tile.entry(tile).or_default();
            if !units.contains(&unit) {
                units.push(unit);
            }
        }
        let added = !wakes_by_tile.is_empty();
        for (tile, units) in wakes_by_tile {
            grows.wakes.push(Wake {
                tile,
                units,
                changed: Vec::new(),
                shapes: Vec::new(),
                why: TaskWhy::Found,
                after: vec![after],
                ahead: None,
            });
        }
        added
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
        if paths.is_empty() {
            return None;
        }
        let own_tile = tasks.task(after).map(|task| &task.tile);
        let own_stage = self.tile_of(after, tasks).map(PlanTile::stage);
        let mut wakes_by_tile: BTreeMap<TileKey, Vec<UnitKey>> = BTreeMap::new();
        for path in paths {
            let mut matched = false;
            for (tile, unit) in
                self.candidate_tile_units(std::slice::from_ref(path), own_stage, own_tile)
            {
                if !allow_tile(&tile) {
                    continue;
                }
                matched = true;
                let units = wakes_by_tile.entry(tile).or_default();
                if !units.contains(&unit) {
                    units.push(unit);
                }
            }
            if !matched {
                return None;
            }
        }
        let tiles: Vec<TileKey> = wakes_by_tile.keys().cloned().collect();
        for (tile, units) in wakes_by_tile {
            grows.wakes.push(Wake {
                tile,
                units,
                changed: Vec::new(),
                shapes: Vec::new(),
                why: TaskWhy::Found,
                after: vec![after],
                ahead: None,
            });
        }
        Some(tiles)
    }

    /// Resolves `paths` to non-own, unheld `(tile, unit)` pairs on `takes_findings` stages via
    /// [`Self::upstream_candidates`].
    fn candidate_tile_units(
        &self,
        paths: &[RepoPath],
        own_stage: Option<&Stage>,
        own_tile: Option<&TileKey>,
    ) -> Vec<(TileKey, UnitKey)> {
        let mut out = Vec::new();
        for path in paths {
            for (stage, unit) in self.upstream_candidates(own_stage, own_tile, path) {
                if !stage.layer.facts().takes_findings
                    || self.read.held.contains(&LayerUnit::of(stage, unit.clone()))
                {
                    continue;
                }
                for tile in self.tiles_of(stage, unit) {
                    if own_tile != Some(&tile) {
                        out.push((tile, unit.clone()));
                    }
                }
            }
        }
        out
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
        let sibling_matches: Vec<(&Stage, &UnitKey)> = blocked_stage
            .filter(|stage| stage.layer.facts().takes_findings)
            .and_then(|stage| self.works.get(stage).map(|work| (stage, work)))
            .map_or_default(|(stage, work)| {
                let stage_writes_path = work.units().values().any(|unit| unit.writes(path));
                work.units()
                    .iter()
                    .filter(|(unit_key, unit)| {
                        let covers = if stage_writes_path {
                            unit.writes(path)
                        } else {
                            unit.may_edit(path)
                        };
                        covers
                            && !self
                                .read
                                .held
                                .contains(&LayerUnit::of(stage, (*unit_key).clone()))
                            && self
                                .tiles_of(stage, unit_key)
                                .iter()
                                .any(|tile| own_tile != Some(tile))
                    })
                    .map(|(unit_key, _)| (stage, unit_key))
                    .collect()
            });
        if !sibling_matches.is_empty() {
            return sibling_matches;
        }
        if blocked_stage.is_some_and(|stage| stage.layer.facts().runs_docs) {
            let doc_granters: Vec<(&Stage, &UnitKey)> = self
                .works
                .granters(path)
                .into_iter()
                .filter(|(stage, unit_key)| {
                    stage.layer.facts().runs_docs
                        && stage.layer.facts().takes_findings
                        && !self
                            .read
                            .held
                            .contains(&LayerUnit::of(stage, (*unit_key).clone()))
                        && self
                            .tiles_of(stage, unit_key)
                            .iter()
                            .any(|tile| own_tile != Some(tile))
                })
                .collect();
            if !doc_granters.is_empty() {
                return doc_granters;
            }
        }
        self.works.writers(path)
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
        for &dep in deps {
            if let Some(cycle) = tasks.graph().cycle_path(task, dep) {
                return Err(cycle);
            }
        }
        for &dep in deps {
            wait(tasks, task, dep);
        }
        Ok(())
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
        let Some(stage) = self.works.stage_of(target_stage) else {
            return false;
        };
        if !stage.layer.facts().takes_findings {
            return false;
        }
        let Some(work) = self.works.get(stage) else {
            return false;
        };
        let stage_tiles: Vec<&PlanTile> = self
            .tiles
            .tiles
            .iter()
            .filter(|tile| tile.stage().key() == *target_stage)
            .collect();
        if stage_tiles.is_empty() {
            return false;
        }
        let tile_matches_line = |tile: &PlanTile| -> bool {
            tile.units().iter().any(|unit| {
                work.units().get(unit).is_some_and(|wunit| {
                    wunit.stated().outputs().iter().any(|out| match out {
                        fair_base::RepoEntry::File(p) => {
                            missing_lines.iter().any(|line| line.contains(p.as_str()))
                        }
                        fair_base::RepoEntry::Dir(_) => false,
                    })
                })
            })
        };
        let any_line_match = stage_tiles.iter().any(|tile| tile_matches_line(tile));
        let mut matched_wakes = Vec::new();
        for tile in &stage_tiles {
            let active_units: Vec<UnitKey> = tile
                .units()
                .iter()
                .filter(|unit| {
                    !self
                        .read
                        .held
                        .contains(&LayerUnit::of(stage, (*unit).clone()))
                })
                .cloned()
                .collect();
            if active_units.is_empty() {
                continue;
            }
            let tile_matches = if any_line_match {
                tile_matches_line(tile)
            } else {
                stage_tiles.len() == 1
                    || active_units.iter().any(|unit| {
                        work.units().get(unit).is_some_and(|wunit| {
                            wunit.stated().outputs().iter().any(|out| {
                                deliverable_entry.is_some_and(|entry| match out {
                                fair_base::RepoEntry::File(p) => entry.covers(p),
                                fair_base::RepoEntry::Dir(d) => {
                                    matches!(entry, fair_base::RepoEntry::Dir(ed) if d.lies_in(ed))
                                }
                            })
                            })
                        })
                    })
            };
            if tile_matches {
                matched_wakes.push(Wake {
                    tile: tile.key().clone(),
                    units: active_units,
                    changed: Vec::new(),
                    shapes: Vec::new(),
                    why: TaskWhy::Found,
                    after: vec![after],
                    ahead: None,
                });
            }
        }
        if matched_wakes.is_empty() {
            return false;
        }
        grows.wakes.extend(matched_wakes);
        true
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
        if paths.is_empty() {
            return false;
        }
        let mut found: BTreeMap<TileKey, Vec<UnitKey>> = BTreeMap::new();
        let all_matched = paths.iter().all(|path| {
            let mut matched = false;
            for (other_stage, unit) in self.works.writers(path) {
                if other_stage.layer.kind() == stage.layer.kind()
                    || !other_stage.layer.facts().takes_findings
                {
                    continue;
                }
                if self
                    .read
                    .held
                    .contains(&LayerUnit::of(other_stage, unit.clone()))
                {
                    continue;
                }
                for tile in self.tiles_of(other_stage, unit) {
                    matched = true;
                    merge(found.entry(tile).or_default(), vec![unit.clone()]);
                }
            }
            matched
        });
        if all_matched && !found.is_empty() {
            grows
                .wakes
                .extend(found.into_iter().map(|(tile, units)| Wake {
                    tile,
                    units,
                    changed: Vec::new(),
                    shapes: Vec::new(),
                    why: TaskWhy::Found,
                    after: vec![after],
                    ahead: None,
                }));
            true
        } else {
            false
        }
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
        if self.read.held.contains(&LayerUnit::of(stage, unit.clone())) {
            return false;
        }
        for tile in self.tiles_of(stage, unit) {
            grows.wakes.push(Wake {
                tile,
                units: vec![unit.clone()],
                changed: Vec::new(),
                shapes: shapes.to_vec(),
                why: TaskWhy::Shape,
                after: vec![after],
                ahead: None,
            });
        }
        true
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
        let tasked = self.stale_units(tasks);
        for (other, work) in now.iter() {
            if !self.rereads(other, work) {
                continue;
            }
            let stage_at = result.stage(other);
            let mut read: Vec<(LayerUnit, Unrealized)> = Vec::new();
            let mut lacks_of = |unit: &UnitKey| -> Result<Option<Unrealized>, ScheduleError> {
                let Some(stage_at) = &stage_at else {
                    return Ok(None);
                };
                let lacks = (stage_at.unrealized(unit)).map_err(|error| {
                    ScheduleError(ScheduleFault::Layer(other.layer.name().clone(), error))
                })?;
                read.push((LayerUnit::of(other, unit.clone()), lacks.clone()));
                Ok(Some(lacks))
            };
            let mut woken = self.add_appeared(grows, (other, work), (why, after));
            for unit in &woken {
                lacks_of(unit)?;
            }
            for (unit, parts) in self.gained(other, work) {
                let at = LayerUnit::of(other, unit.clone());
                if self.read.held.contains(&at) {
                    continue;
                }
                lacks_of(&unit)?;
                for tile in self.tiles_of(other, &unit) {
                    grows.wakes.push(Wake {
                        tile,
                        units: vec![unit.clone()],
                        changed: parts.clone(),
                        shapes: Vec::new(),
                        why,
                        after: vec![after],
                        ahead: None,
                    });
                }
                woken.insert(unit);
            }
            for unit in work.units().keys() {
                let at = LayerUnit::of(other, unit.clone());
                if woken.contains(unit)
                    || tasked.contains(&at)
                    || self.read.held.contains(&at)
                    || self.read.behind.contains(&at)
                {
                    continue;
                }
                let Some(lacks) = lacks_of(unit)? else {
                    break;
                };
                if !lacks.owes_beside(&self.read.waits) {
                    continue;
                }
                for tile in self.tiles_of(other, unit) {
                    grows.wakes.push(Wake {
                        tile,
                        units: vec![unit.clone()],
                        changed: Vec::new(),
                        shapes: Vec::new(),
                        why: TaskWhy::Unrealized,
                        after: vec![after],
                        ahead: None,
                    });
                }
            }
            grows.lacks.extend(read);
            grows.rereads.push((other.clone(), work.clone()));
        }
        if let Some((stage, work)) = own
            && self.rereads(stage, &work)
        {
            grows.rereads.push((stage.clone(), work));
        }
        Ok(())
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
        let appeared = self.add_appeared(grows, (stage, &now), (TaskWhy::InputsChanged, after));
        let woke = self.wake_moved(grows, (stage, &now), after, tasks, |_| true);
        if woke || !appeared.is_empty() || self.rereads(stage, &now) {
            reread_in(grows, stage, now);
        }
    }

    /// Adds to `grows` the units `now`, `stage`'s work over newer files, states that the plan's work lacks, but for those a person holds and those `grows` has: a unit a tile of the plan holds, which an earlier result took out of the work, wakes there, and the others are born. Gives the units added.
    fn add_appeared(
        &self,
        grows: &mut Grows,
        (stage, now): (&Stage, &Work),
        (why, after): (TaskWhy, TaskId),
    ) -> BTreeSet<UnitKey> {
        let mut appeared = BTreeSet::new();
        let mut born = Vec::new();
        for unit in self.born(stage, now) {
            let tiles = self.tiles_of(stage, &unit);
            let held = self.read.held.contains(&LayerUnit::of(stage, unit.clone()));
            if held || grows.has_appeared(stage, &tiles, &unit) {
                continue;
            }
            if tiles.is_empty() {
                born.push(unit.clone());
            }
            grows.wakes.extend(tiles.into_iter().map(|tile| Wake {
                tile,
                units: vec![unit.clone()],
                changed: Vec::new(),
                shapes: Vec::new(),
                why,
                after: vec![after],
                ahead: None,
            }));
            appeared.insert(unit);
        }
        if !born.is_empty() {
            grows.born.push(Born {
                stage: stage.clone(),
                units: born,
                why,
                after: vec![after],
            });
        }
        appeared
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
        let Some(stage_at) = result.stage(stage) else {
            return Ok(());
        };
        let queued = |unit: &UnitKey| {
            (self.tiles_of(stage, unit).iter()).any(|tile| {
                (tasks.graph().waiting_on_tile(tile).into_iter())
                    .any(|id| tasks.task(id).is_some_and(|task| task.stale.contains(unit)))
            })
        };
        let mut owing = BTreeSet::new();
        for unit in units.iter().filter(|unit| !queued(unit)) {
            let lacks = (stage_at.unrealized(unit)).map_err(|error| {
                ScheduleError(ScheduleFault::Layer(stage.layer.name().clone(), error))
            })?;
            if lacks.owes_beside(&self.read.waits) {
                owing.insert(unit);
            }
        }
        let woke = self.wake_moved(grows, (stage, &now), after, tasks, |unit| {
            owing.contains(unit)
        });
        if woke || self.rereads(stage, &now) {
            reread_in(grows, stage, now);
        }
        Ok(())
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
        let Some(old_work) = self.works.get(stage) else {
            return false;
        };
        let mut woke = false;
        for (unit, now_unit) in now.units() {
            let Some(old_unit) = old_work.units().get(unit) else {
                continue;
            };
            if !takes(unit)
                || self.read.held.contains(&LayerUnit::of(stage, unit.clone()))
                || old_unit.stated().also() == now_unit.stated().also()
            {
                continue;
            }
            for tile in self.tiles_of(stage, unit) {
                let already_waiting_after =
                    tasks.graph().waiting_on_tile(&tile).into_iter().any(|id| {
                        tasks.task(id).is_some_and(|t| {
                            !t.wide
                                && !t.follows
                                && t.direction.is_carry()
                                && t.stale.contains(unit)
                                && tasks.graph().waits_on(id, after)
                        })
                    });
                if already_waiting_after {
                    continue;
                }
                grows.wakes.push(Wake {
                    tile,
                    units: vec![unit.clone()],
                    changed: Vec::new(),
                    shapes: Vec::new(),
                    why: TaskWhy::InputsChanged,
                    after: vec![after],
                    ahead: None,
                });
                woke = true;
            }
        }
        woke
    }

    /// Moves every stage in `now` that reads differently than this plan has it.
    pub fn reread_all(&mut self, now: &Works) {
        let changed: Vec<(Stage, Work)> = now
            .iter()
            .filter(|(stage, work)| self.rereads(stage, work))
            .map(|(stage, work)| (stage.clone(), work.clone()))
            .collect();
        for (stage, work) in &changed {
            self.reread(stage, work);
        }
    }

    /// `grows` read over `at`, the revision it was found over, with what each unit it reads anew, wakes or brings into being and each unit of a task of `tasks` that has not started gives and needs: the growth [`Plan::grow`] applies.
    ///
    /// # Errors
    /// A layer fails, or a tile of the units brought into being has the key of a tile that differs from it.
    pub fn grown(
        &self,
        at: &Revision<'_>,
        grows: Grows,
        tasks: &impl PlanTasks,
    ) -> Result<Growth, ScheduleError> {
        let mut woken: Vec<((Stage, UnitKey), Vec<ShapeMoved>)> = Vec::new();
        let mut joined_shapes: BTreeMap<TaskId, Vec<ShapeMoved>> = BTreeMap::new();
        let mut unrealized = self.read.unrealized.clone();
        read_lacks(&mut unrealized, &grows.lacks, &self.read.waits);
        for wake in &grows.wakes {
            let Some(tile) = self.tile(&wake.tile) else {
                continue;
            };
            let mut merged_shapes = wake.shapes.clone();
            if let Some(target) = self.join_target(wake, tasks, &unrealized) {
                if let Some(existing) = tasks.task(target) {
                    merge(&mut merged_shapes, existing.shapes.clone());
                }
                merge(
                    joined_shapes.entry(target).or_default(),
                    wake.shapes.clone(),
                );
            }
            woken.extend(
                (wake.units.iter())
                    .map(|unit| ((tile.stage().clone(), unit.clone()), merged_shapes.clone())),
            );
        }
        for born in &grows.born {
            woken.extend(
                (born.units.iter()).map(|unit| ((born.stage.clone(), unit.clone()), Vec::new())),
            );
        }
        let (reads, evaluated) = if woken.is_empty() && grows.rereads.is_empty() {
            if grows.reorder.is_empty() {
                (BTreeMap::new(), BTreeSet::new())
            } else {
                let waiting: Vec<TaskId> = tasks
                    .graph()
                    .waiting
                    .iter()
                    .copied()
                    .filter(|&id| {
                        self.tile_of(id, tasks)
                            .is_some_and(|tile| grows.reorder.contains(&tile.stage().deliverable))
                    })
                    .collect();
                if waiting.is_empty() {
                    (BTreeMap::new(), BTreeSet::new())
                } else {
                    self.reads_of(at, &ReadOverlay::empty(), tasks, waiting)?
                }
            }
        } else {
            let joined_shapes: Vec<(TaskId, Vec<ShapeMoved>)> = joined_shapes.into_iter().collect();
            let overlay = ReadOverlay {
                woken: &woken,
                rereads: &grows.rereads,
                joined_shapes: &joined_shapes,
            };
            let waiting: Vec<TaskId> = tasks.graph().waiting.iter().copied().collect();
            self.reads_of(at, &overlay, tasks, waiting)?
        };
        let Grows {
            rereads,
            born,
            wakes,
            lacks,
            reorder,
        } = grows;
        let mut tiles = Vec::new();
        for born in born {
            let work = self.work_over(&rereads, &born.stage);
            let cut = PlanTile::born(&born.stage, work, &self.read.measures, &born.units);
            tiles.extend(cut.into_iter().map(|tile| BornTile {
                tile,
                why: born.why,
                after: born.after.clone(),
            }));
        }
        keys_free(|key| self.tile(key), tiles.iter().map(|born| &born.tile))?;
        Ok(Growth {
            rereads,
            born: tiles,
            wakes,
            lacks,
            reorder,
            reads,
            evaluated,
        })
    }

    /// The work of `stage` as `rereads`, a growth's, leave it.
    fn work_over<'w>(&'w self, rereads: &'w [(Stage, Work)], stage: &Stage) -> Option<&'w Work> {
        (rereads.iter().rev())
            .find(|(reread, _)| reread == stage)
            .map(|(_, work)| work)
            .or_else(|| self.works.get(stage))
    }

    /// Applies `growth` to the plan of `tasks`: each stage moved to what it reads anew, a tile and a waiting task for each share of the units brought into being within their layer's task room, each wake joined to a task of its tile that has not started and holds its units or has room for them, or added as a task that waits, and each task the growth touched ordered by the plan's one rule, but for a task woken ahead of another, which keeps no wait on that one or on a task that waits on it. Gives the tasks woken.
    pub fn grow(&mut self, growth: Growth, tasks: &mut impl PlanTasksMut) -> Vec<TaskId> {
        let Growth {
            rereads,
            born,
            wakes,
            lacks,
            reorder: _,
            reads,
            evaluated,
        } = growth;
        for (stage, now) in &rereads {
            self.reread(stage, now);
        }
        let PlanRead {
            unrealized, waits, ..
        } = Arc::make_mut(&mut self.read);
        read_lacks(unrealized, &lacks, waits);
        let mut fresh: BTreeSet<LayerUnit> = evaluated.clone();
        fresh.extend(reads.keys().cloned());
        let held_reads = Arc::make_mut(&mut self.reads);
        for unit in &evaluated {
            held_reads.remove(unit);
        }
        held_reads.extend(reads);
        let mut touched: BTreeSet<TaskId> = BTreeSet::new();
        for BornTile { tile, why, after } in born {
            let stage = tile.stage().clone();
            let units = tile.units().to_vec();
            let key = self.add_tile(tile, tasks.clock());
            let to_write = |unit: &UnitKey| {
                (self.read.unrealized).to_write(&LayerUnit::of(&stage, unit.clone()))
            };
            let stage_work = self.works.get(&stage);
            let isolate =
                |unit: &UnitKey| self.unit_isolates_in_tile(&stage, stage_work, &units, unit);
            let room = stage.layer.facts().task_room;
            for share in shares_isolating(units.clone(), room, to_write, isolate) {
                touched.insert(born_task(key.clone(), share, why, &after, tasks));
            }
        }
        let mut woken: Vec<(TaskId, Option<TaskId>)> = Vec::new();
        for wake in wakes {
            for wake in Self::by_holder(wake, &*tasks) {
                let ahead = wake.ahead;
                woken.push((self.woken(wake, tasks).task(), ahead));
            }
        }
        let woke: Vec<TaskId> = woken.iter().map(|&(task, _)| task).collect();
        touched.extend(&woke);
        if !fresh.is_empty() {
            for &id in &tasks.graph().waiting {
                if (self.layer_units_of(id, tasks).iter()).any(|unit| fresh.contains(unit)) {
                    touched.insert(id);
                }
            }
            // Clear stale same-tile tiebreaker edges among waiting touched tasks so updated `needs_given` edges can reorder them cleanly before tiebreakers are re-added.
            let waiting_touched: Vec<(TaskId, TileKey)> = touched
                .iter()
                .copied()
                .filter(|id| tasks.graph().waiting.contains(id))
                .filter_map(|id| Some((id, tasks.task(id)?.tile.clone())))
                .collect();
            for (id, tile) in &waiting_touched {
                for (other, other_tile) in &waiting_touched {
                    if id != other && tile == other_tile {
                        unwait(tasks, *id, *other);
                    }
                }
            }
        }
        for &id in &touched {
            self.link_structural(id, tasks);
        }
        for id in touched {
            self.link(id, tasks);
        }
        for (id, ahead) in woken {
            let Some(ahead) = ahead else {
                continue;
            };
            let deps = tasks.task(id).map_or_default(|task| task.deps.clone());
            for dep in deps {
                if dep == ahead || tasks.graph().waits_on(dep, ahead) {
                    unwait(tasks, id, dep);
                }
            }
        }
        woke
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
        let Some(work) = stage_work else {
            return false;
        };
        let lu = LayerUnit::of(stage, unit.clone());
        self.reads.get(&lu).is_some_and(|r| {
            r.needs.iter().any(|token| {
                if !matches!(token, Token::Content(_)) {
                    return false;
                }
                let covered_by_stage = work.units().iter().any(|(other_key, other_unit)| {
                    other_key != unit
                        && other_unit
                            .stated()
                            .outputs()
                            .iter()
                            .any(|out| token.covered_by_output(out))
                });
                if !covered_by_stage {
                    return false;
                }
                let covered_in_tile = tile_units.iter().any(|other_key| {
                    other_key != unit
                        && work.units().get(other_key).is_some_and(|other_unit| {
                            other_unit
                                .stated()
                                .outputs()
                                .iter()
                                .any(|out| token.covered_by_output(out))
                        })
                });
                let shared_by_all_in_tile = tile_units.iter().all(|other_key| {
                    let other_lu = LayerUnit::of(stage, other_key.clone());
                    self.reads
                        .get(&other_lu)
                        .is_some_and(|or| or.needs.contains(token))
                });
                covered_in_tile || !shared_by_all_in_tile
            })
        })
    }

    /// The task `wake` joins or adds, waiting on what the wake names. A task that held a unit of the wake and has no room for it gives it up, with the changed parts only it reads.
    fn woken(&self, mut wake: Wake, tasks: &mut impl PlanTasksMut) -> Woke {
        let found = self.join_target(&wake, &*tasks, &self.read.unrealized);
        let holder = Self::holder(&wake, &*tasks).filter(|holder| Some(*holder) != found);
        if let Some(holder) = holder {
            let gave = self.give_up(holder, &wake, tasks);
            merge(&mut wake.changed, gave);
        }
        if let Some(at) = found {
            for dep in wake.after {
                wait(tasks, at, dep);
            }
            if let Some(task) = tasks.task_mut(at) {
                if task.follows && wake.why == TaskWhy::InputsChanged {
                    task.follows = false;
                    task.why.retain(|w| *w != TaskWhy::Follows);
                }
                // A task stays fresh while nothing it holds stood before: its files are written whole, so no part of them changed.
                if task.fresh
                    && let Some(stage) = self.tile(&wake.tile).map(PlanTile::stage)
                    && wake.units.iter().any(|unit| {
                        self.read
                            .stood
                            .contains(&LayerUnit::of(stage, unit.clone()))
                    })
                {
                    task.fresh = false;
                }
                merge(&mut task.stale, wake.units);
                if !task.fresh {
                    merge(&mut task.changed, wake.changed);
                }
                merge(&mut task.shapes, wake.shapes);
                merge(&mut task.why, vec![wake.why]);
            }
            return Woke::Joined(at);
        }
        let mut deps = wake.after;
        deps.sort_unstable();
        deps.dedup();
        let task = Task {
            deps,
            changed: wake.changed,
            shapes: wake.shapes,
            ..Task::on(wake.tile, wake.units, Direction::Carry, wake.why)
        };
        Woke::Added(add_task(tasks, task))
    }

    /// The waiting tasks of `wake`'s tile that a wake may join: narrow carries (plus waiting
    /// `follows` placeholders when an `InputsChanged` wake identifies the exact stale units).
    fn joinable<'t>(wake: &Wake, tasks: &'t impl PlanTasks) -> Vec<(TaskId, &'t Task)> {
        (tasks.graph().waiting_on_tile(&wake.tile).into_iter())
            .filter_map(|id| Some((id, tasks.task(id)?)))
            .filter(|(_, task)| {
                !task.wide
                    && task.direction.is_carry()
                    && (!task.follows || wake.why == TaskWhy::InputsChanged)
            })
            .collect()
    }

    /// `wake` as wakes whose units one waiting task holds at most, so [`Plan::woken`] leaves no unit in two tasks: the first task that holds units of it keeps the ones no task holds beside its own, and each further one takes its own.
    fn by_holder(mut wake: Wake, tasks: &impl PlanTasks) -> Vec<Wake> {
        let mut others = Vec::new();
        let holds = |task: &Task| wake.units.iter().any(|unit| task.stale.contains(unit));
        let holders: Vec<Vec<UnitKey>> = (Self::joinable(&wake, tasks).into_iter())
            .filter(|(_, task)| holds(task))
            .map(|(_, task)| task.stale.clone())
            .collect();
        for held in holders.into_iter().skip(1) {
            let (theirs, rest): (Vec<UnitKey>, Vec<UnitKey>) =
                (wake.units.into_iter()).partition(|unit| held.contains(unit));
            wake.units = rest;
            if !theirs.is_empty() {
                others.push(Wake {
                    units: theirs,
                    ..wake.clone()
                });
            }
        }
        let mut wakes = vec![wake];
        wakes.append(&mut others);
        wakes
    }

    /// The joinable task that holds a unit of `wake` already.
    fn holder(wake: &Wake, tasks: &impl PlanTasks) -> Option<TaskId> {
        (Self::joinable(wake, tasks).into_iter())
            .find(|(_, task)| wake.units.iter().any(|unit| task.stale.contains(unit)))
            .map(|(id, _)| id)
    }

    /// The task `wake` joins, if any: the joinable task that holds a unit of the wake while the wake's units are all it holds, or stay within its layer's task room there and it does not wait on the task the wake runs ahead of; else the first other joinable task that does not wait on that one and that they stay within the room of, by what `unrealized` counts each unit must newly write. A wake that adds no node joins the first.
    fn join_target(
        &self,
        wake: &Wake,
        tasks: &impl PlanTasks,
        unrealized: &UnrealizedUnits,
    ) -> Option<TaskId> {
        let stage = self.tile(&wake.tile)?.stage();
        let to_write = |unit: &UnitKey| unrealized.to_write(&LayerUnit::of(stage, unit.clone()));
        let room = stage.layer.facts().task_room;
        let adds: usize = wake.units.iter().map(to_write).sum();
        let fits = |task: &Task| {
            let load: usize = (task.stale.iter())
                .filter(|unit| !wake.units.contains(unit))
                .map(to_write)
                .sum();
            adds == 0 || load.saturating_add(adds) <= room
        };
        let behind =
            |id: TaskId| (wake.ahead).is_some_and(|ahead| tasks.graph().waits_on(id, ahead));
        let joinable = Self::joinable(wake, tasks);
        let holder = Self::holder(wake, tasks);
        if let Some((id, task)) = joinable.iter().find(|(id, _)| Some(*id) == holder) {
            let only = task.stale.iter().all(|unit| wake.units.contains(unit));
            if only || (fits(task) && !behind(*id)) {
                return Some(*id);
            }
        }
        (joinable.into_iter())
            .find(|(id, task)| Some(*id) != holder && !behind(*id) && fits(task))
            .map(|(id, _)| id)
    }

    /// Takes `wake`'s units out of task `holder` of `tasks`, with the changed parts only those units read: the parts it gives up.
    fn give_up(&self, holder: TaskId, wake: &Wake, tasks: &mut impl PlanTasksMut) -> Vec<PartKey> {
        let work = self
            .tile(&wake.tile)
            .and_then(|tile| self.works.get(tile.stage()));
        let Some(task) = tasks.task_mut(holder) else {
            return Vec::new();
        };
        task.stale.retain(|unit| !wake.units.contains(unit));
        let read = |units: &[UnitKey]| -> BTreeSet<NodeKey> {
            (units.iter())
                .flat_map(|unit| work.into_iter().flat_map(|work| work.nodes_of(unit)))
                .collect()
        };
        let (kept, moved) = (read(&task.stale), read(&wake.units));
        let (gave, changed) = (task.changed.iter().cloned()).partition(|part: &PartKey| {
            part.node()
                .is_some_and(|node| moved.contains(&node) && !kept.contains(&node))
        });
        task.changed = changed;
        gave
    }

    /// Adds `tile`, whose key [`keys_free`] found free in this plan, counted by `clock`, unless the plan holds it already: the one way a tile joins a plan that stands. Gives its key.
    fn add_tile(&mut self, tile: PlanTile, clock: &mut Clock) -> TileKey {
        let key = tile.key().clone();
        if self.tiles_by_key.contains_key(&key) {
            return key;
        }
        Arc::make_mut(&mut self.tiles_by_key).insert(key.clone(), self.tiles.tiles.len());
        let tile_index = Arc::make_mut(&mut self.tile_index);
        for unit in tile.units() {
            tile_index
                .entry(LayerUnit::of(tile.stage(), unit.clone()))
                .or_default()
                .push(key.clone());
        }
        self.tiles.edit(clock).tiles.push(tile);
        key
    }

    /// Orders task `id` among `tasks` using only structural dependencies (`needs_given`, batches, reworks, and cross-tile reads) without same-tile id tiebreakers, so dependency edges take precedence over creation order.
    fn link_structural(&self, id: TaskId, tasks: &mut impl PlanTasksMut) {
        let open: Vec<TaskId> = tasks.graph().open.iter().copied().collect();
        for other in open {
            if other != id && self.waits_with(id, other, tasks, false) {
                wait(tasks, id, other);
            }
        }
        let waiting: Vec<TaskId> = tasks.graph().waiting.iter().copied().collect();
        for other in waiting {
            if other != id && self.waits_with(other, id, tasks, false) {
                wait(tasks, other, id);
            }
        }
    }

    /// Orders task `id` among `tasks` by [`Plan::waits`], the one rule of a change's order: it waits on each open task it waits on, and each task that has not started that waits on it waits on it; a wait that would close a cycle is left out. Every path that adds a task or a unit's reads goes through it, so a task is ready only once each task it reads from closed.
    fn link(&self, id: TaskId, tasks: &mut impl PlanTasksMut) {
        let open: Vec<TaskId> = tasks.graph().open.iter().copied().collect();
        for other in open {
            if other != id && self.waits(id, other, tasks) {
                wait(tasks, id, other);
            }
        }
        let waiting: Vec<TaskId> = tasks.graph().waiting.iter().copied().collect();
        for other in waiting {
            if other != id && self.waits(other, id, tasks) {
                wait(tasks, other, id);
            }
        }
    }

    /// Whether task `a` of `tasks` waits on task `b`: a task of a pass's batch is waited on by each task whose work reads rows; a carry that does not follow waits on a task that gives what its units need; a task waits on an earlier task whose grant holds an output a cascade reworks that its own grant holds; else a task waits on an earlier task of its tile, a carry back on an earlier carry back, and, apart from carry backs, on a task whose tile holds a unit its tile's units wait on or follow, or on an earlier task that writes an output with it.
    fn waits(&self, a: TaskId, b: TaskId, tasks: &impl PlanTasks) -> bool {
        self.waits_with(a, b, tasks, true)
    }

    fn waits_with(
        &self,
        a: TaskId,
        b: TaskId,
        tasks: &impl PlanTasks,
        same_tile_tiebreak: bool,
    ) -> bool {
        let (Some(task), Some(other)) = (tasks.task(a), tasks.task(b)) else {
            return false;
        };
        let (Some(tile), Some(other_tile)) = (self.tile(&task.tile), self.tile(&other.tile)) else {
            return false;
        };
        if other.batch.is_some() {
            return task.batch.is_none()
                && (self.works.get(tile.stage())).is_some_and(|w| !w.rows().reads.is_empty());
        }
        if other.audit.is_some() {
            if task.direction.is_back() {
                return false;
            }
            if tile.stage() == other_tile.stage() {
                return task.audit.is_none();
            }
            return self.task_depends_on_stage(a, other_tile.stage(), tasks);
        }
        if task.audit.is_some() {
            if tile.stage() == other_tile.stage() || other.direction.is_back() {
                return false;
            }
            return self.task_depends_on_stage(a, other_tile.stage(), tasks);
        }
        if task.direction.is_carry()
            && (!task.follows || tile.stage().deliverable != other_tile.stage().deliverable)
            && self.needs_given(a, (b, other_tile), tasks)
        {
            return true;
        }
        let earlier = b < a;
        if earlier && self.rework_together(a, b, tasks) {
            return true;
        }
        if task.tile == other.tile {
            // Only a carry goes ahead of its turn's order: an import that needs what this task writes waits on none of it.
            let needs_this = other.direction.is_carry() && self.needs_given(b, (a, tile), tasks);
            return same_tile_tiebreak && earlier && !needs_this;
        }
        match (task.direction.is_back(), other.direction.is_back()) {
            (true, true) => earlier,
            (true, false) | (false, true) => false,
            (false, false) => {
                reads(&self.works, (tile, &|_| true), other_tile)
                    || (earlier && write_together(&self.works, tile, other_tile))
            }
        }
    }

    /// Returns an empty [`Grows`] built by this plan, for callers that accumulate wakes or reorders.
    #[must_use]
    pub fn empty_grows(&self) -> Grows {
        let _ = self;
        Grows::empty()
    }

    /// Returns a [`Grows`] marking waiting tasks of `deliverable` to re-read their layer's `order`.
    #[must_use]
    pub fn reorder_grows(&self, deliverable: NodeKey) -> Grows {
        let _ = self;
        let mut grows = Grows::empty();
        grows.reorder.push(deliverable);
        grows
    }

    /// The units task `id` actually acts on for dependency checks: its `stale` units when non-empty, all units of its stage for stage-wide audit tasks whose `stale` is empty, falling back to its tile's units for `follows` and `batch` tasks.
    fn active_layer_units(&self, id: TaskId, tasks: &impl PlanTasks) -> Vec<LayerUnit> {
        let Some(task) = tasks.task(id) else {
            return Vec::new();
        };
        let Some(tile) = self.tile(&task.tile) else {
            return Vec::new();
        };
        if !task.stale.is_empty() {
            return task
                .stale
                .iter()
                .map(|unit| LayerUnit::of(tile.stage(), unit.clone()))
                .collect();
        }
        if task.audit.is_some() {
            return self.works.get(tile.stage()).map_or_default(|work| {
                work.units()
                    .keys()
                    .map(|unit| LayerUnit::of(tile.stage(), unit.clone()))
                    .collect()
            });
        }
        self.layer_units_of(id, tasks)
    }

    /// Whether task `b`, of tile `tile`, gives what a unit of task `a` needs, by the reads the plan keeps of their units and the content of the outputs `b` writes.
    fn needs_given(
        &self,
        a: TaskId,
        (b, tile): (TaskId, &PlanTile),
        tasks: &impl PlanTasks,
    ) -> bool {
        let tokens = |id: TaskId, of: fn(&Reads) -> &BTreeSet<Token>| {
            (self.active_layer_units(id, tasks).iter())
                .filter_map(|unit| self.reads.get(unit))
                .flat_map(of)
                .cloned()
                .collect::<BTreeSet<Token>>()
        };
        let needs = tokens(a, |read| &read.needs);
        if needs.is_empty() {
            return false;
        }
        let outputs: BTreeSet<&fair_base::RepoEntry> = match self.works.get(tile.stage()) {
            None => BTreeSet::new(),
            Some(work) => match tasks.task(b).filter(|other| !other.stale.is_empty()) {
                Some(other) => other
                    .stale
                    .iter()
                    .filter_map(|key| work.units().get(key))
                    .flat_map(|unit| unit.stated().outputs())
                    .collect(),
                None => outputs_of(tile, work),
            },
        };
        let gives = tokens(b, |read| &read.gives);
        let gives: BTreeSet<&Token> = gives.iter().collect();
        needs.iter().any(|token| given(token, &outputs, &gives))
    }

    /// Adds one task per batch to `tasks`, each staged under its batch's own stage, with `works`, each pass stage's work, and makes every open task of a work whose units read rows wait on them: the tasks added, which wait and run apart like any other.
    ///
    /// # Errors
    /// A batch's tile has the key of a tile that differs from it, and nothing is added.
    pub fn add_pass(
        &mut self,
        batches: Vec<Batch>,
        works: BTreeMap<Stage, Work>,
        tasks: &mut impl PlanTasksMut,
    ) -> Result<Vec<TaskId>, ScheduleError> {
        let mut held = Arc::clone(&self.works);
        for (stage, work) in works {
            Arc::make_mut(&mut held).insert(stage, work);
        }
        let batches: Vec<(Batch, PlanTile)> = (batches.into_iter())
            .filter_map(|batch| {
                let stage = held.stage_of(batch.stage())?.clone();
                let work = held.get(&stage);
                let tile = PlanTile::batch(stage.clone(), work, batch.part().clone());
                Some((batch, tile))
            })
            .collect();
        keys_free(|key| self.tile(key), batches.iter().map(|(_, tile)| tile))?;
        self.works = held;
        let mut added = Vec::new();
        for (batch, tile) in batches {
            let key = self.add_tile(tile, tasks.clock());
            let task = Task {
                batch: Some(batch),
                ..Task::on(key, Vec::new(), Direction::Carry, TaskWhy::Pass)
            };
            added.push(add_task(tasks, task));
        }
        for &batch in &added {
            self.link(batch, tasks);
        }
        Ok(added)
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
        if tasks.task(id).is_none_or(|task| task.direction.is_back()) {
            return false;
        }
        let Some(tile) = self.tile_of(id, tasks) else {
            return false;
        };
        match self.works.stage_of(stage) {
            Some(target) => is_stage_or_earlier(tile.stage(), target),
            None => tile.stage().key() == *stage,
        }
    }

    /// Whether every non-back task in `tasks` belonging to `stage` or an earlier-rank stage of the
    /// same `(deliverable, kind)` is closed.
    #[must_use]
    pub fn stage_ready_for_audit(&self, stage: &StageKey, tasks: &impl PlanTasks) -> bool {
        !tasks
            .graph()
            .open_ids()
            .iter()
            .any(|&id| self.task_blocks_stage_audit(id, stage, tasks))
    }

    /// Stages in this plan that opted into post-carry auditing and currently hold an open
    /// non-audit forward-carry task in `tasks`.
    #[must_use]
    pub fn open_auditing_carry_stages(&self, tasks: &impl PlanTasks) -> BTreeSet<StageKey> {
        if self.read.auditing_stages.is_empty() {
            return BTreeSet::new();
        }
        tasks
            .graph()
            .open_ids()
            .iter()
            .copied()
            .filter_map(|id| {
                let task = tasks.task(id)?;
                if task.audit.is_some() || !task.direction.is_carry() {
                    return None;
                }
                let stage = self.tile_of(id, tasks)?.stage().key();
                self.read.auditing_stages.contains(&stage).then_some(stage)
            })
            .collect()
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
        if ready.is_empty() || pending_stages.is_empty() {
            return ready;
        }
        ready.sort_unstable();
        let stages: Vec<&StageKey> = pending_stages.iter().collect();
        let stage_index: BTreeMap<&StageKey, usize> = stages
            .iter()
            .enumerate()
            .map(|(idx, &stage)| (stage, idx))
            .collect();
        let candidates: Vec<(TaskId, Vec<usize>)> = ready
            .iter()
            .map(|&id| {
                (
                    id,
                    self.pending_dep_stages(id, &stages, &stage_index, tasks),
                )
            })
            .collect();
        if candidates.iter().all(|(_, deps)| deps.is_empty()) {
            return ready;
        }
        let graph = tasks.graph();
        let mut edges: BTreeMap<BarrierNode, Vec<BarrierNode>> = BTreeMap::new();
        for &id in graph.open_ids() {
            if let Some(deps) = graph.deps.get(&id) {
                let open_deps: Vec<BarrierNode> = deps
                    .iter()
                    .copied()
                    .filter(|dep| graph.open.contains(dep))
                    .map(BarrierNode::Task)
                    .collect();
                if !open_deps.is_empty() {
                    edges.insert(BarrierNode::Task(id), open_deps);
                }
            }
        }
        for (idx, &stage_key) in stages.iter().enumerate() {
            let open_stage_tasks: Vec<BarrierNode> = graph
                .open_ids()
                .iter()
                .copied()
                .filter(|&id| self.task_blocks_stage_audit(id, stage_key, tasks))
                .map(BarrierNode::Task)
                .collect();
            if !open_stage_tasks.is_empty() {
                edges.insert(BarrierNode::Stage(idx), open_stage_tasks);
            }
        }
        let mut unblocked = Vec::with_capacity(candidates.len());
        for (id, dep_stages) in candidates {
            let from = BarrierNode::Task(id);
            let mut blocked = false;
            for stage_idx in dep_stages {
                let to = BarrierNode::Stage(stage_idx);
                if !can_reach(&edges, to, from) {
                    edges.entry(from).or_default().push(to);
                    blocked = true;
                }
            }
            if !blocked {
                unblocked.push(id);
            }
        }
        unblocked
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
        if tasks.task(id).is_none_or(|task| task.direction.is_back()) {
            return Vec::new();
        }
        let own_stage = self.tile_of(id, tasks).map(|tile| tile.stage().key());
        let mut dep_stages: BTreeSet<usize> = tasks
            .graph()
            .upstream(id)
            .into_iter()
            .filter_map(|dep| {
                let stage = self.tile_of(dep, tasks)?.stage().key();
                (Some(&stage) != own_stage.as_ref())
                    .then(|| stage_index.get(&stage).copied())
                    .flatten()
            })
            .collect();
        for (idx, &stage_key) in stages.iter().enumerate() {
            if Some(stage_key) == own_stage.as_ref() || dep_stages.contains(&idx) {
                continue;
            }
            if let Some(stage) = self.works.stage_of(stage_key)
                && self.task_structurally_depends_on_stage(id, stage, tasks)
            {
                dep_stages.insert(idx);
            }
        }
        dep_stages.into_iter().collect()
    }

    /// Whether `id` depends on `stage` either through existing `TaskGraph` dependencies or through
    /// structural layer reads/tokens.
    fn task_depends_on_stage(&self, id: TaskId, stage: &Stage, tasks: &impl PlanTasks) -> bool {
        if tasks
            .graph()
            .upstream(id)
            .into_iter()
            .any(|dep| self.tile_of(dep, tasks).is_some_and(|t| t.stage() == stage))
        {
            return true;
        }
        self.task_structurally_depends_on_stage(id, stage, tasks)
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
        let Some(task) = tasks.task(id) else {
            return false;
        };
        let Some(tile) = self.tile(&task.tile) else {
            return false;
        };
        if tile.stage() == stage || task.direction.is_back() {
            return false;
        }
        let active_units = self.active_layer_units(id, tasks);
        if tile.stage().deliverable == stage.deliverable
            && let Some(work) = self.works.get(tile.stage())
            && let Some(target_work) = self.works.get(stage)
            && active_units
                .iter()
                .filter_map(|lu| work.units().get(&lu.unit))
                .map(WorkUnit::stated)
                .flat_map(|unit| unit.waits_on().iter().chain(unit.follows()))
                .any(|(layer, unit)| {
                    *layer == *stage.layer.name() && target_work.units().contains_key(unit)
                })
        {
            return true;
        }
        if !task.direction.is_carry()
            || (task.follows && tile.stage().deliverable == stage.deliverable)
        {
            return false;
        }
        let needs: BTreeSet<&Token> = active_units
            .iter()
            .filter_map(|lu| self.reads.get(lu))
            .flat_map(|r| r.needs.iter())
            .collect();
        if needs.is_empty() {
            return false;
        }
        let Some(work) = self.works.get(stage) else {
            return false;
        };
        let outputs: BTreeSet<&fair_base::RepoEntry> = work
            .units()
            .values()
            .flat_map(|unit| unit.stated().outputs())
            .collect();
        let gives: BTreeSet<&Token> = work
            .units()
            .keys()
            .filter_map(|unit| self.reads.get(&LayerUnit::of(stage, unit.clone())))
            .flat_map(|r| r.gives.iter())
            .collect();
        needs.iter().any(|token| given(token, &outputs, &gives))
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
        if audit_tasks.is_empty() {
            return;
        }
        let stage_tasks: Vec<TaskId> = tasks
            .graph()
            .tiles
            .keys()
            .copied()
            .filter(|id| {
                !audit_tasks.contains(id)
                    && self
                        .tile_of(*id, tasks)
                        .is_some_and(|tile| tile.stage() == stage)
            })
            .collect();
        let downstream = tasks.graph().downstream_of(stage_tasks);
        let waiting: Vec<TaskId> = tasks.graph().waiting.iter().copied().collect();
        for id in waiting {
            if audit_tasks.contains(&id) {
                continue;
            }
            let Some(task) = tasks.task(id) else {
                continue;
            };
            if task.direction.is_back() {
                continue;
            }
            let same_stage = self
                .tile_of(id, tasks)
                .is_some_and(|tile| tile.stage() == stage);
            let should_wait = if same_stage {
                task.audit.is_none()
            } else {
                downstream.contains(&id)
                    || self.task_structurally_depends_on_stage(id, stage, tasks)
            };
            if should_wait {
                for &audit_id in audit_tasks {
                    wait(tasks, id, audit_id);
                }
            }
        }
    }

    /// Adds a read-only adversarial critic task for `stage` on a fresh synthetic tile (scoped by
    /// `tag`, `round`, and `pass`) so it always launches in a brand-new worker session isolated
    /// from prior tasks and prior audit rounds, wiring it ahead of waiting same-stage carry tasks
    /// and downstream tasks that depend on `stage`. Adds none for a stage the plan has no work of.
    ///
    /// # Errors
    /// The critic's tile has the key of a tile that differs from it, and nothing is added.
    pub fn add_audit_critic(
        &mut self,
        stage: &StageKey,
        tag: &str,
        round: u32,
        pass: u32,
        consolidator_passes: u32,
        tasks: &mut impl PlanTasksMut,
    ) -> Result<Option<TaskId>, ScheduleError> {
        let Some(stage) = self.works.stage_of(stage).cloned() else {
            return Ok(None);
        };
        let part: UnitKey = format!("__critic_{tag}_r{round}_p{pass}")
            .parse()
            .unwrap_or(fair_base::fixed!(UnitKey, "__critic"));
        let tile = PlanTile::batch(stage.clone(), self.works.get(&stage), part);
        keys_free(|key| self.tile(key), [&tile])?;
        let key = self.add_tile(tile, tasks.clock());
        let task = Task {
            audit: Some(AuditTask::Critic {
                pass,
                consolidator_passes,
            }),
            ..Task::on(key, Vec::new(), Direction::Carry, TaskWhy::Critic)
        };
        let id = add_task(tasks, task);
        self.link(id, tasks);
        self.wire_downstream_after_audit(&stage, &[id], tasks);
        Ok(Some(id))
    }

    /// Adds one finding-scoped cross-tile consolidator task per cluster in `clusters` for `stage`,
    /// each on a fresh synthetic tile (scoped by `tag`, `round`, `pass`, and cluster index) with
    /// `stale` set to the stage's module units covering its cluster files and sequential `deps`
    /// for any `wait_on` edges, wiring each added consolidator ahead of waiting same-stage carry
    /// tasks and downstream tasks that depend on `stage`.
    ///
    /// # Errors
    /// A consolidator's tile has the key of a tile that differs from it, and nothing is added.
    pub fn add_audit_consolidators(
        &mut self,
        stage: &StageKey,
        tag: &str,
        round: u32,
        pass: u32,
        clusters: &[ConsolidatorCluster],
        tasks: &mut impl PlanTasksMut,
    ) -> Result<Vec<TaskId>, ScheduleError> {
        let Some(stage) = self.works.stage_of(stage).cloned() else {
            return Ok(Vec::new());
        };
        let tiles: Vec<PlanTile> = (0..clusters.len())
            .map(|idx| {
                let part: UnitKey = format!("__consolidate_{tag}_r{round}_p{pass}_c{idx}")
                    .parse()
                    .unwrap_or(fair_base::fixed!(UnitKey, "__consolidate"));
                PlanTile::batch(stage.clone(), self.works.get(&stage), part)
            })
            .collect();
        keys_free(|key| self.tile(key), &tiles)?;
        let mut added = Vec::new();
        for (cluster, tile) in clusters.iter().zip(tiles) {
            let covered_units: Vec<UnitKey> = self.works.get(&stage).map_or_default(|work| {
                let mut units = BTreeSet::new();
                for path in &cluster.files {
                    let stage_writes = work.units().values().any(|unit| unit.writes(path));
                    for (unit_key, unit) in work.units() {
                        let covers = if stage_writes {
                            unit.writes(path)
                        } else {
                            unit.may_edit(path)
                        };
                        if covers {
                            units.insert(unit_key.clone());
                        }
                    }
                }
                units.into_iter().collect()
            });
            let key = self.add_tile(tile, tasks.clock());
            let mut deps: Vec<TaskId> = cluster
                .wait_on
                .iter()
                .filter_map(|&dep_idx| added.get(dep_idx).copied())
                .collect();
            deps.sort_unstable();
            deps.dedup();
            let task = Task {
                deps,
                audit: Some(AuditTask::Consolidate {
                    pass,
                    files: cluster.files.clone(),
                    findings: cluster.findings.clone(),
                }),
                ..Task::on(key, covered_units, Direction::Carry, TaskWhy::Consolidate)
            };
            let id = add_task(tasks, task);
            self.link(id, tasks);
            added.push(id);
        }
        self.wire_downstream_after_audit(&stage, &added, tasks);
        Ok(added)
    }

    /// Whether tasks `a` and `b` of `tasks` both hold in their grants an output the plan's cascade reworks: the writers of a reworked output across stages, where [`write_together`] orders the writers of one output within a stage.
    fn rework_together(&self, a: TaskId, b: TaskId, tasks: &impl PlanTasks) -> bool {
        if self.reworks.is_empty() {
            return false;
        }
        let granted = |id: TaskId| {
            let tile = self.tile_of(id, tasks)?;
            let units = self.units_of(id, tasks);
            let work = self.works.get(tile.stage())?;
            Some(
                work.paths_of(&units)
                    .granted::<BTreeSet<_>>(self.reworks.iter()),
            )
        };
        let (Some(a), Some(b)) = (granted(a), granted(b)) else {
            return false;
        };
        a.iter().any(|path| b.contains(path))
    }

    /// The units task `id` of `tasks` writes, each with its stage.
    fn layer_units_of(&self, id: TaskId, tasks: &impl PlanTasks) -> Vec<LayerUnit> {
        let Some(tile) = self.tile_of(id, tasks) else {
            return Vec::new();
        };
        (self.units_of(id, tasks).into_iter())
            .map(|unit| LayerUnit::of(tile.stage(), unit))
            .collect()
    }

    /// Whether `now`, `stage`'s work over newer files, reads other than the plan has it, or states a unit it lacks.
    fn rereads(&self, stage: &Stage, now: &Work) -> bool {
        self.works
            .get(stage)
            .is_some_and(|work| work.has_changes(now))
    }

    /// The units `now`, `stage`'s work over newer files, states that the plan's work lacks: those a result's rows brought into being.
    fn born(&self, stage: &Stage, now: &Work) -> Vec<UnitKey> {
        (self.works.get(stage)).map_or_else(Vec::new, |work| work.born(now))
    }

    /// Each unit of `stage` that reads in `now`, its work read again over a result whose rows wake the work by `RowUse::Wakes`, a part the change asks to carry it did not read in the plan, with those parts: the one way a result's rows wake a unit.
    fn gained(&self, stage: &Stage, now: &Work) -> Vec<(UnitKey, Vec<PartKey>)> {
        self.works
            .get(stage)
            .map_or_else(Vec::new, |work| work.gained_parts(now, &self.read.changed))
    }

    /// Moves what each unit of `stage` reads, and its inputs, to what `now` says.
    fn reread(&mut self, stage: &Stage, now: &Work) {
        if let Some(work) = Arc::make_mut(&mut self.works).get_mut(stage) {
            work.reread(now);
        }
    }

    /// The tiles as the next plan settles them: its own, over the tiles of `before` of each live stage it cut no tile of, as a pass's plan cuts none of the stages it plans, pruning tiles of removed stages. A tile of no units, such as an audit's or a batch's, cuts nothing of its stage.
    #[must_use]
    pub fn settled(&self, before: &[SettledTile]) -> Vec<SettledTile> {
        let cut: BTreeSet<StageKey> = (self.tiles().iter())
            .filter(|tile| !tile.units().is_empty())
            .map(|tile| tile.stage().key())
            .collect();
        let kept = (before.iter()).filter(|tile| {
            !cut.contains(tile.stage()) && self.works.stage_of(tile.stage()).is_some()
        });
        let measures = &self.read.measures;
        (self.tiles().iter())
            .filter(|tile| !tile.units().is_empty())
            .filter_map(|tile| {
                Some(SettledTile::of(
                    tile,
                    measures,
                    self.works.get(tile.stage())?,
                ))
            })
            .chain(kept.cloned())
            .collect()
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
        Self {
            woken: &[],
            rereads: &[],
            joined_shapes: &[],
        }
    }
}

impl Plan {
    /// What each layer's `order` says of the units of `ids` among `tasks` and of `overlay.woken`, and the full set of units evaluated.
    fn reads_of(
        &self,
        at: &Revision<'_>,
        overlay: &ReadOverlay<'_>,
        tasks: &impl PlanTasks,
        ids: Vec<TaskId>,
    ) -> Result<(BTreeMap<LayerUnit, Reads>, BTreeSet<LayerUnit>), ScheduleError> {
        let mut units: BTreeMap<Stage, BTreeSet<UnitKey>> = BTreeMap::new();
        let mut shapes: BTreeMap<Stage, BTreeMap<UnitKey, Vec<ShapeMoved>>> = BTreeMap::new();
        for id in ids {
            let Some(task) = tasks.task(id) else {
                continue;
            };
            let Some(tile) = self.tile(&task.tile) else {
                continue;
            };
            let entry = units.entry(tile.stage().clone()).or_default();
            entry.extend(task.stale.iter().cloned());
            if task.follows {
                entry.extend(tile.units().iter().cloned());
            }
            for unit in &task.stale {
                let held = (shapes.entry(tile.stage().clone()).or_default())
                    .entry(unit.clone())
                    .or_default();
                merge(held, task.shapes.clone());
                if let Some((_, extra)) =
                    (overlay.joined_shapes.iter()).find(|(task_id, _)| *task_id == id)
                {
                    merge(held, extra.clone());
                }
            }
        }
        for ((stage, unit), moved) in overlay.woken {
            units.entry(stage.clone()).or_default().insert(unit.clone());
            let held = (shapes.entry(stage.clone()).or_default())
                .entry(unit.clone())
                .or_default();
            merge(held, moved.clone());
        }
        let mut out = BTreeMap::new();
        let mut evaluated = BTreeSet::new();
        let no_shapes = BTreeMap::new();
        for (stage, keys) in units {
            let failed =
                |error| ScheduleError(ScheduleFault::Layer(stage.layer.name().clone(), error));
            let work = self.work_over(overlay.rereads, &stage);
            let (Some(stage_at), Some(work)) = (at.stage(&stage), work) else {
                continue;
            };
            let keys: Vec<UnitKey> = keys.into_iter().collect();
            for key in &keys {
                evaluated.insert(LayerUnit::of(&stage, key.clone()));
            }
            let own = work.paths_of(&keys);
            let changed = own.parts(&self.read.changed);
            let added = own.parts(&self.read.added);
            let mut facts = OrderFacts::made(&keys);
            facts.changed = &changed;
            facts.added = &added;
            facts.shapes = shapes.get(&stage).unwrap_or(&no_shapes);
            let reads = stage_at.order(&facts).map_err(failed)?;
            for (unit, read) in reads {
                out.insert(LayerUnit::of(&stage, unit), read);
            }
        }
        Ok((out, evaluated))
    }
}

/// Adds to `into` each of `more` it does not hold.
fn merge<T: PartialEq>(into: &mut Vec<T>, more: Vec<T>) {
    for item in more {
        if !into.contains(&item) {
            into.push(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::time::Duration;

    use fair_base::{InDeliverable, Name, PartKey, RepoDir, RepoEntry, RepoPath};
    use fair_form::{Format as _, Json, Whole};
    use fair_lang::{
        CodeFolder, Covering, DeliverableOf, FieldType, KindDecl, KindField, KindName, LayerName,
    };
    use fair_layer::{
        AnyKind, Audits, BriefText, CriticFinding, Direction, Layer, LayerError, LayerFacts, Over,
        PartRead, RunsTasks, Steps, Target, TargetKind, TaskOver, Token, UnitKey, Units,
    };
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{Folder, GitCaller, Identity, Opening};
    use fair_propagate::{CarryRecord, Edited, LayerUnit, Layers, Scope, Works};
    use fair_ties::TiesEdit;

    use super::{
        ConsolidatorCluster, Grows, NewTasks, Plan, PlanAsk, PlanTasks, PlanTasksMut, SavedPlan,
        ScheduleError, ScheduleFault, TaskId, TaskSlot, Wake,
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
        let design = over.design();
        let nodes = over
            .nodes()
            .filter_map(fair_lang::Part::as_node)
            .filter(|node| !design.deliverables().declares(&node.key))
            .map(|node| {
                let full = node.name().to_string();
                let leaf = full.rsplit('.').next().unwrap_or(&full).to_owned();
                (node.key, leaf)
            })
            .collect();
        PkgShape {
            folder: own.ships().clone(),
            adopted: own.deliverable().truth(&ADOPTED),
            nodes,
        }
    }

    struct BodiesLayer(LayerFacts);

    impl Layer for BodiesLayer {
        type Shape = PkgShape;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            &self.0
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<PkgShape, LayerError> {
            Ok(pkg_shape(over, own))
        }

        fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
            for (key, name) in &shape.nodes {
                let rel: InDeliverable = format!("src/{name}.rs").parse().unwrap();
                let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
                units
                    .unit(UnitKey::of_file(&rel))
                    .write(RepoEntry::File(path.clone()))
                    .find(RepoEntry::File(path))
                    .read(PartKey::Section(*key), PartRead::Content);
            }
        }

        fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
            Steps::judgement()
        }

        fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
            Ok(task.new_brief())
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
            Some(self)
        }

        fn audits(&self) -> Option<&dyn Audits<PkgShape>> {
            Some(self)
        }
    }

    impl RunsTasks<PkgShape> for BodiesLayer {}

    impl Audits<PkgShape> for BodiesLayer {
        fn audits(&self, _over: &Over<'_>, shape: &PkgShape) -> bool {
            shape.adopted
        }

        fn consolidator_path(&self, _over: &Over<'_>, shape: &PkgShape, path: &RepoPath) -> bool {
            path.as_str().starts_with(&shape.folder.to_string())
        }

        fn critic_brief(
            &self,
            _over: &Over<'_>,
            _shape: &PkgShape,
            _pass: u32,
            _brief: &mut BriefText,
        ) -> Result<(), LayerError> {
            Ok(())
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
            Ok(())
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
            &self.facts
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<PkgShape, LayerError> {
            Ok(pkg_shape(over, own))
        }

        fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
            for (key, name) in &shape.nodes {
                let rel: InDeliverable = format!("{}/{name}.{}", self.dir_prefix, self.ext)
                    .parse()
                    .unwrap();
                let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
                let up_rel: InDeliverable =
                    format!("{}/{name}.{}", self.waits_prefix, self.waits_ext)
                        .parse()
                        .unwrap();
                units
                    .unit(UnitKey::of_file(&rel))
                    .write(RepoEntry::File(path.clone()))
                    .find(RepoEntry::File(path))
                    .read(PartKey::Section(*key), PartRead::Content)
                    .wait_on(self.waits_layer.clone(), UnitKey::of_file(&up_rel));
            }
        }

        fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
            Steps::judgement()
        }

        fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
            Ok(task.new_brief())
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
            Some(self)
        }
    }

    impl RunsTasks<PkgShape> for DownstreamLayer {}

    struct SkeletonLayer(LayerFacts);

    impl Layer for SkeletonLayer {
        type Shape = PkgShape;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            &self.0
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<PkgShape, LayerError> {
            Ok(pkg_shape(over, own))
        }

        fn units(&self, _over: &Over<'_>, shape: &PkgShape, units: &mut Units) {
            for (key, name) in &shape.nodes {
                let rel: InDeliverable = format!("skel/{name}.rs").parse().unwrap();
                let path: RepoPath = format!("{}{rel}", shape.folder).parse().unwrap();
                units
                    .unit(UnitKey::of_file(&rel))
                    .write(RepoEntry::File(path))
                    .read(PartKey::Section(*key), PartRead::Content);
            }
        }

        fn steps(&self, _: Direction) -> Steps<'_, PkgShape> {
            Steps::judgement()
        }

        fn brief(&self, task: &TaskOver<'_, PkgShape>) -> Result<BriefText, LayerError> {
            Ok(task.new_brief())
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<PkgShape>> {
            Some(self)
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

    #[derive(Clone, Copy, Default)]
    struct TestTarget {
        with_skeleton: bool,
        with_downstream: bool,
        /// The size of a bodies tile, whose tasks hold one unit each.
        room: usize,
        /// Whether one comments tile holds every unit of its stage.
        whole_comments: bool,
        /// The one unit a scoped plan is asked for, with the one direction it plans.
        scoped: Option<(&'static str, Option<Direction>)>,
    }

    impl Target for TestTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let mut layers: Vec<Box<dyn fair_layer::engine::LayerOf<CodeFolder, Covering>>> =
                Vec::new();
            if self.with_skeleton {
                let mut skeleton = LayerFacts::new(fair_base::fixed!(LayerName, "skeleton"));
                skeleton.room = 1;
                skeleton.task_room = 1;
                layers.push(Box::new(SkeletonLayer(skeleton)));
            }
            let mut bodies = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            bodies.room = self.room;
            bodies.task_room = 1;
            bodies.takes_findings = true;
            let mut checked = bodies.clone();
            checked.name = fair_base::fixed!(LayerName, "checked_bodies");
            layers.push(Box::new(BodiesLayer(bodies)));
            if self.with_downstream {
                let mut comments = LayerFacts::new(fair_base::fixed!(LayerName, "comments"));
                comments.upstream = vec![fair_base::fixed!(LayerName, "bodies")];
                comments.room = if self.whole_comments { 1000 } else { 1 };
                comments.task_room = 1;
                comments.takes_findings = true;
                layers.push(Box::new(DownstreamLayer {
                    facts: comments,
                    dir_prefix: "docs",
                    ext: "md",
                    waits_layer: fair_base::fixed!(LayerName, "bodies"),
                    waits_prefix: "src",
                    waits_ext: "rs",
                }));
                let mut summary = LayerFacts::new(fair_base::fixed!(LayerName, "summary"));
                summary.upstream = vec![fair_base::fixed!(LayerName, "comments")];
                summary.room = 1;
                summary.task_room = 1;
                layers.push(Box::new(DownstreamLayer {
                    facts: summary,
                    dir_prefix: "summary",
                    ext: "txt",
                    waits_layer: fair_base::fixed!(LayerName, "comments"),
                    waits_prefix: "docs",
                    waits_ext: "md",
                }));
            }
            vec![
                TargetKind {
                    decl: &PKG_KIND,
                    layers,
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "pkg"),
                }
                .into_any(),
                TargetKind {
                    decl: &CHECKED_KIND,
                    layers: vec![Box::new(BodiesLayer(checked))],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "checked"),
                }
                .into_any(),
            ]
        }
    }

    struct PlanFixture {
        scratch: Scratch,
        layers: Layers,
        folder: Folder,
        plan: Plan,
        tasks: NewTasks,
    }

    impl PlanFixture {
        fn build(files: &[(&str, &str)], with_downstream: bool) -> Self {
            Self::build_with(files, false, with_downstream)
        }

        fn build_with(files: &[(&str, &str)], with_skeleton: bool, with_downstream: bool) -> Self {
            Self::of(
                files,
                TestTarget {
                    with_skeleton,
                    with_downstream,
                    room: 1,
                    ..TestTarget::default()
                },
            )
        }

        /// The plan of `files` whose bodies tiles hold every unit of their stage.
        fn whole_tiles(files: &[(&str, &str)]) -> Self {
            Self::of(
                files,
                TestTarget {
                    room: 1000,
                    ..TestTarget::default()
                },
            )
        }

        fn of(files: &[(&str, &str)], target: TestTarget) -> Self {
            Self::planned(files, target).unwrap()
        }

        /// The project of `files`, written over what `scratch` holds.
        fn folder(scratch: &Scratch, files: &[(&str, &str)], layers: &Layers) -> Folder {
            let design_dir = scratch.path().join("design");
            Disk::make_dir(&design_dir).unwrap();
            for (rel, body) in files {
                let full = scratch.path().join(rel);
                Disk::make_dir(full.parent().unwrap()).unwrap();
                full.write_whole(&Whole((*body).to_owned())).unwrap();
            }
            let caller = GitCaller {
                mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_SCHEDULE_TEST"),
                identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
                leaves_out: Vec::new(),
                bound: Duration::from_mins(1),
            };
            let opening = Opening::over(layers.kinds().clone(), caller).unwrap();
            let folder = Folder::read(&design_dir, &opening).unwrap();
            let normalized = folder.normalized().unwrap();
            if normalized.is_empty() {
                folder
            } else {
                folder.write(&normalized).unwrap()
            }
        }

        /// The plan of `files`, or why it is refused.
        fn planned(files: &[(&str, &str)], target: TestTarget) -> Result<Self, ScheduleError> {
            let scratch = Scratch::new().unwrap();
            let layers = Layers::new(&[Box::new(target)], &[]).unwrap();
            let folder = Self::folder(&scratch, files, &layers);
            let (plan, tasks) = Self::asked(&layers, &folder, target.scoped, |ask, works| {
                Plan::of(ask, works)
            })?;
            Ok(Self {
                scratch,
                layers,
                folder,
                plan,
                tasks,
            })
        }

        /// What `answer` gives for a plan asked over `folder`, whose record is empty, and its works: of all of it, or of what `scoped` names, as [`TestTarget::scoped`] says.
        fn asked<T>(
            layers: &Layers,
            folder: &Folder,
            scoped: Option<(&str, Option<Direction>)>,
            answer: impl FnOnce(&PlanAsk<'_>, Works) -> T,
        ) -> T {
            let project_at = folder.at().unwrap();
            let revision = layers.in_use().read(project_at);
            let works = Works::of(&revision, &|layer| {
                layer.runs() == fair_layer::Runs::Planned
            })
            .unwrap();
            let record = CarryRecord::default();
            let force = BTreeSet::new();
            let edited = Edited::default();
            let blocked = BTreeSet::new();
            let carried_back = BTreeSet::new();
            let rows = TiesEdit::new();
            let waits = BTreeSet::new();
            let scope = scoped.map(|(named, _)| Scope {
                units: (works.iter())
                    .flat_map(|(stage, work)| {
                        (work.units().keys()).map(|unit| LayerUnit::of(stage, unit.clone()))
                    })
                    .filter(|at| at.unit.to_string() == named)
                    .collect(),
                forced: BTreeSet::new(),
            });
            let ask = PlanAsk {
                layers,
                at: &revision,
                changes: &[],
                record: &record,
                settled: &[],
                force: &force,
                only: scoped.and_then(|(_, only)| only),
                edited: &edited,
                blocked: &blocked,
                scope: scope.as_ref(),
                carried_back: &carried_back,
                rows: &rows,
                was: None,
                behind: None,
                quiet_behind: false,
                upstream: false,
                reworks: &[],
                waits: &waits,
            };
            answer(&ask, works)
        }

        /// Grows the plan by what `files`, the result of the task `after`, change of the works.
        fn accept(&mut self, after: TaskId, files: &[(&str, &str)]) -> Result<(), ScheduleError> {
            self.folder = Self::folder(&self.scratch, files, &self.layers);
            let growth = {
                let revision = self.layers.in_use().read(self.folder.at().unwrap());
                let works = Works::of(&revision, &|layer| {
                    layer.runs() == fair_layer::Runs::Planned
                })
                .unwrap();
                let mut grows = Grows::empty();
                self.plan.add_rereads(
                    &mut grows,
                    (&works, &revision),
                    None,
                    (TaskWhy::Unrealized, after),
                    &self.tasks,
                )?;
                self.plan.grown(&revision, grows, &self.tasks)?
            };
            self.plan.grow(growth, &mut self.tasks);
            Ok(())
        }

        fn tasks_in(&self, deliv_dir: &str, layer_name: &str) -> Vec<TaskId> {
            let project_at = self.folder.at().unwrap();
            let deliv_key = project_at
                .design()
                .deliverables()
                .of(&PKG_KIND)
                .find(|deliv| deliv.ships().to_string().trim_end_matches('/') == deliv_dir)
                .expect("deliverable exists")
                .deliverable()
                .key;
            self.tasks
                .iter()
                .filter_map(|(id, _)| {
                    let tile = self.plan.tile_of(id, &self.tasks)?;
                    (tile.stage().deliverable == deliv_key
                        && tile.stage().layer.name().to_string() == layer_name)
                        .then_some(id)
                })
                .collect()
        }

        fn stage_key(&self, deliv_name: &str, layer_name: &str) -> StageKey {
            let id = self.tasks_in(deliv_name, layer_name)[0];
            self.plan.tile_of(id, &self.tasks).unwrap().stage().key()
        }

        fn close(&mut self, id: TaskId) {
            self.tasks.graph_mut().set_slot(id, TaskSlot::Closed);
        }

        fn wake_unit(&mut self, id: TaskId, rel: &str) -> Vec<TaskId> {
            self.wake_units(id, &[rel])
        }

        /// The task of each waiting task that holds `rel`.
        fn holding(&self, rel: &str) -> Vec<TaskId> {
            let unit = UnitKey::of_file(&rel.parse::<InDeliverable>().unwrap());
            (self.tasks.graph().waiting.iter().copied())
                .filter(|id| (self.tasks.task(*id)).is_some_and(|task| task.stale.contains(&unit)))
                .collect()
        }

        /// The units of `alpha`'s one tile as two waiting tasks, the second as a wake adds it while the first runs.
        fn halves(&mut self) -> [TaskId; 2] {
            let first = self.tasks_in("alpha", "bodies")[0];
            let units = &mut self.tasks.task_mut(first).unwrap().stale;
            assert_eq!(units.len(), 2, "one tile, one task");
            units.truncate(1);
            self.tasks.graph_mut().set_slot(first, TaskSlot::Active);
            let second = self.wake_unit(first, "src/a2.rs")[0];
            self.tasks.graph_mut().set_slot(first, TaskSlot::Waiting);
            [first, second]
        }

        fn wake_units(&mut self, id: TaskId, rels: &[&str]) -> Vec<TaskId> {
            let tile = self.plan.tile_of(id, &self.tasks).unwrap().key().clone();
            let units = (rels.iter())
                .map(|rel| UnitKey::of_file(&rel.parse::<InDeliverable>().unwrap()))
                .collect();
            let mut grows = Grows::empty();
            grows.wakes.push(Wake {
                tile,
                units,
                changed: Vec::new(),
                shapes: Vec::new(),
                why: TaskWhy::Found,
                after: Vec::new(),
                ahead: None,
            });
            let growth = {
                let project_at = self.folder.at().unwrap();
                let revision = self.layers.in_use().read(project_at);
                self.plan.grown(&revision, grows, &self.tasks).unwrap()
            };
            self.plan.grow(growth, &mut self.tasks)
        }
    }

    #[test]
    fn a_wake_of_units_two_waiting_tasks_hold_leaves_each_unit_in_one() {
        let mut fixture = PlanFixture::whole_tiles(TWO_PKG_FILES);
        let tasks = fixture.halves();
        let woke = fixture.wake_units(tasks[0], &["src/a1.rs", "src/a2.rs"]);
        assert_eq!(BTreeSet::from_iter(woke), BTreeSet::from_iter(tasks));
        for rel in ["src/a1.rs", "src/a2.rs"] {
            assert_eq!(fixture.holding(rel).len(), 1, "{rel}");
        }
    }

    /// The files of a design whose package `alpha` has the enums `names`, a unit each.
    fn alpha_of(names: &[&str]) -> String {
        let enums = names.iter().map(|name| format!("enum {name} = x | y\n"));
        "# fair\nvia deliver.pkg { path = \"../alpha\" }\n".to_owned() + &enums.collect::<String>()
    }

    #[test]
    fn a_unit_whose_tile_takes_the_key_of_another_is_refused() {
        // `unit src/e53867.rs` and `unit src/e92417.rs` have one short hash, 66bd5208.
        let (both, one) = (
            alpha_of(&["a1", "e53867", "e92417"]),
            alpha_of(&["a1", "e53867"]),
        );
        let project = ("design/project.fair", "# fair 1.0\n");
        let both = [project, ("design/alpha/alpha.fair", both.as_str())];
        let one = [project, ("design/alpha/alpha.fair", one.as_str())];
        let target = TestTarget {
            room: 1,
            ..TestTarget::default()
        };
        let taken = |refused: Result<(), ScheduleError>| {
            matches!(refused, Err(ScheduleError(ScheduleFault::KeyTaken(_))))
        };
        assert!(taken(PlanFixture::planned(&both, target).map(|_| ())));
        let mut fixture = PlanFixture::of(&one, target);
        let after = fixture.tasks_in("alpha", "bodies")[0];
        assert!(taken(fixture.accept(after, &both)));
    }

    #[test]
    fn a_unit_that_comes_back_wakes_on_the_tile_that_held_it() {
        let (both, one) = (alpha_of(&["a1", "a2"]), alpha_of(&["a1"]));
        let mut fixture = PlanFixture::build(
            &[
                ("design/project.fair", "# fair 1.0\n"),
                ("design/alpha/alpha.fair", &both),
            ],
            false,
        );
        let held = fixture.holding("src/a2.rs");
        let tiles = fixture.plan.tiles().to_vec();
        for &task in &fixture.tasks_in("alpha", "bodies") {
            fixture.close(task);
        }
        fixture
            .accept(held[0], &[("design/alpha/alpha.fair", &one)])
            .unwrap();
        fixture
            .accept(held[0], &[("design/alpha/alpha.fair", &both)])
            .unwrap();
        assert_eq!(fixture.plan.tiles(), tiles);
        let woke = fixture.holding("src/a2.rs");
        let tile_of = |id: TaskId| fixture.tasks.task(id).unwrap().tile.clone();
        assert_eq!(woke.len(), 1);
        assert_eq!(tile_of(woke[0]), tile_of(held[0]));
    }

    #[test]
    fn an_audit_task_whose_tile_takes_the_key_of_another_adds_nothing() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, false);
        let stage = fixture.stage_key("alpha", "bodies");
        let clusters = [0, 1].map(|_| dummy_cluster(&["alpha/src/a1.rs"], Vec::new()));
        // The first consolidators of these two tags have one short hash, f10bbf97.
        let mut added = |tag| {
            let added = (fixture.plan)
                .add_audit_consolidators(&stage, tag, 1, 1, &clusters, &mut fixture.tasks)
                .map(|added| added.len());
            let stand = (fixture.plan.tiles().len(), fixture.tasks.iter().count());
            (added, stand)
        };
        let (first, stand) = added("c108781");
        assert_eq!(first.unwrap(), 2);
        let (refused, after) = added("c268851");
        assert!(refused.is_err());
        assert_eq!(after, stand);
        let (again, after) = added("c108781");
        assert_eq!(again.unwrap(), 2, "an equal tile is taken");
        assert_eq!(after, (stand.0, stand.1 + 2), "and held once");
    }

    #[test]
    fn a_saved_plan_with_one_key_on_two_tiles_is_refused() {
        let fixture = PlanFixture::build(TWO_PKG_FILES, false);
        let [first, second, ..] = fixture.plan.tiles() else {
            panic!("a tile for each unit: {:?}", fixture.plan.tiles());
        };
        let mut saved = Vec::new();
        (Json(fixture.plan.saved()).write_line(&mut saved)).unwrap();
        let Whole(saved) = Whole::read_bytes(&saved).unwrap();
        let restored = |text: &str| {
            let Json(saved) = Json::<SavedPlan>::read_bytes(text.as_bytes()).unwrap();
            PlanFixture::asked(&fixture.layers, &fixture.folder, None, |ask, _| {
                saved.restore(ask, &fixture.tasks).map(|_| ())
            })
        };
        restored(&saved).unwrap();
        let taken = saved.replace(&second.key().to_string(), &first.key().to_string());
        assert!(matches!(
            restored(&taken),
            Err(ScheduleError(ScheduleFault::KeyTaken(_)))
        ));
    }

    #[test]
    fn a_finding_on_two_files_of_one_tile_wakes_the_unit_of_each() {
        let files = [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/alpha/alpha.fair",
                "# fair\nvia deliver.pkg { path = \"../alpha\" }\nenum a1 = x | y\n",
            ),
            (
                "design/gamma/gamma.fair",
                "# fair\nvia deliver.checked { path = \"../gamma\" }\nenum g1 = x | y\nenum g2 = p | q\n",
            ),
        ];
        let fixture = PlanFixture::whole_tiles(&files);
        let after = fixture.tasks_in("alpha", "bodies")[0];
        let stage = (fixture.plan.tile_of(after, &fixture.tasks).unwrap().stage()).clone();
        let paths = ["gamma/src/g1.rs", "gamma/src/g2.rs"].map(|path| path.parse().unwrap());
        let mut grows = Grows::empty();
        assert!((fixture.plan).add_cross_kind_finding_wakes(&paths, &stage, after, &mut grows));
        let [wake] = &grows.wakes[..] else {
            panic!("one tile, one wake: {:?}", grows.wakes);
        };
        assert_eq!(wake.units.len(), 2, "{wake:?}");
    }

    /// The stage and the direction of each task of the plan of `alpha`'s `a1` and `a2`, whose comments stand and no carry reached, asked for `src/a1.rs` alone in the direction `only`.
    fn scoped_to_a1(only: Option<Direction>, whole_comments: bool) -> Vec<(String, Direction)> {
        let mut files = TWO_PKG_FILES.to_vec();
        files.extend([("alpha/docs/a1.md", "a1\n"), ("alpha/docs/a2.md", "a2\n")]);
        let fixture = PlanFixture::of(
            &files,
            TestTarget {
                with_downstream: true,
                room: 1,
                whole_comments,
                scoped: Some(("src/a1.rs", only)),
                ..TestTarget::default()
            },
        );
        (fixture.tasks.iter())
            .map(|(id, task)| {
                let tile = fixture.plan.tile_of(id, &fixture.tasks).unwrap();
                (tile.stage().layer.name().to_string(), task.direction)
            })
            .collect()
    }

    /// The comments that follow the carry of `a1` are imported, which changes nothing under the summary that reads them.
    #[test]
    fn a_scoped_plan_leaves_out_what_only_reads_an_import() {
        assert_eq!(
            scoped_to_a1(None, false),
            [
                ("bodies".to_owned(), Direction::Carry),
                ("comments".to_owned(), Direction::Import)
            ]
        );
    }

    /// The tile of both comments has only imports, which the plan does not ask for, so nothing wants `a2`, which it reads.
    #[test]
    fn a_scoped_plan_of_carries_leaves_out_what_only_an_import_reads() {
        assert_eq!(
            scoped_to_a1(Some(Direction::Carry), true),
            [("bodies".to_owned(), Direction::Carry)]
        );
    }

    #[test]
    fn a_carry_waits_on_an_earlier_import_of_its_tile_that_needs_what_it_writes() {
        let mut fixture = PlanFixture::whole_tiles(TWO_PKG_FILES);
        let [a1, a2] = fixture.halves();
        let unit_of = |id: TaskId| {
            let stage = fixture.plan.tile_of(id, &fixture.tasks).unwrap().stage();
            LayerUnit::of(stage, fixture.tasks.task(id).unwrap().stale[0].clone())
        };
        let (needs, _) = (unit_of(a1), unit_of(a2));
        let written = Token::Content("alpha/src/a2.rs".parse().unwrap());
        (std::sync::Arc::make_mut(&mut fixture.plan.reads).entry(needs))
            .or_default()
            .needs
            .insert(written);
        assert!(fixture.plan.waits(a1, a2, &fixture.tasks));
        assert!(!fixture.plan.waits(a2, a1, &fixture.tasks));
        fixture.tasks.task_mut(a1).unwrap().direction = Direction::Import;
        assert!(!fixture.plan.waits(a1, a2, &fixture.tasks));
        assert!(
            fixture.plan.waits(a2, a1, &fixture.tasks),
            "they take turns"
        );
    }

    #[test]
    fn an_audit_keeps_the_settled_tiles_of_the_stage_it_reads() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, false);
        let alpha_bodies = fixture.stage_key("alpha", "bodies");
        let before = fixture.plan.settled(&[]);
        // A pass's plan cuts no tile of the stages it plans.
        fixture.tasks = NewTasks::default();
        *fixture.plan.tiles.edit(fixture.tasks.clock()) = super::PlanTiles::default();
        fixture.plan.tiles_by_key = std::sync::Arc::default();
        assert_eq!(fixture.plan.settled(&before), before);
        (fixture.plan)
            .add_audit_critic(&alpha_bodies, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .unwrap();
        assert_eq!(fixture.plan.settled(&before), before);
    }

    fn dummy_cluster(paths: &[&str], wait_on: Vec<usize>) -> ConsolidatorCluster {
        let files: Vec<RepoPath> = paths.iter().map(|p| p.parse().unwrap()).collect();
        ConsolidatorCluster {
            files: files.clone(),
            findings: vec![CriticFinding {
                files,
                text: fair_base::said!("fix issue"),
                suggested: fair_base::said!("apply fix"),
            }],
            wait_on,
        }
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

    /// Neither unit has a carry record, and only the one whose file is missing is written fresh.
    #[test]
    fn a_task_over_a_file_that_stood_is_not_fresh() {
        let mut files = TWO_PKG_FILES.to_vec();
        files.push(("alpha/src/a1.rs", "pub enum A1 {}\n"));
        let fixture = PlanFixture::build(&files, false);
        let fresh: BTreeMap<String, bool> = (fixture.tasks_in("alpha", "bodies").iter())
            .filter_map(|&id| fixture.tasks.task(id))
            .map(|task| (task.stale[0].to_string(), task.fresh))
            .collect();
        assert_eq!(
            fresh,
            BTreeMap::from([
                ("src/a1.rs".to_owned(), false),
                ("src/a2.rs".to_owned(), true)
            ])
        );
    }

    #[test]
    fn stage_audit_queries_scope_closure_and_downstream_gating_per_stage() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, true);
        let alpha_bodies = fixture.stage_key("alpha", "bodies");
        let a_bodies = fixture.tasks_in("alpha", "bodies");
        let a_comments = fixture.tasks_in("alpha", "comments");
        let a_summary = fixture.tasks_in("alpha", "summary");
        let b_bodies = fixture.tasks_in("beta", "bodies");
        let b_comments = fixture.tasks_in("beta", "comments");
        assert_eq!(a_bodies.len(), 2);
        assert_eq!(a_comments.len(), 2);
        assert_eq!(a_summary.len(), 2);
        assert_eq!(b_bodies.len(), 1);

        assert!(
            !fixture
                .plan
                .stage_ready_for_audit(&alpha_bodies, &fixture.tasks)
        );
        assert_eq!(
            fixture.plan.open_auditing_carry_stages(&fixture.tasks),
            BTreeSet::from([alpha_bodies.clone()])
        );

        let pending = BTreeSet::from([alpha_bodies.clone()]);
        let check_unblocked = |fixture: &PlanFixture, id: TaskId, pending: &BTreeSet<StageKey>| {
            fixture
                .plan
                .unblocked_ready(vec![id], pending, &fixture.tasks)
                .contains(&id)
        };
        assert!(!check_unblocked(&fixture, a_comments[0], &pending));
        assert!(!check_unblocked(&fixture, a_summary[0], &pending));
        assert!(check_unblocked(&fixture, b_bodies[0], &pending));
        assert!(check_unblocked(&fixture, b_comments[0], &pending));
        assert!(check_unblocked(&fixture, a_bodies[1], &pending));

        fixture.close(a_bodies[0]);
        assert!(
            !fixture
                .plan
                .stage_ready_for_audit(&alpha_bodies, &fixture.tasks)
        );
        assert!(!check_unblocked(&fixture, a_comments[0], &pending));

        fixture.close(a_bodies[1]);
        assert!(
            fixture
                .plan
                .stage_ready_for_audit(&alpha_bodies, &fixture.tasks)
        );
        assert!(
            fixture
                .plan
                .open_auditing_carry_stages(&fixture.tasks)
                .is_empty()
        );
        assert!(check_unblocked(&fixture, a_comments[0], &BTreeSet::new()));
    }

    #[test]
    fn add_audit_critic_and_consolidators_wire_direct_and_transitive_downstream_without_cycles() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, true);
        let alpha_bodies = fixture.stage_key("alpha", "bodies");
        let a_bodies = fixture.tasks_in("alpha", "bodies");
        let a_comments = fixture.tasks_in("alpha", "comments");
        let a_summary = fixture.tasks_in("alpha", "summary");
        let b_bodies = fixture.tasks_in("beta", "bodies");
        let b_comments = fixture.tasks_in("beta", "comments");
        for &id in &a_bodies {
            fixture.close(id);
        }

        let critic1 = fixture
            .plan
            .add_audit_critic(&alpha_bodies, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .expect("critic1 added");
        assert!(fixture.tasks.graph().ready_ids().contains(&critic1));
        for &down in a_comments.iter().chain(&a_summary) {
            assert!(fixture.tasks.graph().waits_on(down, critic1));
            assert!(!fixture.tasks.graph().ready_ids().contains(&down));
            assert!(fixture.tasks.graph().cycle_path(down, critic1).is_none());
        }
        assert!(!fixture.tasks.graph().waits_on(b_bodies[0], critic1));
        assert!(!fixture.tasks.graph().waits_on(b_comments[0], critic1));

        fixture.close(critic1);
        let cons = fixture
            .plan
            .add_audit_consolidators(
                &alpha_bodies,
                "c1",
                1,
                1,
                &[
                    dummy_cluster(&["alpha/src/a1.rs"], Vec::new()),
                    dummy_cluster(&["alpha/src/a2.rs"], vec![0]),
                ],
                &mut fixture.tasks,
            )
            .unwrap();
        assert_eq!(cons.len(), 2);
        assert!(fixture.tasks.graph().waits_on(cons[1], cons[0]));
        assert!(fixture.tasks.graph().ready_ids().contains(&cons[0]));
        assert!(!fixture.tasks.graph().ready_ids().contains(&cons[1]));
        for &down in a_comments.iter().chain(&a_summary) {
            assert!(fixture.tasks.graph().waits_on(down, cons[0]));
            assert!(fixture.tasks.graph().waits_on(down, cons[1]));
            assert!(!fixture.tasks.graph().ready_ids().contains(&down));
        }

        fixture.close(cons[0]);
        assert!(fixture.tasks.graph().ready_ids().contains(&cons[1]));
        assert!(!fixture.tasks.graph().ready_ids().contains(&a_comments[0]));

        fixture.close(cons[1]);
        let critic2 = fixture
            .plan
            .add_audit_critic(&alpha_bodies, "c1", 1, 2, 1, &mut fixture.tasks)
            .unwrap()
            .expect("critic2 added");
        for &down in a_comments.iter().chain(&a_summary) {
            assert!(fixture.tasks.graph().waits_on(down, critic2));
            assert!(!fixture.tasks.graph().ready_ids().contains(&down));
        }

        fixture.close(critic2);
        let ready = fixture.tasks.graph().ready_ids();
        assert!(ready.contains(&a_comments[0]));
        assert!(ready.contains(&a_comments[1]));
    }

    /// Two tasks that wait on one another alone are ready together, and neither is where something else that is open holds the first back.
    #[test]
    fn tasks_are_ready_together_where_nothing_but_each_other_holds_them_back() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, true);
        let [outside, first, then] = [
            fixture.tasks_in("alpha", "bodies")[0],
            fixture.tasks_in("beta", "bodies")[0],
            fixture.tasks_in("beta", "comments")[0],
        ];
        let together = |fixture: &PlanFixture| {
            let graph = fixture.tasks.graph();
            let among: BTreeSet<TaskId> = (graph.upstream(then).into_iter())
                .chain([first, then])
                .filter(|id| *id != outside)
                .collect();
            let ready = graph.ready_together(&among);
            (ready.contains(&first), ready.contains(&then))
        };
        assert!(fixture.tasks.graph().upstream(then).contains(&first));
        assert_eq!(together(&fixture), (true, true));

        (fixture.plan)
            .wait_on(first, &[outside], &mut fixture.tasks)
            .unwrap();
        assert_eq!(together(&fixture), (false, false));

        fixture.close(outside);
        assert_eq!(together(&fixture), (true, true));
    }

    #[test]
    fn unblocked_ready_skips_task_that_open_stage_task_waits_on() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, false);
        let alpha_bodies = fixture.stage_key("alpha", "bodies");
        let a_bodies = fixture.tasks_in("alpha", "bodies");
        let b_bodies = fixture.tasks_in("beta", "bodies");

        // Sandwich beta/bodies between closed a1 and open a2 of alpha/bodies: a2 -> b1 -> a1.
        fixture.close(a_bodies[0]);
        fixture
            .plan
            .wait_on(b_bodies[0], &[a_bodies[0]], &mut fixture.tasks)
            .unwrap();
        fixture
            .plan
            .wait_on(a_bodies[1], &[b_bodies[0]], &mut fixture.tasks)
            .unwrap();

        let pending = BTreeSet::from([alpha_bodies]);
        assert_eq!(
            fixture
                .plan
                .unblocked_ready(vec![b_bodies[0]], &pending, &fixture.tasks),
            vec![b_bodies[0]],
            "task that an open task of the audited stage waits on must not deadlock on its audit"
        );
    }

    #[test]
    fn unblocked_ready_breaks_direct_two_stage_cross_dep_deadlock() {
        let files = &[
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/alpha/alpha.fair",
                "# fair\nvia deliver.pkg { path = \"../alpha\", adopted = true }\nenum a0 = x | y\nenum a1 = p | q\n",
            ),
            (
                "design/beta/beta.fair",
                "# fair\nvia deliver.pkg { path = \"../beta\", adopted = true }\nenum b0 = m | n\nenum b1 = u | v\n",
            ),
        ];
        let mut fixture = PlanFixture::build(files, false);
        let s1 = fixture.stage_key("alpha", "bodies");
        let s2 = fixture.stage_key("beta", "bodies");
        let a = fixture.tasks_in("alpha", "bodies");
        let b = fixture.tasks_in("beta", "bodies");

        // S1 closes a1 and has open a0 -> b0; S2 closes b0 and has open b1 -> a1.
        fixture.close(a[1]);
        fixture.close(b[0]);
        fixture
            .plan
            .wait_on(a[0], &[b[0]], &mut fixture.tasks)
            .unwrap();
        fixture
            .plan
            .wait_on(b[1], &[a[1]], &mut fixture.tasks)
            .unwrap();

        // The smaller TaskId gets its provisional stage barrier first, so the larger TaskId sees
        // the cycle back to itself and is released deterministically.
        let (first_task, first_stage, second_task, second_stage) = if a[0] < b[1] {
            (b[1], s2.clone(), a[0], s1.clone())
        } else {
            (a[0], s1.clone(), b[1], s2.clone())
        };
        let mut pending = BTreeSet::from([s1, s2]);
        let released = fixture.plan.unblocked_ready(
            fixture.tasks.graph().ready_ids(),
            &pending,
            &fixture.tasks,
        );
        assert_eq!(
            released,
            vec![first_task],
            "batch acyclic check releases the cycle-breaking task"
        );

        fixture.close(first_task);
        assert!(
            fixture
                .plan
                .stage_ready_for_audit(&first_stage, &fixture.tasks)
        );
        let critic_first = fixture
            .plan
            .add_audit_critic(&first_stage, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .unwrap();
        fixture.close(critic_first);
        pending.remove(&first_stage);

        let released = fixture.plan.unblocked_ready(
            fixture.tasks.graph().ready_ids(),
            &pending,
            &fixture.tasks,
        );
        assert_eq!(released, vec![second_task]);
        fixture.close(second_task);
        assert!(
            fixture
                .plan
                .stage_ready_for_audit(&second_stage, &fixture.tasks)
        );
        let critic_second = fixture
            .plan
            .add_audit_critic(&second_stage, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .unwrap();
        fixture.close(critic_second);
        assert!(fixture.tasks.graph().all_closed());
    }

    #[test]
    fn unblocked_ready_breaks_mediated_two_stage_cross_dep_deadlock() {
        let files = &[
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/alpha/alpha.fair",
                "# fair\nvia deliver.pkg { path = \"../alpha\", adopted = true }\nenum a0 = x | y\nenum a1 = p | q\n",
            ),
            (
                "design/beta/beta.fair",
                "# fair\nvia deliver.pkg { path = \"../beta\", adopted = true }\nenum b0 = m | n\nenum b1 = u | v\n",
            ),
            (
                "design/mid/mid.fair",
                "# fair\nvia deliver.pkg { path = \"../mid\", adopted = false }\nenum m0 = r | s\nenum m1 = t | w\n",
            ),
        ];
        let mut fixture = PlanFixture::build(files, false);
        let s1 = fixture.stage_key("alpha", "bodies");
        let s2 = fixture.stage_key("beta", "bodies");
        let a = fixture.tasks_in("alpha", "bodies");
        let b = fixture.tasks_in("beta", "bodies");
        let m = fixture.tasks_in("mid", "bodies");

        // Mediated cross-stage dependency: a0 -> m0 -> b0 (closed), b1 -> m1 -> a1 (closed).
        fixture.close(a[1]);
        fixture.close(b[0]);
        fixture
            .plan
            .wait_on(m[0], &[b[0]], &mut fixture.tasks)
            .unwrap();
        fixture
            .plan
            .wait_on(a[0], &[m[0]], &mut fixture.tasks)
            .unwrap();
        fixture
            .plan
            .wait_on(m[1], &[a[1]], &mut fixture.tasks)
            .unwrap();
        fixture
            .plan
            .wait_on(b[1], &[m[1]], &mut fixture.tasks)
            .unwrap();

        let mut pending = BTreeSet::from([s1.clone(), s2.clone()]);
        let mut audited = BTreeSet::new();
        for _ in 0..16 {
            for stage in [s1.clone(), s2.clone()] {
                if pending.contains(&stage)
                    && fixture.plan.stage_ready_for_audit(&stage, &fixture.tasks)
                {
                    let critic = fixture
                        .plan
                        .add_audit_critic(&stage, "c1", 1, 1, 0, &mut fixture.tasks)
                        .unwrap()
                        .unwrap();
                    fixture.close(critic);
                    pending.remove(&stage);
                    audited.insert(stage);
                }
            }
            if fixture.tasks.graph().all_closed() && pending.is_empty() {
                break;
            }
            let ready = fixture.plan.unblocked_ready(
                fixture.tasks.graph().ready_ids(),
                &pending,
                &fixture.tasks,
            );
            assert!(
                !ready.is_empty(),
                "mediated two-stage cross-deps must never deadlock; open={:?}",
                fixture.tasks.graph().open_ids()
            );
            fixture.close(ready[0]);
        }
        assert!(fixture.tasks.graph().all_closed());
        assert_eq!(audited, BTreeSet::from([s1, s2]));
    }

    #[test]
    fn add_audit_tasks_preserves_behavior_when_no_downstream_stage_exists() {
        let mut fixture = PlanFixture::build(
            &[(
                "design/project.fair",
                "# fair 1.0\nvia deliver.pkg { path = \"../alpha\", adopted = true }\nenum a1 = x | y\n",
            )],
            false,
        );
        let bodies_stage = fixture.stage_key("alpha", "bodies");
        let bodies = fixture.tasks_in("alpha", "bodies");
        fixture.close(bodies[0]);

        let critic = fixture
            .plan
            .add_audit_critic(&bodies_stage, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .expect("critic added");
        assert_eq!(fixture.tasks.graph().ready_ids(), vec![critic]);
        assert!(
            !fixture
                .plan
                .stage_ready_for_audit(&bodies_stage, &fixture.tasks)
        );

        fixture.close(critic);
        let cons = fixture
            .plan
            .add_audit_consolidators(
                &bodies_stage,
                "c1",
                1,
                1,
                &[dummy_cluster(&["alpha/src/a1.rs"], Vec::new())],
                &mut fixture.tasks,
            )
            .unwrap();
        assert_eq!(cons.len(), 1);
        assert_eq!(fixture.tasks.graph().ready_ids(), cons);
        fixture.close(cons[0]);
        assert!(
            fixture
                .plan
                .stage_ready_for_audit(&bodies_stage, &fixture.tasks)
        );
    }

    #[test]
    fn grow_links_newly_woken_downstream_task_behind_open_audit_task() {
        let mut fixture = PlanFixture::build(
            &[(
                "design/project.fair",
                "# fair 1.0\nvia deliver.pkg { path = \"../alpha\", adopted = true }\nenum a1 = x | y\n",
            )],
            true,
        );
        let bodies_stage = fixture.stage_key("alpha", "bodies");
        let bodies = fixture.tasks_in("alpha", "bodies");
        let comments = fixture.tasks_in("alpha", "comments");

        fixture.close(bodies[0]);
        fixture.close(comments[0]);
        let critic1 = fixture
            .plan
            .add_audit_critic(&bodies_stage, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .expect("critic1 added");

        // Wake a brand-new downstream comments task via Plan::grow while critic1 is open.
        let woken = fixture.wake_unit(comments[0], "docs/a1.md");
        assert_eq!(woken.len(), 1);
        let woken_id = woken[0];
        assert!(
            fixture.tasks.graph().waits_on(woken_id, critic1),
            "downstream task grown while upstream audit is open must wait on the audit task"
        );
        assert!(!fixture.tasks.graph().ready_ids().contains(&woken_id));
    }

    #[test]
    fn same_stage_wake_and_upstream_growth_serialize_behind_open_consolidator() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, true);
        let alpha_bodies = fixture.stage_key("alpha", "bodies");
        let a_bodies = fixture.tasks_in("alpha", "bodies");
        let a_comments = fixture.tasks_in("alpha", "comments");
        for &id in &a_bodies {
            fixture.close(id);
        }

        let critic_r1 = fixture
            .plan
            .add_audit_critic(&alpha_bodies, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .expect("round 1 critic");
        let woken_a1 = fixture.wake_unit(a_bodies[0], "src/a1.rs")[0];
        assert!(
            fixture.tasks.graph().waits_on(woken_a1, critic_r1),
            "same-stage carry wake must serialize behind open critic"
        );

        fixture.close(critic_r1);
        let cons = fixture
            .plan
            .add_audit_consolidators(
                &alpha_bodies,
                "c1",
                1,
                1,
                &[dummy_cluster(
                    &["alpha/src/a1.rs", "alpha/src/a2.rs"],
                    Vec::new(),
                )],
                &mut fixture.tasks,
            )
            .unwrap();
        assert!(
            fixture.tasks.graph().waits_on(woken_a1, cons[0]),
            "waiting same-stage carry task must serialize behind newly spawned consolidator"
        );

        // upstream_growth targeting alpha/src/a2.rs (overlapped by open cons[0]) mints a normal
        // carry wake so blocked_note reaches a regular task, and waits_with serializes
        // blocked -> wake -> cons[0] with zero concurrent file edits.
        let path_a2: RepoPath = "alpha/src/a2.rs".parse().unwrap();
        let upstream = {
            let project_at = fixture.folder.at().unwrap();
            let revision = fixture.layers.in_use().read(project_at);
            fixture
                .plan
                .upstream_growth(
                    &revision,
                    &[path_a2],
                    a_comments[1],
                    super::OwnerTurn::After,
                    &BTreeSet::new(),
                    &fixture.tasks,
                )
                .unwrap()
        };
        let wake_a2 = match upstream {
            super::UpstreamPlan::Ready {
                growth,
                existing_deps,
                ..
            } => {
                assert!(!growth.is_empty(), "must mint a regular carry wake");
                assert_eq!(existing_deps, []);
                let woke = fixture.plan.grow(growth, &mut fixture.tasks);
                assert_eq!(woke.len(), 1);
                fixture
                    .plan
                    .wait_on(a_comments[1], &woke, &mut fixture.tasks)
                    .unwrap();
                woke[0]
            }
            super::UpstreamPlan::Cycle(cycle) => panic!("unexpected cycle: {cycle:?}"),
        };
        assert!(
            fixture.tasks.graph().waits_on(wake_a2, cons[0]),
            "grown wake must serialize behind overlapping open consolidator"
        );
        assert!(
            fixture.tasks.graph().waits_on(a_comments[1], wake_a2),
            "blocked task must wait on the minted wake"
        );
        assert!(!fixture.tasks.graph().ready_ids().contains(&wake_a2));

        fixture.close(cons[0]);
        fixture.close(woken_a1);
        fixture.close(wake_a2);
        let critic_r2 = fixture
            .plan
            .add_audit_critic(&alpha_bodies, "c1", 2, 1, 0, &mut fixture.tasks)
            .unwrap()
            .expect("round 2 critic");
        assert_ne!(
            fixture
                .plan
                .tile_of(critic_r1, &fixture.tasks)
                .unwrap()
                .key(),
            fixture
                .plan
                .tile_of(critic_r2, &fixture.tasks)
                .unwrap()
                .key(),
            "second audit cycle must use a distinct synthetic TileKey"
        );
    }

    #[test]
    fn stage_ready_for_audit_waits_for_earlier_rank_same_deliverable_stage() {
        let mut fixture = PlanFixture::build_with(TWO_PKG_FILES, true, false);
        let alpha_bodies = fixture.stage_key("alpha", "bodies");
        let a_skel = fixture.tasks_in("alpha", "skeleton");
        let a_bodies = fixture.tasks_in("alpha", "bodies");
        let b_skel = fixture.tasks_in("beta", "skeleton");

        for &id in &a_bodies {
            fixture.close(id);
        }
        assert!(
            fixture
                .plan
                .task_blocks_stage_audit(a_skel[0], &alpha_bodies, &fixture.tasks)
        );
        assert!(
            !fixture
                .plan
                .task_blocks_stage_audit(b_skel[0], &alpha_bodies, &fixture.tasks)
        );
        assert!(
            !fixture
                .plan
                .stage_ready_for_audit(&alpha_bodies, &fixture.tasks),
            "open earlier-rank stage on same deliverable must block bodies audit"
        );

        for &id in &a_skel {
            fixture.close(id);
        }
        assert!(
            fixture
                .plan
                .stage_ready_for_audit(&alpha_bodies, &fixture.tasks),
            "closing same-deliverable earlier-rank stage unblocks bodies audit while beta is open"
        );

        let born_body = fixture.wake_unit(a_bodies[0], "src/a1.rs")[0];
        assert!(
            !fixture
                .plan
                .stage_ready_for_audit(&alpha_bodies, &fixture.tasks)
        );
        fixture.close(born_body);
        assert!(
            fixture
                .plan
                .stage_ready_for_audit(&alpha_bodies, &fixture.tasks)
        );
    }

    #[test]
    fn of_works_populates_auditing_stages_and_consolidator_respects_upstream_audit() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, true);
        let alpha_bodies = fixture.stage_key("alpha", "bodies");
        let alpha_comments = fixture.stage_key("alpha", "comments");
        let a_bodies = fixture.tasks_in("alpha", "bodies");
        let a_comments = fixture.tasks_in("alpha", "comments");

        {
            let project_at = fixture.folder.at().unwrap();
            let revision = fixture.layers.in_use().read(project_at);
            let works = Works::of(&revision, &|layer| {
                layer.runs() == fair_layer::Runs::Planned
            })
            .unwrap();
            let pass_plan = Plan::of_works(&revision, works).unwrap();
            assert!(pass_plan.read.auditing_stages.contains(&alpha_bodies));
        }

        // Close initial tasks and spawn a comments consolidator (synthetic batch tile with empty
        // tile.units() and stale = [docs/a1.md]); it must still wait behind pending alpha/bodies.
        for &id in a_bodies.iter().chain(&a_comments) {
            fixture.close(id);
        }
        let comments_cons = fixture
            .plan
            .add_audit_consolidators(
                &alpha_comments,
                "c1",
                1,
                1,
                &[dummy_cluster(&["alpha/docs/a1.md"], Vec::new())],
                &mut fixture.tasks,
            )
            .unwrap()[0];
        assert_eq!(
            fixture
                .plan
                .tile_of(comments_cons, &fixture.tasks)
                .unwrap()
                .units(),
            []
        );
        let pending = BTreeSet::from([alpha_bodies.clone()]);
        assert!(
            fixture
                .plan
                .unblocked_ready(vec![comments_cons], &pending, &fixture.tasks)
                .is_empty(),
            "consolidator on downstream stage must stay blocked while upstream stage audit is pending"
        );
        let bodies_critic = fixture
            .plan
            .add_audit_critic(&alpha_bodies, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .unwrap();
        assert!(
            fixture.tasks.graph().waits_on(comments_cons, bodies_critic),
            "downstream consolidator must be wired behind upstream audit critic"
        );
    }

    #[test]
    fn audit_critic_and_consolidator_wait_on_open_upstream_carry_tasks() {
        let mut fixture = PlanFixture::build(TWO_PKG_FILES, true);
        let alpha_comments = fixture.stage_key("alpha", "comments");
        let a_bodies = fixture.tasks_in("alpha", "bodies");
        let a_comments = fixture.tasks_in("alpha", "comments");

        // Close alpha/comments tasks, keep alpha/bodies open, then spawn comments audit critic
        // and consolidator: both must wait on the open upstream alpha/bodies carry tasks via link.
        for &id in &a_comments {
            fixture.close(id);
        }
        let comments_critic = fixture
            .plan
            .add_audit_critic(&alpha_comments, "c1", 1, 1, 0, &mut fixture.tasks)
            .unwrap()
            .unwrap();
        assert!(
            a_bodies
                .iter()
                .all(|&b| fixture.tasks.graph().waits_on(comments_critic, b)),
            "downstream audit critic must wait on open upstream carry tasks"
        );

        let comments_cons = fixture
            .plan
            .add_audit_consolidators(
                &alpha_comments,
                "c1",
                1,
                1,
                &[dummy_cluster(&["alpha/docs/a1.md"], Vec::new())],
                &mut fixture.tasks,
            )
            .unwrap()[0];
        assert!(
            a_bodies
                .iter()
                .all(|&b| fixture.tasks.graph().waits_on(comments_cons, b)),
            "downstream audit consolidator must wait on open upstream carry tasks"
        );
    }
}
