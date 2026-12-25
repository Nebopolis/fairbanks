//! The feed that delivers lines to a session through its runtime. Each
//! delivered line reaches the session as a notification: in a worker it wakes
//! the idle session, and in a session with a person's tools, a person's or the
//! job supervisor's, it carries events. Who the session is picks its feed, by
//! the protocol's one answer: a worker hears its job's host, and any other
//! session the hosts its MCP server reached, each event that reaches whom it
//! speaks as.
//!
//! The feed of a session with a person's tools hears every host its session
//! reached, as the session's MCP server records them, and each line it
//! delivers names its job. It carries the last event it delivered from each host
//! across a restart on a new build, and on each connection first delivers the
//! events it missed.
//!
//! A worker feed reads only once its host holds the session as a worker, so
//! a restarted host feeds a worker again only after it takes the worker back.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use fair_agent::{AgentError, SessionId, SessionSide};
use fair_base::{JobHash, Speaker};
use fair_os::{Disk, HeldPath, Places, WholeFile as _};
use fair_protocol::calls::{self, Connection, HostCall as _};
use fair_protocol::events::Event;
use fair_protocol::{Caller, EventId, HOLDS_WAIT, JobStanding, OnDisk, Role, SessionFile, UserDir};
use serde::{Deserialize, Serialize};

use crate::restart::Swap;
use crate::words::{self, FeedNote, JobLine, rendered};
use crate::{Error, Plugin};

/// What a feed waits on before it looks for its hosts again, and whether it goes on.
pub(crate) trait Pace: Send + Sync {
    /// Waits before the feed's next look; false ends the feed.
    fn wait(&self) -> bool;
}

/// The pace a feed runs at: a look every two seconds, for as long as its session lives.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Retry;

impl Pace for Retry {
    fn wait(&self) -> bool {
        todo!()
    }
}

/// The last event the feed of a session with a person's tools printed from each host, by job, which a feed carries when it restarts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedMarks(BTreeMap<JobHash, EventId>);

/// One job's mark, `job:event`.
#[derive(fair_base::Spelled)]
#[spelled(sep = ":", what = "job's last event")]
struct FeedMark {
    job: JobHash,
    event: EventId,
}

/// What stands between two marks of the `--after` argument.
const MARKS: char = ',';

/// The `--after` argument's text, its marks as a list.
type Marks = fair_base::Separated<FeedMark, MARKS>;

/// What the `--after` argument holds, as its `Display` writes it: the list of marks.
impl std::str::FromStr for FeedMarks {
    type Err = Error;

    fn from_str(text: &str) -> Result<FeedMarks, Error> {
        todo!()
    }
}

/// The `--after` argument's text: the list of marks.
impl fmt::Display for FeedMarks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// How JSON spells any path a system holds: as its text, or as its bytes where it is no text.
mod spelled_path {
    use std::path::{Path, PathBuf};

    use fair_form::{Fault, Format, Raw};
    use serde::{Deserialize, Deserializer, Serialize, Serializer, ser};

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Spelled {
        Text(String),
        Bytes(Vec<u8>),
    }

    impl Format for Spelled {
        type Fault = Fault;

        fn read(raw: Raw<'_>) -> Result<Spelled, Fault> {
            todo!()
        }
    }

    pub(super) fn serialize<S: Serializer>(path: &Path, to: S) -> Result<S::Ok, S::Error> {
        todo!()
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<PathBuf, D::Error> {
        todo!()
    }
}

/// A host a session with a person's tools reached, as its MCP server records it for the session's feed and carries it across a restart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HostReached {
    /// The job's checkout.
    #[serde(with = "spelled_path")]
    pub(crate) root: PathBuf,
    /// The newest event when the session reached the host. The feed prints the events after it.
    pub(crate) after: Option<EventId>,
}

impl HostReached {
    /// Where a session's MCP server records the hosts it reached.
    fn path(home: &UserDir, session_id: &SessionId) -> PathBuf {
        todo!()
    }

    /// Records the hosts a session reached, for its feed, whole, so the feed never reads half a record, in the record `claim` holds.
    fn write_all(claim: &RecordClaim, reached: &[HostReached]) -> Result<(), Error> {
        todo!()
    }

    /// The hosts a session's record lists. Empty when it has no record.
    fn read_all(home: &UserDir, session_id: &SessionId) -> Vec<HostReached> {
        todo!()
    }
}

/// Holds the file `path` for this process; none while another live process holds it.
fn hold(path: &Path) -> Result<Option<HeldPath>, Error> {
    todo!()
}

/// A session's MCP server's claim on the session's record of the hosts it reached, which only [`own_record`] makes. Dropping it removes the record.
pub(crate) struct RecordClaim(HeldPath);

/// Claims a session's record for its MCP server, which holds it while it runs; none while another live server of the session holds it.
pub(crate) fn own_record(
    home: &UserDir,
    session_id: &SessionId,
) -> Result<Option<RecordClaim>, Error> {
    todo!()
}

/// Records the hosts a session reached, for its feed, whole, so the feed never reads half a record, in the record `claim` holds.
pub(crate) fn record(claim: &RecordClaim, reached: &[HostReached]) -> Result<(), Error> {
    todo!()
}

/// The hosts a session's record lists. Empty when it has no record.
pub(crate) fn reached(home: &UserDir, session_id: &SessionId) -> Vec<HostReached> {
    todo!()
}

/// Delivers the session's feed through its runtime, reconnecting whenever a host is away, at `pace`. A worker hears its job's host. Any other session hears the hosts its MCP server reached, unless another feed process of the session holds its lock file. A process outside any session has no feed.
pub(crate) fn run(plugin: Plugin, marks: FeedMarks, pace: &Arc<dyn Pace>) -> Result<(), Error> {
    todo!()
}

/// Who the feed of a session with a person's tools speaks for, and whom it speaks as, which picks the events it prints.
#[derive(Clone)]
struct Hearing {
    speaker: Speaker,
    role: Role,
    caller: Caller,
}

/// The arguments that start this feed again on a new build.
fn args(marks: &FeedMarks) -> Vec<String> {
    todo!()
}

fn restart(swap: &mut dyn Swap, args: &[String]) {
    todo!()
}

/// Delivers a worker's feed: its job's host's, once the job's record lists the session and the host holds it as a worker.
fn worker(
    home: &UserDir,
    caller: &Caller,
    cwd: &Path,
    mut swap: Option<Box<dyn Swap>>,
    pace: &dyn Pace,
    runtime: &dyn SessionSide,
) -> Result<(), Error> {
    todo!()
}

/// Delivers the lines of every host's feed, each naming its job, and what each host's feed delivered last.
struct FeedPrinter {
    runtime: Arc<dyn SessionSide>,
    marks: FeedMarks,
    /// Why delivery failed, which ends the feed.
    broken: Option<AgentError>,
}

impl FeedPrinter {
    /// Delivers one line of a job's feed, as the plugin names its job, unless it is an event the feed already delivered.
    fn print(
        &mut self,
        job: JobHash,
        line: &str,
        role: Role,
        id: Option<EventId>,
    ) -> Result<(), ()> {
        todo!()
    }

    /// Notes that the feed has seen a job's events up to `id`.
    fn mark(&mut self, job: JobHash, id: EventId) {
        todo!()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    todo!()
}

/// One thread that follows a host's feed.
struct Follower {
    /// The session still holds the host.
    wanted: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// Follows the hosts the session's record lists, adding and dropping them as it changes, and restarts on a new build. A restart may come while hosts are connected: each host's catch-up delivers what it cut off. A pace that ends the feed ends each follower at its own next wait, and the feed waits for them.
fn hear_hosts(
    home: &UserDir,
    hearing: &Hearing,
    session_id: &SessionId,
    carry: FeedMarks,
    mut swap: Option<Box<dyn Swap>>,
    pace: &Arc<dyn Pace>,
    runtime: Arc<dyn SessionSide>,
) -> Result<(), Error> {
    todo!()
}

/// What a thread that follows one host's feed shares with the feed.
struct Following {
    job: JobHash,
    /// Who the feed speaks for, and which events it delivers.
    hearing: Hearing,
    /// The session still holds the host.
    wanted: Arc<AtomicBool>,
    printer: Arc<Mutex<FeedPrinter>>,
    pace: Arc<dyn Pace>,
}

impl Following {
    /// Follows the host of `root` while the session holds it. Says so when a host it heard stays away for a look, since a restarting host comes back.
    fn follow(&self, root: &Path, mut heard: bool) {
        todo!()
    }

    /// Delivers what a host's feed brings the session until the host closes it: first the events after the last one delivered that reach the session, with one line when the log dropped any, then each item the feed brings that does not repeat an event delivered.
    fn listen(&self, host: &Connection) -> Result<(), ()> {
        todo!()
    }
}
