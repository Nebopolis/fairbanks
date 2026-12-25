//! The skeleton, a crate's second layer: a copy of each of the crate's
//! modules and its manifest with every function body a stub, the tree, kept
//! in the skeleton stage's own part, which the engine lets no other stage
//! write. A carry's worker writes a module's copy from the nodes placed in
//! it, an import stubs the code that is there, and each land stubs every
//! module the land wrote, so the tree follows the code.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{FilesAs as _, InDeliverable, NodeKey, PartKey, RepoEntry, RepoPath, Tier};
use fair_layer::{
    Accepting, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding, Direction, LandOver,
    Layer, LayerError, LayerFacts, Offered, OrderFacts, Over, PartRead, Reads, ResultWakes,
    RunsTasks, StepName, Steps, TaskOver, Token, Transform, Transforming, UnitKey, Units,
    Unrealized, Writing,
};
use fair_ties::{CodeRole, TieRole};

use fair_code::{
    CodeIdent, CodeItem, CodeItems, ItemKind, ItemShape, Manifest, ManifestText, ReadFile, StubText,
};

use crate::bodies::refuse_duplicate_carries;
use crate::krate::{
    CodeUnit, Crate, CrateOf, ReadFrom, dead_items_clause, read_module, refuse_kept_citations_in,
    refuse_unrealized,
};
use crate::stages::CodeLayer;
use crate::ties::Answers;

/// The units one tile of the skeleton holds: one per carried module, and the manifest.
const ROOM: usize = 400;

/// The nodes one skeleton carry task newly writes at most, an interim number: placed nodes no `carries` row names an item of the copy for.
const TASK_ROOM: usize = 40;

/// What a carry's brief adds, after [`WRITE`], where a carry wrote the crate before.
const COPIES_KEPT: &str = "- A carry wrote this crate before: change only the items that carry the nodes this change added or changed, and keep every other item, with its visibility and derives, as its copy declares it.\n";

/// What a carry's brief says of a module's copy.
const WRITE: &str = "\nRules for each skeleton copy:\n\
- Declare idiomatic Rust items carrying placed nodes and governing rules/machines. Treat `pub opaque` records as abstract state, not Rust layouts: choose the representation the operations need without mirroring model fields, duplicating keyed data, or copying whole collections where a view or delta serves. Stub non-`const` bodies with `todo!()` (never real logic or `std::iter::empty()`; use `std::iter::from_fn(|| todo!())` for `-> impl Iterator` and a typed `todo!()` wrapper for other `-> impl Trait`). Transcribe `const`/`static` values from `.fair`.\n\
- Write ONLY listed `.fair/layers/` copies (create missing files/dirs); never edit `src/` or other tiles. Declare exact listed `mod name;` lines. For sibling mismatches report `concrete edit needed` with repository paths in `node` and `targets`, signatures in `text`.\n\
- Infer visibility (`pub`, `pub(crate)`, private) from `Cargo.toml`, `clippy.toml`, `tests/`, and consumers (`.fair` `pub` is design visibility). Reuse workspace derives, macros, traits, and helpers; preserve typed errors (with `Display` where appropriate) and indexed maps for `via cost.table`/`map[...]`.\n\
- Keep struct fields private behind constructors and narrow `pub(crate) fn` seams (`pub(crate)` fields only for simple internal records/newtypes, and where the checklist says the design reads them from another module). One item may carry many nodes. Avoid standalone `pub` spec-mirror helpers, glob re-exports, or shadow enums.\n\
- Write zero prose comments (`//!`, `///`, `//`), clap help aside. Preserve `// fair-skeleton-stub` for the `comments` pass. Never cite design or layer paths. Use `check` (`compile`, `cargo_dep_<id>`).\n\
- Ties: `(item `Name`)` auto-ties; state `carries` (`src/...` + item) for others; fix misplaced `places`; drop gone items/rows.\n";

/// Extra instruction included only when the manifest copy is part of this task's writable files.
const WRITE_MANIFEST: &str =
    "Write the manifest's copy with the external crates the copies name.\n";

/// What a carry back's brief says of an edited copy.
const BACK: &str = "\nA person edited these copies. Carry what the edit says up to the design: if the edit adds, removes, or changes a public signature, type, constant value, or contract that `.fair` does not yet state, add or update the corresponding `.fair` declaration (`const`, `fn`, `record`, `enum`, or `rule`) and re-tie the edited item to it even if it previously sat under a broad parent tie. Remove a design node only where the edit clearly means the crate no longer has that behavior. Downstream verification suites (`verify/`) and documentation regenerate automatically from `.fair` once your design update lands.\n";

/// The skeleton layer of a crate: planned, a standard worker, after the module map; its units read the `places` and `carries` rows of the nodes they carry. A `carries` row names an item of a copy, so it is read against the copy. Its accept states the row of a node the copy's item answers for certain, and its worker states every other.
pub(crate) struct Skeleton {
    facts: LayerFacts,
}

impl Skeleton {
    /// The layer `skeleton`.
    pub(crate) fn new() -> Skeleton {
        todo!()
    }
}

/// The stub of each file the code holds, as an import writes it: one of the tree's copies, and its land's.
struct Extract;

/// The tree's copy of one of the crate's files.
enum Stubbed {
    /// The manifest as it is.
    Manifest(ManifestText),
    /// A module's text with every body a stub.
    Module(StubText),
}

impl Stubbed {
    /// Writes it at `path`.
    fn write(&self, out: &mut Writing<'_, impl Sized>, path: RepoPath) -> Result<(), LayerError> {
        todo!()
    }
}

/// The tree's copy of `unit`'s file, as `over` holds the crate's own; none where the crate has no such file or its manifest does not read.
fn stubbed(over: &Over<'_>, krate: &Crate, unit: &CodeUnit) -> Result<Option<Stubbed>, LayerError> {
    todo!()
}

impl Transform<Crate> for Extract {
    fn name(&self) -> StepName {
        todo!()
    }

    /// The tree's copy of each file of the task's units, stubbed from the code that is there.
    fn run(
        &self,
        task: &TaskOver<'_, Crate>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

static EXTRACT: Extract = Extract;

/// Ties each of `lacking`, the nodes placed in a module that no row names an item of its copy for, to the one item of the copy that answers it for certain, by [`Answers`], and keeps in `lacking` the nodes it could not tie.
fn tie_answered(
    over: &Over<'_>,
    krate: &Crate,
    (file, copy): (&InDeliverable, &ReadFile),
    lacking: &mut BTreeSet<NodeKey>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Fallback cross-module auto-tying for any remaining `lacking` nodes across all copies written in
/// the same skeleton task (for example an associated constant like `TiesEditing::HEADING_FOLLOW_RULE`
/// declared inside its owning type's module rather than the originally placed file). Migrates the
/// node's `places` row to the sibling module when uniquely matched.
fn tie_answered_across_siblings(
    over: &Over<'_>,
    krate: &Crate,
    orig_file: &InDeliverable,
    copies: &[(&InDeliverable, &ReadFile)],
    lacking: &mut BTreeSet<NodeKey>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Collects every non-test `pub` method symbol across all modules of `krate`.
fn collect_crate_pub_methods(
    over: &Over<'_>,
    krate: &Crate,
    all_modules: &BTreeSet<InDeliverable>,
    read_copies: &[(&InDeliverable, ReadFile)],
    offered: &Offered<'_>,
) -> BTreeSet<String> {
    todo!()
}

/// Refuses a skeleton carry when a placed `pub record` / `pub enum` / `pub type` in `to_check`
/// declares an inherent `pub op` (`PartKind::Op`) in `.fair` that has no matching `pub` method
/// across the crate's skeleton copies (and no explicit `carries` tie). Catches omitted public ops
/// immediately in `skeleton::accept` before downstream `cargo_dep_*` checks run.
fn refuse_missing_declared_pub_ops(
    over: &Over<'_>,
    krate: &Crate,
    to_check: &BTreeSet<InDeliverable>,
    all_modules: &BTreeSet<InDeliverable>,
    read_copies: &[(&InDeliverable, ReadFile)],
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

impl Layer for Skeleton {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        todo!()
    }

    /// A unit per module, which writes its copy in the tree, reads that the module map places each node there and waits on the placing of each node placed in it, waits on the placing of each node still unplaced in the crate so no tile is cut before the module map has placed them all, waits on the placing of the nodes in each module it declares, and stands as found where the crate holds the module; and the manifest's, which waits on the placing of each unplaced node too and stands as found only where the crate holds Rust source, since a manifest beside no code is no code to adopt. A node's content is no input of a copy, which the land stubs again from the code that carries it.
    fn units(&self, _: &Over<'_>, krate: &Crate, units: &mut Units) {
        todo!()
    }

    /// A worker's judgement in a carry and a carry back, and the stubs of the code in an import.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        todo!()
    }

    /// Each copy to write, with the nodes placed in its module.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        todo!()
    }

    /// Refuses a carry that omits a stale module's skeleton copy, declares a `mod` that names no module of the crate, or lacks the `mod` of a module whose parent the module is, by [`Crate::mod_lines_refused`]: the module map decides the files, and the skeleton declares them before any body is written. Ties each node placed in a module that no row names an item of its copy for to the one item there that answers it for certain, by [`tie_answered`], and refuses a copy that still lacks an item for a node placed in its module, or keeps an item only rows of a node no code carries name, by [`Crate::unrealized`], and a `carries` row of a node another package carries.
    #[expect(
        clippy::too_many_lines,
        reason = "validates skeleton copies, auto-ties across siblings, and migrates places rows"
    )]
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// What the copy of `unit`'s module lacks against the design, by [`Crate::unrealized`]: a unit that writes no module lacks nothing. Where the tree holds no copy yet, the code the unit finds answers for it, since an import stubs the copy from that code.
    fn unrealized(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        todo!()
    }

    /// The copy of each module and manifest the land wrote, stubbed, and the copy of each it removed gone; each re-stubbed copy and each skeleton unit carried in the change counts carried against the landed ties.
    fn at_land(
        &self,
        land: &LandOver<'_, Crate>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Crate>> {
        todo!()
    }

    fn audits(&self) -> Option<&dyn Audits<Crate>> {
        todo!()
    }
}

/// Architectural review checklist for the 1-pass `skeleton` critic before multi-tile `bodies` runs.
const SKELETON_AUDIT_CHECKLIST: &str = "\nArchitectural skeleton audit checklist (review types, representations, seams, and derives before multi-tile `bodies` fans out):\n\
1. Encapsulation and narrow `pub(crate) fn` seams: flag `pub(crate)` fields that only their own module needs and that should stay private behind constructors and narrow `pub(crate) fn` accessors/methods. Keep `pub(crate)` fields only on simple internal records or newtypes, and on fields the design reads from another module, which the skeleton accept requires.\n\
2. Idiomatic Rust representations: flag struct layouts that mirror abstract model fields instead of serving the operations, duplicate keyed data across parallel maps, copy whole collections where a borrowed view or delta suffices, or keep unused spec-only modeling structs/enums.\n\
3. Existing workspace derives and standard traits: flag types that hand-roll formatting, parsing, enum predicates, or errors where derives, macros, or traits from the crate's existing dependencies apply (do not require adding new `Cargo.toml` dependencies). Flag public error or value types missing expected standard traits (`Display`, `PartialEq`, `Eq`, `Debug`, `Clone`) or downstream borrowed signatures.\n\
4. Public surface and indexing readiness: flag standalone `pub` spec-mirror helpers, redundant wrapper types, and `via cost.table` structs missing secondary index fields needed by keyed lookups.\n";

/// Whether `file`'s live `src/` copy in `krate` is absent or a skeleton stub.
fn is_stub_or_missing_src(over: &Over<'_>, krate: &Crate, file: &InDeliverable) -> bool {
    todo!()
}

impl Audits<Crate> for Skeleton {
    fn audits(&self, over: &Over<'_>, krate: &Crate) -> bool {
        todo!()
    }

    fn policy(&self) -> AuditPolicy {
        todo!()
    }

    fn consolidator_path(&self, over: &Over<'_>, krate: &Crate, path: &RepoPath) -> bool {
        todo!()
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn consolidator_brief(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

impl RunsTasks<Crate> for Skeleton {
    /// Emits `Token::Skeleton` (so test-first `deliver.verify` runs right after the compiling
    /// skeleton) and `Token::Part` (so downstream crates wait while this crate's skeleton is still
    /// running), and waits on upstream dependency crates via `Crate::upstream_needs` so `cargo
    /// check` never loads a downstream manifest before its dependencies have targets.
    fn order(
        &self,
        over: &Over<'_>,
        _: &Crate,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

/// Validated `places` relocations stated by a `skeleton` carry result.
#[derive(Default)]
struct SkeletonPlaces {
    /// Target module files that received at least one newly added valid `places` row.
    added_files: BTreeSet<InDeliverable>,
    /// Non-root unfound modules whose placed nodes were all relocated away and whose skeleton copy
    /// was omitted, so their parent module may omit their `mod` declaration.
    emptied_files: BTreeSet<InDeliverable>,
    /// Newly added module files grouped by their declaring parent module.
    added_children: BTreeMap<InDeliverable, BTreeMap<CodeIdent, InDeliverable>>,
}

/// Collects valid added and removed `places` rows stated by a `skeleton` submission, refusing
/// rows with invalid targets, non-placed nodes, or non-Rust/other-crate files.
fn collect_stated_places(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> (
    BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
) {
    todo!()
}

/// Validates every `places` row stated in a `skeleton` carry submission:
/// - Added `places` rows must name a placed node of this crate, a Rust source file of this crate,
///   and a non-orphaned module path.
/// - Removed `places` rows must leave at least one active `places` row for that node in this
///   crate (preventing `skeleton` from silently dropping a placed node to unplaced).
fn validate_skeleton_places(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<SkeletonPlaces, LayerError> {
    todo!()
}

/// Returns every Rust source file in this crate that still holds at least one non-removed
/// `places`, `carries`, or `tests` tie row after applying `offered.stated()`.
fn surviving_tied_files(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    refused_removed: &BTreeSet<(NodeKey, InDeliverable)>,
) -> Result<BTreeSet<InDeliverable>, LayerError> {
    todo!()
}

/// Computes target files, newly added child modules, and emptied non-root modules from validated
/// `places` additions and removals. Excludes any module that still holds a surviving tie row
/// (`places`/`carries`/`tests`) or any surviving child module (pruned to a fixed point).
fn summarize_skeleton_places(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    added: &BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    removed: &BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    refused_removed: &BTreeSet<(NodeKey, InDeliverable)>,
) -> Result<SkeletonPlaces, LayerError> {
    todo!()
}

fn accept_sibling_copies(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    checked_files: &BTreeSet<InDeliverable>,
    multi_module: bool,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
    accepted_copies: &mut Vec<(RepoPath, RepoPath, String)>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Resolves the crate's Rust edition from its skeleton or package `Cargo.toml`, walking up to
/// any enclosing workspace `Cargo.toml`, falling back to `params` (`edition=...`) and then `"2024"`.
fn crate_rust_edition(
    krate: &Crate,
    files: &dyn fair_base::Files,
) -> Result<&'static str, LayerError> {
    todo!()
}

/// Appends guidance for non-`pub` `.fair` `interface` declarations held by this crate so skeleton
/// workers expose `pub(crate)` traits and dependency-injection constructors/seams for fake
/// injection in `adapters` tests without editing production AST.
fn push_internal_interface_guidance(over: &Over<'_>, body: &mut String) {
    todo!()
}

/// Refuses any `trait` in `items` carrying a non-`pub` `.fair` `interface` when it is declared
/// module-private (not `pub`, `pub(crate)`, or `pub(super)`), which blocks sibling modules and
/// `adapters` tests from injecting fakes.
fn refuse_private_internal_interface_in_skeleton(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    stated: &[fair_layer::StatedRow],
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// A node an item of a file carries, by [`carriers_in`].
struct Carrier {
    node: NodeKey,
    /// The item's name.
    item: String,
    /// The kinds the item may be.
    kinds: &'static [ItemKind],
}

/// The nodes an item of `file` carries, by the crate's rows of `over` with `stated` applied: a node a `carries` row ties to the item in `file`, or one whose name the item has by [`crate::parts::named`] where a row places the node in `file` or no row places it anywhere.
///
/// # Errors
/// The rows do not read.
fn carriers_in(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    stated: &[fair_layer::StatedRow],
) -> Result<Vec<Carrier>, LayerError> {
    todo!()
}

/// Refuses each item of `file`'s copy whose visibility does not reach a module the design reads its node from, and each field of a struct the design reads from a module that neither the field of its name nor a method of its name on the struct, in any module of the crate, reaches, by [`Crate::read_from`] and [`Crate::reaches`]; where the struct has no field of that name, its representation is its own, so each of its fields must reach. An item carries the nodes [`carriers_in`] gives.
fn refuse_unseen_reads(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Validates module declarations, surface boundaries, unreachable `pub`, cross-tile struct
/// constructibility/inspectability, and internal interface visibility for one skeleton copy.
#[expect(
    clippy::too_many_arguments,
    reason = "shares precomputed crate-wide places and sibling signature refs across modules"
)]
fn check_skeleton_copy_items(
    task: &TaskOver<'_, Crate>,
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    places: &SkeletonPlaces,
    multi_module: bool,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Checks required crate-root lints in the skeleton tree whenever an adopted crate's skeleton
/// task touches a crate root (`src/lib.rs`, `src/main.rs`, `src/app.rs`) or `Cargo.toml`.
fn check_skeleton_crate_lints(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    checked_files: &BTreeSet<InDeliverable>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Formats accepted skeleton copies canonically via `rustfmt` (with the crate's exact Rust edition,
/// falling back gracefully if `rustfmt` fails or is unavailable) and seeds missing/stub `src/` files.
fn format_and_seed_copies(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn fair_base::Files,
    accepted_copies: Vec<(RepoPath, RepoPath, String)>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// The module `file` as the skeleton has it among `files`: its copy in the skeleton's tree, else its code.
fn module_copy(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    files: &dyn fair_base::Files,
) -> Option<ReadFile> {
    todo!()
}

/// Collects type identifier names referenced in non-test item signatures of each skeleton module
/// using `fair-code`'s parsed `ItemShape` AST.
fn collect_skeleton_type_refs(
    over: &Over<'_>,
    krate: &Crate,
    modules: &BTreeSet<InDeliverable>,
    files: &dyn fair_base::Files,
) -> BTreeMap<InDeliverable, BTreeSet<String>> {
    todo!()
}

/// Extracts every referenced type name from an `ItemShape` signature.
fn collect_shape_type_names(shape: &ItemShape, out: &mut BTreeSet<String>) {
    todo!()
}

/// Returns the names of every `pub` / `pub(crate)` / `pub(super)` struct in `items` that has
/// private fields, does not derive `Default`, and has no visible-outside-module function or method
/// in the same module returning it (or a local enum wrapping it).
fn unconstructible_struct_names(items: &CodeItems) -> Vec<String> {
    todo!()
}

/// Returns `(struct_name, referencing_siblings)` for any `pub` / `pub(crate)` / `pub(super)` struct
/// in `items` that has exclusively private fields (zero visible fields), is referenced in a sibling
/// module's stub signatures, and has zero visible-outside-module accessors/methods/trait-impls in
/// its defining module.
fn uninspectable_sibling_structs(
    file: &InDeliverable,
    items: &CodeItems,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
) -> Vec<(String, Vec<String>)> {
    todo!()
}

/// Refuses any `pub` / `pub(crate)` / `pub(super)` struct in a multi-module skeleton copy that:
/// 1. Has private fields, does not derive `Default`, and has no visible constructor returning it
///    (or a local enum wrapping it).
/// 2. Has all-private fields, is referenced in a sibling module's stub signatures, and exposes zero
///    visible accessors/inspectors to sibling modules.
fn refuse_unconstructible_struct_in_skeleton(
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

/// Whether `item` (a function or method) is visible outside its module: either it carries `pub` /
/// `pub(crate)` / `pub(super)` / `pub(in ...)`, or it is a trait-impl method (`<Type as Trait>::...`).
fn fn_is_visible_outside_module(item: &CodeItem) -> bool {
    todo!()
}

/// Whether a method symbol belongs to an inherent or trait `impl` for `struct_name`,
/// including concrete generic impls such as `Wrapper<String>::get` or
/// `<Wrapper<String> as Display>::fmt`.
fn symbol_belongs_to_struct(sym: &str, struct_name: &str) -> bool {
    todo!()
}

/// Whether `items` declares at least one visible-outside-module accessor or inspector for `struct_name`:
/// - a visible inherent method on `struct_name` taking a receiver (`self`, `&self`, `&mut self`),
/// - a trait-impl method on `struct_name` taking a receiver or implementing `From<struct_name>`, or
/// - a visible free function taking `struct_name` as a parameter.
fn has_visible_inspector(items: &CodeItems, struct_name: &str) -> bool {
    todo!()
}

/// Returns `(field_tokens, closing_delimiter)` for a braced or tuple struct, ignoring parentheses
/// inside `<...>` generic bounds or after a `where` clause (such as `where F: Fn(usize) -> bool`).
fn struct_field_body<'a>(toks: &'a [&'a str]) -> Option<(&'a [&'a str], &'static str)> {
    todo!()
}

/// Whether a struct has at least one field and every field is module-private (`!pub` or `pub(self)`).
fn struct_all_fields_private(toks: &[&str]) -> bool {
    todo!()
}

fn field_list_all_private(body: &[&str], close: &str) -> bool {
    todo!()
}

/// Skips leading outer attributes (`#[...]`) and returns the slice starting at the item header.
fn skip_outer_attrs<'a>(toks: &'a [&'a str]) -> &'a [&'a str] {
    todo!()
}

fn struct_is_visible_outside_module(toks: &[&str]) -> bool {
    todo!()
}

fn struct_derives_default(toks: &[&str]) -> bool {
    todo!()
}

fn struct_has_private_field(toks: &[&str]) -> bool {
    todo!()
}

fn field_list_has_private(body: &[&str], close: &str) -> bool {
    todo!()
}

fn fn_returns_target(item: &CodeItem, struct_name: &str, wrapping_enums: &BTreeSet<&str>) -> bool {
    todo!()
}

fn code_type_constructs_target(
    ty: &fair_code::CodeType,
    struct_name: &str,
    wrapping_enums: &BTreeSet<&str>,
    belongs_to_struct: bool,
) -> bool {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_visibility_default_and_private_field_checks_work() {
        todo!()
    }

    #[test]
    fn where_clause_fn_bound_is_not_misparsed_as_private_tuple_struct() {
        todo!()
    }

    #[test]
    fn symbol_belongs_to_struct_matches_plain_and_concrete_generic_impls() {
        todo!()
    }

    fn parse_rust_items(files: &[(&str, &str)], target: &str) -> CodeItems {
        todo!()
    }

    #[test]
    fn concrete_generic_impl_satisfies_constructor_and_inspector_checks() {
        todo!()
    }

    #[test]
    fn write_prompt_stays_under_250_words() {
        todo!()
    }

    #[test]
    fn empty_iterator_stub_is_detected_while_from_fn_todo_is_accepted() {
        todo!()
    }

    #[test]
    fn pub_constructor_returning_named_type_and_wrapping_enum_satisfy_constructibility() {
        todo!()
    }

    #[test]
    fn skeleton_takes_findings_and_documents_sibling_seam_reporting() {
        todo!()
    }
}
