//! The `doc_map` layer: information architecture and opaque `.fair` item-to-page/section mapping.
//!
//! For folder-mode documentation deliverables (`path = "../docs"`), `doc_map` seeds and plans a
//! reader-first Markdown file tree (root index + topic pages + natural headings + Mermaid plans)
//! in `plan.json` of the layer's kept folder. `document` owns the resulting opaque `page` ties in
//! `meta/ties.tsv`. For single-file deliverables (`path = "../docs/guide.md"`), `doc_map` settles
//! with no worker (`no_question = true`), letting `document` own single-file prose and free
//! heading ties directly.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use fair_base::{Digest, PartKey, RepoEntry, Tier};
use fair_form::Json;
use fair_lang::{Covering, DeliverableOf, DocDiagrams, DocItem, HeadedTarget};
use fair_layer::{
    Accepting, BriefText, Direction, Layer, LayerError, LayerFacts, Offered, Over, PartRead,
    RunsTasks, StepName, Steps, TaskOver, Transform, Transforming, UnitKey, Units, Writing,
};

use crate::links::DocCatalog;
use crate::page::DocTarget;
use crate::plan::{DocPlan, seed_plan, validate_plan};
use crate::target::DocsLayer;

/// Single unit key for a deliverable's documentation plan.
static PLAN_UNIT: UnitKey = fair_base::fixed!(UnitKey, "plan");

/// Deterministic seed transform for `doc_map`.
static SEED_PLAN: SeedPlan = SeedPlan;

/// Precomputed shape for [`DocMap`].
pub(crate) struct DocMapShape {
    target: DocTarget,
    items: Vec<DocItem>,
    diagrams: DocDiagrams,
    catalog: DocCatalog,
    structural_digest: Digest,
    seeded_plan: Option<DocPlan>,
    /// Whether the document layer's check says why the folder can have no plan.
    refused: bool,
}

impl DocMapShape {
    fn of(
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocMapShape, LayerError> {
        todo!()
    }

    /// The shape of a deliverable with no folder plan: a single file, or a folder `refused` one.
    fn unplanned(target: DocTarget, refused: bool) -> DocMapShape {
        todo!()
    }
}

/// Information architecture layer for multi-page folder documentation deliverables.
pub(crate) struct DocMap {
    facts: LayerFacts,
}

impl DocMap {
    /// Creates `doc_map`, which plans folder-mode documentation layouts in `plan.json`.
    pub(crate) fn new() -> DocMap {
        todo!()
    }
}

struct SeedPlan;

impl Transform<DocMapShape> for SeedPlan {
    fn name(&self) -> StepName {
        todo!()
    }

    fn run(
        &self,
        task: &TaskOver<'_, DocMapShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

impl Layer for DocMap {
    type Shape = DocMapShape;
    type Form = HeadedTarget;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocMapShape, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, shape: &DocMapShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, DocMapShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, DocMapShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        task: &TaskOver<'_, DocMapShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<DocMapShape>> {
        todo!()
    }
}

impl RunsTasks<DocMapShape> for DocMap {
    fn no_question(&self, task: &TaskOver<'_, DocMapShape>) -> Result<bool, LayerError> {
        todo!()
    }
}
