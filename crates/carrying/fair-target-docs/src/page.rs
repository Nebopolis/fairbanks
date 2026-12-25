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
        match deliverable
            .choice(&KIND)
            .as_ref()
            .map(fair_base::Name::as_str)
        {
            Some("reference") => DocKind::Reference,
            Some("architecture") => DocKind::Architecture,
            Some("tutorial") => DocKind::Tutorial,
            Some("overview") => DocKind::Overview,
            Some("index") => DocKind::Index,
            _ => DocKind::Guide,
        }
    }

    /// Lowercase word spelling used in plans, digests, and briefs.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            DocKind::Guide => "guide",
            DocKind::Reference => "reference",
            DocKind::Architecture => "architecture",
            DocKind::Tutorial => "tutorial",
            DocKind::Overview => "overview",
            DocKind::Index => "index",
        }
    }

    /// Whether this kind acts as a hub/index that orders after sibling docs it indexes.
    pub(crate) const fn is_hub(self) -> bool {
        matches!(self, DocKind::Overview | DocKind::Index)
    }

    /// Brief guidance explaining the tone and structure expected for this genre.
    pub(crate) const fn guidance(self) -> &'static str {
        match self {
            DocKind::Guide => {
                "Write a practical developer guide: lead with what the reader can accomplish, explain concepts in the order a user meets them, and show concrete examples before edge cases."
            }
            DocKind::Reference => {
                "Write crisp, scannable reference documentation: organize logically by capability, use clean Markdown tables for fields, options, states, and constants, and state contracts without fluff."
            }
            DocKind::Architecture => {
                "Write an architecture document: lead with the mental model and boundaries, illustrate state machines and component flows with Mermaid diagrams, and explain key invariants and failure modes."
            }
            DocKind::Tutorial => {
                "Write a hands-on tutorial: walk the reader step by step from a clean start to a working result, introducing concepts only as each step needs them."
            }
            DocKind::Overview => {
                "Write a clear entry-point overview: state what the project does in the first paragraph, show the high-level picture (with a diagram when helpful), and route readers via links to deeper guides and references."
            }
            DocKind::Index => {
                "Write a concise documentation index: group linked pages by reader goal with a one-sentence description of each page and its key topics, avoiding duplicating prose that lives on the linked pages."
            }
        }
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
        match deliverable
            .choice(&COVERAGE)
            .as_ref()
            .map(fair_base::Name::as_str)
        {
            Some("selective") => DocCoverage::Selective,
            _ => DocCoverage::Complete,
        }
    }

    /// Lowercase word spelling.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            DocCoverage::Complete => "complete",
            DocCoverage::Selective => "selective",
        }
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
        match deliverable
            .choice(&DIAGRAMS)
            .as_ref()
            .map(fair_base::Name::as_str)
        {
            Some("none") => DocDiagramsMode::None,
            _ => DocDiagramsMode::Auto,
        }
    }

    /// Lowercase word spelling.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            DocDiagramsMode::Auto => "auto",
            DocDiagramsMode::None => "none",
        }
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
    if rel.is_empty() || rel.starts_with('/') || rel.contains("..") {
        return None;
    }
    let path = rel.parse::<RepoPath>().ok()?;
    let markdown = path.extension()?.eq_ignore_ascii_case("md");
    markdown.then_some(path)
}

impl DocConfig {
    /// Reads all configuration fields from `deliverable`.
    pub(crate) fn of(deliverable: &Deliverable) -> DocConfig {
        let raw_index = deliverable.text(&INDEX).trim();
        let named = markdown_inside(raw_index);
        let index_refused =
            (named.is_none() && !raw_index.is_empty()).then(|| raw_index.to_owned());
        let index_name = named.unwrap_or_else(|| DEFAULT_INDEX.clone());
        DocConfig {
            about: deliverable.text(&ABOUT).trim().to_owned(),
            kind: DocKind::of(deliverable),
            coverage: DocCoverage::of(deliverable),
            index_name,
            index_refused,
            indexes: deliverable.names(&INDEXES),
            exclude: deliverable.names(&EXCLUDE),
            diagrams: DocDiagramsMode::of(deliverable),
            polish: deliverable.truth(&POLISH),
            findings: deliverable.checks(&FINDINGS),
        }
    }

    /// Canonical summary string hashed into staleness digests so config changes re-plan.
    pub(crate) fn digest_key(&self) -> String {
        let mut out = format!(
            "about={}\nkind={}\ncoverage={}\nindex={}\ndiagrams={}\npolish={}\n",
            self.about,
            self.kind.as_str(),
            self.coverage.as_str(),
            self.index_name,
            self.diagrams.as_str(),
            self.polish,
        );
        for part in &self.indexes {
            out.push_str("idx=");
            out.push_str(&part.to_string());
            out.push('\n');
        }
        for part in &self.exclude {
            out.push_str("ex=");
            out.push_str(&part.to_string());
            out.push('\n');
        }
        for code in &self.findings {
            out.push_str("find=");
            out.push_str(&code.to_string());
            out.push('\n');
        }
        out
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
        let deliverable = over.deliverable();
        let config = DocConfig::of(deliverable);
        let output = match ships {
            HeadedPath::File(file) => DocOutput::File(file.clone()),
            HeadedPath::Folder(dir) => DocOutput::Folder {
                dir: dir.clone(),
                index: dir.join(&config.index_name),
            },
        };
        let plan_path = over.kept_of(&DocsLayer::DocMap.name()).join(&PLAN);
        let doc_kept = over.kept_of(&DocsLayer::Document.name());
        let outline_path = doc_kept.join(&OUTLINE);
        DocTarget {
            key: deliverable.key,
            output,
            config,
            plan_path,
            outline_path,
        }
    }

    /// Deliverable node key.
    pub(crate) const fn key(&self) -> NodeKey {
        self.key
    }

    /// Output file or folder.
    pub(crate) const fn output(&self) -> &DocOutput {
        &self.output
    }

    /// Whether this deliverable ships a multi-page folder.
    pub(crate) const fn is_folder(&self) -> bool {
        matches!(self.output, DocOutput::Folder { .. })
    }

    /// Why the deliverable's folder can hold no plan: its `index` names no Markdown file inside it, which every plan must hold.
    pub(crate) fn index_refusal(&self) -> Option<fair_lang::FindingWords> {
        let named = self
            .config
            .index_refused
            .as_ref()
            .filter(|_| self.is_folder())?;
        Some(fair_base::said!(&format!(
            "`index` is \"{named}\", which names no Markdown file inside the folder: give a relative path that ends in `.md`"
        )))
    }

    /// Primary file path: the file itself in single-file mode, or the root index in folder mode.
    pub(crate) const fn primary_file(&self) -> &RepoPath {
        match &self.output {
            DocOutput::File(file) => file,
            DocOutput::Folder { index, .. } => index,
        }
    }

    /// Folder directory when in folder mode.
    pub(crate) const fn folder(&self) -> Option<&RepoDir> {
        match &self.output {
            DocOutput::File(_) => None,
            DocOutput::Folder { dir, .. } => Some(dir),
        }
    }

    /// Deliverable configuration.
    pub(crate) const fn config(&self) -> &DocConfig {
        &self.config
    }

    /// Path of the structured doc plan (`.fair/docs/KEY/doc_map/plan.json`).
    pub(crate) const fn plan_path(&self) -> &RepoPath {
        &self.plan_path
    }

    /// Path of the generated outline (`.fair/docs/KEY/document/outline.md`).
    pub(crate) const fn outline_path(&self) -> &RepoPath {
        &self.outline_path
    }

    /// Resolves a plan-relative file string (`rel`) to its repository path.
    ///
    /// In single-file mode, returns the single file path when `rel` matches the file path or
    /// its filename. In folder mode, parses `rel` as a relative `.md` path under the folder.
    pub(crate) fn resolve_page(&self, rel: &str) -> Option<RepoPath> {
        let trimmed = rel.trim();
        match &self.output {
            DocOutput::File(file) => {
                if trimmed == file.as_str()
                    || file
                        .as_str()
                        .rsplit('/')
                        .next()
                        .is_some_and(|base| base == trimmed)
                {
                    Some(file.clone())
                } else {
                    None
                }
            }
            DocOutput::Folder { dir, .. } => {
                let rel_path = markdown_inside(trimmed)?;
                Some(dir.join(&rel_path))
            }
        }
    }

    /// Returns the relative path inside the folder (or the file's full path in single-file mode)
    /// when `path` belongs to this deliverable's Markdown outputs.
    pub(crate) fn own_markdown_rel(&self, path: &RepoPath) -> Option<String> {
        match &self.output {
            DocOutput::File(file) => (path == file).then(|| file.as_str().to_owned()),
            DocOutput::Folder { dir, .. } => {
                let rel = dir.holds(path)?;
                let ext = path.extension()?;
                ext.eq_ignore_ascii_case("md")
                    .then(|| rel.as_str().to_owned())
            }
        }
    }

    /// Whether `path` is a Markdown file owned by this deliverable.
    pub(crate) fn owns_markdown(&self, path: &RepoPath) -> bool {
        self.own_markdown_rel(path).is_some()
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
        let heading = heading.trim().parse::<Cell>().ok()?;
        if target.is_folder() {
            let file = rel.trim().parse::<InDeliverable>().ok()?;
            Some(DocPlace::FileHeading { file, heading })
        } else {
            Some(DocPlace::Heading(heading))
        }
    }

    /// Parses an opaque `page` tie `Cell` according to whether `is_folder` holds.
    pub(crate) fn parse(cell: &Cell, is_folder: bool) -> Option<DocPlace> {
        let raw = cell.as_str();
        if is_folder {
            let (file_raw, heading_raw) = raw.split_once('#')?;
            let file = file_raw.parse::<InDeliverable>().ok()?;
            let heading = heading_raw.trim().parse::<Cell>().ok()?;
            Some(DocPlace::FileHeading { file, heading })
        } else {
            Some(DocPlace::Heading(cell.clone()))
        }
    }

    /// Encodes this place into an opaque `Cell` for `meta/ties.tsv`.
    pub(crate) fn to_cell(&self) -> Option<Cell> {
        match self {
            DocPlace::Heading(heading) => Some(heading.clone()),
            DocPlace::FileHeading { file, heading } => {
                format!("{file}#{heading}").parse::<Cell>().ok()
            }
        }
    }

    /// Returns the heading cell.
    pub(crate) const fn heading(&self) -> &Cell {
        match self {
            DocPlace::Heading(heading) | DocPlace::FileHeading { heading, .. } => heading,
        }
    }
}

/// The text of a Markdown page or outline as the tree holds it, the target's one read and print.
pub(crate) struct PageText(pub(crate) String);

impl fair_form::Format for PageText {
    type Fault = LayerError;

    fn read(raw: fair_form::Raw<'_>) -> Result<PageText, LayerError> {
        Ok(PageText(raw.text()?.to_owned()))
    }
}

impl fair_form::Print for PageText {
    fn print(&self, out: &mut fair_form::Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

/// Reads the UTF-8 text of the Markdown file at `path` of `files`; `None` when absent.
pub(crate) fn page_text(files: &dyn Files, path: &RepoPath) -> Result<Option<String>, LayerError> {
    Ok((files.read_as::<PageText>(path)?)
        .present()?
        .map(|PageText(text)| text))
}

/// Lists all existing `.md` files belonging to `target` in `files`, in deterministic sorted order.
pub(crate) fn existing_markdown_files(
    files: &dyn Files,
    target: &DocTarget,
) -> Result<Vec<RepoPath>, LayerError> {
    match target.output() {
        DocOutput::File(file) => {
            if files.is_file(file)? {
                Ok(vec![file.clone()])
            } else {
                Ok(Vec::new())
            }
        }
        DocOutput::Folder { dir, .. } => {
            let mut found = Vec::new();
            for path in files.paths(dir)? {
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
                {
                    found.push(path);
                }
            }
            found.sort();
            Ok(found)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_place_round_trips_single_and_folder_cells() {
        let single = DocPlace::Heading("Handling retries".parse().expect("cell"));
        let cell = single.to_cell().expect("cell");
        assert_eq!(DocPlace::parse(&cell, false), Some(single));

        let folder = DocPlace::FileHeading {
            file: fair_base::fixed!(InDeliverable, "concepts/lifecycle.md"),
            heading: "Job states".parse().expect("cell"),
        };
        let cell = folder.to_cell().expect("cell");
        assert_eq!(cell.as_str(), "concepts/lifecycle.md#Job states");
        assert_eq!(DocPlace::parse(&cell, true), Some(folder));
    }
}
