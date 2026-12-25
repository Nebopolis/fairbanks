//! The job's supervisor: a session with a person's tools that the engine
//! schedules inside its room when an event that reaches it waits and none
//! runs. Its feed carries every later event that reaches it. One lost after
//! an observe pass saw it run, or hung, is replaced by the next event that
//! needs one; one lost before any pass saw it run waits on a person's relaunch.

use std::collections::BTreeSet;

use fair_agent::{Observed, SessionId};
use fair_base::{SaidFailure, Speaker};
use fair_carry::SupervisorObserve;
use fair_protocol::EventId;
use fair_protocol::events::{Fact, HostOp, Stall, Told};

use super::owner::{Launched, Owner};
use crate::error::SupervisorUnresolved;
use crate::ids::Who;

/// Consecutive turn-end holds for the exact same open event set before alerting a person instead of looping forever.
const MAX_SUPERVISOR_HOLDS: u8 = 5;

impl Owner {
    /// Launches the supervisor session when the engine opens it inside its room; external mode leaves open events to the orchestrator.
    pub(super) fn open_supervisor(&mut self) {
        if self.job.mode.is_external() || self.state.host.crew.of(Who::Supervisor).is_some() {
            return;
        }
        let launch = Launched {
            who: Who::Supervisor,
            tools: super::edge::worker_tools(Who::Supervisor),
            reads: None,
            model: None,
            input: None,
            omit_project_instructions: false,
        };
        self.launch(launch, None);
    }

    /// Holds the job supervisor's turn while supervisor-actionable open events remain unresolved,
    /// resetting whenever the open set changes and surfacing a person-heeded fault after repeated ignores.
    pub(super) fn supervisor_turn_ended(&mut self) -> Option<Told> {
        let open = self.supervisor_open_events();
        if open.is_empty() {
            self.supervisor_holds = None;
            return None;
        }
        let holds = match &self.supervisor_holds {
            Some((prev, count)) if *prev == open => count.saturating_add(1),
            _ => 1,
        };
        if holds <= MAX_SUPERVISOR_HOLDS {
            self.supervisor_holds = Some((open.clone(), holds));
            return Some(Told::SupervisorOpen(open));
        }
        if holds == MAX_SUPERVISOR_HOLDS + 1 {
            let events = open.clone();
            self.supervisor_holds = Some((open, holds));
            self.fault(
                HostOp::Supervisor { held: false },
                SaidFailure::of(&SupervisorUnresolved {
                    events,
                    holds: MAX_SUPERVISOR_HOLDS,
                }),
            );
        }
        None
    }

    /// The line that tells the job supervisor the open events it must resolve, none while none waits.
    pub(super) fn supervisor_open(&self) -> Option<Told> {
        let open = self.supervisor_open_events();
        (!open.is_empty()).then_some(Told::SupervisorOpen(open))
    }

    /// Open events the job supervisor must resolve before ending its turn: worker questions,
    /// worker stalls (not the supervisor's own hold), and stuck tasks, excluding any event a
    /// person explicitly took with `wait`, slow checks, and disproportionate blast decisions.
    fn supervisor_open_events(&self) -> Vec<EventId> {
        let slot = self.state.carrying.slot();
        if self.job.mode.serves_step()
            || self.job.mode.is_external()
            || slot.paused()
            || self.state.host.life.finish().is_some()
        {
            return Vec::new();
        }
        let person_waited: BTreeSet<EventId> = self
            .state
            .events
            .iter()
            .filter_map(|record| {
                let ruled = record.event().fact().as_ruled()?;
                (!ruled.by.is_supervisor())
                    .then(|| ruled.made.waited())
                    .flatten()
            })
            .collect();
        self.state
            .events
            .open(Some(slot))
            .filter_map(|record| {
                let event = record.event();
                let id = event.id();
                let actionable = event.reaches(Speaker::Supervisor)
                    && !person_waited.contains(&id)
                    && event.fact().supervisor_actionable()
                    && !slot.supervising().is_held_on(id.seq());
                actionable.then_some(id)
            })
            .collect()
    }

    /// One observe pass over the supervisor: the session it holds as `observed` lists it, lost when among the `hung`, then a need to the engine for events that reach a supervisor while none runs. A job whose worker is its serving session or external orchestrator has none.
    pub(super) fn supervise(&mut self, observed: &[Observed], hung: &[SessionId]) {
        if self.job.mode.serves_step() || self.job.mode.is_external() {
            return;
        }
        self.supervisor_seen(observed, hung);
        let slot = self.state.carrying.slot();
        let supervising = slot.supervising();
        let absent = supervising.absent();
        let heard = supervising.heard();
        let began = self.state.carrying.slot().began();
        let due = (self.state.events.iter()).any(|record| {
            let event = record.event();
            let pre_change = !began && event.fact().is_checks_failed();
            !pre_change
                && event.reaches(Speaker::Supervisor)
                && (heard.is_none_or(|heard| event.id().seq() > heard)
                    || (absent && self.state.events.waits(event.id(), Some(slot)).is_open()))
        });
        if !due {
            return;
        }
        let newest = self.state.events.newest().map(EventId::seq);
        self.moved(|mover| mover.need_supervisor(newest));
    }

    /// Reads the supervisor's session as `observed` lists it: one seen running is alive; one gone or among the `hung` is retired, and waits on the next event when a pass saw it run, or on a person's relaunch when none did.
    fn supervisor_seen(&mut self, observed: &[Observed], hung: &[SessionId]) {
        let Some(id) = (self.state.host.crew.of(Who::Supervisor)).map(|(id, _)| id.clone()) else {
            return;
        };
        let runs = super::oversee::runs(observed, hung, &id);
        match self.state.carrying.slot().supervising().observe(runs) {
            SupervisorObserve::Quiet => {}
            SupervisorObserve::MarkAlive => {
                #[expect(
                    clippy::redundant_closure_for_method_calls,
                    reason = "the method's own lifetime does not take the mover the closure is handed"
                )]
                self.moved(|mover| mover.supervisor_alive());
            }
            SupervisorObserve::HoldOnEnd => {
                self.state.host.crew.remove(&id);
                self.retire(id.clone(), Who::Supervisor);
                let stalled = Fact::Stalled {
                    worker: id,
                    stall: Stall::Ended,
                };
                let offers = Stall::Ended.offers(true);
                let held = Some(self.state.events.record(stalled, offers).seq());
                self.moved(|mover| mover.supervisor_ended(held));
            }
            SupervisorObserve::End => {
                self.state.host.crew.remove(&id);
                self.retire(id, Who::Supervisor);
                self.moved(|mover| mover.supervisor_ended(None));
            }
        }
    }

    /// The supervisor could not launch, as `why` says: it is held on that event for a person's relaunch, as one lost before a pass saw it run is, since the events that need one still wait and each pass would launch it again.
    pub(super) fn supervisor_unlaunched(&mut self, why: SaidFailure<fair_lang::FindingCites>) {
        let fault = Fact::Faulted {
            op: HostOp::Supervisor { held: true },
            error: why,
        };
        let offers = Stall::Ended.offers(true);
        let held = Some(self.state.events.record(fault, offers).seq());
        self.moved(|mover| mover.supervisor_ended(held));
    }

    /// A person relaunched the supervisor the event `event` held: the next event that reaches one launches it.
    pub(super) fn supervisor_released(&mut self, event: EventId) {
        self.state.events.close(event);
        #[expect(
            clippy::redundant_closure_for_method_calls,
            reason = "the method's own lifetime does not take the mover the closure is handed"
        )]
        self.moved(|mover| mover.supervisor_released());
    }
}
