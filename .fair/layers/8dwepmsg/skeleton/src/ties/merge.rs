use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, NodeKey, Word as _};

use crate::role::TieRole;
use crate::tie::{Row, TieKey, write_interleaved, write_with_header};
use crate::ties::{MarkedTable, TiesEdit, TiesTable};

/// A side of a merge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeSide {
    /// The table [`TiesTable::merged`] is called on.
    Ours,
    /// The table merged in, as `theirs`.
    Theirs,
}

/// A merge of two tables whose rows conflict.
///
/// Both [`TiesMeeting::standing`] and [`TiesMeeting::marked`] keep ours' unread lines and drop theirs'. When both sides remove a base row for the same node and role and either side adds a row for it that the other did not identically add, those removed and added rows conflict together as one group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TiesMeeting {
    // Boxed so a `TiesMerged` with no conflict stays small.
    parts: Box<Meeting>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Meeting {
    merged: TiesTable,
    theirs: TiesEdit,
    in_conflict: BTreeSet<TieKey>,
    groups: Vec<BTreeSet<TieKey>>,
}

enum Piece<'m> {
    Row(&'m Row),
    Group(&'m BTreeSet<TieKey>),
    Inside,
}

impl TiesMeeting {
    // Callers pass non-empty contiguous groups partitioning `in_conflict`, with `merged` holding ours' unread lines and `theirs` restricted to `in_conflict`.
    pub(crate) fn new(
        merged: TiesTable,
        theirs: TiesEdit,
        in_conflict: BTreeSet<TieKey>,
        groups: Vec<BTreeSet<TieKey>>,
    ) -> TiesMeeting {
        todo!()
    }

    /// Returns the edit from the base to theirs, restricted to the conflicting rows.
    #[must_use]
    pub fn rows(&self) -> &TiesEdit {
        todo!()
    }

    /// Returns the table that results when `side` wins every conflict.
    ///
    /// Rows outside the conflicts merge cleanly in both results. Both results keep ours' unread lines.
    #[must_use]
    pub fn standing(&self, side: MergeSide) -> TiesTable {
        todo!()
    }

    /// Returns the merged table with each conflict written between markers.
    ///
    /// The markers carry the given labels, or `ours` and `theirs` when a label is `None`. Move conflicts for the same node and role share one conflict block. Unread lines from ours stay interleaved. Unread lines anchored inside a grouped conflict appear after that block.
    #[must_use]
    pub fn marked(&self, ours_label: Option<&Cell>, theirs_label: Option<&Cell>) -> MarkedTable {
        todo!()
    }
}

/// The result of merging two ties tables with [`TiesTable::merged`].
///
/// The merge compares row entries only, ignoring unread lines and line numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum TiesMerged {
    /// The merge leaves ours' rows unchanged.
    Same,
    /// The sides do not conflict, and these are the merged rows.
    Rows(TiesTable),
    /// The sides conflict.
    Met(TiesMeeting),
}

impl TiesMerged {
    /// Returns the table to keep when `side` wins any conflict.
    ///
    /// Returns `None` for [`TiesMerged::Same`], where ours stands as it is.
    #[must_use]
    pub fn standing(self, side: MergeSide) -> Option<TiesTable> {
        todo!()
    }
}

struct AtKey<'r> {
    base: Option<&'r Row>,
    ours: Option<&'r Row>,
    theirs: Option<&'r Row>,
}

impl<'r> AtKey<'r> {
    fn of(base: &'r TiesTable, ours: &'r TiesTable, theirs: &'r TiesTable, key: &TieKey) -> Self {
        todo!()
    }

    // A row that differs from the base only in its stamp is no change.
    fn changed(&self, side: Option<&Row>) -> bool {
        todo!()
    }

    fn single_conflict(&self) -> bool {
        todo!()
    }

    fn move_shaped(&self) -> bool {
        todo!()
    }
}

struct MoveIndex {
    removed_both: BTreeSet<(NodeKey, TieRole)>,
    added_one_side: BTreeSet<(NodeKey, TieRole)>,
}

impl MoveIndex {
    fn of(base: &TiesTable, ours: &TiesTable, theirs: &TiesTable) -> MoveIndex {
        todo!()
    }

    fn conflicts(&self, key: &TieKey, at: &AtKey<'_>) -> bool {
        todo!()
    }
}

fn theirs_row_beats_ours(base: Option<&Row>, theirs: &Row, ours: &Row) -> bool {
    todo!()
}

fn merged_entries(
    base: &TiesTable,
    ours: &TiesTable,
    theirs: &TiesTable,
    in_conflict: &BTreeSet<TieKey>,
) -> BTreeMap<TieKey, Row> {
    todo!()
}

fn conflict_groups(
    conflicts: &BTreeSet<TieKey>,
    moved: &BTreeSet<TieKey>,
) -> Vec<BTreeSet<TieKey>> {
    todo!()
}

pub(super) fn merge_tables(ours: &TiesTable, base: &TiesTable, theirs: &TiesTable) -> TiesMerged {
    todo!()
}
