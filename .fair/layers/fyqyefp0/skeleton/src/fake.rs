//! A scripted [`Service`] for a caller's tests: it answers every call the
//! same way, records the calls that change state, and lets the test set what
//! some of them give.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};

use fair_agent::{SessionId, SessionName};
use fair_base::{NamedPath, SentWords};
use fair_carry::{ChangeId, JobStands, RowCounts, Said, SlotStatus, TileKey};
use fair_form::{Format as _, Json};
use fair_run::CheckStatus;

use crate::calls::{self, Decides};
use crate::events::{Event, Fact, FeedItem, Question, Told};
use crate::statements::{ReviewOf, RunScope};
use crate::views::{
    ActiveSlot, BoundReply, Brief, CheckReply, Details, DryRun, EventWaits, Finished, HostStatus,
    NextStep, OpenSlot, PollReply, Ran, ReviewReply, SlotKind, StepReply, TaskBrief,
};
use crate::{
    CallRefused, Caller, Error, EventId, HostMode, ListedSession, Returns, Role, Service,
    SessionKind, ShowOf, Unfound,
};

/// The fake engine's brief, saying `text`.
fn brief(text: &str) -> fair_carry::BriefText {
    todo!()
}

/// The one worker the fake host holds in a seat, by its id and the name it launched under.
struct HeldWorker {
    id: SessionId,
    name: SessionName,
}

impl ListedSession for HeldWorker {
    fn launched_as(&self) -> &SessionName {
        todo!()
    }

    fn runtime_id(&self) -> Option<&SessionId> {
        todo!()
    }

    fn kind(&self) -> SessionKind {
        todo!()
    }
}

/// A service that answers every call the same way and records the calls that change state.
#[derive(Default)]
pub struct FakeService {
    paused: Mutex<bool>,
    calls: Mutex<Vec<String>>,
    feed: Mutex<Vec<FeedItem>>,
    held: Mutex<Option<Receiver<FeedItem>>>,
    closed: Mutex<Option<Sender<Option<FeedItem>>>>,
    feed_connected: Mutex<Option<Sender<()>>>,
    forgot_worker: Mutex<bool>,
    unbound: Mutex<bool>,
    busy: Mutex<bool>,
    events: Mutex<Option<Vec<Event>>>,
    refuse_finish: Mutex<bool>,
    refuse_seat: Mutex<bool>,
    slow_review: Mutex<Option<Receiver<()>>>,
    supervisor_open: Mutex<Vec<EventId>>,
    mode: Mutex<HostMode>,
    open_slots: Mutex<Vec<OpenSlot>>,
    active_slots: Mutex<Vec<ActiveSlot>>,
    next_worker: Mutex<u64>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    todo!()
}

impl FakeService {
    /// The one session this host treats as a worker.
    pub const WORKER: &'static str = "worker-session";

    /// The calls made so far, each as one line.
    #[must_use]
    pub fn calls(&self) -> Vec<String> {
        todo!()
    }

    /// Queues lines a feed prints.
    pub fn queue_feed(&self, items: Vec<FeedItem>) {
        todo!()
    }

    /// Drops the worker's session, as the host does when it retires it.
    pub fn forget_worker(&self) {
        todo!()
    }

    /// Holds the worker as a launch under way, as the host does until the launch gives back its id or the worker's session lists its tools.
    pub fn launch_under_way(&self) {
        todo!()
    }

    /// Holds the job supervisor's turn on `events` at `turn_ends`; clear with an empty list.
    pub fn hold_supervisor(&self, events: Vec<EventId>) {
        todo!()
    }

    /// Makes the host report work under way, so it is never quiet.
    pub fn set_busy(&self, busy: bool) {
        todo!()
    }

    /// Makes the next review wait until the test sends on the sender.
    #[must_use]
    pub fn hold_review(&self) -> Sender<()> {
        todo!()
    }

    /// Makes `finish` fail.
    pub fn refuse_finish(&self, refuse: bool) {
        todo!()
    }

    /// Makes calls acting for a seat fail when the caller is not the seated worker.
    pub fn refuse_seat(&self, refuse: bool) {
        todo!()
    }

    /// Replaces the feed receiver with `rx` and sends the unsent item to `closed` when the feed closes.
    pub fn hold_feed(&self, rx: Receiver<FeedItem>, closed: Sender<Option<FeedItem>>) {
        todo!()
    }

    /// Returns a receiver that fires once `Service::feed` is called, for deterministic test synchronization.
    #[must_use]
    pub fn notify_feed_connected(&self) -> Receiver<()> {
        todo!()
    }

    /// Replaces the event log, which otherwise holds one question.
    pub fn set_events(&self, events: Vec<Event>) {
        todo!()
    }

    /// Sets the mode reported by `status` and enforced by `poll`, `bind`, and `unbind`.
    pub fn set_mode(&self, mode: HostMode) {
        todo!()
    }

    /// Sets the open slots returned by `poll`.
    pub fn set_open_slots(&self, slots: Vec<OpenSlot>) {
        todo!()
    }

    /// Sets the active slots returned by `poll` and recognized as workers.
    pub fn set_active_slots(&self, slots: Vec<ActiveSlot>) {
        todo!()
    }

    /// The event log.
    fn log(&self) -> Vec<Event> {
        todo!()
    }

    fn record(&self, call: String) {
        todo!()
    }

    /// Whether `caller` is the worker this host holds, as the lookup finds it among its one seat.
    fn is_worker(&self, caller: &Caller) -> bool {
        todo!()
    }

    /// Whether `caller` is the session of this host's one seat, held or a launch under way.
    fn is_seat_of(&self, caller: &Caller) -> bool {
        todo!()
    }

    /// The worker a call of `caller` acts for: the worker itself, or for another session the seat, unless no task is under way.
    fn acting(&self, caller: &Caller) -> Option<SessionId> {
        todo!()
    }

    fn change() -> Result<ChangeId, Error> {
        todo!()
    }
}

impl Service for FakeService {
    /// A fake host ends only as its socket closes.
    fn on_end(&self, _: Box<dyn FnOnce(bool) + Send>) {
        todo!()
    }

    fn holds(&self, caller: &Caller) -> bool {
        todo!()
    }

    fn status(&self, _: calls::Status) -> HostStatus {
        todo!()
    }

    fn events(&self, call: calls::Events) -> Vec<Event> {
        todo!()
    }

    fn show(&self, call: calls::Show) -> Result<Details, Error> {
        todo!()
    }

    fn answer(&self, caller: &Caller, call: calls::Answer) -> Result<(), Error> {
        todo!()
    }

    fn decide(&self, caller: &Caller, call: calls::Decide) -> Result<(), Error> {
        todo!()
    }

    fn run(&self, _: &Caller, call: calls::RunCarry) -> Result<Ran, Error> {
        todo!()
    }

    fn undo(&self, call: calls::Undo) -> Result<(), Error> {
        todo!()
    }

    fn cancel(&self, _: calls::Cancel) -> Result<Vec<Said>, Error> {
        todo!()
    }

    fn extend(&self, _: calls::Extend) -> Result<Vec<Said>, Error> {
        todo!()
    }

    fn override_reading(&self, call: calls::Override) -> Result<Vec<Said>, Error> {
        todo!()
    }

    fn commit(&self, call: calls::Commit) -> Result<fair_project::OnLine, Error> {
        todo!()
    }

    fn review(&self, call: calls::Review) -> Result<ReviewReply, Error> {
        todo!()
    }

    fn pause(&self, _: calls::Pause) {
        todo!()
    }

    fn resume(&self, _: calls::Resume) {
        todo!()
    }

    fn finish(&self, call: calls::Finish) -> Result<Finished, Error> {
        todo!()
    }

    fn step(&self, _: calls::Step) -> Result<StepReply, Error> {
        todo!()
    }

    fn poll(&self, call: calls::Poll) -> Result<PollReply, Error> {
        todo!()
    }

    fn bind(&self, call: calls::Bind) -> Result<BoundReply, Error> {
        todo!()
    }

    fn unbind(&self, call: calls::Unbind) -> Result<(), Error> {
        todo!()
    }

    fn roles(&self, caller: &Caller, _: calls::Tools) -> Result<Vec<Role>, Error> {
        todo!()
    }

    fn brief(&self, caller: &Caller, _: calls::Brief) -> Result<Brief, Error> {
        todo!()
    }

    fn check(&self, caller: &Caller, call: calls::Check) -> Result<CheckReply, Error> {
        todo!()
    }

    fn ties(&self, caller: &Caller, _: calls::Ties) -> Result<String, Error> {
        todo!()
    }

    fn submit(&self, caller: &Caller, call: calls::Submit) -> Result<fair_carry::HandBack, Error> {
        todo!()
    }

    fn reading(&self, _: &Caller, call: calls::Reading) -> Result<(), Error> {
        todo!()
    }

    fn ask(&self, _: &Caller, _: calls::Ask) -> Result<EventId, Error> {
        todo!()
    }

    fn finding(&self, _: &Caller, _: calls::Finding) -> Result<(), Error> {
        todo!()
    }

    fn reviewed(&self, _: &Caller, _: calls::Reviewed) -> Result<(), Error> {
        todo!()
    }

    fn design(&self, _: &Caller, call: calls::Design) -> Result<fair_lang::FindingWords, Error> {
        todo!()
    }

    fn turn_ends(&self, caller: &Caller, _: calls::TurnEnds) -> Option<Told> {
        todo!()
    }

    fn feed(&self, _: &Caller) -> Receiver<FeedItem> {
        todo!()
    }

    fn feed_closed(&self, _: &Caller, _feed: Receiver<FeedItem>, unsent: Option<FeedItem>) {
        todo!()
    }

    fn quiet(&self, then: &mut dyn FnMut()) -> bool {
        todo!()
    }
}
