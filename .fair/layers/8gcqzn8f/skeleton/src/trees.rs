//! The engine's one writer of trees. Every tree the engine builds for a change goes through it, so a path under the shared folder is written only by the stage whose kept folder holds it, or as the engine's own record and rows, and a `.fair` file or the ids table only as the language's change of the design, but for the ids rows fmt mints, which the project writes by [`Snapshot::minted`]; nothing else in the crate calls [`Snapshot::with`], which the workspace's lints refuse elsewhere. The project's ties table is no file any writer writes: the engine opens each change of rows a layer writes into here, over the project of the tree it applies the change to, as an [`Opened`], which writes its table whole onto that tree and meets nothing; an edit of the table reaches any other table as a [`TiesEdited`], which names the table it was made over, through [`tied`], by the project's one rule of a table two sides changed ([`Snapshot::ties_merged`]), as a [`Tied`], which each caller writes only by naming the [`MergeSide`] whose rows stand where the two meet, or else refuses, as each refuses a table that still holds conflict markers. A merge of two trees writes the table that rule gave it. Each table is read through the repository, which shares a table by its blob. This module alone names the table's path, so the check of a moved tip covers the table's rows as it covers files.

use std::collections::BTreeMap;

use fair_base::{
    BlobId, DesignFile, KeptFolder, NodeKey, ObjectId, PlainPath, RepoPath, ShortHash,
};
use fair_layer::Writes;
use fair_layer::engine::Stage;
use fair_project::{
    Diff, PathRule, ProjectAt, ProjectError, Repository, Settled, SharedDir, Snapshot, TreeEdit,
    UntakenWrite,
};
use fair_propagate::Layers;
use fair_ties::{MergeSide, TiesEdit, TiesEditing, TiesMeeting, TiesMerged, TiesTable, Unresolved};
use serde::{Deserialize, Serialize};

use crate::CarryError;
use crate::error::Carried;

/// An edit of the ties table between two trees, by the table's blob in each; none where no table was: a person's edit from the edit's start to its head, the rows the edit under way moved that a change carries, from the edit's start to the change's input, a change of rows the engine opened over a tree, or an after-land change the engine holds back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TiesEdited {
    was: Option<BlobId>,
    now: Option<BlobId>,
}

impl TiesEdited {
    /// The blobs it names, which the state keeps from gc.
    pub(crate) fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }

    /// The edit of the table from `before` to `after`.
    pub(crate) fn between(
        before: &Snapshot<'_>,
        after: &Snapshot<'_>,
    ) -> Result<TiesEdited, CarryError> {
        todo!()
    }

    /// It with `more`, an edit made since, merged onto the table it leaves, `more`'s rows standing where the two meet, its table before kept: a held change grown by a land that holds more. Refused where a table holds conflict markers.
    pub(crate) fn grown(
        &self,
        repository: &Repository,
        more: &TiesEdited,
    ) -> Result<TiesEdited, CarryError> {
        todo!()
    }

    /// The rows the edit wrote and removed.
    pub(crate) fn read(&self, repository: &Repository) -> Result<TiesEdit, CarryError> {
        todo!()
    }
}

/// An edit of the ties table brought onto a tree by [`tied`], which a caller takes only by saying whose rows stand where the two meet, or refuses.
#[must_use = "an edit brought onto a tree is written or refused, never dropped"]
pub(crate) enum Tied<'r> {
    /// The tree with the edit's rows.
    Rows(Snapshot<'r>),
    /// The edit and the tree's table changed one link otherwise.
    Met(Box<Met<'r>>),
}

/// Where an edit brought onto a tree meets the tree's table: the tree as it is and the meeting, which only [`Met::standing`] writes.
pub(crate) struct Met<'r> {
    tree: Snapshot<'r>,
    meeting: TiesMeeting,
}

impl<'r> Tied<'r> {
    /// The tree with the edit's rows, `stands`'s where the two meet: the tree's table is ours, the edit's theirs.
    pub(crate) fn standing(self, stands: MergeSide) -> Result<Snapshot<'r>, CarryError> {
        todo!()
    }
}

impl<'r> Met<'r> {
    /// The edit's rows of the links where the two meet.
    pub(crate) fn rows(&self) -> &TiesEdit {
        todo!()
    }

    /// The tree with the edit's rows, `stands`'s where the two meet: the tree's table is ours, the edit's theirs.
    fn standing(self, stands: MergeSide) -> Result<Snapshot<'r>, CarryError> {
        todo!()
    }
}

/// A change of rows the engine opened over a tree by [`open`]: that tree, and its table with the change, none where no row changes. It reaches that tree's table whole, which it cannot meet, and any other table only as the edit [`Opened::edit`] gives, through [`tied`].
pub(crate) struct Opened<'b, 'r> {
    base: &'b Snapshot<'r>,
    now: Option<TiesTable>,
}

impl<'r> Opened<'_, 'r> {
    /// It writes and removes no row.
    pub(crate) fn is_empty(&self) -> bool {
        todo!()
    }

    /// The tree it was opened over with `writes` written over it, each by its writer, which may not write the table, then its table with the change: the one write of a change of rows, onto the table it was made over.
    pub(crate) fn written<'w>(
        self,
        writes: impl IntoIterator<Item = (WrittenBy<'w>, &'w Writes)>,
    ) -> Result<Snapshot<'r>, CarryError> {
        todo!()
    }

    /// The change as an edit of the table it was opened over, which a held change keeps and [`tied`] brings onto another table.
    pub(crate) fn edit(&self, repository: &Repository) -> Result<TiesEdited, CarryError> {
        todo!()
    }
}

/// The ties table's path, which no writer writes as a file.
fn ties_path() -> RepoPath {
    todo!()
}

/// Who writes a tree's plain files, which decides what it may write in the folders the host keeps ([`KeptFolder`]). A design file is no plain file, so no writer writes one but as the language's change or the table's stored value, which a [`TreeEdit`] holds apart.
#[derive(Clone, Copy)]
pub(crate) enum WrittenBy<'a> {
    /// A stage of a deliverable: under the shared folder, only its own part of its kind's kept folder; nothing under the design folder.
    Stage(&'a Stage),
    /// The engine's record and rows, and nothing else under the shared folder or the design folder.
    Engine,
    /// A kind's derived files, a pass's files or a keep's restored outputs: nothing under the shared folder or the design folder.
    Taken,
    /// A tree this writer already built or git merged, moved onto a tip that moved under it: anything but the design's text.
    Moved,
    /// A person's commits reversed: anything outside the shared folder.
    Person,
}

impl WrittenBy<'_> {
    /// Whether this writer may write the plain file `path`: under the design folder only a person's reversed edit or a moved tree.
    fn may(&self, path: &PlainPath) -> bool {
        todo!()
    }
}

/// `onto` with `diff`, files a worker wrote over it, written over it as [`Snapshot::from_worker`] reads them: its design text as the language's change, and its plain files by `by`; why it takes none of it where the language takes none or the worker wrote a table.
pub(crate) fn brought<'r>(
    onto: &Snapshot<'r>,
    by: WrittenBy<'_>,
    diff: &Diff,
) -> Result<Result<Snapshot<'r>, UntakenWrite>, CarryError> {
    todo!()
}

/// `onto` with what `from` to `to` changed replayed over it by [`Snapshot::replayed`], each file `to` changed as it holds it but those `settled` holds, written by `by`, its design text as the language takes it; its ties table as `onto` has it. Or why the language takes none of its design text.
pub(crate) fn replayed_files<'r>(
    onto: &Snapshot<'r>,
    by: WrittenBy<'_>,
    (from, to): (&Snapshot<'_>, &Snapshot<'_>),
    settled: &Settled,
) -> Result<Result<Snapshot<'r>, UntakenWrite>, CarryError> {
    todo!()
}

/// The files `to` changed from `from`, the ties table left out: its rows move as a change of them.
pub(crate) fn since(to: &Snapshot<'_>, from: &Snapshot<'_>) -> Result<Diff, CarryError> {
    todo!()
}

/// The rows `to` wrote and removed of the ties table `from` holds.
pub(crate) fn rows_since(to: &Snapshot<'_>, from: &Snapshot<'_>) -> Result<TiesEdit, CarryError> {
    todo!()
}

/// The blob of the ties table `tree` holds.
pub(crate) fn rows_blob(tree: &Snapshot<'_>) -> Result<Option<fair_base::BlobId>, CarryError> {
    todo!()
}

/// Whether the checkout `tip` was read through holds a person's edit of the ties table.
pub(crate) fn rows_edited(tip: &Snapshot<'_>) -> Result<bool, CarryError> {
    todo!()
}

/// `base` with `edit` written over it, its plain files by `by`; the paths in the folders the host keeps that `by` may not write are refused.
pub(crate) fn written<'r>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    edit: &TreeEdit,
) -> Result<Snapshot<'r>, CarryError> {
    todo!()
}

/// `base` with the plain files of `diff`, blobs a tree already holds, written over it by `by`; a design file among them is refused.
pub(crate) fn moved<'r>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    diff: &Diff,
) -> Result<Snapshot<'r>, CarryError> {
    todo!()
}

/// Projects files under `skel_dir` (the deliverable's kept skeleton) onto `crate_dir`
/// in an in-memory git tree for `check`, removing any crate file whose skeleton copy was deleted
/// relative to `input`, without mutating the worker's checkout.
pub(crate) fn project_skeleton_for_check<'r>(
    standing: &Snapshot<'r>,
    input: &Snapshot<'_>,
    skel_dir: &fair_base::RepoDir,
    crate_dir: &fair_base::RepoDir,
) -> Result<Option<Snapshot<'r>>, CarryError> {
    todo!()
}

/// `tree` with `rows`, an edit made over another tree's table, brought onto its ties table by [`Snapshot::ties_merged`], the tree's table as ours and the edit's as theirs; or [`Unresolved`] where a table the merge takes still holds conflict markers, which leaves no tree to write. The one way an edit of the table reaches a table other than its own.
pub(crate) fn tied<'r>(
    tree: Snapshot<'r>,
    rows: &TiesEdited,
) -> Result<Result<Tied<'r>, Unresolved>, CarryError> {
    todo!()
}

/// `tree` with `table` as its ties table. The one write of the table a change of rows brings.
fn table_written<'r>(tree: &Snapshot<'r>, table: &TiesTable) -> Result<Snapshot<'r>, CarryError> {
    todo!()
}

/// What `write`, a layer's position or the engine, gives when handed `base`'s project view and the change of rows opened over `base`'s project, with that change as [`Opened`] over `base`: the engine's one opener of a change of rows. Refused where `base`'s table still holds conflict markers.
fn open_at<'b, 'r, T>(
    base: &'b Snapshot<'r>,
    write: impl FnOnce(&ProjectAt<'_>, &mut TiesEditing<'_>) -> Result<T, CarryError>,
) -> Result<(T, Opened<'b, 'r>), CarryError> {
    todo!()
}

/// What `write`, a layer's position or the engine, gives when handed the change of rows the engine opens over `base`'s project, with that change as [`Opened`] over `base`: the engine's one opener of a change of rows. A layer writes into it only through the contract's [`fair_layer::TiesOf`], which refuses a row of a role its layer neither writes nor judges. Refused where `base`'s table still holds conflict markers.
pub(crate) fn open<'b, 'r, T>(
    base: &'b Snapshot<'r>,
    write: impl FnOnce(&mut TiesEditing<'_>) -> Result<T, CarryError>,
) -> Result<(T, Opened<'b, 'r>), CarryError> {
    todo!()
}

/// `base` with its rows stamped by the one rule of a stamp ([`fair_ties::TiesEditing::restamp`]), `agreed` giving the fold at which a person agreed each node's code carries it as it stands, and `was` the fingerprint each node had that an edit left saying what it said; none where no stamp changes.
pub(crate) fn stamped<'r>(
    base: &Snapshot<'r>,
    agreed: &BTreeMap<NodeKey, ShortHash>,
    was: &BTreeMap<NodeKey, ShortHash>,
) -> Result<Option<Snapshot<'r>>, CarryError> {
    todo!()
}

/// `base` with what `write`, handed `base`'s project view and the change of rows opened over `base`'s project, wrote over it: the files it gives, and its rows applied to `base`'s table; and what else it gives.
pub(crate) fn wrote_at<'r, T>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    write: impl FnOnce(&ProjectAt<'_>, &mut TiesEditing<'_>) -> Result<(Writes, T), CarryError>,
) -> Result<(Snapshot<'r>, T), CarryError> {
    todo!()
}

/// `base` with what `write`, a position written by `by` and handed the change of rows opened over `base`'s project, wrote over it: the files it gives, and its rows applied to `base`'s table; and what else it gives.
pub(crate) fn wrote<'r, T>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    write: impl FnOnce(&mut TiesEditing<'_>) -> Result<(Writes, T), CarryError>,
) -> Result<(Snapshot<'r>, T), CarryError> {
    todo!()
}

/// `onto` with what `from` to `to` changed replayed over it by [`replayed_files`], and the rows `to` wrote and removed of `from`'s ties table brought onto `onto`'s by [`tied`]; refused where a table it takes still holds conflict markers.
pub(crate) fn replayed<'r>(
    onto: &Snapshot<'r>,
    by: WrittenBy<'_>,
    from: &Snapshot<'_>,
    to: &Snapshot<'_>,
) -> Result<Result<Tied<'r>, UntakenWrite>, CarryError> {
    todo!()
}

/// A file a read of the ties table names does not read.
pub(crate) fn unreadable(error: fair_base::Unreadable) -> CarryError {
    todo!()
}

/// `onto` with `commits`, a person's, reversed over it, read through `onto_commit`: each file the reverse changes, but under the shared folder, whose record and rows stay as `onto` has them, its design text as the language takes it over `onto`'s design, and the ties table the reverse's merges gave; or why it does not reverse, the design files the language does not take and the table where the reverse meets a later change among the conflicts.
pub(crate) fn reversed<'r>(
    repository: &'r Repository,
    commits: &[fair_project::OnLine],
    (onto, onto_commit): (&Snapshot<'r>, &fair_project::ViewCommit),
) -> Result<Result<Snapshot<'r>, crate::Unbuilt>, CarryError> {
    todo!()
}

/// `onto` with the land that moved `base` to `landed` undone by [`Snapshot::merged`] from `landed` to `base`, through this writer, as the land it undoes was written: its files and kept folders by git's merge, its design text as the language takes it, and its ties table by the one rule; or the paths that conflict, the design files the language does not take and the table where the undo meets a later change among them.
pub(crate) fn undone<'r>(
    (landed, base): (&Snapshot<'_>, &Snapshot<'_>),
    onto: &Snapshot<'r>,
) -> Result<Result<Snapshot<'r>, Vec<RepoPath>>, CarryError> {
    todo!()
}

/// `base` with each kind's files that follow from the design written over each of its deliverables, or `None` when no target derives files or no derived file differs from `base`.
pub(crate) fn derived<'r>(
    layers: &Layers,
    base: &Snapshot<'r>,
) -> Result<Option<Snapshot<'r>>, CarryError> {
    todo!()
}

/// `base` with each kind's derived files updated only when `changed` touched the design folder or a derived file name; skips deriving every deliverable otherwise.
pub(crate) fn derived_over<'r, 'p>(
    layers: &Layers,
    base: Snapshot<'r>,
    changed: impl IntoIterator<Item = &'p RepoPath>,
) -> Result<Snapshot<'r>, CarryError> {
    todo!()
}

/// `base` with the files `writes` written over it by `by`, each made a blob that keeps the mode of the file it writes over.
pub(crate) fn files<'r>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    writes: &Writes,
) -> Result<Snapshot<'r>, CarryError> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_base::{DesignPath, FolderPath, Name, RepoDir, TextFile};
    use fair_form::Format as _;
    use fair_lang::{
        CodeFolder, Covering, Declarations, DeliverableOf, Design, DesignText, Extension,
        HeadedFile, KindDecl, KindName, Kinds, LayerName, PlainFolder, Std,
    };
    use fair_layer::{
        AnyKind, BriefText, Direction, Layer, LayerError, LayerFacts, Over, Steps, Target,
        TargetKind, TaskOver, Units,
    };

    static CODE: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "code"),
        about: "a code folder",
        fields: &[],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    static PAGE: KindDecl<HeadedFile, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "page"),
        about: "a markdown page",
        fields: &[],
        scope: Covering,
        form: HeadedFile {
            extensions: &[fair_base::fixed!(Extension, "md")],
        },
        codes: &[],
    };

    static SUITE: KindDecl<PlainFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "suite"),
        about: "a plain folder",
        fields: &[],
        scope: Covering,
        form: PlainFolder,
        codes: &[],
    };

    struct DummyLayer(LayerFacts);

    impl Layer for DummyLayer {
        type Shape = ();
        type Form = PlainFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            _: &Over<'_>,
            _: DeliverableOf<'_, PlainFolder, Covering>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn units(&self, _: &Over<'_>, (): &(), _: &mut Units) {
            todo!()
        }

        fn steps(&self, _: Direction) -> Steps<'_, ()> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, ()>) -> Result<BriefText, LayerError> {
            todo!()
        }
    }

    struct DummyTarget;

    impl Target for DummyTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    /// Whether checking a one-deliverable design with `decl` raises `deliver.path`.
    fn check_flags(std: &Std, decl: &str) -> bool {
        todo!()
    }

    /// A plain file path inside the deliverable path `written` (resolved from the design folder).
    fn sample_file(design_dir: &RepoDir, written: &str, is_file: bool) -> PlainPath {
        todo!()
    }

    /// Outside a stage's own kept part and outside an ephemeral plain folder
    /// strictly inside the shared folder, the design check flags `deliver.path` on
    /// exactly the deliverable paths whose plain output file
    /// [`WrittenBy::Stage`] refuses to write. They differ in two places: an
    /// ephemeral plain folder strictly inside the shared folder checks clean while the
    /// writer refuses committing files there (no stage writes it into git),
    /// and a deliverable inside a stage's own kept part (`.fair/NAME/KEY/LAYER/`)
    /// is flagged by the check while `WrittenBy::Stage` allows that stage to
    /// write its kept state there.
    #[test]
    fn the_design_check_and_stage_writer_agree_outside_the_two_kept_exceptions() {
        todo!()
    }
}
