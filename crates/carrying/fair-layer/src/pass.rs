use fair_base::{FileOf, RepoEntry, RepoPath};
use fair_form::Format;
use fair_project::{CodeCommit, Repository};

use crate::error::Laid;
use crate::stage::StageKey;
use crate::{Index, LayerError, UnitKey};

/// One commit of the job branch, as a pass reads the history: the paths it changed.
#[derive(Clone, Debug)]
pub struct Commit {
    commit: CodeCommit,
    paths: Vec<RepoPath>,
}

impl Commit {
    /// The paths it changed.
    #[must_use]
    pub fn paths(&self) -> &[RepoPath] {
        &self.paths
    }
}

/// The history of the job branch a pass reads, newest first. The engine's face gives one over its repository and the branch's code head.
pub struct History<'r> {
    repository: &'r Repository,
    head: &'r CodeCommit,
}

impl<'r> History<'r> {
    /// The history of `repository` up to its code commit `head`.
    pub(crate) fn of(repository: &'r Repository, head: &'r CodeCommit) -> History<'r> {
        History { repository, head }
    }

    /// The `limit` newest commits, each with the paths it changed.
    ///
    /// # Errors
    /// Git fails.
    pub fn recent(&self, limit: usize) -> Result<Vec<Commit>, LayerError> {
        let recent = (self.repository.recent_paths(self.head, limit))
            .map_err(|why| LayerError(Laid::Project(why)))?;
        Ok((recent.into_iter())
            .map(|(commit, paths)| Commit { commit, paths })
            .collect())
    }

    /// The file at `path` just before `commit` changed it, read as `F`; none when it was not there.
    ///
    /// # Errors
    /// Git fails.
    pub fn read_before<F: Format>(
        &self,
        commit: &Commit,
        path: &RepoPath,
    ) -> Result<FileOf<F>, LayerError> {
        let read = || match self.repository.parent(&commit.commit)? {
            Some(parent) => self.repository.read_in::<_, F>(&parent, path),
            None => Ok(FileOf::Absent),
        };
        read().map_err(|why| LayerError(Laid::Project(why)))
    }
}

/// What a pass reads beside its deliverable and its layer's shape: the code index and the history. Only the engine's face makes one.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct PassFacts<'a> {
    /// The code index of the tip.
    pub index: Option<&'a Index>,
    /// The history.
    pub history: &'a History<'a>,
}

/// One batch of a pass: the stage (deliverable and pass layer) it decides over, the part of it, what its worker reads, and what its worker may write. A saved task of a pass holds its batch.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Batch {
    stage: StageKey,
    part: UnitKey,
    text: crate::LayerWords,
    grant: Vec<RepoEntry>,
}

impl Batch {
    /// The batch `part` of `stage`, whose worker reads `text` and may write `grant`.
    pub(crate) fn new(
        stage: StageKey,
        part: UnitKey,
        text: crate::LayerWords,
        grant: Vec<RepoEntry>,
    ) -> Batch {
        Batch {
            stage,
            part,
            text,
            grant,
        }
    }

    /// The deliverable and pass layer its part lies in.
    #[must_use]
    pub fn stage(&self) -> &StageKey {
        &self.stage
    }

    /// The batch, as the pass names it.
    #[must_use]
    pub fn part(&self) -> &UnitKey {
        &self.part
    }

    /// What its worker reads, by its layer.
    #[must_use]
    pub fn text(&self) -> &crate::LayerWords {
        &self.text
    }

    /// What its worker may write, its task's grant.
    #[must_use]
    pub fn grant(&self) -> &[RepoEntry] {
        &self.grant
    }
}
