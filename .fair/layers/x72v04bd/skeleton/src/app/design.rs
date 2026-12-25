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
    todo!()
}

/// The refusal of a call that had nothing to work on, which `why` says.
pub(crate) fn nothing(why: String) -> Error {
    todo!()
}

/// Names on `err` each file of `folder` that does not parse, which its commands leave out, and says whether all parse.
fn all_read(folder: &Folder, err: &mut dyn Write) -> Result<bool, Error> {
    todo!()
}

/// How many `.fair` files `design` was read from, in words.
fn files_read(design: &fair_lang::Design) -> String {
    todo!()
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
    todo!()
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
    todo!()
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
    todo!()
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
    todo!()
}

fn report_outcome(
    backend: &str,
    machine: &fair_target_verify::LoweredMachine,
    outcome: &fair_target_verify::CheckOutcome,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, std::io::Error> {
    todo!()
}

fn report_product_clusters(
    lowered: &[fair_target_verify::LoweredMachine],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, std::io::Error> {
    todo!()
}

fn report_trace_file(
    lowered: &[fair_target_verify::LoweredMachine],
    trace_path: &Path,
    require_coverage: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<bool, Error> {
    todo!()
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
    todo!()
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
    todo!()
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
    todo!()
}
