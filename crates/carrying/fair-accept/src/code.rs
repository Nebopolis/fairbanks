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
    let (package, path) = item.rust_path()?;
    Some(ItemPath {
        krate: PathBuf::from(package.path_text()),
        path,
    })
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
    let mut hashes = ItemHashes::new();
    for item in items {
        let Some(package) = package_dir(&item.krate) else {
            continue;
        };
        if let Some(found) = code.item_at(&package, &item.path)? {
            hashes.insert(item.clone(), found.hash().word().to_string());
        }
    }
    Ok(hashes)
}

/// The source file of `code` that defines `item`; none where `code` holds no such item.
///
/// # Errors
/// A file an item's path may name is there and does not read.
pub fn item_file(code: &CodeFiles, item: &ItemPath) -> Result<Option<RepoPath>, Unreadable> {
    let Some(package) = package_dir(&item.krate) else {
        return Ok(None);
    };
    let found = code.item_at(&package, &item.path)?;
    Ok(found
        .and_then(|found| found.key())
        .map(|key| key.path().clone()))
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
    let mut public = BTreeSet::new();
    let Some(package) = package_dir(krate).and_then(|dir| surface.package(&dir)) else {
        return Ok(public);
    };
    for export in &package.exports {
        let Named::Item(key) = &export.named else {
            continue;
        };
        let Some(file) = code.read(key.path())? else {
            continue;
        };
        let found = file.item(&ItemName::from(key.symbol().clone()));
        public.extend(found.as_ref().and_then(item_path));
    }
    Ok(public)
}

/// The exact Rust source of the test item `test` in `code`, including outer attributes; for
/// [`TestTarget::CompileFail`], the combined text of `tests/compile_fail/<name>/rejected.rs` and
/// `permitted.rs`; `None` where no matching item or compile-fail fixture is found.
///
/// # Errors
/// A file the test's target may name is present and does not read.
pub fn test_source(code: &CodeFiles, test: &TestId) -> Result<Option<String>, Unreadable> {
    let Some(package) = package_dir(&test.krate) else {
        return Ok(None);
    };
    if test.target == TestTarget::CompileFail {
        return compile_fail_source(code.files(), &package, &test.name);
    }
    let candidates: Vec<String> = match &test.target {
        TestTarget::Lib => vec!["src/lib.rs".to_owned()],
        TestTarget::Test(file) => {
            vec![format!("tests/{file}.rs"), format!("tests/{file}/main.rs")]
        }
        TestTarget::Bin(name) => bin_root_candidates(code.files(), &package, name)?,
        TestTarget::CompileFail => unreachable!(),
    };
    let Some(root) = active_root(code, &package, &candidates)? else {
        return Ok(None);
    };
    let found = code.item_at_root(&package, &root, &test.name)?;
    Ok(found
        .and_then(|item| item.code())
        .map(|item| item.written().to_owned()))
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
    let Some(package) = package_dir(&test.krate) else {
        return Ok(None);
    };
    if test.target == TestTarget::CompileFail {
        return compile_fail_source(files, &package, &test.name);
    }
    let candidates: Vec<String> = match &test.target {
        TestTarget::Lib => vec!["src/lib.rs".to_owned()],
        TestTarget::Test(file) => {
            vec![format!("tests/{file}.rs"), format!("tests/{file}/main.rs")]
        }
        TestTarget::Bin(name) => bin_root_candidates(files, &package, name)?,
        TestTarget::CompileFail => unreachable!(),
    };
    let mut found_root = None;
    for candidate in &candidates {
        let Ok(rel) = candidate.parse::<RepoPath>() else {
            continue;
        };
        if let Some(read) = code.read_in(&package.join(&rel), files)? {
            found_root = Some((rel, read));
            break;
        }
    }
    let Some((root, mut current)) = found_root else {
        return Ok(None);
    };
    let mut dir: Option<String> = root.as_str().rsplit_once('/').map(|(d, _)| d.to_owned());
    let steps: Vec<&str> = (test.name.split("::"))
        .take_while(|step| {
            !step.is_empty() && step.chars().all(|c| c.is_alphanumeric() || c == '_')
        })
        .collect();
    let mut at = 0usize;
    loop {
        if at < steps.len()
            && let Some(items) = current.items()
        {
            let matched = (1..=(steps.len() - at)).find_map(|len| {
                test.name.splitn(at + len + 1, "::").nth(at + len)?;
                let sym = steps[at..at + len].join("::").parse::<Symbol>().ok()?;
                items
                    .declared()
                    .any(|item| {
                        item.kind() == ItemKind::MODULE
                            && item.written().trim_end().ends_with(';')
                            && item.symbol() == Some(&sym)
                    })
                    .then_some(len)
            });
            if let Some(len) = matched {
                let under = steps[at..at + len].join("/");
                let next_dir = match &dir {
                    Some(base) => format!("{base}/{under}"),
                    None => under,
                };
                let mut next_read = None;
                for file in [format!("{next_dir}.rs"), format!("{next_dir}/mod.rs")] {
                    let Ok(rel) = file.parse::<RepoPath>() else {
                        continue;
                    };
                    if let Some(read) = code.read_in(&package.join(&rel), files)? {
                        next_read = Some(read);
                        break;
                    }
                }
                if let Some(read) = next_read {
                    current = read;
                    dir = Some(next_dir);
                    at += len;
                    continue;
                }
            }
        }
        let Some(rest) = test.name.splitn(at + 1, "::").nth(at) else {
            return Ok(None);
        };
        let Ok(symbol) = rest.parse::<Symbol>() else {
            return Ok(None);
        };
        return Ok(current
            .item(&ItemName::from(symbol))
            .and_then(|item| item.code())
            .map(|item| item.written().to_owned()));
    }
}

/// Reads `tests/compile_fail/<name>/rejected.rs` and `permitted.rs` into one deterministic text
/// blob so compile-fail checks participate in placement diffs and suite digests.
fn compile_fail_source(
    files: &dyn Files,
    package: &RepoDir,
    name: &str,
) -> Result<Option<String>, Unreadable> {
    let mut out = String::new();
    let mut found_any = false;
    for part in ["rejected.rs", "permitted.rs"] {
        let Ok(rel) = format!("tests/compile_fail/{name}/{part}").parse::<RepoPath>() else {
            return Ok(None);
        };
        let path = package.join(&rel);
        if let Some(fair_code::SourceText(text)) = files
            .read_as::<fair_code::SourceText>(&path)?
            .present()
            .ok()
            .flatten()
        {
            found_any = true;
            out.push_str("// === ");
            out.push_str(part);
            out.push_str(" ===\n");
            out.push_str(&text);
            if !text.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    Ok(found_any.then_some(out))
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
    let manifest_path = package.join(&fair_base::fixed!(RepoPath, "Cargo.toml"));
    let manifest = files
        .read_as::<Toml<PackageManifest>>(&manifest_path)?
        .present()
        .ok()
        .flatten()
        .map(|Toml(doc)| doc);

    if let Some(doc) = &manifest
        && let Some(explicit) = doc.bin.iter().find(|b| b.name.as_deref() == Some(name))
    {
        if let Some(path) = &explicit.path {
            return Ok(vec![path.clone()]);
        }
        return Ok(vec![
            format!("src/bin/{name}.rs"),
            format!("src/bin/{name}/main.rs"),
            "src/main.rs".to_owned(),
        ]);
    }

    let mut candidates = vec![
        format!("src/bin/{name}.rs"),
        format!("src/bin/{name}/main.rs"),
    ];
    let is_default_bin = manifest
        .as_ref()
        .and_then(|doc| doc.package.as_ref())
        .is_some_and(|pkg| pkg.name == name);
    if is_default_bin {
        candidates.push("src/main.rs".to_owned());
    }
    Ok(candidates)
}

/// The first candidate root file that exists in `package`, so target resolution stays within one
/// Cargo target root and never falls through to another target such as `src/main.rs`.
fn active_root(
    code: &CodeFiles,
    package: &RepoDir,
    candidates: &[String],
) -> Result<Option<RepoPath>, Unreadable> {
    for candidate in candidates {
        let Ok(rel) = candidate.parse::<RepoPath>() else {
            continue;
        };
        if code.read(&package.join(&rel))?.is_some() {
            return Ok(Some(rel));
        }
    }
    Ok(None)
}

/// The package folder `krate` names, the repository's top for an empty or `.` path.
fn package_dir(krate: &Path) -> Option<RepoDir> {
    let krate = crate::copy::below(krate)?;
    if krate.as_os_str().is_empty() {
        return Some(RepoDir::TOP);
    }
    let path = Spelt::<RepoPath>::of_os(krate.as_os_str()).ok()?;
    RepoDir::named(path.as_str())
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
        let files: BTreeMap<RepoPath, String> = entries
            .iter()
            .map(|(at, text)| (at.parse().expect("valid repo path"), (*text).to_owned()))
            .collect();
        #[expect(
            clippy::disallowed_methods,
            reason = "the test owns the revision it reads"
        )]
        CodeFiles::new(Arc::new(files))
    }

    fn sample_tree() -> CodeFiles {
        tree(&[
            (
                "Cargo.toml",
                "[package]\nname = \"root\"\nversion = \"0.1.0\"\n",
            ),
            (
                "src/lib.rs",
                "#[cfg(test)]\nmod tests {\n    #[test]\n    fn root_check() {}\n}\n",
            ),
            (
                "demo/Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
            ),
            (
                "demo/src/lib.rs",
                "pub fn one() -> u8 { 1 }\n\
                 #[cfg(test)]\n\
                 mod tests {\n\
                     #[test]\n\
                     fn checks_one() {\n\
                         assert_eq!(super::one(), 1);\n\
                     }\n\
                 }\n",
            ),
            (
                "demo/src/main.rs",
                "mod cli;\nfn main() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn main_only() {}\n}\n",
            ),
            (
                "demo/src/cli.rs",
                "#[cfg(test)]\nmod tests {\n    #[test]\n    fn cli_case() {}\n}\n",
            ),
            (
                "demo/src/bin/tool.rs",
                "fn main() {}\n#[cfg(test)]\n#[test]\nfn tool_case() {}\n",
            ),
            (
                "demo/tests/behavior.rs",
                "mod common;\n#[test]\nfn checks_public() {\n    assert_eq!(demo::one(), 1);\n}\n",
            ),
            ("demo/tests/common.rs", "#[test]\nfn shared_helper() {}\n"),
            (
                "demo/tests/suite/main.rs",
                "mod cases;\n#[test]\nfn suite_root() {}\n",
            ),
            (
                "demo/tests/suite/cases.rs",
                "#[test]\nfn nested_case() {}\n",
            ),
        ])
    }

    #[test]
    fn test_source_reads_lib_and_root_crate_without_falling_back_to_main() {
        let code = sample_tree();

        // Root crate addressed with `.` resolves cleanly.
        let dot_id = TestId {
            krate: PathBuf::from("."),
            target: TestTarget::Lib,
            name: "tests::root_check".to_owned(),
        };
        let dot_src = test_source(&code, &dot_id)
            .expect("reads root crate")
            .expect("finds root crate test");
        assert!(dot_src.contains("fn root_check()"), "{dot_src}");

        // Library target reads src/lib.rs and never falls back to src/main.rs.
        let lib_id = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Lib,
            name: "tests::checks_one".to_owned(),
        };
        let lib_src = test_source(&code, &lib_id)
            .expect("reads lib")
            .expect("finds inline test");
        assert!(
            lib_src.contains("assert_eq!(super::one(), 1);"),
            "{lib_src}"
        );

        let main_only_as_lib = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Lib,
            name: "tests::main_only".to_owned(),
        };
        assert!(
            test_source(&code, &main_only_as_lib)
                .expect("reads")
                .is_none()
        );

        // `src/lib.rs` does not declare `mod cli;`, so it must not leak `src/cli.rs` from `src/main.rs`.
        let cli_as_lib = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Lib,
            name: "cli::tests::cli_case".to_owned(),
        };
        assert!(test_source(&code, &cli_as_lib).expect("reads").is_none());
    }

    #[test]
    fn test_source_reads_integration_and_bin_submodules_strictly() {
        let code = sample_tree();

        // Single-file integration test resolves top-level submodules under `tests/`.
        let shared_id = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Test("behavior".to_owned()),
            name: "common::shared_helper".to_owned(),
        };
        let shared_src = test_source(&code, &shared_id)
            .expect("reads single-file integration submodule")
            .expect("finds tests/common.rs item");
        assert!(shared_src.contains("fn shared_helper()"), "{shared_src}");

        // Directory integration test resolves submodules under `tests/<file>/`.
        let nested_id = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Test("suite".to_owned()),
            name: "cases::nested_case".to_owned(),
        };
        let nested_src = test_source(&code, &nested_id)
            .expect("reads directory integration submodule")
            .expect("finds tests/suite/cases.rs item");
        assert!(nested_src.contains("fn nested_case()"), "{nested_src}");

        // Default bin resolves submodules under `src/`.
        let default_bin = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Bin("demo".to_owned()),
            name: "cli::tests::cli_case".to_owned(),
        };
        let cli_src = test_source(&code, &default_bin)
            .expect("reads default bin submodule")
            .expect("finds src/cli.rs item");
        assert!(cli_src.contains("fn cli_case()"), "{cli_src}");

        // Explicit `src/bin/tool.rs` does not fall through to `src/main.rs` on a miss.
        let tool_miss = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Bin("tool".to_owned()),
            name: "tests::main_only".to_owned(),
        };
        assert!(test_source(&code, &tool_miss).expect("reads").is_none());

        // Missing bin target whose name is not the package name must not fall back to `src/main.rs`.
        let unknown_bin = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Bin("nonexistent".to_owned()),
            name: "tests::main_only".to_owned(),
        };
        assert!(test_source(&code, &unknown_bin).expect("reads").is_none());
    }

    #[test]
    fn test_source_in_reads_modified_and_deleted_nested_files_without_stale_fallback() {
        let base = sample_tree();
        let mut offered: BTreeMap<RepoPath, String> = [
            (
                "demo/Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
            ),
            (
                "demo/src/lib.rs",
                "mod sub;\npub fn one() -> u8 { 1 }\n",
            ),
            (
                "demo/src/sub.rs",
                "#[cfg(test)]\nmod tests {\n    #[test]\n    fn updated_case() { assert_eq!(2, 2); }\n}\n",
            ),
            (
                "demo/tests/suite/main.rs",
                "mod cases;\n",
            ),
            // `nested_case` deleted from `demo/tests/suite/cases.rs`!
            ("demo/tests/suite/cases.rs", "// empty\n"),
        ]
        .into_iter()
        .map(|(at, text)| (at.parse().expect("valid repo path"), text.to_owned()))
        .collect();

        let new_sub = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Lib,
            name: "sub::tests::updated_case".to_owned(),
        };
        let src = test_source_in(&base, &offered, &new_sub)
            .expect("reads offered")
            .expect("finds nested test in offered");
        assert!(src.contains("assert_eq!(2, 2);"), "{src}");

        let deleted_nested = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::Test("suite".to_owned()),
            name: "cases::nested_case".to_owned(),
        };
        assert!(
            test_source_in(&base, &offered, &deleted_nested)
                .expect("reads offered")
                .is_none(),
            "deleted test must not fall back to pre-task base tree"
        );

        // Removing the file altogether also returns None.
        offered.remove(&"demo/src/sub.rs".parse::<RepoPath>().unwrap());
        assert!(
            test_source_in(&base, &offered, &new_sub)
                .expect("reads")
                .is_none()
        );

        // Compile-fail fixtures read both rejected.rs and permitted.rs.
        offered.insert(
            "demo/tests/compile_fail/priv_field/rejected.rs"
                .parse()
                .unwrap(),
            "// expect-error: private\nfn main() {}\n".to_owned(),
        );
        offered.insert(
            "demo/tests/compile_fail/priv_field/permitted.rs"
                .parse()
                .unwrap(),
            "fn main() {}\n".to_owned(),
        );
        let cf = TestId {
            krate: PathBuf::from("demo"),
            target: TestTarget::CompileFail,
            name: "priv_field".to_owned(),
        };
        let cf_src = test_source_in(&base, &offered, &cf)
            .expect("reads compile_fail")
            .expect("finds compile_fail");
        assert!(cf_src.contains("expect-error: private"), "{cf_src}");
        assert!(cf_src.contains("permitted.rs"), "{cf_src}");
    }
}
