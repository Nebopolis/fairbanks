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
    todo!()
}

/// The file that notes worker `session` ended its turn while no host ran, named by a digest of its id, which may hold any character but a blank.
fn hostless_note(runtime: &Runtime, session: &SessionId) -> PathBuf {
    todo!()
}

/// Stops and removes every non-parking session (supervisor, reviewers, readers) on record by session id, even in a turn. Returns the sessions that remain on record (parked workers plus any oversight session that failed to stop or remove) and whether any oversight record was dropped.
fn stop_oversight(
    backend: &dyn Backend,
    sessions: Vec<JobSession>,
    failed: &mut Vec<(SessionId, fair_base::SaidFailure<fair_lang::FindingCites>)>,
) -> (Vec<JobSession>, bool) {
    todo!()
}

/// Parks each of `workers` not in a turn, and names each that fails in `failed`.
fn park_workers(
    runtime: &Runtime,
    backend: &dyn Backend,
    workers: &[SessionId],
    failed: &mut Vec<(SessionId, fair_base::SaidFailure<fair_lang::FindingCites>)>,
) -> Result<(), crate::Error> {
    todo!()
}

/// A job no host serves parks with the runtime.
impl Hostless for Jobs {
    fn turn_ended(
        &self,
        root: &Path,
        session: &SessionId,
    ) -> Result<HostlessTurn, fair_protocol::Error> {
        todo!()
    }

    fn session_ended(&self, jobs: &[fair_base::Resolved]) -> Result<(), fair_protocol::Error> {
        todo!()
    }
}
