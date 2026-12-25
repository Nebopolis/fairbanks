//! Integration tests for the unified bidirectional verification leg (`deliver.verify`).

#![allow(clippy::unwrap_used, reason = "integration tests assert loudly")]

use std::sync::Arc;

use fair_base::{Files, MemoryFiles, RepoDir, RepoPath};
use fair_code::CodeFiles;
use fair_target_verify::{
    check_boundaries, check_consumer_surface, check_prod_hygiene, consumer_workspaces,
    parse_boundaries,
};

#[test]
fn check_boundaries_catches_forbidden_calls_and_ignores_comments_and_tests() {
    todo!()
}

#[test]
fn check_boundaries_enforces_dep_layering_rules() {
    todo!()
}

#[test]
fn check_prod_hygiene_flags_unsafe_allow_and_unguarded_panics_but_skips_tests_and_expect() {
    todo!()
}

#[test]
fn check_prod_hygiene_flags_silent_call_drops_but_allows_writes_joins_try_and_expect() {
    todo!()
}

#[test]
fn check_consumer_surface_catches_missing_export_and_discovers_consumer_workspaces() {
    todo!()
}

#[test]
fn check_consumer_surface_counts_a_macro_export_macro_and_not_a_plain_one() {
    todo!()
}

/// A design has no form for a macro, so an exported macro needs no `.fair`
/// declaration while an exported function still does.
#[test]
fn surface_check_asks_a_design_declaration_of_a_shaped_export_and_not_of_a_macro() {
    todo!()
}

#[expect(
    clippy::too_many_lines,
    reason = "end-to-end test walks oracle carry, disk emission, oracle check, and adapters brief"
)]
#[test]
fn deliver_verify_oracle_carry_check_and_adapters_brief_end_to_end() {
    todo!()
}

fn write_phase2_fixture(root: &std::path::Path, opening: &fair_project::Opening) {
    todo!()
}

/// Runs the oracle's carry over the project at `root` and writes what it wrote, and gives each file it wrote with each `verify.stale` finding left.
fn oracle_carried(
    root: &std::path::Path,
    in_use: &fair_layer::engine::InUse,
    opening: &fair_project::Opening,
) -> (Vec<String>, Vec<String>) {
    todo!()
}

#[test]
fn a_suite_with_nothing_left_to_ask_is_written_empty_and_an_absent_one_is_not_made() {
    todo!()
}

#[test]
fn oracle_vectors_reads_transitive_types_boundaries_orders_after_bodies_and_findings_stay_distinct()
{
    todo!()
}

/// A sorted deliverable's statements reach the acceptance with their text, a fingerprint that
/// moves only with the statement, and the items their node's `carries` rows resolve to.
#[test]
fn sorted_statements_reach_the_acceptance_with_their_tied_items() {
    todo!()
}

fn write_phase3_fixture(
    root: &std::path::Path,
    opening: &fair_project::Opening,
) -> (
    Vec<fair_target_verify::VectorSpec>,
    Vec<fair_target_verify::NegativeSpec>,
    Vec<fair_lang::DerivedObligation>,
) {
    todo!()
}

fn phase3_in_use() -> (fair_layer::engine::InUse, fair_project::Opening) {
    todo!()
}

/// The fixture's code kind beside the kinds of `verify`, and the opening of a design over them.
fn phase3_in_use_of(
    verify: &dyn fair_layer::Target,
) -> (fair_layer::engine::InUse, fair_project::Opening) {
    todo!()
}

/// A project whose crate `alpha` answers `negated` as its design does, beside `unbounded`, an
/// existential over every int that the oracle does not lower, with pure tests of both.
fn write_gap_fixture(root: &std::path::Path, opening: &fair_project::Opening) {
    todo!()
}

/// The crate `alpha` of the gap fixture alone, with its pure tests.
fn write_gap_crate(root: &std::path::Path) {
    todo!()
}

/// The module of the gap fixture's design: `negated` and `unbounded`.
const GAP_ALPHA_FAIR: &str = "# fair\n\
     pub fn negated(x: int) → int = 0 - x\n\
     pub fn unbounded(n: int) → bool = ∃ m ∈ int · m > n\n";

/// The design of the gap fixture alone: the Rust crate `alpha` of `negated` and `unbounded`.
fn write_gap_design(root: &std::path::Path, opening: &fair_project::Opening) {
    todo!()
}

/// The design of the Rust crate `alpha`, whose one module is `alpha_fair`, with a verify of it.
fn write_alpha_design(root: &std::path::Path, opening: &fair_project::Opening, alpha_fair: &str) {
    todo!()
}

/// The design whose project file is `project` and whose one module, `alpha`, is `alpha_fair`.
fn write_design(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    project: &str,
    alpha_fair: &str,
) {
    todo!()
}

/// The findings of the whole design check of `folder`, joined as the check joins them.
fn whole_design_check(
    in_use: &fair_layer::engine::InUse,
    folder: &fair_project::Folder,
) -> fair_lang::Checked {
    todo!()
}

/// The pure tests of `alpha`.
const GAP_PURE_TESTS_RS: &str = "\
#[test]
fn negates_a_positive() {
    assert_eq!(alpha::negated(3), -3);
}

#[test]
fn negates_a_negative() {
    assert_eq!(alpha::negated(-4), 4);
}

#[test]
fn is_unbounded() {
    assert!(alpha::unbounded(3));
}
";

/// The hook file of `alpha`, bound to `negated`, with a test of it and the generated cases.
const GAP_HOOK_RS: &str = "\
struct Alpha;
impl crate::__fair_oracle::SpecHooks for Alpha {
    fn negated(&self, x: &i128) -> i128 {
        i128::from(crate::negated(i64::try_from(*x).unwrap()))
    }
}
#[test]
fn negated_answers_as_designed() {
    for x in [-3_i128, 0, 5] {
        assert_eq!(crate::__fair_oracle::ops::negated(&Alpha, &x), -x);
    }
}
crate::__fair_oracle::case_tests!(Alpha);
";

#[test]
fn a_design_with_no_verify_says_once_that_none_covers_its_crate_with_its_statements_and_fails_nothing()
 {
     todo!()
 }

#[test]
fn a_crate_a_verify_with_its_own_adapters_covers_is_not_called_unverified() {
    todo!()
}

#[test]
fn a_verify_that_still_sets_rust_tests_fails_and_names_accepted_tests() {
    todo!()
}

/// The design of `alpha`: `negated`, which its hook holds, beside a `pub opaque` record its
/// `opaque:` negative holds, a record whose construction the crate must reject, which no probe
/// holds, and an effect with a clock contract, which no check holds.
const HELD_AND_UNHELD_ALPHA_FAIR: &str = "# fair
use std.clock
pub fn negated(x: int) → int = 0 - x
pub opaque record Token { id: int }
pub record Sealed { n: int }
  via reject { kind = compile_fail }
effect wait_for_lock
  via clock.blocking
";

#[test]
fn a_verifies_row_already_written_for_a_node_no_check_holds_is_a_gap_once_and_fails_nothing() {
    todo!()
}

/// Writes the suite files of `alpha`'s verify under `root` from its design, as the oracle stage
/// carries them.
fn write_alpha_suite(root: &std::path::Path, opening: &fair_project::Opening) {
    todo!()
}

/// The machine `panel.board`, whose three free dials of 22 settings, which its guards read, make 22^3 = 10 648 states, past the built-in search's bound of 10 000.
const CUT_DESIGN: &str = "# fair
pub enum phase = idle | busy
pub enum signal = go | halt
pub enum level = l0 | l1 | l2 | l3 | l4 | l5 | l6 | l7 | l8 | l9 | l10 | l11 | l12 | l13 | l14 | l15 | l16 | l17 | l18 | l19 | l20 | l21
pub record dials { phase: phase, x: level, y: level, z: level }
machine board over dials.phase on signal initial idle otherwise refuse
  idle on go
    | x = l0 → busy
    | or → stay
  busy on halt
    | y = l0 ∧ z = l0 → idle
    | or → stay
";

#[test]
fn a_machine_whose_search_the_bound_cuts_is_a_gap_the_design_check_states() {
    todo!()
}

/// [`accept_alpha_adapter`] as a carry of a crate built before, which changed the design parts
/// `changed`, or with none as the first carry of a fresh crate.
fn accept_alpha_adapter_over(
    root: &std::path::Path,
    folder: &fair_project::Folder,
    stage: &dyn fair_layer::engine::StageAt,
    writes: &fair_base::FileWrites,
    changed_list: &[fair_base::RepoPath],
    ties: fair_project::StatedTies,
    changed_parts: Option<&[fair_base::PartKey]>,
) -> (Vec<String>, Vec<fair_ties::Tie>) {
    todo!()
}

/// [`accept_alpha_adapter_over`] with every row the accept wrote, of every role.
fn accept_alpha_adapter_rows(
    root: &std::path::Path,
    folder: &fair_project::Folder,
    stage: &dyn fair_layer::engine::StageAt,
    writes: &fair_base::FileWrites,
    changed_list: &[fair_base::RepoPath],
    ties: fair_project::StatedTies,
    changed_parts: Option<&[fair_base::PartKey]>,
) -> (Vec<String>, Vec<fair_ties::Tie>) {
    todo!()
}

#[test]
fn auto_derived_non_rust_adapter_uses_file_program_and_skips_manifest() {
    todo!()
}

#[expect(
    clippy::too_many_lines,
    reason = "integration test exercises adapters judging on stale suites, oracle staleness, and ephemeral judging"
)]
#[test]
fn adapters_judge_reconciles_stale_suites_and_keeps_ephemeral_as_written() {
    todo!()
}

#[test]
fn check_boundaries_ignores_worktree_and_hidden_dirs_but_catches_real_crates() {
    todo!()
}

fn write_inherent_op_oracle_fixture(
    root: &std::path::Path,
) -> (fair_layer::engine::InUse, fair_project::Opening) {
    todo!()
}

#[test]
fn oracle_emits_and_checks_vectors_for_pub_inherent_ops_with_transitive_types() {
    todo!()
}

fn setup_two_rule_inline_alpha_fixture(
    root: &std::path::Path,
    opening: &fair_project::Opening,
) -> fair_project::Folder {
    todo!()
}

const TWO_RULE_BLACK_BOX_TESTS: &str = concat!(
    "#[test]\nfn const_magic() { assert_eq!(alpha::MAGIC, 7); }\n",
    "#[test]\nfn bump_increases() { assert_eq!(alpha::bump(1), 2); }\n",
    "#[test]\nfn hollow_pass() { let _ = alpha::bump; assert_eq!(2 + 2, 4); }\n",
);
const TWO_RULE_FULL_HOOK: &str = concat!(
    "#[cfg(test)]\nmod h {\n",
    "    use crate::__fair_oracle::{ops, rules};\n",
    "    #[test]\n    fn both_rules() {\n",
    "        assert_eq!(crate::bump(1), ops::bump(&Hooks, &1) as i64);\n",
    "        rules::check_rule_r_first(&1).unwrap();\n",
    "        rules::check_rule_r_second(&1).unwrap();\n",
    "        rules::assert_exercised_rules_non_vacuous();\n",
    "    }\n",
    "    struct Hooks;\n",
    "    impl crate::__fair_oracle::SpecHooks for Hooks {\n",
    "        fn bump(&self, x: &i128) -> i128 {\n",
    "            i128::from(crate::bump(i64::try_from(*x).unwrap()))\n",
    "        }\n",
    "    }\n",
    "    crate::__fair_oracle::case_tests!(Hooks);\n",
    "}\n",
);

fn write_and_judge_stage4_alpha(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    in_use: &fair_layer::engine::InUse,
    pure: &str,
    inner: &str,
    hook: &str,
) -> Vec<String> {
    todo!()
}

#[test]
fn skeleton_anti_tautology_allows_all_passing_const_fn_and_model_only_scope() {
    todo!()
}

#[test]
fn partial_multi_tile_bodies_skips_skeleton_anti_tautology() {
    todo!()
}

/// A crate of two ops and a fn, beside a const the fn compares with and an opaque record. The
/// statements a crate test is asked to name are the two branches of `Mode.tag`, `capped`'s body
/// and its two sides of `limit`, and `inc`'s rule; `opaque:alpha.Store` is a fact the host reads
/// from the code. Its ties table holds `rows`, each a `tests` row of a test in
/// `tests/named.rs` by its node, item and reason.
fn setup_named_alpha_fixture(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    rows: &[(&str, &str, &str)],
) -> fair_project::Folder {
    todo!()
}

/// The named fixture with `more`'s design lines after `alpha.fair`'s and its Rust lines after
/// the crate's.
fn setup_named_fixture_with(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    rows: &[(&str, &str, &str)],
    (more_design, more_rust): (&str, &str),
) -> fair_project::Folder {
    todo!()
}

/// The key of the node of `design` whose label ends in `label`.
fn node_key(design: &fair_lang::Design, label: &str) -> fair_base::NodeKey {
    todo!()
}

const NAMED_PURE_TESTS: &str = concat!(
    "use alpha::{Mode, Store, capped};\n",
    "#[test]\nfn tags_each_mode() { assert_eq!(Mode::A.tag(), 1); assert_eq!(Mode::B.tag(), 2); }\n",
    "#[test]\nfn caps_at_the_limit() { assert!(capped(3)); assert!(!capped(4)); }\n",
    "#[test]\nfn inc_adds_to_the_count() { let mut store = Store::default(); assert_eq!(store.inc(2), 2); assert_eq!(store.inc(3), 5); }\n",
);

/// The refusals of `refused` that are about the statements a crate test names.
fn about_statements(refused: &[String]) -> Vec<&String> {
    todo!()
}

#[test]
fn a_stale_id_on_the_row_of_a_file_the_change_leaves_refuses_nothing() {
    todo!()
}
