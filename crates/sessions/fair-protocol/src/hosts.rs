//! The host side of the machine as the plugin reaches it in process:
//! starting a job's host, and the parks a job no host serves takes. The host
//! implements it and the binary hands it to the plugin, so the plugin starts
//! and parks jobs without naming the host.

use std::sync::Arc;

use fair_agent::SessionId;

use crate::{Active, Error, EventId, HostLock, HostMode, HostSocket, Service};

/// What a start asks of a host, each as the job last had it where none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartAsk {
    /// How it runs its tasks.
    pub mode: Option<HostMode>,
    /// The deliverables it works on: with none, those the job has, or all where it has none.
    pub deliverables: Option<Active>,
}

/// Starting a job's host in this process.
pub trait Hosts: Send + Sync {
    /// Starts the host of the checkout whose claim `lock` holds, as `ask` says, each part it leaves out as the job last had it, paused when `paused`. It serves the host on the lock's socket and reads the newest event the host holds, and only then lets it cut its first change, so a feed that starts after that event misses none of the cut's. On an error the lock drops, which gives up its claim.
    ///
    /// # Errors
    /// When the checkout is no job a host can run, the job ran in the other mode or on other deliverables, a word names no deliverable, or a setting is not valid.
    fn start(&self, lock: HostLock, ask: StartAsk, paused: bool) -> Result<StartedHost, Error>;

    /// Runs `call` on the design of the project that holds `dir` below `root`, the top of its checkout, which the host of that checkout does not read; `None` where `dir` lies in no project below the top.
    ///
    /// # Errors
    /// When `call` asks a declared check, which only the top has, or the project does not read.
    fn check_below(
        &self,
        root: &std::path::Path,
        dir: &std::path::Path,
        call: &crate::calls::Check,
    ) -> Result<Option<crate::views::CheckReply>, Error>;
}

/// A host [`Hosts::start`] started and serves.
pub struct StartedHost {
    /// The host.
    pub service: Arc<dyn Service>,
    /// The mode it runs in.
    pub mode: HostMode,
    /// The deliverables it works on, all where none.
    pub deliverables: Option<Active>,
    /// The socket that serves it, which gives up the claim when it drops.
    pub socket: HostSocket,
    /// The newest event the host held before its first cut, none when it held none.
    pub after: Option<EventId>,
}

/// What became of a worker whose turn ended while no host answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostlessTurn {
    /// Its job is parked with it, so it parked too.
    Parked,
    /// Its job is not parked, so the session that parks the job parks it at once.
    Noted,
}

/// A job where no host answers: the parks a runtime's hooks ask for.
pub trait Hostless: Send + Sync {
    /// The session `session` of the job at `root`, which the job launched, ended its turn while no host answered.
    ///
    /// # Errors
    /// When the runtime refuses the park, or the note cannot be written.
    fn turn_ended(
        &self,
        root: &std::path::Path,
        session: &SessionId,
    ) -> Result<HostlessTurn, Error>;
    /// A session that served the hosts of some of `jobs` ended, and none took its place: parks the workers of each of those jobs whose claim no live host holds. A job whose end is done, as its record says once every step succeeded, with its current workers is left alone, one whose step failed is tried again, and a folder that is no checkout's root is left unwritten.
    ///
    /// # Errors
    /// When a folder is no checkout's root, a job's repository does not open, its workers cannot be recorded, its check pool or an oversight session cannot be removed, or a worker cannot be observed or parked.
    fn session_ended(&self, jobs: &[fair_base::Resolved]) -> Result<(), Error>;
}

/// The host side of this machine as the plugin reaches it, which the host implements and the binary hands the plugin.
pub trait HostSide: Hosts + Hostless {}

impl<T: Hosts + Hostless> HostSide for T {}
