//! An item's attributes as the parse reads them, and the names serde and
//! clap give a member, each by its library's own rule.

use heck::ToKebabCase as _;
use serde_derive_internals::attr::RenameRule;
use tree_sitter::Node;

use super::nodes::{is_comment, visibility_of};
use super::slices::classify_comment;
use crate::reader::{
    CommentKind, Parsing, PathSegment, ProcMacroExport, TypePath, Visibility, children, text, walk,
};

/// One attribute as the parse reads it: its path, and each argument at the
/// top of its brackets. `serde(rename = "x", default)` is `serde` with
/// `rename` set to `x` and `default` with no value.
struct Attr {
    path: Vec<String>,
    args: Vec<AttrArg>,
    cfg_test: bool,
}

/// One argument of an attribute: a key, a path's steps, and its value when it
/// has one.
struct AttrArg {
    key: Vec<String>,
    value: Option<String>,
}

/// The attributes written before an item, past comments, the nearest first.
pub(super) struct Attrs(Vec<Attr>);

impl AttrArg {
    /// Whether its key is the one word `key`.
    fn is(&self, key: &str) -> bool {
        matches!(&self.key[..], [only] if only == key)
    }
}

impl Attr {
    /// The attribute an attribute item holds, outer or inner.
    fn of(src: &str, item: Node<'_>) -> Option<Attr> {
        let attr = (children(item).into_iter()).find(|n| n.kind() == "attribute")?;
        let path_node = children(attr).into_iter().find(Node::is_named)?;
        let args_node = attr.child_by_field_name("arguments");
        let path = steps(src, path_node);
        let cfg_test = matches!(&path[..], [only] if only == "cfg")
            && args_node.is_some_and(|tree| is_cfg_test_tree(src, tree));
        Some(Attr {
            path,
            args: args_node.map_or_else(Vec::new, |tree| arguments(src, tree)),
            cfg_test,
        })
    }

    /// Whether its path is the one word `path`.
    fn is(&self, path: &str) -> bool {
        matches!(&self.path[..], [only] if only == path)
    }

    /// Whether it builds what it marks only for tests: `cfg(test)` or a compound predicate such as
    /// `cfg(all(test, ...))` that cannot hold outside test builds.
    fn is_cfg_test(&self) -> bool {
        self.cfg_test
    }
}

impl Attrs {
    pub(super) fn before(src: &str, node: Node<'_>) -> Attrs {
        let mut out = Vec::new();
        let mut at = node.prev_sibling();
        while let Some(sibling) = at {
            let kind = sibling.kind();
            if kind == "attribute_item" {
                out.extend(Attr::of(src, sibling));
            } else if !is_comment(kind) {
                break;
            }
            at = sibling.prev_sibling();
        }
        Attrs(out)
    }

    fn args<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a AttrArg> {
        (self.0.iter())
            .filter(move |attr| attr.is(path))
            .flat_map(|attr| &attr.args)
    }

    pub(super) fn has(&self, path: &str) -> bool {
        self.0.iter().any(|attr| attr.is(path))
    }

    pub(super) fn has_key(&self, path: &str, key: &str) -> bool {
        self.args(path).any(|arg| arg.is(key))
    }

    pub(super) fn value(&self, path: &str, key: &str) -> Option<String> {
        self.args(path).find(|arg| arg.is(key))?.value.clone()
    }

    pub(super) fn has_non_empty_value(&self, path: &str, key: &str) -> bool {
        self.args(path).any(|arg| {
            arg.is(key)
                && arg
                    .value
                    .as_deref()
                    .is_some_and(|val| !val.trim().is_empty())
        })
    }

    /// Whether a derive names one of `names`, by its last step.
    pub(super) fn derives(&self, names: &[&str]) -> bool {
        (self.args("derive")).any(|arg| arg.key.last().is_some_and(|k| names.contains(&k.as_str())))
    }

    pub(super) fn conditional(&self) -> bool {
        self.has("cfg") || self.has("cfg_attr")
    }

    /// Packing may lower field alignment, including in `repr(C, packed(N))`.
    pub(super) fn may_pack(&self) -> bool {
        self.has("cfg_attr")
            || self.has("r#cfg_attr")
            || ["repr", "r#repr"]
                .into_iter()
                .any(|path| self.has_key(path, "packed") || self.has_key(path, "r#packed"))
    }

    /// Inner attributes apply to the whole file or body.
    pub(super) fn inner(src: &str, holder: Node<'_>) -> Self {
        Self(
            children(holder)
                .into_iter()
                .filter(|n| n.kind() == "inner_attribute_item")
                .filter_map(|n| Attr::of(src, n))
                .collect(),
        )
    }

    /// The newtype named by the foundation's Is derive, qualified or imported directly.
    pub(super) fn is_owner(&self, imported: bool) -> Option<String> {
        self.args("derive")
            .find(|arg| (imported && arg.is("Is")) || arg.key == ["fair_base", "Is"])?;
        self.value("is", "on")
    }

    /// Is gives a unit constant public reach by default. An explicit reach is a Rust
    /// visibility, read by the same grammar and rule as a written constant's.
    pub(super) fn built_visibility(&self, parsing: &Parsing) -> Option<Visibility> {
        let built = self.args("is").find(|arg| arg.is("built"))?;
        let Some(reach) = &built.value else {
            return Some(Visibility::Public);
        };
        let tree = parsing.rust(&format!("{reach} const VALUE: Self = value;"))?;
        let root = tree.root_node();
        if root.has_error() || root.named_child_count() != 1 {
            return None;
        }
        visibility_of(root.named_child(0)?)
    }

    /// Last-segment names listed across every outer `#[derive(...)]` attribute on the item.
    pub(super) fn derive_names(&self) -> Box<[String]> {
        self.args("derive")
            .filter_map(|arg| arg.key.last().cloned())
            .collect()
    }

    /// Whether a derive of clap's prints the item's outer docs as the command line's help.
    pub(super) fn prints_docs(&self) -> bool {
        self.derives(&["Parser", "Args", "Subcommand", "ValueEnum"])
    }

    /// Whether it derives serde's traits or carries a `serde` attribute.
    fn is_serde_form(&self) -> bool {
        self.derives(&["Serialize", "Deserialize"]) || self.has("serde")
    }

    /// Whether one builds the item only for tests.
    pub(super) fn cfg_test(&self) -> bool {
        self.0.iter().any(Attr::is_cfg_test)
    }

    /// A single `#[cfg(test)]`, with no other condition or redirection.
    pub(super) fn only_cfg_test(&self) -> bool {
        matches!(self.0.as_slice(), [attr] if attr.is_cfg_test()
            && matches!(attr.args.as_slice(), [arg] if arg.is("test")))
    }

    /// Whether one runs the function as a test: `test`, or a path that ends
    /// with it, such as `tokio::test`.
    pub(super) fn runs_as_test(&self) -> bool {
        (self.0.iter()).any(|attr| attr.path.last().is_some_and(|step| step == "test"))
    }
}

/// Whether an inner attribute of `holder`, a file or a body, builds what it
/// holds only for tests.
pub(super) fn inner_cfg_test(src: &str, holder: Node<'_>) -> bool {
    (children(holder).into_iter())
        .filter(|n| n.kind() == "inner_attribute_item")
        .any(|n| is_cfg_test_attr_node(src, n))
}

/// Whether `item` (an `attribute_item` or `inner_attribute_item`) requires `cfg(test)`.
pub(super) fn is_cfg_test_attr_node(src: &str, item: Node<'_>) -> bool {
    Attr::of(src, item).is_some_and(|attr| attr.is_cfg_test())
}

/// Start of the item including outer attributes, and its outer doc comments in source order.
pub(super) fn outer(src: &str, node: Node<'_>) -> (usize, Option<Box<str>>) {
    let mut start = node.start_byte();
    let mut chunks = Vec::new();
    let mut at = node.prev_sibling();
    while let Some(sibling) = at {
        let kind = sibling.kind();
        if kind == "attribute_item" {
            start = sibling.start_byte();
            if let Some((_, value)) = doc_attr_literal(src, sibling) {
                chunks.push(value);
            }
        } else if is_comment(kind) {
            let (comment_kind, body) = classify_comment(kind, text(src, sibling));
            match comment_kind {
                CommentKind::OuterDoc => {
                    start = sibling.start_byte();
                    chunks.push(body);
                }
                CommentKind::InnerDoc => break,
                CommentKind::Line | CommentKind::Block => {}
            }
        } else {
            break;
        }
        at = sibling.prev_sibling();
    }
    chunks.reverse();
    (
        start,
        (!chunks.is_empty()).then(|| chunks.join("\n").into_boxed_str()),
    )
}

/// The type paths of every outer `#[...facts(...)]` attribute on `node` that specifies
/// `of = <path>`, accepting optional `phrased` in any argument position as `fair-derive` does.
pub(super) fn facts_targets(src: &str, node: Node<'_>) -> Vec<TypePath> {
    let mut targets = Vec::new();
    let mut at = node.prev_sibling();
    while let Some(sibling) = at {
        let kind = sibling.kind();
        if kind == "attribute_item" {
            if let Some(target) = facts_of_target(src, sibling) {
                targets.push(target);
            }
        } else if !is_comment(kind) {
            break;
        }
        at = sibling.prev_sibling();
    }
    targets.reverse();
    targets
}

/// Proc-macro export metadata when `node` (a `function_item`) carries `#[proc_macro]`,
/// `#[proc_macro_attribute]`, or `#[proc_macro_derive(Name, ...)]`.
pub(super) fn proc_macro_export(
    src: &str,
    node: Node<'_>,
    fn_name: Option<&str>,
    doc: Option<Box<str>>,
) -> Option<ProcMacroExport> {
    if node.kind() != "function_item" {
        return None;
    }
    let attrs = Attrs::before(src, node);
    for attr in &attrs.0 {
        if attr.is("proc_macro_derive") {
            let name = attr.args.first().and_then(|arg| match &arg.key[..] {
                [only] if arg.value.is_none() => Some(only.clone()),
                _ => None,
            })?;
            let has_helper_attrs = attr.args.iter().skip(1).any(|arg| arg.is("attributes"));
            return Some(ProcMacroExport {
                name: name.into_boxed_str(),
                has_helper_attrs,
                doc,
            });
        }
        if attr.is("proc_macro") || attr.is("proc_macro_attribute") {
            let name = fn_name?;
            return Some(ProcMacroExport {
                name: name.into(),
                has_helper_attrs: false,
                doc,
            });
        }
    }
    None
}

fn inner_non_comment_tokens(tree: Node<'_>) -> Vec<Node<'_>> {
    let kids: Vec<Node<'_>> = children(tree)
        .into_iter()
        .filter(|n| !is_comment(n.kind()))
        .collect();
    kids.get(1..kids.len().saturating_sub(1))
        .unwrap_or_default()
        .to_vec()
}

pub(super) fn is_cfg_test_tree(src: &str, tree: Node<'_>) -> bool {
    let inner = inner_non_comment_tokens(tree);
    cfg_predicate_requires_test(src, &inner)
}

fn cfg_predicate_requires_test(src: &str, tokens: &[Node<'_>]) -> bool {
    match tokens {
        [only] => only.child_count() == 0 && text(src, *only) == "test",
        [name, group] if name.child_count() == 0 && group.kind() == "token_tree" => {
            let inner = inner_non_comment_tokens(*group);
            let parts: Vec<&[Node<'_>]> = inner
                .split(|n| n.kind() == ",")
                .filter(|part| !part.is_empty())
                .collect();
            if parts.is_empty() {
                return false;
            }
            match text(src, *name) {
                "all" => parts
                    .iter()
                    .any(|part| cfg_predicate_requires_test(src, part)),
                "any" => parts
                    .iter()
                    .all(|part| cfg_predicate_requires_test(src, part)),
                _ => false,
            }
        }
        _ => false,
    }
}

fn facts_of_target(src: &str, item: Node<'_>) -> Option<TypePath> {
    let attr = children(item)
        .into_iter()
        .find(|n| n.kind() == "attribute")?;
    let path = children(attr).into_iter().find(Node::is_named)?;
    if steps(src, path).last().map(String::as_str) != Some("facts") {
        return None;
    }
    let tree = attr.child_by_field_name("arguments")?;
    let inner = inner_non_comment_tokens(tree);
    let mut seen_phrased = false;
    let mut target: Option<TypePath> = None;
    for part in inner
        .split(|n| n.kind() == ",")
        .filter(|part| !part.is_empty())
    {
        match part {
            [only] if only.child_count() == 0 && text(src, *only) == "phrased" => {
                if seen_phrased {
                    return None;
                }
                seen_phrased = true;
            }
            [key, eq, rest @ ..]
                if key.child_count() == 0 && text(src, *key) == "of" && eq.kind() == "=" =>
            {
                if target.is_some() {
                    return None;
                }
                target = path_written(src, rest);
                target.as_ref()?;
            }
            _ => return None,
        }
    }
    target
}

/// The path of plain words `tokens` write, such as `of`'s value.
fn path_written(src: &str, tokens: &[Node<'_>]) -> Option<TypePath> {
    let mut words: Vec<&str> = Vec::new();
    let mut expect_ident = true;
    for &tok in tokens {
        if tok.child_count() != 0 {
            return None;
        }
        let raw = text(src, tok);
        if raw == "::" {
            if expect_ident && !words.is_empty() {
                return None;
            }
            expect_ident = true;
            continue;
        }
        if !expect_ident {
            return None;
        }
        let bare = raw.strip_prefix("r#").unwrap_or(raw);
        let valid = !bare.is_empty()
            && bare.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && bare.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return None;
        }
        words.push(bare);
        expect_ident = false;
    }
    if expect_ident {
        return None;
    }
    TypePath::new(
        (words.into_iter())
            .map(|word| PathSegment::new(word, Vec::new(), Vec::new()))
            .collect(),
    )
}

/// Decodes a literal string doc attribute (`#[doc = "..."]` or `#![doc = "..."]`),
/// returning the string-literal node and its decoded value. Non-literal forms such as
/// `#[doc(hidden)]` or `#[doc = include_str!(...)]`, and malformed attributes, return `None`.
pub(super) fn doc_attr_literal<'t>(src: &str, node: Node<'t>) -> Option<(Node<'t>, String)> {
    if node.has_error() {
        return None;
    }
    let attr = children(node)
        .into_iter()
        .find(|n| n.kind() == "attribute")?;
    let named: Vec<Node<'t>> = children(attr)
        .into_iter()
        .filter(|n| n.is_named() && !is_comment(n.kind()))
        .collect();
    let [path_node, value_node] = named.as_slice() else {
        return None;
    };
    if text(src, *path_node) != "doc" {
        return None;
    }
    if !matches!(value_node.kind(), "string_literal" | "raw_string_literal") {
        return None;
    }
    let lit = litrs::StringLit::parse(text(src, *value_node)).ok()?;
    Some((*value_node, lit.value().to_owned()))
}

/// One attribute parsed either from an `attribute_item`/`inner_attribute_item` or from a nested
/// attribute entry inside `cfg_attr(predicate, ...)`.
pub(super) struct MetaAttr<'a> {
    path: Vec<String>,
    args_tree: Option<Node<'a>>,
    args: Vec<AttrArg>,
}

impl<'a> MetaAttr<'a> {
    /// Parses an outer `attribute_item` or inner `inner_attribute_item` into a [`MetaAttr`].
    pub(super) fn from_item(src: &str, item: Node<'a>) -> Option<MetaAttr<'a>> {
        let attr = (children(item).into_iter()).find(|n| n.kind() == "attribute")?;
        let path = children(attr).into_iter().find(Node::is_named)?;
        let args_tree = attr.child_by_field_name("arguments");
        Some(MetaAttr {
            path: steps(src, path),
            args: args_tree.map_or_else(Vec::new, |tree| arguments(src, tree)),
            args_tree,
        })
    }

    /// Parses one comma-separated nested attribute entry from inside a `cfg_attr(...)` token tree.
    pub(super) fn from_tokens(src: &str, tokens: &[Node<'a>]) -> Option<MetaAttr<'a>> {
        if tokens.is_empty() || tokens.iter().any(|n| n.kind() == "=") {
            return None;
        }
        let (path_tokens, args_tree) = match tokens.last() {
            Some(last) if last.kind() == "token_tree" => (&tokens[..tokens.len() - 1], Some(*last)),
            _ => (tokens, None),
        };
        let mut path = Vec::new();
        for &node in path_tokens {
            walk(node, |n| {
                if n.child_count() == 0 && n.kind() != "::" {
                    path.push(text(src, n).to_owned());
                }
                true
            });
        }
        if path.is_empty() {
            return None;
        }
        Some(MetaAttr {
            path,
            args: args_tree.map_or_else(Vec::new, |tree| arguments(src, tree)),
            args_tree,
        })
    }

    /// The final segment of the attribute path (e.g. `allow`, `expect`, `cfg_attr`).
    pub(super) fn leaf_name(&self) -> Option<&str> {
        self.path.last().map(String::as_str)
    }

    /// Whether this attribute names `lint` among its non-metadata lint arguments.
    pub(super) fn has_lint(&self, lint: &str) -> bool {
        self.args
            .iter()
            .any(|arg| arg.value.is_none() && arg.key.join("::") == lint)
    }

    /// Whether this attribute carries a non-empty `reason = "..."` argument.
    pub(super) fn has_non_empty_reason(&self) -> bool {
        self.args.iter().any(|arg| {
            arg.is("reason")
                && arg
                    .value
                    .as_deref()
                    .is_some_and(|val| !val.trim().is_empty())
        })
    }

    /// Splits a `cfg_attr(predicate, attr1, attr2, ...)` attribute into its predicate tokens and
    /// each nested attribute's token slice.
    pub(super) fn cfg_attr_parts(&self) -> Option<(Vec<Node<'a>>, Vec<Vec<Node<'a>>>)> {
        let tree = self.args_tree?;
        let kids: Vec<Node<'a>> = (children(tree).into_iter())
            .filter(|n| !is_comment(n.kind()))
            .collect();
        let inner = kids
            .get(1..kids.len().saturating_sub(1))
            .unwrap_or_default();
        let mut parts: Vec<Vec<Node<'a>>> = inner
            .split(|n| n.kind() == ",")
            .filter(|part| !part.is_empty())
            .map(<[Node<'a>]>::to_vec)
            .collect();
        if parts.len() < 2 {
            return None;
        }
        let predicate = parts.remove(0);
        Some((predicate, parts))
    }
}

/// Whether a `cfg_attr` predicate token slice is strictly the bare `test` predicate.
pub(super) fn is_test_predicate(src: &str, predicate: &[Node<'_>]) -> bool {
    matches!(predicate, [only] if only.child_count() == 0 && text(src, *only) == "test")
}

/// Returns the deduplicated lint names listed in inner `#![<level>(...)]` attributes directly
/// under `holder` (skipping key-value metadata arguments such as `reason = "..."`). Does NOT
/// descend into `cfg_attr`, so conditional `forbid`/`deny` attributes cannot satisfy unconditional
/// crate-root lint requirements.
pub(super) fn inner_lint_args(src: &str, holder: Node<'_>, level: &str) -> Vec<Box<str>> {
    let mut out = Vec::new();
    for attr in children(holder)
        .into_iter()
        .filter(|n| n.kind() == "inner_attribute_item")
        .filter_map(|n| Attr::of(src, n))
        .filter(|attr| attr.is(level))
    {
        for arg in &attr.args {
            if arg.value.is_some() || arg.key.is_empty() {
                continue;
            }
            let name: Box<str> = arg.key.join("::").into_boxed_str();
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// Returns the deduplicated lint names listed in inner `#![warn(...)]` attributes directly under
/// `holder`, descending recursively into non-`test` `#![cfg_attr(..., warn(...))]` wrappers while
/// exempting bare `#![cfg_attr(test, ...)]`.
pub(super) fn inner_warn_args(src: &str, holder: Node<'_>) -> Vec<Box<str>> {
    let mut out = Vec::new();
    for item in children(holder)
        .into_iter()
        .filter(|n| n.kind() == "inner_attribute_item")
    {
        if let Some(meta) = MetaAttr::from_item(src, item) {
            collect_warn_meta(src, &meta, &mut out);
        }
    }
    out
}

fn collect_warn_meta(src: &str, meta: &MetaAttr<'_>, out: &mut Vec<Box<str>>) {
    match meta.leaf_name() {
        Some("warn") => {
            for arg in &meta.args {
                if arg.value.is_some() || arg.key.is_empty() {
                    continue;
                }
                let name: Box<str> = arg.key.join("::").into_boxed_str();
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        Some("cfg_attr") => {
            let Some((predicate, nested)) = meta.cfg_attr_parts() else {
                return;
            };
            if is_test_predicate(src, &predicate) {
                return;
            }
            for tokens in &nested {
                if let Some(inner) = MetaAttr::from_tokens(src, tokens) {
                    collect_warn_meta(src, &inner, out);
                }
            }
        }
        _ => {}
    }
}

/// The words of a path, with no `::` between them.
pub(super) fn steps(src: &str, path: Node<'_>) -> Vec<String> {
    let mut out = Vec::new();
    walk(path, |n| {
        if n.child_count() == 0 && n.kind() != "::" {
            out.push(text(src, n).to_owned());
        }
        true
    });
    out
}

/// The arguments at the top of an attribute's token tree, parted by its
/// commas.
fn arguments(src: &str, tree: Node<'_>) -> Vec<AttrArg> {
    let kids: Vec<Node<'_>> = (children(tree).into_iter())
        .filter(|n| !is_comment(n.kind()))
        .collect();
    // A token tree's first and last tokens are its brackets.
    let inner = kids
        .get(1..kids.len().saturating_sub(1))
        .unwrap_or_default();
    (inner.split(|n| n.kind() == ","))
        .filter_map(|part| {
            let (key, value) = match part.iter().position(|n| n.kind() == "=") {
                Some(at) => (&part[..at], Some(&part[at + 1..])),
                None => (part, None),
            };
            let key: Vec<String> = (key.iter())
                .filter(|n| n.child_count() == 0 && n.kind() != "::")
                .map(|n| text(src, *n).to_owned())
                .collect();
            (!key.is_empty()).then(|| AttrArg {
                key,
                value: value.and_then(|tokens| argument_value(src, tokens)),
            })
        })
        .collect()
}

/// An argument's value: a string literal's text, or else the code its
/// tokens span.
fn argument_value(src: &str, tokens: &[Node<'_>]) -> Option<String> {
    match tokens {
        [one] if matches!(one.kind(), "string_literal" | "raw_string_literal") => Some(
            litrs::StringLit::parse(text(src, *one))
                .ok()?
                .value()
                .to_owned(),
        ),
        [first, ..] => {
            let last = tokens.last()?;
            src.get(first.start_byte()..last.end_byte())
                .map(str::to_owned)
        }
        [] => None,
    }
}

/// How a member is named: a variant or a field.
#[derive(Clone, Copy)]
pub(super) enum MemberForm {
    /// An enum's variant.
    Variant,
    /// A struct's or a variant's field.
    Field,
}

/// The name serde gives the member `name` under the `rename_all` case
/// `case`, by serde's own rule, or `name` for a case serde does not name.
pub(super) fn serde_name(name: &str, case: &str, named: MemberForm) -> String {
    // Serde's camel case cuts the first byte, which only an ASCII start allows.
    let ascii = name.as_bytes().first().is_some_and(u8::is_ascii);
    match RenameRule::from_str(case) {
        Ok(rule) if ascii => match named {
            MemberForm::Variant => rule.apply_to_variant(name),
            MemberForm::Field => rule.apply_to_field(name),
        },
        _ => name.to_owned(),
    }
}

/// How serde spells the members of one holder: whether serde writes names for its members (it
/// derives or configures serde, and is not an untagged enum), and the `rename_all` case that
/// holds for them.
pub(super) struct Serde {
    form: bool,
    rename_all: Option<String>,
}

impl Serde {
    /// How serde spells the members of `holder`: the variants of an enum, the fields of a struct,
    /// or the fields of a variant, which take the variant's own `rename_all`, else the enum's
    /// `rename_all_fields`.
    pub(super) fn of(src: &str, holder: Node<'_>) -> Serde {
        let own = Attrs::before(src, holder);
        let enum_item = (holder.kind() == "enum_variant")
            .then(|| holder.parent()?.parent())
            .flatten();
        let Some(enum_item) = enum_item else {
            // An untagged enum writes no variant names.
            return Serde {
                form: own.is_serde_form() && !own.has_key("serde", "untagged"),
                rename_all: own.value("serde", "rename_all"),
            };
        };
        let above = Attrs::before(src, enum_item);
        Serde {
            form: above.is_serde_form(),
            rename_all: own
                .value("serde", "rename_all")
                .or_else(|| above.value("serde", "rename_all_fields")),
        }
    }

    /// Whether serde flattens the member that carries `own`.
    pub(super) fn flattens(&self, own: &Attrs) -> bool {
        self.form && own.has_key("serde", "flatten")
    }

    /// The paths of the helper functions serde calls for the member that carries `own`, as
    /// written: its `deserialize_with` and `serialize_with`, and the two functions of its `with`
    /// module.
    pub(super) fn plumbing(&self, own: &Attrs) -> Vec<Vec<String>> {
        if !self.form {
            return Vec::new();
        }
        let with = own.value("serde", "with").into_iter();
        let paths = (["deserialize_with", "serialize_with"].iter())
            .filter_map(|key| own.value("serde", key))
            .map(|path| written_path(&path))
            .chain(with.flat_map(|module| {
                ["serialize", "deserialize"].map(|name| {
                    let mut path = written_path(&module);
                    path.push(name.to_owned());
                    path
                })
            }));
        paths.collect()
    }

    /// The name serde writes the member `name`, which carries `own`, as: its `rename`, else its
    /// holder's `rename_all` case; none where serde writes no names here, or skips the member or,
    /// for a variant, writes it untagged.
    pub(super) fn spells(&self, own: &Attrs, name: &str, named: MemberForm) -> Option<String> {
        let unnamed = own.has_key("serde", "skip")
            || (matches!(named, MemberForm::Variant) && own.has_key("serde", "untagged"));
        (self.form && !unnamed).then(|| {
            own.value("serde", "rename").unwrap_or_else(|| {
                (self.rename_all.as_deref())
                    .map_or_else(|| name.to_owned(), |case| serde_name(name, case, named))
            })
        })
    }
}

/// The segments of the path `text` an attribute writes, where a leading `::` is a segment of its
/// own, as a reference's path reads.
fn written_path(text: &str) -> Vec<String> {
    let (leading, rest) = match text.strip_prefix("::") {
        Some(rest) => (Some("::".to_owned()), rest),
        None => (None, text),
    };
    (leading.into_iter())
        .chain(rest.split("::").map(str::to_owned))
        .collect()
}

/// The word clap's derive names a subcommand or a long flag by when the
/// code names none: the member's name in kebab case.
pub(super) fn clap_name(name: &str) -> String {
    name.to_kebab_case()
}
