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
    (table.iter())
        .filter_map(|(krate, path)| {
            Some(ExternalName {
                krate: krate.parse::<CrateName>().ok()?,
                path: CodePath::new(path.iter().map(|step| CodeIdent::new(step))),
            })
        })
        .collect()
}

static ACTING_PATH_NAMES: LazyLock<Vec<ExternalName>> = LazyLock::new(|| typed(ACTING_PATHS));
static ACTING_MACRO_NAMES: LazyLock<Vec<ExternalName>> = LazyLock::new(|| typed(ACTING_MACROS));

/// Whether the reference of `shape` that the resolver took to `name` acts: a macro is one of
/// the acting macros, a path to a value is or lies under one of the acting paths, and any other
/// mention, a type or an import, does not.
fn acts_by(name: &ExternalName, shape: &RefShape) -> bool {
    let acting: &[ExternalName] = match shape {
        RefShape::Macro => &ACTING_MACRO_NAMES,
        RefShape::Value | RefShape::Either => &ACTING_PATH_NAMES,
        RefShape::Type
        | RefShape::Method(_)
        | RefShape::Import(_)
        | RefShape::Glob
        | RefShape::ImplFor
        | RefShape::Implements
        | RefShape::Plumbing => return false,
    };
    acting
        .iter()
        .any(|at| at.krate == name.krate && name.path.starts_with(&at.path))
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
        EdgeSources::default().with(source)
    }

    /// Whether `source` backs the edge.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn contains(self, source: EdgeSource) -> bool {
        match source {
            EdgeSource::TreeSitter => self.tree_sitter,
            EdgeSource::Scip => self.scip,
            EdgeSource::Rustc => self.rustc,
        }
    }

    /// Each reading that backs the edge, in order.
    #[cfg(test)]
    pub(crate) fn iter(self) -> impl Iterator<Item = EdgeSource> {
        [EdgeSource::TreeSitter, EdgeSource::Scip, EdgeSource::Rustc]
            .into_iter()
            .filter(move |source| self.contains(*source))
    }

    /// The same readings and `source`.
    fn with(mut self, source: EdgeSource) -> EdgeSources {
        match source {
            EdgeSource::TreeSitter => self.tree_sitter = true,
            EdgeSource::Scip => self.scip = true,
            EdgeSource::Rustc => self.rustc = true,
        }
        self
    }

    /// The readings of both.
    fn and(self, other: EdgeSources) -> EdgeSources {
        EdgeSources {
            tree_sitter: self.tree_sitter || other.tree_sitter,
            scip: self.scip || other.scip,
            rustc: self.rustc || other.rustc,
        }
    }
}

impl<T> EdgeRow<T> {
    fn with_to<U>(&self, to: U) -> EdgeRow<U> {
        EdgeRow {
            from: self.from,
            to,
            kind: self.kind,
            sources: self.sources,
        }
    }
}

impl TargetId {
    fn at(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }

    /// The id of the target at `at`. No root holds more than a `u32` counts.
    fn of(at: usize) -> TargetId {
        TargetId(u32::try_from(at).unwrap_or(u32::MAX))
    }
}

impl RootItems {
    /// The items of `symbols`, each the symbol of an item at a path.
    pub(crate) fn of<'a>(symbols: impl Iterator<Item = (&'a RepoPath, &'a Symbol)>) -> RootItems {
        let mut keys: Vec<ItemKey> = symbols
            .map(|(path, symbol)| ItemKey::new(path.clone(), symbol.clone()))
            .collect();
        keys.sort_unstable();
        keys.dedup();
        RootItems { keys }
    }

    /// The id of the item of `symbol` at `path`, when the root holds one.
    pub(crate) fn find(&self, path: &RepoPath, symbol: &Symbol) -> Option<TargetId> {
        let at = (self.keys)
            .binary_search_by(|key| (key.path(), key.symbol()).cmp(&(path, symbol)))
            .ok()?;
        Some(TargetId::of(at))
    }

    /// The key of the item `id`.
    pub(crate) fn key(&self, id: TargetId) -> Option<&ItemKey> {
        self.keys.get(id.at())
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
        let edge = |from, to, kind| FoundEdge {
            from,
            to,
            kind,
            sources: EdgeSources::of(EdgeSource::TreeSitter),
        };
        let implements = r.shape.is_implements();
        // A function serde calls for a field is plumbing, not a reference of its struct.
        if r.shape == RefShape::Plumbing {
            if let RefTarget::Items(items) = target {
                out.extend(
                    items
                        .into_iter()
                        .map(|to| edge(from, FoundTo::Item(to), EdgeKind::Plumbs)),
                );
            }
            return;
        }
        match target {
            RefTarget::Unresolved => {}
            RefTarget::External(name) => {
                let to = || FoundTo::External(name.krate.clone());
                if implements {
                    out.push(edge(from, to(), EdgeKind::Implements));
                }
                if acts_by(&name, &r.shape) {
                    out.push(edge(from, to(), EdgeKind::Acts));
                }
                out.push(edge(from, to(), EdgeKind::Refers));
            }
            RefTarget::Items(items) => {
                for to in items {
                    out.push(edge(from, FoundTo::Item(to), EdgeKind::Refers));
                    let Some(tr) = self.key(to).filter(|_| implements) else {
                        continue;
                    };
                    out.push(edge(from, FoundTo::Item(to), EdgeKind::Implements));
                    for member in item.members() {
                        let Some(symbol) = member.symbol() else {
                            continue;
                        };
                        let of_trait = self.find(tr.path(), &tr.symbol().with_member_step(symbol));
                        if let (Some(of), Some(of_trait)) = (self.find(path, symbol), of_trait) {
                            out.push(edge(of, FoundTo::Item(of_trait), EdgeKind::Implements));
                        }
                    }
                }
            }
        }
    }
}

impl FoundEdge {
    /// An edge SCIP found, from the item `from` to `to`.
    pub(crate) fn scip(from: TargetId, to: Result<TargetId, CrateName>) -> FoundEdge {
        FoundEdge::read(EdgeSource::Scip, from, to, EdgeKind::Refers)
    }

    /// An edge of `kind` the rustc driver found, from the item `from` to `to`.
    pub(crate) fn rustc(
        from: TargetId,
        to: Result<TargetId, CrateName>,
        kind: EdgeKind,
    ) -> FoundEdge {
        FoundEdge::read(EdgeSource::Rustc, from, to, kind)
    }

    fn read(
        source: EdgeSource,
        from: TargetId,
        to: Result<TargetId, CrateName>,
        kind: EdgeKind,
    ) -> FoundEdge {
        FoundEdge {
            from,
            to: match to {
                Ok(item) => FoundTo::Item(item),
                Err(name) => FoundTo::External(name),
            },
            kind,
            sources: EdgeSources::of(source),
        }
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
        let mut externals: Vec<&CrateName> = (found.iter())
            .filter_map(|edge| match &edge.to {
                FoundTo::External(name) => Some(name),
                FoundTo::Item(_) => None,
            })
            .collect();
        externals.sort_unstable();
        externals.dedup();
        let count = items.keys.len();
        let external = |name: &CrateName| {
            let at = externals.binary_search(&name).unwrap_or(externals.len());
            TargetId::of(count + at)
        };
        let mut rows: Vec<Row> = (found.iter())
            .filter_map(|edge| {
                let to = match &edge.to {
                    FoundTo::Item(to) if *to == edge.from => return None,
                    FoundTo::Item(to) => *to,
                    FoundTo::External(name) => external(name),
                };
                Some(edge.with_to(to))
            })
            .collect();
        rows.sort_unstable();
        rows.dedup_by(|later, kept| {
            let alike = (later.from, later.to, later.kind) == (kept.from, kept.to, kept.kind);
            if alike {
                kept.sources = kept.sources.and(later.sources);
            }
            alike
        });
        let externals: Vec<CrateName> = externals.into_iter().cloned().collect();
        let targets: Box<[EdgeTarget]> = (items.keys.into_iter().map(EdgeTarget::Item))
            .chain(externals.into_iter().map(EdgeTarget::External))
            .collect();
        let mut into: Vec<u32> = (0..rows.len())
            .map(|at| u32::try_from(at).unwrap_or(u32::MAX))
            .collect();
        let row = |at: &u32| rows.get(usize::try_from(*at).unwrap_or(usize::MAX));
        into.sort_unstable_by_key(|at| row(at).map(|r| (r.to, r.from, r.kind)));
        let index = CodeIndex {
            code,
            plumbing: BTreeSet::new(),
            acting: BTreeSet::new(),
            files: files.into_boxed_slice(),
            targets,
            items: count,
            into: into.into_boxed_slice(),
            rows: rows.into_boxed_slice(),
            bodies: CodeBodies::Unread,
            unresolved,
        };
        CodeIndex {
            plumbing: index.plumbed(),
            ..index
        }
        .read_by(CodeBodies::Unread)
    }

    /// The functions of the root that the edges say serde calls for a field.
    fn plumbed(&self) -> BTreeSet<ItemKey> {
        (self.rows.iter())
            .filter(|row| row.kind == EdgeKind::Plumbs)
            .filter_map(|row| self.targets.get(row.to.at())?.item())
            .filter(|key| {
                let found = self.code.item(key);
                matches!(found.and_then(CodeItem::shape), Some(ItemShape::Fn(_)))
            })
            .cloned()
            .collect()
    }

    /// The revision's reading this index was built over.
    pub(crate) fn code(&self) -> &CodeFiles {
        &self.code
    }

    /// It with what `bodies` knows of its items' bodies.
    pub(crate) fn read_by(self, bodies: CodeBodies) -> CodeIndex {
        let index = CodeIndex { bodies, ..self };
        CodeIndex {
            acting: index.acting_functions(),
            ..index
        }
    }

    /// What the index knows of its items' bodies.
    #[must_use]
    pub fn bodies(&self) -> &CodeBodies {
        &self.bodies
    }

    /// Whether the function `item` may act beyond giving its result: it is async, writes through
    /// a `&mut` parameter or receiver, or its body reaches, directly or through the root's
    /// functions, I/O, interior mutability or a root trait method with no body, by what the
    /// readers of its bodies found. An effect's own write list still comes from `CodeBodies`.
    #[must_use]
    pub fn acts(&self, item: &ItemKey) -> bool {
        self.acting.contains(item) || self.code.item(item).is_none()
    }

    /// The functions of the root that act beyond giving their result, by what its readings of
    /// the bodies found. A function is async or writes through a `&mut` parameter by itself, and
    /// reaches I/O or interior mutability when its own body does, when it has no body the source
    /// holds, or when a function it calls reaches it. A callee's own `&mut` writes and `async`
    /// stay its own, and a `const fn` reaches nothing.
    fn acting_functions(&self) -> BTreeSet<ItemKey> {
        let mut functions = Vec::new();
        let mut callers: BTreeMap<&ItemKey, Vec<&ItemKey>> = BTreeMap::new();
        let mut reaching: BTreeSet<&ItemKey> = BTreeSet::new();
        let mut todo: Vec<&ItemKey> = Vec::new();
        for key in self.targets[..self.items]
            .iter()
            .filter_map(EdgeTarget::item)
        {
            let Some(found) = self.code.item(key) else {
                continue;
            };
            let Some(ItemShape::Fn(signature)) = found.shape() else {
                continue;
            };
            if signature.qualifier == Qualifier::Const {
                continue;
            }
            functions.push((key, signature));
            for callee in self.callees(key) {
                callers.entry(callee).or_default().push(key);
            }
            if found.body.is_none() || self.names_acting(key, found) {
                reaching.insert(key);
                todo.push(key);
            }
        }
        while let Some(callee) = todo.pop() {
            for &caller in callers.get(callee).into_iter().flatten() {
                if reaching.insert(caller) {
                    todo.push(caller);
                }
            }
        }
        (functions.into_iter())
            .filter(|(key, signature)| {
                reaching.contains(key)
                    || signature.qualifier == Qualifier::Async
                    || self.bodies.writes_receiver(key, signature)
                    || (0..signature.params.len())
                        .any(|at| self.bodies.writes_param(key, signature, at))
            })
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// Whether the function `key`, read as `found`, acts by what its own text says: the edges
    /// the resolver made from it to a path that acts, or a method on a value by a name that acts,
    /// where the resolver cannot say what the value is.
    fn names_acting(&self, key: &ItemKey, found: &CodeItem) -> bool {
        let Some(id) = self.id(key) else {
            return false;
        };
        let start = self.rows.partition_point(|row| row.from < id);
        let end = self.rows.partition_point(|row| row.from <= id);
        self.rows[start..end]
            .iter()
            .any(|row| row.kind == EdgeKind::Acts)
            || found.refs().iter().any(|r| {
                r.shape.is_method()
                    && (r.path.last()).is_some_and(|name| ACTING_METHODS.contains(&&**name))
            })
    }

    /// The items `from` refers to, in order.
    fn callees(&self, from: &ItemKey) -> impl Iterator<Item = &ItemKey> {
        let rows: &[Row] = match self.id(from) {
            Some(id) => {
                let start = self.rows.partition_point(|row| row.from < id);
                let end = self.rows.partition_point(|row| row.from <= id);
                &self.rows[start..end]
            }
            None => &[],
        };
        (rows.iter())
            .filter(|row| row.kind.refers())
            .filter_map(|row| self.targets.get(row.to.at())?.item())
            .chain(self.bodies.calls_of(from))
    }

    /// Whether serde calls the function `item` for a field, named by a field's `deserialize_with`
    /// or `serialize_with` or a function of the module its `with` names, so it carries no design
    /// of its own.
    #[must_use]
    pub fn serde_plumbing(&self, item: &ItemKey) -> bool {
        self.plumbing.contains(item)
    }

    /// The paths of the index's files, its items, every edge it holds and the calls it did not
    /// resolve, as a reading found them, to make another with more.
    pub(crate) fn found(&self) -> (Vec<RepoPath>, RootItems, Vec<FoundEdge>, Calls) {
        let mut targets = self.targets.to_vec();
        let externals: Vec<CrateName> = (targets.split_off(self.items).iter())
            .filter_map(|target| target.external().cloned())
            .collect();
        let keys = (targets.iter())
            .filter_map(|target| target.item().cloned())
            .collect();
        let found = (self.rows.iter())
            .map(|&row| {
                let external = row.to.at().checked_sub(self.items);
                let to = match external.and_then(|at| externals.get(at)) {
                    Some(name) => FoundTo::External(name.clone()),
                    None => FoundTo::Item(row.to),
                };
                row.with_to(to)
            })
            .collect();
        let unresolved = self.unresolved.clone();
        (self.files.to_vec(), RootItems { keys }, found, unresolved)
    }

    /// Every reference edge between items of the code root, `(from, to)`, in order.
    pub fn item_references(&self) -> impl Iterator<Item = (&ItemKey, &ItemKey)> {
        self.rows.iter().filter_map(|row| {
            if !row.kind.refers() {
                return None;
            }
            let from = self.targets.get(row.from.at())?.item()?;
            let to = self.targets.get(row.to.at())?.item()?;
            Some((from, to))
        })
    }

    /// The distinct items that refer to or implement `to`, in order.
    pub fn referring_items<'i>(&'i self, to: &ItemKey) -> impl Iterator<Item = &'i ItemKey> {
        let mut prev: Option<TargetId> = None;
        self.rows_into(to).filter_map(move |row| {
            if prev == Some(row.from) {
                return None;
            }
            prev = Some(row.from);
            self.targets.get(row.from.at())?.item()
        })
    }

    /// The name of each method `from` calls on a value whose type the language reader did not
    /// resolve, so which method it means is unknown, in order.
    pub fn unresolved_calls<'i>(&'i self, from: &ItemKey) -> impl Iterator<Item = &'i str> {
        let names = self.id(from).and_then(|id| self.unresolved.get(&id));
        names.into_iter().flatten().map(String::as_str)
    }

    /// The edges out of `from`, in order.
    #[cfg(test)]
    pub(crate) fn edges_from<'i>(&'i self, from: &ItemKey) -> impl Iterator<Item = Edge<'i>> {
        let rows: &[Row] = match self.id(from) {
            Some(id) => {
                let start = self.rows.partition_point(|row| row.from < id);
                let end = self.rows.partition_point(|row| row.from <= id);
                &self.rows[start..end]
            }
            None => &[],
        };
        rows.iter().filter_map(|row| self.edge(row))
    }

    /// The edges into `to`, which is what refers to it and what implements
    /// it, by the item each starts from.
    #[cfg(test)]
    pub(crate) fn edges_to<'i>(&'i self, to: &ItemKey) -> impl Iterator<Item = Edge<'i>> {
        self.rows_into(to).filter_map(|row| self.edge(row))
    }

    fn rows_into<'i>(&'i self, to: &ItemKey) -> impl Iterator<Item = &'i Row> {
        let row = |at: &u32| self.rows.get(usize::try_from(*at).unwrap_or(usize::MAX));
        let places: &[u32] = match self.id(to) {
            Some(id) => {
                let before = |at: &u32| row(at).is_some_and(|row| row.to < id);
                let upto = |at: &u32| row(at).is_some_and(|row| row.to <= id);
                let start = self.into.partition_point(before);
                let end = self.into.partition_point(upto);
                &self.into[start..end]
            }
            None => &[],
        };
        places.iter().filter_map(row)
    }

    /// The id of the item `key`, when the index holds it.
    fn id(&self, key: &ItemKey) -> Option<TargetId> {
        let items = self.targets.get(..self.items)?;
        let at = (items.binary_search_by(|target| {
            target
                .item()
                .map_or(Ordering::Greater, |item| item.cmp(key))
        }))
        .ok()?;
        Some(TargetId::of(at))
    }

    #[cfg(test)]
    fn edge(&self, row: &Row) -> Option<Edge<'_>> {
        Some(Edge {
            from: self.targets.get(row.from.at())?.item()?,
            to: self.targets.get(row.to.at())?,
            kind: row.kind,
            sources: row.sources,
        })
    }
}
