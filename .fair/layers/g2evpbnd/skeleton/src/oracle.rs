//! Layer 1 (`oracle`) of the unified bidirectional verification leg (`deliver.verify`):
//!
//! - Downward (`Direction::Carry`): 100% deterministic `Steps::transform` (zero LLM)
//!   lowering `.tla`/`.cfg` specs, writing `verifies` ties, and validating `vectors.jsonl`
//!   against `Design::eval_expr_in`.
//! - Upward (`Direction::Back`): LLM carries human edits to verification artifacts
//!   (`vectors.jsonl`, `negative.jsonl`, `boundaries.tsv`, or traces) back to `.fair`
//!   via `verifies` ties, gated by deterministic `Layer::accept` (`BuiltinChecker` +
//!   `fair-interp` re-evaluation).
//! - Whole-design `check`: runs `BuiltinChecker`, `.tla`/`.cfg` staleness, `vectors.jsonl`
//!   oracle evaluation, `boundaries.tsv` static `fair-code` checks, and `verifies` tie
//!   completeness (`VerifyDangling` / `VerifyUncovered`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use fair_base::{
    Cell, CitedText, FilesAs as _, InDeliverable, NodeKey, PartKey, RepoDir, RepoEntry, RepoPath,
    RowKey, StatedFinding, StatedSubject, Tier, Word,
};
use fair_code::ItemKey;
use fair_lang::{
    Covering, DeliverableOf, Design, DesignFiles, FindingCites, LayerName, NodeName, PlainFolder,
};
use fair_layer::{
    Accepting, BriefText, Direction, Findings, Layer, LayerError, LayerFacts, Offered, OrderFacts,
    Over, PartRead, Reads, RunsTasks, StepName, Steps, TaskOver, Token, Transform, Transforming,
    UnitKey, Units, Writing,
};
use fair_ties::{CodeRole, TieRole};

use crate::accounted::{of_no_statement, retired_rust_tests, unverified_crates};
use crate::suite::{
    PlainText, check_boundaries, check_consumer_surface, check_prod_hygiene,
    check_surface_and_opacity, check_vectors_against_design, derived_boundaries_for,
    format_boundaries, format_negatives, format_obligations, format_vectors, parse_vectors,
    vector_failure_verdict,
};
use crate::target::{
    BOUNDARIES_FILE, DerivedSuites, NEGATIVE_FILE, OBLIGATIONS_FILE, ORACLE_LAYER, VECTORS_FILE,
    VerifyFinding, VerifyShape, resolve_node_ref, shape_of, transitive_folder_nodes,
};
use crate::verdict::{
    VerifyVerdict, back_disagreement_verdict, obligation_verdict, outcome_verdicts,
    unheld_tie_verdict, verify_dangling_verdict, verify_uncovered_verdict,
};
use crate::{BuiltinChecker, ModelChecker as _, lower_machine};

/// Deterministic transform for `oracle` downward carries (`Direction::Carry`).
struct OracleCarryTransform;

static ORACLE_CARRY: OracleCarryTransform = OracleCarryTransform;

impl Transform<VerifyShape> for OracleCarryTransform {
    fn name(&self) -> StepName {
        todo!()
    }

    fn run(
        &self,
        task: &TaskOver<'_, VerifyShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

fn emit_derived_suites(
    over: &Over<'_>,
    shape: &VerifyShape,
    derived: &DerivedSuites,
    write_all: bool,
    stale: &BTreeSet<&UnitKey>,
    out: &mut Writing<'_, Transforming>,
) -> Result<(), LayerError> {
    todo!()
}

/// Writes a `verifies` tie row during oracle carry, refusing loudly if the row fails to stand.
fn tie_verifies_or_refuse(
    out: &mut Writing<'_, Transforming>,
    node: NodeKey,
    file: &InDeliverable,
    item: Option<Cell>,
    reason: Option<Cell>,
) -> Result<(), LayerError> {
    todo!()
}

/// Layer 1 (`oracle`) of `deliver.verify`.
pub(crate) struct OracleLayer {
    facts: LayerFacts,
}

impl OracleLayer {
    pub(crate) fn new() -> Self {
        todo!()
    }
}

/// Covered `std.restrict` node keys in `design` (even before `carries` ties exist).
fn covered_restrict_nodes(
    design: &Design,
    deliv: Option<&fair_lang::Deliverable>,
) -> BTreeSet<NodeKey> {
    todo!()
}

/// Unit key for the `vectors.jsonl` oracle suite.
pub(crate) fn vectors_unit_key() -> UnitKey {
    todo!()
}

/// Unit key for the `negative.jsonl` oracle suite.
pub(crate) fn negative_unit_key() -> UnitKey {
    todo!()
}

/// Unit key for the `boundaries.tsv` oracle suite.
pub(crate) fn boundaries_unit_key() -> UnitKey {
    todo!()
}

/// Unit key for the deterministically generated `obligations.jsonl` manifest.
pub(crate) fn obligations_unit_key() -> UnitKey {
    todo!()
}

impl Layer for OracleLayer {
    type Shape = VerifyShape;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<VerifyShape, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<VerifyShape>> {
        todo!()
    }

    fn units(&self, over: &Over<'_>, shape: &VerifyShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, VerifyShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, VerifyShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        task: &TaskOver<'_, VerifyShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn check(
        &self,
        over: &Over<'_>,
        shape: &VerifyShape,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// Each code deliverable no `deliver.verify` covers, which no verify deliverable's check
    /// states, since none reaches it, and each verify that still sets the retired `rust_tests`.
    fn check_design(&self, design: &Design) -> Vec<StatedFinding<FindingCites>> {
        todo!()
    }
}

impl RunsTasks<VerifyShape> for OracleLayer {
    /// Emits `Token::Oracle` for pre-`bodies` oracle suites (`machines`, `vectors`, `negative`,
    /// `obligations`) so `deliver.code` `bodies` tasks wait for fresh specifications, while
    /// ordering `boundaries` after `bodies` (`Token::Part`) so `std.restrict` symbol rules see
    /// the freshly landed `carries` ties on the same pass.
    fn order(
        &self,
        over: &Over<'_>,
        shape: &VerifyShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

/// Checks `.fair` visibility/opacity and production hygiene for every `deliver.code`
/// deliverable whose nodes are covered by this `deliver.verify`.
fn check_covered_code_surface_and_hygiene(
    over: &Over<'_>,
    shape: &VerifyShape,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

/// States once each `verifies` row that points at no check holding a statement of its node, as a
/// gap that fails nothing: a row to `obligations.jsonl`, which is no check; a row to a hook file,
/// which no check runs; and a row to `negative.jsonl` of a negative of a statement, which no check
/// runs.
fn check_unheld_ties(
    over: &Over<'_>,
    shape: &VerifyShape,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

/// Checks `verifies` tie rows for dangling targets and uncovered verification items, a negative
/// only where it is of no statement, since the oracle stage ties no other.
fn check_verifies_ties(
    over: &Over<'_>,
    shape: &VerifyShape,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

fn carried_symbols_in(over: &Over<'_>, key: NodeKey) -> Vec<String> {
    todo!()
}

fn check_generated_suite_freshness(
    over: &Over<'_>,
    shape: &VerifyShape,
    derived: &DerivedSuites,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

/// Checks whether an already-checked-in `.tla` or `.cfg` file matches `expected`.
fn check_checked_in_spec(
    over: &Over<'_>,
    path: &RepoPath,
    expected: &str,
    at: &fair_base::Located,
    found: &mut Findings,
) -> Result<(), LayerError> {
    todo!()
}

struct VerdictKey<'a>(&'a str);

impl Word for VerdictKey<'_> {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

/// Builds a [`RowKey`] for a verification finding subject key.
pub(crate) fn verdict_row_key(key: &str) -> RowKey {
    todo!()
}

/// Emits a verdict at the deliverable's own location, keyed by its per-violation subject when set
/// so distinct violations under the same code do not collapse onto a single `whole` row.
pub(crate) fn emit_verdict(found: &mut Findings, verdict: &VerifyVerdict) {
    todo!()
}

/// Returns the oracle layer's name (`oracle`).
#[must_use]
pub(crate) fn oracle_layer_name() -> LayerName {
    todo!()
}
