//! The hand edits a limited host leaves to the next host that works on what
//! they change: the row that records each, whether such a row still stands,
//! and how far back a start reads to find the edits it takes.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use fair_base::{DesignFile, NodeKey, RepoPath, ShortHash, Word as _};
use fair_lang::Design;
use fair_layer::{Noted, RowAt};
use fair_project::{Line, ProjectCommit, Repository, Snapshot, Unlanded, ViewCommit};
use fair_propagate::{CarryRecord, LeftTo, Row, RowId, Rows, Works, kinds};
use fair_ties::{TieRows as _, TiesEdit, TiesTable};

use crate::{CarryError, Engine};

/// How many changes of a place a start looks through for the edit that a row records.
const REACH: usize = 100;

/// The row of an edit of the file `path` made after `from`, which waits for `deliverable`.
pub(crate) fn file_row(path: &RepoPath, deliverable: NodeKey, from: &ViewCommit) -> Row {
    let left = LeftTo {
        deliverable,
        before: None,
    };
    row(RowAt::Path(path.clone()), &path.to_string(), left, from)
}

/// The row of an edit, made after `from`, of the rows of `node` that `deliverable` judges, which `before` holds as they were.
pub(crate) fn ties_row(
    node: NodeKey,
    deliverable: NodeKey,
    from: &ViewCommit,
    before: &TiesTable,
) -> Row {
    let left = LeftTo {
        deliverable,
        before: Some(said(before, node, deliverable)),
    };
    let what = format!("The ties of {}", RowAt::Node(node));
    row(RowAt::Node(node), &what, left, from)
}

/// The row at `at` of an edit of `what`, made after `from`, that waits for `left`.
fn row(at: RowAt, what: &str, left: LeftTo, from: &ViewCommit) -> Row {
    let text = format!(
        "{what} changed by hand after {from}, and this host leaves the deliverable {} out. The next host that works on it takes the edit.",
        RowAt::Node(left.deliverable)
    );
    let found = fair_base::FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED);
    let noted = Noted::new(&kinds::LEFT_OUT_EDIT, at, found, fair_base::said!(&text));
    fair_propagate::row_of_noted(&noted.detailed(&left))
}

/// What the rows of `node` in `table` that are of `deliverable` say.
fn said(table: &TiesTable, node: NodeKey, deliverable: NodeKey) -> ShortHash {
    let mut text = String::new();
    for (tie, _) in table.of_node(node) {
        if tie.is_of(deliverable) {
            let _ = writeln!(text, "{}", tie.word());
        }
    }
    ShortHash::of(text)
}

/// Whether the edit that `row` records still waits in `tree`, whose carry record is `record` and whose works, of the whole design, are `works`.
pub(crate) fn waits(
    row: &Row,
    tree: &Snapshot<'_>,
    record: &CarryRecord,
    works: &Works,
) -> Result<bool, CarryError> {
    let Some(left) = row.left_to() else {
        return Ok(false);
    };
    let at = tree.at()?;
    if !at.design().deliverables().declares(&left.deliverable) {
        return Ok(false);
    }
    Ok(match (row.at(), left.before) {
        (RowAt::Path(path), _) => {
            let now = tree.blob(path)?;
            match record.outputs().get(path) {
                Some(carried) => now.as_ref() != Some(carried.blob()),
                None => now.is_some() && !works.writers(path).is_empty(),
            }
        }
        (RowAt::Node(node), Some(before)) => {
            let compared = at.compared().map_err(crate::trees::unreadable)?;
            at.design().node(*node).is_some()
                && !compared.settles(*node)
                && said(tree.ties()?, *node, left.deliverable) != before
        }
        _ => false,
    })
}

/// The rows of `open` that record an edit of the ties of a node `edit` changed, and wait for a deliverable of `design` that `engine` works on, each with that node and deliverable.
pub(crate) fn of_ties(
    engine: &Engine,
    design: &Design,
    open: &Rows,
    edit: &TiesEdit,
) -> Vec<(RowId, NodeKey, NodeKey)> {
    #[expect(
        clippy::disallowed_methods,
        reason = "it picks open rows by their node, and routes no row to a unit"
    )]
    let nodes = edit.nodes();
    (open.iter())
        .filter_map(|row| {
            let (left, node) = (row.left_to()?, row.at().node()?);
            (nodes.contains(&node) && engine.works_on(design, left.deliverable)).then(|| {
                let id = row.id();
                (id, node, left.deliverable)
            })
        })
        .collect()
}

impl Engine {
    /// The commits after the view `tip` up to `head` that the job did not land, those that hold an edit a limited host left to this one among them.
    ///
    /// # Errors
    /// Git or the design fails.
    pub fn unread(
        &self,
        repository: &Repository,
        tip: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<Unlanded, CarryError> {
        let tree = repository.at(head)?;
        let rows = Rows::at(&tree)?.rows;
        let mut waiting = BTreeSet::new();
        for row in rows.iter() {
            if let (Some(left), Some(path)) = (row.left_to(), row.at().path())
                && self.works_on(tree.design()?, left.deliverable)
            {
                waiting.insert(path.clone());
            }
        }
        Ok(repository.unread_with(tip, head, &waiting)?)
    }

    /// `tip`, where a fresh job would read from, or if it is earlier the commit before an edit that a limited host left to a deliverable this one works on.
    ///
    /// # Errors
    /// Git, the record or the design fails.
    pub(crate) fn before_left_out(
        &self,
        repository: &Repository,
        tip: ViewCommit,
    ) -> Result<ViewCommit, CarryError> {
        let head = repository.head()?;
        let tree = repository.at(&head)?;
        let rows = Rows::at(&tree)?.rows;
        if !rows.iter().any(|row| row.left_to().is_some()) {
            return Ok(tip);
        }
        let (design, record) = (tree.design()?, CarryRecord::at(&tree, self.layers())?);
        let (to, was) = (repository.laid(&head)?, repository.laid(&tip)?);
        let mut from = was.clone();
        let ties = RepoPath::from(&DesignFile::Ties);
        for row in rows.iter() {
            let Some(left) = row.left_to() else { continue };
            if !self.works_on(design, left.deliverable) {
                continue;
            }
            match (row.at(), left.before) {
                (RowAt::Path(path), _) => {
                    let carried = (record.outputs().get(path)).map(|was| was.blob().clone());
                    let place = (path, &carried);
                    from.code = older(repository, from.code, &to.code, place, |at| {
                        Ok(repository.blob_in(at, path)?)
                    })?;
                    from.design = older(repository, from.design, &to.design, place, |at| {
                        Ok(repository.blob_in(at, path)?)
                    })?;
                }
                (RowAt::Node(node), Some(before)) => {
                    from.design = older(
                        repository,
                        from.design,
                        &to.design,
                        (&ties, &before),
                        |at| {
                            let table = repository.read_in::<_, TiesTable>(at, &ties)?;
                            let table = table.present().ok().flatten().unwrap_or_default();
                            Ok(said(&table, *node, left.deliverable))
                        },
                    )?;
                }
                _ => {}
            }
        }
        if from == was {
            return Ok(tip);
        }
        Ok(repository.lay(from)?)
    }
}

/// `from`, or if it is older the commit of `to`'s line before the edit of `path` that left behind what `before` says stood there, each commit's own word of it by `held`. An edit whose line lost that state, as a squash does, is read from before its newest change.
fn older<K: Line, V: PartialEq>(
    repository: &Repository,
    from: ProjectCommit<K>,
    to: &ProjectCommit<K>,
    (path, before): (&RepoPath, &V),
    held: impl Fn(&ProjectCommit<K>) -> Result<V, CarryError>,
) -> Result<ProjectCommit<K>, CarryError> {
    let now = held(to)?;
    if now == *before {
        return Ok(from);
    }
    let mut found = None;
    for changed in repository.path_commits(to, path, REACH)? {
        let Some(parent) = repository.parent(&changed)? else {
            break;
        };
        let was = held(&parent)?;
        if was == *before {
            found = Some(parent);
            break;
        }
        if was != now && found.is_none() {
            found = Some(parent);
        }
    }
    Ok(match found {
        Some(found) if repository.is_ancestor(&found, &from)? => found,
        _ => from,
    })
}
