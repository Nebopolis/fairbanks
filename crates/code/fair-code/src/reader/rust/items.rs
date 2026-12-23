//! A Rust file's items read once from its parse: each top-level entry, and
//! each item with its symbol, kind, visibility, signature, references,
//! members, body, tokens and fingerprint, beside the node each was read
//! from while the parse lives. A function, a constant or a macro in a
//! macro's input or definition is read from the macro's flat tokens as a
//! member of the item whose code holds it, so a macro nobody invokes still
//! declares it. Each token is read once, by the innermost item whose code
//! it is.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use tree_sitter::{Node, Tree};

use super::attrs::{self, Attrs};
use super::macros::{ExpandedTraitImpl, MacroTable};
use super::nodes::{
    ItemNode, MacroItem, MacroRead, blank, brackets_match, closes, holds_item, is_attribute,
    is_comment, is_inner, is_literal, macro_call, opens, shown, signature_span, tokens, top_level,
    visibility_of,
};
use super::refs::Refs;
use super::shape::Shapes;
use crate::reader::items::{
    Address, CodeRef, Factory, FactsEntry, FileText, ItemFlags, OwnTokens, Part, RefShape,
    SelfValues, Tok,
};
use crate::reader::symbol::{Step, StepName};
use crate::reader::{
    Body, CodeIdent, CodeItem, CodeItems, CodeType, Entry, FactsMethod, Fingerprint, ImplShape,
    ItemKind, ItemShape, Limit, NameCase, Parsing, PathSegment, ProcMacroExport, Symbol, TypePath,
    Unread, Visibility, children, text, walk,
};

/// A file's items with the parse nodes they were read from, which live as
/// long as the parse, and the file's match arms.
pub(super) struct Parsed<'t> {
    pub(super) items: CodeItems,
    /// Each entry's nodes, `None` for text that is no item.
    nodes: Vec<Option<Nodes<'t>>>,
    /// Each match arm in the file, in order.
    pub(super) arms: Vec<Node<'t>>,
}

/// An item's node, and its members' in the order of its members.
struct Nodes<'t> {
    /// Only unconditional source declarations may supply a value.
    unconditional: Option<Attrs>,
    at: NodeAt<'t>,
    members: Vec<Nodes<'t>>,
}

/// What an item was read from.
#[derive(Clone)]
pub(super) enum NodeAt<'t> {
    /// Its node.
    Node(Node<'t>),
    /// A constant in a macro's flat tokens, by the span of its value.
    Tokens(Range<usize>),
    /// A function or a macro in a macro's flat tokens, which has no node
    /// of its own.
    Flat,
}

impl<'t> NodeAt<'t> {
    /// Its node, where it has one.
    pub(super) fn node(&self) -> Option<Node<'t>> {
        match self {
            NodeAt::Node(node) => Some(*node),
            NodeAt::Tokens(_) | NodeAt::Flat => None,
        }
    }
}

/// What an address that holds no node was read from.
const NO_NODE: NodeAt<'static> = NodeAt::Flat;

impl<'t> Parsed<'t> {
    /// What the item at `at` was read from.
    pub(super) fn node(&self, at: &Address) -> &NodeAt<'t> {
        let mut steps = at.steps();
        let first = steps
            .next()
            .and_then(|entry| self.nodes.get(entry)?.as_ref());
        let found = steps.try_fold(first, |nodes, member| Some(nodes?.members.get(member)));
        found.flatten().map_or(&NO_NODE, |nodes| &nodes.at)
    }
}

/// The items of a file's text as far as its parse `tree` reads, a fragment
/// parsed through `parsing`. Every item of a file that is test code is test
/// code: one its package's tests or benches hold, `in_tests`, or one whose
/// head says it is built only for tests.
pub(super) fn read<'t>(
    src: &Arc<str>,
    tree: &'t Tree,
    in_tests: bool,
    parsing: &Parsing,
    macros: &MacroTable,
) -> Parsed<'t> {
    let root = tree.root_node();
    let blanked = blank(src, root);
    let inner = Attrs::inner(src, root);
    let reading = ItemReading {
        conditional: inner.conditional(),
        src,
        text: FileText(Arc::clone(src)),
        shown: blanked.shown,
        parsing,
        macros,
    };
    let tested = in_tests || inner.cfg_test();
    let top: Arc<[Step]> = Arc::new([]);
    let at_top = Within::module(
        Around {
            owners: &top,
            names: &[],
        },
        tested,
    );
    let mut out: Vec<Entry> = Vec::new();
    let mut nodes: Vec<Option<Nodes<'t>>> = Vec::new();
    let mut extras = Extras::default();
    // Whether the last entry is a run of text that could not be read.
    let mut rough = false;
    let mut start = 0;
    for (node, readable) in top_level(src, root) {
        let kind = node.kind();
        if is_comment(kind) || is_attribute(kind) || (kind == "empty_statement" && out.is_empty()) {
            // The file's header is no item's, or it would move with the item.
            if out.is_empty() && is_inner(node) {
                start = node.end_byte();
            }
            continue;
        }
        match out.last_mut() {
            Some(last) if (!readable && rough) || kind == "empty_statement" => {
                last.ending(node.end_byte());
            }
            _ => {
                let (entry, read) = if readable {
                    let (item, read) = reading.item(node, &at_top, &mut extras);
                    (Entry::Item(item), Some(read))
                } else {
                    (Entry::Unread(Unread::new(node.byte_range())), None)
                };
                out.push(entry.starting(start));
                nodes.push(read);
                rough = !readable;
            }
        }
        start = node.end_byte();
    }
    disambiguate_impls(&mut out);
    let mut items = CodeItems::new(out);
    if !tested && !inner.conditional() {
        items.self_values = self_values(parsing, items.entries(), &nodes);
    }
    items.set_facts_methods(extras.facts_methods);
    items.set_proc_macro_exports(extras.proc_macro_exports);
    Parsed {
        items,
        nodes,
        arms: blanked.arms,
    }
}

/// Only a bare local type and an unconditional declaration in the same module establish ownership.
fn self_values(
    parsing: &Parsing,
    entries: &[Entry],
    nodes: &[Option<Nodes<'_>>],
) -> BTreeMap<Symbol, SelfValues> {
    let declarations = entries.iter().zip(nodes).filter_map(|(entry, nodes)| {
        let item = entry.item()?;
        let nodes = nodes.as_ref()?;
        Some((item, nodes, nodes.at.node()?))
    });
    let mut imported = false;
    let mut shadowed = false;
    let mut owners = BTreeMap::new();
    for (item, read, node) in declarations.clone() {
        shadowed |=
            item.name_str() == Some("fair_base") || node.kind() == "extern_crate_declaration";
        if node.kind() == "use_declaration" {
            for reference in &item.refs {
                match &reference.shape {
                    RefShape::Glob => shadowed = true,
                    RefShape::Import(name) if CodeIdent::bare(name) == "fair_base" => {
                        shadowed = true;
                    }
                    RefShape::Import(name) if CodeIdent::bare(name) == "Is" => {
                        if reference.path == ["fair_base", "Is"] && read.unconditional.is_some() {
                            imported = true;
                        } else {
                            shadowed = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if matches!(node.kind(), "struct_item" | "enum_item")
            && read.unconditional.is_some()
            && let Some(name) = item.name_str()
        {
            owners.insert(name, item);
        }
    }
    let mut constants: BTreeMap<Symbol, SelfValues> = BTreeMap::new();
    for (item, nodes, node) in declarations {
        let Some(attrs) = &nodes.unconditional else {
            continue;
        };
        if node.kind() == "mod_item" {
            child_factories(item, nodes, &owners, &mut constants);
            continue;
        }
        let owner = match item.shape() {
            Some(ItemShape::Impl(block)) if block.implements.is_none() => {
                let CodeType::Path(path) = &block.ty else {
                    continue;
                };
                path.single_bare_name().map(str::to_owned)
            }
            Some(ItemShape::Variants { .. }) if !shadowed => attrs.is_owner(imported),
            _ => continue,
        };
        let Some(owner) = owner else { continue };
        let Some(&ty) = owners.get(owner.as_str()) else {
            continue;
        };
        let Some(symbol) = ty.symbol() else {
            continue;
        };
        let values = constants.entry(symbol.clone()).or_default();
        if node.kind() == "impl_item" {
            factories(item, nodes, &owner, false, values);
        } else if !attrs.has_key("is", "no_eq")
            && let Some(field) = ty.shape().and_then(ItemShape::newtype_field)
            && let Some(inner) = field.whole_path().and_then(TypePath::single_bare_name)
            && item.name_str() == Some(inner)
        {
            values.equality = true;
        }
        for (member, read) in item.members().iter().zip(&nodes.members) {
            let (Some(at), Some(attrs), Some(name)) =
                (read.at.node(), &read.unconditional, member.name())
            else {
                continue;
            };
            match at.kind() {
                "const_item"
                    if let Some(ItemShape::Value(CodeType::Path(ty))) = member.shape()
                        && ty
                            .single_bare_name()
                            .is_some_and(|ty| ty == "Self" || ty == owner) =>
                {
                    values.declared.push((name.clone(), member.visibility()));
                }
                "enum_variant"
                    if at.child_by_field_name("body").is_none()
                        && let Some(reach) = attrs.built_visibility(parsing) =>
                {
                    values.built.push((NameCase::Upper.ident(name), reach));
                }
                _ => {}
            }
        }
    }
    constants
}

fn child_factories(
    item: &CodeItem,
    nodes: &Nodes<'_>,
    owners: &BTreeMap<&str, &CodeItem>,
    constants: &mut BTreeMap<Symbol, SelfValues>,
) {
    for (block, read) in item.members().iter().zip(&nodes.members) {
        let Some(ItemShape::Impl(imp)) = block.shape() else {
            continue;
        };
        let CodeType::Path(of) = &imp.ty else {
            continue;
        };
        let owner = of.last_name();
        if imp.implements.is_none()
            && read.unconditional.is_some()
            && qualified(of, "super", owner)
            && let Some(symbol) = owners.get(owner).and_then(|ty| ty.symbol())
        {
            factories(
                block,
                read,
                owner,
                true,
                constants.entry(symbol.clone()).or_default(),
            );
        }
    }
}

fn qualified(path: &TypePath, scope: &str, owner: &str) -> bool {
    path.segment_names().eq([scope, owner])
        && path
            .segments()
            .all(|s| s.args.is_empty() && s.bindings.is_empty())
}

/// Only direct members of an unconditional inherent impl can construct a value.
/// An impl in a child must explicitly name its parent’s type.
fn factories(
    block: &CodeItem,
    read: &Nodes<'_>,
    owner: &str,
    child: bool,
    values: &mut SelfValues,
) {
    for (member, nodes) in block.members().iter().zip(&read.members) {
        let (Some(ItemShape::Fn(sig)), Some(name), Some(_), Some(_)) = (
            member.shape(),
            member.name(),
            nodes.at.node(),
            &nodes.unconditional,
        ) else {
            continue;
        };
        let Some(CodeType::Path(result)) = sig.gives() else {
            continue;
        };
        if !sig.can_construct() || !sig.params.is_empty() {
            continue;
        }
        let root_only = qualified(result, "crate", owner);
        let local = if child {
            qualified(result, "super", owner)
        } else {
            result.single_bare_name() == Some(owner) || qualified(result, "self", owner)
        };
        if !root_only && !local && !result.is_self() {
            continue;
        }
        let reach = match member.visibility() {
            Visibility::Restricted(Limit::Up(1)) if child => Visibility::Private,
            Visibility::Restricted(_) | Visibility::Private if child => continue,
            visibility => visibility,
        };
        values.factories.push(Factory {
            name: name.clone(),
            reach,
            root_only,
        });
    }
}

/// Gives each impl block sharing its owners, type and trait with an earlier one in the file a distinct occurrence number.
fn disambiguate_impls(entries: &mut [Entry]) {
    fn visit(item: &mut CodeItem, counts: &mut BTreeMap<Symbol, u32>) {
        if let Some(symbol) = item.symbol.as_mut()
            && symbol.is_impl()
        {
            let count = counts.entry(symbol.clone()).or_insert(0);
            symbol.set_impl_nth(*count);
            *count = count.saturating_add(1);
        }
        for member in &mut item.members {
            visit(member, counts);
        }
    }
    let mut counts: BTreeMap<Symbol, u32> = BTreeMap::new();
    for entry in entries {
        if let Entry::Item(item) = entry {
            visit(item, &mut counts);
        }
    }
}

/// The items around an item: the steps of its owners, which its symbol
/// starts with, and their names, which its body blanks as it does its own.
#[derive(Clone, Copy)]
struct Around<'w> {
    owners: &'w Arc<[Step]>,
    names: &'w [&'w str],
}

/// Where an item stands in the file.
struct Within<'w> {
    around: Around<'w>,
    /// The generic names its enclosing items declare.
    generics: &'w [String],
    /// Whether it belongs to an impl or a trait.
    member: bool,
    /// Its visibility when it states none.
    visibility: Visibility,
    /// Whether it lies in test code.
    tested: bool,
}

impl<'w> Within<'w> {
    /// In a module, an extern block or a body, or at a file's top.
    fn module(around: Around<'w>, tested: bool) -> Within<'w> {
        Within {
            around,
            generics: &[],
            member: false,
            visibility: Visibility::PRIVATE,
            tested,
        }
    }

    /// In an impl or a trait that declares `generics`, as visible as
    /// `visibility` when it states nothing.
    fn member(
        around: Around<'w>,
        generics: &'w [String],
        visibility: Visibility,
        tested: bool,
    ) -> Within<'w> {
        Within {
            around,
            generics,
            member: true,
            visibility,
            tested,
        }
    }

    /// A variant of an enum that declares `generics`, as visible as the
    /// enum.
    fn variant(
        around: Around<'w>,
        generics: &'w [String],
        visibility: Visibility,
        tested: bool,
    ) -> Within<'w> {
        Within {
            generics,
            visibility,
            ..Within::module(around, tested)
        }
    }

    /// The items around a member of the item that has the step `owner`,
    /// if it has one, and the name `name`.
    fn owning<'n>(
        &'n self,
        owner: Option<Step>,
        name: Option<&'n str>,
    ) -> (Arc<[Step]>, Vec<&'n str>) {
        let owners = match owner {
            Some(step) => Symbol::owning(self.around.owners, step),
            None => Arc::clone(self.around.owners),
        };
        let mut names = self.around.names.to_vec();
        names.extend(name);
        (owners, names)
    }
}

/// One file's text, to read its items from.
struct ItemReading<'s> {
    conditional: bool,
    src: &'s str,
    /// The text each item keeps, which its tokens index.
    text: FileText,
    /// The source with comments and attributes blanked.
    shown: String,
    /// What parses a string that may hold an item.
    parsing: &'s Parsing,
    /// Resolved `macro_rules!` trait-impl templates in scope for this file.
    macros: &'s MacroTable,
}

/// Side-table metadata gathered in source order during the single AST walk of a file.
#[derive(Default)]
struct Extras {
    facts_methods: Vec<FactsEntry>,
    proc_macro_exports: Vec<ProcMacroExport>,
}

/// What an item's head says: its name, its kind, whether it is test code,
/// and its visibility.
struct Head {
    name: Option<String>,
    kind: ItemKind,
    tested: bool,
    visibility: Visibility,
}

impl ItemReading<'_> {
    /// The item `node` is, standing as `within` says, with the nodes it and
    /// its members were read from.
    fn item<'t>(
        &self,
        node: Node<'t>,
        within: &Within<'_>,
        extras: &mut Extras,
    ) -> (CodeItem, Nodes<'t>) {
        let attrs = Attrs::before(self.src, node);
        let body_attrs = node
            .child_by_field_name("body")
            .map(|body| Attrs::inner(self.src, body));
        let head = self.head(node, within, &attrs, body_attrs.as_ref());
        let (own, owner) = self.steps(node, head.name.as_deref());
        let (owners, names) = within.owning(owner, head.name.as_deref());
        let around = Around {
            owners: &owners,
            names: &names,
        };
        let mut refs = Refs::new(self.src, within.generics);
        refs.generics_of(node);
        let shape = Shapes::new(self.src, &refs.generics).of(node).map(Box::new);
        let (start, doc) = attrs::outer(self.src, node);
        self.record_extras(node, (&head, &owners), doc.as_deref(), extras);
        let mut members = self.parts(node, &head, around, &mut refs, extras);
        let nested = Within::module(around, head.tested);
        let (inner, flat) = (
            std::mem::take(&mut refs.inner),
            std::mem::take(&mut refs.flat),
        );
        members.extend(inner.into_iter().map(|n| self.item(n, &nested, extras)));
        members.extend(flat.iter().map(|f| self.macro_item(f, &nested)));
        self.append_macro_impls(node, within.around.owners, head.tested, &mut members);
        members.sort_by_key(|(member, _)| member.span.start);
        let (members, read): (Vec<CodeItem>, Vec<Nodes<'t>>) = members.into_iter().unzip();
        let signature = self.signature(node, head.kind, &members);
        let own_name = head.name.as_deref();
        let mut stream = Stream::new(self.src, within.around.names, own_name, &members);
        stream.walk(node, signature_span(node).end);
        let (tokens, fingerprint) = stream.finish(&self.text);
        let item = CodeItem {
            symbol: own.map(|own| Symbol::new(Arc::clone(within.around.owners), own)),
            span: node.byte_range(),
            written: start..node.end_byte(),
            line: Some(crate::reader::line(node.start_position().row)),
            flags: ItemFlags::EMPTY
                .with(ItemFlags::TEST, head.tested || head.kind.is_test())
                .with(
                    ItemFlags::BORROW_FIELDS,
                    node.kind() == "struct_item" && !attrs.may_pack(),
                )
                .with(
                    ItemFlags::GENERIC,
                    node.child_by_field_name("type_parameters").is_some(),
                )
                .with(
                    ItemFlags::CONDITIONAL,
                    self.conditional
                        || attrs.conditional()
                        || body_attrs.as_ref().is_some_and(Attrs::conditional),
                )
                .with(
                    ItemFlags::INLINE_MODULE,
                    node.kind() == "mod_item" && node.child_by_field_name("body").is_some(),
                )
                .with(
                    ItemFlags::TEST_MODULE,
                    node.kind() == "mod_item" && attrs.only_cfg_test(),
                )
                .with(ItemFlags::DERIVES_DEFAULT, attrs.derives(&["Default"]))
                .with(ItemFlags::SHOULD_PANIC, attrs.has("should_panic"))
                .with(ItemFlags::MUST_USE, attrs.has("must_use"))
                .with(ItemFlags::NON_EXHAUSTIVE, attrs.has("non_exhaustive"))
                .with(
                    ItemFlags::MACRO_EXPORT,
                    node.kind() == "macro_definition" && attrs.has("macro_export"),
                ),
            kind: head.kind,
            visibility: head.visibility,
            signature,
            refs: refs.out,
            body: (node.kind() == "function_item")
                .then(|| node.child_by_field_name("body"))
                .flatten()
                .filter(|body| {
                    opens(*body, "{") && closes(*body) && body.end_byte() >= body.start_byte() + 2
                })
                .map(|body| self.body(body)),
            members,
            fingerprint,
            tokens,
            text: self.text.clone(),
            stated: None,
            shape,
            derives: attrs.derive_names(),
            doc,
        };
        let read = Nodes {
            unconditional: (item.unconditional() && !item.has_generic_parameters())
                .then_some(attrs),
            at: NodeAt::Node(node),
            members: read,
        };
        (item, read)
    }

    /// Records `#[facts(of = ...)]` methods and proc-macro exports for non-test traits and
    /// functions during the single AST walk. `members` are the owners of `node`'s members.
    fn record_extras(
        &self,
        node: Node<'_>,
        (head, members): (&Head, &Arc<[Step]>),
        doc: Option<&str>,
        extras: &mut Extras,
    ) {
        if head.tested {
            return;
        }
        if node.kind() == "trait_item" {
            let targets = attrs::facts_targets(self.src, node);
            if !targets.is_empty() {
                let methods = extract_facts_trait_methods(self.src, &self.shown, node);
                for of in targets {
                    for (fact, method) in &methods {
                        let Some(accessor) = self.accessor(&of, method) else {
                            continue;
                        };
                        extras.facts_methods.push(FactsEntry {
                            of: of.clone(),
                            fact: Symbol::new(
                                Arc::clone(members),
                                Step::Name(StepName::new(fact, None)),
                            ),
                            method: method.clone(),
                            accessor,
                        });
                    }
                }
            }
        } else if node.kind() == "function_item"
            && let Some(export) =
                attrs::proc_macro_export(self.src, node, head.name.as_deref(), doc.map(Box::from))
        {
            extras.proc_macro_exports.push(export);
        }
    }

    /// The public method `method` the derive writes in the impl of `of`, read as an item of
    /// that impl is.
    fn accessor(&self, of: &TypePath, method: &FactsMethod) -> Option<CodeItem> {
        let text: Arc<str> = format!(
            "impl {} {{ pub {} {{}} }}",
            of.last_name(),
            method.signature
        )
        .into();
        let tree = self.parsing.rust(&text)?;
        let parsed = read(&text, &tree, false, self.parsing, &MacroTable::default());
        let block = parsed.items.declared().next()?;
        block.members().first().cloned()
    }

    /// What `node`'s head says, standing as `within` says.
    fn head(
        &self,
        node: Node<'_>,
        within: &Within<'_>,
        attrs: &Attrs,
        inner: Option<&Attrs>,
    ) -> Head {
        let src = self.src;
        let read = ItemNode::of(node);
        Head {
            name: read.and_then(|read| read.name(src, node)),
            kind: read.map_or(ItemKind::OTHER, |read| read.kind(attrs, within.member)),
            tested: within.tested || attrs.cfg_test() || inner.is_some_and(Attrs::cfg_test),
            visibility: visibility_of(node).unwrap_or(within.visibility),
        }
    }

    /// The item's own step, and the step its members' symbols take after
    /// it: an impl block is `impl T` and owns as `T` or `<T as Tr>`, an
    /// extern block's members stand beside it, and a macro call whose input
    /// names no item goes by the macro's name.
    fn steps(&self, node: Node<'_>, name: Option<&str>) -> (Option<Step>, Option<Step>) {
        let src = self.src;
        match node.kind() {
            "impl_item" => {
                let Some(name) = name else {
                    return (None, None);
                };
                let ty = StepName::new(name, self.impl_args(node));
                let tr = (node.child_by_field_name("trait"))
                    .map(|tr| Box::<str>::from(shown(&self.shown[tr.byte_range()])));
                let owner = match &tr {
                    Some(tr) => Step::As {
                        ty: ty.clone(),
                        tr: tr.clone(),
                    },
                    None => Step::Name(ty.clone()),
                };
                (Some(Step::Impl { ty, tr, nth: 0 }), Some(owner))
            }
            "foreign_mod_item" => (name.map(|name| Step::Name(StepName::new(name, None))), None),
            _ => {
                let called = (macro_call(node).filter(|_| name.is_none()))
                    .and_then(|call| call.child_by_field_name("macro"))
                    .map(|m| {
                        Step::Macro(text(src, m.child_by_field_name("name").unwrap_or(m)).into())
                    });
                let own = name
                    .map(|name| Step::Name(StepName::new(name, None)))
                    .or(called);
                (own.clone(), own)
            }
        }
    }

    /// The members the item's kind holds in its own body, with the
    /// references its head and parts give `refs`.
    fn parts<'t>(
        &self,
        node: Node<'t>,
        head: &Head,
        around: Around<'_>,
        refs: &mut Refs<'_, 't>,
        extras: &mut Extras,
    ) -> Vec<(CodeItem, Nodes<'t>)> {
        let body = node.child_by_field_name("body");
        match node.kind() {
            "impl_item" => {
                let tr = node.child_by_field_name("trait");
                refs.header(node, &["type", "trait", "body"]);
                refs.impl_part(node.child_by_field_name("type"), &RefShape::ImplFor);
                refs.impl_part(tr, &RefShape::Implements);
                // A trait impl's member is as visible as the trait.
                let visibility = if tr.is_some() {
                    Visibility::PUBLIC
                } else {
                    Visibility::PRIVATE
                };
                let within = Within::member(around, &refs.generics, visibility, head.tested);
                self.members(body, &within, extras)
            }
            "trait_item" => {
                refs.header(node, &["body"]);
                let within = Within::member(around, &refs.generics, head.visibility, head.tested);
                self.members(body, &within, extras)
            }
            "mod_item" | "foreign_mod_item" => {
                self.members(body, &Within::module(around, head.tested), extras)
            }
            "enum_item" => {
                refs.header(node, &["body"]);
                let variants: Vec<Node<'_>> = (body.map_or_else(Vec::new, children).into_iter())
                    .filter(|v| v.kind() == "enum_variant")
                    .collect();
                for variant in &variants {
                    refs.visit_field(*variant, "body");
                    refs.visit_field(*variant, "value");
                    refs.plumbing(*variant);
                }
                let within = Within::variant(around, &refs.generics, head.visibility, head.tested);
                variants
                    .iter()
                    .map(|v| self.item(*v, &within, extras))
                    .collect()
            }
            "enum_variant" => Vec::new(),
            "extern_crate_declaration" => {
                refs.crate_alias(node);
                Vec::new()
            }
            "use_declaration" => {
                if let Some(tree) = node.child_by_field_name("argument") {
                    refs.use_tree(tree, &mut Vec::new());
                }
                Vec::new()
            }
            "macro_definition" => {
                for rule in children(node) {
                    if let Some(right) = rule.child_by_field_name("right") {
                        refs.tokens(right);
                    }
                }
                Vec::new()
            }
            _ => {
                match macro_call(node) {
                    Some(call) => refs.visit(call),
                    None => refs.header(node, &[]),
                }
                if matches!(node.kind(), "struct_item" | "union_item") {
                    refs.plumbing(node);
                }
                Vec::new()
            }
        }
    }

    fn members<'t>(
        &self,
        body: Option<Node<'t>>,
        within: &Within<'_>,
        extras: &mut Extras,
    ) -> Vec<(CodeItem, Nodes<'t>)> {
        (body.map_or_else(Vec::new, children).into_iter())
            .filter(|n| ItemNode::member(*n))
            .map(|n| self.item(n, within, extras))
            .collect()
    }

    /// A function, a constant or a macro in a macro's flat tokens, standing
    /// as `within` says, with the items its body declares. A constant keeps
    /// the span of its value, which the file's facts read.
    fn macro_item<'t>(&self, found: &MacroItem<'_>, within: &Within<'_>) -> (CodeItem, Nodes<'t>) {
        let own = Step::Name(StepName::new(&found.name, None));
        let (owners, names) = within.owning(Some(own.clone()), Some(&found.name));
        let around = Around {
            owners: &owners,
            names: &names,
        };
        let nested = Within::module(around, within.tested);
        let (members, read): (Vec<CodeItem>, Vec<Nodes<'t>>) = (found.members.iter())
            .map(|member| self.macro_item(member, &nested))
            .unzip();
        let start = found.start();
        let head_end = found.head.last().map_or(start, Node::end_byte);
        let mut stream = Stream::new(self.src, within.around.names, Some(&found.name), &members);
        for &part in &found.head {
            stream.walk(part, usize::MAX);
        }
        for &part in &found.body {
            stream.walk(part, 0);
        }
        let (tokens, fingerprint) = stream.finish(&self.text);
        let value = match (found.body.first(), found.body.last()) {
            (Some(first), Some(last)) => first.start_byte()..last.end_byte(),
            _ => found.end..found.end,
        };
        let reads = found.kind.facts::<MacroRead>();
        let at = match reads {
            MacroRead::Const => NodeAt::Tokens(value),
            MacroRead::Function | MacroRead::Macro | MacroRead::Impl | MacroRead::Plain => {
                NodeAt::Flat
            }
        };
        let body = (found.body.first()).filter(|_| matches!(reads, MacroRead::Function));
        let item = CodeItem {
            symbol: Some(Symbol::new(Arc::clone(within.around.owners), own)),
            span: start..found.end,
            written: found.outer..found.end,
            line: (found.head.first().or(found.body.first()))
                .map(|n| crate::reader::line(n.start_position().row)),
            flags: ItemFlags::EMPTY
                .with(ItemFlags::TEST, within.tested)
                .with(
                    ItemFlags::INLINE_MODULE,
                    found.kind == ItemKind::MODULE && !found.body.is_empty(),
                )
                .with(ItemFlags::MACRO_EXPORT, found.macro_export),
            kind: found.kind,
            visibility: within.visibility,
            signature: shown(&self.shown[start..head_end]),
            refs: Vec::new(),
            members,
            body: body
                .filter(|body| {
                    opens(**body, "{") && closes(**body) && body.end_byte() >= body.start_byte() + 2
                })
                .map(|body| self.body(*body)),
            fingerprint,
            tokens,
            text: self.text.clone(),
            stated: None,
            shape: None,
            derives: Box::new([]),
            doc: found.doc.clone(),
        };
        let read = Nodes {
            unconditional: None,
            at,
            members: read,
        };
        (item, read)
    }

    /// Appends synthetic trait impl items expanded from `macro_rules!` templates when `node` is a
    /// matching macro invocation.
    fn append_macro_impls<'t>(
        &self,
        node: Node<'t>,
        owners: &Arc<[Step]>,
        tested: bool,
        members: &mut Vec<(CodeItem, Nodes<'t>)>,
    ) {
        let Some(call) = macro_call(node) else {
            return;
        };
        let expanded = self.macros.expand_call(self.src, call);
        if expanded.is_empty() {
            return;
        }
        let body_hash = fair_base::ShortHash::wide(&shown(&self.shown[node.byte_range()]));
        let call_line = Some(crate::reader::line(node.start_position().row));
        for one in expanded {
            members.push(self.synthetic_macro_impl(
                &one,
                owners,
                tested,
                node.byte_range(),
                call_line,
                body_hash,
            ));
        }
    }

    /// Builds one synthetic associated item (`fn`, `type`, or `const`) inside a macro-generated
    /// trait impl.
    fn synthetic_macro_member<'t>(
        &self,
        member_owners: &Arc<[Step]>,
        member: &super::macros::MacroImplMember,
        flags: ItemFlags,
        span: Range<usize>,
        call_line: Option<std::num::NonZeroU32>,
        body_hash: fair_base::ShortHash,
    ) -> (CodeItem, Nodes<'t>) {
        let sym = Symbol::new(
            Arc::clone(member_owners),
            Step::Name(StepName::new(&member.name, None)),
        );
        let signature = match member.kind {
            k if k == ItemKind::METHOD => format!("fn {}", member.name),
            k if k == ItemKind::TYPE_ALIAS => format!("type {}", member.name),
            _ => format!("const {}", member.name),
        };
        let shape_hash = fair_base::ShortHash::wide(&format!("macro-member:{sym}"));
        let item = CodeItem {
            symbol: Some(sym),
            span: span.end..span.end,
            written: span,
            line: call_line,
            flags,
            kind: member.kind,
            visibility: Visibility::PUBLIC,
            signature,
            refs: Vec::new(),
            members: Vec::new(),
            body: None,
            text: self.text.clone(),
            tokens: OwnTokens::empty(0),
            fingerprint: Fingerprint {
                shape: shape_hash,
                body: body_hash,
            },
            stated: None,
            shape: None,
            derives: Box::new([]),
            doc: None,
        };
        (
            item,
            Nodes {
                unconditional: None,
                at: NodeAt::Flat,
                members: Vec::new(),
            },
        )
    }

    /// Builds a synthetic `ItemKind::IMPL` (with its synthetic associated methods, types, and
    /// constants) instantiated from a `macro_rules!` template at a `macro_invocation` site.
    fn synthetic_macro_impl<'t>(
        &self,
        expanded: &ExpandedTraitImpl,
        owners: &Arc<[Step]>,
        tested: bool,
        span: Range<usize>,
        call_line: Option<std::num::NonZeroU32>,
        body_hash: fair_base::ShortHash,
    ) -> (CodeItem, Nodes<'t>) {
        let ty_step = StepName::new(&expanded.target_name, None);
        let tr = expanded.trait_impl.trait_name.clone();
        let impl_symbol = Symbol::new(
            Arc::clone(owners),
            Step::Impl {
                ty: ty_step.clone(),
                tr: Some(tr.clone()),
                nth: 0,
            },
        );
        let member_owners = Symbol::owning(owners, Step::As { ty: ty_step, tr });
        let base_flags = ItemFlags::EMPTY
            .with(ItemFlags::TEST, tested)
            .with(ItemFlags::MACRO_GENERATED, true);
        let (member_items, member_nodes): (Vec<CodeItem>, Vec<Nodes<'t>>) = expanded
            .trait_impl
            .members
            .iter()
            .map(|member| {
                self.synthetic_macro_member(
                    &member_owners,
                    member,
                    base_flags,
                    span.clone(),
                    call_line,
                    body_hash,
                )
            })
            .unzip();
        let (impl_shape, refs) = macro_impl_shape_and_refs(expanded);
        let shape_hash = fair_base::ShortHash::wide(&format!("macro-impl:{impl_symbol}"));
        let signature = format!(
            "impl {} for {}",
            expanded.trait_impl.trait_name, expanded.target_name
        );
        let member_count = member_items.len();
        let impl_item = CodeItem {
            symbol: Some(impl_symbol),
            span: span.end..span.end,
            written: span,
            line: call_line,
            flags: base_flags,
            kind: ItemKind::IMPL,
            visibility: Visibility::PRIVATE,
            signature,
            refs,
            members: member_items,
            body: None,
            text: self.text.clone(),
            tokens: OwnTokens::empty(member_count),
            fingerprint: Fingerprint {
                shape: shape_hash,
                body: body_hash,
            },
            stated: None,
            shape: Some(Box::new(ItemShape::Impl(impl_shape))),
            derives: Box::new([]),
            doc: None,
        };
        (
            impl_item,
            Nodes {
                unconditional: None,
                at: NodeAt::Flat,
                members: member_nodes,
            },
        )
    }

    /// An item's signature: its own text up to its body or value, and for
    /// a trait its header with its members' signatures.
    fn signature(&self, node: Node<'_>, kind: ItemKind, members: &[CodeItem]) -> String {
        let own = shown(&self.shown[signature_span(node)]);
        if !kind.signs_members() {
            return own;
        }
        let signed: Vec<String> = (members.iter())
            .filter(|member| member.signed())
            .map(|member| format!("{};", member.signature))
            .collect();
        if signed.is_empty() {
            format!("{own} {{}}")
        } else {
            format!("{own} {{ {} }}", signed.join(" "))
        }
    }

    /// A function's body: the range between its braces, and whether its
    /// closing brace may be the next item's.
    fn body(&self, body: Node<'_>) -> Body {
        Body {
            span: body.start_byte() + 1..body.end_byte() - 1,
            broken: is_broken(self.src, body, self.parsing),
        }
    }

    /// The arguments of the type an impl block is for, as written, where
    /// one is not the impl's own parameter, lifetimes dropped. None when
    /// every one is.
    fn impl_args(&self, node: Node<'_>) -> Option<String> {
        let src = self.src;
        let mut ty = node.child_by_field_name("type")?;
        while ty.kind() == "reference_type" {
            ty = ty.child_by_field_name("type")?;
        }
        let args =
            (ty.child_by_field_name("type_arguments")).filter(|_| ty.kind() == "generic_type");
        let params = (node.child_by_field_name("type_parameters")).map_or_else(Vec::new, children);
        let own: Vec<&str> = (params.into_iter())
            .filter_map(|p| p.child_by_field_name("name").map(|n| text(src, n)))
            .collect();
        let args: Vec<Node<'_>> = (args.map_or_else(Vec::new, children).into_iter())
            .filter(|a| a.is_named() && a.kind() != "lifetime" && !is_comment(a.kind()))
            .collect();
        if args.iter().all(|a| own.contains(&text(src, *a))) {
            return None;
        }
        let args: Vec<String> = (args.iter())
            .map(|a| shown(&self.shown[a.byte_range()]))
            .collect();
        Some(args.join(", "))
    }
}

/// An item's own code as its walk reads it, its signature or type
/// definition then its body or value, leaving out comments, attributes and
/// the paths that qualify a name, which change when code moves between
/// files, and each member's code, which the member reads. The names of the
/// items around it are blanked wherever it names them, and its own name in
/// its body, so an item's stream reads the same when one of them is
/// renamed. Its locals are numbered in its body.
struct Stream<'s, 'm> {
    src: &'s str,
    /// The names of the items around it.
    around: &'m [&'m str],
    /// Its own name.
    own: Option<&'m str>,
    members: &'m [CodeItem],
    /// The first member the walk has not reached.
    next: usize,
    shape: Vec<Part>,
    body: Vec<BodyStep<'s>>,
    locals: BTreeSet<&'s str>,
}

/// Where a node stands against an item's members: outside them, the first
/// of a member's the walk reaches, at that member's place, or in a member
/// already reached.
enum InMember {
    No,
    First(usize),
    Again,
}

/// A part of an item's body as its walk reads it: a word that may be a
/// local, or a part already known.
enum BodyStep<'s> {
    Word(&'s str, Range<usize>),
    Part(Part),
}

impl<'s, 'm> Stream<'s, 'm> {
    fn new(
        src: &'s str,
        around: &'m [&'m str],
        own: Option<&'m str>,
        members: &'m [CodeItem],
    ) -> Stream<'s, 'm> {
        Stream {
            src,
            around,
            own,
            members,
            next: 0,
            shape: Vec::new(),
            body: Vec::new(),
            locals: BTreeSet::new(),
        }
    }

    /// Reads the code under `root`, its body from `body_at` on.
    fn walk(&mut self, root: Node<'_>, body_at: usize) {
        let src = self.src;
        let mut parameter_name: Option<usize> = None;
        walk(root, |n| {
            let kind = n.kind();
            if is_comment(kind) || is_attribute(kind) || parameter_name == Some(n.id()) {
                return false;
            }
            let in_body = n.start_byte() >= body_at;
            match self.member_at(n) {
                InMember::No => {}
                InMember::First(at) => {
                    self.push(in_body, BodyStep::Part(Part::Member(at)));
                    return false;
                }
                InMember::Again => return false,
            }
            bind(src, n, &mut self.locals);
            if kind == "parameter" && !in_body {
                parameter_name = n.child_by_field_name("pattern").map(|p| p.id());
            }
            let last = matches!(kind, "scoped_identifier" | "scoped_type_identifier")
                .then(|| n.child_by_field_name("name"))
                .flatten();
            if last.is_none() && !is_literal(kind) && (n.child_count() > 0 || n.is_missing()) {
                return true;
            }
            let at = last.unwrap_or(n);
            let word = text(src, at);
            let named = matches!(kind, "identifier" | "type_identifier");
            let read = if !in_body && named && self.around.contains(&word) {
                BodyStep::Part(Part::Tok(Tok::OWN))
            } else if !in_body {
                BodyStep::Part(Part::Tok(Tok::span(at.byte_range())))
            } else if kind == "identifier" {
                // Whether it is a local is known once the walk has seen every binding.
                BodyStep::Word(word, at.byte_range())
            } else if kind == "type_identifier" && self.blanks(word) {
                BodyStep::Part(Part::Tok(Tok::OWN))
            } else {
                BodyStep::Part(Part::Tok(Tok::span(at.byte_range())))
            };
            self.push(in_body, read);
            false
        });
    }

    /// Whether its body blanks `word`: its own name, or the name of an item
    /// around it.
    fn blanks(&self, word: &str) -> bool {
        self.own == Some(word) || self.around.contains(&word)
    }

    fn push(&mut self, in_body: bool, read: BodyStep<'s>) {
        match read {
            BodyStep::Part(part) if !in_body => self.shape.push(part),
            read => self.body.push(read),
        }
    }

    /// Whether `n` lies in a member.
    fn member_at(&mut self, n: Node<'_>) -> InMember {
        let holds = |member: &CodeItem| {
            member.span.start <= n.start_byte() && n.end_byte() <= member.span.end
        };
        while (self.members.get(self.next)).is_some_and(|m| m.span.end <= n.start_byte()) {
            self.next += 1;
        }
        if self.next > 0 && holds(&self.members[self.next - 1]) {
            InMember::Again
        } else if self.members.get(self.next).is_some_and(holds) {
            self.next += 1;
            InMember::First(self.next - 1)
        } else {
            InMember::No
        }
    }

    /// Its own tokens and its fingerprint, each local numbered by first use.
    fn finish(mut self, text: &FileText) -> (OwnTokens, Fingerprint) {
        let mut numbered: Vec<&str> = Vec::new();
        let body: Vec<Part> = (std::mem::take(&mut self.body).into_iter())
            .map(|read| match read {
                BodyStep::Part(part) => part,
                BodyStep::Word(word, _) if self.locals.contains(word) => {
                    let index = numbered.iter().position(|l| *l == word);
                    let index = index.unwrap_or_else(|| {
                        numbered.push(word);
                        numbered.len() - 1
                    });
                    Part::Tok(Tok::local(index))
                }
                BodyStep::Word(word, _) if self.blanks(word) => Part::Tok(Tok::OWN),
                BodyStep::Word(_, at) => Part::Tok(Tok::span(at)),
            })
            .collect();
        text.own_tokens(&self.shape, &body, self.members)
    }
}

/// Adds the names `n` binds to `out`, when it is an item's parameter, let,
/// loop, closure or match arm.
fn bind<'s>(src: &'s str, n: Node<'_>, out: &mut BTreeSet<&'s str>) {
    let pattern = match n.kind() {
        "parameter" | "let_declaration" | "for_expression" | "let_condition" => {
            n.child_by_field_name("pattern")
        }
        "closure_parameters" => Some(n),
        "match_pattern" => n.named_child(0),
        _ => None,
    };
    if let Some(pattern) = pattern {
        walk(pattern, |p| match p.kind() {
            "identifier" => {
                let word = text(src, p);
                if word.starts_with(|c: char| c.is_lowercase() || c == '_') {
                    out.insert(word);
                }
                false
            }
            "scoped_identifier" | "scoped_type_identifier" => false,
            _ => true,
        });
    }
}

/// Whether a body's closing brace may be the next item's: a parse error lies
/// under it and its brackets do not match, or a string over several lines
/// holds an item, as a stray quote takes in an item with its brackets.
fn is_broken(src: &str, body: Node<'_>, parsing: &Parsing) -> bool {
    body.has_error()
        && (!brackets_match(src, body)
            || tokens(body).into_iter().any(|token| {
                is_literal(token.kind())
                    && token.start_position().row < token.end_position().row
                    && holds_item(src, token, parsing)
            }))
}

/// Builds the `ImplShape` and `ImplFor`/`Implements` references for one synthetic macro trait impl.
fn macro_impl_shape_and_refs(expanded: &ExpandedTraitImpl) -> (ImplShape, Vec<CodeRef>) {
    let target_type = TypePath::new(
        expanded
            .target_path
            .iter()
            .map(|seg| PathSegment::new(seg, Vec::new(), Vec::new()))
            .collect(),
    )
    .map_or(CodeType::Unread, CodeType::Path);
    let trait_type_path = TypePath::new(
        expanded
            .trait_impl
            .trait_path
            .iter()
            .map(|seg| PathSegment::new(seg, Vec::new(), Vec::new()))
            .collect(),
    );
    let refs = vec![
        CodeRef {
            path: expanded.target_path.clone(),
            shape: RefShape::ImplFor,
        },
        CodeRef {
            path: expanded
                .trait_impl
                .trait_path
                .iter()
                .map(ToString::to_string)
                .collect(),
            shape: RefShape::Implements,
        },
    ];
    (
        ImplShape::new(Vec::new(), target_type, trait_type_path),
        refs,
    )
}

/// Extracts non-test `const` and `fn` accessor methods declared inside a `#[facts(of = ...)]`
/// trait using tree-sitter AST nodes and comment-blanked slices from `shown`, each with the name
/// of the trait's item it is written for.
fn extract_facts_trait_methods<'s>(
    src: &'s str,
    shown_src: &str,
    trait_node: Node<'_>,
) -> Vec<(&'s str, FactsMethod)> {
    let Some(body) = trait_node.child_by_field_name("body") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for member in children(body) {
        if Attrs::before(src, member).cfg_test() {
            continue;
        }
        let method = match member.kind() {
            "const_item" => extract_facts_const(src, shown_src, member),
            "function_signature_item" | "function_item" => extract_facts_fn(src, shown_src, member),
            _ => None,
        };
        if let Some(method) = method {
            out.push(method);
        }
    }
    out
}

fn extract_facts_const<'s>(
    src: &'s str,
    shown_src: &str,
    member: Node<'_>,
) -> Option<(&'s str, FactsMethod)> {
    let raw_name = text(src, member.child_by_field_name("name")?);
    let ty_node = member.child_by_field_name("type")?;
    let ty = clean_rust_fragment(shown_src.get(ty_node.byte_range())?);
    if raw_name.is_empty() || ty.is_empty() {
        return None;
    }
    let mname = fair_base::derived_method(raw_name);
    let signature = format!("fn {mname}(self) -> {ty}");
    Some((
        raw_name,
        FactsMethod {
            name: mname.into_boxed_str(),
            signature: signature.into_boxed_str(),
        },
    ))
}

fn extract_facts_fn<'s>(
    src: &'s str,
    shown_src: &str,
    member: Node<'_>,
) -> Option<(&'s str, FactsMethod)> {
    let fname = text(src, member.child_by_field_name("name")?);
    if fname.is_empty() {
        return None;
    }
    let type_params = member
        .child_by_field_name("type_parameters")
        .and_then(|tp| shown_src.get(tp.byte_range()))
        .map(clean_rust_fragment)
        .filter(|s| !s.is_empty());
    let params_node = member.child_by_field_name("parameters")?;
    let mut has_self = false;
    let mut params = Vec::new();
    for child in children(params_node) {
        match child.kind() {
            "self_parameter" => {
                has_self = true;
                if let Some(raw) = shown_src.get(child.byte_range()) {
                    let cleaned = clean_rust_fragment(raw);
                    if !cleaned.is_empty() {
                        params.push(cleaned);
                    }
                }
            }
            "parameter" => {
                let pattern = child.child_by_field_name("pattern");
                if pattern.is_some_and(|p| p.kind() == "self") {
                    has_self = true;
                }
                if let (Some(pat), Some(ty)) = (pattern, child.child_by_field_name("type"))
                    && let (Some(pat_raw), Some(ty_raw)) = (
                        shown_src.get(pat.byte_range()),
                        shown_src.get(ty.byte_range()),
                    )
                {
                    let pat_s = clean_rust_fragment(pat_raw);
                    let ty_s = clean_rust_fragment(ty_raw);
                    if !pat_s.is_empty() && !ty_s.is_empty() {
                        params.push(format!("{pat_s}: {ty_s}"));
                        continue;
                    }
                }
                if let Some(raw) = shown_src.get(child.byte_range()) {
                    let cleaned = clean_rust_fragment(raw);
                    if !cleaned.is_empty() {
                        params.push(cleaned);
                    }
                }
            }
            _ => {}
        }
    }
    if !has_self {
        params.insert(0, "self".to_owned());
    }
    let ret = member
        .child_by_field_name("return_type")
        .and_then(|r| shown_src.get(r.byte_range()))
        .map(clean_rust_fragment)
        .filter(|s| !s.is_empty());
    let where_clause = children(member)
        .into_iter()
        .find(|c| c.kind() == "where_clause")
        .and_then(|w| shown_src.get(w.byte_range()))
        .map(clean_rust_fragment)
        .filter(|s| !s.is_empty());
    let mut signature = format!("fn {fname}");
    if let Some(tp) = type_params {
        signature.push_str(&tp);
    }
    signature.push('(');
    signature.push_str(&params.join(", "));
    signature.push(')');
    if let Some(ret) = ret {
        signature.push_str(" -> ");
        signature.push_str(&ret);
    }
    if let Some(wc) = where_clause {
        signature.push(' ');
        signature.push_str(&wc);
    }
    Some((
        fname,
        FactsMethod {
            name: fname.into(),
            signature: signature.into_boxed_str(),
        },
    ))
}

/// Normalizes a comment-blanked Rust type or signature fragment, removing whitespace left behind
/// by blanked inline comments around generic brackets, commas, and path separators.
fn clean_rust_fragment(fragment: &str) -> String {
    let mut out = shown(fragment);
    loop {
        let next = out
            .replace("< ", "<")
            .replace(" >", ">")
            .replace(" ,", ",")
            .replace(":: ", "::");
        if next == out {
            return out;
        }
        out = next;
    }
}
