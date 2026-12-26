//! The bodies, a crate's third layer: the crate's code, each module
//! written from its copy in the skeleton's tree and the nodes placed in it,
//! with the rows that tie its items to them. It runs the crate's checks
//! before it accepts a result, takes the holds that name no layer, and
//! judges the `carries`, `tests` and `none` rows a person edits.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    FileOf, FilesAs as _, FindingKind, InDeliverable, NodeKey, PartKey, RepoEntry, RepoPath,
    RowKey, Tier, Word as _,
};
use fair_code::{
    CodeIdent, CodeItem, CodeItems, Fingerprint, ItemKey, ItemShape, Manifest, ReadFile, Symbol,
};
use fair_layer::{
    Accepting, AtLanding, Audits, BriefText, ChangedFiles, CriticFinding, Direction, Findings,
    HandEdit, Index, LandOver, Layer, LayerError, LayerFacts, Noted, Offered, OrderFacts, Over,
    PartRead, Reads, ReadsEdits, Referrers, ResultWakes, RowAt, RunsTasks, ShapeMoved, Steps,
    TaskOver, TaskWhy, Token, UnitKey, Units, Unrealized, Writing,
};
use fair_rust_tests::named_outside;
use fair_ties::{CodeRole, Tie, TieRole};

use crate::kinds::{Referable, RequiresTie, SkeletonClass, SkeletonDeclared};
use crate::krate::{
    CodeUnit, Crate, CrateOf, dead_items_clause, read_module, refuse_kept_citations_in,
    refuse_unrealized, unshown,
};
use crate::manifest::{forbidden, imported_crates};
use crate::module_map::UNREALIZED;
use crate::scope::ChangeScope;
use crate::stages::CodeLayer;
use crate::target::CodeFinding;

/// The units one tile of the bodies holds: one per carried module, and the manifest.
const ROOM: usize = 8;

/// The nodes one bodies carry task newly writes at most, an interim number: placed nodes no `carries` row names an item of the code for, and nodes whose code no land showed carries them as they now read.
const TASK_ROOM: usize = 15;

/// What a carry's brief says of the code.
const WRITE: &str = "\nRules for implementing bodies:\n\
- Replace every `todo!()` stub from each skeleton copy, update changed items, and add needed private helpers, types, and imports. Keep unrelated bodies and tests intact.\n\
- Write clean Pass 1 Rust: honor `.fair` semantics at runtime boundaries (bounds, errors, ordering, edge cases), avoid super-linear loops, repeated loop work, and unnecessary copies, reuse upstream derives/helpers, and encapsulate fields behind narrow seams. Never leave stubs: if blocked, report a finding and call `ask`.\n\
- Avoid standalone `pub` spec-mirror helpers, glob re-exports, or shadow state-machine enums (carry `machine` specs with real state). Preserve crate-root `#![forbid(...)]`/`#![deny(...)]`, `clippy.toml` boundaries, and typed error payloads.\n\
- Write zero `///` or `//!` doc comments except clap's `///` help (`comments` pass writes docs). Add terse inline `//` notes only on surprising code invariants or traps. Never cite design or layer paths.\n\
- Run no timing/load tests or `[patch]`/`[replace]`/proc-macro manifest edits. Shell is disabled (host formats `.rs`): run the `check` tool (`compile`, targeted `test`, `verify`, declared checks) before `submit`.\n";

/// What a carry's brief says of the code's surface, after [`WRITE`], where its files are written fresh.
const WRITE_FRESH: &str = "- Design, consumers, and checks override incomplete stubs: adjust fields, constructors, trait impls, signatures, and visibility (`pub`, `pub(crate)`, private). In `.fair`, `pub` is design visibility, not a Rust export.\n";

/// What a carry's brief says of the code's surface, after [`WRITE`], where its files stood before.
const WRITE_KEPT: &str = "- This code stood before the task: change only the code that carries the nodes this change added or changed. Leave every other item's signature, visibility, derives, behaviour and tests as they are, whatever else you would improve; the host refuses a result that changes them.\n";

/// What a carry's brief says of the rows, after [`WRITE`], for a crate no `deliver.verify` covers.
const WRITE_TIES: &str = "- Ties: state `carries` rows with crate-relative paths and qualified names (`Type::method`, `<Type as Trait>::method`) for specific `.fair` nodes (including child `rule`/`op`/`transition`/`effect`/`case` keys), plus `tests` rows for rule tests. Omit `reason` on `carries`. Tie every placed node, never `none`.\n";

/// What a carry's brief says of the files the task may write.
fn grant() -> String {
    let kind = fair_base::Word::word(&fair_base::ReportKind::CONCRETE_EDIT_NEEDED);
    format!(
        "\nWrite only the files listed above and the other files of your tile. Other tiles write the crate's other modules against the compiling skeleton stubs already in `src/`. Remove any leading `// fair-skeleton-stub` marker line from every module you implement. Put any needed implementation structs, trait impls, and helpers in the existing modules of your tile rather than asking for a new file. If a compile or check error comes from a sibling module outside your tile (or if the design genuinely requires a new module outside your tile), do not work around it with stubs or duplicate items: report a `{kind}` finding targeting that sibling file path with the exact error or needed signature change so the host wakes that tile, and finish what your own files carry.\n"
    )
}

/// Extra tie requirement shown when the crate is `adopted = true`.
const WRITE_ADOPTED: &str = "This crate is adopted: every non-test type, trait, constant, static, standalone function, and inherent or trait method in `src/` must have at least one explicit `carries` tie in your submitted rows so `check design` reports zero `code.dangling` errors (tie each method to the specific `.fair` nodes, including child `rule`, `op`, `transition`, `effect`, and `case` keys, that govern its behavior).\n";

/// What a carry back's brief says of an edit of the code.
const BACK: &str = "\nA person hand-edited this code. Carry what the edit says upward into the `.fair` design:\n\
- If the edit changes or fixes a public signature, constant value, error condition, or observable behavior that `.fair` does not yet state, add the missing `.fair` declaration (`const`, `fn`, or `rule`) and re-tie the edited item to it, even if the item previously sat under a broad parent tie.\n\
- If the edit changes behavior already stated by a tied `.fair` node, update that node to match.\n\
- Remove a design node only where the edit clearly means the crate no longer provides that behavior.\n\
- Leave `.fair` unchanged only for strictly internal refactors that do not alter any public signature, constant value, error case, or observable behavior. If a changed public item genuinely cannot be modeled in `.fair`, submit a finding explaining why instead of silently returning no design edits.\n\
- Downstream verification suites (`verify/`) and documentation regenerate automatically from `.fair` once your design update lands. State any tie rows the edit adds or changes with your result (every non-test item and every `#[test]` in an adopted crate must be tied, and omit `reason` on `carries` rows).\n";

/// What a finish's brief says of an edit of the code.
const FINISH: &str = "\nA person edited this code. Bring the edit to the design's standard within the files you may write, and state with your result each place the finished code departs from the design.\n";

/// Holistic engineering review standard used as post-carry oversight against the same principles
/// given to Pass 1 workers.
const AUDIT_STANDARD: &str = "\nHolistic Review Standard (oversight against the Pass 1 engineering bar):\n\
- Spec-to-Rust fidelity: verify behavior matches the `.fair` specification, including places where Rust runtime semantics (numeric bounds, error classification, ordering, boundary inputs, invariants) can diverge from mathematical `.fair` specs.\n\
- Algorithmic and resource soundness: check for avoidable super-linear paths, redundant work inside loops, and unnecessary full-structure copies where indexed lookups, streaming, or borrowed views fit.\n\
- Encapsulation and workspace reuse: check that internal state stays encapsulated behind narrow seams, modules stay cohesive with zero dead helpers or `#[allow]` attributes, and the crate reuses listed upstream workspace derives, macros, traits, and helpers instead of reimplementing them.\n\
- Verification honesty: verify tests exercise real public behavior and edge cases rather than tautologies, trivial derives, or broken expectations.\n";

/// The bodies layer of a crate: planned, a standard worker, after the skeleton; it runs the crate's checks, takes findings that ask for an edit of its outputs, and judges and states the rows that tie code to nodes.
pub(crate) struct BodiesLayer {
    facts: LayerFacts,
}

impl BodiesLayer {
    /// The layer `bodies`.
    pub(crate) fn new() -> BodiesLayer {
        let mut facts = LayerFacts::new(CodeLayer::Bodies.name());
        facts.tier = Some(Tier::STANDARD);
        facts.room = ROOM;
        facts.task_room = TASK_ROOM;
        facts.upstream = vec![CodeLayer::Skeleton.name()];
        facts.rows.reads = [CodeRole::PLACES, CodeRole::CARRIES, CodeRole::TESTS]
            .map(TieRole::code)
            .into();
        facts.rows.judges = TieRole::TIED.into();
        facts.rows.states = TieRole::TIED.into();
        facts.result_wakes = ResultWakes::UnlessStanding;
        facts.takes_findings = true;
        facts.runs_checks = true;
        facts.runs_compile = true;
        facts.defers_doc_lints = true;
        BodiesLayer { facts }
    }
}

/// The source item of each symbol `file` holds that other code may name, with its fingerprint.
fn referable(file: Option<&ReadFile>) -> BTreeMap<Symbol, Fingerprint> {
    let items = file.and_then(ReadFile::items);
    (items.into_iter().flat_map(CodeItems::every))
        .filter(|item| item.kind().facts::<Referable>().0)
        .filter_map(|item| Some((item.symbol()?.clone(), item.fingerprint())))
        .collect()
}

/// Strips leading module path segments (`ident::`) inside a Rust type or trait path while leaving
/// generic delimiters, lifetimes, and references intact.
fn strip_path_qualifiers(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b':' && bytes[i + 1] == b':' {
                i += 2;
                continue;
            }
            out.push_str(&input[start..i]);
        } else {
            let ch = input[i..].chars().next().unwrap_or_default();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Normalizes a Rust `Symbol` for skeleton-to-code comparison so trait impls written with imported
/// vs qualified trait or receiver paths (for example `<T as fair_form::Print>::print` vs
/// `<T as Print>::print`) match regardless of `use` imports.
fn canonical_symbol_key(symbol: &Symbol) -> String {
    let raw = symbol.to_string();
    let Some(rest) = raw.strip_prefix('<') else {
        return raw;
    };
    let Some((header, tail)) = rest.split_once(">::") else {
        return raw;
    };
    let Some((receiver, trait_path)) = header.split_once(" as ") else {
        return raw;
    };
    format!(
        "<{} as {}>::{tail}",
        strip_path_qualifiers(receiver),
        strip_path_qualifiers(trait_path),
    )
}

/// Extracts `(type_name, trait_name)` from a canonicalized trait-impl symbol such as
/// `<Link as Display>::fmt` or `<Tie<'a> as From<CodeRole>>::from`.
fn trait_impl_pair(canonical_key: &str) -> Option<(String, String)> {
    let rest = canonical_key.strip_prefix('<')?;
    let (header, _) = rest.split_once(">::")?;
    let (receiver, trait_path) = header.split_once(" as ")?;
    let base = |s: &str| {
        s.split('<')
            .next()
            .unwrap_or(s)
            .trim_start_matches('&')
            .trim()
            .to_owned()
    };
    Some((base(receiver), base(trait_path)))
}

/// Collects `(type_name, trait_name)` pairs satisfied by `#[derive(...)]` attributes on non-test
/// items in `code`, so replacing a skeleton stub `impl Display`/`impl Serialize` with
/// `#[derive(SavedWord)]` or `#[derive(Serialize)]` is accepted as carrying the skeleton item.
fn derived_trait_impls(code: Option<&CodeItems>) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    let Some(items) = code else {
        return out;
    };
    for item in items.every() {
        if item.test() || !item.kind().facts::<SkeletonDeclared>().0 {
            continue;
        }
        let Some(name) = item.name() else {
            continue;
        };
        let type_name = name.to_string();
        for derive_name in item.derived_names() {
            record_derived_traits(&type_name, derive_name, &mut out);
        }
    }
    out
}

/// Maps one derive macro name on `type_name` to the trait names its expansion implements.
fn record_derived_traits(type_name: &str, derive_name: &str, out: &mut BTreeSet<(String, String)>) {
    let traits: &[&str] = match derive_name {
        "SavedWord" => &["Display", "Serialize", "Deserialize", "FromStr"],
        "Spelled" => &["Display", "FromStr", "Serialize", "Deserialize", "Word"],
        "Numbered" => &[
            "Display",
            "FromStr",
            "Serialize",
            "Deserialize",
            "Word",
            "Numbered",
        ],
        "SaidPhrase" => &["Serialize"],
        "Error" => &["Display", "Error"],
        "Parts" | "Leaf" => &["Parts"],
        "TextSchema" | "FieldsSchema" | "WordSchema" => &["JsonSchema"],
        other => {
            out.insert((type_name.to_owned(), other.to_owned()));
            return;
        }
    };
    for &tr in traits {
        out.insert((type_name.to_owned(), tr.to_owned()));
    }
}

/// Each non-test public item of a skeleton-declared kind in `skeleton` whose symbol and compatible
/// kind class `code` lacks (filtering out `#[test]` items, private declarations, and impl blocks
/// whose receiver type is private in `skeleton`).
fn missing_from_code<'a>(
    skeleton: &'a CodeItems,
    code: Option<&CodeItems>,
) -> Vec<(Symbol, SkeletonClass)> {
    let present: BTreeSet<(String, SkeletonClass)> = code
        .into_iter()
        .flat_map(CodeItems::every)
        .filter(|item| !item.test() && item.kind().facts::<SkeletonDeclared>().0)
        .filter_map(|item| {
            Some((
                canonical_symbol_key(item.symbol()?),
                item.kind().facts::<SkeletonClass>(),
            ))
        })
        .collect();
    let derived = derived_trait_impls(code);
    let is_impl = |item: &CodeItem| matches!(item.shape(), Some(ItemShape::Impl(_)));
    let public_names: BTreeSet<&CodeIdent> = skeleton
        .reachable_declared()
        .filter(|item| !item.test() && item.is_public() && !is_impl(item))
        .filter_map(CodeItem::name)
        .collect();
    let private_types: BTreeSet<&CodeIdent> = skeleton
        .reachable_declared()
        .filter(|item| {
            !item.test()
                && !item.is_public()
                && !is_impl(item)
                && item.kind().facts::<SkeletonDeclared>().0
        })
        .filter_map(CodeItem::name)
        .filter(|name| !public_names.contains(name))
        .collect();
    let mut missing = Vec::new();
    let mut seen = BTreeSet::new();
    let mut record = |item: &'a CodeItem| {
        if !item.kind().facts::<SkeletonDeclared>().0 || item.test() || !item.is_public() {
            return;
        }
        let Some(symbol) = item.symbol() else {
            return;
        };
        let class = item.kind().facts::<SkeletonClass>();
        let key = canonical_symbol_key(symbol);
        let satisfied_by_derive = trait_impl_pair(&key).is_some_and(|pair| derived.contains(&pair));
        if !present.contains(&(key.clone(), class))
            && !satisfied_by_derive
            && seen.insert((key, class))
        {
            missing.push((symbol.clone(), class));
        }
    };
    for item in skeleton.reachable_declared() {
        if item.test() {
            continue;
        }
        if is_impl(item) {
            if item.name().is_some_and(|name| private_types.contains(name)) {
                continue;
            }
            for member in item.members() {
                record(member);
            }
            continue;
        }
        if !item.is_public() {
            continue;
        }
        record(item);
        if item.kind().facts::<SkeletonClass>() != SkeletonClass::Module {
            for member in item.members() {
                record(member);
            }
        }
    }
    missing
}

impl Layer for BodiesLayer {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        Crate::of(over, own)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Crate>> {
        Some(self)
    }

    fn audits(&self) -> Option<&dyn Audits<Crate>> {
        Some(self)
    }

    /// A unit per module, structured into a coupling-aware hierarchical tree mirroring the crate's
    /// Rust module directory layout (with crate roots strictly last), each writing its file,
    /// reading the nodes a row ties to it and the rules, machines, and private `fn` helpers
    /// governing it (with the nodes nested under each): by content those no item there carries
    /// ([`Crate::unitemed_at`]), and by their stamps the rest, whose change [`unshown`] answers;
    /// waiting on its copy in the tree and standing as found where the crate holds it; and the
    /// manifest's, found only where the crate holds Rust source.
    fn units(&self, over: &Over<'_>, krate: &Crate, units: &mut Units) {
        let design = over.design();
        crate::tiling::emit_bodies_units(
            over,
            krate,
            ROOM,
            units,
            |target, file| {
                let Some((key, _)) = krate.unit_of(file) else {
                    return;
                };
                let path = RepoEntry::File(krate.path(file));
                let unit = target.unit(key.clone());
                unit.write(path.clone())
                    .wait_on(CodeLayer::Skeleton.name(), key);
                if Crate::is_crate_root(file) {
                    for desc in krate.descendants_of(file) {
                        unit.grant(RepoEntry::File(krate.path(desc)));
                    }
                }
                if krate.is_found(file) {
                    unit.find(path);
                }
                let unitemed: BTreeSet<NodeKey> = krate.unitemed_at(file).collect();
                let mut read = BTreeSet::new();
                for top in (krate.tied_at(file)).chain(krate.governing_at(file).iter().copied()) {
                    let how = if unitemed.contains(&top) {
                        PartRead::Content
                    } else {
                        PartRead::Stamped
                    };
                    for node in design.under(top) {
                        if read.insert(node) {
                            unit.read(PartKey::Section(node), how);
                        }
                    }
                }
            },
            |target| {
                if let Some((key, file)) = krate.manifest() {
                    let path = RepoEntry::File(krate.path(file));
                    let unit = target.unit(key.clone());
                    unit.write(path.clone())
                        .wait_on(CodeLayer::Skeleton.name(), key);
                    if krate.has_impl_sources() {
                        unit.find(path);
                    }
                }
            },
        );
    }

    /// A worker's judgement in a carry, a carry back and a finish; an import writes no code.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        match direction {
            Direction::Carry | Direction::Back | Direction::Finish => Steps::judgement(),
            Direction::Import => Steps::none(),
        }
    }

    /// Each file to write, with its copy in the tree and the nodes placed in it, and the nodes the task's change added or changed.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        let (over, krate) = (task.over(), task.shape());
        let design = over.design();
        let mut body = brief_header(task.facts().direction, krate);
        let stale: BTreeSet<&fair_layer::UnitKey> = task.facts().stale.iter().collect();
        if task.facts().direction.is_carry() && task.facts().stale.is_empty() {
            body.push_str(
                "\nNo files in this tile are stale; this is a compatibility check (`follows`) triggered by an upstream change. Verify that the files in this tile still compile and satisfy the design, edit only if an upstream signature or behavior change requires it, and submit with the existing `carries`/`tests` rows for your tile.\n",
            );
        }
        push_stale_files(
            over,
            krate,
            task.facts().stale,
            !is_ripple_only(task.facts()),
            &mut body,
        )?;
        let changed: Vec<String> = (crate::scope::owes(task)?.into_iter())
            .map(|node| format!("`{}`", design.shown(node).cited()))
            .collect();
        // A fresh file's code is new whole, so no node of it changed since a carry.
        if !changed.is_empty() && !task.facts().fresh {
            let _ = writeln!(
                body,
                "\nThe design nodes this change added or changed among those your files read: {}. Make the code carry each as its text now reads.",
                changed.join(", ")
            );
        }
        let (show_other, closing) = match task.facts().direction {
            Direction::Back => (false, BACK),
            Direction::Finish => (true, FINISH),
            Direction::Carry => (true, WRITE),
            Direction::Import => (false, WRITE),
        };
        if show_other {
            let other: Vec<String> = (task.facts().units.iter())
                .filter(|key| !stale.contains(key))
                .filter_map(|key| krate.unit(key)?.file())
                .map(|file| format!("`{}`", krate.path(file)))
                .collect();
            if !other.is_empty() {
                let _ = writeln!(
                    body,
                    "\nOther files in your tile you may update if a signature changes: {}. These files share your tile's write grant with no concurrent worker, so you may also add needed `pub(crate)` constructors/bridges or implement stubs in them when your stale files call them.",
                    other.join(", ")
                );
            }
        }
        if !task.facts().shapes.is_empty() {
            let moved: Vec<String> = (task.facts().shapes.iter())
                .map(|s| format!("`{}` in `{}`", s.item.symbol(), s.item.path()))
                .collect();
            let _ = writeln!(
                body,
                "\nItems whose signatures changed: {}.",
                moved.join(", ")
            );
        }
        if !task.facts().direction.is_back() {
            let stale_files: Vec<&InDeliverable> = task
                .facts()
                .stale
                .iter()
                .filter_map(|key| krate.unit(key)?.file())
                .collect();
            crate::hygiene::push_cost_guidance(over, krate, &stale_files, true, &mut body);
            krate.push_scoped_fair_excerpts(
                over,
                task.facts().units,
                task.facts().stale,
                &mut body,
            );
        }
        crate::context::push_upstream_idioms(
            over,
            krate.folder(),
            &crate::manifest::CARGO,
            &mut body,
        );
        Crate::push_shared_bindings(over, &mut body);
        if task.facts().direction.is_back() {
            push_back_edit_context(task, &mut body)?;
        }
        push_child_node_keys(task, &mut body);
        krate.push_downstream_consumers(over, &mut body);
        push_brief_notes(task, &mut body);
        body.push_str(closing);
        if task.facts().direction.is_carry() {
            push_carry_closing(task, &mut body);
        }
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&body));
        Ok(brief)
    }

    /// Refuses a module file that does not decode as UTF-8, a carry whose module lacks an item declared in its skeleton copy, a stale module that lacks an item a row of it names for each node placed in it or keeps an item only rows of a node no code carries name, by [`Crate::unrealized`], a carry that leaves a changed node with no row, by [`refuse_untied`], a `none` row of a placed node, and a manifest the result writes that makes the library a procedural macro, or patches or replaces crates.
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        let krate = task.shape();
        let mut unreadable = BTreeSet::new();
        for path in offered.changed().paths() {
            let Some(file) = krate.file_of(path) else {
                continue;
            };
            if !krate.holds_module(&file) {
                continue;
            }
            match task
                .over()
                .reading()
                .read_in(path, offered.changed().files())
            {
                Ok(read) => {
                    let is_stub =
                        |read: Option<&ReadFile>| read.is_some_and(ReadFile::is_skeleton_stub);
                    if is_stub(read.as_ref()) && !is_stub(read_module(task.over(), path)?) {
                        out.refuse(
                            fair_base::CitedText::new()
                                .cite(fair_base::Cited::from(path.clone()))
                                .text(" was no stub before this task; remove its `// fair-skeleton-stub` line"),
                        );
                    }
                }
                Err(why) if why.file().is_some() => {
                    unreadable.insert(path.clone());
                    out.refuse(fair_base::CitedText::from(&why));
                }
                Err(why) => return Err(why.into()),
            }
        }
        if task.facts().direction.is_carry() {
            accept_carry_modules(task, offered, &mut unreadable, out)?;
            if let Some(scope) = ChangeScope::of(task)? {
                scope.refuse_unasked(task, offered, out)?;
            }
        }
        if matches!(task.facts().direction, Direction::Carry | Direction::Finish) {
            refuse_kept_citations_in(task, offered, krate.folder(), &unreadable, out)?;
            refuse_dropped_stage4_tests_and_fair_leakage(task, offered, krate, &unreadable, out)?;
        }
        if task.facts().direction.is_back() {
            refuse_back_noop_public_edit(task, offered, out)?;
            if krate.adopted() {
                accept_back_adopted(task, offered, &unreadable, out)?;
            } else {
                accept_back_cost_tables(task, offered, &unreadable, out)?;
            }
        }
        refuse_untied(task, offered, out);
        refuse_duplicate_carries(task, offered, out)?;
        refuse_placed_none(task, offered, out);
        accept_manifest(krate, offered, out)
    }

    /// Each changed node a carry's result leaves lagging as it would land, by [`unshown_owed`].
    fn owes(
        &self,
        task: &TaskOver<'_, Crate>,
    ) -> Result<Vec<fair_base::CitedText<fair_lang::FindingCites>>, LayerError> {
        unshown_owed(task)
    }

    /// What the code of `unit`'s module lacks against the design, by [`Crate::unrealized`], with the nodes its items carry that changed since a land last showed they do ([`unshown`]): a unit that writes no module lacks nothing.
    fn unrealized(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        let Some(CodeUnit::Module(file)) = krate.unit(unit) else {
            return Ok(Unrealized::default());
        };
        let raw = read_module(over, &krate.path(file))?;
        let is_stub = raw.is_some_and(ReadFile::is_skeleton_stub);
        let read = if is_stub { None } else { raw };
        let mut lacks = krate.unrealized(over, file, read, &[])?;
        if is_stub {
            for (_, node) in krate.placed_at(file) {
                lacks.nodes.insert(node);
            }
            for node in krate.tied_at(file) {
                lacks.nodes.insert(node);
            }
            if lacks.nodes.is_empty() {
                lacks.nodes.insert(over.deliverable().key);
            }
        }
        lacks.unshown = unshown(over, file)?;
        Ok(lacks)
    }

    /// `code.submodule` where a crate the layers write lies in a git submodule, `code.skeleton` where a module's skeleton copy declares an item its code lacks, `code.manifest` where the crate's folder holds files and no manifest or its manifest does not read, and `code.dependency` for each dependency taken from a registry the manifest names whose crate the crate's folders do not import.
    fn check(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        if krate.carried()
            && let Some(submodule) = over.submodule(krate.folder())?
        {
            let text = fair_base::said!(&format!(
                "{} lies in the git submodule `{submodule}`, so code its layers write reaches no commit of this repository; declare it `ties_only = true`",
                krate.shown()
            ));
            found.finding(CodeFinding::Submodule.declared(), text);
        }
        if krate.carried() {
            check_skeleton_items(over, krate, found)?;
        }
        if krate.adopted() {
            check_adopted(over, krate, found)?;
        }
        check_kept_citations(over, krate, found)?;
        check_duplicate_carries(over, krate, found)?;
        check_params(krate, found);
        let Some((_, file)) = krate.manifest() else {
            return Ok(());
        };
        let folder = krate.folder();
        let path = krate.path(file);
        let read = over.files().read_as::<Manifest>(&path)?;
        let manifest = match read {
            FileOf::Absent => {
                if over.files().is_dir(folder)? {
                    let text = fair_base::said!(&format!("{folder} holds files and no {file}"));
                    found.finding(CodeFinding::Manifest.declared(), text);
                }
                return Ok(());
            }
            FileOf::Read(manifest) => manifest,
            FileOf::Malformed(why) => {
                let text = fair_base::said!(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path))
                        .text(&format!(" does not read as a Cargo manifest: {why}"))
                );
                found.finding(CodeFinding::Manifest.declared(), text);
                return Ok(());
            }
        };
        let named = imported_crates(
            over.design(),
            over.files(),
            over.deliverable().key,
            krate.scope(),
        )?;
        for name in manifest.registry_dependencies() {
            if !named.contains(&name) {
                let text = fair_base::said!(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(&format!(
                            " takes `{name}` from a registry it names, and no folder of the crate imports it"
                        ))
                );
                found.finding(CodeFinding::Dependency.declared(), text);
            }
        }
        Ok(())
    }

    /// Counts every tasked unit and every unit written by the land as carried against the landed ties, so ties stated by another task in the same change do not leave `bodies` stale after land.
    fn at_land(
        &self,
        land: &LandOver<'_, Crate>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let krate = land.shape();
        let mut carried = BTreeSet::new();
        for key in land.facts().tasked {
            let Some(unit) = krate.unit(key) else {
                continue;
            };
            if let CodeUnit::Module(file) = unit
                && read_module(land.over(), &krate.path(file))?
                    .is_some_and(ReadFile::is_skeleton_stub)
            {
                continue;
            }
            if carried.insert(key.clone()) {
                out.count_carried(key.clone());
            }
        }
        for path in land.facts().written {
            let Some(file) = krate.file_of(path) else {
                continue;
            };
            if read_module(land.over(), path)?.is_some_and(ReadFile::is_skeleton_stub) {
                continue;
            }
            if let Some((key, _)) = krate.unit_of(&file)
                && carried.insert(key.clone())
            {
                out.count_carried(key);
            }
        }
        Ok(())
    }

    /// An `unrealized` row of each untied top-level rule that reaches no placed module of the crate yet.
    fn noted(&self, over: &Over<'_>, krate: &Crate) -> Result<Vec<Noted>, LayerError> {
        let design = over.design();
        Ok(krate
            .unreached_rules
            .iter()
            .map(|&node| {
                let text = fair_base::said!(&format!(
                    "No file of {} ties or carries `{}`, so no code checks it yet.",
                    krate.shown(),
                    design.shown(node).cited()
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

    fn edits(&self) -> Option<&dyn ReadsEdits<Crate>> {
        Some(self)
    }
}

/// Appends forward-carry tie, testing, adoption, crate-root, and grant rules to a `bodies` brief.
fn push_carry_closing(task: &TaskOver<'_, Crate>, body: &mut String) {
    let krate = task.shape();
    body.push_str(if task.facts().fresh {
        WRITE_FRESH
    } else {
        WRITE_KEPT
    });
    if krate.verify_writes_tests() {
        body.push_str(WRITE_TIES);
        body.push_str(krate.agents_tests_brief());
    } else {
        body.push_str(WRITE_TIES);
        body.push_str(
            "\nWrite focused unit and integration tests for public entrypoints, error paths, edge cases, and stateful workflows, and stage every `tests` tie with the `ties` tool using a `tag` of `corner_case`, `decision` or `relied_on` and a separate `why`. Test a bound on cost by a count of the calls or reads the code makes at a small and a larger input. Never time the code, since a machine's speed moves with its load.\n",
        );
    }
    if krate.adopted() {
        body.push_str(WRITE_ADOPTED);
    }
    let has_crate_root = krate
        .modules_among(task.facts().units)
        .any(|(_, file)| Crate::is_crate_root(file));
    if has_crate_root && (task.facts().fresh || krate.adopted()) {
        body.push('\n');
        if task.facts().fresh {
            body.push_str("Because this task owns the crate root, your write grant also includes all submodules under `src/` so you can atomically narrow `pub` items to `pub(crate)` or remove dead items when dropping `pub use` re-exports. ");
        }
        if krate.adopted() {
            body.push_str("Ensure the crate root declares `#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]` and `#![deny(dead_code, unreachable_pub, unnameable_types)]`.");
        }
        body.push('\n');
    }
    body.push_str(&grant());
}

/// Appends model-layer guidance to a `bodies` brief.
fn push_brief_notes(task: &TaskOver<'_, Crate>, body: &mut String) {
    let over = task.over();
    let design = over.design();
    if design
        .deliverables()
        .iter()
        .any(|d| d.kind == fair_base::fixed!(fair_lang::KindName, "model"))
    {
        let machines: Vec<String> = design
            .machines()
            .into_iter()
            .map(|m| format!("`{}`", m.name))
            .collect();
        if !machines.is_empty() {
            let _ = writeln!(
                body,
                "\nVerification layer (`deliver.verify`) checks end-to-end state-machine traces for {} through the crate's public API; keep operational state transitions observable through public entrypoints.",
                machines.join(", ")
            );
        }
    }
}

/// Flags `carries` ties in this package that point at an unheld design node already carried by
/// another `deliver.code` package, so `use` enforces single-owner binding reuse across layers.
fn check_duplicate_carries(
    over: &Over<'_>,
    krate: &Crate,
    found: &mut Findings,
) -> Result<(), LayerError> {
    let mut reported = BTreeSet::new();
    for row in over.rows_of(TieRole::code(CodeRole::CARRIES))? {
        if let Some(duplicate) = DuplicateCarry::of(over, row.tie())?
            && reported.insert((duplicate.node, duplicate.file.clone()))
        {
            let words = duplicate.words(over, krate, fair_base::CitedText::new());
            found.finding(
                CodeFinding::DuplicateCarry.declared(),
                fair_base::said!(words),
            );
        }
    }
    Ok(())
}

/// A `carries` tie of this deliverable on a node it does not hold, which another `deliver.code` package already carries, but for a method of a trait impl on the trait's op.
struct DuplicateCarry {
    node: NodeKey,
    file: InDeliverable,
    other: RepoPath,
}

impl DuplicateCarry {
    /// The judgement of `tie`: this when it is a `carries` tie of a file of this deliverable on a node it does not hold, and another package's `carries` row already ties the node.
    fn of(over: &Over<'_>, tie: &Tie) -> Result<Option<DuplicateCarry>, LayerError> {
        let own_key = over.deliverable().key;
        if tie.role() != TieRole::code(CodeRole::CARRIES) {
            return Ok(None);
        }
        let (Some(node), Some(file_at)) = (tie.node(), tie.file()) else {
            return Ok(None);
        };
        if over.holds_node(node) || file_at.deliverable != own_key {
            return Ok(None);
        }
        // Each package that implements a trait carries its op itself, so none stands for another.
        let is_op = (over.design().node(node)).is_some_and(|node| node.kind.is_op());
        let implements = (tie.item())
            .and_then(|item| item.as_str().parse::<fair_code::Symbol>().ok())
            .is_some_and(|item| item.in_trait_impl());
        if is_op && implements {
            return Ok(None);
        }
        Ok(over.code_rows(node)?.find_map(|(path, other)| {
            (other.tie().role() == TieRole::code(CodeRole::CARRIES))
                .then(|| other.tie().file())
                .flatten()
                .filter(|f| f.deliverable != own_key)
                .map(|_| DuplicateCarry {
                    node,
                    file: file_at.path.clone(),
                    other: path.clone(),
                })
        }))
    }

    /// What the finding and the refusal both say of it, after `lead`.
    fn words<R>(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        lead: fair_base::CitedText<R>,
    ) -> fair_base::CitedText<R>
    where
        R: fair_base::Citation,
        fair_base::Cited: Into<R>,
    {
        lead.cite(fair_base::Cited::from(krate.path(&self.file)))
            .text(&format!(
                " carries imported node `{}`, which ",
                over.design().shown(self.node).cited()
            ))
            .cite(fair_base::Cited::from(self.other.clone()))
            .text(" already carries; reuse the imported implementation instead of duplicating it")
    }
}

/// Refuses each `carries` row the worker added that [`DuplicateCarry`] judges, naming the row.
pub(crate) fn refuse_duplicate_carries(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    for row in offered.stated().iter().filter(|row| !row.removes()) {
        if let Some(duplicate) = DuplicateCarry::of(task.over(), row.tie())? {
            let lead = fair_base::CitedText::from(&format!(
                "The row {} is refused: ",
                fair_base::Word::word(row.tie())
            ));
            out.refuse_row(row, duplicate.words(task.over(), task.shape(), lead));
        }
    }
    Ok(())
}

/// Each node a carry's result, as it would land, leaves lagging in [`unshown`]
/// with its carrying code as it was: it needs a change to a stamped `carries`
/// item or an `unchanged` report for a person to decide. The result's rows tie
/// the nodes it adds, so a node under the one that changed folds them no more.
///
/// # Errors
/// A file a row names does not read.
fn unshown_owed(
    task: &TaskOver<'_, Crate>,
) -> Result<Vec<fair_base::CitedText<fair_lang::FindingCites>>, LayerError> {
    let mut owed = Vec::new();
    let (over, krate) = (task.over(), task.shape());
    let design = over.design();
    let mut lagging = BTreeSet::new();
    for (_, file) in krate.modules_among(task.facts().stale) {
        lagging.extend(unshown(over, file)?);
    }
    let changed: BTreeSet<NodeKey> = (task.facts().changed.iter())
        .filter_map(PartKey::node)
        .collect();
    for node in lagging.difference(task.facts().unchanged) {
        let mut shown = false;
        for (path, row) in over.code_rows(*node)? {
            if row.shows_carry_in(read_module(over, path)?) {
                shown = true;
                break;
            }
        }
        if !shown {
            let mut why = fair_base::CitedText::new().cite(design.shown(*node).cited());
            let nested: Vec<NodeKey> = (design.under(*node).into_iter())
                .filter(|under| under != node && changed.contains(under))
                .collect();
            for (at, under) in nested.iter().enumerate() {
                why = why.text(if at == 0 { " (through " } else { ", " });
                why = why.cite(design.shown(*under).cited());
            }
            if !nested.is_empty() {
                why = why.text(")");
            }
            owed.push(why.text(" changed since its code was last shown to carry it, and the result leaves the carrying code as it was. Change the code that carries it, or report it `unchanged` with why its code already carries it as it now reads, which a person decides"));
        }
    }
    Ok(owed)
}

/// Refuses a carry whose stale module reads a changed node with no tied item
/// unless the result states the row that carries or tests it.
fn refuse_untied(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) {
    if !task.facts().direction.is_carry() {
        return;
    }
    let (design, krate) = (task.over().design(), task.shape());
    let stale: Vec<&InDeliverable> = (krate.modules_among(task.facts().stale))
        .map(|(_, file)| file)
        .collect();
    let changed: BTreeSet<NodeKey> = (task.facts().changed.iter())
        .filter_map(PartKey::node)
        .collect();
    let tied: BTreeSet<NodeKey> = (offered.stated().iter())
        .filter(|row| !row.removes())
        .filter(|row| {
            [CodeRole::CARRIES, CodeRole::TESTS]
                .into_iter()
                .any(|role| row.tie().role() == TieRole::code(role))
        })
        .filter_map(fair_layer::StatedRow::node)
        .collect();
    let has_pub = krate.has_pub_boundary();
    let mut untied = BTreeSet::new();
    for file in &stale {
        untied.extend(krate.unitemed_at(file).filter(|node| {
            changed.contains(node)
                && !design
                    .node(*node)
                    .is_some_and(|part| crate::parts::is_private_helper(part, design, has_pub))
        }));
    }
    for node in untied.difference(&tied) {
        out.refuse(
            fair_base::CitedText::new()
                .cite(design.shown(*node).cited())
                .text(" changed, and no row ties it to code: state the `carries` row of the item that carries it or the `tests` row of the test that checks it"),
        );
    }
}

/// Whether this task woke solely from a downstream ripple (upstream shape move, finding/check
/// wake, or following an upstream task) with no `.fair` design changes of its own, so `accept`
/// should not force it to clean up pre-existing unrealized or gone-node tie debt in unrelated
/// crates.
fn is_ripple_only(facts: &fair_layer::TaskFacts<'_>) -> bool {
    facts.changed.is_empty()
        && !facts.why.is_empty()
        && facts.why.iter().all(|why| {
            matches!(
                why,
                fair_layer::TaskWhy::Shape
                    | fair_layer::TaskWhy::Found
                    | fair_layer::TaskWhy::Follows
            )
        })
}

/// Checks one stale or changed module file during a `Direction::Carry` accept.
fn accept_carry_module(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    file: &InDeliverable,
    is_stale: bool,
    unowned_root_exports: &BTreeSet<String>,
    unreadable: &mut BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let krate = task.shape();
    let ripple_only = is_ripple_only(task.facts());
    let code_path = krate.path(file);
    if unreadable.contains(&code_path) {
        return Ok(());
    }
    let tree_path = krate.tree_path(file);
    let skeleton_read = task.over().reading().read_in(&tree_path, offered.files())?;
    let code_read = match task.over().reading().read_in(&code_path, offered.files()) {
        Ok(read) => read,
        Err(why) if why.file().is_some() => {
            unreadable.insert(code_path);
            out.refuse(fair_base::CitedText::from(&why));
            return Ok(());
        }
        Err(why) => return Err(why.into()),
    };
    let code_items = code_read.as_ref().and_then(ReadFile::items);
    // What the copy declares binds the code only where the copy reads.
    if (is_stale || Crate::is_crate_root(file))
        && code_read.as_ref().is_some_and(ReadFile::is_skeleton_stub)
    {
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(code_path))
                .text(" still carries the `// fair-skeleton-stub` marker; implement its bodies and remove the marker line before calling done"),
        );
        return Ok(());
    }
    if let Some(skeleton_items) = skeleton_read.as_ref().and_then(ReadFile::items) {
        let is_removed_orphan = !Crate::is_crate_root(file)
            && code_read.is_none()
            && krate.placed_at(file).next().is_none();
        if is_stale && code_read.is_none() && !is_removed_orphan {
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(code_path))
                    .text(" was not written; write every module file listed in the brief before calling done"),
            );
            return Ok(());
        }
        let stood = if krate.adopted() && !task.facts().fresh {
            read_module(task.over(), &code_path)?.and_then(ReadFile::items)
        } else {
            None
        };
        if is_stale
            && let Some(items) = code_items
            && let Some(refusal) = krate.mod_lines_refused(file, &code_path, items, stood)
        {
            out.refuse(refusal);
        }
        if is_stale && !is_removed_orphan {
            refuse_missing_from_skeleton(task, offered, file, skeleton_items, code_items, out);
        }
    }
    if is_stale && !ripple_only {
        let lacks = krate.unrealized(task.over(), file, code_read.as_ref(), offered.stated())?;
        refuse_unrealized(task.over(), &code_path, &lacks, out);
    }
    // When a task adds a small `pub(crate)` helper or accessor to a sibling module on the same tile whose own task has not run yet (still carrying `// fair-skeleton-stub`), do not reject the edit for the sibling's remaining skeleton `todo!()` stubs or untied stub items.
    let is_sibling_stub = !is_stale && code_read.as_ref().is_some_and(ReadFile::is_skeleton_stub);
    if let Some(items) = code_items {
        if !is_sibling_stub {
            refuse_hygiene(&code_path, items, out);
            crate::hygiene::refuse_cost_table_unindexed(
                task.over(),
                krate,
                file,
                &code_path,
                items,
                offered,
                out,
            )?;
        }
        if Crate::is_crate_root(file) {
            refuse_dropped_crate_lints(task.over(), &code_path, items, out)?;
        }
    }
    if krate.adopted()
        && !is_sibling_stub
        && let Some(items) = code_items
    {
        let was = read_module(task.over(), &krate.path(file))?.and_then(ReadFile::items);
        refuse_surface_leaks(task, offered, file, (was, items), unowned_root_exports, out)?;
        if !ripple_only {
            crate::dangling::refuse_adopted_ties(
                task.over(),
                krate,
                file,
                items,
                offered.stated(),
                out,
            )?;
        }
    }
    Ok(())
}

/// Checks adopted-crate invariants during a `Direction::Back` accept: dangling ties, production
/// hygiene, crate-root lint attributes (including `Cargo.toml` edits), and scattered inherent impls.
fn accept_back_adopted(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let krate = task.shape();
    let mut back_src_files: BTreeSet<InDeliverable> = BTreeSet::new();
    let mut manifest_changed = false;
    for edit in task.facts().edits {
        let Some(file) = krate.file_of(edit.path()) else {
            continue;
        };
        if unreadable.contains(edit.path()) {
            continue;
        }
        if crate::hygiene::is_manifest_file(&file) {
            manifest_changed = true;
        }
        if crate::hygiene::is_src_rust_file(&file) {
            back_src_files.insert(file.clone());
        }
        let Some(items) = task
            .over()
            .reading()
            .read_in(edit.path(), offered.files())?
            .and_then(|read| read.items().cloned())
        else {
            continue;
        };
        crate::dangling::refuse_adopted_ties(
            task.over(),
            krate,
            &file,
            &items,
            offered.stated(),
            out,
        )?;
    }
    for path in offered.changed().paths() {
        if !unreadable.contains(path)
            && let Some(file) = krate.file_of(path)
        {
            if crate::hygiene::is_manifest_file(&file) {
                manifest_changed = true;
            }
            if crate::hygiene::is_src_rust_file(&file) {
                back_src_files.insert(file);
            }
        }
    }
    for file in &back_src_files {
        let code_path = krate.path(file);
        if let Some(items) = task
            .over()
            .reading()
            .read_in(&code_path, offered.files())?
            .and_then(|read| read.items().cloned())
        {
            refuse_hygiene(&code_path, &items, out);
            crate::hygiene::refuse_cost_table_unindexed(
                task.over(),
                krate,
                file,
                &code_path,
                &items,
                offered,
                out,
            )?;
        }
    }
    if manifest_changed || back_src_files.iter().any(crate::hygiene::is_lint_root_file) {
        crate::hygiene::refuse_missing_crate_lints(
            task.over(),
            krate,
            (offered.files(), None),
            &back_src_files,
            out,
        )?;
    }
    crate::hygiene::refuse_scattered_inherent_impls(
        task.over(),
        krate,
        (offered.files(), None),
        &back_src_files,
        unreadable,
        out,
    )
}

/// Checks `via cost.table` structural indexing on changed `src/*.rs` files for non-adopted crates
/// during `Direction::Back` (matching `Carry`, `skeleton`, and adopted `Back`).
fn accept_back_cost_tables(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let krate = task.shape();
    let mut back_src_files: BTreeSet<InDeliverable> = BTreeSet::new();
    for path in task
        .facts()
        .edits
        .iter()
        .map(fair_layer::HandEdit::path)
        .chain(offered.changed().paths())
    {
        if !unreadable.contains(path)
            && let Some(file) = krate.file_of(path)
            && crate::hygiene::is_src_rust_file(&file)
        {
            back_src_files.insert(file);
        }
    }
    for file in &back_src_files {
        let code_path = krate.path(file);
        if let Some(items) = task
            .over()
            .reading()
            .read_in(&code_path, offered.files())?
            .and_then(|read| read.items().cloned())
        {
            crate::hygiene::refuse_cost_table_unindexed(
                task.over(),
                krate,
                file,
                &code_path,
                &items,
                offered,
                out,
            )?;
        }
    }
    Ok(())
}

/// Checks stale and changed module files during a `Direction::Carry` accept against their skeleton copies, unrealized design nodes, production-code hygiene, and adopted dangling declarations.
fn accept_carry_modules(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    unreadable: &mut BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let krate = task.shape();
    let stale: BTreeSet<InDeliverable> = (krate.modules_among(task.facts().stale))
        .map(|(_, file)| file.clone())
        .collect();
    let mut checked = stale.clone();
    let is_consolidate = task.facts().why.contains(&TaskWhy::Consolidate);
    if stale.is_empty() || is_consolidate {
        for (_, file) in krate.modules_among(task.facts().units) {
            if Crate::is_crate_root(file) {
                checked.insert(file.clone());
            }
        }
    }
    for path in offered.changed().paths() {
        if let Some(file) = krate.file_of(path)
            && krate.holds_module(&file)
        {
            checked.insert(file);
        }
    }
    let unowned_root_exports =
        unowned_root_reexports(task.over(), krate, offered.files(), &checked);
    let mut non_stub_checked = BTreeSet::new();
    for file in &checked {
        let is_stale = stale.contains(file);
        accept_carry_module(
            task,
            offered,
            file,
            is_stale,
            &unowned_root_exports,
            unreadable,
            out,
        )?;
        let code_path = krate.path(file);
        if !unreadable.contains(&code_path) {
            let is_sibling_stub = !is_stale
                && task
                    .over()
                    .reading()
                    .read_in(&code_path, offered.files())
                    .ok()
                    .flatten()
                    .is_some_and(|read| read.is_skeleton_stub());
            if !is_sibling_stub {
                non_stub_checked.insert(file.clone());
            }
        }
    }
    let manifest_changed = offered.changed().paths().any(|path| {
        krate
            .file_of(path)
            .is_some_and(|file| crate::hygiene::is_manifest_file(&file))
    }) || krate
        .manifest()
        .is_some_and(|(unit, _)| task.facts().stale.contains(&unit));
    if krate.adopted() {
        // What code that stood before got wrong is none of the result's, except where it is written fresh.
        let stood = (!task.facts().fresh).then(|| task.over().files());
        if is_consolidate
            || manifest_changed
            || checked.iter().any(crate::hygiene::is_lint_root_file)
        {
            crate::hygiene::refuse_missing_crate_lints(
                task.over(),
                krate,
                (offered.files(), stood),
                &checked,
                out,
            )?;
        }
        if !non_stub_checked.is_empty() {
            crate::hygiene::refuse_scattered_inherent_impls(
                task.over(),
                krate,
                (offered.files(), stood),
                &non_stub_checked,
                unreadable,
                out,
            )?;
        }
    }
    Ok(())
}

/// Emits `code.skeleton` findings for skeleton-declared items absent from their module and every
/// sibling module of the same crate.
fn check_skeleton_items(
    over: &Over<'_>,
    krate: &Crate,
    found: &mut Findings,
) -> Result<(), LayerError> {
    let mut module_symbols: BTreeMap<InDeliverable, BTreeSet<(String, SkeletonClass)>> =
        BTreeMap::new();
    let mut module_derived: BTreeMap<InDeliverable, BTreeSet<(String, String)>> = BTreeMap::new();
    for (_, file) in krate.carried_modules() {
        let code_path = krate.path(file);
        let items = over.reading().read(&code_path)?.and_then(ReadFile::items);
        let symbols = items
            .into_iter()
            .flat_map(CodeItems::every)
            .filter(|item| !item.test() && item.kind().facts::<SkeletonDeclared>().0)
            .filter_map(|item| {
                Some((
                    canonical_symbol_key(item.symbol()?),
                    item.kind().facts::<SkeletonClass>(),
                ))
            })
            .collect();
        module_symbols.insert(file.clone(), symbols);
        module_derived.insert(file.clone(), derived_trait_impls(items));
    }
    let copies = krate
        .carried_modules()
        .map(|(_, file)| krate.tree_path(file));
    over.reading().read_each(copies, fair_os::on_each_core);
    for (_, file) in krate.carried_modules() {
        let tree_path = krate.tree_path(file);
        let Some(skeleton_items) = over.reading().read(&tree_path)?.and_then(ReadFile::items)
        else {
            continue;
        };
        let code_path = krate.path(file);
        let code_items = over.reading().read(&code_path)?.and_then(ReadFile::items);
        for (symbol, class) in missing_from_code(skeleton_items, code_items) {
            let key_str = canonical_symbol_key(&symbol);
            let trait_pair = trait_impl_pair(&key_str);
            let key = (key_str, class);
            let in_sibling = module_symbols
                .iter()
                .any(|(other, syms)| other != file && syms.contains(&key))
                || trait_pair.as_ref().is_some_and(|pair| {
                    module_derived
                        .iter()
                        .any(|(other, derived)| other != file && derived.contains(pair))
                });
            if in_sibling {
                continue;
            }
            let text = fair_base::said!(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(code_path.clone()))
                    .text(&format!(" lacks `{symbol}`, which its skeleton copy "))
                    .cite(fair_base::Cited::from(tree_path.clone()))
                    .text(" declares")
            );
            found.finding(CodeFinding::Skeleton.declared(), text);
        }
    }
    Ok(())
}

/// Refuses symbols declared in a module's skeleton copy that are absent from `code_items`, unless another module of the same crate now declares them.
fn refuse_missing_from_skeleton(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    file: &InDeliverable,
    skeleton_items: &CodeItems,
    code_items: Option<&CodeItems>,
    out: &mut Writing<'_, Accepting>,
) {
    let missing = missing_from_code(skeleton_items, code_items);
    if missing.is_empty() {
        return;
    }
    let krate = task.shape();
    let mut sibling_files: BTreeSet<InDeliverable> = krate
        .carried_modules()
        .map(|(_, other)| other.clone())
        .collect();
    for path in offered.changed().paths() {
        if let Some(other) = krate.file_of(path)
            && other.to_string().starts_with("src/")
        {
            sibling_files.insert(other);
        }
    }
    sibling_files.remove(file);
    let mut sibling_symbols = BTreeSet::new();
    let mut sibling_derived = BTreeSet::new();
    for other in &sibling_files {
        if let Ok(Some(other_read)) = task
            .over()
            .reading()
            .read_in(&krate.path(other), offered.files())
            && let Some(other_items) = other_read.items()
        {
            for item in other_items.every() {
                if !item.test()
                    && item.kind().facts::<SkeletonDeclared>().0
                    && let Some(sym) = item.symbol()
                {
                    sibling_symbols.insert((
                        canonical_symbol_key(sym),
                        item.kind().facts::<SkeletonClass>(),
                    ));
                }
            }
            sibling_derived.extend(derived_trait_impls(Some(other_items)));
        }
    }
    let code_path = krate.path(file);
    let tree_path = krate.tree_path(file);
    for (symbol, class) in missing {
        let key_str = canonical_symbol_key(&symbol);
        if sibling_symbols.contains(&(key_str.clone(), class))
            || trait_impl_pair(&key_str).is_some_and(|pair| sibling_derived.contains(&pair))
        {
            continue;
        }
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(code_path.clone()))
                .text(&format!(" lacks `{symbol}`, which its skeleton copy "))
                .cite(fair_base::Cited::from(tree_path.clone()))
                .text(" declares; declare every item of the copy"),
        );
    }
}

/// Lists each stale file of a `bodies` task, with its copy, carried and governing nodes, declared submodules, and any dead items.
fn push_stale_files(
    over: &Over<'_>,
    krate: &Crate,
    stale: &[UnitKey],
    include_dead_items: bool,
    body: &mut String,
) -> Result<(), LayerError> {
    let design = over.design();
    for key in stale {
        let Some(unit) = krate.unit(key) else {
            continue;
        };
        let Some(file) = unit.file() else {
            continue;
        };
        let mut seen = BTreeSet::new();
        let mut nodes = Vec::new();
        for node in (krate.placed_at(file).map(|(_, node)| node))
            .chain(krate.tied_at(file))
            .chain(krate.governing_at(file).iter().copied())
        {
            if seen.insert(node) {
                nodes.push(format!("`{}`", design.shown(node).cited()));
            }
        }
        let _ = write!(
            body,
            "- `{}`, from its copy `{}`",
            krate.path(file),
            krate.tree_path(file)
        );
        if !nodes.is_empty() {
            let _ = write!(body, ", which carries {}", nodes.join(", "));
        }
        if let Some(declared) = krate.declared_words(file) {
            let _ = write!(body, ", which declares {declared}");
        }
        if include_dead_items && matches!(unit, CodeUnit::Module(_)) {
            let read = read_module(over, &krate.path(file))?;
            let lacks = krate.unrealized(over, file, read, &[])?;
            if let Some(clause) = dead_items_clause(&lacks) {
                body.push_str(&clause);
            }
        }
        body.push('\n');
    }
    Ok(())
}

/// Opening header of a `bodies` brief, distinguishing carry-back from forward carry.
fn brief_header(direction: Direction, krate: &Crate) -> String {
    if direction.is_back() {
        format!(
            "A person hand-edited code in {}. Carry any behavioral, signature, constant, error, or contract change upward into the `.fair` design (and update tie rows if you add or re-tie declarations).\n\nThe files in scope:\n",
            krate.shown()
        )
    } else {
        format!(
            "You write the code of {}. The skeleton's tree holds a copy of each module with every body a stub: read it and never write it.\n\nThe files:\n",
            krate.shown()
        )
    }
}

/// Public `Referable` items in `file` with their fingerprints (non-test).
fn public_referable(file: Option<&ReadFile>) -> BTreeMap<Symbol, Fingerprint> {
    let items = file.and_then(ReadFile::items);
    (items.into_iter().flat_map(CodeItems::every))
        .filter(|item| !item.test() && item.is_public() && item.kind().facts::<Referable>().0)
        .filter_map(|item| Some((item.symbol()?.clone(), item.fingerprint())))
        .collect()
}

/// Refuses a `Direction::Back` submission that changes no `.fair` file and reports no finding when
/// the triggering hand edit added, removed, or modified any public `Referable` item (including
/// `pub const` / `pub static` values).
fn refuse_back_noop_public_edit(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let edited_design = offered.changed().paths().any(|path| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("fair"))
    });
    if edited_design || task.facts().reported {
        return Ok(());
    }
    let reading = task.over().reading();
    for edit in task.facts().edits {
        let was = public_referable(edit.was_code(reading)?.as_ref());
        let now = public_referable(edit.now_code(reading)?.as_ref());
        let changed: Vec<String> = was
            .keys()
            .chain(now.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|sym| was.get(*sym) != now.get(*sym))
            .map(ToString::to_string)
            .collect();
        if !changed.is_empty() {
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(edit.path().clone()))
                    .text(&format!(
                        " changed public item(s) ({}), but your carry-back submitted zero `.fair` design edits and no finding. Formalize the signature, constant value, or behavioral change in `.fair` (adding the missing declaration and re-tying if needed), or submit a finding explaining why it cannot be modeled in `.fair`",
                        changed.join(", ")
                    )),
            );
        }
    }
    Ok(())
}

/// Formats one edited symbol's direct `.fair` ties, referenced callee ties, and intra-crate callers.
fn format_back_symbol_context(
    over: &Over<'_>,
    path: &RepoPath,
    sym: &Symbol,
    now_items: Option<&CodeItems>,
    all_syms_in_file: &[Symbol],
    index: Option<&fair_code::CodeIndex>,
) -> Result<String, LayerError> {
    let design = over.design();
    let item_key = ItemKey::new(path.clone(), sym.clone());
    let direct_ties: BTreeSet<String> = over
        .of_item(&item_key)?
        .filter_map(|row| row.tie().node())
        .map(|node| format!("`{}` (`{node}`)", design.shown(node).cited()))
        .collect();
    let mut callee_ties = BTreeSet::new();
    if let Some(items) = now_items {
        for item in items.every().filter(|item| item.symbol() == Some(sym)) {
            for segs in item.referenced_paths() {
                let Some(last) = segs.last() else {
                    continue;
                };
                for target_sym in all_syms_in_file {
                    if target_sym == sym {
                        continue;
                    }
                    let target_text = target_sym.to_string();
                    if target_text != *last && !target_text.ends_with(&format!("::{last}")) {
                        continue;
                    }
                    let target_key = ItemKey::new(path.clone(), target_sym.clone());
                    for row in over.of_item(&target_key)? {
                        if let Some(node) = row.tie().node() {
                            callee_ties.insert(format!(
                                "`{target_sym}` -> `{}` (`{node}`)",
                                design.shown(node).cited()
                            ));
                        }
                    }
                }
            }
        }
    }
    let callers: BTreeSet<String> = index
        .into_iter()
        .flat_map(|idx| idx.referring_items(&item_key))
        .map(|caller| format!("`{}` in `{}`", caller.symbol(), caller.path()))
        .take(8)
        .collect();
    let mut entry = format!("  - Edited `{sym}` in `{path}`");
    if direct_ties.is_empty() {
        entry.push_str("; untied");
    } else {
        let _ = write!(
            entry,
            "; tied to {}",
            direct_ties.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    if !callee_ties.is_empty() {
        let _ = write!(
            entry,
            "; references {}",
            callee_ties
                .into_iter()
                .take(6)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !callers.is_empty() {
        let _ = write!(
            entry,
            "; called by {}",
            callers.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    Ok(entry)
}

/// Appends symbol-level call and tie context for hand-edited files in a `Direction::Back` brief:
/// modified symbols, direct `.fair` ties, `.fair` ties of symbols they reference/call, and
/// intra-crate callers referencing them.
fn push_back_edit_context(task: &TaskOver<'_, Crate>, out: &mut String) -> Result<(), LayerError> {
    let (over, krate) = (task.over(), task.shape());
    let reading = over.reading();
    let index = krate.index(over).ok();
    let mut lines = Vec::new();
    for edit in task.facts().edits {
        let was = referable(edit.was_code(reading)?.as_ref());
        let now_read = edit.now_code(reading)?;
        let now = referable(now_read.as_ref());
        let changed_syms: BTreeSet<Symbol> = was
            .keys()
            .chain(now.keys())
            .filter(|sym| was.get(*sym) != now.get(*sym))
            .cloned()
            .collect();
        if changed_syms.is_empty() {
            continue;
        }
        let now_items = now_read.as_ref().and_then(ReadFile::items);
        let all_syms_in_file: Vec<Symbol> = now_items
            .into_iter()
            .flat_map(CodeItems::every)
            .filter_map(|item| item.symbol().cloned())
            .collect();
        for sym in changed_syms {
            lines.push(format_back_symbol_context(
                over,
                edit.path(),
                &sym,
                now_items,
                &all_syms_in_file,
                index,
            )?);
        }
    }
    if !lines.is_empty() {
        const MAX_BACK_SYMBOL_LINES: usize = 60;
        out.push_str("\nHand-edited symbols and call/tie context:\n");
        for line in lines.iter().take(MAX_BACK_SYMBOL_LINES) {
            let _ = writeln!(out, "{line}");
        }
        if lines.len() > MAX_BACK_SYMBOL_LINES {
            let omitted = lines.len() - MAX_BACK_SYMBOL_LINES;
            let _ = writeln!(
                out,
                "- ... ({omitted} more changed symbols omitted for brevity; read the edited files in your worktree)"
            );
        }
    }
    Ok(())
}

/// Lists child `NodeKey`s (`rule`, `op`, `transition`, `effect`, `case`) nested under the top-level
/// nodes carried or governing this task's stale modules so workers can tie methods directly to the
/// specific child nodes they implement instead of lumping methods onto a parent struct.
fn push_child_node_keys(task: &TaskOver<'_, Crate>, out: &mut String) {
    let design = task.over().design();
    let krate = task.shape();
    let mut parents = BTreeSet::new();
    for file in (task.facts().stale.iter()).filter_map(|key| krate.unit(key)?.file()) {
        for node in (krate.placed_at(file).map(|(_, node)| node))
            .chain(krate.tied_at(file))
            .chain(krate.governing_at(file).iter().copied())
        {
            parents.insert(node);
        }
    }
    let mut lines = Vec::new();
    for parent in parents {
        let mut children = Vec::new();
        for child in design.under(parent) {
            if child == parent {
                continue;
            }
            let Some(part) = design.node(child) else {
                continue;
            };
            let kind = fair_base::Word::word(&part.kind).to_string();
            if !matches!(
                kind.as_str(),
                "rule" | "op" | "transition" | "effect" | "case"
            ) {
                continue;
            }
            let shown = design.shown(child);
            children.push(format!("`{child}` ({kind} `{shown}`)"));
        }
        if !children.is_empty() {
            let parent_shown = design.shown(parent);
            lines.push(format!(
                "- Under `{parent_shown}` (`{parent}`): {}",
                children.join(", ")
            ));
        }
    }
    if !lines.is_empty() {
        out.push_str("\nChild design `NodeKey`s you may tie methods directly to:\n");
        for line in lines {
            let _ = writeln!(out, "{line}");
        }
    }
}

/// Refuses any production-code hygiene violation (`#[allow(...)]`, `#![allow(...)]`, `pub use ...::*;`, `unsafe`, unguarded panics, or silent error drops) recorded on `items`.
fn refuse_hygiene(code_path: &RepoPath, items: &CodeItems, out: &mut Writing<'_, Accepting>) {
    for site in items.hygiene() {
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(code_path.clone()))
                .text(&format!(
                    ":{} contains forbidden production `{}` ({}); fix the underlying issue instead of suppressing or bypassing checks",
                    site.line,
                    site.kind.label(),
                    site.detail
                )),
        );
    }
}

/// Refuses a crate-root edit (`src/lib.rs` or `src/main.rs`) that removes or weakens an existing
/// `#![forbid(...)]` or `#![deny(...)]` inner lint attribute.
fn refuse_dropped_crate_lints(
    over: &Over<'_>,
    code_path: &RepoPath,
    items: &CodeItems,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let Some(prev_items) = read_module(over, code_path)?.and_then(ReadFile::items) else {
        return Ok(());
    };
    let now_forbids: BTreeSet<&str> = items.crate_forbids().iter().map(AsRef::as_ref).collect();
    let now_denies: BTreeSet<&str> = items.crate_denies().iter().map(AsRef::as_ref).collect();
    let dropped_forbids: Vec<&str> = prev_items
        .crate_forbids()
        .iter()
        .map(AsRef::as_ref)
        .filter(|lint| !now_forbids.contains(lint))
        .collect();
    if !dropped_forbids.is_empty() {
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(code_path.clone()))
                .text(&format!(
                    " removed or weakened existing `#![forbid(...)]` crate lint(s): {}; restore them instead of weakening crate-level lint gates",
                    dropped_forbids.join(", ")
                )),
        );
    }
    let dropped_denies: Vec<&str> = prev_items
        .crate_denies()
        .iter()
        .map(AsRef::as_ref)
        .filter(|lint| !now_forbids.contains(lint) && !now_denies.contains(lint))
        .collect();
    if !dropped_denies.is_empty() {
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(code_path.clone()))
                .text(&format!(
                    " removed existing `#![deny(...)]` crate lint(s): {}; restore them instead of weakening crate-level lint gates",
                    dropped_denies.join(", ")
                )),
        );
    }
    Ok(())
}

/// Extracts identifier names re-exported by `pub use` statements in `items` (skipping module path
/// prefixes followed by `::` and Rust keywords).
fn pub_use_targets(items: &CodeItems) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for item in items.every() {
        if item.test() || !item.is_public() || item.symbol().is_some() {
            continue;
        }
        let toks: Vec<&str> = item.tokens().filter_map(|tok| tok.as_text()).collect();
        if !toks.starts_with(&["pub", "use"]) {
            continue;
        }
        for (i, &tok) in toks.iter().enumerate() {
            if matches!(tok, "pub" | "use" | "crate" | "self" | "super" | "as") {
                continue;
            }
            if !tok
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            {
                continue;
            }
            if toks.get(i + 1).copied() == Some("::") {
                continue;
            }
            out.insert(tok.to_owned());
        }
    }
    out
}

/// Returns symbol names still re-exported via `pub use` in any crate root (`src/lib.rs` or
/// `src/main.rs`) that is NOT in `owned_files`. Narrowing those items in a child submodule before
/// the crate root runs would trigger Rust `E0365` in unowned root code.
fn unowned_root_reexports(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn fair_base::Files,
    owned_files: &BTreeSet<InDeliverable>,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (_, module) in krate.carried_modules() {
        if !Crate::is_crate_root(module) || owned_files.contains(module) {
            continue;
        }
        let root_path = krate.path(module);
        if let Ok(Some(read)) = over.reading().read_in(&root_path, files)
            && let Some(items) = read.items()
        {
            out.extend(pub_use_targets(items));
        }
    }
    out
}

/// Refuses `pub` top-level items declared inside a private submodule (`mod foo;` in `src/lib.rs`)
/// that are not re-exported by `pub use` from `src/lib.rs`. Skeleton compile checks run with
/// `--cap-lints=allow` (to tolerate `todo!()`/`dead_code`), which would otherwise let
/// `unreachable_pub` errors bake into the skeleton and block downstream test-first `adapters`.
pub(crate) fn refuse_unreachable_pub_in_skeleton(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    files: &dyn fair_base::Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    if Crate::is_crate_root(file) {
        return Ok(());
    }
    let rel = file.to_string();
    let Some(after_src) = rel.strip_prefix("src/") else {
        return Ok(());
    };
    let top_mod = after_src
        .split('/')
        .next()
        .unwrap_or("")
        .strip_suffix(".rs")
        .unwrap_or_else(|| after_src.split('/').next().unwrap_or(""));
    if top_mod.is_empty() {
        return Ok(());
    }
    let lib_file = fair_base::fixed!(InDeliverable, "src/lib.rs");
    let lib_read = over
        .reading()
        .read_in(&krate.tree_path(&lib_file), files)?
        .or(over.reading().read_in(&krate.path(&lib_file), files)?);
    let Some(lib_items) = lib_read.as_ref().and_then(ReadFile::items) else {
        return Ok(());
    };
    let manifest = files
        .read_as::<Manifest>(&krate.path(&fair_base::fixed!(InDeliverable, "Cargo.toml")))?
        .present()
        .ok()
        .flatten();
    let manifest_enforces = match manifest {
        Some(manifest) => {
            let workspace = crate::hygiene::workspace_of(krate, manifest.clone(), files)?;
            manifest.enforces_unreachable_pub(workspace.as_ref())
        }
        None => false,
    };
    let enforces_unreachable_pub = krate.adopted()
        || manifest_enforces
        || lib_items
            .crate_denies()
            .iter()
            .chain(lib_items.crate_forbids().iter())
            .any(|lint| lint.as_ref() == "unreachable_pub");
    if !enforces_unreachable_pub {
        return Ok(());
    }
    let is_pub_mod = lib_items.every().any(|item| {
        !item.test()
            && item.is_public()
            && item.kind().facts::<SkeletonClass>() == SkeletonClass::Module
            && item.name().is_some_and(|n| n.to_string() == top_mod)
    });
    if is_pub_mod {
        return Ok(());
    }
    let reexported = pub_use_targets(lib_items);
    let tree_path = krate.tree_path(file);
    for item in items.reachable_declared() {
        if item.test()
            || !item.is_public()
            || matches!(item.shape(), Some(ItemShape::Impl(_)))
            || !item.kind().facts::<SkeletonDeclared>().0
            || item.kind().facts::<SkeletonClass>() == SkeletonClass::Module
        {
            continue;
        }
        let Some(name) = item.name() else {
            continue;
        };
        if reexported.contains(&name.to_string()) {
            continue;
        }
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(tree_path.clone()))
                .text(&format!(
                    " declares `pub` item `{name}` inside private module `{top_mod}` without re-exporting it from `src/lib.rs`; change it to `pub(crate)` or re-export it via `pub use` in `src/lib.rs` to satisfy `unreachable_pub`"
                )),
        );
    }
    Ok(())
}

/// Refuses `pub use` re-exports on a crate root whose carried `.fair` nodes are all non-`pub`.
fn refuse_root_reexport_leaks(
    over: &Over<'_>,
    code_path: &RepoPath,
    items: &CodeItems,
    stated: &[fair_layer::StatedRow],
    judged: &dyn Fn(&BTreeSet<NodeKey>) -> bool,
    gone: &BTreeSet<RowKey>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let targets = pub_use_targets(items);
    if targets.is_empty() {
        return Ok(());
    }
    let design = over.design();
    let carries = TieRole::code(CodeRole::CARRIES);
    let mut by_sym: BTreeMap<String, BTreeSet<NodeKey>> = BTreeMap::new();
    for row in over.rows()? {
        let tie = row.tie();
        if tie.role() != carries || gone.contains(&tie.row_key()) {
            continue;
        }
        if let (Some(node), Some(item)) = (tie.node(), tie.item()) {
            by_sym
                .entry(format!("{}", item.word()))
                .or_default()
                .insert(node);
        }
    }
    for row in stated.iter().filter(|row| !row.removes()) {
        if row.tie().role() != carries {
            continue;
        }
        if let (Some(node), Some(item)) = (row.tie().node(), row.tie().item()) {
            by_sym
                .entry(format!("{}", item.word()))
                .or_default()
                .insert(node);
        }
    }
    for sym in targets {
        let Some(nodes) = by_sym.get(&sym) else {
            continue;
        };
        if !nodes.is_empty() && judged(nodes) && !nodes.iter().any(|&node| design.node_is_pub(node))
        {
            let names: Vec<String> = nodes
                .iter()
                .map(|&node| format!("`{}`", design.shown(node).cited()))
                .collect();
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(code_path.clone()))
                    .text(&format!(
                        " re-exports `{sym}` via `pub use`, which only carries non-`pub` design node(s) ({}); remove `{sym}` from `pub use` (or export the node in `.fair`)",
                        names.join(", ")
                    )),
            );
        }
    }
    Ok(())
}

/// Refuses public surface and opacity leaks on crates that declare a `.fair` `pub` boundary:
/// top-level `pub` items tied only to non-`pub` `.fair` nodes (deferred on a child submodule while
/// an unowned crate root still re-exports the symbol via `pub use`), crate-root `pub use`
/// re-exports of non-`pub` nodes, and `pub opaque` records exported as open enums or with non-`pub`
/// fields exposed publicly. Where the task's [`ChangeScope`] bounds it, only items whose code the
/// change may write, or whose face the result changes against `was`, the file's items before, are
/// judged, so a leak that stood before is no change of this one's.
pub(crate) fn refuse_surface_leaks(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    file: &InDeliverable,
    (was, items): (Option<&CodeItems>, &CodeItems),
    unowned_root_exports: &BTreeSet<String>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let (over, krate, stated) = (task.over(), task.shape(), offered.stated());
    if !crate::dangling::is_crate_source(krate.folder(), file) {
        return Ok(());
    }
    let scope = ChangeScope::of(task)?;
    let in_scope =
        |nodes: &BTreeSet<NodeKey>| scope.as_ref().is_none_or(|scope| scope.holds(task, nodes));
    let item_judged = |nodes: &BTreeSet<NodeKey>, item: &CodeItem| {
        (scope.as_ref()).is_none_or(|scope| scope.judges(task, nodes, was, item))
    };
    let design = over.design();
    let has_pub_boundary = over
        .nodes()
        .filter_map(fair_lang::Part::as_node)
        .any(|node| design.node_is_pub(node.key));
    if !has_pub_boundary {
        return Ok(());
    }
    let code_path = krate.path(file);
    let carries = TieRole::code(CodeRole::CARRIES);
    let gone: BTreeSet<RowKey> = stated
        .iter()
        .filter(|row| row.removes())
        .map(|row| row.tie().row_key())
        .collect();
    if Crate::is_crate_root(file) {
        refuse_root_reexport_leaks(over, &code_path, items, stated, &in_scope, &gone, out)?;
    }
    let mut added: BTreeMap<String, Vec<NodeKey>> = BTreeMap::new();
    for row in stated.iter().filter(|row| !row.removes()) {
        if row.tie().role() != carries {
            continue;
        }
        if let Some((node, Some(item))) = row.tie().node_code_at(file) {
            added
                .entry(format!("{}", item.word()))
                .or_default()
                .push(node);
        }
    }
    for item in items.reachable_declared() {
        if item.test() || !item.is_public() || !item.kind().facts::<RequiresTie>().0 {
            continue;
        }
        let Some(symbol) = item.symbol() else {
            continue;
        };
        let sym_text = format!("{}", symbol.word());
        let key = ItemKey::new(code_path.clone(), symbol.clone());
        let mut nodes: BTreeSet<NodeKey> = over
            .of_item(&key)?
            .filter(|row| row.tie().role() == carries && !gone.contains(&row.tie().row_key()))
            .filter_map(|row| row.tie().node())
            .collect();
        if let Some(extra) = added.get(&sym_text) {
            nodes.extend(extra.iter().copied());
        }
        if nodes.is_empty() || !item_judged(&nodes, item) {
            continue;
        }
        if !nodes.iter().any(|&node| design.node_is_pub(node)) {
            if !Crate::is_crate_root(file) && unowned_root_exports.contains(&sym_text) {
                continue;
            }
            let names: Vec<String> = nodes
                .iter()
                .map(|&node| format!("`{}`", design.shown(node).cited()))
                .collect();
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(code_path.clone()))
                    .text(&format!(
                        " exports `pub` item `{sym_text}`, which only carries non-`pub` design node(s) ({}); make it private or `pub(crate)`, or export the node in `.fair` if it belongs on the public API",
                        names.join(", ")
                    )),
            );
            continue;
        }
        for node in nodes.into_iter().filter(|&n| design.node_is_opaque(n)) {
            refuse_opaque_item_leak(design, &code_path, &sym_text, node, item, out);
        }
    }
    Ok(())
}

/// Refuses one `pub` item carrying a `pub opaque record` if it is exported as an open enum or
/// exposes struct fields not marked `pub` in `.fair`.
fn refuse_opaque_item_leak(
    design: &fair_lang::Design,
    code_path: &RepoPath,
    sym_text: &str,
    node: NodeKey,
    item: &fair_code::CodeItem,
    out: &mut Writing<'_, Accepting>,
) {
    let cited = design.shown(node).cited();
    match item.shape() {
        Some(ItemShape::Variants { .. }) => {
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(code_path.clone()))
                    .text(&format!(
                        " exports `pub opaque` design record `{cited}` as open enum `{sym_text}` with public variants; wrap it in an opaque struct instead"
                    )),
            );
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
                    .map_or_else(|| format!("{idx}"), ToString::to_string);
                if !allowed_pub.contains(&field_name) {
                    out.refuse(
                        fair_base::CitedText::new()
                            .cite(fair_base::Cited::from(code_path.clone()))
                            .text(&format!(
                                " exports field `{sym_text}.{field_name}` as `pub`, leaking representation of `pub opaque` design record `{cited}`; make the field private"
                            )),
                    );
                }
            }
        }
        _ => {}
    }
}

/// Verification-oracle tokens that must never leak into checked-in crate `src/` or `Cargo.toml`.
pub(crate) const FORBIDDEN_ORACLE_LEAK_TOKENS: &[&str] = &[
    "__fair_oracle",
    "fair_oracle",
    "fair_spec",
    "fair-spec",
    "fair_target_verify",
    "fair-target-verify",
    "verify/adapters",
    "SpecHooks",
    "UnboundHooks",
    "FAIR_VERIFY_OUT",
    "FAIR_VERIFY_ROW",
    "assert_exercised_rules_non_vacuous",
    "assert_rule_non_vacuous",
    "# fair-vector-results",
    "# fair-obligation-results",
    "# fair-negative-results",
    "# fair-trace 1",
];

/// The verification-oracle tokens that `text` holds.
pub(crate) fn oracle_words(text: &str) -> impl Iterator<Item = &'static str> {
    (FORBIDDEN_ORACLE_LEAK_TOKENS.iter().copied()).filter(move |token| text.contains(token))
}

/// The verification-oracle tokens that the file `path` of `files` holds; none where it has no text.
fn oracle_words_at(
    files: &dyn fair_base::Files,
    path: &RepoPath,
) -> Result<BTreeSet<&'static str>, LayerError> {
    let text = (files.read_as::<fair_code::SourceText>(path)?).present();
    let text = text.ok().flatten();
    Ok((text.iter())
        .flat_map(|text| oracle_words(&text.0))
        .collect())
}

/// Protects test-first Stage 4 unit tests inside `<crate>/src/` from deletion by `bodies` and
/// blocks `.fair` verification-oracle tokens from leaking into checked-in crate files. A token that a file held before the task is not refused, except where the task writes the file fresh.
fn refuse_dropped_stage4_tests_and_fair_leakage(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    krate: &Crate,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let over = task.over();
    let is_carry = task.facts().direction.is_carry();
    for path in offered.changed().paths() {
        if unreadable.contains(path) {
            continue;
        }
        let Some(file) = krate.file_of(path) else {
            continue;
        };
        let is_src_rs = crate::hygiene::is_src_rust_file(&file);
        let rel = file.to_string();
        let is_manifest = rel == "Cargo.toml";
        if !is_src_rs && !is_manifest {
            continue;
        }
        let stood = if task.facts().fresh {
            BTreeSet::new()
        } else {
            oracle_words_at(over.files(), path)?
        };
        for tok in oracle_words_at(offered.files(), path)?.difference(&stood) {
            let msg = format!(
                "checked-in crate file `{path}` leaks verification oracle token `{tok}`; keep verification out of the crate's files"
            );
            out.refuse(fair_base::CitedText::text(
                fair_base::CitedText::new(),
                &msg,
            ));
        }
        if !is_carry || !is_src_rs {
            continue;
        }
        let Some(before) = over.reading().read(path)? else {
            continue;
        };
        let before_is_stub = before.is_skeleton_stub()
            || over
                .files()
                .read_as::<fair_code::SourceText>(path)?
                .present()
                .ok()
                .flatten()
                .is_some_and(|src| src.0.contains("todo!("));
        if !before_is_stub {
            continue;
        }
        let before_tests = tests_by_name(before.items());
        if before_tests.is_empty() {
            continue;
        }
        let after = over.reading().read_in(path, offered.files())?;
        let after_tests = tests_by_name(after.as_ref().and_then(ReadFile::items));
        for (name, test) in before_tests {
            let did = match after_tests.get(&name) {
                None => "deleted",
                Some(kept) if says_the_same(test, kept) => continue,
                Some(_) if !before.is_skeleton_stub() && tests_carried_code(over, path, test)? => {
                    continue;
                }
                Some(_) => "changed",
            };
            let msg = format!(
                "`bodies` {did} pre-existing test-first `#[test]` `{name}` in `{path}`; preserve Stage 4 unit tests as they are written (or report a `concrete edit needed` finding if a signature changed)"
            );
            out.refuse(fair_base::CitedText::text(
                fair_base::CitedText::new(),
                &msg,
            ));
        }
    }
    Ok(())
}

/// Each test of `items` by its symbol.
fn tests_by_name(items: Option<&CodeItems>) -> BTreeMap<String, &CodeItem> {
    (items.into_iter().flat_map(CodeItems::every))
        .filter(|item| item.kind() == fair_code::ItemKind::TEST)
        .filter_map(|item| Some((item.symbol()?.to_string(), item)))
        .collect()
}

/// Whether two forms of a test differ at most in layout and comments: their code is one, and so are the attributes that say whether and how it runs.
fn says_the_same(was: &CodeItem, now: &CodeItem) -> bool {
    let attributes = |test: &CodeItem| -> String {
        let written: String = (test.written().lines())
            .map(str::trim)
            .filter(|line| !line.starts_with("//"))
            .flat_map(str::split_whitespace)
            .flat_map(|word| [word, " "])
            .collect();
        let attributes = written.split("fn ").next().unwrap_or_default();
        attributes.split_whitespace().collect()
    };
    was.fingerprint() == now.fingerprint() && attributes(was) == attributes(now)
}

/// Whether a `tests` row ties `test` to a node that code carried before this task: a test of standing code, which changes with its node.
fn tests_carried_code(
    over: &Over<'_>,
    path: &RepoPath,
    test: &CodeItem,
) -> Result<bool, LayerError> {
    let Some(symbol) = test.symbol() else {
        return Ok(false);
    };
    let tested: BTreeSet<NodeKey> = (over.of_item(&ItemKey::new(path.clone(), symbol.clone()))?)
        .filter(|row| row.tie().role() == TieRole::code(CodeRole::TESTS))
        .filter_map(|row| row.tie().node())
        .collect();
    let carries = TieRole::code(CodeRole::CARRIES);
    Ok((over.rows()?)
        .filter(|row| row.tie().role() == carries && row.hash().is_some())
        .filter_map(|row| row.tie().node())
        .any(|node| tested.contains(&node)))
}

/// Refuses each `none` row the worker added of a node a row places in a file of the crate: whether a node needs no item is the module map's decision, which places it or answers it, never both.
pub(crate) fn refuse_placed_none(
    task: &TaskOver<'_, Crate>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) {
    let krate = task.shape();
    for row in offered.stated().iter().filter(|row| !row.removes()) {
        let Some(node) = row.node().filter(|_| row.tie().role() == TieRole::NONE) else {
            continue;
        };
        let Some(file) = krate.placed_in(node).next() else {
            continue;
        };
        out.refuse_row(
            row,
            fair_base::CitedText::new()
                .cite(task.over().design().shown(node).cited())
                .text(" is placed in ")
                .cite(fair_base::Cited::from(krate.path(file)))
                .text(", so a `none` row cannot answer it: state the `carries` row of the item there that carries it, or report why no code should carry it"),
        );
    }
}

/// Validates implementor-specific `params` entries for the selected `lang` pass.
fn check_params(krate: &Crate, found: &mut Findings) {
    let lang = krate.lang().as_str();
    for entry in krate.params() {
        let Some((key, value)) = entry.split_once('=') else {
            let text = fair_base::said!(&format!(
                "{} declares param `{entry}`, which must have the form `key=value`",
                krate.shown()
            ));
            found.finding(CodeFinding::Param.declared(), text);
            continue;
        };
        let valid = match (lang, key) {
            ("rust", "edition") => matches!(value, "2015" | "2018" | "2021" | "2024"),
            ("rust", "lints") => matches!(value, "workspace" | "pedantic" | "standard"),
            _ => false,
        };
        if !valid {
            let text = fair_base::said!(&format!(
                "{} declares unsupported `{lang}` param `{entry}` (supported for rust: `edition=2015|2018|2021|2024`, `lints=workspace|pedantic|standard`)",
                krate.shown()
            ));
            found.finding(CodeFinding::Param.declared(), text);
        }
    }
}

/// Runs adopted-crate checks: dangling Rust items plus design hygiene (disconnected leaves,
/// prose-only logic, unused `pub` exports, and duplicate `store.file` paths).
fn check_adopted(over: &Over<'_>, krate: &Crate, found: &mut Findings) -> Result<(), LayerError> {
    for item in crate::dangling::dangling_in_crate(over, krate)? {
        let text = fair_base::said!(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(item.path))
                .text(&format!(
                    " declares `{}`, which no `carries` tie in meta/ties.tsv names",
                    item.symbol
                ))
        );
        found.finding(CodeFinding::Dangling.declared(), text);
    }
    let hygiene = (over.design()).scope_hygiene(over.deliverable(), &read_by_tests(over, krate)?);
    for node in hygiene.off_path.iter().chain(&hygiene.unreferenced) {
        let text = fair_base::said!(&format!(
            "{node} is disconnected from any public interface, public function, machine, component, flow, or rule"
        ));
        found.finding(CodeFinding::Disconnected.declared(), text);
    }
    for node in &hygiene.prose_logic {
        let text = fair_base::said!(&format!(
            "{node} is stated only in prose; model its logic or rule formally"
        ));
        found.finding(CodeFinding::ProseLogic.declared(), text);
    }
    for node in &hygiene.unused_exports {
        let text = fair_base::said!(&format!(
            "{node} is exported (`pub`) but unused outside this crate's design scope"
        ));
        found.finding(CodeFinding::UnusedExport.declared(), text);
    }
    for dup in &hygiene.duplicate_store_files {
        let text = fair_base::said!(&format!(
            "{} declares store path `{}`, duplicating {}; import one canonical store.file instead",
            dup.file, dup.path, dup.other
        ));
        found.finding(CodeFinding::DuplicateStore.declared(), text);
    }
    Ok(())
}

/// The nodes whose carrying items a test of the crate's `tests/` names, generated or handwritten,
/// which reaches them only through their `pub` paths.
///
/// # Errors
/// A file of the crate, or one a row names, does not read.
fn read_by_tests(over: &Over<'_>, krate: &Crate) -> Result<BTreeSet<NodeKey>, LayerError> {
    let carried: Vec<(NodeKey, ItemKey)> = (over.rows_of(TieRole::code(CodeRole::CARRIES))?)
        .filter_map(|row| Some((row.tie().node()?, row.item()?.key()?)))
        .collect();
    let items: Vec<ItemKey> = carried.iter().map(|(_, item)| item.clone()).collect();
    let named = named_outside(over.reading(), krate.folder(), &items)?;
    Ok((carried.into_iter())
        .filter(|(_, item)| named.contains(item))
        .map(|(node, _)| node)
        .collect())
}

/// Warns once per Rust source file in `krate` whose comments cite a path existing in a folder
/// the host keeps, naming every citing 1-based line.
fn check_kept_citations(
    over: &Over<'_>,
    krate: &Crate,
    found: &mut Findings,
) -> Result<(), LayerError> {
    for path in over.files().paths(krate.folder())? {
        let Some(file) = krate.file_of(&path) else {
            continue;
        };
        if !krate.is_source(&file) {
            continue;
        }
        let Some(read) = read_module(over, &path)? else {
            continue;
        };
        let citations = read.kept_citations(&path.dir(), over.files())?;
        if citations.is_empty() {
            continue;
        }
        let lines: BTreeSet<u32> = citations.iter().map(|site| site.line.get()).collect();
        let listed: Vec<String> = lines.iter().map(ToString::to_string).collect();
        let label = if listed.len() == 1 { "line" } else { "lines" };
        let text = fair_base::said!(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(path))
                .text(&format!(
                    " cites a path in a folder the host keeps in comments on {label} {}",
                    listed.join(", ")
                ))
        );
        found.finding(CodeFinding::KeptCitation.declared(), text);
    }
    Ok(())
}

/// Refuses a changed manifest that does not parse or declares forbidden entries.
fn accept_manifest(
    krate: &Crate,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let Some((_, file)) = krate.manifest() else {
        return Ok(());
    };
    let path = krate.path(file);
    let read = offered.changed().read::<Manifest>(&path)?;
    let manifest = match read {
        FileOf::Absent => return Ok(()),
        FileOf::Read(manifest) => manifest,
        FileOf::Malformed(_) => {
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(path.clone()))
                    .text(" does not read as a Cargo manifest; write it so it does"),
            );
            return Ok(());
        }
    };
    for entry in forbidden(&manifest) {
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(path.clone()))
                .text(&format!(
                    " declares `{entry}`, which a carried crate may not; take it out"
                )),
        );
    }
    Ok(())
}

impl RunsTasks<Crate> for BodiesLayer {
    /// A carry task whose modules were all consolidated away by `skeleton` (so every unit in
    /// `stale`, or in `units` when `stale` is empty, no longer exists in the crate's shape) has no
    /// question for a worker and settles without launching an empty-grant session.
    fn no_question(&self, task: &TaskOver<'_, Crate>) -> Result<bool, LayerError> {
        if !task.facts().direction.is_carry() {
            return Ok(false);
        }
        let krate = task.shape();
        let keys = if task.facts().stale.is_empty() {
            task.facts().units
        } else {
            task.facts().stale
        };
        Ok(keys.iter().all(|key| krate.unit(key).is_none()))
    }

    /// Orders code bodies across modules, upstream crates, pre-body tests, and verification oracles:
    /// - `needs`: child modules (`Token::Content`), pre-body interface tests (`Token::Tests`) when covered by `accepted_tests`, verification oracles for carried nodes (`Token::Oracle`), and upstream imported design nodes (`Token::Part`) so dependent crates serialize while independent crates run in parallel.
    /// - `gives`: carried design parts (`Token::Part`) so downstream crates, verification adapters, and documentation wait for `bodies` even before code ties exist.
    fn order(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let design = over.design();
        let own_key = PartKey::Section(over.deliverable().key);
        let own_token = Token::Part(own_key.clone());
        let external_needs = Crate::upstream_needs(over);
        let module_deps = crate::tiling::intra_crate_dag(over, krate);
        let needs_prebody_tests = krate.verify_writes_tests();
        let mut out = BTreeMap::new();
        for (unit, file) in krate.modules_among(facts.units) {
            let mut gives = BTreeSet::from([own_token.clone()]);
            let mut needs: BTreeSet<Token> = (krate.children_of(file))
                .map(|(_, child)| Token::Content(krate.path(child)))
                .collect();
            if needs_prebody_tests {
                needs.insert(Token::Tests(own_key.clone()));
            }
            if let Some(deps) = module_deps.get(file) {
                for dep in deps {
                    needs.insert(Token::Content(krate.path(dep)));
                }
            }
            needs.extend(external_needs.iter().cloned());
            for top in krate
                .placed_at(file)
                .map(|(_, node)| node)
                .chain(krate.tied_at(file))
                .chain(krate.governing_at(file).iter().copied())
            {
                for node in design.under(top) {
                    gives.insert(Token::Part(PartKey::Section(node)));
                    needs.insert(Token::Oracle(PartKey::Section(node)));
                }
            }
            if !gives.is_empty() || !needs.is_empty() {
                out.insert(unit.clone(), Reads { gives, needs });
            }
        }
        Ok(out)
    }
}

impl Audits<Crate> for BodiesLayer {
    fn audits(&self, _over: &Over<'_>, krate: &Crate) -> bool {
        krate.adopted() && krate.carried() && krate.lang().as_str() == "rust"
    }

    fn consolidator_path(&self, over: &Over<'_>, krate: &Crate, path: &RepoPath) -> bool {
        let Some(file) = krate.file_of(path) else {
            return false;
        };
        let rel = file.to_string();
        let is_rust_target = (rel.starts_with("src/") || rel.starts_with("tests/"))
            && std::path::Path::new(&rel)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"));
        is_rust_target && over.files().is_file(path).unwrap_or(false)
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
            "Read-only adversarial audit (pass {pass}) of adopted Rust crate {} (in `{}`).",
            krate.shown(),
            krate.folder(),
        );
        body.push_str(
            "\nThis session is strictly read-only with an empty write grant. Do not edit any files or submit tie changes.\n\
            Inspect the crate's `.fair` specifications, `src/` modules, and `tests/` files against upstream workspace helpers and downstream callers.\n\
            For each substantive defect across correctness, scaling, encapsulation, workspace reuse, or test honesty, call `finding` with kind `concrete edit needed`, the first repository file path in `node` and every additional path in `targets`. Include every affected file path under `<crate>/src/` and/or `<crate>/tests/` (group tightly coupled cross-file issues into 2-6 file clusters) and include a concrete fix in `suggested`.\n\
            Skip minor style nitpicks; if no substantive defects remain, call `done` with zero findings so the crate settles cleanly.\n",
        );
        let mut src_files = BTreeSet::new();
        let mut test_files = BTreeSet::new();
        for path in over.files().paths(krate.folder())? {
            let Some(file) = krate.file_of(&path) else {
                continue;
            };
            let rel = file.to_string();
            if !std::path::Path::new(&rel)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
            {
                continue;
            }
            if rel.starts_with("src/") {
                src_files.insert(path);
            } else if rel.starts_with("tests/") {
                test_files.insert(path);
            }
        }
        if !src_files.is_empty() {
            body.push_str("\nCrate `src/` files:\n");
            for path in &src_files {
                let _ = writeln!(body, "- `{path}`");
            }
        }
        if !test_files.is_empty() {
            body.push_str("\nCrate `tests/` files:\n");
            for path in &test_files {
                let _ = writeln!(body, "- `{path}`");
            }
        }
        let all_units: Vec<UnitKey> = krate.carried_modules().map(|(unit, _)| unit).collect();
        krate.push_scoped_fair_excerpts(over, &all_units, &all_units, &mut body);
        crate::context::push_upstream_idioms(
            over,
            krate.folder(),
            &crate::manifest::CARGO,
            &mut body,
        );
        Crate::push_shared_bindings(over, &mut body);
        krate.push_downstream_consumers(over, &mut body);
        body.push_str(AUDIT_STANDARD);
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
            "Finding-scoped cross-tile consolidation (pass {pass}) for adopted Rust crate {} (in `{}`).",
            krate.shown(),
            krate.folder(),
        );
        body.push_str("\nStrict write grant (edit ONLY these files):\n");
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
            .filter_map(|path| krate.file_of(path))
            .filter_map(|file| krate.unit_of(&file).map(|(unit, _)| unit))
            .collect();
        if !scoped_units.is_empty() {
            krate.push_scoped_fair_excerpts(over, &scoped_units, &scoped_units, &mut body);
        }
        crate::context::push_upstream_idioms(
            over,
            krate.folder(),
            &crate::manifest::CARGO,
            &mut body,
        );
        Crate::push_shared_bindings(over, &mut body);
        krate.push_downstream_consumers(over, &mut body);
        body.push_str(
            "\nHard gates enforced on submission:\n\
            - Write grant: edits outside the exact granted file list above are refused. If a failing test outside your grant needs an edit, record a `concrete edit needed` finding with that repository path in `node` and submit to park until its owner updates it.\n\
            - Code hygiene and ties: keep zero production `#[allow]`, no scattered inherent `impl` blocks, preserve crate-root lints, and update `carries`/`tests` tie rows for any added, renamed, or removed items so zero `code.dangling` or coarse parent ties remain.\n\
            - Tests and verification: if you edit any `tests/` file, keep focused `#[test]` functions exercising real public API behavior. All crate tests, clippy (doc lints are deferred during `bodies` consolidation while non-doc lints remain `-D warnings`), `check design`, and the covering verification checks must pass.\n",
        );
        body.push_str(krate.agents_tests_brief());
        brief.push(fair_base::CitedText::from(&body));
        Ok(())
    }
}

impl ReadsEdits<Crate> for BodiesLayer {
    /// Ignores comment-only hand edits to Rust source modules, where the help text a clap derive prints is no comment (and `#[cfg(test)]`-only edits when
    /// `deliver.verify` covers the crate) so editing comments or verifier-owned tests does not
    /// wake `bodies` carry-back.
    fn units_of_edit(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        if edit.removed() {
            return Ok(None);
        }
        let Some(file) = krate.file_of(edit.path()) else {
            return Ok(None);
        };
        if !krate.holds_module(&file) || !krate.is_source(&file) {
            return Ok(None);
        }
        let (Some(was), Some(now)) = (
            edit.was_code(over.reading())?,
            edit.now_code(over.reading())?,
        ) else {
            return Ok(None);
        };
        if was.same_code(&now) {
            return Ok(Some(Vec::new()));
        }
        Ok(None)
    }

    /// Each item of a module `changed` writes, a new file's included, that is new or whose fingerprint changed against `over`, of a kind other code may name, with its new fingerprint, or none where it went.
    fn shapes(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        changed: ChangedFiles<'_>,
    ) -> Result<Vec<ShapeMoved>, LayerError> {
        let mut moved = Vec::new();
        for path in changed.paths() {
            if !krate
                .file_of(path)
                .is_some_and(|file| krate.holds_module(&file))
            {
                continue;
            }
            let was = referable(over.reading().read(path)?);
            let read = over.reading().read_in(path, changed.files())?;
            let now = referable(read.as_ref());
            let symbols: BTreeSet<&Symbol> = was.keys().chain(now.keys()).collect();
            for symbol in symbols {
                if was.get(symbol) != now.get(symbol) {
                    moved.push(ShapeMoved {
                        item: ItemKey::new(path.clone(), symbol.clone()),
                        shape: now.get(symbol).copied(),
                    });
                }
            }
        }
        Ok(moved)
    }

    fn tracks_referrers(&self) -> bool {
        true
    }

    /// The units of the modules whose items refer to an item of `shapes`, by the crate's index of its references, joined with the tip's code index where the change has one.
    fn referrers(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        shapes: &[ShapeMoved],
        index: Option<&Index>,
    ) -> Result<Referrers, LayerError> {
        if index.is_none()
            && shapes
                .iter()
                .all(|shape| krate.file_of(shape.item.path()).is_none())
        {
            return Ok(Referrers::default());
        }
        let own = krate.index(over)?;
        let joined = index.map(|index| own.joined(fair_code::Outside::Scip(index.scip())));
        let edges = joined.as_ref().unwrap_or(own);
        let mut sure: BTreeMap<fair_layer::UnitKey, Vec<ShapeMoved>> = BTreeMap::new();
        for shape in shapes {
            let file = shape.item.path();
            let from: BTreeSet<&RepoPath> = (edges.referring_items(&shape.item))
                .map(ItemKey::path)
                .collect();
            for path in from.into_iter().filter(|path| *path != file) {
                let Some((unit, _)) = krate.file_of(path).and_then(|file| krate.unit_of(&file))
                else {
                    continue;
                };
                sure.entry(unit).or_default().push(shape.clone());
            }
        }
        Ok(Referrers {
            sure: sure.into_iter().collect(),
            candidates: Vec::new(),
        })
    }

    /// Removing a non-root module file while a crate root (`src/lib.rs` or `src/main.rs`) stays on disk is a code refactor that carries back rather than restoring the deleted file.
    fn removal_carries_back(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        unit: &fair_layer::UnitKey,
        _left: &dyn Fn(&RepoPath) -> bool,
    ) -> Result<bool, LayerError> {
        let Ok(file) = unit.to_string().parse::<InDeliverable>() else {
            return Ok(false);
        };
        if !file.to_string().starts_with("src/") || Crate::is_crate_root(&file) {
            return Ok(false);
        }
        for root in ["src/lib.rs", "src/main.rs"] {
            if let Ok(rel) = root.parse::<InDeliverable>()
                && over.files().is_file(&krate.path(&rel))?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn bodies_room_is_fixed_at_eight() {
        assert_eq!(ROOM, 8);
        assert_eq!(BodiesLayer::new().facts().room, 8);
    }

    #[test]
    fn acyclic_module_deps_breaks_mutual_cycles_deterministically() {
        let a = fair_base::fixed!(InDeliverable, "src/a.rs");
        let b = fair_base::fixed!(InDeliverable, "src/b.rs");
        let c = fair_base::fixed!(InDeliverable, "src/c.rs");
        let mut raw = BTreeMap::new();
        raw.insert(a.clone(), BTreeSet::from([b.clone()]));
        raw.insert(b.clone(), BTreeSet::from([a.clone(), c.clone()]));
        raw.insert(c.clone(), BTreeSet::new());
        let dag = crate::tiling::acyclic_module_deps(&raw);
        assert!(dag.get(&a).is_some_and(|s| s.contains(&b)));
        assert!(dag.get(&b).is_some_and(|s| s.contains(&c)));
        assert!(!dag.get(&b).is_some_and(|s| s.contains(&a)));
    }

    #[test]
    fn missing_from_code_skips_private_types_and_their_trait_impls() {
        use fair_form::Whole;
        use fair_layer::Target as _;
        use fair_layer::engine::InUse;
        use fair_os::{Disk, Scratch, WholeFile as _};
        use fair_project::{Folder, GitCaller, Identity, Opening};
        use std::time::Duration;

        let skel_src = r"
pub struct PublicType;
impl std::fmt::Display for PublicType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let _ = f;
        todo!()
    }
}
struct PrivateHelper;
impl std::fmt::Display for PrivateHelper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let _ = f;
        todo!()
    }
}
fn private_fn() {}
";
        let code_src = r#"
pub struct PublicType;
impl std::fmt::Display for PublicType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ok")
    }
}
"#;
        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_BODIES_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        for (rel, text) in [
            ("design/project.fair", "# fair 1.0\n"),
            ("skel.rs", skel_src),
            ("code.rs", code_src),
            ("missing_pub.rs", "pub struct PublicType;\n"),
        ] {
            let full = root.join(rel);
            Disk::make_dir(full.parent().expect("parent")).expect("mkdir");
            full.write_whole(&Whole(text.to_owned())).expect("write");
        }
        let folder = Folder::read(&root.join("design"), &opening).expect("read design");
        let at = folder.at().expect("at");
        let skel_read = at
            .reading()
            .read(&fair_base::fixed!(RepoPath, "skel.rs"))
            .expect("skeleton reads")
            .expect("skeleton exists");
        let code_read = at
            .reading()
            .read(&fair_base::fixed!(RepoPath, "code.rs"))
            .expect("code reads")
            .expect("code exists");
        let missing = missing_from_code(
            skel_read.items().expect("skeleton items"),
            code_read.items(),
        );
        assert!(
            missing.is_empty(),
            "expected no missing public items, got {missing:?}"
        );

        let missing_pub_read = at
            .reading()
            .read(&fair_base::fixed!(RepoPath, "missing_pub.rs"))
            .expect("code reads")
            .expect("code exists");
        let missing_pub = missing_from_code(
            skel_read.items().expect("skeleton items"),
            missing_pub_read.items(),
        );
        assert_eq!(
            missing_pub.len(),
            1,
            "expected missing Display::fmt on PublicType, got {missing_pub:?}"
        );
    }

    #[test]
    fn canonical_symbol_key_matches_imported_and_qualified_trait_paths() {
        let qualified: Symbol = "<MarkedTable as fair_form::Print>::print"
            .parse()
            .expect("symbol");
        let imported: Symbol = "<MarkedTable as Print>::print".parse().expect("symbol");
        assert_eq!(
            canonical_symbol_key(&qualified),
            canonical_symbol_key(&imported)
        );
        let generic_q: Symbol = "<Tie as std::convert::From<crate::role::CodeRole>>::from"
            .parse()
            .expect("symbol");
        let generic_i: Symbol = "<Tie as From<CodeRole>>::from".parse().expect("symbol");
        assert_eq!(
            canonical_symbol_key(&generic_q),
            canonical_symbol_key(&generic_i)
        );
        let plain: Symbol = "TiesAt::clean".parse().expect("symbol");
        assert_eq!(canonical_symbol_key(&plain), "TiesAt::clean");
    }

    const MACRO_IMPL_SKEL: &str = r"
pub struct Fault;
impl fair_base::TypedText for Fault {
    type Ref = fair_base::Uncited;
    fn render(&self) { todo!() }
}
impl fair_base::OwnWords for Fault {
    type Ref = fair_base::Cited;
    fn words(&self) { todo!() }
}
pub struct Fallen;
impl std::fmt::Display for Fallen {
    fn fmt(&self) { todo!() }
}
impl fair_base::TypedText for Fallen {
    type Ref = fair_base::Cited;
    fn render(&self) { todo!() }
}
impl fair_base::OwnWords for Fallen {
    type Ref = fair_base::Cited;
    fn words(&self) { todo!() }
}
pub struct Boom;
impl std::fmt::Display for Boom {
    fn fmt(&self) { todo!() }
}
impl std::error::Error for Boom {
    fn source(&self) { todo!() }
}
pub struct Answer;
impl serde::Serialize for Answer {
    fn serialize(&self) { todo!() }
}
pub struct Msg;
impl fair_base::TypedText for Msg {
    fn render(&self) { todo!() }
}
";

    const MACRO_IMPL_CODE: &str = r#"
pub struct Fault;
fair_base::typed_text!(Fault);

pub struct Fallen;
fair_base::words!(Fallen: fair_base::Cited { Fallen => ["fallen"] });

pub struct Boom;
fair_base::error!(Boom: fair_base::Cited { Boom => ["boom"] });

#[derive(fair_base::SaidPhrase)]
pub struct Answer;

#[derive(fair_base::SaidPhrase)]
pub struct Msg;
"#;

    #[test]
    fn missing_from_code_recognizes_said_phrase_numbered_and_typed_text_macro() {
        use std::time::Duration;

        use fair_form::Whole;
        use fair_layer::Target as _;
        use fair_layer::engine::InUse;
        use fair_os::{Disk, Scratch, WholeFile as _};
        use fair_project::{Folder, GitCaller, Identity, Opening};

        let base_words = include_str!("../tests/fixtures/fair_base_words.rs.txt");
        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_BODIES_MACRO_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        for (rel, text) in [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "crates/fair-base/Cargo.toml",
                "[package]\nname = \"fair-base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/fair-base/src/words.rs", base_words),
            (
                "crates/app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nfair-base = { path = \"../fair-base\" }\n",
            ),
            ("skel.rs", MACRO_IMPL_SKEL),
            ("crates/app/src/lib.rs", MACRO_IMPL_CODE),
        ] {
            let full = root.join(rel);
            Disk::make_dir(full.parent().expect("parent")).expect("mkdir");
            full.write_whole(&Whole(text.to_owned())).expect("write");
        }
        let folder = Folder::read(&root.join("design"), &opening).expect("read design");
        let at = folder.at().expect("at");
        let skel_read = at
            .reading()
            .read(&fair_base::fixed!(RepoPath, "skel.rs"))
            .expect("skeleton reads")
            .expect("skeleton exists");
        let code_read = at
            .reading()
            .read(&fair_base::fixed!(RepoPath, "crates/app/src/lib.rs"))
            .expect("code reads")
            .expect("code exists");
        let missing = missing_from_code(
            skel_read.items().expect("skeleton items"),
            code_read.items(),
        );
        assert_eq!(
            missing.len(),
            1,
            "expected only Msg::TypedText missing, got {missing:?}"
        );
        assert!(
            missing[0].0.to_string().contains("Msg"),
            "expected Msg missing, got {missing:?}"
        );
    }

    #[test]
    fn write_prompt_stays_under_250_words() {
        let surface = WRITE_FRESH
            .split_whitespace()
            .count()
            .max(WRITE_KEPT.split_whitespace().count());
        let words =
            WRITE.split_whitespace().count() + surface + WRITE_TIES.split_whitespace().count();
        assert!(
            words < 250,
            "bodies WRITE prompt grew to {words} words (limit < 250)"
        );
        assert!(!WRITE.contains("Bash"));
        assert!(WRITE.contains("`check` tool"));
        assert!(WRITE.contains("zero `///` or `//!` doc comments"));
        assert!(WRITE.contains("except clap's `///` help"));
        assert!(WRITE.contains("`comments` pass"));
        assert!(WRITE.contains("inline `//` notes"));
        assert!(WRITE.contains("Never cite design or layer paths"));
    }

    #[test]
    fn bodies_defers_doc_lints_while_skeleton_does_not() {
        assert!(BodiesLayer::new().facts().defers_doc_lints);
        assert!(!crate::skeleton::Skeleton::new().facts().defers_doc_lints);
    }

    fn assert_alpha_audit_stage(stage_at: &dyn fair_layer::engine::StageAt) {
        assert!(stage_at.audits().expect("audits"));
        for allowed in ["alpha/src/lib.rs", "alpha/tests/edge.rs"] {
            assert!(
                stage_at
                    .consolidator_path(&allowed.parse().expect("path"))
                    .expect("path"),
                "expected `{allowed}` allowed"
            );
        }
        for denied in [
            "alpha/Cargo.toml",
            "alpha/src/new_helper.rs",
            "alpha/tests/nonexistent.rs",
            "beta/src/lib.rs",
            "design/alpha/alpha.fair",
        ] {
            assert!(
                !stage_at
                    .consolidator_path(&denied.parse().expect("path"))
                    .expect("path"),
                "expected `{denied}` denied"
            );
        }

        let critic = stage_at.critic_brief(1).expect("critic brief");
        let critic_text = fair_base::Plainly(&critic).to_string();
        for item in [
            "alpha/src/lib.rs",
            "alpha/tests/edge.rs",
            "Holistic Review Standard",
            "Spec-to-Rust fidelity",
            "Algorithmic and resource soundness",
            "Encapsulation and workspace reuse",
            "Verification honesty",
        ] {
            assert!(
                critic_text.contains(item),
                "missing `{item}`:\n{critic_text}"
            );
        }
        for crate_specific in ["3-way merge", "Fallen", "of_the_files", "fair-base"] {
            assert!(
                !critic_text.contains(crate_specific),
                "generic critic brief must not hardcode `{crate_specific}`:\n{critic_text}"
            );
        }

        let files = [
            fair_base::fixed!(RepoPath, "alpha/src/lib.rs"),
            fair_base::fixed!(RepoPath, "alpha/tests/edge.rs"),
        ];
        let consol = stage_at
            .consolidator_brief(
                1,
                &files,
                &[CriticFinding {
                    files: files.to_vec(),
                    text: fair_base::said!("Mismatch between lib and edge test"),
                    suggested: fair_base::said!("Align greet return value"),
                }],
            )
            .expect("consolidator brief");
        let consol_text = fair_base::Plainly(&consol).to_string();
        for expected in [
            "Strict write grant",
            "alpha/src/lib.rs",
            "alpha/tests/edge.rs",
            "Mismatch between lib and edge test",
            "doc lints are deferred during `bodies` consolidation",
            "-D warnings",
        ] {
            assert!(
                consol_text.contains(expected),
                "missing `{expected}`:\n{consol_text}"
            );
        }
    }

    #[test]
    fn bodies_audits_gate_and_briefs_cover_adopted_rust_crates() {
        use std::time::Duration;

        use fair_form::Whole;
        use fair_layer::Target as _;
        use fair_layer::engine::InUse;
        use fair_os::{Disk, Scratch, WholeFile as _};
        use fair_project::{Folder, GitCaller, Identity, Opening};

        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_BODIES_AUDIT_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        for (rel, text) in [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/alpha/alpha.fair",
                "# fair\nvia deliver.code { path = \"../alpha\", adopted = true }\npub fn greet(x: int) → int = x + 1\n",
            ),
            (
                "design/beta/beta.fair",
                "# fair\nvia deliver.code { path = \"../beta\", adopted = false }\npub fn other(x: int) → int = x + 2\n",
            ),
            (
                "alpha/Cargo.toml",
                "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("alpha/src/lib.rs", "pub fn greet() -> i64 { 1 }\n"),
            (
                "alpha/tests/edge.rs",
                "#[test]\nfn edge() { assert_eq!(alpha::greet(), 1); }\n",
            ),
            (
                "beta/Cargo.toml",
                "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("beta/src/lib.rs", "pub fn other() -> i64 { 2 }\n"),
        ] {
            let full = root.join(rel);
            Disk::make_dir(full.parent().expect("parent")).expect("mkdir");
            full.write_whole(&Whole(text.to_owned())).expect("write");
        }
        let initial = Folder::read(&root.join("design"), &opening).expect("read design");
        let formatted = initial
            .at()
            .expect("at")
            .design()
            .fmt(None)
            .expect("format design");
        fair_project::DesignWrites::from(formatted)
            .write(&root.join("design"))
            .expect("write keyed design");
        let folder = Folder::read(&root.join("design"), &opening).expect("read keyed design");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let bodies_name = CodeLayer::Bodies.name();
        let (mut saw_alpha, mut saw_beta) = (false, false);
        for stage_at in rev.stages() {
            if stage_at.stage().layer.name() != &bodies_name {
                continue;
            }
            let deliv = rev
                .at()
                .design()
                .deliverables()
                .get(&stage_at.stage().deliverable)
                .expect("deliverable");
            if deliv.entry().to_string().starts_with("alpha") {
                saw_alpha = true;
                assert_alpha_audit_stage(stage_at.as_ref());
            } else if deliv.entry().to_string().starts_with("beta") {
                saw_beta = true;
                assert!(!stage_at.audits().expect("audits"));
            }
        }
        assert!(saw_alpha && saw_beta, "expected both alpha and beta stages");
    }

    #[expect(
        clippy::too_many_lines,
        reason = "unit test builds a scratch crate fixture and exercises Stage 4 test lock and leakage refusals"
    )]
    #[test]
    fn bodies_accept_locks_stage4_tests_in_stubbed_src_and_blocks_fair_leakage() {
        use std::collections::BTreeSet;
        use std::time::Duration;

        use fair_base::{FileWrites, FilesWrite as _, MemoryFiles, RepoPath};
        use fair_form::Whole;
        use fair_layer::Target as _;
        use fair_layer::engine::{InUse, Made as _};
        use fair_os::{Disk, Scratch, WholeFile as _};
        use fair_project::{Folder, GitCaller, Identity, Opening, Submitted};

        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_BODIES_STAGE4_LOCK_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        let stubbed_lib = "\
pub fn greet(x: i64) -> i64 {
    todo!()
}

#[cfg(test)]
mod tests {
    #[test]
    fn stage4_private_contract() {
        assert_eq!(super::greet(1), 2);
    }
}
";
        for (rel, text) in [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/alpha/alpha.fair",
                "# fair\nvia deliver.code { path = \"../alpha\" }\npub fn greet(x: int) → int = x + 1\n",
            ),
            (
                "alpha/Cargo.toml",
                "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("alpha/src/lib.rs", stubbed_lib),
        ] {
            let full = root.join(rel);
            Disk::make_dir(full.parent().expect("parent")).expect("mkdir");
            full.write_whole(&Whole(text.to_owned())).expect("write");
        }
        let initial = Folder::read(&root.join("design"), &opening).expect("read design");
        let formatted = initial
            .at()
            .expect("at")
            .design()
            .fmt(None)
            .expect("format design");
        fair_project::DesignWrites::from(formatted)
            .write(&root.join("design"))
            .expect("write keyed design");
        let folder = Folder::read(&root.join("design"), &opening).expect("read keyed design");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let bodies_name = CodeLayer::Bodies.name();
        let stage = rev
            .stages()
            .find(|s| s.stage().layer.name() == &bodies_name)
            .expect("bodies stage");

        let lib_path = fair_base::fixed!(RepoPath, "alpha/src/lib.rs");
        let cargo_path = fair_base::fixed!(RepoPath, "alpha/Cargo.toml");
        let run_accept = |new_lib: &str| -> Vec<String> {
            let mut offered = MemoryFiles::new();
            let mut w = FileWrites::new();
            w.write(
                cargo_path.clone(),
                &Whole(
                    "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
                        .to_owned(),
                ),
            )
            .expect("write cargo");
            w.write(lib_path.clone(), &Whole(new_lib.to_owned()))
                .expect("write lib");
            offered = offered.write_files(&w).expect("apply writes");
            let changed_set = BTreeSet::from([lib_path.clone()]);
            let changed = fair_layer::ChangedFiles::new(&offered, &changed_set);
            let facts = fair_layer::TaskFacts::made((&[][..], fair_layer::Direction::Carry));
            let mut rows = folder.at().expect("at").editing();
            let wrote = stage
                .accept(
                    &facts,
                    folder.at().expect("at").design(),
                    &offered,
                    changed,
                    &Submitted::default(),
                    &mut rows,
                )
                .expect("accept");
            wrote
                .refused()
                .iter()
                .map(|r| fair_base::Plainly(r).to_string())
                .collect()
        };

        // 1. Dropping the Stage 4 `#[test]` from a skeleton-stubbed src/lib.rs is refused.
        let dropped = run_accept("pub fn greet(x: i64) -> i64 { x + 1 }\n");
        assert!(
            dropped
                .iter()
                .any(|m| m.contains("stage4_private_contract") && m.contains("Stage 4")),
            "expected Stage 4 test-lock refusal, got: {dropped:?}"
        );

        // A test kept by name alone is refused: emptied, or no longer run.
        for gutted in [
            "    #[test]\n    fn stage4_private_contract() {}\n",
            "    #[test]\n    #[ignore]\n    fn stage4_private_contract() { assert_eq!(super::greet(1), 2); }\n",
        ] {
            let kept_name = run_accept(&format!(
                "pub fn greet(x: i64) -> i64 {{ x }}\n#[cfg(test)]\nmod tests {{\n{gutted}}}\n"
            ));
            assert!(
                (kept_name.iter()).any(|m| m.contains("changed") && m.contains("Stage 4")),
                "expected a refusal of the changed test, got: {kept_name:?}"
            );
        }

        // 2. Injecting `.fair` oracle tokens into src/lib.rs is refused.
        let leaked = run_accept(
            "pub fn greet(x: i64) -> i64 { let _ = \"__fair_oracle\"; x + 1 }\n\
             #[cfg(test)]\nmod tests {\n    #[test]\n    fn stage4_private_contract() { assert_eq!(super::greet(1), 2); }\n}\n",
        );
        assert!(
            leaked
                .iter()
                .any(|m| m.contains("__fair_oracle") && m.contains("leaks")),
            "expected `.fair` leakage refusal, got: {leaked:?}"
        );

        // 3. Keeping the Stage 4 `#[test]` with clean pure-Rust production code has neither refusal.
        let clean = run_accept(
            "pub fn greet(x: i64) -> i64 { x + 1 }\n\
             #[cfg(test)]\nmod tests {\n    #[test]\n    fn stage4_private_contract() { assert_eq!(super::greet(1), 2); }\n}\n",
        );
        assert!(
            !clean
                .iter()
                .any(|m| m.contains("Stage 4") || m.contains("leaks")),
            "clean implementation keeping Stage 4 test must not trip lock/leakage gates: {clean:?}"
        );
    }

    #[test]
    fn bodies_units_of_edit_ignores_comment_only_edits_only() {
        use std::time::Duration;

        use fair_form::Whole;
        use fair_layer::Target as _;
        use fair_layer::engine::{InUse, Made as _};
        use fair_os::{Disk, Scratch, WholeFile as _};
        use fair_project::{Folder, GitCaller, Identity, Opening, Repository};

        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_BODIES_EDIT_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        let base_lib = "pub fn greet(x: i64) -> i64 { x + 1 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn adds_one() { assert_eq!(super::greet(1), 2); }\n}\n";
        let base_cargo = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        for (rel, text) in [
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/alpha/alpha.fair",
                "# fair\nvia deliver.code { path = \"../alpha\" }\npub fn greet(x: int) → int = x + 1\n",
            ),
            ("alpha/Cargo.toml", base_cargo),
            ("alpha/src/lib.rs", base_lib),
        ] {
            let full = root.join(rel);
            Disk::make_dir(full.parent().expect("parent")).expect("mkdir");
            full.write_whole(&Whole(text.to_owned())).expect("write");
        }
        let initial = Folder::read(&root.join("design"), &opening).expect("read design");
        let formatted = initial.at().expect("at").design().fmt(None).expect("fmt");
        fair_project::DesignWrites::from(formatted)
            .write(&root.join("design"))
            .expect("write keyed design");
        let git = root.join(".git");
        Disk::make_dir(&git.join("objects")).expect("git objects");
        Disk::make_dir(&git.join("refs")).expect("git refs");
        git.join("HEAD")
            .write_whole(&Whole("ref: refs/heads/main\n".to_owned()))
            .expect("git head");
        let repo = Repository::open(root, &opening).expect("open repo");
        let folder = Folder::read(&root.join("design"), &opening).expect("read keyed design");
        let rev = in_use.read(folder.at().expect("at"));
        let bodies_name = CodeLayer::Bodies.name();
        let stage = rev
            .stages()
            .find(|s| s.stage().layer.name() == &bodies_name)
            .expect("bodies stage");

        let lib_path = fair_base::fixed!(RepoPath, "alpha/src/lib.rs");
        let cargo_path = fair_base::fixed!(RepoPath, "alpha/Cargo.toml");
        let was_lib = repo.put(&Whole(base_lib.to_owned())).expect("put base lib");
        let check = |path: &RepoPath, was: &fair_base::BlobId, now: Option<&str>| {
            let now_blob = now.map(|text| repo.put(&Whole(text.to_owned())).expect("put now"));
            let blobs = fair_layer::engine::EditBlobs::Recorded {
                was: was.clone(),
                now: now_blob,
            };
            let edit = HandEdit::made((path, &blobs, &repo));
            stage.units_of_edit(&edit).expect("units_of_edit")
        };

        let comment_only = "//! Crate docs.\n/// Adds one.\npub fn greet(x: i64) -> i64 {\n    // Note.\n    x + 1\n}\n#[cfg(test)]\nmod tests {\n    /// Test doc.\n    #[test]\n    fn adds_one() { assert_eq!(super::greet(1), 2); }\n}\n";
        assert_eq!(check(&lib_path, &was_lib, Some(comment_only)), Some(vec![]));
        assert_eq!(
            check(
                &lib_path,
                &was_lib,
                Some(&base_lib.replace("x + 1", "x + 2"))
            ),
            None
        );
        assert_eq!(
            check(
                &lib_path,
                &was_lib,
                Some(&base_lib.replace("greet(1), 2", "greet(2), 3"))
            ),
            None
        );
        assert_eq!(
            check(&lib_path, &was_lib, Some("pub fn greet(x: i64 -> i64 {\n")),
            None
        );
        assert_eq!(check(&lib_path, &was_lib, None), None);
        let was_cargo = repo.put(&Whole(base_cargo.to_owned())).expect("put cargo");
        assert_eq!(
            check(
                &cargo_path,
                &was_cargo,
                Some(&format!("{base_cargo}# note\n"))
            ),
            None
        );
    }
}
