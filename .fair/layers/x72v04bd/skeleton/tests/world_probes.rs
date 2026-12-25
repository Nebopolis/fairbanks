//! World observations through the CLI and the host's settle programs.

#![expect(clippy::unwrap_used, reason = "fixture failures stop the test")]

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

fn put(root: &Path, path: &str, text: &str) {
    todo!()
}

fn cli(root: &Path, args: &[&str]) -> (bool, String) {
    todo!()
}

fn project() -> Scratch {
    todo!()
}

const ALPHA: &str = r#"name = "alpha_check"
node = "alpha.ready"
metric = "answer"
command = "echo"
args = ["yes"]
expect_equals = "yes"
"#;
const BETA: &str = r#"name = "beta_check"
node = "beta.tool"
rule = "beta.ready"
metric = "answer"
command = "echo"
args = ["present"]
expect_equals = "present"
"#;

fn through_both(run: impl Fn(&Path) -> (bool, String)) {
    todo!()
}

#[test]
fn cli_requires_each_scopes_own_observation() {
    todo!()
}

#[test]
fn settle_requires_each_scopes_own_observation() {
    todo!()
}

#[test]
fn explicit_directory_replaces_the_declared_directories() {
    todo!()
}
