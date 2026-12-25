//! The `document` layer: drafts and maintains GitHub-ready Markdown files (single pages and
//! multi-page folders with indexes), validates constants, GFM links/anchors, Mermaid diagrams,
//! and opaque item-level ties, runs post-generation editorial polish (`Audits` critic +
//! whole-doc consolidator), and supports full carry-back (`Direction::Back`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, FindingKind, NodeKey, Outlined, PartKey, Plainly, RepoPath, Tier};
use fair_lang::{Covering, DeliverableOf, HeadedTarget};
use fair_layer::{
    Accepting, AfterLanding, Appendix, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding,
    Direction, Findings, Gone, HandEdit, Joins, LandKind, LandOver, Layer, LayerError, LayerFacts,
    Noted, Offered, OrderFacts, Over, PLAIN_PROSE_STYLE, Reads, ReadsEdits, RowAt, RowHead,
    RowKind, RunsTasks, Seen, Steps, TaskOver, TaskWhy, Token, UnitKey, Units, Writing,
    WrittenOver,
};
use fair_ties::TieRole;

use crate::dossier::{
    render_catalog_appendix, render_code_and_cli_appendix, render_diagrams_appendix,
    render_items_appendix,
};
use crate::layout::{DocLayout, ResolvedPage};
use crate::links::validate_links;
use crate::markdown::{Cut, hygiene_problems, renamed, states_value};
use crate::mermaid::validate_mermaid_blocks;
use crate::page::{DocCoverage, PageText, existing_markdown_files, page_text};
use crate::target::{DocsFinding, DocsLayer};

/// Row opened when a standing cascade leaves a tracked doc behind the design.
pub(crate) static DOC_BEHIND: RowKind = RowKind {
    head: fair_base::fixed!(RowHead, "doc-behind"),
    rechecked: false,
    land_opens: false,
    joins: Joins::Suggestion,
    written_over: WrittenOver::Applied,
    worker_judges: false,
    reviewer_closes: false,
    seen: Seen::ByPlace,
};

/// Row opened when a deliverable is removed while its human-modified file stays on disk.
pub(crate) static DOC_UNCOVERED: RowKind = RowKind {
    head: fair_base::fixed!(RowHead, "doc-uncovered"),
    rechecked: false,
    land_opens: false,
    joins: Joins::Never,
    written_over: WrittenOver::Always,
    worker_judges: false,
    reviewer_closes: false,
    seen: Seen::ByPlace,
};

/// Line budget per drafting tile.
const ROOM: usize = 2_000;

/// Brief appendices carrying deterministic factual dossiers.
static ITEM_SPECS: Appendix = fair_base::fixed!(Appendix, "Item specifications");
static DIAGRAM_SCAFFOLDS: Appendix = fair_base::fixed!(Appendix, "Mermaid diagram scaffolds");
static CODE_AND_CLI: Appendix = fair_base::fixed!(Appendix, "Code and CLI surface");
static DOC_CATALOG: Appendix = fair_base::fixed!(Appendix, "Project documentation catalog");

/// Publication-grade GitHub Markdown writing rules shared by writer, critic, and consolidator.
const DOC_CRAFT_RULES: &str = "\
Write GitHub-Flavored Markdown that reads as well as or better than hand-written prose by a staff engineer:\n\
- Lead with the reader's goal and mental model, never a mechanical field-by-field dump of `.fair` declarations.\n\
- Choose natural, reader-facing `##` headings (never raw `.fair` identifiers such as `next_item` or `r_list_bounded`).\n\
- Describe what the project does and how to use it for a reader who never sees `.fair` files: never mention node keys, `.fair` syntax, or host-internal paths.\n\
- Use concrete examples, crisp tables for reference data (options, states, constants, errors), and GitHub Alerts (`> [!NOTE]`, `> [!WARNING]`) sparingly when a trap really matters.\n\
- Include Mermaid diagrams (` ```mermaid `) where visual flow, state transitions, or architecture boundaries genuinely beat prose. Quote flowchart labels that contain parentheses or brackets (`id[\"Label (info)\"]`).\n\
- Link to sibling pages and exact `#anchor` headings from the Project documentation catalog using relative paths instead of repeating explanations.\n\
- Keep every name, state, limit, default, and constant value exact. A duration may use any equivalent units (such as `90 minutes` or `1h30m` for `90m`).\n\
- In explanatory prose, state plainly when a point is interim, open, or conditional; in reference tables, state current behavior directly without hedging.\n\n";

/// Editorial critic rubric for post-generation whole-doc polish.
const EDITORIAL_CRITIC_RUBRIC: &str = "\
Review the documentation as a senior technical editor and staff engineer checking for publication quality.\n\
\n\
What to flag (and nothing else):\n\
1. Prose craft and voice: stiff or mechanical phrasing, AI filler words, passive constructions, spec-dump paragraphs that merely recite fields/types instead of explaining concepts clearly, walls of text, or awkward transitions between sections.\n\
2. Structure and reader flow: confusing section order, raw `.fair` identifier headings, missing high-level mental model or concrete usage example, or duplicated explanations across sections or sibling pages.\n\
3. Cross-references and navigation: places where prose duplicates a sibling page instead of linking to it with a descriptive relative Markdown link, missing index entries, or weak link labels.\n\
4. Diagrams: dense state-machine, architecture, or interaction prose that a clean Mermaid diagram from the scaffolds would clarify immediately, OR cluttered/inaccurate diagrams whose labels drift from the prose.\n\
5. Factual accuracy: any mismatch with the `.fair` item specifications, constant values, tied Rust APIs, or CLI `--help` surface.\n\
\n\
If the documentation already reads cleanly, accurately, and naturally like strong hand-written technical prose, call `submit` with zero findings.\n";

/// Carry-back brief instructions for human edits to Markdown docs or outlines.
const BACK_RULES: &str = "\
A documentation edit may be finished prose, rough notes, renamed headings, updated tables, or edited Mermaid diagrams.\n\
- Determine whether the edit changes what the project does, its limits, its states/transitions, its API/CLI contract, or its invariants.\n\
- If the edit is purely rewording, tightening prose, improving clarity, or polishing formatting without changing behavior, leave `.fair` unchanged so the person's wording stands.\n\
- If the edit changes a value, rule, state transition, type, or capability, update the tied `.fair` item(s) accurately (or add new `.fair` item(s) when the edit introduces new behavior).\n\
- A removed sentence removes `.fair` behavior only when the edit clearly means the project no longer does what it said.\n";

/// The `document` layer: drafts, validates, polishes (`Audits`), and carries back Markdown docs.
pub(crate) struct Document {
    facts: LayerFacts,
}

impl Document {
    /// Creates `document` ordered after `doc_map`, judging and allowing worker-stated `page` ties,
    /// with a strong-tier editorial critic and `doc-behind` application.
    pub(crate) fn new() -> Document {
        todo!()
    }
}

type DocTask<'a> = TaskOver<'a, DocLayout>;

impl Layer for Document {
    type Shape = DocLayout;
    type Form = HeadedTarget;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocLayout, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, layout: &DocLayout, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, DocLayout> {
        todo!()
    }

    fn brief(&self, task: &DocTask<'_>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        task: &DocTask<'_>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn at_land(
        &self,
        land: &LandOver<'_, DocLayout>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn after_land(
        &self,
        land: &LandOver<'_, DocLayout>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError> {
        todo!()
    }

    fn check(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn outline(&self, layout: &DocLayout, parts: &BTreeSet<PartKey>) -> Option<Outlined> {
        todo!()
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<DocLayout>> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<DocLayout>> {
        todo!()
    }

    fn audits(&self) -> Option<&dyn Audits<DocLayout>> {
        todo!()
    }
}

impl RunsTasks<DocLayout> for Document {
    /// Orders doc units after tied code files, orders index/overview pages after the sibling
    /// pages they index, and orders folder index pages after non-index topic pages in the folder.
    fn order(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

impl ReadsEdits<DocLayout> for Document {
    fn addition_carries_back(
        &self,
        _: &Over<'_>,
        layout: &DocLayout,
        _: &UnitKey,
        path: &RepoPath,
    ) -> Result<bool, LayerError> {
        todo!()
    }

    fn units_of_edit(
        &self,
        _: &Over<'_>,
        layout: &DocLayout,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        todo!()
    }
}

impl Audits<DocLayout> for Document {
    fn audits(&self, _over: &Over<'_>, layout: &DocLayout) -> bool {
        todo!()
    }

    fn policy(&self) -> AuditPolicy {
        todo!()
    }

    fn consolidator_path(&self, over: &Over<'_>, layout: &DocLayout, path: &RepoPath) -> bool {
        todo!()
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn consolidator_brief(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

fn attach_whole_doc_appendices(
    over: &Over<'_>,
    layout: &DocLayout,
    brief: &mut BriefText,
) -> Result<(), LayerError> {
    todo!()
}

fn carry_brief(task: &DocTask<'_>) -> Result<BriefText, LayerError> {
    todo!()
}

fn write_single_page_stale_list<'a>(
    task: &'a DocTask<'_>,
    page: &'a crate::layout::ResolvedPage,
    cut: &Cut<'_>,
    on_page: &[Cell],
    body: &mut String,
    stale_items: &mut Vec<&'a fair_lang::DocItem>,
    stale_keys: &mut BTreeSet<NodeKey>,
) {
    todo!()
}

fn folder_carry_brief(task: &DocTask<'_>, brief: &mut BriefText) -> Result<BriefText, LayerError> {
    todo!()
}

fn attach_scoped_appendices(
    over: &Over<'_>,
    layout: &DocLayout,
    pages: &[&RepoPath],
    items: &[&fair_lang::DocItem],
    keys: &BTreeSet<NodeKey>,
    brief: &mut BriefText,
) -> Result<(), LayerError> {
    todo!()
}

fn back_brief(task: &DocTask<'_>) -> Result<BriefText, LayerError> {
    todo!()
}

/// Validates a `Carry`, `Finish`, or `Consolidate` submission mechanically:
/// titles, headings, opaque ties, section ownership, constants, GFM links/anchors, Mermaid
/// syntax, and Markdown hygiene.
fn check_submission(task: &DocTask<'_>, offered: &Offered<'_>) -> Result<Vec<String>, LayerError> {
    todo!()
}

fn check_single_file_submission(
    task: &DocTask<'_>,
    offered: &Offered<'_>,
    is_consolidate: bool,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

#[expect(
    clippy::too_many_arguments,
    reason = "validates one section against heading placement, stated ties, and constants"
)]
fn check_single_section_content(
    layout: &DocLayout,
    file: &RepoPath,
    now: &Cut<'_>,
    heading_set: &BTreeSet<Cell>,
    stated_by_node: &BTreeMap<NodeKey, Vec<Cell>>,
    fallback_by_node: &BTreeMap<NodeKey, &Cell>,
    section: &crate::layout::ResolvedSection,
    selective: bool,
    problems: &mut Vec<String>,
) -> bool {
    todo!()
}

/// Extracts `(node, heading)` from a worker-stated `page` tie via `Link`'s display format
/// (`fair-ties` is host-managed and does not expose a direct heading getter).
fn stated_page_heading(tie: &fair_ties::Tie, expected_page: NodeKey) -> Option<(NodeKey, Cell)> {
    todo!()
}

/// The headings of `page` that stand for covered items: those its plan gives, and those the ties table places items under, items now gone included.
fn own_headings(task: &DocTask<'_>, page: &ResolvedPage) -> Result<BTreeSet<Cell>, LayerError> {
    todo!()
}

/// Refuses a page that no longer holds a section as it stood, where the section is under none of the headings `own`: a person wrote it, and no task may drop or change it.
fn check_persons_sections(
    file: &RepoPath,
    own: &BTreeSet<Cell>,
    (was, now): (&Cut<'_>, &Cut<'_>),
    problems: &mut Vec<String>,
) {
    todo!()
}

fn check_untouched_sections(
    layout: &DocLayout,
    file: &RepoPath,
    was: &Cut<'_>,
    now: &Cut<'_>,
    stale: &[UnitKey],
    problems: &mut Vec<String>,
) {
    todo!()
}

fn check_folder_submission(
    task: &DocTask<'_>,
    offered: &Offered<'_>,
    is_consolidate: bool,
) -> Result<Vec<String>, LayerError> {
    todo!()
}

/// Resolves folder-mode `file#heading` ties on carry-back, following any headings renamed by hand
/// inside live Markdown files so `meta/ties.tsv` and `outline.md` track human edits.
fn resolve_folder_back_ties(
    over: &Over<'_>,
    layout: &DocLayout,
) -> Result<Vec<(NodeKey, Cell)>, LayerError> {
    todo!()
}

/// Computes the final `(NodeKey, Cell)` page ties on land for a single-file deliverable:
/// keeps live existing ties (including newly accepted worker-stated natural prose headings),
/// falls back to the layout's default heading for any covered item without a live tie, and
/// filters to items still in scope (preserving selective coverage).
fn resolve_single_file_land_ties(
    over: &Over<'_>,
    layout: &DocLayout,
    live_headings: &BTreeSet<Cell>,
) -> Result<Vec<(NodeKey, Cell)>, LayerError> {
    todo!()
}

fn build_behind_suggestion(layout: &DocLayout, behind: &BTreeSet<UnitKey>) -> String {
    todo!()
}
