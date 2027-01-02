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
use crate::{Cause, GitCaller, GitError};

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
        GitRun {
            dir,
            args: args.iter().map(AsRef::as_ref).collect(),
            index: None,
            stdin: None,
        }
    }

    /// The run on the index file `index`.
    pub(crate) fn on_index(mut self, index: &'a Path) -> GitRun<'a> {
        self.index = Some(index);
        self
    }

    /// The run fed `input` printed on stdin.
    pub(crate) fn fed(mut self, input: &'a dyn Print) -> GitRun<'a> {
        self.stdin = Some(input);
        self
    }
}

/// The arguments a run of the git binary was given, as the operating system's strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Args(Vec<OsString>);

impl Args {
    /// The arguments `args`.
    pub(crate) fn of<A: AsRef<OsStr> + ?Sized>(args: &[&A]) -> Args {
        Args(args.iter().map(|arg| arg.as_ref().to_os_string()).collect())
    }
}

/// The arguments one after another, as a person reads them.
impl fmt::Display for Args {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, arg) in self.0.iter().enumerate() {
            if at > 0 {
                f.write_char(' ')?;
            }
            write!(f, "{}", arg.display())?;
        }
        Ok(())
    }
}

impl Repo<'_> {
    /// What git with `args` prints, run in the call's checkout.
    pub(crate) fn run<A: AsRef<OsStr> + ?Sized>(&self, args: &[&A]) -> Result<Emitted, GitError> {
        self.run_as(GitRun::new(&self.git().root, args))
    }

    /// What `run` prints whole, carrying the caller's mark, to the caller's bound.
    pub(crate) fn run_as(&self, run: GitRun<'_>) -> Result<Emitted, GitError> {
        let caller = &self.git().caller;
        let mut command = command_of(&run, caller);
        // Its alternates file names the store, so the run reads both, and git packs no file there however large, since the move reads loose objects.
        if let Some(own) = self.own_dir() {
            command
                .arg("-c")
                .arg(format!("core.bigFileThreshold={}", usize::MAX))
                .env("GIT_OBJECT_DIRECTORY", own);
        }
        finish(command, run, caller)
    }
}

/// git run in `dir`, with the caller's mark and none of its caller's repository settings.
fn command_in(dir: &Path, caller: &GitCaller) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env(caller.mark.0, "1");
    command
}

/// [`command_in`] for `run`, on its index, its arguments not yet given.
fn command_of(run: &GitRun<'_>, caller: &GitCaller) -> Command {
    let mut command = command_in(run.dir, caller);
    if let Some(index) = run.index {
        command.env("GIT_INDEX_FILE", index);
    }
    command
}

/// What `command`, given the arguments and the input of `run`, prints whole.
fn finish(mut command: Command, run: GitRun<'_>, caller: &GitCaller) -> Result<Emitted, GitError> {
    let GitRun { args, stdin, .. } = run;
    command.args(&args);
    let mut bounded = Run::new(command, caller.bound);
    if let Some(input) = stdin {
        bounded = bounded.stdin(input)?;
    }
    ended(bounded, &args)
}

/// What `run` prints whole, of another repository than the caller's, whose objects are its own.
pub(crate) fn run_beside(run: GitRun<'_>, caller: &GitCaller) -> Result<Emitted, GitError> {
    finish(command_of(&run, caller), run, caller)
}

/// What git with `args` prints whole, run in `dir`, which need be no checkout.
pub(crate) fn run_in<A: AsRef<OsStr> + ?Sized>(
    dir: &Path,
    caller: &GitCaller,
    args: &[&A],
) -> Result<Emitted, GitError> {
    run_beside(GitRun::new(dir, args), caller)
}

/// What `run`, git with `args`, prints whole.
fn ended<A: AsRef<OsStr> + ?Sized>(run: Run, args: &[&A]) -> Result<Emitted, GitError> {
    let end = Processes.wait(run)?;
    match end.whole_stdout() {
        Ok(out) => Ok(out.clone()),
        Err(_) => Err(GitError(Cause::Ran {
            args: Args::of(args),
            end: Box::new(end),
        })),
    }
}
