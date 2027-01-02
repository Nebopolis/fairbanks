//! Git access: one repository's objects, trees, refs, history, merges and
//! checkouts. Objects, trees, refs, history, merges, blame and patches are
//! read as values with gix, and objects and refs are written with it, each
//! ref move a transaction that names the value the ref holds before it, so
//! no read parses what git prints for people. Each read passes the options
//! its answer depends on, such as rename tracking, so no user config changes
//! what it gives. A repository whose ref store or object hash gix does not
//! read is refused when it opens. Ids, ref names and kinds cross between gix
//! and this crate as values, never as text. A tree's path that runs through
//! a submodule's link reads on in the submodule's repository, at the commit
//! the link pins.
//!
//! A file of a person's checkout becomes a blob by one rule: one read and
//! one write, each through the repository's filter pipeline, so a person's
//! clean and smudge filters, `eol` attributes and `core.autocrlf` hold
//! wherever a checkout's file is read, stored, compared or written. The git
//! binary runs through `fair-os`, to its caller's bound, only where git acts
//! on a working tree: a land's two-way checkout, a worktree made, reset or
//! removed, a switch, a check checkout written from a tree, and a checkout's
//! files as they stand, and where it fills a folder its caller has just made.
//!
//! A failure is a [`GitError`], whose `Fails::failure` says whose
//! failure it is. A ref that did not hold what its move expected fails the
//! transaction with a refusal error, so no caller reads refs again to learn
//! why a transaction did not move.
//! A field that holds words holds another program's, never this
//! crate's: this crate's own reasons are cases. A land git or this crate refuses over a
//! person's edits is a [`Refusal`], which only this crate builds. It knows
//! none of its users: what its runs carry, who a fixed commit is written by
//! and which folders a checkout's untracked reads leave out are given as
//! values in a [`GitCaller`]. A revision a person writes is a [`Rev`],
//! checked where it enters.
//!
//! Whether a checkout's file differs from a tree is one rule, [`Git::edited`]'s,
//! and [`Git::stored_edits`] stores what it finds, each file read once.
//!
//! A [`Git`] reads. The objects it makes, whether gix or the git binary
//! writes them, whatever their size, go to an object directory its opening's
//! handles share, in the repository's git directory and apart from its
//! store, which their reads read beside the store, until [`Git::writer`]
//! moves them into the store, once no call is in flight, and removes the
//! directory. An opening removes each such directory a process that ended
//! left. Every write of a ref, a checkout's file, the local exclude file or
//! a worktree of a repository somebody works in is a [`GitWriter`]'s, which
//! only [`Git::writer`] makes. [`start_repository`], [`add_submodule`] and
//! [`commit_everything`] take no claim: they fill a folder their caller has
//! just made, which nobody else holds yet, with the git binary.
//!
//! The methods of [`Git`] and [`GitWriter`] sit in the module of what they touch: `open` for
//! a repository, its git directories and its checkouts, `objects` for
//! objects and refs, `trees` for trees, commits and merges, `history` for a
//! line's commits, `checkout` for a checkout's files, `land` for a branch
//! moved onto a commit, and `worktrees` for worktrees and check checkouts.
//! `submodules` what a repository that holds others is made of,
//! `patch` writes and applies patches, `walk` lists a checkout's files under
//! the rules each read names, and `store` turns this crate's values into
//! gix's and holds the objects an opening's reads make.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

use fair_base::{
    BlobId, BranchName, CommitId, Foreign, ObjectId, Oid, RepoDir, RepoPath, TreeId, Unparsed,
    Unreadable, oid,
};
use fair_checkout::{CheckoutError, Claim, Claimed};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// A checkout's files: the one read and the one write of a checkout's file, its tree as it stands, its untracked and edited files, files git does not track moved, the exclude file, a switch.
mod checkout;
/// The merge driver a repository's config has git run.
mod driver;
/// What a git failure says to a person.
mod error;
/// The forms git's answers are read into, and the print of the bytes this crate makes for git.
mod form;
/// A tree's directories read on through its submodules' links.
mod gitlink;
/// A line's history: its commits, what each changed by its own diff, and blame.
mod history;
/// A branch moved onto a commit in the checkout that has it, with the files git does not track that move beside it.
mod land;
/// A file's mode as git writes it, and as a checkout's file has it.
mod mode;
/// Ref names and steps, path rules and revisions, each checked once where it is made.
mod names;
/// Objects and refs: blobs read and written, revisions resolved, refs read and moved in one transaction.
mod objects;
/// A repository opened from one of its checkouts, its git directories, its checkouts, and its default branches.
mod open;
/// A patch as people read it, written from gix's hunks, and a person's patch applied to a tree.
mod patch;
/// How the git binary runs: one command builder, through `fair-os`'s runner.
mod run;
/// The repository as gix holds it: this crate's ids, paths, kinds and modes as gix's, a gix failure as a [`GitError`], the one read of a commit's facts, the object directory an opening's reads write to and its move into the store.
mod store;
/// A repository that holds others as submodules, made on disk.
mod submodules;
/// Trees and commits built, compared and merged.
mod trees;
/// A checkout's files walked as gix's directory walk lists them, for one of the reads this crate makes.
mod walk;
/// Worktrees made, reset and removed, and a check checkout written from a tree.
mod worktrees;

pub use driver::MergeDriver;
pub use submodules::{Landed, Module, add_submodule, commit_everything, modules, start_repository};

/// The environment variable name a caller stamps on every git run: non-empty ASCII, holding no `=`, NUL, or whitespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnvMark(pub(crate) &'static str);

/// A single-line reflog reason the program writes: non-empty, holding no line break or NUL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReflogReason(pub(crate) &'static str);

/// One side's label on a merge's conflict markers: non-empty, holding no line break, tab, or NUL, and no space at either end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MarkerLabel(pub(crate) &'static str);

/// A file-name ending a [`PathRule`] matches: non-empty, holding no slash or glob character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileEnding(pub(crate) &'static str);

/// What a caller gives git access once, when it opens a repository: the values git access holds for its user and names nowhere else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCaller {
    /// The environment variable every git run carries, set to `1`, so a hook tells the caller's runs from a person's.
    pub mark: EnvMark,
    /// Who a fixed commit is written by.
    pub identity: Identity,
    /// The folders under a checkout's root that its untracked reads never list.
    pub leaves_out: Vec<RepoDir>,
    /// How long one run of the git binary may take before its process group is killed.
    pub bound: Duration,
}

/// Who a commit is written by: a validated name and email, built at compile time through `fair_base::fixed!` from `"Name <email>"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The name.
    pub(crate) name: &'static str,
    /// The email.
    pub(crate) email: &'static str,
}

/// The mode of a file a tree holds as a blob; a directory and a submodule's link are no file, so no mode names them.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FileMode {
    /// A regular file.
    File,
    /// An executable file.
    Executable,
    /// A symbolic link.
    Symlink,
}

/// A file as a tree holds it: its mode and its blob.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct TreeFile {
    /// Its mode.
    pub mode: FileMode,
    /// Its blob.
    pub blob: BlobId,
}

/// The changes between two trees, by path: each path's new file, or `None` where the path was removed.
pub type Diff = BTreeMap<RepoPath, Option<TreeFile>>;

/// A rendered unified diff as people read it, written from gix's hunks; may include binary notices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffText(pub(crate) String);

/// Untracked files of a checkout, each read once through the filters and streamed into a blob of the opening's own objects, held by its id, by path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckoutFiles(BTreeMap<RepoPath, TreeFile>);

/// Why a git operation failed, which only this crate makes, so its words are git's as this crate reports them. Another crate reads it through `Fails::failure` and [`GitError::file`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitError(pub(crate) Cause);

/// Why a git operation failed. A case this crate acts on is its own; the store's other failures are one case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// A run of the git binary ended other than with success and its whole answer: it failed, it still ran at the caller's bound so its process group was killed, or it printed more than a run keeps. Its end is as `fair-os` gave it.
    Ran {
        /// Its arguments.
        args: run::Args,
        /// How it ended and what it printed.
        end: Box<fair_os::End>,
    },
    /// The git binary did not start.
    Start {
        /// Why, as the operating system's kind of error.
        kind: std::io::ErrorKind,
    },
    /// The repository's objects or refs did not read or write.
    Store {
        /// What was asked.
        what: &'static str,
        /// What gix said.
        said: Foreign,
    },
    /// A filter of the repository's attributes delayed its answer where a file is written whole, as git's own checkout refuses.
    FilterDelayed {
        /// The file.
        path: RepoPath,
    },
    /// A run of the git binary ended well and printed what does not read as its answer.
    Unanswered {
        /// Its arguments.
        args: run::Args,
        /// What it printed.
        printed: Box<fair_os::Emitted>,
    },
    /// A file did not read or write: a checkout's file, the local exclude file, or a check checkout's git files.
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        kind: std::io::ErrorKind,
    },
    /// No commit has the name.
    NoCommit {
        /// The revision.
        rev: Rev,
    },
    /// The repository holds no such object, as after a gc.
    Missing {
        /// The object.
        object: ObjectId,
    },
    /// The checkout that holds a directory was not found, or its claim was not taken.
    Checkout(CheckoutError),
    /// A ref holds an object of another kind than the read asks for.
    WrongKind {
        /// The ref.
        name: RefName,
        /// The kind asked for.
        wanted: oid::ObjectKind,
    },
    /// A person's patch does not apply to the tree.
    PatchRefused(PatchFault),
    /// The repository's config names no author to write a commit by.
    NoIdentity,
    /// A file whose text is asked for is there and does not decode: the file's own fault.
    Unreadable(Unreadable),
    /// The file has no such line to blame.
    NoLine {
        /// The file.
        path: RepoPath,
        /// The line, from 1.
        line: usize,
    },
    /// A ref did not hold what its compare-and-swap move expected, so no ref of the transaction moved.
    RefMoved {
        /// The ref that moved.
        name: RefName,
    },
    /// A transaction failed after it moved some refs, and these could not go back, so they hold what the transaction wrote.
    PartMoved {
        /// The refs that stay moved.
        refs: Vec<RefName>,
        /// Why the transaction failed, as gix said.
        said: Foreign,
    },
    /// The index holds files that neither branch of a switch does, where the branch switched to has a folder or a file of its own.
    StagedInTheWay {
        /// The files.
        paths: Vec<RepoPath>,
    },
    /// The claim a writer was asked under is on another checkout.
    ClaimElsewhere {
        /// The checkout the claim is on.
        claimed: PathBuf,
    },
    /// Another worktree stands inside the one to remove, and would go with it.
    WorktreeInside {
        /// The worktree inside.
        inside: PathBuf,
    },
    /// A path runs through the link of the submodule at `submodule`, which pins `commit`, and no repository here holds that commit, as when the submodule is not initialized: the checkout's state.
    Unheld {
        /// The submodule's directory.
        submodule: RepoDir,
        /// The commit its link pins.
        commit: CommitId,
    },
}

/// A person's unified diff, as `git diff` prints it: each file it changes names a repository path and changes text. Only its read makes one, and it travels as the text it was read from.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, fair_base::TextSchema,
)]
#[serde(try_from = "String", into = "String")]
pub struct Patch(String);

/// Why a person's patch does not apply to a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchFault(pub(crate) PatchFaultKind);

/// Why a person's patch does not apply to a tree, each case made only here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PatchFaultKind {
    /// The text does not read as a patch, as the patch reader says.
    Unread {
        /// What the reader said.
        said: Foreign,
    },
    /// A file's name in the patch is no repository path: the name as the patch writes it, as its read refuses it.
    NoPath(Unparsed),
    /// A file's patch is binary, which this crate does not apply.
    Binary {
        /// The file.
        path: RepoPath,
    },
    /// A file's hunks do not apply to its bytes, as the patch reader says.
    Unapplied {
        /// The file.
        path: RepoPath,
        /// What the reader said.
        said: Foreign,
    },
}

/// A ref's full name, such as `refs/heads/main`: no step empty, `.` or `..`, and no character git refuses.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RefName(Cow<'static, str>);

/// One step of a ref's name, which a ref joins as its last step: a word git takes between two slashes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RefStep(Cow<'static, str>);

/// Paths named by one rule: a file or a folder with all it holds, by its path from a checkout's top, or every file whose name ends with a literal the program writes. The one rule gives a read its pathspec, the local exclude file its line, and a path its test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathRule(names::Rule);

/// A revision a person writes, such as `HEAD~2`, a branch or an id: one line, not empty, holding no NUL, and no option. It is saved as its text.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::SavedWord, fair_base::TextSchema,
)]
pub struct Rev(String);

/// One ref's move in a transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefMove {
    /// Points the ref at an object of any kind, whatever it held.
    Point {
        /// The ref.
        name: RefName,
        /// The object.
        to: ObjectId,
    },
    /// Moves the ref to a commit only while it holds `was`, or is absent when `was` is `None`; else the transaction fails, refused by the ref's state.
    Move {
        /// The ref.
        name: RefName,
        /// The commit.
        to: CommitId,
        /// What it holds now.
        was: Option<CommitId>,
    },
    /// Deletes the ref, whatever it held.
    Delete {
        /// The ref.
        name: RefName,
    },
    /// Deletes the ref only while it holds the commit `was`; else the transaction fails, refused by the ref's state.
    DeleteFrom {
        /// The ref.
        name: RefName,
        /// What it holds now.
        was: CommitId,
    },
}

/// How a ref transaction ended: every ref moved, or one did not hold what its move expected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RefMoveEnd {
    /// Every ref moved, or already held its target.
    Moved,
    /// A ref did not hold what its move expected, so no ref of the transaction moved.
    Stale(RefName),
}

/// A ref under a directory of refs: its full name, its steps below the directory, and the object of the kind `K` it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefUnder<K> {
    /// Its full name.
    pub name: RefName,
    /// Its steps below the directory, the first one first.
    pub steps: Vec<RefStep>,
    /// The object it holds.
    pub object: Oid<K>,
}

/// A three-way merge's end: the merged tree, with conflict markers where the paths that conflict, none for a clean merge, meet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    tree: TreeId,
    conflicting: Vec<RepoPath>,
}

/// The words a merge's conflict markers name each side by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Labels {
    /// The side both started from.
    pub base: MarkerLabel,
    /// Our side, whose lines come first.
    pub ours: MarkerLabel,
    /// Their side, whose lines come second.
    pub theirs: MarkerLabel,
}

/// A commit as a line's history holds it, its author's name read as `A` and its message as `M`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggedCommit<A, M> {
    /// The commit.
    pub commit: CommitId,
    /// Its author's name.
    pub author: A,
    /// It has more than one parent.
    pub merge: bool,
    /// Its full message.
    pub message: M,
}

/// One path of a diff, with its line counts, `None` for a binary file.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stat {
    /// The path, or a renamed file's new path.
    pub path: RepoPath,
    /// The lines added.
    pub added: Option<usize>,
    /// The lines removed.
    pub removed: Option<usize>,
}

/// What blame names for one line, its text read as `T`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlamedLine<T> {
    /// The commit that last changed the line.
    pub commit: CommitId,
    /// The line's text.
    pub text: T,
}

/// The HEAD of a checkout, read at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    /// The commit it is at, `None` before the first commit.
    pub commit: Option<CommitId>,
    /// The branch it is on, `None` when detached.
    pub branch: Option<BranchName>,
}

/// A file of a checkout that git does not track, such as one the local exclude file hides, moved from what it was to what it becomes. Its contents are compared by blob alone, so a mode a person or `core.fileMode` changed is no edit. Where the checkout holds `now`'s blob already, nothing is written and nothing was edited. Where it holds `was`'s blob or one of `earlier`, the move writes `now`. Else a person edited the file, and it stays as they left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMove {
    /// The file.
    pub path: RepoPath,
    /// What the move is from, `None` for no file; an undo of the move writes it back.
    pub was: Option<TreeFile>,
    /// Earlier contents the checkout may hold in place of `was`, which the move writes over too.
    pub earlier: Vec<BlobId>,
    /// What it holds after, `None` to remove it.
    pub now: Option<TreeFile>,
}

/// A branch's move onto a commit, in the checkout whose HEAD is on the branch.
#[derive(Clone, Copy, Debug)]
pub struct Land<'a> {
    /// The commit the branch moves to; `onto` itself when only files git does not track and refs move.
    pub change: &'a CommitId,
    /// The commit HEAD and the branch are at, which the land is built on.
    pub onto: &'a CommitId,
    /// The branch.
    pub branch: &'a BranchName,
    /// The files git does not track that move with it.
    pub files: &'a [FileMove],
    /// What the local exclude file hides once those files are written, for as long as the land holds.
    pub exclude: &'a [PathRule],
    /// The refs that move in the branch's transaction.
    pub with: &'a [RefMove],
    /// What the reflog says of the transaction.
    pub why: ReflogReason,
}

/// A land refused over a person's edits, which only this crate builds: the paths in the way and who refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    paths: Vec<RepoPath>,
    by: Refuser,
}

/// Who refused a land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refuser {
    /// Files the index does not hold sit where the change writes, which git's two-way checkout would overwrite.
    InTheWay,
    /// Files git does not track that the land moves hold neither what they were nor what they become.
    Edited,
    /// Git's two-way checkout, with what it printed.
    Checkout(fair_os::Printed),
}

/// How a branch's move ended, its land read as `T`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Landing<T = ()> {
    /// It moved.
    Landed(T),
    /// It was refused over a person's edits, and nothing moved.
    Refused(Refusal),
    /// HEAD left the branch, or the branch or a ref moved with it moved off the commit the move was built on, and nothing moved.
    Stale,
    /// No ref moved, and the checkout did not go back over the files its refusal names: a person's edits, or files a git that ended part way may have half written. It holds the change's files, tracked and not, some or all of them. The land is still begun: [`GitWriter::undo_land`] settles it once the edits are out of the way.
    Unrestored(Refusal),
}

/// Why a land's refs did not move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unmoved {
    /// A ref moved off what the land was built on.
    Stale,
    /// Git failed, a run past the caller's bound among it.
    Failed(GitError),
}

/// The default branches: origin's HEAD, `init.defaultBranch`, `main` and `master`, in that order, each once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defaults {
    names: Vec<BranchName>,
}

/// Where a copy of a default branch is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The local branch.
    Local,
    /// Origin's copy.
    Origin,
}

/// One copy of a default branch and the commit it is at now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tip {
    /// Which copy it is.
    pub side: Side,
    /// The commit it is at.
    pub commit: CommitId,
}

/// A repository, opened from one of its checkouts for one caller, to read. Each object it makes goes to the object directory its opening's handles share until [`Git::writer`] moves them into the repository's store, and to the store from then on. It writes no ref, no checkout's file, no exclude file and no worktree.
#[derive(Clone, Debug)]
pub struct Git {
    /// The checkout's root.
    root: fair_base::Resolved,
    /// The root of the repository's main checkout.
    main: fair_base::Resolved,
    /// What the caller gave.
    caller: Arc<GitCaller>,
    /// The repository as gix opened it, and where its opening's objects are.
    gix: store::Gix,
}

/// Git access that writes the repository: refs moved, a land and its undo, a checkout's untracked files moved, the local exclude file, a switch and worktrees, beside every read of the [`Git`] it holds. Only [`Git::writer`] makes one.
#[derive(Clone, Debug)]
pub struct GitWriter {
    git: Git,
}

/// A writer reads as the repository it writes.
impl std::ops::Deref for GitWriter {
    type Target = Git;

    fn deref(&self) -> &Git {
        &self.git
    }
}
