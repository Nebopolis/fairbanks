//! Commits that move the job branch under a running change: the look reads
//! them against what the change writes. Commits that change any of it set
//! the change aside at once, and the edit is carried again on top of them;
//! commits that change none of it stand, and a person may put them in the
//! change's later briefs. Either way the change lands on top of them, and
//! the look reads them once it has.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use fair_base::RepoPath;
use fair_project::{OnLine, Repository, ViewCommit};

use crate::error::Carried;
use crate::slot::{Next, Said, TaskEnded, UnderSeen, told};
use crate::state::{StateFoundKind, StateRead};
use crate::{CarryError, Carrying, ChangeId, Engine, StateFound};

/// What the look read under a running change: the commits from where it reads up to HEAD, and what they change of what the change writes.
#[derive(Debug)]
pub(crate) struct Under {
    change: ChangeId,
    from: ViewCommit,
    head: ViewCommit,
    commits: Vec<OnLine>,
    touched: Vec<RepoPath>,
}

impl StateRead<'_> {
    /// The paths the running change writes, read off the owner: the outputs of its tasks' units at its parent and what its accepted results wrote; none when no change runs.
    pub(crate) fn writes(
        &self,
        engine: &Engine,
        repository: &Repository,
    ) -> Result<BTreeSet<RepoPath>, CarryError> {
        todo!()
    }

    /// Reads the commits from `from` up to `head` under the running change, off the owner: what they change of what the change writes, the outputs of its tasks' units at its parent and what its accepted results wrote.
    pub(crate) fn under(
        &self,
        engine: &Engine,
        repository: &Repository,
        from: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<Under, CarryError> {
        todo!()
    }
}

impl Carrying {
    /// The paths the running change writes, read off the owner: the outputs of its tasks' units at its parent and what its accepted results wrote; none when no change runs.
    ///
    /// # Errors
    /// Git or a layer fails.
    pub fn writes(
        &self,
        engine: &Engine,
        repository: &Repository,
    ) -> Result<BTreeSet<RepoPath>, CarryError> {
        todo!()
    }

    /// What a dry run over `snapshot` with `changed` files would adopt on import and which changed outputs depart from the design, read over one revision with the findings the job's pages show.
    ///
    /// # Errors
    /// A layer or the record fails.
    pub fn preview_look(
        &self,
        engine: &Engine,
        snapshot: &fair_project::Snapshot<'_>,
        changed: &[RepoPath],
    ) -> Result<(Vec<fair_base::RepoEntry>, Vec<crate::Departing>), CarryError> {
        todo!()
    }

    /// Takes what the look read under the running change, while that change still runs: it says the commits moved the branch, and sets the change aside when they change what it writes.
    pub(crate) fn take_under(&mut self, next: &mut Next, under: Under) {
        todo!()
    }

    /// Puts the commits the look last read under the running change in its later briefs, and gives the change and the commits.
    ///
    /// # Errors
    /// No change runs; no commit moved the branch under it; or they changed what it writes, so it was set aside.
    pub(crate) fn extend(&mut self) -> Result<(ChangeId, Vec<OnLine>), StateFound> {
        todo!()
    }

    /// The lines a brief of the running change gives of the commits a person put in its later briefs: each with its author and subject, and their diff.
    pub(crate) fn extended_lines(&self, repository: &Repository) -> Result<String, CarryError> {
        todo!()
    }
}
