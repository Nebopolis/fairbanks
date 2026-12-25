//! Rust's tools for declared checks: cargo's target directory every cargo check of a repository shares, and which checks build in it.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use fair_os::{Disk, FileLock, WholeFile as _};
use serde::{Deserialize, Serialize};

use crate::RunError;
use crate::line::{Ahead, Asks, Held};
use crate::pool::Staged;
use fair_base::TreeId;
use fair_project::Worktree;

/// Extracts the first Cargo subcommand.
fn cargo_subcommand<'a>(program: &str, args: &'a [String]) -> Option<&'a str> {
    todo!()
}

/// Whether `program` run with `args` builds with cargo: its subcommand is not `fmt`.
pub(crate) fn builds(program: &str, args: &[String]) -> bool {
    todo!()
}

/// Whether `program` run with `args` invokes `cargo clippy`.
pub(crate) fn is_clippy(program: &str, args: &[String]) -> bool {
    todo!()
}

/// Whether `program` run with `args` invokes a Cargo lint check (`cargo clippy` or `cargo ... --lint`).
pub(crate) fn is_lint(program: &str, args: &[String]) -> bool {
    todo!()
}

/// Whether `program` run with `args` runs `rustc` / `clippy` lints where documentation lints can
/// be deferred during pre-comment stages (`cargo clippy`, `cargo ... --lint`, or `cargo test`).
pub(crate) fn can_defer_docs(program: &str, args: &[String]) -> bool {
    todo!()
}

/// `RUSTFLAGS` string allowing every lint in [`fair_layer::DEFERRED_DOC_LINTS`].
pub(crate) fn deferred_doc_rustflags() -> String {
    todo!()
}

/// The folder of the shared target that holds a build folder for each workspace of the repository, at the workspace's path in the checkout.
const WORKSPACES: &str = "fair-builds/workspaces";
/// The folder of the shared target that holds, at each slot checkout's own full path, a link to [`WORKSPACES`].
const SLOTS: &str = "fair-builds/slots";
/// The shared target's log of the builds made in it, which is also its lock.
const LOG: &str = "fair-built";
/// The file that marks a folder as a cache. Cargo writes it only in a target it makes, and a cleaner of old builds looks for it.
const CACHE_TAG: &str = "CACHEDIR.TAG";
/// What the cache tag holds: the signature its readers match.
const CACHE_TAG_TEXT: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by fairbanks.\n# For information about cache directory tags see https://bford.info/cachedir/\n";
/// How many builds the log keeps.
const KEPT: usize = 64;
/// How many builds pass between two measures of the target's size.
const MEASURED_EVERY: u64 = 16;

/// The log of the builds made in the shared target: the number the next build takes, how many builds since the last measure, and the trees of the last builds, the newest last.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Log {
    next: u64,
    unmeasured: u64,
    builds: Vec<TreeId>,
}

impl Log {
    /// The log the lock `lock` keeps, or a fresh one when it holds none that reads.
    fn read(lock: &FileLock) -> Log {
        todo!()
    }

    /// The trees built after build `last`, oldest first; none when the log does not reach back to `last`.
    fn since(&self, last: Option<u64>) -> Option<&[TreeId]> {
        todo!()
    }

    /// Logs a build of `tree`, and gives its number.
    fn push(&mut self, tree: TreeId) -> u64 {
        todo!()
    }
}

/// Points cargo, wherever `command` runs it, at the shared target `target`. What a build leaves for others goes there; what it works with goes to a folder of its workspace's own, since cargo tells packages apart by their path in their workspace and would take one workspace's build of a package for another's of the same name.
pub(crate) fn build_in(command: &mut Command, target: &Path) {
    todo!()
}

/// Links the slot checkout `checkout` to the build folders that every slot shares in `target`.
fn link_slot(target: &Path, checkout: &Path) -> Result<(), RunError> {
    todo!()
}

/// What a build finds ahead of it in the shared target at `target`.
pub(crate) fn ahead(target: &Path) -> Ahead {
    todo!()
}

/// Takes the shared target at `target` for a build of the slot checkout `checkout`, staged as `staged` from a checkout of `worktree`'s repository: waits in its line as `asks` says, empties a target grown past `cap` every few builds, and stamps as just written each file of the checkout that differs from a tree built since the checkout's own last build, every file when the log does not reach back to that build, so cargo never takes another checkout's build of a path package for this one's. The checkout is linked to the build folders the slots share.
pub(crate) fn take(
    target: &Path,
    checkout: &Path,
    staged: &Staged,
    worktree: &Worktree,
    cap: u64,
    asks: &Asks<'_>,
) -> Result<Held, RunError> {
    todo!()
}

/// The bytes the files under `dir` hold.
fn size(dir: &Path) -> Result<u64, RunError> {
    todo!()
}

/// Empties the target `dir`, keeping its log.
fn empty(dir: &Path) -> Result<(), RunError> {
    todo!()
}

/// Sets to now the time of each file of the checkout `dir`, past its git directory and its own build output.
fn stamp(dir: &Path) -> Result<(), RunError> {
    todo!()
}

#[cfg(test)]
mod tests {
    use fair_os::{Disk, Scratch};

    use super::{SLOTS, WORKSPACES, builds, empty, is_clippy, link_slot};

    fn args(words: &[&str]) -> Vec<String> {
        todo!()
    }

    #[test]
    fn cargo_subcommand_skips_value_taking_global_flags_and_toolchains() {
        todo!()
    }

    #[test]
    fn slots_share_a_workspaces_build_folder_and_an_emptied_target_is_linked_again() {
        todo!()
    }
}
