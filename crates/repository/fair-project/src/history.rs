//! A line's history, read for the job: the commits of one line, the
//! commits that changed a path on it, and what one commit of a line changed
//! by its own diff. Each read takes the kind it walks, a code commit or a
//! design commit, so no read walks a view.

use crate::error::GitResult as _;
use crate::{
    CommitMessage, CommitText, Line, Lined, Logged, ProjectCommit, ProjectError, Repository,
};
use fair_base::{BlobId, FileOf, RepoPath};
use fair_form::Format;

impl<K> Logged<ProjectCommit<K>> {
    /// A commit as git's history holds it, of the line `K`, its message read.
    fn of(logged: fair_git::LoggedCommit<CommitText, CommitMessage>) -> Logged<ProjectCommit<K>> {
        Logged {
            commit: ProjectCommit::of(logged.commit),
            author: logged.author,
            merge: logged.merge,
            message: logged.message,
        }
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
        let logged = self
            .reader
            .git
            .log::<CommitText, CommitMessage>(from.map(ProjectCommit::id), to.id())
            .git()?;
        Ok(logged.into_iter().map(Logged::of).collect())
    }

    /// The first parent of `commit` on its line, or `None` for a root commit.
    ///
    /// # Errors
    /// When git fails.
    pub fn parent<K: Line>(
        &self,
        commit: &ProjectCommit<K>,
    ) -> Result<Option<ProjectCommit<K>>, ProjectError> {
        Ok(self
            .reader
            .git
            .parent(commit.id())
            .git()?
            .map(ProjectCommit::of))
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
        let commits = self.reader.git.path_commits(to.id(), path, limit).git()?;
        Ok(commits.into_iter().map(ProjectCommit::of).collect())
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
        let recent = self.reader.git.recent_paths(to.id(), limit).git()?;
        Ok(recent
            .into_iter()
            .map(|(commit, paths)| (ProjectCommit::of(commit), paths))
            .collect())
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
        Ok(self
            .reader
            .git
            .merge_base(a.id(), b.id())
            .git()?
            .map(ProjectCommit::of))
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
        self.reader
            .git
            .is_ancestor(ancestor.id(), commit.id())
            .git()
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
        let git = &self.reader.git;
        let Some(file) = git.file_at(&git.tree_of(commit.id()).git()?, path).git()? else {
            return Ok(FileOf::Absent);
        };
        git.read::<F>(&file.blob).git()
    }

    /// The blob at `path` as a commit of a line holds it, or `None`.
    ///
    /// # Errors
    /// When git fails.
    pub fn blob_in<K: Line>(
        &self,
        commit: &ProjectCommit<K>,
        path: &RepoPath,
    ) -> Result<Option<BlobId>, ProjectError> {
        let git = &self.reader.git;
        let file = git.file_at(&git.tree_of(commit.id()).git()?, path).git()?;
        Ok(file.map(|file| file.blob))
    }

    /// A commit's message, read as its line holds it.
    ///
    /// # Errors
    /// When git fails.
    pub fn message(&self, commit: &impl Lined) -> Result<CommitMessage, ProjectError> {
        self.reader.git.message::<CommitMessage>(commit.id()).git()
    }

    /// The paths a commit of a line changed by its own diff.
    ///
    /// # Errors
    /// When git fails.
    pub fn paths_of(&self, commit: &impl Lined) -> Result<Vec<RepoPath>, ProjectError> {
        self.reader.git.paths_of(commit.id()).git()
    }
}
