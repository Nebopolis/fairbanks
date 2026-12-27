//! Rust's tools for declared checks: cargo's target directory every cargo check of a repository shares, and which checks build in it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use fair_os::{Disk, FileLock, WholeFile as _};
use serde::{Deserialize, Serialize};

use crate::RunError;
use crate::checks::find_workspace_cargo_lock;
use crate::line::{Ahead, Asks, Held};
use crate::pool::{Staged, file_digest};
use fair_base::{Digest, TreeId};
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

/// The folder of the shared target that holds a folder for each lockfile, with a build folder for each workspace of the repository, at the workspace's path in the checkout. Cargo keeps what it built of an older dependency beside the new and never removes it, so the builds of each lockfile stand apart.
const WORKSPACES: &str = "fair-builds/workspaces";
/// The file of a lockfile's folder whose time says when a build last used it.
const USED: &str = "used";
/// The folder of the shared target that holds, at each slot checkout's own full path, a link to its lockfile's folder of [`WORKSPACES`].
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

/// Points cargo, wherever `command` runs it, at the shared target `target`. What a build leaves for others goes there; what it works with goes to a folder of its workspace's own, since cargo tells packages apart by their path in their workspace and would take one workspace's build of a package for another's of the same name.
pub(crate) fn build_in(command: &mut Command, target: &Path) {
    // Cargo puts the workspace's full path in, which leads through the slot's link to one folder for all slots.
    let mut build_dir = target.join(SLOTS).into_os_string();
    build_dir.push("{workspace-root}/.build");
    command
        .env("CARGO_TARGET_DIR", target)
        .env("CARGO_BUILD_BUILD_DIR", build_dir);
}

/// The folder of `target` that holds the builds of the lockfile of `checkout`.
fn builds_of(target: &Path, checkout: &Path) -> Result<PathBuf, RunError> {
    let lock = find_workspace_cargo_lock(checkout).map(|lock| file_digest(&lock));
    let lock = lock.transpose()?.unwrap_or_else(|| Digest::of(&[]));
    Ok(target.join(WORKSPACES).join(lock.to_string()))
}

/// Links the slot checkout `checkout` to `builds`, the folder of its lockfile in `target`, which every slot of that lockfile shares, and notes that a build uses it now.
fn link_slot(target: &Path, checkout: &Path, builds: &Path) -> Result<(), RunError> {
    Disk::make_dir(builds)?;
    (builds.join(USED).as_path()).copy_whole(&mut std::io::empty())?;
    let real = Disk::real(checkout);
    let link = (target.join(SLOTS)).join(real.strip_prefix("/").unwrap_or(&real));
    if let Some(facts) = Disk::facts(&link)? {
        if facts.target() == Some(builds) {
            return Ok(());
        }
        Disk::remove_file(&link)?;
    }
    if let Some(parent) = link.parent() {
        Disk::make_dir(parent)?;
    }
    Ok(Disk::link(&link, builds)?)
}

/// What a build finds ahead of it in the shared target at `target`.
pub(crate) fn ahead(target: &Path) -> Ahead {
    Ahead::read(target, &target.join(LOG))
}

/// Takes the shared target at `target` for a build of the slot checkout `checkout`, staged as `staged` from a checkout of `worktree`'s repository: waits in its line as `asks` says, trims a target grown past `cap` every few builds, and stamps as just written each file of the checkout that differs from a tree built since the checkout's own last build, every file when the log does not reach back to that build, so cargo never takes another checkout's build of a path package for this one's. The checkout is linked to the build folders the slots of its lockfile share.
pub(crate) fn take(
    target: &Path,
    checkout: &Path,
    staged: &Staged,
    worktree: &Worktree,
    cap: u64,
    asks: &Asks<'_>,
) -> Result<Held, RunError> {
    Disk::make_dir(target)?;
    let held = Held::wait(target, &target.join(LOG), asks)?;
    let mut log = Log::read(held.lock());
    held.builds(log.next);
    let builds = builds_of(target, checkout)?;
    if log.unmeasured >= MEASURED_EVERY {
        log.unmeasured = 0;
        if trim(target, &builds, cap)? {
            log.builds.clear();
        }
    }
    let tag = target.join(CACHE_TAG);
    if Disk::facts(&tag)?.is_none() {
        tag.as_path().copy_whole(&mut CACHE_TAG_TEXT.as_bytes())?;
    }
    link_slot(target, checkout, &builds)?;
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
    held.lock().write_record(&log)?;
    record.as_path().write_record(&number)?;
    Ok(held)
}

/// The bytes the files under `dir` hold.
fn size(dir: &Path) -> Result<u64, RunError> {
    let mut total = 0;
    for file in Disk::files_under(dir, |_| false)? {
        total += Disk::facts(&file)?.map_or(0, |facts| facts.len());
    }
    Ok(total)
}

/// Where `target` holds more than `cap` bytes, removes the folders of other lockfiles than that of `builds`, the longest unused first, until it holds no more, and all it holds where that is not enough. Whether it removed all.
fn trim(target: &Path, builds: &Path, cap: u64) -> Result<bool, RunError> {
    let mut left = size(target)?;
    let mut others = Vec::new();
    for entry in Disk::list(&target.join(WORKSPACES))?.unwrap_or_default() {
        if entry.path() != builds {
            let used = Disk::facts(&entry.path().join(USED))?.map(|facts| facts.modified());
            others.push((used, entry.path().to_path_buf()));
        }
    }
    others.sort();
    for (_, folder) in others {
        if left <= cap {
            break;
        }
        left = left.saturating_sub(size(&folder)?);
        Disk::remove_dir(&folder)?;
    }
    if left > cap {
        empty(target)?;
    }
    Ok(left > cap)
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
    use std::path::PathBuf;

    use fair_form::Whole;
    use fair_os::{Disk, Scratch, WholeFile as _};

    use super::{SLOTS, WORKSPACES, builds, builds_of, empty, is_clippy, link_slot, size, trim};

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

    /// The folder the checkout `slot` of `scratch` builds in once its lockfile holds `lock`.
    fn linked(scratch: &Scratch, slot: &str, lock: &str) -> PathBuf {
        let (target, checkout) = (scratch.path().join("target"), scratch.path().join(slot));
        Disk::make_dir(&checkout).unwrap();
        let lockfile = checkout.join("Cargo.lock");
        lockfile.write_whole(&Whole(lock.to_owned())).unwrap();
        let builds = builds_of(&target, &checkout).unwrap();
        link_slot(&target, &checkout, &builds).unwrap();
        let at = Disk::real(&checkout);
        let linked = Disk::real(&target.join(SLOTS).join(at.strip_prefix("/").unwrap()));
        assert_eq!(linked, Disk::real(&builds));
        assert_eq!(builds.parent(), Some(&*target.join(WORKSPACES)));
        builds
    }

    #[test]
    fn slots_of_one_lockfile_share_its_build_folder_and_an_emptied_target_is_linked_again() {
        let scratch = Scratch::new().unwrap();
        let first = linked(&scratch, "0", "a 1");
        assert_eq!(linked(&scratch, "1", "a 1"), first);
        assert_ne!(linked(&scratch, "1", "a 2"), first);
        assert_eq!(linked(&scratch, "1", "a 1"), first);
        empty(&scratch.path().join("target")).unwrap();
        assert_eq!(linked(&scratch, "0", "a 1"), first);
    }

    /// A target past its bound loses the builds of the lockfile longest unused, and those in use only when nothing else is left.
    #[test]
    fn a_target_past_its_bound_keeps_the_builds_in_use() {
        let scratch = Scratch::new().unwrap();
        let target = scratch.path().join("target");
        let built = |lock: &str| {
            let folder = linked(&scratch, "0", lock);
            let of = folder.join("built");
            of.write_whole(&Whole("x".repeat(1000))).unwrap();
            // A later use has a later time.
            std::thread::sleep(std::time::Duration::from_millis(20));
            folder
        };
        let [old, older, now] = [built("a 1"), built("a 2"), built("a 3")];
        linked(&scratch, "0", "a 1");
        assert!(
            !trim(&target, &now, 3500).unwrap(),
            "it is within its bound"
        );
        assert_eq!(size(&target).unwrap(), 3000);
        assert!(!trim(&target, &now, 2500).unwrap());
        assert_eq!(
            [&old, &older, &now].map(|at| Disk::is_folder(at)),
            [true, false, true]
        );
        assert!(!trim(&target, &now, 1500).unwrap());
        assert_eq!([&old, &now].map(|at| Disk::is_folder(at)), [false, true]);
        assert!(trim(&target, &now, 500).unwrap(), "nothing else is left");
        assert_eq!(size(&target).unwrap(), 0);
    }
}
