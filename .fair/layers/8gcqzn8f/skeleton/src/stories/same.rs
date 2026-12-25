//! A person's rewrite of the design that leaves a node saying what it said:
//! its row keeps its stamp current, no worker is asked, and the tip settles;
//! while one that says something else is asked as any edit is.

use super::{DesignFile, Host, JobCommit, RepoPath, SHADE, Story, note};

const DARK: &str = "\
# fair
via deliver.source { path = \"../src\" }
enum shade = light | dark
fn is_dark(of_shade: shade) → bool = match of_shade | shade.dark → true | shade.light → false
fn is_light(of_shade: shade) → bool = ¬ is_dark(of_shade)
";

/// A design whose `is_dark` is carried by the function `shade` of `src/lib.rs`, with its first work done.
fn carried(story: &Story) -> Host<'_> {
    todo!()
}

fn files() -> Vec<(String, String)> {
    todo!()
}

fn story() -> Story {
    todo!()
}

/// A story one layer of which derives from the name of each node, which no digest of a node shows it.
fn naming() -> Story {
    todo!()
}

/// The nodes a row of which lags at the head.
fn lagging(story: &Story) -> Vec<fair_base::NodeKey> {
    todo!()
}

/// `DARK` with each of `changes` made.
fn rewritten(changes: &[(&str, &str)]) -> String {
    todo!()
}

#[test]
fn a_rewrite_that_says_the_same_asks_no_reader_and_no_worker_and_keeps_its_ties() {
    todo!()
}

#[test]
fn a_rewrite_that_says_something_else_is_asked_of_a_worker() {
    todo!()
}

#[test]
fn a_node_that_is_new_or_gone_is_read_where_it_says_something_of_its_own() {
    todo!()
}

#[test]
fn code_changed_beside_a_rewrite_that_says_the_same_still_shows() {
    todo!()
}

#[test]
fn a_rename_that_says_the_same_leaves_a_layer_that_derives_from_the_names_current() {
    todo!()
}
