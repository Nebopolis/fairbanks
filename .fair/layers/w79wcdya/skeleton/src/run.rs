//! How the git binary runs: one command builder, which every run goes
//! through within a call's [`Repo`], so each carries the caller's mark,
//! takes none of its caller's repository settings, writes its objects where
//! the call's gix does, and runs through `fair-os`'s [`Processes`] to the
//! caller's bound. Its arguments are the operating system's strings, so a
//! path passes as it is.

use std::ffi::{OsStr, OsString};
use std::fmt::{self, Write as _};
use std::path::Path;
use std::process::Command;

use fair_form::Print;
use fair_os::{Emitted, Processes, Run, Runner as _};

use crate::store::Repo;
use crate::{Cause, GitError};

/// One run of the git binary: where it runs, its arguments, the index it
/// uses in place of the checkout's, and what it reads on stdin.
pub(crate) struct GitRun<'a> {
    dir: &'a Path,
    args: Vec<&'a OsStr>,
    index: Option<&'a Path>,
    stdin: Option<&'a dyn Print>,
}

impl<'a> GitRun<'a> {
    /// git with `args`, run in `dir`.
    pub(crate) fn new<A: AsRef<OsStr> + ?Sized>(dir: &'a Path, args: &'a [&'a A]) -> GitRun<'a> {
        todo!()
    }

    /// The run on the index file `index`.
    pub(crate) fn on_index(mut self, index: &'a Path) -> GitRun<'a> {
        todo!()
    }

    /// The run fed `input` printed on stdin.
    pub(crate) fn fed(mut self, input: &'a dyn Print) -> GitRun<'a> {
        todo!()
    }
}

/// The arguments a run of the git binary was given, as the operating system's strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Args(Vec<OsString>);

impl Args {
    /// The arguments `args`.
    pub(crate) fn of<A: AsRef<OsStr> + ?Sized>(args: &[&A]) -> Args {
        todo!()
    }
}

/// The arguments one after another, as a person reads them.
impl fmt::Display for Args {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl Repo<'_> {
    /// What git with `args` prints, run in the call's checkout.
    pub(crate) fn run<A: AsRef<OsStr> + ?Sized>(&self, args: &[&A]) -> Result<Emitted, GitError> {
        todo!()
    }

    /// What `run` prints whole, carrying the caller's mark, to the caller's bound.
    pub(crate) fn run_as(&self, run: GitRun<'_>) -> Result<Emitted, GitError> {
        todo!()
    }
}
