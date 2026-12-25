//! A repository opened from one of its checkouts, its git directories, its
//! checkouts, and its default branches.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::store::{Gix, failed, spelt};
use crate::{Defaults, Git, GitCaller, GitError, GitWriter, RefName, Side, Tip};
use fair_base::{BranchName, Resolved};
use fair_checkout::Checkout;
use fair_os::Disk;

/// The ref origin's HEAD is.
const ORIGIN_HEAD: &str = "refs/remotes/origin/HEAD";
/// The remote whose branches a job's start and land read.
const ORIGIN: &str = "origin";

/// The repository of `at`, opened at its root, which `fair-checkout`'s discovery found and refused when gix would misread it.
fn opened(at: &Checkout) -> Result<gix::Repository, GitError> {
    todo!()
}

impl Git {
    /// The repository of the checkout that holds `dir`, for `caller`, opened to read, with an object directory of its own for what its reads make.
    ///
    /// # Errors
    /// When no repository holds `dir`, a file of the object directory does not write, or the repository keeps its refs or hashes its objects in a form gix does not read.
    pub fn open(dir: &Path, caller: GitCaller) -> Result<Git, GitError> {
        todo!()
    }

    /// The checkout at `dir` of this same repository, for the same caller, its objects made where this handle's go.
    ///
    /// # Errors
    /// When no checkout of this repository holds `dir`.
    pub fn checkout(&self, dir: &Path) -> Result<Git, GitError> {
        todo!()
    }

    /// This checkout's own git directory: `.git` for the main checkout, `.git/worktrees/<name>` for a linked one.
    #[must_use]
    pub fn git_dir(&self) -> PathBuf {
        todo!()
    }

    /// The git directory every checkout of the repository shares.
    #[must_use]
    pub fn common_dir(&self) -> PathBuf {
        todo!()
    }

    /// The main checkout's root of this repository, as [`Checkout::main_root`] finds it from any of its checkouts.
    #[must_use]
    pub fn main_checkout(&self) -> Resolved {
        todo!()
    }

    /// The checkout's root.
    #[must_use]
    pub fn root(&self) -> &Resolved {
        todo!()
    }

    /// The default branches, read once.
    #[must_use]
    pub fn defaults(&self) -> Defaults {
        todo!()
    }
}

impl GitWriter {
    /// The writer of the checkout at `dir` of this same repository, which its claim reaches: its own, or one that holds no claim, as a worktree its job launched.
    ///
    /// # Errors
    /// When no checkout of this repository holds `dir`, or when another claim is held on that checkout.
    pub fn checkout(&self, dir: &Path) -> Result<GitWriter, GitError> {
        todo!()
    }

    /// Refuses the checkout at `root` when another claim is held on it.
    pub(crate) fn reaches(&self, root: &Path) -> Result<(), GitError> {
        todo!()
    }
}

impl Defaults {
    /// Each copy that exists now, local before origin for each name, with its tip.
    ///
    /// # Errors
    /// When the refs do not read.
    pub fn tips(&self, git: &Git) -> Result<Vec<Tip>, GitError> {
        todo!()
    }
}
