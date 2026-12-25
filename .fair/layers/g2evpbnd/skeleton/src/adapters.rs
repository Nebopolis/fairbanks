//! Layer 2 (`adapters`) of the unified bidirectional verification leg (`deliver.verify`):
//!
//! - Runs strictly downstream of `oracle` (`upstream = ["oracle"]`, `runs_checks = true`).
//! - For explicit `adapters = { ... }` and automatic adapters of non-Rust deliverables: standalone
//!   executable adapters judged via versioned `# fair-trace 1` / `# fair-*-results 1` outputs.
//! - Upward (`Direction::Back`): LLM carries human edits in verification tests and adapters back
//!   to `.fair` via `verifies` ties.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use fair_base::{CitedText, InDeliverable, NodeKey, PartKey, RepoDir, RepoEntry, RepoPath, Tier};
use fair_lang::{Covering, DeliverableOf, Design, FindingCites, PlainFolder};
use fair_layer::{
    Accepting, BriefText, Direction, Findings, HandEdit, Layer, LayerError, LayerFacts, Offered,
    OrderFacts, Over, PartRead, Reads, ReadsEdits, RunsPrograms, RunsTasks, StageProgram, Steps,
    TaskOver, Token, UnitKey, Units, Writing,
};
use fair_os::Disk;
use fair_ties::{CodeRole, TieRole};

use crate::oracle::{
    boundaries_unit_key, emit_verdict, negative_unit_key, obligations_unit_key, oracle_layer_name,
    vectors_unit_key,
};
use crate::suite::{
    NegativeSpec, OutputKind, PlainText, ReconciledSuite, VectorSpec, reconcile_suite,
    split_output_sections, verify_negative_results, verify_obligation_results,
    verify_vector_results,
};
use crate::target::{
    ADAPTERS_LAYER, AdapterTarget, CoveredMachine, VerifyFinding, VerifyShape, resolve_node_ref,
    shape_of,
};
use crate::verdict::{
    VerifyVerdict, coverage_missing_verdict, fault_verdict, negative_verdict, obligation_verdict,
    trace_verdicts, uncovered_verdict, vector_verdict,
};
use fair_model::{TraceActions, TraceFileFault, TraceReport, trace_report, uncovered_reachable};

/// Layer 2 (`adapters`) of `deliver.verify`.
pub(crate) struct AdaptersLayer {
    facts: LayerFacts,
}

impl AdaptersLayer {
    pub(crate) fn new() -> Self {
        todo!()
    }
}

/// The subset of oracle specifications that one adapter is required to cover 100%.
struct AdapterSlice<'a> {
    machines: Vec<&'a CoveredMachine>,
    vectors: ReconciledSuite<VectorSpec>,
    negatives: ReconciledSuite<NegativeSpec>,
    obligations: ReconciledSuite<fair_lang::DerivedObligation>,
}

impl<'a> AdapterSlice<'a> {
    fn of(design: &Design, shape: &'a VerifyShape, target: Option<&AdapterTarget>) -> Self {
        todo!()
    }
}

/// Combines multiple sections of the same kind into a single versioned document (keeping the first header).
fn join_sections(sections: &[&str]) -> String {
    todo!()
}

fn emit_suite_result(
    found: &mut Findings,
    result: Result<Vec<VerifyVerdict>, crate::suite::SuiteFileFault>,
    on_fault: impl FnOnce(crate::suite::SuiteFileFault) -> VerifyVerdict,
) {
    todo!()
}

fn judge_suite_sections(
    adapter: &RepoPath,
    slice: &AdapterSlice<'_>,
    vector_sections: &[&str],
    negative_sections: &[&str],
    obligation_sections: &[&str],
    enforce_all_sections: bool,
    found: &mut Findings,
) {
    todo!()
}

/// Judges a single adapter's (potentially multi-section) output against its deliverable slice.
fn judge_one_adapter(
    adapter: &RepoPath,
    text: &str,
    slice: &AdapterSlice<'_>,
    is_auto: bool,
    found: &mut Findings,
    shared_traces: &mut Vec<TraceReport>,
) -> bool {
    todo!()
}

impl RunsPrograms<VerifyShape> for AdaptersLayer {
    fn programs(&self, shape: &VerifyShape) -> Vec<StageProgram> {
        todo!()
    }

    fn reached(&self, shape: &VerifyShape, nodes: &BTreeSet<NodeKey>) -> bool {
        todo!()
    }

    fn judge(
        &self,
        over: &Over<'_>,
        shape: &VerifyShape,
        outputs: &[(RepoPath, &Path)],
        _: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn gap_class(&self, code: &'static fair_base::DeclaredCode) -> fair_layer::GapClass {
        todo!()
    }
}

impl Layer for AdaptersLayer {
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

    fn edits(&self) -> Option<&dyn ReadsEdits<VerifyShape>> {
        todo!()
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<VerifyShape>> {
        todo!()
    }
}

/// The adapter whose file the edit is: a crate's tests are its `bodies`' or its generated
/// suite's, never an adapter's.
fn edit_owner(shape: &VerifyShape, path: &RepoPath) -> Option<UnitKey> {
    todo!()
}

impl ReadsEdits<VerifyShape> for AdaptersLayer {
    /// Routes a hand-edit of an adapter's file to that adapter.
    fn units_of_edit(
        &self,
        _: &Over<'_>,
        shape: &VerifyShape,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        todo!()
    }
}

impl RunsTasks<VerifyShape> for AdaptersLayer {
    /// Orders adapter tasks: each waits on `oracle` (`Token::Oracle`), carried design parts and its
    /// code deliverable and those upstream of it (`Token::Part`), and tied code files
    /// (`Token::Content`).
    fn order(
        &self,
        over: &Over<'_>,
        shape: &VerifyShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

pub(crate) fn active_adapter_targets<'a>(
    shape: &'a VerifyShape,
    stale_units: &[UnitKey],
) -> Vec<&'a AdapterTarget> {
    todo!()
}

fn append_node_counts(body: &mut String, label: &str, nodes: impl Iterator<Item = String>) {
    todo!()
}

fn append_adapters_scope(
    body: &mut String,
    shape: &VerifyShape,
    design: &Design,
    targets: &[&AdapterTarget],
) {
    todo!()
}

fn append_covered_signatures(
    body: &mut String,
    over: &Over<'_>,
    shape: &VerifyShape,
    targets: &[&AdapterTarget],
) -> Result<(), LayerError> {
    todo!()
}

/// Every design node of `slice`'s vectors, negatives, obligations and machines.
fn slice_nodes(design: &Design, slice: &AdapterSlice<'_>) -> BTreeSet<NodeKey> {
    todo!()
}

/// Metadata passed by `fair-run` for `StageProgram::host` invocations.
#[derive(Default)]
pub(crate) struct HostOutputMeta {
    pub(crate) dir: Option<PathBuf>,
    target_dir: Option<PathBuf>,
    compile_only: bool,
    targets: Vec<String>,
}

/// Parses optional `dir=<path>`, `target_dir=<path>`, `compile_only=1`, and `target=<word>`
/// metadata lines written by `fair-run` for `StageProgram::host` invocations.
pub(crate) fn parse_host_output_meta(file: &Path) -> HostOutputMeta {
    todo!()
}

/// Writes a `verifies` row tying each design node of each target's slice to its adapter.
fn mint_adapter_verifies_ties(
    over: &Over<'_>,
    shape: &VerifyShape,
    targets: &[&AdapterTarget],
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Grants the write scope for one verification target: its adapter file.
fn grant_target_outputs(target: &AdapterTarget, u: &mut fair_layer::Unit) {
    todo!()
}

/// Reads an adapter output file from disk as UTF-8 via `fair-os` + `fair-form`.
fn read_output_text(path: &Path) -> Result<String, TraceFileFault> {
    todo!()
}

/// Concise static instructions shared by forward `adapters` briefs.
fn format_static_brief(folder: &RepoDir) -> String {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapters_static_brief_stays_under_250_words() {
        todo!()
    }

    #[test]
    fn parse_host_output_meta_reads_dir_target_dir_compile_only_and_targets() {
        todo!()
    }
}
