//! What the host's tests share: a host whose reader returns a plain reading,
//! so a test of carrying commits its edit and goes on from there.

#![expect(dead_code, reason = "each test binary uses part of this")]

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
use fair_protocol::{Caller, Error, EventId, HostLock, HostMode, HostSocket, Service, ShowOf};

/// `words`, as the test says them.
pub(crate) fn said(words: impl std::fmt::Display) -> fair_base::CrateWords {
    todo!()
}

/// A synthetic failure a test constructs when a worker's feed refuses a hand-back.
#[derive(Debug)]
struct FeedFailure(String);

fair_base::error!(FeedFailure: fair_base::Uncited {
    FeedFailure(text) => [text(text)],
});

impl Fails for FeedFailure {
    fn failure(&self) -> Failure {
        todo!()
    }
}

/// `text` read as the wire reads a string into `T`.
pub(crate) fn from_text<T: serde::de::DeserializeOwned>(text: &str) -> T {
    todo!()
}

/// `words` as the worker or the person a test plays sent them.
pub(crate) fn sent(words: &str) -> fair_base::SentWords {
    todo!()
}

/// A finish that merges a tooled job's design.
pub(crate) const MERGE: calls::Finish = calls::Finish {
    design: fair_project::DesignAtFinish::Merge,
};

/// A reading as a worker or a person states it, its commits named by their lines.
pub(crate) type Given = fair_project::Given<NamedLine>;

/// The run a person asks with the `run` tool's arguments `json`, read as the tool reads them.
pub(crate) fn ask(json: &str) -> Result<ScopedRun, Error> {
    todo!()
}

/// The reading that says `intent`, with the kind of each changed file of `kinds`, as a reader or a person states it.
pub(crate) fn reading(intent: &str, kinds: &[(&str, fair_base::EditKind)]) -> Given {
    todo!()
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
    todo!()
}

/// Renders one worker feed item to plain text for assertions.
pub(crate) fn render_told(told: &Told) -> String {
    todo!()
}

/// What `worker`'s feed tells it once `hand` handed its task back: its result taken, with its advice, or refused with what the feed told it.
pub(crate) fn taken<T>(
    service: &dyn Service,
    worker: &SessionId,
    hand: impl FnOnce() -> Result<T, Error>,
) -> Result<Taken, Error> {
    todo!()
}

/// A brief as its worker or reviewer reads it.
pub(crate) fn heard(brief: &Brief) -> String {
    todo!()
}

/// Renders an event to plain text for assertions.
pub(crate) fn event_text(event: &Event) -> String {
    todo!()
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
        todo!()
    }

    fn model(&self, tier: fair_base::Tier) -> Option<ModelName> {
        todo!()
    }

    fn wake(&self, session: &SessionId) -> Result<(), AgentError> {
        todo!()
    }

    fn park(&self, session: &SessionId) -> Result<(), AgentError> {
        todo!()
    }

    fn observe(&self) -> Result<Vec<Observed>, AgentError> {
        todo!()
    }

    fn longest_quiet(&self) -> Option<Duration> {
        todo!()
    }

    fn fullest_context(&self) -> Option<u64> {
        todo!()
    }

    fn retire(&self, session: &SessionId) -> Result<(), AgentError> {
        todo!()
    }

    fn remove(&self, session: &SessionId) -> Result<(), AgentError> {
        todo!()
    }

    fn forget(&self, dir: &Path) -> Result<(), AgentError> {
        todo!()
    }

    fn usage(&self, session: &SessionId) -> Option<Usage> {
        todo!()
    }

    fn why_ended(&self, session: &SessionId) -> Result<Option<fair_base::CrateWords>, AgentError> {
        todo!()
    }
}

impl Launcher for ControlledFake {
    fn launch(&self, placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError> {
        todo!()
    }
}

impl Backends for ControlledFake {
    fn backend(&self, main: &Path) -> Box<dyn Backend> {
        todo!()
    }

    fn launcher(&self, main: &Path) -> Result<Box<dyn Launcher>, AgentError> {
        todo!()
    }
}

impl FakeBackend {
    /// A runtime with no sessions, whose code index reads as empty.
    pub(crate) fn new() -> Self {
        todo!()
    }

    /// A runtime with no sessions whose sessions work in worktrees the host makes.
    pub(crate) fn in_caller_worktrees() -> Self {
        todo!()
    }

    /// Fails the next `count` launch attempts with a runtime error.
    pub(crate) fn fail_launches(&self, count: usize) {
        todo!()
    }

    /// Makes the next launch attempt panic.
    pub(crate) fn panic_launch(&self) {
        todo!()
    }

    /// Fails the next `count` retires of a session with a runtime error.
    pub(crate) fn fail_retires(&self, count: usize) {
        todo!()
    }

    /// Fails the next `count` parks of a session with a runtime error.
    pub(crate) fn fail_parks(&self, count: usize) {
        todo!()
    }

    /// How many launch attempts failed so far.
    pub(crate) fn failed_launches(&self) -> usize {
        todo!()
    }

    /// Every launch of a worker on a change, readers apart.
    pub(crate) fn launched(&self) -> Vec<(SessionId, Launch, Workdir)> {
        todo!()
    }

    /// Every launch of a reader of an edit.
    pub(crate) fn readers(&self) -> Vec<(SessionId, Launch, Workdir)> {
        todo!()
    }

    /// Every launch of a job's supervisor.
    pub(crate) fn supervisors(&self) -> Vec<(SessionId, Launch, Workdir)> {
        todo!()
    }

    /// Every launch of a reviewer.
    pub(crate) fn reviewers(&self) -> Vec<(SessionId, Launch, Workdir)> {
        todo!()
    }

    /// The code index a host of this runtime's tests reads.
    pub(crate) fn index(&self) -> IndexSource {
        todo!()
    }

    /// Makes each later read of the code index fail as `why`.
    pub(crate) fn fail_code_index(&self, why: &str) {
        todo!()
    }

    /// Where the worker `name` of the repository whose main root is `root` works, as the runtime or the host puts it.
    pub(crate) fn worktree(&self, root: &Path, name: &SessionName) -> PathBuf {
        todo!()
    }

    /// The branch the runtime checks the worktree of the worker `name` out on, where the runtime makes it.
    pub(crate) fn branch(&self, root: &Path, name: &SessionName) -> Option<BranchName> {
        todo!()
    }
}

/// The layer name carried inside a tile key (`<deliverable>-<layer>-<hash>`).
pub(crate) fn layer_of_tile(tile: &TileKey) -> String {
    todo!()
}

/// The workers launched whose open seat works a tile of `layer`, oldest first.
pub(crate) fn workers_of(
    host: &Host,
    backend: &FakeBackend,
    layer: &str,
) -> Vec<(SessionId, Launch)> {
    todo!()
}

/// A reader is the worker whose tools return a reading.
fn reads(launch: &Launch) -> bool {
    todo!()
}

/// The words of the tools `launch` allows.
pub(crate) fn tool_words(launch: &Launch) -> Vec<&'static str> {
    todo!()
}

/// The targets the host's tests carry with: the code, docs, and verify targets, as the binary picks them.
pub(crate) fn targets() -> Vec<Box<dyn Target>> {
    todo!()
}

/// The jobs of a test's machine: the fake runtime's, carried with the test targets' layers.
pub(crate) fn jobs(backend: &FakeBackend) -> fair_host::Jobs {
    todo!()
}

/// The jobs of a test's machine: the fake runtime's, carried with the layers of `targets`.
pub(crate) fn jobs_of(backend: &FakeBackend, targets: &[Box<dyn Target>]) -> fair_host::Jobs {
    todo!()
}

/// A test reads the fake's record and runs its sessions through it.
impl Deref for FakeBackend {
    type Target = Fake;

    fn deref(&self) -> &Fake {
        todo!()
    }
}

/// A row's text, as a worker reads advice and a dry run lists findings.
pub(crate) trait Texted {
    /// The text, as a person reads it plainly.
    fn text(&self) -> String;
}

impl Texted for String {
    fn text(&self) -> String {
        todo!()
    }
}

impl Texted for Row {
    fn text(&self) -> String {
        todo!()
    }
}

/// The text of each row.
pub(crate) fn texts<T: Texted>(rows: &[T]) -> Vec<String> {
    todo!()
}

/// Words as a person reads them plainly, which a test compares with text.
pub(crate) trait Plain {
    /// The words, rendered plainly.
    fn as_str(&self) -> String;
}

/// A brief's task or review text.
impl Plain for Brief {
    fn as_str(&self) -> String {
        todo!()
    }
}

impl<R: fair_base::Citation, A> Plain for fair_base::WordsOf<R, A> {
    fn as_str(&self) -> String {
        todo!()
    }
}

/// What a check printed, as a person reads it.
pub(crate) fn excerpt(run: &fair_run::CheckResult) -> String {
    todo!()
}

/// Reads a check result from a serialized `CheckReply::Ran` or `FeedItem::Worker(Told::CheckEnded(CheckReply::Ran))`.
pub(crate) fn check_result_from_wire(wire: &str) -> Option<fair_run::CheckResult> {
    todo!()
}

/// Runs a worker's check call and collects its result either synchronously or from its feed once queued.
pub(crate) fn worker_check(
    host: &TestHost,
    worker: &SessionId,
    call: calls::Check,
) -> fair_run::CheckResult {
    todo!()
}

/// A dry run `review` gave.
pub(crate) trait DryRuns {
    /// The dry run, failing the test when `review` gave a reviewer.
    fn dry(self) -> DryRun;
}

impl DryRuns for ReviewReply {
    fn dry(self) -> DryRun {
        todo!()
    }
}

/// The change a run began.
pub(crate) trait Began {
    /// The change, failing the test when the run began none.
    fn began(self) -> ChangeId;
}

impl Began for Ran {
    fn began(self) -> ChangeId {
        todo!()
    }
}

/// What `show` shows, as a person names it as `text`.
pub(crate) fn shown_as(text: &str) -> ShowOf {
    todo!()
}

/// The call of the whole check a person or a worker names as `text`: the design check, or a declared one.
pub(crate) fn check_call(text: &str) -> fair_run::CheckCall {
    todo!()
}

/// What a value names, as its display text.
pub(crate) trait Spelled {
    /// Its text.
    fn spelled(&self) -> String;
}

impl Spelled for ChangeId {
    fn spelled(&self) -> String {
        todo!()
    }
}

impl Spelled for OnLine {
    fn spelled(&self) -> String {
        todo!()
    }
}

impl Spelled for NamedLine {
    fn spelled(&self) -> String {
        todo!()
    }
}

impl Spelled for str {
    fn spelled(&self) -> String {
        todo!()
    }
}

impl<T: Spelled + ?Sized> Spelled for &T {
    fn spelled(&self) -> String {
        todo!()
    }
}

/// What `show` gives, as the case that names what it shows.
pub(crate) trait Shows {
    /// What `show` gives for `id`: the event, change, worker or page of rows.
    fn shown(&self, id: &str) -> Result<Details, Error>;

    /// The event `id`, which `show` must give.
    fn event_shown(&self, id: &str) -> Event {
        todo!()
    }

    /// What the event `id` waits on, which `show` must give.
    fn event_waits(&self, id: &str) -> EventWaits {
        todo!()
    }

    /// The words of the host's own choices the event `id` still offers, none when it waits on none.
    fn event_choices(&self, id: &str) -> Vec<String> {
        todo!()
    }

    /// The running change `id`, with each task's seated worker.
    fn change_shown(
        &self,
        id: &str,
    ) -> Result<(ChangeDetails, Vec<(fair_carry::TaskId, SessionId)>), Error> {
        todo!()
    }

    /// The worker `id`.
    fn worker_shown(&self, id: &str) -> Result<CrewMember, Error> {
        todo!()
    }
}

impl<S: Service + ?Sized> Shows for S {
    fn shown(&self, id: &str) -> Result<Details, Error> {
        todo!()
    }
}

/// `value` as the wire writes it, a string's quotes left off.
pub(crate) fn wire(value: &impl serde::Serialize) -> String {
    todo!()
}

/// The layer of a stage, the last part of its display (`KEY/layer`).
pub(crate) fn layer_of(stage: &impl std::fmt::Display) -> String {
    todo!()
}

/// A test host's options: no watcher, no observe timer, and slow work that
/// runs as it is sent, one piece after another.
pub(crate) fn options(index: IndexSource, paused: bool) -> Options {
    todo!()
}

/// A test host's options, its slow work run as `slow` says, and a worker's check call answered `Queued` unless its run already ended.
pub(crate) fn queued(index: IndexSource, paused: bool, slow: SlowWork) -> Options {
    todo!()
}

/// The claim on the checkout `root`, refused while another host holds it.
fn claim(root: &Path) -> Result<Arc<Claim>, fair_host::Error> {
    todo!()
}

/// A host whose tasks run on `backend`'s sessions.
pub(crate) fn background(
    root: &Path,
    backend: &FakeBackend,
    options: Options,
) -> Result<Arc<Host>, fair_host::Error> {
    todo!()
}

/// A host the session `_session` serves, whose tasks run on `backend`'s sessions; a claim names no holder.
pub(crate) fn background_as(
    root: &Path,
    _session: &str,
    backend: &FakeBackend,
    options: Options,
) -> Result<Arc<Host>, fair_host::Error> {
    todo!()
}

/// A host whose tasks run on `backend`'s sessions, carried with the layers of `targets`.
pub(crate) fn background_with(
    root: &Path,
    backend: &FakeBackend,
    options: Options,
    targets: &[Box<dyn Target>],
) -> Result<Arc<Host>, fair_host::Error> {
    todo!()
}

/// The main checkout of the repository that holds the checkout `root`, where the runtime keeps its sessions' worktrees.
pub(crate) fn main_root(root: &Path) -> PathBuf {
    todo!()
}

/// A host on `backend`'s sessions served on its socket, as a session's MCP
/// server serves it, so a command reaches it as it does a running host.
pub(crate) fn served(
    root: &Path,
    backend: &FakeBackend,
    options: Options,
) -> (Arc<Host>, HostSocket) {
    todo!()
}

/// A host whose session does every task itself, in its job's own worktree.
pub(crate) fn in_session(root: &Path, index: IndexSource) -> Result<Arc<Host>, fair_host::Error> {
    todo!()
}

/// A host driven by an external orchestrator through `poll`, `bind`, and `unbind`.
pub(crate) fn external(root: &Path, options: Options) -> Result<Arc<Host>, fair_host::Error> {
    todo!()
}

/// The author name of the repositories' own git identity. A commit by any
/// other author reads as upstream.
const OWN_AUTHOR: &str = "Test";

/// `rows`, lines as the table holds them (node, place, item, role) with a reason after them, stated to add. A row with no role places its node where it names no item, and carries it where it does.
pub(crate) fn stated_rows(rows: &str) -> StatedTies {
    todo!()
}

/// Translate story fixtures to worker choices at the same boundary as live calls.
pub(crate) fn stage_ties(
    service: &dyn Service,
    worker: &SessionId,
    ties: &StatedTies,
) -> Result<(), Error> {
    todo!()
}

/// Writes `text` whole to the file at `at`.
pub(crate) fn write(at: impl AsRef<Path>, text: &str) {
    todo!()
}

/// The text of the file at `at` a test or the tool wrote, which a test compares; none when there is no file.
pub(crate) fn text_of(at: impl AsRef<Path>) -> Option<String> {
    todo!()
}

/// The unified diff `text` a person gives, read as a patch.
pub(crate) fn patch(text: &str) -> fair_project::Patch {
    todo!()
}

/// The text of `bytes` the tool wrote to a stream, which a test compares.
pub(crate) fn text_in(bytes: &[u8]) -> String {
    todo!()
}

/// Writes `text` at `path` under `dir`, and for a design file the ids table
/// fmt leaves, as a person who runs `design fmt` after an edit does.
pub(crate) fn write_design(dir: &Path, path: &str, text: &str) {
    todo!()
}

/// The id of the node named `name` in `dir`'s ids table.
pub(crate) fn id_of(dir: &Path, name: &str) -> String {
    todo!()
}

/// The id of the first deliverable a folder declares by its `via` line in `dir`'s ids table.
pub(crate) fn deliverable_id(dir: &Path) -> String {
    todo!()
}

/// The page of the `notes` document the host's tests declare.
pub(crate) const PAGE: &str = "docs/notes.md";

/// The `notes` page with `text` as its one section's prose.
pub(crate) fn page(text: &str) -> String {
    todo!()
}

/// Writes the `notes` page with `text` into the workspace `dir`, as its
/// document worker does.
pub(crate) fn write_page(dir: &Path, text: &str) {
    todo!()
}

/// The longest a program a test runs takes.
pub(crate) const BOUND: Duration = Duration::from_mins(2);

/// Runs `command` to its end, with what it printed.
pub(crate) fn ran(command: Command) -> End {
    todo!()
}

/// Run one scratch crate's generated tests. Other fixtures can have the same
/// package name and version but different APIs, even in the same CI job.
pub(crate) fn statements(root: &Path, package: &str) -> End {
    todo!()
}

/// Keep the scratch package and its build artifacts separate from other runs.
pub(crate) fn scratch_test(root: &Path, package: &str, selection: &[&str]) -> End {
    todo!()
}

/// What a run printed on its standard output, whole.
pub(crate) fn out_of(end: &End) -> String {
    todo!()
}

/// Runs git in `dir`.
pub(crate) fn git_in(dir: &Path, args: &[&str]) -> String {
    todo!()
}

/// Runs git in `dir` with `args`, each passed on as the system's string it is, as a path a test made.
pub(crate) fn git_os(dir: &Path, args: &[&OsStr]) -> String {
    todo!()
}

/// Commits everything in `dir` that differs from HEAD, the local files of a
/// tooled job included. Returns whether it committed anything.
pub(crate) fn commit_all(dir: &Path) -> bool {
    todo!()
}

/// Keeps `commit_all` from committing the file at `path`, which a test leaves
/// in no commit.
pub(crate) fn leave_out(dir: &Path, path: &str) {
    todo!()
}

/// The reading a test gives: a commit by another author reads as upstream, and
/// the rest as git's place for them says.
pub(crate) fn reading_in(dir: &Path) -> Given {
    todo!()
}

/// A host whose calls that may start a reading also return its reading.
pub(crate) struct TestHost {
    host: Arc<Host>,
    root: PathBuf,
}

impl TestHost {
    pub(crate) fn new(host: Arc<Host>, root: &Path) -> Self {
        todo!()
    }

    pub(crate) fn arc(&self) -> Arc<Host> {
        todo!()
    }

    /// The page of the open rows that starts at `from`, as `show rows` gives it.
    pub(crate) fn rows(&self, from: usize) -> RowsPage {
        todo!()
    }

    /// The newest event, a mark to read later events from; none before the first.
    pub(crate) fn newest(&self) -> Option<EventId> {
        todo!()
    }

    /// Returns the reading of the edit a reader reads, until none is left
    /// and no work is due or in flight.
    pub(crate) fn read(&self) {
        todo!()
    }

    /// Commits what the test wrote, a tooled job's local files through the
    /// host as `fairbanks commit` does while a host runs, and looks for
    /// commits.
    pub(crate) fn poke(&self) {
        todo!()
    }

    /// Commits a tooled job's local files `paths`, or every one that differs
    /// with none, through the host.
    pub(crate) fn commit_local(&self, paths: &[&str]) -> Result<OnLine, Error> {
        todo!()
    }

    /// Looks for commits and leaves what no commit holds as it is.
    pub(crate) fn look(&self) {
        todo!()
    }

    pub(crate) fn resume(&self) {
        todo!()
    }

    pub(crate) fn observe_workers(&self) -> Result<(), fair_host::Error> {
        todo!()
    }

    /// One observe pass as of `now`.
    pub(crate) fn observe_workers_at(
        &self,
        now: std::time::Instant,
    ) -> Result<(), fair_host::Error> {
        todo!()
    }

    pub(crate) fn done(&self, worker: &SessionId, summary: &str) -> Result<Taken, Error> {
        todo!()
    }

    /// Submits with `rows`, lines as the table holds them, stated to add.
    pub(crate) fn done_stating(
        &self,
        worker: &SessionId,
        summary: &str,
        rows: &str,
    ) -> Result<Taken, Error> {
        todo!()
    }

    pub(crate) fn done_tying(
        &self,
        worker: &SessionId,
        summary: &str,
        ties: &StatedTies,
    ) -> Result<Taken, Error> {
        todo!()
    }

    /// Has `worker` call submit with `ties` and the `departures` a finishing task states.
    pub(crate) fn done_finishing(
        &self,
        worker: &SessionId,
        summary: &str,
        ties: &StatedTies,
        departures: &Departures,
    ) -> Result<Taken, Error> {
        todo!()
    }

    /// Decides an engine decision as a person.
    pub(crate) fn decide_engine(&self, decided: Decided) -> Result<(), Error> {
        todo!()
    }

    /// Decides a host event as a person.
    pub(crate) fn decide_event(&self, id: EventId, choice: EventChoice) -> Result<(), Error> {
        todo!()
    }

    /// Chooses continue on the open blast decision that holds the cascade of a
    /// person's edit, if one is open, and says whether it did.
    pub(crate) fn continue_blast(&self) -> bool {
        todo!()
    }

    /// Decides a host event by choice name ("wait", "wake", "relaunch", "retire"), with an optional model for relaunch.
    pub(crate) fn decide_on(
        &self,
        id: EventId,
        choice: &str,
        model: Option<&str>,
    ) -> Result<(), Error> {
        todo!()
    }

    /// Decides a host event by choice name.
    pub(crate) fn decide(&self, id: EventId, choice: &str) -> Result<(), Error> {
        todo!()
    }

    pub(crate) fn run(
        &self,
        layers: &[String],
        paths: &[String],
        at: Option<&str>,
    ) -> Result<Ran, Error> {
        todo!()
    }

    /// Runs what `ask` names, as a person.
    pub(crate) fn run_with(&self, ask: &ScopedRun) -> Result<Ran, Error> {
        todo!()
    }

    /// Runs the suggested edit of the finding `key`.
    pub(crate) fn apply(&self, key: &str) -> Result<Ran, Error> {
        todo!()
    }

    pub(crate) fn answer(&self, id: EventId, text: &str) -> Result<(), Error> {
        todo!()
    }

    /// Returns whether an event is an open host event or engine fact that asks a person.
    pub(crate) fn is_blast_event(event: &Event) -> bool {
        todo!()
    }
}

/// The calls that may land something give their reply once what they left
/// due has run, so the next read sees the land. A test that holds work in
/// flight calls the host through [`TestHost::arc`].
impl TestHost {
    /// Runs `call` on the host and waits for what it left due.
    fn drains<T>(&self, call: impl FnOnce(&Host) -> T) -> T {
        todo!()
    }

    pub(crate) fn undo(&self, call: calls::Undo) -> Result<(), Error> {
        todo!()
    }

    pub(crate) fn cancel(&self, call: calls::Cancel) -> Result<Vec<Said>, Error> {
        todo!()
    }

    pub(crate) fn extend(&self, call: calls::Extend) -> Result<Vec<Said>, Error> {
        todo!()
    }

    pub(crate) fn override_reading(&self, call: calls::Override) -> Result<Vec<Said>, Error> {
        todo!()
    }

    pub(crate) fn commit(&self, call: calls::Commit) -> Result<OnLine, Error> {
        todo!()
    }

    pub(crate) fn finish(&self, call: calls::Finish) -> Result<Finished, Error> {
        todo!()
    }

    pub(crate) fn step(&self, call: calls::Step) -> Result<StepReply, Error> {
        todo!()
    }

    pub(crate) fn finding(
        &self,
        caller: &Caller,
        call: calls::Finding,
    ) -> Result<Option<fair_protocol::prelude::FindingNumber>, Error> {
        todo!()
    }
}

impl Deref for TestHost {
    type Target = Host;

    fn deref(&self) -> &Host {
        todo!()
    }
}
