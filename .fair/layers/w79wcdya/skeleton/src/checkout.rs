//! A checkout's files. One private read and one private write turn a file
//! of the checkout into a blob and a blob into a file, each through the
//! repository's filter pipeline, and every public read and write here goes
//! through them: the tree of what a checkout holds now, its untracked and
//! edited files, its untracked files read once and stored, files git does
//! not track moved, its local exclude file, and a switch of its branch.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use fair_form::{Fault, Format, OneLine, Raw};
use fair_os::{Disk, FileStream, Scratch, WholeFile as _};
use gix::bstr::ByteSlice as _;
use gix::filter::plumbing::driver::apply::{Delay, MaybeDelayed};
use gix::filter::plumbing::pipeline::convert::{ToGitOutcome, ToWorktreeOutcome, to_worktree};

use std::os::unix::ffi::OsStrExt as _;

use crate::form::Written;
use crate::land::staged_in_the_way;
use crate::objects::{files_under, find_blob, head, ref_commit};
use crate::run::GitRun;
use crate::store::{facts, failed, our_id, spelt};
use crate::trees::diff;
use crate::walk::Walk;
use crate::{
    Cause, CheckoutFiles, Diff, FileMode, FileMove, Git, GitError, GitWriter, PathRule, RefMove,
    RefName, ReflogReason, TreeFile,
};
use fair_base::{BlobId, BranchName, ObjectId, RepoDir, RepoPath, TreeId};

/// A file operation on `path` failed.
pub(crate) fn io(path: &Path, err: &std::io::Error) -> GitError {
    todo!()
}

/// What a checkout holds at a path that a [`FileMove`] names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// What the move writes, already.
    Now,
    /// What the move is from.
    Was,
    /// Neither: a person edited it.
    Edited,
}

impl Held {
    /// Whether a person edited it.
    pub(crate) fn edited(self) -> bool {
        todo!()
    }

    /// Whether it holds what the move is from, so the move writes it.
    pub(crate) fn was(self) -> bool {
        todo!()
    }
}

impl FileMove {
    /// What the checkout holds, as the blob `held`, to this move.
    pub(crate) fn held(&self, held: Option<&BlobId>) -> Held {
        todo!()
    }

    /// The move that brings the file back to what it was.
    pub(crate) fn undone(&self) -> FileMove {
        todo!()
    }
}

/// What a read of a checkout's edits makes of the blob of a file that differs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditBlobs {
    /// Its id alone.
    Hashed,
    /// The blob, written.
    Stored,
}

/// A checkout's files as git reads them, and as a writer writes them:
/// through the repository's filter pipeline, which a person's attributes and
/// config drive.
pub(crate) struct CheckoutIo<'r> {
    root: &'r Path,
    repo: &'r gix::Repository,
    pipeline: gix::filter::Pipeline<'r>,
    index: gix::worktree::IndexPersistedOrInMemory,
}

impl<'r> CheckoutIo<'r> {
    /// The files of the checkout at `root` of `repo`.
    pub(crate) fn of(
        root: &'r Path,
        repo: &'r gix::Repository,
    ) -> Result<CheckoutIo<'r>, GitError> {
        todo!()
    }

    /// The file at `path` as git would store it, read once through the filters and streamed into its blob, which is hashed or written to the opening's own objects as `blobs` says; `None` when no file is there. An external filter's output has no length to hash it by as it streams, so it is written either way.
    fn read(&mut self, path: &RepoPath, blobs: EditBlobs) -> Result<Option<TreeFile>, GitError> {
        todo!()
    }

    /// The blob of the file at `path` as git would store it, or `None`.
    pub(crate) fn blob(&mut self, path: &RepoPath) -> Result<Option<BlobId>, GitError> {
        todo!()
    }

    /// The file at `path` as git would store it, or `None`, its mode the index's where the repository's config says the disk keeps none.
    pub(crate) fn file(&mut self, path: &RepoPath) -> Result<Option<TreeFile>, GitError> {
        todo!()
    }

    /// The file the index holds at `path`, unconflicted, or `None`.
    pub(crate) fn staged(&self, path: &RepoPath) -> Option<TreeFile> {
        todo!()
    }

    /// The paths the index holds.
    pub(crate) fn tracked(&self) -> BTreeSet<&[u8]> {
        todo!()
    }

    /// The files the index holds, in path order; a submodule's link is none.
    pub(crate) fn staged_files(&self) -> impl Iterator<Item = RepoPath> + '_ {
        todo!()
    }

    /// Whether git keeps the file at `path` out of the checkout, as a sparse checkout does.
    pub(crate) fn is_skipped(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// The files the index holds that `named` names and HEAD's tree does not hold, as a person's `git add` of a new file leaves them, which git calls neither untracked nor committed.
    fn added(&self, named: impl Fn(&RepoPath) -> bool) -> Result<Vec<RepoPath>, GitError> {
        todo!()
    }
}

/// The repository's local exclude file, which every checkout shares.
pub(crate) struct ExcludeFile {
    info: PathBuf,
}

impl ExcludeFile {
    pub(crate) fn of(git: &GitWriter) -> ExcludeFile {
        todo!()
    }

    fn path(&self) -> PathBuf {
        todo!()
    }

    /// Its bytes, none when there is no file.
    fn bytes(&self) -> Result<Vec<u8>, GitError> {
        todo!()
    }

    /// Adds the line of each of `rules` it does not hold, in one write, and
    /// gives the lines it added.
    pub(crate) fn add(&self, rules: &[PathRule]) -> Result<Vec<String>, GitError> {
        todo!()
    }

    /// Takes each of `lines` out, in one write.
    pub(crate) fn remove(&self, lines: &[String]) -> Result<(), GitError> {
        todo!()
    }
}

/// The local exclude file's bytes, git's and a person's lines, which this crate adds lines to and takes its own out of as they are.
struct Excludes(Vec<u8>);

impl Format for Excludes {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Excludes, Fault> {
        todo!()
    }
}

impl CheckoutFiles {
    /// Each file read, by path, with its mode and its blob.
    pub fn iter(&self) -> std::collections::btree_map::Iter<'_, RepoPath, TreeFile> {
        todo!()
    }
}

impl<'a> IntoIterator for &'a CheckoutFiles {
    type Item = (&'a RepoPath, &'a TreeFile);
    type IntoIter = std::collections::btree_map::Iter<'a, RepoPath, TreeFile>;

    fn into_iter(self) -> Self::IntoIter {
        todo!()
    }
}

impl Git {
    /// The tree of the checkout's files as they stand, untracked ones included and ignored ones left out, but for those `local` names and those a person staged; the checkout's index is not touched. Git's own add stores each file, through the same filters as every read here.
    ///
    /// # Errors
    /// When git fails.
    pub fn snapshot(&self, local: &[PathRule]) -> Result<TreeId, GitError> {
        todo!()
    }

    /// The untracked files `rules` name that the repository's own ignore files and the user's global one do not hide, leaving out the caller's folders, each read once as git would store it and streamed into a blob of the opening's own objects, which [`Git::read`] reads.
    ///
    /// # Errors
    /// When the checkout or a file does not read, or the blob does not write.
    pub fn read_untracked(&self, rules: &[PathRule]) -> Result<CheckoutFiles, GitError> {
        todo!()
    }

    /// The files `within` names that the checkout holds otherwise than `tree` does, untracked and newly staged ones included, a missing one among them: the one rule of a checkout's file that differs from a tree. Each file is read once, and no object is written.
    ///
    /// # Errors
    /// When the store or a file does not read.
    pub fn edited(&self, tree: &TreeId, within: &[PathRule]) -> Result<Vec<RepoPath>, GitError> {
        todo!()
    }

    /// The files [`Git::edited`] finds against `tree` among the files each set of rules in `within` names, stored as git would store them, `None` for a file the checkout no longer holds: the diff that brings `tree` to the checkout within those rules. Each file is read once, and only those the diff holds are stored.
    ///
    /// # Errors
    /// When the store or a file does not read, or the store does not write.
    pub fn stored_edits(&self, tree: &TreeId, within: &[&[PathRule]]) -> Result<Diff, GitError> {
        todo!()
    }

    /// The files of `read`, and each other untracked or newly staged file `within` names, stored as git would store them: the diff that brings an empty tree to them. A file `read` holds is its blob already, so each file is read once.
    ///
    /// # Errors
    /// When the checkout or a file does not read, or the store does not write.
    pub fn store_untracked(
        &self,
        read: CheckoutFiles,
        within: &[PathRule],
    ) -> Result<Diff, GitError> {
        todo!()
    }

    /// The edits of the checkout against `tree` among the files every set
    /// of rules in `within` names, each file read once, or taken from `read`
    /// where it holds the file, its blob made as `blobs` says.
    fn edits(
        &self,
        tree: Option<&TreeId>,
        within: &[&[PathRule]],
        blobs: EditBlobs,
        CheckoutFiles(mut read): CheckoutFiles,
    ) -> Result<Diff, GitError> {
        todo!()
    }

    /// The checkout that has `branch` checked out, if any, its root as [`fair_checkout::Checkout::all`] names it.
    ///
    /// # Errors
    /// When the worktrees do not read.
    pub fn checkout_of(&self, branch: &BranchName) -> Result<Option<PathBuf>, GitError> {
        todo!()
    }
}

impl GitWriter {
    /// Writes each of `files` where the checkout still holds what it was, then points `record`, the refs that record what the checkout's files hold, in one transaction whose reflog says `why`. Gives the paths a person edited, which stay as they are.
    ///
    /// # Errors
    /// When the store does not hold a blob, a file does not read or write, or the store does not write.
    pub fn lay(
        &self,
        files: &[FileMove],
        record: &[(RefName, ObjectId)],
        why: ReflogReason,
    ) -> Result<Vec<RepoPath>, GitError> {
        todo!()
    }

    /// Writes each of `files` where the checkout still holds what it was, through the filters, and gives the paths a person edited, which stay as they are.
    fn move_files(&self, files: &[FileMove]) -> Result<Vec<RepoPath>, GitError> {
        todo!()
    }

    /// Writes `file` where the checkout `checkout` reads still holds what it was. Gives how the checkout held it.
    pub(crate) fn moved(
        &self,
        checkout: &mut CheckoutIo<'_>,
        file: &FileMove,
    ) -> Result<Held, GitError> {
        todo!()
    }

    /// Writes `file` at `path` of this writer's checkout through the filters `checkout` reads with, or removes the file when it is `None`.
    pub(crate) fn write(
        &self,
        checkout: &mut CheckoutIo<'_>,
        path: &RepoPath,
        file: Option<&TreeFile>,
    ) -> Result<(), GitError> {
        todo!()
    }

    /// Writes `file`, the checkout's file at `path`, at `at` in this writer's checkout, where no link is and no folder above it may be one.
    fn write_at(
        &self,
        checkout: &mut CheckoutIo<'_>,
        path: &RepoPath,
        file: &TreeFile,
        at: &Path,
    ) -> Result<(), GitError> {
        todo!()
    }

    /// Adds the line that hides what each of `rules` names to the repository's local exclude file, each once, in one write.
    ///
    /// # Errors
    /// When the file does not read or write.
    pub fn exclude(&self, rules: &[PathRule]) -> Result<(), GitError> {
        todo!()
    }

    /// Switches the checkout to `branch`, made at HEAD when it does not exist; uncommitted changes stay, and so does every file git does not track.
    ///
    /// # Errors
    /// When git fails, or refuses over a file in the way.
    pub fn switch(&self, branch: &BranchName) -> Result<(), GitError> {
        todo!()
    }
}
