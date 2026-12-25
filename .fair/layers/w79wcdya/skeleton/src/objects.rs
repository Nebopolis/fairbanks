//! Objects and refs, read and written with gix: blobs, a tree's files, a
//! commit's message and parent, revisions, and refs read and moved in one
//! transaction that names each ref's value before it. A ref's kind is
//! compared as a value, and a ref that lost a race to another writer is
//! told apart from the store's other failures.

use std::collections::BTreeMap;

use fair_form::{FileOf, Format, Print, Printout, Sink};
use fair_os::{FileStream, WholeFile as _};

use crate::form::Written;
use gix::bstr::BString;
use gix::refs::file::transaction::prepare::{MustNotExist, ReferenceOutOfDate};
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};
use gix::refs::{FullName, Target, TargetRef};

use crate::gitlink::reach;
use crate::store::{facts, failed, find_tree, gix_id, gix_kind, our_id, spelt};
use crate::{
    Cause, FileMode, Git, GitError, GitWriter, Head, RefMove, RefMoveEnd, RefName, RefUnder,
    ReflogReason, Rev, TreeFile,
};
use fair_base::{BlobId, BranchName, CommitId, IdKind, Oid, RepoDir, RepoPath, TreeId};

/// The name gix takes for `name`, which git's own rules already checked.
fn full_name(name: &RefName) -> Result<FullName, GitError> {
    todo!()
}

/// What gix expects a ref to hold before `was`.
fn expected(was: Option<&CommitId>) -> PreviousValue {
    todo!()
}

/// The move of `moves` that did not hold what it expected, as gix's failed
/// transaction names it: a ref that held another value, one that exists
/// where it must not, or one that is gone where it must hold a commit.
fn moved_off(failure: &gix::Error, moves: &[RefMove]) -> Option<RefName> {
    todo!()
}

/// The kind of the object `id`, checked against the kind `K` names, for the ref `name`.
fn of_kind<K: IdKind>(
    repo: &gix::Repository,
    name: &RefName,
    id: gix::ObjectId,
) -> Result<Oid<K>, GitError> {
    todo!()
}

/// The commit `name` holds in `repo`, or `None` when the ref is absent.
pub(crate) fn ref_commit(
    repo: &gix::Repository,
    name: &RefName,
) -> Result<Option<CommitId>, GitError> {
    todo!()
}

/// The object of the kind `K` that `name` holds in `repo`, or `None` when the ref is absent.
fn ref_object<K: IdKind>(
    repo: &gix::Repository,
    name: &RefName,
) -> Result<Option<Oid<K>>, GitError> {
    todo!()
}

/// The HEAD of `repo`, read at once.
pub(crate) fn head(repo: &gix::Repository) -> Result<Head, GitError> {
    todo!()
}

/// Each file of `tree` in `repo` under `dir`, by its repository path: those of the submodule `dir` lies in, where it lies in one, and none of a submodule below it.
pub(crate) fn files_under(
    repo: &gix::Repository,
    tree: &TreeId,
    dir: &RepoDir,
) -> Result<BTreeMap<RepoPath, TreeFile>, GitError> {
    todo!()
}

/// The file at `path` in `tree` in `repo`, a submodule's where `path` lies in one, or `None` when no file is there.
pub(crate) fn file_at(
    repo: &gix::Repository,
    tree: &TreeId,
    path: &RepoPath,
) -> Result<Option<TreeFile>, GitError> {
    todo!()
}

/// `blob` in `repo`, its bytes in gix's buffer.
pub(crate) fn find_blob<'r>(
    repo: &'r gix::Repository,
    blob: &BlobId,
) -> Result<gix::Blob<'r>, GitError> {
    todo!()
}

impl Git {
    /// Stores `value` printed as a blob, streamed into the store.
    ///
    /// # Errors
    /// When the value does not print or the store does not write.
    pub fn write_blob(&self, value: &dyn Print) -> Result<BlobId, GitError> {
        todo!()
    }

    /// Stores the file `file` streams as a blob, whose bytes this crate never holds: a file a program or a person wrote, which the tool only moves.
    ///
    /// # Errors
    /// When the file does not read or the store does not write.
    pub fn write_file(&self, file: FileStream) -> Result<BlobId, GitError> {
        todo!()
    }

    /// Writes `blob` whole as the file at `path`, as a copy a person reads.
    ///
    /// # Errors
    /// When the store does not hold it, or the file does not write.
    pub fn write_out(&self, blob: &BlobId, path: &std::path::Path) -> Result<(), GitError> {
        todo!()
    }

    /// Hands `blob`'s bytes to `into`: the one read of a blob, which a revision's files and [`Git::read`] go through.
    fn open_blob(&self, blob: &BlobId, into: &mut Sink<'_>) -> Result<(), GitError> {
        todo!()
    }

    /// Hands the file at `path` in `tree` to `into`, read from the repository that holds it, a submodule's where `path` lies in one, and says whether a file is there: the one read of a tree's file by its path.
    ///
    /// # Errors
    /// When the store does not hold the tree or the file, or `path` lies in a submodule whose commit no repository here holds.
    pub fn open_at(
        &self,
        tree: &TreeId,
        path: &RepoPath,
        into: &mut Sink<'_>,
    ) -> Result<bool, GitError> {
        todo!()
    }

    /// `blob` read as `F`.
    ///
    /// # Errors
    /// When the store does not hold it.
    pub fn read<F: Format>(&self, blob: &BlobId) -> Result<FileOf<F>, GitError> {
        todo!()
    }

    /// Whether the repository holds the object, which a rewrite and a gc can remove.
    #[must_use]
    pub fn has<K>(&self, oid: &Oid<K>) -> bool {
        todo!()
    }

    /// The commit a person's revision names.
    ///
    /// # Errors
    /// When no commit has that name.
    pub fn resolve(&self, rev: &Rev) -> Result<CommitId, GitError> {
        todo!()
    }

    /// HEAD: the commit it is at and the branch it is on, read at once.
    ///
    /// # Errors
    /// When HEAD does not read.
    pub fn head(&self) -> Result<Head, GitError> {
        todo!()
    }

    /// The commit a ref holds, or `None` when the ref is absent.
    ///
    /// # Errors
    /// When the ref holds no commit, or when the ref does not read.
    pub fn ref_commit(&self, name: &RefName) -> Result<Option<CommitId>, GitError> {
        todo!()
    }

    /// The tree a ref holds, or `None` when the ref is absent. A name under `refs/worktree/` is this checkout's own.
    ///
    /// # Errors
    /// When the ref holds no tree, or when the ref does not read.
    pub fn ref_tree(&self, name: &RefName) -> Result<Option<TreeId>, GitError> {
        todo!()
    }

    /// The refs under the directory `dir`, each with its steps below `dir` and the object of the kind `K` it holds.
    ///
    /// # Errors
    /// When a ref holds no object of that kind, or when the refs do not read.
    pub fn refs<K: IdKind>(&self, dir: &RefName) -> Result<Vec<RefUnder<K>>, GitError> {
        todo!()
    }

    /// The commit each remote's copy of `branch` is at, by the remotes the config names.
    ///
    /// # Errors
    /// When a remote's copy does not read.
    pub fn remote_tips(&self, branch: &BranchName) -> Result<Vec<CommitId>, GitError> {
        todo!()
    }

    /// The first parent of `commit`, or `None` for a root commit.
    ///
    /// # Errors
    /// When the store does not hold `commit`.
    pub fn parent(&self, commit: &CommitId) -> Result<Option<CommitId>, GitError> {
        todo!()
    }

    /// Every parent of a commit, the first one first.
    ///
    /// # Errors
    /// When the store does not hold `commit`.
    pub fn parents(&self, commit: &CommitId) -> Result<Vec<CommitId>, GitError> {
        todo!()
    }

    /// The full message of a commit, trimmed, read as `M`.
    ///
    /// # Errors
    /// When the store does not hold `commit`, or its message is no `M`.
    pub fn message<M: Format<Fault: std::error::Error + Send + Sync + 'static>>(
        &self,
        commit: &CommitId,
    ) -> Result<M, GitError> {
        todo!()
    }

    /// The tree of a commit.
    ///
    /// # Errors
    /// When the store does not hold `commit`.
    pub fn tree_of(&self, commit: &CommitId) -> Result<TreeId, GitError> {
        todo!()
    }

    /// The tree of a commit, or `None` when the store no longer holds it.
    ///
    /// # Errors
    /// When the store does not read.
    pub fn tree_if(&self, commit: &CommitId) -> Result<Option<TreeId>, GitError> {
        todo!()
    }

    /// Each file of a tree under `dir`, by its repository path, with its mode and blob, in path order: those of the submodule `dir` lies in, where it lies in one, and none of a submodule below it.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `dir` lies in a submodule whose commit no repository here holds.
    pub fn files(
        &self,
        tree: &TreeId,
        dir: &RepoDir,
    ) -> Result<BTreeMap<RepoPath, TreeFile>, GitError> {
        todo!()
    }

    /// Whether a tree holds any file under `dir`, stopping at the first file found.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `dir` lies in a submodule whose commit no repository here holds.
    pub fn has_files(&self, tree: &TreeId, dir: &RepoDir) -> Result<bool, GitError> {
        todo!()
    }

    /// The file at `path` in a tree, a submodule's where `path` lies in one, or `None` when no file is there.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `path` lies in a submodule whose commit no repository here holds.
    pub fn file_at(&self, tree: &TreeId, path: &RepoPath) -> Result<Option<TreeFile>, GitError> {
        todo!()
    }

    /// The directory of the submodule `dir` lies in within a tree, the innermost where submodules nest, whether or not `dir` is there; `None` where it lies in none.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `dir` lies in a submodule whose commit no repository here holds.
    pub fn submodule(&self, tree: &TreeId, dir: &RepoDir) -> Result<Option<RepoDir>, GitError> {
        todo!()
    }
}

impl RefMove {
    /// The ref it moves.
    fn name(&self) -> &RefName {
        todo!()
    }

    /// What the ref holds once it moved, none when it is gone.
    fn target(&self) -> Option<Target> {
        todo!()
    }

    /// What it expects the ref to hold before.
    fn expects(&self) -> PreviousValue {
        todo!()
    }
}

/// The edit that brings the ref `name` to `to`, or deletes it for none, while it holds what `expected` says, its reflog saying `why`.
fn edit(
    name: &RefName,
    to: Option<Target>,
    expected: PreviousValue,
    why: ReflogReason,
) -> Result<RefEdit, GitError> {
    todo!()
}

/// What the ref `name` itself holds in `repo`, none when there is no such ref.
fn held(repo: &gix::Repository, name: &RefName) -> Result<Option<Target>, GitError> {
    todo!()
}

/// Whether every move in `moves` already holds its target in `repo`.
fn already_at_target(repo: &gix::Repository, moves: &[RefMove]) -> Result<bool, GitError> {
    todo!()
}

impl GitWriter {
    /// Moves every ref of `moves` in one transaction, its reflog saying `why`: all move, or each that moved goes back. When every ref of `moves` already holds its target, it counts as moved.
    ///
    /// # Errors
    /// When a compare-and-swap move did not find its expected commit, or the store does not read or write. The error names each ref that moved and could not go back.
    pub fn move_refs(&self, moves: &[RefMove], why: ReflogReason) -> Result<(), GitError> {
        todo!()
    }

    /// Moves every ref of `moves` in one transaction, its reflog saying `why`, mapping a stale compare-and-swap refusal through `on_stale` and any other git failure through `on_git`.
    ///
    /// # Errors
    /// `on_stale()` when a compare-and-swap move did not find its expected commit, or `on_git(err)` when the store does not read or write.
    pub fn move_refs_or<E>(
        &self,
        moves: &[RefMove],
        why: ReflogReason,
        on_git: impl FnOnce(GitError) -> E,
        on_stale: impl FnOnce() -> E,
    ) -> Result<(), E> {
        todo!()
    }
}

/// Moves every ref of `moves` in `repo` in one transaction, its reflog saying `why`. Gix moves one ref after another and takes none back when a later one fails, so a failed transaction is taken back here.
pub(crate) fn move_refs(
    git: &GitWriter,
    repo: &gix::Repository,
    moves: &[RefMove],
    why: ReflogReason,
) -> Result<RefMoveEnd, GitError> {
    todo!()
}
