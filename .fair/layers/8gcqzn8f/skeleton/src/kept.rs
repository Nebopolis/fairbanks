use std::collections::BTreeSet;

use fair_base::{RepoEntry, RepoPath};
use fair_project::{Diff, NewMessage, ReadCommit, Repository};

use crate::CarryError;
use crate::trees::{self, WrittenBy};

/// The opening of what a resumed worker reads of the edits its task kept.
pub(crate) const KEPT_BEFORE_WAITING: &str =
    "The edits this task's worker made before it waited are in your tree, over what landed since";

/// Kept edits brought over a landing: the commit the worker resumes from, and each file both
/// the edits and the landing changed, which holds the landing's version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeptOver {
    commit: ReadCommit,
    met: Vec<RepoPath>,
}

impl KeptOver {
    /// The edits a worker kept, what `kept` holds over `from`, the commit its task's steps left,
    /// brought over `onto` by `by`, each file outside `grant` left out: the one way a worker's
    /// edits outlive its seat or a park. A file the landing changed too is left as landed and
    /// named; none where `kept` is none or holds no edit in `grant`.
    pub(crate) fn of(
        repository: &Repository,
        kept: Option<(&ReadCommit, &ReadCommit)>,
        onto: &ReadCommit,
        grant: &[RepoEntry],
        by: WrittenBy<'_>,
    ) -> Result<Option<KeptOver>, CarryError> {
        todo!()
    }

    /// The commit the worker resumes from.
    pub(crate) fn commit(&self) -> &ReadCommit {
        todo!()
    }

    /// Each file both the edits and the landing changed.
    pub(crate) fn met(&self) -> &[RepoPath] {
        todo!()
    }
}

/// What a worker resumed from kept edits reads, with `met`, each file both those edits and the
/// landing changed.
pub(crate) fn kept_words(met: &[RepoPath]) -> crate::LayerWords {
    todo!()
}
