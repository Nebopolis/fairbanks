//! A checkout of the repository, opened once: its HEAD as git holds it, its
//! own git directory, its files as they stand, and the reads a check pool
//! stages a check checkout with, a tree written into a directory as a
//! checkout, the paths two trees differ in and the ignored files a pattern
//! file names.

use crate::error::GitResult as _;
use std::path::{Path, PathBuf};

use crate::{LocalFiles, ProjectError, Snapshot, Worktree};
use fair_base::{CommitId, RepoPath, TreeId};

impl Worktree {
    /// Its directory.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Its own git directory, which no other checkout shares.
    #[must_use]
    pub fn git_dir(&self) -> PathBuf {
        self.reader.git.git_dir()
    }

    /// The commit HEAD is at as git holds it, which names what a check ran on; `None` before the first commit.
    ///
    /// # Errors
    /// When git fails.
    #[cfg(test)]
    pub(crate) fn head(&self) -> Result<Option<CommitId>, ProjectError> {
        Ok(self.reader.git.head().git()?.commit)
    }

    /// The project as the checkout stands, untracked files included and ignored ones left out but for `local`.
    ///
    /// # Errors
    /// When git fails.
    pub fn standing(&self, local: &LocalFiles) -> Result<Snapshot<'_>, ProjectError> {
        let tree = self.reader.git.snapshot(&local.0).git()?;
        Ok(Snapshot::of(&self.reader, tree))
    }

    /// Brings the directory `dir`, whose parent the caller made, to `tree` as a checkout of this repository on `head`, its own index and git directory beside it: files the tree changes or removes are written or removed, and files it does not hold are cleaned but for ignored ones.
    ///
    /// # Errors
    /// When git or a write fails.
    pub fn write_checkout(
        &self,
        dir: &Path,
        tree: &TreeId,
        head: &CommitId,
    ) -> Result<(), ProjectError> {
        self.reader.git.write_checkout(dir, tree, head).git()
    }

    /// The paths whose files differ between the trees `from` and `to`, each written, changed or removed.
    ///
    /// # Errors
    /// When git fails.
    pub fn changed(&self, from: &TreeId, to: &TreeId) -> Result<Vec<RepoPath>, ProjectError> {
        Ok(self.reader.git.diff(from, to).git()?.into_keys().collect())
    }

    /// The ignored untracked files of this checkout that the patterns in the file `patterns` name.
    ///
    /// # Errors
    /// When the checkout or the file does not read.
    pub fn ignored(&self, patterns: &RepoPath) -> Result<Vec<RepoPath>, ProjectError> {
        self.reader.git.ignored(patterns).git()
    }
}
