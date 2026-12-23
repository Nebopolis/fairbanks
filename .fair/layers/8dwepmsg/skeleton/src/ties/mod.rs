mod merge;
mod table;

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use fair_base::{Cell, NodeKey};
use fair_form::{Format, Print, Printer, Raw};

use crate::at::CodeAt;
use crate::declared::Unresolved;
use crate::role::{CodeRole, TieRole};
use crate::tie::{Link, LinkShape, Row, TestReason, Tie, TieKey, TieRows, UnreadRow};

pub use merge::{MergeSide, TiesMeeting, TiesMerged};
pub use table::{TiesEdit, TiesEditing};

/// The count of test rows, in total and by reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TestTieCounts {
    /// Every test row.
    pub total: usize,
    /// Rows tagged `corner_case`.
    pub corner_case: usize,
    /// Rows tagged `decision`.
    pub decision: usize,
    /// Rows tagged `relied_on`.
    pub relied_on: usize,
    /// Rows with no reason or an unknown tag.
    pub unreasoned: usize,
}

/// The rows of a ties file.
///
/// Parsing text with conflict markers, a missing or unknown version header, or non-UTF-8 bytes fails with [`Unresolved`]. Empty or whitespace-only text parses to an empty table without a header. Blank lines are ignored. Unparseable lines and duplicate links stay in the table as unread lines reported by [`crate::TiesAt::findings`]. An empty table prints as an empty string with no header.
#[derive(Clone, Debug, Default)]
pub struct TiesTable {
    entries: BTreeMap<TieKey, Row>,
    by_page: BTreeMap<NodeKey, BTreeSet<TieKey>>,
    unread: Vec<UnreadRow>,
}

impl PartialEq for TiesTable {
    fn eq(&self, other: &TiesTable) -> bool {
        todo!()
    }
}

impl Eq for TiesTable {}

impl TiesTable {
    /// Merges `theirs` into `self` (ours) over their common `base`.
    ///
    /// Keeps the unread lines of ours and drops those of theirs. A row added with the same link by both sides keeps ours. When both sides change only a row's stamp, ours wins. A tie edit from theirs beats a stamp-only edit from ours.
    pub fn merged(&self, base: &TiesTable, theirs: &TiesTable) -> TiesMerged {
        todo!()
    }

    /// Returns each node row that is not a page row, with its link.
    pub fn design_notes(&self) -> impl Iterator<Item = (NodeKey, &Link)> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns the first code place of `node` in the earliest of `roles` that has one.
    ///
    /// The roles are tried in order, and within a role the first row in table order wins.
    #[must_use]
    pub fn first_code_in(&self, node: NodeKey, roles: &[CodeRole]) -> Option<&CodeAt> {
        todo!()
    }

    /// Counts the test rows by their reason.
    #[must_use]
    pub fn test_tie_counts(&self) -> TestTieCounts {
        todo!()
    }

    pub(crate) fn entries(&self) -> &BTreeMap<TieKey, Row> {
        todo!()
    }

    pub(crate) fn page_rows(&self, page: NodeKey) -> impl Iterator<Item = &Row> {
        std::iter::from_fn(|| todo!())
    }

    pub(crate) fn unread(&self) -> &[UnreadRow] {
        todo!()
    }

    pub(crate) fn of_rows(rows: BTreeMap<TieKey, Row>, unread: Vec<UnreadRow>) -> TiesTable {
        todo!()
    }

    fn rows_at<'s>(&'s self, keys: Option<&'s BTreeSet<TieKey>>) -> impl Iterator<Item = &'s Row> {
        std::iter::from_fn(|| todo!())
    }
}

pub(crate) fn node_range(
    rows: &BTreeMap<TieKey, Row>,
    node: NodeKey,
) -> impl Iterator<Item = (&TieKey, &Row)> {
    std::iter::from_fn(|| todo!())
}

impl TieRows for TiesTable {
    fn rows(&self) -> impl Iterator<Item = &Tie> {
        std::iter::from_fn(|| todo!())
    }

    fn of_node(&self, node: NodeKey) -> impl Iterator<Item = (&Tie, &Link)> {
        std::iter::from_fn(|| todo!())
    }

    fn pages_of(&self, page: NodeKey) -> impl Iterator<Item = (NodeKey, &Cell)> {
        std::iter::from_fn(|| todo!())
    }
}

impl Format for TiesTable {
    type Fault = Unresolved;

    fn read(raw: Raw<'_>) -> Result<TiesTable, Unresolved> {
        todo!()
    }
}

impl Print for TiesTable {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        todo!()
    }
}

/// The text of a table with conflict markers around the rows that conflict.
///
/// It prints as a ties file that the reader refuses until the markers are resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkedTable {
    text: String,
}

impl MarkedTable {
    pub(crate) fn new(text: String) -> MarkedTable {
        todo!()
    }
}

impl Print for MarkedTable {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        todo!()
    }
}
