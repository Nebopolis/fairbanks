//! Commit following (`CommitSpan::follow`) and move application (`TiesEditing::move_rows`) tests.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use fair_base::RepoPath;
use fair_code::CodeFiles;
use fair_ties::{
    CodeDeliverable, CodeRole, CommitSpan, Moves, Place, Recorder, Tie, TieRole, TiedParts,
    TiesEditing,
};

use crate::common::{
    Check, DELIVERABLE, FailOnPath, Followed, MANIFEST, World, at, carries, cell, dir, follow,
    host, key, line, long_fn, moves_between, nine_nodes, path, rel, rows_now, sorted_rows, whole,
    with_manifest,
};

fn follow_long_alpha(appeared: &str) -> Result<Followed, &'static str> {
    todo!()
}

fn assert_no_move_lands_without_its_code(moves: &Moves, lines: &[String]) -> Check {
    todo!()
}

#[test]
fn vanished_and_moved_items_keep_metadata_and_refuse_cross_kind() -> Check {
    todo!()
}

#[test]
fn outline_languages_and_data_files_resolve_and_follow() -> Check {
    todo!()
}

#[test]
fn long_item_similarity_token_threshold_margin_and_non_test_guard() -> Check {
    todo!()
}

#[test]
fn whole_file_rows_follow_siblings_and_ask_on_split() -> Check {
    todo!()
}

fn assert_other_file_sibling_does_not_pin_whole_file() -> Check {
    todo!()
}

#[test]
fn rename_chains_cycles_and_move_rows_fixpoint() -> Check {
    todo!()
}

#[test]
fn swap_cycle_follows_and_applies_in_one_move_rows_call() -> Check {
    todo!()
}

#[test]
fn moved_deliverable_and_person_repointed_rows_are_not_followed() -> Check {
    todo!()
}

#[test]
fn follow_skips_untouched_files_and_handles_file_vs_io_errors() -> Check {
    todo!()
}
