//! The project as one tree holds it: its files, read lazily, and its
//! design, ties table and settings, each read once for as long as the files
//! it is read from hold the same blobs, whatever tree holds them; the diff,
//! renames and line counts from another snapshot; and the trees a change
//! writes over it, which only write git objects.

use crate::error::GitResult as _;
use fair_base::{
    BlobId, Cell, DesignFile, Fails as _, FileChanges, FileWrites, Files, FilesAs as _, FilesWrite,
    PlainPath, Rename, RepoDir, RepoPath, Sink, TextFile, TreeId, Unreadable, Unwritten,
};
use fair_form::Print;
use fair_git::{Labels, Patch};
use fair_lang::{Design, DesignChange, DesignText, Taken, WrittenText};
use fair_ties::{CommitSpan, ConfirmedTable, Moves, TiesMerged, TiesTable, Unresolved};

use crate::confirming::confirmed_path;
use crate::edits::{Stored, TreeEdit, UntakenWrite, WorkerEdit};
use crate::merging::merges_as_rows;
use crate::read::{DesignRead, design_text};
use crate::{
    Diff, FileMode, FollowedSpan, PathRule, ProjectAt, ProjectError, Settings, Settled, Snapshot,
    Stat, TreeFile, Unmerged,
};

/// What a merge does with the file of the confirmations.
pub(crate) enum ConfirmedMerge {
    /// The files merged into hold it already.
    Same,
    /// It becomes this file, or goes where there is none.
    Written(Option<TreeFile>),
}

/// What a read of a write's files does with the ties table and the settings.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tables {
    /// Refuses them: a worker writes neither.
    Refused,
    /// Reads each through its own form, refusing a table that holds conflict markers or settings that do not read: a person's or a merge's.
    Read,
}

/// A design file a writer wrote at `path`, as `file` or removed, taken onto
/// the edit as its kind takes it: design text through the language, a
/// table through its own form.
struct Taking<'t, 'r, 'o> {
    from: &'t Snapshot<'r>,
    over: &'t Snapshot<'o>,
    path: &'t RepoPath,
    file: Option<&'t TreeFile>,
    tables: Tables,
    edit: &'t mut TreeEdit,
    text: &'t mut WrittenText,
}

/// It took the file, or refuses it with why, or failed.
type TakeFile = Result<Result<(), UntakenWrite>, ProjectError>;

impl Taking<'_, '_, '_> {
    /// The text of the file written, none where it was removed.
    fn read(&self) -> Result<Option<DesignText>, ProjectError> {
        let Some(file) = self.file else {
            return Ok(None);
        };
        design_text(
            self.path,
            self.from.reader.git.read::<DesignText>(&file.blob).git()?,
        )
    }

    /// The table written, where tables are read and it was not removed.
    fn table(&self) -> Result<&TreeFile, UntakenWrite> {
        match (self.tables, self.file) {
            (Tables::Read, Some(file)) => Ok(file),
            (Tables::Refused, _) | (Tables::Read, None) => {
                Err(UntakenWrite::table(self.path.clone()))
            }
        }
    }
    /// Takes one design file into `self.text` or `self.edit`.
    fn take(&mut self, file: &DesignFile) -> TakeFile {
        match file {
            DesignFile::Text(text) => match text {
                TextFile::Fair(design) => {
                    let read = self.read()?;
                    self.text.fair(design.clone(), read);
                    Ok(Ok(()))
                }
                TextFile::Ids => {
                    let over = self.over.design_at(self.path)?;
                    let read = self.read()?;
                    self.text.ids(over, read);
                    Ok(Ok(()))
                }
            },
            DesignFile::Ties => {
                let file = match self.table() {
                    Ok(file) => file,
                    Err(untaken) => return Ok(Err(untaken)),
                };
                let table = self.from.reader.table_stored(&file.blob)?;
                self.edit.ties(table);
                Ok(Ok(()))
            }
            DesignFile::Settings => {
                let file = match self.table() {
                    Ok(file) => file,
                    Err(untaken) => return Ok(Err(untaken)),
                };
                let settings = self.from.reader.settings_stored(&file.blob)?;
                self.edit.settings(settings);
                Ok(Ok(()))
            }
        }
    }
}

/// A snapshot's files are its tree's.
impl Files for Snapshot<'_> {
    fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        self.files.open(path, into)
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        self.files.paths(dir)
    }

    fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
        self.files.is_file(path)
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        self.files.is_dir(dir)
    }

    fn changes(&self) -> Option<&FileChanges> {
        self.files.changes()
    }
}

impl<'r> FilesWrite for Snapshot<'r> {
    type Next = Snapshot<'r>;

    fn write_files(&self, writes: &FileWrites) -> Result<Snapshot<'r>, Unwritten> {
        let next = self.files.write_files(writes)?;
        Ok(Snapshot::from_tree_files(self.reader, next))
    }
}

impl<'r> Snapshot<'r> {
    /// The tree that holds it, which keys what was checked on it.
    #[must_use]
    pub fn tree(&self) -> &TreeId {
        &self.files.tree
    }

    /// The blob at `path`, or `None`.
    ///
    /// # Errors
    /// When git fails.
    pub fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, ProjectError> {
        self.blob_of(path).git()
    }

    /// The file at `path` with its mode, or `None`.
    ///
    /// # Errors
    /// When git fails.
    pub fn file(&self, path: &RepoPath) -> Result<Option<TreeFile>, ProjectError> {
        self.files.file_of(path).git()
    }

    /// Reads the UTF-8 text of the file at `path`, or `None` when absent or unreadable as UTF-8.
    ///
    /// # Errors
    /// When git fails.
    pub fn read_text(&self, path: &RepoPath) -> Result<Option<String>, ProjectError> {
        struct PlainText(String);
        impl fair_form::Format for PlainText {
            type Fault = fair_form::Fault;
            fn read(raw: fair_form::Raw<'_>) -> Result<PlainText, Self::Fault> {
                Ok(PlainText(raw.text()?.to_owned()))
            }
        }
        match self.read_as::<PlainText>(path)? {
            fair_base::FileOf::Read(PlainText(text)) => Ok(Some(text)),
            fair_base::FileOf::Absent | fair_base::FileOf::Malformed(_) => Ok(None),
        }
    }

    /// Restores `paths` in the checkout directory `dir` to match this snapshot: files present in this snapshot are written back with their bytes and mode, and files absent from it are removed (along with any empty parent folders created beneath `dir`).
    ///
    /// # Errors
    /// When reading a blob from git fails or writing/removing a file on disk fails.
    pub fn restore_paths(
        &self,
        dir: &std::path::Path,
        paths: &[RepoPath],
    ) -> Result<(), ProjectError> {
        struct RawBytes(Vec<u8>);
        impl fair_form::Format for RawBytes {
            type Fault = fair_form::Fault;
            fn read(raw: fair_form::Raw<'_>) -> Result<RawBytes, Self::Fault> {
                Ok(RawBytes(raw.bytes().to_vec()))
            }
        }
        use fair_os::WholeFile as _;
        use std::os::unix::ffi::OsStrExt as _;
        for path in paths {
            let target = dir.join(path.as_str());
            if let Some(file) = self.file(path)? {
                let bytes = match self.reader.git.read::<RawBytes>(&file.blob).git()? {
                    fair_base::FileOf::Read(RawBytes(bytes)) => bytes,
                    fair_base::FileOf::Absent | fair_base::FileOf::Malformed(_) => continue,
                };
                // Unlink any existing symlink or directory at target, then verify no parent component is a symlink.
                let existing = fair_os::Disk::facts(&target)?;
                if existing.as_ref().is_some_and(|f| f.target().is_some()) {
                    fair_os::Disk::remove_file(&target)?;
                } else if existing.is_some() && fair_os::Disk::is_folder(&target) {
                    fair_os::Disk::remove_dir(&target)?;
                }
                fair_os::Disk::ensure_no_symlink_components(dir, &target)?;
                if let Some(parent) = target.parent() {
                    fair_os::Disk::make_dir(parent)?;
                }
                if file.mode == fair_git::FileMode::Symlink {
                    let link_to = std::ffi::OsStr::from_bytes(&bytes);
                    fair_os::Disk::link(&target, std::path::Path::new(link_to))?;
                } else {
                    target.copy_whole(&mut bytes.as_slice())?;
                    let bits = if file.mode == fair_git::FileMode::Executable {
                        0o755
                    } else {
                        0o644
                    };
                    fair_os::Disk::set_mode(&target, bits)?;
                }
            } else {
                if fair_os::Disk::facts(&target)?.is_some_and(|f| f.target().is_none())
                    && fair_os::Disk::is_folder(&target)
                {
                    fair_os::Disk::remove_dir(&target)?;
                } else {
                    fair_os::Disk::remove_file(&target)?;
                }
                let mut parent = target.parent();
                while let Some(folder) = parent {
                    if folder == dir || !folder.starts_with(dir) {
                        break;
                    }
                    if fair_os::Disk::remove_empty_dir(folder).is_err() {
                        break;
                    }
                    parent = folder.parent();
                }
            }
        }
        Ok(())
    }

    /// The design, read once while its files hold the same blobs, whatever tree holds them.
    ///
    /// # Errors
    /// When git fails, or a design file is not UTF-8.
    pub fn design(&self) -> Result<&Design, ProjectError> {
        self.design_read().map(DesignRead::design)
    }

    /// The ties table, read once while it holds the same blob; empty when the tree holds none.
    ///
    /// # Errors
    /// When git fails, or the table does not read.
    pub fn ties(&self) -> Result<&TiesTable, ProjectError> {
        self.ties_read()
    }

    /// The tool's settings, read once while they hold the same blob, against the layers of the kinds in use; the defaults where the tree holds none.
    ///
    /// # Errors
    /// When git fails, or the settings do not read.
    pub fn settings(&self) -> Result<&Settings, ProjectError> {
        self.settings_read()
    }

    /// The design with its settings, deliverables, ties and code, as views, layers and the design check read it.
    ///
    /// # Errors
    /// When the design, the settings or the ties table does not read.
    pub fn at(&self) -> Result<ProjectAt<'_>, ProjectError> {
        self.project_at()
    }

    /// The changes from `from` to this one.
    ///
    /// # Errors
    /// When git fails.
    pub fn since(&self, from: &Snapshot<'_>) -> Result<Diff, ProjectError> {
        self.reader.git.diff(from.tree(), self.tree()).git()
    }

    /// These files as a check of the project finds them: without the design folder where the settings say that no check reads it.
    ///
    /// # Errors
    /// When git fails, or the settings do not read.
    pub fn for_checks(&self) -> Result<Snapshot<'r>, ProjectError> {
        let mut removed = Diff::new();
        if !self.settings()?.checks_read_design {
            let design = self.paths(&fair_base::KeptFolder::Design.dir())?;
            removed.extend(design.into_iter().map(|path| (path, None)));
        }
        let tree = self.reader.git.write_tree(Some(self.tree()), &removed);
        Ok(Snapshot::of(self.reader, tree.git()?))
    }

    /// Whether this tree is `was` but for the files the host keeps in the shared folder. Nothing else that git holds in the two differs, a submodule's link or a path no [`RepoPath`] spells included.
    ///
    /// # Errors
    /// When git fails.
    pub fn is_same_beside_shared(&self, was: &Snapshot<'_>) -> Result<bool, ProjectError> {
        let changed = self.since(was)?;
        let is_shared = |path: &RepoPath| {
            fair_base::KeptFolder::of(path) == Some(fair_base::KeptFolder::Shared)
        };
        if !changed.keys().all(is_shared) {
            return Ok(false);
        }
        let git = &self.reader.git;
        Ok(git.write_tree(Some(was.tree()), &changed).git()? == *self.tree())
    }

    /// Each path added, changed or removed from `from` to this one.
    ///
    /// # Errors
    /// When git fails.
    pub fn changes_since(&self, from: &Snapshot<'_>) -> Result<FileChanges, ProjectError> {
        self.reader.git.file_changes(from.tree(), self.tree()).git()
    }

    /// Each file git finds renamed from `from` to this one.
    ///
    /// # Errors
    /// When git fails.
    pub(crate) fn renames_since(&self, from: &Snapshot<'_>) -> Result<Vec<Rename>, ProjectError> {
        self.reader.git.renames(from.tree(), self.tree()).git()
    }

    /// The span of commits from `from` to this one, followed: the files they changed, each file git finds renamed, and what they did with the code this one's tie rows name, of the rows whose link `from`'s table holds alike.
    ///
    /// # Errors
    /// When git fails, or a file at either end does not read.
    pub fn followed_since(&self, from: &Snapshot<'_>) -> Result<FollowedSpan, ProjectError> {
        let renames = self.renames_since(from)?;
        let diff = self.since(from)?;
        let changed: Vec<RepoPath> = diff.keys().cloned().collect();
        let (before, after) = (from.at()?, self.at()?);
        let moves = (CommitSpan::new(before.tied(), after.tied(), &renames, &changed).follow())
            .map_err(ProjectError::from)?;
        Ok(FollowedSpan {
            diff,
            renames,
            moves,
        })
    }

    /// The line counts of each path that differs from `from` to this one, leaving out the paths `without` names.
    ///
    /// # Errors
    /// When git fails.
    pub fn stat_since(
        &self,
        from: &Snapshot<'_>,
        without: &[PathRule],
    ) -> Result<Vec<Stat>, ProjectError> {
        self.reader
            .git
            .stat(from.tree(), self.tree(), without)
            .git()
    }

    /// `diff`, files a worker wrote over these, as the language takes it: each `.fair` file and the ids table as `diff` holds it, taken by the language over this design; and the plain files of `diff`. Or why it takes none: the language takes none of its design text, or it writes the ties table or the settings, which no worker writes.
    ///
    /// # Errors
    /// When git fails, a design file is not UTF-8, or the language fails otherwise than refusing the text.
    pub fn from_worker(
        &self,
        diff: &Diff,
    ) -> Result<Result<WorkerEdit, UntakenWrite>, ProjectError> {
        Ok(self
            .taken(self, diff, Tables::Refused)?
            .map(TreeEdit::into_worker))
    }

    /// `diff`, files a person wrote over these, as [`Snapshot::from_worker`] takes a worker's, with the ties table and the settings each read through its own form.
    ///
    /// # Errors
    /// As [`Snapshot::from_worker`], and when the ties table holds conflict markers or the settings do not read.
    pub fn from_person(&self, diff: &Diff) -> Result<Result<TreeEdit, UntakenWrite>, ProjectError> {
        self.taken(self, diff, Tables::Read)
    }

    /// The three-way merge onto these files of what `theirs` changed since `base`, by git's merge of each file's lines, its design text taken by the language as [`Snapshot::replayed`] takes it, and its ties table by [`Snapshot::ties_merged`]; or the files git's merge conflicts in, the ties table among them where both changed one link otherwise or a table holds conflict markers, or why the language takes none of the merged design text.
    ///
    /// # Errors
    /// When git fails, a design file is not UTF-8, or the language fails otherwise than refusing the text.
    pub fn merged(
        &self,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
    ) -> Result<Result<TreeEdit, Unmerged>, ProjectError> {
        let labels = Labels {
            base: fair_base::fixed!(fair_git::MarkerLabel, "base"),
            ours: fair_base::fixed!(fair_git::MarkerLabel, "ours"),
            theirs: fair_base::fixed!(fair_git::MarkerLabel, "theirs"),
        };
        Ok(self
            .merged_as(labels, base, theirs, &Settled::default())?
            .map_err(|(why, _)| why))
    }

    /// [`Snapshot::merged`] with `settled` in place of git's merge of the files it holds, an ids table among them written over these files, and git's conflict markers naming each side by `labels`; and on a refusal the tree git's merge wrote, its markers in each file that conflicts and its tables by [`Snapshot::tables_merged`].
    pub(crate) fn merged_as(
        &self,
        labels: Labels,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
        settled: &Settled,
    ) -> Result<Result<TreeEdit, (Unmerged, TreeId)>, ProjectError> {
        let git = &self.reader.git;
        let merged = git
            .merge(base.tree(), self.tree(), theirs.tree(), labels)
            .git()?;
        let tree = merged.tree().clone();
        // A table merges as rows, so a clash of git's lines in it is no conflict.
        let mut conflicts: Vec<RepoPath> = (merged.conflicting().iter())
            .filter(|&path| !settled.files.contains_key(path) && !merges_as_rows(path))
            .cloned()
            .collect();
        let confirmed = confirmed_path();
        if !settled.files.contains_key(&confirmed) && self.confirmed_merged(base, theirs)?.is_err()
        {
            conflicts.push(confirmed);
        }
        let ties = RepoPath::from(&DesignFile::Ties);
        let rows = if settled.ties.is_some() {
            Some(None)
        } else if let Ok(merged) =
            self.ties_merged(base.blob(&ties)?.as_ref(), theirs.blob(&ties)?.as_ref())?
        {
            match merged {
                TiesMerged::Same => Some(None),
                TiesMerged::Rows(table) => Some(self.rows_written(Some(&table))?),
                // A meeting waits until a person keeps one side's rows.
                TiesMerged::Met(_) => None,
            }
        } else {
            // A table holding markers waits until a person resolves it.
            None
        };
        let why = match rows {
            Some(rows) if conflicts.is_empty() => {
                let files = git.diff(self.tree(), &tree).git()?;
                match self.three_way(base, theirs, files, rows, settled)? {
                    Ok(edit) => return Ok(Ok(edit)),
                    Err(why) => Unmerged::Untaken(why),
                }
            }
            Some(_) => Unmerged::Conflicts(conflicts),
            None => {
                conflicts.push(ties);
                Unmerged::Conflicts(conflicts)
            }
        };
        let (tables, _) = self.tables_merged(labels, base, theirs, settled)?;
        Ok(Err((why, git.write_tree(Some(&tree), &tables).git()?)))
    }

    /// The ties table of the three-way merge onto these files of the table `theirs` holds, changed since the table `base` holds, each named by its blob, none where no table was: as these files hold it where `theirs` holds `base`'s; `theirs`'s where these hold `base`'s; and else as `TiesTable::merged` gives it, which says where the two meet. `Unresolved` where a table the merge takes holds conflict markers. The one rule of the table where two sides changed it since a base, which every merge of two trees and every edit of the table brought onto a table other than its own reaches.
    ///
    /// # Errors
    /// When git fails, or a table is not UTF-8.
    pub fn ties_merged(
        &self,
        base: Option<&BlobId>,
        theirs: Option<&BlobId>,
    ) -> Result<Result<TiesMerged, Unresolved>, ProjectError> {
        if theirs == base {
            return Ok(Ok(TiesMerged::Same));
        }
        let reader = &self.reader;
        let theirs = match reader.ties_of(theirs)? {
            Ok(theirs) => theirs,
            Err(why) => return Ok(Err(why)),
        };
        let ours = self.blob(&RepoPath::from(&DesignFile::Ties))?;
        if ours.as_ref() == base {
            return Ok(Ok(TiesMerged::Rows(TiesTable::clone(&theirs))));
        }
        let (ours, base) = (reader.ties_of(ours.as_ref())?, reader.ties_of(base)?);
        Ok(ours.and_then(|ours| Ok(ours.merged(&*base?, &theirs))))
    }

    /// The file of the confirmations that the three-way merge onto these files of what `theirs` recorded since `base` writes: `theirs`'s where these hold `base`'s; and else the rows [`ConfirmedTable::merged`] gives, no file where it gives none. [`Unresolved`] where a table the merge takes does not read.
    pub(crate) fn confirmed_merged(
        &self,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
    ) -> Result<Result<ConfirmedMerge, Unresolved>, ProjectError> {
        let path = confirmed_path();
        let (was, own, other) = (base.blob(&path)?, self.blob(&path)?, theirs.blob(&path)?);
        if other == was || other == own {
            return Ok(Ok(ConfirmedMerge::Same));
        }
        let read =
            |side: &Snapshot<'_>| -> Result<Result<ConfirmedTable, Unresolved>, ProjectError> {
                let held = side.read_as::<ConfirmedTable>(&path)?.present();
                Ok(held.map(Option::unwrap_or_default))
            };
        let table = if own == was {
            read(theirs)?
        } else {
            let (ours, base, theirs) = (read(self)?, read(base)?, read(theirs)?);
            ours.and_then(|ours| Ok(ours.merged(&base?, &theirs?).0))
        };
        let table = match table {
            Ok(table) => table,
            Err(why) => return Ok(Err(why)),
        };
        let held = Some(&table).filter(|table| **table != ConfirmedTable::default());
        let file = self.file_as(&path, held.map(|table| table as &dyn Print))?;
        Ok(Ok(ConfirmedMerge::Written(file)))
    }

    /// The table a merge gave, stored; none where ours already holds it.
    fn rows_written(
        &self,
        table: Option<&TiesTable>,
    ) -> Result<Option<Stored<TiesTable>>, ProjectError> {
        table.map(|table| self.reader.store(table)).transpose()
    }

    /// The file at `path` written as `value`, a blob that keeps the mode this tree gives the path, a plain file where it has none, or none for a removal.
    fn file_as(
        &self,
        path: &RepoPath,
        value: Option<&dyn Print>,
    ) -> Result<Option<TreeFile>, ProjectError> {
        let Some(value) = value else { return Ok(None) };
        Ok(Some(TreeFile {
            mode: self.mode_of(path)?,
            blob: self.reader.git.write_blob(value).git()?,
        }))
    }

    /// The plain file `path` written as `value`, a blob that keeps the mode this tree gives the path, a plain file where it has none, or none for a removal: what a [`TreeEdit`] takes a file a layer printed as.
    ///
    /// # Errors
    /// When the value does not print, or git fails.
    pub fn put<P: Print>(
        &self,
        path: &PlainPath,
        value: Option<&P>,
    ) -> Result<Option<TreeFile>, ProjectError> {
        self.file_as(path.path(), value.map(|value| value as &dyn Print))
    }

    /// `value` stored as a blob a tree takes as an `F`: the ties table a change of rows writes.
    ///
    /// # Errors
    /// When the value does not print, or git fails.
    pub fn store<F: fair_form::Format + Print>(
        &self,
        value: &F,
    ) -> Result<Stored<F>, ProjectError> {
        self.reader.store(value)
    }

    /// The mode this tree gives `path`, a plain file's where it has none.
    fn mode_of(&self, path: &RepoPath) -> Result<FileMode, ProjectError> {
        Ok(self.file(path)?.map_or(FileMode::File, |file| file.mode))
    }

    /// The design text the file at `path` holds, none where there is none.
    fn design_at(&self, path: &RepoPath) -> Result<Option<DesignText>, ProjectError> {
        design_text(path, self.read_as::<DesignText>(path)?)
    }

    /// Both tables of the three-way merge onto these files of what `theirs` changed since `base` as their rows merge, never git's lines, each that `settled` holds as it holds it: the ids table as the language brings `theirs`'s rows onto these files' ([`fair_lang::DesignFiles::ids_onto`]), so every key either side minted stays, the ties table by [`Snapshot::ties_merged`], each link both changed otherwise between git's conflict markers, each side named by `labels`, and the confirmations by [`Snapshot::confirmed_merged`], left out where one does not read; and the tables so marked, or left as `theirs` holds them because a line of one does not read. What the tables hold where a merge does not take every file.
    pub(crate) fn tables_merged(
        &self,
        labels: Labels,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
        settled: &Settled,
    ) -> Result<(Diff, Vec<RepoPath>), ProjectError> {
        let (ids, ties) = (
            RepoPath::from(&DesignFile::IDS),
            RepoPath::from(&DesignFile::Ties),
        );
        let mut tables = Diff::new();
        let mut marked = Vec::new();
        if let Some(file) = settled.files.get(&ids) {
            tables.insert(ids, file.clone());
        } else {
            let table = (self.design()?).files().ids_onto(
                base.design_at(&ids)?.as_ref(),
                theirs.design_at(&ids)?.as_ref(),
            );
            if let Some(table) = table {
                let file = self.file_as(&ids, table.as_ref().map(|table| table as &dyn Print))?;
                tables.insert(ids, file);
            } else {
                // A line that does not read holds a key no merge can keep: theirs stays as they left it.
                tables.insert(ids.clone(), theirs.file(&ids)?);
                marked.push(ids);
            }
        }
        if let Some(table) = &settled.ties {
            tables.insert(ties.clone(), self.file_as(&ties, Some(table))?);
        } else if let Ok(merged) =
            self.ties_merged(base.blob(&ties)?.as_ref(), theirs.blob(&ties)?.as_ref())?
        {
            match merged {
                TiesMerged::Same => {}
                TiesMerged::Rows(table) => {
                    let file = self.file_as(&ties, Some(&table))?;
                    tables.insert(ties.clone(), file);
                }
                TiesMerged::Met(meeting) => {
                    let ours = Cell::try_from(labels.ours).ok();
                    let theirs = Cell::try_from(labels.theirs).ok();
                    let table = meeting.marked(ours.as_ref(), theirs.as_ref());
                    let file = self.file_as(&ties, Some(&table))?;
                    tables.insert(ties.clone(), file);
                    marked.push(ties.clone());
                }
            }
        } else {
            // A table that holds markers merges no more: theirs stays as they left it.
            tables.insert(ties.clone(), theirs.file(&ties)?);
            marked.push(ties.clone());
        }
        let confirmed = confirmed_path();
        if let Some(file) = settled.files.get(&confirmed) {
            tables.insert(confirmed, file.clone());
        } else if let Ok(ConfirmedMerge::Written(file)) = self.confirmed_merged(base, theirs)? {
            tables.insert(confirmed, file);
        }
        Ok((tables, marked))
    }

    /// The three-way merge onto these files of what `theirs` changed since `base`, each file `theirs` changed as it holds it: each `.fair` file taken whole, and the ids table as the rows `theirs` added and removed since `base`'s brought onto this tree's, taken by the language over this design. The ties table stays as these files hold it, for the caller to move its rows, and the confirmations merge by row. Or why the language takes none of its design text. `settled` holds files the caller gives in place of `theirs`'s, an ids table among them written over these files.
    ///
    /// # Errors
    /// When git fails, a design file is not UTF-8, or the language fails otherwise than refusing the text.
    pub fn replayed(
        &self,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
        settled: &Settled,
    ) -> Result<Result<TreeEdit, UntakenWrite>, ProjectError> {
        self.three_way(base, theirs, theirs.since(base)?, None, settled)
    }

    /// `files`, what a three-way merge of `theirs` from `base` writes over these files, with `settled` in place of its files, the ids table as `theirs` wrote it over `base`, or as `settled` holds it over these files, as the language takes it, and the ties table as `ties` writes it, or as `settled` holds it: the one rule of a design text two trees changed since a base.
    fn three_way(
        &self,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
        mut files: Diff,
        mut ties: Option<Stored<TiesTable>>,
        settled: &Settled,
    ) -> Result<Result<TreeEdit, UntakenWrite>, ProjectError> {
        let (ids, table) = (
            RepoPath::from(&DesignFile::IDS),
            RepoPath::from(&DesignFile::Ties),
        );
        files.remove(&ids);
        files.remove(&table);
        let mut over = base;
        if !settled.files.contains_key(&ids) && theirs.blob(&ids)? != base.blob(&ids)? {
            files.insert(ids.clone(), theirs.file(&ids)?);
        }
        let confirmed = confirmed_path();
        files.remove(&confirmed);
        // A table that does not read reaches no other tree.
        if let Ok(ConfirmedMerge::Written(file)) = self.confirmed_merged(base, theirs)? {
            files.insert(confirmed, file);
        }
        for (path, file) in &settled.files {
            if *path == ids {
                over = self;
            }
            if self.file(path)? == *file {
                files.remove(path);
            } else {
                files.insert(path.clone(), file.clone());
            }
        }
        if let Some(settled) = &settled.ties {
            ties = Some(self.reader.store(settled)?);
        }
        Ok(self.taken(over, &files, Tables::Read)?.map(|mut edit| {
            if let Some(ties) = ties {
                edit.ties(ties);
            }
            edit
        }))
    }

    /// `diff`, files a writer wrote over `over`, as the language takes it onto these files: each `.fair` file whole as `diff` holds it and the ids table as the rows the writer added and removed over `over`'s reach this tree's, taken by the language over this design; and the files of `diff` that hold no design text. Or why the language takes none of its design text. The one way design text the language did not give reaches another tree.
    fn taken(
        &self,
        over: &Snapshot<'_>,
        diff: &Diff,
        tables: Tables,
    ) -> Result<Result<TreeEdit, UntakenWrite>, ProjectError> {
        let mut edit = TreeEdit::new();
        let mut text = WrittenText::default();
        for (path, file) in diff {
            let design = match PlainPath::try_from(path.clone()) {
                Ok(plain) => {
                    edit.moved(plain, file.clone());
                    continue;
                }
                Err(design) => design,
            };
            let mut taking = Taking {
                from: self,
                over,
                path,
                file: file.as_ref(),
                tables,
                edit: &mut edit,
                text: &mut text,
            };
            if let Err(untaken) = taking.take(&design)? {
                return Ok(Err(untaken));
            }
        }
        if !text.is_empty() {
            match self.design()?.taken(&text)? {
                Taken::Edit(taken) => edit.design(taken.into_change()),
                Taken::Refused(why) => return Ok(Err(UntakenWrite::design(why))),
            }
        }
        Ok(Ok(edit))
    }

    /// The files the language's change `change` of the design writes over these, each a blob that keeps its path's mode.
    fn designed(&self, change: &DesignChange) -> Result<Diff, ProjectError> {
        let mut diff = Diff::new();
        for (file, text) in change.files() {
            let path = RepoPath::from(file);
            let written = self.file_as(&path, text.as_ref().map(|text| text as &dyn Print))?;
            diff.insert(path, written);
        }
        Ok(diff)
    }

    /// The tree of these files with `edit` written over them.
    pub(crate) fn tree_with(&self, edit: &TreeEdit) -> Result<TreeId, ProjectError> {
        let tables = [DesignFile::Ties, DesignFile::Settings].map(|table| RepoPath::from(&table));
        let mut modes = Vec::new();
        for path in tables {
            modes.push((self.mode_of(&path)?, path));
        }
        let mode = |path: &RepoPath| {
            (modes.iter())
                .find(|(_, at)| at == path)
                .map_or(FileMode::File, |(mode, _)| *mode)
        };
        let diff = edit.files(self.designed(edit.change())?, mode);
        self.reader.git.write_tree(Some(self.tree()), &diff).git()
    }

    /// These files with `edit` written over them: the one write of a tree; only git objects are written.
    ///
    /// # Errors
    /// When git fails.
    pub fn with(&self, edit: &TreeEdit) -> Result<Snapshot<'r>, ProjectError> {
        let tree = self.tree_with(edit)?;
        let changes = self.reader.git.file_changes(self.tree(), &tree).git()?;
        Ok(Snapshot::of_changed(self.reader, tree, changes))
    }

    /// These files with the ids table `Design::minted` writes, a key minted for each node no row keys and edited unnamed nodes keyed as `since` had them, every other file as it stands: the one write of minted rows into a tree. Where the checkout these were read through holds another ids table, it is written over it as `Design::minted_over` says, so the rows a formatter minted there keep their keys. None where the table keys every node already, or the design does not read.
    ///
    /// # Errors
    /// When git or a file of the checkout fails.
    pub fn minted(&self, since: Option<&Design>) -> Result<Option<Snapshot<'r>>, ProjectError> {
        let design = match self.design() {
            Ok(design) => design,
            Err(error) if error.failure().of_the_files() => return Ok(None),
            Err(error) => return Err(error),
        };
        let ids = RepoPath::from(&DesignFile::IDS);
        let within = [PathRule::file(ids.clone())];
        // Only a table the checkout edited is stored to be read.
        let held = if self.edited_in_checkout(&within)?.is_empty() {
            Diff::new()
        } else {
            (self.reader.git.stored_edits(self.tree(), &[&within])).git()?
        };
        // A checkout table that does not decode is no table to write over.
        let held = match held.get(&ids) {
            Some(Some(file)) => {
                design_text(&ids, self.reader.git.read::<DesignText>(&file.blob).git()?)
                    .ok()
                    .flatten()
            }
            Some(None) | None => None,
        };
        let minted = match &held {
            Some(held) => design.minted_over(since, held),
            None => design.minted(since),
        };
        let Some(minted) = (minted.ok()).filter(|minted| !minted.is_empty()) else {
            return Ok(None);
        };
        let mut edit = TreeEdit::new();
        edit.design(minted);
        #[expect(
            clippy::disallowed_methods,
            reason = "it writes the ids table alone, which no layer's grant covers"
        )]
        let written = self.with(&edit)?;
        Ok(Some(written))
    }

    /// These files with the unified diff `patch` applied.
    ///
    /// # Errors
    /// When git fails, or the patch does not apply.
    pub fn patched(&self, patch: &Patch) -> Result<Snapshot<'r>, ProjectError> {
        let tree = self.reader.git.apply_patch(self.tree(), patch).git()?;
        let changes = self.reader.git.file_changes(self.tree(), &tree).git()?;
        Ok(Snapshot::of_changed(self.reader, tree, changes))
    }

    /// The patch text from these files to `to`.
    ///
    /// # Errors
    /// When git fails.
    pub fn patch_to(&self, to: &Snapshot<'_>) -> Result<crate::DiffText, ProjectError> {
        self.reader.git.patch_trees(self.tree(), to.tree()).git()
    }

    /// The files `within` names that the checkout these were read through holds otherwise than these do, as git would store them.
    ///
    /// # Errors
    /// When git or a file read fails.
    pub fn edited_in_checkout(&self, within: &[PathRule]) -> Result<Vec<RepoPath>, ProjectError> {
        self.reader.git.edited(self.tree(), within).git()
    }
}

impl Settled {
    /// Settles `path` as `file`, none for a removal; or gives `path` back where it is the ties table, which settles only as a table.
    ///
    /// # Errors
    /// `path` is the ties table.
    pub fn file(&mut self, path: RepoPath, file: Option<TreeFile>) -> Result<(), RepoPath> {
        if DesignFile::in_repo(&path).is_some_and(|file| file.is_ties()) {
            return Err(path);
        }
        self.files.insert(path, file);
        Ok(())
    }

    /// Settles the ties table as `table`.
    pub(crate) fn ties(&mut self, table: TiesTable) {
        self.ties = Some(table);
    }
}

impl Unmerged {
    /// The files it names: those that conflict, or the design files the language does not take.
    #[must_use]
    pub fn paths(&self) -> Vec<RepoPath> {
        match self {
            Unmerged::Conflicts(paths) => paths.clone(),
            Unmerged::Untaken(why) => why.paths(),
        }
    }
}

impl FollowedSpan {
    /// The files the span changed.
    #[must_use]
    pub fn diff(&self) -> &Diff {
        &self.diff
    }

    /// Each file git finds renamed over the span.
    #[must_use]
    pub fn renames(&self) -> &[Rename] {
        &self.renames
    }

    /// What the span did with the code the rows of its end's table name: each row whose code moved, with the row it becomes, and each whose code left with nothing to say for certain where it went.
    #[must_use]
    pub fn moves(&self) -> &Moves {
        &self.moves
    }
}
