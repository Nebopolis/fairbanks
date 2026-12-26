use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, Word as _};

use crate::tie::{Row, Stamp, Tie, TieKey, write_interleaved, write_with_header};
use crate::ties::merge_key::{Held, MergePick, MovePart, merge_key, move_part};
use crate::ties::{MarkedTable, TiesEdit, TiesTable};

/// The side whose rows stand where a merge conflicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeSide {
    /// The table that [`TiesTable::merged`] was called on.
    Ours,
    /// The table passed to it as `theirs`.
    Theirs,
}

/// A merge with conflicts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TiesMeeting {
    // Boxed so that a `TiesMerged` with no conflict stays small.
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
    // `groups` are non-empty and partition `in_conflict`. `merged` holds our rows there and our unread lines, and `theirs` covers only `in_conflict`.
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

    /// Returns the changes that `theirs` made to the conflicting rows since the base.
    #[must_use]
    pub fn rows(&self) -> &TiesEdit {
        &self.parts.theirs
    }

    /// Returns the merged table with every conflict settled for `side`.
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

    /// Writes the merged table with each conflict between git-style markers.
    ///
    /// The labels default to `ours` and `theirs`.
    #[must_use]
    pub fn marked(&self, ours_label: Option<&Cell>, theirs_label: Option<&Cell>) -> MarkedTable {
        let meeting = &*self.parts;
        let ours_label = ours_label.map_or("ours", Cell::as_str);
        let theirs_label = theirs_label.map_or("theirs", Cell::as_str);
        let mut pieces: BTreeMap<&TieKey, Piece<'_>> = (meeting.merged.entries.iter())
            .filter(|(key, _)| !meeting.in_conflict.contains(*key))
            .map(|(key, row)| (key, Piece::Row(row)))
            .collect();
        // The first key of a group prints the whole block. The other keys print nothing but still place the unread lines that follow them.
        for group in &meeting.groups {
            let mut keys = group.iter();
            if let Some(first) = keys.next() {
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

/// The result of [`TiesTable::merged`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum TiesMerged {
    /// Our table already is the result.
    Same,
    /// A merged table with no conflicts.
    Rows(TiesTable),
    /// A merge with conflicts.
    Met(TiesMeeting),
}

impl TiesMerged {
    /// Returns the table to write with every conflict settled for `side`, or `None` for [`TiesMerged::Same`].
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
    let theirs = &*theirs.with_rows_it_may_hold(base);
    let unread = ours.unread.clone();
    // Compare rows only, so unread lines alone never cause a rewrite.
    if theirs.entries == base.entries || ours.entries == theirs.entries {
        return TiesMerged::Same;
    }
    if ours.entries == base.entries {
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
        // Their line numbers point into their file, so a row taken from them drops its line.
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
    /// This table with each row of `base` that one of its own unread lines may be. Such a row was damaged and not removed.
    fn with_rows_it_may_hold(&self, base: &TiesTable) -> Cow<'_, TiesTable> {
        let damaged: Vec<&str> = (self.unread.iter().map(|bad| bad.text.as_str()))
            .filter(|text| !base.unread.iter().any(|before| before.text == *text))
            .collect();
        if damaged.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut rows = self.entries.clone();
        rows.extend(
            (base.entries.iter())
                .filter(|(key, _)| !self.entries.contains_key(*key))
                .filter(|(key, _)| damaged.iter().any(|line| key.may_be(line)))
                .map(|(key, row)| (key.clone(), row.clone())),
        );
        Cow::Owned(TiesTable::of_rows(rows, self.unread.clone()))
    }

    fn held(&self, key: &TieKey) -> Option<Held<&Tie, &Option<Stamp>>> {
        let row = self.entries.get(key)?;
        Some(Held {
            tie: &row.tie,
            stamp: &row.stamp,
        })
    }
}
