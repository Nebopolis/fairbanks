//! A Cargo manifest read through cargo's schema as the `cargo_toml` crate
//! types it, the package a file stands in, and where it stands there. These
//! are the one reading of each for every crate.

use std::collections::{BTreeMap, BTreeSet};

use cargo_toml::{DepsSet, OptionalFile};
use fair_base::{CrateName, Files, FilesAs as _, RepoDir, RepoPath, Unreadable};
use fair_form::{Format, Print, Printer, Raw};

use crate::reader::{Blobs, CodeIdent, CodePath, NamedCrate, ReadFiles};
use crate::{CodeError, CodeLanguage};

/// An entry of a manifest that changes how its package builds, sealed.
mod entry;
/// The target of a package a file belongs to, sealed.
mod target;

pub use entry::{BuildEntry, build_entry};
use target::PackageTarget;

/// A Cargo manifest, read by its schema.
#[derive(Clone, Debug)]
pub struct Manifest(cargo_toml::Manifest);

/// A Cargo manifest's text as a document, which its writer edits in place with its format and comments kept: the one writer of a manifest, beside its reader [`Manifest`]. A store writes it as it prints.
#[derive(Clone, Debug)]
pub struct ManifestText(toml_edit::DocumentMut);

/// A manifest read as a document its writer edits.
impl Format for ManifestText {
    type Fault = CodeError;

    fn read(raw: Raw<'_>) -> Result<ManifestText, CodeError> {
        todo!()
    }
}

impl ManifestText {
    /// The manifest of no file, which its writer fills.
    #[must_use]
    pub fn empty() -> ManifestText {
        todo!()
    }

    /// Sets its workspace's members to the folders `members`, each written as its path from `at`, the manifest's own folder.
    pub fn set_members(&mut self, at: &RepoDir, members: &[RepoDir]) {
        todo!()
    }

    /// Builds a standalone Cargo package manifest from scratch: an empty `[workspace]` table,
    /// `[package]` with `name`, `version`, `edition`, and `publish`, and `[dependencies]` holding
    /// local path dependencies (each written relative to `at` with its optional features) followed
    /// by registry dependencies (each with its version and optional features).
    #[must_use]
    pub fn standalone_package(
        (name, version, edition, publish): (&str, &str, &str, bool),
        at: &RepoDir,
        path_deps: &[(CrateName, RepoDir, Vec<String>)],
        registry_deps: &[(&str, &str, &[&str])],
    ) -> ManifestText {
        todo!()
    }

    /// Sets the package's dependencies taken from a path to `deps`, each crate by its name with its folder written as its path from `at`, the manifest's own folder: across every dependency table (`dependencies`, `dev-dependencies`, `build-dependencies`, and target-specific tables), a path dependency not among them goes, one among them keeps its table key (including a renamed `package = "..."`) and other keys, and every other dependency stays as it is.
    pub fn set_path_dependencies(&mut self, at: &RepoDir, deps: &[(CrateName, RepoDir)]) {
        todo!()
    }
}

/// The dependency table names a Cargo manifest holds, at top level and under each target.
const DEP_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Whether `item` is a dependency table entry taken from a path.
fn by_path(item: &toml_edit::Item) -> bool {
    todo!()
}

/// The package name a dependency table entry under `key` names: its `package` field when renamed, else `key`.
fn dep_package(key: &str, item: &toml_edit::Item) -> Option<CrateName> {
    todo!()
}

/// Updates path dependencies in `table` against `deps`, removing those not in `deps`, updating matched ones in place under their existing keys, and recording each matched crate in `placed`.
fn update_dep_table(
    table: &mut dyn toml_edit::TableLike,
    at: &RepoDir,
    deps: &[(CrateName, RepoDir)],
    placed: &mut BTreeSet<CrateName>,
) {
    todo!()
}

/// Its text, with what was edited in place, is what a store writes.
impl Print for ManifestText {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

/// The path of the folder `dir` from the folder `at`, where `at` holds it.
fn dir_under(at: &RepoDir, dir: &RepoDir) -> Option<String> {
    todo!()
}

/// Where a Rust file stands in its package: the target it belongs to, and
/// whether cargo builds it as a crate root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackagePlace {
    target: PackageTarget,
    root: bool,
}

/// A file's path under its package's folder: a frame of its own, apart from
/// a path from the repository's top, which [`PackagePlace::of`] reads.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct InPackage(RepoPath);

/// The packages files stand in, among one revision's files: a file's
/// package is the nearest directory above it that holds its language's
/// manifest. Each directory is asked of once for each language, and each
/// package's manifest is read once.
#[derive(Default)]
pub(crate) struct Packages {
    /// Whether each directory asked of holds each language's manifest.
    holds: BTreeMap<(CodeLanguage, RepoDir), bool>,
    /// The package and library names established by each manifest.
    crates: BTreeMap<(CodeLanguage, RepoDir), NamedCrate>,
    /// Direct Cargo path dependencies of each Rust package directory (`None` when the folder holds
    /// no readable `Cargo.toml`).
    path_deps: BTreeMap<RepoDir, Option<Vec<(CrateName, RepoDir)>>>,
    /// Cached workspace manifest and resolved member folders per workspace directory.
    workspaces: BTreeMap<RepoDir, Option<(Manifest, Vec<RepoDir>)>>,
}

/// A manifest read by its schema.
impl Format for Manifest {
    type Fault = CodeError;

    fn read(raw: Raw<'_>) -> Result<Manifest, CodeError> {
        todo!()
    }
}

impl Manifest {
    /// Reads a manifest's text by its schema.
    fn parse(text: &str) -> Result<Manifest, CodeError> {
        todo!()
    }

    /// The manifest at `path` among `files`, none where there is none or it does not read as one.
    ///
    /// # Errors
    /// The file is there and its bytes do not read.
    pub(crate) fn at(files: &dyn Files, path: &RepoPath) -> Result<Option<Manifest>, Unreadable> {
        todo!()
    }

    /// The package's crate name.
    #[must_use]
    pub fn package_name(&self) -> Option<CrateName> {
        todo!()
    }

    /// The crate name of the package's library: its `[lib]` name or else
    /// the package's.
    #[must_use]
    pub fn crate_name(&self) -> Option<CrateName> {
        todo!()
    }

    /// Whether the manifest declares an explicit `[lib]` target table.
    #[must_use]
    pub fn has_lib_target(&self) -> bool {
        todo!()
    }

    /// Each entry that changes how the package builds or where its crates
    /// come from.
    #[must_use]
    pub fn build_entries(&self) -> BTreeSet<BuildEntry> {
        todo!()
    }

    /// Each dependency the manifest takes from a named registry.
    #[must_use]
    pub fn registry_dependencies(&self) -> BTreeSet<CrateName> {
        todo!()
    }

    /// Each dependency the manifest takes from a local path across all dependency tables.
    #[must_use]
    pub fn path_dependency_names(&self) -> BTreeSet<CrateName> {
        todo!()
    }

    /// Whether the package's lints report `unreachable_pub`: its own table's level, or, where it inherits its lints, that of `workspace`, the manifest of its workspace. A lint no table sets, or one set to `allow`, reports nothing.
    #[must_use]
    pub fn enforces_unreachable_pub(&self, workspace: Option<&Manifest>) -> bool {
        todo!()
    }

    /// The package's Rust edition when explicitly set in `[package]` or `[workspace.package]`.
    #[must_use]
    pub fn edition(&self) -> Option<&'static str> {
        todo!()
    }

    /// Whether the package manifest inherits `[lints]` from its workspace (`workspace = true`).
    #[must_use]
    pub fn inherits_workspace_lints(&self) -> bool {
        todo!()
    }

    /// Lints configured at `forbid` and `deny` levels directly in the package's `[lints]` table.
    #[must_use]
    pub fn package_lints_by_level(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        todo!()
    }

    /// Lints configured at `forbid` and `deny` levels in `[workspace.lints]`.
    #[must_use]
    pub fn workspace_lints_by_level(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        todo!()
    }

    /// The crates the manifest lets the package's library name: each of its
    /// dependencies, as code names it, in any table but the tests' and the
    /// build script's.
    pub(crate) fn dependencies(&self) -> BTreeSet<CrateName> {
        todo!()
    }

    /// Whether it declares a workspace.
    #[must_use]
    pub fn is_workspace(&self) -> bool {
        todo!()
    }

    /// Whether any normal dependency inherits from an enclosing `[workspace.dependencies]` table.
    pub(crate) fn has_inherited_dependencies(&self) -> bool {
        todo!()
    }

    /// The package's dependencies taken from a path, each by its dependency table
    /// key (the crate name as Rust code names it) with its folder, the manifest's
    /// own folder being `at`; a dependency inherited from the workspace reads the
    /// workspace's manifest `workspace` at its folder.
    pub(crate) fn path_dependencies(
        &self,
        at: &RepoDir,
        workspace: Option<(&Manifest, &RepoDir)>,
    ) -> Vec<(CrateName, RepoDir)> {
        todo!()
    }

    /// The folders of its workspace's members, `at` being the manifest's
    /// own folder, less those it excludes: a member written with a glob
    /// matches each folder under `at` that holds a manifest. None for a
    /// manifest that declares no workspace.
    ///
    /// # Errors
    /// The files under `at` do not list.
    pub(crate) fn members(
        &self,
        at: &RepoDir,
        files: &dyn Files,
    ) -> Result<Vec<RepoDir>, Unreadable> {
        todo!()
    }

    /// The tables of dependencies the package's library builds with.
    fn normal(&self) -> impl Iterator<Item = &DepsSet> {
        todo!()
    }

    /// Whether the manifest holds a `[replace]` table.
    #[expect(
        deprecated,
        reason = "cargo deprecates `[replace]`, and a manifest that holds one is refused"
    )]
    fn replaces(&self) -> bool {
        todo!()
    }

    /// The tables of dependencies, the package's and each target's.
    fn tables(&self) -> impl Iterator<Item = &DepsSet> {
        todo!()
    }
}

impl InPackage {
    /// The path under the package at `package` of `path`, from the
    /// repository's top; none where the package's folder does not hold it.
    #[must_use]
    pub fn within(package: &RepoDir, path: &RepoPath) -> Option<InPackage> {
        todo!()
    }

    /// The path of a file in no package, under the repository's top, which
    /// stands for its package and holds every path.
    fn at_top(path: &RepoPath) -> InPackage {
        todo!()
    }

    /// Its steps under the package's folder, in order.
    pub(crate) fn steps(&self) -> impl Iterator<Item = &str> {
        todo!()
    }

    /// Whether this path is a Rust source file with a place in its package.
    #[must_use]
    pub fn is_rust_source(&self) -> bool {
        todo!()
    }

    /// Whether this path is a Rust test or benchmark source file in its package.
    #[must_use]
    pub fn is_rust_test(&self) -> bool {
        todo!()
    }

    /// The two conventional source paths of a Rust child module.
    pub(crate) fn module_files(dir: &RepoDir, name: &str) -> [Option<RepoPath>; 2] {
        todo!()
    }

    /// The other source file a declaration of this module would also load.
    #[must_use]
    pub fn module_alternative(&self) -> Option<RepoPath> {
        todo!()
    }

    /// The file an out-of-line `mod name;` in this file loads, as `name.rs`, under the package at
    /// `package`: beside a crate root or a `mod.rs`, and in the folder of the file's own name
    /// otherwise; none for a file that is no Rust source.
    #[must_use]
    pub fn child_file(&self, package: &RepoDir, name: &str) -> Option<RepoPath> {
        todo!()
    }

    /// The Rust module path of this file under its package, empty for the crate root (`src/lib.rs`, `src/main.rs`).
    #[must_use]
    pub fn rust_module(&self) -> CodePath {
        todo!()
    }

    /// The files that may declare this file by an out-of-line `mod` line, nearest first, with the name the line declares it by: the crate roots (`src/lib.rs`, then `src/main.rs`) for a file directly under `src/`, a bin root's own files for a file under `src/bin/<x>/`; none for a crate root or a test target.
    #[must_use]
    pub fn declared_by(&self, package: &RepoDir) -> Option<(CodeIdent, Vec<RepoPath>)> {
        todo!()
    }
}

impl PackagePlace {
    /// Where the Rust file at `path` stands in its package. None for a file
    /// no target holds.
    #[must_use]
    pub(crate) fn of(path: &InPackage) -> Option<PackagePlace> {
        todo!()
    }

    /// Whether its root names its modules by their path under `src/`: the library's and the main binary's.
    #[must_use]
    pub(crate) fn names_src_modules(self) -> bool {
        todo!()
    }

    /// Whether the file is test code: a test's or a bench's.
    pub(crate) fn is_test(self) -> bool {
        todo!()
    }

    /// Where a crate root stands among a package's, the library first since
    /// other crates name it. None for a module.
    pub(crate) fn rank(self) -> Option<u8> {
        todo!()
    }

    /// Whether cargo builds the file as a crate root, whose out-of-line
    /// modules sit beside it.
    pub(crate) fn root(self) -> bool {
        todo!()
    }
}

impl Packages {
    /// The package of `language` among `files` that holds `path` and the
    /// path under it. With no such package, the top and the path as it is.
    ///
    /// # Errors
    /// A directory's files do not list.
    pub(crate) fn of(
        &mut self,
        files: &dyn Files,
        language: CodeLanguage,
        path: &RepoPath,
    ) -> Result<(RepoDir, InPackage), Unreadable> {
        todo!()
    }

    /// The names the package manifest supplies, read once by blob for
    /// every reading over the shared store when files name their blobs.
    ///
    /// # Errors
    /// The manifest is there and does not read.
    pub(crate) fn named_crate(
        &mut self,
        files: &dyn Files,
        shared: Option<(&dyn Blobs, &ReadFiles)>,
        language: CodeLanguage,
        package: &RepoDir,
    ) -> Result<NamedCrate, Unreadable> {
        todo!()
    }

    /// Direct Cargo path dependencies of the Rust package at `package` among `files` (resolving
    /// workspace-inherited path dependencies when an enclosing `[workspace]` manifest exists), or
    /// `None` when `package` holds no readable `Cargo.toml`. Caches per `package` when `cache` is
    /// `true`.
    ///
    /// # Errors
    /// A manifest file is present and does not read.
    pub(crate) fn path_dependencies(
        &mut self,
        files: &dyn Files,
        package: &RepoDir,
        cache: bool,
    ) -> Result<Option<Vec<(CrateName, RepoDir)>>, Unreadable> {
        todo!()
    }

    /// Finds the nearest enclosing `[workspace]` manifest containing `package`, caching each
    /// workspace's manifest and member list when `cache` is `true`.
    fn find_workspace(
        &mut self,
        files: &dyn Files,
        package: &RepoDir,
        cache: bool,
    ) -> Result<Option<(Manifest, RepoDir)>, Unreadable> {
        todo!()
    }
}

/// Collects lint names configured at `forbid` and `deny` levels from one Cargo lint-groups table.
fn collect_lint_groups(groups: &cargo_toml::LintGroups) -> (BTreeSet<String>, BTreeSet<String>) {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proc_macro_is_forbidden_however_the_manifest_spells_it() {
        todo!()
    }

    #[test]
    fn a_lint_is_enforced_at_the_level_the_table_in_effect_sets() {
        todo!()
    }

    /// A name reads however the manifest spells its table, and keeps its
    /// dashes beside Rust's spelling.
    #[test]
    fn a_name_reads_from_any_table_form_and_keeps_how_it_is_written() {
        todo!()
    }

    #[test]
    fn a_deep_test_module_is_test_code_and_no_crate_root() {
        todo!()
    }

    #[test]
    fn a_child_module_sits_beside_a_root_or_mod_file_and_under_any_other() {
        todo!()
    }

    #[test]
    fn package_and_workspace_lints_stay_separate_on_root_packages() {
        todo!()
    }

    #[test]
    fn standalone_package_renders_canonical_manifest_with_features_and_registry_deps() {
        todo!()
    }
}
