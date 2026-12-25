//! The host: a shell around the engine. It keeps what is live: the watcher,
//! the sessions bound to seats, the check pool, the socket, the event log and
//! a person's choices; the engine owns the change slot's machine. One owner
//! thread holds the engine's state and the host's own, and turns each input
//! into one engine move through the engine's `Move` handle; every answer runs
//! in one place, [`owner::Owner::go`]. Slow work, the engine's reads, lands
//! and session effects among it, runs on its lane off the owner and comes
//! back as an input. Every other thread reads what the owner last published.
//! The protocol's calls reach the owner through the edge, the one module that
//! turns each statement into the engine's input and each engine read into a
//! protocol view.

/// Defines an item as `pub` when `testing` is enabled, or `pub(crate)` otherwise.
macro_rules! testing_pub {
    (
        $(#[$meta:meta])*
        enum $name:ident { $($body:tt)* }
    ) => {
        testing_pub!(@enum [cfg(feature = "testing")] [pub] $(#[$meta])* $name { $($body)* });
        testing_pub!(@enum [cfg(not(feature = "testing"))] [pub(crate)] $(#[$meta])* $name { $($body)* });
    };
    (
        @enum [$cfg:meta] [$vis:vis]
        $(#[$meta:meta])*
        $name:ident { $($body:tt)* }
    ) => {
        #[$cfg]
        $(#[$meta])*
        $vis enum $name { $($body)* }
    };
    (
        $(#[$meta:meta])*
        struct $name:ident { $($body:tt)* }
    ) => {
        testing_pub!(@struct [cfg(feature = "testing")] [pub] $(#[$meta])* $name { $($body)* });
        testing_pub!(@struct [cfg(not(feature = "testing"))] [pub(crate)] $(#[$meta])* $name { $($body)* });
    };
    (
        @struct [$cfg:meta] [$vis:vis]
        $(#[$meta:meta])*
        $name:ident { $($body:tt)* }
    ) => {
        #[$cfg]
        $(#[$meta])*
        $vis struct $name { $($body)* }
    };
    (
        $(#[$meta:meta])*
        pub_fields struct $name:ident {
            $(
                $(#[$fmeta:meta])*
                $fname:ident: $fty:ty
            ),* $(,)?
        }
    ) => {
        testing_pub!(@pub_struct [cfg(feature = "testing")] [pub] $(#[$meta])* $name { $( $(#[$fmeta])* $fname: $fty ),* });
        testing_pub!(@pub_struct [cfg(not(feature = "testing"))] [pub(crate)] $(#[$meta])* $name { $( $(#[$fmeta])* $fname: $fty ),* });
    };
    (
        @pub_struct [$cfg:meta] [$vis:vis]
        $(#[$meta:meta])*
        $name:ident {
            $(
                $(#[$fmeta:meta])*
                $fname:ident: $fty:ty
            ),*
        }
    ) => {
        #[$cfg]
        $(#[$meta])*
        $vis struct $name {
            $(
                $(#[$fmeta])*
                $vis $fname: $fty,
            )*
        }
    };
}

mod crew;
mod edge;
mod lanes;
mod life;
mod oversee;
mod owner;
mod review;
mod store;
mod supervise;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError, RwLock};
use std::time::Duration;

use fair_agent::Launcher;
use fair_base::{BranchName, JobHash};
use fair_carry::{Carrying, Engine, Head, IndexSource, Room};
use fair_project::{Claim, Machine, Repository};
use fair_protocol::HostMode;
use fair_run::Checks;

use crate::events::Events;
use crate::state::{Runtime, RuntimeEntry};
use crate::watch::Watcher;
use crate::{Error, Jobs};

pub(crate) use edge::{attention, why};
use lanes::Runner;
#[cfg(feature = "testing")]
pub use lanes::{SlowKind, SlowWork};
use owner::{Calls, Owner};
use store::HostParts;
#[cfg(feature = "testing")]
pub use store::StateEdit;
pub(crate) use store::Store;

/// How often the watcher reads HEAD, the job's design branch and any refused checkout paths.
const WATCH_TICK: Duration = Duration::from_millis(500);

/// How often the owner asks the runtime for its sessions' states.
const OBSERVE_EVERY: Duration = Duration::from_secs(15);

/// How long a background worker's check call waits for its run to end before it answers `Queued`: long enough for a warm formatter, linter or small test run, and short of the MCP server's first progress notice.
const CHECK_WAIT: Duration = Duration::from_secs(10);

testing_pub! {
    /// How a host starts.
    #[derive(Clone, Debug, Default)]
    pub_fields struct Options {
        /// Open paused, so the host starts nothing and wakes no parked worker until `resume`.
        paused: bool,
        /// Where the code index comes from.
        index: IndexSource,
        /// What the test build turns off or runs in place.
        #[cfg(feature = "testing")]
        testing: Testing,
    }
}

/// What a test turns off, and where it runs the slow work.
#[cfg(feature = "testing")]
#[derive(Clone, Debug, Default)]
pub struct Testing {
    /// Watch HEAD and the job's design branch, and read each new commit.
    pub watch: bool,
    /// Look at the checks under way, and ask the runtime for its sessions' states, on a timer.
    pub observe: bool,
    /// Where the slow work runs: on threads, as in a release build, or as the test's queue says.
    pub slow: Option<SlowWork>,
    /// How long a background worker's check call waits for its run to end before it answers `Queued`: none by default, so the call answers `Queued` unless the run already ended.
    pub check_wait: Duration,
}

impl Options {
    /// Production startup options, optionally starting paused.
    pub(crate) fn production(paused: bool) -> Self {
        todo!()
    }

    /// Unpacks startup options for `mode`: paused flag, index source, slow-work runner, how long a worker's check call waits for its run, whether the host watches HEAD on a timer, which a host whose worker is its serving session never does, and whether it observes its checks and sessions on one.
    fn unpack(self, mode: HostMode) -> (bool, IndexSource, Runner, Duration, bool, bool) {
        todo!()
    }
}

/// What the owner and every other thread read of the job, which never moves while the host runs: where it runs, its repository, its engine, its checks and its runtime.
pub(crate) struct Job {
    /// The checkout the host runs in.
    pub(crate) root: fair_base::Resolved,
    /// The hash of the checkout, which names the job's sessions.
    pub(crate) hash: JobHash,
    /// The mode the host runs in.
    pub(crate) mode: HostMode,
    /// The claim on the checkout, until a finish gives it up.
    claim: std::sync::Mutex<Option<Arc<Claim>>>,
    /// The repository, in the layout the job opened it in.
    pub(crate) repo: Repository,
    /// The engine of the targets in use.
    pub(crate) engine: Arc<Engine>,
    /// The job's checks.
    pub(crate) checks: Checks,
    /// How long a background worker's check call waits for its run to end before it answers `Queued`.
    pub(crate) check_wait: Duration,
    /// The runtime the job's sessions run on.
    pub(crate) backend: Box<dyn Launcher>,
    /// The job's runtime folder.
    pub(crate) runtime: Runtime,
    /// The job branch: the one branch the host commits on.
    pub(crate) branch: BranchName,
    /// The room the runtime gives sessions.
    pub(crate) room: Room,
    /// Serializes git worktree creation (`claude -w`) and removal so concurrent operations never race on `.git/worktrees/*/commondir`.
    pub(crate) worktrees: std::sync::Mutex<()>,
}

impl Job {
    /// The claim on the checkout, which every write takes.
    ///
    /// # Errors
    /// Stopped once a finish gave the checkout up.
    pub(crate) fn claim(&self) -> Result<Arc<Claim>, Error> {
        todo!()
    }

    /// Runs `write` with the checkout's writer, which the claim lets write.
    ///
    /// # Errors
    /// When the job finished or `write` fails.
    pub(crate) fn write<T>(
        &self,
        write: impl FnOnce(&fair_project::Writer<'_>) -> Result<T, fair_project::ProjectError>,
    ) -> Result<T, Error> {
        todo!()
    }

    /// Records the sessions `record` lists as the job's sessions, which a restart and the plugin read.
    ///
    /// # Errors
    /// When the job finished or the record is not written.
    pub(crate) fn record(&self, record: &crew::CrewRecord) -> Result<(), Error> {
        todo!()
    }

    /// Gives the checkout up, so the next host may claim it.
    pub(crate) fn release(&self) {
        todo!()
    }

    /// HEAD as the watcher reads it: on the job branch at its commit, or off it.
    pub(crate) fn head(&self) -> Result<Head, Error> {
        todo!()
    }

    /// The worktree the session of `who` works in at `place`, with its branch and whether the host makes it; none for a session that works in the checkout.
    pub(crate) fn worktree_at(
        &self,
        who: crate::ids::Who,
        place: &fair_agent::Workplace,
    ) -> Option<SessionTree> {
        todo!()
    }

    /// The worktree the session of `who` works in, with its branch and whether the host makes it; none for a session that works in the checkout.
    pub(crate) fn worktree(&self, who: crate::ids::Who) -> Option<SessionTree> {
        todo!()
    }

    /// Where the session of `who` works: its worktree, or the checkout.
    pub(crate) fn workspace(&self, who: crate::ids::Who) -> PathBuf {
        todo!()
    }

    /// The checkout the session of `who` works in, read as this job's repository.
    ///
    /// # Errors
    /// When git fails, or its folder is no checkout of its own, which would read as the checkout around it.
    pub(crate) fn checkout_of(
        &self,
        who: crate::ids::Who,
    ) -> Result<fair_project::Worktree, Error> {
        todo!()
    }
}

/// The seat whose task the serving session works: the one seat of the change in the slot that holds a task, as it is held now in `carrying`.
pub(crate) fn serving_seat(carrying: &Carrying) -> Option<fair_carry::SeatId> {
    todo!()
}

/// Replays `outbox` onto the log `events` the start read, says a state file that was set aside and gives its sessions to retire, and when no finish is under way removes sessions from `host.crew` whose seat, reading, review or supervisor `carrying` no longer lists, giving them to retire too.
fn restored_events(
    mut events: Events,
    carrying: &Carrying,
    host: &mut HostParts,
    aside: Option<store::Aside>,
    outbox: Vec<crate::events::Line>,
) -> (Events, Vec<(fair_agent::SessionId, crate::ids::Who)>) {
    todo!()
}

/// The mode a host starts in: the one `asked`, or with none the one the job `saved` it ran in; a job that `ran` keeps its saved mode until it finishes.
fn mode_of(asked: Option<HostMode>, saved: HostMode, ran: bool) -> Result<HostMode, Error> {
    todo!()
}

/// The room the runtime gives a job's sessions in `mode`: the serving session alone in `in_session`, or as many concurrent slots as `machine` allows in `background` and `external`.
fn room_of(mode: HostMode, machine: &Machine) -> Room {
    todo!()
}

/// A session's worktree: its folder, its branch, and whether the host makes it, or its runtime as it launches.
pub(crate) struct SessionTree {
    pub(crate) dir: PathBuf,
    pub(crate) branch: BranchName,
    pub(crate) host_made: bool,
}

/// What the watcher reads on each tick: HEAD, and whether any refused own land's checkout paths moved on disk.
struct Watched {
    head: Option<Head>,
    refused_moved: Option<fair_carry::RefusedMoved>,
}

impl Watched {
    /// Initial reading when the watcher starts: captures HEAD, leaving any already-moved refusal to fire on the first tick.
    fn start(shared: &Shared) -> Self {
        todo!()
    }

    /// Reads HEAD and checks any refused paths against their baseline at refusal time.
    fn read(shared: &Shared) -> Self {
        todo!()
    }

    /// Whether HEAD moved or a refused path changed since the previous tick.
    fn moved(&self, now: &Self) -> bool {
        todo!()
    }
}

/// What the owner last published, which any thread reads: the engine's state, the event log and the job's sessions as they stood after the last move.
#[derive(Clone)]
pub(crate) struct Published {
    pub(crate) carrying: Carrying,
    pub(crate) events: Events,
    pub(crate) host: HostParts,
}

/// What every thread of a host shares: the job, what the owner last published, and a generation counter notified on every publish.
pub(crate) struct Shared {
    pub(crate) job: Arc<Job>,
    pub(crate) published: RwLock<Arc<Published>>,
    notify: (Mutex<u64>, Condvar),
}

impl Shared {
    /// Creates shared host state with initial published snapshot and generation 0.
    pub(crate) fn new(job: Arc<Job>, state: Published) -> Arc<Shared> {
        todo!()
    }

    /// What the owner last published.
    pub(crate) fn now(&self) -> Arc<Published> {
        todo!()
    }

    /// Current publication generation counter.
    pub(crate) fn generation(&self) -> u64 {
        todo!()
    }

    /// Advances the publication generation and wakes every waiting `poll` call.
    pub(crate) fn notify_published(&self) {
        todo!()
    }

    /// Waits up to `timeout` for the publication generation to advance past `seen`.
    pub(crate) fn wait_since(&self, seen: u64, timeout: Duration) -> u64 {
        todo!()
    }
}

testing_pub! {
    /// A running host for one project. It implements [`fair_protocol::Service`].
    struct Host {
        shared: Arc<Shared>,
        /// Dropped before the owner is joined, so it sends no more.
        _watcher: Option<Watcher>,
        /// Dropped last: it closes the calls queue and joins the owner.
        calls: Calls,
    }
}

impl Host {
    /// Starts the host for the checkout `claim` is on in `mode`, carrying with the engine of `jobs`, its tasks run on the sessions of the runtime `jobs` gives for `mode`, and holds the claim until its job ends. In session, the serving session runs one task at a time through `step`: the host watches no commits and observes no worker. In external mode, the host opens work slots on `poll` for an external orchestrator to bind, watches commits, and observes checks and idleness without probing external workers. It commits on the branch the checkout is on; when that is a default branch, it first switches to the scratch branch, keeping uncommitted edits. It starts no work until [`Host::poke`], `resume` or the watcher asks, so the caller can first serve the socket workers use.
    ///
    /// # Errors
    /// When the checkout is not in a git repository with a commit, HEAD is detached, the job ran in the other mode, the saved state does not read while a land is begun, or a setting is not valid.
    #[cfg(feature = "testing")]
    pub fn start(
        claim: Arc<Claim>,
        jobs: &Jobs,
        mode: HostMode,
        options: Options,
    ) -> Result<Arc<Self>, Error> {
        todo!()
    }

    /// Starts the host in the mode `asked`, or with none in the mode the job last ran in, on the runtime `jobs` gives for that mode, and gives the mode it runs in, which its job's saved state records.
    pub(crate) fn started(
        claim: Arc<Claim>,
        jobs: &Jobs,
        options: Options,
        asked: Option<HostMode>,
    ) -> Result<(Arc<Self>, HostMode), Error> {
        todo!()
    }

    /// Looks for commits to read now, as the watcher does when HEAD or its branch moves.
    #[cfg(feature = "testing")]
    pub fn poke(&self) {
        todo!()
    }

    /// Looks for commits to read now, as the watcher does when HEAD or its branch moves.
    #[cfg(not(feature = "testing"))]
    pub(crate) fn poke(&self) {
        todo!()
    }

    /// Sends a poke, and gives where its reply comes once the look it left due ran, so a test that holds that look goes on meanwhile.
    #[cfg(feature = "testing")]
    #[must_use]
    pub fn poke_sent(&self) -> Option<crossbeam_channel::Receiver<()>> {
        todo!()
    }

    /// Returns once the work every call before it left due has run, but for the work a test holds.
    #[cfg(feature = "testing")]
    pub fn drained(&self) {
        todo!()
    }

    /// Asks the runtime for its sessions' states now and raises a stuck event for each that is blocked, failed, stopped while it holds a task, idle with a task and nothing it waits on, or working on it or its reading with no progress for longer than its runtime allows; a session gone ends as the engine hears, and a reviewer or the supervisor so hung as though gone. It replies once what it left due ran.
    ///
    /// # Errors
    /// When the host has stopped.
    #[cfg(feature = "testing")]
    pub fn observe_workers(&self) -> Result<(), Error> {
        todo!()
    }

    /// [`Host::observe_workers`] as of `now`, which measures how long each working session has shown no progress.
    ///
    /// # Errors
    /// When the host has stopped.
    #[cfg(feature = "testing")]
    pub fn observe_workers_at(&self, now: std::time::Instant) -> Result<(), Error> {
        todo!()
    }

    /// Looks at the checks under way as of `now`, raising or closing stuck-check events.
    ///
    /// # Errors
    /// When the host has stopped.
    #[cfg(feature = "testing")]
    pub fn observe_checks_at(&self, now: std::time::Instant) -> Result<(), Error> {
        todo!()
    }
}
