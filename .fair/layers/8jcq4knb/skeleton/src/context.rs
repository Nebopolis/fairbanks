//! Upstream workspace dependency idioms and downstream caller examples for `fair-target-code` briefs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use fair_base::{CrateName, Files, FilesAs as _, Has, InDeliverable, NodeKey, RepoDir, RepoPath};
use fair_code::{
    CodeFiles, CodeItem, CodeLanguage, CodeSurface, ItemKind, ItemName, Manifest, NameCase, Named,
    Package, SourceText, build_entry,
};
use fair_lang::{Part, PartKind};
use fair_layer::Over;

use crate::kinds::SkeletonClass;
use crate::stages::CodeLayer;

/// Maximum matching caller lines emitted per downstream source file.
const MAX_LINES_PER_FILE: usize = 8;
/// Maximum total downstream caller lines emitted per crate.
const MAX_LINES_PER_CRATE: usize = 60;
/// Maximum Core Types listed per upstream workspace dependency (Macros/Derives, Traits, and Free Functions are never truncated).
const MAX_CORE_TYPES: usize = 120;
/// Maximum depth when following nested `pub use` re-exports across modules or crates.
const MAX_RESOLVE_DEPTH: usize = 6;
/// Maximum display length for an extracted single-line free-function signature.
const MAX_FN_SIGNATURE_LEN: usize = 180;
/// Maximum display length for an extracted single-sentence upstream macro/derive doc summary.
const MAX_MACRO_DOC_LEN: usize = 160;
/// Maximum display length for a single-sentence upstream core-type doc summary.
const MAX_CORE_TYPE_DOC_LEN: usize = 90;
/// Maximum public methods listed per upstream core type.
const MAX_CORE_TYPE_METHODS: usize = 24;
/// Maximum display length for an inline core-type method signature.
const MAX_CORE_TYPE_METHOD_SIG_LEN: usize = 76;
/// Maximum method count where full signatures are rendered inline (above this, method names are listed).
const INLINE_SIG_METHOD_CAP: usize = 4;
/// Byte budget for detailed core-type docs/methods per upstream dependency before falling back to bare names.
const MAX_CORE_TYPES_BYTES: usize = 18 * 1024;
/// Maximum sibling crate source files scanned for macro/derive usage snippets per upstream dependency.
const MAX_SIBLING_EXAMPLE_FILES: usize = 160;
/// Maximum source lines captured for one sibling derive usage snippet.
const MAX_DERIVE_EXAMPLE_LINES: usize = 8;
/// Maximum source lines captured for one sibling macro call or attribute snippet.
const MAX_CALL_EXAMPLE_LINES: usize = 6;
/// Maximum byte length of one sibling usage snippet.
const MAX_EXAMPLE_BYTES: usize = 340;

/// Type-safe `fair-code` fact checking whether a `BuildEntry` declares a proc-macro crate.
struct IsProcMacro(bool);

impl Has<IsProcMacro> for build_entry::ProcMacro {
    const FACTS: IsProcMacro = IsProcMacro(true);
}

impl Has<IsProcMacro> for build_entry::Patch {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Replace {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Registry {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Script {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Links {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Path {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

fn manifest_is_proc_macro(manifest: &Manifest) -> bool {
    todo!()
}

/// Concise metadata for a core type exported by an upstream workspace crate.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
struct CoreTypeInfo {
    /// Top-level `pub use` module name (for example `repo`, `whose`, `word`), if re-exported from one.
    group: Option<String>,
    /// Concise first-sentence doc summary of the type declaration.
    doc: Option<String>,
    /// Public inherent methods and `#[facts(of = ...)]` accessors: `(name, optional_signature)`.
    methods: Vec<(String, Option<String>)>,
}

impl CoreTypeInfo {
    fn merge_from(&mut self, other: CoreTypeInfo) {
        todo!()
    }
}

/// One real usage snippet extracted from a sibling workspace crate (never the target crate).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SiblingUsageExample {
    /// Repository path of the sibling source file the snippet came from.
    file: RepoPath,
    /// Compact dedented Rust snippet.
    snippet: String,
    /// Whether a derive example includes companion helper attributes (for example `#[is(...)]`).
    has_helper_attr: bool,
}

/// Metadata extracted from a proc-macro crate's `src/lib.rs` for one exported derive or macro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ProcMacroInfo {
    doc: Option<String>,
    has_helper_attrs: bool,
}

/// Categorized public exports discovered for one upstream workspace dependency.
#[derive(Default, Debug, PartialEq, Eq)]
struct ExportInventory {
    /// `#[macro_export]` declarative macros (`name!`) and `pub use` proc-macro derives/attributes,
    /// mapped to an optional first-sentence doc summary.
    macros_and_derives: BTreeMap<String, Option<String>>,
    /// Proc-macro derives that declare `attributes(...)` helper attributes in their definition.
    derives_with_helper_attrs: BTreeSet<String>,
    /// One real sibling-crate usage snippet per macro/derive name, when a sibling consumer exists.
    macro_examples: BTreeMap<String, SiblingUsageExample>,
    /// `pub trait` declarations and re-exported traits.
    traits: BTreeSet<String>,
    /// `pub fn` declarations and re-exported free functions, mapped to an optional 1-line signature.
    functions: BTreeMap<String, Option<String>>,
    /// `pub struct`, `pub enum`, `pub union`, `pub type`, `pub const`, `pub static`, and `pub mod` exports.
    core_types: BTreeMap<String, CoreTypeInfo>,
}

impl ExportInventory {
    fn is_empty(&self) -> bool {
        todo!()
    }

    fn insert(&mut self, name: String, kind: ExportKind, group: Option<String>) {
        todo!()
    }
}

/// Classification of one resolved public export.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ExportKind {
    MacroOrDerive(ProcMacroInfo),
    Trait,
    Function(Option<String>),
    CoreType(CoreTypeInfo),
}

/// One flattened entry parsed from a `use` or `pub use` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UseEntry {
    /// Path segments from the statement root to the target item (excluding `as alias`).
    path: Vec<String>,
    /// Local or exported binding name (`_` for `Trait as _`).
    alias: String,
}

/// Memoization caches owned by `ExportResolver` so files, manifests, line tables, and resolved
/// re-exports are read and parsed at most once across an upstream-idioms pass.
#[derive(Default)]
struct ResolverCache {
    sources: BTreeMap<RepoPath, Option<String>>,
    line_starts: BTreeMap<RepoPath, Vec<usize>>,
    pub_uses: BTreeMap<RepoPath, Vec<UseEntry>>,
    manifests: BTreeMap<RepoPath, Option<Manifest>>,
    path_deps: BTreeMap<RepoDir, Vec<(CrateName, RepoDir)>>,
    resolved: BTreeMap<(RepoPath, String), ExportKind>,
    proc_macro_docs: BTreeMap<RepoDir, BTreeMap<String, ProcMacroInfo>>,
}

/// Appends categorized exported derives, macros, traits, free functions (with signatures), and
/// core types from direct local workspace path dependencies declared in this crate's `Cargo.toml`
/// so `skeleton` and `bodies` reuse workspace idioms instead of hand-rolling boilerplate.
pub(crate) fn push_upstream_idioms(
    over: &Over<'_>,
    own_folder: &RepoDir,
    manifest_file: &InDeliverable,
    out: &mut String,
) {
    todo!()
}

/// Formats categorized upstream dependency inventories into `out`.
fn render_upstream_idioms(entries: &[(String, RepoPath, ExportInventory)], out: &mut String) {
    todo!()
}

/// Formats deduplicated sibling-crate macro/derive usage snippets into `out`.
fn render_macro_examples(examples: &BTreeMap<String, SiblingUsageExample>, out: &mut String) {
    todo!()
}

/// Formats one core-type entry concisely: bare name when no doc/methods exist, or name plus
/// first-sentence doc and inline signatures/method names.
fn format_core_type_entry(name: &str, info: &CoreTypeInfo, detailed: bool) -> String {
    todo!()
}

/// Formats upstream core types: grouped by `pub use` module when re-exported from submodules,
/// or on a single line for flat crates.
fn render_core_types(
    core_types: &BTreeMap<String, CoreTypeInfo>,
    lib_path: &RepoPath,
    out: &mut String,
) {
    todo!()
}

/// Collects a categorized export inventory for one upstream crate rooted at `dep_dir`.
fn collect_crate_inventory(
    resolver: &ExportResolver<'_>,
    surface: Option<&CodeSurface>,
    dep_dir: &RepoDir,
    lib_path: &RepoPath,
) -> ExportInventory {
    todo!()
}

/// Resolves `pub use` paths across local modules and sibling workspace crates with memoization and
/// backtracking cycle detection.
struct ExportResolver<'a> {
    files: &'a dyn Files,
    reading: &'a CodeFiles,
    manifest_file: &'a InDeliverable,
    pkg_dirs: &'a BTreeMap<CrateName, RepoDir>,
    cache: RefCell<ResolverCache>,
}

impl<'a> ExportResolver<'a> {
    fn new(
        files: &'a dyn Files,
        reading: &'a CodeFiles,
        manifest_file: &'a InDeliverable,
        pkg_dirs: &'a BTreeMap<CrateName, RepoDir>,
    ) -> Self {
        todo!()
    }

    fn source_text(&self, path: &RepoPath) -> Option<String> {
        todo!()
    }

    fn line_starts(&self, path: &RepoPath, src: &str) -> Vec<usize> {
        todo!()
    }

    fn pub_uses(&self, path: &RepoPath) -> Vec<UseEntry> {
        todo!()
    }

    fn manifest(&self, path: &RepoPath) -> Option<Manifest> {
        todo!()
    }

    fn path_deps(&self, dir: &RepoDir) -> Vec<(CrateName, RepoDir)> {
        todo!()
    }

    fn classify_code_item(
        &self,
        item: &CodeItem,
        read_file: &fair_code::ReadFile,
        file_path: &RepoPath,
        exported_name: &str,
    ) -> Option<ExportKind> {
        todo!()
    }

    fn resolve_path(
        &self,
        crate_dir: &RepoDir,
        current_file: &RepoPath,
        raw_path: &[String],
        exported_name: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> ExportKind {
        todo!()
    }

    fn try_resolve_local_chain(
        &self,
        crate_dir: &RepoDir,
        start_file: &RepoPath,
        segments: &[String],
        exported_name: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> Option<ExportKind> {
        todo!()
    }

    fn resolve_inline_module(
        &self,
        file_path: &RepoPath,
        segments: &[String],
        exported_name: &str,
    ) -> Option<ExportKind> {
        todo!()
    }

    fn resolve_in_file(
        &self,
        crate_dir: &RepoDir,
        file_path: &RepoPath,
        target: &str,
        exported_name: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> ExportKind {
        todo!()
    }

    fn resolve_in_file_uncached(
        &self,
        crate_dir: &RepoDir,
        file_path: &RepoPath,
        target: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> Option<ExportKind> {
        todo!()
    }

    fn proc_macro_info(&self, crate_dir: &RepoDir, sym: &str) -> ProcMacroInfo {
        todo!()
    }

    fn find_crate_dir(&self, from_crate: &RepoDir, crate_ident: &str) -> Option<RepoDir> {
        todo!()
    }
}

fn rename_export_kind(kind: ExportKind, orig_name: &str, exported_name: &str) -> ExportKind {
    todo!()
}

/// Fallback classification when the defining module or sibling crate is not present in `files`.
fn fallback_kind(path: &[String], exported_name: &str) -> ExportKind {
    todo!()
}

/// Locates child module `child` of `mod_file` under Rust's 2015 (`mod.rs`) and 2018 (`<stem>.rs`) layouts.
fn child_module_file(files: &dyn Files, mod_file: &RepoPath, child: &str) -> Option<RepoPath> {
    todo!()
}

/// Resolves the parent module file (`super`) of `mod_file` inside `crate_dir`.
fn parent_module_file(
    files: &dyn Files,
    crate_dir: &RepoDir,
    mod_file: &RepoPath,
) -> Option<RepoPath> {
    todo!()
}

/// Directory holding child modules of `mod_file`.
fn module_child_dir(mod_file: &RepoPath) -> Option<RepoDir> {
    todo!()
}

/// Extracts a concise single-line Rust signature for free function `orig_name` starting near `line_hint`.
fn extract_fn_signature(
    src: &str,
    line_starts: &[usize],
    line_hint: Option<usize>,
    orig_name: &str,
    exported_name: &str,
) -> Option<String> {
    todo!()
}

/// Finds the byte offset of the `pub ... fn <name>` header in `src`, handling same-line attributes
/// (`#[inline] pub fn foo()`) and `pub(in crate::x) fn foo()`.
fn find_fn_header_offset(
    src: &str,
    line_starts: &[usize],
    line_hint: Option<usize>,
    fn_name: &str,
) -> Option<usize> {
    todo!()
}

/// Returns the byte offset within `line` where the function declaration begins (after any leading
/// same-line `#[...]` attributes), or `None` if `line` does not declare `fn <fn_name>`.
fn fn_decl_start_in_line(line: &str, fn_name: &str) -> Option<usize> {
    todo!()
}

/// Checks whether `before` consists strictly of Rust function visibility/qualifier modifiers
/// (including `pub(in crate::x)`, `pub(crate)`, `const`, `async`, `unsafe`, `extern "C"`).
fn valid_fn_modifiers(mut before: &str) -> bool {
    todo!()
}

fn find_matching_close_paren(s: &str) -> Option<usize> {
    todo!()
}

fn normalize_signature(raw: &str) -> String {
    todo!()
}

/// Collects `package`'s root macros outside its tests, which no dependent can call, with their
/// outer doc summaries.
fn collect_macro_exports(
    reading: &CodeFiles,
    package: &Package,
    out: &mut BTreeMap<String, Option<String>>,
) {
    todo!()
}

/// Summarizes the first non-code-fence prose paragraph of an outer doc comment, bounded to
/// `max_len` bytes.
fn summarize_doc_bounded(doc: &str, max_len: usize) -> Option<String> {
    todo!()
}

/// Returns the leading submodule group name for a `pub use` path inside a crate's `src/lib.rs`,
/// skipping `self`/`crate`/`super` prefixes.
fn export_group_of(path: &[String]) -> Option<String> {
    todo!()
}

/// Collects concise public inherent methods and `#[facts(of = ...)]` accessors declared for
/// `type_name` inside its defining file.
fn collect_core_type_methods(
    read_file: &fair_code::ReadFile,
    src: &str,
    line_starts: &[usize],
    type_name: &str,
) -> Vec<(String, Option<String>)> {
    todo!()
}

/// Truncates a formatted signature at `max_len` bytes cleanly on a UTF-8 boundary.
fn truncate_signature(mut sig: String, max_len: usize) -> String {
    todo!()
}

/// Extracts one real usage snippet per macro/derive in `macros_and_derives` from sibling crates
/// that depend on `dep_name`, strictly excluding `own_folder` (zero self-contamination) and
/// `dep_dir`.
fn collect_sibling_macro_examples(
    resolver: &ExportResolver<'_>,
    dep_name: &CrateName,
    dep_dir: &RepoDir,
    own_folder: &RepoDir,
    pkg_dirs: &BTreeMap<CrateName, RepoDir>,
    macros_and_derives: &BTreeMap<String, Option<String>>,
    derives_with_helper_attrs: &BTreeSet<String>,
) -> BTreeMap<String, SiblingUsageExample> {
    todo!()
}

/// Fast substring pre-filter so unrelated sibling files skip tree-sitter test-file checks and
/// scanning.
fn file_mentions_any_needed(
    raw: &str,
    derives: &BTreeSet<String>,
    calls: &BTreeSet<String>,
    attrs: &BTreeSet<String>,
) -> bool {
    todo!()
}

/// Scans `src` for `#[derive(...)]` usages matching `needed`, preferring snippets that also carry
/// companion helper attributes (for example `#[is(...)]`, `#[variants(...)]`).
fn scan_sibling_derive_examples(
    src: &str,
    file: &RepoPath,
    needed: &BTreeSet<String>,
    out: &mut BTreeMap<String, SiblingUsageExample>,
) {
    todo!()
}

/// Extracts simple identifier names listed inside a `derive(...)` attribute body.
fn parse_derive_names(attr: &str) -> Vec<String> {
    todo!()
}

/// Whether an attribute body after `#[derive(...)]` is lint/cfg boilerplate rather than a derive helper.
fn is_noise_example_attr(attr: &str) -> bool {
    todo!()
}

/// Advances from the start of a Rust item declaration (`pub struct ...` / `enum ...`) to the end
/// of its opening header line (stopping at `{` or `;` or end of line).
fn advance_to_item_header_end(src: &str, start: usize) -> usize {
    todo!()
}

/// Scans `src` for declarative macro calls `<name>!(...)` matching `needed`.
fn scan_sibling_macro_call_examples(
    src: &str,
    file: &RepoPath,
    needed: &BTreeSet<String>,
    out: &mut BTreeMap<String, SiblingUsageExample>,
) {
    todo!()
}

/// Scans `src` for attribute macro usages `#[<name>(...)]` or `#[crate::<name>(...)]`.
fn scan_sibling_attr_examples(
    src: &str,
    file: &RepoPath,
    needed: &BTreeSet<String>,
    out: &mut BTreeMap<String, SiblingUsageExample>,
) {
    todo!()
}

/// Reads from just after `!` in a macro invocation through its balanced closing delimiter.
fn read_macro_call_end(src: &str, mut i: usize) -> Option<usize> {
    todo!()
}

/// Returns the byte offset of the start of the line containing `offset`.
fn line_start_of(src: &str, offset: usize) -> usize {
    todo!()
}

/// Dedents `raw`, bounds it to `max_lines` and `MAX_EXAMPLE_BYTES`, and returns `None` if empty.
fn dedent_and_bound_snippet(raw: &str, max_lines: usize) -> Option<String> {
    todo!()
}

/// Scans a proc-macro crate's `src/lib.rs` for `#[proc_macro_derive(Name, attributes(...))]`,
/// `#[proc_macro]`, and `#[proc_macro_attribute]` doc summaries and helper-attribute declarations,
/// falling back to crate-doc bullet entries.
fn scan_proc_macro_docs(read_file: &fair_code::ReadFile) -> BTreeMap<String, ProcMacroInfo> {
    todo!()
}

fn summarize_doc_sentence(raw: &str) -> Option<String> {
    todo!()
}

fn summarize_doc_sentence_bounded(raw: &str, max_len: usize) -> Option<String> {
    todo!()
}

fn skip_ws_and_comments(src: &str, i: &mut usize) {
    todo!()
}

/// Advances `*i` past a Rust normal/byte/C string literal, raw string literal (`r"..."`,
/// `r#"..."#`, `br#"..."#`, `cr#"..."#`), or char/byte literal (`'a'`, `'\''`, `'"'`, `b'a'`) at
/// `*i`. Returns `false` if `*i` does not begin a literal (including lifetimes like `'a`).
fn skip_string_literal(src: &str, i: &mut usize) -> bool {
    todo!()
}

/// Advances `*i` past a Rust raw string (`r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`) at `*i`.
fn skip_raw_string_literal(src: &str, tail: &str, bytes: &[u8], i: &mut usize) -> bool {
    todo!()
}

fn read_outer_attr(src: &str, i: &mut usize) -> String {
    todo!()
}

/// Reads the body of an attribute up to its balanced closing `]`, respecting nested comments,
/// strings, raw strings, and char literals inside the attribute.
fn read_attr_body(src: &str, i: &mut usize) -> String {
    todo!()
}

fn advance_one_char(src: &str, i: &mut usize) {
    todo!()
}

fn advance_ident_or_char(src: &str, i: &mut usize) {
    todo!()
}

/// Collects all flattened `pub use ...;` entries from `src`.
fn collect_pub_use_entries(src: &str) -> Vec<UseEntry> {
    todo!()
}

/// Parses the body of a `use` / `pub use` statement (after the `use ` keyword) into flattened entries.
fn parse_use_body(body: &str, out: &mut Vec<UseEntry>) {
    todo!()
}

/// Recursively flattens a Rust `use` tree (`a::b::{c, d::e as f, self}`) into `UseEntry` values.
fn parse_use_tree(tree: &str, prefix: &[String], out: &mut Vec<UseEntry>) {
    todo!()
}

fn find_top_level_char(s: &str, target: char) -> Option<usize> {
    todo!()
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    todo!()
}

/// Parses `path = "..."` entries from a `Cargo.toml` file under `folder` into resolved directories.
fn read_manifest_path_deps(
    files: &dyn Files,
    folder: &RepoDir,
    manifest_file: &InDeliverable,
) -> Vec<(CrateName, RepoDir)> {
    todo!()
}

fn extract_toml_string_field(line: &str, key: &str) -> Option<String> {
    todo!()
}

fn extract_inline_toml_string(table: &str, key: &str) -> Option<String> {
    todo!()
}

fn read_manifest(files: &dyn Files, path: &RepoPath) -> Option<Manifest> {
    todo!()
}

fn read_source_text(files: &dyn Files, path: &RepoPath) -> Option<String> {
    todo!()
}

fn is_rust_path(path: &RepoPath) -> bool {
    todo!()
}

fn is_read_file_test_only(read_file: &fair_code::ReadFile) -> bool {
    todo!()
}

fn is_export_ident(s: &str) -> bool {
    todo!()
}

// ---------------------------------------------------------------------------
// BP-2: Complete Downstream Caller Extraction
// ---------------------------------------------------------------------------

/// Target-crate trait and inherent method hints gathered from the crate's `.fair` `interface` ops,
/// inherent `op` return types, and (when present) its `src/` or skeleton copy so `use dep::Trait as _;`
/// dot-method calls and downstream trait bounds resolve accurately even in clean-room rebuilds.
#[derive(Default, Debug)]
struct TargetApiHints {
    /// `TraitName` -> method names declared on that public trait / `.fair` interface.
    trait_methods: BTreeMap<String, BTreeSet<String>>,
    /// Method name -> set of target-crate types declaring that public method.
    method_owners: BTreeMap<String, BTreeSet<String>>,
    /// Target-crate `PascalCase` type names declared in `.fair`.
    known_types: BTreeSet<String>,
    /// Method/op name -> unique target-crate return type (`None` marks ambiguity).
    method_returns: BTreeMap<String, Option<String>>,
    /// Method/op name -> unique target-crate element type yielded when iterating its return value.
    iter_item_types: BTreeMap<String, Option<String>>,
}

impl TargetApiHints {
    fn from_over(over: &Over<'_>) -> Self {
        todo!()
    }

    fn record_fair_op_return(&mut self, op_name: &str, whole: &str) {
        todo!()
    }

    fn unique_return(&self, method: &str) -> Option<&str> {
        todo!()
    }

    fn unique_iter_item(&self, method: &str) -> Option<&str> {
        todo!()
    }

    fn collect_from_dir(&mut self, files: &dyn Files, reading: &CodeFiles, dir: &RepoDir) {
        todo!()
    }

    fn collect_from_items(&mut self, items: &fair_code::CodeItems) {
        todo!()
    }

    fn unique_owner(&self, method: &str) -> Option<&str> {
        todo!()
    }
}

fn impl_target_type_name(impl_item: &CodeItem) -> Option<String> {
    todo!()
}

fn record_unique_hint(map: &mut BTreeMap<String, Option<String>>, method: &str, ty: String) {
    todo!()
}

/// Extracts a direct target-crate type from a `.fair` return type (`MarkedTable`, `TiesTable?`,
/// `Result[TiesMerged, Unresolved]`).
fn extract_fair_direct_return(raw: &str, known_types: &BTreeSet<String>) -> Option<String> {
    todo!()
}

/// Extracts a target-crate element type from a `.fair` collection return type (`list[T]`,
/// `set[T]`, `map[K, V]`, `map[K, set[V]]`).
fn extract_fair_iter_elem(raw: &str, known_types: &BTreeSet<String>) -> Option<String> {
    todo!()
}

/// Priority tier for selecting downstream caller examples under file and crate line budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CandidateTier {
    /// Concrete method, associated function, free function, or macro call site.
    Call = 0,
    /// Type, variant, constant, or qualified reference line.
    TypeRef = 1,
    /// `use` import statement.
    Import = 2,
}

/// One candidate caller line extracted from a downstream consumer source file.
#[derive(Debug, Clone)]
struct CallerCandidate {
    path: RepoPath,
    line_no: usize,
    trimmed: String,
    tier: CandidateTier,
    sig_keys: Vec<String>,
}

/// Cross-file helper return types, `Err` return types, closure parameter types, and generic/dyn
/// parameter trait bounds collected across a consumer crate.
#[derive(Default)]
struct CrateDataflow {
    /// Helper function/method name -> target-crate return type name (unwrapped through `Result`/`Option`/`Arc`).
    fn_returns: BTreeMap<String, String>,
    /// Helper function/method name -> target-crate `Err` type name (from `Result<_, E>` or nested `Result<Result<_, E>, _>`).
    fn_err_returns: BTreeMap<String, String>,
    /// Helper function/method name -> target-crate types of its `FnOnce`/`FnMut`/`Fn` closure arguments.
    closure_params: BTreeMap<String, Vec<Option<String>>>,
    /// Helper function/method name -> unique non-`self` parameter trait bounds (`None` marks conflict).
    fn_param_trait_bounds: BTreeMap<String, Option<Vec<Vec<String>>>>,
    /// Cross-file struct field types keyed by `(StructName, field_name) -> TargetCrateType`.
    typed_struct_fields: BTreeMap<(String, String), String>,
}

/// Per-file import, struct/enum field, and function-header context derived from one consumer file.
#[derive(Default)]
struct FileImportContext {
    /// Local `PascalCase` / `SCREAMING_CASE` alias -> original exported name in target crate.
    imported_types: BTreeMap<String, String>,
    /// Local lowercase alias (free function or macro) -> original exported name in target crate.
    imported_lower: BTreeMap<String, String>,
    /// Traits imported anonymously via `use dep::Trait as _;`.
    wildcard_traits: BTreeSet<String>,
    /// Struct or enum variant named fields declared in this file with target-crate types (`field -> TypeName`).
    struct_fields: BTreeMap<String, String>,
    /// Struct named fields keyed by `(StructName, field_name) -> TargetCrateType` for cross-file `self.<field>` resolution.
    typed_struct_fields: BTreeMap<(String, String), String>,
    /// Struct or enum variant named fields declared in this file with explicit non-crate `PascalCase` types.
    non_crate_fields: BTreeSet<String>,
    /// Local enum tuple variants whose sole payload is a target-crate type (`(EnumName, VariantName) -> TypeName`).
    enum_tuple_variants: BTreeMap<(String, String), String>,
    /// File-local function return types (`fn_name -> TypeName`).
    file_fn_returns: BTreeMap<String, String>,
    /// File-local function `Err` return types (`fn_name -> TypeName`).
    file_fn_err_returns: BTreeMap<String, String>,
    /// File-local closure parameter types (`fn_name -> [Option<TypeName>]`).
    file_closure_params: BTreeMap<String, Vec<Option<String>>>,
    /// File-local function parameter trait bounds (`fn_name -> per non-self param required traits`).
    file_fn_param_trait_bounds: BTreeMap<String, Vec<Vec<String>>>,
    /// Starting 1-based line numbers and trimmed text of `use` statements referencing `crate_ident`.
    use_lines: Vec<(usize, String)>,
    /// Exact 1-based line numbers covered by multi-line `use` statements referencing `crate_ident`.
    use_line_nos: BTreeSet<usize>,
}

/// One parsed function header (potentially spanning multiple lines).
struct ParsedFnHeader {
    name: String,
    body_open_line: Option<usize>,
    crate_params: Vec<(String, String)>,
    non_crate_params: Vec<String>,
    return_type: Option<String>,
    err_return_type: Option<String>,
    closure_param_types: Option<Vec<Option<String>>>,
    param_trait_bounds: Vec<Vec<String>>,
}

/// Function-local binding scope active inside a single `fn` body, reset when its brace closes.
#[derive(Default)]
struct FnScope {
    /// Brace depth immediately before the `fn`'s opening `{`.
    exit_depth: usize,
    /// Enclosing `impl ... [for] TypeName` target type name when this `fn` is a method.
    self_type: Option<String>,
    /// Function-local variable/parameter -> target-crate type name.
    var_types: BTreeMap<String, String>,
    /// Function-local variables/parameters explicitly typed or initialized from non-crate values.
    non_crate_vars: BTreeSet<String>,
    /// Function-local variables bound from crate-type patterns or method chains.
    crate_receivers: BTreeSet<String>,
    /// Function-local closure bindings (`let table = |...| repository.ties_of(...);` -> `TiesTable`).
    local_callables: BTreeMap<String, String>,
    /// Active nested closure scopes: `(exit_depth_or_single_line, bindings)` so closure params
    /// shadow cleanly inside `|rows| ...` without leaking to outer `let (changed, rows) = ...`.
    closure_frames: Vec<ClosureFrame>,
}

struct ClosureFrame {
    /// `None` for a single-line closure (cleared at end of line); `Some(depth)` for a `{ ... }` closure.
    exit_depth: Option<usize>,
    var_types: BTreeMap<String, String>,
}

impl FnScope {
    fn lookup_var_type(&self, ident: &str) -> Option<&str> {
        todo!()
    }

    fn is_non_crate_var(&self, ident: &str) -> bool {
        todo!()
    }

    fn is_crate_receiver(&self, ident: &str) -> bool {
        todo!()
    }

    fn pop_single_line_closures(&mut self) {
        todo!()
    }

    fn pop_closed_closures(&mut self, current_depth: usize) {
        todo!()
    }
}

/// Appends canonical defining module paths declared for `own_pkg` in the repository's `clippy.toml`
/// (`disallowed-methods` and `disallowed-types`) so `module_map` and `skeleton` preserve paths
/// that downstream `#[expect(clippy::disallowed_methods)]` / `#[expect(clippy::disallowed_types)]`
/// attributes depend on.
pub(crate) fn push_clippy_canonical_paths(
    over: &Over<'_>,
    own_pkg: Option<&CrateName>,
    out: &mut String,
) {
    todo!()
}

#[derive(Debug, PartialEq, Eq)]
enum DefiningModuleHint {
    CrateRoot,
    Submodule(String),
}

/// Extracts `disallowed-methods` and `disallowed-types` paths belonging to `crate_ident` from a
/// `clippy.toml` document. Only bare array string elements and inline-table `path = ...` values
/// are collected (never `reason` or `replacement`).
///
/// # Errors
/// The document does not read.
fn extract_clippy_canonical_paths(
    toml_text: &str,
    crate_ident: &str,
) -> Result<Vec<String>, String> {
    todo!()
}

fn clippy_defining_module_hint(canonical_path: &str) -> Option<DefiningModuleHint> {
    todo!()
}

/// Appends bounded live caller lines scanned from `consumers` referencing `own_pkg` (and its
/// imported types, traits, lowercase free functions, and dot-method calls) so workers see concrete
/// downstream call sites directly in their brief.
pub(crate) fn push_downstream_caller_examples(
    over: &Over<'_>,
    own_pkg: Option<&CrateName>,
    consumers: &BTreeSet<RepoDir>,
    out: &mut String,
) {
    todo!()
}

/// Aggregated downstream API inventory, required trait bounds, and caller examples.
struct DownstreamUsage {
    api_refs: BTreeMap<String, BTreeSet<String>>,
    trait_bounds: BTreeMap<String, BTreeSet<String>>,
    examples: Vec<String>,
}

/// Scans a list of `(path, source)` consumer files for API references, required trait bounds on
/// target-crate types, and prioritized caller lines.
fn collect_downstream_usage(
    crate_ident: &str,
    sources: &[(RepoPath, String)],
    hints: &TargetApiHints,
) -> DownstreamUsage {
    todo!()
}

fn render_downstream_usage(crate_ident: &str, usage: &DownstreamUsage, out: &mut String) {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "file scan shares immutable cross-file flow, hints, and mutable outputs"
)]
#[expect(
    clippy::too_many_lines,
    reason = "single-pass consumer file scanner collecting call examples and trait bounds"
)]
fn scan_consumer_file(
    path: &RepoPath,
    src: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    headers: &[ParsedFnHeader],
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
    candidates: &mut Vec<CallerCandidate>,
) {
    todo!()
}

fn detect_impl_self_type(code: &str) -> Option<String> {
    todo!()
}

fn open_fn_scope(hdr: &ParsedFnHeader, exit_depth: usize, self_type: Option<String>) -> FnScope {
    todo!()
}

/// Parses single-line and multi-line `use` statements referencing `crate_ident`, recording exact
/// covered line numbers so continuation lines are skipped without heuristics.
fn parse_consumer_imports(
    src: &str,
    crate_ident: &str,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
) -> FileImportContext {
    todo!()
}

fn strip_use_prefix(line: &str) -> Option<&str> {
    todo!()
}

fn record_consumer_use(
    body: &str,
    crate_ident: &str,
    ctx: &mut FileImportContext,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

/// Collects struct and enum field types, local tuple-variant payloads, and derived/container trait
/// bounds propagated from consumer `struct` and `enum` definitions.
#[expect(
    clippy::too_many_lines,
    reason = "tracks struct/enum derive blocks and field attributes across lines"
)]
fn collect_type_fields_and_derives(
    src: &str,
    crate_ident: &str,
    ctx: &mut FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

#[derive(Default, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "four independent serde/schemars/thiserror field attribute flags"
)]
struct FieldAttrFlags {
    skip_serde_ser: bool,
    skip_serde_de: bool,
    skip_schemars: bool,
    from_or_source: bool,
}

impl FieldAttrFlags {
    fn record_attr(&mut self, code: &str) {
        todo!()
    }
}

fn extract_derive_names(attr_tail: &str, out: &mut Vec<String>) {
    todo!()
}

fn strip_visibility_prefix(s: &str) -> &str {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "field recording updates file/struct field maps and propagates derive/container trait bounds"
)]
fn record_named_field(
    owner_struct: Option<&str>,
    field: &str,
    ty_slice: &str,
    derives: &[String],
    attrs: FieldAttrFlags,
    crate_ident: &str,
    ctx: &mut FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

/// Propagates `#[derive(...)]`, `#[from]`/`#[source]`, and `BTree*`/`Hash*` container key bounds
/// from a struct/enum field type expression onto every referenced target-crate type.
fn record_field_type_bounds(
    ty_slice: &str,
    derives: &[String],
    attrs: FieldAttrFlags,
    crate_ident: &str,
    ctx: &FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

/// Recursively collects target-crate types referenced in `expr` through derive-transparent
/// containers, skipping `Stored<...>` and `PhantomData<...>` which place no derive bounds on `T`.
fn collect_transparent_crate_types(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    allows_default: bool,
    allows_copy: bool,
    out: &mut Vec<(String, bool, bool)>,
) {
    todo!()
}

fn resolve_direct_crate_type_name(
    s: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    todo!()
}

/// Scans `code` for `BTreeMap<K, _>`, `BTreeSet<K>`, `HashMap<K, _>`, and `HashSet<K>` and records
/// `Ord` or `Hash` + `Eq` on any target-crate type in key position `K`.
fn collect_container_key_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

fn parse_field_decl(code: &str) -> Option<(&str, &str)> {
    todo!()
}

/// Parses all single- and multi-line `fn` headers in `src`, extracting parameter types, unwrapped
/// return types (`Result<Ok, Err>` -> `Ok`), and `FnOnce`/`FnMut`/`Fn` closure argument types.
fn parse_fn_headers(src: &str, crate_ident: &str, ctx: &FileImportContext) -> Vec<ParsedFnHeader> {
    todo!()
}

fn parse_combined_fn_header(
    fn_name: &str,
    body_open_line: Option<usize>,
    combined: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<ParsedFnHeader> {
    todo!()
}

fn collect_fn_generic_bounds<'a>(
    generics_str: &'a str,
    where_str: &'a str,
) -> BTreeMap<&'a str, Vec<String>> {
    todo!()
}

fn parse_trait_bound_list(rhs: &str) -> Vec<String> {
    todo!()
}

fn is_semantic_trait_bound(name: &str) -> bool {
    todo!()
}

/// Extracts required trait bounds on one parameter type (`&dyn Print`, `Option<&dyn Print>`,
/// `impl Display + Error`, or `&F` where `F: Format + Print`).
fn extract_param_trait_bounds(
    ty_expr: &str,
    generic_bounds: &BTreeMap<&str, Vec<String>>,
) -> Vec<String> {
    todo!()
}

/// Extracts a target-crate `Err` type from `Result<Ok, Err>` or nested `Result<Result<_, Err>, _>`.
fn extract_crate_err_type_from_type_expr(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    todo!()
}

fn find_fn_param_open_paren(s: &str) -> Option<usize> {
    todo!()
}

fn split_param_colon(param: &str) -> Option<(&str, &str)> {
    todo!()
}

fn split_top_level_args(s: &str) -> Vec<&str> {
    todo!()
}

/// Extracts target-crate argument types from a closure parameter type such as
/// `impl FnOnce(&ProjectAt<'_>, &mut TiesEditing<'_>) -> Result<T, E>`.
fn extract_closure_param_types(
    ty_expr: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<Vec<Option<String>>> {
    todo!()
}

/// Unwraps reference/wrapper types (`&`, `&mut`, `Result<Ok, Err>`, `Option<T>`, `Arc<T>`,
/// `Box<T>`, `Rc<T>`, `Vec<T>`) to extract the primary target-crate type name, ignoring `Result`'s
/// `Err` parameter so `Result<Vec<Finding>, Unresolved>` does not resolve to `Unresolved`.
fn extract_crate_type_from_type_expr(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    todo!()
}

fn find_matching_close_angle(s: &str) -> Option<usize> {
    todo!()
}

/// Returns true when `ty_slice` names a concrete non-primitive `PascalCase` type (such as
/// `ProjectAt`, `RepoDir`, or `Design`) so dot-method calls directly on that variable are not
/// misattributed to an unrelated crate's wildcard trait import.
fn has_explicit_non_crate_type(ty_slice: &str) -> bool {
    todo!()
}

/// Pushes a closure binding frame when `code` invokes a known callback helper (e.g.
/// `open(base, |rows| ...)` or `wrote(&tree, by, |rows| { ... })`) or a method like
/// `ours.and_then(|ours| ...)`.
fn push_closure_frame_if_any(
    code: &str,
    brace_depth: usize,
    opens_block: bool,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: &mut FnScope,
) {
    todo!()
}

/// Finds the enclosing callee identifier before `|` in `foo(a, b, |x| ...)` -> `Some("foo")`.
fn enclosing_call_name(before_bar: &str) -> Option<&str> {
    todo!()
}

/// Pushes a scoped binding frame for `if let Err(v) = expr`, `if let Ok(v)/Some(v) = expr`,
/// local enum tuple-variant patterns `Enum::Variant(v) =>`, and `for pat in expr`.
#[expect(
    clippy::too_many_arguments,
    reason = "pattern binding resolves local, cross-file, and design-hint types"
)]
fn push_pattern_frame_if_any(
    code: &str,
    brace_depth: usize,
    opens_block: bool,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &mut FnScope,
) {
    todo!()
}

fn extract_wrapped_pat_ident<'a>(pat: &'a str, wrapper: &str) -> Option<&'a str> {
    todo!()
}

fn infer_expr_crate_err_type(
    expr: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
) -> Option<String> {
    todo!()
}

fn infer_iter_item_type(expr: &str, hints: &TargetApiHints) -> Option<String> {
    todo!()
}

/// Updates function-local bindings from `let` declarations, tuple destructuring, enum patterns,
/// and local closure definitions on `code` without cloning lookup maps.
fn update_fn_scope_bindings(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &mut FnScope,
) {
    todo!()
}

fn bind_local_from_expr(
    var: &str,
    expr: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &mut FnScope,
) {
    todo!()
}

fn infer_expr_crate_type(
    expr: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &FnScope,
) -> Option<String> {
    todo!()
}

/// Checks whether `expr` invokes `callee(` at a strict identifier word boundary (so `read(` never
/// matches `unread(` or `thread(`).
fn expr_calls_word(expr: &str, callee: &str) -> bool {
    todo!()
}

fn starts_with_known_crate_receiver(expr: &str, scope: &FnScope) -> bool {
    todo!()
}

fn starts_with_self_or_non_crate(expr: &str, ctx: &FileImportContext, scope: &FnScope) -> bool {
    todo!()
}

/// Matches a leading `Type::` or `crate_ident::Type::` constructor on the RHS of a `let` binding.
fn match_leading_crate_type(
    rhs: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    todo!()
}

/// Joins up to 4 preceding continuation lines when `code` begins with `.` (such as
/// `self\n    .ties_at()?\n    .findings()`) so dot-method receiver resolution handles multi-line
/// method chains.
fn build_multiline_chain_prefix(lines: &[&str], idx: usize, code: &str) -> Option<String> {
    todo!()
}

/// Detects `impl ... <CrateTrait> for ...` so `self.<method>()` is only attributed inside an
/// actual trait implementation of a target-crate trait.
fn detect_crate_trait_impl(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    todo!()
}

/// Analyzes one non-comment, non-`use` line of a consumer file, updating `api_refs` and returning a
/// prioritized `CallerCandidate` if the line references the target crate's API.
#[expect(
    clippy::too_many_arguments,
    reason = "line analysis reads immutable context, flow, hints, and scope"
)]
fn analyze_consumer_line(
    path: &RepoPath,
    line_no: usize,
    trimmed: &str,
    code: &str,
    chain_prefix: Option<&str>,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: Option<&FnScope>,
    active_trait_impl: Option<&str>,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
) -> Option<CallerCandidate> {
    todo!()
}

/// Collects trait bounds required on target-crate types from a single consumer source line:
/// container keys (`BTreeMap`/`BTreeSet`/`HashMap`/`HashSet`), `as &dyn Trait` casts,
/// `<T as Trait>::`, explicit trait-qualified calls (`OwnWords::words`, `Display::fmt`, etc.),
/// turbofish calls (`read::<T>`, `parse::<T>`, `from_str::<T>`), associated trait calls
/// (`T::default()`, `T::from_str(...)`, `T::clone(...)`), consumer helper calls with known generic
/// or `dyn` parameter trait bounds (`file_as`, `store`, etc.), and format/macro/method usages.
#[expect(
    clippy::too_many_lines,
    reason = "checks all syntactic forms that demand trait bounds on a single Rust line"
)]
fn collect_line_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

fn collect_ufcs_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

fn collect_dyn_cast_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

fn collect_callee_param_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

fn collect_format_string_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

fn extract_quoted_string(raw: &str) -> Option<&str> {
    todo!()
}

fn split_named_format_arg(arg: &str) -> Option<(&str, &str)> {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "format placeholder resolution needs macro args plus file and crate type scopes"
)]
fn collect_format_placeholders(
    lit: &str,
    pos_args: &[&str],
    named_args: &BTreeMap<&str, &str>,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    todo!()
}

/// Resolves a value expression passed as an argument (`&why`, `Some(&table)`, `self.ties`,
/// `FileAt::of(...)`, `ties`) to its target-crate type name when known.
fn resolve_value_expr_crate_type(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
) -> Option<String> {
    todo!()
}

fn resolve_ident_crate_type(
    ident: &str,
    ctx: &FileImportContext,
    scope: Option<&FnScope>,
) -> Option<String> {
    todo!()
}

fn collect_qualified_members(
    line: &str,
    crate_ident: &str,
    out: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
    ref_sigs: &mut Vec<String>,
) {
    todo!()
}

fn inside_string_literal(line: &str, byte_pos: usize) -> bool {
    todo!()
}

fn collect_type_members(
    line: &str,
    local: &str,
    orig: &str,
    out: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
    ref_sigs: &mut Vec<String>,
) -> bool {
    todo!()
}

fn detect_lower_call(line: &str, local: &str, orig: &str) -> Option<String> {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "dot-method resolution requires receiver context, cross-file flow, and API hints"
)]
fn collect_dot_method_calls(
    code: &str,
    chain_prefix: Option<&str>,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: Option<&FnScope>,
    active_trait_impl: Option<&str>,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
) {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "classifies one dot-method call using receiver context, cross-file flow, and API hints"
)]
fn record_dot_method(
    before_str: &str,
    method: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: Option<&FnScope>,
    active_trait_impl: Option<&str>,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
) {
    todo!()
}

fn match_wildcard_trait_method<'a>(
    wildcard_traits: &'a BTreeSet<String>,
    method: &str,
    hints: &TargetApiHints,
) -> Option<&'a str> {
    todo!()
}

fn any_wildcard_trait_has_hints(
    wildcard_traits: &BTreeSet<String>,
    hints: &TargetApiHints,
) -> bool {
    todo!()
}

fn is_bare_self_receiver(before: &str) -> bool {
    todo!()
}

fn is_plain_local_receiver(before: &str) -> bool {
    todo!()
}

/// Resolves the target-crate type of the receiver immediately preceding a `.` at the end of `before`.
fn resolve_dot_receiver_type(
    before: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
) -> Option<String> {
    todo!()
}

fn is_crate_receiver_before(before: &str, scope: Option<&FnScope>) -> bool {
    todo!()
}

fn is_non_crate_receiver_chain(
    before: &str,
    ctx: &FileImportContext,
    scope: Option<&FnScope>,
) -> bool {
    todo!()
}

fn find_matching_open_paren(s: &str) -> Option<usize> {
    todo!()
}

/// Counts `{` and `}` outside string/char literals in one comment-stripped code line.
fn count_braces_in_code(code: &str) -> (usize, usize) {
    todo!()
}

/// Selects up to `max_per_crate` caller lines (and `max_per_file` per file), prioritizing distinct
/// method/function signatures globally before allowing repeated calls to already-seen signatures.
fn select_prioritized_examples(
    candidates: &[CallerCandidate],
    max_per_file: usize,
    max_per_crate: usize,
) -> Vec<String> {
    todo!()
}

fn is_call_suffix(after: &str) -> bool {
    todo!()
}

fn ident_before(s: &str, pos: usize) -> Option<&str> {
    todo!()
}

fn find_keyword_token(s: &str, kw: &str) -> Option<usize> {
    todo!()
}

fn strip_line_comment(line: &str) -> &str {
    todo!()
}

fn dedup_preserve_order(items: &mut Vec<String>) {
    todo!()
}

fn is_rust_keyword(s: &str) -> bool {
    todo!()
}

/// Sorted generic standard-library and Rust boilerplate methods excluded from dot-method extraction
/// so downstream API inventories highlight target-crate methods.
const GENERIC_METHOD_NOISE: &[&str] = &[
    "abs",
    "abs_diff",
    "all",
    "and_then",
    "any",
    "append",
    "as_bytes",
    "as_deref",
    "as_deref_mut",
    "as_mut",
    "as_path",
    "as_ref",
    "as_slice",
    "as_str",
    "borrow",
    "borrow_mut",
    "bytes",
    "capacity",
    "chain",
    "chars",
    "checked_add",
    "checked_mul",
    "checked_sub",
    "clamp",
    "clear",
    "clone",
    "cloned",
    "cmp",
    "collect",
    "concat",
    "contains",
    "contains_key",
    "copied",
    "count",
    "cycle",
    "dedup",
    "default",
    "deref",
    "deref_mut",
    "display",
    "drain",
    "drop",
    "ends_with",
    "entry",
    "enumerate",
    "eq",
    "eq_ignore_ascii_case",
    "err",
    "expect",
    "expect_err",
    "extend",
    "extension",
    "file_name",
    "filter",
    "filter_map",
    "find",
    "first",
    "flat_map",
    "flatten",
    "flush",
    "fmt",
    "fold",
    "for_each",
    "from",
    "fuse",
    "get",
    "get_mut",
    "hash",
    "insert",
    "inspect",
    "into",
    "into_iter",
    "is_ascii",
    "is_empty",
    "is_err",
    "is_err_and",
    "is_none",
    "is_none_or",
    "is_ok",
    "is_ok_and",
    "is_some",
    "is_some_and",
    "iter",
    "iter_mut",
    "join",
    "keys",
    "last",
    "len",
    "lines",
    "lock",
    "map",
    "map_err",
    "map_or",
    "map_or_else",
    "max",
    "max_by",
    "max_by_key",
    "min",
    "min_by",
    "min_by_key",
    "ne",
    "new",
    "next",
    "nth",
    "ok",
    "ok_or",
    "ok_or_else",
    "or_default",
    "or_else",
    "or_insert",
    "or_insert_with",
    "parent",
    "parse",
    "partial_cmp",
    "partition",
    "peek",
    "peekable",
    "pop",
    "position",
    "pow",
    "product",
    "push",
    "push_str",
    "read",
    "reduce",
    "remove",
    "repeat",
    "replace",
    "reserve",
    "retain",
    "rev",
    "reverse",
    "rfind",
    "rposition",
    "rsplit",
    "rsplit_once",
    "saturating_add",
    "saturating_mul",
    "saturating_sub",
    "skip",
    "slice",
    "sort",
    "sort_by",
    "sort_by_key",
    "split",
    "split_first",
    "split_last",
    "split_off",
    "split_once",
    "starts_with",
    "step_by",
    "strip_prefix",
    "strip_suffix",
    "sum",
    "take",
    "to_ascii_lowercase",
    "to_ascii_uppercase",
    "to_lowercase",
    "to_owned",
    "to_path_buf",
    "to_string",
    "to_uppercase",
    "to_vec",
    "transpose",
    "trim",
    "trim_end",
    "trim_start",
    "truncate",
    "try_fold",
    "try_from",
    "try_into",
    "try_lock",
    "unwrap",
    "unwrap_err",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
    "unzip",
    "values",
    "values_mut",
    "with_capacity",
    "wrapping_add",
    "write",
    "writeln",
    "zip",
];

fn is_generic_method_noise(method: &str) -> bool {
    todo!()
}

fn take_ident(s: &str) -> &str {
    todo!()
}

fn line_mentions_token(line: &str, token: &str) -> bool {
    todo!()
}

fn is_ident_byte(b: u8) -> bool {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use fair_base::{BlobId, DesignFile, DesignPath, Digest, Sink, Unreadable};
    use fair_code::{Blobs, ReadFile, ReadFiles};
    use fair_form::Whole;
    use fair_lang::{Design, DesignFiles};
    use fair_layer::Target as _;
    use fair_layer::engine::{InUse, Made};
    use fair_os::WholeFile as _;
    use fair_project::{Folder, GitCaller, Identity, Opening};

    use super::*;

    struct TestBlobs(BTreeMap<RepoPath, Vec<u8>>);

    impl Files for TestBlobs {
        fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
            todo!()
        }

        fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
            todo!()
        }

        fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
            todo!()
        }

        fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
            todo!()
        }
    }

    impl Blobs for TestBlobs {
        fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
            todo!()
        }
    }

    fn test_reading(entries: &[(&str, &str)]) -> CodeFiles {
        todo!()
    }

    fn with_read_rust<R>(src: &str, f: impl FnOnce(&ReadFile) -> R) -> R {
        todo!()
    }

    fn strip_cfg_test_items(src: &str) -> String {
        todo!()
    }

    fn strip_consumer_sources(sources: &[(RepoPath, String)]) -> Vec<(RepoPath, String)> {
        todo!()
    }

    fn build_project_and_brief(
        design_files: &[(&str, &str)],
        extra_files: &[(&str, &str)],
        target_crate_path: &str,
    ) -> String {
        todo!()
    }

    fn assert_contains_all(haystack: &str, expected: &[&str], label: &str) {
        todo!()
    }

    #[test]
    fn push_upstream_idioms_documents_a_dependencys_derives_macros_and_grouped_types() {
        todo!()
    }

    /// The brief of a crate `app` that takes the crate `base`, whose files are `base_files`.
    fn upstream_brief(base_files: &[(&str, &str)]) -> String {
        todo!()
    }

    fn upstream_macros_line(brief: &str) -> &str {
        todo!()
    }

    #[test]
    fn push_upstream_idioms_lists_the_macros_a_dependencys_library_exports_outside_tests() {
        todo!()
    }

    #[test]
    fn push_upstream_idioms_extracts_sibling_macro_examples_without_self_contamination() {
        todo!()
    }

    #[test]
    fn core_type_methods_handle_specialized_impls_and_path_qualified_facts() {
        todo!()
    }

    #[test]
    fn scan_proc_macro_docs_detects_helper_attrs_and_item_docs() {
        todo!()
    }

    #[test]
    fn strip_cfg_test_items_preserves_enclosing_structs_literals_and_strips_generic_items() {
        todo!()
    }

    #[test]
    fn upstream_idioms_categorizes_150_symbol_and_aliased_reexports() {
        todo!()
    }

    #[test]
    fn macro_export_handles_multiline_attributes_ignores_raw_strings_cfg_test_and_self() {
        todo!()
    }

    #[test]
    fn facts_methods_handle_phrased_first_keyword_consts_and_comments() {
        todo!()
    }

    #[test]
    fn strip_cfg_test_handles_block_initializers_and_angle_comparisons() {
        todo!()
    }

    #[test]
    fn macro_exports_survive_cfg_test_struct_fields_and_enum_variants() {
        todo!()
    }

    #[test]
    fn ordinary_comment_ending_in_bracket_never_attaches_earlier_item_doc() {
        todo!()
    }

    #[test]
    fn parse_pub_use_trees_and_utf8_inputs_never_panic() {
        todo!()
    }

    #[test]
    fn downstream_captures_lowercase_fns_trait_as_underscore_and_dot_methods_without_noise() {
        todo!()
    }

    #[test]
    fn downstream_captures_extension_trait_as_underscore_on_untyped_receiver() {
        todo!()
    }

    #[test]
    fn downstream_prioritizes_distinct_signatures_under_file_and_crate_caps() {
        todo!()
    }

    #[test]
    fn downstream_follows_helpers_fields_and_closures_across_files_without_cross_crate_pollution() {
        todo!()
    }

    #[test]
    fn extracts_clippy_canonical_paths_and_defining_module_hints() {
        todo!()
    }

    #[test]
    fn downstream_trait_bounds_follow_derives_keys_parses_helpers_and_op_hints() {
        todo!()
    }
}
