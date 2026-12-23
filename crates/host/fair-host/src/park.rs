//! Parking a job when the session that served its host ends. The runtime
//! ends the session's tool server, and the host with it, before it reports
//! the session's end. The host saved its state as it moved, so the report
//! stops and removes the job's supervisor and reviewers and parks the job's
//! workers: it records the workers in the job's parked record, parks each
//! one between turns at once, and leaves each one in a turn to finish it.
//! That worker's turn end finds no host, and parks it then. The next host
//! for the job wakes the parked workers that hold a task. The job's record
//! says the end is done only once every step of it succeeded, so a job whose
//! step failed is tried again at the next end, and one already done is left
//! alone. A folder that is no checkout's root is left unwritten.

use std::path::{Path, PathBuf};

use fair_agent::{Backend, SessionId};
use fair_base::Digest;
use fair_os::Disk;
use fair_protocol::{HostMode, Hostless, HostlessTurn, JobSession, OnDisk};

use crate::Jobs;
use crate::host::Store;
use crate::state::{Runtime, RuntimeEntry};

/// Forgets the workers whose turns ended with no host, once a host starts.
pub(crate) fn forget_hostless(runtime: &Runtime) {
    let _ = Disk::remove_dir(&runtime.entry(RuntimeEntry::Hostless));
}

/// The file that notes worker `session` ended its turn while no host ran, named by a digest of its id, which may hold any character but a blank.
fn hostless_note(runtime: &Runtime, session: &SessionId) -> PathBuf {
    let digest = Digest::of(session.as_str().as_bytes());
    runtime
        .entry(RuntimeEntry::Hostless)
        .join(digest.to_string())
}

/// Stops and removes every non-parking session (supervisor, reviewers, readers) on record by session id, even in a turn. Returns the sessions that remain on record (parked workers plus any oversight session that failed to stop or remove) and whether any oversight record was dropped.
fn stop_oversight(
    backend: &dyn Backend,
    sessions: Vec<JobSession>,
    failed: &mut Vec<(SessionId, fair_base::SaidFailure<fair_lang::FindingCites>)>,
) -> (Vec<JobSession>, bool) {
    let mut kept = Vec::with_capacity(sessions.len());
    let mut changed = false;
    for record in sessions {
        if record.parks() {
            kept.push(record);
            continue;
        }
        let Some(id) = record.id() else {
            changed = true;
            continue;
        };
        if let Err(err) = backend.retire(id).and_then(|()| backend.remove(id)) {
            failed.push((id.clone(), fair_base::SaidFailure::of(&err)));
            kept.push(record);
        } else {
            changed = true;
        }
    }
    (kept, changed)
}

/// Parks each of `workers` not in a turn, and names each that fails in `failed`.
fn park_workers(
    runtime: &Runtime,
    backend: &dyn Backend,
    workers: &[SessionId],
    failed: &mut Vec<(SessionId, fair_base::SaidFailure<fair_lang::FindingCites>)>,
) -> Result<(), crate::Error> {
    for seen in backend.observe()? {
        // A blocked worker waits on a prompt no one will answer, and a hostless one's turn is over, so they park at once too.
        let now = seen.state.waiting() || Disk::exists(&hostless_note(runtime, &seen.id));
        if !now || !workers.contains(&seen.id) {
            continue;
        }
        if let Err(err) = backend.park(&seen.id) {
            failed.push((seen.id.clone(), fair_base::SaidFailure::of(&err)));
        }
    }
    Ok(())
}

/// A job no host serves parks with the runtime.
impl Hostless for Jobs {
    fn turn_ended(
        &self,
        root: &Path,
        session: &SessionId,
    ) -> Result<HostlessTurn, fair_protocol::Error> {
        if OnDisk.parked_worker(root, session) {
            let opening = self.opening()?;
            let main = crate::opening::open(root, &opening)?.main_checkout();
            let backend = self.runtime.backend(&main);
            backend.park(session).map_err(crate::Error::from)?;
            return Ok(HostlessTurn::Parked);
        }
        let runtime = Runtime::open(root);
        Disk::make_dir(&runtime.entry(RuntimeEntry::Hostless)).map_err(crate::Error::from)?;
        fair_os::WholeFile::mark(hostless_note(&runtime, session).as_path())
            .map_err(crate::Error::from)?;
        Ok(HostlessTurn::Noted)
    }

    fn session_ended(&self, jobs: &[fair_base::Resolved]) -> Result<(), fair_protocol::Error> {
        let opening = self.opening()?;
        let mut failed = Vec::new();
        let mut first_err: Option<fair_protocol::Error> = None;
        for root in jobs {
            let sessions = OnDisk.sessions(root);
            if OnDisk.already_parked(root, &sessions) {
                continue;
            }
            let workers = JobSession::workers(&sessions);
            // A job whose claim a live host holds was not served by the session that ended.
            let claim = match OnDisk.claim_checkout(root) {
                Ok(Some(claim)) => claim,
                Ok(None) => continue,
                Err(err) => {
                    first_err.get_or_insert(err);
                    continue;
                }
            };
            let runtime = Runtime::open(root);
            if matches!(
                Store::saved_mode(&runtime),
                Some(HostMode::External | HostMode::InSession)
            ) {
                // External and in-session hosts do not launch backend workers to park.
                if let Ok(repo) = crate::opening::open(root, &opening)
                    && let Err(err) = fair_run::Checks::remove_pool(&repo)
                {
                    first_err.get_or_insert_with(|| crate::Error::from(err).into());
                }
                continue;
            }
            if let Err(err) = OnDisk.park(&claim, &workers) {
                first_err.get_or_insert(err);
                continue;
            }
            let repo = match crate::opening::open(root, &opening) {
                Ok(repo) => repo,
                Err(err) => {
                    first_err.get_or_insert_with(|| err.into());
                    continue;
                }
            };
            let mut job_failed = Vec::new();
            let mut job_err: Option<fair_protocol::Error> = None;
            if let Err(err) = fair_run::Checks::remove_pool(&repo) {
                job_err.get_or_insert_with(|| crate::Error::from(err).into());
            }
            let main = repo.main_checkout();
            let backend = self.runtime.backend(&main);
            let (kept, oversight_changed) =
                stop_oversight(backend.as_ref(), sessions, &mut job_failed);
            if oversight_changed && let Err(err) = OnDisk.record(&claim, &kept) {
                job_err.get_or_insert(err);
            }
            if !workers.is_empty() {
                let runtime = Runtime::open(root);
                if let Err(err) =
                    park_workers(&runtime, backend.as_ref(), &workers, &mut job_failed)
                {
                    job_err.get_or_insert_with(|| err.into());
                }
            }
            // The job is left parking until every step succeeded, so the next end tries the rest again.
            if job_err.is_none() && job_failed.is_empty() {
                job_err = OnDisk.finish_park(&claim, &workers).err();
            }
            failed.append(&mut job_failed);
            if let Some(err) = job_err {
                first_err.get_or_insert(err);
            }
        }
        if !failed.is_empty() {
            return Err(fair_protocol::Error::Unparked(failed));
        }
        if let Some(err) = first_err {
            return Err(err);
        }
        Ok(())
    }
}
