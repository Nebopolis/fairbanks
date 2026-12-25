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
        todo!()
    }
}

impl Print for Source {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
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
    todo!()
}

/// Whether `workspace`'s cargo has clippy, absent or, where the probe gave no answer, not known.
fn probe_clippy(workspace: Workspace<'_>) -> Result<(), Unmeasured> {
    todo!()
}

/// Walks `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, and ancestor
/// `[workspace.dependencies]` starting from `seeds` to collect every local path-dependency crate
/// inside `workspace`.
fn collect_workspace_crates(workspace: &Path, seeds: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    todo!()
}

fn ancestor_workspace_deps(workspace: &Path, start: &Path) -> BTreeMap<String, (PathBuf, String)> {
    todo!()
}

fn read_manifest(path: &Path) -> Option<ManifestDeps> {
    todo!()
}

fn resolve_under(workspace: &Path, base: &Path, rel: &str) -> Option<PathBuf> {
    todo!()
}

/// Downgrades non-`unsafe_code` `forbid` entries to `deny` inside `[lints.*]` /
/// `[workspace.lints.*]` of scratch manifests so integration tests still fail them under
/// `-D warnings` while stubbed `src/` roots can `#![allow(...)]` them without hitting `E0453`.
fn relax_scratch_manifests(
    workspace: &ScratchWorkspace,
    crates: &BTreeSet<PathBuf>,
) -> Result<(), String> {
    todo!()
}

fn downgrade_manifest_forbids(text: &str) -> String {
    todo!()
}

/// Relaxes crate-root and submodule `#![warn(...)]` / `#![deny(...)]` / `#![forbid(...)]`
/// attributes (preserving `unsafe_code`) inside the disposable scratch copy's `src/` and build
/// script, and inserts `STUB_SRC_ALLOW` at each crate root (`lib`, `main`, `src/bin/*`, explicit
/// `[[bin]]`, and `build.rs`) so clippy reaches integration test targets while bodies are stubs.
fn suppress_stub_src_lints(workspace: &ScratchWorkspace, krate: &Path) -> Result<(), String> {
    todo!()
}

fn discover_bin_roots(bin_dir: &Path, roots: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    todo!()
}

fn collect_rs_files(dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    todo!()
}

/// Rewrites code-level `#![warn(...)]`, `#![deny(...)]`, and `#![forbid(...)]` inner attributes
/// outside comments and literals so non-`unsafe_code` lints become `#![allow(...)]`, and prepends
/// `STUB_SRC_ALLOW` after any BOM or shebang when `prepend_allow` is true.
fn relax_stub_source(src: &str, prepend_allow: bool) -> String {
    todo!()
}

fn try_relax_inner_attr(src: &str, start: usize) -> Option<(usize, String)> {
    todo!()
}

/// Removes `//` line comments and nested `/* ... */` block comments from a lint-attribute item
/// while preserving string/char literals untouched.
fn strip_comments(input: &str) -> String {
    todo!()
}

fn split_top_level_commas(input: &str) -> Vec<&str> {
    todo!()
}

/// Advances past a line comment, nested block comment, char literal, string literal, or raw
/// string literal starting at `i`.
fn skip_non_code(src: &str, i: &mut usize) -> bool {
    todo!()
}

fn skip_raw_string(bytes: &[u8], i: &mut usize) -> bool {
    todo!()
}

fn lint_test_target(
    workspace: &ScratchWorkspace,
    krate: &Path,
    test_file: &str,
) -> Result<(), String> {
    todo!()
}

fn wait(command: Command, bound: Duration) -> Result<End, String> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::{downgrade_manifest_forbids, relax_stub_source};

    #[test]
    fn relax_stub_source_preserves_literals_comments_and_unsafe_code_forbid() {
        todo!()
    }

    #[test]
    fn downgrade_manifest_forbids_keeps_unsafe_code_and_non_lint_sections() {
        todo!()
    }
}
