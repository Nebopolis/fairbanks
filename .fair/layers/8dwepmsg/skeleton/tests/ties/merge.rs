//! Table diff (`TiesEdit`) and three-way merge (`TiesTable::merged`) tests.

use fair_base::{NodeKey, StatedAt, StatedSubject};
use fair_form::{Format as _, Whole};
use fair_ties::{CodeRole, MergeSide, Recorder, Tie, TiesEdit, TiesMerged, TiesTable};

use crate::common::{
    Check, HEADER, World, at, carries, cell, files, has_line, host, key, line, nine_nodes, render,
    standing_side, table_of,
};

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test of the ties asks an edit its nodes and filters it"
)]
fn edit_between_written_removed_nodes_within_and_restamp() -> Check {
    todo!()
}

#[test]
fn fast_forward_identical_and_independent_merges() -> Check {
    todo!()
}

#[test]
fn stamp_only_changes_never_conflict_and_delete_beats_restamp() -> Check {
    todo!()
}

#[test]
fn conflicting_edits_deletes_and_moves_preserve_clean_siblings() -> Check {
    todo!()
}

fn assert_only_lines(rendered: &str, allowed: &[&str]) {
    todo!()
}

fn assert_marked_block_shapes(base: &TiesTable, calm: &str) -> Check {
    todo!()
}

#[test]
fn marked_conflict_text_labels_calm_rows_and_anchored_unread() -> Check {
    todo!()
}

#[test]
fn merges_preserve_ours_unread_and_ignore_theirs() -> Check {
    todo!()
}
