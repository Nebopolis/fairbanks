//! The stdio MCP server every session runs. Who the session is comes from
//! the protocol's one answer, by the id and launch name its runtime gave it,
//! and its roles, which pick its tools, from the protocol's one rule over
//! that answer and its host's: a session its host holds in a seat works,
//! whoever launched it, and a person's session that holds no seat drives or
//! supervises. A session whose runtime hands it a launch name is a worker
//! from its first call: until a job's record lists it, each call looks it up
//! again and says no host holds it yet, and it never gets a person's tools.
//!
//! When a new build replaces the binary, the server execs it between
//! requests, on the same stdin and stdout. The new process takes back what
//! the old one held and tells the client its tools changed.

use std::io::Write;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use fair_agent::SessionId;
use fair_base::{CrateWords, Fails as _, Failure, JobHash, Resolved};
use fair_form::{Fault, Format, Json, Raw};
use fair_os::{Disk, NextLine, WakingLines};
use fair_protocol::calls::{self, Call as _, Connection, HostCall as _, Served};
use fair_protocol::views::{JobHost, JobsInReach, ListedJob};
use fair_protocol::{
    CallRefused, Caller, EventId, HOLDS_WAIT, Home, HostClient, HostMode, HostSide, HostSocket,
    HostedModes, JobStanding, OnDisk, Role, SeatAnswer, StartedHost, UserDir,
};
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::feed::{self, HostReached};
use crate::restart::Swap;
use crate::tools::{self, CallTarget, Called, Definition, Dispatched, JobRef, Outcome};
use crate::words::{self, ServerTold, Unserved};
use crate::{Error, Plugin};

/// How often an idle server whose stdin is a socket checks for a new build.
pub(crate) const IDLE_CHECK: Duration = Duration::from_secs(2);

/// How often a held `tools/call` emits a `notifications/progress` tick when the client gave a progress token.
const PROGRESS_EVERY: Duration = Duration::from_secs(15);

/// The newest legacy (initialize-handshake) protocol revision this server speaks.
const PROTOCOL: &str = "2025-11-25";
const PROTOCOLS: [&str; 3] = [PROTOCOL, "2025-06-18", "2025-03-26"];

/// How many times a restarted server tries to take back the host's claim, which a child the old process forked may hold for a moment.
const RECLAIM_TRIES: u32 = 50;
const RECLAIM_PAUSE: Duration = Duration::from_millis(100);

/// How long an external orchestrator launcher may run to ensure a job's host is serving.
const ORCHESTRATOR_WAIT: Duration = Duration::from_secs(30);
/// How many times `start` retries connecting after an orchestrator launcher exits 0.
const ORCHESTRATOR_CONNECT_TRIES: u32 = 30;
const ORCHESTRATOR_CONNECT_PAUSE: Duration = Duration::from_millis(100);

/// What a server carries across the exec onto a new build; a field a later build adds takes its default, so an older build's carry still reads.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Carry {
    /// The client finished the initialize handshake.
    initialized: bool,
    /// Every host this session held.
    jobs: Vec<CarriedHost>,
}

/// How a session held a host, as a restart carries it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Hosting {
    /// It served the host, in the mode it ran.
    Served { paused: bool, mode: HostMode },
    /// It joined the host another session serves.
    Joined,
}

/// One host a session held, as a restart carries it: the host it reached and how it held it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CarriedHost {
    #[serde(flatten)]
    reached: HostReached,
    hold: Hosting,
}

impl std::str::FromStr for Carry {
    type Err = Error;

    /// The carry the `--carry` argument holds.
    fn from_str(text: &str) -> Result<Carry, Error> {
        todo!()
    }
}

impl std::fmt::Display for Carry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl Carry {
    /// The arguments that start a server with this carry.
    fn args(&self) -> Vec<String> {
        todo!()
    }

    /// The arguments a new build is checked with: a carry with every part set.
    fn probe() -> Vec<String> {
        todo!()
    }
}

/// What the server knows of its session.
struct Session {
    /// Who this server's connections to a host speak for.
    caller: Caller,
    /// The id its runtime gave the session, which names its record.
    id: Option<SessionId>,
    /// Whether this server is locked strictly to a bound worker identity (`EnvSessionSide`).
    worker_only: bool,
    /// The server's working directory.
    cwd: PathBuf,
    /// Who the session is, as the last look found it; a launched session no record listed yet is looked up again.
    home: Mutex<Home>,
}

/// What one call found of its session: who it is, the roles that pick its tools, and where its job stood when the call asked its host whether it holds the session in a seat.
struct Look {
    home: Home,
    roles: Vec<Role>,
    /// Read only when the session's roles hung on its host's answer.
    host: Option<JobStanding>,
}

impl Look {
    /// The role the plugin's words to the session render for: its first, or while it holds none the one it holds when no host answers.
    fn role(&self) -> Role {
        todo!()
    }

    /// The session works a task, so its calls go to its own job's host.
    fn works(&self) -> bool {
        todo!()
    }
}

/// A host this session serves: its socket, which holds the claim and marks when this process restarts on a new build, and the mode the host runs in.
struct ServedHost {
    socket: HostSocket,
    mode: HostMode,
}

/// How this session holds a host.
enum Holding {
    /// It serves the host.
    Served(ServedHost),
    /// It joined the host another session serves, which runs in `mode`.
    Joined { mode: HostMode },
}

/// A host this session serves or joined: its checkout, newest event when reached, its connection, and how it holds it.
struct Hosted {
    root: Resolved,
    after: Option<EventId>,
    service: Connection,
    holding: Holding,
}

impl Hosted {
    /// What the feed records of this host.
    fn reached(&self) -> HostReached {
        todo!()
    }

    /// The host this session serves, none for one it joined.
    fn served(&self) -> Option<&ServedHost> {
        todo!()
    }

    /// The mode this host runs in.
    fn mode(&self) -> HostMode {
        todo!()
    }

    /// A client finished the host this session serves.
    fn finished(&self) -> bool {
        todo!()
    }

    fn carried(&self) -> CarriedHost {
        todo!()
    }
}

/// Which host modes `held` holds, tracked independently so mixed `in_session` and `external` sessions keep all applicable roles.
fn hosting(held: &[Hosted]) -> HostedModes {
    todo!()
}

/// The `(in_session, external)` tool-list modes held by this session; transitions trigger `notifications/tools/list_changed`.
fn tool_modes(held: &[Hosted]) -> (bool, bool) {
    todo!()
}

/// Runs `then` while every served host is quiet, or not at all.
fn quiet_all(served: &[&Hosted], then: &mut dyn FnMut()) {
    todo!()
}

/// The server. Each tool call runs on a thread of its own, so a slow call holds no other: a call holds `state` only to read or change which hosts the session holds, and `starting` while it starts, joins or finishes one.
struct Server {
    user: UserDir,
    host: Arc<dyn HostSide>,
    runner: Arc<dyn fair_os::Runner>,
    inline_result_chars: Option<NonZeroU64>,
    arms_feed: CrateWords,
    session: Session,
    state: Mutex<State>,
    /// Held by the one start, join or finish under way.
    starting: Mutex<()>,
    /// Interval between `notifications/progress` ticks on held calls.
    progress_every: Duration,
}

/// What the server's calls change.
#[derive(Default)]
struct State {
    held: Vec<Hosted>,
    /// The client finished the initialize handshake.
    initialized: bool,
    /// The client has not yet heard its tools changed after a restart, an `in_session` or `external` host start/join/finish, or a look that found no record listing the session.
    owed: bool,
    /// The session's claim on its record of the hosts it holds, while it keeps one; the record goes with the claim.
    recorded: Option<feed::RecordClaim>,
}

/// Where messages go, with the tool calls under way, which hold a restart. A call ends as its reply is written, under the one lock.
struct Out<W> {
    writer: W,
    flying: usize,
}

type Output<W> = Mutex<Out<W>>;

/// A request's id, a number or a string, which its reply gives back as it came.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum RequestId {
    Number(i64),
    Text(String),
}

/// What every line holds beside its message: its id, none for a notification, and whether it calls a tool.
#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    id: Option<RequestId>,
    #[serde(default)]
    method: Option<Method>,
}

/// The one method whose message that does not read is still answered as its own.
#[derive(Deserialize)]
enum Method {
    #[serde(rename = "initialize")]
    Initialize,
    #[serde(rename = "tools/list")]
    ToolsList,
    #[serde(rename = "tools/call")]
    ToolsCall,
    #[serde(rename = "ping")]
    Ping,
    #[serde(other)]
    Other,
}

/// A client's progress token from `tools/call` `_meta.progressToken`, echoed in `notifications/progress`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum ProgressToken {
    Number(i64),
    Text(String),
}

/// Optional `_meta` on a `tools/call` request.
#[derive(Deserialize)]
struct RequestMeta {
    #[serde(default, rename = "progressToken")]
    progress_token: Option<ProgressToken>,
}

/// What `tools/call` names: the tool's name and optional client `_meta`.
#[derive(Deserialize)]
struct ToolCall {
    #[serde(default, rename = "_meta")]
    meta: Option<RequestMeta>,
    name: String,
}

/// A `notifications/progress` message emitted while a held `tools/call` runs.
#[derive(Serialize)]
struct ProgressNotification<'a> {
    jsonrpc: &'static str,
    method: &'static str,
    params: ProgressParams<'a>,
}

/// Parameters of `notifications/progress`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressParams<'a> {
    progress_token: &'a ProgressToken,
    progress: u64,
}

/// A message this server reads, by its method, with its parameters read into the method's type; a method whose parameters it does not read takes any or none.
#[derive(Deserialize)]
#[serde(tag = "method", content = "params")]
#[expect(
    dead_code,
    reason = "the parameters of a method the server reads none of are stepped over"
)]
enum RpcMessage {
    #[serde(rename = "initialize")]
    Initialize(Option<Initialize>),
    #[serde(rename = "ping")]
    Ping(Option<IgnoredAny>),
    #[serde(rename = "tools/list")]
    ToolsList(Option<IgnoredAny>),
    #[serde(rename = "tools/call")]
    ToolsCall(ToolCall),
    #[serde(rename = "notifications/initialized")]
    Initialized(Option<IgnoredAny>),
}

/// What `initialize` asks.
#[derive(Deserialize)]
struct Initialize {
    #[serde(rename = "protocolVersion")]
    protocol_version: Option<String>,
}

/// One line of input: its envelope, its message or why the message does not read, and the line, which a tool call's arguments read from once its name picks their type.
struct Incoming {
    id: Option<RequestId>,
    method: Option<Method>,
    message: Result<RpcMessage, Fault>,
    line: Vec<u8>,
}

/// A line is a JSON-RPC message; its envelope reads whatever its message holds, so a message that does not read is still answered by its id.
impl Format for Incoming {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Incoming, Fault> {
        todo!()
    }
}

/// A reply, as one JSON-RPC line.
#[derive(Serialize)]
struct Reply<T> {
    jsonrpc: &'static str,
    id: Option<RequestId>,
    #[serde(flatten)]
    answer: Answer<T>,
}

/// A reply's result, or its error.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Answer<T> {
    Result(T),
    Error(RpcError),
}

/// A JSON-RPC error.
#[derive(Serialize)]
struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    /// A line that is no JSON-RPC message.
    fn parse() -> RpcError {
        todo!()
    }

    /// A method the server does not answer: `server/discover` among them, whose error makes the client fall back to initialize.
    fn unanswered(why: &Fault) -> RpcError {
        todo!()
    }

    /// A known method whose parameters do not read.
    fn invalid_params(why: &Fault) -> RpcError {
        todo!()
    }
}

/// The reply to the request `id`.
fn reply<T>(id: Option<RequestId>, answer: Result<T, RpcError>) -> Reply<T> {
    todo!()
}

/// A notification the server sends.
#[derive(Serialize)]
struct Notification {
    jsonrpc: &'static str,
    method: &'static str,
}

/// The notice that the session's tools changed.
const TOOLS_CHANGED: Notification = Notification {
    jsonrpc: "2.0",
    method: "notifications/tools/list_changed",
};

/// What `initialize` answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Initialized {
    protocol_version: &'static str,
    capabilities: Capabilities,
    server_info: ServerInfo,
    instructions: String,
}

#[derive(Serialize)]
struct Capabilities {
    tools: ToolsCapability,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolsCapability {
    list_changed: bool,
}

#[derive(Serialize)]
struct ServerInfo {
    name: &'static str,
    version: &'static str,
}

/// What `tools/list` answers.
#[derive(Serialize)]
struct ToolsListed {
    tools: Vec<Definition>,
}

/// What `ping` answers: nothing.
#[derive(Serialize)]
struct Pong {}

/// Writes one message as one line.
fn write_line(out: &mut Out<impl Write>, message: &impl Serialize) -> Result<(), Error> {
    todo!()
}

fn lock<W>(output: &Output<W>) -> MutexGuard<'_, Out<W>> {
    todo!()
}

/// Writes one message.
fn send(output: &Output<impl Write>, message: &impl Serialize) -> Result<(), Error> {
    todo!()
}

/// Serves MCP over newline-delimited JSON-RPC until `input` ends, then waits for the calls under way. A read that times out is an idle moment, when the server may restart.
pub(crate) fn serve(
    plugin: Plugin,
    cwd: &Path,
    carry: Option<Carry>,
    input: WakingLines,
    output: impl Write + Send,
) -> Result<(), Error> {
    todo!()
}

/// Serves MCP with a chosen interval for `notifications/progress` on held calls.
pub(crate) fn serve_with(
    plugin: Plugin,
    cwd: &Path,
    carry: Option<Carry>,
    mut input: WakingLines,
    output: impl Write + Send,
    progress_every: Duration,
) -> Result<(), Error> {
    todo!()
}

impl Server {
    fn state(&self) -> MutexGuard<'_, State> {
        todo!()
    }

    /// Who the session is now: a launched session no record listed yet is looked up again among the jobs this machine's user links, and kept once found.
    fn home_now(&self) -> Home {
        todo!()
    }

    /// Answers each line of `input` as it comes. Before the first read and at each read that times out, the server is idle.
    fn serve<'s, W: Write + Send>(
        &'s self,
        scope: &'s thread::Scope<'s, '_>,
        input: &mut WakingLines,
        output: &'s Output<W>,
        swap: &mut Option<Box<dyn Swap>>,
    ) -> Result<(), Error> {
        todo!()
    }

    /// Answers one line of input, unless it needs no reply. A tool call is answered on a thread of its own.
    fn answer<'s, W: Write + Send>(
        &'s self,
        scope: &'s thread::Scope<'s, '_>,
        line: Result<Incoming, Fault>,
        output: &'s Output<W>,
    ) -> Result<(), Error> {
        todo!()
    }

    /// Runs one `tools/call` on a thread of its own, emitting `notifications/progress` while it runs when the client gave a progress token.
    fn spawn_call<'s, W: Write + Send>(
        &'s self,
        scope: &'s thread::Scope<'s, '_>,
        id: Option<RequestId>,
        token: Option<ProgressToken>,
        called: Called,
        output: &'s Output<W>,
    ) {
        todo!()
    }

    /// The notice that the session's tools changed, once it is owed and a refetch would read the whole list.
    fn owed(&self) -> Option<Notification> {
        todo!()
    }

    /// Runs while no request comes: tells the client its tools changed once that is owed, and restarts on a new build when nothing would be cut off. `mid_line` when part of a request came and its rest has not.
    fn idle(
        &self,
        mid_line: bool,
        output: &Output<impl Write>,
        swap: &mut Option<Box<dyn Swap>>,
    ) -> Result<(), Error> {
        todo!()
    }

    /// Execs the new build. A server that serves hosts waits until every one is quiet, and marks their claims so workers know to call again.
    fn restart(&self, swap: &mut dyn Swap) {
        todo!()
    }

    fn carry(&self) -> Carry {
        todo!()
    }

    /// Takes back what the process this one replaced held.
    fn resume(&self, carry: Carry) {
        todo!()
    }

    /// Serves the host again, or joins it, trying for a moment while the claim is still held.
    fn reclaim(&self, carried: &CarriedHost) -> Result<(), Error> {
        todo!()
    }

    /// Whether a refetch of the tool list reads the session's whole list. A worker's list needs its host, which may still be restarting, and a launched session's needs the job that recorded it.
    fn tools_settled(&self) -> bool {
        todo!()
    }

    /// What `initialize` answers: the protocol revision `asked` when this server speaks it, else its newest.
    fn initialize(&self, asked: Option<&str>) -> Initialized {
        todo!()
    }

    /// The host of `root`, as this session reaches it where it stands; none when none answers.
    fn connect(&self, root: &Resolved) -> Result<Option<HostClient>, Error> {
        todo!()
    }

    /// Who the session is and its roles, as the protocol's rule gives them, its host asked on every call whether it holds the session in a seat, so a worker the host forgets loses the worker tools at once; where its job stood when the host was asked comes with them. A look that finds no record listing the session owes its client a notice that its tools changed.
    fn look(&self) -> Look {
        todo!()
    }

    /// The session's tools: a worker's roles as its host gives them, or as the look found them while no host answers, and a person's as the look found them. A worker asks its host even while the host does not hold it yet, since that call is how a launch under way gives the host its id.
    fn tool_list(&self) -> Vec<Definition> {
        todo!()
    }

    /// Runs one tool call, as the request read it, for the session as its look finds it now.
    fn tool_call(&self, called: &Called) -> Outcome {
        todo!()
    }

    /// Runs one tool of a person's session: on this server, or on the job it names.
    fn person(&self, look: &Look, called: &Called) -> Result<Outcome, Error> {
        todo!()
    }

    /// The answer to a `check` that names no job and no worker, from a session in a project below the top of its host's checkout, whose design the host does not read; `None` for every other call, which the host answers.
    fn check_below(&self, called: &Called, roles: &[Role]) -> Option<Outcome> {
        todo!()
    }

    /// The checkouts of the hosts this session holds, read under the state's lock and used after it.
    fn held_roots(&self) -> Vec<Resolved> {
        todo!()
    }

    /// Drops the hosts this session served that a client finished.
    fn prune(&self) {
        todo!()
    }

    /// Drops the hosts this session joined that no longer run, so a call that names no job counts the jobs that go on. One that restarts or is parked is kept, and so is one whose socket fails, which may run.
    fn let_go_ended(&self) {
        todo!()
    }

    /// Drops the hosts `kept` does not hold for, and records the rest where that changed them.
    fn keep(&self, kept: impl Fn(&Hosted) -> bool) {
        todo!()
    }

    /// Records the hosts this session holds, for its feed, under its claim on the record. A session that holds none keeps no record, and one whose record another live server holds writes none.
    fn record(&self, state: &mut State) {
        todo!()
    }

    /// The jobs in reach of the server's directory: those of the repository that holds it, else of each repository directly under it, else of each checkout a session reached.
    fn around(&self) -> Vec<Resolved> {
        todo!()
    }

    /// The job checkout a `job` argument names: a job hash among the hosts this session holds (`held`) and the jobs in reach, or a path inside one of the job checkouts of the repository that holds that path.
    fn resolve(&self, held: &[Resolved], job: &JobRef) -> Result<Resolved, ServerTold> {
        todo!()
    }

    /// The held host a tool acts on, with its connection and whether this session serves it in external mode: the named job's, or the one host this session holds. Git reads the name with no lock held.
    fn find_held(&self, job: Option<&JobRef>) -> Result<(Resolved, Connection, bool), ServerTold> {
        todo!()
    }

    fn jobs(&self, role: Role) -> Outcome {
        todo!()
    }

    fn hold_and_tell(&self, held: Hosted, told: &ServerTold, role: Role) -> Outcome {
        todo!()
    }

    fn start(&self, job: Option<&JobRef>, asked_mode: Option<HostMode>, role: Role) -> Outcome {
        todo!()
    }

    /// Starts or joins `root` when the caller omitted `mode`: joins an already-running host, else
    /// delegates to a configured external orchestrator, else claims the host locally in default mode.
    fn start_default(&self, root: &Resolved, role: Role) -> Result<(Hosted, ServerTold), Outcome> {
        todo!()
    }

    /// Runs the configured external orchestrator `command` for `root`, waits briefly for `.fairbanks/host.sock`
    /// to answer, and joins the started host as a supervising client.
    fn launch_orchestrator(
        &self,
        root: &Resolved,
        command: std::process::Command,
        role: Role,
    ) -> Result<Hosted, Outcome> {
        todo!()
    }

    /// Retires the job's workers through its host, which then stops, whichever session serves it. A session that does not hold the host joins it first, or starts a parked job's host paused, and lets it go again when finish fails.
    fn finish(&self, job: Option<&JobRef>, call: calls::Finish, role: Role) -> Outcome {
        todo!()
    }

    /// Serves the host of `root` in `mode`, or as the job last ran with none, or joins the one another session serves, and says which. None when the claim is held but no host answers.
    fn claim(
        &self,
        root: &Resolved,
        paused: bool,
        mode: Option<HostMode>,
        asked: Option<HostMode>,
    ) -> Result<Option<(Hosted, ServerTold)>, Error> {
        todo!()
    }

    /// Joins the host another session serves for `job`, or for the checkout that holds the session's directory when the session holds no host, and starts a parked job's host paused.
    fn join_served(
        &self,
        job: Option<&JobRef>,
        role: Role,
    ) -> Result<Option<(Resolved, Connection)>, Outcome> {
        todo!()
    }

    /// Joins its host when this session speaks as its job's supervisor, as after a respawn, whose feed would otherwise follow nothing.
    fn rejoin_as_supervisor(&self) {
        todo!()
    }

    /// Joins the host another session serves. None when none answers.
    fn join(&self, root: &Resolved) -> Result<Option<Hosted>, Error> {
        todo!()
    }
}

/// The host of `root` another session serves, joined through `client`, from its newest event.
fn joined(root: &Resolved, client: HostClient) -> Hosted {
    todo!()
}

/// Currently working bound worker session ids reported by a read-only `status` query on `service` (excluding warm idle seats).
fn working_workers(service: &Connection) -> Vec<SessionId> {
    todo!()
}

/// Runs one worker tool call on the host `look` found, or says why no host holds it: none answers, or the one it reached stopped.
fn worker_tool(look: &Look, worker_only: bool, called: &Called) -> Outcome {
    todo!()
}

/// The host connection `standing` holds, or the refusal when no host holds the session `home` finds as a worker.
fn unserved(
    home: &Home,
    standing: Option<&JobStanding>,
    role: Role,
) -> Result<Connection, Outcome> {
    todo!()
}

/// The newest event a host has raised, none when it has raised none or does not answer, so a feed reads from the start.
fn newest(service: &Connection) -> Option<EventId> {
    todo!()
}
