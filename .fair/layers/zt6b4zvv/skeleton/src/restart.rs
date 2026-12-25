//! Restarts a long-running command in place when a new build replaces its
//! binary on disk. The command execs the new build, so it keeps its pid and
//! its stdin and stdout, and the runtime keeps it connected.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use fair_os::{Disk, Processes, Program, Run, Runner as _};

use crate::Error;

/// How long a new build may take to answer its `--check` run before it is refused as tried.
const CHECK_BOUND: Duration = Duration::from_secs(10);

/// A new build of the running binary, and the exec onto it.
pub(crate) trait Swap: Send + Sync {
    /// True when the binary on disk is a new build that accepts `args` followed by `--check`.
    fn ready(&mut self, args: &[String]) -> bool;
    /// Runs the new build with `args` in place of this process; returns only when that fails, and the build is not tried again.
    fn exec(&mut self, args: &[String]) -> Error;
}

/// What tells two builds at one path apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    identity: (u64, u64),
    len: u64,
    modified: SystemTime,
}

impl Stamp {
    /// The build at `path`, a link to it followed.
    fn of(path: &Path) -> Option<Stamp> {
        todo!()
    }
}

/// The binary this process runs, watched for a new build at its path.
#[derive(Debug)]
pub(crate) struct Build {
    path: PathBuf,
    /// What starts the new build: the plugin's launcher when one started this process, so the new build runs with the plugin's protocol as the launcher now states it, not as it stood when this process began; else the binary itself.
    launcher: PathBuf,
    running: Stamp,
    passed: Option<Stamp>,
    refused: Option<Stamp>,
}

impl Build {
    /// The binary this process runs as its path holds it now; none when the path cannot be read.
    #[must_use]
    pub(crate) fn current() -> Option<Build> {
        todo!()
    }

    #[cfg(test)]
    pub(crate) fn for_path(path: PathBuf) -> Option<Build> {
        todo!()
    }
}

impl Swap for Build {
    fn ready(&mut self, args: &[String]) -> bool {
        todo!()
    }

    fn exec(&mut self, args: &[String]) -> Error {
        todo!()
    }
}
