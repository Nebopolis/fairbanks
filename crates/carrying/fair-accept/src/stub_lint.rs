//! Pre-body integration-test linting (`cargo clippy --no-deps --test <file> -- -D warnings`)
//! against skeleton stubs in a disposable scratch workspace.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_form::{Fault, Format, Print, Printer, Raw, Toml};
use fair_os::{Disk, End, Processes, Run, Runner as _, WholeFile as _};
use serde::Deserialize;

use crate::copy::{ScratchWorkspace, Workspace};
use crate::evidence::{Unmeasured, probe_tool};
use crate::{TestId, TestTarget};

/// Upper bound on one pre-body clippy run.
const CLIPPY_BOUND: Duration = Duration::from_mins(20);

/// Inner allow header prepended to stubbed `src/` crate roots in a disposable scratch copy so
/// `cargo clippy --no-deps --test <file>` enforces workspace lints on the integration test without
/// aborting on skeleton stub lints (`dead_code`, `missing_docs`, `clippy::todo`, etc.).
const STUB_SRC_ALLOW: &str = "#![allow(warnings, clippy::all, clippy::pedantic, clippy::nursery, clippy::restriction, dead_code, unused, missing_docs, unreachable_pub, unnameable_types)]\n";

/// Maximum stderr lines returned from a failed pre-body clippy check so one send-back lists
/// every lint error cleanly without overflowing the brief.
const MAX_CLIPPY_LINES: usize = 60;

struct Source(String);

impl Format for Source {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Source, Fault> {
        Ok(Source(raw.text()?.to_owned()))
    }
}

impl Print for Source {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

#[derive(Default, Deserialize)]
struct ManifestDeps {
    package: Option<PackageTable>,
    lib: Option<LibTable>,
    #[serde(default)]
    bin: Vec<BinTable>,
    #[serde(default)]
    dependencies: BTreeMap<String, DepEntry>,
    #[serde(default, rename = "dev-dependencies")]
    dev_dependencies: BTreeMap<String, DepEntry>,
    #[serde(default, rename = "build-dependencies")]
    build_dependencies: BTreeMap<String, DepEntry>,
    workspace: Option<WorkspaceSection>,
}

#[derive(Default, Deserialize)]
struct PackageTable {
    build: Option<BuildField>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BuildField {
    Path(String),
    Flag(bool),
}

#[derive(Default, Deserialize)]
struct LibTable {
    path: Option<String>,
}

#[derive(Default, Deserialize)]
struct BinTable {
    path: Option<String>,
}

#[derive(Default, Deserialize)]
struct WorkspaceSection {
    #[serde(default)]
    dependencies: BTreeMap<String, DepEntry>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum DepEntry {
    Detailed {
        path: Option<String>,
        #[serde(default)]
        workspace: bool,
    },
    Version(#[expect(dead_code, reason = "serde variant catches plain version strings")] String),
}

/// Lints each distinct integration test target (`TestTarget::Test`) of `tests` under
/// `cargo clippy --no-deps -- -D warnings` in a scratch copy of `workspace`, suppressing lints
/// only inside stubbed `src/` crates (including transitive local path dependencies) so pre-body
/// integration tests cannot land with workspace clippy or doc errors.
pub(crate) fn lint_tests_on_stubs(workspace: Workspace<'_>, tests: &[TestId]) -> Vec<String> {
    let mut targets: BTreeSet<(&Path, &str)> = BTreeSet::new();
    for test in tests {
        if let TestTarget::Test(file) = &test.target {
            targets.insert((test.krate.as_path(), file.as_str()));
        }
    }
    if targets.is_empty() {
        return Vec::new();
    }
    match probe_clippy(workspace) {
        Ok(()) => {}
        Err(Unmeasured::Absent { .. }) => return Vec::new(),
        Err(unread @ Unmeasured::Failed(_)) => return vec![unread.to_string()],
    }
    let top = Disk::real(workspace.top());
    let tested_crates: BTreeSet<PathBuf> =
        targets.iter().map(|(k, _)| (*k).to_path_buf()).collect();
    let all_crates = collect_workspace_crates(&top, &tested_crates);
    let copy = match ScratchWorkspace::new(workspace, &all_crates) {
        Ok(copy) => copy,
        Err(reason) => return vec![reason],
    };
    if let Err(reason) = relax_scratch_manifests(&copy, &all_crates) {
        return vec![reason];
    }
    for krate in &all_crates {
        if let Err(reason) = suppress_stub_src_lints(&copy, krate) {
            return vec![reason];
        }
    }
    let mut failures = Vec::new();
    for (krate, file) in targets {
        if let Err(reason) = lint_test_target(&copy, krate, file) {
            failures.push(reason);
        }
    }
    failures
}

/// Whether `workspace`'s cargo has clippy, absent or, where the probe gave no answer, not known.
fn probe_clippy(workspace: Workspace<'_>) -> Result<(), Unmeasured> {
    probe_tool(
        (&Processes, workspace.env()),
        "cargo-clippy",
        &["clippy", "--version"],
        "rustup component add clippy",
    )
}

/// Walks `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, and ancestor
/// `[workspace.dependencies]` starting from `seeds` to collect every local path-dependency crate
/// inside `workspace`.
fn collect_workspace_crates(workspace: &Path, seeds: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let mut visited = BTreeSet::new();
    let mut queue: Vec<PathBuf> = seeds.iter().cloned().collect();
    while let Some(krate) = queue.pop() {
        let Some(norm) = crate::copy::below(&krate) else {
            continue;
        };
        let key = if norm.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            norm
        };
        if !visited.insert(key.clone()) {
            continue;
        }
        let crate_dir = workspace.join(&key);
        let Some(manifest) = read_manifest(&crate_dir.join("Cargo.toml")) else {
            continue;
        };
        let ws_deps = ancestor_workspace_deps(workspace, &crate_dir);
        for (dep_name, entry) in manifest
            .dependencies
            .iter()
            .chain(&manifest.dev_dependencies)
            .chain(&manifest.build_dependencies)
        {
            let DepEntry::Detailed {
                path,
                workspace: is_ws,
            } = entry
            else {
                continue;
            };
            let resolved = if let Some(rel) = path {
                resolve_under(workspace, &crate_dir, rel)
            } else if *is_ws {
                ws_deps
                    .get(dep_name)
                    .and_then(|(ws_dir, rel)| resolve_under(workspace, ws_dir, rel))
            } else {
                None
            };
            if let Some(dep_krate) = resolved {
                queue.push(dep_krate);
            }
        }
    }
    visited
}

fn ancestor_workspace_deps(workspace: &Path, start: &Path) -> BTreeMap<String, (PathBuf, String)> {
    let mut out = BTreeMap::new();
    let mut cur = start;
    loop {
        if let Some(manifest) = read_manifest(&cur.join("Cargo.toml"))
            && let Some(ws) = manifest.workspace
        {
            for (name, entry) in ws.dependencies {
                if let DepEntry::Detailed {
                    path: Some(rel), ..
                } = entry
                {
                    out.entry(name).or_insert_with(|| (cur.to_path_buf(), rel));
                }
            }
        }
        if cur == workspace {
            break;
        }
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent;
    }
    out
}

fn read_manifest(path: &Path) -> Option<ManifestDeps> {
    Disk::read::<Toml<ManifestDeps>>(path)
        .ok()?
        .present()
        .ok()?
        .map(|Toml(doc)| doc)
}

fn resolve_under(workspace: &Path, base: &Path, rel: &str) -> Option<PathBuf> {
    let raw = base.join(rel);
    let mut joined = Vec::new();
    for comp in raw.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                joined.pop()?;
            }
            other => joined.push(other),
        }
    }
    let normalized: PathBuf = joined.iter().collect();
    let stripped = normalized.strip_prefix(workspace).ok()?;
    if stripped.as_os_str().is_empty() {
        Some(PathBuf::from("."))
    } else {
        Some(stripped.to_path_buf())
    }
}

/// Downgrades non-`unsafe_code` `forbid` entries to `deny` inside `[lints.*]` /
/// `[workspace.lints.*]` of scratch manifests so integration tests still fail them under
/// `-D warnings` while stubbed `src/` roots can `#![allow(...)]` them without hitting `E0453`.
fn relax_scratch_manifests(
    workspace: &ScratchWorkspace,
    crates: &BTreeSet<PathBuf>,
) -> Result<(), String> {
    let mut manifests = BTreeSet::new();
    let root = workspace.root();
    for krate in crates {
        let mut cur = root.join(krate);
        loop {
            let candidate = cur.join("Cargo.toml");
            if Disk::is_file(&candidate) {
                manifests.insert(candidate);
            }
            if cur == root {
                break;
            }
            let Some(parent) = cur.parent() else {
                break;
            };
            cur = parent.to_path_buf();
        }
    }
    for path in manifests {
        let Some(Source(text)) = Disk::read::<Source>(&path)
            .map_err(|err| err.to_string())?
            .present()
            .map_err(|err| err.to_string())?
        else {
            continue;
        };
        let relaxed = downgrade_manifest_forbids(&text);
        if relaxed != text {
            path.write_whole(&Source(relaxed))
                .map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

fn downgrade_manifest_forbids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_lints = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") {
            let header = trimmed
                .trim_start_matches('[')
                .split(']')
                .next()
                .map_or("", str::trim);
            in_lints = matches!(
                header,
                "lints.rust" | "lints.clippy" | "workspace.lints.rust" | "workspace.lints.clippy"
            );
            out.push_str(line);
            continue;
        }
        if in_lints
            && !trimmed.starts_with('#')
            && let Some((key, _)) = trimmed.split_once('=')
            && key.trim() != "unsafe_code"
            && line.contains("\"forbid\"")
        {
            out.push_str(&line.replace("\"forbid\"", "\"deny\""));
            continue;
        }
        out.push_str(line);
    }
    out
}

/// Relaxes crate-root and submodule `#![warn(...)]` / `#![deny(...)]` / `#![forbid(...)]`
/// attributes (preserving `unsafe_code`) inside the disposable scratch copy's `src/` and build
/// script, and inserts `STUB_SRC_ALLOW` at each crate root (`lib`, `main`, `src/bin/*`, explicit
/// `[[bin]]`, and `build.rs`) so clippy reaches integration test targets while bodies are stubs.
fn suppress_stub_src_lints(workspace: &ScratchWorkspace, krate: &Path) -> Result<(), String> {
    let crate_dir = workspace.root().join(krate);
    let mut roots = BTreeSet::from([PathBuf::from("src/lib.rs"), PathBuf::from("src/main.rs")]);
    let mut build_disabled = false;
    if let Some(manifest) = read_manifest(&crate_dir.join("Cargo.toml")) {
        if let Some(lib_path) = manifest.lib.and_then(|l| l.path) {
            roots.insert(PathBuf::from(lib_path));
        }
        for bin in manifest.bin {
            if let Some(bin_path) = bin.path {
                roots.insert(PathBuf::from(bin_path));
            }
        }
        match manifest.package.and_then(|p| p.build) {
            Some(BuildField::Path(build_path)) => {
                roots.insert(PathBuf::from(build_path));
            }
            Some(BuildField::Flag(false)) => build_disabled = true,
            _ => {}
        }
    }
    if !build_disabled {
        roots.insert(PathBuf::from("build.rs"));
    }
    discover_bin_roots(&crate_dir.join("src/bin"), &mut roots)?;
    let mut rs_files = BTreeSet::new();
    for root in &roots {
        let full = crate_dir.join(root);
        if Disk::is_file(&full) {
            rs_files.insert(full);
        }
    }
    collect_rs_files(&crate_dir.join("src"), &mut rs_files)?;
    let root_paths: BTreeSet<PathBuf> = roots.iter().map(|r| crate_dir.join(r)).collect();
    for path in rs_files {
        let Some(Source(text)) = Disk::read::<Source>(&path)
            .map_err(|err| err.to_string())?
            .present()
            .map_err(|err| err.to_string())?
        else {
            continue;
        };
        let is_root = root_paths.contains(&path);
        let patched = relax_stub_source(&text, is_root);
        if patched != text {
            path.write_whole(&Source(patched))
                .map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

fn discover_bin_roots(bin_dir: &Path, roots: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if !Disk::is_folder(bin_dir) {
        return Ok(());
    }
    let Some(entries) = Disk::list(bin_dir).map_err(|err| err.to_string())? else {
        return Ok(());
    };
    for entry in entries {
        let path = entry.path();
        if Disk::is_folder(path) {
            let main_rs = path.join("main.rs");
            if Disk::is_file(&main_rs) {
                roots.insert(Path::new("src/bin").join(entry.name()).join("main.rs"));
            }
        } else if path.extension() == Some("rs".as_ref()) {
            roots.insert(Path::new("src/bin").join(entry.name()));
        }
    }
    Ok(())
}

fn collect_rs_files(dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if !Disk::is_folder(dir) {
        return Ok(());
    }
    let Some(entries) = Disk::list(dir).map_err(|err| err.to_string())? else {
        return Ok(());
    };
    for entry in entries {
        let path = entry.path();
        if Disk::is_folder(path) {
            collect_rs_files(path, out)?;
        } else if path.extension() == Some("rs".as_ref()) {
            out.insert(path.to_path_buf());
        }
    }
    Ok(())
}

/// Rewrites code-level `#![warn(...)]`, `#![deny(...)]`, and `#![forbid(...)]` inner attributes
/// outside comments and literals so non-`unsafe_code` lints become `#![allow(...)]`, and prepends
/// `STUB_SRC_ALLOW` after any BOM or shebang when `prepend_allow` is true.
fn relax_stub_source(src: &str, prepend_allow: bool) -> String {
    let mut out = String::with_capacity(src.len() + STUB_SRC_ALLOW.len());
    let mut i = 0usize;
    if src.starts_with('\u{feff}') {
        out.push('\u{feff}');
        i = '\u{feff}'.len_utf8();
    }
    if src[i..].starts_with("#!") && !src[i..].starts_with("#![") {
        let end = src[i..].find('\n').map_or(src.len(), |n| i + n + 1);
        out.push_str(&src[i..end]);
        i = end;
    }
    if prepend_allow {
        out.push_str(STUB_SRC_ALLOW);
    }
    let bytes = src.as_bytes();
    while i < bytes.len() {
        let start = i;
        if skip_non_code(src, &mut i) {
            out.push_str(&src[start..i]);
            continue;
        }
        if let Some((end, replacement)) = try_relax_inner_attr(src, i) {
            out.push_str(&replacement);
            i = end;
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn try_relax_inner_attr(src: &str, start: usize) -> Option<(usize, String)> {
    let rest = src.get(start..)?.strip_prefix("#!")?;
    let mut pos = start + 2;
    pos += rest.len() - rest.trim_start().len();
    if src.as_bytes().get(pos) != Some(&b'[') {
        return None;
    }
    let mut cursor = pos + 1;
    let bytes = src.as_bytes();
    let mut depth = 1usize;
    while cursor < bytes.len() && depth > 0 {
        if skip_non_code(src, &mut cursor) {
            continue;
        }
        match bytes[cursor] {
            b'[' => depth += 1,
            b']' => depth -= 1,
            _ => {}
        }
        cursor += 1;
    }
    if depth != 0 {
        return None;
    }
    let inner = src[pos + 1..cursor - 1].trim();
    let (level, body) = if let Some(b) = inner.strip_prefix("deny") {
        ("deny", b.trim_start())
    } else if let Some(b) = inner.strip_prefix("warn") {
        ("warn", b.trim_start())
    } else {
        let b = inner.strip_prefix("forbid")?;
        ("forbid", b.trim_start())
    };
    let args = body.strip_prefix('(')?.strip_suffix(')')?;
    let mut kept_unsafe = false;
    let mut allowed = Vec::new();
    for raw_item in split_top_level_commas(args) {
        let cleaned = strip_comments(raw_item);
        let item = cleaned.trim();
        if item.is_empty() {
            continue;
        }
        if item == "unsafe_code" {
            kept_unsafe = true;
        } else if !item.starts_with("reason") {
            allowed.push(item.to_owned());
        }
    }
    if allowed.is_empty() {
        return None;
    }
    let mut replacement = String::new();
    if kept_unsafe {
        let _ = write!(replacement, "#![{level}(unsafe_code)] ");
    }
    replacement.push_str("#![allow(");
    replacement.push_str(&allowed.join(", "));
    replacement.push_str(")]");
    Some((cursor, replacement))
}

/// Removes `//` line comments and nested `/* ... */` block comments from a lint-attribute item
/// while preserving string/char literals untouched.
fn strip_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'/' && matches!(bytes.get(i + 1), Some(b'/' | b'*')) {
            let _ = skip_non_code(input, &mut i);
            out.push(' ');
            continue;
        }
        let start = i;
        if skip_non_code(input, &mut i) {
            out.push_str(&input[start..i]);
            continue;
        }
        let ch = input[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn split_top_level_commas(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut i = 0usize;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if skip_non_code(input, &mut i) {
            continue;
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&input[start..]);
    parts
}

/// Advances past a line comment, nested block comment, char literal, string literal, or raw
/// string literal starting at `i`.
fn skip_non_code(src: &str, i: &mut usize) -> bool {
    let bytes = src.as_bytes();
    let Some(&b) = bytes.get(*i) else {
        return false;
    };
    if b == b'/' && bytes.get(*i + 1) == Some(&b'/') {
        *i += 2;
        while *i < bytes.len() && bytes[*i] != b'\n' {
            *i += 1;
        }
        return true;
    }
    if b == b'/' && bytes.get(*i + 1) == Some(&b'*') {
        *i += 2;
        let mut depth = 1usize;
        while *i < bytes.len() && depth > 0 {
            if bytes[*i] == b'/' && bytes.get(*i + 1) == Some(&b'*') {
                depth += 1;
                *i += 2;
            } else if bytes[*i] == b'*' && bytes.get(*i + 1) == Some(&b'/') {
                depth -= 1;
                *i += 2;
            } else {
                *i += 1;
            }
        }
        return true;
    }
    if b == b'\'' {
        let next = *i + 1;
        if bytes.get(next) == Some(&b'\\') {
            let mut j = next + 2;
            while j < bytes.len() && bytes[j] != b'\'' && bytes[j] != b'\n' {
                j += 1;
            }
            if bytes.get(j) == Some(&b'\'') {
                *i = j + 1;
                return true;
            }
        } else if let Some(ch) = src.get(next..).and_then(|s| s.chars().next()) {
            let after = next + ch.len_utf8();
            if bytes.get(after) == Some(&b'\'') {
                *i = after + 1;
                return true;
            }
        }
    }
    if b == b'"' {
        *i += 1;
        while *i < bytes.len() {
            if bytes[*i] == b'\\' {
                *i = (*i + 2).min(bytes.len());
            } else if bytes[*i] == b'"' {
                *i += 1;
                break;
            } else {
                *i += 1;
            }
        }
        return true;
    }
    (b == b'r' || (b == b'b' && bytes.get(*i + 1) == Some(&b'r'))) && skip_raw_string(bytes, i)
}

fn skip_raw_string(bytes: &[u8], i: &mut usize) -> bool {
    let mut j = *i + usize::from(bytes[*i] == b'b') + 1;
    let mut hashes = 0usize;
    while bytes.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j) != Some(&b'"') {
        return false;
    }
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"' {
            let close = j + 1;
            if bytes
                .get(close..close + hashes)
                .is_some_and(|s| s.iter().all(|&c| c == b'#'))
            {
                *i = close + hashes;
                return true;
            }
        }
        j += 1;
    }
    *i = bytes.len();
    true
}

fn lint_test_target(
    workspace: &ScratchWorkspace,
    krate: &Path,
    test_file: &str,
) -> Result<(), String> {
    let crate_dir = workspace.root().join(krate);
    let cache = workspace.cache_dir("target-clippy-stubs");
    let mut cmd = workspace.cargo();
    cmd.args(["clippy", "--offline", "--color=never", "--manifest-path"])
        .arg(crate_dir.join("Cargo.toml"))
        .args(["--no-deps", "--test", test_file, "--", "-D", "warnings"])
        .current_dir(&crate_dir)
        .env("CARGO_TARGET_DIR", &cache)
        .env("CARGO_BUILD_BUILD_DIR", &cache);
    let end = wait(cmd, CLIPPY_BOUND)?;
    if end.succeeded() {
        return Ok(());
    }
    if end.by().at_bound() {
        return Err(format!(
            "`{}` (`test:{test_file}`): clippy {}",
            krate.display(),
            end.by()
        ));
    }
    let stderr = end.printed().err().to_string();
    let diag: Vec<&str> = stderr
        .lines()
        .skip_while(|line| !line.starts_with("error"))
        .take(MAX_CLIPPY_LINES)
        .collect();
    let detail = if diag.is_empty() {
        format!("the build {}", end.by())
    } else {
        diag.join("\n")
    };
    Err(format!(
        "`{}` (`test:{test_file}`) failed clippy:\n{detail}",
        krate.display()
    ))
}

fn wait(command: Command, bound: Duration) -> Result<End, String> {
    Processes
        .wait(Run::new(command, bound))
        .map_err(|err| format!("cargo did not start: {err}"))
}

#[cfg(test)]
mod tests {
    use super::{downgrade_manifest_forbids, relax_stub_source};

    #[test]
    fn relax_stub_source_preserves_literals_comments_and_unsafe_code_forbid() {
        let src = "//! Module doc.\n\
                   #![forbid(\n    // safety\n    unsafe_code,\n    /* docs */ missing_docs,\n)]\n\
                   #![warn(missing_docs, clippy::pedantic)]\n\
                   #![ deny(\n    dead_code // trailing comment\n) ]\n\
                   const SAMPLE: &str = \"#![deny(dead_code)]\";\n\
                   const RAW: &str = r#\"#![forbid(missing_docs)]\"#;\n\
                   // #![deny(unused)]\n";
        let relaxed = relax_stub_source(src, true);
        assert!(relaxed.starts_with("#![allow(warnings,"), "{relaxed}");
        assert!(
            relaxed.contains("#![forbid(unsafe_code)] #![allow(missing_docs)]"),
            "{relaxed}"
        );
        assert!(
            relaxed.contains("#![allow(missing_docs, clippy::pedantic)]"),
            "{relaxed}"
        );
        assert!(relaxed.contains("#![allow(dead_code)]"), "{relaxed}");
        assert!(
            relaxed.contains("const SAMPLE: &str = \"#![deny(dead_code)]\";"),
            "{relaxed}"
        );
        assert!(
            relaxed.contains("const RAW: &str = r#\"#![forbid(missing_docs)]\"#;"),
            "{relaxed}"
        );
        assert!(relaxed.contains("// #![deny(unused)]"), "{relaxed}");
    }

    #[test]
    fn downgrade_manifest_forbids_keeps_unsafe_code_and_non_lint_sections() {
        let toml = "[package]\nname = \"demo\"\ndescription = \"forbid\"\n\
                    [lints.rust]\nunsafe_code = \"forbid\"\nmissing_docs = \"forbid\"\n\
                    [workspace.lints.clippy]\ntodo = { level = \"forbid\", priority = -1 }\n";
        let out = downgrade_manifest_forbids(toml);
        assert!(out.contains("description = \"forbid\""), "{out}");
        assert!(out.contains("unsafe_code = \"forbid\""), "{out}");
        assert!(out.contains("missing_docs = \"deny\""), "{out}");
        assert!(out.contains("level = \"deny\""), "{out}");
    }
}
