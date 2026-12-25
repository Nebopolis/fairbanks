//! A runtime-neutral [`SessionSide`] that reads a worker's bound session id
//! (and optional launch name) from the environment, for sessions started by an
//! external orchestrator.

use std::io::Write as _;

use fair_base::Spelt;
use fair_os::Env;

use crate::{
    AgentError, Answered, HookAnswer, Hooked, Invalid, PluginHook, SessionId, SessionName,
    SessionSide,
};

/// Environment variable naming an externally bound worker's session id.
pub const SESSION_ID_ENV: &str = "FAIR_AGENT_SESSION_ID";

/// Environment variable naming a launched session's name (shared with Claude launches).
pub const SESSION_NAME_ENV: &str = "FAIR_AGENT_SESSION_NAME";

/// Process-side worker identity bound explicitly via [`SESSION_ID_ENV`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvSessionSide {
    session: SessionId,
    name: Option<SessionName>,
}

impl EnvSessionSide {
    /// Reads an externally bound worker identity from the process environment.
    ///
    /// Returns `Ok(None)` when [`SESSION_ID_ENV`] is unset (even when [`SESSION_NAME_ENV`]
    /// is set by a Claude launch).
    ///
    /// # Errors
    /// Returns [`AgentError`] (`Setup`) when [`SESSION_ID_ENV`] or [`SESSION_NAME_ENV`] is
    /// set to a value that fails validation, rather than silently falling back to an unbound
    /// person session.
    pub fn from_env() -> Result<Option<EnvSessionSide>, AgentError> {
        todo!()
    }

    /// Constructs an environment-style session side with an explicit worker session id.
    #[must_use]
    pub fn new(session: SessionId, name: Option<SessionName>) -> EnvSessionSide {
        todo!()
    }
}

impl SessionSide for EnvSessionSide {
    fn session(&self) -> Option<SessionId> {
        todo!()
    }

    fn name(&self) -> Option<SessionName> {
        todo!()
    }

    fn is_worker_only(&self) -> bool {
        todo!()
    }

    fn report(&self, _hook: PluginHook) -> Result<Hooked, AgentError> {
        todo!()
    }

    fn answered(&self, _answer: Option<HookAnswer>) -> Answered {
        todo!()
    }

    fn deliver(&self, line: &str) -> Result<(), AgentError> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::Duration;

    use fair_form::Whole;

    use super::*;

    #[test]
    fn explicit_env_session_side_reports_identity_and_locks_worker_only() {
        todo!()
    }

    #[test]
    fn from_env_requires_session_id_and_rejects_malformed_values() {
        todo!()
    }
}
