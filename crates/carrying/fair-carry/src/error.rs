use fair_project::ProjectError;

use crate::{PropagateError, ScheduleError};
use fair_lang::LayerName;
use fair_layer::{DeriveName, IndexerName, LayerError};
use fair_run::RunError;

/// Every error fair-carry returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarryError(pub(crate) Carried);

/// Why a carry failed. Only this crate makes these cases, and the error reads them through its own methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Carried {
    /// A layer failed.
    Layer(LayerName, LayerError),
    /// Propagation failed.
    Propagate(PropagateError),
    /// Planning or ordering a change failed.
    Schedule(ScheduleError),
    /// The repository failed.
    Project(ProjectError),
    /// A check or an index run failed.
    Run(RunError),
    /// A run of a layer that runs a pass names paths or other layers.
    PassRunsAlone(LayerName),
    /// A target's indexer wrote no index, in its own words.
    #[non_exhaustive]
    Index {
        /// The indexer's name.
        tool: IndexerName,
        /// Why, in its target's words.
        why: fair_base::CrateWords,
    },
    /// The index a kind's indexer wrote for the tip does not read.
    Unindexed(fair_lang::KindName, LayerError),
    /// The store holds no index a kind's indexer wrote for the tip.
    NoIndex(fair_lang::KindName),
    /// What derives a kind's files from the design failed.
    #[non_exhaustive]
    Derived {
        /// Its name.
        name: DeriveName,
        /// Why.
        error: LayerError,
    },
    /// The read asked of the state finds nothing it reads: no change, no such task, or no span being read.
    Nothing(crate::StateFound),
    /// A write under the shared folder by one who may not write there: the paths.
    Kept(Vec<fair_base::RepoPath>),
    /// One of the engine's shared files under the shared folder does not print.
    Shared(LayerError),
    /// The reader's session ended before returning a reading.
    ReaderEnded(Option<crate::LayerWords>),
}

// What a carry's failures say, each layer cited and each error it wraps passed on.
fair_base::error!(CarryError(Carried): fair_lang::FindingCites {
    Carried::Layer(layer, error) => ["layer ", cite(layer), ": ", source(error)],
    Carried::Propagate(error) => [source(error)],
    Carried::Schedule(error) => [source(error)],
    Carried::Project(error) => [source(error)],
    Carried::Run(error) => [source(error)],
    Carried::PassRunsAlone(layer) => [
        "a run of ", cite(layer), ", which runs a pass, names no path or other layer",
    ],
    Carried::Index { tool, why } => [text(tool), " wrote no index: ", then(why)],
    Carried::Unindexed(kind, error) => ["the index of ", text(kind), ": ", source(error)],
    Carried::NoIndex(kind) => ["the store holds no index of ", text(kind)],
    Carried::Derived { name, error } => [text(name), ": ", source(error)],
    Carried::Nothing(found) => ["the state holds nothing to read: ", then(found)],
    Carried::Kept(paths) => [
        "these paths lie in a kept folder the writer may not write: ",
        each(paths, ", ", |path| [cite(path)]),
    ],
    Carried::Shared(error) => ["the engine's shared files: ", source(error)],
    Carried::ReaderEnded(None) => ["session ended"],
    Carried::ReaderEnded(Some(why)) => ["session ended: ", then(why)],
});

/// A call the engine cannot take as given is the caller's to fix, a state that refuses it a refusal, a wrapped project's, check's, layer's, propagation's or schedule's failure as theirs is, a stored index that does not read as its layer's error says, and an index a tool did not write or the store does not hold git's.
impl fair_base::Fails for CarryError {
    fn failure(&self) -> fair_base::Failure {
        match &self.0 {
            Carried::PassRunsAlone(_) | Carried::Kept(_) => fair_base::Failure::INVALID,
            Carried::Nothing(_) => fair_base::Failure::REFUSED,
            Carried::Project(error) => error.failure(),
            Carried::Run(error) => error.failure(),
            Carried::Propagate(error) => error.failure(),
            Carried::Schedule(error) => error.failure(),
            Carried::Layer(_, error)
            | Carried::Unindexed(_, error)
            | Carried::Shared(error)
            | Carried::Derived { error, .. } => error.failure(),
            Carried::Index { .. } | Carried::NoIndex(_) => fair_base::Failure::GIT,
            Carried::ReaderEnded(_) => fair_base::Failure::PROCESS,
        }
    }
}

impl From<ProjectError> for CarryError {
    fn from(error: ProjectError) -> CarryError {
        CarryError(Carried::Project(error))
    }
}

/// A ties table that still holds conflict markers refuses what would write over it, as the project's table that does not read.
impl From<fair_ties::Unresolved> for CarryError {
    fn from(why: fair_ties::Unresolved) -> CarryError {
        CarryError(Carried::Project(why.into()))
    }
}

impl From<PropagateError> for CarryError {
    fn from(error: PropagateError) -> CarryError {
        CarryError(Carried::Propagate(error))
    }
}

impl CarryError {
    /// Planning or ordering a change failed.
    pub(crate) fn from_schedule(error: ScheduleError) -> CarryError {
        CarryError(Carried::Schedule(error))
    }
}

impl From<RunError> for CarryError {
    fn from(error: RunError) -> CarryError {
        CarryError(Carried::Run(error))
    }
}
