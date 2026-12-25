//! Language-agnostic verification suite artifacts and deterministic checkers
//! owned by the `oracle` layer of `deliver.verify`:
//!
//! - `# fair-obligations 1` (`obligations.jsonl`) + `# fair-obligation-results 1`
//! - `# fair-vectors 1` (`vectors.jsonl`) + `# fair-vector-results 1`
//! - `# fair-negative 1` (`negative.jsonl`) + `# fair-negative-results 1`
//! - `# fair-boundaries 1` (`boundaries.tsv`) checked over `fair-code`
//! - Cross-package surface matching (`check_consumer_surface` + `consumer_workspaces`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use fair_base::{
    Files, FolderPath, KeptFolder, Name, NodeKey, PartKey, RepoDir, RepoEntry, RepoPath, Unreadable,
};
use fair_code::{CodeFiles, CodeLanguage, ItemKey, ItemShape, Named, every_build_dir};
use fair_form::{Fault, Format, Json, Print, Printer, Raw};
use fair_lang::{Deliverable, DerivedObligation, Design};
use fair_os::{Disk, WholeFile as _};
use fair_ties::{CodeRole, TieRole, TieRows as _, TiesTable};
use serde::{Deserialize, Serialize};

use crate::target::{
    BOUNDARIES_FILE, NEGATIVE_FILE, OBLIGATIONS_FILE, VECTORS_FILE, VerifyFinding, resolve_node_ref,
};
use crate::verdict::{
    VerifyVerdict, boundary_verdict, coverage_missing_verdict, hygiene_verdict, negative_verdict,
    obligation_verdict, surface_mismatch_verdict, surface_verdict, vector_verdict,
};

/// Exact-match version for `# fair-vectors <version>` JSONL specs.
pub const VECTORS_VERSION: u32 = 1;
/// Exact-match version for `# fair-vector-results <version>` JSONL adapter outputs.
pub const VECTOR_RESULTS_VERSION: u32 = 1;
/// Exact-match version for `# fair-negative <version>` JSONL specs.
pub const NEGATIVE_VERSION: u32 = 1;
/// Exact-match version for `# fair-negative-results <version>` JSONL adapter outputs.
pub const NEGATIVE_RESULTS_VERSION: u32 = 1;
/// Exact-match version for `# fair-boundaries <version>` TSV specs.
pub const BOUNDARIES_VERSION: u32 = 1;
/// Exact-match version for `# fair-obligations <version>` deterministically generated JSONL specs.
pub const OBLIGATIONS_VERSION: u32 = 1;
/// Exact-match version for `# fair-obligation-results <version>` JSONL adapter outputs.
pub const OBLIGATION_RESULTS_VERSION: u32 = 1;

/// Plain UTF-8 text wrapper for reading and writing verification files through `fair-form`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlainText(pub(crate) String);

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainText, Fault> {
        todo!()
    }
}

impl Print for PlainText {
    fn print(&self, to: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

/// Fault returned when parsing a versioned verification suite file fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuiteFileFault {
    /// 1-based line number where parsing failed.
    pub line: usize,
    /// Human-readable reason.
    pub message: String,
}

impl fmt::Display for SuiteFileFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for SuiteFileFault {}

/// One concrete input/output verification vector evaluated against `.fair` via `fair-interp`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorSpec {
    /// Unique identifier for this vector (used as the `item` cell in `verifies` ties).
    pub id: String,
    /// `.fair` node path or key this vector verifies (e.g. `foundation.tiles.part.cut`).
    pub node: String,
    /// Design folder (slash-separated, or empty for root) in which `expr` is evaluated.
    pub folder: String,
    /// Optional `.fair` `use ...` header lines needed to bring sibling or std symbols into scope.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
    /// Concrete `.fair` expression evaluated by `fair-interp`.
    pub expr: String,
    /// Expected canonical printed value from `fair-interp`.
    pub expected: String,
}

/// Observed result of running one vector in a target-language adapter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorResult {
    /// Identifier matching [`VectorSpec::id`].
    pub id: String,
    /// Observed canonical printed value from the target implementation.
    pub actual: String,
    /// Optional explicit pass/fail flag from the adapter (if `Some(false)`, always treated as mismatch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
}

/// Failure from evaluating a [`VectorSpec`] against a [`Design`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VectorFailure {
    /// Identifier of the failing vector.
    pub id: String,
    /// Node path or key declared on the vector.
    pub node: String,
    /// Reason the vector failed.
    pub message: String,
}

/// Expected outcome of a negative verification case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NegativeExpect {
    /// The build/typecheck/API call must be rejected.
    Reject,
    /// Control case that must be accepted.
    Accept,
}

/// Declarative specification of a compile-time or API rejection invariant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NegativeSpec {
    /// Unique identifier for this case (used as the `item` cell in `verifies` ties).
    pub id: String,
    /// `.fair` node path or key this case verifies.
    pub node: String,
    /// Language-agnostic category (e.g. `compile_fail`, `api_reject`, `schema_reject`).
    pub kind: String,
    /// Whether the target must reject or accept the input.
    pub expect: NegativeExpect,
    /// Optional target-language command or test selector that exercises this case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Optional short snippet or description of the forbidden construct.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// Observed outcome reported by an adapter for a negative verification case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NegativeOutcome {
    /// The target rejected the construct as required.
    Rejected,
    /// The target accepted the construct.
    Accepted,
}

/// One observed negative-invariant result emitted in `# fair-negative-results 1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NegativeResult {
    /// Identifier matching [`NegativeSpec::id`].
    pub id: String,
    /// Observed outcome.
    pub outcome: NegativeOutcome,
    /// Optional diagnostic detail from the compiler or test runner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// One observed verification obligation result emitted in `# fair-obligation-results 1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationResult {
    /// Identifier matching [`DerivedObligation::id`].
    pub id: String,
    /// Whether the obligation verification passed.
    pub passed: bool,
    /// Optional diagnostic detail on failure (or observation summary on pass).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Counts of deterministically emitted verification suite files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmittedSuiteCounts {
    /// Number of obligations emitted in `obligations.jsonl`.
    pub obligations: usize,
    /// Number of vectors emitted in `vectors.jsonl`.
    pub vectors: usize,
    /// Number of negative cases emitted in `negative.jsonl`.
    pub negatives: usize,
    /// Number of boundary rules emitted in `boundaries.tsv`.
    pub boundaries: usize,
}

/// One language-agnostic cross-deliverable call-boundary rule from `# fair-boundaries 1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundaryRule {
    /// Unique identifier for this boundary rule (used as the `item` cell in `verifies` ties).
    pub id: String,
    /// `.fair` node path or key this boundary enforces.
    pub node: String,
    /// Target symbol path whose callers are restricted (e.g. `TiedParts::new` or `std::fs::File`).
    pub target_symbol: String,
    /// Path prefixes (from repository root) allowed to reference `target_symbol`.
    pub allowed_callers: Vec<String>,
    /// Human-readable reason explaining the architectural boundary.
    pub reason: String,
}

/// Validates an exact-match `# <tag> <version>` header line and iterates over `(line_no, trimmed)` data lines.
fn header_and_lines<'a>(
    text: &'a str,
    tag: &str,
    expected_version: u32,
) -> Result<Vec<(usize, &'a str)>, SuiteFileFault> {
    todo!()
}

/// Parses a `# fair-vectors 1` JSONL file.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn parse_vectors(text: &str) -> Result<Vec<VectorSpec>, SuiteFileFault> {
    todo!()
}

type VectorBatchKey = (FolderPath, Vec<String>);
type VectorBatch<'a> = Vec<(usize, &'a VectorSpec)>;

/// Evaluates every [`VectorSpec`] against `design` via `fair-interp` (batched per `(folder, uses)`)
/// and returns any failures.
///
/// Rejects vectors tied to trivial zero-parameter constant-boolean `.fair` stubs
/// (`fn foo → bool = true` / `false`): operational checks belong in `std.*` attributes,
/// parameterized `.fair` functions, and state machines.
#[must_use]
pub fn check_vectors_against_design(design: &Design, vectors: &[VectorSpec]) -> Vec<VectorFailure> {
    todo!()
}

/// A verification suite entry identified by `(id, expression)` when reconciling a stored
/// suite file against the suite currently derived from `.fair`.
pub trait SuiteEntry {
    /// Unique identifier for this entry in its suite file.
    fn entry_id(&self) -> &str;
    /// Expression or specification text identifying what this entry checks.
    fn entry_expr(&self) -> &str;
}

impl SuiteEntry for VectorSpec {
    fn entry_id(&self) -> &str {
        todo!()
    }

    fn entry_expr(&self) -> &str {
        todo!()
    }
}

impl SuiteEntry for NegativeSpec {
    fn entry_id(&self) -> &str {
        todo!()
    }

    fn entry_expr(&self) -> &str {
        todo!()
    }
}

impl SuiteEntry for DerivedObligation {
    fn entry_id(&self) -> &str {
        todo!()
    }

    fn entry_expr(&self) -> &str {
        todo!()
    }
}

/// Stored suite entries reconciled against the suite currently derived from `.fair`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconciledSuite<T> {
    active: Vec<T>,
    optional: Vec<T>,
    retired: BTreeSet<String>,
}

impl<T> ReconciledSuite<T> {
    /// Stored entries that currently gate adapter results (carrying derived expected values).
    #[must_use]
    pub fn active(&self) -> &[T] {
        todo!()
    }

    /// Ids of stored entries the design no longer derives; adapter outputs for these ids are
    /// neither mismatches nor missing coverage.
    #[must_use]
    pub fn retired(&self) -> &BTreeSet<String> {
        todo!()
    }

    /// Narrows the active and optional entries to a slice while keeping all retired stored ids.
    #[must_use]
    pub(crate) fn retain_active(mut self, mut keep: impl FnMut(&T) -> bool) -> Self {
        todo!()
    }

    /// Owes no answer to each active entry `optional` picks, which something else answers for: an
    /// adapter may leave it out, and an answer it gives is judged as any other.
    #[must_use]
    pub(crate) fn owing_none_of(mut self, optional: impl Fn(&T) -> bool) -> Self {
        todo!()
    }

    /// Each entry whose answer is judged where an adapter gives one.
    fn known(&self) -> impl Iterator<Item = &T> {
        todo!()
    }
}

/// Reconciles `stored` entries against `derived` entries matched by `(id, expression)`.
///
/// When `derived` is `None` (an ephemeral verify), every entry in `stored` stays active as
/// written. When `derived` is `Some`, each stored entry whose `(id, expression)` still appears
/// in `derived` stays active with the derived entry's expected value, and every other stored
/// entry is recorded in `retired` by id.
#[must_use]
pub fn reconcile_suite<T: SuiteEntry + Clone>(
    stored: &[T],
    derived: Option<&[T]>,
) -> ReconciledSuite<T> {
    todo!()
}

/// Parses a `# fair-vector-results 1` JSONL adapter output and verifies it against `suite`.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn verify_vector_results(
    source: &str,
    suite: &ReconciledSuite<VectorSpec>,
    text: &str,
) -> Result<Vec<VerifyVerdict>, SuiteFileFault> {
    todo!()
}

/// Parses a `# fair-negative 1` JSONL file.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn parse_negative(text: &str) -> Result<Vec<NegativeSpec>, SuiteFileFault> {
    todo!()
}

/// Parses a `# fair-negative-results 1` JSONL adapter output and verifies it against `suite`.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn verify_negative_results(
    source: &str,
    suite: &ReconciledSuite<NegativeSpec>,
    text: &str,
) -> Result<Vec<VerifyVerdict>, SuiteFileFault> {
    todo!()
}

/// Parses a `# fair-obligation-results 1` JSONL adapter output and verifies it against `suite`.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn verify_obligation_results(
    source: &str,
    suite: &ReconciledSuite<DerivedObligation>,
    text: &str,
) -> Result<Vec<VerifyVerdict>, SuiteFileFault> {
    todo!()
}

/// Filters `design.asked_obligations` to nodes held by `deliverable` (or all nodes if `None`).
#[must_use]
pub fn derived_obligations_for(
    design: &Design,
    deliverable: Option<&Deliverable>,
) -> Vec<DerivedObligation> {
    todo!()
}

/// Formats `obligations` as a deterministic `# fair-obligations 1` JSONL string.
#[must_use]
pub fn format_obligations(obligations: &[DerivedObligation]) -> String {
    todo!()
}

/// Parses a `# fair-obligations 1` JSONL file.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn parse_obligations(text: &str) -> Result<Vec<DerivedObligation>, SuiteFileFault> {
    todo!()
}

/// Synthesizes concrete vectors for `design`, filtered to `deliverable`.
#[must_use]
pub fn derived_vectors_for(design: &Design, deliverable: Option<&Deliverable>) -> Vec<VectorSpec> {
    todo!()
}

/// Formats `vectors` as a deterministic `# fair-vectors 1` JSONL string.
#[must_use]
pub fn format_vectors(vectors: &[VectorSpec]) -> String {
    todo!()
}

/// Deterministically derives negative verification specs from `.fair` (`pub opaque record`,
/// `via must_use`, `via reject`, and non-`pub` types in covered `deliver.code` packages).
#[must_use]
pub fn derived_negatives_for(
    design: &Design,
    deliverable: Option<&Deliverable>,
) -> Vec<NegativeSpec> {
    todo!()
}

/// Formats `negatives` as a deterministic `# fair-negative 1` JSONL string.
#[must_use]
pub fn format_negatives(negatives: &[NegativeSpec]) -> String {
    todo!()
}

fn boundary_slug(raw: &str) -> String {
    todo!()
}

fn code_deliverables_for_region(design: &Design, region: &str) -> BTreeSet<String> {
    todo!()
}

fn primary_node_of_code_deliverable(design: &Design, deliv: &Deliverable) -> Option<String> {
    todo!()
}

/// Deterministically derives `# fair-boundaries 1` rules from:
/// 1. `deliver.code` `owns = [...]` exclusive platform bindings, and
/// 2. `.fair` `via restrict { callers = { ... } }` attributes resolved against `deliver.code`
///    package folders and `carries` ties via `carried_symbols`.
#[must_use]
pub fn derived_boundaries_for<F>(
    design: &Design,
    deliverable: Option<&Deliverable>,
    carried_symbols: F,
) -> Vec<BoundaryRule>
where
    F: Fn(NodeKey) -> Vec<String>,
{
    todo!()
}

fn collect_owns_boundaries(
    design: &Design,
    deliverable: Option<&Deliverable>,
    by_id: &mut BTreeMap<String, BoundaryRule>,
) {
    todo!()
}

fn collect_restrict_boundaries<F: Fn(NodeKey) -> Vec<String>>(
    design: &Design,
    deliverable: Option<&Deliverable>,
    carried_symbols: &F,
    by_id: &mut BTreeMap<String, BoundaryRule>,
) {
    todo!()
}

/// Formats `rules` as a deterministic `# fair-boundaries 1` TSV string.
#[must_use]
pub fn format_boundaries(rules: &[BoundaryRule]) -> String {
    todo!()
}

/// Deterministically emits ALL verification suite files (`obligations.jsonl`, `vectors.jsonl`,
/// `negative.jsonl`, `boundaries.tsv`) into `dir` from `design` and optional `ties`.
///
/// # Errors
/// Returns [`fair_os::OsError`] when creating `dir` or writing any suite file fails.
pub fn emit_suite(
    dir: &Path,
    design: &Design,
    ties: Option<&TiesTable>,
) -> Result<EmittedSuiteCounts, fair_os::OsError> {
    todo!()
}

/// Parses a `# fair-boundaries 1` TSV file (`rule_id\tnode\ttarget_symbol\tallowed_callers\treason`).
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any row has fewer than 5 columns.
pub fn parse_boundaries(text: &str) -> Result<Vec<BoundaryRule>, SuiteFileFault> {
    todo!()
}

/// Splits a target symbol path across common language separators (`::`, `.`, `/`).
fn split_symbol_segments(symbol: &str) -> Vec<&str> {
    todo!()
}

/// Whether `referenced` (from `CodeItem::referenced_paths()`) matches `target_segments`.
///
/// Strips any leading empty/`::` segment from `referenced` and matches when `referenced`
/// equals `target_segments` or ends with `target_segments` (e.g. `fair_ties::TiedParts::new`
/// matches `TiedParts::new` and `std::fs::File` matches `std::fs::File`).
fn path_matches_target(referenced: &[String], target_segments: &[&str]) -> bool {
    todo!()
}

/// Whether `path` is permitted by a boundary rule's `allowed_callers` prefixes.
fn caller_allowed(path: &str, allowed_callers: &[String]) -> bool {
    todo!()
}

/// Whether `path` lies in a non-production directory (`tests/`, `benches/`, `examples/`, `.claude/`, the shared folder, `.git/`, a host-kept folder, `verify/`, or a build directory).
fn is_non_prod_path(path: &RepoPath, build_dirs: &BTreeSet<fair_base::DirName>) -> bool {
    todo!()
}

/// Verifies every cross-deliverable boundary rule in `rules`:
/// - `dep:<package>` rules check package manifest dependencies via `CodeSurface`
///   (`Package::by_path` and `Package::elsewhere`), replacing static layering configs.
/// - All other rules check cross-deliverable symbol references over all production
///   source files via `fair-code` (`CodeItem::referenced_paths`).
///
fn check_dep_boundaries(
    all_paths: &[RepoPath],
    build_dirs: &BTreeSet<fair_base::DirName>,
    reading: &CodeFiles,
    dep_rules: &[(&BoundaryRule, &str)],
    verdicts: &mut Vec<VerifyVerdict>,
) -> Result<(), Unreadable> {
    todo!()
}

/// # Errors
/// Returns [`Unreadable`] when listing or reading repository files fails.
pub fn check_boundaries(
    files: &dyn Files,
    reading: &CodeFiles,
    rules: &[BoundaryRule],
) -> Result<Vec<VerifyVerdict>, Unreadable> {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "helper shares surface-check state across opaque items"
)]
fn check_opaque_export(
    design: &Design,
    reading: &CodeFiles,
    pkg_name: &str,
    export_path: &str,
    node: NodeKey,
    path: &RepoPath,
    item_key: &ItemKey,
    seen: &mut BTreeSet<(NodeKey, String)>,
    verdicts: &mut Vec<VerifyVerdict>,
) -> Result<(), Unreadable> {
    todo!()
}

#[expect(
    clippy::type_complexity,
    reason = "local lookup index mapping ItemKey and leaf names to design NodeKeys"
)]
fn index_surface_nodes<'a>(
    design: &Design,
    dir: &RepoDir,
    carried_items: &'a [(NodeKey, RepoPath, ItemKey)],
) -> (
    BTreeMap<&'a ItemKey, Vec<(NodeKey, &'a RepoPath)>>,
    BTreeMap<String, Vec<NodeKey>>,
) {
    todo!()
}

/// Verifies that delivered packages under `code_dirs` obey `.fair` visibility and opacity:
/// - Every exported package-root item must match a `pub` `.fair` node (either by exact `carries`
///   `ItemKey` or by carried leaf name when files were reorganized).
/// - Non-`pub` `.fair` nodes must not be exported from the package root.
/// - `pub opaque record` `.fair` nodes must not be exported as open enums with public variants
///   or structs exposing public fields not marked `pub` in `.fair`.
///
/// # Errors
/// Returns [`Unreadable`] when reading package manifests or source files fails.
pub fn check_surface_and_opacity(
    design: &Design,
    reading: &CodeFiles,
    code_dirs: &[RepoDir],
    carried_items: &[(NodeKey, RepoPath, ItemKey)],
) -> Result<Vec<VerifyVerdict>, Unreadable> {
    todo!()
}

/// Discovers all Cargo package folders under `files` (excluding build/test/example folders).
fn all_package_dirs(
    files: &dyn Files,
    build_dirs: &BTreeSet<fair_base::DirName>,
) -> Result<(Vec<RepoPath>, Vec<RepoDir>), Unreadable> {
    todo!()
}

/// Returns the deduplicated Cargo workspace roots (or standalone package dirs) of every
/// consumer package in `files` that depends by path on any package in `target_dirs`.
///
/// # Errors
/// Returns [`Unreadable`] when listing or reading repository manifests fails.
pub fn consumer_workspaces(
    files: &dyn Files,
    reading: &CodeFiles,
    target_dirs: &[RepoDir],
) -> Result<Vec<RepoDir>, Unreadable> {
    todo!()
}

/// Verifies the cross-package surface contract ("target code X must satisfy consumer code Y"):
/// for every package `Y` in `files` that depends by path on a target package `X` in
/// `target_dirs`, every root symbol `X::<sym>` referenced by `Y` (across `Y`'s modules
/// and integration `tests/*.rs` files) must be exported by `X`, as an item or as a macro.
///
/// # Errors
/// Returns [`Unreadable`] when listing or reading package manifests or source files fails.
pub fn check_consumer_surface(
    files: &dyn Files,
    reading: &CodeFiles,
    target_dirs: &[RepoDir],
) -> Result<Vec<VerifyVerdict>, Unreadable> {
    todo!()
}

fn check_consumer_file_refs(
    reading: &CodeFiles,
    path: &RepoPath,
    consumer_name: &str,
    watched: &[(String, &str, &BTreeSet<String>)],
    reported: &mut BTreeSet<(String, String, String)>,
    verdicts: &mut Vec<VerifyVerdict>,
) -> Result<(), Unreadable> {
    todo!()
}

/// Checks every non-test production module of packages under `code_dirs` for
/// `unsafe`, `#[allow(...)]`, unguarded panics, and silent error drops via `fair-code`.
///
/// # Errors
/// Returns [`Unreadable`] when reading package manifests or source files fails.
pub fn check_prod_hygiene(
    reading: &CodeFiles,
    code_dirs: &[RepoDir],
) -> Result<Vec<VerifyVerdict>, Unreadable> {
    todo!()
}

/// Identifies the kind of adapter output file from its first non-empty version header line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    /// `# fair-trace 1` JSONL execution trace.
    Trace,
    /// `# fair-vector-results 1` JSONL vector observations.
    VectorResults,
    /// `# fair-negative-results 1` JSONL negative-case observations.
    NegativeResults,
    /// `# fair-obligation-results 1` JSONL derived-obligation observations.
    ObligationResults,
}

/// Classifies a single header line as one of the four versioned adapter output kinds.
fn classify_header_line(trimmed: &str) -> Option<OutputKind> {
    todo!()
}

/// Classifies an adapter output file from its first non-empty line.
#[must_use]
pub fn classify_output(text: &str) -> Option<OutputKind> {
    todo!()
}

/// Splits a multi-section adapter output file into `(OutputKind, section_text)` pairs.
///
/// Each section begins at a recognized `# fair-*-1` header line and extends until the next
/// recognized header line (or end of file). A single-section file yields a 1-element `Vec`;
/// an output with no recognized header yields an empty `Vec`.
#[must_use]
pub fn split_output_sections(text: &str) -> Vec<(OutputKind, String)> {
    todo!()
}

/// Helper to build a [`VerifyVerdict`] from a [`VectorFailure`].
#[must_use]
pub fn vector_failure_verdict(failure: &VectorFailure) -> VerifyVerdict {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_verifies_vector_results() {
        todo!()
    }

    #[test]
    fn parses_and_verifies_negative_results() {
        todo!()
    }

    #[test]
    fn parses_boundaries_and_matches_segments() {
        todo!()
    }

    #[test]
    fn classify_output_distinguishes_all_four_formats() {
        todo!()
    }

    #[test]
    fn parses_and_verifies_obligation_results() {
        todo!()
    }

    #[test]
    fn an_answer_nobody_owes_is_judged_and_its_absence_is_no_gap() {
        todo!()
    }

    #[test]
    fn check_vectors_evaluates_against_fair_design_and_rejects_trivial_stubs() {
        todo!()
    }

    #[test]
    fn derives_and_round_trips_obligations_from_fair_and_std_attrs() {
        todo!()
    }

    #[test]
    fn derives_contract_statements_and_no_row_for_ops_that_state_nothing() {
        todo!()
    }

    #[test]
    fn verification_keeps_probes_and_accepted_tests_independent_of_oracle_and_adapters() {
        todo!()
    }

    #[test]
    fn scoped_verify_excludes_out_of_scope_variant_obligations() {
        todo!()
    }

    #[test]
    fn reconcile_suite_updates_expected_retires_stale_and_preserves_ephemeral() {
        todo!()
    }
}
