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
        todo!()
    }
}

impl Attr {
    /// The attribute an attribute item holds, outer or inner.
    fn of(src: &str, item: Node<'_>) -> Option<Attr> {
        todo!()
    }

    /// Whether its path is the one word `path`.
    fn is(&self, path: &str) -> bool {
        todo!()
    }

    /// Whether it builds what it marks only for tests: `cfg(test)` or a compound predicate such as
    /// `cfg(all(test, ...))` that cannot hold outside test builds.
    fn is_cfg_test(&self) -> bool {
        todo!()
    }
}

impl Attrs {
    pub(super) fn before(src: &str, node: Node<'_>) -> Attrs {
        todo!()
    }

    fn args<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a AttrArg> {
        todo!()
    }

    pub(super) fn has(&self, path: &str) -> bool {
        todo!()
    }

    pub(super) fn has_key(&self, path: &str, key: &str) -> bool {
        todo!()
    }

    pub(super) fn value(&self, path: &str, key: &str) -> Option<String> {
        todo!()
    }

    pub(super) fn has_non_empty_value(&self, path: &str, key: &str) -> bool {
        todo!()
    }

    /// Whether a derive names one of `names`, by its last step.
    pub(super) fn derives(&self, names: &[&str]) -> bool {
        todo!()
    }

    pub(super) fn conditional(&self) -> bool {
        todo!()
    }

    /// Packing may lower field alignment, including in `repr(C, packed(N))`.
    pub(super) fn may_pack(&self) -> bool {
        todo!()
    }

    /// Inner attributes apply to the whole file or body.
    pub(super) fn inner(src: &str, holder: Node<'_>) -> Self {
        todo!()
    }

    /// The newtype named by the foundation's Is derive, qualified or imported directly.
    pub(super) fn is_owner(&self, imported: bool) -> Option<String> {
        todo!()
    }

    /// Is gives a unit constant public reach by default. An explicit reach is a Rust
    /// visibility, read by the same grammar and rule as a written constant's.
    pub(super) fn built_visibility(&self, parsing: &Parsing) -> Option<Visibility> {
        todo!()
    }

    /// Last-segment names listed across every outer `#[derive(...)]` attribute on the item.
    pub(super) fn derive_names(&self) -> Box<[String]> {
        todo!()
    }

    /// Whether a derive of clap's prints the item's outer docs as the command line's help.
    pub(super) fn prints_docs(&self) -> bool {
        todo!()
    }

    /// Whether it derives serde's traits or carries a `serde` attribute.
    fn is_serde_form(&self) -> bool {
        todo!()
    }

    /// Whether one builds the item only for tests.
    pub(super) fn cfg_test(&self) -> bool {
        todo!()
    }

    /// A single `#[cfg(test)]`, with no other condition or redirection.
    pub(super) fn only_cfg_test(&self) -> bool {
        todo!()
    }

    /// Whether one runs the function as a test: `test`, or a path that ends
    /// with it, such as `tokio::test`.
    pub(super) fn runs_as_test(&self) -> bool {
        todo!()
    }
}

/// Whether an inner attribute of `holder`, a file or a body, builds what it
/// holds only for tests.
pub(super) fn inner_cfg_test(src: &str, holder: Node<'_>) -> bool {
    todo!()
}

/// Whether `item` (an `attribute_item` or `inner_attribute_item`) requires `cfg(test)`.
pub(super) fn is_cfg_test_attr_node(src: &str, item: Node<'_>) -> bool {
    todo!()
}

/// Start of the item including outer attributes, and its outer doc comments in source order.
pub(super) fn outer(src: &str, node: Node<'_>) -> (usize, Option<Box<str>>) {
    todo!()
}

/// The type paths of every outer `#[...facts(...)]` attribute on `node` that specifies
/// `of = <path>`, accepting optional `phrased` in any argument position as `fair-derive` does.
pub(super) fn facts_targets(src: &str, node: Node<'_>) -> Vec<TypePath> {
    todo!()
}

/// Proc-macro export metadata when `node` (a `function_item`) carries `#[proc_macro]`,
/// `#[proc_macro_attribute]`, or `#[proc_macro_derive(Name, ...)]`.
pub(super) fn proc_macro_export(
    src: &str,
    node: Node<'_>,
    fn_name: Option<&str>,
    doc: Option<Box<str>>,
) -> Option<ProcMacroExport> {
    todo!()
}

fn inner_non_comment_tokens(tree: Node<'_>) -> Vec<Node<'_>> {
    todo!()
}

pub(super) fn is_cfg_test_tree(src: &str, tree: Node<'_>) -> bool {
    todo!()
}

fn cfg_predicate_requires_test(src: &str, tokens: &[Node<'_>]) -> bool {
    todo!()
}

fn facts_of_target(src: &str, item: Node<'_>) -> Option<TypePath> {
    todo!()
}

/// The path of plain words `tokens` write, such as `of`'s value.
fn path_written(src: &str, tokens: &[Node<'_>]) -> Option<TypePath> {
    todo!()
}

/// Decodes a literal string doc attribute (`#[doc = "..."]` or `#![doc = "..."]`),
/// returning the string-literal node and its decoded value. Non-literal forms such as
/// `#[doc(hidden)]` or `#[doc = include_str!(...)]`, and malformed attributes, return `None`.
pub(super) fn doc_attr_literal<'t>(src: &str, node: Node<'t>) -> Option<(Node<'t>, String)> {
    todo!()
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
        todo!()
    }

    /// Parses one comma-separated nested attribute entry from inside a `cfg_attr(...)` token tree.
    pub(super) fn from_tokens(src: &str, tokens: &[Node<'a>]) -> Option<MetaAttr<'a>> {
        todo!()
    }

    /// The final segment of the attribute path (e.g. `allow`, `expect`, `cfg_attr`).
    pub(super) fn leaf_name(&self) -> Option<&str> {
        todo!()
    }

    /// Whether this attribute names `lint` among its non-metadata lint arguments.
    pub(super) fn has_lint(&self, lint: &str) -> bool {
        todo!()
    }

    /// Whether this attribute carries a non-empty `reason = "..."` argument.
    pub(super) fn has_non_empty_reason(&self) -> bool {
        todo!()
    }

    /// Splits a `cfg_attr(predicate, attr1, attr2, ...)` attribute into its predicate tokens and
    /// each nested attribute's token slice.
    pub(super) fn cfg_attr_parts(&self) -> Option<(Vec<Node<'a>>, Vec<Vec<Node<'a>>>)> {
        todo!()
    }
}

/// Whether a `cfg_attr` predicate token slice is strictly the bare `test` predicate.
pub(super) fn is_test_predicate(src: &str, predicate: &[Node<'_>]) -> bool {
    todo!()
}

/// Returns the deduplicated lint names listed in inner `#![<level>(...)]` attributes directly
/// under `holder` (skipping key-value metadata arguments such as `reason = "..."`). Does NOT
/// descend into `cfg_attr`, so conditional `forbid`/`deny` attributes cannot satisfy unconditional
/// crate-root lint requirements.
pub(super) fn inner_lint_args(src: &str, holder: Node<'_>, level: &str) -> Vec<Box<str>> {
    todo!()
}

/// Returns the deduplicated lint names listed in inner `#![warn(...)]` attributes directly under
/// `holder`, descending recursively into non-`test` `#![cfg_attr(..., warn(...))]` wrappers while
/// exempting bare `#![cfg_attr(test, ...)]`.
pub(super) fn inner_warn_args(src: &str, holder: Node<'_>) -> Vec<Box<str>> {
    todo!()
}

fn collect_warn_meta(src: &str, meta: &MetaAttr<'_>, out: &mut Vec<Box<str>>) {
    todo!()
}

/// The words of a path, with no `::` between them.
pub(super) fn steps(src: &str, path: Node<'_>) -> Vec<String> {
    todo!()
}

/// The arguments at the top of an attribute's token tree, parted by its
/// commas.
fn arguments(src: &str, tree: Node<'_>) -> Vec<AttrArg> {
    todo!()
}

/// An argument's value: a string literal's text, or else the code its
/// tokens span.
fn argument_value(src: &str, tokens: &[Node<'_>]) -> Option<String> {
    todo!()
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
    todo!()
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
        todo!()
    }

    /// Whether serde flattens the member that carries `own`.
    pub(super) fn flattens(&self, own: &Attrs) -> bool {
        todo!()
    }

    /// The paths of the helper functions serde calls for the member that carries `own`, as
    /// written: its `deserialize_with` and `serialize_with`, and the two functions of its `with`
    /// module.
    pub(super) fn plumbing(&self, own: &Attrs) -> Vec<Vec<String>> {
        todo!()
    }

    /// The name serde writes the member `name`, which carries `own`, as: its `rename`, else its
    /// holder's `rename_all` case; none where serde writes no names here, or skips the member or,
    /// for a variant, writes it untagged.
    pub(super) fn spells(&self, own: &Attrs, name: &str, named: MemberForm) -> Option<String> {
        todo!()
    }
}

/// The segments of the path `text` an attribute writes, where a leading `::` is a segment of its
/// own, as a reference's path reads.
fn written_path(text: &str) -> Vec<String> {
    todo!()
}

/// The word clap's derive names a subcommand or a long flag by when the
/// code names none: the member's name in kebab case.
pub(super) fn clap_name(name: &str) -> String {
    todo!()
}
