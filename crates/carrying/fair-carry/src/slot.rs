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
use crate::mismatch::answer_refused;
use crate::state::StateFoundKind;
use crate::task::{NoticeKind, RetryFrom, Taken};
use crate::waiting::RowNote;
use crate::{
    AskedWhy, CarryError, Carrying, ChangeId, Engine, FreshStart, Handed, MismatchId, NoChange,
    Notice, OverrideRead, Phase, ReaderStart, ReadingRefused, Refused, ReportRefused, Rerun, Row,
    RowId, SeatId, SlotReadout, StateFound, TaskId, TaskStart, TaskView, UnreadSpan, Verdict,
    WhatIsWrong,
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

/// A span being read: the tip it reads from, the span itself, which a restart reads again, whether its reader was opened, the reading it returned, which waits here until a read checks it, how many times the host relaunched its reader, and the number and refusal of its readings.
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
    /// The last reading handed in, which the next one counts on from.
    #[serde(default)]
    pub(crate) last_hand_back: Option<crate::HandBack>,
    /// Its last reading that was refused, kept until a reading is handed in or a new reader opens.
    #[serde(default)]
    pub(crate) sent_back: Option<(crate::HandBack, crate::ReadingRefused)>,
}

/// A slot starts free.
impl<P> Default for Slot<P> {
    fn default() -> Slot<P> {
        Slot::Free
    }
}

impl<P> Slot<P> {
    /// The change in the slot, in any state.
    pub(crate) fn change(&self) -> Option<&Change<P>> {
        match self {
            Slot::Running(change) | Slot::Dropped(change) | Slot::Conflicted { change, .. } => {
                Some(change)
            }
            Slot::Free | Slot::Reading(_) => None,
        }
    }

    /// Why a change's tasks cannot move here, none while they run.
    pub(crate) fn stops_tasks(&self) -> Option<StateFound> {
        match self {
            Slot::Running(_) => None,
            Slot::Free | Slot::Reading(_) => Some(StateFound(StateFoundKind::NoChange)),
            Slot::Dropped(_) => Some(StateFound(StateFoundKind::Dropped)),
            Slot::Conflicted { .. } => Some(StateFound(StateFoundKind::Conflicted)),
        }
    }

    /// The reading the reader returned, while it waits to be checked.
    pub(crate) fn given(&self) -> Option<&Given<OnLine>> {
        match self {
            Slot::Reading(reading) => reading.given.as_deref(),
            _ => None,
        }
    }

    /// Each commit it names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        match self {
            Slot::Free => {}
            Slot::Reading(reading) => each(&reading.from),
            Slot::Running(change) | Slot::Dropped(change) | Slot::Conflicted { change, .. } => {
                change.commits(each);
            }
        }
    }
}

impl Slot<SavedPlan> {
    /// The change in the slot, in any state, to fill in what a save held apart.
    pub(crate) fn change_mut(&mut self) -> Option<&mut Change<SavedPlan>> {
        match self {
            Slot::Running(change) | Slot::Dropped(change) | Slot::Conflicted { change, .. } => {
                Some(change)
            }
            Slot::Free | Slot::Reading(_) => None,
        }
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
        let restored =
            |change: Box<Change<_>>| -> Result<Result<Box<Change<Plan>>, Lost>, CarryError> {
                if !repository.holds(&change.input) {
                    return Ok(Err((change.id, change.owed)));
                }
                let change = change.restore(engine, repository, from, tasks, indexes, found)?;
                Ok(Ok(Box::new(change)))
            };
        Ok(match self {
            Slot::Free | Slot::Reading(_) => (Slot::Free, None),
            Slot::Running(change) => match restored(change)? {
                Ok(change) => (Slot::Running(change), None),
                Err(id) => (Slot::Free, Some(id)),
            },
            Slot::Dropped(change) => match restored(change)? {
                Ok(change) => (Slot::Dropped(change), None),
                Err(id) => (Slot::Free, Some(id)),
            },
            Slot::Conflicted {
                change,
                paths,
                dropped,
            } => match restored(change)? {
                Ok(change) => (
                    Slot::Conflicted {
                        change,
                        paths,
                        dropped,
                    },
                    None,
                ),
                Err(id) => (Slot::Free, Some(id)),
            },
        })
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
        let lines: BTreeSet<String> = fair_run::gap_lines(findings)
            .chain(
                heard
                    .iter()
                    .flat_map(|result| result.gaps().iter().cloned()),
            )
            .collect();
        Gaps(lines.into_iter().collect())
    }

    /// How many.
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether none holds.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The lines a fact shows, up to its bound.
    pub(crate) fn shown(&self) -> &[String] {
        &self.0[..self.0.len().min(GAPS_SHOWN)]
    }

    /// How many lines the bound leaves out.
    pub(crate) fn left(&self) -> usize {
        self.0.len().saturating_sub(GAPS_SHOWN)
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
        match self {
            Head::On(commit) => Some(commit),
            Head::Off => None,
        }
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
        &self.actions
    }

    /// The facts to word.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn said(&self) -> &[Said] {
        &self.said
    }

    /// Whether this move settled a tip (checks passed or failed with no further fix), so a host may compact its event log.
    #[must_use]
    pub fn settled(&self) -> bool {
        self.settled
    }

    /// The actions and the facts, to hand out.
    #[must_use]
    pub fn into_parts(self) -> (Vec<Action>, Vec<Said>) {
        (self.actions, self.said)
    }

    /// Adds `action`.
    pub(crate) fn act(&mut self, action: Action) {
        self.actions.push(action);
    }

    /// Adds `said`.
    pub(crate) fn say(&mut self, said: Said) {
        self.said.push(said);
    }

    /// Marks that this move settled the tip.
    pub(crate) fn mark_settled(&mut self) {
        self.settled = true;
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
    Reported(ReportedFinding),
    /// The reader's reading was refused, as this says; its task stays.
    Refused(RefusedReading),
    /// A person let the edit it could not carry give way: it goes on with its task.
    GoOn,
    /// Its task ended.
    Ended(TaskEnded),
}

impl Tell {
    /// Whether its session acts on it, so its host wakes a session between turns to hear it: a result sent back or refused, a report or a reading refused, and an edit given way; not a result that holds, a row saved, or a task's end.
    #[must_use]
    pub fn wakes(&self) -> bool {
        match self {
            Tell::Judged {
                verdict: Verdict::SentBack { .. } | Verdict::Stuck { .. },
                ..
            }
            | Tell::Reported(ReportedFinding {
                outcome: ReportOutcome::Waits | ReportOutcome::Refused(_),
                ..
            })
            | Tell::Refused(_)
            | Tell::GoOn => true,
            Tell::Judged {
                verdict: Verdict::Holds { .. },
                ..
            }
            | Tell::Reported(ReportedFinding {
                outcome:
                    ReportOutcome::Opened(_)
                    | ReportOutcome::Closes
                    | ReportOutcome::Woke
                    | ReportOutcome::Gone,
                ..
            })
            | Tell::Ended(_) => false,
        }
    }
}

/// A refused reading, by its number, none in a line saved with no number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedRefusedReading")]
pub struct RefusedReading {
    /// Which of the reader's readings was refused.
    pub of: Option<crate::HandBack>,
    /// Why.
    pub why: ReadingRefused,
}

/// A refused reading as a saved line holds it: with its number, or the reason alone.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedRefusedReading {
    Numbered {
        of: Option<crate::HandBack>,
        why: ReadingRefused,
    },
    Unnumbered(ReadingRefused),
}

impl From<SavedRefusedReading> for RefusedReading {
    fn from(saved: SavedRefusedReading) -> RefusedReading {
        match saved {
            SavedRefusedReading::Numbered { of, why } => RefusedReading { of, why },
            SavedRefusedReading::Unnumbered(why) => RefusedReading { of: None, why },
        }
    }
}

/// What a finding came to, by its number, none in a line saved with no number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedReportedFinding")]
pub struct ReportedFinding {
    /// Which of the task's findings this is.
    pub of: Option<crate::FindingNumber>,
    /// What it came to.
    pub outcome: ReportOutcome,
}

/// A finding's outcome as a saved line holds it: with its number, or the outcome alone.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedReportedFinding {
    Numbered {
        of: Option<crate::FindingNumber>,
        outcome: ReportOutcome,
    },
    Unnumbered(ReportOutcome),
}

impl From<SavedReportedFinding> for ReportedFinding {
    fn from(saved: SavedReportedFinding) -> ReportedFinding {
        match saved {
            SavedReportedFinding::Numbered { of, outcome } => ReportedFinding { of, outcome },
            SavedReportedFinding::Unnumbered(outcome) => ReportedFinding { of: None, outcome },
        }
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
        matches!(self.0, StuckOnKind::Unsubmitted(_))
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
        self.sessions.is_empty()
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
    let mut asks = on.checks();
    asks.extend(runs.iter().map(|stage| on.run_of(stage.clone())));
    for &deliv in docs {
        if let Some(ask) = on.doc_of(deliv) {
            asks.push(ask);
        }
        if let Some(ask) = on.doctest_of(deliv) {
            asks.push(ask);
        }
    }
    asks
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
        Checking {
            evidence: CheckedFor(Evidence::Settle(tip)),
            asks,
        }
    }

    /// Submit-time checks of `task` by `asks`.
    pub(crate) fn task(task: TaskId, asks: Vec<CheckAsk>) -> Checking {
        Checking {
            evidence: CheckedFor(Evidence::Task(task)),
            asks,
        }
    }

    /// The checks to start.
    #[must_use]
    pub fn asks(&self) -> &[CheckAsk] {
        &self.asks
    }

    /// What each result is evidence for, which [`Move::checked`] takes with it.
    #[must_use]
    pub fn evidence(&self) -> &CheckedFor {
        &self.evidence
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
        CheckedFor(Evidence::Worker(task))
    }
}

/// An event of the design's `SettleEvent`, with each value it brings.
#[cfg(test)]
pub(crate) type Came = (&'static str, Vec<(&'static str, bool)>);

#[cfg(test)]
impl Carrying {
    /// What `result`, evidence for `of`, brings to the settle, which has not taken it: none where it answers nothing the settle asked.
    pub(crate) fn settle_heard(&self, of: &CheckedFor, result: &CheckResult) -> Option<Came> {
        let Settling::Checking {
            tip,
            on,
            runs,
            docs,
            heard,
        } = &self.state.work.settle
        else {
            return None;
        };
        if !matches!(&of.0, Evidence::Settle(at) if at == tip) {
            return None;
        }
        if matches!(&self.live.head, Some(Head::On(head)) if head != tip) {
            return Some(("commit_seen_past_tip", Vec::new()));
        }
        let asked = (settle_asks(on, runs, docs).iter()).any(|ask| result.answers(ask));
        asked.then(|| {
            let brings = vec![
                ("of_tree", result.outcome().of_tree()),
                (
                    "repeats",
                    heard.iter().any(|had| had.check() == result.check()),
                ),
                ("passed", result.outcome().passed()),
            ];
            ("result_heard", brings)
        })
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
    /// The code was seen to depart from its design, and no run clears it: ask a review again, or let it stand until the design changes there.
    Mismatch {
        /// The mismatch.
        id: MismatchId,
        /// What the code was seen to do, as the run that found it last says it.
        what: String,
        /// Why a person decides.
        asked: AskedWhy,
    },
}

impl Decision {
    /// Each choice it offers, as the value a person or the supervisor sends back in `decide`; a retry's model is the caller's to set.
    #[must_use]
    pub fn offers(&self) -> Vec<Decided> {
        match self {
            Decision::Conflict { change, .. } => vec![
                Decided::Rebuild { change: *change },
                Decided::SetAside { change: *change },
            ],
            Decision::Stuck {
                change,
                task,
                reverts,
                lands_accepted,
                ..
            } => {
                let mut offers = vec![
                    Decided::Retry {
                        change: *change,
                        task: *task,
                        model: None,
                    },
                    Decided::StartOver {
                        discard: None,
                        change: *change,
                        task: *task,
                        model: None,
                    },
                ];
                if *lands_accepted {
                    offers.push(Decided::LandAccepted { change: *change });
                }
                offers.push(Decided::Drop { change: *change });
                if let Some(commit) = reverts {
                    offers.push(Decided::RevertEdit {
                        commit: commit.clone(),
                    });
                }
                offers
            }
            Decision::Uncarried {
                change,
                task,
                commits,
                ..
            } => {
                let mut offers = vec![Decided::GoOn {
                    change: *change,
                    task: *task,
                }];
                if let Some(commit) = commits.first() {
                    offers.push(Decided::RevertEdit {
                        commit: commit.clone(),
                    });
                }
                offers
            }
            Decision::Blast { commits, .. } => {
                let Some(commit) = commits.first() else {
                    return Vec::new();
                };
                vec![
                    Decided::Continue {
                        commit: commit.clone(),
                    },
                    Decided::RevertEdit {
                        commit: commit.clone(),
                    },
                ]
            }
            Decision::Departs { path, commits, .. } => {
                let mut offers = vec![Decided::FollowAgain { path: path.clone() }];
                if let Some(commit) = commits.first() {
                    offers.push(Decided::RevertEdit {
                        commit: commit.clone(),
                    });
                }
                offers
            }
            Decision::Unchanged { row } => vec![
                Decided::Agree {
                    row: row.id(),
                    why: fair_base::SentWords::default(),
                },
                Decided::Refuse {
                    row: row.id(),
                    why: fair_base::SentWords::default(),
                },
            ],
            Decision::Outdated { rows } => vec![Decided::CloseOutdated {
                rows: rows.iter().map(Row::id).collect(),
                why: fair_base::SentWords::default(),
            }],
            Decision::Mismatch { id, .. } => vec![
                Decided::Investigate { mismatch: *id },
                Decided::LetStand { mismatch: *id },
            ],
        }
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
    /// Check the tip again, and where it still finds the mismatch, ask a new review what is wrong.
    Investigate {
        /// The mismatch.
        mismatch: MismatchId,
    },
    /// Let the mismatch stand until the design changes there: the job settles with it. Only a person makes this choice.
    LetStand {
        /// The mismatch.
        mismatch: MismatchId,
    },
}

impl Decided {
    /// The change it acts on, none for a stop, an edit, a cascade or an output.
    #[must_use]
    pub fn change(&self) -> Option<ChangeId> {
        match self {
            Decided::Rebuild { change }
            | Decided::SetAside { change }
            | Decided::Retry { change, .. }
            | Decided::StartOver { change, .. }
            | Decided::Drop { change }
            | Decided::LandAccepted { change }
            | Decided::GoOn { change, .. } => Some(*change),
            Decided::RevertEdit { .. }
            | Decided::Continue { .. }
            | Decided::FollowAgain { .. }
            | Decided::Agree { .. }
            | Decided::Refuse { .. }
            | Decided::CloseOutdated { .. }
            | Decided::Investigate { .. }
            | Decided::LetStand { .. } => None,
        }
    }

    /// The edit's first commit it acts on, none for a choice not on the edit under way.
    fn edit(&self) -> Option<&OnLine> {
        match self {
            Decided::RevertEdit { commit } | Decided::Continue { commit } => Some(commit),
            Decided::Rebuild { .. }
            | Decided::SetAside { .. }
            | Decided::Retry { .. }
            | Decided::StartOver { .. }
            | Decided::Drop { .. }
            | Decided::LandAccepted { .. }
            | Decided::GoOn { .. }
            | Decided::FollowAgain { .. }
            | Decided::Agree { .. }
            | Decided::Refuse { .. }
            | Decided::CloseOutdated { .. }
            | Decided::Investigate { .. }
            | Decided::LetStand { .. } => None,
        }
    }

    /// Only a person can start a stuck task over or judge what a row says.
    fn made_by(&self, by: Speaker) -> bool {
        match self {
            Decided::StartOver { .. }
            | Decided::Agree { .. }
            | Decided::Refuse { .. }
            | Decided::CloseOutdated { .. }
            | Decided::LetStand { .. } => !by.is_supervisor(),
            Decided::Rebuild { .. }
            | Decided::SetAside { .. }
            | Decided::Retry { .. }
            | Decided::Drop { .. }
            | Decided::LandAccepted { .. }
            | Decided::RevertEdit { .. }
            | Decided::Continue { .. }
            | Decided::GoOn { .. }
            | Decided::FollowAgain { .. }
            | Decided::Investigate { .. } => true,
        }
    }
}

/// A reviewer's end, as its `reviewed` call states it: the open rows it closes, each with why, and what is wrong at each mismatch it was asked about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewEnd {
    /// The rows it closes, each with why, as the reviewer sent it.
    pub closes: Vec<(RowId, fair_base::SentWords)>,
    /// What is wrong at each mismatch it was asked about, as the reviewer sent it.
    pub mismatches: BTreeMap<MismatchId, WhatIsWrong>,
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
    /// A review is asked what is wrong where the tip's code was seen to depart from its design, each mismatch as the run that found it says it. The tip does not settle until each is answered.
    LooksInto(Vec<(MismatchId, String)>),
    /// The code was seen to depart from its design, and a person decides.
    Mismatched {
        /// The mismatch.
        id: MismatchId,
        /// What the code was seen to do, as the run that found it last says it.
        what: String,
        /// Why a person decides.
        asked: AskedWhy,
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
        match self {
            Said::Stuck { on, .. } if on.person_decides() => Heed::Person,
            Said::Stuck { .. }
            | Said::BlastAsked { .. }
            | Said::LandFailed(_)
            | Said::Unbuilt { .. }
            | Said::Failed { .. } => Heed::Driver,
            Said::ChecksFailed { failed, .. } => {
                if CheckResult::any_declared_failed(failed) {
                    Heed::Driver
                } else {
                    Heed::Person
                }
            }
            Said::Settled(_)
            | Said::Gaps { .. }
            | Said::Owed { .. }
            | Said::Uncarried { .. }
            | Said::Departs(_)
            | Said::Mismatched { .. }
            | Said::Conflicted(_)
            | Said::Refused { .. }
            | Said::Unrestored { .. }
            | Said::RowsWait(_)
            | Said::Notice(Notice(NoticeKind::Unnamed(_))) => Heed::Person,
            Said::Opened(rows) => {
                if rows.iter().any(|row| row.kind().major()) {
                    Heed::Person
                } else {
                    Heed::Record
                }
            }
            Said::Landed { by, .. } => {
                if by.as_ref().is_some_and(Speaker::is_supervisor) {
                    Heed::Person
                } else {
                    Heed::Record
                }
            }
            Said::Notice(_)
            | Said::Closed(_)
            | Said::Accepted(_)
            | Said::Began { .. }
            | Said::Unchanged(_)
            | Said::SetAside(_)
            | Said::Moved { .. }
            | Said::Extended { .. }
            | Said::Dropped(_)
            | Said::LandsAccepted(_)
            | Said::Lost(_)
            | Said::ReadingDropped
            | Said::Overridden(_)
            | Said::Ended { .. }
            | Said::Unplanned(_)
            | Said::Stale(_)
            | Said::LooksInto(_)
            | Said::PassSaid(_)
            | Said::PassEnded(_) => Heed::Record,
        }
    }

    /// Whether this fact reports a settle outcome (either settled or checks failed).
    #[must_use]
    pub fn is_settle(&self) -> bool {
        matches!(
            self,
            Said::Settled(_) | Said::ChecksFailed { .. } | Said::Owed { .. }
        )
    }

    /// Whether this fact reports failed settle checks.
    #[must_use]
    pub fn is_checks_failed(&self) -> bool {
        matches!(self, Said::ChecksFailed { .. })
    }

    /// Whether this fact reports a stuck task.
    #[must_use]
    pub fn is_stuck(&self) -> bool {
        matches!(self, Said::Stuck { .. })
    }

    /// The change id and landed commit if this fact reports a landed change.
    #[must_use]
    pub fn landed_change(&self) -> Option<(ChangeId, &ViewCommit)> {
        match self {
            Said::Landed {
                at,
                change: Some(change),
                ..
            } => Some((*change, at)),
            Said::Landed { change: None, .. }
            | Said::Notice(_)
            | Said::Stuck { .. }
            | Said::Uncarried { .. }
            | Said::Departs(_)
            | Said::Mismatched { .. }
            | Said::Conflicted(_)
            | Said::BlastAsked { .. }
            | Said::Opened(_)
            | Said::Closed(_)
            | Said::Accepted(_)
            | Said::Began { .. }
            | Said::Unchanged(_)
            | Said::Unbuilt { .. }
            | Said::Refused { .. }
            | Said::Unrestored { .. }
            | Said::LandFailed(_)
            | Said::SetAside(_)
            | Said::Moved { .. }
            | Said::Extended { .. }
            | Said::Dropped(_)
            | Said::LandsAccepted(_)
            | Said::Lost(_)
            | Said::ReadingDropped
            | Said::Overridden(_)
            | Said::Ended { .. }
            | Said::Unplanned(_)
            | Said::Stale(_)
            | Said::Settled(_)
            | Said::Gaps { .. }
            | Said::Owed { .. }
            | Said::LooksInto(_)
            | Said::ChecksFailed { .. }
            | Said::PassSaid(_)
            | Said::PassEnded(_)
            | Said::RowsWait(_)
            | Said::Failed { .. } => None,
        }
    }

    /// The change id if this fact reports that a change began.
    #[must_use]
    pub fn began_change(&self) -> Option<ChangeId> {
        match self {
            Said::Began { change, .. } => Some(*change),
            Said::Notice(_)
            | Said::Stuck { .. }
            | Said::Uncarried { .. }
            | Said::Departs(_)
            | Said::Mismatched { .. }
            | Said::Conflicted(_)
            | Said::BlastAsked { .. }
            | Said::Opened(_)
            | Said::Closed(_)
            | Said::Accepted(_)
            | Said::Landed { .. }
            | Said::Unchanged(_)
            | Said::Unbuilt { .. }
            | Said::Refused { .. }
            | Said::Unrestored { .. }
            | Said::LandFailed(_)
            | Said::SetAside(_)
            | Said::Moved { .. }
            | Said::Extended { .. }
            | Said::Dropped(_)
            | Said::LandsAccepted(_)
            | Said::Lost(_)
            | Said::ReadingDropped
            | Said::Overridden(_)
            | Said::Ended { .. }
            | Said::Unplanned(_)
            | Said::Stale(_)
            | Said::Settled(_)
            | Said::Gaps { .. }
            | Said::Owed { .. }
            | Said::LooksInto(_)
            | Said::ChecksFailed { .. }
            | Said::PassSaid(_)
            | Said::PassEnded(_)
            | Said::RowsWait(_)
            | Said::Failed { .. } => None,
        }
    }
}

impl Tell {
    /// Whether this tell notifies the holder that its task or reading ended: an end, or a result that holds or is held, whose accept frees the seat.
    #[must_use]
    pub fn is_ended(&self) -> bool {
        matches!(
            self,
            Tell::Ended(_)
                | Tell::Judged {
                    verdict: Verdict::Holds { .. },
                    ..
                }
        )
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
        self.paused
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
        &self.carrying.state.reviews
    }

    /// What the code was seen to do at the mismatch `id`, as the run that found it last says it; none where the job found no such mismatch.
    #[must_use]
    pub fn mismatch(&self, id: MismatchId) -> Option<&'c str> {
        self.carrying.state.job.mismatches.line(id)
    }

    /// The job's supervisor state.
    #[must_use]
    pub fn supervising(&self) -> &'c Supervising {
        &self.carrying.state.supervising
    }

    /// When an own land was refused at `head` and its refused paths on disk differ from when git refused (or were loaded with no recorded facts), returns a token of that refusal and disk state; none when no refusal stands at `head` or every refused path still matches its baseline. A change in this value is a [`Move::seen`].
    #[must_use]
    pub fn refused_moved(&self, head: &Head, root: &std::path::Path) -> Option<RefusedMoved> {
        let Head::On(at) = head else {
            return None;
        };
        let Flight::RefusedAt {
            at: refused_at,
            paths,
            facts,
            ..
        } = &self.carrying.state.lands.flight
        else {
            return None;
        };
        if refused_at != at {
            return None;
        }
        let current = crate::job::path_facts(root, paths);
        if facts.as_deref() == Some(current.as_slice()) {
            return None;
        }
        Some(RefusedMoved {
            at: refused_at.clone(),
            baseline: facts.clone(),
            current,
        })
    }
}

impl SlotView<'_> {
    /// Where the slot stands; whether a land is in flight is [`SlotView::is_landing`]'s to say.
    #[must_use]
    pub(crate) fn phase(self) -> Phase {
        Phase(match &*self.carrying.state.slot {
            Slot::Free => PhaseKind::Free,
            Slot::Reading(_) => PhaseKind::Reading,
            Slot::Running(_) => PhaseKind::Running,
            Slot::Dropped(_) => PhaseKind::Dropped,
            Slot::Conflicted { .. } => PhaseKind::Conflicted,
        })
    }

    /// Whether a land is currently in flight or awaiting checkout restore.
    #[must_use]
    pub fn is_landing(&self) -> bool {
        match &self.carrying.state.lands.flight {
            Flight::UnderWay(_) | Flight::Unrestored(_) => true,
            Flight::Free | Flight::RefusedAt { .. } => false,
        }
    }

    /// The tip.
    #[must_use]
    pub fn tip(&self) -> Option<&ViewCommit> {
        self.carrying.state.tip()
    }

    /// The change in the slot.
    #[must_use]
    pub fn change(&self) -> Option<crate::ChangeView<'_>> {
        (self.carrying.in_slot()).map(crate::ChangeView::of)
    }

    /// The change in the slot when it began from the run `run` a call owed, so the call names its own run's change.
    #[must_use]
    pub fn began_from(&self, run: crate::OwedId) -> Option<ChangeId> {
        (self.carrying.in_slot())
            .filter(|slot| slot.change.owed.id() == run)
            .map(|slot| slot.change.id)
    }

    /// The tip the job last settled, while nothing moved it since; none while a mismatch it found there is looked into or waits on a person.
    #[must_use]
    pub fn settled(&self) -> Option<&ViewCommit> {
        if self.carrying.state.job.mismatches.hold_the_settle() {
            return None;
        }
        match &self.carrying.state.work.settle {
            Settling::Settled { at, owing: false } if Some(at) == self.tip() => Some(at),
            Settling::Settled { .. } | Settling::Unsettled | Settling::Checking { .. } => None,
        }
    }

    /// Whether the tip is settled but for major rows that stand on nodes the job changed.
    fn owing(self) -> bool {
        !self.carrying.state.job.mismatches.hold_the_settle()
            && matches!(&self.carrying.state.work.settle,
                Settling::Settled { at, owing: true } if Some(at) == self.tip())
    }

    /// The ids of the open rows the settle last read as outdated ([`Decision::Outdated`]).
    #[must_use]
    pub fn outdated(&self) -> BTreeSet<RowId> {
        (self.carrying.state.work.outdated.iter())
            .map(Row::id)
            .collect()
    }

    /// The rows that wait for a rows commit.
    #[must_use]
    pub fn rows_waiting(&self) -> Vec<Row> {
        self.carrying.state.waiting.rows()
    }

    /// Whether the slot is currently reading an edit's commits.
    #[must_use]
    pub fn reading(&self) -> bool {
        matches!(*self.carrying.state.slot, Slot::Reading(_))
    }

    /// Every decision the slot waits on now, derived from the state each time.
    #[must_use]
    pub fn decisions(&self) -> Vec<Decision> {
        self.carrying.decisions()
    }

    /// The decision `said` opened, while the slot still waits on it: one of [`SlotView::decisions`], a stuck task's only while it is stuck on the same reason.
    #[must_use]
    pub fn opened_by(&self, said: &Said) -> Option<Decision> {
        let mut decisions = self.decisions().into_iter();
        match said {
            Said::Stuck { change, task, on } => decisions.find(|decision| {
                matches!(decision, Decision::Stuck { change: c, task: t, on: o, .. }
                    if (c, t, o) == (change, task, on))
            }),
            Said::Uncarried { change, task } => decisions.find(|decision| {
                matches!(decision, Decision::Uncarried { change: c, task: t, .. }
                    if (c, t) == (change, task))
            }),
            Said::Departs(path) => decisions.find(
                |decision| matches!(decision, Decision::Departs { path: p, .. } if p == path),
            ),
            Said::Mismatched { id, asked, .. } => decisions.find(|decision| {
                matches!(decision, Decision::Mismatch { id: i, asked: a, .. }
                    if (i, a) == (id, asked))
            }),
            Said::Conflicted(change) => decisions.find(
                |decision| matches!(decision, Decision::Conflict { change: c, .. } if c == change),
            ),
            Said::BlastAsked { .. } => {
                decisions.find(|decision| matches!(decision, Decision::Blast { .. }))
            }
            Said::Notice(_)
            | Said::Opened(_)
            | Said::Closed(_)
            | Said::Accepted(_)
            | Said::Began { .. }
            | Said::Landed { .. }
            | Said::Unchanged(_)
            | Said::Unbuilt { .. }
            | Said::Refused { .. }
            | Said::Unrestored { .. }
            | Said::LandFailed(_)
            | Said::SetAside(_)
            | Said::Moved { .. }
            | Said::Extended { .. }
            | Said::Dropped(_)
            | Said::LandsAccepted(_)
            | Said::Lost(_)
            | Said::ReadingDropped
            | Said::Overridden(_)
            | Said::Ended { .. }
            | Said::Unplanned(_)
            | Said::Stale(_)
            | Said::Settled(_)
            | Said::Gaps { .. }
            | Said::LooksInto(_)
            | Said::ChecksFailed { .. }
            | Said::Owed { .. }
            | Said::PassSaid(_)
            | Said::PassEnded(_)
            | Said::RowsWait(_)
            | Said::Failed { .. } => None,
        }
    }

    /// Where the job stands with HEAD at `head`, as the watcher read it.
    #[must_use]
    pub fn stands(&self, head: &Head) -> JobStands {
        if self.ended().is_some() {
            return JobStands::Finished;
        }
        if matches!(head, Head::Off) {
            return JobStands::OffBranch;
        }
        if let Head::On(at) = head
            && let Flight::RefusedAt {
                at: refused_at,
                kind,
                paths,
                ..
            } = &self.carrying.state.lands.flight
            && refused_at == at
        {
            return JobStands::Refused {
                kind: *kind,
                paths: paths.clone(),
            };
        }
        let decisions = self.decisions();
        for kind in [
            DecisionKind::Uncarried,
            DecisionKind::Unchanged,
            DecisionKind::Departs,
            DecisionKind::Blast,
            DecisionKind::Conflict,
            DecisionKind::Stuck,
            DecisionKind::Mismatch,
        ] {
            if decisions.iter().any(|decision| decision.tag() == kind) {
                return JobStands::Decides { kind };
            }
        }
        if matches!(head, Head::On(h) if Some(h) != self.tip()) && !self.reading() {
            return JobStands::Queued;
        }
        if self.phase().0 != PhaseKind::Free || self.is_landing() {
            if self.phase().0 == PhaseKind::Running
                && !self.is_landing()
                && let Some(slot) = self.carrying.in_slot()
                && !slot.tasks.has_active()
            {
                return JobStands::NoTaskReady {
                    change: slot.change.id,
                };
            }
            return JobStands::Working;
        }
        if self.paused() {
            return JobStands::Paused;
        }
        if self.settled().is_some() {
            JobStands::Settled
        } else if self.owing() {
            JobStands::Owing
        } else {
            JobStands::Checking
        }
    }

    /// The engine's part of the host's status with HEAD at `head`.
    #[must_use]
    pub fn status(&self, head: &Head) -> SlotStatus {
        let change = self.change().map(|change| {
            let tasks = change.tasks();
            let done = tasks.iter().filter(|task| task.state.closed()).count();
            ChangeStatus {
                id: change.id(),
                done,
                total: tasks.len(),
            }
        });
        SlotStatus {
            stands: self.stands(head),
            paused: self.paused(),
            change,
            decisions: self.decisions(),
            stale: self.stale().to_vec(),
            taken: self.taken(),
            gaps: self.carrying.state.work.gaps_named.clone(),
        }
    }

    /// The running change as `show` gives it.
    #[must_use]
    pub fn change_details(&self) -> Option<ChangeDetails> {
        let change = self.change()?;
        Some(ChangeDetails {
            id: change.id(),
            phase: self.phase(),
            parent: change.parent().clone(),
            tasks: change.tasks(),
            taken: self.taken(),
        })
    }

    /// The stale outputs the look last named at a quiet tip.
    #[must_use]
    pub(crate) fn stale(&self) -> &[RepoEntry] {
        &self.carrying.state.work.stale_named
    }

    /// The tip the job ended at, while `finish` ended it and no start went on since.
    #[must_use]
    pub fn ended(&self) -> Option<&ViewCommit> {
        if self.carrying.state.job.ended {
            self.tip()
        } else {
            None
        }
    }

    /// The seats.
    pub fn seats(&self) -> impl Iterator<Item = (SeatId, &crate::Seat)> {
        self.carrying.state.seats.iter()
    }

    /// The seat `id`, while the slot holds it.
    #[must_use]
    pub fn seat(&self, id: SeatId) -> Option<&crate::Seat> {
        self.carrying.state.seats.get(id)
    }

    /// The tile whose task `holder` works: its seat's, while the slot holds the seat; none for the reader.
    #[must_use]
    pub fn tile_held(&self, holder: TaskHolder) -> Option<&crate::TileKey> {
        match holder {
            TaskHolder::Seat(seat) => self.seat(seat).map(|seat| &seat.tile),
            TaskHolder::Reader => None,
        }
    }

    /// The tile of task `id` in the running change, when a change is running and holds `id`.
    #[must_use]
    pub fn tile_of(&self, id: TaskId) -> Option<&crate::TileKey> {
        let slot = self.carrying.in_slot()?;
        slot.change
            .plan
            .tile_of(id, slot.tasks)
            .map(fair_schedule::PlanTile::key)
    }

    /// Whether task `task` of change `change` is still to be done: the change runs, and the task is neither accepted nor left unfinished.
    #[must_use]
    pub fn task_open(&self, change: ChangeId, task: TaskId) -> bool {
        let state = &self.carrying.state;
        matches!(&*state.slot, Slot::Running(running) if running.id == change)
            && state.tasks.state(task).is_some_and(|state| !state.closed())
    }

    /// Whether work is held for a resume.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.carrying.live.paused
    }

    /// HEAD as the host last saw it, none before the job started.
    #[must_use]
    pub fn head(&self) -> Option<&Head> {
        self.carrying.live.head.as_ref()
    }

    /// Whether any change began in the job.
    #[must_use]
    pub fn began(&self) -> bool {
        self.carrying.state.job.began()
    }

    /// The commits the edit's readings took, oldest first.
    #[must_use]
    pub fn taken(&self) -> Vec<OnLine> {
        self.carrying.state.edit.editing.taken()
    }

    /// The head the reader reads up to, while a reader opened on the span reads it.
    #[must_use]
    pub fn reading_to(&self) -> Option<&ViewCommit> {
        let Slot::Reading(reading) = &*self.carrying.state.slot else {
            return None;
        };
        (reading.opened)
            .then(|| reading.span.as_deref().map(UnreadSpan::to))
            .flatten()
    }
}

/// The slot's view, and the one handle each input moves the state through.
impl Carrying {
    /// The slot as status reads it.
    #[must_use]
    pub fn slot(&self) -> SlotView<'_> {
        SlotView { carrying: self }
    }

    /// The handle one input moves the state through: each of its moves takes it whole, so an input makes one move.
    pub fn mover(&mut self) -> Move<'_> {
        Move { carrying: self }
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
        let carrying = self.carrying;
        let mut next = Next::default();
        carrying.live.room = Some(room);
        carrying.live.paused = paused;
        carrying.live.head = Some(head);
        let state = &mut carrying.state;
        if state.job.ended {
            state.job.edit(&mut state.clock).ended = false;
        }
        if let Some(fresh) = fresh {
            fresh.sets(state);
        }
        if let Some(lost) = carrying.live.lost.take() {
            next.say(Said::Lost(lost));
        }
        if let Some(begun) = carrying.state.lands.flight.begun() {
            next.act(Action::Land(LandAsk::find(begun.clone())));
        }
        if !paused {
            carrying.reopen(&mut next);
            carrying.advance_audit();
        }
        carrying.answer(next)
    }

    /// The host saw HEAD, on the job branch at a commit or off it: called by the watcher when HEAD moves or a refused own land's checkout paths change ([`SlotView::refused_moved`]), on a poke, or after a stale land re-reads HEAD. It frees any refused own land, and asks the journal again of a land that did not come back.
    pub fn seen(self, head: Head) -> Next {
        let carrying = self.carrying;
        let mut next = Next::default();
        let state = &mut carrying.state;
        if let Flight::RefusedAt { .. } = &state.lands.flight {
            state.lands.edit(&mut state.clock).flight = Flight::Free;
        }
        carrying.live.head = Some(head);
        if let Flight::Unrestored(begun) = &carrying.state.lands.flight {
            next.act(Action::Land(LandAsk::find((**begun).clone())));
        }
        carrying.answer(next)
    }

    /// A read ended: its readout's move, and what follows. A readout made on a copy whose parts it read moved since is not taken, and the read is asked again while what it reads is still due.
    pub fn took(self, readout: SlotReadout) -> Next {
        self.carrying.took(readout)
    }

    /// The land under way ran, or the journal read it back: its kind's record step, saved in the move, and what follows.
    pub fn landed(self, ran: LandRan) -> Next {
        let next = self.carrying.land_ran(ran);
        self.carrying.answer(next)
    }

    /// A check's result was heard, evidence for `evidence`, which records it, cut to kilobytes, in the saved state. A task keeps its worker's newest whole result of each check while it works, and while its handed result waits a result that answers one of that result's asks, but for a run of its worker's own that a person stopped; once none of its asks runs, its judge is due again. A settle keeps the first of each check while it checks that tip, and the last of its asks heard owes the tip's evidence holding every result; a commit seen past the tip makes the settle moot. A result that says nothing of its tree leaves its ask waiting: the judge owes it again, and the settle asks it again at once. A result for what no longer stands is dropped.
    pub fn checked(self, evidence: CheckedFor, result: CheckResult) -> Next {
        let result = result.cut();
        let carrying = self.carrying;
        let mut next = Next::default();
        match evidence.0 {
            // A worker's own run without a verdict says nothing of the engine's where the engine asked for that check since, or where a person stopped it and the work is handed.
            Evidence::Worker(task)
                if result.outcome().no_verdict().is_some_and(|why| {
                    carrying.awaits_check(task, &result.check())
                        || (why == fair_base::NoVerdict::Stopped
                            && carrying.state.tasks.get(task).is_some_and(|run| {
                                matches!(run.state(), crate::TaskState::Handed { .. })
                            }))
                }) => {}
            Evidence::Worker(task) | Evidence::Task(task) => {
                carrying.task_checked(task, result, &mut next);
            }
            Evidence::Settle(tip) => {
                let matching = matches!(
                    &carrying.state.work.settle,
                    Settling::Checking { tip: at, .. } if *at == tip
                );
                if matching {
                    // A commit seen past the tip while the checks ran makes their settle moot: the tip settles again once the commit is read.
                    let moved = matches!(&carrying.live.head, Some(Head::On(head)) if *head != tip);
                    if moved {
                        carrying.unsettle();
                    } else if !result.outcome().of_tree() {
                        if let Settling::Checking { on, runs, docs, .. } =
                            &carrying.state.work.settle
                            && let Some(ask) = settle_asks(on, runs, docs)
                                .into_iter()
                                .find(|ask| ask.check() == result.check())
                        {
                            next.act(Action::Check(Checking::settle(tip, vec![ask])));
                        }
                    } else {
                        let first = matches!(
                            &carrying.state.work.settle,
                            Settling::Checking { on, runs, docs, heard, .. }
                                if settle_asks(on, runs, docs).iter().any(|ask| result.answers(ask))
                                    && !heard.iter().any(|had| had.check() == result.check())
                        );
                        if first {
                            let state = &mut carrying.state;
                            let work = state.work.edit(&mut state.clock);
                            let ordered = if let Settling::Checking {
                                on,
                                runs,
                                docs,
                                heard,
                                ..
                            } = &mut work.settle
                            {
                                heard.push(result);
                                let asks = settle_asks(on, runs, docs);
                                if asks.iter().all(|ask| heard.iter().any(|r| r.answers(ask))) {
                                    Some(
                                        asks.iter()
                                            .filter_map(|ask| {
                                                heard.iter().find(|r| r.answers(ask)).cloned()
                                            })
                                            .collect::<Vec<_>>(),
                                    )
                                } else {
                                    None
                                }
                            } else {
                                None
                            };
                            if let Some(heard) = ordered {
                                carrying.owe_own(BuildOf::settle(tip, heard));
                            }
                        }
                    }
                }
            }
        }
        carrying.answer(next)
    }

    /// The reader returned its reading, which waits in the state until a read checks it against the span and the design, as the hand-back it returns. Refused unless a span is being read.
    ///
    /// # Errors
    /// The state refuses the move.
    pub fn reading(
        self,
        given: Given<OnLine>,
    ) -> Result<(Next, crate::HandBack), Refused<Given<OnLine>>> {
        let carrying = self.carrying;
        let Some(of) = carrying.hand_reading(given.clone()) else {
            return Err(Refused::of(given, StateFound(StateFoundKind::EditClean)));
        };
        Ok((carrying.answer(Next::default()), of))
    }

    /// Asks again the check of the reading that waits: the slot moves, so its read is due.
    pub fn recheck_reading(self) -> Next {
        let carrying = self.carrying;
        let state = &mut carrying.state;
        if state.slot.given().is_some() {
            state.slot.edit(&mut state.clock);
        }
        carrying.answer(Next::default())
    }

    /// Save the preflighted draft while the worker still holds this task.
    pub fn stage_ties(self, task: TaskId, draft: fair_project::StatedTies) -> Next {
        let carrying = self.carrying;
        if carrying.draft(task).is_some() {
            carrying.stage_ties(task, draft);
        }
        carrying.answer(Next::default())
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
        let carrying = self.carrying;
        let of = carrying.hand(task, handed)?;
        Ok((carrying.answer(Next::default()), of))
    }

    /// A worker reported on `task`, which waits in the state until a read names it against the task's design, as the finding it returns; its outcome reaches the worker as a tell naming it.
    ///
    /// # Errors
    /// The state refuses the move: the change's tasks do not run, or the task's worker holds it not.
    pub fn reported(
        self,
        task: TaskId,
        report: Report<RowId>,
    ) -> Result<(Next, crate::FindingNumber), Refused<Report<RowId>>> {
        let carrying = self.carrying;
        let of = carrying.note_report(task, report)?;
        Ok((carrying.answer(Next::default()), of))
    }

    /// A seat's session or the reader's ended, could not launch, or was relaunched: a seat's task keeps the edits its worktree held and waits for a seat again on relaunch or sticks otherwise; the reader's span reopens on relaunch or drops for a person without pausing the job.
    pub fn session_ended(self, holder: TaskHolder, how: SessionEnd) -> Next {
        let carrying = self.carrying;
        let mut next = Next::default();
        match (holder, how) {
            (TaskHolder::Seat(seat), SessionEnd::Ended { kept, why }) => {
                carrying.seat_closed(seat, kept, crate::task::SeatClose::Ended(why), &mut next);
            }
            (
                TaskHolder::Seat(seat),
                SessionEnd::Relaunched {
                    kept,
                    model,
                    by,
                    why,
                    ran,
                },
            ) => {
                let close = crate::task::SeatClose::Relaunch { by, why, ran };
                carrying.seat_closed(seat, kept, close, &mut next);
                let state = &mut carrying.state;
                if model.is_some()
                    && let Slot::Running(change) = state.slot.edit(&mut state.clock)
                {
                    change.model = model;
                }
            }
            (TaskHolder::Seat(seat), SessionEnd::Unlaunched { why }) => {
                carrying.seat_closed(
                    seat,
                    None,
                    crate::task::SeatClose::Stick(StuckOn(StuckOnKind::Unlaunched { why })),
                    &mut next,
                );
            }
            (TaskHolder::Reader, SessionEnd::Relaunched { by, .. }) => {
                carrying.relaunch_reading(by);
            }
            (TaskHolder::Reader, SessionEnd::Unlaunched { why }) => {
                carrying.drop_reading_for_person(Some(why), &mut next);
            }
            (TaskHolder::Reader, SessionEnd::Ended { why, .. }) => {
                let error = SaidFailure::of(&CarryError(crate::error::Carried::ReaderEnded(why)));
                carrying.drop_reading_for_person(Some(error), &mut next);
            }
        }
        carrying.answer(next)
    }

    /// `by`, a person or the supervisor, decided one of the slot's decisions.
    ///
    /// # Errors
    /// The state refuses the move: no such decision is open, or `by` may not make the choice.
    pub fn decided(self, decided: Decided, by: Speaker) -> Result<Next, Refused<Decided>> {
        let carrying = self.carrying;
        let mut next = Next::default();
        if !decided.made_by(by) || (by.is_supervisor() && carrying.retries_for_person(&decided)) {
            return Err(Refused::of(
                decided,
                StateFound(StateFoundKind::PersonDecides),
            ));
        }
        if let Some(change) = decided.change()
            && let Err(found) = carrying.holds_change(change)
        {
            return Err(Refused::of(decided, found));
        }
        if let Some(commit) = decided.edit()
            && let Err(found) = carrying.holds_edit(commit)
        {
            return Err(Refused::of(decided, found));
        }
        match &decided {
            Decided::Rebuild { .. } => {
                if let Err(found) = carrying.rebuild() {
                    return Err(Refused::of(decided, found));
                }
            }
            Decided::SetAside { .. } => {
                if let Err(found) = carrying.set_aside(&mut next) {
                    return Err(Refused::of(decided, found));
                }
            }
            Decided::GoOn { task, .. } => match carrying.go_on(*task) {
                Ok(Some(seat)) => next.act(Action::Seat(SeatMove::Tell {
                    to: TaskHolder::Seat(seat),
                    tell: Tell::GoOn,
                })),
                Ok(None) => {}
                Err(found) => return Err(Refused::of(decided, found)),
            },
            Decided::Retry { task, model, .. } => {
                if let Err(found) = carrying.retry(*task, RetryFrom::SavedEdits, model.clone()) {
                    return Err(Refused::of(decided, found));
                }
            }
            Decided::StartOver { task, model, .. } => {
                if let Err(found) = carrying.retry(*task, RetryFrom::Steps, model.clone()) {
                    return Err(Refused::of(decided, found));
                }
            }
            Decided::Drop { .. } => match carrying.drop_change() {
                Ok((change, seats)) => {
                    told(&mut next, &seats, TaskEnded::Dropped);
                    next.say(Said::Dropped(change));
                }
                Err(found) => return Err(Refused::of(decided, found)),
            },
            Decided::LandAccepted { .. } => match carrying.land_accepted() {
                Ok((change, seats)) => {
                    told(&mut next, &seats, TaskEnded::LandsAccepted);
                    next.say(Said::LandsAccepted(change));
                }
                Err(found) => return Err(Refused::of(decided, found)),
            },
            Decided::RevertEdit { .. } => {
                carrying.owe_own(BuildOf::Revert);
            }
            Decided::Continue { .. } => {
                if let Err(found) = carrying.continue_cascade() {
                    return Err(Refused::of(decided, found));
                }
            }
            Decided::FollowAgain { path } => {
                if !carrying.state.work.departs.contains_key(path) {
                    return Err(Refused::of(
                        decided,
                        StateFound(StateFoundKind::NoDeparture),
                    ));
                }
                let state = &mut carrying.state;
                let work = state.work.edit(&mut state.clock);
                work.departs.remove(path);
                work.followed.remove(path);
                carrying.unsettle();
            }
            Decided::Agree { row, why } | Decided::Refuse { row, why } => {
                let agrees = matches!(decided, Decided::Agree { .. });
                if let Err(found) = carrying.answer_unchanged(row, why, agrees) {
                    return Err(Refused::of(decided, found));
                }
            }
            Decided::CloseOutdated { rows, why } => {
                if let Err(found) = carrying.close_outdated(rows, why) {
                    return Err(Refused::of(decided, found));
                }
            }
            Decided::Investigate { mismatch } | Decided::LetStand { mismatch } => {
                if let Err(found) = carrying.mismatch_decided(*mismatch, &decided) {
                    return Err(Refused::of(decided, found));
                }
            }
        }
        Ok(carrying.answer(next))
    }

    /// A person cancels what runs: the reading is dropped, or the change in the slot set aside, as the move says.
    ///
    /// # Errors
    /// The state refuses the move: nothing runs.
    pub fn cancel(self) -> Result<Next, Refused<()>> {
        let carrying = self.carrying;
        let mut next = Next::default();
        if matches!(*carrying.state.slot, Slot::Reading(_)) {
            let opened = matches!(&*carrying.state.slot, Slot::Reading(reading) if reading.opened);
            carrying.drop_reading();
            if opened {
                next.act(Action::Seat(SeatMove::Tell {
                    to: TaskHolder::Reader,
                    tell: Tell::Ended(TaskEnded::SetAside),
                }));
            }
            next.say(Said::ReadingDropped);
        } else {
            carrying
                .set_aside(&mut next)
                .map_err(|found| Refused::of((), found))?;
        }
        Ok(carrying.answer(next))
    }

    /// A call owes a run, behind any run a call owed before it, which plans before the look reads a person's commits. Returns the owed id directly beside the move's answer.
    pub fn run(self, rerun: Rerun) -> (crate::OwedId, Next) {
        let carrying = self.carrying;
        let next = Next::default();
        let id = carrying.state.edit_owed().call_run(rerun);
        (id, carrying.answer(next))
    }

    /// A call owes a pass read, or reads an owed pass again in its place, and returns its owed id beside the move's answer.
    pub fn run_pass(self) -> (crate::OwedId, Next) {
        let carrying = self.carrying;
        let id = carrying.owe_pass();
        (id, carrying.answer(Next::default()))
    }

    /// A call owes the job work, which waits in the state from this move on. An override's outcome is said in the same answer.
    ///
    /// # Errors
    /// The state refuses the move: an override of a commit whose edit's change is landing.
    pub fn owe(self, owe: Owe) -> Result<Next, Refused<Owe>> {
        let carrying = self.carrying;
        let mut next = Next::default();
        match owe {
            Owe::Undo(change) => carrying.owe_own(BuildOf::Undo(change)),
            Owe::Override(read) => match carrying.override_reading(&mut next, read) {
                Ok(overrode) => next.say(Said::Overridden(overrode)),
                Err((read, found)) => return Err(Refused::of(Owe::Override(*read), found)),
            },
            Owe::Rows(notes) => carrying.owe_rows(notes),
            Owe::Pass => {
                let _ = carrying.owe_pass();
            }
            Owe::Extend => match carrying.extend() {
                Ok((change, commits)) => next.say(Said::Extended { change, commits }),
                Err(found) => return Err(Refused::of(Owe::Extend, found)),
            },
        }
        Ok(carrying.answer(next))
    }

    /// The host holds new work, or lets it go: while work is held, no read starts the slot's work or lands a change or drop, even one asked before the pause; resuming also clears a dropped reading's spent look so it can retry at the same HEAD, and reopens each seat that holds a task when leaving pause.
    pub fn pause(self, on: bool) -> Next {
        let carrying = self.carrying;
        let mut next = Next::default();
        let resumed = carrying.live.paused && !on;
        carrying.live.paused = on;
        if !on {
            carrying.live.spent.clear_dropped_reading();
        }
        if resumed {
            carrying.reopen(&mut next);
            carrying.advance_audit();
        }
        carrying.answer(next)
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
        let carrying = self.carrying;
        let Some(run) = carrying.state.reviews.of(review) else {
            return Err(crate::ReviewRefused::Ended);
        };
        let closes_nothing = run.change().is_some();
        match taken.0 {
            Taken::Opens(note) => carrying.owe_rows(vec![note]),
            Taken::Closes(key, reason) => {
                if closes_nothing {
                    return Err(crate::ReviewRefused::WhileChange);
                }
                carrying.owe_closes(vec![(key, reason)]);
            }
        }
        Ok(carrying.answer(Next::default()))
    }

    /// The review that runs as `review` ended, with its reviewer's end, or unfinished as none: its closes wait for a rows commit, what it says is wrong at a mismatch is written again or waits on a person, and a finished one moves the next range's start. The review leaves the reviews.
    ///
    /// # Errors
    /// No review runs as `review`, a review of a running change ends closing a row, or its answers are not to the mismatches it was asked about.
    pub fn review_ended(
        self,
        review: ReviewerId,
        end: Option<ReviewEnd>,
    ) -> Result<Next, crate::ReviewRefused> {
        let carrying = self.carrying;
        let Some(run) = carrying.state.reviews.of(review) else {
            return Err(crate::ReviewRefused::Ended);
        };
        let closes_nothing = run.change().is_some();
        let closing = end.as_ref().is_some_and(|end| !end.closes.is_empty());
        if closes_nothing && closing {
            return Err(crate::ReviewRefused::WhileChange);
        }
        let asked = run.mismatches().clone();
        if let Some(end) = &end
            && let Some(why) = answer_refused(&asked, &end.mismatches)
        {
            return Err(crate::ReviewRefused::Answers(why));
        }
        let state = &mut carrying.state;
        state
            .reviews
            .edit(&mut state.clock)
            .finish_running(end.is_some());
        let mut next = Next::default();
        let answers = end.map(|ReviewEnd { closes, mismatches }| {
            carrying.owe_closes(closes);
            mismatches
        });
        carrying.mismatches_judged(&asked, answers, &mut next);
        Ok(carrying.answer(next))
    }

    /// Queues a prepared review to launch inside the engine's room once room is free; returns its reviewer id, or `None` when a review already runs or waits.
    pub fn begin_review(self, ask: ReviewAsk) -> (Option<ReviewerId>, Next) {
        let carrying = self.carrying;
        let state = &mut carrying.state;
        let id = state.reviews.edit(&mut state.clock).queue(ask);
        (id, carrying.answer(Next::default()))
    }

    /// Marks what `ask` reads as read when it is a next range that had nothing to review, so no later pass reads it again.
    pub fn review_read(self, ask: &ReviewAsk) -> Next {
        let carrying = self.carrying;
        let state = &mut carrying.state;
        state.reviews.edit(&mut state.clock).mark_read(ask);
        carrying.answer(Next::default())
    }

    /// Records that an event up to `heard` needs the supervisor, queuing a launch when absent.
    pub fn need_supervisor(self, heard: Option<u64>) -> Next {
        let carrying = self.carrying;
        let state = &mut carrying.state;
        state.supervising.edit(&mut state.clock).need(heard);
        carrying.answer(Next::default())
    }

    /// Marks the launched supervisor as observed running.
    pub fn supervisor_alive(self) -> Next {
        let carrying = self.carrying;
        let state = &mut carrying.state;
        if !state.supervising.is_alive() {
            state.supervising.edit(&mut state.clock).alive();
        }
        carrying.answer(Next::default())
    }

    /// Ends the supervisor session, holding it on `held` when lost before observed running.
    pub fn supervisor_ended(self, held: Option<u64>) -> Next {
        let carrying = self.carrying;
        let state = &mut carrying.state;
        state.supervising.edit(&mut state.clock).ended(held);
        carrying.answer(Next::default())
    }

    /// Releases a held supervisor so the next event that needs one may launch it.
    pub fn supervisor_released(self) -> Next {
        let carrying = self.carrying;
        let state = &mut carrying.state;
        state.supervising.edit(&mut state.clock).release();
        carrying.answer(Next::default())
    }

    /// `finish` ends the job: refused while a land runs; else every session's task ends, the reader's too, every seat retires, and the change in the slot goes with no land, returned directly beside the move's answer.
    ///
    /// # Errors
    /// The state refuses the move.
    pub fn finish(self) -> Result<(Option<ChangeId>, Next), Refused<()>> {
        let carrying = self.carrying;
        if carrying.state.lands.flight.begun().is_some() {
            return Err(Refused::of((), StateFound(StateFoundKind::Landing)));
        }
        let mut next = Next::default();
        if matches!(&*carrying.state.slot, Slot::Reading(reading) if reading.opened) {
            next.act(Action::Seat(SeatMove::Tell {
                to: TaskHolder::Reader,
                tell: Tell::Ended(TaskEnded::Finished),
            }));
        }
        let holding: Vec<SeatId> = (carrying.state.seats.iter())
            .filter_map(|(seat, _)| carrying.task_of(seat).map(|_| seat))
            .collect();
        told(&mut next, &holding, TaskEnded::Finished);
        let dropped = carrying.in_slot().map(|slot| slot.change.id);
        carrying.clear_slot();
        let state = &mut carrying.state;
        for seat in state.seats.close_all() {
            next.act(Action::Seat(SeatMove::Free(seat)));
        }
        if state.reviews.busy() {
            state.reviews.edit(&mut state.clock).clear_active();
        }
        if state.supervising.waiting() || state.supervising.active() {
            state.supervising.edit(&mut state.clock).clear_active();
        }
        state.job.edit(&mut state.clock).ended = true;
        next.say(Said::Ended {
            tip: state.tip().cloned(),
            dropped,
        });
        Ok((dropped, next))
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
        let state = &mut self.state;
        let Some(open) = (state.work.unchanged.iter()).find(|open| open.id() == *row) else {
            return Err(StateFound(StateFoundKind::NoUnchanged));
        };
        let stamps_at = open.unchanged().filter(|_| agrees);
        let waiting = state.waiting.edit(&mut state.clock);
        waiting.close(vec![(row.clone(), why.clone())]);
        if let Some((node, fold)) = stamps_at {
            waiting.agree(node, fold);
        }
        let work = state.work.edit(&mut state.clock);
        work.unchanged.retain(|open| open.id() != *row);
        self.unsettle();
        Ok(())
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
        let state = &mut self.state;
        let outdated = |id: &RowId| state.work.outdated.iter().any(|row| row.id() == *id);
        if rows.is_empty() || !rows.iter().all(outdated) {
            return Err(StateFound(StateFoundKind::NoOutdated));
        }
        let closes = rows.iter().map(|row| (row.clone(), why.clone())).collect();
        state.waiting.edit(&mut state.clock).close(closes);
        let work = state.work.edit(&mut state.clock);
        work.outdated.retain(|open| !rows.contains(&open.id()));
        self.unsettle();
        Ok(())
    }

    /// Each seat that holds a working task opens again: a session on it starts the task; a seat whose task's result already waits to be judged is left for its judge.
    fn reopen(&self, next: &mut Next) {
        let holding: Vec<(SeatId, TaskId)> = (self.state.seats.iter())
            .filter_map(|(seat, _)| Some((seat, self.task_of(seat)?)))
            .filter(|(_, task)| {
                matches!(
                    self.state.tasks.state(*task),
                    Some(crate::TaskState::Working { .. })
                )
            })
            .collect();
        for (seat, task) in holding {
            if let Some(start) = self.start_of(task, seat) {
                next.act(Action::Seat(SeatMove::Open(Start::Task(start))));
            }
        }
    }

    /// What the session of `seat` needs to take the task it holds, from the state as it stands; none while it holds none.
    #[must_use]
    pub fn task_start(&self, seat: SeatId) -> Option<TaskStart> {
        self.start_of(self.task_of(seat)?, seat)
    }

    /// Whether `seat` holds a task of the running change, and whether that task is currently working (`Some(true)`) or in another state (`Some(false)`); `None` when `seat` holds no task.
    #[must_use]
    pub fn seat_holding(&self, seat: SeatId) -> Option<bool> {
        let task = self.task_of(seat)?;
        let state = self.state.tasks.state(task)?;
        Some(matches!(state, crate::TaskState::Working { .. }))
    }

    /// Whether the task `seat` holds has a result handed back that waits to be judged.
    #[must_use]
    pub fn seat_judged(&self, seat: SeatId) -> bool {
        let state = self
            .task_of(seat)
            .and_then(|task| self.state.tasks.state(task));
        matches!(state, Some(crate::TaskState::Handed { .. }))
    }

    /// Whether the engine allows the host to relaunch `holder`'s session: [`Relaunch::Allowed`] when it holds unreturned work under [`HOST_RELAUNCHES`] and its close would not make [`UNSUBMITTED_SESSIONS`] in a row with no submit, [`Relaunch::WaitsOnPerson`] when its task waits on an `Uncarried` decision, and [`Relaunch::Exhausted`] otherwise.
    #[must_use]
    pub fn relaunch(&self, holder: TaskHolder) -> Relaunch {
        match holder {
            TaskHolder::Seat(seat) => {
                let Some(task) = self.task_of(seat) else {
                    return Relaunch::Exhausted;
                };
                let Some(run) = self.state.tasks.get(task) else {
                    return Relaunch::Exhausted;
                };
                if run.uncarried.is_some() {
                    return Relaunch::WaitsOnPerson;
                }
                if matches!(run.state(), crate::TaskState::Working { .. })
                    && run.relaunches < HOST_RELAUNCHES
                    && !run.unsubmitted_at_bound(seat)
                {
                    Relaunch::Allowed
                } else {
                    Relaunch::Exhausted
                }
            }
            TaskHolder::Reader => match &*self.state.slot {
                Slot::Reading(reading)
                    if reading.given.is_none() && reading.relaunches < HOST_RELAUNCHES =>
                {
                    Relaunch::Allowed
                }
                _ => Relaunch::Exhausted,
            },
        }
    }

    /// The slot frees, and the change in it, what it accepted and its tasks go with it.
    pub(crate) fn clear_slot(&mut self) {
        self.live.checks_asked.clear();
        let state = &mut self.state;
        if matches!(*state.slot, Slot::Free) {
            return;
        }
        *state.slot.edit(&mut state.clock) = Slot::Free;
        if state.accepts.accepted.is_some() {
            *state.accepts.edit(&mut state.clock) = crate::change::Accepts::default();
        }
        state.tasks = crate::task::Tasks::default();
    }

    /// Whether the engine asked for the check `check` of `task` and has yet to hear of it.
    fn awaits_check(&self, task: TaskId, check: &fair_run::CheckId) -> bool {
        (self.live.checks_asked.get(&task))
            .is_some_and(|asks| asks.iter().any(|ask| ask.check() == *check))
    }

    /// Applies a check result heard for `task`: records it when it answers the task's work or waiting result, retries a transient no-verdict up to [`crate::CHECK_RETRIES`] times, or sticks the task once retries are exhausted so it does not loop.
    fn task_checked(&mut self, task: TaskId, result: CheckResult, next: &mut Next) {
        let mut empty = false;
        let mut asked = None;
        if let Some(asks) = self.live.checks_asked.get_mut(&task)
            && let Some(at) = asks.iter().position(|ask| ask.check() == result.check())
        {
            asked = Some(asks.remove(at));
            empty = asks.is_empty();
        }
        if empty {
            self.live.checks_asked.remove(&task);
        }
        let asked_answers = asked.as_ref().is_some_and(|ask| result.answers(ask));
        if let Some(ask) = asked
            && let Some(why) = result.outcome().no_verdict()
        {
            let check = result.check();
            if why.retries()
                && self.state.tasks.get(task).is_some_and(|run| {
                    run.state().can_stick()
                        && run.check_retries.get(&check).copied().unwrap_or(0)
                            < crate::CHECK_RETRIES
                })
            {
                let state = &mut self.state;
                state.tasks.update(task, &mut state.clock, |run| {
                    let count = run.check_retries.entry(check).or_insert(0);
                    *count = count.saturating_add(1);
                });
                self.live
                    .checks_asked
                    .entry(task)
                    .or_default()
                    .push(ask.clone());
                next.act(Action::Check(Checking::task(task, vec![ask])));
                return;
            }
            if why.is_lost() {
                let words: fair_lang::FindingWords = fair_base::said!(
                    &fair_base::CitedText::<fair_lang::FindingCites>::new()
                        .text("Check ")
                        .text(&result.check().to_string())
                        .text(" gave ")
                        .text(&result.outcome().to_string())
                );
                self.stick(
                    task,
                    StuckOn(StuckOnKind::Judged(vec![words.widen()])),
                    next,
                );
                return;
            }
        }
        let state = &mut self.state;
        let record = state.tasks.get(task).is_some_and(|run| {
            run.would_record(&result)
                || (asked_answers
                    && result.outcome().of_tree()
                    && matches!(
                        run.state(),
                        crate::TaskState::Handed { .. } | crate::TaskState::Settled { .. }
                    ))
        });
        if record {
            state.tasks.update(task, &mut state.clock, |run| {
                run.record_check(result);
            });
        }
    }
    /// Whether `change` is the change the slot holds, running, dropped or conflicted: a choice on another change is refused.
    fn holds_change(&self, change: ChangeId) -> Result<(), StateFound> {
        match &*self.state.slot {
            Slot::Running(held) | Slot::Dropped(held) | Slot::Conflicted { change: held, .. }
                if held.id == change =>
            {
                Ok(())
            }
            Slot::Free
            | Slot::Reading(_)
            | Slot::Running(_)
            | Slot::Dropped(_)
            | Slot::Conflicted { .. } => Err(StateFound(StateFoundKind::OtherChange(change))),
        }
    }

    /// The first commit of the edit under way, preferring a person's commit when any.
    fn edit_first(&self) -> Option<OnLine> {
        let editing = &self.state.edit.editing;
        (editing.persons().into_iter().next()).or_else(|| editing.taken().into_iter().next())
    }

    /// Whether `commit` is the first commit of the edit under way: a choice meant for an earlier edit is refused.
    fn holds_edit(&self, commit: &OnLine) -> Result<(), StateFound> {
        match self.edit_first() {
            None => Err(StateFound(StateFoundKind::EditClean)),
            Some(first) if first == *commit => Ok(()),
            Some(_) => Err(StateFound(StateFoundKind::OtherEdit(commit.clone()))),
        }
    }

    /// Owes `own` behind the land in flight, once.
    pub(crate) fn owe_own(&mut self, own: BuildOf) {
        let state = &mut self.state;
        if !state.lands.owed.contains(&own) {
            state.lands.edit(&mut state.clock).owed.push(own);
        }
    }

    /// Every decision the state waits on: a conflicted land, each stuck task, each edit a worker could not carry, a cascade's blast, each output a person's edit moved last that still departs, and each mismatch no run clears.
    fn decisions(&self) -> Vec<Decision> {
        let state = &self.state;
        let mut decisions = Vec::new();
        if let Slot::Conflicted { change, paths, .. } = &*state.slot {
            decisions.push(Decision::Conflict {
                change: change.id,
                paths: paths.clone(),
            });
        }
        if let Some(slot) = self.in_slot() {
            let persons = state.edit.editing.persons();
            let reverts = slot
                .change
                .ask()
                .carries_edit()
                .then(|| self.edit_first())
                .flatten();
            let change = slot.change.id;
            for task in slot.tasks.deciding_ids() {
                let Some(run) = slot.tasks.get(task) else {
                    continue;
                };
                if let crate::TaskState::Stuck(on) = run.state() {
                    decisions.push(Decision::Stuck {
                        change,
                        task,
                        on: on.clone(),
                        reverts: reverts.clone(),
                        lands_accepted: slot.lands_accepted().is_ok(),
                    });
                }
                if let Some(row) = &run.uncarried {
                    decisions.push(Decision::Uncarried {
                        change,
                        task,
                        row: row.clone(),
                        commits: persons.clone(),
                        departures: run.departures.clone(),
                    });
                }
            }
        }
        decisions.extend(self.blast_decision());
        for (path, what) in &state.work.departs {
            decisions.push(Decision::Departs {
                path: path.clone(),
                what: what.clone(),
                commits: state.edit.editing.persons(),
            });
        }
        for row in &state.work.unchanged {
            decisions.push(Decision::Unchanged { row: row.clone() });
        }
        if !state.work.outdated.is_empty() {
            decisions.push(Decision::Outdated {
                rows: state.work.outdated.clone(),
            });
        }
        let waits = state.job.mismatches.with_person();
        decisions.extend(waits.map(|held| Decision::Mismatch {
            id: held.id,
            what: held.line,
            asked: held.asked,
        }));
        decisions
    }

    /// The room for sessions the runtime gives.
    pub(crate) fn room(&self) -> Option<Room> {
        self.live.room
    }

    /// The sessions running that hold no seat and take room: the reader and the running reviewer. The supervisor takes none.
    pub(crate) fn outside(&self) -> usize {
        let reader =
            usize::from(matches!(&*self.state.slot, Slot::Reading(reading) if reading.opened));
        let reviewer = usize::from(self.state.reviews.running().is_some());
        reader + reviewer
    }

    /// Applies a [`RoomMade`] verdict: queues `Free` actions for any evicted idle seats and returns whether room is now available.
    pub(crate) fn take_room(made: RoomMade, next: &mut Next) -> bool {
        match made {
            RoomMade::Open => true,
            RoomMade::Freed(seats) => {
                for seat in seats {
                    next.act(Action::Seat(SeatMove::Free(seat)));
                }
                true
            }
            RoomMade::Full => false,
        }
    }

    /// Opens a waiting supervisor, which takes no room, and a waiting review once `room` admits it.
    fn open_aside(&mut self, room: Room, next: &mut Next) {
        if self.state.supervising.waiting() {
            let state = &mut self.state;
            state.supervising.edit(&mut state.clock).launch();
            next.act(Action::Seat(SeatMove::Open(Start::Supervisor)));
        }
        if self.state.reviews.running().is_none() && self.state.reviews.waiting().is_some() {
            let made = self.make_room_beside(room);
            if Self::take_room(made, next) {
                let state = &mut self.state;
                if let Some(run) = state.reviews.edit(&mut state.clock).take_waiting() {
                    next.act(Action::Seat(SeatMove::Open(Start::Reviewer(run))));
                }
            }
        }
    }

    /// `next` with the seats the schedule gives within the room, any unasked settle checks after a restart, and every read now due.
    pub(crate) fn answer(&mut self, mut next: Next) -> Next {
        if self.state.job.ended {
            return next;
        }
        if !self.live.paused
            && let Some(room) = self.room()
        {
            self.open_aside(room, &mut next);
            for assignment in self.schedule(room) {
                match assignment {
                    Assignment::Open { task, seat } => {
                        let start = self.seated(task, seat);
                        next.act(Action::Seat(SeatMove::Open(Start::Task(start))));
                    }
                    Assignment::Give { task, seat } => {
                        let start = self.seated(task, seat);
                        next.act(Action::Seat(SeatMove::Give(start)));
                    }
                    Assignment::Free { seat } => next.act(Action::Seat(SeatMove::Free(seat))),
                }
            }
        }
        if !self.live.paused
            && let Settling::Checking {
                tip,
                on,
                runs,
                docs,
                heard,
            } = &self.state.work.settle
            && self.live.settling_asked.as_ref() != Some(tip)
            && !(self.state.lands.owed.iter())
                .any(|own| matches!(own, BuildOf::SettleChecks { at, .. } if at == tip))
            && !matches!(
                self.state.lands.flight.begun().map(|begun| &begun.leaving),
                Some(crate::job::Leaving::SettleChecks { at, .. }) if at == tip
            )
        {
            let tip = tip.clone();
            let moved = matches!(&self.live.head, Some(Head::On(head)) if *head != tip);
            if moved {
                self.unsettle();
            } else {
                let asks = settle_asks(on, runs, docs);
                let missing: Vec<CheckAsk> = (asks.iter())
                    .filter(|ask| !heard.iter().any(|result| result.answers(ask)))
                    .cloned()
                    .collect();
                if missing.is_empty() {
                    let ordered: Vec<CheckResult> = (asks.iter())
                        .filter_map(|ask| heard.iter().find(|r| r.answers(ask)).cloned())
                        .collect();
                    self.owe_own(BuildOf::settle(tip, ordered));
                } else {
                    self.live.settling_asked = Some(tip.clone());
                    next.act(Action::Check(Checking::settle(tip, missing)));
                }
            }
        }
        for read in self.due() {
            next.act(Action::Read(read));
        }
        next
    }
}

/// Tells each of `seats` its task ended as `why`.
pub(crate) fn told(next: &mut Next, seats: &[SeatId], why: TaskEnded) {
    for seat in seats {
        next.act(Action::Seat(SeatMove::Tell {
            to: TaskHolder::Seat(*seat),
            tell: Tell::Ended(why),
        }));
    }
}
