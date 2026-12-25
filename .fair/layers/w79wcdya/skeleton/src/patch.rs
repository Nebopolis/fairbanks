//! A tree's changes file by file: their line counts, a patch as people read
//! it, written from gix's hunks in git's format, the identity of the change
//! a patch makes, hashed from each changed line's kind and bytes as gix gives
//! them, and a person's git patch applied to a tree with `diffy`. A rename's
//! similarity is the score gix's rename detection gave.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

use fair_base::{BlobId, Digest, Rename, RepoDir, RepoPath, TreeId, Unreadable};
use gix::bstr::BStr;
use gix::diff::blob::platform::prepare_diff::Operation;
use gix::diff::blob::unified_diff::{ConsumeHunk, ContextSize, DiffLineKind, HunkHeader};
use gix::diff::blob::{Algorithm, DiffLineStats, InternedInput, ResourceKind, UnifiedDiff};
use gix::object::tree::diff::ChangeDetached;

use fair_form::{Fault, Format, Raw};

use crate::form::GitText;
use crate::store::{failed, find_tree, gix_id, our_id, spelt};
use crate::trees::write_tree;
use crate::{Cause, Diff, FileMode, Git, GitError, Patch, PatchFault, PatchFaultKind, TreeFile};

/// One side of a file's change: its path, mode and object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileSide {
    pub(crate) path: RepoPath,
    pub(crate) mode: FileMode,
    pub(crate) id: gix::ObjectId,
}

/// One file's change between two trees: what it was, what it is, or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FileChange {
    /// A file added.
    Added(FileSide),
    /// A file removed.
    Removed(FileSide),
    /// A file changed, with the similarity in percent gix's rename detection gave, when it found the file renamed.
    Changed {
        from: FileSide,
        to: FileSide,
        renamed: Option<u32>,
    },
}

impl FileChange {
    /// The change from `from` to `to`, none where neither side is a file.
    fn of(
        from: Option<FileSide>,
        to: Option<FileSide>,
        renamed: Option<u32>,
    ) -> Option<FileChange> {
        todo!()
    }

    /// What the file was, none for a file added.
    pub(crate) fn from(&self) -> Option<&FileSide> {
        todo!()
    }

    /// What the file is, none for a file removed.
    pub(crate) fn to(&self) -> Option<&FileSide> {
        todo!()
    }

    /// The path it is known by now: its new path, or a removed file's.
    pub(crate) fn path(&self) -> &RepoPath {
        todo!()
    }

    /// Each path it touches, both names of a rename among them.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &RepoPath> {
        todo!()
    }

    /// The rename it is, when git found its file renamed.
    pub(crate) fn rename(&self) -> Option<Rename> {
        todo!()
    }
}

/// One side of a tree entry's change, when it is a file.
fn side(location: &BStr, mode: gix::objs::tree::EntryMode, id: gix::ObjectId) -> Option<FileSide> {
    todo!()
}

/// A rename's similarity in percent, as git shows it: whole when gix found the two sides the same object.
fn percent(stats: Option<&DiffLineStats>) -> u32 {
    todo!()
}

/// The file change gix reports as `change`, or `None` for a directory or a
/// submodule's link, which are no file of this repository.
fn file_change(change: ChangeDetached) -> Option<FileChange> {
    todo!()
}

/// The changes of files in `repo` from the tree `from`, or no files, to `to`, with renames found when `renames`, in path order.
pub(crate) fn changes(
    repo: &gix::Repository,
    from: Option<&TreeId>,
    to: &TreeId,
    renames: bool,
) -> Result<Vec<FileChange>, GitError> {
    todo!()
}

/// One hunk: its header and each line's kind and bytes, as gix gave them.
pub(crate) struct Hunk {
    header: HunkHeader,
    lines: Vec<(DiffLineKind, Vec<u8>)>,
}

/// What a file's change says line by line.
pub(crate) enum Lines {
    /// One side is binary, so no line is counted.
    Binary,
    /// The lines added and removed, and the hunks with three lines of context.
    Text {
        added: usize,
        removed: usize,
        hunks: Vec<Hunk>,
    },
}

impl Lines {
    /// The lines added and removed, none where one side is binary.
    pub(crate) fn counts(&self) -> Option<(usize, usize)> {
        todo!()
    }
}

/// Keeps each hunk as gix gives it.
struct Hunks(Vec<Hunk>);

impl ConsumeHunk for Hunks {
    type Out = Vec<Hunk>;

    fn consume_hunk(
        &mut self,
        header: HunkHeader,
        lines: &[(DiffLineKind, &[u8])],
    ) -> std::io::Result<()> {
        todo!()
    }

    fn finish(self) -> Vec<Hunk> {
        todo!()
    }
}

/// Writes `hunk` in git's unified format, its lines as their bytes.
fn write_hunk(hunk: &Hunk, out: &mut Vec<u8>) {
    todo!()
}

/// The blob diff of a repository, with git's default algorithm and no
/// conversion of a blob to text, whatever the config says.
pub(crate) struct Differ<'r> {
    repo: &'r gix::Repository,
    cache: gix::diff::blob::Platform,
}

impl<'r> Differ<'r> {
    /// The blob diff of `repo`.
    pub(crate) fn new(repo: &'r gix::Repository) -> Result<Differ<'r>, GitError> {
        todo!()
    }

    /// What `change` says line by line.
    pub(crate) fn lines(&mut self, change: &FileChange) -> Result<Lines, GitError> {
        todo!()
    }

    /// The patch of `changes`, in git's format as people read it.
    pub(crate) fn patch(&mut self, changes: &[FileChange]) -> Result<String, GitError> {
        todo!()
    }

    /// Writes the patch of one file's change.
    fn write(&mut self, change: &FileChange, out: &mut String) -> Result<(), GitError> {
        todo!()
    }

    /// The identity of the change `changes` make: each file's path and the
    /// lines it adds and removes, with whitespace and line numbers left out,
    /// so the same change made on another base has the same identity.
    pub(crate) fn identity(&mut self, changes: &[FileChange]) -> Result<Digest, GitError> {
        todo!()
    }
}

/// A person's patch is read whole at its edge: it reads only when every file it changes names a repository path and changes text.
impl Format for Patch {
    type Fault = PatchFault;

    fn read(raw: Raw<'_>) -> Result<Patch, PatchFault> {
        todo!()
    }
}

/// A patch a text does not read as.
impl From<Fault> for PatchFault {
    fn from(fault: Fault) -> PatchFault {
        todo!()
    }
}

/// A patch travels as the text it was read from.
impl From<Patch> for String {
    fn from(patch: Patch) -> String {
        todo!()
    }
}

/// A patch that travelled is read again where it arrives.
impl TryFrom<String> for Patch {
    type Error = PatchFault;

    fn try_from(written: String) -> Result<Patch, PatchFault> {
        todo!()
    }
}

/// One file of a person's patch, as its header names it, with its text hunks.
struct PatchedFile<'p> {
    /// The file it reads, when it reads one.
    read: Option<RepoPath>,
    /// The file it writes, when it leaves one.
    write: Option<RepoPath>,
    /// Whether the file it reads goes.
    gone: bool,
    /// The mode its header names.
    mode: Option<FileMode>,
    hunks: diffy::Patch<'p, str>,
}

/// A path a patch's header names, as a repository path.
fn named(path: &str) -> Result<RepoPath, PatchFault> {
    todo!()
}

/// The names a patch's `diff --git` lines give, one line a file, in the order `diffy` reads the files.
fn headers(written: &str) -> impl Iterator<Item = &str> {
    todo!()
}

/// How many folders the patch puts before each path of `operation`, whose `diff --git` line names `header`: git's `a/` and `b/`, or others of a person's config, which can leave them out too. The two names of one file are the same only where nothing is put before them.
fn put_before(header: &str, operation: &diffy::patch_set::FileOperation<'_, str>) -> usize {
    todo!()
}

/// Each file of the patch `written`.
fn patched_files(written: &str) -> impl Iterator<Item = Result<PatchedFile<'_>, PatchFault>> {
    todo!()
}

impl PatchedFile<'_> {
    /// Whether the patch takes the file at `path` away from there.
    fn frees(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// The file's text after its hunks, over `before`, as the file at `path`.
    fn applied(&self, before: &str, path: &RepoPath) -> Result<String, GitError> {
        todo!()
    }
}

/// The refusal of a patch at the file at `path`, for `why`.
fn unapplied(path: &RepoPath, why: impl std::error::Error + Send + Sync + 'static) -> GitError {
    todo!()
}

/// Whether a file at one of the paths leaves no room for one at the other: they are one path, or one is a folder of the other.
fn in_one_place(a: &RepoPath, b: &RepoPath) -> bool {
    todo!()
}

impl Git {
    /// The tree `base` with a person's git patch `patch` applied, each file's hunks by `diffy`. As `git apply` does, it refuses a patch that reads a file which is not there, or that makes a file where one is that the patch does not take away.
    ///
    /// # Errors
    /// When the patch does not read or apply, or when the store does not hold `base`.
    pub fn apply_patch(&self, base: &TreeId, patch: &Patch) -> Result<TreeId, GitError> {
        todo!()
    }
}
