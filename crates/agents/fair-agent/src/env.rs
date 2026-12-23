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
        let Some(session) = Env::read::<Spelt<SessionId>>(SESSION_ID_ENV)
            .present()
            .map_err(|fault| {
                AgentError::setup(fair_base::said!(&format!("{SESSION_ID_ENV}: {fault}")))
            })?
            .map(Spelt::into_inner)
        else {
            return Ok(None);
        };
        let name = Env::read::<Spelt<SessionName>>(SESSION_NAME_ENV)
            .present()
            .map_err(|fault| {
                AgentError::setup(fair_base::said!(&format!("{SESSION_NAME_ENV}: {fault}")))
            })?
            .map(Spelt::into_inner);
        Ok(Some(EnvSessionSide { session, name }))
    }

    /// Constructs an environment-style session side with an explicit worker session id.
    #[must_use]
    pub fn new(session: SessionId, name: Option<SessionName>) -> EnvSessionSide {
        EnvSessionSide { session, name }
    }
}

impl SessionSide for EnvSessionSide {
    fn session(&self) -> Option<SessionId> {
        Some(self.session.clone())
    }

    fn name(&self) -> Option<SessionName> {
        self.name.clone()
    }

    fn is_worker_only(&self) -> bool {
        true
    }

    fn report(&self, _hook: PluginHook) -> Result<Hooked, AgentError> {
        Err(AgentError::invalid(Invalid::Hook(fair_base::said!(
            "env-bound sessions do not handle runtime hooks"
        ))))
    }

    fn answered(&self, _answer: Option<HookAnswer>) -> Answered {
        Answered::default()
    }

    fn deliver(&self, line: &str) -> Result<(), AgentError> {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{line}")
            .and_then(|()| out.flush())
            .map_err(|err| AgentError::runtime(fair_base::said!(&err.to_string())))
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
        let id: SessionId = "ext-s0-1".parse().unwrap();
        let name: SessionName = "s0".parse().unwrap();
        let bound = EnvSessionSide::new(id.clone(), Some(name.clone()));
        assert!(bound.is_worker_only());
        assert_eq!(bound.session(), Some(id));
        assert_eq!(bound.name(), Some(name));
        assert!(bound.report("stop".parse().unwrap()).is_err());
        assert_eq!(bound.answered(None), Answered::default());
    }

    #[test]
    fn from_env_requires_session_id_and_rejects_malformed_values() {
        const MODE: &str = "FAIR_TEST_ENV_SESSION_SIDE_MODE";
        if let Some(Whole(mode)) = Env::read::<Whole>(MODE).present().unwrap() {
            match mode.as_str() {
                "name_only" => assert_eq!(EnvSessionSide::from_env().unwrap(), None),
                "bad_id" => assert!(EnvSessionSide::from_env().is_err()),
                "valid" => {
                    let side = EnvSessionSide::from_env().unwrap().expect("configured");
                    assert!(side.is_worker_only());
                    assert_eq!(side.session().unwrap().as_str(), "ext-42");
                    assert_eq!(side.name().unwrap().as_str(), "s0");
                }
                other => panic!("unexpected mode {other}"),
            }
            return;
        }

        let exe = fair_os::Program::this().unwrap();
        for (mode, id, name) in [
            ("name_only", None, Some("fair-abc-s0")),
            ("bad_id", Some("bad id with spaces"), None),
            ("valid", Some("ext-42"), Some("s0")),
        ] {
            let mut cmd = Command::new(exe.path());
            cmd.args([
                "--exact",
                "env::tests::from_env_requires_session_id_and_rejects_malformed_values",
                "--nocapture",
            ])
            .env(MODE, mode)
            .env_remove(SESSION_ID_ENV)
            .env_remove(SESSION_NAME_ENV);
            if let Some(id) = id {
                cmd.env(SESSION_ID_ENV, id);
            }
            if let Some(name) = name {
                cmd.env(SESSION_NAME_ENV, name);
            }
            let end = fair_os::Runner::wait(
                &fair_os::Processes,
                fair_os::Run::new(cmd, Duration::from_secs(15)),
            )
            .unwrap();
            assert!(end.by().verdict().passed(), "{mode}: {end}");
        }
    }
}
