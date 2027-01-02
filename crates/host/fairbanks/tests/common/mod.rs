//! What the host's tests share: a host whose reader returns a plain reading,
//! so a test of carrying commits its edit and goes on from there.

#![expect(dead_code, reason = "each test binary uses part of this")]

pub(crate) mod cargo;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use fair_agent::{
    Access, AgentError, Backend, Backends, Fake, Launch, Launcher, Observed, PlacedLaunch,
    SessionId, SessionName, Sessions, Usage, Workdir,
};
use fair_base::{BranchName, Fails, Failure, ModelName, NamedPath, Plainly, RuntimeDir};
use fair_carry::{
    ChangeDetails, ChangeId, Decided, Decision, GivenIndex, IndexSource, Row, RowsPage, Said,
    Target, Tell, TileKey, Verdict,
};
use fair_form::{Format as _, Whole};
use fair_host::{Host, Options, SlowWork, Testing};
use fair_os::{Disk, End, Processes, Run, Runner as _, WholeFile as _};
use fair_project::{Claim, Departures, NamedLine, OnLine, StatedTie, StatedTies};
use fair_protocol::calls::{self, Decides};
use fair_protocol::events::{Event, EventChoice, Fact, FeedItem, Told};
use fair_protocol::statements::ScopedRun;
use fair_protocol::views::{
    Brief, CheckReply, CrewMember, Details, DryRun, EventWaits, Finished, Ran, ReviewReply,
    StepReply,
};
use fair_protocol::{
    Active, Caller, Error, EventId, HostLock, HostMode, HostSocket, Service, ShowOf, StartAsk,
};

use cargo::CannedCargo;

/// `words`, as the test says them.
pub(crate) fn said(words: impl std::fmt::Display) -> fair_base::CrateWords {
    fair_base::said!(&words.to_string())
}

/// A synthetic failure a test constructs when a worker's feed refuses a hand-back.
#[derive(Debug)]
struct FeedFailure(String);

fair_base::error!(FeedFailure: fair_base::Uncited {
    FeedFailure(text) => [text(text)],
});

impl Fails for FeedFailure {
    fn failure(&self) -> Failure {
        Failure::REFUSED
    }
}

/// `text` read as the wire reads a string into `T`.
pub(crate) fn from_text<T: serde::de::DeserializeOwned>(text: &str) -> T {
    use serde::de::IntoDeserializer as _;
    let read: Result<T, serde::de::value::Error> = T::deserialize(text.into_deserializer());
    read.expect("a string read as its type")
}

/// `words` as the worker or the person a test plays sent them.
pub(crate) fn sent(words: &str) -> fair_base::SentWords {
    fair_base::SentWords::for_test(words)
}

/// A finish that merges a tooled job's design.
pub(crate) const MERGE: calls::Finish = calls::Finish {
    design: fair_project::DesignAtFinish::Merge,
};

/// A reading as a worker or a person states it, its commits named by their lines.
pub(crate) type Given = fair_project::Given<NamedLine>;

/// The run a person asks with the `run` tool's arguments `json`, read as the tool reads them.
pub(crate) fn ask(json: &str) -> Result<ScopedRun, Error> {
    match fair_form::Json::<ScopedRun>::read_bytes(json.as_bytes()) {
        Ok(fair_form::Json(run)) => Ok(run),
        Err(fault) => Err(Error::misnamed(&fault)),
    }
}

/// The reading that says `intent`, with the kind of each changed file of `kinds`, as a reader or a person states it.
pub(crate) fn reading(intent: &str, kinds: &[(&str, fair_base::EditKind)]) -> Given {
    Given {
        intent: sent(intent),
        kinds: (kinds.iter())
            .map(|(path, kind)| (path.parse().unwrap(), *kind))
            .collect(),
        ..Given::default()
    }
}

/// What a worker's result came to, as its feed told it: the text of each row its layer found, which lands with it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Taken {
    /// The text of each row.
    pub(crate) advice: Vec<String>,
}

/// What `worker`'s feed tells it once `act` called the host for it, oldest first.
pub(crate) fn told<T>(
    service: &dyn Service,
    worker: &SessionId,
    act: impl FnOnce() -> Result<T, Error>,
) -> Result<Vec<Told>, Error> {
    let caller = Caller::worker(worker);
    let feed = service.feed(&caller);
    act()?;
    let told = (feed.try_iter())
        .filter_map(|item| match item {
            FeedItem::Worker(told) => Some(told),
            _ => None,
        })
        .collect();
    service.feed_closed(&caller, feed, None);
    Ok(told)
}

/// Renders one worker feed item to plain text for assertions.
pub(crate) fn render_told(told: &Told) -> String {
    match told {
        Told::Engine(Tell::Judged { of, verdict }) => {
            let plain = |refused: &[_]| {
                refused
                    .iter()
                    .map(|item| Plainly(item).to_string())
                    .collect()
            };
            let (said, rows): (&str, Vec<String>) = match verdict {
                Verdict::Holds { advice } => (
                    "accepted",
                    advice
                        .iter()
                        .map(|row| Plainly(row.text()).to_string())
                        .collect(),
                ),
                Verdict::SentBack { refused } => ("sent back", plain(refused)),
                Verdict::Stuck { refused } => ("stuck", plain(refused)),
            };
            format!("Submit {of}: {said}\n{}", rows.join("\n"))
        }
        Told::Engine(Tell::Reported(said)) => match (said.of, &said.outcome) {
            (None, outcome) => Plainly(outcome).to_string(),
            (Some(of), fair_protocol::prelude::ReportOutcome::Refused(why)) => {
                format!("Finding {of} refused: {}.", Plainly(why))
            }
            (Some(of), fair_protocol::prelude::ReportOutcome::Opened(id)) => {
                format!("Finding {of} saved as `{id}`. It opens when the change lands.")
            }
            (Some(of), outcome) => {
                let said = Plainly(outcome).to_string();
                match said.strip_prefix("Noted: ") {
                    Some(rest) => format!("Finding {of} noted: {rest}"),
                    None => format!("Finding {of}: {said}"),
                }
            }
        },
        Told::Engine(Tell::Refused(said)) => format!(
            "Reading{} refused: {}. If it is your newest, fix it and call reading again.",
            said.of.map_or_default(|of| format!(" {of}")),
            Plainly(&said.why)
        ),
        Told::Engine(tell @ (Tell::GoOn | Tell::Ended(_))) => format!("{tell:?}"),
        Told::NewTask => "You have a new task. Call brief to read it.".to_owned(),
        Told::CheckEnded(CheckReply::Ran { result, .. }) => {
            format!(
                "{}: {}\n{}",
                result.check(),
                result.outcome(),
                Plainly(&result.excerpt())
            )
        }
        Told::CheckEnded(CheckReply::Queued(status)) => {
            format!("{} queued", status.check())
        }
        Told::Ruled(ruling) => Plainly(ruling).to_string(),
        Told::Unreturned(returns) => {
            let tool = match returns {
                fair_protocol::Returns::Result => "submit",
                fair_protocol::Returns::Read => "reading",
                fair_protocol::Returns::Review => "reviewed",
            };
            format!("Hand your task back with {tool}.")
        }
        Told::CallRefused { returns, why } => {
            let tool = match returns {
                fair_protocol::Returns::Result => "submit",
                fair_protocol::Returns::Read => "reading",
                fair_protocol::Returns::Review => "reviewed",
            };
            let how = render_told(&Told::Unreturned(*returns));
            format!("Your last call of {tool} was refused: {why}\n{how}")
        }
        Told::SupervisorOpen(events) => {
            let ids: Vec<String> = events.iter().map(ToString::to_string).collect();
            format!("Open events wait on the supervisor: {}.", ids.join(", "))
        }
    }
}

/// What `worker`'s feed tells it once `hand` handed its task back: its result taken, with its advice, or refused with what the feed told it.
pub(crate) fn taken<T>(
    service: &dyn Service,
    worker: &SessionId,
    hand: impl FnOnce() -> Result<T, Error>,
) -> Result<Taken, Error> {
    // Lines told before the hand-back, such as an answer or a set aside the worker's feed had not taken, come first; the verdict is the last.
    let verdict = told(service, worker, hand)?
        .into_iter()
        .rev()
        .find(|told| !matches!(told, Told::Ruled(_) | Told::NewTask));
    match verdict {
        Some(Told::Engine(Tell::Judged {
            verdict: Verdict::Holds { advice },
            ..
        })) => Ok(Taken {
            advice: advice
                .iter()
                .map(|row| Plainly(row.text()).to_string())
                .collect(),
        }),
        Some(told) => Err(Error::failed(&FeedFailure(render_told(&told)))),
        None => Err(Error::failed(&FeedFailure(
            "the worker's feed told it nothing".to_owned(),
        ))),
    }
}

/// A brief as its worker or reviewer reads it.
pub(crate) fn heard(brief: &Brief) -> String {
    match brief {
        Brief::Task(task) => {
            let mut out = String::new();
            if task.reset {
                out.push_str("Your workspace was reset to this task's input.\n\n");
            }
            if task.kept {
                out.push_str("Your workspace keeps the previous worker's edits.\n\n");
            }
            if task.design {
                out.push_str(
                    "This task carries back to the design; call the design tool to edit it.\n\n",
                );
            }
            let _ = write!(out, "{}", task.task);
            if !task.questions.is_empty() {
                out.push_str("\n\nQuestions:\n");
                for asked in &task.questions {
                    let _ = writeln!(out, "- {}: {}", asked.id, asked.question);
                    let _ = match &asked.answer {
                        Some(answer) => writeln!(out, "  Answer: {answer}"),
                        None => writeln!(out, "  Not answered yet."),
                    };
                }
            }
            out
        }
        Brief::Review(review) => {
            let mut out = String::new();
            let _ = writeln!(
                out,
                "Review range {}..{} (fork {})",
                review.from, review.to, review.fork
            );
            if let Some(change) = review.running {
                let _ = writeln!(out, "Running change: {change}");
            }
            for stat in &review.changed {
                let _ = writeln!(out, "{}", stat.path);
            }
            for msg in &review.messages {
                let _ = writeln!(out, "{msg}");
            }
            for event in &review.decisions {
                let _ = writeln!(out, "{}", Plainly(event));
            }
            for row in &review.rows {
                let _ = writeln!(out, "{} {}: {}", row.id(), row.at(), Plainly(row.text()));
            }
            let design = Plainly(&review.design).to_string();
            if !design.is_empty() {
                let _ = writeln!(out, "{design}");
            }
            out
        }
    }
}

/// Renders an event to plain text for assertions.
pub(crate) fn event_text(event: &Event) -> String {
    Plainly(event).to_string()
}

/// The agent driver's fake runtime, with the sessions sorted by the role the
/// host launched them in, and beside it the code index a test host reads.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeBackend {
    runtime: Fake,
    index: GivenIndex,
    launches: Arc<Mutex<LaunchControl>>,
}

#[derive(Debug, Default)]
struct LaunchControl {
    panics: bool,
    fail_remaining: usize,
    failed: usize,
    retires_failing: usize,
    parks_failing: usize,
}

#[derive(Clone)]
struct ControlledFake {
    runtime: Fake,
    launches: Arc<Mutex<LaunchControl>>,
}

impl Backend for ControlledFake {
    fn sessions(&self) -> Sessions {
        self.runtime.sessions()
    }

    fn model(&self, tier: fair_base::Tier) -> Option<ModelName> {
        self.runtime.model(tier)
    }

    fn wake(&self, session: &SessionId) -> Result<(), AgentError> {
        self.runtime.wake(session)
    }

    fn park(&self, session: &SessionId) -> Result<(), AgentError> {
        {
            let mut control = self.launches.lock().unwrap_or_else(PoisonError::into_inner);
            if control.parks_failing > 0 {
                control.parks_failing -= 1;
                return Err(AgentError::ran(said("park refused")));
            }
        }
        self.runtime.park(session)
    }

    fn observe(&self) -> Result<Vec<Observed>, AgentError> {
        self.runtime.observe()
    }

    fn longest_quiet(&self) -> Option<Duration> {
        self.runtime.longest_quiet()
    }

    fn fullest_context(&self) -> Option<u64> {
        self.runtime.fullest_context()
    }

    fn retire(&self, session: &SessionId) -> Result<(), AgentError> {
        {
            let mut control = self.launches.lock().unwrap_or_else(PoisonError::into_inner);
            if control.retires_failing > 0 {
                control.retires_failing -= 1;
                return Err(AgentError::ran(said("retire refused")));
            }
        }
        self.runtime.retire(session)
    }

    fn remove(&self, session: &SessionId) -> Result<(), AgentError> {
        self.runtime.remove(session)
    }

    fn forget(&self, dir: &Path) -> Result<(), AgentError> {
        self.runtime.forget(dir)
    }

    fn usage(&self, session: &SessionId) -> Option<Usage> {
        self.runtime.usage(session)
    }

    fn why_ended(&self, session: &SessionId) -> Result<Option<fair_base::CrateWords>, AgentError> {
        self.runtime.why_ended(session)
    }
}

impl Launcher for ControlledFake {
    fn launch(&self, placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError> {
        let panics = std::mem::take(
            &mut (self.launches.lock().unwrap_or_else(PoisonError::into_inner)).panics,
        );
        assert!(!panics, "launch panicked");
        let should_fail = {
            let mut control = self.launches.lock().unwrap_or_else(PoisonError::into_inner);
            if control.fail_remaining > 0 {
                control.fail_remaining -= 1;
                control.failed += 1;
                true
            } else {
                false
            }
        };
        if should_fail {
            return Err(AgentError::ran(said("launch refused")));
        }
        self.runtime.launch(placed)
    }
}

impl Backends for ControlledFake {
    fn backend(&self, main: &Path) -> Box<dyn Backend> {
        Box::new(ControlledFake {
            runtime: self.runtime.at(main),
            launches: Arc::clone(&self.launches),
        })
    }

    fn launcher(&self, main: &Path) -> Result<Box<dyn Launcher>, AgentError> {
        Ok(Box::new(ControlledFake {
            runtime: self.runtime.at(main),
            launches: Arc::clone(&self.launches),
        }))
    }
}

impl FakeBackend {
    /// A runtime with no sessions, whose code index reads as empty.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A runtime with no sessions whose sessions work in worktrees the host makes.
    pub(crate) fn in_caller_worktrees() -> Self {
        Self {
            runtime: Fake::new().in_caller_worktrees(),
            index: GivenIndex::default(),
            launches: Arc::new(Mutex::new(LaunchControl::default())),
        }
    }

    /// Fails the next `count` launch attempts with a runtime error.
    pub(crate) fn fail_launches(&self, count: usize) {
        self.launches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fail_remaining = count;
    }

    /// Makes the next launch attempt panic.
    pub(crate) fn panic_launch(&self) {
        self.launches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .panics = true;
    }

    /// Fails the next `count` retires of a session with a runtime error.
    pub(crate) fn fail_retires(&self, count: usize) {
        self.launches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retires_failing = count;
    }

    /// Fails the next `count` parks of a session with a runtime error.
    pub(crate) fn fail_parks(&self, count: usize) {
        self.launches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .parks_failing = count;
    }

    /// How many launch attempts failed so far.
    pub(crate) fn failed_launches(&self) -> usize {
        self.launches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .failed
    }

    /// Every launch of a worker on a change, readers apart.
    pub(crate) fn launched(&self) -> Vec<(SessionId, Launch, Workdir)> {
        (self.runtime.launched().into_iter())
            .filter(|(_, launch, _)| launch.access().worktree() && !reads(launch))
            .collect()
    }

    /// Every launch of a reader of an edit.
    pub(crate) fn readers(&self) -> Vec<(SessionId, Launch, Workdir)> {
        (self.runtime.launched().into_iter())
            .filter(|(_, launch, _)| reads(launch))
            .collect()
    }

    /// Every launch of a job's supervisor.
    pub(crate) fn supervisors(&self) -> Vec<(SessionId, Launch, Workdir)> {
        self.runtime.launched_as(Access::EditsCheckout)
    }

    /// Every launch of a reviewer.
    pub(crate) fn reviewers(&self) -> Vec<(SessionId, Launch, Workdir)> {
        (self.runtime.launched_as(Access::ReadsCheckout).into_iter())
            .filter(|(_, launch, _)| !reads(launch))
            .collect()
    }

    /// The code index a host of this runtime's tests reads.
    pub(crate) fn index(&self) -> IndexSource {
        IndexSource::Given(self.index.clone())
    }

    /// Makes each later read of the code index fail as `why`.
    pub(crate) fn fail_code_index(&self, why: &str) {
        self.index.fail(fair_base::said!(why));
    }

    /// Where the worker `name` of the repository whose main root is `root` works, as the runtime or the host puts it.
    pub(crate) fn worktree(&self, root: &Path, name: &SessionName) -> PathBuf {
        let fallback = || {
            RuntimeDir::of(root)
                .path()
                .join("clones")
                .join(name.as_str())
        };
        self.runtime
            .at(root)
            .sessions()
            .place(name, Access::EditsWorktree)
            .resolve_worktree(false, |made| made.dir().to_path_buf(), fallback)
            .unwrap_or_else(fallback)
    }

    /// The branch the runtime checks the worktree of the worker `name` out on, where the runtime makes it.
    pub(crate) fn branch(&self, root: &Path, name: &SessionName) -> Option<BranchName> {
        self.runtime
            .at(root)
            .sessions()
            .place(name, Access::EditsWorktree)
            .resolve_worktree(false, |made| Some(made.branch().clone()), || None)
            .flatten()
    }
}

/// The layer name carried inside a tile key (`<deliverable>-<layer>-<hash>`).
pub(crate) fn layer_of_tile(tile: &TileKey) -> String {
    let text = tile.to_string();
    let (_, rest) = text.split_once('-').unwrap_or(("", &text));
    let (layer, _) = rest.rsplit_once('-').unwrap_or((rest, ""));
    layer.to_owned()
}

/// The workers launched whose open seat works a tile of `layer`, oldest first.
pub(crate) fn workers_of(
    host: &Host,
    backend: &FakeBackend,
    layer: &str,
) -> Vec<(SessionId, Launch)> {
    (backend.launched().into_iter())
        .filter(|(id, _, _)| {
            matches!(
                host.worker_shown(&id.to_string()),
                Ok(shown) if shown.tile.as_ref().is_some_and(|t| layer_of_tile(t) == layer)
            )
        })
        .map(|(id, launch, _)| (id, launch))
        .collect()
}

/// A reader is the worker whose tools return a reading.
fn reads(launch: &Launch) -> bool {
    tool_words(launch).contains(&"reading")
}

/// The words of the tools `launch` allows.
pub(crate) fn tool_words(launch: &Launch) -> Vec<&'static str> {
    launch.tools().iter().map(|tool| tool.word()).collect()
}

/// The targets the host's tests carry with: the code, docs, and verify targets, as the binary picks them.
pub(crate) fn targets() -> Vec<Box<dyn Target>> {
    vec![
        Box::new(fair_target_code::Code),
        Box::new(fair_target_docs::Docs),
        Box::new(fair_target_design::Design),
        Box::new(fair_target_verify::Verify),
    ]
}

/// The jobs of a test's machine: the fake runtime's, carried with the test targets' layers.
pub(crate) fn jobs(backend: &FakeBackend) -> fair_host::Jobs {
    jobs_of(backend, &targets())
}

/// The jobs of a test's machine: the fake runtime's, carried with the layers of `targets`.
pub(crate) fn jobs_of(backend: &FakeBackend, targets: &[Box<dyn Target>]) -> fair_host::Jobs {
    let runtime = ControlledFake {
        runtime: backend.runtime.clone(),
        launches: Arc::clone(&backend.launches),
    };
    fair_host::Jobs::new(Arc::new(runtime), targets).unwrap()
}

/// A test reads the fake's record and runs its sessions through it.
impl Deref for FakeBackend {
    type Target = Fake;

    fn deref(&self) -> &Fake {
        &self.runtime
    }
}

/// A row's text, as a worker reads advice and a dry run lists findings.
pub(crate) trait Texted {
    /// The text, as a person reads it plainly.
    fn text(&self) -> String;
}

impl Texted for String {
    fn text(&self) -> String {
        self.clone()
    }
}

impl Texted for Row {
    fn text(&self) -> String {
        Plainly(self.text()).to_string()
    }
}

/// The text of each row.
pub(crate) fn texts<T: Texted>(rows: &[T]) -> Vec<String> {
    rows.iter().map(Texted::text).collect()
}

/// Words as a person reads them plainly, which a test compares with text.
pub(crate) trait Plain {
    /// The words, rendered plainly.
    fn as_str(&self) -> String;
}

/// A brief's task or review text.
impl Plain for Brief {
    fn as_str(&self) -> String {
        match self {
            Brief::Task(task) => task.task.to_string(),
            Brief::Review(_) => heard(self),
        }
    }
}

impl<R: fair_base::Citation, A> Plain for fair_base::WordsOf<R, A> {
    fn as_str(&self) -> String {
        Plainly(self).to_string()
    }
}

/// What a check printed, as a person reads it.
pub(crate) fn excerpt(run: &fair_run::CheckResult) -> String {
    Plainly(&run.excerpt()).to_string()
}

/// Reads a check result from a serialized `CheckReply::Ran` or `FeedItem::Worker(Told::CheckEnded(CheckReply::Ran))`.
pub(crate) fn check_result_from_wire(wire: &str) -> Option<fair_run::CheckResult> {
    #[derive(serde::Deserialize)]
    struct RanBody {
        result: fair_run::CheckResult,
    }
    #[derive(serde::Deserialize)]
    struct RanReply {
        ran: RanBody,
    }
    #[derive(serde::Deserialize)]
    struct WorkerEnded {
        check_ended: RanReply,
    }
    #[derive(serde::Deserialize)]
    struct FeedEnded {
        worker: WorkerEnded,
    }
    if let Ok(fair_form::Json(direct)) = fair_form::Json::<RanReply>::read_bytes(wire.as_bytes()) {
        return Some(direct.ran.result);
    }
    fair_form::Json::<FeedEnded>::read_bytes(wire.as_bytes())
        .ok()
        .map(|fair_form::Json(feed)| feed.worker.check_ended.ran.result)
}

/// Runs a worker's check call and collects its result either synchronously or from its feed once queued.
pub(crate) fn worker_check(
    host: &TestHost,
    worker: &SessionId,
    call: calls::Check,
) -> fair_run::CheckResult {
    let feed = host.feed(&Caller::worker(worker));
    let reply = host.check(&Caller::worker(worker), call).unwrap();
    if let Some(result) = check_result_from_wire(&wire(&reply)) {
        return result;
    }
    let result = loop {
        let item = feed
            .recv_timeout(Duration::from_secs(30))
            .expect("timed out waiting for queued check result");
        if let Some(result) = check_result_from_wire(&wire(&item)) {
            break result;
        }
    };
    host.arc().drained();
    result
}

/// A dry run `review` gave.
pub(crate) trait DryRuns {
    /// The dry run, failing the test when `review` gave a reviewer.
    fn dry(self) -> DryRun;
}

impl DryRuns for ReviewReply {
    fn dry(self) -> DryRun {
        match self {
            ReviewReply::DryRun(dry) => dry,
            ReviewReply::Reviewer(reviewing) => panic!("the review gave a reviewer: {reviewing:?}"),
        }
    }
}

/// The change a run began.
pub(crate) trait Began {
    /// The change, failing the test when the run began none.
    fn began(self) -> ChangeId;
}

impl Began for Ran {
    fn began(self) -> ChangeId {
        match self {
            Ran::Began(change) => change,
            Ran::Waits => panic!("the run began no change"),
        }
    }
}

/// What `show` shows, as a person names it as `text`.
pub(crate) fn shown_as(text: &str) -> ShowOf {
    from_text(text)
}

/// The call of the whole check a person or a worker names as `text`: the design check, or a declared one.
pub(crate) fn check_call(text: &str) -> fair_run::CheckCall {
    fair_run::CheckCall::read(text, Vec::new()).unwrap()
}

/// What a value names, as its display text.
pub(crate) trait Spelled {
    /// Its text.
    fn spelled(&self) -> String;
}

impl Spelled for ChangeId {
    fn spelled(&self) -> String {
        self.to_string()
    }
}

impl Spelled for OnLine {
    fn spelled(&self) -> String {
        self.to_string()
    }
}

impl Spelled for NamedLine {
    fn spelled(&self) -> String {
        self.to_string()
    }
}

impl Spelled for str {
    fn spelled(&self) -> String {
        self.to_owned()
    }
}

impl<T: Spelled + ?Sized> Spelled for &T {
    fn spelled(&self) -> String {
        (**self).spelled()
    }
}

/// What `show` gives, as the case that names what it shows.
pub(crate) trait Shows {
    /// What `show` gives for `id`: the event, change, worker or page of rows.
    fn shown(&self, id: &str) -> Result<Details, Error>;

    /// The event `id`, which `show` must give.
    fn event_shown(&self, id: &str) -> Event {
        let Details::Event { event, .. } = self.shown(id).unwrap() else {
            panic!("show {id} gave no event");
        };
        event
    }

    /// What the event `id` waits on, which `show` must give.
    fn event_waits(&self, id: &str) -> EventWaits {
        let shown = self.shown(id).unwrap();
        shown
            .event_waits()
            .unwrap_or_else(|| panic!("show {id} gave no event"))
            .clone()
    }

    /// The words of the host's own choices the event `id` still offers, none when it waits on none.
    fn event_choices(&self, id: &str) -> Vec<String> {
        match self.event_waits(id) {
            EventWaits::Choices(choices) => {
                choices.iter().map(|c| Plainly(c).to_string()).collect()
            }
            EventWaits::Nothing | EventWaits::Decision(_) => Vec::new(),
        }
    }

    /// The running change `id`, with each task's seated worker.
    fn change_shown(
        &self,
        id: &str,
    ) -> Result<(ChangeDetails, Vec<(fair_carry::TaskId, SessionId)>), Error> {
        let Details::Change { change, seated, .. } = self.shown(id)? else {
            panic!("show {id} gave no change");
        };
        Ok((change, seated))
    }

    /// The worker `id`.
    fn worker_shown(&self, id: &str) -> Result<CrewMember, Error> {
        let Details::Worker(worker) = self.shown(&format!("worker:{id}"))? else {
            panic!("show worker:{id} gave no worker");
        };
        Ok(worker)
    }
}

impl<S: Service + ?Sized> Shows for S {
    fn shown(&self, id: &str) -> Result<Details, Error> {
        self.show(calls::Show {
            id: shown_as(id),
            from: 0,
        })
    }
}

/// `value` as the wire writes it, a string's quotes left off.
pub(crate) fn wire(value: &impl serde::Serialize) -> String {
    let written = serde_json::to_string(value).unwrap();
    written.trim_matches('"').to_owned()
}

/// The layer of a stage, the last part of its display (`KEY/layer`).
pub(crate) fn layer_of(stage: &impl std::fmt::Display) -> String {
    let stage = stage.to_string();
    stage.rsplit('/').next().unwrap().to_owned()
}

/// A test host's options: no watcher, no observe timer, and slow work that
/// runs as it is sent, one piece after another.
pub(crate) fn options(index: IndexSource, paused: bool) -> Options {
    queued(index, paused, SlowWork::in_order())
}

/// A test host's options, its slow work run as `slow` says, and a worker's check call answered `Queued` unless its run already ended.
pub(crate) fn queued(index: IndexSource, paused: bool, slow: SlowWork) -> Options {
    Options {
        paused,
        index,
        check_runner: CannedCargo::passing(),
        testing: Testing {
            watch: false,
            observe: false,
            slow: Some(slow),
            check_wait: Duration::ZERO,
        },
    }
}

/// The claim on the checkout `root`, refused while another host holds it.
fn claim(root: &Path) -> Result<Arc<Claim>, fair_host::Error> {
    let claim = fair_project::Repository::claim(root)?;
    claim
        .map(Arc::new)
        .ok_or_else(|| fair_host::Error::from(fair_protocol::CallRefused::MainHeld))
}

/// A host whose tasks run on `backend`'s sessions.
pub(crate) fn background(
    root: &Path,
    backend: &FakeBackend,
    options: Options,
) -> Result<Arc<Host>, fair_host::Error> {
    background_as(root, "", backend, options)
}

/// A host the session `_session` serves, whose tasks run on `backend`'s sessions; a claim names no holder.
pub(crate) fn background_as(
    root: &Path,
    _session: &str,
    backend: &FakeBackend,
    options: Options,
) -> Result<Arc<Host>, fair_host::Error> {
    Host::start(
        claim(root)?,
        &jobs(backend),
        asking(HostMode::Background),
        options,
    )
}

/// [`background`] on a host that works on the deliverables `words` name.
pub(crate) fn background_on(
    root: &Path,
    backend: &FakeBackend,
    options: Options,
    words: &[&str],
) -> Result<Arc<Host>, fair_host::Error> {
    let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    let ask = StartAsk {
        deliverables: Some(Active::try_from(words).unwrap()),
        ..asking(HostMode::Background)
    };
    Host::start(claim(root)?, &jobs(backend), ask, options)
}

/// A host whose tasks run on `backend`'s sessions, carried with the layers of `targets`.
pub(crate) fn background_with(
    root: &Path,
    backend: &FakeBackend,
    options: Options,
    targets: &[Box<dyn Target>],
) -> Result<Arc<Host>, fair_host::Error> {
    let jobs = jobs_of(backend, targets);
    Host::start(claim(root)?, &jobs, asking(HostMode::Background), options)
}

/// The main checkout of the repository that holds the checkout `root`, where the runtime keeps its sessions' worktrees.
pub(crate) fn main_root(root: &Path) -> PathBuf {
    let common = git_in(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    Path::new(&common).parent().unwrap().to_path_buf()
}

/// A host on `backend`'s sessions served on its socket, as a session's MCP
/// server serves it, so a command reaches it as it does a running host.
pub(crate) fn served(
    root: &Path,
    backend: &FakeBackend,
    options: Options,
) -> (Arc<Host>, HostSocket) {
    let lock = HostLock::bind(claim(root).unwrap()).unwrap().unwrap();
    let host = Host::start(
        lock.claim(),
        &jobs(backend),
        asking(HostMode::Background),
        options,
    )
    .unwrap();
    let socket = lock.serve(Arc::clone(&host) as Arc<dyn Service>);
    (host, socket)
}

/// A start that asks `mode` and no deliverables.
pub(crate) fn asking(mode: HostMode) -> StartAsk {
    StartAsk {
        mode: Some(mode),
        deliverables: None,
    }
}

/// [`in_session`] on a host that works on the deliverables `words` name.
pub(crate) fn in_session_on(
    root: &Path,
    index: IndexSource,
    words: &[&str],
) -> Result<Arc<Host>, fair_host::Error> {
    let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    Host::start(
        claim(root)?,
        &jobs(&FakeBackend::new()),
        StartAsk {
            deliverables: Some(Active::try_from(words).unwrap()),
            ..asking(HostMode::InSession)
        },
        options(index, false),
    )
}

/// A host whose session does every task itself, in its job's own worktree.
pub(crate) fn in_session(root: &Path, index: IndexSource) -> Result<Arc<Host>, fair_host::Error> {
    Host::start(
        claim(root)?,
        &jobs(&FakeBackend::new()),
        asking(HostMode::InSession),
        options(index, false),
    )
}

/// A host driven by an external orchestrator through `poll`, `bind`, and `unbind`.
pub(crate) fn external(root: &Path, options: Options) -> Result<Arc<Host>, fair_host::Error> {
    Host::start(
        claim(root)?,
        &jobs(&FakeBackend::new()),
        asking(HostMode::External),
        options,
    )
}

/// The author name of the repositories' own git identity. A commit by any
/// other author reads as upstream.
const OWN_AUTHOR: &str = "Test";

/// `rows`, lines as the table holds them (node, place, item, role) with a reason after them, stated to add. A row with no role places its node where it names no item, and carries it where it does.
pub(crate) fn stated_rows(rows: &str) -> StatedTies {
    let cell = |text: &str| (!text.is_empty()).then(|| text.parse::<fair_base::Cell>().unwrap());
    let add = (rows.lines().filter(|line| !line.trim().is_empty()))
        .map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            let at = |n: usize| cells.get(n).copied().unwrap_or_default();
            let role = match (at(3), at(2)) {
                ("", "") => "places",
                ("", _) => "carries",
                (role, _) => role,
            };
            StatedTie {
                node: at(0).parse().unwrap(),
                place: cell(at(1)),
                item: cell(at(2)),
                role: role.parse().unwrap(),
                reason: cell(at(4)),
            }
        })
        .collect();
    StatedTies {
        add,
        remove: Vec::new(),
    }
}

/// Translate story fixtures to worker choices at the same boundary as live calls.
pub(crate) fn stage_ties(
    service: &dyn Service,
    worker: &SessionId,
    ties: &StatedTies,
) -> Result<(), Error> {
    use fair_carry::toolbox::{Binding, Tag, TieTarget};
    if ties == &StatedTies::default() {
        return Ok(());
    }
    let put = ties
        .add
        .iter()
        .cloned()
        .map(|row| {
            let StatedTie {
                node,
                place,
                item,
                role,
                reason,
            } = row;
            match role.to_string().as_str() {
                "places" => Binding::Places {
                    node,
                    file: place.unwrap(),
                    item,
                },
                "carries" => Binding::Carries {
                    node,
                    file: place.unwrap(),
                    item,
                },
                "none" => Binding::None {
                    node,
                    file: place,
                    item,
                    why: reason.unwrap(),
                },
                "page" => Binding::Page {
                    node,
                    heading: place.unwrap(),
                },
                "tests" => {
                    let reason = reason.unwrap();
                    let (prefix, why) = reason.as_str().split_once(": ").unwrap();
                    let statements = prefix.split_once('[').map_or_else(Vec::new, |(_, ids)| {
                        ids.trim_end_matches(']')
                            .split_whitespace()
                            .map(|s| s.parse().unwrap())
                            .collect()
                    });
                    assert!(prefix.starts_with("corner_case"));
                    Binding::Tests {
                        node,
                        file: place.unwrap(),
                        item,
                        tag: Tag::CornerCase,
                        statements,
                        why: why.parse().unwrap(),
                    }
                }
                _ => panic!("unsupported fixture role {role}"),
            }
        })
        .collect();
    let remove = ties
        .remove
        .iter()
        .cloned()
        .map(|row| TieTarget {
            node: row.node,
            place: row.place,
            item: row.item,
            role: row.role,
        })
        .collect();
    service.ties(
        &Caller::worker(worker),
        calls::Ties {
            put,
            remove,
            clear: true,
            ..calls::Ties::default()
        },
    )?;
    Ok(())
}

/// Writes `text` whole to the file at `at`.
pub(crate) fn write(at: impl AsRef<Path>, text: &str) {
    at.as_ref().write_whole(&Whole(text.to_owned())).unwrap();
}

/// The text of the file at `at` a test or the tool wrote, which a test compares; none when there is no file.
pub(crate) fn text_of(at: impl AsRef<Path>) -> Option<String> {
    let read = Disk::read::<Whole>(at.as_ref()).unwrap();
    read.present().unwrap().map(|Whole(text)| text)
}

/// The unified diff `text` a person gives, read as a patch.
pub(crate) fn patch(text: &str) -> fair_project::Patch {
    fair_project::Patch::read_bytes(text.as_bytes()).unwrap()
}

/// The text of `bytes` the tool wrote to a stream, which a test compares.
pub(crate) fn text_in(bytes: &[u8]) -> String {
    Whole::read_bytes(bytes).unwrap().0
}

/// Writes `text` at `path` under `dir`, and for a design file the ids table
/// fmt leaves, as a person who runs `design fmt` after an edit does.
pub(crate) fn write_design(dir: &Path, path: &str, text: &str) {
    let at = dir.join(path);
    fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
    write(&at, text);
    let fair = Path::new(path).extension().is_some_and(|e| e == "fair");
    if !(path.starts_with("design/") && fair) {
        return;
    }
    let top = dir.join("design");
    let mut files = Vec::new();
    for p in Disk::files_under(&top, |_| false).unwrap() {
        let name = p.strip_prefix(&top).unwrap().as_os_str();
        let file = fair_base::Spelt::<fair_base::DesignFile>::of_os(name);
        if let Ok(file) = file
            && file.as_text().is_some()
            && let Some(text) = Disk::read::<fair_lang::DesignText>(&p)
                .unwrap()
                .present()
                .unwrap()
        {
            files.push((file, text));
        }
    }
    let kinds = fair_carry::Engine::new(&targets()).unwrap().kinds().clone();
    let declarations = fair_lang::Declarations::new(kinds, Vec::new()).unwrap();
    let std = fair_lang::Std::load(&declarations).unwrap();
    let design = fair_lang::Design::load(&std, files.into_iter().collect());
    let Ok(minted) = design.minted(None) else {
        return;
    };
    fair_project::DesignWrites::from(minted)
        .write(&top)
        .unwrap();
}

/// The id of the node named `name` in `dir`'s ids table.
pub(crate) fn id_of(dir: &Path, name: &str) -> String {
    let table = text_of(dir.join("design/meta/ids.tsv")).unwrap();
    let row = table.lines().find(|l| l.split('\t').nth(4) == Some(name));
    row.unwrap().split('\t').next().unwrap().to_owned()
}

/// The id of the first deliverable a folder declares by its `via` line in `dir`'s ids table.
pub(crate) fn deliverable_id(dir: &Path) -> String {
    let table = text_of(dir.join("design/meta/ids.tsv")).unwrap();
    let row = table.lines().find(|l| l.split('\t').nth(1) == Some("via"));
    row.unwrap().split('\t').next().unwrap().to_owned()
}

/// The page of the `notes` document the host's tests declare.
pub(crate) const PAGE: &str = "docs/notes.md";

/// The `notes` page with `text` as its one section's prose.
pub(crate) fn page(text: &str) -> String {
    format!("# Notes\n\n## Notes\n\n{text}")
}

/// Writes the `notes` page with `text` into the workspace `dir`, as its
/// document worker does.
pub(crate) fn write_page(dir: &Path, text: &str) {
    let at = dir.join(PAGE);
    fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
    write(at, &page(text));
}

/// The longest a program a test runs takes.
pub(crate) const BOUND: Duration = Duration::from_mins(2);

/// Runs `command` to its end, with what it printed.
pub(crate) fn ran(command: Command) -> End {
    Processes.wait(Run::new(command, BOUND)).unwrap()
}

/// What a run printed on its standard output, whole.
pub(crate) fn out_of(end: &End) -> String {
    end.printed().out().read::<Whole>().unwrap().unwrap().0
}

/// Runs git in `dir`.
pub(crate) fn git_in(dir: &Path, args: &[&str]) -> String {
    let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    git_os(dir, &args)
}

/// Runs git in `dir` with `args`, each passed on as the system's string it is, as a path a test made.
pub(crate) fn git_os(dir: &Path, args: &[&OsStr]) -> String {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    let end = ran(command);
    assert!(end.succeeded(), "git {args:?}: {}", end.printed().err());
    out_of(&end).trim().to_owned()
}

/// Commits everything in `dir` that differs from HEAD, the local files of a
/// tooled job included. Returns whether it committed anything.
pub(crate) fn commit_all(dir: &Path) -> bool {
    let jobs = jobs(&FakeBackend::new());
    let message = "Edit local files".parse().unwrap();
    let local = (jobs.commit(dir, Some(&message), &[])).is_ok();
    git_in(dir, &["add", "--all"]);
    if git_in(dir, &["status", "--porcelain"]).is_empty() {
        return local;
    }
    git_in(dir, &["commit", "--quiet", "--no-verify", "-m", "Edit"]);
    true
}

/// Keeps `commit_all` from committing the file at `path`, which a test leaves
/// in no commit.
pub(crate) fn leave_out(dir: &Path, path: &str) {
    let exclude = dir.join(".git/info/exclude");
    let mut text = text_of(&exclude).unwrap_or_default();
    let _ = writeln!(text, "/{path}");
    write(exclude, &text);
}

/// The reading a test gives: a commit by another author reads as upstream, and
/// the rest as git's place for them says.
pub(crate) fn reading_in(dir: &Path) -> Given {
    // The job's commits: its code line, and in tooled mode its design branches, whose commits a reader names on their line.
    let tips = git_in(
        dir,
        &[
            "for-each-ref",
            "--format=%(objectname)",
            "refs/fair/design/",
        ],
    );
    let design = if tips.is_empty() {
        String::new()
    } else {
        let mut args = vec!["log", "--format=%H"];
        args.extend(tips.lines());
        git_in(dir, &args)
    };
    let mut args = vec!["log", "--format=%H%x09%an", "HEAD"];
    args.extend(tips.lines());
    let log = git_in(dir, &args);
    let origins = log
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(_, author)| *author != OWN_AUTHOR)
        .map(|(commit, _)| {
            let line = if design.lines().any(|of| of == commit) {
                "design"
            } else {
                "code"
            };
            (
                format!("{line}:{commit}").parse::<NamedLine>().unwrap(),
                fair_base::CommitOrigin::Upstream,
            )
        })
        .collect();
    Given {
        intent: sent("The test's edit."),
        kinds: BTreeMap::from([("any".parse().unwrap(), fair_base::EditKind::TechnicalChange)]),
        polish: fair_base::SentWords::default(),
        parts: Vec::new(),
        origins,
    }
}

/// A host whose calls that may start a reading also return its reading.
pub(crate) struct TestHost {
    host: Arc<Host>,
    root: PathBuf,
}

impl TestHost {
    pub(crate) fn new(host: Arc<Host>, root: &Path) -> Self {
        Self {
            host,
            root: root.to_path_buf(),
        }
    }

    pub(crate) fn arc(&self) -> Arc<Host> {
        Arc::clone(&self.host)
    }

    /// The page of the open rows that starts at `from`, as `show rows` gives it.
    pub(crate) fn rows(&self, from: usize) -> RowsPage {
        let shown = self.host.show(calls::Show {
            id: shown_as("rows"),
            from,
        });
        match shown.unwrap() {
            Details::Rows(page) => page,
            other => panic!("show rows gave {other:?}"),
        }
    }

    /// The newest event, a mark to read later events from; none before the first.
    pub(crate) fn newest(&self) -> Option<EventId> {
        self.host
            .events(calls::Events { since: None })
            .last()
            .map(Event::id)
    }

    /// Returns the reading of the edit a reader reads, until none is left
    /// and no work is due or in flight.
    pub(crate) fn read(&self) {
        self.host.drained();
        let mut readings = 0;
        while let Some(reader) = self.host.status(calls::Status {}).reading {
            // A reading names the origins of the commits its brief lists alone.
            let brief = (self.host.brief(&Caller::worker(&reader), calls::Brief {}))
                .map_or_default(|brief| heard(&brief));
            let mut given = reading_in(&self.root);
            (given.origins).retain(|commit, _| brief.contains(commit.to_string().as_str()));
            self.host
                .reading(&Caller::worker(&reader), calls::Reading { given })
                .unwrap();
            self.host.drained();
            readings += 1;
            assert!(readings < 20, "the reader's readings are refused: {brief}");
        }
    }

    /// Commits what the test wrote, a tooled job's local files through the
    /// host as `fairbanks commit` does while a host runs, and looks for
    /// commits.
    pub(crate) fn poke(&self) {
        // A native job refuses it, and has no local files.
        let _ = self.commit_local(&[]);
        commit_all(&self.root);
        self.look();
    }

    /// Commits a tooled job's local files `paths`, or every one that differs
    /// with none, through the host.
    pub(crate) fn commit_local(&self, paths: &[&str]) -> Result<OnLine, Error> {
        self.commit(calls::Commit {
            message: Some("Edit local files".parse().unwrap()),
            paths: paths
                .iter()
                .map(|path| path.parse::<NamedPath>().unwrap())
                .collect(),
        })
    }

    /// Looks for commits and leaves what no commit holds as it is.
    pub(crate) fn look(&self) {
        self.host.poke();
        self.read();
    }

    pub(crate) fn resume(&self) {
        self.host.resume(calls::Resume {});
        self.read();
    }

    pub(crate) fn observe_workers(&self) -> Result<(), fair_host::Error> {
        let observed = self.host.observe_workers();
        self.read();
        observed
    }

    /// One observe pass as of `now`.
    pub(crate) fn observe_workers_at(
        &self,
        now: std::time::Instant,
    ) -> Result<(), fair_host::Error> {
        let observed = self.host.observe_workers_at(now);
        self.read();
        observed
    }

    pub(crate) fn done(&self, worker: &SessionId, summary: &str) -> Result<Taken, Error> {
        self.done_tying(worker, summary, &StatedTies::default())
    }

    /// Submits with `rows`, lines as the table holds them, stated to add.
    pub(crate) fn done_stating(
        &self,
        worker: &SessionId,
        summary: &str,
        rows: &str,
    ) -> Result<Taken, Error> {
        self.done_tying(worker, summary, &stated_rows(rows))
    }

    pub(crate) fn done_tying(
        &self,
        worker: &SessionId,
        summary: &str,
        ties: &StatedTies,
    ) -> Result<Taken, Error> {
        self.done_finishing(worker, summary, ties, &Departures::default())
    }

    /// Has `worker` call submit with `ties` and the `departures` a finishing task states.
    pub(crate) fn done_finishing(
        &self,
        worker: &SessionId,
        summary: &str,
        ties: &StatedTies,
        departures: &Departures,
    ) -> Result<Taken, Error> {
        taken(&*self.host, worker, || {
            stage_ties(&*self.host, worker, ties)?;
            let submitted = self.host.submit(
                &Caller::worker(worker),
                calls::Submit {
                    summary: sent(summary),
                    departures: departures.clone(),
                },
            );
            // Submit replies before the land its result may finish.
            self.host.drained();
            self.read();
            submitted
        })
    }

    /// Decides an engine decision as a person.
    pub(crate) fn decide_engine(&self, decided: Decided) -> Result<(), Error> {
        let result = self.host.decide(
            &Caller::worker(&"test".parse::<SessionId>().unwrap()),
            calls::Decide {
                decides: Decides::Engine(decided),
                why: "The test chooses it.".to_string().try_into()?,
                reverses: None,
            },
        );
        self.read();
        result
    }

    /// Decides a host event as a person.
    pub(crate) fn decide_event(&self, id: EventId, choice: EventChoice) -> Result<(), Error> {
        let result = self.host.decide(
            &Caller::worker(&"test".parse::<SessionId>().unwrap()),
            calls::Decide {
                decides: Decides::Event { id, choice },
                why: "The test chooses it.".to_string().try_into()?,
                reverses: None,
            },
        );
        self.read();
        result
    }

    /// Chooses continue on the open blast decision that holds the cascade of a
    /// person's edit, if one is open, and says whether it did.
    pub(crate) fn continue_blast(&self) -> bool {
        let decisions = self.host.status(calls::Status {}).slot.decisions;
        let Some(commit) = decisions.into_iter().find_map(|d| match d {
            Decision::Blast { commits, .. } => commits.into_iter().next(),
            _ => None,
        }) else {
            return false;
        };
        self.decide_engine(Decided::Continue { commit }).unwrap();
        true
    }

    /// Decides a host event by choice name ("wait", "wake", "relaunch", "retire"), with an optional model for relaunch.
    pub(crate) fn decide_on(
        &self,
        id: EventId,
        choice: &str,
        model: Option<&str>,
    ) -> Result<(), Error> {
        let choice = match choice {
            "wait" => EventChoice::Wait,
            "wake" => EventChoice::Wake,
            "relaunch" => EventChoice::Relaunch {
                model: model.map(|m| m.parse::<ModelName>().unwrap()),
            },
            "retire" => EventChoice::Retire,
            other => panic!("unknown event choice: {other}"),
        };
        self.decide_event(id, choice)
    }

    /// Decides a host event by choice name.
    pub(crate) fn decide(&self, id: EventId, choice: &str) -> Result<(), Error> {
        self.decide_on(id, choice, None)
    }

    pub(crate) fn run(
        &self,
        layers: &[String],
        paths: &[String],
        at: Option<&str>,
    ) -> Result<Ran, Error> {
        let words = |words: &[String]| (words.iter().map(|w| format!("{w:?}"))).collect::<Vec<_>>();
        let at = at.map_or_else(|| "null".to_owned(), |at| format!("{at:?}"));
        self.run_with(&ask(&format!(
            r#"{{"layers":[{}],"paths":[{}],"at":{at}}}"#,
            words(layers).join(","),
            words(paths).join(","),
        ))?)
    }

    /// Runs what `ask` names, as a person.
    pub(crate) fn run_with(&self, ask: &ScopedRun) -> Result<Ran, Error> {
        let run = self.host.run(
            &Caller::worker(&"a-person".parse::<SessionId>().unwrap()),
            calls::RunCarry { ask: ask.clone() },
        );
        self.read();
        run
    }

    /// Runs the suggested edit of the finding `key`.
    pub(crate) fn apply(&self, key: &str) -> Result<Ran, Error> {
        self.run_with(&ask(&format!(r#"{{"apply":{key:?}}}"#))?)
    }

    pub(crate) fn answer(&self, id: EventId, text: &str) -> Result<(), Error> {
        let answered = self.host.answer(
            &Caller::worker(&"test".parse::<SessionId>().unwrap()),
            calls::Answer {
                id,
                text: sent(text),
                reverses: None,
            },
        );
        self.read();
        answered
    }

    /// Returns whether an event is an open host event or engine fact that asks a person.
    pub(crate) fn is_blast_event(event: &Event) -> bool {
        matches!(event.fact(), Fact::Engine(Said::BlastAsked { .. }))
    }
}

/// The calls that may land something give their reply once what they left
/// due has run, so the next read sees the land. A test that holds work in
/// flight calls the host through [`TestHost::arc`].
impl TestHost {
    /// Runs `call` on the host and waits for what it left due.
    fn drains<T>(&self, call: impl FnOnce(&Host) -> T) -> T {
        let reply = call(&self.host);
        self.host.drained();
        reply
    }

    pub(crate) fn undo(&self, call: calls::Undo) -> Result<(), Error> {
        self.drains(|host| host.undo(call))
    }

    pub(crate) fn cancel(&self, call: calls::Cancel) -> Result<Vec<Said>, Error> {
        self.drains(|host| host.cancel(call))
    }

    pub(crate) fn extend(&self, call: calls::Extend) -> Result<Vec<Said>, Error> {
        self.drains(|host| host.extend(call))
    }

    pub(crate) fn override_reading(&self, call: calls::Override) -> Result<Vec<Said>, Error> {
        self.drains(|host| host.override_reading(call))
    }

    pub(crate) fn commit(&self, call: calls::Commit) -> Result<OnLine, Error> {
        self.drains(|host| host.commit(call))
    }

    pub(crate) fn finish(&self, call: calls::Finish) -> Result<Finished, Error> {
        self.drains(|host| host.finish(call))
    }

    pub(crate) fn step(&self, call: calls::Step) -> Result<StepReply, Error> {
        self.drains(|host| host.step(call))
    }

    pub(crate) fn finding(
        &self,
        caller: &Caller,
        call: calls::Finding,
    ) -> Result<Option<fair_protocol::prelude::FindingNumber>, Error> {
        self.drains(|host| host.finding(caller, call))
    }
}

impl Deref for TestHost {
    type Target = Host;

    fn deref(&self) -> &Host {
        &self.host
    }
}
