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
        thread::sleep(Duration::from_secs(2));
        true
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
        let marks: Marks = text.parse().map_err(Error::Marks)?;
        let mut by_job = BTreeMap::new();
        for mark in marks {
            by_job
                .entry(mark.job)
                .and_modify(|prev: &mut EventId| {
                    if mark.event > *prev {
                        *prev = mark.event;
                    }
                })
                .or_insert(mark.event);
        }
        Ok(FeedMarks(by_job))
    }
}

/// The `--after` argument's text: the list of marks.
impl fmt::Display for FeedMarks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let marks: Marks = (self.0.iter())
            .map(|(job, event)| FeedMark {
                job: *job,
                event: *event,
            })
            .collect();
        marks.fmt(f)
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
            Ok(match raw.text() {
                Ok(text) => Spelled::Text(text.to_owned()),
                Err(_) => Spelled::Bytes(raw.bytes().to_vec()),
            })
        }
    }

    pub(super) fn serialize<S: Serializer>(path: &Path, to: S) -> Result<S::Ok, S::Error> {
        let spelled = Spelled::read_os(path.as_os_str()).map_err(ser::Error::custom)?;
        spelled.serialize(to)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<PathBuf, D::Error> {
        match Spelled::deserialize(from)? {
            Spelled::Text(text) => Ok(PathBuf::from(text)),
            Spelled::Bytes(bytes) => PathBuf::read_bytes(&bytes).map_err(serde::de::Error::custom),
        }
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
        home.session_file(session_id, SessionFile::ReachedHosts)
    }

    /// Records the hosts a session reached, for its feed, whole, so the feed never reads half a record, in the record `claim` holds.
    fn write_all(claim: &RecordClaim, reached: &[HostReached]) -> Result<(), Error> {
        Ok(claim.0.path().write_record(reached)?)
    }

    /// The hosts a session's record lists. Empty when it has no record.
    fn read_all(home: &UserDir, session_id: &SessionId) -> Vec<HostReached> {
        (Self::path(home, session_id).read_record().ok().flatten()).unwrap_or_default()
    }
}

/// Holds the file `path` for this process; none while another live process holds it.
fn hold(path: &Path) -> Result<Option<HeldPath>, Error> {
    Ok(HeldPath::claim(path)?)
}

/// A session's MCP server's claim on the session's record of the hosts it reached, which only [`own_record`] makes. Dropping it removes the record.
pub(crate) struct RecordClaim(HeldPath);

/// Claims a session's record for its MCP server, which holds it while it runs; none while another live server of the session holds it.
pub(crate) fn own_record(
    home: &UserDir,
    session_id: &SessionId,
) -> Result<Option<RecordClaim>, Error> {
    Ok(hold(&HostReached::path(home, session_id))?.map(RecordClaim))
}

/// Records the hosts a session reached, for its feed, whole, so the feed never reads half a record, in the record `claim` holds.
pub(crate) fn record(claim: &RecordClaim, reached: &[HostReached]) -> Result<(), Error> {
    HostReached::write_all(claim, reached)
}

/// The hosts a session's record lists. Empty when it has no record.
pub(crate) fn reached(home: &UserDir, session_id: &SessionId) -> Vec<HostReached> {
    HostReached::read_all(home, session_id)
}

/// Delivers the session's feed through its runtime, reconnecting whenever a host is away, at `pace`. A worker hears its job's host. Any other session hears the hosts its MCP server reached, unless another feed process of the session holds its lock file. A process outside any session has no feed.
pub(crate) fn run(plugin: Plugin, marks: FeedMarks, pace: &Arc<dyn Pace>) -> Result<(), Error> {
    let caller = plugin.caller();
    let cwd = Places::working().unwrap_or_default();
    let home = plugin.user.home(&caller, &cwd);
    let Plugin {
        user,
        swap,
        runtime,
        ..
    } = plugin;
    // A worker's feed delivers what its host tells it of its task, and no event.
    let Some(speaker) = home.speaker() else {
        return worker(&user, &caller, &cwd, swap, pace.as_ref(), runtime.as_ref());
    };
    let Some(session) = runtime.session() else {
        return Ok(());
    };
    let session = &session;
    let Some(_guard) = hold(&user.session_file(session, SessionFile::FeedLock))? else {
        return Ok(());
    };
    let role = Role::of_speaker(speaker);
    let hearing = Hearing {
        speaker,
        role,
        caller: caller.clone(),
    };
    hear_hosts(&user, &hearing, session, marks, swap, pace, runtime)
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
    let mut args = vec!["feed".to_owned()];
    if !marks.0.is_empty() {
        args.extend(["--after".to_owned(), marks.to_string()]);
    }
    args
}

fn restart(swap: &mut dyn Swap, args: &[String]) {
    if swap.ready(args) {
        let err = swap.exec(args);
        crate::warn(format_args!(
            "the feed could not restart on the new build: {err}"
        ));
    }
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
    loop {
        let found = home.home(caller, cwd);
        let role = words::role_of(&found);
        let standing = match (runtime.is_worker_only(), fair_protocol::host_socket_env()) {
            (true, Some(socket)) => Some(OnDisk.standing_at(&socket, caller.clone())),
            _ => (found.root()).map(|job| OnDisk.standing(job, caller.clone())),
        };
        let host = standing.and_then(JobStanding::served);
        if let Some(host) = host {
            // A restarted host knows its workers again once it has taken them back.
            let asked = Connection::Socket(host.clone().with_timeout(HOLDS_WAIT));
            // A host that does not answer is asked again after the pause.
            if (calls::Holds {}).on(&asked).answered() == Some(true) {
                for item in Connection::Socket(host).feed() {
                    let line = rendered(&item, role);
                    runtime.deliver(&line)?;
                }
            }
        }
        if let Some(swap) = &mut swap {
            restart(swap.as_mut(), &args(&FeedMarks::default()));
        }
        if !pace.wait() {
            return Ok(());
        }
    }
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
        if let Some(id) = id
            && self.marks.0.get(&job).is_some_and(|last| id <= *last)
        {
            return Ok(());
        }
        let line = rendered(&JobLine { job, line }, role);
        if let Err(err) = self.runtime.deliver(&line) {
            self.broken = Some(err);
            return Err(());
        }
        if let Some(id) = id {
            self.marks.0.insert(job, id);
        }
        Ok(())
    }

    /// Notes that the feed has seen a job's events up to `id`.
    fn mark(&mut self, job: JobHash, id: EventId) {
        let last = self.marks.0.entry(job).or_insert(id);
        *last = (*last).max(id);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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
    let mut carried: BTreeSet<JobHash> = carry.0.keys().copied().collect();
    let printer = Arc::new(Mutex::new(FeedPrinter {
        runtime,
        marks: carry,
        broken: None,
    }));
    let mut following: BTreeMap<PathBuf, Follower> = BTreeMap::new();
    loop {
        let reached = reached(home, session_id);
        for host in &reached {
            if let Some(follower) = following.get(&host.root)
                && !follower.thread.is_finished()
            {
                follower.wanted.store(true, Ordering::SeqCst);
                continue;
            }
            // A checkout that is gone has no host to follow.
            let Some(root) = Disk::resolved(&host.root).ok().flatten() else {
                continue;
            };
            let job = JobHash::of(&root);
            {
                let mut printer = lock(&printer);
                if let Some(id) = printer.marks.0.get(&job).copied().max(host.after) {
                    printer.mark(job, id);
                }
            }
            let heard = carried.remove(&job);
            let wanted = Arc::new(AtomicBool::new(true));
            let thread = {
                let following = Following {
                    job,
                    hearing: hearing.clone(),
                    wanted: Arc::clone(&wanted),
                    printer: Arc::clone(&printer),
                    pace: Arc::clone(pace),
                };
                let root = host.root.clone();
                thread::spawn(move || following.follow(&root, heard))
            };
            following.insert(host.root.clone(), Follower { wanted, thread });
        }
        following.retain(|root, follower| {
            let wanted = reached.iter().any(|host| &host.root == root);
            if !wanted {
                follower.wanted.store(false, Ordering::SeqCst);
            }
            wanted || !follower.thread.is_finished()
        });
        if let Some(err) = lock(&printer).broken.take() {
            for follower in following.into_values() {
                follower.wanted.store(false, Ordering::SeqCst);
            }
            return Err(Error::Runtime(err));
        }
        if let Some(swap) = &mut swap {
            let now = args(&lock(&printer).marks);
            if swap.ready(&now) {
                // Held through the exec, so no line is half delivered and each delivered one is carried.
                let printer = lock(&printer);
                let err = swap.exec(&args(&printer.marks));
                crate::warn(format_args!(
                    "the feed could not restart on the new build: {err}"
                ));
            }
        }
        if !pace.wait() {
            // Each follower ends at its own next wait.
            for follower in following.into_values() {
                let _ = follower.thread.join();
            }
            return match lock(&printer).broken.take() {
                Some(err) => Err(Error::Runtime(err)),
                None => Ok(()),
            };
        }
    }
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
        // A feed that restarted was hearing this host, which may be restarting too.
        if heard && !self.pace.wait() {
            return;
        }
        loop {
            let host = OnDisk.standing(root, self.hearing.caller.clone()).served();
            match host {
                Some(_) if !self.wanted.load(Ordering::SeqCst) => return,
                Some(host) => {
                    if self.listen(&Connection::Socket(host)).is_err() {
                        return;
                    }
                    heard = true;
                }
                None if heard => {
                    let note = rendered(&FeedNote::HostStopped, self.hearing.role);
                    let stopped =
                        lock(&self.printer).print(self.job, &note, self.hearing.role, None);
                    if stopped.is_err() {
                        return;
                    }
                    heard = false;
                }
                None => {}
            }
            if (!heard && !self.wanted.load(Ordering::SeqCst)) || !self.pace.wait() {
                return;
            }
        }
    }

    /// Delivers what a host's feed brings the session until the host closes it: first the events after the last one delivered that reach the session, with one line when the log dropped any, then each item the feed brings that does not repeat an event delivered.
    fn listen(&self, host: &Connection) -> Result<(), ()> {
        let job = self.job;
        let role = self.hearing.role;
        let last = lock(&self.printer).marks.0.get(&job).copied();
        // None reads the host's feed from the start of its log.
        let start = last;
        // Subscribed before the catch-up, so an event raised in between comes on both, and prints once.
        let items = host.feed();
        let since = calls::Events { since: start };
        // A host that does not answer has no feed to print, and the session listens again.
        let Some(missed) = since.on(host).answered() else {
            return Ok(());
        };
        {
            let mut printer = lock(&self.printer);
            let newest = missed.last().map(Event::id);
            // Each number after a prior mark up to the newest is in the list unless the log dropped it.
            if let Some(before_id) = start {
                let before = before_id.seq();
                if newest
                    .is_some_and(|last| last.seq().saturating_sub(before) > missed.len() as u64)
                {
                    let note = rendered(&FeedNote::Dropped(start), role);
                    printer.print(job, &note, role, None)?;
                }
            }
            let heard = |event: &&Event| event.reaches(self.hearing.speaker);
            for event in missed.iter().filter(heard) {
                let line = rendered(event, role);
                printer.print(job, &line, role, Some(event.id()))?;
            }
            if let Some(newest) = newest {
                printer.mark(job, newest);
            }
        }
        for item in items {
            let id = item.event_id();
            let line = rendered(&item, role);
            lock(&self.printer).print(job, &line, role, id)?;
        }
        Ok(())
    }
}
