//! Table diff (`TiesEdit`) and three-way merge (`TiesTable::merged`) tests.

use fair_base::{NodeKey, StatedAt, StatedSubject};
use fair_form::{Format as _, Whole};
use fair_ties::{
    CodeRole, ConfirmedTable, MergeSide, Recorder, Tie, TiesEdit, TiesMerged, TiesTable,
};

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
    let kept = host("aaaaaaa1", "carries", "src/a.rs", "x");
    let gone = host("aaaaaaa2", "carries", "src/a.rs", "y");
    let added = host("aaaaaaa3", "carries", "src/a.rs", "z");

    assert!(TiesEdit::new().is_empty());
    let same = TiesEdit::between(
        &table_of(std::slice::from_ref(&kept))?,
        &table_of(std::slice::from_ref(&kept))?,
    );
    assert!(same.is_empty() && same.rows().count() == 0);

    let edit = TiesEdit::between(
        &table_of(&[kept.clone(), gone.clone()])?,
        &table_of(&[kept, added.clone()])?,
    );
    assert!(!edit.is_empty());
    let written = Tie::code(
        key("aaaaaaa3")?,
        CodeRole::CARRIES,
        at("src/a.rs", Some("z"))?,
        Recorder::Host,
        None,
    );
    let removed = Tie::code(
        key("aaaaaaa2")?,
        CodeRole::CARRIES,
        at("src/a.rs", Some("y"))?,
        Recorder::Host,
        None,
    );
    assert_eq!(
        edit.written().cloned().collect::<Vec<_>>(),
        vec![written.clone()]
    );
    assert_eq!(edit.removed().cloned().collect::<Vec<_>>(), vec![removed]);
    assert_eq!(edit.rows().count(), 2);
    assert_eq!(edit.to_string(), format!("-{gone}\n+{added}\n"));
    let mut nodes: Vec<NodeKey> = edit.nodes().into_iter().collect();
    nodes.sort();
    assert_eq!(nodes, vec![key("aaaaaaa2")?, key("aaaaaaa3")?]);

    let only_written = edit.within(|row| row == &written);
    assert_eq!(only_written.written().count(), 1);
    assert_eq!(only_written.removed().count(), 0);
    assert!(edit.within(|_| false).is_empty());
    assert_eq!(edit.within(|_| true), edit);

    let changed = TiesEdit::between(
        &table_of(&[host("aaaaaaa1", "carries", "src/a.rs", "x")])?,
        &table_of(&[line("aaaaaaa1", "carries", "src/a.rs", "x", "worker")])?,
    );
    assert_eq!(changed.written().count(), 1);
    assert_eq!(changed.removed().count(), 0);

    let nodeless = TiesEdit::between(
        &TiesTable::default(),
        &table_of(&[".\tbbbbbbb1:src/a.rs\tx\tnone\thost".to_owned()])?,
    );
    assert_eq!(nodeless.written().count(), 1);
    assert_eq!(nodeless.nodes().len(), 0);

    // Restamping alone is non-empty, yet invisible to written/removed/rows membership diffs.
    let prior = table_of(&[line(
        "aaaaaaa1",
        "carries",
        "src/a.rs",
        "x",
        "host\t0000000a.0000000b",
    )])?;
    let next_line = line(
        "aaaaaaa1",
        "carries",
        "src/a.rs",
        "x",
        "host\t0000000a.0000000c",
    );
    let after = table_of(std::slice::from_ref(&next_line))?;
    let restamp = TiesEdit::between(&prior, &after);
    assert!(!restamp.is_empty());
    assert_eq!(restamp.written().count(), 0);
    assert_eq!(restamp.removed().count(), 0);
    assert_eq!(restamp.rows().count(), 0);
    assert_eq!(restamp.to_string(), format!("+{next_line}\n"));
    Ok(())
}

#[test]
fn fast_forward_identical_and_independent_merges() -> Check {
    let a = host("aaaaaaa1", "carries", "src/a.rs", "x");
    let b = host("aaaaaaa2", "carries", "src/a.rs", "y");
    let empty = TiesTable::default();
    let base = table_of(std::slice::from_ref(&a))?;
    let both = table_of(&[a.clone(), b.clone()])?;

    assert_eq!(base.merged(&base, &base), TiesMerged::Same);
    assert_eq!(TiesMerged::Same.standing(MergeSide::Ours), None);
    assert_eq!(both.merged(&base, &base), TiesMerged::Same);
    assert_eq!(both.merged(&base, &both), TiesMerged::Same);
    assert_eq!(base.merged(&base, &both), TiesMerged::Rows(both.clone()));
    assert_eq!(base.merged(&base, &empty), TiesMerged::Rows(empty.clone()));
    assert_eq!(
        standing_side(base.merged(&base, &both), MergeSide::Ours)?,
        both
    );

    // Independent cross-role adds, edits, and deletions merge cleanly.
    let theirs_multi = table_of(&[host("aaaaaaa1", "places", "src/a.rs", "x"), b.clone()])?;
    let want_multi = table_of(&[
        a.clone(),
        host("aaaaaaa1", "places", "src/a.rs", "x"),
        b.clone(),
    ])?;
    assert_eq!(
        standing_side(base.merged(&empty, &theirs_multi), MergeSide::Ours)?,
        want_multi
    );

    // Dual identical addition beside other edits is not a conflict.
    let theirs_plus = table_of(&[
        a.clone(),
        b.clone(),
        host("aaaaaaa3", "carries", "src/a.rs", "z"),
    ])?;
    assert_eq!(
        standing_side(both.merged(&base, &theirs_plus), MergeSide::Ours)?,
        theirs_plus
    );
    assert_eq!(theirs_plus.merged(&base, &both), TiesMerged::Same);

    // Both sides making the same edit to a base row beside another change is no conflict.
    let same_edit_ours = table_of(&[
        line("aaaaaaa1", "carries", "src/a.rs", "x", "worker"),
        b.clone(),
    ])?;
    let same_edit_theirs = table_of(&[
        line("aaaaaaa1", "carries", "src/a.rs", "x", "worker"),
        host("aaaaaaa3", "carries", "src/a.rs", "z"),
    ])?;
    let same_edit_want = table_of(&[
        line("aaaaaaa1", "carries", "src/a.rs", "x", "worker"),
        b,
        host("aaaaaaa3", "carries", "src/a.rs", "z"),
    ])?;
    let same_merged = match same_edit_ours.merged(&base, &same_edit_theirs) {
        TiesMerged::Rows(table) => table,
        other => {
            return Err(if other == TiesMerged::Same {
                "unexpected same"
            } else {
                "unexpected conflict"
            });
        }
    };
    assert_eq!(same_merged, same_edit_want);
    // Rows taken from theirs carry no line numbers from theirs' file when resolved.
    let mut merged_world = World::new(&files(), &[], &nine_nodes())?;
    merged_world.table = same_merged;
    let z_subject = StatedSubject::row(carries("aaaaaaa3", "src/a.rs", Some("z"))?.row_key());
    let theirs_finding = merged_world
        .read()?
        .findings()
        .into_iter()
        .find(|f| f.clone().into_parts().2 == z_subject);
    let finding = theirs_finding.ok_or("finding for theirs' missing file")?;
    let StatedAt::At(loc) = finding.into_parts().1 else {
        return Err("missing location");
    };
    assert_eq!(loc.line, None);

    // Removing the same row twice beside an in-place sibling edit is not a move conflict.
    let old = host("aaaaaaa1", "carries", "a.rs", "a");
    let keep = host("aaaaaaa1", "carries", "b.rs", "b");
    let drop_base = table_of(&[old, keep.clone()])?;
    let drop_ours = table_of(&[line("aaaaaaa1", "carries", "b.rs", "b", "worker")])?;
    let drop_theirs = table_of(&[keep])?;
    assert_eq!(drop_ours.merged(&drop_base, &drop_theirs), TiesMerged::Same);

    // Independent and agreed moves beside a sibling edit merge cleanly.
    let item = |file| host("aaaaaaa1", "carries", file, "alpha");
    let other = host("aaaaaaa1", "carries", "b.rs", "beta");
    let m_base = table_of(&[item("a.rs"), other.clone()])?;
    let m_ours = table_of(&[item("moved.rs"), other])?;
    let edited = line("aaaaaaa1", "carries", "b.rs", "beta", "worker");
    let combined = table_of(&[item("moved.rs"), edited.clone()])?;
    let m_theirs = table_of(&[item("a.rs"), edited])?;
    for incoming in [&combined, &m_theirs] {
        assert_eq!(
            m_ours.merged(&m_base, incoming),
            TiesMerged::Rows(combined.clone())
        );
    }
    Ok(())
}

#[test]
fn stamp_only_changes_never_conflict_and_delete_beats_restamp() -> Check {
    let row = |tail| table_of(&[line("aaaaaaa1", "carries", "src/lib.rs", "alpha", tail)]);
    let base = row("host\t00000001.00000002")?;
    let ours_stamp = row("host\t00000003.00000004")?;
    let theirs_stamp = row("host\t00000005.00000006")?;
    let human_edit = row("worker")?;
    let deleted = TiesTable::default();

    // Divergent stamps prefer ours without conflicting; dual add with different stamps prefers ours.
    assert_eq!(ours_stamp.merged(&base, &theirs_stamp), TiesMerged::Same);
    assert_eq!(ours_stamp.merged(&deleted, &theirs_stamp), TiesMerged::Same);
    assert_eq!(
        base.merged(&base, &ours_stamp),
        TiesMerged::Rows(ours_stamp.clone())
    );
    // When ours edits a different row and leaves this row at base, theirs' restamp is kept.
    let other = host("aaaaaaa2", "carries", "src/other.rs", "elsewhere");
    let b_pair = table_of(&[
        line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "alpha",
            "host\t00000001.00000002",
        ),
        other.clone(),
    ])?;
    let o_pair = table_of(&[
        line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "alpha",
            "host\t00000001.00000002",
        ),
        line("aaaaaaa2", "carries", "src/other.rs", "elsewhere", "worker"),
    ])?;
    let t_pair = table_of(&[
        line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "alpha",
            "host\t00000005.00000006",
        ),
        other,
    ])?;
    let want_pair = table_of(&[
        line(
            "aaaaaaa1",
            "carries",
            "src/lib.rs",
            "alpha",
            "host\t00000005.00000006",
        ),
        line("aaaaaaa2", "carries", "src/other.rs", "elsewhere", "worker"),
    ])?;
    assert_eq!(o_pair.merged(&b_pair, &t_pair), TiesMerged::Rows(want_pair));

    // Deleting a row beats a restamp, a tie edit from theirs beats a stamp-only edit in ours,
    // and deleting against a human edit conflicts in both directions.
    assert_eq!(
        ours_stamp.merged(&base, &deleted),
        TiesMerged::Rows(deleted.clone())
    );
    assert_eq!(
        ours_stamp.merged(&base, &human_edit),
        TiesMerged::Rows(human_edit.clone())
    );
    assert_eq!(human_edit.merged(&base, &human_edit), TiesMerged::Same);
    for conflict in [
        human_edit.merged(&base, &deleted),
        deleted.merged(&base, &human_edit),
    ] {
        assert!(matches!(conflict, TiesMerged::Met(_)));
    }
    Ok(())
}

#[test]
fn conflicting_edits_deletes_and_moves_preserve_clean_siblings() -> Check {
    let base = table_of(&[host("aaaaaaa1", "carries", "src/a.rs", "x")])?;
    let ours = table_of(&[line("aaaaaaa1", "carries", "src/a.rs", "x", "worker")])?;
    let theirs = table_of(&[line(
        "aaaaaaa1",
        "carries",
        "src/a.rs",
        "x",
        "host\t\ttheirs reason",
    )])?;
    let merged = ours.merged(&base, &theirs);
    let TiesMerged::Met(meeting) = &merged else {
        return Err("expected edit conflict");
    };
    assert_eq!(meeting.standing(MergeSide::Ours), ours);
    assert_eq!(meeting.standing(MergeSide::Theirs), theirs);
    assert_eq!(meeting.rows().written().count(), 1);
    assert_eq!(standing_side(merged.clone(), MergeSide::Ours)?, ours);
    assert_eq!(standing_side(merged, MergeSide::Theirs)?, theirs);

    // Conflicting moves keep clean additions from both sides in both standing tables.
    let row = |file| host("aaaaaaa1", "carries", file, "alpha");
    let left = host("aaaaaaa2", "carries", "b.rs", "beta");
    let right = host("aaaaaaa3", "tests", "c.rs", "gamma");
    let m_base = table_of(&[row("a.rs")])?;
    let m_ours = table_of(&[row("x.rs"), left.clone()])?;
    let m_theirs = table_of(&[row("y.rs"), right.clone()])?;
    let TiesMerged::Met(move_meeting) = m_ours.merged(&m_base, &m_theirs) else {
        return Err("expected move conflict");
    };
    for (side, file) in [(MergeSide::Ours, "x.rs"), (MergeSide::Theirs, "y.rs")] {
        assert_eq!(
            move_meeting.standing(side),
            table_of(&[row(file), left.clone(), right.clone()])?
        );
    }

    // Dual-add of the same link with different recorder or reason conflicts.
    let empty_base = table_of(&[])?;
    let add_ours = table_of(&[line("aaaaaaa1", "carries", "src/a.rs", "x", "host")])?;
    let add_theirs = table_of(&[line(
        "aaaaaaa1",
        "carries",
        "src/a.rs",
        "x",
        "worker\t\tdifferent",
    )])?;
    let TiesMerged::Met(dual_add) = add_ours.merged(&empty_base, &add_theirs) else {
        return Err("expected dual-add conflict");
    };
    assert_eq!(dual_add.standing(MergeSide::Ours), add_ours);
    assert_eq!(dual_add.standing(MergeSide::Theirs), add_theirs);
    Ok(())
}

fn assert_only_lines(rendered: &str, allowed: &[&str]) {
    assert!(rendered.starts_with(&format!("{HEADER}\n")));
    for l in rendered.lines() {
        assert!(allowed.contains(&l), "unexpected line: {l}");
    }
}

fn assert_marked_block_shapes(base: &TiesTable, calm: &str) -> Check {
    // Multi-row conflict blocks hold distinct non-blank rows in key order without interleaving.
    let ours_c = host("aaaaaaa1", "carries", "src/c.rs", "x");
    let ours_d = host("aaaaaaa1", "carries", "src/d.rs", "x");
    let theirs_e = host("aaaaaaa1", "carries", "src/e.rs", "x");
    let theirs_f = host("aaaaaaa1", "carries", "src/f.rs", "x");
    let multi_ours = table_of(&[ours_d.clone(), ours_c.clone(), calm.to_owned()])?;
    let multi_theirs = table_of(&[theirs_f.clone(), theirs_e.clone(), calm.to_owned()])?;
    let TiesMerged::Met(multi_meeting) = multi_ours.merged(base, &multi_theirs) else {
        return Err("expected multi-row move conflict");
    };
    let multi_plain = Whole::printed(&multi_meeting.marked(None, None)).0;
    let allowed = [
        HEADER,
        "<<<<<<< ours",
        "=======",
        ">>>>>>> theirs",
        calm,
        &ours_c,
        &ours_d,
        &theirs_e,
        &theirs_f,
    ];
    assert_only_lines(&multi_plain, &allowed);
    assert!(multi_plain.contains(&format!(
        "<<<<<<< ours\n{ours_c}\n{ours_d}\n=======\n{theirs_e}\n{theirs_f}\n>>>>>>> theirs"
    )));
    assert_eq!(multi_plain.lines().filter(|l| *l == calm).count(), 1);

    // Empty theirs side renders directly from the separator to the closing marker.
    let edit_base = table_of(&[host("aaaaaaa1", "carries", "src/a.rs", "x")])?;
    let edited = line("aaaaaaa1", "carries", "src/a.rs", "x", "worker");
    let edit_ours = table_of(std::slice::from_ref(&edited))?;
    let TiesMerged::Met(del_meeting) = edit_ours.merged(&edit_base, &TiesTable::default()) else {
        return Err("expected edit-delete conflict");
    };
    let del_plain = Whole::printed(&del_meeting.marked(None, None)).0;
    assert_only_lines(
        &del_plain,
        &[HEADER, "<<<<<<< ours", "=======", ">>>>>>> theirs", &edited],
    );
    assert!(del_plain.contains(&format!("<<<<<<< ours\n{edited}\n=======\n>>>>>>> theirs")));
    Ok(())
}

#[test]
fn marked_conflict_text_labels_calm_rows_and_anchored_unread() -> Check {
    let calm = host("aaaaaaa9", "carries", "src/z.rs", "calm");
    let base = table_of(&[host("aaaaaaa1", "carries", "src/a.rs", "x"), calm.clone()])?;
    let ours_raw = format!(
        "{HEADER}\n{}\nbad-line-after-c\n{calm}\n",
        host("aaaaaaa1", "carries", "src/c.rs", "x"),
    );
    let ours = TiesTable::read_bytes(ours_raw.as_bytes()).map_err(|_| "ours reads")?;
    let theirs = table_of(&[host("aaaaaaa1", "carries", "src/b.rs", "x"), calm.clone()])?;
    let TiesMerged::Met(meeting) = ours.merged(&base, &theirs) else {
        return Err("expected conflict");
    };

    let ours_move = host("aaaaaaa1", "carries", "src/c.rs", "x");
    let theirs_move = host("aaaaaaa1", "carries", "src/b.rs", "x");
    let labeled = Whole::printed(&meeting.marked(Some(&cell("mine")?), Some(&cell("yours")?))).0;
    let labeled_allowed = [
        HEADER,
        "<<<<<<< mine",
        "=======",
        ">>>>>>> yours",
        "bad-line-after-c",
        &calm,
        &ours_move,
        &theirs_move,
    ];
    assert_only_lines(&labeled, &labeled_allowed);
    assert!(labeled.contains(&format!(
        "<<<<<<< mine\n{ours_move}\n=======\n{theirs_move}\n>>>>>>> yours"
    )));
    assert!(TiesTable::read_bytes(labeled.as_bytes()).is_err());

    let plain = Whole::printed(&meeting.marked(None, None)).0;
    let plain_allowed = [
        HEADER,
        "<<<<<<< ours",
        "=======",
        ">>>>>>> theirs",
        "bad-line-after-c",
        &calm,
        &ours_move,
        &theirs_move,
    ];
    assert_only_lines(&plain, &plain_allowed);
    assert!(plain.contains(&format!(
        "<<<<<<< ours\n{ours_move}\n=======\n{theirs_move}\n>>>>>>> theirs"
    )));
    assert_eq!(
        plain.lines().filter(|l| l.starts_with("<<<<<<< ")).count(),
        1
    );
    assert!(TiesTable::read_bytes(plain.as_bytes()).is_err());
    assert_eq!(plain.lines().filter(|l| *l == calm).count(), 1);
    assert!(has_line(&plain, "bad-line-after-c"));
    let mut section = 0u8;
    for l in plain.lines() {
        if l.starts_with("<<<<<<< ") {
            section = 1;
        } else if l == "=======" {
            section = 2;
        } else if l.starts_with(">>>>>>> ") {
            section = 0;
        } else if section != 0 {
            assert_ne!(l, calm);
            assert_ne!(l, "bad-line-after-c");
        }
    }
    assert_marked_block_shapes(&base, &calm)
}

#[test]
fn a_merge_of_confirmations_drops_only_the_rows_both_sides_changed_apart() -> Check {
    let table = |rows: &[&str]| {
        let text = format!("# fair-confirmed 1\n{}\n", rows.join("\n"));
        ConfirmedTable::read_bytes(text.as_bytes()).map_err(|_| "a confirmed table")
    };
    let was = "aaaaaaa1\tbbbbbbb1:src/a.rs\tx\t00000001";
    let [mine, yours] = ["0000000a", "0000000b"].map(|hash| was.replace("00000001", hash));
    let [added, seen] = [
        "aaaaaaa2\tbbbbbbb1:src/a.rs\ty\t00000002",
        "aaaaaaa3\t00000003",
    ];
    let base = table(&[was])?;

    // One side's change, removal and addition each stay, and so does what both did alike.
    let (merged, dropped) = table(&[&mine, seen])?.merged(&base, &table(&[was, added, seen])?);
    assert_eq!(merged, table(&[&mine, added, seen])?);
    assert!(dropped.is_empty());
    let (merged, dropped) = base.merged(&base, &table(&[seen])?);
    assert_eq!((merged, dropped.len()), (table(&[seen])?, 0));

    for theirs in [vec![yours.as_str(), added], vec![added]] {
        let (ours, theirs) = (table(&[&mine])?, table(&theirs)?);
        for (one, other) in [(&ours, &theirs), (&theirs, &ours)] {
            let (merged, dropped) = one.merged(&base, other);
            assert_eq!(merged, table(&[added])?);
            assert_eq!(dropped, [key("aaaaaaa1")?].into());
        }
    }
    Ok(())
}

#[test]
fn a_line_of_theirs_that_does_not_read_removes_no_row() -> Check {
    let (x, y, z) = (
        host("aaaaaaa1", "carries", "src/a.rs", "x"),
        host("aaaaaaa2", "carries", "src/b.rs", "y"),
        host("aaaaaaa3", "carries", "src/c.rs", "z"),
    );
    let damaged = y.replace("carries", "carrie");
    let base = table_of(&[x.clone(), y.clone()])?;
    let ours = table_of(&[x.clone(), y.clone(), z.clone()])?;
    // Theirs damaged one row, in its role, its node or its item, and changed nothing else.
    for line in [
        damaged.clone(),
        y.replace("aaaaaaa2", "aaaaaaa"),
        y.replace("\ty\tcarries", " y carries"),
    ] {
        let theirs = table_of(&[x.clone(), line])?;
        assert_eq!(ours.merged(&base, &theirs), TiesMerged::Same);
        assert_eq!(base.merged(&base, &theirs), TiesMerged::Same);
    }
    // A row that no damaged line may be is removed as theirs says.
    let theirs = table_of(std::slice::from_ref(&damaged))?;
    let merged = standing_side(ours.merged(&base, &theirs), MergeSide::Ours)?;
    assert_eq!(merged, table_of(&[y.clone(), z.clone()])?);
    // What theirs says in the lines that read still lands.
    let added = host("aaaaaaa4", "carries", "src/d.rs", "w");
    let theirs = table_of(&[x.clone(), damaged.clone(), added.clone()])?;
    let merged = standing_side(ours.merged(&base, &theirs), MergeSide::Theirs)?;
    assert_eq!(merged, table_of(&[x.clone(), y.clone(), z, added])?);
    // A line that did not read before the branch hides no removal made on it.
    let base = table_of(&[x.clone(), y, damaged.clone()])?;
    let theirs = table_of(&[x.clone(), damaged.clone()])?;
    let merged = standing_side(base.merged(&base, &theirs), MergeSide::Ours)?;
    assert_eq!(render(&merged), render(&table_of(&[x, damaged])?));
    Ok(())
}

#[test]
fn merges_preserve_ours_unread_and_ignore_theirs() -> Check {
    let a = host("aaaaaaa1", "carries", "src/a.rs", "x");
    let b = host("aaaaaaa2", "carries", "src/b.rs", "y");
    let base = table_of(&[a.clone(), "old junk".to_owned()])?;
    let theirs_clean = table_of(&[a.clone(), b.clone()])?;
    assert!(has_line(
        &render(&standing_side(
            base.merged(&base, &theirs_clean),
            MergeSide::Ours
        )?),
        "old junk"
    ));

    let clean = table_of(std::slice::from_ref(&a))?;
    let theirs_junk = table_of(&[a.clone(), "junk of theirs".to_owned()])?;
    assert_eq!(clean.merged(&clean, &theirs_junk), TiesMerged::Same);

    let ours = table_of(&[a, "junk of ours".to_owned()])?;
    let theirs = table_of(&[b, "junk of theirs".to_owned()])?;
    for side in [MergeSide::Ours, MergeSide::Theirs] {
        let out = render(&standing_side(
            ours.merged(&TiesTable::default(), &theirs),
            side,
        )?);
        assert!(has_line(&out, "junk of ours"));
        assert!(!has_line(&out, "junk of theirs"));
    }

    let c_base = table_of(&[host("aaaaaaa1", "carries", "src/a.rs", "x")])?;
    let c_ours = table_of(&[host("aaaaaaa1", "carries", "src/a.rs", "y")])?;
    let c_theirs = table_of(&[
        host("aaaaaaa1", "carries", "src/a.rs", "z"),
        "junk of theirs".to_owned(),
    ])?;
    let TiesMerged::Met(meeting) = c_ours.merged(&c_base, &c_theirs) else {
        return Err("expected meeting");
    };
    assert!(!has_line(
        &Whole::printed(&meeting.marked(None, None)).0,
        "junk of theirs"
    ));
    for side in [MergeSide::Ours, MergeSide::Theirs] {
        assert!(!has_line(
            &render(&meeting.standing(side)),
            "junk of theirs"
        ));
    }
    Ok(())
}
