//! The claiming tests' builds and runs by cargo in a scratch workspace, each to a bound.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_os::{Disk, End, Env, Processes, Run, Runner as _, WholeFile as _};

use crate::copy::ScratchWorkspace;
use crate::{RunOutcome, TestTarget};

/// A compile-fail check's file, read and written as its text.
struct Source(String);

impl Format for Source {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Source, Fault> {
        Ok(Source(raw.text()?.to_owned()))
    }
}

impl Print for Source {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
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
        Cargo {
            workspace,
            cap_lints,
            src_built: BTreeMap::new(),
        }
    }

    /// Builds `target` of the crate at `krate` and runs each of `names` in it alone, by its
    /// exact name, ignored or not.
    pub(crate) fn tests(
        &mut self,
        krate: &Path,
        target: &TestTarget,
        names: &[&str],
    ) -> Vec<RunOutcome> {
        if *target == TestTarget::CompileFail {
            return (names.iter())
                .map(|name| self.compile_fail(krate, name))
                .collect();
        }
        let mut no_run = self.command(krate, target);
        no_run.arg("--no-run");
        let built = match wait(no_run, BUILD_BOUND) {
            Ok(end) if end.succeeded() => Ok(()),
            Ok(end) if names_no_target(&end) => {
                return names.iter().map(|_| RunOutcome::Missing).collect();
            }
            Ok(end) => Err(first_error(&end)),
            Err(reason) => Err(reason),
        };
        if let Err(reason) = built {
            let src = self.src_builds(krate);
            return names
                .iter()
                .map(|_| RunOutcome::Unbuilt {
                    src,
                    reason: reason.clone(),
                })
                .collect();
        }
        names
            .iter()
            .map(|name| {
                let mut run = self.command(krate, target);
                run.args([
                    "--",
                    "--exact",
                    name,
                    "--include-ignored",
                    "--test-threads=1",
                ]);
                match wait(run, TEST_BOUND) {
                    Ok(end) => outcome(&end, name),
                    Err(reason) => RunOutcome::Unbuilt { src: false, reason },
                }
            })
            .collect()
    }

    /// How the compile-fail check `name` of the crate at `krate` ends, each of its files built in
    /// turn as the test target `tests/fair_compile_fail.rs` of the copy: passed where the rejected
    /// code fails to compile with an error that holds the text its first line states and the
    /// permitted code compiles, failed where the rejected code compiles, and unbuilt where either
    /// fails otherwise, with `src` built where the fault is the check's own.
    fn compile_fail(&mut self, krate: &Path, name: &str) -> RunOutcome {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if name.is_empty() || !name.chars().all(plain) {
            return RunOutcome::Missing;
        }
        let crate_dir = self.workspace.root().join(krate);
        let folder = Path::new("tests/compile_fail").join(name);
        let read = |file: &str| match Disk::read::<Source>(&crate_dir.join(&folder).join(file)) {
            Ok(read) => read.present().ok().flatten(),
            Err(_) => None,
        };
        let Some(rejected) = read("rejected.rs") else {
            return RunOutcome::Missing;
        };
        let mistaken = |reason: String| RunOutcome::Unbuilt { src: true, reason };
        let Some(permitted) = read("permitted.rs") else {
            return mistaken("`permitted.rs` is not beside `rejected.rs`".to_owned());
        };
        let expected = (rejected.0.lines().next())
            .and_then(|line| line.trim().strip_prefix("// expect-error:"))
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let Some(expected) = expected else {
            return mistaken(
                "`rejected.rs`'s first line is not `// expect-error: <text>`".to_owned(),
            );
        };
        let built = match self.build_as_test(krate, &rejected) {
            Ok(built) => built,
            Err(reason) => return RunOutcome::Unbuilt { src: false, reason },
        };
        match built {
            Ok(()) => {
                return RunOutcome::Failed {
                    site: Some(format!(
                        "{}/{}/rejected.rs",
                        krate.display(),
                        folder.display()
                    )),
                };
            }
            Err(errors) if !self.src_builds(krate) => {
                return RunOutcome::Unbuilt {
                    src: false,
                    reason: errors,
                };
            }
            Err(errors) if !errors.contains(expected) => {
                return mistaken(format!(
                    "`rejected.rs` fails with no error that holds `{expected}`: {errors}"
                ));
            }
            Err(_) => {}
        }
        match self.build_as_test(krate, &permitted) {
            Ok(Ok(())) => RunOutcome::Passed,
            Ok(Err(errors)) => mistaken(format!("`permitted.rs` does not compile: {errors}")),
            Err(reason) => RunOutcome::Unbuilt { src: false, reason },
        }
    }

    /// Builds `code` as the copy's test target `tests/fair_compile_fail.rs` of the crate at
    /// `krate`: the compiler's error lines where it does not compile, and why it did not run where
    /// the build did not end.
    fn build_as_test(&self, krate: &Path, code: &Source) -> Result<Result<(), String>, String> {
        let file = (self.workspace.root().join(krate))
            .join("tests")
            .join(format!("{COMPILE_FAIL}.rs"));
        file.write_whole(code).map_err(|err| err.to_string())?;
        let no_run = if self.cap_lints {
            // Keep `src/` lint-capped for stubs/patches while restoring full lint checks on the
            // compile-fail test crate itself so lint-based `rejected.rs` probes remain effective.
            let mut cmd = self.cargo("rustc", krate);
            cmd.args([
                "--test",
                COMPILE_FAIL,
                "--profile",
                "test",
                "--",
                "--cap-lints=forbid",
            ]);
            cmd
        } else {
            let mut cmd = self.command(krate, &TestTarget::CompileFail);
            cmd.arg("--no-run");
            cmd
        };
        let end = wait(no_run, BUILD_BOUND);
        Disk::remove_file(&file).map_err(|err| err.to_string())?;
        let end = end?;
        if end.succeeded() {
            return Ok(Ok(()));
        }
        if end.by().at_bound() {
            return Err(format!("the build {}", end.by()));
        }
        let printed = end.printed().err().to_string();
        let errors: Vec<&str> = (printed.lines())
            .filter(|line| line.starts_with("error"))
            .collect();
        Ok(Err(
            if errors.is_empty() || root_cause(&printed).is_some() {
                first_error(&end)
            } else {
                errors.join("\n")
            },
        ))
    }

    /// Whether the crate at `krate` builds its default targets, its tests left out.
    fn src_builds(&mut self, krate: &Path) -> bool {
        if let Some(built) = self.src_built.get(krate) {
            return *built;
        }
        let built = wait(self.cargo("build", krate), BUILD_BOUND).is_ok_and(|end| end.succeeded());
        self.src_built.insert(krate.to_path_buf(), built);
        built
    }

    fn command(&self, krate: &Path, target: &TestTarget) -> Command {
        let mut command = self.cargo("test", krate);
        match target {
            TestTarget::Lib => command.arg("--lib"),
            TestTarget::Test(file) => command.args(["--test", file]),
            TestTarget::Bin(name) => command.args(["--bin", name]),
            TestTarget::CompileFail => command.args(["--test", COMPILE_FAIL]),
        };
        command
    }

    fn cargo(&self, subcommand: &str, krate: &Path) -> Command {
        let crate_dir = self.workspace.root().join(krate);
        let target = if self.cap_lints {
            self.workspace.cache_dir("target-capped")
        } else {
            self.workspace.beside("target")
        };
        let mut command = self.workspace.cargo();
        command
            .arg(subcommand)
            .args(["--offline", "--color=never", "--manifest-path"])
            .arg(crate_dir.join("Cargo.toml"))
            .current_dir(&crate_dir)
            .env("CARGO_TARGET_DIR", &target)
            .env("CARGO_BUILD_BUILD_DIR", &target);
        if self.cap_lints {
            apply_cap_lints(&mut command, self.workspace);
        }
        command
    }
}

/// Appends `--cap-lints=allow` to Cargo's effective rustflags without dropping inherited
/// `CARGO_ENCODED_RUSTFLAGS` or `RUSTFLAGS` values.
fn apply_cap_lints(command: &mut Command, workspace: &ScratchWorkspace) {
    let encoded = env_of(workspace, "CARGO_ENCODED_RUSTFLAGS");
    if let Some(existing) = encoded.filter(|s| !s.is_empty()) {
        command.env(
            "CARGO_ENCODED_RUSTFLAGS",
            format!("{existing}\x1f--cap-lints=allow"),
        );
        return;
    }
    command.env_remove("CARGO_ENCODED_RUSTFLAGS");
    let plain = env_of(workspace, "RUSTFLAGS");
    let flags = match plain {
        Some(existing) if !existing.trim().is_empty() => format!("{existing} --cap-lints=allow"),
        _ => "--cap-lints=allow".to_owned(),
    };
    command.env("RUSTFLAGS", flags);
}

/// The value of `key` that a cargo command of `workspace` runs with: the workspace's own where it
/// is given one, else this process's.
fn env_of(workspace: &ScratchWorkspace, key: &str) -> Option<String> {
    match workspace.env(key) {
        Some(value) => Some(value.to_owned()),
        None => (Env::read::<Source>(key).present().ok().flatten()).map(|text| text.0),
    }
}

/// Runs `command` to `bound`; why it did not start, if it did not.
fn wait(command: Command, bound: Duration) -> Result<End, String> {
    Processes
        .wait(Run::new(command, bound))
        .map_err(|err| format!("cargo did not start: {err}"))
}

/// How the run of the one test `name` ended.
fn outcome(end: &End, name: &str) -> RunOutcome {
    let printed = end.printed().out().to_string();
    let verdict = printed.lines().find_map(|line| {
        line.strip_prefix("test ")?
            .strip_prefix(name)?
            .strip_prefix(" ... ")
            .map(str::trim)
    });
    match verdict {
        Some("ok") if end.succeeded() => RunOutcome::Passed,
        None if end.succeeded() && printed.contains("running 0 tests") => RunOutcome::Missing,
        _ => RunOutcome::Failed {
            site: panic_site(&printed, name),
        },
    }
}

/// Where the test `name` panicked, as `file:line:column`, where the harness printed it. The
/// harness may print the thread's id after its name.
fn panic_site(printed: &str, name: &str) -> Option<String> {
    printed.lines().find_map(|line| {
        let (thread, at) = line
            .strip_prefix("thread '")?
            .strip_prefix(name)?
            .strip_prefix('\'')?
            .split_once(" panicked at ")?;
        let id = thread.trim().trim_start_matches('(').trim_end_matches(')');
        id.chars()
            .all(|c| c.is_ascii_digit())
            .then(|| at.trim_end_matches(':').to_owned())
    })
}

/// Whether cargo refused the build because the crate has no such test target.
fn names_no_target(end: &End) -> bool {
    let printed = end.printed().err().to_string();
    [
        "no test target named",
        "no bin target named",
        "no library targets found",
    ]
    .iter()
    .any(|refusal| printed.contains(refusal))
}

/// The cause at the root of an error of cargo's own, such as a manifest that does not load: the
/// line under the last `Caused by:` it printed.
pub(crate) fn root_cause(printed: &str) -> Option<&str> {
    let (_, cause) = printed.rsplit_once("\nCaused by:\n")?;
    cause.lines().next().map(str::trim)
}

/// The compiler's first error with its place, else how the build ended.
fn first_error(end: &End) -> String {
    if end.by().at_bound() {
        return format!("the build {}", end.by());
    }
    let printed = end.printed().err().to_string();
    let mut lines = printed.lines();
    let Some(error) = lines.find(|line| line.starts_with("error")) else {
        return format!("the build {}", end.by());
    };
    let place = lines
        .next()
        .and_then(|line| line.trim().strip_prefix("--> "));
    if let Some(place) = place {
        return format!("{error} at {place}");
    }
    match root_cause(&printed) {
        Some(root) => format!("{error}: {root}"),
        None => error.to_owned(),
    }
}
