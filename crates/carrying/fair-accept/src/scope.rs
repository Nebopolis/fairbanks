//! The files a patch may change under a scope, and the test code a patch may not touch, as
//! `fair-code` reads the scratch workspace.

use std::collections::BTreeSet;
use std::sync::Arc;

use fair_base::{RepoDir, RepoPath, Spelt};
use fair_code::{CodeFiles, CodePath, InPackage, TestModule};
use fair_os::WorkingTree;

use crate::{ItemPath, Scope, TestKind};

/// The scratch workspace's code, read through `fair-code`.
pub(crate) struct Code(CodeFiles);

impl Code {
    /// Reads the workspace whose top is `root` as it is now.
    #[expect(
        clippy::disallowed_methods,
        reason = "a scratch copy is a folder on disk, which has no blobs to share, and a patch changes it between its readings"
    )]
    pub(crate) fn at(root: &std::path::Path) -> Code {
        Code(CodeFiles::new(Arc::new(WorkingTree::at(
            root.to_path_buf(),
        ))))
    }

    /// Why `scopes` do not let a patch change `path`, if they do not: the path lies outside every
    /// scope's files, or it is a test's file.
    pub(crate) fn refuses(&self, scopes: &[Scope], path: &RepoPath) -> Option<String> {
        let in_scope = scopes.iter().any(|scope| match scope.kind {
            TestKind::Crate => scope.items.iter().any(|item| {
                crate_dir(item)
                    .and_then(|krate| under(&krate, "src"))
                    .is_some_and(|src| src.holds(path).is_some())
            }),
            TestKind::Inline | TestKind::Integration => scope
                .items
                .iter()
                .any(|item| self.file_of(item).as_ref() == Some(path)),
        });
        if !in_scope {
            return Some(format!(
                "`{}` lies outside every scope's files",
                path.as_str()
            ));
        }
        self.is_test_file(path)
            .then(|| format!("`{}` is a test's file", path.as_str()))
    }

    /// The test code of the file at `path`: each line `fair-code` blanks as test code, in order and
    /// apart from where it stands, so lines the patch adds or removes above it do not move it;
    /// none where no source file is there.
    pub(crate) fn test_code(&self, path: &RepoPath) -> Vec<String> {
        let Ok(Some(file)) = self.0.read(path) else {
            return Vec::new();
        };
        let (Some(text), Some(stripped)) = (file.text(), file.strip_cfg_test()) else {
            return Vec::new();
        };
        text.lines()
            .zip(stripped.lines())
            .filter(|(line, kept)| line != kept)
            .map(|(line, _)| line.to_owned())
            .collect()
    }

    /// The source file that defines `item`: of the files under its crate's `src/`, the one whose
    /// module path is the longest that starts the item's path, the library's root before a
    /// binary's.
    fn file_of(&self, item: &ItemPath) -> Option<RepoPath> {
        let krate = crate_dir(item)?;
        let wanted: CodePath = item
            .path
            .strip_prefix("crate::")
            .unwrap_or(&item.path)
            .parse()
            .ok()?;
        let src = under(&krate, "src")?;
        let bins = under(&krate, "src/bin")?;
        let mut best: Option<(RepoPath, CodePath)> = None;
        for path in self.0.files().paths(&src).ok()? {
            if bins.holds(&path).is_some() {
                continue;
            }
            let Some(module) = InPackage::within(&krate, &path)
                .filter(InPackage::is_rust_source)
                .map(|place| place.rust_module())
            else {
                continue;
            };
            let longer = best
                .as_ref()
                .is_none_or(|(_, held)| module.starts_with(held) && module != *held);
            if wanted.starts_with(&module) && longer {
                best = Some((path, module));
            }
        }
        best.map(|(path, _)| path)
    }

    /// Whether the file at `path` is a test's: a test target's file, or a module a
    /// `#[cfg(test)] mod` line declares, or one under such a module.
    fn is_test_file(&self, path: &RepoPath) -> bool {
        let Some(krate) = self.package_of(path) else {
            return false;
        };
        let mut seen = BTreeSet::new();
        let mut file = path.clone();
        while seen.insert(file.clone()) {
            let Some(place) = InPackage::within(&krate, &file) else {
                return false;
            };
            if place.is_rust_test() {
                return true;
            }
            let Some((name, declaring)) = place.declared_by(&krate) else {
                return false;
            };
            let Some(parent) = declaring
                .into_iter()
                .find(|parent| self.0.files().is_file(parent).unwrap_or(false))
            else {
                return false;
            };
            let declared_for_tests = self.0.read(&parent).ok().flatten().is_some_and(|read| {
                read.items().is_some_and(|items| {
                    matches!(
                        items.test_module(&name.to_string()),
                        TestModule::Declared(..)
                    )
                })
            });
            if declared_for_tests {
                return true;
            }
            file = parent;
        }
        false
    }

    fn package_of(&self, path: &RepoPath) -> Option<RepoDir> {
        self.0.package_of(path).ok().flatten()
    }
}

/// The folder of `item`'s crate, as the repository's paths write it: the top for a crate at the
/// workspace's top.
fn crate_dir(item: &ItemPath) -> Option<RepoDir> {
    let krate = crate::copy::below(&item.krate)?;
    if krate.as_os_str().is_empty() {
        return Some(RepoDir::TOP);
    }
    let path = Spelt::<RepoPath>::of_os(krate.as_os_str()).ok()?;
    RepoDir::named(path.as_str())
}

/// The folder `steps` under the crate folder `krate`.
fn under(krate: &RepoDir, steps: &str) -> Option<RepoDir> {
    Some(krate.below(&RepoDir::named(steps)?))
}
