//! A project read from a design folder on disk, in a repository or outside
//! one: the folder's files under the design folder, and the rest read, as it is
//! asked, from the top of the git checkout that holds the folder, or outside
//! one from the folder that holds it. A walk enters neither git's folder, the
//! runtime folder, the folders the caller leaves out, nor the folders a
//! code language builds into, as the code readers name them. In a git
//! checkout, a submodule the disk holds no file of reads from the
//! submodule's repository at the commit HEAD pins, as the host reads it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{
    DesignFile, DesignHome, DirName, Fails as _, FileChanges, FileWrites, Files, FilesAs as _,
    FilesWrite, FolderPath, KeptFolder, NodeKey, RepoDir, RepoPath, Sink, Spelt, TextFile,
    Unreadable, Unwritten,
};
use fair_code::{Outside, Scip};
use fair_facts::LiftIndex;
use fair_form::{Fault, Format, Print, Printout, Raw};
use fair_git::Git;
use fair_lang::{Design, DesignChange, DesignFiles, NoDesign};
use fair_lift::{LeftOut, LiftKinds, LiftReach, LiftScope};
use fair_os::{Disk, Places, WorkingTree};
use fair_ties::{ConfirmedTable, TiesTable};

use crate::account::Before;
use crate::confirming::confirmed_path;

use crate::error::{GitResult as _, io};
use crate::read::{DesignRead, Facts, Language, Revision, TreeFiles, design_file};
use crate::{
    Folder, Opening, ProjectAt, ProjectError, ProjectFailed, Repository, RuntimeDir, ToolRefused,
};

/// The folder git keeps a repository in.
const GIT: DirName = fair_base::fixed!(DirName, ".git");

/// Why a folder or revision has no fork base design to compare interfaces against.
#[derive(Clone, Debug)]
pub struct NoBase(pub(crate) NoBaseReason);

/// Each reason a folder or revision has no fork base design.
#[derive(Clone, Debug)]
pub(crate) enum NoBaseReason {
    /// The folder is outside any git repository.
    OutsideCheckout,
    /// The folder does not lie inside its repository's tree.
    OutsideTree,
    /// The repository has no commits yet.
    NoCommits,
    /// The repository has no default branch.
    NoDefaultBranch,
    /// HEAD shares no history with a default branch.
    NoHistory,
    /// No tooled job has started in this checkout yet, so it has no design branch.
    NoDesignBranch,
    /// A design file at the fork does not read by its files' fault.
    Unread(ProjectError),
    /// The design at the fork uses a different language or ids table version, so keys cannot be paired across versions.
    VersionMismatch,
}

impl NoBase {
    /// The folder is outside any git repository.
    pub const OUTSIDE_CHECKOUT: NoBase = NoBase(NoBaseReason::OutsideCheckout);
}

impl fair_base::TypedText for NoBase {
    type Ref = fair_lang::FindingCites;

    fn render<T: fair_base::Render<fair_lang::FindingCites> + ?Sized>(
        &self,
        to: &mut T,
    ) -> std::fmt::Result {
        todo!()
    }
}

impl std::fmt::Display for NoBase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// Each word of a file that reads as a node key. A file that is no text names none.
#[derive(Default)]
struct KeysNamed(BTreeSet<NodeKey>);

impl Format for KeysNamed {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<KeysNamed, Fault> {
        todo!()
    }
}

/// What a write of a design folder writes: the language's change of the design, and beside it the ties table's new text where a lift or [`Folder::normalized`] writes it. The language alone makes a [`DesignChange`], so a design file's text changes on disk only through its edits, fmt and lift.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesignWrites {
    design: DesignChange,
    ties: Option<TiesTable>,
    confirmed: Option<ConfirmedTable>,
}

impl DesignWrites {
    /// The ties table's and the confirmations' new text, each where it changed.
    pub(crate) fn of_tables(
        ties: Option<TiesTable>,
        confirmed: Option<ConfirmedTable>,
    ) -> DesignWrites {
        todo!()
    }

    /// Each design file it writes, with what it writes there, or none for a file it removes.
    pub fn files(&self) -> impl Iterator<Item = (DesignFile, Option<&dyn Print>)> {
        todo!()
    }

    /// Whether it writes no file.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// These design writes as [`FileWrites`] on the [`FilesWrite`] pathway.
    ///
    /// # Errors
    /// [`Unwritten`] when a design file or the ties table does not print.
    pub fn file_writes(&self) -> Result<FileWrites, Unwritten> {
        todo!()
    }

    /// Writes it under the design folder `dir` through the [`WorkingTree`] pathway: a file with text to a part file beside it, then each part over its file once all are written, then removes each file with none. A part that does not write leaves every file as it was.
    ///
    /// # Errors
    /// When a folder, a part or a move does not write, or a removal fails.
    pub fn write(&self, dir: &Path) -> Result<(), ProjectError> {
        todo!()
    }
}

/// What a lift changes in a design folder, and what it leaves for a person to write.
#[derive(Clone, Debug)]
pub struct FolderLift {
    writes: DesignWrites,
    left_out: Vec<LeftOut>,
}

impl FolderLift {
    /// The files it changes.
    #[must_use]
    pub fn writes(&self) -> &DesignWrites {
        todo!()
    }

    /// Each member the code gives an item of the scope and no node the design ties to that item states. The lift adds to a design and changes no node, so a person states these.
    #[must_use]
    pub fn left_out(&self) -> &[LeftOut] {
        todo!()
    }
}

/// The language's change of the design, written alone.
impl From<DesignChange> for DesignWrites {
    fn from(design: DesignChange) -> DesignWrites {
        todo!()
    }
}

impl Folder {
    /// The design folder of the project `project`, when it holds a design; none of it is read.
    ///
    /// # Errors
    /// When the folder does not list.
    pub fn design_of(project: &Path) -> Result<Option<PathBuf>, ProjectError> {
        todo!()
    }

    /// The project whose design folder is `dir`, read over the opening's language, its walks leaving out the folders the opening's caller leaves out.
    ///
    /// # Errors
    /// When `dir` holds no design, or a directory does not read.
    pub fn read(dir: &Path, opening: &Opening) -> Result<Folder, ProjectError> {
        todo!()
    }

    /// As [`Folder::read`], or the folder `dir`, empty or not there, as a design to write the first file of. It makes no folder: the first [`Folder::write`] does.
    ///
    /// # Errors
    /// When `dir` is a project's folder, or a directory does not read.
    pub fn read_or_new(dir: &Path, opening: &Opening) -> Result<Folder, ProjectError> {
        todo!()
    }

    /// The one opening of a design folder on disk: a folder that holds no design is refused unless `starts` takes it.
    fn open(
        dir: &Path,
        opening: &Opening,
        starts: impl Fn(&NoDesign) -> bool,
    ) -> Result<Folder, ProjectError> {
        todo!()
    }

    /// The directory on disk its repository paths start from: its git checkout's top, else the folder that holds the design folder.
    #[must_use]
    pub fn top(&self) -> Option<&Path> {
        todo!()
    }

    /// This folder over the updated files `files`, sharing the same path and language.
    fn with_files(&self, files: FolderFiles) -> Folder {
        todo!()
    }

    /// Writes `writes` to this folder through the [`FilesWrite`] pathway and returns the updated folder carrying its [`FileChanges`].
    ///
    /// # Errors
    /// When a file does not print, write or remove.
    pub fn write(&self, writes: &DesignWrites) -> Result<Folder, ProjectError> {
        todo!()
    }

    /// Where this folder lies inside its git checkout, or why it has none.
    fn checkout_dir(&self) -> Result<Result<(PathBuf, RepoDir), NoBase>, ProjectError> {
        todo!()
    }

    /// The design kept in this folder at HEAD, or `None` when outside a checkout, before the first commit, when the folder holds no design at HEAD, or when HEAD's design does not read.
    fn head_design(&self) -> Result<Option<Design>, ProjectError> {
        todo!()
    }

    /// The design kept in this folder where the checkout that holds it forked from the default line, read over the opening's language, or why there is no base design (outside a git repository, outside the repository's tree, no commits yet, no default branch, no shared history, or a design file at the fork that does not read by its files' fault).
    ///
    /// # Errors
    /// When git fails.
    pub fn fork_base(&self, opening: &Opening) -> Result<Result<Design, NoBase>, ProjectError> {
        todo!()
    }

    /// The design where the checkout's branch forked, with its ties table, or why there is none.
    pub(crate) fn fork_before(
        &self,
        opening: &Opening,
    ) -> Result<Result<Before, NoBase>, ProjectError> {
        todo!()
    }

    /// What `read` gives of this folder where the checkout's branch forked, or why there is no fork.
    fn forked<T>(
        &self,
        opening: &Opening,
        read: impl Fn(
            &Repository,
            &crate::ViewCommit,
            &RepoDir,
        ) -> Result<Result<T, NoBase>, ProjectError>,
    ) -> Result<Result<T, NoBase>, ProjectError> {
        todo!()
    }

    /// What lifting `scope` as far in as `reach` says adds to the design, declaring the folders it writes by `kinds`, its index of references joined with the index `index` names where given: each design file it changes with its new text. A `.fair` file gains the lift's lines after its own, which the language places and its printer writes; the ids table gains a key for each new node; the ties table gains a `carries` row for each node that states a code item, and for each method of an impl of a lifted trait for a lifted type, from the trait's op node. Every other byte stays, since the lift runs only on a design [`Folder::normalized`] leaves as it is. A lift of an unchanged tree over its own output changes nothing. A member that the code has gained of an item a row ties is in [`FolderLift::left_out`] and in no file.
    ///
    /// # Errors
    /// When the design, its settings, its ties table, a file the lift reads or the index does not read, when [`Folder::normalized`] would change a file, when the lift does not run, or when a row it states does not stand.
    pub fn lift(
        &self,
        scope: &LiftScope,
        reach: LiftReach,
        kinds: LiftKinds,
        index: Option<&IndexFile>,
    ) -> Result<FolderLift, ProjectError> {
        todo!()
    }

    /// Projects this design deterministically into a compact read-only `surface` view.
    ///
    /// # Errors
    /// When a design file, the settings, or the ties table does not read.
    pub fn surface(&self) -> Result<String, ProjectError> {
        todo!()
    }

    /// Projects the design surface, optionally scoped to one `deliver.code` deliverable
    /// and optionally augmented with live upstream tied signatures (`ties.tsv` + `fair-code`)
    /// and live downstream caller examples from other deliverables.
    ///
    /// # Errors
    /// When a named deliverable does not exist, or when design, ties, or caller source files fail to read.
    pub fn surface_of(
        &self,
        deliverable: Option<&str>,
        with_ties: bool,
    ) -> Result<String, ProjectError> {
        todo!()
    }

    /// The folder's fmt: each `.fair` file fmt reprints and the ids table with a key for each node it lacks, those that differ from what the folder read, with the text fmt writes.
    ///
    /// The inner `Err` is the language's refusal of a design file that does not parse, as the tool prints it.
    ///
    /// # Errors
    /// When a design file does not read, or fmt cannot write a file.
    pub fn fmt(&self) -> Result<Result<DesignWrites, ToolRefused>, ProjectError> {
        todo!()
    }

    /// What fmt writes of the design `at` reads, following unnamed nodes from HEAD when this folder lies in a git checkout with a readable design there. Rows that several changed nodes could take go where no file beside the design's text names their keys, since nothing is lost with them.
    fn formatted(&self, at: &ProjectAt<'_>) -> Result<DesignChange, ProjectError> {
        todo!()
    }

    /// Each node key that a file beside the design's text names, such as a tie, a confirmation, an open row, or what a layer keeps.
    fn named(&self) -> Result<BTreeSet<NodeKey>, ProjectError> {
        todo!()
    }

    /// What `writes`, a fmt of this folder, leaves in doubt: a finding for each changed node that could take any of several rows of the ids table, one of which a file beside the design names. Such a node has no key until a person settles it.
    ///
    /// # Errors
    /// When the design does not read.
    pub fn doubts_after(
        &self,
        writes: &DesignWrites,
    ) -> Result<Vec<fair_lang::Finding>, ProjectError> {
        todo!()
    }

    /// Each design file that the folder's fmt or the ties table's writer would change, with the text it would write: what [`Folder::fmt`] writes, and the ties table as its writer writes its rows. Writing them puts the folder in the form a lift adds to, and changes nothing else.
    ///
    /// # Errors
    /// When the design, its settings or its ties table does not read, or fmt cannot write a file.
    pub fn normalized(&self) -> Result<DesignWrites, ProjectError> {
        todo!()
    }

    /// What [`Folder::normalized`] writes, of the folder as `at` reads it.
    fn normalized_at(&self, at: &ProjectAt<'_>) -> Result<DesignWrites, ProjectError> {
        todo!()
    }

    /// The design with its settings, deliverables, ties and code, read once, as the design check and the design tool read it.
    ///
    /// # Errors
    /// When a design file, the settings or the ties table does not read.
    pub fn at(&self) -> Result<ProjectAt<'_>, ProjectError> {
        todo!()
    }
}

/// Why the design folder `dir`, whose files are `files`, holds no design; `None` when it holds one.
fn no_design(dir: &Path, files: &dyn Files) -> Result<Option<NoDesign>, ProjectError> {
    todo!()
}

/// The nearest folder at or above `dir` that is there.
fn nearest_folder(dir: &Path) -> &Path {
    todo!()
}

/// Where the folder `dir`, made or not, lies inside its git checkout, or why it has none.
fn checkout_of(dir: &Path) -> Result<Result<(PathBuf, RepoDir), NoBase>, ProjectError> {
    todo!()
}

/// Where a design folder sits on disk: the directory its repository paths start from, where its folder lies under that directory, and the tree HEAD is at there.
struct Sited {
    /// The top of the git checkout that holds the folder; outside one, and for a folder that is a checkout's top itself, the folder that holds it.
    top: Option<PathBuf>,
    /// Where the folder lies under `top`; the design folder where `top` is the folder that holds it.
    home: DesignHome,
    /// HEAD's tree of the checkout whose top is `top`; none outside one and before the first commit.
    head: Option<Arc<TreeFiles>>,
}

impl Sited {
    /// Where the design folder `dir`, its path made canonical, sits.
    fn of(dir: &Path, opening: &Opening) -> Result<Sited, ProjectError> {
        todo!()
    }
}

/// A folder's files: its working tree on disk, and where the folder lies in a git checkout, the tree HEAD is at, which reads each submodule of it that the disk holds no file of, as a linked worktree leaves one, at the commit HEAD pins.
#[derive(Clone)]
pub(crate) struct FolderFiles {
    disk: WorkingTree,
    head: Option<Arc<TreeFiles>>,
}

impl FolderFiles {
    /// HEAD's tree where `dir` lies in a submodule of it that the disk holds no file of; `None` where the disk reads `dir`.
    fn pinned(&self, dir: &RepoDir) -> Result<Option<&TreeFiles>, Unreadable> {
        todo!()
    }
}

/// A path the disk holds no file at reads from HEAD's tree where it lies in a submodule the disk does not hold.
impl Files for FolderFiles {
    fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }

    fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }

    fn changes(&self) -> Option<&FileChanges> {
        todo!()
    }
}

/// A write goes to the disk alone.
impl FilesWrite for FolderFiles {
    type Next = FolderFiles;

    fn write_files(&self, writes: &FileWrites) -> Result<FolderFiles, Unwritten> {
        todo!()
    }
}

/// A folder's files are those of the design folder and the folder that holds it.
impl Files for Folder {
    fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }

    fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }

    fn changes(&self) -> Option<&FileChanges> {
        todo!()
    }
}

impl FilesWrite for Folder {
    type Next = Folder;

    fn write_files(&self, writes: &FileWrites) -> Result<Folder, Unwritten> {
        todo!()
    }
}

/// An index of the code a lift joins, by its file. Built by the binary, matched here alone.
pub enum IndexFile {
    /// A SCIP index, such as `rust-analyzer scip` writes.
    Scip(PathBuf),
    /// The rustc driver's index, such as `fair-facts-driver index` writes.
    Rustc(PathBuf),
}

/// An index of the code, read once from the file a person names.
enum ReadIndex {
    Scip(Scip),
    Rustc(LiftIndex),
}

impl IndexFile {
    /// The index, read once.
    fn read(&self) -> Result<ReadIndex, ProjectError> {
        todo!()
    }
}

impl ReadIndex {
    /// The reading a lift joins.
    fn outside(&self) -> Outside<'_> {
        todo!()
    }
}

/// The index of its kind at `path`, which the person names, read once.
fn read_as<T: fair_form::Format<Fault: fair_base::TypedText<Ref: Into<fair_base::Cited>>>>(
    path: &Path,
) -> Result<T, ProjectError> {
    todo!()
}
