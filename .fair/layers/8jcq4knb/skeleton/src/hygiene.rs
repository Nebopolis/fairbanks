//! Token/AST-based hard crate-root lint and structural hygiene ratchet for `adopted = true` crates.
//!
//! Enforces three invariants during `BodiesLayer::accept()` (both `Carry` and `Back`):
//! 1. Crate-root lint attributes (`#![forbid(unsafe_code, clippy::disallowed_methods,
//!    clippy::disallowed_types)]` and `#![deny(dead_code, unreachable_pub, unnameable_types)]`),
//!    supporting binary `src/main.rs` + `src/app.rs` firewalls and workspace-inherited lints.
//! 2. Zero production `#[allow(...)]` / `#![allow(...)]` or unreasoned `#[expect(...)]` in `src/`
//!    (via `fair-code`'s tree-sitter hygiene scan, exempting `#[cfg(test)]` / `#[test]`).
//! 3. No scattered inherent `impl Type` blocks outside `Type`'s declaring module, direct parent
//!    module, or direct child submodule (allowing all trait impls and `#[cfg(test)]` blocks).

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{FileOf, Files, FilesAs as _, InDeliverable, NodeKey, RepoPath};
use fair_code::{CodeItems, CodeType, FieldShape, ItemKind, ItemShape, Manifest, ReadFile};
use fair_layer::{Accepting, LayerError, Offered, Over, Writing};
use fair_ties::{CodeRole, Tie, TieRole};

use crate::krate::Crate;

/// Lints required at `#![forbid(...)]` strength on every `adopted = true` crate.
pub(crate) const REQUIRED_FORBID_LINTS: &[&str] = &[
    "unsafe_code",
    "clippy::disallowed_methods",
    "clippy::disallowed_types",
];

/// Lints required at `#![deny(...)]` (or stronger `#![forbid(...)]`) strength on every
/// `adopted = true` crate.
pub(crate) const REQUIRED_DENY_LINTS: &[&str] =
    &["dead_code", "unreachable_pub", "unnameable_types"];

const LIB_RS: &str = "src/lib.rs";
const MAIN_RS: &str = "src/main.rs";
const APP_RS: &str = "src/app.rs";
const CARGO_TOML: &str = "Cargo.toml";

/// Whether `file` is a Rust source module under `src/`.
pub(crate) fn is_src_rust_file(file: &InDeliverable) -> bool {
    todo!()
}

/// Whether `file` is a crate root (`src/lib.rs` or `src/main.rs`) or the binary firewall (`src/app.rs`).
pub(crate) fn is_lint_root_file(file: &InDeliverable) -> bool {
    todo!()
}

/// Whether `file` is the crate manifest (`Cargo.toml`).
pub(crate) fn is_manifest_file(file: &InDeliverable) -> bool {
    todo!()
}

/// Resolves lints configured in the crate's `Cargo.toml` (and `[workspace.lints]` ONLY when the
/// package declares `[lints] workspace = true`, checking `pkg` itself first for root packages and
/// then walking ancestors).
fn manifest_lint_levels(
    krate: &Crate,
    files: &dyn Files,
    prefer_tree: bool,
) -> Result<(BTreeSet<String>, BTreeSet<String>), LayerError> {
    todo!()
}

/// The manifest of the workspace that `krate`, whose own manifest is `pkg`, belongs to: `pkg` where it declares one, else that of the nearest folder above that does.
pub(crate) fn workspace_of(
    krate: &Crate,
    pkg: Manifest,
    files: &dyn Files,
) -> Result<Option<Manifest>, LayerError> {
    todo!()
}

/// Which layer tree is being checked for required crate-root lints.
#[derive(Clone, Copy)]
enum LintTarget<'a> {
    /// Skeleton copies in a layer's folder: checks `#![forbid(...)]` only; `#![deny(...)]`
    /// waits for `bodies`.
    SkeletonTree,
    /// Real crate `src/` under `bodies`: checks `#![forbid(...)]` always, and `#![deny(...)]` on
    /// any crate root that is in `checked` or is no longer a skeleton stub.
    CrateCode {
        checked: &'a BTreeSet<InDeliverable>,
    },
}

/// Checks required crate-root `#![forbid(...)]` and `#![deny(...)]` attributes on an `adopted = true`
/// crate using `fair-code`'s tree-sitter AST inner-attribute extraction.
///
/// Checks `src/lib.rs` when present AND independently checks `src/main.rs` (accepting the binary
/// firewall on `src/app.rs` when present). Skips `REQUIRED_DENY_LINTS` on a crate root that is
/// still an unowned `// fair-skeleton-stub` (so a `Cargo.toml` tile running before the root tile
/// is never blocked on a file it cannot edit), while still enforcing `REQUIRED_DENY_LINTS` once
/// the root is no longer a stub or appears in `checked`.
pub(crate) fn refuse_missing_crate_lints(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    checked: &BTreeSet<InDeliverable>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Checks required crate-root `#![forbid(...)]` attributes on skeleton copies in a layer's folder
/// (falling back to live `src/` where a copy is absent) for `adopted = true` crates.
/// `#![deny(dead_code, unreachable_pub, unnameable_types)]` is deferred to `bodies` so `todo!()`
/// skeletons do not trip `dead_code`.
pub(crate) fn refuse_missing_crate_lints_in_tree(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

fn read_lint_root(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    rel: &InDeliverable,
    prefer_tree: bool,
    out: &mut Writing<'_, Accepting>,
) -> Result<(RepoPath, Option<ReadFile>), LayerError> {
    todo!()
}

fn refuse_missing_crate_lints_impl(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    target: LintTarget<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

fn as_str_set(list: &[Box<str>]) -> BTreeSet<&str> {
    todo!()
}

/// Validates required crate-root `forbid` (and, when `require_denies`, `deny`)
/// lints on one target (`src/lib.rs`, or `src/main.rs` paired with optional `src/app.rs` firewall).
fn check_crate_lint_target(
    report_path: &RepoPath,
    root_items: &CodeItems,
    app_items: Option<&CodeItems>,
    manifest_forbids: &BTreeSet<String>,
    manifest_denies: &BTreeSet<String>,
    require_denies: bool,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

fn downgrade_note(downgraded_deny: &[&str], downgraded_warn: &[&str]) -> String {
    todo!()
}

/// Collects every `.rs` source module path under `src/` for `krate` across both `krate.modules()`
/// and `files` (so sibling modules not in the current tile are always resolved accurately).
fn all_crate_src_modules(
    krate: &Crate,
    files: &dyn Files,
) -> Result<BTreeSet<InDeliverable>, LayerError> {
    todo!()
}

/// Builds a map from each module under `src/` to its declaring parent module.
fn module_parent_map(
    krate: &Crate,
    modules: &BTreeSet<InDeliverable>,
) -> BTreeMap<InDeliverable, InDeliverable> {
    todo!()
}

/// Whether an inherent `impl` in `impl_file` is permitted for a type declared in `decl_file`:
/// 1. same module (`impl_file == decl_file`),
/// 2. direct parent module (`parent(decl_file) == impl_file`), or
/// 3. direct child submodule (`parent(impl_file) == decl_file`).
fn is_allowed_impl_location(
    decl_file: &InDeliverable,
    impl_file: &InDeliverable,
    parents: &BTreeMap<InDeliverable, InDeliverable>,
) -> bool {
    todo!()
}

/// Extracts the target type name of an inherent `impl` item (`impl Foo`, `impl<'a, T> Foo<'a, T>`,
/// `impl super::Foo`), returning `None` for trait impls (`impl Trait for Type`).
fn inherent_impl_target(item: &fair_code::CodeItem) -> Option<&str> {
    todo!()
}

/// Refuses any non-test inherent `impl Type` block in `target_files` when `Type` (`struct`, `enum`,
/// or `union`) is declared in another module of the crate that is neither the same module, its
/// direct parent module, nor its direct child submodule. Trait impls and `#[cfg(test)]` blocks are
/// always allowed.
pub(crate) fn refuse_scattered_inherent_impls(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    target_files: &BTreeSet<InDeliverable>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Container type names considered keyed indexed maps for `via cost.table`.
const INDEXED_MAP_TYPES: &[&str] = &["BTreeMap", "HashMap", "IndexMap"];
/// Unindexed flat container type names rejected when a `via cost.table` struct has no keyed map.
const FLAT_COLLECTION_TYPES: &[&str] = &["BTreeSet", "HashSet", "Vec", "VecDeque"];

/// Collects design nodes in `over` that carry `via cost.table`, mapped to their cited names.
fn cost_table_nodes(over: &Over<'_>) -> BTreeMap<NodeKey, String> {
    todo!()
}

/// Collects design nodes in `over` that carry `via cost.budget`, mapped to `(cited_name, clause)`.
fn cost_budget_nodes(over: &Over<'_>) -> BTreeMap<NodeKey, (String, String)> {
    todo!()
}

/// Appends brief guidance for any `via cost.table` records and `via cost.budget` operations
/// carried by `files`, surfacing indexed container and sub-quadratic algorithm contracts directly
/// to `skeleton` and `bodies` workers.
pub(crate) fn push_cost_guidance(
    over: &Over<'_>,
    krate: &Crate,
    files: &[&InDeliverable],
    include_algorithm_hints: bool,
    body: &mut String,
) {
    todo!()
}

enum LocalTypeDef {
    Alias(CodeType),
    Struct(Box<[FieldShape]>),
}

/// Transparent wrapper types unwrapped when inspecting a `via cost.table` struct's field types.
const TRANSPARENT_WRAPPERS: &[&str] = &["Option", "Box", "Arc", "Rc", "RefCell", "Mutex", "RwLock"];

fn collect_type_defs_from(items: &CodeItems, defs: &mut BTreeMap<String, LocalTypeDef>) {
    todo!()
}

fn collect_crate_type_defs(
    over: &Over<'_>,
    krate: &Crate,
    current_file: &InDeliverable,
    current_items: &CodeItems,
    files: &dyn Files,
    prefer_tree: bool,
) -> BTreeMap<String, LocalTypeDef> {
    todo!()
}

fn type_mentions_usize(ty: &CodeType) -> bool {
    todo!()
}

fn is_index_scalar(ty: &CodeType) -> bool {
    todo!()
}

fn peel_wrapper_name(ty: &CodeType) -> Option<&str> {
    todo!()
}

fn is_multi_field_local_struct(
    ty: &CodeType,
    type_defs: &BTreeMap<String, LocalTypeDef>,
    visited: &mut BTreeSet<String>,
) -> bool {
    todo!()
}

struct CostTableScan<'a> {
    fair_map_fields: &'a BTreeSet<String>,
    type_defs: &'a BTreeMap<String, LocalTypeDef>,
    visited: BTreeSet<String>,
    has_table_index_map: bool,
    map_key_types: BTreeSet<String>,
    flat_containers: BTreeSet<&'static str>,
    unindexed_record_sets: Vec<(&'static str, Option<String>)>,
}

impl CostTableScan<'_> {
    fn visit(&mut self, ty: &CodeType, top_field_name: Option<&str>) {
        todo!()
    }

    fn visit_path(&mut self, path: &fair_code::TypePath, top_field_name: Option<&str>) {
        todo!()
    }
}

fn resolve_cost_table_structs(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    tables: &BTreeMap<NodeKey, String>,
    offered: &Offered<'_>,
) -> Result<BTreeMap<String, (NodeKey, String)>, LayerError> {
    todo!()
}

/// Refuses any non-test struct in `items` carrying a `via cost.table` design node when its fields
/// hold flat unindexed collection(s) (`BTreeSet`/`HashSet`/`Vec`/`VecDeque`/`Box<[T]>`) with zero
/// table-indexing maps (`BTreeMap`/`HashMap`/`IndexMap` other than pre-existing `.fair` metadata
/// maps, or maps whose value references `usize` indices), expanding same-crate aliases and wrapper
/// structs and honoring tie removals and `places` relocations in `offered.stated()`.
pub(crate) fn refuse_cost_table_unindexed(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    report_path: &RepoPath,
    items: &CodeItems,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}
