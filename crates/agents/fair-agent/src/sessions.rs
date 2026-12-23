//! Where a launched session works, who makes its checkout, and the one
//! start of a launch at the place the launcher that starts it gives it.

use std::fmt;
use std::path::{Path, PathBuf};

use fair_base::{BranchName, RepoDir};

use crate::{AgentError, Launch, Launcher, SessionId, SessionName};

/// Where a launched session works, sealed.
mod place;
/// Where a runtime's sessions work, sealed.
mod serve;

pub use place::Workplace;
pub use serve::Sessions;

/// Where a runtime makes its own sessions' worktrees: each in one folder, under the session's name. Each is a git worktree of the main repository, on a branch of that repository, which the caller reads the session's work from.
pub trait Worktrees: Send + Sync + fmt::Debug {
    /// The folder every worktree lies in, each under its session's name.
    fn folder(&self) -> &Path;

    /// The branch the worktree of the session `name` is checked out on.
    fn branch(&self, name: &SessionName) -> BranchName;

    /// The repository-relative top folder that holds the runtime's worktrees inside the checkout, if they live under the checkout root, so git leaves it out.
    fn ignore(&self) -> Option<RepoDir>;
}

/// A worktree a runtime makes for a session as it launches: its folder and its branch, both by the session's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeWorktree {
    dir: PathBuf,
    branch: BranchName,
}

/// Where a launched session works: whether the runtime makes its worktree, and the directory its launch starts in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workdir {
    makes_worktree: bool,
    start: PathBuf,
}

/// A launch with its [`Workdir`], as `start` on a [`Launcher`] hands it to that launcher. It is made nowhere else, so a launcher starts each session at its own place.
#[derive(Debug)]
pub struct PlacedLaunch<'a> {
    launch: &'a Launch,
    workdir: Workdir,
}

impl RuntimeWorktree {
    /// Its folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The branch it is checked out on.
    #[must_use]
    pub fn branch(&self) -> &BranchName {
        &self.branch
    }
}

impl Workdir {
    /// Whether the runtime makes the session's worktree as it launches.
    #[must_use]
    pub fn worktree(&self) -> bool {
        self.makes_worktree
    }

    /// The directory the session's launch starts in: the checkout the runtime makes its worktree from, or the checkout the caller gave.
    #[must_use]
    pub fn start(&self) -> &Path {
        &self.start
    }
}

impl<'a> PlacedLaunch<'a> {
    /// What the caller asked to start.
    #[must_use]
    pub fn launch(&self) -> &'a Launch {
        self.launch
    }

    /// Where it works.
    #[must_use]
    pub fn workdir(&self) -> &Workdir {
        &self.workdir
    }
}

/// A launch at the place the launcher that starts it gives it, before the caller makes that place ready. Only `placing` on a [`Launcher`] makes one, so each session starts at its own launcher's place, and a caller whose making of the place fails starts nothing.
pub struct Placing<'a> {
    launcher: &'a dyn Launcher,
    launch: &'a Launch,
    place: Workplace,
}

impl dyn Launcher + '_ {
    /// The session `launch` asks for, at the place this launcher gives it.
    #[must_use]
    pub fn placing<'a>(&'a self, launch: &'a Launch) -> Placing<'a> {
        Placing {
            launcher: self,
            launch,
            place: self.sessions().place(launch.name(), launch.access()),
        }
    }
}

impl Placing<'_> {
    /// Where the session works and who makes its checkout.
    #[must_use]
    pub fn place(&self) -> &Workplace {
        &self.place
    }

    /// Starts the session in `start`, the directory the caller gives for its place, and returns the id its runtime gave it.
    ///
    /// # Errors
    /// As [`Launcher::launch`].
    pub fn start(self, start: PathBuf) -> Result<SessionId, AgentError> {
        self.launcher.launch(PlacedLaunch {
            launch: self.launch,
            workdir: Workdir {
                makes_worktree: self.place.is_runtime_made(),
                start,
            },
        })
    }
}
