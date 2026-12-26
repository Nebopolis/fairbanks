//! The runtime, the targets and the plugin this binary picks: subagents or
//! an external orchestrator, and the code, docs, and verification targets.

use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;

use fair_agent::{
    AgentError, Answered, Backend, Backends, ExternalBackend, HookAnswer, Hooked, Invalid,
    Launcher, PluginHook, SessionId, SessionName, SessionSide,
};
use fair_base::Spelt;
use fair_carry::Target;
use fair_host::Jobs;
use fair_mcp::Plugin;
use fair_os::Env;
use fair_protocol::UserDir;

use super::error::Error;
use super::told;

/// The longest tool result Claude Code keeps inline, in characters. Past its default of 50,000 it saves a result to a file, and a worker may stop reading its brief part way.
const BRIEF_INLINE: NonZeroU64 = NonZeroU64::MIN.saturating_add(199_999);

/// Environment variable set by Claude Code for the active interactive session id.
const CLAUDE_SESSION_ID_ENV: &str = "CLAUDE_CODE_SESSION_ID";

/// Rejects legacy background-worker mode while keeping `External` and `InSession` modes available.
struct NoBackgroundBackends;

impl Backends for NoBackgroundBackends {
    fn backend(&self, _main: &Path) -> Box<dyn Backend> {
        todo!()
    }

    fn launcher(&self, _main: &Path) -> Result<Box<dyn Launcher>, AgentError> {
        todo!()
    }
}

/// Interactive session identity for MCP sessions that are not externally bound via `FAIR_AGENT_SESSION_ID`.
pub(crate) struct LocalSessionSide {
    session: Option<SessionId>,
}

impl LocalSessionSide {
    /// Reads the current interactive session id from the environment when present.
    pub(crate) fn current() -> Self {
        todo!()
    }
}

impl SessionSide for LocalSessionSide {
    fn session(&self) -> Option<SessionId> {
        todo!()
    }

    fn name(&self) -> Option<SessionName> {
        todo!()
    }

    fn report(&self, _hook: PluginHook) -> Result<Hooked, AgentError> {
        todo!()
    }

    fn answered(&self, _answer: Option<HookAnswer>) -> Answered {
        todo!()
    }

    fn deliver(&self, _line: &str) -> Result<(), AgentError> {
        todo!()
    }
}

/// The jobs of a command, which says on standard error how far a long proof is.
pub(crate) fn jobs() -> Result<Arc<Jobs>, Error> {
    todo!()
}

/// The jobs of a server, which has no one reading its standard error.
pub(crate) fn serving_jobs() -> Result<Arc<Jobs>, Error> {
    todo!()
}

/// The jobs of this machine, wired to the code, docs, and verification targets.
fn wired() -> Result<Jobs, Error> {
    todo!()
}

/// The plugin over `jobs`, in `runtime`, with the inline tool-result size hint.
pub(crate) fn plugin(jobs: Arc<Jobs>, runtime: Arc<dyn SessionSide>) -> Plugin {
    todo!()
}
