//! The job's sessions as the host oversees them: the end of a worker's turn,
//! each observe pass over the runtime's list, a wake that fails, and the
//! stall event each raises, which a person decides by waking the worker,
//! relaunching its task on a new seat, or retiring a worker with no task. A
//! session holds one stall event at a time, which closes once it no longer
//! applies. A reviewer's stall offers nothing: it ends the review.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use fair_agent::{Observed, SessionId, SessionState, Usage};
use fair_carry::{Relaunch, ReviewerId, SeatId, SessionEnd, TaskHolder};
use fair_project::ReadCommit;
use fair_protocol::EventId;
use fair_protocol::events::{EventChoice, Fact, HostOp, Ruled, Stall, Told};

use super::Job;
use super::crew::{Stalled, Turn};
use super::edge::Seated;
use super::lanes::Lane;
use super::owner::{Owner, Then};
use crate::Error;
use crate::events::asked_on_task_of;
use crate::ids::Who;

/// The edits the worktree of the session of `who` holds over `input`, committed through the engine.
pub(super) fn kept(job: &Job, who: Who, input: &ReadCommit) -> Result<ReadCommit, Error> {
    todo!()
}

/// Whether the session `id` runs as the pass that read `observed` and found `hung` sees it: listed, not ended, and not hung.
pub(super) fn runs(observed: &[Observed], hung: &[SessionId], id: &SessionId) -> bool {
    todo!()
}

/// The observe passes in a row a worker idle on its task takes before its stall is raised.
const IDLE_PASSES: u8 = 2;

/// `stall` rendered as engine words, used as the reason when the host stops relaunching a stalled seat or reader.
fn stall_words(stall: Stall) -> fair_carry::LayerWords {
    todo!()
}

/// Why a seat's worktree edits could not be kept, paired with `why` when the session also had a reason to close.
fn unkept_words(err: &Error, why: Option<&fair_carry::LayerWords>) -> fair_carry::LayerWords {
    todo!()
}

/// What reading a seat's worktree edits produced before closing its session.
enum Kept {
    /// The seat held no working task (for example `Handed`), so no edits were read and the session and its worktree may retire.
    NoTask,
    /// The session's worktree was never reset to this task, so it holds no edits of it and the session may retire.
    Unbegun,
    /// The worktree's standing edits were committed over the task's input.
    Saved(ReadCommit),
    /// The worktree's edits could not be read; the session stops while its worktree stays on disk, and the task sticks with the reason.
    Failed(Error),
}

/// How closing a holder's session reports to the engine once any seat edits are read.
enum CloseAction {
    Relaunch {
        model: Option<fair_base::ModelName>,
        by: Option<fair_base::Speaker>,
        why: Option<fair_carry::LayerWords>,
        ran: bool,
    },
    End {
        why: Option<fair_carry::LayerWords>,
    },
}

impl CloseAction {
    /// The reason this close carries, if any.
    fn why(self) -> Option<fair_carry::LayerWords> {
        todo!()
    }

    /// The end the engine hears of this close, with the edits `kept`.
    fn end(self, kept: Option<ReadCommit>) -> SessionEnd {
        todo!()
    }
}

/// A session's usage as an observe pass last read it, whatever the session works for, and the measure of how long it has shown no progress, which begins again as it is woken or given a task, a check it waits on ends, or a stall about it opens.
pub(super) struct Progress {
    usage: Option<Usage>,
    quiet: Option<Quiet>,
}

/// Whether a session read as working at the last pass, with when its usage last moved, or when the measure began again.
struct Quiet {
    working: bool,
    since: Instant,
}

impl Owner {
    /// The answer to the end of the turn of the session `seated`, which hands its task, reading or review back as it says: sent back once when it did not hand it back, waits on neither its login's usage limit, a question of its own nor a queued check, and was told no line that wakes it during the turn, with the verdict that sent its last result back or how to hand it back, or let go; a session sent back that stops again raises a stall. A session whose server has not listed its tools hears nothing yet.
    pub(super) fn turn_ended(&mut self, seated: &Seated) -> Option<Told> {
        todo!()
    }

    /// The session `id`'s server listed its tools: its feed carries lines from now on, and a task it holds is told.
    pub(super) fn seated(&mut self, id: &SessionId) {
        todo!()
    }

    /// Looks at every check asked for and not yet heard: opens an event offering `stop` for each that [`fair_run::Checks::stuck`] finds to stand still, and closes the event of each that ended or gets on again. One that stands still for another reason by now gets an event anew, so an open event says what is so.
    pub(super) fn observe_checks(&mut self, now: Instant) {
        todo!()
    }

    /// One observe pass over the runtime's list as of `now`: a job that owes work with nothing running raises its fault; a session that waits on its login's usage limit is left be, and launches held for the limit run once none waits; each session's progress is measured, whatever it works for; each worker's session as it reads now moves its idle count, raises its stall or closes the stall it got over; a reader whose session is gone ends as the engine hears, and one hung on its reading raises its stall; a reviewer or the supervisor hung reads as lost.
    pub(super) fn observed(&mut self, observed: &[Observed], now: Instant) {
        todo!()
    }

    /// Whether the session `id` of `who`, which reads as `seen` at `now`, waits on its login's usage limit, so this pass leaves it be: a turn that ended on a limit that still holds records the limit once, whether or not the session still runs, and the pass that finds the limit lifted on a running session that a turn's end would push on wakes it to go on, as a person's wake would. A session its runtime no longer lists, such as one of another login, waits on no limit, and once a limit lifted the pass reads an ended session as any other.
    fn waits_on_limit(
        &mut self,
        id: &SessionId,
        who: Who,
        seen: Option<&Observed>,
        now: SystemTime,
    ) -> bool {
        todo!()
    }

    /// Whether the session `id`, which reads as `state` and has shown no progress for `quiet`, is hung: working, waiting on no check of its own, with no progress for as long as its runtime lets a healthy one show none. The one measure of a hung session, whatever it works for.
    fn hung(&self, id: &SessionId, state: Option<SessionState>, quiet: Option<Duration>) -> bool {
        todo!()
    }

    /// The one decision of whether the host relaunches `holder`, worked by the session `id`, none when its launch gave none, or leaves it to a person: `WaitsOnPerson` while that session waits on a question or an `Uncarried` decision stands on the task, `Allowed` while it holds unreturned work under the host relaunch bound, and `Exhausted` otherwise.
    pub(super) fn host_relaunch(&self, id: Option<&SessionId>, holder: TaskHolder) -> Relaunch {
        todo!()
    }

    /// Handles a silent, blocked, idle, undone, unbriefed, unwoken, or unlisted session `id` of `who`: a reviewer's goes to `stalled_reviewer`; any other raises the stall for a person when it holds no unreturned work (such as a `Handed` task), leaves it alone while it waits on a person, relaunches it through the shared relaunch path while under the host relaunch bound, or ends it for a person with `stall` as the reason.
    fn stalled_holder(&mut self, id: &SessionId, who: Who, stall: Stall) {
        todo!()
    }

    /// The session `id` stalled with `review` unfinished: one let go between turns with nothing said, as a pause leaves it, is first told what it owes; any other ends its review, so the next one reads the range again, and an event says why.
    fn stalled_reviewer(&mut self, id: &SessionId, review: ReviewerId, stall: Stall) {
        todo!()
    }

    /// One pass over the session `id` of `who`, which holds no seat, a reader or a reviewer: a working, blocked, or idle one goes through the shared stall decision; a gone reader relaunches or drops the reading, and a gone reviewer is `reviewer_seen`'s.
    fn unseated_observed(
        &mut self,
        id: &SessionId,
        who: Who,
        state: Option<SessionState>,
        quiet: Option<Duration>,
        hung: bool,
    ) {
        todo!()
    }

    /// A pass found the session `id` of `who` working, with no progress for `quiet`, none when it moved or its runtime measures none: once it moved, its idle count starts again and a stall about it closes, and when `hung` while it holds work it has not handed back, it asks the shared stall decision. A reading of working with no progress keeps the idle count, so a session its runtime lists now idle, now working, while it does nothing still counts as idle.
    fn working_observed(&mut self, id: &SessionId, who: Who, quiet: Option<Duration>, hung: bool) {
        todo!()
    }

    /// Keeps the session `id`'s reading `seen` as of `now`, and says how long it has shown no progress, a reading that is absent included, when its runtime `measures` progress: none when its reading moved since the last pass or its runtime measures none. The measure begins at the first pass after it began again, and at a pass that finds it working after any other state.
    fn quiet_for(
        &mut self,
        id: &SessionId,
        seen: &Observed,
        measures: bool,
        now: Instant,
    ) -> Option<Duration> {
        todo!()
    }

    /// Begins the measure of the session `id`'s progress again from the next pass, as it is woken or given a task or a stall about it opens, so what it did before counts for none of them.
    pub(super) fn restart_quiet(&mut self, id: &SessionId) {
        todo!()
    }

    /// Whether the session `id`'s context, as the last observe pass read it, is past the fullest its runtime lets a session take a new task with: never with no reading or no bound.
    pub(super) fn context_full(&self, id: &SessionId) -> bool {
        todo!()
    }

    /// One pass over the session `id` of `seat`, which reads as `state`, or is unlisted, and has shown no progress for `quiet`, none when it moved or its runtime measures no progress, and is `hung` or not.
    fn seat_observed(
        &mut self,
        id: &SessionId,
        seat: SeatId,
        state: Option<SessionState>,
        quiet: Option<Duration>,
        hung: bool,
    ) {
        todo!()
    }

    /// One more pass found the session `id` of `who` out of work on its task or reading: the second in a row asks the shared stall decision, unfed when lines wait for its feed, or ended when `gone`.
    fn idle_pass(&mut self, id: &SessionId, who: Who, gone: bool) {
        todo!()
    }

    /// The session `id` of `seat` ended while it held a task: its record goes and any open stall closes; once its edits are read on its seat's lane, the shared relaunch decision either relaunches it with its kept edits or leaves it stuck for a person with its runtime's reason. Edits that cannot be read stop the session while leaving its worktree on disk and stick the task with the reason.
    fn seat_ended(&mut self, id: &SessionId, seat: SeatId) {
        todo!()
    }

    /// Whether the worktree of `seat`'s session `member` was reset to the input of the task the seat holds, so what it holds over that input is that task's edits: before the reset it holds what the session's last task left.
    fn begun(&self, seat: SeatId, member: Option<&super::crew::Member>) -> bool {
        todo!()
    }

    /// Reads, on `seat`'s lane, the edits its session's worktree holds over its task's input, committed, where the session's worktree was `begun` on the task, and runs `also` there after, and gives both to `then` on the owner.
    fn keep_and<T: Send + 'static>(
        &mut self,
        seat: SeatId,
        begun: bool,
        also: impl FnOnce(&Job) -> T + Send + 'static,
        then: Then<(Kept, T)>,
    ) {
        todo!()
    }

    /// A wake of the session `id` failed: one that was to take a task or go on with it goes with its edits kept, so its holder's task takes a new session, whose relaunch counts only where this one had begun the task; one that was to hear a line routes through the shared stall decision when on a task or reading, or raises a retire notice with no task. A session that stands for no task holder is left as it is.
    pub(super) fn unwoken(&mut self, id: &SessionId, who: Who, for_task: bool) {
        todo!()
    }

    /// Raises `stall` about the session `id`, unless a stall about it is open: on a task it offers a wake when its session can hear one, and a relaunch; with no task, a retire.
    pub(super) fn stall(&mut self, id: &SessionId, stall: Stall, on_task: bool) {
        todo!()
    }

    /// Records the stall event `stall` about the session `id`, offering `offers`.
    fn raise_stall(&mut self, id: &SessionId, stall: Stall, offers: Vec<EventChoice>) -> EventId {
        todo!()
    }

    /// Closes the stall event open about the session `id`.
    pub(super) fn unstall(&mut self, id: &SessionId) {
        todo!()
    }

    /// Closes each stall event that no longer applies after a move: one about a task or a reading whose session no longer works on it, and one about a session with no task that took one.
    pub(super) fn stalls_moved(&mut self) {
        todo!()
    }

    /// Finishes closing `seat`'s session `id` once `keep_and` read its edits: always stops the session, removes the worktree and runtime record when edits were kept or there were none to lose, and keeps the worktree on disk while sticking the task when edits could not be read.
    fn finish_seat_close(&mut self, id: SessionId, seat: SeatId, kept: Kept, action: CloseAction) {
        todo!()
    }

    /// Closes `id` of `who`, closing any open stall about it, keeps its edits when it holds a seat, always stops the session, removes the worktree only when its edits were kept (or for a reader, a worktree never reset to the task, or a seat with no working task), and notifies the engine per `action`.
    fn close_holder(&mut self, id: SessionId, who: Who, action: CloseAction) {
        todo!()
    }

    /// Closes `id` of `who`, closing any open stall about it, and hands its task or reading to a new session with any kept edits and `model`. `by` is `Some` when a person chose relaunch and `None` when the host relaunched automatically.
    fn relaunch_session(
        &mut self,
        id: SessionId,
        who: Who,
        model: Option<fair_base::ModelName>,
        by: Option<fair_base::Speaker>,
        why: Option<fair_carry::LayerWords>,
    ) {
        todo!()
    }

    /// Closes `id` of `who`, closing any open stall about it, keeps its edits when it holds a seat, and ends its seat or reading for a person with `why`.
    fn end_holder(&mut self, id: SessionId, who: Who, why: Option<fair_carry::LayerWords>) {
        todo!()
    }

    /// Stops the check that `event` was raised for, recording `ruled` and closing `event`.
    ///
    /// # Errors
    /// When `event` is not an open stuck-check event.
    pub(super) fn check_stopped(&mut self, event: EventId, ruled: Ruled) -> Result<(), Error> {
        todo!()
    }

    /// A person's choice on the stall event `event`, recorded as `ruled` once its session is found: a wake tells the worker its task is not handed back and wakes it, a relaunch gives its task to a new seat with the edits it kept and `model`, and a retire lets a worker with no task go.
    ///
    /// # Errors
    /// When the event is about no session the host holds.
    pub(super) fn stall_decided(
        &mut self,
        event: EventId,
        ruled: Ruled,
        choice: &EventChoice,
    ) -> Result<(), Error> {
        todo!()
    }

    /// Whether the session `id` of `who` is told to go on with its work when it stops: it holds work it has not handed back, and waits on neither a person nor a queued check of its own.
    fn pushed_on(&self, id: &SessionId, who: Who) -> bool {
        todo!()
    }

    /// Whether the session `id` waits on a queued check run of its own that has not ended yet.
    fn waits_on_check(&self, id: &SessionId) -> bool {
        todo!()
    }

    /// Whether the session `id` waits on an open question of the task `holder` holds: one it asked itself, or one logged without its asker. A session that took the task over asked none of them.
    fn waits_on_question(&self, id: Option<&SessionId>, holder: TaskHolder) -> bool {
        todo!()
    }

    /// Closes each open question whose task is over, whether or not a seat still holds it. One logged without its task closes when the engine tells its seat the task ended.
    pub(super) fn close_finished_questions(&mut self) {
        todo!()
    }

    /// Whether the session `id` waits on a person: an open question of its own or an `Uncarried` decision on its task.
    fn waits_on_person(&self, id: &SessionId) -> bool {
        todo!()
    }

    /// Whether the session of `who` holds a task the change in the slot runs.
    pub(super) fn holds_task(&self, who: Who) -> bool {
        todo!()
    }

    /// Whether the session of `who` holds work a stall about it is on: a task the change in the slot runs, or the edit's reading.
    fn on_task(&self, who: Who) -> bool {
        todo!()
    }

    /// Whether the session of `who` holds work it has not handed back: the edit it reads, the review it runs, or its seat's working task. A paused job takes no review's end, so a reviewer then owes none until the resume.
    pub(super) fn holds_unreturned(&self, who: Who) -> bool {
        todo!()
    }

    /// Whether the session `id` read its current task with `brief`.
    fn briefed(&self, id: &SessionId, who: Who) -> bool {
        todo!()
    }

    /// Whether the session `id` read `task` with `brief`, so it holds that task.
    pub(super) fn briefed_on(&self, id: &SessionId, task: fair_carry::TaskId) -> bool {
        todo!()
    }
}
