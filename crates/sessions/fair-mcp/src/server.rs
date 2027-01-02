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
    Active, CallRefused, Caller, EventId, HOLDS_WAIT, Home, HostClient, HostMode, HostSide,
    HostSocket, HostedModes, JobStanding, OnDisk, Role, SeatAnswer, StartAsk, StartedHost, UserDir,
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
    /// It served the host, in the mode it ran, on the deliverables it worked on.
    Served {
        paused: bool,
        mode: HostMode,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deliverables: Option<Active>,
    },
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
        let Json(carry) = Json::<Carry>::read_bytes(text.as_bytes())
            .map_err(|err| Error::Carried(fair_base::Foreign::new(err)))?;
        if carry
            .jobs
            .iter()
            .any(|job| job.reached.root.as_os_str().is_empty())
        {
            return Err(Error::Carried(fair_base::Foreign::new(
                fair_base::Unparsed::new("carried host root", ""),
            )));
        }
        Ok(carry)
    }
}

impl std::fmt::Display for Carry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = serde_json::to_string(self).map_err(|_| std::fmt::Error)?;
        f.write_str(&text)
    }
}

impl Carry {
    /// The arguments that start a server with this carry.
    fn args(&self) -> Vec<String> {
        vec!["mcp".into(), "--carry".into(), self.to_string()]
    }

    /// The arguments a new build is checked with: a carry with every part set.
    fn probe() -> Vec<String> {
        Carry {
            initialized: true,
            jobs: vec![
                CarriedHost {
                    reached: HostReached {
                        root: PathBuf::from("/"),
                        after: None,
                    },
                    hold: Hosting::Served {
                        paused: true,
                        mode: HostMode::InSession,
                        deliverables: Active::try_from(vec!["design".to_owned()]).ok(),
                    },
                },
                CarriedHost {
                    reached: HostReached {
                        root: PathBuf::from("/"),
                        after: None,
                    },
                    hold: Hosting::Served {
                        paused: false,
                        mode: HostMode::External,
                        deliverables: None,
                    },
                },
                CarriedHost {
                    reached: HostReached {
                        root: PathBuf::from("/"),
                        after: Some(EventId::FIRST),
                    },
                    hold: Hosting::Joined,
                },
            ],
        }
        .args()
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
        (self.roles.first().copied()).unwrap_or_else(|| words::role_of(&self.home))
    }

    /// The session works a task, so its calls go to its own job's host.
    fn works(&self) -> bool {
        self.roles.iter().any(|role| !tools::routes(*role))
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
    /// The deliverables the host works on.
    deliverables: WorksOn,
}

/// What a session knows of the deliverables a host works on.
enum WorksOn {
    /// The host did not say.
    Unsaid,
    /// The host said them, all where none.
    Said(Option<Active>),
}

impl Hosted {
    /// What the feed records of this host.
    fn reached(&self) -> HostReached {
        HostReached {
            root: self.root.to_path_buf(),
            after: self.after,
        }
    }

    /// The host this session serves, none for one it joined.
    fn served(&self) -> Option<&ServedHost> {
        match &self.holding {
            Holding::Served(served) => Some(served),
            Holding::Joined { .. } => None,
        }
    }

    /// The mode this host runs in.
    fn mode(&self) -> HostMode {
        match &self.holding {
            Holding::Served(served) => served.mode,
            Holding::Joined { mode } => *mode,
        }
    }

    /// Whether `asked` names deliverables other than those the host works on.
    fn works_on_other(&self, asked: Option<&Active>) -> bool {
        match &self.deliverables {
            WorksOn::Unsaid => false,
            WorksOn::Said(has) => asked.is_some_and(|asked| has.as_ref() != Some(asked)),
        }
    }

    /// The deliverables the host is known to be limited to.
    fn limited(&self) -> Option<Active> {
        match &self.deliverables {
            WorksOn::Unsaid => None,
            WorksOn::Said(has) => has.clone(),
        }
    }

    /// A client finished the host this session serves.
    fn finished(&self) -> bool {
        self.served().is_some_and(|served| served.socket.finished())
    }

    fn carried(&self) -> CarriedHost {
        let hold = match &self.holding {
            Holding::Served(served) => Hosting::Served {
                // A host that does not answer is ending, and starts again as it was saved.
                paused: (calls::Status {}.on(&self.service).answered())
                    .is_some_and(|status| status.slot.paused()),
                mode: served.mode,
                deliverables: self.limited(),
            },
            Holding::Joined { .. } => Hosting::Joined,
        };
        CarriedHost {
            reached: self.reached(),
            hold,
        }
    }
}

/// Which host modes `held` holds, tracked independently so mixed `in_session` and `external` sessions keep all applicable roles.
fn hosting(held: &[Hosted]) -> HostedModes {
    HostedModes {
        any: !held.is_empty(),
        in_session: (held.iter().filter_map(Hosted::served))
            .any(|served| served.mode.serves_step()),
        external: (held.iter().filter_map(Hosted::served)).any(|served| served.mode.is_external()),
    }
}

/// The `(in_session, external)` tool-list modes held by this session; transitions trigger `notifications/tools/list_changed`.
fn tool_modes(held: &[Hosted]) -> (bool, bool) {
    let modes = hosting(held);
    (modes.in_session, modes.external)
}

/// Runs `then` while every served host is quiet, or not at all.
fn quiet_all(served: &[&Hosted], then: &mut dyn FnMut()) {
    match served.split_first() {
        None => then(),
        Some((first, rest)) => {
            first.service.quiet(&mut || quiet_all(rest, &mut *then));
        }
    }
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
        let Json(Envelope { id, method }) = Json::read(raw)?;
        Ok(Incoming {
            id,
            method,
            message: Json::read(raw).map(|Json(message)| message),
            line: raw.bytes().to_vec(),
        })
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
        RpcError {
            code: -32700,
            message: "parse error".into(),
        }
    }

    /// A method the server does not answer: `server/discover` among them, whose error makes the client fall back to initialize.
    fn unanswered(why: &Fault) -> RpcError {
        RpcError {
            code: -32601,
            message: format!("method not found: {why}"),
        }
    }

    /// A known method whose parameters do not read.
    fn invalid_params(why: &Fault) -> RpcError {
        RpcError {
            code: -32602,
            message: format!("invalid params: {why}"),
        }
    }
}

/// The reply to the request `id`.
fn reply<T>(id: Option<RequestId>, answer: Result<T, RpcError>) -> Reply<T> {
    Reply {
        jsonrpc: "2.0",
        id,
        answer: match answer {
            Ok(result) => Answer::Result(result),
            Err(error) => Answer::Error(error),
        },
    }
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
    let mut text = serde_json::to_string(message)
        .map_err(|_| Error::Client(std::io::ErrorKind::InvalidData))?;
    text.push('\n');
    (out.writer.write_all(text.as_bytes())).map_err(|err| Error::Client(err.kind()))?;
    out.writer.flush().map_err(|err| Error::Client(err.kind()))
}

fn lock<W>(output: &Output<W>) -> MutexGuard<'_, Out<W>> {
    output.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes one message.
fn send(output: &Output<impl Write>, message: &impl Serialize) -> Result<(), Error> {
    write_line(&mut lock(output), message)
}

/// Serves MCP over newline-delimited JSON-RPC until `input` ends, then waits for the calls under way. A read that times out is an idle moment, when the server may restart.
pub(crate) fn serve(
    plugin: Plugin,
    cwd: &Path,
    carry: Option<Carry>,
    input: WakingLines,
    output: impl Write + Send,
) -> Result<(), Error> {
    serve_with(plugin, cwd, carry, input, output, PROGRESS_EVERY)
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
    let caller = plugin.caller();
    let cwd = Disk::real(cwd);
    let home = plugin.user.home(&caller, &cwd);
    let Plugin {
        user,
        host,
        runner,
        mut swap,
        inline_result_chars,
        arms_feed,
        runtime,
    } = plugin;
    let server = Server {
        user,
        host,
        runner,
        inline_result_chars,
        arms_feed,
        session: Session {
            caller,
            id: runtime.session(),
            worker_only: runtime.is_worker_only(),
            cwd,
            home: Mutex::new(home),
        },
        state: Mutex::default(),
        starting: Mutex::new(()),
        progress_every,
    };
    if let Some(carry) = carry {
        server.resume(carry);
    }
    server.rejoin_as_supervisor();
    if let Some(root) = server.home_now().root() {
        HostSocket::sweep(root);
    }
    server.user.sweep();
    let output = Mutex::new(Out {
        writer: output,
        flying: 0,
    });
    // The session's record of its hosts goes as the server drops its claim on it.
    thread::scope(|scope| server.serve(scope, &mut input, &output, &mut swap))
}

impl Server {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Who the session is now: a launched session no record listed yet is looked up again among the jobs this machine's user links, and kept once found.
    fn home_now(&self) -> Home {
        let mut home = (self.session.home.lock()).unwrap_or_else(PoisonError::into_inner);
        if home.unrecorded() {
            *home = self.user.home(&self.session.caller, &self.session.cwd);
        }
        home.clone()
    }

    /// Answers each line of `input` as it comes. Before the first read and at each read that times out, the server is idle.
    fn serve<'s, W: Write + Send>(
        &'s self,
        scope: &'s thread::Scope<'s, '_>,
        input: &mut WakingLines,
        output: &'s Output<W>,
        swap: &mut Option<Box<dyn Swap>>,
    ) -> Result<(), Error> {
        self.idle(false, output, swap)?;
        loop {
            match input
                .next_as::<Incoming>()
                .map_err(|err| Error::Client(err.kind()))?
            {
                NextLine::Line(line) => self.answer(scope, line, output)?,
                NextLine::Waited { mid_line } => self.idle(mid_line, output, swap)?,
                NextLine::Ended => return Ok(()),
            }
        }
    }

    /// Answers one line of input, unless it needs no reply. A tool call is answered on a thread of its own.
    fn answer<'s, W: Write + Send>(
        &'s self,
        scope: &'s thread::Scope<'s, '_>,
        line: Result<Incoming, Fault>,
        output: &'s Output<W>,
    ) -> Result<(), Error> {
        let Ok(Incoming {
            id,
            method,
            message,
            line,
        }) = line
        else {
            return send(output, &reply::<Pong>(None, Err(RpcError::parse())));
        };
        let message = match message {
            Ok(message) => message,
            // A notification that does not read needs no reply.
            Err(_) if id.is_none() => return Ok(()),
            Err(fault) => {
                if let Some(Method::ToolsCall) = method {
                    let role = words::role_of(&self.home_now());
                    let outcome = Outcome::refused(&fair_protocol::Error::misnamed(&fault), role);
                    return send(output, &reply(id, Ok(outcome.result())));
                }
                let rpc_err = match method {
                    Some(Method::Initialize | Method::ToolsList | Method::Ping) => {
                        RpcError::invalid_params(&fault)
                    }
                    _ => RpcError::unanswered(&fault),
                };
                return send(output, &reply::<Pong>(id, Err(rpc_err)));
            }
        };
        match message {
            RpcMessage::Initialized(_) => {
                self.state().initialized = true;
                Ok(())
            }
            // A request with no id is a notification, which gets no reply.
            _ if id.is_none() => Ok(()),
            RpcMessage::Initialize(asked) => {
                let asked = asked.and_then(|asked| asked.protocol_version);
                send(output, &reply(id, Ok(self.initialize(asked.as_deref()))))
            }
            RpcMessage::Ping(_) => send(output, &reply(id, Ok(Pong {}))),
            RpcMessage::ToolsList(_) => {
                let tools = self.tool_list();
                send(output, &reply(id, Ok(ToolsListed { tools })))
            }
            RpcMessage::ToolsCall(ToolCall { meta, name }) => {
                let called = Called::new(name, line);
                let token = meta.and_then(|meta| meta.progress_token);
                self.spawn_call(scope, id, token, called, output);
                Ok(())
            }
        }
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
        lock(output).flying += 1;
        scope.spawn(move || {
            let done = Arc::new((Mutex::new(false), Condvar::new()));
            let ticker = token.map(|token| {
                let done = Arc::clone(&done);
                let every = self.progress_every;
                scope.spawn(move || {
                    let (lock_done, wake) = &*done;
                    let mut progress = 0u64;
                    let mut finished = lock_done.lock().unwrap_or_else(PoisonError::into_inner);
                    while !*finished {
                        let (guard, timed) = wake
                            .wait_timeout(finished, every)
                            .unwrap_or_else(PoisonError::into_inner);
                        finished = guard;
                        if *finished {
                            break;
                        }
                        if timed.timed_out() {
                            progress += 1;
                            let note = ProgressNotification {
                                jsonrpc: "2.0",
                                method: "notifications/progress",
                                params: ProgressParams {
                                    progress_token: &token,
                                    progress,
                                },
                            };
                            if send(output, &note).is_err() {
                                break;
                            }
                        }
                    }
                })
            });
            let outcome = self.tool_call(&called);
            {
                let (lock_done, wake) = &*done;
                *lock_done.lock().unwrap_or_else(PoisonError::into_inner) = true;
                wake.notify_all();
            }
            if let Some(ticker) = ticker {
                let _ = ticker.join();
            }
            let answered = reply(id, Ok(outcome.result()));
            let owed = self.owed();
            let mut out = lock(output);
            out.flying -= 1;
            let written = write_line(&mut out, &answered).and_then(|()| match owed {
                Some(note) => write_line(&mut out, &note),
                None => Ok(()),
            });
            if let Err(err) = written {
                crate::warn(format_args!("a tool's reply was not written: {err}"));
            }
        });
    }

    /// The notice that the session's tools changed, once it is owed and a refetch would read the whole list.
    fn owed(&self) -> Option<Notification> {
        if !self.state().owed || !self.tools_settled() {
            return None;
        }
        std::mem::replace(&mut self.state().owed, false).then_some(TOOLS_CHANGED)
    }

    /// Runs while no request comes: tells the client its tools changed once that is owed, and restarts on a new build when nothing would be cut off. `mid_line` when part of a request came and its rest has not.
    fn idle(
        &self,
        mid_line: bool,
        output: &Output<impl Write>,
        swap: &mut Option<Box<dyn Swap>>,
    ) -> Result<(), Error> {
        self.prune();
        if let Some(note) = self.owed() {
            send(output, &note)?;
        }
        if mid_line || lock(output).flying > 0 {
            return Ok(());
        }
        let Some(swap) = swap.as_mut() else {
            return Ok(());
        };
        if swap.ready(&Carry::probe()) {
            self.restart(swap.as_mut());
        }
        Ok(())
    }

    /// Execs the new build. A server that serves hosts waits until every one is quiet, and marks their claims so workers know to call again.
    fn restart(&self, swap: &mut dyn Swap) {
        let args = self.carry().args();
        let state = self.state();
        let served: Vec<&Hosted> = (state.held.iter())
            .filter(|held| held.served().is_some())
            .collect();
        let mark = |restarting: bool| {
            for held in &served {
                let marked = (held.served()).map(|served| served.socket.mark_restart(restarting));
                if let Some(Err(err)) = marked {
                    crate::warn(format_args!(
                        "the claim on {} does not say whether its host restarts: {err}",
                        held.root.display()
                    ));
                }
            }
        };
        let mut failed = None;
        quiet_all(&served, &mut || {
            mark(true);
            failed = Some(swap.exec(&args));
            mark(false);
        });
        if let Some(err) = failed {
            crate::warn(format_args!(
                "could not restart on the new build, so this server keeps its old build: {err}"
            ));
        }
    }

    fn carry(&self) -> Carry {
        let state = self.state();
        Carry {
            initialized: state.initialized,
            jobs: (state.held.iter())
                .filter(|held| !held.finished())
                .map(Hosted::carried)
                .collect(),
        }
    }

    /// Takes back what the process this one replaced held.
    fn resume(&self, carry: Carry) {
        {
            let mut state = self.state();
            state.initialized = carry.initialized;
            state.owed = carry.initialized;
        }
        for carried in carry.jobs {
            if let Err(err) = self.reclaim(&carried) {
                crate::warn(format_args!(
                    "the restarted server did not take back the host at {}: {err}",
                    carried.reached.root.display()
                ));
            }
        }
        self.record(&mut self.state());
    }

    /// Serves the host again, or joins it, trying for a moment while the claim is still held.
    fn reclaim(&self, carried: &CarriedHost) -> Result<(), Error> {
        let gone = || Error::Gone;
        let root = &Disk::resolved(&carried.reached.root)?.ok_or_else(gone)?;
        let mut last = Error::Host(CallRefused::ClaimHeld.into());
        for _ in 0..RECLAIM_TRIES {
            let tried = match &carried.hold {
                Hosting::Served {
                    paused,
                    mode,
                    deliverables,
                } => {
                    let (paused, mode) = (*paused, *mode);
                    // A host that set its saved state aside has the choice from here alone.
                    let ask = StartAsk {
                        mode: Some(mode),
                        deliverables: deliverables.clone(),
                    };
                    self.claim(root, paused, ask, None)
                }
                .map(|claimed| claimed.map(|(held, _)| held)),
                Hosting::Joined => self.join(root),
            };
            match tried {
                Ok(Some(mut held)) => {
                    // The feed goes on from where the session first reached the host.
                    held.after = carried.reached.after;
                    self.state().held.push(held);
                    return Ok(());
                }
                Ok(None) => {}
                Err(err) => last = err,
            }
            thread::sleep(RECLAIM_PAUSE);
        }
        Err(last)
    }

    /// Whether a refetch of the tool list reads the session's whole list. A worker's list needs its host, which may still be restarting, and a launched session's needs the job that recorded it.
    fn tools_settled(&self) -> bool {
        let look = self.look();
        if look.home.unrecorded() {
            return false;
        }
        !look.works()
            || look
                .host
                .as_ref()
                .and_then(JobStanding::served_ref)
                .is_some()
    }

    /// What `initialize` answers: the protocol revision `asked` when this server speaks it, else its newest.
    fn initialize(&self, asked: Option<&str>) -> Initialized {
        let protocol_version = (PROTOCOLS.iter())
            .find(|known| Some(**known) == asked)
            .copied()
            .unwrap_or(PROTOCOL);
        Initialized {
            protocol_version,
            capabilities: Capabilities {
                tools: ToolsCapability { list_changed: true },
            },
            server_info: ServerInfo {
                name: "fairbanks",
                version: env!("CARGO_PKG_VERSION"),
            },
            instructions: words::instructions(&self.arms_feed),
        }
    }

    /// The host of `root`, as this session reaches it where it stands; none when none answers.
    fn connect(&self, root: &Resolved) -> Result<Option<HostClient>, Error> {
        Ok(OnDisk
            .standing(root, self.session.caller.clone())
            .client()?)
    }

    /// Who the session is and its roles, as the protocol's rule gives them, its host asked on every call whether it holds the session in a seat, so a worker the host forgets loses the worker tools at once; where its job stood when the host was asked comes with them. A look that finds no record listing the session owes its client a notice that its tools changed.
    fn look(&self) -> Look {
        let home = self.home_now();
        // Its client lists its tools again once a record lists it, and that list is how its host seats it and wakes it on its task.
        if home.unrecorded() {
            self.state().owed = true;
        }
        let hosting = hosting(&self.state().held);
        let mut host = None;
        let ask = || {
            let standing = match (self.session.worker_only, fair_protocol::host_socket_env()) {
                (true, Some(socket)) => {
                    Some(OnDisk.standing_at(&socket, self.session.caller.clone()))
                }
                _ => (home.root()).map(|root| OnDisk.standing(root, self.session.caller.clone())),
            };
            let holds = standing
                .as_ref()
                .and_then(JobStanding::served_ref)
                .and_then(|client| {
                    let asked = Connection::Socket(client.clone().with_timeout(HOLDS_WAIT));
                    calls::Holds {}.on(&asked).answered()
                });
            host = standing;
            match holds {
                Some(true) => SeatAnswer::Held,
                Some(false) => SeatAnswer::Unheld,
                None => SeatAnswer::Unheard,
            }
        };
        let mut roles = home.roles(hosting, ask);
        if roles.iter().any(|role| role.is_worker())
            && home.returns().is_none()
            && let Some(client) = host.as_ref().and_then(JobStanding::served_ref)
            && let Ok(authoritative) = (calls::Tools {}).on(&Connection::Socket(client.clone()))
        {
            roles = authoritative;
        }
        Look { home, roles, host }
    }

    /// The session's tools: a worker's roles as its host gives them, or as the look found them while no host answers, and a person's as the look found them. A worker asks its host even while the host does not hold it yet, since that call is how a launch under way gives the host its id.
    fn tool_list(&self) -> Vec<Definition> {
        let look = self.look();
        let asked = look
            .home
            .returns()
            .is_some()
            .then(|| look.host.as_ref().and_then(JobStanding::served_ref))
            .flatten()
            .and_then(|host| calls::Tools {}.on(&Connection::Socket(host.clone())).ok());
        let roles = asked.unwrap_or(look.roles);
        tools::list(&roles, &self.arms_feed, self.inline_result_chars)
    }

    /// Runs one tool call, as the request read it, for the session as its look finds it now.
    fn tool_call(&self, called: &Called) -> Outcome {
        let look = self.look();
        let role = look.role();
        if look.roles.is_empty() {
            return Outcome::refused(&Unserved::Dismissed, role);
        }
        if look.works() {
            return worker_tool(&look, self.session.worker_only, called);
        }
        self.prune();
        (self.person(&look, called)).unwrap_or_else(|err| Outcome::broke(&err, role))
    }

    /// Runs one tool of a person's session: on this server, or on the job it names.
    fn person(&self, look: &Look, called: &Called) -> Result<Outcome, Error> {
        let role = look.role();
        let roles = &look.roles;
        if let Some(read) = called.read_as::<calls::Finish>(roles) {
            let (_, args, target) = read.map_err(Error::Host)?;
            return Ok(self.finish(target.job.as_ref(), args, role));
        }
        if let Some(outcome) = self.check_below(called, roles) {
            return Ok(outcome);
        }
        let mut host = |target: &CallTarget| {
            let (_, service, served_external) = self
                .find_held(target.job.as_ref())
                .map_err(|told| Outcome::refused(&told, role))?;
            if !target.worker_scoped {
                return Ok(service);
            }
            if !served_external {
                if target.worker.is_some() {
                    return Err(Outcome::refused(
                        &fair_protocol::Error::from(CallRefused::NotExternal),
                        role,
                    ));
                }
                return Ok(service);
            }
            if let Some(worker) = target.worker.as_ref() {
                return Ok(service.with_caller(Caller::worker(worker)));
            }
            if called.name() == calls::Check::NAME {
                return Ok(service);
            }
            let active = working_workers(&service);
            match active.as_slice() {
                [] => Ok(service),
                [only] => Ok(service.with_caller(Caller::worker(only))),
                _ => Err(Outcome::refused(
                    &fair_protocol::Error::from(CallRefused::AmbiguousWorker(active)),
                    role,
                )),
            }
        };
        let mut served = |role: Role, call: Served, job: Option<&JobRef>| match call {
            Served::Jobs(_) => self.jobs(role),
            Served::Start(start) => {
                let ask = StartAsk {
                    mode: start.mode,
                    deliverables: start.deliverables,
                };
                self.start(job, ask, role)
            }
        };
        Ok(tools::dispatch(called, roles, &mut host, &mut served).outcome(called, role))
    }

    /// The answer to a `check` that names no job and no worker, from a session in a project below the top of its host's checkout, whose design the host does not read; `None` for every other call, which the host answers.
    fn check_below(&self, called: &Called, roles: &[Role]) -> Option<Outcome> {
        let (role, call, target) = called.read_as::<calls::Check>(roles)?.ok()?;
        if target.job.is_some() || target.worker.is_some() {
            return None;
        }
        let (root, service, _) = self.find_held(None).ok()?;
        // The task a serving session has under way is checked in its own workspace, by the host.
        let status = calls::Status {}.on(&service).answered()?;
        if status.mode.serves_step() && status.crew.iter().any(|member| member.task.is_some()) {
            return None;
        }
        match self.host.check_below(&root, &self.session.cwd, &call) {
            Ok(None) => None,
            Ok(Some(ran)) => Some(Outcome::said(&calls::Answered::Check(ran), role)),
            Err(err) => Some(Outcome::refused(&err, role)),
        }
    }

    /// The checkouts of the hosts this session holds, read under the state's lock and used after it.
    fn held_roots(&self) -> Vec<Resolved> {
        (self.state().held.iter())
            .map(|held| held.root.clone())
            .collect()
    }

    /// Drops the hosts this session served that a client finished.
    fn prune(&self) {
        self.keep(|held| !held.finished());
    }

    /// Drops the hosts this session joined that no longer run, so a call that names no job counts the jobs that go on. One that restarts or is parked is kept, and so is one whose socket fails, which may run.
    fn let_go_ended(&self) {
        let joined: Vec<Resolved> = (self.state().held.iter())
            .filter(|held| held.served().is_none())
            .map(|held| held.root.clone())
            .collect();
        let caller = &self.session.caller;
        let ended: Vec<Resolved> = (joined.into_iter())
            .filter(|root| matches!(OnDisk.standing(root, caller.clone()), JobStanding::Idle))
            .collect();
        self.keep(|held| held.served().is_some() || !ended.contains(&held.root));
    }

    /// Drops the hosts `kept` does not hold for, and records the rest where that changed them.
    fn keep(&self, kept: impl Fn(&Hosted) -> bool) {
        let mut state = self.state();
        let before = state.held.len();
        let before_mode = tool_modes(&state.held);
        state.held.retain(kept);
        if state.held.len() != before {
            if state.initialized && tool_modes(&state.held) != before_mode {
                state.owed = true;
            }
            self.record(&mut state);
        }
    }

    /// Records the hosts this session holds, for its feed, under its claim on the record. A session that holds none keeps no record, and one whose record another live server holds writes none.
    fn record(&self, state: &mut State) {
        // A process outside any session has no feed to record for.
        let Some(session) = self.session.id.as_ref() else {
            return;
        };
        if state.held.is_empty() {
            // The claim's drop removes the record.
            state.recorded = None;
            return;
        }
        let claim = match state.recorded.take() {
            Some(claim) => claim,
            None => match feed::own_record(&self.user, session) {
                Ok(Some(claim)) => claim,
                Ok(None) => {
                    crate::warn(format_args!(
                        "another live server of this session holds its feed's record, so the feed hears that server's hosts"
                    ));
                    return;
                }
                Err(err) => {
                    crate::warn(format_args!("the feed's record was not claimed: {err}"));
                    return;
                }
            },
        };
        let reached: Vec<HostReached> = (state.held.iter()).map(Hosted::reached).collect();
        if let Err(err) = feed::record(&claim, &reached) {
            crate::warn(format_args!(
                "the feed may not hear every host this session holds: {err}"
            ));
        }
        state.recorded = Some(claim);
    }

    /// The jobs in reach of the server's directory: those of the repository that holds it, else of each repository directly under it, else of each checkout a session reached.
    fn around(&self) -> Vec<Resolved> {
        let cwd = &self.session.cwd;
        if let Ok(jobs) = OnDisk.jobs(cwd) {
            return jobs;
        }
        let mut repos: Vec<PathBuf> = (Disk::list(cwd).ok().flatten())
            .unwrap_or_default()
            .into_iter()
            .map(|entry| entry.path().to_path_buf())
            .filter(|path| Disk::exists(&path.join(".git")))
            .collect();
        if repos.is_empty() {
            repos = (self.user.jobs().iter())
                .map(|job| job.to_path_buf())
                .collect();
        }
        repos.sort();
        let mut jobs: Vec<Resolved> = Vec::new();
        for job in repos
            .iter()
            .flat_map(|repo| OnDisk.jobs(repo).unwrap_or_default())
        {
            if !jobs.contains(&job) {
                jobs.push(job);
            }
        }
        jobs
    }

    /// The job checkout a `job` argument names: a job hash among the hosts this session holds (`held`) and the jobs in reach, or a path inside one of the job checkouts of the repository that holds that path.
    fn resolve(&self, held: &[Resolved], job: &JobRef) -> Result<Resolved, ServerTold> {
        let unknown = || ServerTold::UnknownJob(job.clone());
        match job {
            JobRef::Hash(hash) => {
                let named = |root: &&Resolved| JobHash::of(root) == *hash;
                if let Some(root) = held.iter().find(named) {
                    return Ok(root.clone());
                }
                (self.around().iter())
                    .find(named)
                    .cloned()
                    .ok_or_else(unknown)
            }
            JobRef::Path(path) => {
                let path = (Disk::resolved(&self.session.cwd.join(path)).ok().flatten())
                    .ok_or_else(unknown)?;
                let checkouts = OnDisk.jobs(&path).map_err(|_| unknown())?;
                checkouts
                    .into_iter()
                    .filter(|root| path.starts_with(&**root))
                    .max_by_key(|root| root.components().count())
                    .ok_or_else(unknown)
            }
        }
    }

    /// The held host a tool acts on, with its connection and whether this session serves it in external mode: the named job's, or the one host this session holds. Git reads the name with no lock held.
    fn find_held(&self, job: Option<&JobRef>) -> Result<(Resolved, Connection, bool), ServerTold> {
        let served_external = |held: &Hosted| {
            held.served()
                .is_some_and(|served| served.mode.is_external())
        };
        let Some(job) = job else {
            if self.held_roots().len() > 1 {
                self.let_go_ended();
            }
            let state = self.state();
            return match state.held.as_slice() {
                [] => Err(ServerTold::NotStarted),
                [one] => Ok((one.root.clone(), one.service.clone(), served_external(one))),
                held => Err(ServerTold::NameOne(
                    held.iter().map(|h| JobHash::of(&h.root)).collect(),
                )),
            };
        };
        let root = self.resolve(&self.held_roots(), job)?;
        let state = self.state();
        (state.held.iter())
            .find(|held| held.root == root)
            .map(|held| (root.clone(), held.service.clone(), served_external(held)))
            .ok_or_else(|| ServerTold::NotHeld(JobHash::of(&root)))
    }

    fn jobs(&self, role: Role) -> Outcome {
        let mut roots = self.around();
        for root in self.held_roots() {
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        if roots.is_empty() {
            return Outcome::refused(&ServerTold::NoJobs(self.session.cwd.clone()), role);
        }
        let holding: Vec<(Resolved, bool)> = (self.state().held.iter())
            .map(|held| (held.root.clone(), held.served().is_some()))
            .collect();
        let jobs: JobsInReach = roots
            .iter()
            .map(|root| {
                let host = match holding.iter().find(|(held, _)| held == root) {
                    Some((_, true)) => JobHost::ServedHere,
                    Some((_, false)) => JobHost::JoinedHere,
                    None => OnDisk.standing(root, Caller::default()).as_job_host(),
                };
                ListedJob::new(root, host)
            })
            .collect();
        Outcome::said(&ServerTold::Jobs(jobs), role)
    }

    fn hold_and_tell(&self, held: Hosted, told: &ServerTold, role: Role) -> Outcome {
        let mut state = self.state();
        let before_mode = tool_modes(&state.held);
        state.held.push(held);
        if state.initialized && tool_modes(&state.held) != before_mode {
            state.owed = true;
        }
        self.record(&mut state);
        Outcome::said(told, role)
    }

    fn start(&self, job: Option<&JobRef>, ask: StartAsk, role: Role) -> Outcome {
        let _starting = self.starting.lock().unwrap_or_else(PoisonError::into_inner);
        let given = match job {
            Some(JobRef::Path(path)) => Some(self.session.cwd.join(path)),
            Some(JobRef::Hash(_)) => None,
            None => Some(self.session.cwd.clone()),
        };
        if let Some(dir) = given.and_then(|dir| Disk::resolved(&dir).ok().flatten())
            && let Err(err) = OnDisk.no_project_below(&dir)
        {
            return Outcome::refused(&err, role);
        }
        let named = job.map(|job| self.resolve(&self.held_roots(), job));
        let root = match named {
            Some(Ok(root)) => root,
            Some(Err(told)) => return Outcome::refused(&told, role),
            None => match self.home_now().root() {
                Some(root) => root.clone(),
                None => {
                    return Outcome::refused(
                        &ServerTold::NoCheckout(self.session.cwd.clone()),
                        role,
                    );
                }
            },
        };
        let held = (self.state().held.iter())
            .find(|held| held.root == root)
            .map(|held| {
                let other = held.works_on_other(ask.deliverables.as_ref());
                let has = held.limited();
                (held.served().is_none(), other, has)
            });
        if let Some((joined_here, other_deliverables, deliverables)) = held {
            let told = ServerTold::AlreadyStarted {
                job: JobHash::of(&root),
                other_deliverables,
                deliverables,
            };
            let started = || Outcome::said(&told, role);
            if !joined_here {
                return started();
            }
            // A joined host that stopped leaves this session free to start it again.
            match OnDisk
                .standing(&root, self.session.caller.clone())
                .is_active()
            {
                Ok(true) => return started(),
                Err(err) => return Outcome::refused(&err, role),
                Ok(false) => {}
            }
            self.state().held.retain(|held| held.root != root);
        }
        let outcome = if let Some(mode) = ask.mode {
            match self.claim(&root, false, ask, Some(mode)) {
                Ok(Some((held, told))) => return self.hold_and_tell(held, &told, role),
                Ok(None) => Outcome::refused(&ServerTold::StartBusy, role),
                Err(err) => Outcome::broke(&err, role),
            }
        } else {
            match self.start_default(&root, ask.deliverables, role) {
                Ok((held, told)) => return self.hold_and_tell(held, &told, role),
                Err(outcome) => outcome,
            }
        };
        self.record(&mut self.state());
        outcome
    }

    /// Starts or joins `root` when the caller omitted `mode`: joins an already-running host, else
    /// delegates to a configured external orchestrator, else claims the host locally in default mode.
    fn start_default(
        &self,
        root: &Resolved,
        deliverables: Option<Active>,
        role: Role,
    ) -> Result<(Hosted, ServerTold), Outcome> {
        match OnDisk.standing(root, self.session.caller.clone()) {
            JobStanding::Served(client) => {
                if let Err(err) = self.user.note(root) {
                    return Err(Outcome::broke(&Error::Host(err), role));
                }
                let held = joined(root, client);
                let told = ServerTold::Joined {
                    job: JobHash::of(root),
                    root: root.to_path_buf(),
                    asked_mismatch: None,
                    other_deliverables: held.works_on_other(deliverables.as_ref()),
                    deliverables: held.limited(),
                };
                return Ok((held, told));
            }
            JobStanding::Restarting => return Err(Outcome::refused(&ServerTold::StartBusy, role)),
            JobStanding::Unreached(err) => return Err(Outcome::refused(&err, role)),
            JobStanding::Idle | JobStanding::Parked => {}
        }
        match self.user.orchestrator(root) {
            Ok(Some(mut command)) => {
                if let Some(active) = &deliverables {
                    let words: Vec<&str> = active.words().collect();
                    command.arg("--deliverables").arg(words.join(","));
                }
                let held = self.launch_orchestrator(root, command, role)?;
                let told = ServerTold::Orchestrated {
                    job: JobHash::of(root),
                    root: root.to_path_buf(),
                    other_deliverables: held.works_on_other(deliverables.as_ref()),
                    deliverables: held.limited(),
                };
                return Ok((held, told));
            }
            Ok(None) => {}
            Err(err) => return Err(Outcome::refused(&err, role)),
        }
        let ask = StartAsk {
            mode: Some(HostMode::default()),
            deliverables,
        };
        match self.claim(root, false, ask, None) {
            Ok(Some(started)) => Ok(started),
            Ok(None) => Err(Outcome::refused(&ServerTold::StartBusy, role)),
            Err(err) => Err(Outcome::broke(&err, role)),
        }
    }

    /// Runs the configured external orchestrator `command` for `root`, waits briefly for `.fairbanks/host.sock`
    /// to answer, and joins the started host as a supervising client.
    fn launch_orchestrator(
        &self,
        root: &Resolved,
        command: std::process::Command,
        role: Role,
    ) -> Result<Hosted, Outcome> {
        let end = self
            .runner
            .wait(fair_os::Run::new(command, ORCHESTRATOR_WAIT).leaving())
            .map_err(|err| Outcome::broke(&Error::Os(err), role))?;
        if !end.succeeded() {
            return Err(Outcome::refused(
                &ServerTold::OrchestratorRan(Box::new(end)),
                role,
            ));
        }
        for attempt in 0..ORCHESTRATOR_CONNECT_TRIES {
            if let Some(client) = self
                .connect(root)
                .map_err(|err| Outcome::broke(&err, role))?
            {
                self.user
                    .note(root)
                    .map_err(|err| Outcome::broke(&Error::Host(err), role))?;
                return Ok(joined(root, client));
            }
            if attempt + 1 < ORCHESTRATOR_CONNECT_TRIES {
                thread::sleep(ORCHESTRATOR_CONNECT_PAUSE);
            }
        }
        Err(Outcome::refused(&ServerTold::OrchestratorUnanswered, role))
    }

    /// Retires the job's workers through its host, which then stops, whichever session serves it. A session that does not hold the host joins it first, or starts a parked job's host paused, and lets it go again when finish fails.
    fn finish(&self, job: Option<&JobRef>, call: calls::Finish, role: Role) -> Outcome {
        let _starting = self.starting.lock().unwrap_or_else(PoisonError::into_inner);
        let (held, joined) = match self.find_held(job) {
            Ok((root, service, _)) => ((root, service), false),
            Err(told) => match self.join_served(job, role) {
                Ok(Some(held)) => (held, true),
                Ok(None) => return Outcome::refused(&told, role),
                Err(outcome) => return outcome,
            },
        };
        let (root, service) = held;
        let finished = call.on(&service);
        let mut state = self.state();
        if finished.is_ok() || joined {
            let before_mode = tool_modes(&state.held);
            state.held.retain(|held| held.root != root);
            if !joined && state.initialized && tool_modes(&state.held) != before_mode {
                state.owed = true;
            }
            self.record(&mut state);
        }
        match finished {
            Ok(finished) => {
                self.user.forget_job(&root);
                let told = ServerTold::Finished(JobHash::of(&root), Box::new(finished));
                Outcome::said(&told, role)
            }
            Err(err) => Outcome::refused(&err, role),
        }
    }

    /// Serves the host of `root` as `ask` says, each part it leaves out as the job last had it, or joins the one another session serves, and says which. None when the claim is held but no host answers.
    fn claim(
        &self,
        root: &Resolved,
        paused: bool,
        ask: StartAsk,
        asked: Option<HostMode>,
    ) -> Result<Option<(Hosted, ServerTold)>, Error> {
        let named = ask.deliverables.clone();
        let served = OnDisk.serve(root, self.host.as_ref(), ask, paused)?;
        self.user.note(root)?;
        if let Some(started) = served {
            let StartedHost {
                service,
                mode,
                deliverables,
                socket,
                after,
            } = started;
            let held = Hosted {
                root: root.clone(),
                after,
                service: Connection::Local(service, self.session.caller.clone()),
                holding: Holding::Served(ServedHost { socket, mode }),
                deliverables: WorksOn::Said(deliverables.clone()),
            };
            let told = ServerTold::Started {
                job: JobHash::of(root),
                root: root.to_path_buf(),
                mode,
                deliverables,
            };
            return Ok(Some((held, told)));
        }
        let Some(client) = self.connect(root)? else {
            return Ok(None);
        };
        let held = joined(root, client);
        let asked_mismatch = asked
            .filter(|asked| *asked != held.mode() || asked.serves_step() || asked.is_external());
        let told = ServerTold::Joined {
            job: JobHash::of(root),
            root: root.to_path_buf(),
            asked_mismatch,
            other_deliverables: held.works_on_other(named.as_ref()),
            deliverables: held.limited(),
        };
        Ok(Some((held, told)))
    }

    /// Joins the host another session serves for `job`, or for the checkout that holds the session's directory when the session holds no host, and starts a parked job's host paused.
    fn join_served(
        &self,
        job: Option<&JobRef>,
        role: Role,
    ) -> Result<Option<(Resolved, Connection)>, Outcome> {
        let refused = |told: &ServerTold| Outcome::refused(told, role);
        let held_roots = self.held_roots();
        let root = match (job, self.home_now().root()) {
            (Some(job), _) => (self.resolve(&held_roots, job)).map_err(|told| refused(&told))?,
            (None, Some(root)) if held_roots.is_empty() => root.clone(),
            (None, _) => return Ok(None),
        };
        let job = JobHash::of(&root);
        let held = match OnDisk.standing(&root, self.session.caller.clone()) {
            JobStanding::Served(client) => joined(&root, client),
            JobStanding::Restarting => return Err(refused(&ServerTold::FinishRestarting(job))),
            JobStanding::Idle => return Err(refused(&ServerTold::FinishNoHost(job))),
            JobStanding::Unreached(err) => return Err(Outcome::refused(&err, role)),
            JobStanding::Parked => {
                // A paused host wakes no parked worker, so finish retires them as they are.
                let claimed = (self.claim(&root, true, StartAsk::default(), None))
                    .map_err(|err| Outcome::broke(&err, role))?;
                let Some((held, _)) = claimed else {
                    return Err(refused(&ServerTold::FinishBusy));
                };
                held
            }
        };
        let service = held.service.clone();
        let mut state = self.state();
        state.held.push(held);
        self.record(&mut state);
        Ok(Some((root, service)))
    }

    /// Joins its host when this session speaks as its job's supervisor, as after a respawn, whose feed would otherwise follow nothing.
    fn rejoin_as_supervisor(&self) {
        let home = self.home_now();
        let Some(root) = home.root().filter(|_| home.is_supervisor()) else {
            return;
        };
        if !self.state().held.is_empty() {
            return;
        }
        if let Ok(Some(mut held)) = self.join(root) {
            held.after = None;
            let mut state = self.state();
            state.held.push(held);
            self.record(&mut state);
        }
    }

    /// Joins the host another session serves. None when none answers.
    fn join(&self, root: &Resolved) -> Result<Option<Hosted>, Error> {
        Ok(self.connect(root)?.map(|client| joined(root, client)))
    }
}

/// The host of `root` another session serves, joined through `client`, from its newest event.
fn joined(root: &Resolved, client: HostClient) -> Hosted {
    let service = Connection::Socket(client);
    let status = calls::Status {}.on(&service).answered();
    let mode = status
        .as_ref()
        .map_or(HostMode::Background, |status| status.mode);
    let deliverables = status.map_or(WorksOn::Unsaid, |status| WorksOn::Said(status.deliverables));
    let after = newest(&service);
    Hosted {
        root: root.clone(),
        after,
        service,
        holding: Holding::Joined { mode },
        deliverables,
    }
}

/// Currently working bound worker session ids reported by a read-only `status` query on `service` (excluding warm idle seats).
fn working_workers(service: &Connection) -> Vec<SessionId> {
    let Some(status) = calls::Status {}.on(service).answered() else {
        return Vec::new();
    };
    let mut workers: Vec<SessionId> = status
        .crew
        .into_iter()
        .filter(|member| member.task.is_some())
        .map(|member| member.session)
        .collect();
    if let Some(reader) = status.reading
        && !workers.contains(&reader)
    {
        workers.push(reader);
    }
    if let Some(reviewer) = status.reviewer
        && !workers.contains(&reviewer.id)
    {
        workers.push(reviewer.id);
    }
    workers
}

/// Runs one worker tool call on the host `look` found, or says why no host holds it: none answers, or the one it reached stopped.
fn worker_tool(look: &Look, worker_only: bool, called: &Called) -> Outcome {
    let role = look.role();
    let mut host = |_: &CallTarget| unserved(&look.home, look.host.as_ref(), role);
    let mut served = |role: Role, _: Served, _: Option<&JobRef>| {
        Outcome::refused(&ServerTold::UnknownTool(called.name().to_owned()), role)
    };
    match tools::dispatch(called, &look.roles, &mut host, &mut served) {
        Dispatched::Ran(role, Err(err)) if err.failure() == Failure::STOPPED => {
            let now = match (worker_only, fair_protocol::host_socket_env()) {
                (true, Some(socket)) => Some(OnDisk.standing_at(&socket, Caller::default())),
                _ => (look.home.root()).map(|root| OnDisk.standing(root, Caller::default())),
            };
            match unserved(&look.home, now.as_ref(), role) {
                Err(outcome) => outcome,
                Ok(_) => Outcome::broke(&Error::Host(err), role),
            }
        }
        dispatched => dispatched.outcome(called, role),
    }
}

/// The host connection `standing` holds, or the refusal when no host holds the session `home` finds as a worker.
fn unserved(
    home: &Home,
    standing: Option<&JobStanding>,
    role: Role,
) -> Result<Connection, Outcome> {
    if let Some(JobStanding::Served(client)) = standing {
        return Ok(Connection::Socket(client.clone()));
    }
    if home.unrecorded() {
        return Err(Outcome::refused(&Unserved::Unrecorded, role));
    }
    match standing {
        Some(JobStanding::Unreached(error)) => Err(Outcome::refused(error, role)),
        Some(JobStanding::Restarting) => Err(Outcome::refused(&Unserved::Restarting, role)),
        Some(JobStanding::Parked) => Err(Outcome::refused(&Unserved::Parked, role)),
        Some(JobStanding::Idle) | None => Err(Outcome::refused(&Unserved::NoHost, role)),
        Some(JobStanding::Served(_)) => unreachable!("handled above"),
    }
}

/// The newest event a host has raised, none when it has raised none or does not answer, so a feed reads from the start.
fn newest(service: &Connection) -> Option<EventId> {
    let events = (calls::Events { since: None }).on(service).answered();
    (events.unwrap_or_default().last()).map(fair_protocol::events::Event::id)
}
