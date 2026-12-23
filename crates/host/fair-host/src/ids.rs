//! The name the host gives each session it launches, `fair-<job>-<who>`,
//! which names the session's worktree too: a seat's by the seat the schedule
//! minted, which no later seat takes, the reader's and a reviewer's by a
//! counter the crew saves.

use fair_agent::SessionName;
use fair_base::{JobHash, NameWord};
use fair_carry::{ChangeId, ReviewerId, SeatId, TaskHolder};
use fair_protocol::{Returns, SessionKind};

/// Whom a session of the job works for: a seat, the reader of an edit, a reviewer, the job's supervisor, or the serving session, the person's own session whose task calls act for the serving seat; with the job, its name. It shows, and is saved, as its payload's id, or its word, as the last step of the session's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Variants)]
#[variants(crate_tag, const_str, spelled(untagged, what = "session's worker"))]
pub(crate) enum Who {
    /// The session of a seat.
    Seat(SeatId),
    /// The reader of an edit, by the crew's count of readers.
    Reader(ReaderNo),
    /// A reviewer, by the engine's review id.
    Reviewer(ReviewerId),
    /// The job's supervisor.
    Supervisor,
    /// The serving session: the person's own session in a job whose tasks it does itself, which the crew holds in no seat.
    #[variants(name = "seat")]
    Serving,
}

/// An edit's reader by the crew's count of readers, `reader1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Numbered)]
#[numbered(prefix = "reader", what = "reader")]
pub(crate) struct ReaderNo(pub(crate) u64);

/// What the job launches to work a task holder's task.
pub(crate) trait HolderKind {
    /// The kind of session that works its task, whose row in the protocol says how the task is handed back: the one map from a task holder to a kind.
    fn kind(self) -> SessionKind;
}

impl HolderKind for TaskHolder {
    fn kind(self) -> SessionKind {
        match self {
            TaskHolder::Seat(_) => SessionKind::WORKER,
            TaskHolder::Reader => SessionKind::READER,
        }
    }
}

impl Who {
    /// The task holder the session stands for, whose task is its own: a seat's session its seat, a reader the reading, and none for a reviewer, the supervisor or the serving session, which holds no task of its own. The one map from whom a session works for to a task holder.
    pub(crate) fn holder(self) -> Option<TaskHolder> {
        match self {
            Who::Seat(seat) => Some(TaskHolder::Seat(seat)),
            Who::Reader(_) => Some(TaskHolder::Reader),
            Who::Reviewer(_) | Who::Supervisor | Who::Serving => None,
        }
    }

    /// The kind of session the job launched it as, as the job's record of its sessions names it and the protocol's lookup reads it: its holder's for a session that stands for one. The serving session is no launch, so it has none, and no lookup finds it.
    pub(crate) fn kind(self) -> Option<SessionKind> {
        match self {
            Who::Seat(_) | Who::Reader(_) => self.holder().map(HolderKind::kind),
            Who::Reviewer(_) => Some(SessionKind::REVIEWER),
            Who::Supervisor => Some(SessionKind::SUPERVISOR),
            Who::Serving => None,
        }
    }

    /// How the session hands its task back, which the end of its turn is owed, as its kind's row says; none for the supervisor and the serving session, a person's.
    pub(crate) fn returns(self) -> Option<Returns> {
        self.kind().and_then(SessionKind::returns)
    }

    /// What the session may do: its kind's access, and for the serving session, the one with no kind, the edits of the worktree it works its tasks in.
    pub(crate) fn access(self) -> fair_agent::Access {
        match self.kind() {
            Some(kind) => kind.access(),
            None => fair_agent::Access::EditsWorktree,
        }
    }

    /// The seat whose task the session's task calls act for, as `carrying` holds it now: the serving seat for the serving session, and its holder's seat for any other.
    pub(crate) fn seat(self, carrying: &fair_carry::Carrying) -> Option<SeatId> {
        match (self, self.holder()) {
            (Who::Serving, _) => crate::host::serving_seat(carrying),
            (_, Some(TaskHolder::Seat(seat))) => Some(seat),
            (_, Some(TaskHolder::Reader) | None) => None,
        }
    }

    /// Whether the session's task calls read the edit, as `carrying` holds it now: while the edit is read, the serving session's and those of the session that stands for the reading.
    pub(crate) fn reads(self, carrying: &fair_carry::Carrying) -> bool {
        let reading = carrying.slot().reading();
        match (self, self.holder()) {
            (Who::Serving, _) | (_, Some(TaskHolder::Reader)) => reading,
            (_, Some(TaskHolder::Seat(_)) | None) => false,
        }
    }

    /// Whether the session works the task of `holder`, so what the engine tells that holder reaches it: the serving session every task of its job, and any other the holder it stands for.
    pub(crate) fn works(self, holder: TaskHolder) -> bool {
        match self {
            Who::Serving => true,
            Who::Seat(_) | Who::Reader(_) | Who::Reviewer(_) | Who::Supervisor => {
                self.holder() == Some(holder)
            }
        }
    }

    /// Whether the host makes the session a checkout of its own where its runtime would give it the job's: a reviewer reads the tip it reviews, which nothing moves.
    pub(crate) fn reads_own_checkout(self) -> bool {
        matches!(self, Who::Reviewer(_))
    }

    /// The external protocol slot identifier for this worker target; none for supervisor or serving.
    pub(crate) fn slot_id(self) -> Option<fair_protocol::SlotId> {
        match self {
            Who::Seat(seat) => Some(fair_protocol::SlotId::Seat(seat)),
            Who::Reader(reader) => Some(fair_protocol::SlotId::Reader(reader.0)),
            Who::Reviewer(reviewer) => Some(fair_protocol::SlotId::Reviewer(reviewer)),
            Who::Supervisor | Who::Serving => None,
        }
    }

    /// Converts an external protocol slot identifier back to its host worker target.
    pub(crate) fn from_slot(slot: fair_protocol::SlotId) -> Who {
        match slot {
            fair_protocol::SlotId::Seat(seat) => Who::Seat(seat),
            fair_protocol::SlotId::Reader(no) => Who::Reader(ReaderNo(no)),
            fair_protocol::SlotId::Reviewer(reviewer) => Who::Reviewer(reviewer),
        }
    }

    /// The name of the session of the job `job`, `fair-<job>-<who>`, which names its worktree too, built of words as it shows; the one maker of a session's name.
    pub(crate) fn name(self, job: JobHash) -> SessionName {
        let who = match self {
            Who::Seat(seat) => NameWord::numbered(&seat),
            Who::Reader(reader) => NameWord::numbered(&reader),
            Who::Reviewer(reviewer) => NameWord::numbered(&reviewer),
            Who::Supervisor => fair_base::fixed!(NameWord, WhoTag::Supervisor.into_str()),
            Who::Serving => fair_base::fixed!(NameWord, WhoTag::Serving.into_str()),
        };
        let job = fair_base::fixed!(NameWord, "fair").dashed(&NameWord::from(job));
        SessionName::from(job.dashed(&who))
    }
}

/// A task named with its change, `c3/t1`, so the crew records which task a session last briefed or reset to. It is saved as its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Spelled)]
#[spelled(sep = "/", what = "task")]
pub(crate) struct TaskRef {
    /// The change.
    pub(crate) change: ChangeId,
    /// The task in it.
    pub(crate) task: fair_carry::TaskId,
}

/// A task ref names its change and task, which hold no object.
impl fair_base::Text for TaskRef {}
