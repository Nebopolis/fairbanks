//! The backend for a host driven by an external orchestrator: the host
//! opens work slots and owns every slot worktree, while the external
//! orchestrator launches, runs, and retires sessions out of band.

use std::time::Duration;

use fair_base::{ModelName, Tier};

use crate::serving::impl_noop_backend;
use crate::{AgentError, Backend, Launcher, Observed, PlacedLaunch, SessionId, Sessions, Usage};

/// A backend that starts, observes, and retires no processes. The host
/// manages `.fairbanks/clones/fair-<job>-<slot>` worktrees itself and exposes
/// open slots for an external orchestrator to bind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExternalBackend;

impl_noop_backend!(ExternalBackend);

impl ExternalBackend {
    /// Mints a deterministic session id for an externally bound worker slot.
    #[must_use]
    pub fn session(seq: u64) -> SessionId {
        SessionId::made("ext", u128::from(seq))
    }

    /// Refuses a session whose id [`ExternalBackend::session`] never made, such as one a runtime with processes of its own started.
    fn known(session: &SessionId) -> Result<(), AgentError> {
        let seq = (session.as_str().strip_prefix("ext-"))
            .and_then(|seq| u64::from_str_radix(seq, 16).ok());
        if seq.is_some_and(|seq| *session == ExternalBackend::session(seq)) {
            Ok(())
        } else {
            Err(AgentError::not_found(session.clone()))
        }
    }
}

impl Launcher for ExternalBackend {
    fn launch(&self, _placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError> {
        Err(AgentError::runtime(fair_base::said!(
            "external backend does not launch sessions; bind slots through the host protocol"
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::{Access, Launch, SessionName};

    use super::*;

    #[test]
    fn external_backend_uses_caller_owned_worktrees_and_refuses_launch() {
        let backend = ExternalBackend;
        let name: SessionName = "s0".parse().unwrap();
        let workplace = backend.sessions().place(&name, Access::EditsWorktree);
        assert_eq!(
            workplace.resolve_worktree(false, |_| "runtime", || "caller"),
            Some("caller")
        );
        assert!(backend.model(Tier::STRONG).is_none());
        assert_eq!(backend.observe().unwrap(), Vec::new());

        let launch = Launch::new(name, Access::EditsWorktree, Vec::new(), None, None);
        let launcher: &dyn Launcher = &backend;
        let err = launcher
            .placing(&launch)
            .start(PathBuf::from("/tmp"))
            .unwrap_err();
        assert!(err.to_string().contains("external backend"));
    }
}
