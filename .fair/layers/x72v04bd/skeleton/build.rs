//! Writes the version the binary prints into `FAIRBANKS_VERSION`: the package's, and in a release build from a git checkout the commit too.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_os::{Disk, Env, Processes, Run, Runner as _};

/// How long `git rev-parse` may take.
const BOUND: Duration = Duration::from_mins(1);

fn main() {
    todo!()
}

/// The first ten digits of the checkout's commit, read again when `HEAD` moves; none outside a git checkout.
fn commit() -> Option<String> {
    todo!()
}
