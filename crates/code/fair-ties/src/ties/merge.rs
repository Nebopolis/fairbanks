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
        TiesMeeting {
            parts: Box::new(Meeting {
                merged,
                theirs,
                in_conflict,
                groups,
            }),
        }
    }

    /// Returns the edit from the base to theirs, restricted to the conflicting rows.
    #[must_use]
    pub fn rows(&self) -> &TiesEdit {
        &self.parts.theirs
    }

    /// Returns the table that results when `side` wins every conflict.
    ///
    /// Rows outside the conflicts merge cleanly in both results. Both results keep ours' unread lines.
    #[must_use]
    pub fn standing(&self, side: MergeSide) -> TiesTable {
        let meeting = &*self.parts;
        match side {
            MergeSide::Ours => meeting.merged.clone(),
            MergeSide::Theirs => {
                let mut rows = meeting.merged.entries.clone();
                rows.retain(|key, _| !meeting.in_conflict.contains(key));
                rows.extend((meeting.in_conflict.iter()).filter_map(|key| {
                    Some((key.clone(), meeting.theirs.written_row(key)?.unlined()))
                }));
                TiesTable::of_rows(rows, meeting.merged.unread.clone())
            }
        }
    }

    /// Returns the merged table with each conflict written between markers.
    ///
    /// The markers carry the given labels, or `ours` and `theirs` when a label is `None`. Move conflicts for the same node and role share one conflict block. Unread lines from ours stay interleaved. Unread lines anchored inside a grouped conflict appear after that block.
    #[must_use]
    pub fn marked(&self, ours_label: Option<&Cell>, theirs_label: Option<&Cell>) -> MarkedTable {
        let meeting = &*self.parts;
        let ours_label = ours_label.map_or("ours", Cell::as_str);
        let theirs_label = theirs_label.map_or("theirs", Cell::as_str);
        let mut pieces: BTreeMap<&TieKey, Piece<'_>> = (meeting.merged.entries.iter())
            .filter(|(key, _)| !meeting.in_conflict.contains(*key))
            .map(|(key, row)| (key, Piece::Row(row)))
            .collect();
        for group in &meeting.groups {
            let mut keys = group.iter();
            if let Some(first) = keys.next() {
                // Anchor each group at its first key so the block prints once. `Inside` placeholders advance the unread-line anchor past the rest of the group.
                pieces.insert(first, Piece::Group(group));
                for rest in keys {
                    pieces.insert(rest, Piece::Inside);
                }
            }
        }
        let text = write_with_header(|out| {
            let written = pieces.iter().map(|(key, piece)| {
                (*key, move |out: &mut String| match piece {
                    Piece::Row(row) => {
                        let _ = writeln!(out, "{}", row.word());
                    }
                    Piece::Group(group) => {
                        let _ = writeln!(out, "<<<<<<< {ours_label}");
                        for key in *group {
                            if let Some(row) = meeting.merged.entries.get(key) {
                                let _ = writeln!(out, "{}", row.word());
                            }
                        }
                        let _ = writeln!(out, "=======");
                        for key in *group {
                            if let Some(row) = meeting.theirs.written_row(key) {
                                let _ = writeln!(out, "{}", row.word());
                            }
                        }
                        let _ = writeln!(out, ">>>>>>> {theirs_label}");
                    }
                    Piece::Inside => {}
                })
            });
            write_interleaved(out, &meeting.merged.unread, written);
        });
        MarkedTable::new(text)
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
        match self {
            TiesMerged::Same => None,
            TiesMerged::Rows(table) => Some(table),
            TiesMerged::Met(meeting) => Some(meeting.standing(side)),
        }
    }
}

struct AtKey<'r> {
    base: Option<&'r Row>,
    ours: Option<&'r Row>,
    theirs: Option<&'r Row>,
}

impl<'r> AtKey<'r> {
    fn of(base: &'r TiesTable, ours: &'r TiesTable, theirs: &'r TiesTable, key: &TieKey) -> Self {
        AtKey {
            base: base.entries.get(key),
            ours: ours.entries.get(key),
            theirs: theirs.entries.get(key),
        }
    }

    // A row that differs from the base only in its stamp is no change.
    fn changed(&self, side: Option<&Row>) -> bool {
        matches!((self.base, side), (Some(base), Some(side)) if side.tie != base.tie)
    }

    fn single_conflict(&self) -> bool {
        let both = match (self.ours, self.theirs) {
            (Some(ours), Some(theirs)) => {
                ours.tie != theirs.tie
                    && (self.base.is_none()
                        || (self.changed(self.ours) && self.changed(self.theirs)))
            }
            _ => false,
        };
        both || (self.ours.is_none() && self.changed(self.theirs))
            || (self.theirs.is_none() && self.changed(self.ours))
    }

    fn move_shaped(&self) -> bool {
        match self.base {
            None => self.ours.is_some() || self.theirs.is_some(),
            Some(_) => self.ours.is_none() && self.theirs.is_none(),
        }
    }
}

struct MoveIndex {
    removed_both: BTreeSet<(NodeKey, TieRole)>,
    added_one_side: BTreeSet<(NodeKey, TieRole)>,
}

impl MoveIndex {
    fn of(base: &TiesTable, ours: &TiesTable, theirs: &TiesTable) -> MoveIndex {
        let removed_both = (base.entries.keys())
            .filter(|key| !ours.entries.contains_key(*key) && !theirs.entries.contains_key(*key))
            .filter_map(TieKey::node_role)
            .collect();
        let added = |side: &TiesTable, other: &TiesTable| {
            (side.entries.iter())
                .filter(|(key, row)| {
                    // Ignore ties added identically by both sides (even with different stamps) so dual adds do not trigger a move conflict.
                    !base.entries.contains_key(*key)
                        && other
                            .entries
                            .get(*key)
                            .is_none_or(|held| held.tie != row.tie)
                })
                .filter_map(|(key, _)| key.node_role())
                .collect::<Vec<_>>()
        };
        let mut added_one_side = BTreeSet::new();
        added_one_side.extend(added(ours, theirs));
        added_one_side.extend(added(theirs, ours));
        MoveIndex {
            removed_both,
            added_one_side,
        }
    }

    fn conflicts(&self, key: &TieKey, at: &AtKey<'_>) -> bool {
        let Some(group) = key.node_role() else {
            return false;
        };
        at.move_shaped()
            && self.removed_both.contains(&group)
            && self.added_one_side.contains(&group)
    }
}

fn theirs_row_beats_ours(base: Option<&Row>, theirs: &Row, ours: &Row) -> bool {
    // Dual adds and dual stamp-only edits keep ours. A tie edit from theirs beats a stamp-only edit in ours.
    theirs != ours
        && base.is_some_and(|base| base == ours || (theirs.tie != ours.tie && base.tie == ours.tie))
}

fn merged_entries(
    base: &TiesTable,
    ours: &TiesTable,
    theirs: &TiesTable,
    in_conflict: &BTreeSet<TieKey>,
) -> BTreeMap<TieKey, Row> {
    let mut rows: BTreeMap<TieKey, Row> = (ours.entries.iter())
        .filter(|(key, row)| {
            if in_conflict.contains(*key) {
                return true;
            }
            let base_row = base.entries.get(*key);
            match theirs.entries.get(*key) {
                None => base_row.is_none(),
                Some(theirs_row) => !theirs_row_beats_ours(base_row, theirs_row, row),
            }
        })
        .map(|(key, row)| (key.clone(), row.clone()))
        .collect();
    let taken: Vec<(TieKey, Row)> = (theirs.entries.iter())
        .filter(|(key, row)| {
            if in_conflict.contains(*key) || rows.contains_key(*key) {
                return false;
            }
            let base_row = base.entries.get(*key);
            match ours.entries.get(*key) {
                None => base_row.is_none(),
                Some(ours_row) => theirs_row_beats_ours(base_row, row, ours_row),
            }
        })
        .map(|(key, row)| (key.clone(), row.unlined()))
        .collect();
    rows.extend(taken);
    rows
}

fn conflict_groups(
    conflicts: &BTreeSet<TieKey>,
    moved: &BTreeSet<TieKey>,
) -> Vec<BTreeSet<TieKey>> {
    let mut by_group: BTreeMap<(NodeKey, TieRole), BTreeSet<TieKey>> = BTreeMap::new();
    let mut groups = Vec::new();
    for key in conflicts {
        match key.node_role() {
            Some(group) if moved.contains(key) => {
                (by_group.entry(group).or_default()).insert(key.clone());
            }
            _ => groups.push(BTreeSet::from([key.clone()])),
        }
    }
    groups.extend(by_group.into_values());
    groups
}

pub(super) fn merge_tables(ours: &TiesTable, base: &TiesTable, theirs: &TiesTable) -> TiesMerged {
    let unread = ours.unread.clone();
    // Ignore `unread` so a side with matching entries never triggers a rewrite.
    if theirs.entries == base.entries || ours.entries == theirs.entries {
        return TiesMerged::Same;
    }
    if ours.entries == base.entries {
        // Theirs' line numbers point into their file, so a row taken from theirs drops its line.
        let rows = (theirs.entries.iter())
            .map(|(key, row)| (key.clone(), row.unlined()))
            .collect();
        return TiesMerged::Rows(TiesTable::of_rows(rows, unread));
    }
    let move_index = MoveIndex::of(base, ours, theirs);
    let keys: BTreeSet<&TieKey> = (base.entries.keys())
        .chain(ours.entries.keys())
        .chain(theirs.entries.keys())
        .collect();
    let mut conflicts = BTreeSet::new();
    let mut moved = BTreeSet::new();
    for key in keys {
        let at = AtKey::of(base, ours, theirs, key);
        let is_move = move_index.conflicts(key, &at);
        if is_move {
            moved.insert(key.clone());
        }
        if is_move || at.single_conflict() {
            conflicts.insert(key.clone());
        }
    }
    let rows = merged_entries(base, ours, theirs, &conflicts);
    if conflicts.is_empty() {
        if rows == ours.entries {
            return TiesMerged::Same;
        }
        return TiesMerged::Rows(TiesTable::of_rows(rows, unread));
    }
    let edit = TiesEdit::between(base, theirs).within_keys(&conflicts);
    let groups = conflict_groups(&conflicts, &moved);
    TiesMerged::Met(TiesMeeting::new(
        TiesTable::of_rows(rows, unread),
        edit,
        conflicts,
        groups,
    ))
}
