//! What the host shows of its own concepts around the engine's: its status,
//! `show`, and `step`. Each holds the owners' values as they come: the
//! engine's status and decisions, the checks' runs and results, the
//! project's commits. Where the job stands is the engine's one answer,
//! `SlotView::stands`; the host adds only the question someone chose to
//! wait on.

use std::time::Instant;

use fair_carry::{Head, Rows, RowsPage, TaskHolder};
use fair_project::OnLine;
use fair_protocol::events::{Event, Told};
use fair_protocol::views::{CrewMember, Details, HostStatus, NextStep, ReviewerStatus, StepReply};
use fair_protocol::{CallRefused, Error, EventId, ShowOf, Unfound, calls};

use super::super::{Host, Job, Published, Shared};
use super::Worker;
use crate::ids::Who;

/// The page size of `show rows`.
const ROWS_PAGE: usize = 50;

/// The host's status: the engine's `SlotView::status` with HEAD as the watcher read it, and the host's own beside it.
pub(super) fn status(shared: &Shared) -> HostStatus {
    todo!()
}

/// The open question event someone chose to wait on, if any.
fn waiting_question(now: &Published) -> Option<EventId> {
    todo!()
}

/// The commits past the tip up to HEAD that no reading took and the reader does not read, read from git as status asks; none off the job branch or before the first tip.
fn unread(job: &Job, now: &Published) -> Vec<OnLine> {
    todo!()
}

/// The open rows of the rows file at HEAD; empty when it does not read.
pub(super) fn open_rows(job: &Job) -> Rows {
    todo!()
}

/// One page of the open rows at HEAD, from `from`, with those the engine read as outdated listed apart.
fn rows_page(job: &Job, now: &Published, from: usize) -> RowsPage {
    todo!()
}

/// What `show` gives for an event, a change, a worker or a page of the open rows.
pub(super) fn show(shared: &Shared, call: &calls::Show) -> Result<Details, Error> {
    todo!()
}

/// A step reached the events up to `newest`, and takes what the job told `serving`, the holder of the serving seat's task, which reaches the serving session through one step.
fn stepped(host: &Host, serving: Option<&Worker>, newest: Option<EventId>) -> Vec<Told> {
    todo!()
}

/// What a session that does its host's tasks itself does next, once the work the step's look left due ran.
pub(super) fn step(host: &Host) -> Result<StepReply, Error> {
    todo!()
}

/// What the serving session does next as `now` holds the job, whose serving member is `worker`.
fn next_step(host: &Host, now: &Published, worker: Option<&Worker>) -> Result<NextStep, Error> {
    todo!()
}
