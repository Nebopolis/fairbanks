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
        todo!()
    }

    /// Why `scopes` do not let a patch change `path`, if they do not: the path lies outside every
    /// scope's files, or it is a test's file.
    pub(crate) fn refuses(&self, scopes: &[Scope], path: &RepoPath) -> Option<String> {
        todo!()
    }

    /// The test code of the file at `path`: each line `fair-code` blanks as test code, in order and
    /// apart from where it stands, so lines the patch adds or removes above it do not move it;
    /// none where no source file is there.
    pub(crate) fn test_code(&self, path: &RepoPath) -> Vec<String> {
        todo!()
    }

    /// The source file that defines `item`: of the files under its crate's `src/`, the one whose
    /// module path is the longest that starts the item's path, the library's root before a
    /// binary's.
    fn file_of(&self, item: &ItemPath) -> Option<RepoPath> {
        todo!()
    }

    /// Whether the file at `path` is a test's: a test target's file, or a module a
    /// `#[cfg(test)] mod` line declares, or one under such a module.
    fn is_test_file(&self, path: &RepoPath) -> bool {
        todo!()
    }

    fn package_of(&self, path: &RepoPath) -> Option<RepoDir> {
        todo!()
    }
}

/// The folder of `item`'s crate, as the repository's paths write it: the top for a crate at the
/// workspace's top.
fn crate_dir(item: &ItemPath) -> Option<RepoDir> {
    todo!()
}

/// The folder `steps` under the crate folder `krate`.
fn under(krate: &RepoDir, steps: &str) -> Option<RepoDir> {
    todo!()
}
