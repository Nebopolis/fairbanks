//! Rust's tools for declared checks: cargo's target directory every cargo check of a repository shares, and which checks build in it.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use fair_os::{Disk, FileLock, Stop, WholeFile as _};
use serde::{Deserialize, Serialize};

use crate::RunError;
use crate::pool::Staged;
use fair_base::TreeId;
use fair_project::Worktree;

/// Extracts the first Cargo subcommand.
fn cargo_subcommand<'a>(program: &str, args: &'a [String]) -> Option<&'a str> {
    if program != "cargo" {
        return None;
    }
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if matches!(arg.as_str(), "--color" | "--config" | "-Z" | "-C") {
            let _ = iter.next();
            continue;
        }
        if arg.starts_with(['-', '+']) {
            continue;
        }
        return Some(arg.as_str());
    }
    None
}

/// Whether `program` run with `args` builds with cargo: its subcommand is not `fmt`.
pub(crate) fn builds(program: &str, args: &[String]) -> bool {
    program == "cargo" && cargo_subcommand(program, args).is_none_or(|word| word != "fmt")
}

/// Whether `program` run with `args` invokes `cargo clippy`.
pub(crate) fn is_clippy(program: &str, args: &[String]) -> bool {
    cargo_subcommand(program, args) == Some("clippy")
}

/// Whether `program` run with `args` invokes a Cargo lint check (`cargo clippy` or `cargo ... --lint`).
pub(crate) fn is_lint(program: &str, args: &[String]) -> bool {
    is_clippy(program, args) || (program == "cargo" && args.iter().any(|arg| arg == "--lint"))
}

/// Whether `program` run with `args` runs `rustc` / `clippy` lints where documentation lints can
/// be deferred during pre-comment stages (`cargo clippy`, `cargo ... --lint`, or `cargo test`).
pub(crate) fn can_defer_docs(program: &str, args: &[String]) -> bool {
    is_lint(program, args) || cargo_subcommand(program, args) == Some("test")
}

/// `RUSTFLAGS` string allowing every lint in [`fair_layer::DEFERRED_DOC_LINTS`].
pub(crate) fn deferred_doc_rustflags() -> String {
    fair_layer::DEFERRED_DOC_LINTS
        .iter()
        .map(|lint| format!("-A {lint}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The variable that points cargo at the shared target.
pub(crate) const TARGET_DIR: &str = "CARGO_TARGET_DIR";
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
/// How long a check waits for the target's lock between looks at its stop.
const LOCK_WAIT: Duration = Duration::from_secs(1);

/// The shared target held for one build, until it drops.
pub(crate) struct Held {
    _lock: FileLock,
}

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
        (lock.read_record::<Log>().ok().flatten())
            .filter(|log| u64::try_from(log.builds.len()).is_ok_and(|n| n <= log.next))
            .unwrap_or_else(|| {
                let next = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
                Log {
                    next,
                    unmeasured: MEASURED_EVERY,
                    builds: Vec::new(),
                }
            })
    }

    /// The trees built after build `last`, oldest first; none when the log does not reach back to `last`.
    fn since(&self, last: Option<u64>) -> Option<&[TreeId]> {
        let kept = u64::try_from(self.builds.len()).unwrap_or(u64::MAX);
        let first = self.next.saturating_sub(kept);
        let last = last.filter(|n| *n < self.next && n + 1 >= first)?;
        self.builds.get(usize::try_from(last + 1 - first).ok()?..)
    }

    /// Logs a build of `tree`, and gives its number.
    fn push(&mut self, tree: TreeId) -> u64 {
        self.builds.push(tree);
        let over = self.builds.len().saturating_sub(KEPT);
        self.builds.drain(..over);
        self.unmeasured = self.unmeasured.saturating_add(1);
        self.next += 1;
        self.next - 1
    }
}

/// Takes the shared target at `target` for a build of the slot checkout `checkout`, staged as `staged` from a checkout of `worktree`'s repository: waits for its lock while `stop` has not stopped, empties a target grown past `cap` every few builds, and stamps as just written each file of the checkout that differs from a tree built since the checkout's own last build, every file when the log does not reach back to that build, so cargo never takes another checkout's build of a path package for this one's.
pub(crate) fn take(
    target: &Path,
    checkout: &Path,
    staged: &Staged,
    worktree: &Worktree,
    cap: u64,
    stop: &Stop,
) -> Result<Held, RunError> {
    Disk::make_dir(target)?;
    let log_path = target.join(LOG);
    let lock = loop {
        if let Some(lock) = FileLock::take(&log_path, LOCK_WAIT)? {
            break lock;
        }
        if stop.stopped() {
            return Err(RunError(crate::error::RunFault::Stopped));
        }
    };
    let mut log = Log::read(&lock);
    if log.unmeasured >= MEASURED_EVERY {
        log.unmeasured = 0;
        if size(target)? > cap {
            empty(target)?;
            log.builds.clear();
        }
    }
    let tag = target.join(CACHE_TAG);
    if Disk::facts(&tag)?.is_none() {
        tag.as_path().copy_whole(&mut CACHE_TAG_TEXT.as_bytes())?;
    }
    let record = checkout.with_extension("built");
    let last = record.as_path().read_record::<u64>().ok().flatten();
    match log.since(last) {
        None => stamp(checkout)?,
        Some(built) => {
            let others: BTreeSet<&TreeId> =
                built.iter().filter(|tree| **tree != staged.tree).collect();
            let mut changed = BTreeSet::new();
            let mut stale_history = false;
            for tree in others {
                if let Ok(diff) = worktree.changed(tree, &staged.tree) {
                    changed.extend(diff);
                } else {
                    stale_history = true;
                    break;
                }
            }
            if stale_history {
                stamp(checkout)?;
            } else {
                for path in changed {
                    checkout.join(path.as_str()).touch()?;
                }
            }
        }
    }
    let number = log.push(staged.tree.clone());
    lock.write_record(&log)?;
    record.as_path().write_record(&number)?;
    Ok(Held { _lock: lock })
}

/// The bytes the files under `dir` hold.
fn size(dir: &Path) -> Result<u64, RunError> {
    let mut total = 0;
    for file in Disk::files_under(dir, |_| false)? {
        total += Disk::facts(&file)?.map_or(0, |facts| facts.len());
    }
    Ok(total)
}

/// Empties the target `dir`, keeping its log.
fn empty(dir: &Path) -> Result<(), RunError> {
    for entry in Disk::list(dir)?.unwrap_or_default() {
        if entry.name() == LOG {
            continue;
        }
        if Disk::is_folder(entry.path()) {
            Disk::remove_dir(entry.path())?;
        } else {
            Disk::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Sets to now the time of each file of the checkout `dir`, past its git directory and its own build output.
fn stamp(dir: &Path) -> Result<(), RunError> {
    let skip = |folder: &Path| {
        folder
            .file_name()
            .is_some_and(|name| name == ".git" || name == "target")
    };
    for file in Disk::files_under(dir, skip)? {
        file.touch()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{builds, is_clippy};

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn cargo_subcommand_skips_value_taking_global_flags_and_toolchains() {
        assert!(is_clippy("cargo", &args(&["--color", "always", "clippy"])));
        assert!(is_clippy(
            "cargo",
            &args(&["+nightly", "--config", "k=v", "clippy", "--all-targets"])
        ));
        assert!(is_clippy(
            "cargo",
            &args(&["-C", "/tmp/ws", "-Z", "unstable-options", "clippy"])
        ));
        assert!(builds("cargo", &args(&["--color", "always", "clippy"])));
        assert!(!builds("cargo", &args(&["--color", "never", "fmt"])));
        assert!(!is_clippy("cargo", &args(&["--color", "never", "fmt"])));
        assert!(!builds("sh", &args(&["clippy"])));
        assert!(!is_clippy("sh", &args(&["clippy"])));
    }
}
