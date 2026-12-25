//! A repository opened for a reader or started for a host, and its reads
//! that need no conversion between kinds: its head, a read commit's files,
//! blobs, commits built on read commits, the default branches' reach of a
//! code commit, the job's marks, and the finish of a job.

use crate::error::GitResult as _;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_git::Side;

use crate::journal::JOBS_REFS;
use crate::layouts::{Layout, Local, tooled};
use crate::read::{Reader, TreeFiles};
use crate::{
    Claim, CodeCommit, CommitMessage, DefaultReach, DesignAtFinish, DesignCommit, DesignFinish,
    JobHash, JobRefs, Laid, LineOf, LocalFiles, NamedLine, OnLine, Opening, PathRule,
    ProjectCommit, ProjectError, ProjectFailed, ProjectRefused, ReadCommit, RefName, Repository,
    Rev, Reversed, Snapshot, Started, ViewCommit, Whole, Worktree, Writer,
};
use fair_base::{
    BlobId, BranchName, CommitId, FileOf, Files, RepoDir, RepoPath, Sink, Spelt, TreeId,
    Unreadable, oid,
};
use fair_form::{Format, Print};
use fair_os::{Disk, FileStream};
use fair_ties::TiesTable;

use crate::edits::Stored;

/// The files of no tree: a native project's shared files apart from its own, which it has none of.
struct NoFiles;

impl Files for NoFiles {
    fn open(&self, _: &RepoPath, _: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, _: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }

    fn is_file(&self, _: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, _: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }
}

impl JobRefs {
    /// How many refs the job keeps.
    #[must_use]
    pub fn count(&self) -> usize {
        todo!()
    }

    /// Whether a tooled job's design branch is among them, which may hold the only copy of its landed design.
    #[must_use]
    pub fn design(&self) -> bool {
        todo!()
    }
}

/// An earlier set of a resolve folder's copies, by its number from 1, the oldest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, fair_base::Numbered)]
#[numbered(prefix = "earlier", what = "earlier set of copies")]
pub(crate) struct Earlier(usize);

impl Earlier {
    /// The set after `last`, the first when there is none.
    pub(crate) fn after(last: Option<Earlier>) -> Earlier {
        todo!()
    }
}

/// The name of the folder that keeps an earlier set of copies: the resolve folder's name, a dot and the set.
#[derive(fair_base::Spelled)]
#[spelled(sep = ".", what = "earlier set's folder", from_end)]
struct EarlierSet {
    folder: RepoPath,
    set: Earlier,
}

/// The system spells a folder's name, which this crate reads with `Spelt`.
impl fair_form::Spells for EarlierSet {}

impl Repository {
    /// Takes the claim on the checkout `root` for this process, making its runtime folder, or `None` while a live process holds it.
    ///
    /// # Errors
    /// When the runtime folder or the claim file cannot be made.
    pub fn claim(root: &Path) -> Result<Option<Claim>, ProjectError> {
        todo!()
    }

    /// The repository of the checkout that holds `dir`, for a reader with no host, its layout found by the one rule a start uses, from what the checkout and its refs hold. Nothing it reads writes the repository, through it, a snapshot or a worktree it gives: an object a read makes, such as a view, a tree a change writes over a snapshot or the files of a checkout as they stand, goes to an object directory of this opening's own in the repository's git directory, apart from its store, which every read of it and the git binary it runs read beside the store, until a [`Repository::writer`] moves them into the store and removes the directory. An open removes each such directory a process that ended left.
    ///
    /// # Errors
    /// When no repository holds `dir`, or git fails.
    pub fn open(dir: &Path, opening: &Opening) -> Result<Repository, ProjectError> {
        todo!()
    }

    /// The repository `reader` reads, laid out natively until its layout is read.
    fn of(reader: Reader) -> Repository {
        todo!()
    }

    /// Starts the repository of the checkout `claim` holds for a host: reads the layout its design asks for and prepares it as a read, then stores what the read made through a writer, and writes the tooled design branches, the local exclude lines of the caller's folders and the tooled local files the checkout lays from the job's design. A refused start leaves the repository as it was.
    ///
    /// # Errors
    /// When HEAD is detached, git or a write fails, the design refuses the layout it asks for, or the checkout's own edits do not merge with the job's design.
    pub fn start(claim: &Claim, opening: &Opening) -> Result<Started, ProjectError> {
        todo!()
    }

    /// The writer of this repository's checkout under `claim`, the one holder of git access that writes. Once no read of the repository is in flight, the objects its reads made move into its store and their directory goes, and every later one is stored.
    ///
    /// # Errors
    /// The claim is on another checkout, or the store does not write.
    pub fn writer<'r>(&'r self, claim: &'r Claim) -> Result<Writer<'r>, ProjectError> {
        todo!()
    }

    /// The folder beside `resolve` that keeps the earlier set of copies `set`.
    pub(crate) fn earlier_resolve(resolve: &Path, set: Earlier) -> Option<PathBuf> {
        todo!()
    }

    /// Removes the folder a tooled finish resolves its design merge in, and every earlier set of its copies, once the job they served ended.
    pub(crate) fn drop_resolves(resolve: &Path) {
        todo!()
    }

    /// Each earlier set of resolve copies beside `resolve`, with its number, oldest first.
    pub(crate) fn earlier_resolves(resolve: &Path) -> Vec<(Earlier, PathBuf)> {
        todo!()
    }

    /// The checkout it runs from.
    #[must_use]
    pub fn root(&self) -> &Path {
        todo!()
    }

    /// The git directory every checkout of the repository shares.
    #[must_use]
    pub fn common_dir(&self) -> PathBuf {
        todo!()
    }

    /// The claim a write over the whole repository takes, such as a removal of a job's refs: on the main checkout, or, for a bare repository, which has none, on this checkout. None while another process holds it.
    ///
    /// # Errors
    /// When the checkout does not read, or the claim's file cannot be made.
    pub fn claim_whole(&self) -> Result<Option<Claim>, ProjectError> {
        todo!()
    }

    /// The main checkout's root of the repository.
    #[must_use]
    pub fn main_checkout(&self) -> fair_base::Resolved {
        todo!()
    }

    /// Its job.
    #[must_use]
    pub fn job(&self) -> JobHash {
        todo!()
    }

    /// In tooled mode, the read commit at HEAD with the code commit and the design commit it lays together; none natively, where HEAD's commit is both.
    ///
    /// # Errors
    /// When git fails.
    pub fn laid_head(&self) -> Result<Option<(ViewCommit, Laid)>, ProjectError> {
        todo!()
    }

    /// Whether `laid` reaches `commit` on its line: the code commit's history a commit of the job branch, the design commit's one of the design branch.
    ///
    /// # Errors
    /// When git fails.
    pub fn laid_reaches(&self, laid: &Laid, commit: &OnLine) -> Result<bool, ProjectError> {
        todo!()
    }

    /// The read commit at HEAD: the code's commit natively, its view with the job's design in tooled mode, which is built once for each pair of code and design commits and kept.
    ///
    /// # Errors
    /// When git fails.
    pub fn head(&self) -> Result<ViewCommit, ProjectError> {
        todo!()
    }

    /// The view at HEAD, as [`Repository::head`] gives it, or `None` before the first commit.
    ///
    /// # Errors
    /// When git fails.
    pub fn head_born(&self) -> Result<Option<ViewCommit>, ProjectError> {
        todo!()
    }

    /// The code commit HEAD is at and the branch it is on, `None` when detached, read at once: the one read of HEAD.
    ///
    /// # Errors
    /// When git fails, or before the first commit.
    pub fn head_on(&self) -> Result<(CodeCommit, Option<BranchName>), ProjectError> {
        todo!()
    }

    /// The commit the job's design is at, which only tooled mode keeps apart from HEAD.
    ///
    /// # Errors
    /// When git fails.
    pub(crate) fn design_tip(&self) -> Result<Option<DesignCommit>, ProjectError> {
        todo!()
    }

    /// The code commit a branch is at, refused as `NoBranch` when there is no such branch.
    pub(crate) fn tip_of(&self, branch: &BranchName) -> Result<CodeCommit, ProjectError> {
        todo!()
    }

    /// The commit a person's revision names, as a commit of the job's line whose tip reaches it.
    ///
    /// # Errors
    /// When no commit has that name, or neither the job branch nor its design branch reaches it.
    pub fn resolve(&self, rev: &Rev) -> Result<OnLine, ProjectError> {
        todo!()
    }

    /// `commit`, such as a cause trailer names, as a commit of the job's line whose tip reaches it, checked as [`Repository::resolve`] checks a revision.
    ///
    /// # Errors
    /// Refused as not on the job when neither line reaches it.
    pub fn line_of(&self, commit: &CommitId) -> Result<OnLine, ProjectError> {
        todo!()
    }

    /// The commit of one of the job's lines that `named` names, such as a worker gives back, checked as [`Repository::resolve`] checks a revision.
    ///
    /// # Errors
    /// Refused as not on the job when the line's tip does not reach the commit.
    pub fn read_line(&self, named: &NamedLine) -> Result<OnLine, ProjectError> {
        todo!()
    }

    /// `commit` as a commit of the job's line whose tip reaches it: the line `named` says, or else the first that reaches it, the job branch's first. The one way a commit of a line gets its kind.
    fn on_line(&self, commit: CommitId, named: Option<&OnLine>) -> Result<OnLine, ProjectError> {
        todo!()
    }

    /// The code commit a person's revision names anywhere in the shared repository, such as another branch's tip a review names, which [`Repository::read_of`] views.
    ///
    /// # Errors
    /// When no commit has that name, or refused as not code when in tooled mode it names a view or a commit a design branch reaches.
    pub fn code_at(&self, rev: &Rev) -> Result<CodeCommit, ProjectError> {
        todo!()
    }

    /// The project at the read commit or view `commit`.
    ///
    /// # Errors
    /// When git fails.
    pub fn at(&self, commit: &ProjectCommit<impl Whole>) -> Result<Snapshot<'_>, ProjectError> {
        todo!()
    }

    /// The project as the tree `tree` holds it, such as a checkout's standing files a check saved by the tree's id; a read writes nothing.
    #[must_use]
    pub fn at_tree(&self, tree: &TreeId) -> Snapshot<'_> {
        todo!()
    }

    /// The read commit the HEAD of `worktree`, a checkout of this repository, is at: natively its commit, in tooled mode that code commit's view with the job's design, as [`Repository::head`] reads the job's own checkout.
    ///
    /// # Errors
    /// When git fails, or before the checkout's first commit.
    pub fn head_of(&self, worktree: &Worktree) -> Result<ViewCommit, ProjectError> {
        todo!()
    }

    /// The project at `commit`, or `None` when git no longer holds it.
    ///
    /// # Errors
    /// When git fails.
    pub fn at_if(
        &self,
        commit: &ProjectCommit<impl Whole>,
    ) -> Result<Option<Snapshot<'_>>, ProjectError> {
        todo!()
    }

    /// The files of the shared repository at `read`, which tooled mode keeps apart from the local ones; none natively.
    ///
    /// # Errors
    /// When git fails, or in tooled mode `read` is no view.
    pub fn code_files(&self, read: &ViewCommit) -> Result<Box<dyn Files>, ProjectError> {
        todo!()
    }

    /// Whether this checkout has a design branch ready to read: always true natively; in tooled mode, true once a job has started its design branch.
    ///
    /// # Errors
    /// When git fails.
    pub fn has_design_branch(&self) -> Result<bool, ProjectError> {
        todo!()
    }

    /// The files the job keeps local as its design branch and HEAD stand now.
    ///
    /// # Errors
    /// When git fails, or the design does not read.
    pub fn local_files(&self) -> Result<LocalFiles, ProjectError> {
        todo!()
    }

    /// The checkout it runs from, as a worktree.
    #[must_use]
    pub fn checkout(&self) -> Worktree {
        todo!()
    }

    /// The worktree at `dir`, such as a worker's, read as this repository is: what its reads make goes where this repository's go.
    ///
    /// # Errors
    /// When no checkout of this repository is at `dir`.
    pub fn worktree(&self, dir: &Path) -> Result<Worktree, ProjectError> {
        todo!()
    }

    /// The blob `blob`, read as `F`.
    ///
    /// # Errors
    /// When git fails.
    pub fn read<F: Format>(&self, blob: &BlobId) -> Result<FileOf<F>, ProjectError> {
        todo!()
    }

    /// The ties table the blob `blob` holds, read once for every tree and read that holds the same blob; the empty table for none.
    ///
    /// # Errors
    /// When git fails, or the blob is not UTF-8 or still holds conflict markers.
    pub fn ties_of(&self, blob: Option<&BlobId>) -> Result<Arc<TiesTable>, ProjectError> {
        todo!()
    }

    /// Makes `value` printed a blob of a plain file, which this repository's reads read at once and its writer stores, as [`Repository::open`] says.
    ///
    /// # Errors
    /// When the value does not print, or git fails.
    pub fn put(&self, value: &dyn Print) -> Result<BlobId, ProjectError> {
        todo!()
    }

    /// Stores the file `file` streams as the blob of a plain file, which this crate never holds: what a program a check ran wrote, which the tool only moves.
    ///
    /// # Errors
    /// When the file does not read, or git fails.
    pub fn put_file(&self, file: FileStream) -> Result<BlobId, ProjectError> {
        todo!()
    }

    /// Stores `value` as a blob a tree takes as an `F`: the ties table a change of rows writes.
    ///
    /// # Errors
    /// When the value does not print, or git fails.
    pub fn store<F: Format + Print>(&self, value: &F) -> Result<Stored<F>, ProjectError> {
        todo!()
    }

    /// The patch of the file at `path` from the blob `from` to the blob `to`, as people read it.
    ///
    /// # Errors
    /// When git fails.
    pub fn file_patch(
        &self,
        path: &RepoPath,
        from: &BlobId,
        to: &BlobId,
    ) -> Result<crate::DiffText, ProjectError> {
        todo!()
    }

    /// How many designs it and its checkouts have read from their files: a design whose files hold the same blobs is read once while a snapshot holds it or it is among the last few read, whatever tree holds it.
    #[cfg(any(test, feature = "testing"))]
    #[must_use]
    pub fn designs_read(&self) -> u64 {
        todo!()
    }

    /// How many code files it and its checkouts have read and parsed: a file whose path holds the same blob and stands in the same package is read once, whatever tree holds it, while it is among the last two blobs of its path read.
    #[cfg(any(test, feature = "testing"))]
    #[must_use]
    pub fn code_read(&self) -> u64 {
        todo!()
    }

    /// Whether git still holds the read commit `commit`.
    #[must_use]
    pub fn holds(&self, commit: &ProjectCommit<impl Whole>) -> bool {
        todo!()
    }

    /// A read commit of `files` on `parents`, the one way to make one; a caller that wants a commit's files with changes over them reads [`Snapshot::with`].
    ///
    /// # Errors
    /// When git fails.
    pub fn commit_of(
        &self,
        files: &Snapshot<'_>,
        parents: &[&ProjectCommit<impl Whole>],
        message: &crate::NewMessage,
    ) -> Result<ReadCommit, ProjectError> {
        todo!()
    }

    /// `commits` reversed onto the files of `onto`, each by [`Snapshot::merged`] from the commit to its own parent on its line, newest first on each line: the files, the first commit that conflicts with what is there or whose design text the language does not take, or the first its line no longer reaches.
    ///
    /// # Errors
    /// When git fails.
    pub fn reversed(
        &self,
        commits: &[OnLine],
        onto: &ViewCommit,
    ) -> Result<Reversed<'_>, ProjectError> {
        todo!()
    }

    /// How far the default branches reach each of `commits`: no default branch reaches a commit of the job's design branch, which stays local.
    ///
    /// # Errors
    /// When git fails.
    pub fn reach(&self, commits: &[OnLine]) -> Result<Vec<DefaultReach>, ProjectError> {
        todo!()
    }

    /// The commit of a default branch that holds the work of `head`, by merge, squash or rebase.
    ///
    /// # Errors
    /// When git fails.
    pub(crate) fn merged(&self, head: &CodeCommit) -> Result<Option<CodeCommit>, ProjectError> {
        todo!()
    }

    /// Whether a remote holds a copy of `branch`, by the remotes the config names.
    pub(crate) fn remote_holds(&self, branch: &BranchName) -> Result<bool, ProjectError> {
        todo!()
    }

    /// Every job with refs in the repository, each with its refs.
    ///
    /// # Errors
    /// When git fails.
    pub fn refs_by_job(&self) -> Result<BTreeMap<JobHash, JobRefs>, ProjectError> {
        todo!()
    }

    /// The paths of `written` that land as a commit of their own after the change that wrote them: all natively, none in tooled mode.
    #[must_use]
    pub fn lands_apart(&self, written: Vec<RepoPath>) -> Vec<RepoPath> {
        todo!()
    }

    /// Refuses a finish of the job on `branch` read at `head` that would lose work: in tooled mode the design files, the files of the places the design keeps local and the `shared` files the checkout changed that no commit holds, unless `design` drops them.
    ///
    /// # Errors
    /// When git fails, or the finish would lose work.
    pub(crate) fn may_finish(
        &self,
        branch: &BranchName,
        head: &ViewCommit,
        design: DesignAtFinish,
        shared: &[RepoPath],
    ) -> Result<(), ProjectError> {
        todo!()
    }

    /// What finish does with a tooled job's design as `design` asks, `None` natively; conflicts resolve in `resolve`.
    ///
    /// # Errors
    /// When the job's code is on no default branch, or the merge conflicts and `resolve` does not resolve them.
    pub(crate) fn finish_design(
        &self,
        branch: &BranchName,
        design: DesignAtFinish,
        carried: &CodeCommit,
        resolve: &Path,
    ) -> Result<Option<DesignFinish>, ProjectError> {
        todo!()
    }

    /// Checks whether the job on `branch` may finish and decides what finish does with its design as `design` asks, in one call; conflicts resolve in `resolve`.
    ///
    /// # Errors
    /// When git fails, the finish would lose work, a tooled job's code is on no default branch, or the design merge conflicts and `resolve` does not resolve them.
    pub fn decide_finish(
        &self,
        branch: &BranchName,
        design: DesignAtFinish,
        shared: &[RepoPath],
        resolve: &Path,
    ) -> Result<Option<DesignFinish>, ProjectError> {
        todo!()
    }
}
