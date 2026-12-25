//! A line's history, walked with gix: its commits, what each changed by its
//! own diff, the commits that changed a path, and blame. Each commit's facts
//! come from the one read of a commit in `store`.

use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use fair_form::Format;

use crate::objects::file_at;
use crate::patch::FileChange;
use crate::store::{Facts, facts, failed, gix_id, our_id};
use crate::trees::own_changes;
use crate::{BlamedLine, Cause, Git, GitError, LoggedCommit, TreeFile};
use fair_base::{CommitId, RepoPath, Unreadable};

/// A commit in a date-ordered walk: newer first, then the one found first.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Queued {
    time: i64,
    order: std::cmp::Reverse<usize>,
    id: CommitId,
}

/// What a walk of one path's commits keeps of a commit it met: its file at
/// the path, its parents and its time.
struct Met {
    held: Option<TreeFile>,
    parents: Vec<CommitId>,
    time: i64,
}

/// The commits in `repo` that `to` reaches and `from` does not, every one when `from` is `None`, oldest first, no parent before its children.
pub(crate) fn range(
    repo: &gix::Repository,
    from: Option<&CommitId>,
    to: &CommitId,
) -> Result<Vec<CommitId>, GitError> {
    todo!()
}

/// The commits in `repo` on `to`'s first-parent line, newest first, stopping before `from`.
fn first_parent_walk(
    repo: &gix::Repository,
    to: &CommitId,
    from: Option<&CommitId>,
    limit: Option<usize>,
) -> Result<Vec<CommitId>, GitError> {
    todo!()
}

/// Each path `changes` touch, in path order, both names of a rename among them.
fn paths(changes: &[FileChange]) -> Vec<RepoPath> {
    todo!()
}

/// What a commit of these facts changed by its own diff: nothing for a merge.
fn own_paths(repo: &gix::Repository, commit: &Facts) -> Result<Vec<RepoPath>, GitError> {
    todo!()
}

impl Git {
    /// The commits `to` reaches and `from` does not, every one when `from` is `None`, oldest first and no parent before its children, each author's name read as `A` and each message as `M`.
    ///
    /// # Errors
    /// When the store does not hold a commit, or an author or a message does not read.
    pub fn log<
        A: Format<Fault: std::error::Error + Send + Sync + 'static>,
        M: Format<Fault: std::error::Error + Send + Sync + 'static>,
    >(
        &self,
        from: Option<&CommitId>,
        to: &CommitId,
    ) -> Result<Vec<LoggedCommit<A, M>>, GitError> {
        todo!()
    }

    /// The paths a commit changed from its first parent, or every path of a root commit.
    ///
    /// # Errors
    /// When the store does not hold the commit.
    pub fn paths_of(&self, commit: &CommitId) -> Result<Vec<RepoPath>, GitError> {
        todo!()
    }

    /// The `limit` newest commits `to` reaches that changed `path`, newest
    /// first, as git's log of a path finds them: a commit whose file is a
    /// parent's changed nothing, and the walk then follows that parent alone.
    ///
    /// # Errors
    /// When the store does not hold a commit.
    pub fn path_commits(
        &self,
        to: &CommitId,
        path: &RepoPath,
        limit: usize,
    ) -> Result<Vec<CommitId>, GitError> {
        todo!()
    }

    /// The `limit` newest commits on `to`'s first-parent line, each with the paths it changed; a merge changed none.
    ///
    /// # Errors
    /// When the store does not hold a commit.
    pub fn recent_paths(
        &self,
        to: &CommitId,
        limit: usize,
    ) -> Result<Vec<(CommitId, Vec<RepoPath>)>, GitError> {
        todo!()
    }

    /// The commit that last changed line `line` of `path` as `at` holds it, and the line read as `T`.
    ///
    /// # Errors
    /// When the file has no such line, when the line does not decode as `T`, which is the file's own fault, or when the store does not hold a commit.
    pub fn blame_line<T: Format<Fault: fair_base::TypedText<Ref: Into<fair_base::Cited>>>>(
        &self,
        at: &CommitId,
        path: &RepoPath,
        line: usize,
    ) -> Result<BlamedLine<T>, GitError> {
        todo!()
    }
}
