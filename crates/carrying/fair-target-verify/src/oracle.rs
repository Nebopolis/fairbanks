//! Layer 1 (`oracle`) of the unified bidirectional verification leg (`deliver.verify`):
//!
//! - Downward (`Direction::Carry`): 100% deterministic `Steps::transform` (zero LLM)
//!   writing the derived suites and their `verifies` ties, and validating `vectors.jsonl`
//!   against `Design::eval_expr_in`.
//! - Upward (`Direction::Back`): LLM carries human edits to verification artifacts
//!   (`vectors.jsonl`, `negative.jsonl`, `boundaries.tsv`, or traces) back to `.fair`
//!   via `verifies` ties, gated by deterministic `Layer::accept` (the design's own check of
//!   each covered machine + `fair-interp` re-evaluation).
//! - Whole-design `check`: runs `vectors.jsonl` oracle evaluation, `boundaries.tsv` static
//!   `fair-code` checks, and `verifies` tie completeness (`VerifyDangling` / `VerifyUncovered`).
//!   What a machine of the design does wrong is the design check's own finding.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use fair_base::{
    Cell, CitedText, FilesAs as _, InDeliverable, NodeKey, NodePath, PartKey, RepoDir, RepoEntry,
    RepoPath, RowKey, StatedFinding, StatedSubject, Tier, Word,
};
use fair_code::ItemKey;
use fair_lang::{
    Covering, DeliverableOf, Design, DesignFiles, FindingCites, FindingKey, LayerName, PlainFolder,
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
    VerifyVerdict, back_disagreement_verdict, obligation_verdict, unheld_tie_verdict,
    verify_dangling_verdict, verify_uncovered_verdict,
};

/// Deterministic transform for `oracle` downward carries (`Direction::Carry`).
struct OracleCarryTransform;

static ORACLE_CARRY: OracleCarryTransform = OracleCarryTransform;

impl Transform<VerifyShape> for OracleCarryTransform {
    fn name(&self) -> StepName {
        fair_base::fixed!(StepName, "oracle-carry")
    }

    fn run(
        &self,
        task: &TaskOver<'_, VerifyShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        let shape = task.shape();
        let Some(derived) = &shape.derived else {
            return Ok(());
        };
        let stale: BTreeSet<&UnitKey> = task.facts().stale.iter().collect();
        let write_all = stale.is_empty();

        let over = task.over();
        let design = over.design();
        emit_derived_suites(over, shape, derived, write_all, &stale, out)?;

        if write_all || stale.contains(&vectors_unit_key()) {
            for failure in check_vectors_against_design(design, &derived.vectors) {
                out.refuse(CitedText::<FindingCites>::text(
                    CitedText::new(),
                    &failure.message,
                ));
            }
        }

        Ok(())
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
    let design = over.design();
    let deliv = Some(over.deliverable());
    // A suite with nothing left to ask is written where its file is there, which would otherwise ask what the design no longer does.
    let holds = |path: &Option<RepoPath>, is_empty: bool| path.is_some() || !is_empty;

    if (write_all || stale.contains(&obligations_unit_key()))
        && holds(&shape.obligations_path, derived.obligations.is_empty())
    {
        // The list of what is asked holds no statement, so no `verifies` row points at it.
        out.write(
            shape.file_path(OBLIGATIONS_FILE),
            &PlainText(format_obligations(&derived.obligations)),
        )?;
    }
    if (write_all || stale.contains(&vectors_unit_key()))
        && holds(&shape.vectors_path, derived.vectors.is_empty())
    {
        let path = shape.file_path(VECTORS_FILE);
        out.write(path.clone(), &PlainText(format_vectors(&derived.vectors)))?;
        if let Some(in_deliv) = InDeliverable::within(&shape.folder, &path) {
            for spec in &derived.vectors {
                let Some(node) = resolve_node_ref(design, &spec.node) else {
                    continue;
                };
                let item = spec.id.parse::<Cell>().ok();
                tie_verifies_or_refuse(out, node, &in_deliv, item, None)?;
            }
        }
    }
    if (write_all || stale.contains(&negative_unit_key()))
        && holds(&shape.negative_path, derived.negatives.is_empty())
    {
        let path = shape.file_path(NEGATIVE_FILE);
        out.write(
            path.clone(),
            &PlainText(format_negatives(&derived.negatives)),
        )?;
        if let Some(in_deliv) = InDeliverable::within(&shape.folder, &path) {
            for spec in &derived.negatives {
                if !of_no_statement(&spec.id) {
                    continue;
                }
                let Some(node) = resolve_node_ref(design, &spec.node) else {
                    continue;
                };
                let item = spec.id.parse::<Cell>().ok();
                tie_verifies_or_refuse(out, node, &in_deliv, item, None)?;
            }
        }
    }
    if write_all || stale.contains(&boundaries_unit_key()) {
        let derived_bounds =
            derived_boundaries_for(design, deliv, |key| carried_symbols_in(over, key));
        if holds(&shape.boundaries_path, derived_bounds.is_empty()) {
            let path = shape.file_path(BOUNDARIES_FILE);
            out.write(path.clone(), &PlainText(format_boundaries(&derived_bounds)))?;
            if let Some(in_deliv) = InDeliverable::within(&shape.folder, &path) {
                for rule in &derived_bounds {
                    let Some(node) = resolve_node_ref(design, &rule.node) else {
                        continue;
                    };
                    let item = rule.id.parse::<Cell>().ok();
                    tie_verifies_or_refuse(out, node, &in_deliv, item, None)?;
                }
            }
        }
    }
    Ok(())
}

/// Writes a `verifies` tie row during oracle carry, refusing loudly if the row fails to stand.
fn tie_verifies_or_refuse(
    out: &mut Writing<'_, Transforming>,
    node: NodeKey,
    file: &InDeliverable,
    item: Option<Cell>,
    reason: Option<Cell>,
) -> Result<(), LayerError> {
    if let Err(fallen) = out.rows().tie_verifies(node, file.clone(), item, reason)? {
        let msg = format!("cannot record `verifies` tie `{node}` -> `{file}`: {fallen}");
        out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
    }
    Ok(())
}

/// Layer 1 (`oracle`) of `deliver.verify`.
pub(crate) struct OracleLayer {
    facts: LayerFacts,
}

impl OracleLayer {
    pub(crate) fn new() -> Self {
        let mut facts = LayerFacts::new(ORACLE_LAYER);
        facts.tier = Some(Tier::STANDARD);
        facts.room = 1;
        let verifies = BTreeSet::from([TieRole::VERIFIES]);
        facts.rows.reads = BTreeSet::from([TieRole::VERIFIES, TieRole::code(CodeRole::CARRIES)]);
        facts.rows.writes.clone_from(&verifies);
        facts.rows.judges.clone_from(&verifies);
        facts.rows.states = verifies;
        Self { facts }
    }
}

/// Covered `std.restrict` node keys in `design` (even before `carries` ties exist).
fn covered_restrict_nodes(
    design: &Design,
    deliv: Option<&fair_lang::Deliverable>,
) -> BTreeSet<NodeKey> {
    let mut out = BTreeSet::new();
    for r in design.derived_restrictions() {
        let Some(key) = r.key else {
            continue;
        };
        if let Some(verify_d) = deliv
            && !design
                .part(&PartKey::Section(key))
                .is_some_and(|part| design.holds_part(verify_d, part))
        {
            continue;
        }
        out.insert(key);
    }
    out
}

/// Unit key for the `vectors.jsonl` oracle suite.
pub(crate) fn vectors_unit_key() -> UnitKey {
    fair_base::fixed!(UnitKey, "vectors")
}

/// Unit key for the `negative.jsonl` oracle suite.
pub(crate) fn negative_unit_key() -> UnitKey {
    fair_base::fixed!(UnitKey, "negative")
}

/// Unit key for the `boundaries.tsv` oracle suite.
pub(crate) fn boundaries_unit_key() -> UnitKey {
    fair_base::fixed!(UnitKey, "boundaries")
}

/// Unit key for the deterministically generated `obligations.jsonl` manifest.
pub(crate) fn obligations_unit_key() -> UnitKey {
    fair_base::fixed!(UnitKey, "obligations")
}

impl Layer for OracleLayer {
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

        if shape.vectors_path.is_some() || !derived.vectors.is_empty() {
            let u = units.unit(vectors_unit_key());
            let mut seed_nodes = Vec::new();
            let mut seed_folders = Vec::new();
            for spec in shape.vectors.iter().chain(&derived.vectors) {
                if let Some(node) = resolve_node_ref(design, &spec.node) {
                    seed_nodes.push(node);
                }
                if let Ok(folder) = design.folder(&spec.folder) {
                    seed_folders.push(folder);
                }
            }
            for node in transitive_folder_nodes(design, seed_nodes, seed_folders) {
                u.read(PartKey::Section(node), PartRead::Content);
            }
            u.write(RepoEntry::File(shape.file_path(VECTORS_FILE)));
        }

        if shape.negative_path.is_some() || !derived.negatives.is_empty() {
            let u = units.unit(negative_unit_key());
            let seed_nodes = shape
                .negatives
                .iter()
                .chain(&derived.negatives)
                .filter_map(|spec| resolve_node_ref(design, &spec.node));
            for node in transitive_folder_nodes(design, seed_nodes, std::iter::empty()) {
                u.read(PartKey::Section(node), PartRead::Content);
            }
            u.write(RepoEntry::File(shape.file_path(NEGATIVE_FILE)));
        }

        let derived_bounds =
            derived_boundaries_for(design, deliv, |key| carried_symbols_in(over, key));
        let restrict_nodes = covered_restrict_nodes(design, deliv);
        if shape.boundaries_path.is_some()
            || !derived_bounds.is_empty()
            || !restrict_nodes.is_empty()
        {
            let u = units.unit(boundaries_unit_key());
            let mut bound_nodes = restrict_nodes;
            for rule in shape.boundaries.iter().chain(&derived_bounds) {
                if let Some(node) = resolve_node_ref(design, &rule.node) {
                    bound_nodes.insert(node);
                }
            }
            for node in bound_nodes {
                u.read(PartKey::Section(node), PartRead::Content);
            }
            u.write(RepoEntry::File(shape.file_path(BOUNDARIES_FILE)));
        }

        if shape.obligations_path.is_some() || !derived.obligations.is_empty() {
            let u = units.unit(obligations_unit_key());
            let seed_nodes = derived
                .obligations
                .iter()
                .filter_map(|ob| ob.key.or_else(|| resolve_node_ref(design, &ob.node)));
            for node in transitive_folder_nodes(design, seed_nodes, std::iter::empty()) {
                u.read(PartKey::Section(node), PartRead::Content);
            }
            u.write(RepoEntry::File(shape.file_path(OBLIGATIONS_FILE)));
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, VerifyShape> {
        match direction {
            Direction::Carry => Steps::transform(&ORACLE_CARRY),
            Direction::Back => Steps::judgement(),
            Direction::Import | Direction::Finish => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, VerifyShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        if !task.facts().direction.is_back() {
            return Ok(brief);
        }

        let over = task.over();
        let design = over.design();
        let shape = task.shape();
        let mut body = format!(
            "A person edited verification oracle files under `{}`.\n\
             Carry those behavioral changes upward into the `.fair` design files under `design/`.\n\
             Keep edits faithful to the updated expected outputs, negative cases, boundaries, or traces, \
             and do not break untouched cases.\n\n",
            shape.folder
        );

        let edited: Vec<&RepoPath> = task
            .facts()
            .edits
            .iter()
            .map(fair_layer::HandEdit::path)
            .collect();
        if !edited.is_empty() {
            body.push_str("Edited verification files:\n");
            for path in edited {
                let _ = writeln!(body, "- `{path}`");
            }
            body.push('\n');
        }

        let mut tied_nodes: Vec<(NodeKey, String)> = Vec::new();
        for row in over.rows_of(TieRole::VERIFIES)? {
            let Some(node) = row.tie().node() else {
                continue;
            };
            let label = design
                .label(node)
                .map_or_else(|| node.to_string(), ToString::to_string);
            tied_nodes.push((node, label));
        }
        tied_nodes.sort();
        tied_nodes.dedup();
        if !tied_nodes.is_empty() {
            body.push_str("Design nodes tied via `verifies` rows:\n");
            for (node, label) in tied_nodes {
                let _ = writeln!(body, "- `{label}` (`{node}`)");
            }
            body.push('\n');
        }

        brief.push(CitedText::<FindingCites>::text(CitedText::new(), &body));
        Ok(brief)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, VerifyShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !task.facts().direction.is_back() {
            return Ok(());
        }
        let over = task.over();
        let shape = task.shape();
        let design_dir = RepoDir::from(&fair_base::FolderPath::top());
        let offered_files = DesignFiles::read_from(offered.files(), &design_dir)?;
        let offered_design = Design::load(over.design().std(), offered_files);

        // 1. Ask the design's check of every covered machine in the offered design.
        for machine in &shape.machines {
            let name = &machine.spec.name;
            for found in breaks_at(over.design(), &offered_design, name) {
                let msg = back_disagreement_verdict(format!(
                    "updated `.fair` fails its check at machine `{name}`: {found}"
                ))
                .to_string();
                out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
            }
        }

        // 2. Re-evaluate vectors.jsonl from the offered tree against the offered design.
        let vectors_path = shape.file_path(VECTORS_FILE);
        if let Some(PlainText(text)) = offered
            .files()
            .read_as::<PlainText>(&vectors_path)?
            .present()
            .ok()
            .flatten()
        {
            match parse_vectors(&text) {
                Ok(specs) => {
                    for failure in check_vectors_against_design(&offered_design, &specs) {
                        let msg = back_disagreement_verdict(format!(
                            "updated `.fair` disagrees with `{VECTORS_FILE}`: {}",
                            failure.message
                        ))
                        .to_string();
                        out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
                    }
                }
                Err(fault) => {
                    let msg = back_disagreement_verdict(format!(
                        "`{VECTORS_FILE}` failed to parse during upward carry: {fault}"
                    ))
                    .to_string();
                    out.refuse(CitedText::<FindingCites>::text(CitedText::new(), &msg));
                }
            }
        }

        Ok(())
    }

    fn check(
        &self,
        over: &Over<'_>,
        shape: &VerifyShape,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        // 1. Deterministically generated suite freshness checks (`obligations.jsonl`,
        //    `vectors.jsonl`, `negative.jsonl`, `boundaries.tsv`) when present on disk.
        if let Some(derived) = &shape.derived {
            check_generated_suite_freshness(over, shape, derived, found)?;
        }

        if let Some(fault) = &shape.obligations_fault {
            emit_verdict(
                found,
                &obligation_verdict(format!("{OBLIGATIONS_FILE}: {fault}")),
            );
        }

        // 2. Concrete `.fair` vectors checked via fair-interp.
        if let Some(fault) = &shape.vectors_fault {
            emit_verdict(
                found,
                &VerifyVerdict::from_parts(
                    VerifyFinding::VectorMismatch,
                    format!("{VECTORS_FILE}: {fault}"),
                ),
            );
        } else {
            for failure in check_vectors_against_design(over.design(), &shape.vectors) {
                emit_verdict(found, &vector_failure_verdict(&failure));
            }
        }

        // 3. Declarative negative specs syntax check.
        if let Some(fault) = &shape.negatives_fault {
            emit_verdict(
                found,
                &VerifyVerdict::from_parts(
                    VerifyFinding::Stale,
                    format!("{NEGATIVE_FILE}: {fault}"),
                ),
            );
        }

        // 4. Cross-deliverable call and dependency boundaries checked via fair-code.
        if let Some(fault) = &shape.boundaries_fault {
            emit_verdict(
                found,
                &VerifyVerdict::from_parts(
                    VerifyFinding::BoundaryViolation,
                    format!("{BOUNDARIES_FILE}: {fault}"),
                ),
            );
        } else if !shape.boundaries.is_empty() {
            for verdict in check_boundaries(over.files(), over.reading(), &shape.boundaries)? {
                emit_verdict(found, &verdict);
            }
        }

        // 5. Surface, opacity, and production-code hygiene across covered code deliverables.
        if !shape.ephemeral {
            check_covered_code_surface_and_hygiene(over, shape, found)?;
        }

        // 6. `verifies` tie completeness, and rows no check of the tree holds.
        check_verifies_ties(over, shape, found)?;
        check_unheld_ties(over, shape, found)?;

        Ok(())
    }

    /// Each code deliverable no `deliver.verify` covers, which no verify deliverable's check
    /// states, since none reaches it, and each verify that still sets the retired `rust_tests`.
    fn check_design(&self, design: &Design) -> Vec<StatedFinding<FindingCites>> {
        let mut found = unverified_crates(design);
        found.extend(retired_rust_tests(design));
        found
    }
}

impl RunsTasks<VerifyShape> for OracleLayer {
    /// Emits `Token::Oracle` for pre-`bodies` oracle suites (`vectors`, `negative`,
    /// `obligations`) so `deliver.code` `bodies` tasks wait for fresh specifications, while
    /// ordering `boundaries` after `bodies` (`Token::Part`) so `std.restrict` symbol rules see
    /// the freshly landed `carries` ties on the same pass.
    fn order(
        &self,
        over: &Over<'_>,
        _: &VerifyShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let mut out = BTreeMap::new();
        let all_covered_oracle: BTreeSet<Token> = over
            .nodes()
            .filter_map(fair_lang::Part::as_node)
            .map(|node| Token::Oracle(PartKey::Section(node.key)))
            .collect();
        let all_covered_parts: BTreeSet<Token> = over
            .nodes()
            .filter_map(fair_lang::Part::as_node)
            .map(|node| Token::Part(PartKey::Section(node.key)))
            .collect();
        let boundaries_key = boundaries_unit_key();
        for unit in facts.units {
            if unit == &boundaries_key {
                if !all_covered_parts.is_empty() {
                    out.insert(
                        unit.clone(),
                        Reads {
                            gives: BTreeSet::new(),
                            needs: all_covered_parts.clone(),
                        },
                    );
                }
                continue;
            }
            if !all_covered_oracle.is_empty() {
                out.insert(
                    unit.clone(),
                    Reads {
                        gives: all_covered_oracle.clone(),
                        needs: BTreeSet::new(),
                    },
                );
            }
        }
        Ok(out)
    }
}

/// Checks `.fair` visibility/opacity and production hygiene for every `deliver.code`
/// deliverable whose nodes are covered by this `deliver.verify`.
fn check_covered_code_surface_and_hygiene(
    over: &Over<'_>,
    shape: &VerifyShape,
    found: &mut Findings,
) -> Result<(), LayerError> {
    let design = over.design();
    let model_deliverable = over.deliverable();

    let mut code_dirs: Vec<RepoDir> = Vec::new();
    let mut covered_nodes: BTreeSet<NodeKey> = BTreeSet::new();
    for part in design.parts() {
        let Some(node) = part.as_node() else {
            continue;
        };
        if design.holds_part(model_deliverable, part) {
            covered_nodes.insert(node.key);
        }
    }
    for deliv in design.deliverables().iter() {
        if deliv.kind != fair_base::fixed!(fair_lang::KindName, "code") {
            continue;
        }
        let RepoEntry::Dir(dir) = deliv.entry() else {
            continue;
        };
        let overlaps = design.parts().iter().any(|part| {
            design.holds_part(deliv, part) && design.holds_part(model_deliverable, part)
        });
        if overlaps {
            code_dirs.push(dir);
        }
    }
    if code_dirs.is_empty() {
        return Ok(());
    }

    let mut carried_items: Vec<(NodeKey, RepoPath, ItemKey)> = Vec::new();
    for node in covered_nodes {
        for (path, row) in over.code_rows(node)? {
            if row.tie().role() != TieRole::code(CodeRole::CARRIES) {
                continue;
            }
            if let Some(item) = row.item()
                && let Some(key) = item.key()
            {
                carried_items.push((node, path.clone(), key));
            }
        }
    }

    for verdict in check_surface_and_opacity(design, over.reading(), &code_dirs, &carried_items)? {
        emit_verdict(found, &verdict);
    }
    for verdict in check_consumer_surface(over.files(), over.reading(), &code_dirs)? {
        emit_verdict(found, &verdict);
    }
    if !shape.boundaries.is_empty()
        || !shape.vectors.is_empty()
        || !shape.negatives.is_empty()
        || !shape.obligations.is_empty()
    {
        for verdict in check_prod_hygiene(over.reading(), &code_dirs)? {
            emit_verdict(found, &verdict);
        }
    }
    Ok(())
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
    let obligations = shape.file_path(OBLIGATIONS_FILE);
    let negatives = shape.file_path(NEGATIVE_FILE);
    let hooks = shape.folder.below(&fair_base::fixed!(RepoDir, "hooks"));
    let mut unheld: BTreeMap<(NodeKey, RepoPath), &str> = BTreeMap::new();
    for row in over.rows_of(TieRole::VERIFIES)? {
        let (None, Some(node), Some(path)) = (row.fallen(), row.tie().node(), row.path()) else {
            continue;
        };
        let why = if *path == obligations {
            Some("that file lists what is asked and is no check")
        } else if hooks.holds(path).is_some() {
            Some("no check runs a hook")
        } else if *path == negatives {
            let item = row.tie().item().map(ToString::to_string);
            (shape.negatives.iter())
                .find(|spec| item.as_deref() == Some(spec.id.as_str()))
                .filter(|spec| !of_no_statement(&spec.id))
                .map(|_| "no check runs the negative of a statement")
        } else {
            None
        };
        if let Some(why) = why {
            unheld.insert((node, path.clone()), why);
        }
    }
    for ((node, path), why) in unheld {
        let shown = over.design().shown(node);
        emit_verdict(
            found,
            &unheld_tie_verdict(format!(
                "the `verifies` row of `{shown}` to `{path}` claims a check of it, and {why}: remove the row"
            ))
            .with_subject(format!("unheld_tie:{node}:{path}")),
        );
    }
    Ok(())
}

/// Checks `verifies` tie rows for dangling targets and uncovered verification items, a negative
/// only where it is of no statement, since the oracle stage ties no other.
fn check_verifies_ties(
    over: &Over<'_>,
    shape: &VerifyShape,
    found: &mut Findings,
) -> Result<(), LayerError> {
    let design = over.design();
    let mut tied_nodes: BTreeSet<NodeKey> = BTreeSet::new();
    let mut saw_verifies = false;
    for row in over.rows_of(TieRole::VERIFIES)? {
        saw_verifies = true;
        if let Some(fallen) = row.fallen() {
            let node_str = row
                .tie()
                .node()
                .map_or_else(|| ".".to_owned(), |n| n.to_string());
            let target_str = row
                .tie()
                .file()
                .map_or_else(|| ".".to_owned(), |f| f.path.to_string());
            emit_verdict(
                found,
                &verify_dangling_verdict(format!(
                    "dangling `verifies` tie `{node_str}` -> `{target_str}`: {fallen}"
                ))
                .with_subject(format!("dangling:{node_str}:{target_str}")),
            );
        } else if let Some(node) = row.tie().node() {
            tied_nodes.insert(node);
        }
    }

    let enforce_coverage = !shape.ephemeral
        && (saw_verifies
            || !shape.vectors.is_empty()
            || !shape.negatives.is_empty()
            || !shape.boundaries.is_empty()
            || !shape.obligations.is_empty());
    if !enforce_coverage {
        return Ok(());
    }
    for spec in &shape.vectors {
        if let Some(node) = resolve_node_ref(design, &spec.node)
            && !tied_nodes.contains(&node)
        {
            emit_verdict(
                found,
                &verify_uncovered_verdict(format!(
                    "vector `{}` (`{}`) has no `verifies` tie row",
                    spec.id, spec.node
                ))
                .with_subject(format!("uncovered:vector:{}", spec.id)),
            );
        }
    }
    for spec in &shape.negatives {
        if let Some(node) = resolve_node_ref(design, &spec.node)
            && !tied_nodes.contains(&node)
            && of_no_statement(&spec.id)
        {
            emit_verdict(
                found,
                &verify_uncovered_verdict(format!(
                    "negative case `{}` (`{}`) has no `verifies` tie row",
                    spec.id, spec.node
                ))
                .with_subject(format!("uncovered:negative:{}", spec.id)),
            );
        }
    }
    for rule in &shape.boundaries {
        if let Some(node) = resolve_node_ref(design, &rule.node)
            && !tied_nodes.contains(&node)
        {
            emit_verdict(
                found,
                &verify_uncovered_verdict(format!(
                    "boundary rule `{}` (`{}`) has no `verifies` tie row",
                    rule.id, rule.node
                ))
                .with_subject(format!("uncovered:boundary:{}", rule.id)),
            );
        }
    }
    Ok(())
}

fn carried_symbols_in(over: &Over<'_>, key: NodeKey) -> Vec<String> {
    over.code_rows(key).map_or_else(
        |_| Vec::new(),
        |rows| {
            rows.into_iter()
                .filter(|(_, row)| row.tie().role() == TieRole::code(CodeRole::CARRIES))
                .filter_map(|(_, row)| row.tie().item().map(ToString::to_string))
                .collect()
        },
    )
}

fn check_generated_suite_freshness(
    over: &Over<'_>,
    shape: &VerifyShape,
    derived: &DerivedSuites,
    found: &mut Findings,
) -> Result<(), LayerError> {
    let design = over.design();
    let deliv = Some(over.deliverable());
    let checks = [
        (OBLIGATIONS_FILE, format_obligations(&derived.obligations)),
        (VECTORS_FILE, format_vectors(&derived.vectors)),
        (NEGATIVE_FILE, format_negatives(&derived.negatives)),
        (
            BOUNDARIES_FILE,
            format_boundaries(&derived_boundaries_for(design, deliv, |key| {
                carried_symbols_in(over, key)
            })),
        ),
    ];
    for (file_name, expected) in checks {
        let path = shape.file_path(file_name);
        if let Some(PlainText(actual)) = over
            .files()
            .read_as::<PlainText>(&path)?
            .present()
            .ok()
            .flatten()
            && actual != expected
        {
            emit_verdict(
                found,
                &VerifyVerdict::from_parts(
                    VerifyFinding::Stale,
                    format!(
                        "checked-in `{path}` has drifted from what the design derives; run `fairbanks design write-suites DIR OUT`"
                    ),
                )
                .with_subject(format!("stale:{path}")),
            );
        }
    }
    Ok(())
}

/// Each finding the design's check of the machine `name`, and of what it reads, fails on in
/// `offered` and not in `before`.
fn breaks_at(before: &Design, offered: &Design, name: &NodePath) -> Vec<String> {
    let mut found = failing_at(offered, name);
    if !found.is_empty() {
        let had = failing_at(before, name);
        found.retain(|key, _| !had.contains_key(key));
    }
    found.into_values().collect()
}

/// Each finding the design's check of the machine `name` of `design`, and of what it reads, fails
/// on, by its key with no line.
fn failing_at(design: &Design, name: &NodePath) -> BTreeMap<FindingKey, String> {
    let Ok(scoped) = design.check_on(name, Vec::new()).scope(name) else {
        return BTreeMap::new();
    };
    (scoped.findings.iter())
        .filter(|found| found.severity().fails())
        .map(|found| (found.key().without_line(), found.unplaced()))
        .collect()
}

struct VerdictKey<'a>(&'a str);

impl Word for VerdictKey<'_> {
    fn word(&self) -> impl fmt::Display + '_ {
        self.0
    }
}

/// Builds a [`RowKey`] for a verification finding subject key.
pub(crate) fn verdict_row_key(key: &str) -> RowKey {
    RowKey::of(&VerdictKey(key))
}

/// Emits a verdict at the deliverable's own location, keyed by its per-violation subject when set
/// so distinct violations under the same code do not collapse onto a single `whole` row.
pub(crate) fn emit_verdict(found: &mut Findings, verdict: &VerifyVerdict) {
    let text = verdict.to_string();
    match verdict.subject() {
        Some(key) => found.finding_on(
            verdict.finding.declared(),
            StatedSubject::row(verdict_row_key(key)),
            fair_base::said!(text.as_str()),
        ),
        None => found.finding(verdict.finding.declared(), fair_base::said!(text.as_str())),
    }
}

/// Returns the oracle layer's name (`oracle`).
#[must_use]
pub(crate) fn oracle_layer_name() -> LayerName {
    ORACLE_LAYER
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::door::{door, door_with, machine_of};

    #[test]
    fn a_change_that_leaves_a_machine_no_way_on_is_refused_with_what_the_check_finds() {
        let name = machine_of(&door()).name;
        let stuck = door_with(" terminal locked", "");
        let found = breaks_at(&door(), &stuck, &name);
        assert!(
            matches!(found.as_slice(), [one] if one.contains("locked")),
            "{found:?}"
        );
        // What failed before the change is no fault of it.
        assert_eq!(breaks_at(&stuck, &stuck, &name), Vec::<String>::new());
        assert_eq!(breaks_at(&stuck, &door(), &name), Vec::<String>::new());
    }
}
