//! What a lift reads: one file, one module, one crate or one workspace.
//! The code root's surface says which packages each names.

use std::fmt;
use std::str::FromStr;

use fair_base::{RepoDir, RepoPath, Unparsed};
use fair_code::{CodeFiles, CodePath, CodeSurface, InPackage, Package};
use fair_lang::MadeLine;

use crate::{LiftError, Unlifted};

/// How far into a crate a lift reaches: its surface alone, or every item inside it as well. A node's reach says whether its folder exports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LiftReach {
    /// What the crate's root gives, and every type those nodes name: nodes marked `pub`.
    Surface,
    /// Every item of the scope's crates, whatever its visibility: those not on the surface as nodes of the crate's folder not marked `pub`.
    Inside,
}

impl LiftReach {
    /// `made` as a node of this reach writes it: marked `pub` on the surface, as it is inside.
    pub(crate) fn mark(self, made: MadeLine) -> MadeLine {
        match self {
            LiftReach::Surface => made.exported(),
            LiftReach::Inside => made,
        }
    }

    /// Whether a node of this reach takes its module's name before its raw Rust name, so an inside `store::Sym` is `store_sym` beside a surface `sym`.
    pub(crate) fn names_by_module_first(self) -> bool {
        self == LiftReach::Inside
    }

    /// Whether a node of this reach writes its type's private fields: inside, where every name its line uses is its own folder's.
    pub(crate) fn shows_private(self) -> bool {
        self == LiftReach::Inside
    }
}

/// A validated non-empty Rust module path from a crate's root, as `reader::index`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModulePath(CodePath);

impl FromStr for ModulePath {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<ModulePath, Unparsed> {
        let path: CodePath = text
            .parse()
            .map_err(|_| Unparsed::new("module path", text))?;
        Ok(ModulePath(path))
    }
}

impl fmt::Display for ModulePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// What a lift reads. A larger scope is the same lift over more items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftScope(Scope);

/// What a lift reads, sealed behind validating constructors.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    /// One Rust file, of the package nearest above it.
    File(RepoPath),
    /// One module of a package, and the modules under it.
    Module {
        /// The package's folder.
        package: RepoDir,
        /// The module's path from the crate's root, as `reader::index`.
        module: CodePath,
    },
    /// The package in a folder.
    Crate(RepoDir),
    /// The members of the workspace in a folder.
    Workspace(RepoDir),
}

impl LiftScope {
    /// One Rust file, of the package nearest above it.
    #[must_use]
    pub fn file(file: RepoPath) -> LiftScope {
        LiftScope(Scope::File(file))
    }

    /// The module `module` of the package in `package`, and the modules under it.
    #[must_use]
    pub fn module(package: RepoDir, module: ModulePath) -> LiftScope {
        LiftScope(Scope::Module {
            package,
            module: module.0,
        })
    }

    /// The package in `package`.
    #[must_use]
    pub fn krate(package: RepoDir) -> LiftScope {
        LiftScope(Scope::Crate(package))
    }

    /// The members of the workspace in `dir`.
    #[must_use]
    pub fn workspace(dir: RepoDir) -> LiftScope {
        LiftScope(Scope::Workspace(dir))
    }

    /// The package and workspace folders whose code root it reads.
    ///
    /// # Errors
    /// A file scope's file does not read, or is no Rust file of a package.
    pub(crate) fn folders(&self, code: &CodeFiles) -> Result<Vec<RepoDir>, LiftError> {
        match &self.0 {
            Scope::File(file) => {
                let package = code.package_of(file)?;
                Ok(vec![
                    package.ok_or_else(|| Unlifted::NoSource(file.clone()))?,
                ])
            }
            Scope::Module { package, .. } | Scope::Crate(package) => Ok(vec![package.clone()]),
            Scope::Workspace(dir) => Ok(vec![dir.clone()]),
        }
    }

    /// The packages it lifts from, as `surface` reads them.
    ///
    /// # Errors
    /// Its folder holds no package or workspace the surface reads, or no file the package's crate loads is its file or module.
    pub(crate) fn packages(&self, surface: &CodeSurface) -> Result<Vec<RepoDir>, LiftError> {
        match &self.0 {
            Scope::File(file) => {
                let package = surface.package_of(file);
                let package = package.ok_or_else(|| Unlifted::NoSource(file.clone()))?;
                if !package.modules.contains(file) {
                    return Err(Unlifted::Unloaded(file.clone()).into());
                }
                Ok(vec![package.dir.clone()])
            }
            Scope::Module { package, module } => {
                let read = surface.package(package);
                let read = read.ok_or_else(|| Unlifted::NoPackage(package.clone()))?;
                if !(read.modules.iter()).any(|file| self.holds(package, file)) {
                    return Err(Unlifted::NoModule(package.clone(), module.clone()).into());
                }
                Ok(vec![package.clone()])
            }
            Scope::Crate(package) => (surface.package(package))
                .map(|_| vec![package.clone()])
                .ok_or_else(|| Unlifted::NoPackage(package.clone()).into()),
            Scope::Workspace(dir) => {
                let alone = |own: &Package| own.workspace.is_none();
                match (surface.members(dir), surface.package(dir)) {
                    (Some(members), _) => Ok((members.iter())
                        .filter(|member| surface.package(member).is_some())
                        .cloned()
                        .collect()),
                    // A package no workspace holds is its own, as Cargo reads it.
                    (None, Some(package)) if alone(package) => Ok(vec![dir.clone()]),
                    (None, _) => Err(Unlifted::NoWorkspace(dir.clone()).into()),
                }
            }
        }
    }

    /// Whether it lifts the items of the file `file` of the package
    /// `package`.
    pub(crate) fn holds(&self, package: &RepoDir, file: &RepoPath) -> bool {
        match &self.0 {
            Scope::File(only) => only == file,
            Scope::Module {
                package: own,
                module,
            } => own == package && module_of(package, file).starts_with(module),
            Scope::Crate(_) | Scope::Workspace(_) => true,
        }
    }
}

/// The module path of the source file `file` of the package `package`, as
/// its path under `src/` names it.
pub(crate) fn module_of(package: &RepoDir, file: &RepoPath) -> CodePath {
    InPackage::within(package, file).map_or_default(|under| under.rust_module())
}
