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

use super::super::lanes::Lane;
use super::super::owner::Owner;
use super::super::{Host, Job};
use super::Worker;
use crate::events::asked_on_task_of;

/// A run `by` asked, as the engine plans it: a row's suggested edit, or the layers and paths it names, at a revision's design when it names one.
pub(super) fn rerun(job: &Job, by: Speaker, run: statements::ScopedRun) -> Result<Rerun, Error> {
    todo!()
}

/// A reading as the engine takes it: each commit it names read on its line by the repository.
pub(super) fn given(job: &Job, given: &Given<NamedLine>) -> Result<Given<OnLine>, Error> {
    todo!()
}

/// An override's commit, read by the repository's resolve of the revision a person wrote, and its reading.
pub(super) fn override_of(
    job: &Job,
    call: &calls::Override,
) -> Result<(Option<OnLine>, Given<OnLine>), Error> {
    todo!()
}

/// The brief of the reading of `job`'s edit as `carrying` holds it now, which the session that stands for the reading, or the serving session, reads.
pub(super) fn reading(job: &Job, carrying: &fair_carry::Carrying) -> Result<Brief, Error> {
    todo!()
}

/// The task's brief for the session `worker`, on `seat`: its worktree is reset to the task's input at the task's first brief, off the owner on its seat's lane, unless its launch reset it to that task; then the brief is read from the state as it stands, and says whether it reset the workspace.
pub(super) fn brief(host: &Host, worker: &Worker, seat: SeatId) -> Result<Brief, Error> {
    todo!()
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
        todo!()
    }

    fn current(&self, owner: &Owner, worker: &Worker) -> Result<(), CallRefused> {
        todo!()
    }
}

/// Inspect the seat's checkout without holding the owner while reading code.
pub(super) fn ties(
    host: &Host,
    worker: Worker,
    seat: SeatId,
    call: calls::Ties,
) -> Result<String, Error> {
    todo!()
}

/// A worker hands its workspace back: its files are read off the owner on its seat's lane, then the engine takes them; the call replies once the engine took the hand-back, and the verdict reaches the worker on its feed.
pub(super) fn submit(
    host: &Host,
    worker: Worker,
    seat: SeatId,
    call: calls::Submit,
) -> Result<fair_carry::HandBack, Error> {
    todo!()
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
    todo!()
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
    todo!()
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
    todo!()
}

/// A worker runs a check on its workspace, or a caller with no worker seat on the job's checkout. Its result goes to the worker's task as evidence. A background worker's call waits the job's check wait for the run to end, answers `Queued` past it, and then its end reaches the worker's feed, once for a worker that asked again meanwhile; a caller with no feed (a person, the serving session, or an external worker) is answered when the run ends, or once when it comes to stand still, and then the run goes on. The call holds no lock while it waits.
pub(super) fn check(host: &Host, caller: &Caller, call: calls::Check) -> Result<CheckReply, Error> {
    todo!()
}

/// Leaves the run's result to the session's feed, since the call that waited in `waiting` waits no longer; the result, when it came on `ends` before that.
fn left<R>(
    waiting: &std::sync::Mutex<Option<crossbeam_channel::Sender<R>>>,
    ends: &crossbeam_channel::Receiver<R>,
) -> Option<R> {
    todo!()
}

/// How long a call that waits on a check waits between looks at whether the check stands still.
const STANDS_LOOK: std::time::Duration = std::time::Duration::from_secs(1);

/// What a run gives on `ends`, for a caller that waits on it in `waiting`. Such a caller hears no event meanwhile, so its call ends with the reason once the run comes to stand still, as `stands` tells, and leaves the result to the feed; one that asks again after that waits on for the run. A result that comes while the call gives up is still its answer.
fn result_of<R>(
    stands: impl Fn() -> Option<crate::Error>,
    waiting: &std::sync::Mutex<Option<crossbeam_channel::Sender<R>>>,
    ends: &crossbeam_channel::Receiver<R>,
) -> Result<R, crate::Error> {
    todo!()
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
        todo!()
    }

    #[test]
    fn format_rust_file_in_place_does_not_rewrite_child_modules() {
        todo!()
    }
}
