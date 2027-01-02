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
    let mut brief = fair_carry::BriefText::of_crate(fair_base::this_crate!());
    brief.push(fair_base::CitedText::from(text));
    brief
}

/// The one worker the fake host holds in a seat, by its id and the name it launched under.
struct HeldWorker {
    id: SessionId,
    name: SessionName,
}

impl ListedSession for HeldWorker {
    fn launched_as(&self) -> &SessionName {
        &self.name
    }

    fn runtime_id(&self) -> Option<&SessionId> {
        Some(&self.id)
    }

    fn kind(&self) -> SessionKind {
        SessionKind::WORKER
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
    deliverables: Mutex<Option<crate::Active>>,
    open_slots: Mutex<Vec<OpenSlot>>,
    active_slots: Mutex<Vec<ActiveSlot>>,
    next_worker: Mutex<u64>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeService {
    /// The one session this host treats as a worker.
    pub const WORKER: &'static str = "worker-session";

    /// The calls made so far, each as one line.
    #[must_use]
    pub fn calls(&self) -> Vec<String> {
        lock(&self.calls).clone()
    }

    /// Queues lines a feed prints.
    pub fn queue_feed(&self, items: Vec<FeedItem>) {
        lock(&self.feed).extend(items);
    }

    /// Drops the worker's session, as the host does when it retires it.
    pub fn forget_worker(&self) {
        *lock(&self.forgot_worker) = true;
    }

    /// Holds the worker as a launch under way, as the host does until the launch gives back its id or the worker's session lists its tools.
    pub fn launch_under_way(&self) {
        *lock(&self.unbound) = true;
    }

    /// Holds the job supervisor's turn on `events` at `turn_ends`; clear with an empty list.
    pub fn hold_supervisor(&self, events: Vec<EventId>) {
        *lock(&self.supervisor_open) = events;
    }

    /// Makes the host report work under way, so it is never quiet.
    pub fn set_busy(&self, busy: bool) {
        *lock(&self.busy) = busy;
    }

    /// Makes the next review wait until the test sends on the sender.
    #[must_use]
    pub fn hold_review(&self) -> Sender<()> {
        let (release, gate) = mpsc::channel();
        *lock(&self.slow_review) = Some(gate);
        release
    }

    /// Makes `finish` fail.
    pub fn refuse_finish(&self, refuse: bool) {
        *lock(&self.refuse_finish) = refuse;
    }

    /// Makes calls acting for a seat fail when the caller is not the seated worker.
    pub fn refuse_seat(&self, refuse: bool) {
        *lock(&self.refuse_seat) = refuse;
    }

    /// Replaces the feed receiver with `rx` and sends the unsent item to `closed` when the feed closes.
    pub fn hold_feed(&self, rx: Receiver<FeedItem>, closed: Sender<Option<FeedItem>>) {
        *lock(&self.held) = Some(rx);
        *lock(&self.closed) = Some(closed);
    }

    /// Returns a receiver that fires once `Service::feed` is called, for deterministic test synchronization.
    #[must_use]
    pub fn notify_feed_connected(&self) -> Receiver<()> {
        let (tx, rx) = mpsc::channel();
        *lock(&self.feed_connected) = Some(tx);
        rx
    }

    /// Replaces the event log, which otherwise holds one question.
    pub fn set_events(&self, events: Vec<Event>) {
        *lock(&self.events) = Some(events);
    }

    /// Sets the mode reported by `status` and enforced by `poll`, `bind`, and `unbind`.
    pub fn set_mode(&self, mode: HostMode) {
        *lock(&self.mode) = mode;
    }

    /// Sets the deliverables reported by `status`.
    pub fn set_deliverables(&self, deliverables: Option<crate::Active>) {
        *lock(&self.deliverables) = deliverables;
    }

    /// Sets the open slots returned by `poll`.
    pub fn set_open_slots(&self, slots: Vec<OpenSlot>) {
        *lock(&self.open_slots) = slots;
    }

    /// Sets the active slots returned by `poll` and recognized as workers.
    pub fn set_active_slots(&self, slots: Vec<ActiveSlot>) {
        *lock(&self.active_slots) = slots;
    }

    /// The event log.
    fn log(&self) -> Vec<Event> {
        let question = || {
            let Ok(Json(tile)) = Json::<TileKey>::read_bytes(br#""3k9m2x7q-code-d6a71b17""#) else {
                return Vec::new();
            };
            vec![Event::new(
                EventId::FIRST,
                Fact::Asked(Question {
                    question: SentWords::for_test("which?"),
                    tile,
                    seat: "s1".parse().ok(),
                    asker: None,
                }),
            )]
        };
        lock(&self.events).clone().unwrap_or_else(question)
    }

    fn record(&self, call: String) {
        lock(&self.calls).push(call);
    }

    /// Whether `caller` is the worker this host holds, as the lookup finds it among its one seat.
    fn is_worker(&self, caller: &Caller) -> bool {
        if let Some(id) = caller.id()
            && lock(&self.active_slots)
                .iter()
                .any(|slot| slot.worker == *id)
        {
            return true;
        }
        self.is_seat_of(caller) && !*lock(&self.unbound)
    }

    /// Whether `caller` is the session of this host's one seat, held or a launch under way.
    fn is_seat_of(&self, caller: &Caller) -> bool {
        if let Some(id) = caller.id()
            && lock(&self.active_slots)
                .iter()
                .any(|slot| slot.worker == *id)
        {
            return true;
        }
        let held = (Self::WORKER.parse().ok())
            .zip(Self::WORKER.parse().ok())
            .map(|(id, name)| HeldWorker { id, name });
        let seated = caller.among(held).is_seated();
        seated && !*lock(&self.forgot_worker)
    }

    /// The worker a call of `caller` acts for: the worker itself, or for another session the seat, unless no task is under way.
    fn acting(&self, caller: &Caller) -> Option<SessionId> {
        if let Some(id) = caller.id()
            && lock(&self.active_slots)
                .iter()
                .any(|slot| slot.worker == *id)
        {
            return Some(id.clone());
        }
        if *lock(&self.mode) == HostMode::External {
            return None;
        }
        if self.is_worker(caller) || !*lock(&self.refuse_seat) {
            Self::WORKER.parse().ok()
        } else {
            None
        }
    }

    fn change() -> Result<ChangeId, Error> {
        Ok("c7".parse()?)
    }
}

impl Service for FakeService {
    /// A fake host ends only as its socket closes.
    fn on_end(&self, _: Box<dyn FnOnce(bool) + Send>) {}

    fn holds(&self, caller: &Caller) -> bool {
        self.is_worker(caller)
    }

    fn status(&self, _: calls::Status) -> HostStatus {
        let paused = *lock(&self.paused);
        let mode = *lock(&self.mode);
        let active = lock(&self.active_slots).clone();
        let crew = active
            .iter()
            .filter(|slot| slot.kind == SlotKind::Task)
            .map(|slot| crate::views::CrewMember {
                session: slot.worker.clone(),
                tile: slot.tile.clone(),
                task: slot.working.then(|| "t0".parse().ok()).flatten(),
                worktree: Some(slot.worktree.clone()),
                usage: None,
            })
            .collect();
        let reading = active
            .iter()
            .find(|slot| slot.kind == SlotKind::Reader && slot.working)
            .map(|slot| slot.worker.clone());
        let reviewer = active
            .iter()
            .find(|slot| slot.kind == SlotKind::Reviewer && slot.working)
            .and_then(|slot| {
                let raw = format!(
                    r#"{{"id":"{}","tip":"0000000000000000000000000000000000000000","started":0}}"#,
                    slot.worker.as_str()
                );
                Json::<crate::views::ReviewerStatus>::read_bytes(raw.as_bytes())
                    .ok()
                    .map(|Json(running)| running)
            });
        HostStatus {
            mode,
            deliverables: lock(&self.deliverables).clone(),
            slot: SlotStatus {
                paused,
                stands: if paused {
                    JobStands::Paused
                } else {
                    JobStands::Working
                },
                change: None,
                decisions: Vec::new(),
                stale: Vec::new(),
                taken: Vec::new(),
                gaps: fair_carry::Gaps::default(),
            },
            asked: None,
            reading,
            crew,
            checks: Vec::new(),
            open: vec![EventId::FIRST],
            layers: "code".parse().into_iter().collect(),
            unread: Vec::new(),
            findings: RowCounts::default(),
            reviewer,
        }
    }

    fn events(&self, call: calls::Events) -> Vec<Event> {
        (self.log().into_iter())
            .filter(|event| call.since.is_none_or(|since| event.id() > since))
            .collect()
    }

    fn show(&self, call: calls::Show) -> Result<Details, Error> {
        let first = self.log().into_iter().next();
        match (call.id, first) {
            (ShowOf::Event(id), Some(event)) if event.id() == id => {
                let waits = EventWaits::Choices(vec![crate::events::EventChoice::Wait]);
                Ok(Details::of_event(event, waits))
            }
            (ShowOf::Event(id), _) => Err(Error::from(Unfound::Event(id))),
            (ShowOf::Change(change), _) => Err(Error::from(Unfound::Change(change))),
            (ShowOf::Worker(session), _) => Err(Error::from(Unfound::Worker(session))),
            (ShowOf::Rows, _) => Err(Error::from(CallRefused::NoTip)),
        }
    }

    fn answer(&self, caller: &Caller, call: calls::Answer) -> Result<(), Error> {
        let calls::Answer { id, text, reverses } = call;
        let reverses = reverses.map_or_default(|r| format!(" reversing {r}"));
        let by = caller.id().map_or("-", SessionId::as_str);
        self.record(format!("answer {id} {text}{reverses} by {by}"));
        Ok(())
    }

    fn decide(&self, caller: &Caller, call: calls::Decide) -> Result<(), Error> {
        let calls::Decide {
            decides,
            why,
            reverses,
        } = call;
        let reverses = reverses.map_or_default(|r| format!(" reversing {r}"));
        let by = caller.id().map_or("-", SessionId::as_str);
        let what = match decides {
            Decides::Engine(decided) => decided.to_string(),
            Decides::Event { id, choice } => format!("{id} {choice}"),
        };
        self.record(format!("decide {what} because {why}{reverses} by {by}"));
        Ok(())
    }

    fn run(&self, _: &Caller, call: calls::RunCarry) -> Result<Ran, Error> {
        let run = call.ask;
        let scope = match &run.scope {
            RunScope::Apply { row } => format!("apply {row}"),
            RunScope::Units(units) => {
                let layers: Vec<String> = units.layers().iter().map(ToString::to_string).collect();
                let paths: Vec<&str> = units.paths().iter().map(NamedPath::as_str).collect();
                format!("{} {}", layers.join(","), paths.join(","))
            }
        };
        let at = run
            .at
            .as_ref()
            .map_or_else(|| "tip".to_owned(), ToString::to_string);
        self.record(format!(
            "run {scope} {at} {}",
            run.note
                .as_ref()
                .map_or_else(String::new, ToString::to_string)
        ));
        Ok(Ran::Began(Self::change()?))
    }

    fn undo(&self, call: calls::Undo) -> Result<(), Error> {
        Err(Error::from(CallRefused::NotLanded(call.change)))
    }

    fn cancel(&self, _: calls::Cancel) -> Result<Vec<Said>, Error> {
        self.record("cancel".to_owned());
        Ok(vec![Said::SetAside(Self::change()?)])
    }

    fn extend(&self, _: calls::Extend) -> Result<Vec<Said>, Error> {
        self.record("extend".to_owned());
        Ok(vec![Said::Extended {
            change: Self::change()?,
            commits: Vec::new(),
        }])
    }

    fn override_reading(&self, call: calls::Override) -> Result<Vec<Said>, Error> {
        let commit = call
            .commit
            .as_ref()
            .map_or_else(|| "-".to_owned(), ToString::to_string);
        self.record(format!("override {commit}"));
        Ok(vec![Said::Overridden(fair_carry::Overrode::ReadsSo)])
    }

    fn commit(&self, call: calls::Commit) -> Result<fair_project::OnLine, Error> {
        let paths: Vec<&str> = call.paths.iter().map(NamedPath::as_str).collect();
        let message = call
            .message
            .as_ref()
            .map_or_else(|| "-".to_owned(), ToString::to_string);
        self.record(format!("commit {message} {}", paths.join(",")));
        Err(Error::from(CallRefused::NoTip))
    }

    fn review(&self, call: calls::Review) -> Result<ReviewReply, Error> {
        let gate = lock(&self.slow_review).take();
        if let Some(gate) = gate {
            let _ = gate.recv();
        }
        let of = match call.of {
            ReviewOf::Rev(rev) => rev.to_string(),
            ReviewOf::Diff(_) => "diff".to_owned(),
            ReviewOf::Reviewer(_) => {
                self.record("review reviewer".to_owned());
                return Err(Error::from(CallRefused::Unforked));
            }
        };
        self.record(format!("review {of}"));
        Ok(ReviewReply::DryRun(DryRun {
            findings: Vec::new(),
            runs_again: Vec::new(),
            imports: Vec::new(),
            rewrites: Vec::new(),
            departures: Vec::new(),
        }))
    }

    fn pause(&self, _: calls::Pause) {
        *lock(&self.paused) = true;
        self.record("pause".into());
    }

    fn resume(&self, _: calls::Resume) {
        *lock(&self.paused) = false;
        self.record("resume".into());
    }

    fn finish(&self, call: calls::Finish) -> Result<Finished, Error> {
        self.record(
            if call.design == fair_project::DesignAtFinish::Drop {
                "finish drop"
            } else {
                "finish"
            }
            .into(),
        );
        if *lock(&self.refuse_finish) {
            return Err(Error::from(CallRefused::ClaimHeld));
        }
        Ok(Finished {
            retired: Self::WORKER.parse::<SessionId>().into_iter().collect(),
            dropped: None,
            design: None,
        })
    }

    fn step(&self, _: calls::Step) -> Result<StepReply, Error> {
        self.record("step".into());
        Ok(StepReply {
            next: NextStep::Task {
                task: "t0".parse().ok(),
                workspace: PathBuf::from("/seat"),
                brief: Box::new(Brief::Task(TaskBrief {
                    workspace: None,
                    returns: Returns::Result,
                    task: brief("Write the outputs."),
                    reset: false,
                    kept: false,
                    design: false,
                    questions: Vec::new(),
                })),
            },
            events: Vec::new(),
            told: Vec::new(),
            open: Vec::new(),
        })
    }

    fn poll(&self, call: calls::Poll) -> Result<PollReply, Error> {
        if *lock(&self.mode) != HostMode::External {
            return Err(Error::from(CallRefused::NotExternal));
        }
        let events = self.events(calls::Events { since: call.since });
        let cursor = self.log().last().map(Event::id);
        let paused = *lock(&self.paused);
        let open_slots = lock(&self.open_slots).clone();
        let active_slots = lock(&self.active_slots).clone();
        Ok(PollReply {
            stands: if paused {
                JobStands::Paused
            } else {
                JobStands::Working
            },
            open_slots,
            active_slots,
            retired: Vec::new(),
            events,
            open_events: vec![EventId::FIRST],
            cursor,
            checks_running: 0,
            findings: RowCounts::default(),
        })
    }

    fn bind(&self, call: calls::Bind) -> Result<BoundReply, Error> {
        if *lock(&self.mode) != HostMode::External {
            return Err(Error::from(CallRefused::NotExternal));
        }
        let slot = call.slot;
        let active = lock(&self.active_slots);
        if active.iter().any(|entry| entry.slot == slot) {
            return Err(Error::from(CallRefused::SlotAlreadyBound(slot)));
        }
        let worker = if let Some(id) = call.worker {
            if active.iter().any(|entry| entry.worker == id) {
                return Err(Error::from(CallRefused::WorkerAlreadyBound(id)));
            }
            id
        } else {
            let mut seq = lock(&self.next_worker);
            loop {
                *seq = seq.saturating_add(1);
                let id = fair_agent::ExternalBackend::session(*seq);
                if !active.iter().any(|entry| entry.worker == id) {
                    break id;
                }
            }
        };
        drop(active);
        let mut open = lock(&self.open_slots);
        let idx = open
            .iter()
            .position(|entry| entry.slot == slot)
            .ok_or(Error::from(Unfound::Slot(slot)))?;
        let removed = open.remove(idx);
        drop(open);
        let worktree = removed.worktree.clone();
        lock(&self.active_slots).push(ActiveSlot {
            slot,
            worker: worker.clone(),
            kind: removed.kind,
            working: true,
            tile: removed.tile,
            worktree: worktree.clone(),
            told: Vec::new(),
        });
        self.record(format!("bind {slot} {}", worker.as_str()));
        let brief = call.include_brief.then(|| {
            Box::new(Brief::Task(TaskBrief {
                workspace: Some(worktree.clone()),
                returns: removed.kind.returns(),
                task: brief("do the task"),
                reset: true,
                kept: removed.kept,
                design: false,
                questions: Vec::new(),
            }))
        });
        Ok(BoundReply {
            slot,
            worker,
            worktree,
            brief,
        })
    }

    fn unbind(&self, call: calls::Unbind) -> Result<(), Error> {
        if *lock(&self.mode) != HostMode::External {
            return Err(Error::from(CallRefused::NotExternal));
        }
        let mut active = lock(&self.active_slots);
        let idx = active
            .iter()
            .position(|entry| entry.worker == call.worker)
            .ok_or_else(|| Error::from(Unfound::Worker(call.worker.clone())))?;
        let removed = active.remove(idx);
        drop(active);
        let _ = removed;
        self.record(format!(
            "unbind {} keep={}",
            call.worker.as_str(),
            call.keep_edits
        ));
        Ok(())
    }

    fn roles(&self, caller: &Caller, _: calls::Tools) -> Result<Vec<Role>, Error> {
        if let Some(id) = caller.id()
            && let Some(slot) = lock(&self.active_slots)
                .iter()
                .find(|entry| entry.worker == *id)
        {
            return Ok(vec![Role::Works(slot.kind.returns())]);
        }
        if !self.is_seat_of(caller) {
            return Err(Error::from(CallRefused::NoWorker));
        }
        // A launch under way is held once its session lists its tools.
        *lock(&self.unbound) = false;
        Ok(vec![Role::Works(Returns::Result)])
    }

    fn brief(&self, caller: &Caller, _: calls::Brief) -> Result<Brief, Error> {
        match self.acting(caller) {
            Some(worker) if worker.as_str() != Self::WORKER => {
                self.record(format!("brief {}", worker.as_str()));
            }
            _ => self.record("brief".into()),
        }
        Ok(Brief::Task(TaskBrief {
            workspace: None,
            returns: Returns::Result,
            task: brief("do the task"),
            reset: false,
            kept: false,
            design: false,
            questions: Vec::new(),
        }))
    }

    fn check(&self, caller: &Caller, call: calls::Check) -> Result<CheckReply, Error> {
        let worker = self.acting(caller);
        let whose = worker.as_ref().map_or("the job", SessionId::as_str);
        let check = call.check();
        self.record(format!("check {check} on {whose}"));
        if check.to_string() == fair_base::DESIGN_CHECK {
            return Err(Error::from(CallRefused::NoTip));
        }
        let raw = format!(
            r#"{{"run":1,"check":"{check}","serves":[1],"state":{{"queued":{{"waiting":{{"secs":0,"nanos":0}}}}}}}}"#
        );
        let Json(status) = Json::<CheckStatus>::read_bytes(raw.as_bytes())
            .map_err(|fault| Error::misnamed(&fault))?;
        Ok(CheckReply::Queued(status))
    }

    fn ties(&self, caller: &Caller, _: calls::Ties) -> Result<String, Error> {
        let Some(worker) = self.acting(caller) else {
            return Err(Error::from(CallRefused::Unheld));
        };
        if worker.as_str() == Self::WORKER {
            self.record("ties".to_owned());
        } else {
            self.record(format!("ties {}", worker.as_str()));
        }
        Ok("Draft empty.".to_owned())
    }

    fn submit(&self, caller: &Caller, call: calls::Submit) -> Result<fair_carry::HandBack, Error> {
        let Some(worker) = self.acting(caller) else {
            return Err(Error::from(CallRefused::Unheld));
        };
        if worker.as_str() == Self::WORKER {
            self.record(format!("submit {}", call.summary));
        } else {
            self.record(format!("submit {} on {}", call.summary, worker.as_str()));
        }
        Ok(fair_carry::HandBack::FIRST)
    }

    fn reading(&self, _: &Caller, call: calls::Reading) -> Result<fair_carry::HandBack, Error> {
        self.record(format!("reading {}", call.given.intent));
        Ok(fair_carry::HandBack::FIRST)
    }

    fn ask(&self, _: &Caller, _: calls::Ask) -> Result<EventId, Error> {
        Ok(EventId::FIRST.next())
    }

    fn finding(
        &self,
        _: &Caller,
        _: calls::Finding,
    ) -> Result<Option<fair_carry::FindingNumber>, Error> {
        self.record("finding".into());
        Ok(Some(fair_carry::FindingNumber::FIRST))
    }

    fn reviewed(&self, _: &Caller, _: calls::Reviewed) -> Result<(), Error> {
        self.record("reviewed".into());
        Ok(())
    }

    fn design(&self, _: &Caller, call: calls::Design) -> Result<fair_lang::FindingWords, Error> {
        let said = format!("design {:?}", call.call);
        self.record(said.clone());
        let words: fair_base::CrateWords = fair_base::said!(&said);
        Ok(words.widen())
    }

    fn hand_in_refused(&self, caller: &Caller, call: calls::HandInRefused) {
        let worker = self.acting(caller);
        let whose = worker.as_ref().map_or("the job", SessionId::as_str);
        self.record(format!("refused {:?} of {whose}", call.returns));
    }

    fn turn_ends(&self, caller: &Caller, _: calls::TurnEnds) -> Option<Told> {
        if let Some(returns) = SessionKind::WORKER
            .returns()
            .filter(|_| self.is_worker(caller))
        {
            return Some(Told::Unreturned(returns));
        }
        let open = lock(&self.supervisor_open).clone();
        (!open.is_empty()).then_some(Told::SupervisorOpen(open))
    }

    fn feed(&self, _: &Caller) -> Receiver<FeedItem> {
        if let Some(tx) = lock(&self.feed_connected).take() {
            let _ = tx.send(());
        }
        if let Some(held) = lock(&self.held).take() {
            return held;
        }
        let (tx, rx) = mpsc::channel();
        for item in lock(&self.feed).drain(..) {
            let _ = tx.send(item);
        }
        rx
    }

    fn feed_closed(&self, _: &Caller, _feed: Receiver<FeedItem>, unsent: Option<FeedItem>) {
        if let Some(closed) = lock(&self.closed).as_ref() {
            let _ = closed.send(unsent);
        }
    }

    fn quiet(&self, then: &mut dyn FnMut()) -> bool {
        if *lock(&self.busy) {
            return false;
        }
        then();
        true
    }
}
