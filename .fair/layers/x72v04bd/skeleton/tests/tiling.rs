//! End-to-end tests for BP-4 (`skeleton` `places` consolidation with zero `module_map` wake cycle)
//! and BP-5 (coupling-aware hierarchical `ROOM = 8` tiling for 16-module and 30-module crates,
//! plus byte-for-byte determinism) driven through the real `fair-target-code` + `fair-carry` +
//! `fair-schedule` + `fair-tiles` stack via `TestHost`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{FakeBackend, Plain as _, Shows as _, Spelled as _, TestHost};
use fair_agent::SessionId;
use fair_os::Disk;
use fair_project::{StatedTie, StatedTies};
use fair_protocol::calls;
use fair_protocol::{Caller, Service};
use fair_ties::{CodeRole, TieRole};

const MANIFEST: &str =
    "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n";

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        todo!()
    }

    fn git(&self, args: &[&str]) -> String {
        todo!()
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        todo!()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        todo!()
    }
}

/// Extracts every file listed as a writable bodies unit (`- `<path>`, from its copy ...`) from a brief.
fn bodies_files_from_brief(brief: &str) -> Vec<String> {
    todo!()
}

/// Drives a forced `bodies` run over an already-adopted crate and returns every `bodies` tile in
/// execution order as `(tile_key, files_in_tile)`.
fn collect_bodies_tiles(name: &str, files: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
    todo!()
}

/// Builds a 16-module crate matching `fair-ties`'s directory and import structure.
fn fair_ties_16_module_files() -> Vec<(&'static str, &'static str)> {
    todo!()
}

#[test]
fn fair_ties_shaped_16_module_crate_cuts_into_multiple_bodies_tiles_keeping_core_together() {
    todo!()
}

fn thirty_module_files() -> Vec<(String, String)> {
    todo!()
}

#[test]
fn thirty_module_crate_with_twelve_module_submodule_cuts_within_room_deterministically() {
    todo!()
}

fn active_workers(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Vec<(SessionId, PathBuf)> {
    todo!()
}

fn drive_relocation_skeleton(host: &TestHost, repo: &Repo, backend: &FakeBackend) -> bool {
    todo!()
}

fn drive_relocation_bodies(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    todo!()
}

#[test]
fn real_code_target_skeleton_relocation_wakes_bodies_with_zero_module_map_cycle() {
    todo!()
}

fn drain_forced_bodies(host: &TestHost) -> Vec<(String, Vec<String>)> {
    todo!()
}

#[test]
fn standing_tiles_survive_sibling_import_change_that_shifts_cluster_min_leaf() {
    todo!()
}

fn setup_empty_bodies_repo() -> (Repo, String, String) {
    todo!()
}

fn drive_empty_temp_skeleton(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    deliv: &str,
    lib_src: &str,
) -> bool {
    todo!()
}

#[test]
fn skeleton_emptying_waiting_bodies_module_skips_empty_bodies_worker() {
    todo!()
}

/// Submits any open `comments` tasks without changing code tokens so host tiling tests settle.
fn drive_comments(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    todo!()
}
