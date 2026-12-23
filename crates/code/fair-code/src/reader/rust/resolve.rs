//! A Rust code root's index over one reading: each file at the place in its
//! package the reading read it at, and each reference resolved among the
//! root's files by Rust's scoping of modules, uses, impls and bodies, with
//! no build.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{CrateName, Has, RepoDir, RepoPath, Unreadable};

use super::names::{in_prelude, macro_in_prelude};
use super::root::Manifests;
use crate::CodeLanguage;
use crate::manifest::{InPackage, PackagePlace};
use crate::reader::index::{Calls, RefTarget, RootItems, TargetId};
use crate::reader::items::{CodeRef, Field, Receiver, RefShape};
use crate::reader::surface::{Owner, in_rust_library};
use crate::reader::{
    CodeFiles, CodeIndex, CodeItem, CodeItems, CodeSignature, CodeSurface, CodeType, Export,
    ExternalName, ItemKey, ItemKind, ItemShape, Named, Package, PackageFacts, ReadFile, Symbol,
    TypeParam, TypePath, Visibility, item_kind,
};

/// The surface of the code root that the package and workspace folders
/// `folders` read, each file read into `code`: what each package's root
/// gives, what each path of each item's shape names, resolved among them
/// by the scoping the index uses, and the root's index, all over one
/// scoping of its files. A path into a crate is external only where the
/// item's package declares that crate, or it is Rust's own.
pub(crate) fn surface(
    code: &CodeFiles,
    folders: &[RepoDir],
    unconditional: bool,
) -> Result<CodeSurface, Unreadable> {
    let mut manifests = Manifests::new(code.files());
    let packages = manifests.root(folders)?;
    let paths = manifests.sources(&packages)?;
    let files = sources(code, &paths)?;
    let root = Root::of(&files, &mut manifests)?;
    let mut graph = Graph::build(&root, unconditional);
    let mut packages = Vec::new();
    let mut declared: BTreeMap<&RepoDir, BTreeSet<CrateName>> = BTreeMap::new();
    for (dir, RootCrate { name, facts, names }) in root.crates {
        let (exports, macros) = (graph.libraries.get(dir)).map_or_default(|&scope| {
            (
                graph.exports(scope, &names),
                graph.macro_exports(scope, &names),
            )
        });
        let modules = (graph.modules.get(dir).into_iter().flatten())
            .filter(|path| !graph.tested.contains(*path))
            .map(|&path| path.clone())
            .collect();
        packages.push(Package::new(
            name.clone(),
            dir.clone(),
            facts,
            (exports, macros),
            modules,
        ));
        declared.insert(dir, names);
    }
    let mut named = BTreeMap::new();
    let mut owners = BTreeMap::new();
    for def in &graph.defs {
        let (Some(symbol), Some(shape)) = (def.item.symbol(), def.item.shape()) else {
            continue;
        };
        let key = ItemKey::new(def.file.clone(), symbol.clone());
        let crates = (root.places.get(def.file)).and_then(|(dir, _)| declared.get(dir));
        if let Some(signature) = shape.signature() {
            let owner = if let Some(block) = def
                .ctx
                .and_then(|ctx| graph.defs[ctx].item.shape()?.implemented())
                && block.implements.is_none()
                && let Named::Item(owner) = graph.named(graph.self_hits(def.ctx), crates)
            {
                if signature.can_construct() {
                    Owner::Factory(owner)
                } else if signature.has_receiver {
                    Owner::Receiver {
                        of: owner,
                        getter: signature.shared_getter(),
                    }
                } else {
                    Owner::Unavailable
                }
            } else {
                Owner::Unavailable
            };
            // Distinct qualified impls can give two methods the same file-local symbol.
            owners
                .entry(key.clone())
                .and_modify(|old| *old = Owner::Unavailable)
                .or_insert(owner);
        }
        // A trait of facts names the type it writes each fact's method on where the fact stands.
        let facts = code.facts_accessors(&key).map(|(of, _)| of);
        for path in shape.paths().into_iter().chain(facts) {
            let entry = (key.clone(), path.words());
            if named.contains_key(&entry) {
                continue;
            }
            let words: Vec<String> = path.segment_names().map(str::to_owned).collect();
            let hits = graph.walk(&words, def.scope, def.ctx, Ns::Type, &mut Seen::new());
            named.insert(entry, graph.named(hits, crates));
        }
    }
    let index = indexed(code, &mut graph, &files);
    Ok(CodeSurface::new(
        packages,
        manifests.workspaces(),
        named,
        owners,
        index,
    ))
}

/// The index of the Rust files among `root`, each read into `code`, with
/// each reference resolved among them and nowhere else. A path of another
/// language is not read.
pub(crate) fn index(code: &CodeFiles, root: &[RepoPath]) -> Result<CodeIndex, Unreadable> {
    let files = sources(code, root)?;
    let root = Root::of(&files, &mut Manifests::new(code.files()))?;
    let mut graph = Graph::build(&root, false);
    Ok(indexed(code, &mut graph, &files))
}

/// The Rust files among `root`, each read into `code`.
fn sources<'c>(code: &'c CodeFiles, root: &[RepoPath]) -> Result<Vec<&'c ReadFile>, Unreadable> {
    let mut files = Vec::new();
    for path in root {
        files.extend(code.source(path, CodeLanguage::RUST)?);
    }
    Ok(files)
}

/// The index of `files` of `code` over `graph`, their scoping.
fn indexed(code: &CodeFiles, graph: &mut Graph<'_>, files: &[&ReadFile]) -> CodeIndex {
    let items = graph.items();
    let mut found = Vec::new();
    let mut unresolved = Calls::new();
    for (def, from) in graph.defs.iter().zip(&graph.ids) {
        let Some(from) = *from else { continue };
        for r in def.item.refs() {
            let target = graph.resolve(def, r);
            if r.shape.is_method()
                && target == RefTarget::Unresolved
                && let Some(name) = r.path.last()
            {
                unresolved.entry(from).or_default().insert(name.clone());
            }
            items.edges_of((from, def.file, def.item), r, target, &mut found);
        }
    }
    let paths = files.iter().map(|file| file.path().clone()).collect();
    CodeIndex::new(code.clone(), paths, items, &found, unresolved)
}

/// A code root's Rust files: each one's items, the package that holds it
/// and its path there, and each package's crate name, its manifest's.
struct Root<'c> {
    read: BTreeMap<&'c RepoPath, &'c CodeItems>,
    places: BTreeMap<&'c RepoPath, (&'c RepoDir, &'c InPackage)>,
    crates: BTreeMap<&'c RepoDir, RootCrate<'c>>,
}

struct RootCrate<'c> {
    name: &'c CrateName,
    facts: PackageFacts,
    names: BTreeSet<CrateName>,
}

impl<'c> Root<'c> {
    /// The Rust files among `files`.
    fn of(files: &[&'c ReadFile], manifests: &mut Manifests<'_>) -> Result<Root<'c>, Unreadable> {
        let mut root = Root {
            read: BTreeMap::new(),
            places: BTreeMap::new(),
            crates: BTreeMap::new(),
        };
        for file in files {
            let Some(placed) = file.placed(CodeLanguage::RUST) else {
                continue;
            };
            root.read.insert(file.path(), placed.source.items());
            root.places
                .insert(file.path(), (placed.package, placed.in_package));
            if let Some(name) = placed.krate
                && let std::collections::btree_map::Entry::Vacant(entry) =
                    root.crates.entry(placed.package)
            {
                let (facts, names) = manifests.facts(placed.package)?;
                entry.insert(RootCrate { name, facts, names });
            }
        }
        Ok(root)
    }
}

/// A name's namespace.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ns {
    Type,
    Value,
    Macro,
    /// A type or a value.
    Either,
    All,
}

/// The namespaces an item's name is in.
#[derive(Clone, Copy)]
enum Names {
    /// None.
    None,
    /// Types, traits and modules.
    Type,
    /// Functions, constants and other values.
    Value,
    /// Both types and values, as a unit struct's.
    Both,
    /// Macros.
    Macro,
}

impl Ns {
    /// Whether an item of `kind` is a name of this namespace.
    fn holds(self, kind: ItemKind) -> bool {
        let names = kind.facts::<Scoped>().names;
        match self {
            Ns::Type => matches!(names, Names::Type | Names::Both),
            Ns::Value => matches!(names, Names::Value | Names::Both),
            Ns::Macro => matches!(names, Names::Macro),
            Ns::Either => matches!(names, Names::Type | Names::Value | Names::Both),
            Ns::All => !matches!(names, Names::None),
        }
    }
}

/// What a path's prefix can mean.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Hit {
    Def(usize),
    Scope(usize),
    /// A crate outside the root, and the path after it.
    External(CrateName, Vec<String>),
}

/// A module, or a body that declares items.
struct Scope<'a> {
    parent: Option<usize>,
    module: bool,
    root: usize,
    /// The item that opens it, which a crate's root has none of.
    owner: Option<usize>,
    names: BTreeMap<&'a str, Vec<usize>>,
    imports: BTreeMap<&'a str, Vec<Import<'a>>>,
    globs: Vec<Import<'a>>,
}

struct Import<'a> {
    path: &'a [String],
    visibility: Visibility,
    /// A crate rename at the root also enters Rust's extern prelude.
    extern_crate: bool,
}

impl Import<'_> {
    /// Whether code outside its module sees what it brings in.
    fn public(&self) -> bool {
        !self.visibility.is_private()
    }
}

/// One item, or use, in the order its file holds them.
struct Def<'a> {
    file: &'a RepoPath,
    item: &'a CodeItem,
    /// The scope its references resolve in.
    scope: usize,
    /// The scope it opens.
    opens: Option<usize>,
    /// The impl or trait around it, which `Self` means.
    ctx: Option<usize>,
}

/// Where the names being looked up stand, against a loop of globs or uses.
type Seen<'a> = BTreeSet<(usize, &'a str, Ns)>;

/// Each file's package and its path there.
type Places<'a> = BTreeMap<&'a RepoPath, (&'a RepoDir, &'a InPackage)>;

/// A code root's items and scopes.
#[derive(Default)]
struct Graph<'a> {
    unconditional: bool,
    scopes: Vec<Scope<'a>>,
    defs: Vec<Def<'a>>,
    files: BTreeMap<&'a RepoPath, usize>,
    /// The files a test module, or a file of one, loads.
    tested: BTreeSet<&'a RepoPath>,
    /// Each file in the order a load reached it.
    loaded: Vec<&'a RepoPath>,
    /// A package's modules and library root belong to its folder even when library names coincide.
    modules: BTreeMap<&'a RepoDir, Vec<&'a RepoPath>>,
    libraries: BTreeMap<&'a RepoDir, usize>,
    /// The root scope of each crate of the code root, by its name in Rust's
    /// spelling.
    crates: BTreeMap<String, usize>,
    /// Dependency names are local to the importing crate, including Cargo renames.
    dependencies: BTreeMap<usize, BTreeMap<String, Vec<usize>>>,
    /// What the manifest of each crate's package states, by the crate's root scope.
    packages: BTreeMap<usize, PackageFacts>,
    /// The members of a type, trait or impl by name.
    assoc: BTreeMap<(usize, &'a str), Vec<usize>>,
    /// The traits a type implements.
    traits: BTreeMap<usize, Vec<usize>>,
    /// The types an impl is for.
    impl_types: BTreeMap<usize, Vec<usize>>,
    /// The macros of a crate by name, wherever they stand in it.
    macros: BTreeMap<(usize, &'a str), Vec<usize>>,
    /// Each def's id among the root's items, once they are known.
    ids: Vec<Option<TargetId>>,
}

/// Where the items being added stand: the scope they declare their names
/// in, their file, the directory of its out-of-line modules, the impl or
/// trait around them, and the item whose members they are.
#[derive(Clone)]
struct Adding<'a> {
    scope: usize,
    file: &'a RepoPath,
    dir: RepoDir,
    ctx: Option<usize>,
    owner: Option<usize>,
}

impl<'a> Graph<'a> {
    /// The graph of the root's files, with each dependency in its importing scope.
    fn build(root: &Root<'a>, unconditional: bool) -> Self {
        let Root {
            read,
            places,
            crates,
        } = root;
        let mut graph = Self {
            unconditional,
            ..Self::default()
        };
        let place = |path| {
            places
                .get(path)
                .and_then(|(_, under)| PackagePlace::of(under))
        };
        let mut roots: Vec<(u8, &'a RepoPath)> = (read.keys())
            .filter_map(|&path| Some((place(path)?.rank()?, path)))
            .collect();
        roots.sort_unstable();
        for (rank, path) in roots {
            let fresh = !graph.files.contains_key(path);
            let before = graph.loaded.len();
            let scope = graph.add_file(read, places, path);
            if fresh
                && let Some(&(package, _)) = places.get(path)
                && let Some(krate) = crates.get(package)
            {
                if rank == 0 {
                    graph.libraries.insert(package, scope);
                    graph.crates.insert(krate.name.as_str().to_owned(), scope);
                    let loaded = graph.loaded[before..].to_vec();
                    graph.modules.insert(package, loaded);
                } else if rank == 1 {
                    (graph.modules.entry(package))
                        .or_insert_with(|| graph.loaded[before..].to_vec());
                }
            }
        }
        for &path in read.keys() {
            let scope = graph.add_file(read, places, path);
            if graph.scopes[scope].root == scope
                && let Some((dir, _)) = places.get(path)
                && let Some(krate) = crates.get(dir)
            {
                graph.packages.insert(scope, krate.facts.clone());
                for (name, at) in &krate.facts.by_path {
                    if let Some(&target) = graph.libraries.get(at) {
                        graph
                            .dependencies
                            .entry(scope)
                            .or_default()
                            .entry(name.as_str().to_owned())
                            .or_default()
                            .push(target);
                    }
                }
            }
        }
        graph.link_impls();
        graph
    }

    fn scope(&mut self, parent: Option<usize>, module: bool, owner: Option<usize>) -> usize {
        let id = self.scopes.len();
        self.scopes.push(Scope {
            parent,
            module,
            root: parent.map_or(id, |p| self.scopes[p].root),
            owner,
            names: BTreeMap::new(),
            imports: BTreeMap::new(),
            globs: Vec::new(),
        });
        id
    }

    /// Adds a crate's root file, once however many crates hold a file, so
    /// `crate` in a shared file means the first of them.
    fn add_file(
        &mut self,
        read: &BTreeMap<&'a RepoPath, &'a CodeItems>,
        places: &Places<'a>,
        path: &'a RepoPath,
    ) -> usize {
        if let Some(&scope) = self.files.get(path) {
            return scope;
        }
        let scope = self.scope(None, true, None);
        self.load(read, places, path, scope, path.dir());
        scope
    }

    /// Adds a file's items to `scope`, then the files of its out-of-line
    /// modules, so that each file's items stay together. `dir` holds the
    /// files of its out-of-line modules.
    fn load(
        &mut self,
        read: &BTreeMap<&'a RepoPath, &'a CodeItems>,
        places: &Places<'a>,
        path: &'a RepoPath,
        scope: usize,
        dir: RepoDir,
    ) {
        self.files.insert(path, scope);
        self.loaded.push(path);
        let mut pending = Vec::new();
        let top = read
            .get(path)
            .copied()
            .into_iter()
            .flat_map(CodeItems::entries);
        let items: Vec<&'a CodeItem> = top.filter_map(crate::reader::Entry::item).collect();
        let at = Adding {
            scope,
            file: path,
            dir,
            ctx: None,
            owner: None,
        };
        self.add_items(&items, &at, &mut pending);
        for (module, dir) in pending {
            let name = self.defs[module].item.name_str().unwrap_or_default();
            let found = InPackage::module_files(&dir, name)
                .into_iter()
                .flatten()
                .find_map(|file| read.get_key_value(&file));
            let (Some((&child, _)), Some(inner)) = (found, self.defs[module].opens) else {
                continue;
            };
            if self.defs[module].item.test() || self.tested.contains(path) {
                self.tested.insert(child);
            }
            if let Some(&existing) = self.files.get(child) {
                self.defs[module].opens = Some(existing);
            } else {
                let place = places
                    .get(child)
                    .and_then(|(_, under)| PackagePlace::of(under));
                self.load(read, places, child, inner, module_dir(child, place));
            }
        }
    }

    fn add_items(
        &mut self,
        items: &[&'a CodeItem],
        at: &Adding<'a>,
        pending: &mut Vec<(usize, RepoDir)>,
    ) {
        for &item in items {
            if self.unconditional && !item.unconditional() {
                continue;
            }
            let id = self.defs.len();
            self.defs.push(Def {
                file: at.file,
                item,
                scope: at.scope,
                opens: None,
                ctx: at.ctx,
            });
            if let Some(name) = item.name_str() {
                match at.owner {
                    Some(owner) => self.assoc.entry((owner, name)).or_default().push(id),
                    None if !item.kind().facts::<Scoped>().ties_type => {
                        let names = &mut self.scopes[at.scope].names;
                        names.entry(name).or_default().push(id);
                    }
                    None => {}
                }
                if Ns::Macro.holds(item.kind()) {
                    let root = self.scopes[at.scope].root;
                    self.macros.entry((root, name)).or_default().push(id);
                }
            }
            let members: Vec<&'a CodeItem> = item.members().iter().collect();
            match item.kind().facts::<Scoped>().adds {
                Adds::Use => self.add_use(item, at.scope),
                Adds::Module => {
                    let inner = self.scope(Some(at.scope), true, Some(id));
                    self.defs[id].opens = Some(inner);
                    if item.is_outline_module() {
                        pending.push((id, at.dir.clone()));
                    } else {
                        let named = item.name_str().and_then(RepoDir::named);
                        let dir = named.map_or_else(|| at.dir.clone(), |name| at.dir.below(&name));
                        let within = Adding {
                            scope: inner,
                            dir,
                            ctx: None,
                            owner: None,
                            ..at.clone()
                        };
                        self.add_items(&members, &within, pending);
                    }
                }
                Adds::Owned => {
                    let within = Adding {
                        ctx: Some(id),
                        owner: Some(id),
                        ..at.clone()
                    };
                    self.add_items(&members, &within, pending);
                }
                Adds::Through => {
                    self.add_use(item, at.scope);
                    self.add_items(&members, at, pending);
                }
                Adds::Block if !members.is_empty() => {
                    let block = self.scope(Some(at.scope), false, Some(id));
                    self.defs[id].scope = block;
                    self.defs[id].opens = Some(block);
                    let within = Adding {
                        scope: block,
                        owner: None,
                        ..at.clone()
                    };
                    self.add_items(&members, &within, pending);
                }
                Adds::Block => {}
            }
        }
    }

    /// The names a use item or crate rename brings into `scope`.
    fn add_use(&mut self, item: &'a CodeItem, scope: usize) {
        for r in item.refs() {
            let import = Import {
                path: &r.path,
                visibility: item.visibility(),
                extern_crate: item.kind() == ItemKind::OTHER,
            };
            match &r.shape {
                RefShape::Import(name) if name != "_" => {
                    let imports = &mut self.scopes[scope].imports;
                    imports.entry(name).or_default().push(import);
                }
                RefShape::Glob => self.scopes[scope].globs.push(import),
                RefShape::Import(_)
                | RefShape::Type
                | RefShape::Value
                | RefShape::Either
                | RefShape::Macro
                | RefShape::Method(_)
                | RefShape::ImplFor
                | RefShape::Implements
                | RefShape::Plumbing => {}
            }
        }
    }

    /// Ties each impl's members to the types it is for.
    fn link_impls(&mut self) {
        for id in 0..self.defs.len() {
            let def = &self.defs[id];
            if !def.item.kind().facts::<Scoped>().ties_type {
                continue;
            }
            let (item, scope) = (def.item, def.scope);
            let of = |stands: fn(&RefShape) -> bool| {
                let found = item.refs().iter().find(|r| stands(&r.shape));
                let path = found.map_or(&[][..], |r| &r.path[..]);
                let hits = self.walk(path, scope, None, Ns::Type, &mut Seen::new());
                let defs = hits.into_iter().filter_map(|h| match h {
                    Hit::Def(d) => Some(d),
                    Hit::Scope(_) | Hit::External(..) => None,
                });
                defs.collect::<Vec<usize>>()
            };
            let (types, traits) = (of(RefShape::is_impl_for), of(RefShape::is_implements));
            for ty in &types {
                self.traits.entry(*ty).or_default().extend(&traits);
                for name in item.members().iter().filter_map(CodeItem::name_str) {
                    let found = self.assoc.get(&(id, name)).cloned().unwrap_or_default();
                    self.assoc.entry((*ty, name)).or_default().extend(found);
                }
            }
            self.impl_types.insert(id, types);
        }
    }

    fn module_of(&self, mut scope: usize) -> usize {
        while !self.scopes[scope].module {
            match self.scopes[scope].parent {
                Some(parent) => scope = parent,
                None => break,
            }
        }
        scope
    }

    fn super_of(&self, scope: usize) -> Option<usize> {
        let parent = self.scopes[self.module_of(scope)].parent?;
        Some(self.module_of(parent))
    }

    fn is_within(&self, mut scope: usize, ancestor: usize) -> bool {
        loop {
            if scope == ancestor {
                return true;
            }
            match self.scopes[scope].parent {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
    }

    /// What `name` means directly in a scope. A glob's target shows what it
    /// holds publicly, and all of it to code within it.
    fn in_scope<'p>(
        &self,
        scope: usize,
        name: &'p str,
        ns: Ns,
        private: bool,
        seen: &mut Seen<'p>,
    ) -> Vec<Hit>
    where
        'a: 'p,
    {
        if !seen.insert((scope, name, ns)) {
            return Vec::new();
        }
        let holder = &self.scopes[scope];
        let shown = |d: &&usize| private || !self.defs[**d].item.visibility().is_private();
        let mut hits: Vec<Hit> = (holder.names.get(name).into_iter().flatten())
            .filter(shown)
            .filter(|d| ns.holds(self.defs[**d].item.kind()))
            .map(|d| Hit::Def(*d))
            .collect();
        for import in holder.imports.get(name).into_iter().flatten() {
            if private || import.public() {
                hits.extend(self.walk(import.path, scope, None, ns, seen));
            }
        }
        if hits.is_empty() {
            for glob in &holder.globs {
                if !(private || glob.public()) {
                    continue;
                }
                for target in self.walk(glob.path, scope, None, Ns::Type, seen) {
                    let opened = match target {
                        Hit::Scope(t) => Some(t),
                        Hit::Def(d) if self.defs[d].item.kind().facts::<Scoped>().glob_members => {
                            hits.extend(self.assoc_of(d, name).into_iter().map(Hit::Def));
                            None
                        }
                        Hit::Def(d) => self.defs[d].opens,
                        Hit::External(..) => None,
                    };
                    if let Some(t) = opened {
                        let inside = self.is_within(scope, t);
                        hits.extend(self.in_scope(t, name, ns, inside, seen));
                    }
                }
            }
        }
        if hits.is_empty() && holder.root == scope {
            hits.extend(self.macro_fallback(scope, name, ns));
        }
        seen.remove(&(scope, name, ns));
        hits
    }

    /// What a path's first word means from a scope: its own names, then the
    /// enclosing bodies', the crates, and the prelude.
    fn lexical<'p>(&self, scope: usize, name: &'p str, ns: Ns, seen: &mut Seen<'p>) -> Vec<Hit>
    where
        'a: 'p,
    {
        let mut at = scope;
        loop {
            let hits = self.in_scope(at, name, ns, true, seen);
            if !hits.is_empty() {
                return hits;
            }
            match self.scopes[at].parent {
                Some(parent) if !self.scopes[at].module => at = parent,
                _ => break,
            }
        }
        let fallback = self.macro_fallback(self.scopes[scope].root, name, ns);
        if !fallback.is_empty() {
            return fallback;
        }
        let crates = self.crate_hits(scope, name);
        if !crates.is_empty() {
            return crates;
        }
        let prelude = if ns == Ns::Macro {
            macro_in_prelude(name)
        } else {
            in_prelude(name)
        };
        if prelude {
            return vec![Hit::External(
                fair_base::fixed!(CrateName, "std"),
                vec![name.to_owned()],
            )];
        }
        Vec::new()
    }

    fn crate_hits(&self, scope: usize, name: &str) -> Vec<Hit> {
        let root = self.scopes[scope].root;
        let alias = self.scopes[root]
            .imports
            .get(name)
            .into_iter()
            .flatten()
            .find(|import| import.extern_crate);
        let name = match alias.map(|import| import.path) {
            Some([_, source]) => source,
            Some(_) => return vec![Hit::Scope(root)],
            None => name,
        };
        if let Some(roots) = self.dependencies.get(&root).and_then(|deps| deps.get(name)) {
            return roots.iter().copied().map(Hit::Scope).collect();
        }
        if let Some(&scope) = self.crates.get(name) {
            return vec![Hit::Scope(scope)];
        }
        if alias.is_some()
            && let Ok(source) = name.parse()
        {
            return vec![Hit::External(source, Vec::new())];
        }
        Vec::new()
    }

    /// The macros of `name` the crate whose root scope is `root` defines,
    /// wherever they stand in it, which a macro's name in `ns` falls back to
    /// once its scopes hold none.
    fn macro_fallback(&self, root: usize, name: &str, ns: Ns) -> Vec<Hit> {
        if ns != Ns::Macro {
            return Vec::new();
        }
        let found = self.macros.get(&(root, name)).into_iter().flatten();
        found.map(|d| Hit::Def(*d)).collect()
    }

    fn self_hits(&self, ctx: Option<usize>) -> Vec<Hit> {
        let Some(ctx) = ctx else { return Vec::new() };
        match self.impl_types.get(&ctx) {
            Some(types) => types.iter().map(|t| Hit::Def(*t)).collect(),
            None => vec![Hit::Def(ctx)],
        }
    }

    fn assoc_of(&self, def: usize, name: &str) -> Vec<usize> {
        if let Some(found) = self.assoc.get(&(def, name)).filter(|f| !f.is_empty()) {
            return found.clone();
        }
        let traits = self.traits.get(&def).into_iter().flatten();
        traits
            .filter_map(|t| self.assoc.get(&(*t, name)))
            .flatten()
            .copied()
            .collect()
    }

    /// What one more segment means under a hit.
    fn step<'p>(&self, hit: &Hit, segment: &'p str, ns: Ns, seen: &mut Seen<'p>) -> Vec<Hit>
    where
        'a: 'p,
    {
        let in_scope = |s: usize, seen: &mut Seen<'p>| match segment {
            "super" => self.super_of(s).map(Hit::Scope).into_iter().collect(),
            "self" => vec![Hit::Scope(s)],
            _ => self.in_scope(s, segment, ns, true, seen),
        };
        match hit {
            Hit::External(name, path) => {
                let mut path = path.clone();
                path.push(segment.to_owned());
                vec![Hit::External(name.clone(), path)]
            }
            Hit::Scope(s) => in_scope(*s, seen),
            Hit::Def(d) => {
                let def = &self.defs[*d];
                match def.item.kind().facts::<Scoped>().step {
                    PathStep::Scope => def.opens.map_or_else(Vec::new, |s| in_scope(s, seen)),
                    PathStep::Aliased => {
                        let aliased = def.item.refs().iter().find(|r| r.shape.is_type());
                        let path = aliased.map_or(&[][..], |r| &r.path[..]);
                        let hits = self.walk(path, def.scope, def.ctx, Ns::Type, seen);
                        hits.iter()
                            .flat_map(|h| self.step(h, segment, ns, seen))
                            .collect()
                    }
                    PathStep::Members => self
                        .assoc_of(*d, segment)
                        .into_iter()
                        .map(Hit::Def)
                        .collect(),
                }
            }
        }
    }

    /// What a path means from a scope. A path that runs out on a type means
    /// that type.
    fn walk<'p>(
        &self,
        path: &'p [String],
        scope: usize,
        ctx: Option<usize>,
        ns: Ns,
        seen: &mut Seen<'p>,
    ) -> Vec<Hit>
    where
        'a: 'p,
    {
        let Some((first, mut rest)) = path.split_first() else {
            return Vec::new();
        };
        let first_ns = |rest: &[String]| if rest.is_empty() { ns } else { Ns::Type };
        let mut hits = match first.as_str() {
            "::" => {
                let Some((name, after)) = rest.split_first() else {
                    return Vec::new();
                };
                rest = after;
                let crates = self.crate_hits(scope, name);
                if crates.is_empty() {
                    (name.parse::<CrateName>().ok())
                        .map(|name| Hit::External(name, Vec::new()))
                        .into_iter()
                        .collect()
                } else {
                    crates
                }
            }
            "crate" | "$crate" => vec![Hit::Scope(self.scopes[scope].root)],
            "self" => vec![Hit::Scope(self.module_of(scope))],
            "super" => self.super_of(scope).map(Hit::Scope).into_iter().collect(),
            "Self" => self.self_hits(ctx),
            name => {
                let hits = self.lexical(scope, name, first_ns(rest), seen);
                if hits.is_empty() && !rest.is_empty() && name.starts_with(char::is_lowercase) {
                    return (name.parse::<CrateName>().ok())
                        .map(|name| Hit::External(name, rest.to_vec()))
                        .into_iter()
                        .collect();
                }
                hits
            }
        };
        for (at, segment) in rest.iter().enumerate() {
            let last = at + 1 == rest.len();
            let wanted = if last { ns } else { Ns::Type };
            let mut next: Vec<Hit> = Vec::new();
            for hit in &hits {
                next.extend(self.step(hit, segment, wanted, seen));
            }
            if next.is_empty() {
                hits.retain(|h| match h {
                    Hit::Def(d) => self.defs[*d].item.kind().facts::<Scoped>().ends_path,
                    Hit::Scope(_) => false,
                    Hit::External(..) => true,
                });
                return hits;
            }
            hits = next;
        }
        hits
    }

    /// The key of the item `def`, where it has a symbol.
    fn key(&self, def: usize) -> Option<ItemKey> {
        let def = &self.defs[def];
        Some(ItemKey::new(def.file.clone(), def.item.symbol()?.clone()))
    }

    /// What a path whose hits are `hits` names, from a package that
    /// declares the crates `declared`: the one item it means, an external
    /// item of a declared crate, or unread.
    fn named(&self, hits: Vec<Hit>, declared: Option<&BTreeSet<CrateName>>) -> Named {
        let mut items: Vec<ItemKey> = (hits.iter())
            .filter_map(|hit| match hit {
                Hit::Def(d) => self.key(*d),
                Hit::Scope(_) | Hit::External(..) => None,
            })
            .collect();
        items.sort();
        items.dedup();
        match items.len() {
            1 => return items.pop().map_or(Named::Unread, Named::Item),
            0 => {}
            _ => return Named::Unread,
        }
        let external = hits.into_iter().find_map(|hit| match hit {
            Hit::External(krate, path) => Some((krate, path)),
            Hit::Def(_) | Hit::Scope(_) => None,
        });
        match external {
            Some((krate, path)) if declared.is_some_and(|d| d.contains(&krate)) => {
                Named::External(ExternalName::new(krate, &path))
            }
            Some(_) | None => Named::Unread,
        }
    }

    /// What the crate root `root` gives: each public item, each name a
    /// public `use` brings in and each a public glob opens, through public
    /// modules, at each path that reaches it; a package that declares the
    /// crates `declared`.
    fn exports(&self, root: usize, declared: &BTreeSet<CrateName>) -> Vec<Export> {
        let mut out = Vec::new();
        self.export_scope(
            root,
            &mut Vec::new(),
            declared,
            &mut BTreeSet::new(),
            &mut out,
        );
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out.dedup();
        out
    }

    /// The macros the crate root `root` gives: each `#[macro_export]` macro
    /// of its crate, at the root wherever it stands, in the order of their
    /// names; a package that declares the crates `declared`.
    fn macro_exports(&self, root: usize, declared: &BTreeSet<CrateName>) -> Vec<Export> {
        let macros = (self.macros.range((root, "")..))
            .take_while(|((at, _), _)| *at == root)
            .flat_map(|((_, name), defs)| defs.iter().map(move |&d| (*name, d)));
        macros
            .filter(|&(_, d)| self.defs[d].item.is_macro_export())
            .map(|(name, d)| {
                let named = self.named(vec![Hit::Def(d)], Some(declared));
                Export::new(&[name.to_owned()], named)
            })
            .collect()
    }

    /// The exports of `scope` under `prefix`; `open` holds the scopes the
    /// walk is inside, so a module that re-exports one around it ends.
    fn export_scope(
        &self,
        scope: usize,
        prefix: &mut Vec<String>,
        declared: &BTreeSet<CrateName>,
        open: &mut BTreeSet<usize>,
        out: &mut Vec<Export>,
    ) {
        if !open.insert(scope) {
            return;
        }
        self.export_names(scope, prefix, declared, open, out);
        open.remove(&scope);
    }

    fn export_names(
        &self,
        scope: usize,
        prefix: &mut Vec<String>,
        declared: &BTreeSet<CrateName>,
        seen: &mut BTreeSet<usize>,
        out: &mut Vec<Export>,
    ) {
        let holder = &self.scopes[scope];
        for (name, defs) in &holder.names {
            for &d in defs {
                if self.defs[d].item.visibility().is_public() {
                    self.export_hit(Hit::Def(d), name, prefix, declared, seen, out);
                }
            }
        }
        for (name, imports) in &holder.imports {
            for import in imports {
                if !import.visibility.is_public() {
                    continue;
                }
                let hits = self.walk(import.path, scope, None, Ns::All, &mut Seen::new());
                if hits.is_empty() {
                    let mut path = prefix.clone();
                    path.push((*name).to_owned());
                    out.push(Export::new(&path, Named::Unread));
                }
                for hit in hits {
                    self.export_hit(hit, name, prefix, declared, seen, out);
                }
            }
        }
        for glob in &holder.globs {
            if !glob.visibility.is_public() {
                continue;
            }
            for target in self.walk(glob.path, scope, None, Ns::Type, &mut Seen::new()) {
                let opened = match target {
                    Hit::Scope(t) => Some(t),
                    Hit::Def(d)
                        if matches!(
                            self.defs[d].item.kind().facts::<Scoped>().step,
                            PathStep::Scope
                        ) =>
                    {
                        self.defs[d].opens
                    }
                    Hit::Def(_) | Hit::External(..) => None,
                };
                if let Some(t) = opened {
                    self.export_scope(t, prefix, declared, seen, out);
                }
            }
        }
    }

    /// The export `hit` gives under the name `name`: a module's exports
    /// under its name, or one export.
    fn export_hit(
        &self,
        hit: Hit,
        name: &str,
        prefix: &mut Vec<String>,
        declared: &BTreeSet<CrateName>,
        seen: &mut BTreeSet<usize>,
        out: &mut Vec<Export>,
    ) {
        let opened = match &hit {
            Hit::Scope(s) => Some(Some(*s)),
            Hit::Def(d)
                if matches!(
                    self.defs[*d].item.kind().facts::<Scoped>().step,
                    PathStep::Scope
                ) =>
            {
                Some(self.defs[*d].opens)
            }
            Hit::Def(_) | Hit::External(..) => None,
        };
        prefix.push(name.to_owned());
        match opened {
            Some(Some(inner)) => self.export_scope(inner, prefix, declared, seen, out),
            Some(None) => {}
            None => out.push(Export::new(prefix, self.named(vec![hit], Some(declared)))),
        }
        prefix.pop();
    }

    /// The root's items, with each def's id among them.
    fn items(&mut self) -> RootItems {
        let symbols = (self.defs.iter()).filter_map(|def| Some((def.file, def.item.symbol()?)));
        let items = RootItems::of(symbols);
        self.ids = (self.defs.iter())
            .map(|def| items.find(def.file, def.item.symbol()?))
            .collect();
        items
    }

    /// A reference's target from its path's hits.
    fn target(&self, hits: Vec<Hit>) -> RefTarget {
        let mut items = Vec::new();
        let mut external = None;
        let mut whole_crate = false;
        let id = |def: usize| self.ids.get(def).copied().flatten();
        for hit in hits {
            match hit {
                Hit::Def(d) => items.extend(id(d)),
                Hit::Scope(s) => match self.scopes[s].owner {
                    Some(owner) => items.extend(id(owner)),
                    None => whole_crate = true,
                },
                Hit::External(name, path) => external = Some(ExternalName::new(name, &path)),
            }
        }
        items.sort();
        items.dedup();
        match external {
            Some(name) if items.is_empty() => RefTarget::External(name),
            _ if items.is_empty() && !whole_crate => RefTarget::Unresolved,
            _ => RefTarget::Items(items),
        }
    }

    fn resolve(&self, def: &Def<'a>, r: &'a CodeRef) -> RefTarget {
        let ns = match &r.shape {
            RefShape::Type | RefShape::ImplFor | RefShape::Implements | RefShape::Glob => Ns::Type,
            RefShape::Value | RefShape::Plumbing => Ns::Value,
            RefShape::Either => Ns::Either,
            RefShape::Macro => Ns::Macro,
            RefShape::Import(_) => Ns::All,
            RefShape::Method(receiver) => return self.method(def, &r.path, receiver),
        };
        self.target(self.walk(&r.path, def.scope, def.ctx, ns, &mut Seen::new()))
    }

    /// What a call on a value means: the method of its name on `self`'s type, or on the type its
    /// receiver writes, but where that is a trait impl's member, which the trait's method names too.
    fn method(&self, def: &Def<'a>, path: &'a [String], receiver: &'a Receiver) -> RefTarget {
        let on_self = matches!(path, [on, _] if on == "self");
        let on: Vec<Hit> = if on_self {
            self.self_hits(def.ctx)
        } else {
            (self.values(def, receiver).into_iter())
                .flat_map(|value| self.types(value))
                .collect()
        };
        let Some(method) = path.last() else {
            return RefTarget::Unresolved;
        };
        let found: Vec<usize> = (on.into_iter())
            .flat_map(|hit| match hit {
                Hit::Def(d) => self.assoc_of(d, method),
                Hit::Scope(_) | Hit::External(..) => Vec::new(),
            })
            .collect();
        let in_trait_impl = |d: &usize| {
            self.defs[*d]
                .item
                .symbol()
                .is_some_and(Symbol::in_trait_impl)
        };
        if !on_self && found.iter().any(in_trait_impl) {
            return RefTarget::Unresolved;
        }
        self.target(found.into_iter().map(Hit::Def).collect())
    }

    /// The types the code writes of the value `receiver` reads in `def`.
    fn values(&self, def: &Def<'a>, receiver: &'a Receiver) -> Vec<Written<'a>> {
        match receiver {
            Receiver::Unseen => Vec::new(),
            Receiver::Of(ty) => vec![Written::at(ty, def)],
            Receiver::Given(path) => {
                (self.walk(path, def.scope, def.ctx, Ns::Value, &mut Seen::new()))
                    .into_iter()
                    .filter_map(|hit| self.gives(&hit))
                    .collect()
            }
            Receiver::Returned(on, method) => (self.values(def, on).into_iter())
                .flat_map(|value| self.returned(value, method))
                .collect(),
            Receiver::Field(on, field) => (self.values(def, on).into_iter())
                .flat_map(|value| self.field(value, field))
                .collect(),
            Receiver::Tried(on) => self.tried(def, on),
            Receiver::Iterated(on) => (self.values(def, on).into_iter())
                .flat_map(|value| self.iterated(value))
                .collect(),
            Receiver::Matched(on, path, field) => {
                let hits = self.walk(path, def.scope, def.ctx, Ns::Either, &mut Seen::new());
                if *field == Field::At(0) && self.own_item(def.scope, &hits, &WRAPPERS) {
                    return self.tried(def, on);
                }
                (hits.into_iter())
                    .filter_map(|hit| match hit {
                        Hit::Def(d) => self.field_of(d, field),
                        Hit::Scope(_) | Hit::External(..) => None,
                    })
                    .collect()
            }
        }
    }

    /// What `?` gives of the value `on` reads in `def`.
    fn tried(&self, def: &Def<'a>, on: &'a Receiver) -> Vec<Written<'a>> {
        (self.values(def, on).into_iter())
            .filter_map(|value| self.held(value))
            .collect()
    }

    /// What a call of the function `hit` gives, where its signature writes its result.
    fn gives(&self, hit: &Hit) -> Option<Written<'a>> {
        let function = match hit {
            Hit::Def(d) => &self.defs[*d],
            Hit::Scope(_) | Hit::External(..) => return None,
        };
        let gives = (function.item.shape())
            .and_then(ItemShape::signature)
            .and_then(CodeSignature::gives)?;
        Some(Written::at(gives, function))
    }

    /// What the method `method` gives, called on a value of `value`: what the method of its
    /// type writes as its result, or what `.unwrap()` and `.expect()` give of Rust's own `Option`
    /// or `Result`.
    fn returned(&self, value: Written<'a>, method: &str) -> Vec<Written<'a>> {
        if matches!(method, "unwrap" | "expect")
            && let Some(held) = self.held(value)
        {
            return vec![held];
        }
        (self.types(value).into_iter())
            .flat_map(|hit| match hit {
                Hit::Def(d) => self.assoc_of(d, method),
                Hit::Scope(_) | Hit::External(..) => Vec::new(),
            })
            .filter_map(|d| self.gives(&Hit::Def(d)))
            .collect()
    }

    /// The type a field of a value of `value` writes: a tuple's element, or the field of the
    /// struct its type names.
    fn field(&self, value: Written<'a>, field: &Field) -> Vec<Written<'a>> {
        let value = value.bound();
        if let (CodeType::Tuple(parts), Field::At(at)) = (value.ty.referent(), field) {
            return parts
                .get(*at)
                .map(|part| value.with(part))
                .into_iter()
                .collect();
        }
        (self.types(value).into_iter())
            .filter_map(|hit| match hit {
                Hit::Def(d) => self.field_of(d, field),
                Hit::Scope(_) | Hit::External(..) => None,
            })
            .collect()
    }

    /// The type the field `field` of the struct or variant `d` writes.
    fn field_of(&self, d: usize, field: &Field) -> Option<Written<'a>> {
        let holder = &self.defs[d];
        let fields = holder.item.shape()?.fields();
        let found = match field {
            Field::At(at) => fields.get(*at).filter(|found| found.name.is_none()),
            Field::Named(name) => (fields.iter())
                .find(|found| found.name.as_ref().is_some_and(|named| &*named.0 == name)),
        }?;
        Some(Written {
            ty: &found.ty,
            scope: holder.scope,
            ctx: Some(d),
            alias: None,
        })
    }

    /// What `?`, `.unwrap()` and `.expect()` give of a value of `value`, where its type is Rust's
    /// own `Option` or `Result`: the type it holds.
    fn held(&self, value: Written<'a>) -> Option<Written<'a>> {
        let (value, path, hits) = self.typed(value)?;
        let ty = (path.args().first()).filter(|_| self.own_item(value.scope, &hits, &HOLDERS))?;
        Some(value.with(ty))
    }

    /// What a `for` takes of a value of `value`: a slice's or an array's element, the first
    /// argument of Rust's own collections, or the `Item` of Rust's own iterator traits that an
    /// `impl` type is bound by.
    fn iterated(&self, value: Written<'a>) -> Vec<Written<'a>> {
        let value = value.bound();
        match value.ty.referent() {
            CodeType::Slice { of, .. } => vec![value.with(of)],
            CodeType::Bounds(bounds) => (bounds.iter())
                .filter_map(|bound| {
                    let item = bound.item_binding()?;
                    let hits = self.named_by(bound, value);
                    self.own_item(value.scope, &hits, &ITERATORS)
                        .then(|| value.with(item))
                })
                .collect(),
            _ => (self.typed(value).into_iter())
                .filter_map(|(value, path, hits)| {
                    let item = (path.args().first())
                        .filter(|_| self.own_item(value.scope, &hits, &COLLECTIONS))?;
                    Some(value.with(item))
                })
                .collect(),
        }
    }

    /// The types of the root a type the code writes names, through its references.
    fn types(&self, value: Written<'a>) -> Vec<Hit> {
        self.typed(value).map_or_else(Vec::new, |(_, _, hits)| hits)
    }

    /// The path a type the code writes is, through its references, a parameter of the alias it
    /// was read through and the root's own type aliases, as it is written there, with what the
    /// path names.
    fn typed(&self, value: Written<'a>) -> Option<(Written<'a>, &'a TypePath, Vec<Hit>)> {
        let mut value = value.bound();
        for _ in 0..ALIASES {
            let path = value.ty.referent().whole_path()?;
            let hits = self.named_by(path, value);
            let aliased = match hits[..] {
                [Hit::Def(d)] => match self.defs[d].item.shape() {
                    Some(ItemShape::Alias { generics, to }) => Some((&self.defs[d], generics, to)),
                    _ => None,
                },
                _ => None,
            };
            let Some((alias, params, to)) = aliased else {
                return Some((value, path, hits));
            };
            let bound = Aliased {
                params,
                args: path.args(),
                scope: value.scope,
                ctx: value.ctx,
            };
            value = Written {
                ty: to,
                scope: alias.scope,
                ctx: alias.ctx,
                alias: Some(bound),
            }
            .bound();
        }
        None
    }

    /// What the type path `path`, written where `value` is, names.
    fn named_by(&self, path: &TypePath, value: Written<'a>) -> Vec<Hit> {
        let words: Vec<String> = path.segment_names().map(str::to_owned).collect();
        self.walk(&words, value.scope, value.ctx, Ns::Type, &mut Seen::new())
    }

    /// Whether one of `hits`, read in `scope`, is the item of Rust's own library at one of
    /// `paths`.
    fn own_item(&self, scope: usize, hits: &[Hit], paths: &[&[&str]]) -> bool {
        hits.iter().any(|hit| match hit {
            Hit::External(krate, path) => {
                self.rust_library(scope, krate)
                    && (paths.iter())
                        .any(|own| own.iter().copied().eq(path.iter().map(String::as_str)))
            }
            Hit::Def(_) | Hit::Scope(_) => false,
        })
    }

    /// Whether the crate `krate` outside the root is Rust's own library to the code in `scope`.
    fn rust_library(&self, scope: usize, krate: &CrateName) -> bool {
        let root = self.scopes[scope].root;
        match self.packages.get(&root) {
            Some(facts) => in_rust_library(krate, &facts.by_path, &facts.others),
            None => krate.own(),
        }
    }
}

/// How many of the root's own type aliases a type is followed through, against a loop of them.
const ALIASES: usize = 8;

/// Rust's own `Option` and `Result`, whose `?`, `.unwrap()` and `.expect()` give their first
/// type argument.
const HOLDERS: [&[&str]; 4] = [
    &["Option"],
    &["option", "Option"],
    &["Result"],
    &["result", "Result"],
];

/// Rust's own `Some` and `Ok`, whose pattern binds what `?` gives of the value it matches.
const WRAPPERS: [&[&str]; 4] = [
    &["Some"],
    &["option", "Option", "Some"],
    &["Ok"],
    &["result", "Result", "Ok"],
];

/// Rust's own collections, each of whose items a `for` takes is its first type argument.
const COLLECTIONS: [&[&str]; 14] = [
    &["Vec"],
    &["vec", "Vec"],
    &["Option"],
    &["option", "Option"],
    &["collections", "VecDeque"],
    &["collections", "vec_deque", "VecDeque"],
    &["collections", "BTreeSet"],
    &["collections", "btree_set", "BTreeSet"],
    &["collections", "HashSet"],
    &["collections", "hash_set", "HashSet"],
    &["collections", "BinaryHeap"],
    &["collections", "binary_heap", "BinaryHeap"],
    &["collections", "LinkedList"],
    &["collections", "linked_list", "LinkedList"],
];

/// Rust's own iterator traits, whose `Item` binding is what a `for` takes of a value of a type
/// bound by them.
const ITERATORS: [&[&str]; 8] = [
    &["Iterator"],
    &["iter", "Iterator"],
    &["IntoIterator"],
    &["iter", "IntoIterator"],
    &["DoubleEndedIterator"],
    &["iter", "DoubleEndedIterator"],
    &["ExactSizeIterator"],
    &["iter", "ExactSizeIterator"],
];

/// A type as the code writes it, with the scope its paths resolve in, the impl or type `Self`
/// means there, and the alias it was read through.
#[derive(Clone, Copy)]
struct Written<'a> {
    ty: &'a CodeType,
    scope: usize,
    ctx: Option<usize>,
    alias: Option<Aliased<'a>>,
}

/// The type parameters of a type alias, bound to the arguments that a type naming it writes in
/// its scope.
#[derive(Clone, Copy)]
struct Aliased<'a> {
    params: &'a [TypeParam],
    args: &'a [CodeType],
    scope: usize,
    ctx: Option<usize>,
}

impl<'a> Written<'a> {
    /// The type `ty`, written in the item `def`.
    fn at(ty: &'a CodeType, def: &Def<'a>) -> Written<'a> {
        Written {
            ty,
            scope: def.scope,
            ctx: def.ctx,
            alias: None,
        }
    }

    /// The type `ty`, written where this one is.
    fn with(self, ty: &'a CodeType) -> Written<'a> {
        Written { ty, ..self }
    }

    /// This type, or the argument written for it where it is a parameter of its alias.
    fn bound(self) -> Written<'a> {
        let (CodeType::Param(name), Some(alias)) = (self.ty.referent(), self.alias) else {
            return self;
        };
        let at = alias.params.iter().position(|param| param.name == *name);
        match at.and_then(|at| alias.args.get(at)) {
            Some(arg) => Written {
                ty: arg,
                scope: alias.scope,
                ctx: alias.ctx,
                alias: None,
            },
            None => self,
        }
    }
}

/// The directory that holds the out-of-line child modules of the module in
/// `file`, at `place` in its package: beside it for a crate root and a
/// `mod` file, else the directory named for it.
fn module_dir(file: &RepoPath, place: Option<PackagePlace>) -> RepoDir {
    let parent = file.dir();
    let suffix = format!(".{}", CodeLanguage::RUST.extension());
    let stem = file.file_name().strip_suffix(&suffix);
    match stem.and_then(RepoDir::named) {
        Some(stem) if !place.is_some_and(PackagePlace::root) && stem.name() != Some("mod") => {
            parent.below(&stem)
        }
        _ => parent,
    }
}

/// Candidate ancestor files that can declare the out-of-line `mod` loading
/// the Rust file at `in_package` under `package`, each paired with the
/// symbol of that `mod` declaration inside the ancestor file, nearest first.
pub(crate) fn module_ancestors(
    package: &RepoDir,
    in_package: &InPackage,
) -> Vec<(RepoPath, Symbol)> {
    let Some(levels) = ModuleLevels::of(in_package) else {
        return Vec::new();
    };
    let join_path = |rel: &str| -> Option<RepoPath> {
        let rel = rel.parse::<RepoPath>().ok()?;
        Some(package.join(&rel))
    };
    let mut out = Vec::new();
    for j in (0..levels.steps.len()).rev() {
        let Ok(sym) = levels.steps[j..].join("::").parse::<Symbol>() else {
            continue;
        };
        out.extend(
            (levels.files_above(j).iter())
                .filter_map(|file| join_path(file))
                .map(|file| (file, sym.clone())),
        );
    }
    out
}

/// The module path of a Rust file under its package, and the files that load
/// each level of it: the one place Rust's module-file rule is stated.
pub(crate) struct ModuleLevels {
    prefix: String,
    roots: Vec<String>,
    steps: Vec<String>,
}

impl ModuleLevels {
    /// The levels of the Rust file at `in_package`; none for a crate root, a
    /// test target, or a file no module declares.
    pub(crate) fn of(in_package: &InPackage) -> Option<ModuleLevels> {
        let place = PackagePlace::of(in_package)?;
        if place.root() || place.is_test() {
            return None;
        }
        let steps: Vec<&str> = in_package.steps().collect();
        let (prefix, roots, rest): (&[&str], Vec<String>, &[&str]) = match steps.as_slice() {
            ["src", "bin", bin, rest @ ..] => (
                &steps[..3],
                vec![
                    format!("src/bin/{bin}/main.rs"),
                    format!("src/bin/{bin}.rs"),
                ],
                rest,
            ),
            ["src", rest @ ..] => (
                &steps[..1],
                vec!["src/lib.rs".to_owned(), "src/main.rs".to_owned()],
                rest,
            ),
            ["examples", ex, rest @ ..] => (
                &steps[..2],
                vec![
                    format!("examples/{ex}/main.rs"),
                    format!("examples/{ex}.rs"),
                ],
                rest,
            ),
            _ => return None,
        };
        let (last, dirs) = rest.split_last()?;
        let ext = format!(".{}", CodeLanguage::RUST.extension());
        let stem = last.strip_suffix(&ext)?;
        let mut mod_steps: Vec<&str> = dirs.to_vec();
        if stem != "mod" {
            mod_steps.push(stem);
        }
        if mod_steps.is_empty() {
            return None;
        }
        Some(ModuleLevels {
            prefix: prefix.join("/"),
            roots,
            steps: mod_steps.into_iter().map(str::to_owned).collect(),
        })
    }

    /// The name the nearest level's `mod` line declares the file by.
    pub(crate) fn name(&self) -> &str {
        self.steps.last().map_or("", String::as_str)
    }

    /// The files, relative to the package, that load the module path's first
    /// `j` steps, in the order that picks one: the crate roots for none.
    fn files_above(&self, j: usize) -> Vec<String> {
        if j == 0 {
            return self.roots.clone();
        }
        let chain = self.steps[..j].join("/");
        let prefix = &self.prefix;
        vec![
            format!("{prefix}/{chain}.rs"),
            format!("{prefix}/{chain}/mod.rs"),
        ]
    }

    /// The files, relative to the package, whose `mod` line declares the file
    /// directly, nearest first.
    pub(crate) fn declaring(&self) -> Vec<String> {
        self.files_above(self.steps.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::testing;

    /// Each path the item `symbol` of `path` refers to, with its target as
    /// `file#symbol`, an external crate as `crate:name`, and anything else
    /// as `?`.
    fn targets(files: &[(&str, &str)], path: &str, symbol: &str) -> Vec<String> {
        let tree: BTreeMap<RepoPath, String> = (files.iter())
            .map(|(path, text)| (path.parse::<RepoPath>().unwrap(), (*text).to_owned()))
            .collect();
        let paths: Vec<RepoPath> = tree.keys().cloned().collect();
        let code = testing::reading(tree);
        let read: Vec<&ReadFile> = (paths.iter())
            .filter_map(|path| code.read(path).unwrap())
            .collect();
        let root = Root::of(&read, &mut Manifests::new(code.files())).unwrap();
        let (path, symbol) = (path.parse::<RepoPath>().unwrap(), symbol.parse().unwrap());
        let mut graph = Graph::build(&root, false);
        let items = graph.items();
        let def = (graph.defs.iter())
            .find(|def| *def.file == path && def.item.symbol() == Some(&symbol))
            .unwrap();
        let shown = |target: RefTarget| match target {
            RefTarget::Items(ids) => (ids.iter())
                .filter_map(|id| items.key(*id))
                .map(|k| format!("{}#{}", k.path(), k.symbol()))
                .collect::<Vec<_>>()
                .join(" "),
            RefTarget::External(name) => format!("crate:{}", name.krate),
            RefTarget::Unresolved => "?".to_owned(),
        };
        (def.item.refs().iter())
            .map(|r| format!("{} = {}", r.path.join("::"), shown(graph.resolve(def, r))))
            .collect()
    }

    #[test]
    fn index_resolves_through_uses_modules_and_re_exports() {
        let files = [
            ("Cargo.toml", "[package]\nname = \"my-app\"\n"),
            (
                "src/lib.rs",
                "pub mod a;\nmod b;\npub use b::deep::Far as Near;\npub use a::*;\nmod inline {\n    use super::{a::{self, Thing as Renamed}, Near};\n    use crate::a::make;\n    pub fn user(r: Renamed) -> Near {\n        a::make();\n        make();\n        libc::abort();\n        r.go();\n        missing_macro!();\n        Near\n    }\n}\n",
            ),
            (
                "src/a.rs",
                "pub struct Thing;\nimpl Thing {\n    pub fn go(&self) { self.other(); }\n    fn other(&self) {}\n}\npub fn make() {}\nmod hidden { pub fn secret() {} }\n",
            ),
            ("src/b/mod.rs", "pub mod deep;\n"),
            (
                "src/b/deep.rs",
                "pub struct Far;\nuse super::super::a::Thing;\nfn f() { Thing.go(); Thing::go(&Thing); }\n",
            ),
            (
                "tests/it.rs",
                "use my_app::{Near, make};\n#[test]\nfn t() { make(); let _ = Near; }\n",
            ),
        ];
        assert_eq!(
            targets(&files, "src/lib.rs", "inline::user"),
            [
                "Renamed = src/a.rs#Thing",
                "Near = src/b/deep.rs#Far",
                "a::make = src/a.rs#make",
                "make = src/a.rs#make",
                "libc::abort = crate:libc",
                // The parameter's type, through the renamed import, says which `go` it calls.
                "go = src/a.rs#Thing::go",
                "missing_macro = ?",
                "Near = src/b/deep.rs#Far",
            ]
        );
        assert_eq!(
            targets(&files, "src/a.rs", "Thing::go"),
            ["self::other = src/a.rs#Thing::other"]
        );
        assert_eq!(
            targets(&files, "src/b/deep.rs", "f"),
            [
                "go = ?",
                "Thing = src/a.rs#Thing",
                "Thing::go = src/a.rs#Thing::go"
            ]
        );
        assert_eq!(
            targets(&files, "tests/it.rs", "t"),
            ["make = src/a.rs#make", "Near = src/b/deep.rs#Far"]
        );
    }
}

/// The namespaces an item of a kind is a name of, where it puts its name and its members, and what a path through it reaches.
#[derive(Clone, Copy)]
struct Scoped {
    /// The namespaces its name is in.
    names: Names,
    /// Whether a path whose last segments are not found on it means it: a
    /// type's, not a module's or a function's.
    ends_path: bool,
    /// Whether its members are tied to the type it is for, so its own name
    /// goes in no scope: an impl's.
    ties_type: bool,
    /// Where its members go.
    adds: Adds,
    /// What a path step through it reaches.
    step: PathStep,
    /// Whether a glob through it brings in its members: an enum's variants.
    glob_members: bool,
}

/// Where an item's members go.
#[derive(Clone, Copy)]
enum Adds {
    /// A use item's names, into its scope.
    Use,
    /// An impl's, a trait's or an enum's, owned by it.
    Owned,
    /// An extern block's or another statement's, into its own scope.
    Through,
    /// A module's, into the module scope it opens.
    Module,
    /// Any other's, into a block scope where it has any.
    Block,
}

/// What a path step through an item reaches.
#[derive(Clone, Copy)]
enum PathStep {
    /// What its aliased type reaches: a type alias's.
    Aliased,
    /// Names in the module scope it opens: a module's.
    Scope,
    /// Its members of the step's name that it owns.
    Members,
}

/// One row per kind of item, each column a field of [`Scoped`].
macro_rules! scoped {
    ($($kind:ident: $names:ident, $ends:literal, $ties:literal, $adds:ident, $step:ident, $glob:literal;)*) => {$(
        impl Has<Scoped> for item_kind::$kind {
            const FACTS: Scoped = Scoped {
                names: Names::$names,
                ends_path: $ends,
                ties_type: $ties,
                adds: Adds::$adds,
                step: PathStep::$step,
                glob_members: $glob,
            };
        }
    )*};
}

scoped! {
    Function: Value, false, false, Block, Members, false;
    Method: Value, false, false, Block, Members, false;
    Test: Value, false, false, Block, Members, false;
    Struct: Both, true, false, Block, Members, false;
    Union: Type, true, false, Block, Members, false;
    Enum: Type, true, false, Owned, Members, true;
    Variant: Both, true, false, Block, Members, false;
    Trait: Type, true, false, Owned, Members, false;
    Impl: None, true, true, Owned, Members, false;
    TypeAlias: Type, true, false, Block, Aliased, false;
    Const: Value, true, false, Block, Members, false;
    Static: Value, true, false, Block, Members, false;
    Module: Type, false, false, Module, Scope, false;
    Macro: Macro, true, false, Block, Members, false;
    MacroCall: Both, true, false, Block, Members, false;
    ExternBlock: None, true, false, Through, Members, false;
    Use: None, true, false, Use, Members, false;
    Other: None, true, false, Through, Members, false;
}
