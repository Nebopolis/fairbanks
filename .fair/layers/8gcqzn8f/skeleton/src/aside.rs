//! Non-seat sessions the engine schedules: the job's reviews, which run
//! inside its [`fair_schedule::Room`], and its supervisor, which takes no
//! room. Each lives in the carrying state as a versioned part so it saves and
//! restores with the state. A review counts against the room while active,
//! and waits for room when the room is full.

use fair_project::{ReadCommit, ViewCommit};
use serde::{Deserialize, Serialize};

use crate::ChangeId;

/// A reviewer's id, minted in order by the job's review state (`review1`).
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    fair_base::Numbered,
)]
#[numbered(prefix = "review", what = "reviewer")]
pub struct ReviewerId(u64);

/// A prepared review of a range of the job's work, which the host asks the engine to schedule inside its room.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewAsk {
    target: ReviewTarget,
    /// The commit whose files the range starts from, and the view it reads on.
    from: ReadCommit,
    from_on: ViewCommit,
    fork: ViewCommit,
    /// Whether finishing moves the last-reviewed tip for a next range.
    next: bool,
    /// Whether the reviewer reads every open row.
    whole: bool,
    /// Unix seconds when the review started.
    started: u64,
}

/// What a range review reads: a settled job's tip, or a running change's accepted commit on the change's parent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewTarget(Aim);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Aim {
    Landed(ViewCommit),
    Running {
        change: ChangeId,
        accepted: ReadCommit,
        parent: ViewCommit,
    },
}

impl ReviewTarget {
    /// What the job reads now: the running change's accepted commit on its parent when a change runs, else the slot's tip; none when the slot has neither.
    #[must_use]
    pub fn now(slot: &crate::SlotView<'_>) -> Option<ReviewTarget> {
        todo!()
    }

    /// The view `to`, which a range chosen up to `to` reads.
    #[must_use]
    pub fn chosen(to: ViewCommit) -> ReviewTarget {
        todo!()
    }

    /// The commit whose files the range reads.
    #[must_use]
    pub fn files(&self) -> ReadCommit {
        todo!()
    }

    /// The view the range reads on.
    #[must_use]
    pub(crate) fn on(&self) -> &ViewCommit {
        todo!()
    }

    fn change(&self) -> Option<ChangeId> {
        todo!()
    }
}

/// Where a range review starts, as the host asks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewStart {
    /// From the last tip a finished review of the same kind read, or the job's fork.
    Next,
    /// From the view chosen, or the job's fork when none; with none, the reviewer reads every open row.
    Chosen(Option<ViewCommit>),
}

impl ReviewStart {
    /// Whether finishing moves the last-reviewed tip for a next range.
    #[must_use]
    pub fn next(&self) -> bool {
        todo!()
    }

    fn whole(&self) -> bool {
        todo!()
    }

    fn chosen(&self) -> Option<&ViewCommit> {
        todo!()
    }
}

/// What the engine made of a range review's ask, which the host acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewAsked {
    /// The range has something to read: schedule `ask`.
    Launch(ReviewAsk),
    /// Nothing is left to read of `ask`'s range.
    Read(ReviewAsk),
    /// The target's view has no fork.
    Unforked,
}

/// Why a reviewer's finding or end was not taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewRefused {
    /// No review runs as the caller's: it ended.
    Ended,
    /// A range review while a change runs closes no row.
    WhileChange,
}

/// A review scheduled by the engine: its reviewer id and the prepared review it runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRun {
    /// Its reviewer id.
    pub id: ReviewerId,
    #[serde(flatten)]
    ask: ReviewAsk,
}

impl ReviewRun {
    /// The commit whose files it reviews: the tip, or the running change's accepted commit.
    #[must_use]
    pub fn tip(&self) -> ReadCommit {
        todo!()
    }

    /// The view the range reads on: the tip, or the running change's parent.
    #[must_use]
    pub fn on(&self) -> &ViewCommit {
        todo!()
    }

    /// The commit whose files the range starts from.
    #[must_use]
    pub fn from(&self) -> ReadCommit {
        todo!()
    }

    /// The view the start reads on.
    #[must_use]
    pub fn from_on(&self) -> &ViewCommit {
        todo!()
    }

    /// The job's fork commit.
    #[must_use]
    pub fn fork(&self) -> &ViewCommit {
        todo!()
    }

    /// The running change whose accepted results it reviews, if any; a review of a running change closes no row.
    #[must_use]
    pub fn change(&self) -> Option<ChangeId> {
        todo!()
    }

    /// Unix seconds when it started.
    #[must_use]
    pub fn started(&self) -> u64 {
        todo!()
    }

    /// Whether its reviewer reads every open row.
    #[must_use]
    pub fn whole(&self) -> bool {
        todo!()
    }

    /// Each commit this review names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        todo!()
    }
}

/// The job's reviews: the count that names the next reviewer, the review running in the room, a prepared review waiting for room, the last tip a finished review of a next range read, and the accepted results the last review of a running change read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviews {
    count: u64,
    running: Option<ReviewRun>,
    #[serde(default)]
    waiting: Option<ReviewRun>,
    last: Option<ViewCommit>,
    read_running: Option<(ChangeId, ReadCommit)>,
}

impl Reviews {
    /// The review that runs as `id`. The reviewer's session identity is the host's only link from a session's call to its review.
    #[must_use]
    pub fn of(&self, id: ReviewerId) -> Option<&ReviewRun> {
        todo!()
    }

    /// The review that currently runs in the room.
    #[must_use]
    pub fn running(&self) -> Option<&ReviewRun> {
        todo!()
    }

    /// The prepared review waiting for room.
    #[must_use]
    pub fn waiting(&self) -> Option<&ReviewRun> {
        todo!()
    }

    /// Whether a review runs or waits for room.
    #[must_use]
    pub fn busy(&self) -> bool {
        todo!()
    }

    /// The review of `target` from `start` that began at `started`: the job's fork of the target's view, the start (`start`'s view when it reaches the target's view, else for a next range of a settled job the last tip a finished review read, or for a running change what its last review read, else the fork), and whether the range reaches anything beyond the engine's own files.
    ///
    /// # Errors
    /// When git fails.
    pub fn ask(
        &self,
        repository: &fair_project::Repository,
        target: ReviewTarget,
        start: &ReviewStart,
        started: u64,
    ) -> Result<ReviewAsked, crate::CarryError> {
        todo!()
    }

    fn landed_from(
        &self,
        repository: &fair_project::Repository,
        tip: &ViewCommit,
        (next, chosen): (bool, Option<&ViewCommit>),
    ) -> Result<Option<ViewCommit>, crate::CarryError> {
        todo!()
    }

    /// Whether a finished review read `target` last.
    #[must_use]
    pub fn read(&self, target: &ReviewTarget) -> bool {
        todo!()
    }

    fn read_by(&self, change: ChangeId) -> Option<ReadCommit> {
        todo!()
    }

    /// Queues `ask` to launch once room opens; returns `None` if a review already runs or waits.
    pub(crate) fn queue(&mut self, ask: ReviewAsk) -> Option<ReviewerId> {
        todo!()
    }

    /// Moves the waiting review into running when room opens.
    pub(crate) fn take_waiting(&mut self) -> Option<ReviewRun> {
        todo!()
    }

    /// Marks what `ask` reads as read where it reads the next range, as one that finished or had nothing to review: a chosen range says nothing of what lies before it.
    pub(crate) fn mark_read(&mut self, ask: &ReviewAsk) {
        todo!()
    }

    /// Ends the running review; when `finished`, advances the next-range watermark.
    pub(crate) fn finish_running(&mut self, finished: bool) {
        todo!()
    }

    /// Drops any running or waiting review when the job finishes.
    pub(crate) fn clear_active(&mut self) {
        todo!()
    }

    /// Each commit the reviews state names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        todo!()
    }
}

/// Where the job's supervisor stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SupervisorState {
    /// None runs, and the next need launches one.
    #[default]
    Absent,
    /// Needed, and launched by the engine's next answer.
    Waiting,
    /// Launched, and no observe pass has seen it run yet.
    Launched,
    /// An observe pass saw it run.
    Alive,
    /// It was lost before any pass saw it run; the event sequence holds it for a person's relaunch.
    Held(u64),
}

/// What an observe pass over a seated supervisor asks the host to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupervisorObserve {
    /// It is running and already recorded alive; nothing to move.
    Quiet,
    /// It is running and has not yet been recorded alive; mark it alive.
    MarkAlive,
    /// It ended before any pass saw it run; retire it and hold it on a stall event.
    HoldOnEnd,
    /// It ended after being seen alive (or in another state); retire and end it cleanly.
    End,
}

/// The job's supervisor state and the newest event sequence it was launched or woken for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Supervising {
    state: SupervisorState,
    heard: Option<u64>,
}

impl Supervising {
    /// Where the supervisor stands.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn state(&self) -> SupervisorState {
        todo!()
    }

    /// What an observe pass over a seated supervisor should do given whether the session is currently `running`.
    #[must_use]
    pub fn observe(&self, running: bool) -> SupervisorObserve {
        todo!()
    }

    /// The newest event sequence the supervisor was launched or woken for.
    #[must_use]
    pub fn heard(&self) -> Option<u64> {
        todo!()
    }

    /// Whether the supervisor is currently held on the stall event sequence `seq` awaiting a person's relaunch.
    #[must_use]
    pub fn is_held_on(&self, seq: u64) -> bool {
        todo!()
    }

    /// Whether no supervisor is running, waiting, or held.
    #[must_use]
    pub fn absent(&self) -> bool {
        todo!()
    }

    /// Whether the supervisor is needed and not yet launched.
    #[must_use]
    pub(crate) fn waiting(&self) -> bool {
        todo!()
    }

    /// Records that an event up to `heard` needs the supervisor; queues a launch if absent.
    pub(crate) fn need(&mut self, heard: Option<u64>) {
        todo!()
    }

    /// Whether the supervisor is launched and not ended.
    #[must_use]
    pub(crate) fn active(&self) -> bool {
        todo!()
    }

    /// Marks the waiting supervisor as launched.
    pub(crate) fn launch(&mut self) {
        todo!()
    }

    /// Whether the supervisor is already observed running.
    #[must_use]
    pub(crate) fn is_alive(&self) -> bool {
        todo!()
    }

    /// Marks the supervisor as observed running.
    pub(crate) fn alive(&mut self) {
        todo!()
    }

    /// Ends the supervisor session, holding it on `held` if lost before it was seen running.
    pub(crate) fn ended(&mut self, held: Option<u64>) {
        todo!()
    }

    /// Releases a held supervisor so the next need may launch one.
    pub(crate) fn release(&mut self) {
        todo!()
    }

    /// Clears any active or waiting supervisor when the job finishes.
    pub(crate) fn clear_active(&mut self) {
        todo!()
    }
}
