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
use super::{kept, told};

/// The longest tool result Claude Code keeps inline, in characters. Past its default of 50,000 it saves a result to a file, and a worker may stop reading its brief part way.
const BRIEF_INLINE: NonZeroU64 = NonZeroU64::MIN.saturating_add(199_999);

/// Environment variable set by Claude Code for the active interactive session id.
const CLAUDE_SESSION_ID_ENV: &str = "CLAUDE_CODE_SESSION_ID";

/// Rejects legacy background-worker mode while keeping `External` and `InSession` modes available.
struct NoBackgroundBackends;

impl Backends for NoBackgroundBackends {
    fn backend(&self, _main: &Path) -> Box<dyn Backend> {
        Box::new(ExternalBackend)
    }

    fn launcher(&self, _main: &Path) -> Result<Box<dyn Launcher>, AgentError> {
        Err(AgentError::setup(fair_base::said!(
            "background worker mode is not included in this build; start in `external` mode (work-subagents), configure an `orchestrator`, or use `in_session` mode"
        )))
    }
}

/// Interactive session identity for MCP sessions that are not externally bound via `FAIR_AGENT_SESSION_ID`.
pub(crate) struct LocalSessionSide {
    session: Option<SessionId>,
}

impl LocalSessionSide {
    /// Reads the current interactive session id from the environment when present.
    pub(crate) fn current() -> Self {
        let session = Env::read::<Spelt<SessionId>>(CLAUDE_SESSION_ID_ENV)
            .present()
            .ok()
            .flatten()
            .map(Spelt::into_inner);
        Self { session }
    }
}

impl SessionSide for LocalSessionSide {
    fn session(&self) -> Option<SessionId> {
        self.session.clone()
    }

    fn name(&self) -> Option<SessionName> {
        None
    }

    fn report(&self, _hook: PluginHook) -> Result<Hooked, AgentError> {
        Err(AgentError::invalid(Invalid::Hook(fair_base::said!(
            "runtime hooks are not used by this build"
        ))))
    }

    fn answered(&self, _answer: Option<HookAnswer>) -> Answered {
        Answered::default()
    }

    fn deliver(&self, _line: &str) -> Result<(), AgentError> {
        Err(AgentError::runtime(fair_base::said!(
            "this session has no channel that takes a feed line"
        )))
    }
}

/// The jobs of a command, which says on standard error how far a long proof is.
pub(crate) fn jobs() -> Result<Arc<Jobs>, Error> {
    Ok(Arc::new(wired()?.deciding_by(told::goals)))
}

/// The jobs of a server, which has no one reading its standard error.
pub(crate) fn serving_jobs() -> Result<Arc<Jobs>, Error> {
    Ok(Arc::new(wired()?))
}

/// The jobs of this machine, wired to the code, docs, and verification targets, whose checks start from the ones kept for this user.
fn wired() -> Result<Jobs, Error> {
    let targets: Vec<Box<dyn Target>> = vec![
        Box::new(fair_target_code::Code),
        Box::new(fair_target_docs::Docs),
        Box::new(fair_target_design::Design),
        Box::new(fair_target_verify::Verify),
    ];
    let jobs = Jobs::new(Arc::new(NoBackgroundBackends), &targets)?;
    Ok(match kept::checks() {
        Some(kept) => jobs.keeping_checks(kept),
        None => jobs,
    })
}

/// The plugin over `jobs`, in `runtime`, with the inline tool-result size hint.
pub(crate) fn plugin(jobs: Arc<Jobs>, runtime: Arc<dyn SessionSide>) -> Plugin {
    Plugin::new(
        runtime,
        UserDir::current(),
        jobs,
        fair_base::said!(
            "Use `mode: \"external\"` with the `work-subagents` skill, or configure `orchestrator` in local.toml."
        ),
    )
    .with_inline_result_chars(BRIEF_INLINE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_with_no_channel_refuses_a_feed_line() {
        let side = LocalSessionSide { session: None };
        assert!(side.deliver("c3 landed").is_err());
    }
}
