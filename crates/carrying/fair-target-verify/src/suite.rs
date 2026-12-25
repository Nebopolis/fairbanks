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
use fair_model::{TRACE_VERSION, TraceEvent, TraceFieldValue};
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
        Ok(PlainText(raw.text()?.to_owned()))
    }
}

impl Print for PlainText {
    fn print(&self, to: &mut Printer<'_>) -> std::io::Result<()> {
        use std::io::Write as _;
        to.write_all(self.0.as_bytes())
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
        write!(f, "line {}: {}", self.line, self.message)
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
    let expected_header = format!("# {tag} {expected_version}");
    let mut saw_header = false;
    let mut rows = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = idx + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !saw_header {
            if trimmed != expected_header {
                return Err(SuiteFileFault {
                    line,
                    message: format!(
                        "expected version header `{expected_header}`, found `{trimmed}`"
                    ),
                });
            }
            saw_header = true;
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        rows.push((line, trimmed));
    }
    if !saw_header {
        return Err(SuiteFileFault {
            line: 1,
            message: format!("missing required version header `{expected_header}`"),
        });
    }
    Ok(rows)
}

/// Parses a `# fair-vectors 1` JSONL file.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn parse_vectors(text: &str) -> Result<Vec<VectorSpec>, SuiteFileFault> {
    let rows = header_and_lines(text, "fair-vectors", VECTORS_VERSION)?;
    let mut out = Vec::with_capacity(rows.len());
    let mut seen = BTreeSet::new();
    for (line, trimmed) in rows {
        let Json(spec) =
            Json::<VectorSpec>::read_bytes(trimmed.as_bytes()).map_err(|err| SuiteFileFault {
                line,
                message: format!("invalid vector JSON: {err}"),
            })?;
        if spec.id.trim().is_empty() {
            return Err(SuiteFileFault {
                line,
                message: "vector `id` must not be empty".to_owned(),
            });
        }
        if !seen.insert(spec.id.clone()) {
            return Err(SuiteFileFault {
                line,
                message: format!("duplicate vector id `{}`", spec.id),
            });
        }
        out.push(spec);
    }
    Ok(out)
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
    let mut failures = Vec::new();
    let mut batches: BTreeMap<VectorBatchKey, VectorBatch<'_>> = BTreeMap::new();

    for (idx, spec) in vectors.iter().enumerate() {
        if let Some(key) = resolve_node_ref(design, &spec.node)
            && design.node_is_trivial_const_fn(key)
        {
            failures.push((
                idx,
                VectorFailure {
                    id: spec.id.clone(),
                    node: spec.node.clone(),
                    message: format!(
                        "vector `{}` references trivial constant-bool stub `{}`; model real parameterized logic or `std.*` attributes",
                        spec.id, spec.node
                    ),
                },
            ));
            continue;
        }
        let folder = match spec.folder.parse::<FolderPath>() {
            Ok(folder) => folder,
            Err(err) => {
                failures.push((
                    idx,
                    VectorFailure {
                        id: spec.id.clone(),
                        node: spec.node.clone(),
                        message: format!("invalid folder `{}`: {err}", spec.folder),
                    },
                ));
                continue;
            }
        };
        batches
            .entry((folder, spec.uses.clone()))
            .or_default()
            .push((idx, spec));
    }

    for ((folder, uses), items) in batches {
        let exprs: Vec<&str> = items.iter().map(|(_, s)| s.expr.as_str()).collect();
        let results = design.eval_exprs_in(&folder, &uses, &exprs);
        for ((idx, spec), res) in items.into_iter().zip(results) {
            match res {
                Ok(actual) => {
                    if actual.trim() != spec.expected.trim() {
                        failures.push((
                            idx,
                            VectorFailure {
                                id: spec.id.clone(),
                                node: spec.node.clone(),
                                message: format!(
                                    "vector `{}` (`{}`): design evaluated to `{actual}`, expected `{}`",
                                    spec.id, spec.expr, spec.expected
                                ),
                            },
                        ));
                    }
                }
                Err(err) => {
                    failures.push((
                        idx,
                        VectorFailure {
                            id: spec.id.clone(),
                            node: spec.node.clone(),
                            message: format!("vector `{}` failed to evaluate: {err}", spec.id),
                        },
                    ));
                }
            }
        }
    }

    failures.sort_by_key(|(idx, _)| *idx);
    failures.into_iter().map(|(_, f)| f).collect()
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
        &self.id
    }

    fn entry_expr(&self) -> &str {
        &self.expr
    }
}

impl SuiteEntry for NegativeSpec {
    fn entry_id(&self) -> &str {
        &self.id
    }

    fn entry_expr(&self) -> &str {
        self.snippet.as_deref().unwrap_or("")
    }
}

impl SuiteEntry for DerivedObligation {
    fn entry_id(&self) -> &str {
        &self.id
    }

    fn entry_expr(&self) -> &str {
        &self.spec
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
        &self.active
    }

    /// Ids of stored entries the design no longer derives; adapter outputs for these ids are
    /// neither mismatches nor missing coverage.
    #[must_use]
    pub fn retired(&self) -> &BTreeSet<String> {
        &self.retired
    }

    /// Narrows the active and optional entries to a slice while keeping all retired stored ids.
    #[must_use]
    pub(crate) fn retain_active(mut self, mut keep: impl FnMut(&T) -> bool) -> Self {
        self.active.retain(&mut keep);
        self.optional.retain(keep);
        self
    }

    /// Owes no answer to each active entry `optional` picks, which something else answers for: an
    /// adapter may leave it out, and an answer it gives is judged as any other.
    #[must_use]
    pub(crate) fn owing_none_of(mut self, optional: impl Fn(&T) -> bool) -> Self {
        let (free, owed) = (self.active.into_iter()).partition(|entry| optional(entry));
        self.active = owed;
        self.optional.extend::<Vec<T>>(free);
        self
    }

    /// Each entry whose answer is judged where an adapter gives one.
    fn known(&self) -> impl Iterator<Item = &T> {
        self.active.iter().chain(&self.optional)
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
    let Some(derived) = derived else {
        return ReconciledSuite {
            active: stored.to_vec(),
            optional: Vec::new(),
            retired: BTreeSet::new(),
        };
    };
    let by_key: BTreeMap<(&str, &str), &T> = derived
        .iter()
        .map(|entry| ((entry.entry_id(), entry.entry_expr()), entry))
        .collect();
    let mut active = Vec::with_capacity(stored.len());
    let mut retired = BTreeSet::new();
    for entry in stored {
        let key = (entry.entry_id(), entry.entry_expr());
        if let Some(current) = by_key.get(&key) {
            active.push((*current).clone());
        } else {
            retired.insert(key.0.to_owned());
        }
    }
    ReconciledSuite {
        active,
        optional: Vec::new(),
        retired,
    }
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
    let rows = header_and_lines(text, "fair-vector-results", VECTOR_RESULTS_VERSION)?;
    let by_id: BTreeMap<&str, &VectorSpec> = suite
        .active()
        .iter()
        .map(|spec| (spec.id.as_str(), spec))
        .collect();
    let mut seen = BTreeSet::new();
    let mut verdicts = Vec::new();

    for (line, trimmed) in rows {
        let Json(res) =
            Json::<VectorResult>::read_bytes(trimmed.as_bytes()).map_err(|err| SuiteFileFault {
                line,
                message: format!("invalid vector result JSON: {err}"),
            })?;
        let Some(spec) = by_id.get(res.id.as_str()) else {
            if suite.retired().contains(res.id.as_str()) {
                continue;
            }
            verdicts.push(
                coverage_missing_verdict(format!(
                    "{source}:{line}: unknown vector result id `{}`",
                    res.id
                ))
                .with_subject(format!("vector:unknown:{source}:{}", res.id)),
            );
            continue;
        };
        seen.insert(res.id.clone());
        if res.ok == Some(false) || res.actual.trim() != spec.expected.trim() {
            verdicts.push(
                vector_verdict(format!(
                    "{source}:{line}: vector `{}` (`{}`) observed `{}`, expected `{}`",
                    spec.id, spec.node, res.actual, spec.expected
                ))
                .with_subject(format!("vector:{source}:{}", spec.id)),
            );
        }
    }

    for spec in suite.active() {
        if !seen.contains(&spec.id) {
            verdicts.push(
                coverage_missing_verdict(format!(
                    "{source}: missing observed result for vector `{}` (`{}`)",
                    spec.id, spec.node
                ))
                .with_subject(format!("vector:missing:{source}:{}", spec.id)),
            );
        }
    }

    Ok(verdicts)
}

/// Parses a `# fair-negative 1` JSONL file.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn parse_negative(text: &str) -> Result<Vec<NegativeSpec>, SuiteFileFault> {
    let rows = header_and_lines(text, "fair-negative", NEGATIVE_VERSION)?;
    let mut out = Vec::with_capacity(rows.len());
    let mut seen = BTreeSet::new();
    for (line, trimmed) in rows {
        let Json(spec) =
            Json::<NegativeSpec>::read_bytes(trimmed.as_bytes()).map_err(|err| SuiteFileFault {
                line,
                message: format!("invalid negative spec JSON: {err}"),
            })?;
        if spec.id.trim().is_empty() {
            return Err(SuiteFileFault {
                line,
                message: "negative case `id` must not be empty".to_owned(),
            });
        }
        if !seen.insert(spec.id.clone()) {
            return Err(SuiteFileFault {
                line,
                message: format!("duplicate negative case id `{}`", spec.id),
            });
        }
        out.push(spec);
    }
    Ok(out)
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
    let rows = header_and_lines(text, "fair-negative-results", NEGATIVE_RESULTS_VERSION)?;
    let by_id: BTreeMap<&str, &NegativeSpec> = suite
        .active()
        .iter()
        .map(|spec| (spec.id.as_str(), spec))
        .collect();
    let mut seen = BTreeSet::new();
    let mut verdicts = Vec::new();

    for (line, trimmed) in rows {
        let Json(res) = Json::<NegativeResult>::read_bytes(trimmed.as_bytes()).map_err(|err| {
            SuiteFileFault {
                line,
                message: format!("invalid negative result JSON: {err}"),
            }
        })?;
        let Some(spec) = by_id.get(res.id.as_str()) else {
            if suite.retired().contains(res.id.as_str()) {
                continue;
            }
            verdicts.push(
                coverage_missing_verdict(format!(
                    "{source}:{line}: unknown negative case id `{}`",
                    res.id
                ))
                .with_subject(format!("negative:unknown:{source}:{}", res.id)),
            );
            continue;
        };
        seen.insert(res.id.clone());
        let expected_outcome = match spec.expect {
            NegativeExpect::Reject => NegativeOutcome::Rejected,
            NegativeExpect::Accept => NegativeOutcome::Accepted,
        };
        if res.outcome != expected_outcome {
            let detail = res
                .detail
                .as_deref()
                .map_or_else(String::new, |d| format!(" ({d})"));
            verdicts.push(
                negative_verdict(format!(
                    "{source}:{line}: negative case `{}` (`{}`, {}) expected `{:?}` but got `{:?}`{detail}",
                    spec.id, spec.node, spec.kind, spec.expect, res.outcome
                ))
                .with_subject(format!("negative:{source}:{}", spec.id)),
            );
        }
    }

    for spec in suite.active() {
        if !seen.contains(&spec.id) {
            verdicts.push(
                coverage_missing_verdict(format!(
                    "{source}: missing observed result for negative case `{}` (`{}`)",
                    spec.id, spec.node
                ))
                .with_subject(format!("negative:missing:{source}:{}", spec.id)),
            );
        }
    }

    Ok(verdicts)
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
    let rows = header_and_lines(text, "fair-obligation-results", OBLIGATION_RESULTS_VERSION)?;
    let by_id: BTreeMap<&str, &DerivedObligation> =
        suite.known().map(|spec| (spec.id.as_str(), spec)).collect();
    let mut seen = BTreeSet::new();
    let mut verdicts = Vec::new();

    for (line, trimmed) in rows {
        let Json(res) =
            Json::<ObligationResult>::read_bytes(trimmed.as_bytes()).map_err(|err| {
                SuiteFileFault {
                    line,
                    message: format!("invalid obligation result JSON: {err}"),
                }
            })?;
        let Some(spec) = by_id.get(res.id.as_str()) else {
            if suite.retired().contains(res.id.as_str()) {
                continue;
            }
            verdicts.push(
                coverage_missing_verdict(format!(
                    "{source}:{line}: unknown obligation id `{}`",
                    res.id
                ))
                .with_subject(format!("obligation:unknown:{source}:{}", res.id)),
            );
            continue;
        };
        seen.insert(res.id.clone());
        if !res.passed {
            let detail = res
                .detail
                .as_deref()
                .map_or_else(String::new, |d| format!(" ({d})"));
            verdicts.push(
                obligation_verdict(format!(
                    "{source}:{line}: obligation `{}` (`{}`, {}) failed{detail}",
                    spec.id, spec.node, spec.source
                ))
                .with_subject(format!("obligation:{source}:{}", spec.id)),
            );
        }
    }

    for spec in suite.active() {
        if !seen.contains(&spec.id) {
            verdicts.push(
                coverage_missing_verdict(format!(
                    "{source}: missing observed result for obligation `{}` (`{}`, {})",
                    spec.id, spec.node, spec.source
                ))
                .with_subject(format!("obligation:missing:{source}:{}", spec.id)),
            );
        }
    }

    Ok(verdicts)
}

/// Filters `design.asked_obligations` to nodes held by `deliverable` (or all nodes if `None`).
#[must_use]
pub fn derived_obligations_for(
    design: &Design,
    deliverable: Option<&Deliverable>,
) -> Vec<DerivedObligation> {
    let all = design.asked_obligations(&BTreeSet::new());
    let Some(deliv) = deliverable else {
        return all;
    };
    all.into_iter()
        .filter(|ob| {
            let Some(key) = ob.key else {
                return false;
            };
            design
                .part(&PartKey::Section(key))
                .is_some_and(|part| design.holds_part(deliv, part))
        })
        .collect()
}

/// Formats `obligations` as a deterministic `# fair-obligations 1` JSONL string.
#[must_use]
pub fn format_obligations(obligations: &[DerivedObligation]) -> String {
    let mut bytes = format!("# fair-obligations {OBLIGATIONS_VERSION}\n").into_bytes();
    for ob in obligations {
        let _ = Json(ob).write_line(&mut bytes);
    }
    PlainText::read_bytes(&bytes).map_or_else(|_| String::new(), |p| p.0)
}

/// Parses a `# fair-obligations 1` JSONL file.
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any line fails JSON decoding.
pub fn parse_obligations(text: &str) -> Result<Vec<DerivedObligation>, SuiteFileFault> {
    let rows = header_and_lines(text, "fair-obligations", OBLIGATIONS_VERSION)?;
    let mut out = Vec::with_capacity(rows.len());
    let mut seen = BTreeSet::new();
    for (line, trimmed) in rows {
        let Json(ob) =
            Json::<DerivedObligation>::read_bytes(trimmed.as_bytes()).map_err(|err| {
                SuiteFileFault {
                    line,
                    message: format!("invalid obligation JSON: {err}"),
                }
            })?;
        if !seen.insert(ob.id.clone()) {
            return Err(SuiteFileFault {
                line,
                message: format!("duplicate obligation id `{}`", ob.id),
            });
        }
        out.push(ob);
    }
    Ok(out)
}

/// Synthesizes concrete vectors for `design`, filtered to `deliverable`.
#[must_use]
pub fn derived_vectors_for(design: &Design, deliverable: Option<&Deliverable>) -> Vec<VectorSpec> {
    design
        .synthesize_vectors()
        .into_iter()
        .filter(|v| {
            let Some(deliv) = deliverable else {
                return true;
            };
            let Some(key) = v.call.key else {
                return false;
            };
            design
                .part(&PartKey::Section(key))
                .is_some_and(|part| design.holds_part(deliv, part))
        })
        .map(|v| VectorSpec {
            id: v.call.id,
            node: v.call.node,
            folder: fair_base::Word::word(&v.call.folder).to_string(),
            uses: v.call.uses,
            expr: v.call.expr,
            expected: v.expected,
        })
        .collect()
}

/// Formats `vectors` as a deterministic `# fair-vectors 1` JSONL string.
#[must_use]
pub fn format_vectors(vectors: &[VectorSpec]) -> String {
    let mut bytes = format!("# fair-vectors {VECTORS_VERSION}\n").into_bytes();
    for v in vectors {
        let _ = Json(v).write_line(&mut bytes);
    }
    PlainText::read_bytes(&bytes).map_or_else(|_| String::new(), |p| p.0)
}

/// Deterministically derives negative verification specs from `.fair` (`pub opaque record`,
/// `via must_use`, `via reject`, and non-`pub` types in covered `deliver.code` packages).
#[must_use]
pub fn derived_negatives_for(
    design: &Design,
    deliverable: Option<&Deliverable>,
) -> Vec<NegativeSpec> {
    let mut by_id: BTreeMap<String, NegativeSpec> = BTreeMap::new();
    for neg in design.derived_negatives() {
        if let Some(deliv) = deliverable
            && let Some(key) = neg.key
            && !design
                .part(&PartKey::Section(key))
                .is_some_and(|part| design.holds_part(deliv, part))
        {
            continue;
        }
        by_id.insert(
            neg.id.clone(),
            NegativeSpec {
                id: neg.id,
                node: neg.node,
                kind: neg.kind,
                expect: NegativeExpect::Reject,
                command: None,
                snippet: Some(neg.snippet),
            },
        );
    }

    // Derive one private-export negative spec per covered non-`ties_only` `deliver.code`
    // package that declares both `pub` exports and private PascalCase `record`/`enum` types.
    for (deliv, dir) in crate::target::carried_code(design) {
        let mut has_pub = false;
        let mut priv_types: BTreeSet<String> = BTreeSet::new();
        let mut anchor_node: Option<String> = None;
        for part in design.parts() {
            if !design.holds_part(deliv, part) {
                continue;
            }
            if let Some(verify_d) = deliverable
                && !design.holds_part(verify_d, part)
            {
                continue;
            }
            if let Some(node) = part.as_node() {
                if design.node_is_pub(node.key) {
                    has_pub = true;
                    if anchor_node.is_none() {
                        anchor_node = node.label.path().map(ToString::to_string);
                    }
                }
                if let Some((_, name)) = design.private_types_in_part(part) {
                    priv_types.insert(name);
                }
            }
        }
        if has_pub
            && !priv_types.is_empty()
            && let Some(node) = anchor_node
        {
            let dir_str = dir.to_string();
            let dir_clean = dir_str.trim_end_matches('/');
            let pkg_name = dir_clean.rsplit('/').next().unwrap_or(dir_clean);
            let id = format!("private_exports:{pkg_name}");
            let names: Vec<String> = priv_types.into_iter().collect();
            by_id.insert(
                id.clone(),
                NegativeSpec {
                    id,
                    node,
                    kind: "compile_fail".to_owned(),
                    expect: NegativeExpect::Reject,
                    command: None,
                    snippet: Some(format!("private_types=[{}]", names.join(", "))),
                },
            );
        }
    }

    by_id.into_values().collect()
}

/// Formats `negatives` as a deterministic `# fair-negative 1` JSONL string.
#[must_use]
pub fn format_negatives(negatives: &[NegativeSpec]) -> String {
    let mut bytes = format!("# fair-negative {NEGATIVE_VERSION}\n").into_bytes();
    for neg in negatives {
        let _ = Json(neg).write_line(&mut bytes);
    }
    PlainText::read_bytes(&bytes).map_or_else(|_| String::new(), |p| p.0)
}

fn boundary_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn code_deliverables_for_region(design: &Design, region: &str) -> BTreeSet<String> {
    let prefix: Vec<&str> = region.split('.').filter(|s| !s.is_empty()).collect();
    let mut dirs = BTreeSet::new();
    if prefix.is_empty() {
        return dirs;
    }
    for deliv in design.deliverables().iter() {
        if deliv.kind != fair_base::fixed!(fair_lang::KindName, "code") {
            continue;
        }
        let RepoEntry::Dir(dir) = deliv.entry() else {
            continue;
        };
        let matches = design.parts().iter().any(|part| {
            if !design.holds_part(deliv, part) {
                return false;
            }
            let folder_steps = part.file.folder().names();
            if folder_steps.len() >= prefix.len()
                && folder_steps
                    .iter()
                    .zip(&prefix)
                    .all(|(a, b)| a.as_str() == *b)
            {
                return true;
            }
            part.as_node()
                .and_then(|n| n.label.path())
                .is_some_and(|p| {
                    let steps = p.steps();
                    steps.len() >= prefix.len()
                        && steps.iter().zip(&prefix).all(|(a, b)| a.as_str() == *b)
                })
        });
        if matches {
            dirs.insert(dir.to_string().trim_end_matches('/').to_owned());
        }
    }
    dirs
}

fn primary_node_of_code_deliverable(design: &Design, deliv: &Deliverable) -> Option<String> {
    if !deliv.folder.names().is_empty() {
        return Some(
            deliv
                .folder
                .names()
                .iter()
                .map(fair_base::Name::as_str)
                .collect::<Vec<_>>()
                .join("."),
        );
    }
    for part in design.parts() {
        if !design.holds_part(deliv, part) {
            continue;
        }
        if let Some(node) = part.as_node()
            && let Some(path) = node.label.path()
        {
            return Some(path.to_string());
        }
    }
    None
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
    let mut by_id: BTreeMap<String, BoundaryRule> = BTreeMap::new();
    collect_owns_boundaries(design, deliverable, &mut by_id);
    collect_restrict_boundaries(design, deliverable, &carried_symbols, &mut by_id);
    by_id.into_values().collect()
}

fn collect_owns_boundaries(
    design: &Design,
    deliverable: Option<&Deliverable>,
    by_id: &mut BTreeMap<String, BoundaryRule>,
) {
    let owns_field = fair_base::fixed!(Name, "owns");
    for deliv in design.deliverables().iter() {
        if deliv.kind != fair_base::fixed!(fair_lang::KindName, "code") {
            continue;
        }
        let RepoEntry::Dir(dir) = deliv.entry() else {
            continue;
        };
        let owned = deliv.texts_of(&owns_field);
        if owned.is_empty() {
            continue;
        }
        if let Some(verify_d) = deliverable {
            let overlaps = design
                .parts()
                .iter()
                .any(|part| design.holds_part(deliv, part) && design.holds_part(verify_d, part));
            if !overlaps {
                continue;
            }
        }
        let dir_raw = dir.to_string();
        let dir_str = dir_raw.trim_end_matches('/');
        let pkg_name = dir_str.rsplit('/').next().unwrap_or(dir_str);
        let Some(node) = primary_node_of_code_deliverable(design, deliv) else {
            continue;
        };
        for sym in owned {
            let id = format!("owns:{pkg_name}:{}", boundary_slug(&sym));
            let allowed = if sym.starts_with("dep:") {
                vec![format!("{dir_str}/")]
            } else {
                vec![format!("{dir_str}/src/")]
            };
            by_id.insert(
                id.clone(),
                BoundaryRule {
                    id,
                    node: node.clone(),
                    target_symbol: sym,
                    allowed_callers: allowed,
                    reason: format!("Owned exclusively by `{pkg_name}` via `deliver.code.owns`"),
                },
            );
        }
    }
}

fn collect_restrict_boundaries<F: Fn(NodeKey) -> Vec<String>>(
    design: &Design,
    deliverable: Option<&Deliverable>,
    carried_symbols: &F,
    by_id: &mut BTreeMap<String, BoundaryRule>,
) {
    for r in design.derived_restrictions() {
        if let Some(verify_d) = deliverable
            && let Some(key) = r.key
            && !design
                .part(&PartKey::Section(key))
                .is_some_and(|part| design.holds_part(verify_d, part))
        {
            continue;
        }
        let owner_dirs: BTreeSet<String> = if let Some(key) = r.key
            && let Some(part) = design.part(&PartKey::Section(key))
        {
            design
                .deliverables()
                .iter()
                .filter(|d| {
                    d.kind == fair_base::fixed!(fair_lang::KindName, "code")
                        && design.holds_part(d, part)
                })
                .filter_map(|d| match d.entry() {
                    RepoEntry::Dir(dir) => Some(dir.to_string().trim_end_matches('/').to_owned()),
                    RepoEntry::File(_) => None,
                })
                .collect()
        } else {
            code_deliverables_for_region(design, &r.node)
        };
        if owner_dirs.is_empty() {
            continue;
        }
        let mut allowed_dirs = owner_dirs.clone();
        for caller in &r.callers {
            allowed_dirs.extend(code_deliverables_for_region(design, caller));
        }
        let callers_list: Vec<&str> = r.callers.iter().map(String::as_str).collect();
        let reason = format!(
            "Restricted via `std.restrict` to {{{}}}",
            callers_list.join(", ")
        );
        if r.is_scope {
            let allowed_callers: Vec<String> =
                allowed_dirs.iter().map(|d| format!("{d}/")).collect();
            for owner_dir in &owner_dirs {
                let pkg_name = owner_dir.rsplit('/').next().unwrap_or(owner_dir);
                let id = format!("restrict_dep:{pkg_name}");
                by_id.insert(
                    id.clone(),
                    BoundaryRule {
                        id,
                        node: r.node.clone(),
                        target_symbol: format!("dep:{pkg_name}"),
                        allowed_callers: allowed_callers.clone(),
                        reason: reason.clone(),
                    },
                );
            }
        } else if let Some(key) = r.key {
            let allowed_callers: Vec<String> =
                allowed_dirs.iter().map(|d| format!("{d}/src/")).collect();
            let mut syms: BTreeSet<String> = carried_symbols(key).into_iter().collect();
            if syms.is_empty() {
                continue;
            }
            for sym in std::mem::take(&mut syms) {
                let id = format!("restrict_sym:{}:{}", r.node, boundary_slug(&sym));
                by_id.insert(
                    id.clone(),
                    BoundaryRule {
                        id,
                        node: r.node.clone(),
                        target_symbol: sym,
                        allowed_callers: allowed_callers.clone(),
                        reason: reason.clone(),
                    },
                );
            }
        }
    }
}

/// Formats `rules` as a deterministic `# fair-boundaries 1` TSV string.
#[must_use]
pub fn format_boundaries(rules: &[BoundaryRule]) -> String {
    use std::fmt::Write as _;
    let mut out = format!("# fair-boundaries {BOUNDARIES_VERSION}\n");
    for rule in rules {
        let callers = if rule.allowed_callers.is_empty() {
            ".".to_owned()
        } else {
            rule.allowed_callers.join(",")
        };
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{callers}\t{}",
            rule.id, rule.node, rule.target_symbol, rule.reason
        );
    }
    out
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
    Disk::make_dir(dir)?;
    let verify_deliv = design
        .deliverables()
        .iter()
        .find(|d| d.kind == fair_base::fixed!(fair_lang::KindName, "verify"));

    let obs = derived_obligations_for(design, verify_deliv);
    dir.join(OBLIGATIONS_FILE)
        .write_whole(&PlainText(format_obligations(&obs)))?;

    let vecs = derived_vectors_for(design, verify_deliv);
    dir.join(VECTORS_FILE)
        .write_whole(&PlainText(format_vectors(&vecs)))?;

    let negs = derived_negatives_for(design, verify_deliv);
    dir.join(NEGATIVE_FILE)
        .write_whole(&PlainText(format_negatives(&negs)))?;

    let bounds = derived_boundaries_for(design, verify_deliv, |key| {
        let Some(table) = ties else {
            return Vec::new();
        };
        table
            .of_node(key)
            .filter(|(tie, _)| tie.role() == TieRole::code(CodeRole::CARRIES))
            .filter_map(|(tie, _)| tie.item().map(ToString::to_string))
            .collect()
    });
    dir.join(BOUNDARIES_FILE)
        .write_whole(&PlainText(format_boundaries(&bounds)))?;

    Ok(EmittedSuiteCounts {
        obligations: obs.len(),
        vectors: vecs.len(),
        negatives: negs.len(),
        boundaries: bounds.len(),
    })
}

/// Parses a `# fair-boundaries 1` TSV file (`rule_id\tnode\ttarget_symbol\tallowed_callers\treason`).
///
/// # Errors
/// Returns [`SuiteFileFault`] when the version header is missing/wrong or any row has fewer than 5 columns.
pub fn parse_boundaries(text: &str) -> Result<Vec<BoundaryRule>, SuiteFileFault> {
    let rows = header_and_lines(text, "fair-boundaries", BOUNDARIES_VERSION)?;
    let mut out = Vec::with_capacity(rows.len());
    let mut seen = BTreeSet::new();
    for (line, trimmed) in rows {
        let cols: Vec<&str> = trimmed.split('\t').collect();
        if cols.len() != 5 {
            return Err(SuiteFileFault {
                line,
                message: format!(
                    "expected 5 tab-separated columns (rule_id, node, target_symbol, allowed_callers, reason), found {}",
                    cols.len()
                ),
            });
        }
        let id = cols[0].trim().to_owned();
        let node = cols[1].trim().to_owned();
        let target_symbol = cols[2].trim().to_owned();
        let allowed_callers: Vec<String> = cols[3]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != ".")
            .map(ToOwned::to_owned)
            .collect();
        let reason = cols[4].trim().to_owned();
        if id.is_empty() || target_symbol.is_empty() {
            return Err(SuiteFileFault {
                line,
                message: "boundary `rule_id` and `target_symbol` must not be empty".to_owned(),
            });
        }
        if !seen.insert(id.clone()) {
            return Err(SuiteFileFault {
                line,
                message: format!("duplicate boundary rule id `{id}`"),
            });
        }
        out.push(BoundaryRule {
            id,
            node,
            target_symbol,
            allowed_callers,
            reason,
        });
    }
    Ok(out)
}

/// Splits a target symbol path across common language separators (`::`, `.`, `/`).
fn split_symbol_segments(symbol: &str) -> Vec<&str> {
    symbol
        .split("::")
        .flat_map(|part| part.split('.'))
        .flat_map(|part| part.split('/'))
        .filter(|seg| !seg.is_empty())
        .collect()
}

/// Whether `referenced` (from `CodeItem::referenced_paths()`) matches `target_segments`.
///
/// Strips any leading empty/`::` segment from `referenced` and matches when `referenced`
/// equals `target_segments` or ends with `target_segments` (e.g. `fair_ties::TiedParts::new`
/// matches `TiedParts::new` and `std::fs::File` matches `std::fs::File`).
fn path_matches_target(referenced: &[String], target_segments: &[&str]) -> bool {
    if target_segments.is_empty() {
        return false;
    }
    let clean: Vec<&str> = referenced
        .iter()
        .map(String::as_str)
        .filter(|seg| !seg.is_empty() && *seg != "::")
        .collect();
    if clean.len() < target_segments.len() {
        return false;
    }
    let offset = clean.len() - target_segments.len();
    clean[offset..]
        .iter()
        .zip(target_segments.iter())
        .all(|(a, b)| a == b)
}

/// Whether `path` is permitted by a boundary rule's `allowed_callers` prefixes.
fn caller_allowed(path: &str, allowed_callers: &[String]) -> bool {
    allowed_callers.iter().any(|prefix| {
        if prefix.ends_with('/') {
            path.starts_with(prefix.as_str())
        } else {
            path == prefix.as_str()
                || path
                    .strip_prefix(prefix.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        }
    })
}

/// Whether `path` lies in a non-production directory (`tests/`, `benches/`, `examples/`, `.claude/`, the shared folder, `.git/`, a host-kept folder, `verify/`, or a build directory).
fn is_non_prod_path(path: &RepoPath, build_dirs: &BTreeSet<fair_base::DirName>) -> bool {
    KeptFolder::of(path).is_some()
        || path.as_str().split('/').any(|seg| {
            matches!(
                seg,
                "tests" | "benches" | "examples" | "verify" | ".claude" | ".fair" | ".git"
            ) || build_dirs.iter().any(|d| d == seg)
        })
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
    let mut pkg_dirs: Vec<RepoDir> = Vec::new();
    for path in all_paths {
        if !is_non_prod_path(path, build_dirs) && path.file_name() == "Cargo.toml" {
            pkg_dirs.push(path.dir());
        }
    }
    let surface = CodeLanguage::RUST.surface(reading, &pkg_dirs)?;
    for dir in &pkg_dirs {
        let Some(pkg) = surface.package(dir) else {
            continue;
        };
        let dir_str = dir.to_string();
        let dir_with_slash = if dir_str.is_empty() || dir_str.ends_with('/') {
            dir_str.clone()
        } else {
            format!("{dir_str}/")
        };
        for (rule, forbidden_dep) in dep_rules {
            if caller_allowed(&dir_with_slash, &rule.allowed_callers)
                || caller_allowed(&dir_str, &rule.allowed_callers)
            {
                continue;
            }
            let matches_dep = pkg.by_path.iter().any(|(name, _)| {
                name.written() == *forbidden_dep || name.to_string() == *forbidden_dep
            }) || pkg
                .elsewhere
                .iter()
                .any(|name| name.written() == *forbidden_dep || name.to_string() == *forbidden_dep);
            if matches_dep {
                verdicts.push(
                    boundary_verdict(format!(
                        "boundary `{}` (`{}`): package `{}` (`{dir_str}`) depends on forbidden `{forbidden_dep}` ({})",
                        rule.id, rule.node, pkg.name, rule.reason
                    ))
                    .with_subject(format!("boundary:{}:{}", rule.id, pkg.name)),
                );
            }
        }
    }
    Ok(())
}

/// # Errors
/// Returns [`Unreadable`] when listing or reading repository files fails.
pub fn check_boundaries(
    files: &dyn Files,
    reading: &CodeFiles,
    rules: &[BoundaryRule],
) -> Result<Vec<VerifyVerdict>, Unreadable> {
    if rules.is_empty() {
        return Ok(Vec::new());
    }
    let build_dirs = every_build_dir();
    let mut dep_rules: Vec<(&BoundaryRule, &str)> = Vec::new();
    let mut sym_rules: Vec<(&BoundaryRule, Vec<&str>)> = Vec::new();
    for rule in rules {
        if let Some(pkg) = rule.target_symbol.strip_prefix("dep:") {
            dep_rules.push((rule, pkg.trim()));
        } else {
            sym_rules.push((rule, split_symbol_segments(&rule.target_symbol)));
        }
    }

    let mut verdicts = Vec::new();
    let all_paths = files.paths(&RepoDir::TOP)?;

    if !dep_rules.is_empty() {
        check_dep_boundaries(&all_paths, &build_dirs, reading, &dep_rules, &mut verdicts)?;
    }

    if sym_rules.is_empty() {
        return Ok(verdicts);
    }

    for path in &all_paths {
        if CodeLanguage::of_source(path).is_none() {
            continue;
        }
        let path_str = path.as_str();
        if is_non_prod_path(path, &build_dirs) {
            continue;
        }
        // Only parse files that could actually violate at least one rule.
        let active: Vec<&(&BoundaryRule, Vec<&str>)> = sym_rules
            .iter()
            .filter(|(rule, _)| !caller_allowed(path_str, &rule.allowed_callers))
            .collect();
        if active.is_empty() {
            continue;
        }
        let Some(read_file) = reading.read(path)? else {
            continue;
        };
        let Some(items) = read_file.items() else {
            continue;
        };
        let mut reported: BTreeSet<&str> = BTreeSet::new();
        for item in items.every() {
            if item.test() {
                continue;
            }
            for ref_path in item.referenced_paths() {
                for (rule, target_segments) in &active {
                    if reported.contains(rule.id.as_str()) {
                        continue;
                    }
                    if path_matches_target(ref_path, target_segments) {
                        reported.insert(rule.id.as_str());
                        let caller = item
                            .symbol()
                            .map_or_else(|| "<item>".to_owned(), ToString::to_string);
                        verdicts.push(
                            boundary_verdict(format!(
                                "boundary `{}` (`{}`): `{path_str}` item `{caller}` references forbidden `{}` ({})",
                                rule.id, rule.node, rule.target_symbol, rule.reason
                            ))
                            .with_subject(format!("boundary:{}:{path_str}:{caller}", rule.id)),
                        );
                    }
                }
            }
        }
    }
    Ok(verdicts)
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
    let label = design
        .label(node)
        .map_or_else(|| node.to_string(), ToString::to_string);
    let Some(read_file) = reading.read(path)? else {
        return Ok(());
    };
    let Some(items) = read_file.items() else {
        return Ok(());
    };
    let Some(code_item) = items
        .every()
        .find(|it| it.symbol() == Some(item_key.symbol()))
    else {
        return Ok(());
    };
    match code_item.shape() {
        Some(ItemShape::Variants { .. }) => {
            if seen.insert((node, format!("enum:{export_path}"))) {
                verdicts.push(
                    surface_verdict(format!(
                        "opacity `{label}` (`{node}`): `pub opaque` `.fair` item is exported as an open enum `{pkg_name}::{export_path}` with public variants (`{path}`)"
                    ))
                    .with_subject(format!("opacity:{pkg_name}:{export_path}:enum")),
                );
            }
        }
        Some(ItemShape::Fields { fields, .. }) => {
            let allowed_pub = design.node_opaque_pub_fields(node);
            for (idx, field) in fields.iter().enumerate() {
                if !field.is_public {
                    continue;
                }
                let field_name = field
                    .name
                    .as_ref()
                    .map_or_else(|| idx.to_string(), ToString::to_string);
                if !allowed_pub.contains(&field_name)
                    && seen.insert((node, format!("field:{export_path}:{field_name}")))
                {
                    verdicts.push(
                        surface_verdict(format!(
                            "opacity `{label}` (`{node}`): `pub opaque` `.fair` item leaks public field `{field_name}` on `{pkg_name}::{export_path}` (`{path}`)"
                        ))
                        .with_subject(format!("opacity:{pkg_name}:{export_path}:{field_name}")),
                    );
                }
            }
        }
        _ => {}
    }
    Ok(())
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
    let mut nodes_by_item: BTreeMap<&'a ItemKey, Vec<(NodeKey, &'a RepoPath)>> = BTreeMap::new();
    let mut nodes_by_leaf: BTreeMap<String, Vec<NodeKey>> = BTreeMap::new();
    for (node, path, item_key) in carried_items {
        if dir.holds(path).is_none() {
            continue;
        }
        nodes_by_item
            .entry(item_key)
            .or_default()
            .push((*node, path));
        if let Some(name) = item_key.symbol().name() {
            nodes_by_leaf
                .entry(name.to_string())
                .or_default()
                .push(*node);
        }
        if let Some(label) = design.label(*node) {
            let leaf = label.to_string();
            let leaf = leaf.rsplit('.').next().unwrap_or(&leaf).to_owned();
            nodes_by_leaf.entry(leaf).or_default().push(*node);
        }
    }
    for deliv in design.deliverables().iter() {
        if deliv.kind != fair_base::fixed!(fair_lang::KindName, "code") {
            continue;
        }
        if !matches!(deliv.entry(), RepoEntry::Dir(d) if d == *dir) {
            continue;
        }
        for part in design.parts() {
            if !design.holds_part(deliv, part) {
                continue;
            }
            if let Some(node) = part.as_node()
                && let Some(path) = node.label.path()
            {
                let full = path.to_string();
                let leaf = full.rsplit('.').next().unwrap_or(&full).to_owned();
                let entry = nodes_by_leaf.entry(leaf).or_default();
                if !entry.contains(&node.key) {
                    entry.push(node.key);
                }
            }
        }
    }
    (nodes_by_item, nodes_by_leaf)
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
    if code_dirs.is_empty() || carried_items.is_empty() {
        return Ok(Vec::new());
    }
    let surface = CodeLanguage::RUST.surface(reading, code_dirs)?;
    let mut verdicts = Vec::new();
    let mut seen: BTreeSet<(NodeKey, String)> = BTreeSet::new();
    let mut seen_untied: BTreeSet<String> = BTreeSet::new();

    for dir in code_dirs {
        let Some(pkg) = surface.package(dir) else {
            continue;
        };

        // Group carrying `.fair` nodes per exact `ItemKey` and by leaf symbol/design name so
        // reorganized source files still get full visibility and opacity enforcement.
        let (nodes_by_item, nodes_by_leaf) = index_surface_nodes(design, dir, carried_items);
        if nodes_by_item.is_empty() && nodes_by_leaf.is_empty() {
            continue;
        }

        let pkg_name = pkg.name.to_string();
        for export in &pkg.exports {
            let Named::Item(item_key) = &export.named else {
                continue;
            };
            let export_path = export.path.to_string();
            let export_leaf = export_path.rsplit("::").next().unwrap_or(&export_path);
            let entries: Vec<(NodeKey, &RepoPath)> = if let Some(exact) =
                nodes_by_item.get(item_key)
            {
                exact.clone()
            } else if let Some(by_name) = nodes_by_leaf.get(export_leaf) {
                by_name
                    .iter()
                    .map(|node| (*node, item_key.path()))
                    .collect()
            } else {
                let key = format!("{pkg_name}::{export_path}");
                if seen_untied.insert(key.clone()) {
                    verdicts.push(
                        surface_verdict(format!(
                            "surface `{key}` (`{}`): exported public item has no `pub` `.fair` declaration",
                            item_key.path()
                        ))
                        .with_subject(format!("surface:{key}")),
                    );
                }
                continue;
            };

            if !entries.iter().any(|(node, _)| design.node_is_pub(*node)) {
                let (node, path) = entries[0];
                let label = design
                    .label(node)
                    .map_or_else(|| node.to_string(), ToString::to_string);
                if seen.insert((node, format!("priv:{export_path}"))) {
                    verdicts.push(
                        surface_verdict(format!(
                            "surface `{label}` (`{node}`): non-pub `.fair` item is exported publicly as `{pkg_name}::{export_path}` (`{path}`)"
                        ))
                        .with_subject(format!("surface:{pkg_name}:{export_path}")),
                    );
                }
                continue;
            }
            for (node, path) in entries {
                if design.node_is_opaque(node) {
                    check_opaque_export(
                        design,
                        reading,
                        &pkg_name,
                        &export_path,
                        node,
                        path,
                        item_key,
                        &mut seen,
                        &mut verdicts,
                    )?;
                }
            }
        }
    }

    Ok(verdicts)
}

/// Discovers all Cargo package folders under `files` (excluding build/test/example folders).
fn all_package_dirs(
    files: &dyn Files,
    build_dirs: &BTreeSet<fair_base::DirName>,
) -> Result<(Vec<RepoPath>, Vec<RepoDir>), Unreadable> {
    let all_paths = files.paths(&RepoDir::TOP)?;
    let mut pkg_dirs = Vec::new();
    for path in &all_paths {
        if !is_non_prod_path(path, build_dirs) && path.file_name() == "Cargo.toml" {
            pkg_dirs.push(path.dir());
        }
    }
    Ok((all_paths, pkg_dirs))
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
    if target_dirs.is_empty() {
        return Ok(Vec::new());
    }
    let build_dirs = every_build_dir();
    let (_, pkg_dirs) = all_package_dirs(files, &build_dirs)?;
    let surface = CodeLanguage::RUST.surface(reading, &pkg_dirs)?;
    let targets: BTreeSet<&RepoDir> = target_dirs.iter().collect();

    let mut workspaces: BTreeSet<RepoDir> = BTreeSet::new();
    for dir in &pkg_dirs {
        if targets.contains(dir) {
            continue;
        }
        let Some(pkg) = surface.package(dir) else {
            continue;
        };
        if pkg
            .by_path
            .iter()
            .any(|(_, dep_dir)| targets.contains(dep_dir))
        {
            workspaces.insert(pkg.workspace.clone().unwrap_or_else(|| pkg.dir.clone()));
        }
    }
    Ok(workspaces.into_iter().collect())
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
    if target_dirs.is_empty() {
        return Ok(Vec::new());
    }
    let build_dirs = every_build_dir();
    let (all_paths, pkg_dirs) = all_package_dirs(files, &build_dirs)?;
    let surface = CodeLanguage::RUST.surface(reading, &pkg_dirs)?;

    // Build root-export sets per target package folder.
    let mut target_exports: BTreeMap<RepoDir, (String, BTreeSet<String>)> = BTreeMap::new();
    for target_dir in target_dirs {
        let Some(pkg) = surface.package(target_dir) else {
            continue;
        };
        if pkg.proc_macro {
            continue;
        }
        let mut root_names: BTreeSet<String> = BTreeSet::new();
        for export in pkg.exports.iter().chain(&pkg.macros) {
            let full = export.path.to_string();
            if let Some(first) = full.split("::").next()
                && !first.is_empty()
            {
                root_names.insert(first.to_owned());
            }
        }
        target_exports.insert(target_dir.clone(), (pkg.name.to_string(), root_names));
    }
    if target_exports.is_empty() {
        return Ok(Vec::new());
    }

    let mut verdicts = Vec::new();
    let mut reported: BTreeSet<(String, String, String)> = BTreeSet::new();

    for dir in &pkg_dirs {
        if target_exports.contains_key(dir) {
            continue;
        }
        let Some(consumer) = surface.package(dir) else {
            continue;
        };
        let watched: Vec<(String, &str, &BTreeSet<String>)> = consumer
            .by_path
            .iter()
            .filter_map(|(dep_name, dep_dir)| {
                let (target_pkg_name, exports) = target_exports.get(dep_dir)?;
                Some((dep_name.to_string(), target_pkg_name.as_str(), exports))
            })
            .collect();
        if watched.is_empty() {
            continue;
        }

        // Check both the consumer's production modules and its `tests/` files.
        let mut consumer_files: BTreeSet<RepoPath> = consumer.modules.iter().cloned().collect();
        for path in &all_paths {
            if CodeLanguage::of_source(path).is_none() {
                continue;
            }
            if let Some(rel) = consumer.dir.holds(path)
                && rel.as_str().starts_with("tests/")
            {
                consumer_files.insert(path.clone());
            }
        }

        let consumer_name = consumer.name.to_string();
        for path in consumer_files {
            check_consumer_file_refs(
                reading,
                &path,
                &consumer_name,
                &watched,
                &mut reported,
                &mut verdicts,
            )?;
        }
    }

    Ok(verdicts)
}

fn check_consumer_file_refs(
    reading: &CodeFiles,
    path: &RepoPath,
    consumer_name: &str,
    watched: &[(String, &str, &BTreeSet<String>)],
    reported: &mut BTreeSet<(String, String, String)>,
    verdicts: &mut Vec<VerifyVerdict>,
) -> Result<(), Unreadable> {
    let Some(read_file) = reading.read(path)? else {
        return Ok(());
    };
    let Some(items) = read_file.items() else {
        return Ok(());
    };
    for item in items.every() {
        for ref_path in item.referenced_paths() {
            let clean: Vec<&str> = ref_path
                .iter()
                .map(String::as_str)
                .filter(|seg| !seg.is_empty() && *seg != "::")
                .collect();
            if clean.len() < 2 {
                continue;
            }
            let crate_ident = clean[0];
            let root_sym = clean[1];
            if root_sym == "self" || root_sym == "*" {
                continue;
            }
            for (dep_ident, target_pkg_name, exports) in watched {
                if crate_ident != dep_ident.as_str() {
                    continue;
                }
                if !exports.contains(root_sym)
                    && reported.insert((
                        consumer_name.to_owned(),
                        (*target_pkg_name).to_owned(),
                        root_sym.to_owned(),
                    ))
                {
                    verdicts.push(
                        surface_mismatch_verdict(format!(
                            "surface mismatch: consumer `{consumer_name}` (`{path}`) references `{dep_ident}::{root_sym}`, which `{target_pkg_name}` does not export"
                        ))
                        .with_subject(format!(
                            "consumer:{consumer_name}:{target_pkg_name}:{root_sym}"
                        )),
                    );
                }
            }
        }
    }
    Ok(())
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
    if code_dirs.is_empty() {
        return Ok(Vec::new());
    }
    let surface = CodeLanguage::RUST.surface(reading, code_dirs)?;
    let mut verdicts = Vec::new();
    for dir in code_dirs {
        let Some(pkg) = surface.package(dir) else {
            continue;
        };
        for path in &pkg.modules {
            let Some(read_file) = reading.read(path)? else {
                continue;
            };
            let Some(items) = read_file.items() else {
                continue;
            };
            for site in items.hygiene() {
                verdicts.push(
                    hygiene_verdict(format!(
                        "hygiene `{path}:{}`: forbidden production `{}` ({})",
                        site.line,
                        site.kind.label(),
                        site.detail
                    ))
                    .with_subject(format!(
                        "hygiene:{path}:{}:{}",
                        site.line,
                        site.kind.label()
                    )),
                );
            }
        }
    }
    Ok(verdicts)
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
    if trimmed == "# fair-trace" || trimmed.starts_with("# fair-trace ") {
        Some(OutputKind::Trace)
    } else if trimmed == "# fair-vector-results" || trimmed.starts_with("# fair-vector-results ") {
        Some(OutputKind::VectorResults)
    } else if trimmed == "# fair-negative-results"
        || trimmed.starts_with("# fair-negative-results ")
    {
        Some(OutputKind::NegativeResults)
    } else if trimmed == "# fair-obligation-results"
        || trimmed.starts_with("# fair-obligation-results ")
    {
        Some(OutputKind::ObligationResults)
    } else {
        None
    }
}

/// Classifies an adapter output file from its first non-empty line.
#[must_use]
pub fn classify_output(text: &str) -> Option<OutputKind> {
    let first = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    classify_header_line(first)
}

/// An adapter output file that holds one line of each section, as the host reads them.
pub(crate) fn sample_output() -> String {
    fn section(bytes: &mut Vec<u8>, header: &str, version: u32, line: &impl Serialize) {
        bytes.extend(format!("# {header} {version}\n").bytes());
        let _ = Json(line).write_line(bytes);
    }
    let step = TraceEvent::step("door.life", Some("a"), "shut", "open", "ajar")
        .with_field("locked", TraceFieldValue::Bool(false))
        .with_input("key", TraceFieldValue::Bool(true))
        .with_actions(["ring"]);
    let vector = VectorResult {
        id: "max#1f".to_owned(),
        actual: "3".to_owned(),
        ok: None,
    };
    let negative = NegativeResult {
        id: "raw#2e".to_owned(),
        outcome: NegativeOutcome::Rejected,
        detail: None,
    };
    let obligation = ObligationResult {
        id: "cap#3d".to_owned(),
        passed: true,
        detail: None,
    };
    let mut bytes = Vec::new();
    section(&mut bytes, "fair-trace", TRACE_VERSION, &step);
    let version = VECTOR_RESULTS_VERSION;
    section(&mut bytes, "fair-vector-results", version, &vector);
    let version = NEGATIVE_RESULTS_VERSION;
    section(&mut bytes, "fair-negative-results", version, &negative);
    let version = OBLIGATION_RESULTS_VERSION;
    section(&mut bytes, "fair-obligation-results", version, &obligation);
    PlainText::read_bytes(&bytes).map_or_else(|_| String::new(), |p| p.0)
}

/// Splits a multi-section adapter output file into `(OutputKind, section_text)` pairs.
///
/// Each section begins at a recognized `# fair-*-1` header line and extends until the next
/// recognized header line (or end of file). A single-section file yields a 1-element `Vec`;
/// an output with no recognized header yields an empty `Vec`.
#[must_use]
pub fn split_output_sections(text: &str) -> Vec<(OutputKind, String)> {
    let mut sections: Vec<(OutputKind, String)> = Vec::new();
    let mut current: Option<(OutputKind, String)> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(kind) = classify_header_line(trimmed) {
            if let Some(prev) = current.take() {
                sections.push(prev);
            }
            let mut buf = String::with_capacity(trimmed.len() + 1);
            buf.push_str(line);
            buf.push('\n');
            current = Some((kind, buf));
        } else if let Some((_, ref mut buf)) = current {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    if let Some(last) = current {
        sections.push(last);
    }
    sections
}

/// Helper to build a [`VerifyVerdict`] from a [`VectorFailure`].
#[must_use]
pub fn vector_failure_verdict(failure: &VectorFailure) -> VerifyVerdict {
    VerifyVerdict::from_parts(VerifyFinding::VectorMismatch, failure.message.clone())
        .with_subject(format!("vector:eval:{}", failure.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_verifies_vector_results() {
        let specs_text = "# fair-vectors 1\n\
{\"id\":\"v1\",\"node\":\"math.add\",\"folder\":\"math\",\"expr\":\"1 + 2\",\"expected\":\"3\"}\n\
{\"id\":\"v2\",\"node\":\"math.mul\",\"folder\":\"math\",\"expr\":\"2 * 3\",\"expected\":\"6\"}\n";
        let specs = parse_vectors(specs_text).unwrap();
        assert_eq!(specs.len(), 2);
        let suite = reconcile_suite(&specs, None);

        let ok_out = "# fair-vector-results 1\n\
{\"id\":\"v1\",\"actual\":\"3\"}\n\
{\"id\":\"v2\",\"actual\":\"6\"}\n";
        assert_eq!(
            verify_vector_results("adapter.sh", &suite, ok_out).unwrap(),
            Vec::new()
        );

        let bad_out = "# fair-vector-results 1\n\
{\"id\":\"v1\",\"actual\":\"4\"}\n";
        let verdicts = verify_vector_results("adapter.sh", &suite, bad_out).unwrap();
        assert_eq!(verdicts.len(), 2);
        assert_eq!(verdicts[0].finding, VerifyFinding::VectorMismatch);
        assert_eq!(verdicts[1].finding, VerifyFinding::CoverageMissing);

        let unknown_out = "# fair-vector-results 1\n\
{\"id\":\"v1\",\"actual\":\"3\"}\n\
{\"id\":\"v2\",\"actual\":\"6\"}\n\
{\"id\":\"removed#1\",\"actual\":\"0\"}\n";
        let unknown = verify_vector_results("adapter.sh", &suite, unknown_out).unwrap();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].finding, VerifyFinding::CoverageMissing);
    }

    #[test]
    fn parses_and_verifies_negative_results() {
        let specs_text = "# fair-negative 1\n\
{\"id\":\"neg1\",\"node\":\"base.fixed\",\"kind\":\"compile_fail\",\"expect\":\"reject\"}\n";
        let specs = parse_negative(specs_text).unwrap();
        assert_eq!(specs.len(), 1);
        let suite = reconcile_suite(&specs, None);

        let rejected = "# fair-negative-results 1\n\
{\"id\":\"neg1\",\"outcome\":\"rejected\"}\n";
        assert_eq!(
            verify_negative_results("neg.sh", &suite, rejected).unwrap(),
            Vec::new()
        );

        let accepted = "# fair-negative-results 1\n\
{\"id\":\"neg1\",\"outcome\":\"accepted\",\"detail\":\"unexpectedly compiled\"}\n";
        let verdicts = verify_negative_results("neg.sh", &suite, accepted).unwrap();
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].finding, VerifyFinding::NegativeAccepted);

        let unknown_neg = "# fair-negative-results 1\n\
{\"id\":\"neg1\",\"outcome\":\"rejected\"}\n\
{\"id\":\"removed_neg\",\"outcome\":\"rejected\"}\n";
        let unknown = verify_negative_results("neg.sh", &suite, unknown_neg).unwrap();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].finding, VerifyFinding::CoverageMissing);
    }

    #[test]
    fn parses_boundaries_and_matches_segments() {
        let text = "# fair-boundaries 1\n\
tied_parts_new\tlanguage.ties.tied_parts\tTiedParts::new\tcrates/repository/fair-project/src/ties.rs,crates/code/fair-ties/src/\tOnly ProjectAt constructs TiedParts\n";
        let rules = parse_boundaries(text).unwrap();
        assert_eq!(rules.len(), 1);
        assert!(caller_allowed(
            "crates/repository/fair-project/src/ties.rs",
            &rules[0].allowed_callers
        ));
        assert!(caller_allowed(
            "crates/code/fair-ties/src/declared.rs",
            &rules[0].allowed_callers
        ));
        assert!(!caller_allowed(
            "crates/host/fairbanks/src/lib.rs",
            &rules[0].allowed_callers
        ));

        let segs = split_symbol_segments(&rules[0].target_symbol);
        assert!(path_matches_target(
            &["fair_ties".into(), "TiedParts".into(), "new".into()],
            &segs
        ));
        assert!(path_matches_target(
            &["TiedParts".into(), "new".into()],
            &segs
        ));
        assert!(!path_matches_target(&["Other".into(), "new".into()], &segs));
    }

    #[test]
    fn classify_output_distinguishes_all_four_formats() {
        assert_eq!(
            classify_output("# fair-trace 1\n{}"),
            Some(OutputKind::Trace)
        );
        assert_eq!(
            classify_output("\n  # fair-vector-results 1\n{}"),
            Some(OutputKind::VectorResults)
        );
        assert_eq!(
            classify_output("# fair-negative-results 1\n{}"),
            Some(OutputKind::NegativeResults)
        );
        assert_eq!(
            classify_output("# fair-obligation-results 1\n{}"),
            Some(OutputKind::ObligationResults)
        );
        assert_eq!(classify_output("# unknown 1\n"), None);
    }

    #[test]
    fn parses_and_verifies_obligation_results() {
        let specs = parse_obligations(
            "# fair-obligations 1\n\
{\"id\":\"std.clock.responsive:svc.server\",\"node\":\"svc.server\",\"kind\":\"clock_contract\",\"source\":\"std.clock.responsive\",\"spec\":\"via clock.responsive\"}\n\
{\"id\":\"std.load.retries:svc.flow\",\"node\":\"svc.flow\",\"kind\":\"load_contract\",\"source\":\"std.load.retries\",\"spec\":\"via load.retries { most = 5 }\"}\n",
        )
        .unwrap();
        assert_eq!(specs.len(), 2);
        let suite = reconcile_suite(&specs, None);

        let ok_out = "# fair-obligation-results 1\n\
{\"id\":\"std.clock.responsive:svc.server\",\"passed\":true}\n\
{\"id\":\"std.load.retries:svc.flow\",\"passed\":true}\n";
        assert_eq!(
            verify_obligation_results("adapter", &suite, ok_out).unwrap(),
            Vec::new()
        );

        let bad_out = "# fair-obligation-results 1\n\
{\"id\":\"std.clock.responsive:svc.server\",\"passed\":false,\"detail\":\"blocked\"}\n";
        let verdicts = verify_obligation_results("adapter", &suite, bad_out).unwrap();
        assert_eq!(verdicts.len(), 2);
        assert_eq!(verdicts[0].finding, VerifyFinding::ObligationFailed);
        assert!(verdicts[0].to_string().contains("blocked"));
        assert_eq!(verdicts[1].finding, VerifyFinding::CoverageMissing);
        assert!(verdicts[1].to_string().contains("missing observed result"));

        let unknown_ob = "# fair-obligation-results 1\n\
{\"id\":\"std.clock.responsive:svc.server\",\"passed\":true}\n\
{\"id\":\"std.load.retries:svc.flow\",\"passed\":true}\n\
{\"id\":\"removed_ob\",\"passed\":true}\n";
        let unknown = verify_obligation_results("adapter", &suite, unknown_ob).unwrap();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].finding, VerifyFinding::CoverageMissing);
    }

    #[test]
    fn an_answer_nobody_owes_is_judged_and_its_absence_is_no_gap() {
        let specs = parse_obligations(
            "# fair-obligations 1\n\
{\"id\":\"moves:svc.life\",\"node\":\"svc.life\",\"kind\":\"machine_transition\",\"source\":\"svc.life\",\"spec\":\"queued on begins\"}\n",
        )
        .unwrap();
        let suite = reconcile_suite(&specs, None)
            .owing_none_of(|spec| spec.kind == fair_lang::ObligationKind::MachineTransition);
        let found = |rows: &str| {
            let text = format!("# fair-obligation-results 1\n{rows}");
            let verdicts = verify_obligation_results("adapter", &suite, &text).unwrap();
            verdicts.iter().map(|one| one.finding).collect::<Vec<_>>()
        };
        assert_eq!(found(""), []);
        assert_eq!(found("{\"id\":\"moves:svc.life\",\"passed\":true}\n"), []);
        assert_eq!(
            found("{\"id\":\"moves:svc.life\",\"passed\":false}\n"),
            [VerifyFinding::ObligationFailed]
        );
    }

    #[test]
    fn check_vectors_evaluates_against_fair_design_and_rejects_trivial_stubs() {
        use fair_base::{DesignFile, DesignPath};
        use fair_form::Format as _;
        use fair_lang::{Declarations, Design, DesignFiles, DesignText, Kinds, Std};

        let std = Std::load(
            &Declarations::new(Kinds::new(Vec::new()).unwrap(), Vec::new())
                .unwrap_or_else(|e| panic!("{e:?}")),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let path: DesignPath = "math/ops.fair".parse().unwrap();
        let text = DesignText::read_bytes(
            b"# fair\nfn add1(n: int) \xe2\x86\x92 int = n + 1\npub fn stub \xe2\x86\x92 bool = true\n",
        )
        .unwrap();
        let unkeyed = Design::load(
            &std,
            [(DesignFile::fair(path.clone()), text.clone())]
                .into_iter()
                .collect(),
        );
        let ids = unkeyed
            .minted(None)
            .expect("mint ids")
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("minted ids");
        let files: DesignFiles = [(DesignFile::fair(path), text), (DesignFile::IDS, ids)]
            .into_iter()
            .collect();
        let design = Design::load(&std, files);

        let specs = parse_vectors(
            "# fair-vectors 1\n\
             {\"id\":\"ok\",\"node\":\"math.add1\",\"folder\":\"math\",\"expr\":\"add1(41)\",\"expected\":\"42\"}\n\
             {\"id\":\"bad\",\"node\":\"math.add1\",\"folder\":\"math\",\"expr\":\"add1(41)\",\"expected\":\"99\"}\n\
             {\"id\":\"stub_vec\",\"node\":\"math.stub\",\"folder\":\"math\",\"expr\":\"stub\",\"expected\":\"true\"}\n",
        )
        .unwrap();
        let failures = check_vectors_against_design(&design, &specs);
        assert_eq!(failures.len(), 2, "{failures:?}");
        assert_eq!(failures[0].id, "bad");
        assert!(failures[0].message.contains("42"));
        assert_eq!(failures[1].id, "stub_vec");
        assert!(failures[1].message.contains("trivial constant-bool stub"));
    }

    #[test]
    fn derives_and_round_trips_obligations_from_fair_and_std_attrs() {
        use fair_base::{DesignFile, DesignPath};
        use fair_form::Format as _;
        use fair_lang::{
            Declarations, Design, DesignFiles, DesignText, Kinds, ObligationKind, Std,
        };

        let std = Std::load(
            &Declarations::new(Kinds::new(Vec::new()).unwrap(), Vec::new())
                .unwrap_or_else(|e| panic!("{e:?}")),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let path: DesignPath = "svc/ops.fair".parse().unwrap();
        let src = "# fair\n\
            use std.clock\n\
            use std.load\n\
            pub opaque record Token { pub id: text, secret: text }\n\
            pub component client\n\
            pub component server\n\
              via clock.responsive\n\
            enum ev = ping\n\
            flow client \u{2192} server { ev.ping }\n\
              via load.retries { most = 5 }\n";
        let text = DesignText::read_bytes(src.as_bytes()).unwrap();
        let unkeyed = Design::load(
            &std,
            [(DesignFile::fair(path.clone()), text.clone())]
                .into_iter()
                .collect(),
        );
        let ids = unkeyed
            .minted(None)
            .expect("mint ids")
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("minted ids");
        let files: DesignFiles = [(DesignFile::fair(path), text), (DesignFile::IDS, ids)]
            .into_iter()
            .collect();
        let design = Design::load(&std, files);

        let obs = derived_obligations_for(&design, None);
        assert!(
            obs.iter()
                .any(|o| o.kind == ObligationKind::OpaqueType && o.node == "svc.Token"),
            "expected opaque obligation: {obs:?}"
        );
        assert!(
            obs.iter()
                .any(|o| o.kind == ObligationKind::ClockContract
                    && o.source == "std.clock.responsive"),
            "expected clock.responsive obligation: {obs:?}"
        );
        assert!(
            obs.iter()
                .any(|o| o.kind == ObligationKind::LoadContract && o.source == "std.load.retries"),
            "expected load.retries obligation: {obs:?}"
        );

        let formatted = format_obligations(&obs);
        let reparsed = parse_obligations(&formatted).unwrap();
        assert_eq!(reparsed.len(), obs.len());
    }

    #[test]
    fn derives_contract_statements_and_no_row_for_ops_that_state_nothing() {
        use fair_base::{DesignFile, DesignPath};
        use fair_form::Format as _;
        use fair_lang::{
            Declarations, Design, DesignFiles, DesignText, Kinds, ObligationKind, Std,
        };

        let std = Std::load(
            &Declarations::new(Kinds::new(Vec::new()).unwrap(), Vec::new())
                .unwrap_or_else(|e| panic!("{e:?}")),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let path: DesignPath = "svc/api.fair".parse().unwrap();
        let src = concat!(
            "# fair\n",
            "use std.observed\n",
            "use std.world\n",
            "component host\n",
            "pub interface Service\n",
            "  op start(id: text) \u{2192} bool\n",
            "  op stop(id: text)\n",
            "interface Internal\n",
            "  op hidden() \u{2192} bool\n",
            "pub interface BelowApi\n",
            "  op probe() \u{2192} bool\n",
            "    via world.below\n",
            "var active: bool\n",
            "effect activate writes active\n",
            "  rule r_sets_active must then active'\n",
            "rule r_advisory should then active \u{2228} \u{00ac} active\n",
            "rule r_assumed must by assumption then active\n",
            "rule r_fact must then active\n",
            "  via observed.fact { of = host, source = \"os\" }\n",
        );
        let text = DesignText::read_bytes(src.as_bytes()).unwrap();
        let unkeyed = Design::load(
            &std,
            [(DesignFile::fair(path.clone()), text.clone())]
                .into_iter()
                .collect(),
        );
        let ids = unkeyed
            .minted(None)
            .expect("mint ids")
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("minted ids");
        let files: DesignFiles = [(DesignFile::fair(path), text), (DesignFile::IDS, ids)]
            .into_iter()
            .collect();
        let design = Design::load(&std, files);

        let obs = derived_obligations_for(&design, None);
        let stated: Vec<(&str, ObligationKind)> = obs
            .iter()
            .filter(|o| {
                matches!(
                    o.kind,
                    ObligationKind::Branch | ObligationKind::Contract | ObligationKind::Law
                )
            })
            .map(|o| (o.id.as_str(), o.kind))
            .collect();
        assert_eq!(
            stated,
            vec![("rule:svc.activate.r_sets_active", ObligationKind::Contract)],
            "an op that states nothing has no row, and a nested must rule is its op's contract"
        );

        let formatted = format_obligations(&obs);
        let reparsed = parse_obligations(&formatted).unwrap();
        assert_eq!(format_obligations(&reparsed), formatted);
        for ob in &obs {
            assert_eq!(
                crate::target::resolve_node_ref(&design, &ob.node),
                ob.key,
                "resolve_node_ref must recover NodeKey for `{}`",
                ob.node
            );
        }
    }

    #[test]
    fn verification_keeps_probes_and_accepted_tests_independent_of_oracle_and_adapters() {
        use fair_layer::Target as _;
        use fair_layer::engine::InUse;
        use fair_ties::TieRole;

        let in_use = InUse::new(crate::Verify.kinds(), Vec::new(), &[], &[])
            .unwrap_or_else(|e| panic!("Verify target contract failed: {e}"));
        let layers: Vec<_> = in_use.layers().collect();
        assert_eq!(layers.len(), 5);
        assert_eq!(layers[0].facts().name.to_string(), "oracle");
        assert!(layers[0].facts().rows.judges.contains(&TieRole::VERIFIES));
        assert_eq!(layers[0].facts().upstream.len(), 0);
        assert_eq!(layers[1].facts().name.to_string(), "adapters");
        assert_eq!(layers[1].facts().upstream.len(), 1);
        assert_eq!(layers[1].facts().upstream[0].to_string(), "oracle");
        assert!(layers[1].facts().runs_checks);
        assert_eq!(layers[2].facts().name.to_string(), "probes");
        assert_eq!(layers[2].facts().upstream.len(), 0);
        assert_eq!(layers[3].facts().name.to_string(), "accepted_tests");
        assert_eq!(layers[3].facts().upstream.len(), 0);
        // The wiring of inline files follows the accepted tests that write them.
        assert_eq!(layers[4].facts().name.to_string(), "accepted_wiring");
        assert_eq!(layers[4].facts().upstream.len(), 0);
    }

    #[test]
    fn scoped_verify_excludes_out_of_scope_variant_obligations() {
        use fair_base::{DesignFile, DesignPath};
        use fair_form::Format as _;
        use fair_lang::{Declarations, Design, DesignFiles, DesignText, Std};
        use fair_layer::Target as _;
        use fair_layer::engine::InUse;

        let in_use = InUse::new(crate::Verify.kinds(), Vec::new(), &[], &[])
            .unwrap_or_else(|e| panic!("{e}"));
        let decls = Declarations::new(in_use.language().clone(), Vec::new())
            .unwrap_or_else(|e| panic!("{e:?}"));
        let std = Std::load(&decls).unwrap_or_else(|e| panic!("{e}"));

        let proj_path: DesignPath = "project.fair".parse().unwrap();
        let proj_src = concat!(
            "# fair 1.0\n",
            "deliver.verify spec { path = \"../verify\", covers = { a } }\n",
        );
        let a_path: DesignPath = "a/a.fair".parse().unwrap();
        let a_src = concat!(
            "# fair\n",
            "use std.clock\n",
            "const a_wait: duration = 1s\n",
            "pub enum EvA =\n",
            "  | waited via clock.timer { after = a_wait }\n",
        );
        let b_path: DesignPath = "b/b.fair".parse().unwrap();
        let b_src = concat!(
            "# fair\n",
            "use std.clock\n",
            "const b_wait: duration = 2s\n",
            "pub enum EvB =\n",
            "  | timed_out via clock.timer { after = b_wait }\n",
        );
        let load = |s: &str| DesignText::read_bytes(s.as_bytes()).unwrap();
        let unkeyed = Design::load(
            &std,
            [
                (DesignFile::fair(proj_path.clone()), load(proj_src)),
                (DesignFile::fair(a_path.clone()), load(a_src)),
                (DesignFile::fair(b_path.clone()), load(b_src)),
            ]
            .into_iter()
            .collect(),
        );
        let ids = unkeyed
            .minted(None)
            .expect("mint ids")
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("minted ids");
        let files: DesignFiles = [
            (DesignFile::fair(proj_path), load(proj_src)),
            (DesignFile::fair(a_path), load(a_src)),
            (DesignFile::fair(b_path), load(b_src)),
            (DesignFile::IDS, ids),
        ]
        .into_iter()
        .collect();
        let design = Design::load(&std, files);
        let deliv = design
            .deliverables()
            .iter()
            .next()
            .expect("verify deliverable");

        let obs = derived_obligations_for(&design, Some(deliv));
        assert!(
            obs.iter().any(|o| o.node.contains("EvA")),
            "expected in-scope variant std.clock.timer obligation for EvA: {obs:?}"
        );
        assert!(
            !obs.iter().any(|o| o.node.contains("EvB")),
            "out-of-scope variant std.clock.timer obligation for EvB must not leak: {obs:?}"
        );
    }

    #[test]
    fn reconcile_suite_updates_expected_retires_stale_and_preserves_ephemeral() {
        let stored_vecs = parse_vectors(
            "# fair-vectors 1\n\
             {\"id\":\"a#1\",\"node\":\"a.f\",\"folder\":\"a\",\"expr\":\"f(0)\",\"expected\":\"10\"}\n\
             {\"id\":\"a#2\",\"node\":\"a.f\",\"folder\":\"a\",\"expr\":\"f(5)\",\"expected\":\"15\"}\n\
             {\"id\":\"old#1\",\"node\":\"a.old\",\"folder\":\"a\",\"expr\":\"old(1)\",\"expected\":\"1\"}\n",
        )
        .unwrap();
        let derived_vecs = parse_vectors(
            "# fair-vectors 1\n\
             {\"id\":\"a#1\",\"node\":\"a.f\",\"folder\":\"a\",\"expr\":\"f(0)\",\"expected\":\"20\"}\n\
             {\"id\":\"a#2\",\"node\":\"a.f\",\"folder\":\"a\",\"expr\":\"f(9)\",\"expected\":\"29\"}\n\
             {\"id\":\"a#3\",\"node\":\"a.f\",\"folder\":\"a\",\"expr\":\"f(99)\",\"expected\":\"119\"}\n",
        )
        .unwrap();
        let vec_suite = reconcile_suite(&stored_vecs, Some(&derived_vecs));
        assert_eq!(vec_suite.active().len(), 1);
        assert_eq!(vec_suite.active()[0].expected, "20");
        assert_eq!(
            vec_suite.retired(),
            &BTreeSet::from(["a#2".to_owned(), "old#1".to_owned()])
        );

        // Emitting retired ids (with any value) or omitting them produces no findings.
        let with_retired = "# fair-vector-results 1\n\
            {\"id\":\"a#1\",\"actual\":\"20\"}\n\
            {\"id\":\"a#2\",\"actual\":\"999\",\"ok\":false}\n\
            {\"id\":\"old#1\",\"actual\":\"0\"}\n";
        assert_eq!(
            verify_vector_results("a", &vec_suite, with_retired).unwrap(),
            Vec::new()
        );
        let without_retired = "# fair-vector-results 1\n{\"id\":\"a#1\",\"actual\":\"20\"}\n";
        assert_eq!(
            verify_vector_results("a", &vec_suite, without_retired).unwrap(),
            Vec::new()
        );

        // Old stored expected fails against derived expected; unknown non-retired id still fails.
        let stale_actual = "# fair-vector-results 1\n{\"id\":\"a#1\",\"actual\":\"10\"}\n";
        let mismatch = verify_vector_results("a", &vec_suite, stale_actual).unwrap();
        assert_eq!(mismatch.len(), 1);
        assert_eq!(mismatch[0].finding, VerifyFinding::VectorMismatch);
        assert!(mismatch[0].to_string().contains("expected `20`"));

        let unknown_out = "# fair-vector-results 1\n\
            {\"id\":\"a#1\",\"actual\":\"20\"}\n\
            {\"id\":\"bogus\",\"actual\":\"0\"}\n";
        let unknown = verify_vector_results("a", &vec_suite, unknown_out).unwrap();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].finding, VerifyFinding::CoverageMissing);

        // Ephemeral (`derived = None`) judges stored specs as written.
        let ephemeral = reconcile_suite(&stored_vecs, None);
        assert_eq!(ephemeral.active(), stored_vecs.as_slice());
        assert!(ephemeral.retired().is_empty());

        // Negatives: matched (id, snippet) uses derived expect; changed snippet is retired.
        let stored_negs = parse_negative(
            "# fair-negative 1\n\
             {\"id\":\"n1\",\"node\":\"a.T\",\"kind\":\"compile_fail\",\"expect\":\"reject\",\"snippet\":\"via must_use on `a.T`\"}\n\
             {\"id\":\"n2\",\"node\":\"a.S\",\"kind\":\"compile_fail\",\"expect\":\"reject\",\"snippet\":\"pub opaque record; pub_fields=[a]\"}\n",
        )
        .unwrap();
        let derived_negs = parse_negative(
            "# fair-negative 1\n\
             {\"id\":\"n1\",\"node\":\"a.T\",\"kind\":\"compile_fail\",\"expect\":\"accept\",\"snippet\":\"via must_use on `a.T`\"}\n\
             {\"id\":\"n2\",\"node\":\"a.S\",\"kind\":\"compile_fail\",\"expect\":\"reject\",\"snippet\":\"pub opaque record; pub_fields=[a, b]\"}\n",
        )
        .unwrap();
        let neg_suite = reconcile_suite(&stored_negs, Some(&derived_negs));
        let neg_ok = "# fair-negative-results 1\n\
            {\"id\":\"n1\",\"outcome\":\"accepted\"}\n\
            {\"id\":\"n2\",\"outcome\":\"accepted\"}\n";
        assert_eq!(
            verify_negative_results("a", &neg_suite, neg_ok).unwrap(),
            Vec::new()
        );
        let neg_bad = "# fair-negative-results 1\n{\"id\":\"n1\",\"outcome\":\"rejected\"}\n";
        let neg_verdicts = verify_negative_results("a", &neg_suite, neg_bad).unwrap();
        assert_eq!(neg_verdicts.len(), 1);
        assert_eq!(neg_verdicts[0].finding, VerifyFinding::NegativeAccepted);

        // Obligations: matched (id, spec) stays active; changed spec is retired.
        let stored_obs = parse_obligations(
            "# fair-obligations 1\n\
             {\"id\":\"o1\",\"node\":\"a.f\",\"kind\":\"load_contract\",\"source\":\"std.load.retries\",\"spec\":\"via load.retries { most = 5 }\"}\n\
             {\"id\":\"o2\",\"node\":\"a.r\",\"kind\":\"rule_contract\",\"source\":\"must rule\",\"spec\":\"rule r must then x > 0\"}\n",
        )
        .unwrap();
        let derived_obs = parse_obligations(
            "# fair-obligations 1\n\
             {\"id\":\"o1\",\"node\":\"a.f\",\"kind\":\"load_contract\",\"source\":\"std.load.retries\",\"spec\":\"via load.retries { most = 5 }\"}\n\
             {\"id\":\"o2\",\"node\":\"a.r\",\"kind\":\"law\",\"source\":\"rule\",\"spec\":\"rule r must then x > 5\",\"condition\":[]}\n",
        )
        .unwrap();
        let ob_suite = reconcile_suite(&stored_obs, Some(&derived_obs));
        let ob_ok = "# fair-obligation-results 1\n\
            {\"id\":\"o1\",\"passed\":true}\n\
            {\"id\":\"o2\",\"passed\":false}\n";
        assert_eq!(
            verify_obligation_results("a", &ob_suite, ob_ok).unwrap(),
            Vec::new()
        );
        let ob_bad = "# fair-obligation-results 1\n{\"id\":\"o1\",\"passed\":false}\n";
        let ob_verdicts = verify_obligation_results("a", &ob_suite, ob_bad).unwrap();
        assert_eq!(ob_verdicts.len(), 1);
        assert_eq!(ob_verdicts[0].finding, VerifyFinding::ObligationFailed);
    }
}
