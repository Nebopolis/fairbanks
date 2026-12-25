use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use fair_accept::{
    Direction, Failure, Intent, IntentStatus, ItemPath, Mutant, MutationReport, Placement,
    RunOutcome, Statement, TestId, TestPlan, TestTarget, Unmeasured, Unrun, Verdict,
    stamp_statements,
};
use fair_base::{RepoDir, RepoPath};
use fair_code::ItemKind;
use fair_form::{Format as _, Printout, Whole};
use fair_layer::Target as _;
use fair_layer::engine::InUse;
use fair_os::{Disk, Scratch, WholeFile as _};
use fair_project::{EnvMark, Folder, GitCaller, Identity, Opening};

use super::briefs::{format_mechanical_evidence, mutant_symbol_pattern};

use super::review::{PatchOutcome, RealFailure, SuiteCounter, SuiteReview};
use super::steps::{
    ParsedVerdict, WrittenEntry, apply_written, direction_of, parse_crate_item,
    parse_draft_placement, parse_patch, parse_short_test_ref, parse_verdict_line, patch_outcome,
    rebind_single_segment_sibling, repeated_patches, replay_upheld_refusal,
    strip_crate_name_prefix, unpatched_failures,
};
use super::{
    Phase, compute_suite_digest, intent_module_ident, krate_path_of, panic_path_matches_stub,
    pending_write_targets, phase_of,
};

fn stmt(id: &str, fp: &str) -> Statement {
    Statement {
        id: id.to_owned(),
        text: format!("statement {id}"),
        class: "law".to_owned(),
        obligation: "rule".to_owned(),
        compile_fail: false,
        cost: false,
        fingerprint: fp.to_owned(),
        tied: vec![ItemPath {
            krate: PathBuf::from("alpha"),
            path: "flip".to_owned(),
        }],
    }
}

fn test_id(name: &str) -> TestId {
    TestId {
        krate: PathBuf::from("alpha"),
        target: TestTarget::Test("alpha_behavior".to_owned()),
        name: name.to_owned(),
    }
}

#[test]
fn phase_machine_progresses_plan_plan_review_write_review_judge_and_settles() {
    let stmts = vec![stmt("rule:alpha.flips", "f1")];
    let mut review = SuiteReview::default();

    // No plan yet -> Plan.
    assert_eq!(
        phase_of(None, &stmts, &review, "d1", false, false),
        Phase::Plan
    );

    // Drafted unreviewed plan -> PlanReview.
    let mut plan = TestPlan {
        budget: 10,
        revision: 0,
        reviewed: false,
        intents: vec![Intent {
            id: "flips".to_owned(),
            summary: "flip inverts bool".to_owned(),
            placement: Placement::Interface,
            status: IntentStatus::Planned,
            statements: stamp_statements(["rule:alpha.flips"], &stmts),
            items: BTreeSet::new(),
            tests: BTreeSet::new(),
        }],
        deferrals: Vec::new(),
    };
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::PlanReview
    );

    // Plan reviewer sends back -> Plan.
    review.plan_feedback = Some("add edge case".to_owned());
    review.plan_rounds = 1;
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Plan
    );

    // Approved plan with Planned intent -> Write.
    review.plan_feedback = None;
    plan.reviewed = true;
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Write
    );

    // Placed intent -> Review.
    plan.intents[0].status = IntentStatus::Placed;
    plan.intents[0].tests.insert(test_id("flips_bool"));
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Review
    );

    // Surviving wrong patch -> Judge.
    review.reviewed_digest = Some("d1".to_owned());
    review.counters.push(SuiteCounter {
        id: 1,
        intent: "flips".to_owned(),
        direction: Direction::Wrong,
        claim: "returns b".to_owned(),
        diff: "--- a/alpha/src/lib.rs\n+++ b/alpha/src/lib.rs\n".to_owned(),
        outcome: PatchOutcome::Survived,
        verdict: None,
    });
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Judge
    );

    // Judge rules slip -> Write (send-back #1).
    review.counters[0].verdict = Some(Verdict::Slip("breaks flip(true)".to_owned()));
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Write
    );

    // After send-back exhausted, another slip -> Exhausted.
    review.send_backs = 1;
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Exhausted
    );

    // Contrived survivor with Accepted intent and matching digest -> Settled.
    review.counters[0].verdict = Some(Verdict::Contrived("exotic".to_owned()));
    plan.intents[0].status = IntentStatus::Accepted;
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Settled
    );

    // Post-settle test edit changes digest -> wakes Review.
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d2", false, false),
        Phase::Review
    );

    // Post-settle linked design change -> wakes Plan.
    let moved = vec![stmt("rule:alpha.flips", "f2")];
    assert_eq!(
        phase_of(Some(&plan), &moved, &review, "d1", false, false),
        Phase::Plan
    );
}

#[test]
fn pre_body_skeleton_places_interface_then_awaits_bodies_before_inline_and_review() {
    let stmts = vec![stmt("rule:alpha.flips", "f1")];
    let mut review = SuiteReview::default();
    let mut plan = TestPlan {
        budget: 10,
        revision: 0,
        reviewed: true,
        intents: vec![
            Intent {
                id: "flips".to_owned(),
                summary: "flip inverts bool".to_owned(),
                placement: Placement::Interface,
                status: IntentStatus::Planned,
                statements: stamp_statements(["rule:alpha.flips"], &stmts),
                items: BTreeSet::new(),
                tests: BTreeSet::new(),
            },
            Intent {
                id: "helper-inline".to_owned(),
                summary: "private helper check".to_owned(),
                placement: Placement::Inline(ItemPath {
                    krate: PathBuf::from("alpha"),
                    path: "secret".to_owned(),
                }),
                status: IntentStatus::Planned,
                statements: stamp_statements(["rule:alpha.flips"], &stmts),
                items: BTreeSet::new(),
                tests: BTreeSet::new(),
            },
        ],
        deferrals: Vec::new(),
    };

    // On skeleton stubs: planned Interface intent runs Write first.
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", true, false),
        Phase::Write
    );
    assert_eq!(pending_write_targets(&plan, &review, true), vec!["flips"]);

    // Once Interface intent is Placed, Inline intent waits in AwaitBodies for `bodies` to land.
    plan.intents[0].status = IntentStatus::Placed;
    plan.intents[0].tests.insert(test_id("flips_bool"));
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", true, false),
        Phase::AwaitBodies
    );

    // Mixed stub + real-body: an Inline-only Failure::Test stays in AwaitBodies (never empty Write).
    review.failures.push(RealFailure {
        intent: "helper-inline".to_owned(),
        test: test_id("checks_secret"),
        outcome: RunOutcome::Failed { site: None },
        ruling: Some(Failure::Test("overstrict inline".to_owned())),
    });
    assert_eq!(
        pending_write_targets(&plan, &review, true),
        Vec::<String>::new()
    );
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", true, false),
        Phase::AwaitBodies
    );
    review.failures.clear();

    // Repeated pre-body Interface Failure::Test dispute hits Exhausted once pre-body budget spent,
    // without consuming the post-body review send_backs budget.
    review.failures.push(RealFailure {
        intent: "flips".to_owned(),
        test: test_id("flips_bool"),
        outcome: RunOutcome::Failed { site: None },
        ruling: Some(Failure::Test("still overstrict".to_owned())),
    });
    review.pre_body_send_backs = 1;
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", true, false),
        Phase::Exhausted
    );
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Write
    );
    review.failures.clear();
    review.pre_body_send_backs = 0;

    // Missing inline target after `bodies` lands routes back to Plan instead of wedging Write.
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, true),
        Phase::Plan
    );

    // Once `bodies` removes skeleton stubs and inline target exists: Inline intent runs Write.
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Write
    );
    assert_eq!(
        pending_write_targets(&plan, &review, false),
        vec!["helper-inline"]
    );

    // Once Inline intent is also Placed: whole-suite Review runs.
    plan.intents[1].status = IntentStatus::Placed;
    plan.intents[1].tests.insert(test_id("checks_secret"));
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Review
    );
}

#[test]
fn adopted_retained_only_plan_skips_write_and_settles_cleanly() {
    let stmts = vec![stmt("rule:alpha.flips", "f1")];
    let plan = TestPlan {
        budget: 10,
        revision: 0,
        reviewed: true,
        intents: vec![Intent {
            id: "incumbent-flips".to_owned(),
            summary: "Retained incumbent test".to_owned(),
            placement: Placement::Interface,
            status: IntentStatus::Retained,
            statements: stamp_statements(["rule:alpha.flips"], &stmts),
            items: BTreeSet::new(),
            tests: BTreeSet::from([test_id("existing_flips")]),
        }],
        deferrals: Vec::new(),
    };
    let mut review = SuiteReview::default();
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Review
    );
    review.reviewed_digest = Some("d1".to_owned());
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Settled
    );

    // Reviewed 0-intent deferral-only plan settles directly without entering Review.
    let deferral_only = TestPlan {
        budget: 10,
        revision: 0,
        reviewed: true,
        intents: Vec::new(),
        deferrals: Vec::new(),
    };
    assert_eq!(
        phase_of(
            Some(&deferral_only),
            &stmts,
            &SuiteReview::default(),
            "",
            false,
            false
        ),
        Phase::Settled
    );
}

#[test]
fn real_failure_routes_to_judge_then_breaks_or_writer() {
    let stmts = vec![stmt("rule:alpha.flips", "f1")];
    let plan = TestPlan {
        budget: 10,
        revision: 0,
        reviewed: true,
        intents: vec![Intent {
            id: "flips".to_owned(),
            summary: "flip inverts bool".to_owned(),
            placement: Placement::Interface,
            status: IntentStatus::Placed,
            statements: stamp_statements(["rule:alpha.flips"], &stmts),
            items: BTreeSet::new(),
            tests: BTreeSet::from([test_id("flips_bool")]),
        }],
        deferrals: Vec::new(),
    };
    let mut review = SuiteReview {
        failures: vec![RealFailure {
            intent: "flips".to_owned(),
            test: test_id("flips_bool"),
            outcome: RunOutcome::Failed {
                site: Some("tests/alpha.rs:3:5".to_owned()),
            },
            ruling: None,
        }],
        ..SuiteReview::default()
    };
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Judge
    );

    review.failures[0].ruling = Some(Failure::Code("flip(true) returned true".to_owned()));
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Breaks
    );
    // Even with skeleton stubs present, Phase::Breaks is never pre_body_open (no Token::Tests).
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", true, false),
        Phase::Breaks
    );

    review.failures[0].ruling = Some(Failure::Test("test asserted extra output".to_owned()));
    assert_eq!(
        phase_of(Some(&plan), &stmts, &review, "d1", false, false),
        Phase::Write
    );
}

#[test]
fn suite_review_round_trips_through_tsv() {
    let mut review = SuiteReview {
        turn: 7,
        plan_rounds: 1,
        plan_feedback: Some("retain existing tests; check boundary".to_owned()),
        pre_body_send_backs: 1,
        send_backs: 1,
        reviewed_digest: Some("abc123".to_owned()),
        failures: vec![RealFailure {
            intent: "flips".to_owned(),
            test: test_id("flips_bool"),
            outcome: RunOutcome::Failed {
                site: Some("tests/behavior.rs:10:5".to_owned()),
            },
            ruling: Some(Failure::Code("wrong return value; see spec".to_owned())),
        }],
        counters: vec![
            SuiteCounter {
                id: 1,
                intent: "flips".to_owned(),
                direction: Direction::Wrong,
                claim: "drops negation".to_owned(),
                diff: "--- a/alpha/src/lib.rs\n+++ b/alpha/src/lib.rs\n@@ -1 +1 @@\n-!b\n+b\n"
                    .to_owned(),
                outcome: PatchOutcome::Caught(vec![test_id("flips_bool")]),
                verdict: None,
            },
            SuiteCounter {
                id: 2,
                intent: "*".to_owned(),
                direction: Direction::Permitted,
                claim: "uses xor".to_owned(),
                diff:
                    "--- a/alpha/src/lib.rs\n+++ b/alpha/src/lib.rs\n@@ -1 +1 @@\n-!b\n+b ^ true\n"
                        .to_owned(),
                outcome: PatchOutcome::FalseReject(vec![test_id("flips_bool")]),
                verdict: Some(Verdict::Upheld("xor is allowed".to_owned())),
            },
        ],
        carried_slips: vec![SuiteCounter {
            id: 9,
            intent: "*".to_owned(),
            direction: Direction::Wrong,
            claim: "keep returns true".to_owned(),
            diff: "--- a/alpha/src/lib.rs\n+++ b/alpha/src/lib.rs\n@@ -1 +1 @@\n-b\n+true\n"
                .to_owned(),
            outcome: PatchOutcome::Survived,
            verdict: Some(Verdict::Slip("breaks keeps rule".to_owned())),
        }],
        upheld_guards: Vec::new(),
    };
    review.record_guard_ruling(test_id("flips_bool"), "matches rule flips".to_owned());

    let printed = Printout::of(&review).expect("prints review");
    let mut bytes = Vec::new();
    printed.write_to(&mut bytes).expect("writes bytes");
    let decoded = SuiteReview::read_bytes(&bytes).expect("reads review");
    assert_eq!(decoded, review);
}

#[test]
fn parsers_handle_short_test_refs_patches_verdicts_and_inline_idents() {
    let krate = Path::new("crates/code/fair-ties");
    assert_eq!(
        parse_short_test_ref(krate, "test:rows:round_trip").expect("test target"),
        TestId {
            krate: krate.to_path_buf(),
            target: TestTarget::Test("rows".to_owned()),
            name: "round_trip".to_owned(),
        }
    );
    assert_eq!(
        parse_short_test_ref(krate, "lib:rows::tests::escape_tabs").expect("lib target"),
        TestId {
            krate: krate.to_path_buf(),
            target: TestTarget::Lib,
            name: "rows::tests::escape_tabs".to_owned(),
        }
    );
    assert!(parse_short_test_ref(krate, "badref").is_err());

    assert_eq!(
        direction_of(&"wrong-1.diff".parse().unwrap()),
        Some(Direction::Wrong)
    );
    assert_eq!(
        direction_of(&"permitted-2.diff".parse().unwrap()),
        Some(Direction::Permitted)
    );
    assert_eq!(direction_of(&"notes.txt".parse().unwrap()), None);

    let (intent, patch) = parse_patch(Direction::Wrong, "flips\treturns b\n--- a/x\n+++ b/x\n")
        .expect("parses patch");
    assert_eq!(intent, "flips");
    assert_eq!(patch.claim, "returns b");

    assert!(matches!(
        parse_verdict_line("real\tflips_bool\tcode\treturns wrong value").unwrap(),
        ParsedVerdict::Real { ref test, ref call, .. } if test == "flips_bool" && call == "code"
    ));
    assert!(matches!(
        parse_verdict_line("counter\t3\tslip\toff by one").unwrap(),
        ParsedVerdict::Counter { id: 3, ref call, .. } if call == "slip"
    ));

    assert_eq!(intent_module_ident("follow-20-token"), "follow_20_token");
    assert_eq!(intent_module_ident("20-tokens"), "i_20_tokens");
    assert_eq!(intent_module_ident("match"), "i_match");
    assert_eq!(intent_module_ident("type"), "i_type");
    assert_eq!(krate_path_of(&fair_base::RepoDir::TOP), Path::new("."));

    // `plan_feedback = Some("-")` round-trips without colliding with `None`.
    let dash_review = SuiteReview {
        turn: 1,
        plan_feedback: Some("-".to_owned()),
        ..SuiteReview::default()
    };
    let printed = Printout::of(&dash_review).expect("prints dash feedback");
    let mut bytes = Vec::new();
    printed.write_to(&mut bytes).expect("writes bytes");
    let decoded = SuiteReview::read_bytes(&bytes).expect("reads dash feedback");
    assert_eq!(decoded.plan_feedback.as_deref(), Some("-"));
}

#[test]
fn panic_path_matches_stub_across_workspace_layouts() {
    let crate_dir: fair_base::RepoDir = "crates/code/fair-ties/".parse().unwrap();
    let stub: fair_base::RepoPath = "crates/code/fair-ties/src/rows.rs".parse().unwrap();

    // Standalone crate, nested workspace, deeper ancestor workspace, and repo-root workspace.
    assert!(panic_path_matches_stub(
        &crate_dir,
        &stub,
        "src/rows.rs:4:5"
    ));
    assert!(panic_path_matches_stub(
        &crate_dir,
        &stub,
        "fair-ties/src/rows.rs:4:5"
    ));
    assert!(panic_path_matches_stub(
        &crate_dir,
        &stub,
        "code/fair-ties/src/rows.rs:4:5"
    ));
    assert!(panic_path_matches_stub(
        &crate_dir,
        &stub,
        "crates/code/fair-ties/src/rows.rs:4:5"
    ));

    // Must reject sibling crates, lookalike names, partial segment matches, and missing line:col.
    assert!(!panic_path_matches_stub(
        &crate_dir,
        &stub,
        "other/src/rows.rs:4:5"
    ));
    assert!(!panic_path_matches_stub(
        &crate_dir,
        &stub,
        "fair-ties/src/rows_extra.rs:4:5"
    ));
    assert!(!panic_path_matches_stub(
        &crate_dir,
        &stub,
        "ties/src/rows.rs:4:5"
    ));
    assert!(!panic_path_matches_stub(&crate_dir, &stub, "rows.rs:4:5"));
    assert!(!panic_path_matches_stub(
        &crate_dir,
        &stub,
        "crates/code/fair-ties/src/rows.rs"
    ));

    // Root crate (`RepoDir::TOP`).
    let root_stub: fair_base::RepoPath = "src/lib.rs".parse().unwrap();
    assert!(panic_path_matches_stub(
        &fair_base::RepoDir::TOP,
        &root_stub,
        "src/lib.rs:12:1"
    ));
    assert!(!panic_path_matches_stub(
        &fair_base::RepoDir::TOP,
        &root_stub,
        "lib.rs:12:1"
    ));
}

#[test]
fn mechanical_evidence_formats_populated_and_unavailable_states_cleanly() {
    let cov = Ok(vec![Unrun {
        file: PathBuf::from("src/lib.rs"),
        lines: vec![10, 11, 12],
        partial_lines: vec![20],
    }]);
    let mut_report = Ok(MutationReport {
        survivors: vec![Mutant {
            file: PathBuf::from("src/lib.rs"),
            line: 14,
            change: "replace !b with b".to_owned(),
        }],
        caught: 5,
        unviable: 1,
        timeouts: 0,
    });
    let text = format_mechanical_evidence(&cov, &mut_report);
    assert!(
        text.contains("src/lib.rs: unrun lines 10-12; partial lines 20"),
        "{text}"
    );
    assert!(
        text.contains("1 survived, 5 caught, 1 unviable, 0 timed out"),
        "{text}"
    );
    assert!(text.contains("src/lib.rs:14: replace !b with b"), "{text}");

    let clean = format_mechanical_evidence(
        &Ok(Vec::new()),
        &Err(Unmeasured::Absent {
            tool: "cargo-mutants",
            install: "cargo install --locked cargo-mutants",
        }),
    );
    assert!(
        clean.contains("all executable lines under `src/` were run"),
        "{clean}"
    );
    assert!(clean.contains("Mutation telemetry unavailable"), "{clean}");
    assert!(clean.contains("cargo-mutants"), "{clean}");

    assert_eq!(
        mutant_symbol_pattern(ItemKind::METHOD, "CallPaths::followed"),
        Some("CallPaths::followed".to_owned())
    );
    assert_eq!(
        mutant_symbol_pattern(ItemKind::FUNCTION, "times"),
        Some("times".to_owned())
    );
    assert_eq!(
        mutant_symbol_pattern(ItemKind::METHOD, "<Foo as fmt::Display>::fmt"),
        None
    );
    assert_eq!(mutant_symbol_pattern(ItemKind::STRUCT, "Row"), None);
    assert_eq!(mutant_symbol_pattern(ItemKind::FUNCTION, ""), None);
}

#[test]
fn draft_placement_accepts_crate_local_crate_prefix_and_full_paths() {
    let krate = "crates/code/fair-ties";
    let expected = Placement::Inline(ItemPath {
        krate: PathBuf::from(krate),
        path: "resolve::fold_of_node".to_owned(),
    });
    assert_eq!(
        parse_draft_placement(krate, "interface").expect("interface"),
        Placement::Interface
    );
    assert_eq!(
        parse_draft_placement(krate, "inline:resolve::fold_of_node").expect("local"),
        expected
    );
    assert_eq!(
        parse_draft_placement(krate, "inline:crate::resolve::fold_of_node").expect("crate::"),
        expected
    );
    assert_eq!(
        parse_draft_placement(krate, "inline:crates/code/fair-ties::resolve::fold_of_node")
            .expect("full"),
        expected
    );
    // Explicit directory paths (nested and root `.`) keep their explicit crate.
    assert_eq!(
        parse_draft_placement(krate, "inline:crates/other/pkg::foo").expect("other crate"),
        Placement::Inline(ItemPath {
            krate: PathBuf::from("crates/other/pkg"),
            path: "foo".to_owned(),
        })
    );
    assert_eq!(
        parse_crate_item("sub", ".::Item").expect("root cross-crate"),
        ItemPath {
            krate: PathBuf::from("."),
            path: "Item".to_owned(),
        }
    );
    // Single-segment prefixes stay local during parse so local `src/alpha.rs` or `src/beta.rs`
    // modules are never shadowed before `item_at` checks `suite.code`.
    assert_eq!(
        parse_crate_item("alpha", "alpha::helper").expect("own-dir local module"),
        ItemPath {
            krate: PathBuf::from("alpha"),
            path: "alpha::helper".to_owned(),
        }
    );
    assert_eq!(
        parse_crate_item("alpha", "beta::helper").expect("sibling-named local module"),
        ItemPath {
            krate: PathBuf::from("alpha"),
            path: "beta::helper".to_owned(),
        }
    );
    assert!(parse_draft_placement(krate, "inline:").is_err());
    assert!(parse_draft_placement(krate, "inline:crate::").is_err());
    assert!(parse_draft_placement(krate, "inline:crates/code/fair-ties::").is_err());
}

#[test]
fn crate_item_and_name_prefix_handle_manifest_names_and_cross_crate_paths() {
    let krate = "crates/code/fair-ties";
    let dirs = vec![
        fair_base::fixed!(fair_base::RepoDir, "crates/code/fair-ties"),
        fair_base::fixed!(fair_base::RepoDir, "alpha"),
        fair_base::fixed!(fair_base::RepoDir, "beta"),
    ];
    let names = vec![
        "fair-ties".to_owned(),
        "fair_ties".to_owned(),
        "my-tool".to_owned(),
        "my_tool".to_owned(),
    ];
    assert_eq!(
        strip_crate_name_prefix(&names, "fair-ties::resolve::fold_of_node"),
        Some("resolve::fold_of_node")
    );
    assert_eq!(
        strip_crate_name_prefix(&names, "fair_ties::resolve::fold_of_node"),
        Some("resolve::fold_of_node")
    );
    assert_eq!(
        strip_crate_name_prefix(&names, "my_tool::parse"),
        Some("parse")
    );
    assert_eq!(
        strip_crate_name_prefix(&names, "my-tool::parse"),
        Some("parse")
    );
    assert_eq!(strip_crate_name_prefix(&names, "other::foo"), None);
    assert_eq!(strip_crate_name_prefix(&names, "fair_ties::"), None);

    // Fallback sibling rebinding resolves `beta::helper` only after local lookup misses.
    assert_eq!(
        rebind_single_segment_sibling("alpha", &dirs, "beta::helper"),
        Some(ItemPath {
            krate: PathBuf::from("beta"),
            path: "helper".to_owned(),
        })
    );
    assert_eq!(
        rebind_single_segment_sibling("alpha", &dirs, "alpha::helper"),
        None
    );

    // Scope items in `written.tsv` accept crate-local, `crate::`, full same-crate, and cross-crate paths.
    assert_eq!(
        parse_crate_item(krate, "TieRole::TIED").expect("local item"),
        ItemPath {
            krate: PathBuf::from(krate),
            path: "TieRole::TIED".to_owned(),
        }
    );
    assert_eq!(
        parse_crate_item(krate, "crate::TieRole::TIED").expect("crate:: item"),
        ItemPath {
            krate: PathBuf::from(krate),
            path: "TieRole::TIED".to_owned(),
        }
    );
    assert_eq!(
        parse_crate_item(krate, "crates/code/fair-ties::TieRole::TIED").expect("full item"),
        ItemPath {
            krate: PathBuf::from(krate),
            path: "TieRole::TIED".to_owned(),
        }
    );
    assert_eq!(
        parse_crate_item(krate, "crates/foundation/fair-base::RepoPath").expect("cross-crate"),
        ItemPath {
            krate: PathBuf::from("crates/foundation/fair-base"),
            path: "RepoPath".to_owned(),
        }
    );
}

#[test]
fn replay_upheld_refusal_skips_stale_src_drift_and_rejects_writer_failures() {
    let wrong = SuiteCounter {
        id: 1,
        intent: "flip-behavior".to_owned(),
        direction: Direction::Wrong,
        claim: "drops negation".to_owned(),
        diff: "--- a/src/lib.rs\n+++ b/src/lib.rs\n".to_owned(),
        outcome: PatchOutcome::Survived,
        verdict: Some(Verdict::Slip("plausible".to_owned())),
    };
    let tid = TestId {
        krate: PathBuf::from("alpha"),
        target: TestTarget::Test("api".to_owned()),
        name: "checks_flip".to_owned(),
    };
    let perm = SuiteCounter {
        id: 2,
        intent: "flip-behavior".to_owned(),
        direction: Direction::Permitted,
        claim: "rewords prose".to_owned(),
        diff: "--- a/src/lib.rs\n+++ b/src/lib.rs\n".to_owned(),
        outcome: PatchOutcome::FalseReject(vec![tid.clone()]),
        verdict: Some(Verdict::Upheld("allowed".to_owned())),
    };

    // Decided or stale-source outcomes do not block the writer.
    assert_eq!(
        replay_upheld_refusal(&wrong, &PatchOutcome::Caught(vec![tid.clone()])),
        None
    );
    assert_eq!(replay_upheld_refusal(&perm, &PatchOutcome::Clean), None);
    for stale in [
        PatchOutcome::Unapplied("patch failed at line 42".to_owned()),
        PatchOutcome::OutOfScope("moved file".to_owned()),
        PatchOutcome::Unbuilt {
            src: false,
            reason: "stale src context".to_owned(),
        },
    ] {
        assert_eq!(replay_upheld_refusal(&wrong, &stale), None, "{stale:?}");
        assert_eq!(replay_upheld_refusal(&perm, &stale), None, "{stale:?}");
    }

    // Applicable writer failures still block rework.
    assert!(replay_upheld_refusal(&wrong, &PatchOutcome::Survived).is_some());
    assert!(
        replay_upheld_refusal(
            &wrong,
            &PatchOutcome::Unbuilt {
                src: true,
                reason: "test build error".to_owned(),
            }
        )
        .is_some()
    );
    assert!(replay_upheld_refusal(&perm, &PatchOutcome::FalseReject(vec![tid])).is_some());
}

/// A plan of one intent, `flips`, of `status` with `tests`.
fn plan_of(status: IntentStatus, tests: &[&str]) -> TestPlan {
    TestPlan {
        budget: 10,
        revision: 0,
        reviewed: true,
        intents: vec![Intent {
            id: "flips".to_owned(),
            summary: "flip inverts bool".to_owned(),
            placement: Placement::Interface,
            status,
            statements: BTreeMap::new(),
            items: BTreeSet::new(),
            tests: tests.iter().map(|name| test_id(name)).collect(),
        }],
        deferrals: Vec::new(),
    }
}

#[test]
fn a_run_the_machine_ended_blames_no_test_and_decides_no_patch() {
    let unanswered = || RunOutcome::Unanswered("the test still ran at its bound".to_owned());
    let failed = || RunOutcome::Failed { site: None };
    let plan = plan_of(IntentStatus::Placed, &["a", "b"]);
    let no_src = RunOutcome::Unbuilt {
        src: false,
        reason: "error in src".to_owned(),
    };
    for outcome in [unanswered(), no_src] {
        let ran = vec![(test_id("a"), failed()), (test_id("b"), outcome)];
        let refused = unpatched_failures(&plan, ran).unwrap_err();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].contains(":b`"), "{refused:?}");
    }
    let judged = unpatched_failures(
        &plan,
        vec![
            (test_id("a"), failed()),
            (test_id("b"), RunOutcome::Missing),
        ],
    )
    .unwrap();
    assert_eq!(judged[0].ruling, None);
    assert!(matches!(judged[1].ruling, Some(Failure::Test(_))));

    // A test that answers decides the patch, and one that does not leaves it undecided.
    for direction in [Direction::Wrong, Direction::Permitted] {
        let beside = |outcome| {
            patch_outcome(
                direction,
                &[(test_id("a"), outcome), (test_id("b"), unanswered())],
            )
        };
        assert!(beside(RunOutcome::Passed).is_err(), "{direction:?}");
        let decided = beside(failed()).unwrap();
        assert!(
            matches!(&decided, PatchOutcome::Caught(by) | PatchOutcome::FalseReject(by) if *by == [test_id("a")]),
            "{decided:?}"
        );
    }
}

#[test]
fn a_slip_the_tests_do_not_compile_under_is_still_a_problem() {
    let mut review = SuiteReview::default();
    review.counters.push(SuiteCounter {
        id: 1,
        intent: "*".to_owned(),
        direction: Direction::Wrong,
        claim: "drops negation".to_owned(),
        diff: "x".to_owned(),
        outcome: PatchOutcome::Unbuilt {
            src: true,
            reason: "error in the tests".to_owned(),
        },
        verdict: Some(Verdict::Slip("plausible".to_owned())),
    });
    review.reviewed_digest = Some("d1".to_owned());
    let plan = plan_of(IntentStatus::Accepted, &["a"]);
    assert_eq!(
        phase_of(Some(&plan), &[], &review, "d1", false, false),
        Phase::Write
    );
    let mut saved = Vec::new();
    Printout::of(&review).unwrap().write_to(&mut saved).unwrap();
    assert_eq!(SuiteReview::read_bytes(&saved).unwrap(), review);
}

#[test]
fn a_patch_given_twice_counts_once() {
    let diff = "diff --git a/src/lib.rs b/src/lib.rs\nindex 1..2\n--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-a\n+b\n";
    let patch = |name: &str, claim: &str, diff: &str| {
        let text = format!("*\t{claim}\n{diff}");
        let file: RepoPath = name.parse().unwrap();
        let (named, patch) = parse_patch(direction_of(&file).unwrap(), &text).unwrap();
        (file, named, patch)
    };
    let again = diff.replace("index 1..2\n", "");
    let other = diff.replace("+b", "+c");
    let refused = repeated_patches(&[
        patch("wrong-1.diff", "one", diff),
        patch("wrong-2.diff", "two", &again),
        patch("wrong-3.diff", "three", &other),
    ]);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("`wrong-2.diff`") && refused[0].contains("`wrong-1.diff`"));
}

#[test]
fn a_rework_after_a_dispute_keeps_the_tests_nobody_blamed() {
    let mut plan = plan_of(IntentStatus::Planned, &["a", "b", "c"]);
    let written = [WrittenEntry {
        intent: "flips".to_owned(),
        test: test_id("b_again"),
        items: Vec::new(),
    }];
    apply_written(&written, &BTreeSet::from([test_id("b")]), &mut plan);
    assert_eq!(plan, plan_of(IntentStatus::Placed, &["a", "b_again", "c"]));
}

#[test]
fn an_edit_of_a_helper_the_tests_share_reopens_the_review_and_one_beside_them_does_not() {
    let plan = plan_of(IntentStatus::Accepted, &["a"]);
    let layers = InUse::new(crate::Verify.kinds(), crate::Verify.derived(), &[], &[]).unwrap();
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_VERIFY_HELPERS_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_mins(1),
    };
    let opening = Opening::over(layers.language().clone(), caller).unwrap();
    let digest = |edits: &[(&str, &str)]| {
        let mut files: BTreeMap<RepoPath, String> = BTreeMap::new();
        let held = [
            ("design/project.fair", "# fair 1.0\n"),
            ("alpha/Cargo.toml", "[package]\nname = \"alpha\"\n"),
            ("alpha/src/lib.rs", "pub fn flip() {}\n"),
            (
                "alpha/tests/alpha_behavior.rs",
                "mod common;\nuse common::holds;\n#[test]\nfn a() { holds(); }\n",
            ),
            ("alpha/tests/common/mod.rs", "pub fn holds() {}\n"),
            ("alpha/tests/other.rs", "fn apart() {}\n"),
        ];
        for (path, text) in held.iter().chain(edits) {
            files.insert(path.parse().unwrap(), (*text).to_owned());
        }
        let scratch = Scratch::new().unwrap();
        for (path, text) in &files {
            let full = scratch.path().join(path.as_str());
            Disk::make_dir(full.parent().unwrap()).unwrap();
            full.write_whole(&Whole(text.clone())).unwrap();
        }
        let folder = Folder::read(&scratch.path().join("design"), &opening).unwrap();
        let reading = folder.at().unwrap().reading();
        let dir = RepoDir::named("alpha").unwrap();
        compute_suite_digest(reading, &files, (&dir, &BTreeMap::new()), &plan).unwrap()
    };
    let settled = digest(&[]);
    let behavior = |held: &str| {
        format!("mod common;\nuse common::holds;\n#[test]\nfn a() {{ holds(); }}\n{held}")
    };
    let same = [
        (
            "alpha/tests/other.rs",
            "fn apart() { loop {} }\n".to_owned(),
        ),
        ("alpha/tests/alpha_behavior.rs", behavior("// said\n")),
        (
            "alpha/tests/alpha_behavior.rs",
            behavior("#[test]\nfn b() {}\n"),
        ),
    ];
    for (path, text) in &same {
        assert_eq!(digest(&[(path, text)]), settled, "{text}");
    }
    let moved = [
        (
            "alpha/tests/common/mod.rs",
            "pub fn holds() { return; }\n".to_owned(),
        ),
        (
            "alpha/tests/alpha_behavior.rs",
            behavior("fn helper() {}\n"),
        ),
    ];
    for (path, text) in &moved {
        assert_ne!(digest(&[(path, text)]), settled, "{text}");
    }
}
