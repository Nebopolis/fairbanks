//! The cargo of these tests' hosts, which builds nothing: each command ends as the test says.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_form::Whole;
use fair_os::{
    By, Disk, Emitted, End, Exit, OsError, Printed, Processes, Run, Runner, Scripted,
    WholeFile as _,
};

use crate::common;

/// Runs a host's checks: a cargo command ends as a test says, and any other program runs on this machine.
pub(crate) struct CannedCargo(Scripted);

impl CannedCargo {
    /// A cargo whose every build, doc run and test passes.
    pub(crate) fn passing() -> Arc<dyn Runner> {
        Self::ending(|_| None)
    }

    /// A cargo whose command ends as `ends` says, and passes where it says nothing.
    pub(crate) fn ending(
        ends: impl Fn(&CargoCall) -> Option<End> + Send + Sync + 'static,
    ) -> Arc<dyn Runner> {
        Arc::new(Self(Scripted::new(move |run| {
            let call = CargoCall::of(run);
            Ok(ends(&call).unwrap_or_else(|| call.passed()))
        })))
    }

    /// What runs `run`.
    fn of(&self, run: &Run) -> &dyn Runner {
        if run.command().get_program() == "cargo" {
            &self.0
        } else {
            &Processes
        }
    }
}

impl Runner for CannedCargo {
    fn wait(&self, run: Run) -> Result<End, OsError> {
        self.of(&run).wait(run)
    }

    fn detach(&self, run: Run) -> Result<(), OsError> {
        self.of(&run).detach(run)
    }
}

/// One cargo command, as a test reads it to say how it ends.
pub(crate) struct CargoCall {
    args: Vec<String>,
    dir: PathBuf,
    target: PathBuf,
}

impl CargoCall {
    fn of(run: &Run) -> Self {
        let command = run.command();
        let target = (command.get_envs())
            .find(|(key, _)| *key == OsStr::new("CARGO_TARGET_DIR"))
            .and_then(|(_, dir)| dir);
        Self {
            args: (command.get_args())
                .map(|arg| Path::new(arg).display().to_string())
                .collect(),
            dir: (command.get_current_dir()).map_or_else(PathBuf::new, Path::to_path_buf),
            target: target.map_or_else(PathBuf::new, PathBuf::from),
        }
    }

    /// Whether it is cargo's `subcommand`.
    pub(crate) fn is(&self, subcommand: &str) -> bool {
        self.args.first().is_some_and(|arg| arg == subcommand)
    }

    /// Whether one of its words names `part`.
    pub(crate) fn names(&self, part: &str) -> bool {
        self.args.iter().any(|arg| arg.contains(part))
    }

    /// The one test it runs, by its path in its crate, where it runs one.
    pub(crate) fn test(&self) -> Option<&str> {
        self.after("--exact")
    }

    /// The Rust files under its folder, each with its text on one line, one space between words.
    pub(crate) fn sources(&self) -> Vec<(PathBuf, String)> {
        let files = Disk::files_under(&self.dir, |_| false).unwrap();
        (files.into_iter())
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .map(|path| {
                let text = common::text_of(&path).unwrap_or_default();
                let words: Vec<&str> = text.split_whitespace().collect();
                let file = path.strip_prefix(&self.dir).unwrap().to_path_buf();
                (file, words.join(" "))
            })
            .collect()
    }

    /// Whether a Rust file under its folder holds `text`.
    pub(crate) fn holds(&self, text: &str) -> bool {
        self.sources().iter().any(|(_, held)| held.contains(text))
    }

    /// The argument after `flag`.
    fn after(&self, flag: &str) -> Option<&str> {
        let at = self.args.iter().position(|arg| arg == flag)?;
        self.args.get(at + 1).map(String::as_str)
    }

    /// Its end where it fails: `said` is a test's output, or a build's errors.
    pub(crate) fn failed(&self, said: &str) -> End {
        let by = By::Exit(Exit::Code(101));
        if self.is("test") {
            ended(by, said, "")
        } else {
            ended(by, "", said)
        }
    }

    /// The end of a command still running at its bound.
    pub(crate) fn timed_out() -> End {
        let running = Vec::new();
        ended(By::Bound { running }, "", "")
    }

    /// Its end where it passes. The tools that measure a suite are not installed.
    fn passed(&self) -> End {
        if self.is("llvm-cov") || self.is("mutants") {
            return self.failed("error: no such command");
        }
        // The host reads the pages a doc run leaves.
        if self.is("doc")
            && let Some(package) = self.after("-p")
        {
            let pages = self.target.join("doc").join(package.replace('-', "_"));
            Disk::make_dir(&pages).unwrap();
            let page = Whole("<!DOCTYPE html>".to_owned());
            pages.join("index.html").write_whole(&page).unwrap();
        }
        ended(By::Exit(Exit::Code(0)), "test result: ok. 1 passed", "")
    }
}

/// A run that `by` ended and that printed `out` and `err`.
fn ended(by: By, out: &str, err: &str) -> End {
    let words = |text: &str| Emitted::whole(&Whole(text.to_owned()));
    End::fake(by, Printed::fake(words(out), words(err)))
}
