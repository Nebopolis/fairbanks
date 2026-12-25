//! The code an acceptance reads through a revision's reading: an item's path, the hashes of
//! scope items, a crate's public items, and a test item's exact source.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fair_base::{Files, FilesAs as _, RepoDir, RepoPath, Spelt, Unreadable, Word as _};
use fair_code::{CodeFiles, CodeSurface, ItemKind, ItemName, Named, ReadItem, Symbol};
use fair_form::Toml;
use serde::Deserialize;

use crate::{ItemHashes, ItemPath, TestId, TestTarget};

/// The path of `item`, a source file's item: its package's folder and its definition path there.
#[must_use]
pub fn item_path(item: &ReadItem<'_>) -> Option<ItemPath> {
    todo!()
}

/// The hash a tie stamp holds of each of `items` that `code` holds; an item it does not hold has
/// no entry.
///
/// # Errors
/// A file an item's path may name is there and does not read.
pub fn item_hashes<'i>(
    code: &CodeFiles,
    items: impl IntoIterator<Item = &'i ItemPath>,
) -> Result<ItemHashes, Unreadable> {
    todo!()
}

/// The source file of `code` that defines `item`; none where `code` holds no such item.
///
/// # Errors
/// A file an item's path may name is there and does not read.
pub fn item_file(code: &CodeFiles, item: &ItemPath) -> Result<Option<RepoPath>, Unreadable> {
    todo!()
}

/// The items of `code` the root of the crate in `krate` gives, each by its definition path; none
/// where `surface` holds no package there.
///
/// # Errors
/// A file that holds an exported item does not read.
pub fn public_items(
    code: &CodeFiles,
    surface: &CodeSurface,
    krate: &Path,
) -> Result<BTreeSet<ItemPath>, Unreadable> {
    todo!()
}

/// The exact Rust source of the test item `test` in `code`, including outer attributes; for
/// [`TestTarget::CompileFail`], the combined text of `tests/compile_fail/<name>/rejected.rs` and
/// `permitted.rs`; `None` where no matching item or compile-fail fixture is found.
///
/// # Errors
/// A file the test's target may name is present and does not read.
pub fn test_source(code: &CodeFiles, test: &TestId) -> Result<Option<String>, Unreadable> {
    todo!()
}

/// Like [`test_source`], reading from `files` (for example a task's offered files) rather than
/// `code`'s revision, without falling back to pre-task files.
///
/// # Errors
/// A file the test's target may name is present and does not read.
pub fn test_source_in(
    code: &CodeFiles,
    files: &dyn Files,
    test: &TestId,
) -> Result<Option<String>, Unreadable> {
    todo!()
}

/// Reads `tests/compile_fail/<name>/rejected.rs` and `permitted.rs` into one deterministic text
/// blob so compile-fail checks participate in placement diffs and suite digests.
fn compile_fail_source(
    files: &dyn Files,
    package: &RepoDir,
    name: &str,
) -> Result<Option<String>, Unreadable> {
    todo!()
}

#[derive(Deserialize)]
struct PackageManifest {
    package: Option<PackageName>,
    #[serde(default)]
    bin: Vec<BinTarget>,
}

#[derive(Deserialize)]
struct PackageName {
    name: String,
}

#[derive(Deserialize)]
struct BinTarget {
    name: Option<String>,
    path: Option<String>,
}

/// Candidate crate-root paths for Cargo binary target `name` in `package`, consulting `Cargo.toml`
/// so `src/main.rs` is only considered for the package's default binary or an explicit `[[bin]]`.
fn bin_root_candidates(
    files: &dyn Files,
    package: &RepoDir,
    name: &str,
) -> Result<Vec<String>, Unreadable> {
    todo!()
}

/// The first candidate root file that exists in `package`, so target resolution stays within one
/// Cargo target root and never falls through to another target such as `src/main.rs`.
fn active_root(
    code: &CodeFiles,
    package: &RepoDir,
    candidates: &[String],
) -> Result<Option<RepoPath>, Unreadable> {
    todo!()
}

/// The package folder `krate` names, the repository's top for an empty or `.` path.
fn package_dir(krate: &Path) -> Option<RepoDir> {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    use fair_base::RepoPath;
    use fair_code::CodeFiles;

    use super::{test_source, test_source_in};
    use crate::{TestId, TestTarget};

    fn tree(entries: &[(&str, &str)]) -> CodeFiles {
        todo!()
    }

    fn sample_tree() -> CodeFiles {
        todo!()
    }

    #[test]
    fn test_source_reads_lib_and_root_crate_without_falling_back_to_main() {
        todo!()
    }

    #[test]
    fn test_source_reads_integration_and_bin_submodules_strictly() {
        todo!()
    }

    #[test]
    fn test_source_in_reads_modified_and_deleted_nested_files_without_stale_fallback() {
        todo!()
    }
}
