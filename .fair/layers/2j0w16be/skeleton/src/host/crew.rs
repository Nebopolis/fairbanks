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
}

impl Member {
    /// A session that starts its turn as it launches or wakes for `who`.
    pub(crate) fn launched(who: Who, model: Option<ModelName>) -> Member {
        todo!()
    }

    /// It starts a turn, and an idle count starts again.
    pub(crate) fn wakes(&mut self) {
        todo!()
    }

    /// A call from it shows it is in a turn, though no wake started it.
    pub(crate) fn calls(&mut self) {
        todo!()
    }

    /// It read its task's brief, which says its task and the answers to its questions, so the turn goes on with its task and its end is answered as a working turn's. A line the brief does not carry, such as a check's end, may still wait on its feed, and then it is pushed on once more than it needed.
    pub(crate) fn reads_brief(&mut self) {
        todo!()
    }

    /// A line that wakes it was told: a session in a turn, whether or not it handed its task back or was told another line in it, hears it as that turn's end, and one between turns starts a turn.
    pub(crate) fn woken_by_tell(&mut self) {
        todo!()
    }

    /// It handed its task back in this turn.
    pub(crate) fn returned(&mut self) {
        todo!()
    }

    /// Queues `told` while no feed takes it, dropping the oldest entries when the queue reaches [`MAX_UNDELIVERED`].
    pub(crate) fn queue_undelivered(&mut self, told: Told) {
        todo!()
    }

    /// Queues `older`, told before every entry queued, ahead of them, dropping the oldest entries past [`MAX_UNDELIVERED`].
    pub(crate) fn requeue_undelivered(&mut self, mut older: Vec<Told>) {
        todo!()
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
        todo!()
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
        todo!()
    }

    /// The session `id`.
    pub(crate) fn get(&self, id: &SessionId) -> Option<&Member> {
        todo!()
    }

    /// The session `id`, to move.
    pub(crate) fn get_mut(&mut self, id: &SessionId) -> Option<&mut Member> {
        todo!()
    }

    /// Each session, by id.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&SessionId, &Member)> {
        todo!()
    }

    /// Each session mutably, by id.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (&SessionId, &mut Member)> {
        todo!()
    }

    /// Opens an external slot for `who`.
    pub(crate) fn open_slot(&mut self, who: Who, state: OpenSlotState) {
        todo!()
    }

    /// All currently open external slots, in slot order.
    pub(crate) fn open_slots(&self) -> &BTreeMap<Who, OpenSlotState> {
        todo!()
    }

    /// The open external slots a `bind` may take, in slot order: each that no other `bind` claimed.
    pub(crate) fn unclaimed_slots(&self) -> impl Iterator<Item = (Who, &OpenSlotState)> {
        todo!()
    }

    /// Claims the slot of `who` for one `bind`, which ends the claim with [`Crew::unclaim`]; false while another holds it.
    #[must_use]
    pub(crate) fn claim(&mut self, who: Who) -> bool {
        todo!()
    }

    /// The `bind` that claimed the slot of `who` ends its claim.
    pub(crate) fn unclaim(&mut self, who: Who) {
        todo!()
    }

    /// Looks up an open external slot for `who`.
    pub(crate) fn open_slot_get(&self, who: Who) -> Option<&OpenSlotState> {
        todo!()
    }

    /// Records an external worker retired by the host for the next `poll`.
    pub(crate) fn note_retired(&mut self, slot: SlotId, worker: SessionId) {
        todo!()
    }

    /// Retired external workers waiting to be drained by `poll`.
    pub(crate) fn retired(&self) -> &[RetiredSlot] {
        todo!()
    }

    /// Drains retired external workers for `poll`.
    pub(crate) fn take_retired(&mut self) -> Vec<RetiredSlot> {
        todo!()
    }

    /// Removes any open external slot for `who`.
    pub(crate) fn remove_open_slot(&mut self, who: Who) -> Option<OpenSlotState> {
        todo!()
    }

    /// Whether any reader slot is currently open awaiting `bind`.
    pub(crate) fn has_open_reader(&self) -> bool {
        todo!()
    }

    /// Mints a fresh unique worker session id for an externally bound slot.
    pub(crate) fn mint_worker(&mut self) -> SessionId {
        todo!()
    }

    /// Drops open external slots whose seat, reading, or review no longer exists in `carrying`.
    pub(crate) fn prune_open_slots(&mut self, carrying: &fair_carry::Carrying) {
        todo!()
    }

    /// The session that works for `who`.
    pub(crate) fn of(&self, who: Who) -> Option<(&SessionId, &Member)> {
        todo!()
    }

    /// The session of `seat`.
    pub(crate) fn of_seat(&self, seat: SeatId) -> Option<&SessionId> {
        todo!()
    }

    /// The reader's session, while one runs.
    pub(crate) fn reader(&self) -> Option<&SessionId> {
        todo!()
    }

    /// The name of the next reader.
    pub(crate) fn next_reader(&mut self) -> Who {
        todo!()
    }

    /// A launch for `who` begins.
    pub(crate) fn launch(&mut self, who: Who, launching: Launching) {
        todo!()
    }

    /// The launch for `who` gave the session `id`, which starts its turn on its task.
    pub(crate) fn launched(&mut self, who: Who, id: &SessionId) {
        todo!()
    }

    /// The session that works for `who` while no launch for it is under way: as a launch ends, the session that gave its id while the launch ran.
    pub(crate) fn bound(&self, who: Who) -> Option<SessionId> {
        todo!()
    }

    /// The launch for `who` failed.
    pub(crate) fn unlaunched(&mut self, who: Who) {
        todo!()
    }

    /// Adds the session `id` working for `who`, as a session the runtime started outside a launch, such as the serving session.
    pub(crate) fn seat(&mut self, id: SessionId, member: Member) {
        todo!()
    }

    /// The session `id` goes.
    pub(crate) fn remove(&mut self, id: &SessionId) -> Option<Member> {
        todo!()
    }

    /// Each session the job launched, as the crew holds it: each launch under way, with no id yet, and each launched session by its id, with its kind. The job's record is written from this list and the protocol's lookup finds a caller among it; the serving session is not on it, since the job never launched it.
    pub(crate) fn listed(&self) -> impl Iterator<Item = (Option<&SessionId>, Who, SessionKind)> {
        todo!()
    }

    /// The job's record of the sessions it launched, as [`Crew::listed`] gives them, each in its worktree as `worktree` gives it.
    pub(crate) fn record(
        &self,
        job: JobHash,
        worktree: impl Fn(Who) -> Option<PathBuf>,
    ) -> CrewRecord {
        todo!()
    }

    /// Whether a session of it waits on its login's usage limit, which holds every launch on that login.
    pub(crate) fn limited(&self) -> bool {
        todo!()
    }

    /// Each held launch, which runs now: who it is for, its model, whether it omits project instructions, and the commit it starts from.
    pub(crate) fn release(&mut self) -> Vec<ReleasedLaunch> {
        todo!()
    }

    /// The session that works the task of `holder`, which hears what the engine tells that holder, by [`Who::works`].
    pub(crate) fn holder(&self, holder: TaskHolder) -> Option<(&SessionId, &Member)> {
        todo!()
    }

    /// Empties the crew as its job ends, so its record lists no session.
    pub(crate) fn clear(&mut self) {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_protocol::Returns;

    #[test]
    fn member_undelivered_is_bounded_and_keeps_newest() {
        todo!()
    }

    #[test]
    fn requeued_lines_go_first_and_are_the_first_the_bound_drops() {
        todo!()
    }

    #[test]
    fn a_slot_opened_again_while_a_bind_claims_it_takes_no_second_bind() {
        todo!()
    }

    #[test]
    fn crew_preserves_omit_project_instructions_across_launch_and_release() {
        todo!()
    }
}
