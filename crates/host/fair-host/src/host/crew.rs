//! The job's sessions as the host keeps them, of which the job's record of
//! them is a view: for each session by its id, who it works for, the model it
//! launched on, where its turn stands and the lines its feed has not taken;
//! and each launch under way, which has no id yet. Only the protocol's values reach a
//! session: a line is a [`Told`], and a turn's end is answered with a
//! [`fair_protocol::Returns`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use fair_agent::SessionId;
use fair_base::{JobHash, ModelName};
use fair_carry::{SeatId, TaskHolder};
use fair_protocol::events::Told;
use fair_protocol::views::RetiredSlot;
use fair_protocol::{JobSession, SessionKind, SlotId};
use serde::{Deserialize, Serialize};

use crate::ids::{TaskRef, Who};

/// The most lines a session's undelivered queue holds while no feed takes them; newer lines drop the oldest past this bound.
pub(crate) const MAX_UNDELIVERED: usize = 64;

/// Where a session's turn stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Turn {
    /// In a turn, with its task not handed back.
    Working,
    /// In a turn whose end was sent back once, with its task not handed back.
    SentBack,
    /// In a turn in which a line that wakes it was told and no brief since showed it heard; the turn's end starts the next turn with nothing said.
    Told,
    /// In a turn in which it handed its task back.
    Returned,
    /// Between turns.
    #[default]
    Idle,
}

/// One session of the job: who it works for, the model it runs, where its turn stands, the task whose input its worktree was last reset to, the task it last read with `brief`, whether its server listed its tools, how many observe passes in a row found it idle, the stall event open about it, and the lines its feed has not taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Member {
    /// Who it works for.
    pub(crate) who: Who,
    /// The model it launched on, none for the runtime's default.
    pub(crate) model: Option<ModelName>,
    /// The original engine model requirement when bound externally, used for task compatibility checks when the backend leaves tiers unresolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) requested_model: Option<fair_carry::Model>,
    /// Launched without project-level instruction files (such as `CLAUDE.md`).
    #[serde(default)]
    pub(crate) omit_project_instructions: bool,
    /// Where its turn stands.
    pub(crate) turn: Turn,
    /// The task whose input its worktree was last reset to, so a task's first brief resets it once.
    #[serde(default)]
    pub(crate) reset_to: Option<TaskRef>,
    /// The input commit its worktree was last reset to, so a blocked or retried task whose input moved resets onto the new commit.
    #[serde(default)]
    pub(crate) reset_input: Option<fair_project::ReadCommit>,
    /// The task it last read with `brief`.
    #[serde(default)]
    pub(crate) briefed: Option<TaskRef>,
    /// Its server listed its tools, so its feed carries lines.
    #[serde(default)]
    pub(crate) seated: bool,
    /// The observe passes in a row that found it idle on a task with nothing it waits on.
    #[serde(default)]
    pub(crate) idle: u8,
    /// The stall event open about it, which a person decides.
    #[serde(default)]
    pub(crate) stalled: Option<Stalled>,
    /// Its latest turn ended on its login's usage limit, which held at the last observe pass, so it waits for the reset with its task.
    #[serde(default)]
    pub(crate) limited: bool,
    /// The lines told while no feed of its took them.
    #[serde(default)]
    pub(crate) undelivered: Vec<Told>,
    /// What its newest refused hand-in call was answered with, until a later hand-in is taken or it gets new work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) refused_call: Option<fair_protocol::Error>,
    /// The hand-ins taken from it so far, so a call a later one overtook is told apart.
    #[serde(default)]
    pub(crate) hand_ins: u64,
}

impl Member {
    /// A session that starts its turn as it launches or wakes for `who`.
    pub(crate) fn launched(who: Who, model: Option<ModelName>) -> Member {
        Member {
            who,
            model,
            requested_model: None,
            omit_project_instructions: false,
            turn: Turn::Working,
            reset_to: None,
            reset_input: None,
            briefed: None,
            seated: false,
            idle: 0,
            stalled: None,
            limited: false,
            undelivered: Vec::new(),
            refused_call: None,
            hand_ins: 0,
        }
    }

    /// It starts a turn, and an idle count starts again.
    pub(crate) fn wakes(&mut self) {
        self.turn = Turn::Working;
        self.idle = 0;
    }

    /// A call from it shows it is in a turn, though no wake started it.
    pub(crate) fn calls(&mut self) {
        if self.turn == Turn::Idle {
            self.wakes();
        }
    }

    /// It read its task's brief, which says its task and the answers to its questions, so the turn goes on with its task and its end is answered as a working turn's. A line the brief does not carry, such as a check's end, may still wait on its feed, and then it is pushed on once more than it needed.
    pub(crate) fn reads_brief(&mut self) {
        if matches!(self.turn, Turn::Idle | Turn::Told) {
            self.wakes();
        }
    }

    /// A line that wakes it was told: a session in a turn, whether or not it handed its task back or was told another line in it, hears it as that turn's end, and one between turns starts a turn.
    pub(crate) fn woken_by_tell(&mut self) {
        match self.turn {
            Turn::Working | Turn::SentBack | Turn::Told | Turn::Returned => {
                self.turn = Turn::Told;
                self.idle = 0;
            }
            Turn::Idle => self.wakes(),
        }
    }

    /// It handed its task back in this turn, so no line that says it has not stays.
    pub(crate) fn returned(&mut self) {
        self.hand_ins = self.hand_ins.saturating_add(1);
        self.refused_call = None;
        (self.undelivered)
            .retain(|told| !matches!(told, Told::Unreturned(_) | Told::CallRefused { .. }));
        if matches!(self.turn, Turn::Working | Turn::SentBack | Turn::Told) {
            self.turn = Turn::Returned;
        }
    }

    /// Queues `told` while no feed takes it, dropping the oldest entries when the queue reaches [`MAX_UNDELIVERED`].
    pub(crate) fn queue_undelivered(&mut self, told: Told) {
        if self.undelivered.len() >= MAX_UNDELIVERED {
            let drop = self.undelivered.len() + 1 - MAX_UNDELIVERED;
            self.undelivered.drain(..drop);
        }
        self.undelivered.push(told);
    }

    /// Queues `older`, told before every entry queued, ahead of them, dropping the oldest entries past [`MAX_UNDELIVERED`].
    pub(crate) fn requeue_undelivered(&mut self, mut older: Vec<Told>) {
        older.append(&mut self.undelivered);
        older.drain(..older.len().saturating_sub(MAX_UNDELIVERED));
        self.undelivered = older;
    }
}

/// A stall event open about a session: the event, and whether it is about the task the session held, so it closes once the task no longer works, or about a session that held none, so it closes once it takes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stalled {
    pub(crate) event: fair_protocol::EventId,
    pub(crate) on_task: bool,
}

/// A launch under way, which has no id until its runtime gives one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Launching {
    /// The model it launches on.
    pub(crate) model: Option<ModelName>,
    /// Launch without project-level instruction files (such as `CLAUDE.md`).
    #[serde(default)]
    pub(crate) omit_project_instructions: bool,
    /// The task whose input the launch resets the worktree to, where the host makes it.
    pub(crate) reset_to: Option<TaskRef>,
    /// The input commit the launch resets the worktree to, where the host makes it.
    #[serde(default)]
    pub(crate) reset_input: Option<fair_project::ReadCommit>,
    /// The launch waits on the login's usage limit, with what it starts from, so a host started again runs it once the limit lifts.
    #[serde(default)]
    pub(crate) held: Option<Held>,
}

/// A launch held for the login's usage limit: the commit it starts from, where it starts from one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Held {
    pub(crate) input: Option<fair_project::ReadCommit>,
}

/// A held launch released to run once the login's usage limit lifts.
pub(crate) struct ReleasedLaunch {
    pub(crate) who: Who,
    pub(crate) model: Option<ModelName>,
    pub(crate) input: Option<fair_project::ReadCommit>,
    pub(crate) omit_project_instructions: bool,
}

/// The job's record of its sessions, which only [`Crew::record`] makes, so the record is only ever written of the crew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CrewRecord(Vec<JobSession>);

impl CrewRecord {
    /// The sessions it lists.
    pub(crate) fn sessions(&self) -> &[JobSession] {
        &self.0
    }
}

/// An open work slot held in external mode until an orchestrator calls `bind`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OpenSlotState {
    /// Requested model (named, tier, or default).
    pub(crate) model: fair_carry::Model,
    /// Whether project-level instruction files are omitted.
    #[serde(default)]
    pub(crate) omit_project_instructions: bool,
    /// Whether the slot resumes kept edits from a prior worker.
    #[serde(default)]
    pub(crate) kept: bool,
}

/// The job's sessions, by id, its launches under way, and its open external slots.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Crew {
    members: BTreeMap<SessionId, Member>,
    #[serde(default)]
    launching: BTreeMap<Who, Launching>,
    /// Open work slots waiting for `bind` in `HostMode::External`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    open_slots: BTreeMap<Who, OpenSlotState>,
    /// The slots whose worktree a `bind` under way resets, which no other `bind` takes though the engine opens them again meanwhile; unsaved, since no claim outlives its host.
    #[serde(skip)]
    claims: BTreeSet<Who>,
    /// External workers retired by the host since the previous `poll`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retired: Vec<RetiredSlot>,
    /// The readers launched so far, which names the next.
    #[serde(default)]
    readers: u64,
    /// Monotonic counter used to mint external worker session ids.
    #[serde(default)]
    next_worker: u64,
}

impl Crew {
    /// Every session gone from it, as a test plays a host that lost them.
    #[cfg(feature = "testing")]
    pub(crate) fn unbind(&mut self) {
        self.members.clear();
    }

    /// The session `id`.
    pub(crate) fn get(&self, id: &SessionId) -> Option<&Member> {
        self.members.get(id)
    }

    /// The session `id`, to move.
    pub(crate) fn get_mut(&mut self, id: &SessionId) -> Option<&mut Member> {
        self.members.get_mut(id)
    }

    /// Each session, by id.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&SessionId, &Member)> {
        self.members.iter()
    }

    /// Each session mutably, by id.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (&SessionId, &mut Member)> {
        self.members.iter_mut()
    }

    /// Opens an external slot for `who`.
    pub(crate) fn open_slot(&mut self, who: Who, state: OpenSlotState) {
        self.open_slots.insert(who, state);
    }

    /// All currently open external slots, in slot order.
    pub(crate) fn open_slots(&self) -> &BTreeMap<Who, OpenSlotState> {
        &self.open_slots
    }

    /// The open external slots a `bind` may take, in slot order: each that no other `bind` claimed.
    pub(crate) fn unclaimed_slots(&self) -> impl Iterator<Item = (Who, &OpenSlotState)> {
        (self.open_slots.iter())
            .filter(|(who, _)| !self.claims.contains(who))
            .map(|(who, state)| (*who, state))
    }

    /// Claims the slot of `who` for one `bind`, which ends the claim with [`Crew::unclaim`]; false while another holds it.
    #[must_use]
    pub(crate) fn claim(&mut self, who: Who) -> bool {
        self.claims.insert(who)
    }

    /// The `bind` that claimed the slot of `who` ends its claim.
    pub(crate) fn unclaim(&mut self, who: Who) {
        self.claims.remove(&who);
    }

    /// Looks up an open external slot for `who`.
    pub(crate) fn open_slot_get(&self, who: Who) -> Option<&OpenSlotState> {
        self.open_slots.get(&who)
    }

    /// Records an external worker retired by the host for the next `poll`.
    pub(crate) fn note_retired(&mut self, slot: SlotId, worker: SessionId) {
        if !self.retired.iter().any(|entry| entry.worker == worker) {
            self.retired.push(RetiredSlot { slot, worker });
        }
    }

    /// Retired external workers waiting to be drained by `poll`.
    pub(crate) fn retired(&self) -> &[RetiredSlot] {
        &self.retired
    }

    /// Drains retired external workers for `poll`.
    pub(crate) fn take_retired(&mut self) -> Vec<RetiredSlot> {
        std::mem::take(&mut self.retired)
    }

    /// Removes any open external slot for `who`.
    pub(crate) fn remove_open_slot(&mut self, who: Who) -> Option<OpenSlotState> {
        self.open_slots.remove(&who)
    }

    /// Whether any reader slot is currently open awaiting `bind`.
    pub(crate) fn has_open_reader(&self) -> bool {
        self.open_slots
            .keys()
            .any(|who| matches!(who, Who::Reader(_)))
    }

    /// Mints a fresh unique worker session id for an externally bound slot.
    pub(crate) fn mint_worker(&mut self) -> SessionId {
        loop {
            self.next_worker = self.next_worker.saturating_add(1);
            let id = fair_agent::ExternalBackend::session(self.next_worker);
            if !self.members.contains_key(&id) {
                return id;
            }
        }
    }

    /// Drops open external slots whose seat, reading, or review no longer exists in `carrying`.
    pub(crate) fn prune_open_slots(&mut self, carrying: &fair_carry::Carrying) {
        let slot = carrying.slot();
        self.open_slots.retain(|who, _| match *who {
            Who::Seat(seat) => slot.seat(seat).is_some() && carrying.task_of(seat).is_some(),
            Who::Reader(_) => slot.reading(),
            Who::Reviewer(review) => slot.reviews().of(review).is_some(),
            Who::Supervisor | Who::Serving => false,
        });
    }

    /// The session that works for `who`.
    pub(crate) fn of(&self, who: Who) -> Option<(&SessionId, &Member)> {
        self.members.iter().find(|(_, member)| member.who == who)
    }

    /// The session of `seat`.
    pub(crate) fn of_seat(&self, seat: SeatId) -> Option<&SessionId> {
        self.of(Who::Seat(seat)).map(|(id, _)| id)
    }

    /// The reader's session, while one runs.
    pub(crate) fn reader(&self) -> Option<&SessionId> {
        (self.members.iter())
            .find(|(_, member)| matches!(member.who, Who::Reader(_)))
            .map(|(id, _)| id)
    }

    /// The name of the next reader.
    pub(crate) fn next_reader(&mut self) -> Who {
        self.readers += 1;
        Who::Reader(crate::ids::ReaderNo(self.readers))
    }

    /// A launch for `who` begins.
    pub(crate) fn launch(&mut self, who: Who, launching: Launching) {
        self.launching.insert(who, launching);
    }

    /// The launch for `who` gave the session `id`, which starts its turn on its task.
    pub(crate) fn launched(&mut self, who: Who, id: &SessionId) {
        let Some(launching) = self.launching.remove(&who) else {
            return;
        };
        let mut member = Member::launched(who, launching.model);
        member.omit_project_instructions = launching.omit_project_instructions;
        member.reset_to = launching.reset_to;
        member.reset_input = launching.reset_input;
        self.members.insert(id.clone(), member);
    }

    /// The session that works for `who` while no launch for it is under way: as a launch ends, the session that gave its id while the launch ran.
    pub(crate) fn bound(&self, who: Who) -> Option<SessionId> {
        if self.launching.contains_key(&who) {
            return None;
        }
        self.of(who).map(|(id, _)| id.clone())
    }

    /// The launch for `who` failed.
    pub(crate) fn unlaunched(&mut self, who: Who) {
        self.launching.remove(&who);
    }

    /// Adds the session `id` working for `who`, as a session the runtime started outside a launch, such as the serving session.
    pub(crate) fn seat(&mut self, id: SessionId, member: Member) {
        self.members.insert(id, member);
    }

    /// The session `id` goes.
    pub(crate) fn remove(&mut self, id: &SessionId) -> Option<Member> {
        self.members.remove(id)
    }

    /// Each session the job launched, as the crew holds it: each launch under way, with no id yet, and each launched session by its id, with its kind. The job's record is written from this list and the protocol's lookup finds a caller among it; the serving session is not on it, since the job never launched it.
    pub(crate) fn listed(&self) -> impl Iterator<Item = (Option<&SessionId>, Who, SessionKind)> {
        let launching = (self.launching.keys()).map(|who| (None, *who));
        let launched = (self.members.iter()).map(|(id, member)| (Some(id), member.who));
        (launching.chain(launched)).filter_map(|(id, who)| Some((id, who, who.kind()?)))
    }

    /// The job's record of the sessions it launched, as [`Crew::listed`] gives them, each in its worktree as `worktree` gives it.
    pub(crate) fn record(
        &self,
        job: JobHash,
        worktree: impl Fn(Who) -> Option<PathBuf>,
    ) -> CrewRecord {
        let sessions = (self.listed()).map(|(id, who, kind)| {
            JobSession::launched(who.name(job), kind, worktree(who), id.cloned())
        });
        CrewRecord(sessions.collect())
    }

    /// Whether a session of it waits on its login's usage limit, which holds every launch on that login.
    pub(crate) fn limited(&self) -> bool {
        self.members.values().any(|member| member.limited)
    }

    /// Each held launch, which runs now: who it is for, its model, whether it omits project instructions, and the commit it starts from.
    pub(crate) fn release(&mut self) -> Vec<ReleasedLaunch> {
        (self.launching.iter_mut())
            .filter_map(|(who, launching)| {
                let Held { input } = launching.held.take()?;
                Some(ReleasedLaunch {
                    who: *who,
                    model: launching.model.clone(),
                    input,
                    omit_project_instructions: launching.omit_project_instructions,
                })
            })
            .collect()
    }

    /// The session that works the task of `holder`, which hears what the engine tells that holder, by [`Who::works`].
    pub(crate) fn holder(&self, holder: TaskHolder) -> Option<(&SessionId, &Member)> {
        (self.members.iter()).find(|(_, member)| member.who.works(holder))
    }

    /// Empties the crew as its job ends, so its record lists no session.
    pub(crate) fn clear(&mut self) {
        self.members.clear();
        self.launching.clear();
        self.open_slots.clear();
        self.claims.clear();
        self.retired.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_protocol::Returns;

    #[test]
    fn member_undelivered_is_bounded_and_keeps_newest() {
        let mut member = Member::launched(Who::Serving, None);
        let first = Told::NewTask;
        let newer = Told::Unreturned(Returns::Result);
        for _ in 0..MAX_UNDELIVERED {
            member.queue_undelivered(first.clone());
        }
        assert_eq!(member.undelivered.len(), MAX_UNDELIVERED);
        for _ in 0..10 {
            member.queue_undelivered(newer.clone());
        }
        assert_eq!(member.undelivered.len(), MAX_UNDELIVERED);
        assert_eq!(member.undelivered.last(), Some(&newer));
        let unreturned = member.undelivered.iter().filter(|t| *t == &newer).count();
        assert_eq!(unreturned, 10);
    }

    #[test]
    fn requeued_lines_go_first_and_are_the_first_the_bound_drops() {
        let mut member = Member::launched(Who::Serving, None);
        let older = Told::NewTask;
        let newer = Told::Unreturned(Returns::Result);
        member.queue_undelivered(newer.clone());
        member.requeue_undelivered(vec![older.clone(); MAX_UNDELIVERED]);
        assert_eq!(member.undelivered.len(), MAX_UNDELIVERED);
        assert_eq!(member.undelivered.first(), Some(&older));
        assert_eq!(member.undelivered.last(), Some(&newer));
    }

    #[test]
    fn a_slot_opened_again_while_a_bind_claims_it_takes_no_second_bind() {
        let mut crew = Crew::default();
        let who = Who::Reader(crate::ids::ReaderNo(1));
        let state = OpenSlotState {
            model: fair_carry::Model::of(None, None),
            omit_project_instructions: false,
            kept: false,
        };
        crew.open_slot(who, state.clone());
        assert!(crew.claim(who));
        crew.open_slot(who, state);
        assert!(!crew.claim(who), "the first bind still resets its worktree");
        assert_eq!(crew.unclaimed_slots().count(), 0);
        crew.unclaim(who);
        assert_eq!(crew.unclaimed_slots().count(), 1);
    }

    #[test]
    fn crew_preserves_omit_project_instructions_across_launch_and_release() {
        let mut crew = Crew::default();
        let who = Who::Reader(crate::ids::ReaderNo(1));
        crew.launch(
            who,
            Launching {
                model: None,
                omit_project_instructions: true,
                reset_to: None,
                reset_input: None,
                held: Some(Held { input: None }),
            },
        );
        let released = crew.release();
        assert_eq!(released.len(), 1);
        assert!(released[0].omit_project_instructions);
        let id: SessionId = "session-1".parse().unwrap();
        crew.launched(who, &id);
        assert!(crew.get(&id).unwrap().omit_project_instructions);
    }
}
