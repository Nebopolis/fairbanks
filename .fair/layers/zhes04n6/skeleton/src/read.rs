//! What a project's files are read over, and the facts read of one set of
//! files once each: its design, its ties table, its settings, the
//! deliverables ties read, its one reading of its code and its ties read
//! against that code. A snapshot of a tree and a folder on disk both keep
//! them here. A repository shares a design, a ties table and settings
//! between its trees by the blobs of the files each is read from, so a
//! design is read once for as long as its files are unchanged, whatever
//! tree holds them.

use crate::error::GitResult as _;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use fair_base::{
    BlobId, DesignFile, Fails as _, FileChanges, FileOf, FileWrites, Files, FilesAs as _,
    FilesWrite, FolderPath, NodeKey, OwnWords as _, RepoDir, RepoPath, Sink, StatedFinding,
    TextFile, TreeId, Unreadable, Unwritten,
};
use fair_code::{Blobs, CodeFiles, ReadFiles};
use fair_git::Git;
use fair_lang::{
    CodeFolder, Design, DesignFiles, DesignText, FindingCites, HeadedFile, HeadedPath,
    HeadedTarget, PlainFolder, Std,
};
use fair_ties::{CodeDeliverable, TiesAt, TiesTable, Unresolved};

use crate::edits::Stored;
use crate::imports::Imports;
use crate::settings::SettingsFile;
use crate::{
    Diff, FileMode, GitCaller, GitError, ProjectAt, ProjectError, Settings, Snapshot, TreeFile,
};
use fair_form::Print;

/// The language a repository or a folder reads designs over, loaded over
/// the kinds of the targets in use, with how many designs it has read.
#[derive(Debug)]
pub(crate) struct Language {
    std: Std,
    /// The projects mounted in `std`.
    imports: Arc<Imports>,
    read: AtomicU64,
}

impl Language {
    pub(crate) fn new(std: Std) -> Language {
        todo!()
    }

    /// `std` with each project `settings` imports for the design at `design_dir`.
    pub(crate) fn importing(
        std: &Std,
        design_dir: &std::path::Path,
        settings: &Settings,
    ) -> Result<Language, ProjectError> {
        todo!()
    }

    /// This language, with no design read over it yet.
    pub(crate) fn unread(&self) -> Language {
        todo!()
    }

    /// What `design`, read over this language, rests on in the projects it imports that does not stand there.
    pub(crate) fn import_findings(
        &self,
        design: &Design,
    ) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        todo!()
    }

    /// The language's std.
    pub(crate) fn std(&self) -> &Std {
        todo!()
    }

    /// The design of `files`, with its holds.
    pub(crate) fn design(&self, files: DesignFiles) -> Design {
        todo!()
    }

    /// How many designs it has read from their files.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn designs_read(&self) -> u64 {
        todo!()
    }

    /// The settings the file `read` states, read against the kinds the language was loaded over.
    pub(crate) fn settings(&self, read: FileOf<SettingsFile>) -> Result<Settings, ProjectError> {
        todo!()
    }
}

/// A repository's git, which reads and writes no ref or file, with the
/// language it reads designs over, which a snapshot reads its tree through.
#[derive(Clone, Debug)]
pub(crate) struct Reader {
    pub(crate) git: Git,
    pub(crate) language: Arc<Language>,
    revisions: Revisions,
}

impl Reader {
    /// The repository of the checkout that holds `dir`, read over `std` for
    /// `caller`: each object a read makes, such as a view, goes where git
    /// access keeps an opening's objects until a writer stores them.
    pub(crate) fn open(
        dir: &std::path::Path,
        std: Std,
        caller: &GitCaller,
    ) -> Result<Reader, ProjectError> {
        todo!()
    }

    /// How many code files the readings of its trees and its checkouts' have read and parsed.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn code_read(&self) -> u64 {
        todo!()
    }

    /// The ties table the blob `blob` holds, read once for every tree and read that holds the same blob; the empty table for none; or why it holds none, where it still holds conflict markers.
    pub(crate) fn ties_of(&self, blob: Option<&BlobId>) -> Result<TableRead, ProjectError> {
        todo!()
    }

    /// `value` stored as a blob, which a tree takes as `F`'s.
    pub(crate) fn store<F: Print>(&self, value: &F) -> Result<Stored<F>, ProjectError> {
        todo!()
    }

    /// The ties table the blob `blob` holds, as a tree takes it; refused where it holds conflict markers.
    pub(crate) fn table_stored(&self, blob: &BlobId) -> Result<Stored<TiesTable>, ProjectError> {
        todo!()
    }

    /// The settings the blob `blob` holds, as a tree takes them; refused where they do not read.
    pub(crate) fn settings_stored(
        &self,
        blob: &BlobId,
    ) -> Result<Stored<SettingsFile>, ProjectError> {
        todo!()
    }

    /// Drops the code files its trees read of each path `tree` lacks.
    pub(crate) fn prune_code(&self, tree: &dyn Files) -> Result<(), Unreadable> {
        todo!()
    }

    /// The checkout at `dir` of the same repository, read over the same
    /// language, its objects made where this one's go and its snapshots
    /// sharing this one's facts of each tree.
    pub(crate) fn checkout(&self, dir: &std::path::Path) -> Result<Reader, ProjectError> {
        todo!()
    }
}

/// Reads the design's `meta/settings.toml` from disk or from HEAD / tooled design branches without writing git objects, and gives `std` with the projects it imports.
fn language_of(git: &Git, std: Std) -> Result<Language, ProjectError> {
    todo!()
}

/// How many of the designs, ties tables and settings read last a repository keeps read while no snapshot holds them: a change reads its design before and its input's, and a land and a read of an edit add the tip's and the edit's.
const RECENT: usize = 4;

/// Values by key, one per key while anything holds it, and the last `KEEP` asked for held besides.
struct Held<K, V, const KEEP: usize> {
    by_key: BTreeMap<K, Weak<V>>,
    recent: VecDeque<Arc<V>>,
}

impl<K: Ord, V, const KEEP: usize> Default for Held<K, V, KEEP> {
    fn default() -> Self {
        todo!()
    }
}

impl<K: Ord, V, const KEEP: usize> Held<K, V, KEEP> {
    /// The value of `key`: the one held, or else `new`'s.
    fn of(&mut self, key: K, new: impl FnOnce() -> V) -> Arc<V> {
        todo!()
    }
}

/// A value read once from one set of files and shared by every reader of the same files.
pub(crate) type Shared<T> = Arc<OnceLock<T>>;

/// The `.fair` files and ids table a design is read from, each by its blob: what keys a design a repository shares between its trees.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DesignKey(Vec<(TextFile, BlobId)>);

/// What a repository's snapshots share: each tree's facts while a snapshot holds them, so every snapshot of one tree reads through the one reading of its code; each design, ties table and settings by the blobs of the files they are read from, the last few kept read while no snapshot holds them; and each code file every tree's reading reads, by its blob and place, while the last landed tree holds its path.
#[derive(Clone, Default)]
pub(crate) struct Revisions(Arc<RevisionsHeld>);

#[derive(Default)]
struct RevisionsHeld {
    trees: Mutex<Held<TreeId, Facts, 0>>,
    designs: Mutex<Held<DesignKey, OnceLock<DesignRead>, RECENT>>,
    ties: Mutex<Held<Option<BlobId>, OnceLock<TableRead>, RECENT>>,
    settings: Mutex<Held<Option<BlobId>, OnceLock<Settings>, RECENT>>,
    code: ReadFiles,
}

/// Its facts are a cache of trees' files.
impl std::fmt::Debug for Revisions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl Revisions {
    /// The facts of `tree`: those a snapshot holds, or else `new`'s.
    fn of(&self, tree: &TreeId, new: impl FnOnce() -> Facts) -> Arc<Facts> {
        todo!()
    }

    /// The design of the files `key` names, read or not.
    fn design(&self, key: DesignKey) -> Shared<DesignRead> {
        todo!()
    }

    /// The ties table of the blob `blob`, none for no table.
    fn ties(&self, blob: Option<BlobId>) -> Shared<TableRead> {
        todo!()
    }

    /// The settings of the blob `blob`, none for no file.
    fn settings(&self, blob: Option<BlobId>) -> Shared<Settings> {
        todo!()
    }

    /// How many code files every tree's reading has read and parsed.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn code_read(&self) -> u64 {
        todo!()
    }
}

/// The value `cell` holds, made by `make` from what `fetch` reads the first time; `fetch` may run again in a race, `make` runs once.
fn read_shared<T, S, E>(
    cell: &OnceLock<T>,
    fetch: impl FnOnce() -> Result<S, E>,
    make: impl FnOnce(S) -> T,
) -> Result<&T, E> {
    todo!()
}

/// A handle to a repository holds no value the job keeps.
impl fair_base::Text for Reader {}
impl fair_base::Leaf for Reader {}

/// The design file at `path` that a design is read from, a `.fair` file or the ids table, from the one parse of its path.
pub(crate) fn design_file(path: &RepoPath) -> Option<TextFile> {
    todo!()
}

/// Adds `text`, the text of `file`, to `files`.
pub(crate) fn add_design(files: &mut DesignFiles, file: &TextFile, text: DesignText) {
    todo!()
}

/// The design text `read` found at `path`, none where no file is there.
pub(crate) fn design_text(
    path: &RepoPath,
    read: FileOf<DesignText>,
) -> Result<Option<DesignText>, ProjectError> {
    todo!()
}

/// The value `cell` holds, read by `read` the first time.
pub(crate) fn read_once<T, E>(
    cell: &OnceLock<T>,
    read: impl FnOnce() -> Result<T, E>,
) -> Result<&T, E> {
    todo!()
}

/// The files of one tree, read through a repository's git: what a snapshot,
/// its facts and its reading of its code read, one handle shared by all three.
pub(crate) struct TreeFiles {
    git: Git,
    pub(crate) tree: TreeId,
    changes: Option<FileChanges>,
}

impl TreeFiles {
    /// The files of `tree`, read through `git`.
    pub(crate) fn new(git: Git, tree: TreeId) -> TreeFiles {
        todo!()
    }

    /// The files of `tree`, carrying the changes since its previous revision.
    pub(crate) fn with_changes(git: Git, tree: TreeId, changes: FileChanges) -> TreeFiles {
        todo!()
    }

    /// The file at `path`, with its mode.
    pub(crate) fn file_of(&self, path: &RepoPath) -> Result<Option<TreeFile>, GitError> {
        todo!()
    }

    /// The blob at `path`.
    pub(crate) fn blob_of(&self, path: &RepoPath) -> Result<Option<BlobId>, GitError> {
        todo!()
    }

    /// The directory of the git submodule the folder `dir` lies in, the innermost where submodules nest; `None` where it lies in none.
    ///
    /// # Errors
    /// Git fails, or `dir` lies in a submodule whose commit no repository here holds, which the files state.
    pub(crate) fn submodule(&self, dir: &RepoDir) -> Result<Option<RepoDir>, Unreadable> {
        todo!()
    }
}

/// A tree names each file by its blob.
impl Blobs for TreeFiles {
    fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
        todo!()
    }
}

impl Files for TreeFiles {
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

impl FilesWrite for TreeFiles {
    type Next = TreeFiles;

    fn write_files(&self, writes: &FileWrites) -> Result<TreeFiles, Unwritten> {
        todo!()
    }
}

impl<'r> Snapshot<'r> {
    /// The files of `tree`, read through `reader`, as its checkout sees them.
    pub(crate) fn of(reader: &'r Reader, tree: TreeId) -> Snapshot<'r> {
        todo!()
    }

    /// The files of `tree` carrying `changes` since its previous revision.
    pub(crate) fn of_changed(
        reader: &'r Reader,
        tree: TreeId,
        changes: FileChanges,
    ) -> Snapshot<'r> {
        todo!()
    }

    /// A snapshot over already constructed `files`.
    pub(crate) fn from_tree_files(reader: &'r Reader, files: TreeFiles) -> Snapshot<'r> {
        todo!()
    }

    /// The blob at `path`.
    pub(crate) fn blob_of(&self, path: &RepoPath) -> Result<Option<BlobId>, GitError> {
        todo!()
    }

    /// The design files kept under the design folder `folder`, each by the path it has when `folder` is read as the design folder, with the path and blob it is read from; no blob is read.
    fn design_blobs(
        &self,
        folder: &RepoDir,
    ) -> Result<Vec<(TextFile, RepoPath, BlobId)>, ProjectError> {
        todo!()
    }

    /// The design files `blobs` names, each read from its blob.
    fn design_texts(
        &self,
        blobs: Vec<(TextFile, RepoPath, BlobId)>,
    ) -> Result<DesignFiles, ProjectError> {
        todo!()
    }

    /// The design kept in the design folder `folder`, read as if it were the repository's design.
    pub(crate) fn design_in(&self, folder: &RepoDir) -> Result<Design, ProjectError> {
        todo!()
    }

    /// The ties table of the design kept in the design folder `folder`; empty where it holds none.
    pub(crate) fn ties_in(&self, folder: &RepoDir) -> Result<TiesTable, ProjectError> {
        todo!()
    }

    /// The design and the deliverables ties read as code, read once for every tree whose design files hold the same blobs.
    pub(crate) fn design_read(&self) -> Result<&DesignRead, ProjectError> {
        todo!()
    }

    /// The ties table, read once for every tree whose table holds the same blob; empty when the tree holds none.
    pub(crate) fn ties_read(&self) -> Result<&TiesTable, ProjectError> {
        todo!()
    }

    /// The settings, read once for every tree whose settings hold the same blob; the defaults where the tree holds none.
    pub(crate) fn settings_read(&self) -> Result<&Settings, ProjectError> {
        todo!()
    }

    /// The join of the design, its settings, its code deliverables, the ties table and the tree's one reading of its code.
    pub(crate) fn project_at(&self) -> Result<ProjectAt<'_>, ProjectError> {
        todo!()
    }
}

/// A design with its holds, the deliverables of it whose kinds say ties read their files as code, the page of each whose kind says ties read its headings, and the key of each it declares and leaves out, read once.
pub(crate) struct DesignRead {
    design: Design,
    code: Vec<CodeDeliverable>,
    pages: BTreeMap<NodeKey, RepoPath>,
    folders: BTreeMap<NodeKey, RepoDir>,
    unplaced: BTreeSet<NodeKey>,
}

impl DesignRead {
    /// The design of `files`, read over `language`.
    pub(crate) fn of(language: &Language, files: DesignFiles) -> DesignRead {
        todo!()
    }

    /// The design.
    pub(crate) fn design(&self) -> &Design {
        todo!()
    }
}

/// A revision's files as its facts and its one reading of its code hold
/// them: a cheap owned handle to the same files.
pub(crate) type Revision = Arc<dyn Files + Send + Sync>;

/// A ties table as its text read: the table, or why it is none.
pub(crate) type TableRead = Result<Arc<TiesTable>, Unresolved>;

/// The ties table a read found, the empty table for no file.
fn table_of(read: FileOf<TiesTable>) -> TableRead {
    todo!()
}

/// The table `read` holds, or the refusal of a table that still holds conflict markers.
fn held_table(read: &TableRead) -> Result<&TiesTable, ProjectError> {
    todo!()
}

/// A join's ties read against its design and code, once, on the first
/// question that needs the code.
pub(crate) type TiesRead = OnceLock<Result<TiesAt, Unreadable>>;

/// What is read of one set of files, each once, when first asked, from the
/// files it is made over: the design, ties table and settings each through
/// the value it shares with other sets of the same files, and the files'
/// own reading of their code and their ties read against it.
pub(crate) struct Facts {
    /// The files, which the reading of their code holds too.
    files: Revision,
    /// A tree's files by their blobs, and the store of code files its repository's trees share; none for a folder on disk.
    shared: Option<(Arc<TreeFiles>, ReadFiles)>,
    design: OnceLock<Shared<DesignRead>>,
    ties: OnceLock<Shared<TableRead>>,
    settings: OnceLock<Shared<Settings>>,
    /// The one reading of the files' code, made over the same files the
    /// first time anything asks for their code.
    reading: OnceLock<CodeFiles>,
    ties_at: TiesRead,
}

impl Facts {
    /// The facts of `files`, none read yet, whose reading of their code reads its own.
    pub(crate) fn new(files: Revision) -> Facts {
        todo!()
    }

    /// The facts of a tree's `files`, none read yet, whose reading of their code shares each file it reads through `code`, by its blob and place.
    fn of_tree(files: Arc<TreeFiles>, code: &ReadFiles) -> Facts {
        todo!()
    }

    /// The design read over `language` from the files `files` gives, which only these files read.
    pub(crate) fn own_design(
        &self,
        language: &Language,
        files: impl FnOnce() -> Result<DesignFiles, ProjectError>,
    ) -> Result<&DesignRead, ProjectError> {
        todo!()
    }

    /// The ties table these files hold, which only they read; empty when they hold none.
    pub(crate) fn own_ties(&self) -> Result<&TiesTable, ProjectError> {
        todo!()
    }

    /// The settings these files hold, which only they read, against the kinds `language` was loaded over; the defaults when they hold none.
    pub(crate) fn own_settings(&self, language: &Language) -> Result<&Settings, ProjectError> {
        todo!()
    }

    /// The join of `design`, read over `language`, `settings`, `ties` and the files' one reading of their code.
    pub(crate) fn at<'a>(
        &'a self,
        (language, design): (&'a Language, &'a DesignRead),
        settings: &'a Settings,
        ties: &'a TiesTable,
    ) -> ProjectAt<'a> {
        todo!()
    }

    /// The one reading of the code of these files, which nothing else makes: a tree's shares each file it reads with its repository's other trees.
    #[expect(
        clippy::disallowed_methods,
        reason = "the revision is the owner of its one reading, and only a folder on disk, which has no blobs, is read unshared"
    )]
    fn reading(&self) -> CodeFiles {
        todo!()
    }
}

impl<'a> ProjectAt<'a> {
    /// The revision's one reading of its code, over its files: what every
    /// read of its code reads through, the ties, an index, a writer of rows
    /// and a follow among them, each file read the first time one asks.
    #[must_use]
    pub fn reading(&self) -> &'a CodeFiles {
        todo!()
    }

    /// The directory of the git submodule the folder `dir` lies in, the innermost where submodules nest; `None` where it lies in none, and for a folder on disk, which no repository holds.
    ///
    /// # Errors
    /// Git fails, or `dir` lies in a submodule whose commit no repository here holds, which the files state.
    pub fn submodule(&self, dir: &RepoDir) -> Result<Option<RepoDir>, Unreadable> {
        todo!()
    }

    /// The ties read against the design and the code through the
    /// revision's one reading, each file a row names read once, the first
    /// time a question needs the code.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn ties_at(&self) -> Result<&'a TiesAt, Unreadable> {
        todo!()
    }
}
