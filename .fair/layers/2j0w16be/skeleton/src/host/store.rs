//! The job's state file, `state.jsonl` in its runtime folder: one line per
//! move, which holds each part of the engine's state whose version moved
//! since the store last wrote it, each key that went, the host's own parts
//! when they changed, and the event log's lines the log does not hold yet.
//! A read takes the lines in order, so the state is the last value of each
//! key; a torn last line, which a write cut short left, is skipped whole. The
//! file is written whole again, as one line, once the lines since grow past
//! the whole state's size.

use std::collections::{BTreeMap, BTreeSet};

use fair_agent::SessionId;
use fair_base::{PartVersion, SaidFailure};
use fair_carry::{Carrying, SavedCarrying, SavedParts, StateKey, StatePart, StatePartValue};
use fair_os::LineLog as _;
use serde::{Deserialize, Deserializer, Serialize};

use crate::Error;
use crate::error::{StateAside, StateUnread};
use crate::events::{Events, Line};
use crate::state::{Runtime, RuntimeEntry};

use super::crew::Crew;
use super::life::Life;

/// The least the lines since the last whole write grow to before the file is written whole again.
const COMPACT_AT: usize = 256 * 1024;

/// Exact-match version stamped on every line of `.fairbanks/state.jsonl`.
const STATE_VERSION: u32 = 9;

/// What the host keeps of its own beside the engine's state: the mode the job ran in, its sessions, of which the job's record of them is a view, and the job's life.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct HostParts {
    /// The mode the job ran in, which a later start that asks none takes and a start in the other mode is refused by; the runtime the host runs on follows from it.
    pub(crate) mode: fair_protocol::HostMode,
    /// The job's sessions.
    pub(crate) crew: Crew,
    /// Where the job stands in its life, with the finish under way.
    #[serde(default)]
    pub(crate) life: Life,
    /// The check runs its sessions wait on, which no host outlives, so the next one tells each session that its check is gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) worker_checks: Vec<Awaited>,
    /// The newest event a step reported to the serving session.
    #[serde(default)]
    pub(crate) stepped: Option<fair_protocol::EventId>,
}

/// A check run a session waits on.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Awaited {
    /// The run.
    pub(crate) run: fair_run::RunNumber,
    /// The session.
    pub(crate) worker: SessionId,
    /// What it hears when the host ends before the run does.
    pub(crate) lost: fair_run::CheckResult,
}

impl Awaited {
    /// Whether one of `later`, the waits that began after this one, is its session's for the same check of the same tree.
    pub(crate) fn is_asked_again(&self, later: &[Awaited]) -> bool {
        todo!()
    }
}

/// One line of the state file as a save writes it.
#[derive(Serialize)]
struct StateLine<'a> {
    /// Exact-match version of the `state.jsonl` format.
    version: u32,
    /// The engine's parts that moved, a map of each by its key, written whenever a key went too.
    #[serde(skip_serializing_if = "Option::is_none")]
    parts: Option<BTreeMap<StateKey, StatePartValue<'a>>>,
    /// The keys of the engine's parts that went.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    gone: Vec<StateKey>,
    /// The host's own parts, when they changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<&'a HostParts>,
    /// The event log's lines the log does not hold yet.
    #[serde(skip_serializing_if = "<[Line]>::is_empty")]
    outbox: &'a [Line],
}

impl<'a> StateLine<'a> {
    const fn new(outbox: &'a [Line]) -> StateLine<'a> {
        todo!()
    }
}

/// A line of the state file as read: the version it names, which is read whether or not the rest reads, and what it holds, or why that does not read.
#[derive(Deserialize)]
struct ReadLine {
    #[serde(default)]
    version: Option<u32>,
    #[serde(flatten)]
    body: Tolerant<Body>,
}

/// A `T` read in place, or its failure as serde's words when it does not read, so the fields beside it still read.
struct Tolerant<T>(Result<T, String>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Tolerant<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Tolerant<T>, D::Error> {
        todo!()
    }
}

/// What a line of this version holds: the host's own parts, the event log's lines, and the engine's parts that moved with the keys that went, none when the engine did not move. A part that does not read makes the whole file unread, which a start sets aside.
#[derive(Deserialize)]
#[serde(try_from = "BodyRead")]
struct Body {
    host: Option<HostParts>,
    outbox: Vec<Line>,
    engine: Option<(SavedParts, Vec<StateKey>)>,
}

/// The fields of a line's body as they read.
#[derive(Deserialize)]
struct BodyRead {
    #[serde(default)]
    host: Option<HostParts>,
    #[serde(default)]
    outbox: Vec<Line>,
    #[serde(default)]
    parts: Option<SavedParts>,
    #[serde(default)]
    gone: Vec<StateKey>,
}

/// A save writes the parts with every key that went, so keys that went with no parts do not read.
impl TryFrom<BodyRead> for Body {
    type Error = &'static str;

    fn try_from(read: BodyRead) -> Result<Body, &'static str> {
        todo!()
    }
}

/// A line of a set-aside state file as far as the sessions its host line names, when that line reads at this build.
#[derive(Deserialize)]
struct CrewLine {
    #[serde(flatten)]
    body: Tolerant<CrewBody>,
}

/// The host line of a set-aside file, as far as its crew.
#[derive(Deserialize)]
struct CrewBody {
    #[serde(default)]
    host: Option<CrewOf>,
}

/// The crew of a host line.
#[derive(Deserialize)]
struct CrewOf {
    crew: Crew,
}

/// A state file that does not read whole at this build: the version its first line names, 0 when it names none, and why.
struct Unread {
    version: u32,
    why: StateUnread,
}

/// An edit of a stopped job's saved state, as a test plays a crash or a hand edit of the file.
#[cfg(feature = "testing")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateEdit {
    /// A native finish was saved, and the host ended before its effects ran.
    Finishing,
    /// No session of the host's is bound to a seat.
    Unbound,
    /// Nothing records the tip this checkout reached.
    NoTip,
}

#[cfg(feature = "testing")]
impl StateEdit {
    /// Makes this edit to the saved state of the job at `root`, whose host has stopped, as one more line of the file.
    ///
    /// # Errors
    /// When the file cannot be read or written.
    pub fn apply(self, root: &std::path::Path) -> Result<(), Error> {
        todo!()
    }
}

/// The state as the file held it at a start.
pub(crate) struct Read {
    /// The engine's state as saved, before it is read again over the repository; none when no part was saved.
    pub(crate) carrying: Option<SavedCarrying>,
    /// The host's own parts.
    pub(crate) host: HostParts,
    /// The event log's lines the log may lack.
    pub(crate) outbox: Vec<Line>,
    /// The event log, read once at the start.
    pub(crate) events: Events,
    /// A state file that did not read and was set aside at this start.
    pub(crate) aside: Option<Aside>,
}

/// A state file a start set aside: what the host says of it, and the sessions its host line recorded, which the new state holds none of.
pub(crate) struct Aside {
    pub(crate) said: StateAside,
    pub(crate) crew: Crew,
}

impl Read {
    /// Whether this checkout ran the job before: the saved state holds a tip.
    pub(crate) fn ran(&self) -> bool {
        todo!()
    }
}

/// The store of one job's state: the file, the version each part was last written at, and the host parts last written.
pub(crate) struct Store {
    runtime: Runtime,
    written: BTreeMap<StateKey, PartVersion>,
    host: Option<HostParts>,
    /// The bytes written since the file was last written whole, and the bytes of that whole write.
    since: usize,
    whole: usize,
    /// The file holds restored parts, so the next save writes it whole.
    rewrite: bool,
}

impl Store {
    /// The store of the job whose runtime folder `runtime` is, and what its file holds: each part's last value, the host parts and the outbox, each restored part counted as written at the first version, as a restore starts them. A file that does not read whole at this build is set aside beside itself, and the store opens empty with what was said of it.
    ///
    /// # Errors
    /// When the file cannot be set aside.
    pub(crate) fn open(runtime: &Runtime) -> Result<(Store, Read), Error> {
        todo!()
    }

    /// What the file holds for a reader that moves nothing, or why it does not read whole at this build.
    pub(crate) fn peek(runtime: &Runtime) -> Result<Read, StateUnread> {
        todo!()
    }

    /// The host mode recorded in the job's saved state, if a readable state file exists.
    pub(crate) fn saved_mode(runtime: &Runtime) -> Option<fair_protocol::HostMode> {
        todo!()
    }

    /// What the file holds, or why it does not read whole at this build.
    fn read(file: &std::path::Path) -> Result<Read, Unread> {
        todo!()
    }

    /// The sessions the last host line of a set-aside file records, among the lines that still read at this build; none when none does.
    fn crew_of(file: &std::path::Path) -> Crew {
        todo!()
    }

    /// Saves the move that left `carrying` and `host`, with the event log's lines `outbox`: one line of the parts that moved, the keys that went and the host's parts when they changed, or the whole state once the lines grew past it. Returns whether anything was written.
    ///
    /// # Errors
    /// When the file cannot be written; the store then counts nothing as written.
    pub(crate) fn save(
        &mut self,
        carrying: &Carrying,
        host: &HostParts,
        outbox: &[Line],
    ) -> Result<bool, Error> {
        todo!()
    }

    /// Ends the job's saved state, so the next host starts a new job.
    ///
    /// # Errors
    /// When the file cannot be removed.
    pub(crate) fn end(&mut self) -> Result<(), Error> {
        todo!()
    }
}
