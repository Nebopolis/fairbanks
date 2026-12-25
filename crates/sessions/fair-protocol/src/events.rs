//! The host's event log and what a feed carries. An event records what
//! happened, once: a fact the engine said by the method that applied it, or
//! a fact of the host's own concepts (a worker's question, a stall, a host
//! fault, a review's report, a ruling someone made). An event holds no open
//! flag for the engine's decisions: those are read from the engine's view,
//! and only a question and a stall stay open on the log, as the host's own.
//! The host stores these values as its records, with no type beside them.

use fair_agent::{Limit, SessionId};
use fair_base::{ModelName, ReadKind, SaidFailure, SentWords, Speaker};
use fair_carry::Heed;
use fair_lang::FindingCites;
use serde::{Deserialize, Serialize};

use crate::EventId;

/// One event of a host's log, as the log keeps it, a list or a feed gives it and `show` details it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    id: EventId,
    fact: Fact,
}

impl Event {
    /// The event `id`, which records `fact`.
    #[must_use]
    pub fn new(id: EventId, fact: Fact) -> Event {
        Event { id, fact }
    }

    /// Its id.
    #[must_use]
    pub fn id(&self) -> EventId {
        self.id
    }

    /// What happened.
    #[must_use]
    pub fn fact(&self) -> &Fact {
        &self.fact
    }

    /// Who heeds this event: the engine's own heed for an engine fact, and the host's rule for its own facts.
    fn heed(&self) -> Heed {
        match &self.fact {
            Fact::Engine(said) => said.heed(),
            Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Faulted {
                op: HostOp::Check { .. },
                ..
            } => Heed::Driver,
            // The supervisor has no choice to make on a limit, which the host waits out.
            Fact::Limited { .. } | Fact::Faulted { .. } => Heed::Person,
            Fact::Reviewed { row: Some(row), .. } if row.kind().major() => Heed::Person,
            Fact::Ruled(ruled) if ruled.by.is_supervisor() => Heed::Person,
            Fact::Reviewed { .. } | Fact::Ruled(_) => Heed::Record,
        }
    }

    /// Whether it reaches the feed of a session that speaks as `speaker`: an engine fact as its own [`fair_carry::Said::heed`] says, and each of the host's own facts by the same heed.
    #[must_use]
    pub fn reaches(&self, speaker: Speaker) -> bool {
        match self.heed() {
            Heed::Record => false,
            Heed::Driver => true,
            Heed::Person => !speaker.is_supervisor(),
        }
    }

    /// Whether a reviewer reads this event in the decision log: a ruling or a settle.
    #[must_use]
    pub fn is_review_decision(&self) -> bool {
        matches!(self.fact, Fact::Ruled(_))
            || matches!(&self.fact, Fact::Engine(said) if said.is_settle())
    }
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fact {
    /// What the engine said, as it said it.
    Engine(fair_carry::Said),
    /// A worker asked, as it wrote.
    Asked(Question),
    /// A worker's session stalled.
    Stalled {
        /// The worker.
        worker: SessionId,
        /// How.
        stall: Stall,
    },
    /// A session's turn ended on its login's usage limit, so the host holds its work and every new session until the limit resets.
    Limited {
        /// The worker.
        worker: SessionId,
        /// The limit.
        limit: Limit,
    },
    /// The host could not do what it was doing.
    Faulted {
        /// What it was doing.
        op: HostOp,
        /// The failure.
        error: SaidFailure<FindingCites>,
    },
    /// The reviewer of `tip` reported a row, or ended with none.
    Reviewed {
        /// The tip the review read.
        tip: fair_project::ReadCommit,
        /// The row it reported, none when it ended with none.
        row: Option<fair_carry::Row>,
    },
    /// Someone made a ruling.
    Ruled(Ruled),
}

impl Fact {
    /// The engine's decision this fact opened, while `slot` still waits on it; none for a fact of the host's own.
    #[must_use]
    pub fn opened(&self, slot: &fair_carry::SlotView<'_>) -> Option<fair_carry::Decision> {
        match self {
            Fact::Engine(said) => slot.opened_by(said),
            Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => None,
        }
    }

    /// The ruling recorded by this fact, if it is a ruling.
    #[must_use]
    pub fn as_ruled(&self) -> Option<&Ruled> {
        match self {
            Fact::Ruled(ruled) => Some(ruled),
            Fact::Engine(_)
            | Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. } => None,
        }
    }

    /// The worker question recorded by this fact, if it is a question.
    #[must_use]
    pub fn as_asked(&self) -> Option<&Question> {
        match self {
            Fact::Asked(question) => Some(question),
            Fact::Engine(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => None,
        }
    }

    /// The stuck check run recorded by this fact, if it is a stuck-check fault.
    #[must_use]
    pub fn stuck_check(&self) -> Option<fair_run::RunNumber> {
        match self {
            Fact::Faulted {
                op: HostOp::Check { run },
                ..
            } => Some(*run),
            Fact::Engine(_)
            | Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => None,
        }
    }

    /// Whether this fact reports a settle outcome (either settled or checks failed).
    #[must_use]
    pub fn is_settle(&self) -> bool {
        match self {
            Fact::Engine(said) => said.is_settle(),
            Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => false,
        }
    }

    /// Whether this fact reports failed settle checks.
    #[must_use]
    pub fn is_checks_failed(&self) -> bool {
        match self {
            Fact::Engine(said) => said.is_checks_failed(),
            Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => false,
        }
    }

    /// Whether this fact requires a job supervisor action before its turn may end: worker questions,
    /// worker stalls, and stuck tasks.
    #[must_use]
    pub fn supervisor_actionable(&self) -> bool {
        match self {
            Fact::Asked(_) | Fact::Stalled { .. } => true,
            Fact::Engine(said) => said.is_stuck(),
            Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => false,
        }
    }

    /// The change id and landed commit if this fact reports a landed change.
    #[must_use]
    pub fn landed_change(&self) -> Option<(fair_carry::ChangeId, &fair_project::ViewCommit)> {
        match self {
            Fact::Engine(said) => said.landed_change(),
            Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => None,
        }
    }

    /// The change id if this fact reports that a change began.
    #[must_use]
    pub fn began_change(&self) -> Option<fair_carry::ChangeId> {
        match self {
            Fact::Engine(said) => said.began_change(),
            Fact::Asked(_)
            | Fact::Stalled { .. }
            | Fact::Limited { .. }
            | Fact::Faulted { .. }
            | Fact::Reviewed { .. }
            | Fact::Ruled(_) => None,
        }
    }
}

/// A worker's question, with its tile and who asked it on which task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// The question, in the worker's words.
    pub question: SentWords,
    /// The tile of the worker that asked.
    pub tile: fair_carry::TileKey,
    /// The seat of the worker that asked, which only a log that names no asker holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<fair_carry::SeatId>,
    /// Who asked it; none in a log written before questions named their task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asker: Option<Asker>,
}

/// The session that asked a question, and the task it asked on. The question stays with the task, whichever session holds it, and only this session waits on the answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asker {
    /// The session.
    pub session: SessionId,
    /// The change of the task.
    pub change: fair_carry::ChangeId,
    /// The task.
    pub task: fair_carry::TaskId,
}

/// How a worker's session stalled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stall {
    /// It ended two turns on its task without reading it.
    Unbriefed,
    /// It ended two turns on its task without handing it back.
    Undone,
    /// Its session waits on a prompt no one answers.
    Blocked,
    /// Its session reads as working and showed no progress for longer than its runtime allows a healthy one.
    Hung,
    /// It holds a task and its session is idle.
    Idle,
    /// It is idle and its feed has not taken its new work.
    Unfed,
    /// Its session ended, or its runtime no longer lists it.
    Ended,
    /// Its session could not be woken to hear a line.
    Unwoken,
    /// It handed back files that do not read.
    Unreadable,
}

impl Stall {
    /// The choices offered on a stall event: on a task, wake when the session can hear one plus relaunch; with no task, retire.
    #[must_use]
    pub fn offers(self, on_task: bool) -> Vec<EventChoice> {
        if !on_task {
            return vec![EventChoice::Retire];
        }
        let relaunch = EventChoice::Relaunch { model: None };
        match self {
            Stall::Blocked | Stall::Hung | Stall::Ended | Stall::Unwoken => vec![relaunch],
            Stall::Unbriefed | Stall::Undone | Stall::Idle | Stall::Unfed | Stall::Unreadable => {
                vec![EventChoice::Wake, relaunch]
            }
        }
    }
}

/// What the host was doing when it failed: its own work, none of the engine's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostOp {
    /// Saving the host's state.
    Save,
    /// Reading the host's saved state at a start.
    Restore,
    /// Holding what the host names from git's gc.
    Hold,
    /// A read the engine asked, run by the host.
    Read {
        /// Which.
        read: ReadKind,
    },
    /// Running the engine's land on the job branch's lane, which took no writer.
    Land,
    /// Finishing the job.
    Finish,
    /// Launching a review.
    Review,
    /// Keeping the job's supervisor, which the event holds while `held`.
    Supervisor {
        /// The supervisor is held.
        held: bool,
    },
    /// A worker's session.
    Session,
    /// The check run `run`, which keeps who waits on it waiting while it does not get on.
    Check {
        /// The run.
        run: fair_run::RunNumber,
    },
    /// Listing the job's sessions, or moving the workers on the list.
    Observe,
    /// Carrying the job, which owes work while nothing runs and nothing waits on a person.
    Carry,
}

/// A choice on one of the host's own events: a question, a stall or the supervisor's hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub enum EventChoice {
    /// Keep a question open, so the change waits on a person's answer.
    Wait,
    /// Wake a stalled worker as it is.
    Wake,
    /// End a stalled worker and give its task to a new one, on `model` for the rest of its change when given.
    Relaunch {
        /// The model.
        #[serde(default)]
        model: Option<ModelName>,
    },
    /// End a worker that holds no task.
    Retire,
    /// Stop a check that does not get on, whether it waits or runs.
    Stop,
}

impl EventChoice {
    /// Whether this offered choice admits `choice`: a relaunch offer admits any model override.
    #[must_use]
    pub fn admits(&self, choice: &EventChoice) -> bool {
        self == choice
            || matches!(
                (self, choice),
                (EventChoice::Relaunch { .. }, EventChoice::Relaunch { .. })
            )
    }

    /// Whether this choice is `Wait`.
    #[must_use]
    pub fn is_wait(&self) -> bool {
        matches!(self, EventChoice::Wait)
    }

    /// Whether this choice is `Stop`.
    #[must_use]
    pub fn is_stop(&self) -> bool {
        matches!(self, EventChoice::Stop)
    }

    /// Whether `by` may make this choice: only a person may hold an open question with `Wait`.
    #[must_use]
    pub fn made_by(&self, by: Speaker) -> bool {
        match self {
            EventChoice::Wait => !by.is_supervisor(),
            EventChoice::Wake
            | EventChoice::Relaunch { .. }
            | EventChoice::Retire
            | EventChoice::Stop => true,
        }
    }
}

/// What a ruling made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ruling {
    /// A choice on one of the engine's decisions, which the engine took.
    Decided(#[serde(deserialize_with = "recorded_decision")] fair_carry::Decided),
    /// A choice on one of the host's own events.
    Chose {
        /// The event.
        event: EventId,
        /// The choice.
        choice: EventChoice,
    },
    /// An answer to a question, in its giver's words.
    Answered {
        /// The question.
        event: EventId,
        /// The answer.
        text: SentWords,
    },
}

/// Old logs stored both ways to retry under one name. Accept that wire form
/// only when reading a ruling. A live decision must name the action it takes.
fn recorded_decision<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<fair_carry::Decided, D::Error> {
    use fair_carry::Decided;

    #[derive(Deserialize)]
    #[serde(untagged, deny_unknown_fields)]
    enum Recorded {
        Current(Decided),
        Legacy { retry: LegacyRetry },
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct LegacyRetry {
        change: fair_carry::ChangeId,
        task: fair_carry::TaskId,
        relaunch: bool,
        model: Option<ModelName>,
    }

    Ok(match Recorded::deserialize(reader)? {
        Recorded::Current(decision) => decision,
        Recorded::Legacy { retry } => {
            let LegacyRetry {
                change,
                task,
                relaunch,
                model,
            } = retry;
            if relaunch {
                Decided::Retry {
                    change,
                    task,
                    model,
                }
            } else {
                Decided::StartOver {
                    discard: None,
                    change,
                    task,
                    model,
                }
            }
        }
    })
}

impl Ruling {
    /// The change this ruling acted on, if it decided an engine choice on a change.
    #[must_use]
    pub fn change(&self) -> Option<fair_carry::ChangeId> {
        match self {
            Ruling::Decided(decided) => decided.change(),
            Ruling::Chose { .. } | Ruling::Answered { .. } => None,
        }
    }

    /// The answer text if this ruling answered `id`.
    #[must_use]
    pub fn answer_to(&self, id: EventId) -> Option<&SentWords> {
        match self {
            Ruling::Answered { event, text } if *event == id => Some(text),
            Ruling::Answered { .. } | Ruling::Decided(_) | Ruling::Chose { .. } => None,
        }
    }

    /// The event this ruling chose `Wait` on, if any.
    #[must_use]
    pub fn waited(&self) -> Option<EventId> {
        match self {
            Ruling::Chose {
                event,
                choice: EventChoice::Wait,
            } => Some(*event),
            Ruling::Chose { .. } | Ruling::Decided(_) | Ruling::Answered { .. } => None,
        }
    }

    /// Whether this ruling chose `Wait` on event `id`.
    #[must_use]
    pub fn waits_on(&self, id: EventId) -> bool {
        self.waited() == Some(id)
    }
}

/// A ruling someone made: who, what, why, and the earlier ruling it reverses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruled {
    /// Who made it.
    pub by: Speaker,
    /// What it made.
    pub made: Ruling,
    /// Why, as the caller gave it; an answer gives none unless a trailer did.
    pub why: Option<crate::statements::Why>,
    /// The event of the earlier ruling it reverses.
    pub reverses: Option<EventId>,
}

/// What the host tells a session on its feed or at turn end: the engine's tell of a worker's task, or the host's own lines for a worker or the job supervisor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Told {
    /// What the engine tells of its task, as it told it.
    Engine(fair_carry::Tell),
    /// It has a new task: read its brief.
    NewTask,
    /// A check it asked for ended.
    CheckEnded(crate::views::CheckReply),
    /// Its question was answered or chosen on.
    Ruled(Ruling),
    /// Its turn ended without handing its task back this way.
    Unreturned(crate::Returns),
    /// Its last hand-in call was refused as the answer to the call.
    CallRefused {
        /// The way it hands back, which names the call.
        returns: crate::Returns,
        /// What the call was answered with.
        why: crate::Error,
    },
    /// The job supervisor's turn ended while supervisor-actionable open events remain unresolved.
    SupervisorOpen(Vec<EventId>),
}

impl Told {
    /// Whether a session acts on this line, so its host wakes it between turns to hear it: the engine's tell by the engine's own answer, and each of the host's own.
    #[must_use]
    pub fn wakes(&self) -> bool {
        match self {
            Told::Engine(tell) => tell.wakes(),
            Told::NewTask
            | Told::CheckEnded(_)
            | Told::Ruled(_)
            | Told::Unreturned(_)
            | Told::CallRefused { .. }
            | Told::SupervisorOpen(_) => true,
        }
    }
}

/// What a feed carries to a session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedItem {
    /// An event the log took, for a feed it reaches.
    Raised(Event),
    /// What the host tells the worker whose feed it is.
    Worker(Told),
    /// The host's state did not save, and the host goes on from the last state it saved until its files take writes again.
    Unsaved(SaidFailure<FindingCites>),
}

impl FeedItem {
    /// The event's id when this item carries a raised log event.
    #[must_use]
    pub fn event_id(&self) -> Option<EventId> {
        match self {
            FeedItem::Raised(event) => Some(event.id()),
            FeedItem::Worker(_) | FeedItem::Unsaved(_) => None,
        }
    }

    /// The worker line when this item carries what the host told a worker.
    #[must_use]
    pub fn into_worker(self) -> Option<Told> {
        match self {
            FeedItem::Worker(told) => Some(told),
            FeedItem::Raised(_) | FeedItem::Unsaved(_) => None,
        }
    }
}

fair_base::words!(Stall: FindingCites {
    Stall::Unbriefed => ["ended two turns without reading its brief"],
    Stall::Undone => ["ended two turns without handing its task back"],
    Stall::Blocked => ["waiting on a prompt"],
    Stall::Hung => ["working with no progress"],
    Stall::Idle => ["idle while holding a task"],
    Stall::Unfed => ["idle and did not take new work from its feed"],
    Stall::Ended => ["session ended"],
    Stall::Unwoken => ["session could not be woken"],
    Stall::Unreadable => ["handed back unreadable files"],
});

fair_base::words!(HostOp: FindingCites {
    HostOp::Save => ["saving host state"],
    HostOp::Restore => ["restoring host state"],
    HostOp::Hold => ["holding objects from gc"],
    HostOp::Read { read } => ["reading ", text(read)],
    HostOp::Land => ["landing"],
    HostOp::Finish => ["finishing job"],
    HostOp::Review => ["launching review"],
    HostOp::Supervisor { held: true } => ["supervisor held"],
    HostOp::Supervisor { held: false } => ["supervisor"],
    HostOp::Session => ["worker session"],
    HostOp::Check { run } => ["check run ", text(run)],
    HostOp::Observe => ["observing sessions"],
    HostOp::Carry => ["carrying the job"],
});

fair_base::words!(EventChoice: FindingCites {
    EventChoice::Wait => ["wait"],
    EventChoice::Wake => ["wake"],
    EventChoice::Relaunch { model: Some(model) } => ["relaunch on ", text(model)],
    EventChoice::Relaunch { model: None } => ["relaunch"],
    EventChoice::Retire => ["retire"],
    EventChoice::Stop => ["stop"],
});

fair_base::words!(Ruling: FindingCites {
    Ruling::Decided(decided) => [then(decided)],
    Ruling::Chose { event, choice } => [text(event), ": ", then(choice)],
    Ruling::Answered { event, text: answer } => ["answered ", text(event), ": ", text(answer)],
});

fair_base::words!(Ruled: FindingCites {
    Ruled { by, made, why: Some(why), reverses: Some(rev) } => [
        text(by), " ruled (", then(made), "), reversing ", text(rev), ": ", text(why),
    ],
    Ruled { by, made, why: Some(why), reverses: None } => [
        text(by), " ruled (", then(made), "): ", text(why),
    ],
    Ruled { by, made, why: None, reverses: Some(rev) } => [
        text(by), " ruled (", then(made), "), reversing ", text(rev),
    ],
    Ruled { by, made, why: None, reverses: None } => [
        text(by), " ruled (", then(made), ")",
    ],
});

fair_base::words!(Fact: FindingCites {
    Fact::Engine(said) => [then(said)],
    Fact::Asked(Question { question, tile, .. }) => ["question (", text(tile), "): ", text(question)],
    Fact::Stalled { worker, stall } => ["worker ", text(worker.as_str()), " stalled: ", then(stall)],
    Fact::Limited { worker, limit } => ["session ", text(worker.as_str()), " stopped on ", then(limit)],
    Fact::Faulted { op, error } => [then(op), " failed: ", then(error)],
    Fact::Reviewed { tip, row: Some(row) } => [
        "review at ", cite(tip.id()), ": ", text(row.id()), " (", text(row.kind()), "): ", then(row.text()),
    ],
    Fact::Reviewed { tip, row: None } => ["review at ", cite(tip.id()), " found nothing"],
    Fact::Ruled(ruled) => [then(ruled)],
});

fair_base::words!(Event: FindingCites {
    event => [text(event.id), ": ", then(&event.fact)],
});

#[cfg(test)]
mod tests {
    use fair_carry::Decided;
    use fair_form::{Format as _, Json};

    use super::{Event, Ruling};
    use crate::calls::Decides;

    #[test]
    fn a_question_logged_before_questions_named_their_task_still_reads() {
        let logged = r#"{"id":"e3","fact":{"asked":{"question":"which?","tile":"3k9m2x7q-notes-d6a71b17","seat":"s1"}}}"#;
        let Json(event) = Json::<Event>::read_bytes(logged.as_bytes()).unwrap();
        let question = event.fact().as_asked().unwrap();
        assert_eq!((question.seat, &question.asker), ("s1".parse().ok(), &None));
    }

    #[test]
    fn only_recorded_retries_accept_the_old_relaunch_flag() {
        for relaunch in [false, true] {
            let choice = format!(
                r#"{{"retry":{{"change":"c3","task":"t22","relaunch":{relaunch},"model":"opus"}}}}"#
            );
            let live = format!(r#"{{"engine":{choice}}}"#);
            assert!(Json::<Decides>::read_bytes(live.as_bytes()).is_err());
            let log = format!(r#"{{"decided":{choice}}}"#);
            let Json(ruling) = Json::<Ruling>::read_bytes(log.as_bytes()).unwrap();
            if relaunch {
                assert!(matches!(
                    &ruling,
                    Ruling::Decided(Decided::Retry { model: Some(_), .. })
                ));
            } else {
                assert!(matches!(
                    &ruling,
                    Ruling::Decided(Decided::StartOver { model: Some(_), .. })
                ));
            }
            let encoded = fair_form::Whole::printed(&Json(&ruling)).0;
            assert!(!encoded.contains("relaunch"));
            assert_eq!(
                Json::<Ruling>::read_bytes(encoded.as_bytes()).unwrap().0,
                ruling
            );
        }
    }

    #[test]
    fn retry_cannot_silently_take_a_misspelled_option() {
        let choice = br#"{"engine":{"retry":{"change":"c3","task":"t22"}}}"#;
        assert!(matches!(
            Json::<Decides>::read_bytes(choice).unwrap().0,
            Decides::Engine(Decided::Retry { model: None, .. })
        ));
        let typo = br#"{"engine":{"retry":{"change":"c3","task":"t22","modle":"opus"}}}"#;
        assert!(Json::<Decides>::read_bytes(typo).is_err());
    }
}
