//! The two layouts of a repository, native, where the design is committed
//! with the code, and tooled, where it stays on a local design branch, and
//! the one place that turns a commit of one kind into another. The layout is
//! read once, by one rule, when the repository opens or starts. Each read
//! here asks what differs by layout: the view of a code commit, the code and
//! design commits a read commit lays, where work forked, what a host did not
//! land, the cause of a land, and the paths an override writes again.

use crate::account::Before;
use crate::error::GitResult as _;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use fair_base::{Fails as _, FolderPath, KeptFolder, RepoDir, RepoPath, TreeId};
use fair_lang::Design;

use crate::folder::NoBaseReason;
use crate::{
    Blamed, CodeCommit, CommitMessage, DesignCommit, DesignFinish, Diff, Laid, LineOf, Lined,
    Logged, NoBase, Old, OnLine, ProjectCommit, ProjectError, Repository, Unlanded, ViewCommit,
};

/// Tooled mode: the design stays local while the outputs go to a shared repository the person does not own.
pub(crate) mod tooled;

pub(crate) use tooled::{Finish, Local};

/// How the repository keeps the job's design.
#[derive(Clone, Debug)]
pub(crate) enum Layout {
    /// The design is committed with the code.
    Native,
    /// The design stays on the job's local design branch.
    Tooled(Local),
}

impl DesignFinish {}

/// The commit a read of a line starts from, the commits of `tip`'s line a
/// rewrite left behind, and whether `head` is behind `tip`.
fn side(
    repo: &Repository,
    tip: &CodeCommit,
    head: &CodeCommit,
) -> Result<(CodeCommit, Vec<Old>, bool), ProjectError> {
    todo!()
}

/// Which of `commits` are unread: those with no host's cause, and none the
/// host's own lands made of `own`.
fn unread_of<K>(
    commits: Vec<Logged<ProjectCommit<K>>>,
    own: &BTreeSet<CodeCommit>,
    line: impl Fn(ProjectCommit<K>) -> OnLine,
) -> Vec<Logged<OnLine>> {
    todo!()
}

impl Repository {
    /// The view of the code commit `code`: natively itself, in tooled mode it with the job's design.
    ///
    /// # Errors
    /// When git fails.
    pub fn read_of(&self, code: &CodeCommit) -> Result<ViewCommit, ProjectError> {
        todo!()
    }

    /// The code commit and the design commit the view `read` lays: natively `read` itself, as both.
    ///
    /// # Errors
    /// When git fails, or in tooled mode `read` is a saved id that is no view.
    pub fn laid(&self, read: &ViewCommit) -> Result<Laid, ProjectError> {
        todo!()
    }

    /// The tree of the code `read` holds, which keys what is read of its code alone, as an index: in tooled mode its code commit's tree, and natively its tree without the design folder and the shared folder.
    ///
    /// # Errors
    /// When git fails, or in tooled mode `read` is a saved id that is no view.
    pub fn code_tree(&self, read: &ViewCommit) -> Result<TreeId, ProjectError> {
        todo!()
    }

    /// Where the work read at `read` forked from the default line, and in tooled mode the design from the design main, as a view.
    ///
    /// # Errors
    /// When git fails.
    pub fn fork(&self, read: &ViewCommit) -> Result<Option<ViewCommit>, ProjectError> {
        todo!()
    }

    /// The design where `read` forked from the default line, or why there is no base design (no default branch, no shared history, or a design file at the fork that does not read by its files' fault).
    ///
    /// # Errors
    /// When git fails.
    pub fn fork_base(&self, read: &ViewCommit) -> Result<Result<Design, NoBase>, ProjectError> {
        todo!()
    }

    /// The design kept in `folder` where `read` forked from the default line, or why there is no base design.
    pub(crate) fn fork_base_in(
        &self,
        read: &ViewCommit,
        folder: &RepoDir,
    ) -> Result<Result<Design, NoBase>, ProjectError> {
        todo!()
    }

    /// The design kept in `folder` where `read` forked from the default line, with its ties table, or why there is no base design.
    pub(crate) fn fork_before_in(
        &self,
        read: &ViewCommit,
        folder: &RepoDir,
    ) -> Result<Result<Before, NoBase>, ProjectError> {
        todo!()
    }

    /// Where `read` forked from the default line, or why it has no fork base.
    pub(crate) fn fork_status(
        &self,
        read: &ViewCommit,
    ) -> Result<Result<ViewCommit, NoBase>, ProjectError> {
        todo!()
    }

    /// The commits after the read commit `tip` up to `head` that the host did not land, with what a rewrite left behind.
    ///
    /// # Errors
    /// When git fails.
    pub fn unread_since(
        &self,
        tip: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<Unlanded, ProjectError> {
        todo!()
    }

    /// The cause the land read as `read` names: natively its own, in tooled mode its design commit's.
    ///
    /// # Errors
    /// When git fails.
    #[cfg(test)]
    pub(crate) fn read_cause<R: FromStr>(
        &self,
        read: &ViewCommit,
    ) -> Result<Option<crate::Cause<R>>, ProjectError> {
        todo!()
    }

    /// The design commit after `from`, or on the whole line when `None`, up to `to` that names `code` as the code its tooled land made, the newest first.
    fn land_of(
        &self,
        from: Option<&DesignCommit>,
        to: &DesignCommit,
        code: &CodeCommit,
    ) -> Result<Option<Logged<DesignCommit>>, ProjectError> {
        todo!()
    }

    /// The commit line `line` of the checkout's `path` comes from, a tooled local file blamed on the design branch, with the land that made it.
    ///
    /// # Errors
    /// When git cannot blame the line.
    pub fn blame<R: FromStr>(
        &self,
        path: &RepoPath,
        line: usize,
    ) -> Result<Blamed<R>, ProjectError> {
        todo!()
    }

    /// Where a job with no saved state stands in git: the newest landed point of the job's line, or `first` when no land is marked, advanced over the host's own commits that follow it, in order, up to the first a person made.
    ///
    /// # Errors
    /// When git fails.
    pub fn landed_point(&self, first: &ViewCommit) -> Result<ViewCommit, ProjectError> {
        todo!()
    }
}

/// The last step of `line`, oldest first, that the host made, stopping at the first commit a person made or a step cannot be taken; none when no step is taken.
fn advanced<K, S>(
    line: Vec<Logged<ProjectCommit<K>>>,
    step: impl Fn(Logged<ProjectCommit<K>>) -> Option<S>,
) -> Option<S> {
    todo!()
}
