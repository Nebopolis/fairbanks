//! The traits a runtime implements: the backend that tends a repository's
//! sessions, the launcher that also starts them, the runtime as the caller's
//! jobs reach it, and the runtime as a process of one of its sessions sees it.

use std::path::Path;
use std::time::Duration;

use fair_base::{ModelName, Tier};

use crate::{
    AgentError, Answered, HookAnswer, Hooked, Observed, PlacedLaunch, PluginHook, SessionId,
    SessionName, Sessions, Usage,
};

/// Tends the sessions a runtime runs for one repository, whose main root it was made for.
pub trait Backend: Send + Sync {
    /// Where the runtime makes its own sessions' worktrees, or whether the caller makes every checkout.
    fn sessions(&self) -> Sessions;

    /// The model the runtime runs for `tier`, or `None` when it does not choose one.
    fn model(&self, tier: Tier) -> Option<ModelName>;

    /// Makes sure an idle session runs, so it hears the caller's feed; a parked one starts again under its own id, from its saved conversation.
    ///
    /// # Errors
    /// The session is unknown to the runtime, or does not start again.
    fn wake(&self, session: &SessionId) -> Result<(), AgentError>;

    /// Stops a session and keeps its conversation and worktree, so `wake` starts it again; a session may park itself.
    ///
    /// # Errors
    /// The session is unknown to the runtime, or the stop cannot be asked for.
    fn park(&self, session: &SessionId) -> Result<(), AgentError>;

    /// The state of every session the runtime runs.
    ///
    /// # Errors
    /// The runtime cannot list its sessions.
    fn observe(&self) -> Result<Vec<Observed>, AgentError>;

    /// The longest a working session of this runtime may show no progress in its usage while it is healthy, such as through its longest tool call; none when the runtime cannot measure a session's progress.
    fn longest_quiet(&self) -> Option<Duration>;

    /// The fullest a session's context may be, in the tokens of [`crate::Usage::context`], for it to take a new task; none when the runtime cannot measure a session's context.
    fn fullest_context(&self) -> Option<u64>;

    /// Whether a session whose usage reads `usage` is too full to take a new task: its context is past [`Backend::fullest_context`], and never where the runtime states none.
    fn too_full(&self, usage: Usage) -> bool {
        self.fullest_context()
            .is_some_and(|fullest| usage.context > fullest)
    }

    /// Stops a session for good, and returns once it stopped; a session the runtime does not list has. Its worktree stays until `remove`, so the caller can clean it first.
    ///
    /// # Errors
    /// The stop cannot be asked for.
    fn retire(&self, session: &SessionId) -> Result<(), AgentError>;

    /// Removes a retired session and what the runtime keeps for it, the marks of directories no session needs among them.
    ///
    /// # Errors
    /// The runtime still lists the session and refuses to remove it.
    fn remove(&self, session: &SessionId) -> Result<(), AgentError>;

    /// Forgets the trust mark of a finished job's checkout directory `dir` when no active session lists it.
    ///
    /// # Errors
    /// The runtime cannot list its sessions or update its login config.
    fn forget(&self, dir: &Path) -> Result<(), AgentError> {
        let _ = dir;
        Ok(())
    }

    /// The tokens a session has used so far, or `None` when the runtime cannot tell.
    fn usage(&self, session: &SessionId) -> Option<Usage>;

    /// Why the ended session `session` ended, in the runtime's own words, or `None` when the runtime says nothing of it.
    ///
    /// # Errors
    /// The runtime's listing failed, or it holds a record of the session that does not read.
    fn why_ended(&self, session: &SessionId) -> Result<Option<fair_base::CrateWords>, AgentError>;
}

/// A backend that also starts sessions, each connected to the caller's tool server, which the runtime read as the launcher was made. A caller starts a session through [`Placing::start`](crate::Placing::start) from `placing`, which places the launch by this launcher's own [`Backend::sessions`].
pub trait Launcher: Backend {
    /// Starts the session `placed` asks for where its [`crate::Workdir`] says, and gives the id its runtime gave it.
    ///
    /// # Errors
    /// [`AgentError::unrecorded`] (tested with [`AgentError::is_unrecorded`]) when the session may run and its id was not learned, so [`Backend::observe`] lists it under its launch name; any other when it did not start.
    fn launch(&self, placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError>;
}

/// An agent runtime as a caller's jobs reach it: the backend of each repository whose sessions it runs, and the launcher of each it starts sessions for.
pub trait Backends: Send + Sync {
    /// The backend that tends sessions for the repository whose main root is `main`.
    fn backend(&self, main: &Path) -> Box<dyn Backend>;

    /// The launcher that starts and tends sessions for the repository whose main root is `main`.
    ///
    /// # Errors
    /// [`AgentError::setup`]: the runtime cannot start sessions from this process, such as one it cannot connect to the caller's tool server.
    fn launcher(&self, main: &Path) -> Result<Box<dyn Launcher>, AgentError>;
}

/// The runtime as a process of one of its sessions sees it: the session it runs in, what the runtime's hooks report, and how the runtime reads an answer.
pub trait SessionSide: Send + Sync {
    /// The session this process runs in, by the id its runtime gave at launch, which is who the session is to its caller.
    fn session(&self) -> Option<SessionId>;

    /// The name [`Launcher::launch`] gave this process's session. A runtime hands it to every process of every session it launched, from the session's first, so `Some` means a caller launched the session and `None` means no caller did.
    fn name(&self) -> Option<SessionName>;

    /// Whether this process is locked strictly to a bound worker identity and may never fall back to person or orchestrator roles.
    fn is_worker_only(&self) -> bool {
        false
    }

    /// What the plugin's hook `hook` reports: the runtime reads the hook's standard input into its own form.
    ///
    /// # Errors
    /// [`AgentError::invalid`]: the hook's input does not read as the runtime's, or does not read.
    fn report(&self, hook: PluginHook) -> Result<Hooked, AgentError>;

    /// `answer`, or no answer, to a hook of the runtime's, in the form the runtime reads.
    fn answered(&self, answer: Option<HookAnswer>) -> Answered;

    /// Delivers one rendered feed line to this process's session, which has it once this returns.
    ///
    /// # Errors
    /// The runtime's delivery channel failed or closed, or the session has none.
    fn deliver(&self, line: &str) -> Result<(), AgentError>;

    /// Keeps the feed process alive after its feed loop returns, for a runtime whose feed exits only when the session ends.
    fn hold_feed(&self) {}
}
