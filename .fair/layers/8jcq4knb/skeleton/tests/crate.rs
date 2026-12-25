//! A crate's layers over design folders, through the engine's face of the layer contract: the units each stage states and where it writes, the import's stubbed tree in the skeleton's own part, the manifest the two derives write in turn, and the crate's own finding.

#![allow(clippy::expect_used, reason = "test helpers fail loudly")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_base::{
    Cell, DesignFile, DesignPath, InDeliverable, NodeKey, RepoEntry, RepoPath, SentWords,
};
use fair_form::Whole;
use fair_lang::{Design, DesignFiles, LayerName};
use fair_layer::engine::{EditBlobs, InUse, Made, StageAt, StatedUnit};
use fair_layer::{ChangedFiles, Direction, Target, TaskFacts, Unit, UnitKey};
use fair_os::{Processes, Run, Runner as _, WholeFile as _};
use fair_project::{
    Departures, Folder, GitCaller, Identity, Opening, ProjectAt, Repository, StatedTie, StatedTies,
    Submitted,
};
use fair_target_code::Code;
use fair_ties::{CodeRole, Place, Recorder, Tie, TieRole, TieRows as _};

/// A crate at the repository's top, with a function and a record.
const CRATE: &str = "# fair 1.0\nvia deliver.code { path = \"..\" }\npub fn next_item(n: int) → int = n + 1\npub record job_spec { id: int }\n";
/// The crate's code.
const LIB: &str = "pub fn next_item(n: i64) -> i64 {\n    n + 1\n}\n\npub struct JobSpec {\n    pub id: i64,\n}\n";
/// The crate's manifest.
const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

/// The language over the code target's kinds.
fn opening() -> Opening {
    todo!()
}

/// A folder whose design is `design`, and the ids fmt mints them, and `files` beside it.
fn project(opening: &Opening, design: &[(&str, &str)], files: &[(&str, &str)]) -> fair_os::Scratch {
    todo!()
}

/// The project in `dir`.
fn folder(dir: &fair_os::Scratch, opening: &Opening) -> Folder {
    todo!()
}

/// The stage of `layer` over the first crate of `at`, read through `in_use`, handed to `then`.
fn with_stage<T>(
    in_use: &InUse,
    at: ProjectAt<'_>,
    layer: &str,
    then: impl FnOnce(&dyn StageAt, &ProjectAt<'_>) -> T,
) -> T {
    todo!()
}

/// The one crate's part of the kept folder in `at`, `.fair/layers/KEY/`.
fn part(at: &ProjectAt<'_>) -> String {
    todo!()
}

/// A path.
fn path(text: &str) -> RepoPath {
    todo!()
}

/// The units of `stage`.
fn units(stage: &dyn StageAt) -> BTreeMap<UnitKey, std::sync::Arc<Unit>> {
    todo!()
}

#[test]
fn the_map_places_nodes_the_skeleton_writes_its_own_part_and_the_bodies_wait_on_it() {
    todo!()
}

#[test]
fn an_import_stubs_the_code_into_the_skeletons_own_part() {
    todo!()
}

#[test]
fn a_crate_and_its_workspace_on_one_folder_write_one_manifest_in_turn() {
    todo!()
}

#[test]
fn a_crate_folder_with_files_and_no_manifest_is_a_warning() {
    todo!()
}

#[test]
fn a_registry_dependency_not_named_by_imports_is_a_warning() {
    todo!()
}

#[test]
fn a_registry_dependency_named_by_imports_is_no_warning() {
    todo!()
}

#[test]
fn a_malformed_manifest_is_a_finding_and_fails_derive() {
    todo!()
}

#[test]
fn module_map_refuses_places_row_for_non_rust_file() {
    todo!()
}

/// Runs `git` in `dir` for tests that pass a repository to a pass stage.
fn git(dir: &Path, args: &[&str]) {
    todo!()
}

#[test]
fn the_ties_pass_writes_answered_carries_row_asks_unanswered_and_skips_nested_nodes() {
    todo!()
}

#[test]
fn where_no_verify_covers_the_crate_the_ties_pass_ties_a_rule_to_the_test_of_its_name() {
    todo!()
}

#[test]
fn a_ties_worker_states_no_tests_row() {
    todo!()
}

#[test]
fn auto_ties_ignores_macro_generated_methods_when_matching_fn_names() {
    todo!()
}

/// A project whose crates `alpha` and `beta` both cover the folder `claims`, which holds the record `claim`; only `beta`'s code declares it. Committed.
fn claims_in_two_crates(opening: &Opening) -> fair_os::Scratch {
    todo!()
}

#[test]
fn a_test_worker_can_see_a_carrying_edit_already_in_another_crate() {
    todo!()
}

/// A result that states a `none` row of `node` for `reason`.
fn stated_none(node: NodeKey, reason: &str) -> Submitted {
    todo!()
}

#[test]
fn a_none_row_one_crates_ties_pass_states_answers_for_that_crate_and_another_crate_is_still_asked()
{
    todo!()
}

/// The key of the node `name` in `at`'s design.
fn node(at: &ProjectAt<'_>, name: &str) -> NodeKey {
    todo!()
}

#[test]
fn non_utf8_module_is_refused_in_accept() {
    todo!()
}

#[test]
fn bodies_accept_and_check_catch_a_skeleton_const_missing_from_code() {
    todo!()
}

#[test]
fn module_map_refuses_empty_result_for_unplaced_stale_nodes() {
    todo!()
}

#[test]
fn module_map_excludes_components_and_flows_from_code_placement() {
    todo!()
}

#[test]
fn a_new_top_level_state_rule_wakes_its_targets_module_and_unreached_rules_are_noted() {
    todo!()
}

#[test]
fn a_module_reads_the_rule_nested_under_an_effect_placed_in_it() {
    todo!()
}

#[test]
fn doc_comment_only_lib_rs_is_not_found() {
    todo!()
}

/// A result that adds a source file no unit holds yet adds each of the file's items.
#[test]
fn the_bodies_shapes_list_the_items_of_a_new_source_file() {
    todo!()
}

#[test]
fn submodule_placement_without_lib_rs_synthesizes_lib_rs() {
    todo!()
}

#[test]
fn tests_only_crate_with_no_src_is_not_found_and_runs_module_map() {
    todo!()
}

#[test]
fn rust_analyzer_indexes_only_when_root_manifest_exists() {
    todo!()
}

#[test]
fn skeleton_module_waits_on_unplaced_sibling_nodes_but_not_none_ties() {
    todo!()
}

/// A manifest beside no Rust source is no code to adopt, so the crate owes its carry: no unit of a code layer stands as found, and the skeleton holds the library root as a module of its own beside the manifest, both waiting on the placing of every node, so no tile of theirs runs before the map. Beside the crate's source, the manifest stands as found, and waits on the placing of each node still unplaced.
#[test]
fn a_manifest_beside_no_code_is_not_found_and_waits_with_the_root_on_the_module_map() {
    todo!()
}

/// A module map that places a node in a file directly under `src/` of a crate with no root yet is accepted, since the skeleton writes `src/lib.rs` with the `mod` line that declares it.
#[test]
fn a_module_map_places_a_node_in_a_top_level_module_of_a_crate_with_no_root_yet() {
    todo!()
}

/// Writes `text` at `rel` under the project's top.
fn put(dir: &fair_os::Scratch, rel: &str, text: &str) {
    todo!()
}

/// Writes a `places` row for each `(node, file)` of the first crate's design.
fn place(dir: &fair_os::Scratch, opening: &Opening, rows: &[(&str, &str)]) {
    todo!()
}

/// Writes a `places` row for each `(node, file, item)` of the first crate's design, and a `carries` row of the node to `item` in that file where it names one, then the lines `more`, each `KRATE` in it the crate's key.
fn place_carried(
    dir: &fair_os::Scratch,
    opening: &Opening,
    rows: &[(&str, &str, Option<&str>)],
    more: &str,
) {
    todo!()
}

/// What the stage `layer` refuses of a carry of the stale units `stale` that states no row, as one text each.
fn refused_carry(in_use: &InUse, read: &Folder, layer: &str, stale: &[&str]) -> Vec<String> {
    todo!()
}

/// The skeleton's units of a crate at the top with `src/lib.rs` and a crate test `tests/claims.rs`
/// that a `tests` row ties, under the project file `root`, and the bodies' brief of `src/lib.rs`.
fn units_beside_a_crate_test(root: &str) -> (BTreeSet<UnitKey>, String) {
    todo!()
}

#[test]
fn a_crate_test_a_verify_s_agents_write_is_no_module_of_the_crate() {
    todo!()
}

#[test]
fn a_skeleton_copy_declaring_a_mod_no_tile_owns_or_lacking_a_placed_file_is_refused() {
    todo!()
}

#[test]
fn a_crate_with_both_roots_keeps_a_module_under_the_root_that_declares_it_and_a_new_one_in_the_library()
 {
     todo!()
 }

#[test]
fn a_test_module_in_its_own_file_is_a_module_the_crate_holds() {
    todo!()
}

/// A module lacks each node placed in it that no `carries` row names an item of it for, and keeps each item only rows of a node the design no longer has name, in its copy and in its code alike.
#[test]
fn a_module_lacks_each_placed_node_no_item_carries_and_each_item_of_a_gone_node() {
    todo!()
}

/// A skeleton carry that writes the item of each new node placed in a module and states no row is accepted, and the host states each node's `carries` row to the one item of its name and kind; a copy that leaves a node's item out is refused, naming the node.
#[test]
fn the_skeleton_accept_states_the_carries_row_of_a_node_its_copy_answers_by_name() {
    todo!()
}

/// When a skeleton task owns multiple module copies and declares an associated constant (or item)
/// inside its owning type's sibling copy rather than the originally placed module, `Skeleton::accept`
/// auto-ties the node across sibling copies and migrates its `places` row cleanly.
#[test]
fn the_skeleton_accept_auto_ties_across_sibling_copies_and_migrates_places() {
    todo!()
}

/// Where the tree holds no copy of a module yet, the skeleton answers what the module lacks from the code it finds, which an import stubs the copy from: nothing where each placed node has its item, and the placed node that has none.
#[test]
fn a_module_with_no_copy_yet_lacks_what_its_found_code_lacks() {
    todo!()
}

#[test]
fn a_map_result_placing_a_node_below_a_folder_no_module_holds_is_refused() {
    todo!()
}

#[test]
fn each_parent_body_task_waits_on_the_files_its_mods_name_and_the_brief_grants_only_its_tile() {
    todo!()
}

#[test]
fn every_layers_brief_lists_the_declared_checks_for_the_crate() {
    todo!()
}

/// A crate's folder that declares a check beside its one function.
const CHECKED: &str = "\
# fair
via deliver.code { path = \"../app\" }
deliver.check lint { program = \"cargo\", args = [\"clippy\", \"-p\", \"app\"] }
section app
pub fn cap(x: int) → int = x + 10
";

/// The crate of [`CHECKED`], committed, with `cap` placed in `src/lib.rs` and carried by its item there, and its skeleton's copy `copy`.
fn checked_crate(opening: &Opening, copy: &str) -> fair_os::Scratch {
    todo!()
}

/// The line of a skeleton carry's brief of the copy of `src/lib.rs`.
fn lib_copy_line(in_use: &InUse, read: &Folder) -> String {
    todo!()
}

/// A check is no node a crate's layers carry: the skeleton's brief names no node for it, its accept takes a copy with nothing for it, and the ties pass asks nothing of it.
#[test]
fn a_check_in_a_crate_folder_is_no_node_the_crate_carries() {
    todo!()
}

/// A `carries` row a project already holds of a check names a dead item: the skeleton finds the copy's item of it gone, its brief names the item, and its accept refuses the copy that keeps it and takes one that drops the item and the row.
#[test]
fn a_carries_row_of_a_check_names_a_dead_item() {
    todo!()
}

/// A held `none` row of a check stays and checks clean, and no layer plans a unit, dead item or tie question for it.
#[test]
fn a_none_row_of_a_check_checks_clean_and_plans_nothing() {
    todo!()
}

#[test]
fn module_map_accepts_none_tie_and_clears_unrealized_finding() {
    todo!()
}

#[test]
fn module_map_refuses_none_tie_on_owned_pub_api_node() {
    todo!()
}

#[test]
fn skeleton_and_bodies_briefs_distinguish_fair_pub_from_rust_pub() {
    todo!()
}

#[test]
fn deliver_code_validates_lang_enum_and_rust_params() {
    todo!()
}

#[test]
fn skeleton_and_bodies_accept_refuse_omitted_stale_module_files() {
    todo!()
}

#[test]
fn covering_code_deliverables_split_conceptual_folder_across_packages() {
    todo!()
}

fn shared_consumer_fixture(
    opening: &fair_project::Opening,
) -> (
    fair_os::Scratch,
    fair_base::NodeKey,
    fair_base::NodeKey,
    fair_base::NodeKey,
    fair_base::NodeKey,
) {
    todo!()
}

#[test]
fn use_imports_surface_shared_bindings_in_code_briefs() {
    todo!()
}

#[test]
fn duplicate_carry_for_imported_node_is_flagged() {
    todo!()
}

#[test]
fn an_impl_of_another_packages_trait_carries_its_op_beside_the_trait() {
    todo!()
}

#[test]
fn out_of_scope_ties_are_ignored_in_bodies_and_units() {
    todo!()
}

#[test]
fn transitive_cargo_path_deps_order_bodies_and_surface_downstream_checks() {
    todo!()
}

fn assert_downstream_consumer_briefs(
    in_use: &InUse,
    revision: &fair_layer::engine::Revision<'_>,
    alpha_deliv: NodeKey,
    leaf_deliv: NodeKey,
    facts: &TaskFacts<'_>,
) {
    todo!()
}

fn run_adopted_bodies_accept(
    design_text: &str,
    lib_src: &str,
    skel_src: &str,
    ties: Vec<fair_project::StatedTie>,
) -> Vec<String> {
    todo!()
}

#[test]
fn bodies_accept_refuses_allow_dead_code_and_production_unwrap_but_allows_cfg_test() {
    todo!()
}

/// The code target's kinds beside `verify`, a stand-in for the verification target's, and the
/// opening of a project over them.
fn with_verify(
    verify: &'static fair_lang::KindDecl<fair_lang::PlainFolder, fair_lang::Covering>,
) -> (InUse, Opening) {
    todo!()
}

fn init_blob_repo(dir: &fair_os::Scratch, opening: &Opening) -> fair_project::Repository {
    todo!()
}

fn back_edit_project(
    opening: &Opening,
    now_public_src: &str,
) -> (fair_os::Scratch, fair_project::Repository) {
    todo!()
}

#[test]
fn bodies_back_brief_includes_call_context_and_accept_refuses_silent_public_noop() {
    todo!()
}

#[test]
fn machine_governs_modules_without_forcing_module_map_placement() {
    todo!()
}

#[test]
fn bodies_accept_refuses_glob_reexport_dropped_lints_and_surface_leaks() {
    todo!()
}

#[test]
fn skeleton_uses_standard_tier_compile_check_and_accepts_symbol_reshape() {
    todo!()
}

#[test]
fn bodies_accept_refuses_untied_tests_and_coarse_parent_ties() {
    todo!()
}

#[test]
fn bodies_accept_defers_submodule_pub_while_unowned_root_reexports_and_refuses_root() {
    todo!()
}

struct Overlay<'a> {
    base: &'a dyn fair_base::Files,
    top: BTreeMap<RepoPath, Vec<u8>>,
}

impl fair_base::Files for Overlay<'_> {
    fn open(
        &self,
        at: &RepoPath,
        into: &mut fair_base::Sink<'_>,
    ) -> Result<bool, fair_base::Unreadable> {
        todo!()
    }

    fn paths(&self, dir: &fair_base::RepoDir) -> Result<Vec<RepoPath>, fair_base::Unreadable> {
        todo!()
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, fair_base::Unreadable> {
        todo!()
    }

    fn is_dir(&self, dir: &fair_base::RepoDir) -> Result<bool, fair_base::Unreadable> {
        todo!()
    }
}

/// Runs `layer`'s `accept` on `src/lib.rs` in `direction` over `offered` overlaid onto the
/// project's files and returns the rendered refusal strings.
fn accept_refusals(
    in_use: &InUse,
    read: &Folder,
    layer: &str,
    direction: Direction,
    offered: Vec<(RepoPath, Vec<u8>)>,
    changed: &BTreeSet<RepoPath>,
) -> Vec<String> {
    todo!()
}

fn assert_refused_at(refused: &[String], file: &str, line: u32) {
    todo!()
}

fn assert_not_refused_at(refused: &[String], file: &str, line: u32) {
    todo!()
}

fn assert_briefs_hold_no_design_path(in_use: &InUse, read: &Folder) {
    todo!()
}

fn citation_project(opening: &Opening) -> fair_os::Scratch {
    todo!()
}

#[test]
fn skeleton_refuses_kept_folder_citations_and_unreadable_files_and_briefs_hold_no_design_path() {
    todo!()
}

#[expect(
    clippy::too_many_lines,
    reason = "integration test compares normal carry vs ripple accept on pre-existing gone-node debt"
)]
#[test]
fn bodies_accept_shape_only_ripple_skips_preexisting_gone_node_debt() {
    todo!()
}

#[test]
fn bodies_accept_allows_removed_orphan_module_and_relocated_skeleton_symbol() {
    todo!()
}

#[test]
fn bodies_removal_carries_back_for_non_root_module_when_root_stays() {
    todo!()
}

#[test]
fn bodies_carry_and_finish_refuse_kept_folder_citations_including_new_rust_files() {
    todo!()
}

#[test]
fn project_check_warns_once_per_file_with_held_kept_folder_citations() {
    todo!()
}

#[test]
fn briefs_inline_scoped_fair_source_and_deduplicate_governing_rules() {
    todo!()
}

#[test]
fn briefs_deduplicate_explicitly_tied_nested_child_under_parent() {
    todo!()
}

#[test]
fn briefs_omit_verbatim_header_when_first_node_exceeds_inline_cap() {
    todo!()
}

#[test]
fn briefs_cap_overflow_pointer_list_at_64_entries() {
    todo!()
}

#[test]
fn briefs_truncate_oversized_fair_excerpts_at_node_boundary_with_file_line_pointers() {
    todo!()
}

#[test]
fn inherent_op_not_placed_in_module_map_and_auto_ties_to_method() {
    todo!()
}

#[test]
fn inherent_op_satisfies_coarse_parent_tie_check() {
    todo!()
}

#[test]
fn inherent_op_auto_ties_when_impl_lives_in_submodule() {
    todo!()
}

fn assert_private_fn_bodies_semantics(stage: &dyn fair_layer::engine::StageAt, at: &ProjectAt<'_>) {
    todo!()
}

#[test]
fn private_fn_helpers_are_unplaced_govern_transitively_and_flag_orphans() {
    todo!()
}

#[test]
fn module_map_brief_includes_deterministic_sectioned_type_reference_graph() {
    todo!()
}

fn places_tie(node_name: &str, file: &str) -> StatedTie {
    todo!()
}

fn assert_skeleton_places_accept(stage: &dyn fair_layer::engine::StageAt, at: &ProjectAt<'_>) {
    todo!()
}

#[test]
fn skeleton_accept_allows_places_relocation_and_refuses_unplaced_drop() {
    todo!()
}

fn collect_tree_leaves(nodes: &[fair_layer::engine::UnitTree], out: &mut Vec<String>) {
    todo!()
}

fn find_tree_part<'a>(
    nodes: &'a [fair_layer::engine::UnitTree],
    target: &str,
) -> Option<&'a [fair_layer::engine::UnitTree]> {
    todo!()
}

fn core_cluster_holding(
    branch: &[fair_layer::engine::UnitTree],
    member: &str,
) -> Option<Vec<String>> {
    todo!()
}

fn fair_ties_layout_files() -> Vec<(&'static str, &'static str)> {
    todo!()
}

#[test]
fn bodies_hierarchical_unit_tree_groups_submodules_deterministically_and_keeps_lib_last() {
    todo!()
}

fn thirty_module_layout_files() -> Vec<(String, String)> {
    todo!()
}

#[test]
fn bodies_hierarchical_unit_tree_handles_30_module_crate_with_12_module_submodule() {
    todo!()
}

#[test]
fn bodies_order_has_zero_content_cycles_with_lib_rs_and_parent_modules() {
    todo!()
}

fn accept_skeleton_on(
    in_use: &InUse,
    dir: &fair_os::Scratch,
    opening: &Opening,
    owned: &[&str],
    submitted: &Submitted,
) -> Vec<String> {
    todo!()
}

#[test]
fn skeleton_refuses_emptying_parent_with_surviving_child_or_ties_and_accepts_emptying_subtree() {
    todo!()
}

#[test]
fn bodies_no_question_returns_true_when_skeleton_emptied_every_module_in_tile() {
    todo!()
}

#[test]
fn crate_root_extra_grants_include_nested_submodules_for_carry_only_and_never_back() {
    todo!()
}

#[test]
fn skeleton_checks_sibling_seams_internal_interfaces_and_formats_canonically() {
    todo!()
}

fn assert_skeleton_brief_surfaces_pace(in_use: &InUse, dir: &fair_os::Scratch, opening: &Opening) {
    todo!()
}

fn assert_skeleton_formats_canonically(
    in_use: &InUse,
    dir: &fair_os::Scratch,
    opening: &Opening,
    tree: &str,
    submitted: &Submitted,
) {
    todo!()
}

const VALID_CRATE_LINTS: &str = "\
#![forbid(
    unsafe_code,
    clippy::disallowed_methods,
    clippy::disallowed_types,
)]
#![deny(
    dead_code,
    unreachable_pub,
    unnameable_types,
)]
";

#[test]
fn bp7_ratchet_enforces_crate_root_lints_and_prod_allows() {
    todo!()
}

#[test]
fn bp7_ratchet_enforces_prod_allows_and_reasoned_expects() {
    todo!()
}

#[test]
fn bp7_ratchet_enforces_scattered_inherent_impls_across_module_tree() {
    todo!()
}

fn scattered_impls_fixture(opening: &Opening) -> fair_os::Scratch {
    todo!()
}

#[test]
fn bp7_ratchet_enforces_binary_firewall() {
    todo!()
}

#[test]
fn bp7_ratchet_runs_on_carry_back_for_adopted_crates() {
    todo!()
}

const WS_LINTS_MANIFEST: &str = "\
[workspace]
members = [\"crates/alpha\"]

[workspace.lints.rust]
unsafe_code = \"forbid\"
dead_code = \"deny\"
unreachable_pub = \"deny\"
unnameable_types = \"deny\"
";

const PKG_INHERITING_LINTS: &str = "\
[package]
name = \"alpha\"
version = \"0.1.0\"
edition = \"2024\"

[lints]
workspace = true
";

const PKG_NO_LINTS: &str = "\
[package]
name = \"alpha\"
version = \"0.1.0\"
edition = \"2024\"
";

fn accept_bodies_unit_changed(
    dir: &fair_os::Scratch,
    opening: &Opening,
    in_use: &InUse,
    stale_unit: &str,
    changed_path: &str,
) -> Vec<String> {
    todo!()
}

#[test]
fn bp7_ratchet_catches_warn_downgrade_and_dual_roots() {
    todo!()
}

#[test]
fn bp7_ratchet_catches_cargo_toml_edits_on_carry_and_back() {
    todo!()
}

#[test]
fn bp7_ratchet_requires_explicit_workspace_lint_inheritance_on_root_packages() {
    todo!()
}

#[test]
fn bp7_ratchet_catches_cfg_attr_warn_downgrades() {
    todo!()
}

#[test]
fn piece3a_private_helper_types_govern_instead_of_placing() {
    todo!()
}

#[test]
fn piece3c_pub_rule_only_crate_stays_internal() {
    todo!()
}

const PIECE3D_DESIGN: &str = "\
# fair 1.0
via deliver.code { path = \"../crates/alpha\", lang = rust }
enum MPhase = idle | busy
enum MEvent = go
record MState { phase: MPhase, n: int } where m_ok(n)
fn m_ok(n: int) → bool = n ≥ 0
machine m_machine over MState.phase on MEvent initial idle otherwise stay
  idle on go → busy
fn merge_helper(x: int) → int = x + 1
pub record Table { n: int }
  op hidden_step(self) → int = self.n
  pub op merged(self, x: int) → int = merge_helper(self.n + x)
";

#[test]
fn piece3d_private_helper_routing_machine_fn_and_unshown() {
    todo!()
}

#[test]
fn piece4a_skeleton_enforces_cost_table_crate_lints_and_keeps_stub_seeding() {
    todo!()
}

#[test]
fn piece4c_cost_table_wrappers_bypasses_non_adopted_back_and_unreadable_lint_root() {
    todo!()
}

#[test]
fn piece4b_bodies_enforces_cost_table_and_crate_lints_even_on_non_stale_stub_lib_root() {
    todo!()
}

#[test]
fn bodies_manifest_tile_checks_forbids_without_requiring_denies_on_untouched_stub_root() {
    todo!()
}

#[test]
fn track_c_cost_table_refuses_record_set_even_with_extra_map() {
    todo!()
}

fn skeleton_brief_for(in_use: &InUse, read: &Folder, stale: &[&str]) -> String {
    todo!()
}

fn accept_skeleton_and_collect_files(
    in_use: &InUse,
    read: &Folder,
    stale: &[&str],
) -> (Vec<String>, BTreeMap<String, String>) {
    todo!()
}

fn piece4_cost_table_fixture() -> (Opening, InUse, fair_os::Scratch, String) {
    todo!()
}

#[test]
fn skeleton_brief_checklist_includes_pub_ops_and_prioritizes_placed_over_governing() {
    todo!()
}

#[test]
fn skeleton_accept_refuses_omitted_declared_pub_op_before_cargo_checks() {
    todo!()
}

#[test]
fn cost_budget_guidance_surfaces_in_skeleton_and_bodies_briefs() {
    todo!()
}

fn assert_skeleton_surface_stripped(skel: &str) {
    todo!()
}

#[test]
fn skeleton_brief_strips_opaque_model_fields_op_bodies_and_private_helpers_while_bodies_keeps_them()
{
    todo!()
}

fn assert_stubbed_skeleton_audit_stage(
    stage: &dyn fair_layer::engine::StageAt,
    tree_lib: &RepoPath,
    tree_manifest: &RepoPath,
    src_lib: &RepoPath,
) {
    todo!()
}

#[test]
fn skeleton_audits_adopted_rust_crates_with_one_pass_policy_and_tree_paths() {
    todo!()
}

/// fair-facts' design as one revision of it stated it, with the two folders it imports reduced to the types it names.
const FACTS_DESIGN: [(&str, &str); 6] = [
    ("project.fair", "# fair 1.0\n"),
    ("facts/facts.fair", include_str!("facts_cascade/facts.fair")),
    ("facts/laws.fair", include_str!("facts_cascade/laws.fair")),
    ("facts/paths.fair", include_str!("facts_cascade/paths.fair")),
    (
        "foundation/form/form.fair",
        "# fair\npub opaque record Fault { why: text }\n",
    ),
    (
        "language/base/base.fair",
        "# fair\npub record CrateName { written: text, rust: text }\npub record RepoPath { steps: list[text] }\n",
    ),
];

/// Where fair-facts' crate stands.
const FACTS_CRATE: &str = "crates/facts/fair-facts";

/// The nodes that revision changed or added among those `src/lib.rs` reads, as the cascade's bodies brief named them.
const FACTS_EDITED: [&str; 14] = [
    "facts.Segment",
    "facts.Segment.of",
    "facts.Segment.display",
    "facts.DefPath",
    "facts.DefPath.of",
    "facts.def_path_from_str",
    "facts.def_path_display",
    "facts.item_ref_display",
    "facts.r_source_implies_in_source",
    "facts.r_in_source_implies_written",
    "facts.r_written_disjoint_from_generated",
    "facts.r_accepts_helper_matches_strong_followed",
    "facts.r_def_path_round_trips",
    "facts.r_lift_index_round_trips",
];

/// The changed nodes the cascade's bodies worker answered `unchanged`.
const FACTS_UNCHANGED: [&str; 10] = [
    "facts.Segment.of",
    "facts.Segment.display",
    "facts.DefPath.of",
    "facts.def_path_from_str",
    "facts.def_path_display",
    "facts.item_ref_display",
    "facts.r_source_implies_in_source",
    "facts.r_in_source_implies_written",
    "facts.r_written_disjoint_from_generated",
    "facts.r_accepts_helper_matches_strong_followed",
];

/// fair-facts' design with its crate's library `lib`, its test file `tests` and its tie rows `ties`, each row's node by its name and its crate as `KRATE`.
fn facts_project(opening: &Opening, lib: &str, tests: &str, ties: &str) -> fair_os::Scratch {
    todo!()
}

/// The `carries` and `tests` rows of `after` that `before` lacks, as the bodies worker states them.
fn stated_rows(before: &str, after: &str) -> Vec<StatedTie> {
    todo!()
}

/// What the bodies stage of fair-facts' crate refuses of the result of the cascade a revision of its design set off: its code as it stood before is the revision `before`, the cascade's rows with `lib` as its library and `tests` as its test file are handed as the worker's result, and the task carries the changed nodes, with the ones its worker answered `unchanged`.
fn facts_cascade_refusals(lib: &str, tests: &str) -> Vec<String> {
    todo!()
}

/// A revision of fair-facts' design changed fourteen nodes of code that already met them, and its cascade's workers handed back code that also made `FORMAT_VERSION` private, added `ParamPath::new` and derived `Clone`, `Debug`, `PartialEq` and `Eq` on the index's records, none of whose nodes the revision touched. Accept refuses each of those, naming the item, its node and the change, and refuses nothing of the items that carry a changed node.
#[test]
fn a_cascade_result_that_changes_the_surface_of_nodes_its_edit_left_is_refused_naming_each() {
    todo!()
}

/// The cascade's library, which its workers rewrote.
const FACTS_LIB_AFTER: &str = include_str!("facts_cascade/after-lib.rs.txt");

/// The cascade's test file, which its workers rewrote.
const FACTS_TESTS_AFTER: &str = include_str!("facts_cascade/after-facts_invariants.rs.txt");

/// The cascade's result that also exports `HEADER_MAGIC`, which carries the non-`pub` node `facts.header_magic` the revision did not change: the surface check judges the item, since the result changes what callers see of it, and refuses its leak and its new export.
#[test]
fn a_cascade_result_that_exports_an_item_of_an_unchanged_private_node_is_refused_as_a_leak() {
    todo!()
}

/// The cascade's result with one more edit, to the test of `facts.lift_index_read`, a node the revision did not change, which the cascade left as it was: accept refuses it, naming the test, its node and the change.
#[test]
fn a_cascade_result_that_edits_a_test_of_a_node_its_edit_left_is_refused() {
    todo!()
}

/// The folders of the repository's own design that the fair-ties design reads, as the fair-ties carry read them.
const TIES_DESIGN: &[&str] = &[
    "language/ties",
    "language/base",
    "language/code",
    "facts",
    "foundation/form",
];

/// Where the fair-ties skeleton placed each node, as its first skeleton brief listed them.
const TIES_PLACED: &[(&str, &[&str])] = &[
    ("src/at.rs", &["TiesAt"]),
    ("src/codes.rs", &["TiesCode"]),
    ("src/declared.rs", &["CodeDeliverable", "TiedParts"]),
    (
        "src/follow.rs",
        &[
            "Unresolved",
            "Fallen",
            "CodeFacts",
            "ResolvedRow",
            "Moves",
            "CommitSpan",
        ],
    ),
    (
        "src/ties/code.rs",
        &["FileAt", "CodeAt", "Link", "Stamp", "LinkFault"],
    ),
    (
        "src/ties/editing.rs",
        &["heading_follow_rule", "TiesEditing"],
    ),
    (
        "src/ties/merge.rs",
        &["MergeSide", "MarkedTable", "TiesMeeting", "TiesMerged"],
    ),
    (
        "src/ties/role.rs",
        &[
            "tied_roles",
            "CodeRole",
            "TieRole",
            "Recorder",
            "TestReason",
            "Place",
        ],
    ),
    (
        "src/ties.rs",
        &["UnreadNames", "TestTieCounts", "Tie", "TieRows"],
    ),
    ("src/ties/table.rs", &["TiesTable", "TiesEdit"]),
];

/// The design files in `folders` of the copy of the repository's own design that the fair-ties carry read, each by its path in the design folder.
fn ties_design(folders: &[&str]) -> Vec<(String, String)> {
    todo!()
}

/// The key of the fair-ties crate in `at`.
fn ties_key(at: &ProjectAt<'_>) -> NodeKey {
    todo!()
}

/// The project of the fair-ties design with its nodes placed as [`TIES_PLACED`] holds, its crate's manifest, and the copies `copies` in the crate's skeleton tree.
fn ties_skeleton_project(opening: &Opening, copies: &[(&str, &str)]) -> fair_os::Scratch {
    todo!()
}

/// What the fair-ties skeleton refuses of a carry of the stale units `stale` that states no row, and the carry's brief.
fn ties_skeleton_carry(in_use: &InUse, read: &Folder, stale: &[&str]) -> (Vec<String>, String) {
    todo!()
}

/// The copies of `src/ties/code.rs` and `src/ties/role.rs` a fresh carry of fair-ties accepted, less the `mod statements;` verification declares after, whose bodies then could not read `Link`'s shape from `src/ties.rs` and `src/ties/table.rs`.
const TIES_CODE: &str = include_str!("ties-skeleton/code.rs.txt");
const TIES_ROLE: &str = include_str!("ties-skeleton/role.rs.txt");

#[test]
fn the_skeleton_refuses_a_field_and_shape_type_private_to_their_module_that_the_design_reads_from_another()
 {
     todo!()
 }

/// What the skeleton refuses of a carry of every module of the crate at the top of a project of `design`, its nodes placed and carried as `rows` hold, with the copies `copies` in its skeleton tree, and the lines `more` beside those rows.
fn refused_skeleton_of(
    design: &str,
    rows: &[(&str, &str, Option<&str>)],
    more: &dyn Fn(&ProjectAt<'_>) -> String,
    copies: &[(&str, &str)],
) -> Vec<String> {
    todo!()
}

/// A token read across the crate: its record placed in `src/outer/token.rs`, and the fn reading its field in `src/other/reader.rs`, a cousin.
const COUSIN_DESIGN: &str = "# fair 1.0
via deliver.code { path = \"..\" }
pub opaque record Token { id: int }
pub fn read_id(t: Token) → int = t.id
pub fn outer_marker(n: int) → int = n
pub fn other_marker(n: int) → int = n
";

/// The copies of [`COUSIN_DESIGN`]'s modules, `Token`'s field declared as `field`, beside a private `Token` of `src/outer.rs` that carries no node.
fn cousin_copies(field: &str) -> Vec<(&'static str, String)> {
    todo!()
}

#[test]
fn the_skeleton_refuses_a_restricted_field_that_does_not_reach_the_cousin_module_reading_it() {
    todo!()
}

/// A lamp whose machine, carried by a step fn beside its switch, reads the lamp's fields.
const MACHINE_DESIGN: &str = "# fair 1.0
via deliver.code { path = \"..\" }
pub enum Mode = off | lit
pub opaque record Lamp { mode: Mode, locked: bool }
pub enum Switch = press | reset
machine lamp_cycle over Lamp.mode on Switch initial off otherwise stay
  off on press
    | locked → stay
    | else → lit
  lit on reset → off
";

#[test]
fn the_skeleton_refuses_a_private_field_a_machine_reads_from_another_module() {
    todo!()
}

/// Two records whose fields a fn of another module reads, each kept private behind an accessor: `Token`'s in a module under its own, and `Count`'s in an impl of one instance of it.
const ACCESSOR_DESIGN: &str = "# fair 1.0
via deliver.code { path = \"..\" }
pub opaque record Token { id: int }
pub opaque record Count { n: int }
pub fn read_id(t: Token) → int = t.id
pub fn read_n(c: Count) → int = c.n
pub fn token_view(t: Token) → int = 0
";

#[test]
fn an_accessor_in_another_file_or_an_impl_of_a_generic_instance_meets_a_field_read() {
    todo!()
}
