//! Revision resolution, folds, stamps, queries, and table editing tests.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use fair_base::{NodeKey, RepoDir, ShortHash, StatedAt, TiedNode, Word as _};
use fair_code::{CodeFiles, CodeLanguage, ItemKey, Symbol};
use fair_ties::{
    CodeAt, CodeRole, DocPlace, FileAt, Recorder, ResolvedRow, Tie, TieRole, TieRows as _,
    TiedParts, TiesAt, TiesEditing, codes::TiesCode,
};

use crate::common::{
    Check, DELIVERABLE, FaultyFiles, MANIFEST, World, at, carries, cell, dir, files, host, key,
    lib_path, line, moves_between, nine_nodes, path, rel, standing, with_manifest,
};

#[test]
fn folders_unplaced_deliverables_and_no_code_resolution() -> Check {
    let mut held = files();
    held.push(("verify/probe.txt", "ok\n".to_owned()));
    let lines = [
        host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
        host("aaaaaaa2", "carries", "src/lib.rs", "gone_fn"),
        "aaaaaaa3\tddddddd1:probe.txt\t\tverifies\thost".to_owned(),
        "aaaaaaa4\tddddddd2:src/x.rs\t\tcarries\thost".to_owned(),
        format!("aaaaaaa5\t{DELIVERABLE}\t\tnone\thost"),
        "aaaaaaa6\tddddddd3\t\tnone\thost".to_owned(),
        host("aaaaaaa7", "carries", "src/lib.rs", ""),
        "aaaaaaa8\tcccccccc:Intro\t\tpage\thost".to_owned(),
    ];
    let mut world = World::new(&held, &lines, &nine_nodes())?;
    world.unplaced.insert(key("ddddddd2")?);
    let previous = BTreeMap::from([(key("ddddddd1")?, dir("old/")?)]);
    let folders: BTreeMap<NodeKey, RepoDir> =
        [(key("ddddddd1")?, dir("verify/")?)].into_iter().collect();
    let ties = TiesAt::read(world.parts().with_folders(&previous).with_folders(&folders))
        .map_err(|_| "revision with folders reads")?;

    // Standing code resolves; verifies resolves in plain folder with path() and no code_path().
    let carry = ties.of_node(key("aaaaaaa1")?).next().ok_or("carry")?;
    assert!(carry.fallen().is_none() && carry.hash().is_some());
    assert_eq!(carry.code_path(), Some(&lib_path()?));
    assert!(carry.item().is_some());
    assert_ne!(carry.facts().ok_or("carry facts")?.to_string(), "");

    let whole_row = ties.of_node(key("aaaaaaa7")?).next().ok_or("whole")?;
    assert!(whole_row.item().is_none());
    assert_ne!(whole_row.facts().ok_or("whole facts")?.to_string(), "");
    assert_eq!(ties.of_deliverable(key(DELIVERABLE)?).count(), 4);
    assert_eq!(
        ties.pages_of(key("cccccccc")?)
            .map(|(n, h)| (n, h.clone()))
            .collect::<Vec<_>>(),
        vec![(key("aaaaaaa8")?, cell("Intro")?)]
    );
    let standing_page = ties.of_node(key("aaaaaaa8")?).next().ok_or("page")?;
    assert!(standing_page.fallen().is_none());
    assert_eq!(standing_page.path(), Some(&path("docs/c.md")?));

    let verifies: Vec<_> = ties.verifies_of(key("ddddddd1")?).collect();
    assert_eq!(verifies.len(), 1);
    assert!(verifies[0].fallen().is_none());
    assert_eq!(verifies[0].path(), Some(&path("verify/probe.txt")?));
    assert_eq!(verifies[0].code_path(), None);

    // Unplaced broken deliverable falls silently without emitting a finding.
    let broken = ties.of_node(key("aaaaaaa4")?).next().ok_or("broken")?;
    assert_ne!(broken.fallen().ok_or("broken fallen")?.to_string(), "");
    assert_ne!(broken.facts().ok_or("broken facts")?.to_string(), "");

    // no_code stands only for an existing deliverable.
    let present_none = ties
        .of_node(key("aaaaaaa5")?)
        .next()
        .ok_or("present_none")?;
    let missing_none = ties
        .of_node(key("aaaaaaa6")?)
        .next()
        .ok_or("missing_none")?;
    assert!(present_none.fallen().is_none() && present_none.facts().is_none());
    assert!(missing_none.fallen().is_some());
    assert!(missing_none.is_gone() && !carry.is_gone() && !broken.is_gone());

    // Only the gone item and missing deliverable emit TiesCode::Gone findings (not broken).
    let findings = ties.findings();
    assert_eq!(findings.len(), 2);
    let mut finding_lines = Vec::new();
    for finding in findings {
        let (code, loc, _, words) = finding.into_parts();
        assert_eq!(code, TiesCode::Gone.declared());
        assert!(!words.text().is_empty());
        if let StatedAt::At(at_loc) = loc {
            finding_lines.push(at_loc.line.map(NonZeroU32::get));
        }
    }
    assert_eq!(finding_lines, vec![Some(3), Some(7)]);

    assert_missing_target_paths(&held)
}

fn assert_missing_target_paths(held: &[(&str, String)]) -> Check {
    // Missing code/page files return path() == None; missing verifies and missing-node rows keep path();
    // with_folders overrides deliverables for verifies.
    let mut missing_world = World::new(
        held,
        &[
            host("aaaaaaa1", "carries", "src/missing.rs", ""),
            "aaaaaaa2\tddddddd1:missing.txt\t\tverifies\thost".to_owned(),
            host("ffffffff", "carries", "src/lib.rs", "alpha"),
            "aaaaaaa3\tcccccccc:Intro\t\tpage\thost".to_owned(),
            "aaaaaaa4\teeeeeeee:Intro\t\tpage\thost".to_owned(),
            format!("aaaaaaa5\t{DELIVERABLE}:probe.txt\t\tverifies\thost"),
        ],
        &nine_nodes(),
    )?;
    missing_world
        .pages
        .insert(key("cccccccc")?, path("docs/missing.md")?);
    let override_folders = BTreeMap::from([
        (key("ddddddd1")?, dir("verify/")?),
        (key(DELIVERABLE)?, dir("verify/")?),
    ]);
    let missing_ties = TiesAt::read(missing_world.parts().with_folders(&override_folders))
        .map_err(|_| "missing revision reads")?;
    let missing_code = missing_ties
        .of_node(key("aaaaaaa1")?)
        .next()
        .ok_or("missing code")?;
    assert!(missing_code.fallen().is_some() && missing_code.path().is_none());
    let missing_ver = missing_ties
        .of_node(key("aaaaaaa2")?)
        .next()
        .ok_or("missing verifies")?;
    assert!(missing_ver.fallen().is_some());
    assert_eq!(missing_ver.path(), Some(&path("verify/missing.txt")?));
    let absent_node = missing_ties
        .of_node(key("ffffffff")?)
        .next()
        .ok_or("missing node")?;
    assert!(absent_node.fallen().is_some());
    assert_eq!(absent_node.path(), Some(&lib_path()?));
    let missing_page_file = missing_ties
        .of_node(key("aaaaaaa3")?)
        .next()
        .ok_or("missing page file")?;
    assert!(missing_page_file.fallen().is_some() && missing_page_file.path().is_none());
    let missing_page_deliv = missing_ties
        .of_node(key("aaaaaaa4")?)
        .next()
        .ok_or("missing page deliv")?;
    assert!(missing_page_deliv.fallen().is_some() && missing_page_deliv.path().is_none());
    let overridden_ver = missing_ties
        .of_node(key("aaaaaaa5")?)
        .next()
        .ok_or("overridden verifies")?;
    assert!(overridden_ver.fallen().is_none());
    assert_eq!(overridden_ver.path(), Some(&path("verify/probe.txt")?));
    Ok(())
}

#[test]
fn a_page_row_stands_only_while_its_heading_does() -> Check {
    let page = "# Guide\n\n## Handling `retries`\n\ntext\n\n```\n## In a fence\n```\n";
    let row = |node: &str, place: &str| format!("{node}\tcccccccc:{place}\t\tpage\thost");
    let gone_in = |world: &World, folders: &BTreeMap<NodeKey, RepoDir>| {
        let ties = TiesAt::read(world.parts().with_folders(folders))
            .map_err(|_| "a revision of pages reads")?;
        let mut gone = Vec::new();
        for node in nine_nodes() {
            for row in ties.of_node(key(&node)?) {
                gone.extend((row.fallen()).map(|why| (row.path().cloned(), why.to_string())));
            }
        }
        assert_eq!(ties.findings().len(), gone.len());
        Ok::<_, &'static str>(gone)
    };

    let single = World::new(
        &[("docs/c.md", page.to_owned())],
        &[
            row("aaaaaaa1", "Guide"),
            row("aaaaaaa2", "Handling `retries`"),
            row("aaaaaaa3", "In a fence"),
            row("aaaaaaa4", "Retries"),
        ],
        &nine_nodes(),
    )?;
    let gone = |heading: &str| {
        let text = format!("the page of the deliverable `cccccccc` has no heading `{heading}`");
        Ok::<_, &'static str>((Some(path("docs/c.md")?), text))
    };
    assert_eq!(
        gone_in(&single, &BTreeMap::new())?,
        vec![gone("In a fence")?, gone("Retries")?]
    );

    // In a folder of pages, the heading counts in the page that the row names.
    let folder = World::new(
        &[
            ("docs/c.md", "# Index\n".to_owned()),
            ("docs/life.md", page.to_owned()),
        ],
        &[
            row("aaaaaaa1", "c.md#Index"),
            row("aaaaaaa2", "life.md#Guide"),
            row("aaaaaaa3", "life.md#Index"),
            row("aaaaaaa4", "none.md#Guide"),
            row("aaaaaaa5", "Guide"),
        ],
        &nine_nodes(),
    )?;
    let folders = BTreeMap::from([(key("cccccccc")?, dir("docs/")?)]);
    assert_eq!(
        gone_in(&folder, &folders)?,
        vec![
            gone("life.md#Index")?,
            gone("none.md#Guide")?,
            gone("Guide")?
        ]
    );
    Ok(())
}

#[test]
fn a_place_on_a_page_reads_back_as_it_was_written() -> Check {
    for (cell_text, is_folder) in [
        ("Handling retries", false),
        ("concepts/lifecycle.md#Job states", true),
    ] {
        let written = cell(cell_text)?;
        let place = DocPlace::parse(&written, is_folder).ok_or("a place")?;
        assert_eq!(place.to_cell(), Some(written));
    }
    assert_eq!(DocPlace::parse(&cell("Job states")?, true), None);
    Ok(())
}

#[test]
fn rows_asked_alone_stand_as_they_do_among_all_and_read_no_file_of_the_others() -> Check {
    let world = standing()?;
    let all = world.read()?;
    let nodes: BTreeSet<NodeKey> = (world.table.rows()).filter_map(Tie::node).collect();
    assert!(nodes.len() > 3);
    for node in &nodes {
        let some = TiesAt::read_where(world.parts(), |tie, _| tie.node() == Some(*node))
            .map_err(|_| "the rows of one node read")?;
        let of = |ties: &TiesAt| format!("{:?}", ties.of_node(*node).collect::<Vec<_>>());
        assert_eq!(of(&some), of(&all), "{node}");
        for other in &nodes {
            assert_eq!(some.fold(*other), all.fold(*other), "{other}");
            assert_eq!(some.of_node(*other).count() > 0, other == node, "{other}");
        }
    }

    let one = host("aaaaaaa1", "carries", "src/lib.rs", "alpha");
    let other = host("aaaaaaa2", "carries", "src/other.rs", "beta");
    let mut held = files();
    held.push(("crates/x/src/other.rs", "pub fn beta() {}\n".to_owned()));
    let node = key("aaaaaaa1")?;
    let mut calls = Vec::new();
    for lines in [vec![one.clone()], vec![one, other]] {
        let world = World::new(&held, &lines, &nine_nodes())?;
        TiesAt::read_where(world.parts(), |tie, _| tie.node() == Some(node))
            .map_err(|_| "the rows of one node read")?;
        calls.push(world.calls.load(Ordering::Relaxed));
    }
    assert!(calls[0] > 0 && calls[0] == calls[1], "{calls:?}");

    // A `verifies` row lies in its own deliverable's folder, here inside the crate's.
    let lines = [
        host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
        "aaaaaaa3\tddddddd1:lib.rs\t\tverifies\thost".to_owned(),
    ];
    let world = World::new(&files(), &lines, &nine_nodes())?;
    let folders = BTreeMap::from([(key("ddddddd1")?, dir("crates/x/src/")?)]);
    let parts = || world.parts().with_folders(&folders);
    let lib = lib_path()?;
    let whole_file = at("src/lib.rs", None)?;
    let of = |ties: TiesAt| format!("{:?}", ties.of_code(&whole_file).collect::<Vec<_>>());
    let all = TiesAt::read(parts()).map_err(|_| "every row reads")?;
    assert_eq!(all.of_code(&whole_file).count(), 2);
    let some = TiesAt::read_where(parts(), |_, path| path == Some(&lib))
        .map_err(|_| "the rows of one file read")?;
    assert_eq!(of(some), of(all));
    Ok(())
}

#[test]
fn file_faults_fall_rows_while_hard_io_fails_read_and_move() -> Check {
    let base_lines = [host("aaaaaaa1", "carries", "src/lib.rs", "alpha")];
    let base = World::new(&[], &base_lines, &nine_nodes())?;
    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revisions it reads"
    )]
    let read_with = |of_the_files: bool| {
        let reading = CodeFiles::new(Arc::new(FaultyFiles { of_the_files }));
        let parts = TiedParts::new(
            &base.table,
            &reading,
            &base.nodes,
            &base.deliverables,
            &base.pages,
            &base.unplaced,
        );
        TiesAt::read(parts)
    };
    let fallen = read_with(true).map_err(|_| "file-level fault resolves as fallen")?;
    let row = fallen.of_node(key("aaaaaaa1")?).next().ok_or("row")?;
    assert!(row.fallen().is_some());
    assert!(read_with(false).is_err());

    let prior = with_manifest(&[("crates/x/src/lib.rs", "pub fn alpha() {}\n")]);
    let after = with_manifest(&[("crates/x/src/moved.rs", "pub fn alpha() {}\n")]);
    let moves = moves_between(
        &World::new(&prior, &base_lines, &nine_nodes())?,
        &World::new(&after, &base_lines, &nine_nodes())?,
        &[("crates/x/src/lib.rs", "crates/x/src/moved.rs")],
        &["crates/x/src/moved.rs"],
    )?;
    assert!(moves.has_moved());
    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revisions it edits"
    )]
    let move_with = |of_the_files: bool| {
        let reading = CodeFiles::new(Arc::new(FaultyFiles { of_the_files }));
        let parts = TiedParts::new(
            &base.table,
            &reading,
            &base.nodes,
            &base.deliverables,
            &base.pages,
            &base.unplaced,
        );
        let mut editing = TiesEditing::over(parts);
        editing
            .move_rows(&moves)
            .map(|()| editing.table().is_some())
    };
    assert!(matches!(move_with(true), Ok(false)));
    assert!(move_with(false).is_err());

    // Hard IO faults also propagate on missing-node rows, `tie`, and `restamp`.
    let missing_node_world = World::new(
        &[],
        &[host("ffffffff", "carries", "src/lib.rs", "alpha")],
        &nine_nodes(),
    )?;
    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revisions it reads"
    )]
    let faulty_reading = CodeFiles::new(Arc::new(FaultyFiles {
        of_the_files: false,
    }));
    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revisions it reads"
    )]
    let missing_node_parts = TiedParts::new(
        &missing_node_world.table,
        &faulty_reading,
        &missing_node_world.nodes,
        &missing_node_world.deliverables,
        &missing_node_world.pages,
        &missing_node_world.unplaced,
    );
    assert!(TiesAt::read(missing_node_parts).is_err());

    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revisions it edits"
    )]
    let faulty_parts = TiedParts::new(
        &base.table,
        &faulty_reading,
        &base.nodes,
        &base.deliverables,
        &base.pages,
        &base.unplaced,
    );
    let mut faulty_edit = TiesEditing::over(faulty_parts);
    assert!(
        faulty_edit
            .tie(carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?)
            .is_err()
    );
    assert!(faulty_edit.restamp(&BTreeMap::new()).is_err());
    Ok(())
}

#[test]
fn shown_in_compares_item_hash_and_rejects_fallen_or_missing() -> Check {
    // Unstamped row shows nothing; fallen stamped row shows nothing.
    let unstamped = World::new(
        &files(),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            line(
                "aaaaaaa2",
                "carries",
                "src/lib.rs",
                "gone_fn",
                "host\t00000000.00000000",
            ),
        ],
        &nine_nodes(),
    )?;
    let ties = unstamped.read()?;
    let lib = unstamped.reading.read(&lib_path()?).map_err(|_| "reads")?;
    let r1 = ties.of_node(key("aaaaaaa1")?).next().ok_or("r1")?;
    let alpha_hash = r1.hash().ok_or("alpha hash")?;
    assert!(!r1.shown_in(lib));
    let r2 = ties.of_node(key("aaaaaaa2")?).next().ok_or("r2")?;
    assert!(r2.fallen().is_some());
    assert!(!r2.shown_in(lib));
    assert!(!r2.shown_in(None));

    // Stale item stamp returns true; current item stamp returns false even when an unrelated
    // function in the same file changes (comparing item hash, not whole-file hash).
    let stamped_line = line(
        "aaaaaaa1",
        "carries",
        "src/lib.rs",
        "alpha",
        &format!("host\t00000000.{}", alpha_hash.word()),
    );
    let current = World::new(&files(), std::slice::from_ref(&stamped_line), &nine_nodes())?;
    let cur_ties = current.read()?;
    let cur_row = cur_ties.of_node(key("aaaaaaa1")?).next().ok_or("cur")?;
    let mut edited_files = files();
    edited_files[1].1 =
        "pub fn alpha() {}\n\npub fn beta() { let _ = 1; }\n\npub fn gamma() {}\n".to_owned();
    let edited_world = World::new(&edited_files, &[stamped_line], &nine_nodes())?;
    let edited_lib = edited_world
        .reading
        .read(&lib_path()?)
        .map_err(|_| "reads")?;
    assert!(!cur_row.shown_in(edited_lib));

    let stale = World::new(
        &files(),
        &[line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "alpha",
            "host\t00000000.00000000",
        )],
        &nine_nodes(),
    )?;
    let stale_ties = stale.read()?;
    let stale_row = stale_ties.of_node(key("aaaaaaa1")?).next().ok_or("stale")?;
    let stale_lib = stale.reading.read(&lib_path()?).map_err(|_| "reads")?;
    assert!(stale_row.shown_in(stale_lib));
    assert!(!stale_row.shown_in(None));
    let other_file = stale
        .reading
        .read(&path("crates/x/src/other.rs")?)
        .map_err(|_| "reads other")?;
    assert!(!stale_row.shown_in(other_file));

    // Whole-file stamped rows compare whole-file hash directly.
    let whole_seed = World::new(
        &files(),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "")],
        &nine_nodes(),
    )?;
    let whole_hash = whole_seed
        .read()?
        .of_node(key("aaaaaaa1")?)
        .next()
        .and_then(|r| r.hash())
        .ok_or("whole hash")?;
    let whole_stamped = World::new(
        &files(),
        &[line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "",
            &format!("host\t00000000.{}", whole_hash.word()),
        )],
        &nine_nodes(),
    )?;
    let whole_ties = whole_stamped.read()?;
    let whole_row = whole_ties
        .of_node(key("aaaaaaa1")?)
        .next()
        .ok_or("whole row")?;
    assert!(!whole_row.shown_in(stale_lib));
    assert!(whole_row.shown_in(edited_lib));
    Ok(())
}

#[test]
fn stamps_lag_only_while_standing_and_tests_never_hide_lagging_carries() -> Check {
    let node = key("aaaaaaa1")?;
    let seed = standing()?;
    let fold = seed.read()?.fold(node).ok_or("fold")?;
    let lines = [
        line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "alpha",
            "host\t00000000.12345678",
        ),
        line(
            "aaaaaaa1",
            "tests",
            "src/other.rs",
            "elsewhere",
            &format!("worker\t{}.12345678\trelied_on: alpha", fold.word()),
        ),
        // A fallen stamped row must never report lags().
        line(
            "aaaaaaa2",
            "carries",
            "src/lib.rs",
            "gone_fn",
            "host\t00000000.12345678",
        ),
    ];
    let world = World::new(&files(), &lines, &nine_nodes())?;
    let ties = world.read()?;
    assert!(
        ties.of_node(node).any(|r| r.tie().role().tests()
            && r.stamp().is_some()
            && r.hash().is_some()
            && !r.lags())
    );
    assert_eq!(
        ties.unshown(key(DELIVERABLE)?, &rel("src/lib.rs")?),
        BTreeSet::from([node])
    );
    let fallen_stamped = ties.of_node(key("aaaaaaa2")?).next().ok_or("fallen")?;
    assert!(fallen_stamped.fallen().is_some());
    assert!(!fallen_stamped.lags());

    // code_shown hashes all standing stamped rows of a node, changing if any row is added or omitted.
    let two_ties = World::new(
        &files(),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            host("aaaaaaa1", "carries", "src/lib.rs", "beta"),
        ],
        &nine_nodes(),
    )?
    .read()?;
    let two_shown = two_ties.code_shown(node).ok_or("two code_shown")?;
    let hex = two_shown.word().to_string();
    assert_eq!(hex.len(), 8);
    assert_eq!(hex, hex.to_lowercase());
    assert_eq!(two_ties.code_shown(key("aaaaaaa9")?), None);
    let alpha_only = World::new(
        &files(),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "alpha")],
        &nine_nodes(),
    )?
    .read()?;
    let beta_only = World::new(
        &files(),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "beta")],
        &nine_nodes(),
    )?
    .read()?;
    assert_ne!(Some(two_shown), alpha_only.code_shown(node));
    assert_ne!(Some(two_shown), beta_only.code_shown(node));
    Ok(())
}

#[test]
fn every_lagging_test_row_of_a_node_settles_only_by_its_own_current_sibling() -> Check {
    let (node, other) = (key("aaaaaaa1")?, key("aaaaaaa2")?);
    let lagging = |node: &str, item: &str| {
        line(
            node,
            "tests",
            "src/lib.rs",
            item,
            "worker\t00000000.12345678\trelied_on: alpha",
        )
    };
    let mut lines = vec![
        lagging("aaaaaaa1", "alpha"),
        lagging("aaaaaaa1", "beta"),
        lagging("aaaaaaa1", "gamma"),
        lagging("aaaaaaa2", "alpha"),
    ];
    let alone = World::new(&files(), &lines, &nine_nodes())?.read()?;
    assert_eq!(alone.of_node(node).filter(ResolvedRow::lags).count(), 3);
    assert_eq!(
        alone.unshown(key(DELIVERABLE)?, &rel("src/lib.rs")?),
        BTreeSet::from([node, other])
    );

    let fold = alone.fold(node).ok_or("fold")?;
    lines.push(line(
        "aaaaaaa1",
        "tests",
        "src/other.rs",
        "elsewhere",
        &format!("worker\t{}.12345678\trelied_on: alpha", fold.word()),
    ));
    let beside = World::new(&files(), &lines, &nine_nodes())?.read()?;
    assert_eq!(beside.of_node(node).filter(ResolvedRow::lags).count(), 3);
    assert_eq!(
        beside.unshown(key(DELIVERABLE)?, &rel("src/lib.rs")?),
        BTreeSet::from([other])
    );
    Ok(())
}

#[test]
fn folds_propagate_untied_descendants_stopping_at_tied_ancestor() -> Check {
    let (top, low, high, leaf) = (
        key("aaaaaaa1")?,
        key("aaaaaaa2")?,
        key("aaaaaaa7")?,
        key("aaaaaaa8")?,
    );
    let own = |name: &str, within| TiedNode {
        fingerprint: ShortHash::of(name),
        within,
    };

    // A tied node with no untied descendants keeps its own fingerprint.
    let mut solo = World::new(
        &files(),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "alpha")],
        &["aaaaaaa1".to_owned()],
    )?;
    solo.nodes.insert(top, own("top", None));
    assert_eq!(solo.read()?.fold(top), Some(ShortHash::of("top")));

    // Only nodes with stamped (`carries`/`tests`) rows count as tied; a `page`-only child folds up.
    let mut world = World::new(
        &files(),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            "aaaaaaa7\tcccccccc:Intro\t\tpage\thost".to_owned(),
        ],
        &nine_nodes(),
    )?;
    world.nodes.insert(top, own("top", None));
    world.nodes.insert(low, own("low", Some(top)));
    world.nodes.insert(high, own("high", Some(top)));
    world.nodes.insert(leaf, own("leaf", Some(low)));
    let ties = world.read()?;
    assert_eq!(ties.fold(high), None);
    let fold = ties.fold(top).ok_or("top fold")?;
    assert_ne!(fold, ShortHash::of("top"));
    let hex = fold.word().to_string();
    assert_eq!(hex.len(), 8);
    assert_eq!(hex, hex.to_lowercase());
    // Changing any untied descendant (including deep leaf) changes top's fold.
    for target in [low, high, leaf] {
        let mut bumped = World::new(
            &files(),
            &[
                host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
                "aaaaaaa7\tcccccccc:Intro\t\tpage\thost".to_owned(),
            ],
            &nine_nodes(),
        )?;
        bumped.nodes = world.nodes.clone();
        bumped.nodes.get_mut(&target).ok_or("target")?.fingerprint = ShortHash::of("changed");
        assert_ne!(bumped.read()?.fold(top), Some(fold));
    }

    // Once `low` is also tied, `leaf` propagates only to `low` and stops before `top`.
    let mut shaded = World::new(
        &files(),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            host("aaaaaaa2", "carries", "src/lib.rs", "beta"),
        ],
        &nine_nodes(),
    )?;
    shaded.nodes = world.nodes.clone();
    let before = shaded.read()?;
    assert!(before.fold(top).is_some() && before.fold(low).is_some());
    assert_ne!(before.fold(top), Some(fold));
    shaded.nodes.get_mut(&leaf).ok_or("leaf")?.fingerprint = ShortHash::of("leaf-v2");
    let after = shaded.read()?;
    assert_ne!(before.fold(low), after.fold(low));
    assert_eq!(before.fold(top), after.fold(top));
    Ok(())
}

#[test]
fn item_keys_alternate_spellings_and_fallen_same_member() -> Check {
    let trait_src = "pub trait Store { fn read(&self); }\n\
                     pub struct Disk;\n\
                     impl Store for Disk { fn read(&self) {} }\n\
                     pub struct Thing;\n\
                     impl Thing { pub fn run(&self) {} }\n\
                     pub fn gamma() {}\n";
    let world = World::new(
        &with_manifest(&[("crates/x/src/lib.rs", trait_src)]),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", "<Disk as Store>::read"),
            host("aaaaaaa2", "carries", "src/lib.rs", "Thing::run"),
            host("aaaaaaa3", "carries", "src/lib.rs", "Thing::gone_fn"),
            "aaaaaaa3\t\t\tnone\thost".to_owned(),
            host(".", "none", "src/lib.rs", "Thing::gone_fn"),
        ],
        &nine_nodes(),
    )?;
    let ties = world.read()?;
    let file = world
        .reading
        .read(&lib_path()?)
        .map_err(|_| "reads")?
        .ok_or("lib file")?;
    let impl_read = file
        .find(&cell("<Disk as Store>::read")?)
        .and_then(|item| item.key())
        .ok_or("impl key")?;
    let gamma = file
        .find(&cell("gamma")?)
        .and_then(|item| item.key())
        .ok_or("gamma key")?;
    assert!(ties.ties_item(&impl_read));
    assert!(!ties.ties_item(&gamma));
    assert_eq!(ties.of_item(&impl_read).count(), 1);
    assert_eq!(ties.of_item(&gamma).count(), 0);

    // Rust index edges reach the tied row by ItemKey.
    let index = CodeLanguage::RUST
        .index(&world.reading, &[lib_path()?])
        .map_err(|_| "rust index")?;
    let store_read = ItemKey::new(lib_path()?, "Store::read".parse().map_err(|_| "symbol")?);
    let by_edge: Vec<&Tie> = index
        .referring_items(&store_read)
        .flat_map(|from| ties.of_item(from))
        .map(|row| row.tie())
        .collect();
    assert_eq!(
        by_edge,
        vec![&carries(
            "aaaaaaa1",
            "src/lib.rs",
            Some("<Disk as Store>::read")
        )?]
    );

    // of_code matches whole-file targets, exact cells, fallen cells, and alternate unqualified spellings.
    assert_eq!(ties.of_code(&at("src/lib.rs", None)?).count(), 4);
    assert_eq!(
        ties.of_code(&CodeAt {
            file: FileAt {
                deliverable: key("bbbbbbb9")?,
                path: rel("src/lib.rs")?,
            },
            item: None,
        })
        .count(),
        0
    );
    assert_eq!(ties.of_code(&at("src/lib.rs", Some("run"))?).count(), 1);
    assert_eq!(
        ties.of_code(&at("src/lib.rs", Some("Thing::gone_fn"))?)
            .count(),
        2
    );
    assert_eq!(ties.of_code(&at("src/lib.rs", Some("gamma"))?).count(), 0);
    assert_eq!(
        ties.code_paths_of(key("aaaaaaa1")?).collect::<Vec<_>>(),
        vec![&lib_path()?]
    );
    assert!(ties.nodes_at(&lib_path()?).contains(&key("aaaaaaa2")?));

    // fallen_carries_same_member matches across module prefixes and skips standing/other deliverables.
    let gone: Symbol = "other_mod::Thing::gone_fn".parse().map_err(|_| "symbol")?;
    let kept: Symbol = "Thing::run".parse().map_err(|_| "symbol")?;
    assert_eq!(
        ties.fallen_carries_same_member(key("aaaaaaa3")?, key(DELIVERABLE)?, &gone)
            .collect::<Vec<_>>(),
        vec![&carries("aaaaaaa3", "src/lib.rs", Some("Thing::gone_fn"))?]
    );
    assert_eq!(
        ties.fallen_carries_same_member(key("aaaaaaa2")?, key(DELIVERABLE)?, &kept)
            .count(),
        0
    );
    assert_eq!(
        ties.fallen_carries_same_member(key("aaaaaaa3")?, key("bbbbbbb2")?, &gone)
            .count(),
        0
    );
    Ok(())
}

#[test]
fn tie_tie_ahead_and_untie_preserve_stamps_and_refuse_invalid() -> Check {
    let world = standing()?;
    let mut editing = TiesEditing::over(world.parts());
    assert!(editing.table().is_none());

    // Re-tying an existing row is a no-op; standing code ties; fallen code is refused.
    let held = carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?;
    assert!(matches!(editing.tie(held.clone()), Ok(Ok(()))));
    assert!(editing.table().is_none());

    let good = carries("aaaaaaa1", "src/lib.rs", Some("beta"))?;
    assert!(matches!(editing.tie(good.clone()), Ok(Ok(()))));
    assert_eq!(editing.of_node(key("aaaaaaa1")?).count(), 2);
    assert!(editing.table().ok_or("table")?.rows().any(|r| r == &good));

    let lost = carries("aaaaaaa8", "src/lib.rs", Some("no_such_fn"))?;
    assert!(matches!(editing.tie(lost.clone()), Ok(Err(_))));
    assert!(!editing.rows().any(|r| r == &lost));

    // Untying removes once, drops the row from of_node, and ignores repeat or absent rows.
    assert!(editing.untie(&held));
    assert_eq!(editing.of_node(key("aaaaaaa1")?).count(), 1);
    assert!(!editing.untie(&held));
    assert!(!editing.untie(&carries("aaaaaaa7", "src/lib.rs", Some("beta"))?));

    // Re-tying the same code with a new recorder or reason preserves its existing stamp.
    let stamped_world = World::new(
        &files(),
        &[line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "alpha",
            "host\t00001111.00002222",
        )],
        &nine_nodes(),
    )?;
    let mut retie = TiesEditing::over(stamped_world.parts());
    let retied = Tie::code(
        key("aaaaaaa1")?,
        CodeRole::CARRIES,
        at("src/lib.rs", Some("alpha"))?,
        Recorder::Worker,
        Some(cell("updated")?),
    );
    assert!(matches!(retie.tie(retied), Ok(Ok(()))));
    let mut retied_world = World::new(&files(), &[], &nine_nodes())?;
    retied_world.table = retie.table().ok_or("retied table")?;
    assert_eq!(
        retied_world
            .read()?
            .of_node(key("aaaaaaa1")?)
            .next()
            .and_then(|r| r.stamp())
            .map(|s| s.word().to_string()),
        Some("00001111.00002222".to_owned())
    );

    // tie_ahead accepts unwritten code for known node/deliverable and refuses unknown ones.
    let fresh_world = standing()?;
    let mut ahead_edit = TiesEditing::over(fresh_world.parts());
    assert!(matches!(
        ahead_edit.tie_ahead(carries("ffffffff", "src/later.rs", Some("x"))?),
        Ok(Err(_))
    ));
    let no_deliv = Tie::code(
        key("aaaaaaa7")?,
        CodeRole::CARRIES,
        CodeAt {
            file: FileAt {
                deliverable: key("bbbbbbb9")?,
                path: rel("src/later.rs")?,
            },
            item: None,
        },
        Recorder::Host,
        None,
    );
    assert!(matches!(ahead_edit.tie_ahead(no_deliv), Ok(Err(_))));
    assert!(ahead_edit.table().is_none());
    let ahead = carries("aaaaaaa7", "src/later.rs", Some("not_yet"))?;
    assert!(matches!(ahead_edit.tie_ahead(ahead.clone()), Ok(Ok(()))));
    assert!(ahead_edit.rows().any(|r| r == &ahead));

    assert_tie_ahead_verifies_and_page_fallback(&fresh_world)
}

fn assert_tie_ahead_verifies_and_page_fallback(fresh_world: &World) -> Check {
    // tie_ahead accepts unwritten verifies rows via with_folders and falls back to tie() for non-code roles.
    let ver_folders = BTreeMap::from([(key("ddddddd1")?, dir("verify/")?)]);
    let mut ver_edit = TiesEditing::over(fresh_world.parts().with_folders(&ver_folders));
    let ver_ahead = Tie::verifies(
        key("aaaaaaa7")?,
        CodeAt {
            file: FileAt {
                deliverable: key("ddddddd1")?,
                path: rel("later.txt")?,
            },
            item: None,
        },
        Recorder::Host,
        None,
    );
    assert!(matches!(ver_edit.tie_ahead(ver_ahead.clone()), Ok(Ok(()))));
    assert!(ver_edit.rows().any(|r| r == &ver_ahead));
    let missing_page_tie = Tie::of(
        Some(key("aaaaaaa7")?),
        TieRole::PAGE,
        Some((
            key("eeeeeeee")?,
            Some(fair_ties::Place::Heading(cell("Missing")?)),
        )),
        None,
        Recorder::Host,
        None,
    )
    .map_err(|_| "page tie")?;
    assert!(matches!(ver_edit.tie_ahead(missing_page_tie), Ok(Err(_))));
    assert_live_editing_views_keep_canonical_order()
}

fn assert_live_editing_views_keep_canonical_order() -> Check {
    // Live TieRows views (rows, of_node, pages_of) merge standing, added, and stamped rows in canonical key order.
    let page = key("cccccccc")?;
    let world = World::new(
        &files(),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            host("aaaaaaa3", "carries", "src/lib.rs", "alpha"),
            "aaaaaaa1\tcccccccc:Intro\t\tpage\thost".to_owned(),
            "aaaaaaa3\tcccccccc:Zebra\t\tpage\thost".to_owned(),
        ],
        &nine_nodes(),
    )?;
    let mut editing = TiesEditing::over(world.parts());
    assert_eq!(editing.restamp(&BTreeMap::new()), Ok(true));
    assert!(matches!(
        editing.tie(carries("aaaaaaa1", "src/lib.rs", Some("beta"))?),
        Ok(Ok(()))
    ));
    assert!(matches!(
        editing.tie(carries("aaaaaaa2", "src/lib.rs", Some("alpha"))?),
        Ok(Ok(()))
    ));
    assert!(editing.place_pages(
        page,
        &[
            (key("aaaaaaa1")?, cell("Intro")?),
            (key("aaaaaaa2")?, cell("Middle")?),
            (key("aaaaaaa3")?, cell("Zebra")?),
        ],
        None,
    ));
    let built = editing.table().ok_or("built table")?;
    let live_rows: Vec<&Tie> = editing.rows().collect();
    let table_rows: Vec<&Tie> = built.rows().collect();
    assert_eq!(live_rows, table_rows);
    let live_node: Vec<(&Tie, &fair_ties::Link)> = editing.of_node(key("aaaaaaa1")?).collect();
    let table_node: Vec<(&Tie, &fair_ties::Link)> = built.of_node(key("aaaaaaa1")?).collect();
    assert_eq!(live_node, table_node);
    let live_pages: Vec<_> = editing.pages_of(page).collect();
    let table_pages: Vec<_> = built.pages_of(page).collect();
    assert_eq!(live_pages, table_pages);
    Ok(())
}

#[test]
fn place_pages_follows_unique_headings_and_keeps_metadata() -> Check {
    assert_ne!(TiesEditing::HEADING_FOLLOW_RULE, "");
    let fresh_world = standing()?;
    let mut page_edit = TiesEditing::over(fresh_world.parts());
    let existing_page = key("cccccccc")?;
    assert!(!page_edit.place_pages(existing_page, &[(key("aaaaaaa6")?, cell("Intro")?)], None));
    assert!(!page_edit.place_pages(
        existing_page,
        &[(key("aaaaaaa6")?, cell("Intr")?)],
        Some(&[cell("Intro")?])
    ));
    assert!(page_edit.table().is_none());

    let page = key("dddddddd")?;
    let placed = [
        (key("aaaaaaa7")?, cell("Setup a")?),
        (key("aaaaaaa8")?, cell("Setup b")?),
    ];
    assert!(page_edit.place_pages(page, &placed, None));
    let headings = [cell("Setup c")?];
    assert!(!page_edit.place_pages(page, &placed, Some(&headings)));
    let mut now: Vec<_> = page_edit
        .pages_of(page)
        .map(|(n, h)| (n, h.clone()))
        .collect();
    now.sort();
    assert_eq!(now, placed.to_vec());

    // Following a renamed heading retains the page row's recorder and reason.
    let noted_page = World::new(
        &files(),
        &["aaaaaaa7\tdddddddd:Setup a\t\tpage\tworker\t\tkept note".to_owned()],
        &nine_nodes(),
    )?;
    let mut follow_page = TiesEditing::over(noted_page.parts());
    assert!(follow_page.place_pages(
        page,
        &[(key("aaaaaaa7")?, cell("Setup a")?)],
        Some(&headings)
    ));
    let followed: Vec<_> = follow_page
        .pages_of(page)
        .map(|(n, h)| (n, h.clone()))
        .collect();
    assert_eq!(followed, vec![(key("aaaaaaa7")?, cell("Setup c")?)]);
    let kept_page = follow_page
        .of_node(key("aaaaaaa7")?)
        .next()
        .ok_or("kept page")?
        .0;
    assert_eq!(kept_page.recorder(), Recorder::Worker);
    assert_eq!(kept_page.reason(), Some(&cell("kept note")?));

    // Prefix fallback follows when edit distance exceeds 1/3 and only one free heading starts with the old text.
    let prefix_heading = cell("Setup c with a much longer expanded suffix")?;
    assert!(follow_page.place_pages(
        page,
        &[(key("aaaaaaa7")?, cell("Setup c")?)],
        Some(std::slice::from_ref(&prefix_heading))
    ));
    assert_eq!(
        follow_page
            .pages_of(page)
            .map(|(n, h)| (n, h.clone()))
            .collect::<Vec<_>>(),
        vec![(key("aaaaaaa7")?, prefix_heading)]
    );
    assert!(follow_page.place_pages(page, &[], None));
    assert_eq!(follow_page.pages_of(page).count(), 0);
    Ok(())
}

fn cap_world(carry: &str, test: &str, rows: &[String]) -> Result<World, &'static str> {
    World::new(
        &[
            ("crates/x/Cargo.toml", MANIFEST.to_owned()),
            ("crates/x/src/lib.rs", carry.to_owned()),
            ("crates/x/tests/cap.rs", test.to_owned()),
        ],
        rows,
        &["aaaaaaa1".to_owned()],
    )
}

#[test]
fn a_stamp_moves_with_nodes_that_say_the_same_and_with_no_other() -> Check {
    let (rule, below) = (key("aaaaaaa1")?, key("aaaaaaa2")?);
    let node = |text: &str, within| TiedNode {
        fingerprint: ShortHash::of(text),
        within,
    };
    let code = "pub fn cap() -> i32 { 4 }";
    let world = |code: &str, table: Option<&fair_ties::TiesTable>, nodes: [&str; 2]| {
        let rows = [host("aaaaaaa1", "carries", "src/lib.rs", "cap")];
        let mut world = cap_world(code, "", &rows)?;
        world.nodes.insert(rule, node(nodes[0], None));
        world.nodes.insert(below, node(nodes[1], Some(rule)));
        if let Some(table) = table {
            world.table = table.clone();
        }
        Ok::<World, &'static str>(world)
    };
    let first = world(code, None, ["rule", "below"])?;
    let mut edit = TiesEditing::over(first.parts());
    assert_eq!(edit.restamp(&BTreeMap::new()), Ok(true));
    let stamped = edit.table().ok_or("a stamped table")?;
    let was = |nodes: &[(NodeKey, &str)]| -> BTreeMap<NodeKey, ShortHash> {
        (nodes
            .iter()
            .map(|(node, text)| (*node, ShortHash::of(text))))
        .collect()
    };
    let lags = |world: &World| -> Result<bool, &'static str> {
        Ok(world.read()?.of_node(rule).any(|row| row.lags()))
    };

    // Both say what they said, and the code changed too: the stamp's node half moves, and the code half still shows the old code.
    let mut both = world(
        "pub fn cap() -> i32 { 3 }",
        Some(&stamped),
        ["rule v2", "below v2"],
    )?;
    assert!(lags(&both)?);
    let mut edit = TiesEditing::over(both.parts());
    assert!(edit.restamp_same(&was(&[(rule, "rule"), (below, "below")]), &stamped));
    let moved = edit.table().ok_or("a moved table")?;
    both.table = moved;
    assert!(!lags(&both)?);
    let items = |world: &World| -> Result<Vec<String>, &'static str> {
        let at = world.read()?;
        let stamps = at.of_node(rule).filter_map(|row| row.stamp());
        Ok(stamps.map(|stamp| stamp.word().to_string()).collect())
    };
    let mut before = first;
    before.table = stamped.clone();
    let (old, new) = (items(&before)?, items(&both)?);
    let half = |stamps: &[String]| stamps[0].split_once('.').map(|(_, item)| item.to_owned());
    assert_ne!(old, new);
    assert_eq!(half(&old), half(&new));

    // One of the two says something else.
    let one = world(code, Some(&stamped), ["rule v2", "below v2"])?;
    assert!(!TiesEditing::over(one.parts()).restamp_same(&was(&[(rule, "rule")]), &stamped));
    // It lagged before, at a text the stamp never showed.
    let lagged = world(code, Some(&stamped), ["rule v3", "below"])?;
    assert!(!TiesEditing::over(lagged.parts()).restamp_same(&was(&[(rule, "rule v2")]), &stamped));
    assert!(!TiesEditing::over(lagged.parts()).restamp_same(&BTreeMap::new(), &stamped));

    // The part gets its first tie, and the node around it stays current, but not where the part's text changed too.
    let part = carries("aaaaaaa2", "src/lib.rs", Some("cap"))?;
    let tied = |nodes: [&str; 2]| -> Result<(World, bool), &'static str> {
        let mut now = world(code, Some(&stamped), nodes)?;
        let mut edit = TiesEditing::over(now.parts());
        assert_eq!(edit.tie(part.clone()), Ok(Ok(())));
        let moved = edit.restamp_same(&BTreeMap::new(), &stamped);
        now.table = edit.table().ok_or("a table with the part's row")?;
        Ok((now, moved))
    };
    let (mut with_part, moved) = tied(["rule", "below"])?;
    assert!(moved);
    assert!(!lags(&with_part)?);
    let (changed, moved) = tied(["rule", "below v2"])?;
    assert!(!moved);
    assert!(lags(&changed)?);

    // The part loses its tie, and the node around it takes in a text nobody compared as its own.
    let held = with_part.table.clone();
    let mut edit = TiesEditing::over(with_part.parts());
    assert!(edit.untie(&part));
    assert!(!edit.restamp_same(&BTreeMap::new(), &held));
    with_part.table = edit.table().ok_or("a table without the part's row")?;
    assert!(lags(&with_part)?);
    Ok(())
}

#[test]
fn restamp_and_changed_test_retains_stamp_when_carry_advances() -> Check {
    let rule = key("aaaaaaa1")?;
    let deliv = key(DELIVERABLE)?;
    let carry_src = "pub fn cap() -> i32 { 4 }";
    let test_src = "#[test] fn check_cap() { assert_eq!(cap(), 4); }";
    let weakened = "#[test] fn check_cap() { assert!(cap() > 0); }";
    let rows = vec![
        host("aaaaaaa1", "carries", "src/lib.rs", "cap"),
        line(
            "aaaaaaa1",
            "tests",
            "tests/cap.rs",
            "check_cap",
            "worker\t\trelied_on: cap",
        ),
    ];
    let mut initial = cap_world(carry_src, test_src, &rows)?;
    let mut edit = TiesEditing::over(initial.parts());
    assert_eq!(edit.restamp(&BTreeMap::new()), Ok(true));
    let stamped = edit.table().ok_or("initial stamped table")?;
    initial.table = stamped.clone();
    assert_eq!(
        TiesEditing::over(initial.parts()).restamp(&BTreeMap::new()),
        Ok(false)
    );
    let saved_test_stamp = initial
        .read()?
        .of_node(rule)
        .find(|row| row.tie().role().tests())
        .and_then(|row| row.stamp());
    assert!(saved_test_stamp.is_some());

    // Bumping the node and weakening only the test leaves carry unshown and requires agreement.
    let bumped = TiedNode {
        fingerprint: ShortHash::of("cap v2"),
        within: None,
    };
    let mut test_changed = cap_world(carry_src, weakened, &[])?;
    test_changed.nodes.insert(rule, bumped);
    test_changed.table = stamped.clone();
    let read_changed = test_changed.read()?;
    assert_eq!(read_changed.agreement_input(rule), None);
    assert!(
        read_changed
            .unshown(deliv, &rel("tests/cap.rs")?)
            .contains(&rule)
    );
    for row in read_changed.of_node(rule) {
        let file = row.code_path().and_then(|at| test_changed.reading.file(at));
        assert!(!row.shows_carry_in(file));
    }
    let mut no_advance = TiesEditing::over(test_changed.parts());
    assert_eq!(no_advance.restamp(&BTreeMap::new()), Ok(false));
    let fold = read_changed.fold(rule).ok_or("changed fold")?;
    assert_eq!(
        no_advance.restamp(&BTreeMap::from([(rule, fold)])),
        Ok(true)
    );

    // When carry also advances, carry restamps while the changed test retains its prior stamp.
    let mut both_changed = cap_world("pub fn cap() -> i32 { 3 }", weakened, &[])?;
    both_changed.nodes.insert(rule, bumped);
    both_changed.table = stamped;
    let carry_shown: Vec<_> = both_changed
        .read()?
        .of_node(rule)
        .filter(|row| {
            let file = row.code_path().and_then(|at| both_changed.reading.file(at));
            row.shows_carry_in(file)
        })
        .map(|row| row.tie().role())
        .collect();
    assert_eq!(carry_shown, vec![TieRole::code(CodeRole::CARRIES)]);

    let mut advance = TiesEditing::over(both_changed.parts());
    assert_eq!(advance.restamp(&BTreeMap::new()), Ok(true));
    both_changed.table = advance.table().ok_or("table after carry advance")?;
    let after = both_changed.read()?;
    let after_test_stamp = after
        .of_node(rule)
        .find(|row| row.tie().role().tests())
        .and_then(|row| row.stamp());
    assert_eq!(after_test_stamp, saved_test_stamp);
    assert_eq!(after.unshown(deliv, &rel("tests/cap.rs")?).len(), 0);
    assert_agreement_input_and_partial_lag_restamp(rule, bumped, carry_src)
}

fn assert_agreement_input_and_partial_lag_restamp(
    rule: NodeKey,
    bumped: TiedNode,
    carry_src: &str,
) -> Check {
    // A node with only a lagging changed test row produces a content-sensitive agreement_input;
    // a current (non-lagging) test row yields None even when its item hash differs.
    let only_test = |stamp: &str| {
        line(
            "aaaaaaa1",
            "tests",
            "tests/cap.rs",
            "check_cap",
            &format!("worker\t{stamp}\trelied_on: cap"),
        )
    };
    let digest_for = |stamp: &str, src: &str| -> Result<Option<ShortHash>, &'static str> {
        let mut world = cap_world(carry_src, src, &[only_test(stamp)])?;
        world.nodes.insert(rule, bumped);
        Ok(world.read()?.agreement_input(rule))
    };
    let d1 = digest_for(
        "00001111.00002222",
        "#[test] fn check_cap() { assert!(cap() > 0); }",
    )?;
    let d2 = digest_for(
        "00001111.00002222",
        "#[test] fn check_cap() { assert!(cap() >= 1); }",
    )?;
    assert!(d1.is_some() && d1 != d2);
    let d1_hex = d1.ok_or("d1")?.word().to_string();
    assert_eq!(d1_hex.len(), 8);
    assert_eq!(d1_hex, d1_hex.to_lowercase());
    let current_stamp = format!("{}.00002222", bumped.fingerprint.word());
    assert_eq!(
        digest_for(
            &current_stamp,
            "#[test] fn check_cap() { assert!(cap() > 0); }"
        )?,
        None
    );
    let live_test_hash = cap_world(
        carry_src,
        "#[test] fn check_cap() { assert!(cap() > 0); }",
        &[only_test("00001111.00002222")],
    )?
    .read()?
    .of_node(rule)
    .next()
    .and_then(|r| r.hash())
    .ok_or("live test hash")?;
    let same_item_stamp = format!("00001111.{}", live_test_hash.word());
    assert_eq!(
        digest_for(
            &same_item_stamp,
            "#[test] fn check_cap() { assert!(cap() > 0); }"
        )?,
        None
    );
    assert_eq!(
        cap_world(carry_src, "", &[])?.read()?.agreement_input(rule),
        None
    );
    let mut unstamped_world = cap_world(
        carry_src,
        "#[test] fn check_cap() { assert!(cap() > 0); }",
        &[line(
            "aaaaaaa1",
            "tests",
            "tests/cap.rs",
            "check_cap",
            "worker\t\trelied_on: cap",
        )],
    )?;
    unstamped_world.nodes.insert(rule, bumped);
    assert_eq!(unstamped_world.read()?.agreement_input(rule), None);

    // An unstamped fresh row beside a lagging unchanged carry row must not overwrite the lagging stamp.
    let src = "pub fn cap() -> i32 { 4 }\npub fn extra() {}\n";
    let cap_hash = cap_world(src, "", &[host("aaaaaaa1", "carries", "src/lib.rs", "cap")])?
        .read()?
        .of_node(rule)
        .next()
        .and_then(|r| r.hash())
        .ok_or("cap hash")?;
    let stale_cap_stamp = format!("00001111.{}", cap_hash.word());
    let mixed = cap_world(
        src,
        "#[test] fn check_cap() { assert_eq!(cap(), 4); }",
        &[
            line(
                "aaaaaaa1",
                "carries",
                "src/lib.rs",
                "cap",
                &format!("host\t{stale_cap_stamp}"),
            ),
            host("aaaaaaa1", "carries", "src/lib.rs", "extra"),
        ],
    )?;
    let mut mixed_edit = TiesEditing::over(mixed.parts());
    assert_eq!(mixed_edit.restamp(&BTreeMap::new()), Ok(false));
    assert!(mixed_edit.table().is_none());

    assert_sibling_settled_and_fallen_restamp(rule, src, cap_hash)
}

fn assert_sibling_settled_and_fallen_restamp(
    rule: NodeKey,
    src: &str,
    cap_hash: ShortHash,
) -> Check {
    // A fallen row beside a standing row neither blocks restamp nor gets stamped;
    // a lagging unchanged tests row settled by a current carries sibling advances without agreement.
    let cap_fold = cap_world(src, "", &[host("aaaaaaa1", "carries", "src/lib.rs", "cap")])?
        .read()?
        .fold(rule)
        .ok_or("cap fold")?;
    let test_src = "#[test] fn check_cap() { assert_eq!(cap(), 4); }";
    let test_hash = cap_world(
        src,
        test_src,
        &[line(
            "aaaaaaa1",
            "tests",
            "tests/cap.rs",
            "check_cap",
            "worker\t\trelied_on: cap",
        )],
    )?
    .read()?
    .of_node(rule)
    .next()
    .and_then(|r| r.hash())
    .ok_or("test hash")?;
    let sibling_world = cap_world(
        src,
        test_src,
        &[
            line(
                "aaaaaaa1",
                "carries",
                "src/lib.rs",
                "cap",
                &format!("host\t{}.{}", cap_fold.word(), cap_hash.word()),
            ),
            line(
                "aaaaaaa1",
                "tests",
                "tests/cap.rs",
                "check_cap",
                &format!("worker\t00001111.{}\trelied_on: cap", test_hash.word()),
            ),
            line(
                "aaaaaaa1",
                "carries",
                "src/lib.rs",
                "gone_fn",
                "host\t00001111.00002222",
            ),
        ],
    )?;
    let mut sibling_edit = TiesEditing::over(sibling_world.parts());
    assert_eq!(sibling_edit.restamp(&BTreeMap::new()), Ok(true));
    let mut after_sibling = cap_world(src, test_src, &[])?;
    after_sibling.table = sibling_edit.table().ok_or("settled sibling table")?;
    let after_read = after_sibling.read()?;
    let settled_test = after_read
        .of_node(rule)
        .find(|r| r.tie().role().tests())
        .and_then(|r| r.stamp())
        .map(|s| s.word().to_string());
    assert_eq!(
        settled_test,
        Some(format!("{}.{}", cap_fold.word(), test_hash.word()))
    );
    let fallen_stamp = after_read
        .of_node(rule)
        .find(|r| r.tie().item().is_some_and(|i| i.as_str() == "gone_fn"))
        .and_then(|r| r.stamp())
        .map(|s| s.word().to_string());
    assert_eq!(fallen_stamp, Some("00001111.00002222".to_owned()));
    Ok(())
}
