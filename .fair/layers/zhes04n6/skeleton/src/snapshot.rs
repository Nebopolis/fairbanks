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
use fair_ties::{CommitSpan, Moves, TiesMerged, TiesTable, Unresolved};

use crate::edits::{Stored, TreeEdit, UntakenWrite, WorkerEdit};
use crate::read::{DesignRead, design_text};
use crate::{
    Diff, FileMode, FollowedSpan, PathRule, ProjectAt, ProjectError, Settings, Settled, Snapshot,
    Stat, TreeFile, Unmerged,
};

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
        todo!()
    }

    /// The table written, where tables are read and it was not removed.
    fn table(&self) -> Result<&TreeFile, UntakenWrite> {
        todo!()
    }
    /// Takes one design file into `self.text` or `self.edit`.
    fn take(&mut self, file: &DesignFile) -> TakeFile {
        todo!()
    }
}

/// A snapshot's files are its tree's.
impl Files for Snapshot<'_> {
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

impl<'r> FilesWrite for Snapshot<'r> {
    type Next = Snapshot<'r>;

    fn write_files(&self, writes: &FileWrites) -> Result<Snapshot<'r>, Unwritten> {
        todo!()
    }
}

impl<'r> Snapshot<'r> {
    /// The tree that holds it, which keys what was checked on it.
    #[must_use]
    pub fn tree(&self) -> &TreeId {
        todo!()
    }

    /// The blob at `path`, or `None`.
    ///
    /// # Errors
    /// When git fails.
    pub fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, ProjectError> {
        todo!()
    }

    /// The file at `path` with its mode, or `None`.
    ///
    /// # Errors
    /// When git fails.
    pub fn file(&self, path: &RepoPath) -> Result<Option<TreeFile>, ProjectError> {
        todo!()
    }

    /// Reads the UTF-8 text of the file at `path`, or `None` when absent or unreadable as UTF-8.
    ///
    /// # Errors
    /// When git fails.
    pub fn read_text(&self, path: &RepoPath) -> Result<Option<String>, ProjectError> {
        todo!()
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
        todo!()
    }

    /// The design, read once while its files hold the same blobs, whatever tree holds them.
    ///
    /// # Errors
    /// When git fails, or a design file is not UTF-8.
    pub fn design(&self) -> Result<&Design, ProjectError> {
        todo!()
    }

    /// The ties table, read once while it holds the same blob; empty when the tree holds none.
    ///
    /// # Errors
    /// When git fails, or the table does not read.
    pub fn ties(&self) -> Result<&TiesTable, ProjectError> {
        todo!()
    }

    /// The tool's settings, read once while they hold the same blob, against the layers of the kinds in use; the defaults where the tree holds none.
    ///
    /// # Errors
    /// When git fails, or the settings do not read.
    pub fn settings(&self) -> Result<&Settings, ProjectError> {
        todo!()
    }

    /// The design with its settings, deliverables, ties and code, as views, layers and the design check read it.
    ///
    /// # Errors
    /// When the design, the settings or the ties table does not read.
    pub fn at(&self) -> Result<ProjectAt<'_>, ProjectError> {
        todo!()
    }

    /// The changes from `from` to this one.
    ///
    /// # Errors
    /// When git fails.
    pub fn since(&self, from: &Snapshot<'_>) -> Result<Diff, ProjectError> {
        todo!()
    }

    /// Each path added, changed or removed from `from` to this one.
    ///
    /// # Errors
    /// When git fails.
    pub fn changes_since(&self, from: &Snapshot<'_>) -> Result<FileChanges, ProjectError> {
        todo!()
    }

    /// Each file git finds renamed from `from` to this one.
    ///
    /// # Errors
    /// When git fails.
    pub(crate) fn renames_since(&self, from: &Snapshot<'_>) -> Result<Vec<Rename>, ProjectError> {
        todo!()
    }

    /// The span of commits from `from` to this one, followed: the files they changed, each file git finds renamed, and what they did with the code this one's tie rows name, of the rows whose link `from`'s table holds alike.
    ///
    /// # Errors
    /// When git fails, or a file at either end does not read.
    pub fn followed_since(&self, from: &Snapshot<'_>) -> Result<FollowedSpan, ProjectError> {
        todo!()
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
        todo!()
    }

    /// `diff`, files a worker wrote over these, as the language takes it: each `.fair` file and the ids table as `diff` holds it, taken by the language over this design; and the plain files of `diff`. Or why it takes none: the language takes none of its design text, or it writes the ties table or the settings, which no worker writes.
    ///
    /// # Errors
    /// When git fails, a design file is not UTF-8, or the language fails otherwise than refusing the text.
    pub fn from_worker(
        &self,
        diff: &Diff,
    ) -> Result<Result<WorkerEdit, UntakenWrite>, ProjectError> {
        todo!()
    }

    /// `diff`, files a person wrote over these, as [`Snapshot::from_worker`] takes a worker's, with the ties table and the settings each read through its own form.
    ///
    /// # Errors
    /// As [`Snapshot::from_worker`], and when the ties table holds conflict markers or the settings do not read.
    pub fn from_person(&self, diff: &Diff) -> Result<Result<TreeEdit, UntakenWrite>, ProjectError> {
        todo!()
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
        todo!()
    }

    /// [`Snapshot::merged`] with `settled` in place of git's merge of the files it holds, an ids table among them written over these files, and git's conflict markers naming each side by `labels`; and on a refusal the tree git's merge wrote, its markers in each file that conflicts and its tables by [`Snapshot::tables_merged`].
    pub(crate) fn merged_as(
        &self,
        labels: Labels,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
        settled: &Settled,
    ) -> Result<Result<TreeEdit, (Unmerged, TreeId)>, ProjectError> {
        todo!()
    }

    /// The ties table of the three-way merge onto these files of the table `theirs` holds, changed since the table `base` holds, each named by its blob, none where no table was: as these files hold it where `theirs` holds `base`'s; `theirs`'s where these hold `base`'s; and else as [`TiesTable::merged`] gives it, which says where the two meet. [`Unresolved`] where a table the merge takes holds conflict markers. The one rule of the table where two sides changed it since a base, which every merge of two trees and every edit of the table brought onto a table other than its own reaches.
    ///
    /// # Errors
    /// When git fails, or a table is not UTF-8.
    pub fn ties_merged(
        &self,
        base: Option<&BlobId>,
        theirs: Option<&BlobId>,
    ) -> Result<Result<TiesMerged, Unresolved>, ProjectError> {
        todo!()
    }

    /// The table a merge gave, stored; none where ours already holds it.
    fn rows_written(
        &self,
        table: Option<&TiesTable>,
    ) -> Result<Option<Stored<TiesTable>>, ProjectError> {
        todo!()
    }

    /// The file at `path` written as `value`, a blob that keeps the mode this tree gives the path, a plain file where it has none, or none for a removal.
    fn file_as(
        &self,
        path: &RepoPath,
        value: Option<&dyn Print>,
    ) -> Result<Option<TreeFile>, ProjectError> {
        todo!()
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
        todo!()
    }

    /// `value` stored as a blob a tree takes as an `F`: the ties table a change of rows writes.
    ///
    /// # Errors
    /// When the value does not print, or git fails.
    pub fn store<F: fair_form::Format + Print>(
        &self,
        value: &F,
    ) -> Result<Stored<F>, ProjectError> {
        todo!()
    }

    /// The mode this tree gives `path`, a plain file's where it has none.
    fn mode_of(&self, path: &RepoPath) -> Result<FileMode, ProjectError> {
        todo!()
    }

    /// The design text the file at `path` holds, none where there is none.
    fn design_at(&self, path: &RepoPath) -> Result<Option<DesignText>, ProjectError> {
        todo!()
    }

    /// Both tables of the three-way merge onto these files of what `theirs` changed since `base` as their rows merge, never git's lines, each that `settled` holds as it holds it: the ids table as the language brings `theirs`'s rows onto these files' ([`fair_lang::DesignFiles::ids_onto`]), so every key either side minted stays, and the ties table by [`Snapshot::ties_merged`], each link both changed otherwise between git's conflict markers, each side named by `labels`; and the tables so marked, or left as `theirs` holds them because a line of one does not read. What the tables hold where a merge does not take every file.
    pub(crate) fn tables_merged(
        &self,
        labels: Labels,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
        settled: &Settled,
    ) -> Result<(Diff, Vec<RepoPath>), ProjectError> {
        todo!()
    }

    /// The three-way merge onto these files of what `theirs` changed since `base`, each file `theirs` changed as it holds it: each `.fair` file taken whole, and the ids table as the rows `theirs` added and removed since `base`'s brought onto this tree's, taken by the language over this design. The ties table stays as these files hold it, for the caller to move its rows. Or why the language takes none of its design text. `settled` holds files the caller gives in place of `theirs`'s, an ids table among them written over these files.
    ///
    /// # Errors
    /// When git fails, a design file is not UTF-8, or the language fails otherwise than refusing the text.
    pub fn replayed(
        &self,
        base: &Snapshot<'_>,
        theirs: &Snapshot<'_>,
        settled: &Settled,
    ) -> Result<Result<TreeEdit, UntakenWrite>, ProjectError> {
        todo!()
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
        todo!()
    }

    /// `diff`, files a writer wrote over `over`, as the language takes it onto these files: each `.fair` file whole as `diff` holds it and the ids table as the rows the writer added and removed over `over`'s reach this tree's, taken by the language over this design; and the files of `diff` that hold no design text. Or why the language takes none of its design text. The one way design text the language did not give reaches another tree.
    fn taken(
        &self,
        over: &Snapshot<'_>,
        diff: &Diff,
        tables: Tables,
    ) -> Result<Result<TreeEdit, UntakenWrite>, ProjectError> {
        todo!()
    }

    /// The files the language's change `change` of the design writes over these, each a blob that keeps its path's mode.
    fn designed(&self, change: &DesignChange) -> Result<Diff, ProjectError> {
        todo!()
    }

    /// The tree of these files with `edit` written over them.
    pub(crate) fn tree_with(&self, edit: &TreeEdit) -> Result<TreeId, ProjectError> {
        todo!()
    }

    /// These files with `edit` written over them: the one write of a tree; only git objects are written.
    ///
    /// # Errors
    /// When git fails.
    pub fn with(&self, edit: &TreeEdit) -> Result<Snapshot<'r>, ProjectError> {
        todo!()
    }

    /// These files with the ids table [`Design::minted`] writes, a key minted for each node no row keys and edited unnamed nodes keyed as `since` had them, every other file as it stands: the one write of minted rows into a tree. Where the checkout these were read through holds another ids table, it is written over it as [`Design::minted_over`] says, so the rows a formatter minted there keep their keys. None where the table keys every node already, or the design does not read.
    ///
    /// # Errors
    /// When git or a file of the checkout fails.
    pub fn minted(&self, since: Option<&Design>) -> Result<Option<Snapshot<'r>>, ProjectError> {
        todo!()
    }

    /// These files with the unified diff `patch` applied.
    ///
    /// # Errors
    /// When git fails, or the patch does not apply.
    pub fn patched(&self, patch: &Patch) -> Result<Snapshot<'r>, ProjectError> {
        todo!()
    }

    /// The patch text from these files to `to`.
    ///
    /// # Errors
    /// When git fails.
    pub fn patch_to(&self, to: &Snapshot<'_>) -> Result<crate::DiffText, ProjectError> {
        todo!()
    }

    /// The files `within` names that the checkout these were read through holds otherwise than these do, as git would store them.
    ///
    /// # Errors
    /// When git or a file read fails.
    pub fn edited_in_checkout(&self, within: &[PathRule]) -> Result<Vec<RepoPath>, ProjectError> {
        todo!()
    }
}

impl Settled {
    /// Settles `path` as `file`, none for a removal; or gives `path` back where it is the ties table, which settles only as a table.
    ///
    /// # Errors
    /// `path` is the ties table.
    pub fn file(&mut self, path: RepoPath, file: Option<TreeFile>) -> Result<(), RepoPath> {
        todo!()
    }

    /// Settles the ties table as `table`.
    pub(crate) fn ties(&mut self, table: TiesTable) {
        todo!()
    }
}

impl Unmerged {
    /// The files it names: those that conflict, or the design files the language does not take.
    #[must_use]
    pub fn paths(&self) -> Vec<RepoPath> {
        todo!()
    }
}

impl FollowedSpan {
    /// The files the span changed.
    #[must_use]
    pub fn diff(&self) -> &Diff {
        todo!()
    }

    /// Each file git finds renamed over the span.
    #[must_use]
    pub fn renames(&self) -> &[Rename] {
        todo!()
    }

    /// What the span did with the code the rows of its end's table name: each row whose code moved, with the row it becomes, and each whose code left with nothing to say for certain where it went.
    #[must_use]
    pub fn moves(&self) -> &Moves {
        todo!()
    }
}
