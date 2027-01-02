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
    let now = shared.now();
    let job = &shared.job;
    let slot = now.carrying.slot();
    let head = job.head().unwrap_or(Head::Off);
    let open: Vec<EventId> = (now.events.open(Some(slot)))
        .map(|record| record.event().id())
        .collect();
    let asked = waiting_question(&now);
    let crew = (now.host.crew.iter())
        .filter_map(|(id, member)| {
            let Who::Seat(seat) = member.who else {
                return None;
            };
            let tile = slot.tile_held(TaskHolder::Seat(seat)).cloned();
            Some(CrewMember {
                session: id.clone(),
                tile,
                task: now.carrying.task_of(seat),
                worktree: job.worktree(member.who).map(|w| w.dir),
                usage: job.backend.usage(id),
            })
        })
        .collect();
    let findings = open_rows(job).counts();
    let checks = job.checks.running(Instant::now());
    let reviewer_status = |review: &fair_carry::ReviewRun| {
        Some(ReviewerStatus {
            id: now.host.crew.of(Who::Reviewer(review.id))?.0.clone(),
            tip: review.tip().clone(),
            started: review.started(),
        })
    };
    HostStatus {
        mode: job.mode,
        deliverables: job.engine.active().cloned(),
        slot: slot.status(&head),
        asked,
        reading: now.host.crew.reader().cloned(),
        crew,
        checks,
        open,
        layers: job.engine.runnable().clone(),
        unread: unread(job, &now),
        findings,
        reviewer: (now.carrying.slot().reviews().running()).and_then(reviewer_status),
    }
}

/// The open question event someone chose to wait on, if any.
fn waiting_question(now: &Published) -> Option<EventId> {
    (now.events.iter())
        .filter(|record| record.host_chooses() && record.event().fact().as_asked().is_some())
        .map(|record| record.event().id())
        .find(|id| {
            now.events.iter().any(|ruling| {
                ruling
                    .event()
                    .fact()
                    .as_ruled()
                    .is_some_and(|ruled| !ruled.by.is_supervisor() && ruled.made.waits_on(*id))
            })
        })
}

/// The commits past the tip up to HEAD that no reading took and the reader does not read, read from git as status asks; none off the job branch or before the first tip.
fn unread(job: &Job, now: &Published) -> Vec<OnLine> {
    let slot = now.carrying.slot();
    let tip = slot.reading_to().or(slot.tip());
    let Ok(head) = job.head() else {
        return Vec::new();
    };
    let (Some(tip), Some(head)) = (tip, head.commit()) else {
        return Vec::new();
    };
    if tip == head {
        return Vec::new();
    }
    let taken = slot.taken();
    (job.engine.unread(&job.repo, tip, head).ok())
        .map_or_else(Vec::new, |unlanded| unlanded.commits)
        .into_iter()
        .filter(|logged| !taken.contains(&logged.commit))
        .map(|logged| logged.commit)
        .collect()
}

/// The open rows of the rows file at HEAD; empty when it does not read.
pub(super) fn open_rows(job: &Job) -> Rows {
    let Ok(head) = job.repo.head() else {
        return Rows::default();
    };
    let Ok(at) = job.repo.at(&head) else {
        return Rows::default();
    };
    Rows::at(&at).map_or_else(|_| Rows::default(), |read| read.rows)
}

/// One page of the open rows at HEAD, from `from`, with those the engine read as outdated listed apart.
fn rows_page(job: &Job, now: &Published, from: usize) -> RowsPage {
    let outdated = now.carrying.slot().outdated();
    open_rows(job).page(from, ROWS_PAGE, &outdated)
}

/// What `show` gives for an event, a change, a worker or a page of the open rows.
pub(super) fn show(shared: &Shared, call: &calls::Show) -> Result<Details, Error> {
    let now = shared.now();
    match &call.id {
        ShowOf::Rows => Ok(Details::Rows(rows_page(&shared.job, &now, call.from))),
        ShowOf::Event(event) => {
            let slot = now.carrying.slot();
            (now.events.show(*event, slot)).ok_or(Error::from(Unfound::Event(*event)))
        }
        ShowOf::Change(change) => {
            let slot = now.carrying.slot();
            if let Some(details) = slot.change_details().filter(|d| d.id == *change) {
                let seated = (details.tasks.iter())
                    .filter_map(|task| {
                        let session = (slot.seats())
                            .find(|(seat, _)| now.carrying.task_of(*seat) == Some(task.id))
                            .and_then(|(seat, _)| now.host.crew.of_seat(seat).cloned())?;
                        Some((task.id, session))
                    })
                    .collect();
                let mut recovery = Vec::new();
                for task in &details.tasks {
                    if let Some(saved) = now
                        .carrying
                        .recovery(&shared.job.repo, task.id)
                        .map_err(crate::Error::from)?
                    {
                        recovery.push(saved);
                    }
                }
                return Ok(Details::Change {
                    recovery,
                    change: details,
                    seated,
                });
            }
            if let Some(landed) = (now.events.iter().rev()).find_map(|record| {
                record
                    .event()
                    .fact()
                    .landed_change()
                    .filter(|(id, _)| id == change)
                    .map(|(_, at)| at.clone())
            }) {
                return Ok(Details::Landed {
                    change: *change,
                    landed,
                });
            }
            Err(Error::from(Unfound::Change(*change)))
        }
        ShowOf::Worker(id) => {
            let unfound = || Error::from(Unfound::Worker(id.clone()));
            let member = now.host.crew.get(id).ok_or_else(unfound)?;
            let Who::Seat(seat) = member.who else {
                return Err(unfound());
            };
            let slot = now.carrying.slot();
            let tile = slot.tile_held(TaskHolder::Seat(seat)).ok_or_else(unfound)?;
            Ok(Details::Worker(CrewMember {
                session: id.clone(),
                tile: Some(tile.clone()),
                task: now.carrying.task_of(seat),
                worktree: shared.job.worktree(member.who).map(|w| w.dir),
                usage: shared.job.backend.usage(id),
            }))
        }
    }
}

/// A step reached the events up to `newest`, and takes what the job told `serving`, the holder of the serving seat's task, which reaches the serving session through one step.
fn stepped(host: &Host, serving: Option<&Worker>, newest: Option<EventId>) -> Vec<Told> {
    let serving = serving.map(|worker| worker.id().clone());
    let told = host.calls.ask(
        move |owner: &mut super::super::owner::Owner,
              promise: super::super::owner::Promise<Vec<Told>>| {
            let member = serving.and_then(|id| owner.state.host.crew.get_mut(&id));
            let told =
                member.map_or_else(Vec::new, |member| std::mem::take(&mut member.undelivered));
            if newest > owner.state.host.stepped {
                owner.state.host.stepped = newest;
            }
            promise.keep(told);
        },
    );
    told.unwrap_or_default()
}

/// What a session that does its host's tasks itself does next, once the work the step's look left due ran.
pub(super) fn step(host: &Host) -> Result<StepReply, Error> {
    if !host.shared.job.mode.serves_step() {
        return Err(Error::from(CallRefused::NotInSession(host.shared.job.mode)));
    }
    host.poke();
    host.calls.drained();
    let now = host.shared.now();
    let events: Vec<Event> = now.events.since(now.host.stepped);
    let open: Vec<EventId> = (now.events.open(Some(now.carrying.slot())))
        .map(|record| record.event().id())
        .collect();
    let worker = Worker::serving(&now.host.crew);
    let next = next_step(host, &now, worker.as_ref())?;
    // Each event, and each line told the serving seat's holder, reaches the serving session through one step.
    let told = stepped(host, worker.as_ref(), now.events.newest());
    Ok(StepReply {
        next,
        events,
        told,
        open,
    })
}

/// What the serving session does next as `now` holds the job, whose serving member is `worker`.
fn next_step(host: &Host, now: &Published, worker: Option<&Worker>) -> Result<NextStep, Error> {
    let slot = now.carrying.slot();
    let job = &host.shared.job;
    if slot.ended().is_none() {
        if slot.reading() && !slot.paused() {
            return Ok(NextStep::Task {
                task: None,
                workspace: job.root.to_path_buf(),
                brief: Box::new(super::statements::reading(job, &now.carrying)?),
            });
        }
        let held = worker.and_then(|worker| {
            let seat = worker.seat(&now.carrying).ok()?;
            Some((worker, seat, now.carrying.task_of(seat)?))
        });
        if let Some((worker, seat, task)) = held {
            let brief = super::statements::brief(host, worker, seat)?;
            return Ok(NextStep::Task {
                task: Some(task),
                workspace: worker.workspace(job),
                brief: Box::new(brief),
            });
        }
    }
    let head = job.head().unwrap_or(Head::Off);
    Ok(NextStep::Stands {
        stands: slot.stands(&head),
        asked: waiting_question(now),
    })
}
