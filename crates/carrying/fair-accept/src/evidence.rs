//! Mechanical review evidence over a crate and its test suite: uncovered lines and partial
//! branches from `cargo-llvm-cov`, and surviving mutants from `cargo-mutants`, each run inside a
//! bounded scratch copy. Missing external tools report [`Unmeasured::Absent`] rather than passing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_code::SourceText;
use fair_form::{Json, Toml};
use fair_os::{By, Disk, End, Exit, Processes, Run, Runner};
use serde::Deserialize;

use crate::cargo::root_cause;
use crate::copy::{ScratchWorkspace, Workspace, cargo_with};

/// Timeout for quick `--version` tool probes.
const PROBE_BOUND: Duration = Duration::from_secs(15);

/// Why mechanical evidence could not be gathered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmeasured {
    /// A required external tool or toolchain component is not installed.
    Absent {
        /// The missing tool name.
        tool: &'static str,
        /// Command to install the missing tool.
        install: &'static str,
    },
    /// The tool was present, but execution, timeout, or report decoding failed.
    Failed(String),
}

impl fmt::Display for Unmeasured {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unmeasured::Absent { tool, install } => {
                write!(f, "`{tool}` is not installed (install with `{install}`)")
            }
            Unmeasured::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Unmeasured {}

/// Uncovered source lines and partially covered lines (branches/regions) of one source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unrun {
    /// Source file path relative to the crate root.
    pub file: PathBuf,
    /// One-based line numbers whose executable regions all had zero hits.
    pub lines: Vec<u32>,
    /// One-based line numbers with both executed and unexecuted non-gap regions.
    pub partial_lines: Vec<u32>,
}

impl fmt::Display for Unrun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.file.display())?;
        if !self.lines.is_empty() {
            write!(f, " unrun lines {}", compact_ranges(&self.lines))?;
        }
        if !self.partial_lines.is_empty() {
            if !self.lines.is_empty() {
                f.write_str(";")?;
            }
            write!(f, " partial lines {}", compact_ranges(&self.partial_lines))?;
        }
        Ok(())
    }
}

/// Optional file and item filters that bound a mutation run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MutantLimit {
    /// Crate-relative source file paths (for example `src/lib.rs`), mapped to workspace-relative
    /// paths for `cargo mutants -f`.
    pub files: Vec<PathBuf>,
    /// Item regex patterns passed to `cargo mutants -F`.
    pub items: Vec<String>,
}

/// One surviving mutant that the crate's test suite failed to kill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mutant {
    /// Source file path relative to the crate root.
    pub file: PathBuf,
    /// One-based start line of the mutation.
    pub line: u32,
    /// Human-readable description of the surviving mutation.
    pub change: String,
}

impl fmt::Display for Mutant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file.display(), self.line, self.change)
    }
}

/// Categorized outcome of a bounded mutation run, keeping timeouts and unviable mutants apart from
/// surviving mutants.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MutationReport {
    /// Mutants that compiled and survived the test suite.
    pub survivors: Vec<Mutant>,
    /// Mutants killed by the test suite.
    pub caught: usize,
    /// Mutants that failed to compile.
    pub unviable: usize,
    /// Mutants that hit the per-mutant timeout.
    pub timeouts: usize,
}

impl fmt::Display for MutationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "mutants: {} survived, {} caught, {} unviable, {} timed out",
            self.survivors.len(),
            self.caught,
            self.unviable,
            self.timeouts
        )?;
        for mutant in &self.survivors {
            writeln!(f, "  {mutant}")?;
        }
        Ok(())
    }
}

/// Checks whether `cargo-llvm-cov` is available to a cargo command given `env`, without copying any workspace files.
///
/// # Errors
/// Returns [`Unmeasured::Absent`] if `cargo-llvm-cov` is missing or [`Unmeasured::Failed`] if the
/// version probe fails.
pub fn probe_coverage(env: &[(String, String)]) -> Result<(), Unmeasured> {
    probe_coverage_with(&Processes, env)
}

/// Checks whether `cargo-mutants` is available to a cargo command given `env`, without copying any workspace files.
///
/// # Errors
/// Returns [`Unmeasured::Absent`] if `cargo-mutants` is missing or [`Unmeasured::Failed`] if the
/// version probe fails.
pub fn probe_mutants(env: &[(String, String)]) -> Result<(), Unmeasured> {
    probe_mutants_with(&Processes, env)
}

fn probe_coverage_with(runner: &dyn Runner, env: &[(String, String)]) -> Result<(), Unmeasured> {
    probe_tool(
        (runner, env),
        "cargo-llvm-cov",
        &["llvm-cov", "--version"],
        "cargo install --locked cargo-llvm-cov && rustup component add llvm-tools",
    )
}

fn probe_mutants_with(runner: &dyn Runner, env: &[(String, String)]) -> Result<(), Unmeasured> {
    probe_tool(
        (runner, env),
        "cargo-mutants",
        &["mutants", "--version"],
        "cargo install --locked cargo-mutants",
    )
}

/// Runs `cargo-llvm-cov --json` over the crate at `krate` inside a scratch copy of `workspace`,
/// returning per-file uncovered lines and partially covered lines under `<krate>/src/`.
///
/// # Errors
/// Returns [`Unmeasured::Absent`] if `cargo-llvm-cov` or `llvm-tools` is missing, or
/// [`Unmeasured::Failed`] if the build, run, timeout, or JSON decode fails.
pub fn uncovered(
    workspace: Workspace<'_>,
    krate: &Path,
    bound: Duration,
) -> Result<Vec<Unrun>, Unmeasured> {
    uncovered_with(&Processes, workspace, krate, bound)
}

/// Runs `cargo-mutants` over the crate at `krate` inside a scratch copy of `workspace`, limited by
/// `limit` and `bound`, and returns surviving mutants alongside caught, unviable, and timeout counts.
///
/// # Errors
/// Returns [`Unmeasured::Absent`] if `cargo-mutants` is missing, or [`Unmeasured::Failed`] if
/// execution, timeout, baseline failure, or outcome decoding fails.
pub fn survivors(
    workspace: Workspace<'_>,
    krate: &Path,
    limit: &MutantLimit,
    bound: Duration,
) -> Result<MutationReport, Unmeasured> {
    survivors_with(&Processes, workspace, krate, limit, bound)
}

fn uncovered_with(
    runner: &dyn Runner,
    workspace: Workspace<'_>,
    krate: &Path,
    bound: Duration,
) -> Result<Vec<Unrun>, Unmeasured> {
    probe_coverage_with(runner, workspace.env())?;
    let crates = BTreeSet::from([krate.to_path_buf()]);
    let copy = ScratchWorkspace::new(workspace, &crates).map_err(Unmeasured::Failed)?;
    let crate_dir = copy.root().join(krate);
    let target = copy.cache_dir("llvm-cov-target");
    let out_json = copy.beside("llvm-cov.json");
    Disk::remove_file(&out_json).map_err(|err| Unmeasured::Failed(err.to_string()))?;
    let _cleanup = RemovePath::file(out_json.clone());

    let mut cmd = copy.cargo();
    cmd.args([
        "llvm-cov",
        "--json",
        "--offline",
        "--color=never",
        "--manifest-path",
    ])
    .arg(crate_dir.join("Cargo.toml"))
    .arg("--tests")
    .arg("--output-path")
    .arg(&out_json)
    .current_dir(&crate_dir)
    .env("CARGO_TARGET_DIR", &target)
    .env("CARGO_BUILD_BUILD_DIR", &target)
    .env("CARGO_LLVM_COV_SETUP", "no");
    let end = run_bounded(runner, cmd, bound, "cargo-llvm-cov")?;
    if !end.succeeded() {
        let stderr = end.printed().err().to_string();
        if end.by().exited_with_code()
            && (stderr.contains("failed to find llvm-tools")
                || stderr.contains("llvm-tools-preview"))
        {
            return Err(Unmeasured::Absent {
                tool: "llvm-tools",
                install: "rustup component add llvm-tools",
            });
        }
        return Err(Unmeasured::Failed(format!(
            "cargo-llvm-cov failed ({}): {}",
            end.by(),
            first_stderr_line(&stderr)
        )));
    }
    let read = Disk::read::<Json<LlvmCovExport>>(&out_json)
        .map_err(|err| Unmeasured::Failed(format!("could not read llvm-cov.json: {err}")))?;
    let Some(Json(export)) = read
        .present()
        .map_err(|err| Unmeasured::Failed(format!("invalid cargo-llvm-cov JSON: {err}")))?
    else {
        return Err(Unmeasured::Failed(
            "cargo-llvm-cov wrote no JSON output file".to_owned(),
        ));
    };
    Ok(summarize_llvm_cov(export, &crate_dir))
}

fn survivors_with(
    runner: &dyn Runner,
    workspace: Workspace<'_>,
    krate: &Path,
    limit: &MutantLimit,
    bound: Duration,
) -> Result<MutationReport, Unmeasured> {
    probe_mutants_with(runner, workspace.env())?;
    let crates = BTreeSet::from([krate.to_path_buf()]);
    let copy = ScratchWorkspace::new(workspace, &crates).map_err(Unmeasured::Failed)?;
    let crate_dir = copy.root().join(krate);
    let cargo_ws = enclosing_cargo_workspace(copy.root(), &crate_dir);
    let crate_rel_to_ws = crate_dir
        .strip_prefix(&cargo_ws)
        .unwrap_or_else(|_| Path::new(""))
        .to_path_buf();
    let target = copy.cache_dir("mutants-target");
    let out_dir = copy.beside("mutants-out");
    Disk::remove_dir(&out_dir).map_err(|err| Unmeasured::Failed(err.to_string()))?;
    Disk::make_dir(&out_dir).map_err(|err| Unmeasured::Failed(err.to_string()))?;
    let _cleanup = RemovePath::dir(out_dir.clone());

    let mut cmd = copy.cargo();
    cmd.args([
        "mutants",
        "--in-place",
        "--no-times",
        "--colors=never",
        "--cargo-arg=--offline",
        "--manifest-path",
    ])
    .arg(crate_dir.join("Cargo.toml"))
    .arg("--output")
    .arg(&out_dir);
    for file in &limit.files {
        let mapped = if crate_rel_to_ws.as_os_str().is_empty() {
            file.clone()
        } else {
            crate_rel_to_ws.join(file)
        };
        cmd.arg("-f").arg(mapped);
    }
    for item in &limit.items {
        cmd.arg("-F").arg(item);
    }
    cmd.current_dir(&crate_dir)
        .env("CARGO_TARGET_DIR", &target)
        .env("CARGO_BUILD_BUILD_DIR", &target);

    let end = run_bounded(runner, cmd, bound, "cargo-mutants")?;
    let exit_code = match end.by() {
        By::Exit(Exit::Code(code @ (0 | 2 | 3))) => *code,
        other => {
            let stderr = end.printed().err().to_string();
            return Err(Unmeasured::Failed(format!(
                "cargo-mutants failed ({other}): {}",
                first_stderr_line(&stderr)
            )));
        }
    };
    let outcomes_path = out_dir.join("mutants.out").join("outcomes.json");
    let read = Disk::read::<Json<MutantsOutcomes>>(&outcomes_path)
        .map_err(|err| Unmeasured::Failed(format!("could not read outcomes.json: {err}")))?;
    let Some(Json(outcomes)) = read
        .present()
        .map_err(|err| Unmeasured::Failed(format!("invalid outcomes.json: {err}")))?
    else {
        if exit_code == 0 {
            return Ok(MutationReport::default());
        }
        let stderr = end.printed().err().to_string();
        return Err(Unmeasured::Failed(format!(
            "cargo-mutants wrote no outcomes.json ({}): {}",
            end.by(),
            first_stderr_line(&stderr)
        )));
    };
    summarize_mutants(outcomes, &crate_rel_to_ws)
}

/// Removes a temporary file or directory in the scratch slot on drop.
struct RemovePath {
    path: PathBuf,
    is_dir: bool,
}

impl RemovePath {
    fn file(path: PathBuf) -> RemovePath {
        RemovePath {
            path,
            is_dir: false,
        }
    }

    fn dir(path: PathBuf) -> RemovePath {
        RemovePath { path, is_dir: true }
    }
}

impl Drop for RemovePath {
    fn drop(&mut self) {
        if self.is_dir {
            let _ = Disk::remove_dir(&self.path);
        } else {
            let _ = Disk::remove_file(&self.path);
        }
    }
}

#[derive(Deserialize)]
struct WorkspaceManifest {
    workspace: Option<serde::de::IgnoredAny>,
}

/// Walks up from `crate_dir` to `stop_at` looking for the nearest Cargo `[workspace]` manifest,
/// returning `crate_dir` when the crate is standalone.
fn enclosing_cargo_workspace(stop_at: &Path, crate_dir: &Path) -> PathBuf {
    let mut current = Some(crate_dir);
    while let Some(dir) = current {
        let manifest = dir.join("Cargo.toml");
        if let Ok(read) = Disk::read::<Toml<WorkspaceManifest>>(&manifest)
            && let Ok(Some(Toml(doc))) = read.present()
            && doc.workspace.is_some()
        {
            return dir.to_path_buf();
        }
        if dir == stop_at {
            break;
        }
        current = dir.parent();
    }
    crate_dir.to_path_buf()
}

/// Whether cargo runs `tool`: absent where the probe ends with a code of failure, and failed where it does not start or end by itself.
pub(crate) fn probe_tool(
    (runner, env): (&dyn Runner, &[(String, String)]),
    tool: &'static str,
    cargo_args: &[&str],
    install: &'static str,
) -> Result<(), Unmeasured> {
    let mut cmd = cargo_with(env);
    cmd.args(cargo_args);
    match runner.wait(Run::new(cmd, PROBE_BOUND)) {
        Ok(end) if end.succeeded() => Ok(()),
        Ok(end) if end.by().exited_with_code() => Err(Unmeasured::Absent { tool, install }),
        Ok(end) => Err(Unmeasured::Failed(format!(
            "probing `{tool}` ended abnormally ({})",
            end.by()
        ))),
        Err(err) => Err(Unmeasured::Failed(format!(
            "could not start `cargo` to probe `{tool}`: {err}"
        ))),
    }
}

fn run_bounded(
    runner: &dyn Runner,
    command: Command,
    bound: Duration,
    tool: &str,
) -> Result<End, Unmeasured> {
    runner
        .wait(Run::new(command, bound))
        .map_err(|err| Unmeasured::Failed(format!("{tool} did not start: {err}")))
}

fn first_stderr_line(stderr: &str) -> String {
    let first = (stderr.lines())
        .find(|line| !line.trim().is_empty())
        .unwrap_or("no output");
    match root_cause(stderr) {
        Some(root) => format!("{first}: {root}"),
        None => first.to_owned(),
    }
}

/// Formats sorted 1-based line numbers into compact ranges such as `3-5, 9, 12-14`.
fn compact_ranges(lines: &[u32]) -> String {
    let mut out = String::new();
    let mut iter = lines.iter().copied();
    let Some(mut start) = iter.next() else {
        return out;
    };
    let mut prev = start;
    let push = |buf: &mut String, a: u32, b: u32| {
        if !buf.is_empty() {
            buf.push_str(", ");
        }
        if a == b {
            let _ = write!(buf, "{a}");
        } else {
            let _ = write!(buf, "{a}-{b}");
        }
    };
    for line in iter {
        if line == prev + 1 {
            prev = line;
        } else {
            push(&mut out, start, prev);
            start = line;
            prev = line;
        }
    }
    push(&mut out, start, prev);
    out
}

#[derive(Deserialize)]
struct LlvmCovExport {
    data: Vec<LlvmCovData>,
}

#[derive(Deserialize)]
struct LlvmCovData {
    files: Vec<LlvmCovFile>,
}

#[derive(Deserialize)]
struct LlvmCovFile {
    filename: PathBuf,
    segments: Vec<LlvmCovSegment>,
}

/// One LLVM coverage segment tuple: `[line, col, count, has_count, is_region_entry, is_gap_region]`.
#[derive(Deserialize)]
struct LlvmCovSegment(u32, u32, u64, bool, bool, bool);

fn summarize_llvm_cov(export: LlvmCovExport, crate_dir: &Path) -> Vec<Unrun> {
    let canonical_crate = Disk::real(crate_dir);
    let src_dir = canonical_crate.join("src");
    let raw_src_dir = crate_dir.join("src");
    let mut by_file: BTreeMap<PathBuf, BTreeMap<u32, (bool, bool)>> = BTreeMap::new();
    let mut sources: BTreeMap<PathBuf, Option<String>> = BTreeMap::new();
    for data in export.data {
        for file in data.files {
            let rel = if let Ok(r) = file.filename.strip_prefix(&canonical_crate) {
                if !file.filename.starts_with(&src_dir) {
                    continue;
                }
                r.to_path_buf()
            } else if let Ok(r) = file.filename.strip_prefix(crate_dir) {
                if !file.filename.starts_with(&raw_src_dir) {
                    continue;
                }
                r.to_path_buf()
            } else {
                continue;
            };
            let source = sources
                .entry(rel.clone())
                .or_insert_with(|| {
                    Disk::read::<SourceText>(&crate_dir.join(&rel))
                        .ok()
                        .and_then(|read| read.present().ok().flatten())
                        .map(|SourceText(text)| text)
                })
                .as_deref();
            accumulate_segments(&file.segments, source, by_file.entry(rel).or_default());
        }
    }
    let mut out = Vec::new();
    for (file, by_line) in by_file {
        let mut lines = Vec::new();
        let mut partial_lines = Vec::new();
        for (line, (hit, zero)) in by_line {
            match (hit, zero) {
                (false, true) => lines.push(line),
                (true, true) => partial_lines.push(line),
                _ => {}
            }
        }
        if !lines.is_empty() || !partial_lines.is_empty() {
            out.push(Unrun {
                file,
                lines,
                partial_lines,
            });
        }
    }
    out
}

/// Accumulates LLVM coverage segments into per-line `(saw_hit, saw_zero)` flags.
fn accumulate_segments(
    segments: &[LlvmCovSegment],
    source: Option<&str>,
    by_line: &mut BTreeMap<u32, (bool, bool)>,
) {
    let source_lines: Vec<&str> = source.map_or_else(Vec::new, |s| s.lines().collect());
    for window in segments.windows(2) {
        let start = &window[0];
        let end = &window[1];
        let (start_line, start_col, count, has_count, is_gap) =
            (start.0, start.1, start.2, start.3, start.5);
        if !has_count || is_gap {
            continue;
        }
        if start_line == end.0 && start_col == end.1 {
            continue;
        }
        // Exclude `end.0` when `end` starts at column 1, or when `end` opens a new region on a
        // later line after indentation alone (preventing bleed onto unexecuted branch blocks while
        // keeping multi-line `if cond {` headers partial).
        let blank_prefix = end.4 && end.1 > 1 && line_prefix_is_blank(&source_lines, end.0, end.1);
        let end_line = if end.0 > start_line && (end.1 == 1 || blank_prefix) {
            end.0 - 1
        } else {
            end.0
        };
        for line in start_line..=end_line {
            let entry = by_line.entry(line).or_insert((false, false));
            if count > 0 {
                entry.0 = true;
            } else {
                entry.1 = true;
            }
        }
    }
}

/// Whether columns `1..col` (1-based byte offset) on 1-based `line` contain only ASCII whitespace.
fn line_prefix_is_blank(lines: &[&str], line: u32, col: u32) -> bool {
    let Some(idx) = line.checked_sub(1).and_then(|n| usize::try_from(n).ok()) else {
        return false;
    };
    let Some(text) = lines.get(idx) else {
        return false;
    };
    let prefix_len = usize::try_from(col.saturating_sub(1)).unwrap_or(usize::MAX);
    text.as_bytes()
        .get(..prefix_len)
        .is_some_and(|prefix| prefix.iter().all(u8::is_ascii_whitespace))
}

#[derive(Deserialize)]
struct MutantsOutcomes {
    outcomes: Vec<MutantOutcome>,
}

#[derive(Deserialize)]
struct MutantOutcome {
    scenario: MutantScenario,
    summary: SummaryOutcome,
}

#[derive(Deserialize)]
enum MutantScenario {
    Baseline,
    Mutant(MutantSpec),
}

#[derive(Deserialize, PartialEq, Eq, Debug)]
enum SummaryOutcome {
    Success,
    CaughtMutant,
    MissedMutant,
    Unviable,
    Timeout,
    Failure,
}

#[derive(Deserialize)]
struct MutantSpec {
    file: PathBuf,
    span: MutantSpan,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    replacement: String,
    #[serde(default)]
    function: Option<MutantFunction>,
}

#[derive(Deserialize)]
struct MutantSpan {
    start: MutantPos,
}

#[derive(Deserialize)]
struct MutantPos {
    line: u32,
    #[serde(default)]
    column: Option<u32>,
}

#[derive(Deserialize)]
struct MutantFunction {
    function_name: String,
}

/// Strips the leading `<raw_file>:<line>[:<col>]: ` location prefix that `cargo-mutants` embeds in
/// `MutantSpec::name`, so `Mutant::Display` prints a single crate-relative location.
fn strip_mutant_location<'a>(
    raw_file: &Path,
    line: u32,
    column: Option<u32>,
    name: &'a str,
) -> &'a str {
    let prefix = format!("{}:{line}:", raw_file.display());
    let Some(after_line) = name.strip_prefix(&prefix) else {
        return name;
    };
    if let Some(col) = column {
        let col_prefix = format!("{col}: ");
        if let Some(tail) = after_line.strip_prefix(&col_prefix) {
            return tail;
        }
    }
    if let Some((digits, tail)) = after_line.split_once(": ")
        && !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
    {
        return tail;
    }
    after_line.trim_start()
}

fn summarize_mutants(
    outcomes: MutantsOutcomes,
    crate_rel_to_ws: &Path,
) -> Result<MutationReport, Unmeasured> {
    let mut report = MutationReport::default();
    for item in outcomes.outcomes {
        match item.scenario {
            MutantScenario::Baseline => {
                if item.summary != SummaryOutcome::Success {
                    return Err(Unmeasured::Failed(format!(
                        "cargo-mutants baseline did not succeed ({:?})",
                        item.summary
                    )));
                }
            }
            MutantScenario::Mutant(mutant) => match item.summary {
                SummaryOutcome::MissedMutant => {
                    let change = match mutant.name.as_deref() {
                        Some(name) if !name.trim().is_empty() => strip_mutant_location(
                            &mutant.file,
                            mutant.span.start.line,
                            mutant.span.start.column,
                            name,
                        )
                        .to_owned(),
                        _ => match mutant.function {
                            Some(func) if !func.function_name.is_empty() => {
                                format!(
                                    "replace `{}` with `{}`",
                                    func.function_name, mutant.replacement
                                )
                            }
                            _ => format!("replace with `{}`", mutant.replacement),
                        },
                    };
                    let file = if crate_rel_to_ws.as_os_str().is_empty() {
                        mutant.file
                    } else {
                        mutant
                            .file
                            .strip_prefix(crate_rel_to_ws)
                            .unwrap_or(&mutant.file)
                            .to_path_buf()
                    };
                    report.survivors.push(Mutant {
                        file,
                        line: mutant.span.start.line,
                        change,
                    });
                }
                SummaryOutcome::CaughtMutant => report.caught += 1,
                SummaryOutcome::Unviable => report.unviable += 1,
                SummaryOutcome::Timeout => report.timeouts += 1,
                SummaryOutcome::Failure | SummaryOutcome::Success => {
                    return Err(Unmeasured::Failed(format!(
                        "cargo-mutants reported unexpected mutant outcome ({:?})",
                        item.summary
                    )));
                }
            },
        }
    }
    report
        .survivors
        .sort_by(|a, b| (&a.file, a.line, &a.change).cmp(&(&b.file, b.line, &b.change)));
    Ok(report)
}

#[cfg(test)]
mod tests {
    use crate::Workspace;
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::Duration;

    use fair_form::{Format as _, Json, Whole};
    use fair_os::{
        By, Disk, Emitted, End, Exit, OsError, Printed, Run, Runner, Scratch, WholeFile as _,
    };

    use super::{
        LlvmCovExport, MutantLimit, MutantsOutcomes, Unmeasured, compact_ranges, probe_tool,
        summarize_llvm_cov, summarize_mutants, survivors_with, uncovered_with,
    };

    type Handler = Box<dyn FnOnce(&Run) -> Result<End, OsError> + Send>;

    struct ScriptedRunner {
        steps: Mutex<VecDeque<Handler>>,
    }

    impl ScriptedRunner {
        fn new(steps: Vec<Handler>) -> ScriptedRunner {
            ScriptedRunner {
                steps: Mutex::new(VecDeque::from(steps)),
            }
        }
    }

    impl Runner for ScriptedRunner {
        fn wait(&self, run: Run) -> Result<End, OsError> {
            let step = self
                .steps
                .lock()
                .expect("lock")
                .pop_front()
                .expect("unexpected extra command");
            step(&run)
        }

        fn detach(&self, _run: Run) -> Result<(), OsError> {
            Ok(())
        }
    }

    fn end_code(code: i32, out: &str, err: &str) -> End {
        let out_e = if out.is_empty() {
            Emitted::empty()
        } else {
            Emitted::whole(&Whole(out.to_owned()))
        };
        let err_e = if err.is_empty() {
            Emitted::empty()
        } else {
            Emitted::whole(&Whole(err.to_owned()))
        };
        End::fake(By::Exit(Exit::Code(code)), Printed::fake(out_e, err_e))
    }

    fn args_of(run: &Run) -> Vec<String> {
        run.command()
            .get_args()
            .map(|a| Path::new(a).display().to_string())
            .collect()
    }

    fn env_of(run: &Run, key: &str) -> Option<String> {
        run.command()
            .get_envs()
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| v.map(|val| Path::new(val).display().to_string()))
    }

    fn arg_after(args: &[String], flag: &str) -> Option<String> {
        args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
    }

    fn make_workspace_member() -> (Scratch, PathBuf) {
        let ws = Scratch::new().expect("scratch");
        let slug: String = ws
            .path()
            .display()
            .to_string()
            .replace(|c: char| !c.is_ascii_alphanumeric(), "");
        let rel_ws = PathBuf::from(format!("ws_{slug}"));
        let rel_pkg = rel_ws.join("demo-pkg");
        let ws_root = ws.path().join(&rel_ws);
        let pkg = ws.path().join(&rel_pkg);
        Disk::make_dir(&pkg.join("src")).expect("src dir");
        ws_root
            .join("Cargo.toml")
            .write_whole(&Whole(
                "[workspace] # synthetic workspace\nmembers = [\"demo-pkg\"]\n".to_owned(),
            ))
            .expect("workspace manifest");
        pkg.join("Cargo.toml")
            .write_whole(&Whole(
                "[package]\nname = \"demo-pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
                    .to_owned(),
            ))
            .expect("pkg manifest");
        pkg.join("src/lib.rs")
            .write_whole(&Whole(
                "pub fn add(a: i32, b: i32) -> i32 { a + b }\n".to_owned(),
            ))
            .expect("lib.rs");
        (ws, rel_pkg)
    }

    #[test]
    fn compact_ranges_groups_adjacent_lines() {
        assert_eq!(compact_ranges(&[]), "");
        assert_eq!(compact_ranges(&[7]), "7");
        assert_eq!(compact_ranges(&[1, 2, 3, 7, 10, 11]), "1-3, 7, 10-11");
    }

    #[test]
    fn summarize_llvm_cov_handles_indented_branches_multiline_if_zero_width_and_duplicate_data() {
        let scratch = Scratch::new().expect("scratch");
        let crate_dir = scratch.path().join("demo");
        Disk::make_dir(&crate_dir.join("src")).expect("src dir");
        // Write 23 lines so `line_prefix_is_blank` sees real indentation on line 15 and real
        // code (`&& other {`) before col 18 on line 11.
        let mut src_lines = vec!["// filler"; 23];
        src_lines[9] = "    if cond";
        src_lines[10] = "        && other {";
        src_lines[13] = "    if cond {";
        src_lines[14] = "        unrun_call();";
        src_lines[15] = "    }";
        crate_dir
            .join("src/lib.rs")
            .write_whole(&Whole(format!("{}\n", src_lines.join("\n"))))
            .expect("write src/lib.rs");

        let json = format!(
            r#"{{
            "data": [
                {{
                    "files": [
                        {{
                            "filename": "{dir}/src/lib.rs",
                            "segments": [
                                [1, 1, 1, true, true, false],
                                [5, 1, 0, false, false, false],
                                [10, 1, 1, true, true, false],
                                [11, 18, 0, true, true, false],
                                [12, 1, 0, false, false, false],
                                [14, 5, 1, true, true, false],
                                [15, 9, 0, true, true, false],
                                [16, 5, 1, true, false, false],
                                [17, 1, 0, false, false, false],
                                [18, 5, 0, true, true, false],
                                [18, 5, 1, true, false, false],
                                [19, 1, 0, false, false, false],
                                [20, 1, 0, true, true, false],
                                [23, 1, 0, false, false, false]
                            ]
                        }},
                        {{
                            "filename": "{dir}/tests/behavior.rs",
                            "segments": [
                                [1, 1, 0, true, true, false],
                                [5, 1, 0, false, false, false]
                            ]
                        }}
                    ]
                }},
                {{
                    "files": [
                        {{
                            "filename": "{dir}/src/lib.rs",
                            "segments": [
                                [20, 1, 1, true, true, false],
                                [21, 1, 0, false, false, false]
                            ]
                        }}
                    ]
                }}
            ]
        }}"#,
            dir = crate_dir.display()
        );
        let Json(export) = Json::<LlvmCovExport>::read_bytes(json.as_bytes()).expect("decodes");
        let parsed = summarize_llvm_cov(export, &crate_dir);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].file, PathBuf::from("src/lib.rs"));
        // Line 11 has `&& other` before `{` at col 18 -> partial (not falsely unrun).
        // Line 15 is indented inside an unexecuted branch -> unrun (no bleed from line 14).
        // Line 16 closes the unexecuted branch mid-line and resumes the hit region -> partial.
        // Line 18 has a zero-width zero segment -> skipped, so only hit.
        // Line 20 was zero in data[0] and hit in data[1] -> merged to partial.
        assert_eq!(parsed[0].lines, vec![15, 21, 22]);
        assert_eq!(parsed[0].partial_lines, vec![11, 16, 20]);
        assert_eq!(
            parsed[0].to_string(),
            "src/lib.rs: unrun lines 15, 21-22; partial lines 11, 16, 20"
        );
    }

    #[test]
    fn summarize_mutants_strips_real_name_location_prefix_and_rejects_bad_baseline() {
        let json = r#"{
            "outcomes": [
                {"scenario": "Baseline", "summary": "Success"},
                {
                    "scenario": {
                        "Mutant": {
                            "file": "demo-pkg/src/lib.rs",
                            "span": {"start": {"line": 14, "column": 5}},
                            "name": "demo-pkg/src/lib.rs:14:5: replace == with != in is_valid",
                            "replacement": "!=",
                            "function": {"function_name": "is_valid"}
                        }
                    },
                    "summary": "MissedMutant"
                },
                {
                    "scenario": {
                        "Mutant": {
                            "file": "demo-pkg/src/lib.rs",
                            "span": {"start": {"line": 22}},
                            "replacement": "0"
                        }
                    },
                    "summary": "CaughtMutant"
                },
                {
                    "scenario": {
                        "Mutant": {
                            "file": "demo-pkg/src/lib.rs",
                            "span": {"start": {"line": 30}},
                            "replacement": "Default::default()"
                        }
                    },
                    "summary": "Unviable"
                },
                {
                    "scenario": {
                        "Mutant": {
                            "file": "demo-pkg/src/lib.rs",
                            "span": {"start": {"line": 40}},
                            "replacement": "()"
                        }
                    },
                    "summary": "Timeout"
                }
            ]
        }"#;
        let Json(outcomes) =
            Json::<MutantsOutcomes>::read_bytes(json.as_bytes()).expect("decodes outcomes.json");
        let report = summarize_mutants(outcomes, Path::new("demo-pkg")).expect("summarizes");
        assert_eq!(report.survivors.len(), 1);
        assert_eq!(
            report.survivors[0].to_string(),
            "src/lib.rs:14: replace == with != in is_valid"
        );
        assert_eq!(report.caught, 1);
        assert_eq!(report.unviable, 1);
        assert_eq!(report.timeouts, 1);

        let failed_baseline = r#"{"outcomes": [{"scenario": "Baseline", "summary": "Failure"}]}"#;
        let Json(outcomes) =
            Json::<MutantsOutcomes>::read_bytes(failed_baseline.as_bytes()).expect("decodes");
        let err = summarize_mutants(outcomes, Path::new("")).expect_err("rejects failed baseline");
        assert!(matches!(err, Unmeasured::Failed(_)), "{err:?}");
    }

    #[test]
    fn probe_tool_distinguishes_absent_exit_code_from_timeout_and_spawn_failure() {
        let absent = ScriptedRunner::new(vec![Box::new(|_| {
            Ok(end_code(101, "", "no such subcommand"))
        })]);
        let err = probe_tool(
            (&absent, &[]),
            "cargo-mutants",
            &["mutants", "--version"],
            "install",
        )
        .expect_err("absent");
        assert_eq!(
            err,
            Unmeasured::Absent {
                tool: "cargo-mutants",
                install: "install",
            }
        );

        let timed_out = ScriptedRunner::new(vec![Box::new(|_| {
            Ok(End::fake(
                By::Bound { running: vec![] },
                Printed::fake(Emitted::empty(), Emitted::empty()),
            ))
        })]);
        let err = probe_tool(
            (&timed_out, &[]),
            "cargo-mutants",
            &["mutants", "--version"],
            "install",
        )
        .expect_err("timeout");
        assert!(matches!(err, Unmeasured::Failed(_)), "{err:?}");
    }

    #[test]
    fn uncovered_uses_output_path_no_lib_no_setup_and_cleans_up() {
        let (ws, rel_pkg) = make_workspace_member();
        let out_path_seen = std::sync::Arc::new(Mutex::new(None::<PathBuf>));
        let out_path_ref = std::sync::Arc::clone(&out_path_seen);

        let runner = ScriptedRunner::new(vec![
            Box::new(|run| {
                assert_eq!(args_of(run), vec!["llvm-cov", "--version"]);
                Ok(end_code(0, "cargo-llvm-cov 0.6.0", ""))
            }),
            Box::new(move |run| {
                let args = args_of(run);
                assert!(args.contains(&"--tests".to_owned()), "{args:?}");
                assert!(!args.contains(&"--lib".to_owned()), "{args:?}");
                assert_eq!(env_of(run, "CARGO_LLVM_COV_SETUP").as_deref(), Some("no"));
                let target = env_of(run, "CARGO_TARGET_DIR").expect("target dir");
                assert!(target.contains("caches/llvm-cov-target"), "{target}");
                let out_path =
                    PathBuf::from(arg_after(&args, "--output-path").expect("output-path"));
                let crate_dir = run.command().get_current_dir().expect("cwd");
                let json = format!(
                    r#"{{"data":[{{"files":[{{"filename":"{}/src/lib.rs","segments":[[1,1,0,true,true,false],[2,1,0,false,false,false]]}}]}}]}}"#,
                    crate_dir.display()
                );
                out_path
                    .write_whole(&Whole(json))
                    .expect("write llvm-cov.json");
                *out_path_ref.lock().expect("lock") = Some(out_path);
                Ok(end_code(0, "", ""))
            }),
        ]);

        let unrun = uncovered_with(
            &runner,
            Workspace::at(ws.path()),
            &rel_pkg,
            Duration::from_secs(30),
        )
        .expect("uncovered succeeds");
        assert_eq!(unrun.len(), 1);
        assert_eq!(unrun[0].file, PathBuf::from("src/lib.rs"));
        assert_eq!(unrun[0].lines, vec![1]);
        let temp_file = out_path_seen
            .lock()
            .expect("lock")
            .clone()
            .expect("recorded");
        assert!(
            !Disk::is_file(&temp_file),
            "llvm-cov.json should be cleaned up"
        );
    }

    #[test]
    fn uncovered_distinguishes_missing_llvm_tools_from_runtime_and_signal_failures() {
        let (ws, rel_pkg) = make_workspace_member();

        for (by, err_msg) in [
            (
                By::Exit(Exit::Code(1)),
                "error: cargo-llvm-cov: not found *.profraw files",
            ),
            (
                By::Exit(Exit::Code(1)),
                "error: llvm-profdata merge failed: corrupt profile",
            ),
            (
                By::Bound { running: vec![] },
                "error: failed to find llvm-tools-preview",
            ),
        ] {
            let err_runner = ScriptedRunner::new(vec![
                Box::new(|_| Ok(end_code(0, "cargo-llvm-cov 0.6.0", ""))),
                Box::new(move |_| {
                    Ok(End::fake(
                        by,
                        Printed::fake(Emitted::empty(), Emitted::whole(&Whole(err_msg.to_owned()))),
                    ))
                }),
            ]);
            let err = uncovered_with(
                &err_runner,
                Workspace::at(ws.path()),
                &rel_pkg,
                Duration::from_secs(30),
            )
            .expect_err("runtime error or timeout must fail");
            assert!(matches!(err, Unmeasured::Failed(_)), "{err:?}");
        }

        let missing_tools = ScriptedRunner::new(vec![
            Box::new(|_| Ok(end_code(0, "cargo-llvm-cov 0.6.0", ""))),
            Box::new(|_| Ok(end_code(1, "", "error: failed to find llvm-tools-preview"))),
        ]);
        let err = uncovered_with(
            &missing_tools,
            Workspace::at(ws.path()),
            &rel_pkg,
            Duration::from_secs(30),
        )
        .expect_err("missing llvm-tools must report Absent");
        assert!(
            matches!(
                err,
                Unmeasured::Absent {
                    tool: "llvm-tools",
                    ..
                }
            ),
            "{err:?}"
        );
    }

    #[test]
    fn survivors_maps_workspace_paths_checks_exit_codes_and_cleans_up() {
        let (ws, rel_pkg) = make_workspace_member();
        let out_dir_seen = std::sync::Arc::new(Mutex::new(None::<PathBuf>));
        let out_dir_ref = std::sync::Arc::clone(&out_dir_seen);

        let runner = ScriptedRunner::new(vec![
            Box::new(|run| {
                assert_eq!(args_of(run), vec!["mutants", "--version"]);
                Ok(end_code(0, "cargo-mutants 25.0.0", ""))
            }),
            Box::new(move |run| {
                let args = args_of(run);
                assert!(
                    args.contains(&"--cargo-arg=--offline".to_owned()),
                    "{args:?}"
                );
                assert!(args.contains(&"--colors=never".to_owned()), "{args:?}");
                assert!(!args.contains(&"--offline".to_owned()), "{args:?}");
                assert_eq!(
                    arg_after(&args, "-f").as_deref(),
                    Some("demo-pkg/src/lib.rs")
                );
                let target = env_of(run, "CARGO_TARGET_DIR").expect("target dir");
                assert!(target.contains("caches/mutants-target"), "{target}");
                let out_dir = PathBuf::from(arg_after(&args, "--output").expect("output dir"));
                let mutants_out = out_dir.join("mutants.out");
                Disk::make_dir(&mutants_out).expect("mutants.out dir");
                mutants_out
                    .join("outcomes.json")
                    .write_whole(&Whole(
                        r#"{"outcomes":[{"scenario":"Baseline","summary":"Success"},{"scenario":{"Mutant":{"file":"demo-pkg/src/lib.rs","span":{"start":{"line":1,"column":34}},"name":"demo-pkg/src/lib.rs:1:34: replace + with - in add"}},"summary":"MissedMutant"}]}"#
                            .to_owned(),
                    ))
                    .expect("outcomes.json");
                *out_dir_ref.lock().expect("lock") = Some(out_dir);
                Ok(end_code(2, "", ""))
            }),
        ]);

        let limit = MutantLimit {
            files: vec![PathBuf::from("src/lib.rs")],
            items: vec![],
        };
        let report = survivors_with(
            &runner,
            Workspace::at(ws.path()),
            &rel_pkg,
            &limit,
            Duration::from_secs(30),
        )
        .expect("survivors succeeds on exit 2");
        assert_eq!(report.survivors.len(), 1);
        assert_eq!(report.survivors[0].file, PathBuf::from("src/lib.rs"));
        assert_eq!(report.survivors[0].change, "replace + with - in add");
        assert_eq!(
            report.survivors[0].to_string(),
            "src/lib.rs:1: replace + with - in add"
        );
        let dir = out_dir_seen
            .lock()
            .expect("lock")
            .clone()
            .expect("recorded");
        assert!(!Disk::is_folder(&dir), "mutants-out should be cleaned up");
    }

    #[test]
    fn survivors_handles_empty_exit_zero_and_rejects_bad_exit_codes() {
        let (ws, rel_pkg) = make_workspace_member();

        // Exit 0 with absent outcomes.json => zero matching mutants (empty report).
        let empty_runner = ScriptedRunner::new(vec![
            Box::new(|_| Ok(end_code(0, "cargo-mutants 25.0.0", ""))),
            Box::new(|_| Ok(end_code(0, "", ""))),
        ]);
        let empty = survivors_with(
            &empty_runner,
            Workspace::at(ws.path()),
            &rel_pkg,
            &MutantLimit::default(),
            Duration::from_secs(30),
        )
        .expect("exit 0 with no outcomes.json is empty report");
        assert_eq!(empty.survivors, Vec::new());

        // Exit codes 1, 4, 70, signal, and timeout all return Unmeasured::Failed.
        for bad_by in [
            By::Exit(Exit::Code(1)),
            By::Exit(Exit::Code(4)),
            By::Exit(Exit::Code(70)),
            By::Exit(Exit::Signal(9)),
            By::Bound { running: vec![] },
        ] {
            let bad_runner = ScriptedRunner::new(vec![
                Box::new(|_| Ok(end_code(0, "cargo-mutants 25.0.0", ""))),
                Box::new(move |_| {
                    Ok(End::fake(
                        bad_by,
                        Printed::fake(
                            Emitted::empty(),
                            Emitted::whole(&Whole("failed".to_owned())),
                        ),
                    ))
                }),
            ]);
            let err = survivors_with(
                &bad_runner,
                Workspace::at(ws.path()),
                &rel_pkg,
                &MutantLimit::default(),
                Duration::from_secs(30),
            )
            .expect_err("non-0/2/3 end must fail");
            assert!(matches!(err, Unmeasured::Failed(_)), "{err:?}");
        }
    }
}
