//! End-to-end host integration tests for the crate-level `accepted_tests` `TestPlan` pipeline.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use super::{
    Fact, FakeBackend, Repo, Report, ReportKind, Said, TIES_PATH, TestHost, answer, calls, common,
    init_rust_adapter_manifest_repo, layer_of, write,
};
use crate::common::Plain as _;
use fair_protocol::{Caller, Service as _};

const ROOT: &str = "# fair 1.0\ndeliver.verify spec { path = \"../verify\", accepted_tests = true, covers = { alpha } }\n";

const PLAN_PATH: &str = "verify/accepted/alpha/plan.tsv";
const PLACED_PATH: &str = "verify/accepted/alpha/placed.tsv";
const REVIEW_PATH: &str = "verify/accepted/alpha/review.tsv";

const DESIGN: &str = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                      pub fn flip(b: bool) → bool\n\
                      pub fn keep(b: bool) → bool\n\
                      pub fn same(b: bool) → bool\n\
                      rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                      rule keeps must then ∀ b ∈ bool · keep(b) = b\n\
                      rule sames must then ∀ b ∈ bool · same(b) = b\n";

const LIB: &str = "//! Three boolean helpers.

/// Inverts `b`.
pub fn flip(b: bool) -> bool {
    !b
}

/// Returns `b`.
pub fn keep(b: bool) -> bool {
    b
}

/// Returns `b`.
pub fn same(b: bool) -> bool {
    b
}
";

const ROWS: &str = "\
flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
keep\talpha:src/lib.rs\tkeep\tcarries\tworker\t\tfn\n\
same\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
keeps\talpha:src/lib.rs\tkeep\tcarries\tworker\t\tfn\n\
sames\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";

fn built_under(root: &str, design: &str, lib: &str, rows: &str) -> Repo {
    todo!()
}

fn fresh() -> Repo {
    todo!()
}

fn folder(brief: &str) -> &str {
    todo!()
}

fn line_patch_at(path: &str, text: &str, at: usize, new: &str) -> String {
    todo!()
}

fn body_patch(dir: &Path, path: &str, function: &str, body: &str) -> String {
    todo!()
}

fn report_edit(host: &TestHost, id: &fair_agent::SessionId, at: &str, said: &str) {
    todo!()
}

fn settle_wire(host: &TestHost) -> String {
    todo!()
}

/// Configurable stand-ins for driving the crate-level `accepted_tests` roles.
struct Harness<'a> {
    plan: &'a dyn Fn(&str, &Path),
    plan_review: &'a dyn Fn(&str, &Path),
    write: &'a dyn Fn(&str, &Path),
    review: &'a dyn Fn(&str, &Path),
    judge: &'a dyn Fn(&str, &Path),
    code: &'a dyn Fn(&str) -> Option<String>,
    fix_lib: Option<(&'a str, &'a str)>,
    disputes: bool,
}

impl Default for Harness<'static> {
    fn default() -> Self {
        todo!()
    }
}

#[derive(Default)]
struct RunLog {
    roles: Vec<&'static str>,
    timeline: Vec<String>,
    briefs: Vec<(&'static str, String)>,
    sent_back: Vec<(String, String)>,
    reported: Vec<String>,
    disputed: Vec<String>,
    fixed: Vec<String>,
}

fn handle_accepted(
    host: &TestHost,
    id: &fair_agent::SessionId,
    brief_text: &str,
    dir: &Path,
    refused: &BTreeMap<String, String>,
    h: &Harness<'_>,
    log: &mut RunLog,
) {
    todo!()
}

fn drive(repo: &Repo, backend: &FakeBackend, host: &TestHost, h: &Harness<'_>) -> RunLog {
    todo!()
}

fn drive_until(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    h: &Harness<'_>,
    stop_after_role: Option<&str>,
) -> RunLog {
    todo!()
}

fn default_plan(brief: &str, dir: &Path) {
    todo!()
}

fn approve_plan(brief: &str, dir: &Path) {
    todo!()
}

fn write_strong_tests(brief: &str, dir: &Path) {
    todo!()
}

fn standard_review(brief: &str, dir: &Path) {
    todo!()
}

fn standard_judge(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn crate_plan_to_settle_freezes_placed_snapshots_and_second_settle_does_zero_work() {
    todo!()
}

fn adopted_review(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn adopted_crate_retains_existing_tests_and_guards_code_changes() {
    todo!()
}

fn inline_review(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn inline_intent_wakes_wiring_in_same_change_and_unused_module_stays_unwired() {
    todo!()
}

#[test]
fn real_code_failure_ruled_code_parks_writer_and_clears_when_code_fixed() {
    todo!()
}

fn write_overstrict(brief: &str, dir: &Path) {
    todo!()
}

fn review_two(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn disputed_guarding_test_ruled_ahead_of_code_task_lets_valid_code_land() {
    todo!()
}

#[test]
fn exhausted_send_backs_emits_unaccepted_finding() {
    todo!()
}

#[test]
fn accepted_tests_false_disables_layer_and_cost_statements_brief_counted_work() {
    todo!()
}

#[test]
fn design_edit_stales_only_linked_intent_and_test_edit_wakes_review_with_placed_diff() {
    todo!()
}

#[test]
fn retained_src_incumbent_false_reject_supersedes_cleanly_without_deadlock() {
    todo!()
}

fn write_prebody_then_inline(brief: &str, dir: &Path) {
    todo!()
}

fn plan_both_prebody(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn fresh_skeleton_places_blind_interface_tests_before_bodies_then_inline_and_review() {
    todo!()
}

#[test]
fn pre_body_dispute_on_skeleton_placed_test_rewrites_and_lets_valid_bodies_land() {
    todo!()
}

fn cold_start_plan(brief: &str, dir: &Path) {
    todo!()
}

fn cold_start_write(brief: &str, dir: &Path) {
    todo!()
}

fn cold_start_review(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn cold_start_rebuild_places_blind_tests_after_skeleton_and_before_bodies() {
    todo!()
}

fn review_with_crate_wide_slip(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn post_body_crate_wide_slip_triggers_single_bounded_plan_revision_and_mechanical_evidence() {
    todo!()
}

#[test]
fn mid_pipeline_restart_resumes_from_saved_plan_without_repeating_accepted_turns() {
    todo!()
}

#[test]
fn pre_body_dead_code_deny_stub_with_unused_helper_places_blind_tests_and_lands() {
    todo!()
}

fn write_weak_revision_then_strong_rework(brief: &str, dir: &Path) {
    todo!()
}

#[test]
fn plan_revision_replays_carried_star_slip_and_blocks_settle_if_still_uncaught() {
    todo!()
}

fn write_weak_then_reworked_keep(brief: &str, dir: &Path) {
    todo!()
}

fn body_patch_u3(dir: &Path, path: &str, function: &str, body: &str) -> String {
    todo!()
}

fn drive_comments_after_judge(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    h: &Harness<'_>,
    commented_lib: &str,
) -> (RunLog, bool) {
    todo!()
}

#[test]
fn rework_skips_stale_unapplied_counter_patch_after_src_drift_and_re_reviews() {
    todo!()
}
