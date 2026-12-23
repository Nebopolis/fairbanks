//! The shared folder beside a project's design, which fair-base's
//! `KeptFolder` places. The crate that keeps a file in it names the file
//! under it; tooled mode keeps the folder local with the design.

use crate::SharedDir;
use fair_base::{KeptFolder, RepoDir};

impl SharedDir {
    /// The shared folder of the project at a repository's top.
    #[must_use]
    pub fn at_top() -> SharedDir {
        SharedDir(KeptFolder::Shared.dir())
    }

    /// The folder as a directory of the repository, which holds the shared files.
    #[must_use]
    pub fn dir(&self) -> RepoDir {
        self.0.clone()
    }
}
