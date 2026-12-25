//! A crate at one revision, as every layer of it reads it: its nodes that
//! a module carries, its source files, where each node is placed, its
//! skeleton's tree, its units by key, and its code's index, read once per
//! stage and revision.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

use fair_base::{
    CrateName, FilesAs as _, FolderPath, InDeliverable, KeptFolder, NodeKey, PartKey, RepoDir,
    RepoEntry, RepoPath, RowKey,
};
use fair_code::{
    CodeIdent, CodeIndex, CodeItems, CodeLanguage, InPackage, ItemKind, Manifest, ReadFile,
    TestModule, Visibility,
};
use fair_lang::{CodeFolder, Covering, DeliverableOf, NodePart, Part};
use fair_layer::{Accepting, LayerError, Over, StatedRow, Token, UnitKey, Unrealized, Writing};
use fair_ties::{CodeRole, Tie, TieRole};

use crate::manifest::CARGO as MANIFEST;
use crate::parts;
use crate::stages::CodeLayer;
use crate::target::{ADOPTED, CRATE_KEPT, LANG, PARAMS, TIES_ONLY};

/// The default library crate root under a package's folder.
static LIB_RS: InDeliverable = fair_base::fixed!(InDeliverable, "src/lib.rs");
/// The default binary crate root under a package's folder.
static MAIN_RS: InDeliverable = fair_base::fixed!(InDeliverable, "src/main.rs");
/// Hard UTF-8 byte cap for verbatim `.fair` source excerpts inlined into a worker brief.
pub(crate) const MAX_INLINE_FAIR_BYTES: usize = 24_000;
/// Maximum number of omitted overflow node pointers listed after the inline byte cap is reached.
const MAX_OVERFLOW_POINTERS: usize = 64;
/// Section header preceding verbatim `.fair` excerpts in worker briefs.
const SCOPED_FAIR_HEADER: &str = "\nScoped `.fair` definitions (verbatim):\n";
const SCOPED_FAIR_SURFACE_HEADER: &str = "\nScoped `.fair` public surface and laws (private model fields of `pub opaque` records are abstract state, not required Rust struct fields):\n";

/// A code task's part of the brief on a crate whose tests a `deliver.verify`'s agents write.
const AGENTS_TESTS: &str = "\nA `deliver.verify`'s agents write this crate's tests, each claiming a statement of the design: write, tie and change none. The host runs the accepted ones whose statements this change leaves as they were on your result, and sends a result that fails one back to you with the test and its statement. Where the design changes a statement and the change fails one of its tests, make the change: once it lands, the test goes back to its writer, and a judge rules whether the code or the test breaks the statement.\n";

/// Who writes a crate's `tests/`: no file there is a module of the crate when a `deliver.verify` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestsBy {
    /// The crate's own layers.
    Crate,
    /// A `deliver.verify` with `accepted_tests`, whose agents write them.
    Accepted,
}

/// One unit of a crate's layers: a node the module map places, or a module or the manifest, which the skeleton and the bodies write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CodeUnit {
    /// A node of the crate's scope that a module carries.
    Node(NodeKey),
    /// A source file, by its path under the crate's folder.
    Module(InDeliverable),
    /// The crate's manifest.
    Manifest,
}

impl CodeUnit {
    /// Its key, the one place a crate's unit key is built: a node's key, a module's path, or the manifest's path.
    fn key(&self) -> UnitKey {
        todo!()
    }

    /// The file it writes, under the crate's folder: a module's, or the manifest; none for a node.
    pub(crate) fn file(&self) -> Option<&InDeliverable> {
        todo!()
    }
}

/// The item that answers a node by name, by [`parts::answer`]: its name, its kinds and the role of its row.
pub(crate) type Answer = (parts::AnswerName, &'static [ItemKind], CodeRole);

/// A deliverable of the code package kind, as a layer or a derive of the kind is handed it.
pub(crate) type CrateOf<'d> = DeliverableOf<'d, CodeFolder, Covering>;

/// The modules of a crate by the `mod` lines that declare them.
#[derive(Default)]
struct ModuleTree {
    /// Each declared module's parent, with the name the parent declares it by.
    parents: BTreeMap<InDeliverable, (CodeIdent, InDeliverable)>,
    /// Each module's children with their names, by path.
    children: BTreeMap<InDeliverable, Vec<(CodeIdent, InDeliverable)>>,
}

/// Whether a crate's design scope exports at least one top-level `pub` declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PubBoundary {
    /// Scope declares at least one top-level `pub` node, so private modeling helpers govern their callers.
    Exported,
    /// Scope declares no top-level `pub` nodes (e.g., synthetic fixtures), keeping non-`fn` nodes placed.
    InternalOnly,
}

/// The modules that read a node from outside the module carrying it, each with one node of the design that reads it there, by [`Crate::read_from`].
pub(crate) struct ReadFrom {
    /// The modules that read the node or one of its cases, so its item is visible there.
    pub(crate) item: BTreeMap<InDeliverable, NodeKey>,
    /// Each field read from such a module, with the modules that read it, so the field, or an accessor of its name, is visible there.
    pub(crate) fields: BTreeMap<fair_base::Name, BTreeMap<InDeliverable, NodeKey>>,
}

/// Where a node's code is written, by [`Crate::written_in`].
enum WrittenIn<'k> {
    /// In each of these modules.
    Each(BTreeSet<&'k InDeliverable>),
    /// In any one of these modules, for a node with no row of its own.
    Any(BTreeSet<&'k InDeliverable>),
}

impl ReadFrom {
    /// The modules of `from` as a brief or a refusal names them.
    pub(crate) fn shown<'m>(from: impl IntoIterator<Item = &'m InDeliverable>) -> String {
        todo!()
    }
}

/// A crate at one revision: what every position of its layers reads. Only [`Crate::of`] makes one, so its files, its placement and its unit keys each have one maker.
pub(crate) struct Crate {
    folder: RepoDir,
    /// Its declaration lets the layers write it: it is not `ties_only`.
    carried: bool,
    /// Its declaration requires every non-test item to have a `carries` tie in `meta/ties.tsv`.
    adopted: bool,
    /// The selected code implementor pass (`lang` enum variant, e.g. `rust`).
    lang: fair_base::Name,
    /// Optional implementor-specific `key=value` parameters from `params`.
    params: BTreeSet<String>,
    scope: BTreeSet<FolderPath>,
    tree: RepoDir,
    nodes: Vec<NodeKey>,
    /// The nodes of its scope an item answers by name, each with its answer, in the design's order.
    answered: Vec<(NodeKey, Answer)>,
    /// Files that place or carry each node (`places` and `carries` ties).
    placed: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Files tied to each node by any role (`places`, `carries`, `tests`).
    tied: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Files the module map places each node in (`places` ties alone).
    places: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Files whose item a `carries` or `tests` row ties each node to.
    itemed: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Nodes explicitly tied with role `none`.
    tied_none: BTreeSet<NodeKey>,
    /// Untied governing nodes (`rule`, `machine`, and non-`pub` `fn` helpers) mapped to the modules they govern.
    governing: BTreeMap<InDeliverable, Vec<NodeKey>>,
    /// Untied governing nodes (`rule` and non-`pub` `fn` helpers) in a carried crate that reach no placed module yet.
    pub(crate) unreached_rules: Vec<NodeKey>,
    modules: BTreeSet<InDeliverable>,
    /// Which module declares each module, built once with the crate.
    module_tree: ModuleTree,
    /// Existing Rust source files on disk that declare at least one Rust item.
    found_modules: BTreeSet<InDeliverable>,
    /// Top-level source directories (or crate-root source files) holding existing Rust source files on disk.
    source_roots: Vec<RepoEntry>,
    /// Who writes the crate's `tests/`.
    tests_by: TestsBy,
    /// Whether this crate's design scope declares at least one top-level `pub` node (so private
    /// modeling helpers govern their callers rather than demanding standalone placement).
    pub_boundary: PubBoundary,
    units: BTreeMap<UnitKey, CodeUnit>,
    index: OnceCell<CodeIndex>,
}

/// The design folders touched by `covered`: each covered folder plus the
/// declaring folder of each covered section or node.
fn covered_folders(
    design: &fair_lang::Design,
    covered: fair_lang::Covered<'_>,
) -> BTreeSet<FolderPath> {
    todo!()
}

impl Crate {
    /// The crate `over` holds, which is `own`: its folder and the design folders of its scope; the nodes of its scope a module carries and those an item answers, less each that declares a deliverable or a check, in the design's order; each node placed in the files under its folder that a row of it names, whatever the row's role; its modules, the source files it holds and those a row places a node in; and its skeleton's tree, the skeleton stage's part. A crate only ties read holds no unit, so its layers write nothing.
    ///
    /// # Errors
    /// Its files do not list, or a file a row names does not read.
    pub(crate) fn of(over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        todo!()
    }

    /// Assigns untied governing nodes (`rule`, `machine`, and non-`pub` helpers) to the
    /// modules they govern: `rule` and `machine` reach placed modules transitively through the
    /// nodes (and private helpers) they read, while private helpers govern the modules of the
    /// placed declarations, rules, machines, and other private helpers that reference them. Any
    /// `must_reach` governing node reaching zero placed modules in a carried crate is recorded in
    /// `unreached_rules`.
    fn compute_governing(&mut self, design: &fair_lang::Design, own: &[&NodePart]) {
        todo!()
    }

    /// Propagates governed module sets backward across `referred_by` edges so untied private
    /// top-level helpers (including chains of private helpers) govern every module carrying a
    /// placed declaration (including nested `op`s placed in sibling submodules), rule, or machine
    /// that uses them. Returns the set of untied private helpers reachable from any `machine` so
    /// machine-only private helpers do not emit unplaceable `UNREALIZED` findings.
    fn propagate_private_helpers(
        &self,
        design: &fair_lang::Design,
        own: &[&NodePart],
        untied_private_helpers: &BTreeSet<NodeKey>,
        governs_files: &mut BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    ) -> BTreeSet<NodeKey> {
        todo!()
    }

    /// Records source-file ties and `none` ties for the nodes of its scope, `own`, less each node that declares a deliverable or a check.
    /// A folder deliverable with no covered nodes of its own still honors explicit ties placed on it.
    fn load_ties(&mut self, over: &Over<'_>, own: &BTreeSet<NodeKey>) -> Result<(), LayerError> {
        todo!()
    }

    /// The nodes of its scope an item answers by name, each with its answer, in the design's order.
    pub(crate) fn answered(&self) -> impl Iterator<Item = (NodeKey, &Answer)> + '_ {
        todo!()
    }

    /// The item that answers `node` by name, where `node` is in its scope and not a deliver declaration.
    pub(crate) fn answer(&self, node: NodeKey) -> Option<&Answer> {
        todo!()
    }

    /// The nodes of its scope a module carries, each with its unit's key, in the design's order.
    pub(crate) fn nodes(&self) -> impl Iterator<Item = (UnitKey, NodeKey)> + '_ {
        todo!()
    }

    /// Its modules, each with its unit's key, by path.
    pub(crate) fn modules(&self) -> impl Iterator<Item = (UnitKey, &InDeliverable)> + '_ {
        todo!()
    }

    /// Marks `unit` as found wherever this crate already holds Rust source files on disk.
    pub(crate) fn mark_found(&self, unit: &mut fair_layer::Unit) {
        todo!()
    }

    /// Whether a `deliver.verify`'s agents write the crate's tests, so it owns `tests/`.
    pub(crate) fn verify_writes_tests(&self) -> bool {
        todo!()
    }

    /// What a code task of the crate is told of its tests where a `deliver.verify`'s agents write
    /// them: nothing where they do not.
    pub(crate) fn agents_tests_brief(&self) -> &'static str {
        todo!()
    }

    /// Whether `path` points to a crate test or benchmark file (`tests/` or `benches/`).
    pub(crate) fn is_test_path(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// Whether this crate's design scope declares at least one top-level `pub` node.
    pub(crate) fn has_pub_boundary(&self) -> bool {
        todo!()
    }

    /// Whether `file` is a crate integration test file under `tests/` (not `src/`).
    fn is_integration_test_file(&self, file: &InDeliverable) -> bool {
        todo!()
    }

    /// Whether `file` already holds Rust items on disk and should be imported rather than generated from scratch.
    pub(crate) fn is_found(&self, file: &InDeliverable) -> bool {
        todo!()
    }

    /// Whether the crate holds any non-test Rust implementation source files on disk.
    pub(crate) fn has_impl_sources(&self) -> bool {
        todo!()
    }

    /// The modules verify supplies under the crate's test-only declaration: its agents' inline
    /// tests.
    pub(crate) fn verify_module(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// Scans existing Rust files in this crate's folder, recording which ones declare items on disk.
    fn scan_sources(&mut self, over: &Over<'_>) -> Result<(), LayerError> {
        todo!()
    }

    /// Whether `file` is the crate's root module (`src/lib.rs` or `src/main.rs`).
    pub(crate) fn is_crate_root(file: &InDeliverable) -> bool {
        todo!()
    }

    /// Submodules under `src/` other than the crate root itself.
    fn src_submodules(&self) -> impl Iterator<Item = &InDeliverable> + '_ {
        todo!()
    }

    /// The files that may declare `file` by a `mod` line, in the order that picks its parent, with the name the line declares it by, as fair-code's rule of Rust's module files says; none for a crate root or a file no `mod` line declares.
    pub(crate) fn declared_by(
        &self,
        file: &InDeliverable,
    ) -> Option<(CodeIdent, Vec<InDeliverable>)> {
        todo!()
    }

    /// The module tree of the crate's modules: for each, the module whose `mod` line declares it, with the name it declares it by, and for each module the ones it declares by path. A module's parent is the first of [`Crate::declared_by`] that the crate holds and, where it is on disk, whose code's `mod` lines declare the module; one no found file declares takes the first the crate holds, for a new file.
    ///
    /// # Errors
    /// A file does not read.
    fn tree_of(&self, over: &Over<'_>) -> Result<ModuleTree, LayerError> {
        todo!()
    }

    /// The module whose `mod` line declares `file`, with the module name it declares it by; none for a crate root or undeclared file.
    pub(crate) fn parent_of(&self, file: &InDeliverable) -> Option<(&CodeIdent, &InDeliverable)> {
        todo!()
    }

    /// The modules of the crate whose `mod` line declares them in `file`, each with the name its `mod` line declares it by, by path.
    pub(crate) fn children_of<'k>(
        &'k self,
        file: &InDeliverable,
    ) -> impl Iterator<Item = (CodeIdent, &'k InDeliverable)> + 'k {
        todo!()
    }

    /// All transitive descendant submodules under `src/` declared under `file` in deterministic path order.
    pub(crate) fn descendants_of<'k>(&'k self, file: &InDeliverable) -> Vec<&'k InDeliverable> {
        todo!()
    }

    /// The words of the modules `file` declares, as a brief says them: each as its `mod` line; none where it declares none.
    pub(crate) fn declared_words(&self, file: &InDeliverable) -> Option<String> {
        todo!()
    }

    /// The modules among the units `keys`, each with its key, in the order of `keys`.
    pub(crate) fn modules_among<'k>(
        &'k self,
        keys: &'k [UnitKey],
    ) -> impl Iterator<Item = (&'k UnitKey, &'k InDeliverable)> + 'k {
        todo!()
    }

    /// Whether no `mod` line could declare `file`: it is no root, and none of the files that may declare it ([`Crate::declared_by`]) is among the crate's modules or the files `placing`, nor the library root, which the skeleton writes with its `mod` lines for a crate that holds no root ([`Crate::needs_lib_root`]).
    pub(crate) fn orphaned(
        &self,
        file: &InDeliverable,
        placing: &BTreeSet<&InDeliverable>,
    ) -> bool {
        todo!()
    }

    /// Like [`Crate::mod_lines_refused`], omitting children in `emptied` (modules whose placed
    /// nodes were all relocated away in the same skeleton submission and whose copy was omitted)
    /// and allowing `added_children` (newly targeted submodule files declared by `file`).
    pub(crate) fn mod_lines_refused_with(
        &self,
        file: &InDeliverable,
        at: &RepoPath,
        items: &CodeItems,
        emptied: &BTreeSet<InDeliverable>,
        added_children: &BTreeMap<CodeIdent, InDeliverable>,
    ) -> Option<fair_base::CitedText<fair_lang::FindingCites>> {
        todo!()
    }

    /// The refusal of `file`, read at `at` (its skeleton copy or its code) with the items `items`, whose `mod` lines do not match the crate's modules: each `mod` line that names no child of [`Crate::children_of`], so no tile owns its file, and each child it declares by no `mod` line; none where they match. The skeleton's accept and the bodies' accept refuse with it alike.
    pub(crate) fn mod_lines_refused(
        &self,
        file: &InDeliverable,
        at: &RepoPath,
        items: &CodeItems,
    ) -> Option<fair_base::CitedText<fair_lang::FindingCites>> {
        todo!()
    }

    /// Whether the crate lacks a `src/lib.rs` or `src/main.rs` root while submodules under `src/` exist, or while it carries nodes and holds no module at all: the library root is then a module of its own, which the map's placing fills, so the first tile writes the root beside the manifest and no tile is cut before the map.
    fn needs_lib_root(&self) -> bool {
        todo!()
    }

    /// Its nodes that are units its layers carry, in the design's order: none of a crate only ties read.
    pub(crate) fn carried_nodes(&self) -> impl Iterator<Item = (UnitKey, NodeKey)> + '_ {
        todo!()
    }

    /// The `module_map` unit keys of carried nodes in this crate that are not yet placed in any file and not explicitly tied as `none`.
    pub(crate) fn unplaced_nodes(&self) -> impl Iterator<Item = UnitKey> + '_ {
        todo!()
    }

    /// Its modules that are units its layers carry, each after every module it declares ([`Crate::children_of`]) and otherwise by path, so a tile cut over them needs only the code of tiles before it: none of a crate only ties read.
    pub(crate) fn carried_modules(&self) -> impl Iterator<Item = (UnitKey, &InDeliverable)> + '_ {
        todo!()
    }

    /// Pushes the modules `file` declares, each after those it declares, then `file`.
    fn push_declared_first<'k>(
        &'k self,
        file: &'k InDeliverable,
        out: &mut Vec<&'k InDeliverable>,
    ) {
        todo!()
    }

    /// The manifest's unit's key and its file, which a crate only ties read has none of.
    pub(crate) fn manifest(&self) -> Option<(UnitKey, &'static InDeliverable)> {
        todo!()
    }

    /// The unit whose file is `file`, a module or the manifest, with its key.
    pub(crate) fn unit_of(&self, file: &InDeliverable) -> Option<(UnitKey, &CodeUnit)> {
        todo!()
    }

    /// The unit `key` names.
    pub(crate) fn unit(&self, key: &UnitKey) -> Option<&CodeUnit> {
        todo!()
    }

    /// The files `node` is placed in: the one rule of where a node lives, which the module map and the skeleton read alike.
    pub(crate) fn placed_in(&self, node: NodeKey) -> impl Iterator<Item = &InDeliverable> + '_ {
        todo!()
    }

    /// The files that carry a `places` row for `node`.
    pub(crate) fn places_of(&self, node: NodeKey) -> impl Iterator<Item = &InDeliverable> + '_ {
        todo!()
    }

    /// Whether `node` is a placed declaration of this crate.
    pub(crate) fn is_placed_node(&self, node: NodeKey) -> bool {
        todo!()
    }

    /// Whether a `none` row explicitly records that no code in this crate carries `node`.
    pub(crate) fn is_tied_none(&self, node: NodeKey) -> bool {
        todo!()
    }

    /// Appends the crate's existing manifest, lint config, and integration test paths to a worker brief so `module_map` and `skeleton` read declared dependencies, lint rules, and external contracts before designing modules or stubs.
    pub(crate) fn push_context(&self, over: &Over<'_>, out: &mut String) {
        todo!()
    }

    /// What the checklist says of the fields of the opaque record `node`, placed in `file`: those `.fair` marks `pub`, and each field the design reads from other modules with those modules, by [`Crate::read_from`].
    fn opaque_fields(
        &self,
        design: &fair_lang::Design,
        node: NodeKey,
        file: &InDeliverable,
    ) -> String {
        todo!()
    }

    /// Appends a complete, untruncated checklist of every placed declaration in `units`/`stale`
    /// together with transparent-vs-opaque field visibility, every declared child inherent `pub op`
    /// (`Type::method`), and every `pub provides` clause so `skeleton` never omits a declared op or
    /// misclassifies field visibility even when governing `.fair` rules exceed the verbatim cap.
    pub(crate) fn push_placed_api_checklist(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        out: &mut String,
    ) {
        todo!()
    }

    /// Appends bounded, deduplicated verbatim `.fair` source excerpts for the task's scoped nodes
    /// (placed, tied, and governing `rule`/`machine` nodes for the task's modules) in deterministic
    /// priority-then-file-and-line order (placed/tied nodes before governing rules), stopping
    /// cleanly at a node boundary once [`MAX_INLINE_FAIR_BYTES`] would be exceeded and emitting
    /// concise `file:line` overflow pointers for remaining nodes.
    pub(crate) fn push_scoped_fair_excerpts(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        out: &mut String,
    ) {
        todo!()
    }

    /// Appends bounded `.fair` public-surface and law excerpts for `skeleton` briefs and audits:
    /// renders declarations through [`fair_lang::Design::surface`] (stripping private model fields
    /// from `pub opaque` records, private ops, and implementation bodies) and omits private `.fair`
    /// helper functions and unreferenced modeling types so `skeleton` designs idiomatic Rust
    /// representations instead of transcribing `.fair` internals.
    pub(crate) fn push_skeleton_fair_excerpts(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        out: &mut String,
    ) {
        todo!()
    }

    fn collect_scoped_fair_excerpts<'a>(
        &self,
        over: &Over<'a>,
        units: &[UnitKey],
        stale: &[UnitKey],
        scope: ExcerptScope,
    ) -> Vec<ScopedFairExcerpt<'a>> {
        todo!()
    }

    fn push_scoped_fair_excerpts_with(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        scope: ExcerptScope,
        out: &mut String,
    ) {
        todo!()
    }

    /// Appends downstream crates in this repository that depend on this deliverable (either by
    /// `.fair` design imports or by a Cargo path dependency) so `module_map`, `skeleton`, and
    /// `bodies` workers inspect real consumer call sites when shaping public APIs.
    pub(crate) fn push_downstream_consumers(&self, over: &Over<'_>, out: &mut String) {
        todo!()
    }

    /// Upstream tokens this crate's `bodies` layer must wait on: direct `.fair` external uses
    /// plus every code deliverable reachable transitively through Cargo path dependencies and
    /// `.fair` external uses (excluding this deliverable itself).
    pub(crate) fn upstream_needs(over: &Over<'_>) -> BTreeSet<Token> {
        todo!()
    }

    /// Appends existing implementations (`ties.tsv` `carries` rows and dependency skeleton paths)
    /// for external `.fair` symbols imported by this package's covered nodes, so workers reuse
    /// shared vocabulary across layers instead of inventing parallel local helpers.
    pub(crate) fn push_shared_bindings(over: &Over<'_>, out: &mut String) {
        todo!()
    }

    /// The nodes a row of any role ties to `file`, those a module carries and those it only tests or answers alike.
    pub(crate) fn tied_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = NodeKey> + 'k {
        todo!()
    }

    /// Untied governing nodes (`rule` and `machine`) whose referenced nodes are placed in `file`, in the design's order.
    pub(crate) fn governing_at(&self, file: &InDeliverable) -> &[NodeKey] {
        todo!()
    }

    /// The modules the code of `node` is written in: each file that places it or its nearest placed ancestor, else any one of the modules its top-level node governs. None for a node of a rule under no machine, which is a test.
    fn written_in(&self, design: &fair_lang::Design, node: NodeKey) -> WrittenIn<'_> {
        todo!()
    }

    /// Whether code of the module `from` may name an item of the module `own` that has `visibility`, by the modules' paths in the crate.
    pub(crate) fn reaches(
        &self,
        visibility: Visibility,
        own: &InDeliverable,
        from: &InDeliverable,
    ) -> bool {
        todo!()
    }

    /// Where the design reads `node`, carried by an item of `file`, from modules that do not see an item private to `file`: the one rule of the visibility a carry gives an item and its fields, which the skeleton's brief states and its accept checks. A node reading `node` or one of its cases needs the item, and one reading a field of it needs that field, or an accessor of its name, each visible from the module its code is written in. A node written in any one of several modules reads from none of them where one sees what is private to `file`, since its code can sit there. A `.fair` item that is not `pub` is seen across its crate, and `opaque` hides a field outside the crate, so `pub(crate)` meets both.
    pub(crate) fn read_from(
        &self,
        design: &fair_lang::Design,
        node: NodeKey,
        file: &InDeliverable,
    ) -> ReadFrom {
        todo!()
    }

    /// The nodes a `places` row puts in `file`: the module map's placing, which wakes the file's units.
    pub(crate) fn places_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = NodeKey> + 'k {
        todo!()
    }

    /// The nodes whose content the code of `file` answers to with no item tied to them there, so no stamp shows it: each node placed there that no `carries` or `tests` row ties to an item of it, and each rule governing it that no row of the crate ties.
    pub(crate) fn unitemed_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = NodeKey> + 'k {
        todo!()
    }

    /// Whether a `carries` or `tests` row ties `node` to an item of `file`.
    fn itemed_in(&self, node: NodeKey, file: &InDeliverable) -> bool {
        todo!()
    }

    /// Whether a carry owes `node` its item, not a tie: the crate is carried and the module map places the node in a file where no row ties it to an item.
    pub(crate) fn owes_item(&self, node: NodeKey) -> bool {
        todo!()
    }

    /// The nodes placed in `file`, in the design's order, each with its unit's key.
    pub(crate) fn placed_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = (UnitKey, NodeKey)> + 'k {
        todo!()
    }

    /// What `file` lacks against the design as `read`, its copy or its code, holds it, by the crate's rows of `over` with `stated`, the rows a worker states with a result, applied: each node placed in `file` that no `carries` row there names an item of `read` for and no standing `tests` row answers, and each item of `read` that only rows of nodes no code carries name: those the design no longer has, and those that declare a deliverable or a check. The one answer of a module's conformance, which the skeleton reads of its copy and the bodies of the code, at a revision and of a result alike.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub(crate) fn unrealized(
        &self,
        over: &Over<'_>,
        file: &InDeliverable,
        read: Option<&ReadFile>,
        stated: &[StatedRow],
    ) -> Result<Unrealized, LayerError> {
        todo!()
    }

    /// The path from the repository's top of `file`, under its folder.
    pub(crate) fn path(&self, file: &InDeliverable) -> RepoPath {
        todo!()
    }

    /// The path under its folder of `path`, from the repository's top; none where its folder does not hold it.
    pub(crate) fn file_of(&self, path: &RepoPath) -> Option<InDeliverable> {
        todo!()
    }

    /// Whether `file`, under its folder, is a Rust source file with a place in its package.
    pub(crate) fn is_source(&self, file: &InDeliverable) -> bool {
        todo!()
    }

    /// Whether `file`, under its folder, is one of its modules: a module unit, or any Rust file
    /// under `src/`, as one a result adds before a unit holds it.
    pub(crate) fn holds_module(&self, file: &InDeliverable) -> bool {
        todo!()
    }

    /// Its folder.
    pub(crate) fn folder(&self) -> &RepoDir {
        todo!()
    }

    /// Whether its declaration lets the layers write it, as one not `ties_only` does.
    pub(crate) fn carried(&self) -> bool {
        todo!()
    }

    /// Whether its declaration requires every non-test item to have a `carries` tie.
    pub(crate) fn adopted(&self) -> bool {
        todo!()
    }

    /// The selected code implementor pass name (e.g. `rust`).
    pub(crate) fn lang(&self) -> &fair_base::Name {
        todo!()
    }

    /// Optional implementor-specific parameters declared on the deliverable.
    pub(crate) fn params(&self) -> &BTreeSet<String> {
        todo!()
    }

    /// The design folders of its scope.
    pub(crate) fn scope(&self) -> &BTreeSet<FolderPath> {
        todo!()
    }

    /// The crate as the code target's words name it.
    pub(crate) fn shown(&self) -> crate::CrateAt<'_> {
        todo!()
    }

    /// The skeleton's tree directory.
    pub(crate) fn tree(&self) -> &RepoDir {
        todo!()
    }

    /// The path from the repository's top of the copy of `file` in the skeleton's tree.
    pub(crate) fn tree_path(&self, file: &InDeliverable) -> RepoPath {
        todo!()
    }

    /// The index of its modules' references, read through the revision's one reading the first time a position asks.
    ///
    /// # Errors
    /// A module does not read.
    pub(crate) fn index(&self, over: &Over<'_>) -> Result<&CodeIndex, LayerError> {
        todo!()
    }
}

/// The module at `path` as the revision of `over` reads it; none where there is none or it does not read, which lacks every node placed in it.
///
/// # Errors
/// A directory above it does not list.
pub(crate) fn read_module<'a>(
    over: &Over<'a>,
    path: &RepoPath,
) -> Result<Option<&'a ReadFile>, LayerError> {
    todo!()
}

/// The nodes tied to `file` whose changed design still needs a code decision.
///
/// # Errors
/// A file a row names does not read.
pub(crate) fn unshown(
    over: &Over<'_>,
    file: &InDeliverable,
) -> Result<BTreeSet<NodeKey>, LayerError> {
    todo!()
}

/// The clause a module's brief adds when `lacks` holds dead items, naming them for the worker to remove along with their rows.
pub(crate) fn dead_items_clause(lacks: &Unrealized) -> Option<String> {
    todo!()
}

/// Refuses a result whose module at `at`, its copy or its code, lacks what `lacks` names: each node placed there that no item stands for, and each item only rows of a node no code carries name. The skeleton's accept and the bodies' accept refuse with it alike.
pub(crate) fn refuse_unrealized(
    over: &Over<'_>,
    at: &RepoPath,
    lacks: &Unrealized,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

/// Refuses each comment line in `at` that cites a path in a folder [`KeptFolder`] names,
/// naming the file and 1-based line.
fn refuse_kept_citations(
    at: &RepoPath,
    citations: &[fair_code::KeptCitation],
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}

/// Refuses kept-folder comment citations in `files` under `base`, skipping any path in
/// `unreadable`.
///
/// # Errors
/// A directory does not list, or a file fails to read for a reader error.
pub(crate) fn refuse_kept_citations_for_files(
    over: &Over<'_>,
    krate: &Crate,
    offered: &fair_layer::Offered<'_>,
    base: &RepoDir,
    files: &BTreeSet<InDeliverable>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Refuses kept-folder comment citations in every stale module and every changed Rust source file
/// under `base` (the crate's folder for bodies, or the skeleton's tree for skeleton), skipping any
/// path already refused as unreadable.
///
/// # Errors
/// A directory does not list, or a file fails to read for a reader error.
pub(crate) fn refuse_kept_citations_in(
    task: &fair_layer::TaskOver<'_, Crate>,
    offered: &fair_layer::Offered<'_>,
    base: &RepoDir,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Whether `file`, under the crate's folder `folder`, is a Rust source file with a place in its package, whose folder is the crate's.
fn is_source(folder: &RepoDir, file: &InDeliverable) -> bool {
    todo!()
}

/// How much `.fair` specification context to include in scoped excerpts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExcerptScope {
    /// Full verbatim `.fair` excerpts for `bodies` and `bodies` audits.
    Full,
    /// Public surface, constants, governing types, and top-level laws for `skeleton`.
    SkeletonSurface,
}

/// Keeps governing private types directly or transitively referenced by a kept public surface
/// or machine (e.g., a state enum for a machine or a config record in a public signature), while
/// omitting private `.fair` modeling types only used inside hidden opaque fields or bodies.
fn expand_surface_governing_types(
    design: &fair_lang::Design,
    deferred_gov_types: &BTreeSet<NodeKey>,
    scoped: &mut BTreeSet<NodeKey>,
) {
    todo!()
}

/// One deduplicated `.fair` node excerpt prepared for a worker brief.
struct ScopedFairExcerpt<'a> {
    is_placed: bool,
    loc: fair_base::Located,
    key: NodeKey,
    shown: String,
    span: String,
    source: Cow<'a, str>,
}

/// Formats `node`'s rendered surface (or raw text if unrendered) with `format`; returns `None` if hidden or absent.
fn surface_or_whole(
    design: &fair_lang::Design,
    node: NodeKey,
    format: fn(&str) -> String,
) -> Option<String> {
    todo!()
}

/// Extracts a compact single-line header for a placed `.fair` declaration (stopping before nested
/// `pub op` / `provides` / `via` / `rule` blocks or `=` bodies).
fn compact_fair_decl_head(raw: &str) -> String {
    todo!()
}

/// Extracts the single-line signature of a `.fair` `pub op` before its `=` body or clauses.
fn compact_fair_op_sig(raw: &str) -> String {
    todo!()
}

/// Formats `loc` and `source` as a concise `file:line` or `file:start-end` span relative to the design root.
fn format_fair_span(loc: &fair_base::Located, source: &str) -> String {
    todo!()
}
