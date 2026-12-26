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
        for blob in self.was.iter().chain(&self.now) {
            each(blob.object());
        }
    }

    /// The edit of the table from `before` to `after`.
    pub(crate) fn between(
        before: &Snapshot<'_>,
        after: &Snapshot<'_>,
    ) -> Result<TiesEdited, CarryError> {
        Ok(TiesEdited {
            was: rows_blob(before)?,
            now: rows_blob(after)?,
        })
    }

    /// It with `more`, an edit made since, merged onto the table it leaves, `more`'s rows standing where the two meet, its table before kept: a held change grown by a land that holds more. Refused where a table holds conflict markers.
    pub(crate) fn grown(
        &self,
        repository: &Repository,
        more: &TiesEdited,
    ) -> Result<TiesEdited, CarryError> {
        let table = |blob: &Option<BlobId>| repository.ties_of(blob.as_ref());
        let (now, was, later) = (table(&self.now)?, table(&more.was)?, table(&more.now)?);
        let table = now.merged(&was, &later).standing(MergeSide::Theirs);
        Ok(match table {
            Some(table) => TiesEdited {
                was: self.was.clone(),
                now: Some(repository.store(&table)?.blob().clone()),
            },
            None => self.clone(),
        })
    }

    /// The rows the edit wrote and removed.
    pub(crate) fn read(&self, repository: &Repository) -> Result<TiesEdit, CarryError> {
        Ok(TiesEdit::between(
            &*repository.ties_of(self.was.as_ref())?,
            &*repository.ties_of(self.now.as_ref())?,
        ))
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
        match self {
            Tied::Rows(tree) => Ok(tree),
            Tied::Met(met) => met.standing(stands),
        }
    }
}

impl<'r> Met<'r> {
    /// The edit's rows of the links where the two meet.
    pub(crate) fn rows(&self) -> &TiesEdit {
        self.meeting.rows()
    }

    /// The tree with the edit's rows, `stands`'s where the two meet: the tree's table is ours, the edit's theirs.
    fn standing(self, stands: MergeSide) -> Result<Snapshot<'r>, CarryError> {
        table_written(&self.tree, &self.meeting.standing(stands))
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
        self.now.is_none()
    }

    /// The tree it was opened over with `writes` written over it, each by its writer, which may not write the table, then its table with the change: the one write of a change of rows, onto the table it was made over.
    pub(crate) fn written<'w>(
        self,
        writes: impl IntoIterator<Item = (WrittenBy<'w>, &'w Writes)>,
    ) -> Result<Snapshot<'r>, CarryError> {
        let mut tree: Option<Snapshot<'r>> = None;
        for (by, writes) in writes {
            tree = Some(files(tree.as_ref().unwrap_or(self.base), by, writes)?);
        }
        let tree = match tree {
            Some(tree) => tree,
            None => files(self.base, WrittenBy::Taken, &Writes::new())?,
        };
        match &self.now {
            Some(table) => table_written(&tree, table),
            None => Ok(tree),
        }
    }

    /// The change as an edit of the table it was opened over, which a held change keeps and [`tied`] brings onto another table.
    pub(crate) fn edit(&self, repository: &Repository) -> Result<TiesEdited, CarryError> {
        let was = rows_blob(self.base)?;
        let now = match &self.now {
            Some(table) => Some(repository.store(table)?.blob().clone()),
            None => was.clone(),
        };
        Ok(TiesEdited { was, now })
    }
}

/// The ties table's path, which no writer writes as a file.
fn ties_path() -> RepoPath {
    RepoPath::from(&DesignFile::Ties)
}

/// Who writes a tree's plain files, which decides what it may write in the folders the host keeps ([`KeptFolder`]). A design file is no plain file, so no writer writes one but as the language's change or the table's stored value, which a [`TreeEdit`] holds apart.
#[derive(Clone, Copy)]
pub(crate) enum WrittenBy<'a> {
    /// A stage of a deliverable: under the shared folder, only its own part of its kind's kept folder; nothing under the design folder.
    Stage(&'a Stage),
    /// The engine's record and rows, and the confirmations of what its workers compared: nothing else under the shared folder or the design folder.
    Engine,
    /// A kind's derived files, a pass's files or a keep's restored outputs: nothing under the shared folder or the design folder.
    Taken,
    /// A tree this writer already built or git merged, moved onto a tip that moved under it: anything but the design's text.
    Moved,
    /// A person's commits reversed: anything outside the shared folder.
    Person,
}

impl WrittenBy<'_> {
    /// Whether this writer may write the plain file `path`: under the design folder only a person's reversed edit, a moved tree or the engine's confirmations.
    fn may(&self, path: &PlainPath) -> bool {
        let path = path.path();
        match (self, KeptFolder::of(path)) {
            (WrittenBy::Moved, _) | (_, None) => true,
            (WrittenBy::Person, Some(kept)) => kept == KeptFolder::Design,
            (WrittenBy::Engine, Some(KeptFolder::Design)) => {
                *path == fair_project::confirmed_path()
            }
            (_, Some(KeptFolder::Design)) | (WrittenBy::Taken, Some(KeptFolder::Shared)) => false,
            (WrittenBy::Stage(stage), Some(KeptFolder::Shared)) => {
                stage.kept().holds(path).is_some()
            }
            (WrittenBy::Engine, Some(KeptFolder::Shared)) => {
                fair_propagate::engine_files().contains(path)
            }
        }
    }
}

/// `onto` with `diff`, files a worker wrote over it, written over it as [`Snapshot::from_worker`] reads them: its design text as the language's change, and its plain files by `by`; why it takes none of it where the language takes none or the worker wrote a table.
pub(crate) fn brought<'r>(
    onto: &Snapshot<'r>,
    by: WrittenBy<'_>,
    diff: &Diff,
) -> Result<Result<Snapshot<'r>, UntakenWrite>, CarryError> {
    Ok(match onto.from_worker(diff)? {
        Ok(edit) => Ok(written(onto, by, &TreeEdit::from(edit))?),
        Err(why) => Err(why),
    })
}

/// `onto` with what `from` to `to` changed replayed over it by [`Snapshot::replayed`], each file `to` changed as it holds it but those `settled` holds, written by `by`, its design text as the language takes it; its ties table as `onto` has it. Or why the language takes none of its design text.
pub(crate) fn replayed_files<'r>(
    onto: &Snapshot<'r>,
    by: WrittenBy<'_>,
    (from, to): (&Snapshot<'_>, &Snapshot<'_>),
    settled: &Settled,
) -> Result<Result<Snapshot<'r>, UntakenWrite>, CarryError> {
    Ok(match onto.replayed(from, to, settled)? {
        Ok(edit) => Ok(written(onto, by, &edit)?),
        Err(why) => Err(why),
    })
}

/// The files `to` changed from `from`, the ties table left out: its rows move as a change of them.
pub(crate) fn since(to: &Snapshot<'_>, from: &Snapshot<'_>) -> Result<Diff, CarryError> {
    let mut diff = to.since(from)?;
    diff.remove(&ties_path());
    Ok(diff)
}

/// The rows `to` wrote and removed of the ties table `from` holds.
pub(crate) fn rows_since(to: &Snapshot<'_>, from: &Snapshot<'_>) -> Result<TiesEdit, CarryError> {
    let path = ties_path();
    if to.blob(&path)? == from.blob(&path)? {
        return Ok(TiesEdit::new());
    }
    Ok(TiesEdit::between(from.ties()?, to.ties()?))
}

/// The blob of the ties table `tree` holds.
pub(crate) fn rows_blob(tree: &Snapshot<'_>) -> Result<Option<fair_base::BlobId>, CarryError> {
    Ok(tree.blob(&ties_path())?)
}

/// Whether the checkout `tip` was read through holds a person's edit of the ties table.
pub(crate) fn rows_edited(tip: &Snapshot<'_>) -> Result<bool, CarryError> {
    Ok(!tip
        .edited_in_checkout(&[PathRule::file(ties_path())])?
        .is_empty())
}

/// `base` with `edit` written over it, its plain files by `by`; the paths in the folders the host keeps that `by` may not write are refused.
pub(crate) fn written<'r>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    edit: &TreeEdit,
) -> Result<Snapshot<'r>, CarryError> {
    let refused: Vec<RepoPath> = (edit.plain().keys())
        .filter(|path| !by.may(path))
        .map(|path| path.path().clone())
        .collect();
    if !refused.is_empty() {
        return Err(CarryError(Carried::Kept(refused)));
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the engine's one writer of trees, which checks the shared folder first"
    )]
    let tree = base.with(edit)?;
    Ok(tree)
}

/// `base` with the plain files of `diff`, blobs a tree already holds, written over it by `by`; a design file among them is refused.
pub(crate) fn moved<'r>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    diff: &Diff,
) -> Result<Snapshot<'r>, CarryError> {
    let mut edit = TreeEdit::new();
    let mut refused = Vec::new();
    for (path, file) in diff {
        match PlainPath::try_from(path.clone()) {
            Ok(plain) => edit.moved(plain, file.clone()),
            Err(_) => refused.push(path.clone()),
        }
    }
    if !refused.is_empty() {
        return Err(CarryError(Carried::Kept(refused)));
    }
    written(base, by, &edit)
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
    use fair_base::Files as _;
    let mut diff = Diff::new();
    let mut current_rels = std::collections::BTreeSet::new();
    for path in standing.paths(skel_dir).map_err(unreadable)? {
        let Some(rel) = skel_dir.holds(&path) else {
            continue;
        };
        current_rels.insert(rel.clone());
        let target = crate_dir.join(&rel);
        if KeptFolder::of(&target).is_some() || PlainPath::try_from(target.clone()).is_err() {
            continue;
        }
        if let Some(file) = standing.file(&path)? {
            diff.insert(target, Some(file));
        }
    }
    for path in input.paths(skel_dir).map_err(unreadable)? {
        let Some(rel) = skel_dir.holds(&path) else {
            continue;
        };
        if current_rels.contains(&rel) {
            continue;
        }
        let target = crate_dir.join(&rel);
        if KeptFolder::of(&target).is_some() || PlainPath::try_from(target.clone()).is_err() {
            continue;
        }
        diff.insert(target, None);
    }
    if diff.is_empty() {
        return Ok(None);
    }
    Ok(Some(moved(standing, WrittenBy::Taken, &diff)?))
}

/// `tree` with `rows`, an edit made over another tree's table, brought onto its ties table by [`Snapshot::ties_merged`], the tree's table as ours and the edit's as theirs; or [`Unresolved`] where a table the merge takes still holds conflict markers, which leaves no tree to write. The one way an edit of the table reaches a table other than its own.
pub(crate) fn tied<'r>(
    tree: Snapshot<'r>,
    rows: &TiesEdited,
) -> Result<Result<Tied<'r>, Unresolved>, CarryError> {
    let merged = match tree.ties_merged(rows.was.as_ref(), rows.now.as_ref())? {
        Ok(merged) => merged,
        Err(why) => return Ok(Err(why)),
    };
    let tied = match merged {
        TiesMerged::Same => Tied::Rows(tree),
        TiesMerged::Rows(table) => Tied::Rows(table_written(&tree, &table)?),
        TiesMerged::Met(meeting) => Tied::Met(Box::new(Met { tree, meeting })),
    };
    Ok(Ok(tied))
}

/// `tree` with `table` as its ties table. The one write of the table a change of rows brings.
fn table_written<'r>(tree: &Snapshot<'r>, table: &TiesTable) -> Result<Snapshot<'r>, CarryError> {
    let mut edit = TreeEdit::new();
    edit.ties(tree.store(table)?);
    #[expect(
        clippy::disallowed_methods,
        reason = "the engine's one writer of trees, which writes the table a change of rows brings"
    )]
    let tree = tree.with(&edit)?;
    Ok(tree)
}

/// What `write`, a layer's position or the engine, gives when handed `base`'s project view and the change of rows opened over `base`'s project, with that change as [`Opened`] over `base`: the engine's one opener of a change of rows. Refused where `base`'s table still holds conflict markers.
fn open_at<'b, 'r, T>(
    base: &'b Snapshot<'r>,
    write: impl FnOnce(&ProjectAt<'_>, &mut TiesEditing<'_>) -> Result<T, CarryError>,
) -> Result<(T, Opened<'b, 'r>), CarryError> {
    let at = base.at()?;
    let mut rows = at.editing();
    let made = write(&at, &mut rows)?;
    let now = rows.table();
    Ok((made, Opened { base, now }))
}

/// What `write`, a layer's position or the engine, gives when handed the change of rows the engine opens over `base`'s project, with that change as [`Opened`] over `base`: the engine's one opener of a change of rows. A layer writes into it only through the contract's [`fair_layer::TiesOf`], which refuses a row of a role its layer neither writes nor judges. Refused where `base`'s table still holds conflict markers.
pub(crate) fn open<'b, 'r, T>(
    base: &'b Snapshot<'r>,
    write: impl FnOnce(&mut TiesEditing<'_>) -> Result<T, CarryError>,
) -> Result<(T, Opened<'b, 'r>), CarryError> {
    open_at(base, |_, rows| write(rows))
}

/// `base` with `rows` gone from its ties table.
pub(crate) fn unrowed<'r>(
    base: Snapshot<'r>,
    rows: &[fair_ties::Tie],
) -> Result<Snapshot<'r>, CarryError> {
    if rows.is_empty() {
        return Ok(base);
    }
    let ((), opened) = open(&base, |table| {
        for row in rows {
            table.untie(row);
        }
        Ok(())
    })?;
    opened.written(std::iter::empty::<(WrittenBy<'_>, &Writes)>())
}

/// `tree`, made from one whose table was `before`, with each stamp moved along that was current then, by [`fair_ties::TiesEditing::restamp_same`]: a node stays current where a part of it got its tie since.
pub(crate) fn kept_current<'r>(
    tree: Snapshot<'r>,
    before: &TiesTable,
) -> Result<Snapshot<'r>, CarryError> {
    let written = {
        let (moved, rows) = open(
            &tree,
            |rows| Ok(rows.restamp_same(&BTreeMap::new(), before)),
        )?;
        moved
            .then(|| rows.written(std::iter::empty::<(WrittenBy<'_>, &Writes)>()))
            .transpose()?
    };
    Ok(written.unwrap_or(tree))
}

/// `base` with its rows stamped by the one rule of a stamp ([`fair_ties::TiesEditing::restamp`]), `agreed` giving the fold at which a person agreed each node's code carries it as it stands, `was` the fingerprint each node had that an edit left saying what it said, and `before` the table of the tree it was made from, so a node stays current where a part of it got its tie since; none where no stamp changes.
pub(crate) fn stamped<'r>(
    base: &Snapshot<'r>,
    agreed: &BTreeMap<NodeKey, ShortHash>,
    was: &BTreeMap<NodeKey, ShortHash>,
    before: &TiesTable,
) -> Result<Option<Snapshot<'r>>, CarryError> {
    let (changed, rows) = open(base, |rows| {
        let moved = rows.restamp_same(was, before);
        Ok(rows.restamp(agreed).map_err(unreadable)? || moved)
    })?;
    Ok(if changed {
        Some(rows.written(std::iter::empty::<(WrittenBy<'_>, &Writes)>())?)
    } else {
        None
    })
}

/// `base` with what `write`, handed `base`'s project view and the change of rows opened over `base`'s project, wrote over it: the files it gives, and its rows applied to `base`'s table; and what else it gives.
pub(crate) fn wrote_at<'r, T>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    write: impl FnOnce(&ProjectAt<'_>, &mut TiesEditing<'_>) -> Result<(Writes, T), CarryError>,
) -> Result<(Snapshot<'r>, T), CarryError> {
    let ((writes, made), rows) = open_at(base, write)?;
    Ok((rows.written([(by, &writes)])?, made))
}

/// `base` with what `write`, a position written by `by` and handed the change of rows opened over `base`'s project, wrote over it: the files it gives, and its rows applied to `base`'s table; and what else it gives.
pub(crate) fn wrote<'r, T>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    write: impl FnOnce(&mut TiesEditing<'_>) -> Result<(Writes, T), CarryError>,
) -> Result<(Snapshot<'r>, T), CarryError> {
    wrote_at(base, by, |_, rows| write(rows))
}

/// `onto` with what `from` to `to` changed replayed over it by [`replayed_files`], and the rows `to` wrote and removed of `from`'s ties table brought onto `onto`'s by [`tied`]; refused where a table it takes still holds conflict markers.
pub(crate) fn replayed<'r>(
    onto: &Snapshot<'r>,
    by: WrittenBy<'_>,
    from: &Snapshot<'_>,
    to: &Snapshot<'_>,
) -> Result<Result<Tied<'r>, UntakenWrite>, CarryError> {
    let tree = match replayed_files(onto, by, (from, to), &Settled::default())? {
        Ok(tree) => tree,
        Err(why) => return Ok(Err(why)),
    };
    Ok(Ok(tied(tree, &TiesEdited::between(from, to)?)??))
}

/// A file a read of the ties table names does not read.
pub(crate) fn unreadable(error: fair_base::Unreadable) -> CarryError {
    CarryError(Carried::Project(ProjectError::from(error)))
}

/// `onto` with `commits`, a person's, reversed over it, read through `onto_commit`: each file the reverse changes, but under the shared folder, whose record and rows stay as `onto` has them, its design text as the language takes it over `onto`'s design, and the ties table the reverse's merges gave; or why it does not reverse, the design files the language does not take and the table where the reverse meets a later change among the conflicts.
pub(crate) fn reversed<'r>(
    repository: &'r Repository,
    commits: &[fair_project::OnLine],
    (onto, onto_commit): (&Snapshot<'r>, &fair_project::ViewCommit),
) -> Result<Result<Snapshot<'r>, crate::Unbuilt>, CarryError> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the engine's one writer of trees, which brings a reversed tree in through its own checks"
    )]
    let to = match repository.reversed(commits, onto_commit)? {
        fair_project::Reversed::Clean(to) => to,
        fair_project::Reversed::Conflicts { commit, paths } => {
            return Ok(Err(crate::Unbuilt(crate::job::UnbuiltKind::Conflicts {
                commit: Some(fair_project::Lined::id(&commit).clone()),
                paths,
            })));
        }
        fair_project::Reversed::Gone(commit) => {
            return Ok(Err(crate::Unbuilt(crate::job::UnbuiltKind::Gone(commit))));
        }
    };
    let shared = SharedDir::at_top().dir();
    let mut diff = since(&to, onto)?;
    diff.retain(|path, _| shared.holds(path).is_none());
    let tree = match brought(onto, WrittenBy::Person, &diff)? {
        Ok(tree) => tree,
        Err(why) => {
            let commit = match commits {
                [one] => Some(fair_project::Lined::id(one).clone()),
                _ => None,
            };
            return Ok(Err(crate::Unbuilt(crate::job::UnbuiltKind::Conflicts {
                commit,
                paths: why.paths(),
            })));
        }
    };
    // The files leave `onto`'s table, so the reverse's table is written whole.
    if rows_blob(&to)? == rows_blob(onto)? {
        return Ok(Ok(tree));
    }
    Ok(Ok(table_written(&tree, to.ties()?)?))
}

/// `onto` with the land that moved `base` to `landed` undone by [`Snapshot::merged`] from `landed` to `base`, through this writer, as the land it undoes was written: its files and kept folders by git's merge, its design text as the language takes it, and its ties table by the one rule; or the paths that conflict, the design files the language does not take and the table where the undo meets a later change among them.
pub(crate) fn undone<'r>(
    (landed, base): (&Snapshot<'_>, &Snapshot<'_>),
    onto: &Snapshot<'r>,
) -> Result<Result<Snapshot<'r>, Vec<RepoPath>>, CarryError> {
    let brought = match onto.merged(landed, base)? {
        Ok(brought) => brought,
        Err(why) => return Ok(Err(why.paths())),
    };
    Ok(Ok(written(onto, WrittenBy::Moved, &brought)?))
}

/// `base` with each kind's files that follow from the design written over each of its deliverables, or `None` when no target derives files or no derived file differs from `base`.
pub(crate) fn derived<'r>(
    layers: &Layers,
    base: &Snapshot<'r>,
) -> Result<Option<Snapshot<'r>>, CarryError> {
    if !layers.in_use().has_derives() {
        return Ok(None);
    }
    let writes = (layers.in_use().read(base.at()?).derive())
        .map_err(|(name, error)| CarryError(Carried::Derived { name, error }))?;
    if writes.is_empty() {
        return Ok(None);
    }
    Ok(Some(files(base, WrittenBy::Taken, &writes)?))
}

/// `base` with each kind's derived files updated only when `changed` touched the design folder or a derived file name; skips deriving every deliverable otherwise.
pub(crate) fn derived_over<'r, 'p>(
    layers: &Layers,
    base: Snapshot<'r>,
    changed: impl IntoIterator<Item = &'p RepoPath>,
) -> Result<Snapshot<'r>, CarryError> {
    if !layers.in_use().derives_touch(changed) {
        return Ok(base);
    }
    Ok(derived(layers, &base)?.unwrap_or(base))
}

/// `base` with the files `writes` written over it by `by`, each made a blob that keeps the mode of the file it writes over.
pub(crate) fn files<'r>(
    base: &Snapshot<'r>,
    by: WrittenBy<'_>,
    writes: &Writes,
) -> Result<Snapshot<'r>, CarryError> {
    let mut edit = TreeEdit::new();
    let mut refused = Vec::new();
    for (path, file) in writes {
        match PlainPath::try_from(path.clone()) {
            Ok(plain) => {
                let blob = base.put(&plain, file.as_ref())?;
                edit.moved(plain, blob);
            }
            Err(_) => refused.push(path.clone()),
        }
    }
    if !refused.is_empty() {
        return Err(CarryError(Carried::Kept(refused)));
    }
    written(base, by, &edit)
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
            &self.0
        }

        fn shape(
            &self,
            _: &Over<'_>,
            _: DeliverableOf<'_, PlainFolder, Covering>,
        ) -> Result<(), LayerError> {
            Ok(())
        }

        fn units(&self, _: &Over<'_>, (): &(), _: &mut Units) {}

        fn steps(&self, _: Direction) -> Steps<'_, ()> {
            Steps::none()
        }

        fn brief(&self, task: &TaskOver<'_, ()>) -> Result<BriefText, LayerError> {
            Ok(task.new_brief())
        }
    }

    struct DummyTarget;

    impl Target for DummyTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            vec![
                TargetKind {
                    decl: &SUITE,
                    layers: vec![Box::new(DummyLayer(LayerFacts::new(fair_base::fixed!(
                        LayerName, "dummy"
                    ))))],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "kept"),
                }
                .into_any(),
            ]
        }
    }

    /// Whether checking a one-deliverable design with `decl` raises `deliver.path`.
    fn check_flags(std: &Std, decl: &str) -> bool {
        let text = format!("# fair 1.0\nrecord item {{ n: int }}\n{decl}\n");
        let file = DesignFile::fair("project.fair".parse::<DesignPath>().expect("design path"));
        let fair_text = DesignText::read_bytes(text.as_bytes()).expect("text");
        let unkeyed = Design::load(
            std,
            [(file.clone(), fair_text.clone())].into_iter().collect(),
        );
        let minted = unkeyed.minted(None).expect("it formats");
        let ids = minted
            .files()
            .get(&TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids table");
        let design = Design::load(
            std,
            [(file, fair_text), (DesignFile::IDS, ids)]
                .into_iter()
                .collect(),
        );
        let checked = design.check(Vec::new());
        (checked.findings().iter()).any(|found| found.key().code.to_string() == "deliver.path")
    }

    /// A plain file path inside the deliverable path `written` (resolved from the design folder).
    fn sample_file(design_dir: &RepoDir, written: &str, is_file: bool) -> PlainPath {
        let path = if is_file {
            design_dir.resolve_file(written).expect("file path")
        } else {
            design_dir
                .resolve(written)
                .expect("dir path")
                .join(&"out.txt".parse().expect("file"))
        };
        PlainPath::try_from(path).expect("plain path")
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
        let kinds = Kinds::new(vec![
            (&CODE, Vec::new()),
            (&PAGE, Vec::new()),
            (&SUITE, Vec::new()),
        ])
        .expect("kinds");
        let declarations = Declarations::new(kinds, Vec::new()).expect("declarations");
        let std = Std::load(&declarations).expect("std");
        let layers = Layers::new(&[Box::new(DummyTarget)], &[]).expect("layers");
        let layer = layers.in_use().layers().next().expect("dummy layer");
        let stage = Stage {
            deliverable: "aaaaaaaa".parse().expect("node key"),
            layer: layer.clone(),
        };
        let writer = WrittenBy::Stage(&stage);
        let design_dir = RepoDir::from(&FolderPath::top());

        // Non-ephemeral deliverables of every form, plus ephemeral code folders
        // and pages and `.fair` itself: the design check flags iff the writer refuses.
        for (kind, written, is_file, ephemeral) in [
            ("code", "..", false, false),
            ("code", "../app", false, false),
            ("code", "../.fairer", false, false),
            ("code", ".", false, false),
            ("code", "app", false, false),
            ("code", "app", false, true),
            ("code", "../.fair", false, false),
            ("code", "../.fair", false, true),
            ("code", "../.fair/app", false, false),
            ("code", "../.fair/app", false, true),
            ("page", "../guide.md", true, false),
            ("page", "../docs/guide.md", true, false),
            ("page", "guide.md", true, false),
            ("page", "guide.md", true, true),
            ("page", "../.fair/guide.md", true, false),
            ("page", "../.fair/guide.md", true, true),
            ("suite", "..", false, false),
            ("suite", "../verify", false, false),
            ("suite", "../.fairer", false, false),
            ("suite", ".", false, false),
            ("suite", "verify", false, false),
            ("suite", "verify", false, true),
            ("suite", "../.fair", false, false),
            ("suite", "../.fair", false, true),
            ("suite", "../.fair/verify", false, false),
        ] {
            let extra = if ephemeral { ", ephemeral = true" } else { "" };
            let decl = format!(
                "deliver.{kind} target {{ path = \"{written}\", covers = {{ item }}{extra} }}"
            );
            let flagged = check_flags(&std, &decl);
            let refused = !writer.may(&sample_file(&design_dir, written, is_file));
            assert_eq!(
                flagged, refused,
                "deliver.{kind} path={written} ephemeral={ephemeral}: check flagged={flagged}, writer refused={refused}"
            );
        }

        // Divergence 1: an ephemeral plain folder strictly inside the shared folder
        // checks clean, while the writer still refuses committing files in the shared folder.
        let exempt = "deliver.suite target { path = \"../.fair/verify\", covers = { item }, ephemeral = true }";
        assert!(!check_flags(&std, exempt));
        assert!(!writer.may(&sample_file(&design_dir, "../.fair/verify", false)));

        // Divergence 2: a deliverable inside the stage's own kept part
        // (`.fair/kept/aaaaaaaa/dummy/`) is flagged by the design check, while
        // `WrittenBy::Stage` allows that stage to write its own kept state there.
        let own_kept = stage.kept().written_from(&design_dir);
        for (kind, written, is_file, ephemeral) in [
            ("suite", own_kept.clone(), false, false),
            ("code", own_kept.clone(), false, false),
            ("code", own_kept.clone(), false, true),
            ("page", format!("{own_kept}/guide.md"), true, false),
        ] {
            let extra = if ephemeral { ", ephemeral = true" } else { "" };
            let decl = format!(
                "deliver.{kind} target {{ path = \"{written}\", covers = {{ item }}{extra} }}"
            );
            assert!(
                check_flags(&std, &decl),
                "expected deliver.path finding for {decl}"
            );
            assert!(
                writer.may(&sample_file(&design_dir, &written, is_file)),
                "expected stage writer to allow its own kept part {written}"
            );
        }
    }
}
