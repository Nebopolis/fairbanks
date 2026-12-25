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
        Language {
            std,
            imports: Arc::default(),
            read: AtomicU64::new(0),
        }
    }

    /// `std` with each project `settings` imports for the design at `design_dir`.
    pub(crate) fn importing(
        std: &Std,
        design_dir: &std::path::Path,
        settings: &Settings,
    ) -> Result<Language, ProjectError> {
        let imports = Imports::read(design_dir, &settings.imports, std)?;
        Ok(Language {
            std: std.with_imports(imports.files())?,
            imports: Arc::new(imports),
            read: AtomicU64::new(0),
        })
    }

    /// This language, with no design read over it yet.
    pub(crate) fn unread(&self) -> Language {
        Language {
            std: self.std.clone(),
            imports: Arc::clone(&self.imports),
            read: AtomicU64::new(0),
        }
    }

    /// What `design`, read over this language, rests on in the projects it imports that does not stand there.
    pub(crate) fn import_findings(
        &self,
        design: &Design,
    ) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        self.imports.findings(design, &self.std)
    }

    /// The language's std.
    pub(crate) fn std(&self) -> &Std {
        &self.std
    }

    /// The design of `files`, with its holds.
    pub(crate) fn design(&self, files: DesignFiles) -> Design {
        self.read.fetch_add(1, Ordering::Relaxed);
        Design::load(&self.std, files)
    }

    /// How many designs it has read from their files.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn designs_read(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }

    /// The settings the file `read` states, read against the kinds the language was loaded over.
    pub(crate) fn settings(&self, read: FileOf<SettingsFile>) -> Result<Settings, ProjectError> {
        Settings::read(read, self.std.kinds())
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
        let git = Git::open(dir, caller.clone()).git()?;
        let language = Arc::new(language_of(&git, std)?);
        Ok(Reader {
            git,
            language,
            revisions: Revisions::default(),
        })
    }

    /// How many code files the readings of its trees and its checkouts' have read and parsed.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn code_read(&self) -> u64 {
        self.revisions.code_read()
    }

    /// The ties table the blob `blob` holds, read once for every tree and read that holds the same blob; the empty table for none; or why it holds none, where it still holds conflict markers.
    pub(crate) fn ties_of(&self, blob: Option<&BlobId>) -> Result<TableRead, ProjectError> {
        let cell = self.revisions.ties(blob.cloned());
        let fetch = || -> Result<FileOf<TiesTable>, ProjectError> {
            Ok(match blob {
                Some(blob) => self.git.read::<TiesTable>(blob).git()?,
                None => FileOf::Absent,
            })
        };
        Ok(read_shared(&cell, fetch, table_of)?.clone())
    }

    /// `value` stored as a blob, which a tree takes as `F`'s.
    pub(crate) fn store<F: Print>(&self, value: &F) -> Result<Stored<F>, ProjectError> {
        Ok(Stored::held(self.git.write_blob(value).git()?))
    }

    /// The ties table the blob `blob` holds, as a tree takes it; refused where it holds conflict markers.
    pub(crate) fn table_stored(&self, blob: &BlobId) -> Result<Stored<TiesTable>, ProjectError> {
        held_table(&self.ties_of(Some(blob))?)?;
        Ok(Stored::held(blob.clone()))
    }

    /// The settings the blob `blob` holds, as a tree takes them; refused where they do not read.
    pub(crate) fn settings_stored(
        &self,
        blob: &BlobId,
    ) -> Result<Stored<SettingsFile>, ProjectError> {
        let read = self.git.read::<SettingsFile>(blob).git()?;
        let _ = self.language.settings(read)?;
        Ok(Stored::held(blob.clone()))
    }

    /// Drops the code files its trees read of each path `tree` lacks.
    pub(crate) fn prune_code(&self, tree: &dyn Files) -> Result<(), Unreadable> {
        self.revisions.0.code.prune(tree)
    }

    /// The checkout at `dir` of the same repository, read over the same
    /// language, its objects made where this one's go and its snapshots
    /// sharing this one's facts of each tree.
    pub(crate) fn checkout(&self, dir: &std::path::Path) -> Result<Reader, ProjectError> {
        Ok(Reader {
            git: self.git.checkout(dir).git()?,
            language: Arc::clone(&self.language),
            revisions: self.revisions.clone(),
        })
    }
}

/// Reads the design's `meta/settings.toml` from disk or from HEAD / tooled design branches without writing git objects, and gives `std` with the projects it imports.
fn language_of(git: &Git, std: Std) -> Result<Language, ProjectError> {
    let settings_path = RepoPath::from(&DesignFile::Settings);
    let mut read = fair_os::Disk::read::<SettingsFile>(&git.root().join(settings_path.as_str()))
        .ok()
        .unwrap_or(FileOf::Absent);
    if matches!(read, FileOf::Absent) {
        let mut commits = Vec::new();
        if let Some(head) = git.head().git()?.commit {
            commits.push(head);
        }
        let job_ref = crate::layouts::tooled::job_design(crate::JobHash::of(git.root()));
        if let Some(commit) = git.ref_commit(&job_ref).git()? {
            commits.push(commit);
        }
        if let Some(commit) = git.ref_commit(&crate::layouts::tooled::DESIGN_MAIN).git()? {
            commits.push(commit);
        }
        for commit in commits {
            let tree = git.tree_of(&commit).git()?;
            if let Some(file) = git.file_at(&tree, &settings_path).git()? {
                read = git.read::<SettingsFile>(&file.blob).git()?;
                break;
            }
        }
    }
    // Malformed settings are refused where callers read `settings()`, not during layout open.
    match Settings::read(read, std.kinds()) {
        Ok(settings) => Language::importing(&std, &git.root().join("design"), &settings),
        Err(_) => Ok(Language::new(std)),
    }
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
        Held {
            by_key: BTreeMap::new(),
            recent: VecDeque::new(),
        }
    }
}

impl<K: Ord, V, const KEEP: usize> Held<K, V, KEEP> {
    /// The value of `key`: the one held, or else `new`'s.
    fn of(&mut self, key: K, new: impl FnOnce() -> V) -> Arc<V> {
        let value = self.by_key.get(&key).and_then(Weak::upgrade);
        let value = value.unwrap_or_else(|| {
            self.by_key.retain(|_, value| value.strong_count() > 0);
            let value = Arc::new(new());
            self.by_key.insert(key, Arc::downgrade(&value));
            value
        });
        if KEEP > 0 {
            self.recent.retain(|kept| !Arc::ptr_eq(kept, &value));
            self.recent.push_front(Arc::clone(&value));
            self.recent.truncate(KEEP);
        }
        value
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
        f.write_str("Revisions")
    }
}

impl Revisions {
    /// The facts of `tree`: those a snapshot holds, or else `new`'s.
    fn of(&self, tree: &TreeId, new: impl FnOnce() -> Facts) -> Arc<Facts> {
        let mut held = (self.0.trees.lock()).unwrap_or_else(PoisonError::into_inner);
        held.of(tree.clone(), new)
    }

    /// The design of the files `key` names, read or not.
    fn design(&self, key: DesignKey) -> Shared<DesignRead> {
        let mut held = (self.0.designs.lock()).unwrap_or_else(PoisonError::into_inner);
        held.of(key, OnceLock::new)
    }

    /// The ties table of the blob `blob`, none for no table.
    fn ties(&self, blob: Option<BlobId>) -> Shared<TableRead> {
        let mut held = (self.0.ties.lock()).unwrap_or_else(PoisonError::into_inner);
        held.of(blob, OnceLock::new)
    }

    /// The settings of the blob `blob`, none for no file.
    fn settings(&self, blob: Option<BlobId>) -> Shared<Settings> {
        let mut held = (self.0.settings.lock()).unwrap_or_else(PoisonError::into_inner);
        held.of(blob, OnceLock::new)
    }

    /// How many code files every tree's reading has read and parsed.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn code_read(&self) -> u64 {
        self.0.code.files_read()
    }
}

/// The value `cell` holds, made by `make` from what `fetch` reads the first time; `fetch` may run again in a race, `make` runs once.
fn read_shared<T, S, E>(
    cell: &OnceLock<T>,
    fetch: impl FnOnce() -> Result<S, E>,
    make: impl FnOnce(S) -> T,
) -> Result<&T, E> {
    if let Some(value) = cell.get() {
        return Ok(value);
    }
    let fetched = fetch()?;
    Ok(cell.get_or_init(|| make(fetched)))
}

/// A handle to a repository holds no value the job keeps.
impl fair_base::Text for Reader {}
impl fair_base::Leaf for Reader {}

/// The design file at `path` that a design is read from, a `.fair` file or the ids table, from the one parse of its path.
pub(crate) fn design_file(path: &RepoPath) -> Option<TextFile> {
    DesignFile::in_repo(path)?.into_text()
}

/// Adds `text`, the text of `file`, to `files`.
pub(crate) fn add_design(files: &mut DesignFiles, file: &TextFile, text: DesignText) {
    files.put(file, text);
}

/// The design text `read` found at `path`, none where no file is there.
pub(crate) fn design_text(
    path: &RepoPath,
    read: FileOf<DesignText>,
) -> Result<Option<DesignText>, ProjectError> {
    read.present()
        .map_err(|fault| Unreadable::undecodable(path, fair_base::said!(&fault)).into())
}

/// The value `cell` holds, read by `read` the first time.
pub(crate) fn read_once<T, E>(
    cell: &OnceLock<T>,
    read: impl FnOnce() -> Result<T, E>,
) -> Result<&T, E> {
    if let Some(value) = cell.get() {
        return Ok(value);
    }
    let value = read()?;
    Ok(cell.get_or_init(|| value))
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
        TreeFiles {
            git,
            tree,
            changes: None,
        }
    }

    /// The files of `tree`, carrying the changes since its previous revision.
    pub(crate) fn with_changes(git: Git, tree: TreeId, changes: FileChanges) -> TreeFiles {
        TreeFiles {
            git,
            tree,
            changes: Some(changes),
        }
    }

    /// The file at `path`, with its mode.
    pub(crate) fn file_of(&self, path: &RepoPath) -> Result<Option<TreeFile>, GitError> {
        self.git.file_at(&self.tree, path)
    }

    /// The blob at `path`.
    pub(crate) fn blob_of(&self, path: &RepoPath) -> Result<Option<BlobId>, GitError> {
        Ok(self.file_of(path)?.map(|file| file.blob))
    }

    /// The directory of the git submodule the folder `dir` lies in, the innermost where submodules nest; `None` where it lies in none.
    ///
    /// # Errors
    /// Git fails, or `dir` lies in a submodule whose commit no repository here holds, which the files state.
    pub(crate) fn submodule(&self, dir: &RepoDir) -> Result<Option<RepoDir>, Unreadable> {
        (self.git.submodule(&self.tree, dir)).map_err(|why| why.unlisted(dir))
    }
}

/// A tree names each file by its blob.
impl Blobs for TreeFiles {
    fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
        self.blob_of(path).map_err(|why| why.unread(path))
    }
}

impl Files for TreeFiles {
    fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        (self.git.open_at(&self.tree, path, into)).map_err(|why| why.unread(path))
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        let files = (self.git.files(&self.tree, dir)).map_err(|why| why.unlisted(dir))?;
        Ok(files.into_keys().collect())
    }

    fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
        let blob = self.blob_of(path).map_err(|why| why.unread(path))?;
        Ok(blob.is_some())
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        (self.git.has_files(&self.tree, dir)).map_err(|why| why.unlisted(dir))
    }

    fn changes(&self) -> Option<&FileChanges> {
        self.changes.as_ref()
    }
}

impl FilesWrite for TreeFiles {
    type Next = TreeFiles;

    fn write_files(&self, writes: &FileWrites) -> Result<TreeFiles, Unwritten> {
        let mut diff = Diff::new();
        for (path, file) in writes.entries() {
            let existing = self
                .file_of(path)
                .map_err(|why| Unwritten::write(path, why.failure(), why.words()))?;
            match file {
                Some(printed) => {
                    let mode = existing.map_or(FileMode::File, |old| old.mode);
                    let blob = self
                        .git
                        .write_blob(printed)
                        .map_err(|why| Unwritten::write(path, why.failure(), why.words()))?;
                    diff.insert(path.clone(), Some(TreeFile { mode, blob }));
                }
                None => {
                    if existing.is_some() {
                        diff.insert(path.clone(), None);
                    }
                }
            }
        }
        let tree = self
            .git
            .write_tree(Some(&self.tree), &diff)
            .map_err(|why| Unwritten::commit(why.failure(), why.words()))?;
        let changes = self
            .git
            .file_changes(&self.tree, &tree)
            .map_err(|why| Unwritten::commit(why.failure(), why.words()))?;
        Ok(TreeFiles::with_changes(self.git.clone(), tree, changes))
    }
}

impl<'r> Snapshot<'r> {
    /// The files of `tree`, read through `reader`, as its checkout sees them.
    pub(crate) fn of(reader: &'r Reader, tree: TreeId) -> Snapshot<'r> {
        Snapshot::from_tree_files(reader, TreeFiles::new(reader.git.clone(), tree))
    }

    /// The files of `tree` carrying `changes` since its previous revision.
    pub(crate) fn of_changed(
        reader: &'r Reader,
        tree: TreeId,
        changes: FileChanges,
    ) -> Snapshot<'r> {
        Snapshot::from_tree_files(
            reader,
            TreeFiles::with_changes(reader.git.clone(), tree, changes),
        )
    }

    /// A snapshot over already constructed `files`.
    pub(crate) fn from_tree_files(reader: &'r Reader, files: TreeFiles) -> Snapshot<'r> {
        let files = Arc::new(files);
        let facts = (reader.revisions).of(&files.tree, || {
            Facts::of_tree(Arc::clone(&files), &reader.revisions.0.code)
        });
        Snapshot {
            reader,
            files,
            facts,
        }
    }

    /// The blob at `path`.
    pub(crate) fn blob_of(&self, path: &RepoPath) -> Result<Option<BlobId>, GitError> {
        self.files.blob_of(path)
    }

    /// The design files kept under the design folder `folder`, each by the path it has when `folder` is read as the design folder, with the path and blob it is read from; no blob is read.
    fn design_blobs(
        &self,
        folder: &RepoDir,
    ) -> Result<Vec<(TextFile, RepoPath, BlobId)>, ProjectError> {
        let design = RepoDir::from(&FolderPath::top());
        let mut found = Vec::new();
        for (path, file) in self.reader.git.files(self.tree(), folder).git()? {
            let Some(rest) = folder.holds(&path) else {
                continue;
            };
            if let Some(file_of) = design_file(&design.join(&rest)) {
                found.push((file_of, path, file.blob));
            }
        }
        Ok(found)
    }

    /// The design files `blobs` names, each read from its blob.
    fn design_texts(
        &self,
        blobs: Vec<(TextFile, RepoPath, BlobId)>,
    ) -> Result<DesignFiles, ProjectError> {
        let mut files = DesignFiles::default();
        for (design, path, blob) in blobs {
            if let Some(text) =
                design_text(&path, self.reader.git.read::<DesignText>(&blob).git()?)?
            {
                add_design(&mut files, &design, text);
            }
        }
        Ok(files)
    }

    /// The design kept in the design folder `folder`, read as if it were the repository's design.
    pub(crate) fn design_in(&self, folder: &RepoDir) -> Result<Design, ProjectError> {
        Ok(Design::read_in(self.reader.language.std(), self, folder)?)
    }

    /// The ties table of the design kept in the design folder `folder`; empty where it holds none.
    pub(crate) fn ties_in(&self, folder: &RepoDir) -> Result<TiesTable, ProjectError> {
        let top = RepoDir::from(&FolderPath::top());
        let table = RepoPath::from(&DesignFile::Ties);
        let Some(within) = top.holds(&table) else {
            return Ok(TiesTable::default());
        };
        Ok(held_table(&table_of(self.files.read_as(&folder.join(&within))?))?.clone())
    }

    /// The design and the deliverables ties read as code, read once for every tree whose design files hold the same blobs.
    pub(crate) fn design_read(&self) -> Result<&DesignRead, ProjectError> {
        let mut listed = None;
        let cell = read_once(&self.facts.design, || {
            let blobs = self.design_blobs(&RepoDir::from(&FolderPath::top()))?;
            let key = DesignKey(
                (blobs.iter())
                    .map(|(design, _, blob)| (design.clone(), blob.clone()))
                    .collect(),
            );
            listed = Some(blobs);
            Ok::<_, ProjectError>(self.reader.revisions.design(key))
        })?;
        let language = &self.reader.language;
        let fetch = || {
            let blobs = match listed {
                Some(blobs) => blobs,
                None => self.design_blobs(&RepoDir::from(&FolderPath::top()))?,
            };
            self.design_texts(blobs)
        };
        read_shared(cell, fetch, |files| DesignRead::of(language, files))
    }

    /// The ties table, read once for every tree whose table holds the same blob; empty when the tree holds none.
    pub(crate) fn ties_read(&self) -> Result<&TiesTable, ProjectError> {
        let path = RepoPath::from(&DesignFile::Ties);
        let cell = read_once(&self.facts.ties, || {
            Ok::<_, ProjectError>(self.reader.revisions.ties(self.blob_of(&path).git()?))
        })?;
        held_table(read_shared(cell, || self.files.read_as(&path), table_of)?)
    }

    /// The settings, read once for every tree whose settings hold the same blob; the defaults where the tree holds none.
    pub(crate) fn settings_read(&self) -> Result<&Settings, ProjectError> {
        let path = RepoPath::from(&DesignFile::Settings);
        let cell = read_once(&self.facts.settings, || {
            Ok::<_, ProjectError>(self.reader.revisions.settings(self.blob_of(&path).git()?))
        })?;
        let language = &self.reader.language;
        let fetch = || language.settings(self.files.read_as(&path)?);
        read_shared(cell, fetch, |settings| settings)
    }

    /// The join of the design, its settings, its code deliverables, the ties table and the tree's one reading of its code.
    pub(crate) fn project_at(&self) -> Result<ProjectAt<'_>, ProjectError> {
        let design = self.design_read()?;
        Ok(self.facts.at(
            (&self.reader.language, design),
            self.settings_read()?,
            self.ties_read()?,
        ))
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
        let design = language.design(files);
        let deliverables = design.deliverables();
        let code = (deliverables.shipping::<CodeFolder>())
            .map(|one| CodeDeliverable {
                key: *one.key(),
                dir: one.ships().clone(),
            })
            .collect();
        let mut pages: BTreeMap<NodeKey, RepoPath> = (deliverables.shipping::<HeadedFile>())
            .map(|one| (*one.key(), one.ships().clone()))
            .collect();
        let mut folders: BTreeMap<NodeKey, RepoDir> = (deliverables.shipping::<PlainFolder>())
            .map(|one| (*one.key(), one.ships().clone()))
            .collect();
        let index_field = fair_base::fixed!(fair_base::Name, "index");
        for one in deliverables.shipping::<HeadedTarget>() {
            match one.ships() {
                HeadedPath::File(file) => {
                    pages.insert(*one.key(), file.clone());
                }
                HeadedPath::Folder(dir) => {
                    folders.insert(*one.key(), dir.clone());
                    let raw_index = deliverables
                        .get(one.key())
                        .map(|d| d.text_of(&index_field).trim())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("README.md");
                    let index_rel = raw_index
                        .parse::<RepoPath>()
                        .unwrap_or(fair_base::fixed!(RepoPath, "README.md"));
                    pages.insert(*one.key(), dir.join(&index_rel));
                }
            }
        }
        let unplaced = deliverables.unplaced();
        DesignRead {
            design,
            code,
            pages,
            folders,
            unplaced,
        }
    }

    /// The design.
    pub(crate) fn design(&self) -> &Design {
        &self.design
    }
}

/// A revision's files as its facts and its one reading of its code hold
/// them: a cheap owned handle to the same files.
pub(crate) type Revision = Arc<dyn Files + Send + Sync>;

/// A ties table as its text read: the table, or why it is none.
pub(crate) type TableRead = Result<Arc<TiesTable>, Unresolved>;

/// The ties table a read found, the empty table for no file.
fn table_of(read: FileOf<TiesTable>) -> TableRead {
    read.present()
        .map(|table| Arc::new(table.unwrap_or_default()))
}

/// The table `read` holds, or the refusal of a table that still holds conflict markers.
fn held_table(read: &TableRead) -> Result<&TiesTable, ProjectError> {
    match read {
        Ok(table) => Ok(table),
        Err(why) => Err(why.clone().into()),
    }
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
        Facts {
            files,
            shared: None,
            design: OnceLock::new(),
            ties: OnceLock::new(),
            settings: OnceLock::new(),
            reading: OnceLock::new(),
            ties_at: OnceLock::new(),
        }
    }

    /// The facts of a tree's `files`, none read yet, whose reading of their code shares each file it reads through `code`, by its blob and place.
    fn of_tree(files: Arc<TreeFiles>, code: &ReadFiles) -> Facts {
        Facts {
            shared: Some((Arc::clone(&files), code.clone())),
            ..Facts::new(files as Revision)
        }
    }

    /// The design read over `language` from the files `files` gives, which only these files read.
    pub(crate) fn own_design(
        &self,
        language: &Language,
        files: impl FnOnce() -> Result<DesignFiles, ProjectError>,
    ) -> Result<&DesignRead, ProjectError> {
        let cell = self.design.get_or_init(Shared::default);
        read_shared(cell, files, |files| DesignRead::of(language, files))
    }

    /// The ties table these files hold, which only they read; empty when they hold none.
    pub(crate) fn own_ties(&self) -> Result<&TiesTable, ProjectError> {
        let path = RepoPath::from(&DesignFile::Ties);
        let cell = self.ties.get_or_init(Shared::default);
        held_table(read_shared(cell, || self.files.read_as(&path), table_of)?)
    }

    /// The settings these files hold, which only they read, against the kinds `language` was loaded over; the defaults when they hold none.
    pub(crate) fn own_settings(&self, language: &Language) -> Result<&Settings, ProjectError> {
        let path = RepoPath::from(&DesignFile::Settings);
        let cell = self.settings.get_or_init(Shared::default);
        let fetch = || language.settings(self.files.read_as(&path)?);
        read_shared(cell, fetch, |settings| settings)
    }

    /// The join of `design`, read over `language`, `settings`, `ties` and the files' one reading of their code.
    pub(crate) fn at<'a>(
        &'a self,
        (language, design): (&'a Language, &'a DesignRead),
        settings: &'a Settings,
        ties: &'a TiesTable,
    ) -> ProjectAt<'a> {
        ProjectAt {
            design: &design.design,
            language,
            settings,
            code: &design.code,
            pages: &design.pages,
            folders: &design.folders,
            unplaced: &design.unplaced,
            ties,
            reading: self.reading.get_or_init(|| self.reading()),
            ties_at: &self.ties_at,
            tree: self.shared.as_ref().map(|(files, _)| &**files),
        }
    }

    /// The one reading of the code of these files, which nothing else makes: a tree's shares each file it reads with its repository's other trees.
    #[expect(
        clippy::disallowed_methods,
        reason = "the revision is the owner of its one reading, and only a folder on disk, which has no blobs, is read unshared"
    )]
    fn reading(&self) -> CodeFiles {
        match &self.shared {
            Some((files, code)) => CodeFiles::shared(Arc::clone(files) as Arc<_>, code),
            None => CodeFiles::new(Arc::clone(&self.files)),
        }
    }
}

impl<'a> ProjectAt<'a> {
    /// The revision's one reading of its code, over its files: what every
    /// read of its code reads through, the ties, an index, a writer of rows
    /// and a follow among them, each file read the first time one asks.
    #[must_use]
    pub fn reading(&self) -> &'a CodeFiles {
        self.reading
    }

    /// The directory of the git submodule the folder `dir` lies in, the innermost where submodules nest; `None` where it lies in none, and for a folder on disk, which no repository holds.
    ///
    /// # Errors
    /// Git fails, or `dir` lies in a submodule whose commit no repository here holds, which the files state.
    pub fn submodule(&self, dir: &RepoDir) -> Result<Option<RepoDir>, Unreadable> {
        let Some(tree) = self.tree else {
            return Ok(None);
        };
        tree.submodule(dir)
    }

    /// The ties read against the design and the code through the
    /// revision's one reading, each file a row names read once, the first
    /// time a question needs the code.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn ties_at(&self) -> Result<&'a TiesAt, Unreadable> {
        let read = self.ties_at.get_or_init(|| {
            let files: BTreeSet<RepoPath> = self.tied_files().collect();
            self.reading.read_each(files, fair_os::on_each_core);
            TiesAt::read(self.tied())
        });
        read.as_ref().map_err(Clone::clone)
    }
}
