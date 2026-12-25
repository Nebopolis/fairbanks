//! The lift through a design folder on disk: a workspace of two crates
//! lifted into a design that passes its check, whose every row stands,
//! that a second lift leaves as it is, and that a lift after the code gains
//! an item adds that item's node alone; it states no fact of the code's
//! references or impls, and ties each method of an impl of a lifted trait to
//! its op.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;
use std::time::Duration;

use fair_base::{DesignFile, RepoDir, RepoPath};
use fair_facts::{
    CallBlock, CallFact, CallPaths, Compile, DefPath, FnBody, ItemRef, LiftCompile, LiftIndex, Pos,
};
use fair_form::{Format as _, Json, Whole};
use fair_lang::fixture;
use fair_os::{Disk, WholeFile as _};
use fair_project::{
    EnvMark, Folder, GitCaller, Identity, IndexFile, LiftKinds, LiftReach, LiftScope, Opening,
    ToolCall,
};

/// No layer, so no outline.
struct NoOutlines;

impl fair_project::Outlines for NoOutlines {
    fn outlines(
        &self,
        _: &fair_project::Folder,
        _: &std::collections::BTreeSet<fair_base::PartKey>,
    ) -> Result<Vec<fair_base::Outlined>, fair_lang::FindingWords> {
        todo!()
    }
}

fn opening() -> Opening {
    todo!()
}

/// The language's test kinds of a crate and its workspace, which the lift declares folders of.
fn kinds() -> LiftKinds {
    todo!()
}

/// The text of a file the test or the lift wrote on disk.
fn text(path: &Path) -> String {
    todo!()
}

fn write(top: &Path, files: &[(&str, &str)]) {
    todo!()
}

/// Lifts the workspace at the top into `design`, with the SCIP index at
/// `scip` where given, writes what the lift changes, and gives it.
fn lift(design: &Path, scip: Option<&Path>) -> BTreeMap<DesignFile, Option<String>> {
    todo!()
}

/// Each finding that fails the check of the design in `design`, a warning among them, its rows' findings first.
fn failing(design: &Path) -> Vec<String> {
    todo!()
}

/// The rows of the table `file` of the design in `design`, each as its tab-split cells.
fn cells(design: &Path, file: &str) -> Vec<Vec<String>> {
    todo!()
}

/// The code item of each `carries` row of the ties table whose node has the id `id`.
fn carried_by(design: &Path, id: &str) -> Vec<String> {
    todo!()
}

/// Writes the workspace of `base`, which holds a trait, and `app`, whose type implements it, under `top`.
fn lay_out(top: &Path) {
    todo!()
}

#[test]
fn a_lift_that_adds_only_rows_is_kept_and_changes_the_ties_table_alone() {
    todo!()
}

#[test]
fn a_lifted_workspace_checks_ties_every_node_and_impl_method_and_lifts_again_to_nothing_new() {
    todo!()
}

#[test]
fn the_ties_views_show_the_line_of_each_item_a_row_names() {
    todo!()
}

/// The bytes of a SCIP index of `src` holding one occurrence of each `(line, column, symbol, definition)`.
fn index(src: &str, occurrences: &[(i32, i32, &str, bool)]) -> Vec<u8> {
    todo!()
}

#[test]
fn a_lift_with_a_scip_index_states_referenced_effects_as_may_call_with_no_do() {
    todo!()
}

/// The function `path` of the crate `krate`, in its file `file` under `src/`, whose name starts at `line` and `col`, each from 1.
fn function(krate: &str, file: &str, path: &str, line: u32, col: u32) -> ItemRef {
    todo!()
}

/// A call of `to` the body makes on `paths`, as it makes every call of `to`.
fn call(to: ItemRef, paths: CallPaths, tried: bool) -> CallFact {
    todo!()
}

#[test]
fn a_lift_with_the_rustc_index_states_a_call_after_a_question_mark_in_its_rule_on_ok() {
    todo!()
}

/// Lifts the workspace at the top into `design` as far in as `reach` says, with the rustc index at `index` where given, writes what the lift changes, and gives whether it changed anything.
fn lift_reaching(design: &Path, reach: LiftReach, index: Option<&Path>) -> bool {
    todo!()
}

#[test]
fn a_lift_inside_a_crate_writes_its_private_items_unexported_with_the_calls_between_them() {
    todo!()
}

#[test]
fn a_lift_inside_keeps_a_type_a_public_signature_names_exported_though_its_module_is_private() {
    todo!()
}

#[test]
fn a_lift_inside_gives_each_method_the_generics_of_its_own_impl_when_two_impls_share_a_type() {
    todo!()
}

#[test]
fn a_lift_inside_writes_no_node_for_a_test_module_file_nor_a_build_script_or_example() {
    todo!()
}

#[test]
fn a_lift_ties_one_impl_written_twice_under_cfg_arms_once() {
    todo!()
}

#[test]
fn a_lift_replaces_a_fallen_impl_method_row_without_leaving_a_stale_row() {
    todo!()
}

#[test]
fn a_lift_lifts_associated_consts_of_plain_and_generic_impls() {
    todo!()
}

#[test]
fn a_lift_renames_an_input_parameter_beside_a_call_headed_by_input() {
    todo!()
}

#[test]
fn a_lift_renames_a_parameter_named_like_a_same_folder_call_head() {
    todo!()
}

#[test]
fn a_lift_with_the_rustc_index_orders_do_calls_in_call_order_not_key_order() {
    todo!()
}

/// One block of a body's CFG for test fixtures.
fn block(call: Option<u32>, returns: bool, next: &[u32]) -> CallBlock {
    todo!()
}

#[test]
fn a_callee_called_directly_in_one_arm_and_through_a_helper_in_another_is_stated_as_made() {
    todo!()
}

#[test]
fn a_relift_inside_exports_a_type_named_only_by_a_tied_surface_node() {
    todo!()
}

/// Lifts the one-crate workspace of `code`, which depends on `serde_json`, and gives the text
/// of its design file and the files the lift wrote.
fn lifted_app(code: &str) -> (String, Vec<String>) {
    todo!()
}

/// A one-crate workspace that depends on `serde_json`, and its design, which each lift of new code adds to.
struct App {
    top: fair_os::Scratch,
}

impl App {
    fn new() -> App {
        todo!()
    }

    /// Writes `code` as the crate's root file, lifts it with the rustc index of `bodies` where given, holds the design to its check, and gives what the lift says it left out.
    fn lift(&self, code: &str, bodies: Option<Vec<FnBody>>) -> Vec<String> {
        todo!()
    }

    /// The text of the design file `file`.
    fn design(&self, file: &str) -> String {
        todo!()
    }
}

#[test]
fn a_lifted_record_that_states_less_than_the_code_says_so_and_passes_the_check() {
    todo!()
}

#[test]
fn a_later_lift_names_an_outside_type_by_the_node_an_earlier_one_wrote() {
    todo!()
}

#[test]
fn two_outside_types_whose_paths_join_to_one_name_are_two_nodes() {
    todo!()
}

#[test]
fn an_outside_type_takes_the_parameters_its_fullest_use_writes() {
    todo!()
}

#[test]
fn names_the_design_cannot_spell_or_that_meet_take_a_number_each() {
    todo!()
}

#[test]
fn the_result_of_a_std_module_reads_as_rusts_own() {
    todo!()
}

#[test]
fn a_later_lift_states_the_calls_of_effects_an_earlier_one_wrote() {
    todo!()
}

#[test]
fn a_later_lift_names_each_member_it_leaves_out_of_a_node_the_design_holds() {
    todo!()
}

#[test]
fn a_workspace_scope_reads_a_package_that_is_its_own_workspace() {
    todo!()
}

#[test]
fn a_lift_keeps_standard_nonzero_numbers_as_integers() {
    todo!()
}

#[test]
fn a_lift_writes_the_wire_case_and_names_that_serde_spells() {
    todo!()
}

#[test]
fn a_lift_names_a_renamed_variant_and_leaves_an_untagged_enum_unspelt() {
    todo!()
}

#[test]
fn a_lift_writes_a_newtype_variant_over_a_struct_as_a_spread_and_any_other_one_field_variant_as_p0()
{
    todo!()
}

#[test]
fn a_lift_leaves_out_the_functions_of_a_with_module_and_imports_a_crate_a_node_names() {
    todo!()
}

#[test]
fn a_lift_leaves_out_a_helper_of_another_module_that_a_field_names_by_a_crate_path() {
    todo!()
}

#[test]
fn a_lift_writes_a_function_that_only_gives_its_result_as_a_fn_and_one_that_acts_as_an_effect() {
    todo!()
}
