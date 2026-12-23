use std::time::Duration;

use fair_os::Process;

use crate::{CheckId, RunNumber};

/// Where a run stands.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CheckState {
    /// Waiting for a slot, this long.
    Queued {
        /// How long.
        waiting: Duration,
    },
    /// Running this long, against its usual time, with what its process group runs; a design check's run has no process.
    Running {
        /// How long.
        running: Duration,
        /// How long its runs usually take.
        usual: Option<Duration>,
        /// What its process group runs.
        processes: Vec<Process>,
    },
}

/// A run not yet heard. The protocol carries it in a host's status.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckStatus {
    pub(crate) run: Option<RunNumber>,
    pub(crate) check: CheckId,
    pub(crate) serves: Vec<RunNumber>,
    pub(crate) state: CheckState,
}

impl CheckStatus {
    /// The check.
    #[must_use]
    pub fn check(&self) -> &CheckId {
        &self.check
    }
}
