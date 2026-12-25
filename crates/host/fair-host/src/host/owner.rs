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
        let reply = self.reply;
        let _ = self.deliver.send(Box::new(move || {
            let _ = reply.send(value);
        }));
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
        self.to.clone()
    }

    /// Sends `input`; false when the owner stopped.
    pub(super) fn send(&self, input: Input) -> bool {
        (self.to.as_ref()).is_some_and(|to| to.send(input).is_ok())
    }

    /// Runs `call` on the owner with a promise of its reply, and waits for the reply; none when the owner stopped.
    pub(super) fn ask<R: Send + 'static>(
        &self,
        call: impl FnOnce(&mut Owner, Promise<R>) + Send + 'static,
    ) -> Option<R> {
        let (keep, reply) = crossbeam_channel::bounded(1);
        let deliver = self.deliver.clone();
        let sent = self.send(Box::new(move |owner: &mut Owner| {
            call(
                owner,
                Promise {
                    reply: keep,
                    deliver,
                },
            );
        }));
        if !sent {
            return None;
        }
        crossbeam_channel::select! {
            recv(reply) -> value => value.ok(),
            recv(self.stopped) -> _ => reply.try_recv().ok(),
        }
    }

    /// Has `then` hear, on a thread of its own, that the owner's thread ended, a panic's end included, and whether the job finished.
    pub(super) fn on_end(&self, then: Box<dyn FnOnce(bool) + Send>) {
        let (stopped, finished) = (self.stopped.clone(), Arc::clone(&self.finished));
        std::thread::spawn(move || {
            let _ = stopped.recv();
            then(finished.load(Ordering::SeqCst));
        });
    }

    /// Reads HEAD and has the owner see it; gives where a reply comes once the look it left due ran.
    pub(super) fn poke(&self, job: &Job) -> Option<Receiver<()>> {
        let head = job.head().ok()?;
        let (done, ran) = crossbeam_channel::bounded(1);
        let sent = self.send(Box::new(move |owner: &mut Owner| {
            owner.seen(head, Some(done));
        }));
        sent.then_some(ran)
    }

    /// What the watcher calls when HEAD moved.
    pub(super) fn poker(&self) -> impl Fn() + Send + 'static {
        let to = self.to.clone();
        move || {
            if let Some(to) = &to {
                let _ = to.send(Box::new(Owner::read_head));
            }
        }
    }

    /// Returns once the work every call before it left due has run, but for work a test holds.
    pub(super) fn drained(&self) {
        let _ = self.ask(|owner: &mut Owner, promise: Promise<()>| {
            owner.when_drained(Box::new(move |_| promise.keep(())));
        });
    }

    /// Has the owner observe the runtime's sessions as of `now`, and waits until what that left due ran.
    #[cfg(feature = "testing")]
    pub(super) fn observe(&self, now: std::time::Instant) -> Result<(), Error> {
        self.ask(move |owner: &mut Owner, promise: Promise<()>| {
            owner.observe(now);
            owner.when_drained(Box::new(move |_| promise.keep(())));
        })
        .ok_or_else(stopped)
    }

    /// Has the owner check in-flight checks as of `now`, raising or closing stuck-check events.
    #[cfg(feature = "testing")]
    pub(super) fn observe_checks_at(&self, now: std::time::Instant) -> Result<(), Error> {
        self.ask(move |owner: &mut Owner, promise: Promise<()>| {
            owner.observe_checks(now);
            owner.when_drained(Box::new(move |_| promise.keep(())));
        })
        .ok_or_else(stopped)
    }
}

impl Drop for Calls {
    /// Stops the owner by an input of its own, since the owner and its slow work hold senders of the queue too, and joins it.
    fn drop(&mut self) {
        self.send(Box::new(|owner: &mut Owner| owner.stopping = true));
        self.to = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The refusal of a call to a host whose owner stopped.
pub(super) fn stopped() -> Error {
    Error::from(fair_protocol::Halted::Host)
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
        match self {
            Effect::Read(read) => {
                let key = read.key();
                if owner.reads.contains_key(&key) {
                    return;
                }
                let kind = read.kind();
                let replaces = read.order() == ReadOrder::Replaces;
                let lane = Lane::of_read(kind, read.lane(&owner.state.carrying));
                owner.number += 1;
                let number = owner.number;
                if replaces {
                    owner.newest.insert(kind, number);
                }
                owner.reads.insert(key.clone(), (number, replaces));
                let copy = owner.state.carrying.clone();
                let job = Arc::clone(&owner.job);
                owner.lane(lane, Some(SlowKind::Read(kind)), move || {
                    let readout = read.run(&copy, &job.engine, &job.repo, &job.checks);
                    Box::new(move |owner: &mut Owner| {
                        owner.took(&key, number, kind, replaces, readout);
                    })
                });
            }
            Effect::Land(ask) => {
                let job = Arc::clone(&owner.job);
                owner.lane(Lane::Branch, Some(SlowKind::Land), move || {
                    let ran = job.write(|writer| Ok(ask.land(writer, &job.branch)));
                    Box::new(move |owner: &mut Owner| match ran {
                        Ok(ran) => owner.landed(ran),
                        Err(err) => owner.fault(HostOp::Land, fair_base::SaidFailure::of(&err)),
                    })
                });
            }
            Effect::Checks(checking) => {
                owner.number += 1;
                let at = owner.number;
                for ask in checking.asks() {
                    owner.busy += 1;
                    let to = owner.to.clone();
                    let evidence = checking.evidence().clone();
                    let hear = Hear::new(move |result| {
                        let _ = to.send(Box::new(move |owner: &mut Owner| {
                            owner.busy -= 1;
                            owner.moved(|mover| mover.checked(evidence, result));
                        }));
                    });
                    owner.job.checks.start(ask, RunNumber::from(at), hear);
                }
            }
            Effect::Head => owner.read_head(),
            Effect::Launch(launched) => owner.run_launch(launched),
            Effect::Wake { id, who, for_task } => {
                let job = Arc::clone(&owner.job);
                owner.lane(Owner::lane_of(who), None, move || {
                    let woken = job.backend.wake(&id);
                    Box::new(move |owner: &mut Owner| {
                        if woken.is_err() {
                            owner.unwoken(&id, who, for_task);
                        }
                    })
                });
            }
            Effect::Retire(id, who) => {
                let job = Arc::clone(&owner.job);
                owner.lane(Owner::lane_of(who), None, move || {
                    let retired = retire(&job, &id, who);
                    Box::new(move |owner: &mut Owner| {
                        if let Err(err) = retired {
                            owner.fault(HostOp::Session, fair_base::SaidFailure::of(&err));
                        }
                    })
                });
            }
            Effect::RemoveWorktree(who) => {
                let job = Arc::clone(&owner.job);
                owner.lane(Owner::lane_of(who), None, move || {
                    let removed = remove_worktree(&job, who);
                    Box::new(move |owner: &mut Owner| {
                        if let Err(err) = removed {
                            owner.fault(HostOp::Session, fair_base::SaidFailure::of(&err));
                        }
                    })
                });
            }
            Effect::StopSession(id, who) => {
                let job = Arc::clone(&owner.job);
                owner.lane(Owner::lane_of(who), None, move || {
                    let stopped = job.backend.retire(&id).map_err(Error::from);
                    Box::new(move |owner: &mut Owner| {
                        if let Err(err) = stopped {
                            owner.fault(HostOp::Session, fair_base::SaidFailure::of(&err));
                        }
                    })
                });
            }
        }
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
        let (to, from) = crossbeam_channel::bounded(CALLS);
        let (deliver_tx, deliver) = crossbeam_channel::unbounded();
        let first = state.host.life.finish().is_none().then_some(first);
        let owner = Owner {
            job: Arc::clone(&shared.job),
            shared,
            state,
            feeds: Feeds::default(),
            store,
            runner,
            to,
            deliver_tx,
            deliver,
            first,
            reads: BTreeMap::new(),
            newest: BTreeMap::new(),
            number: 0,
            progress: BTreeMap::new(),
            busy: 0,
            drains: Vec::new(),
            pokes: BTreeMap::new(),
            told: Vec::new(),
            effects: Vec::new(),
            review_hears: None,
            recorded: None,
            supervisor_holds: None,
            idle_raised: None,
            standstills: BTreeMap::new(),
            ended: false,
            finished: Arc::default(),
            stopping: false,
        };
        (owner, from)
    }

    /// Starts the owner's thread, with the runtime observed every `observe` when given.
    pub(super) fn spawn(self, from: Receiver<Input>, observe: Option<Duration>) -> Calls {
        let to = self.to.clone();
        let deliver = self.deliver_tx.clone();
        let settles = self.runner.settles();
        let ticks = observe.map(crossbeam_channel::tick);
        let (running, stopped) = crossbeam_channel::bounded::<()>(0);
        let finished = Arc::clone(&self.finished);
        let thread = std::thread::spawn(move || {
            self.run(&from, ticks.as_ref());
            drop(running);
        });
        Calls {
            to: Some(to),
            deliver,
            thread: Some(thread),
            stopped,
            finished,
            settles,
        }
    }

    /// Applies each input as it comes, the observe tick among them, flushes any state or host changes at the end of every turn, and stops once every sender is gone or the job ended.
    fn run(mut self, from: &Receiver<Input>, ticks: Option<&Receiver<std::time::Instant>>) {
        let never = crossbeam_channel::never();
        let ticks = ticks.unwrap_or(&never);
        loop {
            crossbeam_channel::select_biased! {
                recv(from) -> input => match input {
                    Ok(input) => input(&mut self),
                    Err(_) => break,
                },
                recv(ticks) -> _ => self.observe(std::time::Instant::now()),
            }
            self.flush();
            self.settled();
            if self.stopping {
                break;
            }
        }
        self.feeds.close();
        self.job.checks.stop_all();
    }

    /// Saves and sends anything this turn moved, or an earlier one whose save failed, then delivers any replies queued during the turn so callers observe the saved and published state.
    fn flush(&mut self) {
        if !self.ended {
            match self.save() {
                Save::Written => self.send(),
                Save::Unmoved
                    if !self.state.events.pending().is_empty()
                        || !self.told.is_empty()
                        || !self.effects.is_empty() =>
                {
                    self.send();
                }
                Save::Unmoved | Save::Failed => {}
            }
        }
        for deliver in self.deliver.try_iter() {
            deliver();
        }
    }

    /// Runs what waits on no work in flight, once none is and none waits for its move to be saved.
    fn settled(&mut self) {
        while !self.stopping
            && self.busy <= self.runner.parked()
            && self.effects.is_empty()
            && !self.drains.is_empty()
        {
            for then in std::mem::take(&mut self.drains) {
                then(self);
                self.flush();
            }
        }
    }

    /// Runs `then` once no work is in flight but what a test holds.
    pub(super) fn when_drained(&mut self, then: Input) {
        self.drains.push(then);
    }

    /// One move of the engine's, answered: `make` takes the move handle of this input, and its answer runs.
    pub(super) fn moved(&mut self, make: impl FnOnce(Move<'_>) -> Next) {
        let next = make(self.state.carrying.mover());
        let _ = self.go(next);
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
        let next = make(self.state.carrying.mover())?;
        Ok(self.go(next))
    }

    /// One move of the engine's that may refuse and answers a value beside its `Next`, such as the hand-back a submit took: its answer runs and the value comes back, or the refusal comes back with nothing moved.
    pub(super) fn tried_with<E, T>(
        &mut self,
        make: impl FnOnce(Move<'_>) -> Result<(Next, T), Refused<E>>,
    ) -> Result<T, Refused<E>> {
        let (next, value) = make(self.state.carrying.mover())?;
        let _ = self.go(next);
        Ok(value)
    }

    /// The one consumer of an answer: records each fact as an event as the engine said it, compacts the log when the move settled, takes each action's live state, saves the move with them in one write, and only then runs each action: where the save failed, the lines and the actions wait for the turn whose save succeeds. Gives the facts back, for a call whose reply reads one.
    #[expect(
        clippy::disallowed_types,
        reason = "the one consumer of the engine's answer"
    )]
    pub(super) fn go(&mut self, next: Next) -> Vec<fair_carry::Said> {
        let settled = next.settled();
        let prev_settle = settled
            .then(|| {
                (self.state.events.iter().rev())
                    .find(|record| record.event().fact().is_settle())
                    .map(|record| record.event().id())
            })
            .flatten();
        let (actions, said) = next.into_parts();
        for fact in &said {
            self.state
                .events
                .record(Fact::Engine(fact.clone()), Vec::new());
        }
        if settled {
            let unstepped = self.job.mode.serves_step() && self.state.host.stepped.is_none();
            if prev_settle.is_some() && !unstepped {
                self.state
                    .events
                    .compact(prev_settle, self.state.host.stepped);
            }
        }
        self.stalls_moved();
        self.close_finished_questions();
        for action in actions {
            self.act(action);
        }
        if self.job.mode.is_external() {
            self.state.host.crew.prune_open_slots(&self.state.carrying);
        }
        if self.save() != Save::Failed {
            self.send();
        }
        said
    }

    /// Takes one action's live state now, and keeps its work to run once the move is saved.
    fn act(&mut self, action: Action) {
        match action {
            Action::Seat(effect) => self.seat(effect),
            Action::Read(read) => self.effects.push(Effect::Read(read)),
            Action::Land(ask) => self.effects.push(Effect::Land(ask)),
            Action::Check(checking) => self.effects.push(Effect::Checks(checking)),
            Action::Answers(unlanded) => edge::answers(self, &unlanded),
            Action::Head => self.effects.push(Effect::Head),
        }
    }

    /// A session effect: a seat, the reader, a reviewer or the supervisor opens, a seat is given a task, a session is told of its task, or a seat's session retires.
    fn seat(&mut self, effect: SeatMove) {
        match effect {
            SeatMove::Open(Start::Task(start)) => {
                self.open_seat(
                    start.seat,
                    &start.model,
                    start.input,
                    start.task,
                    start.omit_project_instructions,
                );
            }
            SeatMove::Open(Start::Reader(start)) => self.open_reader(start.model()),
            SeatMove::Open(Start::Reviewer(review)) => self.open_reviewer(&review),
            SeatMove::Open(Start::Supervisor) => self.open_supervisor(),
            SeatMove::Give(start) => self.give(
                start.seat,
                &start.model,
                start.input,
                start.task,
                start.omit_project_instructions,
            ),
            SeatMove::Tell { to, tell } => self.tell(to, &tell),
            SeatMove::Free(seat) => {
                let who = Who::Seat(seat);
                self.state.host.crew.remove_open_slot(who);
                if let Some(id) = self.state.host.crew.of_seat(seat).cloned() {
                    self.unstall(&id);
                    self.state.host.crew.remove(&id);
                    self.retire(id, who);
                } else if self.job.mode.is_external() {
                    self.remove_worktree_later(who);
                }
            }
        }
    }

    /// The session bound to `seat`, to take `task`, while it runs the model and project-instruction mode requested and either holds `task` already or its context is not past its runtime's bound; any other retires, so the task launches a session of its own.
    fn session_for_task(
        &mut self,
        seat: SeatId,
        model: &fair_carry::Model,
        task: fair_carry::TaskId,
        omit_project_instructions: bool,
    ) -> Option<SessionId> {
        let id = self.state.host.crew.of_seat(seat).cloned()?;
        let resolved = edge::model_of(&self.job, model);
        let external = self.job.mode.is_external();
        let compatible = (self.state.host.crew.get(&id)).is_some_and(|member| {
            let model_matches = if external {
                member.requested_model.as_ref() == Some(model)
            } else {
                member.model == resolved
            };
            model_matches && member.omit_project_instructions == omit_project_instructions
        });
        if compatible && (self.briefed_on(&id, task) || !self.context_full(&id)) {
            return Some(id);
        }
        self.unstall(&id);
        if let Some(member) = self.state.host.crew.remove(&id) {
            self.retire(id, member.who);
        }
        None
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
        let who = Who::Seat(seat);
        if let Some(id) = self.session_for_task(seat, model, task, omit_project_instructions) {
            self.forget_refusal_before(&id, task);
            if let Some(member) = self.state.host.crew.get_mut(&id) {
                member.wakes();
            }
            self.restart_quiet(&id);
            self.told.push((id.clone(), Told::NewTask));
            self.tell_sent_back(&id, seat);
            if !self.job.mode.is_external() {
                self.effects.push(Effect::Wake {
                    id,
                    who,
                    for_task: true,
                });
            }
            return;
        }
        if self.job.mode.serves_step() {
            edge::serving(self);
            return;
        }
        if self.job.mode.is_external() {
            let kept = self
                .state
                .carrying
                .task_start(seat)
                .is_some_and(|start| start.kept);
            self.state.host.crew.open_slot(
                who,
                OpenSlotState {
                    model: model.clone(),
                    omit_project_instructions,
                    kept,
                },
            );
            return;
        }
        let model = edge::model_of(&self.job, model);
        let launch = Launched {
            who,
            tools: edge::worker_tools(who),
            reads: None,
            model,
            input: Some(input),
            omit_project_instructions,
        };
        self.launch(launch, Some(task));
    }

    /// The reader's session starts, once no reader runs; the serving session reads the edit itself at its next step; in external mode, opens a reader slot awaiting `bind`.
    fn open_reader(&mut self, model: &fair_carry::Model) {
        if self.state.host.crew.reader().is_some() {
            return;
        }
        if self.job.mode.serves_step() {
            edge::serving(self);
            return;
        }
        if self.job.mode.is_external() {
            if self.state.host.crew.has_open_reader() {
                return;
            }
            let who = self.state.host.crew.next_reader();
            self.state.host.crew.open_slot(
                who,
                OpenSlotState {
                    model: model.clone(),
                    omit_project_instructions: false,
                    kept: false,
                },
            );
            return;
        }
        let who = self.state.host.crew.next_reader();
        let model = edge::model_of(&self.job, model);
        let launch = Launched {
            who,
            tools: edge::worker_tools(who),
            reads: None,
            model,
            input: None,
            omit_project_instructions: false,
        };
        self.launch(launch, None);
    }

    /// Records a launch for `launched.who` in the host's state, which the job's record of its sessions lists once the move is saved, to run then; a worktree the host makes is reset to `task`'s input as it launches. While a session waits on the login's usage limit, the launch is held until it lifts, since a session the login starts would hit it too.
    pub(super) fn launch(&mut self, launched: Launched, task: Option<fair_carry::TaskId>) {
        let who = launched.who;
        let host_made = (self.job.worktree(who)).is_some_and(|worktree| worktree.host_made);
        let reset_to = task.and_then(|task| self.task_ref(task));
        let held = (self.state.host.crew.limited()).then(|| Held {
            input: launched.input.clone(),
        });
        let holds = held.is_some();
        self.state.host.crew.launch(
            who,
            Launching {
                model: launched.model.clone(),
                omit_project_instructions: launched.omit_project_instructions,
                reset_to: reset_to.filter(|_| host_made),
                reset_input: launched.input.clone().filter(|_| host_made),
                held,
            },
        );
        if !holds {
            self.effects.push(Effect::Launch(launched));
        }
    }

    /// Runs, once the move is saved, each launch held for the login's usage limit, once no session waits on it.
    pub(super) fn release_held(&mut self) {
        if self.state.host.crew.limited() {
            return;
        }
        for ReleasedLaunch {
            who,
            model,
            input,
            omit_project_instructions,
        } in self.state.host.crew.release()
        {
            let launched = Launched {
                who,
                tools: edge::worker_tools(who),
                reads: None,
                model,
                input,
                omit_project_instructions,
            };
            self.effects.push(Effect::Launch(launched));
        }
    }

    /// Retires the session `id` of `who` once the move that let it go is saved, recording the retirement for external `poll`.
    pub(super) fn retire(&mut self, id: SessionId, who: Who) {
        self.let_go(&id, who);
        self.effects.push(Effect::Retire(id, who));
    }

    /// Records for external `poll` that the host let the worker `id` of `who` go, whatever becomes of its worktree.
    fn let_go(&mut self, id: &SessionId, who: Who) {
        if self.job.mode.is_external()
            && let Some(slot) = who.slot_id()
        {
            self.state.host.crew.note_retired(slot, id.clone());
        }
    }

    /// Retires an externally unbound worker without echoing it back in `poll.retired`.
    pub(super) fn retire_unbound(&mut self, id: SessionId, who: Who) {
        self.effects.push(Effect::Retire(id, who));
    }

    /// Removes the host-owned worktree of `who` once the move is saved.
    pub(super) fn remove_worktree_later(&mut self, who: Who) {
        self.effects.push(Effect::RemoveWorktree(who));
    }

    /// Stops the session `id` of `who` once the move that let it go is saved, recording it for external `poll`, and leaves its worktree and runtime record in place so unkept edits are not lost.
    pub(super) fn stop_session(&mut self, id: SessionId, who: Who) {
        self.let_go(&id, who);
        self.effects.push(Effect::StopSession(id, who));
    }

    /// Whether the session of `who` holds a task of the change in the slot, and whether that task works and waits on its hand-back; the serving session holds the task of whichever seat holds one.
    pub(super) fn holding(&self, who: Who) -> Option<bool> {
        self.state
            .carrying
            .seat_holding(who.seat(&self.state.carrying)?)
    }

    /// `task` of the change in the slot, named with that change.
    pub(super) fn task_ref(&self, task: fair_carry::TaskId) -> Option<crate::ids::TaskRef> {
        let change = self.state.carrying.slot().change()?.id();
        Some(crate::ids::TaskRef { change, task })
    }

    /// A task the session `id` has not read is new work, so the refusal of a call about its earlier work goes; a host started again gives a task it read once more.
    fn forget_refusal_before(&mut self, id: &SessionId, task: fair_carry::TaskId) {
        if !self.briefed_on(id, task)
            && let Some(member) = self.state.host.crew.get_mut(id)
        {
            member.refused_call = None;
        }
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
        let Some(id) = self.session_for_task(seat, model, task, omit_project_instructions) else {
            self.open_seat(seat, model, input, task, omit_project_instructions);
            return;
        };
        self.forget_refusal_before(&id, task);
        let Some(member) = self.state.host.crew.get_mut(&id) else {
            return;
        };
        member.calls();
        self.restart_quiet(&id);
        self.told.push((id.clone(), Told::NewTask));
        self.tell_sent_back(&id, seat);
        if !self.job.mode.is_external() {
            // The wake finds a session that is gone at once.
            self.effects.push(Effect::Wake {
                id,
                who: Who::Seat(seat),
                for_task: true,
            });
        }
    }

    /// Tells the session that works the task of `to` `tell`, as the engine told it, the serving session too; a reader's session whose task ended retires.
    fn tell(&mut self, to: TaskHolder, tell: &Tell) {
        // A question logged without its task closes with the task its seat ended; the rest, `close_finished_questions` closes.
        if tell.is_ended()
            && let TaskHolder::Seat(seat) = to
        {
            let over: Vec<_> = (self.state.events.open_questions())
                .filter(|(_, question)| {
                    question.asker.is_none()
                        && asked_on_task_of(question, &self.state.carrying, seat)
                })
                .map(|(id, _)| id)
                .collect();
            for id in over {
                self.state.events.close(id);
            }
        }
        let Some((id, member)) = self.state.host.crew.holder(to) else {
            return;
        };
        let (id, who) = (id.clone(), member.who);
        self.say_to(&id, Told::Engine(tell.clone()));
        if matches!(who, Who::Reader(_)) && tell.is_ended() {
            self.unstall(&id);
            self.state.host.crew.remove(&id);
            self.retire(id, who);
        }
    }

    /// Tells the session `id` `told` on its feed once the move is saved, and wakes it when the line asks it to act, so a session between turns runs to hear it.
    pub(super) fn say_to(&mut self, id: &SessionId, told: Told) {
        if self.state.host.crew.get(id).is_none() {
            return;
        }
        if told.wakes() {
            self.wake_to(id, told);
        } else {
            self.told.push((id.clone(), told));
        }
    }

    /// Queues any kept send-back refusal for the task `seat` holds so a newly seated or reassigned worker hears it right after `Told::NewTask`.
    pub(super) fn tell_sent_back(&mut self, id: &SessionId, seat: SeatId) {
        if let Some(tell) = self.state.carrying.sent_back(seat) {
            self.told.push((id.clone(), Told::Engine(tell)));
        }
    }

    /// Tells the session `id` `told` and wakes it to hear it.
    pub(super) fn wake_to(&mut self, id: &SessionId, told: Told) {
        let Some(member) = self.state.host.crew.get_mut(id) else {
            return;
        };
        let who = member.who;
        member.woken_by_tell();
        self.told.push((id.clone(), told));
        self.rouse(id, who);
    }

    /// Wakes the session `id` of `who`, which begins the measure of its progress again.
    pub(super) fn rouse(&mut self, id: &SessionId, who: Who) {
        self.restart_quiet(id);
        if !self.job.mode.is_external() {
            self.effects.push(Effect::Wake {
                id: id.clone(),
                who,
                for_task: false,
            });
        }
    }

    /// Saves the move: the engine's parts that moved, the host's parts and the event log's lines the log lacks, in one write; a failed save is raised to every feed, and the next turn tries again.
    fn save(&mut self) -> Save {
        match self.store.save(
            &self.state.carrying,
            &self.state.host,
            self.state.events.pending(),
        ) {
            Ok(true) => Save::Written,
            Ok(false) => Save::Unmoved,
            Err(err) => {
                self.feeds.save_failed(&err);
                Save::Failed
            }
        }
    }

    /// Publishes the saved move, sends what it tells (the event log's new lines and each session's lines), and runs the work it handed out.
    fn send(&mut self) {
        self.publish();
        if let Err(err) = self.state.events.drain(&mut self.feeds, &self.job.runtime) {
            self.feeds.save_failed(&err);
        }
        for (id, told) in std::mem::take(&mut self.told) {
            self.feeds.tell(&id, told);
        }
        if self.untaken() {
            let _ = self.save();
            self.publish();
        }
        self.record_sessions();
        for effect in std::mem::take(&mut self.effects) {
            effect.run(self);
        }
    }

    /// Writes the job's record of its sessions from the crew, when the crew's launches moved since the last write, before any launch runs, so a launched session finds itself on it.
    fn record_sessions(&mut self) {
        let job = Arc::clone(&self.job);
        let record = (self.state.host.crew).record(job.hash, |who| {
            job.worktree(who).map(|worktree| worktree.dir)
        });
        if self.recorded.as_ref() == Some(&record) {
            return;
        }
        let written = job.record(&record);
        // Written or not, it is tried again only once the crew moves.
        self.recorded = Some(record);
        if let Err(err) = written {
            self.fault(HostOp::Session, fair_base::SaidFailure::of(&err));
        }
    }

    /// Whether no slow work is in flight or waits for its move to be saved, and no land is under way, so a restart cuts nothing off.
    pub(super) fn quiet(&self) -> bool {
        self.busy == 0 && self.effects.is_empty() && !self.state.carrying.slot().is_landing()
    }

    /// Publishes the state as it stands for every other thread and notifies waiting `poll` callers.
    pub(super) fn publish(&mut self) {
        let published = Arc::new(self.state.clone());
        *self
            .shared
            .published
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = published;
        self.shared.notify_published();
    }

    /// The lane of the session of `who`: its seat's for a session that stands for a seat, and the sessions' lane for any other.
    pub(super) fn lane_of(who: Who) -> Lane {
        match who.holder() {
            Some(TaskHolder::Seat(seat)) => Lane::Seat(seat),
            Some(TaskHolder::Reader) | None => Lane::Sessions,
        }
    }

    /// Runs `work` on `lane` as slow work of `kind`, and applies what it gives back as an input. A piece that panics gives nothing back, so the job could wait on it for ever: the host says so and ends, and the next start reads back from the saved state what the piece left.
    pub(super) fn lane(
        &mut self,
        lane: Lane,
        kind: Option<SlowKind>,
        work: impl FnOnce() -> Input + Send + 'static,
    ) {
        self.busy += 1;
        let to = self.to.clone();
        let piece: Piece = Box::new(move || {
            let gave = std::panic::catch_unwind(AssertUnwindSafe(work));
            let _ = to.send(Box::new(move |owner: &mut Owner| {
                owner.busy -= 1;
                match gave {
                    Ok(then) => then(owner),
                    Err(panic) => {
                        let why = WorkPanicked::of(panic.as_ref());
                        owner.fault(lane.op(), fair_base::SaidFailure::of(&why));
                        owner.stopping = true;
                    }
                }
            }));
        });
        self.runner.run(lane, kind, piece);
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
        if self.reads.get(key).is_some_and(|(at, _)| *at == number) {
            self.reads.remove(key);
        }
        let stale = replaces && self.newest.get(&kind) != Some(&number);
        if !stale {
            self.moved(|mover| mover.took(readout));
        }
        if let Some(waiters) = self.pokes.remove(&number) {
            for waiter in waiters {
                let _ = waiter.send(());
            }
        }
    }

    /// Reads HEAD on the branch lane, after what ran there, and sees it.
    pub(super) fn read_head(&mut self) {
        let job = Arc::clone(&self.job);
        self.lane(Lane::Branch, Some(SlowKind::Land), move || {
            let head = job.head();
            Box::new(move |owner: &mut Owner| match head {
                Ok(head) => owner.seen(head, None),
                Err(err) => owner.fault(HostOp::Observe, fair_base::SaidFailure::of(&err)),
            })
        });
    }

    /// A land ran.
    fn landed(&mut self, ran: LandRan) {
        self.moved(|mover| mover.landed(ran));
    }

    /// Runs a launch on its session's lane: the worktree the host makes is reset to its input, and the session starts at the place its runtime gives it.
    fn run_launch(&mut self, launched: Launched) {
        let job = Arc::clone(&self.job);
        let who = launched.who;
        self.lane(Self::lane_of(who), Some(SlowKind::Launch), move || {
            let started = start(&job, &launched);
            Box::new(move |owner: &mut Owner| owner.launched(who, started))
        });
    }

    /// A launch for `who` ended: its session is recorded by the id its runtime gave, or the engine hears it could not launch. A session that gave its id while its launch ran keeps that id, whatever the launch gave back.
    fn launched(&mut self, who: Who, started: Result<SessionId, Error>) {
        let started = match self.state.host.crew.bound(who) {
            Some(id) => Ok(id),
            None => started,
        };
        if self.state.host.life.finish().is_some() {
            self.state.host.crew.unlaunched(who);
            if let Ok(id) = started {
                self.retire(id, who);
            }
            return;
        }
        match started {
            Ok(id) => {
                self.state.host.crew.launched(who, &id);
                // Whoever asked for the review hears of its reviewer once this turn flushes save and publish.
                if let Who::Reviewer(review) = who {
                    self.reviewer_launched(review, Some(&id));
                }
            }
            Err(err) => {
                self.state.host.crew.unlaunched(who);
                let why = fair_base::SaidFailure::of(&err);
                if matches!(who, Who::Supervisor) {
                    self.supervisor_unlaunched(why);
                    return;
                }
                self.fault(HostOp::Session, why.clone());
                match (who, who.holder()) {
                    (_, Some(holder)) => match self.host_relaunch(None, holder) {
                        fair_carry::Relaunch::Allowed => {
                            self.moved(|mover| {
                                mover.session_ended(
                                    holder,
                                    SessionEnd::Relaunched {
                                        kept: None,
                                        model: None,
                                        by: None,
                                        why: Some(why.words().clone().widen()),
                                        ran: false,
                                    },
                                )
                            });
                        }
                        fair_carry::Relaunch::WaitsOnPerson | fair_carry::Relaunch::Exhausted => {
                            self.moved(|mover| {
                                mover.session_ended(holder, SessionEnd::Unlaunched { why })
                            });
                        }
                    },
                    (Who::Reviewer(review), None) => {
                        let _ = self.review_ended(review, None);
                        self.reviewer_launched(review, None);
                    }
                    (Who::Seat(_) | Who::Reader(_) | Who::Supervisor | Who::Serving, None) => {}
                }
            }
        }
    }

    /// HEAD as a poke or the watcher read it: the job starts at the first one, and each later one is seen; `done` hears once the look it left due ran.
    pub(super) fn seen(&mut self, head: Head, done: Option<Sender<()>>) {
        let before = self.number;
        match self.first.take() {
            Some((fresh, paused)) => {
                let room = self.job.room;
                self.moved(|mover| mover.started(head.clone(), fresh, room, paused));
                if self
                    .state
                    .carrying
                    .slot()
                    .refused_moved(&head, &self.job.root)
                    .is_some()
                {
                    self.moved(|mover| mover.seen(head));
                }
            }
            None => {
                self.moved(|mover| mover.seen(head));
            }
        }
        let Some(done) = done else {
            return;
        };
        let look = (self.reads.values())
            .filter(|(number, replaces)| *number > before && *replaces)
            .map(|(number, _)| *number)
            .max();
        match look {
            Some(number) => self.pokes.entry(number).or_default().push(done),
            None => {
                let _ = done.send(());
            }
        }
    }

    /// Asks the runtime for its sessions as of `now`: a session gone ends as the engine hears, and one stalled raises a stuck event. In external mode, checks and idleness are observed without probing external workers, and in `in_session` mode checks alone.
    pub(super) fn observe(&mut self, now: std::time::Instant) {
        if self.job.mode.serves_step() {
            self.observe_checks(now);
            return;
        }
        if self.job.mode.is_external() {
            self.raise_idle();
            self.observe_checks(now);
            return;
        }
        let job = Arc::clone(&self.job);
        self.lane(Lane::Sessions, None, move || {
            let observed = job.backend.observe();
            Box::new(move |owner: &mut Owner| match observed {
                Ok(observed) => owner.observed(&observed, now),
                Err(err) => {
                    let err = Error::from(err);
                    owner.fault(HostOp::Observe, fair_base::SaidFailure::of(&err));
                }
            })
        });
    }

    /// Raises, as a fault a person sees, a job that is not paused and owes work as it stands `checking` or `queued` at the HEAD it last saw, while no slow work, check or land runs, no session holds a task, a reading or a review, no external slot awaits `bind`, and no event is open; raised once until another event is recorded.
    pub(super) fn raise_idle(&mut self) {
        if self.ended || self.first.is_some() || self.busy > 0 || !self.effects.is_empty() {
            return;
        }
        let slot = self.state.carrying.slot();
        let crew_works = !self.state.host.crew.open_slots().is_empty()
            || (self.state.host.crew.iter()).any(|(_, member)| {
                matches!(member.who, Who::Reviewer(_)) || self.holds_task(member.who)
            });
        let newest = self.state.events.newest();
        if slot.paused()
            || slot.is_landing()
            || crew_works
            || self.state.events.open(Some(slot)).next().is_some()
            || (newest.is_some() && newest == self.idle_raised)
        {
            return;
        }
        let Some(head) = slot.head() else {
            return;
        };
        let stands = slot.stands(head);
        if !matches!(stands, JobStands::Checking | JobStands::Queued) {
            return;
        }
        let error = fair_base::SaidFailure::of(&crate::error::JobIdle { stands });
        let fact = Fact::Faulted {
            op: HostOp::Carry,
            error,
        };
        self.idle_raised = Some(self.state.events.record(fact, Vec::new()));
    }

    /// Records that the host could not do `op`, which `error` says, as an event.
    pub(super) fn fault(
        &mut self,
        op: HostOp,
        error: fair_base::SaidFailure<fair_lang::FindingCites>,
    ) {
        self.state
            .events
            .record(Fact::Faulted { op, error }, Vec::new());
    }

    /// Adds the feed `feed` of a session with a person's tools, which hears the events that reach whom it speaks as, `speaker`; the supervisor's first hears the open events that wait on it, since a feed that connects again, as after a restart, hears only later ones.
    pub(super) fn listen(&mut self, speaker: Speaker, feed: std::sync::mpsc::Sender<FeedItem>) {
        if speaker.is_supervisor()
            && let Some(open) = self.supervisor_open()
        {
            let _ = feed.send(FeedItem::Worker(open));
        }
        self.feeds.listen(speaker, feed);
    }

    /// Makes `feed` the session `id`'s, and sends it what it was told while it had none.
    pub(super) fn connect(&mut self, id: &SessionId, feed: std::sync::mpsc::Sender<FeedItem>) {
        self.feeds.connect(id, feed);
        let lines = (self.state.host.crew.get_mut(id))
            .map_or_else(Vec::new, |member| std::mem::take(&mut member.undelivered));
        for told in lines {
            self.feeds.tell(id, told);
        }
        let _ = self.untaken();
    }

    /// Tells the session `id` again, in order, the lines its closed feed did not deliver: `unsent`, then those `feed` still holds. A line no feed takes waits ahead of those already waiting, which were told later.
    pub(super) fn retell(
        &mut self,
        id: &SessionId,
        unsent: Option<FeedItem>,
        feed: std::sync::mpsc::Receiver<FeedItem>,
    ) {
        let lines: Vec<Told> = (unsent.into_iter())
            .chain(feed.try_iter())
            .filter_map(FeedItem::into_worker)
            .collect();
        // Gone before any line is sent, so none goes back into it.
        drop(feed);
        let waiting = (lines.into_iter())
            .filter_map(|told| self.feeds.hand(id, told))
            .collect();
        if let Some(member) = self.state.host.crew.get_mut(id) {
            member.requeue_undelivered(waiting);
        }
    }

    /// Sends each line told, and keeps each line no feed took for the session's next feed. Returns whether any line was kept on the crew.
    fn untaken(&mut self) -> bool {
        let mut kept = false;
        for (id, told) in self.feeds.saved() {
            if let Some(member) = self.state.host.crew.get_mut(&id) {
                member.queue_undelivered(told);
                kept = true;
            }
        }
        kept
    }

    /// The number of the next run of a check, recording `waiting`, the session of the crew that waits on its result, on its feed or on the call, and hears `lost` when the host ends first.
    pub(super) fn next_run(
        &mut self,
        waiting: Option<SessionId>,
        lost: fair_run::CheckResult,
    ) -> RunNumber {
        self.number += 1;
        let run = RunNumber::from(self.number);
        if let Some(worker) = waiting {
            if let Some(member) = self.state.host.crew.get_mut(&worker) {
                member.calls();
            }
            (self.state.host.worker_checks).push(Awaited { run, worker, lost });
        }
        run
    }

    /// Marks the worker-requested check `run` finished, and begins the measure of its waiting session's progress again. Returns whether that session asked the same again since, and so hears the end of its last ask alone.
    pub(super) fn worker_check_ended(&mut self, run: RunNumber) -> bool {
        let checks = &mut self.state.host.worker_checks;
        let Some(at) = checks.iter().position(|awaited| awaited.run == run) else {
            return false;
        };
        let ended = checks.remove(at);
        let is_asked_again = ended.is_asked_again(&checks[at..]);
        self.restart_quiet(&ended.worker);
        is_asked_again
    }

    /// The session `id` is gone, so it waits on no check.
    pub(super) fn forget_checks(&mut self, id: &SessionId) {
        (self.state.host.worker_checks).retain(|awaited| awaited.worker != *id);
    }

    /// Tells each worker that waited for a check of the host before this one that the check is gone, once however often it asked for it.
    pub(super) fn tell_lost_checks(&mut self) {
        let mut waited = std::mem::take(&mut self.state.host.worker_checks).into_iter();
        while let Some(awaited) = waited.next() {
            if awaited.is_asked_again(waited.as_slice()) {
                continue;
            }
            let Awaited { run, worker, lost } = awaited;
            let member = self.state.host.crew.get(&worker);
            if member.is_some_and(|member| matches!(member.who, Who::Seat(_) | Who::Serving)) {
                let result = CheckReply::Ran {
                    run: Some(run),
                    result: lost,
                };
                self.say_to(&worker, Told::CheckEnded(result));
            }
        }
    }

    /// The job ends: the engine's finish is saved with the life that `finish` is under way, and `then` hears what the end did once [`Owner::ending`] ran; refused while a land runs.
    pub(super) fn finish(&mut self, finish: Finish, then: Then<Result<Finished, Error>>) {
        let retired: Vec<SessionId> = self
            .state
            .host
            .crew
            .iter()
            .map(|(id, _)| id.clone())
            .collect();
        let was = std::mem::replace(&mut self.state.host.life, Life::finishing(finish.clone()));
        let finished = self.state.carrying.mover().finish();
        let dropped = match finished {
            Ok((dropped, next)) => {
                let _ = self.go(next);
                dropped
            }
            Err(refused) => {
                self.state.host.life = was;
                then(self, Err(edge::refusal(&refused)));
                return;
            }
        };
        self.ending(
            finish,
            Box::new(move |owner, design| {
                let ended = design.map(|design| Finished {
                    retired,
                    dropped,
                    design,
                });
                then(owner, ended);
            }),
        );
    }

    /// Applies `finish`, which an earlier host saved and did not see end; a finish that does not apply is stuck, and the job keeps its refs.
    pub(super) fn resume_finish(&mut self, finish: Finish) {
        self.ending(
            finish,
            Box::new(|owner, ended| {
                if let Err(err) = ended {
                    owner.fault(HostOp::Finish, fair_base::SaidFailure::of(&err));
                }
            }),
        );
    }

    /// Retires each session left, and once no work is in flight ends the job on the branch lane: `finish` applied, then the job's refs and the check pool. Then the saved state ends, the job's records of its sessions and parks go, the feeds close, the checkout is given up and the owner stops; `then` hears what became of the design. A finish that does not apply keeps the job's refs and its life.
    pub(super) fn ending(
        &mut self,
        finish: Finish,
        then: Then<Result<Option<DesignFinished>, Error>>,
    ) {
        let left: Vec<(SessionId, Who)> = (self.state.host.crew.iter())
            .map(|(id, member)| (id.clone(), member.who))
            .collect();
        for (id, who) in left {
            self.state.host.crew.remove(&id);
            self.retire(id, who);
        }
        let open_left: Vec<Who> = self.state.host.crew.open_slots().keys().copied().collect();
        for who in open_left {
            self.state.host.crew.remove_open_slot(who);
            self.remove_worktree_later(who);
        }
        self.when_drained(Box::new(move |owner: &mut Owner| {
            let job = Arc::clone(&owner.job);
            owner.lane(Lane::Branch, Some(SlowKind::Finish), move || {
                let ended = end(&job, finish);
                Box::new(move |owner: &mut Owner| {
                    if ended.is_ok() {
                        owner.ended();
                    }
                    then(owner, ended);
                })
            });
        }));
    }

    /// The job ended: its saved state and event log end, its records of sessions and parks go, the feeds close, the checkout is given up and the owner stops.
    fn ended(&mut self) {
        self.state.host.crew.clear();
        self.state.host.worker_checks.clear();
        self.record_sessions();
        if let Err(err) = self.store.end() {
            self.feeds.save_failed(&err);
        }
        if let Err(err) = self.state.events.end(&self.job.runtime) {
            self.feeds.save_failed(&err);
        }
        if let Ok(claim) = self.job.claim()
            && let Err(err) = OnDisk.unpark(&claim)
        {
            self.feeds.save_failed(&Error::from(err));
        }
        self.feeds.close();
        self.job.release();
        self.state.host.life = Life::default();
        self.ended = true;
        self.finished.store(true, Ordering::SeqCst);
        self.stopping = true;
        self.publish();
    }
}

/// What hears the end of work the owner waits on.
pub(super) type Then<R> = Box<dyn FnOnce(&mut Owner, R) + Send>;

/// The end of the job on the branch lane: `finish` applied, then the job's refs, the check pool, the job worktree's trust mark, and the design merge's folder.
fn end(job: &Job, finish: Finish) -> Result<Option<DesignFinished>, Error> {
    let main = job.repo.main_checkout();
    let resolve = job.runtime.entry(RuntimeEntry::DesignMerge);
    let design =
        job.write(|writer| writer.finish_job(finish.into_design(), &main, job.hash, &resolve))?;
    job.checks.end()?;
    let _ = job.backend.forget(&job.root);
    Ok(design)
}

/// Starts the session of `launched` at the place its runtime gives it: a worktree the host makes is reset to its input first.
fn start(job: &Job, launched: &Launched) -> Result<SessionId, Error> {
    let who = launched.who;
    let mut launch = Launch::new(
        who.name(job.hash),
        who.access(),
        launched.tools.clone(),
        launched.reads.clone(),
        launched.model.clone(),
    );
    if launched.omit_project_instructions {
        launch = launch.without_project_instructions();
    }
    let placing = job.backend.placing(&launch);
    let worktree = job.worktree_at(who, placing.place());
    let dir = match &worktree {
        Some(worktree) if worktree.host_made => {
            if let Some(input) = &launched.input {
                reset(job, who, input)?;
            } else {
                let head = job.repo.head()?.into();
                reset(job, who, &head)?;
            }
            worktree.dir.clone()
        }
        _ => job.root.to_path_buf(),
    };
    let _worktree_guard = worktree.as_ref().map(|_| {
        job.worktrees
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    });
    Ok(placing.start(dir)?)
}

/// Resets the worktree of the session of `who` to `input` on its branch, keeping the job's local files, once no check still has to stage from it; nothing for a session that works in the checkout.
pub(super) fn reset(job: &Job, who: Who, input: &ReadCommit) -> Result<(), Error> {
    let Some(worktree) = job.worktree(who) else {
        return Ok(());
    };
    job.checks.wait_unread(&worktree.dir);
    let local = job.repo.local_files()?;
    let _guard = job
        .worktrees
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    job.write(|writer| writer.reset_worktree(&worktree.dir, &worktree.branch, input, &local))
}

/// Removes the host-owned worktree of `who` if it exists on disk.
pub(super) fn remove_worktree(job: &Job, who: Who) -> Result<(), Error> {
    if let Some(worktree) = job.worktree(who)
        && fair_os::Disk::exists(&worktree.dir)
    {
        job.checks.wait_unread(&worktree.dir);
        let _guard = job
            .worktrees
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        job.write(|writer| writer.remove_worktree(&worktree.dir, &worktree.branch))?;
    }
    Ok(())
}

/// Retires the session `id` of `who`, removes its worktree, which the host reset, once no check still has to stage from it, and has its runtime remove what it keeps of it.
pub(super) fn retire(job: &Job, id: &SessionId, who: Who) -> Result<(), Error> {
    job.backend.retire(id)?;
    remove_worktree(job, who)?;
    job.backend.remove(id)?;
    Ok(())
}

/// Where a job with no tip on record starts: the marks of lands begun that never moved the branch go, then the engine reads where git says the job stands, from `first`, the layout's first tip when it gives one.
pub(super) fn fresh(
    job: &Job,
    first: Option<fair_project::ViewCommit>,
) -> Result<FreshStart, Error> {
    #[expect(
        clippy::redundant_closure_for_method_calls,
        reason = "the method's own lifetime does not take the writer the closure is handed"
    )]
    job.write(|writer| writer.drop_begun())?;
    Ok(job.engine.standing(&job.repo, first)?)
}
