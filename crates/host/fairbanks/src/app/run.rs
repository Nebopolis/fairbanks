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

use super::design::{self, Compared};
use super::error::Error;
use super::trials;
use super::wiring::{LocalSessionSide, jobs, plugin, serving_jobs};
use crate::cli::{
    Cli, Command, DesignArgs, DesignOp, MergeArgs, MergeOp, OutsideArgs, ScratchArgs, VERSION,
};

/// Runs the command the command line names, and gives its exit code.
pub(crate) fn main() -> ExitCode {
    let line = Cli::try_parse();
    // Git runs the driver, and the plugin of a session around git has no say in it.
    let by_git = matches!(
        line,
        Ok(Cli {
            command: Command::Merge(MergeArgs {
                op: MergeOp::Driver { .. }
            })
        })
    );
    if !by_git && let Err(err) = fair_protocol::check_plugin_protocol() {
        let asks_check = matches!(
            line,
            Ok(Cli {
                command: Command::Check { .. }
            })
        );
        let code = exit(Err(Error::Host(err.into())));
        // A check that did not run has no verdict.
        return if asks_check { ExitCode::from(2) } else { code };
    }
    match line {
        Ok(cli) => run(cli.command).unwrap_or_else(|err| exit(Err(err))),
        Err(unrun) => answer_line(&unrun),
    }
}

/// Prints the help or the version a line asks for, or why the line does not read, and gives its exit code. Help or a version that could not be printed fails.
fn answer_line(unrun: &clap::Error) -> ExitCode {
    let printed = unrun.print().and_then(|()| io::stdout().flush());
    match printed {
        _ if unrun.use_stderr() => ExitCode::from(2),
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => exit(Err(why.into())),
    }
}

/// The exit code of a command that says whether it passed.
fn exit(result: Result<bool, Error>) -> ExitCode {
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            fair_mcp::warn(err);
            ExitCode::FAILURE
        }
    }
}

fn print_version() -> io::Result<()> {
    writeln!(io::stdout().lock(), "fairbanks {VERSION}")
}

/// Runs `command`, and gives its exit code.
fn run(command: Command) -> Result<ExitCode, Error> {
    let here = Path::new(".");
    let passed = match command {
        Command::Design(DesignArgs { op }) => run_design(op),
        Command::Lift(args) => super::lift::lift(&args, &mut io::stdout().lock()).map(|()| true),
        Command::Scratch(ScratchArgs { op }) => super::scratch::run(op, &mut io::stdout().lock()),
        Command::Merge(MergeArgs { op }) => match op {
            MergeOp::Setup { dir } => {
                let set_up = fair_project::merge_by_row(&dir, &jobs()?.opening()?)?;
                set_up.print(&mut io::stdout().lock())?;
                Ok(true)
            }
            MergeOp::Driver {
                base,
                ours,
                theirs,
                path,
            } => {
                let of = fair_project::MergeOf {
                    base: &base,
                    ours: &ours,
                    theirs: &theirs,
                    at: &path,
                };
                return Ok(run_merge_driver(of));
            }
        },
        Command::Commit { message, paths } => {
            let committed = jobs()?.commit(here, message.as_ref(), &paths)?;
            writeln!(io::stdout().lock(), "Committed {committed}.")?;
            Ok(true)
        }
        Command::Check {
            dir,
            json,
            cut,
            work_limit,
            timeline_limit,
            part,
            outside,
            name,
            words,
        } => {
            let limits = prover_limits(work_limit, timeline_limit);
            let asking = fair_run::Asking { limits, part };
            match run_check(&dir, json, cut, asking, &outside, &name, words) {
                Ok(code) => return Ok(code),
                Err(err) => {
                    fair_mcp::warn(err);
                    return Ok(ExitCode::from(2));
                }
            }
        }
        Command::Checks { dir } => list_checks(&dir),
        Command::Attention => {
            let attention = jobs()?.attention(here)?;
            write!(io::stdout().lock(), "{attention}")?;
            Ok(attention.is_whole())
        }
        Command::Why { at: (path, line) } => {
            let why = jobs()?.why(here, &path, line)?;
            write!(io::stdout().lock(), "{why}")?;
            Ok(why.is_whole())
        }
        Command::Orphans { remove } => run_orphans(remove),
        // A restart passes what the process carries, and `--check` only reads it.
        Command::Mcp { carry, check: true } => {
            if let Some(carry) = carry {
                carry.parse::<Carry>()?;
            }
            Ok(true)
        }
        Command::Mcp {
            carry,
            check: false,
        } => run_mcp(carry.as_deref()).map(|()| true),
        Command::Serve {
            dir,
            socket,
            paused,
            deliverables,
        } => run_serve(&dir, socket.as_deref(), paused, deliverables),
        Command::Version => {
            print_version()?;
            Ok(true)
        }
    };
    Ok(exit(passed))
}

/// Merges one table, says on stderr what a person has to know of it, and exits as git's config reads it: 0 settled, 1 with rows left between conflict markers, 2 with the file as it was.
fn run_merge_driver(of: fair_project::MergeOf<'_>) -> ExitCode {
    let merged = match fair_project::merge_table(of) {
        Ok(merged) => merged,
        Err(err) => {
            fair_mcp::warn(Error::from(err));
            return ExitCode::from(2);
        }
    };
    let _ = write!(io::stderr().lock(), "{merged}");
    match merged.merge {
        TableMerge::Settled => ExitCode::SUCCESS,
        TableMerge::Met => ExitCode::from(1),
        TableMerge::Unread => ExitCode::from(2),
    }
}

/// Runs a `design` op, and says whether it passed.
fn run_design(op: DesignOp) -> Result<bool, Error> {
    // The threads that decide goals say how far they are on standard error.
    let (mut out, mut err) = (io::stdout().lock(), io::stderr());
    Ok(match op {
        DesignOp::Fmt { dir, check } => design::fmt(&dir, check, &mut out, &mut err)?,
        DesignOp::Surface {
            dir,
            deliverable,
            with_ties,
        } => design::surface(&dir, deliverable.as_deref(), with_ties, &mut out, &mut err)?,
        DesignOp::Obligations {
            dir,
            deliverable: None,
            ..
        } => design::obligations(&dir, &mut out, &mut err)?,
        DesignOp::Obligations {
            dir,
            deliverable: Some(deliverable),
            json,
            against,
        } => design::sorted_of(
            &dir,
            &deliverable,
            against.as_deref(),
            json,
            &mut out,
            &mut err,
        )?,
        DesignOp::Poke {
            dir,
            changed: true,
            base,
            ..
        } => trials::poke_changed(&dir, base.as_deref(), &mut out)?,
        DesignOp::Poke { dir, scope, .. } => trials::poke(&dir, scope.as_deref(), &mut out)?,
        DesignOp::Walk { dir, scope } => trials::walk(&dir, scope.as_deref(), &mut out)?,
        DesignOp::Map { dir, unproved } => design::map(&dir, unproved, &mut out, &mut err)?,
        DesignOp::Blind { dir, out: to } => trials::blind(&dir, &to, &mut out)?,
        DesignOp::Audit {
            dir,
            dangling,
            crate_filter,
        } => design::audit(&dir, dangling, crate_filter.as_deref(), &mut out, &mut err)?,
        DesignOp::WriteTraces { dir, out: to } => {
            design::write_traces(&dir, &to, &mut out, &mut err)?
        }
        DesignOp::WriteSuites { dir, out: to } => {
            design::write_suites(&dir, &to, &mut out, &mut err)?
        }
        DesignOp::View { dir, view, output } => {
            design::view(&dir, &view, &output, &mut out, &mut err)?
        }
        DesignOp::Reference { topic } => {
            jobs()?.design_reference(topic.as_ref(), &mut out, &mut err)?
        }
        DesignOp::Tool(tool) => jobs()?.design_tool(tool, &mut out, &mut err)?,
    })
}

/// Builds `fair_lang::ProverLimits` from optional CLI limit overrides.
const fn prover_limits(
    work_limit: Option<std::num::NonZeroU64>,
    timeline_limit: Option<std::num::NonZeroUsize>,
) -> fair_lang::ProverLimits {
    let limits = fair_lang::ProverLimits::defaults();
    let limits = match work_limit {
        Some(budget) => limits.with_work_budget(budget),
        None => limits,
    };
    match timeline_limit {
        Some(points) => limits.with_timeline_points(points),
        None => limits,
    }
}

/// Runs `check NAME [WORDS]` from `dir`, reading the call once by `fair_run::CheckCall::read`, printing the run as text or as `json`, whole or `cut` as an agent's context keeps it, and exits as its verdict says: 0 passed, 1 failed, 2 no verdict, by `CheckEnd::exit_code`. The design is also compared with what `outside` names, before the check, so a call with nothing to compare is refused at once. What departs is printed after the check, and a check that passed then exits 1.
fn run_check(
    dir: &Path,
    json: bool,
    cut: bool,
    asking: fair_run::Asking,
    outside: &OutsideArgs,
    name: &str,
    words: Vec<String>,
) -> Result<ExitCode, Error> {
    let refused = |why| Error::from(io::Error::new(io::ErrorKind::InvalidInput, why));
    let has_words = !words.is_empty();
    let call = fair_run::CheckCall::read(name, words)?;
    let of_any_check = asking.is_default() && outside.is_empty();
    if !(of_any_check || call.check().is_design()) {
        return Err(refused(
            "--work-limit, --timeline-limit, --part, --traces and the probe options apply only to `check design`",
        ));
    }
    if asking.part.is_some() && has_words {
        return Err(refused(
            "--part asks one part of the whole design's goals, so it takes no node or folder",
        ));
    }
    let jobs = jobs()?;
    let compared = if outside.is_empty() {
        None
    } else {
        Some(Compared::of(&jobs.design_dir(dir)?, outside)?)
    };
    let (mut out, mut err) = (io::stdout().lock(), io::stderr());
    let result = jobs.check(dir, call, asking, &mut |check| {
        let _ = writeln!(err, "still waiting on {check}...");
    })?;
    let result = if cut { result.cut() } else { result };
    if json {
        serde_json::to_writer(&mut out, &result).map_err(io::Error::other)?;
        writeln!(out)?;
    } else {
        writeln!(out, "{}: {}", result.check(), result.what_happened())?;
        let excerpt = fair_base::Plainly(&result.excerpt()).to_string();
        if !excerpt.is_empty() {
            writeln!(out, "{excerpt}")?;
        }
    }
    let code = result.outcome().exit_code();
    let Some(compared) = compared else {
        return Ok(ExitCode::from(code));
    };
    out.write_all(&compared.out)?;
    out.flush()?;
    err.write_all(&compared.err)?;
    Ok(if code == 0 {
        exit(Ok(compared.agrees))
    } else {
        ExitCode::from(code)
    })
}

/// Prints each check that `check` runs from `dir` by its name, with the command it runs after a tab.
fn list_checks(dir: &Path) -> Result<bool, Error> {
    let mut out = io::stdout().lock();
    for ask in jobs()?.checks(dir)? {
        match ask.command() {
            Some(command) => writeln!(out, "{}\t{command}", ask.check())?,
            None => writeln!(out, "{}", ask.check())?,
        }
    }
    Ok(true)
}

/// Lists the current repository's orphaned jobs, or removes one.
fn run_orphans(remove: Option<JobHash>) -> Result<bool, Error> {
    let here = Places::working()?;
    let jobs = jobs()?;
    let mut out = io::stdout().lock();
    if let Some(job) = remove {
        let removed = jobs.remove(&here, job)?;
        writeln!(out, "Removed {removed}.")?;
    } else {
        let left = jobs.orphans(&here)?;
        if left.is_empty() {
            writeln!(out, "No orphaned jobs.")?;
        } else {
            for job in left {
                writeln!(out, "{job}")?;
            }
        }
    }
    Ok(true)
}

fn run_mcp(carry: Option<&str>) -> Result<(), Error> {
    let cwd = Disk::real(&Places::working()?);
    // A carry this build cannot read still leaves a working server.
    let carry = carry.and_then(|text| text.parse::<Carry>().map_err(fair_mcp::warn).ok());
    let runtime: Arc<dyn SessionSide> =
        match EnvSessionSide::from_env().map_err(fair_host::Error::from)? {
            Some(env_side) => Arc::new(env_side),
            None => Arc::new(LocalSessionSide::current()),
        };
    plugin(serving_jobs()?, runtime).serve(&cwd, carry, Plugin::stdin(), io::stdout())?;
    Ok(())
}

/// Normalizes an optional `--socket` path so relative paths resolve against the current working directory.
fn normalize_socket_path(socket: Option<&Path>) -> Result<Option<std::path::PathBuf>, Error> {
    let Some(path) = socket else {
        return Ok(None);
    };
    if path.is_absolute() {
        return Ok(Some(path.to_path_buf()));
    }
    Ok(Some(Disk::real(&Places::working()?).join(path)))
}

/// Serves an external work-slot host on `socket` (or the checkout's default socket) until its job finished; a host that ended before that is a failure.
fn run_serve(
    dir: &Path,
    socket: Option<&Path>,
    paused: bool,
    deliverables: Vec<String>,
) -> Result<bool, Error> {
    let deliverables = (!deliverables.is_empty())
        .then(|| fair_protocol::Active::try_from(deliverables))
        .transpose()
        .map_err(|why| io::Error::new(io::ErrorKind::InvalidInput, why.to_string()))?;
    let resolved = Disk::resolved(dir)?.ok_or_else(|| {
        Error::Host(
            fair_protocol::Error::from(fair_protocol::CallRefused::NoCheckout(dir.to_path_buf()))
                .into(),
        )
    })?;
    let socket = normalize_socket_path(socket)?;
    let jobs = serving_jobs()?;
    let started = fair_protocol::OnDisk
        .serve_at(
            &resolved,
            socket.as_deref(),
            jobs.as_ref(),
            fair_protocol::StartAsk {
                mode: Some(fair_protocol::HostMode::External),
                deliverables,
            },
            paused,
        )
        .map_err(fair_host::Error::from)?
        .ok_or_else(|| {
            Error::Host(fair_protocol::Error::from(fair_protocol::CallRefused::ClaimHeld).into())
        })?;
    let _ = fair_protocol::UserDir::current().note(&resolved);
    let mut out = io::stdout().lock();
    writeln!(out, "{}", started.socket.socket_path().display())?;
    out.flush()?;
    drop(out);
    if started.socket.wait_finished() {
        Ok(true)
    } else {
        Err(Error::Host(
            fair_protocol::Error::from(fair_protocol::Halted::Host).into(),
        ))
    }
}
