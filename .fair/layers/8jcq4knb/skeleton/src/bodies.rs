//! The bodies, a crate's third layer: the crate's code, each module
//! written from its copy in the skeleton's tree and the nodes placed in it,
//! with the rows that tie its items to them. It runs the crate's checks
//! before it accepts a result, takes the holds that name no layer, and
//! judges the `carries`, `tests` and `none` rows a person edits.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    FileOf, FilesAs as _, FindingKind, InDeliverable, NodeKey, PartKey, RepoEntry, RepoPath,
    RowKey, Tier, Word as _,
};
use fair_code::{
    CodeIdent, CodeItem, CodeItems, Fingerprint, ItemKey, ItemShape, Manifest, ReadFile, Symbol,
};
use fair_layer::{
    Accepting, AtLanding, Audits, BriefText, ChangedFiles, CriticFinding, Direction, Findings,
    HandEdit, Index, LandOver, Layer, LayerError, LayerFacts, Noted, Offered, OrderFacts, Over,
    PartRead, Reads, ReadsEdits, Referrers, ResultWakes, RowAt, RunsTasks, ShapeMoved, Steps,
    TaskOver, TaskWhy, Token, UnitKey, Units, Unrealized, Writing,
};
use fair_rust_tests::named_outside;
use fair_ties::{CodeRole, Tie, TieRole};

use crate::kinds::{Referable, RequiresTie, SkeletonClass, SkeletonDeclared};
use crate::krate::{
    CodeUnit, Crate, CrateOf, dead_items_clause, read_module, refuse_kept_citations_in,
    refuse_unrealized, unshown,
};
use crate::manifest::{forbidden, imported_crates};
use crate::module_map::UNREALIZED;
use crate::scope::ChangeScope;
use crate::stages::CodeLayer;
use crate::target::CodeFinding;

/// The units one tile of the bodies holds: one per carried module, and the manifest.
const ROOM: usize = 8;

/// The nodes one bodies carry task newly writes at most, an interim number: placed nodes no `carries` row names an item of the code for, and nodes whose code no land showed carries them as they now read.
const TASK_ROOM: usize = 15;

/// What a carry's brief says of the code.
const WRITE: &str = "\nRules for implementing bodies:\n\
- Replace every `todo!()` stub from each skeleton copy, update changed items, and add needed private helpers, types, and imports. Keep unrelated bodies and tests intact.\n\
- Write clean Pass 1 Rust: honor `.fair` semantics at runtime boundaries (bounds, errors, ordering, edge cases), avoid super-linear loops, repeated loop work, and unnecessary copies, reuse upstream derives/helpers, and encapsulate fields behind narrow seams. Never leave stubs: if blocked, report a finding and call `ask`.\n\
- Avoid standalone `pub` spec-mirror helpers, glob re-exports, or shadow state-machine enums (carry `machine` specs with real state). Preserve crate-root `#![forbid(...)]`/`#![deny(...)]`, `clippy.toml` boundaries, and typed error payloads.\n\
- Write zero `///` or `//!` doc comments except clap's `///` help (`comments` pass writes docs). Add terse inline `//` notes only on surprising code invariants or traps. Never cite design or layer paths.\n\
- Run no timing/load tests or `[patch]`/`[replace]`/proc-macro manifest edits. Shell is disabled (host formats `.rs`): run the `check` tool (`compile`, targeted `test`, `verify`, declared checks) before `submit`.\n";

/// What a carry's brief says of the code's surface, after [`WRITE`], where its files are written fresh.
const WRITE_FRESH: &str = "- Design, consumers, and checks override incomplete stubs: adjust fields, constructors, trait impls, signatures, and visibility (`pub`, `pub(crate)`, private). In `.fair`, `pub` is design visibility, not a Rust export.\n";

/// What a carry's brief says of the code's surface, after [`WRITE`], where a carry wrote its files before.
const WRITE_KEPT: &str = "- A carry wrote this code before: change only the code that carries the nodes this change added or changed. Leave every other item's signature, visibility, derives, behaviour and tests as they are, whatever else you would improve; the host refuses a result that changes them.\n";

/// What a carry's brief says of the rows, after [`WRITE`], for a crate no `deliver.verify` covers.
const WRITE_TIES: &str = "- Ties: state `carries` rows with crate-relative paths and qualified names (`Type::method`, `<Type as Trait>::method`) for specific `.fair` nodes (including child `rule`/`op`/`transition`/`effect`/`case` keys), plus `tests` rows for rule tests. Omit `reason` on `carries`. Tie every placed node, never `none`.\n";

/// What a carry's brief says of the files the task may write.
fn grant() -> String {
    todo!()
}

/// Extra tie requirement shown when the crate is `adopted = true`.
const WRITE_ADOPTED: &str = "This crate is adopted: every non-test type, trait, constant, static, standalone function, and inherent or trait method in `src/` must have at least one explicit `carries` tie in your submitted rows so `check design` reports zero `code.dangling` errors (tie each method to the specific `.fair` nodes, including child `rule`, `op`, `transition`, `effect`, and `case` keys, that govern its behavior).\n";

/// What a carry back's brief says of an edit of the code.
const BACK: &str = "\nA person hand-edited this code. Carry what the edit says upward into the `.fair` design:\n\
- If the edit changes or fixes a public signature, constant value, error condition, or observable behavior that `.fair` does not yet state, add the missing `.fair` declaration (`const`, `fn`, or `rule`) and re-tie the edited item to it, even if the item previously sat under a broad parent tie.\n\
- If the edit changes behavior already stated by a tied `.fair` node, update that node to match.\n\
- Remove a design node only where the edit clearly means the crate no longer provides that behavior.\n\
- Leave `.fair` unchanged only for strictly internal refactors that do not alter any public signature, constant value, error case, or observable behavior. If a changed public item genuinely cannot be modeled in `.fair`, submit a finding explaining why instead of silently returning no design edits.\n\
- Downstream verification suites (`verify/`) and documentation regenerate automatically from `.fair` once your design update lands. State any tie rows the edit adds or changes with your result (every non-test item and every `#[test]` in an adopted crate must be tied, and omit `reason` on `carries` rows).\n";

/// What a finish's brief says of an edit of the code.
const FINISH: &str = "\nA person edited this code. Bring the edit to the design's standard within the files you may write, and state with your result each place the finished code departs from the design.\n";

/// Holistic engineering review standard used as post-carry oversight against the same principles
/// given to Pass 1 workers.
const AUDIT_STANDARD: &str = "\nHolistic Review Standard (oversight against the Pass 1 engineering bar):\n\
- Spec-to-Rust fidelity: verify behavior matches the `.fair` specification, including places where Rust runtime semantics (numeric bounds, error classification, ordering, boundary inputs, invariants) can diverge from mathematical `.fair` specs.\n\
- Algorithmic and resource soundness: check for avoidable super-linear paths, redundant work inside loops, and unnecessary full-structure copies where indexed lookups, streaming, or borrowed views fit.\n\
- Encapsulation and workspace reuse: check that internal state stays encapsulated behind narrow seams, modules stay cohesive with zero dead helpers or `#[allow]` attributes, and the crate reuses listed upstream workspace derives, macros, traits, and helpers instead of reimplementing them.\n\
- Verification honesty: verify tests exercise real public behavior and edge cases rather than tautologies, trivial derives, or broken expectations.\n";

/// The bodies layer of a crate: planned, a standard worker, after the skeleton; it runs the crate's checks, takes findings that ask for an edit of its outputs, and judges and states the rows that tie code to nodes.
pub(crate) struct BodiesLayer {
    facts: LayerFacts,
}

impl BodiesLayer {
    /// The layer `bodies`.
    pub(crate) fn new() -> BodiesLayer {
        todo!()
    }
}

/// The source item of each symbol `file` holds that other code may name, with its fingerprint.
fn referable(file: Option<&ReadFile>) -> BTreeMap<Symbol, Fingerprint> {
    todo!()
}

/// Strips leading module path segments (`ident::`) inside a Rust type or trait path while leaving
/// generic delimiters, lifetimes, and references intact.
fn strip_path_qualifiers(input: &str) -> String {
    todo!()
}

/// Normalizes a Rust `Symbol` for skeleton-to-code comparison so trait impls written with imported
/// vs qualified trait or receiver paths (for example `<T as fair_form::Print>::print` vs
/// `<T as Print>::print`) match regardless of `use` imports.
fn canonical_symbol_key(symbol: &Symbol) -> String {
    todo!()
}

/// Extracts `(type_name, trait_name)` from a canonicalized trait-impl symbol such as
/// `<Link as Display>::fmt` or `<Tie<'a> as From<CodeRole>>::from`.
fn trait_impl_pair(canonical_key: &str) -> Option<(String, String)> {
    todo!()
}

/// Collects `(type_name, trait_name)` pairs satisfied by `#[derive(...)]` attributes on non-test
/// items in `code`, so replacing a skeleton stub `impl Display`/`impl Serialize` with
/// `#[derive(SavedWord)]` or `#[derive(Serialize)]` is accepted as carrying the skeleton item.
fn derived_trait_impls(code: Option<&CodeItems>) -> BTreeSet<(String, String)> {
    todo!()
}

/// Maps one derive macro name on `type_name` to the trait names its expansion implements.
fn record_derived_traits(type_name: &str, derive_name: &str, out: &mut BTreeSet<(String, String)>) {
    todo!()
}

/// Each non-test public item of a skeleton-declared kind in `skeleton` whose symbol and compatible
/// kind class `code` lacks (filtering out `#[test]` items, private declarations, and impl blocks
/// whose receiver type is private in `skeleton`).
fn missing_from_code<'a>(
    skeleton: &'a CodeItems,
    code: Option<&CodeItems>,
) -> Vec<(Symbol, SkeletonClass)> {
    todo!()
}

impl Layer for BodiesLayer {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Crate>> {
        todo!()
    }

    fn audits(&self) -> Option<&dyn Audits<Crate>> {
        todo!()
    }

    /// A unit per module, structured into a coupling-aware hierarchical tree mirroring the crate's
    /// Rust module directory layout (with crate roots strictly last), each writing its file,
    /// reading the nodes a row ties to it and the rules, machines, and private `fn` helpers
    /// governing it (with the nodes nested under each): by content those no item there carries
    /// ([`Crate::unitemed_at`]), and by their stamps the rest, whose change [`unshown`] answers;
    /// waiting on its copy in the tree and standing as found where the crate holds it; and the
    /// manifest's, found only where the crate holds Rust source.
    fn units(&self, over: &Over<'_>, krate: &Crate, units: &mut Units) {
        todo!()
    }

    /// A worker's judgement in a carry, a carry back and a finish; an import writes no code.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        todo!()
    }

    /// Each file to write, with its copy in the tree and the nodes placed in it, and the nodes the task's change added or changed.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        todo!()
    }

    /// Refuses a module file that does not decode as UTF-8, a carry whose module lacks an item declared in its skeleton copy, a stale module that lacks an item a row of it names for each node placed in it or keeps an item only rows of a node no code carries name, by [`Crate::unrealized`], a carry that leaves a changed node with no row, by [`refuse_untied`], a `none` row of a placed node, and a manifest the result writes that makes the library a procedural macro, or patches or replaces crates.
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// Each changed node a carry's result leaves lagging as it would land, by [`unshown_owed`].
    fn owes(
        &self,
        task: &TaskOver<'_, Crate>,
    ) -> Result<Vec<fair_base::CitedText<fair_lang::FindingCites>>, LayerError> {
        todo!()
    }

    /// What the code of `unit`'s module lacks against the design, by [`Crate::unrealized`], with the nodes its items carry that changed since a land last showed they do ([`unshown`]): a unit that writes no module lacks nothing.
    fn unrealized(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        todo!()
    }

    /// `code.submodule` where a crate the layers write lies in a git submodule, `code.skeleton` where a module's skeleton copy declares an item its code lacks, `code.manifest` where the crate's folder holds files and no manifest or its manifest does not read, and `code.dependency` for each dependency taken from a registry the manifest names whose crate the crate's folders do not import.
    fn check(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// Counts every tasked unit and every unit written by the land as carried against the landed ties, so ties stated by another task in the same change do not leave `bodies` stale after land.
    fn at_land(
        &self,
        land: &LandOver<'_, Crate>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// An `unrealized` row of each untied top-level rule that reaches no placed module of the crate yet.
    fn noted(&self, over: &Over<'_>, krate: &Crate) -> Result<Vec<Noted>, LayerError> {
        todo!()
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<Crate>> {
        todo!()
    }
}

/// Appends forward-carry tie, testing, adoption, crate-root, and grant rules to a `bodies` brief.
fn push_carry_closing(task: &TaskOver<'_, Crate>, body: &mut String) {
    todo!()
}

/// Appends model-layer guidance to a `bodies` brief.
fn push_brief_notes(task: &TaskOver<'_, Crate>, body: &mut String) {
    todo!()
}

/// Flags `carries` ties in this package that point at an unheld design node already carried by
/// another `deliver.code` package, so `use` enforces single-owner binding reuse across layers.
fn check_duplicate_carries(
    over: &Over<'_>,
    krate: &Crate,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

/// A `carries` tie of this deliverable on a node it does not hold, which another `deliver.code` package already carries, but for a method of a trait impl on the trait's op.
struct DuplicateCarry {
    node: NodeKey,
    file: InDeliverable,
    other: RepoPath,
}

impl DuplicateCarry {
    /// The judgement of `tie`: this when it is a `carries` tie of a file of this deliverable on a node it does not hold, and another package's `carries` row already ties the node.
    fn of(over: &Over<'_>, tie: &Tie) -> Result<Option<DuplicateCarry>, LayerError> {
        todo!()
    }

    /// What the finding and the refusal both say of it, after `lead`.
    fn words<R>(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        lead: fair_base::CitedText<R>,
    ) -> fair_base::CitedText<R>
    where
        R: fair_base::Citation,
        fair_base::Cited: Into<R>,
    {
        todo!()
    }
}

/// Refuses each `carries` row the worker added that [`DuplicateCarry`] judges, naming the row.
pub(crate) fn refuse_duplicate_carries(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Each node a carry's result, as it would land, leaves lagging in [`unshown`]
/// with its carrying code as it was: it needs a change to a stamped `carries`
/// item or an `unchanged` report for a person to decide. The result's rows tie
/// the nodes it adds, so a node under the one that changed folds them no more.
///
/// # Errors
/// A file a row names does not read.
fn unshown_owed(
    task: &TaskOver<'_, Crate>,
) -> Result<Vec<fair_base::CitedText<fair_lang::FindingCites>>, LayerError> {
    todo!()
}

/// Refuses a carry whose stale module reads a changed node with no tied item
/// unless the result states the row that carries or tests it.
fn refuse_untied(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

/// Whether this task woke solely from a downstream ripple (upstream shape move, finding/check
/// wake, or following an upstream task) with no `.fair` design changes of its own, so `accept`
/// should not force it to clean up pre-existing unrealized or gone-node tie debt in unrelated
/// crates.
fn is_ripple_only(facts: &fair_layer::TaskFacts<'_>) -> bool {
    todo!()
}

/// Checks one stale or changed module file during a `Direction::Carry` accept.
fn accept_carry_module(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    file: &InDeliverable,
    is_stale: bool,
    unowned_root_exports: &BTreeSet<String>,
    unreadable: &mut BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Checks adopted-crate invariants during a `Direction::Back` accept: dangling ties, production
/// hygiene, crate-root lint attributes (including `Cargo.toml` edits), and scattered inherent impls.
fn accept_back_adopted(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Checks `via cost.table` structural indexing on changed `src/*.rs` files for non-adopted crates
/// during `Direction::Back` (matching `Carry`, `skeleton`, and adopted `Back`).
fn accept_back_cost_tables(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Checks stale and changed module files during a `Direction::Carry` accept against their skeleton copies, unrealized design nodes, production-code hygiene, and adopted dangling declarations.
fn accept_carry_modules(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    unreadable: &mut BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Emits `code.skeleton` findings for skeleton-declared items absent from their module and every
/// sibling module of the same crate.
fn check_skeleton_items(
    over: &Over<'_>,
    krate: &Crate,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

/// Refuses symbols declared in a module's skeleton copy that are absent from `code_items`, unless another module of the same crate now declares them.
fn refuse_missing_from_skeleton(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    file: &InDeliverable,
    skeleton_items: &CodeItems,
    code_items: Option<&CodeItems>,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

/// Lists each stale file of a `bodies` task, with its copy, carried and governing nodes, declared submodules, and any dead items.
fn push_stale_files(
    over: &Over<'_>,
    krate: &Crate,
    stale: &[UnitKey],
    include_dead_items: bool,
    body: &mut String,
) -> Result<(), LayerError> {
    todo!()
}

/// Opening header of a `bodies` brief, distinguishing carry-back from forward carry.
fn brief_header(direction: Direction, krate: &Crate) -> String {
    todo!()
}

/// Public `Referable` items in `file` with their fingerprints (non-test).
fn public_referable(file: Option<&ReadFile>) -> BTreeMap<Symbol, Fingerprint> {
    todo!()
}

/// Refuses a `Direction::Back` submission that changes no `.fair` file and reports no finding when
/// the triggering hand edit added, removed, or modified any public `Referable` item (including
/// `pub const` / `pub static` values).
fn refuse_back_noop_public_edit(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Formats one edited symbol's direct `.fair` ties, referenced callee ties, and intra-crate callers.
fn format_back_symbol_context(
    over: &Over<'_>,
    path: &RepoPath,
    sym: &Symbol,
    now_items: Option<&CodeItems>,
    all_syms_in_file: &[Symbol],
    index: Option<&fair_code::CodeIndex>,
) -> Result<String, LayerError> {
    todo!()
}

/// Appends symbol-level call and tie context for hand-edited files in a `Direction::Back` brief:
/// modified symbols, direct `.fair` ties, `.fair` ties of symbols they reference/call, and
/// intra-crate callers referencing them.
fn push_back_edit_context(task: &TaskOver<'_, Crate>, out: &mut String) -> Result<(), LayerError> {
    todo!()
}

/// Lists child `NodeKey`s (`rule`, `op`, `transition`, `effect`, `case`) nested under the top-level
/// nodes carried or governing this task's stale modules so workers can tie methods directly to the
/// specific child nodes they implement instead of lumping methods onto a parent struct.
fn push_child_node_keys(task: &TaskOver<'_, Crate>, out: &mut String) {
    todo!()
}

/// Refuses any production-code hygiene violation (`#[allow(...)]`, `#![allow(...)]`, `pub use ...::*;`, `unsafe`, unguarded panics, or silent error drops) recorded on `items`.
fn refuse_hygiene(code_path: &RepoPath, items: &CodeItems, out: &mut Writing<'_, Accepting>) {
    todo!()
}

/// Refuses a crate-root edit (`src/lib.rs` or `src/main.rs`) that removes or weakens an existing
/// `#![forbid(...)]` or `#![deny(...)]` inner lint attribute.
fn refuse_dropped_crate_lints(
    over: &Over<'_>,
    code_path: &RepoPath,
    items: &CodeItems,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Extracts identifier names re-exported by `pub use` statements in `items` (skipping module path
/// prefixes followed by `::` and Rust keywords).
fn pub_use_targets(items: &CodeItems) -> BTreeSet<String> {
    todo!()
}

/// Returns symbol names still re-exported via `pub use` in any crate root (`src/lib.rs` or
/// `src/main.rs`) that is NOT in `owned_files`. Narrowing those items in a child submodule before
/// the crate root runs would trigger Rust `E0365` in unowned root code.
fn unowned_root_reexports(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn fair_base::Files,
    owned_files: &BTreeSet<InDeliverable>,
) -> BTreeSet<String> {
    todo!()
}

/// Refuses `pub` top-level items declared inside a private submodule (`mod foo;` in `src/lib.rs`)
/// that are not re-exported by `pub use` from `src/lib.rs`. Skeleton compile checks run with
/// `--cap-lints=allow` (to tolerate `todo!()`/`dead_code`), which would otherwise let
/// `unreachable_pub` errors bake into the skeleton and block downstream test-first `adapters`.
pub(crate) fn refuse_unreachable_pub_in_skeleton(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    files: &dyn fair_base::Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Refuses `pub use` re-exports on a crate root whose carried `.fair` nodes are all non-`pub`.
fn refuse_root_reexport_leaks(
    over: &Over<'_>,
    code_path: &RepoPath,
    items: &CodeItems,
    stated: &[fair_layer::StatedRow],
    judged: &dyn Fn(&BTreeSet<NodeKey>) -> bool,
    gone: &BTreeSet<RowKey>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Refuses public surface and opacity leaks on crates that declare a `.fair` `pub` boundary:
/// top-level `pub` items tied only to non-`pub` `.fair` nodes (deferred on a child submodule while
/// an unowned crate root still re-exports the symbol via `pub use`), crate-root `pub use`
/// re-exports of non-`pub` nodes, and `pub opaque` records exported as open enums or with non-`pub`
/// fields exposed publicly. Where the task's [`ChangeScope`] bounds it, only items whose code the
/// change may write, or whose face the result changes against `was`, the file's items before, are
/// judged, so a leak that stood before is no change of this one's.
pub(crate) fn refuse_surface_leaks(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    file: &InDeliverable,
    (was, items): (Option<&CodeItems>, &CodeItems),
    unowned_root_exports: &BTreeSet<String>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Refuses one `pub` item carrying a `pub opaque record` if it is exported as an open enum or
/// exposes struct fields not marked `pub` in `.fair`.
fn refuse_opaque_item_leak(
    design: &fair_lang::Design,
    code_path: &RepoPath,
    sym_text: &str,
    node: NodeKey,
    item: &fair_code::CodeItem,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

/// Verification-oracle tokens that must never leak into checked-in crate `src/` or `Cargo.toml`.
pub(crate) const FORBIDDEN_ORACLE_LEAK_TOKENS: &[&str] = &[
    "__fair_oracle",
    "fair_oracle",
    "fair_spec",
    "fair-spec",
    "fair_target_verify",
    "fair-target-verify",
    "verify/adapters",
    "SpecHooks",
    "UnboundHooks",
    "FAIR_VERIFY_OUT",
    "FAIR_VERIFY_ROW",
    "assert_exercised_rules_non_vacuous",
    "assert_rule_non_vacuous",
    "# fair-vector-results",
    "# fair-obligation-results",
    "# fair-negative-results",
    "# fair-trace 1",
];

/// Protects test-first Stage 4 unit tests inside `<crate>/src/` from deletion by `bodies` and
/// blocks `.fair` verification-oracle tokens from leaking into checked-in crate files.
fn refuse_dropped_stage4_tests_and_fair_leakage(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    krate: &Crate,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Each test of `items` by its symbol.
fn tests_by_name(items: Option<&CodeItems>) -> BTreeMap<String, &CodeItem> {
    todo!()
}

/// Whether two forms of a test differ at most in layout and comments: their code is one, and so are the attributes that say whether and how it runs.
fn says_the_same(was: &CodeItem, now: &CodeItem) -> bool {
    todo!()
}

/// Whether a `tests` row ties `test` to a node that code carried before this task: a test of standing code, which changes with its node.
fn tests_carried_code(
    over: &Over<'_>,
    path: &RepoPath,
    test: &CodeItem,
) -> Result<bool, LayerError> {
    todo!()
}

/// Refuses each `none` row the worker added of a node a row places in a file of the crate: whether a node needs no item is the module map's decision, which places it or answers it, never both.
pub(crate) fn refuse_placed_none(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

/// Validates implementor-specific `params` entries for the selected `lang` pass.
fn check_params(krate: &Crate, found: &mut Findings) {
    todo!()
}

/// Runs adopted-crate checks: dangling Rust items plus design hygiene (disconnected leaves,
/// prose-only logic, unused `pub` exports, and duplicate `store.file` paths).
fn check_adopted(over: &Over<'_>, krate: &Crate, found: &mut Findings) -> Result<(), LayerError> {
    todo!()
}

/// The nodes whose carrying items a test of the crate's `tests/` names, generated or handwritten,
/// which reaches them only through their `pub` paths.
///
/// # Errors
/// A file of the crate, or one a row names, does not read.
fn read_by_tests(over: &Over<'_>, krate: &Crate) -> Result<BTreeSet<NodeKey>, LayerError> {
    todo!()
}

/// Warns once per Rust source file in `krate` whose comments cite a path existing in a folder
/// the host keeps, naming every citing 1-based line.
fn check_kept_citations(
    over: &Over<'_>,
    krate: &Crate,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

/// Refuses a changed manifest that does not parse or declares forbidden entries.
fn accept_manifest(
    krate: &Crate,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

impl RunsTasks<Crate> for BodiesLayer {
    /// A carry task whose modules were all consolidated away by `skeleton` (so every unit in
    /// `stale`, or in `units` when `stale` is empty, no longer exists in the crate's shape) has no
    /// question for a worker and settles without launching an empty-grant session.
    fn no_question(&self, task: &TaskOver<'_, Crate>) -> Result<bool, LayerError> {
        todo!()
    }

    /// Orders code bodies across modules, upstream crates, pre-body tests, and verification oracles:
    /// - `needs`: child modules (`Token::Content`), pre-body interface tests (`Token::Tests`) when covered by `accepted_tests`, verification oracles for carried nodes (`Token::Oracle`), and upstream imported design nodes (`Token::Part`) so dependent crates serialize while independent crates run in parallel.
    /// - `gives`: carried design parts (`Token::Part`) so downstream crates, verification adapters, and documentation wait for `bodies` even before code ties exist.
    fn order(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

impl Audits<Crate> for BodiesLayer {
    fn audits(&self, _over: &Over<'_>, krate: &Crate) -> bool {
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

impl ReadsEdits<Crate> for BodiesLayer {
    /// Ignores comment-only hand edits to Rust source modules, where the help text a clap derive prints is no comment (and `#[cfg(test)]`-only edits when
    /// `deliver.verify` covers the crate) so editing comments or verifier-owned tests does not
    /// wake `bodies` carry-back.
    fn units_of_edit(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        todo!()
    }

    /// Each item of a module `changed` writes, a new file's included, that is new or whose fingerprint changed against `over`, of a kind other code may name, with its new fingerprint, or none where it went.
    fn shapes(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        changed: ChangedFiles<'_>,
    ) -> Result<Vec<ShapeMoved>, LayerError> {
        todo!()
    }

    fn tracks_referrers(&self) -> bool {
        todo!()
    }

    /// The units of the modules whose items refer to an item of `shapes`, by the crate's index of its references, joined with the tip's code index where the change has one.
    fn referrers(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        shapes: &[ShapeMoved],
        index: Option<&Index>,
    ) -> Result<Referrers, LayerError> {
        todo!()
    }

    /// Removing a non-root module file while a crate root (`src/lib.rs` or `src/main.rs`) stays on disk is a code refactor that carries back rather than restoring the deleted file.
    fn removal_carries_back(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        unit: &fair_layer::UnitKey,
        _left: &dyn Fn(&RepoPath) -> bool,
    ) -> Result<bool, LayerError> {
        todo!()
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn bodies_room_is_fixed_at_eight() {
        todo!()
    }

    #[test]
    fn acyclic_module_deps_breaks_mutual_cycles_deterministically() {
        todo!()
    }

    #[test]
    fn missing_from_code_skips_private_types_and_their_trait_impls() {
        todo!()
    }

    #[test]
    fn canonical_symbol_key_matches_imported_and_qualified_trait_paths() {
        todo!()
    }

    const MACRO_IMPL_SKEL: &str = r"
pub struct Fault;
impl fair_base::TypedText for Fault {
    type Ref = fair_base::Uncited;
    fn render(&self) { todo!() }
}
impl fair_base::OwnWords for Fault {
    type Ref = fair_base::Cited;
    fn words(&self) { todo!() }
}
pub struct Fallen;
impl std::fmt::Display for Fallen {
    fn fmt(&self) { todo!() }
}
impl fair_base::TypedText for Fallen {
    type Ref = fair_base::Cited;
    fn render(&self) { todo!() }
}
impl fair_base::OwnWords for Fallen {
    type Ref = fair_base::Cited;
    fn words(&self) { todo!() }
}
pub struct Boom;
impl std::fmt::Display for Boom {
    fn fmt(&self) { todo!() }
}
impl std::error::Error for Boom {
    fn source(&self) { todo!() }
}
pub struct Answer;
impl serde::Serialize for Answer {
    fn serialize(&self) { todo!() }
}
pub struct Msg;
impl fair_base::TypedText for Msg {
    fn render(&self) { todo!() }
}
";

    const MACRO_IMPL_CODE: &str = r#"
pub struct Fault;
fair_base::typed_text!(Fault);

pub struct Fallen;
fair_base::words!(Fallen: fair_base::Cited { Fallen => ["fallen"] });

pub struct Boom;
fair_base::error!(Boom: fair_base::Cited { Boom => ["boom"] });

#[derive(fair_base::SaidPhrase)]
pub struct Answer;

#[derive(fair_base::SaidPhrase)]
pub struct Msg;
"#;

    #[test]
    fn missing_from_code_recognizes_said_phrase_numbered_and_typed_text_macro() {
        todo!()
    }

    #[test]
    fn write_prompt_stays_under_250_words() {
        todo!()
    }

    #[test]
    fn bodies_defers_doc_lints_while_skeleton_does_not() {
        todo!()
    }

    fn assert_alpha_audit_stage(stage_at: &dyn fair_layer::engine::StageAt) {
        todo!()
    }

    #[test]
    fn bodies_audits_gate_and_briefs_cover_adopted_rust_crates() {
        todo!()
    }

    #[expect(
        clippy::too_many_lines,
        reason = "unit test builds a scratch crate fixture and exercises Stage 4 test lock and leakage refusals"
    )]
    #[test]
    fn bodies_accept_locks_stage4_tests_in_stubbed_src_and_blocks_fair_leakage() {
        todo!()
    }

    #[test]
    fn bodies_units_of_edit_ignores_comment_only_edits_only() {
        todo!()
    }
}
