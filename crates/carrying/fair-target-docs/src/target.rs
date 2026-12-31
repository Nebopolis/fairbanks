//! Target registration and unified `deliver.page` deliverable declaration.

use fair_base::{Codes, Name};
use fair_lang::{
    Covering, Extension, FieldType, HeadedTarget, KindDecl, KindField, KindName, LayerName,
};
use fair_layer::engine::LayerOf;
use fair_layer::{AnyKind, Target, TargetKind};

use crate::doc_map::DocMap;
use crate::document::{DOC_BEHIND, DOC_UNCOVERED, Document};

/// Findings stated by the docs target's `page` kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "docs")]
pub(crate) enum DocsFinding {
    /// A deliverable covers a part the design does not hold.
    #[codes(code = "covers", severity = Error)]
    Covers,
    /// A folder's `index` names no Markdown file inside it, so no plan of the folder is valid.
    #[codes(code = "index", severity = Error)]
    Index,
    /// A Markdown file contains a broken internal `#anchor` or relative cross-page/file link.
    #[codes(code = "link", severity = Error)]
    Link,
    /// A Markdown file contains a malformed Mermaid diagram block.
    #[codes(code = "diagram", severity = Error)]
    Diagram,
}

/// The layers of the docs target's unified `page` kind, in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DocsLayer {
    /// Plans folder-mode page trees, indexes, headings, and opaque item-level ties.
    DocMap,
    /// Drafts, validates, polishes (`Audits`), and carries back Markdown docs.
    Document,
}

impl DocsLayer {
    /// Every layer of the `page` kind, in execution order.
    pub(crate) const ALL: [DocsLayer; 2] = [DocsLayer::DocMap, DocsLayer::Document];

    /// Its layer name.
    pub(crate) const fn name(self) -> LayerName {
        match self {
            DocsLayer::DocMap => fair_base::fixed!(LayerName, "doc_map"),
            DocsLayer::Document => fair_base::fixed!(LayerName, "document"),
        }
    }

    /// Its boxed layer implementation.
    pub(crate) fn into_layer(self) -> Box<dyn LayerOf<HeadedTarget, Covering>> {
        match self {
            DocsLayer::DocMap => Box::new(DocMap::new()),
            DocsLayer::Document => Box::new(Document::new()),
        }
    }
}

/// Supported documentation genres exposed by the synthesized `deliver.doc_kind` enum.
const DOC_KINDS: &[Name] = &[
    fair_base::fixed!(Name, "guide"),
    fair_base::fixed!(Name, "reference"),
    fair_base::fixed!(Name, "architecture"),
    fair_base::fixed!(Name, "tutorial"),
    fair_base::fixed!(Name, "overview"),
    fair_base::fixed!(Name, "index"),
    fair_base::fixed!(Name, "summary"),
];

/// Supported coverage modes exposed by the synthesized `deliver.doc_coverage` enum.
const DOC_COVERAGES: &[Name] = &[
    fair_base::fixed!(Name, "complete"),
    fair_base::fixed!(Name, "selective"),
];

/// Supported Mermaid diagram modes exposed by the synthesized `deliver.doc_diagrams` enum.
const DOC_DIAGRAMS: &[Name] = &[
    fair_base::fixed!(Name, "auto"),
    fair_base::fixed!(Name, "none"),
];

/// Audience and purpose of the documentation deliverable.
pub(crate) static ABOUT: KindField = KindField {
    name: fair_base::fixed!(Name, "about"),
    ty: FieldType::text(),
    about: "a short statement of whom the documentation is for and what it covers",
};

/// Reader-facing genre (`guide`, `reference`, `architecture`, `tutorial`, `overview`, `index`, `summary`).
pub(crate) static KIND: KindField = KindField {
    name: fair_base::fixed!(Name, "kind"),
    ty: FieldType::choice(
        fair_base::fixed!(Name, "doc_kind"),
        DOC_KINDS,
        fair_base::fixed!(Name, "guide"),
    ),
    about: "the documentation genre guiding tone, structure, and index ordering",
};

/// Completeness rule (`complete` maps every covered item; `selective` documents a focused subset).
pub(crate) static COVERAGE: KindField = KindField {
    name: fair_base::fixed!(Name, "coverage"),
    ty: FieldType::choice(
        fair_base::fixed!(Name, "doc_coverage"),
        DOC_COVERAGES,
        fair_base::fixed!(Name, "complete"),
    ),
    about: "whether every covered design item must appear (`complete`) or a curated subset (`selective`)",
};

/// Root index filename for folder-mode documentation deliverables (defaults to `README.md`).
pub(crate) static INDEX: KindField = KindField {
    name: fair_base::fixed!(Name, "index"),
    ty: FieldType::text(),
    about: "the root index filename for a folder docs deliverable (defaults to README.md)",
};

/// Sibling documentation deliverables indexed by this page or folder.
pub(crate) static INDEXES: KindField = KindField {
    name: fair_base::fixed!(Name, "indexes"),
    ty: FieldType::names(),
    about: "sibling documentation deliverables indexed by this page or folder",
};

/// Covered items, sections, or folders excluded from this documentation deliverable.
pub(crate) static EXCLUDE: KindField = KindField {
    name: fair_base::fixed!(Name, "exclude"),
    ty: FieldType::names(),
    about: "design items, sections, or folders excluded from this documentation deliverable",
};

/// Mermaid diagram generation and guidance mode (`auto` or `none`).
pub(crate) static DIAGRAMS: KindField = KindField {
    name: fair_base::fixed!(Name, "diagrams"),
    ty: FieldType::choice(
        fair_base::fixed!(Name, "doc_diagrams"),
        DOC_DIAGRAMS,
        fair_base::fixed!(Name, "auto"),
    ),
    about: "whether Mermaid diagram scaffolds and visual diagrams are enabled (`auto` or `none`)",
};

/// Whether post-generation adversarial editorial polish (`Audits`) runs automatically.
pub(crate) static POLISH: KindField = KindField {
    name: fair_base::fixed!(Name, "polish"),
    ty: FieldType::bool(true),
    about: "run post-generation editorial critic and whole-document consolidation polish",
};

/// Check kinds and codes whose findings on covered nodes appear in prose.
pub(crate) static FINDINGS: KindField = KindField {
    name: fair_base::fixed!(Name, "findings"),
    ty: FieldType::checks(),
    about: "the check kinds and codes whose findings on the nodes it covers the page shows",
};

/// The unified documentation deliverable: one Markdown file or a folder of Markdown files.
static PAGE: KindDecl<HeadedTarget, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "page"),
    about: "a Markdown file or multi-page Markdown folder written from the covered design items, with opaque item ties, cross-references, Mermaid diagrams, and post-generation polish",
    fields: &[
        &ABOUT, &KIND, &COVERAGE, &INDEX, &INDEXES, &EXCLUDE, &DIAGRAMS, &POLISH, &FINDINGS,
    ],
    scope: Covering,
    form: HeadedTarget {
        extensions: &[fair_base::fixed!(Extension, "md")],
    },
    codes: DocsFinding::DECLARED,
};

/// The docs target, whose unified configurable kind is `page`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Docs;

impl Target for Docs {
    fn kinds(&self) -> Vec<AnyKind> {
        vec![
            TargetKind {
                decl: &PAGE,
                layers: DocsLayer::ALL
                    .into_iter()
                    .map(DocsLayer::into_layer)
                    .collect(),
                rows: vec![&DOC_BEHIND, &DOC_UNCOVERED],
                indexer: None,
                kept: fair_base::fixed!(Name, "docs"),
            }
            .into_any(),
        ]
    }
}
