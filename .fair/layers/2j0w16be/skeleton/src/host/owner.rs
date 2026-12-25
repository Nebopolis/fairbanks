//! The owner: the one thread that holds the engine's state and the host's
//! own, and turns each input into one engine move. Every answer the engine
//! gives runs in one place, [`Owner::go`]: each fact is recorded as an event
//! as the engine said it, the decisions it waits on are read from its view
//! and never copied, the move is saved with them in one write, and only then
//! does each action run, a read, a land or a settle's checks on its lane and
//! each session effect on its session's. Slow work reads only what the owner
//! gave it and comes back as an input.

use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use fair_agent::{Launch, SessionId};
use fair_base::{ReadKind, Speaker};
use fair_carry::{
    Action, FreshStart, Head, JobStands, LandRan, Move, Next, ReadKey, ReadOrder, Refused,
    ReviewerId, SeatId, SeatMove, SessionEnd, SlotReadout, Start, TaskHolder, Tell,
};
use fair_project::{DesignFinished, ReadCommit};
use fair_protocol::OnDisk;
use fair_protocol::events::{Fact, FeedItem, HostOp, Told};
use fair_protocol::views::{CheckReply, Finished};
use fair_run::{Hear, RunNumber};

use super::crew::{Held, Launching, OpenSlotState, ReleasedLaunch};
use super::lanes::{Lane, Piece, Runner, SlowKind};
use super::life::{Finish, Life};
use super::store::{Awaited, Store};
use super::{Job, Published, Shared, edge};
use crate::Error;
use crate::error::WorkPanicked;
use crate::events::{Feeds, asked_on_task_of};
use crate::ids::Who;
use crate::state::RuntimeEntry;

/// An input to the owner: what a call, a lane or the watcher asks it to do.
pub(super) type Input = Box<dyn FnOnce(&mut Owner) + Send>;

/// The calls that wait at the owner before a caller waits to send.
const CALLS: usize = 256;

/// A reply deferred until the owner flushes this turn's save and publish.
type DeferredReply = Box<dyn FnOnce() + Send>;

/// A reply a call waits for, which the owner keeps once after the turn's save and publish flush.
pub(super) struct Promise<R> {
    reply: Sender<R>,
    deliver: Sender<DeferredReply>,
}

impl<R: Send + 'static> Promise<R> {
    /// Queues `value` for the caller; delivered once the owner flushes this turn. A caller that stopped waiting hears nothing.
    pub(super) fn keep(self, value: R) {
        todo!()
    }
}

/// The calls queue to the owner, and its thread, which the queue's drop joins.
pub(super) struct Calls {
    to: Option<Sender<Input>>,
    deliver: Sender<DeferredReply>,
    thread: Option<JoinHandle<()>>,
    /// Disconnects once the owner's thread ends, so a call whose input it never ran stops waiting.
    stopped: Receiver<()>,
    /// Whether the job finished, which its owner says before its thread ends.
    finished: Arc<AtomicBool>,
    /// A call's reply waits until the work it left due ran, as a test's queue runs it.
    pub(super) settles: bool,
}

impl Calls {
    /// The queue to the owner, for a piece that sends its end as an input of its own.
    pub(super) fn sender(&self) -> Option<Sender<Input>> {
        todo!()
    }

    /// Sends `input`; false when the owner stopped.
    pub(super) fn send(&self, input: Input) -> bool {
        todo!()
    }

    /// Runs `call` on the owner with a promise of its reply, and waits for the reply; none when the owner stopped.
    pub(super) fn ask<R: Send + 'static>(
        &self,
        call: impl FnOnce(&mut Owner, Promise<R>) + Send + 'static,
    ) -> Option<R> {
        todo!()
    }

    /// Has `then` hear, on a thread of its own, that the owner's thread ended, a panic's end included, and whether the job finished.
    pub(super) fn on_end(&self, then: Box<dyn FnOnce(bool) + Send>) {
        todo!()
    }

    /// Reads HEAD and has the owner see it; gives where a reply comes once the look it left due ran.
    pub(super) fn poke(&self, job: &Job) -> Option<Receiver<()>> {
        todo!()
    }

    /// What the watcher calls when HEAD moved.
    pub(super) fn poker(&self) -> impl Fn() + Send + 'static {
        todo!()
    }

    /// Returns once the work every call before it left due has run, but for work a test holds.
    pub(super) fn drained(&self) {
        todo!()
    }

    /// Has the owner observe the runtime's sessions as of `now`, and waits until what that left due ran.
    #[cfg(feature = "testing")]
    pub(super) fn observe(&self, now: std::time::Instant) -> Result<(), Error> {
        todo!()
    }

    /// Has the owner check in-flight checks as of `now`, raising or closing stuck-check events.
    #[cfg(feature = "testing")]
    pub(super) fn observe_checks_at(&self, now: std::time::Instant) -> Result<(), Error> {
        todo!()
    }
}

impl Drop for Calls {
    /// Stops the owner by an input of its own, since the owner and its slow work hold senders of the queue too, and joins it.
    fn drop(&mut self) {
        todo!()
    }
}

/// The refusal of a call to a host whose owner stopped.
pub(super) fn stopped() -> Error {
    todo!()
}

/// How a save went.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Save {
    /// What moved is written.
    Written,
    /// Nothing moved since the last write.
    Unmoved,
    /// Nothing was written, though something moved.
    Failed,
}

/// The owner's state: the engine's and the host's own, the feeds, the store, and the work in flight.
pub(super) struct Owner {
    pub(super) shared: Arc<Shared>,
    pub(super) job: Arc<Job>,
    pub(super) state: Published,
    pub(super) feeds: Feeds,
    store: Store,
    runner: Runner,
    to: Sender<Input>,
    /// Replies queued during a turn, delivered once the turn flushes its save and publish.
    deliver_tx: Sender<DeferredReply>,
    deliver: Receiver<DeferredReply>,
    /// Where git says a job with no tip on record stands, when it has none, and whether work is held, until the first look starts the job.
    first: Option<(Option<FreshStart>, bool)>,
    /// The reads in flight, by key, with the number and whether a newer read of the same kind replaces them.
    reads: BTreeMap<ReadKey, (u64, bool)>,
    /// The number of the newest read in flight of each kind whose newer read replaces an older one.
    newest: BTreeMap<ReadKind, u64>,
    /// The numbers handed out so far, to reads and check runs.
    number: u64,
    /// Each session's last reading and progress as the observe passes measure it, by session, since the measure spans passes; unsaved, so a new host reads and measures again from its first pass.
    pub(super) progress: BTreeMap<SessionId, super::oversee::Progress>,
    /// The pieces of slow work in flight.
    busy: usize,
    /// What waits until no work is in flight but what a test holds.
    drains: Vec<Input>,
    /// Who waits on a look's end, by the look's number.
    pokes: BTreeMap<u64, Vec<Sender<()>>>,
    /// The lines told since the last save, sent once it saved.
    told: Vec<(SessionId, Told)>,
    /// The work handed out since the last save, run once it saved.
    effects: Vec<Effect>,
    /// Who waits to hear what the review it asked for came to, once its reviewer launches.
    pub(super) review_hears: Option<(ReviewerId, super::review::ReviewHearer)>,
    /// The job's record of its sessions as this host last wrote it, none before its first write.
    recorded: Option<super::crew::CrewRecord>,
    /// Consecutive turn-end holds already issued to the job supervisor for the same open event set.
    pub(super) supervisor_holds: Option<(Vec<fair_protocol::EventId>, u8)>,
    /// The fault the host last raised of the job owing work with nothing running, which it raises again only once another event is recorded.
    idle_raised: Option<fair_protocol::EventId>,
    /// The check that each open event about one says stands still, and why.
    pub(super) standstills: BTreeMap<fair_protocol::EventId, fair_run::Standstill>,
    /// The job's finish deleted the state store, so later flushes do not write it back.
    ended: bool,
    /// Whether the job finished, for who hears that the host ended.
    finished: Arc<AtomicBool>,
    /// The host was dropped or finished, or a piece of its slow work panicked, so the owner stops.
    stopping: bool,
}

/// Work a move handed out, which runs once the move is saved.
#[expect(
    clippy::disallowed_types,
    reason = "the lane work the answer hands out, held until the move is saved"
)]
enum Effect {
    Read(fair_carry::SlotRead),
    Land(fair_carry::LandAsk),
    Checks(fair_carry::Checking),
    Head,
    /// A launch, which the job's record of its sessions lists by then.
    Launch(Launched),
    /// A wake of a session of `who`, to take a new task or to hear a line.
    Wake {
        id: SessionId,
        who: Who,
        for_task: bool,
    },
    Retire(SessionId, Who),
    /// Removes a host-owned worktree for `Who` when no active session owns it.
    RemoveWorktree(Who),
    /// Stops a session without removing its worktree or runtime record, keeping unkept edits on disk.
    StopSession(SessionId, Who),
}

impl Effect {
    /// Runs one piece of work a saved move handed out; only [`Owner::send`] calls it, once the move is saved.
    fn run(self, owner: &mut Owner) {
        todo!()
    }
}

/// A launch of a session for `who`, under its name and with its access, with its tools and model, its worktree reset to `input` when the host makes it. Its first prompt is the agent contract's.
pub(super) struct Launched {
    pub(super) who: Who,
    pub(super) tools: Vec<&'static dyn fair_agent::McpTool>,
    pub(super) reads: Option<std::path::PathBuf>,
    pub(super) model: Option<fair_base::ModelName>,
    pub(super) input: Option<ReadCommit>,
    pub(super) omit_project_instructions: bool,
}

impl Owner {
    /// The owner of `shared`'s job, with its state as restored, slow work run by `runner`, and the job's first tip and whether it starts paused; a job whose finish is under way does not start again.
    pub(super) fn new(
        shared: Arc<Shared>,
        state: Published,
        store: Store,
        runner: Runner,
        first: (Option<FreshStart>, bool),
    ) -> (Owner, Receiver<Input>) {
        todo!()
    }

    /// Starts the owner's thread, with the runtime observed every `observe` when given.
    pub(super) fn spawn(self, from: Receiver<Input>, observe: Option<Duration>) -> Calls {
        todo!()
    }

    /// Applies each input as it comes, the observe tick among them, flushes any state or host changes at the end of every turn, and stops once every sender is gone or the job ended.
    fn run(mut self, from: &Receiver<Input>, ticks: Option<&Receiver<std::time::Instant>>) {
        todo!()
    }

    /// Saves and sends anything this turn moved, or an earlier one whose save failed, then delivers any replies queued during the turn so callers observe the saved and published state.
    fn flush(&mut self) {
        todo!()
    }

    /// Runs what waits on no work in flight, once none is and none waits for its move to be saved.
    fn settled(&mut self) {
        todo!()
    }

    /// Runs `then` once no work is in flight but what a test holds.
    pub(super) fn when_drained(&mut self, then: Input) {
        todo!()
    }

    /// One move of the engine's, answered: `make` takes the move handle of this input, and its answer runs.
    pub(super) fn moved(&mut self, make: impl FnOnce(Move<'_>) -> Next) {
        todo!()
    }

    /// One move of the engine's that may refuse: its answer runs, or the refusal comes back with nothing moved.
    #[expect(
        clippy::disallowed_types,
        reason = "gives back the answer's facts, which the edge words"
    )]
    pub(super) fn tried<E>(
        &mut self,
        make: impl FnOnce(Move<'_>) -> Result<Next, Refused<E>>,
    ) -> Result<Vec<fair_carry::Said>, Refused<E>> {
        todo!()
    }

    /// One move of the engine's that may refuse and answers a value beside its `Next`, such as the hand-back a submit took: its answer runs and the value comes back, or the refusal comes back with nothing moved.
    pub(super) fn tried_with<E, T>(
        &mut self,
        make: impl FnOnce(Move<'_>) -> Result<(Next, T), Refused<E>>,
    ) -> Result<T, Refused<E>> {
        todo!()
    }

    /// The one consumer of an answer: records each fact as an event as the engine said it, compacts the log when the move settled, takes each action's live state, saves the move with them in one write, and only then runs each action: where the save failed, the lines and the actions wait for the turn whose save succeeds. Gives the facts back, for a call whose reply reads one.
    #[expect(
        clippy::disallowed_types,
        reason = "the one consumer of the engine's answer"
    )]
    pub(super) fn go(&mut self, next: Next) -> Vec<fair_carry::Said> {
        todo!()
    }

    /// Takes one action's live state now, and keeps its work to run once the move is saved.
    fn act(&mut self, action: Action) {
        todo!()
    }

    /// A session effect: a seat, the reader, a reviewer or the supervisor opens, a seat is given a task, a session is told of its task, or a seat's session retires.
    fn seat(&mut self, effect: SeatMove) {
        todo!()
    }

    /// The session bound to `seat`, to take `task`, while it runs the model and project-instruction mode requested and either holds `task` already or its context is not past its runtime's bound; any other retires, so the task launches a session of its own.
    fn session_for_task(
        &mut self,
        seat: SeatId,
        model: &fair_carry::Model,
        task: fair_carry::TaskId,
        omit_project_instructions: bool,
    ) -> Option<SessionId> {
        todo!()
    }

    /// A session on `seat` starts `task`: the one bound to the seat wakes with it, or a session launches for it; in external mode, opens a slot awaiting `bind`.
    fn open_seat(
        &mut self,
        seat: SeatId,
        model: &fair_carry::Model,
        input: ReadCommit,
        task: fair_carry::TaskId,
        omit_project_instructions: bool,
    ) {
        todo!()
    }

    /// The reader's session starts, once no reader runs; the serving session reads the edit itself at its next step; in external mode, opens a reader slot awaiting `bind`.
    fn open_reader(&mut self, model: &fair_carry::Model) {
        todo!()
    }

    /// Records a launch for `launched.who` in the host's state, which the job's record of its sessions lists once the move is saved, to run then; a worktree the host makes is reset to `task`'s input as it launches. While a session waits on the login's usage limit, the launch is held until it lifts, since a session the login starts would hit it too.
    pub(super) fn launch(&mut self, launched: Launched, task: Option<fair_carry::TaskId>) {
        todo!()
    }

    /// Runs, once the move is saved, each launch held for the login's usage limit, once no session waits on it.
    pub(super) fn release_held(&mut self) {
        todo!()
    }

    /// Retires the session `id` of `who` once the move that let it go is saved, recording the retirement for external `poll`.
    pub(super) fn retire(&mut self, id: SessionId, who: Who) {
        todo!()
    }

    /// Records for external `poll` that the host let the worker `id` of `who` go, whatever becomes of its worktree.
    fn let_go(&mut self, id: &SessionId, who: Who) {
        todo!()
    }

    /// Retires an externally unbound worker without echoing it back in `poll.retired`.
    pub(super) fn retire_unbound(&mut self, id: SessionId, who: Who) {
        todo!()
    }

    /// Removes the host-owned worktree of `who` once the move is saved.
    pub(super) fn remove_worktree_later(&mut self, who: Who) {
        todo!()
    }

    /// Stops the session `id` of `who` once the move that let it go is saved, recording it for external `poll`, and leaves its worktree and runtime record in place so unkept edits are not lost.
    pub(super) fn stop_session(&mut self, id: SessionId, who: Who) {
        todo!()
    }

    /// Whether the session of `who` holds a task of the change in the slot, and whether that task works and waits on its hand-back; the serving session holds the task of whichever seat holds one.
    pub(super) fn holding(&self, who: Who) -> Option<bool> {
        todo!()
    }

    /// `task` of the change in the slot, named with that change.
    pub(super) fn task_ref(&self, task: fair_carry::TaskId) -> Option<crate::ids::TaskRef> {
        todo!()
    }

    /// The seat's session is given `task`: told at once on its feed, and woken when idle.
    fn give(
        &mut self,
        seat: SeatId,
        model: &fair_carry::Model,
        input: ReadCommit,
        task: fair_carry::TaskId,
        omit_project_instructions: bool,
    ) {
        todo!()
    }

    /// Tells the session that works the task of `to` `tell`, as the engine told it, the serving session too; a reader's session whose task ended retires.
    fn tell(&mut self, to: TaskHolder, tell: &Tell) {
        todo!()
    }

    /// Tells the session `id` `told` on its feed once the move is saved, and wakes it when the line asks it to act, so a session between turns runs to hear it.
    pub(super) fn say_to(&mut self, id: &SessionId, told: Told) {
        todo!()
    }

    /// Queues any kept send-back refusal for the task `seat` holds so a newly seated or reassigned worker hears it right after `Told::NewTask`.
    pub(super) fn tell_sent_back(&mut self, id: &SessionId, seat: SeatId) {
        todo!()
    }

    /// Tells the session `id` `told` and wakes it to hear it.
    pub(super) fn wake_to(&mut self, id: &SessionId, told: Told) {
        todo!()
    }

    /// Saves the move: the engine's parts that moved, the host's parts and the event log's lines the log lacks, in one write; a failed save is raised to every feed, and the next turn tries again.
    fn save(&mut self) -> Save {
        todo!()
    }

    /// Publishes the saved move, sends what it tells (the event log's new lines and each session's lines), and runs the work it handed out.
    fn send(&mut self) {
        todo!()
    }

    /// Writes the job's record of its sessions from the crew, when the crew's launches moved since the last write, before any launch runs, so a launched session finds itself on it.
    fn record_sessions(&mut self) {
        todo!()
    }

    /// Whether no slow work is in flight or waits for its move to be saved, and no land is under way, so a restart cuts nothing off.
    pub(super) fn quiet(&self) -> bool {
        todo!()
    }

    /// Publishes the state as it stands for every other thread and notifies waiting `poll` callers.
    pub(super) fn publish(&mut self) {
        todo!()
    }

    /// The lane of the session of `who`: its seat's for a session that stands for a seat, and the sessions' lane for any other.
    pub(super) fn lane_of(who: Who) -> Lane {
        todo!()
    }

    /// Runs `work` on `lane` as slow work of `kind`, and applies what it gives back as an input. A piece that panics gives nothing back, so the job could wait on it for ever: the host says so and ends, and the next start reads back from the saved state what the piece left.
    pub(super) fn lane(
        &mut self,
        lane: Lane,
        kind: Option<SlowKind>,
        work: impl FnOnce() -> Input + Send + 'static,
    ) {
        todo!()
    }

    /// A read ended: its readout's move, unless a newer read of its kind replaced it.
    fn took(
        &mut self,
        key: &ReadKey,
        number: u64,
        kind: ReadKind,
        replaces: bool,
        readout: SlotReadout,
    ) {
        todo!()
    }

    /// Reads HEAD on the branch lane, after what ran there, and sees it.
    pub(super) fn read_head(&mut self) {
        todo!()
    }

    /// A land ran.
    fn landed(&mut self, ran: LandRan) {
        todo!()
    }

    /// Runs a launch on its session's lane: the worktree the host makes is reset to its input, and the session starts at the place its runtime gives it.
    fn run_launch(&mut self, launched: Launched) {
        todo!()
    }

    /// A launch for `who` ended: its session is recorded by the id its runtime gave, or the engine hears it could not launch. A session that gave its id while its launch ran keeps that id, whatever the launch gave back.
    fn launched(&mut self, who: Who, started: Result<SessionId, Error>) {
        todo!()
    }

    /// HEAD as a poke or the watcher read it: the job starts at the first one, and each later one is seen; `done` hears once the look it left due ran.
    pub(super) fn seen(&mut self, head: Head, done: Option<Sender<()>>) {
        todo!()
    }

    /// Asks the runtime for its sessions as of `now`: a session gone ends as the engine hears, and one stalled raises a stuck event. In external mode, checks and idleness are observed without probing external workers, and in `in_session` mode checks alone.
    pub(super) fn observe(&mut self, now: std::time::Instant) {
        todo!()
    }

    /// Raises, as a fault a person sees, a job that is not paused and owes work as it stands `checking` or `queued` at the HEAD it last saw, while no slow work, check or land runs, no session holds a task, a reading or a review, no external slot awaits `bind`, and no event is open; raised once until another event is recorded.
    pub(super) fn raise_idle(&mut self) {
        todo!()
    }

    /// Records that the host could not do `op`, which `error` says, as an event.
    pub(super) fn fault(
        &mut self,
        op: HostOp,
        error: fair_base::SaidFailure<fair_lang::FindingCites>,
    ) {
        todo!()
    }

    /// Adds the feed `feed` of a session with a person's tools, which hears the events that reach whom it speaks as, `speaker`; the supervisor's first hears the open events that wait on it, since a feed that connects again, as after a restart, hears only later ones.
    pub(super) fn listen(&mut self, speaker: Speaker, feed: std::sync::mpsc::Sender<FeedItem>) {
        todo!()
    }

    /// Makes `feed` the session `id`'s, and sends it what it was told while it had none.
    pub(super) fn connect(&mut self, id: &SessionId, feed: std::sync::mpsc::Sender<FeedItem>) {
        todo!()
    }

    /// Tells the session `id` again, in order, the lines its closed feed did not deliver: `unsent`, then those `feed` still holds. A line no feed takes waits ahead of those already waiting, which were told later.
    pub(super) fn retell(
        &mut self,
        id: &SessionId,
        unsent: Option<FeedItem>,
        feed: std::sync::mpsc::Receiver<FeedItem>,
    ) {
        todo!()
    }

    /// Sends each line told, and keeps each line no feed took for the session's next feed. Returns whether any line was kept on the crew.
    fn untaken(&mut self) -> bool {
        todo!()
    }

    /// The number of the next run of a check, recording `waiting`, the session of the crew that waits on its result, on its feed or on the call, and hears `lost` when the host ends first.
    pub(super) fn next_run(
        &mut self,
        waiting: Option<SessionId>,
        lost: fair_run::CheckResult,
    ) -> RunNumber {
        todo!()
    }

    /// Marks the worker-requested check `run` finished, and begins the measure of its waiting session's progress again. Returns whether that session asked the same again since, and so hears the end of its last ask alone.
    pub(super) fn worker_check_ended(&mut self, run: RunNumber) -> bool {
        todo!()
    }

    /// The session `id` is gone, so it waits on no check.
    pub(super) fn forget_checks(&mut self, id: &SessionId) {
        todo!()
    }

    /// Tells each worker that waited for a check of the host before this one that the check is gone, once however often it asked for it.
    pub(super) fn tell_lost_checks(&mut self) {
        todo!()
    }

    /// The job ends: the engine's finish is saved with the life that `finish` is under way, and `then` hears what the end did once [`Owner::ending`] ran; refused while a land runs.
    pub(super) fn finish(&mut self, finish: Finish, then: Then<Result<Finished, Error>>) {
        todo!()
    }

    /// Applies `finish`, which an earlier host saved and did not see end; a finish that does not apply is stuck, and the job keeps its refs.
    pub(super) fn resume_finish(&mut self, finish: Finish) {
        todo!()
    }

    /// Retires each session left, and once no work is in flight ends the job on the branch lane: `finish` applied, then the job's refs and the check pool. Then the saved state ends, the job's records of its sessions and parks go, the feeds close, the checkout is given up and the owner stops; `then` hears what became of the design. A finish that does not apply keeps the job's refs and its life.
    pub(super) fn ending(
        &mut self,
        finish: Finish,
        then: Then<Result<Option<DesignFinished>, Error>>,
    ) {
        todo!()
    }

    /// The job ended: its saved state and event log end, its records of sessions and parks go, the feeds close, the checkout is given up and the owner stops.
    fn ended(&mut self) {
        todo!()
    }
}

/// What hears the end of work the owner waits on.
pub(super) type Then<R> = Box<dyn FnOnce(&mut Owner, R) + Send>;

/// The end of the job on the branch lane: `finish` applied, then the job's refs, the check pool, the job worktree's trust mark, and the design merge's folder.
fn end(job: &Job, finish: Finish) -> Result<Option<DesignFinished>, Error> {
    todo!()
}

/// Starts the session of `launched` at the place its runtime gives it: a worktree the host makes is reset to its input first.
fn start(job: &Job, launched: &Launched) -> Result<SessionId, Error> {
    todo!()
}

/// Resets the worktree of the session of `who` to `input` on its branch, keeping the job's local files, once no check still has to stage from it; nothing for a session that works in the checkout.
pub(super) fn reset(job: &Job, who: Who, input: &ReadCommit) -> Result<(), Error> {
    todo!()
}

/// Removes the host-owned worktree of `who` if it exists on disk.
pub(super) fn remove_worktree(job: &Job, who: Who) -> Result<(), Error> {
    todo!()
}

/// Retires the session `id` of `who`, removes its worktree, which the host reset, once no check still has to stage from it, and has its runtime remove what it keeps of it.
pub(super) fn retire(job: &Job, id: &SessionId, who: Who) -> Result<(), Error> {
    todo!()
}

/// Where a job with no tip on record starts: the marks of lands begun that never moved the branch go, then the engine reads where git says the job stands, from `first`, the layout's first tip when it gives one.
pub(super) fn fresh(
    job: &Job,
    first: Option<fair_project::ViewCommit>,
) -> Result<FreshStart, Error> {
    todo!()
}
