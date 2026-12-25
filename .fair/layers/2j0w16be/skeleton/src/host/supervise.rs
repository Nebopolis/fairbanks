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
        todo!()
    }

    /// Holds the job supervisor's turn while supervisor-actionable open events remain unresolved,
    /// resetting whenever the open set changes and surfacing a person-heeded fault after repeated ignores.
    pub(super) fn supervisor_turn_ended(&mut self) -> Option<Told> {
        todo!()
    }

    /// The line that tells the job supervisor the open events it must resolve, none while none waits.
    pub(super) fn supervisor_open(&self) -> Option<Told> {
        todo!()
    }

    /// Open events the job supervisor must resolve before ending its turn: worker questions,
    /// worker stalls (not the supervisor's own hold), and stuck tasks, excluding any event a
    /// person explicitly took with `wait`, slow checks, and disproportionate blast decisions.
    fn supervisor_open_events(&self) -> Vec<EventId> {
        todo!()
    }

    /// One observe pass over the supervisor: the session it holds as `observed` lists it, lost when among the `hung`, then a need to the engine for events that reach a supervisor while none runs. A job whose worker is its serving session or external orchestrator has none.
    pub(super) fn supervise(&mut self, observed: &[Observed], hung: &[SessionId]) {
        todo!()
    }

    /// Reads the supervisor's session as `observed` lists it: one seen running is alive; one gone or among the `hung` is retired, and waits on the next event when a pass saw it run, or on a person's relaunch when none did.
    fn supervisor_seen(&mut self, observed: &[Observed], hung: &[SessionId]) {
        todo!()
    }

    /// The supervisor could not launch, as `why` says: it is held on that event for a person's relaunch, as one lost before a pass saw it run is, since the events that need one still wait and each pass would launch it again.
    pub(super) fn supervisor_unlaunched(&mut self, why: SaidFailure<fair_lang::FindingCites>) {
        todo!()
    }

    /// A person relaunched the supervisor the event `event` held: the next event that reaches one launches it.
    pub(super) fn supervisor_released(&mut self, event: EventId) {
        todo!()
    }
}
