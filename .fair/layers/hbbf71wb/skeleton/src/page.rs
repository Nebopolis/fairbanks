//! Unified documentation target configuration, opaque tie places (`DocPlace`), and Markdown text I/O.

use std::collections::BTreeSet;

use fair_base::{Cell, Files, FilesAs as _, InDeliverable, NodeKey, PartKey, RepoDir, RepoPath};
use fair_lang::{Deliverable, HeadedPath};
use fair_layer::{LayerError, Over};

use crate::target::{
    ABOUT, COVERAGE, DIAGRAMS, DocsLayer, EXCLUDE, FINDINGS, INDEX, INDEXES, KIND, POLISH,
};

/// The outline file in the document layer's kept folder (`.fair/docs/KEY/document/outline.md`).
static OUTLINE: RepoPath = fair_base::fixed!(RepoPath, "outline.md");
/// The structured plan file in the `doc_map` layer's kept folder.
static PLAN: RepoPath = fair_base::fixed!(RepoPath, "plan.json");
/// Default index filename for folder-mode deliverables (GitHub auto-renders `README.md`).
static DEFAULT_INDEX: RepoPath = fair_base::fixed!(RepoPath, "README.md");

/// Reader-facing genre of a documentation deliverable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DocKind {
    /// Task-oriented explanation and usage guide.
    Guide,
    /// Exhaustive factual reference (types, operations, CLI flags, constants).
    Reference,
    /// System architecture, state machines, component interactions, and invariants.
    Architecture,
    /// Step-by-step walkthrough for a newcomer.
    Tutorial,
    /// High-level entry point summarizing the project and linking to deeper docs.
    Overview,
    /// Navigation hub indexing sibling or child pages.
    Index,
}

impl DocKind {
    /// Reads the configured kind from `deliverable`, defaulting to [`DocKind::Guide`].
    pub(crate) fn of(deliverable: &Deliverable) -> DocKind {
        todo!()
    }

    /// Lowercase word spelling used in plans, digests, and briefs.
    pub(crate) const fn as_str(self) -> &'static str {
        todo!()
    }

    /// Whether this kind acts as a hub/index that orders after sibling docs it indexes.
    pub(crate) const fn is_hub(self) -> bool {
        todo!()
    }

    /// Brief guidance explaining the tone and structure expected for this genre.
    pub(crate) const fn guidance(self) -> &'static str {
        todo!()
    }
}

/// How completely a documentation deliverable must cover its selected `.fair` items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DocCoverage {
    /// Every covered `.fair` item (after `exclude` and `reach`) must be tied into at least one section.
    Complete,
    /// A curated subset of covered items may be documented; every section still ties back to `.fair` items.
    Selective,
}

impl DocCoverage {
    /// Reads coverage mode from `deliverable`, defaulting to [`DocCoverage::Complete`].
    pub(crate) fn of(deliverable: &Deliverable) -> DocCoverage {
        todo!()
    }

    /// Lowercase word spelling.
    pub(crate) const fn as_str(self) -> &'static str {
        todo!()
    }
}

/// Whether Mermaid diagram scaffolding and guidance are enabled for a deliverable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DocDiagramsMode {
    /// Include Mermaid scaffolds and encourage diagrams where they clarify the prose.
    Auto,
    /// Omit Mermaid diagram scaffolds and do not add diagrams.
    None,
}

impl DocDiagramsMode {
    /// Reads diagram mode from `deliverable`.
    pub(crate) fn of(deliverable: &Deliverable) -> DocDiagramsMode {
        todo!()
    }

    /// Lowercase word spelling.
    pub(crate) const fn as_str(self) -> &'static str {
        todo!()
    }
}

/// All configuration fields read from a unified `deliver.page` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DocConfig {
    /// Audience and purpose (`about`).
    pub(crate) about: String,
    /// Document genre (`kind`).
    pub(crate) kind: DocKind,
    /// Item coverage completeness (`coverage`).
    pub(crate) coverage: DocCoverage,
    /// Index filename inside a folder deliverable (`index`, default `README.md`).
    pub(crate) index_name: RepoPath,
    /// What the deliverable gives as `index` where that names no Markdown file inside a folder.
    pub(crate) index_refused: Option<String>,
    /// Sibling deliverables explicitly indexed (`indexes`).
    pub(crate) indexes: BTreeSet<PartKey>,
    /// Covered items, sections, or folders excluded (`exclude`).
    pub(crate) exclude: BTreeSet<PartKey>,
    /// Mermaid diagram behavior (`diagrams`).
    pub(crate) diagrams: DocDiagramsMode,
    /// Whether automatic post-generation editorial polish (`Audits`) runs (`polish`).
    pub(crate) polish: bool,
    /// Check codes whose findings on covered nodes appear in prose (`findings`).
    pub(crate) findings: BTreeSet<fair_lang::CheckCode>,
}

/// The path `rel` gives, where it names a Markdown file inside a folder.
fn markdown_inside(rel: &str) -> Option<RepoPath> {
    todo!()
}

impl DocConfig {
    /// Reads all configuration fields from `deliverable`.
    pub(crate) fn of(deliverable: &Deliverable) -> DocConfig {
        todo!()
    }

    /// Canonical summary string hashed into staleness digests so config changes re-plan.
    pub(crate) fn digest_key(&self) -> String {
        todo!()
    }
}

/// Whether a docs deliverable ships one Markdown file or a folder of Markdown files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DocOutput {
    /// One standalone Markdown file (for example `README.md` or `docs/guide.md`).
    File(RepoPath),
    /// A folder of Markdown files anchored by `index` (for example `docs/` + `docs/README.md`).
    Folder {
        /// Repository folder containing the generated Markdown files.
        dir: RepoDir,
        /// Full repository path of the root index file (such as `docs/README.md`).
        index: RepoPath,
    },
}

/// A unified docs deliverable: its key, output target, configuration, and kept artifact paths.
#[derive(Clone, Debug)]
pub(crate) struct DocTarget {
    key: NodeKey,
    output: DocOutput,
    config: DocConfig,
    plan_path: RepoPath,
    outline_path: RepoPath,
}

impl DocTarget {
    /// Constructs a [`DocTarget`] from `over` and its typed `ships` path.
    pub(crate) fn of(over: &Over<'_>, ships: &HeadedPath) -> DocTarget {
        todo!()
    }

    /// Deliverable node key.
    pub(crate) const fn key(&self) -> NodeKey {
        todo!()
    }

    /// Output file or folder.
    pub(crate) const fn output(&self) -> &DocOutput {
        todo!()
    }

    /// Whether this deliverable ships a multi-page folder.
    pub(crate) const fn is_folder(&self) -> bool {
        todo!()
    }

    /// Why the deliverable's folder can hold no plan: its `index` names no Markdown file inside it, which every plan must hold.
    pub(crate) fn index_refusal(&self) -> Option<fair_lang::FindingWords> {
        todo!()
    }

    /// Primary file path: the file itself in single-file mode, or the root index in folder mode.
    pub(crate) const fn primary_file(&self) -> &RepoPath {
        todo!()
    }

    /// Folder directory when in folder mode.
    pub(crate) const fn folder(&self) -> Option<&RepoDir> {
        todo!()
    }

    /// Deliverable configuration.
    pub(crate) const fn config(&self) -> &DocConfig {
        todo!()
    }

    /// Path of the structured doc plan (`.fair/docs/KEY/doc_map/plan.json`).
    pub(crate) const fn plan_path(&self) -> &RepoPath {
        todo!()
    }

    /// Path of the generated outline (`.fair/docs/KEY/document/outline.md`).
    pub(crate) const fn outline_path(&self) -> &RepoPath {
        todo!()
    }

    /// Resolves a plan-relative file string (`rel`) to its repository path.
    ///
    /// In single-file mode, returns the single file path when `rel` matches the file path or
    /// its filename. In folder mode, parses `rel` as a relative `.md` path under the folder.
    pub(crate) fn resolve_page(&self, rel: &str) -> Option<RepoPath> {
        todo!()
    }

    /// Returns the relative path inside the folder (or the file's full path in single-file mode)
    /// when `path` belongs to this deliverable's Markdown outputs.
    pub(crate) fn own_markdown_rel(&self, path: &RepoPath) -> Option<String> {
        todo!()
    }

    /// Whether `path` is a Markdown file owned by this deliverable.
    pub(crate) fn owns_markdown(&self, path: &RepoPath) -> bool {
        todo!()
    }
}

/// Opaque tie target stored in `meta/ties.tsv`'s `page` cell: one owner that formats and parses
/// both single-file (`Heading`) and folder (`rel/file.md#Heading`) places.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DocPlace {
    /// A section heading in a single-file deliverable.
    Heading(Cell),
    /// A relative Markdown file and section heading in a folder deliverable.
    FileHeading {
        /// Relative `.md` file path inside the deliverable folder.
        file: InDeliverable,
        /// Heading text inside that file.
        heading: Cell,
    },
}

impl DocPlace {
    /// Builds a [`DocPlace`] for `target`, given a page-relative path string and heading text.
    pub(crate) fn for_target(target: &DocTarget, rel: &str, heading: &str) -> Option<DocPlace> {
        todo!()
    }

    /// Parses an opaque `page` tie `Cell` according to whether `is_folder` holds.
    pub(crate) fn parse(cell: &Cell, is_folder: bool) -> Option<DocPlace> {
        todo!()
    }

    /// Encodes this place into an opaque `Cell` for `meta/ties.tsv`.
    pub(crate) fn to_cell(&self) -> Option<Cell> {
        todo!()
    }

    /// Returns the heading cell.
    pub(crate) const fn heading(&self) -> &Cell {
        todo!()
    }
}

/// The text of a Markdown page or outline as the tree holds it, the target's one read and print.
pub(crate) struct PageText(pub(crate) String);

impl fair_form::Format for PageText {
    type Fault = LayerError;

    fn read(raw: fair_form::Raw<'_>) -> Result<PageText, LayerError> {
        todo!()
    }
}

impl fair_form::Print for PageText {
    fn print(&self, out: &mut fair_form::Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

/// Reads the UTF-8 text of the Markdown file at `path` of `files`; `None` when absent.
pub(crate) fn page_text(files: &dyn Files, path: &RepoPath) -> Result<Option<String>, LayerError> {
    todo!()
}

/// Lists all existing `.md` files belonging to `target` in `files`, in deterministic sorted order.
pub(crate) fn existing_markdown_files(
    files: &dyn Files,
    target: &DocTarget,
) -> Result<Vec<RepoPath>, LayerError> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_place_round_trips_single_and_folder_cells() {
        todo!()
    }
}
