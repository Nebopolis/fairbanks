//! The grammar's node kinds the reader reads as items, in one table, and
//! the questions about a node that every part of the reader asks.

use std::ops::Range;

use tree_sitter::Node;

use super::attrs::Attrs;
use fair_base::Has;

use crate::reader::{ItemKind, Limit, Parsing, Visibility, children, item_kind, text, walk};

/// How the reader reads one grammar node kind that is an item.
#[derive(Clone, Copy)]
pub(super) struct ItemNode {
    /// What it reads as. A function is a method or a test by its place and
    /// its attributes.
    kind: ItemKind,
    /// Where its name is.
    name: NameAt,
    /// Where its signature ends.
    signature: SignatureEnd,
    /// It reads as an item wherever items go, not only in its container.
    member: bool,
    /// It reads as an item with no name of its own even where the file's
    /// top does not parse.
    bare: bool,
}

/// Where an item's name is.
#[derive(Clone, Copy)]
enum NameAt {
    /// Its `name` field.
    Field,
    /// The last segment of the type an impl is for.
    ImplType,
    /// The first item its input declares.
    Input,
    /// It has none.
    None,
}

/// Where an item's signature ends.
#[derive(Clone, Copy)]
enum SignatureEnd {
    /// At its body.
    Body,
    /// At its value.
    Value,
    /// After its name.
    Name,
    /// After the name of the macro it calls.
    Macro,
    /// It is the whole item.
    Whole,
}

const fn read_as(kind: ItemKind, name: NameAt, signature: SignatureEnd) -> ItemNode {
    todo!()
}

const fn bare(kind: ItemKind, name: NameAt, signature: SignatureEnd) -> ItemNode {
    todo!()
}

/// Each grammar node kind the reader reads as an item, and how.
const ITEM_NODES: [(&str, ItemNode); 17] = [
    (
        "function_item",
        read_as(ItemKind::FUNCTION, NameAt::Field, SignatureEnd::Body),
    ),
    (
        "function_signature_item",
        read_as(ItemKind::FUNCTION, NameAt::Field, SignatureEnd::Whole),
    ),
    (
        "struct_item",
        read_as(ItemKind::STRUCT, NameAt::Field, SignatureEnd::Whole),
    ),
    (
        "enum_item",
        read_as(ItemKind::ENUM, NameAt::Field, SignatureEnd::Whole),
    ),
    (
        "union_item",
        read_as(ItemKind::UNION, NameAt::Field, SignatureEnd::Whole),
    ),
    (
        "trait_item",
        read_as(ItemKind::TRAIT, NameAt::Field, SignatureEnd::Body),
    ),
    (
        "type_item",
        read_as(ItemKind::TYPE_ALIAS, NameAt::Field, SignatureEnd::Whole),
    ),
    (
        "associated_type",
        read_as(ItemKind::TYPE_ALIAS, NameAt::Field, SignatureEnd::Whole),
    ),
    (
        "const_item",
        read_as(ItemKind::CONST, NameAt::Field, SignatureEnd::Value),
    ),
    (
        "static_item",
        read_as(ItemKind::STATIC, NameAt::Field, SignatureEnd::Value),
    ),
    (
        "mod_item",
        read_as(ItemKind::MODULE, NameAt::Field, SignatureEnd::Body),
    ),
    (
        "macro_definition",
        read_as(ItemKind::MACRO, NameAt::Field, SignatureEnd::Name),
    ),
    (
        "impl_item",
        read_as(ItemKind::IMPL, NameAt::ImplType, SignatureEnd::Body),
    ),
    (
        "foreign_mod_item",
        bare(ItemKind::EXTERN_BLOCK, NameAt::Input, SignatureEnd::Body),
    ),
    (
        "use_declaration",
        bare(ItemKind::USE, NameAt::None, SignatureEnd::Whole),
    ),
    (
        "extern_crate_declaration",
        bare(ItemKind::OTHER, NameAt::None, SignatureEnd::Whole),
    ),
    (
        "enum_variant",
        ItemNode {
            member: false,
            ..read_as(ItemKind::VARIANT, NameAt::Field, SignatureEnd::Whole)
        },
    ),
];

/// A macro called where an item goes.
const MACRO_CALL: ItemNode = read_as(ItemKind::MACRO_CALL, NameAt::Input, SignatureEnd::Macro);

impl ItemNode {
    /// How the reader reads `node`, or `None` when it is no item.
    pub(super) fn of(node: Node<'_>) -> Option<ItemNode> {
        todo!()
    }

    /// Whether `node` is an item where items go: a module's, an impl's or a
    /// trait's member, or an item a body declares.
    pub(super) fn member(node: Node<'_>) -> bool {
        todo!()
    }

    /// Whether `node` is an item wherever items go, a macro call aside.
    pub(super) fn declared(node: Node<'_>) -> bool {
        todo!()
    }

    /// What it reads as, with the attributes before it, as a member of an
    /// impl or a trait when `member` holds.
    pub(super) fn kind(self, attrs: &Attrs, member: bool) -> ItemKind {
        todo!()
    }

    /// Its name in `src`, or for an impl block the name of the type it
    /// implements. An underscore names nothing.
    pub(super) fn name(self, src: &str, node: Node<'_>) -> Option<String> {
        todo!()
    }

    /// Whether it reads as an item with no name of its own even where the
    /// file's top does not parse.
    pub(super) fn bare(self) -> bool {
        todo!()
    }

    /// The range of `node`'s signature: up to its body or value, and for an
    /// item whose fields or variants are its signature, all of it.
    pub(super) fn signature(self, node: Node<'_>) -> Range<usize> {
        todo!()
    }
}

/// The range of `node`'s signature, the whole node for one that is no item.
pub(super) fn signature_span(node: Node<'_>) -> Range<usize> {
    todo!()
}

pub(super) fn is_comment(kind: &str) -> bool {
    todo!()
}

pub(super) fn is_attribute(kind: &str) -> bool {
    todo!()
}

pub(super) fn is_literal(kind: &str) -> bool {
    todo!()
}

pub(super) fn is_macro_rules(token: &str) -> bool {
    todo!()
}

/// Whether a node holds a macro's flat tokens.
pub(super) fn is_token_group(kind: &str) -> bool {
    todo!()
}

/// The macro call a node is, which the grammar may wrap as a statement.
pub(super) fn macro_call(node: Node<'_>) -> Option<Node<'_>> {
    todo!()
}

/// Whether a comment or attribute speaks for the module around it.
pub(super) fn is_inner(node: Node<'_>) -> bool {
    todo!()
}

/// Whether a node's body closes with its own brace.
pub(super) fn closes(body: Node<'_>) -> bool {
    todo!()
}

/// Whether a node reads as an item that ends: with no trouble, or with trouble
/// under it and its own closing brace or semicolon last. That brace may be the
/// next item's.
fn whole(node: Node<'_>) -> bool {
    todo!()
}

/// Whether a string literal's contents, read as code through `parsing`,
/// declare an item, as when a stray quote takes in the next item. A
/// fragment parses as little more than tokens, so its tokens are read as a
/// macro's input is.
pub(super) fn holds_item(src: &str, literal: Node<'_>, parsing: &Parsing) -> bool {
    todo!()
}

/// Whether the brackets of the tokens under a node, which lie outside strings
/// and comments, match, each closing bracket only the last one open and of its
/// own kind, so a stray `)` cannot hide a lost `}`.
pub(super) fn brackets_match(src: &str, node: Node<'_>) -> bool {
    todo!()
}

/// The top level of a file: each node in order, and whether it can be read whole.
pub(super) fn top_level<'t>(src: &str, root: Node<'t>) -> Vec<(Node<'t>, bool)> {
    todo!()
}

/// The tokens under a node, in order, with no comments and each literal as one
/// token.
pub(super) fn tokens(node: Node<'_>) -> Vec<Node<'_>> {
    todo!()
}

/// What the one walk of a whole file gathers: its source with its comments
/// and attributes blanked to spaces, every offset kept, and each match arm,
/// in order.
pub(super) struct Blanked<'t> {
    pub(super) shown: String,
    pub(super) arms: Vec<Node<'t>>,
}

/// The one walk of the whole file `root` parses `src` into.
pub(super) fn blank<'t>(src: &str, root: Node<'t>) -> Blanked<'t> {
    todo!()
}

/// Text with its whitespace collapsed, a trailing semicolon or comma
/// dropped, and no comma before a bracket that closes or a body that opens,
/// as after a where clause.
pub(super) fn shown(text: &str) -> String {
    todo!()
}

/// The visibility a node states, when it states one.
pub(super) fn visibility_of(node: Node<'_>) -> Option<Visibility> {
    todo!()
}

/// The visibility a `visibility_modifier` node states: `pub` alone, one limited
/// to the crate (`pub(crate)`, `pub(in crate)`), or one with a narrower limit,
/// the module its path names.
pub(super) fn visibility(modifier: Node<'_>) -> Visibility {
    todo!()
}

/// The last segment of a type's path, past its references and generics.
pub(super) fn type_name(src: &str, node: Node<'_>) -> String {
    todo!()
}

/// The name of the first item declared under a node, as in an extern block
/// or a macro's input as in `bitflags!`.
pub(super) fn macro_item_name(src: &str, node: Node<'_>) -> Option<String> {
    todo!()
}

/// An item declared in a macro's flat tokens, or under any node read as
/// they are: its kind by the keyword that declares it, its name, its head
/// from that keyword, its body, and the items its body declares.
pub(super) struct MacroItem<'t> {
    pub(super) kind: ItemKind,
    pub(super) name: String,
    /// Start of the item including its outer attributes.
    pub(super) outer: usize,
    /// Its tokens up to its body or value, from its keyword, a `const`
    /// before `fn` among them.
    pub(super) head: Vec<Node<'t>>,
    /// A function's or a macro's group, or a constant's value. Empty for
    /// another kind, whose code no item holds.
    pub(super) body: Vec<Node<'t>>,
    /// Where it ends.
    pub(super) end: usize,
    /// Whether a flat `macro_rules!` carries an immediately preceding `#[macro_export]`.
    pub(super) macro_export: bool,
    /// Outer doc comment attached immediately above a flat `#[macro_export] macro_rules!`.
    pub(super) doc: Option<Box<str>>,
    /// The items its body declares, which lie inside it.
    pub(super) members: Vec<MacroItem<'t>>,
}

impl MacroItem<'_> {
    /// Whether the item around it holds it as a member: a function, a
    /// constant or a macro.
    pub(super) fn is_member(&self) -> bool {
        todo!()
    }

    /// Where it starts.
    pub(super) fn start(&self) -> usize {
        todo!()
    }
}

/// The items declared under `node`, read as a macro's flat tokens are, in
/// order: each group is read at its place, and an item's body holds the
/// items it declares, so no two overlap. A name is the next word past the
/// keyword, past `mut` and `!`, and an underscore names nothing.
pub(super) fn macro_items<'t>(src: &str, node: Node<'t>) -> Vec<MacroItem<'t>> {
    todo!()
}

fn read_macro_items<'t>(src: &str, node: Node<'t>, out: &mut Vec<MacroItem<'t>>) {
    todo!()
}

/// The item whose keyword is `kids[at]`, with the place past what it holds,
/// or `None` when no item starts there.
fn macro_item_at<'t>(
    src: &str,
    raw_kids: &[Node<'t>],
    kids: &[Node<'t>],
    at: usize,
) -> Option<(MacroItem<'t>, usize)> {
    todo!()
}

/// First attribute of a flat item, or the item itself.
fn flat_attrs_start(src: &str, kids: &[Node<'_>], mut at: usize) -> usize {
    todo!()
}

fn flat_macro_export_and_doc(
    src: &str,
    raw_kids: &[Node<'_>],
    attrs: &[Node<'_>],
) -> (bool, Option<Box<str>>) {
    todo!()
}

/// Whether a node is one token of a macro's flat tokens: a leaf, or a
/// literal whole.
fn is_leaf(node: Node<'_>) -> bool {
    todo!()
}

/// The type an impl block in flat tokens implements, from the tokens after
/// `impl`: the last word outside its generics.
fn impl_name<'s>(tokens: impl Iterator<Item = &'s str>) -> Option<String> {
    todo!()
}

/// Whether a character can be part of a name.
pub(super) fn is_word(c: char) -> bool {
    todo!()
}

/// Whether a token tree opens with `opener`.
pub(super) fn opens(tree: Node<'_>, opener: &str) -> bool {
    todo!()
}

/// How a macro's flat tokens read an item of a kind: what its tokens past
/// its keyword hold.
#[derive(Clone, Copy)]
pub(super) enum MacroRead {
    /// A type it implements, and nothing it holds.
    Impl,
    /// A head up to a body group, which holds the items it declares.
    Function,
    /// A type and a value up to `;`, read as text.
    Const,
    /// A macro definition's group, which holds the items it declares.
    Macro,
    /// Its name alone: a struct's, a union's, an enum's, a trait's, a type
    /// alias's, a static's or a module's.
    Plain,
}

impl MacroRead {
    /// Whether the item around it holds it as a member: a function, a
    /// constant or a macro, whose tokens a macro's flat tokens read whole.
    pub(super) fn member(self) -> bool {
        todo!()
    }
}

/// One row per kind of item, how a macro's flat tokens read it.
macro_rules! macro_read {
    ($($kind:ident: $read:ident;)*) => {$(
        impl Has<MacroRead> for item_kind::$kind {
            const FACTS: MacroRead = MacroRead::$read;
        }
    )*};
}

macro_read! {
    Function: Function;
    Method: Plain;
    Test: Plain;
    Struct: Plain;
    Union: Plain;
    Enum: Plain;
    Variant: Plain;
    Trait: Plain;
    Impl: Impl;
    TypeAlias: Plain;
    Const: Const;
    Static: Plain;
    Module: Plain;
    Macro: Macro;
    MacroCall: Plain;
    ExternBlock: Plain;
    Use: Plain;
    Other: Plain;
}
