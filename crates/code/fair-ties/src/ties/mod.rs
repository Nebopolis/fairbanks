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
        self.entries == other.entries && self.unread == other.unread
    }
}

impl Eq for TiesTable {}

impl TiesTable {
    /// Merges `theirs` into `self` (ours) over their common `base`.
    ///
    /// Keeps the unread lines of ours and drops those of theirs. Adding the same tie (identical link, recorder, and reason, differing at most in stamp) on both sides keeps ours, while adding the same link with a different recorder or reason conflicts. When both sides change only a row's stamp, ours wins. A tie edit from theirs beats a stamp-only edit from ours.
    pub fn merged(&self, base: &TiesTable, theirs: &TiesTable) -> TiesMerged {
        merge::merge_tables(self, base, theirs)
    }

    /// Returns the table when each of its lines reads, as a merge that may lose no line of either side needs it.
    ///
    /// # Errors
    /// The first line that does not read, with why.
    pub fn whole(self) -> Result<TiesTable, Unresolved> {
        match self.unread.first() {
            None => Ok(self),
            Some(row) => Err(Unresolved::new(Unread::Row {
                line: row.line,
                why: row.why,
            })),
        }
    }

    /// Returns each node row that is not a page row, with its link.
    pub fn design_notes(&self) -> impl Iterator<Item = (NodeKey, &Link)> {
        (self.entries.values())
            .filter_map(|row| row.tie.node_link())
            .filter(|(_, link)| link.role() != TieRole::PAGE)
    }

    /// Returns the first code place of `node` in the earliest of `roles` that has one.
    ///
    /// The roles are tried in order, and within a role the first row in table order wins.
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

    /// Counts the test rows by their reason.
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

/// The text of a table with conflict markers around the rows that conflict.
///
/// It prints as a ties file that the reader refuses until the markers are resolved.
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
