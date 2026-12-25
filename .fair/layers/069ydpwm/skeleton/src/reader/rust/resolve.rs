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
    todo!()
}

/// The index of the Rust files among `root`, each read into `code`, with
/// each reference resolved among them and nowhere else. A path of another
/// language is not read.
pub(crate) fn index(code: &CodeFiles, root: &[RepoPath]) -> Result<CodeIndex, Unreadable> {
    todo!()
}

/// The Rust files among `root`, each read into `code`.
fn sources<'c>(code: &'c CodeFiles, root: &[RepoPath]) -> Result<Vec<&'c ReadFile>, Unreadable> {
    todo!()
}

/// The index of `files` of `code` over `graph`, their scoping.
fn indexed(code: &CodeFiles, graph: &mut Graph<'_>, files: &[&ReadFile]) -> CodeIndex {
    todo!()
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
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
    }

    fn scope(&mut self, parent: Option<usize>, module: bool, owner: Option<usize>) -> usize {
        todo!()
    }

    /// Adds a crate's root file, once however many crates hold a file, so
    /// `crate` in a shared file means the first of them.
    fn add_file(
        &mut self,
        read: &BTreeMap<&'a RepoPath, &'a CodeItems>,
        places: &Places<'a>,
        path: &'a RepoPath,
    ) -> usize {
        todo!()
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
        todo!()
    }

    fn add_items(
        &mut self,
        items: &[&'a CodeItem],
        at: &Adding<'a>,
        pending: &mut Vec<(usize, RepoDir)>,
    ) {
        todo!()
    }

    /// The names a use item or crate rename brings into `scope`.
    fn add_use(&mut self, item: &'a CodeItem, scope: usize) {
        todo!()
    }

    /// Ties each impl's members to the types it is for.
    fn link_impls(&mut self) {
        todo!()
    }

    fn module_of(&self, mut scope: usize) -> usize {
        todo!()
    }

    fn super_of(&self, scope: usize) -> Option<usize> {
        todo!()
    }

    fn is_within(&self, mut scope: usize, ancestor: usize) -> bool {
        todo!()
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
        todo!()
    }

    /// What a path's first word means from a scope: its own names, then the
    /// enclosing bodies', the crates, and the prelude.
    fn lexical<'p>(&self, scope: usize, name: &'p str, ns: Ns, seen: &mut Seen<'p>) -> Vec<Hit>
    where
        'a: 'p,
    {
        todo!()
    }

    fn crate_hits(&self, scope: usize, name: &str) -> Vec<Hit> {
        todo!()
    }

    /// The macros of `name` the crate whose root scope is `root` defines,
    /// wherever they stand in it, which a macro's name in `ns` falls back to
    /// once its scopes hold none.
    fn macro_fallback(&self, root: usize, name: &str, ns: Ns) -> Vec<Hit> {
        todo!()
    }

    fn self_hits(&self, ctx: Option<usize>) -> Vec<Hit> {
        todo!()
    }

    fn assoc_of(&self, def: usize, name: &str) -> Vec<usize> {
        todo!()
    }

    /// What one more segment means under a hit.
    fn step<'p>(&self, hit: &Hit, segment: &'p str, ns: Ns, seen: &mut Seen<'p>) -> Vec<Hit>
    where
        'a: 'p,
    {
        todo!()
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
        todo!()
    }

    /// The key of the item `def`, where it has a symbol.
    fn key(&self, def: usize) -> Option<ItemKey> {
        todo!()
    }

    /// What a path whose hits are `hits` names, from a package that
    /// declares the crates `declared`: the one item it means, an external
    /// item of a declared crate, or unread.
    fn named(&self, hits: Vec<Hit>, declared: Option<&BTreeSet<CrateName>>) -> Named {
        todo!()
    }

    /// What the crate root `root` gives: each public item, each name a
    /// public `use` brings in and each a public glob opens, through public
    /// modules, at each path that reaches it; a package that declares the
    /// crates `declared`.
    fn exports(&self, root: usize, declared: &BTreeSet<CrateName>) -> Vec<Export> {
        todo!()
    }

    /// The macros the crate root `root` gives: each `#[macro_export]` macro
    /// of its crate, at the root wherever it stands, in the order of their
    /// names; a package that declares the crates `declared`.
    fn macro_exports(&self, root: usize, declared: &BTreeSet<CrateName>) -> Vec<Export> {
        todo!()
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
        todo!()
    }

    fn export_names(
        &self,
        scope: usize,
        prefix: &mut Vec<String>,
        declared: &BTreeSet<CrateName>,
        seen: &mut BTreeSet<usize>,
        out: &mut Vec<Export>,
    ) {
        todo!()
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
        todo!()
    }

    /// The root's items, with each def's id among them.
    fn items(&mut self) -> RootItems {
        todo!()
    }

    /// A reference's target from its path's hits.
    fn target(&self, hits: Vec<Hit>) -> RefTarget {
        todo!()
    }

    fn resolve(&self, def: &Def<'a>, r: &'a CodeRef) -> RefTarget {
        todo!()
    }

    /// What a call on a value means: the method of its name on `self`'s type, or on the type its
    /// receiver writes, but where that is a trait impl's member, which the trait's method names too.
    fn method(&self, def: &Def<'a>, path: &'a [String], receiver: &'a Receiver) -> RefTarget {
        todo!()
    }

    /// The types the code writes of the value `receiver` reads in `def`.
    fn values(&self, def: &Def<'a>, receiver: &'a Receiver) -> Vec<Written<'a>> {
        todo!()
    }

    /// What `?` gives of the value `on` reads in `def`.
    fn tried(&self, def: &Def<'a>, on: &'a Receiver) -> Vec<Written<'a>> {
        todo!()
    }

    /// What a call of the function `hit` gives, where its signature writes its result.
    fn gives(&self, hit: &Hit) -> Option<Written<'a>> {
        todo!()
    }

    /// What the method `method` gives, called on a value of `value`: what the method of its
    /// type writes as its result, or what `.unwrap()` and `.expect()` give of Rust's own `Option`
    /// or `Result`.
    fn returned(&self, value: Written<'a>, method: &str) -> Vec<Written<'a>> {
        todo!()
    }

    /// The type a field of a value of `value` writes: a tuple's element, or the field of the
    /// struct its type names.
    fn field(&self, value: Written<'a>, field: &Field) -> Vec<Written<'a>> {
        todo!()
    }

    /// The type the field `field` of the struct or variant `d` writes.
    fn field_of(&self, d: usize, field: &Field) -> Option<Written<'a>> {
        todo!()
    }

    /// What `?`, `.unwrap()` and `.expect()` give of a value of `value`, where its type is Rust's
    /// own `Option` or `Result`: the type it holds.
    fn held(&self, value: Written<'a>) -> Option<Written<'a>> {
        todo!()
    }

    /// What a `for` takes of a value of `value`: a slice's or an array's element, the first
    /// argument of Rust's own collections, or the `Item` of Rust's own iterator traits that an
    /// `impl` type is bound by.
    fn iterated(&self, value: Written<'a>) -> Vec<Written<'a>> {
        todo!()
    }

    /// The types of the root a type the code writes names, through its references.
    fn types(&self, value: Written<'a>) -> Vec<Hit> {
        todo!()
    }

    /// The path a type the code writes is, through its references, a parameter of the alias it
    /// was read through and the root's own type aliases, as it is written there, with what the
    /// path names.
    fn typed(&self, value: Written<'a>) -> Option<(Written<'a>, &'a TypePath, Vec<Hit>)> {
        todo!()
    }

    /// What the type path `path`, written where `value` is, names.
    fn named_by(&self, path: &TypePath, value: Written<'a>) -> Vec<Hit> {
        todo!()
    }

    /// Whether one of `hits`, read in `scope`, is the item of Rust's own library at one of
    /// `paths`.
    fn own_item(&self, scope: usize, hits: &[Hit], paths: &[&[&str]]) -> bool {
        todo!()
    }

    /// Whether the crate `krate` outside the root is Rust's own library to the code in `scope`.
    fn rust_library(&self, scope: usize, krate: &CrateName) -> bool {
        todo!()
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
        todo!()
    }

    /// The type `ty`, written where this one is.
    fn with(self, ty: &'a CodeType) -> Written<'a> {
        todo!()
    }

    /// This type, or the argument written for it where it is a parameter of its alias.
    fn bound(self) -> Written<'a> {
        todo!()
    }
}

/// The directory that holds the out-of-line child modules of the module in
/// `file`, at `place` in its package: beside it for a crate root and a
/// `mod` file, else the directory named for it.
fn module_dir(file: &RepoPath, place: Option<PackagePlace>) -> RepoDir {
    todo!()
}

/// Candidate ancestor files that can declare the out-of-line `mod` loading
/// the Rust file at `in_package` under `package`, each paired with the
/// symbol of that `mod` declaration inside the ancestor file, nearest first.
pub(crate) fn module_ancestors(
    package: &RepoDir,
    in_package: &InPackage,
) -> Vec<(RepoPath, Symbol)> {
    todo!()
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
        todo!()
    }

    /// The name the nearest level's `mod` line declares the file by.
    pub(crate) fn name(&self) -> &str {
        todo!()
    }

    /// The files, relative to the package, that load the module path's first
    /// `j` steps, in the order that picks one: the crate roots for none.
    fn files_above(&self, j: usize) -> Vec<String> {
        todo!()
    }

    /// The files, relative to the package, whose `mod` line declares the file
    /// directly, nearest first.
    pub(crate) fn declaring(&self) -> Vec<String> {
        todo!()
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
        todo!()
    }

    #[test]
    fn index_resolves_through_uses_modules_and_re_exports() {
        todo!()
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
