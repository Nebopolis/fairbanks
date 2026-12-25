use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fair_base::{
    Clock, Fails as _, FindingKind, FoundPath, NodeKey, NodePath, ObjectId, PartVersion, RepoEntry,
    RepoPath, Tier, Versioned,
};
use fair_layer::engine::{LayerInUse, Made as _, Revision, StageAt, StatedUnit as _};
use fair_layer::{BriefText, ChangedFiles, Noted};
use fair_project::{Diff, NewMessage, ProjectError, ReadCommit, Report, Repository, Submitted};
use fair_propagate::{LayerUnit, RowUse, Work, Works, kinds};
use fair_schedule::{
    Assignment, AuditTask, Grows, Growth, Needing, NewTasks, Plan, PlanTasks, PlanTasksMut,
    RoomMade, Task, TaskGraph, TaskSlot,
};
use serde::{Deserialize, Serialize};

use crate::audit::{AuditOutcome, AuditProgress};
use crate::change::{Discovery, InSlot, TaskBase};
use crate::error::Carried;
use crate::input::{Context, with_input};
use crate::kept::KeptOver;
use crate::slot::StuckOnKind;
use crate::state::{StateFoundKind, StateRead};
use crate::trees::{self, Tied, WrittenBy};
use crate::{
    CarryError, Carrying, Direction, Engine, Model, Refused, Room, Row, RowId, SeatId, Stage,
    StageKey, StateFound, TaskId, TaskWhy, TileKey,
};
use fair_run::{CheckAsk, CheckOn, CheckResult};
use fair_ties::{MergeSide, TiesEdit};

/// Where a task stands, which its part of the state holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// It waits on the tasks it depends on, or its turn.
    Waiting,
    /// Its steps ran, and it waits for a seat.
    NeedsSeat {
        /// The commit its steps left.
        current: ReadCommit,
        /// It holds a previous worker's kept edits.
        kept: bool,
    },
    /// It runs on a seat.
    Working {
        /// The seat.
        seat: SeatId,
        /// The commit it started from.
        current: ReadCommit,
        /// It holds a previous worker's kept edits.
        kept: bool,
    },
    /// Its transforms settled it, and their result waits to be judged as a worker's would be.
    Settled {
        /// The commit its transforms left.
        current: ReadCommit,
    },
    /// Its worker on `seat` handed back its result, which waits in the state to be judged.
    Handed {
        /// The seat.
        seat: SeatId,
        /// The commit it started from.
        current: ReadCommit,
        /// It holds a previous worker's kept edits.
        kept: bool,
    },
    /// Its result is in the change, or it had no question, so the land counts its units carried.
    Accepted,
    /// A person chose to land what its change accepted before this task closed, so the land leaves its units owed.
    Unfinished,
    /// It waits on a person's choice, for this reason.
    Stuck(crate::StuckOn),
}

impl TaskState {
    /// Whether a failure a person decides can stick it: neither closed nor stuck already.
    #[must_use]
    pub(crate) fn can_stick(&self) -> bool {
        todo!()
    }

    /// Whether nothing of it changes again in its change, which lands once every task is closed.
    #[must_use]
    pub(crate) fn closed(&self) -> bool {
        todo!()
    }

    /// This task's coarse lifecycle slot for the schedule's [`TaskGraph`].
    fn slot(&self) -> TaskSlot {
        todo!()
    }

    /// Whether the task itself is accepted, so its result stands to land if its change's land is not dropped.
    pub(crate) fn carries(&self) -> bool {
        todo!()
    }

    /// The commit it works from, when it has one.
    pub(crate) fn current(&self) -> Option<&ReadCommit> {
        todo!()
    }

    /// The seat its worker holds, while it has one.
    pub(crate) fn seat(&self) -> Option<SeatId> {
        todo!()
    }
}

/// Persisted check/verify outcome recorded on an accepted task for downstream transform hints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum StoredVerifyOutcome {
    /// Structured check outcome with name, pass flag, and summary.
    Structured {
        check: String,
        passed: bool,
        summary: String,
    },
    /// Legacy pre-structured single-line check outcome (`"<check>: <outcome>"`).
    Legacy(String),
}

impl StoredVerifyOutcome {
    /// Converts this stored outcome into a typed [`fair_layer::UpstreamCheck`] tagged with `layer`.
    pub(crate) fn to_upstream_check(
        &self,
        layer: fair_lang::LayerName,
    ) -> fair_layer::UpstreamCheck {
        todo!()
    }
}

/// One task of the change in the slot, one part of the state: its entry in the plan, which wakes and waits move, where it stands, what its steps were built on, the statements its worker made that wait for a move to take them, and what its accepted result leaves the change's land.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskRun {
    entry: Task,
    state: TaskState,
    /// What its steps were built on and left, which its result is merged as the change over and its worker's writes are granted against.
    #[serde(default)]
    pub(crate) base: Option<TaskBase>,
    /// The worker's kept edits, preserved across stuck states so a relaunch starts from them until the task closes or retries from its steps.
    #[serde(default)]
    kept: Option<ReadCommit>,
    /// Where its worker starts from kept edits brought over a landing: each file both changed, which its brief names.
    #[serde(default)]
    kept_met: Option<Vec<RepoPath>>,
    /// The result its worker handed back, while it waits to be judged.
    #[serde(default)]
    handed: Option<Box<Handed>>,
    /// Incremental worker choices retained with the workspace until acceptance.
    #[serde(default)]
    draft: fair_project::StatedTies,
    /// The last result its workers handed back, which the next one counts on from.
    #[serde(default)]
    last_hand_back: Option<HandBack>,
    /// Its last result that was sent back, with each refusal, kept while the task waits for a seat or works and until its worker hands back again, which a new seat hears and the end of its worker's turn repeats.
    #[serde(default)]
    sent_back: Option<Box<(HandBack, Vec<crate::LayerWords>)>>,
    /// Whole check results recorded on this task while working or while its result waits to be judged.
    #[serde(default)]
    checks: Vec<CheckResult>,
    /// The reports its worker made, in order, while they wait to be read.
    #[serde(default)]
    reports: Vec<Report<RowId>>,
    /// What its worker said it did, once accepted.
    #[serde(default)]
    pub(crate) summary: fair_base::SentWords,
    /// Compact check and verification outcomes kept on acceptance for downstream hint dossiers.
    #[serde(default)]
    pub(crate) verify_outcomes: Vec<StoredVerifyOutcome>,
    /// The paths its accepted result wrote.
    #[serde(default)]
    pub(crate) written: Vec<RepoPath>,
    /// The change's accepted commit its accepted result left, which a later judgement runs a check
    /// on to find the first result that failed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) left: Option<ReadCommit>,
    /// The units its accepted result or no-question step carried, with each unit's input digest from the work at that task's input.
    #[serde(default)]
    pub(crate) carried: BTreeMap<fair_layer::UnitKey, fair_base::Digest>,
    /// The order in which this task was accepted within its change, preserved across save and restore.
    #[serde(default)]
    pub(crate) accepted_at: Option<u64>,
    /// The rows its worker reported and those the layer and the engine found in its result, which open as the change lands.
    #[serde(default)]
    pub(crate) rows: Vec<Row>,
    /// Pure intra-change seam rows left on `rows` at accept (same-stage sibling seams or
    /// intra-change follow-up seams targeting outputs of unstarted follow-up tiles), mapped to
    /// the remaining target paths whose owners have not yet accepted after seeing the row. When a
    /// row's path set empties, the row is removed from `rows`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
    /// `(reporter, row_id)` pairs present in other tasks' `rows` when this task was last seated,
    /// so accept-time seam settlement only clears pending seam rows that existed before this
    /// worker built its brief.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) briefed_rows: BTreeSet<(TaskId, RowId)>,
    /// The rows its worker closed, which close as the change lands.
    #[serde(default)]
    pub(crate) closes: BTreeMap<RowId, fair_base::SentWords>,
    /// The row its worker reported that says the person's edit the change carries cannot be met, which waits on a person's decision.
    #[serde(default)]
    pub(crate) uncarried: Option<Row>,
    /// Departures stated by the worker when handing back its task, shown on an open `Uncarried` decision.
    #[serde(default)]
    pub(crate) departures: fair_project::Departures,
    /// Whether a read of it failed on the machine's fault since its result last changed, so the next such failure sticks it.
    #[serde(default)]
    read_failed: bool,
    /// How many results of this task were sent back in the current model round, regardless of whether the refusals matched, reset on accept, model escalation, or a person's retry.
    #[serde(default)]
    send_backs: u32,
    /// Upstream tiles already grown once when a declared check failed outside this task's write grant, preventing infinite grow loops.
    #[serde(default)]
    upstream_grew: BTreeSet<fair_schedule::TileKey>,
    /// Failing check diagnostics from a downstream tile that blocked on and woke this tile to heal cross-tile errors.
    #[serde(default)]
    blocked_note: Vec<crate::LayerWords>,
    /// How many times this task re-blocked on upstream deliverables, reset on a person's retry.
    #[serde(default)]
    reblocks: u32,
    /// How many times the host automatically relaunched this task's session since it started or a person retried it.
    #[serde(default)]
    pub(crate) relaunches: u32,
    /// The seat whose session made its last hand-back, which a retry forgets, so that session's close counts as one with no submit of its own after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handed_by: Option<SeatId>,
    /// It held a seat in this change, so a later seating, such as a retry's or an escalation's, goes back to its tile's idle seat and its session's end counts toward the bound on sessions with no submit.
    #[serde(default)]
    held_seat: bool,
    /// The sessions in a row that closed on it with no submit of their own since its last hand-back; a retry from its saved edits keeps them, since it runs on the same input.
    #[serde(default, skip_serializing_if = "crate::slot::Unsubmitted::is_empty")]
    unsubmitted: crate::slot::Unsubmitted,
    /// The tier its layer gave this task's worker in place of the layer's own, as its steps last found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tier: Option<Tier>,
    /// The stronger model tier this task escalated to after hitting [`TASK_SEND_BACKS`], if it has escalated.
    #[serde(default)]
    escalated_tier: Option<Tier>,
    /// How many times this task escalated to a stronger model tier after hitting [`TASK_SEND_BACKS`].
    #[serde(default)]
    escalations: u32,
    /// How many times each asked check of the current handed or settled result was retried after giving no verdict.
    #[serde(default)]
    pub(crate) check_retries: BTreeMap<fair_run::CheckId, u32>,
}

/// How many results a task's workers may have sent back (identical or differing refusals) before the task escalates model tier or goes stuck for a person to decide.
pub const TASK_SEND_BACKS: u32 = 3;

/// How many times a task may re-block on upstream deliverables or cross-tile seams (`settled` or `handed` to `waiting`) before going stuck for a person to decide.
pub const UPSTREAM_BLOCKS: u32 = 6;

/// How many times a task stuck on repeated send-backs escalates to the next model tier before waiting on a person.
pub const MODEL_ESCALATIONS: u32 = 1;

/// How many times the host retries a task check that gave a transient no-verdict before sticking the task.
pub const CHECK_RETRIES: u32 = 1;

/// Where the next attempt of a stuck task begins.
#[derive(Clone, Copy)]
pub(crate) enum RetryFrom {
    /// Keep the previous worker's edits when available.
    SavedEdits,
    /// A person explicitly chose to discard any saved edits.
    Steps,
}

/// What happened to a task whose handed result was sent back.
enum SendBackOutcome {
    /// Sent back to continue working (or waiting for a seat).
    Retry,
    /// Hit [`TASK_SEND_BACKS`] and escalated once to the next model tier on a fresh seat.
    Escalated,
    /// Hit [`TASK_SEND_BACKS`] with no further escalation and went stuck for a person.
    Stuck,
}

impl TaskRun {
    fn mention_draft(&self, brief: &mut BriefText) {
        todo!()
    }

    /// Appends every refusal from the last sent-back submit so `brief` exposes the full list even
    /// when a short monitor feed notification summarized it.
    fn mention_sent_back(&self, brief: &mut BriefText) {
        todo!()
    }

    /// The task of `entry`, which waits.
    fn waiting(entry: Task) -> TaskRun {
        todo!()
    }

    /// Its run of sessions with no submit of their own, with the session of `seat` that closed with `why` after the checks it recorded, and the refusals its last result was sent back with when it holds them; none when that session made the last hand-back.
    fn closed_unsubmitted(
        &self,
        seat: SeatId,
        why: Option<crate::LayerWords>,
    ) -> Option<crate::slot::Unsubmitted> {
        todo!()
    }

    /// Whether the close of `seat`'s session would be the [`crate::slot::UNSUBMITTED_SESSIONS`]th in a row with no submit of its own: the one bound the relaunch answer and the close both read.
    pub(crate) fn unsubmitted_at_bound(&self, seat: SeatId) -> bool {
        todo!()
    }

    /// Its entry in the plan.
    pub(crate) fn entry(&self) -> &Task {
        todo!()
    }

    /// Where it stands.
    pub(crate) fn state(&self) -> &TaskState {
        todo!()
    }

    /// What its accepted worker said it did.
    pub(crate) fn summary(&self) -> &fair_base::SentWords {
        todo!()
    }

    /// The paths its accepted result wrote.
    pub(crate) fn written(&self) -> &[RepoPath] {
        todo!()
    }

    /// The result its worker handed back that waits to be judged.
    pub(crate) fn handed(&self) -> Option<&Handed> {
        todo!()
    }

    /// The first report its worker made that waits to be read.
    pub(crate) fn report(&self) -> Option<&Report<RowId>> {
        todo!()
    }

    /// It enters `state`; a state its worker no longer works in takes no statement, so those that wait go.
    pub(crate) fn enter(&mut self, state: TaskState) {
        todo!()
    }

    /// It waits again with `kept`, its worker's edits over the steps its base names, which its next steps bring over what landed since: a task that waits with none starts afresh.
    fn wait_with(&mut self, kept: Option<ReadCommit>) {
        todo!()
    }

    /// Its workers' edits as it stands: those of the result that waits to be judged, else those its worker started from.
    fn held_edits(&self) -> Option<ReadCommit> {
        todo!()
    }

    /// It goes stuck on `on` with its workers' edits kept, so a retry goes on from them.
    fn stick(&mut self, on: crate::StuckOn) {
        todo!()
    }

    /// It waits for a seat, whose worker starts from the edits its workers left, or from `current` where they left none.
    fn reseat(&mut self, current: ReadCommit) {
        todo!()
    }

    /// Sends its handed result, the hand-back `of`, back with `refused`: its worker works on at `seat` where it still holds one, or it waits for a seat with its edits kept; once [`TASK_SEND_BACKS`] results have been sent back in this round, it escalates to `next_tier` on a fresh seat with its edits and `refused` when available, or else goes stuck on `refused` for a person with its edits kept.
    fn send_back(
        &mut self,
        refused: Vec<crate::LayerWords>,
        seat: Option<SeatId>,
        of: Option<HandBack>,
        next_tier: Option<Tier>,
    ) -> SendBackOutcome {
        todo!()
    }

    fn diagnostic_row(
        &self,
        evidence: &fair_base::Cell,
        text: fair_base::SentWords,
    ) -> Result<fair_propagate::Row, ReportRefused> {
        todo!()
    }

    fn diagnostic(&self, evidence: &fair_base::Cell) -> Option<(&CheckResult, &RepoPath)> {
        todo!()
    }

    /// Records `result`, replacing each earlier result of the same check and strictness, but for
    /// a run on another tree while its handed result waits, which the judge reads beside it: a run
    /// on the merged result, on the change's accepted tree and on the tree an earlier result left.
    pub(crate) fn record_check(&mut self, result: CheckResult) {
        todo!()
    }

    /// Whether `result` belongs on this task now: whole while working, or answering an ask of its waiting handed result.
    pub(crate) fn would_record(&self, result: &CheckResult) -> bool {
        todo!()
    }

    /// The recorded result that answers `ask`, if any.
    pub(crate) fn check_answer(&self, ask: &CheckAsk) -> Option<&CheckResult> {
        todo!()
    }

    /// Its worker handed back `handed`, which waits here to be judged when the task works, as the hand-back it counts.
    fn hand(&mut self, handed: Handed) -> HandBack {
        todo!()
    }

    /// Its worker, who holds it, reported `report`, which waits here to be read.
    fn note(&mut self, report: Report<RowId>) {
        todo!()
    }

    /// Number of upstream/sibling seam reblock rounds this task has taken.
    #[cfg(test)]
    pub(crate) fn reblocks(&self) -> u32 {
        todo!()
    }

    /// The objects it names.
    pub(crate) fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// Each task of the change in the slot, its plan entry with its run, each a part of its own behind its own `Arc`, alongside maintained indices by state, tile, dependency, written path and reported rows so per-call queries follow active/touched tasks rather than every task in the project.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tasks(Arc<TasksInner>);

#[derive(Clone, Debug, Default)]
struct TasksInner {
    runs: BTreeMap<TaskId, Versioned<TaskRun>>,
    graph: TaskGraph,
    needs_seat: BTreeSet<TaskId>,
    working: BTreeSet<TaskId>,
    deciding: BTreeSet<TaskId>,
    reported: BTreeSet<TaskId>,
    judging: BTreeSet<TaskId>,
    written_by: BTreeMap<RepoPath, (u64, TaskId)>,
    accepted_by_tile: BTreeMap<TileKey, BTreeSet<TaskId>>,
    next_accept: u64,
    with_rows: BTreeSet<TaskId>,
    #[cfg(test)]
    walks: Arc<std::sync::atomic::AtomicUsize>,
}

impl TasksInner {
    #[cfg(test)]
    fn count_walk(&self, n: usize) {
        todo!()
    }

    /// Rebuilds every index from `runs` in one pass.
    fn from_runs(runs: BTreeMap<TaskId, Versioned<TaskRun>>) -> TasksInner {
        todo!()
    }

    /// Synchronizes all index entries for `id` after mutating its `TaskRun`.
    fn sync_one(&mut self, id: TaskId) {
        todo!()
    }
}

impl Tasks {
    /// The tasks of a plan as it begins, each waiting, made by a move of `clock`.
    pub(crate) fn of(tasks: NewTasks, clock: &mut Clock) -> Tasks {
        todo!()
    }

    /// The tasks as a save held them.
    pub(crate) fn restored(runs: BTreeMap<TaskId, TaskRun>) -> Tasks {
        todo!()
    }

    /// The table a move of the plan moves its tasks through, each move counted by `clock`.
    pub(crate) fn moving<'t>(&'t mut self, clock: &'t mut Clock) -> TasksMoving<'t> {
        todo!()
    }

    /// Total number of tasks registered in this plan.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        todo!()
    }

    /// Task `id`'s run.
    pub(crate) fn get(&self, id: TaskId) -> Option<&TaskRun> {
        todo!()
    }

    /// Where task `id` stands.
    pub(crate) fn state(&self, id: TaskId) -> Option<&TaskState> {
        todo!()
    }

    /// The version of task `id`'s last move.
    pub(crate) fn at(&self, id: TaskId) -> Option<PartVersion> {
        todo!()
    }

    /// Mutates task `id`'s run with `f`, counted by `clock`, then synchronizes every task index.
    pub(crate) fn update<R>(
        &mut self,
        id: TaskId,
        clock: &mut Clock,
        f: impl FnOnce(&mut TaskRun) -> R,
    ) -> Option<R> {
        todo!()
    }

    /// Mutates task `id`'s plan entry in place (for fields that do not change state, tile or deps).
    fn edit_entry(&mut self, id: TaskId, clock: &mut Clock) -> Option<&mut Task> {
        todo!()
    }

    /// Whether every task is closed, in O(1).
    pub(crate) fn all_closed(&self) -> bool {
        todo!()
    }

    /// Whether any task is working or waiting for a seat, in O(1).
    pub(crate) fn has_active(&self) -> bool {
        todo!()
    }

    /// Tasks waiting on a person's decision (stuck non-held or uncarried), in id order, in O(|deciding|).
    pub(crate) fn deciding_ids(&self) -> Vec<TaskId> {
        todo!()
    }

    /// Whether any task waits on a person's decision, in O(1).
    pub(crate) fn has_deciding(&self) -> bool {
        todo!()
    }

    /// Tasks ready to step, in id order, in O(|ready|).
    pub(crate) fn ready_ids(&self) -> Vec<TaskId> {
        todo!()
    }

    /// Tasks waiting for a seat, in id order, in `O(|needs_seat|)`.
    pub(crate) fn needs_seat_ids(&self) -> Vec<TaskId> {
        todo!()
    }

    /// Tasks with pending reports, in id order, in O(|reported|).
    pub(crate) fn reported_ids(&self) -> Vec<TaskId> {
        todo!()
    }

    /// Tasks waiting to be judged (handed or settled), in id order, in O(|judging|).
    pub(crate) fn judging_ids(&self) -> Vec<TaskId> {
        todo!()
    }

    /// The accepted task whose result last wrote `path`, in O(log P).
    pub(crate) fn written_by(&self, path: &RepoPath) -> Option<TaskId> {
        todo!()
    }

    /// Every row reported by tasks that have reported rows, in `O(|with_rows|)`.
    pub(crate) fn reported_rows(&self) -> impl Iterator<Item = (TaskId, &Row)> {
        todo!()
    }

    /// Current task-walk count for tests, resetting it to zero.
    #[cfg(test)]
    pub(crate) fn take_walks(&self) -> usize {
        todo!()
    }

    /// Accepted tasks of `tile` in id order, in `O(|accepted on tile|)`.
    pub(crate) fn accepted_on(&self, tile: &TileKey) -> impl Iterator<Item = (TaskId, &TaskRun)> {
        todo!()
    }

    /// Unclosed tasks in id order, in `O(|open|)`.
    pub(crate) fn open(&self) -> impl Iterator<Item = (TaskId, &TaskRun)> {
        todo!()
    }

    /// Each task with its run.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (TaskId, &TaskRun)> {
        todo!()
    }

    /// Each task with the version of its last move and its run.
    pub(crate) fn parts(&self) -> impl Iterator<Item = (TaskId, PartVersion, &TaskRun)> {
        todo!()
    }
}

/// A task waits until it steps, and stays open until it is accepted.
impl PlanTasks for Tasks {
    fn task(&self, id: TaskId) -> Option<&Task> {
        todo!()
    }

    fn graph(&self) -> &TaskGraph {
        todo!()
    }
}

/// The tasks of the change in the slot as a move of its plan moves them, each move counted by the state's clock.
pub(crate) struct TasksMoving<'t> {
    tasks: &'t mut Tasks,
    clock: &'t mut Clock,
}

impl PlanTasks for TasksMoving<'_> {
    fn task(&self, id: TaskId) -> Option<&Task> {
        todo!()
    }

    fn graph(&self) -> &TaskGraph {
        todo!()
    }
}

/// A wake, a wait and a pass's batch move the task they touch, and add a task that waits.
impl PlanTasksMut for TasksMoving<'_> {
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

/// One task, as a status, a brief or an event shows it, which the protocol sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskView {
    /// Its id.
    pub id: TaskId,
    /// Its deliverable and layer.
    pub stage: StageKey,
    /// Its tile.
    pub tile: TileKey,
    /// Which way it moves content.
    pub direction: Direction,
    /// Why it has work.
    pub why: Vec<TaskWhy>,
    /// Where it stands.
    pub state: TaskState,
    /// What its worker said it did, once accepted, as it sent it.
    pub summary: fair_base::SentWords,
}

/// What a task's steps came to, read off the owner on commits it built from the task's input; only [`Carrying::step`] makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stepped {
    task: TaskId,
    outcome: StepOutcome,
    /// The commit the steps were built on.
    base: ReadCommit,
}

/// The commits a task's steps built.
impl fair_base::Parts<ObjectId> for Stepped {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// What a task's steps came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StepOutcome {
    /// The task has no question, so it counts as carried with no step run, at these unit input digests.
    NoQuestion {
        /// Each carried unit's input digest from the work at the task's input.
        carried: BTreeMap<fair_layer::UnitKey, fair_base::Digest>,
    },
    /// The transforms settled it.
    Settled {
        /// The commit they left, which is its result.
        current: ReadCommit,
    },
    /// It needs a worker.
    NeedsWorker {
        /// The commit the steps left, which the worker starts from unless it has kept edits.
        current: ReadCommit,
        /// The edits its earlier worker kept, brought over `current`, which the worker starts from.
        kept: Option<KeptOver>,
        /// The tier its layer gives this task's worker in place of the layer's own.
        tier: Option<Tier>,
    },
    /// The layer's rules refused what a transform wrote.
    Broke {
        /// The transform.
        step: crate::StepName,
        /// Each rule broken, worded.
        found: Vec<crate::LayerWords>,
    },
}

/// What the design tool, which the host runs over a worker's workspace, lets the worker of a task do: the engine's answer for each task, which no layer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesignAccess {
    /// Reads, and edits shown as previews, as the reader of an edit does.
    Reads,
    /// Reads and edits, which write the workspace's design, as a carry back does.
    Edits,
}

/// What a session needs to take a task: the commit its worktree resets to, its model and its layer's own tools. A layer's worker hands its result back with `done`.
#[derive(Clone, Debug)]
pub struct TaskStart {
    /// The task.
    pub task: TaskId,
    /// Its seat.
    pub seat: SeatId,
    /// The commit its worktree resets to.
    pub input: ReadCommit,
    /// It holds a previous worker's kept edits.
    pub kept: bool,
    /// The model.
    pub model: Model,
    /// What the design tool lets its worker do, as its layer says for its direction; none when the task has no design tool.
    pub design: Option<DesignAccess>,
    /// Launch without project-level instruction files (such as `CLAUDE.md`).
    pub omit_project_instructions: bool,
}

/// A worker's workspace as it handed it back: its files as they stood with the ids rows the land mints them, which its own checks ran on, the changes over the task's input, and what it said; a held one is saved with the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handed {
    /// The workspace's files as they stood, with the ids rows the land mints for its new nodes, on the read commit its HEAD is at.
    pub on: CheckOn,
    /// Its changes over the task's input, the commit its workspace reset to; empty for a task its transforms settled.
    pub diff: Diff,
    /// Worker files changed by submit-time formatting, as originally submitted.
    #[serde(default, skip_serializing_if = "Diff::is_empty")]
    pub originals: Diff,
    /// Its changes on a commit, as [`Carrying::handed_edits`] keeps them, which its task goes on from wherever the result does not hold; none where it changed nothing the task writes.
    #[serde(default)]
    pub kept: Option<ReadCommit>,
    /// What it said with `done`.
    pub submitted: Submitted,
}

impl Handed {
    /// Preserve the bytes before formatting without changing the worker's retry tree.
    fn witness(
        &self,
        engine: &Engine,
        repository: &Repository,
        kept: &ReadCommit,
        by: WrittenBy<'_>,
        path: &RepoPath,
    ) -> Result<ReadCommit, CarryError> {
        todo!()
    }

    /// Whether a task keeps `result` while this hand-back waits: it answers any whole check on this tree (design, declared strict or doc-deferred, built-in compile, built-in rustdoc, or built-in doctest), or is a run on that tree.
    fn keeps(&self, result: &CheckResult) -> bool {
        todo!()
    }
}

/// Resolved check tree and worker context for one worker `check` tool call.
#[derive(Clone, Debug)]
pub struct WorkerCheckPlan {
    /// The tree to check (with the deliverable's kept skeleton projected onto `<crate_dir>/` for skeleton workers).
    pub on: CheckOn,
    /// Task context shaping how `"compile"`, `"test"`, `"verify"`, `cargo_dep_*`, and declared checks resolve.
    pub context: fair_run::WorkerCheckContext,
}

/// The workspace's tree and commit, and the blobs of its changes.
impl fair_base::Parts<ObjectId> for Handed {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// Why a report was not taken, which the host tells the worker in the protocol's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReportRefused(pub(crate) ReportRefusedKind);

/// Each reason a report was not taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReportRefusedKind {
    /// The row names no node, path or dot.
    NoPlace,
    /// A concrete edit needs a node or at least one file.
    NoTarget,
    /// The diagnostic is not a failed check held for this task on this tree.
    StaleEvidence,
    /// Only a concrete edit routes additional files.
    UnexpectedTargets,
    /// The row's path names a folder of the revision, where a row's path names a file.
    Folder(fair_base::RepoDir),
    /// The close names a row the task's brief does not list.
    NotListed(RowId),
    /// A reviewer's close names a row that is not open or whose kind no reviewer closes.
    Unclosable(RowId),
    /// The row's node is placed in a file the task writes that holds nothing realizing it: the task writes what realizes it.
    Placed {
        /// The node.
        node: fair_lang::NodeLabel,
        /// The file it is placed in.
        path: RepoPath,
    },
}

/// What a reviewer's report comes to over a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewTaken(pub(crate) Taken);

/// What a reviewer's report asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// A row to open.
    Opens(crate::RowNote),
    /// An open row to close, with why.
    Closes(RowId, fair_base::SentWords),
}

impl ReviewTaken {
    /// A row to open, its place named against the design as a task's report names it.
    pub(crate) fn opens(note: crate::RowNote) -> ReviewTaken {
        todo!()
    }

    /// An open row a reviewer may close, with why it no longer holds.
    pub(crate) fn closes(key: RowId, reason: fair_base::SentWords) -> ReviewTaken {
        todo!()
    }
}

/// What a report's row reads as.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ReportedAs {
    /// A row to open.
    Opens(Row),
    /// A row the brief lists, to close.
    Closes(RowId, fair_base::SentWords),
    /// No row: the node is placed where nothing realizes it, so the report wakes the tasks that write its file, whose change reads the node.
    Wakes,
}

/// A worker's report read against its task, off the owner: the row with its place named as rows hold it, or the units it wakes with what they give and need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReportRead {
    task: TaskId,
    report: ReportedAs,
    growth: Growth,
}

/// What a report did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReportTaken {
    /// The row opens when the change ends, and the host raises it now. An unsatisfiable row also asks a person to decide the edit.
    Opened {
        /// The row.
        row: Row,
        /// The tasks of the units whose outputs it asks an edit of.
        woke: Vec<TaskId>,
    },
    /// The row the task's brief lists closes when the change lands.
    Closes,
    /// No row opens: the tasks that write the file a node is placed in, where nothing realizes it, carry the node.
    Woke,
}

/// What the engine tells the host beside a move, which the host raises as it sees fit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Notice(pub(crate) NoticeKind);

/// Each notice the engine tells the host beside a move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NoticeKind {
    /// A shape moved and the tip has no code index, so only names reached what refers to it.
    Unindexed,
    /// A shape came back to the outputs of units a shape already woke, which a chain wakes once.
    ShapesAgain(Vec<RepoEntry>),
    /// A pass's batches left these changed nodes with no row, so they reached no code.
    Undecided(Vec<NodePath>),
    /// These nodes have no id, so no row can tie them and no stop can name them: changed nodes a pass met, or holds a result, a report or a reading contradicts, which hold nothing until they have one.
    Unnamed(Vec<NodePath>),
    /// What a result reaches could not be read, with the error's kind and words.
    Unreached(fair_base::SaidFailure<fair_lang::FindingCites>),
}

/// A result judged against its grant and its layer's rules, with what it wakes, read off the owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Judged {
    task: TaskId,
    discoveries: Vec<Discovery>,
    verdict: Verdict,
    merged: Option<ReadCommit>,
    written: Vec<RepoPath>,
    /// Each carried unit's input digest from the work at the task's input.
    carried: BTreeMap<fair_layer::UnitKey, fair_base::Digest>,
    /// The rows the engine found of the result: each path it writes over another task's result with no wait between them.
    overlaps: Vec<Row>,
    summary: fair_base::SentWords,
    woken: Woken,
    /// What it adds to the change's plan, ordered by the plan.
    growth: Growth,
    /// Post-carry adversarial audit transition decided by this judgement.
    audit: AuditOutcome,
    /// Pure intra-change seam rows left on this task at accept, keyed to the target paths whose
    /// owners have not yet accepted.
    pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
    /// Owned unit outputs (excluding `extra_grants`) of an accepted non-audit, non-workerless
    /// task, matching `rows_of` visibility for clearing matching pending seam paths.
    accept_writes: Vec<RepoEntry>,
    /// Whether the accepted task's stage is doc-only (`runs_docs`), which may only settle pending
    /// seam rows reported by another `runs_docs` stage.
    acceptor_runs_docs: bool,
    /// Per-tile diagnostic lines attached to downstream sibling tasks woken by `growth` (for
    /// example unowned check failures deferred across a cyclic sibling wake).
    woke_notes: Vec<(fair_schedule::TileKey, crate::LayerWords)>,
}

/// What a result wakes of its change, read off the owner, which its accept applies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Woken {
    /// The shapes it moved, each of which wakes what refers to it once in the change.
    seen: Vec<fair_layer::ShapeMoved>,
    /// The units a shape woke, which no later shape wakes again.
    chained: Vec<LayerUnit>,
    /// What to raise.
    notices: Vec<Notice>,
}

impl Judged {
    /// The task.
    pub(crate) fn task(&self) -> TaskId {
        todo!()
    }

    /// What it comes to.
    pub(crate) fn verdict(&self) -> &Verdict {
        todo!()
    }
}

/// Details of a task blocked on an upstream deliverable or same-crate sibling tile.
#[derive(Clone, Debug)]
pub(crate) struct BlockedUpstream {
    pub(crate) task: TaskId,
    pub(crate) growth: Growth,
    pub(crate) grew_tiles: Vec<fair_schedule::TileKey>,
    pub(crate) existing_deps: Vec<TaskId>,
    pub(crate) refused: Vec<crate::LayerWords>,
    /// Per-tile routing of `blocked_note` lines to matching `deps`; when empty, every `dep`
    /// receives all of `refused`.
    pub(crate) dep_tile_notes: Vec<(fair_schedule::TileKey, crate::LayerWords)>,
    /// Seam notes attached directly to waiting sibling tasks when a single consumed seam row
    /// cites both a blocking upstream owner and a waiting downstream owner.
    pub(crate) extra_notes: Vec<(TaskId, crate::LayerWords)>,
    pub(crate) consumed_rows: Vec<Row>,
}

/// What a task's judge gives: a verdict, submit-time checks whose answers the task's record lacks, or an upstream block that grows/waits on the failing deliverable or sibling seam tile.
#[derive(Clone, Debug)]
pub(crate) enum JudgeOut {
    /// A verdict.
    Verdict(Box<Judged>),
    /// Checks the host runs in its pool before the judge runs again.
    OweChecks { task: TaskId, asks: Vec<CheckAsk> },
    /// Blocked on another deliverable's failing check or a same-crate sibling tile's requested seam; park with its worker's edits kept, wake the owner, and resume once it accepts.
    Blocked(Box<BlockedUpstream>),
}

/// All layer names transitively upstream of `stage` on the same deliverable.
fn upstream_layers(at: &Revision<'_>, stage: &Stage) -> BTreeSet<fair_lang::LayerName> {
    todo!()
}

/// Whether the result of `entry` runs its deliverable's checks, which is what makes the rules of its change its own to show.
pub(crate) fn runs_checks(layer: &dyn StageAt, entry: &Task) -> bool {
    todo!()
}

/// The commits and blobs a judge built.
impl fair_base::Parts<ObjectId> for JudgeOut {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// The commits and blobs a judge built.
impl fair_base::Parts<ObjectId> for Judged {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// What a judged result comes to, which its accept records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// It holds, and its accept takes it into the change, with what the layer found in it.
    Holds {
        /// The rows the layer found in the result, which open once the change lands and which its worker is told as advice.
        advice: Vec<Row>,
    },
    /// The worker is told why the result is refused, and its task stays.
    SentBack {
        /// Each refusal, in the words of its owner: the engine for the grant and the kept folders, the project or the language for an untaken write, the layer, or the checks for a failed declared check.
        refused: Vec<crate::LayerWords>,
    },
    /// It does not hold, and no worker wrote it to be told: its transforms' result, which its accept leaves stuck.
    Stuck {
        /// Each refusal, in the words of its owner.
        refused: Vec<crate::LayerWords>,
    },
}

/// Which of its task's results a worker handed back, counted from 1 over the task's life, so the verdict on it reads apart from the verdict on an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HandBack(std::num::NonZeroU32);

impl HandBack {
    /// A task's first hand-back, which a service with no engine answers.
    pub const FIRST: HandBack = HandBack(std::num::NonZeroU32::MIN);

    /// The hand-back after this one.
    fn next(self) -> HandBack {
        todo!()
    }
}

/// The hand-back's number, as a person counts it.
impl std::fmt::Display for HandBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// What an accept did beside recording the verdict: the seat whose worker hears it, and what to raise, among it the notice of each hold with no key the result contradicts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Accepted {
    /// The seat that held the task.
    pub(crate) seat: Option<SeatId>,
    /// The hand-back the verdict judged, read before the accept clears it; none when the task is gone or no worker handed it back.
    pub(crate) of: Option<HandBack>,
    /// What to raise.
    pub(crate) notices: Vec<Notice>,
}

/// Reads unified diffs for edits with both versions present.
fn edit_patches(
    repository: &Repository,
    edits: &[crate::HandEdited],
) -> Result<BTreeMap<RepoPath, fair_project::DiffText>, CarryError> {
    todo!()
}

/// Builds the brief for an automatic post-carry critic or finding-scoped consolidator task.
fn audit_brief(
    engine: &Engine,
    slot: &InSlot<'_>,
    context: &Context<'_>,
    tree: &fair_project::Snapshot<'_>,
    task: TaskId,
    run: &TaskRun,
    audit: &AuditTask,
) -> Result<BriefText, CarryError> {
    todo!()
}

/// A layer's error, named by its layer.
fn layered<T>(
    layer: &dyn StageAt,
    result: Result<T, fair_layer::LayerError>,
) -> Result<T, CarryError> {
    todo!()
}

/// The input digests of `units` of `stage` from the work over `at`: empty for a carry-back task.
fn carried_units(
    at: &Revision<'_>,
    stage: &Stage,
    direction: Direction,
    units: &[fair_layer::UnitKey],
) -> Result<BTreeMap<fair_layer::UnitKey, fair_base::Digest>, CarryError> {
    todo!()
}

/// What a task may write: a batch's grant, or the outputs of the units it owns as its layer states them at its input and the hand-edited outputs it writes again.
pub(crate) fn grant_of(
    seen: &crate::input::TaskSeen<'_>,
    batch: Option<&fair_layer::engine::Batch>,
) -> Vec<RepoEntry> {
    todo!()
}

/// What an audit task may write: nothing for a read-only critic, and only the exact files named by
/// its finding cluster for a finding-scoped consolidator.
fn audit_grant(audit: &AuditTask) -> Vec<RepoEntry> {
    todo!()
}

/// What a task may write, including the design directory when carrying back and any unit-level
/// forward-carry extra grants (such as crate-root boundary cleanup in child modules). Audit tasks
/// override the normal unit grant with [`audit_grant`].
fn effective_grant(seen: &crate::input::TaskSeen<'_>, run: &TaskRun) -> Vec<RepoEntry> {
    todo!()
}

/// A change's tasks: their steps, seats, briefs, tools, reports and results.
impl Carrying {
    /// The tasks ready to step: waiting, with each task they depend on closed and no upstream
    /// audited stage still pending audit completion; none unless the change's tasks run.
    pub(crate) fn ready(&self) -> Vec<TaskId> {
        todo!()
    }

    /// The working task's saved choices, including any from a sent-back result.
    #[must_use]
    pub fn draft(&self, task: TaskId) -> Option<&fair_project::StatedTies> {
        todo!()
    }

    /// The live check result behind a citation, only for the worker's current task.
    #[must_use]
    pub fn evidence(&self, task: TaskId, id: &fair_base::Cell) -> Option<&CheckResult> {
        todo!()
    }

    pub(crate) fn stage_ties(&mut self, task: TaskId, draft: fair_project::StatedTies) {
        todo!()
    }

    /// Build a proposed draft on the seat lane. A refused edit leaves the original draft intact.
    ///
    /// # Errors
    /// The task's layer, design or workspace cannot be read.
    pub fn preview_ties(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
        dir: &std::path::Path,
        mut call: crate::toolbox::Ties,
    ) -> Result<crate::toolbox::Preview, CarryError> {
        todo!()
    }

    /// The write grant of `task` at its current input commit: every file or directory the worker may write; `None` if the task is not running or its grant cannot be read.
    #[must_use]
    pub fn task_grant(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Option<Vec<RepoEntry>> {
        todo!()
    }

    /// The edits a worker of `task` hands back, `diff` over `input` that `standing` holds, on a commit its task goes on from; none where it changed nothing the task writes. Its changes outside the task's grant, and of the tables no worker writes, are left out, unless the grant does not read or the language or a folder the host keeps takes none of the rest: then every change stays, for a later worker to mend.
    ///
    /// # Errors
    /// Git does not read the input or write the commit.
    pub fn handed_edits(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
        (input, standing): (&ReadCommit, &fair_project::Snapshot<'_>),
        diff: &Diff,
    ) -> Result<Option<ReadCommit>, CarryError> {
        todo!()
    }

    /// Builds the check tree and worker context for `task`'s standing workspace at `dir`.
    /// For compile-only skeleton stages, projects the edits of the kept skeleton onto the
    /// crate directory in an in-memory git tree without touching the worker's checkout.
    ///
    /// # Errors
    /// When git fails reading the workspace or its design fails to read by the machine's fault.
    pub fn worker_check_plan(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
        dir: &std::path::Path,
        local: &fair_project::LocalFiles,
        input: &ReadCommit,
    ) -> Result<WorkerCheckPlan, CarryError> {
        todo!()
    }
}

/// Reads `worktree`'s standing tree with any minted design keys from `input_tree`.
fn standing_for_worker_check<'a>(
    worktree: &'a fair_project::Worktree,
    local: &fair_project::LocalFiles,
    input_tree: &fair_project::Snapshot<'_>,
) -> Result<fair_project::Snapshot<'a>, CarryError> {
    todo!()
}

/// Minimal worker check context used when a task's input tree cannot be read.
fn fallback_worker_context(
    deliverable: NodeKey,
    defer_doc_lints: bool,
) -> fair_run::WorkerCheckContext {
    todo!()
}

/// Collects the deliverable and design nodes touched by `task`.
fn touched_nodes_of(
    deliverable: NodeKey,
    seen: &crate::input::TaskSeen<'_>,
    run: &TaskRun,
) -> BTreeSet<NodeKey> {
    todo!()
}

/// Looks up the repo directory of `deliverable` in `standing`, falling back to `input_tree`.
fn deliverable_dir(
    standing: &fair_project::Snapshot<'_>,
    input_tree: &fair_project::Snapshot<'_>,
    deliverable: NodeKey,
) -> Option<fair_base::RepoDir> {
    todo!()
}

/// Resolves verification stages reachable for `stage` on `standing` (falling back to `input_tree`).
fn reachable_verify_stages(
    engine: &Engine,
    (standing, input_tree): (&fair_project::Snapshot<'_>, &fair_project::Snapshot<'_>),
    stage: &Stage,
    (is_runner, direction): (bool, Direction),
    touched: &BTreeSet<NodeKey>,
) -> Vec<StageKey> {
    todo!()
}

/// Picks the Cargo package directory to scan for `todo!()` stubs (`own_dir`, or the first crate the
/// task's outputs are in, or the first covered crate).
fn cargo_scan_dir(
    standing: &fair_project::Snapshot<'_>,
    input_tree: &fair_project::Snapshot<'_>,
    own_dir: Option<fair_base::RepoDir>,
    covered: &CoveredGrant,
) -> Option<fair_base::RepoDir> {
    todo!()
}

/// Whether `grant` overlaps `deliv`'s shipped file or folder.
fn grant_overlaps_deliverable(grant: &[RepoEntry], deliv: &fair_lang::Deliverable) -> bool {
    todo!()
}

/// Whether an open task on another deliverable leaves that deliverable's implementation pending for `asking_task`.
fn open_task_defers_covered_checks(
    tasks: &Tasks,
    open_id: TaskId,
    open_stage: &fair_layer::engine::Stage,
    open_run: &TaskRun,
    asking_task: TaskId,
) -> bool {
    todo!()
}

/// Whether `deliv` has an accepted `defers_doc_lints` stage and either an open non-audit `runs_docs` task or no later non-deferring accept.
fn deliverable_defers_docs(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    deliv: NodeKey,
) -> bool {
    todo!()
}

/// Other deliverables overlapped by a task's write grant, split into open, closed, and closed doc-deferring crates, with those its own outputs are in.
#[derive(Default)]
struct CoveredGrant {
    writes: Vec<NodeKey>,
    open: Vec<NodeKey>,
    closed: Vec<NodeKey>,
    deferred_docs: Vec<NodeKey>,
}

impl CoveredGrant {
    /// Each deliverable in the order a worker's crate is picked from when its own is none: those
    /// its outputs are in, then the open, then the closed.
    fn picked_first(&self) -> impl Iterator<Item = NodeKey> + '_ {
        todo!()
    }
}

/// Splits other deliverables overlapped by `grant` into open, closed, and closed doc-deferring crates for `asking_task`, and names those `outputs`, the grant's own part, are in.
fn covered_for_grant(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    asking_task: TaskId,
    deliverables: &fair_lang::Deliverables,
    own_deliverable: NodeKey,
    own_defers_docs: bool,
    (grant, outputs): (&[RepoEntry], &[RepoEntry]),
) -> CoveredGrant {
    todo!()
}

/// Returns true when any `.rs` file under `<crate_dir>/src/` in `snapshot` contains a live `todo!(...)` macro call outside comments and string literals.
fn crate_has_todo_stubs(
    snapshot: &fair_project::Snapshot<'_>,
    crate_dir: &fair_base::RepoDir,
) -> bool {
    todo!()
}

/// Advances past ASCII whitespace, `//` line comments, and nested `/* ... */` block comments.
fn skip_rust_ws_and_comments(bytes: &[u8], mut idx: usize) -> usize {
    todo!()
}

/// If `bytes[i..]` starts a Rust raw string (`r"..."`, `r#"..."#`, `br#...`, `cr#...`), returns the index after its closing delimiter.
fn skip_rust_raw_string(bytes: &[u8], i: usize) -> Option<usize> {
    todo!()
}

/// Scans Rust source text for a `todo!` macro invocation, skipping line/block comments, strings, raw strings, and character literals.
fn rust_source_has_todo_macro(src: &str) -> bool {
    todo!()
}

impl StateRead<'_> {
    /// The result that waits to be judged of `task`: its worker's, or what its transforms settled, handed back as no worker's, its files at the commit they left and no changes over it.
    fn waiting_result(&self, repository: &Repository, task: TaskId) -> Result<Handed, CarryError> {
        todo!()
    }

    /// Runs `task`'s steps off the owner: whether it has a question, then its transforms on commits built from its input, which holds each kind's derived files over the change's input and the results accepted before it, each result judged by its layer's rules, then whether they settle it.
    pub(crate) fn step(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<Stepped, CarryError> {
        todo!()
    }
}

/// Runs `transforms` sequentially over `tree`, checking every written path against `grant`.
type TransformRun<'a> = Result<
    (Option<fair_project::Snapshot<'a>>, bool),
    (fair_layer::StepName, Vec<crate::LayerWords>),
>;

fn run_transforms<'a>(
    layer: &dyn fair_layer::engine::StageAt,
    stage: &Stage,
    tree: &fair_project::Snapshot<'a>,
    transforms: &[Box<dyn fair_layer::engine::StageTransform + '_>],
    step_facts: &fair_layer::TaskFacts<'_>,
    grant: &[RepoEntry],
) -> Result<TransformRun<'a>, CarryError> {
    todo!()
}

impl Carrying {
    /// Takes what a task's steps came to, read over the state as it stands: it settles, waits for a seat, has no question, or is stuck on what its steps broke.
    pub(crate) fn stepped(&mut self, stepped: Stepped, next: &mut crate::slot::Next) {
        todo!()
    }

    /// The moves that seat the tasks waiting for a seat within `room`, beside the reader while it is open; none unless the change's tasks run.
    pub(crate) fn schedule(&mut self, room: Room) -> Vec<Assignment> {
        todo!()
    }

    /// The tier `run` starts on before any named-model override: an escalated tier, a per-task
    /// tier, else the layer's `critic_tier` on critic audit tasks, else the layer's default `tier`.
    fn effective_tier(run: &TaskRun, stage: &Stage) -> Option<Tier> {
        todo!()
    }

    /// The model `task`, a task of the running change, runs on: the one the run or the project names for its layer, else its tier's.
    fn model_of(&self, task: TaskId) -> Option<Model> {
        todo!()
    }

    /// Room for one session that holds no seat and runs while no task does, such as the reader, within `room`.
    pub(crate) fn make_room(&mut self, room: Room) -> RoomMade {
        todo!()
    }

    /// Room for one session that holds no seat and may run beside busy seats, such as a reviewer, within `room`.
    pub(crate) fn make_room_beside(&mut self, room: Room) -> RoomMade {
        todo!()
    }

    /// What the session of `seat` needs to take `task` from the commit its run names: its tools and model; none unless the change has such a task.
    pub(crate) fn start_of(&self, task: TaskId, seat: SeatId) -> Option<TaskStart> {
        todo!()
    }

    /// The next model tier `task` may escalate to on hitting [`TASK_SEND_BACKS`]: `None` when it has already escalated [`MODEL_ESCALATIONS`] times, runs on a pinned named model, or is at the strongest tier.
    fn next_escalation_tier(&self, task: TaskId) -> Option<Tier> {
        todo!()
    }

    /// The seat the schedule named for `task`, a task that needs a seat, takes it in the same move: what its session needs.
    pub(crate) fn seated(&mut self, task: TaskId, seat: SeatId) -> TaskStart {
        todo!()
    }

    /// The change's part of `task`'s brief, read off the owner: the edits, intents, open rows and findings it carries, the batch it decides, and its layer's brief.
    ///
    /// # Errors
    /// The project or the layer fails.
    pub fn brief(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<BriefText, CarryError> {
        todo!()
    }
}

impl StateRead<'_> {
    /// Reads the first report on `task` that waits in the state, off the owner: the row's place named against the task's design, the hold whose node it names, the rows the task's brief lists for a close, and for a row that asks an edit of an output, the unit it wakes with what each waiting task's units give and need; a refusal goes back to the worker.
    pub(crate) fn read_report(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<Result<ReportRead, ReportRefused>, CarryError> {
        todo!()
    }
}

/// Computes `finding_growth` for a `CONCRETE_EDIT_NEEDED` or `UNSATISFIABLE` worker report,
/// omitting same-deliverable unowned sibling paths on forward-carry `CONCRETE_EDIT_NEEDED` reports
/// so `judge` negotiates them as park-and-wake blocks (ordering the owner BEFORE the requester).
#[expect(
    clippy::too_many_arguments,
    reason = "reads task context and revision already opened by read_report"
)]
fn report_finding_growth(
    engine: &Engine,
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    context: &Context,
    tree: &fair_project::Snapshot<'_>,
    at: &Revision<'_>,
    task: TaskId,
    run: &TaskRun,
    row: &Row,
) -> Result<Growth, CarryError> {
    todo!()
}

/// Maximum bytes of an individual file diff inlined in a worker brief.
const MAX_PATCH_BYTES: usize = 4_000;
/// Maximum total bytes of file diffs inlined across all edited files in a single worker brief.
const MAX_TOTAL_PATCH_BYTES: usize = 16_000;
/// Maximum hunk header lines included when summarizing an oversized file diff.
const MAX_HUNK_HEADERS: usize = 15;
/// Maximum moved tie rows listed inline in a worker brief.
const MAX_TIES_LINES: usize = 40;
/// Maximum open rows listed inline per group in a worker brief.
const MAX_LISTED_ROWS: usize = 40;

/// Renders `patch` inline when it fits within `MAX_PATCH_BYTES` and `*budget`, or summarizes it by added/removed line counts and hunk headers so large refactors do not overflow MCP tool output limits.
fn bounded_patch(patch: &str, budget: &mut usize) -> String {
    todo!()
}

/// Appends hand-edited file notices and bounded diffs to `part`.
fn append_edit_patches(
    mut part: fair_base::CitedText<fair_lang::FindingCites>,
    edits: &[fair_layer::HandEdit<'_>],
    patches: &BTreeMap<RepoPath, fair_project::DiffText>,
) -> fair_base::CitedText<fair_lang::FindingCites> {
    todo!()
}

/// Truncates multi-line text to `max_lines`, appending a count of omitted lines.
fn bounded_lines(text: &str, max_lines: usize, label: &str) -> String {
    todo!()
}

/// Adds to `brief` the open rows `rows` on a task's work that `head` says who closes, one per line, each by its id with what it says and the edit it suggests where it has one, then `then`; nothing for no rows.
fn list_rows(brief: &mut BriefText, (head, then): (&str, &str), rows: &[&Row]) {
    todo!()
}

/// The row a worker's report of `kind` at `place`, saying `text` and suggesting `suggested`, opens over `tree`: an `unchanged` answer on a node keeps the node's fold it was given at, which a person's agreement stamps at, and any other report keeps its kind and a record of its place, which its land takes again of the tree it lands ([`fair_propagate::Row::landed_at`]).
fn reported(
    tree: &fair_project::Snapshot<'_>,
    place: fair_layer::RowAt,
    kind: fair_base::ReportKind,
    (text, suggested): (
        fair_base::SentWords,
        fair_base::CitedText<fair_lang::FindingCites>,
    ),
) -> Result<fair_propagate::Row, CarryError> {
    todo!()
}

/// What a disagreement report on a node comes to when the node is placed in files no item realizes it in.
enum PlacedReport {
    /// It is not so placed, or nothing that takes findings writes those files: the row opens.
    Opens,
    /// The tasks that write those files carry the node: no row opens.
    Wakes(Growth),
    /// The reporting task writes those files itself.
    Refused(ReportRefused),
}

/// What the report on `node` from `task` comes to, over `at`, the revision of `tree`: the files of each unit that reads the node and whose layer finds the node unrealized there ([`StageAt::unrealized`]).
fn placed_report(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    at: &Revision<'_>,
    tree: &fair_project::Snapshot<'_>,
    task: TaskId,
    node: NodeKey,
) -> Result<PlacedReport, CarryError> {
    todo!()
}

impl Carrying {
    /// The first report on `task` that waits in the state is taken, read over the state as it stands: the row waits for the change's end, its wake joins the plan in order, or the close waits for the land; or, as `read` gives none, it was refused.
    pub(crate) fn report_taken(
        &mut self,
        task: TaskId,
        read: Option<ReportRead>,
    ) -> Option<ReportTaken> {
        todo!()
    }

    /// The running change's plan takes `growth`, each new task a part of its own that waits: the tasks woken. It moves the tasks it joins, adds or makes wait, and the plan's tiles and reads, which the slot holds and saves none of.
    fn grow(&mut self, growth: Growth) -> Vec<TaskId> {
        todo!()
    }
}

/// Formats a cycle diagnostic naming every task in `cycle`.
fn cycle_stuck_words(cycle: &[TaskId]) -> crate::LayerWords {
    todo!()
}

/// Formats a cycle note for a `SentBack` refusal when a cyclic sibling seam can still wake after
/// the submitting task fixes its own errors and lands first.
fn deferred_cycle_send_back_words(cycle: &[TaskId]) -> crate::LayerWords {
    todo!()
}

/// Whether `tile` may be woken by a finding once more: its tasks a finding woke, accepted or
/// open, are fewer than `UPSTREAM_BLOCKS`.
fn takes_found(tasks: &Tasks, tile: &TileKey) -> bool {
    todo!()
}

/// Queues post-accept `Found` wakes for downstream sibling tiles when `upstream_growth` hit a
/// dependency cycle on `other_paths`, every failing path resolves to a sibling tile below the
/// `UPSTREAM_BLOCKS` wake cap, and records `unowned` diagnostics for the woken tiles.
fn defer_cyclic_unowned_siblings(
    slot: &crate::change::InSlot<'_>,
    task: TaskId,
    other_paths: &[RepoPath],
    unowned: &[crate::LayerWords],
    grows: &mut fair_schedule::Grows,
    woke_notes: &mut Vec<(TileKey, crate::LayerWords)>,
) -> bool {
    todo!()
}

/// Builds a `JudgeOut::Verdict` with `Verdict::Stuck { refused }`.
fn stuck_verdict(task: TaskId, refused: Vec<crate::LayerWords>) -> JudgeOut {
    todo!()
}

/// Sibling seam request whose pre-accept wake would form a dependency cycle because the cited
/// sibling structurally depends on the submitting task.
struct DeferredSeamCycle {
    target_paths: Vec<RepoPath>,
    cycle_refused: Vec<crate::LayerWords>,
    send_back_refused: Vec<crate::LayerWords>,
    pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
}

/// Outcome of checking `run.rows` for same-deliverable sibling `CONCRETE_EDIT_NEEDED` findings.
enum SeamCheck {
    /// Immediate pre-accept decision: park & wake owner (`Blocked`), or `Verdict::Stuck` when
    /// `UPSTREAM_BLOCKS` is exceeded.
    Stop(JudgeOut),
    /// Waking the cited sibling before `task` would close a dependency cycle. `judge` checks the
    /// built result: an empty non-consolidator result sticks immediately on `cycle_refused`, a
    /// failing worker result sends back with `send_back_refused` prepended (while a failing
    /// workerless result sticks on `cycle_refused`), and a passing result (including an empty
    /// consolidator result) lands first and wakes `target_paths` afterward.
    DeferredCycle(DeferredSeamCycle),
    /// Every cited sibling owner already waits on `task`, so a passing result holds and records
    /// `pending_seam_rows`, pure sibling seam rows to clear once those waiting owners accept, while
    /// a refused one parks as `ahead` says: behind the cited units, woken as tasks of the owners'
    /// tiles that run ahead of it with the asks in their briefs.
    WaitingOwners {
        pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
        ahead: Option<Box<BlockedUpstream>>,
    },
}

/// Formats a cross-tile seam note handed to a parked sibling's owner in `blocked_note`.
fn format_seam_note(task: TaskId, sibling_paths: &[RepoPath], row: &Row) -> crate::LayerWords {
    todo!()
}

/// One `CONCRETE_EDIT_NEEDED` row that cited unowned sibling paths, with its resolved sibling
/// targets and formatted seam note.
struct SiblingSeamRow {
    row: Row,
    sibling_paths: Vec<RepoPath>,
    note: crate::LayerWords,
}

/// Collected sibling seam targets, per-row metadata, and pure-seam tracking rows for a task's
/// reported rows.
struct SiblingSeams {
    target_paths: Vec<RepoPath>,
    rows: Vec<SiblingSeamRow>,
    pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
}

/// Scans `rows` for `CONCRETE_EDIT_NEEDED` findings citing unowned sibling paths.
fn collect_sibling_seams(
    slot: &crate::change::InSlot<'_>,
    context: &Context<'_>,
    input_at: &Revision<'_>,
    task: TaskId,
    grant: &[RepoEntry],
    rows: &[Row],
) -> Result<SiblingSeams, CarryError> {
    todo!()
}

/// Extends `pending_seam_rows` at accept time with pure intra-change `CONCRETE_EDIT_NEEDED` rows
/// whose cited paths are all written by unstarted follow-up tasks in this change (waiting tasks
/// or tasks woken / born in accept-time `growth`, such as cross-stage same-deliverable tasks,
/// `skeleton` -> `bodies`, or downstream cross-kind `adapters`), leaving rows already tracked by
/// `sibling_seam_block` untouched.
fn collect_followup_seam_rows(
    slot: &crate::change::InSlot<'_>,
    context: &Context<'_>,
    input_at: &Revision<'_>,
    task: TaskId,
    grant: &[RepoEntry],
    growth: &Growth,
    pending_seam_rows: &mut BTreeMap<RowId, BTreeSet<RepoPath>>,
) -> Result<(), CarryError> {
    todo!()
}

/// Consumed rows and note deliveries partitioned out of blocking sibling seam rows.
struct RoutedBlockingSeams {
    consumed_rows: Vec<Row>,
    seam_notes: Vec<crate::LayerWords>,
    dep_tile_notes: Vec<(TileKey, crate::LayerWords)>,
    extra_notes: Vec<(TaskId, crate::LayerWords)>,
}

/// Routes sibling seam rows touching `grew_tiles` into consumed rows, per-dep tile notes, and
/// direct `extra_notes` for any waiting sibling tiles co-cited by the same consumed row.
fn route_blocking_seam_rows(
    plan: &fair_schedule::Plan,
    tasks: &Tasks,
    task: TaskId,
    grew_tiles: Vec<TileKey>,
    seam_rows: Vec<SiblingSeamRow>,
) -> RoutedBlockingSeams {
    todo!()
}

/// `task` parked behind the tasks `growth` wakes on `grew_tiles` and the open `existing_deps`, for the asks of `seam_rows`: each row whose owner it waits on is consumed, its note given to that owner.
fn blocked_behind(
    plan: &Plan,
    tasks: &Tasks,
    task: TaskId,
    (growth, grew_tiles, existing_deps): (Growth, Vec<TileKey>, Vec<TaskId>),
    seam_rows: Vec<SiblingSeamRow>,
) -> BlockedUpstream {
    todo!()
}

/// Where a refused result of `task` goes while every owner of `target_paths`, which `seam_rows` ask edits of, waits on it, over `at`: the result fails without the edits, so the owners cannot take them after it, and `task` parks behind the cited units, woken as tasks of the owners' tiles that run ahead of it with the asks in their briefs. None when nothing can run ahead of it.
fn owners_ahead(
    slot: &crate::change::InSlot<'_>,
    at: &Revision<'_>,
    target_paths: &[RepoPath],
    task: TaskId,
    seam_rows: Vec<SiblingSeamRow>,
) -> Result<Option<Box<BlockedUpstream>>, CarryError> {
    todo!()
}

/// Inspects `run.rows` for `ReportKind::CONCRETE_EDIT_NEEDED` findings targeting unowned sibling
/// files inside the same deliverable (crate). When present, returns `SeamCheck::Stop(Blocked)` to
/// park `task` with its worker's edits kept, and wake the owning sibling tile (including an
/// already-settled one), `Verdict::Stuck` if `UPSTREAM_BLOCKS` is exceeded,
/// `SeamCheck::DeferredCycle` if waking the sibling before `task` would close a dependency cycle,
/// or `SeamCheck::WaitingOwners` when every cited owner already waits on `task`.
fn sibling_seam_block(
    engine: &Engine,
    context: &Context<'_>,
    accepted: &fair_project::Snapshot<'_>,
    slot: &crate::change::InSlot<'_>,
    input_at: &Revision<'_>,
    task: TaskId,
    grant: &[RepoEntry],
) -> Result<Option<SeamCheck>, CarryError> {
    todo!()
}

/// What a worker wrote in `diff` that `grant` covers, but the tables no worker writes.
fn granted_edits(diff: &Diff, grant: &[fair_base::RepoEntry]) -> Diff {
    todo!()
}

impl StateRead<'_> {
    /// Judges the result of `task` that waits in the state off the owner, its worker's handed workspace or what its transforms settled: merged with what the change accepted since it started, with each kind's derived files written over the merged tree, settled by its layer, granted, validated, its holds tested by direction but those a lift answered while the change ran, its stated rows written by its layer's `stated`, the results of its deliverable's checks on its tree read from the task's own record, owing those it holds none of, and what it wakes read, with each layer's work over the merged files and what each waiting task's units give and need.
    #[expect(
        clippy::too_many_lines,
        reason = "a result is judged in the one order its contract states, step after step"
    )]
    pub(crate) fn judge(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<JudgeOut, CarryError> {
        todo!()
    }
}

impl Carrying {
    /// The tell that sent back the last result the task `seat` holds handed back, while the task is back with its worker and not handed back again; none otherwise.
    #[must_use]
    pub fn sent_back(&self, seat: SeatId) -> Option<crate::Tell> {
        todo!()
    }

    /// Rows to open, which wait for a rows commit.
    pub(crate) fn owe_rows(&mut self, notes: Vec<crate::waiting::RowNote>) {
        todo!()
    }

    /// Open rows to close, each with why, which wait for a rows commit.
    pub(crate) fn owe_closes(&mut self, closes: Vec<(RowId, fair_base::SentWords)>) {
        todo!()
    }

    /// Takes the judged result of `task`, read over the state as it stands, which takes the result that waited: it holds and joins the change, it goes back to its worker, who works on, it is stuck, or holds hold it. Gives the seat whose worker hears the verdict and what to raise.
    pub(crate) fn accept(&mut self, judged: Judged, next: &mut crate::slot::Next) -> Accepted {
        todo!()
    }

    /// Commits a `Verdict::Holds` judgement into state, settles pending seam rows, applies growth
    /// and audit transitions, and returns any notices woken by the result.
    fn accept_holds(&mut self, task: TaskId, judged: Judged) -> Vec<Notice> {
        todo!()
    }

    /// Appends deferred unowned-check diagnostics onto newly woken downstream sibling tasks.
    fn deliver_woke_notes(&mut self, woke: &[TaskId], woke_notes: &[(TileKey, crate::LayerWords)]) {
        todo!()
    }

    /// Removes paths covered by `accept_writes` (owned unit outputs excluding `extra_grants`) from
    /// other accepted tasks' pending seam rows when the row already existed before `acceptor` was
    /// seated (`acceptor_briefed`), deleting each row once every addressed target path has
    /// accepted. A `runs_docs` (comments) stage never settles pending code seam rows reported by a
    /// non-doc stage.
    fn settle_pending_seam_rows(
        &mut self,
        acceptor: TaskId,
        accept_writes: &[RepoEntry],
        acceptor_runs_docs: bool,
        acceptor_briefed: &BTreeSet<(TaskId, RowId)>,
    ) {
        todo!()
    }

    /// Marks `stage_key` as `AuditProgress::Done` when no non-back open or deciding task blocks
    /// its audit (or its cycle cap is reached), otherwise re-opens it for a fresh audit cycle once
    /// the newly grown tasks finish.
    fn finish_or_reopen_stage_audit(&mut self, stage_key: StageKey) {
        todo!()
    }

    /// Applies the post-carry adversarial audit transition decided by an accepted task's judgement.
    fn apply_audit_outcome(&mut self, task: TaskId, audit: AuditOutcome) {
        todo!()
    }

    /// Stages in `AuditProgress::Consolidating` whose consolidators have closed and whose
    /// [`fair_layer::AuditPolicy`] does not run another critic round after this pass.
    fn consolidations_finished_without_verify(&self) -> Vec<StageKey> {
        todo!()
    }

    /// Advances post-carry adversarial audits for eligible stages whose tasks (and earlier-rank
    /// stages of the same deliverable and kind) are all closed and not waiting on a decision:
    /// finishes (or re-opens on post-audit wakes) stages whose final consolidator pass skips
    /// verification, and spawns the next read-only critic round for every other ready stage,
    /// without waiting for unrelated open or waiting downstream stages.
    pub(crate) fn advance_audit(&mut self) {
        todo!()
    }

    /// Parks `task` back in waiting behind grown/existing upstream or sibling tiles with its
    /// worker's edits kept, which its next steps bring over what landed, attaching `refused` to
    /// each owning tile's `blocked_note`, and adding wait edges after checking for cycles. Returns
    /// `(seat, hand_back, cycle_stuck_words)` where `Some(words)` means a post-grow cycle was
    /// detected and `task` was escalated to `Stuck` instead of deadlocking.
    pub(crate) fn block_on_upstream(
        &mut self,
        blocked: BlockedUpstream,
        next: &mut crate::slot::Next,
    ) -> (Option<SeatId>, Option<HandBack>, Option<crate::LayerWords>) {
        todo!()
    }

    /// A worker handed back `task`'s workspace, which waits in the task's part until a judge's readout takes it. Refused unless the change's tasks run and the task works.
    pub(crate) fn hand(
        &mut self,
        task: TaskId,
        handed: Handed,
    ) -> Result<HandBack, Refused<Handed>> {
        todo!()
    }

    /// A worker reported on `task`, which waits in the task's part until a report's readout takes it. Refused unless the change's tasks run and the task's worker holds it.
    pub(crate) fn note_report(
        &mut self,
        task: TaskId,
        report: Report<RowId>,
    ) -> Result<(), Refused<Report<RowId>>> {
        todo!()
    }

    /// Whether a read of `task` that failed is asked again: its first failure on the machine's fault since its result changed, recorded on its run so a second sticks it.
    pub(crate) fn retries_read(&mut self, task: TaskId, files_at_fault: bool) -> bool {
        todo!()
    }

    /// Marks `task` stuck on `on`, a failure a person decides, and frees the seat that held it; whether it stuck, which a task absent, closed or stuck already does not.
    pub(crate) fn stick(
        &mut self,
        task: TaskId,
        on: crate::StuckOn,
        next: &mut crate::slot::Next,
    ) -> bool {
        todo!()
    }

    /// Runs a stuck `task` again with `model` in place of its own when given. Refused unless the change's tasks run and the task is stuck.
    pub(crate) fn retry(
        &mut self,
        task: TaskId,
        from: RetryFrom,
        model: Option<fair_base::ModelName>,
    ) -> Result<(), StateFound> {
        todo!()
    }

    /// Whether `decided` retries a task stuck on a reason only a person decides.
    pub(crate) fn retries_for_person(&self, decided: &crate::Decided) -> bool {
        todo!()
    }
}

/// What happens to a task whose seat closed: it sticks on a reason its session never ran for, it sticks as its session ended with why, or it relaunches on a fresh seat (`by` none for the host, some for a person) after its session closed with why, or after no session ran on it when not `ran`.
pub(crate) enum SeatClose {
    Stick(crate::StuckOn),
    Ended(Option<crate::LayerWords>),
    Relaunch {
        by: Option<fair_base::Speaker>,
        why: Option<crate::LayerWords>,
        ran: bool,
    },
}

impl Carrying {
    /// The session of `seat` is gone or retired, leaving its worktree's edits at `kept` when it held a task: the seat goes, and the task sticks or waits for a seat again from `kept`. A host relaunch advances the task's relaunch count; a person's relaunch resets it. A session that ran and made no submit of its own counts on the task's run of such sessions, and one that ends as the [`crate::slot::UNSUBMITTED_SESSIONS`]th sticks the task on them. A task whose result waits to be judged keeps it.
    pub(crate) fn seat_closed(
        &mut self,
        seat: SeatId,
        kept: Option<ReadCommit>,
        close: SeatClose,
        said: &mut crate::slot::Next,
    ) {
        todo!()
    }
}

/// Says that the task `task` of `change` got stuck: the one fact every method that sticks a task says as it applies it.
fn said_stuck(
    change: Option<crate::ChangeId>,
    task: TaskId,
    state: &TaskState,
    next: &mut crate::slot::Next,
) {
    todo!()
}

/// The rows of each file of `changed` the result of `task` writes over what another accepted task of the change in `slot` wrote there, the two tasks waiting on neither: the later result, `merged`, stands. The ids table is no such file, since the rows of both reach it.
fn overlaps(
    slot: InSlot<'_>,
    task: TaskId,
    accepted: &fair_project::Snapshot<'_>,
    merged: &fair_project::Snapshot<'_>,
    changed: ChangedFiles<'_>,
) -> Result<Vec<Row>, CarryError> {
    todo!()
}

/// The stage and units of `id`, a task of `change` among `tasks`, as a row names it: a task's id is the change's own.
fn task_named(change: &crate::change::Change<Plan>, tasks: &Tasks, id: TaskId) -> String {
    todo!()
}

/// The row of each of `met`, the rows the result of `task` wrote of links of the ties table a result accepted since its base also wrote, which the earlier result's word keeps.
fn rows_overlap(slot: InSlot<'_>, task: TaskId, met: &TiesEdit) -> Vec<Row> {
    todo!()
}

/// The work over `at` of each stage of `works`, a plan's, that a row of `rows`, the rows a result wrote and removed, wakes: either by [`RowUse::Wakes`] (the stage reads the role and does not write or judge it), or for a strictly downstream non-judging reader of the same deliverable and kind when `writer` is given (allowing a downstream layer such as `skeleton` to refine `places` rows without breaking upstream `module_map` -> `skeleton` wakes or creating a reverse cycle), or any reading stage on restore (`writer.is_none()`).
pub(crate) fn waking_works(
    at: &Revision<'_>,
    works: &Works,
    rows: &TiesEdit,
    writer: Option<&Stage>,
) -> Result<Works, CarryError> {
    todo!()
}

/// Re-evaluates stages whose deliverable covers a path written by `task` (including
/// cross-deliverable mutations into another deliverable's folder) or had tie rows moved in
/// `rows_moved`, excluding `stage` itself and same-(deliverable, kind) stages at rank `<= stage`,
/// and wakes any non-held units whose `stale_on` inputs changed (or newly appeared).
#[expect(
    clippy::too_many_arguments,
    reason = "re-evaluates downstream stage work from already-open judge state"
)]
fn add_downstream_input_wakes(
    plan: &Plan,
    tasks: &Tasks,
    merged_at: &Revision<'_>,
    stage: &Stage,
    task: TaskId,
    changed: ChangedFiles<'_>,
    rows_moved: &TiesEdit,
    grows: &mut Grows,
) -> Result<(), CarryError> {
    todo!()
}

/// The items a result added or changed, as its layer read them over the task's input.
type Shapes = Result<Vec<fair_layer::ShapeMoved>, CarryError>;

/// What one accepted result of a change reaches: the change in the slot, its task and stage, the project at the task's input and with the result merged, each with its stages, and the tip's code index.
struct Reach<'a> {
    slot: InSlot<'a>,
    task: TaskId,
    stage: &'a Stage,
    own_units: &'a [fair_layer::UnitKey],
    before: &'a Revision<'a>,
    after: &'a Revision<'a>,
    index: Option<&'a fair_layer::Index>,
}

impl Reach<'_> {
    /// What the result, which added or changed the items `shapes` and wrote and removed the rows `rows_moved` of the ties table, wakes, unless its layer wakes nothing or wakes nothing while the change's edits all stand, as `standing` says they do: the units sure to refer to an item whose shape it moved, each once in the change, and when it moved rows, the units those rows reach by the rows they read, by the one rule.
    fn woken(
        &self,
        shapes: &Shapes,
        rows_moved: &TiesEdit,
        standing: bool,
    ) -> Result<(Woken, Grows), CarryError> {
        todo!()
    }

    /// Whether every failing path in `other_paths` is an output of a downstream unit that this
    /// result's moved signatures will wake once accepted, so accepting this task first unblocks
    /// those callers instead of deadlocking them against the pre-change signature.
    fn shapes_wake_all(
        &self,
        shapes: &Shapes,
        standing: bool,
        other_paths: &[RepoPath],
    ) -> Result<bool, CarryError> {
        todo!()
    }

    /// The units sure to refer to an item whose shape the result moved and no earlier result of the change moved, each woken once in the change.
    fn shapes(
        &self,
        shapes: &Shapes,
        woken: &mut Woken,
        grows: &mut Grows,
    ) -> Result<(), CarryError> {
        todo!()
    }

    /// The works `rows`, the rows the result wrote and removed, wake by the one wake rule, read again over the merged result, which the accept moves the plan to, and the units of them that gained a part the change carries.
    fn rows(
        &self,
        layer: &LayerInUse,
        rows: &TiesEdit,
        grows: &mut Grows,
    ) -> Result<(), CarryError> {
        todo!()
    }
}

/// The place a worker or a reviewer named, read against the design and the files at `at`: none for neither, a node by the language's one rule, or a file's path: words that are no node's name, or a file `at` holds; a folder's path is refused.
pub(crate) fn name_place(
    at: &fair_project::ProjectAt<'_>,
    place: Option<&fair_project::NamedPlace>,
    kind: fair_base::ReportKind,
    targets: &[RepoPath],
) -> Result<Result<fair_layer::RowAt, ReportRefused>, CarryError> {
    todo!()
}

/// Collects all failing design-check findings (errors and warnings) emitted by `revision`'s
/// project check and every stage covering a deliverable in `deliverables`.
fn deliverable_design_findings(
    revision: &Revision<'_>,
    deliverables: &BTreeSet<NodeKey>,
) -> Result<Vec<fair_lang::Finding>, CarryError> {
    todo!()
}

/// Checks a consolidator's `merged` snapshot against `accepted` for newly introduced failing
/// design-check findings across `deliverable` and any deliverable covering `touched`,
/// ignoring unrelated crates and pre-existing findings the consolidator cannot edit (even when
/// tie edits shift their line numbers in shared files such as `meta/ties.tsv`).
fn consolidated_design_regressions<'p>(
    engine: &Engine,
    found: &fair_layer::Found,
    accepted: &fair_project::Snapshot<'_>,
    merged: &fair_project::Snapshot<'_>,
    deliverable: NodeKey,
    touched: impl IntoIterator<Item = &'p RepoPath>,
) -> Result<Option<String>, CarryError> {
    todo!()
}

/// Quote the original file and the worker's account separately from the engine's instructions.
fn append_discovery(
    brief: &mut BriefText,
    repository: &Repository,
    found: &Discovery,
) -> Result<(), CarryError> {
    todo!()
}

/// Appends rerun notes, downstream-blocked diagnostics, and edit intents onto `brief`.
fn append_brief_notes(
    brief: &mut BriefText,
    note: Option<&crate::RunNote>,
    blocked_note: &[crate::LayerWords],
    intents: &[&fair_base::SentWords],
) {
    todo!()
}

/// Appends a concise line listing the `check` tool names available to `task` (compile, targeted
/// tests, verify overlay, direct downstream consumer checks, and declared checks).
#[expect(
    clippy::too_many_arguments,
    reason = "reads task brief context across engine, change plan, revision, tree, and layer"
)]
fn append_worker_checks_brief(
    brief: &mut BriefText,
    engine: &Engine,
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    revision: &Revision<'_>,
    tree: &fair_project::Snapshot<'_>,
    task: TaskId,
    layer: &dyn StageAt,
    seen: &crate::input::TaskSeen<'_>,
    run: &TaskRun,
) {
    todo!()
}

/// Appends the compile-only deferred-check guidance when sibling or upstream tasks remain open.
fn append_deferred_compile_note(
    brief: &mut BriefText,
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    revision: &Revision<'_>,
    stage: &fair_layer::engine::Stage,
    task: TaskId,
    run: &TaskRun,
) {
    todo!()
}

/// An accepted task's tile, the paths its result wrote and the change's accepted commit it left.
type Unmet = (TileKey, Vec<RepoPath>, Option<ReadCommit>);

/// The accepted tasks of `stage` in `change` whose results wrote files and that `check`, a run,
/// never passed on, in the order they were accepted: results accepted while their deliverable's
/// checks waited on another task of the stage.
fn unmet_runs(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    stage: &fair_layer::engine::Stage,
    check: &fair_run::CheckId,
) -> Vec<Unmet> {
    todo!()
}

/// Reports `(defer_deliverable_checks, same_stage_defers, upstream_open)` for `judge` and
/// `append_worker_checks_brief`.
///
/// Non-consolidator tasks defer deliverable checks while another same-stage or upstream task for
/// the same deliverable is open. Consolidators defer while a non-audit same-stage or upstream task
/// is open. Carry and consolidator tasks ignore open `Direction::Back` tasks (matching the audit
/// barrier), while `Direction::Back` tasks still defer for later serialized `Direction::Back` tasks.
fn compile_checks_deferred(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    at: &Revision<'_>,
    stage: &fair_layer::engine::Stage,
    task: TaskId,
    is_consolidate: bool,
) -> (bool, bool, bool) {
    todo!()
}

/// Appends built-in Cargo check shorthands for a worker brief.
fn push_cargo_check_entries(
    tree: &fair_project::Snapshot<'_>,
    cargo_dir: Option<&fair_base::RepoDir>,
    runs_compile_only: bool,
    runs_docs: bool,
    entries: &mut Vec<String>,
) {
    todo!()
}

/// Appends declared checks targeting `deliverable` to `entries`.
fn push_declared_check_names(
    deliverables: &fair_lang::Deliverables,
    deliverable: NodeKey,
    entries: &mut Vec<String>,
) {
    todo!()
}

impl TaskRun {
    fn check_draft(
        &self,
        layer: &dyn StageAt,
        seen: &crate::input::TaskSeen<'_>,
        working: &fair_project::Snapshot<'_>,
        grant: &[RepoEntry],
        mut edit: crate::toolbox::Ties,
        report: &mut Vec<String>,
    ) -> Result<Result<fair_project::StatedTies, String>, CarryError> {
        todo!()
    }

    // Use the same path resolution and owner candidates as the scheduler. A
    // downstream owner must not be presented as someone this task can wait for.
    fn pending_edits(
        &self,
        slot: &InSlot<'_>,
        task: TaskId,
        input: &Revision<'_>,
        report: &mut Vec<String>,
    ) -> Result<(), CarryError> {
        todo!()
    }

    fn pending_work(&self, seen: &crate::input::TaskSeen<'_>, report: &mut Vec<String>) {
        todo!()
    }

    // Reuse the layer's acceptance transaction, but keep all files and links in
    // memory. The final judge still merges, runs programs and checks the result.
    fn preflight(
        &self,
        engine: &Engine,
        layer: &dyn StageAt,
        seen: &crate::input::TaskSeen<'_>,
        input: &fair_project::Snapshot<'_>,
        working: fair_project::Snapshot<'_>,
        draft: &fair_project::StatedTies,
    ) -> Result<Result<String, String>, CarryError> {
        todo!()
    }
}

/// Saved work a person would lose by starting a stuck task over.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recovery {
    /// The affected task.
    pub task: TaskId,
    /// Files written or removed since the task's own steps.
    pub changed_files: usize,
    /// Links staged for addition.
    pub pending_additions: usize,
    /// Links staged for removal.
    pub pending_removals: usize,
    /// Confirmation for this exact saved work. Retry requires no confirmation.
    pub discard: String,
}

impl Carrying {
    /// Confirmation for discarding the task's saved work. It changes when the input,
    /// saved edits or draft changes and is never issued for an active task.
    #[must_use]
    pub fn discard_token(&self, task: TaskId) -> Option<String> {
        todo!()
    }

    /// Show precisely what a destructive restart of this stuck task would discard.
    ///
    /// # Errors
    /// The saved trees or their difference could not be read.
    pub fn recovery(
        &self,
        repository: &Repository,
        task: TaskId,
    ) -> Result<Option<Recovery>, ProjectError> {
        todo!()
    }
}

#[cfg(test)]
mod brief_budget_tests {
    use super::{
        MAX_PATCH_BYTES, MAX_TIES_LINES, bounded_lines, bounded_patch, rust_source_has_todo_macro,
    };

    #[test]
    fn rust_source_has_todo_macro_ignores_comments_and_strings() {
        todo!()
    }

    #[test]
    fn bounded_patch_inlines_small_and_summarizes_oversized_diffs() {
        todo!()
    }

    #[test]
    fn bounded_lines_caps_excess_rows() {
        todo!()
    }

    struct AlwaysOkRunner;

    impl fair_os::Runner for AlwaysOkRunner {
        fn wait(&self, run: fair_os::Run) -> Result<fair_os::End, fair_os::OsError> {
            todo!()
        }

        fn detach(&self, _run: fair_os::Run) -> Result<(), fair_os::OsError> {
            todo!()
        }
    }

    fn handed_keeps_fixture() -> (
        fair_os::Scratch,
        fair_base::NodeKey,
        fair_run::CheckOn,
        fair_run::Checks,
    ) {
        todo!()
    }

    #[test]
    fn handed_keeps_retains_whole_doc_and_deferred_clippy_results() {
        todo!()
    }
}
