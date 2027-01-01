//! What the host shows a client of its own concepts: its status around the
//! engine's, its crew, its reviews, in-session driving and a worker's brief.
//! Each holds the owners' types for what the owners answer, the engine's
//! status and decisions, the checks' runs and results, the project's
//! commits, and adds only what the host itself holds. No view words
//! anything: the MCP edge renders it, and the binary prints a command's
//! value by its `Display`.

use std::path::PathBuf;

use fair_agent::{SessionId, Usage};
use fair_base::{RepoEntry, RepoPath};
use serde::{Deserialize, Serialize};

use crate::events::{Event, Told};
use crate::{EventId, HostMode, Returns, SlotId};

/// A host's status: the engine's part, with what only the host holds beside it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostStatus {
    /// How this host runs its tasks.
    #[serde(default)]
    pub mode: HostMode,
    /// The deliverables it works on, absent where it works on all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliverables: Option<crate::Active>,
    /// The engine's part: where the job stands, the change, the open decisions, the stale outputs and the commits the edit took.
    pub slot: fair_carry::SlotStatus,
    /// The question someone chose to wait on, which holds the job ahead of where the engine says it stands.
    pub asked: Option<EventId>,
    /// The session that reads the edit's commits, while one does.
    pub reading: Option<SessionId>,
    /// The workers the host holds.
    pub crew: Vec<CrewMember>,
    /// Checks running or queued, oldest first, as the pool holds them.
    pub checks: Vec<fair_run::CheckStatus>,
    /// The host's own events that still wait: a question or a stall.
    pub open: Vec<EventId>,
    /// The layers of the kinds of deliverable in use, which a run takes.
    pub layers: Vec<fair_lang::LayerName>,
    /// The commits of the job's lines that no reading has taken, oldest first.
    pub unread: Vec<fair_project::OnLine>,
    /// The open rows of the rows file at HEAD, counted.
    pub findings: fair_carry::RowCounts,
    /// The reviewer in its turn, which holds the next review back.
    pub reviewer: Option<ReviewerStatus>,
}

/// One worker the host holds, as its crew records it: the host keeps this value as its record, with no type beside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMember {
    /// Its session.
    pub session: SessionId,
    /// Its tile, when seated on one.
    pub tile: Option<fair_carry::TileKey>,
    /// Its task, when holding one.
    pub task: Option<fair_carry::TaskId>,
    /// Its worktree, when it has one.
    pub worktree: Option<PathBuf>,
    /// Its token usage, when reported.
    pub usage: Option<Usage>,
}

/// A reviewer in its turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewerStatus {
    /// Its session.
    pub id: SessionId,
    /// The tip or tree it reads.
    pub tip: fair_project::ReadCommit,
    /// When it launched, in seconds since the Unix epoch.
    pub started: u64,
}

/// What an event waits on: nothing, the engine's open decision it opened, or the host's own choices on it (a question, a stall, the supervisor's hold).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventWaits {
    /// It waits on nothing.
    Nothing,
    /// The engine's decision it opened, which the engine still waits on.
    Decision(fair_carry::Decision),
    /// The host's choices it still offers.
    Choices(Vec<crate::events::EventChoice>),
}

impl EventWaits {
    /// Whether it waits on a choice or an answer.
    #[must_use]
    pub fn is_open(&self) -> bool {
        !matches!(self, EventWaits::Nothing)
    }

    /// The `decide` arguments a caller may send on event `id`.
    #[must_use]
    pub fn offers(&self, id: EventId) -> Vec<crate::calls::Decides> {
        match self {
            EventWaits::Nothing => Vec::new(),
            EventWaits::Decision(decision) => (decision.offers().into_iter())
                .map(crate::calls::Decides::Engine)
                .collect(),
            EventWaits::Choices(choices) => (choices.iter())
                .map(|choice| crate::calls::Decides::Event {
                    id,
                    choice: choice.clone(),
                })
                .collect(),
        }
    }
}

/// What `show` gives for each kind of id.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Details {
    /// An event the log holds, with what it waits on.
    Event {
        /// The event.
        event: Event,
        /// What it waits on.
        waits: EventWaits,
        /// Each choice open on it now, as the `decides` that `decide` takes.
        #[serde(default, skip_serializing_if = "<[_]>::is_empty")]
        decides: Box<[crate::calls::Decides]>,
    },
    /// An event a compact dropped.
    Compacted(EventId),
    /// The running change, with the session on each task's seat.
    Change {
        /// The engine's change.
        change: fair_carry::ChangeDetails,
        /// The session on each task's seat.
        seated: Vec<(fair_carry::TaskId, SessionId)>,
        /// What starting each stuck task over would discard. Retry preserves it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        recovery: Vec<fair_carry::Recovery>,
    },
    /// A change that landed, with the commit it landed as.
    Landed {
        /// The change.
        change: fair_carry::ChangeId,
        /// Its land's commit.
        landed: fair_project::ViewCommit,
    },
    /// A worker the host holds.
    Worker(CrewMember),
    /// One page of the open rows.
    Rows(fair_carry::RowsPage),
}

impl Details {
    /// The event `event`, which waits on `waits`, with each choice open on it.
    #[must_use]
    pub fn of_event(event: Event, waits: EventWaits) -> Details {
        Details::Event {
            decides: waits.offers(event.id()).into(),
            event,
            waits,
        }
    }

    /// What an event it shows waits on, none for any other kind.
    #[must_use]
    pub fn event_waits(&self) -> Option<&EventWaits> {
        match self {
            Details::Event { waits, .. } => Some(waits),
            Details::Compacted(_)
            | Details::Change { .. }
            | Details::Landed { .. }
            | Details::Worker(_)
            | Details::Rows(_) => None,
        }
    }
}

/// What a `run` started: a change, or none yet, while the run waits on commits to read or a pass first reads the code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ran {
    /// A change began.
    Began(fair_carry::ChangeId),
    /// No change began yet.
    Waits,
}

/// The reply to a check run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckReply {
    /// The check ran: the run the host numbered, none for a design check only the engine asked, and its result.
    Ran {
        /// The run.
        run: Option<fair_run::RunNumber>,
        /// Its result.
        result: fair_run::CheckResult,
    },
    /// The check still waits or runs, as its run stands in the pool, and the feed reports the result.
    Queued(fair_run::CheckStatus),
}

/// What a session that serves an in-session host does next, as `step` finds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NextStep {
    /// Do this task in its workspace, then submit it: the task the crew's serving seat holds.
    Task {
        /// The task, none for the reading.
        task: Option<fair_carry::TaskId>,
        /// The worktree the task is done in.
        workspace: PathBuf,
        /// The task's brief.
        brief: Box<Brief>,
    },
    /// The step gives no task: the job stands so, as the engine says, held first by the question someone chose to wait on when `asked`.
    Stands {
        /// Where the job stands.
        stands: fair_carry::JobStands,
        /// The question someone chose to wait on.
        asked: Option<EventId>,
    },
}

/// The reply to `step`, which the host gives once a task is ready or its bound passes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepReply {
    /// What to do next.
    pub next: NextStep,
    /// The events raised since the last step, oldest first.
    pub events: Vec<Event>,
    /// What the job told the holder of the task the session works since the last step, oldest first.
    pub told: Vec<Told>,
    /// The events that still wait on a choice or an answer: the host's own, and those that opened an engine decision still open.
    pub open: Vec<EventId>,
}

/// What `finish` did: the workers it retired, the running change it dropped, and in tooled mode what became of the job's design.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finished {
    /// The sessions it retired.
    pub retired: Vec<SessionId>,
    /// The running change it dropped, which does not land.
    pub dropped: Option<fair_carry::ChangeId>,
    /// What a tooled finish did with the job's design, none in native mode.
    pub design: Option<fair_project::DesignFinished>,
}

/// What `review` with a reviewer did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reviewing {
    /// A fresh reviewer reads the range.
    Launched {
        /// Its session.
        reviewer: SessionId,
        /// The commit the range starts after.
        from: fair_project::ReadCommit,
        /// The tip or tree it reads.
        to: fair_project::ReadCommit,
    },
    /// An external host opened a reviewer slot awaiting `bind`.
    Open {
        /// The reviewer slot identifier (`review1`).
        slot: SlotId,
        /// The commit the range starts after.
        from: fair_project::ReadCommit,
        /// The tip or tree it reads.
        to: fair_project::ReadCommit,
    },
    /// A reviewer still in its turn reads a range, which holds the next review back until it ends.
    Running {
        /// Its session.
        reviewer: SessionId,
        /// The tip or tree it reads.
        to: fair_project::ReadCommit,
    },
    /// A reviewer already read the range's end, and its review did not fail.
    Read {
        /// The end.
        to: fair_project::ReadCommit,
    },
}

/// What a dry run of the import that commits or a diff would cause raises, imports and changes, with nothing written.
#[derive(Debug, Serialize, Deserialize)]
pub struct DryRun {
    /// The rows it would open at once.
    pub findings: Vec<fair_carry::Row>,
    /// The outputs the running change writes that it changes, so the change runs again on top of it.
    pub runs_again: Vec<RepoPath>,
    /// The outputs an import would adopt.
    pub imports: Vec<RepoEntry>,
    /// The carried outputs it changes, each with whether the change removes it.
    pub rewrites: Vec<(RepoPath, bool)>,
    /// How the code it changes departs from the design's copy, as each output's layer says.
    pub departures: Vec<fair_carry::Departing>,
}

/// What `review` gave: a dry run, or what became of a reviewer.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewReply {
    /// A dry run of a revision or a diff.
    DryRun(DryRun),
    /// A reviewer of a range.
    Reviewer(Reviewing),
}

/// What `brief` gives: a worker's task, or a reviewer's range and inputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brief {
    /// A task of a seat or the reading.
    Task(TaskBrief),
    /// A review of a range.
    Review(ReviewBrief),
}

/// A task's brief: the layer's rendered brief, with what the host knows of the worker's workspace and questions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskBrief {
    /// The checkout already assigned to the worker, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<std::path::PathBuf>,
    /// How the worker hands its task back.
    pub returns: Returns,
    /// The engine's brief text.
    pub task: fair_carry::BriefText,
    /// Whether the workspace was reset to the task's input.
    pub reset: bool,
    /// Whether the workspace keeps a previous worker's edits.
    pub kept: bool,
    /// Whether the task carries back to the design or works on it, and may call the design tool.
    pub design: bool,
    /// The questions asked on the task that were answered or still wait, oldest first.
    pub questions: Vec<BriefQuestion>,
}

/// A question a brief shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefQuestion {
    /// Its event.
    pub id: EventId,
    /// The question, in the words of the worker that asked.
    pub question: fair_base::SentWords,
    /// The answer, none while it waits for one.
    pub answer: Option<fair_base::SentWords>,
}

/// A reviewer's brief: its range, and what it reads of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewBrief {
    /// The running change, when reviewing its accepted results.
    pub running: Option<fair_carry::ChangeId>,
    /// The commit the range starts after.
    pub from: fair_project::ReadCommit,
    /// The tip or tree it reads.
    pub to: fair_project::ReadCommit,
    /// The job's fork commit.
    pub fork: fair_project::ViewCommit,
    /// The mismatches the review is asked about, each as the run that found it says it: with any, they are all it judges.
    pub mismatches: Vec<(fair_carry::MismatchId, String)>,
    /// The files changed in the range.
    pub changed: Vec<fair_project::Stat>,
    /// The range's commit messages.
    pub messages: Vec<fair_project::CommitMessage>,
    /// The decision log and settle events.
    pub decisions: Vec<Event>,
    /// The open rows on what the range changes.
    pub rows: Vec<fair_carry::Row>,
    /// The reviewer view of how the range changes the design.
    pub design: fair_lang::FindingWords,
}

/// One job in reach of a session: its hash, its checkout and where its host stands to the session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedJob {
    /// Its job hash.
    pub hash: fair_base::JobHash,
    /// Its checkout path.
    pub root: PathBuf,
    /// Where its host stands to this session.
    pub host: JobHost,
}

impl ListedJob {
    /// The job of the checkout `root`, whose host stands to the session as `host`.
    #[must_use]
    pub fn new(root: &fair_base::Resolved, host: JobHost) -> ListedJob {
        ListedJob {
            hash: fair_base::JobHash::of(root),
            root: root.to_path_buf(),
            host,
        }
    }
}

/// The jobs `jobs`, as the plugin's server found them.
impl FromIterator<ListedJob> for JobsInReach {
    fn from_iter<I: IntoIterator<Item = ListedJob>>(jobs: I) -> JobsInReach {
        JobsInReach(jobs.into_iter().collect())
    }
}

/// Where a job stands to a session that lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobHost {
    /// The session serves its host.
    ServedHere,
    /// The session joined the host another serves.
    JoinedHere,
    /// Another session serves its host.
    ServedElsewhere,
    /// Its host restarts on a new build.
    Restarting,
    /// The session that served its host ended, and its workers are parked.
    Parked,
    /// No host runs.
    NotStarted,
    /// Its socket failed, so whether a host runs is not known.
    Unreached,
}

/// The jobs in reach of a session, as the plugin's server finds them: the reply of `jobs`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobsInReach(pub Vec<ListedJob>);

/// What kind of work an open or active external slot performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    /// A seat task (code, doc, or carry-back).
    Task,
    /// A commit reading task.
    Reader,
    /// A review task.
    Reviewer,
}

impl SlotKind {
    /// How a worker of this slot kind hands its work back.
    #[must_use]
    pub const fn returns(self) -> crate::Returns {
        match self {
            SlotKind::Task => crate::Returns::Result,
            SlotKind::Reader => crate::Returns::Read,
            SlotKind::Reviewer => crate::Returns::Review,
        }
    }
}

/// An open work slot ready to be bound by an external orchestrator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSlot {
    /// The slot identifier (`s0`, `reader1`, or `review1`).
    pub slot: SlotId,
    /// The kind of work this slot performs.
    pub kind: SlotKind,
    /// The tile key for seat tasks; none for readers and reviewers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<fair_carry::TileKey>,
    /// The requested model tier, explicit model name, or runtime default.
    pub model: fair_carry::Model,
    /// File and git access rules for this slot.
    pub access: fair_agent::Access,
    /// The MCP tool names admitted for this slot's role.
    pub tools: Vec<String>,
    /// The host-owned worktree path assigned to this slot (created and reset when `bind` runs).
    pub worktree: PathBuf,
    /// Whether this slot loads project-level instruction files.
    pub project_instructions: bool,
    /// Whether this slot resumes kept edits from a prior worker.
    pub kept: bool,
}

/// One pending notice delivered to a bound external worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotNotice {
    /// Whether the orchestrator must wake or message the worker for this notice.
    pub wakes: bool,
    /// The structured host tell.
    pub told: Told,
}

/// A bound external worker that the host retired (for example after seat eviction, rotation, or completed reading/review).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetiredSlot {
    /// The slot the retired worker held.
    pub slot: SlotId,
    /// The retired worker session id.
    pub worker: SessionId,
}

/// A currently bound external worker slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSlot {
    /// The slot identifier.
    pub slot: SlotId,
    /// The bound worker session id.
    pub worker: SessionId,
    /// The kind of work this slot performs.
    pub kind: SlotKind,
    /// Whether this worker currently holds an active task, reading, or review (`false` when warm and idle).
    pub working: bool,
    /// The tile key for seat tasks; none for readers and reviewers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<fair_carry::TileKey>,
    /// The host-owned worktree path for this slot.
    pub worktree: PathBuf,
    /// Notices queued for this worker since the previous poll.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub told: Vec<SlotNotice>,
}

/// What `poll` returns to an external orchestrator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollReply {
    /// Where the job stands.
    pub stands: fair_carry::JobStands,
    /// Open slots awaiting `bind`.
    pub open_slots: Vec<OpenSlot>,
    /// Currently bound slots with any newly drained notices.
    pub active_slots: Vec<ActiveSlot>,
    /// Workers retired by the host since the previous poll.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired: Vec<RetiredSlot>,
    /// Events raised after the caller's `since` cursor, oldest first.
    pub events: Vec<Event>,
    /// Open events waiting on an orchestrator or person decision or answer.
    pub open_events: Vec<EventId>,
    /// The latest event id seen, to pass as `since` on the next `poll`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<EventId>,
    /// Number of checks currently running or queued.
    pub checks_running: usize,
    /// Counts of open rows at HEAD.
    pub findings: fair_carry::RowCounts,
}

/// What `bind` returns once a worker is bound to an open slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundReply {
    /// The bound slot identifier.
    pub slot: SlotId,
    /// The worker session id (minted or caller-supplied).
    pub worker: SessionId,
    /// The prepared worktree path for this worker.
    pub worktree: PathBuf,
    /// The rendered initial brief for this worker when requested with `include_brief: true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<Box<Brief>>,
}
