//! `design fmt`, the command of a design folder on disk that needs no host.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use fair_project::{Folder, ToolSaid};

use super::error::Error;
use super::wiring::jobs;
use crate::cli::OutsideArgs;

/// `design fmt`: writes each file of the design in `dir` in its stored spelling, and the ids table with a row for every node; writes nothing while a file does not parse. With `check` it writes nothing, names each file it would change, and says whether none. While a changed node could take any of several rows that something names, it says so and does not pass. A pass says how many files it read.
///
/// # Errors
/// When `dir` holds no design, or a file under it cannot be read or written.
pub(crate) fn fmt(
    dir: &Path,
    check: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let jobs = jobs()?;
    let opening = jobs.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let writes = match folder.fmt()? {
        Ok(writes) => writes,
        Err(refused) => {
            ToolSaid::from(refused).print(false, out, err)?;
            return Ok(false);
        }
    };
    let doubts = folder.doubts_after(&writes)?;
    let to_change = check && !writes.is_empty();
    if to_change {
        for (file, _) in writes.files() {
            writeln!(out, "{}", dir.join(file.to_string()).display())?;
        }
    } else {
        if !writes.is_empty() {
            folder.write(&writes)?;
        }
        if !check {
            fair_project::keep_merging_by_row(dir, &opening).print(err)?;
        }
        writeln!(
            out,
            "read {}, {} {}",
            files_read(folder.at()?.design()),
            writes.files().count(),
            if check {
                "files to change"
            } else {
                "files written"
            }
        )?;
    }
    for doubt in &doubts {
        writeln!(err, "{doubt}")?;
    }
    if !doubts.is_empty() {
        writeln!(
            err,
            "A file beside the design names one of these rows by its key, so fmt keeps them all. Say which node takes which row with `fairbanks design settle`, or give a node a fresh one."
        )?;
    }
    Ok(!to_change && doubts.is_empty())
}

/// The refusal of a call that had nothing to work on, which `why` says.
pub(crate) fn nothing(why: String) -> Error {
    Error::from(std::io::Error::other(why))
}

/// Names on `err` each file of `folder` that does not parse, which its commands leave out, and says whether all parse.
fn all_read(folder: &Folder, err: &mut dyn Write) -> Result<bool, Error> {
    let left_out = folder.left_out()?;
    for file in &left_out {
        writeln!(err, "left out, as it does not read: {}", file.display())?;
    }
    Ok(left_out.is_empty())
}

/// How many `.fair` files `design` was read from, in words.
fn files_read(design: &fair_lang::Design) -> String {
    format!("{} .fair files", design.files().paths().count())
}

/// `design surface`: prints the deterministic read-only derived `surface` view of the design in `dir`,
/// optionally scoped to one deliverable and augmented with live upstream tied signatures and downstream caller examples.
///
/// # Errors
/// When the design in `dir` cannot be read, a named deliverable is unknown, or stdout fails.
pub(crate) fn surface(
    dir: &Path,
    deliverable: Option<&str>,
    with_ties: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let jobs = jobs()?;
    let opening = jobs.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let is_whole = all_read(&folder, err)?;
    write!(out, "{}", folder.surface_of(deliverable, with_ties)?)?;
    Ok(is_whole)
}

/// `design map`: prints the design in `dir` as one JSON value, with where each rule stands unless `unproved`. A node with no row has a key of its own there, where every file reads.
///
/// # Errors
/// When the design in `dir` cannot be read or stdout fails.
pub(crate) fn map(
    dir: &Path,
    unproved: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let jobs = jobs()?;
    let opening = jobs.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let is_whole = all_read(&folder, err)?;
    let at = folder.at()?;
    let keyed = at.design().keyed_whole(None).ok().flatten();
    let design = keyed.as_ref().unwrap_or_else(|| at.design());
    let checked = (!unproved).then(|| design.check(Vec::new()));
    let map = design.map(checked.as_ref());
    serde_json::to_writer(&mut *out, &map).map_err(std::io::Error::other)?;
    writeln!(out)?;
    Ok(is_whole)
}

/// `design obligations`: prints the statement set of every node in `dir`, one row each, and its
/// count by kind.
///
/// # Errors
/// When the design in `dir` cannot be read or stdout fails.
pub(crate) fn obligations(
    dir: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let jobs = jobs()?;
    let opening = jobs.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let at = folder.at()?;
    let set = at.design().derived_obligations(&BTreeSet::new());

    let mut by_kind: BTreeMap<fair_lang::ObligationKind, usize> = BTreeMap::new();
    writeln!(out, "{}", fair_lang::DerivedObligation::COLUMNS)?;
    for statement in &set {
        writeln!(out, "{statement}")?;
        *by_kind.entry(statement.kind).or_insert(0) += 1;
    }
    let counts: Vec<String> = (by_kind.iter())
        .map(|(kind, count)| format!("{count} {kind}"))
        .collect();
    writeln!(
        out,
        "\nsummary: {} statements ({})",
        set.len(),
        counts.join(", ")
    )?;
    all_read(&folder, err)
}

/// `design obligations --deliverable`: prints each statement of the set of the code deliverable
/// `deliverable` of the design in `dir` with its class and the declarations it names, or as
/// `json`; says on `err` that the design has no such deliverable, and which it has.
///
/// # Errors
/// When the design in `dir` cannot be read or stdout fails.
pub(crate) fn sorted_of(
    dir: &Path,
    deliverable: &str,
    against: Option<&Path>,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let opening = jobs()?.opening()?;
    let read = |path: &Path| -> Result<_, Error> {
        let folder = Folder::read(path, &opening)?;
        let at = folder.at()?;
        let ties = at.ties_at().map_err(fair_project::ProjectError::from)?;
        Ok(fair_target_verify::sort_statements(
            at.design(),
            ties,
            deliverable,
        ))
    };
    let mut is_whole = true;
    for dir in std::iter::once(dir).chain(against) {
        is_whole &= all_read(&Folder::read(dir, &opening)?, err)?;
    }
    let mut sorted = match read(dir)? {
        Ok(sorted) => sorted,
        Err(none) => {
            writeln!(err, "{none}")?;
            return Ok(false);
        }
    };
    if let Some(path) = against {
        match read(path)? {
            Ok(previous) => sorted.compare_with(&previous),
            Err(none) => {
                writeln!(err, "{}: {none}", path.display())?;
                return Ok(false);
            }
        }
    }
    if json {
        serde_json::to_writer(&mut *out, &sorted).map_err(std::io::Error::other)?;
        writeln!(out)?;
    } else {
        write!(out, "{sorted}")?;
    }
    Ok(is_whole)
}

/// `design audit`: prints formality, prose rules, facts of the outside, `tests` tie classification, and dangling Rust item counts.
///
/// # Errors
/// When the design in `dir` cannot be read, `crate_filter` matches no crate, or stdout fails.
pub(crate) fn audit(
    dir: &Path,
    show_dangling: bool,
    crate_filter: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let jobs = jobs()?;
    let opening = jobs.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let is_whole = all_read(&folder, err)?;
    let at = folder.at()?;
    let design = at.design();
    let checked = design.check(Vec::new());
    let summary = design.audit(&checked);
    let ties = at.test_tie_counts();
    let ties_at = at.ties_at().map_err(fair_project::ProjectError::from)?;
    let crate_dangling =
        fair_target_code::audit_dangling(design, at.files(), at.reading(), ties_at)
            .map_err(fair_project::ProjectError::from)?;
    if let Some(filter) = crate_filter
        && !(crate_dangling.iter()).any(|krate| krate.folder.to_string().contains(filter))
    {
        return Err(nothing(format!(
            "`{filter}` matches the folder of no crate of the design"
        )));
    }

    writeln!(
        out,
        "rules: {} total ({} proved, {} not shown, {} facts of the outside, {} failed)",
        summary.total_rules,
        summary.proved_rules,
        summary.open_rules.len(),
        summary.assumptions.len(),
        summary.failed_rules.len()
    )?;
    writeln!(
        out,
        "machines: {} total ({} transitions)",
        summary.total_machines, summary.total_transitions
    )?;
    writeln!(
        out,
        "test ties: {} total ({} corner_case, {} decision, {} relied_on, {} unreasoned)",
        ties.total, ties.corner_case, ties.decision, ties.relied_on, ties.unreasoned
    )?;
    let total_checked: usize = crate_dangling.iter().map(|c| c.checked_items).sum();
    let total_dangling: usize = crate_dangling.iter().map(|c| c.dangling.len()).sum();
    let crates_with_dangling = crate_dangling
        .iter()
        .filter(|c| !c.dangling.is_empty())
        .count();
    let adopted_crates = crate_dangling.iter().filter(|c| c.adopted).count();
    let adopted_dangling: usize = crate_dangling
        .iter()
        .filter(|c| c.adopted)
        .map(|c| c.dangling.len())
        .sum();
    writeln!(
        out,
        "dangling items: {total_dangling} of {total_checked} across {crates_with_dangling}/{} crates ({adopted_crates} adopted, {adopted_dangling} dangling in adopted)",
        crate_dangling.len()
    )?;
    if show_dangling || crate_filter.is_some() {
        writeln!(out, "\ncrate dangling items:")?;
        for krate in &crate_dangling {
            let folder_text = krate.folder.to_string();
            if let Some(filter) = crate_filter
                && !folder_text.contains(filter)
            {
                continue;
            }
            let tag = if krate.adopted { " [adopted]" } else { "" };
            writeln!(
                out,
                "  {folder_text}{tag}: {}/{} dangling",
                krate.dangling.len(),
                krate.checked_items
            )?;
            if crate_filter.is_some() || krate.adopted {
                for item in &krate.dangling {
                    writeln!(out, "    - {}: {}", item.path, item.symbol)?;
                }
            }
        }
    }
    let open_rules = summary.open_rules.iter().map(ToString::to_string);
    let functions = design.ledger().unanswered().map(ToString::to_string);
    let facts = summary.assumptions.iter().map(ToString::to_string);
    let lists: [(&str, Vec<String>); 3] = [
        ("rules not shown", open_rules.collect()),
        (
            "functions with no body, where no answer is shown to meet all that is stated",
            functions.collect(),
        ),
        ("facts of the outside", facts.collect()),
    ];
    for (title, rows) in lists.iter().filter(|(_, rows)| !rows.is_empty()) {
        writeln!(out, "\n{title}:")?;
        for row in rows {
            writeln!(out, "  - {row}")?;
        }
    }
    Ok(is_whole && summary.failed_rules.is_empty() && adopted_dangling == 0)
}

fn report_trace_file(
    design: &fair_lang::Design,
    judge: &fair_lang::Judge<'_>,
    trace_path: &Path,
    require_coverage: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let report = fair_target_verify::verify_jsonl_trace_file_report(judge, trace_path)
        .map_err(std::io::Error::other)?;
    if report.events_checked == 0 && report.mismatches.is_empty() {
        return Err(nothing(format!(
            "no trace event in {}",
            trace_path.display()
        )));
    }
    let source = trace_path.display().to_string();
    let found = fair_target_verify::trace_verdicts(&source, design, &report);
    for verdict in &found {
        writeln!(err, "[trace] {verdict}")?;
    }
    for machine in judge.machines() {
        let report = std::slice::from_ref(&report);
        for verdict in fair_target_verify::uncovered_verdicts(machine, report) {
            writeln!(err, "[trace] {verdict}")?;
        }
    }
    if !report.mismatches.is_empty() {
        let (departs, unread): (Vec<_>, Vec<_>) =
            (found.iter()).partition(|verdict| verdict.asks_what_is_wrong());
        writeln!(
            err,
            "[trace] {source}: departs from the design in {} ways, and {} lines are no step of it ({} events)",
            departs.len(),
            unread.len(),
            report.events_checked
        )?;
        return Ok(false);
    }
    let total_s: usize = report.coverage.iter().map(|c| c.total_states).sum();
    let cov_s: usize = report.coverage.iter().map(|c| c.states_covered).sum();
    let total_t: usize = report.coverage.iter().map(|c| c.total_transitions).sum();
    let cov_t: usize = report.coverage.iter().map(|c| c.transitions_covered).sum();
    let verdict = if report.gaps.is_empty() {
        "conformant"
    } else {
        "no mismatch, but not all is checked"
    };
    writeln!(
        out,
        "[trace] {}: {verdict} ({} events, states {cov_s}/{total_s}, transitions {cov_t}/{total_t})",
        trace_path.display(),
        report.events_checked
    )?;
    for gap in &report.gaps {
        writeln!(
            out,
            "[trace] {}: not checked at {} steps: {}",
            gap.machine, gap.steps, gap.reason
        )?;
    }
    let mut ok = true;
    for cov in &report.coverage {
        writeln!(
            out,
            "  {}: states {}/{}, transitions {}/{}",
            cov.machine,
            cov.states_covered,
            cov.total_states,
            cov.transitions_covered,
            cov.total_transitions
        )?;
        if require_coverage && cov.observed() && !cov.is_complete() {
            ok = false;
            for missing in &cov.uncovered_states {
                writeln!(err, "[trace] {}: uncovered state `{missing}`", cov.machine)?;
            }
        }
    }
    Ok(ok)
}

/// How a design stands to what is outside it.
pub(crate) struct Compared {
    /// Whether nothing departs from the design, and each thing that was asked was compared.
    pub(crate) agrees: bool,
    /// What it prints on standard output, after the check.
    pub(crate) out: Vec<u8>,
    /// What it prints on standard error, then.
    pub(crate) err: Vec<u8>,
}

impl Compared {
    /// The design in the folder `dir`, as its files stand, with what `asked` names. A design with an error is compared with nothing, and does not agree.
    ///
    /// # Errors
    /// When the design, trace file, or probes cannot be read, executed, or carried back, or there is nothing to compare: no state machine for a trace, no trace event, or no probe.
    pub(crate) fn of(dir: &Path, asked: &OutsideArgs) -> Result<Compared, Error> {
        let mut compared = Compared {
            agrees: true,
            out: Vec::new(),
            err: Vec::new(),
        };
        let (out, err) = (&mut compared.out, &mut compared.err);
        let opening = jobs()?.opening()?;
        let folder = Folder::read(dir, &opening)?;
        let design = folder.at()?.design();
        // An error hides what it breaks, so nobody can tell which machines are read whole.
        if !design.errors().is_empty() {
            writeln!(err, "nothing is compared while the design has an error")?;
            compared.agrees = false;
            return Ok(compared);
        }
        if let Some(traces) = &asked.traces {
            let judge = judge_of_machines(design, dir)?;
            compared.agrees &=
                report_trace_file(design, &judge, traces, asked.require_coverage, out, err)?;
        }
        if asked.runs_probes() {
            compared.agrees &= run_design_probes((dir, folder.top()), design, asked, out, err)?;
        }
        Ok(compared)
    }
}

/// What judges the state machines of `design`, read from the folder `dir`.
///
/// # Errors
/// When the design declares no state machine.
fn judge_of_machines<'d>(
    design: &'d fair_lang::Design,
    dir: &Path,
) -> Result<fair_lang::Judge<'d>, Error> {
    let judge = design.judge(|_| true);
    if judge.machines().len() == 0 {
        return Err(nothing(format!(
            "the design in {} declares no state machine",
            dir.display()
        )));
    }
    Ok(judge)
}

/// `design write-traces`: writes into `to` traces that together take each transition of the design in `dir` that a run is found to take, and names each other one; passes where there is none.
///
/// # Errors
/// When the design has an error, declares no state machine, or cannot be read, or `to` cannot be written.
pub(crate) fn write_traces(
    dir: &Path,
    to: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let opening = jobs()?.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let is_whole = all_read(&folder, err)?;
    let design = folder.at()?.design();
    if !is_whole || !design.errors().is_empty() {
        return Err(nothing(
            "no trace is written while the design has an error".to_owned(),
        ));
    }
    let judge = judge_of_machines(design, dir)?;
    let mut events = Vec::new();
    let mut takes_all = true;
    for (nth, machine) in judge.machines().enumerate() {
        let traces = fair_target_verify::covering_traces(&judge, nth);
        events.extend(traces.runs.into_iter().flatten());
        for left in &traces.untaken {
            takes_all = false;
            writeln!(err, "{}: no run is found to take `{left}`", machine.name)?;
        }
    }
    fair_target_verify::write_jsonl_trace_file(to, &events).map_err(std::io::Error::other)?;
    writeln!(out, "wrote {} events into {}", events.len(), to.display())?;
    Ok(takes_all)
}

/// `design write-suites`: writes the suites derived from the design in `dir` into the folder `to`; passes where each of its files was read.
///
/// # Errors
/// When the design cannot be read, or a suite cannot be derived or written.
pub(crate) fn write_suites(
    dir: &Path,
    to: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let opening = jobs()?.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let is_whole = all_read(&folder, err)?;
    let at = folder.at()?;
    let counts = fair_target_verify::emit_suite(to, at.design(), Some(at.ties()))
        .map_err(|why| std::io::Error::other(why.to_string()))?;
    writeln!(
        out,
        "wrote 4 files ({} obligations, {} vectors, {} negatives, {} boundaries) into {}",
        counts.obligations,
        counts.vectors,
        counts.negatives,
        counts.boundaries,
        to.display()
    )?;
    Ok(is_whole)
}

/// Runs the probes that `asked` names of `design`, read from `dir` of the checkout `top`, carries what they saw back into it where asked, and says whether each holds.
///
/// # Errors
/// There is no probe, or one cannot be read, run or carried back.
fn run_design_probes(
    (dir, top): (&Path, Option<&Path>),
    design: &fair_lang::Design,
    asked: &OutsideArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    use fair_target_verify::{Verify, carry_back_observations};

    let abs_dir = fair_os::Disk::real(dir);
    let project = abs_dir.parent().unwrap_or(&abs_dir);
    let roots = (top.unwrap_or(project), project);
    let (ok, observations) = Verify::run_probes(
        design,
        roots,
        asked.probes_dir.as_deref(),
        asked.require_coverage,
        out,
        err,
    )?;

    if asked.write_probes {
        let (p_rows, s_rows) = carry_back_observations(dir, &observations)
            .map_err(|why| std::io::Error::other(why.to_string()))?;
        writeln!(
            out,
            "carried back {p_rows} probe rows and {s_rows} size rows into {}/meta/",
            dir.display()
        )?;
    }
    Ok(ok)
}

/// `design view`: compares a command's rendered output, read from `output`, with the layout of the view `view`, and prints each line that departs from it; passes where none does.
///
/// # Errors
/// When the design or the output cannot be read, or `view` names no view laid out at a command.
pub(crate) fn view(
    dir: &Path,
    view: &fair_lang::NodeName,
    output: &crate::cli::OutputFrom,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let jobs = jobs()?;
    let opening = jobs.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let is_whole = all_read(&folder, err)?;
    let at = folder.at()?;
    let rendered = output.read()?;
    let misfits = at
        .design()
        .view_output(view, &rendered)
        .map_err(fair_project::ProjectError::from)?;
    for misfit in &misfits {
        writeln!(out, "{misfit}")?;
    }
    Ok(is_whole && misfits.is_empty())
}
