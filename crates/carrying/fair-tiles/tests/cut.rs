//! The tiling rule at its interface: a cut packs parts in order, keeps settled tiles, and cuts again a settled tile over its room.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

use fair_tiles::{Part, Tile};

type Key = &'static str;

fn leaves(sizes: &[(Key, usize)]) -> Vec<Part<Key>> {
    sizes.iter().map(|(k, s)| Part::leaf(*k, *s)).collect()
}

/// The tiles' parts, each with the place in `settled` of the settled tile it goes on from.
fn cut(whole: &Part<Key>, room: usize, settled: &[Tile<Key>]) -> Vec<(Vec<Key>, Option<usize>)> {
    (whole.cut(room, settled).into_iter())
        .map(|cut| {
            let (tile, goes_on) = cut.into_parts();
            let at = goes_on.and_then(|on| settled.iter().position(|s| std::ptr::eq(s, on)));
            (tile.parts().to_vec(), at)
        })
        .collect()
}

fn settled(whole: &Part<Key>, parts: &[Key]) -> Tile<Key> {
    Tile::under(whole.root(), parts.to_vec())
}

#[test]
fn a_whole_over_its_room_splits_packs_in_order_and_bounds_each_tile_by_its_first_part() {
    let x1 = Part::node("x1", leaves(&[("x1a", 3), ("x1b", 3)]));
    let x = Part::node("x", vec![Part::leaf("x.own", 2), x1, Part::leaf("x2", 2)]);
    let whole = Part::node("u", vec![Part::leaf("u.own", 1), x, Part::leaf("y", 2)]);
    assert_eq!(cut(&whole, 20, &[]), [(vec!["u"], None)]);
    let tiles = whole.cut::<Tile<Key>>(5, []);
    let shapes: Vec<(Vec<Key>, Key)> = tiles
        .into_iter()
        .map(|c| {
            let tile = c.into_parts().0;
            (tile.parts().to_vec(), *tile.bound())
        })
        .collect();
    assert_eq!(
        shapes,
        [
            (vec!["u.own", "x.own"], "u"),
            (vec!["x1a"], "x"),
            (vec!["x1b", "x2"], "x"),
            (vec!["y"], "u"),
        ]
    );
    // A leaf over its room is a tile of its own, and a part that holds no leaf is in no tile.
    let whole = Part::node(
        "u",
        vec![
            Part::leaf("a", 3),
            Part::node("empty", Vec::new()),
            Part::leaf("b", 3),
            Part::leaf("big", 9),
            Part::leaf("c", 3),
        ],
    );
    assert_eq!(
        cut(&whole, 7, &[]),
        [
            (vec!["a", "b"], None),
            (vec!["big"], None),
            (vec!["c"], None)
        ]
    );
}

#[test]
fn a_settled_tile_keeps_its_parts_and_a_new_part_joins_it_within_its_bound() {
    let whole = Part::node("u", leaves(&[("a", 3), ("n", 1), ("b", 3), ("c", 3)]));
    let tiles = [settled(&whole, &["a", "b"]), settled(&whole, &["c"])];
    assert_eq!(
        cut(&whole, 7, &tiles),
        [(vec!["a", "n", "b"], Some(0)), (vec!["c"], Some(1))]
    );
    // A room that grew so the whole fits leaves the tiles split.
    let whole = Part::node("u", leaves(&[("a", 3), ("b", 3), ("c", 3)]));
    assert_eq!(
        cut(&whole, 100, &tiles),
        [(vec!["a", "b"], Some(0)), (vec!["c"], Some(1))]
    );
    // A crate's settled tile takes in no file of another crate.
    let before = Part::node(
        "u",
        vec![
            Part::node("a", leaves(&[("a1", 3)])),
            Part::node("c", leaves(&[("c1", 3)])),
        ],
    );
    let crate_a = before
        .cut::<Tile<Key>>(3, [])
        .into_iter()
        .next()
        .unwrap()
        .into_parts()
        .0;
    assert_eq!(crate_a.parts(), &["a"]);
    assert_eq!(*crate_a.bound(), "a");
    let whole = Part::node(
        "u",
        vec![
            Part::node("a", leaves(&[("a1", 3)])),
            Part::node("b", leaves(&[("b1", 3)])),
        ],
    );
    assert_eq!(
        cut(&whole, 100, &[crate_a]),
        [(vec!["a"], Some(0)), (vec!["b"], None)]
    );
}

#[test]
fn a_settled_tile_over_its_room_is_cut_again_and_goes_on_in_the_tile_with_most_of_its_leaves() {
    let whole = Part::node("u", leaves(&[("a", 2), ("b", 4), ("c", 4), ("big", 9)]));
    let tiles = [settled(&whole, &["a", "b", "c"]), settled(&whole, &["big"])];
    assert_eq!(
        cut(&whole, 7, &tiles),
        [
            (vec!["a", "b"], Some(0)),
            (vec!["c"], None),
            (vec!["big"], Some(1))
        ]
    );
}

#[test]
fn tops_of_a_leaf_right_below_the_top_matches_a_deeper_leafs_top() {
    let sub = Part::node("x", leaves(&[("x1", 2)]));
    let whole = Part::node("u", vec![Part::leaf("y", 2), sub.clone()]);
    let sub_tops: std::collections::BTreeMap<Key, Key> =
        sub.tops().map(|(k, top)| (*k, *top)).collect();
    let whole_tops: std::collections::BTreeMap<Key, Key> =
        whole.tops().map(|(k, top)| (*k, *top)).collect();
    assert_eq!(sub_tops.get("x1"), whole_tops.get("x1"));
    assert_eq!(whole_tops.get("x1"), Some(&"x"));
    assert_eq!(whole_tops.get("x"), Some(&"x"));
    assert_eq!(whole_tops.get("y"), Some(&"u"));
}

#[test]
fn joining_a_gap_with_an_empty_part_leaves_the_empty_part_out() {
    let whole = Part::node(
        "u",
        vec![
            Part::leaf("a", 2),
            Part::leaf("n1", 1),
            Part::node("empty", Vec::new()),
            Part::leaf("n2", 1),
            Part::leaf("b", 2),
        ],
    );
    let tiles = [settled(&whole, &["a", "b"])];
    assert_eq!(
        cut(&whole, 10, &tiles),
        [(vec!["a", "n1", "n2", "b"], Some(0))]
    );
}

#[test]
fn born_and_batch_tiles_come_from_the_tree() {
    let whole = Part::node(
        "u",
        vec![
            Part::leaf("y", 3),
            Part::node("x", leaves(&[("x1", 3), ("x2", 3), ("x3", 2)])),
        ],
    );
    let born = whole.born(5, &["x1", "x2", "x3", "y"]);
    let shapes: Vec<(Vec<Key>, Key)> = born
        .into_iter()
        .map(|tile| (tile.parts().to_vec(), *tile.bound()))
        .collect();
    assert_eq!(
        shapes,
        [(vec!["y"], "u"), (vec!["x1"], "x"), (vec!["x2", "x3"], "x"),]
    );
    let batch = whole.batch("x");
    assert_eq!(batch.parts(), &["x"]);
    assert_eq!(*batch.bound(), "u");
}

#[test]
fn a_hole_between_settled_parts_joins_only_when_the_tile_still_fits() {
    // Bridging `n` into `[a, b]` would reach 9 > 7, so the standing tile stops at `a`.
    let whole = Part::node("u", leaves(&[("a", 3), ("n", 3), ("b", 3)]));
    let tiles = [settled(&whole, &["a", "b"])];
    assert_eq!(
        cut(&whole, 7, &tiles),
        [(vec!["a"], Some(0)), (vec!["n", "b"], None)]
    );
    // Bridging `h` into `[a, b, c]` leaves room for `b` (total 6 <= 7) but not `c` (total 8 > 7).
    let whole = Part::node("u", leaves(&[("a", 2), ("h", 2), ("b", 2), ("c", 2)]));
    let tiles = [settled(&whole, &["a", "b", "c"])];
    assert_eq!(
        cut(&whole, 7, &tiles),
        [(vec!["a", "h", "b"], Some(0)), (vec!["c"], None)]
    );
}

#[test]
fn sized_recomputes_tree_sizes_and_leaves_lists_named_subtrees_in_order() {
    let x = Part::node("x", leaves(&[("x1", 2), ("x2", 2)]));
    let whole = Part::node("u", vec![Part::leaf("a", 1), x, Part::leaf("b", 1)]);
    assert_eq!(whole.leaves(&["b", "x", "x1"]), ["x1", "x2", "b"]);
    let resized = whole.sized(&|key| (*key == "x2").then_some(5));
    // With x2 resized to 5, x totals 7 > 5 so x splits while a + x1 pack together.
    assert_eq!(
        cut(&resized, 5, &[]),
        [
            (vec!["a", "x1"], None),
            (vec!["x2"], None),
            (vec!["b"], None)
        ]
    );
}

#[test]
fn empty_tree_yields_no_tiles_and_single_root_leaf_binds_to_itself() {
    let empty = Part::node("u", Vec::new());
    assert!(empty.cut::<Tile<Key>>(10, []).is_empty());

    let single = Part::leaf("u", 5);
    let cuts = single.cut::<Tile<Key>>(3, []);
    assert_eq!(cuts.len(), 1);
    let (tile, goes_on) = cuts.into_iter().next().unwrap().into_parts();
    assert_eq!(tile.parts(), &["u"]);
    assert_eq!(*tile.bound(), "u");
    assert!(goes_on.is_none());
}

#[test]
fn a_settled_tile_that_names_a_part_and_one_above_it_weighs_its_leaves_once() {
    let whole = Part::node(
        "u",
        vec![
            Part::node("g", leaves(&[("a", 2), ("b", 2)])),
            Part::leaf("c", 1),
            Part::leaf("d", 2),
        ],
    );
    // Cut again, the tile would take `c` and leave `d` alone.
    assert_eq!(
        cut(&whole, 5, &[settled(&whole, &["b", "g"])]),
        [(vec!["g"], Some(0)), (vec!["c", "d"], None)]
    );
}

#[test]
fn gap_join_prefers_preceding_tile_and_recut_ties_go_to_earliest_run() {
    // Gap `n` fits in either `[a]` or `[b]`; the tile before the gap takes it.
    let whole = Part::node("u", leaves(&[("a", 2), ("n", 2), ("b", 2)]));
    let tiles = [settled(&whole, &["a"]), settled(&whole, &["b"])];
    assert_eq!(
        cut(&whole, 5, &tiles),
        [(vec!["a", "n"], Some(0)), (vec!["b"], Some(1))]
    );

    // Recut `[a, b]` splits into `[a]` and `[b]` with equal 1-leaf overlap; earliest run wins.
    let whole = Part::node("u", leaves(&[("a", 3), ("b", 3)]));
    let tiles = [settled(&whole, &["a", "b"])];
    assert_eq!(
        cut(&whole, 4, &tiles),
        [(vec!["a"], Some(0)), (vec!["b"], None)]
    );
}

#[test]
fn first_standing_tile_wins_overlapping_leaves_and_born_handles_oversized_and_unknown_keys() {
    let whole = Part::node("u", leaves(&[("a", 2), ("b", 2), ("c", 2)]));
    let tiles = [settled(&whole, &["a", "b"]), settled(&whole, &["b", "c"])];
    assert_eq!(
        cut(&whole, 5, &tiles),
        [(vec!["a", "b"], Some(0)), (vec!["c"], Some(1))]
    );

    let whole = Part::node("u", leaves(&[("a", 2), ("big", 9), ("b", 2)]));
    let born = whole.born(5, &["missing", "big", "a", "b"]);
    let parts: Vec<Vec<Key>> = born.iter().map(|t| t.parts().to_vec()).collect();
    assert_eq!(parts, [vec!["a"], vec!["big"], vec!["b"]]);
}

#[test]
fn cross_bound_gap_clamps_to_each_adjacent_tiles_bound() {
    // Gap spans two separate bounds `g1` (`b`) and `g2` (`c`).
    // Preceding tile `[a]` (bound `g1`) clamps and absorbs `[b]`; following tile `[d]` (bound `g2`)
    // clamps and absorbs `[c]`, leaving no orphan gap.
    let g1 = Part::node("g1", leaves(&[("a", 2), ("b", 2)]));
    let g2 = Part::node("g2", leaves(&[("c", 2), ("d", 2)]));
    let tiles = [
        Tile::under(g1.root(), vec!["a"]),
        Tile::under(g2.root(), vec!["d"]),
    ];
    let whole = Part::node("root", vec![g1, g2]);
    assert_eq!(
        cut(&whole, 5, &tiles),
        [(vec!["a", "b"], Some(0)), (vec!["c", "d"], Some(1))]
    );
}

fn make_ties_tree(core_group: Part<Key>, extra_tail: Vec<Part<Key>>) -> Part<Key> {
    let mut ties_children = vec![
        Part::leaf("src/ties/paths.rs", 1),
        Part::leaf("src/ties/placed.rs", 1),
        Part::leaf("src/ties/stamp.rs", 1),
        core_group,
    ];
    ties_children.extend(extra_tail);
    ties_children.push(Part::leaf("src/ties/mod.rs", 1));
    Part::node(
        "root",
        vec![
            Part::leaf("Cargo.toml", 1),
            Part::leaf("src/codes.rs", 1),
            Part::leaf("src/error.rs", 1),
            Part::leaf("src/role.rs", 1),
            Part::leaf("src/declared.rs", 1),
            Part::node("branch:src/ties", ties_children),
            Part::leaf("src/follow.rs", 1),
            Part::leaf("src/lib.rs", 1),
        ],
    )
}

#[test]
fn hierarchical_branch_with_core_cluster_packs_cohesively_and_preserves_standing_tiles() {
    // Models a 16-module crate like fair-ties with ROOM = 8 using a transparent packing group
    // (`Part::group`) that keeps cohesive siblings together on fresh cut without persisting an
    // ephemeral key into `Tile.parts()` or `Tile.bound()`.
    let whole = make_ties_tree(
        Part::group(
            "ephemeral-group-never-persisted",
            leaves(&[
                ("src/ties/row.rs", 1),
                ("src/ties/table.rs", 1),
                ("src/ties/merge.rs", 1),
            ]),
        ),
        leaves(&[
            ("src/ties/write.rs", 1),
            ("src/ties/at.rs", 1),
            ("src/ties/resolve.rs", 1),
        ]),
    );

    let first_cut: Vec<Tile<Key>> = whole
        .cut::<Tile<Key>>(8, [])
        .into_iter()
        .map(|c| c.into_parts().0)
        .collect();
    assert!(
        first_cut.len() >= 2,
        "16-module crate must cut into multiple tiles at ROOM=8: {first_cut:?}"
    );
    for tile in &first_cut {
        let leaf_count = whole.leaves(tile.parts()).len();
        assert!(leaf_count <= 8, "every tile must respect ROOM=8: {tile:?}");
        assert!(
            !tile.parts().contains(&"ephemeral-group-never-persisted")
                && *tile.bound() != "ephemeral-group-never-persisted",
            "transparent packing group must never persist into Tile.parts() or Tile.bound(): {tile:?}"
        );
    }
    let tile_of = |leaf: Key| -> usize {
        first_cut
            .iter()
            .position(|t| whole.leaves(t.parts()).contains(&leaf))
            .expect("leaf present")
    };
    assert_eq!(tile_of("src/ties/row.rs"), tile_of("src/ties/table.rs"));
    assert_eq!(tile_of("src/ties/row.rs"), tile_of("src/ties/merge.rs"));
    assert_eq!(
        whole
            .leaves(first_cut.last().expect("last tile").parts())
            .last(),
        Some(&"src/lib.rs"),
        "src/lib.rs must be strictly last"
    );

    // Determinism: repeating the cut produces byte-for-byte identical tiles.
    let repeat_cut: Vec<Tile<Key>> = whole
        .cut::<Tile<Key>>(8, [])
        .into_iter()
        .map(|c| c.into_parts().0)
        .collect();
    assert_eq!(first_cut, repeat_cut);

    // Standing-tile stability when a sibling import shifts the group's membership / min leaf
    // or dissolves the transparent group completely: every settled tile preserves its `goes_on`.
    let assert_standing = |tree: &Part<Key>, label: &str| {
        let recut = cut(tree, 8, &first_cut);
        assert_eq!(recut.len(), first_cut.len(), "{label}: {recut:?}");
        for (idx, (_, goes_on)) in recut.iter().enumerate() {
            assert_eq!(
                *goes_on,
                Some(idx),
                "{label} must preserve standing tile {idx}: {recut:?}"
            );
        }
    };
    let shifted_group = make_ties_tree(
        Part::group(
            "shifted-ephemeral-group",
            leaves(&[
                ("src/ties/at.rs", 1),
                ("src/ties/row.rs", 1),
                ("src/ties/table.rs", 1),
                ("src/ties/merge.rs", 1),
            ]),
        ),
        leaves(&[("src/ties/write.rs", 1), ("src/ties/resolve.rs", 1)]),
    );
    assert_standing(&shifted_group, "shifting transparent group min leaf");

    let dissolved = make_ties_tree(
        Part::leaf("src/ties/row.rs", 1),
        leaves(&[
            ("src/ties/table.rs", 1),
            ("src/ties/merge.rs", 1),
            ("src/ties/write.rs", 1),
            ("src/ties/at.rs", 1),
            ("src/ties/resolve.rs", 1),
        ]),
    );
    assert_standing(&dissolved, "dissolving transparent group");
}
