use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fair_accept::{
    Direction, Failure, Intent, IntentStatus, ItemPath, Mutant, MutationReport, Placement,
    RunOutcome, Statement, TestId, TestPlan, TestTarget, Unmeasured, Unrun, Verdict,
    stamp_statements,
};
use fair_code::ItemKind;
use fair_form::{Format as _, Printout};

use super::briefs::{format_mechanical_evidence, mutant_symbol_pattern};

use super::review::{PatchOutcome, RealFailure, SuiteCounter, SuiteReview};
use super::steps::{
    ParsedVerdict, direction_of, parse_crate_item, parse_draft_placement, parse_patch,
    parse_short_test_ref, parse_verdict_line, rebind_single_segment_sibling, replay_upheld_refusal,
    strip_crate_name_prefix,
};
use super::{
    Phase, intent_module_ident, krate_path_of, panic_path_matches_stub, pending_write_targets,
    phase_of,
};

fn stmt(id: &str, fp: &str) -> Statement {
    todo!()
}

fn test_id(name: &str) -> TestId {
    todo!()
}

#[test]
fn phase_machine_progresses_plan_plan_review_write_review_judge_and_settles() {
    todo!()
}

#[test]
fn pre_body_skeleton_places_interface_then_awaits_bodies_before_inline_and_review() {
    todo!()
}

#[test]
fn adopted_retained_only_plan_skips_write_and_settles_cleanly() {
    todo!()
}

#[test]
fn real_failure_routes_to_judge_then_breaks_or_writer() {
    todo!()
}

#[test]
fn suite_review_round_trips_through_tsv() {
    todo!()
}

#[test]
fn parsers_handle_short_test_refs_patches_verdicts_and_inline_idents() {
    todo!()
}

#[test]
fn panic_path_matches_stub_across_workspace_layouts() {
    todo!()
}

#[test]
fn mechanical_evidence_formats_populated_and_unavailable_states_cleanly() {
    todo!()
}

#[test]
fn draft_placement_accepts_crate_local_crate_prefix_and_full_paths() {
    todo!()
}

#[test]
fn crate_item_and_name_prefix_handle_manifest_names_and_cross_crate_paths() {
    todo!()
}

#[test]
fn replay_upheld_refusal_skips_stale_src_drift_and_rejects_writer_failures() {
    todo!()
}
