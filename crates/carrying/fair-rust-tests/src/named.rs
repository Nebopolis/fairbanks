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
    let files = reading.files();
    let integration = rust_files_under(files, dir, &fair_base::fixed!(RepoDir, "tests"))?;
    let mut tests = Vec::new();
    for path in &integration {
        match reading.read(path) {
            Ok(read) => tests.extend(read.and_then(ReadFile::items).map(|items| (path, items))),
            Err(why) if why.file().is_some() => {}
            Err(why) => return Err(why.into()),
        }
    }
    let root: Vec<RepoPath> = rust_files_under(files, dir, &fair_base::fixed!(RepoDir, "src"))?
        .into_iter()
        .chain(integration.iter().cloned())
        .collect();
    named_by(reading, &root, &tests, items)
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
    let index = CodeLanguage::RUST.index(reading, root)?;
    let paths: BTreeSet<&RepoPath> = tests.iter().map(|&(path, _)| path).collect();
    let keys: Vec<ItemKey> = (tests.iter())
        .flat_map(|&(path, file)| file.every().map(move |item| (path, item)))
        .filter(|(_, item)| item.test())
        .filter_map(|(path, item)| Some(ItemKey::new(path.clone(), item.symbol()?.clone())))
        .collect();
    let called: BTreeSet<&str> = (keys.iter())
        .flat_map(|test| index.unresolved_calls(test))
        .collect();
    let is_test =
        |key: &ItemKey| paths.contains(key.path()) && reading.item(key).is_some_and(CodeItem::test);
    Ok((items.iter())
        .filter(|key| {
            let method = reading
                .item(key)
                .filter(|item| item.kind() == ItemKind::METHOD);
            let called = method
                .and_then(CodeItem::name)
                .is_some_and(|name| called.contains(name.to_string().as_str()));
            called || index.referring_items(key).any(is_test)
        })
        .collect())
}

/// Lists all `.rs` files `files` holds under `<code_dir>/<subdir>/`.
fn rust_files_under(
    files: &dyn Files,
    code_dir: &RepoDir,
    subdir: &RepoDir,
) -> Result<Vec<RepoPath>, LayerError> {
    let mut paths: Vec<RepoPath> = (files.paths(&code_dir.below(subdir))?)
        .into_iter()
        .collect();
    paths.retain(|path| path.extension().is_some_and(|ext| ext == "rs"));
    Ok(paths)
}
