//! Which of a Rust crate's items its integration tests name, read from its code.

use std::collections::BTreeSet;

use fair_base::{Files, RepoDir, RepoPath};
use fair_code::{CodeFiles, CodeItem, CodeItems, CodeLanguage, ItemKey, ItemKind, ReadFile};
use fair_layer::LayerError;

/// Each of `items` that a test of the `tests/` of the crate at `dir` names in `reading`, by
/// [`named_by`]: those tests reach the crate only through its `pub` paths.
///
/// # Errors
/// A folder of the crate does not list.
pub fn named_outside<'k>(
    reading: &CodeFiles,
    dir: &RepoDir,
    items: &'k [ItemKey],
) -> Result<BTreeSet<&'k ItemKey>, LayerError> {
    todo!()
}

/// Each of `items` that the test code of `tests` names. Test code names an item when the code
/// index of the crate's files `root` in `reading` resolves one of its paths, or a call on a value,
/// to it, and names a method when it calls a method of that name on a value whose type the index
/// does not resolve. Test code is a test and each helper and import beside it.
fn named_by<'k>(
    reading: &CodeFiles,
    root: &[RepoPath],
    tests: &[(&RepoPath, &CodeItems)],
    items: &'k [ItemKey],
) -> Result<BTreeSet<&'k ItemKey>, LayerError> {
    todo!()
}

/// Lists all `.rs` files `files` holds under `<code_dir>/<subdir>/`.
fn rust_files_under(
    files: &dyn Files,
    code_dir: &RepoDir,
    subdir: &RepoDir,
) -> Result<Vec<RepoPath>, LayerError> {
    todo!()
}
