//! Worktrees made, reset and removed, and a check checkout written from a
//! tree: a directory that holds the tree's files as a checkout of this
//! repository, its own git directory beside it.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use fair_os::{Disk, WholeFile as _};

use crate::form::Written;
use crate::objects::ref_commit;
use crate::run::GitRun;
use crate::store::{Repo, failed};
use crate::walk::Walk;
use crate::{Git, GitError, GitWriter, PathRule, RefName};
use fair_base::{BranchName, CommitId, RepoPath, TreeId};

/// Makes a directory unless it is there.
fn create_dir(dir: &Path) -> Result<(), GitError> {
    todo!()
}

/// Removes the lock beside an index of a check checkout's. Only one write
/// runs in a check checkout at a time, so a lock is left from a git that was
/// killed.
fn remove_lock(index: &Path) -> Result<(), GitError> {
    todo!()
}

/// Writes `text` whole to the file at `path`.
fn write(path: &Path, text: &[u8]) -> Result<(), GitError> {
    todo!()
}

/// The arguments that remove the worktree at `dir`, or its entry alone where its folder went.
fn remove_args(dir: &Path) -> [&OsStr; 4] {
    todo!()
}

/// A line of a git directory's file that names `path`.
fn line(head: &str, path: &Path) -> Result<Vec<u8>, GitError> {
    todo!()
}

impl GitWriter {
    /// Makes `dir` a worktree on `branch` at `commit`, adding or resetting it; ignored files stay but for those `local` names.
    ///
    /// # Errors
    /// When git or a removal fails.
    pub fn reset_worktree(
        &self,
        dir: &Path,
        branch: &BranchName,
        commit: &CommitId,
        local: &[PathRule],
    ) -> Result<(), GitError> {
        todo!()
    }

    /// Removes a worktree and its branch.
    ///
    /// # Errors
    /// When another claim is held on the worktree, which then stays, or git fails and the directory or the branch is still there.
    pub fn remove_worktree(&self, dir: &Path, branch: &BranchName) -> Result<(), GitError> {
        todo!()
    }
}

/// Appends `suffix` to `dir`'s file name without replacing any existing extension.
fn sidecar_path(dir: &Path, suffix: &str) -> std::path::PathBuf {
    todo!()
}

impl Git {
    /// Brings the directory `dir`, whose parent the caller made, to `tree` as a checkout of this repository on `head`, with its own index and git directory beside it, and writes nothing of the repository: files the tree changes or removes are written or removed, files it does not hold are cleaned but for ignored ones, and git run in `dir` shows the tree's changes over `head`. It reads the objects this handle made too.
    ///
    /// # Errors
    /// When git or a file write fails.
    pub fn write_checkout(
        &self,
        dir: &Path,
        tree: &TreeId,
        head: &CommitId,
    ) -> Result<(), GitError> {
        todo!()
    }

    /// Makes the directory `dir` a checkout of this repository on `head`,
    /// whose index holds `head`'s tree, so the files a tree changes show as
    /// unstaged edits. Its git directory sits beside it, and git lists no
    /// worktree for it.
    fn link_checkout(&self, repo: &Repo<'_>, dir: &Path, head: &CommitId) -> Result<(), GitError> {
        todo!()
    }

    /// The ignored untracked files of this checkout that the patterns in the file `patterns` name.
    ///
    /// # Errors
    /// When the checkout or the file does not read.
    pub fn ignored(&self, patterns: &RepoPath) -> Result<Vec<RepoPath>, GitError> {
        todo!()
    }
}
