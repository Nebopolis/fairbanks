//! The packages a code root holds, each manifest read once: from the
//! folders asked of, each package's workspace with its members, and the
//! packages each takes from a path, at any depth.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{CrateName, Files, RepoDir, RepoPath, Unreadable};

use crate::reader::PackageFacts;
use crate::{BuildEntry, CodeLanguage, Manifest};

/// The manifests of one revision's files, each read once, by its folder.
pub(super) struct Manifests<'f> {
    files: &'f dyn Files,
    read: BTreeMap<RepoDir, Option<Manifest>>,
    /// The workspace of each package asked of, none for one in none.
    workspaces: BTreeMap<RepoDir, Option<RepoDir>>,
    members: BTreeMap<RepoDir, Vec<RepoDir>>,
}

impl<'f> Manifests<'f> {
    pub(super) fn new(files: &'f dyn Files) -> Manifests<'f> {
        Manifests {
            files,
            read: BTreeMap::new(),
            workspaces: BTreeMap::new(),
            members: BTreeMap::new(),
        }
    }

    /// The manifest in `dir`, read once; none where there is none or it
    /// does not read as one.
    fn read(&mut self, dir: &RepoDir) -> Result<Option<&Manifest>, Unreadable> {
        if !self.read.contains_key(dir) {
            let path = dir.join(&CodeLanguage::RUST.manifest());
            let manifest = Manifest::at(self.files, &path)?;
            self.read.insert(dir.clone(), manifest);
        }
        Ok(self.read.get(dir).and_then(Option::as_ref))
    }

    /// The folders of the members of the workspace in `dir`.
    fn members(&mut self, dir: &RepoDir) -> Result<&[RepoDir], Unreadable> {
        if !self.members.contains_key(dir) {
            let files = self.files;
            let members = match self.read(dir)? {
                Some(manifest) => manifest.members(dir, files)?,
                None => Vec::new(),
            };
            self.members.insert(dir.clone(), members);
        }
        Ok(self.members.get(dir).map_or(&[][..], Vec::as_slice))
    }

    /// The folder of the workspace whose members hold the package in `dir`:
    /// the nearest above it, or itself, that names it a member.
    fn workspace(&mut self, dir: &RepoDir) -> Result<Option<RepoDir>, Unreadable> {
        if let Some(found) = self.workspaces.get(dir) {
            return Ok(found.clone());
        }
        let mut at = Some(dir.clone());
        let mut found = None;
        while let Some(here) = at {
            let is_ws = self.read(&here)?.is_some_and(Manifest::is_workspace);
            let is_root_pkg = here == *dir
                && self
                    .read(&here)?
                    .is_some_and(|manifest| manifest.package_name().is_some());
            if is_ws && (is_root_pkg || self.members(&here)?.contains(dir)) {
                found = Some(here);
                break;
            }
            at = here.parent();
        }
        self.workspaces.insert(dir.clone(), found.clone());
        Ok(found)
    }

    /// The package's dependencies taken from a path, each by its name as
    /// code names it, with its folder.
    fn by_path(&mut self, dir: &RepoDir) -> Result<Vec<(CrateName, RepoDir)>, Unreadable> {
        let workspace = self.workspace(dir)?;
        if let Some(workspace) = &workspace {
            self.read(workspace)?;
        }
        self.read(dir)?;
        let shared = (workspace.as_ref()).and_then(|at| Some((self.read.get(at)?.as_ref()?, at)));
        let manifest = self.read.get(dir).and_then(Option::as_ref);
        Ok(manifest.map_or_default(|manifest| manifest.path_dependencies(dir, shared)))
    }

    /// The packages of the code root `folders` read: the package and the
    /// members of the workspace of each folder, each one's workspace's
    /// members, and the packages they take from a path, at any depth.
    pub(super) fn root(&mut self, folders: &[RepoDir]) -> Result<BTreeSet<RepoDir>, Unreadable> {
        let mut todo: Vec<RepoDir> = Vec::new();
        for folder in folders {
            if self
                .read(folder)?
                .is_some_and(|m| m.package_name().is_some())
            {
                todo.push(folder.clone());
            }
            todo.extend(self.members(folder)?.iter().cloned());
        }
        for package in todo.clone() {
            if let Some(workspace) = self.workspace(&package)? {
                todo.extend(self.members(&workspace)?.iter().cloned());
            }
        }
        let mut out = BTreeSet::new();
        while let Some(dir) = todo.pop() {
            if !out.insert(dir.clone()) {
                continue;
            }
            todo.extend(self.by_path(&dir)?.into_iter().map(|(_, dep)| dep));
        }
        Ok(out)
    }

    /// The Rust source files of the packages `packages`, excluding files inside nested
    /// packages (directories with their own `Cargo.toml`) that are not themselves in `packages`.
    pub(super) fn sources(
        &self,
        packages: &BTreeSet<RepoDir>,
    ) -> Result<Vec<RepoPath>, Unreadable> {
        let extension = CodeLanguage::RUST.extension();
        let manifest = CodeLanguage::RUST.manifest();
        let mut out = BTreeSet::new();
        for dir in packages {
            let paths = self.files.paths(dir)?;
            let nested: Vec<RepoDir> = paths
                .iter()
                .filter(|path| path.file_name() == manifest.as_str())
                .map(RepoPath::dir)
                .filter(|pkg| pkg != dir && !packages.contains(pkg))
                .collect();
            out.extend(paths.into_iter().filter(|path| {
                path.extension() == Some(extension)
                    && !nested.iter().any(|other| path.dir().lies_in(other))
            }));
        }
        Ok(out.into_iter().collect())
    }

    /// What the manifest of the package in `dir` states, and each crate its
    /// library may name: its dependencies and Rust's own.
    pub(super) fn facts(
        &mut self,
        dir: &RepoDir,
    ) -> Result<(PackageFacts, BTreeSet<CrateName>), Unreadable> {
        let workspace = self.workspace(dir)?;
        let mut by_path = self.by_path(dir)?;
        let manifest = self.read(dir)?;
        let proc_macro =
            manifest.is_some_and(|m| m.build_entries().contains(&BuildEntry::PROC_MACRO));
        let all = manifest.map_or_default(Manifest::dependencies);
        let others: Vec<_> = (all.iter())
            .filter(|name| !by_path.iter().any(|(dep, _)| dep == *name))
            .cloned()
            .collect();
        // An unrenamed dependency exposes its library name, which may differ from the package.
        for (name, at) in &mut by_path {
            if let Some(dep) = self.read(at)?
                && dep
                    .package_name()
                    .is_some_and(|pkg| pkg.written() == name.written())
                && let Some(lib) = dep.crate_name()
            {
                *name = lib;
            }
        }
        by_path.sort();
        let mut declared: BTreeSet<_> = by_path.iter().map(|(name, _)| name.clone()).collect();
        declared.extend(others.iter().cloned());
        declared.extend(CrateName::own_library());
        if proc_macro {
            declared.insert(fair_base::fixed!(CrateName, "proc_macro"));
        }
        let facts = PackageFacts {
            proc_macro,
            workspace,
            by_path,
            others,
        };
        Ok((facts, declared))
    }

    /// Each workspace a package of the root stands in, with its members.
    pub(super) fn workspaces(&self) -> BTreeMap<RepoDir, Vec<RepoDir>> {
        (self.workspaces.values().flatten())
            .filter_map(|dir| Some((dir.clone(), self.members.get(dir)?.clone())))
            .collect()
    }
}
