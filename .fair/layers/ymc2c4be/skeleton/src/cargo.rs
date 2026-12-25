//! The claiming tests' builds and runs by cargo in a scratch workspace, each to a bound.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_os::{Disk, End, Env, WholeFile as _};

use crate::copy::ScratchWorkspace;
use crate::{RunOutcome, TestTarget};

/// A compile-fail check's file, read and written as its text.
struct Source(String);

impl Format for Source {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Source, Fault> {
        todo!()
    }
}

impl Print for Source {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

/// The bound of one build, which in a fresh scratch compiles every dependency.
const BUILD_BOUND: Duration = Duration::from_mins(20);
/// The bound of one test's run.
const TEST_BOUND: Duration = Duration::from_secs(300);
/// The test target a compile-fail check's file is built as, in the copy alone.
const COMPILE_FAIL: &str = "fair_compile_fail";

/// Cargo over one scratch workspace, which knows whether each crate's `src` built.
pub(crate) struct Cargo<'w> {
    workspace: &'w ScratchWorkspace,
    cap_lints: bool,
    src_built: BTreeMap<PathBuf, bool>,
}

impl<'w> Cargo<'w> {
    pub(crate) fn new(workspace: &'w ScratchWorkspace, cap_lints: bool) -> Cargo<'w> {
        todo!()
    }

    /// Builds `target` of the crate at `krate` and runs each of `names` in it alone, by its
    /// exact name, ignored or not.
    pub(crate) fn tests(
        &mut self,
        krate: &Path,
        target: &TestTarget,
        names: &[&str],
    ) -> Vec<RunOutcome> {
        todo!()
    }

    /// The end of `command`, which runs a `what`, where it exited by itself; else why the machine
    /// ended it.
    fn answer(&self, what: &str, command: Command, bound: Duration) -> Result<End, String> {
        todo!()
    }

    /// How the compile-fail check `name` of the crate at `krate` ends, each of its files built in
    /// turn as the test target `tests/fair_compile_fail.rs` of the copy: passed where the rejected
    /// code fails to compile with an error that holds the text its first line states and the
    /// permitted code compiles, failed where the rejected code compiles, and unbuilt where either
    /// fails otherwise, with `src` built where the fault is the check's own, such as a text every
    /// error holds.
    fn compile_fail(&mut self, krate: &Path, name: &str) -> RunOutcome {
        todo!()
    }

    /// Builds `code` as the copy's test target `tests/fair_compile_fail.rs` of the crate at
    /// `krate`: the compiler's error lines where it does not compile, without those that only
    /// count the others, and why it did not run where the build did not end.
    fn build_as_test(&self, krate: &Path, code: &Source) -> Result<Result<(), String>, String> {
        todo!()
    }

    /// Whether the crate at `krate` builds its default targets, its tests left out; else why the
    /// build did not end.
    fn src_builds(&mut self, krate: &Path) -> Result<bool, String> {
        todo!()
    }

    fn command(&self, krate: &Path, target: &TestTarget) -> Command {
        todo!()
    }

    fn cargo(&self, subcommand: &str, krate: &Path) -> Command {
        todo!()
    }
}

/// Appends `--cap-lints=allow` to Cargo's effective rustflags without dropping inherited
/// `CARGO_ENCODED_RUSTFLAGS` or `RUSTFLAGS` values.
fn apply_cap_lints(command: &mut Command, workspace: &ScratchWorkspace) {
    todo!()
}

/// The value of `key` that a cargo command of `workspace` runs with: the workspace's own where it
/// is given one, else this process's.
fn env_of(workspace: &ScratchWorkspace, key: &str) -> Option<String> {
    todo!()
}

/// How the run of the one test `name`, which exited, ended: passed where the harness counts one
/// test passed, whatever stands on the test's own line, and missing where it found none.
fn outcome(end: &End, name: &str) -> RunOutcome {
    todo!()
}

/// Where the test `name` panicked, as `file:line:column`, where the harness printed it. The
/// harness may print the thread's id after its name.
fn panic_site(printed: &str, name: &str) -> Option<String> {
    todo!()
}

/// Whether cargo refused the build because the crate has no such test target.
fn names_no_target(end: &End) -> bool {
    todo!()
}

/// The cause at the root of an error of cargo's own, such as a manifest that does not load: the
/// line under the last `Caused by:` it printed.
pub(crate) fn root_cause(printed: &str) -> Option<&str> {
    todo!()
}

/// The compiler's first error with its place, else how the build ended.
fn first_error(end: &End) -> String {
    todo!()
}
