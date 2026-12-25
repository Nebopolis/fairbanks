//! Structured documentation plan (`DocPlan`) for flexible reader-first organization,
//! multi-page folder trees, index pages, and opaque `.fair` item-to-section ties.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, NodeKey, PartKey, RepoPath};
use fair_form::Json;
use fair_lang::{DocDiagrams, DocItem};
use fair_layer::{LayerError, Over};
use serde::{Deserialize, Serialize};

use crate::links::DocCatalog;
use crate::page::{DocCoverage, DocPlace, DocTarget};

/// Kind of planned Mermaid diagram attached to a section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlannedDiagramKind {
    /// `stateDiagram-v2` from a `.fair` state machine.
    State,
    /// `flowchart` for components, calls, or user workflows.
    Flowchart,
    /// `sequenceDiagram` for protocol or multi-actor steps.
    Sequence,
    /// `classDiagram` or `erDiagram` for records, enums, and interfaces.
    Structure,
}

/// One planned Mermaid diagram in a section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedDiagram {
    /// Diagram kind.
    pub(crate) kind: PlannedDiagramKind,
    /// `.fair` item keys backing this diagram.
    #[serde(default)]
    pub(crate) items: Vec<NodeKey>,
    /// Short statement of what the diagram clarifies for the reader.
    pub(crate) purpose: String,
}

/// One planned section inside a Markdown page, tied to `.fair` objects/items without requiring
/// `.fair` section structure or `.fair` naming.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedSection {
    /// Stable lowercase identifier for incremental unit tracking (decoupled from heading text).
    pub(crate) id: String,
    /// Reader-facing level-2 heading text (no `#` prefix, no `.fair` naming required).
    pub(crate) heading: String,
    /// `.fair` item keys (or indexed deliverable keys on index pages) documented in this section.
    #[serde(default)]
    pub(crate) items: Vec<NodeKey>,
    /// Short description of what this section explains to the reader.
    #[serde(default)]
    pub(crate) summary: String,
    /// Planned Mermaid diagrams in this section.
    #[serde(default)]
    pub(crate) diagrams: Vec<PlannedDiagram>,
    /// Planned cross-references to sibling pages or sections.
    #[serde(default)]
    pub(crate) cross_refs: Vec<String>,
}

/// One planned Markdown file inside a documentation deliverable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedPage {
    /// Relative `.md` path inside a folder deliverable (for example `README.md` or
    /// `concepts/lifecycle.md`), or the file's repo path in single-file mode.
    pub(crate) file: String,
    /// Reader-facing level-1 page title.
    pub(crate) title: String,
    /// Whether this page serves as an index/navigation hub ordered after topic pages.
    #[serde(default)]
    pub(crate) is_index: bool,
    /// Ordered sections of this page.
    pub(crate) sections: Vec<PlannedSection>,
}

/// Complete documentation plan for a `deliver.page` deliverable, persisted as
/// `plan.json` in the `doc_map` layer's kept folder via [`fair_form::Json`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DocPlan {
    /// Planned Markdown pages in reading order.
    pub(crate) pages: Vec<PlannedPage>,
}

impl DocPlan {
    /// Reads the plan `files` keep for `target`; returns `None` when absent. The root page of a folder is its index, whatever the plan says of it.
    pub(crate) fn read(
        files: &dyn fair_base::Files,
        target: &DocTarget,
    ) -> Result<Option<DocPlan>, LayerError> {
        todo!()
    }
}

/// Builds a deterministic default [`DocPlan`] for `target` over `items`, `diagrams`, `catalog`,
/// and any existing `page` ties in `meta/ties.tsv`.
///
/// Existing tied headings are preserved so incremental carries never churn human titles.
/// Untied items are grouped into clean topic sections (or topic pages + root index in folder mode).
pub(crate) fn seed_plan(
    target: &DocTarget,
    items: &[DocItem],
    diagrams: &DocDiagrams,
    catalog: &DocCatalog,
    existing_ties: &[(NodeKey, &Cell)],
    explicit_parts: &BTreeSet<PartKey>,
) -> DocPlan {
    todo!()
}

fn seed_single_file_plan(
    target: &DocTarget,
    items: &[DocItem],
    item_by_key: &BTreeMap<NodeKey, &DocItem>,
    machine_owners: &BTreeSet<NodeKey>,
    catalog: &DocCatalog,
    existing_ties: &[(NodeKey, &Cell)],
    explicit_parts: &BTreeSet<PartKey>,
) -> DocPlan {
    todo!()
}

struct SingleFileGroups {
    by_heading: BTreeMap<String, Vec<NodeKey>>,
    untied: Vec<(String, Vec<NodeKey>)>,
}

fn group_single_file_items(
    items: &[DocItem],
    item_by_key: &BTreeMap<NodeKey, &DocItem>,
    existing_ties: &[(NodeKey, &Cell)],
    explicit_parts: &BTreeSet<PartKey>,
) -> SingleFileGroups {
    todo!()
}

fn single_file_group_name(item: &DocItem, explicit_parts: &BTreeSet<PartKey>) -> String {
    todo!()
}

fn seed_folder_plan(
    target: &DocTarget,
    items: &[DocItem],
    item_by_key: &BTreeMap<NodeKey, &DocItem>,
    machine_owners: &BTreeSet<NodeKey>,
    catalog: &DocCatalog,
    existing_ties: &[(NodeKey, &Cell)],
) -> DocPlan {
    todo!()
}

fn build_topic_page(
    file: String,
    group_items: &[&DocItem],
    machine_owners: &BTreeSet<NodeKey>,
    used_ids: &mut BTreeSet<String>,
) -> PlannedPage {
    todo!()
}

/// A section of the page `file` for each group of `group_items`, under headings and ids not used yet.
fn topic_sections(
    (file, used_headings, used_ids): (&str, &mut BTreeSet<String>, &mut BTreeSet<String>),
    group_items: &[&DocItem],
    machine_owners: &BTreeSet<NodeKey>,
) -> Vec<PlannedSection> {
    todo!()
}

fn build_folder_index_page(
    target: &DocTarget,
    items: &[DocItem],
    machine_owners: &BTreeSet<NodeKey>,
    catalog: &DocCatalog,
    existing_index_sections: BTreeMap<String, Vec<NodeKey>>,
    topic_refs: Vec<String>,
    used_ids: &mut BTreeSet<String>,
) -> PlannedPage {
    todo!()
}

fn make_section(
    id: String,
    heading: String,
    items: Vec<NodeKey>,
    machine_owners: &BTreeSet<NodeKey>,
) -> PlannedSection {
    todo!()
}

/// Validates a [`DocPlan`] against `target`, covered `items`, and valid indexed deliverables.
/// Returns human-readable refusal reasons when any invariant fails.
pub(crate) fn validate_plan(
    over: &Over<'_>,
    target: &DocTarget,
    items: &[DocItem],
    plan: &DocPlan,
) -> Vec<String> {
    todo!()
}

fn validate_page_sections(
    page: &PlannedPage,
    covered_set: &BTreeSet<NodeKey>,
    valid_indexed: &BTreeSet<NodeKey>,
    seen_ids: &mut BTreeSet<String>,
    mapped_items: &mut BTreeSet<NodeKey>,
    problems: &mut Vec<String>,
) {
    todo!()
}

/// Generates a stable lowercase slug unique within `used`.
pub(crate) fn unique_slug(raw: &str, used: &mut BTreeSet<String>) -> String {
    todo!()
}

fn unique_heading(raw: &str, used: &mut BTreeSet<String>) -> String {
    todo!()
}

fn slugify(raw: &str) -> String {
    todo!()
}

fn title_case(raw: &str) -> String {
    todo!()
}

fn title_from_path(path: &RepoPath) -> String {
    todo!()
}

fn title_from_rel(rel: &str) -> String {
    todo!()
}
