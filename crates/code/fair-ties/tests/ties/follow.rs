//! Commit following (`CommitSpan::follow`) and move application (`TiesEditing::move_rows`) tests.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use fair_base::{Rename, RepoPath};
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
    let prior = format!("{}\npub fn keep() {{}}\n", long_fn("alpha", 7));
    let after_other = format!("pub fn elsewhere() {{}}\n\n{appeared}");
    let prior = with_manifest(&[
        ("crates/x/src/lib.rs", prior.as_str()),
        ("crates/x/src/other.rs", "pub fn elsewhere() {}\n"),
    ]);
    let after = with_manifest(&[
        ("crates/x/src/lib.rs", "pub fn keep() {}\n"),
        ("crates/x/src/other.rs", after_other.as_str()),
    ]);
    let lines = [host("aaaaaaa1", "carries", "src/lib.rs", "alpha")];
    follow(
        &prior,
        &after,
        &lines,
        &[],
        &["crates/x/src/lib.rs", "crates/x/src/other.rs"],
    )
}

fn assert_no_move_lands_without_its_code(moves: &Moves, lines: &[String]) -> Check {
    let bare = World::new(&with_manifest(&[]), lines, &nine_nodes())?;
    let mut editing = TiesEditing::over(bare.parts());
    editing.move_rows(moves).map_err(|_| "moves that read")?;
    assert!(editing.table().is_none());
    assert_eq!(rows_now(&editing), sorted_rows(lines)?);
    Ok(())
}

#[test]
fn vanished_and_moved_items_keep_metadata_and_refuse_cross_kind() -> Check {
    // A vanished item asks instead of moving.
    let vanished = follow(
        &with_manifest(&[("crates/x/src/lib.rs", "pub fn alpha() {}\n")]),
        &with_manifest(&[("crates/x/src/lib.rs", "pub fn unrelated() {}\n")]),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "alpha")],
        &[],
        &["crates/x/src/lib.rs"],
    )?;
    assert!(!vanished.has_moved);
    assert_eq!(
        vanished.asked,
        vec![carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?]
    );

    // Moved items preserve node, role, recorder, reason, and orphan `none` holder.
    let prior = with_manifest(&[
        (
            "crates/x/src/lib.rs",
            "pub fn alpha() {}\npub fn orphan_fn() {}\n",
        ),
        ("crates/x/src/other.rs", "pub fn stay() {}\n"),
    ]);
    let after = with_manifest(&[
        ("crates/x/src/lib.rs", "pub fn stay_here() {}\n"),
        (
            "crates/x/src/other.rs",
            "pub fn stay() {}\npub fn alpha() {}\npub fn orphan_fn() {}\n",
        ),
    ]);
    let lines = [
        line(
            "aaaaaaa1",
            "tests",
            "src/lib.rs",
            "alpha",
            "worker\t\trelied_on: alpha",
        ),
        format!(".\t{DELIVERABLE}:src/lib.rs\torphan_fn\tnone\thost"),
    ];
    let moved = follow(
        &prior,
        &after,
        &lines,
        &[],
        &["crates/x/src/lib.rs", "crates/x/src/other.rs"],
    )?;
    assert!(moved.has_moved);
    assert_eq!(moved.asked, Vec::new());
    let mut got = moved.moved;
    got.sort();
    let test_tie = |file| -> Result<Tie, &'static str> {
        Ok(Tie::code(
            key("aaaaaaa1")?,
            CodeRole::TESTS,
            at(file, Some("alpha"))?,
            Recorder::Worker,
            Some(cell("relied_on: alpha")?),
        ))
    };
    let orphan_tie = |file| -> Result<Tie, &'static str> {
        Tie::of(
            None,
            TieRole::NONE,
            Some((key(DELIVERABLE)?, Some(Place::File(rel(file)?)))),
            Some(cell("orphan_fn")?),
            Recorder::Host,
            None,
        )
        .map_err(|_| "orphan")
    };
    let mut want = vec![
        (test_tie("src/lib.rs")?, test_tie("src/other.rs")?),
        (orphan_tie("src/lib.rs")?, orphan_tie("src/other.rs")?),
    ];
    want.sort();
    assert_eq!(got, want);

    // A struct with the same name as a vanished function is a different kind, so it asks.
    let cross_kind = follow(
        &with_manifest(&[
            ("crates/x/src/a.rs", "pub fn thing() {}\n"),
            ("crates/x/src/b.rs", "pub fn other() {}\n"),
        ]),
        &with_manifest(&[
            ("crates/x/src/a.rs", "pub fn other_a() {}\n"),
            (
                "crates/x/src/b.rs",
                "pub fn other() {}\npub struct thing;\n",
            ),
        ]),
        &[host("aaaaaaa1", "carries", "src/a.rs", "thing")],
        &[],
        &["crates/x/src/a.rs", "crates/x/src/b.rs"],
    )?;
    assert!(!cross_kind.has_moved);
    assert_eq!(
        cross_kind.asked,
        vec![carries("aaaaaaa1", "src/a.rs", Some("thing"))?]
    );
    Ok(())
}

#[test]
fn outline_languages_and_data_files_resolve_and_follow() -> Check {
    for (name, item, source) in [
        (
            "jobs.py",
            "Job.run",
            "class Job:\n    def run(self): pass\n",
        ),
        ("Job.java", "Job.run", "class Job {\n    void run() {}\n}\n"),
        ("Job.kt", "Job.run", "class Job {\n    fun run() {}\n}\n"),
        (
            "job.cpp",
            "ns::Job::run",
            "namespace ns {\nclass Job {\n  void run();\n};\n}\n",
        ),
        ("jobs.ts", "Job.run", "class Job {\n  run(): void {}\n}\n"),
    ] {
        let rel_path = format!("src/{name}");
        let repo_path = format!("crates/x/{rel_path}");
        let row_lines = [host("aaaaaaa1", "carries", &rel_path, item)];
        let is_fallen = |src: String| -> Result<bool, &'static str> {
            let read =
                World::new(&[(repo_path.as_str(), src)], &row_lines, &nine_nodes())?.read()?;
            Ok(read
                .of_node(key("aaaaaaa1")?)
                .next()
                .ok_or("row")?
                .fallen()
                .is_some())
        };
        assert!(!is_fallen(source.to_owned())?, "{name}");
        assert!(is_fallen(source.replace("run", "go"))?, "{name}");
    }

    let data_followed = follow(
        &[
            (
                "crates/x/api/old.proto",
                "message Request { string id = 1; }\nmessage Gone { int32 n = 1; }\n".to_owned(),
            ),
            (
                "crates/x/conf/a.json",
                r#"{"server": {"port": 1}, "gone": 2}"#.to_owned(),
            ),
        ],
        &[
            (
                "crates/x/api/new.proto",
                "message Request { string id = 1; string name = 2; }\n".to_owned(),
            ),
            (
                "crates/x/conf/b.json",
                r#"{"server": {"port": 2}}"#.to_owned(),
            ),
        ],
        &[
            host("aaaaaaa1", "carries", "api/old.proto", "Request"),
            host("aaaaaaa2", "carries", "api/old.proto", "Gone"),
            host("aaaaaaa3", "carries", "conf/a.json", "/server/port"),
            host("aaaaaaa4", "carries", "conf/a.json", "/gone"),
        ],
        &[
            ("crates/x/api/old.proto", "crates/x/api/new.proto"),
            ("crates/x/conf/a.json", "crates/x/conf/b.json"),
        ],
        &[],
    )?;
    let (mut data_moved, mut data_asked) = (data_followed.moved, data_followed.asked);
    data_moved.sort();
    data_asked.sort();
    let mut want_data = vec![
        (
            carries("aaaaaaa1", "api/old.proto", Some("Request"))?,
            carries("aaaaaaa1", "api/new.proto", Some("Request"))?,
        ),
        (
            carries("aaaaaaa3", "conf/a.json", Some("/server/port"))?,
            carries("aaaaaaa3", "conf/b.json", Some("/server/port"))?,
        ),
    ];
    let mut want_asked = vec![
        carries("aaaaaaa2", "api/old.proto", Some("Gone"))?,
        carries("aaaaaaa4", "conf/a.json", Some("/gone"))?,
    ];
    want_data.sort();
    want_asked.sort();
    assert_eq!((data_moved, data_asked), (want_data, want_asked));
    Ok(())
}

#[test]
fn long_item_similarity_token_threshold_margin_and_non_test_guard() -> Check {
    // Boundary at LEAST_TOKENS = 20: a 22-token renamed function follows; a <=20-token one asks.
    let just_over = |name: &str| {
        format!("pub fn {name}(x: u32) -> u32 {{\n    let a = x + 7;\n    a + 7\n}}\n")
    };
    let over_res = follow(
        &with_manifest(&[("crates/x/src/lib.rs", &just_over("alpha"))]),
        &with_manifest(&[("crates/x/src/lib.rs", &just_over("renamed_alpha"))]),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "alpha")],
        &[],
        &["crates/x/src/lib.rs"],
    )?;
    assert_eq!(
        over_res.moved,
        vec![(
            carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?,
            carries("aaaaaaa1", "src/lib.rs", Some("renamed_alpha"))?,
        )]
    );
    assert_eq!(over_res.asked, Vec::new());

    let short = |name: &str| format!("pub fn {name}(x: u32) -> u32 {{ x + 7 }}\n");
    let short_res = follow(
        &with_manifest(&[("crates/x/src/lib.rs", &short("alpha"))]),
        &with_manifest(&[("crates/x/src/lib.rs", &short("renamed_alpha"))]),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "alpha")],
        &[],
        &["crates/x/src/lib.rs"],
    )?;
    assert!(!short_res.has_moved);
    assert_eq!(
        short_res.asked,
        vec![carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?]
    );

    // Tied matches, runner-up within 1/20, and test-only candidates all ask instead of moving.
    let alpha = carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?;
    let top = long_fn("top_match", 7);
    let too_close = "pub fn runner_up(x: u32) -> u32 {\n    let a = x + 8;\n    let b = a * 7;\n    \
         let c = b - 7;\n    a + b + c\n}\n";
    for ambiguous in [
        format!(
            "{}\n{}",
            long_fn("renamed_one", 7),
            long_fn("renamed_two", 7)
        ),
        format!("{top}\n{too_close}"),
        "#[cfg(test)]\nfn alpha() {}".to_owned(),
    ] {
        let res = follow_long_alpha(&ambiguous)?;
        assert!(!res.has_moved);
        assert_eq!(res.asked, vec![alpha.clone()]);
    }

    // Same-named non-test function moves; clear winner >= 1/20 ahead of runner-up moves.
    let named = follow_long_alpha("fn alpha() {}")?;
    assert_eq!(
        named.moved,
        vec![(
            alpha.clone(),
            carries("aaaaaaa1", "src/other.rs", Some("alpha"))?,
        )]
    );
    let clear = follow_long_alpha(&format!("{top}\n{}", long_fn("runner_up", 8)))?;
    assert_eq!(
        clear.moved,
        vec![(
            alpha,
            carries("aaaaaaa1", "src/other.rs", Some("top_match"))?,
        )]
    );
    assert_eq!(clear.asked, Vec::new());

    // When two new items share the old name, body similarity breaks the tie.
    let dup_named = follow(
        &with_manifest(&[
            (
                "crates/x/src/lib.rs",
                &format!("{}\npub fn keep() {{}}\n", long_fn("alpha", 7)),
            ),
            ("crates/x/src/a.rs", "pub fn a() {}\n"),
            ("crates/x/src/b.rs", "pub fn b() {}\n"),
        ]),
        &with_manifest(&[
            ("crates/x/src/lib.rs", "pub fn keep() {}\n"),
            (
                "crates/x/src/a.rs",
                &format!("pub fn a() {{}}\n{}", long_fn("alpha", 7)),
            ),
            ("crates/x/src/b.rs", "pub fn b() {}\npub fn alpha() {}\n"),
        ]),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "alpha")],
        &[],
        &[
            "crates/x/src/lib.rs",
            "crates/x/src/a.rs",
            "crates/x/src/b.rs",
        ],
    )?;
    assert_eq!(
        dup_named.moved,
        vec![(
            carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?,
            carries("aaaaaaa1", "src/a.rs", Some("alpha"))?,
        )]
    );
    Ok(())
}

/// Follows one commit of `src/lib.rs` from `prior` to `after`, with a row of a node of its own for each of `items`.
fn follow_lib(prior: &str, after: &str, items: &[&str]) -> Result<Followed, &'static str> {
    let lines: Vec<String> = (items.iter().zip(nine_nodes()))
        .map(|(item, node)| host(&node, "carries", "src/lib.rs", item))
        .collect();
    follow(
        &with_manifest(&[("crates/x/src/lib.rs", prior)]),
        &with_manifest(&[("crates/x/src/lib.rs", after)]),
        &lines,
        &[],
        &["crates/x/src/lib.rs"],
    )
}

fn lib_moves(moves: &[(&str, &str, &str)]) -> Result<Vec<(Tie, Tie)>, &'static str> {
    (moves.iter())
        .map(|(node, was, now)| {
            Ok((
                carries(node, "src/lib.rs", Some(was))?,
                carries(node, "src/lib.rs", Some(now))?,
            ))
        })
        .collect()
}

#[test]
fn a_shared_name_moves_a_row_only_within_its_type() -> Check {
    // The only new `new` is another type's, so the row asks.
    let other_type = follow_lib(
        "pub struct A;\npub struct B;\nimpl A { pub fn new() -> A { A } }\n",
        "pub struct A;\npub struct B;\nimpl B { pub fn new() -> B { B } }\n",
        &["A::new"],
    )?;
    assert!(!other_type.has_moved);
    assert_eq!(
        other_type.asked,
        vec![carries("aaaaaaa1", "src/lib.rs", Some("A::new"))?]
    );

    // Two traits' methods of one name on one type are two items.
    let shown = |tr: &str, body: &str| {
        format!(
            "use std::fmt;\npub struct A {{ x: u8 }}\nimpl fmt::{tr} for A {{\n    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {{ {body} }}\n}}\n"
        )
    };
    let other_trait = follow_lib(
        &shown(
            "Debug",
            "f.debug_struct(\"A\").field(\"x\", &self.x).finish()",
        ),
        &shown(
            "Display",
            "if self.x > 9 { return Ok(()); } f.write_str(\"a\")",
        ),
        &["<A as fmt::Debug>::fmt"],
    )?;
    assert_eq!((other_trait.has_moved, other_trait.asked.len()), (false, 1));

    // A method goes along to an impl of its type in another file, however short.
    let into_trait = follow(
        &with_manifest(&[
            (
                "crates/x/src/lib.rs",
                "pub struct A;\nimpl A { pub fn id(&self) -> u8 { 1 } }\n",
            ),
            (
                "crates/x/src/other.rs",
                "pub trait Named { fn id(&self) -> u8; }\n",
            ),
        ]),
        &with_manifest(&[
            ("crates/x/src/lib.rs", "pub struct A;\n"),
            (
                "crates/x/src/other.rs",
                "pub trait Named { fn id(&self) -> u8; }\nimpl Named for super::A { fn id(&self) -> u8 { 2 } }\n",
            ),
        ]),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "A::id")],
        &[],
        &["crates/x/src/lib.rs", "crates/x/src/other.rs"],
    )?;
    assert_eq!(
        into_trait.moved,
        vec![(
            carries("aaaaaaa1", "src/lib.rs", Some("A::id"))?,
            carries("aaaaaaa1", "src/other.rs", Some("<A as Named>::id"))?,
        )]
    );
    Ok(())
}

#[test]
fn two_spellings_of_one_method_are_each_followed_on_their_own() -> Check {
    let body = "(&self, text: &str) -> usize {\n        let mut found = 0;\n        for word in text.split(' ') {\n            if word.starts_with('a') { found += word.len(); }\n        }\n        found\n    }";
    let prior = format!(
        "pub struct Thing;\nimpl Thing {{\n    pub fn run{body}\n}}\n{}",
        long_fn("helper", 7)
    );
    // The method's body goes to `walk`, and `helper` takes the name `run` outside the type.
    let after = format!(
        "pub struct Thing;\nimpl Thing {{\n    pub fn walk{body}\n    pub fn run(&self) -> u8 {{ 0 }}\n}}\n{}",
        long_fn("run", 7)
    );
    let walked = |node| -> Result<(Tie, Tie), &'static str> {
        Ok((
            carries(node, "src/lib.rs", Some("run"))?,
            carries(node, "src/lib.rs", Some("Thing::walk"))?,
        ))
    };
    for (items, mover) in [
        (["run", "Thing::run"], "aaaaaaa1"),
        (["Thing::run", "run"], "aaaaaaa2"),
    ] {
        let together = follow_lib(&prior, &after, &items)?;
        assert_eq!(together.moved, vec![walked(mover)?]);
        assert_eq!(together.asked, Vec::new());
    }
    let free = follow_lib(&prior, &after, &["run"])?;
    assert_eq!(free.moved, vec![walked("aaaaaaa1")?]);
    let method = follow_lib(&prior, &after, &["Thing::run"])?;
    assert!(!method.has_moved && method.asked.is_empty());
    Ok(())
}

#[test]
fn a_short_item_goes_along_between_modules() -> Check {
    // A module written in the file moves to a file of its own.
    let extracted = follow(
        &with_manifest(&[(
            "crates/x/src/lib.rs",
            "pub mod config { pub fn port() -> u16 { 8080 } }\n",
        )]),
        &with_manifest(&[
            ("crates/x/src/lib.rs", "pub mod config;\n"),
            ("crates/x/src/config.rs", "pub fn port() -> u16 { 8080 }\n"),
        ]),
        &[host("aaaaaaa1", "carries", "src/lib.rs", "config::port")],
        &[],
        &["crates/x/src/lib.rs", "crates/x/src/config.rs"],
    )?;
    assert_eq!(
        extracted.moved,
        vec![(
            carries("aaaaaaa1", "src/lib.rs", Some("config::port"))?,
            carries("aaaaaaa1", "src/config.rs", Some("port"))?,
        )]
    );

    // A constant of the file goes into a module of it, and no type's constant takes its row.
    let inward = follow_lib(
        "pub const PORT: u16 = 1;\n",
        "pub mod net { pub const PORT: u16 = 2; }\n",
        &["PORT"],
    )?;
    assert!(!inward.has_moved && inward.asked.is_empty());
    let into_type = follow_lib(
        "pub const PORT: u16 = 1;\npub struct A;\n",
        "pub struct A;\nimpl A { pub const PORT: u16 = 2; }\n",
        &["PORT"],
    )?;
    assert!(!into_type.has_moved);
    Ok(())
}

#[test]
fn a_row_gives_way_only_where_nothing_it_says_is_lost() -> Check {
    // One node is tied to both functions, the second goes and the first takes its name.
    let (one, two) = (
        long_fn("run_one", 7),
        "pub fn run_two(text: &str) -> usize {\n    let mut found = 0;\n    for word in text.split(' ') {\n        if word.starts_with('a') { found += word.len(); }\n    }\n    found\n}\n",
    );
    let prior = with_manifest(&[("crates/x/src/lib.rs", &format!("{one}\n{two}"))]);
    let after = with_manifest(&[("crates/x/src/lib.rs", &long_fn("run_two", 7))]);
    let held = host("aaaaaaa1", "carries", "src/lib.rs", "run_two");
    for (tail, moves) in [("worker", true), ("worker\t\tthe reason", false)] {
        let lines = [
            line("aaaaaaa1", "carries", "src/lib.rs", "run_one", tail),
            held.clone(),
        ];
        let before = World::new(&prior, &lines, &nine_nodes())?;
        let later = World::new(&after, &lines, &nine_nodes())?;
        let found = moves_between(&before, &later, &[], &["crates/x/src/lib.rs"])?;
        assert_eq!(
            (found.has_moved(), found.asked.len()),
            (moves, usize::from(!moves))
        );
        let mut editing = TiesEditing::over(later.parts());
        editing.move_rows(&found).map_err(|_| "moves that read")?;
        let kept = if moves { &lines[1..] } else { &lines[..] };
        assert_eq!(rows_now(&editing), sorted_rows(kept)?);
    }
    Ok(())
}

#[test]
fn rows_go_with_code_whose_name_another_item_takes() -> Check {
    let (one, two) = (
        |name: &str| long_fn(name, 7),
        |name: &str| {
            format!(
                "pub fn {name}(text: &str) -> usize {{\n    let mut found = 0;\n    for word in text.split(' ') {{\n        if word.starts_with('a') {{ found += word.len(); }}\n    }}\n    found\n}}\n"
            )
        },
    );
    let pair = |alpha: String, beta: String| format!("{alpha}\n{beta}");

    // Two functions swap names.
    let swapped = follow_lib(
        &pair(one("alpha"), two("beta")),
        &pair(two("alpha"), one("beta")),
        &["alpha", "beta"],
    )?;
    assert_eq!(
        swapped.moved,
        lib_moves(&[("aaaaaaa1", "alpha", "beta"), ("aaaaaaa2", "beta", "alpha")])?
    );
    assert_eq!(swapped.asked, Vec::new());

    // `beta` takes a new name and `alpha` takes the one it leaves.
    let shifted = follow_lib(
        &pair(one("alpha"), two("beta")),
        &pair(one("beta"), two("gamma")),
        &["alpha", "beta"],
    )?;
    assert_eq!(
        shifted.moved,
        lib_moves(&[("aaaaaaa1", "alpha", "beta"), ("aaaaaaa2", "beta", "gamma")])?
    );

    // `alpha` is deleted and `beta` takes its name: the row of `alpha` has nowhere to go and stays.
    let replaced = follow_lib(
        &pair(one("alpha"), two("beta")),
        &two("alpha"),
        &["alpha", "beta"],
    )?;
    assert_eq!(replaced.moved, lib_moves(&[("aaaaaaa2", "beta", "alpha")])?);
    assert_eq!(replaced.asked, Vec::new());

    // The body of `alpha` goes to a new helper that `alpha` calls. The code under its name is no other item's, so the row stays.
    let wrapped = follow_lib(
        &one("alpha"),
        &pair(
            "pub fn alpha(x: u32) -> u32 { alpha_of(x) }\n".to_owned(),
            one("alpha_of"),
        ),
        &["alpha"],
    )?;
    assert!(!wrapped.has_moved && wrapped.asked.is_empty());
    Ok(())
}

#[test]
fn whole_file_rows_follow_siblings_and_ask_on_split() -> Check {
    // Only a standing sibling of the same node keeps a whole-file row in place.
    let prior = with_manifest(&[(
        "crates/x/src/lib.rs",
        "pub fn alpha() {}\n\npub fn beta() {}\n",
    )]);
    let after = with_manifest(&[
        ("crates/x/src/lib.rs", "pub fn beta() {}\n"),
        ("crates/x/src/moved.rs", "pub fn alpha() {}\n"),
    ]);
    let changed = ["crates/x/src/lib.rs", "crates/x/src/moved.rs"];
    for (sibling_node, sibling_item, stays_in_place) in [
        ("aaaaaaa1", "gamma", false),
        ("aaaaaaa1", "beta", true),
        ("aaaaaaa2", "beta", false),
    ] {
        let lines = [
            host("aaaaaaa1", "carries", "src/lib.rs", ""),
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            host(sibling_node, "carries", "src/lib.rs", sibling_item),
        ];
        let followed = follow(&prior, &after, &lines, &[], &changed)?;
        assert_eq!(followed.asked, Vec::new());
        let alpha_move = (
            carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?,
            carries("aaaaaaa1", "src/moved.rs", Some("alpha"))?,
        );
        let mut moved = followed.moved;
        moved.sort();
        if stays_in_place {
            assert_eq!(moved, vec![alpha_move]);
        } else {
            let mut want = vec![
                alpha_move,
                (
                    whole("aaaaaaa1", "src/lib.rs")?,
                    whole("aaaaaaa1", "src/moved.rs")?,
                ),
            ];
            want.sort();
            assert_eq!(moved, want);
        }
    }

    // An in-place sibling rename keeps the whole-file row in place.
    let in_place = follow(
        &with_manifest(&[("crates/x/src/a.rs", &long_fn("alpha", 11))]),
        &with_manifest(&[("crates/x/src/a.rs", &long_fn("beta", 11))]),
        &[
            host("aaaaaaa1", "carries", "src/a.rs", ""),
            host("aaaaaaa1", "carries", "src/a.rs", "alpha"),
        ],
        &[],
        &["crates/x/src/a.rs"],
    )?;
    assert_eq!(
        in_place.moved,
        vec![(
            carries("aaaaaaa1", "src/a.rs", Some("alpha"))?,
            carries("aaaaaaa1", "src/a.rs", Some("beta"))?,
        )]
    );
    assert_eq!(in_place.asked, Vec::new());

    // When a file's items split across two files, the whole-file row is asked about.
    let split = follow(
        &with_manifest(&[(
            "crates/x/src/lib.rs",
            "pub fn alpha() {}\n\npub fn beta() {}\n",
        )]),
        &with_manifest(&[
            ("crates/x/src/one.rs", "pub fn alpha() {}\n"),
            ("crates/x/src/two.rs", "pub fn beta() {}\n"),
        ]),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", ""),
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            host("aaaaaaa1", "carries", "src/lib.rs", "beta"),
        ],
        &[],
        &[
            "crates/x/src/lib.rs",
            "crates/x/src/one.rs",
            "crates/x/src/two.rs",
        ],
    )?;
    assert_eq!(split.asked, vec![whole("aaaaaaa1", "src/lib.rs")?]);
    assert_other_file_sibling_does_not_pin_whole_file()
}

fn assert_other_file_sibling_does_not_pin_whole_file() -> Check {
    let other_file = follow(
        &with_manifest(&[
            ("crates/x/src/lib.rs", "pub fn alpha() {}\n"),
            ("crates/x/src/stay.rs", "pub fn beta() {}\n"),
        ]),
        &with_manifest(&[
            ("crates/x/src/lib.rs", "pub fn unrelated() {}\n"),
            ("crates/x/src/moved.rs", "pub fn alpha() {}\n"),
            (
                "crates/x/src/stay.rs",
                "pub fn beta() {}\npub fn extra() {}\n",
            ),
        ]),
        &[
            host("aaaaaaa1", "carries", "src/lib.rs", ""),
            host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
            host("aaaaaaa1", "carries", "src/stay.rs", "beta"),
        ],
        &[],
        &[
            "crates/x/src/lib.rs",
            "crates/x/src/moved.rs",
            "crates/x/src/stay.rs",
        ],
    )?;
    assert!(other_file.moved.contains(&(
        whole("aaaaaaa1", "src/lib.rs")?,
        whole("aaaaaaa1", "src/moved.rs")?
    )));
    assert_eq!(other_file.asked, Vec::new());
    Ok(())
}

#[test]
fn rename_chains_cycles_and_move_rows_fixpoint() -> Check {
    // a -> b and c -> a while the node already holds b: the row from a goes, and c lands on a.
    let prior_b = with_manifest(&[
        ("crates/x/src/a.rs", "pub fn alpha() {}\n"),
        ("crates/x/src/c.rs", "pub fn gamma() {}\n"),
    ]);
    let after_b = with_manifest(&[
        ("crates/x/src/a.rs", "pub fn gamma() {}\n"),
        ("crates/x/src/b.rs", "pub fn alpha() {}\n"),
    ]);
    let followed_b = [
        host("aaaaaaa1", "carries", "src/a.rs", ""),
        host("aaaaaaa1", "carries", "src/c.rs", ""),
    ];
    let blocked_moves = moves_between(
        &World::new(&prior_b, &followed_b, &nine_nodes())?,
        &World::new(&after_b, &followed_b, &nine_nodes())?,
        &[
            ("crates/x/src/a.rs", "crates/x/src/b.rs"),
            ("crates/x/src/c.rs", "crates/x/src/a.rs"),
        ],
        &["crates/x/src/a.rs", "crates/x/src/b.rs"],
    )?;
    assert_eq!(blocked_moves.moved_pairs().count(), 2);
    let held_b = [
        host("aaaaaaa1", "carries", "src/a.rs", ""),
        host("aaaaaaa1", "carries", "src/b.rs", ""),
        host("aaaaaaa1", "carries", "src/c.rs", ""),
    ];
    let cur_b = World::new(&after_b, &held_b, &nine_nodes())?;
    let mut edit_b = TiesEditing::over(cur_b.parts());
    edit_b.move_rows(&blocked_moves).map_err(|_| "blocked")?;
    let mut want_b = vec![
        whole("aaaaaaa1", "src/a.rs")?,
        whole("aaaaaaa1", "src/b.rs")?,
    ];
    want_b.sort();
    assert_eq!(rows_now(&edit_b), want_b);

    // Free chain (a -> b -> e) applies together, needs target code, and skips stale sources.
    let prior_c = with_manifest(&[
        ("crates/x/src/a.rs", "pub fn alpha() {}\n"),
        ("crates/x/src/b.rs", "pub fn beta() {}\n"),
    ]);
    let after_c = with_manifest(&[
        ("crates/x/src/b.rs", "pub fn alpha() {}\n"),
        ("crates/x/src/e.rs", "pub fn beta() {}\n"),
    ]);
    let lines_c = [
        host("aaaaaaa1", "carries", "src/a.rs", ""),
        host("aaaaaaa1", "carries", "src/b.rs", ""),
    ];
    let later_c = World::new(&after_c, &lines_c, &nine_nodes())?;
    let chain_moves = moves_between(
        &World::new(&prior_c, &lines_c, &nine_nodes())?,
        &later_c,
        &[
            ("crates/x/src/a.rs", "crates/x/src/b.rs"),
            ("crates/x/src/b.rs", "crates/x/src/e.rs"),
        ],
        &["crates/x/src/b.rs", "crates/x/src/e.rs"],
    )?;
    let mut edit_c = TiesEditing::over(later_c.parts());
    edit_c.move_rows(&chain_moves).map_err(|_| "chain")?;
    let mut want_c = vec![
        whole("aaaaaaa1", "src/b.rs")?,
        whole("aaaaaaa1", "src/e.rs")?,
    ];
    want_c.sort();
    assert_eq!(rows_now(&edit_c), want_c);
    assert_no_move_lands_without_its_code(&chain_moves, &lines_c)?;

    let stale_rows = [
        host("aaaaaaa2", "carries", "src/e.rs", ""),
        line("aaaaaaa1", "carries", "src/a.rs", "", "worker"),
    ];
    let stale = World::new(&after_c, &stale_rows, &nine_nodes())?;
    let mut edit_s = TiesEditing::over(stale.parts());
    edit_s.move_rows(&chain_moves).map_err(|_| "stale")?;
    assert!(edit_s.table().is_none());
    assert_eq!(rows_now(&edit_s), sorted_rows(&stale_rows)?);
    Ok(())
}

#[test]
fn swap_cycle_follows_and_applies_in_one_move_rows_call() -> Check {
    let prior_swap = with_manifest(&[
        ("crates/x/src/a.rs", "pub fn alpha() {}\n"),
        ("crates/x/src/b.rs", "pub fn beta() {}\n"),
    ]);
    let after_swap = with_manifest(&[
        ("crates/x/src/a.rs", "pub fn beta() {}\n"),
        ("crates/x/src/b.rs", "pub fn alpha() {}\n"),
    ]);
    let swap_lines = [
        line(
            "aaaaaaa1",
            "carries",
            "src/a.rs",
            "alpha",
            "host\t00001111.00002222",
        ),
        host("aaaaaaa2", "carries", "src/b.rs", "beta"),
    ];
    let later_swap = World::new(&after_swap, &swap_lines, &nine_nodes())?;
    let swap_moves = moves_between(
        &World::new(&prior_swap, &swap_lines, &nine_nodes())?,
        &later_swap,
        &[
            ("crates/x/src/a.rs", "crates/x/src/b.rs"),
            ("crates/x/src/b.rs", "crates/x/src/a.rs"),
        ],
        &["crates/x/src/a.rs", "crates/x/src/b.rs"],
    )?;
    let mut edit_swap = TiesEditing::over(later_swap.parts());
    edit_swap.move_rows(&swap_moves).map_err(|_| "swap")?;
    let mut want_swap = vec![
        carries("aaaaaaa1", "src/b.rs", Some("alpha"))?,
        carries("aaaaaaa2", "src/a.rs", Some("beta"))?,
    ];
    want_swap.sort();
    assert_eq!(rows_now(&edit_swap), want_swap);
    // Moving a stamped carries/tests row preserves its stamp.
    let mut after_world = World::new(&after_swap, &[], &nine_nodes())?;
    after_world.table = edit_swap.table().ok_or("swapped table")?;
    let moved_stamp = after_world
        .read()?
        .of_node(key("aaaaaaa1")?)
        .next()
        .and_then(|r| r.stamp())
        .map(|s| fair_base::Word::word(&s).to_string());
    assert_eq!(moved_stamp, Some("00001111.00002222".to_owned()));
    Ok(())
}

#[test]
fn moved_deliverable_and_person_repointed_rows_are_not_followed() -> Check {
    let lines = [host("aaaaaaa1", "carries", "src/a.rs", "alpha")];
    let mut before = World::new(
        &[
            ("crates/old/Cargo.toml", MANIFEST.to_owned()),
            ("crates/old/src/a.rs", "pub fn alpha() {}\n".to_owned()),
        ],
        &lines,
        &["aaaaaaa1".to_owned()],
    )?;
    before.deliverables = vec![CodeDeliverable {
        key: key(DELIVERABLE)?,
        dir: dir("crates/old/")?,
    }];
    let mut later = World::new(
        &[
            ("crates/new/Cargo.toml", MANIFEST.to_owned()),
            ("crates/new/src/a.rs", "pub fn alpha() {}\n".to_owned()),
        ],
        &lines,
        &["aaaaaaa1".to_owned()],
    )?;
    later.deliverables = vec![CodeDeliverable {
        key: key(DELIVERABLE)?,
        dir: dir("crates/new/")?,
    }];
    let moved_deliv = moves_between(
        &before,
        &later,
        &[("crates/old/src/a.rs", "crates/new/src/a.rs")],
        &["crates/new/src/a.rs"],
    )?;
    assert!(!moved_deliv.has_moved() && moved_deliv.asked.is_empty());

    // A row already repointed in after.table is not followed again.
    let repointed_before = World::new(
        &with_manifest(&[("crates/x/src/a.rs", "pub fn alpha() {}\n")]),
        &[host("aaaaaaa1", "carries", "src/a.rs", "alpha")],
        &["aaaaaaa1".to_owned()],
    )?;
    let repointed_after = World::new(
        &with_manifest(&[("crates/x/src/b.rs", "pub fn alpha() {}\n")]),
        &[host("aaaaaaa1", "carries", "src/b.rs", "alpha")],
        &["aaaaaaa1".to_owned()],
    )?;
    let repointed = moves_between(
        &repointed_before,
        &repointed_after,
        &[("crates/x/src/a.rs", "crates/x/src/b.rs")],
        &["crates/x/src/b.rs"],
    )?;
    assert!(!repointed.has_moved() && repointed.asked.is_empty());
    Ok(())
}

#[test]
fn a_follow_fails_when_a_file_that_may_hold_the_code_cannot_be_read() -> Check {
    let prior_lib = long_fn("alpha", 7);
    let prior_files = with_manifest(&[
        ("crates/x/src/lib.rs", prior_lib.as_str()),
        ("crates/x/notes.txt", "notes\n"),
    ]);
    let after_files = with_manifest(&[
        (
            "crates/x/src/lib.rs",
            "pub fn alpha(text: &str) -> usize { text.split(' ').filter(|w| w.len() > 3).count() }\n",
        ),
        ("crates/x/src/notes.rs", "pub fn noted() {}\n"),
    ]);
    let lines = [host("aaaaaaa1", "carries", "src/lib.rs", "alpha")];
    let before = World::new(&prior_files, &lines, &nine_nodes())?;
    let later = World::new(&after_files, &lines, &nine_nodes())?;
    let mut prior_map = BTreeMap::new();
    for (name, body) in &prior_files {
        prior_map.insert(path(name)?, body.clone());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::new(FailOnPath {
        files: prior_map,
        broken: path("crates/x/notes.txt")?,
        of_the_files: false,
    }));
    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revision it reads"
    )]
    let parts = TiedParts::new(
        &before.table,
        &reading,
        &before.nodes,
        &before.deliverables,
        &before.pages,
        &before.unplaced,
    );
    let renames = [Rename {
        from: path("crates/x/notes.txt")?,
        to: path("crates/x/src/notes.rs")?,
    }];
    let changed = [path("crates/x/src/lib.rs")?];
    assert!(
        CommitSpan::new(parts, later.parts(), &renames, &changed)
            .follow()
            .is_err()
    );
    Ok(())
}

#[test]
fn follow_skips_untouched_files_and_handles_file_vs_io_errors() -> Check {
    let prior_files = with_manifest(&[
        ("crates/x/src/lib.rs", "pub fn alpha() {}\n"),
        // Outside `src/`, whose every file a read in it opens for macros.
        ("crates/x/kept/kept.rs", "pub fn beta() {}\n"),
        ("crates/x/src/other.rs", "pub fn elsewhere() {}\n"),
    ]);
    let after_files = with_manifest(&[
        ("crates/x/src/lib.rs", "pub fn unrelated() {}\n"),
        ("crates/x/kept/kept.rs", "pub fn unrelated() {}\n"),
        (
            "crates/x/src/other.rs",
            "pub fn elsewhere() {}\n\npub fn alpha() {}\n\npub fn beta() {}\n",
        ),
    ]);
    let lines = [
        host("aaaaaaa1", "carries", "src/lib.rs", "alpha"),
        host("aaaaaaa2", "carries", "kept/kept.rs", "beta"),
    ];

    // Empty change makes zero file calls on either revision.
    let before = World::new(&prior_files, &lines, &nine_nodes())?;
    let later = World::new(&after_files, &lines, &nine_nodes())?;
    let empty = CommitSpan::new(before.parts(), later.parts(), &[], &[])
        .follow()
        .map_err(|_| "empty follow")?;
    assert!(!empty.has_moved() && empty.asked.is_empty());
    assert_eq!(before.calls.load(Ordering::Relaxed), 0);
    assert_eq!(later.calls.load(Ordering::Relaxed), 0);

    // An untouched file raising a hard IO error is never opened.
    let mut prior_map = BTreeMap::new();
    for (name, body) in &prior_files {
        prior_map.insert(path(name)?, body.clone());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revision it reads"
    )]
    let run_with_fault = |broken: RepoPath, of_the_files: bool, changed: &[RepoPath]| {
        let reading = CodeFiles::new(Arc::new(FailOnPath {
            files: prior_map.clone(),
            broken,
            of_the_files,
        }));
        let parts = TiedParts::new(
            &before.table,
            &reading,
            &before.nodes,
            &before.deliverables,
            &before.pages,
            &before.unplaced,
        );
        CommitSpan::new(parts, later.parts(), &[], changed).follow()
    };
    let changed = [path("crates/x/src/lib.rs")?, path("crates/x/src/other.rs")?];
    let untouched_ok = run_with_fault(path("crates/x/kept/kept.rs")?, false, &changed)
        .map_err(|_| "untouched file must not be opened")?;
    assert_eq!(
        untouched_ok
            .moved_pairs()
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect::<Vec<_>>(),
        vec![(
            carries("aaaaaaa1", "src/lib.rs", Some("alpha"))?,
            carries("aaaaaaa1", "src/other.rs", Some("alpha"))?,
        )]
    );

    // A touched file with a file-local error (of_the_files) does not fail follow with Err,
    // while a hard Failure::IO on a touched file fails follow with Err.
    assert!(run_with_fault(path("crates/x/src/lib.rs")?, true, &changed).is_ok());
    assert!(run_with_fault(path("crates/x/src/lib.rs")?, false, &changed).is_err());

    // A renamed file follows even when omitted from the changed list.
    let renamed = follow(
        &with_manifest(&[("crates/x/src/old.rs", "pub fn alpha() {}\n")]),
        &with_manifest(&[("crates/x/src/new.rs", "pub fn alpha() {}\n")]),
        &[host("aaaaaaa1", "carries", "src/old.rs", "alpha")],
        &[("crates/x/src/old.rs", "crates/x/src/new.rs")],
        &[],
    )?;
    assert_eq!(
        renamed.moved,
        vec![(
            carries("aaaaaaa1", "src/old.rs", Some("alpha"))?,
            carries("aaaaaaa1", "src/new.rs", Some("alpha"))?,
        )]
    );
    Ok(())
}
