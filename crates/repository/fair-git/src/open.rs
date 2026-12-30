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
    gix::open(at.root().to_path_buf()).map_err(failed("open the repository"))
}

impl Git {
    /// The repository of the checkout that holds `dir`, for `caller`, opened to read, with an object directory of its own for what its reads make.
    ///
    /// # Errors
    /// When no repository holds `dir`, a file of the object directory does not write, or the repository keeps its refs or hashes its objects in a form gix does not read.
    pub fn open(dir: &Path, caller: GitCaller) -> Result<Git, GitError> {
        let at = Checkout::holding(dir)?;
        let repo = opened(&at)?;
        Ok(Git {
            root: at.root().clone(),
            main: at.main_root().clone(),
            caller: Arc::new(caller),
            gix: Gix::open(repo),
        })
    }

    /// The checkout at `dir` of this same repository, for the same caller, its objects made where this handle's go.
    ///
    /// # Errors
    /// When no checkout of this repository holds `dir`.
    pub fn checkout(&self, dir: &Path) -> Result<Git, GitError> {
        self.beside(&Checkout::holding_of(&self.main, dir)?)
    }

    /// The checkout `at` of this same repository, opened as [`Git::checkout`] opens it.
    fn beside(&self, at: &Checkout) -> Result<Git, GitError> {
        let repo = opened(at)?;
        Ok(Git {
            root: at.root().clone(),
            main: at.main_root().clone(),
            caller: Arc::clone(&self.caller),
            gix: self.gix.beside(repo),
        })
    }

    /// This checkout's own git directory: `.git` for the main checkout, `.git/worktrees/<name>` for a linked one.
    #[must_use]
    pub fn git_dir(&self) -> PathBuf {
        Disk::real(self.gix.git_dir())
    }

    /// The git directory every checkout of the repository shares.
    #[must_use]
    pub fn common_dir(&self) -> PathBuf {
        Disk::real(self.gix.common_dir())
    }

    /// The main checkout's root of this repository, as `Checkout::main_root` finds it from any of its checkouts.
    #[must_use]
    pub fn main_checkout(&self) -> Resolved {
        self.main.clone()
    }

    /// The checkout's root.
    #[must_use]
    pub fn root(&self) -> &Resolved {
        &self.root
    }

    /// The default branches, read once.
    #[must_use]
    pub fn defaults(&self) -> Defaults {
        let repo = self.local();
        let origin = (repo.try_find_reference(ORIGIN_HEAD).ok().flatten()).and_then(|head| {
            match head.target() {
                gix::refs::TargetRef::Symbolic(name) => {
                    spelt::<RefName>(name.as_bstr())?.remote_branch(ORIGIN)
                }
                gix::refs::TargetRef::Object(_) => None,
            }
        });
        let configured = (repo.config_snapshot().string("init.defaultBranch"))
            .and_then(|name| spelt::<BranchName>(name.as_ref()));
        let mut names: Vec<BranchName> = Vec::new();
        let read = [origin, configured].into_iter().flatten();
        let fallbacks = [
            fair_base::fixed!(BranchName, "main"),
            fair_base::fixed!(BranchName, "master"),
        ];
        for name in read.chain(fallbacks) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        Defaults { names }
    }
}

impl GitWriter {
    /// The writer of the checkout at `dir` of this same repository, which its claim reaches: its own, or one that holds no claim, as a worktree its job launched.
    ///
    /// # Errors
    /// When no checkout of this repository holds `dir`, or when another claim is held on that checkout.
    pub fn checkout(&self, dir: &Path) -> Result<GitWriter, GitError> {
        let at = Checkout::holding_of(&self.git.main, dir)?;
        self.reaches(at.root())?;
        let git = self.git.beside(&at)?;
        Ok(GitWriter { git })
    }

    /// Refuses the checkout at `root` when another claim is held on it.
    pub(crate) fn reaches(&self, root: &Path) -> Result<(), GitError> {
        if Disk::real(root) != **self.git.root() && crate::Claimed::held(root) {
            return Err(GitError(crate::Cause::ClaimElsewhere {
                claimed: self.git.root().to_path_buf(),
            }));
        }
        Ok(())
    }
}

impl Defaults {
    /// Each copy that exists now, local before origin for each name, with its tip.
    ///
    /// # Errors
    /// When the refs do not read.
    pub fn tips(&self, git: &Git) -> Result<Vec<Tip>, GitError> {
        let mut tips = Vec::new();
        for branch in &self.names {
            let origin = RefName::remote(ORIGIN, branch);
            let copies = [
                (Some(RefName::branch(branch)), Side::Local),
                (origin, Side::Origin),
            ];
            for (name, side) in copies {
                let Some(name) = name else { continue };
                if let Some(commit) = git.ref_commit(&name)? {
                    tips.push(Tip { side, commit });
                }
            }
        }
        Ok(tips)
    }
}
