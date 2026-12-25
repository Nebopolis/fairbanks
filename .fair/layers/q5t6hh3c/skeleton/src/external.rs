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
        todo!()
    }

    /// Refuses a session whose id [`ExternalBackend::session`] never made, such as one a runtime with processes of its own started.
    fn known(session: &SessionId) -> Result<(), AgentError> {
        todo!()
    }
}

impl Launcher for ExternalBackend {
    fn launch(&self, _placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::{Access, Launch, SessionName};

    use super::*;

    #[test]
    fn external_backend_uses_caller_owned_worktrees_and_refuses_launch() {
        todo!()
    }
}
