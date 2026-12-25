//! The design tool over a design on disk: an edit follows every name it
//! changes and keeps the keys, and the tile brief restates what a node reads
//! and rests on.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use fair_form::{Format as _, Whole};
use fair_host::{DesignTool, Jobs};
use fair_os::{Disk, Scratch, WholeFile as _};
use fair_protocol::Hosts as _;

const JOBS: &str = "# fair\nrecord pool { held: int, most: int }\nconst quota: int = ? ∈ 1 .. 10\nfn spare(p: pool) → int = p.most - p.held\nfn full(p: pool) = spare(p) > quota\nrule r_spare must then ∀ p ∈ pool · spare(p) ≥ 0\n";

/// The jobs of a runtime that starts nothing, with no target, so the tool reads the design over the engine's kinds and no target adds any.
fn jobs() -> Jobs {
    todo!()
}

/// A design folder holding `jobs/x.fair` in its stored spelling and the ids
/// table fmt mints, in a scratch directory.
fn design() -> Scratch {
    todo!()
}

/// The text of `bytes`, which the tool printed, as the test compares it.
fn text(bytes: &[u8]) -> String {
    todo!()
}

/// The text of the file at `path`, which the tool wrote.
fn written(path: &Path) -> String {
    todo!()
}

/// What the tool prints for `op` and `words` over `dir`, and whether it answered.
fn tool(dir: &Path, op: &str, words: &[&str]) -> (bool, String) {
    todo!()
}

/// The key `show` heads the node `name` with.
fn key(dir: &Path, name: &str) -> String {
    todo!()
}

#[test]
fn a_rename_rewrites_every_name_and_the_node_keeps_its_key() {
    todo!()
}

#[test]
fn a_reach_or_a_compare_of_an_edit_that_is_refused_does_not_pass() {
    todo!()
}

#[test]
fn resolving_a_hole_const_inlines_its_value_and_removes_it() {
    todo!()
}

#[test]
fn the_tile_restates_what_a_node_calls_the_rules_about_it_and_what_it_rests_on() {
    todo!()
}

#[test]
fn settle_pairs_and_mints_rows_for_doubted_nodes_over_the_cli() {
    todo!()
}

/// Makes `dir` the top of an empty repository.
fn repository(dir: &Path) {
    todo!()
}

/// A session's check reads the project it stands in below its host's top, which a checkout of its own under the top is not.
#[test]
fn a_check_below_the_top_reads_the_project_that_holds_the_folder() {
    todo!()
}
