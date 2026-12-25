//! Non-seat sessions the engine schedules: the job's reviews, which run
//! inside its [`fair_schedule::Room`], and its supervisor, which takes no
//! room. Each lives in the carrying state as a versioned part so it saves and
//! restores with the state. A review counts against the room while active,
//! and waits for room when the room is full.

use std::collections::BTreeSet;

use fair_project::{ReadCommit, ViewCommit};
use serde::{Deserialize, Serialize};

use crate::ChangeId;
use crate::mismatch::{AnswerRefused, MismatchId};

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
    /// The mismatches a settle asks it to look into, which are then all it reads for.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    mismatches: BTreeSet<MismatchId>,
}

impl ReviewAsk {
    /// It as a settle asks it, about `mismatches` alone.
    pub(crate) fn about(self, mismatches: BTreeSet<MismatchId>) -> ReviewAsk {
        ReviewAsk {
            next: false,
            mismatches,
            ..self
        }
    }

    /// Each commit it names.
    fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        each(&self.from);
        each(&self.target.files());
        each(self.target.on());
        each(&self.from_on);
        each(&self.fork);
    }
}

/// The seconds since the Unix epoch, which a review's start is counted in.
#[must_use]
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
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
        match slot.change() {
            Some(change) => Some(ReviewTarget(Aim::Running {
                change: change.id(),
                accepted: change.accepted().clone(),
                parent: change.parent().clone(),
            })),
            None => slot.tip().map(|tip| ReviewTarget(Aim::Landed(tip.clone()))),
        }
    }

    /// The view `to`, which a range chosen up to `to` reads.
    #[must_use]
    pub fn chosen(to: ViewCommit) -> ReviewTarget {
        ReviewTarget(Aim::Landed(to))
    }

    /// The commit whose files the range reads.
    #[must_use]
    pub fn files(&self) -> ReadCommit {
        match &self.0 {
            Aim::Landed(to) => to.clone().into(),
            Aim::Running { accepted, .. } => accepted.clone(),
        }
    }

    /// The view the range reads on.
    #[must_use]
    pub(crate) fn on(&self) -> &ViewCommit {
        match &self.0 {
            Aim::Landed(to) => to,
            Aim::Running { parent, .. } => parent,
        }
    }

    fn change(&self) -> Option<ChangeId> {
        match &self.0 {
            Aim::Landed(_) => None,
            Aim::Running { change, .. } => Some(*change),
        }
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
        matches!(self, ReviewStart::Next)
    }

    fn whole(&self) -> bool {
        matches!(self, ReviewStart::Chosen(None))
    }

    fn chosen(&self) -> Option<&ViewCommit> {
        match self {
            ReviewStart::Next | ReviewStart::Chosen(None) => None,
            ReviewStart::Chosen(Some(from)) => Some(from),
        }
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
    /// Its answers do not answer what it was asked.
    Answers(AnswerRefused),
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
        self.ask.target.files()
    }

    /// The view the range reads on: the tip, or the running change's parent.
    #[must_use]
    pub fn on(&self) -> &ViewCommit {
        self.ask.target.on()
    }

    /// The commit whose files the range starts from.
    #[must_use]
    pub fn from(&self) -> ReadCommit {
        self.ask.from.clone()
    }

    /// The view the start reads on.
    #[must_use]
    pub fn from_on(&self) -> &ViewCommit {
        &self.ask.from_on
    }

    /// The job's fork commit.
    #[must_use]
    pub fn fork(&self) -> &ViewCommit {
        &self.ask.fork
    }

    /// The running change whose accepted results it reviews, if any; a review of a running change closes no row.
    #[must_use]
    pub fn change(&self) -> Option<ChangeId> {
        self.ask.target.change()
    }

    /// Unix seconds when it started.
    #[must_use]
    pub fn started(&self) -> u64 {
        self.ask.started
    }

    /// Whether its reviewer reads every open row.
    #[must_use]
    pub fn whole(&self) -> bool {
        self.ask.whole
    }

    /// The mismatches a settle asks it to look into, none for a review a caller asked.
    #[must_use]
    pub fn mismatches(&self) -> &BTreeSet<MismatchId> {
        &self.ask.mismatches
    }
}

/// The job's reviews: the count that names the next reviewer, the review running in the room, a prepared review waiting for room, the review a settle asked behind either, the last tip a finished review of a next range read, and the accepted results the last review of a running change read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviews {
    count: u64,
    running: Option<ReviewRun>,
    #[serde(default)]
    waiting: Option<ReviewRun>,
    /// The review the last settle asked while another ran or waited, which comes next.
    #[serde(default)]
    due: Option<ReviewAsk>,
    last: Option<ViewCommit>,
    read_running: Option<(ChangeId, ReadCommit)>,
}

impl Reviews {
    /// The review that runs as `id`. The reviewer's session identity is the host's only link from a session's call to its review.
    #[must_use]
    pub fn of(&self, id: ReviewerId) -> Option<&ReviewRun> {
        self.running.iter().find(|run| run.id == id)
    }

    /// The review that currently runs in the room.
    #[must_use]
    pub fn running(&self) -> Option<&ReviewRun> {
        self.running.as_ref()
    }

    /// The prepared review waiting for room.
    #[must_use]
    pub fn waiting(&self) -> Option<&ReviewRun> {
        self.waiting.as_ref()
    }

    /// Whether a review runs or waits for room.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.running.is_some() || self.waiting.is_some()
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
        let Some(fork) = repository.fork(target.on())? else {
            return Ok(ReviewAsked::Unforked);
        };
        let (from, from_on) = match &target.0 {
            Aim::Landed(to) => {
                let from = self.landed_from(repository, to, (start.next(), start.chosen()))?;
                let from = from.unwrap_or_else(|| fork.clone());
                (ReadCommit::from(from.clone()), from)
            }
            Aim::Running { change, parent, .. } => {
                match self.landed_from(repository, parent, (false, start.chosen()))? {
                    Some(from) => (ReadCommit::from(from.clone()), from),
                    None => match self.read_by(*change).filter(|_| start.next()) {
                        Some(read) => (read, parent.clone()),
                        None => (ReadCommit::from(fork.clone()), fork.clone()),
                    },
                }
            }
        };
        let to = target.files();
        let ask = ReviewAsk {
            target,
            from,
            from_on,
            fork,
            next: start.next(),
            whole: start.whole(),
            started,
            mismatches: BTreeSet::new(),
        };
        if ask.from == to {
            return Ok(ReviewAsked::Read(ask));
        }
        let (was, now) = (repository.at(&ask.from)?, repository.at(&to)?);
        let left_out: Vec<fair_project::PathRule> = (fair_propagate::engine_files().into_iter())
            .map(fair_project::PathRule::file)
            .collect();
        if now.stat_since(&was, &left_out)?.is_empty() {
            return Ok(ReviewAsked::Read(ask));
        }
        Ok(ReviewAsked::Launch(ask))
    }

    /// The review of `tip` a settle may ask about what its checks found there, whether or not its range has anything to read; none where the tip's view has no fork.
    pub(crate) fn settle_ask(
        &self,
        repository: &fair_project::Repository,
        tip: &ViewCommit,
    ) -> Result<Option<ReviewAsk>, crate::CarryError> {
        let target = ReviewTarget::chosen(tip.clone());
        let asked = self.ask(repository, target, &ReviewStart::Next, unix_now())?;
        Ok(match asked {
            ReviewAsked::Launch(ask) | ReviewAsked::Read(ask) => Some(ask),
            ReviewAsked::Unforked => None,
        })
    }

    /// The mismatches the review that runs or waits was asked about.
    pub(crate) fn looked_into(&self) -> BTreeSet<MismatchId> {
        (self.running.iter().chain(&self.waiting))
            .flat_map(|run| run.mismatches().iter().copied())
            .collect()
    }

    fn landed_from(
        &self,
        repository: &fair_project::Repository,
        tip: &ViewCommit,
        (next, chosen): (bool, Option<&ViewCommit>),
    ) -> Result<Option<ViewCommit>, crate::CarryError> {
        let Some(from) = chosen.or(self.last.as_ref().filter(|_| next)) else {
            return Ok(None);
        };
        let (start, end) = (repository.laid(from)?, repository.laid(tip)?);
        Ok(repository
            .is_ancestor(&start.code, &end.code)?
            .then(|| from.clone()))
    }

    /// Whether a finished review read `target` last.
    #[must_use]
    pub fn read(&self, target: &ReviewTarget) -> bool {
        match &target.0 {
            Aim::Landed(to) => self.last.as_ref() == Some(to),
            Aim::Running {
                change, accepted, ..
            } => matches!(&self.read_running, Some((of, read)) if of == change && read == accepted),
        }
    }

    fn read_by(&self, change: ChangeId) -> Option<ReadCommit> {
        match &self.read_running {
            Some((of, read)) if *of == change => Some(read.clone()),
            Some(_) | None => None,
        }
    }

    /// Queues `ask` to launch once room opens; returns `None` if a review already runs or waits.
    pub(crate) fn queue(&mut self, ask: ReviewAsk) -> Option<ReviewerId> {
        if self.busy() {
            return None;
        }
        self.count += 1;
        let id = ReviewerId(self.count);
        self.waiting = Some(ReviewRun { id, ask });
        Some(id)
    }

    /// Keeps what the last settle asks, if anything, in place of what an earlier one asked: it waits for room, or behind the review that runs or waits.
    pub(crate) fn settle_asks(&mut self, ask: Option<ReviewAsk>) {
        self.due = ask;
        self.take_due();
    }

    fn take_due(&mut self) {
        if !self.busy()
            && let Some(ask) = self.due.take()
        {
            let _ = self.queue(ask);
        }
    }

    /// Moves the waiting review into running when room opens.
    pub(crate) fn take_waiting(&mut self) -> Option<ReviewRun> {
        let run = self.waiting.take()?;
        self.running = Some(run.clone());
        Some(run)
    }

    /// Marks what `ask` reads as read, for a next range that had nothing to review.
    pub(crate) fn mark_read(&mut self, ask: &ReviewAsk) {
        if !ask.next {
            return;
        }
        match &ask.target.0 {
            Aim::Running {
                change, accepted, ..
            } => self.read_running = Some((*change, accepted.clone())),
            Aim::Landed(tip) => self.last = Some(tip.clone()),
        }
    }

    /// Ends the running review, behind which the one a settle asked comes; when `finished`, advances the next-range watermark.
    pub(crate) fn finish_running(&mut self, finished: bool) {
        let Some(ask) = self.running.take().map(|run| run.ask) else {
            return;
        };
        if finished {
            match ask.target.0 {
                Aim::Running {
                    change, accepted, ..
                } => self.read_running = Some((change, accepted)),
                Aim::Landed(tip) => {
                    if ask.next {
                        self.last = Some(tip);
                    }
                }
            }
        }
        self.take_due();
    }

    /// Drops every review that runs, waits or is due when the job finishes.
    pub(crate) fn clear_active(&mut self) {
        self.running = None;
        self.waiting = None;
        self.due = None;
    }

    /// Each commit the reviews state names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        for run in self.running.iter().chain(&self.waiting) {
            run.ask.commits(each);
        }
        if let Some(ask) = &self.due {
            ask.commits(each);
        }
        if let Some(last) = &self.last {
            each(last);
        }
        if let Some((_, read)) = &self.read_running {
            each(read);
        }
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
        self.state
    }

    /// What an observe pass over a seated supervisor should do given whether the session is currently `running`.
    #[must_use]
    pub fn observe(&self, running: bool) -> SupervisorObserve {
        if running {
            match self.state {
                SupervisorState::Alive => SupervisorObserve::Quiet,
                SupervisorState::Absent
                | SupervisorState::Waiting
                | SupervisorState::Launched
                | SupervisorState::Held(_) => SupervisorObserve::MarkAlive,
            }
        } else {
            match self.state {
                SupervisorState::Launched => SupervisorObserve::HoldOnEnd,
                SupervisorState::Absent
                | SupervisorState::Waiting
                | SupervisorState::Alive
                | SupervisorState::Held(_) => SupervisorObserve::End,
            }
        }
    }

    /// The newest event sequence the supervisor was launched or woken for.
    #[must_use]
    pub fn heard(&self) -> Option<u64> {
        self.heard
    }

    /// Whether the supervisor is currently held on the stall event sequence `seq` awaiting a person's relaunch.
    #[must_use]
    pub fn is_held_on(&self, seq: u64) -> bool {
        self.state == SupervisorState::Held(seq)
    }

    /// Whether no supervisor is running, waiting, or held.
    #[must_use]
    pub fn absent(&self) -> bool {
        self.state == SupervisorState::Absent
    }

    /// Whether the supervisor is needed and not yet launched.
    #[must_use]
    pub(crate) fn waiting(&self) -> bool {
        self.state == SupervisorState::Waiting
    }

    /// Records that an event up to `heard` needs the supervisor; queues a launch if absent.
    pub(crate) fn need(&mut self, heard: Option<u64>) {
        if heard.is_some() {
            self.heard = heard;
        }
        if self.state == SupervisorState::Absent {
            self.state = SupervisorState::Waiting;
        }
    }

    /// Whether the supervisor is launched and not ended.
    #[must_use]
    pub(crate) fn active(&self) -> bool {
        matches!(
            self.state,
            SupervisorState::Launched | SupervisorState::Alive
        )
    }

    /// Marks the waiting supervisor as launched.
    pub(crate) fn launch(&mut self) {
        if self.state == SupervisorState::Waiting {
            self.state = SupervisorState::Launched;
        }
    }

    /// Whether the supervisor is already observed running.
    #[must_use]
    pub(crate) fn is_alive(&self) -> bool {
        self.state == SupervisorState::Alive
    }

    /// Marks the supervisor as observed running.
    pub(crate) fn alive(&mut self) {
        self.state = SupervisorState::Alive;
    }

    /// Ends the supervisor session, holding it on `held` if lost before it was seen running.
    pub(crate) fn ended(&mut self, held: Option<u64>) {
        self.state = match held {
            Some(event) => SupervisorState::Held(event),
            None => SupervisorState::Absent,
        };
    }

    /// Releases a held supervisor so the next need may launch one.
    pub(crate) fn release(&mut self) {
        self.state = SupervisorState::Absent;
    }

    /// Clears any active or waiting supervisor when the job finishes.
    pub(crate) fn clear_active(&mut self) {
        if matches!(
            self.state,
            SupervisorState::Waiting | SupervisorState::Launched | SupervisorState::Alive
        ) {
            self.state = SupervisorState::Absent;
        }
    }
}
