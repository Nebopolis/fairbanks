//! Writes the version the binary prints into `FAIRBANKS_VERSION`: the package's, and in a release build from a git checkout the commit too.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_os::{Disk, Env, Processes, Run, Runner as _};

/// How long `git rev-parse` may take.
const BOUND: Duration = Duration::from_mins(1);

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let package = env!("CARGO_PKG_VERSION");
    // A development build leaves its commit out, since each commit would otherwise compile this package and its tests again.
    let release = Env::read::<PathBuf>("PROFILE")
        .present()
        .is_ok_and(|profile| profile.as_deref() == Some(Path::new("release")));
    match release.then(commit).flatten() {
        Some(commit) => println!("cargo::rustc-env=FAIRBANKS_VERSION={package} ({commit})"),
        None => println!("cargo::rustc-env=FAIRBANKS_VERSION={package}"),
    }
}

/// The first ten digits of the checkout's commit, read again when `HEAD` moves; none outside a git checkout.
fn commit() -> Option<String> {
    let mut asked = Command::new("git");
    asked.args(["rev-parse", "--short=10"]);
    asked.args(["--git-path", "HEAD", "--git-path", "logs/HEAD", "HEAD"]);
    let end = Processes.wait(Run::new(asked, BOUND)).ok()?;
    if !end.succeeded() {
        return None;
    }
    let printed = end.whole_stdout().ok()?.to_string();
    let mut lines = printed.lines();
    let commit = lines.next_back()?.to_owned();
    // Cargo runs the script again on every build when a file it names is missing.
    for path in lines.filter(|path| Disk::exists(Path::new(path))) {
        println!("cargo::rerun-if-changed={path}");
    }
    Some(commit)
}
