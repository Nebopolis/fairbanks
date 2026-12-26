use std::collections::{BTreeMap, BTreeSet};

use fair_base::{CrateName, RepoDir, RepoPath};

use super::{
    CodeIdent, CodeIndex, CodePath, CodeType, ItemKey, ItemKind, ItemShape, Outside, TypePath,
};

/// What the packages of a code root give, and what their items' types name.
///
/// Built by [`CodeLanguage::surface`](crate::CodeLanguage::surface).
pub struct CodeSurface {
    packages: Box<[Package]>,
    workspaces: BTreeMap<RepoDir, Box<[RepoDir]>>,
    named: Resolved,
    owners: BTreeMap<ItemKey, Owner>,
    index: CodeIndex,
}

pub(crate) enum Owner {
    Factory(ItemKey),
    Receiver { of: ItemKey, getter: bool },
    Unavailable,
}

pub(crate) type Resolved = BTreeMap<(ItemKey, Box<[Box<str>]>), Named>;

/// A package of a code root.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Package {
    /// The crate name its manifest gives.
    pub name: CrateName,
    /// The package's folder.
    pub dir: RepoDir,
    /// Whether it builds a procedural macro library.
    pub proc_macro: bool,
    /// The folder of the workspace it belongs to.
    pub workspace: Option<RepoDir>,
    /// The dependencies it takes from a path, each by the name code uses, with its folder.
    pub by_path: Box<[(CrateName, RepoDir)]>,
    /// Its other dependencies.
    pub elsewhere: Box<[CrateName]>,
    /// What its library makes public, sorted by path.
    ///
    /// An item that several paths reach appears once under each.
    pub exports: Box<[Export]>,
    /// Its library's `#[macro_export]` macros, in name order.
    pub macros: Box<[Export]>,
    /// The source files of its modules, without those that test modules load.
    pub modules: Box<[RepoPath]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageFacts {
    pub(crate) proc_macro: bool,
    pub(crate) workspace: Option<RepoDir>,
    pub(crate) by_path: Vec<(CrateName, RepoDir)>,
    pub(crate) others: Vec<CrateName>,
}

/// One name that a package's library gives.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Export {
    /// The path from the crate root.
    pub path: CodePath,
    /// What the path names.
    pub named: Named,
}

/// What a path names.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, fair_base::Variants)]
pub enum Named {
    /// An item of the code root.
    #[variants(project)]
    Item(ItemKey),
    /// An item of a crate outside the code root.
    External(ExternalName),
    /// Nothing that could be settled, such as an unresolved or ambiguous path.
    Unread,
}

/// An item of a crate outside the code root.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub struct ExternalName {
    /// The crate.
    pub krate: CrateName,
    /// The item's path within the crate.
    pub path: CodePath,
}

impl ExternalName {
    pub(crate) fn new(krate: CrateName, path: &[String]) -> ExternalName {
        ExternalName {
            krate,
            path: CodePath::new(path.iter().map(|s| CodeIdent::new(s))),
        }
    }
}

impl Named {
    fn is_unread(&self) -> bool {
        matches!(self, Named::Unread)
    }
}

static UNREAD: Named = Named::Unread;

impl CodeSurface {
    pub(crate) fn new(
        packages: Vec<Package>,
        workspaces: BTreeMap<RepoDir, Vec<RepoDir>>,
        named: Resolved,
        owners: BTreeMap<ItemKey, Owner>,
        index: CodeIndex,
    ) -> CodeSurface {
        CodeSurface {
            packages: packages.into(),
            workspaces: (workspaces.into_iter())
                .map(|(dir, members)| (dir, members.into()))
                .collect(),
            named,
            owners,
            index,
        }
    }

    /// The [`modules`](Package::modules) of every package.
    pub fn modules(&self) -> impl Iterator<Item = &RepoPath> {
        (self.packages.iter()).flat_map(|package| package.modules.iter())
    }

    /// The package whose folder is `dir`.
    #[must_use]
    pub fn package(&self, dir: &RepoDir) -> Option<&Package> {
        self.packages.iter().find(|package| package.dir == *dir)
    }

    /// The innermost package whose folder holds `path`.
    #[must_use]
    pub fn package_of(&self, path: &RepoPath) -> Option<&Package> {
        (self.packages.iter())
            .filter(|package| package.dir.holds(path).is_some())
            .max_by_key(|package| package.dir.depth())
    }

    /// The member folders of the workspace in `dir`.
    ///
    /// Returns `None` if no package read here belongs to such a workspace.
    #[must_use]
    pub fn members(&self, dir: &RepoDir) -> Option<&[RepoDir]> {
        self.workspaces.get(dir).map(|members| &**members)
    }

    /// What `path`, as written in the definition of `item`, names.
    ///
    /// A path that the definition does not write gives [`Named::Unread`].
    #[must_use]
    pub fn named(&self, item: &ItemKey, path: &TypePath) -> &Named {
        (self.named.get(&(item.clone(), path.words()))).unwrap_or(&UNREAD)
    }

    /// Returns `named` if it is an item of one of Rust's own libraries, as seen from the package of
    /// `item`.
    ///
    /// A dependency of that package with the same crate name takes precedence over Rust's library.
    #[must_use]
    pub fn rust_library<'n>(&self, item: &ItemKey, named: &'n Named) -> Option<&'n ExternalName> {
        let Named::External(external) = named else {
            return None;
        };
        let package = self.package_of(item.path())?;
        in_rust_library(&external.krate, &package.by_path, &package.elsewhere).then_some(external)
    }

    /// Like [`named`](Self::named), but only for an item of the code root.
    #[must_use]
    pub fn item_of(&self, item: &ItemKey, path: &TypePath) -> Option<&ItemKey> {
        self.named(item, path).as_item()
    }

    /// Like [`item_of`](Self::item_of), for a type that is written as a path.
    ///
    /// References, slices, tuples and other types give `None`.
    #[must_use]
    pub fn item_of_type(&self, item: &ItemKey, ty: &CodeType) -> Option<&ItemKey> {
        let path = ty.whole_path()?;
        self.item_of(item, path)
    }

    /// The type that `method` can be called on to construct a value, without a receiver.
    ///
    /// This covers only simple inherent functions, which need no type arguments and are neither
    /// `async` nor `unsafe`. A function with a `&'static` parameter does not count. The return type
    /// is not checked.
    #[must_use]
    pub fn constructor_of(&self, method: &ItemKey) -> Option<&ItemKey> {
        match self.owners.get(method)? {
            Owner::Factory(item) => Some(item),
            Owner::Receiver { .. } | Owner::Unavailable => None,
        }
    }

    /// The type that `method` is a getter of.
    ///
    /// A getter here is a simple inherent method that takes `&self` and nothing else.
    #[must_use]
    pub fn shared_getter_of(&self, method: &ItemKey) -> Option<&ItemKey> {
        match self.owners.get(method)? {
            Owner::Receiver { of, getter: true } => Some(of),
            Owner::Receiver { getter: false, .. } | Owner::Factory(_) | Owner::Unavailable => None,
        }
    }

    /// The struct, union or enum that `item` carries.
    ///
    /// A struct, union or enum carries itself. An inherent method with a receiver carries the type
    /// it belongs to, found through any type aliases. Every other item gives `None`, as does any
    /// step through a conditionally compiled item.
    #[must_use]
    pub fn carried_type<'a>(&'a self, item: &'a ItemKey) -> Option<&'a ItemKey> {
        let code = self.index.code();
        let mut key = item;
        let mut seen = BTreeSet::new();
        loop {
            let found = code.unconditional_item(key)?;
            if [ItemKind::STRUCT, ItemKind::UNION, ItemKind::ENUM].contains(&found.kind()) {
                return Some(key);
            }
            // Type aliases can form a cycle.
            if !seen.insert(key) {
                return None;
            }
            // Only the starting item steps from a method to its type. Later steps follow aliases.
            key = if key == item {
                let Owner::Receiver { of, .. } = self.owners.get(key)? else {
                    return None;
                };
                of
            } else {
                let ItemShape::Alias { to, .. } = found.shape()? else {
                    return None;
                };
                self.item_of_type(key, to)?
            };
        }
    }

    /// The index of the code root's source files.
    #[must_use]
    pub fn index(&self) -> &CodeIndex {
        &self.index
    }

    /// Adds what an outside reading found to the index and to the names.
    ///
    /// The outside reading only fills in names that are missing or [`Named::Unread`].
    #[must_use]
    pub fn joined(self, outside: Outside<'_>) -> CodeSurface {
        let (index, resolved) = self.index.join(outside);
        let mut named = self.named;
        for (entry, to) in resolved {
            if named.get(&entry).is_none_or(Named::is_unread) {
                named.insert(entry, to);
            }
        }
        CodeSurface {
            named,
            index,
            ..self
        }
    }
}

pub(crate) fn in_rust_library(
    krate: &CrateName,
    by_path: &[(CrateName, RepoDir)],
    elsewhere: &[CrateName],
) -> bool {
    krate.own() && !elsewhere.contains(krate) && !by_path.iter().any(|(name, _)| name == krate)
}

impl Package {
    pub(crate) fn new(
        name: CrateName,
        dir: RepoDir,
        facts: PackageFacts,
        (exports, macros): (Vec<Export>, Vec<Export>),
        modules: Vec<RepoPath>,
    ) -> Package {
        Package {
            name,
            dir,
            proc_macro: facts.proc_macro,
            workspace: facts.workspace,
            by_path: facts.by_path.into(),
            elsewhere: facts.others.into(),
            exports: exports.into(),
            macros: macros.into(),
            modules: modules.into(),
        }
    }
}

impl Export {
    pub(crate) fn new(path: &[String], named: Named) -> Export {
        Export {
            path: CodePath::new(path.iter().map(|s| CodeIdent::new(s))),
            named,
        }
    }
}
