//! The module map, a crate's first layer: it places each node of the
//! crate's scope that a module carries in a file of the crate, or marks
//! nodes no file in the crate carries as `none`. Where a node lives is the
//! ties table's file rows, role `places`, so the layer writes no file: a
//! unit is one node, the layer judges `places` rows, and its worker states
//! `places` and `none` rows with its result. A node is placed by any file
//! row of it in the crate, whatever its role, which [`Crate::placed_in`]
//! reads.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

use fair_base::{FindingKind, InDeliverable, NodeKey, PartKey, Tier};
use fair_lang::{Part, PartKind};
use fair_layer::{
    Accepting, AtLanding, BriefText, Direction, Joins, LandOver, Layer, LayerError, LayerFacts,
    Noted, Offered, OrderFacts, Over, PartRead, Reads, ResultWakes, RowAt, RowHead, RowKind,
    RunsTasks, Seen, Steps, TaskOver, TaskWhy, Token, UnitKey, Units, Writing, WrittenOver,
};
use fair_ties::{CodeRole, TieRole};

use crate::krate::{CodeUnit, Crate, CrateOf};
use crate::parts;
use crate::stages::CodeLayer;

/// The row of a node of a crate's scope that a module carries and no file row of the crate places, which the module map works out again at each recheck, so a row that places the node closes it.
pub(crate) static UNREALIZED: RowKind = RowKind {
    head: fair_base::fixed!(RowHead, "unrealized"),
    rechecked: true,
    land_opens: true,
    joins: Joins::Never,
    written_over: WrittenOver::Never,
    worker_judges: true,
    reviewer_closes: true,
    seen: Seen::ByPlace,
};

/// What a map task's brief says of the answer.
const ANSWER: &str = "\nStage rows with the `ties` tool before submitting. For each node this crate carries, a row of role `places` whose `file` is the path under the crate's folder, such as `src/jobs.rs`, and no item (omit `reason` on `places` rows). Place a node in the Rust module that carries out its operational behavior, or most plausibly would. Organize `src/` into cohesive single-responsibility Rust modules (aim for roughly 150-450 lines per implemented module): group tightly coupled operations, helper types, and constants with the core type or interface they operate on, and split distinct subsystems (such as core value types, errors, parsing/serialization, resolution/queries, mutation/editing, or distinct algorithms) into separate sibling modules rather than packing unrelated heavy subsystems into one large file or creating one file per function. Use the declaration, op, and rule counts in the type-reference graph above to gauge module weight, and inspect `Cargo.toml` and existing `tests/` if present. A new file goes under `src/`, and a file under a folder of `src/` needs its parent module, such as `src/calls.rs` or `src/calls/mod.rs` for `src/calls/gather.rs`, among the crate's files or the files you place nodes in. State machines (`machine`), top-level `rule`s, and private top-level helpers (`fn`, and in crates with a `pub` boundary, private `record`, `enum`, `type`, `const`, `effect` helpers) govern the modules carrying the declarations that reference or are read by them automatically, so they do not need standalone placement. If a private or abstract node is not carried in this crate (such as a node already carried by another crate outside this folder), state a row of role `none` with no place and a brief reason instead. Owned `pub` records, enums, interfaces, ops, functions, and constants must be placed in a source file and may not be tied `none`. Write no file: the skeleton and the bodies write what the rows name after you.\n";

/// The module map layer of a crate: planned, a standard worker, no layer upstream, one tile for the whole crate, since its files are one decision; its units read the rows of every code role and `none`, it judges `places` rows, writes `none` rows, and its worker states both; a row it states wakes the units that read the node as decided.
pub(crate) struct ModuleMap {
    facts: LayerFacts,
}

impl ModuleMap {
    /// The layer `module_map`.
    pub(crate) fn new() -> ModuleMap {
        let mut facts = LayerFacts::new(CodeLayer::ModuleMap.name());
        let places = TieRole::code(CodeRole::PLACES);
        facts.tier = Some(Tier::STANDARD);
        facts.rows.reads = [
            TieRole::code(CodeRole::CARRIES),
            places,
            TieRole::code(CodeRole::TESTS),
            TieRole::NONE,
        ]
        .into();
        facts.rows.judges = BTreeSet::from([places]);
        facts.rows.writes = BTreeSet::from([TieRole::NONE]);
        facts.rows.states = BTreeSet::from([places, TieRole::NONE]);
        facts.result_wakes = ResultWakes::UnlessStanding;
        facts.rows_wake_as = TaskWhy::Decided;
        ModuleMap { facts }
    }
}

/// The nodes of a task's stale units.
fn stale_nodes(task: &TaskOver<'_, Crate>) -> Vec<NodeKey> {
    (task.facts().stale.iter())
        .filter_map(|key| match task.shape().unit(key) {
            Some(CodeUnit::Node(node)) => Some(*node),
            Some(CodeUnit::Module(_) | CodeUnit::Manifest) | None => None,
        })
        .collect()
}

/// What one carry or carry-back result adds or removes for `module_map` acceptance.
#[derive(Default)]
struct StatedPlacement {
    added: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    removed: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    added_none: BTreeSet<NodeKey>,
    removed_none: BTreeSet<NodeKey>,
    refused_nodes: BTreeSet<NodeKey>,
}

impl StatedPlacement {
    /// Refuses the result when any stale node is left neither placed in a file nor tied `none`.
    fn refuse_unplaced(
        &self,
        task: &TaskOver<'_, Crate>,
        nodes: &[NodeKey],
        out: &mut Writing<'_, Accepting>,
    ) {
        let krate = task.shape();
        let unplaced: Vec<NodeKey> = nodes
            .iter()
            .copied()
            .filter(|node| !self.refused_nodes.contains(node))
            .filter(|node| {
                let drop = self.removed.get(node);
                let kept = krate
                    .placed_in(*node)
                    .any(|file| !drop.is_some_and(|gone| gone.contains(file)));
                let placed_now = self.added.get(node).is_some_and(|files| !files.is_empty());
                let kept_none = krate.is_tied_none(*node) && !self.removed_none.contains(node);
                let none_now = self.added_none.contains(node);
                !kept && !placed_now && !kept_none && !none_now
            })
            .collect();
        if !unplaced.is_empty() {
            let design = task.over().design();
            let names: Vec<String> = unplaced
                .iter()
                .map(|node| node_shown(design, *node))
                .collect();
            out.refuse(fair_base::CitedText::from(&format!(
                "Your result leaves {} unplaced; state a `places` row (or a `none` row with a reason when no file in this crate carries it) for each unplaced node your brief lists.",
                names.join(", ")
            )));
        }
    }

    /// Refuses each `none` row the result adds of a node it leaves placed in a file of the crate, the files it placed the node in before and does not remove or places it in now: a node is placed or answered `none`, never both.
    fn refuse_placed_none(
        &mut self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) {
        let krate = task.shape();
        for row in offered.stated() {
            let Some(node) =
                (row.node()).filter(|node| !row.removes() && self.added_none.contains(node))
            else {
                continue;
            };
            let drop = self.removed.get(&node);
            let file = (krate.placed_in(node))
                .find(|file| !drop.is_some_and(|gone| gone.contains(*file)))
                .or_else(|| self.added.get(&node).and_then(|files| files.first()));
            let Some(file) = file else {
                continue;
            };
            self.added_none.remove(&node);
            self.refused_nodes.insert(node);
            out.refuse_row(
                row,
                fair_base::CitedText::from(&format!(
                    "The row {} answers `none` for {}, which your result leaves placed in `{file}`; state its `places` row or its `none` row, not both.",
                    fair_base::Word::word(row.tie()),
                    node_shown(task.over().design(), node),
                )),
            );
        }
    }
}

/// Refusal reason when a worker tries to tie an owned public API declaration as `none`
/// while no other deliverable already carries it.
fn refuse_pub_none_tie(
    over: &Over<'_>,
    node: NodeKey,
    row_word: &str,
) -> Result<Option<String>, LayerError> {
    if !over.holds_node(node) || !over.design().must_be_carried_in_code(node) {
        return Ok(None);
    }
    let own_key = over.deliverable().key;
    let carried_elsewhere = over.code_rows(node)?.any(|(_, other)| {
        other.tie().role() == TieRole::code(CodeRole::CARRIES)
            && other
                .tie()
                .file()
                .is_some_and(|file| file.deliverable != own_key)
    });
    if carried_elsewhere {
        return Ok(None);
    }
    Ok(Some(format!(
        "The row {row_word} ties owned public API node {} as `none`, which is not allowed: place it in a Rust source file of this crate, or make it private in the design if it is a spec-only helper.",
        node_shown(over.design(), node)
    )))
}

/// How the module map names `node`: its cited name, plus its written label and file location when it has no path of its own.
fn node_shown(design: &fair_lang::Design, node: NodeKey) -> String {
    let cited = design.shown(node).cited();
    match design.label(node) {
        Some(label) if label.path().is_none() => {
            match design
                .part(&PartKey::Section(node))
                .map(fair_lang::Part::at)
            {
                Some(at) => format!("`{cited}` ({label} at {at})"),
                None => format!("`{cited}` ({label})"),
            }
        }
        _ => format!("`{cited}`"),
    }
}

impl Layer for ModuleMap {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        Crate::of(over, own)
    }

    /// One unit per node a module carries, which reads the node's presence once placed or tied `none`, or its content while undecided, writes no file, and stands as found where the crate already holds source files on disk.
    fn units(&self, _: &Over<'_>, krate: &Crate, units: &mut Units) {
        for (key, node) in krate.carried_nodes() {
            let how = if krate.placed_in(node).next().is_some() || krate.is_tied_none(node) {
                PartRead::Presence
            } else {
                PartRead::Content
            };
            let unit = units.unit(key);
            unit.read(PartKey::Section(node), how);
            krate.mark_found(unit);
        }
    }

    /// A worker's judgement in a carry and in a carry back.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        match direction {
            Direction::Carry | Direction::Back => Steps::judgement(),
            Direction::Import | Direction::Finish => Steps::none(),
        }
    }

    /// The nodes to place, each with the files it is placed in now, the crate's files, and the rows that answer.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        let (over, krate) = (task.over(), task.shape());
        let design = over.design();
        let mut body = format!(
            "You place design nodes in the files of {}.\n\nThe nodes to place:\n",
            krate.shown()
        );
        for node in stale_nodes(task) {
            let files: Vec<String> = krate.placed_in(node).map(|f| format!("`{f}`")).collect();
            let now = if !files.is_empty() {
                format!("placed in {}", files.join(", "))
            } else if krate.is_tied_none(node) {
                "tied `none` (no code in this crate)".to_owned()
            } else {
                "placed nowhere yet".to_owned()
            };
            let _ = writeln!(body, "- {}, {now}", node_shown(design, node));
        }
        body.push_str("\nThe crate's files and the nodes placed in each:\n");
        for (_, file) in krate.modules() {
            let placed: Vec<String> = (krate.placed_at(file))
                .map(|(_, node)| node_shown(design, node))
                .collect();
            let _ = writeln!(body, "- `{file}`: {}", placed.join(", "));
        }
        if task.facts().direction == Direction::Back {
            body.push_str("\nA person edited the rows that place these nodes. Keep each row the edit made, and add a row only for a node the edit left with none.\n");
        } else {
            push_type_reference_graph(over, krate, &mut body);
            krate.push_context(over, &mut body);
        }
        body.push_str(ANSWER);
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&body));
        Ok(brief)
    }

    /// Refuses each row its worker stated of a node that is none of the task's units, or that places a node in a file that is not a Rust source of the crate, or in a file no `mod` line could declare because none of [`Crate::declared_by`] is among the crate's modules or the files the result places, and refuses a carry or carry-back result that leaves any stale node neither placed nor tied `none`.
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        let nodes = stale_nodes(task);
        let krate = task.shape();
        let mut stated = StatedPlacement::default();
        for row in offered.stated() {
            if row.node().is_some_and(|node| !nodes.contains(&node)) {
                out.refuse_row(
                    row,
                    fair_base::CitedText::from(&format!(
                        "The row {} places a node your task does not place; state rows of the nodes your brief lists only.",
                        fair_base::Word::word(row.tie())
                    )),
                );
                continue;
            }
            if row.tie().role() == TieRole::NONE {
                if let Some(node) = row.node() {
                    if row.removes() {
                        stated.removed_none.insert(node);
                    } else if let Some(reason) = refuse_pub_none_tie(
                        task.over(),
                        node,
                        &fair_base::Word::word(row.tie()).to_string(),
                    )? {
                        stated.refused_nodes.insert(node);
                        out.refuse_row(row, fair_base::CitedText::from(&reason));
                    } else {
                        stated.added_none.insert(node);
                    }
                }
                continue;
            }
            if !row.removes()
                && let Some(file) = row.tie().file()
                && !krate.is_source(&file.path)
            {
                if let Some(node) = row.node() {
                    stated.refused_nodes.insert(node);
                }
                out.refuse_row(
                    row,
                    fair_base::CitedText::from(&format!(
                        "The row {} names `{}`, which is no Rust source file of the crate; place nodes in Rust source files only.",
                        fair_base::Word::word(row.tie()),
                        file.path
                    )),
                );
                continue;
            }
            if let (Some(node), Some(file)) = (row.node(), row.tie().file()) {
                if row.removes() {
                    stated
                        .removed
                        .entry(node)
                        .or_default()
                        .insert(file.path.clone());
                } else {
                    stated
                        .added
                        .entry(node)
                        .or_default()
                        .insert(file.path.clone());
                }
            }
        }
        let placing: BTreeSet<&InDeliverable> = stated.added.values().flatten().collect();
        for row in offered.stated() {
            if row.removes() {
                continue;
            }
            let (Some(node), Some(file)) = (row.node(), row.tie().file()) else {
                continue;
            };
            if stated
                .added
                .get(&node)
                .is_some_and(|files| files.contains(&file.path))
                && krate.orphaned(&file.path, &placing)
            {
                out.refuse_row(
                    row,
                    fair_base::CitedText::new()
                        .text(&format!(
                            "The row {} places a node in ",
                            fair_base::Word::word(row.tie())
                        ))
                        .cite(fair_base::Cited::from(krate.path(&file.path)))
                        .text(", which no `mod` line could declare: place a node in its parent module too, or in a file the crate holds."),
                );
            }
        }
        stated.refuse_placed_none(task, offered, out);
        if task.facts().direction.carries_changes() {
            stated.refuse_unplaced(task, &nodes, out);
        }
        Ok(())
    }

    /// Counts every tasked placement unit and every node placed in a file written by the land as carried against the landed ties, so adding `carries` rows in `bodies` does not stale `module_map`.
    fn at_land(
        &self,
        land: &LandOver<'_, Crate>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let krate = land.shape();
        let mut carried = BTreeSet::new();
        for key in land.facts().tasked {
            if matches!(krate.unit(key), Some(CodeUnit::Node(_))) && carried.insert(key.clone()) {
                out.count_carried(key.clone());
            }
        }
        for path in land.facts().written {
            let Some(file) = krate
                .file_of(path)
                .or_else(|| InDeliverable::within(krate.tree(), path))
            else {
                continue;
            };
            for (key, _) in krate.placed_at(&file) {
                if carried.insert(key.clone()) {
                    out.count_carried(key);
                }
            }
        }
        Ok(())
    }

    /// An `unrealized` row of each node a module carries that no file row of the crate places and no `none` row answers.
    fn noted(&self, over: &Over<'_>, krate: &Crate) -> Result<Vec<Noted>, LayerError> {
        let design = over.design();
        let open = (krate.carried_nodes()).filter(|(_, node)| {
            krate.placed_in(*node).next().is_none() && !krate.is_tied_none(*node)
        });
        Ok(open
            .map(|(_, node)| {
                let text = fair_base::said!(&format!(
                    "No file of {} places {}, so no code carries it yet.",
                    krate.shown(),
                    node_shown(design, node)
                ));
                Noted::new(
                    &UNREALIZED,
                    RowAt::Node(node),
                    FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED),
                    text,
                )
            })
            .collect())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Crate>> {
        Some(self)
    }
}

impl RunsTasks<Crate> for ModuleMap {
    /// Emits `Token::Skeleton` (so test-first `deliver.verify` waits for `module_map` and the
    /// `skeleton` tasks it grows during a cold-start rebuild) and `Token::Part` (so downstream
    /// crates' `bodies` tasks wait while this crate is still placing nodes).
    fn order(
        &self,
        over: &Over<'_>,
        _: &Crate,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let key = PartKey::Section(over.deliverable().key);
        let gives = BTreeSet::from([Token::Skeleton(key.clone()), Token::Part(key)]);
        Ok(facts
            .units
            .iter()
            .map(|unit| {
                (
                    unit.clone(),
                    Reads {
                        gives: gives.clone(),
                        needs: BTreeSet::new(),
                    },
                )
            })
            .collect())
    }
}

/// Whether `kind` is a core type declaration (`record`, `enum`, `type`, or `interface`) that owns
/// operations, functions, and constants referencing it.
const fn is_type_decl(kind: PartKind) -> bool {
    matches!(
        kind,
        PartKind::Record | PartKind::Enum | PartKind::Type | PartKind::Interface
    )
}

/// Summary of one placed declaration in the `module_map` type-reference graph.
struct NodeGraphEntry {
    kind: String,
    ops: usize,
    rule_keys: BTreeSet<NodeKey>,
    refs: BTreeSet<String>,
}

/// Per-section map from displayed node name to its kind, weight, and referenced core types.
type SectionRefs = BTreeMap<String, NodeGraphEntry>;

/// Maximum declaration lines emitted in a `module_map` type-reference graph before summarizing overflow.
const TYPE_REF_GRAPH_MAX_ENTRIES: usize = 128;

/// Maximum byte budget for the `module_map` type-reference graph section.
const TYPE_REF_GRAPH_MAX_BYTES: usize = 8 * 1024;

/// Maps each placed node to the distinct top-level governing rule and machine keys that reference it.
fn count_external_rules(
    over: &Over<'_>,
    placed: &BTreeSet<NodeKey>,
) -> BTreeMap<NodeKey, BTreeSet<NodeKey>> {
    let design = over.design();
    let mut rules_by_node: BTreeMap<NodeKey, BTreeSet<NodeKey>> = BTreeMap::new();
    for part in over.nodes().filter_map(Part::as_node) {
        if part.parent.is_some() || !matches!(part.kind, PartKind::Rule | PartKind::Machine) {
            continue;
        }
        let mut touched: BTreeSet<NodeKey> = BTreeSet::new();
        for sub in design.under(part.key) {
            for target in design.reads_and_ancestors(sub) {
                if placed.contains(&target) {
                    touched.insert(target);
                }
            }
        }
        for target in touched {
            rules_by_node.entry(target).or_default().insert(part.key);
        }
    }
    rules_by_node
}

/// Computes op count, governing rule keys, and transitively referenced core types for `node`.
fn collect_node_graph_entry(
    design: &fair_lang::Design,
    node: NodeKey,
    part: &fair_lang::NodePart,
    external_rules: Option<&BTreeSet<NodeKey>>,
    type_decls: &BTreeSet<NodeKey>,
    private_helpers: &BTreeSet<NodeKey>,
) -> NodeGraphEntry {
    let mut ops = 0usize;
    let mut rule_keys = external_rules.cloned().unwrap_or_default();
    for sub in design.under(node) {
        if sub == node {
            continue;
        }
        if let Some(sub_part) = design.node(sub) {
            match sub_part.kind {
                PartKind::Op => ops += 1,
                PartKind::Rule | PartKind::Machine => {
                    rule_keys.insert(sub);
                }
                _ => {}
            }
        }
    }
    let mut refs = BTreeSet::new();
    let mut visited = BTreeSet::from([node]);
    let mut queue = VecDeque::from([node]);
    while let Some(cur) = queue.pop_front() {
        for sub in design.under(cur) {
            for target in design.reads_and_ancestors(sub) {
                if target != node && type_decls.contains(&target) {
                    refs.insert(design.shown(target).cited().to_string());
                }
                if private_helpers.contains(&target) && visited.insert(target) {
                    queue.push_back(target);
                }
            }
        }
    }
    NodeGraphEntry {
        kind: fair_base::Word::word(&part.kind).to_string(),
        ops,
        rule_keys,
        refs,
    }
}

/// Appends the crate's deterministic `.fair` type-reference graph (grouped by `section` when
/// sections exist) to a `module_map` brief so module layout follows type ownership instead of
/// flat alphabetical lists.
fn push_type_reference_graph(over: &Over<'_>, krate: &Crate, out: &mut String) {
    let design = over.design();
    let placed: BTreeSet<NodeKey> = krate.carried_nodes().map(|(_, node)| node).collect();
    if placed.is_empty() {
        return;
    }
    let type_decls: BTreeSet<NodeKey> = placed
        .iter()
        .copied()
        .filter(|&node| design.node(node).is_some_and(|p| is_type_decl(p.kind)))
        .collect();
    let private_helpers: BTreeSet<NodeKey> = over
        .nodes()
        .filter_map(Part::as_node)
        .filter(|node| parts::is_private_helper(node, design, krate.has_pub_boundary()))
        .map(|node| node.key)
        .collect();
    let sections: Vec<(NodeKey, String)> = over
        .nodes()
        .filter_map(Part::as_node)
        .filter(|node| node.kind == PartKind::Section)
        .map(|sec| (sec.key, design.shown(sec.key).cited().to_string()))
        .collect();
    let external_rules = count_external_rules(over, &placed);

    let mut grouped: BTreeMap<Option<String>, SectionRefs> = BTreeMap::new();
    let mut any_ref = false;
    for &node in &placed {
        let Some(part) = design.node(node) else {
            continue;
        };
        let entry = collect_node_graph_entry(
            design,
            node,
            part,
            external_rules.get(&node),
            &type_decls,
            &private_helpers,
        );
        if !entry.refs.is_empty() || entry.ops > 0 || !entry.rule_keys.is_empty() {
            any_ref = true;
        }
        let section = sections
            .iter()
            .find(|(sec_key, _)| part.in_group(&PartKey::Section(*sec_key)))
            .map(|(_, name)| name.clone());
        let shown = design.shown(node).cited().to_string();
        grouped.entry(section).or_default().insert(shown, entry);
    }

    let has_sections = grouped.keys().any(Option::is_some);
    if !any_ref && !has_sections {
        return;
    }

    render_type_reference_graph(
        &grouped,
        has_sections,
        TYPE_REF_GRAPH_MAX_ENTRIES,
        TYPE_REF_GRAPH_MAX_BYTES,
        out,
    );
}

/// Renders a deterministic, entry- and byte-bounded type-reference graph into `out`.
fn render_type_reference_graph(
    grouped: &BTreeMap<Option<String>, SectionRefs>,
    has_sections: bool,
    max_entries: usize,
    max_bytes: usize,
    out: &mut String,
) {
    let total_entries: usize = grouped.values().map(BTreeMap::len).sum();
    let mut block = String::from(
        "\nDesign type-reference graph (group functions, ops, and helper types with the core types they reference):\n",
    );
    let mut emitted = 0_usize;
    let mut capped = false;

    let mut groups: Vec<(Option<&str>, &SectionRefs)> = Vec::new();
    if has_sections {
        for (section, entries) in grouped {
            if let Some(name) = section {
                groups.push((Some(name.as_str()), entries));
            }
        }
        if let Some(top_entries) = grouped.get(&None) {
            groups.push((None, top_entries));
        }
    } else if let Some(top_entries) = grouped.get(&None) {
        groups.push((None, top_entries));
    }

    for (sec_header, entries) in groups {
        if capped {
            break;
        }
        let indent = if has_sections { "  " } else { "" };
        let header_line = if has_sections {
            let sec_ops: usize = entries.values().map(|e| e.ops).sum();
            let sec_rules = entries
                .values()
                .flat_map(|e| e.rule_keys.iter())
                .collect::<BTreeSet<_>>()
                .len();
            let weight = format_weight_summary(entries.len(), sec_ops, sec_rules);
            match sec_header {
                Some(name) => Some(format!("- Section `{name}` ({weight}):\n")),
                None => Some(format!("- Top-level ({weight}):\n")),
            }
        } else {
            None
        };
        let mut header_written = false;
        for (shown, entry) in entries {
            let meta = format_node_meta(&entry.kind, entry.ops, entry.rule_keys.len());
            let line = if entry.refs.is_empty() {
                format!("{indent}- `{shown}` ({meta})\n")
            } else {
                let listed: Vec<String> = entry.refs.iter().map(|r| format!("`{r}`")).collect();
                format!("{indent}- `{shown}` ({meta}) -> {}\n", listed.join(", "))
            };
            let header_len = if header_written {
                0
            } else {
                header_line.as_ref().map_or(0, String::len)
            };
            if emitted >= max_entries
                || (emitted > 0
                    && block
                        .len()
                        .saturating_add(header_len)
                        .saturating_add(line.len())
                        > max_bytes)
            {
                capped = true;
                break;
            }
            if !header_written && let Some(hdr) = &header_line {
                block.push_str(hdr);
                header_written = true;
            }
            block.push_str(&line);
            emitted += 1;
        }
    }

    let omitted = total_entries.saturating_sub(emitted);
    if omitted > 0 {
        let _ = writeln!(block, "- ... and {omitted} more declarations omitted");
    }
    out.push_str(&block);
}

fn format_count(count: usize, singular: &str, plural: &str) -> String {
    let unit = if count == 1 { singular } else { plural };
    format!("{count} {unit}")
}

fn format_weight_summary(decls: usize, ops: usize, rules: usize) -> String {
    let mut parts = vec![format_count(decls, "decl", "decls")];
    if ops > 0 {
        parts.push(format_count(ops, "op", "ops"));
    }
    if rules > 0 {
        parts.push(format_count(rules, "rule", "rules"));
    }
    parts.join(", ")
}

fn format_node_meta(kind: &str, ops: usize, rules: usize) -> String {
    let mut parts = vec![kind.to_owned()];
    if ops > 0 {
        parts.push(format_count(ops, "op", "ops"));
    }
    if rules > 0 {
        parts.push(format_count(rules, "rule", "rules"));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_map_uses_standard_tier() {
        assert_eq!(ModuleMap::new().facts().tier, Some(Tier::STANDARD));
    }

    #[test]
    fn type_reference_graph_respects_entry_and_byte_caps_deterministically() {
        let rule_a: NodeKey = "00000001".parse().expect("node key");
        let rule_b: NodeKey = "00000002".parse().expect("node key");
        let mut entries = SectionRefs::new();
        for idx in 0..10 {
            let rule_keys = if idx == 0 {
                BTreeSet::from([rule_a, rule_b])
            } else {
                BTreeSet::new()
            };
            entries.insert(
                format!("decl_{idx:02}"),
                NodeGraphEntry {
                    kind: "fn".to_owned(),
                    ops: usize::from(idx == 0) * 3,
                    rule_keys,
                    refs: BTreeSet::from(["CoreType".to_owned()]),
                },
            );
        }
        let grouped = BTreeMap::from([(Some("core".to_owned()), entries)]);
        let mut by_entries = String::new();
        render_type_reference_graph(&grouped, true, 3, 8 * 1024, &mut by_entries);
        assert!(by_entries.contains("- Section `core` (10 decls, 3 ops, 2 rules):"));
        assert!(by_entries.contains("`decl_00` (fn, 3 ops, 2 rules)"));
        assert!(by_entries.contains("- ... and 7 more declarations omitted"));
        assert!(by_entries.contains("`decl_00`") && by_entries.contains("`decl_02`"));
        assert!(!by_entries.contains("`decl_03`"));

        let mut by_bytes = String::new();
        render_type_reference_graph(&grouped, true, 128, 180, &mut by_bytes);
        assert!(by_bytes.contains("more declarations omitted"));
        let mut by_bytes_repeat = String::new();
        render_type_reference_graph(&grouped, true, 128, 180, &mut by_bytes_repeat);
        assert_eq!(by_bytes, by_bytes_repeat);
    }

    #[test]
    fn section_header_deduplicates_shared_rules_across_nodes() {
        let shared: NodeKey = "0000000a".parse().expect("node key");
        let mut entries = SectionRefs::new();
        for name in ["Alpha", "Beta"] {
            entries.insert(
                name.to_owned(),
                NodeGraphEntry {
                    kind: "record".to_owned(),
                    ops: 0,
                    rule_keys: BTreeSet::from([shared]),
                    refs: BTreeSet::new(),
                },
            );
        }
        let grouped = BTreeMap::from([(Some("core".to_owned()), entries)]);
        let mut out = String::new();
        render_type_reference_graph(&grouped, true, 128, 8 * 1024, &mut out);
        assert!(
            out.contains("- Section `core` (2 decls, 1 rule):"),
            "shared rule must be counted once in section header:\n{out}"
        );
        assert!(out.contains("`Alpha` (record, 1 rule)"));
        assert!(out.contains("`Beta` (record, 1 rule)"));
    }
}
