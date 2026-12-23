//! The job's claim on its checkout: an exclusive lock on the claim file in
//! the checkout's runtime folder, which the system releases when the lock
//! drops or its process ends, so a crashed holder leaves nothing stale. The
//! claim makes the runtime folder, with a `.gitignore` of `*` that keeps it
//! and all it holds out of git's untracked files and its adds. The file
//! holds a [`Claimed`] record as JSON through `fair-os`, which only this module reads and
//! writes, and which a released claim empties. Git access writes only
//! through a writer the claim makes. A claim reaches its own checkout and
//! the worktrees its job launched, which hold no claim of their own: its
//! writer writes no checkout that holds another claim.

use std::io;
use std::path::Path;
use std::time::Duration;

use fair_base::{Resolved, RuntimeDir};
use fair_form::{Print, Printer};
use fair_os::{Disk, FileLock, Pid, WholeFile as _};

use crate::CheckoutError;

/// The job's claim on its checkout: the lock on the claim file in the checkout's runtime folder, which one process holds at a time, a host or a command with no host. Git's writer takes it as the proof that this process is the checkout's one writer.
#[derive(Debug)]
pub struct Claim {
    root: Resolved,
    lock: FileLock,
}

/// What the claim on a checkout says of the process that holds it, or held it until that process ended, read with no claim held. It is the claim file's record, which only the claim writes, and which a released claim empties.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Claimed {
    process: Pid,
    #[serde(default)]
    restarting: bool,
}

/// The file lock holding a checkout's claim inside `.fairbanks/`.
const CLAIM: &str = "claim";

/// The ignore file keeping runtime state out of git inside `.fairbanks/`.
const GITIGNORE: &str = ".gitignore";

/// The runtime folder's ignore file, which keeps it out of git.
struct IgnoreAll;

impl Print for IgnoreAll {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        io::Write::write_all(out, b"*\n")
    }
}

/// Takes the claim on the checkout `root` for this process, making its runtime folder, or `None` while a live process holds it.
///
/// # Errors
/// When the runtime folder or the claim file cannot be made.
pub fn take_claim(root: &Path) -> Result<Option<Claim>, CheckoutError> {
    let io = |kind| CheckoutError::io(root, kind);
    let root = Disk::resolved(root)?.ok_or_else(|| io(io::ErrorKind::NotFound))?;
    let runtime = RuntimeDir::of(&root);
    Disk::ensure_no_symlink_components(&root, runtime.path())?;
    Disk::make_dir(runtime.path())?;
    let Some(lock) = FileLock::take(&runtime.path().join(CLAIM), Duration::ZERO)? else {
        return Ok(None);
    };
    let ignore = runtime.path().join(GITIGNORE);
    if !Disk::exists(&ignore) {
        ignore.write_whole(&IgnoreAll)?;
    }
    let claim = Claim { root, lock };
    mark_claim(&claim, false)?;
    Ok(Some(claim))
}

/// Says in `claim`'s record whether its process is about to restart on a new build, so a caller that finds no host calls again.
///
/// # Errors
/// When the claim file cannot be written.
pub fn mark_claim(claim: &Claim, restarting: bool) -> Result<(), CheckoutError> {
    Ok(claim.lock.write_record(&Claimed {
        process: Pid::this(),
        restarting,
    })?)
}

impl Claim {
    /// The checkout it claims.
    #[must_use]
    pub fn root(&self) -> &Resolved {
        &self.root
    }
}

/// A claim released empties its record while it still holds the lock, so no reader takes the checkout as held.
impl Drop for Claim {
    fn drop(&mut self) {
        let _ = self.lock.clear_record();
    }
}

impl Claimed {
    /// What the claim on the checkout `root` says, or `None` when there is no claim file, its claim was released, or it does not read.
    #[must_use]
    pub fn of(root: &Path) -> Option<Claimed> {
        RuntimeDir::of(root)
            .path()
            .join(CLAIM)
            .read_record()
            .ok()
            .flatten()
    }

    /// Whether a claim on the checkout `root` is held: a live holder keeps its exclusive file lock.
    #[must_use]
    pub fn held(root: &Path) -> bool {
        FileLock::is_held(&RuntimeDir::of(root).path().join(CLAIM))
    }

    /// Whether the checkout's host restarts on a new build: its process said so and still runs.
    #[must_use]
    pub fn restarts(&self) -> bool {
        self.restarting && self.process.runs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_released_claim_whose_clear_record_failed_does_not_read_as_held() {
        let scratch = fair_os::Scratch::new().unwrap();
        let root = scratch.path();
        let claim = take_claim(root).unwrap().unwrap();
        assert!(Claimed::held(root));
        drop(claim);
        // Write a stale record with our live PID and drop the raw lock without clearing,
        // matching what remains on disk when clear_record fails.
        let lock = FileLock::take(&RuntimeDir::of(root).path().join(CLAIM), Duration::ZERO)
            .unwrap()
            .unwrap();
        lock.write_record(&Claimed {
            process: Pid::this(),
            restarting: false,
        })
        .unwrap();
        drop(lock);
        assert!(Claimed::of(root).is_some());
        assert!(!Claimed::held(root));
    }
}
