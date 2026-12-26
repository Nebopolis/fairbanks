//! `design fmt`, the command of a design folder on disk that needs no host.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;

use fair_project::{Folder, ToolSaid};

use super::error::Error;
use super::wiring::jobs;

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

/// `design audit`: prints formality, prose rules, external assumptions, `tests` tie classification, and dangling Rust item counts.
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
        "rules: {} total ({} proved, {} not shown, {} assumptions, {} failed)",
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
    if !summary.open_rules.is_empty() {
        writeln!(out, "\nrules not shown:")?;
        for rule in &summary.open_rules {
            writeln!(out, "  - {rule}")?;
        }
    }
    if !summary.assumptions.is_empty() {
        writeln!(out, "\nassumptions:")?;
        for r in &summary.assumptions {
            writeln!(out, "  - {r}")?;
        }
    }
    Ok(is_whole && summary.failed_rules.is_empty() && adopted_dangling == 0)
}

fn report_outcome(
    backend: &str,
    machine: &fair_target_verify::LoweredMachine,
    outcome: &fair_target_verify::CheckOutcome,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, std::io::Error> {
    use fair_target_verify::CheckOutcome;

    let name = &machine.source_name;
    match outcome {
        CheckOutcome::Passed {
            distinct_states,
            transitions_explored,
            diameter,
            unreachable_states,
            trap_cycles,
            ..
        } => {
            write!(
                out,
                "[{backend}] {name}: passed ({distinct_states} states, {transitions_explored} transitions, diameter {diameter})"
            )?;
            if !unreachable_states.is_empty() {
                write!(out, " [unreachable: {}]", unreachable_states.join(", "))?;
            }
            if !trap_cycles.is_empty() {
                let cycles: Vec<String> = trap_cycles
                    .iter()
                    .map(|c| format!("{{{}}}", c.join(", ")))
                    .collect();
                write!(out, " [trap-cycles: {}]", cycles.join(", "))?;
            }
            writeln!(out)?;
            for gap in fair_target_verify::outcome_verdicts(machine, outcome) {
                writeln!(err, "[{backend}] gap: {gap}")?;
            }
            Ok(true)
        }
        CheckOutcome::Deadlock { .. } | CheckOutcome::Violation { .. } => {
            for verdict in fair_target_verify::outcome_verdicts(machine, outcome) {
                writeln!(err, "[{backend}] {name}: {verdict}")?;
            }
            Ok(false)
        }
        CheckOutcome::Undecided { .. } | CheckOutcome::Unavailable { .. } => {
            for gap in fair_target_verify::outcome_verdicts(machine, outcome) {
                writeln!(err, "[{backend}] gap: {gap}")?;
            }
            Ok(matches!(outcome, CheckOutcome::Undecided { .. }))
        }
    }
}

fn report_product_clusters(
    lowered: &[fair_target_verify::LoweredMachine],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, std::io::Error> {
    use fair_target_verify::{ProductOutcome, check_interacting_products};

    /// The joint states the search of one cluster stops at.
    const JOINT_STATES: usize = 50_000;

    let clusters = check_interacting_products(lowered, JOINT_STATES);
    if clusters.is_empty() {
        writeln!(
            out,
            "[product-bfs] all {} machines have disjoint event alphabets (no multi-machine sync clusters)",
            lowered.len()
        )?;
        return Ok(true);
    }
    let mut ok = true;
    for (names, outcome) in &clusters {
        let label = names.join(" × ");
        match outcome {
            ProductOutcome::Passed {
                distinct_states,
                transitions_explored,
                truncated: true,
                ..
            } => {
                ok = false;
                writeln!(
                    err,
                    "[product-bfs] ({label}): stopped at its limit of {JOINT_STATES} joint states, with no deadlock in the {distinct_states} states and {transitions_explored} transitions it met, so it did not search the rest"
                )?;
            }
            ProductOutcome::Passed {
                distinct_states,
                transitions_explored,
                diameter,
                truncated: false,
                ..
            } => {
                writeln!(
                    out,
                    "[product-bfs] ({label}): passed ({distinct_states} joint states, {transitions_explored} transitions, diameter {diameter})"
                )?;
            }
            ProductOutcome::Unavailable { reason } => {
                ok = false;
                writeln!(err, "[product-bfs] ({label}): unavailable ({reason})")?;
            }
            ProductOutcome::Deadlock { states, trace } => {
                ok = false;
                let joined: Vec<String> = states.iter().map(|(m, s)| format!("{m}={s}")).collect();
                writeln!(
                    err,
                    "[product-bfs] ({label}): DEADLOCK at [{}] after {} steps",
                    joined.join(", "),
                    trace.len().saturating_sub(1)
                )?;
            }
        }
    }
    Ok(ok)
}

fn report_trace_file(
    lowered: &[fair_target_verify::LoweredMachine],
    trace_path: &Path,
    require_coverage: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    let report = fair_target_verify::verify_jsonl_trace_file_report(lowered, trace_path)
        .map_err(std::io::Error::other)?;
    if report.events_checked == 0 && report.mismatches.is_empty() {
        return Err(nothing(format!(
            "no trace event in {}",
            trace_path.display()
        )));
    }
    let source = trace_path.display().to_string();
    let found = fair_target_verify::trace_verdicts(&source, lowered, &report);
    for verdict in &found {
        writeln!(err, "[trace] {verdict}")?;
    }
    for machine in lowered {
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

/// Probe-execution options for `design verify`.
pub(crate) struct ProbeOptions<'a> {
    pub(crate) dir: Option<&'a Path>,
    pub(crate) write: bool,
}

/// Options for `design verify`.
pub(crate) struct VerifyOptions<'a> {
    pub(crate) emit: Option<&'a Path>,
    pub(crate) traces: Option<&'a Path>,
    pub(crate) witnesses: Option<&'a Path>,
    pub(crate) require_coverage: bool,
    pub(crate) product: bool,
    pub(crate) use_tlc: bool,
    pub(crate) probes: Option<ProbeOptions<'a>>,
}

/// `design verify`: lowers machines to TLA+/.cfg, runs explicit-state checking, verifies JSONL traces, and optionally runs world probes.
///
/// # Errors
/// When the design, trace file, or probes cannot be read, executed, or carried back, or there is nothing to verify: no state machine for what `opts` asks of one, no trace event, no probe, or coverage required of neither traces nor probes.
pub(crate) fn verify(
    dir: &Path,
    opts: &VerifyOptions<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    use fair_target_verify::{
        BuiltinChecker, ModelChecker as _, TlcChecker, check_design, covering_traces, emit_lowered,
        emit_suite, write_jsonl_trace_file,
    };

    if opts.require_coverage && opts.traces.is_none() && opts.probes.is_none() {
        return Err(nothing(
            "--require-coverage needs --traces or --probes, whose coverage it requires".to_owned(),
        ));
    }
    let jobs = jobs()?;
    let opening = jobs.opening()?;
    let folder = Folder::read(dir, &opening)?;
    let at = folder.at()?;
    let mut ok = all_read(&folder, err)?;
    let results = check_design(at.design(), &BuiltinChecker);

    let lowered: Vec<_> = results.iter().map(|(m, _)| m.clone()).collect();
    // The suite `--emit` writes and the probes need no machine.
    let needs_machine = (opts.probes.is_none() && opts.emit.is_none())
        || opts.traces.is_some()
        || opts.witnesses.is_some()
        || opts.product
        || opts.use_tlc;
    if lowered.is_empty() && needs_machine {
        return Err(nothing(format!(
            "the design in {} declares no state machine, so there is nothing to verify",
            dir.display()
        )));
    }

    if let Some(emit_dir) = opts.emit {
        let written = emit_lowered(emit_dir, &lowered)
            .map_err(|why| std::io::Error::other(why.to_string()))?;
        let counts = emit_suite(emit_dir, at.design(), Some(at.ties()))
            .map_err(|why| std::io::Error::other(why.to_string()))?;
        writeln!(
            out,
            "emitted {} files ({} obligations, {} vectors, {} negatives, {} boundaries) into {}",
            written.len() + 4,
            counts.obligations,
            counts.vectors,
            counts.negatives,
            counts.boundaries,
            emit_dir.display()
        )?;
    }

    if let Some(witness_path) = opts.witnesses {
        let events: Vec<_> = lowered.iter().flat_map(covering_traces).flatten().collect();
        write_jsonl_trace_file(witness_path, &events).map_err(std::io::Error::other)?;
        writeln!(
            out,
            "wrote {} covering witness events into {}",
            events.len(),
            witness_path.display()
        )?;
    }

    let tlc = TlcChecker::default();
    for (machine, outcome) in &results {
        ok &= report_outcome("builtin-bfs", machine, outcome, out, err)?;
        if opts.use_tlc {
            let tlc_out = tlc.check(machine);
            ok &= report_outcome("tlc", machine, &tlc_out, out, err)?;
        }
    }

    if opts.product {
        ok &= report_product_clusters(&lowered, out, err)?;
    }

    if let Some(trace_path) = opts.traces {
        ok &= report_trace_file(&lowered, trace_path, opts.require_coverage, out, err)?;
    }

    writeln!(
        out,
        "checked {} machines in {}",
        results.len(),
        files_read(at.design())
    )?;

    if let Some(probes) = &opts.probes {
        ok &= run_design_probes(
            (dir, folder.top()),
            at.design(),
            probes.dir,
            probes.write,
            opts.require_coverage,
            out,
            err,
        )?;
    }

    Ok(ok)
}

fn run_design_probes(
    (dir, top): (&Path, Option<&Path>),
    design: &fair_lang::Design,
    probes_dir: Option<&Path>,
    write: bool,
    require_coverage: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    use fair_target_verify::{Verify, carry_back_observations};

    let abs_dir = fair_os::Disk::real(dir);
    let project = abs_dir.parent().unwrap_or(&abs_dir);
    let roots = (top.unwrap_or(project), project);
    let (ok, observations) =
        Verify::run_probes(design, roots, probes_dir, require_coverage, out, err)?;

    if write {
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
