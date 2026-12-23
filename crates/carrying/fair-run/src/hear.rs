use serde::{Deserialize, Serialize};

use crate::CheckResult;

/// The number an asker gives a run, the number of the call that first asked, which its status, its stop and a stuck event name it by.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    fair_base::Leaf,
)]
#[serde(transparent)]
pub struct RunNumber(u64);

impl From<u64> for RunNumber {
    fn from(number: u64) -> RunNumber {
        RunNumber(number)
    }
}

/// A run is named by its number, as its token crosses.
impl fair_base::Word for RunNumber {
    fn word(&self) -> impl std::fmt::Display + '_ {
        self.0
    }
}

impl std::fmt::Display for RunNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Who hears a run's result, once, on the thread that ran it. Dropped unheard once a start took it, as when its run's thread fails, it hears that the run gave no verdict.
pub struct Hear {
    hear: Option<Box<dyn FnOnce(CheckResult) + Send>>,
    /// What it hears when it is dropped unheard, once a start took it.
    unheard: Option<CheckResult>,
}

impl Hear {
    /// The hearer `hear`.
    #[must_use]
    pub fn new(hear: impl FnOnce(CheckResult) + Send + 'static) -> Hear {
        Hear {
            hear: Some(Box::new(hear)),
            unheard: None,
        }
    }

    /// It, hearing `unheard` if it is dropped before it hears.
    pub(crate) fn bound(mut self, unheard: CheckResult) -> Hear {
        self.unheard = Some(unheard);
        self
    }

    /// Hears `result`.
    pub(crate) fn heard(mut self, result: CheckResult) {
        self.unheard = None;
        if let Some(hear) = self.hear.take() {
            hear(result);
        }
    }
}

/// A run that ends with no word hears that it gave no verdict.
impl Drop for Hear {
    fn drop(&mut self) {
        if let (Some(hear), Some(unheard)) = (self.hear.take(), self.unheard.take()) {
            hear(unheard);
        }
    }
}
