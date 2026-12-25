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
use fair_protocol::{CallRefused, Caller, Error, EventId, Role, Service, Unfound};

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
        todo!()
    }

    /// Whether a call's reply waits until the work it left due ran, as a test's queue runs it.
    fn settles(&self) -> bool {
        todo!()
    }
}

/// The serving session takes a task its seat opens, or the reading, itself: the crew holds it once, by the id its runtime gives it.
pub(super) fn serving(owner: &mut Owner) {
    todo!()
}

/// The model a task's or reader's `model` runs on this runtime.
pub(super) fn model_of(
    job: &super::Job,
    model: &fair_carry::Model,
) -> Option<fair_base::ModelName> {
    todo!()
}

/// The tools a session of `who` may call: the supervisor's role's, or those of the role of how it hands its task back, so a seat's later task that carries back finds the design tool allowed.
pub(in crate::host) fn worker_tools(who: Who) -> Vec<&'static dyn McpTool> {
    todo!()
}

/// The commits read past the tip, whose messages may answer open events as a person's call would: each answer a trailer names is recorded as a ruling on its event.
pub(super) fn answers(owner: &mut Owner, unlanded: &fair_project::Unlanded) {
    todo!()
}

/// Records `text` as the answer `by` gave to the question `event`, tells the session that holds its task now, if any, and closes it.
fn answer_event(
    owner: &mut Owner,
    event: EventId,
    text: fair_base::SentWords,
    by: Speaker,
    reverses: Option<EventId>,
) -> Result<(), crate::Error> {
    todo!()
}

/// A move's refusal, which crosses as the state the engine found.
pub(super) fn refusal<E>(refused: &fair_carry::Refused<E>) -> crate::Error {
    todo!()
}

#[expect(
    clippy::disallowed_types,
    reason = "the edge gives the engine's facts of a move as they are"
)]
impl Service for Host {
    fn on_end(&self, then: Box<dyn FnOnce(bool) + Send>) {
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

    fn run(&self, caller: &Caller, call: calls::RunCarry) -> Result<Ran, Error> {
        todo!()
    }

    fn undo(&self, call: calls::Undo) -> Result<(), Error> {
        todo!()
    }

    fn review(&self, call: calls::Review) -> Result<ReviewReply, Error> {
        todo!()
    }

    fn cancel(&self, _call: calls::Cancel) -> Result<Vec<fair_carry::Said>, Error> {
        todo!()
    }

    fn extend(&self, _call: calls::Extend) -> Result<Vec<fair_carry::Said>, Error> {
        todo!()
    }

    fn override_reading(&self, call: calls::Override) -> Result<Vec<fair_carry::Said>, Error> {
        todo!()
    }

    fn commit(&self, call: calls::Commit) -> Result<fair_project::OnLine, Error> {
        todo!()
    }

    fn pause(&self, _call: calls::Pause) {
        todo!()
    }

    fn resume(&self, _call: calls::Resume) {
        todo!()
    }

    fn finish(&self, call: calls::Finish) -> Result<Finished, Error> {
        todo!()
    }

    fn step(&self, _call: calls::Step) -> Result<StepReply, Error> {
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

    fn roles(&self, caller: &Caller, _call: calls::Tools) -> Result<Vec<Role>, Error> {
        todo!()
    }

    fn brief(&self, caller: &Caller, _call: calls::Brief) -> Result<Brief, Error> {
        todo!()
    }

    fn check(&self, caller: &Caller, call: calls::Check) -> Result<CheckReply, Error> {
        todo!()
    }

    fn ties(&self, caller: &Caller, call: calls::Ties) -> Result<String, Error> {
        todo!()
    }

    fn submit(&self, caller: &Caller, call: calls::Submit) -> Result<fair_carry::HandBack, Error> {
        todo!()
    }

    fn reading(&self, caller: &Caller, call: calls::Reading) -> Result<(), Error> {
        todo!()
    }

    fn ask(&self, caller: &Caller, call: calls::Ask) -> Result<EventId, Error> {
        todo!()
    }

    fn finding(&self, caller: &Caller, call: calls::Finding) -> Result<(), Error> {
        todo!()
    }

    fn reviewed(&self, caller: &Caller, call: calls::Reviewed) -> Result<(), Error> {
        todo!()
    }

    fn design(
        &self,
        caller: &Caller,
        call: calls::Design,
    ) -> Result<fair_lang::FindingWords, Error> {
        todo!()
    }

    fn turn_ends(&self, caller: &Caller, _call: calls::TurnEnds) -> Option<Told> {
        todo!()
    }

    fn feed(&self, caller: &Caller) -> Receiver<FeedItem> {
        todo!()
    }

    fn feed_closed(&self, caller: &Caller, feed: Receiver<FeedItem>, unsent: Option<FeedItem>) {
        todo!()
    }

    fn quiet(&self, then: &mut dyn FnMut()) -> bool {
        todo!()
    }
}

/// A choice: the engine's `Decided`, which the engine applies to the thing it names or refuses, or a choice on one of the host's own events; the ruling is recorded as an event once the choice is taken, with who made it and why. A refused choice records nothing.
fn decide(owner: &mut Owner, call: calls::Decide, by: Speaker) -> Result<(), crate::Error> {
    todo!()
}
