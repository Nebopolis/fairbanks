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
        (raw.text()?.parse::<toml_edit::DocumentMut>())
            .map(ManifestText)
            .map_err(CodeError::manifest)
    }
}

impl ManifestText {
    /// The manifest of no file, which its writer fills.
    #[must_use]
    pub fn empty() -> ManifestText {
        ManifestText(toml_edit::DocumentMut::new())
    }

    /// Sets its workspace's members to the folders `members`, each written as its path from `at`, the manifest's own folder.
    pub fn set_members(&mut self, at: &RepoDir, members: &[RepoDir]) {
        let paths: toml_edit::Array = members
            .iter()
            .map(|member| member.written_from(at))
            .collect();
        let workspace = self.0.entry("workspace").or_insert(toml_edit::table());
        workspace["members"] = toml_edit::value(paths);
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
        let mut doc = toml_edit::DocumentMut::new();
        doc.insert("workspace", toml_edit::table());

        let mut package = toml_edit::Table::new();
        package.insert("name", toml_edit::value(name));
        package.insert("version", toml_edit::value(version));
        package.insert("edition", toml_edit::value(edition));
        package.insert("publish", toml_edit::value(publish));
        doc.insert("package", toml_edit::Item::Table(package));

        let mut dependencies = toml_edit::Table::new();
        for (crate_name, folder, features) in path_deps {
            let mut entry = toml_edit::InlineTable::new();
            entry.insert("path", folder.written_from(at).into());
            if !features.is_empty() {
                let feats: toml_edit::Array = features.iter().map(String::as_str).collect();
                entry.insert("features", toml_edit::Value::Array(feats));
            }
            dependencies.insert(crate_name.written(), toml_edit::value(entry));
        }
        for &(dep_name, dep_version, features) in registry_deps {
            if features.is_empty() {
                dependencies.insert(dep_name, toml_edit::value(dep_version));
            } else {
                let mut entry = toml_edit::InlineTable::new();
                entry.insert("version", dep_version.into());
                let feats: toml_edit::Array = features.iter().copied().collect();
                entry.insert("features", toml_edit::Value::Array(feats));
                dependencies.insert(dep_name, toml_edit::value(entry));
            }
        }
        doc.insert("dependencies", toml_edit::Item::Table(dependencies));
        ManifestText(doc)
    }

    /// Sets the package's dependencies taken from a path to `deps`, each crate by its name with its folder written as its path from `at`, the manifest's own folder: across every dependency table (`dependencies`, `dev-dependencies`, `build-dependencies`, and target-specific tables), a path dependency not among them goes, one among them keeps its table key (including a renamed `package = "..."`) and other keys, and every other dependency stays as it is.
    pub fn set_path_dependencies(&mut self, at: &RepoDir, deps: &[(CrateName, RepoDir)]) {
        let mut placed: BTreeSet<CrateName> = BTreeSet::new();
        for name in DEP_TABLES {
            if let Some(table) = self
                .0
                .get_mut(name)
                .and_then(toml_edit::Item::as_table_like_mut)
            {
                update_dep_table(table, at, deps, &mut placed);
            }
        }
        if let Some(targets) = self
            .0
            .get_mut("target")
            .and_then(toml_edit::Item::as_table_like_mut)
        {
            for (_, target) in targets.iter_mut() {
                let Some(target) = target.as_table_like_mut() else {
                    continue;
                };
                for name in DEP_TABLES {
                    if let Some(table) = target
                        .get_mut(name)
                        .and_then(toml_edit::Item::as_table_like_mut)
                    {
                        update_dep_table(table, at, deps, &mut placed);
                    }
                }
            }
        }
        let missing: Vec<&(CrateName, RepoDir)> = deps
            .iter()
            .filter(|(name, _)| !placed.contains(name))
            .collect();
        if missing.is_empty() {
            return;
        }
        let table = self.0.entry("dependencies").or_insert(toml_edit::table());
        let Some(table) = table.as_table_like_mut() else {
            return;
        };
        for (name, folder) in missing {
            let path = folder.written_from(at);
            let existing = (table.iter())
                .find(|(key, item)| dep_package(key, item).as_ref() == Some(name))
                .map(|(key, _)| key.to_owned());
            if let Some(key) = existing
                && let Some(entry) = table
                    .get_mut(&key)
                    .and_then(toml_edit::Item::as_table_like_mut)
            {
                entry.remove("workspace");
                entry.insert("path", toml_edit::value(path));
            } else {
                let mut entry = toml_edit::InlineTable::new();
                entry.insert("path", path.into());
                table.insert(name.written(), toml_edit::value(entry));
            }
        }
    }
}

/// The dependency table names a Cargo manifest holds, at top level and under each target.
const DEP_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Whether `item` is a dependency table entry taken from a path.
fn by_path(item: &toml_edit::Item) -> bool {
    (item.as_table_like()).is_some_and(|entry| entry.contains_key("path"))
}

/// The package name a dependency table entry under `key` names: its `package` field when renamed, else `key`.
fn dep_package(key: &str, item: &toml_edit::Item) -> Option<CrateName> {
    let raw = item
        .as_table_like()
        .and_then(|entry| entry.get("package"))
        .and_then(toml_edit::Item::as_str)
        .unwrap_or(key);
    raw.parse().ok()
}

/// Updates path dependencies in `table` against `deps`, removing those not in `deps`, updating matched ones in place under their existing keys, and recording each matched crate in `placed`.
fn update_dep_table(
    table: &mut dyn toml_edit::TableLike,
    at: &RepoDir,
    deps: &[(CrateName, RepoDir)],
    placed: &mut BTreeSet<CrateName>,
) {
    let mut gone: Vec<String> = Vec::new();
    let mut updates: Vec<(String, String)> = Vec::new();
    for (key, item) in table.iter() {
        if !by_path(item) {
            continue;
        }
        let matched =
            dep_package(key, item).and_then(|pkg| deps.iter().find(|(name, _)| *name == pkg));
        match matched {
            Some((name, folder)) => {
                placed.insert(name.clone());
                updates.push((key.to_owned(), folder.written_from(at)));
            }
            None => gone.push(key.to_owned()),
        }
    }
    for key in gone {
        table.remove(&key);
    }
    for (key, path) in updates {
        if let Some(entry) = table
            .get_mut(&key)
            .and_then(toml_edit::Item::as_table_like_mut)
        {
            entry.insert("path", toml_edit::value(path));
        }
    }
}

/// Its text, with what was edited in place, is what a store writes.
impl Print for ManifestText {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0.to_string());
        Ok(())
    }
}

/// The path of the folder `dir` from the folder `at`, where `at` holds it.
fn dir_under(at: &RepoDir, dir: &RepoDir) -> Option<String> {
    (dir != at && dir.lies_in(at)).then(|| dir.written_from(at))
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
        Manifest::parse(raw.text()?)
    }
}

impl Manifest {
    /// Reads a manifest's text by its schema.
    fn parse(text: &str) -> Result<Manifest, CodeError> {
        (cargo_toml::Manifest::from_str(text))
            .map(Manifest)
            .map_err(CodeError::manifest)
    }

    /// The manifest at `path` among `files`, none where there is none or it does not read as one.
    ///
    /// # Errors
    /// The file is there and its bytes do not read.
    pub(crate) fn at(files: &dyn Files, path: &RepoPath) -> Result<Option<Manifest>, Unreadable> {
        Ok(files.read_as::<Manifest>(path)?.present().ok().flatten())
    }

    /// The package's crate name.
    #[must_use]
    pub fn package_name(&self) -> Option<CrateName> {
        self.0.package.as_ref()?.name.parse().ok()
    }

    /// The crate name of the package's library: its `[lib]` name or else
    /// the package's.
    #[must_use]
    pub fn crate_name(&self) -> Option<CrateName> {
        let lib = self.0.lib.as_ref().and_then(|lib| lib.name.as_deref());
        lib.and_then(|lib| lib.parse().ok())
            .or_else(|| self.package_name())
    }

    /// Whether the manifest declares an explicit `[lib]` target table.
    #[must_use]
    pub fn has_lib_target(&self) -> bool {
        self.0.lib.is_some()
    }

    /// Each entry that changes how the package builds or where its crates
    /// come from.
    #[must_use]
    pub fn build_entries(&self) -> BTreeSet<BuildEntry> {
        let manifest = &self.0;
        let mut out = BTreeSet::new();
        if manifest.lib.as_ref().is_some_and(|lib| lib.proc_macro) {
            out.insert(BuildEntry::PROC_MACRO);
        }
        if !manifest.patch.is_empty() {
            out.insert(BuildEntry::PATCH);
        }
        if self.replaces() {
            out.insert(BuildEntry::REPLACE);
        }
        if let Some(package) = &manifest.package {
            let runs = |build: &OptionalFile| !matches!(build, OptionalFile::Flag(false));
            if package.build.as_ref().is_some_and(runs) {
                out.insert(BuildEntry::SCRIPT);
            }
            if package.links.is_some() {
                out.insert(BuildEntry::LINKS);
            }
        }
        for deps in self.tables() {
            for (key, dep) in deps {
                let Some(detail) = dep.detail() else {
                    continue;
                };
                let raw = detail.package.as_deref().unwrap_or(key);
                let Ok(name) = raw.parse::<CrateName>() else {
                    continue;
                };
                if detail.registry.is_some() || detail.registry_index.is_some() {
                    out.insert(BuildEntry::registry(name.clone()));
                }
                if detail.path.is_some() {
                    out.insert(BuildEntry::path(name));
                }
            }
        }
        out
    }

    /// Each dependency the manifest takes from a named registry.
    #[must_use]
    pub fn registry_dependencies(&self) -> BTreeSet<CrateName> {
        let mut out = BTreeSet::new();
        for deps in self.tables() {
            for (key, dep) in deps {
                let Some(detail) = dep.detail() else {
                    continue;
                };
                if detail.registry.is_none() && detail.registry_index.is_none() {
                    continue;
                }
                let raw = detail.package.as_deref().unwrap_or(key);
                if let Ok(name) = raw.parse::<CrateName>() {
                    out.insert(name);
                }
            }
        }
        out
    }

    /// Each dependency the manifest takes from a local path across all dependency tables.
    #[must_use]
    pub fn path_dependency_names(&self) -> BTreeSet<CrateName> {
        let mut out = BTreeSet::new();
        for deps in self.tables() {
            for (key, dep) in deps {
                let Some(detail) = dep.detail() else {
                    continue;
                };
                if detail.path.is_none() {
                    continue;
                }
                let raw = detail.package.as_deref().unwrap_or(key);
                if let Ok(name) = raw.parse::<CrateName>() {
                    out.insert(name);
                }
            }
        }
        out
    }

    /// Whether the package's lints report `unreachable_pub`: its own table's level, or, where it inherits its lints, that of `workspace`, the manifest of its workspace. A lint no table sets, or one set to `allow`, reports nothing.
    #[must_use]
    pub fn enforces_unreachable_pub(&self, workspace: Option<&Manifest>) -> bool {
        let lints = match &self.0.lints {
            cargo_toml::Inheritable::Inherited => workspace
                .and_then(|manifest| manifest.0.workspace.as_ref())
                .map(|workspace| &workspace.lints),
            cargo_toml::Inheritable::Set(lints) => Some(lints),
        };
        (lints.and_then(|groups| groups.get("rust")?.get("unreachable_pub")))
            .is_some_and(|lint| lint.level != cargo_toml::LintLevel::Allow)
    }

    /// The package's Rust edition when explicitly set in `[package]` or `[workspace.package]`.
    #[must_use]
    pub fn edition(&self) -> Option<&'static str> {
        let edition = match self.0.package.as_ref().map(|p| &p.edition) {
            Some(cargo_toml::Inheritable::Set(edition)) => Some(*edition),
            _ => self
                .0
                .workspace
                .as_ref()
                .and_then(|ws| ws.package.as_ref())
                .and_then(|pkg| pkg.edition),
        }?;
        match edition {
            cargo_toml::Edition::E2015 => Some("2015"),
            cargo_toml::Edition::E2018 => Some("2018"),
            cargo_toml::Edition::E2021 => Some("2021"),
            cargo_toml::Edition::E2024 => Some("2024"),
            _ => None,
        }
    }

    /// Whether the package manifest inherits `[lints]` from its workspace (`workspace = true`).
    #[must_use]
    pub fn inherits_workspace_lints(&self) -> bool {
        matches!(self.0.lints, cargo_toml::Inheritable::Inherited)
    }

    /// Lints configured at `forbid` and `deny` levels directly in the package's `[lints]` table.
    #[must_use]
    pub fn package_lints_by_level(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        match &self.0.lints {
            cargo_toml::Inheritable::Set(lints) => collect_lint_groups(lints),
            cargo_toml::Inheritable::Inherited => (BTreeSet::new(), BTreeSet::new()),
        }
    }

    /// Lints configured at `forbid` and `deny` levels in `[workspace.lints]`.
    #[must_use]
    pub fn workspace_lints_by_level(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        self.0
            .workspace
            .as_ref()
            .map_or_else(Default::default, |ws| collect_lint_groups(&ws.lints))
    }

    /// The crates the manifest lets the package's library name: each of its
    /// dependencies, as code names it, in any table but the tests' and the
    /// build script's.
    pub(crate) fn dependencies(&self) -> BTreeSet<CrateName> {
        (self.normal().flat_map(|deps| deps.keys()))
            .filter_map(|key| key.parse().ok())
            .collect()
    }

    /// Whether it declares a workspace.
    #[must_use]
    pub fn is_workspace(&self) -> bool {
        self.0.workspace.is_some()
    }

    /// Whether any normal dependency inherits from an enclosing `[workspace.dependencies]` table.
    pub(crate) fn has_inherited_dependencies(&self) -> bool {
        self.normal()
            .flat_map(|deps| deps.values())
            .any(|dep| matches!(dep, cargo_toml::Dependency::Inherited(_)))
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
        let mut out = Vec::new();
        for (key, dep) in self.normal().flat_map(|deps| deps.iter()) {
            let found = match dep {
                cargo_toml::Dependency::Inherited(_) => workspace.and_then(|(manifest, dir)| {
                    let shared = manifest.0.workspace.as_ref()?.dependencies.get(key)?;
                    Some((shared.detail()?.path.clone()?, dir))
                }),
                cargo_toml::Dependency::Simple(_) | cargo_toml::Dependency::Detailed(_) => dep
                    .detail()
                    .and_then(|d| d.path.clone())
                    .map(|path| (path, at)),
            };
            let Some((path, from)) = found else { continue };
            if let (Ok(name), Ok(dir)) = (key.parse::<CrateName>(), from.resolve(&path)) {
                out.push((name, dir));
            }
        }
        out.sort();
        out.dedup();
        out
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
        let Some(workspace) = &self.0.workspace else {
            return Ok(Vec::new());
        };
        let manifest = CodeLanguage::RUST.manifest();
        let mut out = BTreeSet::new();
        let mut packages: Option<Vec<RepoDir>> = None;
        let match_options = glob::MatchOptions {
            require_literal_separator: true,
            ..glob::MatchOptions::new()
        };
        for member in &workspace.members {
            let Ok(pattern) = glob::Pattern::new(member) else {
                continue;
            };
            if !member.contains(['*', '?', '[']) {
                out.extend(at.resolve(member).ok());
                continue;
            }
            if packages.is_none() {
                let found = (files.paths(at)?.into_iter())
                    .filter(|path| path.file_name() == manifest.as_str())
                    .map(|path| path.dir())
                    .collect();
                packages = Some(found);
            }
            for dir in packages.iter().flatten() {
                let Some(under) = dir_under(at, dir) else {
                    continue;
                };
                if pattern.matches_with(&under, match_options) {
                    out.insert(dir.clone());
                }
            }
        }
        let excluded: Vec<RepoDir> = (workspace.exclude.iter())
            .filter_map(|path| at.resolve(path).ok())
            .collect();
        out.retain(|dir| !excluded.iter().any(|gone| dir.lies_in(gone)));
        Ok(out.into_iter().collect())
    }

    /// The tables of dependencies the package's library builds with.
    fn normal(&self) -> impl Iterator<Item = &DepsSet> {
        let manifest = &self.0;
        let targets = manifest.target.values().map(|target| &target.dependencies);
        std::iter::once(&manifest.dependencies).chain(targets)
    }

    /// Whether the manifest holds a `[replace]` table.
    #[expect(
        deprecated,
        reason = "cargo deprecates `[replace]`, and a manifest that holds one is refused"
    )]
    fn replaces(&self) -> bool {
        !self.0.replace.is_empty()
    }

    /// The tables of dependencies, the package's and each target's.
    fn tables(&self) -> impl Iterator<Item = &DepsSet> {
        let manifest = &self.0;
        let top = [
            &manifest.dependencies,
            &manifest.dev_dependencies,
            &manifest.build_dependencies,
        ];
        let targets = manifest.target.values().flat_map(|target| {
            [
                &target.dependencies,
                &target.dev_dependencies,
                &target.build_dependencies,
            ]
        });
        top.into_iter().chain(targets)
    }
}

impl InPackage {
    /// The path under the package at `package` of `path`, from the
    /// repository's top; none where the package's folder does not hold it.
    #[must_use]
    pub fn within(package: &RepoDir, path: &RepoPath) -> Option<InPackage> {
        package.holds(path).map(InPackage)
    }

    /// The path of a file in no package, under the repository's top, which
    /// stands for its package and holds every path.
    fn at_top(path: &RepoPath) -> InPackage {
        InPackage(RepoDir::TOP.join(path))
    }

    /// Its steps under the package's folder, in order.
    pub(crate) fn steps(&self) -> impl Iterator<Item = &str> {
        self.0.steps()
    }

    /// Whether this path is a Rust source file with a place in its package.
    #[must_use]
    pub fn is_rust_source(&self) -> bool {
        PackagePlace::of(self).is_some()
    }

    /// Whether this path is a Rust test or benchmark source file in its package.
    #[must_use]
    pub fn is_rust_test(&self) -> bool {
        PackagePlace::of(self).is_some_and(PackagePlace::is_test)
    }

    /// The two conventional source paths of a Rust child module.
    pub(crate) fn module_files(dir: &RepoDir, name: &str) -> [Option<RepoPath>; 2] {
        let extension = CodeLanguage::RUST.extension();
        [
            format!("{name}.{extension}")
                .parse::<RepoPath>()
                .ok()
                .map(|file| dir.join(&file)),
            RepoDir::named(name).and_then(|sub| {
                let file = format!("mod.{extension}").parse::<RepoPath>().ok()?;
                Some(dir.below(&sub).join(&file))
            }),
        ]
    }

    /// The other source file a declaration of this module would also load.
    #[must_use]
    pub fn module_alternative(&self) -> Option<RepoPath> {
        if PackagePlace::of(self)?.root() {
            return None;
        }
        let dir = self.0.dir();
        let name = self.0.file_name().strip_suffix(".rs")?;
        if name == "mod" {
            let [sibling, _] = Self::module_files(&dir.parent()?, dir.name()?);
            sibling
        } else {
            let [_, child] = Self::module_files(&dir, name);
            child
        }
    }

    /// The file an out-of-line `mod name;` in this file loads, as `name.rs`, under the package at
    /// `package`: beside a crate root or a `mod.rs`, and in the folder of the file's own name
    /// otherwise; none for a file that is no Rust source.
    #[must_use]
    pub fn child_file(&self, package: &RepoDir, name: &str) -> Option<RepoPath> {
        let place = PackagePlace::of(self)?;
        let stem = self.0.file_name().strip_suffix(".rs")?;
        let mut dir = self.0.dir();
        if !(place.root() || stem == "mod") {
            dir = dir.below(&RepoDir::named(stem)?);
        }
        let [file, _] = Self::module_files(&dir, name);
        Some(package.join(&file?))
    }

    /// The Rust module path of this file under its package, empty for the crate root (`src/lib.rs`, `src/main.rs`).
    #[must_use]
    pub fn rust_module(&self) -> CodePath {
        let root = PackagePlace::of(self).is_some_and(PackagePlace::names_src_modules);
        let mut steps: Vec<&str> = self.steps().collect();
        if steps.first() == Some(&"src") {
            steps.remove(0);
        }
        if let Some(last) = steps.pop() {
            let stem = last.strip_suffix(".rs").unwrap_or(last);
            if !(root || stem == "mod") {
                steps.push(stem);
            }
        }
        CodePath::new(steps.into_iter().map(CodeIdent::new))
    }

    /// The files that may declare this file by an out-of-line `mod` line, nearest first, with the name the line declares it by: the crate roots (`src/lib.rs`, then `src/main.rs`) for a file directly under `src/`, a bin root's own files for a file under `src/bin/<x>/`; none for a crate root or a test target.
    #[must_use]
    pub fn declared_by(&self, package: &RepoDir) -> Option<(CodeIdent, Vec<RepoPath>)> {
        let levels = crate::reader::rust::ModuleLevels::of(self)?;
        let name = levels.name().parse().ok()?;
        let files = (levels.declaring().iter())
            .filter_map(|file| file.parse::<RepoPath>().ok())
            .map(|file| package.join(&file))
            .collect();
        Some((name, files))
    }
}

impl PackagePlace {
    /// Where the Rust file at `path` stands in its package. None for a file
    /// no target holds.
    #[must_use]
    pub(crate) fn of(path: &InPackage) -> Option<PackagePlace> {
        if !CodeLanguage::of_source(&path.0).is_some_and(CodeLanguage::is_rust) {
            return None;
        }
        let steps: Vec<&str> = path.steps().collect();
        let (target, root) = match steps[..] {
            ["build.rs"] => (PackageTarget::BUILD, true),
            ["src", "lib.rs"] => (PackageTarget::LIB, true),
            ["src", "main.rs"] => (PackageTarget::MAIN, true),
            ["src", "bin", _] | ["src", "bin", _, "main.rs"] => (PackageTarget::BIN, true),
            ["src", "bin", ..] => (PackageTarget::BIN, false),
            ["src", ..] => (PackageTarget::SRC, false),
            [dir @ ("tests" | "examples" | "benches"), ref rest @ ..] => {
                let target = match dir {
                    "tests" => PackageTarget::TESTS,
                    "examples" => PackageTarget::EXAMPLES,
                    _ => PackageTarget::BENCHES,
                };
                (target, matches!(rest, [_] | [_, "main.rs"]))
            }
            _ => return None,
        };
        Some(PackagePlace { target, root })
    }

    /// Whether its root names its modules by their path under `src/`: the library's and the main binary's.
    #[must_use]
    pub(crate) fn names_src_modules(self) -> bool {
        self.target.names_src_modules()
    }

    /// Whether the file is test code: a test's or a bench's.
    pub(crate) fn is_test(self) -> bool {
        self.target.test()
    }

    /// Where a crate root stands among a package's, the library first since
    /// other crates name it. None for a module.
    pub(crate) fn rank(self) -> Option<u8> {
        self.root.then(|| self.target.rank()).flatten()
    }

    /// Whether cargo builds the file as a crate root, whose out-of-line
    /// modules sit beside it.
    pub(crate) fn root(self) -> bool {
        self.root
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
        let manifest = language.manifest();
        let mut dir = path.dir();
        loop {
            let key = (language, dir.clone());
            let holds = if let Some(holds) = self.holds.get(&key) {
                *holds
            } else {
                let holds = files.is_file(&dir.join(&manifest))?;
                self.holds.insert(key, holds);
                holds
            };
            if holds && let Some(under) = InPackage::within(&dir, path) {
                return Ok((dir, under));
            }
            match dir.parent() {
                Some(up) => dir = up,
                None => return Ok((RepoDir::TOP, InPackage::at_top(path))),
            }
        }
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
        let key = (language, package.clone());
        if let Some(named) = self.crates.get(&key) {
            return Ok(named.clone());
        }
        let manifest = package.join(&language.manifest());
        let blob = match shared {
            Some((blobs, store)) => match blobs.blob(&manifest)? {
                Some(blob) => {
                    if let Some(named) = store.crate_of(&manifest, &blob) {
                        self.crates.insert(key, named.clone());
                        return Ok(named);
                    }
                    Some((blob, store))
                }
                None => None,
            },
            None => None,
        };
        let read = Manifest::at(files, &manifest)?;
        let named = NamedCrate {
            package: read.as_ref().and_then(Manifest::package_name),
            library: read.as_ref().and_then(Manifest::crate_name),
        };
        if let Some((blob, store)) = blob {
            store.keep_crate(&manifest, blob, named.clone());
        }
        self.crates.insert(key, named.clone());
        Ok(named)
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
        if cache && let Some(found) = self.path_deps.get(package) {
            return Ok(found.clone());
        }
        let manifest_name = CodeLanguage::RUST.manifest();
        let pkg_manifest_path = package.join(&manifest_name);
        if !files.is_file(&pkg_manifest_path)? {
            if cache {
                self.path_deps.insert(package.clone(), None);
            }
            return Ok(None);
        }
        let Some(manifest) = Manifest::at(files, &pkg_manifest_path)? else {
            if cache {
                self.path_deps.insert(package.clone(), None);
            }
            return Ok(None);
        };
        let shared_ws = if manifest.has_inherited_dependencies() {
            self.find_workspace(files, package, cache)?
        } else {
            None
        };
        let shared = shared_ws.as_ref().map(|(m, d)| (m, d));
        let deps = manifest.path_dependencies(package, shared);
        if cache {
            self.path_deps.insert(package.clone(), Some(deps.clone()));
        }
        Ok(Some(deps))
    }

    /// Finds the nearest enclosing `[workspace]` manifest containing `package`, caching each
    /// workspace's manifest and member list when `cache` is `true`.
    fn find_workspace(
        &mut self,
        files: &dyn Files,
        package: &RepoDir,
        cache: bool,
    ) -> Result<Option<(Manifest, RepoDir)>, Unreadable> {
        let manifest_name = CodeLanguage::RUST.manifest();
        let mut cursor = Some(package.clone());
        while let Some(dir) = cursor {
            let entry = if cache && let Some(cached) = self.workspaces.get(&dir) {
                cached.clone()
            } else {
                let ws_path = dir.join(&manifest_name);
                let loaded = if files.is_file(&ws_path)?
                    && let Some(ws_manifest) = Manifest::at(files, &ws_path)?
                    && ws_manifest.is_workspace()
                {
                    let members = ws_manifest.members(&dir, files)?;
                    Some((ws_manifest, members))
                } else {
                    None
                };
                if cache {
                    self.workspaces.insert(dir.clone(), loaded.clone());
                }
                loaded
            };
            if let Some((ws_manifest, members)) = entry
                && (dir == *package || members.contains(package))
            {
                return Ok(Some((ws_manifest, dir)));
            }
            cursor = dir.parent();
        }
        Ok(None)
    }
}

/// Collects lint names configured at `forbid` and `deny` levels from one Cargo lint-groups table.
fn collect_lint_groups(groups: &cargo_toml::LintGroups) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut forbids = BTreeSet::new();
    let mut denies = BTreeSet::new();
    for (group, table) in groups {
        for (name, lint) in table {
            let full = if group == "rust" {
                name.clone()
            } else {
                format!("{group}::{name}")
            };
            match lint.level {
                cargo_toml::LintLevel::Forbid => {
                    forbids.insert(full);
                }
                cargo_toml::LintLevel::Deny => {
                    denies.insert(full);
                }
                cargo_toml::LintLevel::Warn
                | cargo_toml::LintLevel::ForceWarn
                | cargo_toml::LintLevel::Allow => {}
            }
        }
    }
    (forbids, denies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proc_macro_is_forbidden_however_the_manifest_spells_it() {
        for text in [
            "[lib]\nproc-macro = true\n",
            "lib = { proc_macro = true }\n",
            "[lib]\n\"proc-macro\" = true\n",
        ] {
            let manifest = Manifest::parse(text).unwrap_or_else(|why| panic!("{text}: {why}"));
            assert!(
                manifest.build_entries().contains(&BuildEntry::PROC_MACRO),
                "{text}"
            );
        }
    }

    #[test]
    fn a_lint_is_enforced_at_the_level_the_table_in_effect_sets() {
        let manifest = |text: &str| Manifest::parse(text).unwrap();
        let own = |level: &str| manifest(&format!("[lints.rust]\nunreachable_pub = \"{level}\"\n"));
        let workspace = |lints: &str| manifest(&format!("[workspace]\nmembers = [\"a\"]\n{lints}"));
        let inherits = manifest("[lints]\nworkspace = true\n");
        let warns = workspace("[workspace.lints.rust]\nunreachable_pub = \"warn\"\n");
        let allows = workspace(
            "[workspace.lints.rust]\nunreachable_pub = { level = \"allow\", priority = 1 }\n",
        );
        for (package, workspace, enforced) in [
            (&own("deny"), None, true),
            (&own("warn"), Some(&allows), true),
            (&own("allow"), Some(&warns), false),
            (&inherits, Some(&warns), true),
            (&inherits, Some(&allows), false),
            (&inherits, Some(&workspace("")), false),
            (
                &manifest("[lints.clippy]\nall = \"deny\"\n"),
                Some(&warns),
                false,
            ),
        ] {
            assert_eq!(
                package.enforces_unreachable_pub(workspace),
                enforced,
                "{package:?} in {workspace:?}"
            );
        }
    }

    /// A name reads however the manifest spells its table, and keeps its
    /// dashes beside Rust's spelling.
    #[test]
    fn a_name_reads_from_any_table_form_and_keeps_how_it_is_written() {
        for text in [
            "[package]\nname = \"todo-app\"\n",
            "package.name = \"todo-app\"\n",
            "package = { name = \"todo-app\", version = \"0.1.0\" }\n",
        ] {
            let manifest = Manifest::parse(text).unwrap_or_else(|why| panic!("{text}: {why}"));
            let name = manifest.package_name();
            let spelled = name.as_ref().map(|n| (n.as_str(), n.written()));
            assert_eq!(spelled, Some(("todo_app", "todo-app")), "{text}");
        }
    }

    #[test]
    fn a_deep_test_module_is_test_code_and_no_crate_root() {
        let place = |path| PackagePlace::of(&InPackage(path));
        let deep = place(fair_base::fixed!(RepoPath, "tests/a/b/c.rs"));
        assert!(deep.is_some_and(|deep| deep.is_test() && !deep.root()));
        assert!(
            place(fair_base::fixed!(RepoPath, "src/tests/x.rs")).is_some_and(|src| !src.is_test())
        );
        assert_eq!(place(fair_base::fixed!(RepoPath, "README.md")), None);
    }

    #[test]
    fn a_child_module_sits_beside_a_root_or_mod_file_and_under_any_other() {
        let package = fair_base::fixed!(RepoDir, "crates/alpha");
        let child = |path: &str| {
            let file = InPackage::within(&package, &package.join(&path.parse().unwrap()));
            file.and_then(|file| file.child_file(&package, "kid"))
                .map(|kid| kid.to_string())
        };
        let at = |path: &str| Some(format!("crates/alpha/{path}"));
        assert_eq!(child("src/lib.rs"), at("src/kid.rs"));
        assert_eq!(child("src/main.rs"), at("src/kid.rs"));
        assert_eq!(child("src/bin/tool.rs"), at("src/bin/kid.rs"));
        assert_eq!(child("src/ties/mod.rs"), at("src/ties/kid.rs"));
        assert_eq!(child("src/at.rs"), at("src/at/kid.rs"));
        assert_eq!(child("src/ties/editing.rs"), at("src/ties/editing/kid.rs"));
        assert_eq!(child("README.md"), None);
    }

    #[test]
    fn package_and_workspace_lints_stay_separate_on_root_packages() {
        let without_inherit = "\
[package]
name = \"root-pkg\"
version = \"0.1.0\"

[workspace]
members = []

[workspace.lints.rust]
unsafe_code = \"forbid\"
dead_code = \"deny\"
";
        let m = Manifest::parse(without_inherit).expect("manifest parses");
        assert!(!m.inherits_workspace_lints());
        assert_eq!(
            m.package_lints_by_level(),
            (BTreeSet::new(), BTreeSet::new())
        );
        let (ws_forbids, ws_denies) = m.workspace_lints_by_level();
        assert!(ws_forbids.contains("unsafe_code"));
        assert!(ws_denies.contains("dead_code"));

        let with_inherit = format!("{without_inherit}\n[lints]\nworkspace = true\n");
        let m2 = Manifest::parse(&with_inherit).expect("manifest parses");
        assert!(m2.inherits_workspace_lints());
        assert_eq!(
            m2.package_lints_by_level(),
            (BTreeSet::new(), BTreeSet::new())
        );
        let (inherited_forbids, inherited_denies) = m2.workspace_lints_by_level();
        assert!(inherited_forbids.contains("unsafe_code"));
        assert!(inherited_denies.contains("dead_code"));
    }

    #[test]
    fn standalone_package_renders_canonical_manifest_with_features_and_registry_deps() {
        let at = fair_base::fixed!(RepoDir, "verify/adapters/rust");
        let path_deps = [
            (
                fair_base::fixed!(CrateName, "alpha"),
                fair_base::fixed!(RepoDir, "crates/alpha"),
                vec!["fake".to_owned(), "fixtures".to_owned()],
            ),
            (
                fair_base::fixed!(CrateName, "beta"),
                fair_base::fixed!(RepoDir, "crates/beta"),
                Vec::new(),
            ),
        ];
        let registry_deps = [("serde", "1", &["derive"][..]), ("serde_json", "1", &[])];
        let first = ManifestText::standalone_package(
            ("fair-verify-adapters", "0.1.0", "2024", false),
            &at,
            &path_deps,
            &registry_deps,
        );
        let second = ManifestText::standalone_package(
            ("fair-verify-adapters", "0.1.0", "2024", false),
            &at,
            &path_deps,
            &registry_deps,
        );
        assert_eq!(first.0.to_string(), second.0.to_string());
        assert_eq!(
            first.0.to_string(),
            "\
[workspace]

[package]
name = \"fair-verify-adapters\"
version = \"0.1.0\"
edition = \"2024\"
publish = false

[dependencies]
alpha = { path = \"../../../crates/alpha\", features = [\"fake\", \"fixtures\"] }
beta = { path = \"../../../crates/beta\" }
serde = { version = \"1\", features = [\"derive\"] }
serde_json = \"1\"
"
        );
    }
}
