mod merge;
mod merge_key;
mod table;

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use fair_base::{Cell, NodeKey};
use fair_form::{Format, Print, Printer, Raw};

use crate::at::CodeAt;
use crate::declared::{Unread, Unresolved};
use crate::role::{CodeRole, TieRole};
use crate::tie::{Link, LinkShape, Row, TestReason, Tie, TieKey, TieRows, UnreadRow};

pub use merge::{MergeSide, TiesMeeting, TiesMerged};
pub use table::{TiesEdit, TiesEditing};

/// Counts of `tests` rows by the tag of their reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TestTieCounts {
    /// All `tests` rows.
    pub total: usize,
    /// Rows tagged `corner_case`.
    pub corner_case: usize,
    /// Rows tagged `decision`.
    pub decision: usize,
    /// Rows tagged `relied_on`.
    pub relied_on: usize,
    /// Rows whose reason has no tag, or that have no reason.
    pub unreasoned: usize,
}

/// The parsed ties table.
///
/// Its file is a version header followed by one tab-separated row per line. An empty file is an empty table. A line that does not parse, or that repeats an earlier link, is kept and printed back after the row it followed. Use [`whole`](TiesTable::whole) to refuse such a table. Printing sorts the rows and writes the current version header. Equality ignores line numbers.
///
/// Reading fails with [`Unresolved`](crate::Unresolved) when the file is not UTF-8, holds conflict markers or has an unknown header.
#[derive(Clone, Debug, Default)]
pub struct TiesTable {
    entries: BTreeMap<TieKey, Row>,
    by_page: BTreeMap<NodeKey, BTreeSet<TieKey>>,
    unread: Vec<UnreadRow>,
}

impl PartialEq for TiesTable {
    fn eq(&self, other: &TiesTable) -> bool {
        self.entries == other.entries && self.unread == other.unread
    }
}

impl Eq for TiesTable {}

impl TiesTable {
    /// Merges `theirs` into this table, where `base` is their common ancestor.
    ///
    /// Rows merge one link at a time, and a change on one side only is taken. A removal, or a change of recorder or reason, beats a change of the stamp alone. When both sides changed only the stamp, or gave the row the same recorder and reason, this table's row wins. Other differing changes conflict. Rows also conflict when both sides dropped the same row and added different rows for that node and role. Unread lines of the result are this table's. A row that `theirs` lacks does not count as removed where a line that `theirs` damaged still names the row's node, or its code.
    ///
    /// # Examples
    ///
    /// ```
    /// use fair_form::Format as _;
    /// use fair_ties::{MergeSide, TieRows as _, TiesTable};
    ///
    /// let table = |items: &[&str]| {
    ///     let mut text = String::from("# fair-ties 2\n");
    ///     for item in items {
    ///         text += &format!("aaaaaaa1\tbbbbbbb1:src/lib.rs\t{item}\tcarries\thost\n");
    ///     }
    ///     TiesTable::read_bytes(text.as_bytes())
    /// };
    /// let merged = table(&["a", "b"])?.merged(&table(&["a"])?, &table(&["a", "c"])?);
    ///
    /// let rows = merged.standing(MergeSide::Ours).map(|table| table.rows().count());
    /// assert_eq!(rows, Some(3));
    /// # Ok::<(), fair_ties::Unresolved>(())
    /// ```
    pub fn merged(&self, base: &TiesTable, theirs: &TiesTable) -> TiesMerged {
        merge::merge_tables(self, base, theirs)
    }

    /// Returns the table if every line of its file parsed.
    ///
    /// # Errors
    ///
    /// Returns [`Unresolved`](crate::Unresolved) naming the first unread line.
    pub fn whole(self) -> Result<TiesTable, Unresolved> {
        match self.unread.first() {
            None => Ok(self),
            Some(row) => Err(Unresolved::new(Unread::Row {
                line: row.line,
                why: row.why,
            })),
        }
    }

    /// Returns the node and link of every row that has a node, except page rows.
    pub fn design_notes(&self) -> impl Iterator<Item = (NodeKey, &Link)> {
        (self.entries.values())
            .filter_map(|row| row.tie.node_link())
            .filter(|(_, link)| link.role() != TieRole::PAGE)
    }

    /// Returns the first code of `node` in the first of `roles` that it has a row for.
    ///
    /// The order of `roles` is their priority. Verifying rows do not count.
    #[must_use]
    pub fn first_code_in(&self, node: NodeKey, roles: &[CodeRole]) -> Option<&CodeAt> {
        roles.iter().find_map(|role| {
            node_range(&self.entries, node).find_map(|(_, row)| {
                match row.tie.node_link()?.1.shape() {
                    LinkShape::Code { role: held, at } if held == role => Some(at),
                    _ => None,
                }
            })
        })
    }

    /// Counts the `tests` rows by tag.
    #[must_use]
    pub fn test_tie_counts(&self) -> TestTieCounts {
        let mut counts = TestTieCounts::default();
        for row in self.entries.values().filter(|row| row.tie.role().tests()) {
            let count = match row.tie.test_reason() {
                Some(TestReason::CornerCase) => &mut counts.corner_case,
                Some(TestReason::Decision) => &mut counts.decision,
                Some(TestReason::ReliedOn) => &mut counts.relied_on,
                None => &mut counts.unreasoned,
            };
            *count += 1;
            counts.total += 1;
        }
        counts
    }

    pub(crate) fn entries(&self) -> &BTreeMap<TieKey, Row> {
        &self.entries
    }

    pub(crate) fn page_rows(&self, page: NodeKey) -> impl Iterator<Item = &Row> {
        self.rows_at(self.by_page.get(&page))
    }

    pub(crate) fn unread(&self) -> &[UnreadRow] {
        &self.unread
    }

    pub(crate) fn of_rows(rows: BTreeMap<TieKey, Row>, unread: Vec<UnreadRow>) -> TiesTable {
        let mut by_page: BTreeMap<NodeKey, BTreeSet<TieKey>> = BTreeMap::new();
        for (key, row) in &rows {
            if let Some((page, _)) = row.tie.page_heading() {
                (by_page.entry(page).or_default()).insert(key.clone());
            }
        }
        TiesTable {
            entries: rows,
            by_page,
            unread,
        }
    }

    fn rows_at<'s>(&'s self, keys: Option<&'s BTreeSet<TieKey>>) -> impl Iterator<Item = &'s Row> {
        (keys.into_iter().flatten()).filter_map(|key| self.entries.get(key))
    }
}

pub(crate) fn node_range(
    rows: &BTreeMap<TieKey, Row>,
    node: NodeKey,
) -> impl Iterator<Item = (&TieKey, &Row)> {
    (rows.range(TieKey::first_of(node)..)).take_while(move |(key, _)| key.node() == Some(node))
}

impl TieRows for TiesTable {
    fn rows(&self) -> impl Iterator<Item = &Tie> {
        self.entries.values().map(|row| &row.tie)
    }

    fn of_node(&self, node: NodeKey) -> impl Iterator<Item = (&Tie, &Link)> {
        node_range(&self.entries, node)
            .filter_map(|(_, row)| Some((&row.tie, row.tie.node_link()?.1)))
    }

    fn pages_of(&self, page: NodeKey) -> impl Iterator<Item = (NodeKey, &Cell)> {
        (self.page_rows(page)).filter_map(|row| Some((row.tie.node()?, row.tie.page_heading()?.1)))
    }
}

impl Format for TiesTable {
    type Fault = Unresolved;

    fn read(raw: Raw<'_>) -> Result<TiesTable, Unresolved> {
        crate::tie::parse_ties(raw.text()?)
    }
}

impl Print for TiesTable {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        out.text(&crate::tie::table_text(&self.entries, &self.unread));
        Ok(())
    }
}

/// The text of a table with conflict markers around the rows a merge could not settle.
///
/// It does not read as a [`TiesTable`] until the markers are removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkedTable {
    text: String,
}

impl MarkedTable {
    pub(crate) fn new(text: String) -> MarkedTable {
        MarkedTable { text }
    }
}

impl Print for MarkedTable {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        out.text(&self.text);
        Ok(())
    }
}
