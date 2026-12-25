//! A runtime for a caller's tests: it starts nothing, records every call,
//! and reports the states a test sets.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use fair_base::{BranchName, ModelName, Tier};

use crate::{
    Access, AgentError, Answered, Backend, Backends, HookAnswer, Hooked, Invalid, Launch, Launcher,
    Limit, Location, Observed, PlacedLaunch, PluginHook, SessionId, SessionName, SessionSide,
    SessionState, Sessions, Usage, Workdir, Worktrees,
};

/// A runtime that starts nothing and records every call. Clones share one record, so a test keeps a clone after handing one to the caller; each clone keeps the main root [`Fake::at`] gave it. Its sessions are its own. Those that work in a worktree of their own make it under `.fake/worktrees`, on a branch of `fake-` and the session's name, which a test makes in their place; with [`Fake::in_caller_worktrees`] they work in checkouts the caller makes.
#[derive(Clone, Debug, Default)]
pub struct Fake {
    record: Arc<Mutex<Record>>,
    root: PathBuf,
    /// The caller makes every session's checkout.
    caller_made: bool,
}

#[derive(Debug, Default)]
struct Record {
    launched: Vec<(SessionId, Launch, Workdir)>,
    woken: Vec<SessionId>,
    /// Stopped sessions a wake started again.
    resumed: Vec<SessionId>,
    /// Sessions removed after their retire.
    removed: Vec<SessionId>,
    /// Directories forgotten at job finish.
    forgotten: Vec<PathBuf>,
    /// Each session the fake knows, with its state.
    states: BTreeMap<SessionId, SessionState>,
    /// The runtime's words for each session that failed with a reason.
    why: BTreeMap<SessionId, fair_base::CrateWords>,
    /// The usage of each session a test said made progress; the rest read none.
    usage: BTreeMap<SessionId, Usage>,
    /// The usage limit each session's latest turn ended on, as a test said.
    limits: BTreeMap<SessionId, Limit>,
    /// The longest a working session may show no progress, once a test makes the fake measure progress.
    quiet: Option<Duration>,
    /// The fullest a session's context may be to take a new task, once a test bounds it.
    fullest: Option<u64>,
}

impl Record {
    /// The state of `session`, which the fake must know.
    fn known(&mut self, session: &SessionId) -> Result<&mut SessionState, AgentError> {
        todo!()
    }
}

impl Fake {
    /// A runtime with no sessions.
    #[must_use]
    pub fn new() -> Fake {
        todo!()
    }

    /// This fake, sharing its record, with its worktrees under the main root `main`.
    #[must_use]
    pub fn at(&self, main: &Path) -> Fake {
        todo!()
    }

    /// This fake, sharing its record, whose sessions work in checkouts the caller makes, as a runtime whose sessions run in the caller's clones does.
    #[must_use]
    pub fn in_caller_worktrees(&self) -> Fake {
        todo!()
    }

    fn with<T>(&self, f: impl FnOnce(&mut Record) -> T) -> T {
        todo!()
    }

    /// Every launch so far, with the id it returned and where the fake placed it.
    #[must_use]
    pub fn launched(&self) -> Vec<(SessionId, Launch, Workdir)> {
        todo!()
    }

    /// Every launch so far of a session of `access`, with the id it returned and where the fake placed it.
    #[must_use]
    pub fn launched_as(&self, access: Access) -> Vec<(SessionId, Launch, Workdir)> {
        todo!()
    }

    /// Every session woken so far, once per wake; the lines it heard went on the caller's feed.
    #[must_use]
    pub fn woken(&self) -> Vec<SessionId> {
        todo!()
    }

    /// Every stopped session a wake started again so far.
    #[must_use]
    pub fn resumed(&self) -> Vec<SessionId> {
        todo!()
    }

    /// Every session removed so far.
    #[must_use]
    pub fn removed(&self) -> Vec<SessionId> {
        todo!()
    }

    /// Every directory forgotten so far.
    #[must_use]
    pub fn forgotten(&self) -> Vec<PathBuf> {
        todo!()
    }

    /// Sets the state `observe` reports for a session.
    pub fn set_state(&self, session: &SessionId, state: SessionState) {
        todo!()
    }

    /// Ends a session as failed, as its runtime would, with `why` in the runtime's words, which `why_ended` then gives.
    pub fn fail(&self, session: &SessionId, why: fair_base::CrateWords) {
        todo!()
    }

    /// Makes the fake a runtime that measures its sessions' progress, whose working sessions may show none for `quiet`.
    pub fn measure_progress(&self, quiet: Duration) {
        todo!()
    }

    /// Says `session` made progress: its usage moves.
    pub fn progress(&self, session: &SessionId) {
        todo!()
    }

    /// Makes the fake a runtime that measures its sessions' context, whose sessions take a new task while their context is at most `tokens`.
    pub fn bound_context(&self, tokens: u64) {
        todo!()
    }

    /// Says `session`'s context holds `tokens`.
    pub fn fill(&self, session: &SessionId, tokens: u64) {
        todo!()
    }

    /// Says `session`'s latest turn ended on `limit`, or with none on no limit, as a turn that replied only with its login's limit, or a later turn, would.
    pub fn limit(&self, session: &SessionId, limit: Option<Limit>) {
        todo!()
    }

    /// Forgets a session, as when it went away outside the caller, so waking or parking it fails.
    pub fn lose(&self, session: &SessionId) {
        todo!()
    }
}

impl Backends for Fake {
    /// The fake, with its worktrees under `main`.
    fn backend(&self, main: &Path) -> Box<dyn Backend> {
        todo!()
    }

    fn launcher(&self, main: &Path) -> Result<Box<dyn Launcher>, AgentError> {
        todo!()
    }
}

impl Launcher for Fake {
    fn launch(&self, placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError> {
        todo!()
    }
}

/// Where the fake's sessions' worktrees lie, each in `folder`.
#[derive(Debug)]
struct FakeWorktrees {
    folder: PathBuf,
}

impl Worktrees for FakeWorktrees {
    fn folder(&self) -> &Path {
        todo!()
    }

    fn branch(&self, name: &SessionName) -> BranchName {
        todo!()
    }

    fn ignore(&self) -> Option<fair_base::RepoDir> {
        todo!()
    }
}

impl Backend for Fake {
    fn sessions(&self) -> Sessions {
        todo!()
    }

    fn model(&self, tier: Tier) -> Option<ModelName> {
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

/// A fake process-side runtime for tests: reports the configured session id, launch name, and hook replacement flag, and records every feed line delivered through [`SessionSide::deliver`].
#[derive(Clone, Debug, Default)]
pub struct FakeSession {
    session: Option<SessionId>,
    name: Option<SessionName>,
    replaced: bool,
    delivered: Arc<Mutex<Vec<String>>>,
}

impl FakeSession {
    /// A fake session side with the given `session` id and launch `name`.
    #[must_use]
    pub fn new(session: Option<SessionId>, name: Option<SessionName>) -> FakeSession {
        todo!()
    }

    /// Marks whether a session-end hook reports that the session was replaced (such as `/clear`).
    #[must_use]
    pub fn replaced(mut self, replaced: bool) -> FakeSession {
        todo!()
    }

    /// Every feed line delivered to this session so far, in order.
    #[must_use]
    pub fn delivered(&self) -> Vec<String> {
        todo!()
    }
}

impl SessionSide for FakeSession {
    fn session(&self) -> Option<SessionId> {
        todo!()
    }

    fn name(&self) -> Option<SessionName> {
        todo!()
    }

    fn report(&self, hook: PluginHook) -> Result<Hooked, AgentError> {
        todo!()
    }

    fn answered(&self, answer: Option<HookAnswer>) -> Answered {
        todo!()
    }

    fn deliver(&self, line: &str) -> Result<(), AgentError> {
        todo!()
    }
}
