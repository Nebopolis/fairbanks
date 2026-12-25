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
        todo!()
    }

    /// Whether a node of this reach takes its module's name before its raw Rust name, so an inside `store::Sym` is `store_sym` beside a surface `sym`.
    pub(crate) fn names_by_module_first(self) -> bool {
        todo!()
    }

    /// Whether a node of this reach writes its type's private fields: inside, where every name its line uses is its own folder's.
    pub(crate) fn shows_private(self) -> bool {
        todo!()
    }
}

/// A validated non-empty Rust module path from a crate's root, as `reader::index`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModulePath(CodePath);

impl FromStr for ModulePath {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<ModulePath, Unparsed> {
        todo!()
    }
}

impl fmt::Display for ModulePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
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
        todo!()
    }

    /// The module `module` of the package in `package`, and the modules under it.
    #[must_use]
    pub fn module(package: RepoDir, module: ModulePath) -> LiftScope {
        todo!()
    }

    /// The package in `package`.
    #[must_use]
    pub fn krate(package: RepoDir) -> LiftScope {
        todo!()
    }

    /// The members of the workspace in `dir`.
    #[must_use]
    pub fn workspace(dir: RepoDir) -> LiftScope {
        todo!()
    }

    /// The package and workspace folders whose code root it reads.
    ///
    /// # Errors
    /// A file scope's file does not read, or is no Rust file of a package.
    pub(crate) fn folders(&self, code: &CodeFiles) -> Result<Vec<RepoDir>, LiftError> {
        todo!()
    }

    /// The packages it lifts from, as `surface` reads them.
    ///
    /// # Errors
    /// Its folder holds no package or workspace the surface reads, or no file the package's crate loads is its file or module.
    pub(crate) fn packages(&self, surface: &CodeSurface) -> Result<Vec<RepoDir>, LiftError> {
        todo!()
    }

    /// Whether it lifts the items of the file `file` of the package
    /// `package`.
    pub(crate) fn holds(&self, package: &RepoDir, file: &RepoPath) -> bool {
        todo!()
    }
}

/// The module path of the source file `file` of the package `package`, as
/// its path under `src/` names it.
pub(crate) fn module_of(package: &RepoDir, file: &RepoPath) -> CodePath {
    todo!()
}
