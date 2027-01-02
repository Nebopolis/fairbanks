//! The plugin at its three entries, its server, its hooks and its feed, on a
//! scripted host, a scripted runtime and empty repositories on disk.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use fair_agent::{FakeSession, HookAnswer, PluginHook, SessionId, SessionName};
use fair_base::{Fails, Failure, JobHash, SaidFailure};
use fair_checkout::Claim;
use fair_form::{Format as _, Json, Whole};
use fair_os::{Disk, LinesOf, Scratch, WakingLines, WholeFile as _};
use fair_protocol::calls::{self, Connection, HostCall as _};
use fair_protocol::events::{Event, Fact, FeedItem, Question, Told};
use fair_protocol::prelude::{Said, TileKey};
use fair_protocol::{
    Active, Caller, EventId, FakeService, HostLock, HostMode, Hostless, HostlessTurn, Hosts,
    JobSession, JobStanding, OnDisk, Returns, Role, Service, SessionKind, StartAsk, StartedHost,
    UserDir,
};
use serde::Deserialize;

use crate::feed::Pace;
use crate::feed::{self, HostReached};
use crate::restart::Swap;
use crate::server::Carry;
use crate::words::{HookLine, Unserved, rendered};
use crate::{Error, FeedMarks, Plugin};

/// Words a test's party says.
#[derive(Debug)]
struct SaidWords(&'static str);

fair_base::error!(SaidWords: fair_base::Uncited {
    SaidWords(text) => [text(*text)],
});

impl Fails for SaidWords {
    fn failure(&self) -> Failure {
        Failure::IO
    }
}

/// How the test's runtime arms a person's feed.
const ARMS: SaidWords = SaidWords("The test runtime arms it.");

/// A directory in the temporary folder, canonicalized to match resolved checkout paths on macOS, removed on drop.
struct TempDir {
    _scratch: Scratch,
    path: PathBuf,
}

impl TempDir {
    fn new() -> TempDir {
        let scratch = Scratch::new().unwrap();
        let path = Disk::real(scratch.path());
        TempDir {
            _scratch: scratch,
            path,
        }
    }

    /// A new empty repository, which git and the claims see as a job's checkout.
    fn repo() -> TempDir {
        let dir = TempDir::new();
        let git = dir.path().join(".git");
        Disk::make_dir(&git.join("objects")).unwrap();
        Disk::make_dir(&git.join("refs")).unwrap();
        (git.join("HEAD")
            .write_whole(&Whole("ref: refs/heads/main\n".to_owned())))
        .unwrap();
        dir
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

/// A host side that serves one scripted host per checkout, starts each as the host does, and records each start.
#[derive(Default)]
struct Side {
    hosts: Mutex<BTreeMap<PathBuf, Arc<FakeService>>>,
    starts: Mutex<Vec<(Option<HostMode>, bool)>>,
    /// The deliverables each start asked for.
    asked_for: Mutex<Vec<Option<Active>>>,
    /// How many ends of a session that served hosts it heard.
    ended: AtomicUsize,
    /// Whether a start of a host fails.
    refuses: AtomicBool,
}

impl Side {
    /// The scripted host of the checkout `root`.
    fn host(&self, root: &Path) -> Arc<FakeService> {
        let mut hosts = self.hosts.lock().unwrap();
        Arc::clone(hosts.entry(Disk::real(root)).or_default())
    }

    fn starts(&self) -> Vec<(Option<HostMode>, bool)> {
        self.starts.lock().unwrap().clone()
    }
}

impl Hosts for Side {
    fn start(
        &self,
        lock: HostLock,
        ask: StartAsk,
        paused: bool,
    ) -> Result<StartedHost, fair_protocol::Error> {
        let StartAsk { mode, deliverables } = ask;
        if self.refuses.load(Ordering::SeqCst) {
            return Err(fair_protocol::CallRefused::ClaimHeld.into());
        }
        self.starts.lock().unwrap().push((mode, paused));
        self.asked_for.lock().unwrap().push(deliverables.clone());
        let fake = self.host(lock.claim().root());
        let mode = mode.unwrap_or_default();
        fake.set_mode(mode);
        fake.set_deliverables(deliverables.clone());
        let service: Arc<dyn Service> = fake.clone();
        let socket = lock.serve(Arc::clone(&service));
        let local = Connection::Local(Arc::clone(&service), Caller::default());
        let events = calls::Events { since: None }.on(&local).answered();
        let after = events.unwrap_or_default().last().map(Event::id);
        if paused {
            fake.pause(calls::Pause {});
        } else if !mode.serves_step() {
            fake.resume(calls::Resume {});
        }
        Ok(StartedHost {
            service,
            mode,
            deliverables,
            socket,
            after,
        })
    }

    /// Every folder but the top is a project below it, which the refusal names.
    fn check_below(
        &self,
        root: &Path,
        dir: &Path,
        _: &calls::Check,
    ) -> Result<Option<fair_protocol::views::CheckReply>, fair_protocol::Error> {
        let project = Disk::real(dir);
        if project == Disk::real(root) {
            return Ok(None);
        }
        let top = root.to_path_buf();
        Err(fair_protocol::CallRefused::NestedProject { project, top }.into())
    }
}

impl Hostless for Side {
    fn turn_ended(&self, _: &Path, _: &SessionId) -> Result<HostlessTurn, fair_protocol::Error> {
        Ok(HostlessTurn::Noted)
    }

    fn session_ended(&self, _: &[fair_base::Resolved]) -> Result<(), fair_protocol::Error> {
        self.ended.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// A machine: the user's directory and the host side the plugin starts hosts through.
struct Machine {
    home: TempDir,
    side: Arc<Side>,
}

impl Machine {
    fn new() -> Machine {
        Machine {
            home: TempDir::new(),
            side: Arc::new(Side::default()),
        }
    }

    fn home(&self) -> UserDir {
        UserDir::at(self.home.path().to_path_buf())
    }

    /// The plugin in the session `session`, launched under `name` when one is given.
    fn plugin(&self, session: &str, name: Option<&str>) -> Plugin {
        self.plugin_of(session, name, false)
    }

    /// The plugin in the session `session`, launched under `name` when one is given, whose end is a `/clear` when `replaced`.
    fn plugin_of(&self, session: &str, name: Option<&str>, replaced: bool) -> Plugin {
        let runtime = FakeSession::new(
            session.parse().ok(),
            name.and_then(|name| name.parse().ok()),
        )
        .replaced(replaced);
        self.plugin_with(runtime)
    }

    /// The plugin backed by the fake runtime `runtime`.
    fn plugin_with(&self, runtime: FakeSession) -> Plugin {
        Plugin::new(
            Arc::new(runtime),
            self.home(),
            Arc::clone(&self.side) as Arc<dyn fair_protocol::HostSide>,
            fair_base::OwnWords::words(&ARMS).widen(),
        )
        .with_swap(None)
    }

    /// Records that the job `claim` holds launched the session `name` as `kind`, by its id when the job knows it, and links the job for the plugin to find.
    fn launched(&self, claim: &Claim, name: &str, id: Option<&str>, kind: SessionKind) {
        let id = id.and_then(|id| id.parse::<SessionId>().ok());
        let session = JobSession::launched(name.parse::<SessionName>().unwrap(), kind, None, id);
        OnDisk.record(claim, &[session]).unwrap();
        self.home().note(claim.root()).unwrap();
    }
}

/// The claim on `root`, which only one holder takes at a time.
fn claim(root: &Path) -> Arc<Claim> {
    Arc::new(fair_checkout::take_claim(root).unwrap().unwrap())
}

/// A host the test serves on `root`'s socket, as another session would, with the claim it serves on.
fn serve(root: &Path, fake: &Arc<FakeService>) -> (fair_protocol::HostSocket, Arc<Claim>) {
    let claim = claim(root);
    let service: Arc<dyn Service> = fake.clone();
    let socket = HostLock::bind(Arc::clone(&claim))
        .unwrap()
        .unwrap()
        .serve(service);
    (socket, claim)
}

/// The server's output, which a [`Script`] waits on.
#[derive(Clone, Default)]
struct Output(Arc<(Mutex<Vec<u8>>, Condvar)>);

/// A message the server wrote or a client sent, read as the parts a test checks.
#[derive(Debug, Deserialize)]
struct Message {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    result: Option<Answer>,
    #[serde(default)]
    error: Option<Refusal>,
}

/// A reply's result.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[serde(default)]
    content: Vec<Content>,
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    tools: Vec<Listed>,
    #[serde(default)]
    protocol_version: Option<String>,
    #[serde(default)]
    instructions: Option<String>,
}

/// A part of a tool's result.
#[derive(Debug, PartialEq, Deserialize)]
struct Content {
    text: String,
}

/// A tool as a listing names it.
#[derive(Debug, PartialEq, Deserialize)]
struct Listed {
    name: String,
    description: String,
    #[serde(default, rename = "inputSchema")]
    input_schema: Option<ToolSchema>,
}

/// The parts of a tool's rendered JSON schema a test checks.
#[derive(Debug, Default, PartialEq, Deserialize)]
struct ToolSchema {
    #[serde(default)]
    required: Vec<String>,
    #[serde(default)]
    properties: BTreeMap<String, PropertySchema>,
}

/// One field of a rendered JSON schema.
#[derive(Debug, Default, PartialEq, Deserialize)]
struct PropertySchema {
    #[serde(default)]
    description: Option<String>,
    #[serde(default, rename = "const")]
    const_value: Option<String>,
    #[serde(default, rename = "anyOf")]
    any_of: Vec<PropertySchema>,
}

/// A reply's error.
#[derive(Debug, Deserialize)]
struct Refusal {
    code: i64,
}

/// The messages of `text`, each whole line read as one; a line that is no message is none.
fn messages_of(text: &[u8]) -> Vec<Option<Message>> {
    let mut lines = LinesOf::over(text);
    let mut read = Vec::new();
    while let Some(line) = lines.next_as::<Json<Message>>().unwrap() {
        read.push(line.ok().map(|Json(message)| message));
    }
    read
}

impl Output {
    /// How many replies to a request `text` holds.
    fn answered(text: &[u8]) -> usize {
        (messages_of(text).into_iter())
            .filter(|message| message.as_ref().is_some_and(|m| m.id.is_some()))
            .count()
    }

    /// Waits until `pred` holds on the written output, failing loudly if it does not arrive within 15 seconds.
    fn wait_until(&self, what: &str, pred: impl Fn(&[u8]) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        let (text, written) = &*self.0;
        let mut text = text.lock().unwrap();
        while !pred(&text) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "timed out waiting for {what}; messages so far: {:?}",
                messages_of(&text)
            );
            let (guard, _) = written.wait_timeout(text, left).unwrap();
            text = guard;
        }
    }

    /// Waits until it holds a reply to each of `requests`.
    fn wait_for(&self, requests: usize) {
        self.wait_until(&format!("{requests} replies"), |text| {
            Self::answered(text) >= requests
        });
    }

    fn messages(&self) -> Vec<Message> {
        let text = self.0.0.lock().unwrap();
        (messages_of(&text).into_iter())
            .map(Option::unwrap)
            .collect()
    }
}

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.0.lock().unwrap().extend_from_slice(buf);
        self.0.1.notify_all();
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Input whose reads return each chunk in turn, as a client that waits for each reply before it goes on. `None` is a read that times out, an idle moment.
struct Script {
    chunks: Vec<Option<String>>,
    sent: String,
    output: Output,
}

impl Script {
    /// Waits for the reply to each request sent.
    fn wait(&self) {
        let whole = (self.sent.split_inclusive('\n')).filter(|l| l.ends_with('\n'));
        self.output
            .wait_for(Output::answered(whole.collect::<String>().as_bytes()));
    }

    /// Gives the next chunk.
    fn give(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.chunks.is_empty() {
            return Ok(0);
        }
        match self.chunks.remove(0) {
            None => Err(ErrorKind::WouldBlock.into()),
            Some(chunk) => {
                buf[..chunk.len()].copy_from_slice(chunk.as_bytes());
                self.sent.push_str(&chunk);
                Ok(chunk.len())
            }
        }
    }
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.wait();
        self.give(buf)
    }
}

/// A request a test sends, as the wire text the server reads.
struct Request(String);

/// The request a client writes as `text`.
fn request(text: &str) -> Request {
    Request(text.to_owned())
}

fn line(request: &Request) -> String {
    format!("{}\n", request.0)
}

/// A call of the tool `name`, its arguments written as the JSON object `arguments`.
fn call(id: u64, name: &str, arguments: &str) -> Request {
    Request(format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{name}","arguments":{arguments}}}}}"#
    ))
}

fn list(id: u64) -> Request {
    Request(format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/list"}}"#
    ))
}

/// Serves `chunks` to `plugin` working in `cwd`, after what `carry` carried, and gives every message it wrote.
fn serve_script(
    plugin: Plugin,
    cwd: &Path,
    carry: Option<Carry>,
    chunks: Vec<Option<String>>,
) -> Vec<Message> {
    let output = Output::default();
    let script = Script {
        chunks,
        sent: String::new(),
        output: output.clone(),
    };
    plugin
        .serve(cwd, carry, WakingLines::over(script), output.clone())
        .unwrap();
    output.messages()
}

/// Serves `requests` to `plugin` working in `cwd`, one after another's reply.
fn run(plugin: Plugin, cwd: &Path, requests: &[Request]) -> Vec<Message> {
    serve_script(
        plugin,
        cwd,
        None,
        requests.iter().map(|r| Some(line(r))).collect(),
    )
}

fn result(reply: &Message) -> &Answer {
    reply.result.as_ref().unwrap()
}

fn text(reply: &Message) -> &str {
    &result(reply).content[0].text
}

fn failed(reply: &Message) -> bool {
    result(reply).is_error
}

fn names(reply: &Message) -> Vec<&str> {
    (result(reply).tools.iter())
        .map(|tool| tool.name.as_str())
        .collect()
}

/// What the plugin tells a worker it answers itself.
fn unserved(unserved: Unserved) -> String {
    rendered(&unserved, Role::Works(Returns::Result))
}

/// A new build that is always ready, whose exec fails and is recorded.
#[derive(Clone, Default)]
struct FakeSwap(Arc<Mutex<Vec<Carry>>>);

impl FakeSwap {
    fn execs(&self) -> Vec<Carry> {
        self.0.lock().unwrap().drain(..).collect()
    }
}

impl Swap for FakeSwap {
    fn ready(&mut self, args: &[String]) -> bool {
        args[2].parse::<Carry>().is_ok()
    }

    fn exec(&mut self, args: &[String]) -> Error {
        assert_eq!(args[..2], ["mcp", "--carry"]);
        self.0
            .lock()
            .unwrap()
            .push(args[2].parse::<Carry>().unwrap());
        Error::Client(std::io::ErrorKind::Other)
    }
}

/// A pace that ends the feed at its first wait.
struct Once;

impl Pace for Once {
    fn wait(&self) -> bool {
        false
    }
}

#[test]
fn the_handshake_falls_back_from_discover_to_initialize() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[
            request(r#"{"jsonrpc":"2.0","id":0,"method":"server/discover","params":{}}"#),
            request(
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
            ),
            request(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            request(
                r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}"#,
            ),
        ],
    );
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[0].error.as_ref().unwrap().code, -32601);
    let version = |reply: &Message| result(reply).protocol_version.clone().unwrap();
    assert_eq!(version(&replies[1]), "2025-06-18");
    assert_eq!(version(&replies[2]), "2025-11-25");
    // What a person's session does first is how its runtime arms the feed.
    let instructions = result(&replies[1]).instructions.as_deref().unwrap();
    let arms = ARMS.to_string();
    assert!(instructions.ends_with(&arms));
}

#[test]
fn a_persons_session_starts_the_host_before_any_other_tool_works() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[
            list(1),
            call(2, "status", "{}"),
            call(3, "start", "{}"),
            call(4, "answer", r#"{"id":"e1","text":"the first"}"#),
            call(5, "status", "{}"),
        ],
    );
    let start = &result(&replies[0]).tools[1];
    assert_eq!(start.name, "start");
    let arms = ARMS.to_string();
    assert!(start.description.ends_with(&arms));
    assert!(failed(&replies[1]) && text(&replies[1]).contains("Call start first"));
    assert!(!failed(&replies[2]), "{:?}", replies[2]);
    assert_eq!(text(&replies[3]), "Answered.");
    // Status names the layers a run takes.
    assert!(text(&replies[4]).contains("\"code\""));
    // The host cut its first change as it started, on its own rule.
    assert_eq!(machine.side.starts(), [(Some(HostMode::Background), false)]);
    let fake = machine.side.host(root.path());
    assert_eq!(fake.calls(), ["resume", "answer e1 the first by sup"]);
}

#[test]
fn a_job_whose_host_does_not_start_is_not_linked() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    machine.side.refuses.store(true, Ordering::SeqCst);
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[call(1, "start", "{}")],
    );
    assert!(failed(&replies[0]), "{:?}", replies[0]);
    assert_eq!(machine.home().jobs(), Vec::<fair_base::Resolved>::new());
}

#[test]
fn an_argument_that_does_not_read_as_its_type_is_refused() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[
            call(1, "start", "{}"),
            call(2, "status", r#"{"job":1}"#),
            call(3, "finish", r#"{"design":1}"#),
            call(4, "events", r#"{"since":"1"}"#),
            call(5, "answer", r#"{"id":1,"text":"the first"}"#),
            call(6, "answer", r#"{"id":"e1","text":"x","reverses":""}"#),
            call(
                7,
                "decide",
                r#"{"decides":{"event":{"id":"e1","choice":"maybe"}},"why":"it reads"}"#,
            ),
            call(8, "undo", r#"{"change":3}"#),
            call(9, "run", r#"{"layers":["code",1]}"#),
            call(10, "commit", r#"{"paths":["a.fair",1]}"#),
            call(11, "run", "{}"),
        ],
    );
    for reply in &replies[1..10] {
        assert!(failed(reply), "{reply:?}");
    }
    assert!(
        failed(&replies[10])
            && text(&replies[10])
                == fair_base::Plainly(&fair_protocol::Error::from(
                    fair_protocol::CallRefused::RunUnscoped
                ))
                .to_string(),
        "{:?}",
        replies[10]
    );
    // A refused call reaches no host.
    assert_eq!(machine.side.host(root.path()).calls(), ["resume"]);
}

#[test]
fn a_server_restarts_only_between_whole_requests_carrying_its_session() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let swap = FakeSwap::default();
    let plugin = machine
        .plugin("sup", None)
        .with_swap(Some(Box::new(swap.clone())));
    let replies = serve_script(
        plugin,
        root.path(),
        None,
        vec![
            Some(line(&request(
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            ))),
            Some(line(&request(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            ))),
            None,
            Some(line(&call(2, "start", "{}"))),
            None,
            Some("{\"jsonrpc\":".into()),
            None,
            Some(" \"2.0\", \"id\": 3, \"method\": \"ping\"}\n".into()),
            None,
        ],
    );
    let execs = swap.execs();
    // An exec at each of the five idle moments but the one with half a request read.
    assert_eq!(execs.len(), 4);
    assert_eq!(execs[0], Carry::default());
    let served: Carry = format!(
        r#"{{"initialized":true,"jobs":[{{"root":"{}","hold":{{"Served":{{"paused":false,"mode":"background"}}}},"after":"e1"}}]}}"#,
        root.path().display()
    )
    .parse()
    .unwrap();
    assert!(execs[2..].iter().all(|carry| *carry == served), "{execs:?}");
    // Each exec failed, so the server kept serving on its old build.
    assert_eq!(replies.len(), 3);
    assert!(!failed(&replies[1]));
    assert_eq!(result(&replies[2]), &Answer::default());
}

#[test]
fn a_server_that_serves_a_busy_host_waits_for_it_to_rest() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    machine.side.host(root.path()).set_busy(true);
    let swap = FakeSwap::default();
    let plugin = machine
        .plugin("sup", None)
        .with_swap(Some(Box::new(swap.clone())));
    serve_script(
        plugin,
        root.path(),
        None,
        vec![
            Some(line(&call(1, "start", "{}"))),
            None,
            Some(line(&request(
                r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            ))),
            None,
        ],
    );
    // Only the exec before start ran: the host was busy at every later idle moment.
    assert_eq!(swap.execs().len(), 1);
}

/// Input that sends `start`, then a review the host holds, then `status`, and lets the review go once `status` is answered.
struct SlowReview {
    step: usize,
    output: Output,
    release: Sender<()>,
}

impl Read for SlowReview {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.step += 1;
        let chunk = match self.step {
            1 => line(&call(1, "start", "{}")),
            2 => {
                self.output.wait_for(1);
                line(&call(2, "review", r#"{"of":{"rev":"HEAD"}}"#))
            }
            3 => line(&call(3, "status", "{}")),
            _ => {
                self.output.wait_for(2);
                let _ = self.release.send(());
                return Ok(0);
            }
        };
        buf[..chunk.len()].copy_from_slice(chunk.as_bytes());
        Ok(chunk.len())
    }
}

#[test]
fn a_slow_call_holds_no_other_call() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let release = machine.side.host(root.path()).hold_review();
    let output = Output::default();
    let input = SlowReview {
        step: 0,
        output: output.clone(),
        release,
    };
    let plugin = machine.plugin("sup", None);
    plugin
        .serve(root.path(), None, WakingLines::over(input), output.clone())
        .unwrap();
    let ids: Vec<Option<u64>> = output.messages().iter().map(|m| m.id).collect();
    // Status was answered while the review still ran, and the review was answered after.
    assert_eq!(ids, [Some(1), Some(3), Some(2)]);
}

#[test]
fn a_held_tool_call_with_a_progress_token_emits_progress_notifications() {
    struct ProgressReview {
        step: u8,
        output: Output,
        release: Sender<()>,
    }

    impl Read for ProgressReview {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.step += 1;
            let chunk = match self.step {
                1 => line(&call(1, "start", "{}")),
                2 => {
                    self.output.wait_for(1);
                    "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"review\",\"arguments\":{\"of\":{\"rev\":\"HEAD\"}},\"_meta\":{\"progressToken\":\"tok-7\"}}}\n".to_owned()
                }
                _ => {
                    // Wait until at least one progress notification is written before releasing.
                    self.output.wait_until("progress notification", |text| {
                        messages_of(text).iter().any(|m| {
                            m.as_ref().and_then(|m| m.method.as_deref())
                                == Some("notifications/progress")
                        })
                    });
                    let _ = self.release.send(());
                    return Ok(0);
                }
            };
            buf[..chunk.len()].copy_from_slice(chunk.as_bytes());
            Ok(chunk.len())
        }
    }

    let (machine, root) = (Machine::new(), TempDir::repo());
    let release = machine.side.host(root.path()).hold_review();
    let output = Output::default();
    let input = ProgressReview {
        step: 0,
        output: output.clone(),
        release,
    };
    let plugin = machine.plugin("sup", None);
    crate::server::serve_with(
        plugin,
        root.path(),
        None,
        WakingLines::over(input),
        output.clone(),
        std::time::Duration::from_millis(20),
    )
    .unwrap();
    let messages = output.messages();
    let reply_at = messages
        .iter()
        .position(|m| m.id == Some(2))
        .expect("review reply");
    let progress_indices: Vec<usize> = (messages.iter().enumerate())
        .filter_map(|(at, m)| (m.method.as_deref() == Some("notifications/progress")).then_some(at))
        .collect();
    assert!(!progress_indices.is_empty(), "{messages:?}");
    assert!(
        progress_indices.iter().all(|&at| at < reply_at),
        "progress notifications arrive only before the reply: {messages:?}"
    );
}

#[test]
fn a_restarted_server_takes_back_its_host_in_its_mode_and_says_its_tools_changed() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let carry: Carry = format!(
        r#"{{"initialized":true,"jobs":[{{"root":"{}","hold":{{"Served":{{"paused":true,"mode":"in_session"}}}},"after":null}}]}}"#,
        root.path().display()
    )
    .parse()
    .unwrap();
    let replies = serve_script(
        machine.plugin("sup", None),
        root.path(),
        Some(carry),
        [
            call(1, "status", "{}"),
            call(2, "answer", r#"{"id":"e1","text":"yes"}"#),
        ]
        .iter()
        .map(|r| Some(line(r)))
        .collect(),
    );
    // No initialize: the client hears the tools changed, and the host answers at once.
    assert_eq!(
        replies[0].method.as_deref(),
        Some("notifications/tools/list_changed")
    );
    assert!(text(&replies[1]).contains("\"paused\": true"));
    assert_eq!(text(&replies[2]), "Answered.");
    // The host came back paused, in the session, as it was.
    assert_eq!(machine.side.starts(), [(Some(HostMode::InSession), true)]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_restart_carries_each_host_whatever_bytes_its_checkouts_path_holds() {
    use std::os::unix::ffi::OsStrExt as _;

    let (machine, odd, plain) = (Machine::new(), TempDir::new(), TempDir::repo());
    let odd = odd.path().join(std::ffi::OsStr::from_bytes(b"odd\xff"));
    for part in ["objects", "refs"] {
        Disk::make_dir(&odd.join(".git").join(part)).unwrap();
    }
    (odd.join(".git/HEAD")
        .write_whole(&Whole("ref: refs/heads/main\n".to_owned())))
    .unwrap();
    let swap = FakeSwap::default();
    let plugin = (machine.plugin("sup", None)).with_swap(Some(Box::new(swap.clone())));
    let other = format!(r#"{{"job":"{}"}}"#, plain.path().display());
    let replies = serve_script(
        plugin,
        &odd,
        None,
        vec![
            Some(line(&call(1, "start", "{}"))),
            Some(line(&call(2, "start", &other))),
            None,
        ],
    );
    assert!(!failed(&replies[0]) && !failed(&replies[1]), "{replies:?}");
    let carried = swap.execs().pop().unwrap();

    let restarted = Machine::new();
    serve_script(restarted.plugin("sup", None), &odd, Some(carried), vec![]);
    assert_eq!(restarted.side.starts().len(), 2);
}

/// A script whose client's other session ends the host it serves before the last chunk.
struct EndsHost<H> {
    script: Script,
    host: Option<H>,
}

impl<H> Read for EndsHost<H> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.script.wait();
        if self.script.chunks.len() == 1 {
            self.host = None;
        }
        self.script.give(buf)
    }
}

#[test]
fn a_joined_job_that_ended_elsewhere_is_counted_no_more() {
    let (machine, ended, root) = (Machine::new(), TempDir::repo(), TempDir::repo());
    let start = |id: u64, root: &TempDir| {
        let job = root.path().display();
        Some(line(&call(id, "start", &format!(r#"{{"job":"{job}"}}"#))))
    };
    let status = |id: u64| Some(line(&call(id, "status", "{}")));
    let output = Output::default();
    let script = EndsHost {
        script: Script {
            chunks: vec![start(1, &ended), start(2, &root), status(3), status(4)],
            sent: String::new(),
            output: output.clone(),
        },
        host: Some(serve(ended.path(), &Arc::new(FakeService::default()))),
    };
    (machine.plugin("sup", None))
        .serve(root.path(), None, WakingLines::over(script), output.clone())
        .unwrap();
    let replies = output.messages();
    assert!(text(&replies[0]).contains("joined"), "{replies:?}");
    // Both hosts run, so a call names its job. Then one has ended.
    assert!(failed(&replies[2]), "{replies:?}");
    assert!(!failed(&replies[3]), "{replies:?}");
}

#[test]
fn a_session_that_works_here_steps_and_submits_the_seats_task() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[
            call(1, "start", r#"{"mode":"in_session"}"#),
            call(2, "step", "{}"),
            call(3, "submit", r#"{"summary":"wrote it"}"#),
            call(4, "design", r#"{"op":"show","node":"jobs.job"}"#),
        ],
    );
    assert!(text(&replies[0]).contains("Call step"));
    let step = text(&replies[1]);
    assert!(
        step.starts_with("Task t0. Do it yourself in the workspace /seat"),
        "{step}"
    );
    assert!(step.ends_with("Write the outputs."), "{step}");
    // The session hears that its task is handed back, with its own next call.
    assert_eq!(
        text(&replies[2]),
        "Submit 1 is in; its verdict follows. Call step."
    );
    // The design tool's call reaches the host directly.
    let design = text(&replies[3]);
    assert!(design.starts_with("design Show"), "{design}");
    // A host that works in the session cuts at its first step, not at start.
    assert_eq!(machine.side.starts(), [(Some(HostMode::InSession), false)]);
    let fake = machine.side.host(root.path());
    assert_eq!(fake.calls(), ["step", "submit wrote it", design]);
}

#[test]
fn finish_ends_the_job_and_stops_serving_the_host() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[
            call(1, "finish", "{}"),
            call(2, "start", "{}"),
            call(3, "finish", r#"{"design":"keep"}"#),
            call(4, "finish", r#"{"design":"drop"}"#),
            call(5, "status", "{}"),
        ],
    );
    assert!(text(&replies[0]).starts_with("No host runs for job"));
    assert!(failed(&replies[2]));
    assert!(!failed(&replies[3]));
    assert!(
        text(&replies[3]).ends_with("Retired 1 workers."),
        "{:?}",
        replies[3]
    );
    // The server no longer holds the host, so the next call needs a start.
    assert!(text(&replies[4]).contains("Call start first"));
    assert_eq!(
        machine.side.host(root.path()).calls(),
        ["resume", "finish drop"]
    );
    assert!(matches!(
        OnDisk.standing(root.path(), Caller::default()),
        JobStanding::Idle
    ));
}

#[test]
fn finish_ends_a_parked_job_through_a_paused_host_in_its_saved_mode() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let parking = claim(root.path());
    OnDisk
        .park(&parking, &["w1".parse::<SessionId>().unwrap()])
        .unwrap();
    drop(parking);
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[call(1, "finish", "{}")],
    );
    assert!(!failed(&replies[0]), "{:?}", replies[0]);
    // The host opened paused, in the mode its job saved, and woke no parked worker before it retired them.
    assert_eq!(machine.side.starts(), [(None, true)]);
    assert_eq!(machine.side.host(root.path()).calls(), ["pause", "finish"]);
}

#[test]
fn a_second_persons_session_joins_the_running_host() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let _served = serve(root.path(), &fake);
    let replies = run(
        machine.plugin("second", None),
        root.path(),
        &[call(1, "start", "{}"), call(2, "pause", "{}")],
    );
    assert!(text(&replies[0]).contains("joined"));
    assert_eq!(machine.side.starts(), []);
    assert_eq!(fake.calls(), ["pause"]);
}

#[test]
fn one_persons_session_reaches_the_hosts_of_two_jobs() {
    let (machine, own, other) = (Machine::new(), TempDir::repo(), TempDir::repo());
    let job = JobHash::of(&Disk::resolved(other.path()).unwrap().unwrap()).to_string();
    let answer = |text: &str, job: Option<&str>| match job {
        Some(job) => format!(r#"{{"id":"e1","text":"{text}","job":"{job}"}}"#),
        None => format!(r#"{{"id":"e1","text":"{text}"}}"#),
    };
    let replies = run(
        machine.plugin("sup", None),
        own.path(),
        &[
            call(1, "start", "{}"),
            call(
                2,
                "start",
                &format!(r#"{{"job":"{}"}}"#, other.path().display()),
            ),
            call(3, "answer", &answer("yes", None)),
            call(4, "answer", &answer("yes", Some(&job))),
            call(5, "finish", &format!(r#"{{"job":"{job}"}}"#)),
            call(6, "answer", &answer("no", None)),
        ],
    );
    assert!(text(&replies[1]).contains(&job));
    // With two hosts held, a tool names its job.
    assert!(failed(&replies[2]) && text(&replies[2]).contains(&job));
    assert_eq!(text(&replies[3]), "Answered.");
    assert!(!failed(&replies[4]));
    assert_eq!(text(&replies[5]), "Answered.");
    let calls = |root: &TempDir| machine.side.host(root.path()).calls();
    assert_eq!(calls(&own), ["resume", "answer e1 no by sup"]);
    assert_eq!(calls(&other), ["resume", "answer e1 yes by sup", "finish"]);
}

#[test]
fn a_worker_gets_the_worker_tools_and_reaches_the_host_by_its_launch_name() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let (_socket, held) = serve(root.path(), &fake);
    // The job has recorded the worker's launch, and not yet its id.
    machine.launched(&held, "w1", None, SessionKind::WORKER);
    let elsewhere = TempDir::new();
    let (notes, replies): (Vec<Message>, Vec<Message>) = run(
        machine.plugin(FakeService::WORKER, Some("w1")),
        elsewhere.path(),
        &[
            list(1),
            call(2, "brief", "{}"),
            call(3, "submit", r#"{"summary":"wrote it"}"#),
            call(4, "design", r#"{"op":"show","node":"jobs.job"}"#),
        ],
    )
    .into_iter()
    .partition(|message| message.method.is_some());
    // A worker's tools are one fixed set, so a new task changes none.
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(
        names(&replies[0]),
        [
            "brief", "check", "ties", "submit", "ask", "finding", "design"
        ]
    );
    // The brief says how the worker hands back, in the plugin's words, before its task.
    let brief = text(&replies[1]);
    assert!(
        brief.contains("call submit") && brief.ends_with("do the task"),
        "{brief}"
    );
    // Whether the result holds comes on the feed.
    assert!(
        text(&replies[2]).starts_with("Submit 1 is in."),
        "{:?}",
        replies[2]
    );
    let design = text(&replies[3]);
    assert!(design.starts_with("design Show"), "{design}");
    assert_eq!(fake.calls(), ["brief", "submit wrote it", design]);
}

#[test]
fn a_worker_that_lists_its_tools_before_its_host_holds_it_gets_the_worker_tools() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let (_socket, held) = serve(root.path(), &fake);
    // The job has recorded the worker's launch, and its host holds no session for it yet.
    machine.launched(&held, "w1", None, SessionKind::WORKER);
    fake.launch_under_way();
    let replies = run(
        machine.plugin(FakeService::WORKER, Some("w1")),
        root.path(),
        &[list(1), call(2, "brief", "{}")],
    );
    assert_eq!(
        names(&replies[0]),
        [
            "brief", "check", "ties", "submit", "ask", "finding", "design"
        ]
    );
    assert!(text(&replies[1]).ends_with("do the task"), "{replies:?}");
}

#[test]
fn a_worker_the_host_forgets_loses_the_worker_tools() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let (_socket, held) = serve(root.path(), &fake);
    machine.launched(&held, "w1", Some(FakeService::WORKER), SessionKind::WORKER);
    let worker = || machine.plugin(FakeService::WORKER, Some("w1"));
    assert!(names(&run(worker(), root.path(), &[list(1)])[0]).contains(&"brief"));
    fake.forget_worker();
    let replies = run(worker(), root.path(), &[list(1), call(2, "brief", "{}")]);
    assert_eq!(names(&replies[0]), Vec::<&str>::new());
    assert_eq!(text(&replies[1]), unserved(Unserved::Dismissed));
    assert_eq!(fake.calls(), Vec::<String>::new());
}

#[test]
fn a_worker_with_no_host_is_told_why_in_the_protocols_words() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let worker = || machine.plugin("w", Some("w1"));
    // No job lists the session yet.
    let replies = run(worker(), root.path(), &[list(1), call(2, "brief", "{}")]);
    assert_eq!(
        names(&replies[0]),
        [
            "brief", "check", "ties", "submit", "ask", "finding", "design"
        ]
    );
    assert_eq!(text(&replies[1]), unserved(Unserved::Unrecorded));
    // Its job lists it, and no host runs.
    let held = claim(root.path());
    machine.launched(&held, "w1", None, SessionKind::WORKER);
    drop(held);
    let replies = run(worker(), root.path(), &[list(1), call(2, "brief", "{}")]);
    assert_eq!(
        names(&replies[0]),
        [
            "brief", "check", "ties", "submit", "ask", "finding", "design"
        ]
    );
    assert_eq!(text(&replies[1]), unserved(Unserved::NoHost));
    // Its host restarts on a new build: the socket is gone, and the live claim says why.
    let fake = Arc::new(FakeService::default());
    let (socket, _held) = serve(root.path(), &fake);
    socket.mark_restart(true).unwrap();
    drop(socket);
    let replies = run(worker(), root.path(), &[call(1, "brief", "{}")]);
    assert_eq!(text(&replies[0]), unserved(Unserved::Restarting));
}

#[test]
fn a_worker_told_it_is_unrecorded_hears_its_tools_changed_once_its_host_holds_it() {
    /// A worker's client: it calls a tool before its job records it, waits through an idle moment, waits through another as its job records it, then lists its tools again.
    struct Recorded {
        step: usize,
        output: Output,
        record: Option<Box<dyn FnOnce() + Send>>,
    }

    impl Read for Recorded {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.step += 1;
            let chunk = match self.step {
                1 => line(&call(1, "brief", "{}")),
                2 => {
                    self.output.wait_for(1);
                    return Err(ErrorKind::WouldBlock.into());
                }
                3 => {
                    if let Some(record) = self.record.take() {
                        record();
                    }
                    return Err(ErrorKind::WouldBlock.into());
                }
                4 => line(&list(2)),
                _ => {
                    self.output.wait_for(2);
                    return Ok(0);
                }
            };
            buf[..chunk.len()].copy_from_slice(chunk.as_bytes());
            Ok(chunk.len())
        }
    }

    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let (_socket, held) = serve(root.path(), &fake);
    // Its host holds the worker as a launch under way until its server lists its tools.
    fake.launch_under_way();
    let user = machine.home();
    let record = move || {
        let name = "w1".parse::<SessionName>().unwrap();
        let id = FakeService::WORKER.parse::<SessionId>().ok();
        let session = JobSession::launched(name, SessionKind::WORKER, None, id);
        OnDisk.record(&held, &[session]).unwrap();
        user.note(held.root()).unwrap();
    };
    let output = Output::default();
    let input = Recorded {
        step: 0,
        output: output.clone(),
        record: Some(Box::new(record)),
    };
    machine
        .plugin(FakeService::WORKER, Some("w1"))
        .serve(root.path(), None, WakingLines::over(input), output.clone())
        .unwrap();
    let messages = output.messages();
    assert_eq!(text(&messages[0]), unserved(Unserved::Unrecorded));
    // Nothing comes at the idle moment before its job records it, and the notice comes at the one after.
    let methods: Vec<Option<&str>> = (messages.iter()).map(|m| m.method.as_deref()).collect();
    assert_eq!(
        methods,
        [None, Some("notifications/tools/list_changed"), None]
    );
    // The list it fetches again asks its host, which then holds it.
    assert_eq!(
        names(&messages[2]),
        [
            "brief", "check", "ties", "submit", "ask", "finding", "design"
        ]
    );
    assert!(fake.holds(&Caller::launched(
        &FakeService::WORKER.parse().unwrap(),
        &"w1".parse().unwrap()
    )));
}

#[test]
fn a_launched_sessions_hooks_answer_as_its_kind_hands_back() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let plugin = machine.plugin(FakeService::WORKER, Some("w1"));
    let hook = |hook: PluginHook| plugin.hook(hook).unwrap().out;
    let role = Role::Works(Returns::Result);
    let line = |line: HookLine| rendered(&line, role);
    // No job lists the session yet.
    assert_eq!(
        hook(PluginHook::STOP),
        format!(
            "{:?}",
            Some(HookAnswer::Note(unserved(Unserved::Unrecorded)))
        )
    );
    let held = claim(root.path());
    machine.launched(&held, "w1", Some(FakeService::WORKER), SessionKind::WORKER);
    drop(held);
    assert_eq!(
        hook(PluginHook::SESSION_START),
        format!("{:?}", Some(HookAnswer::Context(line(HookLine::Started))))
    );
    assert_eq!(
        hook(PluginHook::RESUME),
        format!("{:?}", Some(HookAnswer::Prompt(line(HookLine::Resumed))))
    );
    // With no host, the host side notes the turn.
    assert_eq!(
        hook(PluginHook::STOP),
        format!("{:?}", Some(HookAnswer::Note(unserved(Unserved::NoHost))))
    );
    // The host keeps a worker that has not handed back in its turn, in its kind's words.
    let _served = serve(root.path(), &fake);
    let unreturned = rendered(&Told::Unreturned(Returns::Result), role);
    let kept = HookAnswer::KeepTurn(unreturned);
    assert_eq!(hook(PluginHook::STOP), format!("{:?}", Some(kept)));
    // A person's session gets no answer on start, resume, or stop.
    let person = machine.plugin("person", None);
    assert_eq!(person.hook(PluginHook::SESSION_START).unwrap().out, "None");
    assert_eq!(person.hook(PluginHook::RESUME).unwrap().out, "None");
    assert_eq!(person.hook(PluginHook::STOP).unwrap().out, "None");
    // A session that `/clear` replaced keeps its tool server and parks nothing; one that ends parks its jobs.
    let cleared = machine.plugin_of("person", None, true);
    cleared.hook(PluginHook::SESSION_END).unwrap();
    assert_eq!(machine.side.ended.load(Ordering::SeqCst), 0);
    person.hook(PluginHook::SESSION_END).unwrap();
    assert_eq!(machine.side.ended.load(Ordering::SeqCst), 1);
}

#[test]
fn the_job_supervisors_hooks_give_start_and_resume_instructions_and_hold_open_turn_ends() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let held = claim(root.path());
    // Listed by launch name before the host records its runtime id, just as at SessionStart.
    machine.launched(&held, "sup", None, SessionKind::SUPERVISOR);
    drop(held);
    let supervisor = machine.plugin("job-sup", Some("sup"));
    let started = rendered(&HookLine::Started, Role::Supervises);
    let resumed = rendered(&HookLine::Resumed, Role::Supervises);
    assert_ne!(started, "");
    assert_ne!(resumed, "");
    assert_eq!(
        supervisor.hook(PluginHook::SESSION_START).unwrap().out,
        format!("{:?}", Some(HookAnswer::Context(started.clone())))
    );
    assert_eq!(
        supervisor.hook(PluginHook::RESUME).unwrap().out,
        format!("{:?}", Some(HookAnswer::Prompt(resumed.clone())))
    );
    // Without a running host, a supervisor is never parked or noted as unserved.
    assert_eq!(supervisor.hook(PluginHook::STOP).unwrap().out, "None");
    let (_socket, held) = serve(root.path(), &fake);
    // With a running host and no open supervisor events, the turn ends cleanly.
    assert_eq!(supervisor.hook(PluginHook::STOP).unwrap().out, "None");
    // While supervisor-actionable open events remain, STOP holds the turn with KeepTurn.
    let open = vec![EventId::FIRST];
    fake.hold_supervisor(open.clone());
    let expected = rendered(&Told::SupervisorOpen(open), Role::Supervises);
    assert_eq!(
        supervisor.hook(PluginHook::STOP).unwrap().out,
        format!("{:?}", Some(HookAnswer::KeepTurn(expected.clone())))
    );
    assert!(expected.contains("e1"), "{expected}");
    assert!(expected.contains("`answer`"), "{expected}");
    assert!(expected.contains("`decide`"), "{expected}");
    // After the runtime id is recorded, the hooks keep the same answers and release once cleared.
    machine.launched(&held, "sup", Some("job-sup"), SessionKind::SUPERVISOR);
    assert_eq!(
        supervisor.hook(PluginHook::SESSION_START).unwrap().out,
        format!("{:?}", Some(HookAnswer::Context(started)))
    );
    assert_eq!(
        supervisor.hook(PluginHook::RESUME).unwrap().out,
        format!("{:?}", Some(HookAnswer::Prompt(resumed)))
    );
    assert_eq!(
        supervisor.hook(PluginHook::STOP).unwrap().out,
        format!("{:?}", Some(HookAnswer::KeepTurn(expected)))
    );
    fake.hold_supervisor(Vec::new());
    assert_eq!(supervisor.hook(PluginHook::STOP).unwrap().out, "None");
}

#[test]
fn supervisor_start_prompt_names_its_tools_and_boundaries() {
    let tools: Vec<&str> = Role::Supervises
        .tools()
        .into_iter()
        .map(fair_agent::McpTool::word)
        .collect();
    let started = rendered(&HookLine::Started, Role::Supervises);
    for called in [
        "start", "status", "events", "show", "answer", "decide", "run",
    ] {
        assert!(tools.contains(&called), "{called} not in {tools:?}");
        assert!(started.contains(called), "{called} missing from {started}");
    }
    assert!(
        started.contains("Do not read the `supervise` skill"),
        "{started}"
    );
    assert!(
        started.contains("`job <hash>: <id>: <summary>`"),
        "{started}"
    );
    assert!(!started.contains("`wait` for a slow one"), "{started}");
    assert!(
        started.contains("Never choose `drop`, `land_accepted`, `revert_edit`, or `wait`"),
        "{started}"
    );
    assert!(
        !started.contains("leave it open and end your turn"),
        "{started}"
    );
    assert!(
        started.contains(
            "The host holds your turn until every supervisor-actionable open event is resolved"
        ),
        "{started}"
    );
    assert!(started.contains("stronger model in `model`"), "{started}");
    assert!(started.contains("`opus`"), "{started}");
    assert!(started.contains("undo"), "{started}");
    assert!(started.contains("finish"), "{started}");
    assert!(
        started.contains(&fair_base::RuntimeDir::at_root().to_string()),
        "{started}"
    );
    assert!(
        started.contains(&rendered(
            &crate::words::FeedNote::HostStopped,
            Role::Supervises
        )),
        "{started}"
    );
    assert_eq!(rendered(&HookLine::Started, Role::Drives), "");
    assert_eq!(rendered(&HookLine::Resumed, Role::Drives), "");
}

fn old_settle(seq: u64) -> Said {
    let raw = format!(r#"{{"settled":"{seq:040x}"}}"#);
    Json::<Said>::read_bytes(raw.as_bytes()).unwrap().0
}

#[test]
fn a_persons_feed_prints_each_event_once_and_names_its_job() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let settled = |seq: u64| {
        let id: EventId = format!("e{seq}").parse().unwrap();
        Event::new(id, Fact::Engine(old_settle(seq)))
    };
    fake.set_events((1..=3).map(settled).collect());
    // e3 was raised while the feed caught up, and also reached the feed.
    let unsaved = FeedItem::Unsaved(SaidFailure::of(&SaidWords("disk full")));
    fake.queue_feed(vec![
        FeedItem::Raised(settled(3)),
        FeedItem::Raised(settled(4)),
        unsaved.clone(),
    ]);
    let _served = serve(root.path(), &fake);
    let session = "sup".parse::<SessionId>().unwrap();
    let reached = HostReached {
        root: root.path().to_path_buf(),
        after: Some(EventId::FIRST),
    };
    let record = feed::own_record(&machine.home(), &session)
        .unwrap()
        .unwrap();
    feed::record(&record, &[reached]).unwrap();
    let runtime = FakeSession::new(Some(session), None);
    let plugin = machine.plugin_with(runtime.clone());
    let pace: Arc<dyn Pace> = Arc::new(Once);
    feed::run(plugin, FeedMarks::default(), &pace).unwrap();
    let job = JobHash::of(&Disk::resolved(root.path()).unwrap().unwrap());
    let show = |item: &FeedItem| format!("job {job}: {}", rendered(item, Role::Drives));
    assert_eq!(
        runtime.delivered(),
        [
            show(&FeedItem::Raised(settled(2))),
            show(&FeedItem::Raised(settled(3))),
            show(&FeedItem::Raised(settled(4))),
            show(&unsaved),
        ]
    );
}

#[test]
fn a_worker_hears_its_feed_by_its_launch_name_before_its_job_records_its_id() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    fake.queue_feed(vec![FeedItem::Worker(Told::NewTask)]);
    let (_socket, held) = serve(root.path(), &fake);
    machine.launched(&held, "w1", None, SessionKind::WORKER);
    let runtime = FakeSession::new(FakeService::WORKER.parse().ok(), "w1".parse().ok());
    let plugin = machine.plugin_with(runtime.clone());
    let pace: Arc<dyn Pace> = Arc::new(Once);
    feed::run(plugin, FeedMarks::default(), &pace).unwrap();
    let new_task = rendered(&Told::NewTask, Role::Works(Returns::Result));
    assert_eq!(runtime.delivered(), [new_task]);
}

#[test]
fn the_job_supervisors_feed_hears_the_events_that_reach_it_alone() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let tile = Json::<TileKey>::read_bytes(br#""3k9m2x7q-notes-d6a71b17""#)
        .unwrap()
        .0;
    let ids: Vec<EventId> = (1..=3)
        .map(|seq| format!("e{seq}").parse().unwrap())
        .collect();
    let settled = |id: EventId| Event::new(id, Fact::Engine(old_settle(1)));
    let asked = Event::new(
        ids[1],
        Fact::Asked(Question {
            question: fair_base::SentWords::for_test("which?"),
            tile,
            seat: "s1".parse().ok(),
            asker: None,
        }),
    );
    fake.set_events(vec![settled(ids[0]), asked, settled(ids[2])]);
    let (_socket, held) = serve(root.path(), &fake);
    machine.launched(&held, "sup", Some("job-sup"), SessionKind::SUPERVISOR);
    let session = "job-sup".parse::<SessionId>().unwrap();
    let reached = HostReached {
        root: root.path().to_path_buf(),
        after: Some(EventId::FIRST),
    };
    let record = feed::own_record(&machine.home(), &session)
        .unwrap()
        .unwrap();
    feed::record(&record, &[reached]).unwrap();
    let runtime = FakeSession::new(Some(session), "sup".parse().ok());
    let plugin = machine.plugin_with(runtime.clone());
    let pace: Arc<dyn Pace> = Arc::new(Once);
    feed::run(plugin, FeedMarks::default(), &pace).unwrap();
    // A question reaches the job's supervisor, and a settle reaches a person alone.
    let lines = runtime.delivered();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("e2: question"), "{lines:?}");
}

#[test]
fn a_feed_with_no_after_mark_reads_from_the_start_without_spurious_dropped() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let e2: EventId = "e2".parse().unwrap();
    let e3: EventId = "e3".parse().unwrap();
    // Gap before e2 simulates a compacted/sentinel start; initial connect (`after: None`) must still
    // deliver e2 and e3 without emitting a spurious Dropped notice.
    fake.set_events(vec![
        Event::new(e2, Fact::Engine(old_settle(1))),
        Event::new(e3, Fact::Engine(old_settle(2))),
    ]);
    let (_socket, _held) = serve(root.path(), &fake);
    let session = "person".parse::<SessionId>().unwrap();
    let reached = HostReached {
        root: root.path().to_path_buf(),
        after: None,
    };
    let record = feed::own_record(&machine.home(), &session)
        .unwrap()
        .unwrap();
    feed::record(&record, &[reached]).unwrap();
    let runtime = FakeSession::new(Some(session), None);
    let plugin = machine.plugin_with(runtime.clone());
    let pace: Arc<dyn Pace> = Arc::new(Once);
    feed::run(plugin, FeedMarks::default(), &pace).unwrap();
    let lines = runtime.delivered();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("e2:"), "{lines:?}");
    assert!(lines[1].contains("e3:"), "{lines:?}");
}

/// A runtime may refuse a whole tool list when one tool's input schema is not a plain object at its top.
#[test]
fn every_tool_of_every_role_takes_an_object() {
    let arms = fair_base::OwnWords::words(&ARMS).widen();
    let roles = [
        Role::Works(Returns::Result),
        Role::Works(Returns::Read),
        Role::Works(Returns::Review),
        Role::Drives,
        Role::Supervises,
        Role::Serves,
    ];
    let mut not_objects = Vec::new();
    for role in roles {
        for tool in crate::tools::list(&[role], &arms, None) {
            let listed = serde_json::to_value(&tool).unwrap();
            let schema = &listed["inputSchema"];
            let combined = ["anyOf", "oneOf", "allOf"].map(|key| schema.get(key).is_some());
            if schema["type"] != "object" || combined.contains(&true) {
                not_objects.push(format!("{role:?} {}", listed["name"]));
            }
        }
    }
    assert_eq!(not_objects, Vec::<String>::new());
}

#[test]
fn finding_reads_repository_targets_and_refuses_ambiguous_commands() {
    let read =
        |json: &str| Json::<calls::Finding>::read_bytes(json.as_bytes()).map(|Json(call)| call);
    let routed = Json::<crate::tools::OnJob<calls::Finding>>::read_bytes(br#"{"job":".","node":"pkg/src/a.rs","kind":"concrete edit needed","targets":["pkg/src/b.rs"],"text":"align both helpers"}"#).unwrap().0;
    assert!(routed.job.is_some());
    let finding = read(r#"{"node":"pkg/src/a.rs","kind":"concrete edit needed","targets":["pkg/src/b.rs"],"text":"align both helpers"}"#).unwrap();
    assert_eq!(
        serde_json::to_value(finding).unwrap()["targets"][0],
        "pkg/src/b.rs"
    );
    assert!(
        read(r#"{"node":"helper","kind":"concrete edit needed","text":"align helper"}"#).is_ok()
    );
    assert!(read(r#"{"closes":". reported:concrete-edit-needed","text":"fixed"}"#).is_ok());
    for invalid in [
        r#"{"closes":". reported:concrete-edit-needed","node":"helper","text":"fixed"}"#,
        r#"{"closes":". reported:concrete-edit-needed","targets":[],"text":"fixed"}"#,
        r#"{"closes":". reported:concrete-edit-needed","suggested":"change it","text":"fixed"}"#,
        r#"{"node":".","kind":"concrete edit needed","targets":["../path.rs"],"text":"align"}"#,
        r#"{"node":".","kind":"concrete edit needed","target":["src/a.rs"],"text":"align"}"#,
    ] {
        assert!(read(invalid).is_err(), "{invalid}");
    }
    for (invalid, why) in [
        (
            r#"{"closes":"^54cz7fgr","text":"fixed"}"#,
            "no row's id `^54cz7fgr`",
        ),
        (
            r#"{"closes":". reported:major","node":"helper","text":"fixed"}"#,
            "a close takes only closes and text",
        ),
    ] {
        let refused = fair_protocol::Error::misnamed(&read(invalid).unwrap_err());
        let said = fair_base::Plainly(&refused).to_string();
        assert!(said.contains(why), "{said}");
    }
}

#[test]
fn check_and_shape_schemas_leave_scope_optional_and_name_no_dot_for_the_whole_design() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let worker = machine.plugin("w", Some("w1"));
    let replies = run(worker, root.path(), &[list(1)]);
    let tools = &replies[0].result.as_ref().unwrap().tools;

    let check = tools.iter().find(|tool| tool.name == "check").unwrap();
    let check_schema = check.input_schema.as_ref().unwrap();
    assert!(
        !check_schema.required.iter().any(|field| field == "scope"),
        "{check_schema:?}"
    );
    let check_scope = check_schema
        .properties
        .get("scope")
        .and_then(|prop| prop.description.as_deref())
        .unwrap();
    assert!(!check_scope.contains("`.`"), "{check_scope}");
    assert!(!check_scope.contains("a dot for"), "{check_scope}");

    // The design tool's ops are one object's choice, each saying the fields it takes.
    let design = tools.iter().find(|tool| tool.name == "design").unwrap();
    let design_schema = design.input_schema.as_ref().unwrap();
    assert_eq!(design_schema.required, ["op"], "{design_schema:?}");
    let op = |name: &str| {
        (design_schema.properties["op"].any_of.iter())
            .find(|choice| choice.const_value.as_deref() == Some(name))
            .and_then(|choice| choice.description.clone())
            .unwrap_or_else(|| panic!("no {name} op in {design_schema:?}"))
    };
    assert!(op("shape").contains("scope (optional)"), "{}", op("shape"));
    let scope = &design_schema.properties["scope"];
    let scopes = std::iter::once(scope).chain(&scope.any_of);
    for said in scopes.filter_map(|form| form.description.as_deref()) {
        assert!(!said.contains("a dot for design/ itself"), "{said}");
    }
    let settle = op("settle");
    for needed in ["node", "row"] {
        assert!(
            settle.contains(needed) && !settle.contains(&format!("{needed} (optional)")),
            "{settle}"
        );
    }
}

#[test]
fn design_settle_calls_route_through_mcp_for_row_key_and_fresh() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[
            call(1, "start", r#"{"mode":"in_session"}"#),
            call(
                2,
                "design",
                r#"{"op":"settle","node":"a/x.fair:10","row":"dz33gdkw"}"#,
            ),
            call(
                3,
                "design",
                r#"{"op":"settle","node":"a/x.fair:12","row":"fresh"}"#,
            ),
        ],
    );
    assert!(!failed(&replies[1]), "{:?}", replies[1]);
    assert!(!failed(&replies[2]), "{:?}", replies[2]);
    let paired = text(&replies[1]);
    let minted = text(&replies[2]);
    assert!(paired.contains("Settle"), "{paired}");
    assert!(paired.contains("dz33gdkw"), "{paired}");
    assert!(minted.contains("Settle"), "{minted}");
    assert!(minted.contains("fresh"), "{minted}");
}

#[test]
fn carry_round_trips_through_display_and_from_str_and_rejects_bad_text() {
    let raw = r#"{"initialized":true,"jobs":[{"root":"/tmp/repo","hold":{"Served":{"paused":true,"mode":"in_session"}},"after":"e1"}]}"#;
    let parsed: Carry = raw.parse().unwrap();
    let again: Carry = parsed.to_string().parse().unwrap();
    assert_eq!(again, parsed);

    let default_again: Carry = Carry::default().to_string().parse().unwrap();
    assert_eq!(default_again, Carry::default());

    assert!(matches!(
        "not json".parse::<Carry>(),
        Err(Error::Carried(_))
    ));
}

#[test]
fn every_worker_role_renders_non_empty_start_and_resume_prompts() {
    for returns in [Returns::Result, Returns::Read, Returns::Review] {
        let role = Role::Works(returns);
        assert!(
            !rendered(&HookLine::Started, role).is_empty(),
            "{returns:?}"
        );
        assert!(
            !rendered(&HookLine::Resumed, role).is_empty(),
            "{returns:?}"
        );
    }
}

#[test]
fn reviewer_unreturned_names_no_tool_its_list_lacks() {
    let role = Role::Works(Returns::Review);
    let words = rendered(&Told::Unreturned(Returns::Review), role);
    let tools: Vec<&str> = role
        .tools()
        .into_iter()
        .map(fair_agent::McpTool::word)
        .collect();
    assert!(tools.contains(&"reviewed"), "{tools:?}");
    assert!(!tools.contains(&"ask"), "{tools:?}");
    assert!(words.contains("reviewed"), "{words}");
    assert!(!words.contains("ask"), "{words}");
}

#[test]
fn reader_start_and_unreturned_call_brief_and_name_no_ask() {
    let role = Role::Works(Returns::Read);
    let tools: Vec<&str> = role
        .tools()
        .into_iter()
        .map(fair_agent::McpTool::word)
        .collect();
    assert!(tools.contains(&"brief"), "{tools:?}");
    assert!(tools.contains(&"reading"), "{tools:?}");
    assert!(!tools.contains(&"ask"), "{tools:?}");
    let started = rendered(&HookLine::Started, role);
    assert!(started.contains("Call brief first"), "{started}");
    assert!(!started.contains("feed"), "{started}");
    let unreturned = rendered(&Told::Unreturned(Returns::Read), role);
    assert!(unreturned.contains("brief"), "{unreturned}");
    assert!(unreturned.contains("reading"), "{unreturned}");
    assert!(!unreturned.contains("ask"), "{unreturned}");
}

#[test]
fn a_persons_seated_session_gets_persons_tools_when_host_is_unheard() {
    struct Steps {
        items: Vec<(Box<dyn FnOnce() + Send>, String)>,
        sent: String,
        output: Output,
    }
    impl Read for Steps {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let whole = (self.sent.split_inclusive('\n')).filter(|l| l.ends_with('\n'));
            self.output
                .wait_for(Output::answered(whole.collect::<String>().as_bytes()));
            if self.items.is_empty() {
                return Ok(0);
            }
            let (before, chunk) = self.items.remove(0);
            before();
            buf[..chunk.len()].copy_from_slice(chunk.as_bytes());
            self.sent.push_str(&chunk);
            Ok(chunk.len())
        }
    }

    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let served = Arc::new(Mutex::new(Some(serve(root.path(), &fake))));
    let drop_host = Arc::clone(&served);
    let restart_unheld = Arc::clone(&served);
    let root_path = root.path().to_path_buf();
    let fake_unheld = Arc::clone(&fake);

    // A person's session (no launch name and not in sessions.json) that FakeService seats on the first call,
    // then whose host goes unheard on the second call, then answers Unheld on the third call.
    let output = Output::default();
    let steps = Steps {
        items: vec![
            (Box::new(|| {}), line(&list(1))),
            (
                Box::new(move || {
                    *drop_host.lock().unwrap() = None;
                }),
                line(&list(2)),
            ),
            (
                Box::new(move || {
                    fake_unheld.forget_worker();
                    *restart_unheld.lock().unwrap() = Some(serve(&root_path, &fake_unheld));
                }),
                line(&list(3)),
            ),
        ],
        sent: String::new(),
        output: output.clone(),
    };
    machine
        .plugin(FakeService::WORKER, None)
        .serve(root.path(), None, WakingLines::over(steps), output.clone())
        .unwrap();
    let replies = output.messages();
    assert_eq!(replies.len(), 3, "{replies:?}");
    // First call: host actively seats the session, so it sees worker tools.
    assert!(
        names(&replies[0]).contains(&"brief"),
        "{:?}",
        names(&replies[0])
    );
    // Second call: host is unheard, so this person's session lists person's tools.
    let unheard = names(&replies[1]);
    assert!(
        unheard.contains(&"jobs") && unheard.contains(&"start") && unheard.contains(&"status"),
        "expected person's tools while host is unheard: {unheard:?}"
    );
    // Third call: host no longer holds the session, so it still lists person's tools (not dismissed).
    let unheld = names(&replies[2]);
    assert!(
        unheld.contains(&"jobs") && unheld.contains(&"start") && unheld.contains(&"status"),
        "expected person's tools when host no longer seats it: {unheld:?}"
    );
}

#[test]
fn reviewer_brief_renders_its_open_rows_by_key() {
    let commit: fair_protocol::prelude::ViewCommit =
        fair_form::Json::read_bytes(br#""1111111111111111111111111111111111111111""#)
            .unwrap()
            .0;
    let read: fair_protocol::prelude::ReadCommit = commit.clone().into();
    let row: fair_protocol::prelude::Row = fair_form::Json::read_bytes(
        br#"{"at":".","cause":"reported:concrete-edit-needed","kind":"concrete edit needed","text":{"by":{"sent":null},"said":[{"text":"stale finding"}]},"suggested":{"by":{"sent":null},"said":[]}}"#,
    )
    .unwrap()
    .0;
    let brief = fair_protocol::views::Brief::Review(fair_protocol::views::ReviewBrief {
        running: None,
        from: read.clone(),
        to: read,
        fork: commit,
        mismatches: Vec::new(),
        changed: Vec::new(),
        messages: Vec::new(),
        decisions: Vec::new(),
        rows: vec![row],
        design: fair_base::said!(""),
    });
    let text = rendered(
        &fair_protocol::calls::Answered::Brief(brief),
        Role::Works(Returns::Review),
    );
    assert!(
        text.contains("- key `. reported:concrete-edit-needed`"),
        "{text}"
    );
    assert!(!text.contains("sends the result back"), "{text}");
    assert!(
        text.contains("reuses imported shared types and helpers"),
        "{text}"
    );
}

#[test]
fn review_brief_includes_cross_crate_adversarial_checklist() {
    let commit: fair_protocol::prelude::ViewCommit =
        fair_form::Json::read_bytes(br#""1111111111111111111111111111111111111111""#)
            .unwrap()
            .0;
    let read: fair_protocol::prelude::ReadCommit = commit.clone().into();
    let brief = fair_protocol::views::Brief::Review(fair_protocol::views::ReviewBrief {
        running: None,
        from: read.clone(),
        to: read,
        fork: commit,
        mismatches: Vec::new(),
        changed: Vec::new(),
        messages: Vec::new(),
        decisions: Vec::new(),
        rows: Vec::new(),
        design: fair_base::said!(""),
    });
    let text = rendered(
        &fair_protocol::calls::Answered::Brief(brief),
        Role::Works(Returns::Review),
    );
    for expected in [
        "Holistic Review Standard (oversight against the Pass 1 engineering bar):",
        "Spec-to-Rust fidelity:",
        "Algorithmic and resource soundness:",
        "Encapsulation and workspace reuse:",
        "Verification honesty:",
    ] {
        assert!(
            text.contains(expected),
            "review brief missing `{expected}`:\n{text}"
        );
    }
    for forbidden in ["3-way merge", "Fallen", "of_the_files()", "fair-base"] {
        assert!(
            !text.contains(forbidden),
            "review brief must stay crate-agnostic, found `{forbidden}`:\n{text}"
        );
    }
}

#[test]
fn run_and_review_refusals_reach_caller_without_serde_wrapper_while_bad_json_stays_unparsed() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("sup", None),
        root.path(),
        &[
            call(1, "start", "{}"),
            call(2, "run", "{}"),
            call(
                3,
                "run",
                r#"{"layers":["code"],"apply":"a.fair:1 check:x"}"#,
            ),
            call(4, "review", r#"{"of":{}}"#),
            call(
                5,
                "review",
                r#"{"of":{"rev":"HEAD","diff":"diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-old\n+new\n"}}"#,
            ),
            call(6, "run", r#"{"layers":["code",1]}"#),
            request(
                r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"run","arguments":"bad"}}"#,
            ),
        ],
    );
    let run_unscoped = fair_base::Plainly(&fair_protocol::Error::from(
        fair_protocol::CallRefused::RunUnscoped,
    ))
    .to_string();
    assert!(failed(&replies[1]), "{:?}", replies[1]);
    assert_eq!(text(&replies[1]), run_unscoped);
    assert!(!text(&replies[1]).contains("line") && !text(&replies[1]).contains("column"));

    let apply_alone = fair_base::Plainly(&fair_protocol::Error::from(
        fair_protocol::CallRefused::ApplyAlone,
    ))
    .to_string();
    assert!(failed(&replies[2]), "{:?}", replies[2]);
    assert_eq!(text(&replies[2]), apply_alone);
    assert!(!text(&replies[2]).contains("line") && !text(&replies[2]).contains("column"));

    let review_of = fair_base::Plainly(&fair_protocol::Error::from(
        fair_protocol::CallRefused::ReviewOf,
    ))
    .to_string();
    for reply in [&replies[3], &replies[4]] {
        assert!(failed(reply), "{reply:?}");
        assert_eq!(text(reply), review_of);
        assert!(!text(reply).contains("line") && !text(reply).contains("column"));
    }

    // Wrong field type or malformed arguments still read as Unread::Misnamed (parse error).
    for reply in [&replies[5], &replies[6]] {
        assert!(failed(reply), "{reply:?}");
        assert!(text(reply).contains("invalid:"), "{}", text(reply));
        assert!(
            text(reply).contains("line") && text(reply).contains("column"),
            "{}",
            text(reply)
        );
    }
}

struct UnitProgressReview {
    step: u8,
    output: Output,
    release: Sender<()>,
}

impl Read for UnitProgressReview {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.step += 1;
        let chunk = match self.step {
            1 => line(&call(1, "start", "{}")),
            2 => {
                self.output.wait_for(1);
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"review\",\"arguments\":{\"of\":{\"rev\":\"HEAD\"}},\"_meta\":{\"progressToken\":\"tok-u\"}}}\n".to_owned()
            }
            _ => {
                self.output.wait_until("progress notification", |text| {
                    messages_of(text).iter().any(|m| {
                        m.as_ref().and_then(|m| m.method.as_deref())
                            == Some("notifications/progress")
                    })
                });
                let _ = self.release.send(());
                return Ok(0);
            }
        };
        buf[..chunk.len()].copy_from_slice(chunk.as_bytes());
        Ok(chunk.len())
    }
}

#[test]
fn mcp_unit_live_exec_rollback_keeps_hosts() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let swap = FakeSwap::default();
    let plugin = machine
        .plugin("sup", None)
        .with_swap(Some(Box::new(swap.clone())));
    let replies = serve_script(
        plugin,
        root.path(),
        None,
        vec![
            Some(line(&call(1, "start", "{}"))),
            None, // triggers quiet_all -> Swap::exec (which fails) -> rollback!
            Some(line(&call(2, "status", "{}"))),
        ],
    );
    let execs = swap.execs();
    assert!(!execs.is_empty(), "expected failed exec attempt");
    assert!(!failed(&replies[0]), "start should succeed");
    assert!(
        !failed(&replies[1]) && text(&replies[1]).contains("\"code\""),
        "host must stay held after failed exec rollback: {:?}",
        replies[1]
    );
}

#[test]
fn mcp_unit_busy_check_cached_once() {
    let dir = Scratch::new().unwrap();
    let bin = dir.path().join("fake-bin");
    let count_file = dir.path().join("check-count");
    let write_script = |path: &Path, body: &str| {
        path.write_whole(&Whole(body.to_owned())).unwrap();
        Disk::set_mode(path, 0o755).unwrap();
    };
    write_script(&bin, "#!/bin/sh\nexit 0\n");
    let mut build = crate::restart::Build::for_path(bin.clone()).unwrap();
    assert!(!build.ready(&["mcp".into()]));

    let v2_tmp = dir.path().join("fake-bin.v2");
    write_script(
        &v2_tmp,
        &format!("#!/bin/sh\necho x >> '{}'\nexit 0\n", count_file.display()),
    );
    Disk::rename(&v2_tmp, &bin).unwrap();
    assert!(build.ready(&["mcp".into()]));
    assert!(build.ready(&["mcp".into()]));
    assert!(build.ready(&["mcp".into()]));
    let count_after_three = Disk::read::<Whole>(&count_file)
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0
        .lines()
        .count();
    assert_eq!(
        count_after_three, 1,
        "Build::ready must cache passed stamp across repeated ticks"
    );

    let v3_tmp = dir.path().join("fake-bin.v3");
    write_script(
        &v3_tmp,
        &format!(
            "#!/bin/sh\n# v3 build\necho x >> '{}'\nexit 0\n",
            count_file.display()
        ),
    );
    Disk::rename(&v3_tmp, &bin).unwrap();
    assert!(build.ready(&["mcp".into()]));
    let count_after_v3 = Disk::read::<Whole>(&count_file)
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0
        .lines()
        .count();
    assert_eq!(count_after_v3, 2, "new binary stamp must re-run --check");
}

#[test]
fn mcp_unit_build_watch_symlink_and_probe() {
    let dir = Scratch::new().unwrap();
    let v1 = dir.path().join("v1");
    let v2 = dir.path().join("v2");
    let link = dir.path().join("current");
    for (p, body) in [
        (&v1, "#!/bin/sh\nexit 0\n"),
        (&v2, "#!/bin/sh\n# v2\nexit 0\n"),
    ] {
        p.write_whole(&Whole(body.to_owned())).unwrap();
        Disk::set_mode(p, 0o755).unwrap();
    }
    Disk::link(&link, &v1).unwrap();
    let mut build = crate::restart::Build::for_path(link.clone()).unwrap();
    assert!(!build.ready(&["mcp".into()]));
    let next_link = dir.path().join("current.next");
    Disk::link(&next_link, &v2).unwrap();
    Disk::rename(&next_link, &link).unwrap();
    assert!(
        build.ready(&["mcp".into()]),
        "Build must detect symlink target replacement via Disk::resolved"
    );

    let defaulted: Carry = "{}".parse().unwrap();
    assert_eq!(defaulted, Carry::default());
    let missing_carry: Carry =
        r#"{"initialized":true,"jobs":[{"root":"/nonexistent/fair-mcp-gone-test","hold":"Joined"}]}"#
            .parse()
            .unwrap();
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = serve_script(
        machine.plugin("sup", None),
        root.path(),
        Some(missing_carry),
        vec![Some(line(&request(
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        )))],
    );
    assert!(
        replies.iter().any(|r| r.id == Some(1)),
        "expected ping reply after Error::Gone carry reclaim: {replies:?}"
    );
}

#[test]
fn mcp_unit_tools_settled_and_progress_timeout() {
    let (machine, _root) = (Machine::new(), TempDir::repo());
    let feed_res = crate::feed::run(
        machine.plugin("sup", None),
        FeedMarks::default(),
        &(Arc::new(Once) as Arc<dyn Pace>),
    );
    assert!(
        feed_res.is_ok(),
        "feed with Once pace must exit cleanly: {feed_res:?}"
    );

    let (machine2, root2) = (Machine::new(), TempDir::repo());
    let release = machine2.side.host(root2.path()).hold_review();
    let output = Output::default();
    let input = UnitProgressReview {
        step: 0,
        output: output.clone(),
        release,
    };
    crate::server::serve_with(
        machine2.plugin("sup", None),
        root2.path(),
        None,
        WakingLines::over(input),
        output.clone(),
        std::time::Duration::from_millis(20),
    )
    .unwrap();
    let msgs = output.messages();
    assert!(
        msgs.iter()
            .any(|m| m.method.as_deref() == Some("notifications/progress")),
        "ProgressGuard must emit notifications/progress on timed_out(): {msgs:?}"
    );
}

#[test]
fn worker_feed_points_to_pending_for_diagnostic_references() {
    use fair_protocol::calls::Answered;
    use fair_protocol::prelude::CheckResult;
    use fair_protocol::views::CheckReply;

    let raw = r#"{"definition":"gate-test","call":{"Check":{"name":"gate"}},"on":"1234567890abcdef","outcome":"failed","excerpt":{"printed":"src/api.rs:1: wrong"},"named":{"src/api.rs":["src/api.rs:1: wrong"]},"left_out":[0,0]}"#;
    let Json(result) = Json::<CheckResult>::read_bytes(raw.as_bytes()).unwrap();
    let (reference, _) = result.diagnostics().next().unwrap();
    let reply = CheckReply::Ran { run: None, result };
    let role = Role::Works(Returns::Result);
    let sync = rendered(&Answered::Check(reply.clone()), role);
    assert!(
        sync.contains(&format!("src/api.rs evidence {reference}")),
        "{sync}"
    );
    let feed = rendered(&Told::CheckEnded(reply), role);
    assert!(
        feed.contains("pending=true") && !feed.contains(&reference),
        "{feed}"
    );
}

#[test]
fn worker_feed_check_ended_renders_concise_summary_instead_of_noisy_passing_output() {
    use fair_protocol::calls::Answered;
    use fair_protocol::prelude::CheckResult;
    use fair_protocol::views::CheckReply;
    use std::fmt::Write as _;

    let mut noisy = String::new();
    for i in 0..80 {
        let _ = writeln!(noisy, "test suite::case_{i} ... ok");
    }
    noisy.push_str("test result: ok. 80 passed; 0 failed; 0 ignored\\n");
    let escaped = noisy.replace('\n', "\\n");
    let raw = format!(
        r#"{{"call":{{"Check":{{"name":"test"}}}},"on":null,"outcome":"passed","excerpt":{{"printed":"{escaped}"}},"named":{{}},"left_out":[0,0]}}"#
    );
    let Json(result) = Json::<CheckResult>::read_bytes(raw.as_bytes()).unwrap();
    let reply = CheckReply::Ran { run: None, result };
    let feed_text = rendered(&Told::CheckEnded(reply), Role::Works(Returns::Result));
    assert!(
        feed_text.contains("test result: ok. 80 passed"),
        "{feed_text}"
    );
    assert!(
        !feed_text.contains("suite::case_0"),
        "feed check summary must drop passing noise:\n{feed_text}"
    );

    // Sync `Answered::Check` keeps uncut failures verbatim even if text mentions "bytes left out",
    // while a cut failing check switches to its structured summary.
    let uncut_fail_raw = r#"{"call":{"Check":{"name":"test"}},"on":null,"outcome":"failed","excerpt":{"printed":"assertion failed: expected \"bytes left out\" in line\ncontext line\n"},"named":{},"left_out":[0,0]}"#;
    let Json(uncut_fail) = Json::<CheckResult>::read_bytes(uncut_fail_raw.as_bytes()).unwrap();
    let sync_uncut = rendered(
        &Answered::Check(CheckReply::Ran {
            run: None,
            result: uncut_fail,
        }),
        Role::Works(Returns::Result),
    );
    assert!(sync_uncut.contains("context line"), "{sync_uncut}");

    let cut_fail_raw = r#"{"call":{"Check":{"name":"test"}},"on":null,"outcome":"failed","excerpt":{"printed":"Compiling noise\n[12345 bytes left out]\ntail noise\n"},"named":{"src/lib.rs":["error[E0308]: mismatched types\n --> src/lib.rs:5:1"]},"left_out":[0,0]}"#;
    let Json(cut_fail) = Json::<CheckResult>::read_bytes(cut_fail_raw.as_bytes()).unwrap();
    let sync_cut = rendered(
        &Answered::Check(CheckReply::Ran {
            run: None,
            result: cut_fail.clone(),
        }),
        Role::Works(Returns::Result),
    );
    assert!(
        sync_cut.contains("error[E0308]: mismatched types"),
        "cut sync check must surface structured error:\n{sync_cut}"
    );
    let feed_fail = rendered(
        &Told::CheckEnded(CheckReply::Ran {
            run: None,
            result: cut_fail,
        }),
        Role::Works(Returns::Result),
    );
    assert!(
        feed_fail.contains("error[E0308]: mismatched types"),
        "feed check failure must surface structured error:\n{feed_fail}"
    );
}

#[test]
fn toolbox_is_the_only_wire_path_for_ties() {
    let submit =
        |json: &str| Json::<crate::tools::OnJob<calls::Submit>>::read_bytes(json.as_bytes());
    assert!(submit(r#"{"job":".","summary":"done"}"#).is_ok());
    assert!(submit(r#"{"job":".","summary":"done","ties":{"add":[]}}"#).is_err());
    let ties = |json: &str| Json::<crate::tools::OnJob<calls::Ties>>::read_bytes(json.as_bytes());
    assert!(ties(r#"{"job":".","put":[{"role":"tests","node":"a","file":"tests/a.rs","item":"works","tag":"decision","statements":["branch:a"],"why":"exercise a"}]}"#).is_ok());
    for invalid in [
        r#"{"put":[{"role":"tests","node":"a","file":"tests/a.rs","reason":"corner_case: detail"}]}"#,
        r#"{"put":[{"role":"carries","node":"a","file":"src/a.rs","reason":"detail"}]}"#,
        r#"{"put":[{"role":"tests","node":"a","file":"tests/a.rs","tag":"guess","why":"detail"}]}"#,
        r#"{"add":[]}"#,
    ] {
        assert!(ties(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn sent_back_feed_summarizes_large_refusal_lists_under_monitor_cap_and_points_to_brief() {
    use fair_protocol::prelude::{HandBack, Tell, Verdict};

    let make_refusal = |text: &str| {
        let words: fair_base::CrateWords = fair_base::said!(text);
        words.widen()
    };
    let short = Told::Engine(Tell::Judged {
        of: HandBack::FIRST,
        verdict: Verdict::SentBack {
            refused: vec![
                make_refusal("missing test for a"),
                make_refusal("clippy fail"),
            ],
        },
    });
    let short_rendered = rendered(&short, Role::Works(Returns::Result));
    assert!(
        short_rendered.contains("- missing test for a"),
        "{short_rendered}"
    );
    assert!(short_rendered.contains("- clippy fail"), "{short_rendered}");
    assert!(
        !short_rendered.contains("call `brief`"),
        "short lists stay verbatim without overflow footer:\n{short_rendered}"
    );

    let many: Vec<_> = (0..150)
        .map(|i| {
            make_refusal(&format!(
                "`#[test]` `test_case_{i:03}` in `crates/code/fair-ties/tests/revision.rs` has no `tests` tie; add a tie naming the statements it exercises"
            ))
        })
        .collect();
    let large = Told::Engine(Tell::Judged {
        of: HandBack::FIRST,
        verdict: Verdict::SentBack { refused: many },
    });
    let large_rendered = rendered(&large, Role::Works(Returns::Result));
    assert!(
        large_rendered.chars().count() <= 2400,
        "large sent_back feed exceeded monitor budget ({} chars):\n{large_rendered}",
        large_rendered.chars().count()
    );
    assert!(
        large_rendered.contains("fix 150 refusals"),
        "{large_rendered}"
    );
    assert!(
        large_rendered.contains("call `brief` to read all 150 refusals in full"),
        "{large_rendered}"
    );

    let guidance = ". The design decides which is wrong. Report a concrete edit needed finding if the crate breaks the design.";
    let huge_single = format!(
        "error[verify.obligation_failed]: 600 cases failed: {}{guidance}",
        "detail ".repeat(500)
    );
    let one_huge = Told::Engine(Tell::Judged {
        of: HandBack::FIRST,
        verdict: Verdict::SentBack {
            refused: vec![make_refusal(&huge_single)],
        },
    });
    let one_rendered = rendered(&one_huge, Role::Works(Returns::Result));
    assert!(
        one_rendered.chars().count() <= 2400,
        "oversized single refusal exceeded monitor budget ({} chars):\n{one_rendered}",
        one_rendered.chars().count()
    );
    assert!(
        one_rendered.contains(guidance),
        "guidance must survive single-refusal condensation:\n{one_rendered}"
    );
    assert!(
        one_rendered.contains("Call `brief` to read the full refusal text"),
        "{one_rendered}"
    );
}

#[test]
fn feed_refusals_preserve_trailing_guidance_and_omit_brief_pointer_when_unavailable() {
    use fair_protocol::prelude::{HandBack, Tell, Verdict};

    let make_refusal = |text: &str| {
        let words: fair_base::CrateWords = fair_base::said!(text);
        words.widen()
    };
    let guidance = ". The design decides which is wrong. Report a concrete edit needed finding if the crate breaks the design.";

    // Multi-error refusal with repeated guidance preserves the trailing guidance on UTF-8 text.
    let multi_error = format!(
        "error[verify.a]: first ‘→’ {}{guidance}\nerror[verify.b]: second ‘→’ {}{guidance}",
        "alpha ".repeat(350),
        "beta ".repeat(350),
    );
    let multi_tell = Told::Engine(Tell::Judged {
        of: HandBack::FIRST,
        verdict: Verdict::SentBack {
            refused: vec![make_refusal(&multi_error)],
        },
    });
    let multi_rendered = rendered(&multi_tell, Role::Works(Returns::Result));
    assert!(
        multi_rendered.chars().count() <= 2400,
        "multi-error refusal exceeded budget ({} chars):\n{multi_rendered}",
        multi_rendered.chars().count()
    );
    assert!(
        multi_rendered.contains(guidance),
        "trailing guidance must survive repeated guidance markers:\n{multi_rendered}"
    );

    // Verdict::Stuck and Role::Serves omit the `brief` pointer.
    let many_stuck: Vec<_> = (0..60)
        .map(|i| make_refusal(&format!("stuck refusal {i:02}: {}", "x".repeat(60))))
        .collect();
    let stuck = Told::Engine(Tell::Judged {
        of: HandBack::FIRST,
        verdict: Verdict::Stuck {
            refused: many_stuck.clone(),
        },
    });
    let stuck_rendered = rendered(&stuck, Role::Works(Returns::Result));
    assert!(stuck_rendered.chars().count() <= 2400, "{stuck_rendered}");
    assert!(
        !stuck_rendered.contains("`brief`"),
        "stuck verdict must not point freed seat at brief:\n{stuck_rendered}"
    );
    let serves_sent_back = Told::Engine(Tell::Judged {
        of: HandBack::FIRST,
        verdict: Verdict::SentBack {
            refused: many_stuck,
        },
    });
    let serves_rendered = rendered(&serves_sent_back, Role::Serves);
    assert!(serves_rendered.chars().count() <= 2400, "{serves_rendered}");
    assert!(
        !serves_rendered.contains("`brief`"),
        "Role::Serves has no brief tool and must not be pointed at brief:\n{serves_rendered}"
    );
}

fn open_task_slot(
    root: &Path,
    slot: &str,
    tier: fair_base::Tier,
) -> fair_protocol::views::OpenSlot {
    fair_protocol::views::OpenSlot {
        slot: slot.parse().unwrap(),
        kind: fair_protocol::views::SlotKind::Task,
        tile: None,
        model: fair_protocol::prelude::Model::of(None, Some(tier)),
        access: fair_agent::Access::EditsWorktree,
        tools: vec!["brief".to_owned(), "ties".to_owned(), "submit".to_owned()],
        worktree: root.join(format!(".fairbanks/clones/{slot}")),
        project_instructions: true,
        kept: false,
    }
}

#[test]
fn external_orchestrator_lists_slot_and_worker_tools_and_routes_by_worker_id() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = machine.side.host(root.path());
    fake.set_open_slots(vec![
        open_task_slot(root.path(), "s0", fair_base::Tier::STANDARD),
        open_task_slot(root.path(), "s1", fair_base::Tier::LIGHT),
    ]);

    let replies = run(
        machine.plugin("orch", None),
        root.path(),
        &[
            request(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#),
            request(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            call(2, "start", r#"{"mode":"external"}"#),
            request(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#),
            call(4, "poll", "{}"),
            call(5, "bind", r#"{"slot":"s0","worker":"w-s0"}"#),
            call(6, "ties", "{}"),
            call(7, "bind", r#"{"slot":"s1","worker":"w-s1"}"#),
            call(8, "ties", "{}"),
            call(9, "submit", r#"{"summary":"done zero","worker":"w-s0"}"#),
            call(10, "submit", r#"{"summary":"done one","worker":"w-s1"}"#),
            call(11, "unbind", r#"{"worker":"w-s0","keep_edits":true}"#),
            call(12, "submit", r#"{"summary":1,"worker":"w-s1"}"#),
        ],
    );
    // A hand-in that does not read reaches the host, for the worker it names.
    assert!(
        fake.calls().contains(&"refused Result of w-s1".to_owned()),
        "{:?}",
        fake.calls()
    );

    assert!(
        replies
            .iter()
            .any(|msg| msg.method.as_deref() == Some("notifications/tools/list_changed")),
        "start(mode: external) must emit tools/list_changed: {replies:?}"
    );
    let by_id = |id: u64| {
        replies
            .iter()
            .find(|msg| msg.id == Some(id))
            .unwrap_or_else(|| panic!("missing reply for id {id}: {replies:?}"))
    };
    assert!(text(by_id(2)).contains("external mode"), "{:?}", by_id(2));
    let raw_tools = &result(by_id(3)).tools;
    let listed: Vec<&str> = raw_tools.iter().map(|t| t.name.as_str()).collect();
    for name in [
        "poll", "bind", "unbind", "brief", "ties", "check", "submit", "ask", "finding", "design",
    ] {
        assert!(listed.contains(&name), "missing {name} in {listed:?}");
    }
    let has_worker = |name: &str| {
        raw_tools
            .iter()
            .find(|t| t.name == name)
            .unwrap()
            .input_schema
            .as_ref()
            .unwrap()
            .properties
            .contains_key("worker")
    };
    assert!(has_worker("submit"));
    assert!(has_worker("check"));
    assert!(!has_worker("poll"));
    for name in [
        "brief", "ask", "review", "check", "submit", "reading", "finding",
    ] {
        let desc = &raw_tools
            .iter()
            .find(|t| t.name == name)
            .unwrap()
            .description;
        assert!(
            !desc.contains("in_session") && !desc.contains("step"),
            "external orchestrator description for {name} must not mention in_session/step: {desc}"
        );
    }
    assert!(text(by_id(4)).contains("\"slot\": \"s0\""));
    assert!(text(by_id(5)).starts_with("Bound slot s0 to worker w-s0"));
    assert!(
        text(by_id(5)).contains("Have worker w-s0 call brief first.")
            && !text(by_id(5)).contains("do the task"),
        "default bind must omit full brief: {}",
        text(by_id(5))
    );
    assert!(!failed(by_id(6)), "1-worker default ties failed");
    assert!(text(by_id(7)).starts_with("Bound slot s1 to worker w-s1"));
    assert!(failed(by_id(8)) && text(by_id(8)).contains("more than one worker is active"));
    assert!(!failed(by_id(9)) && !failed(by_id(10)));
    assert_eq!(text(by_id(11)), "Unbound worker.");
    let calls = fake.calls();
    for expected in [
        "ties w-s0",
        "submit done zero on w-s0",
        "submit done one on w-s1",
        "unbind w-s0 keep=true",
    ] {
        assert!(calls.contains(&expected.to_owned()), "{calls:?}");
    }
}

#[test]
fn env_session_side_worker_hides_orchestrator_tools_and_locks_identity() {
    use fair_protocol::views::{ActiveSlot, SlotKind};

    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    fake.set_mode(HostMode::External);
    let w0: SessionId = "w-env-0".parse().unwrap();
    let w1: SessionId = "w-env-1".parse().unwrap();
    fake.set_active_slots(vec![
        ActiveSlot {
            slot: "s0".parse().unwrap(),
            worker: w0.clone(),
            kind: SlotKind::Task,
            working: true,
            tile: None,
            worktree: root.path().join(".fairbanks/clones/s0"),
            told: Vec::new(),
        },
        ActiveSlot {
            slot: "s1".parse().unwrap(),
            worker: w1.clone(),
            kind: SlotKind::Task,
            working: true,
            tile: None,
            worktree: root.path().join(".fairbanks/clones/s1"),
            told: Vec::new(),
        },
    ]);
    let _served = serve(root.path(), &fake);

    let env_runtime = fair_agent::EnvSessionSide::new(w0, None);
    let plugin = Plugin::new(
        Arc::new(env_runtime),
        machine.home(),
        Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
        fair_base::OwnWords::words(&ARMS).widen(),
    )
    .with_swap(None);

    let replies = run(
        plugin,
        root.path(),
        &[
            request(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
            call(2, "ties", "{}"),
            call(3, "poll", "{}"),
            // Passing `worker` to a locked worker process must not impersonate another worker.
            call(4, "submit", r#"{"summary":"spoof","worker":"w-env-1"}"#),
        ],
    );

    let raw_tools = &result(&replies[0]).tools;
    let listed: Vec<&str> = raw_tools.iter().map(|t| t.name.as_str()).collect();
    assert!(listed.contains(&"brief"), "{listed:?}");
    assert!(listed.contains(&"submit"), "{listed:?}");
    for forbidden in ["poll", "bind", "unbind", "start", "finish", "decide"] {
        assert!(
            !listed.contains(&forbidden),
            "bound worker must not list {forbidden}: {listed:?}"
        );
    }
    let submit_def = raw_tools.iter().find(|t| t.name == "submit").unwrap();
    assert!(
        !submit_def
            .input_schema
            .as_ref()
            .unwrap()
            .properties
            .contains_key("worker"),
        "bound worker schema must not include worker field: {:?}",
        submit_def.input_schema
    );
    assert!(!failed(&replies[1]), "{:?}", replies[1]);
    assert!(
        failed(&replies[2]),
        "bound worker must reject poll: {:?}",
        replies[2]
    );
    assert!(
        failed(&replies[3]),
        "bound worker must reject unknown worker field on submit: {:?}",
        replies[3]
    );
    assert_eq!(fake.calls(), ["ties w-env-0", "refused Result of w-env-0"]);
}

#[test]
fn external_check_without_worker_targets_job_even_with_warm_idle_seats() {
    use fair_protocol::views::{ActiveSlot, SlotKind};

    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = machine.side.host(root.path());
    let w0: SessionId = "w-idle-0".parse().unwrap();
    let w1: SessionId = "w-work-1".parse().unwrap();
    fake.set_active_slots(vec![
        ActiveSlot {
            slot: "s0".parse().unwrap(),
            worker: w0,
            kind: SlotKind::Task,
            working: false,
            tile: None,
            worktree: root.path().join(".fairbanks/clones/s0"),
            told: Vec::new(),
        },
        ActiveSlot {
            slot: "s1".parse().unwrap(),
            worker: w1,
            kind: SlotKind::Task,
            working: true,
            tile: None,
            worktree: root.path().join(".fairbanks/clones/s1"),
            told: Vec::new(),
        },
    ]);

    let replies = run(
        machine.plugin("orch-check", None),
        root.path(),
        &[
            call(1, "start", r#"{"mode":"external"}"#),
            call(2, "check", r#"{"name":"cargo_test"}"#),
            call(3, "check", r#"{"name":"cargo_test","worker":"w-work-1"}"#),
            // Implicit worker routing skips idle seats and routes to the one working seat.
            call(4, "ties", "{}"),
        ],
    );
    assert!(!failed(&replies[0]), "{:?}", replies[0]);
    assert!(!failed(&replies[1]), "{:?}", replies[1]);
    assert!(!failed(&replies[2]), "{:?}", replies[2]);
    assert!(!failed(&replies[3]), "{:?}", replies[3]);
    assert_eq!(
        fake.calls(),
        [
            "resume",
            "check cargo_test on the job",
            "check cargo_test on w-work-1",
            "ties w-work-1",
        ]
    );
}

/// The host reads the design at the checkout's top, so a check from a project below it goes to that project unless the call names the job.
#[test]
fn a_check_from_a_project_below_the_top_reads_that_project() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let project = root.path().join("lib");
    Disk::make_dir(&project).unwrap();
    let job = JobHash::of(&Disk::resolved(root.path()).unwrap().unwrap());
    let replies = run(
        machine.plugin("nested", None),
        &project,
        &[
            call(1, "start", r#"{"mode":"external"}"#),
            call(2, "check", r#"{"name":"design"}"#),
            call(
                3,
                "check",
                &format!(r#"{{"name":"cargo_test","job":"{job}"}}"#),
            ),
        ],
    );
    assert!(!failed(&replies[0]), "{:?}", replies[0]);
    assert!(
        failed(&replies[1]) && text(&replies[1]).contains("lib is a project below the top"),
        "{:?}",
        replies[1]
    );
    assert!(!failed(&replies[2]), "{:?}", replies[2]);
    let calls = machine.side.host(root.path()).calls();
    assert_eq!(calls, ["resume", "check cargo_test on the job"]);
}

/// A serving session's check with a task under way is of the task's workspace, wherever the session stands.
#[test]
fn a_serving_sessions_check_with_a_task_under_way_goes_to_its_host() {
    use fair_protocol::views::{ActiveSlot, SlotKind};

    let (machine, root) = (Machine::new(), TempDir::repo());
    let project = root.path().join("lib");
    Disk::make_dir(&project).unwrap();
    let fake = machine.side.host(root.path());
    fake.set_active_slots(vec![ActiveSlot {
        slot: "s0".parse().unwrap(),
        worker: FakeService::WORKER.parse().unwrap(),
        kind: SlotKind::Task,
        working: true,
        tile: None,
        worktree: root.path().join(".fairbanks/clones/s0"),
        told: Vec::new(),
    }]);
    run(
        machine.plugin("serving", None),
        &project,
        &[
            call(1, "start", r#"{"mode":"in_session"}"#),
            call(2, "check", r#"{"name":"design"}"#),
        ],
    );
    let checked = format!("check design on {}", FakeService::WORKER);
    assert!(fake.calls().contains(&checked), "{:?}", fake.calls());
}

#[test]
fn env_session_side_reader_and_reviewer_and_dismissed_worker_never_escalate() {
    use fair_protocol::views::{ActiveSlot, SlotKind};

    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    fake.set_mode(HostMode::External);
    let reader: SessionId = "w-reader".parse().unwrap();
    let reviewer: SessionId = "w-reviewer".parse().unwrap();
    let retired: SessionId = "w-retired".parse().unwrap();
    fake.set_active_slots(vec![
        ActiveSlot {
            slot: "reader1".parse().unwrap(),
            worker: reader.clone(),
            kind: SlotKind::Reader,
            working: true,
            tile: None,
            worktree: root.path().join(".fairbanks/clones/reader1"),
            told: Vec::new(),
        },
        ActiveSlot {
            slot: "review1".parse().unwrap(),
            worker: reviewer.clone(),
            kind: SlotKind::Reviewer,
            working: true,
            tile: None,
            worktree: root.path().join(".fairbanks/clones/review1"),
            told: Vec::new(),
        },
    ]);
    let _served = serve(root.path(), &fake);

    let make_plugin = |id: SessionId| {
        Plugin::new(
            Arc::new(fair_agent::EnvSessionSide::new(id, None)),
            machine.home(),
            Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
            fair_base::OwnWords::words(&ARMS).widen(),
        )
        .with_swap(None)
    };

    // Reader lists `reading` (not `submit`) and can call `reading`.
    let reader_replies = run(
        make_plugin(reader),
        root.path(),
        &[
            request(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
            call(
                2,
                "reading",
                r#"{"intent":"update","kinds":{"design/a.fair":"technical_change"}}"#,
            ),
        ],
    );
    let reader_tools: Vec<&str> = result(&reader_replies[0])
        .tools
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert!(reader_tools.contains(&"reading"), "{reader_tools:?}");
    assert!(!reader_tools.contains(&"submit"), "{reader_tools:?}");
    assert!(!failed(&reader_replies[1]), "{:?}", reader_replies[1]);

    // Reviewer lists `reviewed` (not `submit`) and can call `reviewed`.
    let reviewer_replies = run(
        make_plugin(reviewer),
        root.path(),
        &[
            request(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
            call(2, "reviewed", r#"{"closes":{}}"#),
        ],
    );
    let reviewer_tools: Vec<&str> = result(&reviewer_replies[0])
        .tools
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert!(reviewer_tools.contains(&"reviewed"), "{reviewer_tools:?}");
    assert!(!reviewer_tools.contains(&"submit"), "{reviewer_tools:?}");
    assert!(!failed(&reviewer_replies[1]), "{:?}", reviewer_replies[1]);

    // A retired EnvSessionSide worker receives an empty tool list and never escalates to person tools.
    let retired_replies = run(
        make_plugin(retired),
        root.path(),
        &[
            request(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
            call(2, "start", "{}"),
        ],
    );
    assert!(
        result(&retired_replies[0]).tools.is_empty(),
        "retired bound worker must list no tools: {:?}",
        result(&retired_replies[0]).tools
    );
    assert!(
        failed(&retired_replies[1]),
        "retired bound worker must not escalate to start: {:?}",
        retired_replies[1]
    );
}

#[test]
fn joining_background_host_with_external_mode_warns_about_mode_mismatch() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    fake.set_mode(HostMode::Background);
    let _served = serve(root.path(), &fake);

    let replies = run(
        machine.plugin("joiner", None),
        root.path(),
        &[call(1, "start", r#"{"mode":"external"}"#)],
    );
    assert!(!failed(&replies[0]), "{:?}", replies[0]);
    let joined = text(&replies[0]);
    assert!(
        joined.contains("Another session already serves the host")
            && joined.contains("The host runs its tasks as that session started it"),
        "expected mode-mismatch warning on join: {joined}"
    );
}

#[test]
fn joining_external_host_lists_supervisor_tools_only_without_orchestrator_tools() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    fake.set_mode(HostMode::External);
    let _served = serve(root.path(), &fake);

    let replies = run(
        machine.plugin("supervisor", None),
        root.path(),
        &[
            request(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#),
            request(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            call(2, "start", "{}"),
            request(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#),
            call(4, "status", "{}"),
            call(5, "poll", "{}"),
        ],
    );
    let by_id = |id: u64| {
        replies
            .iter()
            .find(|msg| msg.id == Some(id))
            .unwrap_or_else(|| panic!("missing reply for id {id}: {replies:?}"))
    };
    assert!(!failed(by_id(2)), "{:?}", by_id(2));
    assert!(
        !text(by_id(2)).contains("whatever mode this call asks"),
        "omitting mode should join cleanly without warning: {}",
        text(by_id(2))
    );
    let listed: Vec<&str> = result(by_id(3))
        .tools
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    for expected in ["status", "events", "show", "answer", "decide", "finish"] {
        assert!(
            listed.contains(&expected),
            "missing {expected} in {listed:?}"
        );
    }
    for forbidden in ["poll", "bind", "unbind", "brief", "submit"] {
        assert!(
            !listed.contains(&forbidden),
            "joined external client must not list {forbidden}: {listed:?}"
        );
    }
    assert!(!failed(by_id(4)), "{:?}", by_id(4));
    assert!(failed(by_id(5)), "joined client must not call poll");
}

#[test]
fn joining_external_host_with_explicit_external_mode_warns_about_mode_mismatch() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    fake.set_mode(HostMode::External);
    let _served = serve(root.path(), &fake);

    let replies = run(
        machine.plugin("joiner-ext", None),
        root.path(),
        &[call(1, "start", r#"{"mode":"external"}"#)],
    );
    assert!(!failed(&replies[0]), "{:?}", replies[0]);
    let joined = text(&replies[0]);
    assert!(
        joined.contains("Another session already serves the host")
            && joined.contains("The host runs its tasks as that session started it"),
        "expected mode-mismatch warning on external join: {joined}"
    );
}

#[test]
fn start_without_mode_delegates_to_configured_orchestrator_and_joins_as_supervisor() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let cfg = TempDir::new();
    cfg.path()
        .join("local.toml")
        .write_whole(&Whole(
            "orchestrator = [\"orch-bin\", \"fairbanks\", \"ensure\"]\n".to_owned(),
        ))
        .unwrap();

    let fake = Arc::new(FakeService::default());
    fake.set_mode(HostMode::External);
    let root_path = root.path().to_path_buf();
    let fake_for_script = Arc::clone(&fake);
    let served_guard = Arc::new(Mutex::new(None));
    let served_for_script = Arc::clone(&served_guard);
    let runner = Arc::new(fair_os::Scripted::new(move |_run| {
        *served_for_script.lock().unwrap() = Some(serve(&root_path, &fake_for_script));
        Ok(fair_os::End::fake(
            fair_os::By::Exit(fair_os::Exit::Code(0)),
            fair_os::Printed::fake(fair_os::Emitted::empty(), fair_os::Emitted::empty()),
        ))
    }));

    let plugin = Plugin::new(
        Arc::new(FakeSession::new("sup-orch".parse().ok(), None)),
        machine.home().with_config(cfg.path().to_path_buf()),
        Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
        fair_base::OwnWords::words(&ARMS).widen(),
    )
    .with_swap(None)
    .with_runner(Arc::clone(&runner) as Arc<dyn fair_os::Runner>);

    let replies = run(
        plugin,
        root.path(),
        &[
            call(1, "start", "{}"),
            request(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#),
            call(3, "status", "{}"),
        ],
    );
    drop(served_guard);

    let runs = runner.given(|run, handling| {
        let words: Vec<String> = std::iter::once(run.command().get_program())
            .chain(run.command().get_args())
            .map(|arg| Path::new(arg).display().to_string())
            .collect();
        (words, run.leaves(), handling)
    });
    assert_eq!(
        runs,
        vec![(
            vec![
                "orch-bin".to_owned(),
                "fairbanks".to_owned(),
                "ensure".to_owned(),
                root.path().display().to_string(),
            ],
            true,
            fair_os::Handling::Wait,
        )]
    );

    assert!(!failed(&replies[0]), "{:?}", replies[0]);
    assert!(
        text(&replies[0]).contains("through the configured orchestrator"),
        "{}",
        text(&replies[0])
    );
    assert!(
        machine.side.starts().is_empty(),
        "orchestrator path must not claim host in-process: {:?}",
        machine.side.starts()
    );
    let listed: Vec<&str> = result(&replies[1])
        .tools
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert!(listed.contains(&"status"), "{listed:?}");
    assert!(!listed.contains(&"poll"), "{listed:?}");
    assert!(!failed(&replies[2]), "{:?}", replies[2]);
}

#[test]
fn start_with_explicit_external_mode_bypasses_configured_orchestrator() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let cfg = TempDir::new();
    cfg.path()
        .join("local.toml")
        .write_whole(&Whole("orchestrator = [\"should-not-run\"]\n".to_owned()))
        .unwrap();

    let runner = Arc::new(fair_os::Scripted::new(|_run| {
        panic!("explicit mode must bypass configured orchestrator");
    }));

    let plugin = Plugin::new(
        Arc::new(FakeSession::new("subagent-orch".parse().ok(), None)),
        machine.home().with_config(cfg.path().to_path_buf()),
        Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
        fair_base::OwnWords::words(&ARMS).widen(),
    )
    .with_swap(None)
    .with_runner(Arc::clone(&runner) as Arc<dyn fair_os::Runner>);

    let replies = run(
        plugin,
        root.path(),
        &[
            call(1, "start", r#"{"mode":"external"}"#),
            request(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#),
        ],
    );
    assert_eq!(runner.given(|_, _| ()).len(), 0);
    assert!(!failed(&replies[0]), "{:?}", replies[0]);
    assert_eq!(machine.side.starts(), [(Some(HostMode::External), false)]);
    let listed: Vec<&str> = result(&replies[1])
        .tools
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert!(listed.contains(&"poll"), "{listed:?}");
}

#[test]
fn failing_or_unanswered_orchestrator_returns_error_and_leaves_job_unlinked() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let cfg = TempDir::new();
    cfg.path()
        .join("local.toml")
        .write_whole(&Whole("orchestrator = [\"fail-orch\"]\n".to_owned()))
        .unwrap();

    let fail_runner = Arc::new(fair_os::Scripted::new(|_run| {
        Ok(fair_os::End::fake(
            fair_os::By::Exit(fair_os::Exit::Code(7)),
            fair_os::Printed::fake(
                fair_os::Emitted::empty(),
                fair_os::Emitted::whole(&Whole("boom\n".to_owned())),
            ),
        ))
    }));
    let plugin = Plugin::new(
        Arc::new(FakeSession::new("fail-orch".parse().ok(), None)),
        machine.home().with_config(cfg.path().to_path_buf()),
        Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
        fair_base::OwnWords::words(&ARMS).widen(),
    )
    .with_swap(None)
    .with_runner(fail_runner as Arc<dyn fair_os::Runner>);

    let replies = run(plugin, root.path(), &[call(1, "start", "{}")]);
    assert!(failed(&replies[0]), "{:?}", replies[0]);
    assert!(
        text(&replies[0]).contains("boom") && text(&replies[0]).contains("code 7"),
        "{}",
        text(&replies[0])
    );
    assert_eq!(machine.home().jobs(), Vec::<fair_base::Resolved>::new());

    // Clean exit with no socket answered also returns an error and leaves the job unlinked.
    let quiet_runner = Arc::new(fair_os::Scripted::new(|_run| {
        Ok(fair_os::End::fake(
            fair_os::By::Exit(fair_os::Exit::Code(0)),
            fair_os::Printed::fake(fair_os::Emitted::empty(), fair_os::Emitted::empty()),
        ))
    }));
    let plugin = Plugin::new(
        Arc::new(FakeSession::new("quiet-orch".parse().ok(), None)),
        machine.home().with_config(cfg.path().to_path_buf()),
        Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
        fair_base::OwnWords::words(&ARMS).widen(),
    )
    .with_swap(None)
    .with_runner(quiet_runner as Arc<dyn fair_os::Runner>);

    let replies = run(plugin, root.path(), &[call(1, "start", "{}")]);
    assert!(failed(&replies[0]), "{:?}", replies[0]);
    assert!(
        text(&replies[0]).contains("no host answered on the job socket"),
        "{}",
        text(&replies[0])
    );
    assert_eq!(machine.home().jobs(), Vec::<fair_base::Resolved>::new());
}

#[test]
fn a_refusal_reads_by_its_number_and_a_line_saved_without_one_still_reads() {
    let role = Role::Works(Returns::Read);
    let line = |json: &str| {
        let fair_form::Json(told) =
            <fair_form::Json<Told> as fair_form::Format>::read_bytes(json.as_bytes()).unwrap();
        rendered(&told, role)
    };
    let refused = "If it is your newest, fix it and call reading again.";
    let commit = "0123456789012345678901234567890123456789";
    assert_eq!(
        line(r#"{"engine":{"refused":"no_kinds"}}"#),
        format!(
            "Reading refused: the reading gives no kinds, while the span changes files. {refused}"
        )
    );
    assert!(
        line(&format!(
            r#"{{"engine":{{"refused":{{"not_in_span":"code:{commit}"}}}}}}"#
        ))
        .starts_with("Reading refused: commit `")
    );
    assert_eq!(
        line(r#"{"engine":{"refused":{"of":2,"why":"no_kinds"}}}"#),
        format!(
            "Reading 2 refused: the reading gives no kinds, while the span changes files. {refused}"
        )
    );
    assert_eq!(
        line(r#"{"engine":{"reported":"closes"}}"#),
        "Noted: the row closes when the change lands."
    );
    assert!(
        line(r#"{"engine":{"reported":{"refused":"no_place"}}}"#).starts_with("Finding refused: ")
    );
    assert_eq!(
        line(r#"{"engine":{"reported":{"of":1,"outcome":{"opened":"note unsatisfiable"}}}}"#),
        "Finding 1 saved as `note unsatisfiable`. It opens when the change lands."
    );
    assert_eq!(
        line(r#"{"engine":{"reported":{"of":3,"outcome":"closes"}}}"#),
        "Finding 3 noted: the row closes when the change lands."
    );
    assert!(
        line(r#"{"engine":{"reported":{"of":3,"outcome":{"refused":"no_place"}}}}"#)
            .starts_with("Finding 3 refused: ")
    );
}

#[test]
fn a_later_reading_is_answered_by_its_number_and_a_refused_call_names_itself() {
    let role = Role::Works(Returns::Read);
    let ack = |of: &str| {
        let fair_form::Json(of) =
            <fair_form::Json<_> as fair_form::Format>::read_bytes(of.as_bytes()).unwrap();
        rendered(&fair_protocol::calls::Answered::Reading(of), role)
    };
    assert!(
        ack("1").starts_with("Reading 1 is in. End your turn"),
        "{}",
        ack("1")
    );
    assert!(
        ack("2").starts_with("Reading 2 is in. End your turn"),
        "{}",
        ack("2")
    );
    let tools = serde_json::to_value(crate::tools::list(
        &[role],
        &fair_base::OwnWords::words(&ARMS).widen(),
        None,
    ));
    let tools = tools.unwrap().to_string();
    assert!(
        tools.contains("A newer reading takes the place of one still being judged."),
        "{tools}"
    );
    assert!(ack("2").contains("the verdict on reading 2 arrives on the feed"));
    let why = fair_protocol::Error::from(fair_protocol::CallRefused::ReviewPaused);
    let told = Told::CallRefused {
        returns: Returns::Read,
        why,
    };
    let words = rendered(&told, role);
    assert!(
        words.starts_with("Your last call of reading was refused: the host is paused"),
        "{words}"
    );
    assert!(words.ends_with(&rendered(&Told::Unreturned(Returns::Read), role)));
}

#[test]
fn a_start_hands_its_deliverables_to_the_configured_orchestrator() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let cfg = TempDir::new();
    cfg.path()
        .join("local.toml")
        .write_whole(&Whole("orchestrator = [\"orch-bin\"]\n".to_owned()))
        .unwrap();
    let runner = Arc::new(fair_os::Scripted::new(|_run| {
        Ok(fair_os::End::fake(
            fair_os::By::Exit(fair_os::Exit::Code(1)),
            fair_os::Printed::fake(fair_os::Emitted::empty(), fair_os::Emitted::empty()),
        ))
    }));
    let plugin = Plugin::new(
        Arc::new(FakeSession::new("sup-words".parse().ok(), None)),
        machine.home().with_config(cfg.path().to_path_buf()),
        Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
        fair_base::OwnWords::words(&ARMS).widen(),
    )
    .with_swap(None)
    .with_runner(Arc::clone(&runner) as Arc<dyn fair_os::Runner>);

    run(
        plugin,
        root.path(),
        &[call(1, "start", r#"{"deliverables":["page","design"]}"#)],
    );

    let runs = runner.given(|run, _| {
        (run.command().get_args())
            .map(|arg| Path::new(arg).display().to_string())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        runs,
        vec![vec![
            root.path().display().to_string(),
            "--deliverables".to_owned(),
            "design,page".to_owned(),
        ]]
    );
}

#[test]
fn a_start_names_its_deliverables_and_joining_a_host_with_others_warns() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let started = run(
        machine.plugin("names", None),
        root.path(),
        &[call(
            1,
            "start",
            r#"{"mode":"background","deliverables":["page"]}"#,
        )],
    );
    assert!(
        text(&started[0]).contains("It works on the deliverables page alone."),
        "{}",
        text(&started[0])
    );

    let (machine, root) = (Machine::new(), TempDir::repo());
    let fake = Arc::new(FakeService::default());
    let _served = serve(root.path(), &fake);
    for arguments in [
        r#"{"deliverables":["code"]}"#,
        r#"{"mode":"background","deliverables":["code"]}"#,
    ] {
        let joined = run(
            machine.plugin("joins", None),
            root.path(),
            &[call(1, "start", arguments)],
        );
        assert!(
            text(&joined[0]).contains(
                "The host works on every deliverable, whatever deliverables this call names."
            ),
            "{}",
            text(&joined[0])
        );
    }
}

#[test]
fn an_empty_list_of_deliverables_starts_nothing() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let replies = run(
        machine.plugin("empty", None),
        root.path(),
        &[call(1, "start", r#"{"deliverables":[]}"#)],
    );
    assert!(failed(&replies[0]), "{:?}", replies[0]);
    assert!(
        text(&replies[0]).contains("the list of deliverables is empty"),
        "{}",
        text(&replies[0])
    );
    assert_eq!(machine.side.starts().len(), 0);
}

#[test]
fn start_on_a_project_below_the_top_of_a_checkout_is_refused_and_starts_nothing() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let nested = root.path().join("nested");
    Disk::make_dir(&nested.join("design")).unwrap();
    (nested.join("design/project.fair"))
        .write_whole(&Whole("# fair 1.0\n".to_owned()))
        .unwrap();
    let plain = root.path().join("plain");
    Disk::make_dir(&plain).unwrap();

    let refused = run(
        machine.plugin("nested", None),
        root.path(),
        &[call(1, "start", r#"{"job":"nested"}"#)],
    );
    assert!(failed(&refused[0]), "{:?}", refused[0]);
    assert!(
        text(&refused[0]).contains("lies inside a checkout and is not its root"),
        "{}",
        text(&refused[0])
    );
    let from_within = run(
        machine.plugin("within", None),
        &nested,
        &[call(1, "start", "{}")],
    );
    assert!(failed(&from_within[0]), "{:?}", from_within[0]);
    assert_eq!(machine.side.starts().len(), 0);

    let started = run(
        machine.plugin("plain", None),
        root.path(),
        &[call(1, "start", r#"{"job":"plain"}"#)],
    );
    assert!(!failed(&started[0]), "{:?}", started[0]);
}

#[test]
fn a_second_start_and_a_launched_host_warn_of_other_deliverables() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let again = run(
        machine.plugin("again", None),
        root.path(),
        &[
            call(1, "start", r#"{"mode":"background"}"#),
            call(2, "start", r#"{"deliverables":["page"]}"#),
        ],
    );
    assert!(
        text(&again[1]).contains(
            "The host works on every deliverable, whatever deliverables this call names."
        ),
        "{}",
        text(&again[1])
    );

    let (machine, root) = (Machine::new(), TempDir::repo());
    let cfg = TempDir::new();
    cfg.path()
        .join("local.toml")
        .write_whole(&Whole("orchestrator = [\"orch-bin\"]\n".to_owned()))
        .unwrap();
    // The launcher starts a host that works on everything, whatever it is told.
    let fake = Arc::new(FakeService::default());
    fake.set_mode(HostMode::External);
    let root_path = root.path().to_path_buf();
    let served = Arc::new(Mutex::new(None));
    let served_for_script = Arc::clone(&served);
    let runner = Arc::new(fair_os::Scripted::new(move |_run| {
        *served_for_script.lock().unwrap() = Some(serve(&root_path, &fake));
        Ok(fair_os::End::fake(
            fair_os::By::Exit(fair_os::Exit::Code(0)),
            fair_os::Printed::fake(fair_os::Emitted::empty(), fair_os::Emitted::empty()),
        ))
    }));
    let plugin = Plugin::new(
        Arc::new(FakeSession::new("sup-ignored".parse().ok(), None)),
        machine.home().with_config(cfg.path().to_path_buf()),
        Arc::clone(&machine.side) as Arc<dyn fair_protocol::HostSide>,
        fair_base::OwnWords::words(&ARMS).widen(),
    )
    .with_swap(None)
    .with_runner(runner as Arc<dyn fair_os::Runner>);
    let launched = run(
        plugin,
        root.path(),
        &[call(1, "start", r#"{"deliverables":["page"]}"#)],
    );
    drop(served);
    assert!(
        text(&launched[0]).contains(
            "The host works on every deliverable, whatever deliverables this call names."
        ),
        "{}",
        text(&launched[0])
    );
}

#[test]
fn a_restarted_server_takes_back_its_host_on_its_deliverables() {
    let (machine, root) = (Machine::new(), TempDir::repo());
    let carry: Carry = format!(
        r#"{{"initialized":true,"jobs":[{{"root":"{}","hold":{{"Served":{{"paused":true,"mode":"in_session","deliverables":["page"]}}}},"after":null}}]}}"#,
        root.path().display()
    )
    .parse()
    .unwrap();
    serve_script(
        machine.plugin("sup", None),
        root.path(),
        Some(carry),
        vec![Some(line(&call(1, "status", "{}")))],
    );
    let asked = machine.side.asked_for.lock().unwrap().clone();
    assert_eq!(asked, [Active::try_from(vec!["page".to_owned()]).ok()]);
}
