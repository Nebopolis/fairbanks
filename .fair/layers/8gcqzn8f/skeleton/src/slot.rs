//! The change slot's one machine, and the answer every move gives: what the
//! host does next. The slot is free, being read, running a change, holding
//! a dropped change's land, or waiting on a person over a conflicted land;
//! beside it the land machine holds the one land in flight of any kind.
//! Every public move takes values only, moves the state, and answers with
//! [`Next`]: the session effects, the reads off the owner, the land, the
//! settle's checks and the decisions a person makes, in the order the host
//! hands them out, and the facts the host words. A statement a session
//! makes, a worker's result or report and the reader's reading, waits in the
//! state until a read's readout takes it. The host keeps no machine of its
//! own: it does what each answer says, and status reads the slot.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{ModelName, NodeKey, ReadKind, RepoEntry, RepoPath, SaidFailure, Speaker};
use fair_lang::FindingCites;
use fair_layer::engine::StageKey;
use fair_project::{Given, OnLine, ReadCommit, Report, Repository, Unlanded, ViewCommit};
use fair_run::{CheckAsk, CheckOn, CheckResult};
use fair_schedule::{Assignment, Plan, Room, RoomMade, SavedPlan};
use serde::{Deserialize, Serialize};

use crate::aside::{ReviewAsk, ReviewRun, ReviewerId, Reviews, Supervising};
use crate::change::{Change, PhaseKind};
use crate::job::{BuildOf, Flight, JobCommit, LandAsk, LandRan, Unbuilt};
use crate::look::SlotRead;
use crate::state::StateFoundKind;
use crate::task::{NoticeKind, RetryFrom, Taken};
use crate::waiting::RowNote;
use crate::{
    CarryError, Carrying, ChangeId, Engine, FreshStart, Handed, NoChange, Notice, OverrideRead,
    Phase, ReaderStart, ReadingRefused, Refused, ReportRefused, Rerun, Row, RowId, SeatId,
    SlotReadout, StateFound, TaskId, TaskStart, TaskView, UnreadSpan, Verdict,
};

/// Where the job's change slot stands, saved in the state's one form, its change's plan in the form `P` takes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    rename_all = "snake_case",
    bound(serialize = "", deserialize = "P: Default")
)]
pub(crate) enum Slot<P> {
    /// No reader reads and no change holds the slot.
    Free,
    /// The reader reads the commits past the tip.
    Reading(ReadingSpan),
    /// A change's tasks run, or its land runs.
    Running(Box<Change<P>>),
    /// A change is dropped with every file its tasks wrote, and its land, which only holds the rows its workers reported, the `not carried` rows of a carry back and the carry record, and lands none of its workers' closes, waits to build and land.
    Dropped(Box<Change<P>>),
    /// A change's land met a person's edits of `paths`: a person builds it again or sets it aside; `dropped` when it was a dropped change's land.
    Conflicted {
        change: Box<Change<P>>,
        paths: Vec<RepoPath>,
        dropped: bool,
    },
}

/// How many times the host automatically relaunches a silent, ended, or unlaunched worker or reader before leaving its task stuck or dropping its reading for a person.
pub const HOST_RELAUNCHES: u32 = 2;

/// Whether the engine allows the host to relaunch a holder's session automatically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relaunch {
    /// The host may relaunch this holder's session (under [`HOST_RELAUNCHES`]).
    Allowed,
    /// The holder waits on a person's `Uncarried` decision: leave it to the person.
    WaitsOnPerson,
    /// The holder has reached [`HOST_RELAUNCHES`] or holds no active work: leave to a person.
    Exhausted,
}

/// A span being read: the tip it reads from, the span itself, which a restart reads again, whether its reader was opened, the reading it returned, which waits here until a read checks it, and how many times the host relaunched its reader.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ReadingSpan {
    pub(crate) from: ViewCommit,
    #[serde(skip)]
    pub(crate) span: Option<Box<UnreadSpan>>,
    #[serde(skip)]
    pub(crate) opened: bool,
    #[serde(skip)]
    pub(crate) given: Option<Box<Given<OnLine>>>,
    #[serde(skip)]
    pub(crate) relaunches: u32,
}

/// A slot starts free.
impl<P> Default for Slot<P> {
    fn default() -> Slot<P> {
        todo!()
    }
}

impl<P> Slot<P> {
    /// The change in the slot, in any state.
    pub(crate) fn change(&self) -> Option<&Change<P>> {
        todo!()
    }

    /// Why a change's tasks cannot move here, none while they run.
    pub(crate) fn stops_tasks(&self) -> Option<StateFound> {
        todo!()
    }

    /// The reading the reader returned, while it waits to be checked.
    pub(crate) fn given(&self) -> Option<&Given<OnLine>> {
        todo!()
    }

    /// Each commit it names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        todo!()
    }
}

impl Slot<SavedPlan> {
    /// The change in the slot, in any state, to fill in what a save held apart.
    pub(crate) fn change_mut(&mut self) -> Option<&mut Change<SavedPlan>> {
        todo!()
    }

    /// The slot a restart resumes, and the change it drops because git no longer holds its input, with the ask that change came from: a span being read is read again, and a change's plan is read again over its input, its `tasks`, its saved code `indexes`, and what it accepted, from where its edit began and what it accepted.
    pub(crate) fn restore(
        self,
        engine: &Engine,
        repository: &Repository,
        from: (&crate::reading::Editing, Option<&ReadCommit>),
        tasks: &crate::task::Tasks,
        indexes: &BTreeMap<fair_lang::KindName, &fair_layer::Index>,
        found: &fair_layer::Found,
    ) -> Result<(Slot<Plan>, Option<Lost>), CarryError> {
        todo!()
    }
}

/// A change a restart finds without its input, and the ask it came from, which is owed again.
pub(crate) type Lost = (ChangeId, crate::owed::DueAsk);

/// The look's own marks, saved with the state as one part: what it named, indexed and followed, and where the settle stands. What the look asks is the owed work's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LookWork {
    /// The stale outputs the look last named, which it names again only once they differ.
    pub(crate) stale_named: Vec<RepoEntry>,
    /// The outputs that owed work when the look last started a carry of them, which it carries again only once they differ, so work no carry can do waits on a person.
    #[serde(default)]
    pub(crate) owed_carried: Vec<RepoEntry>,
    /// The tip whose code the look last asked to index.
    pub(crate) indexed: Option<ViewCommit>,
    /// Where the settle stands.
    pub(crate) settle: Settling,
    /// The tip the job's changes since its last settle start from.
    #[serde(default)]
    pub(crate) since: Option<ViewCommit>,
    /// The outputs the look followed for departing from the design since the last settle.
    #[serde(default)]
    pub(crate) followed: BTreeSet<RepoPath>,
    /// The outputs a person's edit moved last that still depart after a follow, each with how, which a person decides.
    #[serde(default)]
    pub(crate) departs: BTreeMap<RepoPath, crate::LayerWords>,
    /// The open `unchanged:` rows at the tip the settle last read, as the rows that wait left them, each a worker's answer that its code carries a changed node as it stands, which a person decides.
    #[serde(default)]
    pub(crate) unchanged: Vec<Row>,
    /// The open rows at the tip the settle last read, as the rows that wait left them, whose place changed since they were reported, which one decision of a person's closes.
    #[serde(default)]
    pub(crate) outdated: Vec<Row>,
    /// A person's undo landed since the look last read a quiet tip, so the outputs it leaves owing wait on the person rather than a carry.
    #[serde(default)]
    pub(crate) undone: bool,
    /// The commits no reading took that a land was built over, from the tip it moved past to its base: the look reads them before any later commit, and the tip stays at the land.
    #[serde(default)]
    pub(crate) under: Option<UnderLand>,
    /// The commits the look last read under a running change, against what it writes.
    #[serde(default)]
    pub(crate) under_read: Option<UnderSeen>,
    /// The gaps a settle last said, which a settle says again only once they differ.
    #[serde(default)]
    pub(crate) gaps_named: Gaps,
}

/// The most lines of gaps a fact that says them shows.
const GAPS_SHOWN: usize = 10;

/// What nothing checks of a tree, as its design check and the runs a settle heard found it: each finding of gap severity as its line without its place, sorted, once each, so a gap whose line moved is the same gap, and one both state is one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Gaps(Vec<String>);

impl Gaps {
    /// The gaps among `findings`, the design check's, and those the judgements of the runs among `heard` stated.
    pub(crate) fn of(findings: &[fair_lang::Finding], heard: &[CheckResult]) -> Gaps {
        todo!()
    }

    /// How many.
    pub(crate) fn len(&self) -> usize {
        todo!()
    }

    /// Whether none holds.
    pub(crate) fn is_empty(&self) -> bool {
        todo!()
    }

    /// The lines a fact shows, up to its bound.
    pub(crate) fn shown(&self) -> &[String] {
        todo!()
    }

    /// How many lines the bound leaves out.
    pub(crate) fn left(&self) -> usize {
        todo!()
    }
}

/// The span of commits a land was built over: past the tip it moved, up to its base.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct UnderLand {
    pub(crate) from: ViewCommit,
    pub(crate) to: ViewCommit,
}

/// Commits read under a running change: from where up to which HEAD, what they changed of what it writes, and whether a person put them in its later briefs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct UnderSeen {
    pub(crate) change: ChangeId,
    pub(crate) from: ViewCommit,
    pub(crate) head: ViewCommit,
    pub(crate) commits: Vec<OnLine>,
    pub(crate) touched: Vec<RepoPath>,
    pub(crate) extended: bool,
}

/// Where the settle of the tip stands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Settling {
    /// The tip is not settled.
    #[default]
    Unsettled,
    /// The settle's checks of the tip run, keeping each heard result of its tree.
    Checking {
        tip: ViewCommit,
        on: CheckOn,
        /// The stages whose programs the tip's design runs, each owed a run beside the checks.
        #[serde(default)]
        runs: Vec<StageKey>,
        /// Deliverables with a `runs_docs` layer whose strict rustdoc and doctest checks run at settle.
        #[serde(default)]
        docs: Vec<NodeKey>,
        #[serde(default)]
        heard: Vec<CheckResult>,
    },
    /// The tip settled: its checks passed or failed with nothing new to fix; `owing` when major rows stand on nodes the job changed, which holds it unsettled until a commit moves the tip.
    Settled {
        at: ViewCommit,
        #[serde(default)]
        owing: bool,
    },
}

/// HEAD as the watcher read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    /// On the job branch, at this commit.
    On(ViewCommit),
    /// Off the job branch, so no commit of the job's own lands.
    Off,
}

impl Head {
    /// The commit HEAD stands at when it is on the job branch.
    #[must_use]
    pub fn commit(&self) -> Option<&ViewCommit> {
        todo!()
    }
}

/// What the host does next, as a move left the slot: actions in the order the host hands them out, and facts to word. With no action the host watches.
#[must_use]
#[derive(Debug, Default)]
pub struct Next {
    actions: Vec<Action>,
    said: Vec<Said>,
    settled: bool,
}

impl Next {
    /// The actions, in order.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn actions(&self) -> &[Action] {
        todo!()
    }

    /// The facts to word.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn said(&self) -> &[Said] {
        todo!()
    }

    /// Whether this move settled a tip (checks passed or failed with no further fix), so a host may compact its event log.
    #[must_use]
    pub fn settled(&self) -> bool {
        todo!()
    }

    /// The actions and the facts, to hand out.
    #[must_use]
    pub fn into_parts(self) -> (Vec<Action>, Vec<Said>) {
        todo!()
    }

    /// Adds `action`.
    pub(crate) fn act(&mut self, action: Action) {
        todo!()
    }

    /// Adds `said`.
    pub(crate) fn say(&mut self, said: Said) {
        todo!()
    }

    /// Marks that this move settled the tip.
    pub(crate) fn mark_settled(&mut self) {
        todo!()
    }
}

/// One thing the host does. Each case runs where its kind says.
#[derive(Debug)]
pub enum Action {
    /// A session effect, on its worktree's lane once the move is saved.
    Seat(SeatMove),
    /// A read off the owner, whose readout goes back to [`Move::took`].
    Read(SlotRead),
    /// A run of the land journal on the branch lane once the move is saved, which goes back to [`Move::landed`].
    Land(LandAsk),
    /// Checks in the check pool, each started, and each result given to [`Move::checked`] as it is heard, with what it is evidence for.
    Check(Checking),
    /// The commits read past the tip, with their messages: the host words them and makes each answer their trailers give to its events, as a person's call would.
    Answers(Unlanded),
    /// HEAD read on the branch lane, after what ran there, and given to [`Move::seen`]: the branch moved under a land, which waits on HEAD.
    Head,
}

/// What a session of the job does.
#[derive(Debug)]
pub enum SeatMove {
    /// A session on this seat starts this task, launched unless one is bound to the seat; or the reader's session starts.
    Open(Start),
    /// Wake the seat's idle session with the task.
    Give(TaskStart),
    /// Tell the holder's session something about its task.
    Tell {
        /// Whose session.
        to: TaskHolder,
        /// What.
        tell: Tell,
    },
    /// Retire the seat's idle session.
    Free(SeatId),
}

/// What a session starts with.
#[derive(Debug)]
pub enum Start {
    /// A task on its seat.
    Task(TaskStart),
    /// The reader of the span, which holds no seat.
    Reader(ReaderStart),
    /// A reviewer of a range, which holds no seat.
    Reviewer(ReviewRun),
    /// The job's supervisor, which holds no seat.
    Supervisor,
}

/// Who holds a task: a seat, or the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskHolder {
    /// A seat.
    Seat(SeatId),
    /// The reader.
    Reader,
}

/// What the host tells a session of its task: each outcome of what it handed back or reported reaches it here, once. The protocol carries it to the session's feed as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    /// The verdict on a result it handed back: it holds, with its advice; it goes back with what it lacks; it is stuck; or holds hold it.
    Judged {
        /// Which of the task's results the verdict judged.
        of: crate::HandBack,
        /// What it comes to.
        verdict: Verdict,
    },
    /// What its report came to.
    Reported(ReportOutcome),
    /// The reader's reading was refused, as this says; its task stays.
    Refused(ReadingRefused),
    /// A person let the edit it could not carry give way: it goes on with its task.
    GoOn,
    /// Its task ended.
    Ended(TaskEnded),
}

impl Tell {
    /// Whether its session acts on it, so its host wakes a session between turns to hear it: a result sent back or refused, a report or a reading refused, and an edit given way; not a result that holds, a row saved, or a task's end.
    #[must_use]
    pub fn wakes(&self) -> bool {
        todo!()
    }
}

/// What a worker's report came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportOutcome {
    /// The row it saved, which opens as the change lands.
    Opened(RowId),
    /// The row its brief lists closes as the change lands.
    Closes,
    /// It cannot be met while a person's edit stands: a person decides, and it waits.
    Waits,
    /// No row opens: the node is placed where nothing realizes it, and the tasks that write its file now carry it.
    Woke,
    /// It was refused, as this says.
    Refused(ReportRefused),
    /// The task's run ended before the report was taken.
    Gone,
}

/// Why a task is stuck, which a person decides and the state saves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StuckOn(pub(crate) StuckOnKind);

/// Each reason a task is stuck.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StuckOnKind {
    /// Its step broke its layer's rules, each in the layer's own words.
    Broke {
        /// The step.
        step: crate::StepName,
        /// Each rule broken.
        found: Vec<crate::LayerWords>,
    },
    /// Its result was refused, which cannot be met since no worker wrote it, in the words of each owner that refused it.
    Judged(Vec<crate::LayerWords>),
    /// Its worker's results were sent back too many times, so a person decides rather than the task looping; holds the last refusals.
    Repeats(Vec<crate::LayerWords>),
    /// A read of it failed, as the answer of that read said.
    Failed {
        /// The read.
        read: ReadKind,
        /// The read's failure.
        why: fair_base::SaidFailure<fair_lang::FindingCites>,
    },
    /// Its session ended on its task.
    Ended {
        /// Why, in its runtime's own words, when the runtime said.
        why: Option<crate::LayerWords>,
    },
    /// Its session could not launch or wake.
    Unlaunched {
        /// The launch's failure.
        why: fair_base::SaidFailure<fair_lang::FindingCites>,
    },
    /// [`UNSUBMITTED_SESSIONS`] sessions in a row closed on it with no submit of their own, on the same input, so a person decides rather than another session starting.
    Unsubmitted(Unsubmitted),
}

impl StuckOn {
    /// Whether only a person decides it, so it reaches no supervisor and a supervisor's retry is refused: a task whose sessions keep ending without a submit would only run again on the same input.
    pub(crate) fn person_decides(&self) -> bool {
        todo!()
    }
}

/// How many sessions in a row may close on a task with no submit of their own before it sticks for a person: its first and two relaunches.
pub(crate) const UNSUBMITTED_SESSIONS: usize = 3;

/// The sessions in a row that closed on a task with no submit of their own, and the refusals its last result was sent back with, which they did not get past.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Unsubmitted {
    pub(crate) sessions: Vec<UnsubmittedSession>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) refused: Vec<crate::LayerWords>,
}

impl Unsubmitted {
    /// Whether no session closed without a submit since the task's last hand-back.
    pub(crate) fn is_empty(&self) -> bool {
        todo!()
    }
}

/// One session that closed on its task with no submit of its own: why, in its runtime's or its host's words when they said, and each check its task recorded while it held it, with how the check ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct UnsubmittedSession {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) why: Option<crate::LayerWords>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) checks: Vec<(fair_run::CheckId, fair_base::CheckEnd)>,
}

/// Why a task ended under its session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskEnded {
    /// Its result was taken.
    Done,
    /// Its change was set aside.
    SetAside,
    /// Its change was dropped.
    Dropped,
    /// Its change ended before it closed, and what the change accepted lands.
    LandsAccepted,
    /// The job ended.
    Finished,
}

/// What a settle of the tree `on` stands for owes: its checks, the run of each of `runs`, and strict `doc` + `doctest` checks for each deliverable in `docs`.
pub(crate) fn settle_asks(on: &CheckOn, runs: &[StageKey], docs: &[NodeKey]) -> Vec<CheckAsk> {
    todo!()
}

/// Checks the host starts in its pool, with what their results are evidence for.
#[derive(Clone, Debug)]
pub struct Checking {
    evidence: CheckedFor,
    asks: Vec<CheckAsk>,
}

impl Checking {
    /// The settle of `tip` by `asks`, the design check's first.
    pub(crate) fn settle(tip: ViewCommit, asks: Vec<CheckAsk>) -> Checking {
        todo!()
    }

    /// Submit-time checks of `task` by `asks`.
    pub(crate) fn task(task: TaskId, asks: Vec<CheckAsk>) -> Checking {
        todo!()
    }

    /// The checks to start.
    #[must_use]
    pub fn asks(&self) -> &[CheckAsk] {
        todo!()
    }

    /// What each result is evidence for, which [`Move::checked`] takes with it.
    #[must_use]
    pub fn evidence(&self) -> &CheckedFor {
        todo!()
    }
}

/// What a check result is evidence for: a task, whose worker ran it or submitted the tree it ran on, or the settle of a tip. Only the engine makes a settle's; it never crosses the socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedFor(Evidence);

/// Each owner of a check result.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Evidence {
    /// Its worker asked.
    Worker(TaskId),
    /// The engine asked.
    Task(TaskId),
    Settle(ViewCommit),
}

impl CheckedFor {
    /// A check `task`'s worker ran on its workspace.
    #[must_use]
    pub fn task(task: TaskId) -> CheckedFor {
        todo!()
    }
}

/// What a person decides, as the slot's view gives each open one, derived each time from the state of the thing it is about; no one keeps a copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Variants)]
#[serde(rename_all = "snake_case")]
#[variants(tag = DecisionKind, derive(Serialize, Deserialize))]
pub enum Decision {
    /// A change's land met a person's edits of `paths`: build again or set aside.
    Conflict {
        /// The change.
        change: ChangeId,
        /// The paths in the way.
        paths: Vec<RepoPath>,
    },
    /// A task is stuck: retry, start over, land what its change accepted when `lands_accepted`, drop its change, or, when `reverts` names the edit's first commit, reverse the edit it carries.
    Stuck {
        /// The task's change.
        change: ChangeId,
        /// The task.
        task: TaskId,
        /// Why.
        on: StuckOn,
        /// The first commit of the edit under way, when its change carries one that a person may reverse.
        reverts: Option<OnLine>,
        /// Its change can land what it accepted.
        lands_accepted: bool,
    },
    /// A worker of a change that carries a person's edit found the edit cannot be met: let it give way, so the worker goes on, or reverse the edit.
    Uncarried {
        /// The task's change.
        change: ChangeId,
        /// The task.
        task: TaskId,
        /// The row the worker reported.
        row: Row,
        /// The person's commits of the edit.
        commits: Vec<OnLine>,
        /// Any departures the worker stated when handing back the task.
        #[serde(default)]
        departures: fair_project::Departures,
    },
    /// A cascade a person's edit's landed carry backs set off waits to begin: continue it, or reverse the edit.
    Blast {
        /// The design nodes its plan changes.
        nodes: Vec<fair_lang::NodeLabel>,
        /// The tasks it would run.
        tasks: Vec<TaskView>,
        /// The person's commits of the edit.
        commits: Vec<OnLine>,
        /// The carry backs that landed.
        backs: Vec<ReadCommit>,
    },
    /// An output a person's edit moved last still departs from the design after a follow: follow it again, so the design moves to the code, or reverse the edit.
    Departs {
        /// The output.
        path: RepoPath,
        /// How it departs, as its layer says.
        what: crate::LayerWords,
        /// The person's commits of the edit under way.
        commits: Vec<OnLine>,
    },
    /// A worker answered that its code carries a changed node as it stands, and the code's carry waits: agree, so the node's rows take their stamps, or refuse, so the code owes work again.
    Unchanged {
        /// The open `unchanged:` row, on the node, with the worker's why.
        row: Row,
    },
    /// Reported rows whose place a land changed since the report, so what they say may no longer hold: a person may close them together. The job does not wait on it.
    Outdated {
        /// The open rows, each with what it says.
        rows: Vec<Row>,
    },
}

impl Decision {
    /// Each choice it offers, as the value a person or the supervisor sends back in `decide`; a retry's model is the caller's to set.
    #[must_use]
    pub fn offers(&self) -> Vec<Decided> {
        todo!()
    }
}

/// A person's or the supervisor's choice on one of the slot's decisions, which names its subject by the thing's own id: a choice that acts on a change names the change, and one that acts on an edit names the edit's first commit, so a stale choice is refused. The protocol carries it as `decide`'s argument, read through serde's derive since each field's own parse checks its form; the move refuses it when the thing is no longer in that state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::FieldsSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Decided {
    /// Build the conflicted land of `change` again.
    Rebuild {
        /// The change.
        change: ChangeId,
    },
    /// Set `change` aside, with no land.
    SetAside {
        /// The change.
        change: ChangeId,
    },
    /// Try a stuck task again with its saved edits. With none, run its steps again.
    Retry {
        /// The task's change.
        change: ChangeId,
        /// The task.
        task: TaskId,
        /// The model.
        #[serde(default)]
        model: Option<ModelName>,
    },
    /// Discard the stuck task's saved edits and run its steps again. Only a person can do this.
    StartOver {
        /// Confirmation copied from the recovery section of show on this change.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        discard: Option<String>,
        /// The task's change.
        change: ChangeId,
        /// The task.
        task: TaskId,
        /// The model.
        #[serde(default)]
        model: Option<ModelName>,
    },
    /// Drop the running change `change` and discard every file its tasks wrote, accepted results included: its land only holds the rows its workers reported, the `not carried` rows of a carry back and the carry record, and lands none of its workers' closes.
    Drop {
        /// The change.
        change: ChangeId,
    },
    /// End the running change `change` and land the results its tasks accepted: its unfinished tasks stop, and their outputs stay owed, and the look carries them again. Only a cascade, run or fix with an accepted result can.
    LandAccepted {
        /// The change.
        change: ChangeId,
    },
    /// Reverse the edit under way whose first commit is `commit`, which ends it with what it owes.
    RevertEdit {
        /// The first commit of the edit.
        commit: OnLine,
    },
    /// Begin the cascade its blast decision holds, for the edit whose first commit is `commit`.
    Continue {
        /// The first commit of the edit.
        commit: OnLine,
    },
    /// Let the edit the task `task` of `change` could not carry give way, so its worker goes on.
    GoOn {
        /// The task's change.
        change: ChangeId,
        /// The task.
        task: TaskId,
    },
    /// Follow the departing output `path` again, so the next look carries it back.
    FollowAgain {
        /// The output.
        path: RepoPath,
    },
    /// Agree with the open `unchanged:` row `row` that its node's code carries it as it stands: the row closes and the node's rows take their stamps. Only a person makes this choice.
    Agree {
        /// The row's id as the decision shows it: its place and its cause, apart by a space.
        row: RowId,
        /// Why, closing the row.
        #[serde(default)]
        why: fair_base::SentWords,
    },
    /// Refuse the open `unchanged:` row `row`: the row closes, and the code of its node owes work again. Only a person makes this choice.
    Refuse {
        /// The row's id as the decision shows it: its place and its cause, apart by a space.
        row: RowId,
        /// Why, closing the row.
        #[serde(default)]
        why: fair_base::SentWords,
    },
    /// Close together the outdated rows `rows`, each a reported row whose place changed since the report. Only a person makes this choice.
    CloseOutdated {
        /// The rows' ids as the decision shows them, each its place and its cause apart by a space; each is still outdated.
        rows: Vec<RowId>,
        /// Why, closing each row.
        #[serde(default)]
        why: fair_base::SentWords,
    },
}

impl Decided {
    /// The change it acts on, none for a stop, an edit, a cascade or an output.
    #[must_use]
    pub fn change(&self) -> Option<ChangeId> {
        todo!()
    }

    /// The edit's first commit it acts on, none for a choice not on the edit under way.
    fn edit(&self) -> Option<&OnLine> {
        todo!()
    }

    /// Only a person can start a stuck task over or judge what a row says.
    fn made_by(&self, by: Speaker) -> bool {
        todo!()
    }
}

/// A reviewer's end, as its `reviewed` call states it: the open rows it closes, each with why.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewEnd {
    /// The rows it closes, each with why, as the reviewer sent it.
    pub closes: Vec<(RowId, fair_base::SentWords)>,
}

/// Work a call owes the job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owe {
    /// The revert of a landed change.
    Undo(ChangeId),
    /// A person's override, read by [`Carrying::overriding`].
    Override(OverrideRead),
    /// Rows to open, which wait for a rows commit.
    Rows(Vec<RowNote>),
    /// A pass.
    Pass,
    /// The commits under the running change that change nothing it writes go into its later briefs; they are read once it lands.
    Extend,
}

/// How a session ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    /// It ended on its task, leaving the edits its worktree holds at `kept`: the task sticks so a person decides through `Decision::Stuck`.
    Ended {
        /// Its worktree's standing files, committed.
        kept: Option<ReadCommit>,
        /// Why it ended, in its runtime's own words, when the runtime said.
        why: Option<crate::LayerWords>,
    },
    /// A person or the host relaunched a session: its task or reading takes a new session from `kept`, on `model` when named. `by` is `Some` when a person chose relaunch (resetting the host relaunch count) and `None` when the host relaunched automatically (counting against [`HOST_RELAUNCHES`]).
    Relaunched {
        /// Its worktree's standing files, committed.
        kept: Option<ReadCommit>,
        /// The model the rest of its change runs on, when a person named one.
        model: Option<ModelName>,
        /// Who chose relaunch, or `None` when the host relaunched automatically.
        by: Option<Speaker>,
        /// Why its session closed, in its runtime's or its host's words, when they said.
        why: Option<crate::LayerWords>,
        /// Whether a session ran on the task: not when its launch, or the wake that gave it the task, failed.
        ran: bool,
    },
    /// It could not launch or wake.
    Unlaunched {
        /// The launch's failure.
        why: fair_base::SaidFailure<fair_lang::FindingCites>,
    },
}

/// What an override came to, decided at its move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overrode {
    /// The commits read as it says whenever a look reaches them.
    ReadsSo,
    /// The reading under way was dropped, so the next look reads the commits again as it says.
    ReadingDropped,
    /// The change carrying the edit under way was set aside, so the next look carries it again as it says.
    SetAside(ChangeId),
    /// The landed edit of `commit` runs again, with the override as its direction.
    RunsAgain {
        /// The commit.
        commit: OnLine,
    },
    /// The landed edit of `commit` now stands, so nothing runs: an undo of each change that carried it, newest first, brings its lines back.
    Stands {
        /// The commit.
        commit: OnLine,
        /// The changes that carried it, newest first.
        undo: Vec<ChangeId>,
    },
}

/// What happened, said by the method that applied it as it applied it, with no copy of the state it changed: a fact names the thing and the cause this method recorded, never a view that gathers what several methods applied (a stop's parts, a blast's nodes and tasks, how an output departs now). The host records each as an event, and a reply reads the facts of its own move. A decision a fact opens is read from [`SlotView::decisions`], never from the fact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    /// What the engine tells beside a move.
    Notice(Notice),
    /// The task `task` of `change` got stuck on `on`, and a person decides what it does next.
    Stuck {
        /// The task's change.
        change: ChangeId,
        /// The task.
        task: TaskId,
        /// Why.
        on: StuckOn,
    },
    /// A worker of `change` that carries a person's edit found the edit cannot be met, on the task `task`.
    Uncarried {
        /// The task's change.
        change: ChangeId,
        /// The task.
        task: TaskId,
    },
    /// The output `path`, which a person's edit moved last, still departs from the design after a follow, and a person decides.
    Departs(RepoPath),
    /// The land of `change` conflicted with a person's edits, and the change waits on a person.
    Conflicted(ChangeId),
    /// The cascade a person's edit (starting at `commit`) set off waits on its blast decision.
    BlastAsked {
        /// The edit's first commit.
        commit: OnLine,
    },
    /// Rows opened, by a land or a worker's report.
    Opened(Vec<Row>),
    /// Rows closed by a land.
    Closed(Vec<Row>),
    /// A task's result was accepted into its change.
    Accepted(TaskId),
    /// A change began, with its tasks and the design nodes it carries.
    Began {
        /// The change.
        change: ChangeId,
        /// Its tasks.
        tasks: Vec<TaskView>,
        /// The design nodes it asks the outputs to carry.
        nodes: Vec<fair_lang::NodeLabel>,
    },
    /// A land moved the branch.
    Landed {
        /// What it landed.
        kind: JobCommit,
        /// The commit it landed as.
        at: ViewCommit,
        /// The change it landed, dropped or undid, for those kinds.
        change: Option<ChangeId>,
        /// Who asked the run it landed, for a change of a run.
        by: Option<Speaker>,
    },
    /// A build changed no file, so it closed at its begin with no land, and what it leaves stands.
    Unchanged(JobCommit),
    /// A build gave no commit.
    Unbuilt {
        /// What it was to land.
        kind: JobCommit,
        /// Why.
        why: Unbuilt,
    },
    /// Git refused a land over a person's edits, and nothing moved.
    Refused {
        /// What it was to land.
        kind: JobCommit,
        /// The paths git named.
        paths: Vec<RepoPath>,
        /// Git's refusal, as its kind and git's words.
        git: SaidFailure<FindingCites>,
    },
    /// A land did not move, and git could not bring the checkout back over a person's edits; it is read back at each look until they are out of the way.
    Unrestored {
        /// What it was to land.
        kind: JobCommit,
        /// The paths git named.
        paths: Vec<RepoPath>,
        /// Git's refusal, as its kind and git's words.
        git: SaidFailure<FindingCites>,
    },
    /// Git failed on the branch lane, and the journal could not be read back; the next look reads it again.
    LandFailed(SaidFailure<FindingCites>),
    /// The change was set aside.
    SetAside(ChangeId),
    /// Commits moved the job branch under the running change, changing `paths` of what it writes; with any, it is set aside.
    Moved {
        /// The change.
        change: ChangeId,
        /// The commits, oldest first.
        commits: Vec<OnLine>,
        /// What they changed of what it writes.
        paths: Vec<RepoPath>,
    },
    /// The commits under the change go into its later briefs.
    Extended {
        /// The change.
        change: ChangeId,
        /// The commits.
        commits: Vec<OnLine>,
    },
    /// The change was dropped.
    Dropped(ChangeId),
    /// A person ended the change, and what it accepted lands.
    LandsAccepted(ChangeId),
    /// A restart dropped the change, since git no longer holds its input.
    Lost(ChangeId),
    /// The reading under way was dropped, and the next look reads its commits again.
    ReadingDropped,
    /// An override came to this.
    Overridden(Overrode),
    /// The job ended at its tip, the change in the slot dropped with no land.
    Ended {
        /// The tip.
        tip: Option<ViewCommit>,
        /// The change dropped.
        dropped: Option<ChangeId>,
    },
    /// A plan gave no change, and why.
    Unplanned(NoChange),
    /// Outputs stale at a quiet tip.
    Stale(Vec<RepoEntry>),
    /// The job settled at this tip.
    Settled(ViewCommit),
    /// The gaps that hold at this tip, which fail nothing, differ from the ones last said.
    Gaps {
        /// The tip.
        at: ViewCommit,
        /// Each gap, none when none holds now.
        gaps: Gaps,
    },
    /// Checks failed at this tip, with nothing new to run again.
    ChecksFailed {
        /// The tip.
        at: ViewCommit,
        /// Each check's result that did not pass, as the settle heard it.
        failed: Vec<CheckResult>,
    },
    /// The tip does not settle: disagreement rows stand on nodes the job added or changed that no run it owes answers, which the person closes or answers by an edit.
    Owed {
        /// The tip.
        at: ViewCommit,
        /// Each row that stands.
        rows: Vec<crate::RowId>,
    },
    /// What a pass could not decide or write, in the pass layers' own words.
    PassSaid(Vec<crate::LayerWords>),
    /// The pass ended, with this many decisions still open.
    PassEnded(usize),
    /// The rows wait, since the rows file holds these lines, quoted, in no known form.
    RowsWait(Vec<crate::UnreadRow>),
    /// A read failed.
    Failed {
        /// Which.
        read: ReadKind,
        /// Why, as the error's kind and its words.
        error: SaidFailure<FindingCites>,
    },
}

/// Who a fact asks something of: the engine's judgement of the work, which the protocol's events turn into who hears it with no match of its own on the fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heed {
    /// It asks nothing: a record only.
    Record,
    /// A person reads it: it holds the job or keeps it stale with no cause a settle gives, it is a major row, it opened a decision on a person's own edit, which only a person makes, it stuck a task that only a person decides, or it is a settle or the gaps a settle found.
    Person,
    /// Whoever drives the job judges it, the job's supervisor too: a blast's radius, a stuck task, a land or a build that failed, or a settle at which a declared check failed, which a narrow run may fix.
    Driver,
}

impl Said {
    /// Who it asks something of.
    #[must_use]
    pub fn heed(&self) -> Heed {
        todo!()
    }

    /// Whether this fact reports a settle outcome (either settled or checks failed).
    #[must_use]
    pub fn is_settle(&self) -> bool {
        todo!()
    }

    /// Whether this fact reports failed settle checks.
    #[must_use]
    pub fn is_checks_failed(&self) -> bool {
        todo!()
    }

    /// Whether this fact reports a stuck task.
    #[must_use]
    pub fn is_stuck(&self) -> bool {
        todo!()
    }

    /// The change id and landed commit if this fact reports a landed change.
    #[must_use]
    pub fn landed_change(&self) -> Option<(ChangeId, &ViewCommit)> {
        todo!()
    }

    /// The change id if this fact reports that a change began.
    #[must_use]
    pub fn began_change(&self) -> Option<ChangeId> {
        todo!()
    }
}

impl Tell {
    /// Whether this tell notifies the holder that its task or reading ended: an end, or a result that holds or is held, whose accept frees the seat.
    #[must_use]
    pub fn is_ended(&self) -> bool {
        todo!()
    }
}

/// Where the job stands: the engine's one answer, which `status` and `step` both read, in the engine's order of what holds the job first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "stands", rename_all = "snake_case")]
pub enum JobStands {
    /// The job ended at its tip.
    Finished,
    /// HEAD is off the job branch, so nothing lands until it is back.
    OffBranch,
    /// Git refused an own land of `kind` at HEAD over a person's edits of `paths`, so it waits until those paths change or HEAD moves.
    Refused {
        /// What kind of commit git refused to land; none when loaded from a state saved without it.
        #[serde(default)]
        kind: Option<JobCommit>,
        /// The checkout paths git refused over.
        paths: Vec<RepoPath>,
    },
    /// The job waits on a decision of this kind, which [`SlotView::decisions`] gives.
    Decides {
        /// The kind.
        kind: DecisionKind,
    },
    /// Commits no reading took wait past the tip.
    Queued,
    /// A reading or a change runs and has a task ready, or a land runs.
    Working,
    /// The running change has no task ready yet.
    NoTaskReady {
        /// The change.
        change: ChangeId,
    },
    /// Work is held for a resume.
    Paused,
    /// Nothing runs, and the settle's checks run on the tip.
    Checking,
    /// Nothing runs and the tip settled.
    Settled,
    /// Nothing runs, and the tip does not settle while major rows stand on nodes the job added or changed.
    Owing,
}

/// The change in the slot, counted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeStatus {
    /// Its id.
    pub id: ChangeId,
    /// Accepted tasks.
    pub done: usize,
    /// All tasks in the change.
    pub total: usize,
}

/// The running change as `show` gives it: its phase, the commit it began on, its tasks and the commits its edit took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeDetails {
    /// Its id.
    pub id: ChangeId,
    /// Its phase.
    pub phase: Phase,
    /// The commit it began on.
    pub parent: ViewCommit,
    /// Its tasks.
    pub tasks: Vec<TaskView>,
    /// The commits the edit took.
    pub taken: Vec<OnLine>,
}

/// The engine's part of a host's status, owned so it crosses as it is: where the job stands, the change and its progress, the open decisions, the stale outputs, the commits the edit took and the gaps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotStatus {
    /// Where the job stands.
    pub stands: JobStands,
    /// Whether new work is held for a resume.
    pub paused: bool,
    /// The change in the slot, counted.
    pub change: Option<ChangeStatus>,
    /// The open decisions.
    pub decisions: Vec<Decision>,
    /// The stale outputs at a quiet tip.
    pub stale: Vec<RepoEntry>,
    /// The commits the edit took.
    pub taken: Vec<OnLine>,
    /// The gaps a settle's check last said, which fail nothing.
    #[serde(default)]
    pub gaps: Gaps,
}

impl SlotStatus {
    /// Whether new work is held for a resume, which a restart carries.
    #[must_use]
    pub fn paused(&self) -> bool {
        todo!()
    }
}

/// A refused own land whose checkout paths differ on disk from what they held when git refused, or whose refusal was loaded with no recorded disk facts. Equal values represent the same refusal and disk state, so the watcher asks the look once until either changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedMoved {
    at: ViewCommit,
    baseline: Option<Vec<Option<fair_os::Facts>>>,
    current: Vec<Option<fair_os::Facts>>,
}

/// The slot as status, `show` and `step` read it, borrowed from the state the machine runs on.
#[derive(Clone, Copy, Debug)]
pub struct SlotView<'c> {
    carrying: &'c Carrying,
}

impl<'c> SlotView<'c> {
    /// The job's reviews state.
    #[must_use]
    pub fn reviews(&self) -> &'c Reviews {
        todo!()
    }

    /// The job's supervisor state.
    #[must_use]
    pub fn supervising(&self) -> &'c Supervising {
        todo!()
    }

    /// When an own land was refused at `head` and its refused paths on disk differ from when git refused (or were loaded with no recorded facts), returns a token of that refusal and disk state; none when no refusal stands at `head` or every refused path still matches its baseline. A change in this value is a [`Move::seen`].
    #[must_use]
    pub fn refused_moved(&self, head: &Head, root: &std::path::Path) -> Option<RefusedMoved> {
        todo!()
    }
}

impl SlotView<'_> {
    /// Where the slot stands; whether a land is in flight is [`SlotView::is_landing`]'s to say.
    #[must_use]
    pub(crate) fn phase(self) -> Phase {
        todo!()
    }

    /// Whether a land is currently in flight or awaiting checkout restore.
    #[must_use]
    pub fn is_landing(&self) -> bool {
        todo!()
    }

    /// The tip.
    #[must_use]
    pub fn tip(&self) -> Option<&ViewCommit> {
        todo!()
    }

    /// The change in the slot.
    #[must_use]
    pub fn change(&self) -> Option<crate::ChangeView<'_>> {
        todo!()
    }

    /// The change in the slot when it began from the run `run` a call owed, so the call names its own run's change.
    #[must_use]
    pub fn began_from(&self, run: crate::OwedId) -> Option<ChangeId> {
        todo!()
    }

    /// The tip the job last settled, while nothing moved it since.
    #[must_use]
    pub fn settled(&self) -> Option<&ViewCommit> {
        todo!()
    }

    /// Whether the tip is settled but for major rows that stand on nodes the job changed.
    fn owing(self) -> bool {
        todo!()
    }

    /// The ids of the open rows the settle last read as outdated ([`Decision::Outdated`]).
    #[must_use]
    pub fn outdated(&self) -> BTreeSet<RowId> {
        todo!()
    }

    /// The rows that wait for a rows commit.
    #[must_use]
    pub fn rows_waiting(&self) -> Vec<Row> {
        todo!()
    }

    /// Whether the slot is currently reading an edit's commits.
    #[must_use]
    pub fn reading(&self) -> bool {
        todo!()
    }

    /// Every decision the slot waits on now, derived from the state each time.
    #[must_use]
    pub fn decisions(&self) -> Vec<Decision> {
        todo!()
    }

    /// The decision `said` opened, while the slot still waits on it: one of [`SlotView::decisions`], a stuck task's only while it is stuck on the same reason.
    #[must_use]
    pub fn opened_by(&self, said: &Said) -> Option<Decision> {
        todo!()
    }

    /// Where the job stands with HEAD at `head`, as the watcher read it.
    #[must_use]
    pub fn stands(&self, head: &Head) -> JobStands {
        todo!()
    }

    /// The engine's part of the host's status with HEAD at `head`.
    #[must_use]
    pub fn status(&self, head: &Head) -> SlotStatus {
        todo!()
    }

    /// The running change as `show` gives it.
    #[must_use]
    pub fn change_details(&self) -> Option<ChangeDetails> {
        todo!()
    }

    /// The stale outputs the look last named at a quiet tip.
    #[must_use]
    pub(crate) fn stale(&self) -> &[RepoEntry] {
        todo!()
    }

    /// The tip the job ended at, while `finish` ended it and no start went on since.
    #[must_use]
    pub fn ended(&self) -> Option<&ViewCommit> {
        todo!()
    }

    /// The seats.
    pub fn seats(&self) -> impl Iterator<Item = (SeatId, &crate::Seat)> {
        todo!()
    }

    /// The seat `id`, while the slot holds it.
    #[must_use]
    pub fn seat(&self, id: SeatId) -> Option<&crate::Seat> {
        todo!()
    }

    /// The tile whose task `holder` works: its seat's, while the slot holds the seat; none for the reader.
    #[must_use]
    pub fn tile_held(&self, holder: TaskHolder) -> Option<&crate::TileKey> {
        todo!()
    }

    /// The tile of task `id` in the running change, when a change is running and holds `id`.
    #[must_use]
    pub fn tile_of(&self, id: TaskId) -> Option<&crate::TileKey> {
        todo!()
    }

    /// Whether task `task` of change `change` is still to be done: the change runs, and the task is neither accepted nor left unfinished.
    #[must_use]
    pub fn task_open(&self, change: ChangeId, task: TaskId) -> bool {
        todo!()
    }

    /// Whether work is held for a resume.
    #[must_use]
    pub fn paused(&self) -> bool {
        todo!()
    }

    /// HEAD as the host last saw it, none before the job started.
    #[must_use]
    pub fn head(&self) -> Option<&Head> {
        todo!()
    }

    /// Whether any change began in the job.
    #[must_use]
    pub fn began(&self) -> bool {
        todo!()
    }

    /// The commits the edit's readings took, oldest first.
    #[must_use]
    pub fn taken(&self) -> Vec<OnLine> {
        todo!()
    }

    /// The head the reader reads up to, while a reader opened on the span reads it.
    #[must_use]
    pub fn reading_to(&self) -> Option<&ViewCommit> {
        todo!()
    }
}

/// The slot's view, and the one handle each input moves the state through.
impl Carrying {
    /// The slot as status reads it.
    #[must_use]
    pub fn slot(&self) -> SlotView<'_> {
        todo!()
    }

    /// The handle one input moves the state through: each of its moves takes it whole, so an input makes one move.
    pub fn mover(&mut self) -> Move<'_> {
        todo!()
    }
}

/// One input's move. Each move takes values only, moves the state, and answers what the host does next; it takes the handle whole, so a second move on one input does not compile.
#[must_use]
pub struct Move<'c> {
    carrying: &'c mut Carrying,
}

impl Move<'_> {
    /// A host started on this state, with HEAD as the watcher read it, where git says a job with no tip on record stands (none when the state holds a tip), the room its runtime gives and whether work is held: the job goes on from an end, the tip and the next change id are set from where it stands, the change a restore dropped is said, the land a restart finds is read back, a settle a restart cut short is asked again, each seat that holds a task opens again unless work is held, and what is due.
    pub fn started(self, head: Head, fresh: Option<FreshStart>, room: Room, paused: bool) -> Next {
        todo!()
    }

    /// The host saw HEAD, on the job branch at a commit or off it: called by the watcher when HEAD moves or a refused own land's checkout paths change ([`SlotView::refused_moved`]), on a poke, or after a stale land re-reads HEAD. It frees any refused own land, and asks the journal again of a land that did not come back.
    pub fn seen(self, head: Head) -> Next {
        todo!()
    }

    /// A read ended: its readout's move, and what follows. A readout made on a copy whose parts it read moved since is not taken, and the read is asked again while what it reads is still due.
    pub fn took(self, readout: SlotReadout) -> Next {
        todo!()
    }

    /// The land under way ran, or the journal read it back: its kind's record step, saved in the move, and what follows.
    pub fn landed(self, ran: LandRan) -> Next {
        todo!()
    }

    /// A check's result was heard, evidence for `evidence`, which records it, cut to kilobytes, in the saved state. A task keeps its worker's newest whole result of each check while it works, and while its handed result waits a result that answers one of that result's asks; once none of its asks runs, its judge is due again. A settle keeps it while it checks that tip, and the last of its asks heard owes the tip's evidence holding every result; a commit seen past the tip makes the settle moot. A result that says nothing of its tree leaves its ask waiting: the judge owes it again, and the settle asks it again at once. A result for what no longer stands is dropped.
    pub fn checked(self, evidence: CheckedFor, result: CheckResult) -> Next {
        todo!()
    }

    /// The reader returned its reading, which waits in the state until a read checks it against the span and the design. Refused unless a span is being read.
    ///
    /// # Errors
    /// The state refuses the move.
    pub fn reading(self, given: Given<OnLine>) -> Result<Next, Refused<Given<OnLine>>> {
        todo!()
    }

    /// Save the preflighted draft while the worker still holds this task.
    pub fn stage_ties(self, task: TaskId, draft: fair_project::StatedTies) -> Next {
        todo!()
    }

    /// A worker handed back `task`'s workspace, which waits in the state until a read judges it, as the hand-back it returns; its verdict reaches the worker as a tell naming that hand-back. While work is held, no read is asked.
    ///
    /// # Errors
    /// The state refuses the move: the change's tasks do not run, or the task does not work.
    pub fn handed(
        self,
        task: TaskId,
        handed: Handed,
    ) -> Result<(Next, crate::HandBack), Refused<Handed>> {
        todo!()
    }

    /// A worker reported on `task`, which waits in the state until a read names it against the task's design; its outcome reaches the worker as a tell.
    ///
    /// # Errors
    /// The state refuses the move: the change's tasks do not run, or the task's worker holds it not.
    pub fn reported(
        self,
        task: TaskId,
        report: Report<RowId>,
    ) -> Result<Next, Refused<Report<RowId>>> {
        todo!()
    }

    /// A seat's session or the reader's ended, could not launch, or was relaunched: a seat's task keeps the edits its worktree held and waits for a seat again on relaunch or sticks otherwise; the reader's span reopens on relaunch or drops for a person without pausing the job.
    pub fn session_ended(self, holder: TaskHolder, how: SessionEnd) -> Next {
        todo!()
    }

    /// `by`, a person or the supervisor, decided one of the slot's decisions.
    ///
    /// # Errors
    /// The state refuses the move: no such decision is open, or `by` may not make the choice.
    pub fn decided(self, decided: Decided, by: Speaker) -> Result<Next, Refused<Decided>> {
        todo!()
    }

    /// A person cancels what runs: the reading is dropped, or the change in the slot set aside, as the move says.
    ///
    /// # Errors
    /// The state refuses the move: nothing runs.
    pub fn cancel(self) -> Result<Next, Refused<()>> {
        todo!()
    }

    /// A call owes a run, behind any run a call owed before it, which plans before the look reads a person's commits. Returns the owed id directly beside the move's answer.
    pub fn run(self, rerun: Rerun) -> (crate::OwedId, Next) {
        todo!()
    }

    /// A call owes a pass read, or reads an owed pass again in its place, and returns its owed id beside the move's answer.
    pub fn run_pass(self) -> (crate::OwedId, Next) {
        todo!()
    }

    /// A call owes the job work, which waits in the state from this move on. An override's outcome is said in the same answer.
    ///
    /// # Errors
    /// The state refuses the move: an override of a commit whose edit's change is landing.
    pub fn owe(self, owe: Owe) -> Result<Next, Refused<Owe>> {
        todo!()
    }

    /// The host holds new work, or lets it go: while work is held, no read starts the slot's work or lands a change or drop, even one asked before the pause; resuming also clears a dropped reading's spent look so it can retry at the same HEAD, and reopens each seat that holds a task when leaving pause.
    pub fn pause(self, on: bool) -> Next {
        todo!()
    }

    /// A finding of the reviewer that runs as `review`: the row it opens waits for a rows commit, or its close for the review's end.
    ///
    /// # Errors
    /// No review runs as `review`; a review of a running change closes a row.
    pub fn review_found(
        self,
        review: ReviewerId,
        taken: crate::ReviewTaken,
    ) -> Result<Next, crate::ReviewRefused> {
        todo!()
    }

    /// The review that runs as `review` ended, with its reviewer's end, or unfinished as none: its closes wait for a rows commit and a finished one moves the next range's start. The review leaves the reviews.
    ///
    /// # Errors
    /// No review runs as `review`, or a review of a running change ends closing a row.
    pub fn review_ended(
        self,
        review: ReviewerId,
        end: Option<ReviewEnd>,
    ) -> Result<Next, crate::ReviewRefused> {
        todo!()
    }

    /// Queues a prepared review to launch inside the engine's room once room is free; returns its reviewer id, or `None` when a review already runs or waits.
    pub fn begin_review(self, ask: ReviewAsk) -> (Option<ReviewerId>, Next) {
        todo!()
    }

    /// Marks what `ask` reads as read when it is a next range that had nothing to review, so no later pass reads it again.
    pub fn review_read(self, ask: &ReviewAsk) -> Next {
        todo!()
    }

    /// Records that an event up to `heard` needs the supervisor, queuing a launch when absent.
    pub fn need_supervisor(self, heard: Option<u64>) -> Next {
        todo!()
    }

    /// Marks the launched supervisor as observed running.
    pub fn supervisor_alive(self) -> Next {
        todo!()
    }

    /// Ends the supervisor session, holding it on `held` when lost before observed running.
    pub fn supervisor_ended(self, held: Option<u64>) -> Next {
        todo!()
    }

    /// Releases a held supervisor so the next event that needs one may launch it.
    pub fn supervisor_released(self) -> Next {
        todo!()
    }

    /// `finish` ends the job: refused while a land runs; else every session's task ends, the reader's too, every seat retires, and the change in the slot goes with no land, returned directly beside the move's answer.
    ///
    /// # Errors
    /// The state refuses the move.
    pub fn finish(self) -> Result<(Option<ChangeId>, Next), Refused<()>> {
        todo!()
    }
}

impl Carrying {
    /// Answers the open `unchanged:` row `row` with `why`: it closes, and where the person `agrees`, its node's rows take their stamps at the fold the answer was given at.
    ///
    /// # Errors
    /// No decision on `row` is open.
    fn answer_unchanged(
        &mut self,
        row: &RowId,
        why: &fair_base::SentWords,
        agrees: bool,
    ) -> Result<(), StateFound> {
        todo!()
    }

    /// Closes the outdated rows `rows` together, each with `why`, through the rows that wait, so the settle reads the tip again.
    ///
    /// # Errors
    /// `rows` is empty or names a row the settle did not read as outdated.
    fn close_outdated(
        &mut self,
        rows: &[RowId],
        why: &fair_base::SentWords,
    ) -> Result<(), StateFound> {
        todo!()
    }

    /// Each seat that holds a working task opens again: a session on it starts the task; a seat whose task's result already waits to be judged is left for its judge.
    fn reopen(&self, next: &mut Next) {
        todo!()
    }

    /// What the session of `seat` needs to take the task it holds, from the state as it stands; none while it holds none.
    #[must_use]
    pub fn task_start(&self, seat: SeatId) -> Option<TaskStart> {
        todo!()
    }

    /// Whether `seat` holds a task of the running change, and whether that task is currently working (`Some(true)`) or in another state (`Some(false)`); `None` when `seat` holds no task.
    #[must_use]
    pub fn seat_holding(&self, seat: SeatId) -> Option<bool> {
        todo!()
    }

    /// Whether the engine allows the host to relaunch `holder`'s session: [`Relaunch::Allowed`] when it holds unreturned work under [`HOST_RELAUNCHES`] and its close would not make [`UNSUBMITTED_SESSIONS`] in a row with no submit, [`Relaunch::WaitsOnPerson`] when its task waits on an `Uncarried` decision, and [`Relaunch::Exhausted`] otherwise.
    #[must_use]
    pub fn relaunch(&self, holder: TaskHolder) -> Relaunch {
        todo!()
    }

    /// The slot frees, and the change in it, what it accepted and its tasks go with it.
    pub(crate) fn clear_slot(&mut self) {
        todo!()
    }

    /// Whether the engine asked for the check `check` of `task` and has yet to hear of it.
    fn awaits_check(&self, task: TaskId, check: &fair_run::CheckId) -> bool {
        todo!()
    }

    /// Applies a check result heard for `task`: records it when it answers the task's work or waiting result, retries a transient no-verdict up to [`crate::CHECK_RETRIES`] times, or sticks the task once retries are exhausted so it does not loop.
    fn task_checked(&mut self, task: TaskId, result: CheckResult, next: &mut Next) {
        todo!()
    }
    /// Whether `change` is the change the slot holds, running, dropped or conflicted: a choice on another change is refused.
    fn holds_change(&self, change: ChangeId) -> Result<(), StateFound> {
        todo!()
    }

    /// The first commit of the edit under way, preferring a person's commit when any.
    fn edit_first(&self) -> Option<OnLine> {
        todo!()
    }

    /// Whether `commit` is the first commit of the edit under way: a choice meant for an earlier edit is refused.
    fn holds_edit(&self, commit: &OnLine) -> Result<(), StateFound> {
        todo!()
    }

    /// Owes `own` behind the land in flight, once.
    pub(crate) fn owe_own(&mut self, own: BuildOf) {
        todo!()
    }

    /// Every decision the state waits on: a conflicted land, each stuck task, each edit a worker could not carry, a cascade's blast, and each output a person's edit moved last that still departs.
    fn decisions(&self) -> Vec<Decision> {
        todo!()
    }

    /// The room for sessions the runtime gives.
    pub(crate) fn room(&self) -> Option<Room> {
        todo!()
    }

    /// The sessions running that hold no seat and take room: the reader and the running reviewer. The supervisor takes none.
    pub(crate) fn outside(&self) -> usize {
        todo!()
    }

    /// Applies a [`RoomMade`] verdict: queues `Free` actions for any evicted idle seats and returns whether room is now available.
    pub(crate) fn take_room(made: RoomMade, next: &mut Next) -> bool {
        todo!()
    }

    /// Opens a waiting supervisor, which takes no room, and a waiting review once `room` admits it.
    fn open_aside(&mut self, room: Room, next: &mut Next) {
        todo!()
    }

    /// `next` with the seats the schedule gives within the room, any unasked settle checks after a restart, and every read now due.
    pub(crate) fn answer(&mut self, mut next: Next) -> Next {
        todo!()
    }
}

/// Tells each of `seats` its task ended as `why`.
pub(crate) fn told(next: &mut Next, seats: &[SeatId], why: TaskEnded) {
    todo!()
}
