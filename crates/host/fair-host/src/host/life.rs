//! The job's life as the host saves it: running, or a finish under way with
//! what it decided for the job's design, so a restart in the middle of a
//! finish applies the finish that was decided. The decided end of the job
//! lives once in the engine ([`fair_carry::SlotView::ended`]).

use fair_project::{DesignAtFinish, DesignFinish};
use serde::{Deserialize, Serialize};

use super::Job;
use crate::Error;
use crate::state::RuntimeEntry;

/// Where the job stands in its life.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Life(LifeStage);

/// A stage of the job's life.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LifeStage {
    /// No finish is under way.
    #[default]
    Running,
    /// A finish is under way.
    Finishing(Finish),
}

impl Life {
    /// The life of a job whose finish `finish` is under way.
    pub(crate) fn finishing(finish: Finish) -> Life {
        Life(LifeStage::Finishing(finish))
    }

    /// The finish under way, which a restart applies.
    pub(crate) fn finish(&self) -> Option<&Finish> {
        match &self.0 {
            LifeStage::Finishing(finish) => Some(finish),
            LifeStage::Running => None,
        }
    }
}

/// What a finish does with the job's design, decided once; `None` when the project has no separate design branch to finish.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Finish(Option<DesignFinish>);

impl Finish {
    /// A finish with no separate design branch to finish, as a test saves it.
    #[cfg(feature = "testing")]
    pub(crate) const NATIVE: Finish = Finish(None);

    /// What a finish of `job` does with its design as `asked`, read off the owner.
    ///
    /// # Errors
    /// When the finish would lose work, a tooled job's code is on no default branch, or its design merge does not resolve.
    pub(crate) fn decided(job: &Job, asked: DesignAtFinish) -> Result<Finish, Error> {
        let resolve = job.runtime.entry(RuntimeEntry::DesignMerge);
        let design =
            (job.repo).decide_finish(&job.branch, asked, &fair_carry::engine_files(), &resolve)?;
        Ok(Finish(design))
    }

    /// What was decided for the job's design branch, if any.
    pub(crate) fn into_design(self) -> Option<DesignFinish> {
        self.0
    }
}
