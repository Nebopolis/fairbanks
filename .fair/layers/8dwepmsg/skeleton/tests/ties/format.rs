//! Format, parsing, canonical ordering, values, and table query tests.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use fair_base::{RepoDir, StatedAt, Word as _};
use fair_form::Format as _;
use fair_ties::{
    CodeDeliverable, CodeRole, FileAt, Moves, Place, Recorder, Stamp, TestReason, Tie, TieRole,
    TieRows as _, TiesTable, codes::TiesCode,
};

use crate::common::{
    Check, DELIVERABLE, HEADER, World, at, carries, cell, dir, files, host, key, line, nine_nodes,
    path, rel, render, table_of, table_text_of,
};

#[test]
fn empty_v1_upgrade_and_invalid_table_texts() -> Check {
    todo!()
}

#[test]
fn table_round_trip_canonical_key_order_and_code_at_order() -> Check {
    todo!()
}

#[test]
fn unread_and_repeated_rows_stay_anchored_and_report_exact_lines() -> Check {
    todo!()
}

#[test]
fn test_reasons_statements_and_counts() -> Check {
    todo!()
}

fn assert_test_tie_counts() -> Check {
    todo!()
}

#[test]
fn roles_places_stamps_and_verifies_shape() -> Check {
    todo!()
}

#[test]
fn tie_of_builds_valid_shapes_and_separates_target_from_shape_faults() -> Check {
    todo!()
}

fn assert_link_shapes_render_distinctly(
    node: fair_base::NodeKey,
    page: Tie,
    no_code: &Tie,
    bare: &Tie,
) -> Check {
    todo!()
}

#[test]
fn file_at_chooses_deepest_deliverable_in_both_orders() -> Check {
    todo!()
}

#[test]
fn table_queries_and_row_key_identity() -> Check {
    todo!()
}
