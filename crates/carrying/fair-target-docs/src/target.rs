use fair_base::{Codes, Name};
use fair_lang::{
    Covering, Extension, FieldType, HeadedFile, KindDecl, KindField, KindName, LayerName,
};
use fair_layer::engine::LayerOf;
use fair_layer::{AnyKind, Target, TargetKind};

use crate::document::{DOC_BEHIND, DOC_UNCOVERED, Document};

/// The findings the docs target's `page` kind states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "docs")]
pub(crate) enum DocsFinding {
    /// A page that covers a part the design does not hold.
    #[codes(code = "covers", severity = Error)]
    Covers,
}

/// The layers of the docs target's `page` kind, in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum DocsLayer {
    /// The document layer, which carries a page's sections and outline.
    Document,
}

impl DocsLayer {
    /// Every layer of the `page` kind, in the order they run.
    pub(crate) const ALL: [DocsLayer; 1] = [DocsLayer::Document];

    /// Its layer name.
    pub(crate) const fn name(self) -> LayerName {
        match self {
            DocsLayer::Document => fair_base::fixed!(LayerName, "document"),
        }
    }

    /// Its layer value.
    pub(crate) fn into_layer(self) -> Box<dyn LayerOf<HeadedFile, Covering>> {
        match self {
            DocsLayer::Document => Box::new(Document::new()),
        }
    }
}

/// The page's `about` field: a short statement of whom the page is for and what it covers.
pub(crate) static ABOUT: KindField = KindField {
    name: fair_base::fixed!(Name, "about"),
    ty: FieldType::text(),
    about: "a short statement of whom the page is for and what it covers",
};

/// The page's `findings` field: the check kinds and codes whose findings on the nodes it covers the page shows.
pub(crate) static FINDINGS: KindField = KindField {
    name: fair_base::fixed!(Name, "findings"),
    ty: FieldType::checks(),
    about: "the check kinds and codes whose findings on the nodes it covers the page shows",
};

/// The page: a Markdown page written from the parts it covers.
static PAGE: KindDecl<HeadedFile, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "page"),
    about: "a Markdown page at its path, written from the parts of the design it covers",
    fields: &[&ABOUT, &FINDINGS],
    scope: Covering,
    form: HeadedFile {
        extensions: &[fair_base::fixed!(Extension, "md")],
    },
    codes: DocsFinding::DECLARED,
};

/// The docs target, whose one kind is `page`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Docs;

impl Target for Docs {
    /// `page`: covering, ties place nodes in its sections by their headings, with fields `about` and `findings`, its path one Markdown file, its one layer `document`, and its rows `doc-behind` and `doc-uncovered`. It keeps each page's outline in its layer's part, `.fair/docs/KEY/document/`. This is the one declaration of `page`.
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
