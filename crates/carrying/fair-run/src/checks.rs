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
use crate::passes::Passes;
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

/// What a run in flight is joined by: the tree, the tree its work started from, the read commit, the check, any declared check or stage run target, and for a declared check or stage run the digest of the ignored files a stage copies in, as they stood when its tree was taken. The design check's scope is no part of it, so every ask of one tree's design check joins one run, until a person stops it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    tree: TreeId,
    since: Option<TreeId>,
    commit: ReadCommit,
    on: ViewCommit,
    check: KeyCheck,
    target: CheckTarget,
    included: Option<Digest>,
}

impl Key {
    /// The key of `ask`.
    fn of(ask: &CheckAsk) -> Key {
        let (check, target, included) = match &ask.asked {
            Asked::Declared { declared, target } => (
                KeyCheck::Declared(declared.clone()),
                target.clone(),
                Some(ask.on.included()),
            ),
            Asked::Design { .. } => (
                KeyCheck::Design { own: ask.on.own() },
                CheckTarget::default(),
                None,
            ),
            Asked::Run {
                stage,
                compile_only,
                target,
            } => (
                KeyCheck::Run(stage.clone(), *compile_only),
                target.clone(),
                Some(ask.on.included()),
            ),
        };
        Key {
            tree: ask.on.tree().clone(),
            since: ask.on.before().cloned(),
            commit: ask.on.head().clone(),
            on: ask.on.on().clone(),
            check,
            target,
            included,
        }
    }

    /// The check, as a status names it.
    fn id(&self) -> CheckId {
        match &self.check {
            KeyCheck::Design { .. } => CheckId::DESIGN,
            KeyCheck::Declared(declared) => CheckId::declared(declared.name.clone()),
            KeyCheck::Run(stage, _) => CheckId::run(stage.clone()),
        }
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
        match self {
            Ran::Design(Ok(run)) => run.result(ask.scope(), Some(ask.on.digest())),
            Ran::Design(Err(why)) => {
                CheckResult::none_for(ask, design_unrun(why), Some(why.words()))
            }
            Ran::Declared(result) | Ran::Run(result) => result.clone(),
        }
    }

    /// Whether the run as a whole passed.
    fn passed(&self) -> bool {
        match self {
            Ran::Design(run) => {
                (run.as_ref()).is_ok_and(|run| run.result(None, None).outcome().passed())
            }
            Ran::Declared(result) | Ran::Run(result) => result.outcome().passed(),
        }
    }
}

/// Why a design run that gave `error` has no verdict.
fn design_unrun(error: &RunError) -> NoVerdict {
    match error.0 {
        RunFault::Stopped => NoVerdict::Stopped,
        _ => NoVerdict::Machine,
    }
}

/// Tells each who waited on `asked` what it gave.
fn tell(asked: AskedRun, ran: &Ran) {
    for waiter in asked.waiting {
        match waiter {
            Waiter::Hear(hear, ask) => hear.heard(ran.heard(&ask)),
            Waiter::Design(tell) => {
                let _ = tell.send(match ran {
                    Ran::Design(Ok(run)) => Ok(run.clone()),
                    Ran::Design(Err(why)) => Err(design_unrun(why)),
                    Ran::Declared(_) | Ran::Run(_) => Err(NoVerdict::Unheard),
                });
            }
        }
    }
}

/// The result `result` of the check `declared`, which names the check's definition.
fn defined(declared: &Declared, result: CheckResult) -> CheckResult {
    let mut definition = Vec::new();
    if fair_form::Json(declared)
        .write_line(&mut definition)
        .is_ok()
    {
        result.with_definition(&definition)
    } else {
        result
    }
}

/// What a run says that was stopped once it ran.
fn stopped_words() -> FindingWords {
    fair_base::said!("the check was stopped before it gave a result")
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
        match self.stand {
            Stand::Queued { slot, .. } | Stand::Running { slot, .. } => slot,
        }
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
        Step {
            since: Instant::now(),
            within,
        }
    }

    fn is_overdue(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= self.within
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
        match self {
            Slot::Free => false,
            Slot::Elsewhere(step) => step.is_overdue(now),
            // The run in the slot looks ahead only now and then, so the step it waits behind is read again.
            Slot::Taken(work) => {
                work.step.is_overdue(now)
                    && (work.ahead.as_ref()).is_none_or(|seen| *seen == crate::rust::ahead(target))
            }
        }
    }

    /// The check that holds it, none where it is free or its holder does not say.
    fn check(&self) -> Option<CheckId> {
        match self {
            Slot::Taken(work) => work.check.clone(),
            Slot::Free | Slot::Elsewhere(_) => None,
        }
    }

    fn work(&mut self) -> Option<&mut Work> {
        match self {
            Slot::Taken(work) => Some(work),
            Slot::Free | Slot::Elsewhere(_) => None,
        }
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
        let mut times: Vec<Duration> = self.recent.get(check)?.iter().copied().collect();
        times.sort_unstable();
        times.get(times.len() / 2).copied()
    }

    /// The next number, which is the last place in the line for a slot.
    fn last_in_line(&mut self) -> u64 {
        if self.line.is_empty() {
            // Nobody looked at a slot another process held, so how long it holds it is counted from now.
            for slot in &mut self.slots {
                if matches!(slot, Slot::Elsewhere(_)) {
                    *slot = Slot::Free;
                }
            }
        }
        let place = self.next;
        self.next += 1;
        self.line.push_back(place);
        place
    }

    /// Takes the run of `key` and `serial` out, none when it is out already.
    fn take_out(&mut self, key: &Key, serial: u64) -> Option<AskedRun> {
        (self.asked.get(key)).filter(|asked| asked.serial == serial)?;
        self.asked.remove(key)
    }

    /// Whether somebody already hears of what the run that stood still for `error` waits behind: a run of this queue that stands still itself, or that a person just stopped.
    fn is_heard_ahead(&self, error: &RunError) -> bool {
        let RunFault::Waits { behind, .. } = &error.0 else {
            return false;
        };
        self.asked.values().any(|asked| {
            (asked.stuck.is_some() || asked.stop.stopped())
                && asked.slot().is_some_and(|slot| match behind {
                    Behind::Slots(_) => true,
                    Behind::Target(_) => matches!(
                        &self.slots[slot],
                        Slot::Taken(Work { word: Some(word), .. }) if word.holds()
                    ),
                })
        })
    }
}

/// How long a check runs whose usual time is `usual` before it counts as stuck.
fn usual_bound(usual: Duration) -> Duration {
    usual.saturating_mul(STUCK_FACTOR).max(STUCK_FLOOR)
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
        self.run
    }

    /// Why it stands still.
    #[must_use]
    pub fn why(&self) -> &RunError {
        &self.why
    }

    /// Whether this and `other`, from two looks, are one run that stands still for one reason.
    #[must_use]
    pub fn is_same(&self, other: &Standstill) -> bool {
        self.serial == other.serial && self.why.is_same_standstill(&other.why)
    }
}

/// What the checks share between their copies and the threads that run them.
struct Shared {
    repository: Repository,
    design: DesignCheck,
    limits: CheckLimits,
    pool: Pool,
    passes: Passes,
    runner: Arc<dyn Runner>,
    queue: Mutex<Queue>,
    freed: Condvar,
    pool_stop: Stop,
}

/// A job's checks: its pool of check checkouts and the processes running in them, the design check over the kinds in use, the runs in flight that a second ask joins, a memo of the newest commit's design run, and the passes of declared checks on commits' own trees, which every host of the clone reads. Each result goes to its hearer. Every check starts the same way, returns at once and is heard once. The pool has one other use, a command run in a slot ([`Checks::slot_output`]). Copies share one queue.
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
        let mut queue = self.checks.queue();
        queue.slots[self.slot] = Slot::Free;
        drop(queue);
        self.checks.shared.freed.notify_all();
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
        self.checks.run(&self.key, self.serial, ask);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut queue = self.checks.queue();
        queue.line.retain(|place| *place != self.serial);
        let asked = queue.take_out(&self.key, self.serial);
        drop(queue);
        self.checks.shared.freed.notify_all();
        drop(asked);
    }
}

/// Does `work` on a thread of its own; where none starts, drops it, so what it holds says what it did not do.
fn on_thread(work: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().spawn(work);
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
        let slots = limits.concurrency().get();
        let queue = Queue {
            slots: (0..slots).map(|_| Slot::Free).collect(),
            ..Queue::default()
        };
        Checks {
            shared: Arc::new(Shared {
                pool: Pool::of(repository),
                passes: Passes::of(repository),
                repository: repository.clone(),
                design,
                limits,
                runner,
                queue: Mutex::new(queue),
                freed: Condvar::new(),
                pool_stop: Stop::default(),
            }),
        }
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        (self.shared.queue.lock()).unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts `ask` for `asker` and returns at once: `hear` hears its result once. For the design check, the memo's run of that exact tree and commit answers it at once, narrowed to the ask's scope; any other ask hears on the thread that runs it, and an ask of a run already under way that nobody stopped joins it, a scoped ask of the design check included. A declared check that passed on a commit's own tree answers for a later commit, and takes no slot, while nothing it finds changed since but what the host keeps in the shared folder. Each result goes to its hearer, which gives it to what it is evidence for.
    pub fn start(&self, ask: &CheckAsk, asker: RunNumber, hear: Hear) {
        let unheard = CheckResult::none_for(ask, NoVerdict::Unheard, None);
        let hear = hear.bound(unheard);
        let key = Key::of(ask);
        let queue = self.queue();
        if matches!(ask.asked, Asked::Design { .. })
            && let Some((tree, commit, run)) = &queue.design
            && ask.on.before().is_none()
            && tree == ask.on.tree()
            && commit == ask.on.on()
        {
            let result = run.result(ask.scope(), Some(ask.on.digest()));
            drop(queue);
            hear.heard(result);
            return;
        }
        let waiter = Waiter::Hear(Box::new(hear), ask.clone());
        self.ask(queue, key, ask, Some(asker), waiter);
    }

    /// The run of the whole design check of `commit`'s own tree, for a reader of its findings: the memo's when it holds that commit's run, or else run, or joined while it runs, and waited for until the one run ends, by the prover's own bounds. It gives no verdict: a verdict reaches an asker only through its `Hear`.
    ///
    /// # Errors
    /// Git fails before the run, or the run gave no verdict.
    pub fn design_of(&self, commit: &ViewCommit) -> Result<DesignRun, RunError> {
        let held = (self.queue().design.as_ref())
            .filter(|(_, of, _)| of == commit)
            .map(|(_, _, run)| run.clone());
        if let Some(run) = held {
            return Ok(run);
        }
        let ask = CheckAsk {
            on: CheckOn::commit(&self.shared.repository, commit)?,
            asked: Asked::Design { scope: None },
        };
        let (tell, heard) = mpsc::channel();
        self.ask(
            self.queue(),
            Key::of(&ask),
            &ask,
            None,
            Waiter::Design(tell),
        );
        match heard.recv() {
            Ok(Ok(of)) => Ok(of),
            Ok(Err(why)) => Err(RunError(RunFault::NoVerdict(why))),
            Err(mpsc::RecvError) => Err(RunError(RunFault::NoVerdict(NoVerdict::Unheard))),
        }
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
        let stopped = (queue.asked.get(&key)).is_some_and(|asked| asked.stop.stopped());
        let stopped = stopped.then(|| queue.asked.remove(&key)).flatten();
        if let Some(asked) = queue.asked.get_mut(&key) {
            asked.waiting.push(waiter);
            if let Some(asker) = asker {
                asked.run.get_or_insert(asker);
                if !asked.serves.contains(&asker) {
                    asked.serves.push(asker);
                }
            }
            return;
        }
        let now = Instant::now();
        let stand = match ask.asked {
            Asked::Design { .. } => Stand::Running {
                slot: None,
                since: now,
            },
            Asked::Declared { .. } | Asked::Run { .. } => Stand::Queued {
                from: Disk::real(ask.on.dir()),
                slot: None,
            },
        };
        let serial = match ask.asked {
            Asked::Design { .. } => {
                queue.next += 1;
                queue.next - 1
            }
            Asked::Declared { .. } | Asked::Run { .. } => queue.last_in_line(),
        };
        let run = AskedRun {
            serial,
            run: asker,
            serves: asker.into_iter().collect(),
            waiting: vec![waiter],
            since: now,
            stand,
            stop: Stop::default(),
            ask: ask.clone(),
            stuck: None,
        };
        queue.asked.insert(key.clone(), run);
        drop(queue);
        if let Some(stopped) = stopped {
            self.shared.freed.notify_all();
            let checks = self.clone();
            on_thread(move || checks.tell_stopped(stopped));
        }
        let running = Running {
            checks: self.clone(),
            key,
            serial,
        };
        let ask = ask.clone();
        on_thread(move || running.run(&ask));
    }

    /// Runs the asked check `key` of `serial`, and tells each who waits.
    fn run(&self, key: &Key, serial: u64, ask: &CheckAsk) {
        let ran = match &ask.asked {
            Asked::Design { .. } => Ran::Design(self.run_design(&ask.on)),
            Asked::Declared { declared, .. } => Ran::Declared(
                (self.passed_before(key, serial, ask, declared)).unwrap_or_else(|| {
                    let result = self.run_declared(key, serial, ask, declared);
                    if result.outcome().passed() && ask.on.own() {
                        let on = (&key.tree, key.included);
                        // A pass that is not kept costs its next asker a run.
                        let _ = (self.shared.passes).add((declared, &key.target), on, &result);
                    }
                    result
                }),
            ),
            Asked::Run {
                stage,
                compile_only,
                target,
            } => Ran::Run(self.run_programs(key, serial, ask, stage, (*compile_only, target))),
        };
        self.ended(key, serial, &ran);
    }

    /// What `check`, asked as `key`, gave when it last passed on a commit's own tree under any host of the clone, as the answer to `ask`, whose place in the line it gives up: none where no such pass stands, where `ask` is of no such tree, the pool stops, or what a check finds of the two trees differs in more than the files the host keeps in the shared folder. The commits themselves are not compared.
    fn passed_before(
        &self,
        key: &Key,
        serial: u64,
        ask: &CheckAsk,
        check: &Declared,
    ) -> Option<CheckResult> {
        if !ask.on.own() || self.shared.pool_stop.stopped() {
            return None;
        }
        let repository = &self.shared.repository;
        let now = repository.at_tree(&key.tree).for_checks().ok()?;
        let is_same = |tree: &TreeId| -> Result<bool, fair_project::ProjectError> {
            now.is_same_beside_shared(&repository.at_tree(tree).for_checks()?)
        };
        let passed = (self.shared.passes.standing(check, &key.target).into_iter())
            .filter(|passed| passed.included == key.included)
            .find(|passed| is_same(&passed.tree).unwrap_or(false))?;
        self.queue().line.retain(|place| *place != serial);
        self.shared.freed.notify_all();
        Some(passed.result.on(ask.on.digest()))
    }

    /// The run of the design check of `on`, less what stood before its work where it says so.
    fn run_design(&self, on: &CheckOn) -> Result<DesignRun, RunError> {
        let of = |tree| (self.shared.design).run(&self.shared.repository, tree);
        let run = of(on.tree())?;
        let Some(before) = on.before() else {
            return Ok(run);
        };
        if run.result(None, None).outcome().passed() {
            return Ok(run);
        }
        let held = (self.queue().design.as_ref())
            .filter(|(tree, _, _)| tree == before)
            .map(|(_, _, run)| run.clone());
        let stood = match held {
            Some(stood) => stood,
            None => of(before)?,
        };
        Ok(run.since(stood))
    }

    /// Takes the run of `key` and `serial` out of the queue with what it gave, a commit's own design run memoized, and tells each who waited.
    fn ended(&self, key: &Key, serial: u64, ran: &Ran) {
        let mut queue = self.queue();
        let Some(asked) = queue.take_out(key, serial) else {
            return;
        };
        self.shared.freed.notify_all();
        if let Stand::Running { since, .. } = asked.stand
            && ran.passed()
        {
            let times = queue.recent.entry(key.check.clone()).or_default();
            times.push_back(since.elapsed());
            if times.len() > RECENT {
                times.pop_front();
            }
        }
        if let Ran::Design(Ok(run)) = ran
            && key.check == (KeyCheck::Design { own: true })
        {
            queue.design = Some((key.tree.clone(), key.on.clone(), run.clone()));
        }
        drop(queue);
        tell(asked, ran);
    }

    /// Waits until no run asked here has yet to stage its slot from the checkout at `dir`, so that checkout can go: each such run stages, or ends, as when it is stopped, and then what it still reads serves nobody.
    pub fn wait_unread(&self, dir: &Path) {
        let dir = Disk::real(dir);
        let mut queue = self.queue();
        while (queue.asked.values())
            .any(|asked| matches!(&asked.stand, Stand::Queued { from, .. } if *from == dir))
        {
            queue = (self
                .shared
                .freed
                .wait_timeout(queue, Duration::from_secs(1)))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        }
    }

    /// Takes a free slot for `check`, none for a command the job runs for itself, once `place` is the first in the line, waiting for one until `stop` or the pool stops.
    fn take_slot(
        &self,
        place: u64,
        check: Option<&CheckId>,
        stop: &Stop,
    ) -> Result<Taken<'_>, RunError> {
        let shared = &self.shared;
        let mut queue = self.queue();
        let taken = loop {
            if shared.pool_stop.stopped() || stop.stopped() {
                break Err(RunError(RunFault::Stopped));
            }
            if queue.line.front() == Some(&place) {
                match self.free_slot(&mut queue, check) {
                    Ok(None) => {}
                    Ok(Some(taken)) => break Ok(taken),
                    Err(error) => break Err(error),
                }
            }
            queue = (shared.freed.wait_timeout(queue, Duration::from_secs(1)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        };
        queue.line.retain(|waiting| *waiting != place);
        drop(queue);
        shared.freed.notify_all();
        taken
    }

    /// The first slot of `queue` that neither it nor another process holds, taken for `check`.
    fn free_slot(
        &self,
        queue: &mut Queue,
        check: Option<&CheckId>,
    ) -> Result<Option<Taken<'_>>, RunError> {
        for (slot, held) in queue.slots.iter_mut().enumerate() {
            if held.work().is_some() {
                continue;
            }
            let dir = self.shared.pool.slot(slot);
            if let Some(parent) = dir.parent() {
                Disk::make_dir(parent)?;
            }
            if let Some(lock) = FileLock::take(&dir.with_extension("lock"), Duration::ZERO)? {
                *held = Slot::Taken(Work {
                    check: check.cloned(),
                    step: Step::new(self.step_bound()),
                    ahead: None,
                    word: None,
                    processes: Vec::new(),
                });
                return Ok(Some(Taken {
                    checks: self,
                    slot,
                    _lock: lock,
                }));
            }
            if matches!(held, Slot::Free) {
                *held = Slot::Elsewhere(Step::new(self.step_bound()));
            }
        }
        Ok(None)
    }

    /// How long a step of a run may take: a program's bound, and what the step does beside it.
    fn step_bound(&self) -> Duration {
        self.shared.limits.timeout().saturating_add(STEP_SLACK)
    }

    /// Notes that the run in `slot` goes on to a step that may take `within`, and says so to those who wait for the shared target while it holds it.
    fn step(&self, slot: usize, within: Duration) {
        if let Some(work) = self.queue().slots[slot].work() {
            work.step = Step::new(within);
            work.ahead = None;
            if let Some(word) = &work.word {
                word.step(Some(within));
            }
        }
    }

    /// Takes the shared target for the build of `staged` in the slot of `taken`, noting there what it waits behind.
    fn take_target(
        &self,
        taken: &Taken<'_>,
        check: Option<CheckId>,
        (staged, worktree): (&crate::pool::Staged, &fair_project::Worktree),
        stop: &Stop,
    ) -> Result<Held, RunError> {
        let shared = &self.shared;
        let job = shared.repository.checkout();
        let within = self.step_bound();
        let seen = |ahead: Option<Ahead>| {
            if let Some(work) = self.queue().slots[taken.slot].work()
                && (work.ahead != ahead || ahead.is_none())
            {
                work.step = Step::new((ahead.as_ref()).map_or(within, |seen| seen.within(within)));
                work.ahead = ahead;
            }
        };
        let asks = Asks {
            job: job.dir(),
            check,
            within,
            stop,
            seen: &seen,
        };
        let dir = shared.pool.slot(taken.slot);
        let cap = shared.limits.target_cap();
        let held = crate::rust::take(shared.pool.target(), &dir, staged, worktree, cap, &asks)?;
        self.step(taken.slot, within);
        if let Some(work) = self.queue().slots[taken.slot].work() {
            work.word = Some(held.word().clone());
        }
        Ok(held)
    }

    /// The bounded run of `check` with `target` added to its command in `slot`; why it cannot run on the tree there, where it names a manifest the tree does not hold.
    fn run_of(
        &self,
        check: &Declared,
        target: &CheckTarget,
        slot: usize,
        stop: &Stop,
    ) -> Result<Run, String> {
        let limits = &self.shared.limits;
        let dir = self.shared.pool.slot(slot);
        let placed = Placed::of(check, &dir)?;
        let is_missing = |manifest: &&PathBuf| !Disk::is_file(&dir.join(manifest));
        if let Some(manifest) = placed.manifests.iter().find(is_missing) {
            return Err(format!(
                "the check names the manifest `{}`, which this tree does not hold",
                manifest.display()
            ));
        }
        let command = declared_command(
            check,
            placed,
            target.words(),
            limits.wrapper(),
            limits.env(),
            self.shared.pool.target(),
        );
        Ok(Run::new(command, limits.timeout()).stopped_by(stop))
    }

    /// Runs the declared check `declared` of `ask` in a free slot staged to its tree, holding the shared target for a cargo check.
    fn run_declared(
        &self,
        key: &Key,
        serial: u64,
        ask: &CheckAsk,
        declared: &Declared,
    ) -> CheckResult {
        let builds = declared.builds();
        let result = self.in_slot(key, serial, ask, builds, |dir, slot, stop, _held| {
            // Those behind it wait on for as long as it may take, however long it usually takes.
            self.step(slot, self.step_bound());
            if declared.doc_scan.is_some()
                && let Err(error) = clear_docs(self.shared.pool.target())
            {
                return CheckResult::none_for(ask, NoVerdict::Unrun, Some(error.words()));
            }
            let _relaxed = (declared.lint_relaxation == LintRelaxation::DeferDocs)
                .then(|| fair_layer::RelaxedDocLints::in_dir(dir));
            let run = match self.run_of(declared, &key.target, slot, stop) {
                Ok(run) => run,
                Err(why) => {
                    let of = (ask.call(), ask.on.digest());
                    return CheckResult::failed_printed(of, &why, BTreeMap::new())
                        .with_relaxed(ask.relaxed());
                }
            };
            match (self.shared.runner).wait(run) {
                Ok(end) if matches!(end.by(), By::Stop) && self.shared.pool_stop.stopped() => {
                    CheckResult::none_for(ask, self.stopped_why(), Some(stopped_words()))
                }
                Ok(end) => {
                    let result = CheckResult::ran(
                        ask.call(),
                        ask.on.digest(),
                        &end,
                        Some(dir),
                        &declared.args,
                    )
                    .at_limit(self.shared.limits.timeout())
                    .with_relaxed(ask.relaxed());
                    if result.outcome().passed()
                        && let Some(doc_scan) = &declared.doc_scan
                    {
                        match check_doc_html_brackets(
                            self.shared.pool.target(),
                            doc_scan,
                            dir,
                            ask,
                            result.is_relaxed(),
                        ) {
                            Ok(Some(failed)) => return failed,
                            Ok(None) => {}
                            Err(said) => {
                                return CheckResult::none_for(ask, NoVerdict::Unrun, Some(said));
                            }
                        }
                    }
                    result
                }
                Err(error) => CheckResult::none_for(
                    ask,
                    NoVerdict::Unrun,
                    Some(RunError::from(error).words()),
                ),
            }
        });
        defined(declared, result)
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
        let compile_only = run_opts.0;
        self.in_slot(key, serial, ask, true, |dir, slot, stop, mut held| {
            let shared = &self.shared;
            let none = |why, said: FindingWords| CheckResult::none_for(ask, why, Some(said));
            let mut kept: Vec<PathBuf> = Vec::new();
            let ran = shared.design.run_stage(
                &shared.repository,
                &ask.on,
                stage,
                (ask.call(), stop),
                |programs| {
                    let mut outputs = Vec::new();
                    for (number, program) in programs.iter().enumerate() {
                        let output = dir.with_extension(format!("run{number}"));
                        kept.push(output.clone());
                        self.step(slot, self.step_bound() + SEED_WAIT);
                        self.run_program(ask, dir, program, &output, run_opts, stop)?;
                        outputs.push((program.path().clone(), output));
                    }
                    // The judge builds in places of its own, so nobody waits for the shared target behind it.
                    drop(held.take());
                    self.step(slot, shared.limits.timeout().max(JUDGE_BOUND) + STEP_SLACK);
                    Ok(outputs)
                },
            );
            for file in &kept {
                let _ = Disk::remove_file(file);
            }
            if stop.stopped() {
                return none(self.stopped_why(), stopped_words());
            }
            ran.map_or_else(
                |error| none(NoVerdict::Unrun, error.words()),
                |result| result.with_relaxed(compile_only),
            )
        })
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
        let (compile_only, target) = run_opts;
        let shared = &self.shared;
        let none = |error: RunError| {
            Box::new(CheckResult::none_for(
                ask,
                NoVerdict::Unrun,
                Some(error.words()),
            ))
        };
        if program.is_host() {
            use std::fmt::Write as _;
            let mut meta = format!(
                "dir={}\ntarget_dir={}\n",
                dir.display(),
                shared.pool.target().display()
            );
            if compile_only {
                meta.push_str("compile_only=1\n");
            }
            for word in target.words() {
                let clean: String = word.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                let trimmed = clean.trim();
                if !trimmed.is_empty() {
                    let _ = writeln!(meta, "target={trimmed}");
                }
            }
            let mut cursor = std::io::Cursor::new(meta.into_bytes());
            fair_os::WholeFile::copy_whole(output, &mut cursor)
                .map_err(|error| none(RunError::from(error)))?;
            return Ok(());
        }
        let limits = &shared.limits;
        if let Some(exe) = program.file_to_run(dir) {
            let _ = Disk::ensure_executable(&exe);
        }
        let _seeded_lock = seed_cargo_lock(dir, program);
        let mut command = program.build_command(dir, output, limits.wrapper());
        command.envs(limits.env().iter().map(|(k, v)| (k, v)));
        crate::rust::build_in(&mut command, shared.pool.target());
        if target.is_empty() {
            command.env_remove("FAIR_CHECK_TARGETS");
        } else {
            let joined = target
                .words()
                .iter()
                .map(|w| w.replace(['\r', '\n'], ""))
                .collect::<Vec<_>>()
                .join(" ");
            command.env("FAIR_CHECK_TARGETS", joined);
        }
        let run = Run::new(command, limits.timeout()).stopped_by(stop);
        let end = (shared.runner.wait(run)).map_err(|error| none(RunError::from(error)))?;
        let wrote = Disk::facts(output).is_ok_and(|at| at.is_some_and(|at| !at.is_empty()));
        if wrote && end.by().verdict().passed() {
            Ok(())
        } else {
            Err(Box::new(
                CheckResult::unran(ask.call(), ask.on.digest(), &end)
                    .at_limit(limits.timeout())
                    .with_relaxed(compile_only),
            ))
        }
    }

    /// Runs `then` in a free slot staged to the tree of `ask`, for a declared check as `Snapshot::for_checks` gives it, with the slot's directory, its number, this run's stop, and the shared target when `builds`; the result `then` gives, or that the check was stopped or its slot did not set up.
    fn in_slot(
        &self,
        key: &Key,
        serial: u64,
        ask: &CheckAsk,
        builds: bool,
        then: impl FnOnce(&Path, usize, &Stop, Option<Held>) -> CheckResult,
    ) -> CheckResult {
        let none = |why, said: FindingWords| CheckResult::none_for(ask, why, Some(said));
        let unrun = || {
            none(
                self.stopped_why(),
                fair_base::said!("the check was stopped before it ran"),
            )
        };
        let run_stop = (self.queue().asked.get(key))
            .filter(|asked| asked.serial == serial)
            .map(|asked| asked.stop.clone());
        let Some(run_stop) = run_stop else {
            return unrun();
        };
        let check = key.id();
        let taken = match self.take_slot(serial, Some(&check), &run_stop) {
            Ok(taken) => taken,
            Err(RunError(RunFault::Stopped)) => return unrun(),
            Err(error) => return none(NoVerdict::Unrun, error.words()),
        };
        if let Some(asked) = self.queue().asked.get_mut(key)
            && asked.serial == serial
            && let Stand::Queued { slot, .. } = &mut asked.stand
        {
            *slot = Some(taken.slot);
        }
        let shared = &self.shared;
        let dir = shared.pool.slot(taken.slot);
        let set_up = || {
            let worktree = shared.repository.worktree(ask.on.dir())?;
            let job = shared.repository.checkout();
            let whole = shared.repository.at_tree(ask.on.tree());
            let found = match &ask.asked {
                Asked::Declared { .. } => whole.for_checks()?,
                Asked::Design { .. } | Asked::Run { .. } => whole,
            };
            let staged = shared.pool.stage(
                &dir,
                &worktree,
                (&job, ask.on.ephemeral()),
                &found,
                ask.on.head(),
            )?;
            builds
                .then(|| self.take_target(&taken, Some(check), (&staged, &worktree), &run_stop))
                .transpose()
        };
        let held = match set_up() {
            Ok(held) => held,
            Err(RunError(RunFault::Stopped)) => return unrun(),
            Err(error) => {
                let said = CitedText::<fair_lang::FindingCites>::from(
                    "could not set up the check's checkout: ",
                )
                .then(&error);
                return none(NoVerdict::Unrun, fair_base::said!(&said));
            }
        };
        if let Some(asked) = self.queue().asked.get_mut(key)
            && asked.serial == serial
        {
            asked.stand = Stand::Running {
                slot: Some(taken.slot),
                since: Instant::now(),
            };
        }
        shared.freed.notify_all();
        let result = then(&dir, taken.slot, &run_stop, held);
        drop(taken);
        result
    }

    /// Why a stopped run gave no verdict: the pool stops, or a person stopped the run.
    fn stopped_why(&self) -> NoVerdict {
        if self.shared.pool_stop.stopped() {
            NoVerdict::PoolStopped
        } else {
            NoVerdict::Stopped
        }
    }

    /// Every run not yet heard, as a status shows it.
    #[must_use]
    pub fn running(&self, now: Instant) -> Vec<CheckStatus> {
        let queue = self.queue();
        (queue.asked.iter())
            .map(|(key, asked)| Self::status(&queue, key, asked, now))
            .collect()
    }

    /// The status of the in-flight run serving `run`, if it has not yet ended.
    #[must_use]
    pub fn status_of(&self, run: RunNumber, now: Instant) -> Option<CheckStatus> {
        let queue = self.queue();
        (queue.asked.iter())
            .find(|(_, asked)| asked.serves.contains(&run))
            .map(|(key, asked)| Self::status(&queue, key, asked, now))
    }

    /// The status of the asked run `key`.
    fn status(queue: &Queue, key: &Key, asked: &AskedRun, now: Instant) -> CheckStatus {
        let state = match &asked.stand {
            Stand::Queued { .. } => CheckState::Queued {
                waiting: now.saturating_duration_since(asked.since),
            },
            Stand::Running { slot, since } => CheckState::Running {
                running: now.saturating_duration_since(*since),
                usual: queue.usual(&key.check),
                processes: if slot.is_some() {
                    asked.stop.running()
                } else {
                    Vec::new()
                },
            },
        };
        CheckStatus {
            run: asked.run,
            check: key.id(),
            serves: asked.serves.clone(),
            state,
        }
    }

    /// Each run that keeps those who wait on it waiting while nothing gets on, and why, as of a look at `now`: a declared check far past its usual time, a run whose step takes longer than it may, and a run that waits behind what takes longer than it may. A run that waits behind others that still have their time is none of them, nor is one that waits behind another run found here, or behind one a person just stopped, since whoever hears of that one can set both going.
    #[must_use]
    pub fn stuck(&self, now: Instant) -> Vec<Standstill> {
        let running: Vec<(usize, Stop)> = (self.queue().asked.values())
            .filter_map(|asked| match asked.stand {
                Stand::Running { slot, .. } => Some((slot?, asked.stop.clone())),
                Stand::Queued { .. } => None,
            })
            .collect();
        // Processes are read off the queue's lock, which each wait for a slot takes.
        let running: Vec<_> = (running.into_iter())
            .map(|(slot, stop)| (slot, stop.running()))
            .collect();
        let mut queue = self.queue();
        for (slot, processes) in running {
            if let Some(work) = queue.slots[slot].work()
                && processes != work.processes
            {
                work.processes = processes;
                work.step.since = now;
                if let Some(word) = &work.word {
                    word.step(None);
                }
            }
        }
        let mut found: BTreeMap<u64, RunError> = (queue.asked.iter())
            .filter(|(_, asked)| !asked.stop.stopped())
            .filter_map(|(key, asked)| {
                Some((asked.serial, self.standing(&queue, key, asked, now)?))
            })
            .collect();
        for asked in queue.asked.values_mut() {
            asked.stuck = found.remove(&asked.serial);
        }
        (queue.asked.values())
            .filter_map(|asked| {
                let why = asked.stuck.clone()?;
                (!queue.is_heard_ahead(&why)).then_some(Standstill {
                    serial: asked.serial,
                    run: asked.run?,
                    why,
                })
            })
            .collect()
    }

    /// Why the run `asked` of `key` stands still at `now`, none while it, or what it waits behind, gets on.
    fn standing(
        &self,
        queue: &Queue,
        key: &Key,
        asked: &AskedRun,
        now: Instant,
    ) -> Option<RunError> {
        let asked_secs = now.saturating_duration_since(asked.since).as_secs();
        let target = self.shared.pool.target();
        let waits = |behind| {
            RunError(RunFault::Waits {
                check: key.id(),
                asked_secs,
                behind,
            })
        };
        let overdue = |within: Duration| {
            RunError(RunFault::Overdue {
                check: key.id(),
                asked_secs,
                within_secs: within.as_secs(),
            })
        };
        let slot = match asked.stand {
            Stand::Queued { slot: None, .. } => {
                let stand = queue.slots.iter().all(|slot| slot.is_overdue(now, target));
                let held = || queue.slots.iter().map(Slot::check).collect();
                return stand.then(|| waits(Behind::Slots(held())));
            }
            Stand::Running { slot: None, since } => {
                let within = self.step_bound();
                return (Step { since, within }.is_overdue(now)).then(|| overdue(within));
            }
            Stand::Running {
                slot: Some(slot),
                since,
            } => {
                if let KeyCheck::Declared(declared) = &key.check
                    && let Some(usual) = queue.usual(&key.check)
                    && let running = now.saturating_duration_since(since)
                    && running >= usual_bound(usual)
                    && running < self.step_bound()
                {
                    return Some(RunError(RunFault::Stuck {
                        check: declared.name.clone(),
                        running_secs: running.as_secs(),
                        usual_secs: usual.as_secs(),
                    }));
                }
                slot
            }
            Stand::Queued {
                slot: Some(slot), ..
            } => slot,
        };
        match &queue.slots[slot] {
            held @ Slot::Taken(work) if held.is_overdue(now, target) => {
                Some(match work.ahead.clone() {
                    Some(ahead) => waits(Behind::Target(Box::new(ahead))),
                    None => overdue(work.step.within),
                })
            }
            Slot::Taken(_) | Slot::Free | Slot::Elsewhere(_) => None,
        }
    }

    /// Why what `run` numbers stood still at the last look of [`Checks::stuck`], for a caller that waits on it no longer. None for a declared check that runs far past its usual time, which still ends at its bound.
    #[must_use]
    pub fn stands(&self, run: RunNumber) -> Option<RunError> {
        let queue = self.queue();
        (queue.asked.values())
            .filter(|asked| asked.serves.contains(&run))
            .filter_map(|asked| asked.stuck.clone())
            .find(|error| !matches!(error.0, RunFault::Stuck { .. }))
            .map(|error| {
                RunError(RunFault::GoesOn(Box::new(fair_base::SaidFailure::of(
                    &error,
                ))))
            })
    }

    /// Stops the run that a look of [`Checks::stuck`] found to stand still, wherever it stands by now, without closing the pool. Whoever waits on it hears its end, by the check itself or, where it does not end within `STOP_WAIT`, by the queue. Returns whether it was still under way.
    #[must_use]
    pub fn stop(&self, found: &Standstill) -> bool {
        let stopped = {
            let queue = self.queue();
            (queue.asked.iter())
                .find(|(_, asked)| asked.serial == found.serial)
                .map(|(key, asked)| {
                    asked.stop.stop();
                    (key.clone(), asked.serial)
                })
        };
        let Some((key, serial)) = stopped else {
            return false;
        };
        self.shared.freed.notify_all();
        let checks = self.clone();
        thread::spawn(move || checks.end_stopped(&key, serial));
        true
    }

    /// Waits for the stopped run of `key` and `serial` to end by itself, and ends it for those who wait on it when it does not.
    fn end_stopped(&self, key: &Key, serial: u64) {
        let step = Step::new(STOP_WAIT);
        let mut queue = self.queue();
        while !step.is_overdue(Instant::now())
            && (queue.asked.get(key)).is_some_and(|asked| asked.serial == serial)
        {
            queue = (self.shared.freed.wait_timeout(queue, STOP_WAIT))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let left = queue.take_out(key, serial);
        drop(queue);
        self.shared.freed.notify_all();
        if let Some(asked) = left {
            self.tell_stopped(asked);
        }
    }

    /// Tells each who waited on `asked` that it was stopped, where it did not end by itself.
    fn tell_stopped(&self, asked: AskedRun) {
        let none = || CheckResult::none_for(&asked.ask, self.stopped_why(), Some(stopped_words()));
        let ran = match &asked.ask.asked {
            Asked::Design { .. } => Ran::Design(Err(RunError(RunFault::Stopped))),
            Asked::Declared { declared, .. } => Ran::Declared(defined(declared, none())),
            Asked::Run { .. } => Ran::Run(none()),
        };
        tell(asked, &ran);
    }

    /// Stops every declared run and the pool, and waits until no slot is busy; a design check's run ends by itself.
    pub fn stop_all(&self) {
        self.shared.pool_stop.stop();
        let stops: Vec<Stop> = (self.queue().asked.values())
            .map(|asked| asked.stop.clone())
            .collect();
        for stop in stops {
            stop.stop();
        }
        let mut queue = self.queue();
        while (queue.slots.iter()).any(|slot| matches!(slot, Slot::Taken(_))) {
            queue = (self.shared.freed.wait(queue)).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Stops every run as [`Checks::stop_all`] does, and removes the pool's checkouts, which a finished job leaves no use for.
    ///
    /// # Errors
    /// The pool's folder cannot be removed.
    pub fn end(&self) -> Result<(), RunError> {
        self.stop_all();
        self.shared.pool.remove()
    }

    /// Removes the check pool's checkouts for `repository`, leaving the shared build target intact.
    ///
    /// # Errors
    /// The pool's folder cannot be removed.
    pub fn remove_pool(repository: &Repository) -> Result<(), RunError> {
        Pool::of(repository).remove()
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
        let shared = &self.shared;
        let stop = &shared.pool_stop;
        let place = self.queue().last_in_line();
        let taken = self.take_slot(place, None, stop)?;
        let dir = shared.pool.slot(taken.slot);
        let output = dir.with_extension("output");
        let ran = (|| {
            let worktree = shared.repository.checkout();
            let snapshot = shared.repository.at(commit)?;
            let staged = shared
                .pool
                .stage(&dir, &worktree, (&worktree, &[]), &snapshot, commit)?;
            let _held = self.take_target(&taken, None, (&staged, &worktree), stop)?;
            self.step(taken.slot, self.step_bound());
            let mut command = command(&dir, &output);
            command.current_dir(&dir);
            command.envs(shared.limits.env().iter().map(|(k, v)| (k, v)));
            crate::rust::build_in(&mut command, shared.pool.target());
            let run = Run::new(command, shared.limits.timeout()).stopped_by(stop);
            let end = shared.runner.wait(run)?;
            match end.by() {
                By::Bound { .. } => return Err(RunError(RunFault::SlotTimedOut)),
                By::Stop => return Err(RunError(RunFault::Stopped)),
                By::Exit(_) | By::Line(_) => {}
            }
            let wrote = Disk::facts(&output).is_ok_and(|at| at.is_some_and(|at| !at.is_empty()));
            if !wrote || !end.succeeded() {
                return Ok(SlotOutput::Nothing(end.printed().clone()));
            }
            let file = FileStream::open(&output).map_err(crate::error::io(&output))?;
            Ok(SlotOutput::Wrote(shared.repository.put_file(file)?))
        })();
        let _ = Disk::remove_file(&output);
        drop(taken);
        ran
    }
}

/// Appends `extra` to the last configured `key` value in `env`, or returns `extra` alone when unset or empty.
fn append_env_flag(env: &[(String, String)], key: &str, extra: &str) -> String {
    match env.iter().rfind(|(k, _)| k == key) {
        Some((_, v)) if !v.trim().is_empty() => format!("{v} {extra}"),
        _ => extra.to_owned(),
    }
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
        let mut placed = Placed {
            args: check.args.clone(),
            dir: slot_dir.to_path_buf(),
            manifests: Vec::new(),
        };
        if check.program != "cargo" {
            return Ok(placed);
        }
        placed.args.clear();
        let mut iter = check.args.iter();
        while let Some(arg) = iter.next() {
            // What follows `--` is the tool's, not cargo's.
            if arg == "--" {
                placed.args.push(arg.clone());
                placed.args.extend(iter.by_ref().cloned());
                break;
            }
            let named = if arg == "--manifest-path" {
                iter.next().map(String::as_str)
            } else {
                arg.strip_prefix("--manifest-path=")
            };
            let Some(named) = named else {
                placed.args.push(arg.clone());
                continue;
            };
            // Cargo itself refuses a manifest of another name.
            if Path::new(named).file_name() != Some(OsStr::new("Cargo.toml")) {
                placed.args.push(format!("--manifest-path={named}"));
                continue;
            }
            let manifest = below_top(Path::new(named)).ok_or_else(|| {
                format!(
                    "the check names the manifest `{named}`, which lies outside the tree it judges"
                )
            })?;
            if let Some(parent) = manifest.parent() {
                placed.dir = slot_dir.join(parent);
            }
            placed.manifests.push(manifest);
        }
        Ok(placed)
    }
}

/// `path`, a file under a folder, with its `.` and `..` steps worked out; none where it leads out of the folder.
fn below_top(path: &Path) -> Option<PathBuf> {
    use std::path::Component;

    let mut plain = PathBuf::new();
    for step in path.components() {
        match step {
            Component::Normal(step) => plain.push(step),
            Component::CurDir => {}
            Component::ParentDir => {
                if !plain.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(plain)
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
    let Placed { args, dir, .. } = placed;
    let mut line: Vec<String> = wrapper.to_vec();
    line.push(check.program.clone());
    let program_args_start = line.len();
    if let Some(dash) = args.iter().position(|arg| arg == "--") {
        line.extend(args[..dash].iter().cloned());
        line.extend(target_words.iter().cloned());
        line.extend(args[dash..].iter().cloned());
    } else {
        line.extend(args.iter().cloned());
        line.extend(target_words.iter().cloned());
    }
    let mut extra_rustflags: Option<String> = None;
    match check.lint_relaxation {
        LintRelaxation::None => {}
        LintRelaxation::CapAll => {
            extra_rustflags = Some("--cap-lints=allow".to_owned());
        }
        LintRelaxation::DeferDocs => {
            if check.is_cargo_clippy() {
                if !line[program_args_start..].iter().any(|arg| arg == "--") {
                    line.push("--".to_owned());
                }
                for lint in fair_layer::DEFERRED_DOC_LINTS {
                    line.push("-A".to_owned());
                    line.push((*lint).to_owned());
                }
            } else if check.can_defer_docs() {
                extra_rustflags = Some(crate::rust::deferred_doc_rustflags());
            }
        }
    }
    let mut words = line.into_iter();
    let mut command = Command::new(words.next().unwrap_or_default());
    command.args(words).current_dir(dir);
    command.envs(env.iter().map(|(k, v)| (k, v)));
    if check.builds() {
        crate::rust::build_in(&mut command, target_dir);
    }
    if let Some(extra) = &extra_rustflags {
        command.env("RUSTFLAGS", append_env_flag(env, "RUSTFLAGS", extra));
    }
    if let Some(extra) = &check.rustdocflags {
        command.env("RUSTDOCFLAGS", append_env_flag(env, "RUSTDOCFLAGS", extra));
    }
    command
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
        let _ = Disk::remove_file(&self.path);
    }
}

/// Seeds a standalone Cargo manifest directory (such as `<verify>/adapters/rust/`) with a
/// `Cargo.lock` atomically copied from a workspace in `dir` when the manifest has no lockfile
/// of its own, returning an RAII guard that removes the file when dropped.
pub(crate) fn seed_cargo_lock(
    dir: &Path,
    program: &fair_layer::StageProgram,
) -> Option<SeededLock> {
    use fair_os::WholeFile as _;

    static SEED_SEQ: AtomicU64 = AtomicU64::new(0);

    let manifest = program.cargo_manifest(dir)?;
    let parent = manifest.parent()?;
    let dest = parent.join("Cargo.lock");
    let canonical_dest = Disk::real(parent).join("Cargo.lock");
    let lock_key = Digest::of(canonical_dest.display().to_string().as_bytes());
    let lock_dir = Places::user_temp_dir("fair-cargo-locks").ok()?;
    let lock_path = lock_dir.join(format!("{lock_key}.lock"));
    let lock = FileLock::take(&lock_path, SEED_WAIT).ok().flatten()?;
    if Disk::exists(&dest) {
        return None;
    }
    let source = find_workspace_cargo_lock(dir)?;
    let mut from = FileStream::open(&source).ok()?;
    let seq = SEED_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".Cargo.lock.fair-{}-{seq}.tmp", std::process::id()));
    if tmp.as_path().copy_whole(&mut from).is_err() {
        let _ = Disk::remove_file(&tmp);
        return None;
    }
    if Disk::rename(&tmp, &dest).is_err() {
        let _ = Disk::remove_file(&tmp);
        return None;
    }
    Some(SeededLock {
        path: dest,
        _lock: lock,
    })
}

/// Finds a workspace `Cargo.lock` in `dir`, preferring the root lockfile and otherwise picking
/// the largest `Cargo.lock` within two directory levels under `dir`.
pub(crate) fn find_workspace_cargo_lock(dir: &Path) -> Option<PathBuf> {
    let root = dir.join("Cargo.lock");
    if Disk::is_file(&root) {
        return Some(root);
    }
    let mut best: Option<(u64, PathBuf)> = None;
    let mut consider = |candidate: PathBuf| {
        if let Ok(Some(facts)) = Disk::facts(&candidate)
            && Disk::is_file(&candidate)
            && best.as_ref().is_none_or(|(len, _)| facts.len() > *len)
        {
            best = Some((facts.len(), candidate));
        }
    };
    for entry in Disk::list(dir).ok().flatten().unwrap_or_default() {
        let name = entry.name();
        if name == ".git" || name == "target" || !Disk::is_folder(entry.path()) {
            continue;
        }
        consider(entry.path().join("Cargo.lock"));
        for child in Disk::list(entry.path()).ok().flatten().unwrap_or_default() {
            if Disk::is_folder(child.path()) {
                consider(child.path().join("Cargo.lock"));
            }
        }
    }
    best.map(|(_, path)| path)
}

/// Raw lossy UTF-8 text of a rendered rustdoc HTML file.
struct HtmlText(String);

impl Format for HtmlText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Self, Self::Fault> {
        Ok(HtmlText(raw.lossy().into_owned()))
    }
}

/// Unresolved intra-doc links (`[<code>...</code>]`) that one rustdoc HTML file shows from one source file.
#[derive(Debug, PartialEq, Eq)]
struct UnresolvedDocLinks {
    tokens: Vec<String>,
    /// The source page of the nearest item above the links. `None` when the page links no source.
    source_href: Option<String>,
}

impl UnresolvedDocLinks {
    /// The unresolved links of a page, by the source file each is written in.
    fn scan(html: &str, local_crates: &[String]) -> Vec<Self> {
        if !html.contains("[<code>") {
            return Vec::new();
        }
        let page_local = href_is_local(extract_rustdoc_source_href(html).as_deref(), local_crates);
        // Skip inlined foreign cross-crate re-export pages whose source lives outside this deliverable's crates.
        if page_local == Some(false) {
            return Vec::new();
        }
        find_unresolved_tokens(html, local_crates, page_local == Some(true))
    }

    /// Adds `token` to the links of `source_href` in `found`, once.
    fn add(found: &mut Vec<Self>, source_href: Option<String>, token: String) {
        match found.iter_mut().find(|of| of.source_href == source_href) {
            Some(of) if of.tokens.contains(&token) => {}
            Some(of) => of.tokens.push(token),
            None => found.push(UnresolvedDocLinks {
                tokens: vec![token],
                source_href,
            }),
        }
    }
}

/// Finds the start of the next `<{tag}>` / `<{tag} ...>` opening tag in `html`.
fn find_open_tag(html: &str, tag: &str) -> Option<usize> {
    let needle = format!("<{tag}");
    let mut offset = 0;
    while let Some(rel) = html[offset..].find(&needle) {
        let pos = offset + rel;
        let next = html.as_bytes().get(pos + needle.len()).copied();
        if matches!(next, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')) {
            return Some(pos);
        }
        offset = pos + needle.len();
    }
    None
}

/// Returns the byte offset immediately after the balanced `</{tag}>` closing `html[after_open..]`.
fn skip_balanced_element(html: &str, after_open: usize, tag: &str) -> usize {
    let close_needle = format!("</{tag}>");
    let mut depth = 1usize;
    let mut pos = after_open;
    while pos < html.len() {
        let tail = &html[pos..];
        let next_open = find_open_tag(tail, tag);
        let next_close = tail.find(&close_needle);
        match (next_open, next_close) {
            (Some(o_idx), Some(c_idx)) if o_idx < c_idx => {
                let Some(gt) = tail[o_idx..].find('>') else {
                    break;
                };
                if !tail[o_idx..o_idx + gt].trim_end().ends_with('/') {
                    depth += 1;
                }
                pos += o_idx + gt + 1;
            }
            (_, Some(c_idx)) => {
                depth -= 1;
                pos += c_idx + close_needle.len();
                if depth == 0 {
                    return pos;
                }
            }
            _ => break,
        }
    }
    html.len()
}

/// Whether a rustdoc source `href` names one of `local_crates`, or `None` when `href` carries no
/// `src/<crate>/` segment.
fn href_is_local(href: Option<&str>, local_crates: &[String]) -> Option<bool> {
    let crate_name = href.and_then(source_crate_of_href)?;
    Some(local_crates.iter().any(|local| local == crate_name))
}

/// Walks opening tags starting with `open_prefix`, returning the first `Some` mapped from a tag's
/// attribute slice.
fn find_tag_attrs<'a, T>(
    html: &'a str,
    open_prefix: &str,
    mut f: impl FnMut(&'a str) -> Option<T>,
) -> Option<T> {
    let mut rest = html;
    while let Some(open) = rest.find(open_prefix) {
        let after = &rest[open + open_prefix.len()..];
        let close = after.find('>')?;
        if let Some(found) = f(&after[..close]) {
            return Some(found);
        }
        rest = &after[close + 1..];
    }
    None
}

/// Whether `summary`'s rustdoc source link belongs outside `local_crates` (treating a missing
/// source link as foreign only when the page itself emits local source links, so
/// `#![doc(html_no_source)]` pages do not skip local impls).
fn summary_is_foreign_source(
    summary: &str,
    local_crates: &[String],
    page_has_local_source: bool,
) -> bool {
    href_is_local(
        extract_rustdoc_source_href(summary).as_deref(),
        local_crates,
    )
    .map_or(page_has_local_source, |is_local| !is_local)
}

/// Whether `summary` contains a `<section ...>` for an impl block, trait-impl item, or method
/// (covering foreign blanket impls, inherited foreign trait methods, and `Deref` target methods).
fn summary_is_impl_or_method(summary: &str) -> bool {
    find_tag_attrs(summary, "<section ", |attrs| {
        (has_html_class(attrs, "trait-impl")
            || has_html_class(attrs, "impl")
            || has_html_class(attrs, "method"))
        .then_some(())
    })
    .is_some()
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
        if self.done {
            return None;
        }
        if let Some(idx) = self.next
            && idx >= pos
        {
            return Some(idx);
        }
        if let Some(rel) = find(&html[pos..]) {
            let abs = pos + rel;
            self.next = Some(abs);
            Some(abs)
        } else {
            self.next = None;
            self.done = true;
            None
        }
    }
}

/// Next token or skipped block encountered while scanning rustdoc HTML.
#[derive(Clone, Copy)]
enum HtmlStep {
    Bracket,
    Pre,
    InheritedDoc,
    ItemTable,
    Details,
}

/// Scans rustdoc HTML outside `<pre>...</pre>` blocks, copied trait-definition summaries
/// (`<div class='docblock'>`), a module's table of its items, whose words each item's own page
/// holds, and foreign impl/trait-impl/Deref-method toggles for literal
/// `[<code>...</code>]` spans (requiring the closing `]` immediately after `</code>` so
/// mathematical intervals such as `[<code>begin</code>, <code>end</code>)` do not false-positive).
fn find_unresolved_tokens(
    html: &str,
    local_crates: &[String],
    page_has_local_source: bool,
) -> Vec<UnresolvedDocLinks> {
    const INHERITED_DOC: &str = "<div class='docblock'>";
    const ITEM_TABLE: &str = "<dl class=\"item-table\">";
    let mut found = Vec::new();
    let (mut bracket, mut pre, mut inherited, mut table, mut details) = (
        Needle::default(),
        Needle::default(),
        Needle::default(),
        Needle::default(),
        Needle::default(),
    );
    let mut pos = 0usize;
    while let Some(b_idx) = bracket.at(html, pos, |s| s.find("[<code>")) {
        let (idx, step) = [
            Some((b_idx, HtmlStep::Bracket)),
            pre.at(html, pos, |s| find_open_tag(s, "pre"))
                .map(|i| (i, HtmlStep::Pre)),
            inherited
                .at(html, pos, |s| s.find(INHERITED_DOC))
                .map(|i| (i, HtmlStep::InheritedDoc)),
            table
                .at(html, pos, |s| s.find(ITEM_TABLE))
                .map(|i| (i, HtmlStep::ItemTable)),
            details
                .at(html, pos, |s| find_open_tag(s, "details"))
                .map(|i| (i, HtmlStep::Details)),
        ]
        .into_iter()
        .flatten()
        .min_by_key(|&(i, _)| i)
        .unwrap_or((b_idx, HtmlStep::Bracket));
        match step {
            HtmlStep::Pre => {
                let after_pre = idx + 4;
                if let Some(close) = html[after_pre..].find("</pre>") {
                    pos = after_pre + close + "</pre>".len();
                } else {
                    break;
                }
            }
            HtmlStep::InheritedDoc => {
                pos = skip_balanced_element(html, idx + INHERITED_DOC.len(), "div");
            }
            HtmlStep::ItemTable => {
                pos = skip_balanced_element(html, idx + ITEM_TABLE.len(), "dl");
            }
            HtmlStep::Details => {
                let Some(gt) = html[idx..].find('>') else {
                    break;
                };
                let after_gt = idx + gt + 1;
                if let Some(after_summary) = html[after_gt..].strip_prefix("<summary>")
                    && let Some(end_summary) = after_summary.find("</summary>")
                    && summary_is_impl_or_method(&after_summary[..end_summary])
                    && summary_is_foreign_source(
                        &after_summary[..end_summary],
                        local_crates,
                        page_has_local_source,
                    )
                {
                    pos = skip_balanced_element(html, after_gt, "details");
                } else {
                    pos = after_gt;
                }
            }
            HtmlStep::Bracket => {
                let after_open = idx + "[<code>".len();
                let Some(end) = html[after_open..].find("</code>") else {
                    break;
                };
                let after_close = after_open + end + "</code>".len();
                if html[after_close..].starts_with(']') {
                    let cleaned = strip_html_tags(&html[after_open..after_open + end]);
                    let token = if cleaned.is_empty() {
                        "<empty>".to_owned()
                    } else {
                        cleaned
                    };
                    let source_href = last_local_source_page(&html[..idx], local_crates);
                    UnresolvedDocLinks::add(&mut found, source_href, token);
                    pos = after_close + 1;
                } else {
                    pos = after_close;
                }
            }
        }
    }
    found
}

/// Reads the double-quoted value of HTML attribute `name` within a tag's attribute slice.
fn html_attr_value<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let mut offset = 0;
    while let Some(rel) = attrs[offset..].find(&needle) {
        let pos = offset + rel;
        let boundary_ok = pos == 0 || attrs.as_bytes()[pos - 1].is_ascii_whitespace();
        let value_start = pos + needle.len();
        if boundary_ok && let Some(end_q) = attrs[value_start..].find('"') {
            return Some(&attrs[value_start..value_start + end_q]);
        }
        offset = value_start;
    }
    None
}

/// Whether the tag's `class="..."` attribute contains `expected` as a whitespace-delimited token.
fn has_html_class(attrs: &str, expected: &str) -> bool {
    html_attr_value(attrs, "class")
        .is_some_and(|classes| classes.split_ascii_whitespace().any(|tok| tok == expected))
}

/// Extracts the `href` attribute from the first rustdoc `<a ... class="... src ..." ...>` source link.
fn extract_rustdoc_source_href(html: &str) -> Option<String> {
    find_tag_attrs(html, "<a ", |attrs| {
        has_html_class(attrs, "src")
            .then(|| html_attr_value(attrs, "href"))
            .flatten()
            .map(str::to_owned)
    })
}

/// The page of the last rustdoc source link to one of `local_crates` in `html`. Rustdoc writes an
/// item's link right above its docs. A field or a variant has no link, so its type's is the last.
fn last_local_source_page(html: &str, local_crates: &[String]) -> Option<String> {
    let mut above = html;
    while let Some(open) = above.rfind("<a ") {
        let link = extract_rustdoc_source_href(&above[open..]);
        if href_is_local(link.as_deref(), local_crates) == Some(true) {
            return link.map(|href| href.split('#').next().unwrap_or_default().to_owned());
        }
        above = &above[..open];
    }
    None
}

/// Extracts the rustdoc source crate directory name from a `src/<crate>/...` link `href`.
fn source_crate_of_href(href: &str) -> Option<&str> {
    let no_frag = href.split('#').next().unwrap_or(href);
    let mut offset = 0;
    while let Some(rel) = no_frag[offset..].find("src/") {
        let pos = offset + rel;
        let at_segment = pos == 0 || no_frag.as_bytes()[pos - 1] == b'/';
        if at_segment {
            let tail = &no_frag[pos + "src/".len()..];
            if let Some((crate_name, _)) = tail.split_once('/')
                && !crate_name.is_empty()
            {
                return Some(crate_name);
            }
        }
        offset = pos + "src/".len();
    }
    None
}

/// Removes HTML tags and collapses whitespace inside a `[<code>...</code>]` span.
fn strip_html_tags(raw: &str) -> String {
    let mut plain = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => plain.push(ch),
            _ => {}
        }
    }
    plain
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Removes every page an earlier docs build left in `<target>/doc/` and `<target>/*/doc/`. Rustdoc
/// links to another crate only where that crate's pages stand there, so a page left behind would
/// change the verdict.
fn clear_docs(target_dir: &Path) -> Result<(), RunError> {
    Disk::remove_dir(&target_dir.join("doc"))?;
    for entry in Disk::list(target_dir)?.into_iter().flatten() {
        let docs = entry.path().join("doc");
        if Disk::is_folder(&docs) {
            Disk::remove_dir(&docs)?;
        }
    }
    Ok(())
}

/// Locates `<target>/doc/<doc_crate>` (falling back to `<target>/*/doc/<doc_crate>` when Cargo
/// writes target-triple doc outputs) after `cargo doc --no-deps` exits 0.
fn locate_doc_crate_dirs(target_dir: &Path, doc_crate: &str) -> Result<Vec<PathBuf>, RunError> {
    let direct = target_dir.join("doc").join(doc_crate);
    if Disk::is_folder(&direct) {
        return Ok(vec![direct]);
    }
    let mut dirs = Vec::new();
    if let Some(entries) = Disk::list(target_dir)? {
        for entry in entries {
            let candidate = entry.path().join("doc").join(doc_crate);
            if Disk::is_folder(&candidate) {
                dirs.push(candidate);
            }
        }
    }
    dirs.sort();
    Ok(dirs)
}

/// Resolves a rustdoc HTML page back to a crate source `RepoPath` inside `slot_dir`.
fn resolve_doc_source_path(
    slot_dir: &Path,
    manifest_dir: &str,
    doc_crate: &str,
    source_href: Option<&str>,
) -> Option<RepoPath> {
    let prefix_src = |rel: &str| -> String {
        if manifest_dir.is_empty() {
            format!("src/{rel}")
        } else {
            format!("{manifest_dir}/src/{rel}")
        }
    };
    if let Some(href) = source_href {
        let no_frag = href.split('#').next().unwrap_or(href);
        let needle = format!("src/{doc_crate}/");
        if let Some(idx) = no_frag.find(&needle) {
            let tail = &no_frag[idx + needle.len()..];
            if let Some(rel_rs) = tail.strip_suffix(".html") {
                for candidate in [prefix_src(rel_rs), prefix_src(&format!("bin/{rel_rs}"))] {
                    if Disk::is_file(&slot_dir.join(&candidate))
                        && let Ok(repo_path) = candidate.parse::<RepoPath>()
                    {
                        return Some(repo_path);
                    }
                }
            }
        }
    }
    for fallback in ["lib.rs", "main.rs"] {
        let candidate = prefix_src(fallback);
        if Disk::is_file(&slot_dir.join(&candidate))
            && let Ok(repo_path) = candidate.parse::<RepoPath>()
        {
            return Some(repo_path);
        }
    }
    None
}

/// Formats the unresolved `[<code>...</code>]` tokens that one crate HTML file shows from `source` as a concise diagnostic line.
fn format_unresolved_doc_line(
    crate_doc_dir: &Path,
    doc_crate: &str,
    path: &Path,
    tokens: &[String],
    source: Option<&RepoPath>,
) -> String {
    let rel = path
        .strip_prefix(crate_doc_dir)
        .map_or_else(|_| path.display().to_string(), |p| p.display().to_string());
    let html_path = format!("doc/{doc_crate}/{rel}");
    let formatted: Vec<String> = tokens
        .iter()
        .take(20)
        .map(|tok| format!("[`{tok}`]"))
        .collect();
    let extra = tokens.len().saturating_sub(formatted.len());
    let token_list = if extra > 0 {
        format!("{} (+{extra} more)", formatted.join(", "))
    } else {
        formatted.join(", ")
    };
    let written = source.map_or_else(String::new, |file| format!(", written in `{file}`"));
    format!("- `{html_path}`: unresolved intra-doc link(s) {token_list}{written}")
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
    let mut lines: Vec<String> = Vec::new();
    let mut named: BTreeMap<RepoPath, Vec<String>> = BTreeMap::new();
    for doc_crate in &doc_scan.crates {
        let dirs = locate_doc_crate_dirs(target_dir, doc_crate).map_err(|e| e.words())?;
        let mut html_count = 0usize;
        for crate_doc_dir in &dirs {
            let files = Disk::files_under(crate_doc_dir, |_| false)
                .map_err(|e| RunError::from(e).words())?;
            for path in files {
                if path.extension().is_none_or(|ext| ext != "html") {
                    continue;
                }
                html_count += 1;
                let page = match Disk::read::<HtmlText>(&path)
                    .map_err(|e| crate::error::io(&path)(e).words())?
                    .present()
                {
                    Ok(Some(page)) => page,
                    Ok(None) => {
                        return Err(fair_base::said!(&format!(
                            "rustdoc HTML file disappeared before scanning: `{}`",
                            path.display()
                        )));
                    }
                    Err(fault) => {
                        return Err(fair_base::said!(&format!(
                            "failed to read rustdoc HTML `{}`: {fault}",
                            path.display()
                        )));
                    }
                };
                for links in UnresolvedDocLinks::scan(&page.0, &doc_scan.crates) {
                    let source = resolve_doc_source_path(
                        slot_dir,
                        &doc_scan.manifest_dir,
                        doc_crate,
                        links.source_href.as_deref(),
                    );
                    let detail = format_unresolved_doc_line(
                        crate_doc_dir,
                        doc_crate,
                        &path,
                        &links.tokens,
                        source.as_ref(),
                    );
                    if let Some(file) = source {
                        named.entry(file).or_default().push(detail.clone());
                    }
                    lines.push(detail);
                }
            }
        }
        if html_count == 0 {
            return Err(fair_base::said!(&format!(
                "cargo doc produced no HTML pages under `doc/{doc_crate}/`"
            )));
        }
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let message = format!(
        "rustdoc rendered unresolved intra-doc links as literal `[<code>...</code>]` in crate HTML (link only crate-local symbols with ``[`...`]`` and write cross-crate or non-Rust symbols in plain backticks):\n{}",
        lines.join("\n")
    );
    Ok(Some(
        CheckResult::failed_printed((ask.call(), ask.on.digest()), &message, named)
            .with_relaxed(relaxed),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CheckCall;

    use std::sync::atomic::{AtomicUsize, Ordering};

    use fair_form::Whole;
    use fair_layer::engine::InUse;
    use fair_os::{By, Emitted, End, Exit, OsError, Processes, Scratch, Scripted, WholeFile as _};
    use fair_project::{GitCaller, Identity, Opening};

    fn test_caller() -> GitCaller {
        GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        }
    }

    /// Runs git in `dir` as Ann.
    fn git_in(dir: &Path, args: &[&str]) {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(dir).args(args);
        for (k, v) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
            cmd.env(format!("GIT_AUTHOR_{k}"), v);
            cmd.env(format!("GIT_COMMITTER_{k}"), v);
        }
        let end = Processes
            .wait(Run::new(cmd, Duration::from_secs(30)))
            .unwrap();
        assert!(end.succeeded(), "git {args:?}: {}", end.printed().err());
    }

    /// Creates a minimal git repository on `main` holding `files` in a single commit.
    fn git_repo(files: &[(&str, &str)]) -> (Scratch, Repository, ViewCommit) {
        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        for (rel, text) in files {
            let at = dir.join(rel);
            Disk::make_dir(at.parent().unwrap()).unwrap();
            at.write_whole(&Whole((*text).to_owned())).unwrap();
        }
        git_in(dir, &["init", "--quiet", "-b", "main"]);
        git_in(dir, &["add", "--all"]);
        git_in(dir, &["commit", "--quiet", "-m", "Start"]);
        let in_use = InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap();
        let opening = Opening::over(in_use.language().clone(), test_caller()).unwrap();
        let repo = Repository::open(dir, &opening).unwrap();
        let head = repo.head().unwrap();
        (scratch, repo, head)
    }

    /// A runner whose first call fails immediately and whose second call blocks until released,
    /// signaling once entered so a test can observe the in-flight queue deterministically.
    struct GatedRunner {
        calls: AtomicUsize,
        second_entered: mpsc::Sender<()>,
        release_second: Mutex<mpsc::Receiver<()>>,
    }

    impl Runner for GatedRunner {
        fn wait(&self, _run: Run) -> Result<End, OsError> {
            let is_first = self.calls.fetch_add(1, Ordering::SeqCst) == 0;
            if !is_first {
                let _ = self.second_entered.send(());
                let _ = self
                    .release_second
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv();
            }
            Ok(End::fake(
                By::Exit(Exit::Code(i32::from(is_first))),
                Printed::fake(Emitted::whole(&Whole("ok".to_owned())), Emitted::empty()),
            ))
        }

        fn detach(&self, _run: Run) -> Result<(), OsError> {
            Ok(())
        }
    }

    #[test]
    fn reasking_a_check_between_ended_and_running_drop_keeps_the_new_run_and_its_verdict() {
        let (_scratch, repo, head) = git_repo(&[(
            "design/project.fair",
            "# fair 1.0\ndeliver.check ping { program = \"ping-check\", args = [] }\n",
        )]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let runner = Arc::new(GatedRunner {
            calls: AtomicUsize::new(0),
            second_entered: entered_tx,
            release_second: Mutex::new(release_rx),
        });
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            runner,
        );
        let on = CheckOn::commit(&repo, &head).unwrap();
        let ask = on
            .ask(CheckCall::read("ping", Vec::new()).unwrap())
            .unwrap();

        let (first_tx, first_rx) = mpsc::channel();
        let (second_tx, second_rx) = mpsc::channel();
        let checks_for_reask = checks.clone();
        let ask_for_reask = ask.clone();
        // Inside `hear1`, `ended` has removed run 1 from `queue.asked`, and `Running` for run 1 has NOT dropped yet.
        // Re-asking the exact same check inserts run 2 under the same key.
        let hear1 = Hear::new(move |result| {
            checks_for_reask.start(
                &ask_for_reask,
                RunNumber::from(2),
                Hear::new(move |second| {
                    let _ = second_tx.send(second);
                }),
            );
            let _ = first_tx.send(result);
        });
        checks.start(&ask, RunNumber::from(1), hear1);

        let first = first_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(first.outcome().failed());

        // Wait until run 2 is inside the runner; by then run 1's `Running` guard has dropped or is dropping.
        entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        // Give run 1's thread time to execute `drop(running)` while run 2 is still in flight.
        thread::sleep(Duration::from_millis(50));
        assert!(
            matches!(second_rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
            "run 1's Running::drop must not drop run 2's waiter"
        );
        let active = checks.running(Instant::now() + Duration::from_secs(600));
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].run, Some(RunNumber::from(2)));
        assert_eq!(
            checks
                .status_of(RunNumber::from(2), Instant::now())
                .map(|s| s.run),
            Some(Some(RunNumber::from(2)))
        );
        match &active[0].state {
            CheckState::Running { running, .. } => {
                assert!(*running >= Duration::from_secs(600));
            }
            CheckState::Queued { .. } => panic!("expected run 2 to be running"),
        }

        let _ = release_tx.send(());
        let second = second_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(second.outcome().passed());
        let _ = checks.end();
    }

    #[test]
    fn stuck_detects_slow_check_and_stop_kills_only_that_run() {
        let (scratch, repo, head) = git_repo(&[(
            "design/project.fair",
            "# fair 1.0\ndeliver.check slow { program = \"sh\", args = [\"-c\", \"if [ -f .hang ]; then sleep 60; fi\"] }\n",
        )]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(Processes),
        );
        let on_fast = CheckOn::commit(&repo, &head).unwrap();
        let fast_ask = on_fast
            .ask(CheckCall::read("slow", Vec::new()).unwrap())
            .unwrap();

        // Run 1 finishes quickly and records a usual time for `slow`.
        let (first_tx, first_rx) = mpsc::channel();
        checks.start(
            &fast_ask,
            RunNumber::from(1),
            Hear::new(move |r| {
                let _ = first_tx.send(r);
            }),
        );
        let first = first_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(first.outcome().passed());

        // Add `.hang` in a second commit so run 2 blocks in `sleep 60`.
        let dir = scratch.path();
        dir.join(".hang")
            .write_whole(&Whole(String::new()))
            .unwrap();
        git_in(scratch.path(), &["add", ".hang"]);
        git_in(scratch.path(), &["commit", "--quiet", "-m", "Hang"]);
        let head2 = repo.head().unwrap();
        let on_slow = CheckOn::commit(&repo, &head2).unwrap();
        let slow_ask = on_slow
            .ask(CheckCall::read("slow", Vec::new()).unwrap())
            .unwrap();

        let (second_tx, second_rx) = mpsc::channel();
        checks.start(
            &slow_ask,
            RunNumber::from(2),
            Hear::new(move |r| {
                let _ = second_tx.send(r);
            }),
        );
        // Wait until run 2 is actively running in a slot.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if matches!(
                checks.status_of(RunNumber::from(2), Instant::now()),
                Some(CheckStatus {
                    state: CheckState::Running { usual: Some(_), .. },
                    ..
                })
            ) {
                break;
            }
            assert!(Instant::now() < deadline, "run 2 runs beside a usual time");
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(checks.stuck(Instant::now()), []);
        let stuck = checks.stuck(Instant::now() + Duration::from_secs(600));
        assert_eq!(stuck.len(), 1);
        assert_eq!(stuck[0].run(), RunNumber::from(2));

        assert!(checks.stop(&stuck[0]));
        let second = second_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(second.outcome().no_verdict(), Some(NoVerdict::Stopped));

        // Stopping run 2 leaves the slot reusable for a subsequent passing run, of a tree no run passed on.
        git_in(scratch.path(), &["mv", ".hang", ".fast"]);
        git_in(scratch.path(), &["commit", "--quiet", "-m", "Go on"]);
        let again = CheckOn::commit(&repo, &repo.head().unwrap()).unwrap();
        let again = again
            .ask(CheckCall::read("slow", Vec::new()).unwrap())
            .unwrap();
        let (third_tx, third_rx) = mpsc::channel();
        checks.start(
            &again,
            RunNumber::from(3),
            Hear::new(move |r| {
                let _ = third_tx.send(r);
            }),
        );
        let third = third_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(third.outcome().passed());
        let _ = checks.end();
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
            let name = (run.command().get_args().last())
                .map_or_else(String::new, |arg| arg.display().to_string());
            let release = (self.release.lock().unwrap()).remove(&name);
            let _ = self.started.lock().unwrap().send(name);
            if let Some(release) = release {
                let _ = release.recv();
            }
            Ok(End::fake(
                By::Exit(Exit::Code(0)),
                Printed::fake(Emitted::empty(), Emitted::empty()),
            ))
        }

        fn detach(&self, _run: Run) -> Result<(), OsError> {
            Ok(())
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
        use std::fmt::Write as _;
        let mut text = "# fair 1.0\n".to_owned();
        for name in BUILDS {
            let _ = writeln!(
                text,
                "deliver.check {name} {{ program = \"cargo\", args = [\"check\", \"{name}\"] }}"
            );
        }
        for name in PLAIN {
            let _ = writeln!(
                text,
                "deliver.check {name} {{ program = \"plain\", args = [\"{name}\"] }}"
            );
        }
        text
    }

    impl Job {
        fn of(repo: Repository) -> Job {
            let (tell, started) = mpsc::channel();
            let mut release = BTreeMap::new();
            let mut waits = BTreeMap::new();
            for name in BUILDS.into_iter().chain(PLAIN) {
                let (go, wait) = mpsc::channel();
                release.insert(name.to_owned(), go);
                waits.insert(name.to_owned(), wait);
            }
            let runner = HeldRunner {
                started: Mutex::new(tell),
                release: Mutex::new(waits),
            };
            let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
            Job {
                checks: Checks::of(
                    DesignCheck::over(in_use),
                    &repo,
                    CheckLimits::default(),
                    Arc::new(runner),
                ),
                repo,
                started,
                release,
                heard: BTreeMap::new(),
            }
        }

        fn of_name(&self, name: &str) -> CheckAsk {
            let on = CheckOn::commit(&self.repo, &self.repo.head().unwrap()).unwrap();
            on.ask(CheckCall::read(name, Vec::new()).unwrap()).unwrap()
        }

        fn ask(&mut self, run: u64, name: &str) {
            let ask = self.of_name(name);
            let (tell, heard) = mpsc::channel();
            self.checks.start(
                &ask,
                RunNumber::from(run),
                Hear::new(move |result| {
                    let _ = tell.send(result);
                }),
            );
            self.heard.insert(name.to_owned(), heard);
        }

        /// Has the check `name` known to end within a second.
        fn is_usually_quick(&self, name: &str) {
            let check = Key::of(&self.of_name(name)).check;
            let usual = VecDeque::from([Duration::from_secs(1)]);
            self.checks.queue().recent.insert(check, usual);
        }

        /// The runs a look `after` now names.
        fn named(&self, after: Duration) -> Vec<u64> {
            (self.checks.stuck(Instant::now() + after).iter())
                .map(|found| found.run().to_string().parse().unwrap())
                .collect()
        }

        /// Whether a check that waits for the build folder found `ahead` there.
        fn finds_ahead(&self, ahead: &str) -> bool {
            (self.checks.queue().slots.iter_mut()).any(|slot| {
                (slot.work().and_then(|work| work.ahead.as_ref()))
                    .is_some_and(|seen| seen.to_string().contains(ahead))
            })
        }

        /// Stops `run` as a person does, by the event a look raised about it.
        fn stop(&self, run: u64) {
            let found = self.checks.stuck(Instant::now() + LONG);
            let found = (found.iter()).find(|found| found.run() == RunNumber::from(run));
            assert!(self.checks.stop(found.unwrap()));
        }

        fn starts(&self) -> String {
            self.started.recv_timeout(Duration::from_secs(20)).unwrap()
        }

        fn hears(&self, name: &str) -> CheckResult {
            self.heard[name]
                .recv_timeout(Duration::from_secs(20))
                .unwrap()
        }

        /// Returns once `run` waits behind what `behind` names, which nobody hears of while it gets on.
        fn waits(&self, run: u64, behind: &str) {
            let until = Instant::now() + Duration::from_secs(20);
            loop {
                assert_eq!(self.checks.stuck(Instant::now()), []);
                let named = self.checks.stuck(Instant::now() + LONG);
                if named.iter().any(|found| {
                    found.run() == RunNumber::from(run)
                        && (fair_base::Plainly(found.why()).to_string()).contains(behind)
                }) {
                    return;
                }
                assert!(Instant::now() < until, "{named:?}");
                thread::sleep(Duration::from_millis(20));
            }
        }
    }

    #[test]
    fn a_check_behind_a_build_of_another_job_that_stands_still_is_named_and_a_stop_ends_its_wait() {
        let (scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let other = scratch.path().join("other");
        let mut git = Command::new("git");
        git.arg("-C")
            .arg(scratch.path())
            .args(["worktree", "add", "--quiet", "-b", "other"])
            .arg(&other);
        assert!(
            Processes
                .wait(Run::new(git, Duration::from_secs(30)))
                .unwrap()
                .succeeded()
        );
        let in_use = InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap();
        let opening = Opening::over(in_use.language().clone(), test_caller()).unwrap();
        let mut first = Job::of(Repository::open(&other, &opening).unwrap());
        let mut second = Job::of(repo);

        first.ask(1, "a");
        assert_eq!(first.starts(), "a");
        second.ask(1, "b");
        second.waits(
            1,
            &format!("check a of the job in {}", Disk::real(&other).display()),
        );
        assert!(second.checks.stands(RunNumber::from(1)).is_some());

        second.stop(1);
        assert_eq!(
            second.hears("b").outcome().no_verdict(),
            Some(NoVerdict::Stopped)
        );
        assert_eq!(second.checks.running(Instant::now()), []);

        // The next takes the build folder once the first lets go of it.
        second.ask(2, "c");
        second.waits(2, "check a of the job in");
        first.release["a"].send(()).unwrap();
        assert_eq!(second.starts(), "c");
        second.release["c"].send(()).unwrap();
        assert!(second.hears("c").outcome().passed());
        assert!(first.hears("a").outcome().passed());
    }

    #[test]
    fn a_check_behind_a_build_that_does_not_say_what_it_is_is_named_too() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let target = repo.common_dir().join("fair-target");
        Disk::make_dir(&target).unwrap();
        let lock = FileLock::take(&target.join("fair-built"), Duration::ZERO).unwrap();
        let mut job = Job::of(repo);
        job.ask(1, "a");
        job.waits(1, "something that does not say what it is");
        drop(lock);
        assert_eq!(job.starts(), "a");
        job.release["a"].send(()).unwrap();
        assert!(job.hears("a").outcome().passed());
    }

    #[test]
    fn checks_take_a_slot_in_the_order_they_asked_and_one_that_waits_for_it_can_be_stopped() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        for (run, name) in [(1, "x"), (2, "y")] {
            job.ask(run, name);
            assert_eq!(job.starts(), name);
        }
        // Both are stopped and their programs go on, so nobody hears of them any more.
        for (run, name) in [(1, "x"), (2, "y")] {
            job.stop(run);
            assert_eq!(
                job.hears(name).outcome().no_verdict(),
                Some(NoVerdict::Stopped)
            );
        }
        job.ask(3, "z");
        job.waits(3, "the job's check slots, held by check x and check y");
        job.ask(4, "w");
        job.waits(4, "the job's check slots");
        job.ask(5, "a");
        job.waits(5, "the job's check slots");

        job.stop(3);
        assert_eq!(
            job.hears("z").outcome().no_verdict(),
            Some(NoVerdict::Stopped)
        );
        job.release["x"].send(()).unwrap();
        assert_eq!(job.starts(), "w");
        job.release["y"].send(()).unwrap();
        assert_eq!(job.starts(), "a");
        for name in ["w", "a"] {
            job.release[name].send(()).unwrap();
        }
        assert!(job.hears("a").outcome().passed());
    }

    #[test]
    fn a_stopped_check_whose_program_goes_on_still_ends_for_who_waits_on_it() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        job.ask(1, "x");
        assert_eq!(job.starts(), "x");
        job.stop(1);
        assert_eq!(
            job.hears("x").outcome().no_verdict(),
            Some(NoVerdict::Stopped)
        );
        job.release["x"].send(()).unwrap();
    }

    #[test]
    fn an_ask_after_a_stop_gets_a_run_of_its_own() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        job.ask(1, "x");
        assert_eq!(job.starts(), "x");
        job.stop(1);
        let stopped = job.heard.remove("x").unwrap();
        // The stopped program still goes on when the same check is asked for again.
        job.ask(2, "x");
        assert_eq!(job.starts(), "x");
        assert!(job.hears("x").outcome().passed());
        assert_eq!(
            stopped.recv().unwrap().outcome().no_verdict(),
            Some(NoVerdict::Stopped)
        );
        job.release["x"].send(()).unwrap();
    }

    #[test]
    fn a_hearer_that_fails_takes_no_verdict_from_who_asks_after_a_stop() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        let ask = job.of_name("x");
        let fails = Hear::new(|_| panic!("the hearer of a stopped run fails"));
        job.checks.start(&ask, RunNumber::from(1), fails);
        assert_eq!(job.starts(), "x");
        job.stop(1);
        job.ask(2, "x");
        assert!(job.hears("x").outcome().passed());
        assert_eq!(job.checks.running(Instant::now()), []);
        job.release["x"].send(()).unwrap();
    }

    #[test]
    fn a_check_the_pools_stop_ends_answers_nothing() {
        let (_scratch, repo, _) = git_repo(&[(
            "design/project.fair",
            "# fair 1.0\ndeliver.check long { program = \"sh\", args = [\"-c\", \"echo ready; sleep 60\"] }\n",
        )]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(Processes),
        );
        let on = CheckOn::commit(&repo, &repo.head().unwrap()).unwrap();
        let ask = on
            .ask(CheckCall::read("long", Vec::new()).unwrap())
            .unwrap();
        let (tell, heard) = mpsc::channel();
        checks.start(
            &ask,
            RunNumber::from(1),
            Hear::new(move |result| {
                let _ = tell.send(result);
            }),
        );
        let until = Instant::now() + Duration::from_secs(20);
        while (checks.queue().asked.values()).all(|asked| asked.stop.running().is_empty()) {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(20));
        }
        checks.stop_all();
        let result = heard.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(result.outcome().no_verdict(), Some(NoVerdict::PoolStopped));
        assert!(!result.answers(&ask));
    }

    /// The host writes its rows in a commit of its own after a settle, and each check that passed stands on that commit too.
    #[test]
    fn a_check_that_passed_runs_again_only_once_a_file_a_program_may_read_changed() {
        let (scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        job.release.remove("x");
        let commit = |path: &str| {
            let file = scratch.path().join(path);
            Disk::make_dir(file.parent().unwrap()).unwrap();
            file.write_whole(&Whole("written\n".to_owned())).unwrap();
            git_in(scratch.path(), &["add", "--all"]);
            git_in(scratch.path(), &["commit", "--quiet", "-m", "Write"]);
        };
        job.ask(1, "x");
        assert_eq!(job.starts(), "x");
        assert!(job.hears("x").outcome().passed());

        commit(".fair/findings");
        let ask = job.of_name("x");
        job.ask(2, "x");
        assert!(job.hears("x").answers(&ask), "it answers for the new tree");
        assert!(job.started.try_recv().is_err(), "no program ran");
        assert_eq!(job.checks.queue().line.len(), 0);

        commit("src/lib.rs");
        job.ask(3, "x");
        assert_eq!(job.starts(), "x");
        assert!(job.hears("x").outcome().passed());

        // A submodule's link is no file of the repository, and a program may read what it names.
        let link = format!("160000,{},vendor", job.repo.head().unwrap());
        let staged = ["update-index", "--add", "--cacheinfo", link.as_str()];
        git_in(scratch.path(), &staged);
        git_in(scratch.path(), &["commit", "--quiet", "-m", "Link"]);
        job.ask(4, "x");
        assert_eq!(job.starts(), "x");
        assert!(job.hears("x").outcome().passed());
    }

    /// A second host of the clone takes the passes of the first, but none that is a day old, of another toolchain, or on other files.
    #[test]
    fn a_pass_stands_for_the_next_host_of_the_clone() {
        let (scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let again = || {
            let mut job = Job::of(repo.clone());
            job.release.remove("x");
            let ask = job.of_name("x");
            job.ask(1, "x");
            assert!(job.hears("x").answers(&ask));
            job.started.try_recv().is_ok()
        };
        assert!(again(), "nothing passed yet");
        assert!(!again(), "it passed under the first host");

        let kept = repo.common_dir().join("fair-passes");
        let [file] = &Disk::files_under(&kept, |_| false).unwrap()[..] else {
            panic!("one check passed");
        };
        let edited = |from: &str, to: &str| {
            let text = Disk::read::<Whole>(file).unwrap().present().unwrap();
            let text = text.unwrap().0;
            assert!(text.contains(from), "{text}");
            file.write_whole(&Whole(text.replace(from, to))).unwrap();
        };
        edited("rustc ", "rustc of another day ");
        assert!(again(), "another toolchain passed it");
        edited("\"secs_since_epoch\":1", "\"secs_since_epoch\":");
        assert!(again(), "it passed long ago");
        assert!(!again());

        let code = scratch.path().join("lib.rs");
        code.write_whole(&Whole("changed\n".to_owned())).unwrap();
        git_in(scratch.path(), &["add", "--all"]);
        git_in(scratch.path(), &["commit", "--quiet", "-m", "Change"]);
        assert!(again(), "the code changed");
    }

    /// A project whose settings say that no check reads the design: a check finds no design folder, and what passed stands after a change of the design.
    #[test]
    fn a_change_of_the_design_runs_no_check_again_where_none_reads_it() {
        let checks = "# fair 1.0\ndeliver.check x { program = \"plain\", args = [\"x\"] }\ndeliver.check bare { program = \"sh\", args = [\"-c\", \"test -e src/lib.rs && test ! -e design\"] }\n";
        let (scratch, repo, _) =
            git_repo(&[("design/project.fair", checks), ("src/lib.rs", "written\n")]);
        let commit = |path: &str, text: &str| {
            let file = scratch.path().join(path);
            Disk::make_dir(file.parent().unwrap()).unwrap();
            file.write_whole(&Whole(text.to_owned())).unwrap();
            git_in(scratch.path(), &["add", "--all"]);
            git_in(scratch.path(), &["commit", "--quiet", "-m", "Write"]);
        };
        let bare = |repo: &Repository| {
            let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
            let checks = Checks::of(
                DesignCheck::over(in_use),
                repo,
                CheckLimits::default(),
                Arc::new(Processes),
            );
            let on = CheckOn::commit(repo, &repo.head().unwrap()).unwrap();
            let ask = on.ask(CheckCall::read("bare", Vec::new()).unwrap());
            let (tell, heard) = mpsc::channel();
            let hear = Hear::new(move |result| {
                let _ = tell.send(result);
            });
            checks.start(&ask.unwrap(), RunNumber::from(1), hear);
            heard.recv_timeout(Duration::from_secs(20)).unwrap()
        };
        let mut job = Job::of(repo);
        job.release.remove("x");
        job.ask(1, "x");
        assert_eq!(job.starts(), "x");
        assert!(job.hears("x").outcome().passed());
        assert!(bare(&job.repo).outcome().failed(), "it finds the design");

        // The checks that passed while they could read the design answer for nothing now.
        commit("design/meta/settings.toml", "checks_read_design = false\n");
        job.ask(2, "x");
        assert_eq!(job.starts(), "x");
        assert!(job.hears("x").outcome().passed());
        assert!(bare(&job.repo).outcome().passed(), "it finds no design");

        commit("design/more.fair", "# fair\nconst a: int = 1\n");
        let ask = job.of_name("x");
        job.ask(3, "x");
        assert!(job.hears("x").answers(&ask), "it answers for the new tree");
        assert!(job.started.try_recv().is_err(), "no program ran");

        commit("src/lib.rs", "changed\n");
        job.ask(4, "x");
        assert_eq!(job.starts(), "x");
        assert!(job.hears("x").outcome().passed());
    }

    /// A design check reads no ignored file, so its run answers each ask of the same tree, whatever the checkout's ignored files say by then.
    #[test]
    fn a_design_result_answers_who_asked_after_an_ignored_file_changed() {
        let (scratch, repo, head) = git_repo(&[
            ("design/project.fair", "# fair 1.0\n"),
            (".gitignore", "/.env\n"),
            (".worktreeinclude", ".env\n"),
        ]);
        let job = Job::of(repo);
        let env = scratch.path().join(".env");
        for text in ["one", "two"] {
            env.write_whole(&Whole(text.to_owned())).unwrap();
            let ask = CheckOn::commit(&job.repo, &head).unwrap().design_check();
            let result = run_one_check(&job.checks, &ask, 1);
            assert!(result.outcome().passed(), "{result:?}");
            assert!(result.answers(&ask), "{text}");
        }
    }

    #[test]
    fn a_command_that_did_not_finish_well_wrote_no_output() {
        let (_scratch, repo, head) = git_repo(&[("design/project.fair", "# fair 1.0\n")]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(Processes),
        );
        let left = |code: u8| {
            let ran = checks.slot_output(&head, |_, output| {
                let mut command = Command::new("sh");
                let script = format!("echo half > \"$0\"; echo why; exit {code}");
                command.args(["-c", &script]).arg(output);
                command
            });
            ran.unwrap()
        };
        assert!(matches!(left(0), SlotOutput::Wrote(_)));
        assert!(
            matches!(left(3), SlotOutput::Nothing(printed) if printed.to_string().contains("why"))
        );
    }

    /// A check judges the manifest it names in the tree it was asked of, or fails: it never runs on another.
    #[test]
    fn a_cargo_check_whose_manifest_the_tree_does_not_hold_fails() {
        let (_scratch, repo, head) = git_repo(&[
            (
                "design/project.fair",
                "# fair 1.0\n\
                 deliver.check outside { program = \"cargo\", args = [\"check\", \"--manifest-path\", \"../Cargo.toml\"] }\n\
                 deliver.check root { program = \"cargo\", args = [\"check\", \"--manifest-path=/etc/Cargo.toml\"] }\n\
                 deliver.check gone { program = \"cargo\", args = [\"check\", \"--manifest-path\", \"part/Cargo.toml\"] }\n\
                 deliver.check held { program = \"cargo\", args = [\"check\", \"--manifest-path\", \"part/../Cargo.toml\"] }\n",
            ),
            ("Cargo.toml", "[package]\nname = \"top\"\n"),
            ("part/note.txt", "no manifest here\n"),
        ]);
        let job = Job::of(repo);
        let on = CheckOn::commit(&job.repo, &head).unwrap();
        for (name, passes) in [
            ("outside", false),
            ("root", false),
            ("gone", false),
            ("held", true),
        ] {
            let ask = on.ask(CheckCall::read(name, Vec::new()).unwrap()).unwrap();
            let result = run_one_check(&job.checks, &ask, 1);
            assert_eq!(result.outcome().passed(), passes, "{name}: {result:?}");
            assert_eq!(result.outcome().failed(), !passes, "{name}: {result:?}");
        }
    }

    #[test]
    fn what_a_lost_ask_hears_tells_which_question_it_was() {
        let (_scratch, repo, head) = git_repo(&[("design/project.fair", &held_checks())]);
        let on = CheckOn::commit(&repo, &head).unwrap();
        let ask = |call| on.ask(call).unwrap().lost();
        let whole = || CheckCall::design(None);
        let scoped = CheckCall::design(Some("notes".parse().unwrap()));
        let plain = |name| CheckCall::read(name, Vec::new()).unwrap();
        assert_eq!(ask(whole()), ask(whole()));
        assert_ne!(ask(whole()), ask(scoped));
        assert_ne!(ask(plain("x")), ask(plain("y")));
    }

    #[test]
    fn a_check_behind_one_that_is_only_slower_than_usual_is_left_alone() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        for (run, name) in [(1, "x"), (2, "y")] {
            job.is_usually_quick(name);
            job.ask(run, name);
            assert_eq!(job.starts(), name);
        }
        job.ask(3, "z");
        assert_eq!(job.named(STUCK_FLOOR), [1, 2]);
        assert_eq!(job.checks.stands(RunNumber::from(3)), None);

        // Past the time they may take a call that waits behind them ends, and they are still what a person hears of.
        assert_eq!(job.named(LONG), [1, 2]);
        assert!(job.checks.stands(RunNumber::from(3)).is_some());
        for name in ["x", "y", "z"] {
            job.release[name].send(()).unwrap();
        }
        assert!(job.hears("z").outcome().passed());
    }

    #[test]
    fn a_build_behind_one_that_is_only_slower_than_usual_is_left_alone() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        job.is_usually_quick("a");
        job.ask(1, "a");
        assert_eq!(job.starts(), "a");
        job.ask(2, "b");
        let until = Instant::now() + Duration::from_secs(20);
        while !job.finds_ahead("check a of the job in") {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(job.named(STUCK_FLOOR + STOP_WAIT), [1]);
        assert_eq!(job.checks.stands(RunNumber::from(2)), None);
        assert_eq!(job.named(LONG), [1]);
        assert!(job.checks.stands(RunNumber::from(2)).is_some());
        for name in ["a", "b"] {
            job.release[name].send(()).unwrap();
        }
        assert!(job.hears("b").outcome().passed());
    }

    #[test]
    fn a_stop_of_a_run_of_several_checks_stops_the_one_that_was_named() {
        let (_scratch, repo, _) = git_repo(&[("design/project.fair", &held_checks())]);
        let mut job = Job::of(repo);
        for name in ["x", "y"] {
            job.ask(7, name);
            assert_eq!(job.starts(), name);
        }
        // Of `x` nobody knows how long it takes.
        job.is_usually_quick("y");
        let named = job.checks.stuck(Instant::now() + STUCK_FLOOR);
        assert_eq!(named.len(), 1, "{named:?}");
        // It ends at its own bound, so a call that waits on it waits on.
        assert_eq!(job.checks.stands(RunNumber::from(7)), None);
        // Each of the two is named by itself once it stands still, and `y` for another reason by then.
        let later = job.checks.stuck(Instant::now() + LONG);
        assert_eq!(later.len(), 2, "{later:?}");
        assert!(!later.iter().any(|found| found.is_same(&named[0])));

        assert!(job.checks.stop(&named[0]));
        assert_eq!(
            job.hears("y").outcome().no_verdict(),
            Some(NoVerdict::Stopped)
        );
        // It has ended, and the other gets on.
        assert!(!job.checks.stop(&named[0]));
        job.release["x"].send(()).unwrap();
        assert!(job.hears("x").outcome().passed());
    }

    #[test]
    fn a_check_whose_processes_change_gets_on_and_one_whose_processes_stay_does_not() {
        let (_scratch, repo, head) = git_repo(&[(
            "design/project.fair",
            "# fair 1.0\ndeliver.check waits { program = \"sleep\", args = [\"60\"] }\n",
        )]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let limits = CheckLimits::default();
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            limits,
            Arc::new(Processes),
        );
        let on = CheckOn::commit(&repo, &head).unwrap();
        let ask = (on.ask(CheckCall::read("waits", Vec::new()).unwrap())).unwrap();
        checks.start(&ask, RunNumber::from(1), Hear::new(|_| {}));
        let until = Instant::now() + Duration::from_secs(20);
        while !checks.running(Instant::now()).iter().any(|status| {
            matches!(&status.state, CheckState::Running { processes, .. } if !processes.is_empty())
        }) {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(20));
        }
        let now = Instant::now();
        assert_eq!(checks.stuck(now + LONG), []);
        assert_eq!(checks.stuck(now + LONG), []);
        assert_eq!(checks.stuck(now + LONG + LONG).len(), 1);
        checks.stop_all();
    }

    #[test]
    fn a_build_that_moved_on_since_it_was_last_seen_does_not_stand_still() {
        let scratch = Scratch::new().unwrap();
        let target = scratch.path().join("target");
        Disk::make_dir(&target).unwrap();
        let seen = crate::rust::ahead(&target);
        let slot = Slot::Taken(Work {
            check: None,
            step: Step::new(Duration::ZERO),
            ahead: Some(seen),
            word: None,
            processes: Vec::new(),
        });
        assert!(slot.is_overdue(Instant::now(), &target));
        drop(FileLock::take(&target.join("fair-built"), Duration::ZERO).unwrap());
        assert!(!slot.is_overdue(Instant::now(), &target));
    }

    /// Cargo puts the full path of the workspace it builds in for `{workspace-root}`, so a package of one workspace never passes on the build of another's of the same name.
    #[test]
    fn a_build_works_in_a_folder_of_its_workspaces_own() {
        let check = Declared {
            name: "built".parse().unwrap(),
            program: "cargo".to_owned(),
            args: vec!["check".to_owned()],
            of: None,
            targets: Vec::new(),
            lint_relaxation: LintRelaxation::None,
            rustdocflags: None,
            doc_scan: None,
        };
        let inherited = [("CARGO_BUILD_BUILD_DIR".to_owned(), "/tmp/parent".to_owned())];
        let (slot, target) = (Path::new("/tmp/slot"), Path::new("/tmp/target"));
        let command = command_of(&check, &[], &[], &inherited, slot, target);
        for (key, dir) in [
            ("CARGO_TARGET_DIR", "/tmp/target"),
            (
                "CARGO_BUILD_BUILD_DIR",
                "/tmp/target/fair-builds/slots{workspace-root}/.build",
            ),
        ] {
            let mut set = command.get_envs().filter(|(name, _)| *name == key);
            assert_eq!(set.next(), Some((OsStr::new(key), Some(OsStr::new(dir)))));
        }
    }

    #[test]
    fn declared_command_appends_deferred_doc_lints_after_dash_dash() {
        use std::ffi::OsString;

        let slot = Path::new("/tmp/slot");
        let target_dir = Path::new("/tmp/target");
        let args_of =
            |cmd: &Command| -> Vec<OsString> { cmd.get_args().map(OsStr::to_os_string).collect() };
        let env_of = |cmd: &Command, key: &str| -> Option<OsString> {
            cmd.get_envs()
                .find_map(|(k, v)| (k == OsStr::new(key)).then(|| v.map(OsStr::to_os_string)))?
        };

        // 1. DeferDocs with existing `-- -D warnings` appends `-A <lint>` after `-D warnings`.
        let clippy_with_dash = Declared {
            name: "code_lint".parse().unwrap(),
            program: "cargo".to_owned(),
            args: vec![
                "clippy".to_owned(),
                "--manifest-path".to_owned(),
                "crates/code/fair-ties/Cargo.toml".to_owned(),
                "--all-targets".to_owned(),
                "--".to_owned(),
                "-D".to_owned(),
                "warnings".to_owned(),
            ],
            of: None,
            targets: Vec::new(),
            lint_relaxation: LintRelaxation::DeferDocs,
            rustdocflags: None,
            doc_scan: None,
        };
        let target = vec!["--lib".to_owned()];
        let cmd = command_of(&clippy_with_dash, &target, &[], &[], slot, target_dir);
        let mut expected: Vec<OsString> =
            ["clippy", "--all-targets", "--lib", "--", "-D", "warnings"]
                .into_iter()
                .map(OsString::from)
                .collect();
        for lint in fair_layer::DEFERRED_DOC_LINTS {
            expected.push(OsString::from("-A"));
            expected.push(OsString::from(lint));
        }
        assert_eq!(args_of(&cmd), expected);
        assert_eq!(
            cmd.get_current_dir(),
            Some(Path::new("/tmp/slot/crates/code/fair-ties"))
        );
        assert_eq!(env_of(&cmd, "RUSTFLAGS"), None);

        // 2. DeferDocs without `--` inserts `--` even when the wrapper itself contains `--`.
        let clippy_no_dash = Declared {
            args: vec![
                "clippy".to_owned(),
                "--manifest-path".to_owned(),
                "crates/code/fair-ties/Cargo.toml".to_owned(),
            ],
            ..clippy_with_dash
        };
        let wrapper = vec![
            "systemd-run".to_owned(),
            "--user".to_owned(),
            "--".to_owned(),
        ];
        let cmd = command_of(&clippy_no_dash, &[], &wrapper, &[], slot, target_dir);
        assert_eq!(cmd.get_program(), OsStr::new("systemd-run"));
        let mut expected: Vec<OsString> = ["--user", "--", "cargo", "clippy", "--"]
            .into_iter()
            .map(OsString::from)
            .collect();
        for lint in fair_layer::DEFERRED_DOC_LINTS {
            expected.push(OsString::from("-A"));
            expected.push(OsString::from(lint));
        }
        assert_eq!(args_of(&cmd), expected);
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
        let placed = Placed::of(check, slot).unwrap();
        declared_command(check, placed, target_words, wrapper, env, target_dir)
    }

    /// A cargo check named with `--manifest-path` runs in the manifest's folder, so cargo reads that folder's `.cargo/config.toml`, which a run from the slot's top with the flag never did; a check with no manifest, or of another program, runs in the slot's top with its arguments as declared.
    #[test]
    fn a_cargo_check_runs_in_its_manifests_folder_without_the_flag() {
        use std::ffi::OsString;

        let slot = Path::new("/tmp/slot");
        let target_dir = Path::new("/tmp/target");
        let args_of =
            |cmd: &Command| -> Vec<OsString> { cmd.get_args().map(OsStr::to_os_string).collect() };
        let declared = |program: &str, args: &[&str]| Declared {
            name: "cargo_dep_x".parse().unwrap(),
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            of: None,
            targets: Vec::new(),
            lint_relaxation: LintRelaxation::None,
            rustdocflags: None,
            doc_scan: None,
        };

        let dep = declared(
            "cargo",
            &[
                "check",
                "--manifest-path",
                "crates/facts/fair-facts-driver/Cargo.toml",
            ],
        );
        let cmd = command_of(&dep, &[], &[], &[], slot, target_dir);
        assert_eq!(args_of(&cmd), [OsString::from("check")]);
        assert_eq!(
            cmd.get_current_dir(),
            Some(Path::new("/tmp/slot/crates/facts/fair-facts-driver"))
        );

        let joined = declared(
            "cargo",
            &[
                "doc",
                "--manifest-path=crates/facts/Cargo.toml",
                "--no-deps",
                "-p",
                "fair-facts",
            ],
        );
        let cmd = command_of(&joined, &[], &[], &[], slot, target_dir);
        let expected: Vec<OsString> = ["doc", "--no-deps", "-p", "fair-facts"]
            .into_iter()
            .map(OsString::from)
            .collect();
        assert_eq!(args_of(&cmd), expected);
        assert_eq!(
            cmd.get_current_dir(),
            Some(Path::new("/tmp/slot/crates/facts"))
        );

        // A manifest at the slot's top, and a check with no manifest, run at the top.
        let top = declared("cargo", &["test", "--manifest-path", "Cargo.toml"]);
        let cmd = command_of(&top, &[], &[], &[], slot, target_dir);
        assert_eq!(args_of(&cmd), [OsString::from("test")]);
        assert_eq!(cmd.get_current_dir(), Some(slot));
        let gate = declared("cargo", &["xtask", "check", "crates/code"]);
        let cmd = command_of(&gate, &[], &[], &[], slot, target_dir);
        let expected: Vec<OsString> = ["xtask", "check", "crates/code"]
            .into_iter()
            .map(OsString::from)
            .collect();
        assert_eq!(args_of(&cmd), expected);
        assert_eq!(cmd.get_current_dir(), Some(slot));

        // Another program keeps the flag, and what follows `--` is not cargo's.
        let other = declared("sh", &["-c", "x", "--manifest-path", "a/Cargo.toml"]);
        let cmd = command_of(&other, &[], &[], &[], slot, target_dir);
        let expected: Vec<OsString> = ["-c", "x", "--manifest-path", "a/Cargo.toml"]
            .into_iter()
            .map(OsString::from)
            .collect();
        assert_eq!(args_of(&cmd), expected);
        assert_eq!(cmd.get_current_dir(), Some(slot));
        let after_dash = declared("cargo", &["run", "--", "--manifest-path", "a/Cargo.toml"]);
        let cmd = command_of(&after_dash, &[], &[], &[], slot, target_dir);
        let expected: Vec<OsString> = ["run", "--", "--manifest-path", "a/Cargo.toml"]
            .into_iter()
            .map(OsString::from)
            .collect();
        assert_eq!(args_of(&cmd), expected);
        assert_eq!(cmd.get_current_dir(), Some(slot));
    }

    #[test]
    fn declared_command_sets_and_appends_rustflags_and_rustdocflags() {
        use std::ffi::OsString;

        let slot = Path::new("/tmp/slot");
        let target_dir = Path::new("/tmp/target");
        let env_of = |cmd: &Command, key: &str| -> Option<OsString> {
            cmd.get_envs()
                .find_map(|(k, v)| (k == OsStr::new(key)).then(|| v.map(OsStr::to_os_string)))?
        };

        // CapAll sets or appends `--cap-lints=allow` to RUSTFLAGS.
        let compile = Declared {
            name: "cargo_check_x".parse().unwrap(),
            program: "cargo".to_owned(),
            args: vec!["check".to_owned()],
            of: None,
            targets: Vec::new(),
            lint_relaxation: LintRelaxation::CapAll,
            rustdocflags: None,
            doc_scan: None,
        };
        let cmd_plain = command_of(&compile, &[], &[], &[], slot, target_dir);
        assert_eq!(
            env_of(&cmd_plain, "RUSTFLAGS"),
            Some(OsString::from("--cap-lints=allow"))
        );
        let existing_env = vec![("RUSTFLAGS".to_owned(), "-C target-cpu=native".to_owned())];
        let cmd_appended = command_of(&compile, &[], &[], &existing_env, slot, target_dir);
        assert_eq!(
            env_of(&cmd_appended, "RUSTFLAGS"),
            Some(OsString::from("-C target-cpu=native --cap-lints=allow"))
        );

        // rustdocflags sets or appends to RUSTDOCFLAGS from limits.env().
        let doc = Declared {
            name: "cargo_doc_x".parse().unwrap(),
            program: "cargo".to_owned(),
            args: vec!["doc".to_owned(), "--no-deps".to_owned()],
            of: None,
            targets: Vec::new(),
            lint_relaxation: LintRelaxation::None,
            rustdocflags: Some("-D warnings".to_owned()),
            doc_scan: None,
        };
        let cmd_doc_plain = command_of(&doc, &[], &[], &[], slot, target_dir);
        assert_eq!(
            env_of(&cmd_doc_plain, "RUSTDOCFLAGS"),
            Some(OsString::from("-D warnings"))
        );
        let doc_env = vec![("RUSTDOCFLAGS".to_owned(), "--cfg docsrs".to_owned())];
        let cmd_doc_appended = command_of(&doc, &[], &[], &doc_env, slot, target_dir);
        assert_eq!(
            env_of(&cmd_doc_appended, "RUSTDOCFLAGS"),
            Some(OsString::from("--cfg docsrs -D warnings"))
        );

        // DeferDocs on `cargo xtask check --lint` sets RUSTFLAGS instead of appending `-- -A`.
        let custom_lint = Declared {
            name: "custom_lint".parse().unwrap(),
            program: "cargo".to_owned(),
            args: vec![
                "xtask".to_owned(),
                "check".to_owned(),
                "--lint".to_owned(),
                "crates/code".to_owned(),
            ],
            of: None,
            targets: Vec::new(),
            lint_relaxation: LintRelaxation::DeferDocs,
            rustdocflags: None,
            doc_scan: None,
        };
        let cmd = command_of(&custom_lint, &[], &[], &existing_env, slot, target_dir);
        let expected = OsString::from(format!(
            "-C target-cpu=native {}",
            crate::rust::deferred_doc_rustflags()
        ));
        assert_eq!(env_of(&cmd, "RUSTFLAGS"), Some(expected));
    }

    #[test]
    fn relaxed_doc_lints_rewrites_and_restores_crate_root_and_manifest_on_drop() {
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        Disk::make_dir(&root.join("src")).expect("mkdir src");
        let orig_toml = "[package]\nname = \"demo\"\n[lints.rust]\nmissing_docs = \"forbid\"\nunsafe_code = \"forbid\"\n";
        let orig_lib = "#![forbid(missing_docs, unsafe_code)]\npub fn f() {}\n";
        root.join("Cargo.toml")
            .write_whole(&Whole(orig_toml.to_owned()))
            .expect("write toml");
        root.join("src/lib.rs")
            .write_whole(&Whole(orig_lib.to_owned()))
            .expect("write lib");

        {
            let _guard = fair_layer::RelaxedDocLints::in_dir(root);
            let relaxed_toml = Disk::read::<Whole>(&root.join("Cargo.toml"))
                .expect("read toml")
                .present()
                .unwrap()
                .unwrap()
                .0;
            let relaxed_lib = Disk::read::<Whole>(&root.join("src/lib.rs"))
                .expect("read lib")
                .present()
                .unwrap()
                .unwrap()
                .0;
            assert!(relaxed_toml.contains("missing_docs = \"warn\""));
            assert!(relaxed_toml.contains("unsafe_code = \"forbid\""));
            assert_eq!(relaxed_lib, "#![forbid(unsafe_code)]\npub fn f() {}\n");
        }

        assert_eq!(
            Disk::read::<Whole>(&root.join("Cargo.toml"))
                .expect("read restored toml")
                .present()
                .unwrap()
                .unwrap()
                .0,
            orig_toml
        );
        assert_eq!(
            Disk::read::<Whole>(&root.join("src/lib.rs"))
                .expect("read restored lib")
                .present()
                .unwrap()
                .unwrap()
                .0,
            orig_lib
        );
    }

    #[test]
    fn defer_docs_run_sets_relaxed_and_stays_separate_from_strict_clippy() {
        use std::ffi::OsString;

        struct RecordingRunner {
            seen: Mutex<Vec<Vec<OsString>>>,
        }

        impl Runner for RecordingRunner {
            fn wait(&self, run: Run) -> Result<End, OsError> {
                let args: Vec<OsString> =
                    run.command().get_args().map(OsStr::to_os_string).collect();
                self.seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(args);
                Ok(End::fake(
                    By::Exit(Exit::Code(0)),
                    Printed::fake(Emitted::whole(&Whole("ok".to_owned())), Emitted::empty()),
                ))
            }

            fn detach(&self, _run: Run) -> Result<(), OsError> {
                Ok(())
            }
        }

        let (_scratch, repo, head) = git_repo(&[(
            "design/project.fair",
            "# fair 1.0\ndeliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--all-targets\", \"--\", \"-D\", \"warnings\"] }\n",
        )]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let runner = Arc::new(RecordingRunner {
            seen: Mutex::new(Vec::new()),
        });
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            runner.clone(),
        );
        let on = CheckOn::commit(&repo, &head).unwrap();
        let strict_ask = on
            .ask(CheckCall::read("code_lint", Vec::new()).unwrap())
            .unwrap();
        let deferred_ask = strict_ask.clone().deferring_docs();

        let (def_tx, def_rx) = mpsc::channel();
        checks.start(
            &deferred_ask,
            RunNumber::from(1),
            Hear::new(move |r| {
                let _ = def_tx.send(r);
            }),
        );
        let deferred_result = def_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(deferred_result.outcome().passed());
        assert!(deferred_result.is_relaxed());
        assert!(deferred_result.answers(&deferred_ask));
        assert!(!deferred_result.answers(&strict_ask));

        let (strict_tx, strict_rx) = mpsc::channel();
        checks.start(
            &strict_ask,
            RunNumber::from(2),
            Hear::new(move |r| {
                let _ = strict_tx.send(r);
            }),
        );
        let strict_result = strict_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(strict_result.outcome().passed());
        assert!(!strict_result.is_relaxed());
        assert!(strict_result.answers(&strict_ask));
        assert!(!strict_result.answers(&deferred_ask));

        let seen = runner.seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].contains(&OsString::from("missing_docs")));
        assert!(!seen[1].contains(&OsString::from("missing_docs")));
        let _ = checks.end();
    }

    #[test]
    fn no_verdict_from_deferred_clippy_preserves_relaxed_isolation() {
        struct UnrunRunner;

        impl Runner for UnrunRunner {
            fn wait(&self, _run: Run) -> Result<End, OsError> {
                Err(OsError::not_started(
                    fair_os::Program::at(Path::new("cargo")),
                    std::io::ErrorKind::NotFound,
                ))
            }

            fn detach(&self, _run: Run) -> Result<(), OsError> {
                Ok(())
            }
        }

        let (_scratch, repo, head) = git_repo(&[(
            "design/project.fair",
            "# fair 1.0\ndeliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--\", \"-D\", \"warnings\"] }\n",
        )]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(UnrunRunner),
        );
        let on = CheckOn::commit(&repo, &head).unwrap();
        let strict_ask = on
            .ask(CheckCall::read("code_lint", Vec::new()).unwrap())
            .unwrap();
        let deferred_ask = strict_ask.clone().deferring_docs();

        // 1. Unrun from a deferred ask answers only the deferred ask, never the strict ask.
        let (tx, rx) = mpsc::channel();
        checks.start(
            &deferred_ask,
            RunNumber::from(1),
            Hear::new(move |r| {
                let _ = tx.send(r);
            }),
        );
        let unrun = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(unrun.outcome().no_verdict(), Some(NoVerdict::Unrun));
        assert!(unrun.is_relaxed());
        assert!(unrun.answers(&deferred_ask));
        assert!(!unrun.answers(&strict_ask));

        // 2. Stopped from a deferred ask preserves relaxed isolation too.
        let stopped = CheckResult::none_for(&deferred_ask, NoVerdict::Stopped, None);
        assert_eq!(stopped.outcome().no_verdict(), Some(NoVerdict::Stopped));
        assert!(stopped.is_relaxed());
        assert!(stopped.answers(&deferred_ask));
        assert!(!stopped.answers(&strict_ask));

        let _ = checks.end();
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
        use fair_base::Name;
        use fair_lang::{CodeFolder, Covering, KindDecl, KindName};
        use fair_layer::TargetKind;
        use fair_project::ReadCommit;

        static CODE_DECL: KindDecl<CodeFolder, Covering> = KindDecl {
            name: fair_base::fixed!(KindName, "code"),
            about: "test cargo crate deliverable",
            fields: &[],
            scope: Covering,
            form: CodeFolder,
            codes: &[],
        };
        let kind = TargetKind {
            decl: &CODE_DECL,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "layers"),
        }
        .into_any();
        let in_use = Arc::new(InUse::new(vec![kind], Vec::new(), &[], &[]).unwrap());
        let opening = Opening::over(in_use.language().clone(), test_caller()).unwrap();
        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        let manifest = format!(
            "[package]\nname = \"{crate_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n"
        );
        let files = [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/demo/demo.fair",
                "# fair\nvia deliver.code { path = \"../crates/demo\" }\n",
            ),
            ("crates/demo/Cargo.toml", manifest.as_str()),
            ("crates/demo/src/lib.rs", lib_rs),
        ];
        for (rel, text) in files {
            let at = dir.join(rel);
            Disk::make_dir(at.parent().unwrap()).unwrap();
            at.write_whole(&Whole(text.to_owned())).unwrap();
        }
        let design = fair_project::Folder::read(&dir.join("design"), &opening).unwrap();
        let minted = design.at().unwrap().design().minted(None).unwrap();
        if let Some(Some(ids)) = minted.files().get(&fair_base::TextFile::Ids) {
            let ids_path = dir.join("design/meta/ids.tsv");
            Disk::make_dir(ids_path.parent().unwrap()).unwrap();
            ids_path.write_whole(&Whole::printed(ids)).unwrap();
        }
        let git = |args: &[&str]| {
            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(dir).args(args);
            for (k, v) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
                cmd.env(format!("GIT_AUTHOR_{k}"), v);
                cmd.env(format!("GIT_COMMITTER_{k}"), v);
            }
            let end = Processes
                .wait(Run::new(cmd, Duration::from_secs(30)))
                .unwrap();
            assert!(end.succeeded(), "git {args:?}: {}", end.printed().err());
        };
        git(&["init", "--quiet", "-b", "main"]);
        git(&["add", "--all"]);
        git(&["commit", "--quiet", "-m", "Start"]);
        let repo = Repository::open(dir, &opening).unwrap();
        let head = repo.head().unwrap();
        let snap = repo.at(&ReadCommit::from(head.clone())).unwrap();
        let deliv_key = snap
            .design()
            .unwrap()
            .deliverables()
            .iter()
            .next()
            .unwrap()
            .key;
        (scratch, in_use, repo, head, deliv_key)
    }

    fn commit_lib_rs(scratch: &Scratch, repo: &Repository, lib_rs: &str) -> ViewCommit {
        let dir = scratch.path();
        dir.join("crates/demo/src/lib.rs")
            .write_whole(&Whole(lib_rs.to_owned()))
            .unwrap();
        let git = |args: &[&str]| {
            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(dir).args(args);
            for (k, v) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
                cmd.env(format!("GIT_AUTHOR_{k}"), v);
                cmd.env(format!("GIT_COMMITTER_{k}"), v);
            }
            let end = Processes
                .wait(Run::new(cmd, Duration::from_secs(30)))
                .unwrap();
            assert!(end.succeeded(), "git {args:?}: {}", end.printed().err());
        };
        git(&["add", "crates/demo/src/lib.rs"]);
        git(&["commit", "--quiet", "-m", "Update lib.rs"]);
        repo.head().unwrap()
    }

    fn run_one_check(checks: &Checks, ask: &CheckAsk, run_id: u64) -> CheckResult {
        let (tx, rx) = mpsc::channel();
        checks.start(
            ask,
            RunNumber::from(run_id),
            Hear::new(move |r| {
                let _ = tx.send(r);
            }),
        );
        rx.recv_timeout(Duration::from_secs(60)).unwrap()
    }

    #[test]
    fn a_check_that_builds_marks_the_shared_target_as_a_cache() {
        struct PassingRunner;
        impl Runner for PassingRunner {
            fn wait(&self, _run: Run) -> Result<End, OsError> {
                Ok(End::fake(
                    By::Exit(Exit::Code(0)),
                    Printed::fake(Emitted::empty(), Emitted::empty()),
                ))
            }
            fn detach(&self, _run: Run) -> Result<(), OsError> {
                Ok(())
            }
        }

        let (_scratch, repo, head) = git_repo(&[(
            "design/project.fair",
            "# fair 1.0\ndeliver.check build { program = \"cargo\", args = [\"check\"] }\n",
        )]);
        let in_use = Arc::new(InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap());
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(PassingRunner),
        );
        let on = CheckOn::commit(&repo, &head).unwrap();
        let ask = on
            .ask(CheckCall::read("build", Vec::new()).unwrap())
            .unwrap();
        assert!(run_one_check(&checks, &ask, 1).outcome().passed());

        let tag = Disk::read::<Whole>(&Pool::of(&repo).target().join("CACHEDIR.TAG"))
            .expect("read the tag")
            .present()
            .unwrap()
            .expect("the tag is there");
        assert!(
            tag.0
                .starts_with("Signature: 8a477f597d28d172789f06886806bc55")
        );
        let _ = checks.end();
    }

    /// The text of the demo crate's `src/lib.rs` in the slot `run` works in.
    fn demo_lib(run: &Run) -> String {
        let lib = (run.command().get_current_dir().unwrap()).join("src/lib.rs");
        let read = Disk::read::<Whole>(&lib).unwrap();
        read.present().unwrap().unwrap().0
    }

    /// Cargo passes whatever rustdoc made of a link it could not resolve, and leaves the page.
    #[test]
    fn doc_of_fails_on_unresolved_html_bracket_links_and_passes_when_clean() {
        let lib = |pair: &str| {
            format!("/// Formats a {pair} pair.\npub fn describe() -> usize {{\n    1\n}}\n")
        };
        let (scratch, in_use, repo, head, deliv) =
            cargo_crate_repo("demo-crate", &lib("[`NodeKey, RepoPath`]"));
        let documents = Scripted::new(|run| {
            let pair = if demo_lib(run).contains("[`") {
                "[<code>NodeKey, RepoPath</code>]"
            } else {
                "<code>NodeKey, RepoPath</code>"
            };
            let mut set = run.command().get_envs();
            let target = set.find_map(|(key, dir)| (key == "CARGO_TARGET_DIR").then_some(dir)?);
            let docs = Path::new(target.unwrap()).join("doc");
            // The pages of another crate would let a link to it resolve, so none is left from the run before.
            assert!(!Disk::is_folder(&docs));
            Disk::make_dir(&docs.join("other_crate")).unwrap();
            let pages = docs.join("demo_crate");
            Disk::make_dir(&pages).unwrap();
            let page = format!(
                "<a class=\"src\" href=\"../src/demo_crate/lib.rs.html#2-4\">Source</a>\
                 <div class=\"docblock\"><p>Formats a {pair} pair.</p></div>"
            );
            (pages.join("fn.describe.html").write_whole(&Whole(page))).unwrap();
            Ok(End::fake(
                By::Exit(Exit::Code(0)),
                Printed::fake(Emitted::empty(), Emitted::empty()),
            ))
        });
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(documents),
        );

        let on_broken = CheckOn::commit(&repo, &head).unwrap();
        let ask_broken = on_broken.doc_of(deliv).expect("doc_of ask");
        let res_broken = run_one_check(&checks, &ask_broken, 1);
        assert!(
            !res_broken.outcome().passed(),
            "unresolved `[<code>...</code>]` in crate HTML must fail doc_of even when rustdoc exits 0"
        );
        let printed = fair_base::Plainly(&res_broken.excerpt()).to_string();
        assert!(
            printed.contains("doc/demo_crate/") && printed.contains("[`NodeKey, RepoPath`]"),
            "diagnostic should name crate HTML path and unresolved token, got:\n{printed}"
        );
        let expected_src: RepoPath = "crates/demo/src/lib.rs".parse().unwrap();
        let failing = CheckResult::failing(
            std::slice::from_ref(&res_broken),
            |p: &RepoPath| p == &expected_src,
            |_| false,
        );
        assert!(
            failing.paths().contains(&expected_src),
            "HTML bracket failure should map to source RepoPath `{expected_src}`, got: {:?}",
            failing.paths()
        );

        let head2 = commit_lib_rs(&scratch, &repo, &lib("`NodeKey, RepoPath`"));
        let on_clean = CheckOn::commit(&repo, &head2).unwrap();
        let ask_clean = on_clean.doc_of(deliv).expect("clean doc_of ask");
        let res_clean = run_one_check(&checks, &ask_clean, 2);
        assert!(
            res_clean.outcome().passed(),
            "clean crate docs must pass doc_of, got:\n{}",
            fair_base::Plainly(&res_clean.excerpt())
        );
        let _ = checks.end();
    }

    #[test]
    fn doctest_of_runs_the_crates_doctests_and_ends_as_they_do() {
        let lib = |doubled: u8| {
            format!(
                "/// ```\n/// assert_eq!(demo_doc::double(2), {doubled});\n/// ```\npub fn double(n: i64) -> i64 {{\n    n * 2\n}}\n"
            )
        };
        let (scratch, in_use, repo, head, deliv) = cargo_crate_repo("demo-doc", &lib(5));
        let doctests = Arc::new(Scripted::new(|run| {
            let holds = demo_lib(run).contains("double(2), 4");
            Ok(End::fake(
                By::Exit(Exit::Code(if holds { 0 } else { 101 })),
                Printed::fake(Emitted::empty(), Emitted::empty()),
            ))
        }));
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            doctests.clone(),
        );
        let good = commit_lib_rs(&scratch, &repo, &lib(4));
        for (run, (commit, holds)) in (1..).zip([(head, false), (good, true)]) {
            let on = CheckOn::commit(&repo, &commit).unwrap();
            let ask = on.doctest_of(deliv).expect("doctest_of ask");
            let ended = run_one_check(&checks, &ask, run);
            assert_eq!(ended.outcome().passed(), holds);
        }
        for args in doctests.given(|run, _| -> Vec<_> {
            run.command().get_args().map(OsStr::to_os_string).collect()
        }) {
            assert_eq!(args, ["test", "--doc", "-p", "demo-doc"]);
        }
        let _ = checks.end();
    }

    #[test]
    fn doc_html_scanner_handles_missing_dir_intervals_pre_blocks_and_multi_class_src() {
        struct FakeEmptyDocRunner;
        impl Runner for FakeEmptyDocRunner {
            fn wait(&self, _run: Run) -> Result<End, OsError> {
                Ok(End::fake(
                    By::Exit(Exit::Code(0)),
                    Printed::fake(Emitted::empty(), Emitted::empty()),
                ))
            }
            fn detach(&self, _run: Run) -> Result<(), OsError> {
                Ok(())
            }
        }

        let (_scratch, in_use, repo, head, deliv) =
            cargo_crate_repo("demo-scan", "pub fn ok() {}\n");
        let on = CheckOn::commit(&repo, &head).unwrap();
        let ask = on.doc_of(deliv).expect("doc_of ask");

        // 1. Missing/empty doc HTML dir produces NoVerdict::Unrun (never silently passes).
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(FakeEmptyDocRunner),
        );
        let missing_res = run_one_check(&checks, &ask, 1);
        assert_eq!(
            missing_res.outcome().no_verdict(),
            Some(NoVerdict::Unrun),
            "empty or missing doc dir must return NoVerdict::Unrun, got: {:?}",
            missing_res.outcome()
        );
        let _ = checks.end();

        // 2. Unit tests on HTML parser and scanner directly.
        let crates = vec!["demo_scan".to_owned()];
        let interval_html =
            "<p>Half-open range [<code>begin</code>, <code>end</code>) is valid.</p>";
        assert_eq!(UnresolvedDocLinks::scan(interval_html, &crates), []);

        let pre_html =
            "<pre class=\"rust\"><code>// example [<code>Foo</code>]</code></pre><p>clean</p>";
        assert_eq!(UnresolvedDocLinks::scan(pre_html, &crates), []);

        // A module's table repeats the first words of each item, an item of another crate among them.
        let broken_html = "<a class=\"src rightside\" href=\"../../src/demo_scan/lib.rs.html#1-5\">source</a>\
                           <p>See [<code>Foo</code>] and [<code>Bar</code>][Baz].</p>\
                           <dl class=\"item-table\"><dt>Other</dt><dd>Made by [<code>Its</code>].</dd></dl>";
        assert_eq!(
            UnresolvedDocLinks::scan(broken_html, &crates),
            [links(
                Some("../../src/demo_scan/lib.rs.html"),
                &["Foo", "Bar"]
            )]
        );
    }

    #[test]
    fn doc_html_scanner_skips_foreign_reexports_and_bounds_excerpt() {
        let (_scratch, _in_use, repo, head, deliv) =
            cargo_crate_repo("demo-scan", "pub fn ok() {}\n");
        let on = CheckOn::commit(&repo, &head).unwrap();
        let ask = on.doc_of(deliv).expect("doc_of ask");

        let fake_target = Scratch::new().unwrap();
        let fake_slot = Scratch::new().unwrap();
        let local_src = fake_slot.path().join("crates/demo/src/lib.rs");
        Disk::make_dir(local_src.parent().unwrap()).unwrap();
        local_src
            .write_whole(&Whole("pub fn ok() {}\n".to_owned()))
            .unwrap();

        let crate_doc = fake_target.path().join("doc/demo_scan");
        Disk::make_dir(&crate_doc).unwrap();
        let foreign_page = crate_doc.join("struct.Foreign.html");
        foreign_page
            .write_whole(&Whole(
                "<a class=\"src rightside\" href=\"../../src/foreign_dep/thing.rs.html#1\">src</a>\
                 <p>Unresolved [<code>ForeignMissing</code>]</p>"
                    .to_owned(),
            ))
            .unwrap();
        let scan = DocScan {
            manifest_dir: "crates/demo".to_owned(),
            crates: vec!["demo_scan".to_owned()],
        };
        assert!(
            check_doc_html_brackets(fake_target.path(), &scan, fake_slot.path(), &ask, false)
                .unwrap()
                .is_none(),
            "inlined foreign cross-crate re-export must be skipped"
        );

        // Local page with >16 KiB of failures produces an excerpt bounded to <= EXCERPT_WHOLE.
        for i in 0..300 {
            let page = crate_doc.join(format!("fn.item_{i:03}.html"));
            page.write_whole(&Whole(format!(
                "<a class=\"src rightside\" href=\"../src/demo_scan/lib.rs.html#1\">src</a>\
                 <p>Broken link [<code>MissingSymbolNumber_{i:03}_WithLongNameForSizing</code>]</p>"
            )))
            .unwrap();
        }
        let failed =
            check_doc_html_brackets(fake_target.path(), &scan, fake_slot.path(), &ask, false)
                .unwrap()
                .expect("local unresolved links must fail");
        let excerpt_text = failed.excerpt().to_string();
        assert!(
            excerpt_text.len() <= crate::check::EXCERPT_WHOLE,
            "HTML bracket failure excerpt must be bounded to <= EXCERPT_WHOLE ({}), got {}",
            crate::check::EXCERPT_WHOLE,
            excerpt_text.len()
        );
        assert!(excerpt_text.contains("bytes left out"), "{excerpt_text}");
        let expected_src: RepoPath = "crates/demo/src/lib.rs".parse().unwrap();
        let failing = CheckResult::failing(
            std::slice::from_ref(&failed),
            |p: &RepoPath| p == &expected_src,
            |_| false,
        );
        assert!(
            failing.paths().contains(&expected_src),
            "class=\"src rightside\" must resolve to {expected_src}: {:?}",
            failing.paths()
        );
    }

    #[test]
    fn doc_html_scanner_distinguishes_local_and_foreign_trait_and_blanket_docs() {
        let local = vec!["my_crate".to_owned()];
        let html = "\
<a class=\"src rightside\" href=\"../src/my_crate/lib.rs.html#1\">Source</a>\
<details class=\"toggle method-toggle\" open><summary><section id=\"method.read_by\" class=\"method trait-impl\">\
<h4 class=\"code-header\">fn read_by()</h4></section></summary>\
<div class=\"docblock\"><p>Foreign default citing [<code>Sink</code>].</p></div></details>\
<details class=\"toggle method-toggle\" open><summary><section id=\"method.read\" class=\"method trait-impl\">\
<a class=\"src rightside\" href=\"../src/my_crate/lib.rs.html#10\">Source</a>\
<h4 class=\"code-header\">fn read()</h4></section></summary>\
<div class='docblock'>Copied trait summary citing [<code>Raw</code>]. <a>Read more</a></div></details>\
<details class=\"toggle method-toggle\" open><summary><section id=\"method.dep_method\" class=\"method\">\
<h4 class=\"code-header\">pub fn dep_method()</h4></section></summary>\
<div class=\"docblock\"><p>Method through `Deref` citing [<code>DepTy</code>].</p></div></details>\
<details class=\"toggle implementors-toggle\" open><summary><section id=\"impl-DepTrait-for-Local\" class=\"impl\">\
<a class=\"src rightside\" href=\"../src/my_crate/lib.rs.html#14-17\">Source</a>\
<h3 class=\"code-header\">impl DepTrait for Local</h3>\
<div class=\"docblock\"><p>Local impl citing [<code>ImplLeak</code>].</p></div></section></summary><div class=\"impl-items\">\
<details class=\"toggle method-toggle\" open><summary><section id=\"method.req\" class=\"method trait-impl\">\
<a class=\"src rightside\" href=\"../src/my_crate/lib.rs.html#16\">Source</a>\
<h4 class=\"code-header\">fn req()</h4></section></summary>\
<div class=\"docblock\"><p>Local override citing [<code>OverrideLeak</code>].</p></div></details></div></details>\
<div id=\"blanket-implementations-list\">\
<details class=\"toggle implementors-toggle\"><summary><section id=\"impl-Blanket-for-T\" class=\"impl\">\
<h3 class=\"code-header\">impl&lt;T&gt; Blanket for T</h3></section></summary>\
<div class=\"docblock\"><p>Foreign blanket citing [<code>DepTy</code>].</p></div></details>\
<details class=\"toggle implementors-toggle\"><summary><section id=\"impl-CoreBlanket-for-T\" class=\"impl\">\
<a class=\"src rightside\" href=\"https://doc.rust-lang.org/nightly/src/core/convert/mod.rs.html#1\">Source</a>\
<h3 class=\"code-header\">impl&lt;T&gt; CoreBlanket for T</h3></section></summary>\
<div class=\"docblock\"><p>Std blanket citing [<code>CoreTy</code>].</p></div></details>\
<details class=\"toggle implementors-toggle\"><summary><section id=\"impl-LocalBlanket-for-T\" class=\"impl\">\
<a class=\"src rightside\" href=\"../src/my_crate/lib.rs.html#20\">Source</a>\
<h3 class=\"code-header\">impl&lt;T&gt; LocalBlanket for T</h3></section></summary>\
<div class=\"docblock\"><p>Local blanket citing [<code>LocalLeak</code>].</p></div></details>\
</div>";
        assert_eq!(
            UnresolvedDocLinks::scan(html, &local),
            [links(
                Some("../src/my_crate/lib.rs.html"),
                &["ImplLeak", "OverrideLeak", "LocalLeak"]
            )]
        );

        // A page with no source link (`#![doc(html_no_source)]`) must still scan local impl toggles.
        let no_source_html = "\
<details class=\"toggle implementors-toggle\"><summary><section id=\"impl-Local-for-T\" class=\"impl\">\
<h3 class=\"code-header\">impl Local</h3></section></summary>\
<div class=\"docblock\"><p>No-source local impl citing [<code>NoSourceLeak</code>].</p></div></details>";
        assert_eq!(
            UnresolvedDocLinks::scan(no_source_html, &local),
            [links(None, &["NoSourceLeak"])]
        );

        // An inlined foreign re-export page is skipped as a whole.
        let foreign_page = "\
<a class=\"src rightside\" href=\"../src/other_crate/lib.rs.html#1\">Source</a>\
<p>Foreign page citing [<code>ForeignPageLeak</code>].</p>";
        assert_eq!(UnresolvedDocLinks::scan(foreign_page, &local), []);
    }

    #[test]
    fn a_dead_doc_link_is_named_in_the_file_that_holds_it() {
        let (_scratch, _in_use, repo, head, deliv) =
            cargo_crate_repo("demo-scan", "pub fn ok() {}\n");
        let on = CheckOn::commit(&repo, &head).unwrap();
        let ask = on.doc_of(deliv).expect("doc_of ask");
        let (target, slot) = (Scratch::new().unwrap(), Scratch::new().unwrap());
        for file in ["lib.rs", "methods.rs"] {
            let file = slot.path().join("crates/demo/src").join(file);
            Disk::make_dir(file.parent().unwrap()).unwrap();
            file.write_whole(&Whole("pub fn ok() {}\n".to_owned()))
                .unwrap();
        }
        // A type of `lib.rs` whose methods are written in `methods.rs`, and a foreign impl between.
        let page = "\
<a class=\"src rightside\" href=\"../src/demo_scan/lib.rs.html#1-9\">Source</a>\
<div class=\"docblock\"><p>Its own [<code>OfType</code>].</p></div>\
<span id=\"structfield.a\" class=\"structfield section-header\"><code>a: u8</code></span>\
<div class=\"docblock\"><p>A field's [<code>OfField</code>].</p></div>\
<details class=\"toggle method-toggle\" open><summary><section id=\"method.one\" class=\"method\">\
<a class=\"src rightside\" href=\"../src/demo_scan/methods.rs.html#3-5\">Source</a>\
<h4 class=\"code-header\">pub fn one()</h4></section></summary>\
<div class=\"docblock\"><p>A method's [<code>OfMethod</code>].</p></div></details>\
<details class=\"toggle method-toggle\" open><summary><section id=\"method.two\" class=\"method\">\
<a class=\"src rightside\" href=\"../src/demo_scan/methods.rs.html#7-9\">Source</a>\
<h4 class=\"code-header\">pub fn two()</h4></section></summary>\
<div class=\"docblock\"><p>By <a href=\"https://doc.rust-lang.org/core\">core</a>, [<code>OfSecond</code>] and \
[<code>OfMethod</code>].</p></div></details>";
        let crate_doc = target.path().join("doc/demo_scan");
        Disk::make_dir(&crate_doc).unwrap();
        (crate_doc
            .join("struct.Demo.html")
            .write_whole(&Whole(page.to_owned())))
        .unwrap();
        let scan = DocScan {
            manifest_dir: "crates/demo".to_owned(),
            crates: vec!["demo_scan".to_owned()],
        };
        let failed = check_doc_html_brackets(target.path(), &scan, slot.path(), &ask, false)
            .unwrap()
            .expect("dead links fail the check");
        let said = failed.excerpt().to_string();
        for line in [
            "link(s) [`OfType`], [`OfField`], written in `crates/demo/src/lib.rs`",
            "link(s) [`OfMethod`], [`OfSecond`], written in `crates/demo/src/methods.rs`",
        ] {
            assert!(said.contains(line), "{line}: {said}");
        }
        // Where the type stands in another file than the bad docs, only the file of the docs is at fault.
        let page = page
            .replace("OfType", "")
            .replace("[<code>OfField</code>]", "u8");
        let page = page.replace("[<code></code>]", "nothing");
        (crate_doc.join("struct.Demo.html").write_whole(&Whole(page))).unwrap();
        let failed = check_doc_html_brackets(target.path(), &scan, slot.path(), &ask, false)
            .unwrap()
            .expect("a dead link fails the check");
        let failing = CheckResult::failing(&[failed], |_: &RepoPath| true, |_| false);
        let at_fault: RepoPath = "crates/demo/src/methods.rs".parse().unwrap();
        assert_eq!(failing.paths().iter().collect::<Vec<_>>(), [&at_fault]);
    }

    /// The dead links `tokens` written in the source page `href`.
    fn links(href: Option<&str>, tokens: &[&str]) -> UnresolvedDocLinks {
        UnresolvedDocLinks {
            tokens: tokens.iter().map(|&token| token.to_owned()).collect(),
            source_href: href.map(str::to_owned),
        }
    }
}
