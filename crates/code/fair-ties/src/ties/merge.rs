use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, Word as _};

use crate::tie::{Row, Stamp, Tie, TieKey, write_interleaved, write_with_header};
use crate::ties::merge_key::{Held, MergePick, MovePart, merge_key, move_part};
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
    let keys: BTreeSet<&TieKey> = (base.entries.keys())
        .chain(ours.entries.keys())
        .chain(theirs.entries.keys())
        .collect();
    let held = |key: &TieKey| [base, ours, theirs].map(|table| table.held(key));

    let mut left = BTreeSet::new();
    let mut added_apart = BTreeSet::new();
    for &key in &keys {
        let Some(group) = key.node_role() else {
            continue;
        };
        let [b, o, t] = held(key);
        match move_part(b.as_ref(), o.as_ref(), t.as_ref()) {
            MovePart::Left => {
                left.insert(group);
            }
            MovePart::AddedApart => {
                added_apart.insert(group);
            }
            MovePart::AddedAlike | MovePart::Stays => {}
        }
    }

    let mut rows = BTreeMap::new();
    let mut alone = Vec::new();
    let mut moved: BTreeMap<_, BTreeSet<TieKey>> = BTreeMap::new();
    for key in keys {
        let group = key.node_role();
        let group_moves = group.is_some_and(|g| left.contains(&g) && added_apart.contains(&g));
        let [b, o, t] = held(key);
        let pick = merge_key(b.as_ref(), o.as_ref(), t.as_ref(), group_moves);
        let row = match pick {
            MergePick::Theirs => theirs.entries.get(key).map(Row::unlined),
            MergePick::Ours | MergePick::Conflict | MergePick::MoveConflict => {
                ours.entries.get(key).cloned()
            }
        };
        match pick {
            MergePick::Ours | MergePick::Theirs => {}
            MergePick::Conflict => alone.push(BTreeSet::from([key.clone()])),
            MergePick::MoveConflict => {
                moved.entry(group).or_default().insert(key.clone());
            }
        }
        if let Some(row) = row {
            rows.insert(key.clone(), row);
        }
    }

    let mut groups = alone;
    groups.extend(moved.into_values());
    if groups.is_empty() {
        if rows == ours.entries {
            return TiesMerged::Same;
        }
        return TiesMerged::Rows(TiesTable::of_rows(rows, unread));
    }
    let conflicts: BTreeSet<TieKey> = groups.iter().flatten().cloned().collect();
    let edit = TiesEdit::between(base, theirs).within_keys(&conflicts);
    TiesMerged::Met(TiesMeeting::new(
        TiesTable::of_rows(rows, unread),
        edit,
        conflicts,
        groups,
    ))
}

impl TiesTable {
    fn held(&self, key: &TieKey) -> Option<Held<&Tie, &Option<Stamp>>> {
        let row = self.entries.get(key)?;
        Some(Held {
            tie: &row.tie,
            stamp: &row.stamp,
        })
    }
}
