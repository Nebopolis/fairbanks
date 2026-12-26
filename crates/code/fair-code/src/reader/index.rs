use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use fair_base::{CrateName, RepoPath};

use super::items::{CodeIdent, CodePath, CodeRef, RefShape};
use super::join::{Outside, RootPlaces};
use super::shape::Qualifier;
use super::surface::{ExternalName, Resolved};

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
use super::{CodeFiles, CodeItem, EdgeKind, EdgeTarget, ItemKey, ItemShape, ReadFile, Symbol};

/// The items of a set of source files and the reference edges between them.
///
/// Built by [`CodeLanguage::index`](crate::CodeLanguage::index).
pub struct CodeIndex {
    code: CodeFiles,
    files: Box<[RepoPath]>,
    targets: Box<[EdgeTarget]>,
    items: usize,
    rows: Box<[Row]>,
    into: Box<[u32]>,
    bodies: CodeBodies,
    plumbing: BTreeSet<ItemKey>,
    acting: BTreeSet<ItemKey>,
    unresolved: Calls,
}

pub(crate) type Calls = BTreeMap<TargetId, BTreeSet<String>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EdgeRow<T> {
    from: TargetId,
    to: T,
    kind: EdgeKind,
    sources: EdgeSources,
}

type Row = EdgeRow<TargetId>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TargetId(u32);

pub(crate) struct RootItems {
    keys: Vec<ItemKey>,
}

pub(crate) type FoundEdge = EdgeRow<FoundTo>;

pub(crate) enum FoundTo {
    Item(TargetId),
    External(CrateName),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefTarget {
    Items(Vec<TargetId>),
    External(ExternalName),
    Unresolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EdgeSource {
    TreeSitter,
    Scip,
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EdgeSources {
    tree_sitter: bool,
    scip: bool,
    rustc: bool,
}

impl EdgeSources {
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

    fn with(mut self, source: EdgeSource) -> EdgeSources {
        match source {
            EdgeSource::TreeSitter => self.tree_sitter = true,
            EdgeSource::Scip => self.scip = true,
            EdgeSource::Rustc => self.rustc = true,
        }
        self
    }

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

    fn of(at: usize) -> TargetId {
        TargetId(u32::try_from(at).unwrap_or(u32::MAX))
    }
}

impl RootItems {
    pub(crate) fn of<'a>(symbols: impl Iterator<Item = (&'a RepoPath, &'a Symbol)>) -> RootItems {
        let mut keys: Vec<ItemKey> = symbols
            .map(|(path, symbol)| ItemKey::new(path.clone(), symbol.clone()))
            .collect();
        keys.sort_unstable();
        keys.dedup();
        RootItems { keys }
    }

    pub(crate) fn find(&self, path: &RepoPath, symbol: &Symbol) -> Option<TargetId> {
        let at = (self.keys)
            .binary_search_by(|key| (key.path(), key.symbol()).cmp(&(path, symbol)))
            .ok()?;
        Some(TargetId::of(at))
    }

    pub(crate) fn key(&self, id: TargetId) -> Option<&ItemKey> {
        self.keys.get(id.at())
    }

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
        // A function serde calls for a field is plumbing, not a reference made by the struct.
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
    pub(crate) fn scip(from: TargetId, to: Result<TargetId, CrateName>) -> FoundEdge {
        FoundEdge::read(EdgeSource::Scip, from, to, EdgeKind::Refers)
    }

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
    pub(crate) fn new(
        code: CodeFiles,
        files: Vec<RepoPath>,
        items: RootItems,
        found: &[FoundEdge],
        unresolved: Calls,
    ) -> CodeIndex {
        CodeIndex::with_bodies(code, files, items, found, unresolved, CodeBodies::Unread)
    }

    /// Returns a new index of the same files with the edges of `outside` added.
    ///
    /// [`Outside::Rustc`] also records what function bodies call and write, adding to any such record already held. [`Outside::Scip`] leaves such a record as it is.
    #[must_use]
    pub fn joined(&self, outside: Outside<'_>) -> CodeIndex {
        self.join(outside).0
    }

    pub(crate) fn join(&self, outside: Outside<'_>) -> (CodeIndex, Resolved) {
        let code = self.code();
        let (paths, items, mut found, unresolved) = self.found();
        let files: Vec<&ReadFile> = paths.iter().filter_map(|path| code.file(path)).collect();
        let places = RootPlaces::of(&files);
        let (bodies, named) = match outside {
            Outside::Scip(scip) => {
                found.extend(super::scip::edges(scip, &places, &items));
                let bodies = match self.bodies() {
                    CodeBodies::Compiled(compiled) => CodeBodies::Compiled(compiled.clone()),
                    CodeBodies::Unread | CodeBodies::Mentioned => CodeBodies::Mentioned,
                };
                (bodies, Resolved::new())
            }
            Outside::Rustc(index) => {
                let read = super::rustc::read(index, &places, &items);
                found.extend(read.edges);
                let bodies = match self.bodies() {
                    CodeBodies::Compiled(earlier) => earlier.clone().with(read.bodies),
                    CodeBodies::Unread | CodeBodies::Mentioned => read.bodies,
                };
                (CodeBodies::Compiled(bodies), read.named)
            }
        };
        let index = CodeIndex::with_bodies(code.clone(), paths, items, &found, unresolved, bodies);
        (index, named)
    }

    fn with_bodies(
        code: CodeFiles,
        files: Vec<RepoPath>,
        items: RootItems,
        found: &[FoundEdge],
        unresolved: Calls,
        bodies: CodeBodies,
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
        // Rows sort by `from` first, which the range lookups by source rely on.
        rows.sort_unstable();
        rows.dedup_by(|later, kept| {
            let alike = (later.from, later.to, later.kind) == (kept.from, kept.to, kept.kind);
            if alike {
                kept.sources = kept.sources.and(later.sources);
            }
            alike
        });
        let externals: Vec<CrateName> = externals.into_iter().cloned().collect();
        // Items come first, in key order, then external crates. `id` and `found` rely on this.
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
            bodies,
            unresolved,
        };
        CodeIndex {
            plumbing: index.plumbed(),
            acting: index.acting_functions(),
            ..index
        }
    }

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

    pub(crate) fn code(&self) -> &CodeFiles {
        &self.code
    }

    /// What the index knows about function bodies.
    #[must_use]
    pub fn bodies(&self) -> &CodeBodies {
        &self.bodies
    }

    /// Whether `item` may do more than compute its result.
    ///
    /// This is a conservative estimate for functions. A function acts if it is `async`, has no body, may write through a `&mut` receiver or parameter, or uses an effectful API or method such as I/O or locking. It also acts if it refers to or calls a function that acts. A `const fn` never acts, and neither does an item that is not a function. An item the reading does not hold counts as acting.
    #[must_use]
    pub fn acts(&self, item: &ItemKey) -> bool {
        self.acting.contains(item) || self.code.item(item).is_none()
    }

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

    /// Whether `item` is a function that serde calls for a field, as a `serde` attribute names it.
    #[must_use]
    pub fn serde_plumbing(&self, item: &ItemKey) -> bool {
        self.plumbing.contains(item)
    }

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

    /// Each `(from, to)` pair where one item of the index refers to another.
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

    /// The items with any edge to `to`, each once, in key order.
    ///
    /// Unlike [`Self::item_references`], this includes items that implement `to` or name it for serde.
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

    /// The names of the method calls in `from` that the source reading could not resolve.
    ///
    /// [`Self::joined`] does not remove names from this list.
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
