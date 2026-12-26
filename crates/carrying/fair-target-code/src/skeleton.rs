//! The skeleton, a crate's second layer: a copy of each of the crate's
//! modules and its manifest with every function body a stub, the tree, kept
//! in the skeleton stage's own part, which the engine lets no other stage
//! write. A carry's worker writes a module's copy from the nodes placed in
//! it, an import stubs the code that is there, and each land stubs every
//! module the land wrote, so the tree follows the code.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{FilesAs as _, InDeliverable, NodeKey, PartKey, RepoEntry, RepoPath, Tier};
use fair_layer::{
    Accepting, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding, Direction, LandOver,
    Layer, LayerError, LayerFacts, Offered, OrderFacts, Over, PartRead, Reads, ResultWakes,
    RunsTasks, StepName, Steps, TaskOver, Token, Transform, Transforming, UnitKey, Units,
    Unrealized, Writing,
};
use fair_ties::{CodeRole, TieRole};

use fair_code::{
    CodeIdent, CodeItem, CodeItems, ItemKind, ItemShape, Manifest, ManifestText, ReadFile, StubText,
};

use crate::bodies::refuse_duplicate_carries;
use crate::krate::{
    CodeUnit, Crate, CrateOf, ReadFrom, dead_items_clause, read_module, refuse_kept_citations_in,
    refuse_unrealized,
};
use crate::stages::CodeLayer;
use crate::ties::Answers;

/// The units one tile of the skeleton holds: one per carried module, and the manifest.
const ROOM: usize = 400;

/// The nodes one skeleton carry task newly writes at most, an interim number: placed nodes no `carries` row names an item of the copy for.
const TASK_ROOM: usize = 40;

/// What a carry's brief adds, after [`WRITE`], where a carry wrote the crate before.
const COPIES_KEPT: &str = "- A carry wrote this crate before: change only the items that carry the nodes this change added or changed, and keep every other item, with its visibility and derives, as its copy declares it.\n";

/// What a carry's brief says of a module's copy.
const WRITE: &str = "\nRules for each skeleton copy:\n\
- Declare idiomatic Rust items carrying placed nodes and governing rules/machines. Treat `pub opaque` records as abstract state, not Rust layouts: choose the representation the operations need without mirroring model fields, duplicating keyed data, or copying whole collections where a view or delta serves. Stub non-`const` bodies with `todo!()` (never real logic or `std::iter::empty()`; use `std::iter::from_fn(|| todo!())` for `-> impl Iterator` and a typed `todo!()` wrapper for other `-> impl Trait`). Transcribe `const`/`static` values from `.fair`.\n\
- Write ONLY listed `.fair/layers/` copies (create missing files/dirs); never edit `src/` or other tiles. Declare exact listed `mod name;` lines. For sibling mismatches report `concrete edit needed` with repository paths in `node` and `targets`, signatures in `text`.\n\
- Infer visibility (`pub`, `pub(crate)`, private) from `Cargo.toml`, `clippy.toml`, `tests/`, and consumers (`.fair` `pub` is design visibility). Reuse workspace derives, macros, traits, and helpers; preserve typed errors (with `Display` where appropriate) and indexed maps for `via cost.table`/`map[...]`.\n\
- Keep struct fields private behind constructors and narrow `pub(crate) fn` seams (`pub(crate)` fields only for simple internal records/newtypes, and where the checklist says the design reads them from another module). One item may carry many nodes. Avoid standalone `pub` spec-mirror helpers, glob re-exports, or shadow enums.\n\
- Write zero prose comments (`//!`, `///`, `//`), clap help aside. Preserve `// fair-skeleton-stub` for the `comments` pass. Never cite design or layer paths. Use `check` (`compile`, `cargo_dep_<id>`).\n\
- Ties: `(item `Name`)` auto-ties; state `carries` (`src/...` + item) for others; fix misplaced `places`; drop gone items/rows.\n";

/// Extra instruction included only when the manifest copy is part of this task's writable files.
const WRITE_MANIFEST: &str =
    "Write the manifest's copy with the external crates the copies name.\n";

/// What a carry back's brief says of an edited copy.
const BACK: &str = "\nA person edited these copies. Carry what the edit says up to the design: if the edit adds, removes, or changes a public signature, type, constant value, or contract that `.fair` does not yet state, add or update the corresponding `.fair` declaration (`const`, `fn`, `record`, `enum`, or `rule`) and re-tie the edited item to it even if it previously sat under a broad parent tie. Remove a design node only where the edit clearly means the crate no longer has that behavior. Downstream verification suites (`verify/`) and documentation regenerate automatically from `.fair` once your design update lands.\n";

/// The skeleton layer of a crate: planned, a standard worker, after the module map; its units read the `places` and `carries` rows of the nodes they carry. A `carries` row names an item of a copy, so it is read against the copy. Its accept states the row of a node the copy's item answers for certain, and its worker states every other.
pub(crate) struct Skeleton {
    facts: LayerFacts,
}

impl Skeleton {
    /// The layer `skeleton`.
    pub(crate) fn new() -> Skeleton {
        let mut facts = LayerFacts::new(CodeLayer::Skeleton.name());
        facts.tier = Some(Tier::STANDARD);
        facts.room = ROOM;
        facts.task_room = TASK_ROOM;
        facts.runs_compile = true;
        facts.upstream = vec![CodeLayer::ModuleMap.name()];
        let roles = [CodeRole::PLACES, CodeRole::CARRIES].map(TieRole::code);
        facts.rows.reads = roles.into();
        facts.rows.writes = roles.into();
        facts.rows.states = roles.into();
        facts.result_wakes = ResultWakes::UnlessStanding;
        facts.takes_findings = true;
        facts.states_in_kept = true;
        Skeleton { facts }
    }
}

/// The stub of each file the code holds, as an import writes it: one of the tree's copies, and its land's.
struct Extract;

/// The tree's copy of one of the crate's files.
enum Stubbed {
    /// The manifest as it is.
    Manifest(ManifestText),
    /// A module's text with every body a stub.
    Module(StubText),
}

impl Stubbed {
    /// Writes it at `path`.
    fn write(&self, out: &mut Writing<'_, impl Sized>, path: RepoPath) -> Result<(), LayerError> {
        match self {
            Stubbed::Manifest(text) => out.write(path, text),
            Stubbed::Module(text) => out.write(path, text),
        }
    }
}

/// The tree's copy of `unit`'s file, as `over` holds the crate's own; none where the crate has no such file or its manifest does not read.
fn stubbed(over: &Over<'_>, krate: &Crate, unit: &CodeUnit) -> Result<Option<Stubbed>, LayerError> {
    let Some(file) = unit.file() else {
        return Ok(None);
    };
    let path = krate.path(file);
    if *unit == CodeUnit::Manifest {
        let manifest = over.files().read_as::<ManifestText>(&path)?;
        return Ok(manifest.present().ok().flatten().map(Stubbed::Manifest));
    }
    let read = over.reading().read(&path)?;
    Ok(read
        .and_then(fair_code::ReadFile::stub)
        .map(Stubbed::Module))
}

impl Transform<Crate> for Extract {
    fn name(&self) -> StepName {
        fair_base::fixed!(StepName, "extract")
    }

    /// The tree's copy of each file of the task's units, stubbed from the code that is there.
    fn run(
        &self,
        task: &TaskOver<'_, Crate>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        let krate = task.shape();
        for unit in (task.facts().units.iter()).filter_map(|key| krate.unit(key)) {
            let (Some(file), Some(copy)) = (unit.file(), stubbed(task.over(), krate, unit)?) else {
                continue;
            };
            copy.write(out, krate.tree_path(file))?;
        }
        Ok(())
    }
}

static EXTRACT: Extract = Extract;

/// Ties each of `lacking`, the nodes placed in a module that no row names an item of its copy for, to the one item of the copy that answers it for certain, by [`Answers`], and keeps in `lacking` the nodes it could not tie.
fn tie_answered(
    over: &Over<'_>,
    krate: &Crate,
    (file, copy): (&InDeliverable, &ReadFile),
    lacking: &mut BTreeSet<NodeKey>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let design = over.design();
    let mut answers = Answers::default();
    let mut added = BTreeSet::new();
    for (node, answer) in krate.answered() {
        let is_lacking = lacking.contains(&node);
        let child_in_crate = !is_lacking
            && design.node(node).is_some_and(|part| part.parent.is_some())
            && !over
                .of_node(node)?
                .any(|row| fair_ties::TieRole::TIED.contains(&row.tie().role()));
        if !is_lacking && !child_in_crate {
            continue;
        }
        answers.add(over, krate, (node, answer), [(file, copy)])?;
        if is_lacking {
            added.insert(node);
        }
    }
    let left: BTreeSet<NodeKey> = (answers.tie(out.rows())?.into_iter())
        .map(|(node, _)| node)
        .collect();
    lacking.retain(|node| !added.contains(node) || left.contains(node));
    Ok(())
}

/// Fallback cross-module auto-tying for any remaining `lacking` nodes across all copies written in
/// the same skeleton task (for example an associated constant like `TiesEditing::HEADING_FOLLOW_RULE`
/// declared inside its owning type's module rather than the originally placed file). Migrates the
/// node's `places` row to the sibling module when uniquely matched.
fn tie_answered_across_siblings(
    over: &Over<'_>,
    krate: &Crate,
    orig_file: &InDeliverable,
    copies: &[(&InDeliverable, &ReadFile)],
    lacking: &mut BTreeSet<NodeKey>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    if lacking.is_empty() || copies.len() <= 1 {
        return Ok(());
    }
    let mut answers = Answers::default();
    let mut added = BTreeSet::new();
    for (node, answer) in krate.answered() {
        if !lacking.contains(&node) {
            continue;
        }
        answers.add(over, krate, (node, answer), copies.iter().copied())?;
        added.insert(node);
    }
    if added.is_empty() {
        return Ok(());
    }
    let (tied, left_list) = answers.tie_recording(out.rows())?;
    for (node, target_file) in tied {
        if target_file != *orig_file {
            out.rows()
                .untie_code(node, CodeRole::PLACES, orig_file.clone(), None)?;
            let _ = out.rows().code(node, CodeRole::PLACES, target_file, None)?;
        }
    }
    let left: BTreeSet<NodeKey> = left_list.into_iter().map(|(node, _)| node).collect();
    lacking.retain(|node| !added.contains(node) || left.contains(node));
    Ok(())
}

/// Collects every non-test `pub` method symbol across all modules of `krate`.
fn collect_crate_pub_methods(
    over: &Over<'_>,
    krate: &Crate,
    all_modules: &BTreeSet<InDeliverable>,
    read_copies: &[(&InDeliverable, ReadFile)],
    offered: &Offered<'_>,
) -> BTreeSet<String> {
    let mut pub_methods: BTreeSet<String> = BTreeSet::new();
    let mut visited: BTreeSet<&InDeliverable> = BTreeSet::new();
    let mut record = |read: &ReadFile| {
        let Some(items) = read.items() else {
            return;
        };
        for item in items.every() {
            if !item.test()
                && item.is_public()
                && item.kind() == ItemKind::METHOD
                && let Some(sym) = item.symbol()
            {
                pub_methods.insert(sym.to_string());
            }
        }
    };
    for (file, read) in read_copies {
        visited.insert(*file);
        record(read);
    }
    for file in all_modules {
        if !visited.insert(file) {
            continue;
        }
        let tree_path = krate.tree_path(file);
        if let Ok(Some(read)) = over.reading().read_in(&tree_path, offered.files()) {
            record(&read);
        } else if let Ok(Some(read)) = over.reading().read(&tree_path) {
            record(read);
        } else if let Ok(Some(read)) = over.reading().read(&krate.path(file)) {
            record(read);
        }
    }
    pub_methods
}

/// Refuses a skeleton carry when a placed `pub record` / `pub enum` / `pub type` in `to_check`
/// declares an inherent `pub op` (`PartKind::Op`) in `.fair` that has no matching `pub` method
/// across the crate's skeleton copies (and no explicit `carries` tie). Catches omitted public ops
/// immediately in `skeleton::accept` before downstream `cargo_dep_*` checks run.
fn refuse_missing_declared_pub_ops(
    over: &Over<'_>,
    krate: &Crate,
    to_check: &BTreeSet<InDeliverable>,
    all_modules: &BTreeSet<InDeliverable>,
    read_copies: &[(&InDeliverable, ReadFile)],
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let design = over.design();
    let mut placed_in_task: BTreeSet<NodeKey> = BTreeSet::new();
    for file in to_check {
        for (_, node) in krate.placed_at(file) {
            placed_in_task.insert(node);
        }
    }
    if placed_in_task.is_empty() {
        return Ok(());
    }

    let pub_methods = collect_crate_pub_methods(over, krate, all_modules, read_copies, offered);

    let carries_role = TieRole::code(CodeRole::CARRIES);
    let mut explicitly_carried: BTreeSet<NodeKey> = BTreeSet::new();
    let mut parent_rust_names: BTreeMap<NodeKey, BTreeSet<String>> = BTreeMap::new();
    for row in offered.stated() {
        if row.removes() || row.tie().role() != carries_role {
            continue;
        }
        if let Some(node) = row.node() {
            explicitly_carried.insert(node);
            if let Some(item) = row.tie().item() {
                parent_rust_names
                    .entry(node)
                    .or_default()
                    .insert(item.as_str().to_owned());
            }
        }
    }

    for (child, (answer_name, kinds, _)) in krate.answered() {
        if !kinds.contains(&ItemKind::METHOD) {
            continue;
        }
        let crate::parts::AnswerName::Symbol(sym) = answer_name else {
            continue;
        };
        let Some(parent) = design.node(child).and_then(|n| n.parent) else {
            continue;
        };
        if !placed_in_task.contains(&parent) {
            continue;
        }
        if pub_methods.contains(sym.as_str()) {
            continue;
        }
        let (type_name, method_name) = sym.split_once("::").unwrap_or(("", sym.as_str()));
        let matched_via_alias = parent_rust_names.get(&parent).is_some_and(|names| {
            names
                .iter()
                .any(|ty| pub_methods.contains(&format!("{ty}::{method_name}")))
        }) || over.of_node(parent)?.any(|row| {
            row.tie().role() == carries_role
                && row
                    .tie()
                    .item()
                    .is_some_and(|it| pub_methods.contains(&format!("{it}::{method_name}")))
        });
        if matched_via_alias {
            continue;
        }
        if explicitly_carried.contains(&child)
            || over
                .of_node(child)?
                .any(|row| row.tie().role() == carries_role && row.tie().item().is_some())
        {
            continue;
        }
        out.refuse(
            fair_base::CitedText::new()
                .text("skeleton is missing declared `pub op` `")
                .text(sym)
                .text("` from ")
                .cite(child)
                .text("; declare `pub fn ")
                .text(method_name)
                .text("(...)` on `")
                .text(type_name)
                .text("`"),
        );
    }
    Ok(())
}

impl Layer for Skeleton {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        Crate::of(over, own)
    }

    /// A unit per module, which writes its copy in the tree, reads that the module map places each node there and waits on the placing of each node placed in it, waits on the placing of each node still unplaced in the crate so no tile is cut before the module map has placed them all, waits on the placing of the nodes in each module it declares, and stands as found where the crate holds the module; and the manifest's, which waits on the placing of each unplaced node too and stands as found only where the crate holds Rust source, since a manifest beside no code is no code to adopt. A node's content is no input of a copy, which the land stubs again from the code that carries it.
    fn units(&self, _: &Over<'_>, krate: &Crate, units: &mut Units) {
        let unplaced: Vec<fair_layer::UnitKey> = krate.unplaced_nodes().collect();
        for (key, file) in krate.carried_modules() {
            let unit = units.unit(key);
            unit.write(RepoEntry::File(krate.tree_path(file)));
            if krate.is_found(file) {
                unit.find(RepoEntry::File(krate.path(file)));
            }
            let mut placed_any = false;
            for (placing, _) in krate.placed_at(file) {
                placed_any = true;
                unit.wait_on(CodeLayer::ModuleMap.name(), placing);
            }
            for node in krate.places_at(file) {
                unit.read(PartKey::Section(node), PartRead::Presence);
            }
            for placing in &unplaced {
                unit.wait_on(CodeLayer::ModuleMap.name(), placing.clone());
            }
            if !placed_any && Crate::is_crate_root(file) {
                for (placing, _) in krate.carried_nodes() {
                    unit.wait_on(CodeLayer::ModuleMap.name(), placing);
                }
            }
            for (_, child) in krate.children_of(file) {
                for (placing, _) in krate.placed_at(child) {
                    unit.wait_on(CodeLayer::ModuleMap.name(), placing);
                }
                unit.stale_on(child);
            }
        }
        if let Some((key, file)) = krate.manifest() {
            let unit = units.unit(key);
            unit.write(RepoEntry::File(krate.tree_path(file)));
            if krate.has_impl_sources() {
                unit.find(RepoEntry::File(krate.path(file)));
            }
            for placing in &unplaced {
                unit.wait_on(CodeLayer::ModuleMap.name(), placing.clone());
            }
        }
    }

    /// A worker's judgement in a carry and a carry back, and the stubs of the code in an import.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        match direction {
            Direction::Carry | Direction::Back => Steps::judgement(),
            Direction::Import => Steps::transform(&EXTRACT),
            Direction::Finish => Steps::none(),
        }
    }

    /// Each copy to write, with the nodes placed in its module.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        let (over, krate) = (task.over(), task.shape());
        let design = over.design();
        let mut body = if task.facts().direction.is_back() {
            format!(
                "A person hand-edited skeleton copies of {}. Carry any signature, type, constant, or contract change upward into the `.fair` design (and update tie rows if you add or move declarations).\n\nThe edited copies:\n",
                krate.shown()
            )
        } else {
            format!(
                "You keep the skeleton of {}: a copy of each module and of the manifest, in which every function body is a stub. When a copy file does not exist yet (such as a new crate or new module), create it from the design and crate context below. In `src/lib.rs`, keep `#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]`; do not add `#![deny(dead_code, unreachable_pub, unnameable_types)]` in the skeleton (`bodies` enforces those once stubs are replaced).\n\nThe copies:\n",
                krate.shown()
            )
        };
        let mut owns_manifest = false;
        for key in task.facts().stale {
            let Some(unit) = krate.unit(key) else {
                continue;
            };
            if matches!(unit, CodeUnit::Manifest) {
                owns_manifest = true;
            }
            let Some(file) = unit.file() else {
                continue;
            };
            let nodes: Vec<String> = (krate.placed_at(file))
                .map(|(_, node)| {
                    let shown = format!("`{}`", design.shown(node).cited());
                    match krate.answer(node) {
                        Some((item, _, _)) => format!("{shown} (item `{item}`)"),
                        None => shown,
                    }
                })
                .collect();
            let _ = write!(body, "- `{}`, the copy of `{file}`", krate.tree_path(file));
            if !nodes.is_empty() {
                let _ = write!(body, ", which carries {}", nodes.join(", "));
            }
            if let Some(declared) = krate.declared_words(file) {
                let _ = write!(body, ", which declares {declared}");
            }
            if let Some(clause) = dead_items_clause(&self.unrealized(over, krate, key)?) {
                body.push_str(&clause);
            }
            body.push('\n');
        }
        let other_tile_copies: Vec<String> = task
            .facts()
            .units
            .iter()
            .filter(|key| !task.facts().stale.contains(key))
            .filter_map(|key| krate.unit(key).and_then(CodeUnit::file))
            .map(|file| format!("`{}`", krate.tree_path(file)))
            .collect();
        if !other_tile_copies.is_empty() && task.facts().direction != Direction::Back {
            let _ = writeln!(
                body,
                "\nOther copies in your tile (you may update if a signature or downstream consumer check requires it): {}",
                other_tile_copies.join(", ")
            );
        }
        if task.facts().direction != Direction::Back {
            push_internal_interface_guidance(over, &mut body);
            let stale_files: Vec<&InDeliverable> = task
                .facts()
                .stale
                .iter()
                .filter_map(|key| krate.unit(key)?.file())
                .collect();
            crate::hygiene::push_cost_guidance(over, krate, &stale_files, false, &mut body);
            krate.push_placed_api_checklist(
                over,
                task.facts().units,
                task.facts().stale,
                &mut body,
            );
            krate.push_skeleton_fair_excerpts(
                over,
                task.facts().units,
                task.facts().stale,
                &mut body,
            );
            krate.push_context(over, &mut body);
        }
        body.push_str(match task.facts().direction {
            Direction::Back => BACK,
            Direction::Carry | Direction::Import | Direction::Finish => WRITE,
        });
        if task.facts().direction.is_carry() && !task.facts().fresh {
            body.push_str(COPIES_KEPT);
        }
        if owns_manifest && task.facts().direction != Direction::Back {
            body.push_str(WRITE_MANIFEST);
        }
        if task.facts().direction.is_carry() {
            body.push_str(krate.agents_tests_brief());
        }
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&body));
        Ok(brief)
    }

    /// Refuses a carry that omits a stale module's skeleton copy, declares a `mod` that names no module of the crate, or lacks the `mod` of a module whose parent the module is, by [`Crate::mod_lines_refused`]: the module map decides the files, and the skeleton declares them before any body is written. Ties each node placed in a module that no row names an item of its copy for to the one item there that answers it for certain, by [`tie_answered`], and refuses a copy that still lacks an item for a node placed in its module, or keeps an item only rows of a node no code carries name, by [`Crate::unrealized`], and a `carries` row of a node another package carries.
    #[expect(
        clippy::too_many_lines,
        reason = "validates skeleton copies, auto-ties across siblings, and migrates places rows"
    )]
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !task.facts().direction.is_carry() {
            return Ok(());
        }
        let krate = task.shape();
        let places = validate_skeleton_places(task, offered, out)?;
        let mut accepted_copies: Vec<(RepoPath, RepoPath, String)> = Vec::new();
        let mut checked_files: BTreeSet<InDeliverable> = BTreeSet::new();
        let mut unreadable = BTreeSet::new();
        let mut to_check: BTreeSet<InDeliverable> = krate
            .modules_among(task.facts().stale)
            .map(|(_, file)| file.clone())
            .collect();
        to_check.extend(places.added_files.iter().cloned());
        let mut all_modules: BTreeSet<InDeliverable> = krate
            .carried_modules()
            .map(|(_, file)| file.clone())
            .collect();
        all_modules.extend(places.added_files.iter().cloned());
        for gone in &places.emptied_files {
            all_modules.remove(gone);
        }
        let multi_module = all_modules.len() > 1;
        let sibling_refs = if multi_module {
            collect_skeleton_type_refs(task.over(), krate, &all_modules, offered.files())
        } else {
            BTreeMap::new()
        };
        let mut read_copies: Vec<(&InDeliverable, ReadFile)> = Vec::new();
        let mut pending_lacks: Vec<(&InDeliverable, RepoPath, Unrealized)> = Vec::new();
        for file in &to_check {
            checked_files.insert(file.clone());
            let tree_path = krate.tree_path(file);
            let read = match task.over().reading().read_in(&tree_path, offered.files()) {
                Ok(Some(read)) => read,
                Ok(None) if places.emptied_files.contains(file) => continue,
                Ok(None) => {
                    out.refuse(
                        fair_base::CitedText::new()
                            .cite(fair_base::Cited::from(tree_path.clone()))
                            .text(" was not written; create every skeleton copy listed in the brief before calling done"),
                    );
                    continue;
                }
                Err(why) if why.file().is_some() => {
                    unreadable.insert(tree_path);
                    out.refuse(fair_base::CitedText::from(&why));
                    continue;
                }
                Err(why) => return Err(why.into()),
            };
            if let Some(items) = read.items() {
                check_skeleton_copy_items(
                    task,
                    file,
                    &tree_path,
                    items,
                    &places,
                    multi_module,
                    &sibling_refs,
                    offered,
                    out,
                )?;
            }
            let mut lacks = krate.unrealized(task.over(), file, Some(&read), offered.stated())?;
            tie_answered(task.over(), krate, (file, &read), &mut lacks.nodes, out)?;
            if let Some(raw_text) = read.text() {
                accepted_copies.push((tree_path.clone(), krate.path(file), raw_text.to_owned()));
            }
            read_copies.push((file, read));
            pending_lacks.push((file, tree_path, lacks));
        }
        let copy_refs: Vec<(&InDeliverable, &ReadFile)> = read_copies
            .iter()
            .map(|(file, read)| (*file, read))
            .collect();
        for (file, tree_path, mut lacks) in pending_lacks {
            tie_answered_across_siblings(
                task.over(),
                krate,
                file,
                &copy_refs,
                &mut lacks.nodes,
                out,
            )?;
            refuse_unrealized(task.over(), &tree_path, &lacks, out);
        }
        accept_sibling_copies(
            task,
            offered,
            &checked_files,
            multi_module,
            &sibling_refs,
            &mut accepted_copies,
            out,
        )?;
        refuse_missing_declared_pub_ops(
            task.over(),
            krate,
            &to_check,
            &all_modules,
            &read_copies,
            offered,
            out,
        )?;
        check_skeleton_crate_lints(task, offered, &checked_files, out)?;
        refuse_kept_citations_in(task, offered, krate.tree(), &unreadable, out)?;
        refuse_duplicate_carries(task, offered, out)?;
        if !out.has_refusals() {
            format_and_seed_copies(task.over(), krate, offered.files(), accepted_copies, out)?;
        }
        Ok(())
    }

    /// What the copy of `unit`'s module lacks against the design, by [`Crate::unrealized`]: a unit that writes no module lacks nothing. Where the tree holds no copy yet, the code the unit finds answers for it, since an import stubs the copy from that code.
    fn unrealized(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        let Some(CodeUnit::Module(file)) = krate.unit(unit) else {
            return Ok(Unrealized::default());
        };
        let read = match read_module(over, &krate.tree_path(file))? {
            Some(copy) => Some(copy),
            None => read_module(over, &krate.path(file))?,
        };
        krate.unrealized(over, file, read, &[])
    }

    /// The copy of each module and manifest the land wrote, stubbed, and the copy of each it removed gone; each re-stubbed copy and each skeleton unit carried in the change counts carried against the landed ties.
    fn at_land(
        &self,
        land: &LandOver<'_, Crate>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let (over, krate) = (land.over(), land.shape());
        let mut carried = BTreeSet::new();
        for path in land.facts().written {
            let Some(file) = krate.file_of(path) else {
                continue;
            };
            let Some((key, unit)) = krate.unit_of(&file) else {
                continue;
            };
            match stubbed(over, krate, unit)? {
                Some(copy) => {
                    copy.write(out, krate.tree_path(&file))?;
                    if carried.insert(key.clone()) {
                        out.count_carried(key);
                    }
                }
                None => out.remove(krate.tree_path(&file)),
            }
        }
        for key in land.facts().tasked {
            if krate.unit(key).is_some() && carried.insert(key.clone()) {
                out.count_carried(key.clone());
            }
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Crate>> {
        Some(self)
    }

    fn audits(&self) -> Option<&dyn Audits<Crate>> {
        Some(self)
    }
}

/// Architectural review checklist for the 1-pass `skeleton` critic before multi-tile `bodies` runs.
const SKELETON_AUDIT_CHECKLIST: &str = "\nArchitectural skeleton audit checklist (review types, representations, seams, and derives before multi-tile `bodies` fans out):\n\
1. Encapsulation and narrow `pub(crate) fn` seams: flag `pub(crate)` fields that only their own module needs and that should stay private behind constructors and narrow `pub(crate) fn` accessors/methods. Keep `pub(crate)` fields only on simple internal records or newtypes, and on fields the design reads from another module, which the skeleton accept requires.\n\
2. Idiomatic Rust representations: flag struct layouts that mirror abstract model fields instead of serving the operations, duplicate keyed data across parallel maps, copy whole collections where a borrowed view or delta suffices, or keep unused spec-only modeling structs/enums.\n\
3. Existing workspace derives and standard traits: flag types that hand-roll formatting, parsing, enum predicates, or errors where derives, macros, or traits from the crate's existing dependencies apply (do not require adding new `Cargo.toml` dependencies). Flag public error or value types missing expected standard traits (`Display`, `PartialEq`, `Eq`, `Debug`, `Clone`) or downstream borrowed signatures.\n\
4. Public surface and indexing readiness: flag standalone `pub` spec-mirror helpers, redundant wrapper types, and `via cost.table` structs missing secondary index fields needed by keyed lookups.\n";

/// Whether `file`'s live `src/` copy in `krate` is absent or a skeleton stub.
fn is_stub_or_missing_src(over: &Over<'_>, krate: &Crate, file: &InDeliverable) -> bool {
    match over.reading().read(&krate.path(file)) {
        Ok(Some(read)) => read.is_skeleton_stub(),
        Ok(None) => true,
        Err(_) => false,
    }
}

impl Audits<Crate> for Skeleton {
    fn audits(&self, over: &Over<'_>, krate: &Crate) -> bool {
        krate.adopted()
            && krate.carried()
            && krate.lang().as_str() == "rust"
            && krate.carried_modules().any(|(_, file)| {
                crate::hygiene::is_src_rust_file(file) && is_stub_or_missing_src(over, krate, file)
            })
    }

    fn policy(&self) -> AuditPolicy {
        AuditPolicy::ONE_PASS
    }

    fn consolidator_path(&self, over: &Over<'_>, krate: &Crate, path: &RepoPath) -> bool {
        let Some(file) = InDeliverable::within(krate.tree(), path) else {
            return false;
        };
        crate::hygiene::is_src_rust_file(&file)
            && is_stub_or_missing_src(over, krate, &file)
            && over.files().is_file(path).unwrap_or(false)
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let mut body = String::new();
        let _ = writeln!(
            body,
            "Read-only architectural skeleton audit (pass {pass}) of adopted Rust crate {} (in `{}`).",
            krate.shown(),
            krate.folder(),
        );
        body.push_str(
            "\nThis session is strictly read-only with an empty write grant. Do not edit any files or submit tie changes.\n\
            Inspect every listed stubbed skeleton copy under `.fair/layers/` against the `.fair` public surface, workspace idioms, and downstream consumers before multi-tile `bodies` fans out.\n\
            For each substantive architectural defect, call `finding` with kind `concrete edit needed`, the first repository file path in `node` and every additional path in `targets`. Include every affected skeleton file path under `.fair/layers/` (group tightly coupled cross-file seam refactors into 2-6 file clusters) and give concrete replacement structs, derives, or `pub(crate) fn` signatures in `suggested`.\n\
            Skip minor style nitpicks and do not flag `todo!()` bodies or missing comments; if the skeleton architecture is already clean, call `submit` with zero findings.\n",
        );
        let mut skeleton_files = BTreeSet::new();
        let mut stub_units: Vec<UnitKey> = Vec::new();
        let mut stub_files: Vec<&InDeliverable> = Vec::new();
        for (unit, file) in krate.carried_modules() {
            if !crate::hygiene::is_src_rust_file(file) || !is_stub_or_missing_src(over, krate, file)
            {
                continue;
            }
            let tree_path = krate.tree_path(file);
            if over.files().is_file(&tree_path)? {
                skeleton_files.insert(tree_path);
                stub_units.push(unit);
                stub_files.push(file);
            }
        }
        if !skeleton_files.is_empty() {
            body.push_str("\nSkeleton copies:\n");
            for path in &skeleton_files {
                let _ = writeln!(body, "- `{path}`");
            }
        }
        crate::hygiene::push_cost_guidance(over, krate, &stub_files, false, &mut body);
        krate.push_placed_api_checklist(over, &stub_units, &stub_units, &mut body);
        krate.push_skeleton_fair_excerpts(over, &stub_units, &stub_units, &mut body);
        krate.push_context(over, &mut body);
        body.push_str(SKELETON_AUDIT_CHECKLIST);
        brief.push(fair_base::CitedText::from(&body));
        Ok(())
    }

    fn consolidator_brief(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let mut body = String::new();
        let _ = writeln!(
            body,
            "Finding-scoped skeleton consolidation (pass {pass}) for adopted Rust crate {} (in `{}`).",
            krate.shown(),
            krate.folder(),
        );
        body.push_str("\nStrict write grant (edit ONLY these skeleton copies):\n");
        for path in files {
            let _ = writeln!(body, "- `{path}`");
        }
        body.push_str("\nBlocking critic findings to resolve:\n");
        for (idx, finding) in findings.iter().enumerate() {
            let cited: Vec<String> = finding.files.iter().map(|p| format!("`{p}`")).collect();
            let _ = write!(
                body,
                "{}. [{}] {}",
                idx + 1,
                cited.join(", "),
                fair_base::Plainly(&finding.text),
            );
            let suggested = fair_base::Plainly(&finding.suggested).to_string();
            if !suggested.is_empty() {
                let _ = write!(body, " Suggested fix: {suggested}");
            }
            body.push('\n');
        }
        let scoped_units: Vec<UnitKey> = files
            .iter()
            .filter_map(|path| InDeliverable::within(krate.tree(), path))
            .filter_map(|file| krate.unit_of(&file).map(|(unit, _)| unit))
            .collect();
        if !scoped_units.is_empty() {
            krate.push_placed_api_checklist(over, &scoped_units, &scoped_units, &mut body);
            krate.push_skeleton_fair_excerpts(over, &scoped_units, &scoped_units, &mut body);
        }
        krate.push_context(over, &mut body);
        body.push_str(
            "\nHard gates enforced on submission:\n\
            - Write grant: edit ONLY the exact granted `.fair/layers/` skeleton copies listed above (never edit `src/` directly; the host re-seeds stub `src/` files on accept).\n\
            - Stubs only and zero prose comments: keep every non-`const` body a `todo!()` stub (`std::iter::from_fn(|| todo!())` for `-> impl Iterator`), write zero `//!`, `///`, or `//` prose comments, and do not add `#![deny(dead_code, unreachable_pub, unnameable_types)]` in the skeleton.\n\
            - Encapsulation and ties: keep struct fields private behind constructors and narrow `pub(crate) fn` seams, preserve all declared `pub` items/ops, update `carries` rows for any added/renamed/removed items, and run `check` (`compile`, `cargo_dep_<id>`) before calling `submit`.\n",
        );
        brief.push(fair_base::CitedText::from(&body));
        Ok(())
    }
}

impl RunsTasks<Crate> for Skeleton {
    /// Emits `Token::Skeleton` (so test-first `deliver.verify` runs right after the compiling
    /// skeleton) and `Token::Part` (so downstream crates wait while this crate's skeleton is still
    /// running), and waits on upstream dependency crates via `Crate::upstream_needs` so `cargo
    /// check` never loads a downstream manifest before its dependencies have targets.
    fn order(
        &self,
        over: &Over<'_>,
        _: &Crate,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let key = PartKey::Section(over.deliverable().key);
        let gives = BTreeSet::from([Token::Skeleton(key.clone()), Token::Part(key)]);
        let needs = Crate::upstream_needs(over);
        Ok(facts
            .units
            .iter()
            .map(|unit| {
                (
                    unit.clone(),
                    Reads {
                        gives: gives.clone(),
                        needs: needs.clone(),
                    },
                )
            })
            .collect())
    }
}

/// Validated `places` relocations stated by a `skeleton` carry result.
#[derive(Default)]
struct SkeletonPlaces {
    /// Target module files that received at least one newly added valid `places` row.
    added_files: BTreeSet<InDeliverable>,
    /// Non-root unfound modules whose placed nodes were all relocated away and whose skeleton copy
    /// was omitted, so their parent module may omit their `mod` declaration.
    emptied_files: BTreeSet<InDeliverable>,
    /// Newly added module files grouped by their declaring parent module.
    added_children: BTreeMap<InDeliverable, BTreeMap<CodeIdent, InDeliverable>>,
}

/// Collects valid added and removed `places` rows stated by a `skeleton` submission, refusing
/// rows with invalid targets, non-placed nodes, or non-Rust/other-crate files.
fn collect_stated_places(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> (
    BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
) {
    let places_role = TieRole::code(CodeRole::PLACES);
    let krate = task.shape();
    let own_key = task.over().deliverable().key;
    let design = task.over().design();
    let mut added: BTreeMap<NodeKey, BTreeSet<InDeliverable>> = BTreeMap::new();
    let mut removed: BTreeMap<NodeKey, BTreeSet<InDeliverable>> = BTreeMap::new();

    for row in offered.stated() {
        if row.tie().role() != places_role {
            continue;
        }
        let Some(node) = row.node() else {
            out.refuse_row(
                row,
                fair_base::CitedText::from(&format!(
                    "The row {} must name a design node of this crate.",
                    fair_base::Word::word(row.tie())
                )),
            );
            continue;
        };
        if row.removes() {
            if let Some(file) = row.tie().file()
                && file.deliverable == own_key
            {
                removed.entry(node).or_default().insert(file.path.clone());
            }
            continue;
        }
        if !krate.is_placed_node(node) || krate.is_tied_none(node) {
            out.refuse_row(
                row,
                fair_base::CitedText::from(&format!(
                    "The row {} places `{}` which is not a placed node of this crate.",
                    fair_base::Word::word(row.tie()),
                    design.shown(node).cited(),
                )),
            );
            continue;
        }
        let Some(file) = row.tie().file() else {
            out.refuse_row(
                row,
                fair_base::CitedText::from(&format!(
                    "The row {} must name a Rust source file of this crate.",
                    fair_base::Word::word(row.tie())
                )),
            );
            continue;
        };
        if file.deliverable != own_key || !krate.is_source(&file.path) {
            out.refuse_row(
                row,
                fair_base::CitedText::from(&format!(
                    "The row {} names `{}`, which is no Rust source file of this crate; relocate `places` rows only within this crate's Rust source files.",
                    fair_base::Word::word(row.tie()),
                    file.path
                )),
            );
            continue;
        }
        added.entry(node).or_default().insert(file.path.clone());
    }
    (added, removed)
}

/// Validates every `places` row stated in a `skeleton` carry submission:
/// - Added `places` rows must name a placed node of this crate, a Rust source file of this crate,
///   and a non-orphaned module path.
/// - Removed `places` rows must leave at least one active `places` row for that node in this
///   crate (preventing `skeleton` from silently dropping a placed node to unplaced).
fn validate_skeleton_places(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<SkeletonPlaces, LayerError> {
    let places_role = TieRole::code(CodeRole::PLACES);
    let krate = task.shape();
    let design = task.over().design();
    let (mut added, removed) = collect_stated_places(task, offered, out);

    // Refuse newly placed files that no `mod` line could declare, and drop them from valid replacements.
    let placing_snapshot: BTreeSet<InDeliverable> = added.values().flatten().cloned().collect();
    let placing_refs: BTreeSet<&InDeliverable> = placing_snapshot.iter().collect();
    for row in offered.stated() {
        if row.removes() || row.tie().role() != places_role {
            continue;
        }
        let (Some(node), Some(file)) = (row.node(), row.tie().file()) else {
            continue;
        };
        if added
            .get(&node)
            .is_some_and(|files| files.contains(&file.path))
            && krate.orphaned(&file.path, &placing_refs)
        {
            if let Some(files) = added.get_mut(&node) {
                files.remove(&file.path);
            }
            out.refuse_row(
                row,
                fair_base::CitedText::new()
                    .text(&format!(
                        "The row {} places a node in ",
                        fair_base::Word::word(row.tie())
                    ))
                    .cite(fair_base::Cited::from(krate.path(&file.path)))
                    .text(", which no `mod` line could declare: place it in an existing module of this crate or declare its parent module too."),
            );
        }
    }

    // Refuse any removed `places` row that leaves its node without an active `places` row in this crate.
    let mut refused_removed: BTreeSet<(NodeKey, InDeliverable)> = BTreeSet::new();
    for row in offered.stated() {
        if !row.removes() || row.tie().role() != places_role {
            continue;
        }
        let Some(node) = row.node() else {
            continue;
        };
        let drop = removed.get(&node);
        let kept_places = krate
            .places_of(node)
            .any(|file| !drop.is_some_and(|gone| gone.contains(file)));
        let has_replacement = added.get(&node).is_some_and(|files| !files.is_empty());
        if !kept_places && !has_replacement {
            if let Some(file) = row.tie().file() {
                refused_removed.insert((node, file.path.clone()));
            }
            out.refuse_row(
                row,
                fair_base::CitedText::from(&format!(
                    "The row {} removes `{}` from placement without a replacement `places` row in this crate; relocate it to another module of this crate instead of leaving it unplaced.",
                    fair_base::Word::word(row.tie()),
                    design.shown(node).cited(),
                )),
            );
        }
    }

    summarize_skeleton_places(task, offered, &added, &removed, &refused_removed)
}

/// Returns every Rust source file in this crate that still holds at least one non-removed
/// `places`, `carries`, or `tests` tie row after applying `offered.stated()`.
fn surviving_tied_files(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    refused_removed: &BTreeSet<(NodeKey, InDeliverable)>,
) -> Result<BTreeSet<InDeliverable>, LayerError> {
    let krate = task.shape();
    let own_key = task.over().deliverable().key;
    let places_role = TieRole::code(CodeRole::PLACES);
    let is_code_file_role = |role: TieRole| {
        role == TieRole::code(CodeRole::PLACES)
            || role == TieRole::code(CodeRole::CARRIES)
            || role == TieRole::code(CodeRole::TESTS)
    };
    let mut removed_ties: BTreeSet<(Option<NodeKey>, InDeliverable, Option<String>, TieRole)> =
        BTreeSet::new();
    let mut surviving: BTreeSet<InDeliverable> = BTreeSet::new();
    for row in offered.stated() {
        let tie = row.tie();
        let Some(file) = tie.file() else {
            continue;
        };
        if file.deliverable != own_key || !krate.is_source(&file.path) {
            continue;
        }
        if row.removes() {
            let refused = tie.role() == places_role
                && row
                    .node()
                    .is_some_and(|node| refused_removed.contains(&(node, file.path.clone())));
            if !refused {
                removed_ties.insert((
                    tie.node(),
                    file.path.clone(),
                    tie.item().map(|c| c.as_str().to_owned()),
                    tie.role(),
                ));
            }
        } else if is_code_file_role(tie.role()) {
            surviving.insert(file.path.clone());
        }
    }
    for row in task.over().rows()? {
        let tie = row.tie();
        let Some(file) = tie.file() else {
            continue;
        };
        if file.deliverable != own_key || !krate.is_source(&file.path) {
            continue;
        }
        if !is_code_file_role(tie.role()) {
            continue;
        }
        let key = (
            tie.node(),
            file.path.clone(),
            tie.item().map(|c| c.as_str().to_owned()),
            tie.role(),
        );
        if !removed_ties.contains(&key) {
            surviving.insert(file.path.clone());
        }
    }
    Ok(surviving)
}

/// Computes target files, newly added child modules, and emptied non-root modules from validated
/// `places` additions and removals. Excludes any module that still holds a surviving tie row
/// (`places`/`carries`/`tests`) or any surviving child module (pruned to a fixed point).
fn summarize_skeleton_places(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    added: &BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    removed: &BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    refused_removed: &BTreeSet<(NodeKey, InDeliverable)>,
) -> Result<SkeletonPlaces, LayerError> {
    let krate = task.shape();
    let added_files: BTreeSet<InDeliverable> = added.values().flatten().cloned().collect();

    // Compute newly declared child modules first so parent pruning sees every new child.
    let existing_modules: BTreeSet<&InDeliverable> = krate.modules().map(|(_, f)| f).collect();
    let mut added_children: BTreeMap<InDeliverable, BTreeMap<CodeIdent, InDeliverable>> =
        BTreeMap::new();
    for file in &added_files {
        if existing_modules.contains(file) {
            continue;
        }
        if let Some((name, candidates)) = krate.declared_by(file)
            && let Some(parent) = candidates
                .into_iter()
                .find(|cand| existing_modules.contains(cand) || added_files.contains(cand))
        {
            added_children
                .entry(parent)
                .or_default()
                .insert(name, file.clone());
        }
    }

    let surviving = surviving_tied_files(task, offered, refused_removed)?;
    let mut emptied_files = BTreeSet::new();
    let removed_files: BTreeSet<&InDeliverable> = removed.values().flatten().collect();
    for file in removed_files {
        if Crate::is_crate_root(file)
            || krate.is_found(file)
            || added_files.contains(file)
            || surviving.contains(file)
        {
            continue;
        }
        if !offered
            .files()
            .is_file(&krate.tree_path(file))
            .unwrap_or(false)
        {
            emptied_files.insert(file.clone());
        }
    }

    // Prune to a fixed point: a parent module with any surviving child (existing or newly added)
    // cannot be emptied.
    loop {
        let mut pruned = false;
        let snapshot: Vec<InDeliverable> = emptied_files.iter().cloned().collect();
        for file in snapshot {
            let has_surviving_child = krate
                .children_of(&file)
                .any(|(_, child)| !emptied_files.contains(child))
                || added_children.get(&file).is_some_and(|m| !m.is_empty());
            if has_surviving_child {
                emptied_files.remove(&file);
                pruned = true;
            }
        }
        if !pruned {
            break;
        }
    }

    Ok(SkeletonPlaces {
        added_files,
        emptied_files,
        added_children,
    })
}

fn accept_sibling_copies(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    checked_files: &BTreeSet<InDeliverable>,
    multi_module: bool,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
    accepted_copies: &mut Vec<(RepoPath, RepoPath, String)>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let krate = task.shape();
    for (_, file) in krate.carried_modules() {
        if checked_files.contains(file) {
            continue;
        }
        let tree_path = krate.tree_path(file);
        if !offered.changed().paths().any(|path| path == &tree_path) {
            continue;
        }
        if let Some(read) = task.over().reading().read_in(&tree_path, offered.files())? {
            if let Some(items) = read.items() {
                if krate.adopted() {
                    let empty = BTreeSet::new();
                    let was = read_module(task.over(), &tree_path)?.and_then(ReadFile::items);
                    let items = (was, items);
                    crate::bodies::refuse_surface_leaks(task, offered, file, items, &empty, out)?;
                }
                refuse_unseen_reads(task.over(), krate, file, &tree_path, items, offered, out)?;
                if multi_module {
                    refuse_unconstructible_struct_in_skeleton(
                        file,
                        &tree_path,
                        items,
                        sibling_refs,
                        out,
                    );
                }
                if multi_module {
                    refuse_private_internal_interface_in_skeleton(
                        task.over(),
                        krate,
                        file,
                        &tree_path,
                        items,
                        offered.stated(),
                        out,
                    )?;
                }
                crate::hygiene::refuse_cost_table_unindexed(
                    task.over(),
                    krate,
                    file,
                    &tree_path,
                    items,
                    offered,
                    out,
                )?;
            }
            if let Some(raw_text) = read.text() {
                accepted_copies.push((tree_path, krate.path(file), raw_text.to_owned()));
            }
        }
    }
    Ok(())
}

/// Resolves the crate's Rust edition from its skeleton or package `Cargo.toml`, walking up to
/// any enclosing workspace `Cargo.toml`, falling back to `params` (`edition=...`) and then `"2024"`.
fn crate_rust_edition(
    krate: &Crate,
    files: &dyn fair_base::Files,
) -> Result<&'static str, LayerError> {
    let cargo_rel = fair_base::fixed!(InDeliverable, "Cargo.toml");
    for path in [krate.tree_path(&cargo_rel), krate.path(&cargo_rel)] {
        if let Some(manifest) = files.read_as::<Manifest>(&path)?.present().ok().flatten()
            && let Some(edition) = manifest.edition()
        {
            return Ok(edition);
        }
    }
    let mut dir = krate.folder().parent();
    while let Some(ancestor) = dir {
        let ws_path = cargo_rel.under(&ancestor);
        if let Some(manifest) = files
            .read_as::<Manifest>(&ws_path)?
            .present()
            .ok()
            .flatten()
            && let Some(edition) = manifest.edition()
        {
            return Ok(edition);
        }
        dir = ancestor.parent();
    }
    for param in krate.params() {
        if let Some(val) = param.strip_prefix("edition=") {
            match val {
                "2015" => return Ok("2015"),
                "2018" => return Ok("2018"),
                "2021" => return Ok("2021"),
                "2024" => return Ok("2024"),
                _ => {}
            }
        }
    }
    Ok("2024")
}

/// Appends guidance for non-`pub` `.fair` `interface` declarations held by this crate so skeleton
/// workers expose `pub(crate)` traits and dependency-injection constructors/seams for fake
/// injection in `adapters` tests without editing production AST.
fn push_internal_interface_guidance(over: &Over<'_>, body: &mut String) {
    let design = over.design();
    let names: Vec<String> = over
        .nodes()
        .filter_map(fair_lang::Part::as_node)
        .filter(|node| node.kind == fair_lang::PartKind::Interface && !design.node_is_pub(node.key))
        .map(|node| format!("`{}`", design.shown(node.key).cited()))
        .collect();
    if names.is_empty() {
        return;
    }
    let _ = writeln!(
        body,
        "\nInternal `.fair` interface(s) ({}): declare each as a `pub(crate)` trait with a `pub(crate)` dependency-injection constructor or seam (e.g. taking `impl Trait`, `&dyn Trait`, or a generic parameter) so `adapters` tests can inject fakes without modifying production code.",
        names.join(", ")
    );
}

/// Refuses any `trait` in `items` carrying a non-`pub` `.fair` `interface` when it is declared
/// module-private (not `pub`, `pub(crate)`, or `pub(super)`), which blocks sibling modules and
/// `adapters` tests from injecting fakes.
fn refuse_private_internal_interface_in_skeleton(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    stated: &[fair_layer::StatedRow],
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let design = over.design();
    let mut internal_iface_nodes: BTreeMap<NodeKey, String> = BTreeMap::new();
    for node in over.nodes().filter_map(fair_lang::Part::as_node) {
        if node.kind == fair_lang::PartKind::Interface && !design.node_is_pub(node.key) {
            internal_iface_nodes.insert(node.key, design.shown(node.key).cited().to_string());
        }
    }
    if internal_iface_nodes.is_empty() {
        return Ok(());
    }
    let carries = TieRole::code(CodeRole::CARRIES);
    let mut tied_trait_names: BTreeMap<String, String> = BTreeMap::new();
    for row in over.rows()? {
        if row.tie().role() == carries
            && let Some((node, Some(sym))) = row.tie().node_code_at(file)
            && let Some(label) = internal_iface_nodes.get(&node)
        {
            tied_trait_names.insert(sym.to_string(), label.clone());
        }
    }
    for row in stated.iter().filter(|r| !r.removes()) {
        if row.tie().role() == carries
            && let Some((node, Some(sym))) = row.tie().node_code_at(file)
            && let Some(label) = internal_iface_nodes.get(&node)
        {
            tied_trait_names.insert(sym.to_string(), label.clone());
        }
    }
    for (_, node) in krate.placed_at(file) {
        if let Some(label) = internal_iface_nodes.get(&node)
            && let Some((ident, _, _)) = krate.answer(node)
        {
            tied_trait_names
                .entry(ident.to_string())
                .or_insert_with(|| label.clone());
        }
    }
    for item in items.every() {
        if item.test() || item.kind() != ItemKind::TRAIT {
            continue;
        }
        let Some(name) = item.name().map(ToString::to_string) else {
            continue;
        };
        let Some(label) = tied_trait_names.get(&name) else {
            continue;
        };
        let toks: Vec<&str> = item.tokens().filter_map(|t| t.as_text()).collect();
        if !struct_is_visible_outside_module(&toks) {
            let msg = format!(
                "`{tree_path}` declares trait `{name}` for internal interface `{label}` as module-private; expose it as `pub(crate) trait {name}` with a `pub(crate)` dependency-injection seam so sibling modules and `adapters` tests can inject fakes"
            );
            out.refuse(fair_base::CitedText::from(&msg));
        }
    }
    Ok(())
}

/// A node an item of a file carries, by [`carriers_in`].
struct Carrier {
    node: NodeKey,
    /// The item's name.
    item: String,
    /// The kinds the item may be.
    kinds: &'static [ItemKind],
}

/// The nodes an item of `file` carries, by the crate's rows of `over` with `stated` applied: a node a `carries` row ties to the item in `file`, or one whose name the item has by [`crate::parts::named`] where a row places the node in `file` or no row places it anywhere.
///
/// # Errors
/// The rows do not read.
fn carriers_in(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    stated: &[fair_layer::StatedRow],
) -> Result<Vec<Carrier>, LayerError> {
    let (carries, places) = (
        TieRole::code(CodeRole::CARRIES),
        TieRole::code(CodeRole::PLACES),
    );
    let mut tied: BTreeSet<(NodeKey, String)> = BTreeSet::new();
    let mut here: BTreeSet<NodeKey> = BTreeSet::new();
    let mut tie_of = |tie: &fair_ties::Tie| {
        if (tie.role() == carries || tie.role() == places)
            && let Some((node, item)) = tie.node_code_at(file)
        {
            here.insert(node);
            if tie.role() == carries
                && let Some(item) = item
            {
                tied.insert((node, item.as_str().to_owned()));
            }
        }
    };
    for row in over.rows()? {
        tie_of(row.tie());
    }
    for row in stated.iter().filter(|row| !row.removes()) {
        tie_of(row.tie());
    }
    let mut found = Vec::new();
    for node in over.nodes().filter_map(fair_lang::Part::as_node) {
        let Some((name, kinds)) = crate::parts::named(node) else {
            continue;
        };
        let by_name = (here.contains(&node.key) || krate.placed_in(node.key).next().is_none())
            .then(|| name.to_string());
        let items = (tied.iter())
            .filter(|(one, _)| *one == node.key)
            .map(|(_, item)| item.clone());
        for item in items.chain(by_name) {
            found.push(Carrier {
                node: node.key,
                item,
                kinds,
            });
        }
    }
    Ok(found)
}

/// Refuses each item of `file`'s copy whose visibility does not reach a module the design reads its node from, and each field of a struct the design reads from a module that neither the field of its name nor a method of its name on the struct, in any module of the crate, reaches, by [`Crate::read_from`] and [`Crate::reaches`]; where the struct has no field of that name, its representation is its own, so each of its fields must reach. An item carries the nodes [`carriers_in`] gives.
fn refuse_unseen_reads(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let design = over.design();
    let carriers = carriers_in(over, krate, file, offered.stated())?;
    let others: OnceCell<Vec<(&InDeliverable, ReadFile)>> = OnceCell::new();
    let accessor_reaches = |owner: &str, field: &str, module: &InDeliverable| {
        let reaches_in = |at: &InDeliverable, items: &CodeItems| {
            (items.every()).any(|one| {
                !one.test()
                    && one.kind() == ItemKind::METHOD
                    && one.name().is_some_and(|own| own.to_string() == field)
                    && one
                        .symbol()
                        .is_some_and(|sym| symbol_belongs_to_struct(&sym.to_string(), owner))
                    && matches!(one.shape(), Some(ItemShape::Fn(sig)) if sig.has_receiver)
                    && krate.reaches(one.visibility(), at, module)
            })
        };
        reaches_in(file, items)
            || (others.get_or_init(|| {
                (krate.carried_modules())
                    .map(|(_, at)| at)
                    .filter(|at| *at != file)
                    .filter_map(|at| Some((at, module_copy(over, krate, at, offered.files())?)))
                    .collect()
            }))
            .iter()
            .any(|(at, read)| read.items().is_some_and(|items| reaches_in(at, items)))
    };
    for item in items.declared().filter(|item| !item.test()) {
        let Some(name) = item.name() else {
            continue;
        };
        let nodes = (carriers.iter())
            .filter(|one| one.kinds.contains(&item.kind()) && one.item == name.to_string())
            .map(|one| one.node);
        let fields = match item.shape() {
            Some(ItemShape::Fields { fields, .. }) => &fields[..],
            _ => &[],
        };
        for node in nodes {
            let read = krate.read_from(design, node, file);
            let unseen: BTreeMap<&InDeliverable, NodeKey> = (read.item.iter())
                .filter(|(module, _)| !krate.reaches(item.visibility(), file, module))
                .map(|(module, reader)| (module, *reader))
                .collect();
            if let Some((module, reader)) = unseen.first_key_value() {
                out.refuse(
                    fair_base::CitedText::new()
                        .text(&format!(
                            "`{tree_path}` declares `{name}` where {} cannot name it, but the design reads ",
                            ReadFrom::shown(unseen.keys().copied())
                        ))
                        .cite(node)
                        .text(&format!(" from there (in `{module}`, "))
                        .cite(*reader)
                        .text("); declare it `pub(crate)`, not `pub`: a `.fair` item that is not `pub` is seen across its crate"),
                );
            }
            for (field, from) in &read.fields {
                let field = field.to_string();
                let held = (fields.iter()).find(|one| {
                    one.name
                        .as_ref()
                        .is_some_and(|own| own.to_string() == field)
                });
                let unseen: BTreeMap<&InDeliverable, NodeKey> = (from.iter())
                    .filter(|(module, _)| {
                        let by_field = match held {
                            Some(one) => krate.reaches(one.visibility(), file, module),
                            None => (fields.iter())
                                .all(|one| krate.reaches(one.visibility(), file, module)),
                        };
                        !by_field && !accessor_reaches(&name.to_string(), &field, module)
                    })
                    .map(|(module, reader)| (module, *reader))
                    .collect();
                let Some((module, reader)) = unseen.first_key_value() else {
                    continue;
                };
                out.refuse(
                    fair_base::CitedText::new()
                        .text(&format!(
                            "`{tree_path}` declares the field `{field}` of `{name}` where {} cannot read it, and no `fn {field}` of `{name}` reaches there, but the design reads it on ",
                            ReadFrom::shown(unseen.keys().copied())
                        ))
                        .cite(node)
                        .text(&format!(" from there (in `{module}`, "))
                        .cite(*reader)
                        .text(&format!(
                            "); declare the field that holds it, or a `fn {field}` reading it, `pub(crate)`, not `pub`: `opaque` hides a field outside the crate, not outside its module"
                        )),
                );
            }
        }
    }
    Ok(())
}

/// Validates module declarations, surface boundaries, unreachable `pub`, cross-tile struct
/// constructibility/inspectability, and internal interface visibility for one skeleton copy.
#[expect(
    clippy::too_many_arguments,
    reason = "shares precomputed crate-wide places and sibling signature refs across modules"
)]
fn check_skeleton_copy_items(
    task: &TaskOver<'_, Crate>,
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    places: &SkeletonPlaces,
    multi_module: bool,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let (over, krate) = (task.over(), task.shape());
    let empty_children = BTreeMap::new();
    let added_children = places.added_children.get(file).unwrap_or(&empty_children);
    if let Some(refusal) = krate.mod_lines_refused_with(
        file,
        tree_path,
        (items, None),
        &places.emptied_files,
        added_children,
    ) {
        out.refuse(refusal);
    }
    if krate.adopted() {
        let empty = BTreeSet::new();
        let was = read_module(over, tree_path)?.and_then(ReadFile::items);
        crate::bodies::refuse_surface_leaks(task, offered, file, (was, items), &empty, out)?;
    }
    crate::bodies::refuse_unreachable_pub_in_skeleton(
        over,
        krate,
        file,
        items,
        offered.files(),
        out,
    )?;
    crate::hygiene::refuse_cost_table_unindexed(over, krate, file, tree_path, items, offered, out)?;
    refuse_unseen_reads(over, krate, file, tree_path, items, offered, out)?;
    if multi_module {
        refuse_unconstructible_struct_in_skeleton(file, tree_path, items, sibling_refs, out);
    }
    if multi_module {
        refuse_private_internal_interface_in_skeleton(
            over,
            krate,
            file,
            tree_path,
            items,
            offered.stated(),
            out,
        )?;
    }
    Ok(())
}

/// Checks required crate-root lints in the skeleton tree whenever an adopted crate's skeleton
/// task touches a crate root (`src/lib.rs`, `src/main.rs`, `src/app.rs`) or `Cargo.toml`.
fn check_skeleton_crate_lints(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    checked_files: &BTreeSet<InDeliverable>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let krate = task.shape();
    if !krate.adopted() {
        return Ok(());
    }
    let touched = checked_files
        .iter()
        .any(|f| crate::hygiene::is_lint_root_file(f) || crate::hygiene::is_manifest_file(f))
        || offered.changed().paths().any(|path| {
            InDeliverable::within(krate.tree(), path)
                .or_else(|| krate.file_of(path))
                .is_some_and(|f| {
                    crate::hygiene::is_lint_root_file(&f) || crate::hygiene::is_manifest_file(&f)
                })
        });
    if touched {
        crate::hygiene::refuse_missing_crate_lints_in_tree(
            task.over(),
            krate,
            offered.files(),
            out,
        )?;
    }
    Ok(())
}

/// Formats accepted skeleton copies canonically via `rustfmt` (with the crate's exact Rust edition,
/// falling back gracefully if `rustfmt` fails or is unavailable) and seeds missing/stub `src/` files.
fn format_and_seed_copies(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn fair_base::Files,
    accepted_copies: Vec<(RepoPath, RepoPath, String)>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let edition = crate_rust_edition(krate, files)?;
    for (tree_path, code_path, raw_text) in accepted_copies {
        let canonical = match fair_os::Disk::format_rust_source(&raw_text, edition) {
            Some(formatted) => {
                if formatted != raw_text {
                    out.write(tree_path, &StubText::new(formatted.clone()))?;
                }
                formatted
            }
            None => raw_text,
        };
        let existing = over.reading().read(&code_path)?;
        if existing.is_none_or(ReadFile::is_skeleton_stub) {
            out.write(code_path, &StubText::seeded(&canonical))?;
        }
    }
    Ok(())
}

/// The module `file` as the skeleton has it among `files`: its copy in the skeleton's tree, else its code.
fn module_copy(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    files: &dyn fair_base::Files,
) -> Option<ReadFile> {
    match over.reading().read_in(&krate.tree_path(file), files) {
        Ok(Some(read)) => Some(read),
        Ok(None) | Err(_) => over
            .reading()
            .read_in(&krate.path(file), files)
            .ok()
            .flatten(),
    }
}

/// Collects type identifier names referenced in non-test item signatures of each skeleton module
/// using `fair-code`'s parsed `ItemShape` AST.
fn collect_skeleton_type_refs(
    over: &Over<'_>,
    krate: &Crate,
    modules: &BTreeSet<InDeliverable>,
    files: &dyn fair_base::Files,
) -> BTreeMap<InDeliverable, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    for file in modules {
        let read = module_copy(over, krate, file, files);
        let Some(items) = read.as_ref().and_then(ReadFile::items) else {
            continue;
        };
        let mut refs = BTreeSet::new();
        for item in items.every() {
            if item.test() {
                continue;
            }
            let Some(shape) = item.shape() else {
                continue;
            };
            collect_shape_type_names(shape, &mut refs);
        }
        out.insert(file.clone(), refs);
    }
    out
}

/// Extracts every referenced type name from an `ItemShape` signature.
fn collect_shape_type_names(shape: &ItemShape, out: &mut BTreeSet<String>) {
    let mut add_ty = |ty: &fair_code::CodeType| {
        for path in ty.paths() {
            let last = path.last_name();
            if !last.is_empty() && last != "Self" {
                out.insert(last.to_owned());
            }
        }
    };
    match shape {
        ItemShape::Fn(sig) => {
            for param in &sig.params {
                add_ty(&param.ty);
            }
            if let Some(ret) = sig.gives() {
                add_ty(ret);
            }
        }
        ItemShape::Fields { fields, .. } => {
            for field in fields {
                add_ty(&field.ty);
            }
        }
        ItemShape::Alias { to, .. } | ItemShape::Value(to) => add_ty(to),
        ItemShape::Trait { supertraits, .. } => {
            for tr in supertraits {
                let last = tr.last_name();
                if !last.is_empty() {
                    out.insert(last.to_owned());
                }
            }
        }
        ItemShape::Impl(imp) => {
            add_ty(&imp.ty);
            if let Some(tr) = &imp.implements {
                let last = tr.last_name();
                if !last.is_empty() {
                    out.insert(last.to_owned());
                }
            }
        }
        ItemShape::Variants { .. } => {}
    }
}

/// Returns the names of every `pub` / `pub(crate)` / `pub(super)` struct in `items` that has
/// private fields, does not derive `Default`, and has no visible-outside-module function or method
/// in the same module returning it (or a local enum wrapping it).
fn unconstructible_struct_names(items: &CodeItems) -> Vec<String> {
    let mut enum_fields: Vec<(String, &fair_code::CodeType)> = Vec::new();
    for item in items.every() {
        if item.test() || item.kind() != ItemKind::ENUM {
            continue;
        }
        let Some(enum_name) = item.name().map(ToString::to_string) else {
            continue;
        };
        for variant in item.members() {
            if let Some(ItemShape::Fields { fields, .. }) = variant.shape() {
                for field in fields {
                    enum_fields.push((enum_name.clone(), &field.ty));
                }
            }
        }
    }

    let mut out = Vec::new();
    let empty_enums = BTreeSet::new();
    for item in items.every() {
        if item.test() || item.kind() != ItemKind::STRUCT {
            continue;
        }
        let Some(name) = item.name().map(ToString::to_string) else {
            continue;
        };
        let name = name.as_str();
        let toks: Vec<&str> = item.tokens().map(|t| t.as_text().unwrap_or("_")).collect();
        if !struct_is_visible_outside_module(&toks)
            || item.derives_default()
            || struct_derives_default(&toks)
            || !struct_has_private_field(&toks)
        {
            continue;
        }
        let wrapping_enums: BTreeSet<&str> = enum_fields
            .iter()
            .filter(|(_, ty)| code_type_constructs_target(ty, name, &empty_enums, false))
            .map(|(ename, _)| ename.as_str())
            .collect();
        let has_ctor = items.every().any(|other| {
            !other.test()
                && (other.kind() == ItemKind::FUNCTION || other.kind() == ItemKind::METHOD)
                && fn_is_visible_outside_module(other)
                && fn_returns_target(other, name, &wrapping_enums)
        });
        if !has_ctor {
            out.push(name.to_owned());
        }
    }
    out
}

/// Returns `(struct_name, referencing_siblings)` for any `pub` / `pub(crate)` / `pub(super)` struct
/// in `items` that has exclusively private fields (zero visible fields), is referenced in a sibling
/// module's stub signatures, and has zero visible-outside-module accessors/methods/trait-impls in
/// its defining module.
fn uninspectable_sibling_structs(
    file: &InDeliverable,
    items: &CodeItems,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for item in items.every() {
        if item.test() || item.kind() != ItemKind::STRUCT {
            continue;
        }
        let Some(name) = item.name().map(ToString::to_string) else {
            continue;
        };
        let toks: Vec<&str> = item.tokens().map(|t| t.as_text().unwrap_or("_")).collect();
        if !struct_is_visible_outside_module(&toks) || !struct_all_fields_private(&toks) {
            continue;
        }
        let referencing: Vec<String> = sibling_refs
            .iter()
            .filter(|(other, names)| *other != file && names.contains(&name))
            .map(|(other, _)| other.to_string())
            .collect();
        if referencing.is_empty() {
            continue;
        }
        if !has_visible_inspector(items, &name) {
            out.push((name, referencing));
        }
    }
    out
}

/// Refuses any `pub` / `pub(crate)` / `pub(super)` struct in a multi-module skeleton copy that:
/// 1. Has private fields, does not derive `Default`, and has no visible constructor returning it
///    (or a local enum wrapping it).
/// 2. Has all-private fields, is referenced in a sibling module's stub signatures, and exposes zero
///    visible accessors/inspectors to sibling modules.
fn refuse_unconstructible_struct_in_skeleton(
    file: &InDeliverable,
    tree_path: &RepoPath,
    items: &CodeItems,
    sibling_refs: &BTreeMap<InDeliverable, BTreeSet<String>>,
    out: &mut Writing<'_, Accepting>,
) {
    let unconstructible = unconstructible_struct_names(items);
    let flagged: BTreeSet<&str> = unconstructible.iter().map(String::as_str).collect();
    for name in &unconstructible {
        let msg = format!(
            "`{tree_path}` declares `{name}` with private fields and no visible constructor in `{file}`; declare a `pub(crate)` constructor in `{tree_path}` so sibling `bodies` tiles can construct `{name}` without exposing fields"
        );
        out.refuse(fair_base::CitedText::from(&msg));
    }
    for (name, siblings) in uninspectable_sibling_structs(file, items, sibling_refs) {
        if flagged.contains(name.as_str()) {
            continue;
        }
        let msg = format!(
            "`{tree_path}` declares `{name}` with all-private fields and no visible accessors in `{file}`, while sibling module(s) {} reference `{name}` in stub signatures; expose narrow `pub(crate)`/`pub(super)` accessors in `{tree_path}`",
            siblings.join(", ")
        );
        out.refuse(fair_base::CitedText::from(&msg));
    }
}

/// Whether `item` (a function or method) is visible outside its module: either it carries `pub` /
/// `pub(crate)` / `pub(super)` / `pub(in ...)`, or it is a trait-impl method (`<Type as Trait>::...`).
fn fn_is_visible_outside_module(item: &CodeItem) -> bool {
    if item
        .symbol()
        .is_some_and(|sym| sym.to_string().starts_with('<'))
    {
        return true;
    }
    let toks: Vec<&str> = item.tokens().map(|t| t.as_text().unwrap_or("_")).collect();
    struct_is_visible_outside_module(&toks)
}

/// Whether a method symbol belongs to an inherent or trait `impl` for `struct_name`,
/// including concrete generic impls such as `Wrapper<String>::get` or
/// `<Wrapper<String> as Display>::fmt`.
fn symbol_belongs_to_struct(sym: &str, struct_name: &str) -> bool {
    if let Some(rest) = sym.strip_prefix(struct_name) {
        return rest.starts_with("::") || rest.starts_with('<');
    }
    if let Some(rest) = sym
        .strip_prefix('<')
        .and_then(|s| s.strip_prefix(struct_name))
    {
        return rest.starts_with(' ') || rest.starts_with('<');
    }
    false
}

/// Whether `items` declares at least one visible-outside-module accessor or inspector for `struct_name`:
/// - a visible inherent method on `struct_name` taking a receiver (`self`, `&self`, `&mut self`),
/// - a trait-impl method on `struct_name` taking a receiver or implementing `From<struct_name>`, or
/// - a visible free function taking `struct_name` as a parameter.
fn has_visible_inspector(items: &CodeItems, struct_name: &str) -> bool {
    items.every().any(|other| {
        if other.test() {
            return false;
        }
        if other.kind() == ItemKind::METHOD && fn_is_visible_outside_module(other) {
            let sym = other.symbol().map_or_default(ToString::to_string);
            if symbol_belongs_to_struct(&sym, struct_name)
                && let Some(ItemShape::Fn(sig)) = other.shape()
                && sig.has_receiver
            {
                return true;
            }
        }
        if (other.kind() == ItemKind::FUNCTION || other.kind() == ItemKind::METHOD)
            && fn_is_visible_outside_module(other)
            && let Some(ItemShape::Fn(sig)) = other.shape()
        {
            return sig.params.iter().any(|param| {
                param
                    .ty
                    .paths()
                    .iter()
                    .any(|p| p.last_name() == struct_name)
            });
        }
        false
    })
}

/// Returns `(field_tokens, closing_delimiter)` for a braced or tuple struct, ignoring parentheses
/// inside `<...>` generic bounds or after a `where` clause (such as `where F: Fn(usize) -> bool`).
fn struct_field_body<'a>(toks: &'a [&'a str]) -> Option<(&'a [&'a str], &'static str)> {
    let head = skip_outer_attrs(toks);
    let struct_pos = head.iter().position(|&t| t == "struct")?;
    let mut i = struct_pos + 1;
    let mut angle = 0usize;
    let mut in_where = false;
    while i < head.len() {
        match head[i] {
            "<" => angle += 1,
            ">" => angle = angle.saturating_sub(1),
            "where" if angle == 0 => in_where = true,
            "{" if angle == 0 => return Some((&head[i + 1..], "}")),
            "(" if angle == 0 && !in_where => return Some((&head[i + 1..], ")")),
            ";" if angle == 0 => return None,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Whether a struct has at least one field and every field is module-private (`!pub` or `pub(self)`).
fn struct_all_fields_private(toks: &[&str]) -> bool {
    struct_field_body(toks).is_some_and(|(body, close)| field_list_all_private(body, close))
}

fn field_list_all_private(body: &[&str], close: &str) -> bool {
    let mut i = 0;
    let mut depth = 0usize;
    let mut at_field_start = true;
    let mut field_count = 0usize;
    while i < body.len() {
        let tok = body[i];
        if depth == 0 && tok == close {
            return field_count > 0;
        }
        if depth == 0 && at_field_start {
            if tok == "#" && body.get(i + 1) == Some(&"[") {
                i += 2;
                let mut adepth = 1usize;
                while i < body.len() && adepth > 0 {
                    match body[i] {
                        "[" => adepth += 1,
                        "]" => adepth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
                continue;
            }
            field_count += 1;
            let is_pub = tok == "pub"
                && !(body.get(i + 1) == Some(&"(")
                    && body.get(i + 2) == Some(&"self")
                    && body.get(i + 3) == Some(&")"));
            if is_pub {
                return false;
            }
            at_field_start = false;
        }
        match tok {
            "(" | "[" | "{" | "<" => depth += 1,
            ")" | "]" | "}" | ">" => depth = depth.saturating_sub(1),
            "," if depth == 0 => at_field_start = true,
            _ => {}
        }
        i += 1;
    }
    field_count > 0
}

/// Skips leading outer attributes (`#[...]`) and returns the slice starting at the item header.
fn skip_outer_attrs<'a>(toks: &'a [&'a str]) -> &'a [&'a str] {
    let mut i = 0;
    while toks.get(i) == Some(&"#") && toks.get(i + 1) == Some(&"[") {
        i += 2;
        let mut depth = 1usize;
        while i < toks.len() && depth > 0 {
            match toks[i] {
                "[" => depth += 1,
                "]" => depth -= 1,
                _ => {}
            }
            i += 1;
        }
    }
    &toks[i..]
}

fn struct_is_visible_outside_module(toks: &[&str]) -> bool {
    let head = skip_outer_attrs(toks);
    if head.first() != Some(&"pub") {
        return false;
    }
    !(head.get(1) == Some(&"(") && head.get(2) == Some(&"self") && head.get(3) == Some(&")"))
}

fn struct_derives_default(toks: &[&str]) -> bool {
    let mut i = 0;
    while toks.get(i) == Some(&"#") && toks.get(i + 1) == Some(&"[") {
        i += 2;
        let start = i;
        let mut depth = 1usize;
        while i < toks.len() && depth > 0 {
            match toks[i] {
                "[" => depth += 1,
                "]" => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        let inner = &toks[start..i.saturating_sub(1)];
        if inner.first() == Some(&"derive") && inner.contains(&"Default") {
            return true;
        }
    }
    false
}

fn struct_has_private_field(toks: &[&str]) -> bool {
    struct_field_body(toks).is_some_and(|(body, close)| field_list_has_private(body, close))
}

fn field_list_has_private(body: &[&str], close: &str) -> bool {
    let mut i = 0;
    let mut depth = 0usize;
    let mut at_field_start = true;
    while i < body.len() {
        let tok = body[i];
        if depth == 0 && tok == close {
            return false;
        }
        if depth == 0 && at_field_start {
            if tok == "#" && body.get(i + 1) == Some(&"[") {
                i += 2;
                let mut adepth = 1usize;
                while i < body.len() && adepth > 0 {
                    match body[i] {
                        "[" => adepth += 1,
                        "]" => adepth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
                continue;
            }
            let is_pub = tok == "pub"
                && !(body.get(i + 1) == Some(&"(")
                    && body.get(i + 2) == Some(&"self")
                    && body.get(i + 3) == Some(&")"));
            if !is_pub {
                return true;
            }
            at_field_start = false;
        }
        match tok {
            "(" | "[" | "{" | "<" => depth += 1,
            ")" | "]" | "}" | ">" => depth = depth.saturating_sub(1),
            "," if depth == 0 => at_field_start = true,
            _ => {}
        }
        i += 1;
    }
    false
}

fn fn_returns_target(item: &CodeItem, struct_name: &str, wrapping_enums: &BTreeSet<&str>) -> bool {
    let belongs_to_struct = item
        .symbol()
        .is_some_and(|sym| symbol_belongs_to_struct(&sym.to_string(), struct_name));
    if let Some(ItemShape::Fn(sig)) = item.shape() {
        return sig.gives().is_some_and(|ret| {
            code_type_constructs_target(ret, struct_name, wrapping_enums, belongs_to_struct)
        });
    }
    // Macro-expanded functions carry no parsed ItemShape; fall back to return-type tokens.
    let toks: Vec<&str> = item.tokens().filter_map(|t| t.as_text()).collect();
    let Some(arrow) = toks.iter().position(|&t| t == "->") else {
        return false;
    };
    let ret = &toks[arrow + 1..];
    let end = ret
        .iter()
        .position(|&t| matches!(t, "{" | ";" | "where"))
        .unwrap_or(ret.len());
    let ret_ty = &ret[..end];
    ret_ty
        .iter()
        .any(|&t| t == struct_name || wrapping_enums.contains(t))
        || (belongs_to_struct && ret_ty.contains(&"Self"))
}

fn code_type_constructs_target(
    ty: &fair_code::CodeType,
    struct_name: &str,
    wrapping_enums: &BTreeSet<&str>,
    belongs_to_struct: bool,
) -> bool {
    match ty {
        fair_code::CodeType::Path(path) => {
            let last = path.last_name();
            if last == struct_name
                || wrapping_enums.contains(last)
                || (belongs_to_struct && path.is_self())
            {
                return true;
            }
            path.args().iter().any(|arg| {
                code_type_constructs_target(arg, struct_name, wrapping_enums, belongs_to_struct)
            }) || path.item_binding().is_some_and(|item_ty| {
                code_type_constructs_target(item_ty, struct_name, wrapping_enums, belongs_to_struct)
            })
        }
        fair_code::CodeType::Slice { of: inner, .. } => {
            code_type_constructs_target(inner, struct_name, wrapping_enums, belongs_to_struct)
        }
        fair_code::CodeType::Tuple(parts) => parts.iter().any(|part| {
            code_type_constructs_target(part, struct_name, wrapping_enums, belongs_to_struct)
        }),
        fair_code::CodeType::Bounds(traits) => traits.iter().any(|tr| {
            tr.args().iter().any(|arg| {
                code_type_constructs_target(arg, struct_name, wrapping_enums, belongs_to_struct)
            }) || tr.item_binding().is_some_and(|item_ty| {
                code_type_constructs_target(item_ty, struct_name, wrapping_enums, belongs_to_struct)
            })
        }),
        fair_code::CodeType::Ref { .. }
        | fair_code::CodeType::Param(_)
        | fair_code::CodeType::Never
        | fair_code::CodeType::Unread => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_visibility_default_and_private_field_checks_work() {
        let priv_fields = [
            "pub",
            "struct",
            "TiesMeeting",
            "{",
            "groups",
            ":",
            "usize",
            ",",
            "}",
        ];
        assert!(struct_is_visible_outside_module(&priv_fields));
        assert!(!struct_derives_default(&priv_fields));
        assert!(struct_has_private_field(&priv_fields));

        let pub_crate_fields = [
            "pub",
            "struct",
            "TiesMeeting",
            "{",
            "pub",
            "(",
            "crate",
            ")",
            "groups",
            ":",
            "usize",
            ",",
            "}",
        ];
        assert!(struct_is_visible_outside_module(&pub_crate_fields));
        assert!(!struct_has_private_field(&pub_crate_fields));

        let derived = [
            "#",
            "[",
            "derive",
            "(",
            "Clone",
            ",",
            "Default",
            ")",
            "]",
            "pub",
            "struct",
            "TiesTable",
            "{",
            "rows",
            ":",
            "usize",
            "}",
        ];
        assert!(struct_is_visible_outside_module(&derived));
        assert!(struct_derives_default(&derived));
    }

    #[test]
    fn where_clause_fn_bound_is_not_misparsed_as_private_tuple_struct() {
        let runner = [
            "pub", "struct", "Runner", "<", "F", ">", "where", "F", ":", "Fn", "(", "usize", ")",
            "->", "bool", "{", "pub", "(", "crate", ")", "f", ":", "F", "}",
        ];
        assert!(struct_is_visible_outside_module(&runner));
        assert!(!struct_has_private_field(&runner));
        assert!(!struct_all_fields_private(&runner));

        let runner_private = [
            "pub", "struct", "Runner", "<", "F", ">", "where", "F", ":", "Fn", "(", "usize", ")",
            "->", "bool", "{", "f", ":", "F", "}",
        ];
        assert!(struct_has_private_field(&runner_private));
        assert!(struct_all_fields_private(&runner_private));

        let tuple_with_where = [
            "pub", "struct", "Wrap", "<", "F", ">", "(", "pub", "(", "crate", ")", "F", ")",
            "where", "F", ":", "Fn", "(", "usize", ")", ";",
        ];
        assert!(!struct_has_private_field(&tuple_with_where));
        assert!(!struct_all_fields_private(&tuple_with_where));
    }

    #[test]
    fn symbol_belongs_to_struct_matches_plain_and_concrete_generic_impls() {
        assert!(symbol_belongs_to_struct("Wrapper::get", "Wrapper"));
        assert!(symbol_belongs_to_struct("Wrapper<String>::get", "Wrapper"));
        assert!(symbol_belongs_to_struct(
            "<Wrapper as Display>::fmt",
            "Wrapper"
        ));
        assert!(symbol_belongs_to_struct(
            "<Wrapper<String> as Display>::fmt",
            "Wrapper"
        ));
        assert!(!symbol_belongs_to_struct("WrapperExt::get", "Wrapper"));
        assert!(!symbol_belongs_to_struct(
            "<WrapperExt as Display>::fmt",
            "Wrapper"
        ));
    }

    fn parse_rust_items(files: &[(&str, &str)], target: &str) -> CodeItems {
        use fair_form::Whole;
        use fair_layer::Target as _;
        use fair_layer::engine::InUse;
        use fair_os::{Disk, Scratch, WholeFile as _};
        use fair_project::{Folder, GitCaller, Identity, Opening};
        use std::time::Duration;

        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_SKEL_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        let design = root.join("design/project.fair");
        Disk::make_dir(design.parent().expect("parent")).expect("mkdir");
        design
            .write_whole(&Whole("# fair 1.0\n".to_owned()))
            .expect("write");
        for (rel, text) in files {
            let full = root.join(rel);
            Disk::make_dir(full.parent().expect("parent")).expect("mkdir");
            full.write_whole(&Whole((*text).to_owned())).expect("write");
        }
        let folder = Folder::read(&root.join("design"), &opening).expect("read design");
        let at = folder.at().expect("at");
        at.reading()
            .read(&target.parse::<RepoPath>().expect("repo path"))
            .expect("read")
            .expect("present")
            .items()
            .expect("parsed items")
            .clone()
    }

    #[test]
    fn concrete_generic_impl_satisfies_constructor_and_inspector_checks() {
        let src = "\
pub struct Wrapper<T> {
    inner: T,
}
impl Wrapper<String> {
    pub(crate) fn new(inner: String) -> Self {
        todo!()
    }
    pub(crate) fn get(&self) -> &str {
        todo!()
    }
}
pub struct DisplayOnly<T> {
    inner: T,
}
impl DisplayOnly<String> {
    pub(crate) fn new(inner: String) -> Self {
        todo!()
    }
}
impl std::fmt::Display for DisplayOnly<String> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}
";
        let items = parse_rust_items(&[("wrap.rs", src)], "wrap.rs");
        assert!(
            unconstructible_struct_names(&items).is_empty(),
            "concrete generic impl constructors must satisfy constructibility"
        );
        assert!(has_visible_inspector(&items, "Wrapper"));
        assert!(has_visible_inspector(&items, "DisplayOnly"));
    }

    #[test]
    fn write_prompt_stays_under_250_words() {
        let words = WRITE.split_whitespace().count();
        assert!(
            words < 250,
            "skeleton WRITE prompt grew to {words} words (limit < 250)"
        );
        assert!(!WRITE.contains("Bash"));
        assert!(WRITE.contains("std::iter::from_fn(|| todo!())"));
        assert!(WRITE.contains("zero prose comments"));
        assert!(WRITE.contains("// fair-skeleton-stub"));
        assert!(WRITE.contains("`comments` pass"));
        assert!(WRITE.contains("Never cite design or layer paths"));
    }

    #[test]
    fn empty_iterator_stub_is_detected_while_from_fn_todo_is_accepted() {
        let bad_src = "pub fn items() -> impl Iterator<Item = i32> { std::iter::empty() }\n";
        let good_src =
            "pub fn items() -> impl Iterator<Item = i32> { std::iter::from_fn(|| todo!()) }\n";
        let bad_items = parse_rust_items(&[("bad.rs", bad_src)], "bad.rs");
        let good_items = parse_rust_items(&[("good.rs", good_src)], "good.rs");
        let has_empty = |items: &CodeItems| {
            items.every().any(|item| {
                !item.test()
                    && [ItemKind::FUNCTION, ItemKind::METHOD].contains(&item.kind())
                    && item.referenced_paths().any(|segs| {
                        let clean: Vec<&str> = segs
                            .iter()
                            .map(String::as_str)
                            .filter(|s| !s.is_empty() && *s != "::")
                            .collect();
                        clean.ends_with(&["iter", "empty"])
                    })
            })
        };
        assert!(has_empty(&bad_items));
        assert!(!has_empty(&good_items));
    }

    #[test]
    fn pub_constructor_returning_named_type_and_wrapping_enum_satisfy_constructibility() {
        let src = r"
pub struct CommitSpan<'a> {
    prior: &'a str,
}

impl<'a> CommitSpan<'a> {
    #[must_use]
    pub fn new(prior: &'a str) -> CommitSpan<'a> {
        todo!()
    }
}

pub struct OptionSelf {
    inner: usize,
}

impl OptionSelf {
    pub fn maybe() -> Option<Self> {
        todo!()
    }
}

pub struct ArrayBuilt {
    inner: usize,
}

pub fn pair() -> [ArrayBuilt; 2] {
    todo!()
}

pub struct BoxedSlice {
    inner: usize,
}

pub fn boxed_slice() -> Box<[BoxedSlice]> {
    todo!()
}

pub struct IntoBuilt {
    inner: usize,
}

pub fn into_built() -> impl Into<IntoBuilt> {
    todo!()
}

pub struct TiesMeeting {
    groups: usize,
}

pub enum TiesMerged {
    Same,
    Met { meeting: TiesMeeting },
}

pub fn merge_tables() -> TiesMerged {
    todo!()
}

pub struct OnlyBorrowed {
    inner: usize,
}

impl OnlyBorrowed {
    pub fn as_ref(&self) -> &OnlyBorrowed {
        todo!()
    }
}

pub struct BorrowedSlice {
    inner: usize,
}

pub fn slice_ref(items: &[BorrowedSlice]) -> &[BorrowedSlice] {
    todo!()
}

pub struct BorrowedInEnum {
    inner: usize,
}

pub enum BorrowWrap<'a> {
    Ref(&'a BorrowedInEnum),
}

pub fn borrow_wrap<'a>(item: &'a BorrowedInEnum) -> BorrowWrap<'a> {
    todo!()
}

pub struct SelfRefTuple(Option<Box<SelfRefTuple>>);
";
        let items = parse_rust_items(&[("follow.rs", src)], "follow.rs");
        let unconstructible = unconstructible_struct_names(&items);
        for ok in [
            "CommitSpan",
            "OptionSelf",
            "ArrayBuilt",
            "BoxedSlice",
            "IntoBuilt",
            "TiesMeeting",
        ] {
            assert!(
                !unconstructible.iter().any(|n| n == ok),
                "{ok} must satisfy constructibility: {unconstructible:?}"
            );
        }
        for bad in [
            "OnlyBorrowed",
            "BorrowedSlice",
            "BorrowedInEnum",
            "SelfRefTuple",
        ] {
            assert!(
                unconstructible.iter().any(|n| n == bad),
                "{bad} must be flagged as unconstructible: {unconstructible:?}"
            );
        }
    }

    #[test]
    fn skeleton_takes_findings_and_documents_sibling_seam_reporting() {
        let skel = Skeleton::new();
        assert!(skel.facts().takes_findings);
        assert!(WRITE.contains("concrete edit needed") && WRITE.contains("`targets`"));
    }
}
