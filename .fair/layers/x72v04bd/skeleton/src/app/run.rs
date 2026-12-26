//! Each command, run on the jobs of this machine and the plugin, with the
//! exit code it ends with.

use std::io::{self, Write as _};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser as _;
use fair_agent::{EnvSessionSide, SessionSide};
use fair_base::JobHash;
use fair_mcp::{Carry, Plugin};
use fair_os::{Disk, Places};
use fair_project::TableMerge;

use super::design;
use super::error::Error;
use super::trials;
use super::wiring::{LocalSessionSide, jobs, plugin, serving_jobs};
use crate::cli::{Cli, Command, DesignArgs, DesignOp, MergeArgs, MergeOp, VERSION};

/// Runs the command the command line names, and gives its exit code.
pub(crate) fn main() -> ExitCode {
    todo!()
}

/// Prints the help or the version a line asks for, or why the line does not read, and gives its exit code. Help or a version that could not be printed fails.
fn answer_line(unrun: &clap::Error) -> ExitCode {
    todo!()
}

/// The exit code of a command that says whether it passed.
fn exit(result: Result<bool, Error>) -> ExitCode {
    todo!()
}

fn print_version() -> io::Result<()> {
    todo!()
}

/// Runs `command`, and gives its exit code.
fn run(command: Command) -> Result<ExitCode, Error> {
    todo!()
}

/// Merges one table, says on stderr what a person has to know of it, and exits as git's config reads it: 0 settled, 1 with rows left between conflict markers, 2 with the file as it was.
fn run_merge_driver(of: fair_project::MergeOf<'_>) -> ExitCode {
    todo!()
}

/// Runs a `design` op, and says whether it passed.
fn run_design(op: DesignOp) -> Result<bool, Error> {
    todo!()
}

/// Builds [`fair_lang::ProverLimits`] from optional CLI limit overrides.
const fn prover_limits(
    work_limit: Option<std::num::NonZeroU64>,
    timeline_limit: Option<std::num::NonZeroUsize>,
) -> fair_lang::ProverLimits {
    todo!()
}

/// Runs `check NAME [WORDS]` from `dir`, reading the call once by `fair_run::CheckCall::read`, printing the run as text or as `json`, whole or `cut` as an agent's context keeps it, and exits as its verdict says: 0 passed, 1 failed, 2 no verdict, by `CheckEnd::exit_code`.
fn run_check(
    dir: &Path,
    json: bool,
    cut: bool,
    limits: fair_lang::ProverLimits,
    name: &str,
    words: Vec<String>,
) -> Result<ExitCode, Error> {
    todo!()
}

/// Lists the current repository's orphaned jobs, or removes one.
fn run_orphans(remove: Option<JobHash>) -> Result<bool, Error> {
    todo!()
}

fn run_mcp(carry: Option<&str>) -> Result<(), Error> {
    todo!()
}

/// Normalizes an optional `--socket` path so relative paths resolve against the current working directory.
fn normalize_socket_path(socket: Option<&Path>) -> Result<Option<std::path::PathBuf>, Error> {
    todo!()
}

/// Serves an external work-slot host on `socket` (or the checkout's default socket) until its job finished; a host that ended before that is a failure.
fn run_serve(dir: &Path, socket: Option<&Path>, paused: bool) -> Result<bool, Error> {
    todo!()
}
