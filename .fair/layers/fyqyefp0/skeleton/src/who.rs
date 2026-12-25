//! Who a caller is, decided in one place, and a machine's jobs as a front
//! end finds them with no host running. [`Caller::among`] is the one lookup
//! of a caller among a list of a job's sessions: the job's record, which a
//! front end reads, or the crew the host writes that record from. It finds
//! the session the list holds by the id its runtime gave it, or before the
//! job recorded that id by its launch name, never by its directory; a launch
//! no list holds is a worker no host holds yet, and any other caller a
//! person's session. Its answer, [`Among`], gives what the caller is to its
//! job: whether its host holds it in a seat, how it hands its task back,
//! whom it speaks as and what its feed carries. No other code decides these
//! facts, so no reader has a rule of its own. Each job
//! keeps two records in its runtime folder beside the host's own state: each
//! launch under way and each session its host holds, with its kind and its
//! own checkout, and the workers it parked when the session that served its
//! host ended. Only the holder of the job's claim writes them. Where a job
//! stands with no host in hand is [`OnDisk::standing`] (or [`OnDisk::standing_at`]
//! for an explicit external host socket), the only paths to a host's client.
//! [`OnDisk::serve`] and [`OnDisk::serve_at`] are a front end's paths to a job's
//! claim, which stays with the host it starts and that host's socket.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_agent::{Access, SessionId, SessionName, SessionSide};
use fair_base::{Digest, Is, JobHash, Resolved, RuntimeDir, Speaker, facts};
use fair_checkout::{Checkout, Claim, Claimed};
use fair_os::{Disk, Env, HeldPath, Places, WholeFile as _};
use serde::{Deserialize, Serialize};

use crate::calls::{self, EachCall};
use crate::{CallRefused, Error, HostClient, HostLock, HostMode, Hosts, StartedHost};

/// How a worker hands its task back, sent as the end of a turn crosses a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Returns {
    /// Its workspace, as the task's result, with `submit`.
    Result,
    /// A reading of an edit, with `reading`.
    Read,
    /// A review's end, with `reviewed`.
    Review,
}

/// A role a session holds, which picks its tools: the calls whose roles include one of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// It works a task on a background seat and hands it back this way.
    Works(Returns),
    /// It drives a job as a person.
    Drives,
    /// It supervises a job, as the job's supervisor speaks.
    Supervises,
    /// It serves an in-session host, doing each task `step` gives it in place.
    Serves,
    /// It orchestrates an external host through `poll`, `bind`, `unbind`, and worker-scoped calls.
    Orchestrates,
}

impl Role {
    /// The role of a session that speaks as `speaker`.
    #[must_use]
    pub const fn of_speaker(speaker: Speaker) -> Role {
        todo!()
    }

    /// Whether this role works a task on a background seat.
    #[must_use]
    pub const fn is_worker(self) -> bool {
        todo!()
    }

    /// Whether this role serves an in-session host in place.
    #[must_use]
    pub const fn serves_in_session(self) -> bool {
        todo!()
    }

    /// Whether this role orchestrates an external host.
    #[must_use]
    pub const fn orchestrates(self) -> bool {
        todo!()
    }

    /// The tools a launched session of this role may call, as its runtime allows them: the name of each call of the listing whose roles admit it, read through [`crate::calls::each_call`].
    #[must_use]
    pub fn tools(self) -> Vec<&'static dyn fair_agent::McpTool> {
        todo!()
    }
}

/// The roles that may make a call, or that a session holds; none for a call that is no session's tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roles(&'static [Role]);

impl Roles {
    /// No role: a call fair-mcp makes itself, which no session lists.
    pub(crate) const NONE: Roles = Roles(&[]);

    /// The roles `roles`.
    #[must_use]
    pub(crate) const fn of(roles: &'static [Role]) -> Roles {
        todo!()
    }

    /// Whether any role of `held` is one of these.
    #[must_use]
    pub fn admit(self, held: &[Role]) -> bool {
        todo!()
    }
}

/// Who a connection to a host speaks for, as its runtime names the session it runs in. A front end makes one from its runtime, or reads one from a client's line; only [`Caller::among`] reads it, and no caller compares with another.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Caller(Calling);

/// A caller as its runtime names it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Calling {
    /// A person outside any session.
    #[default]
    Person,
    /// A session that holds no launch name, by the id its runtime gave it.
    Session(SessionId),
    /// A session locked strictly to a bound worker identity (such as `EnvSessionSide`).
    Bound {
        /// The bound worker session id.
        id: SessionId,
        /// Optional launch name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<SessionName>,
    },
    /// A session a job launched under `name`, by the id its runtime gave it when it gave one.
    Launched {
        /// The id its runtime gave it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<SessionId>,
        /// The name the job launched it under.
        name: SessionName,
    },
}

impl Caller {
    /// The session this process runs in, as `runtime` names it: bound worker-only whenever `runtime.is_worker_only()`, launched whenever it has a launch name, a session by its id alone, and a person outside any session with neither.
    #[must_use]
    pub fn of(runtime: &dyn SessionSide) -> Caller {
        todo!()
    }

    /// The session `id`, by its id alone, used when an external orchestrator or test targets a specific bound worker.
    #[must_use]
    pub fn worker(id: &SessionId) -> Caller {
        todo!()
    }

    /// The session `id` a job launched as `name`, as a test names a launched session.
    #[cfg(feature = "fake")]
    #[must_use]
    pub fn launched(id: &SessionId, name: &SessionName) -> Caller {
        todo!()
    }

    /// The runtime session id of this caller, if known.
    #[cfg(feature = "fake")]
    #[must_use]
    pub(crate) fn id(&self) -> Option<&SessionId> {
        todo!()
    }

    /// Whether this caller is an explicitly bound external worker.
    pub(crate) fn is_bound(&self) -> bool {
        todo!()
    }

    /// What the caller is among `sessions`, one list of a job's sessions: the session it holds, a launch it does not hold, or a person's session; the one lookup of a caller, which every front end and every host reads.
    pub fn among<S: ListedSession>(&self, sessions: impl IntoIterator<Item = S>) -> Among<S> {
        todo!()
    }

    /// Whether it is `session`: by the id where both know it, else by the launch name.
    fn is(&self, session: &impl ListedSession) -> bool {
        todo!()
    }
}

/// A session one list of a job's sessions holds: the job's record, or the crew of its host.
pub trait ListedSession {
    /// The name the job launched it under.
    fn launched_as(&self) -> &SessionName;
    /// The id its runtime gave it, once its launch gave it back.
    fn runtime_id(&self) -> Option<&SessionId>;
    /// The kind of session the job launched it as.
    fn kind(&self) -> SessionKind;
}

/// What a caller is among one list of a job's sessions. Only [`Caller::among`] makes one.
#[derive(Clone, Debug)]
pub struct Among<S> {
    lookup: Lookup<S>,
    /// The id the caller gives, kept where the list holds it as a launch with no id yet.
    gives: Option<SessionId>,
}

/// What a lookup found.
#[derive(Clone, Debug)]
enum Lookup<S> {
    /// The list holds it.
    Held(S),
    /// A launch named it, and the list does not hold it: a worker its host holds in no seat yet.
    Unrecorded,
    /// No caller launched it, and the list does not hold it: a person's session.
    Unlaunched,
}

impl<S: ListedSession> Among<S> {
    /// What the caller is to its job, internal to this module.
    fn part(&self) -> Option<JobPart> {
        todo!()
    }

    /// Whether the caller is a worker its host holds in a seat.
    #[cfg(feature = "fake")]
    #[must_use]
    pub(crate) fn is_seated(&self) -> bool {
        todo!()
    }

    /// Whom the caller speaks as in a choice, an answer or a run, and whose events its feed prints; none for a worker or an unrecorded launch.
    #[must_use]
    pub fn speaker(&self) -> Option<Speaker> {
        todo!()
    }

    /// The listed session the host holds in a seat that the caller is, with how it hands its task back; none for a session with a person's tools or an unlisted caller.
    #[must_use]
    pub fn seated(&self) -> Option<(&S, Returns)> {
        todo!()
    }

    /// The listed launch the caller is, which the list holds by its launch name with no id yet, with the id the caller gives; none for any other caller.
    #[must_use]
    pub fn unbound(&self) -> Option<(&S, &SessionId)> {
        todo!()
    }

    /// Maps the listed session when the lookup found one, or returns `otherwise()` when none was listed.
    #[must_use]
    pub fn listed_or<T>(&self, listed: impl FnOnce(&S) -> T, otherwise: impl FnOnce() -> T) -> T {
        todo!()
    }

    /// A launch named the caller and the list does not hold it, so a later look may find it.
    fn unrecorded(&self) -> bool {
        todo!()
    }
}

/// What a session's host answers of whether it holds the session in a seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatAnswer {
    /// It holds the session in a seat.
    Held,
    /// It holds the session in none.
    Unheld,
    /// No host answered: none runs, it restarts, it was slow, or its socket failed.
    Unheard,
}

/// What a session is to its job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobPart {
    /// A worker its host holds in a seat, which hands its task back this way.
    Worker(Returns),
    /// A session with a person's tools, which speaks as this.
    Person(Speaker),
}

impl JobPart {
    /// A person's session, which no job launched.
    const PERSON: JobPart = JobPart::Person(Speaker::Person);

    /// Whether its host holds it in a seat.
    fn seated(self) -> bool {
        todo!()
    }

    /// How it hands its task back through a base tool, or none for a session with a person's tools.
    fn returns(self) -> Option<Returns> {
        todo!()
    }

    /// Whom it speaks as, or none for a worker.
    fn speaker(self) -> Option<Speaker> {
        todo!()
    }
}

/// The kind of a session a job launched, as its record names it, whose facts the protocol states. What it is to its job only a lookup reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionKind(LaunchKind);

/// The kinds of session a job launches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Is)]
#[serde(rename_all = "snake_case")]
#[is(facts = KindFacts)]
enum LaunchKind {
    /// A worker of a tile.
    Worker,
    /// The job's reader of an edit.
    Reader,
    /// The job's reviewer.
    Reviewer,
    /// The job's supervisor, which works in the job's checkout.
    Supervisor,
}

impl SessionKind {
    /// A worker of a tile.
    pub const WORKER: SessionKind = SessionKind(LaunchKind::Worker);
    /// The job's reader of an edit.
    pub const READER: SessionKind = SessionKind(LaunchKind::Reader);
    /// The job's reviewer.
    pub const REVIEWER: SessionKind = SessionKind(LaunchKind::Reviewer);
    /// The job's supervisor, which works in the job's checkout.
    pub const SUPERVISOR: SessionKind = SessionKind(LaunchKind::Supervisor);

    /// What a session of the kind may do.
    #[must_use]
    pub fn access(self) -> Access {
        todo!()
    }

    /// How a session of the kind hands its task back through a base tool, which the end of its turn is owed: the one answer the host's launches, briefs and wakes and a front end's hook read; none for a kind with a person's tools.
    #[must_use]
    pub fn returns(self) -> Option<Returns> {
        todo!()
    }

    /// Whether its job parks it when the session that served its host ends, so a later host wakes it on its task.
    fn parks(self) -> bool {
        todo!()
    }
}

/// What each kind of session states.
#[facts(of = LaunchKind)]
trait KindFacts: Is<LaunchKind> {
    /// What it is to its job.
    const PART: JobPart;
    /// What it may do.
    const ACCESS: Access;
    /// Whether its job parks it when the session that served its host ends.
    const PARKS: bool;
}

/// One row per kind of session, each column a fact of [`KindFacts`].
macro_rules! kinds {
    ($($kind:ident: $part:expr, $access:ident, $parks:literal;)*) => {$(
        impl KindFacts for launch_kind::$kind {
            const PART: JobPart = $part;
            const ACCESS: Access = Access::$access;
            const PARKS: bool = $parks;
        }
    )*};
}

kinds! {
    Worker: JobPart::Worker(Returns::Result), EditsWorktree, true;
    Reader: JobPart::Worker(Returns::Read), ReadsWorktree, false;
    Reviewer: JobPart::Worker(Returns::Review), ReadsCheckout, false;
    Supervisor: JobPart::Person(Speaker::Supervisor), EditsCheckout, false;
}

/// A session a job launched, as the job's record lists it: each launch under way and each session its host holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobSession {
    name: SessionName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<SessionId>,
    kind: SessionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dir: Option<PathBuf>,
}

impl JobSession {
    /// The session the job launched under `name` as a `kind`, in its own checkout `dir`, or none for one that works in the job's checkout, with the id its runtime gave it once the launch gave it back.
    #[must_use]
    pub fn launched(
        name: SessionName,
        kind: SessionKind,
        dir: Option<PathBuf>,
        id: Option<SessionId>,
    ) -> JobSession {
        todo!()
    }

    /// The id its runtime gave it, once the launch gave it back.
    #[must_use]
    pub fn id(&self) -> Option<&SessionId> {
        todo!()
    }

    /// Whether its job parks it when the session that served its host ends.
    #[must_use]
    pub fn parks(&self) -> bool {
        todo!()
    }

    /// The ids of those of `sessions` its job parks, once their launches gave them.
    #[must_use]
    pub fn workers(sessions: &[JobSession]) -> Vec<SessionId> {
        todo!()
    }

    /// The record of active sessions inside `.fairbanks/`.
    const FILE: &str = "sessions.json";

    /// Reads the sessions record of the job at `root`; empty when no record reads.
    fn read_all(root: &Path) -> Vec<JobSession> {
        todo!()
    }

    /// Writes the sessions record of the job `claim` holds, whole.
    fn write_all(claim: &Claim, sessions: &[JobSession]) -> Result<(), Error> {
        todo!()
    }
}

/// A session a job's record lists, with the job.
#[derive(Clone, Debug)]
struct OnRecord {
    job: Resolved,
    session: JobSession,
}

impl ListedSession for OnRecord {
    fn launched_as(&self) -> &SessionName {
        todo!()
    }

    fn runtime_id(&self) -> Option<&SessionId> {
        todo!()
    }

    fn kind(&self) -> SessionKind {
        todo!()
    }
}

/// Where a caller belongs and what it is there, as the lookup found it among the records of the jobs a front end knows. Only [`UserDir::home`] makes one.
#[derive(Clone, Debug)]
pub struct Home {
    found: Among<OnRecord>,
    /// The checkout that holds the directory of a caller no launch named.
    checkout: Option<Resolved>,
}

impl Home {
    /// The checkout whose host serves the caller.
    #[must_use]
    pub fn root(&self) -> Option<&Resolved> {
        todo!()
    }

    /// A launch named the caller and no job's record lists it yet, so a later look may find it.
    #[must_use]
    pub fn unrecorded(&self) -> bool {
        todo!()
    }

    /// Whom the caller speaks as in a choice, an answer or a run, and whose events its feed prints; none for a worker or an unrecorded launch.
    #[must_use]
    pub fn speaker(&self) -> Option<Speaker> {
        todo!()
    }

    /// How the caller hands its task back through a base tool; none for a session with a person's tools or an unrecorded launch.
    #[must_use]
    pub fn returns(&self) -> Option<Returns> {
        todo!()
    }

    /// Whether the caller speaks as its job's supervisor.
    #[must_use]
    pub fn is_supervisor(&self) -> bool {
        todo!()
    }
}

/// Which host modes a person's session currently holds (served or joined), tracked independently so mixed multi-job sessions keep all applicable roles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostedModes {
    /// Whether this session holds any host at all (served or joined).
    pub any: bool,
    /// Whether this session serves an `in_session` host.
    pub in_session: bool,
    /// Whether this session serves an `external` host.
    pub external: bool,
}

impl Home {
    /// The roles it holds now, which pick its tools: a worker's while its host holds it in a seat, whoever launched it, and while no host answers a worker; none once its host no longer holds a worker; a person's or the supervisor's otherwise, and always while it holds a host (`hosting`) and is no worker, with [`Role::Serves`] for an `in_session` host it serves and [`Role::Orchestrates`] for an `external` host it serves. `ask` asks the host whether it holds the session in a seat, only when the answer counts.
    #[must_use]
    pub fn roles(&self, hosting: HostedModes, ask: impl FnOnce() -> SeatAnswer) -> Vec<Role> {
        todo!()
    }
}

/// Where a job stands to a front end that holds no host of it, read with no host in hand.
#[derive(Debug)]
pub enum JobStanding {
    /// A host answers on its socket, reached as the caller.
    Served(HostClient),
    /// No host answers, and its claim says it restarts on a new build.
    Restarting,
    /// No host answers, and the session that served its host ended with its workers parked.
    Parked,
    /// No host runs.
    Idle,
    /// Its socket failed for a reason other than no listener, or another user's process serves it, so whether a host runs is not known.
    Unreached(Error),
}

impl JobStanding {
    /// The host's client when a host answers, `Ok(None)` when none answers, or `Err` when its socket failed.
    ///
    /// # Errors
    /// When the host's socket failed or another user serves it.
    pub fn client(self) -> Result<Option<HostClient>, Error> {
        todo!()
    }

    /// The host's client when a host answers, or `None` for any other standing.
    #[must_use]
    pub fn served(self) -> Option<HostClient> {
        todo!()
    }

    /// A borrow of the host's client when a host answers, or `None` for any other standing.
    #[must_use]
    pub fn served_ref(&self) -> Option<&HostClient> {
        todo!()
    }

    /// Whether a host is active (answering or restarting), `Ok(false)` when parked or idle, or `Err` when its socket failed.
    ///
    /// # Errors
    /// When the host's socket failed or another user serves it.
    pub fn is_active(self) -> Result<bool, Error> {
        todo!()
    }

    /// Where this unheld job stands, as a session's job listing reports it.
    #[must_use]
    pub fn as_job_host(&self) -> crate::views::JobHost {
        todo!()
    }
}

/// This machine's jobs as git, the claims and the jobs' records show them.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnDisk;

/// How far the end of the session that served a job's host got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ParkState {
    /// Its workers are recorded, and a step of the end may be left to do. A record with no state reads so.
    #[default]
    Parking,
    /// Every step of the end succeeded.
    Parked,
}

/// The workers a parked job's record lists, and whether the end that parked them is done.
#[derive(Default, Serialize, Deserialize)]
struct Parked {
    workers: Vec<SessionId>,
    #[serde(default)]
    state: ParkState,
}

impl Parked {
    /// The record of parked sessions inside `.fairbanks/`.
    const FILE: &str = "parked.json";

    /// Reads the record of the job at `root`, none when it is not parked.
    fn read(root: &Path) -> Option<Parked> {
        todo!()
    }

    /// Writes the record of the job `claim` holds, whole.
    fn write(claim: &Claim, workers: &[SessionId], state: ParkState) -> Result<(), Error> {
        todo!()
    }

    /// Whether the end it records is done, for exactly `workers`, in any order.
    fn done_for(&self, workers: &[SessionId]) -> bool {
        todo!()
    }
}

impl OnDisk {
    /// Who `caller`, working in `cwd`, is among the records of the job checkouts `jobs`, by [`Caller::among`], with the checkout that holds `cwd` for a caller no launch named. No directory takes part for a session a record lists.
    fn home(self, caller: &Caller, cwd: &Path, jobs: &[Resolved]) -> Home {
        todo!()
    }

    /// Where the job at `root` stands, reached as `caller`: a host on its socket, its claim's restart, its parked record, or none of these. The one way a front end reaches a host it does not serve.
    #[must_use]
    pub fn standing(&self, root: &Path, caller: Caller) -> JobStanding {
        todo!()
    }

    /// Reaches a host listening on an explicit Unix socket path `socket` as `caller`, without requiring a checkout registration.
    #[must_use]
    pub fn standing_at(&self, socket: &Path, caller: Caller) -> JobStanding {
        todo!()
    }

    /// The job checkouts of the repository that holds `dir`, the main one first: every checkout but a job's session worktrees.
    ///
    /// # Errors
    /// When no repository holds `dir`, or git fails.
    pub fn jobs(&self, dir: &Path) -> Result<Vec<Resolved>, Error> {
        todo!()
    }

    /// Takes the claim on the job checkout `root` for this process, once it is the root of a git checkout, or none while another process holds the claim. A folder that is no checkout's root is refused before anything is written in it.
    ///
    /// # Errors
    /// When no checkout holds `root`, `root` lies inside a checkout and is not its root, or the claim's file cannot be made.
    pub fn claim_checkout(&self, root: &Resolved) -> Result<Option<Claim>, Error> {
        todo!()
    }

    /// Takes the claim on the job checkout `root` for this process, binds its socket and has `hosts` start its host there in `mode`, paused when `paused`: the one way a front end serves a host, so the claim stays with the host and its socket. None while another process holds the claim or the socket.
    ///
    /// # Errors
    /// When `root` is no checkout's root, the claim's file or the socket cannot be made, or the host does not start.
    pub fn serve(
        &self,
        root: &Resolved,
        hosts: &dyn Hosts,
        mode: Option<HostMode>,
        paused: bool,
    ) -> Result<Option<StartedHost>, Error> {
        todo!()
    }

    /// Takes the claim on the job checkout `root`, binds at `socket` (or the checkout's default socket when `None`), and starts its host in `mode`.
    ///
    /// # Errors
    /// When `root` is no checkout's root, the claim's file or the socket cannot be made, or the host does not start.
    pub fn serve_at(
        &self,
        root: &Resolved,
        socket: Option<&Path>,
        hosts: &dyn Hosts,
        mode: Option<HostMode>,
        paused: bool,
    ) -> Result<Option<StartedHost>, Error> {
        todo!()
    }

    /// The sessions the record of the job at `root` lists; none when it has no record that reads.
    #[must_use]
    pub fn sessions(&self, root: &Path) -> Vec<JobSession> {
        todo!()
    }

    /// Writes the sessions of the job `claim` holds, as its host saves each launch before it runs and each id once the launch gives it.
    ///
    /// # Errors
    /// When the record cannot be written.
    pub fn record(&self, claim: &Claim, sessions: &[JobSession]) -> Result<(), Error> {
        todo!()
    }

    /// Records the job `claim` holds as parking `workers`, so a worker in a turn parks at its turn end. The end of the session is not done until [`OnDisk::finish_park`].
    ///
    /// # Errors
    /// When the record cannot be written.
    pub fn park(&self, claim: &Claim, workers: &[SessionId]) -> Result<(), Error> {
        todo!()
    }

    /// Records the job `claim` holds as parked with `workers`, once every step of the end of the session that served its host succeeded.
    ///
    /// # Errors
    /// When the record cannot be written.
    pub fn finish_park(&self, claim: &Claim, workers: &[SessionId]) -> Result<(), Error> {
        todo!()
    }

    /// Forgets that the job `claim` holds is parked, once a host goes on with it.
    ///
    /// # Errors
    /// When `parked.json` cannot be removed.
    pub fn unpark(&self, claim: &Claim) -> Result<(), Error> {
        todo!()
    }

    /// Whether the job at `root` parked the worker `session` when the session that served its host ended.
    #[must_use]
    pub fn parked_worker(&self, root: &Path, session: &SessionId) -> bool {
        todo!()
    }

    /// Whether the end of the session that served the host of the job at `root` is already done: its record says [`OnDisk::finish_park`] ran, for exactly the workers among `sessions`, in any order. [`OnDisk::unpark`] removes the record once a host takes the job up again. Only reads.
    #[must_use]
    pub fn already_parked(&self, root: &Path, sessions: &[JobSession]) -> bool {
        todo!()
    }
}

/// A per-session file a front end keeps in [`UserDir`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionFile {
    /// The JSON record of hosts a person's session reached, for its feed.
    ReachedHosts,
    /// The lock file held by a person's session's feed process.
    FeedLock,
}

/// Environment variable overriding the configured external orchestrator command.
const ORCHESTRATOR_ENV: &str = "FAIRBANKS_ORCHESTRATOR";

/// Non-empty command parsed from whitespace-separated words in [`ORCHESTRATOR_ENV`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct EnvCommand {
    program: String,
    args: Vec<String>,
}

impl EnvCommand {
    fn from_text(text: &str) -> Option<EnvCommand> {
        todo!()
    }

    fn command(&self, root: &Path) -> std::process::Command {
        todo!()
    }
}

/// Whitespace-separated command words read from [`ORCHESTRATOR_ENV`].
#[derive(Clone, Debug)]
struct OrchestratorEnv(Option<EnvCommand>);

impl fair_form::Format for OrchestratorEnv {
    type Fault = fair_form::Fault;

    fn read(raw: fair_form::Raw<'_>) -> Result<OrchestratorEnv, fair_form::Fault> {
        todo!()
    }
}

/// The directory of this machine's user that holds what a front end finds from any directory: a link to each job checkout a session reached, named for its job, which is this machine's list of jobs, and the files a front end keeps there for its sessions.
#[derive(Clone, Debug)]
pub struct UserDir {
    state: PathBuf,
    config: Option<PathBuf>,
    /// Value of `FAIRBANKS_ORCHESTRATOR` captured once when constructing [`UserDir::current`].
    orchestrator_env: Result<Option<OrchestratorEnv>, Error>,
}

impl UserDir {
    /// The directory of the user this process runs as.
    #[must_use]
    pub fn current() -> UserDir {
        todo!()
    }

    /// The state directory at `dir`, isolated from host user configuration and environment overrides.
    #[must_use]
    pub fn at(dir: PathBuf) -> UserDir {
        todo!()
    }

    /// Sets the user-level configuration directory (`local.toml` fallback) for test instances.
    #[cfg(feature = "fake")]
    #[must_use]
    pub fn with_config(mut self, dir: PathBuf) -> UserDir {
        todo!()
    }

    /// Sets an explicit `FAIRBANKS_ORCHESTRATOR` override for test instances.
    #[cfg(feature = "fake")]
    #[must_use]
    pub fn with_orchestrator_env(mut self, raw: &str) -> UserDir {
        todo!()
    }

    /// The external orchestrator command configured for `root`, checking `FAIRBANKS_ORCHESTRATOR`,
    /// `<root>/.fairbanks/local.toml`, `<main>/.fairbanks/local.toml`, and `<config>/local.toml`,
    /// returning a [`std::process::Command`] with `root` appended as the final argument.
    ///
    /// # Errors
    /// When `FAIRBANKS_ORCHESTRATOR` did not decode as UTF-8, git cannot inspect `root`, or a
    /// checked `local.toml` file is invalid.
    pub fn orchestrator(&self, root: &Path) -> Result<Option<std::process::Command>, Error> {
        todo!()
    }

    /// Who `caller`, working in `cwd`, is among the jobs this directory links: a front end's one answer of who a caller is.
    #[must_use]
    pub fn home(&self, caller: &Caller, cwd: &Path) -> Home {
        todo!()
    }

    /// The file `file` a front end keeps here for the session `session`, named by a digest of its id, so its processes in any directory find it.
    #[must_use]
    pub fn session_file(&self, session: &SessionId, file: SessionFile) -> PathBuf {
        todo!()
    }

    /// The file `name` here.
    fn file(&self, name: &str) -> PathBuf {
        todo!()
    }

    /// Removes the files a front end held here whose processes ended.
    pub fn sweep(&self) {
        todo!()
    }

    /// The link to the job checkout `root`.
    fn link(&self, root: &Resolved) -> PathBuf {
        todo!()
    }

    /// Links the job checkout `root`, so a front end in any directory finds it.
    ///
    /// # Errors
    /// When the directory or the link cannot be written.
    pub fn note(&self, root: &Resolved) -> Result<(), Error> {
        todo!()
    }

    /// Removes the link to the job checkout `root`, once its job has ended.
    pub fn forget_job(&self, root: &Resolved) {
        todo!()
    }

    /// Every linked folder that is the root of a git checkout, resolved, and every linked folder whose repository git cannot read. It removes a link once no folder is at its target, and keeps the link of a folder that reads as no checkout now.
    #[must_use]
    pub fn jobs(&self) -> Vec<Resolved> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launched_session_is_found_by_its_id_or_by_its_launch_name_until_its_job_records_one() {
        todo!()
    }

    #[test]
    fn user_dir_current_reads_xdg_state_home() {
        todo!()
    }

    /// A git repository made at `job`, resolved.
    fn git_job(job: &Path) -> Resolved {
        todo!()
    }

    #[test]
    fn a_job_link_stays_while_its_repository_does_not_open_and_goes_with_its_folder() {
        todo!()
    }

    #[test]
    fn a_job_folder_that_reads_as_no_checkout_is_left_out_and_keeps_its_link_until_it_goes() {
        todo!()
    }

    #[test]
    fn a_job_link_goes_once_a_file_stands_where_a_folder_of_its_path_was() {
        todo!()
    }

    #[test]
    fn unpark_reports_a_failed_removal() {
        todo!()
    }

    #[test]
    fn a_parked_record_with_no_state_is_not_done_until_it_is_finished() {
        todo!()
    }

    #[test]
    fn session_kind_access_matches_worktree_roles() {
        todo!()
    }

    fn command_words(cmd: &std::process::Command) -> Vec<String> {
        todo!()
    }

    #[test]
    fn user_dir_orchestrator_fake_builders_honor_env_precedence_and_isolation() {
        todo!()
    }

    #[test]
    fn user_dir_orchestrator_reads_xdg_config_and_env_override() {
        todo!()
    }
}
