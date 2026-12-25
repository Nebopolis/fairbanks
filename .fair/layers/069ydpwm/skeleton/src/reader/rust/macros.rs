//! Extraction of trait impl templates from `macro_rules!` definitions (same-file, same-package,
//! and Cargo path dependencies) and instantiation on matching `macro_invocation` AST nodes.
//!
//! Only `impl ... Trait for $var { ... }` blocks whose target type is a captured metavariable of
//! the macro arm are recorded, so internal helper structs inside a macro expansion are ignored.
//! Intra-macro `@helper` calls and cross-macro `$crate::other!(@tag ...)` delegations are resolved
//! to a fixed point so multi-layer macros work without special-casing their names.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use fair_base::Digest;
use tree_sitter::{Node, Tree};

use super::attrs::{Attrs, inner_cfg_test};
use super::nodes::{is_comment, is_literal, opens};
use crate::reader::{ItemKind, Parsing, children, text, walk};

/// One associated item (`fn`, `type`, or `const`) declared inside a macro-generated trait impl.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MacroImplMember {
    pub(crate) name: Box<str>,
    pub(crate) kind: ItemKind,
}

/// One trait impl template a `macro_rules!` arm generates for a captured type metavariable.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MacroTraitImpl {
    /// Resolved trait path with concrete generic arguments retained (for example
    /// `core::fmt::Display`, `fair_base::TypedText`, `From<u8>`).
    pub(crate) trait_name: Box<str>,
    /// Normalized trait path segments for `RefShape::Implements` (leading `::` dropped; `$crate`
    /// resolved to the defining crate's name or `"crate"` for local macros).
    pub(crate) trait_path: Box<[Box<str>]>,
    /// Associated methods, types, and constants declared in the impl body.
    pub(crate) members: Box<[MacroImplMember]>,
}

/// Token/delimiter constraint immediately following the leading `$target` in a `FirstTarget` arm.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum AfterTarget {
    /// Nothing (or at most an optional trailing comma) follows `$target`.
    End,
    /// Exact literal tokens immediately follow `$target` (for example `[":"]` or `[",", "error"]`).
    Tokens(Box<[Box<str>]>),
    /// A delimited group (`(`, `[`, or `{`) immediately follows `$target`.
    Delim(char),
    /// Another metavariable or repetition follows `$target` (matches any trailing tokens).
    Any,
}

/// How a macro's public arm accepts target type argument(s).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum TargetArgShape {
    /// Leading type or identifier argument constrained by the tokens immediately after it.
    FirstTarget(AfterTarget),
    /// Comma-separated list of target types (`typed_text!(A, B)`).
    TypeList,
}

/// Crate qualifier on a delegated macro call inside a `macro_rules!` expansion.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum CalleeCrate {
    /// `$crate::...` or unqualified call resolved in the defining macro's crate.
    OwnCrate,
    /// Explicit crate path (`other_crate::mac!`).
    Named(Box<str>),
}

/// Syntax right after a forwarded metavariable in an untagged delegated macro call.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DelegateShape {
    /// Tagged helper call (`@tag ...`) matched solely by tag and slot index.
    Tagged,
    /// Forwarded via a repetition (`$($t),+`), matching `TypeList` or `FirstTarget`.
    Repetition,
    /// Forwarded directly at slot `to_arg`, with the immediate trailing syntax in the call.
    Direct(AfterTarget),
}

/// One delegation from a `macro_rules!` arm to another arm or macro passing a captured parameter.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct RawDelegate {
    pub(crate) from_slot: usize,
    pub(crate) callee_crate: CalleeCrate,
    pub(crate) callee_macro: Box<str>,
    pub(crate) callee_tag: Option<Box<str>>,
    pub(crate) to_slot: usize,
    pub(crate) shape: DelegateShape,
}

/// One arm of a `macro_rules!` definition before fixed-point delegation resolution.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RawArm {
    /// Helper tag when the arm matches `(@tag ...)`, or `None` for a public arm.
    pub(crate) tag: Option<Box<str>>,
    /// How a public arm receives target type(s) at slot `0`, when applicable.
    pub(crate) arg_shape: Option<TargetArgShape>,
    /// Direct `impl Trait for $param` blocks in this arm's expansion, keyed by pattern slot index.
    pub(crate) direct_impls: Box<[(usize, MacroTraitImpl)]>,
    /// Delegated macro calls in this arm's expansion forwarding a parameter slot.
    pub(crate) delegates: Box<[RawDelegate]>,
}

/// Unresolved macro definition extracted purely from a single Rust source file's AST.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RawMacroDef {
    pub(crate) name: Box<str>,
    pub(crate) exported: bool,
    pub(crate) arms: Box<[RawArm]>,
}

impl RawMacroDef {
    /// Whether any arm generates a trait impl or delegates a parameter.
    pub(crate) fn has_signal(&self) -> bool {
        todo!()
    }
}

/// Visibility and crate scope of a [`RawMacroDef`] relative to the Rust file being read.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum MacroScope {
    /// Defined inside the file being read (shadows sibling and dependency macros).
    SameFile,
    /// `#[macro_export]` macro from a sibling file in the same crate.
    CrateExported,
    /// Non-exported macro from a sibling file in the same crate, tagged by its module stem.
    SiblingModule(Box<str>),
    /// `#[macro_export]` macro from a named Cargo dependency crate (or the own crate by name).
    Crate(Box<str>),
}

impl MacroScope {
    /// Crate name substituted for `$crate` when resolving impl trait paths (`"crate"` locally).
    fn dollar_crate_name(&self) -> &str {
        todo!()
    }

    /// Logical crate bucket used when resolving intra-crate (`CalleeCrate::OwnCrate`) delegations.
    fn crate_bucket(&self) -> Option<Box<str>> {
        todo!()
    }
}

/// One `RawMacroDef` tagged with its [`MacroScope`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ScopedMacroDef {
    pub(crate) scope: MacroScope,
    pub(crate) def: RawMacroDef,
}

/// External and sibling-file macro definitions available while reading one Rust source file,
/// paired with a deterministic digest included in the shared `ReadFiles` cache key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MacroEnv {
    defs: Arc<[ScopedMacroDef]>,
    digest: Digest,
}

impl Default for MacroEnv {
    fn default() -> Self {
        todo!()
    }
}

impl MacroEnv {
    /// An empty environment with no external or sibling-file macro rules.
    pub(crate) fn empty() -> Self {
        todo!()
    }

    /// Builds an environment from external and sibling-file `ScopedMacroDef`s with a canonical
    /// digest for cache invalidation.
    pub(crate) fn new(mut defs: Vec<ScopedMacroDef>) -> Self {
        todo!()
    }

    /// Content digest of every external and sibling-file macro rule in this environment.
    pub(crate) fn digest(&self) -> Digest {
        todo!()
    }

    /// Combines this environment with same-file `macro_rules!` definitions extracted from `tree`
    /// and resolves all intra-macro and cross-macro delegations to a fixed point.
    pub(crate) fn resolve_for_file(
        &self,
        src: &str,
        tree: &Tree,
        own_crate: Option<&str>,
    ) -> MacroTable {
        todo!()
    }
}

/// Summary of `macro_invocation` paths present in one Rust file, used to avoid unnecessary
/// dependency scans in uncached `CodeFiles::read_in` calls.
#[derive(Clone, Debug, Default)]
pub(crate) struct CalledMacros {
    /// Whether the file contains at least one `macro_invocation` AST node.
    pub(crate) any: bool,
    /// Whether any call is unqualified (`mac!`) or crate-relative (`crate::`/`self::`/`super::`).
    pub(crate) has_bare_or_local: bool,
    /// Leading path segments of qualified calls (`fair_base::words!` -> `"fair_base"`).
    pub(crate) heads: BTreeSet<Box<str>>,
}

/// Scans `src` for `macro_invocation` paths, fast-pathing away files without `'!'`.
pub(crate) fn scan_called_macros(src: &str, parsing: &Parsing) -> CalledMacros {
    todo!()
}

/// One resolved public macro arm ready to instantiate on matching `macro_invocation` nodes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ResolvedMacro {
    pub(crate) arg_shape: TargetArgShape,
    pub(crate) impls: Box<[MacroTraitImpl]>,
}

/// Resolved macro rules available inside a single Rust file.
#[derive(Clone, Debug, Default)]
pub(crate) struct MacroTable {
    /// Every `macro_rules!` name defined in the current file (including non-impl macros that
    /// shadow sibling/dependency macros).
    same_file_names: BTreeSet<Box<str>>,
    /// Impl-generating macros defined in the current file.
    same_file: BTreeMap<Box<str>, Vec<ResolvedMacro>>,
    /// `#[macro_export]` macros defined in sibling files of the same crate.
    crate_exported: BTreeMap<Box<str>, Vec<ResolvedMacro>>,
    /// Private sibling macros keyed by `(module_stem, macro_name)`.
    sibling_by_mod: BTreeMap<(Box<str>, Box<str>), Vec<ResolvedMacro>>,
    /// Private sibling macros keyed by bare name when unambiguous (only one sibling defines it).
    sibling_bare: BTreeMap<Box<str>, Option<Vec<ResolvedMacro>>>,
    /// Dependency and crate-scoped exported macros keyed by `(crate_name, macro_name)`.
    by_crate: BTreeMap<(Box<str>, Box<str>), Vec<ResolvedMacro>>,
}

/// One instantiated trait impl expansion for a single `macro_invocation` AST node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExpandedTraitImpl {
    /// Target type path segments as written in the macro invocation (for `RefShape::ImplFor`).
    pub(crate) target_path: Vec<String>,
    /// Last identifier segment of the target type (used in the symbol).
    pub(crate) target_name: String,
    /// Trait impl template instantiated for `target_name`.
    pub(crate) trait_impl: MacroTraitImpl,
}

impl MacroTable {
    /// Whether this table holds no resolved trait-impl macro rules.
    pub(crate) fn is_empty(&self) -> bool {
        todo!()
    }

    /// Instantiates matching macro trait impls for a `macro_invocation` node.
    pub(crate) fn expand_call(&self, src: &str, call: Node<'_>) -> Vec<ExpandedTraitImpl> {
        todo!()
    }

    fn lookup(&self, path: &[String], macro_name: &str) -> Vec<&ResolvedMacro> {
        todo!()
    }

    fn lookup_bare(&self, macro_name: &str) -> Vec<&ResolvedMacro> {
        todo!()
    }

    fn lookup_crate_relative(&self, rest: &[String], macro_name: &str) -> Vec<&ResolvedMacro> {
        todo!()
    }
}

/// Extracts every non-test `macro_rules!` definition with trait impls or delegations from `src`.
/// Fast-paths away files that do not contain the literal substring `"macro_rules!"`.
pub(crate) fn extract_defs_from_text(src: &str, parsing: &Parsing) -> Arc<[RawMacroDef]> {
    todo!()
}

/// Extracts non-test `macro_rules!` definitions from `tree`. When `keep_empty` is `true`, retains
/// non-impl `macro_rules!` definitions so same-file macros shadow dependency macros of the same
/// name.
pub(crate) fn extract_defs_from_tree(src: &str, tree: &Tree, keep_empty: bool) -> Vec<RawMacroDef> {
    todo!()
}

fn collect_macro_defs(src: &str, node: Node<'_>, keep_empty: bool, out: &mut Vec<RawMacroDef>) {
    todo!()
}

/// Parses one `macro_definition` AST node into a [`RawMacroDef`].
fn parse_macro_definition(
    src: &str,
    node: Node<'_>,
    exported: bool,
    keep_empty: bool,
) -> Option<RawMacroDef> {
    todo!()
}

/// Parses one `macro_rule` (`left => right`) into a [`RawArm`].
fn parse_macro_rule(src: &str, rule: Node<'_>) -> Option<RawArm> {
    todo!()
}

/// Maps captured metavariable names (`"$ty"`) to their top-level argument slot index.
type SlotMap = BTreeMap<Box<str>, usize>;

/// Parses a `token_tree_pattern` into `(helper_tag, public_arg_shape, var_to_slot)`.
fn parse_arm_pattern(
    src: &str,
    pattern: Node<'_>,
) -> (Option<Box<str>>, Option<TargetArgShape>, SlotMap) {
    todo!()
}

/// Collects each top-level metavariable binding mapped to its `,`/`;`/`:`-separated slot index,
/// aligning helper arm patterns with [`parse_delegate_call`].
fn collect_pattern_slots(src: &str, nodes: &[Node<'_>]) -> SlotMap {
    todo!()
}

/// Classifies the pattern tokens immediately following the leading `$target` binding.
fn parse_after_target_pattern(src: &str, rest: &[Node<'_>]) -> AfterTarget {
    todo!()
}

/// Splits a `token_repetition_pattern` into `(inner_nodes, close_paren_node, tail_nodes)`.
fn rep_pattern_parts<'t>(node: Node<'t>) -> Option<(Vec<Node<'t>>, Node<'t>, Vec<Node<'t>>)> {
    todo!()
}

/// Whether `node` is an optional trailing comma repetition `$(,)?`.
fn is_optional_comma_rep(src: &str, node: Node<'_>) -> bool {
    todo!()
}

/// Extracts `(var, frag)` when a `token_repetition_pattern`'s body holds only one binding.
fn single_binding_in_repetition<'a>(src: &'a str, rep: Node<'_>) -> Option<(&'a str, &'a str)> {
    todo!()
}

/// Recognizes a strict comma-separated list of types: `$($ty:ty),+ $(,)?` or `$($ty:ident),*`.
/// Rejects extra tokens inside the repetition (`$($ty:ty { ... })+`) or non-comma separators.
fn single_type_list_pattern(src: &str, nodes: &[Node<'_>]) -> Option<Box<str>> {
    todo!()
}

fn binding_var_and_frag<'a>(src: &'a str, binding: Node<'_>) -> Option<(&'a str, &'a str)> {
    todo!()
}

fn is_type_fragment(frag: &str) -> bool {
    todo!()
}

/// Splits top-level token nodes by `,`, `;`, or `:` separators (ignoring grouped token trees).
fn split_top_level_slots<'a, 't>(src: &'a str, nodes: &'a [Node<'t>]) -> Vec<&'a [Node<'t>]> {
    todo!()
}

/// Strips enclosing delimiters `( ... )`, `[ ... ]`, or `{ ... }` and comments from a tree node.
fn strip_delimiters<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    todo!()
}

/// Scans an arm's expansion `token_tree` (and nested `{ ... }` / `$( ... )+` groups) for direct
/// `impl Trait for $param { ... }` items and delegated macro invocations.
fn scan_expansion_tree(
    src: &str,
    tree: Node<'_>,
    slots: &SlotMap,
    direct_impls: &mut Vec<(usize, MacroTraitImpl)>,
    delegates: &mut Vec<RawDelegate>,
) {
    todo!()
}

/// Parses `impl [<...>] <TraitPath> for $<param> [where ...] { <members> }` inside flat macro
/// expansion tokens. Returns `None` for inherent, negative, or non-parameter impls.
fn parse_impl_in_tokens(
    src: &str,
    nodes: &[Node<'_>],
    start: usize,
    slots: &SlotMap,
) -> Option<(usize, MacroTraitImpl, usize)> {
    todo!()
}

fn skip_angle_brackets(src: &str, nodes: &[Node<'_>], open_at: usize) -> Option<usize> {
    todo!()
}

struct ParsedTraitPath {
    /// Concrete generic suffix such as `<u8>` (empty when omitted or containing metavariables).
    display_with_generics: Box<str>,
    /// Path segments without generic arguments (preserving `"$crate"` for later substitution).
    segments: Box<[Box<str>]>,
}

/// Extracts normalized trait path segments and optional concrete generic args before `for`.
/// Rejects negative impls (`impl !Send for $ty`), skips `const`/`default` qualifiers, and drops
/// generic argument lists that reference any `$metavariable`.
fn parse_trait_path(src: &str, nodes: &[Node<'_>]) -> Option<ParsedTraitPath> {
    todo!()
}

/// Formats concrete `<...>` generic arguments (for example `<u8>` or `<Foo, Bar>`), returning an
/// empty string if any metavariable or repetition appears inside the brackets.
fn format_concrete_generics(src: &str, nodes: &[Node<'_>]) -> String {
    todo!()
}

fn needs_generic_space(prev: &str, next: &str) -> bool {
    todo!()
}

/// Extracts associated `fn`, `type`, and `const` declarations at item-start positions inside an
/// impl body `{ ... }`, ignoring `*const T` pointers and `<const N: usize>` generic parameters.
fn parse_impl_body_members(src: &str, body_tree: Node<'_>) -> Box<[MacroImplMember]> {
    todo!()
}

fn scan_impl_body_nodes(src: &str, nodes: &[Node<'_>], members: &mut Vec<MacroImplMember>) {
    todo!()
}

/// Attempts to parse `fn <name>`, `type <name>`, `const fn`, or `const <name>:` at `nodes[i]`.
/// Returns `Some((None, 1))` for `const fn` so the next iteration stays at item start and reads
/// `fn`.
fn try_parse_impl_member(
    src: &str,
    nodes: &[Node<'_>],
    i: usize,
) -> Option<(Option<MacroImplMember>, usize)> {
    todo!()
}

/// Parses a delegated macro call `<path>!(<args>)` occurring at `bang_idx` inside an arm expansion.
fn parse_delegate_call(
    src: &str,
    nodes: &[Node<'_>],
    bang_idx: usize,
    call_tree: Node<'_>,
    slots: &SlotMap,
) -> Option<Vec<RawDelegate>> {
    todo!()
}

fn parse_delegate_callee<'a>(
    src: &'a str,
    nodes: &[Node<'_>],
    bang_idx: usize,
) -> Option<(CalleeCrate, &'a str)> {
    todo!()
}

/// Checks whether a delegate call argument slice forwards a captured `$param` (either as its
/// leading token, such as `$err` or `$err($cases)`, or inside a `$($t),+` repetition).
fn forwarded_slot_in_slice(
    src: &str,
    slice: &[Node<'_>],
    slots: &SlotMap,
) -> Option<(usize, bool)> {
    todo!()
}

/// Infers the [`AfterTarget`] shape immediately following the forwarded metavariable in `body`.
fn delegate_after_target(src: &str, body: &[Node<'_>], slice: &[Node<'_>]) -> AfterTarget {
    todo!()
}

/// Identifies one specific arm within `defs` so sibling public arms never conflate their impls.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ArmRef {
    def: usize,
    arm: usize,
    slot: usize,
}

/// Resolves direct trait impls and delegations across all scoped macro definitions into a
/// [`MacroTable`].
fn resolve_table(defs: &[ScopedMacroDef], same_file_names: BTreeSet<Box<str>>) -> MacroTable {
    todo!()
}

fn propagate_delegations(
    defs: &[ScopedMacroDef],
    impls_by_arm: &mut BTreeMap<ArmRef, BTreeSet<MacroTraitImpl>>,
) {
    todo!()
}

fn collect_callee_impls(
    defs: &[ScopedMacroDef],
    impls_by_arm: &BTreeMap<ArmRef, BTreeSet<MacroTraitImpl>>,
    target_bucket: Option<&str>,
    del: &RawDelegate,
) -> Vec<MacroTraitImpl> {
    todo!()
}

fn delegate_matches_arm(del: &RawDelegate, arm: &RawArm) -> bool {
    todo!()
}

fn after_target_compatible(arm: &AfterTarget, call: &AfterTarget) -> bool {
    todo!()
}

fn build_macro_table(
    defs: &[ScopedMacroDef],
    impls_by_arm: &BTreeMap<ArmRef, BTreeSet<MacroTraitImpl>>,
    same_file_names: BTreeSet<Box<str>>,
) -> MacroTable {
    todo!()
}

fn insert_resolved_macro(
    table: &mut MacroTable,
    scoped: &ScopedMacroDef,
    resolved: Vec<ResolvedMacro>,
) {
    todo!()
}

fn extend_dedup(dst: &mut Vec<ResolvedMacro>, extra: Vec<ResolvedMacro>) {
    todo!()
}

/// Replaces any `"$crate"` segment in `raw.trait_path` with `dollar_crate` (the defining crate's
/// name, or `"crate"` for local macros) and formats the resolved `trait_name` with any concrete
/// generic suffix retained.
fn substitute_dollar_crate(raw: &MacroTraitImpl, dollar_crate: &str) -> MacroTraitImpl {
    todo!()
}

/// Extracts the path segments of a `macro_invocation`'s `macro` field (`fair_base::words` ->
/// `["fair_base", "words"]`).
fn macro_path_segments(src: &str, node: Node<'_>) -> Vec<String> {
    todo!()
}

fn collect_path_segments(src: &str, node: Node<'_>, out: &mut Vec<String>) {
    todo!()
}

/// Extracts target `(path_segments, last_ident_name)` pairs from a `macro_invocation`'s argument
/// `token_tree` according to `shape`.
fn extract_invocation_targets(
    src: &str,
    arg_tree: Node<'_>,
    shape: &TargetArgShape,
) -> Vec<(Vec<String>, String)> {
    todo!()
}

fn matches_after_target(src: &str, rest: &[Node<'_>], expected: &AfterTarget) -> bool {
    todo!()
}

/// Extracts valid type paths from a comma-separated `TypeList` invocation, skipping non-path
/// entries such as `()`, `&str`, or `[u8; 4]` instead of aborting the whole list.
fn extract_type_list_targets(src: &str, nodes: &[Node<'_>]) -> Vec<(Vec<String>, String)> {
    todo!()
}

/// Reads a Rust type path `[::] ident (:: ident)*` starting at `nodes[start]`. Rejects keywords,
/// helper `@tag` prefixes, literals, and nested groups.
fn read_type_path_at(
    src: &str,
    nodes: &[Node<'_>],
    start: usize,
) -> Option<(Vec<String>, String, usize)> {
    todo!()
}

fn is_ident_word(tok: &str) -> bool {
    todo!()
}

fn is_rust_keyword(tok: &str) -> bool {
    todo!()
}

fn is_disallowed_target_keyword(tok: &str) -> bool {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use fair_base::{BlobId, Cell, Files, RepoDir, RepoPath, Sink, Unreadable};

    use crate::{Blobs, CodeFiles, CodeLanguage, ReadFiles};

    const REAL_FAIR_BASE_WORDS: &str =
        include_str!("../../../tests/fixtures/fair_base_words.rs.txt");

    #[derive(Clone)]
    struct MemBlobs(BTreeMap<RepoPath, String>);

    impl MemBlobs {
        fn of(entries: &[(&str, &str)]) -> Arc<Self> {
            todo!()
        }
    }

    impl Files for MemBlobs {
        fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
            todo!()
        }

        fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
            todo!()
        }

        fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
            todo!()
        }

        fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
            todo!()
        }
    }

    impl Blobs for MemBlobs {
        fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
            todo!()
        }
    }

    fn with_single(src: &str, check: impl FnOnce(&crate::ReadFile)) {
        todo!()
    }

    #[test]
    fn real_fair_base_words_error_typed_text_and_citation_sum_expand_generically() {
        todo!()
    }

    #[test]
    fn impl_body_ignores_const_pointers_and_const_generics_while_keeping_assoc_consts() {
        todo!()
    }

    #[test]
    fn concrete_generic_traits_negative_impls_and_const_default_qualifiers() {
        todo!()
    }

    #[test]
    fn multi_arm_macros_do_not_bleed_impls_and_non_impl_arms_stay_quiet() {
        todo!()
    }

    #[test]
    fn type_list_skips_unit_and_non_path_types_and_rejects_non_comma_repetitions() {
        todo!()
    }

    #[test]
    fn helper_delegation_aligns_slots_past_literals_handles_cycles_and_dollar_crate_locally() {
        todo!()
    }

    #[test]
    fn inner_cfg_test_and_local_shadowing_prevent_false_expansions() {
        todo!()
    }

    #[test]
    fn shared_cache_invalidates_on_dep_macro_edit_and_workspace_inherited_deps_and_read_in_work() {
        todo!()
    }

    #[test]
    fn relaxed_trait_path_lookup_applies_only_to_macro_generated_impls() {
        todo!()
    }
}
