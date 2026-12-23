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
    ItemNode {
        kind,
        name,
        signature,
        member: true,
        bare: false,
    }
}

const fn bare(kind: ItemKind, name: NameAt, signature: SignatureEnd) -> ItemNode {
    ItemNode {
        bare: true,
        ..read_as(kind, name, signature)
    }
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
        let kind = node.kind();
        let listed = ITEM_NODES.iter().find(|(grammar, _)| *grammar == kind);
        (listed.map(|(_, read)| *read)).or_else(|| macro_call(node).map(|_| MACRO_CALL))
    }

    /// Whether `node` is an item where items go: a module's, an impl's or a
    /// trait's member, or an item a body declares.
    pub(super) fn member(node: Node<'_>) -> bool {
        ItemNode::of(node).is_some_and(|read| read.member)
    }

    /// Whether `node` is an item wherever items go, a macro call aside.
    pub(super) fn declared(node: Node<'_>) -> bool {
        macro_call(node).is_none() && ItemNode::member(node)
    }

    /// What it reads as, with the attributes before it, as a member of an
    /// impl or a trait when `member` holds.
    pub(super) fn kind(self, attrs: &Attrs, member: bool) -> ItemKind {
        self.kind.refined(attrs.runs_as_test(), member)
    }

    /// Its name in `src`, or for an impl block the name of the type it
    /// implements. An underscore names nothing.
    pub(super) fn name(self, src: &str, node: Node<'_>) -> Option<String> {
        match self.name {
            NameAt::Field => (node.child_by_field_name("name"))
                .map(|name| text(src, name))
                .filter(|name| *name != "_")
                .map(str::to_owned),
            NameAt::ImplType => (node.child_by_field_name("type")).map(|ty| type_name(src, ty)),
            NameAt::Input => macro_item_name(src, macro_call(node).unwrap_or(node)),
            NameAt::None => None,
        }
    }

    /// Whether it reads as an item with no name of its own even where the
    /// file's top does not parse.
    pub(super) fn bare(self) -> bool {
        self.bare
    }

    /// The range of `node`'s signature: up to its body or value, and for an
    /// item whose fields or variants are its signature, all of it.
    pub(super) fn signature(self, node: Node<'_>) -> Range<usize> {
        let start = node.start_byte();
        let upto = |end: Option<usize>| start..end.unwrap_or(node.end_byte());
        match self.signature {
            SignatureEnd::Body => upto(node.child_by_field_name("body").map(|b| b.start_byte())),
            SignatureEnd::Value => upto(
                (children(node).into_iter())
                    .find(|k| k.kind() == "=")
                    .map(|v| v.start_byte()),
            ),
            SignatureEnd::Name => upto(node.child_by_field_name("name").map(|n| n.end_byte())),
            SignatureEnd::Macro => upto(
                (macro_call(node))
                    .and_then(|call| call.child_by_field_name("macro"))
                    .map(|name| name.end_byte()),
            ),
            SignatureEnd::Whole => node.byte_range(),
        }
    }
}

/// The range of `node`'s signature, the whole node for one that is no item.
pub(super) fn signature_span(node: Node<'_>) -> Range<usize> {
    ItemNode::of(node).map_or_else(|| node.byte_range(), |read| read.signature(node))
}

pub(super) fn is_comment(kind: &str) -> bool {
    matches!(kind, "line_comment" | "block_comment")
}

pub(super) fn is_attribute(kind: &str) -> bool {
    matches!(kind, "attribute_item" | "inner_attribute_item")
}

pub(super) fn is_literal(kind: &str) -> bool {
    matches!(
        kind,
        "string_literal" | "raw_string_literal" | "char_literal"
    )
}

pub(super) fn is_macro_rules(token: &str) -> bool {
    matches!(token, "macro_rules" | "macro_rules!")
}

/// Whether a node holds a macro's flat tokens.
pub(super) fn is_token_group(kind: &str) -> bool {
    matches!(
        kind,
        "token_tree" | "token_repetition" | "token_tree_pattern" | "token_repetition_pattern"
    )
}

/// The macro call a node is, which the grammar may wrap as a statement.
pub(super) fn macro_call(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "macro_invocation" => Some(node),
        "expression_statement" => node.child(0).filter(|c| c.kind() == "macro_invocation"),
        _ => None,
    }
}

/// Whether a comment or attribute speaks for the module around it.
pub(super) fn is_inner(node: Node<'_>) -> bool {
    node.kind() == "inner_attribute_item" || node.child_by_field_name("inner").is_some()
}

/// Whether a node's body closes with its own brace.
pub(super) fn closes(body: Node<'_>) -> bool {
    let last = children(body).pop();
    last.is_some_and(|l| l.kind() == "}" && !l.is_missing())
}

/// Whether a node reads as an item that ends: with no trouble, or with trouble
/// under it and its own closing brace or semicolon last. That brace may be the
/// next item's.
fn whole(node: Node<'_>) -> bool {
    if node.is_error() || node.is_missing() {
        return false;
    }
    !node.has_error()
        || children(node).pop().is_some_and(|last| {
            closes(last) || (matches!(last.kind(), ";" | "}") && !last.is_missing())
        })
}

/// Whether a string literal's contents, read as code through `parsing`,
/// declare an item, as when a stray quote takes in the next item. A
/// fragment parses as little more than tokens, so its tokens are read as a
/// macro's input is.
pub(super) fn holds_item(src: &str, literal: Node<'_>, parsing: &Parsing) -> bool {
    let parts = children(literal);
    let (Some(open), Some(close)) = (parts.first(), parts.last()) else {
        return false;
    };
    let Some(inside) = src.get(open.end_byte()..close.start_byte()) else {
        return false;
    };
    (parsing.rust(inside)).is_some_and(|tree| macro_item_name(inside, tree.root_node()).is_some())
}

/// Whether the brackets of the tokens under a node, which lie outside strings
/// and comments, match, each closing bracket only the last one open and of its
/// own kind, so a stray `)` cannot hide a lost `}`.
pub(super) fn brackets_match(src: &str, node: Node<'_>) -> bool {
    let (mut open, mut matched) = (Vec::new(), true);
    for token in tokens(node) {
        let wants = match text(src, token) {
            "{" | "(" | "[" => {
                open.extend(text(src, token).chars());
                continue;
            }
            "}" => '{',
            ")" => '(',
            "]" => '[',
            _ => continue,
        };
        if open.last() == Some(&wants) {
            open.pop();
        } else {
            matched = false;
        }
    }
    matched && open.is_empty()
}

/// The top level of a file: each node in order, and whether it can be read whole.
pub(super) fn top_level<'t>(src: &str, root: Node<'t>) -> Vec<(Node<'t>, bool)> {
    let readable = |node: Node<'t>| {
        // With no root to read under, a lone name or bracket is no item.
        let read = ItemNode::of(node);
        whole(node)
            && (!root.is_error()
                || read.is_some_and(ItemNode::bare)
                || read.is_some_and(|read| read.name(src, node).is_some()))
    };
    let nodes = children(root).into_iter();
    nodes.map(|node| (node, readable(node))).collect()
}

/// The tokens under a node, in order, with no comments and each literal as one
/// token.
pub(super) fn tokens(node: Node<'_>) -> Vec<Node<'_>> {
    let mut out = Vec::new();
    walk(node, |n| {
        let kind = n.kind();
        if is_comment(kind) {
            return false;
        }
        if is_literal(kind) {
            out.push(n);
            return false;
        }
        if n.child_count() == 0 && !n.is_missing() {
            out.push(n);
        }
        true
    });
    out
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
    let mut shown = src.to_owned();
    let mut arms = Vec::new();
    walk(root, |n| {
        let kind = n.kind();
        if is_comment(kind) || is_attribute(kind) {
            let range = n.byte_range();
            // A character becomes as many spaces as its bytes, so every offset stays.
            let blanked: String = (src[range.clone()].chars())
                .flat_map(|c| match c {
                    '\n' => std::iter::repeat_n('\n', 1),
                    c => std::iter::repeat_n(' ', c.len_utf8()),
                })
                .collect();
            shown.replace_range(range, &blanked);
            return false;
        }
        if kind == "match_arm" {
            arms.push(n);
        }
        true
    });
    Blanked { shown, arms }
}

/// Text with its whitespace collapsed, a trailing semicolon or comma
/// dropped, and no comma before a bracket that closes or a body that opens,
/// as after a where clause.
pub(super) fn shown(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(text.len());
    let trimmed = text.trim_end_matches(|c: char| c == ';' || c == ',' || c.is_whitespace());
    let mut chars = trimmed.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        let closes = |c: Option<char>| matches!(c, Some(')' | ']' | '}' | '>' | '{'));
        if c == ',' && (closes(next) || next == Some(' ') && closes(chars.clone().nth(1))) {
            continue;
        }
        if c == ' ' && (out.ends_with(['(', '[']) || matches!(next, Some(')' | ']'))) {
            continue;
        }
        out.push(c);
    }
    out
}

/// The visibility a node states, when it states one.
pub(super) fn visibility_of(node: Node<'_>) -> Option<Visibility> {
    let first = children(node).into_iter().next()?;
    (first.kind() == "visibility_modifier").then(|| visibility(first))
}

/// The visibility a `visibility_modifier` node states: `pub` alone, one limited
/// to the crate (`pub(crate)`, `pub(in crate)`), or one with a narrower limit,
/// the module its path names.
pub(super) fn visibility(modifier: Node<'_>) -> Visibility {
    /// The kinds of the steps of a path, in order.
    fn steps<'n>(node: Node<'n>, out: &mut Vec<&'n str>) {
        match node.kind() {
            "scoped_identifier" => {
                for part in children(node) {
                    steps(part, out);
                }
            }
            kind @ ("crate" | "self" | "super" | "identifier") => out.push(kind),
            _ => {}
        }
    }
    if modifier.child_count() == 1 {
        return Visibility::PUBLIC;
    }
    let mut path = Vec::new();
    for part in children(modifier) {
        steps(part, &mut path);
    }
    match path[..] {
        ["crate"] => Visibility::CRATE,
        ["crate", ref rest @ ..] => Visibility::Restricted(Limit::Below(rest.len())),
        _ if path.iter().all(|step| matches!(*step, "self" | "super")) => Visibility::Restricted(
            Limit::Up(path.iter().filter(|step| **step == "super").count()),
        ),
        _ => Visibility::Restricted(Limit::Below(path.len())),
    }
}

/// The last segment of a type's path, past its references and generics.
pub(super) fn type_name(src: &str, node: Node<'_>) -> String {
    let inner = match node.kind() {
        "generic_type" | "reference_type" => node.child_by_field_name("type"),
        "scoped_type_identifier" => node.child_by_field_name("name"),
        "dynamic_type" => node.child_by_field_name("trait"),
        _ => None,
    };
    inner.map_or_else(|| text(src, node).trim().to_owned(), |n| type_name(src, n))
}

/// The name of the first item declared under a node, as in an extern block
/// or a macro's input as in `bitflags!`.
pub(super) fn macro_item_name(src: &str, node: Node<'_>) -> Option<String> {
    macro_items(src, node)
        .into_iter()
        .next()
        .map(|item| item.name)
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
        self.kind.facts::<MacroRead>().member()
    }

    /// Where it starts.
    pub(super) fn start(&self) -> usize {
        self.head.first().map_or(self.end, Node::start_byte)
    }
}

/// The items declared under `node`, read as a macro's flat tokens are, in
/// order: each group is read at its place, and an item's body holds the
/// items it declares, so no two overlap. A name is the next word past the
/// keyword, past `mut` and `!`, and an underscore names nothing.
pub(super) fn macro_items<'t>(src: &str, node: Node<'t>) -> Vec<MacroItem<'t>> {
    let mut out = Vec::new();
    read_macro_items(src, node, &mut out);
    out
}

fn read_macro_items<'t>(src: &str, node: Node<'t>, out: &mut Vec<MacroItem<'t>>) {
    let raw_kids = children(node);
    let kids: Vec<Node<'t>> = (raw_kids.iter().copied())
        .filter(|k| !is_comment(k.kind()))
        .collect();
    let mut at = 0;
    while let Some(&kid) = kids.get(at) {
        if !is_leaf(kid) {
            read_macro_items(src, kid, out);
            at += 1;
            continue;
        }
        match macro_item_at(src, &raw_kids, &kids, at) {
            Some((item, next)) => {
                out.push(item);
                at = next;
            }
            None => at += 1,
        }
    }
}

/// The item whose keyword is `kids[at]`, with the place past what it holds,
/// or `None` when no item starts there.
fn macro_item_at<'t>(
    src: &str,
    raw_kids: &[Node<'t>],
    kids: &[Node<'t>],
    at: usize,
) -> Option<(MacroItem<'t>, usize)> {
    let word = |k: usize| kids.get(k).map(|&t| text(src, t));
    let start = at;
    let at = if word(at) == Some("const") && word(at + 1) == Some("fn") {
        at + 1
    } else {
        at
    };
    let keyword = word(at)?;
    let kind = if is_macro_rules(keyword) {
        ItemKind::MACRO
    } else {
        ItemKind::of_keyword(keyword)?
    };
    let reads = kind.facts::<MacroRead>();
    if let MacroRead::Impl = reads {
        let rest = kids[at + 1..].iter().flat_map(|&t| tokens(t));
        let name = impl_name(rest.map(|t| text(src, t)))?;
        let item = MacroItem {
            kind,
            name,
            outer: kids[at].start_byte(),
            head: vec![kids[at]],
            body: Vec::new(),
            end: kids[at].end_byte(),
            macro_export: false,
            doc: None,
            members: Vec::new(),
        };
        return Some((item, at + 1));
    }
    let named = (at + 1..kids.len()).find(|&k| !matches!(word(k), Some("mut" | "!")))?;
    let name = kids[named];
    let spelled = text(src, name);
    if !is_leaf(name) || !spelled.starts_with(is_word) || spelled == "_" {
        return None;
    }
    let group = |k: usize| kids.get(k).copied().filter(|g| !is_leaf(*g));
    let (head_end, body, next) = match reads {
        MacroRead::Macro => {
            let body: Vec<Node<'t>> = group(named + 1).into_iter().collect();
            let next = named + 1 + body.len();
            (named + 1, body, next)
        }
        MacroRead::Function => {
            let rest = (named + 1..kids.len()).take_while(|&k| word(k) != Some(";"));
            let opens_body = |k: usize| group(k).is_some_and(|g| opens(g, "{"));
            if let Some(k) = rest.clone().find(|&k| opens_body(k)) {
                (
                    k,
                    group(k).filter(|&g| closes(g)).into_iter().collect(),
                    k + 1,
                )
            } else {
                let end = rest.last().map_or(named + 1, |k| k + 1);
                (end, Vec::new(), end)
            }
        }
        MacroRead::Const => {
            if word(named + 1) != Some(":") {
                return None;
            }
            let semi = (named + 1..kids.len()).find(|&k| word(k) == Some(";"))?;
            let equals = (named + 1..semi).find(|&k| word(k) == Some("="))?;
            (equals, kids[equals + 1..semi].to_vec(), semi + 1)
        }
        MacroRead::Impl | MacroRead::Plain => (named + 1, Vec::new(), named + 1),
    };
    let head = kids[start..head_end].to_vec();
    let mut members = Vec::new();
    let nests = !matches!(reads, MacroRead::Const);
    for &part in body.iter().filter(|_| nests) {
        read_macro_items(src, part, &mut members);
    }
    let end = match reads {
        MacroRead::Const => kids[next - 1].end_byte(),
        MacroRead::Macro => body.last().map_or(name.end_byte(), Node::end_byte),
        MacroRead::Function | MacroRead::Impl | MacroRead::Plain => {
            (body.last().or(head.last())).map_or(name.end_byte(), Node::end_byte)
        }
    };
    let outer = flat_attrs_start(src, kids, start);
    let (macro_export, doc) = if matches!(reads, MacroRead::Macro) {
        flat_macro_export_and_doc(src, raw_kids, &kids[outer..start])
    } else {
        (false, None)
    };
    let item = MacroItem {
        kind,
        name: spelled.to_owned(),
        outer: kids[outer].start_byte(),
        head,
        body,
        end,
        macro_export,
        doc,
        members,
    };
    Some((item, next))
}

/// First attribute of a flat item, or the item itself.
fn flat_attrs_start(src: &str, kids: &[Node<'_>], mut at: usize) -> usize {
    while at >= 2
        && text(src, kids[at - 2]) == "#"
        && kids[at - 1].kind() == "token_tree"
        && opens(kids[at - 1], "[")
    {
        at -= 2;
    }
    at
}

fn flat_macro_export_and_doc(
    src: &str,
    raw_kids: &[Node<'_>],
    attrs: &[Node<'_>],
) -> (bool, Option<Box<str>>) {
    let mut macro_export = false;
    for pair in attrs.rchunks_exact(2) {
        let inner: Vec<Node<'_>> = children(pair[1])
            .into_iter()
            .filter(|c| !is_comment(c.kind()))
            .collect();
        let inner = inner.get(1..inner.len().saturating_sub(1)).unwrap_or(&[]);
        if let Some(first) = inner.first() {
            let head = text(src, *first);
            if head == "macro_export" {
                macro_export = true;
            } else if head == "cfg"
                && inner.get(1).is_some_and(|g| {
                    g.kind() == "token_tree" && super::attrs::is_cfg_test_tree(src, *g)
                })
            {
                return (false, None);
            }
        }
    }
    if !macro_export {
        return (false, None);
    }
    let attr_start = attrs[0].start_byte();
    let Some(raw_pos) = raw_kids.iter().position(|n| n.start_byte() == attr_start) else {
        return (true, None);
    };
    let mut chunks = Vec::new();
    for &prev in raw_kids[..raw_pos].iter().rev() {
        let kind = prev.kind();
        if is_comment(kind) {
            let (comment_kind, body) = super::slices::classify_comment(kind, text(src, prev));
            match comment_kind {
                crate::reader::CommentKind::OuterDoc => chunks.push(body),
                crate::reader::CommentKind::InnerDoc => break,
                crate::reader::CommentKind::Line | crate::reader::CommentKind::Block => {}
            }
        } else {
            break;
        }
    }
    if chunks.is_empty() {
        return (true, None);
    }
    chunks.reverse();
    (true, Some(chunks.join("\n").into_boxed_str()))
}

/// Whether a node is one token of a macro's flat tokens: a leaf, or a
/// literal whole.
fn is_leaf(node: Node<'_>) -> bool {
    node.child_count() == 0 || is_literal(node.kind())
}

/// The type an impl block in flat tokens implements, from the tokens after
/// `impl`: the last word outside its generics.
fn impl_name<'s>(tokens: impl Iterator<Item = &'s str>) -> Option<String> {
    let (mut depth, mut name) = (0, None);
    for token in tokens {
        match token {
            "{" | ";" | "where" => break,
            "<" => depth += 1,
            ">" => depth -= 1,
            ">>" => depth -= 2,
            "for" if depth == 0 => name = None,
            word if depth == 0 && word.starts_with(is_word) && !matches!(word, "dyn" | "mut") => {
                name = Some(word);
            }
            _ => {}
        }
    }
    name.map(str::to_owned)
}

/// Whether a character can be part of a name.
pub(super) fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether a token tree opens with `opener`.
pub(super) fn opens(tree: Node<'_>, opener: &str) -> bool {
    children(tree).first().is_some_and(|c| c.kind() == opener)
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
        match self {
            MacroRead::Function | MacroRead::Const | MacroRead::Macro => true,
            MacroRead::Impl | MacroRead::Plain => false,
        }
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
