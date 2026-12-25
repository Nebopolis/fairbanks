use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use fair_base::{BlobId, CitedText, Digest, NoVerdict, OwnWords as _, RepoPath, TreeId};
use fair_form::{Fault, Format, Raw};
use fair_lang::FindingWords;
use fair_layer::engine::StageKey;
use fair_os::{By, Disk, FileLock, FileStream, Places, Printed, Run, Runner, Stop};
use fair_project::{CheckLimits, ProjectCommit, ReadCommit, Repository, ViewCommit};

use crate::call::CheckTarget;
use crate::error::{Behind, RunFault};
use crate::line::{Ahead, Asks, Held, Word};
use crate::on::{Asked, Declared, DocScan, LintRelaxation};
use crate::pool::Pool;
use crate::status::CheckState;
use crate::{
    CheckAsk, CheckId, CheckOn, CheckResult, CheckStatus, DesignCheck, DesignRun, Hear, RunError,
    RunNumber,
};

/// How many passing runs of a check its usual time is read from.
const RECENT: usize = 5;
/// How many multiples of its usual time a check runs before it counts as stuck.
const STUCK_FACTOR: u32 = 4;
/// The least time a check runs before it counts as stuck, even when its usual run is very short.
const STUCK_FLOOR: Duration = Duration::from_secs(60);
/// How long a program waits to seed a lockfile another run seeds.
const SEED_WAIT: Duration = Duration::from_mins(5);
/// How long a step of a run may go on past the bound of the program it runs, which ends at its bound and leaves the rest of the step to do.
const STEP_SLACK: Duration = Duration::from_secs(60);
/// The longest bound a layer's judge gives a program of its own, where the check timeout is shorter.
const JUDGE_BOUND: Duration = Duration::from_mins(20);
/// How long a stopped run has to end by itself before the queue ends it for those who wait on it.
const STOP_WAIT: Duration = Duration::from_secs(3);

/// What a command run in a staged slot left: the bytes it wrote to the output path it was given, or what it printed when it failed or wrote none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotOutput {
    /// The file it wrote, stored as a blob, which the tool only moves.
    Wrote(BlobId),
    /// It failed or wrote none, and printed this.
    Nothing(Printed),
}

/// Which check a run is asked under: the design check, of a commit's own tree or of other files, or a declared check as its tree declares it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum KeyCheck {
    Design { own: bool },
    Declared(Declared),
    Run(StageKey, bool),
}

/// What a run in flight is joined by: the tree, the read commit, the check, any declared check or stage run target, and for a declared check or stage run the digest of the ignored files a stage copies in, as they stood when its tree was taken. The design check's scope is no part of it, so every ask of one tree's design check joins one run, until a person stops it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    tree: TreeId,
    commit: ReadCommit,
    on: ViewCommit,
    check: KeyCheck,
    target: CheckTarget,
    included: Option<Digest>,
}

impl Key {
    /// The key of `ask`.
    fn of(ask: &CheckAsk) -> Key {
        todo!()
    }

    /// The check, as a status names it.
    fn id(&self) -> CheckId {
        todo!()
    }
}

/// Who waits on a run: an asker that hears its own ask's result, or a read of a commit's design check, which takes the run whole.
enum Waiter {
    Hear(Box<Hear>, CheckAsk),
    Design(mpsc::Sender<Result<DesignRun, NoVerdict>>),
}

/// What one run gave: the design check's run, own tree or standing alike, or the machine's failure, which says nothing of the tree; or a declared check's or a stage's run's result.
enum Ran {
    Design(Result<DesignRun, RunError>),
    Declared(CheckResult),
    Run(CheckResult),
}

impl Ran {
    /// What the asker of `ask` hears: a declared check's or a stage's run's result, or a design run narrowed to the asker's scope; a design run that failed on the machine says nothing of the tree.
    fn heard(&self, ask: &CheckAsk) -> CheckResult {
        todo!()
    }

    /// Whether the run as a whole passed.
    fn passed(&self) -> bool {
        todo!()
    }
}

/// Why a design run that gave `error` has no verdict.
fn design_unrun(error: &RunError) -> NoVerdict {
    todo!()
}

/// Tells each who waited on `asked` what it gave.
fn tell(asked: AskedRun, ran: &Ran) {
    todo!()
}

/// The result `result` of the check `declared`, which names the check's definition.
fn defined(declared: &Declared, result: CheckResult) -> CheckResult {
    todo!()
}

/// What a run says that was stopped once it ran.
fn stopped_words() -> FindingWords {
    todo!()
}

/// A run asked for and not yet heard.
struct AskedRun {
    /// The queue's own number of it, so a finished run removes only itself.
    serial: u64,
    /// The number of the first asker that numbered it.
    run: Option<RunNumber>,
    serves: Vec<RunNumber>,
    waiting: Vec<Waiter>,
    since: Instant,
    stand: Stand,
    /// Ends this run alone, in its wait or with the programs it runs, without disabling its pool slot.
    stop: Stop,
    /// What it runs on, for the result it gives when it is stopped before it ran.
    ask: CheckAsk,
    /// Why it stood still at the last look of [`Checks::stuck`].
    stuck: Option<RunError>,
}

impl AskedRun {
    /// The slot it is in, once it took one.
    fn slot(&self) -> Option<usize> {
        todo!()
    }
}

/// Where an asked run stands.
enum Stand {
    /// It waits for a slot, or in `slot` for its turn in the shared target, and its slot has yet to be staged from the checkout `from`, resolved.
    Queued { from: PathBuf, slot: Option<usize> },
    /// It runs, in `slot` for a declared check and in process for the design check.
    Running { slot: Option<usize>, since: Instant },
}

/// A piece of work under way: when it was first seen, and how long it may take.
#[derive(Clone, Copy)]
struct Step {
    since: Instant,
    within: Duration,
}

impl Step {
    fn new(within: Duration) -> Step {
        todo!()
    }

    fn is_overdue(&self, now: Instant) -> bool {
        todo!()
    }
}

/// A slot of the pool, as this queue knows it.
enum Slot {
    Free,
    /// Another process that shares the pool holds it, which says nothing of itself.
    Elsewhere(Step),
    Taken(Work),
}

/// What the run in a slot does.
struct Work {
    /// The check it runs, none for a command the job runs for itself.
    check: Option<CheckId>,
    /// Its own step, or while it waits for the shared target the holder's.
    step: Step,
    /// What it finds ahead of it while it waits for the shared target.
    ahead: Option<Ahead>,
    /// What it says of itself to those who wait for the shared target, once it held it.
    word: Option<Word>,
    /// The processes it ran at the last look. Others show that it gets on.
    processes: Vec<fair_os::Process>,
}

impl Slot {
    /// Whether what holds the slot shows no progress at `now`; a free one is about to be taken.
    fn is_overdue(&self, now: Instant, target: &Path) -> bool {
        todo!()
    }

    /// The check that holds it, none where it is free or its holder does not say.
    fn check(&self) -> Option<CheckId> {
        todo!()
    }

    fn work(&mut self) -> Option<&mut Work> {
        todo!()
    }
}

/// The queue's state.
#[derive(Default)]
struct Queue {
    slots: Vec<Slot>,
    /// Who waits for a slot, the first to ask first.
    line: VecDeque<u64>,
    asked: BTreeMap<Key, AskedRun>,
    recent: BTreeMap<KeyCheck, VecDeque<Duration>>,
    /// A memo of the newest run of a commit's own tree, with that tree and commit: a pure computation of them, so a miss runs it again. The follow and the recheck read its findings through `design_of`, and a new ask of that exact tree and commit hears its result at once through its `Hear`.
    design: Option<(TreeId, ViewCommit, DesignRun)>,
    /// The serial the next run takes, which is its place in the line for a slot.
    next: u64,
}

impl Queue {
    /// The middle of `check`'s recent passing times.
    fn usual(&self, check: &KeyCheck) -> Option<Duration> {
        todo!()
    }

    /// The next number, which is the last place in the line for a slot.
    fn last_in_line(&mut self) -> u64 {
        todo!()
    }

    /// Takes the run of `key` and `serial` out, none when it is out already.
    fn take_out(&mut self, key: &Key, serial: u64) -> Option<AskedRun> {
        todo!()
    }

    /// Whether somebody already hears of what the run that stood still for `error` waits behind: a run of this queue that stands still itself, or that a person just stopped.
    fn is_heard_ahead(&self, error: &RunError) -> bool {
        todo!()
    }
}

/// How long a check runs whose usual time is `usual` before it counts as stuck.
fn usual_bound(usual: Duration) -> Duration {
    todo!()
}

/// A run that stands still, as a look of [`Checks::stuck`] found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standstill {
    serial: u64,
    run: RunNumber,
    why: RunError,
}

impl Standstill {
    /// The number of the first asker of the run.
    #[must_use]
    pub fn run(&self) -> RunNumber {
        todo!()
    }

    /// Why it stands still.
    #[must_use]
    pub fn why(&self) -> &RunError {
        todo!()
    }

    /// Whether this and `other`, from two looks, are one run that stands still for one reason.
    #[must_use]
    pub fn is_same(&self, other: &Standstill) -> bool {
        todo!()
    }
}

/// What the checks share between their copies and the threads that run them.
struct Shared {
    repository: Repository,
    design: DesignCheck,
    limits: CheckLimits,
    pool: Pool,
    runner: Arc<dyn Runner>,
    queue: Mutex<Queue>,
    freed: Condvar,
    pool_stop: Stop,
}

/// A job's checks: its pool of check checkouts and the processes running in them, the design check over the kinds in use, the runs in flight that a second ask joins, and a memo of the newest commit's design run. It keeps no result: each goes to its hearer. Every check starts the same way, returns at once and is heard once. The pool has one other use, a command run in a slot ([`Checks::slot_output`]). Copies share one queue.
#[derive(Clone)]
pub struct Checks {
    shared: Arc<Shared>,
}

/// A slot taken, with its lock against other processes that share the pool; dropped, it frees the slot.
struct Taken<'c> {
    checks: &'c Checks,
    slot: usize,
    _lock: FileLock,
}

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        todo!()
    }
}

/// A run in the queue, from its ask until it is heard: dropped before that, as when its thread does not start or fails, it takes its own run out of the queue, and each waiter hears that it gave no verdict.
struct Running {
    checks: Checks,
    key: Key,
    serial: u64,
}

impl Running {
    /// Runs its check, which `ask` asked for, and tells each who waits.
    fn run(self, ask: &CheckAsk) {
        todo!()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        todo!()
    }
}

/// Does `work` on a thread of its own; where none starts, drops it, so what it holds says what it did not do.
fn on_thread(work: impl FnOnce() + Send + 'static) {
    todo!()
}

impl Checks {
    /// The checks of `repository`'s job, its design check `design`, with `limits` as this machine sets them, each program run through `runner`.
    #[must_use]
    pub fn of(
        design: DesignCheck,
        repository: &Repository,
        limits: CheckLimits,
        runner: Arc<dyn Runner>,
    ) -> Checks {
        todo!()
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        todo!()
    }

    /// Starts `ask` for `asker` and returns at once: `hear` hears its result once. For the design check, the memo's run of that exact tree and commit answers it at once, narrowed to the ask's scope; any other ask hears on the thread that runs it, and an ask of a run already under way that nobody stopped joins it, a scoped ask of the design check included. The checks keep no result: each goes to its hearer, which gives it to what it is evidence for.
    pub fn start(&self, ask: &CheckAsk, asker: RunNumber, hear: Hear) {
        todo!()
    }

    /// The run of the whole design check of `commit`'s own tree, for a reader of its findings: the memo's when it holds that commit's run, or else run, or joined while it runs, and waited for until the one run ends, by the prover's own bounds. It gives no verdict: a verdict reaches an asker only through its `Hear`.
    ///
    /// # Errors
    /// Git fails before the run, or the run gave no verdict.
    pub fn design_of(&self, commit: &ViewCommit) -> Result<DesignRun, RunError> {
        todo!()
    }

    /// Adds `waiter` to the run of `key` under way, or starts one on a thread of its own. A run that a person stopped answers only those who asked before, so it ends for them now, and whoever asks after that gets a run of its own.
    fn ask(
        &self,
        mut queue: MutexGuard<'_, Queue>,
        key: Key,
        ask: &CheckAsk,
        asker: Option<RunNumber>,
        waiter: Waiter,
    ) {
        todo!()
    }

    /// Runs the asked check `key` of `serial`, and tells each who waits.
    fn run(&self, key: &Key, serial: u64, ask: &CheckAsk) {
        todo!()
    }

    /// Takes the run of `key` and `serial` out of the queue with what it gave, a commit's own design run memoized, and tells each who waited.
    fn ended(&self, key: &Key, serial: u64, ran: &Ran) {
        todo!()
    }

    /// Waits until no run asked here has yet to stage its slot from the checkout at `dir`, so that checkout can go: each such run stages, or ends, as when it is stopped, and then what it still reads serves nobody.
    pub fn wait_unread(&self, dir: &Path) {
        todo!()
    }

    /// Takes a free slot for `check`, none for a command the job runs for itself, once `place` is the first in the line, waiting for one until `stop` or the pool stops.
    fn take_slot(
        &self,
        place: u64,
        check: Option<&CheckId>,
        stop: &Stop,
    ) -> Result<Taken<'_>, RunError> {
        todo!()
    }

    /// The first slot of `queue` that neither it nor another process holds, taken for `check`.
    fn free_slot(
        &self,
        queue: &mut Queue,
        check: Option<&CheckId>,
    ) -> Result<Option<Taken<'_>>, RunError> {
        todo!()
    }

    /// How long a step of a run may take: a program's bound, and what the step does beside it.
    fn step_bound(&self) -> Duration {
        todo!()
    }

    /// Notes that the run in `slot` goes on to a step that may take `within`, and says so to those who wait for the shared target while it holds it.
    fn step(&self, slot: usize, within: Duration) {
        todo!()
    }

    /// Takes the shared target for the build of `staged` in the slot of `taken`, noting there what it waits behind.
    fn take_target(
        &self,
        taken: &Taken<'_>,
        check: Option<CheckId>,
        (staged, worktree): (&crate::pool::Staged, &fair_project::Worktree),
        stop: &Stop,
    ) -> Result<Held, RunError> {
        todo!()
    }

    /// The bounded run of `check` with `target` added to its command in `slot`; why it cannot run on the tree there, where it names a manifest the tree does not hold.
    fn run_of(
        &self,
        check: &Declared,
        target: &CheckTarget,
        slot: usize,
        stop: &Stop,
    ) -> Result<Run, String> {
        todo!()
    }

    /// Runs the declared check `declared` of `ask` in a free slot staged to its tree, holding the shared target for a cargo check.
    fn run_declared(
        &self,
        key: &Key,
        serial: u64,
        ask: &CheckAsk,
        declared: &Declared,
    ) -> CheckResult {
        todo!()
    }

    /// Runs each program of the run of `stage` in a free slot staged to the tree of `ask`, holding the shared target, since a program may build the one it drives, each given the path its output goes to beside the slot; then the stage's layer judges the outputs. A program that fails, runs past its bound or writes nothing fails the run with what it printed.
    fn run_programs(
        &self,
        key: &Key,
        serial: u64,
        ask: &CheckAsk,
        stage: &StageKey,
        run_opts: (bool, &CheckTarget),
    ) -> CheckResult {
        todo!()
    }

    /// Runs the program `program` of a slot at `dir` to write `output`, under the check timeout and `stop`; the failed result of it when it fails or writes nothing.
    fn run_program(
        &self,
        ask: &CheckAsk,
        dir: &Path,
        program: &fair_layer::StageProgram,
        output: &Path,
        run_opts: (bool, &CheckTarget),
        stop: &Stop,
    ) -> Result<(), Box<CheckResult>> {
        todo!()
    }

    /// Runs `then` in a free slot staged to the tree of `ask`, with the slot's directory, its number, this run's stop, and the shared target when `builds`; the result `then` gives, or that the check was stopped or its slot did not set up.
    fn in_slot(
        &self,
        key: &Key,
        serial: u64,
        ask: &CheckAsk,
        builds: bool,
        then: impl FnOnce(&Path, usize, &Stop, Option<Held>) -> CheckResult,
    ) -> CheckResult {
        todo!()
    }

    /// Why a stopped run gave no verdict: the pool stops, or a person stopped the run.
    fn stopped_why(&self) -> NoVerdict {
        todo!()
    }

    /// Every run not yet heard, as a status shows it.
    #[must_use]
    pub fn running(&self, now: Instant) -> Vec<CheckStatus> {
        todo!()
    }

    /// The status of the in-flight run serving `run`, if it has not yet ended.
    #[must_use]
    pub fn status_of(&self, run: RunNumber, now: Instant) -> Option<CheckStatus> {
        todo!()
    }

    /// The status of the asked run `key`.
    fn status(queue: &Queue, key: &Key, asked: &AskedRun, now: Instant) -> CheckStatus {
        todo!()
    }

    /// Each run that keeps those who wait on it waiting while nothing gets on, and why, as of a look at `now`: a declared check far past its usual time, a run whose step takes longer than it may, and a run that waits behind what takes longer than it may. A run that waits behind others that still have their time is none of them, nor is one that waits behind another run found here, or behind one a person just stopped, since whoever hears of that one can set both going.
    #[must_use]
    pub fn stuck(&self, now: Instant) -> Vec<Standstill> {
        todo!()
    }

    /// Why the run `asked` of `key` stands still at `now`, none while it, or what it waits behind, gets on.
    fn standing(
        &self,
        queue: &Queue,
        key: &Key,
        asked: &AskedRun,
        now: Instant,
    ) -> Option<RunError> {
        todo!()
    }

    /// Why what `run` numbers stood still at the last look of [`Checks::stuck`], for a caller that waits on it no longer. None for a declared check that runs far past its usual time, which still ends at its bound.
    #[must_use]
    pub fn stands(&self, run: RunNumber) -> Option<RunError> {
        todo!()
    }

    /// Stops the run that a look of [`Checks::stuck`] found to stand still, wherever it stands by now, without closing the pool. Whoever waits on it hears its end, by the check itself or, where it does not end within [`STOP_WAIT`], by the queue. Returns whether it was still under way.
    #[must_use]
    pub fn stop(&self, found: &Standstill) -> bool {
        todo!()
    }

    /// Waits for the stopped run of `key` and `serial` to end by itself, and ends it for those who wait on it when it does not.
    fn end_stopped(&self, key: &Key, serial: u64) {
        todo!()
    }

    /// Tells each who waited on `asked` that it was stopped, where it did not end by itself.
    fn tell_stopped(&self, asked: AskedRun) {
        todo!()
    }

    /// Stops every declared run and the pool, and waits until no slot is busy; a design check's run ends by itself.
    pub fn stop_all(&self) {
        todo!()
    }

    /// Stops every run as [`Checks::stop_all`] does, and removes the pool's checkouts, which a finished job leaves no use for.
    ///
    /// # Errors
    /// The pool's folder cannot be removed.
    pub fn end(&self) -> Result<(), RunError> {
        todo!()
    }

    /// Removes the check pool's checkouts for `repository`, leaving the shared build target intact.
    ///
    /// # Errors
    /// The pool's folder cannot be removed.
    pub fn remove_pool(repository: &Repository) -> Result<(), RunError> {
        todo!()
    }

    /// What the command `command` makes for a slot's directory and an output path left, run in a slot of the pool staged to `commit`'s own tree, bounded by the check timeout, with the shared build target. A command that fails wrote nothing, whatever stands at the output path.
    ///
    /// # Errors
    /// The slot does not stage, the program does not start, the pool stops it, or it runs past its bound.
    pub fn slot_output(
        &self,
        commit: &ProjectCommit<impl fair_project::Whole>,
        command: impl FnOnce(&Path, &Path) -> Command,
    ) -> Result<SlotOutput, RunError> {
        todo!()
    }
}

/// Appends `extra` to the last configured `key` value in `env`, or returns `extra` alone when unset or empty.
fn append_env_flag(env: &[(String, String)], key: &str, extra: &str) -> String {
    todo!()
}

/// Where a declared check runs in its slot.
struct Placed {
    /// The arguments it runs with.
    args: Vec<String>,
    /// The folder it runs in.
    dir: PathBuf,
    /// The manifests a cargo command names, each by its path in the slot.
    manifests: Vec<PathBuf>,
}

impl Placed {
    /// Where `check` runs under `slot_dir`. A cargo command that names a manifest with `--manifest-path` runs in that manifest's folder without the flag, so cargo reads that folder's `.cargo/config.toml` and its ancestors', as it does for a command run there. Any other command runs in `slot_dir` with its arguments as declared. An error says that the manifest lies outside the slot, whose tree the check judges.
    fn of(check: &Declared, slot_dir: &Path) -> Result<Placed, String> {
        todo!()
    }
}

/// `path`, a file under a folder, with its `.` and `..` steps worked out; none where it leads out of the folder.
fn below_top(path: &Path) -> Option<PathBuf> {
    todo!()
}

/// Builds the [`Command`] for a declared check with `target_words`, `wrapper`, `env`, lint relaxations, and `RUSTDOCFLAGS` applied, run as `placed` says.
fn declared_command(
    check: &Declared,
    placed: Placed,
    target_words: &[String],
    wrapper: &[String],
    env: &[(String, String)],
    target_dir: &Path,
) -> Command {
    todo!()
}

/// Guards a temporary `Cargo.lock` seeded into a standalone manifest directory,
/// holding an exclusive file lock for the duration of the command and removing
/// the seeded file on drop before releasing the lock.
pub(crate) struct SeededLock {
    path: PathBuf,
    _lock: FileLock,
}

impl Drop for SeededLock {
    fn drop(&mut self) {
        todo!()
    }
}

/// Seeds a standalone Cargo manifest directory (such as `<verify>/adapters/rust/`) with a
/// `Cargo.lock` atomically copied from a workspace in `dir` when the manifest has no lockfile
/// of its own, returning an RAII guard that removes the file when dropped.
pub(crate) fn seed_cargo_lock(
    dir: &Path,
    program: &fair_layer::StageProgram,
) -> Option<SeededLock> {
    todo!()
}

/// Finds a workspace `Cargo.lock` in `dir`, preferring the root lockfile and otherwise picking
/// the largest `Cargo.lock` within two directory levels under `dir`.
fn find_workspace_cargo_lock(dir: &Path) -> Option<PathBuf> {
    todo!()
}

/// Raw lossy UTF-8 text of a rendered rustdoc HTML file.
struct HtmlText(String);

impl Format for HtmlText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Self, Self::Fault> {
        todo!()
    }
}

/// Unresolved intra-doc links (`[<code>...</code>]`) and source link parsed from one rustdoc HTML file.
struct UnresolvedDocLinks {
    tokens: Vec<String>,
    source_href: Option<String>,
}

impl UnresolvedDocLinks {
    fn scan(html: &str, local_crates: &[String]) -> Self {
        todo!()
    }
}

/// Finds the start of the next `<{tag}>` / `<{tag} ...>` opening tag in `html`.
fn find_open_tag(html: &str, tag: &str) -> Option<usize> {
    todo!()
}

/// Returns the byte offset immediately after the balanced `</{tag}>` closing `html[after_open..]`.
fn skip_balanced_element(html: &str, after_open: usize, tag: &str) -> usize {
    todo!()
}

/// Whether a rustdoc source `href` names one of `local_crates`, or `None` when `href` carries no
/// `src/<crate>/` segment.
fn href_is_local(href: Option<&str>, local_crates: &[String]) -> Option<bool> {
    todo!()
}

/// Walks opening tags starting with `open_prefix`, returning the first `Some` mapped from a tag's
/// attribute slice.
fn find_tag_attrs<'a, T>(
    html: &'a str,
    open_prefix: &str,
    mut f: impl FnMut(&'a str) -> Option<T>,
) -> Option<T> {
    todo!()
}

/// Whether `summary`'s rustdoc source link belongs outside `local_crates` (treating a missing
/// source link as foreign only when the page itself emits local source links, so
/// `#![doc(html_no_source)]` pages do not skip local impls).
fn summary_is_foreign_source(
    summary: &str,
    local_crates: &[String],
    page_has_local_source: bool,
) -> bool {
    todo!()
}

/// Whether `summary` contains a `<section ...>` for an impl block, trait-impl item, or method
/// (covering foreign blanket impls, inherited foreign trait methods, and `Deref` target methods).
fn summary_is_impl_or_method(summary: &str) -> bool {
    todo!()
}

/// Cached forward needle position in a single HTML scan, keeping total search work O(|html|).
#[derive(Default)]
struct Needle {
    next: Option<usize>,
    done: bool,
}

impl Needle {
    fn at(
        &mut self,
        html: &str,
        pos: usize,
        find: impl FnOnce(&str) -> Option<usize>,
    ) -> Option<usize> {
        todo!()
    }
}

/// Next token or skipped block encountered while scanning rustdoc HTML.
#[derive(Clone, Copy)]
enum HtmlStep {
    Bracket,
    Pre,
    InheritedDoc,
    Details,
}

/// Scans rustdoc HTML outside `<pre>...</pre>` blocks, copied trait-definition summaries
/// (`<div class='docblock'>`), and foreign impl/trait-impl/Deref-method toggles for literal
/// `[<code>...</code>]` spans (requiring the closing `]` immediately after `</code>` so
/// mathematical intervals such as `[<code>begin</code>, <code>end</code>)` do not false-positive).
fn find_unresolved_tokens(
    html: &str,
    local_crates: &[String],
    page_has_local_source: bool,
) -> Vec<String> {
    todo!()
}

/// Reads the double-quoted value of HTML attribute `name` within a tag's attribute slice.
fn html_attr_value<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    todo!()
}

/// Whether the tag's `class="..."` attribute contains `expected` as a whitespace-delimited token.
fn has_html_class(attrs: &str, expected: &str) -> bool {
    todo!()
}

/// Extracts the `href` attribute from the first rustdoc `<a ... class="... src ..." ...>` source link.
fn extract_rustdoc_source_href(html: &str) -> Option<String> {
    todo!()
}

/// Extracts the rustdoc source crate directory name from a `src/<crate>/...` link `href`.
fn source_crate_of_href(href: &str) -> Option<&str> {
    todo!()
}

/// Removes HTML tags and collapses whitespace inside a `[<code>...</code>]` span.
fn strip_html_tags(raw: &str) -> String {
    todo!()
}

/// Removes stale rustdoc HTML directories for `doc_scan.crates` under `<target>/doc/` and
/// `<target>/*/doc/`, propagating any real OS removal error.
fn clear_doc_crate_dirs(target_dir: &Path, doc_scan: &DocScan) -> Result<(), RunError> {
    todo!()
}

/// Locates `<target>/doc/<doc_crate>` (falling back to `<target>/*/doc/<doc_crate>` when Cargo
/// writes target-triple doc outputs) after `cargo doc --no-deps` exits 0.
fn locate_doc_crate_dirs(target_dir: &Path, doc_crate: &str) -> Result<Vec<PathBuf>, RunError> {
    todo!()
}

/// Resolves a rustdoc HTML page back to a crate source `RepoPath` inside `slot_dir`.
fn resolve_doc_source_path(
    slot_dir: &Path,
    manifest_dir: &str,
    doc_crate: &str,
    source_href: Option<&str>,
) -> Option<RepoPath> {
    todo!()
}

/// Formats one crate HTML file's unresolved `[<code>...</code>]` tokens as a concise diagnostic line.
fn format_unresolved_doc_line(
    crate_doc_dir: &Path,
    doc_crate: &str,
    path: &Path,
    tokens: &[String],
) -> String {
    todo!()
}

/// Scans each expected rustdoc HTML directory in `doc_scan.crates` after `cargo doc --no-deps`
/// exits 0. Fails the check if any local crate HTML page renders literal `[<code>...</code>]`,
/// skips inlined foreign dependency re-exports, and returns `Err` (`NoVerdict::Unrun`) on I/O
/// failure or when zero HTML files exist for an expected crate.
fn check_doc_html_brackets(
    target_dir: &Path,
    doc_scan: &DocScan,
    slot_dir: &Path,
    ask: &CheckAsk,
    relaxed: bool,
) -> Result<Option<CheckResult>, FindingWords> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CheckCall;

    use std::sync::atomic::{AtomicUsize, Ordering};

    use fair_form::Whole;
    use fair_layer::engine::InUse;
    use fair_os::{By, Emitted, End, Exit, OsError, Processes, Scratch, WholeFile as _};
    use fair_project::{GitCaller, Identity, Opening};

    fn test_caller() -> GitCaller {
        todo!()
    }

    /// Creates a minimal git repository on `main` holding `files` in a single commit.
    fn git_repo(files: &[(&str, &str)]) -> (Scratch, Repository, ViewCommit) {
        todo!()
    }

    /// A runner whose first call succeeds immediately and whose second call blocks until released,
    /// signaling once entered so a test can observe the in-flight queue deterministically.
    struct GatedRunner {
        calls: AtomicUsize,
        second_entered: mpsc::Sender<()>,
        release_second: Mutex<mpsc::Receiver<()>>,
    }

    impl Runner for GatedRunner {
        fn wait(&self, _run: Run) -> Result<End, OsError> {
            todo!()
        }

        fn detach(&self, _run: Run) -> Result<(), OsError> {
            todo!()
        }
    }

    #[test]
    fn reasking_a_check_between_ended_and_running_drop_keeps_the_new_run_and_its_verdict() {
        todo!()
    }

    #[test]
    fn stuck_detects_slow_check_and_stop_kills_only_that_run() {
        todo!()
    }

    /// Far past every bound of a step under [`CheckLimits::default`].
    const LONG: Duration = Duration::from_hours(1);

    /// A runner whose programs say that they started, by their first argument, and pass once a word for them comes, whatever stops them; `quick` passes at once.
    struct HeldRunner {
        started: Mutex<mpsc::Sender<String>>,
        release: Mutex<BTreeMap<String, mpsc::Receiver<()>>>,
    }

    impl Runner for HeldRunner {
        fn wait(&self, run: Run) -> Result<End, OsError> {
            todo!()
        }

        fn detach(&self, _run: Run) -> Result<(), OsError> {
            todo!()
        }
    }

    /// The checks of a job whose cargo checks `a`, `b`, `c` and `d` hold the shared build folder, or a slot alone where they are `x`, `y`, `z` and `w`, until released.
    struct Job {
        checks: Checks,
        repo: Repository,
        started: mpsc::Receiver<String>,
        release: BTreeMap<String, mpsc::Sender<()>>,
        heard: BTreeMap<String, mpsc::Receiver<CheckResult>>,
    }

    const BUILDS: [&str; 4] = ["a", "b", "c", "d"];
    const PLAIN: [&str; 4] = ["x", "y", "z", "w"];

    fn held_checks() -> String {
        todo!()
    }

    impl Job {
        fn of(repo: Repository) -> Job {
            todo!()
        }

        fn of_name(&self, name: &str) -> CheckAsk {
            todo!()
        }

        fn ask(&mut self, run: u64, name: &str) {
            todo!()
        }

        /// Has the check `name` known to end within a second.
        fn is_usually_quick(&self, name: &str) {
            todo!()
        }

        /// The runs a look `after` now names.
        fn named(&self, after: Duration) -> Vec<u64> {
            todo!()
        }

        /// Whether a check that waits for the build folder found `ahead` there.
        fn finds_ahead(&self, ahead: &str) -> bool {
            todo!()
        }

        /// Stops `run` as a person does, by the event a look raised about it.
        fn stop(&self, run: u64) {
            todo!()
        }

        fn starts(&self) -> String {
            todo!()
        }

        fn hears(&self, name: &str) -> CheckResult {
            todo!()
        }

        /// Returns once `run` waits behind what `behind` names, which nobody hears of while it gets on.
        fn waits(&self, run: u64, behind: &str) {
            todo!()
        }
    }

    #[test]
    fn a_check_behind_a_build_of_another_job_that_stands_still_is_named_and_a_stop_ends_its_wait() {
        todo!()
    }

    #[test]
    fn a_check_behind_a_build_that_does_not_say_what_it_is_is_named_too() {
        todo!()
    }

    #[test]
    fn checks_take_a_slot_in_the_order_they_asked_and_one_that_waits_for_it_can_be_stopped() {
        todo!()
    }

    #[test]
    fn a_stopped_check_whose_program_goes_on_still_ends_for_who_waits_on_it() {
        todo!()
    }

    #[test]
    fn an_ask_after_a_stop_gets_a_run_of_its_own() {
        todo!()
    }

    #[test]
    fn a_hearer_that_fails_takes_no_verdict_from_who_asks_after_a_stop() {
        todo!()
    }

    #[test]
    fn a_check_the_pools_stop_ends_answers_nothing() {
        todo!()
    }

    /// A design check reads no ignored file, so its run answers each ask of the same tree, whatever the checkout's ignored files say by then.
    #[test]
    fn a_design_result_answers_who_asked_after_an_ignored_file_changed() {
        todo!()
    }

    #[test]
    fn a_command_that_did_not_finish_well_wrote_no_output() {
        todo!()
    }

    /// A check judges the manifest it names in the tree it was asked of, or fails: it never runs on another.
    #[test]
    fn a_cargo_check_whose_manifest_the_tree_does_not_hold_fails() {
        todo!()
    }

    #[test]
    fn what_a_lost_ask_hears_tells_which_question_it_was() {
        todo!()
    }

    #[test]
    fn a_check_behind_one_that_is_only_slower_than_usual_is_left_alone() {
        todo!()
    }

    #[test]
    fn a_build_behind_one_that_is_only_slower_than_usual_is_left_alone() {
        todo!()
    }

    #[test]
    fn a_stop_of_a_run_of_several_checks_stops_the_one_that_was_named() {
        todo!()
    }

    #[test]
    fn a_check_whose_processes_change_gets_on_and_one_whose_processes_stay_does_not() {
        todo!()
    }

    #[test]
    fn a_build_that_moved_on_since_it_was_last_seen_does_not_stand_still() {
        todo!()
    }

    #[test]
    fn declared_command_appends_deferred_doc_lints_after_dash_dash() {
        todo!()
    }

    /// The command of `check` placed in `slot`.
    fn command_of(
        check: &Declared,
        target_words: &[String],
        wrapper: &[String],
        env: &[(String, String)],
        slot: &Path,
        target_dir: &Path,
    ) -> Command {
        todo!()
    }

    /// A cargo check named with `--manifest-path` runs in the manifest's folder, so cargo reads that folder's `.cargo/config.toml`, which a run from the slot's top with the flag never did; a check with no manifest, or of another program, runs in the slot's top with its arguments as declared.
    #[test]
    fn a_cargo_check_runs_in_its_manifests_folder_without_the_flag() {
        todo!()
    }

    #[test]
    fn declared_command_sets_and_appends_rustflags_and_rustdocflags() {
        todo!()
    }

    #[test]
    fn relaxed_doc_lints_rewrites_and_restores_crate_root_and_manifest_on_drop() {
        todo!()
    }

    #[test]
    fn defer_docs_run_sets_relaxed_and_stays_separate_from_strict_clippy() {
        todo!()
    }

    #[test]
    fn no_verdict_from_deferred_clippy_preserves_relaxed_isolation() {
        todo!()
    }

    fn cargo_crate_repo(
        crate_name: &str,
        lib_rs: &str,
    ) -> (
        Scratch,
        Arc<InUse>,
        Repository,
        ViewCommit,
        fair_base::NodeKey,
    ) {
        todo!()
    }

    fn cargo_crate_repo_with(
        manifest: &str,
        lib_rs: &str,
        extra_files: &[(&str, &str)],
    ) -> (
        Scratch,
        Arc<InUse>,
        Repository,
        ViewCommit,
        fair_base::NodeKey,
    ) {
        todo!()
    }

    fn commit_lib_rs(scratch: &Scratch, repo: &Repository, lib_rs: &str) -> ViewCommit {
        todo!()
    }

    fn run_one_check(checks: &Checks, ask: &CheckAsk, run_id: u64) -> CheckResult {
        todo!()
    }

    #[test]
    fn a_check_that_builds_marks_the_shared_target_as_a_cache() {
        todo!()
    }

    #[test]
    fn a_check_of_one_workspace_never_passes_on_the_build_of_another_with_a_package_of_its_name() {
        todo!()
    }

    #[test]
    fn doc_of_fails_on_unresolved_html_bracket_links_and_passes_when_clean() {
        todo!()
    }

    #[test]
    fn doctest_of_catches_failing_doctest_and_passes_clean_doctest() {
        todo!()
    }

    #[test]
    fn doc_html_scanner_handles_missing_dir_intervals_pre_blocks_and_multi_class_src() {
        todo!()
    }

    #[test]
    fn doc_html_scanner_skips_foreign_reexports_and_bounds_excerpt() {
        todo!()
    }

    const FOREIGN_DEP_LIB: &str = "\
//! Dependency crate.

/// Dependency type linked inside `dep-crate` docs.
pub struct DepTy;

impl DepTy {
    /// Inherent method linking to [`DepTy`], surfaced via `Deref`.
    pub fn dep_method(&self) {}
}

/// Foreign trait whose methods link to [`DepTy`].
pub trait DepTrait {
    /// Required method linking to [`DepTy`].
    fn req(&self);

    /// Default method linking to [`DepTy`].
    fn def(&self) {}
}

/// Foreign blanket trait.
pub trait Blanket {
    /// Blanket trait method linking to [`DepTy`].
    fn blanket(&self);
}

impl<T> Blanket for T {
    /// Blanket impl doc linking to [`DepTy`].
    fn blanket(&self) {}
}
";

    #[test]
    fn doc_of_ignores_inherited_foreign_trait_and_blanket_links_but_catches_local_impl_links() {
        todo!()
    }

    #[test]
    fn doc_html_scanner_distinguishes_local_and_foreign_trait_and_blanket_docs() {
        todo!()
    }
}
