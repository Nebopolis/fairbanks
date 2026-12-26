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
        self.arms
            .iter()
            .any(|arm| !arm.direct_impls.is_empty() || !arm.delegates.is_empty())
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
        match self {
            MacroScope::Crate(name) => name,
            MacroScope::SameFile | MacroScope::CrateExported | MacroScope::SiblingModule(_) => {
                "crate"
            }
        }
    }

    /// Logical crate bucket used when resolving intra-crate (`CalleeCrate::OwnCrate`) delegations.
    fn crate_bucket(&self) -> Option<Box<str>> {
        match self {
            MacroScope::Crate(name) => Some(name.clone()),
            MacroScope::SameFile | MacroScope::CrateExported | MacroScope::SiblingModule(_) => None,
        }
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
        Self::empty()
    }
}

impl MacroEnv {
    /// An empty environment with no external or sibling-file macro rules.
    pub(crate) fn empty() -> Self {
        Self {
            defs: Arc::from([]),
            digest: Digest::of(b"macro-env-v2:empty"),
        }
    }

    /// Builds an environment from external and sibling-file `ScopedMacroDef`s with a canonical
    /// digest for cache invalidation.
    pub(crate) fn new(mut defs: Vec<ScopedMacroDef>) -> Self {
        if defs.is_empty() {
            return Self::empty();
        }
        defs.sort();
        defs.dedup();
        let mut buf = String::from("macro-env-v2\n");
        for scoped in &defs {
            let _ = writeln!(buf, "{scoped:?}");
        }
        let digest = Digest::of(buf.as_bytes());
        Self {
            defs: defs.into(),
            digest,
        }
    }

    /// Content digest of every external and sibling-file macro rule in this environment.
    pub(crate) fn digest(&self) -> Digest {
        self.digest
    }

    /// Combines this environment with same-file `macro_rules!` definitions extracted from `tree`
    /// and resolves all intra-macro and cross-macro delegations to a fixed point.
    pub(crate) fn resolve_for_file(
        &self,
        src: &str,
        tree: &Tree,
        own_crate: Option<&str>,
    ) -> MacroTable {
        let local_defs = extract_defs_from_tree(src, tree, true);
        if self.defs.is_empty() && local_defs.is_empty() {
            return MacroTable::default();
        }
        let mut same_file_names = BTreeSet::new();
        let mut combined: Vec<ScopedMacroDef> =
            Vec::with_capacity(self.defs.len() + local_defs.len());
        combined.extend(self.defs.iter().cloned());
        for def in local_defs {
            same_file_names.insert(def.name.clone());
            if def.has_signal() {
                if def.exported
                    && let Some(krate) = own_crate
                {
                    combined.push(ScopedMacroDef {
                        scope: MacroScope::Crate(krate.into()),
                        def: def.clone(),
                    });
                }
                combined.push(ScopedMacroDef {
                    scope: MacroScope::SameFile,
                    def,
                });
            }
        }
        resolve_table(&combined, same_file_names)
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
    if !src.contains('!') {
        return CalledMacros::default();
    }
    let Some(tree) = parsing.rust(src) else {
        return CalledMacros::default();
    };
    let mut out = CalledMacros::default();
    walk(tree.root_node(), |node| {
        if node.kind() != "macro_invocation" {
            return true;
        }
        let Some(macro_node) = node.child_by_field_name("macro") else {
            return true;
        };
        let segs = macro_path_segments(src, macro_node);
        match segs.as_slice() {
            [] => {}
            [_] => {
                out.any = true;
                out.has_bare_or_local = true;
            }
            [head, ..] if matches!(head.as_str(), "crate" | "self" | "super") => {
                out.any = true;
                out.has_bare_or_local = true;
            }
            [head, ..] => {
                out.any = true;
                out.heads.insert(head.as_str().into());
            }
        }
        true
    });
    out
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
        self.same_file.is_empty()
            && self.crate_exported.is_empty()
            && self.sibling_by_mod.is_empty()
            && self.by_crate.is_empty()
    }

    /// Instantiates matching macro trait impls for a `macro_invocation` node.
    pub(crate) fn expand_call(&self, src: &str, call: Node<'_>) -> Vec<ExpandedTraitImpl> {
        if self.is_empty() {
            return Vec::new();
        }
        let Some(macro_node) = call.child_by_field_name("macro") else {
            return Vec::new();
        };
        let path = macro_path_segments(src, macro_node);
        let Some(macro_name) = path.last().map(String::as_str) else {
            return Vec::new();
        };
        let rules = self.lookup(&path, macro_name);
        if rules.is_empty() {
            return Vec::new();
        }
        let Some(arg_tree) = children(call)
            .into_iter()
            .rev()
            .find(|child| child.kind() == "token_tree")
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut seen: BTreeSet<(String, Box<str>)> = BTreeSet::new();
        for rule in rules {
            let targets = extract_invocation_targets(src, arg_tree, &rule.arg_shape);
            for (target_path, target_name) in targets {
                for trait_impl in &rule.impls {
                    if seen.insert((target_name.clone(), trait_impl.trait_name.clone())) {
                        out.push(ExpandedTraitImpl {
                            target_path: target_path.clone(),
                            target_name: target_name.clone(),
                            trait_impl: trait_impl.clone(),
                        });
                    }
                }
            }
        }
        out
    }

    fn lookup(&self, path: &[String], macro_name: &str) -> Vec<&ResolvedMacro> {
        match path {
            [] => Vec::new(),
            [_bare] => self.lookup_bare(macro_name),
            [head, rest @ ..] if matches!(head.as_str(), "crate" | "self" | "super") => {
                self.lookup_crate_relative(rest, macro_name)
            }
            [head, ..] => {
                if let Some(rules) = self
                    .by_crate
                    .get(&(head.as_str().into(), macro_name.into()))
                {
                    return rules.iter().collect();
                }
                self.sibling_by_mod
                    .get(&(head.as_str().into(), macro_name.into()))
                    .map_or_else(Vec::new, |rules| rules.iter().collect())
            }
        }
    }

    fn lookup_bare(&self, macro_name: &str) -> Vec<&ResolvedMacro> {
        if self.same_file_names.contains(macro_name) {
            return self
                .same_file
                .get(macro_name)
                .map_or_else(Vec::new, |rules| rules.iter().collect());
        }
        if let Some(rules) = self.crate_exported.get(macro_name) {
            return rules.iter().collect();
        }
        let dep_matches: Vec<&Vec<ResolvedMacro>> = self
            .by_crate
            .iter()
            .filter(|((_, name), _)| &**name == macro_name)
            .map(|(_, rules)| rules)
            .collect();
        if dep_matches.len() == 1 {
            return dep_matches[0].iter().collect();
        }
        if dep_matches.len() > 1 {
            return Vec::new();
        }
        self.sibling_bare
            .get(macro_name)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |rules| rules.iter().collect())
    }

    fn lookup_crate_relative(&self, rest: &[String], macro_name: &str) -> Vec<&ResolvedMacro> {
        if rest.len() >= 2 {
            let mod_stem = &rest[rest.len() - 2];
            if let Some(rules) = self
                .sibling_by_mod
                .get(&(mod_stem.as_str().into(), macro_name.into()))
            {
                return rules.iter().collect();
            }
        }
        if self.same_file_names.contains(macro_name) {
            return self
                .same_file
                .get(macro_name)
                .map_or_else(Vec::new, |rules| rules.iter().collect());
        }
        if let Some(rules) = self.crate_exported.get(macro_name) {
            return rules.iter().collect();
        }
        self.sibling_bare
            .get(macro_name)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |rules| rules.iter().collect())
    }
}

/// Extracts every non-test `macro_rules!` definition with trait impls or delegations from `src`.
/// Fast-paths away files that do not contain the literal substring `"macro_rules!"`.
pub(crate) fn extract_defs_from_text(src: &str, parsing: &Parsing) -> Arc<[RawMacroDef]> {
    if !src.contains("macro_rules!") {
        return Arc::from([]);
    }
    let Some(tree) = parsing.rust(src) else {
        return Arc::from([]);
    };
    extract_defs_from_tree(src, &tree, false).into()
}

/// Extracts non-test `macro_rules!` definitions from `tree`. When `keep_empty` is `true`, retains
/// non-impl `macro_rules!` definitions so same-file macros shadow dependency macros of the same
/// name.
pub(crate) fn extract_defs_from_tree(src: &str, tree: &Tree, keep_empty: bool) -> Vec<RawMacroDef> {
    if !src.contains("macro_rules!") {
        return Vec::new();
    }
    let root = tree.root_node();
    if inner_cfg_test(src, root) {
        return Vec::new();
    }
    let mut out = Vec::new();
    collect_macro_defs(src, root, keep_empty, &mut out);
    out
}

fn collect_macro_defs(src: &str, node: Node<'_>, keep_empty: bool, out: &mut Vec<RawMacroDef>) {
    let attrs = Attrs::before(src, node);
    if attrs.cfg_test() {
        return;
    }
    if node.kind() == "macro_definition" {
        if let Some(def) = parse_macro_definition(src, node, attrs.has("macro_export"), keep_empty)
        {
            out.push(def);
        }
        return;
    }
    for child in children(node) {
        match child.kind() {
            "mod_item" => {
                if let Some(body) = child.child_by_field_name("body")
                    && !Attrs::before(src, child).cfg_test()
                    && !inner_cfg_test(src, body)
                {
                    collect_macro_defs(src, body, keep_empty, out);
                }
            }
            "macro_definition" | "declaration_list" => {
                collect_macro_defs(src, child, keep_empty, out);
            }
            _ => {}
        }
    }
}

/// Parses one `macro_definition` AST node into a [`RawMacroDef`].
fn parse_macro_definition(
    src: &str,
    node: Node<'_>,
    exported: bool,
    keep_empty: bool,
) -> Option<RawMacroDef> {
    let name = text(src, node.child_by_field_name("name")?);
    if name.is_empty() {
        return None;
    }
    let mut arms = Vec::new();
    for child in children(node) {
        if child.kind() == "macro_rule"
            && let Some(arm) = parse_macro_rule(src, child)
        {
            arms.push(arm);
        }
    }
    let def = RawMacroDef {
        name: name.into(),
        exported,
        arms: arms.into_boxed_slice(),
    };
    (keep_empty || def.has_signal()).then_some(def)
}

/// Parses one `macro_rule` (`left => right`) into a [`RawArm`].
fn parse_macro_rule(src: &str, rule: Node<'_>) -> Option<RawArm> {
    let left = rule.child_by_field_name("left")?;
    let right = rule.child_by_field_name("right")?;
    let (tag, arg_shape, slot_map) = parse_arm_pattern(src, left);
    if slot_map.is_empty() {
        return None;
    }
    let mut direct_impls = Vec::new();
    let mut delegates = Vec::new();
    scan_expansion_tree(src, right, &slot_map, &mut direct_impls, &mut delegates);
    direct_impls.sort();
    direct_impls.dedup();
    delegates.sort();
    delegates.dedup();
    if direct_impls.is_empty() && delegates.is_empty() {
        return None;
    }
    Some(RawArm {
        tag,
        arg_shape,
        direct_impls: direct_impls.into_boxed_slice(),
        delegates: delegates.into_boxed_slice(),
    })
}

/// Maps captured metavariable names (`"$ty"`) to their top-level argument slot index.
type SlotMap = BTreeMap<Box<str>, usize>;

/// Parses a `token_tree_pattern` into `(helper_tag, public_arg_shape, var_to_slot)`.
fn parse_arm_pattern(
    src: &str,
    pattern: Node<'_>,
) -> (Option<Box<str>>, Option<TargetArgShape>, SlotMap) {
    let inner = strip_delimiters(pattern);
    if inner.is_empty() {
        return (None, None, BTreeMap::new());
    }
    let mut idx = 0;
    let tag = if text(src, inner[0]) == "@" {
        let Some(tag_node) = inner.get(1) else {
            return (None, None, BTreeMap::new());
        };
        let tag_text = text(src, *tag_node);
        if !is_ident_word(tag_text) {
            return (None, None, BTreeMap::new());
        }
        idx = 2;
        Some(Box::<str>::from(tag_text))
    } else {
        None
    };

    let body = &inner[idx..];
    if tag.is_none()
        && let Some(var) = single_type_list_pattern(src, body)
    {
        let mut slots = BTreeMap::new();
        slots.insert(var, 0);
        return (None, Some(TargetArgShape::TypeList), slots);
    }

    let slots = collect_pattern_slots(src, body);
    let arg_shape = if tag.is_none()
        && let Some(first) = body.first()
        && first.kind() == "token_binding_pattern"
        && binding_var_and_frag(src, *first).is_some_and(|(_, frag)| is_type_fragment(frag))
    {
        Some(TargetArgShape::FirstTarget(parse_after_target_pattern(
            src,
            &body[1..],
        )))
    } else {
        None
    };
    (tag, arg_shape, slots)
}

/// Collects each top-level metavariable binding mapped to its `,`/`;`/`:`-separated slot index,
/// aligning helper arm patterns with [`parse_delegate_call`].
fn collect_pattern_slots(src: &str, nodes: &[Node<'_>]) -> SlotMap {
    let mut slots = BTreeMap::new();
    for (slot_idx, slice) in split_top_level_slots(src, nodes).into_iter().enumerate() {
        if let Some(first) = slice.first() {
            if first.kind() == "token_binding_pattern"
                && let Some((var, _)) = binding_var_and_frag(src, *first)
            {
                slots.entry(var.into()).or_insert(slot_idx);
            } else if first.kind() == "token_repetition_pattern"
                && let Some((var, _)) = single_binding_in_repetition(src, *first)
            {
                slots.entry(var.into()).or_insert(slot_idx);
            }
        }
    }
    slots
}

/// Classifies the pattern tokens immediately following the leading `$target` binding.
fn parse_after_target_pattern(src: &str, rest: &[Node<'_>]) -> AfterTarget {
    if rest.is_empty() || rest.iter().all(|n| is_optional_comma_rep(src, *n)) {
        return AfterTarget::End;
    }
    let first = rest[0];
    match first.kind() {
        "token_tree_pattern" => {
            if let Some(ch) = text(src, first).chars().next()
                && matches!(ch, '(' | '[' | '{')
            {
                return AfterTarget::Delim(ch);
            }
            AfterTarget::Any
        }
        "token_binding_pattern" | "token_repetition_pattern" => AfterTarget::Any,
        _ => {
            let mut lits = Vec::new();
            for &node in rest {
                if matches!(
                    node.kind(),
                    "token_tree_pattern" | "token_binding_pattern" | "token_repetition_pattern"
                ) {
                    break;
                }
                lits.push(Box::<str>::from(text(src, node)));
            }
            if lits.is_empty() {
                AfterTarget::Any
            } else {
                AfterTarget::Tokens(lits.into_boxed_slice())
            }
        }
    }
}

/// Splits a `token_repetition_pattern` into `(inner_nodes, close_paren_node, tail_nodes)`.
fn rep_pattern_parts<'t>(node: Node<'t>) -> Option<(Vec<Node<'t>>, Node<'t>, Vec<Node<'t>>)> {
    let kids: Vec<Node<'t>> = children(node)
        .into_iter()
        .filter(|n| !is_comment(n.kind()))
        .collect();
    let open = kids.iter().position(|n| matches!(n.kind(), "(" | "$("))?;
    let close = kids.iter().rposition(|n| n.kind() == ")")?;
    if close <= open {
        return None;
    }
    Some((
        kids[open + 1..close].to_vec(),
        kids[close],
        kids[close + 1..].to_vec(),
    ))
}

/// Whether `node` is an optional trailing comma repetition `$(,)?`.
fn is_optional_comma_rep(src: &str, node: Node<'_>) -> bool {
    if node.kind() != "token_repetition_pattern" {
        return false;
    }
    let Some((inner, close, tail)) = rep_pattern_parts(node) else {
        return false;
    };
    let Some(&quant) = tail.last() else {
        return false;
    };
    inner.len() == 1
        && text(src, inner[0]) == ","
        && text(src, quant) == "?"
        && src[close.end_byte()..quant.start_byte()].trim().is_empty()
}

/// Extracts `(var, frag)` when a `token_repetition_pattern`'s body holds only one binding.
fn single_binding_in_repetition<'a>(src: &'a str, rep: Node<'_>) -> Option<(&'a str, &'a str)> {
    let (inner, _, _) = rep_pattern_parts(rep)?;
    if inner.len() != 1 || inner[0].kind() != "token_binding_pattern" {
        return None;
    }
    binding_var_and_frag(src, inner[0])
}

/// Recognizes a strict comma-separated list of types: `$($ty:ty),+ $(,)?` or `$($ty:ident),*`.
/// Rejects extra tokens inside the repetition (`$($ty:ty { ... })+`) or non-comma separators.
fn single_type_list_pattern(src: &str, nodes: &[Node<'_>]) -> Option<Box<str>> {
    let first = *nodes.first()?;
    if first.kind() != "token_repetition_pattern" {
        return None;
    }
    if !nodes[1..].iter().all(|n| is_optional_comma_rep(src, *n)) {
        return None;
    }
    let (inner, close, tail) = rep_pattern_parts(first)?;
    if inner.len() != 1 || inner[0].kind() != "token_binding_pattern" {
        return None;
    }
    let quant = *tail.last()?;
    if !matches!(text(src, quant), "+" | "*") {
        return None;
    }
    if src[close.end_byte()..quant.start_byte()].trim() != "," {
        return None;
    }
    let (var, frag) = binding_var_and_frag(src, inner[0])?;
    is_type_fragment(frag).then(|| var.into())
}

fn binding_var_and_frag<'a>(src: &'a str, binding: Node<'_>) -> Option<(&'a str, &'a str)> {
    let name = text(src, binding.child_by_field_name("name")?);
    let frag = text(src, binding.child_by_field_name("type")?);
    (!name.is_empty() && !frag.is_empty()).then_some((name, frag))
}

fn is_type_fragment(frag: &str) -> bool {
    matches!(frag, "ty" | "ident" | "path")
}

/// Splits top-level token nodes by `,`, `;`, or `:` separators (ignoring grouped token trees).
fn split_top_level_slots<'a, 't>(src: &'a str, nodes: &'a [Node<'t>]) -> Vec<&'a [Node<'t>]> {
    let mut out = Vec::new();
    let mut start = 0;
    for (pos, node) in nodes.iter().enumerate() {
        if !matches!(node.kind(), "token_tree" | "token_tree_pattern")
            && matches!(text(src, *node), "," | ";" | ":")
        {
            out.push(&nodes[start..pos]);
            start = pos + 1;
        }
    }
    out.push(&nodes[start..]);
    out
}

/// Strips enclosing delimiters `( ... )`, `[ ... ]`, or `{ ... }` and comments from a tree node.
fn strip_delimiters<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let kids: Vec<Node<'t>> = children(node)
        .into_iter()
        .filter(|n| !is_comment(n.kind()))
        .collect();
    if kids.len() >= 2
        && matches!(kids[0].kind(), "(" | "[" | "{")
        && matches!(kids[kids.len() - 1].kind(), ")" | "]" | "}")
    {
        kids[1..kids.len() - 1].to_vec()
    } else {
        kids
    }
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
    let nodes = strip_delimiters(tree);
    let mut i = 0;
    while i < nodes.len() {
        let node = nodes[i];
        if node.kind() == "token_tree" || node.kind() == "token_repetition" {
            scan_expansion_tree(src, node, slots, direct_impls, delegates);
            i += 1;
            continue;
        }
        let tok = text(src, node);
        if tok == "impl"
            && let Some((slot_idx, trait_impl, next_i)) =
                parse_impl_in_tokens(src, &nodes, i, slots)
        {
            direct_impls.push((slot_idx, trait_impl));
            i = next_i;
            continue;
        }
        if tok == "!"
            && i > 0
            && let Some(call_tree) = nodes
                .get(i + 1)
                .copied()
                .filter(|n| n.kind() == "token_tree")
            && let Some(found) = parse_delegate_call(src, &nodes, i, call_tree, slots)
        {
            delegates.extend(found);
            i += 2;
            continue;
        }
        i += 1;
    }
}

/// Parses `impl [<...>] <TraitPath> for $<param> [where ...] { <members> }` inside flat macro
/// expansion tokens. Returns `None` for inherent, negative, or non-parameter impls.
fn parse_impl_in_tokens(
    src: &str,
    nodes: &[Node<'_>],
    start: usize,
    slots: &SlotMap,
) -> Option<(usize, MacroTraitImpl, usize)> {
    let mut i = start + 1;
    if nodes.get(i).is_some_and(|n| text(src, *n) == "<") {
        i = skip_angle_brackets(src, nodes, i)?;
    }
    let trait_start = i;
    let mut depth = 0_i32;
    let mut for_pos = None;
    while i < nodes.len() {
        let node = nodes[i];
        if node.kind() == "token_tree" {
            if opens(node, "{") && depth == 0 {
                return None;
            }
            i += 1;
            continue;
        }
        match text(src, node) {
            "<" => depth += 1,
            ">" => depth -= 1,
            ">>" => depth -= 2,
            ";" | "where" if depth == 0 => return None,
            "for" if depth == 0 => {
                for_pos = Some(i);
                break;
            }
            _ => {}
        }
        i += 1;
    }
    let for_pos = for_pos?;
    let parsed_trait = parse_trait_path(src, &nodes[trait_start..for_pos])?;

    let target_pos = for_pos + 1;
    let target_node = *nodes.get(target_pos)?;
    if target_node.kind() != "metavariable" {
        return None;
    }
    let slot_idx = *slots.get(text(src, target_node))?;

    let mut body_idx = target_pos + 1;
    while body_idx < nodes.len() {
        let n = nodes[body_idx];
        if n.kind() == "token_tree" && opens(n, "{") {
            let members = parse_impl_body_members(src, n);
            return Some((
                slot_idx,
                MacroTraitImpl {
                    trait_name: parsed_trait.display_with_generics,
                    trait_path: parsed_trait.segments,
                    members,
                },
                body_idx + 1,
            ));
        }
        if n.kind() != "token_tree" && text(src, n) == ";" {
            return None;
        }
        body_idx += 1;
    }
    None
}

fn skip_angle_brackets(src: &str, nodes: &[Node<'_>], open_at: usize) -> Option<usize> {
    let mut depth = 0_i32;
    let mut i = open_at;
    while i < nodes.len() {
        let n = nodes[i];
        if n.kind() != "token_tree" {
            match text(src, n) {
                "<" => depth += 1,
                ">" => depth -= 1,
                ">>" => depth -= 2,
                _ => {}
            }
            if depth <= 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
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
    let mut i = 0;
    while i < nodes.len() && matches!(text(src, nodes[i]), "const" | "default") {
        i += 1;
    }
    let mut segments: Vec<Box<str>> = Vec::new();
    let mut generic_suffix = String::new();
    while i < nodes.len() {
        let n = nodes[i];
        if n.kind() == "token_tree" {
            i += 1;
            continue;
        }
        let tok = text(src, n);
        match tok {
            "!" => return None,
            "::" => i += 1,
            "<" => {
                let end = skip_angle_brackets(src, nodes, i)?;
                generic_suffix = format_concrete_generics(src, &nodes[i..end]);
                i = end;
            }
            "$" if nodes.get(i + 1).is_some_and(|m| text(src, *m) == "crate") => {
                segments.push("$crate".into());
                generic_suffix.clear();
                i += 2;
            }
            _ if tok == "$crate" || is_ident_word(tok) => {
                segments.push(tok.into());
                generic_suffix.clear();
                i += 1;
            }
            _ if tok.starts_with('$') => return None,
            _ => i += 1,
        }
    }
    let last = segments.last()?;
    if &**last == "$crate" || last.starts_with('$') {
        return None;
    }
    Some(ParsedTraitPath {
        display_with_generics: generic_suffix.into_boxed_str(),
        segments: segments.into_boxed_slice(),
    })
}

/// Formats concrete `<...>` generic arguments (for example `<u8>` or `<Foo, Bar>`), returning an
/// empty string if any metavariable or repetition appears inside the brackets.
fn format_concrete_generics(src: &str, nodes: &[Node<'_>]) -> String {
    if nodes.is_empty() {
        return String::new();
    }
    let mut has_meta = false;
    for &node in nodes {
        walk(node, |child| {
            if child.kind() == "metavariable"
                || child.kind() == "token_repetition"
                || text(src, child).starts_with('$')
            {
                has_meta = true;
                return false;
            }
            true
        });
    }
    if has_meta {
        return String::new();
    }
    let mut out = String::new();
    let mut prev: Option<&str> = None;
    for &node in nodes {
        let tok = text(src, node);
        if let Some(p) = prev
            && needs_generic_space(p, tok)
        {
            out.push(' ');
        }
        out.push_str(tok);
        prev = Some(tok);
    }
    out
}

fn needs_generic_space(prev: &str, next: &str) -> bool {
    if matches!(prev, "<" | "::" | "&" | "(" | "[") {
        return false;
    }
    if matches!(next, ">" | ">>" | "," | "::" | ")" | "]" | "<") {
        return false;
    }
    true
}

/// Extracts associated `fn`, `type`, and `const` declarations at item-start positions inside an
/// impl body `{ ... }`, ignoring `*const T` pointers and `<const N: usize>` generic parameters.
fn parse_impl_body_members(src: &str, body_tree: Node<'_>) -> Box<[MacroImplMember]> {
    let mut members = Vec::new();
    scan_impl_body_nodes(src, &strip_delimiters(body_tree), &mut members);
    members.sort();
    members.dedup();
    members.into_boxed_slice()
}

fn scan_impl_body_nodes(src: &str, nodes: &[Node<'_>], members: &mut Vec<MacroImplMember>) {
    let mut at_item_start = true;
    let mut i = 0;
    while i < nodes.len() {
        let n = nodes[i];
        if n.kind() == "token_repetition" {
            if at_item_start {
                scan_impl_body_nodes(src, &strip_delimiters(n), members);
            }
            i += 1;
            continue;
        }
        if n.kind() == "token_tree" {
            if opens(n, "{") {
                at_item_start = true;
            } else if !(opens(n, "[") || opens(n, "(")) {
                at_item_start = false;
            }
            i += 1;
            continue;
        }
        let tok = text(src, n);
        if tok == ";" {
            at_item_start = true;
            i += 1;
            continue;
        }
        if !at_item_start {
            i += 1;
            continue;
        }
        if matches!(tok, "#" | "pub" | "default" | "async" | "unsafe" | "extern")
            || is_literal(n.kind())
        {
            i += 1;
            continue;
        }
        if let Some((member, advance)) = try_parse_impl_member(src, nodes, i) {
            if let Some(m) = member {
                members.push(m);
            }
            at_item_start = advance == 1;
            i += advance;
            continue;
        }
        at_item_start = false;
        i += 1;
    }
}

/// Attempts to parse `fn <name>`, `type <name>`, `const fn`, or `const <name>:` at `nodes[i]`.
/// Returns `Some((None, 1))` for `const fn` so the next iteration stays at item start and reads
/// `fn`.
fn try_parse_impl_member(
    src: &str,
    nodes: &[Node<'_>],
    i: usize,
) -> Option<(Option<MacroImplMember>, usize)> {
    let tok = text(src, nodes[i]);
    if tok == "const" && nodes.get(i + 1).is_some_and(|m| text(src, *m) == "fn") {
        return Some((None, 1));
    }
    let kind = match tok {
        "fn" => ItemKind::METHOD,
        "type" => ItemKind::TYPE_ALIAS,
        "const" => ItemKind::CONST,
        _ => return None,
    };
    let name_node = *nodes.get(i + 1)?;
    if matches!(name_node.kind(), "token_tree" | "metavariable") {
        return None;
    }
    let name = text(src, name_node);
    if !is_ident_word(name) || is_rust_keyword(name) {
        return None;
    }
    if kind == ItemKind::CONST && nodes.get(i + 2).is_none_or(|m| text(src, *m) != ":") {
        return None;
    }
    Some((
        Some(MacroImplMember {
            name: name.into(),
            kind,
        }),
        2,
    ))
}

/// Parses a delegated macro call `<path>!(<args>)` occurring at `bang_idx` inside an arm expansion.
fn parse_delegate_call(
    src: &str,
    nodes: &[Node<'_>],
    bang_idx: usize,
    call_tree: Node<'_>,
    slots: &SlotMap,
) -> Option<Vec<RawDelegate>> {
    let (callee_crate, callee_macro) = parse_delegate_callee(src, nodes, bang_idx)?;
    let inner = strip_delimiters(call_tree);
    if inner.is_empty() {
        return None;
    }
    let (callee_tag, idx) = if text(src, inner[0]) == "@" {
        let tag = text(src, *inner.get(1)?);
        if !is_ident_word(tag) {
            return None;
        }
        (Some(Box::<str>::from(tag)), 2)
    } else {
        (None, 0)
    };
    let body = &inner[idx..];
    let mut out = Vec::new();
    for (slot_idx, slice) in split_top_level_slots(src, body).into_iter().enumerate() {
        if let Some((from_slot, is_rep)) = forwarded_slot_in_slice(src, slice, slots) {
            let shape = if callee_tag.is_some() {
                DelegateShape::Tagged
            } else if is_rep {
                DelegateShape::Repetition
            } else {
                DelegateShape::Direct(delegate_after_target(src, body, slice))
            };
            out.push(RawDelegate {
                from_slot,
                callee_crate: callee_crate.clone(),
                callee_macro: callee_macro.into(),
                callee_tag: callee_tag.clone(),
                to_slot: slot_idx,
                shape,
            });
        }
    }
    (!out.is_empty()).then_some(out)
}

fn parse_delegate_callee<'a>(
    src: &'a str,
    nodes: &[Node<'_>],
    bang_idx: usize,
) -> Option<(CalleeCrate, &'a str)> {
    let mut segs = Vec::new();
    let mut k = bang_idx;
    while k > 0 {
        let prev = nodes[k - 1];
        if prev.kind() == "token_tree" || prev.kind() == "token_repetition" {
            break;
        }
        let tok = text(src, prev);
        if tok == "::" {
            k -= 1;
            continue;
        }
        if tok == "$crate" || is_ident_word(tok) {
            segs.push(tok);
            k -= 1;
            if k == 0 || text(src, nodes[k - 1]) != "::" {
                break;
            }
        } else {
            break;
        }
    }
    segs.reverse();
    let callee_macro = *segs.last()?;
    if callee_macro == "$crate" || is_rust_keyword(callee_macro) {
        return None;
    }
    let callee_crate = match segs.as_slice() {
        [_] | ["$crate" | "crate" | "self" | "super", ..] => CalleeCrate::OwnCrate,
        [first, ..] => CalleeCrate::Named((*first).into()),
        [] => return None,
    };
    Some((callee_crate, callee_macro))
}

/// Checks whether a delegate call argument slice forwards a captured `$param` (either as its
/// leading token, such as `$err` or `$err($cases)`, or inside a `$($t),+` repetition).
fn forwarded_slot_in_slice(
    src: &str,
    slice: &[Node<'_>],
    slots: &SlotMap,
) -> Option<(usize, bool)> {
    let first = *slice.first()?;
    if first.kind() == "metavariable" {
        return slots.get(text(src, first)).map(|&slot| (slot, false));
    }
    if slice.len() == 1 && first.kind() == "token_repetition" {
        let mut found = Vec::new();
        for child in strip_delimiters(first) {
            if child.kind() == "metavariable" {
                found.push(text(src, child));
            }
        }
        if found.len() == 1 {
            return slots.get(found[0]).map(|&slot| (slot, true));
        }
    }
    None
}

/// Infers the [`AfterTarget`] shape immediately following the forwarded metavariable in `body`.
fn delegate_after_target(src: &str, body: &[Node<'_>], slice: &[Node<'_>]) -> AfterTarget {
    if slice.len() >= 2 && slice[1].kind() == "token_tree" {
        if let Some(ch) = text(src, slice[1]).chars().next()
            && matches!(ch, '(' | '[' | '{')
        {
            return AfterTarget::Delim(ch);
        }
        return AfterTarget::Any;
    }
    let first_start = slice[0].start_byte();
    let Some(pos) = body.iter().position(|n| n.start_byte() == first_start) else {
        return AfterTarget::Any;
    };
    let rest = &body[pos + 1..];
    if rest.is_empty() {
        return AfterTarget::End;
    }
    let mut lits = Vec::new();
    for &node in rest {
        if matches!(
            node.kind(),
            "token_tree" | "metavariable" | "token_repetition"
        ) {
            break;
        }
        lits.push(Box::<str>::from(text(src, node)));
    }
    if lits.is_empty() {
        AfterTarget::Any
    } else {
        AfterTarget::Tokens(lits.into_boxed_slice())
    }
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
    let mut impls_by_arm: BTreeMap<ArmRef, BTreeSet<MacroTraitImpl>> = BTreeMap::new();
    for (def_idx, scoped) in defs.iter().enumerate() {
        let dollar_crate = scoped.scope.dollar_crate_name();
        for (arm_idx, arm) in scoped.def.arms.iter().enumerate() {
            for (slot_idx, raw_impl) in &arm.direct_impls {
                let resolved = substitute_dollar_crate(raw_impl, dollar_crate);
                impls_by_arm
                    .entry(ArmRef {
                        def: def_idx,
                        arm: arm_idx,
                        slot: *slot_idx,
                    })
                    .or_default()
                    .insert(resolved);
            }
        }
    }
    propagate_delegations(defs, &mut impls_by_arm);
    build_macro_table(defs, &impls_by_arm, same_file_names)
}

fn propagate_delegations(
    defs: &[ScopedMacroDef],
    impls_by_arm: &mut BTreeMap<ArmRef, BTreeSet<MacroTraitImpl>>,
) {
    for _ in 0..8 {
        let mut changed = false;
        for (def_idx, scoped) in defs.iter().enumerate() {
            let own_bucket = scoped.scope.crate_bucket();
            for (arm_idx, arm) in scoped.def.arms.iter().enumerate() {
                for del in &arm.delegates {
                    let target_bucket = match &del.callee_crate {
                        CalleeCrate::OwnCrate => own_bucket.clone(),
                        CalleeCrate::Named(name) => Some(name.clone()),
                    };
                    let collected =
                        collect_callee_impls(defs, impls_by_arm, target_bucket.as_deref(), del);
                    if collected.is_empty() {
                        continue;
                    }
                    let entry = impls_by_arm
                        .entry(ArmRef {
                            def: def_idx,
                            arm: arm_idx,
                            slot: del.from_slot,
                        })
                        .or_default();
                    for item in collected {
                        if entry.insert(item) {
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn collect_callee_impls(
    defs: &[ScopedMacroDef],
    impls_by_arm: &BTreeMap<ArmRef, BTreeSet<MacroTraitImpl>>,
    target_bucket: Option<&str>,
    del: &RawDelegate,
) -> Vec<MacroTraitImpl> {
    let mut out = Vec::new();
    for (c_def_idx, candidate) in defs.iter().enumerate() {
        if candidate.def.name != del.callee_macro
            || candidate.scope.crate_bucket().as_deref() != target_bucket
        {
            continue;
        }
        for (c_arm_idx, c_arm) in candidate.def.arms.iter().enumerate() {
            if c_arm.tag != del.callee_tag || !delegate_matches_arm(del, c_arm) {
                continue;
            }
            let key = ArmRef {
                def: c_def_idx,
                arm: c_arm_idx,
                slot: del.to_slot,
            };
            if let Some(found) = impls_by_arm.get(&key) {
                out.extend(found.iter().cloned());
            }
        }
    }
    out
}

fn delegate_matches_arm(del: &RawDelegate, arm: &RawArm) -> bool {
    match &del.shape {
        DelegateShape::Tagged => true,
        DelegateShape::Repetition => arm.arg_shape.is_some(),
        DelegateShape::Direct(call_after) => match &arm.arg_shape {
            Some(TargetArgShape::TypeList) => matches!(call_after, AfterTarget::End),
            Some(TargetArgShape::FirstTarget(arm_after)) => {
                after_target_compatible(arm_after, call_after)
            }
            None => true,
        },
    }
}

fn after_target_compatible(arm: &AfterTarget, call: &AfterTarget) -> bool {
    match (arm, call) {
        (AfterTarget::Any, _) | (_, AfterTarget::Any) | (AfterTarget::End, AfterTarget::End) => {
            true
        }
        (AfterTarget::Delim(a), AfterTarget::Delim(b)) => a == b,
        (AfterTarget::Tokens(a), AfterTarget::Tokens(b)) => {
            b.len() >= a.len() && b[..a.len()] == a[..]
        }
        _ => false,
    }
}

fn build_macro_table(
    defs: &[ScopedMacroDef],
    impls_by_arm: &BTreeMap<ArmRef, BTreeSet<MacroTraitImpl>>,
    same_file_names: BTreeSet<Box<str>>,
) -> MacroTable {
    let mut table = MacroTable {
        same_file_names,
        ..MacroTable::default()
    };
    for (def_idx, scoped) in defs.iter().enumerate() {
        let mut resolved = Vec::new();
        for (arm_idx, arm) in scoped.def.arms.iter().enumerate() {
            let Some(shape) = arm.arg_shape.clone() else {
                continue;
            };
            let key = ArmRef {
                def: def_idx,
                arm: arm_idx,
                slot: 0,
            };
            if let Some(found) = impls_by_arm.get(&key)
                && !found.is_empty()
            {
                resolved.push(ResolvedMacro {
                    arg_shape: shape,
                    impls: found.iter().cloned().collect(),
                });
            }
        }
        if resolved.is_empty() {
            continue;
        }
        resolved.sort();
        resolved.dedup();
        insert_resolved_macro(&mut table, scoped, resolved);
    }
    table
}

fn insert_resolved_macro(
    table: &mut MacroTable,
    scoped: &ScopedMacroDef,
    resolved: Vec<ResolvedMacro>,
) {
    match &scoped.scope {
        MacroScope::SameFile => {
            extend_dedup(
                table.same_file.entry(scoped.def.name.clone()).or_default(),
                resolved,
            );
        }
        MacroScope::CrateExported => {
            extend_dedup(
                table
                    .crate_exported
                    .entry(scoped.def.name.clone())
                    .or_default(),
                resolved,
            );
        }
        MacroScope::SiblingModule(mod_stem) => {
            extend_dedup(
                table
                    .sibling_by_mod
                    .entry((mod_stem.clone(), scoped.def.name.clone()))
                    .or_default(),
                resolved.clone(),
            );
            table
                .sibling_bare
                .entry(scoped.def.name.clone())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(resolved));
        }
        MacroScope::Crate(krate) if scoped.def.exported => {
            extend_dedup(
                table
                    .by_crate
                    .entry((krate.clone(), scoped.def.name.clone()))
                    .or_default(),
                resolved,
            );
        }
        MacroScope::Crate(_) => {}
    }
}

fn extend_dedup(dst: &mut Vec<ResolvedMacro>, extra: Vec<ResolvedMacro>) {
    dst.extend(extra);
    dst.sort();
    dst.dedup();
}

/// Replaces any `"$crate"` segment in `raw.trait_path` with `dollar_crate` (the defining crate's
/// name, or `"crate"` for local macros) and formats the resolved `trait_name` with any concrete
/// generic suffix retained.
fn substitute_dollar_crate(raw: &MacroTraitImpl, dollar_crate: &str) -> MacroTraitImpl {
    let segs: Vec<Box<str>> = raw
        .trait_path
        .iter()
        .map(|seg| {
            if &**seg == "$crate" {
                dollar_crate.into()
            } else {
                seg.clone()
            }
        })
        .collect();
    let full_path = segs.join("::");
    let trait_name = if raw.trait_name.is_empty() {
        full_path
    } else {
        format!("{full_path}{}", raw.trait_name)
    };
    MacroTraitImpl {
        trait_name: trait_name.into_boxed_str(),
        trait_path: segs.into_boxed_slice(),
        members: raw.members.clone(),
    }
}

/// Extracts the path segments of a `macro_invocation`'s `macro` field (`fair_base::words` ->
/// `["fair_base", "words"]`).
fn macro_path_segments(src: &str, node: Node<'_>) -> Vec<String> {
    let mut out = Vec::new();
    collect_path_segments(src, node, &mut out);
    out
}

fn collect_path_segments(src: &str, node: Node<'_>, out: &mut Vec<String>) {
    match node.kind() {
        "scoped_identifier" => {
            if let Some(path) = node.child_by_field_name("path") {
                collect_path_segments(src, path, out);
            }
            if let Some(name) = node.child_by_field_name("name") {
                out.push(text(src, name).to_owned());
            }
        }
        "identifier" | "crate" | "self" | "super" => {
            out.push(text(src, node).to_owned());
        }
        _ => {}
    }
}

/// Extracts target `(path_segments, last_ident_name)` pairs from a `macro_invocation`'s argument
/// `token_tree` according to `shape`.
fn extract_invocation_targets(
    src: &str,
    arg_tree: Node<'_>,
    shape: &TargetArgShape,
) -> Vec<(Vec<String>, String)> {
    let nodes = strip_delimiters(arg_tree);
    if nodes.is_empty() {
        return Vec::new();
    }
    match shape {
        TargetArgShape::FirstTarget(after) => {
            let Some((path, name, mut next)) = read_type_path_at(src, &nodes, 0) else {
                return Vec::new();
            };
            if nodes.get(next).is_some_and(|n| text(src, *n) == "<") {
                let Some(end) = skip_angle_brackets(src, &nodes, next) else {
                    return Vec::new();
                };
                next = end;
            }
            if matches_after_target(src, &nodes[next..], after) {
                vec![(path, name)]
            } else {
                Vec::new()
            }
        }
        TargetArgShape::TypeList => extract_type_list_targets(src, &nodes),
    }
}

fn matches_after_target(src: &str, rest: &[Node<'_>], expected: &AfterTarget) -> bool {
    match expected {
        AfterTarget::Any => true,
        AfterTarget::End => {
            rest.is_empty()
                || (rest.len() == 1 && rest[0].kind() != "token_tree" && text(src, rest[0]) == ",")
        }
        AfterTarget::Delim(ch) => rest
            .first()
            .is_some_and(|n| n.kind() == "token_tree" && text(src, *n).starts_with(*ch)),
        AfterTarget::Tokens(toks) => {
            rest.len() >= toks.len()
                && rest
                    .iter()
                    .zip(toks.iter())
                    .all(|(n, expected)| n.kind() != "token_tree" && text(src, *n) == &**expected)
        }
    }
}

/// Extracts valid type paths from a comma-separated `TypeList` invocation, skipping non-path
/// entries such as `()`, `&str`, or `[u8; 4]` instead of aborting the whole list.
fn extract_type_list_targets(src: &str, nodes: &[Node<'_>]) -> Vec<(Vec<String>, String)> {
    // Reject invocations with top-level statement/declaration separators not belonging in a type list.
    for &n in nodes {
        if n.kind() != "token_tree" && matches!(text(src, n), ";" | "=" | ":") {
            return Vec::new();
        }
        if n.kind() == "token_tree" && opens(n, "{") {
            return Vec::new();
        }
    }
    let mut out = Vec::new();
    let mut start = 0;
    for pos in 0..=nodes.len() {
        let at_comma = pos == nodes.len()
            || (nodes[pos].kind() != "token_tree" && text(src, nodes[pos]) == ",");
        if !at_comma {
            continue;
        }
        let item = &nodes[start..pos];
        start = pos + 1;
        if item.is_empty() {
            continue;
        }
        if let Some((path, name, mut next)) = read_type_path_at(src, item, 0) {
            if item.get(next).is_some_and(|n| text(src, *n) == "<")
                && let Some(end) = skip_angle_brackets(src, item, next)
            {
                next = end;
            }
            if next == item.len() {
                out.push((path, name));
            }
        }
    }
    out
}

/// Reads a Rust type path `[::] ident (:: ident)*` starting at `nodes[start]`. Rejects keywords,
/// helper `@tag` prefixes, literals, and nested groups.
fn read_type_path_at(
    src: &str,
    nodes: &[Node<'_>],
    start: usize,
) -> Option<(Vec<String>, String, usize)> {
    let mut i = start;
    if nodes
        .get(i)
        .is_some_and(|n| n.kind() != "token_tree" && text(src, *n) == "::")
    {
        i += 1;
    }
    let mut path = Vec::new();
    loop {
        let node = *nodes.get(i)?;
        if node.kind() == "token_tree" || node.kind() == "metavariable" || is_literal(node.kind()) {
            return None;
        }
        let tok = text(src, node);
        if !is_ident_word(tok) || (path.is_empty() && is_disallowed_target_keyword(tok)) {
            return None;
        }
        path.push(tok.to_owned());
        i += 1;
        if nodes
            .get(i)
            .is_some_and(|n| n.kind() != "token_tree" && text(src, *n) == "::")
        {
            i += 1;
            continue;
        }
        break;
    }
    let last = path.last()?.clone();
    if is_rust_keyword(&last) {
        return None;
    }
    Some((path, last, i))
}

fn is_ident_word(tok: &str) -> bool {
    let bare = tok.strip_prefix("r#").unwrap_or(tok);
    let mut chars = bare.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_rust_keyword(tok: &str) -> bool {
    tok == "Self" || fair_base::RUST_KEYWORDS.contains(&tok)
}

fn is_disallowed_target_keyword(tok: &str) -> bool {
    is_rust_keyword(tok) && !matches!(tok, "crate" | "self" | "super")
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
            Arc::new(Self(
                entries
                    .iter()
                    .map(|(p, t)| (p.parse().expect("path"), (*t).to_owned()))
                    .collect(),
            ))
        }
    }

    impl Files for MemBlobs {
        fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
            let Some(text) = self.0.get(path) else {
                return Ok(false);
            };
            into.take(text.as_bytes());
            Ok(true)
        }

        fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
            Ok(dir.within(&self.0).map(|(p, _)| p.clone()).collect())
        }

        fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
            Ok(self.0.contains_key(path))
        }

        fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
            Ok(dir.within(&self.0).next().is_some())
        }
    }

    impl Blobs for MemBlobs {
        fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
            Ok(self.0.get(path).map(|s| {
                let hash = fair_base::Digest::of(s.as_bytes()).to_string();
                format!("{hash:0<40}").parse().expect("blob id")
            }))
        }
    }

    fn with_single(src: &str, check: impl FnOnce(&crate::ReadFile)) {
        let files = MemBlobs::of(&[
            (
                "crates/app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/app/src/lib.rs", src),
        ]);
        let code = CodeFiles::shared(files, &ReadFiles::default());
        let read = code
            .read(&fair_base::fixed!(RepoPath, "crates/app/src/lib.rs"))
            .expect("read")
            .expect("exists");
        check(read);
    }

    #[test]
    fn real_fair_base_words_error_typed_text_and_citation_sum_expand_generically() {
        let app_src = r#"
pub enum Fallen { Gone }
fair_base::words!(Fallen: fair_base::Cited {
    Fallen::Gone => ["gone"],
});

pub struct Boom(pub BoomKind);
pub enum BoomKind { Bad }
fair_base::error!(Boom(BoomKind): fair_base::Cited {
    BoomKind::Bad => ["bad"],
});

pub struct Plain;
fair_base::typed_text!(Plain);

pub struct Sum(SumKind);
enum SumKind { One(u8) }
fair_base::citation_sum!(Sum(SumKind) {
    One(u8),
});
"#;
        let files = MemBlobs::of(&[
            (
                "crates/fair-base/Cargo.toml",
                "[package]\nname = \"fair-base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/fair-base/src/words.rs", REAL_FAIR_BASE_WORDS),
            (
                "crates/app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nfair-base = { path = \"../fair-base\" }\n",
            ),
            ("crates/app/src/lib.rs", app_src),
        ]);
        let code = CodeFiles::shared(files, &ReadFiles::default());
        let read = code
            .read(&fair_base::fixed!(RepoPath, "crates/app/src/lib.rs"))
            .expect("read")
            .expect("exists");

        for cell_str in [
            "<Fallen as Display>::fmt",
            "<Fallen as core::fmt::Display>::fmt",
            "<Fallen as std::fmt::Display>::fmt",
            "<Fallen as TypedText>::render",
            "<Fallen as fair_base::TypedText>::render",
            "<Fallen as TypedText>::Ref",
            "<Fallen as OwnWords>::words",
            "<Boom as Display>::fmt",
            "<Boom as Error>::source",
            "<Boom as std::error::Error>::source",
            "<Boom as TypedText>::render",
            "<Plain as TypedText>::render",
            "<Plain as OwnWords>::words",
            "<Sum as Display>::fmt",
            "<Sum as Citation>::kind",
            "<Sum as Word>::word",
        ] {
            let cell: Cell = cell_str.parse().expect("cell");
            let found = read.find(&cell);
            assert!(
                found.is_some(),
                "expected `{cell_str}` to resolve from macro expansion"
            );
            assert!(found.expect("some").code().expect("code").macro_generated());
        }

        // Conflicting qualifier on another crate must NOT match `fair_base::TypedText`.
        let wrong_crate: Cell = "<Fallen as other_crate::TypedText>::render"
            .parse()
            .expect("cell");
        assert!(read.find(&wrong_crate).is_none());

        // Internal helper `Unkept` inside `error!` must NOT produce synthetic items.
        let unkept: Cell = "<Unkept as Render>::text".parse().expect("cell");
        assert!(read.find(&unkept).is_none());
    }

    #[test]
    fn impl_body_ignores_const_pointers_and_const_generics_while_keeping_assoc_consts() {
        with_single(
            r"
macro_rules! raw_ops {
    ($t:ty) => {
        impl RawOps for $t {
            const ALIGN: usize = 8;
            pub const fn zero() -> Self { todo!() }
            fn as_ptr(&self) -> *const u8 { todo!() }
            fn get<const N: usize>(&self) -> usize { N }
            type Ptr = *const Bar;
        }
    };
}
pub struct Buf;
raw_ops!(Buf);
",
            |read| {
                for present in [
                    "<Buf as RawOps>::ALIGN",
                    "<Buf as RawOps>::zero",
                    "<Buf as RawOps>::as_ptr",
                    "<Buf as RawOps>::get",
                    "<Buf as RawOps>::Ptr",
                ] {
                    let cell: Cell = present.parse().expect("cell");
                    assert!(read.find(&cell).is_some(), "expected `{present}`");
                }
                for bogus in [
                    "<Buf as RawOps>::u8",
                    "<Buf as RawOps>::N",
                    "<Buf as RawOps>::Bar",
                ] {
                    let cell: Cell = bogus.parse().expect("cell");
                    assert!(
                        read.find(&cell).is_none(),
                        "must not emit bogus const `{bogus}`"
                    );
                }
            },
        );
    }

    #[test]
    fn concrete_generic_traits_negative_impls_and_const_default_qualifiers() {
        with_single(
            r"
macro_rules! conv {
    ($t:ty) => {
        impl From<u8> for $t { fn from(_: u8) -> Self { todo!() } }
        impl From<u16> for $t { fn from(_: u16) -> Self { todo!() } }
        impl !Send for $t {}
        impl default Clone for $t { fn clone(&self) -> Self { todo!() } }
        impl const PartialEq for $t { fn eq(&self, _: &Self) -> bool { true } }
    };
}
pub struct Num;
conv!(Num);
",
            |read| {
                for present in [
                    "<Num as From<u8>>::from",
                    "<Num as From<u16>>::from",
                    "<Num as Clone>::clone",
                    "<Num as PartialEq>::eq",
                ] {
                    let cell: Cell = present.parse().expect("cell");
                    assert!(read.find(&cell).is_some(), "expected `{present}`");
                }
                let neg: Cell = "impl Send for Num".parse().expect("cell");
                assert!(read.find(&neg).is_none(), "negative !Send must be ignored");
            },
        );
    }

    #[test]
    fn two_macro_made_members_whose_names_differ_in_the_last_letter_have_unlike_hashes() {
        with_single(
            r"
macro_rules! steps {
    ($t:ty) => {
        impl Steps for $t { fn step_a(&self) {} fn step_b(&self) {} }
    };
}
pub struct Walk;
steps!(Walk);
",
            |read| {
                let [a, b] = ["<Walk as Steps>::step_a", "<Walk as Steps>::step_b"].map(|name| {
                    let cell: Cell = name.parse().expect("cell");
                    let found = read.find(&cell).expect("the member");
                    found.code().expect("code").fingerprint()
                });
                assert_ne!(a, b);
            },
        );
    }

    #[test]
    fn multi_arm_macros_do_not_bleed_impls_and_non_impl_arms_stay_quiet() {
        with_single(
            r"
macro_rules! decl {
    ($name:ident = $val:expr) => { pub const $name: usize = $val; };
    ($t:ident) => {
        impl Display for $t { fn fmt(&self) {} }
    };
    ($t:ident, error) => {
        impl Display for $t { fn fmt(&self) {} }
        impl Error for $t { fn source(&self) {} }
    };
}
pub struct Plain;
pub struct Boom;
decl!(LIMIT = 42);
decl!(Plain);
decl!(Boom, error);
",
            |read| {
                assert!(
                    read.find(&"<Plain as Display>::fmt".parse().unwrap())
                        .is_some()
                );
                assert!(
                    read.find(&"<Plain as Error>::source".parse().unwrap())
                        .is_none(),
                    "Plain must not inherit Error from the `(ident, error)` arm"
                );
                assert!(
                    read.find(&"<Boom as Display>::fmt".parse().unwrap())
                        .is_some()
                );
                assert!(
                    read.find(&"<Boom as Error>::source".parse().unwrap())
                        .is_some()
                );
                assert!(
                    read.find(&"<LIMIT as Display>::fmt".parse().unwrap())
                        .is_none(),
                    "const arm `LIMIT = 42` must not fire Display arm"
                );
            },
        );
    }

    #[test]
    fn type_list_skips_unit_and_non_path_types_and_rejects_non_comma_repetitions() {
        with_single(
            r"
macro_rules! leaves {
    ($($t:ty),+ $(,)?) => {$(
        impl Leaf for $t { fn walk(&self) {} }
    )+};
}
macro_rules! semi_list {
    ($($t:ty;)+) => {$(
        impl Semi for $t { fn go(&self) {} }
    )+};
}
macro_rules! semi_sep {
    ($($t:ty);+) => {$(
        impl SemiSep for $t { fn go(&self) {} }
    )+};
}
pub struct Alpha;
pub struct Beta;
leaves!((), &str, Alpha, [u8; 4], Beta,);
semi_list!(Alpha; Beta;);
semi_sep!(Alpha; Beta);
",
            |read| {
                assert!(
                    read.find(&"<Alpha as Leaf>::walk".parse().unwrap())
                        .is_some()
                );
                assert!(
                    read.find(&"<Beta as Leaf>::walk".parse().unwrap())
                        .is_some()
                );
                assert!(read.find(&"<Alpha as Semi>::go".parse().unwrap()).is_none());
                assert!(
                    read.find(&"<Alpha as SemiSep>::go".parse().unwrap())
                        .is_none()
                );
            },
        );
    }

    #[test]
    fn helper_delegation_aligns_slots_past_literals_handles_cycles_and_dollar_crate_locally() {
        with_single(
            r"
macro_rules! cycle {
    (@a tag, $x:ty) => { cycle!(@b tag, $x); };
    (@b tag, $y:ty) => {
        cycle!(@a tag, $y);
        impl $crate::LocalTr for $y { fn run(&self) {} }
    };
    ($t:ty) => { cycle!(@a tag, $t); };
}
pub struct Item;
cycle!(Item);
",
            |read| {
                let found = read
                    .find(&"<Item as crate::LocalTr>::run".parse().unwrap())
                    .expect("aligned slot delegation + $crate -> crate");
                assert!(found.code().expect("code").macro_generated());
            },
        );
    }

    #[test]
    fn inner_cfg_test_and_local_shadowing_prevent_false_expansions() {
        let files = MemBlobs::of(&[
            (
                "crates/fair-base/Cargo.toml",
                "[package]\nname = \"fair-base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/fair-base/src/words.rs", REAL_FAIR_BASE_WORDS),
            (
                "crates/app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nfair-base = { path = \"../fair-base\" }\n",
            ),
            (
                "crates/app/src/test_only.rs",
                "#![cfg(test)]\n#[macro_export]\nmacro_rules! secret_impl { ($t:ty) => { impl Secret for $t { fn s(&self) {} } }; }\n",
            ),
            (
                "crates/app/src/lib.rs",
                "macro_rules! words { ($x:ident) => { pub const $x: u8 = 1; }; }\n\
                 pub struct Foo;\n\
                 words!(BAR);\n\
                 secret_impl!(Foo);\n",
            ),
        ]);
        let code = CodeFiles::shared(files, &ReadFiles::default());
        let read = code
            .read(&fair_base::fixed!(RepoPath, "crates/app/src/lib.rs"))
            .expect("read")
            .expect("exists");
        assert!(
            read.find(&"<BAR as Display>::fmt".parse().unwrap())
                .is_none(),
            "local non-impl `words!` must shadow `fair_base::words!`"
        );
        assert!(
            read.find(&"<Foo as Secret>::s".parse().unwrap()).is_none(),
            "#![cfg(test)] macro file must not leak into production files"
        );
    }

    #[test]
    fn shared_cache_invalidates_on_dep_macro_edit_and_workspace_inherited_deps_and_read_in_work() {
        let store = ReadFiles::default();
        let ws_toml = "[workspace]\nmembers = [\"crates/*\"]\n[workspace.dependencies]\ndep = { path = \"crates/dep\" }\n";
        let dep_toml = "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        let app_toml = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nfb = { package = \"dep\", path = \"../dep\" }\ndep = { workspace = true }\n";
        let dep_v1 = "#[macro_export]\nmacro_rules! gen_impl { ($t:ty) => { impl First for $t { fn one(&self) {} } }; }\n";
        let dep_v2 = "#[macro_export]\nmacro_rules! gen_impl { ($t:ty) => { impl Second for $t { fn two(&self) {} } }; }\n";
        let app_src = "pub struct Item;\nfb::gen_impl!(Item);\n";
        let lib_path = fair_base::fixed!(RepoPath, "crates/app/src/lib.rs");

        let rev1 = MemBlobs::of(&[
            ("Cargo.toml", ws_toml),
            ("crates/dep/Cargo.toml", dep_toml),
            ("crates/dep/src/lib.rs", dep_v1),
            ("crates/app/Cargo.toml", app_toml),
            ("crates/app/src/lib.rs", app_src),
        ]);
        let code1 = CodeFiles::shared(rev1, &store);
        let read1 = code1.read(&lib_path).expect("r1").expect("exists");
        assert!(
            read1
                .find(&"<Item as First>::one".parse().unwrap())
                .is_some()
        );
        assert!(
            read1
                .find(&"<Item as Second>::two".parse().unwrap())
                .is_none()
        );

        // `read_in` over an overlay that edits dep macro or creates a brand-new crate sees new defs.
        let overlay = MemBlobs::of(&[
            ("Cargo.toml", ws_toml),
            ("crates/dep/Cargo.toml", dep_toml),
            ("crates/dep/src/lib.rs", dep_v2),
            ("crates/app/Cargo.toml", app_toml),
            ("crates/app/src/lib.rs", app_src),
            (
                "crates/new_crate/Cargo.toml",
                "[package]\nname = \"new_crate\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\ndep = { workspace = true }\n",
            ),
            (
                "crates/new_crate/src/lib.rs",
                "pub struct Fresh;\ndep::gen_impl!(Fresh);\n",
            ),
        ]);
        let read_in_app = code1.read_in(&lib_path, &*overlay).expect("ri").expect("e");
        assert!(
            read_in_app
                .find(&"<Item as Second>::two".parse().unwrap())
                .is_some()
        );
        let read_in_new = code1
            .read_in(
                &fair_base::fixed!(RepoPath, "crates/new_crate/src/lib.rs"),
                &*overlay,
            )
            .expect("ri new")
            .expect("exists");
        assert!(
            read_in_new
                .find(&"<Fresh as Second>::two".parse().unwrap())
                .is_some()
        );

        // Shared cache invalidates cleanly across revisions and prunes deleted files.
        let code2 = CodeFiles::shared(overlay.clone(), &store);
        let read2 = code2.read(&lib_path).expect("r2").expect("exists");
        assert!(
            read2
                .find(&"<Item as Second>::two".parse().unwrap())
                .is_some()
        );
        let empty = MemBlobs::of(&[]);
        store.prune(&*empty).expect("prune");
        assert_eq!(CodeLanguage::of_source(&lib_path), Some(CodeLanguage::RUST));
    }

    /// Files that count each time one is opened.
    struct Counted(Arc<MemBlobs>, std::sync::Mutex<BTreeMap<RepoPath, usize>>);

    impl Files for Counted {
        fn open(&self, path: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
            *(self.1.lock().expect("count"))
                .entry(path.clone())
                .or_default() += 1;
            self.0.open(path, into)
        }

        fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
            self.0.paths(dir)
        }

        fn is_file(&self, path: &RepoPath) -> Result<bool, Unreadable> {
            self.0.is_file(path)
        }

        fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
            self.0.is_dir(dir)
        }
    }

    impl Blobs for Counted {
        fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
            self.0.blob(path)
        }
    }

    #[test]
    fn a_crate_of_more_modules_opens_its_root_no_more_often() {
        let opened = |modules: usize| {
            let mut root = "struct A;\ngen!(A);\n".to_owned();
            let mut files = vec![(
                "crates/app/Cargo.toml".to_owned(),
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".to_owned(),
            )];
            for at in 0..modules {
                root.extend(["mod m", &at.to_string(), ";\n"]);
                files.push((format!("crates/app/src/m{at}.rs"), "fn f() {}\n".to_owned()));
            }
            root.push_str("mod made;\n");
            let made =
                "macro_rules! gen { ($t:ty) => { impl First for $t { fn one(&self) {} } }; }\n";
            files.push(("crates/app/src/made.rs".to_owned(), made.to_owned()));
            files.push(("crates/app/src/lib.rs".to_owned(), root));
            let files: Vec<(&str, &str)> = (files.iter())
                .map(|(path, text)| (path.as_str(), text.as_str()))
                .collect();
            let files = Arc::new(Counted(MemBlobs::of(&files), std::sync::Mutex::default()));
            let root = fair_base::fixed!(RepoPath, "crates/app/src/lib.rs");
            let code = CodeFiles::shared(files.clone(), &ReadFiles::default());
            let read = code.read(&root).expect("read").expect("exists");
            assert!(read.find(&"<A as First>::one".parse().unwrap()).is_some());
            files.1.lock().expect("count")[&root]
        };
        assert_eq!(opened(40), opened(2));
    }

    #[test]
    fn relaxed_trait_path_lookup_applies_only_to_macro_generated_impls() {
        with_single(
            r"
macro_rules! gen_disp {
    ($t:ty) => {
        impl ::std::fmt::Display for $t {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result { Ok(()) }
        }
    };
}
pub struct Hand;
impl Files for Hand {
    fn read(&self) {}
}
pub struct Gen;
gen_disp!(Gen);
",
            |read| {
                // Hand-written impl requires the exact trait path written in source.
                assert!(
                    read.find(&"<Hand as Files>::read".parse().unwrap())
                        .is_some()
                );
                assert!(
                    read.find(&"<Hand as base::Files>::read".parse().unwrap())
                        .is_none(),
                    "hand-written impl must not match a differently qualified trait path"
                );
                // Macro-generated impl accepts compatible suffix and std/core root spellings.
                assert!(
                    read.find(&"<Gen as Display>::fmt".parse().unwrap())
                        .is_some()
                );
                assert!(
                    read.find(&"<Gen as core::fmt::Display>::fmt".parse().unwrap())
                        .is_some()
                );
            },
        );
    }
}
