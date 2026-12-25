//! Deterministic filtered comment dossier builder and three-case comment strip helper.
//!
//! Feeds the post-code `comments` layer from five sources without running an LLM:
//! the `.fair` design and `meta/ties.tsv` ties, the prover ledger (distinguishing
//! unproved `by assumption` and undecided obligations), the abstract `.fair` cost
//! analyzer, overlapping `deliver.page` documentation vocabulary, and quarantined
//! untrusted hints harvested from stripped inline comments.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    Digest, Files, FilesAs as _, InDeliverable, KeptFolder, Name, NodeKey, PartKey, Plainly,
    RepoDir, RepoEntry, RepoPath, Tier, Word as _,
};
use fair_code::{CodeItems, CommentKind, CommentScope, ItemKey, ReadFile, SourceSlice, SourceText};
use fair_lang::{
    CodeFolder, Covering, Deliverable, Design, KindName, LayerName, LedgerRow, NodeVia, RowOutcome,
};
use fair_layer::{
    Accepting, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding, Direction, LandOver,
    Layer, LayerError, LayerFacts, Offered, OrderFacts, Over, Reads, ResultWakes, RunsTasks,
    StepName, Steps, TaskOver, Token, Transform, Transforming, UnitKey, Units, Writing, Written,
};
use fair_ties::{CodeRole, TieRole};

use crate::bodies::FORBIDDEN_ORACLE_LEAK_TOKENS;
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
/// crate-wide `Production` digest, empty-hint dossier digests, line counts, and overlapping
/// `deliver.page` repo paths.
pub(crate) struct CommentsShape {
    krate: Crate,
    root_module: Option<InDeliverable>,
    src_modules: Vec<InDeliverable>,
    cli_modules: BTreeSet<InDeliverable>,
    units_by_key: BTreeMap<UnitKey, InDeliverable>,
    prod_digests: BTreeMap<InDeliverable, Digest>,
    crate_prod_digest: Digest,
    dossier_digests: BTreeMap<InDeliverable, Digest>,
    line_counts: BTreeMap<InDeliverable, usize>,
    overlapping_pages: Vec<RepoPath>,
}

/// Picks the single canonical crate root module from `modules`: prefers `src/lib.rs`, then
/// `src/main.rs`, then the first crate root, then the first module in sorted order.
fn pick_root_module(modules: &BTreeSet<InDeliverable>) -> Option<InDeliverable> {
    todo!()
}

impl CommentsShape {
    fn from_over(over: &Over<'_>, own: CrateOf<'_>) -> Result<CommentsShape, LayerError> {
        todo!()
    }

    fn empty(krate: Crate) -> CommentsShape {
        todo!()
    }

    fn krate(&self) -> &Crate {
        todo!()
    }

    fn root_module(&self) -> Option<&InDeliverable> {
        todo!()
    }

    fn file_of_unit(&self, key: &UnitKey) -> Option<&InDeliverable> {
        todo!()
    }

    fn has_unit(&self, key: &UnitKey) -> bool {
        todo!()
    }

    fn prod_digest(&self, file: &InDeliverable) -> Digest {
        todo!()
    }

    fn dossier_digest(&self, file: &InDeliverable) -> Digest {
        todo!()
    }

    fn line_count(&self, file: &InDeliverable) -> usize {
        todo!()
    }

    fn total_lines(&self) -> usize {
        todo!()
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
        todo!()
    }
}

impl Layer for CommentsLayer {
    type Shape = CommentsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<CommentsShape, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<CommentsShape>> {
        todo!()
    }

    fn audits(&self) -> Option<&dyn Audits<CommentsShape>> {
        todo!()
    }

    fn units(&self, over: &Over<'_>, shape: &CommentsShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, CommentsShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, CommentsShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn at_land(
        &self,
        land: &LandOver<'_, CommentsShape>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

impl RunsTasks<CommentsShape> for CommentsLayer {
    fn no_question(&self, task: &TaskOver<'_, CommentsShape>) -> Result<bool, LayerError> {
        todo!()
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
        todo!()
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
    todo!()
}

impl Audits<CommentsShape> for CommentsLayer {
    fn audits(&self, _over: &Over<'_>, shape: &CommentsShape) -> bool {
        todo!()
    }

    fn policy(&self) -> AuditPolicy {
        todo!()
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &CommentsShape, path: &RepoPath) -> bool {
        todo!()
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        shape: &CommentsShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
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
        todo!()
    }
}

/// Zero-LLM `Transform<CommentsShape>` performing per-module fresh vs. incremental comment
/// stripping on the task's stale `src/*.rs` modules, writing the tile's disjoint dossier path
/// under the crate's kept `comments/` with harvested + upstream hints, and updating stale unit
/// stamps.
pub(crate) struct BuildDossier;

impl Transform<CommentsShape> for BuildDossier {
    fn name(&self) -> StepName {
        todo!()
    }

    fn run(
        &self,
        task: &TaskOver<'_, CommentsShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

/// Path of the crate's root comment dossier under its kept comments stage folder:
/// `comments/dossier.md` in the crate's kept folder.
#[must_use]
pub(crate) fn dossier_path(over: &Over<'_>) -> RepoPath {
    todo!()
}

/// Disjoint dossier path owned by non-root module `file`:
/// `comments/dossiers/<file>.md` in the crate's kept folder.
#[must_use]
pub(crate) fn module_dossier_path_for(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    todo!()
}

/// Single authoritative dossier path written by [`BuildDossier`] and named by [`CommentsLayer::brief`]
/// for a task over `target_keys`: the kept `comments/dossier.md` when the crate root is
/// in `target_keys`, otherwise `comments/dossiers/<first_sorted_module>.md`.
#[must_use]
fn dossier_path_for_task(
    over: &Over<'_>,
    shape: &CommentsShape,
    target_keys: &[UnitKey],
) -> RepoPath {
    todo!()
}

/// Path of one module's comments stamp under the crate's kept `comments/stamps/`.
#[must_use]
pub(crate) fn stamp_path_for(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    todo!()
}

/// Strips production comments from one module `file` of `krate` according to `mode`.
fn strip_single_module_comments(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    mode: StripMode<'_>,
) -> Result<StrippedCrate, LayerError> {
    todo!()
}

/// Strips production comments from the selected `modules` of `krate` according to `mode`.
fn strip_modules_comments(
    over: &Over<'_>,
    krate: &Crate,
    modules: &BTreeSet<InDeliverable>,
    mode: StripMode<'_>,
) -> Result<StrippedCrate, LayerError> {
    todo!()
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
    todo!()
}

/// Whether `file` under `folder` is a Rust source module under `src/`.
pub(crate) fn is_src_module(folder: &RepoDir, file: &InDeliverable) -> bool {
    todo!()
}

/// Collects every non-test `src/**/*.rs` module of `krate` in deterministic sorted order.
pub(crate) fn collect_crate_src_modules(
    over: &Over<'_>,
    krate: &Crate,
) -> Result<BTreeSet<InDeliverable>, LayerError> {
    todo!()
}

/// Whether a normalized `via` attribute name marks a caller-visible or runtime boundary contract.
fn is_boundary_via(name: &str) -> bool {
    todo!()
}

/// One non-test item in a crate module, classified across the three attention tiers.
struct ClassifiedItem {
    file: InDeliverable,
    symbol: String,
    is_public: bool,
    tied_nodes: BTreeSet<NodeKey>,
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

/// Precomputed crate-wide facts joined from `.fair`, ties, prover, costs, and pages.
struct DossierData {
    folder: RepoDir,
    scope_nodes_order: Vec<NodeKey>,
    all_tied_nodes: BTreeSet<NodeKey>,
    items_by_file: BTreeMap<InDeliverable, Vec<ClassifiedItem>>,
    via_by_node: BTreeMap<NodeKey, Vec<NodeVia>>,
    rules_by_node: BTreeMap<NodeKey, Vec<NodeKey>>,
    must_check_ledger: Vec<LedgerRow>,
    scoped_costs: Vec<ScopedCost>,
    overlapping_pages: Vec<OverlappingPage>,
}

fn collect_dossier_data(
    over: &Over<'_>,
    folder: &RepoDir,
    modules: &BTreeSet<InDeliverable>,
) -> Result<DossierData, LayerError> {
    todo!()
}

fn collect_own_nodes(
    design: &Design,
    deliverable: &Deliverable,
) -> (Vec<NodeKey>, BTreeSet<NodeKey>) {
    todo!()
}

type RawItem = (InDeliverable, String, bool, BTreeSet<NodeKey>);

fn collect_module_items(
    over: &Over<'_>,
    folder: &RepoDir,
    modules: &BTreeSet<InDeliverable>,
) -> Result<(Vec<RawItem>, BTreeSet<NodeKey>), LayerError> {
    todo!()
}

fn ledger_row_in_scope(
    row: &LedgerRow,
    deliverable: &Deliverable,
    scope_nodes: &BTreeSet<NodeKey>,
) -> bool {
    todo!()
}

fn partition_ledger(
    design: &Design,
    deliverable: &Deliverable,
    scope_nodes: &BTreeSet<NodeKey>,
) -> (Vec<LedgerRow>, BTreeSet<NodeKey>) {
    todo!()
}

fn collect_scoped_costs(
    design: &Design,
    deliverable: &Deliverable,
    scope_nodes: &BTreeSet<NodeKey>,
    via_by_node: &BTreeMap<NodeKey, Vec<NodeVia>>,
) -> (Vec<ScopedCost>, BTreeSet<NodeKey>) {
    todo!()
}

pub(crate) fn collect_overlapping_pages(
    design: &Design,
    scope_nodes: &BTreeSet<NodeKey>,
    files: &dyn Files,
) -> Result<OverlappingPages, LayerError> {
    todo!()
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
    todo!()
}

fn read_outline_fallback(
    outline_path: &RepoPath,
    files: &dyn Files,
) -> Result<Option<String>, LayerError> {
    todo!()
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
    todo!()
}

fn format_cited_rules(cited_rules: &BTreeSet<String>) -> Option<String> {
    todo!()
}

fn short_node_name(design: &Design, key: NodeKey) -> String {
    todo!()
}

fn render_dossier_markdown(design: &Design, data: &DossierData, hints: &[HarvestedHint]) -> String {
    todo!()
}

fn render_attention_map(data: &DossierData, out: &mut String) {
    todo!()
}

fn render_must_check(
    design: &Design,
    data: &DossierData,
    hints: &[HarvestedHint],
    out: &mut String,
) {
    todo!()
}

fn render_assumptions_and_undecided(design: &Design, data: &DossierData, out: &mut String) {
    todo!()
}

fn render_tolerated_costs(design: &Design, data: &DossierData, out: &mut String) {
    todo!()
}

fn render_boundary_contracts(design: &Design, data: &DossierData, out: &mut String) {
    todo!()
}

fn render_overlapping_pages(design: &Design, data: &DossierData, out: &mut String) {
    todo!()
}

/// Extracts a concise heading-and-intro vocabulary excerpt from a live Markdown page, skipping
/// fenced code blocks and keeping ATX headings plus the leading intro paragraph after each heading.
fn extract_page_vocab_excerpt(text: &str) -> String {
    todo!()
}

fn render_untrusted_hints(hints: &[HarvestedHint], out: &mut String) {
    todo!()
}

fn render_reference_only(data: &DossierData, out: &mut String) {
    todo!()
}

fn render_abstract_costs(data: &DossierData, out: &mut String) {
    todo!()
}

fn compute_file_digests(
    design: &Design,
    data: &DossierData,
    hints: &[HarvestedHint],
    root_module: Option<&InDeliverable>,
) -> BTreeMap<InDeliverable, Digest> {
    todo!()
}

fn expand_file_nodes(
    design: &Design,
    data: &DossierData,
    store_nodes: &[NodeKey],
    file_nodes: &mut BTreeSet<NodeKey>,
) {
    todo!()
}

fn hash_dossier_nodes_and_facts(
    design: &Design,
    data: &DossierData,
    hints: &[HarvestedHint],
    file: Option<&InDeliverable>,
    nodes: &BTreeSet<NodeKey>,
    buf: &mut String,
) {
    todo!()
}

const fn comment_kind_label(kind: CommentKind) -> &'static str {
    todo!()
}

fn collapse_inline(raw: &str) -> String {
    todo!()
}

fn truncate_utf8(raw: &str, max_bytes: usize) -> String {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::path::Path;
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
        ABSTRACT_COST_DISCLAIMER, BuiltDossier, COMMENTS_ROOM, CommentsLayer,
        FORBIDDEN_ORACLE_LEAK_TOKENS, HarvestedHint, MAX_STRIPPED_HINTS, StripMode, StrippedCrate,
        build_dossier, collect_crate_src_modules, dossier_path, module_dossier_path_for,
        stamp_path_for, strip_modules_comments,
    };
    use crate::krate::Crate;
    use crate::target::{CRATE, CRATE_KEPT, Code};

    /// Test convenience wrapper stripping all `src/` modules of `krate`.
    fn strip_crate_comments(
        over: &Over<'_>,
        krate: &Crate,
        mode: StripMode<'_>,
    ) -> Result<StrippedCrate, LayerError> {
        todo!()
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
            todo!()
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<Crate, LayerError> {
            todo!()
        }

        fn units(&self, _: &Over<'_>, _: &Crate, _: &mut Units) {
            todo!()
        }

        fn steps(&self, _: Direction) -> Steps<'_, Crate> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
            todo!()
        }
    }

    fn test_opening() -> Opening {
        todo!()
    }

    fn with_crate_over<T: Send + 'static>(
        folder: &Folder,
        action: impl Fn(&Over<'_>, &Crate) -> Result<T, LayerError> + Send + Sync + 'static,
    ) -> Result<T, LayerError> {
        todo!()
    }

    fn run_build_dossier(
        folder: &Folder,
        hints: Vec<HarvestedHint>,
    ) -> Result<BuiltDossier, LayerError> {
        todo!()
    }

    fn run_strip_comments(
        folder: &Folder,
        base: Option<BTreeMap<RepoPath, String>>,
    ) -> Result<StrippedCrate, LayerError> {
        todo!()
    }

    fn write_text(path: &Path, body: &str) {
        todo!()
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
            todo!()
        }
    }

    fn demo_fair_source(p: &DemoFairParams<'_>) -> String {
        todo!()
    }

    fn write_synthetic_crate_sources(root: &Path) {
        todo!()
    }

    fn write_synthetic_ties_and_outline(root: &Path, opening: &Opening) -> NodeKey {
        todo!()
    }

    fn setup_synthetic_project(
        opening: &Opening,
        params: &DemoFairParams<'_>,
    ) -> (Scratch, NodeKey) {
        todo!()
    }

    fn section_slice<'a>(doc: &'a str, start: &str, end: Option<&str>) -> &'a str {
        todo!()
    }

    fn assert_synthetic_tiers_and_visibility(doc: &str) {
        todo!()
    }

    fn assert_synthetic_must_check_and_reference(doc: &str) {
        todo!()
    }

    #[test]
    fn dossier_classifies_tiers_visibility_and_folder_page_without_collapsing_tier_0() {
        todo!()
    }

    #[test]
    fn file_digests_are_stable_across_blank_lines_and_invalidate_on_assumptions_costs_and_stores() {
        todo!()
    }

    fn assert_rewritten_preserves_code(
        at: &ProjectAt<'_>,
        rewritten: &BTreeMap<RepoPath, String>,
        label: &str,
    ) {
        todo!()
    }

    fn setup_strip_fixture(opening: &Opening, root: &Path) -> &'static str {
        todo!()
    }

    #[test]
    fn strip_crate_comments_handles_fresh_incremental_anchors_stubs_and_parse_errors() {
        todo!()
    }

    #[test]
    fn build_dossier_propagates_malformed_page_outline_error() {
        todo!()
    }

    #[test]
    fn build_dossier_transform_writes_dossier_md_in_comments_kept_dir() {
        todo!()
    }

    #[test]
    fn breaking_ledger_row_is_kept_in_must_check_not_dropped() {
        todo!()
    }

    /// Creates a minimal multi-module Rust crate (`src/lib.rs`, `src/alpha.rs`, `src/beta.rs`)
    /// plus an optional `ties_only` crate and overlapping `deliver.page` for `CommentsLayer` tests.
    fn setup_comments_layer_project(
        opening: &Opening,
        with_ties_only: bool,
        with_page: bool,
    ) -> (Scratch, NodeKey) {
        todo!()
    }

    fn test_in_use() -> InUse {
        todo!()
    }

    struct UnitSnapshot {
        outputs: Vec<fair_base::RepoEntry>,
        grants: Vec<fair_base::RepoEntry>,
        also: Vec<fair_layer::StaleLine>,
    }

    #[test]
    fn comments_layer_units_track_production_digests_and_keep_src_in_grants_only() {
        todo!()
    }

    fn run_comments_accept_case(
        root: &Path,
        opening: &Opening,
        in_use: &InUse,
        pkg_key: NodeKey,
        changed_path: &RepoPath,
        new_text: &str,
    ) -> Vec<String> {
        todo!()
    }

    #[test]
    fn comments_layer_accept_enforces_code_test_syntax_citation_oracle_and_scope_gates() {
        todo!()
    }

    fn written_file_text(
        wrote: &fair_layer::engine::Wrote<fair_layer::Transforming>,
        path: &RepoPath,
    ) -> String {
        todo!()
    }

    #[test]
    fn build_dossier_transform_handles_fresh_vs_incremental_and_omits_build_history_hints() {
        todo!()
    }

    #[test]
    fn build_dossier_transform_handles_forced_fresh_and_partial_legacy_migration() {
        todo!()
    }

    #[test]
    fn comments_layer_order_waits_on_overlapping_page_and_multi_tile_root_stamp() {
        todo!()
    }

    #[test]
    fn comments_layer_accept_refuses_kept_tamper_and_unchanged_stale_oracle_leak() {
        todo!()
    }

    #[test]
    fn crate_root_consistency_dual_lib_and_main() {
        todo!()
    }

    #[test]
    fn live_page_vocab_is_invariant_across_outline_writes() {
        todo!()
    }

    #[test]
    fn at_land_multi_crate_back_does_not_count_unrelated_stale_crate_carried() {
        todo!()
    }

    fn assert_alpha_comments_audit_stage(
        stage_at: &dyn fair_layer::engine::StageAt,
        alpha_key: NodeKey,
    ) {
        todo!()
    }

    fn seed_comments_audit_fixture(opening: &Opening, seed_dossiers: bool) -> (Scratch, NodeKey) {
        todo!()
    }

    #[test]
    fn comments_audits_gate_pass_limits_paths_and_briefs() {
        todo!()
    }

    #[test]
    fn comments_audit_briefs_omit_missing_and_orphaned_dossiers_and_list_multi_tile_dossiers() {
        todo!()
    }
}
