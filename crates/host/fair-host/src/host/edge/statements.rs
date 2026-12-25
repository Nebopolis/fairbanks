//! What a worker or a person states, as the engine takes it: each owner's
//! value arrives read by its owner's parse, each commit a worker names is
//! read on its line by the repository, and a worker's workspace is read off
//! the owner on its seat's lane; and the worker calls that read the
//! workspace.

use std::sync::Arc;
use std::time::Instant;

use fair_base::{KeptFolder, RepoEntry, Speaker};
use fair_carry::{CheckedFor, Handed, Rerun, SeatId, TaskHolder};
use fair_os::Disk;
use fair_project::{Diff, Given, NamedLine, OnLine, ReadCommit, Submitted};
use fair_protocol::events::Told;
use fair_protocol::views::{Brief, BriefQuestion, CheckReply, TaskBrief};
use fair_protocol::{CallRefused, Caller, Error, Returns, Unfound, calls, statements};
use fair_run::{CheckOn, Hear};

use super::super::lanes::{Lane, SlowKind};
use super::super::owner::Owner;
use super::super::{Host, Job};
use super::Worker;
use crate::events::asked_on_task_of;

/// A run `by` asked, as the engine plans it: a row's suggested edit, or the layers and paths it names, at a revision's design when it names one.
pub(super) fn rerun(job: &Job, by: Speaker, run: statements::ScopedRun) -> Result<Rerun, Error> {
    let base = match &run.at {
        Some(rev) => {
            let code = job.repo.code_at(rev).map_err(crate::Error::from)?;
            Some(job.repo.read_of(&code).map_err(crate::Error::from)?)
        }
        None => None,
    };
    match run.scope {
        statements::RunScope::Apply { row } => {
            let head = job.repo.head().map_err(crate::Error::from)?;
            let tip = job.repo.at(&head).map_err(crate::Error::from)?;
            let rows = fair_carry::Rows::at(&tip)
                .map_err(|err| crate::Error::from(fair_carry::CarryError::from(err)))?;
            let open =
                (rows.rows.get(&row)).ok_or_else(|| Error::from(Unfound::Row(row.clone())))?;
            job.engine
                .applying(open)
                .ok_or_else(|| Error::from(CallRefused::NoLayerApplies(row)))
        }
        statements::RunScope::Units(units) => Ok(Rerun::asked(
            by,
            units.layers().to_vec(),
            units.paths().to_vec(),
            base,
            run.note,
            run.model,
        )),
    }
}

/// A reading as the engine takes it: each commit it names read on its line by the repository.
pub(super) fn given(job: &Job, given: &Given<NamedLine>) -> Result<Given<OnLine>, Error> {
    given.try_map_commits(|named| Ok(job.repo.read_line(named).map_err(crate::Error::from)?))
}

/// An override's commit, read by the repository's resolve of the revision a person wrote, and its reading.
pub(super) fn override_of(
    job: &Job,
    call: &calls::Override,
) -> Result<(Option<OnLine>, Given<OnLine>), Error> {
    let commit = match &call.commit {
        Some(rev) => Some(job.repo.resolve(rev).map_err(crate::Error::from)?),
        None => None,
    };
    Ok((commit, given(job, &call.reading)?))
}

/// The brief of the reading of `job`'s edit as `carrying` holds it now, which the session that stands for the reading, or the serving session, reads.
pub(super) fn reading(job: &Job, carrying: &fair_carry::Carrying) -> Result<Brief, Error> {
    let start = (carrying.reader_start(&job.engine, &job.repo)).map_err(crate::Error::from)?;
    Ok(Brief::Task(TaskBrief {
        workspace: None,
        returns: Returns::Read,
        task: start.brief().clone(),
        reset: false,
        kept: false,
        design: false,
        questions: Vec::new(),
    }))
}

/// The task's brief for the session `worker`, on `seat`: its worktree is reset to the task's input at the task's first brief, off the owner on its seat's lane, unless its launch reset it to that task; then the brief is read from the state as it stands, and says whether it reset the workspace.
pub(super) fn brief(host: &Host, worker: &Worker, seat: SeatId) -> Result<Brief, Error> {
    let job = &host.shared.job;
    let id = worker.id().clone();
    let workspace = worker.workspace(job);
    let worker = worker.clone();
    let (reset, kept, design) = host.on_owner(move |owner, promise| {
        let start = owner.state.carrying.task_start(seat);
        let task = start.as_ref().and_then(|start| owner.task_ref(start.task));
        let (Some(start), Some(task), Some(member)) =
            (start, task, owner.state.host.crew.get_mut(&id))
        else {
            promise.keep(Err(crate::Error::from(CallRefused::Unheld)));
            return;
        };
        member.briefed = Some(task);
        member.seated = true;
        member.reads_brief();
        let kept = start.kept;
        // The same value the design call's refusal reads.
        let design = start.design.is_some();
        if member.reset_to == Some(task) && member.reset_input.as_ref() == Some(&start.input) {
            promise.keep(Ok((false, kept, design)));
            return;
        }
        member.reset_to = Some(task);
        member.reset_input = Some(start.input.clone());
        let job = Arc::clone(&owner.job);
        owner.lane(Lane::Seat(seat), None, move || {
            let reset = worker.reset(&job, &start.input);
            Box::new(move |owner: &mut Owner| {
                if reset.is_err()
                    && let Some(member) = owner.state.host.crew.get_mut(&id)
                {
                    member.reset_to = None;
                    member.reset_input = None;
                }
                promise.keep(reset.map(|()| (true, kept, design)));
            })
        });
    })?;
    let now = host.shared.now();
    let task = now
        .carrying
        .task_of(seat)
        .ok_or(Error::from(CallRefused::Unheld))?;
    let rendered = now
        .carrying
        .brief(&job.engine, &job.repo, task)
        .map_err(crate::Error::from)?;
    let tile = (now.carrying.slot().tile_held(TaskHolder::Seat(seat))).cloned();
    // A question logged without its task is read by its tile, since another task of the tile was accepted.
    let since = (now.events.iter().enumerate().rev())
        .find_map(|(idx, record)| match record.event().fact() {
            fair_protocol::events::Fact::Engine(fair_carry::Said::Accepted(accepted_id))
                if *accepted_id != task
                    && now.carrying.slot().tile_of(*accepted_id) == tile.as_ref() =>
            {
                Some(idx + 1)
            }
            _ => None,
        })
        .unwrap_or(0);
    let questions = (now.events.iter().enumerate())
        .filter_map(|(idx, record)| {
            let question = record.event().fact().as_asked()?;
            let of_task = match question.asker {
                Some(_) => asked_on_task_of(question, &now.carrying, seat),
                None => idx >= since && tile.as_ref() == Some(&question.tile),
            };
            if !of_task {
                return None;
            }
            let id = record.event().id();
            let answer = (now.events.iter().skip(idx).rev()).find_map(|ruling| {
                ruling
                    .event()
                    .fact()
                    .as_ruled()
                    .and_then(|ruled| ruled.made.answer_to(id))
                    .cloned()
            });
            let waits = question.asker.is_some() && record.host_chooses();
            (answer.is_some() || waits).then(|| BriefQuestion {
                id,
                question: question.question.clone(),
                answer,
            })
        })
        .collect();
    Ok(Brief::Task(TaskBrief {
        workspace: Some(workspace),
        returns: Returns::Result,
        task: rendered,
        reset,
        kept,
        design,
        questions,
    }))
}

/// The assignment and draft a workspace operation read before leaving the owner.
struct Assignment {
    task: crate::ids::TaskRef,
    seat: SeatId,
    input: ReadCommit,
    draft: fair_project::StatedTies,
}

impl Assignment {
    fn read(owner: &Owner, worker: &Worker, seat: SeatId) -> Result<Self, CallRefused> {
        if worker.seat(&owner.state.carrying).ok() != Some(seat) {
            return Err(CallRefused::Unheld);
        }
        let start = owner
            .state
            .carrying
            .task_start(seat)
            .ok_or(CallRefused::Unheld)?;
        let task = owner.task_ref(start.task).ok_or(CallRefused::Unheld)?;
        if owner
            .state
            .host
            .crew
            .get(worker.id())
            .is_none_or(|member| member.briefed != Some(task))
        {
            return Err(CallRefused::NotBriefed);
        }
        let draft = owner
            .state
            .carrying
            .draft(start.task)
            .ok_or(CallRefused::Unheld)?
            .clone();
        Ok(Self {
            task,
            seat,
            input: start.input,
            draft,
        })
    }

    fn current(&self, owner: &Owner, worker: &Worker) -> Result<(), CallRefused> {
        let now = Self::read(owner, worker, self.seat)?;
        if self.task != now.task || self.input != now.input {
            return Err(CallRefused::Unheld);
        }
        if self.draft != now.draft {
            return Err(CallRefused::InvalidDraft(
                "The draft changed during this call. Inspect ties and retry.".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Inspect the seat's checkout without holding the owner while reading code.
pub(super) fn ties(
    host: &Host,
    worker: Worker,
    seat: SeatId,
    call: calls::Ties,
) -> Result<String, Error> {
    host.on_owner(move |owner, promise| {
        let assignment = match Assignment::read(owner, &worker, seat) {
            Ok(assignment) => assignment,
            Err(why) => {
                promise.keep(Err(crate::Error::from(why)));
                return;
            }
        };
        let task = assignment.task.task;
        let job = Arc::clone(&owner.job);
        let carrying = owner.state.carrying.clone();
        owner.lane(Lane::Seat(seat), None, move || {
            let result = worker.checkout(&job).and_then(|tree| {
                Ok(carrying.preview_ties(&job.engine, &job.repo, task, tree.dir(), call)?)
            });
            Box::new(move |owner: &mut Owner| {
                if let Err(why) = assignment.current(owner, &worker) {
                    promise.keep(Err(crate::Error::from(why)));
                    return;
                }
                promise.keep(result.and_then(|preview| {
                    use fair_carry::toolbox::Preview;
                    match preview {
                        Preview::Refused(why) => {
                            Err(crate::Error::from(CallRefused::InvalidDraft(why)))
                        }
                        Preview::Unchanged(report) => Ok(report),
                        Preview::Blocked(next, why) => {
                            owner.moved(|mover| mover.stage_ties(task, next));
                            Err(crate::Error::from(CallRefused::InvalidDraft(why)))
                        }
                        Preview::Save(next, report) => {
                            owner.moved(|mover| mover.stage_ties(task, next));
                            Ok(report)
                        }
                    }
                }));
            })
        });
    })
}

/// A worker hands its workspace back: its files are read off the owner on its seat's lane, then the engine takes them; the call replies once the engine took the hand-back, and the verdict reaches the worker on its feed.
pub(super) fn submit(
    host: &Host,
    worker: Worker,
    seat: SeatId,
    call: calls::Submit,
) -> Result<fair_carry::HandBack, Error> {
    host.on_owner(move |owner, promise| {
        let assignment = match Assignment::read(owner, &worker, seat) {
            Ok(assignment) => assignment,
            Err(why) => {
                promise.keep(Err(crate::Error::from(why)));
                return;
            }
        };
        let task = assignment.task.task;
        let submitted = Submitted {
            summary: call.summary,
            departures: call.departures,
            ties: assignment.draft.clone(),
        };
        let id = worker.id().clone();
        let job = Arc::clone(&owner.job);
        let carrying = owner.state.carrying.clone();
        owner.lane(Lane::Seat(seat), Some(SlowKind::HandIn), move || {
            let handed = handed(&job, &carrying, &worker, task, &assignment.input, submitted);
            Box::new(move |owner: &mut Owner| {
                if let Err(why) = assignment.current(owner, &worker) {
                    promise.keep(Err(crate::Error::from(why)));
                    return;
                }
                let handed = match handed {
                    Ok(Some(handed)) => handed,
                    Ok(None) => {
                        promise.keep(Err(crate::Error::from(CallRefused::InvalidDraft(
                            "The host restored changes to protected files. Use the ties tool for design/meta/ties.tsv and the finding tool for .fair/findings. Leave generated tests and their inventory unchanged.".to_owned()
                        ))));
                        return;
                    }
                    Err(err) => {
                        owner.stall(&id, fair_protocol::events::Stall::Unreadable, true);
                        promise.keep(Err(err));
                        return;
                    }
                };
                let moved = owner.tried_with(|mover| mover.handed(task, handed));
                if moved.is_ok()
                    && let Some(member) = owner.state.host.crew.get_mut(&id)
                {
                    member.returned();
                }
                promise.keep(moved.map_err(|refused| super::refusal(&refused)));
            })
        });
    })
}

/// Normalizes modified worker files inside `grant` (excluding the copies the host keeps) before a check or
/// hand-back snapshot:
/// - Formats `.rs` files in-place with `rustfmt` so workers without shell formatting access do not
///   stall on formatting gates before seeing compile, clippy, or test diagnostics.
/// - Sets executable bits on `#!` scripts written via file tools so verification adapters run and
///   land with mode `0755` without requiring a shell `chmod +x`.
fn prepare_worker_files(
    job: &Job,
    dir: &std::path::Path,
    input: &ReadCommit,
    grant: &[RepoEntry],
) -> Result<Diff, crate::Error> {
    let worktree = job.repo.worktree(dir)?;
    let local = job.repo.local_files()?;
    let standing = worktree.standing(&local)?;
    let input_at = job.repo.at(input)?;
    let mut originals = Diff::new();
    for (path, file) in standing.since(&input_at)? {
        if KeptFolder::Shared.dir().holds(&path).is_some()
            || !grant.iter().any(|output| output.covers(&path))
        {
            continue;
        }
        let abs = dir.join(path.as_str());
        if !Disk::is_file(&abs) {
            continue;
        }
        if path.extension() == Some("rs") {
            originals.insert(path, file);
        } else {
            let _ = Disk::mark_shebang_executable(&abs);
        }
    }
    for path in originals.keys() {
        Disk::format_rust_file(dir, &dir.join(path.as_str()));
    }
    Ok(originals)
}

/// The workspace of `worker` as it handed it back over the task's `input`.
/// An edit to host-owned files is reverted immediately and returns none, without consuming a hand-back.
/// Other paths outside the task's write grant are restored to `input` in the worker's worktree
/// while still reporting the full diff so the engine's judge sends back the out-of-grant refusal.
fn handed(
    job: &Job,
    carrying: &fair_carry::Carrying,
    worker: &Worker,
    task: fair_carry::TaskId,
    input: &ReadCommit,
    submitted: Submitted,
) -> Result<Option<Handed>, crate::Error> {
    let worktree = worker.checkout(job)?;
    let grant = carrying.task_grant(&job.engine, &job.repo, task);
    let mut originals = match grant.as_deref() {
        Some(grant) => prepare_worker_files(job, worktree.dir(), input, grant)?,
        None => Diff::new(),
    };
    let local = job.repo.local_files()?;
    let standing = worktree.standing(&local)?;
    let input_at = job.repo.at(input)?;
    let diff = standing.since(&input_at)?;
    originals.retain(|path, file| diff.get(path).is_some_and(|after| after != file));
    let table = fair_base::RepoPath::from(&fair_base::DesignFile::Ties);
    let protected: Vec<_> = [table, fair_carry::Rows::path()]
        .into_iter()
        .filter(|path| diff.contains_key(path))
        .collect();
    if !protected.is_empty() {
        input_at.restore_paths(worktree.dir(), &protected)?;
        return Ok(None);
    }
    let on = CheckOn::worker(&job.repo, worktree.dir(), &local, input)?;
    let kept = carrying.handed_edits(&job.engine, &job.repo, task, (input, &standing), &diff)?;
    if let Some(grant) = grant {
        let outside: Vec<fair_base::RepoPath> = diff
            .keys()
            .filter(|path| !grant.iter().any(|output| output.covers(path)))
            .cloned()
            .collect();
        if !outside.is_empty() {
            let _ = input_at.restore_paths(worktree.dir(), &outside);
        }
    }
    Ok(Some(Handed {
        on,
        diff,
        originals,
        kept,
        submitted,
    }))
}

/// Resolves a worker or standing `check` call into a runnable [`fair_run::CheckAsk`], projecting
/// skeleton copies for compile-only stages and resolving worker shorthands (`compile`, `test`,
/// `doc`, `verify`, `cargo_dep_*`).
pub(super) fn resolve_check_ask(
    host: &Host,
    job: &Job,
    dir: &std::path::Path,
    task: Option<fair_carry::TaskId>,
    input: Option<&ReadCommit>,
    call: calls::Check,
) -> Result<fair_run::CheckAsk, Error> {
    let local = job.repo.local_files().map_err(crate::Error::from)?;
    if let (Some(task), Some(input)) = (task, input) {
        let carrying = host.shared.now().carrying.clone();
        let plan = carrying
            .worker_check_plan(&job.engine, &job.repo, task, dir, &local, input)
            .map_err(crate::Error::from)?;
        return Ok(plan
            .on
            .ask_for_worker(call, &plan.context)
            .map_err(crate::Error::from)?);
    }
    let on = match input {
        Some(input) => CheckOn::worker(&job.repo, dir, &local, input),
        None => CheckOn::standing(&job.repo, dir, &local),
    }
    .map_err(crate::Error::from)?;
    Ok(on.ask(call).map_err(crate::Error::from)?)
}

/// A worker runs a check on its workspace, or a caller with no worker seat on the job's checkout. Its result goes to the worker's task as evidence. A background worker's call waits the job's check wait for the run to end, answers `Queued` past it, and then its end reaches the worker's feed, once for a worker that asked again meanwhile; a caller with no feed (a person, the serving session, or an external worker) is answered when the run ends, or once when it comes to stand still, and then the run goes on. The call holds no lock while it waits.
pub(super) fn check(host: &Host, caller: &Caller, call: calls::Check) -> Result<CheckReply, Error> {
    let job = &host.shared.job;
    let known = host.member_of(caller);
    let (dir, input, worker, grant) = {
        let now = host.shared.now();
        let carrying = &now.carrying;
        let worker =
            (known.worker().ok()).and_then(|worker| Some((worker.seat(carrying).ok()?, worker)));
        match worker {
            Some((seat, worker)) => match carrying.task_of(seat) {
                Some(task) => (
                    worker.workspace(job),
                    carrying.task_start(seat).map(|start| start.input),
                    Some((worker.id().clone(), task)),
                    carrying.task_grant(&job.engine, &job.repo, task),
                ),
                None => return Err(Error::from(CallRefused::CheckUnheld)),
            },
            None => (job.root.to_path_buf(), None, None, None),
        }
    };
    if let (Some(input), Some(grant)) = (&input, grant.as_deref()) {
        prepare_worker_files(job, &dir, input, grant)?;
    }
    let held = worker.is_none() || job.mode.serves_step() || job.mode.is_external();
    let ask = resolve_check_ask(
        host,
        job,
        &dir,
        worker.as_ref().map(|(_, t)| *t),
        input.as_ref(),
        call,
    )?;
    // The caller's own session waits on the run, on its feed or on the call, so no observe pass reads it as hung meanwhile.
    let session = known.session();
    let number = host
        .calls
        .ask({
            let lost = ask.lost();
            |owner: &mut Owner, promise| promise.keep(owner.next_run(session, lost))
        })
        .ok_or_else(super::super::owner::stopped)?;
    // The call takes the result while it waits; once a background worker's call answered `Queued`, the worker's feed takes it.
    let (waits, ends) = crossbeam_channel::bounded(1);
    let waiting = Arc::new(std::sync::Mutex::new(Some(waits)));
    let heard = Arc::clone(&waiting);
    let to = host.calls.sender();
    let hear = Hear::new(move |result: fair_run::CheckResult| {
        let mut waits = heard
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let replied = waits.is_some();
        let told = (worker.is_some() && !replied).then(|| {
            // A line no feed takes is saved with the crew, so it keeps kilobytes.
            Told::CheckEnded(CheckReply::Ran {
                run: Some(number),
                result: result.clone().cut(),
            })
        });
        // The owner hears the end before the call does, so the worker's next call finds the run ended and its evidence kept.
        if let Some(to) = to {
            let result = result.clone();
            let _ = to.send(Box::new(move |owner: &mut Owner| {
                let is_asked_again = owner.worker_check_ended(number);
                if let Some((worker, task)) = worker {
                    owner.moved(|mover| mover.checked(CheckedFor::task(task), result));
                    if let Some(told) = told.filter(|_| !is_asked_again) {
                        owner.say_to(&worker, told);
                    }
                }
            }));
        }
        if let Some(waits) = waits.take() {
            let _ = waits.send(result);
        }
    });
    job.checks.start(&ask, number, hear);
    let ran = |result| CheckReply::Ran {
        run: Some(number),
        result,
    };
    if !held {
        if let Ok(result) = ends.recv_timeout(job.check_wait) {
            return Ok(ran(result));
        }
        // A run no longer in flight is being heard, so the call takes its result below.
        if let Some(status) = job.checks.status_of(number, Instant::now()) {
            let ended = left(&waiting, &ends);
            return Ok(ended.map_or(CheckReply::Queued(status), ran));
        }
    }
    let stands = || job.checks.stands(number).map(crate::Error::from);
    (result_of(stands, &waiting, &ends).map(ran)).map_err(Error::from)
}

/// Leaves the run's result to the session's feed, since the call that waited in `waiting` waits no longer; the result, when it came on `ends` before that.
fn left<R>(
    waiting: &std::sync::Mutex<Option<crossbeam_channel::Sender<R>>>,
    ends: &crossbeam_channel::Receiver<R>,
) -> Option<R> {
    *(waiting.lock()).unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    ends.try_recv().ok()
}

/// How long a call that waits on a check waits between looks at whether the check stands still.
const STANDS_LOOK: std::time::Duration = std::time::Duration::from_secs(1);

/// What a run gives on `ends`, for a caller that waits on it in `waiting`. Such a caller hears no event meanwhile, so its call ends with the reason once the run comes to stand still, as `stands` tells, and leaves the result to the feed; one that asks again after that waits on for the run. A result that comes while the call gives up is still its answer.
fn result_of<R>(
    stands: impl Fn() -> Option<crate::Error>,
    waiting: &std::sync::Mutex<Option<crossbeam_channel::Sender<R>>>,
    ends: &crossbeam_channel::Receiver<R>,
) -> Result<R, crate::Error> {
    use crossbeam_channel::RecvTimeoutError;

    let mut heard = stands().is_some();
    loop {
        match ends.recv_timeout(STANDS_LOOK) {
            Ok(result) => return Ok(result),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(crate::Error::from(fair_protocol::Halted::Unended));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        match stands() {
            Some(why) if !heard => return left(waiting, ends).ok_or(why),
            stands => heard = stands.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::{Arc, Mutex};

    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};

    use super::result_of;

    #[test]
    fn a_result_that_comes_while_the_call_gives_up_is_its_answer() {
        let (waits, ends) = crossbeam_channel::bounded(1);
        let waiting = Arc::new(Mutex::new(Some(waits)));
        let heard = Arc::clone(&waiting);
        // The run ends once the call found it standing still and before the call left, so the feed owes nothing.
        let hear = Cell::new(Some(move || {
            let waits = heard.lock().unwrap().take();
            waits.unwrap().send("passed").unwrap();
        }));
        let looked = Cell::new(false);
        let stands = || {
            looked.replace(true).then(|| {
                hear.take().unwrap()();
                crate::Error::from(fair_protocol::Halted::Unended)
            })
        };
        assert_eq!(result_of(stands, &waiting, &ends).ok(), Some("passed"));
    }

    #[test]
    fn format_rust_file_in_place_does_not_rewrite_child_modules() {
        let scratch = fair_os::Scratch::new().unwrap();
        let lib = scratch.path().join("lib.rs");
        let child = scratch.path().join("child.rs");
        let dirty_child = "pub fn   untouched(  )   {}\n";
        lib.write_whole(&Whole("mod child;\npub fn  f( ) {}\n".to_owned()))
            .unwrap();
        child.write_whole(&Whole(dirty_child.to_owned())).unwrap();

        Disk::format_rust_file(scratch.path(), &lib);

        let lib_after = Disk::read::<Whole>(&lib)
            .unwrap()
            .present()
            .unwrap()
            .unwrap();
        let child_after = Disk::read::<Whole>(&child)
            .unwrap()
            .present()
            .unwrap()
            .unwrap();
        assert_eq!(lib_after.0, "mod child;\npub fn f() {}\n");
        assert_eq!(child_after.0, dirty_child);
    }
}
