//! A patch's application to a scratch workspace, once its scope allows each file it changes.

use std::io::Write as _;
use std::process::Command;
use std::time::Duration;

use fair_base::RepoPath;
use fair_form::{Print, Printer};
use fair_os::{Disk, Processes, Run, Runner as _};

use crate::copy::ScratchWorkspace;
use crate::scope::Code;
use crate::{Patch, Scope};

/// The bound of one of git's reads or writes of a patch.
const GIT_BOUND: Duration = Duration::from_secs(60);

/// A patch's diff, printed as it is written to git's standard input.
struct Diff<'p>(&'p str);

impl Print for Diff<'_> {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

/// Why a patch was not applied.
pub(crate) enum Refused {
    /// It leaves its scopes' files or touches a test.
    OutOfScope(String),
    /// It does not apply to the workspace.
    Unapplied(String),
    /// Git did not end by itself, which says nothing of the patch.
    Unanswered(String),
}

/// Applies `patch` to `workspace` once one of `scopes` allows each file it changes, a file it
/// renames among them, and refuses it when it changed a source file's test code.
pub(crate) fn apply(
    workspace: &ScratchWorkspace,
    patch: &Patch,
    scopes: &[Scope],
) -> Result<(), Refused> {
    todo!()
}

/// Runs git with `args` on `diff` in the workspace's copy, which git reads as a folder of no
/// repository; what git printed when it succeeds.
fn git(workspace: &ScratchWorkspace, args: &[&str], diff: &str) -> Result<String, Refused> {
    todo!()
}

/// The files `git apply --numstat -z` lists.
fn changed_paths(listed: &str) -> Result<Vec<RepoPath>, String> {
    todo!()
}
