//! The writes of a job's checkout: each a method of the writer, which
//! borrows the repository and the claim on its checkout and alone holds git
//! access that writes, so no write runs on another checkout, none checks
//! the claim again, and no read reaches a write.

use crate::error::GitResult as _;
use std::path::Path;

use fair_git::RefMove;

use crate::layouts::Layout;
use crate::layouts::tooled::{self, is_project};
use crate::{
    CommitMessage, DesignCommit, DesignFinish, DesignFinished, JobHash, LocalFiles, ProjectError,
    ProjectRefused, ReadCommit, Writer,
};
use fair_base::{BranchName, NamedPath};

impl Writer<'_> {
    /// The checkout folder this writer writes.
    #[must_use]
    pub fn root(&self) -> &Path {
        todo!()
    }

    /// The job's branch: HEAD's, or when HEAD is on a default branch the scratch branch from the project's settings, after switching to it.
    ///
    /// # Errors
    /// When HEAD is detached, the settings do not read, another checkout has the scratch branch, or the switch fails.
    pub fn job_branch(&self) -> Result<BranchName, ProjectError> {
        todo!()
    }

    /// Makes `dir` a worktree on `branch` at the read commit `commit`, adding or resetting it; ignored files stay but for `local`.
    ///
    /// # Errors
    /// When git or a removal fails.
    pub fn reset_worktree(
        &self,
        dir: &Path,
        branch: &BranchName,
        commit: &ReadCommit,
        local: &LocalFiles,
    ) -> Result<(), ProjectError> {
        todo!()
    }

    /// Removes a worktree and its branch.
    ///
    /// # Errors
    /// When git fails and the directory is still there.
    pub fn remove_worktree(&self, dir: &Path, branch: &BranchName) -> Result<(), ProjectError> {
        todo!()
    }

    /// Commits the job's local files on its design branch: those `paths` name, or each that differs; gives the commit.
    ///
    /// # Errors
    /// When the project is native, it has no design branch, nothing differs, or another writer moved the branch.
    pub fn commit_local(
        &self,
        message: Option<&CommitMessage>,
        paths: &[NamedPath],
    ) -> Result<DesignCommit, ProjectError> {
        todo!()
    }

    /// Does what [`Repository::finish_design`] chose with this writer's local design, and the main checkout at `main` takes a merged design. A merge whose refs an earlier apply moved counts as applied, so a retry goes on to the end.
    ///
    /// # Errors
    /// When git or a file write fails, [`ProjectRefused::DesignMainMoved`] when the design main moved to other than the merge, [`ProjectRefused::JobDesignMoved`] when the job's design branch holds a commit the finish did not read, or [`ProjectRefused::NativeDesign`] when this writer's project is native.
    pub(crate) fn apply_finish(
        &self,
        main: &fair_base::Resolved,
        finish: DesignFinish,
    ) -> Result<DesignFinished, ProjectError> {
        todo!()
    }

    /// Deletes every ref the job `job` keeps, but the one that keeps the design tree laid in its checkout while a checkout has its hash.
    ///
    /// # Errors
    /// When git fails.
    pub fn delete_job_refs(&self, job: JobHash) -> Result<(), ProjectError> {
        todo!()
    }

    /// Applies a decided finish for `job` in one call: applies `design` when present, deletes the job's refs, and drops its merge-resolve folder `resolve`.
    ///
    /// # Errors
    /// When git or a file write fails, or since the finish was decided the design main moved to other than its merge or the job's design branch gained a commit. No ref of the job goes then.
    pub fn finish_job(
        &self,
        design: Option<DesignFinish>,
        main: &fair_base::Resolved,
        job: JobHash,
        resolve: &Path,
    ) -> Result<Option<DesignFinished>, ProjectError> {
        todo!()
    }
}
