//! Writes the version the binary prints into `FAIRBANKS_VERSION`: the package's, and in a release build from a git checkout the commit too. Writes the commit of fair-lang it is built with into `FAIR_LANG_COMMIT`, where the lockfile names one.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_form::Toml;
use fair_os::{Disk, Env, Processes, Run, Runner as _};
use serde::Deserialize;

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
    if let Some(commit) = fair_lang_commit() {
        println!("cargo::rustc-env=FAIR_LANG_COMMIT={commit}");
    }
}

/// What is read of the workspace's lockfile.
#[derive(Deserialize)]
struct Locked {
    package: Vec<LockedPackage>,
}

#[derive(Deserialize)]
struct LockedPackage {
    name: String,
    source: Option<String>,
}

/// The commit of fair-lang in the workspace's lockfile; none where the lockfile is not there, or takes fair-lang from a folder.
fn fair_lang_commit() -> Option<String> {
    let lockfile = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Cargo.lock");
    let Toml(locked) = (Disk::read::<Toml<Locked>>(&lockfile).ok()?.present()).ok()??;
    println!("cargo::rerun-if-changed={}", lockfile.display());
    let package = (locked.package.into_iter()).find(|package| package.name == "fair-lang")?;
    let (_, commit) = package.source.as_deref()?.split_once('#')?;
    Some(commit.to_owned())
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
