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
    sample_output, split_output_sections, verify_negative_results, verify_obligation_results,
    verify_vector_results,
};
use crate::target::{
    ADAPTERS_LAYER, AdapterTarget, CoveredMachine, VerifyFinding, VerifyShape, resolve_node_ref,
    shape_of,
};
use crate::verdict::{
    VerifyVerdict, coverage_missing_verdict, fault_verdict, negative_verdict, obligation_verdict,
    trace_verdicts, uncovered_verdicts, vector_verdict,
};
use fair_model::{TraceActions, TraceFileFault, TraceReport, trace_report};

/// Layer 2 (`adapters`) of `deliver.verify`.
pub(crate) struct AdaptersLayer {
    facts: LayerFacts,
}

impl AdaptersLayer {
    pub(crate) fn new() -> Self {
        let mut facts = LayerFacts::new(ADAPTERS_LAYER);
        facts.tier = Some(Tier::STANDARD);
        facts.room = 1;
        facts.upstream = vec![oracle_layer_name()];
        facts.rows.reads = BTreeSet::from([
            TieRole::VERIFIES,
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::TESTS),
        ]);
        facts.rows.writes = BTreeSet::from([TieRole::VERIFIES, TieRole::code(CodeRole::TESTS)]);
        facts.rows.states = BTreeSet::from([TieRole::VERIFIES, TieRole::code(CodeRole::TESTS)]);
        facts.takes_findings = true;
        facts.runs_checks = true;
        Self { facts }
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
        let filter_nodes = target.filter(|t| t.auto).map(|t| &t.nodes);
        let matches_node = |key: Option<NodeKey>| -> bool {
            match filter_nodes {
                None => true,
                Some(nodes) => key.is_some_and(|k| nodes.contains(&k)),
            }
        };
        let machines = shape
            .machines
            .iter()
            .filter(|m| {
                filter_nodes.is_none_or(|nodes| {
                    nodes.contains(&m.key) || m.nodes.iter().any(|n| nodes.contains(n))
                })
            })
            .collect();
        let derived = shape.derived.as_ref();
        let vectors = reconcile_suite(&shape.vectors, derived.map(|d| d.vectors.as_slice()))
            .retain_active(|s| matches_node(resolve_node_ref(design, &s.node)));
        let negatives = reconcile_suite(&shape.negatives, derived.map(|d| d.negatives.as_slice()))
            .retain_active(|s| matches_node(resolve_node_ref(design, &s.node)));
        let obligations = reconcile_suite(
            &shape.obligations,
            derived.map(|d| d.obligations.as_slice()),
        )
        // The machine's trace answers for its transitions.
        .owing_none_of(|ob| ob.kind == fair_lang::ObligationKind::MachineTransition)
        .retain_active(|ob| matches_node(ob.key.or_else(|| resolve_node_ref(design, &ob.node))));
        Self {
            machines,
            vectors,
            negatives,
            obligations,
        }
    }
}

/// Combines multiple sections of the same kind into a single versioned document (keeping the first header).
fn join_sections(sections: &[&str]) -> String {
    let mut out = String::new();
    for (idx, section) in sections.iter().enumerate() {
        for (line_idx, line) in section.lines().enumerate() {
            if idx > 0 && line_idx == 0 {
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn emit_suite_result(
    found: &mut Findings,
    result: Result<Vec<VerifyVerdict>, crate::suite::SuiteFileFault>,
    on_fault: impl FnOnce(crate::suite::SuiteFileFault) -> VerifyVerdict,
) {
    match result {
        Ok(verdicts) => {
            for verdict in verdicts {
                emit_verdict(found, &verdict);
            }
        }
        Err(fault) => emit_verdict(found, &on_fault(fault)),
    }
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
    if !vector_sections.is_empty() || (enforce_all_sections && !slice.vectors.active().is_empty()) {
        let combined = if vector_sections.is_empty() {
            "# fair-vector-results 1\n".to_owned()
        } else {
            join_sections(vector_sections)
        };
        emit_suite_result(
            found,
            verify_vector_results(adapter.as_str(), &slice.vectors, &combined),
            |fault| {
                vector_verdict(format!("{adapter}: {fault}"))
                    .with_subject(format!("vector:fault:{adapter}"))
            },
        );
    }

    if !negative_sections.is_empty()
        || (enforce_all_sections && !slice.negatives.active().is_empty())
    {
        let combined = if negative_sections.is_empty() {
            "# fair-negative-results 1\n".to_owned()
        } else {
            join_sections(negative_sections)
        };
        emit_suite_result(
            found,
            verify_negative_results(adapter.as_str(), &slice.negatives, &combined),
            |fault| {
                negative_verdict(format!("{adapter}: {fault}"))
                    .with_subject(format!("negative:fault:{adapter}"))
            },
        );
    }

    if !obligation_sections.is_empty()
        || (enforce_all_sections && !slice.obligations.active().is_empty())
    {
        let combined = if obligation_sections.is_empty() {
            "# fair-obligation-results 1\n".to_owned()
        } else {
            join_sections(obligation_sections)
        };
        emit_suite_result(
            found,
            verify_obligation_results(adapter.as_str(), &slice.obligations, &combined),
            |fault| {
                obligation_verdict(format!("{adapter}: {fault}"))
                    .with_subject(format!("obligation:fault:{adapter}"))
            },
        );
    }
}

/// Judges a single adapter's (potentially multi-section) output against its deliverable slice.
fn judge_one_adapter(
    design: &Design,
    adapter: &RepoPath,
    text: &str,
    slice: &AdapterSlice<'_>,
    is_auto: bool,
    found: &mut Findings,
    shared_traces: &mut Vec<TraceReport>,
) -> bool {
    let sections = split_output_sections(text);
    if sections.is_empty() {
        let msg = format!(
            "{adapter}: output file lacks a recognized version header (`# fair-trace 1`, `# fair-vector-results 1`, `# fair-negative-results 1`, or `# fair-obligation-results 1`)"
        );
        emit_verdict(
            found,
            &coverage_missing_verdict(msg).with_subject(format!("adapter:header:{adapter}")),
        );
        return false;
    }

    let mut trace_sections = Vec::new();
    let mut vector_sections = Vec::new();
    let mut negative_sections = Vec::new();
    let mut obligation_sections = Vec::new();
    for (kind, body) in &sections {
        match kind {
            OutputKind::Trace => trace_sections.push(body.as_str()),
            OutputKind::VectorResults => vector_sections.push(body.as_str()),
            OutputKind::NegativeResults => negative_sections.push(body.as_str()),
            OutputKind::ObligationResults => obligation_sections.push(body.as_str()),
        }
    }

    let judge = design.judge(|spec| slice.machines.iter().any(|m| m.spec.name == spec.name));
    let mut own_traces = Vec::new();
    let saw_trace = !trace_sections.is_empty();
    let actions = if is_auto {
        TraceActions::Observed
    } else {
        TraceActions::ExplicitAdapter
    };
    for trace_text in &trace_sections {
        let report = trace_report(&judge, trace_text, actions);
        for verdict in trace_verdicts(adapter.as_str(), design, &report) {
            emit_verdict(found, &verdict);
        }
        own_traces.push(report);
    }

    if is_auto && !slice.machines.is_empty() {
        for machine in &slice.machines {
            machine.state(uncovered_verdicts(&machine.spec, &own_traces), found);
        }
    } else {
        shared_traces.extend(own_traces);
    }

    judge_suite_sections(
        adapter,
        slice,
        &vector_sections,
        &negative_sections,
        &obligation_sections,
        is_auto,
        found,
    );

    saw_trace
}

impl RunsPrograms<VerifyShape> for AdaptersLayer {
    fn programs(&self, shape: &VerifyShape) -> Vec<StageProgram> {
        shape.runnable_adapters()
    }

    fn reached(&self, shape: &VerifyShape, nodes: &BTreeSet<NodeKey>) -> bool {
        let active: Vec<&AdapterTarget> = shape
            .adapter_targets
            .iter()
            .filter(|t| !t.auto || t.exists)
            .collect();
        if active.is_empty() {
            return false;
        }
        active.iter().any(|target| {
            if target.auto {
                target.nodes.intersection(nodes).next().is_some()
                    || target
                        .code_deliverable_key
                        .is_some_and(|key| nodes.contains(&key))
            } else {
                shape
                    .machines
                    .iter()
                    .any(|m| m.nodes.intersection(nodes).next().is_some())
                    || shape.suite_nodes.intersection(nodes).next().is_some()
            }
        })
    }

    fn judge(
        &self,
        over: &Over<'_>,
        shape: &VerifyShape,
        outputs: &[(RepoPath, &Path)],
        _: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        let design = over.design();
        let mut shared_traces = Vec::new();
        let mut saw_explicit_trace = false;
        let mut has_explicit_adapter = false;

        for (adapter, file) in outputs {
            let target = shape.adapter_for(adapter);
            let text = match read_output_text(file) {
                Ok(text) => text,
                Err(fault) => {
                    emit_verdict(found, &fault_verdict(adapter.as_str(), &fault));
                    continue;
                }
            };
            let is_auto = target.is_some_and(|t| t.auto);
            if !is_auto {
                has_explicit_adapter = true;
            }
            let slice = AdapterSlice::of(design, shape, target);
            let saw_trace = judge_one_adapter(
                design,
                adapter,
                &text,
                &slice,
                is_auto,
                found,
                &mut shared_traces,
            );
            if !is_auto && saw_trace {
                saw_explicit_trace = true;
            }
        }

        // Preserve cross-adapter trace coverage check for explicit `adapters = { ... }` lists.
        if has_explicit_adapter
            && (saw_explicit_trace
                || (!shape.machines.is_empty()
                    && !outputs.is_empty()
                    && shared_traces.is_empty()
                    && shape.vectors.is_empty()
                    && shape.negatives.is_empty()
                    && shape.obligations.is_empty()))
        {
            for machine in &shape.machines {
                machine.state(uncovered_verdicts(&machine.spec, &shared_traces), found);
            }
        }

        Ok(())
    }

    fn gap_class(&self, code: &'static fair_base::DeclaredCode) -> fair_layer::GapClass {
        VerifyFinding::gap_class(code)
    }
}

impl Layer for AdaptersLayer {
    type Shape = VerifyShape;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<VerifyShape, LayerError> {
        shape_of(over, own)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<VerifyShape>> {
        Some(self)
    }

    fn units(&self, over: &Over<'_>, shape: &VerifyShape, units: &mut Units) {
        let Some(derived) = &shape.derived else {
            return;
        };
        let design = over.design();
        let deliv = Some(over.deliverable());
        let oracle = oracle_layer_name();
        let derived_bounds = crate::suite::derived_boundaries_for(design, deliv, |key| {
            over.code_rows(key).map_or_else(
                |_| Vec::new(),
                |rows| {
                    rows.into_iter()
                        .filter(|(_, row)| row.tie().role() == TieRole::code(CodeRole::CARRIES))
                        .filter_map(|(_, row)| row.tie().item().map(ToString::to_string))
                        .collect()
                },
            )
        });

        for target in &shape.adapter_targets {
            let Some(in_deliv) = InDeliverable::within(&shape.folder, &target.path) else {
                continue;
            };
            let u = units.unit(UnitKey::of_file(&in_deliv));
            let in_slice = |key: NodeKey| !target.auto || target.nodes.contains(&key);

            if target.auto {
                for &node in &target.nodes {
                    u.read(PartKey::Section(node), PartRead::Content);
                }
            }

            for machine in &shape.machines {
                if !target.auto
                    || target.nodes.contains(&machine.key)
                    || machine.nodes.iter().any(|n| target.nodes.contains(n))
                {
                    u.read(PartKey::Section(machine.key), PartRead::Content);
                }
            }

            if !target.auto {
                let mut needs_vectors = false;
                for spec in shape.vectors.iter().chain(&derived.vectors) {
                    if let Some(node) = resolve_node_ref(design, &spec.node)
                        && in_slice(node)
                    {
                        u.read(PartKey::Section(node), PartRead::Content);
                        needs_vectors = true;
                    }
                }
                if needs_vectors || shape.vectors_path.is_some() {
                    u.wait_on(oracle.clone(), vectors_unit_key());
                }

                let mut needs_negatives = false;
                for spec in shape.negatives.iter().chain(&derived.negatives) {
                    if let Some(node) = resolve_node_ref(design, &spec.node)
                        && in_slice(node)
                    {
                        u.read(PartKey::Section(node), PartRead::Content);
                        needs_negatives = true;
                    }
                }
                if needs_negatives || shape.negative_path.is_some() {
                    u.wait_on(oracle.clone(), negative_unit_key());
                }

                let needs_bounds = shape
                    .boundaries
                    .iter()
                    .chain(&derived_bounds)
                    .any(|rule| resolve_node_ref(design, &rule.node).is_some_and(in_slice));
                if needs_bounds || shape.boundaries_path.is_some() {
                    u.wait_on(oracle.clone(), boundaries_unit_key());
                }

                let mut needs_obligations = false;
                for ob in shape.obligations.iter().chain(&derived.obligations) {
                    if let Some(node) = ob.key.or_else(|| resolve_node_ref(design, &ob.node))
                        && in_slice(node)
                    {
                        u.read(PartKey::Section(node), PartRead::Content);
                        needs_obligations = true;
                    }
                }
                if needs_obligations || shape.obligations_path.is_some() {
                    u.wait_on(oracle.clone(), obligations_unit_key());
                }
            }

            grant_target_outputs(target, u);
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, VerifyShape> {
        match direction {
            Direction::Carry | Direction::Finish | Direction::Back => Steps::judgement(),
            Direction::Import => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, VerifyShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        let over = task.over();
        let shape = task.shape();
        let design = over.design();

        if task.facts().direction.is_back() {
            let mut body = format!(
                "Review verification behavior under `{}`.\n\
                 Carry justified behavioral specification changes upward into the `.fair` design files under `design/`.\n\n",
                shape.folder
            );
            let edited_paths: BTreeSet<&RepoPath> = task
                .facts()
                .edits
                .iter()
                .map(fair_layer::HandEdit::path)
                .collect();
            for edit in task.facts().edits {
                if edit.added() {
                    let _ = writeln!(
                        body,
                        "- New integration test: `{}`. Keep the file intact. Identify the caller and the requirement before changing the design. An observed result or incidental wording alone establishes no requirement. If intent is unclear or conflicts with the design, report an unsatisfiable finding on the file with the reason for a person to decide.",
                        edit.path()
                    );
                } else {
                    let _ = writeln!(body, "- Edited adapter: `{}`", edit.path());
                }
            }
            let mut scoped = Vec::new();
            let mut fallback = Vec::new();
            for row in over.rows_of(TieRole::VERIFIES)? {
                let Some(node) = row.tie().node() else {
                    continue;
                };
                let label = design
                    .label(node)
                    .map_or_else(|| node.to_string(), ToString::to_string);
                let item_note = row
                    .tie()
                    .item()
                    .map_or_default(|item| format!(" via `{item}`"));
                let line = format!("- Verified design node: `{label}` (`{node}`){item_note}");
                let matches_edit = row.path().is_some_and(|p| edited_paths.contains(p));
                if matches_edit {
                    scoped.push(line);
                } else {
                    fallback.push(line);
                }
            }
            let lines = if scoped.is_empty() { fallback } else { scoped };
            for line in lines {
                let _ = writeln!(body, "{line}");
            }
            brief.push(CitedText::<FindingCites>::text(CitedText::new(), &body));
            return Ok(brief);
        }

        let active_targets = active_adapter_targets(shape, task.facts().stale);

        let mut body = format_static_brief(&shape.folder);
        append_adapters_scope(&mut body, shape, design, &active_targets);
        append_covered_signatures(&mut body, over, shape, &active_targets)?;

        brief.push(CitedText::<FindingCites>::text(CitedText::new(), &body));
        Ok(brief)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, VerifyShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if task.facts().direction.is_back() {
            for edit in task.facts().edits {
                if edit.added() && offered.changed().holds(edit.path()) {
                    let msg = format!(
                        "Keep the new test `{}` intact while carrying it back.",
                        edit.path()
                    );
                    out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
                }
            }
            return Ok(());
        }
        let shape = task.shape();
        let mut hard_refused = false;
        for path in offered.changed().paths() {
            if shape.is_oracle_path(path) {
                let msg =
                    format!("`adapters` layer may not modify oracle-owned specification `{path}`");
                out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
                hard_refused = true;
            }
        }
        let active_targets = active_adapter_targets(shape, task.facts().stale);
        let mut refused = hard_refused;
        for target in &active_targets {
            if !offered.files().is_file(&target.path)? {
                let msg = format!(
                    "verification adapter `{}` was not written; forward `adapters` tasks must write the adapter and pass verification",
                    target.path
                );
                out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
                refused = true;
            }
        }
        if !refused {
            mint_adapter_verifies_ties(task.over(), shape, &active_targets, out)?;
        }
        Ok(())
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<VerifyShape>> {
        Some(self)
    }

    fn runs(&self) -> Option<&dyn RunsPrograms<VerifyShape>> {
        Some(self)
    }
}

/// The adapter whose file the edit is: a crate's tests are its `bodies`' or its generated
/// suite's, never an adapter's.
fn edit_owner(shape: &VerifyShape, path: &RepoPath) -> Option<UnitKey> {
    (shape.adapter_targets.iter())
        .find(|target| target.path == *path)
        .and_then(|target| shape.adapter_unit_key(target))
}

impl ReadsEdits<VerifyShape> for AdaptersLayer {
    /// Routes a hand-edit of an adapter's file to that adapter.
    fn units_of_edit(
        &self,
        _: &Over<'_>,
        shape: &VerifyShape,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        let path = edit.path();
        Ok(edit_owner(shape, path).map(|unit| vec![unit]))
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
        let target_by_unit: BTreeMap<UnitKey, &AdapterTarget> = shape
            .adapter_targets
            .iter()
            .filter_map(|t| Some((shape.adapter_unit_key(t)?, t)))
            .collect();
        let all_nodes: BTreeSet<NodeKey> = over
            .nodes()
            .filter_map(fair_lang::Part::as_node)
            .map(|n| n.key)
            .collect();

        let mut out = BTreeMap::new();
        for unit in facts.units {
            let target = target_by_unit.get(unit).copied();
            let scoped_nodes: &BTreeSet<NodeKey> =
                target.filter(|t| t.auto).map_or(&all_nodes, |t| &t.nodes);
            let mut needs = BTreeSet::new();
            for &node in scoped_nodes {
                needs.insert(Token::Oracle(PartKey::Section(node)));
                needs.insert(Token::Part(PartKey::Section(node)));
                for (path, _) in over.code_rows(node)? {
                    needs.insert(Token::Content(path.clone()));
                }
            }
            if let Some(target) = target {
                if let Some(deliv_key) = target.code_deliverable_key {
                    needs.insert(Token::Part(PartKey::Section(deliv_key)));
                }
                for &up_key in &target.upstream_deliverable_keys {
                    needs.insert(Token::Part(PartKey::Section(up_key)));
                }
            }
            if !needs.is_empty() {
                let gives = BTreeSet::new();
                out.insert(unit.clone(), Reads { gives, needs });
            }
        }
        Ok(out)
    }
}

pub(crate) fn active_adapter_targets<'a>(
    shape: &'a VerifyShape,
    stale_units: &[UnitKey],
) -> Vec<&'a AdapterTarget> {
    let stale: BTreeSet<&UnitKey> = stale_units.iter().collect();
    if stale.is_empty() {
        shape.adapter_targets.iter().collect()
    } else {
        shape
            .adapter_targets
            .iter()
            .filter(|t| {
                shape
                    .adapter_unit_key(t)
                    .is_some_and(|k| stale.contains(&k))
            })
            .collect()
    }
}

fn append_node_counts(body: &mut String, label: &str, nodes: impl Iterator<Item = String>) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for node in nodes {
        *counts.entry(node).or_default() += 1;
    }
    if counts.is_empty() {
        return;
    }
    let list: Vec<String> = counts
        .into_iter()
        .map(|(node, count)| format!("`{node}` ({count})"))
        .collect();
    let _ = writeln!(body, "  - {label}: {}", list.join(", "));
}

fn append_adapters_scope(
    body: &mut String,
    shape: &VerifyShape,
    design: &Design,
    targets: &[&AdapterTarget],
) {
    let mut oracle_artifacts = Vec::new();
    if let Some(p) = &shape.vectors_path {
        oracle_artifacts.push(format!("- `{p}` ({} total vectors)", shape.vectors.len()));
    }
    if let Some(p) = &shape.obligations_path {
        oracle_artifacts.push(format!(
            "- `{p}` ({} total obligations)",
            shape.obligations.len()
        ));
    }
    if let Some(p) = &shape.negative_path {
        oracle_artifacts.push(format!(
            "- `{p}` ({} total negative cases)",
            shape.negatives.len()
        ));
    }
    if let Some(p) = &shape.boundaries_path {
        oracle_artifacts.push(format!(
            "- `{p}` ({} total boundary rules)",
            shape.boundaries.len()
        ));
    }
    if !oracle_artifacts.is_empty() {
        body.push_str("Oracle specifications to verify against:\n");
        for line in oracle_artifacts {
            let _ = writeln!(body, "{line}");
        }
        body.push('\n');
    }

    if !targets.is_empty() {
        body.push_str("Adapters in scope:\n");
        for target in targets {
            let slice = AdapterSlice::of(design, shape, Some(target));
            let _ = write!(
                body,
                "- `{}` ({} machines, {} vectors, {} negatives, {} obligations)",
                target.path,
                slice.machines.len(),
                slice.vectors.active().len(),
                slice.negatives.active().len(),
                slice.obligations.active().len()
            );
            if let Some((slug, dir)) = &target.code_deliverable {
                let _ = write!(body, " for deliverable `{slug}` (`{dir}`)");
            }
            body.push('\n');
            for machine in &slice.machines {
                let _ = writeln!(body, "  - Covered machine: `{}`", machine.spec.name);
            }
            append_node_counts(
                body,
                "Vector nodes in slice",
                slice.vectors.active().iter().map(|v| v.node.clone()),
            );
            append_node_counts(
                body,
                "Negative nodes in slice",
                slice.negatives.active().iter().map(|n| n.node.clone()),
            );
            append_node_counts(
                body,
                "Obligation nodes in slice",
                slice.obligations.active().iter().map(|o| o.node.clone()),
            );
        }
        body.push('\n');
    } else if !shape.machines.is_empty() {
        body.push_str("Covered state machines:\n");
        for machine in &shape.machines {
            let _ = writeln!(body, "- `{}`", machine.spec.name);
        }
        body.push('\n');
    }
}

fn append_covered_signatures(
    body: &mut String,
    over: &Over<'_>,
    shape: &VerifyShape,
    targets: &[&AdapterTarget],
) -> Result<(), LayerError> {
    let mut signatures: BTreeSet<String> = BTreeSet::new();
    let covered_nodes: BTreeSet<NodeKey> = if targets.is_empty() {
        shape
            .machines
            .iter()
            .flat_map(|m| std::iter::once(m.key).chain(m.nodes.iter().copied()))
            .chain(shape.suite_nodes.iter().copied())
            .collect()
    } else {
        targets
            .iter()
            .flat_map(|t| t.nodes.iter().copied())
            .collect()
    };
    for node in covered_nodes {
        for (path, row) in over.code_rows(node)? {
            if row.tie().role() != TieRole::code(CodeRole::CARRIES) {
                continue;
            }
            if let Some(item) = row.item()
                && item.code().is_none_or(fair_code::CodeItem::is_public)
            {
                signatures.insert(format!("`{path}`: {}", item.facts()));
            }
        }
    }
    if !signatures.is_empty() {
        body.push_str("Covered code items (`carries` signatures):\n");
        for sig in signatures {
            let _ = writeln!(body, "- {sig}");
        }
        body.push('\n');
    }
    Ok(())
}

/// Every design node of `slice`'s vectors, negatives, obligations and machines.
fn slice_nodes(design: &Design, slice: &AdapterSlice<'_>) -> BTreeSet<NodeKey> {
    let vectors =
        (slice.vectors.active().iter()).filter_map(|spec| resolve_node_ref(design, &spec.node));
    let negatives =
        (slice.negatives.active().iter()).filter_map(|spec| resolve_node_ref(design, &spec.node));
    let obligations = (slice.obligations.active().iter())
        .filter_map(|ob| ob.key.or_else(|| resolve_node_ref(design, &ob.node)));
    let machines = slice.machines.iter().map(|machine| machine.key);
    vectors
        .chain(negatives)
        .chain(obligations)
        .chain(machines)
        .collect()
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
    let Ok(text) = read_output_text(file) else {
        return HostOutputMeta::default();
    };
    let mut meta = HostOutputMeta::default();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("dir=") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                meta.dir = Some(PathBuf::from(trimmed));
            }
        } else if let Some(rest) = line.strip_prefix("target_dir=") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                meta.target_dir = Some(PathBuf::from(trimmed));
            }
        } else if line.trim() == "compile_only=1" {
            meta.compile_only = true;
        } else if let Some(rest) = line.strip_prefix("target=") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                meta.targets.push(trimmed.to_owned());
            }
        }
    }
    meta
}

/// Writes a `verifies` row tying each design node of each target's slice to its adapter.
fn mint_adapter_verifies_ties(
    over: &Over<'_>,
    shape: &VerifyShape,
    targets: &[&AdapterTarget],
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let design = over.design();
    for target in targets {
        let Some(target_in_deliv) = InDeliverable::within(&shape.folder, &target.path) else {
            continue;
        };
        let slice = AdapterSlice::of(design, shape, Some(target));
        for node in slice_nodes(design, &slice) {
            if let Err(fallen) =
                out.rows()
                    .tie_verifies(node, target_in_deliv.clone(), None, None)?
            {
                let msg = format!(
                    "cannot record adapter `verifies` tie `{node}` -> `{target_in_deliv}`: {fallen}"
                );
                out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
            }
        }
    }
    Ok(())
}

/// Grants the write scope for one verification target: its adapter file.
fn grant_target_outputs(target: &AdapterTarget, u: &mut fair_layer::Unit) {
    u.write(RepoEntry::File(target.path.clone()));
}

/// Reads an adapter output file from disk as UTF-8 via `fair-os` + `fair-form`.
fn read_output_text(path: &Path) -> Result<String, TraceFileFault> {
    let Some(PlainText(text)) = Disk::read::<PlainText>(path)
        .map_err(|error| TraceFileFault::Unreadable {
            path: path.to_owned(),
            error,
        })?
        .present()
        .map_err(|fault| TraceFileFault::NotText {
            path: path.to_owned(),
            fault,
        })?
    else {
        return Err(TraceFileFault::Missing {
            path: path.to_owned(),
        });
    };
    Ok(text)
}

/// Concise static instructions shared by forward `adapters` briefs.
fn format_static_brief(folder: &RepoDir) -> String {
    format!(
        "Write each adapter in scope under `{folder}`: an executable that runs the covered code and writes its results to the file its one argument names. Write each section its slice needs, a header and one line for each case:\n\n```\n{}```\n\nThe host runs the adapter and judges every case of the slice against the design. A trace line is one step of the item that `instance` names, and starts in the state that item's line before it ended in. An item's first line may have the event `INIT`, which says how it starts. Give in `fields` the value the code holds after the step in each bool and enum field of the machine's record, in `inputs` each value the event brought, and in `actions` each effect the code was seen to have, never one worked out from its states. Leave out an event that the code and the design both refuse. Record what the code does. Where a step departs from the design, hand it in as the code takes it, and the host has a review find out which of them is wrong. Never edit oracle files.\n\n",
        sample_output()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapters_static_brief_stays_under_250_words() {
        let folder = fair_base::fixed!(RepoDir, "verify");
        let text = format_static_brief(&folder);
        let words = text.split_whitespace().count();
        assert!(
            words < 250,
            "adapters static brief grew to {words} words (limit < 250)"
        );
        assert!(!text.contains("Bash"));
        assert!(!text.contains("FAIR_VERIFY_OUT"));
        assert!(!text.contains("hook"));
        assert!(!text.contains("__fair_oracle"));
        assert!(text.contains(&sample_output()));
        assert!(text.contains("to the file its one argument names"));
    }

    #[test]
    fn each_section_the_brief_shows_is_read_by_the_reader_that_judges_it() {
        let sample = sample_output();
        let design = crate::door::door();
        let none = design.judge(|_| false);
        let mut kinds = Vec::new();
        for (kind, section) in split_output_sections(&sample) {
            let read = match kind {
                OutputKind::Trace => {
                    let report = trace_report(&none, &section, TraceActions::ExplicitAdapter);
                    let said: Vec<_> = report.mismatches.iter().map(|m| &m.kind).collect();
                    assert_eq!(said, [&fair_model::TraceMismatchKind::UnknownMachine]);
                    Ok(Vec::new())
                }
                OutputKind::VectorResults => {
                    verify_vector_results("a", &reconcile_suite(&[], None), &section)
                }
                OutputKind::NegativeResults => {
                    verify_negative_results("a", &reconcile_suite(&[], None), &section)
                }
                OutputKind::ObligationResults => {
                    verify_obligation_results("a", &reconcile_suite(&[], None), &section)
                }
            };
            assert!(read.is_ok(), "{section}{read:?}");
            kinds.push(kind);
        }
        let each = [
            OutputKind::Trace,
            OutputKind::VectorResults,
            OutputKind::NegativeResults,
            OutputKind::ObligationResults,
        ];
        assert_eq!(kinds, each, "{sample}");
    }

    #[test]
    fn parse_host_output_meta_reads_dir_target_dir_compile_only_and_targets() {
        let scratch = fair_os::Scratch::new().unwrap();
        let meta_path = scratch.path().join("meta.run0");
        let text = "dir=/tmp/slot\ntarget_dir=/tmp/target\ncompile_only=1\ntarget=op_parse_ties\ntarget=--exact\n";
        fair_os::WholeFile::write_whole(meta_path.as_path(), &fair_form::Whole(text.to_owned()))
            .unwrap();
        let parsed = parse_host_output_meta(&meta_path);
        assert_eq!(parsed.dir, Some(PathBuf::from("/tmp/slot")));
        assert_eq!(parsed.target_dir, Some(PathBuf::from("/tmp/target")));
        assert!(parsed.compile_only);
        assert_eq!(parsed.targets, vec!["op_parse_ties", "--exact"]);
    }
}
