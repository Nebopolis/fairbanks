use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fair_base::{CrateName, Files, RepoDir, RepoPath, Unreadable};

use crate::manifest::Packages;
use crate::reader::PackageFacts;
use crate::{BuildEntry, CodeLanguage, Manifest};

pub(super) struct Manifests<'f> {
    files: &'f dyn Files,
    packages: Packages,
    workspaces: BTreeMap<RepoDir, Option<RepoDir>>,
}

impl<'f> Manifests<'f> {
    pub(super) fn new(files: &'f dyn Files) -> Manifests<'f> {
        Manifests {
            files,
            packages: Packages::default(),
            workspaces: BTreeMap::new(),
        }
    }

    fn read(&mut self, dir: &RepoDir) -> Result<Option<Arc<Manifest>>, Unreadable> {
        self.packages.manifest(self.files, dir, true)
    }

    fn members(&mut self, dir: &RepoDir) -> Result<Arc<[RepoDir]>, Unreadable> {
        self.packages.members(self.files, dir, true)
    }

    fn workspace(&mut self, dir: &RepoDir) -> Result<Option<RepoDir>, Unreadable> {
        if let Some(found) = self.workspaces.get(dir) {
            return Ok(found.clone());
        }
        let found = self.packages.workspace(self.files, dir, true)?;
        self.workspaces.insert(dir.clone(), found.clone());
        Ok(found)
    }

    fn by_path(&mut self, dir: &RepoDir) -> Result<Vec<(CrateName, RepoDir)>, Unreadable> {
        let deps = self.packages.path_dependencies(self.files, dir, true)?;
        Ok(deps.unwrap_or_default())
    }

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
        // Only these packages pull in their whole workspace. Path dependencies added below do not.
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

    pub(super) fn facts(
        &mut self,
        dir: &RepoDir,
    ) -> Result<(PackageFacts, BTreeSet<CrateName>), Unreadable> {
        let workspace = self.workspace(dir)?;
        let mut by_path = self.by_path(dir)?;
        let manifest = self.read(dir)?;
        let manifest = manifest.as_deref();
        let proc_macro =
            manifest.is_some_and(|m| m.build_entries().contains(&BuildEntry::PROC_MACRO));
        let all = manifest.map_or_default(Manifest::dependencies);
        // Filter before the renaming below, while both lists still use dependency table keys.
        let others: Vec<_> = (all.iter())
            .filter(|name| !by_path.iter().any(|(dep, _)| dep == *name))
            .cloned()
            .collect();
        // Code names an unrenamed dependency by its library name, which may differ from the package's.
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

    pub(super) fn workspaces(&self) -> BTreeMap<RepoDir, Vec<RepoDir>> {
        (self.workspaces.values().flatten())
            .filter_map(|dir| Some((dir.clone(), self.packages.kept_members(dir)?.to_vec())))
            .collect()
    }
}
