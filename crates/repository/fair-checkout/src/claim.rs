use std::io;
use std::path::Path;
use std::time::Duration;

use fair_base::{Resolved, RuntimeDir};
use fair_form::{Print, Printer};
use fair_os::{Disk, FileLock, Pid, WholeFile as _};

use crate::CheckoutError;

/// An exclusive claim on a directory, normally the root of a checkout.
///
/// Dropping it clears the claim's record and releases the lock. The system also releases the lock when the process ends, but the record then stays.
#[derive(Debug)]
pub struct Claim {
    root: Resolved,
    lock: FileLock,
}

/// The record a claim keeps of its holder, as last written.
///
/// A record can outlive its claim, so its presence does not show that the claim is held. Use [`Claimed::held`] for that.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Claimed {
    process: Pid,
    #[serde(default)]
    restarting: bool,
}

const CLAIM: &str = "claim";

// `Claimed::held` locks the file briefly to ask, so one failed try does not show that a holder exists.
const TAKE_WAIT: Duration = Duration::from_millis(50);

const GITIGNORE: &str = ".gitignore";

struct IgnoreAll;

impl Print for IgnoreAll {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        io::Write::write_all(out, b"*\n")
    }
}

/// Claims `root`, or returns `None` if it is already claimed, even by this process.
///
/// This waits briefly for the lock before giving up. A new claim is marked as not restarting.
///
/// `root` is claimed as given. It need not be in a git repository, and a subdirectory of a checkout is claimed separately from its root. Pass [`Checkout::root`](crate::Checkout::root) to claim a checkout.
///
/// The claim lives in `.fairbanks/` under `root`. That directory is created if needed, along with a `.gitignore` that hides its contents from git. An existing `.gitignore` is kept.
///
/// # Errors
///
/// Fails if `root` does not exist, if the path from `root` to the claim file passes through a symbolic link, or if the claim's files cannot be created, locked or written.
pub fn take_claim(root: &Path) -> Result<Option<Claim>, CheckoutError> {
    let io = |kind| CheckoutError::io(root, kind);
    let root = Disk::resolved(root)?.ok_or_else(|| io(io::ErrorKind::NotFound))?;
    let runtime = RuntimeDir::of(&root);
    let file = runtime.path().join(CLAIM);
    Disk::ensure_no_symlink_components(&root, &file)?;
    Disk::make_dir(runtime.path())?;
    let Some(lock) = FileLock::take(&file, TAKE_WAIT)? else {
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

/// Rewrites the record of `claim` to name this process and say whether it is restarting.
///
/// # Errors
///
/// Fails if the record cannot be written, or if the claim file under the root does not read back as that record, as when it was removed.
pub fn mark_claim(claim: &Claim, restarting: bool) -> Result<(), CheckoutError> {
    let record = Claimed {
        process: Pid::this(),
        restarting,
    };
    claim.lock.write_record(&record)?;
    // A removed or replaced claim file leaves the lock on a file that no reader opens, so read back by path.
    if Claimed::of(&claim.root) == Some(record) {
        return Ok(());
    }
    let path = RuntimeDir::of(&claim.root).path().join(CLAIM);
    Err(CheckoutError::io(&path, io::ErrorKind::NotFound))
}

impl Claim {
    /// The claimed directory, with symbolic links resolved.
    #[must_use]
    pub fn root(&self) -> &Resolved {
        &self.root
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // The lock still releases if this fails, so the stale record is only reported.
        if let Err(why) = self.lock.clear_record() {
            eprintln!("a released claim kept its record: {why}");
        }
    }
}

impl Claimed {
    /// Reads the claim record under `root`, without checking that the claim is held.
    ///
    /// Returns `None` if there is no record or it cannot be read.
    #[must_use]
    pub fn of(root: &Path) -> Option<Claimed> {
        RuntimeDir::of(root)
            .path()
            .join(CLAIM)
            .read_record()
            .ok()
            .flatten()
    }

    /// Whether any process, this one included, holds the claim on `root`.
    ///
    /// Returns `false` if the claim file cannot be opened. Creates nothing.
    #[must_use]
    pub fn held(root: &Path) -> bool {
        FileLock::is_held(&RuntimeDir::of(root).path().join(CLAIM))
    }

    /// Whether the record says its holder is restarting and that process is still running.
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
