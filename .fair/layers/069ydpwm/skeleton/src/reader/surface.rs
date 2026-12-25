//! What a code root's packages give and what their items' types name, read
//! by the one scoping a code root's index uses: each package's exports from
//! its root after its re-exports and its `#[macro_export]` macros, what each
//! type path of each item's shape names, each package's workspace and
//! dependencies, and the root's index.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{CrateName, RepoDir, RepoPath};

use super::{
    CodeIdent, CodeIndex, CodePath, CodeType, ItemKey, ItemKind, ItemShape, Outside, TypePath,
};

/// What a code root's packages give, what their items' types name, and the
/// root's index, all read over one scoping of its files. It owns what it
/// holds and borrows no file.
pub struct CodeSurface {
    packages: Box<[Package]>,
    /// The members of each workspace a package of the root stands in.
    workspaces: BTreeMap<RepoDir, Box<[RepoDir]>>,
    /// What each path of an item's shape names, by the item and the path's
    /// words, which one scope reads one way.
    named: Resolved,
    /// The resolved Self of inherent functions used as factories or receiver methods.
    owners: BTreeMap<ItemKey, Owner>,
    index: CodeIndex,
}

pub(crate) enum Owner {
    Factory(ItemKey),
    Receiver { of: ItemKey, getter: bool },
    Unavailable,
}

/// What each path of an item's shape names, by the item and the path's
/// words.
pub(crate) type Resolved = BTreeMap<(ItemKey, Box<[Box<str>]>), Named>;

/// A package of a code root: its crate's name, its folder, what its
/// manifest states, and what its root gives.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Package {
    /// Its crate's name.
    pub name: CrateName,
    /// Its folder.
    pub dir: RepoDir,
    /// Whether its library is a procedural macro, whose exports are macros.
    pub proc_macro: bool,
    /// The folder of the workspace whose members hold it.
    pub workspace: Option<RepoDir>,
    /// The crates it takes from a path, each by its name as code names it
    /// with its folder, in the order of their names.
    pub by_path: Box<[(CrateName, RepoDir)]>,
    /// The crates it takes from no path, in the order of their names.
    pub elsewhere: Box<[CrateName]>,
    /// What its root gives, in the order of their paths.
    pub exports: Box<[Export]>,
    /// Each `#[macro_export]` macro of its crate, at the root wherever it
    /// stands, in the order of their names.
    pub macros: Box<[Export]>,
    /// The files its crate loads through the `mod` tree of its library root (`src/lib.rs`), or of its main binary root (`src/main.rs`) when the package has no library, its root first, leaving out modules built only for tests, and the build script, examples, tests and other targets.
    pub modules: Box<[RepoPath]>,
}

/// What a package's manifest states that its surface gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageFacts {
    /// Whether its library is a procedural macro.
    pub(crate) proc_macro: bool,
    /// The folder of the workspace whose members hold it.
    pub(crate) workspace: Option<RepoDir>,
    /// The crates it takes from a path, each with its folder.
    pub(crate) by_path: Vec<(CrateName, RepoDir)>,
    /// The crates it takes from no path.
    pub(crate) others: Vec<CrateName>,
}

/// One name a crate's root gives: its path from the root and what it names.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Export {
    /// Its path from the crate's root.
    pub path: CodePath,
    /// What it names.
    pub named: Named,
}

/// What a path names: an item of the code root, an item outside it, or what
/// the reader cannot tell.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, fair_base::Variants)]
pub enum Named {
    /// An item of the code root.
    #[variants(project)]
    Item(ItemKey),
    /// An item of a crate outside the root that the package's manifest
    /// declares, or of Rust's own library.
    External(ExternalName),
    /// The reader cannot tell: a name a macro writes, a path into a crate
    /// the manifest does not declare, or a name of two items.
    Unread,
}

/// An item of a crate outside the root: the crate and the path after it, as the code reaches it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub struct ExternalName {
    /// The crate.
    pub krate: CrateName,
    /// The path after the crate.
    pub path: CodePath,
}

impl ExternalName {
    pub(crate) fn new(krate: CrateName, path: &[String]) -> ExternalName {
        todo!()
    }
}

impl Named {
    /// Whether the reader cannot tell what it names.
    fn is_unread(&self) -> bool {
        todo!()
    }
}

/// What a path names where the surface has no answer for it.
static UNREAD: Named = Named::Unread;

impl CodeSurface {
    pub(crate) fn new(
        packages: Vec<Package>,
        workspaces: BTreeMap<RepoDir, Vec<RepoDir>>,
        named: Resolved,
        owners: BTreeMap<ItemKey, Owner>,
        index: CodeIndex,
    ) -> CodeSurface {
        todo!()
    }

    /// The files of every package's modules: see [`Package::modules`].
    pub fn modules(&self) -> impl Iterator<Item = &RepoPath> {
        todo!()
    }

    /// The package whose folder is `dir`.
    #[must_use]
    pub fn package(&self, dir: &RepoDir) -> Option<&Package> {
        todo!()
    }

    /// The package that holds the file `path`: the nearest whose folder
    /// holds it.
    #[must_use]
    pub fn package_of(&self, path: &RepoPath) -> Option<&Package> {
        todo!()
    }

    /// The folders of the members of the workspace in `dir`, where a
    /// package of the root stands in it.
    #[must_use]
    pub fn members(&self, dir: &RepoDir) -> Option<&[RepoDir]> {
        todo!()
    }

    /// What the path `path` of the shape of the item `item` names.
    #[must_use]
    pub fn named(&self, item: &ItemKey, path: &TypePath) -> &Named {
        todo!()
    }

    /// The resolved name in Rust's own library, unless a dependency of the
    /// item's package binds the same crate name, including a Cargo rename.
    #[must_use]
    pub fn rust_library<'n>(&self, item: &ItemKey, named: &'n Named) -> Option<&'n ExternalName> {
        todo!()
    }

    /// The item of the code root that `path` of the shape of `item` names, if any.
    #[must_use]
    pub fn item_of(&self, item: &ItemKey, path: &TypePath) -> Option<&ItemKey> {
        todo!()
    }

    /// The item of the code root that the whole type `ty` of the shape of `item` names, if any.
    #[must_use]
    pub fn item_of_type(&self, item: &ItemKey, ty: &CodeType) -> Option<&ItemKey> {
        todo!()
    }

    /// The owner of an inherent function callable without a receiver or special syntax.
    #[must_use]
    pub fn constructor_of(&self, method: &ItemKey) -> Option<&ItemKey> {
        todo!()
    }

    /// The owner of an inherent method callable with just an ordinary shared borrow.
    #[must_use]
    pub fn shared_getter_of(&self, method: &ItemKey) -> Option<&ItemKey> {
        todo!()
    }

    /// The unconditional declaration carried directly by a struct, union or enum, or
    /// through the resolved receiver of an unambiguous inherent method.
    #[must_use]
    pub fn carried_type<'a>(&'a self, item: &'a ItemKey) -> Option<&'a ItemKey> {
        todo!()
    }

    /// The root's index of the references between its items.
    #[must_use]
    pub fn index(&self) -> &CodeIndex {
        todo!()
    }

    /// It with `outside` joined to its index, filling in each type path of an item's shape
    /// that tree-sitter left absent or `Named::Unread` with what the rustc reading resolved.
    #[must_use]
    pub fn joined(self, outside: Outside<'_>) -> CodeSurface {
        todo!()
    }
}

/// Whether `krate` is a crate of Rust's own library to a package that takes the crates `by_path`
/// and `elsewhere`, where no dependency binds its name, a Cargo rename included.
pub(crate) fn in_rust_library(
    krate: &CrateName,
    by_path: &[(CrateName, RepoDir)],
    elsewhere: &[CrateName],
) -> bool {
    todo!()
}

impl Package {
    pub(crate) fn new(
        name: CrateName,
        dir: RepoDir,
        facts: PackageFacts,
        (exports, macros): (Vec<Export>, Vec<Export>),
        modules: Vec<RepoPath>,
    ) -> Package {
        todo!()
    }
}

impl Export {
    pub(crate) fn new(path: &[String], named: Named) -> Export {
        todo!()
    }
}
