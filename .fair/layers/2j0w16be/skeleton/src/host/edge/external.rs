//! External orchestrator calls (`poll`, `bind`, `unbind`) for a host running
//! in [`fair_protocol::HostMode::External`].

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use fair_agent::SessionId;
use fair_carry::{Head, JobStands, Relaunch, SeatId, SessionEnd, TaskHolder};
use fair_project::ReadCommit;
use fair_protocol::events::Told;
use fair_protocol::views::{ActiveSlot, BoundReply, Brief, OpenSlot, PollReply, SlotNotice};
use fair_protocol::{CallRefused, Caller, Error, EventId, SlotId, Unfound, calls};

use super::super::crew::{Member, OpenSlotState};
use super::super::lanes::Lane;
use super::super::owner::{self, Owner, Promise};
use super::super::{Host, Job, oversee};
use super::{Worker, model_of, review, statements, views, worker_tools};
use crate::ids::{TaskRef, Who};

/// Maximum seconds a single `poll` call may block waiting for state changes.
const MAX_POLL_WAIT_SECS: u64 = 60;

/// Interval cap between condvar wake checks while `poll` waits.
const POLL_WAIT_SLICE: Duration = Duration::from_millis(250);

/// Renders a reader brief in external mode, attaching the reader's host-owned worktree path.
pub(super) fn reader_brief(
    job: &Job,
    carrying: &fair_carry::Carrying,
    worktree: &Path,
) -> Result<Brief, Error> {
    todo!()
}

/// Blocks up to `wait` until open slots, notices, new/open events, or an at-rest state appear.
fn wait_for_poll(host: &Host, since: Option<EventId>, wait: Duration) {
    todo!()
}

/// Builds one atomic [`PollReply`] on the owner, draining active workers' queued notices and retirements.
fn snapshot_poll(
    owner: &mut Owner,
    since: Option<EventId>,
    head: &Head,
    findings: fair_carry::RowCounts,
) -> PollReply {
    todo!()
}

/// Polls an external host for open slots, active slots with newly drained notices, retired slots, events, and standing.
pub(super) fn poll(host: &Host, call: calls::Poll) -> Result<PollReply, Error> {
    todo!()
}

/// Verifies `who` still has engine work backing `slot`, returning the commit to reset to and optional seat task ref.
fn validate_open_slot(
    owner: &mut Owner,
    slot: SlotId,
    who: Who,
) -> Result<(Option<ReadCommit>, Option<TaskRef>), crate::Error> {
    todo!()
}

/// A claim of an open slot while its worktree is reset. The slot stays open meanwhile, so the engine may open it again or let it go, and the claim keeps every other `bind` off the worktree.
struct PendingClaim {
    slot: SlotId,
    who: Who,
    requested_worker: Option<SessionId>,
    reset_commit: Option<ReadCommit>,
    reset_task: Option<TaskRef>,
    worktree: PathBuf,
}

/// Ends a slot's claim on the owner after its worktree reset finished: with the slot still open and the engine's work still there, the slot closes and its worker is bound; else a slot still open is there for the next `bind`, and the worktree of one that went goes too.
fn finish_claim_slot(
    owner: &mut Owner,
    pending: PendingClaim,
    reset: Result<(), crate::Error>,
    promise: Promise<Result<(SessionId, OpenSlotState, PathBuf), crate::Error>>,
) {
    todo!()
}

/// Claims `slot` on the owner, prepares its host-owned worktree on its lane, and binds the worker once the reset ends. A slot another `bind` claims is as good as bound, and its worktree is not touched.
fn claim_slot(
    owner: &mut Owner,
    slot: SlotId,
    who: Who,
    requested_worker: Option<SessionId>,
    promise: Promise<Result<(SessionId, OpenSlotState, PathBuf), crate::Error>>,
) {
    todo!()
}

/// Renders the initial brief for a newly bound external worker.
fn render_bound_brief(
    host: &Host,
    slot: SlotId,
    who: Who,
    worker: &Worker,
    worktree: &Path,
) -> Result<Brief, Error> {
    todo!()
}

/// Binds an external worker to an open slot, prepares its worktree, and returns its initial brief when `include_brief` is true.
pub(super) fn bind(host: &Host, call: calls::Bind) -> Result<BoundReply, Error> {
    todo!()
}

/// Chooses `SessionEnd::Relaunched` when `holder` is under the host relaunch bound, or `SessionEnd::Ended` when exhausted or waiting on a person.
fn end_for_relaunch(
    owner: &Owner,
    worker_id: &SessionId,
    holder: TaskHolder,
    kept: Option<ReadCommit>,
    why: Option<fair_carry::LayerWords>,
    ran: bool,
) -> SessionEnd {
    todo!()
}

/// Removes an unbound worker from the crew, clears its stall and pending check links, and schedules retirement without echoing in `poll.retired`.
fn detach_unbound(owner: &mut Owner, worker_id: &SessionId, who: Who) {
    todo!()
}

/// Handles unbinding a worker bound to `seat`, keeping `worker_id` in the crew until any `keep_edits` snapshot succeeds.
fn unbind_seat(
    owner: &mut Owner,
    worker_id: SessionId,
    seat: SeatId,
    keep_edits: bool,
    why: Option<fair_carry::LayerWords>,
    promise: Promise<Result<(), crate::Error>>,
) {
    todo!()
}

/// Unbinds an externally bound worker, optionally preserving uncommitted worktree edits for the next worker.
pub(super) fn unbind(host: &Host, call: calls::Unbind) -> Result<(), Error> {
    todo!()
}

/// Ensures `Told::wakes` stays aligned with [`SlotNotice`].
const _: fn(&Told) -> bool = Told::wakes;
