//! Revision resolution, folds, stamps, queries, and table editing tests.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;

use fair_base::{NodeKey, RepoDir, ShortHash, StatedAt, TiedNode, Word as _};
use fair_code::{CodeFiles, CodeLanguage, ItemKey, Symbol};
use fair_ties::{
    CodeAt, CodeRole, FileAt, Recorder, Tie, TieRole, TieRows as _, TiedParts, TiesAt, TiesEditing,
    codes::TiesCode,
};

use crate::common::{
    Check, DELIVERABLE, FaultyFiles, MANIFEST, World, at, carries, cell, dir, files, host, key,
    lib_path, line, moves_between, nine_nodes, path, rel, standing, with_manifest,
};

#[test]
fn folders_unplaced_deliverables_and_no_code_resolution() -> Check {
    todo!()
}

fn assert_missing_target_paths(held: &[(&str, String)]) -> Check {
    todo!()
}

#[test]
fn file_faults_fall_rows_while_hard_io_fails_read_and_move() -> Check {
    todo!()
}

#[test]
fn shown_in_compares_item_hash_and_rejects_fallen_or_missing() -> Check {
    todo!()
}

#[test]
fn stamps_lag_only_while_standing_and_tests_never_hide_lagging_carries() -> Check {
    todo!()
}

#[test]
fn folds_propagate_untied_descendants_stopping_at_tied_ancestor() -> Check {
    todo!()
}

#[test]
fn item_keys_alternate_spellings_and_fallen_same_member() -> Check {
    todo!()
}

#[test]
fn tie_tie_ahead_and_untie_preserve_stamps_and_refuse_invalid() -> Check {
    todo!()
}

fn assert_tie_ahead_verifies_and_page_fallback(fresh_world: &World) -> Check {
    todo!()
}

fn assert_live_editing_views_keep_canonical_order() -> Check {
    todo!()
}

#[test]
fn place_pages_follows_unique_headings_and_keeps_metadata() -> Check {
    todo!()
}

fn cap_world(carry: &str, test: &str, rows: &[String]) -> Result<World, &'static str> {
    todo!()
}

#[test]
fn a_stamp_moves_with_nodes_that_say_the_same_and_with_no_other() -> Check {
    todo!()
}

#[test]
fn restamp_and_changed_test_retains_stamp_when_carry_advances() -> Check {
    todo!()
}

fn assert_agreement_input_and_partial_lag_restamp(
    rule: NodeKey,
    bumped: TiedNode,
    carry_src: &str,
) -> Check {
    todo!()
}

fn assert_sibling_settled_and_fallen_restamp(
    rule: NodeKey,
    src: &str,
    cap_hash: ShortHash,
) -> Check {
    todo!()
}
