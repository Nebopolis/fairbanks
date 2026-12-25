//! The tiling rule at its interface: a cut packs parts in order, keeps settled tiles, and cuts again a settled tile over its room.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

use fair_tiles::{Part, Tile};

type Key = &'static str;

fn leaves(sizes: &[(Key, usize)]) -> Vec<Part<Key>> {
    todo!()
}

/// The tiles' parts, each with the place in `settled` of the settled tile it goes on from.
fn cut(whole: &Part<Key>, room: usize, settled: &[Tile<Key>]) -> Vec<(Vec<Key>, Option<usize>)> {
    todo!()
}

fn settled(whole: &Part<Key>, parts: &[Key]) -> Tile<Key> {
    todo!()
}

#[test]
fn a_whole_over_its_room_splits_packs_in_order_and_bounds_each_tile_by_its_first_part() {
    todo!()
}

#[test]
fn a_settled_tile_keeps_its_parts_and_a_new_part_joins_it_within_its_bound() {
    todo!()
}

#[test]
fn a_settled_tile_over_its_room_is_cut_again_and_goes_on_in_the_tile_with_most_of_its_leaves() {
    todo!()
}

#[test]
fn tops_of_a_leaf_right_below_the_top_matches_a_deeper_leafs_top() {
    todo!()
}

#[test]
fn joining_a_gap_with_an_empty_part_leaves_the_empty_part_out() {
    todo!()
}

#[test]
fn born_and_batch_tiles_come_from_the_tree() {
    todo!()
}

#[test]
fn a_hole_between_settled_parts_joins_only_when_the_tile_still_fits() {
    todo!()
}

#[test]
fn sized_recomputes_tree_sizes_and_leaves_lists_named_subtrees_in_order() {
    todo!()
}

#[test]
fn empty_tree_yields_no_tiles_and_single_root_leaf_binds_to_itself() {
    todo!()
}

#[test]
fn gap_join_prefers_preceding_tile_and_recut_ties_go_to_earliest_run() {
    todo!()
}

#[test]
fn first_standing_tile_wins_overlapping_leaves_and_born_handles_oversized_and_unknown_keys() {
    todo!()
}

#[test]
fn cross_bound_gap_clamps_to_each_adjacent_tiles_bound() {
    todo!()
}

fn make_ties_tree(core_group: Part<Key>, extra_tail: Vec<Part<Key>>) -> Part<Key> {
    todo!()
}

#[test]
fn hierarchical_branch_with_core_cluster_packs_cohesively_and_preserves_standing_tiles() {
    todo!()
}
