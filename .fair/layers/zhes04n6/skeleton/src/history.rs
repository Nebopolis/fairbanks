//! A line's history, read for the job: the commits of one line, the
//! commits that changed a path on it, and what one commit of a line changed
//! by its own diff. Each read takes the kind it walks, a code commit or a
//! design commit, so no read walks a view.

use crate::error::GitResult as _;
use crate::{
    CommitMessage, CommitText, Line, Lined, Logged, ProjectCommit, ProjectError, Repository,
};
use fair_base::{FileOf, RepoPath};
use fair_form::Format;

impl<K> Logged<ProjectCommit<K>> {
    /// A commit as git's history holds it, of the line `K`, its message read.
    fn of(logged: fair_git::LoggedCommit<CommitText, CommitMessage>) -> Logged<ProjectCommit<K>> {
        todo!()
    }
}

impl Repository {
    /// The commits of `to`'s line that `from` does not reach, every one when `from` is `None`, oldest first.
    ///
    /// # Errors
    /// When git fails.
    pub fn commits<K: Line>(
        &self,
        from: Option<&ProjectCommit<K>>,
        to: &ProjectCommit<K>,
    ) -> Result<Vec<Logged<ProjectCommit<K>>>, ProjectError> {
        todo!()
    }

    /// The first parent of `commit` on its line, or `None` for a root commit.
    ///
    /// # Errors
    /// When git fails.
    pub fn parent<K: Line>(
        &self,
        commit: &ProjectCommit<K>,
    ) -> Result<Option<ProjectCommit<K>>, ProjectError> {
        todo!()
    }

    /// The `limit` newest commits of `to`'s line that changed `path`, newest first.
    ///
    /// # Errors
    /// When git fails.
    pub fn path_commits<K: Line>(
        &self,
        to: &ProjectCommit<K>,
        path: &RepoPath,
        limit: usize,
    ) -> Result<Vec<ProjectCommit<K>>, ProjectError> {
        todo!()
    }

    /// The `limit` newest commits on `to`'s first-parent line, each with the paths it changed.
    ///
    /// # Errors
    /// When git fails.
    #[expect(
        clippy::type_complexity,
        reason = "each commit of the line with its paths"
    )]
    pub fn recent_paths<K: Line>(
        &self,
        to: &ProjectCommit<K>,
        limit: usize,
    ) -> Result<Vec<(ProjectCommit<K>, Vec<RepoPath>)>, ProjectError> {
        todo!()
    }

    /// The newest commit both `a` and `b` reach on their line.
    ///
    /// # Errors
    /// When git fails.
    pub fn merge_base<K: Line>(
        &self,
        a: &ProjectCommit<K>,
        b: &ProjectCommit<K>,
    ) -> Result<Option<ProjectCommit<K>>, ProjectError> {
        todo!()
    }

    /// Whether `ancestor` is `commit` or reachable from it on their line.
    ///
    /// # Errors
    /// When git fails.
    pub fn is_ancestor<K: Line>(
        &self,
        ancestor: &ProjectCommit<K>,
        commit: &ProjectCommit<K>,
    ) -> Result<bool, ProjectError> {
        todo!()
    }

    /// The file at `path` as a commit of a line holds it, read as `F`.
    ///
    /// # Errors
    /// When git fails.
    pub fn read_in<K: Line, F: Format>(
        &self,
        commit: &ProjectCommit<K>,
        path: &RepoPath,
    ) -> Result<FileOf<F>, ProjectError> {
        todo!()
    }

    /// A commit's message, read as its line holds it.
    ///
    /// # Errors
    /// When git fails.
    pub fn message(&self, commit: &impl Lined) -> Result<CommitMessage, ProjectError> {
        todo!()
    }

    /// The paths a commit of a line changed by its own diff.
    ///
    /// # Errors
    /// When git fails.
    pub fn paths_of(&self, commit: &impl Lined) -> Result<Vec<RepoPath>, ProjectError> {
        todo!()
    }
}
