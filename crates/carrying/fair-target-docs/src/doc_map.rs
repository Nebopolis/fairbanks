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
    refusal: Option<fair_lang::FindingWords>,
}

impl DocMapShape {
    fn of(
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocMapShape, LayerError> {
        let target = DocTarget::of(over, own.ships());
        if !target.is_folder() {
            return Ok(DocMapShape {
                target,
                items: Vec::new(),
                diagrams: DocDiagrams::default(),
                catalog: DocCatalog::default(),
                structural_digest: Digest::of(b"single-file"),
                seeded_plan: None,
                refusal: None,
            });
        }
        let items = match over.design().covered_items(
            own.covered(),
            &target.config().exclude,
            &over.notes(),
        ) {
            Ok(items) => items,
            Err(why) => {
                return Ok(DocMapShape {
                    target,
                    items: Vec::new(),
                    diagrams: DocDiagrams::default(),
                    catalog: DocCatalog::default(),
                    structural_digest: Digest::of(b"refused"),
                    seeded_plan: None,
                    refusal: Some(fair_base::OwnWords::words(&why)),
                });
            }
        };
        let item_keys: BTreeSet<_> = items.iter().map(|i| i.key).collect();
        let diagrams = over.design().doc_diagrams(&item_keys);
        let catalog = DocCatalog::of(over)?;
        let existing_ties = over.pages()?;
        let existing_plan = DocPlan::read(over.files(), target.plan_path())?;
        let seeded = existing_plan.unwrap_or_else(|| {
            seed_plan(
                &target,
                &items,
                &diagrams,
                &catalog,
                &existing_ties,
                own.covered().parts(),
            )
        });

        // Structural staleness keys ONLY on item identity/kind/config/indexed deliverables,
        // NOT on item bodies or constant values, so body edits skip re-planning.
        let mut sig = target.config().digest_key();
        for item in &items {
            let _ = writeln!(
                sig,
                "{}\t{}\t{}\t{}",
                item.key,
                item.label,
                item.kind.name(),
                item.group_hint.as_deref().unwrap_or("")
            );
        }
        for page in catalog.indexed_pages(
            target.key(),
            &target.config().indexes,
            target.config().kind.is_hub(),
        ) {
            let _ = writeln!(sig, "sib\t{}\t{}", page.deliverable, page.path);
        }

        Ok(DocMapShape {
            target,
            items,
            diagrams,
            catalog,
            structural_digest: Digest::of(sig.as_bytes()),
            seeded_plan: Some(seeded),
            refusal: None,
        })
    }
}

/// Information architecture layer for multi-page folder documentation deliverables.
pub(crate) struct DocMap {
    facts: LayerFacts,
}

impl DocMap {
    /// Creates `doc_map`, which plans folder-mode documentation layouts in `plan.json`.
    pub(crate) fn new() -> DocMap {
        let mut facts = LayerFacts::new(DocsLayer::DocMap.name());
        facts.tier = Some(Tier::STANDARD);
        DocMap { facts }
    }
}

struct SeedPlan;

impl Transform<DocMapShape> for SeedPlan {
    fn name(&self) -> StepName {
        fair_base::fixed!(StepName, "seed-doc-plan")
    }

    fn run(
        &self,
        task: &TaskOver<'_, DocMapShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        let shape = task.shape();
        if let Some(plan) = &shape.seeded_plan {
            out.write(shape.target.plan_path().clone(), &Json(plan.clone()))?;
        }
        Ok(())
    }
}

impl Layer for DocMap {
    type Shape = DocMapShape;
    type Form = HeadedTarget;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocMapShape, LayerError> {
        DocMapShape::of(over, own)
    }

    fn units(&self, _: &Over<'_>, shape: &DocMapShape, units: &mut Units) {
        if !shape.target.is_folder() || shape.refusal.is_some() {
            return;
        }
        let unit = units.unit(PLAN_UNIT.clone());
        unit.read(PartKey::Section(shape.target.key()), PartRead::Content)
            .write(RepoEntry::File(shape.target.plan_path().clone()))
            .stale_on(&shape.structural_digest);
    }

    fn steps(&self, direction: Direction) -> Steps<'_, DocMapShape> {
        match direction {
            Direction::Carry => Steps::transform(&SEED_PLAN).then_judgement(),
            Direction::Import | Direction::Back | Direction::Finish => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, DocMapShape>) -> Result<BriefText, LayerError> {
        let shape = task.shape();
        let target = &shape.target;
        let config = target.config();
        let mut body = format!(
            "Plan the reader-first Markdown documentation tree for folder `{}` by editing `{}`.\n\n",
            target.folder().map_or("", fair_base::RepoDir::path_text),
            target.plan_path(),
        );
        if !config.about.is_empty() {
            let _ = writeln!(body, "Audience and purpose: {}", config.about);
        }
        let _ = writeln!(
            body,
            "Genre: `{}` — {}",
            config.kind.as_str(),
            config.kind.guidance()
        );
        let _ = writeln!(
            body,
            "Coverage mode: `{}` (`complete` requires every covered item below to appear in at least one section; `selective` documents a focused subset while tying every section back to real `.fair` items).",
            config.coverage.as_str()
        );
        let _ = writeln!(
            body,
            "Root index page: `{}` (must have `\"is_index\": true`).\n",
            config.index_name
        );
        body.push_str(
            "Organization rules:\n\
            - Organize pages and `##` headings for a human reader on GitHub, NOT by raw `.fair` section or file names.\n\
            - Never use raw `.fair` identifiers (such as `r_list_bounded` or `next_item`) as page titles or section headings; write natural prose titles.\n\
            - Group closely related records, enums, functions, machines, and rules into coherent topic pages and sections.\n\
            - Every section must list the exact 8-character `.fair` item keys it documents in `items` (multiple items per section and overlapping items across pages are encouraged where helpful).\n\
            - Attach planned `diagrams` (`state`, `flowchart`, `sequence`, or `structure`) only where a Mermaid visual clarifies a state machine, architecture boundary, or data model.\n\
            - Keep existing filenames and human headings when updating an established plan unless restructuring clearly improves navigation.\n\n",
        );

        body.push_str("Covered `.fair` items:\n");
        for item in &shape.items {
            let hint = item
                .group_hint
                .as_deref()
                .map_or(String::new(), |h| format!(" [hint: {h}]"));
            let _ = writeln!(
                body,
                "- `{}` (`{}` | `{}`){hint}",
                item.key,
                item.label,
                item.kind.name()
            );
        }
        if !shape.diagrams.machines.is_empty() {
            body.push_str("\nState machines available for `stateDiagram-v2`:\n");
            for m in &shape.diagrams.machines {
                let _ = writeln!(
                    body,
                    "- `{}` (`{}`: {} states, {} transitions)",
                    m.key,
                    m.spec.name,
                    m.spec.states.len(),
                    m.spec.transitions.len()
                );
            }
        }
        let siblings = shape.catalog.siblings(target.key());
        if !siblings.is_empty() {
            body.push_str("\nSibling documentation pages in this repository:\n");
            for sib in siblings {
                let _ = writeln!(
                    body,
                    "- `{}` (deliverable `{}`): {}",
                    sib.path, sib.deliverable, sib.about
                );
            }
        }
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&body));
        Ok(brief)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, DocMapShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !task.facts().direction.is_carry() {
            return Ok(());
        }
        let shape = task.shape();
        let plan_path = shape.target.plan_path();
        let plan = match DocPlan::read(offered.files(), plan_path) {
            Ok(Some(plan)) => plan,
            Ok(None) => {
                out.refuse(fair_base::CitedText::from(&format!(
                    "{plan_path} is missing; write a valid JSON documentation plan"
                )));
                return Ok(());
            }
            Err(why) => {
                out.refuse(fair_base::CitedText::from(&format!(
                    "{plan_path} is not valid DocPlan JSON: {why}"
                )));
                return Ok(());
            }
        };
        for problem in validate_plan(task.over(), &shape.target, &shape.items, &plan) {
            out.refuse(fair_base::CitedText::from(&problem));
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<DocMapShape>> {
        Some(self)
    }
}

impl RunsTasks<DocMapShape> for DocMap {
    fn no_question(&self, task: &TaskOver<'_, DocMapShape>) -> Result<bool, LayerError> {
        Ok(!task.shape().target.is_folder())
    }
}
