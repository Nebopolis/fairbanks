//! The runtime of a caller whose own serving session does its tasks: it
//! starts no process, and each launch is that session taking a task.

use std::time::Duration;

use fair_base::{ModelName, Tier};

use crate::{AgentError, Backend, Launcher, Observed, PlacedLaunch, SessionId, Sessions, Usage};

/// Implements the no-op [`Backend`] used by backends that start, observe, and retire no processes.
macro_rules! impl_noop_backend {
    ($ty:ty) => {
        impl Backend for $ty {
            fn sessions(&self) -> Sessions {
                Sessions::CALLER_MADE
            }

            fn model(&self, _tier: Tier) -> Option<ModelName> {
                None
            }

            fn wake(&self, _session: &SessionId) -> Result<(), AgentError> {
                Ok(())
            }

            fn park(&self, _session: &SessionId) -> Result<(), AgentError> {
                Ok(())
            }

            fn observe(&self) -> Result<Vec<Observed>, AgentError> {
                Ok(Vec::new())
            }

            fn longest_quiet(&self) -> Option<Duration> {
                None
            }

            fn fullest_context(&self) -> Option<u64> {
                None
            }

            fn retire(&self, _session: &SessionId) -> Result<(), AgentError> {
                Ok(())
            }

            fn remove(&self, _session: &SessionId) -> Result<(), AgentError> {
                Ok(())
            }

            fn usage(&self, _session: &SessionId) -> Option<Usage> {
                None
            }

            fn why_ended(
                &self,
                _session: &SessionId,
            ) -> Result<Option<fair_base::CrateWords>, AgentError> {
                Ok(None)
            }
        }
    };
}

pub(crate) use impl_noop_backend;

/// A runtime that starts no process. Each launch is the caller's serving session taking a task, in a checkout the caller makes, on that session's own model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServingBackend;

impl_noop_backend!(ServingBackend);

impl ServingBackend {
    /// The id the caller's serving session goes by to the caller: the one session this runtime holds.
    #[must_use]
    pub fn session() -> SessionId {
        SessionId::made("serving", 0)
    }
}

impl Launcher for ServingBackend {
    fn launch(&self, _placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError> {
        Ok(ServingBackend::session())
    }
}
