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
    for raw in ["", "\n\n", "# fair-ties 2\n", "\n# fair-ties 2\n\n"] {
        let read = TiesTable::read_bytes(raw.as_bytes()).map_err(|_| "reads")?;
        assert_eq!(read.rows().count(), 0, "reading {raw:?}");
        assert_eq!(render(&read), "");
    }

    // Prior v1 tables upgrade to v2 while preserving unread lines beside their rows and empty columns.
    let first = host("aaaaaaa1", "carries", "src/lib.rs", "alpha");
    let last = line(
        "aaaaaaa2",
        "tests",
        "tests/api.rs",
        "test_alpha",
        "worker\t\tCorner-Case [alpha beta]: boundaries",
    );
    let v1 = format!("# fair-ties 1\n{last}\n{first}\nwrote this by hand\n");
    let upgraded = TiesTable::read_bytes(v1.as_bytes()).map_err(|_| "v1 reads")?;
    let expected = format!("{HEADER}\n{first}\nwrote this by hand\n{last}\n");
    assert_eq!(render(&upgraded), expected);
    assert_eq!(
        TiesTable::read_bytes(expected.as_bytes()).ok(),
        Some(upgraded)
    );

    for bad in [
        b"# fair-ties 3\n".as_slice(),
        b"# fair-ties 9\n",
        b"# something else\n",
        b"aaaaaaa1\tbbbbbbb1:src/a.rs\tx\tcarries\thost\n",
        b"# fair-ties 2\n<<<<<<< ours\n=======\n>>>>>>> theirs\n",
        &[0xff, 0xfe, 0x00],
    ] {
        let err = TiesTable::read_bytes(bad)
            .err()
            .ok_or("expected unread table fault")?;
        assert_ne!(err.to_string(), "");
    }

    // Stamps parsed on non-stamped roles are dropped on read.
    let non_stamped = table_of(&[
        line(
            "aaaaaaa1",
            "places",
            "src/a.rs",
            "p",
            "host\t0000000a.0000000b",
        ),
        line(
            "aaaaaaa2",
            "verifies",
            "verify/a.rs",
            "v",
            "host\t0000000a.0000000b",
        ),
        "aaaaaaa3\tcccccccc:Intro\t\tpage\thost\t0000000a.0000000b".to_owned(),
        "aaaaaaa4\t\t\tnone\thost\t0000000a.0000000b".to_owned(),
    ])?;
    assert!(!render(&non_stamped).contains("0000000a.0000000b"));
    Ok(())
}

#[test]
fn table_round_trip_canonical_key_order_and_code_at_order() -> Check {
    let ordered = vec![
        format!(".\t{DELIVERABLE}:src/a.rs\t10\tnone\thost"),
        format!(".\t{DELIVERABLE}:src/a.rs\t9\tnone\thost"),
        host("aaaaaaa1", "carries", "src/a.rs", "ab"),
        host("aaaaaaa1", "carries", "src/a.rs", "b"),
        // Targets order as whole texts, so `a.rs` comes before the folder `a/`.
        host("aaaaaaa1", "carries", "src/a/b.rs", "a"),
        host("aaaaaaa1", "carries", "src/ab.rs", "z"),
        host("aaaaaaa1", "carries", "src/b.rs", "a"),
        host("aaaaaaa1", "places", "src/a.rs", "p"),
        host("aaaaaaa1", "tests", "tests/a.rs", "t"),
        "aaaaaaa1\tcccccccc:Intro\t\tpage\thost".to_owned(),
        "aaaaaaa1\tcccccccc:Usage: advanced\t\tpage\thost".to_owned(),
        host("aaaaaaa1", "verifies", "verify/a.rs", "v"),
        "aaaaaaa1\t\t\tnone\thost".to_owned(),
        format!("aaaaaaa1\t{DELIVERABLE}\t\tnone\thost"),
        line(
            "aaaaaaa2",
            "carries",
            "src/b.rs",
            "beta",
            "worker\t0000000a.0000000b\tbecause",
        ),
    ];
    let reversed: Vec<String> = ordered.iter().rev().cloned().collect();
    let table = table_of(&reversed)?;
    let expected = table_text_of(&ordered);
    assert_eq!(render(&table), expected);
    assert_eq!(TiesTable::read_bytes(expected.as_bytes()).ok(), Some(table));

    // Bare 4-column rows default to Recorder::Worker with no reason; Tie::word round-trips.
    let bare = table_of(&[format!("aaaaaaa1\t{DELIVERABLE}:src/a.rs\tx\tcarries")])?;
    assert_eq!(
        bare.rows().cloned().collect::<Vec<_>>(),
        vec![Tie::code(
            key("aaaaaaa1")?,
            CodeRole::CARRIES,
            at("src/a.rs", Some("x"))?,
            Recorder::Worker,
            None,
        )]
    );
    let reasoned = Tie::code(
        key("aaaaaaa1")?,
        CodeRole::TESTS,
        at("tests/a.rs", Some("t"))?,
        Recorder::Worker,
        Some(cell("decision [a.b]")?),
    );
    let round = table_of(&[reasoned.word().to_string()])?;
    assert_eq!(round.rows().cloned().collect::<Vec<_>>(), vec![reasoned]);

    // CodeAt orders by file before item.
    assert!(at("src/a.rs", Some("z"))? < at("src/b.rs", Some("a"))?);
    assert!(at("src/a.rs", None)? < at("src/a.rs", Some("a"))?);
    Ok(())
}

#[test]
fn a_table_reads_back_as_it_was_whatever_order_and_names_its_lines_have() -> Check {
    let above = host("aaaaaaa1", "carries", "src/a.rs", "x");
    let stated = host("aaaaaaa2", "carries", "src/b.rs", "y");
    let repeated = line("aaaaaaa2", "carries", "src/b.rs", "y", "worker");
    let spaced = host("aaaaaaa3", "carries", "src/c.rs ", "z");
    let lines = [
        stated.clone(),
        above.clone(),
        repeated.clone(),
        spaced.clone(),
    ];

    let read = table_of(&lines)?;
    assert_eq!(
        render(&read),
        table_text_of(&[above, stated, repeated, spaced])
    );
    assert_eq!(
        TiesTable::read_bytes(render(&read).as_bytes()).ok(),
        Some(read)
    );
    Ok(())
}

#[test]
fn unread_and_repeated_rows_stay_anchored_and_report_exact_lines() -> Check {
    let first = host("aaaaaaa1", "carries", "src/a.rs", "x");
    let second = host("aaaaaaa2", "carries", "src/b.rs", "y");
    let repeated = line("aaaaaaa1", "carries", "src/a.rs", "x", "worker");
    let extra = line(
        "aaaaaaa3",
        "carries",
        "src/lib.rs",
        "beta",
        "host\t\treason\textra",
    );

    // Leading and trailing malformed lines stay verbatim in place and preserve equality on re-sort.
    let anchored = format!("{HEADER}\nearly junk\n{first}\n{extra}\n");
    let read = TiesTable::read_bytes(anchored.as_bytes()).map_err(|_| "reads")?;
    assert_eq!(render(&read), anchored);
    assert_eq!(
        TiesTable::read_bytes(render(&read).as_bytes()).ok(),
        Some(read)
    );
    assert_ne!(
        table_of(std::slice::from_ref(&first))?,
        table_of(&[first.clone(), extra.clone()])?
    );

    let unsorted =
        TiesTable::read_bytes(format!("{HEADER}\n{second}\n{first}\nafter first\n").as_bytes())
            .map_err(|_| "reads")?;
    assert_eq!(
        TiesTable::read_bytes(render(&unsorted).as_bytes()).ok(),
        Some(unsorted)
    );

    // A repeated row stays out of entries and does not steal the anchor of a subsequent unread line.
    let third = host("aaaaaaa3", "carries", "src/c.rs", "z");
    let with_dup = table_of(&[
        first.clone(),
        second.clone(),
        repeated.clone(),
        extra.clone(),
        third.clone(),
    ])?;
    assert_eq!(with_dup.rows().count(), 3);
    let dup_text = render(&with_dup);
    let printed_dup: Vec<&str> = dup_text.lines().collect();
    let pos = |want: &str| printed_dup.iter().position(|line| *line == want);
    let (p_second, p_third) = (pos(&second).ok_or("second")?, pos(&third).ok_or("third")?);
    let (p_rep, p_extra) = (
        pos(&repeated).ok_or("repeated")?,
        pos(&extra).ok_or("extra")?,
    );
    assert!(p_second < p_rep && p_rep < p_third, "{printed_dup:?}");
    assert!(p_second < p_extra && p_extra < p_third, "{printed_dup:?}");
    let earlier_anchor = table_of(&[first, extra.clone(), second, repeated, third])?;
    assert_ne!(with_dup, earlier_anchor);

    // A malformed row emits a TiesCode::Unread finding at its exact 1-based line number.
    let world = World::new(
        &files(),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "alpha"), extra],
        &nine_nodes(),
    )?;
    let findings = world.read()?.findings();
    assert_eq!(findings.len(), 1);
    let (code, at_loc, _, words) = findings[0].clone().into_parts();
    assert_eq!(code, TiesCode::Unread.declared());
    let StatedAt::At(loc) = at_loc else {
        return Err("missing row location");
    };
    assert_eq!(loc.line.map(NonZeroU32::get), Some(3));
    assert!(!words.text().is_empty());
    Ok(())
}

#[test]
fn test_reasons_statements_and_counts() -> Check {
    for (raw, want) in [
        ("corner_case", Some(TestReason::CornerCase)),
        ("corner-case", Some(TestReason::CornerCase)),
        ("Corner_Case: it wraps", Some(TestReason::CornerCase)),
        ("decision", Some(TestReason::Decision)),
        ("decision [a.b]", Some(TestReason::Decision)),
        ("relied_on", Some(TestReason::ReliedOn)),
        ("relied-on: the caller", Some(TestReason::ReliedOn)),
        ("  decision  ", Some(TestReason::Decision)),
        ("whatever", None),
        ("", None),
    ] {
        assert_eq!(TestReason::parse(raw), want, "reading {raw:?}");
    }
    for reason in [
        TestReason::CornerCase,
        TestReason::Decision,
        TestReason::ReliedOn,
    ] {
        assert_eq!(TestReason::parse(reason.as_str()), Some(reason));
    }

    let test_row = |reason: Option<&str>| -> Result<Tie, &'static str> {
        Ok(Tie::code(
            key("aaaaaaa1")?,
            CodeRole::TESTS,
            at("tests/api.rs", Some("boundary"))?,
            Recorder::Worker,
            reason.map(cell).transpose()?,
        ))
    };
    let claimed = test_row(Some("Corner-Case [low high]: boundary [ignored]"))?;
    assert_eq!(claimed.test_reason(), Some(TestReason::CornerCase));
    assert_eq!(claimed.test_statements().ok(), Some(vec!["low", "high"]));
    assert_eq!(
        test_row(Some("decision: [one]"))?.test_statements().ok(),
        Some(vec!["one"])
    );
    assert_eq!(
        test_row(Some("decision: no brackets"))?
            .test_statements()
            .ok(),
        Some(Vec::new())
    );
    assert_eq!(
        test_row(Some("decision: see [later]"))?
            .test_statements()
            .ok(),
        Some(Vec::new())
    );
    let untagged_err = test_row(Some("unknown [a]"))?
        .test_statements()
        .err()
        .ok_or("expected untagged fault")?;
    let bracket_err = test_row(Some("decision []"))?
        .test_statements()
        .err()
        .ok_or("expected bracket fault")?;
    assert_ne!(untagged_err, bracket_err);
    for bad in [
        None,
        Some("plain freeform reason"),
        Some("unknown [a]"),
        Some("decision []"),
        Some("decision: []"),
        Some("decision [broken"),
    ] {
        let err = test_row(bad)?
            .test_statements()
            .err()
            .ok_or("expected unread names fault")?;
        assert_ne!(err.to_string(), "");
    }

    // Non-test rows ignore reason tags and return empty statement lists.
    let carried = Tie::code(
        key("aaaaaaa1")?,
        CodeRole::CARRIES,
        at("src/a.rs", None)?,
        Recorder::Host,
        Some(cell("decision [a.b]")?),
    );
    assert_eq!(carried.reason(), Some(&cell("decision [a.b]")?));
    assert_eq!(carried.test_reason(), None);
    assert_eq!(carried.test_statements().ok(), Some(Vec::new()));

    assert_test_tie_counts()
}

fn assert_test_tie_counts() -> Check {
    // Counts group test rows by tag and exclude non-test rows.
    let reasoned = |node: &str, reason: &str| {
        line(
            node,
            "tests",
            "tests/a.rs",
            node,
            &format!("host\t\t{reason}"),
        )
    };
    let table = table_of(&[
        reasoned("aaaaaaa1", "corner_case [a.b]"),
        reasoned("aaaaaaa2", "corner-case [a.c]"),
        reasoned("aaaaaaa3", "decision [a.d]"),
        reasoned("aaaaaaa4", "relied_on [a.e]"),
        reasoned("aaaaaaa5", "no known tag"),
        line("aaaaaaa6", "tests", "tests/a.rs", "bare", "host"),
        line(
            "aaaaaaa7",
            "carries",
            "src/a.rs",
            "x",
            "host\t\tdecision [a.f]",
        ),
    ])?;
    let counts = table.test_tie_counts();
    assert_eq!(counts.corner_case, 2);
    assert_eq!(counts.decision, 1);
    assert_eq!(counts.relied_on, 1);
    assert_eq!(counts.unreasoned, 2);
    assert_eq!(counts.total, 6);
    Ok(())
}

#[test]
fn roles_places_stamps_and_verifies_shape() -> Check {
    assert_eq!(
        TieRole::TIED,
        [
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::TESTS),
            TieRole::NONE,
        ]
    );
    for role in [
        TieRole::code(CodeRole::CARRIES),
        TieRole::code(CodeRole::PLACES),
        TieRole::code(CodeRole::TESTS),
        TieRole::PAGE,
        TieRole::VERIFIES,
        TieRole::NONE,
    ] {
        assert_eq!(role.word().to_string().parse::<TieRole>().ok(), Some(role));
        assert_eq!(role.verifies(), role == TieRole::VERIFIES);
        assert_eq!(role.tests(), role == TieRole::code(CodeRole::TESTS));
    }
    assert!("sideways".parse::<TieRole>().is_err());

    let stamp: Stamp = "0000abcd.1234ffff".parse().map_err(|_| "a stamp")?;
    assert_eq!(stamp.word().to_string().parse::<Stamp>().ok(), Some(stamp));
    assert!("nodot".parse::<Stamp>().is_err());

    let heading_cell = cell("A heading with spaces")?;
    assert_eq!(
        Place::in_role(TieRole::PAGE, &heading_cell),
        Some(Place::Heading(heading_cell))
    );
    assert_eq!(
        Place::in_role(TieRole::code(CodeRole::CARRIES), &cell("src/lib.rs")?),
        Some(Place::File(rel("src/lib.rs")?))
    );
    assert_eq!(
        Place::in_role(TieRole::code(CodeRole::CARRIES), &cell("../outside.rs")?),
        None
    );

    // Verification is not an implementation of the node.
    let node = key("aaaaaaa1")?;
    let verifies = Tie::verifies(
        node,
        at("src/lib.rs", Some("alpha"))?,
        Recorder::Worker,
        None,
    );
    assert_eq!(verifies.node_code_at(&rel("src/lib.rs")?), None);
    assert!(!verifies.node_link().ok_or("link")?.1.holds_node());
    assert!(
        carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?
            .node_code_at(&rel("src/lib.rs")?)
            .is_some()
    );
    assert_eq!(
        carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?.node_code_at(&rel("src/other.rs")?),
        None
    );
    assert!(!Moves::empty().has_moved());
    Ok(())
}

#[test]
fn tie_of_builds_valid_shapes_and_separates_target_from_shape_faults() -> Check {
    let node = key("aaaaaaa1")?;
    let deliv = key(DELIVERABLE)?;
    let page_key = key("cccccccc")?;
    let item = cell("orphan_fn")?;
    let heading = Place::Heading(cell("Intro")?);
    let file = Place::File(rel("src/a.rs")?);

    let orphan = Tie::of(
        None,
        TieRole::NONE,
        Some((deliv, Some(file.clone()))),
        Some(item.clone()),
        Recorder::Worker,
        None,
    )
    .map_err(|_| "orphan")?;
    assert_eq!(orphan.node(), None);
    assert!(orphan.node_link().is_none());
    assert_eq!(orphan.file(), Some(&at("src/a.rs", None)?.file));
    assert_ne!(orphan.to_string(), "");
    let page = Tie::of(
        Some(node),
        TieRole::PAGE,
        Some((page_key, Some(heading.clone()))),
        None,
        Recorder::Host,
        None,
    )
    .map_err(|_| "page")?;
    assert!(page.is_of(page_key) && !page.is_of(deliv));
    assert_eq!(page.file(), None);
    let no_code = Tie::of(
        Some(node),
        TieRole::NONE,
        Some((deliv, None)),
        None,
        Recorder::Host,
        None,
    )
    .map_err(|_| "no_code")?;
    let bare =
        Tie::of(Some(node), TieRole::NONE, None, None, Recorder::Host, None).map_err(|_| "bare")?;
    assert!(no_code.is_of(deliv) && !bare.is_of(deliv));

    let of_host = |n, r, t, i| Tie::of(n, r, t, i, Recorder::Host, None);
    let shape = of_host(None, TieRole::code(CodeRole::CARRIES), None, None)
        .err()
        .ok_or("shape fault")?;
    let target = of_host(None, TieRole::NONE, None, Some(item.clone()))
        .err()
        .ok_or("target fault")?;
    assert_ne!(shape, target);
    assert_ne!(shape.to_string(), "");
    assert_ne!(target.to_string(), "");
    assert_eq!(
        of_host(None, TieRole::NONE, Some((deliv, Some(file.clone()))), None),
        Err(shape)
    );
    for bad in [Some((deliv, None)), Some((deliv, Some(heading.clone())))] {
        assert_eq!(
            of_host(None, TieRole::NONE, bad, Some(item.clone())),
            Err(target)
        );
    }
    for role in [TieRole::code(CodeRole::CARRIES), TieRole::VERIFIES] {
        assert_eq!(of_host(Some(node), role, None, None), Err(shape));
        assert_eq!(
            of_host(Some(node), role, Some((deliv, None)), None),
            Err(target)
        );
        assert_eq!(
            of_host(Some(node), role, Some((deliv, Some(heading.clone()))), None),
            Err(target)
        );
    }
    assert!(of_host(Some(node), TieRole::PAGE, Some((deliv, Some(file))), None).is_err());
    assert_link_shapes_render_distinctly(node, page, &no_code, &bare)
}

fn assert_link_shapes_render_distinctly(
    node: fair_base::NodeKey,
    page: Tie,
    no_code: &Tie,
    bare: &Tie,
) -> Check {
    let link_ties = [
        carries("aaaaaaa1", "src/a.rs", Some("x"))?,
        carries("aaaaaaa1", "src/a.rs", None)?,
        Tie::code(
            node,
            CodeRole::PLACES,
            at("src/a.rs", None)?,
            Recorder::Host,
            None,
        ),
        Tie::code(
            node,
            CodeRole::TESTS,
            at("src/a.rs", Some("x"))?,
            Recorder::Host,
            None,
        ),
        Tie::verifies(node, at("src/a.rs", Some("x"))?, Recorder::Worker, None),
        Tie::verifies(node, at("src/a.rs", None)?, Recorder::Host, None),
        page,
        no_code.clone(),
    ];
    let mut rendered_links = BTreeSet::new();
    for each in &link_ties {
        let (_, link) = each.node_link().ok_or("link")?;
        let text = link.to_string();
        assert_ne!(text, "");
        let role_word = link.role().word().to_string();
        assert!(
            text.starts_with(&role_word),
            "{text:?} must start with {role_word:?}"
        );
        assert_eq!(link.role() == TieRole::NONE, text == "none");
        if link.role() != TieRole::NONE {
            assert!(
                text.starts_with(&format!("{role_word} ")),
                "{text:?} must start with {role_word:?} followed by a space"
            );
        }
        assert_eq!(
            link.holds_node(),
            link.role() == TieRole::code(CodeRole::CARRIES)
                || link.role() == TieRole::code(CodeRole::PLACES)
        );
        rendered_links.insert(text);
    }
    assert_eq!(rendered_links.len(), link_ties.len());
    assert_eq!(
        no_code.node_link().ok_or("no_code")?.1.to_string(),
        bare.node_link().ok_or("bare")?.1.to_string()
    );
    Ok(())
}

#[test]
fn file_at_chooses_deepest_deliverable_in_both_orders() -> Check {
    let mut folders = [
        CodeDeliverable {
            key: key("aaaaaaa1")?,
            dir: dir("crates/")?,
        },
        CodeDeliverable {
            key: key(DELIVERABLE)?,
            dir: dir("crates/x/")?,
        },
    ];
    for _ in 0..2 {
        assert_eq!(
            FileAt::of(&folders, &path("crates/x/src/lib.rs")?),
            Some(at("src/lib.rs", None)?.file)
        );
        assert_eq!(
            FileAt::of(&folders, &path("crates/other/src/a.rs")?),
            Some(FileAt {
                deliverable: key("aaaaaaa1")?,
                path: rel("other/src/a.rs")?,
            })
        );
        assert_eq!(FileAt::of(&folders, &path("docs/a.md")?), None);
        folders.reverse();
    }
    assert_eq!(FileAt::of(&[], &path("crates/x.rs")?), None);

    let top = [CodeDeliverable {
        key: key(DELIVERABLE)?,
        dir: RepoDir::TOP,
    }];
    let at_top = FileAt::of(&top, &path("src/deep/x.rs")?).ok_or("top deliverable")?;
    let written_top = at_top.word().to_string();
    assert_eq!(written_top.parse::<FileAt>().ok(), Some(at_top));
    assert!("no-colon".parse::<FileAt>().is_err());

    let tied_depth = [
        CodeDeliverable {
            key: key("bbbbbbb2")?,
            dir: dir("shared/")?,
        },
        CodeDeliverable {
            key: key("bbbbbbb1")?,
            dir: dir("shared/")?,
        },
    ];
    assert_eq!(
        FileAt::of(&tied_depth, &path("shared/a.rs")?)
            .ok_or("tied depth")?
            .deliverable,
        key("bbbbbbb2")?
    );
    Ok(())
}

#[test]
fn table_queries_and_row_key_identity() -> Check {
    let read = table_of(&[
        host("aaaaaaa1", "carries", "src/b.rs", "x"),
        host("aaaaaaa1", "carries", "src/a.rs", "z"),
        host("aaaaaaa1", "carries", "src/a.rs", "y"),
        host("aaaaaaa1", "tests", "tests/a.rs", "t"),
        "aaaaaaa3\tcccccccc:Intro\t\tpage\thost".to_owned(),
        "aaaaaaa4\tcccccccc:Outro\t\tpage\thost".to_owned(),
        "aaaaaaa5\t\t\tnone\thost".to_owned(),
    ])?;
    let n1 = key("aaaaaaa1")?;
    assert_eq!(read.rows().count(), 7);
    assert_eq!(read.of_node(n1).count(), 4);
    assert_eq!(read.of_node(key("eeeeeeee")?).count(), 0);
    let mut pages: Vec<_> = read
        .pages_of(key("cccccccc")?)
        .map(|(n, h)| (n, h.clone()))
        .collect();
    pages.sort();
    assert_eq!(
        pages,
        vec![
            (key("aaaaaaa3")?, cell("Intro")?),
            (key("aaaaaaa4")?, cell("Outro")?),
        ]
    );
    let notes: Vec<_> = read.design_notes().map(|(n, _)| n).collect();
    assert_eq!(notes.len(), 5);
    assert!(!notes.contains(&key("aaaaaaa3")?) && !notes.contains(&key("aaaaaaa4")?));

    assert_eq!(
        read.first_code_in(n1, &[CodeRole::TESTS, CodeRole::CARRIES]),
        Some(&at("tests/a.rs", Some("t"))?)
    );
    assert_eq!(
        read.first_code_in(n1, &[CodeRole::CARRIES, CodeRole::TESTS]),
        Some(&at("src/a.rs", Some("y"))?)
    );
    assert_eq!(read.first_code_in(n1, &[CodeRole::PLACES]), None);
    assert_eq!(read.first_code_in(n1, &[]), None);

    // row_key tracks the holder, ignoring recorder and reason.
    let base = carries("aaaaaaa1", "src/a.rs", Some("x"))?;
    let worker = Tie::code(
        n1,
        CodeRole::CARRIES,
        at("src/a.rs", Some("x"))?,
        Recorder::Worker,
        Some(cell("a reason")?),
    );
    assert_eq!(base.row_key(), worker.row_key());
    assert_ne!(base, worker);
    assert_ne!(
        base.row_key(),
        carries("aaaaaaa1", "src/a.rs", Some("y"))?.row_key()
    );
    assert_ne!(
        base.row_key(),
        Tie::code(
            n1,
            CodeRole::PLACES,
            at("src/a.rs", Some("x"))?,
            Recorder::Host,
            None
        )
        .row_key()
    );
    Ok(())
}
