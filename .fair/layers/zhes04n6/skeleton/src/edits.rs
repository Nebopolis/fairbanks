//! The typed writes of a tree: a [`TreeEdit`], which [`Snapshot::with`]
//! alone writes, and a [`WorkerEdit`], what a worker's files are read as.
//! A plain file goes in by its blob and its [`PlainPath`], which only
//! [`RepoPath::kind`] makes, a design file only as the language's change,
//! and the ties table and the settings only as a [`Stored`] value of their
//! own form, which only this crate makes, so no tree takes design text,
//! a table or the settings as bytes.

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use fair_base::{BlobId, DesignFile, PlainPath, RepoPath};
use fair_lang::DesignChange;
use fair_ties::TiesTable;

use crate::TreeFile;
use crate::settings::SettingsFile;

/// A value of the form `F` stored as a blob by this crate, from the value itself or from a read of it that refused nothing: what a tree takes the ties table and the settings as.
pub struct Stored<F> {
    blob: BlobId,
    form: PhantomData<fn() -> F>,
}

impl<F> Stored<F> {
    /// The blob that holds `F`, which only this crate names as one.
    pub(crate) fn held(blob: BlobId) -> Stored<F> {
        todo!()
    }

    /// Its blob.
    #[must_use]
    pub fn blob(&self) -> &BlobId {
        todo!()
    }
}

impl<F> Clone for Stored<F> {
    fn clone(&self) -> Stored<F> {
        todo!()
    }
}

impl<F> PartialEq for Stored<F> {
    fn eq(&self, other: &Stored<F>) -> bool {
        todo!()
    }
}

impl<F> Eq for Stored<F> {}

impl<F> fmt::Debug for Stored<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// A write of a tree, typed by what each file is: plain files by their blobs, the language's change of the design, and the ties table and the settings as stored values. [`Snapshot::with`] is the one write of a tree from one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeEdit {
    plain: BTreeMap<PlainPath, Option<TreeFile>>,
    design: DesignChange,
    ties: Option<Stored<TiesTable>>,
    settings: Option<Stored<SettingsFile>>,
}

impl TreeEdit {
    /// No write.
    #[must_use]
    pub fn new() -> TreeEdit {
        todo!()
    }

    /// It with the plain file `path` written as `file`, a blob that already holds it, or removed.
    pub fn moved(&mut self, path: PlainPath, file: Option<TreeFile>) {
        todo!()
    }

    /// It with the language's change `change` of the design written, in place of any it held.
    pub fn design(&mut self, change: DesignChange) {
        todo!()
    }

    /// It with the ties table `table`.
    pub fn ties(&mut self, table: Stored<TiesTable>) {
        todo!()
    }

    /// The settings it writes, which a person's edit alone gives.
    pub(crate) fn settings(&mut self, settings: Stored<SettingsFile>) {
        todo!()
    }

    /// The plain files it writes, each with its blob, or none for a file it removes.
    #[must_use]
    pub fn plain(&self) -> &BTreeMap<PlainPath, Option<TreeFile>> {
        todo!()
    }

    /// The language's change of the design it writes.
    #[must_use]
    pub(crate) fn change(&self) -> &DesignChange {
        todo!()
    }

    /// Its plain files and its change of the design, read from a worker's files, which hold no table.
    pub(crate) fn into_worker(self) -> WorkerEdit {
        todo!()
    }

    /// Each path it writes, with the blob of its file or none for a removal; the design's text is written as `designed` gives each file.
    pub(crate) fn files(
        &self,
        designed: impl IntoIterator<Item = (RepoPath, Option<TreeFile>)>,
        table_mode: impl Fn(&RepoPath) -> crate::FileMode,
    ) -> crate::Diff {
        todo!()
    }
}

/// What a worker's files are read as: plain files by their blobs and the language's change of the design, and no ties table or settings, which a worker never writes. Only [`Snapshot::from_worker`] makes one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerEdit {
    plain: BTreeMap<PlainPath, Option<TreeFile>>,
    design: DesignChange,
}

impl WorkerEdit {
    /// The plain files `plain` and the change `design`.
    pub(crate) fn of(
        plain: BTreeMap<PlainPath, Option<TreeFile>>,
        design: DesignChange,
    ) -> WorkerEdit {
        todo!()
    }
}

/// A worker's edit writes no table.
impl From<WorkerEdit> for TreeEdit {
    fn from(edit: WorkerEdit) -> TreeEdit {
        todo!()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, fair_base::Is)]
#[is(on = UntakenWrite)]
pub(crate) enum Untaking {
    /// The language takes none of its design text.
    #[is(built = "pub(crate)")]
    Design(fair_lang::Untaken),
    /// A worker wrote the ties table or the settings, which only a change of rows or a person writes.
    #[is(built = "pub(crate)")]
    Table(RepoPath),
}

/// Why a write's files are not taken onto a tree. A reader tells a writer why through its words.
#[derive(Clone, Debug)]
pub struct UntakenWrite(pub(crate) Untaking);

/// Why the write is not taken, citing each repository path and key it names: the language's own words where it takes none of the design text, and this crate's where a worker wrote the ties table or the settings.
impl fair_base::OwnWords for UntakenWrite {
    type Ref = fair_base::Cited;

    fn words(&self) -> fair_base::CrateWords {
        todo!()
    }
}

impl UntakenWrite {
    /// The refusal words for a write that was not taken, adding a hint to use the design tool when `design_tool` is set and the language refused design text.
    #[must_use]
    pub fn refusal_words(&self, design_tool: bool) -> Vec<fair_base::CrateWords> {
        todo!()
    }

    /// The repository paths it names.
    #[must_use]
    pub fn paths(&self) -> Vec<RepoPath> {
        todo!()
    }
}
