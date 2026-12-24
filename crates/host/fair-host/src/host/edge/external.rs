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
    statements::reading(job, carrying).map(|mut brief| {
        if let Brief::Task(ref mut task_brief) = brief {
            task_brief.workspace = Some(worktree.to_path_buf());
        }
        brief
    })
}

/// Blocks up to `wait` until open slots, notices, new/open events, or an at-rest state appear.
fn wait_for_poll(host: &Host, since: Option<EventId>, wait: Duration) {
    let deadline = Instant::now() + wait;
    loop {
        let seen_gen = host.shared.generation();
        let now = host.shared.now();
        let slot_view = now.carrying.slot();
        let has_open_slots = !now.host.crew.open_slots().is_empty();
        let has_retired = !now.host.crew.retired().is_empty();
        let has_told = now
            .host
            .crew
            .iter()
            .any(|(_, member)| !member.undelivered.is_empty());
        let has_new_events = !now.events.since(since).is_empty();
        let has_open_events = now.events.open(Some(slot_view)).next().is_some();
        let checks_running = host.shared.job.checks.running(Instant::now()).len();
        let head = host.shared.job.head().unwrap_or(Head::Off);
        let stands = slot_view.stands(&head);
        let at_rest = matches!(
            stands,
            JobStands::Settled
                | JobStands::Paused
                | JobStands::Finished
                | JobStands::OffBranch
                | JobStands::Refused { .. }
                | JobStands::Decides { .. }
                | JobStands::Owing
        ) && checks_running == 0
            && !slot_view.is_landing()
            && slot_view.head().is_some();
        if has_open_slots || has_retired || has_told || has_new_events || has_open_events || at_rest
        {
            break;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if remaining.is_zero() {
            break;
        }
        let _ = host
            .shared
            .wait_since(seen_gen, remaining.min(POLL_WAIT_SLICE));
    }
}

/// Builds one atomic [`PollReply`] on the owner, draining active workers' queued notices and retirements.
fn snapshot_poll(
    owner: &mut Owner,
    since: Option<EventId>,
    head: &Head,
    findings: fair_carry::RowCounts,
) -> PollReply {
    let job = &owner.job;
    let slot_view = owner.state.carrying.slot();
    let stands = slot_view.stands(head);
    let open_slots: Vec<OpenSlot> = owner
        .state
        .host
        .crew
        .open_slots()
        .iter()
        .filter_map(|(&who, state)| {
            let slot = who.slot_id()?;
            let tile = match who {
                Who::Seat(seat) => slot_view.tile_held(TaskHolder::Seat(seat)).cloned(),
                Who::Reader(_) | Who::Reviewer(_) | Who::Supervisor | Who::Serving => None,
            };
            let tools = worker_tools(who)
                .into_iter()
                .map(|tool| tool.word().to_owned())
                .collect();
            Some(OpenSlot {
                slot,
                kind: slot.kind(),
                tile,
                model: state.model.clone(),
                access: who.access(),
                tools,
                worktree: job.workspace(who),
                project_instructions: !state.omit_project_instructions,
                kept: state.kept,
            })
        })
        .collect();
    let active_slots: Vec<ActiveSlot> = owner
        .state
        .host
        .crew
        .iter_mut()
        .filter_map(|(id, member)| {
            let who = member.who;
            let slot = who.slot_id()?;
            let tile = match who {
                Who::Seat(seat) => slot_view.tile_held(TaskHolder::Seat(seat)).cloned(),
                Who::Reader(_) | Who::Reviewer(_) | Who::Supervisor | Who::Serving => None,
            };
            let working = match who {
                Who::Seat(seat) => owner.state.carrying.task_of(seat).is_some(),
                Who::Reader(_) => slot_view.reading(),
                Who::Reviewer(review) => slot_view.reviews().of(review).is_some(),
                Who::Supervisor | Who::Serving => false,
            };
            let told = std::mem::take(&mut member.undelivered)
                .into_iter()
                .map(|told| SlotNotice {
                    wakes: told.wakes(),
                    told,
                })
                .collect();
            Some(ActiveSlot {
                slot,
                worker: id.clone(),
                kind: slot.kind(),
                working,
                tile,
                worktree: job.workspace(who),
                told,
            })
        })
        .collect();
    let retired = owner.state.host.crew.take_retired();
    let events = owner.state.events.since(since);
    let open_events = owner
        .state
        .events
        .open(Some(slot_view))
        .map(|record| record.event().id())
        .collect();
    let cursor = owner.state.events.newest();
    let checks_running = job.checks.running(Instant::now()).len();
    PollReply {
        stands,
        open_slots,
        active_slots,
        retired,
        events,
        open_events,
        cursor,
        checks_running,
        findings,
    }
}

/// Polls an external host for open slots, active slots with newly drained notices, retired slots, events, and standing.
pub(super) fn poll(host: &Host, call: calls::Poll) -> Result<PollReply, Error> {
    if !host.shared.job.mode.is_external() {
        return Err(Error::from(CallRefused::NotExternal));
    }
    let _ = host.calls.poke(&host.shared.job);
    if host.settles() {
        host.calls.drained();
    }
    let wait = Duration::from_secs(call.wait_secs.unwrap_or(0).min(MAX_POLL_WAIT_SECS));
    if !wait.is_zero() {
        wait_for_poll(host, call.since, wait);
    }
    let head = host.shared.job.head().unwrap_or(Head::Off);
    let findings = views::open_rows(&host.shared.job).counts();
    host.on_owner(move |owner, promise| {
        promise.keep(Ok(snapshot_poll(owner, call.since, &head, findings)));
    })
}

/// Verifies `who` still has engine work backing `slot`, returning the commit to reset to and optional seat task ref.
fn validate_open_slot(
    owner: &mut Owner,
    slot: SlotId,
    who: Who,
) -> Result<(Option<ReadCommit>, Option<TaskRef>), crate::Error> {
    match who {
        Who::Seat(seat) => {
            let Some(start) = owner.state.carrying.task_start(seat) else {
                owner.state.host.crew.remove_open_slot(who);
                return Err(crate::Error::from(CallRefused::Unheld));
            };
            let task_ref = owner.task_ref(start.task);
            Ok((Some(start.input), task_ref))
        }
        Who::Reader(_) => {
            if !owner.state.carrying.slot().reading() {
                owner.state.host.crew.remove_open_slot(who);
                return Err(crate::Error::from(Unfound::Slot(slot)));
            }
            Ok((None, None))
        }
        Who::Reviewer(review_id) => {
            let Some(review) = owner.state.carrying.slot().reviews().of(review_id) else {
                owner.state.host.crew.remove_open_slot(who);
                return Err(crate::Error::from(Unfound::Slot(slot)));
            };
            Ok((Some(review.tip().clone()), None))
        }
        Who::Supervisor | Who::Serving => Err(crate::Error::from(Unfound::Slot(slot))),
    }
}

/// Completes a slot claim on the owner after the slot worktree reset finished, re-validating engine state before inserting the bound member.
struct PendingClaim {
    slot: SlotId,
    who: Who,
    requested_worker: Option<SessionId>,
    open_state: OpenSlotState,
    reset_commit: Option<ReadCommit>,
    reset_task: Option<TaskRef>,
    worktree: PathBuf,
}

fn finish_claim_slot(
    owner: &mut Owner,
    pending: PendingClaim,
    reset: Result<(), crate::Error>,
    promise: Promise<Result<(SessionId, OpenSlotState, PathBuf), crate::Error>>,
) {
    let PendingClaim {
        slot,
        who,
        requested_worker,
        open_state,
        reset_commit,
        reset_task,
        worktree,
    } = pending;
    if let Err(err) = reset {
        owner.state.host.crew.open_slot(who, open_state);
        owner
            .state
            .host
            .crew
            .prune_open_slots(&owner.state.carrying);
        promise.keep(Err(err));
        return;
    }
    if owner.state.host.crew.of(who).is_some() {
        owner.remove_worktree_later(who);
        promise.keep(Err(crate::Error::from(CallRefused::SlotAlreadyBound(slot))));
        return;
    }
    if let Some(ref id) = requested_worker
        && owner.state.host.crew.get(id).is_some()
    {
        owner.state.host.crew.open_slot(who, open_state);
        owner
            .state
            .host
            .crew
            .prune_open_slots(&owner.state.carrying);
        if owner.state.host.crew.open_slot_get(who).is_none() {
            owner.remove_worktree_later(who);
        }
        promise.keep(Err(crate::Error::from(CallRefused::WorkerAlreadyBound(
            id.clone(),
        ))));
        return;
    }
    if let Err(err) = validate_open_slot(owner, slot, who) {
        owner.remove_worktree_later(who);
        promise.keep(Err(err));
        return;
    }
    let worker_id = requested_worker.unwrap_or_else(|| owner.state.host.crew.mint_worker());
    let mut member = Member::launched(who, model_of(&owner.job, &open_state.model));
    member.requested_model = Some(open_state.model.clone());
    member.omit_project_instructions = open_state.omit_project_instructions;
    member.reset_to = reset_task;
    member.reset_input = reset_commit;
    member.seated = true;
    owner.state.host.crew.seat(worker_id.clone(), member);
    promise.keep(Ok((worker_id, open_state, worktree)));
}

/// Claims `slot` on the owner, prepares its host-owned worktree on its lane, and inserts the bound member once reset succeeds.
fn claim_slot(
    owner: &mut Owner,
    slot: SlotId,
    who: Who,
    requested_worker: Option<SessionId>,
    promise: Promise<Result<(SessionId, OpenSlotState, PathBuf), crate::Error>>,
) {
    if owner.state.host.crew.of(who).is_some() {
        promise.keep(Err(crate::Error::from(CallRefused::SlotAlreadyBound(slot))));
        return;
    }
    if owner.state.host.crew.open_slot_get(who).is_none() {
        promise.keep(Err(crate::Error::from(Unfound::Slot(slot))));
        return;
    }
    if let Some(ref id) = requested_worker
        && owner.state.host.crew.get(id).is_some()
    {
        promise.keep(Err(crate::Error::from(CallRefused::WorkerAlreadyBound(
            id.clone(),
        ))));
        return;
    }
    let (reset_commit, reset_task) = match validate_open_slot(owner, slot, who) {
        Ok(validated) => validated,
        Err(err) => {
            promise.keep(Err(err));
            return;
        }
    };
    let Some(open_state) = owner.state.host.crew.remove_open_slot(who) else {
        promise.keep(Err(crate::Error::from(Unfound::Slot(slot))));
        return;
    };
    let worktree = owner.job.workspace(who);
    let job = Arc::clone(&owner.job);
    let commit_for_lane = reset_commit.clone();
    let pending = PendingClaim {
        slot,
        who,
        requested_worker,
        open_state,
        reset_commit,
        reset_task,
        worktree,
    };
    owner.lane(Owner::lane_of(who), None, move || {
        let commit = match commit_for_lane {
            Some(commit) => Ok(commit),
            None => job.repo.head().map(Into::into).map_err(crate::Error::from),
        };
        let reset = commit.and_then(|commit| owner::reset(&job, who, &commit));
        Box::new(move |owner: &mut Owner| finish_claim_slot(owner, pending, reset, promise))
    });
}

/// Renders the initial brief for a newly bound external worker.
fn render_bound_brief(
    host: &Host,
    slot: SlotId,
    who: Who,
    worker: &Worker,
    worktree: &Path,
) -> Result<Brief, Error> {
    match who {
        Who::Seat(seat) => statements::brief(host, worker, seat),
        Who::Reader(_) => {
            let now = host.shared.now();
            reader_brief(&host.shared.job, &now.carrying, worktree)
        }
        Who::Reviewer(review_id) => {
            let review_run = host
                .shared
                .now()
                .carrying
                .slot()
                .reviews()
                .of(review_id)
                .cloned()
                .ok_or(Error::from(Unfound::Slot(slot)))?;
            review::review_brief(host, &review_run)
        }
        Who::Supervisor | Who::Serving => Err(Error::from(Unfound::Slot(slot))),
    }
}

/// Binds an external worker to an open slot, prepares its worktree, and returns its initial brief when `include_brief` is true.
pub(super) fn bind(host: &Host, call: calls::Bind) -> Result<BoundReply, Error> {
    if !host.shared.job.mode.is_external() {
        return Err(Error::from(CallRefused::NotExternal));
    }
    let slot = call.slot;
    let who = Who::from_slot(slot);
    let requested_worker = call.worker;

    let (worker_id, open_state, worktree) = host.on_owner(move |owner, promise| {
        claim_slot(owner, slot, who, requested_worker, promise);
    })?;

    let brief = if call.include_brief {
        let rendered = host
            .member_of(&Caller::worker(&worker_id))
            .worker()
            .and_then(|worker| render_bound_brief(host, slot, who, &worker, &worktree));
        match rendered {
            Ok(brief) => Some(Box::new(brief)),
            Err(err) => {
                let rollback_id = worker_id.clone();
                let _ = host.calls.ask(move |owner: &mut Owner, promise| {
                    owner.state.host.crew.remove(&rollback_id);
                    owner.state.host.crew.open_slot(who, open_state);
                    owner
                        .state
                        .host
                        .crew
                        .prune_open_slots(&owner.state.carrying);
                    if owner.state.host.crew.open_slot_get(who).is_none() {
                        owner.remove_worktree_later(who);
                    }
                    promise.keep(());
                });
                return Err(err);
            }
        }
    } else {
        None
    };

    Ok(BoundReply {
        slot,
        worker: worker_id,
        worktree,
        brief,
    })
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
    match owner.host_relaunch(Some(worker_id), holder) {
        Relaunch::Allowed => SessionEnd::Relaunched {
            kept,
            model: None,
            by: None,
            why,
            ran,
        },
        Relaunch::WaitsOnPerson | Relaunch::Exhausted => SessionEnd::Ended { kept, why },
    }
}

/// Removes an unbound worker from the crew, clears its stall and pending check links, and schedules retirement without echoing in `poll.retired`.
fn detach_unbound(owner: &mut Owner, worker_id: &SessionId, who: Who) {
    owner.unstall(worker_id);
    owner.worker_checks.retain(|_, worker| worker != worker_id);
    owner.state.host.crew.remove(worker_id);
    owner.retire_unbound(worker_id.clone(), who);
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
    let who = Who::Seat(seat);
    let has_reason = why.is_some();
    let working = owner.holds_unreturned(who);
    if working && keep_edits {
        let input = owner
            .state
            .carrying
            .task_start(seat)
            .map(|start| start.input);
        let job = Arc::clone(&owner.job);
        owner.lane(Lane::Seat(seat), None, move || {
            let saved = match input {
                Some(input) => oversee::kept(&job, who, &input).map(Some),
                None => Ok(None),
            };
            Box::new(move |owner: &mut Owner| match saved {
                Ok(kept) => {
                    if owner.state.host.crew.get(&worker_id).is_none() {
                        promise.keep(Ok(()));
                        return;
                    }
                    let ran = kept.is_some() || has_reason;
                    detach_unbound(owner, &worker_id, who);
                    let holder = TaskHolder::Seat(seat);
                    let end = end_for_relaunch(owner, &worker_id, holder, kept, why, ran);
                    owner.moved(|mover| mover.session_ended(TaskHolder::Seat(seat), end));
                    owner.when_drained(Box::new(move |_| promise.keep(Ok(()))));
                }
                Err(err) => promise.keep(Err(err)),
            })
        });
        return;
    }
    detach_unbound(owner, &worker_id, who);
    let end = if working {
        let holder = TaskHolder::Seat(seat);
        end_for_relaunch(owner, &worker_id, holder, None, why, has_reason)
    } else {
        // Covers both idle seats (`task_of == None`) and `TaskState::Handed` seats so a subsequent `SentBack` opens a fresh slot.
        SessionEnd::Ended { kept: None, why }
    };
    owner.moved(|mover| mover.session_ended(TaskHolder::Seat(seat), end));
    owner.when_drained(Box::new(move |_| promise.keep(Ok(()))));
}

/// Unbinds an externally bound worker, optionally preserving uncommitted worktree edits for the next worker.
pub(super) fn unbind(host: &Host, call: calls::Unbind) -> Result<(), Error> {
    if !host.shared.job.mode.is_external() {
        return Err(Error::from(CallRefused::NotExternal));
    }
    let why = call.reason.map(|words| {
        let text = words.to_string();
        fair_base::WordsOf::<fair_lang::FindingCites, _>::new(
            fair_base::this_crate!(),
            fair_base::CitedText::from(&text),
        )
        .widen()
    });
    let worker_id = call.worker;
    let keep_edits = call.keep_edits;
    let has_reason = why.is_some();

    host.on_owner(move |owner, promise| {
        let Some(member) = owner.state.host.crew.get(&worker_id).cloned() else {
            promise.keep(Err(crate::Error::from(Unfound::Worker(worker_id))));
            return;
        };
        let who = member.who;
        match who {
            Who::Seat(seat) => unbind_seat(owner, worker_id, seat, keep_edits, why, promise),
            Who::Reader(_) => {
                detach_unbound(owner, &worker_id, who);
                if owner.state.carrying.slot().reading() {
                    let holder = TaskHolder::Reader;
                    let end = end_for_relaunch(owner, &worker_id, holder, None, why, has_reason);
                    owner.moved(|mover| mover.session_ended(TaskHolder::Reader, end));
                }
                owner.when_drained(Box::new(move |_| promise.keep(Ok(()))));
            }
            Who::Reviewer(review_id) => {
                detach_unbound(owner, &worker_id, who);
                let _ = owner.review_ended(review_id, None);
                owner.when_drained(Box::new(move |_| promise.keep(Ok(()))));
            }
            Who::Supervisor | Who::Serving => {
                owner.unstall(&worker_id);
                owner.worker_checks.retain(|_, worker| worker != &worker_id);
                owner.state.host.crew.remove(&worker_id);
                promise.keep(Ok(()));
            }
        }
    })
}

/// Ensures `Told::wakes` stays aligned with [`SlotNotice`].
const _: fn(&Told) -> bool = Told::wakes;
