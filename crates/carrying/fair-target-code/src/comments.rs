//! Deterministic filtered comment dossier builder and three-case comment strip helper.
//!
//! Feeds the post-code `comments` layer from five sources without running an LLM:
//! the `.fair` design and `meta/ties.tsv` ties, the prover ledger (distinguishing
//! facts of the outside world and undecided obligations), the abstract `.fair` cost
//! analyzer, overlapping `deliver.page` documentation vocabulary, and quarantined
//! untrusted hints harvested from stripped inline comments.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    Digest, Files, FilesAs as _, InDeliverable, KeptFolder, Name, NodeKey, PartKey, Plainly,
    RepoDir, RepoEntry, RepoPath, Tier, Word as _,
};
use fair_code::{CodeItems, CommentKind, CommentScope, ItemKey, ReadFile, SourceSlice, SourceText};
use fair_lang::{
    CodeFolder, Covering, Deliverable, Design, EvidenceKind, KindName, LayerName, LedgerRow,
    NodeVia, RowOutcome,
};
use fair_layer::{
    Accepting, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding, Direction, LandOver,
    Layer, LayerError, LayerFacts, Offered, OrderFacts, Over, Reads, ResultWakes, RunsTasks,
    StepName, Steps, TaskOver, Token, Transform, Transforming, UnitKey, Units, Writing, Written,
};
use fair_ties::{CodeRole, TieRole};

use crate::bodies::oracle_words;
use crate::dangling::is_crate_source;
use crate::kinds::RequiresTie;
use crate::krate::{Crate, CrateOf, read_module, refuse_kept_citations_for_files};
use crate::stages::CodeLayer;

/// Line budget for one `comments` tile: small and medium crates (such as `fair-ties` at ~3,500
/// lines) fit into one coherent whole-crate tile, while larger crates split with the crate root
/// (`src/lib.rs` / `src/main.rs`) first followed by per-module tiles.
pub(crate) const COMMENTS_ROOM: usize = 6_000;
/// UTF-8 byte cap per overlapping `deliver.page` outline excerpt in the Must-check section.
const MAX_PAGE_OUTLINE_BYTES: usize = 8_000;
/// Maximum number of stripped inline comment hints listed before summarizing overflow.
const MAX_STRIPPED_HINTS: usize = 120;
/// Prominent disclaimer keeping abstract `.fair` cost growth separate from Rust container Big-O.
const ABSTRACT_COST_DISCLAIMER: &str = "Abstract `.fair` model row-count growth ONLY — NOT Rust container Big-O (`BTreeMap`, `HashMap`, `Vec`). Never claim Rust Big-O complexity from these rows.";
/// Leading marker text for skeleton-seeded stubs that must not be harvested as a hint.
const SKELETON_STUB_TEXT: &str = "fair-skeleton-stub";

/// Idiomatic `std`-style Rust documentation standard shared by `comments` writer, critic, and
/// consolidator briefs.
const COMMENT_PROSE_STYLE: &str = "\
Write idiomatic Rust documentation in the style of the Rust standard library (`std`) for an experienced Rust engineer.\n\
\n\
Core standard:\n\
- Say only what a reader cannot already tell from the item's name, type, and signature.\n\
- Keep obvious getters, constructors, fields, and enum variants to one terse phrase or sentence. Spend extra sentences only on non-obvious contracts, edge cases, tie-breakers, or caller traps.\n\
- Never paraphrase a short function body, recite obvious parameters, or pad `Option`/`Result` getters with tautologies.\n\
- Write clear, active sentences. Split independent clauses into separate sentences instead of chaining them with commas, semicolons, or em-dashes.\n\
- Use standard technical English. Translate internal helper names or quirky repository dialect into plain wording rather than echoing them verbatim in prose.\n\
- Describe only current behavior. Omit history, plans, and internal build context.\n";

/// Whether comment stripping removes all production comments or preserves standing `base` comments.
#[derive(Clone, Copy)]
pub(crate) enum StripMode<'a> {
    /// Clean carry, first-time legacy migration, or explicit fresh rebuild: strip all production
    /// comments into untrusted hints so stale wording cannot anchor the new pass.
    Fresh,
    /// Normal incremental edit: preserve standing comments from `base` and strip only newly added
    /// or edited production comments into untrusted hints.
    Incremental(&'a dyn Files),
}

/// One comment stripped from crate source code and quarantined as an untrusted hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HarvestedHint {
    /// Repository-relative path of the Rust source file.
    pub(crate) file: RepoPath,
    /// 1-based starting line number of the stripped comment.
    pub(crate) line: u32,
    /// Nearest enclosing or target Rust item symbol, if any.
    pub(crate) anchor: Option<String>,
    /// Syntax form of the comment (`//`, `/* */`, `///`, or `//!`).
    pub(crate) kind: CommentKind,
    /// Trimmed comment body with delimiters removed.
    pub(crate) text: String,
}

/// Result of stripping comments across a crate's `src/` modules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StrippedCrate {
    /// Rewritten file texts for modules whose comments changed, keyed by repository path.
    pub(crate) rewritten: BTreeMap<RepoPath, String>,
    /// Quarantined untrusted hints harvested from the stripped comments, in deterministic order.
    pub(crate) hints: Vec<HarvestedHint>,
}

/// Deterministically built `dossier.md` and per-module content digests for staleness keying.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BuiltDossier {
    /// Complete filtered Markdown dossier (`## 1. Attention map`, `## 2. Must check`,
    /// `## 3. Reference only`).
    pub(crate) markdown: String,
    /// Deterministic dossier digest per `src/` module so `comments` can key each unit on
    /// `(production_digest(file), dossier_digest(file))`.
    pub(crate) file_digests: BTreeMap<InDeliverable, Digest>,
}

/// Precomputed crate state for one revision of [`CommentsLayer`]: its [`Crate`] shape, ordered
/// `src/*.rs` modules (designated crate root first), per-module `Production` AST digests,
/// crate-wide `Production` digest, line counts, and what its dossier reads of the crate.
pub(crate) struct CommentsShape {
    krate: Crate,
    root_module: Option<InDeliverable>,
    src_modules: Vec<InDeliverable>,
    cli_modules: BTreeSet<InDeliverable>,
    units_by_key: BTreeMap<UnitKey, InDeliverable>,
    prod_digests: BTreeMap<InDeliverable, Digest>,
    crate_prod_digest: Digest,
    line_counts: BTreeMap<InDeliverable, usize>,
    dossier: Option<DossierRead>,
    /// The empty-hint dossier digests, whose first read decides every goal of the design.
    dossier_digests: OnceCell<BTreeMap<InDeliverable, Digest>>,
}

/// Picks the single canonical crate root module from `modules`: prefers `src/lib.rs`, then
/// `src/main.rs`, then the first crate root, then the first module in sorted order.
fn pick_root_module(modules: &BTreeSet<InDeliverable>) -> Option<InDeliverable> {
    let lib = fair_base::fixed!(InDeliverable, "src/lib.rs");
    let main = fair_base::fixed!(InDeliverable, "src/main.rs");
    modules
        .iter()
        .find(|file| **file == lib)
        .or_else(|| modules.iter().find(|file| **file == main))
        .or_else(|| modules.iter().find(|file| Crate::is_crate_root(file)))
        .or_else(|| modules.iter().next())
        .cloned()
}

impl CommentsShape {
    fn from_over(over: &Over<'_>, own: CrateOf<'_>) -> Result<CommentsShape, LayerError> {
        let krate = Crate::of(over, own)?;
        if !krate.carried() || krate.lang().as_str() != "rust" {
            return Ok(Self::empty(krate));
        }
        let raw_modules = collect_crate_src_modules(over, &krate)?;
        if raw_modules.is_empty() {
            return Ok(Self::empty(krate));
        }

        let root_module = pick_root_module(&raw_modules);
        let mut src_modules = Vec::with_capacity(raw_modules.len());
        if let Some(root) = &root_module {
            src_modules.push(root.clone());
        }
        for file in &raw_modules {
            if root_module.as_ref() != Some(file) {
                src_modules.push(file.clone());
            }
        }

        let absent = Digest::of(b"absent");
        let mut prod_digests = BTreeMap::new();
        let mut line_counts = BTreeMap::new();
        let mut cli_modules = BTreeSet::new();
        let mut crate_prod_buf = String::new();
        for file in &raw_modules {
            let path = krate.path(file);
            let read = read_module(over, &path)?;
            if read.is_some_and(ReadFile::has_clap_cli) {
                cli_modules.insert(file.clone());
            }
            let prod = read
                .and_then(|r| r.slice_digest(SourceSlice::Production))
                .unwrap_or(absent);
            let lines = read
                .and_then(ReadFile::text)
                .map_or(1, |text| text.lines().count().max(1));
            prod_digests.insert(file.clone(), prod);
            line_counts.insert(file.clone(), lines);
            let _ = writeln!(crate_prod_buf, "{file}\t{prod}");
        }
        let crate_prod_digest = Digest::of(crate_prod_buf.as_bytes());

        let dossier = read_dossier(over, krate.folder(), &raw_modules)?;
        let units_by_key: BTreeMap<UnitKey, InDeliverable> = src_modules
            .iter()
            .map(|file| (UnitKey::of_file(file), file.clone()))
            .collect();

        Ok(CommentsShape {
            krate,
            root_module,
            src_modules,
            cli_modules,
            units_by_key,
            prod_digests,
            crate_prod_digest,
            line_counts,
            dossier: Some(dossier),
            dossier_digests: OnceCell::new(),
        })
    }

    fn empty(krate: Crate) -> CommentsShape {
        CommentsShape {
            krate,
            root_module: None,
            src_modules: Vec::new(),
            cli_modules: BTreeSet::new(),
            units_by_key: BTreeMap::new(),
            prod_digests: BTreeMap::new(),
            crate_prod_digest: Digest::of(b"empty"),
            line_counts: BTreeMap::new(),
            dossier: None,
            dossier_digests: OnceCell::new(),
        }
    }

    fn krate(&self) -> &Crate {
        &self.krate
    }

    fn root_module(&self) -> Option<&InDeliverable> {
        self.root_module.as_ref()
    }

    fn file_of_unit(&self, key: &UnitKey) -> Option<&InDeliverable> {
        self.units_by_key.get(key)
    }

    fn has_unit(&self, key: &UnitKey) -> bool {
        self.units_by_key.contains_key(key)
    }

    fn prod_digest(&self, file: &InDeliverable) -> Digest {
        self.prod_digests
            .get(file)
            .copied()
            .unwrap_or_else(|| Digest::of(b"absent"))
    }

    fn dossier_digest(&self, over: &Over<'_>, file: &InDeliverable) -> Digest {
        let digests = self.dossier_digests.get_or_init(|| {
            let Some(read) = &self.dossier else {
                return BTreeMap::new();
            };
            compute_file_digests(over, read, &[], self.root_module())
        });
        digests
            .get(file)
            .copied()
            .unwrap_or_else(|| Digest::of(b"absent"))
    }

    /// Every file the pages that overlap the crate write.
    fn overlapping_pages(&self) -> BTreeSet<&RepoPath> {
        let read = self.dossier.iter();
        read.flat_map(|read| &read.pages.pages)
            .flat_map(|page| &page.wait_paths)
            .collect()
    }

    fn line_count(&self, file: &InDeliverable) -> usize {
        self.line_counts.get(file).copied().unwrap_or(1)
    }

    fn total_lines(&self) -> usize {
        self.line_counts.values().copied().sum()
    }
}

/// Post-code comments layer: strips stale module comments deterministically into a filtered
/// dossier, then runs a worker to write caller-facing rustdoc (`///`, `//!`) and concise
/// maintainer invariants (`//`) under strict doc, HTML bracket, and doctest gates without
/// altering any production or test code token.
pub(crate) struct CommentsLayer {
    facts: LayerFacts,
}

static BUILD_DOSSIER: BuildDossier = BuildDossier;

impl CommentsLayer {
    /// Creates the `comments` layer wired after `bodies` with strict doc/doctest checks,
    /// an Opus-tier critic, and project-instruction isolation.
    pub(crate) fn new() -> CommentsLayer {
        let mut facts = LayerFacts::new(CodeLayer::Comments.name());
        facts.tier = Some(Tier::STANDARD);
        facts.critic_tier = Some(Tier::STRONG);
        facts.omit_project_instructions = true;
        facts.upstream = vec![CodeLayer::Bodies.name(), CodeLayer::CliDocs.name()];
        facts.rows.reads = [CodeRole::PLACES, CodeRole::CARRIES, CodeRole::TESTS]
            .map(TieRole::code)
            .into();
        facts.runs_checks = true;
        facts.runs_docs = true;
        facts.defers_doc_lints = false;
        facts.takes_findings = true;
        facts.result_wakes = ResultWakes::UnlessStanding;
        facts.room = COMMENTS_ROOM;
        CommentsLayer { facts }
    }
}

impl Layer for CommentsLayer {
    type Shape = CommentsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<CommentsShape, LayerError> {
        CommentsShape::from_over(over, own)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<CommentsShape>> {
        Some(self)
    }

    fn audits(&self) -> Option<&dyn Audits<CommentsShape>> {
        Some(self)
    }

    fn units(&self, over: &Over<'_>, shape: &CommentsShape, units: &mut Units) {
        if shape.src_modules.is_empty() {
            return;
        }
        let krate = shape.krate();
        let root = shape.root_module();
        let multi_tile = shape.total_lines() > COMMENTS_ROOM;
        let dossier = dossier_path(over);
        for file in &shape.src_modules {
            let key = UnitKey::of_file(file);
            let is_root = root == Some(file);
            let unit = units.unit(key);
            unit.write(RepoEntry::File(stamp_path_for(over, file)));
            if is_root {
                unit.write(RepoEntry::File(dossier.clone()));
            } else {
                unit.write(RepoEntry::File(module_dossier_path_for(over, file)));
            }
            unit.grant(RepoEntry::File(krate.path(file)));
            if krate.is_found(file) {
                unit.find(RepoEntry::File(krate.path(file)));
            }
            let size = if multi_tile && is_root {
                COMMENTS_ROOM
            } else {
                shape.line_count(file)
            };
            unit.sized(size);
            unit.stale_on(&shape.prod_digest(file));
            unit.stale_on(&shape.dossier_digest(over, file));
            if is_root {
                unit.stale_on(&shape.crate_prod_digest);
                for (bodies_key, _) in krate.carried_modules() {
                    unit.wait_on(CodeLayer::Bodies.name(), bodies_key);
                }
                if let Some((manifest_key, _)) = krate.manifest() {
                    unit.wait_on(CodeLayer::Bodies.name(), manifest_key);
                }
                for cli_file in &shape.cli_modules {
                    unit.wait_on(CodeLayer::CliDocs.name(), UnitKey::of_file(cli_file));
                }
            } else {
                if let Some((bodies_key, _)) = krate.unit_of(file) {
                    unit.wait_on(CodeLayer::Bodies.name(), bodies_key);
                }
                if shape.cli_modules.contains(file) {
                    unit.wait_on(CodeLayer::CliDocs.name(), UnitKey::of_file(file));
                }
            }
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, CommentsShape> {
        match direction {
            Direction::Carry => Steps::transform(&BUILD_DOSSIER).then_judgement(),
            Direction::Back | Direction::Import | Direction::Finish => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, CommentsShape>) -> Result<BriefText, LayerError> {
        let over = task.over();
        let shape = task.shape();
        let krate = shape.krate();
        let target_keys = if task.facts().stale.is_empty() {
            task.facts().units
        } else {
            task.facts().stale
        };
        let dossier = dossier_path_for_task(over, shape, target_keys);
        let modules: Vec<&InDeliverable> = target_keys
            .iter()
            .filter_map(|key| shape.file_of_unit(key))
            .collect();
        let root_module = shape.root_module();
        let includes_root = root_module.is_some_and(|root| modules.contains(&root));

        let mut body = String::new();
        let _ = writeln!(
            body,
            "Write caller documentation (`//!`, `///`) and maintainer notes (`//`) for Rust crate {} (in `{}`).",
            krate.shown(),
            krate.folder(),
        );
        let _ = writeln!(
            body,
            "\nRead `{dossier}` first, then read the real Rust code in the modules below. Verify every non-code contract or untrusted hint directly against the Rust code before documenting it."
        );
        if !modules.is_empty() {
            body.push_str("\nModules in this task:\n");
            for file in &modules {
                let _ = writeln!(body, "- `{}`", krate.path(file));
            }
        }
        body.push('\n');
        body.push_str(COMMENT_PROSE_STYLE);
        body.push_str(
            "\nStructure and boundaries:\n\
            - `///` is strictly caller-facing: never mention private types, private fields, helper names, or internal data structures. Keep private items free of `///`, except where a clap derive (`Parser`, `Args`, `Subcommand`, `ValueEnum`) prints it as help: that text is owned by the `cli_docs` layer and counts as code here, so leave it as it is. Omit redundant `///` on standard trait impl methods (`fmt`, `from`) when the type doc already covers them. Document public modules (`pub mod`), include a concise `# Errors` section on public `Result`-returning functions (and `# Panics`/`# Safety` where needed), and add a short runnable `# Examples` doctest on key public entry points when a self-contained example clarifies usage.\n\
            - `//` is strictly maintainer-facing: add a short, complete sentence only where a genuine non-obvious invariant, ordering dependency, or subtle trap exists in the code immediately below. Leave obvious code uncommented, and leave private modules without `//!` headers.\n",
        );
        if includes_root {
            body.push_str(
                "- Crate root (`src/lib.rs` or `src/main.rs`): write a concise `//!` crate overview in 2 to 4 plain paragraphs explaining what the crate does, how its main public types fit together, and (when helpful for a library crate) a runnable `# Examples` doctest and/or a compact ASCII pipeline or state diagram, matching vocabulary from any overlapping documentation page.\n",
            );
        }
        body.push_str(
            "- Link only crate-local symbols with `[`...`]`. Write cross-crate and non-Rust types in plain backticks. Skip `compile_fail` doctests when `verify/negatives/` already covers them. Never cite `.fair/`, `design/`, or verification-oracle tokens.\n\
            \n\
            Hard gates enforced on submission:\n\
            - Never edit production or test code tokens (including `#[cfg(test)]`). Any non-comment code edit is refused on submission.\n\
            - Never modify or delete host-managed dossier or stamp files under `.fair/`.\n\
            - Run the crate's listed `check` calls (`doc`, `doctest` when available, and declared checks) and confirm all pass before calling `submit`.\n",
        );

        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&body));
        Ok(brief)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !task.facts().direction.is_carry() {
            return Ok(());
        }
        let over = task.over();
        let shape = task.shape();
        let krate = shape.krate();
        let kept = over.kept();
        let mut unreadable: BTreeSet<RepoPath> = BTreeSet::new();
        let mut citation_files: BTreeSet<InDeliverable> = task
            .facts()
            .stale
            .iter()
            .filter_map(|key| shape.file_of_unit(key).cloned())
            .collect();

        // Refuse any worker mutation, creation, or deletion of this task's host-managed kept
        // files (and any kept path in this task's diff) relative to the immutable post-BuildDossier
        // baseline, without flagging sibling parallel tiles' kept files replayed onto `accepted`.
        let mut kept_paths: BTreeSet<RepoPath> = BTreeSet::new();
        for unit_key in task.facts().units {
            if let Some(file) = shape.file_of_unit(unit_key) {
                kept_paths.insert(stamp_path_for(over, file));
                if shape.root_module() != Some(file) {
                    kept_paths.insert(module_dossier_path_for(over, file));
                }
            }
        }
        if !task.facts().units.is_empty() {
            kept_paths.insert(dossier_path_for_task(over, shape, task.facts().units));
        }
        for path in offered.changed().paths() {
            if kept.holds(path).is_some() {
                kept_paths.insert(path.clone());
            }
        }
        for kept_path in kept_paths {
            let before_text = over
                .files()
                .read_as::<SourceText>(&kept_path)?
                .present()
                .map_err(|fault| LayerError::malformed(kept_path.clone(), fault))?
                .map(|SourceText(text)| text);
            let after_same = match offered.files().read_as::<SourceText>(&kept_path)?.present() {
                Ok(after_text) => before_text == after_text.map(|SourceText(text)| text),
                Err(_) => false,
            };
            if !after_same {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(kept_path))
                        .text(" lies in the host-managed comments dossier/stamp folder; do not modify, add, or delete kept files"),
                );
            }
        }

        for path in offered.changed().paths() {
            if kept.holds(path).is_some() {
                continue;
            }
            let Some(file) = krate.file_of(path) else {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(" lies outside this crate's `src/` modules and kept comments folder; `comments` may edit comments in crate `src/*.rs` files only"),
                );
                continue;
            };
            if !is_src_module(krate.folder(), &file) {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(" is not a crate `src/*.rs` module; `comments` may edit comments in crate `src/*.rs` files only"),
                );
                continue;
            }
            citation_files.insert(file);

            let before = match over.reading().read(path) {
                Ok(Some(read)) => read,
                Ok(None) => {
                    unreadable.insert(path.clone());
                    out.refuse(
                        fair_base::CitedText::new()
                            .cite(fair_base::Cited::from(path.clone()))
                            .text(" did not exist before `comments`; do not create new source files during the comments pass"),
                    );
                    continue;
                }
                Err(why) if why.file().is_some() => {
                    unreadable.insert(path.clone());
                    out.refuse(fair_base::CitedText::from(&why));
                    continue;
                }
                Err(why) => return Err(why.into()),
            };
            let after = match over.reading().read_in(path, offered.files()) {
                Ok(Some(read)) => read,
                Ok(None) => {
                    unreadable.insert(path.clone());
                    out.refuse(
                        fair_base::CitedText::new()
                            .cite(fair_base::Cited::from(path.clone()))
                            .text(" was removed; `comments` may not delete crate source files"),
                    );
                    continue;
                }
                Err(why) if why.file().is_some() => {
                    unreadable.insert(path.clone());
                    out.refuse(fair_base::CitedText::from(&why));
                    continue;
                }
                Err(why) => return Err(why.into()),
            };
            if after.items().is_some_and(CodeItems::has_parse_error) {
                unreadable.insert(path.clone());
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(" has a Rust syntax error; fix the syntax without changing production or test code"),
                );
                continue;
            }
            if !before.same_code(&after) {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(" changed production or test code tokens; `comments` may edit comments (`///`, `//!`, `//`, `/* */`) only and must leave all production and `#[cfg(test)]` tokens unchanged, the `///` a clap derive prints as help among them"),
                );
            }
        }

        // Check forbidden verification oracle leak tokens in the comments of every stale/changed module in scope; its code is not this layer's to change.
        for file in &citation_files {
            let path = krate.path(file);
            if unreadable.contains(&path) {
                continue;
            }
            let comments = (over.reading().read_in(&path, offered.files())?)
                .and_then(|read| read.strip_comments(CommentScope::All, None));
            let said: BTreeSet<&str> = (comments.iter())
                .flat_map(|comments| &comments.removed)
                .flat_map(|comment| oracle_words(&comment.text))
                .collect();
            for tok in said {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(&format!(
                            " leaks verification oracle token `{tok}` in comments; remove it and describe the code directly"
                        )),
                );
            }
        }

        refuse_kept_citations_for_files(
            over,
            krate,
            offered,
            krate.folder(),
            &citation_files,
            &unreadable,
            out,
        )?;
        Ok(())
    }

    fn at_land(
        &self,
        land: &LandOver<'_, CommentsShape>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let shape = land.shape();
        let mut carried = BTreeSet::new();
        for key in land.facts().tasked {
            if shape.has_unit(key) && carried.insert(key.clone()) {
                out.count_carried(key.clone());
            }
        }
        for file in &shape.src_modules {
            let stamp = stamp_path_for(land.over(), file);
            if land.facts().written.contains(&stamp) {
                let key = UnitKey::of_file(file);
                if carried.insert(key.clone()) {
                    out.count_carried(key);
                }
            }
        }
        // When a carry-back lands hand edits to this crate's `src/*.rs` (or a tie-only edit to
        // this deliverable with no `.fair` design delta), the person's code and comments stand:
        // count those modules (and crate root) carried at the landed revision so the follow-on
        // cascade does not leave `comments` stale or rewrite the person's comments.
        if land.facts().kind == fair_layer::LandKind::Back {
            let krate = shape.krate();
            let edited_files: BTreeSet<&InDeliverable> = land
                .facts()
                .edits
                .iter()
                .filter_map(|edit| krate.file_of(edit.path()))
                .filter_map(|file| shape.src_modules.iter().find(|m| **m == file))
                .collect();
            if !edited_files.is_empty() {
                for file in edited_files {
                    let key = UnitKey::of_file(file);
                    if carried.insert(key.clone()) {
                        out.count_carried(key);
                    }
                }
                if let Some(root) = shape.root_module() {
                    let key = UnitKey::of_file(root);
                    if carried.insert(key.clone()) {
                        out.count_carried(key);
                    }
                }
            } else if land.facts().edits.is_empty()
                && land.facts().ties_changed
                && land.over().design().changes(land.facts().before).is_empty()
            {
                for file in &shape.src_modules {
                    let key = UnitKey::of_file(file);
                    if carried.insert(key.clone()) {
                        out.count_carried(key);
                    }
                }
            }
        }
        Ok(())
    }
}

impl RunsTasks<CommentsShape> for CommentsLayer {
    fn no_question(&self, task: &TaskOver<'_, CommentsShape>) -> Result<bool, LayerError> {
        if !task.facts().direction.is_carry() {
            return Ok(false);
        }
        if task.facts().stands.whole && task.facts().forced.is_empty() {
            return Ok(true);
        }
        if task.facts().stale.is_empty()
            && task.facts().forced.is_empty()
            && task.facts().why == [fair_layer::TaskWhy::Follows]
        {
            return Ok(true);
        }
        let shape = task.shape();
        let keys = if task.facts().stale.is_empty() {
            task.facts().units
        } else {
            task.facts().stale
        };
        if keys.is_empty() {
            return Ok(false);
        }
        for key in keys {
            let Some(file) = shape.file_of_unit(key) else {
                continue;
            };
            let path = shape.krate().path(file);
            if task.over().files().is_file(&path)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Orders `comments` strictly after overlapping `deliver.page::document` outputs (zero cycles
    /// because `comments` keeps `src/*.rs` in `extra_grants` rather than `outputs`) and, when a
    /// large crate exceeds [`COMMENTS_ROOM`], orders per-module tiles after the crate-root tile so
    /// the crate story lands first.
    fn order(
        &self,
        over: &Over<'_>,
        shape: &CommentsShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let multi_tile = shape.total_lines() > COMMENTS_ROOM;
        let root_file = shape.root_module();
        let root_stamp = root_file.map(|file| stamp_path_for(over, file));
        let mut out = BTreeMap::new();
        for unit in facts.units {
            let Some(file) = shape.file_of_unit(unit) else {
                continue;
            };
            let mut needs: BTreeSet<Token> = shape
                .overlapping_pages()
                .into_iter()
                .cloned()
                .map(Token::Content)
                .collect();
            if multi_tile
                && root_file != Some(file)
                && let Some(stamp) = &root_stamp
            {
                needs.insert(Token::Content(stamp.clone()));
            }
            if !needs.is_empty() {
                out.insert(
                    unit.clone(),
                    Reads {
                        gives: BTreeSet::new(),
                        needs,
                    },
                );
            }
        }
        Ok(out)
    }
}

/// Senior-maintainer review focus for the `comments` critic pass.
const COMMENT_CRITIC_FOCUS: &str = "\nWhat to flag (and nothing else):\n\
1. Factual errors, overclaims, stale statements, or missing `# Errors` on public `Result`-returning functions.\n\
2. Boundary violations: `///` on private items (never a clap derive's help text, which is code), private internals leaked into `///`, cross-crate `[`...`]` links, or `.fair/`/`design/` citations.\n\
3. Noise: comments that restate the signature, paraphrase a short body, add tautological `None`/`Result` boilerplate, repeat identical multi-sentence error blocks, or add `//` where the code is already clear.\n\
4. Unnatural prose: anything that reads stiff, passive, cryptic, vaguely worded, echoed from internal helper names, or mechanically generated instead of crisp `std`-style Rustdoc.\n\
\n\
Prefer deleting or trimming a comment to one clean line over expanding it. Make every suggested rewrite read like something a fluent Rust engineer would write by hand.\n";

/// Lists existing comment dossier files owned by the crate's current modules (`dossier.md` and,
/// when the crate splits into multiple tiles, `dossiers/<file>.md` for non-root modules).
fn existing_dossiers(over: &Over<'_>, shape: &CommentsShape) -> Result<Vec<RepoPath>, LayerError> {
    let mut dossiers = BTreeSet::new();
    let root_dossier = dossier_path(over);
    if over.files().is_file(&root_dossier)? {
        dossiers.insert(root_dossier);
    }
    if shape.total_lines() > COMMENTS_ROOM {
        let root = shape.root_module();
        for file in &shape.src_modules {
            if root == Some(file) {
                continue;
            }
            let path = module_dossier_path_for(over, file);
            if over.files().is_file(&path)? {
                dossiers.insert(path);
            }
        }
    }
    Ok(dossiers.into_iter().collect())
}

impl Audits<CommentsShape> for CommentsLayer {
    fn audits(&self, _over: &Over<'_>, shape: &CommentsShape) -> bool {
        let krate = shape.krate();
        krate.adopted() && krate.carried() && krate.lang().as_str() == "rust"
    }

    fn policy(&self) -> AuditPolicy {
        AuditPolicy::ONE_PASS
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &CommentsShape, path: &RepoPath) -> bool {
        let krate = shape.krate();
        let Some(file) = krate.file_of(path) else {
            return false;
        };
        is_src_module(krate.folder(), &file) && over.files().is_file(path).unwrap_or(false)
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        shape: &CommentsShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let krate = shape.krate();
        let mut body = String::new();
        let _ = writeln!(
            body,
            "Review the comments in Rust crate {} (in `{}`) as a senior Rust maintainer reviewing a pull request (pass {pass}).",
            krate.shown(),
            krate.folder(),
        );
        body.push_str(
            "\nThis session is strictly read-only with an empty write grant. Audit ONLY Rust comments (`//!`, `///`, `//`, `/* */`). Never flag code, string literals, or tie changes, and do not edit any files.\n",
        );

        let mut src_files = Vec::new();
        for file in &shape.src_modules {
            let path = krate.path(file);
            if over.files().is_file(&path)? {
                src_files.push(path);
            }
        }
        if !src_files.is_empty() {
            body.push_str("\nCrate `src/` files:\n");
            for path in &src_files {
                let _ = writeln!(body, "- `{path}`");
            }
        }

        let dossiers = existing_dossiers(over, shape)?;
        if !dossiers.is_empty() {
            body.push_str("\nReference dossier (read-only):\n");
            for path in &dossiers {
                let _ = writeln!(body, "- `{path}`");
            }
        }

        body.push('\n');
        body.push_str(COMMENT_PROSE_STYLE);
        body.push_str(COMMENT_CRITIC_FOCUS);
        body.push_str(
            "\nReporting findings:\n\
            - For each defect, call `finding` with kind `concrete edit needed`, the first affected `<crate>/src/*.rs` file path in `node`, every additional repository path in `targets`, and a clean suggested deletion or rewrite in `suggested`. Do not target `tests/`, `Cargo.toml`, or `.fair/` files.\n\
            - If comments are already tight, accurate, and natural, call `submit` with zero findings.\n",
        );
        brief.push(fair_base::CitedText::from(&body));
        Ok(())
    }

    fn consolidator_brief(
        &self,
        over: &Over<'_>,
        shape: &CommentsShape,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let krate = shape.krate();
        let mut body = String::new();
        let _ = writeln!(
            body,
            "Apply the review findings below to the comments in Rust crate {} (in `{}`) (pass {pass}).",
            krate.shown(),
            krate.folder(),
        );
        body.push_str("\nStrict write grant (edit ONLY these `src/*.rs` files):\n");
        for path in files {
            let _ = writeln!(body, "- `{path}`");
        }
        let dossiers = existing_dossiers(over, shape)?;
        if !dossiers.is_empty() {
            body.push_str("\nReference dossier (read-only):\n");
            for path in &dossiers {
                let _ = writeln!(body, "- `{path}`");
            }
        }
        body.push_str("\nReview findings to resolve:\n");
        for (idx, finding) in findings.iter().enumerate() {
            let cited: Vec<String> = finding.files.iter().map(|p| format!("`{p}`")).collect();
            let _ = write!(
                body,
                "{}. [{}] {}",
                idx + 1,
                cited.join(", "),
                Plainly(&finding.text),
            );
            let suggested = Plainly(&finding.suggested).to_string();
            if !suggested.is_empty() {
                let _ = write!(body, " Suggested fix: {suggested}");
            }
            body.push('\n');
        }
        body.push('\n');
        body.push_str(COMMENT_PROSE_STYLE);
        body.push_str(
            "\nHard gates enforced on submission:\n\
            - Write grant: edit ONLY the exact granted `src/*.rs` files listed above.\n\
            - Comments AST slice ONLY: edit comments (`//!`, `///`, `//`, `/* */`) only. Never mutate any production or `#[cfg(test)]` code tokens (`same_code` is enforced on submission).\n\
            - Keep `///` caller-only, keep private items free of `///` (a clap derive's help text is code: leave it as it is), link only crate-local symbols with `[`...`]`, and never cite host-kept folders (`.fair/`, `design/`) or verification-oracle tokens.\n\
            - Never modify, add, or delete host-managed dossier or stamp files under `.fair/layers/`.\n\
            - Run the crate's listed `check` calls (`doc`, `doctest` when available, and declared checks) and confirm all pass before calling `submit`.\n",
        );
        brief.push(fair_base::CitedText::from(&body));
        Ok(())
    }
}

/// Zero-LLM `Transform<CommentsShape>` performing per-module fresh vs. incremental comment
/// stripping on the task's stale `src/*.rs` modules, writing the tile's disjoint dossier path
/// in the layer's `comments/` with harvested + upstream hints, and updating stale unit
/// stamps.
pub(crate) struct BuildDossier;

impl Transform<CommentsShape> for BuildDossier {
    fn name(&self) -> StepName {
        fair_base::fixed!(StepName, "build-dossier")
    }

    fn run(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        let over = task.over();
        let shape = task.shape();
        let krate = shape.krate();
        let facts = task.facts();

        let target_keys = if facts.stale.is_empty() {
            facts.units
        } else {
            facts.stale
        };
        let mut stale_modules: BTreeSet<InDeliverable> = target_keys
            .iter()
            .filter_map(|key| shape.file_of_unit(key).cloned())
            .collect();
        if stale_modules.is_empty() {
            stale_modules.extend(shape.src_modules.iter().cloned());
        }

        let mut all_hints = Vec::new();
        for file in &stale_modules {
            let unit_key = UnitKey::of_file(file);
            let forced = facts.forced.contains(&unit_key);
            let stamp_exists = match facts.base_files {
                Some(base) => base.is_file(&stamp_path_for(over, file))?,
                None => false,
            };
            let mode = match facts.base_files {
                Some(base) if !facts.fresh && !forced && stamp_exists => {
                    StripMode::Incremental(base)
                }
                _ => StripMode::Fresh,
            };
            let stripped = strip_single_module_comments(over, krate, file, mode)?;
            for (path, text) in stripped.rewritten {
                out.write(path, &Written::text(&text))?;
            }
            all_hints.extend(stripped.hints);
        }

        let dossier = dossier_path_for_task(over, shape, target_keys);
        let built = build_dossier(over, krate, &all_hints)?;
        out.write(dossier, &Written::text(&built.markdown))?;

        for file in &stale_modules {
            let stamp = stamp_path_for(over, file);
            let prod = shape.prod_digest(file);
            let doss = shape.dossier_digest(over, file);
            let body = format!("{file}\t{prod}\t{doss}\n");
            out.write(stamp, &Written::text(&body))?;
        }
        Ok(())
    }
}

/// Path of the crate's root comment dossier under its kept comments stage folder:
/// the layer's `comments/dossier.md`.
#[must_use]
pub(crate) fn dossier_path(over: &Over<'_>) -> RepoPath {
    let comments = CodeLayer::Comments.name();
    let file = fair_base::fixed!(RepoPath, "dossier.md");
    over.kept_of(&comments).join(&file)
}

/// Disjoint dossier path owned by non-root module `file`:
/// the layer's `comments/dossiers/<file>.md`.
#[must_use]
pub(crate) fn module_dossier_path_for(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    let base = over.kept_of(&CodeLayer::Comments.name());
    let rel = format!("dossiers/{}.md", file.word());
    match rel.parse::<RepoPath>() {
        Ok(path) => base.join(&path),
        Err(_) => base.join(&fair_base::fixed!(RepoPath, "dossiers/unit.md")),
    }
}

/// Single authoritative dossier path written by [`BuildDossier`] and named by [`CommentsLayer::brief`]
/// for a task over `target_keys`: the layer's `comments/dossier.md` when the crate root is
/// in `target_keys`, otherwise `comments/dossiers/<first_sorted_module>.md`.
#[must_use]
fn dossier_path_for_task(
    over: &Over<'_>,
    shape: &CommentsShape,
    target_keys: &[UnitKey],
) -> RepoPath {
    if let Some(root) = shape.root_module()
        && target_keys.contains(&UnitKey::of_file(root))
    {
        return dossier_path(over);
    }
    let first_file = target_keys
        .iter()
        .filter_map(|key| shape.file_of_unit(key))
        .min();
    match first_file {
        Some(file) => module_dossier_path_for(over, file),
        None => dossier_path(over),
    }
}

/// Path of one module's comments stamp under the layer's `comments/stamps/`.
#[must_use]
pub(crate) fn stamp_path_for(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    let base = over.kept_of(&CodeLayer::Comments.name());
    let rel = format!("stamps/{}.stamp", file.word());
    match rel.parse::<RepoPath>() {
        Ok(path) => base.join(&path),
        Err(_) => base.join(&fair_base::fixed!(RepoPath, "stamps/unit.stamp")),
    }
}

/// Strips production comments from one module `file` of `krate` according to `mode`.
fn strip_single_module_comments(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    mode: StripMode<'_>,
) -> Result<StrippedCrate, LayerError> {
    let single = BTreeSet::from([file.clone()]);
    strip_modules_comments(over, krate, &single, mode)
}

/// Strips production comments from the selected `modules` of `krate` according to `mode`.
fn strip_modules_comments(
    over: &Over<'_>,
    krate: &Crate,
    modules: &BTreeSet<InDeliverable>,
    mode: StripMode<'_>,
) -> Result<StrippedCrate, LayerError> {
    let folder = krate.folder();
    let reading = over.reading();
    let mut rewritten = BTreeMap::new();
    let mut hints = Vec::new();
    for file in modules {
        let code_path = file.under(folder);
        let Some(read) = reading.read(&code_path)? else {
            continue;
        };
        if read.is_skeleton_stub() || read.items().is_some_and(CodeItems::has_parse_error) {
            continue;
        }
        let base_read = match mode {
            StripMode::Fresh => None,
            StripMode::Incremental(base_files) => {
                let parsed = reading.read_in(&code_path, base_files)?;
                if parsed
                    .as_ref()
                    .and_then(ReadFile::items)
                    .is_some_and(CodeItems::has_parse_error)
                {
                    continue;
                }
                parsed
            }
        };
        let Some(stripped) = read.strip_comments(CommentScope::Production, base_read.as_ref())
        else {
            continue;
        };
        for comment in &stripped.removed {
            if matches!(mode, StripMode::Fresh)
                && matches!(comment.kind, CommentKind::OuterDoc | CommentKind::InnerDoc)
            {
                // Fresh rebuilds strip stale doc comments without recycling them as hints,
                // so prior wording cannot anchor the new pass.
                continue;
            }
            let trimmed = comment.text.trim();
            if trimmed.is_empty() || trimmed == SKELETON_STUB_TEXT {
                continue;
            }
            hints.push(HarvestedHint {
                file: code_path.clone(),
                line: comment.line.get(),
                anchor: comment.anchor.as_deref().map(str::to_owned),
                kind: comment.kind,
                text: trimmed.to_owned(),
            });
        }
        let text = stripped.text.trim_start_matches('\n').to_owned();
        if read.text().is_none_or(|orig| orig != text) {
            rewritten.insert(code_path, text);
        }
    }
    Ok(StrippedCrate { rewritten, hints })
}

/// Builds the deterministic filtered comment dossier for `krate` over `over`.
///
/// # Errors
/// When listing crate files, reading source or outline files, or reading ties fails.
pub(crate) fn build_dossier(
    over: &Over<'_>,
    krate: &Crate,
    hints: &[HarvestedHint],
) -> Result<BuiltDossier, LayerError> {
    let modules = collect_crate_src_modules(over, krate)?;
    let root_module = pick_root_module(&modules);
    let read = read_dossier(over, krate.folder(), &modules)?;
    let data = dossier_data(over, &read);
    let markdown = render_dossier_markdown(over.design(), &data, hints);
    let file_digests = compute_file_digests(over, &read, hints, root_module.as_ref());
    Ok(BuiltDossier {
        markdown,
        file_digests,
    })
}

/// Whether `file` under `folder` is a Rust source module under `src/`.
pub(crate) fn is_src_module(folder: &RepoDir, file: &InDeliverable) -> bool {
    let rel = format!("{}", file.word());
    rel.starts_with("src/") && is_crate_source(folder, file)
}

/// Collects every non-test `src/**/*.rs` module of `krate` in deterministic sorted order.
pub(crate) fn collect_crate_src_modules(
    over: &Over<'_>,
    krate: &Crate,
) -> Result<BTreeSet<InDeliverable>, LayerError> {
    let folder = krate.folder();
    let mut modules = BTreeSet::new();
    for path in over.files().paths(folder)? {
        if let Some(file) = InDeliverable::within(folder, &path)
            && !krate.verify_module(&path)
            && is_src_module(folder, &file)
        {
            modules.insert(file);
        }
    }
    for (_, file) in krate.modules() {
        if is_src_module(folder, file) {
            modules.insert(file.clone());
        }
    }
    Ok(modules)
}

/// Whether a normalized `via` attribute name marks a caller-visible or runtime boundary contract.
fn is_boundary_via(name: &str) -> bool {
    matches!(
        name,
        "restrict"
            | "reject"
            | "must_use"
            | "outside"
            | "observed"
            | "fact"
            | "wire"
            | "wire_name"
            | "store.file"
    ) || name.starts_with("clock.")
}

/// One non-test item in a crate module, classified across the three attention tiers.
struct ClassifiedItem {
    file: InDeliverable,
    symbol: String,
    is_public: bool,
    tier1: Vec<String>,
    tier2: Vec<String>,
}

/// Owned snapshot of one crate-scoped `CostEntry` for rendering and per-file digesting.
struct ScopedCost {
    key: Option<NodeKey>,
    command: String,
    rank: usize,
    grade: String,
    factors: Option<u32>,
    magnitude: Option<i64>,
    worst: Option<String>,
    regimes: Vec<String>,
    tolerated: Vec<String>,
}

/// Overlapping `deliver.page` deliverable discovered for this crate.
pub(crate) struct OverlappingPage {
    pub(crate) key: NodeKey,
    pub(crate) path: String,
    pub(crate) wait_paths: Vec<RepoPath>,
    pub(crate) about: String,
    pub(crate) vocab_path: RepoPath,
    pub(crate) vocab_label: &'static str,
    pub(crate) vocab_excerpt: Option<String>,
    pub(crate) vocab_digest: Option<Digest>,
    pub(crate) nodes: BTreeSet<NodeKey>,
}

/// Overlapping `deliver.page` deliverables and per-node lookup indices.
pub(crate) struct OverlappingPages {
    pub(crate) pages: Vec<OverlappingPage>,
    pub(crate) explicit_by_node: BTreeMap<NodeKey, Vec<String>>,
    pub(crate) all_by_node: BTreeMap<NodeKey, Vec<String>>,
}

/// What a dossier reads of the crate's files, its ties and the pages beside it.
struct DossierRead {
    folder: RepoDir,
    modules: BTreeSet<InDeliverable>,
    items: Vec<RawItem>,
    all_tied_nodes: BTreeSet<NodeKey>,
    scope_nodes_order: Vec<NodeKey>,
    scope_nodes: BTreeSet<NodeKey>,
    pages: OverlappingPages,
    via_by_node: BTreeMap<NodeKey, Vec<NodeVia>>,
    rules_by_node: BTreeMap<NodeKey, Vec<NodeKey>>,
}

/// Precomputed crate-wide facts joined from `.fair`, ties, prover, costs, and pages.
struct DossierData<'r> {
    read: &'r DossierRead,
    items_by_file: BTreeMap<InDeliverable, Vec<ClassifiedItem>>,
    must_check_ledger: Vec<LedgerRow>,
    scoped_costs: Vec<ScopedCost>,
}

fn read_dossier(
    over: &Over<'_>,
    folder: &RepoDir,
    modules: &BTreeSet<InDeliverable>,
) -> Result<DossierRead, LayerError> {
    let design = over.design();
    let (own_nodes_order, own_nodes) = collect_own_nodes(design, over.deliverable());
    let (items, all_tied_nodes) = collect_module_items(over, folder, modules)?;

    let mut scope_nodes = own_nodes;
    let mut scope_nodes_order = own_nodes_order;
    for &key in &all_tied_nodes {
        if scope_nodes.insert(key) {
            scope_nodes_order.push(key);
        }
    }
    let pages = collect_overlapping_pages(design, &scope_nodes, over.files())?;
    let via_by_node = (scope_nodes.iter())
        .map(|&key| (key, design.node_via_attributes(key)))
        .collect();
    let rules_by_node = (scope_nodes.iter())
        .map(|&key| (key, design.rules_citing(key)))
        .collect();

    Ok(DossierRead {
        folder: folder.clone(),
        modules: modules.clone(),
        items,
        all_tied_nodes,
        scope_nodes_order,
        scope_nodes,
        pages,
        via_by_node,
        rules_by_node,
    })
}

/// Joins `read` with what the design's checks found, which decides every goal of it.
fn dossier_data<'r>(over: &Over<'_>, read: &'r DossierRead) -> DossierData<'r> {
    let design = over.design();
    let deliverable = over.deliverable();
    let scope_nodes = &read.scope_nodes;

    let (must_check_ledger, assumption_nodes) = partition_ledger(design, deliverable, scope_nodes);
    let (scoped_costs, tolerated_nodes) =
        collect_scoped_costs(design, deliverable, scope_nodes, &read.via_by_node);

    let mut items_by_file: BTreeMap<InDeliverable, Vec<ClassifiedItem>> = BTreeMap::new();
    for file in &read.modules {
        items_by_file.insert(file.clone(), Vec::new());
    }
    let ctx = ClassifyCtx {
        design,
        via_by_node: &read.via_by_node,
        rules_by_node: &read.rules_by_node,
        assumption_nodes: &assumption_nodes,
        tolerated_nodes: &tolerated_nodes,
        explicit_pages_by_node: &read.pages.explicit_by_node,
        all_pages_by_node: &read.pages.all_by_node,
    };
    for (file, symbol, is_public, tied_nodes) in read.items.iter().cloned() {
        let (tier1, tier2) = classify_item(&ctx, &symbol, is_public, &tied_nodes);
        items_by_file
            .entry(file.clone())
            .or_default()
            .push(ClassifiedItem {
                file,
                symbol,
                is_public,
                tier1,
                tier2,
            });
    }

    DossierData {
        read,
        items_by_file,
        must_check_ledger,
        scoped_costs,
    }
}

fn collect_own_nodes(
    design: &Design,
    deliverable: &Deliverable,
) -> (Vec<NodeKey>, BTreeSet<NodeKey>) {
    let mut order = Vec::new();
    let mut set = BTreeSet::new();
    for part in design.parts() {
        if !design.holds_part(deliverable, part) {
            continue;
        }
        let Some(node) = part.as_node() else {
            continue;
        };
        if design.deliverables().declares(&node.key) {
            continue;
        }
        if set.insert(node.key) {
            order.push(node.key);
        }
    }
    (order, set)
}

type RawItem = (InDeliverable, String, bool, BTreeSet<NodeKey>);

fn collect_module_items(
    over: &Over<'_>,
    folder: &RepoDir,
    modules: &BTreeSet<InDeliverable>,
) -> Result<(Vec<RawItem>, BTreeSet<NodeKey>), LayerError> {
    let carries = TieRole::code(CodeRole::CARRIES);
    let reading = over.reading();
    let mut raw_items = Vec::new();
    let mut all_tied = BTreeSet::new();
    for file in modules {
        let code_path = file.under(folder);
        let Some(read) = reading.read(&code_path)? else {
            continue;
        };
        if read.is_skeleton_stub() {
            continue;
        }
        let Some(items) = read.items() else {
            continue;
        };
        let mut seen = BTreeSet::new();
        for item in items.every() {
            if !item.kind().facts::<RequiresTie>().0 || item.test() || item.macro_generated() {
                continue;
            }
            let Some(symbol) = item.symbol() else {
                continue;
            };
            if !seen.insert(symbol.clone()) {
                continue;
            }
            let key = ItemKey::new(code_path.clone(), symbol.clone());
            let tied_nodes: BTreeSet<NodeKey> = over
                .of_item(&key)?
                .filter(|row| row.tie().role() == carries)
                .filter_map(|row| row.tie().node())
                .collect();
            all_tied.extend(tied_nodes.iter().copied());
            raw_items.push((
                file.clone(),
                format!("{}", symbol.word()),
                item.is_public(),
                tied_nodes,
            ));
        }
    }
    Ok((raw_items, all_tied))
}

fn ledger_row_in_scope(
    row: &LedgerRow,
    deliverable: &Deliverable,
    scope_nodes: &BTreeSet<NodeKey>,
) -> bool {
    if row.node().is_some_and(|key| scope_nodes.contains(&key)) {
        return true;
    }
    row.design_file()
        .and_then(fair_base::DesignFile::as_fair)
        .is_some_and(|file| deliverable.holds(file.folder()))
}

/// Whether the node `key` is stated as a fact of the outside world.
fn is_fact(design: &Design, key: NodeKey) -> bool {
    (design.node_via_attributes(key).iter()).any(|via| via.name == "fact")
}

/// Whether `row` is of a rule that is a fact of the outside world, which its source answers for.
fn is_fact_row(design: &Design, row: &LedgerRow) -> bool {
    match row.outcome() {
        RowOutcome::Assumed => true,
        RowOutcome::Holds(EvidenceKind::Stated) => {
            row.node().is_some_and(|key| is_fact(design, key))
        }
        _ => false,
    }
}

fn partition_ledger(
    design: &Design,
    deliverable: &Deliverable,
    scope_nodes: &BTreeSet<NodeKey>,
) -> (Vec<LedgerRow>, BTreeSet<NodeKey>) {
    let mut must_check = Vec::new();
    let mut assumption_nodes = BTreeSet::new();
    for row in design.ledger().rows() {
        if !ledger_row_in_scope(row, deliverable, scope_nodes) {
            continue;
        }
        let relies_on_assumption = is_fact_row(design, row) || !row.assumed().is_empty();
        if relies_on_assumption {
            if let Some(key) = row.node() {
                assumption_nodes.insert(key);
            }
            for path in row.assumed() {
                if let Some((key, _)) = design.selected(path) {
                    assumption_nodes.insert(key);
                }
            }
        }
        match row.outcome() {
            RowOutcome::Holds(_) if !relies_on_assumption => {}
            RowOutcome::Holds(_)
            | RowOutcome::Breaks
            | RowOutcome::Undecided(_)
            | RowOutcome::Faulted
            | RowOutcome::Assumed => must_check.push(row.clone()),
            RowOutcome::OfCall | RowOutcome::NotAsked => {}
        }
    }
    (must_check, assumption_nodes)
}

fn collect_scoped_costs(
    design: &Design,
    deliverable: &Deliverable,
    scope_nodes: &BTreeSet<NodeKey>,
    via_by_node: &BTreeMap<NodeKey, Vec<NodeVia>>,
) -> (Vec<ScopedCost>, BTreeSet<NodeKey>) {
    let costs = design.costs(None);
    let mut scoped = Vec::new();
    let mut tolerated_nodes = BTreeSet::new();
    for entry in costs.entries() {
        let resolved_key = entry
            .key
            .or_else(|| design.selected(entry.command).map(|(k, _)| k));
        let in_scope = resolved_key.is_some_and(|key| scope_nodes.contains(&key))
            || design
                .selected(entry.command)
                .and_then(|(k, _)| design.part(&PartKey::Section(k)))
                .is_some_and(|part| design.holds_part(deliverable, part));
        if !in_scope {
            continue;
        }
        let (grade, factors, magnitude, worst, regimes, tolerated) = match entry.weighed {
            Some(w) => (
                w.grade,
                Some(w.factors),
                w.magnitude,
                Some(w.worst),
                w.regimes,
                w.tolerated.to_vec(),
            ),
            None => (
                "unweighed".to_owned(),
                None,
                None,
                None,
                Vec::new(),
                Vec::new(),
            ),
        };
        if !tolerated.is_empty()
            && let Some(key) = resolved_key
        {
            tolerated_nodes.insert(key);
        }
        scoped.push(ScopedCost {
            key: resolved_key,
            command: entry.command.to_string(),
            rank: entry.rank,
            grade,
            factors,
            magnitude,
            worst,
            regimes,
            tolerated,
        });
    }
    for (&node, vias) in via_by_node {
        if vias.iter().any(|via| via.name == "cost.tolerate") {
            tolerated_nodes.insert(node);
        }
    }
    (scoped, tolerated_nodes)
}

pub(crate) fn collect_overlapping_pages(
    design: &Design,
    scope_nodes: &BTreeSet<NodeKey>,
    files: &dyn Files,
) -> Result<OverlappingPages, LayerError> {
    let page_kind = fair_base::fixed!(KindName, "page");
    let about_field = fair_base::fixed!(Name, "about");
    let index_field = fair_base::fixed!(Name, "index");
    let docs_dir = fair_base::fixed!(Name, "docs");
    let doc_layer = fair_base::fixed!(LayerName, "document");
    let outline_file = fair_base::fixed!(RepoPath, "outline.md");

    let mut pages = Vec::new();
    let mut explicit_by_node: BTreeMap<NodeKey, Vec<String>> = BTreeMap::new();
    let mut all_by_node: BTreeMap<NodeKey, Vec<String>> = BTreeMap::new();
    let mut page_list: Vec<&Deliverable> = design
        .deliverables()
        .iter()
        .filter(|d| d.kind == page_kind)
        .collect();
    page_list.sort_by_key(|d| d.key);

    for page in page_list {
        let Some(covered) = page.covered() else {
            continue;
        };
        let mut overlap = BTreeSet::new();
        let mut explicit = BTreeSet::new();
        for &key in scope_nodes {
            let part_key = PartKey::Section(key);
            let mut top = key;
            while let Some(parent) = design.node(top).and_then(|n| n.parent) {
                top = parent;
            }
            if let Some(part) = design.part(&part_key)
                && design.holds_part(page, part)
                && covered.sees(part.file.folder(), design.node_is_pub(top))
            {
                overlap.insert(key);
                if covered.parts().contains(&part_key) {
                    explicit.insert(key);
                }
            }
        }
        if overlap.is_empty() {
            continue;
        }
        let path = page.entry().to_string();
        let about = page.text_of(&about_field).trim().to_owned();
        let outline_path = KeptFolder::Shared
            .dir()
            .below(&RepoDir::from(&docs_dir))
            .below(&RepoDir::from(&page.key))
            .below(&RepoDir::from(doc_layer.name()))
            .join(&outline_file);
        let vocab = read_overlapping_page_vocab(page, &index_field, &outline_path, files)?;
        for &node in &overlap {
            all_by_node.entry(node).or_default().push(path.clone());
        }
        for &node in &explicit {
            explicit_by_node.entry(node).or_default().push(path.clone());
        }
        pages.push(OverlappingPage {
            key: page.key,
            path,
            wait_paths: vocab.wait_paths,
            about,
            vocab_path: vocab.path,
            vocab_label: vocab.label,
            vocab_excerpt: vocab.excerpt,
            vocab_digest: vocab.digest,
            nodes: overlap,
        });
    }
    Ok(OverlappingPages {
        pages,
        explicit_by_node,
        all_by_node,
    })
}

struct PageVocab {
    wait_paths: Vec<RepoPath>,
    path: RepoPath,
    label: &'static str,
    excerpt: Option<String>,
    digest: Option<Digest>,
}

fn read_overlapping_page_vocab(
    page: &Deliverable,
    index_field: &Name,
    outline_path: &RepoPath,
    files: &dyn Files,
) -> Result<PageVocab, LayerError> {
    match page.entry() {
        RepoEntry::File(page_path) => {
            let wait_paths = vec![page_path.clone()];
            let live = files
                .read_as::<SourceText>(&page_path)?
                .present()
                .map_err(|fault| LayerError::malformed(page_path.clone(), fault))?
                .map(|SourceText(text)| text);
            if let Some(text) = live {
                let digest = Digest::of(text.as_bytes());
                let excerpt = extract_page_vocab_excerpt(&text);
                return Ok(PageVocab {
                    wait_paths,
                    path: page_path,
                    label: "Page excerpt",
                    excerpt: Some(excerpt),
                    digest: Some(digest),
                });
            }
            let outline = read_outline_fallback(outline_path, files)?;
            let digest = outline.as_deref().map(|t| Digest::of(t.as_bytes()));
            Ok(PageVocab {
                wait_paths,
                path: outline_path.clone(),
                label: "Outline",
                excerpt: outline,
                digest,
            })
        }
        RepoEntry::Dir(dir) => {
            let raw_index = page.text_of(index_field).trim();
            let index_rel = if raw_index.is_empty() {
                fair_base::fixed!(RepoPath, "README.md")
            } else {
                raw_index
                    .parse::<RepoPath>()
                    .unwrap_or(fair_base::fixed!(RepoPath, "README.md"))
            };
            let index_path = dir.join(&index_rel);
            let mut md_files: Vec<RepoPath> = files
                .paths(&dir)?
                .into_iter()
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")))
                .collect();
            md_files.sort();
            let mut wait_paths = md_files.clone();
            if !wait_paths.contains(&index_path) {
                wait_paths.insert(0, index_path.clone());
            }
            let mut combined = String::new();
            let mut digest_buf = String::new();
            for md_path in &md_files {
                if let Some(SourceText(text)) = files
                    .read_as::<SourceText>(md_path)?
                    .present()
                    .map_err(|fault| LayerError::malformed(md_path.clone(), fault))?
                {
                    let _ = writeln!(digest_buf, "{md_path}\n{text}");
                    let _ = writeln!(
                        combined,
                        "<!-- {md_path} -->\n{}\n",
                        extract_page_vocab_excerpt(&text)
                    );
                }
            }
            if !combined.is_empty() {
                let digest = Digest::of(digest_buf.as_bytes());
                let excerpt = truncate_utf8(combined.trim(), MAX_PAGE_OUTLINE_BYTES);
                return Ok(PageVocab {
                    wait_paths,
                    path: index_path,
                    label: "Folder docs excerpt",
                    excerpt: Some(excerpt),
                    digest: Some(digest),
                });
            }
            let outline = read_outline_fallback(outline_path, files)?;
            let digest = outline.as_deref().map(|t| Digest::of(t.as_bytes()));
            Ok(PageVocab {
                wait_paths,
                path: outline_path.clone(),
                label: "Outline",
                excerpt: outline,
                digest,
            })
        }
    }
}

fn read_outline_fallback(
    outline_path: &RepoPath,
    files: &dyn Files,
) -> Result<Option<String>, LayerError> {
    Ok(files
        .read_as::<SourceText>(outline_path)?
        .present()
        .map_err(|fault| LayerError::malformed(outline_path.clone(), fault))?
        .map(|SourceText(text)| text))
}

struct ClassifyCtx<'a> {
    design: &'a Design,
    via_by_node: &'a BTreeMap<NodeKey, Vec<NodeVia>>,
    rules_by_node: &'a BTreeMap<NodeKey, Vec<NodeKey>>,
    assumption_nodes: &'a BTreeSet<NodeKey>,
    tolerated_nodes: &'a BTreeSet<NodeKey>,
    explicit_pages_by_node: &'a BTreeMap<NodeKey, Vec<String>>,
    all_pages_by_node: &'a BTreeMap<NodeKey, Vec<String>>,
}

fn classify_item(
    ctx: &ClassifyCtx<'_>,
    symbol: &str,
    is_public: bool,
    tied_nodes: &BTreeSet<NodeKey>,
) -> (Vec<String>, Vec<String>) {
    // Trait impl methods (`<T as Trait>::method`) inherit the trait or type contract, and untied
    // Rust helpers belong to the default bucket rather than forcing `//` trap comments.
    if symbol.starts_with('<') || tied_nodes.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let mut primary_tier1 = false;
    let mut tier1: BTreeSet<String> = BTreeSet::new();
    let mut tier2: BTreeSet<String> = BTreeSet::new();
    let mut is_opaque = false;
    let mut cited_rules: BTreeSet<String> = BTreeSet::new();
    let mut explicit_pages: BTreeSet<String> = BTreeSet::new();
    let mut folder_pages: BTreeSet<String> = BTreeSet::new();
    let mut has_assumption = false;
    let mut has_tolerate = false;

    for &node in tied_nodes {
        if is_public {
            if ctx.design.node_is_opaque(node) {
                is_opaque = true;
            }
            if ctx.design.node_has_where(node) {
                tier1.insert("where".to_owned());
                primary_tier1 = true;
            }
        }
        if let Some(vias) = ctx.via_by_node.get(&node) {
            for via in vias {
                if is_public && is_boundary_via(&via.name) {
                    tier1.insert(format!("via {}", via.name));
                    primary_tier1 = true;
                }
                if via.name == "cost.table" {
                    tier2.insert("via cost.table".to_owned());
                }
                if via.name == "cost.budget" {
                    tier2.insert("via cost.budget".to_owned());
                }
                if via.name == "cost.tolerate" {
                    has_tolerate = true;
                }
            }
        }
        if ctx.design.node_has_declarative_postcondition(node) {
            tier2.insert("declarative postcondition (∈ T where ...)".to_owned());
        }
        if ctx.assumption_nodes.contains(&node) {
            has_assumption = true;
        }
        if ctx.tolerated_nodes.contains(&node) {
            has_tolerate = true;
        }
        if let Some(rules) = ctx.rules_by_node.get(&node) {
            for &rule in rules {
                if ctx.assumption_nodes.contains(&rule) {
                    has_assumption = true;
                }
                if is_public {
                    cited_rules.insert(short_node_name(ctx.design, rule));
                }
            }
        }
        if is_public {
            if let Some(pages) = ctx.explicit_pages_by_node.get(&node) {
                explicit_pages.extend(pages.iter().cloned());
            }
            if let Some(pages) = ctx.all_pages_by_node.get(&node) {
                folder_pages.extend(pages.iter().cloned());
            }
        }
    }

    if is_public {
        if has_assumption {
            tier1.insert("fact of the outside".to_owned());
            primary_tier1 = true;
        }
        if has_tolerate {
            tier1.insert("cost.tolerate".to_owned());
            primary_tier1 = true;
        }
        for page in explicit_pages {
            tier1.insert(format!("deliver.page({page})"));
            primary_tier1 = true;
        }
        if primary_tier1 {
            if is_opaque {
                tier1.insert("pub opaque".to_owned());
            }
            if let Some(rules_tag) = format_cited_rules(&cited_rules) {
                tier1.insert(rules_tag);
            }
            for page in folder_pages {
                tier1.insert(format!("deliver.page({page})"));
            }
        }
    } else {
        if has_assumption {
            tier2.insert("fact of the outside".to_owned());
        }
        if has_tolerate {
            tier2.insert("cost.tolerate".to_owned());
        }
    }

    (tier1.into_iter().collect(), tier2.into_iter().collect())
}

fn format_cited_rules(cited_rules: &BTreeSet<String>) -> Option<String> {
    if cited_rules.is_empty() {
        return None;
    }
    let preview: Vec<&str> = cited_rules.iter().take(4).map(String::as_str).collect();
    let extra = cited_rules.len().saturating_sub(preview.len());
    if extra > 0 {
        Some(format!("rule({}, +{extra})", preview.join(", ")))
    } else {
        Some(format!("rule({})", preview.join(", ")))
    }
}

fn short_node_name(design: &Design, key: NodeKey) -> String {
    design
        .node(key)
        .and_then(|part| part.label.path())
        .map_or_else(
            || design.shown(key).cited().to_string(),
            |path| path.last().as_str().to_owned(),
        )
}

fn render_dossier_markdown(
    design: &Design,
    data: &DossierData<'_>,
    hints: &[HarvestedHint],
) -> String {
    let mut out = String::new();
    let crate_label = if data.read.folder.is_top() {
        "."
    } else {
        data.read.folder.path_text()
    };
    let _ = writeln!(out, "# Comment dossier for `{crate_label}`\n");
    render_attention_map(data, &mut out);
    render_must_check(design, data, hints, &mut out);
    render_reference_only(data, &mut out);
    out
}

fn render_attention_map(data: &DossierData<'_>, out: &mut String) {
    out.push_str("## 1. Attention map\n\n");

    let all_items: Vec<&ClassifiedItem> = data
        .items_by_file
        .values()
        .flat_map(|items| items.iter())
        .collect();

    out.push_str("### Caller-contract hotspots (`///`)\n");
    let mut tier1_count = 0usize;
    for item in &all_items {
        if item.tier1.is_empty() {
            continue;
        }
        tier1_count += 1;
        let vis = if item.is_public { "pub" } else { "internal" };
        let _ = writeln!(
            out,
            "- `{}`: `{}` ({vis}) — triggers: {}",
            item.file,
            item.symbol,
            item.tier1.join(", ")
        );
    }
    if tier1_count == 0 {
        out.push_str("- (none)\n");
    }

    out.push_str("\n### Implementation-invariant hotspots (`//`)\n");
    let mut tier2_count = 0usize;
    for item in &all_items {
        if item.tier2.is_empty() {
            continue;
        }
        tier2_count += 1;
        let vis = if item.is_public { "pub" } else { "internal" };
        let _ = writeln!(
            out,
            "- `{}`: `{}` ({vis}) — triggers: {}",
            item.file,
            item.symbol,
            item.tier2.join(", ")
        );
    }
    if tier2_count == 0 {
        out.push_str("- (none)\n");
    }

    out.push_str(
        "\n### All other items\n\
        - Public items: one short, crisp line unless a non-obvious edge case exists. Private items: zero `///` (a clap derive's help text is code, not a comment), and `//` only at a genuine non-obvious trap.\n\n",
    );
}

fn render_must_check(
    design: &Design,
    data: &DossierData<'_>,
    hints: &[HarvestedHint],
    out: &mut String,
) {
    out.push_str("## 2. Must check\n\n");
    render_assumptions_and_undecided(design, data, out);
    render_tolerated_costs(design, data, out);
    render_boundary_contracts(design, data, out);
    render_overlapping_pages(design, data, out);
    render_untrusted_hints(hints, out);
}

fn render_assumptions_and_undecided(design: &Design, data: &DossierData<'_>, out: &mut String) {
    out.push_str("### Facts of the outside and undecided obligations\n");
    out.push_str(
        "> The facts of the outside world and the undecided prover obligations below are NOT proved guarantees. Document caller or maintainer preconditions accurately and never state them as proved.\n",
    );
    if data.must_check_ledger.is_empty() {
        out.push_str("- (none)\n\n");
        return;
    }
    for row in &data.must_check_ledger {
        let mut tags = Vec::new();
        if is_fact_row(design, row) {
            tags.push("a fact of the outside world, which its source answers for".to_owned());
        }
        match row.outcome() {
            RowOutcome::Holds(EvidenceKind::Stated)
            | RowOutcome::Assumed
            | RowOutcome::OfCall
            | RowOutcome::NotAsked => {}
            RowOutcome::Undecided(blocker) => {
                tags.push(format!("undecided: {blocker}"));
            }
            RowOutcome::Breaks => {
                tags.push("breaks — design check failed".to_owned());
            }
            RowOutcome::Faulted => {
                tags.push("faulted — checker could not ask".to_owned());
            }
            RowOutcome::Holds(evidence) => {
                tags.push(format!("evidence: {evidence}"));
            }
        }
        if !row.assumed().is_empty() {
            let names: Vec<String> = row.assumed().iter().map(ToString::to_string).collect();
            tags.push(format!(
                "rests on facts of the outside: {}",
                names.join(", ")
            ));
        }
        let _ = write!(out, "- [{}]", tags.join("; "));
        if let Some(key) = row.node() {
            let _ = write!(out, " `{}`", design.shown(key).cited());
        }
        let _ = write!(out, " {row}");
        if let Some(key) = row.node()
            && let Some(head) = design.head(key)
        {
            let _ = write!(out, " — `{}`", collapse_inline(head));
        }
        out.push('\n');
    }
    out.push('\n');
}

fn render_tolerated_costs(design: &Design, data: &DossierData<'_>, out: &mut String) {
    out.push_str("### Tolerated cost rationales\n");
    let mut lines: BTreeSet<String> = BTreeSet::new();
    let mut seen_nodes: BTreeSet<NodeKey> = BTreeSet::new();
    for cost in &data.scoped_costs {
        for why in &cost.tolerated {
            lines.insert(format!("- `{}` ({}): {why}", cost.command, cost.grade));
            if let Some(key) = cost.key {
                seen_nodes.insert(key);
            }
        }
    }
    for &node in &data.read.scope_nodes_order {
        if seen_nodes.contains(&node) {
            continue;
        }
        if let Some(vias) = data.read.via_by_node.get(&node) {
            for via in vias {
                if via.name == "cost.tolerate" {
                    lines.insert(format!(
                        "- `{}`: {}",
                        design.shown(node).cited(),
                        collapse_inline(&via.text)
                    ));
                }
            }
        }
    }
    if lines.is_empty() {
        out.push_str("- (none)\n\n");
        return;
    }
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    out.push('\n');
}

fn render_boundary_contracts(design: &Design, data: &DossierData<'_>, out: &mut String) {
    out.push_str("### Boundary contracts\n");
    let mut wrote = false;
    for &node in &data.read.scope_nodes_order {
        let boundary_vias: Vec<&NodeVia> = data
            .read
            .via_by_node
            .get(&node)
            .into_iter()
            .flatten()
            .filter(|via| is_boundary_via(&via.name))
            .collect();
        if boundary_vias.is_empty() {
            continue;
        }
        wrote = true;
        let kind_name = design.node(node).map_or("node", |part| part.kind.name());
        let details: Vec<String> = boundary_vias
            .into_iter()
            .map(|via| format!("`{}`: `{}`", via.name, collapse_inline(&via.text)))
            .collect();
        let _ = writeln!(
            out,
            "- `{}` ({kind_name}): {}",
            design.shown(node).cited(),
            details.join("; ")
        );
    }
    if !wrote {
        out.push_str("- (none)\n");
    }
    out.push('\n');
}

fn render_overlapping_pages(design: &Design, data: &DossierData<'_>, out: &mut String) {
    out.push_str("### Overlapping documentation pages\n");
    if data.read.pages.pages.is_empty() {
        out.push_str("- (none)\n\n");
        return;
    }
    for page in &data.read.pages.pages {
        let _ = writeln!(out, "- Page `{}` (`{}`)", page.path, page.key);
        if !page.about.is_empty() {
            let _ = writeln!(out, "  - About: {}", collapse_inline(&page.about));
        }
        let node_names: Vec<String> = page
            .nodes
            .iter()
            .take(24)
            .map(|&key| format!("`{}`", design.shown(key).cited()))
            .collect();
        let extra = page.nodes.len().saturating_sub(node_names.len());
        if extra > 0 {
            let _ = writeln!(
                out,
                "  - Overlapping nodes: {} (+{extra} more)",
                node_names.join(", ")
            );
        } else {
            let _ = writeln!(out, "  - Overlapping nodes: {}", node_names.join(", "));
        }
        if let Some(vocab) = &page.vocab_excerpt {
            let excerpt = truncate_utf8(vocab.trim(), MAX_PAGE_OUTLINE_BYTES);
            let _ = writeln!(out, "  - {} (`{}`):", page.vocab_label, page.vocab_path);
            let _ = writeln!(out, "```markdown\n{excerpt}\n```");
        }
    }
    out.push('\n');
}

/// Extracts a concise heading-and-intro vocabulary excerpt from a live Markdown page, skipping
/// fenced code blocks and keeping ATX headings plus the leading intro paragraph after each heading.
fn extract_page_vocab_excerpt(text: &str) -> String {
    let mut out = String::new();
    let mut in_fence = false;
    let mut take_paragraph = true;
    let mut in_paragraph = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            in_paragraph = false;
            continue;
        }
        if in_fence {
            continue;
        }
        if trimmed.starts_with('#') {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(trimmed);
            out.push('\n');
            take_paragraph = true;
            in_paragraph = false;
            continue;
        }
        if trimmed.is_empty() {
            if in_paragraph {
                out.push('\n');
                in_paragraph = false;
                take_paragraph = false;
            }
            continue;
        }
        if take_paragraph {
            out.push_str(line);
            out.push('\n');
            in_paragraph = true;
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        truncate_utf8(text.trim(), MAX_PAGE_OUTLINE_BYTES)
    } else {
        truncate_utf8(trimmed, MAX_PAGE_OUTLINE_BYTES)
    }
}

fn render_untrusted_hints(hints: &[HarvestedHint], out: &mut String) {
    out.push_str(
        "### Quarantined inline hints from code authors (untrusted; verify against code)\n",
    );
    if hints.is_empty() {
        out.push_str("- (none)\n\n");
        return;
    }
    for hint in hints.iter().take(MAX_STRIPPED_HINTS) {
        let kind = comment_kind_label(hint.kind);
        let anchor = hint
            .anchor
            .as_deref()
            .map_or_else(|| "file header".to_owned(), |sym| format!("near `{sym}`"));
        let _ = writeln!(
            out,
            "- `{}:{}` [{kind}] ({anchor}): {}",
            hint.file,
            hint.line,
            collapse_inline(&hint.text)
        );
    }
    if hints.len() > MAX_STRIPPED_HINTS {
        let extra = hints.len() - MAX_STRIPPED_HINTS;
        let _ = writeln!(out, "- (+{extra} more stripped comments omitted)");
    }
    out.push('\n');
}

fn render_reference_only(data: &DossierData<'_>, out: &mut String) {
    out.push_str("## 3. Reference only (do not transcribe)\n\n");
    render_abstract_costs(data, out);
}

fn render_abstract_costs(data: &DossierData<'_>, out: &mut String) {
    out.push_str("### Abstract `.fair` row-count cost growth\n");
    let _ = writeln!(out, "> {ABSTRACT_COST_DISCLAIMER}");
    if data.scoped_costs.is_empty() {
        out.push_str("- (none)\n");
        return;
    }
    for cost in &data.scoped_costs {
        let factors = cost
            .factors
            .map_or_else(|| "-".to_owned(), |n| n.to_string());
        let mag = cost
            .magnitude
            .map_or_else(|| "-".to_owned(), |n| format!("10^{n}"));
        let worst = cost.worst.as_deref().unwrap_or("unweighed");
        let _ = write!(
            out,
            "- rank {} `{}` [grade={}, factors={factors}, ~{mag}]: `{worst}`",
            cost.rank, cost.command, cost.grade
        );
        if !cost.regimes.is_empty() {
            let _ = write!(out, " (regimes: {})", cost.regimes.join("; "));
        }
        out.push('\n');
    }
}

/// What each module's comments are written from: what the design says, never what its check could show of it, so no plan waits for a proof and no better proof asks for a comment again.
fn compute_file_digests(
    over: &Over<'_>,
    read: &DossierRead,
    hints: &[HarvestedHint],
    root_module: Option<&InDeliverable>,
) -> BTreeMap<InDeliverable, Digest> {
    let design = over.design();
    let (costs, _) = collect_scoped_costs(
        design,
        over.deliverable(),
        &read.scope_nodes,
        &read.via_by_node,
    );
    let facts = (read, costs.as_slice(), hints);
    let store_nodes: Vec<NodeKey> = (read.scope_nodes_order.iter().copied())
        .filter(|key| {
            (read.via_by_node.get(key))
                .is_some_and(|vias| vias.iter().any(|via| via.name == "store.file"))
        })
        .collect();

    let mut crate_buf = String::new();
    let mut digests = BTreeMap::new();
    for file in &read.modules {
        let mut buf = String::new();
        let _ = writeln!(buf, "file:{file}");
        let mut file_nodes: BTreeSet<NodeKey> = BTreeSet::new();
        for (_, symbol, is_public, tied) in read.items.iter().filter(|(of, ..)| of == file) {
            let _ = writeln!(buf, "item:{symbol}|{is_public}");
            for node in tied {
                file_nodes.insert(*node);
                file_nodes.extend(read.rules_by_node.get(node).into_iter().flatten());
            }
        }
        crate_buf.push_str(&buf);
        expand_file_nodes(design, &store_nodes, &mut file_nodes);
        hash_dossier_nodes_and_facts(design, facts, Some(file), &file_nodes, &mut buf);
        digests.insert(file.clone(), Digest::of(buf.as_bytes()));
    }
    if let Some(root) = root_module {
        let all_nodes = (read.scope_nodes.union(&read.all_tied_nodes).copied()).collect();
        hash_dossier_nodes_and_facts(design, facts, None, &all_nodes, &mut crate_buf);
        digests.insert(root.clone(), Digest::of(crate_buf.as_bytes()));
    }
    digests
}

/// Adds to `file_nodes` each fact of the outside the design declares of what they read, and each of `store_nodes` that keeps one of them.
fn expand_file_nodes(design: &Design, store_nodes: &[NodeKey], file_nodes: &mut BTreeSet<NodeKey>) {
    let mut extra: Vec<NodeKey> = (file_nodes.iter())
        .flat_map(|node| design.reads_and_ancestors(*node))
        .collect::<BTreeSet<NodeKey>>()
        .into_iter()
        .flat_map(|read| design.rules_citing(read))
        .filter(|rule| is_fact(design, *rule))
        .collect();
    for &store_key in store_nodes {
        if design
            .reads_and_ancestors(store_key)
            .any(|read| file_nodes.contains(&read))
        {
            extra.push(store_key);
        }
    }
    file_nodes.extend(extra);
}

fn hash_dossier_nodes_and_facts(
    design: &Design,
    (read, costs, hints): (&DossierRead, &[ScopedCost], &[HarvestedHint]),
    file: Option<&InDeliverable>,
    nodes: &BTreeSet<NodeKey>,
    buf: &mut String,
) {
    for &node in nodes {
        let digest = design.part(&PartKey::Section(node)).map(|part| part.digest);
        let _ = writeln!(buf, "node:{node}|{digest:?}");
        if let Some(vias) = read.via_by_node.get(&node) {
            for via in vias {
                let _ = writeln!(buf, "via:{}={}", via.name, via.text);
            }
        }
    }
    for cost in costs {
        if file.is_none() || cost.key.is_some_and(|key| nodes.contains(&key)) {
            let _ = writeln!(
                buf,
                "cost:{}|{}|{:?}|{:?}|{:?}|{}|{}",
                cost.command,
                cost.grade,
                cost.factors,
                cost.magnitude,
                cost.worst,
                cost.regimes.join("|"),
                cost.tolerated.join("|")
            );
        }
    }
    for page in &read.pages.pages {
        if file.is_none() || page.nodes.iter().any(|key| nodes.contains(key)) {
            let _ = writeln!(
                buf,
                "page:{}|{}|{:?}",
                page.key, page.about, page.vocab_digest
            );
        }
    }
    let filter_path = file.map(|f| f.under(&read.folder));
    for hint in hints {
        if filter_path.as_ref().is_none_or(|path| hint.file == *path) {
            let _ = writeln!(
                buf,
                "hint:{}:{}:{:?}:{:?}:{}",
                hint.file, hint.line, hint.kind, hint.anchor, hint.text
            );
        }
    }
}

const fn comment_kind_label(kind: CommentKind) -> &'static str {
    match kind {
        CommentKind::Line => "//",
        CommentKind::Block => "/* */",
        CommentKind::OuterDoc => "///",
        CommentKind::InnerDoc => "//!",
    }
}

fn collapse_inline(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_utf8(raw: &str, max_bytes: usize) -> String {
    if raw.len() <= max_bytes {
        return raw.to_owned();
    }
    let end = raw.floor_char_boundary(max_bytes);
    format!("{}\n... (truncated)", raw[..end].trim_end())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use fair_base::{DesignFile, DesignPath, InDeliverable, Name, NodeKey, RepoPath, Tier};
    use fair_code::{CommentKind, ReadFile};
    use fair_form::{Format as _, Printout, Whole};
    use fair_lang::{
        CodeFolder, Covering, DeliverableOf, Design, DesignFiles, Extension, FieldType, HeadedFile,
        KindDecl, KindField, KindName, LayerName,
    };
    use fair_layer::engine::{InUse, Made, StageAt, StatedUnit as _};
    use fair_layer::{
        AnyKind, BriefText, CriticFinding, Direction, Layer, LayerError, LayerFacts, Over, Steps,
        Target as _, TargetKind, TaskFacts, TaskOver, UnitKey, Units,
    };
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{Folder, GitCaller, Identity, Opening, ProjectAt};

    use super::{
        ABSTRACT_COST_DISCLAIMER, BuiltDossier, COMMENTS_ROOM, CommentsLayer, HarvestedHint,
        MAX_STRIPPED_HINTS, StripMode, StrippedCrate, build_dossier, collect_crate_src_modules,
        compute_file_digests, dossier_path, module_dossier_path_for, pick_root_module,
        read_dossier, stamp_path_for, strip_modules_comments,
    };
    use crate::bodies::FORBIDDEN_ORACLE_LEAK_TOKENS;
    use crate::krate::Crate;
    use crate::target::{CRATE, CRATE_KEPT, Code};

    /// Test convenience wrapper stripping all `src/` modules of `krate`.
    fn strip_crate_comments(
        over: &Over<'_>,
        krate: &Crate,
        mode: StripMode<'_>,
    ) -> Result<StrippedCrate, LayerError> {
        let modules = collect_crate_src_modules(over, krate)?;
        strip_modules_comments(over, krate, &modules, mode)
    }

    static TEST_PAGE_ABOUT: KindField = KindField {
        name: fair_base::fixed!(Name, "about"),
        ty: FieldType::text(),
        about: "test page about text",
    };

    static TEST_PAGE_KIND: KindDecl<HeadedFile, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "page"),
        about: "test page deliverable",
        fields: &[&TEST_PAGE_ABOUT],
        scope: Covering,
        form: HeadedFile {
            extensions: &[fair_base::fixed!(Extension, "md")],
        },
        codes: &[],
    };

    type ProbeFn<T> = Box<dyn Fn(&Over<'_>, &Crate) -> Result<T, LayerError> + Send + Sync>;

    struct ProbeLayer<T> {
        facts: LayerFacts,
        action: ProbeFn<T>,
        slot: Arc<Mutex<Option<Result<T, LayerError>>>>,
    }

    impl<T: Send + 'static> Layer for ProbeLayer<T> {
        type Shape = Crate;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            &self.facts
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<Crate, LayerError> {
            let krate = Crate::of(over, own)?;
            let outcome = (self.action)(over, &krate);
            *self.slot.lock().expect("probe slot lock") = Some(outcome);
            Ok(krate)
        }

        fn units(&self, _: &Over<'_>, _: &Crate, _: &mut Units) {}

        fn steps(&self, _: Direction) -> Steps<'_, Crate> {
            Steps::none()
        }

        fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
            Ok(task.new_brief())
        }
    }

    fn test_opening() -> Opening {
        let mut kinds: Vec<AnyKind> = Code.kinds();
        kinds.push(
            TargetKind {
                decl: &TEST_PAGE_KIND,
                layers: Vec::new(),
                rows: Vec::new(),
                indexer: None,
                kept: fair_base::fixed!(Name, "docs"),
            }
            .into_any(),
        );
        let in_use = InUse::new(kinds, Code.derived(), &[], &[]).expect("kinds load");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_COMMENTS_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        Opening::over(in_use.language().clone(), caller).expect("std loads")
    }

    fn with_crate_over<T: Send + 'static>(
        folder: &Folder,
        action: impl Fn(&Over<'_>, &Crate) -> Result<T, LayerError> + Send + Sync + 'static,
    ) -> Result<T, LayerError> {
        let slot: Arc<Mutex<Option<Result<T, LayerError>>>> = Arc::new(Mutex::new(None));
        let probe = ProbeLayer {
            facts: LayerFacts::new(fair_base::fixed!(LayerName, "probe")),
            action: Box::new(action),
            slot: Arc::clone(&slot),
        };
        let in_use = InUse::new(
            vec![
                TargetKind {
                    decl: &CRATE,
                    layers: vec![Box::new(probe)],
                    rows: Vec::new(),
                    indexer: None,
                    kept: CRATE_KEPT,
                }
                .into_any(),
                TargetKind {
                    decl: &TEST_PAGE_KIND,
                    layers: Vec::new(),
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "docs"),
                }
                .into_any(),
            ],
            Vec::new(),
            &[],
            &[],
        )
        .expect("probe kinds");
        let at = folder.at().expect("project snapshot");
        let target_key = at
            .design()
            .deliverables()
            .of(&CRATE)
            .next()
            .expect("a crate deliverable")
            .deliverable()
            .key;
        let rev = in_use.read(at);
        let layer = in_use.layers().next().expect("probe layer");
        let stage = rev
            .of_layer(layer)
            .find(|s| s.stage().deliverable == target_key)
            .expect("matching crate stage");
        let _ = stage.units()?;
        slot.lock()
            .expect("probe slot lock")
            .take()
            .expect("probe action ran")
    }

    fn run_build_dossier(
        folder: &Folder,
        hints: Vec<HarvestedHint>,
    ) -> Result<BuiltDossier, LayerError> {
        with_crate_over(folder, move |over, krate| {
            build_dossier(over, krate, &hints)
        })
    }

    fn run_strip_comments(
        folder: &Folder,
        base: Option<BTreeMap<RepoPath, String>>,
    ) -> Result<StrippedCrate, LayerError> {
        with_crate_over(folder, move |over, krate| {
            let mode = match base.as_ref() {
                Some(files) => StripMode::Incremental(files),
                None => StripMode::Fresh,
            };
            strip_crate_comments(over, krate, mode)
        })
    }

    fn write_text(path: &Path, body: &str) {
        if let Some(parent) = path.parent() {
            Disk::make_dir(parent).expect("make parent dir");
        }
        path.write_whole(&Whole(body.to_owned()))
            .expect("write file");
    }

    struct DemoFairParams<'a> {
        leading_blanks: &'a str,
        other_body: &'a str,
        store_path: &'a str,
        order_log10: i64,
        assumed_pred: &'a str,
    }

    impl Default for DemoFairParams<'_> {
        fn default() -> Self {
            DemoFairParams {
                leading_blanks: "",
                other_body: "x + 1",
                store_path: "state.json",
                order_log10: 2,
                assumed_pred: "result > 0",
            }
        }
    }

    fn demo_fair_source(p: &DemoFairParams<'_>) -> String {
        format!(
            concat!(
                "# fair\n",
                "via deliver.code {{ path = \"../crates/demo\" }}\n",
                "use std.cost\n",
                "use std.observed {{ fact, outside }}\n",
                "use std.store\n",
                "\n",
                "component clock\n",
                "  via outside\n",
                "\n",
                "pub type Pos = int where self ≥ 1\n",
                "\n",
                "pub enum Mode = fast | slow\n",
                "pub fn is_fast(m: Mode) → bool = m = Mode.fast\n",
                "{leading_blanks}\n",
                "pub fn other_val(x: int) → int = {other_body}\n",
                "\n",
                "pub record Guarded {{ n: int }} where n > 0\n",
                "  via reject {{ kind = compile_fail }}\n",
                "\n",
                "store.file state_file {{ path = \"{store_path}\", holds = Guarded }}\n",
                "\n",
                "pub record Entry {{ id: int via cost.key, weight: int }}\n",
                "pub opaque record Table {{\n",
                "  items: set[Entry] via cost.order {{ log10 = {order_log10} }},\n",
                "  pub label: text\n",
                "}} where label ≠ \"\"\n",
                "  via cost.table\n",
                "  pub op scan_pairs(self) → int = count a ∈ self.items · (∃ b ∈ self.items · a.id = b.id)\n",
                "    via cost.budget {{ all = true }}\n",
                "    via cost.tolerate {{ why = \"small fixed config table\", blowup = {{ Table.items }} }}\n",
                "  pub op choose_id(self, floor: int) → int = pick_id(floor)\n",
                "    via restrict {{ callers = {{ \"demo\" }} }}\n",
                "    via must_use\n",
                "\n",
                "fn pick_id(floor: int) → int ∈ int where self ≥ floor\n",
                "\n",
                "pub fn assumed_source(x: int) → int\n",
                "  rule r_assumed_pos must then {assumed_pred}\n",
                "    via fact {{ of = clock, source = \"clock(3)\" }}\n",
                "\n",
                "pub fn uses_assumed(x: int) → Pos = assumed_source(x)\n",
                "rule r_clock_goes_on must then ∀ x ∈ int · assumed_source(x + 1) ≥ assumed_source(x)\n",
                "  via fact {{ of = clock, source = \"clock(3)\" }}\n",
                "\n",
                "pub rule r_choose_id_ge must then ∀ t ∈ Table · ∀ floor ∈ int · t.choose_id(floor) ≥ floor\n",
                "pub rule r_vacuous must when 1 = 2 then other_val(0) = 999\n",
            ),
            leading_blanks = p.leading_blanks,
            other_body = p.other_body,
            store_path = p.store_path,
            order_log10 = p.order_log10,
            assumed_pred = p.assumed_pred,
        )
    }

    fn write_synthetic_crate_sources(root: &Path) {
        write_text(
            &root.join("crates/demo/Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/demo/src/lib.rs"),
            concat!(
                "//! Crate root header.\n",
                "pub mod assumed;\n",
                "pub mod other;\n",
                "pub mod sub;\n",
                "\n",
                "/// Mode enum doc.\n",
                "#[derive(Clone, Copy, PartialEq, Eq)]\n",
                "pub enum Mode { Fast, Slow }\n",
                "\n",
                "pub fn is_fast(m: Mode) -> bool {\n",
                "    // inline draft note on is_fast\n",
                "    m == Mode::Fast\n",
                "}\n",
                "\n",
                "pub struct Table {\n",
                "    pub label: String,\n",
                "    pub(crate) items: Vec<i64>,\n",
                "}\n",
                "\n",
                "#[cfg(test)]\n",
                "mod tests {\n",
                "    // keep this test comment untouched\n",
                "    #[test]\n",
                "    fn fast_is_fast() { assert!(super::is_fast(super::Mode::Fast)); }\n",
                "}\n",
            ),
        );
        write_text(
            &root.join("crates/demo/src/assumed.rs"),
            "pub fn assumed_source(x: i64) -> i64 { x.max(1) }\nfn private_assumed_helper(x: i64) -> i64 { assumed_source(x) }\n",
        );
        write_text(
            &root.join("crates/demo/src/sub.rs"),
            concat!(
                "use std::fmt;\n",
                "use crate::Table;\n",
                "\n",
                "pub struct Guarded { n: i64 }\n",
                "\n",
                "impl fmt::Debug for Guarded {\n",
                "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {\n",
                "        write!(f, \"Guarded({})\", self.n)\n",
                "    }\n",
                "}\n",
                "\n",
                "impl Table {\n",
                "    pub fn scan_pairs(&self) -> usize { self.items.len() }\n",
                "    #[must_use]\n",
                "    pub fn choose_id(&self, floor: i64) -> i64 { floor }\n",
                "}\n",
                "\n",
                "pub fn uses_assumed(x: i64) -> i64 { crate::assumed::assumed_source(x) }\n",
                "\n",
                "fn private_opaque_helper(t: &Table) -> usize { t.items.len() }\n",
                "fn private_guarded_helper(g: &Guarded) -> i64 { g.n }\n",
                "fn internal_cache_helper(x: i64) -> i64 { x + 1 }\n",
            ),
        );
        write_text(
            &root.join("crates/demo/src/other.rs"),
            "pub fn other_val(x: i64) -> i64 { x + 1 }\n",
        );
    }

    fn write_synthetic_ties_and_outline(root: &Path, opening: &Opening) -> NodeKey {
        let folder = Folder::read(&root.join("design"), opening).expect("read design");
        let at = folder.at().expect("at");
        let design = at.design();
        let crate_key = design
            .deliverables()
            .of(&CRATE)
            .next()
            .expect("crate deliverable")
            .deliverable()
            .key;
        let page_key = design
            .deliverables()
            .iter()
            .find(|d| d.kind == fair_base::fixed!(KindName, "page"))
            .expect("page deliverable")
            .key;
        write_text(
            &root.join(format!(".fair/docs/{page_key}/document/outline.md")),
            "## Guide vocabulary\n\nUse the term `entry table` for `Table`.\n",
        );
        let key_of = |name: &str| -> NodeKey {
            design
                .resolve(&name.parse().expect("node name"))
                .unwrap_or_else(|e| panic!("resolve {name}: {e}"))
        };
        let ties_entries = [
            (key_of("demo.Mode"), "src/lib.rs", "Mode"),
            (key_of("demo.is_fast"), "src/lib.rs", "is_fast"),
            (key_of("demo.Table"), "src/lib.rs", "Table"),
            (key_of("demo.other_val"), "src/other.rs", "other_val"),
            (
                key_of("demo.assumed_source"),
                "src/assumed.rs",
                "assumed_source",
            ),
            (
                key_of("demo.assumed_source"),
                "src/assumed.rs",
                "private_assumed_helper",
            ),
            (key_of("demo.Guarded"), "src/sub.rs", "Guarded"),
            (
                key_of("demo.Guarded"),
                "src/sub.rs",
                "private_guarded_helper",
            ),
            (key_of("demo.Table"), "src/sub.rs", "private_opaque_helper"),
            (
                key_of("demo.Table.scan_pairs"),
                "src/sub.rs",
                "Table::scan_pairs",
            ),
            (
                key_of("demo.Table.choose_id"),
                "src/sub.rs",
                "Table::choose_id",
            ),
            (key_of("demo.uses_assumed"), "src/sub.rs", "uses_assumed"),
        ];
        let mut ties = String::from("# fair-ties 1\n");
        for (key, file, item) in ties_entries {
            let _ = writeln!(ties, "{key}\t{crate_key}:{file}\t{item}\tcarries\tworker");
        }
        write_text(&root.join("design/meta/ties.tsv"), &ties);
        page_key
    }

    fn setup_synthetic_project(
        opening: &Opening,
        params: &DemoFairParams<'_>,
    ) -> (Scratch, NodeKey) {
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        let project_fair = concat!(
            "# fair 1.0\n",
            "deliver.page guide {\n",
            "  path = \"../docs/guide.md\",\n",
            "  about = \"Guide to demo API vocabulary and invariants.\",\n",
            "  covers = { demo }\n",
            "}\n",
        );
        let demo_fair = demo_fair_source(params);
        let design_files = [
            ("project.fair", project_fair),
            ("demo/demo.fair", demo_fair.as_str()),
        ];
        for (name, body) in &design_files {
            write_text(&root.join("design").join(name), body);
        }
        let sources: DesignFiles = design_files
            .iter()
            .map(|(name, text)| {
                let path: DesignPath = name.parse().expect("design path");
                let text = fair_lang::DesignText::read_bytes(text.as_bytes()).expect("design text");
                (DesignFile::fair(path), text)
            })
            .collect();
        let minted = Design::load(opening.std(), sources)
            .minted(None)
            .expect("mint ids");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids table");
        write_text(&root.join("design/meta/ids.tsv"), &Whole::printed(&ids).0);
        write_synthetic_crate_sources(root);
        let page_key = write_synthetic_ties_and_outline(root, opening);
        (dir, page_key)
    }

    fn section_slice<'a>(doc: &'a str, start: &str, end: Option<&str>) -> &'a str {
        let from = doc
            .find(start)
            .unwrap_or_else(|| panic!("missing heading {start} in:\n{doc}"));
        let rest = &doc[from..];
        match end {
            Some(stop) => {
                let to = rest
                    .find(stop)
                    .unwrap_or_else(|| panic!("missing stop heading {stop} after {start}"));
                &rest[..to]
            }
            None => rest,
        }
    }

    fn assert_synthetic_tiers_and_visibility(doc: &str) {
        let tier1 = section_slice(
            doc,
            "### Caller-contract hotspots (`///`)",
            Some("### Implementation-invariant hotspots (`//`)"),
        );
        let tier2 = section_slice(
            doc,
            "### Implementation-invariant hotspots (`//`)",
            Some("### All other items"),
        );
        let tier0 = section_slice(doc, "### All other items", Some("## 2. Must check"));
        assert!(
            tier1.contains("`Guarded`") && tier1.contains("where") && tier1.contains("via reject"),
            "{tier1}"
        );
        assert!(
            tier1.contains("`Table`")
                && tier1.contains("pub opaque")
                && tier1.contains("where")
                && tier1.contains("deliver.page("),
            "{tier1}"
        );
        assert!(
            tier1.contains("`Table::scan_pairs`") && tier1.contains("cost.tolerate"),
            "{tier1}"
        );
        assert!(
            tier1.contains("`Table::choose_id`")
                && tier1.contains("via restrict")
                && tier1.contains("via must_use")
                && tier1.contains("rule(r_choose_id_ge)"),
            "{tier1}"
        );
        assert!(
            tier1.contains("`assumed_source`") && tier1.contains("`uses_assumed`"),
            "{tier1}"
        );

        // Private helpers never enter Tier 1 (`///`), even when tied to `pub opaque` or `via reject`.
        assert!(
            !tier1.contains("`private_opaque_helper`")
                && !tier1.contains("`private_guarded_helper`")
                && !tier1.contains("`private_assumed_helper`"),
            "non-pub helpers must never appear in Tier 1:\n{tier1}"
        );
        // Plain public items stay out of Tier 1 despite folder-level `deliver.page`.
        assert!(
            !tier1.contains("`Mode`") && !tier1.contains("`is_fast`"),
            "plain pub items must stay out of Tier 1 despite folder-level deliver.page:\n{tier1}"
        );
        // Private helpers with internal traps route to Tier 2 (`//`), while untied Rust-only
        // helpers and trait impls stay out of hotspots.
        assert!(
            tier2.contains("`private_opaque_helper`") && tier2.contains("via cost.table"),
            "{tier2}"
        );
        assert!(
            tier2.contains("`private_assumed_helper`") && tier2.contains("fact of the outside"),
            "{tier2}"
        );
        assert!(
            tier2.contains("`Table`")
                && tier2.contains("`Table::scan_pairs`")
                && tier2.contains("`Table::choose_id`"),
            "{tier2}"
        );
        assert!(
            !tier2.contains("`internal_cache_helper`")
                && !tier2.contains("`<Guarded as fmt::Debug>::fmt`"),
            "untied helpers and trait impls must not bloat Tier 2:\n{tier2}"
        );
        assert!(
            !tier0.contains("2-word") && !tier0.contains("`Mode`"),
            "All other items must summarize cleanly without 2-word labels or item dumps:\n{tier0}"
        );
    }

    fn assert_synthetic_must_check_and_reference(doc: &str) {
        let must_check = section_slice(
            doc,
            "## 2. Must check",
            Some("## 3. Reference only (do not transcribe)"),
        );
        let reference = section_slice(doc, "## 3. Reference only (do not transcribe)", None);
        let assumptions_sec = section_slice(
            must_check,
            "### Facts of the outside and undecided obligations",
            Some("### Tolerated cost rationales"),
        );
        assert!(
            assumptions_sec.contains("a fact of the outside world, which its source answers for")
                && assumptions_sec.contains("rests on facts of the outside")
                && assumptions_sec.contains("r_assumed_pos")
                && assumptions_sec.contains("r_clock_goes_on")
                && assumptions_sec.contains("result > 0"),
            "assumptions section must include cited node name and rule text:\n{assumptions_sec}"
        );
        assert!(
            must_check.contains("small fixed config table")
                && must_check.contains("`store.file`")
                && must_check.contains("`reject`")
                && !must_check.contains("`pub opaque` (pub fields:")
                && must_check.contains("Guide to demo API vocabulary and invariants.")
                && must_check.contains("Use the term `entry table` for `Table`."),
            "Must check missing required contracts or page vocabulary:\n{must_check}"
        );
        assert!(
            must_check.contains("inline draft note on is_fast")
                && must_check.contains("(+5 more stripped comments omitted)")
                && !must_check.contains("Worker summaries")
                && !must_check.contains("Resolved critic findings")
                && !must_check.contains("Verification outcomes"),
            "quarantined inline hints cap or build-history omission failed:\n{must_check}"
        );
        assert!(
            reference.contains(ABSTRACT_COST_DISCLAIMER)
                && reference.contains("demo.Table.scan_pairs")
                && !reference.contains("```fair")
                && !reference.contains("### Proved laws")
                && !reference.contains("### Synthesized boundary vectors"),
            "Reference only must keep abstract costs and omit raw .fair / proved laws / vectors:\n{reference}"
        );
    }

    #[test]
    fn dossier_classifies_tiers_visibility_and_folder_page_without_collapsing_tier_0() {
        let opening = test_opening();
        let (dir, _) = setup_synthetic_project(&opening, &DemoFairParams::default());
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");

        let mut hints = vec![HarvestedHint {
            file: "crates/demo/src/lib.rs".parse().expect("path"),
            line: 10,
            anchor: Some("is_fast".to_owned()),
            kind: CommentKind::Line,
            text: "inline draft note on is_fast".to_owned(),
        }];
        for i in 1..(MAX_STRIPPED_HINTS + 5) {
            hints.push(HarvestedHint {
                file: "crates/demo/src/lib.rs".parse().expect("path"),
                line: u32::try_from(10 + i).expect("line"),
                anchor: Some("is_fast".to_owned()),
                kind: CommentKind::Line,
                text: format!("inline hint {i}"),
            });
        }

        let first = run_build_dossier(&folder, hints.clone()).expect("first dossier");
        let second = run_build_dossier(&folder, hints).expect("second dossier");
        assert_eq!(first, second, "dossier and digests must be deterministic");
        assert_synthetic_tiers_and_visibility(&first.markdown);
        assert_synthetic_must_check_and_reference(&first.markdown);
    }

    #[test]
    fn file_digests_are_stable_across_blank_lines_and_invalidate_on_assumptions_costs_and_stores() {
        let opening = test_opening();
        let base = DemoFairParams::default();
        let (dir, _) = setup_synthetic_project(&opening, &base);
        let design_dir = dir.path().join("design");
        let fair_file = design_dir.join("demo/demo.fair");
        let sub_file: InDeliverable = "src/sub.rs".parse().expect("sub");
        let other_file: InDeliverable = "src/other.rs".parse().expect("other");
        let lib_file: InDeliverable = "src/lib.rs".parse().expect("lib");

        let digest_for = |params: &DemoFairParams<'_>| -> BuiltDossier {
            write_text(&fair_file, &demo_fair_source(params));
            let folder = Folder::read(&design_dir, &opening).expect("read");
            run_build_dossier(&folder, Vec::new()).expect("build dossier")
        };

        let initial = digest_for(&base);

        // (a) Adding blank lines above an unrelated earlier node keeps `src/sub.rs` digest stable.
        let shifted = digest_for(&DemoFairParams {
            leading_blanks: "\n\n\n\n\n",
            ..base
        });
        assert_eq!(
            initial.file_digests.get(&sub_file),
            shifted.file_digests.get(&sub_file),
            "blank lines above unrelated node must not shift downstream file_digest"
        );

        // (b) Editing `other_val` changes `src/other.rs` and `src/lib.rs`, not `src/sub.rs`.
        let edited_other = digest_for(&DemoFairParams {
            other_body: "x + 2",
            ..base
        });
        assert_ne!(
            initial.file_digests.get(&other_file),
            edited_other.file_digests.get(&other_file)
        );
        assert_ne!(
            initial.file_digests.get(&lib_file),
            edited_other.file_digests.get(&lib_file)
        );
        assert_eq!(
            initial.file_digests.get(&sub_file),
            edited_other.file_digests.get(&sub_file)
        );

        // (c) Editing a depended-on fact of the outside in another module invalidates `src/sub.rs`.
        let edited_assumption = digest_for(&DemoFairParams {
            assumed_pred: "result > 5",
            ..base
        });
        assert_ne!(
            initial.file_digests.get(&sub_file),
            edited_assumption.file_digests.get(&sub_file),
            "editing depended-on assumed rule must invalidate caller module digest"
        );

        // (d) Editing `cost.order` on `Table.items` (changing `scan_pairs`'s magnitude) invalidates `src/sub.rs`.
        let edited_cost = digest_for(&DemoFairParams {
            order_log10: 6,
            ..base
        });
        assert_ne!(
            initial.file_digests.get(&sub_file),
            edited_cost.file_digests.get(&sub_file),
            "editing cost.order magnitude must invalidate budgeted op module digest"
        );

        // (e) Editing `store.file` holding `Guarded` invalidates `Guarded`'s module digest.
        let edited_store = digest_for(&DemoFairParams {
            store_path: "state_v2.json",
            ..base
        });
        assert_ne!(
            initial.file_digests.get(&sub_file),
            edited_store.file_digests.get(&sub_file),
            "editing store.file holding Guarded must invalidate Guarded's module digest"
        );
    }

    /// Reading what each module's comments are written from asks the prover nothing, since a plan reads it before any other work; the dossier's text says what is not proved, so it asks.
    #[test]
    fn a_module_goes_stale_with_no_goal_decided() {
        static DECIDED: AtomicUsize = AtomicUsize::new(0);
        let opening = test_opening().deciding_by(|count, one| {
            DECIDED.fetch_add(count, Ordering::Relaxed);
            (0..count).for_each(one);
        });
        let (dir, _) = setup_synthetic_project(&opening, &DemoFairParams::default());
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let decided = |of: usize| DECIDED.load(Ordering::Relaxed) - of;

        let before = decided(0);
        let digests = with_crate_over(&folder, |over, krate| {
            let modules = collect_crate_src_modules(over, krate)?;
            let read = read_dossier(over, krate.folder(), &modules)?;
            let root = pick_root_module(&modules);
            Ok(compute_file_digests(over, &read, &[], root.as_ref()))
        })
        .expect("digests");
        assert!(!digests.is_empty());
        assert_eq!(decided(before), 0);

        run_build_dossier(&folder, Vec::new()).expect("build dossier");
        assert_ne!(decided(before), 0);
    }

    fn assert_rewritten_preserves_code(
        at: &ProjectAt<'_>,
        rewritten: &BTreeMap<RepoPath, String>,
        label: &str,
    ) {
        for (path, text) in rewritten {
            let overlay: BTreeMap<RepoPath, String> = [(path.clone(), text.clone())].into();
            let orig: &ReadFile = at.reading().read(path).expect("orig").expect("present");
            let after: ReadFile = at
                .reading()
                .read_in(path, &overlay)
                .expect("after")
                .expect("present");
            assert!(
                orig.same_code(&after),
                "{label} strip mutated Production or Test slice of {path}"
            );
        }
    }

    fn setup_strip_fixture(opening: &Opening, root: &Path) -> &'static str {
        let project_fair = "# fair 1.0\n";
        let app_fair = "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn add(a: int, b: int) → int = a + b\n";
        let design_files = [("project.fair", project_fair), ("app/app.fair", app_fair)];
        for (name, body) in &design_files {
            write_text(&root.join("design").join(name), body);
        }
        let sources: DesignFiles = design_files
            .iter()
            .map(|(name, text)| {
                let path: DesignPath = name.parse().expect("design path");
                let text = fair_lang::DesignText::read_bytes(text.as_bytes()).expect("design text");
                (DesignFile::fair(path), text)
            })
            .collect();
        let minted = Design::load(opening.std(), sources)
            .minted(None)
            .expect("mint ids");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids table");
        write_text(&root.join("design/meta/ids.tsv"), &Whole::printed(&ids).0);
        write_text(
            &root.join("crates/app/Cargo.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        let lib_base = concat!(
            "// File header note.\n",
            "//! Standing crate doc.\n",
            "\n",
            "/// Standing doc on add.\n",
            "pub fn add(a: i64, b: i64) -> i64 {\n",
            "    a + b\n",
            "}\n",
            "pub fn sub(a: i64, b: i64) -> i64 { a - b }\n",
            "\n",
            "#[cfg(test)]\n",
            "mod tests {\n",
            "    // Standing test comment.\n",
            "    #[test]\n",
            "    fn ok() { assert_eq!(super::add(1, 2), 3); }\n",
            "}\n",
        );
        let lib_now = concat!(
            "// File header note.\n",
            "//! Standing crate doc.\n",
            "pub mod added;\n",
            "pub mod broken;\n",
            "pub mod stubbed;\n",
            "\n",
            "/// Standing doc on add.\n",
            "pub fn add(a: i64, b: i64) -> i64 {\n",
            "    // Newly added bodies draft trap note.\n",
            "    a + b\n",
            "}\n",
            "// Leading note above sub.\n",
            "pub fn sub(a: i64, b: i64) -> i64 { a - b }\n",
            "\n",
            "#[cfg(test)]\n",
            "mod tests {\n",
            "    // Standing test comment.\n",
            "    #[test]\n",
            "    fn ok() { assert_eq!(super::add(1, 2), 3); }\n",
            "}\n",
        );
        write_text(&root.join("crates/app/src/lib.rs"), lib_now);
        write_text(
            &root.join("crates/app/src/added.rs"),
            "/// Brand new file doc.\npub fn extra() -> i64 {\n    // New helper note.\n    7\n}\n",
        );
        write_text(
            &root.join("crates/app/src/stubbed.rs"),
            "// fair-skeleton-stub\n/// Stub doc.\npub fn pending() -> i64 { todo!() }\n",
        );
        write_text(
            &root.join("crates/app/src/broken.rs"),
            "// Comment inside syntax-broken file.\npub fn broken( {\n",
        );
        lib_base
    }

    #[test]
    fn strip_crate_comments_handles_fresh_incremental_anchors_stubs_and_parse_errors() {
        let opening = test_opening();
        let dir = Scratch::new().expect("scratch");
        let lib_base = setup_strip_fixture(&opening, dir.path());
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let lib_path: RepoPath = "crates/app/src/lib.rs".parse().expect("lib path");
        let added_path: RepoPath = "crates/app/src/added.rs".parse().expect("added path");
        let stub_path: RepoPath = "crates/app/src/stubbed.rs".parse().expect("stub path");
        let broken_path: RepoPath = "crates/app/src/broken.rs".parse().expect("broken path");

        let fresh = run_strip_comments(&folder, None).expect("fresh strip");
        assert!(fresh.rewritten.contains_key(&lib_path));
        assert!(fresh.rewritten.contains_key(&added_path));
        assert!(!fresh.rewritten.contains_key(&stub_path));
        assert!(
            !fresh.rewritten.contains_key(&broken_path)
                && !fresh.hints.iter().any(|h| h.file == broken_path),
            "file with parse errors must be skipped untouched"
        );
        assert!(
            fresh
                .hints
                .iter()
                .any(|h| h.file == lib_path && h.anchor.is_none() && h.text == "File header note."),
            "file-header `//` comment must anchor to None: {:?}",
            fresh.hints
        );
        assert!(
            fresh.hints.iter().any(|h| h.file == lib_path
                && h.anchor.as_deref() == Some("sub")
                && h.text == "Leading note above sub."),
            "`//` above `fn sub` must anchor to `sub` (not `add`): {:?}",
            fresh.hints
        );
        assert!(
            !fresh
                .hints
                .iter()
                .any(|h| matches!(h.kind, CommentKind::OuterDoc | CommentKind::InnerDoc)),
            "Fresh strip must not recycle old `///`/`//!` doc comments into hints: {:?}",
            fresh.hints
        );
        assert!(fresh.rewritten[&lib_path].contains("Standing test comment."));
        assert_rewritten_preserves_code(&at, &fresh.rewritten, "Fresh");

        let base_files: BTreeMap<RepoPath, String> =
            [(lib_path.clone(), lib_base.to_owned())].into();
        let incr = run_strip_comments(&folder, Some(base_files)).expect("incremental strip");
        let incr_lib = &incr.rewritten[&lib_path];
        assert!(
            incr_lib.contains("Standing crate doc.") && incr_lib.contains("Standing doc on add.")
        );
        assert!(!incr_lib.contains("Newly added bodies draft trap note."));
        assert!(!incr.rewritten[&added_path].contains("Brand new file doc."));
        assert!(!incr.rewritten.contains_key(&stub_path));
        assert!(!incr.rewritten.contains_key(&broken_path));
        assert_rewritten_preserves_code(&at, &incr.rewritten, "Incremental");

        // Unparseable base file in Incremental mode also skips stripping `lib.rs` cleanly.
        let broken_base: BTreeMap<RepoPath, String> =
            [(lib_path.clone(), "pub fn broken( {\n".to_owned())].into();
        let skipped = run_strip_comments(&folder, Some(broken_base)).expect("broken base strip");
        assert!(
            !skipped.rewritten.contains_key(&lib_path),
            "unparseable base must skip incremental strip of lib.rs"
        );

        // A base identical to the code leaves every standing comment in place.
        let same_base: BTreeMap<RepoPath, String> = fresh
            .rewritten
            .keys()
            .map(|path| {
                let file = at.reading().read(path).expect("read").expect("present");
                (path.clone(), file.text().expect("source text").to_owned())
            })
            .collect();
        let unchanged = run_strip_comments(&folder, Some(same_base)).expect("identical base strip");
        assert_eq!(unchanged.rewritten, BTreeMap::new());
        assert_eq!(unchanged.hints, Vec::<HarvestedHint>::new());
    }

    #[test]
    fn build_dossier_propagates_malformed_page_outline_error() {
        let opening = test_opening();
        let (dir, page_key) = setup_synthetic_project(&opening, &DemoFairParams::default());
        let outline_disk = dir
            .path()
            .join(format!(".fair/docs/{page_key}/document/outline.md"));
        let bad_bytes = Printout::read_bytes(&[0xff, 0xfe, 0x00]).expect("raw bytes");
        outline_disk
            .write_whole(&bad_bytes)
            .expect("write non-utf8 outline");
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let err = run_build_dossier(&folder, Vec::new())
            .expect_err("non-UTF-8 outline.md must return LayerError");
        assert!(
            err.file()
                .is_some_and(|p| p.as_str().ends_with("/document/outline.md")),
            "expected malformed outline path in error, got: {err}"
        );
    }

    #[test]
    fn build_dossier_transform_writes_dossier_md_in_comments_kept_dir() {
        let in_use = InUse::new(Code.kinds(), Vec::new(), &[], &[]).expect("kinds load");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_COMMENTS_XFORM_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");

        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        let fair = "# fair\nvia deliver.code { path = \"../crates/tiny\" }\npub record Item { id: int } where id > 0\n";
        write_text(&root.join("design/tiny/tiny.fair"), fair);
        let path: DesignPath = "tiny/tiny.fair".parse().expect("design path");
        let text = fair_lang::DesignText::read_bytes(fair.as_bytes()).expect("design text");
        let minted = Design::load(
            opening.std(),
            [(DesignFile::fair(path), text)].into_iter().collect(),
        )
        .minted(None)
        .expect("mint");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids");
        write_text(&root.join("design/meta/ids.tsv"), &Whole::printed(&ids).0);
        write_text(
            &root.join("crates/tiny/Cargo.toml"),
            "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/tiny/src/lib.rs"),
            "/// Old doc.\npub struct Item { pub id: i64 }\n",
        );

        let folder = Folder::read(&root.join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let crate_key = at
            .design()
            .deliverables()
            .of(&CRATE)
            .next()
            .expect("crate")
            .deliverable()
            .key;
        let revision = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|one| one.name().name().as_str() == "comments")
            .expect("comments layer");
        let stage_box = revision.of_layer(layer).next().expect("stage");
        let stage: &dyn StageAt = stage_box.as_ref();
        let owned = ["src/lib.rs".parse::<UnitKey>().expect("unit")];
        let facts = TaskFacts::made((&owned[..], Direction::Carry));
        let mut rows = revision.at().editing();
        let (transforms, _) = stage.steps(Direction::Carry);
        let wrote = transforms[0]
            .run(&facts, &mut rows)
            .expect("build-dossier transform runs");

        let expected_path: RepoPath = format!(".fair/layers/{crate_key}/comments/dossier.md")
            .parse()
            .expect("dossier path");
        let written = wrote
            .files()
            .get(&expected_path)
            .cloned()
            .flatten()
            .expect("dossier.md written");
        let Whole(markdown) = Whole::printed(&written);
        assert!(markdown.contains("## 1. Attention map"));
        assert!(markdown.contains("## 2. Must check"));
        assert!(markdown.contains("## 3. Reference only (do not transcribe)"));
        assert!(markdown.contains(ABSTRACT_COST_DISCLAIMER));

        with_crate_over(&folder, move |over, _| {
            assert_eq!(dossier_path(over), expected_path);
            Ok(())
        })
        .expect("dossier_path matches");
    }

    #[test]
    fn breaking_ledger_row_is_kept_in_must_check_not_dropped() {
        let opening = test_opening();
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        write_text(
            &root.join("design/broken/broken.fair"),
            concat!(
                "# fair\n",
                "via deliver.code { path = \"../crates/broken\" }\n",
                "pub fn bad(x: int) → int = x - 1\n",
                "  rule r_bad must then result > x\n",
            ),
        );
        write_text(
            &root.join("crates/broken/Cargo.toml"),
            "[package]\nname = \"broken\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/broken/src/lib.rs"),
            "pub fn bad(x: i64) -> i64 { x - 1 }\n",
        );
        let initial = Folder::read(&root.join("design"), &opening).expect("read initial");
        let formatted = initial
            .at()
            .expect("at")
            .design()
            .fmt(None)
            .expect("format");
        fair_project::DesignWrites::from(formatted)
            .write(&root.join("design"))
            .expect("write keyed design");
        let folder = Folder::read(&root.join("design"), &opening).expect("read keyed");
        let dossier = run_build_dossier(&folder, Vec::new()).expect("dossier builds");
        let must_check = section_slice(
            &dossier.markdown,
            "## 2. Must check",
            Some("## 3. Reference only (do not transcribe)"),
        );
        assert!(
            must_check.contains("[breaks — design check failed]")
                && must_check.contains("broken.bad.r_bad"),
            "breaking ledger row must appear in Must check, not be silently dropped:\n{must_check}"
        );
    }

    /// Creates a minimal multi-module Rust crate (`src/lib.rs`, `src/alpha.rs`, `src/beta.rs`)
    /// plus an optional `ties_only` crate and overlapping `deliver.page` for `CommentsLayer` tests.
    fn setup_comments_layer_project(
        opening: &Opening,
        with_ties_only: bool,
        with_page: bool,
    ) -> (Scratch, NodeKey) {
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        let project_fair = if with_page {
            "# fair 1.0\ndeliver.page guide {\n  path = \"../docs/guide.md\",\n  about = \"Guide.\",\n  covers = { pkg }\n}\n"
        } else {
            "# fair 1.0\n"
        };
        let pkg_fair = "\
# fair
via deliver.code { path = \"../crates/pkg\" }
pub fn alpha_val(x: int) → int = x + 1
pub fn beta_val(x: int) → int = x + 2
";
        let mut design_files: Vec<(&str, &str)> =
            vec![("project.fair", project_fair), ("pkg/pkg.fair", pkg_fair)];
        if with_ties_only {
            design_files.push((
                "ext/ext.fair",
                "# fair\nvia deliver.code { path = \"../crates/ext\", ties_only = true }\npub fn ext_val(x: int) → int = x\n",
            ));
        }
        for (name, body) in &design_files {
            write_text(&root.join("design").join(name), body);
        }
        let sources: DesignFiles = design_files
            .iter()
            .map(|(name, text)| {
                let path: DesignPath = name.parse().expect("design path");
                let text = fair_lang::DesignText::read_bytes(text.as_bytes()).expect("design text");
                (DesignFile::fair(path), text)
            })
            .collect();
        let minted = Design::load(opening.std(), sources)
            .minted(None)
            .expect("mint ids");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids");
        write_text(&root.join("design/meta/ids.tsv"), &Whole::printed(&ids).0);
        write_text(
            &root.join("crates/pkg/Cargo.toml"),
            "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/pkg/src/lib.rs"),
            "//! Pkg overview.\npub mod alpha;\npub mod beta;\n",
        );
        write_text(
            &root.join("crates/pkg/src/alpha.rs"),
            "/// Adds one.\npub fn alpha_val(x: i64) -> i64 {\n    x + 1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn checks_alpha() {\n        assert_eq!(super::alpha_val(1), 2);\n    }\n}\n",
        );
        write_text(
            &root.join("crates/pkg/src/beta.rs"),
            "/// Adds two.\npub fn beta_val(x: i64) -> i64 {\n    x + 2\n}\n",
        );
        if with_ties_only {
            write_text(
                &root.join("crates/ext/Cargo.toml"),
                "[package]\nname = \"ext\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            );
            write_text(
                &root.join("crates/ext/src/lib.rs"),
                "pub fn ext_val(x: i64) -> i64 { x }\n",
            );
        }
        let folder = Folder::read(&root.join("design"), opening).expect("read");
        let at = folder.at().expect("at");
        let pkg_key = at
            .design()
            .deliverables()
            .of(&CRATE)
            .find(|d| d.deliverable().folder.to_string() == "pkg")
            .expect("pkg crate")
            .deliverable()
            .key;
        (dir, pkg_key)
    }

    fn test_in_use() -> InUse {
        let mut kinds: Vec<AnyKind> = Code.kinds();
        kinds.push(
            TargetKind {
                decl: &TEST_PAGE_KIND,
                layers: Vec::new(),
                rows: Vec::new(),
                indexer: None,
                kept: fair_base::fixed!(Name, "docs"),
            }
            .into_any(),
        );
        InUse::new(kinds, Vec::new(), &[], &[]).expect("in_use")
    }

    struct UnitSnapshot {
        outputs: Vec<fair_base::RepoEntry>,
        grants: Vec<fair_base::RepoEntry>,
        also: Vec<fair_layer::StaleLine>,
    }

    #[test]
    fn comments_layer_units_track_production_digests_and_keep_src_in_grants_only() {
        use fair_layer::engine::StatedUnit as _;

        let opening = test_opening();
        let in_use = test_in_use();
        let (dir, pkg_key) = setup_comments_layer_project(&opening, true, false);
        let root = dir.path();

        let read_units = || -> BTreeMap<UnitKey, UnitSnapshot> {
            let folder = Folder::read(&root.join("design"), &opening).expect("read");
            let at = folder.at().expect("at");
            let rev = in_use.read(at);
            let layer = in_use
                .layers()
                .find(|l| l.name().name().as_str() == "comments")
                .expect("comments layer");
            // `ties_only` crate must emit zero units.
            for stage in rev.of_layer(layer) {
                let (_, units) = stage.units().expect("units");
                if stage.stage().deliverable != pkg_key {
                    assert!(units.is_empty(), "ties_only crate must emit no units");
                }
            }
            let stage = rev
                .of_layer(layer)
                .find(|s| s.stage().deliverable == pkg_key)
                .expect("pkg comments stage");
            let (_, units) = stage.units().expect("pkg units");
            units
                .iter()
                .map(|(k, u)| {
                    (
                        k.clone(),
                        UnitSnapshot {
                            outputs: u.outputs().to_vec(),
                            grants: u.extra_grants().to_vec(),
                            also: u.also().to_vec(),
                        },
                    )
                })
                .collect()
        };

        let before = read_units();
        let lib_k: UnitKey = "src/lib.rs".parse().unwrap();
        let alpha_k: UnitKey = "src/alpha.rs".parse().unwrap();
        let beta_k: UnitKey = "src/beta.rs".parse().unwrap();
        assert_eq!(before.len(), 3);
        // `src/*.rs` must live in `extra_grants` only, never in `outputs`.
        for (key, snap) in &before {
            assert!(
                snap.outputs.iter().all(|e| e
                    .as_file()
                    .is_some_and(|p| p.as_str().starts_with(".fair/"))),
                "{key} outputs must stay under .fair/: {:?}",
                snap.outputs
            );
            assert!(
                snap.grants.iter().any(|e| e
                    .as_file()
                    .is_some_and(|p| p.as_str().starts_with("crates/pkg/src/"))),
                "{key} must grant its src/*.rs path: {:?}",
                snap.grants
            );
        }

        // Comment-only and #[cfg(test)] edits leave all stale_on digests unchanged.
        write_text(
            &root.join("crates/pkg/src/alpha.rs"),
            "/// Updated caller doc.\n// Internal note.\npub fn alpha_val(x: i64) -> i64 {\n    x + 1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn checks_alpha_extra() {\n        assert_eq!(super::alpha_val(2), 3);\n    }\n}\n",
        );
        let after_comment_and_test = read_units();
        assert_eq!(before[&lib_k].also, after_comment_and_test[&lib_k].also);
        assert_eq!(before[&alpha_k].also, after_comment_and_test[&alpha_k].also);
        assert_eq!(before[&beta_k].also, after_comment_and_test[&beta_k].also);

        // Mutating Production AST in alpha.rs changes ONLY alpha.rs and lib.rs (not beta.rs).
        write_text(
            &root.join("crates/pkg/src/alpha.rs"),
            "/// Updated caller doc.\npub fn alpha_val(x: i64) -> i64 {\n    x + 10\n}\n",
        );
        let after_prod = read_units();
        assert_ne!(before[&alpha_k].also, after_prod[&alpha_k].also);
        assert_ne!(before[&lib_k].also, after_prod[&lib_k].also);
        assert_eq!(before[&beta_k].also, after_prod[&beta_k].also);
    }

    fn run_comments_accept_case(
        root: &Path,
        opening: &Opening,
        in_use: &InUse,
        pkg_key: NodeKey,
        changed_path: &RepoPath,
        new_text: &str,
    ) -> Vec<String> {
        use fair_base::SentWords;
        use fair_layer::ChangedFiles;
        use fair_project::Submitted;

        let dossier_repo: RepoPath = format!(".fair/layers/{pkg_key}/comments/dossier.md")
            .parse()
            .unwrap();
        write_text(&root.join(dossier_repo.as_str()), "# Dossier\n");
        let mut files = BTreeMap::new();
        for p in [
            "crates/pkg/src/lib.rs",
            "crates/pkg/src/alpha.rs",
            "crates/pkg/src/beta.rs",
            "crates/pkg/Cargo.toml",
            "design/pkg/pkg.fair",
        ] {
            let repo_p: RepoPath = p.parse().unwrap();
            let Whole(body) = Disk::read::<Whole>(&root.join(p))
                .unwrap()
                .present()
                .unwrap()
                .unwrap();
            files.insert(repo_p, body);
        }
        files.insert(dossier_repo, "# Dossier\n".to_owned());
        files.insert(changed_path.clone(), new_text.to_owned());

        let folder = Folder::read(&root.join("design"), opening).expect("read");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "comments")
            .expect("comments layer");
        let stage = rev
            .of_layer(layer)
            .find(|s| s.stage().deliverable == pkg_key)
            .expect("pkg comments stage");
        let units = ["src/alpha.rs".parse::<UnitKey>().unwrap()];
        let mut facts = TaskFacts::made((&units[..], Direction::Carry));
        facts.stale = &units[..];
        let paths: std::collections::BTreeSet<RepoPath> =
            std::collections::BTreeSet::from([changed_path.clone()]);
        let changed = ChangedFiles::new(&files, &paths);
        let submitted = Submitted {
            summary: SentWords::for_test("comments"),
            ties: fair_project::StatedTies::default(),
            departures: fair_project::Departures::default(),
        };
        let mut rows = rev.at().editing();
        let wrote = stage
            .accept(
                &facts,
                rev.at().design(),
                &files,
                changed,
                &submitted,
                &mut rows,
            )
            .expect("accept runs");
        wrote
            .refused()
            .iter()
            .map(|w| fair_base::Plainly(w).to_string())
            .collect()
    }

    #[test]
    fn comments_layer_accept_enforces_code_test_syntax_citation_oracle_and_scope_gates() {
        let opening = test_opening();
        let in_use = test_in_use();
        let (dir, pkg_key) = setup_comments_layer_project(&opening, false, false);
        let root = dir.path();

        let alpha_path: RepoPath = "crates/pkg/src/alpha.rs".parse().unwrap();
        let cargo_path: RepoPath = "crates/pkg/Cargo.toml".parse().unwrap();
        let dossier_repo: RepoPath = format!(".fair/layers/{pkg_key}/comments/dossier.md")
            .parse()
            .unwrap();
        let check_accept = |path: &RepoPath, text: &str| {
            run_comments_accept_case(root, &opening, &in_use, pkg_key, path, text)
        };

        // 1. Comment-only edit (`///`, `//`, `/* */`) is accepted.
        let comment_only = "\
/// Returns `x + 1`.
/* Block comment */
pub fn alpha_val(x: i64) -> i64 {
    // Straight increment.
    x + 1
}

#[cfg(test)]
mod tests {
    #[test]
    fn checks_alpha() {
        assert_eq!(super::alpha_val(1), 2);
    }
}
";
        assert_eq!(
            check_accept(&alpha_path, comment_only),
            Vec::<String>::new()
        );

        // 2. Production token edit is refused.
        let refused_prod = check_accept(&alpha_path, &comment_only.replace("x + 1", "x + 2"));
        assert!(
            refused_prod
                .iter()
                .any(|r| r.contains("production or test code tokens")),
            "expected code-edit refusal, got: {refused_prod:?}"
        );

        // 3. #[cfg(test)] token edit is refused.
        let refused_test = check_accept(
            &alpha_path,
            &comment_only.replace("alpha_val(1), 2", "alpha_val(1), 3"),
        );
        assert!(
            refused_test
                .iter()
                .any(|r| r.contains("production or test code tokens")),
            "expected test-edit refusal, got: {refused_test:?}"
        );

        // 4. Syntax error is refused.
        let refused_syntax = check_accept(&alpha_path, "pub fn alpha_val( {\n");
        assert!(
            refused_syntax.iter().any(|r| r.contains("syntax error")),
            "expected syntax refusal, got: {refused_syntax:?}"
        );

        // 5. Kept-folder citation in comment is refused.
        let kept_cite = comment_only.replace(
            "/// Returns `x + 1`.",
            &format!("/// See `{dossier_repo}`."),
        );
        let refused_kept = check_accept(&alpha_path, &kept_cite);
        assert!(
            refused_kept.iter().any(|r| r.contains(".fair/")),
            "expected kept-folder citation refusal, got: {refused_kept:?}"
        );

        // 6. Verification oracle leak token is refused.
        let leak_tok = FORBIDDEN_ORACLE_LEAK_TOKENS[0];
        let oracle_leak = comment_only.replace(
            "/// Returns `x + 1`.",
            &format!("/// Checked by `{leak_tok}`."),
        );
        let refused_leak = check_accept(&alpha_path, &oracle_leak);
        assert!(
            refused_leak.iter().any(|r| r.contains(leak_tok)),
            "expected oracle-token leak refusal, got: {refused_leak:?}"
        );

        // 7. Non-`src/*.rs` crate file edit is refused.
        let refused_scope = check_accept(
            &cargo_path,
            "[package]\nname = \"pkg\"\nversion = \"0.2.0\"\nedition = \"2024\"\n",
        );
        assert!(
            refused_scope.iter().any(|r| r.contains("src/*.rs")),
            "expected out-of-scope refusal, got: {refused_scope:?}"
        );
    }

    fn written_file_text(
        wrote: &fair_layer::engine::Wrote<fair_layer::Transforming>,
        path: &RepoPath,
    ) -> String {
        Whole::printed(
            wrote
                .files()
                .get(path)
                .and_then(Option::as_ref)
                .unwrap_or_else(|| panic!("expected `{path}` in transform output")),
        )
        .0
    }

    #[test]
    fn build_dossier_transform_handles_fresh_vs_incremental_and_omits_build_history_hints() {
        let opening = test_opening();
        let in_use = test_in_use();
        let (dir, pkg_key) = setup_comments_layer_project(&opening, false, false);
        let root = dir.path();

        let alpha_path: RepoPath = "crates/pkg/src/alpha.rs".parse().unwrap();
        let beta_path: RepoPath = "crates/pkg/src/beta.rs".parse().unwrap();
        let alpha_dossier: RepoPath =
            format!(".fair/layers/{pkg_key}/comments/dossiers/src/alpha.rs.md")
                .parse()
                .unwrap();
        let root_dossier: RepoPath = format!(".fair/layers/{pkg_key}/comments/dossier.md")
            .parse()
            .unwrap();
        let alpha_stamp: RepoPath =
            format!(".fair/layers/{pkg_key}/comments/stamps/src/alpha.rs.stamp")
                .parse()
                .unwrap();

        let standing_alpha =
            "/// Standing doc on alpha.\npub fn alpha_val(x: i64) -> i64 {\n    x + 1\n}\n";
        let edited_alpha = "/// Standing doc on alpha.\n// Fresh bodies draft note.\npub fn alpha_val(x: i64) -> i64 {\n    x + 1\n}\n";
        write_text(&root.join(alpha_path.as_str()), edited_alpha);

        let folder = Folder::read(&root.join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "comments")
            .expect("comments layer");
        let stage = rev
            .of_layer(layer)
            .find(|s| s.stage().deliverable == pkg_key)
            .expect("pkg comments stage");
        let (transforms, judged) = stage.steps(Direction::Carry);
        assert_eq!(transforms.len(), 1);
        assert!(judged);
        assert!(stage.steps(Direction::Back).0.is_empty());
        assert!(!stage.steps(Direction::Back).1);

        let dirty_units = ["src/alpha.rs".parse::<UnitKey>().unwrap()];
        let all_units = [
            "src/lib.rs".parse::<UnitKey>().unwrap(),
            "src/alpha.rs".parse::<UnitKey>().unwrap(),
            "src/beta.rs".parse::<UnitKey>().unwrap(),
        ];

        // 1. Fresh run (no base_files): strips stale alpha.rs only, leaves beta.rs untouched,
        //    writes disjoint non-root dossier with inline hint only (no old `///` doc recycled).
        let mut fresh_facts = TaskFacts::made((&all_units[..], Direction::Carry));
        fresh_facts.stale = &dirty_units[..];
        let mut rows = rev.at().editing();
        let fresh_wrote = transforms[0]
            .run(&fresh_facts, &mut rows)
            .expect("fresh run");
        let fresh_alpha = written_file_text(&fresh_wrote, &alpha_path);
        assert!(!fresh_alpha.contains("Standing doc on alpha."));
        assert!(!fresh_alpha.contains("Fresh bodies draft note."));
        assert!(!fresh_wrote.files().contains_key(&beta_path));
        assert!(fresh_wrote.files().contains_key(&alpha_stamp));
        assert!(!fresh_wrote.files().contains_key(&root_dossier));
        let fresh_dossier = written_file_text(&fresh_wrote, &alpha_dossier);
        assert!(fresh_dossier.contains("Fresh bodies draft note."));
        assert!(!fresh_dossier.contains("Standing doc on alpha."));

        // 2. Incremental run (base_files has alpha's prior stamp + standing alpha.rs, fresh=false).
        let base_map: BTreeMap<RepoPath, String> = [
            (alpha_stamp, "src/alpha.rs\told\told\n".to_owned()),
            (alpha_path.clone(), standing_alpha.to_owned()),
        ]
        .into();
        let mut incr_facts = TaskFacts::made((&all_units[..], Direction::Carry));
        incr_facts.stale = &dirty_units[..];
        incr_facts.base_files = Some(&base_map);
        let mut rows2 = rev.at().editing();
        let incr_wrote = transforms[0]
            .run(&incr_facts, &mut rows2)
            .expect("incr run");
        let incr_alpha = written_file_text(&incr_wrote, &alpha_path);
        assert!(incr_alpha.contains("Standing doc on alpha."));
        assert!(!incr_alpha.contains("Fresh bodies draft note."));
    }

    #[test]
    fn build_dossier_transform_handles_forced_fresh_and_partial_legacy_migration() {
        let opening = test_opening();
        let in_use = test_in_use();
        let (dir, pkg_key) = setup_comments_layer_project(&opening, false, false);
        let root = dir.path();

        let alpha_path: RepoPath = "crates/pkg/src/alpha.rs".parse().unwrap();
        let beta_path: RepoPath = "crates/pkg/src/beta.rs".parse().unwrap();
        let root_dossier: RepoPath = format!(".fair/layers/{pkg_key}/comments/dossier.md")
            .parse()
            .unwrap();
        let alpha_stamp: RepoPath =
            format!(".fair/layers/{pkg_key}/comments/stamps/src/alpha.rs.stamp")
                .parse()
                .unwrap();

        let standing_alpha =
            "/// Standing doc on alpha.\npub fn alpha_val(x: i64) -> i64 {\n    x + 1\n}\n";
        let standing_beta =
            "/// Legacy doc on beta.\npub fn beta_val(x: i64) -> i64 {\n    x + 2\n}\n";
        write_text(
            &root.join(alpha_path.as_str()),
            "/// Standing doc on alpha.\n// Fresh bodies draft note.\npub fn alpha_val(x: i64) -> i64 {\n    x + 1\n}\n",
        );
        write_text(&root.join(beta_path.as_str()), standing_beta);

        let folder = Folder::read(&root.join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "comments")
            .expect("comments layer");
        let stage = rev
            .of_layer(layer)
            .find(|s| s.stage().deliverable == pkg_key)
            .expect("pkg comments stage");
        let (transforms, _) = stage.steps(Direction::Carry);

        let dirty_units = ["src/alpha.rs".parse::<UnitKey>().unwrap()];
        let all_units = [
            "src/lib.rs".parse::<UnitKey>().unwrap(),
            "src/alpha.rs".parse::<UnitKey>().unwrap(),
            "src/beta.rs".parse::<UnitKey>().unwrap(),
        ];
        let base_map: BTreeMap<RepoPath, String> = [
            (alpha_stamp, "src/alpha.rs\told\told\n".to_owned()),
            (alpha_path.clone(), standing_alpha.to_owned()),
            (beta_path.clone(), standing_beta.to_owned()),
        ]
        .into();

        // 1. Forced fresh (`facts.fresh = true`) strips standing comments even with prior stamp.
        let mut forced_fresh_facts = TaskFacts::made((&all_units[..], Direction::Carry));
        forced_fresh_facts.stale = &dirty_units[..];
        forced_fresh_facts.base_files = Some(&base_map);
        forced_fresh_facts.fresh = true;
        let mut rows = rev.at().editing();
        let forced_fresh_wrote = transforms[0]
            .run(&forced_fresh_facts, &mut rows)
            .expect("forced fresh run");
        assert!(
            !written_file_text(&forced_fresh_wrote, &alpha_path).contains("Standing doc on alpha.")
        );

        // 2. Per-unit `facts.forced` strips standing comments even when `fresh == false` and stamp exists.
        let mut forced_unit_facts = TaskFacts::made((&all_units[..], Direction::Carry));
        forced_unit_facts.stale = &dirty_units[..];
        forced_unit_facts.base_files = Some(&base_map);
        forced_unit_facts.forced = &dirty_units[..];
        let mut rows2 = rev.at().editing();
        let forced_unit_wrote = transforms[0]
            .run(&forced_unit_facts, &mut rows2)
            .expect("forced unit run");
        assert!(
            !written_file_text(&forced_unit_wrote, &alpha_path).contains("Standing doc on alpha.")
        );

        // 3. Partial legacy migration (per-module stamps): alpha has a stamp (incremental preserves
        //    standing comment), while beta has NO stamp (fresh strips standing comment), and root
        //    included in stale writes to `dossier.md`.
        let mut partial_facts = TaskFacts::made((&all_units[..], Direction::Carry));
        partial_facts.stale = &all_units[..];
        partial_facts.base_files = Some(&base_map);
        let mut rows3 = rev.at().editing();
        let partial_wrote = transforms[0]
            .run(&partial_facts, &mut rows3)
            .expect("partial legacy run");
        let partial_alpha = written_file_text(&partial_wrote, &alpha_path);
        let partial_beta = written_file_text(&partial_wrote, &beta_path);
        assert!(
            partial_alpha.contains("Standing doc on alpha."),
            "stamped module must preserve standing comment:\n{partial_alpha}"
        );
        assert!(
            !partial_beta.contains("Legacy doc on beta."),
            "unstamped legacy module must strip fresh:\n{partial_beta}"
        );
        assert!(
            partial_wrote.files().contains_key(&root_dossier),
            "root-inclusive task must write root dossier.md"
        );
    }

    #[test]
    fn comments_layer_order_waits_on_overlapping_page_and_multi_tile_root_stamp() {
        use fair_layer::{OrderFacts, Token};

        let opening = test_opening();
        let in_use = test_in_use();
        let (dir, pkg_key) = setup_comments_layer_project(&opening, false, true);
        let root = dir.path();

        let page_token = Token::Content("docs/guide.md".parse().unwrap());
        let lib_k: UnitKey = "src/lib.rs".parse().unwrap();
        let alpha_k: UnitKey = "src/alpha.rs".parse().unwrap();
        let units = [lib_k.clone(), alpha_k.clone()];

        // Single-tile crate (<= COMMENTS_ROOM): waits on overlapping page, no self-tile root stamp edge, zero gives.
        let folder = Folder::read(&root.join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "comments")
            .expect("comments layer");
        let stage = rev
            .of_layer(layer)
            .find(|s| s.stage().deliverable == pkg_key)
            .expect("pkg comments stage");
        let order_small = stage
            .order(&OrderFacts::made(&units[..]))
            .expect("small order");
        let root_stamp = with_crate_over(&folder, |over, _| {
            Ok(stamp_path_for(over, &"src/lib.rs".parse().unwrap()))
        })
        .expect("root stamp path");
        let root_stamp_token = Token::Content(root_stamp);
        assert!(order_small[&lib_k].needs.contains(&page_token));
        assert!(order_small[&alpha_k].needs.contains(&page_token));
        assert!(order_small[&lib_k].gives.is_empty());
        assert!(order_small[&alpha_k].gives.is_empty());
        assert!(!order_small[&alpha_k].needs.contains(&root_stamp_token));

        // Multi-tile crate (> COMMENTS_ROOM): non-root modules also wait on crate-root stamp, root does not.
        let mut big_alpha = String::from("pub fn alpha_val(x: i64) -> i64 {\n");
        for _ in 0..=COMMENTS_ROOM {
            big_alpha.push_str("    let _ = x;\n");
        }
        big_alpha.push_str("    x + 1\n}\n");
        write_text(&root.join("crates/pkg/src/alpha.rs"), &big_alpha);

        let folder_big = Folder::read(&root.join("design"), &opening).expect("read big");
        let at_big = folder_big.at().expect("at big");
        let rev_big = in_use.read(at_big);
        let stage_big = rev_big
            .of_layer(layer)
            .find(|s| s.stage().deliverable == pkg_key)
            .expect("pkg comments stage big");
        let order_big = stage_big
            .order(&OrderFacts::made(&units[..]))
            .expect("big order");
        assert!(order_big[&alpha_k].needs.contains(&root_stamp_token));
        assert!(!order_big[&lib_k].needs.contains(&root_stamp_token));

        // Large crate isolates root unit at COMMENTS_ROOM and declares disjoint per-tile dossier paths.
        let (_, big_units) = stage_big.units().expect("big units");
        assert_eq!(big_units[&lib_k].size(), COMMENTS_ROOM);
        let alpha_dossier = with_crate_over(&folder_big, |over, _| {
            Ok(module_dossier_path_for(
                over,
                &"src/alpha.rs".parse().unwrap(),
            ))
        })
        .expect("alpha dossier path");
        let root_dossier = with_crate_over(&folder_big, |over, _| Ok(dossier_path(over)))
            .expect("root dossier path");
        assert!(
            big_units[&lib_k]
                .outputs()
                .contains(&fair_base::RepoEntry::File(root_dossier.clone()))
        );
        assert!(
            big_units[&alpha_k]
                .outputs()
                .contains(&fair_base::RepoEntry::File(alpha_dossier.clone()))
        );
        assert!(
            !big_units[&alpha_k]
                .outputs()
                .contains(&fair_base::RepoEntry::File(root_dossier))
        );
        // Brief names the same disjoint dossier path as BuildDossier.
        let alpha_only = [alpha_k];
        let mut alpha_facts = TaskFacts::made((&alpha_only[..], Direction::Carry));
        alpha_facts.stale = &alpha_only[..];
        let alpha_brief = stage_big.brief(&alpha_facts).expect("alpha brief");
        let alpha_brief_text = fair_base::Plainly(&alpha_brief).to_string();
        assert!(
            alpha_brief_text.contains(alpha_dossier.as_str()),
            "non-root brief must name disjoint dossier path `{alpha_dossier}`:\n{alpha_brief_text}"
        );
    }

    #[test]
    fn comments_layer_accept_refuses_kept_tamper_and_unchanged_stale_oracle_leak() {
        use fair_layer::ChangedFiles;
        use fair_project::Submitted;

        let opening = test_opening();
        let in_use = test_in_use();
        let (dir, pkg_key) = setup_comments_layer_project(&opening, false, false);
        let root = dir.path();
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "comments")
            .expect("comments layer");
        let alpha_path: RepoPath = "crates/pkg/src/alpha.rs".parse().unwrap();
        let dossier_repo: RepoPath = format!(".fair/layers/{pkg_key}/comments/dossier.md")
            .parse()
            .unwrap();
        let leak_tok = FORBIDDEN_ORACLE_LEAK_TOKENS[0];
        let units = ["src/alpha.rs".parse::<UnitKey>().unwrap()];
        let mut facts = TaskFacts::made((&units[..], Direction::Carry));
        facts.stale = &units[..];

        let run_accept = |offered_files: &BTreeMap<RepoPath, String>,
                          changed: &std::collections::BTreeSet<RepoPath>|
         -> Vec<String> {
            let folder = Folder::read(&root.join("design"), &opening).expect("read");
            let at = folder.at().expect("at");
            let rev = in_use.read(at);
            let stage = rev
                .of_layer(layer)
                .find(|s| s.stage().deliverable == pkg_key)
                .expect("pkg comments stage");
            let mut rows = rev.at().editing();
            stage
                .accept(
                    &facts,
                    rev.at().design(),
                    offered_files,
                    ChangedFiles::new(offered_files, changed),
                    &Submitted::default(),
                    &mut rows,
                )
                .expect("accept runs")
                .refused()
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect()
        };

        // 1. An oracle word in a comment of an unchanged stale file is refused, and one in its code is not the comments' to remove.
        write_text(&root.join(dossier_repo.as_str()), "# Original dossier\n");
        let mut offered_files: BTreeMap<RepoPath, String> =
            [(dossier_repo.clone(), "# Original dossier\n".to_owned())].into();
        let empty_changed = std::collections::BTreeSet::new();
        for (text, leaks) in [
            (format!("/// A `{leak_tok}` leak.\npub fn a() {{}}\n"), true),
            (format!("pub const A: &str = \"{leak_tok}\";\n"), false),
        ] {
            write_text(&root.join(alpha_path.as_str()), &text);
            offered_files.insert(alpha_path.clone(), text);
            let refused = run_accept(&offered_files, &empty_changed);
            let found = refused.iter().any(|r| r.contains(leak_tok));
            assert_eq!(found, leaks, "{refused:?}");
        }

        // A comment edit beside clap's help text is accepted, and an edit of the help is refused.
        let command = "#[derive(clap::Args)]\nstruct List {\n    /// The most.\n    limit: u32,\n}\n// A note.\n";
        write_text(&root.join(alpha_path.as_str()), command);
        let edited = [alpha_path.clone()].into();
        for (from, to, holds) in [
            ("// A note.", "// Another.", true),
            ("    /// The most.\n", "", false),
            ("The most.", "How many.", false),
        ] {
            offered_files.insert(alpha_path.clone(), command.replace(from, to));
            let refused = run_accept(&offered_files, &edited);
            let on_help = refused.iter().any(|r| r.contains("clap derive prints"));
            assert_eq!(
                (refused.is_empty(), on_help),
                (holds, !holds),
                "{refused:?}"
            );
        }

        // 2. Sibling parallel tile's kept file replayed onto `offered` is accepted, while worker
        // tampering with kept `dossier.md` in `changed` is refused.
        let clean_alpha = "pub fn alpha_val(x: i64) -> i64 {\n    x + 1\n}\n";
        write_text(&root.join(alpha_path.as_str()), clean_alpha);
        let sibling_stamp: RepoPath =
            format!(".fair/layers/{pkg_key}/comments/stamps/src/beta.rs.stamp")
                .parse()
                .unwrap();
        offered_files.insert(alpha_path, clean_alpha.to_owned());
        offered_files.insert(sibling_stamp, "src/beta.rs\t1\t2\n".to_owned());
        let refused_sibling = run_accept(&offered_files, &empty_changed);
        assert!(
            refused_sibling.is_empty(),
            "replayed sibling tile kept file must not be refused: {refused_sibling:?}"
        );

        let tampered = "# Worker tampered dossier\n".to_owned();
        offered_files.insert(dossier_repo.clone(), tampered);
        let tampered_changed = [dossier_repo].into();
        let refused2 = run_accept(&offered_files, &tampered_changed);
        assert!(
            refused2
                .iter()
                .any(|r| r.contains("host-managed comments dossier/stamp")),
            "kept dossier tamper must be refused: {refused2:?}"
        );
    }

    #[test]
    fn crate_root_consistency_dual_lib_and_main() {
        use fair_layer::{OrderFacts, Token};

        let opening = test_opening();
        let in_use = test_in_use();
        let (dir, pkg_key) = setup_comments_layer_project(&opening, false, true);
        let root = dir.path();

        // Add src/main.rs alongside src/lib.rs: src/lib.rs must be the single crate root.
        write_text(&root.join("crates/pkg/src/main.rs"), "fn main() {}\n");

        let folder = Folder::read(&root.join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "comments")
            .expect("comments layer");
        let stage = rev
            .of_layer(layer)
            .find(|s| s.stage().deliverable == pkg_key)
            .expect("pkg comments stage");
        let (_, units) = stage.units().expect("units");
        let lib_k: UnitKey = "src/lib.rs".parse().unwrap();
        let main_k: UnitKey = "src/main.rs".parse().unwrap();
        let root_dossier: RepoPath = format!(".fair/layers/{pkg_key}/comments/dossier.md")
            .parse()
            .unwrap();
        let main_dossier: RepoPath =
            format!(".fair/layers/{pkg_key}/comments/dossiers/src/main.rs.md")
                .parse()
                .unwrap();
        assert!(
            units[&lib_k]
                .outputs()
                .contains(&fair_base::RepoEntry::File(root_dossier.clone()))
        );
        assert!(
            !units[&main_k]
                .outputs()
                .contains(&fair_base::RepoEntry::File(root_dossier))
        );
        assert!(
            units[&main_k]
                .outputs()
                .contains(&fair_base::RepoEntry::File(main_dossier))
        );
        // `lib.rs` carries the extra crate_prod_digest (`also().len() == 3`), while `main.rs` has 2.
        assert_eq!(units[&lib_k].also().len(), 3);
        assert_eq!(units[&main_k].also().len(), 2);

        // Brief for main.rs alone does NOT include the crate-root //! instruction.
        let main_only = [main_k.clone()];
        let mut main_facts = TaskFacts::made((&main_only[..], Direction::Carry));
        main_facts.stale = &main_only[..];
        let main_brief =
            fair_base::Plainly(&stage.brief(&main_facts).expect("main brief")).to_string();
        assert!(!main_brief.contains("Crate root (`src/lib.rs` or `src/main.rs`)"));

        // Order for multi-tile crate orders main.rs after lib.rs stamp.
        let mut big_alpha = String::from("pub fn alpha_val(x: i64) -> i64 {\n");
        for _ in 0..=COMMENTS_ROOM {
            big_alpha.push_str("    let _ = x;\n");
        }
        big_alpha.push_str("    x + 1\n}\n");
        write_text(&root.join("crates/pkg/src/alpha.rs"), &big_alpha);
        let folder_big = Folder::read(&root.join("design"), &opening).expect("read big");
        let at_big = folder_big.at().expect("at big");
        let rev_big = in_use.read(at_big);
        let stage_big = rev_big
            .of_layer(layer)
            .find(|s| s.stage().deliverable == pkg_key)
            .expect("stage big");
        let root_stamp: RepoPath =
            format!(".fair/layers/{pkg_key}/comments/stamps/src/lib.rs.stamp")
                .parse()
                .unwrap();
        let ord = stage_big
            .order(&OrderFacts::made(&[lib_k, main_k.clone()][..]))
            .expect("order");
        assert!(ord[&main_k].needs.contains(&Token::Content(root_stamp)));
    }

    #[test]
    fn live_page_vocab_is_invariant_across_outline_writes() {
        let opening = test_opening();
        let (dir, _pkg_key) = setup_comments_layer_project(&opening, false, true);
        let root = dir.path();

        write_text(
            &root.join("docs/guide.md"),
            "# Guide\n\nUse the term `live ledger` for alpha.\n\n## Details\n\nSecond section intro.\n",
        );
        let folder = Folder::read(&root.join("design"), &opening).expect("read");
        let built_before = with_crate_over(&folder, |over, krate| build_dossier(over, krate, &[]))
            .expect("dossier before outline");
        assert!(
            built_before.markdown.contains("live ledger"),
            "dossier must include live page vocabulary:\n{}",
            built_before.markdown
        );
        let page_key = folder
            .at()
            .unwrap()
            .design()
            .deliverables()
            .iter()
            .find(|d| d.kind == fair_base::fixed!(KindName, "page"))
            .unwrap()
            .key;
        write_text(
            &root.join(format!(".fair/docs/{page_key}/document/outline.md")),
            "# Stale outline written at after_land\n",
        );
        let folder_after = Folder::read(&root.join("design"), &opening).expect("read after");
        let built_after =
            with_crate_over(&folder_after, |over, krate| build_dossier(over, krate, &[]))
                .expect("dossier after outline");
        assert_eq!(
            built_before.file_digests, built_after.file_digests,
            "dossier_digest must stay invariant across Document::after_land outline.md writes when live page exists"
        );
    }

    #[test]
    fn at_land_multi_crate_back_does_not_count_unrelated_stale_crate_carried() {
        use fair_layer::{ChangeId, LandFacts, LandKind};

        let opening = test_opening();
        let in_use = test_in_use();
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();

        let alpha_fair =
            "# fair\nvia deliver.code { path = \"../crates/alpha\" }\npub fn a(x: int) → int = x\n";
        let beta_fair =
            "# fair\nvia deliver.code { path = \"../crates/beta\" }\npub fn b(x: int) → int = x\n";
        let files: Vec<(DesignFile, fair_lang::DesignText)> = vec![
            (
                DesignFile::fair("project.fair".parse::<DesignPath>().unwrap()),
                fair_lang::DesignText::read_bytes(b"# fair 1.0\n").unwrap(),
            ),
            (
                DesignFile::fair("alpha/alpha.fair".parse::<DesignPath>().unwrap()),
                fair_lang::DesignText::read_bytes(alpha_fair.as_bytes()).unwrap(),
            ),
            (
                DesignFile::fair("beta/beta.fair".parse::<DesignPath>().unwrap()),
                fair_lang::DesignText::read_bytes(beta_fair.as_bytes()).unwrap(),
            ),
        ];
        let minted = Design::load(opening.std(), files.into_iter().collect())
            .minted(None)
            .expect("mint");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids");
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        write_text(&root.join("design/alpha/alpha.fair"), alpha_fair);
        write_text(&root.join("design/beta/beta.fair"), beta_fair);
        let ids_path = root.join("design/meta/ids.tsv");
        Disk::make_dir(ids_path.parent().unwrap()).unwrap();
        ids_path.write_whole(&ids).unwrap();
        write_text(
            &root.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/alpha/src/lib.rs"),
            "pub fn a(x: i64) -> i64 { x }\n",
        );
        write_text(
            &root.join("crates/beta/Cargo.toml"),
            "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/beta/src/lib.rs"),
            "pub fn b(x: i64) -> i64 { x }\n",
        );

        let folder = Folder::read(&root.join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "comments")
            .expect("comments layer");
        let beta_key = rev
            .at()
            .design()
            .deliverables()
            .iter()
            .find(|d| d.entry().to_string().contains("beta"))
            .unwrap()
            .key;
        let beta_stage = rev
            .of_layer(layer)
            .find(|s| s.stage().deliverable == beta_key)
            .expect("beta comments stage");

        // LandKind::Back with zero beta edits and ties_changed == false (e.g. internal refactor in alpha):
        // beta must NOT be counted carried.
        let land_facts = LandFacts::made((ChangeId::made(None), LandKind::Back, rev.at().design()));
        let mut rows = rev.at().editing();
        let wrote_untouched = beta_stage
            .at_land(&land_facts, &mut rows)
            .expect("at_land untouched");
        assert!(
            wrote_untouched.carried().is_empty(),
            "unrelated stale crate must not be counted carried on another crate's LandKind::Back: {:?}",
            wrote_untouched.carried()
        );

        // When ties_changed == true for beta itself with zero design changes, beta IS counted carried.
        let mut tie_facts = land_facts;
        tie_facts.ties_changed = true;
        let mut rows2 = rev.at().editing();
        let wrote_tied = beta_stage
            .at_land(&tie_facts, &mut rows2)
            .expect("at_land tie-changed");
        assert!(
            !wrote_tied.carried().is_empty(),
            "deliverable-scoped tie-only LandKind::Back should count beta carried"
        );
    }

    fn assert_alpha_comments_audit_stage(
        stage_at: &dyn fair_layer::engine::StageAt,
        alpha_key: NodeKey,
    ) {
        assert!(stage_at.layer().has_audits());
        assert_eq!(
            stage_at.layer().audit_policy(),
            Some(fair_layer::AuditPolicy::ONE_PASS)
        );
        assert!(stage_at.audits().expect("audits"));

        for allowed in ["alpha/src/lib.rs", "alpha/src/sub/mod.rs"] {
            assert!(
                stage_at
                    .consolidator_path(&allowed.parse().expect("path"))
                    .expect("consolidator_path"),
                "expected `{allowed}` allowed"
            );
        }
        let dossier_str = format!(".fair/layers/{alpha_key}/comments/dossier.md");
        let stamp_str = format!(".fair/layers/{alpha_key}/comments/stamps/src/lib.rs.stamp");
        for denied in [
            "alpha/tests/edge.rs",
            "alpha/Cargo.toml",
            "alpha/build.rs",
            "alpha/src/missing.rs",
            "beta/src/lib.rs",
            "design/alpha/alpha.fair",
            dossier_str.as_str(),
            stamp_str.as_str(),
        ] {
            assert!(
                !stage_at
                    .consolidator_path(&denied.parse().expect("path"))
                    .expect("consolidator_path"),
                "expected `{denied}` denied"
            );
        }

        let layer_facts = CommentsLayer::new().facts().clone();
        assert_eq!(layer_facts.tier, Some(Tier::STANDARD));
        assert_eq!(layer_facts.critic_tier, Some(Tier::STRONG));
        assert!(layer_facts.omit_project_instructions);

        let critic = stage_at.critic_brief(1).expect("critic brief");
        let critic_text = fair_base::Plainly(&critic).to_string();
        for expected in [
            "Review the comments in Rust crate",
            "senior Rust maintainer reviewing a pull request (pass 1)",
            "empty write grant",
            "alpha/src/lib.rs",
            "alpha/src/sub/mod.rs",
            dossier_str.as_str(),
            "Rust standard library (`std`)",
            "What to flag (and nothing else):",
            "Factual errors",
            "Boundary violations",
            "Unnatural prose",
            "finding",
            "submit",
        ] {
            assert!(
                critic_text.contains(expected),
                "missing `{expected}` in comments critic brief:\n{critic_text}"
            );
        }
        assert!(
            !critic_text.contains("Write plain technical English")
                && !critic_text.contains("2-word"),
            "critic brief must not carry old PLAIN_PROSE_STYLE or 2-word label text:\n{critic_text}"
        );
        assert!(
            !critic_text.contains("deleted.rs.md"),
            "orphaned module dossier must not appear in critic brief:\n{critic_text}"
        );

        let files = [fair_base::fixed!(RepoPath, "alpha/src/lib.rs")];
        let consol = stage_at
            .consolidator_brief(
                1,
                &files,
                &[CriticFinding {
                    files: files.to_vec(),
                    text: fair_base::said!("Remove redundant // comment repeating /// on greet"),
                    suggested: fair_base::said!("Delete the // line inside greet"),
                }],
            )
            .expect("consolidator brief");
        let consol_text = fair_base::Plainly(&consol).to_string();
        for expected in [
            "Apply the review findings below to the comments in Rust crate",
            "Strict write grant (edit ONLY these `src/*.rs` files)",
            "alpha/src/lib.rs",
            dossier_str.as_str(),
            "Remove redundant // comment repeating /// on greet",
            "Delete the // line inside greet",
            "Rust standard library (`std`)",
            "Comments AST slice ONLY",
            "same_code",
            ".fair/layers/",
            "listed `check` calls",
            "doctest",
        ] {
            assert!(
                consol_text.contains(expected),
                "missing `{expected}` in comments consolidator brief:\n{consol_text}"
            );
        }
        assert!(
            !consol_text.contains("Write plain technical English"),
            "consolidator brief must not carry old PLAIN_PROSE_STYLE:\n{consol_text}"
        );
        assert!(
            !consol_text.contains("code_lint"),
            "consolidator brief must not hardcode `code_lint`:\n{consol_text}"
        );
        assert!(
            !consol_text.contains("deleted.rs.md"),
            "orphaned module dossier must not appear in consolidator brief:\n{consol_text}"
        );
    }

    fn seed_comments_audit_fixture(opening: &Opening, seed_dossiers: bool) -> (Scratch, NodeKey) {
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
                "design/ext/ext.fair",
                "# fair\nvia deliver.code { path = \"../ext\", adopted = true, ties_only = true }\npub fn ext_fn(x: int) → int = x\n",
            ),
            (
                "alpha/Cargo.toml",
                "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "alpha/src/lib.rs",
                "pub mod sub;\npub fn greet(x: i64) -> i64 { x + 1 }\n",
            ),
            ("alpha/src/sub/mod.rs", "pub fn helper() -> i64 { 1 }\n"),
            (
                "alpha/tests/edge.rs",
                "#[test]\nfn edge() { assert_eq!(alpha::greet(1), 2); }\n",
            ),
            ("alpha/build.rs", "fn main() {}\n"),
            (
                "beta/Cargo.toml",
                "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("beta/src/lib.rs", "pub fn other(x: i64) -> i64 { x + 2 }\n"),
            (
                "ext/Cargo.toml",
                "[package]\nname = \"ext\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("ext/src/lib.rs", "pub fn ext_fn(x: i64) -> i64 { x }\n"),
        ] {
            write_text(&root.join(rel), text);
        }

        let initial = Folder::read(&root.join("design"), opening).expect("read design");
        let formatted = initial
            .at()
            .expect("at")
            .design()
            .fmt(None)
            .expect("format design");
        fair_project::DesignWrites::from(formatted)
            .write(&root.join("design"))
            .expect("write keyed design");

        let seeded = Folder::read(&root.join("design"), opening).expect("read keyed design");
        let alpha_key = seeded
            .at()
            .expect("at")
            .design()
            .deliverables()
            .iter()
            .find(|d| d.entry().to_string().starts_with("alpha"))
            .expect("alpha deliverable")
            .key;
        if seed_dossiers {
            write_text(
                &root.join(format!(".fair/layers/{alpha_key}/comments/dossier.md")),
                "# Comment dossier\n",
            );
            write_text(
                &root.join(format!(
                    ".fair/layers/{alpha_key}/comments/dossiers/src/sub/mod.rs.md"
                )),
                "# Sub dossier\n",
            );
            write_text(
                &root.join(format!(
                    ".fair/layers/{alpha_key}/comments/dossiers/src/deleted.rs.md"
                )),
                "# Orphaned dossier\n",
            );
            write_text(
                &root.join(format!(
                    ".fair/layers/{alpha_key}/comments/stamps/src/lib.rs.stamp"
                )),
                "src/lib.rs\t1\t2\n",
            );
        }
        (dir, alpha_key)
    }

    #[test]
    fn comments_audits_gate_pass_limits_paths_and_briefs() {
        let opening = test_opening();
        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let (dir, alpha_key) = seed_comments_audit_fixture(&opening, true);

        let folder =
            Folder::read(&dir.path().join("design"), &opening).expect("read with dossiers");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let comments_name = crate::stages::CodeLayer::Comments.name();
        let bodies_name = crate::stages::CodeLayer::Bodies.name();
        let (mut saw_alpha, mut saw_beta, mut saw_ext, mut saw_bodies) =
            (false, false, false, false);
        for stage_at in rev.stages() {
            if stage_at.stage().layer.name() == &bodies_name {
                saw_bodies = true;
                assert_eq!(
                    stage_at.layer().audit_policy(),
                    Some(fair_layer::AuditPolicy::DEFAULT)
                );
                continue;
            }
            if stage_at.stage().layer.name() != &comments_name {
                continue;
            }
            let deliv = rev
                .at()
                .design()
                .deliverables()
                .get(&stage_at.stage().deliverable)
                .expect("deliverable");
            let path = deliv.entry().to_string();
            if path.starts_with("alpha") {
                saw_alpha = true;
                assert_alpha_comments_audit_stage(stage_at.as_ref(), alpha_key);
            } else if path.starts_with("beta") {
                saw_beta = true;
                assert!(!stage_at.audits().expect("beta audits"));
            } else if path.starts_with("ext") {
                saw_ext = true;
                assert!(!stage_at.audits().expect("ext audits"));
            }
        }
        assert!(
            saw_alpha && saw_beta && saw_ext && saw_bodies,
            "expected alpha, beta, ext comments stages and bodies stage"
        );
    }

    #[test]
    fn comments_audit_briefs_omit_missing_and_orphaned_dossiers_and_list_multi_tile_dossiers() {
        let opening = test_opening();
        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let comments_name = crate::stages::CodeLayer::Comments.name();
        let files = [fair_base::fixed!(RepoPath, "alpha/src/lib.rs")];
        let finding = [CriticFinding {
            files: files.to_vec(),
            text: fair_base::said!("Tighten greet doc"),
            suggested: fair_base::said!("Shorten greet doc"),
        }];

        // 1. When no dossier files exist on disk, neither brief fabricates a nonexistent dossier.md.
        let (empty_dir, empty_key) = seed_comments_audit_fixture(&opening, false);
        let empty_folder =
            Folder::read(&empty_dir.path().join("design"), &opening).expect("read empty");
        let empty_rev = in_use.read(empty_folder.at().expect("at"));
        let empty_stage = empty_rev
            .stages()
            .find(|s| {
                s.stage().deliverable == empty_key && s.stage().layer.name() == &comments_name
            })
            .expect("alpha comments stage");
        let empty_critic = fair_base::Plainly(&empty_stage.critic_brief(1).unwrap()).to_string();
        let empty_consol =
            fair_base::Plainly(&empty_stage.consolidator_brief(1, &files, &finding).unwrap())
                .to_string();
        for text in [&empty_critic, &empty_consol] {
            assert!(
                !text.contains("dossier.md") && !text.contains("Reference dossier (read-only"),
                "brief must not fabricate nonexistent dossier.md:\n{text}"
            );
        }

        // 2. Multi-tile crate lists active non-root module dossier while ignoring orphaned deleted.rs.md.
        let (big_dir, big_key) = seed_comments_audit_fixture(&opening, true);
        let mut big_sub = String::from("pub fn helper() -> i64 {\n");
        for _ in 0..=COMMENTS_ROOM {
            big_sub.push_str("    let _ = 1;\n");
        }
        big_sub.push_str("    1\n}\n");
        write_text(&big_dir.path().join("alpha/src/sub/mod.rs"), &big_sub);
        let big_folder = Folder::read(&big_dir.path().join("design"), &opening).expect("read big");
        let big_rev = in_use.read(big_folder.at().expect("at"));
        let big_stage = big_rev
            .stages()
            .find(|s| s.stage().deliverable == big_key && s.stage().layer.name() == &comments_name)
            .expect("big alpha comments stage");
        let sub_dossier = format!(".fair/layers/{big_key}/comments/dossiers/src/sub/mod.rs.md");
        let root_dossier = format!(".fair/layers/{big_key}/comments/dossier.md");
        for text in [
            fair_base::Plainly(&big_stage.critic_brief(1).unwrap()).to_string(),
            fair_base::Plainly(&big_stage.consolidator_brief(1, &files, &finding).unwrap())
                .to_string(),
        ] {
            assert!(
                text.contains(&root_dossier),
                "missing root dossier:\n{text}"
            );
            assert!(
                text.contains(&sub_dossier),
                "missing active multi-tile dossier:\n{text}"
            );
            assert!(
                !text.contains("deleted.rs.md"),
                "orphaned dossier must be excluded:\n{text}"
            );
        }
    }
}
