//! What a person's look at a node answers of the code it is tied to.

use super::{DesignFile, RepoPath, Story, ViewCommit};
use crate::answered::Answered;
use crate::same::nodes_said;
use fair_layer::HandEdit;
use fair_layer::engine::{EditBlobs, Made as _};
use fair_os::WholeFile as _;
use fair_ties::ConfirmedTable;

const LIB: &str = "src/lib.rs";

const DESIGN: &str = "\
# fair
via deliver.source { path = \"../src\" }
enum shade = light | dark
fn half(of_size: int) → int = of_size / 2
";

const CODE: &str = "\
use std::cmp::max as pick;
use std::fmt;
#[derive(Debug)]
pub struct Kept;
impl fmt::Display for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(\"kept\")
    }
}
fn loose(x: i64) -> i64 {
    x / 3
}
fn half(x: i64) -> i64 {
    x / 2
}
pub fn shade(x: i64) -> i64 {
    half(x)
}
#[cfg(test)]
mod tests {
    #[test]
    fn halves() {
        assert_eq!(super::shade(4), 2);
    }
}
";

/// A story whose nodes `shade` and `half` the functions of those names carry.
fn story() -> Story {
    todo!()
}

/// Ties each of `nodes` to the function of its name, and nothing else.
fn tie(story: &Story, nodes: &[&str]) {
    todo!()
}

/// Ties each node of `rows` to the function beside it, and nothing else.
fn tie_each(story: &Story, rows: &[(&str, &str)]) {
    todo!()
}

/// Records that someone compared each of `nodes` with its code as the head holds both.
fn look(story: &Story, nodes: &[&str]) {
    todo!()
}

/// Whether what the commits from `before` to the head did to the library is answered.
fn answered(story: &Story, before: &ViewCommit) -> bool {
    todo!()
}

/// What to replace in a text, each with what takes its place.
type Changes<'t> = &'t [(&'t str, &'t str)];

/// `CODE` with each of `changes` made.
fn changed(changes: Changes) -> String {
    todo!()
}

#[test]
fn an_edit_of_code_is_answered_where_someone_compared_all_of_it() {
    todo!()
}

#[test]
fn a_node_taken_away_is_answered_where_someone_compared_what_is_left_of_its_code() {
    todo!()
}

#[test]
fn an_item_taken_away_is_answered_where_its_node_is_gone_or_compared_without_it() {
    todo!()
}
