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
        todo!()
    }
}

/// What an address that holds no node was read from.
const NO_NODE: NodeAt<'static> = NodeAt::Flat;

impl<'t> Parsed<'t> {
    /// What the item at `at` was read from.
    pub(super) fn node(&self, at: &Address) -> &NodeAt<'t> {
        todo!()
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
    todo!()
}

/// Only a bare local type and an unconditional declaration in the same module establish ownership.
fn self_values(
    parsing: &Parsing,
    entries: &[Entry],
    nodes: &[Option<Nodes<'_>>],
) -> BTreeMap<Symbol, SelfValues> {
    todo!()
}

fn child_factories(
    item: &CodeItem,
    nodes: &Nodes<'_>,
    owners: &BTreeMap<&str, &CodeItem>,
    constants: &mut BTreeMap<Symbol, SelfValues>,
) {
    todo!()
}

fn qualified(path: &TypePath, scope: &str, owner: &str) -> bool {
    todo!()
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
    todo!()
}

/// Gives each impl block sharing its owners, type and trait with an earlier one in the file a distinct occurrence number.
fn disambiguate_impls(entries: &mut [Entry]) {
    todo!()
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
        todo!()
    }

    /// In an impl or a trait that declares `generics`, as visible as
    /// `visibility` when it states nothing.
    fn member(
        around: Around<'w>,
        generics: &'w [String],
        visibility: Visibility,
        tested: bool,
    ) -> Within<'w> {
        todo!()
    }

    /// A variant of an enum that declares `generics`, as visible as the
    /// enum.
    fn variant(
        around: Around<'w>,
        generics: &'w [String],
        visibility: Visibility,
        tested: bool,
    ) -> Within<'w> {
        todo!()
    }

    /// The items around a member of the item that has the step `owner`,
    /// if it has one, and the name `name`.
    fn owning<'n>(
        &'n self,
        owner: Option<Step>,
        name: Option<&'n str>,
    ) -> (Arc<[Step]>, Vec<&'n str>) {
        todo!()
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
        todo!()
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
        todo!()
    }

    /// The public method `method` the derive writes in the impl of `of`, read as an item of
    /// that impl is.
    fn accessor(&self, of: &TypePath, method: &FactsMethod) -> Option<CodeItem> {
        todo!()
    }

    /// What `node`'s head says, standing as `within` says.
    fn head(
        &self,
        node: Node<'_>,
        within: &Within<'_>,
        attrs: &Attrs,
        inner: Option<&Attrs>,
    ) -> Head {
        todo!()
    }

    /// The item's own step, and the step its members' symbols take after
    /// it: an impl block is `impl T` and owns as `T` or `<T as Tr>`, an
    /// extern block's members stand beside it, and a macro call whose input
    /// names no item goes by the macro's name.
    fn steps(&self, node: Node<'_>, name: Option<&str>) -> (Option<Step>, Option<Step>) {
        todo!()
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
        todo!()
    }

    fn members<'t>(
        &self,
        body: Option<Node<'t>>,
        within: &Within<'_>,
        extras: &mut Extras,
    ) -> Vec<(CodeItem, Nodes<'t>)> {
        todo!()
    }

    /// A function, a constant or a macro in a macro's flat tokens, standing
    /// as `within` says, with the items its body declares. A constant keeps
    /// the span of its value, which the file's facts read.
    fn macro_item<'t>(&self, found: &MacroItem<'_>, within: &Within<'_>) -> (CodeItem, Nodes<'t>) {
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
    }

    /// An item's signature: its own text up to its body or value, and for
    /// a trait its header with its members' signatures.
    fn signature(&self, node: Node<'_>, kind: ItemKind, members: &[CodeItem]) -> String {
        todo!()
    }

    /// A function's body: the range between its braces, and whether its
    /// closing brace may be the next item's.
    fn body(&self, body: Node<'_>) -> Body {
        todo!()
    }

    /// The arguments of the type an impl block is for, as written, where
    /// one is not the impl's own parameter, lifetimes dropped. None when
    /// every one is.
    fn impl_args(&self, node: Node<'_>) -> Option<String> {
        todo!()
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
        todo!()
    }

    /// Reads the code under `root`, its body from `body_at` on.
    fn walk(&mut self, root: Node<'_>, body_at: usize) {
        todo!()
    }

    /// Whether its body blanks `word`: its own name, or the name of an item
    /// around it.
    fn blanks(&self, word: &str) -> bool {
        todo!()
    }

    fn push(&mut self, in_body: bool, read: BodyStep<'s>) {
        todo!()
    }

    /// Whether `n` lies in a member.
    fn member_at(&mut self, n: Node<'_>) -> InMember {
        todo!()
    }

    /// Its own tokens and its fingerprint, each local numbered by first use.
    fn finish(mut self, text: &FileText) -> (OwnTokens, Fingerprint) {
        todo!()
    }
}

/// Adds the names `n` binds to `out`, when it is an item's parameter, let,
/// loop, closure or match arm.
fn bind<'s>(src: &'s str, n: Node<'_>, out: &mut BTreeSet<&'s str>) {
    todo!()
}

/// Whether a body's closing brace may be the next item's: a parse error lies
/// under it and its brackets do not match, or a string over several lines
/// holds an item, as a stray quote takes in an item with its brackets.
fn is_broken(src: &str, body: Node<'_>, parsing: &Parsing) -> bool {
    todo!()
}

/// Builds the `ImplShape` and `ImplFor`/`Implements` references for one synthetic macro trait impl.
fn macro_impl_shape_and_refs(expanded: &ExpandedTraitImpl) -> (ImplShape, Vec<CodeRef>) {
    todo!()
}

/// Extracts non-test `const` and `fn` accessor methods declared inside a `#[facts(of = ...)]`
/// trait using tree-sitter AST nodes and comment-blanked slices from `shown`, each with the name
/// of the trait's item it is written for.
fn extract_facts_trait_methods<'s>(
    src: &'s str,
    shown_src: &str,
    trait_node: Node<'_>,
) -> Vec<(&'s str, FactsMethod)> {
    todo!()
}

fn extract_facts_const<'s>(
    src: &'s str,
    shown_src: &str,
    member: Node<'_>,
) -> Option<(&'s str, FactsMethod)> {
    todo!()
}

fn extract_facts_fn<'s>(
    src: &'s str,
    shown_src: &str,
    member: Node<'_>,
) -> Option<(&'s str, FactsMethod)> {
    todo!()
}

/// Normalizes a comment-blanked Rust type or signature fragment, removing whitespace left behind
/// by blanked inline comments around generic brackets, commas, and path separators.
fn clean_rust_fragment(fragment: &str) -> String {
    todo!()
}
