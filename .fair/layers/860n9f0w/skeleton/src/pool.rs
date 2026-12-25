use std::path::{Path, PathBuf};

use fair_base::{Digest, Files as _, RepoEntry, RepoPath, TreeId};
use fair_form::Json;
use fair_os::{Disk, FileStream, WholeFile as _, WorkingTree};

use crate::RunError;
use crate::error::io;
use fair_project::{ProjectCommit, ProjectError, Repository, Snapshot, Worktree};

/// The file of a checkout that names the ignored files a stage copies into a slot.
const WORKTREE_INCLUDE: &str = ".worktreeinclude";
/// The pool's folder in its checkout's own git directory.
const POOL: &str = "fair-check-pool";
/// The extension of the list, beside a slot, of the files its last stage copied in.
const COPIED: &str = "copied";
/// The shared build target's folder in the common git directory.
const TARGET: &str = "fair-target";

/// The checkouts a job's checks run in, and the shared build target.
#[derive(Clone, Debug)]
pub(crate) struct Pool {
    dir: PathBuf,
    target: PathBuf,
}

impl Pool {
    /// The pool of the checkout `repository` runs from, in that checkout's own git directory, with the shared build target in the common git directory.
    pub(crate) fn of(repository: &Repository) -> Pool {
        todo!()
    }

    /// The directory of slot `slot`.
    pub(crate) fn slot(&self, slot: usize) -> PathBuf {
        todo!()
    }

    /// Removes every slot checkout; the shared build target stays for the repository's next job.
    pub(crate) fn remove(&self) -> Result<(), RunError> {
        todo!()
    }

    /// The shared build target.
    pub(crate) fn target(&self) -> &Path {
        todo!()
    }

    /// Brings the slot checkout `slot` to `tree` on `commit`, read through `worktree`: files the tree changes or removes are written or removed and the rest stay, so a check's build output is reused; a file a killed stage or a check left goes, ignored files such as `target` stay; the ignored files the checkout's `.worktreeinclude` names are copied in from it, and the files of the tree's `ephemeral` entries from the job's checkout `job`, as they stand; one an earlier stage copied in that this one does not goes; and git run in the slot sees the repository as that checkout does.
    ///
    /// # Errors
    /// When git or a write fails.
    pub(crate) fn stage(
        &self,
        slot: &Path,
        worktree: &Worktree,
        (job, ephemeral): (&Worktree, &[RepoEntry]),
        snapshot: &Snapshot<'_>,
        commit: &ProjectCommit<impl fair_project::Whole>,
    ) -> Result<Staged, RunError> {
        todo!()
    }
}

/// A slot checkout as a stage left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Staged {
    /// The tree it holds.
    pub(crate) tree: TreeId,
}

/// The files a stage copies in, each with where it is copied from: the ignored files `.worktreeinclude` names, from the checkout it runs on, and the files of the tree's ephemeral entries, from the job's checkout alone. A digest of their paths and bytes keys a kept result beside the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Included {
    /// Each path in the slot and the file it is copied from.
    pub(crate) files: Vec<(RepoPath, PathBuf)>,
    /// The digest of each path and its bytes.
    pub(crate) digest: Digest,
}

/// The digest of the included file at `path`, as it stands.
fn included_file(path: &Path) -> Result<Digest, RunError> {
    todo!()
}

impl Included {
    /// Removes from `slot` each file of `copied`, which an earlier stage copied in, and each under the `ephemeral` entries, that this stage does not copy and the tree does not hold: git keeps ignored files on slot reuse.
    fn remove_stale(
        &self,
        slot: &Path,
        copied: Vec<RepoPath>,
        ephemeral: &[RepoEntry],
        snapshot: &Snapshot<'_>,
    ) -> Result<(), RunError> {
        todo!()
    }

    /// The ignored files `worktree`'s `.worktreeinclude` names, and the files of each of `ephemeral` in the job's checkout `job`: a folder gives its files and a file itself.
    pub(crate) fn of(
        worktree: &Worktree,
        job: &Worktree,
        ephemeral: &[RepoEntry],
    ) -> Result<Included, RunError> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::process::Command;
    use std::time::Duration;

    use fair_form::Whole;
    use fair_layer::engine::InUse;
    use fair_os::{Processes, Run, Runner as _, Scratch};
    use fair_project::{GitCaller, Identity, Opening};

    /// A repository in `dir` with one commit, whose git leaves out what `ignored` names.
    fn repo_at(dir: &Path, ignored: &str) -> (Repository, fair_project::ViewCommit) {
        todo!()
    }

    #[test]
    fn a_slot_holds_no_ignored_file_the_checkout_no_longer_names() {
        todo!()
    }

    #[test]
    fn an_ephemeral_folders_file_reaches_a_staged_slot_and_changing_it_changes_the_key() {
        todo!()
    }
}
