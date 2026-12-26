//! The host's edge: the one module that implements [`Service`] for [`Host`]
//! as the edge in front of each state's owner. Each call reads what the
//! owner last published, or asks the owner for one move, and gives back the
//! owners' values as they come: the engine's facts, decisions and refusals,
//! the checks' results, the project's commits. It decides nothing itself and
//! words nothing; the MCP edge renders what it gives.

mod external;
mod hostless;
mod known;
mod review;
mod statements;
mod views;

pub(crate) use hostless::{attention, why};
pub(super) use known::Seated;
use known::Worker;

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use fair_agent::McpTool;
use fair_base::Speaker;
use fair_carry::{Owe, TaskHolder};
use fair_protocol::calls::{self, Decides};
use fair_protocol::events::{
    Asker, Event, EventChoice, Fact, FeedItem, Question, Ruled, Ruling, Told,
};
use fair_protocol::views::{
    BoundReply, Brief, CheckReply, Details, Finished, HostStatus, PollReply, Ran, ReviewReply,
    StepReply,
};
use fair_protocol::{CallRefused, Caller, Error, EventId, Returns, Role, Service, Unfound};

use super::Host;
use super::lanes::Lane;
use super::owner::{Owner, Promise, stopped};
use crate::events::asked_on_task_of;
use crate::ids::Who;

impl Host {
    /// Asks the owner for `call`'s reply, which a host that stopped refuses.
    fn on_owner<R: Send + 'static>(
        &self,
        call: impl FnOnce(&mut Owner, Promise<Result<R, crate::Error>>) + Send + 'static,
    ) -> Result<R, Error> {
        let reply = self.calls.ask(call).ok_or_else(stopped)?;
        Ok(reply?)
    }

    /// Makes the hand-in `call` of the session `worker`, and keeps on it a refusal of how it hands back, so the end of its turn says why; none while an earlier hand-in waited to be judged as the call was made, or once one is taken since, as that one counts.
    fn keeping_refusal<T>(
        &self,
        worker: &Worker,
        returns: Returns,
        call: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let now = self.shared.now();
        let judged = match worker.seat(&now.carrying) {
            Ok(seat) => now.carrying.seat_judged(seat),
            Err(_) => worker.reads(&now.carrying) && now.carrying.reading_given(),
        };
        let hand_ins = now.host.crew.get(worker.id()).map(|member| member.hand_ins);
        let handed = call();
        if !judged && let Err(why) = &handed {
            let (id, why) = (worker.id().clone(), why.clone());
            let _ = self.calls.ask(move |owner: &mut Owner, promise| {
                if let Some(member) = owner.state.host.crew.get_mut(&id)
                    && member.who.returns() == Some(returns)
                    && Some(member.hand_ins) == hand_ins
                {
                    member.refused_call = Some(why);
                }
                promise.keep(());
            });
        }
        handed
    }

    /// Whether a call's reply waits until the work it left due ran, as a test's queue runs it.
    fn settles(&self) -> bool {
        self.calls.settles
    }

    /// Owes the work that `layer` does on the design under `paths`, which starts once nothing else is owed.
    fn run_design(
        &self,
        layer: &fair_lang::LayerName,
        paths: &[fair_base::NamedPath],
    ) -> Result<Ran, Error> {
        let job = &self.shared.job;
        let runs = (self.shared.now().carrying)
            .design_runs(&job.engine, &job.repo, layer, paths)
            .map_err(crate::Error::from)?;
        if runs.is_empty() {
            let why = fair_carry::Unscoped::NoUnit {
                layers: vec![layer.clone()],
                by_paths: !paths.is_empty(),
            };
            return Err(Error::from(CallRefused::Unscoped(why)));
        }
        self.on_owner(move |owner, promise| {
            let next = owner.state.carrying.mover().run_design(runs);
            let _ = owner.go(next);
            promise.keep(Ok(Ran::Waits));
        })
    }
}

/// The serving session takes a task its seat opens, or the reading, itself: the crew holds it once, by the id its runtime gives it.
pub(super) fn serving(owner: &mut Owner) {
    if owner.state.host.crew.of(Who::Serving).is_some() {
        return;
    }
    let id = fair_agent::ServingBackend::session();
    owner
        .state
        .host
        .crew
        .seat(id, super::crew::Member::launched(Who::Serving, None));
}

/// The model a task's or reader's `model` runs on this runtime.
pub(super) fn model_of(
    job: &super::Job,
    model: &fair_carry::Model,
) -> Option<fair_base::ModelName> {
    model.name(|tier| job.backend.model(tier))
}

/// The tools a session of `who` may call: the supervisor's role's, or those of the role of how it hands its task back, so a seat's later task that carries back finds the design tool allowed.
pub(in crate::host) fn worker_tools(who: Who) -> Vec<&'static dyn McpTool> {
    if matches!(who, Who::Supervisor) {
        return Role::Supervises.tools();
    }
    who.returns()
        .map_or_else(Vec::new, |returns| Role::Works(returns).tools())
}

/// The commits read past the tip, whose messages may answer open events as a person's call would: each answer a trailer names is recorded as a ruling on its event.
pub(super) fn answers(owner: &mut Owner, unlanded: &fair_project::Unlanded) {
    for logged in &unlanded.commits {
        for fair_project::EventAnswer { event, choice } in logged.message.answers::<EventId>() {
            let _ = answer_event(owner, event, choice, Speaker::Person, None);
        }
    }
}

/// Records `text` as the answer `by` gave to the question `event`, tells the session that holds its task now, if any, and closes it.
fn answer_event(
    owner: &mut Owner,
    event: EventId,
    text: fair_base::SentWords,
    by: Speaker,
    reverses: Option<EventId>,
) -> Result<(), crate::Error> {
    let Some(record) = owner.state.events.find(event) else {
        return Err(crate::Error::from(Unfound::Event(event)));
    };
    let Some(question) = record.event().fact().as_asked() else {
        return Err(crate::Error::from(CallRefused::NotQuestion(event)));
    };
    if !record.host_chooses() {
        return Err(crate::Error::from(CallRefused::NotQuestion(event)));
    }
    let question = question.clone();
    let made = Ruling::Answered { event, text };
    owner.state.events.ruled(Ruled {
        by,
        made: made.clone(),
        why: None,
        reverses,
    })?;
    owner.state.events.close(event);
    let carrying = &owner.state.carrying;
    let worker = (owner.state.host.crew.iter())
        .find(|(_, member)| {
            (member.who.seat(carrying))
                .is_some_and(|seat| asked_on_task_of(&question, carrying, seat))
        })
        .map(|(id, _)| id.clone());
    if let Some(worker) = worker {
        owner.say_to(&worker, Told::Ruled(made));
    }
    Ok(())
}

/// A move's refusal, which crosses as the state the engine found.
pub(super) fn refusal<E>(refused: &fair_carry::Refused<E>) -> crate::Error {
    crate::Error::from(CallRefused::State(refused.found.clone()))
}

#[expect(
    clippy::disallowed_types,
    reason = "the edge gives the engine's facts of a move as they are"
)]
impl Service for Host {
    fn on_end(&self, then: Box<dyn FnOnce(bool) + Send>) {
        self.calls.on_end(then);
    }

    fn holds(&self, caller: &Caller) -> bool {
        self.member_of(caller).seated().is_some()
    }

    fn status(&self, _: calls::Status) -> HostStatus {
        views::status(&self.shared)
    }

    fn events(&self, call: calls::Events) -> Vec<Event> {
        self.shared.now().events.since(call.since)
    }

    fn show(&self, call: calls::Show) -> Result<Details, Error> {
        views::show(&self.shared, &call)
    }

    fn answer(&self, caller: &Caller, call: calls::Answer) -> Result<(), Error> {
        let by = self.member_of(caller).speaker()?;
        self.on_owner(move |owner, promise| {
            let answered = answer_event(owner, call.id, call.text, by, call.reverses);
            promise.keep(answered);
        })
    }

    fn decide(&self, caller: &Caller, call: calls::Decide) -> Result<(), Error> {
        let by = self.member_of(caller).speaker()?;
        self.on_owner(move |owner, promise| promise.keep(decide(owner, call, by)))
    }

    fn run(&self, caller: &Caller, call: calls::RunCarry) -> Result<Ran, Error> {
        let by = self.member_of(caller).speaker()?;
        if let fair_protocol::statements::RunScope::Units(units) = &call.ask.scope
            && let Some(layer) = (units.layers().iter())
                .find(|layer| self.shared.job.engine.design_work(layer).is_some())
        {
            let alone = units.layers().len() == 1
                && call.ask.at.is_none()
                && call.ask.note.is_none()
                && call.ask.model.is_none();
            if !alone {
                return Err(Error::from(CallRefused::DesignAlone(layer.clone())));
            }
            return self.run_design(layer, units.paths());
        }
        let is_pass = call.ask.at.is_none()
            && matches!(
                &call.ask.scope,
                fair_protocol::statements::RunScope::Units(units)
                    if units.paths().is_empty()
                        && matches!(units.layers(), [layer] if self.shared.job.engine.is_pass_layer(layer))
            );
        let rerun = if is_pass {
            None
        } else {
            let job = &self.shared.job;
            let rerun = statements::rerun(job, by, call.ask)?;
            let unscoped = (self.shared.now().carrying)
                .unscoped(&job.engine, &job.repo, &rerun)
                .map_err(crate::Error::from)?;
            if let Some(why) = unscoped {
                return Err(Error::from(CallRefused::Unscoped(why)));
            }
            Some(rerun)
        };
        let settles = self.settles();
        // A run plans on HEAD as it stands, so a host that has not looked yet looks first.
        let _ = self.calls.poke(&self.shared.job);
        self.on_owner(move |owner, promise| {
            let (run, next) = match rerun {
                Some(rerun) => owner.state.carrying.mover().run(rerun),
                None => owner.state.carrying.mover().run_pass(),
            };
            let _ = owner.go(next);
            if !settles {
                promise.keep(Ok(Ran::Waits));
                return;
            }
            owner.when_drained(Box::new(move |owner: &mut Owner| {
                let slot = owner.state.carrying.slot();
                let ran = match slot.began_from(run) {
                    Some(change) => Ran::Began(change),
                    None => Ran::Waits,
                };
                promise.keep(Ok(ran));
            }));
        })
    }

    fn undo(&self, call: calls::Undo) -> Result<(), Error> {
        self.on_owner(move |owner, promise| {
            let owed = owner.tried(|mover| mover.owe(Owe::Undo(call.change)));
            promise.keep(owed.map(|_| ()).map_err(|refused| refusal(&refused)));
        })
    }

    fn review(&self, call: calls::Review) -> Result<ReviewReply, Error> {
        review::review(self, call)
    }

    fn cancel(&self, _call: calls::Cancel) -> Result<Vec<fair_carry::Said>, Error> {
        self.on_owner(|owner, promise| {
            #[expect(
                clippy::redundant_closure_for_method_calls,
                reason = "the method's own lifetime does not take the mover the closure is handed"
            )]
            let moved = owner.tried(|mover| mover.cancel());
            promise.keep(moved.map_err(|refused| refusal(&refused)));
        })
    }

    fn extend(&self, _call: calls::Extend) -> Result<Vec<fair_carry::Said>, Error> {
        self.on_owner(|owner, promise| {
            let moved = owner.tried(|mover| mover.owe(Owe::Extend));
            promise.keep(moved.map_err(|refused| refusal(&refused)));
        })
    }

    fn override_reading(&self, call: calls::Override) -> Result<Vec<fair_carry::Said>, Error> {
        let now = self.shared.now();
        let job = &self.shared.job;
        let (commit, given) = statements::override_of(job, &call)?;
        let read = (now.carrying)
            .overriding(&job.repo, commit, given)
            .map_err(crate::Error::from)?;
        self.on_owner(move |owner, promise| {
            let moved = owner.tried(|mover| mover.owe(Owe::Override(read)));
            promise.keep(moved.map_err(|refused| refusal(&refused)));
        })
    }

    fn commit(&self, call: calls::Commit) -> Result<fair_project::OnLine, Error> {
        self.on_owner(move |owner, promise| {
            let job = Arc::clone(&owner.job);
            owner.lane(Lane::Branch, None, move || {
                let committed =
                    job.write(|writer| writer.commit_local(call.message.as_ref(), &call.paths));
                let head = job.head();
                Box::new(move |owner: &mut Owner| {
                    promise.keep(committed.map(fair_project::OnLine::from));
                    if let Ok(head) = head {
                        owner.seen(head, None);
                    }
                })
            });
        })
    }

    fn pause(&self, _call: calls::Pause) {
        let _ = self.calls.ask(|owner: &mut Owner, promise: Promise<()>| {
            owner.moved(|mover| mover.pause(true));
            promise.keep(());
        });
    }

    fn resume(&self, _call: calls::Resume) {
        let head = self.shared.job.head();
        let _ = self
            .calls
            .ask(move |owner: &mut Owner, promise: Promise<()>| {
                owner.moved(|mover| mover.pause(false));
                if let Ok(head) = head {
                    owner.seen(head, None);
                }
                promise.keep(());
            });
    }

    fn finish(&self, call: calls::Finish) -> Result<Finished, Error> {
        let finish = super::life::Finish::decided(&self.shared.job, call.design)?;
        self.on_owner(move |owner, promise| {
            owner.finish(finish, Box::new(move |_, ended| promise.keep(ended)));
        })
    }

    fn step(&self, _call: calls::Step) -> Result<StepReply, Error> {
        views::step(self)
    }

    fn poll(&self, call: calls::Poll) -> Result<PollReply, Error> {
        external::poll(self, call)
    }

    fn bind(&self, call: calls::Bind) -> Result<BoundReply, Error> {
        external::bind(self, call)
    }

    fn unbind(&self, call: calls::Unbind) -> Result<(), Error> {
        external::unbind(self, call)
    }

    fn roles(&self, caller: &Caller, _call: calls::Tools) -> Result<Vec<Role>, Error> {
        let mut known = self.member_of(caller);
        // A session can list its tools before its launch gives back its id, so the host holds it by the id it gives.
        if let Some((who, id)) = known.unbound() {
            let _ = self
                .calls
                .ask(move |owner: &mut Owner, promise: Promise<()>| {
                    owner.state.host.crew.launched(who, &id);
                    promise.keep(());
                });
            known = self.member_of(caller);
        }
        let seated = known.seated().ok_or(CallRefused::NoWorker)?;
        let returns = seated.returns();
        let _ = self
            .calls
            .ask(move |owner: &mut Owner, promise: Promise<()>| {
                owner.seated(seated.id());
                promise.keep(());
            });
        Ok(vec![Role::Works(returns)])
    }

    fn brief(&self, caller: &Caller, _call: calls::Brief) -> Result<Brief, Error> {
        let worker = self.member_of(caller).worker()?;
        if let Some(review) = review::reviewing(self, &worker) {
            return review::review_brief(self, &review);
        }
        let now = self.shared.now();
        if worker.reads(&now.carrying) {
            return if self.shared.job.mode.is_external() {
                external::reader_brief(
                    &self.shared.job,
                    &now.carrying,
                    &worker.workspace(&self.shared.job),
                )
            } else {
                statements::reading(&self.shared.job, &now.carrying)
            };
        }
        let seat = worker.seat(&now.carrying)?;
        statements::brief(self, &worker, seat)
    }

    fn check(&self, caller: &Caller, call: calls::Check) -> Result<CheckReply, Error> {
        statements::check(self, caller, call)
    }

    fn ties(&self, caller: &Caller, call: calls::Ties) -> Result<String, Error> {
        let worker = self.member_of(caller).worker()?;
        let seat = worker.seat(&self.shared.now().carrying)?;
        statements::ties(self, worker, seat, call)
    }

    fn submit(&self, caller: &Caller, call: calls::Submit) -> Result<fair_carry::HandBack, Error> {
        let worker = self.member_of(caller).worker()?;
        let seat = worker.seat(&self.shared.now().carrying)?;
        self.keeping_refusal(&worker, Returns::Result, || {
            statements::submit(self, worker.clone(), seat, call)
        })
    }

    fn reading(
        &self,
        caller: &Caller,
        call: calls::Reading,
    ) -> Result<fair_carry::HandBack, Error> {
        let worker = (self.member_of(caller).worker().ok())
            .filter(|worker| worker.reads(&self.shared.now().carrying))
            .ok_or(Error::from(CallRefused::NotReader))?;
        self.keeping_refusal(&worker, Returns::Read, || {
            let given = statements::given(&self.shared.job, &call.given)?;
            let id = worker.id().clone();
            self.on_owner(move |owner, promise| {
                let moved = owner.tried_with(|mover| mover.reading(given));
                if moved.is_ok()
                    && let Some(member) = owner.state.host.crew.get_mut(&id)
                {
                    member.returned();
                }
                promise.keep(moved.map_err(|refused| refusal(&refused)));
            })
        })
    }

    fn ask(&self, caller: &Caller, call: calls::Ask) -> Result<EventId, Error> {
        let worker = self.member_of(caller).worker()?;
        let now = self.shared.now();
        let seat = worker.seat(&now.carrying)?;
        let tile = (now.carrying.slot().tile_held(TaskHolder::Seat(seat)))
            .cloned()
            .ok_or(Error::from(CallRefused::Unheld))?;
        self.on_owner(move |owner, promise| {
            let held = owner.state.carrying.task_of(seat);
            let Some(task) = held.and_then(|task| owner.task_ref(task)) else {
                promise.keep(Err(crate::Error::from(CallRefused::Unheld)));
                return;
            };
            let asked = Fact::Asked(Question {
                question: call.question,
                tile,
                seat: None,
                asker: Some(Asker {
                    session: worker.id().clone(),
                    change: task.change,
                    task: task.task,
                }),
            });
            let event = owner.state.events.record(asked, vec![EventChoice::Wait]);
            promise.keep(Ok(event));
        })
    }

    fn finding(
        &self,
        caller: &Caller,
        call: calls::Finding,
    ) -> Result<Option<fair_carry::FindingNumber>, Error> {
        let worker = self.member_of(caller).worker()?;
        if let Some(review) = review::reviewing(self, &worker) {
            return review::reviewer_finding(self, &review, &call).map(|()| None);
        }
        let now = self.shared.now();
        let seat = worker.seat(&now.carrying)?;
        let task = now.carrying.task_of(seat).ok_or(CallRefused::Unheld)?;
        if let fair_project::Report::Diagnostic { evidence, .. } = &call.report {
            let stale = || CallRefused::StaleEvidence;
            // Check completion is queued before the caller receives the result.
            // Read on the same queue, since publication can lag the worker response.
            let id = evidence.clone();
            let result = self
                .calls
                .ask(move |owner: &mut Owner, promise| {
                    promise.keep(owner.state.carrying.evidence(task, &id).cloned());
                })
                .ok_or_else(stopped)?
                .ok_or_else(stale)?;
            let check = result.evidence_call().ok_or_else(stale)?;
            let input = now.carrying.task_start(seat).ok_or_else(stale)?.input;
            let job = &self.shared.job;
            let ask = statements::resolve_check_ask(
                self,
                job,
                &worker.workspace(job),
                Some(task),
                Some(&input),
                check.clone(),
            )?;
            if !result.answers(&ask) {
                return Err(Error::from(stale()));
            }
        }
        self.on_owner(move |owner, promise| {
            if owner.state.carrying.task_of(seat) != Some(task) {
                promise.keep(Err(crate::Error::from(CallRefused::Unheld)));
                return;
            }
            if let fair_project::Report::Diagnostic { evidence, .. } = &call.report
                && owner.state.carrying.evidence(task, evidence).is_none()
            {
                promise.keep(Err(crate::Error::from(CallRefused::StaleEvidence)));
                return;
            }
            let moved = owner.tried_with(|mover| mover.reported(task, call.report));
            promise.keep(moved.map(Some).map_err(|refused| refusal(&refused)));
        })
    }

    fn reviewed(&self, caller: &Caller, call: calls::Reviewed) -> Result<(), Error> {
        let worker = self.member_of(caller).worker()?;
        self.keeping_refusal(&worker, Returns::Review, || {
            review::reviewed(self, caller, call)
        })
    }

    fn design(
        &self,
        caller: &Caller,
        call: calls::Design,
    ) -> Result<fair_lang::FindingWords, Error> {
        let worker = self.member_of(caller).worker()?;
        let now = self.shared.now();
        let job = &self.shared.job;
        let reviews =
            (worker.reviewer()).is_some_and(|id| now.carrying.slot().reviews().of(id).is_some());
        let access = if worker.reads(&now.carrying) || reviews {
            fair_carry::DesignAccess::Reads
        } else {
            let seat = worker.seat(&now.carrying)?;
            let start = now
                .carrying
                .task_start(seat)
                .ok_or(Error::from(CallRefused::NoDesignTool))?;
            start.design.unwrap_or(fair_carry::DesignAccess::Reads)
        };
        let top = fair_base::RepoDir::from(&fair_base::FolderPath::top());
        let dir = worker.workspace(job).join(top.path_text());
        let answer = crate::toolbox::worker_call(&job.engine, &dir, &call.call, access)?;
        Ok(fair_base::OwnWords::words(&answer).widen())
    }

    fn hand_in_refused(&self, caller: &Caller, call: calls::HandInRefused) {
        if let Ok(worker) = self.member_of(caller).worker() {
            let _ = self.keeping_refusal::<()>(&worker, call.returns, || Err(call.why));
        }
    }

    fn turn_ends(&self, caller: &Caller, _call: calls::TurnEnds) -> Option<Told> {
        let known = self.member_of(caller);
        if let Some(seated) = known.seated() {
            return self
                .calls
                .ask(move |owner: &mut Owner, promise: Promise<Option<Told>>| {
                    promise.keep(owner.turn_ended(&seated));
                })
                .flatten();
        }
        if known.speaker().is_ok_and(|by| by.is_supervisor()) {
            return self
                .calls
                .ask(move |owner: &mut Owner, promise: Promise<Option<Told>>| {
                    promise.keep(owner.supervisor_turn_ended());
                })
                .flatten();
        }
        None
    }

    fn feed(&self, caller: &Caller) -> Receiver<FeedItem> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let known = self.member_of(caller);
        let (seated, speaker) = (known.seated(), known.speaker().ok());
        // The feed is connected before the call returns, so what is told next reaches it.
        let connected = self
            .calls
            .ask(move |owner: &mut Owner, promise: Promise<()>| {
                match (seated, speaker) {
                    (Some(seated), _) => owner.connect(seated.id(), sender),
                    (None, Some(speaker)) => owner.listen(speaker, sender),
                    // A worker the host holds in no seat yet hears nothing, and its feed ends.
                    (None, None) => {}
                }
                promise.keep(());
            });
        // A stopped owner's queue can hold the call, and the sender in it, until the host drops.
        if connected.is_none() {
            return std::sync::mpsc::channel().1;
        }
        receiver
    }

    fn feed_closed(&self, caller: &Caller, feed: Receiver<FeedItem>, unsent: Option<FeedItem>) {
        let seated = self.member_of(caller).seated();
        // The owner alone sends on a feed, so no line arrives while it reads this one out and drops it.
        let _ = self
            .calls
            .ask(move |owner: &mut Owner, promise: Promise<()>| {
                if let Some(seated) = seated {
                    owner.retell(seated.id(), unsent, feed);
                }
                promise.keep(());
            });
    }

    fn quiet(&self, then: &mut dyn FnMut()) -> bool {
        let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
        let (release_tx, release_rx) = crossbeam_channel::bounded::<()>(1);
        let sent = self.calls.send(Box::new(move |owner: &mut Owner| {
            let is_quiet = owner.quiet();
            let _ = ready_tx.send(is_quiet);
            if is_quiet {
                let _ = release_rx.recv();
            }
        }));
        // A stopped owner has no work under way.
        if !sent {
            then();
            return true;
        }
        if let Ok(false) = ready_rx.recv() {
            false
        } else {
            then();
            drop(release_tx);
            true
        }
    }
}

/// A choice: the engine's `Decided`, which the engine applies to the thing it names or refuses, or a choice on one of the host's own events; the ruling is recorded as an event once the choice is taken, with who made it and why. A refused choice records nothing.
fn decide(owner: &mut Owner, call: calls::Decide, by: Speaker) -> Result<(), crate::Error> {
    let why = Some(call.why);
    let reverses = call.reverses;
    if let Some(earlier) = reverses
        && (owner.state.events.find(earlier))
            .is_none_or(|record| record.event().fact().as_ruled().is_none())
    {
        return Err(crate::Error::from(CallRefused::NothingToReverse(earlier)));
    }
    match call.decides {
        Decides::Engine(decided) => {
            if let fair_carry::Decided::StartOver { task, discard, .. } = &decided
                && (discard.is_none() || *discard != owner.state.carrying.discard_token(*task))
            {
                return Err(crate::Error::from(CallRefused::ConfirmDiscard));
            }
            let next = (owner.state.carrying.mover())
                .decided(decided.clone(), by)
                .map_err(|refused| refusal(&refused))?;
            owner.state.events.ruled(Ruled {
                by,
                made: Ruling::Decided(decided),
                why,
                reverses,
            })?;
            let _ = owner.go(next);
            Ok(())
        }
        Decides::Event { id, choice } => {
            let record = (owner.state.events.find(id))
                .ok_or_else(|| crate::Error::from(Unfound::Event(id)))?;
            if !record.host_chooses() {
                return Err(crate::Error::from(Unfound::OpenEvent(id)));
            }
            if !record.offers().iter().any(|offer| offer.admits(&choice)) {
                return Err(crate::Error::from(CallRefused::NotOffered {
                    event: id,
                    choice,
                }));
            }
            if !choice.made_by(by) {
                return Err(crate::Error::from(CallRefused::PersonChoice {
                    event: id,
                    choice,
                }));
            }
            let ruled = Ruled {
                by,
                made: Ruling::Chose {
                    event: id,
                    choice: choice.clone(),
                },
                why,
                reverses,
            };
            if owner
                .state
                .carrying
                .slot()
                .supervising()
                .is_held_on(id.seq())
            {
                owner.state.events.ruled(ruled)?;
                owner.supervisor_released(id);
                return Ok(());
            }
            if choice.is_wait() {
                owner.state.events.ruled(ruled)?;
                return Ok(());
            }
            if choice.is_stop() {
                return owner.check_stopped(id, ruled);
            }
            owner.stall_decided(id, ruled, &choice)
        }
    }
}
