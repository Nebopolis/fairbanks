//! Unified reading of a `deliver.page` deliverable (single Markdown file or multi-page folder)
//! into [`DocLayout`]: its resolved plan, covered `.fair` items, diagram facts, Project Doc
//! Catalog, units, opaque `page` ties, and outline generation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, Digest, NodeKey, PartKey, RepoEntry, RepoPath};
use fair_lang::{Covering, DeliverableOf, Design, DocDiagrams, DocItem, HeadedTarget};
use fair_layer::{LayerError, Over, PartRead, UnitKey, Units};

use crate::dossier::findings_for_keys;
use crate::links::{CatalogPage, DocCatalog};
use crate::markdown::Cut;
use crate::page::{DocPlace, DocTarget};
use crate::plan::{DocPlan, PlannedPage, PlannedSection, seed_plan};
use crate::target::DocsFinding;

/// The head unit key for a single-file deliverable (title + opening above the first `##` section).
static HEAD: UnitKey = fair_base::fixed!(UnitKey, "head");

/// One resolved section inside a planned page, carrying its unit key, heading, tied `.fair`
/// items, findings block, and deterministic content digest.
pub(crate) struct ResolvedSection {
    /// Unit key (used as the task unit in single-file mode).
    pub(crate) unit_key: UnitKey,
    /// Planned section metadata (`id`, `heading`, `items`, `summary`, `diagrams`, `cross_refs`).
    pub(crate) planned: PlannedSection,
    /// Heading cell for tie placement.
    pub(crate) heading: Cell,
    /// Rendered factual outline body (items + notes + findings) for staleness and `outline.md`.
    pub(crate) body: String,
    /// Approximate `.fair` + notes + findings line count for tiling (excludes markdown fences).
    pub(crate) source_lines: usize,
    /// Check findings block for the items tied to this section (empty if none).
    pub(crate) findings: String,
    /// All `.fair` node keys (item keys + nested member keys) owned by this section.
    pub(crate) all_member_keys: Vec<NodeKey>,
}

/// One resolved Markdown page inside [`DocLayout`].
pub(crate) struct ResolvedPage {
    /// Unit key for this page as a whole (used in folder mode).
    pub(crate) unit_key: UnitKey,
    /// Plan-relative file string (for example `README.md` or `concepts/lifecycle.md`).
    pub(crate) rel: String,
    /// Repository path of this Markdown file.
    pub(crate) repo_path: RepoPath,
    /// Page title and index flag.
    pub(crate) planned: PlannedPage,
    /// Resolved sections in document order.
    pub(crate) sections: Vec<ResolvedSection>,
    /// Combined digest over every section's factual body + diagram scaffolds + index catalog.
    pub(crate) digest: Digest,
    /// Approximate line size for tiling.
    pub(crate) lines: usize,
}

/// Complete resolved layout of one `deliver.page` deliverable at one revision.
pub(crate) struct DocLayout {
    /// Deliverable target, output mode, and config.
    pub(crate) target: DocTarget,
    /// Every covered `.fair` object/item visible under `reach` and not in `exclude`.
    pub(crate) items: Vec<DocItem>,
    /// Fast lookup from item key to index in `items`.
    item_index: BTreeMap<NodeKey, usize>,
    /// Structured diagram facts extracted from `.fair` for covered items.
    pub(crate) diagrams: DocDiagrams,
    /// Project-wide catalog of sibling Markdown pages.
    pub(crate) catalog: DocCatalog,
    /// Resolved pages (1 page in single-file mode, 1+ pages including root index in folder mode).
    pub(crate) pages: Vec<ResolvedPage>,
    /// Headings or file#heading cells previously tied in `meta/ties.tsv` whose nodes are all gone.
    pub(crate) removed: Vec<Cell>,
    /// Why the deliverable can have no page: its `covers` names a part absent from the design, or its folder's `index` no Markdown file.
    pub(crate) refusal: Option<(DocsFinding, fair_lang::FindingWords)>,
}

impl DocLayout {
    /// Reads one revision of `own` over `over` into a [`DocLayout`].
    pub(crate) fn of(
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocLayout, LayerError> {
        todo!()
    }

    fn refused(target: DocTarget, why: (DocsFinding, fair_lang::FindingWords)) -> DocLayout {
        todo!()
    }

    /// Of `leftover`, files this layer wrote that no unit writes any more, the pages that left the plan; none where the folder has no plan.
    pub(crate) fn pages_dropped<'p>(
        &self,
        leftover: impl IntoIterator<Item = &'p RepoPath>,
    ) -> Vec<&'p RepoPath> {
        todo!()
    }

    /// The other deliverables' pages that `page` lists, whose changes make it stale and which it waits for: those of an index page.
    pub(crate) fn pages_listed(&self, page: &ResolvedPage) -> Vec<&CatalogPage> {
        todo!()
    }

    /// The headings of `page` the ties table places items under, those of items now gone included.
    pub(crate) fn headings_tied(
        &self,
        page: &ResolvedPage,
        ties: &[(NodeKey, &Cell)],
    ) -> BTreeSet<Cell> {
        todo!()
    }

    /// Looks up a covered [`DocItem`] by key.
    pub(crate) fn item(&self, key: NodeKey) -> Option<&DocItem> {
        todo!()
    }

    /// Whether `key` is the single-file head unit.
    pub(crate) fn is_head(key: &UnitKey) -> bool {
        todo!()
    }

    /// Single-file page shortcut (first resolved page).
    pub(crate) fn single_page(&self) -> Option<&ResolvedPage> {
        todo!()
    }

    /// Finds a section across all pages by its unit key.
    pub(crate) fn section_by_unit(
        &self,
        key: &UnitKey,
    ) -> Option<(&ResolvedPage, &ResolvedSection)> {
        todo!()
    }

    /// Finds a page in folder mode by its page unit key.
    pub(crate) fn page_by_unit(&self, key: &UnitKey) -> Option<&ResolvedPage> {
        todo!()
    }

    /// Finds a page by its repository path.
    pub(crate) fn page_by_path(&self, path: &RepoPath) -> Option<&ResolvedPage> {
        todo!()
    }

    /// Registers units for the `document` layer:
    /// - Single-file mode: `head` + one unit per planned section (with `outline.md` owned by land).
    /// - Folder mode: one unit per planned Markdown file (with `outline.md` owned by the index).
    pub(crate) fn units(&self, units: &mut Units) {
        todo!()
    }

    /// Opaque `page` tie rows implied by this layout (`(NodeKey, Cell)`).
    pub(crate) fn rows(&self) -> Vec<(NodeKey, Cell)> {
        todo!()
    }

    /// Renders `outline.md` of the layer's kept folder across all pages and sections.
    pub(crate) fn outline(&self) -> String {
        todo!()
    }

    /// Renders the outline sections stating at least one part in `parts`.
    pub(crate) fn outline_stating(
        &self,
        parts: &BTreeSet<PartKey>,
    ) -> Option<(String, BTreeSet<PartKey>)> {
        todo!()
    }

    /// Maps piece `at` of `cut` (from `file`) to the owning [`UnitKey`] for edit/scope checking.
    pub(crate) fn owner(&self, file: &RepoPath, cut: &Cut<'_>, at: usize) -> Option<UnitKey> {
        todo!()
    }

    /// Re-projects this layout using the updated opaque `page` ties `pages` after a land.
    pub(crate) fn with_ties(&self, pages_ties: &[(NodeKey, &Cell)]) -> String {
        todo!()
    }

    /// Heading renames between `self` and updated `pages_ties` (for single-file outline edits).
    pub(crate) fn renames(&self, pages_ties: &[(NodeKey, &Cell)]) -> BTreeMap<&str, Cell> {
        todo!()
    }

    /// Human-readable description of the items covered by `section`.
    pub(crate) fn describe_section(design: &Design, section: &ResolvedSection) -> String {
        todo!()
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal layout builder joining precomputed design views for one page"
)]
fn resolve_page(
    over: &Over<'_>,
    target: &DocTarget,
    items: &[DocItem],
    item_index: &BTreeMap<NodeKey, usize>,
    diagrams: &DocDiagrams,
    catalog: &DocCatalog,
    planned: PlannedPage,
    (unit_key, repo_path): (UnitKey, RepoPath),
) -> Result<ResolvedPage, LayerError> {
    todo!()
}

fn section_unit_key(section: &PlannedSection) -> UnitKey {
    todo!()
}

fn page_unit_key(rel: &str) -> UnitKey {
    todo!()
}

/// `key`, or where `taken` holds it, `key` told apart by the digest of `name`, which a key can hold whatever `name` holds; no two units of one page or folder share a key.
fn free_key(key: UnitKey, name: &str, taken: &mut BTreeSet<UnitKey>) -> UnitKey {
    todo!()
}

fn reconcile_folder_plan_with_ties(
    target: &DocTarget,
    files: &dyn fair_base::Files,
    existing_ties: &[(NodeKey, &Cell)],
    plan: &mut DocPlan,
) -> Result<(), LayerError> {
    todo!()
}

/// The headings `ties` place each node under on the page `rel`.
fn headings_by_node(
    is_folder: bool,
    rel: &str,
    ties: &[(NodeKey, &Cell)],
) -> BTreeMap<NodeKey, BTreeSet<Cell>> {
    todo!()
}

/// The heading each section of `page` stands under by `tied`, in order: its own while an item of it is tied there, else one its items are tied to that no other section has.
fn headings_now(page: &ResolvedPage, tied: &BTreeMap<NodeKey, BTreeSet<Cell>>) -> Vec<Cell> {
    todo!()
}

fn outline_for_pages(pages: &[ResolvedPage], is_folder: bool) -> String {
    todo!()
}
