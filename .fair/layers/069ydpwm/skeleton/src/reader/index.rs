//! A code root's reference edges between the items of its files in one
//! reading, each edge with the readings that back it: the language
//! reader's resolution, and a SCIP index a language server wrote or the
//! rustc driver's index of the same tree. What a reference means is the
//! index's answer, its edges, not a field of the item. The items are the
//! reading's: the index keeps each item's key once, and each edge as places
//! among those keys.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use fair_base::{CrateName, RepoPath};

use super::items::{CodeIdent, CodePath, CodeRef, RefShape};
use super::shape::Qualifier;
use super::surface::ExternalName;

/// The paths outside the root whose call or mention acts beyond a result: I/O, the clock,
/// threads and interior mutability, each a crate and the path under it. A reference acts where
/// its resolved path is one of these or lies under one.
const ACTING_PATHS: &[(&str, &[&str])] = &[
    ("std", &["fs"]),
    ("std", &["io", "stdin"]),
    ("std", &["io", "stdout"]),
    ("std", &["io", "stderr"]),
    ("std", &["io", "copy"]),
    ("std", &["io", "read_to_string"]),
    ("std", &["net"]),
    ("std", &["process"]),
    ("std", &["env"]),
    ("std", &["thread"]),
    ("std", &["cell"]),
    ("core", &["cell"]),
    ("std", &["sync", "atomic"]),
    ("std", &["sync", "mpsc"]),
    ("std", &["sync", "Mutex"]),
    ("std", &["sync", "RwLock"]),
    ("std", &["sync", "Condvar"]),
    ("std", &["sync", "Barrier"]),
    ("core", &["sync", "atomic"]),
    ("std", &["time", "SystemTime", "now"]),
    ("std", &["time", "Instant", "now"]),
    ("tokio", &[]),
    ("async_std", &[]),
    ("smol", &[]),
];

/// The macros whose use acts: the print macros, which the prelude gives every file, and the
/// async runtimes'. A macro is in its own namespace, so `env!` is not the `env` module.
const ACTING_MACROS: &[(&str, &[&str])] = &[
    ("std", &["print"]),
    ("std", &["println"]),
    ("std", &["eprint"]),
    ("std", &["eprintln"]),
    ("std", &["dbg"]),
    ("tokio", &[]),
    ("async_std", &[]),
    ("smol", &[]),
];

/// `table` as typed names, in order.
fn typed(table: &[(&str, &[&str])]) -> Vec<ExternalName> {
    todo!()
}

static ACTING_PATH_NAMES: LazyLock<Vec<ExternalName>> = LazyLock::new(|| typed(ACTING_PATHS));
static ACTING_MACRO_NAMES: LazyLock<Vec<ExternalName>> = LazyLock::new(|| typed(ACTING_MACROS));

/// Whether the reference of `shape` that the resolver took to `name` acts: a macro is one of
/// the acting macros, a path to a value is or lies under one of the acting paths, and any other
/// mention, a type or an import, does not.
fn acts_by(name: &ExternalName, shape: &RefShape) -> bool {
    todo!()
}

/// The method names a call on a value acts by where the language reader cannot resolve its type.
const ACTING_METHODS: &[&str] = &[
    "lock",
    "try_lock",
    "borrow_mut",
    "try_borrow_mut",
    "read_to_string",
    "read_to_end",
    "write_all",
    "flush",
    "send",
    "recv",
    "fetch_add",
    "fetch_sub",
    "store",
    "swap",
];
use super::rustc::CodeBodies;
use super::{CodeFiles, CodeItem, EdgeKind, EdgeTarget, ItemKey, ItemShape, Symbol};

/// The edges between the items of a code root's source files as one
/// reading read them, each with the readings that back it. Only a
/// language's index makes one, complete: every target it names is in its
/// table before it is made. It keeps the revision's reading it was built
/// over and borrows no file, so a reader of a revision keeps one as long
/// as it keeps the revision.
pub struct CodeIndex {
    /// The revision's reading whose files the edges join.
    code: CodeFiles,
    /// The paths of the root's files, whose items the edges join.
    files: Box<[RepoPath]>,
    /// Each item of the root's files with a symbol, then each crate outside
    /// the root an edge names, each once and in order, so a target's place
    /// here is its id and the ids keep the targets' order.
    targets: Box<[EdgeTarget]>,
    /// How many of the targets are items.
    items: usize,
    /// Every edge, in its rows' order.
    rows: Box<[Row]>,
    /// The place in `rows` of each edge, by where it goes, then the item it
    /// starts from, then what it says.
    into: Box<[u32]>,
    /// What it knows of its items' bodies, by what read them beside the language reader.
    bodies: CodeBodies,
    /// The functions of the root that serde calls for a field.
    plumbing: BTreeSet<ItemKey>,
    /// The functions of the root that may act beyond giving their result.
    acting: BTreeSet<ItemKey>,
    /// The name of each method an item calls on a value whose type the language reader did not resolve.
    unresolved: Calls,
}

/// The names of the methods each item calls on a value the language reader did not resolve.
pub(crate) type Calls = BTreeMap<TargetId, BTreeSet<String>>;

/// One edge, parameterized by its target representation (`TargetId` in the
/// built index, `FoundTo` while collecting edges).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EdgeRow<T> {
    from: TargetId,
    to: T,
    kind: EdgeKind,
    sources: EdgeSources,
}

/// One edge as an index keeps it. The order of its fields is the order of
/// an index's edges: by the item it starts from, then where it goes, then
/// what it says.
type Row = EdgeRow<TargetId>;

/// A target's place in an index's table, which only the table gives out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TargetId(u32);

/// The items of a code root's files that have a symbol, each key made once,
/// in order: the first part of an index's table, by which a reading names
/// the items its edges join.
pub(crate) struct RootItems {
    keys: Vec<ItemKey>,
}

/// One edge as a reading found it, before its index is made.
pub(crate) type FoundEdge = EdgeRow<FoundTo>;

/// Where a found edge goes: an item of the root, or a crate outside it,
/// which takes its place in the table once every edge is found.
pub(crate) enum FoundTo {
    Item(TargetId),
    External(CrateName),
}

/// What a reference means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefTarget {
    /// These items. There is more than one when the reader needs types to
    /// choose, as among a type's impls of a generic trait. A path whose last
    /// segments the reader cannot find on a type means that type. None when
    /// the path names a whole crate.
    Items(Vec<TargetId>),
    /// The item of a crate outside the code root, with the path after the crate.
    External(ExternalName),
    /// The reader cannot say without types, or the code root does not hold it:
    /// a method call on a value, or a name a macro brings in.
    Unresolved,
}

/// Which reading backs an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EdgeSource {
    /// The language reader's resolver, from the files alone, with no build.
    TreeSitter,
    /// A SCIP index a language server wrote for this tree.
    Scip,
    /// The rustc driver's index of this tree.
    Rustc,
}

/// One edge of a [`CodeIndex`], crate-internal.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Edge<'i> {
    /// The item it starts from.
    pub(crate) from: &'i ItemKey,
    /// Where it goes.
    pub(crate) to: &'i EdgeTarget,
    /// What it says.
    pub(crate) kind: EdgeKind,
    /// The readings that back it. A disagreement between them is data.
    pub(crate) sources: EdgeSources,
}

/// The readings that back an edge, each at most once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EdgeSources {
    tree_sitter: bool,
    scip: bool,
    rustc: bool,
}

impl EdgeSources {
    /// The one reading `source`.
    pub(crate) fn of(source: EdgeSource) -> EdgeSources {
        todo!()
    }

    /// Whether `source` backs the edge.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn contains(self, source: EdgeSource) -> bool {
        todo!()
    }

    /// Each reading that backs the edge, in order.
    #[cfg(test)]
    pub(crate) fn iter(self) -> impl Iterator<Item = EdgeSource> {
        todo!()
    }

    /// The same readings and `source`.
    fn with(mut self, source: EdgeSource) -> EdgeSources {
        todo!()
    }

    /// The readings of both.
    fn and(self, other: EdgeSources) -> EdgeSources {
        todo!()
    }
}

impl<T> EdgeRow<T> {
    fn with_to<U>(&self, to: U) -> EdgeRow<U> {
        todo!()
    }
}

impl TargetId {
    fn at(self) -> usize {
        todo!()
    }

    /// The id of the target at `at`. No root holds more than a `u32` counts.
    fn of(at: usize) -> TargetId {
        todo!()
    }
}

impl RootItems {
    /// The items of `symbols`, each the symbol of an item at a path.
    pub(crate) fn of<'a>(symbols: impl Iterator<Item = (&'a RepoPath, &'a Symbol)>) -> RootItems {
        todo!()
    }

    /// The id of the item of `symbol` at `path`, when the root holds one.
    pub(crate) fn find(&self, path: &RepoPath, symbol: &Symbol) -> Option<TargetId> {
        todo!()
    }

    /// The key of the item `id`.
    pub(crate) fn key(&self, id: TargetId) -> Option<&ItemKey> {
        todo!()
    }

    /// The edges `item`, of the id `from` at `path`, gains from its
    /// reference `r`, which means `target`: one to each item or crate it
    /// means, and for the trait an impl names, the impl to the trait and
    /// each member to the trait's member of its name. A trait outside the
    /// code root has no members to tie.
    pub(crate) fn edges_of(
        &self,
        (from, path, item): (TargetId, &RepoPath, &CodeItem),
        r: &CodeRef,
        target: RefTarget,
        out: &mut Vec<FoundEdge>,
    ) {
        todo!()
    }
}

impl FoundEdge {
    /// An edge SCIP found, from the item `from` to `to`.
    pub(crate) fn scip(from: TargetId, to: Result<TargetId, CrateName>) -> FoundEdge {
        todo!()
    }

    /// An edge of `kind` the rustc driver found, from the item `from` to `to`.
    pub(crate) fn rustc(
        from: TargetId,
        to: Result<TargetId, CrateName>,
        kind: EdgeKind,
    ) -> FoundEdge {
        todo!()
    }

    fn read(
        source: EdgeSource,
        from: TargetId,
        to: Result<TargetId, CrateName>,
        kind: EdgeKind,
    ) -> FoundEdge {
        todo!()
    }
}

impl CodeIndex {
    /// The index over the files at `files` of `code`, whose items are `items`, with
    /// the edges `found` and every crate they name in its table, and the calls on a value
    /// `unresolved` the language reader did not resolve. Two edges alike but for their
    /// readings are one, and an item's edge to itself says nothing, so it does not count.
    pub(crate) fn new(
        code: CodeFiles,
        files: Vec<RepoPath>,
        items: RootItems,
        found: &[FoundEdge],
        unresolved: Calls,
    ) -> CodeIndex {
        todo!()
    }

    /// The functions of the root that the edges say serde calls for a field.
    fn plumbed(&self) -> BTreeSet<ItemKey> {
        todo!()
    }

    /// The revision's reading this index was built over.
    pub(crate) fn code(&self) -> &CodeFiles {
        todo!()
    }

    /// It with what `bodies` knows of its items' bodies.
    pub(crate) fn read_by(self, bodies: CodeBodies) -> CodeIndex {
        todo!()
    }

    /// What the index knows of its items' bodies.
    #[must_use]
    pub fn bodies(&self) -> &CodeBodies {
        todo!()
    }

    /// Whether the function `item` may act beyond giving its result: it is async, writes through
    /// a `&mut` parameter or receiver, or its body reaches, directly or through the root's
    /// functions, I/O, interior mutability or a root trait method with no body, by what the
    /// readers of its bodies found. An effect's own write list still comes from `CodeBodies`.
    #[must_use]
    pub fn acts(&self, item: &ItemKey) -> bool {
        todo!()
    }

    /// The functions of the root that act beyond giving their result, by what its readings of
    /// the bodies found. A function is async or writes through a `&mut` parameter by itself, and
    /// reaches I/O or interior mutability when its own body does, when it has no body the source
    /// holds, or when a function it calls reaches it. A callee's own `&mut` writes and `async`
    /// stay its own, and a `const fn` reaches nothing.
    fn acting_functions(&self) -> BTreeSet<ItemKey> {
        todo!()
    }

    /// Whether the function `key`, read as `found`, acts by what its own text says: the edges
    /// the resolver made from it to a path that acts, or a method on a value by a name that acts,
    /// where the resolver cannot say what the value is.
    fn names_acting(&self, key: &ItemKey, found: &CodeItem) -> bool {
        todo!()
    }

    /// The items `from` refers to, in order.
    fn callees(&self, from: &ItemKey) -> impl Iterator<Item = &ItemKey> {
        todo!()
    }

    /// Whether serde calls the function `item` for a field, named by a field's `deserialize_with`
    /// or `serialize_with` or a function of the module its `with` names, so it carries no design
    /// of its own.
    #[must_use]
    pub fn serde_plumbing(&self, item: &ItemKey) -> bool {
        todo!()
    }

    /// The paths of the index's files, its items, every edge it holds and the calls it did not
    /// resolve, as a reading found them, to make another with more.
    pub(crate) fn found(&self) -> (Vec<RepoPath>, RootItems, Vec<FoundEdge>, Calls) {
        todo!()
    }

    /// Every reference edge between items of the code root, `(from, to)`, in order.
    pub fn item_references(&self) -> impl Iterator<Item = (&ItemKey, &ItemKey)> {
        todo!()
    }

    /// The distinct items that refer to or implement `to`, in order.
    pub fn referring_items<'i>(&'i self, to: &ItemKey) -> impl Iterator<Item = &'i ItemKey> {
        todo!()
    }

    /// The name of each method `from` calls on a value whose type the language reader did not
    /// resolve, so which method it means is unknown, in order.
    pub fn unresolved_calls<'i>(&'i self, from: &ItemKey) -> impl Iterator<Item = &'i str> {
        todo!()
    }

    /// The edges out of `from`, in order.
    #[cfg(test)]
    pub(crate) fn edges_from<'i>(&'i self, from: &ItemKey) -> impl Iterator<Item = Edge<'i>> {
        todo!()
    }

    /// The edges into `to`, which is what refers to it and what implements
    /// it, by the item each starts from.
    #[cfg(test)]
    pub(crate) fn edges_to<'i>(&'i self, to: &ItemKey) -> impl Iterator<Item = Edge<'i>> {
        todo!()
    }

    fn rows_into<'i>(&'i self, to: &ItemKey) -> impl Iterator<Item = &'i Row> {
        todo!()
    }

    /// The id of the item `key`, when the index holds it.
    fn id(&self, key: &ItemKey) -> Option<TargetId> {
        todo!()
    }

    #[cfg(test)]
    fn edge(&self, row: &Row) -> Option<Edge<'_>> {
        todo!()
    }
}
