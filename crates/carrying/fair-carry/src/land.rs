use std::collections::{BTreeMap, BTreeSet};

use fair_base::{BlobId, Files, NodeKey, RepoPath, ShortHash};
use fair_lang::Design;
use fair_layer::engine::{
    Batch, EditBlobs, LayerInUse, Made as _, Revision, Stage, StatedUnit as _,
};
use fair_layer::{
    Direction, Found, HandEdit, LandFacts, LandKind, Noted, RowAt, Stands, UnitKey, Writes, Written,
};
use fair_project::{
    Cause, Diff, FileMode, NewMessage, ProjectError, ReadCommit, Repository, Settled, Snapshot,
    TreeFile, ViewCommit,
};
use fair_propagate::{CarryRecord, LayerUnit, Row, Rows, Works, kinds};

use fair_schedule::Plan;

use crate::change::{Change, InSlot, Leaves};
use crate::designing::{DesignRun, RoundCompared};
use crate::error::Carried;
use crate::job::{Build, Built, LandReason, Leaving, Unbuilt};
use crate::slot::Slot;
use crate::state::StateRead;
use crate::trees::{self, Tied, WrittenBy};
use crate::{
    Ask, CarryError, Carrying, Cascade, ChangeId, Engine, SeatId, Standing, StateFound, TiesEdited,
};
use fair_ties::MergeSide;

/// What a land wrote and noted as it built, kept for the record and rows: each file's stage, the units it counts carried and those the change's tasks carried, its rows, the outputs it drops, and the shared files it writes, each as the head it builds on holds it with only the land's own facts added.
struct LandBuilt {
    owners: BTreeMap<RepoPath, Stage>,
    carried: Vec<((Stage, UnitKey), fair_base::Digest)>,
    /// Units counted carried by a layer's `at_land`, resolved again over `landed_works` once the land's works are read.
    at_carried: Vec<(Stage, UnitKey)>,
    tasked: BTreeSet<LayerUnit>,
    noted: Vec<Row>,
    dropped: Vec<RepoPath>,
    /// The carry record at the head, less each stage the land removed.
    record: CarryRecord,
    /// The rows open at the head.
    open: Rows,
    /// The after-land change of the ties table the engine holds back: the state's, until this land applies it, grown by each after-land step this land holds while the person's checkout holds an edit of the table.
    held: Option<TiesEdited>,
}

/// What every deliverable's land input reads alike, in both land steps.
struct LandParts<'a> {
    repository: &'a Repository,
    change: ChangeId,
    kind: LandKind,
    before: &'a Snapshot<'a>,
    input: &'a Snapshot<'a>,
    edits: &'a [fair_layer::HandEdit<'a>],
    stands: &'a Stands,
    shared: &'a dyn Files,
    behind: Option<&'a BTreeSet<LayerUnit>>,
    ties_edited: &'a fair_ties::TiesEdit,
    /// The works of the whole engine over the input, on a limited host.
    whole: Option<&'a Works>,
}

/// One step of a land's build over the tree it builds so far, in the order every land runs them.
#[derive(Clone, Copy)]
enum BuildStep<'l> {
    /// A layer's land step.
    Layer(&'l LayerInUse, LandStep),
    /// The stamps of the rows of the tree the layers' land steps built, by the one rule of a stamp.
    Stamps,
    /// The works over what the land built so far, which the removals and the after-land steps read.
    Works,
    /// The removal of each stage the record holds whose deliverable the design lost.
    Removals,
    /// Each kind's derived files over each of its deliverables.
    Derived,
    /// The check of what the change wrote against the commits that moved the branch under it, and the rows of the must rules a carry back rewrote.
    Checked,
    /// The after-land change of rows the state holds back, applied unless the person's checkout holds an edit of the table.
    Held,
    /// What a carry back carried of the design from the shape of its outputs.
    Carried,
}

/// Which land step a layer runs.
#[derive(Clone, Copy)]
enum LandStep {
    /// `at_land`, before the move check.
    At,
    /// `after_land`, after it; `rows_edited` when the person's checkout holds an edit of the ties table, which holds back the step's change of the table as the engine's state for a later land, and leaves the step's files out with it.
    After { rows_edited: bool },
}

impl LandBuilt {
    /// A land's start on `head`, the commit it builds on: the record and the open rows there, which its own facts are added to, so what landed under the change stays; and `ties_held`, the after-land change the state holds back. The one place a land reads the shared files it writes.
    fn on(
        engine: &Engine,
        head: &Snapshot<'_>,
        ties_held: Option<TiesEdited>,
    ) -> Result<LandBuilt, CarryError> {
        Ok(LandBuilt {
            owners: BTreeMap::new(),
            carried: Vec::new(),
            at_carried: Vec::new(),
            tasked: BTreeSet::new(),
            noted: Vec::new(),
            dropped: Vec::new(),
            record: CarryRecord::at(head, engine.layers())?,
            open: Rows::at(head)?.rows,
            held: ties_held,
        })
    }

    /// `landed`, read as `landed_at`, with `layer`'s land `step` over each deliverable of its kind written over it, every deliverable reading the one project `landed` is and writing into the one change of rows opened over it: its files by its stage, and the layer's change of the ties table applied once; or, held back, the change grown into the held one and the step's files left out, so what lands agrees with the table it lands; none where the step leaves `landed` as it is. `works` gives each stage's work, the first of the pair before the second, and the first is every stage's work the step reads.
    fn step<'r>(
        &mut self,
        parts: &LandParts<'_>,
        layer: &LayerInUse,
        step: LandStep,
        (landed, landed_at): (&Snapshot<'r>, &Revision<'_>),
        works: (&Works, Option<&Works>),
    ) -> Result<Option<Snapshot<'r>>, CarryError> {
        let name = layer.name();
        let failed = |error| CarryError(Carried::Layer(name.clone(), error));
        let before = parts.before.design()?;
        let written: BTreeSet<RepoPath> = trees::since(landed, parts.input)?.into_keys().collect();
        let ties_diff = trees::rows_since(landed, parts.input)?;
        let mut wrote: Vec<(Stage, Writes)> = Vec::new();
        let ((), rows) = trees::open(landed, |rows| {
            for stage_at in landed_at.of_layer(layer) {
                let stage = stage_at.stage().clone();
                let Some(work) = (works.0.get(&stage)).or_else(|| works.1?.get(&stage)) else {
                    continue;
                };
                let tasked = crate::change::in_stage(&self.tasked, &stage);
                let behind = self.behind_of(&stage, work, parts.behind);
                let ours = works.0.paths_of(stage.deliverable);
                let edits = ours.edits(parts.edits);
                let written = ours.paths(&written);
                let leftover = leftover_of(
                    &self.record,
                    &stage,
                    parts.whole.unwrap_or(works.0),
                    parts.input,
                )?;
                let mut facts = LandFacts::made((parts.change, parts.kind, before));
                facts.written = &written;
                facts.edits = &edits;
                facts.stands = parts.stands;
                facts.tasked = &tasked;
                facts.behind = &behind;
                facts.leftover = &leftover;
                facts.shared = Some(parts.shared);
                facts.ties_changed = parts
                    .ties_edited
                    .rows()
                    .chain(ties_diff.rows())
                    .any(|tie| tie.is_of(stage.deliverable));
                let writes = match step {
                    LandStep::At => {
                        let at = stage_at.at_land(&facts, rows).map_err(failed)?;
                        self.take_at(&stage, work, &at)
                    }
                    LandStep::After { .. } => {
                        let after = stage_at.after_land(&facts, rows).map_err(failed)?;
                        self.take_after(&stage, &after)
                    }
                };
                wrote.push((stage, writes));
            }
            Ok(())
        })?;
        if matches!(step, LandStep::After { rows_edited: true }) && !rows.is_empty() {
            let rows = rows.edit(parts.repository)?;
            self.held = Some(match self.held.take() {
                Some(held) => held.grown(parts.repository, &rows)?,
                None => rows,
            });
            return Ok(None);
        }
        wrote.retain(|(_, writes)| !writes.is_empty());
        for (stage, writes) in &wrote {
            for path in writes.keys() {
                self.owners.insert(path.clone(), stage.clone());
            }
        }
        if wrote.is_empty() && rows.is_empty() {
            return Ok(None);
        }
        let writes = (wrote.iter()).map(|(stage, writes)| (WrittenBy::Stage(stage), writes));
        Ok(Some(rows.written(writes)?))
    }

    /// `tree` with each layer's `at_land` over it in turn, each of which reads what those before it wrote.
    fn each_at<'r>(
        &mut self,
        engine: &Engine,
        parts: &LandParts<'_>,
        (mut tree, works): (Snapshot<'r>, &Works),
        found: &Found,
    ) -> Result<Snapshot<'r>, CarryError> {
        let mut layers = engine.layers().in_use().layers().peekable();
        // Each tree is read once, by every layer over it until one writes.
        while layers.peek().is_some() {
            let mut wrote = None;
            {
                let at = engine.read(tree.at()?, found);
                for layer in layers.by_ref() {
                    wrote = self.step(parts, layer, LandStep::At, (&tree, &at), (works, None))?;
                    if wrote.is_some() {
                        break;
                    }
                }
            }
            if let Some(wrote) = wrote {
                tree = wrote;
            }
        }
        Ok(tree)
    }

    /// The inputs each unit of `stage` is carried from, as the land records them so far.
    fn carried_of(&self, stage: &Stage) -> BTreeMap<UnitKey, fair_base::Digest> {
        let mut parts = self.record.parts_of(stage);
        for ((of, unit), digest) in &self.carried {
            if of == stage {
                parts.insert(unit.clone(), *digest);
            }
        }
        parts
    }

    /// The units of `stage` a cascade moves the design past: each of `work` not carried at its present inputs, as the land records them so far, that was not stale at the cascade's base, `stale_at_base`; none for any other change.
    fn behind_of(
        &self,
        stage: &Stage,
        work: &fair_propagate::Work,
        stale_at_base: Option<&BTreeSet<LayerUnit>>,
    ) -> BTreeSet<UnitKey> {
        let Some(stale_at_base) = stale_at_base else {
            return BTreeSet::new();
        };
        let carried = self.carried_of(stage);
        (work.units().keys())
            .filter(|unit| carried.get(*unit).copied() != work.inputs(unit))
            .filter(|unit| !stale_at_base.contains(&LayerUnit::of(stage, (*unit).clone())))
            .cloned()
            .collect()
    }

    /// Takes what a layer's `at_land` noted and counted carried for `stage`, each unit at its inputs in `work`, and gives the files it writes.
    fn take_at(
        &mut self,
        stage: &Stage,
        work: &fair_propagate::Work,
        at: &fair_layer::engine::Wrote<fair_layer::AtLanding>,
    ) -> Writes {
        self.dropped.extend(at.dropped().iter().cloned());
        for unit in at.carried() {
            if let Some(inputs) = work.inputs(unit) {
                self.carried.push(((stage.clone(), unit.clone()), inputs));
            }
            self.at_carried.push((stage.clone(), unit.clone()));
        }
        self.noted
            .extend(at.noted().iter().map(fair_propagate::row_of_noted));
        (self.noted).extend(at.refused().iter().map(|text| refused_row(stage, text)));
        at.files().clone()
    }

    /// Takes what a layer's `after_land` noted for `stage`, and gives the files it writes.
    fn take_after(
        &mut self,
        stage: &Stage,
        after: &fair_layer::engine::Wrote<fair_layer::AfterLanding>,
    ) -> Writes {
        self.noted
            .extend(after.noted().iter().map(fair_propagate::row_of_noted));
        (self.noted).extend(after.refused().iter().map(|text| refused_row(stage, text)));
        after.files().clone()
    }
}

/// `tree` with the file of each of `edits` as it was carried.
fn before_edits<'r>(
    tree: &Snapshot<'r>,
    edits: &[(&RepoPath, EditBlobs)],
) -> Result<Snapshot<'r>, CarryError> {
    let mut before = Diff::new();
    for (path, blobs) in edits {
        let was = match blobs {
            EditBlobs::Recorded { was, .. } => Some(TreeFile {
                mode: (tree.file(path)?).map_or(FileMode::File, |file| file.mode),
                blob: was.clone(),
            }),
            EditBlobs::Added { .. } => None,
        };
        before.insert((*path).clone(), was);
    }
    trees::moved(tree, WrittenBy::Moved, &before)
}

/// What a rows commit lands of the hand edits a follow kept.
pub(crate) struct KeptLand<'r> {
    /// The tree with what the layers write.
    pub(crate) tree: Snapshot<'r>,
    /// The record with the units they count carried.
    pub(crate) record: CarryRecord,
    /// The rows they note.
    pub(crate) noted: Vec<Row>,
}

impl StateRead<'_> {
    /// `tree`, which stands on `head` and whose units `works` gives, as each layer's land leaves it where a carry back of the hand edits `kept` of what `was` carried lands, and `record` with it. An edit lands where `record` holds each unit that writes its file as current, so no task is asked of it.
    ///
    /// # Errors
    /// Git or a layer fails.
    pub(crate) fn land_kept<'r>(
        &self,
        engine: &Engine,
        (repository, head): (&'r Repository, &ViewCommit),
        (was, kept): (&CarryRecord, &BTreeMap<RepoPath, Option<BlobId>>),
        record: CarryRecord,
        (tree, works): (Snapshot<'r>, &Works),
    ) -> Result<KeptLand<'r>, CarryError> {
        let is_current = |(stage, unit): &(&Stage, &UnitKey)| {
            let inputs = works.get(stage).and_then(|work| work.inputs(unit));
            record.part(&LayerUnit::of(stage, (*unit).clone())) == inputs
        };
        let edits: Vec<(&RepoPath, EditBlobs)> = (kept.iter())
            .filter(|(path, _)| works.writers(path).iter().all(is_current))
            .filter_map(|(path, now)| {
                let blobs = match (was.outputs().get(path), now.clone()) {
                    (Some(was), now) => EditBlobs::Recorded {
                        was: was.blob().clone(),
                        now,
                    },
                    (None, Some(now)) => EditBlobs::Added { now },
                    (None, None) => return None,
                };
                Some((path, blobs))
            })
            .collect();
        if edits.is_empty() {
            return Ok(KeptLand {
                tree,
                record,
                noted: Vec::new(),
            });
        }
        let input = before_edits(&tree, &edits)?;
        let hand: Vec<HandEdit<'_>> = (edits.iter())
            .map(|(path, blobs)| HandEdit::made((*path, blobs, repository)))
            .collect();
        let shared = repository.code_files(head)?;
        let parts = LandParts {
            repository,
            change: self.job().next(),
            kind: LandKind::Back,
            before: &input,
            input: &input,
            edits: &hand,
            stands: &Stands::default(),
            shared: &*shared,
            behind: None,
            ties_edited: &fair_ties::TiesEdit::new(),
            whole: None,
        };
        let mut landing = LandBuilt::on(engine, &tree, None)?;
        landing.record = record;
        let tree = landing.each_at(engine, &parts, (tree, works), self.found())?;
        for (path, _) in &edits {
            let by = (landing.record.outputs().get(*path))
                .and_then(fair_propagate::CarriedOutput::by)
                .or_else(|| works.writers(path).first().map(|(stage, _)| *stage));
            if let Some(by) = by.cloned() {
                landing.owners.insert((*path).clone(), by);
            }
        }
        let mut outputs = BTreeMap::new();
        for path in landing.owners.keys() {
            outputs.insert(path.clone(), tree.blob(path)?);
        }
        let carried = {
            let at = engine.read(tree.at()?, self.found());
            let works = Engine::works(&at)?;
            let waits = landing.record.unchanged(&landing.open, &at)?;
            let unrealized = works.unrealized(&at, &waits)?;
            (landing.at_carried.iter())
                .filter(|(stage, unit)| !unrealized.contains(&LayerUnit::of(stage, unit.clone())))
                .filter_map(|(stage, unit)| {
                    let inputs = works.get(stage)?.inputs(unit)?;
                    Some(((stage.clone(), unit.clone()), inputs))
                })
                .collect::<Vec<_>>()
        };
        let record = landing.record.carried(&carried, &outputs, &landing.owners);
        Ok(KeptLand {
            tree,
            record,
            noted: landing.noted,
        })
    }
}

/// The rows of each `must` rule of `was` that the carry back `change` landed rewritten or removed in the design diff, so it does not pass unseen.
fn must_rewritten(change: ChangeId, was: &Design, changes: &[fair_lang::Described]) -> Vec<Row> {
    let musts: BTreeSet<NodeKey> = (was.parts().iter())
        .filter_map(|part| part.as_node())
        .filter(|node| node.must)
        .map(|node| node.key)
        .collect();
    changes.iter()
        .filter_map(|described| {
            let node = described.changed_node()?;
            musts.contains(&node.key).then(|| {
                let text = format!(
                    "{change} rewrote or removed the must rule {} while carrying back. Read the design diff of its land, decide whether the rule should read so, then remove this row.",
                    node.label
                );
                let at = RowAt::Node(node.key);
                let major = fair_base::FindingKind::from(fair_base::ReportKind::MAJOR);
                fair_propagate::row_of_noted(&Noted::new(
                    &kinds::MUST_REWRITTEN,
                    at,
                    major,
                    fair_base::said!(&text),
                ))
            })
        })
        .collect()
}

/// A supervisor-visible notice row when a carry back `change` lands without editing any `.fair` design node, so the carry record moving forward without a design update does not pass unseen.
fn back_no_design_edit(change: ChangeId, ask: &Ask) -> Option<Row> {
    let Ask::Back { edits, .. } = ask else {
        return None;
    };
    if edits.is_empty() {
        return None;
    }
    let paths: Vec<String> = edits.iter().map(|e| format!("`{}`", e.path)).collect();
    let first_path = edits[0].path.clone();
    let text = format!(
        "{change} carried back hand edit(s) to {} and landed with zero `.fair` design changes. Confirm the edit is strictly internal (requiring no design update), then close this row.",
        paths.join(", ")
    );
    let kind = fair_base::FindingKind::from(fair_base::ReportKind::DISAGREEMENT);
    Some(fair_propagate::row_of_noted(&Noted::new(
        &kinds::BACK_NO_DESIGN_EDIT,
        RowAt::Path(first_path),
        kind,
        fair_base::said!(&text),
    )))
}

/// The row of what a layer could not write at a land.
fn refused_row(stage: &Stage, text: &crate::LayerWords) -> Row {
    // The digest is of the stage's word and the words the layer said, in their marked form, which the row is about.
    let mut said = fair_base::SavedText::of(stage);
    said.add(&fair_base::MarkedWords(text));
    let mut detail = fair_base::SavedText::new();
    (detail.fixed("refused-")).add(&fair_base::Digest::of_saved(&said));
    let found = fair_base::FindingKind::from(fair_base::ReportKind::DISAGREEMENT);
    let noted = Noted::new(
        &fair_propagate::kinds::IMPORT,
        RowAt::Nothing,
        found,
        text.clone(),
    );
    fair_propagate::row_of_noted(&noted.detailed(&detail))
}

/// The paths `tree` holds under `dir`.
fn paths_under(tree: &Snapshot<'_>, dir: &fair_base::RepoDir) -> Result<Vec<RepoPath>, CarryError> {
    (tree.paths(dir)).map_err(|error| CarryError(Carried::Project(ProjectError::from(error))))
}

/// The paths of `written` that land as a commit of their own after the rest, as the repository's layout allows: those `owners` gives a stage whose layer's facts say it lands apart, when the edit under way stands whole and the change writes something else too.
fn apart_of(
    repository: &Repository,
    stands: &Stands,
    written: &Diff,
    owners: &BTreeMap<RepoPath, Stage>,
) -> Vec<RepoPath> {
    if !stands.whole {
        return Vec::new();
    }
    let apart: Vec<RepoPath> = (written.keys())
        .filter(|path| (owners.get(*path)).is_some_and(|stage| stage.layer.facts().lands_apart))
        .cloned()
        .collect();
    if apart.len() == written.len() {
        return Vec::new();
    }
    repository.lands_apart(apart)
}

/// The design nodes the carry back `change` carried from hand edits to their outputs, landed from `parent` to `staged`, whose shape those outputs hold since the edits came from them: each node the land changed, when every accepted task's layer says the edits keep its outputs' shape; none else.
fn carried_back(
    slot: InSlot<'_>,
    staged: &Revision<'_>,
    parent: &Snapshot<'_>,
) -> Result<BTreeSet<NodeKey>, CarryError> {
    let change = slot.change;
    let edited: BTreeSet<&RepoPath> = (change.ask().edits().iter())
        .filter(|edit| edit.blobs.kept().is_some())
        .map(|edit| &edit.path)
        .collect();
    let mut carried_any = false;
    for (id, run) in slot.tasks.iter() {
        if !run.state().carries() {
            continue;
        }
        let stage = change.stage_of(id, slot.tasks);
        let Some(stage_at) = stage.and_then(|stage| staged.stage(stage)) else {
            return Ok(BTreeSet::new());
        };
        let keeps = (stage_at.keeps_shape(&|path| edited.contains(path)))
            .map_err(|e| CarryError(Carried::Layer(stage_at.stage().layer.name().clone(), e)))?;
        if !keeps {
            return Ok(BTreeSet::new());
        }
        carried_any = true;
    }
    if !carried_any {
        return Ok(BTreeSet::new());
    }
    let now = staged.at().design();
    Ok(now.changed_nodes(parent.design()?))
}

/// What kind of change `ask` lands as: a forward carry that carries on what landed backs left, `owed`, lands as a cascade.
fn kind_of(ask: &Ask, owed: Option<&Cascade>) -> LandKind {
    match ask {
        Ask::Carry if owed.is_some() => LandKind::Cascade,
        Ask::Back { .. } | Ask::Discovery(_) => LandKind::Back,
        Ask::Import
        | Ask::Carry
        | Ask::Fresh { .. }
        | Ask::Run(_)
        | Ask::Fix(_)
        | Ask::Pass
        | Ask::Design(_) => LandKind::Carry,
    }
}

/// Each output `record` says `stage` wrote that no unit of `works` writes any more, outside the stage's kept part. A limited host asks it of the whole engine's works, so an output a left-out deliverable writes is still written.
fn unwritten<'r>(
    record: &'r CarryRecord,
    stage: &'r Stage,
    works: &'r Works,
) -> impl Iterator<Item = (&'r RepoPath, &'r fair_propagate::CarriedOutput)> {
    let kept = stage.kept();
    (record.outputs().iter()).filter(move |(path, carried)| {
        carried.by() == Some(stage) && kept.holds(path).is_none() && works.writers(path).is_empty()
    })
}

/// What the tasks `landing` of the change in `slot` looked at, each with the hash of what there was to see: each node a worker compared as that worker left it, so one whose text it corrected is due again, and a deliverable whose design a worker wrote again.
fn looked(
    repository: &Repository,
    slot: InSlot<'_>,
    landing: &BTreeSet<crate::TaskId>,
) -> Result<BTreeMap<NodeKey, ShortHash>, CarryError> {
    let mut tasks: Vec<_> = (slot.tasks.iter())
        .filter(|(id, _)| landing.contains(id))
        .collect();
    tasks.sort_by_key(|(id, run)| (run.accepted_at, *id));
    let mut looks: BTreeMap<NodeKey, ShortHash> = BTreeMap::new();
    let mut before = &slot.change.input;
    for (_, run) in tasks {
        let after = run.left.as_ref().unwrap_or(before);
        let batch = run.entry().batch();
        if let Some(compares) = batch.and_then(Batch::compares) {
            let (was, now) = (repository.at(before)?, repository.at(after)?);
            let was = was.at()?.compared().map_err(trees::unreadable)?;
            let at_now = now.at()?;
            let ties = at_now.ties_at().map_err(trees::unreadable)?;
            let now = at_now.compared().map_err(trees::unreadable)?;
            // A part of a node that another worker looked at may get its first row here.
            looks.extend(now.still_compared(&was, &looks));
            // A node that no row ties to code was judged for what it says, and compared with nothing.
            let left = now.left_by(&was, compares).into_iter();
            looks.extend(left.filter(|(node, _)| ties.fold(*node).is_some()));
        } else if let Some(about) = batch.and_then(Batch::reworks) {
            looks.extend(about);
        }
        before = after;
    }
    Ok(looks)
}

/// The nodes that the comparisons among the tasks `landing` asked about, with those they added to the design or changed on its way from `tip` to `landed`; none where they hold no comparison.
fn compared_by(
    slot: InSlot<'_>,
    landing: &BTreeSet<crate::TaskId>,
    (tip, landed): (&Snapshot<'_>, &Snapshot<'_>),
) -> Result<Option<RoundCompared>, CarryError> {
    let mut compared: BTreeSet<NodeKey> = (slot.tasks.iter())
        .filter(|(id, _)| landing.contains(id))
        .filter_map(|(_, run)| run.entry().batch()?.compares())
        .flat_map(|nodes| nodes.keys().copied())
        .collect();
    if compared.is_empty() {
        return Ok(None);
    }
    let (was, now) = (tip.design()?, landed.design()?);
    let is_new = |node: &NodeKey| !was.tied_nodes().contains_key(node);
    compared.extend(now.tied_nodes().keys().copied().filter(is_new));
    let wrote = (now.changes(was).iter())
        .filter_map(fair_lang::Described::node_key)
        .collect();
    Ok(Some(RoundCompared { compared, wrote }))
}

/// Of the outputs `stage` wrote that no unit of `works` writes any more, those whose file in `input` still holds its carried blob.
fn leftover_of(
    record: &CarryRecord,
    stage: &Stage,
    works: &Works,
    input: &Snapshot<'_>,
) -> Result<BTreeSet<RepoPath>, CarryError> {
    let mut leftover = BTreeSet::new();
    for (path, carried) in unwritten(record, stage, works) {
        if input.blob(path)?.as_ref() == Some(carried.blob()) {
            leftover.insert(path.clone());
        }
    }
    Ok(leftover)
}

/// The land of the stages the record holds whose deliverables the landed design lacks: of the outputs only that stage wrote that no unit of `works` writes, those that still hold their carried blob, and its kept part; and the rows their layers note of the others it leaves in the tree.
fn removals(
    change: ChangeId,
    landed: &Snapshot<'_>,
    works: &Works,
    record: &mut CarryRecord,
    noted: &mut Vec<Row>,
) -> Result<BTreeMap<Stage, Writes>, CarryError> {
    let design = landed.design()?;
    let gone: Vec<Stage> = (record.stages().into_iter())
        .filter(|stage| !design.deliverables().declares(&stage.deliverable))
        .cloned()
        .collect();
    let mut removed = BTreeMap::new();
    for stage in gone {
        let kept = stage.kept();
        let mut writes = Writes::new();
        for path in paths_under(landed, &kept)? {
            writes.insert(path, None);
        }
        let mut left = BTreeSet::new();
        for (path, carried) in unwritten(record, &stage, works) {
            match landed.blob(path)? {
                Some(blob) if blob == *carried.blob() => {
                    writes.insert(path.clone(), None);
                }
                Some(_) => {
                    left.insert(path.clone());
                }
                None => {}
            }
        }
        let rows = (stage.removed(change, &left))
            .map_err(|e| CarryError(Carried::Layer(stage.layer.name().clone(), e)))?;
        noted.extend(rows.iter().map(fair_propagate::row_of_noted));
        *record = record.without(&stage);
        removed.insert(stage, writes);
    }
    Ok(removed)
}

/// A change's land.
impl StateRead<'_> {
    /// Builds the commit that lands the change in the slot on `head`, read off the owner, or with `dropped` only the rows and the carry record, with none of its tasks' results; otherwise what its tasks wrote, what each layer writes and counts carried at a land, the removal of each stage the record holds whose deliverable the design lost, each kind's files that follow from the design over the project the land builds, on a moved `head` the change rebuilt there, and the record and rows of what lands. Its message's cause names the commits the edit's readings read, or the engine's [`LandReason`].
    pub(crate) fn build_change(
        &self,
        engine: &Engine,
        repository: &Repository,
        head: &ViewCommit,
        dropped: bool,
    ) -> Result<Build, CarryError> {
        let slot = self
            .in_slot_all()
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        match (self.slot(), dropped) {
            (Slot::Running(_), false) if slot.done() => {}
            (Slot::Running(_), false) => {
                return Err(CarryError(Carried::Nothing(StateFound(
                    crate::state::StateFoundKind::NotDone,
                ))));
            }
            (Slot::Dropped(_), true) => {}
            _ => {
                return Err(CarryError(Carried::Nothing(StateFound(
                    crate::state::StateFoundKind::NoChange,
                ))));
            }
        }
        self.build_of(engine, repository, slot, head, dropped)
    }

    /// The commit that lands the change in `slot` on `head`: its tasks' results when `dropped` is false, else only the outputs it was to carry as they stand.
    #[expect(
        clippy::too_many_lines,
        reason = "the land runs in the one order its contract states, step after step"
    )]
    fn build_of(
        &self,
        engine: &Engine,
        repository: &Repository,
        slot: InSlot<'_>,
        head: &ViewCommit,
        dropped: bool,
    ) -> Result<Build, CarryError> {
        let change = slot.change;
        let layers = engine.layers();
        let input = repository.at(&change.input)?;
        let before = repository.at(&change.before)?;
        let parent = repository.at(&change.parent)?;
        let tip = repository.at(head)?;
        let mut landing = LandBuilt::on(engine, &tip, self.job().ties_held.clone())?;
        // The tasks whose results land once: those accepted, of a land that is not dropped.
        let landing_tasks: BTreeSet<crate::TaskId> = (slot.tasks.iter())
            .filter(|(_, run)| !dropped && run.state().carries())
            .map(|(id, _)| id)
            .collect();
        let mut landed = if dropped {
            repository.at(&change.input)?
        } else {
            repository.at(slot.accepted)?
        };
        let mut has_consolidators = false;
        if !dropped {
            let mut by_accept: Vec<_> = slot.tasks.iter().collect();
            by_accept.sort_by_key(|(id, run)| (run.accepted_at, *id));
            for (task, run) in by_accept {
                let Some(stage) = change.stage_of(task, slot.tasks) else {
                    continue;
                };
                let is_audit = run.entry().audit().is_some();
                if is_audit
                    && landing_tasks.contains(&task)
                    && matches!(
                        run.entry().audit(),
                        Some(fair_schedule::AuditTask::Consolidate { .. })
                    )
                {
                    has_consolidators = true;
                }
                for path in run.written() {
                    let stage_declares =
                        change.plan.works().get(stage).is_some_and(|work| {
                            work.units().values().any(|unit| unit.writes(path))
                        });
                    let writers = change.plan.works().writers(path);
                    if !is_audit && stage_declares {
                        landing.owners.insert(path.clone(), stage.clone());
                    } else if let Some((owner, _)) = writers.first()
                        && writers.iter().all(|(other, _)| *other == *owner)
                    {
                        landing.owners.insert(path.clone(), (*owner).clone());
                    } else if !is_audit && writers.is_empty() {
                        landing.owners.insert(path.clone(), stage.clone());
                    } else {
                        landing
                            .owners
                            .entry(path.clone())
                            .or_insert_with(|| stage.clone());
                    }
                    if is_audit && landing_tasks.contains(&task) {
                        for (owner, unit) in writers {
                            landing.at_carried.push((owner.clone(), unit.clone()));
                        }
                    }
                }
                if !landing_tasks.contains(&task) || run.entry().direction() == Direction::Back {
                    continue;
                }
                for (unit, inputs) in &run.carried {
                    landing
                        .carried
                        .push(((stage.clone(), unit.clone()), *inputs));
                    landing.tasked.insert(LayerUnit::of(stage, unit.clone()));
                }
            }
            for (at, inputs) in change.plan.quiet() {
                if let Some(stage) = change.plan.works().stage_of(&at.stage) {
                    landing
                        .carried
                        .push(((stage.clone(), at.unit.clone()), *inputs));
                    landing.tasked.insert(at.clone());
                }
            }
        }
        let stands = self.stands_of(change.ask());
        let edits = change.hand_edits(repository);
        let shared = repository.code_files(&change.parent)?;
        let works = change.plan.works();
        let kind = kind_of(change.ask(), self.edit().owed.as_ref());
        let ties_edited = change.ties_edited(repository)?;
        let whole = engine.whole_works(&input, self.found())?;
        let parts = LandParts {
            whole: whole.as_ref(),
            repository,
            change: change.id,
            kind,
            before: &before,
            input: &input,
            edits: &edits,
            stands: &stands,
            shared: &*shared,
            behind: (change.from.behind.as_ref()).filter(|_| kind == LandKind::Cascade),
            ties_edited,
        };
        if dropped {
            if let Ask::Discovery(found) = change.ask() {
                landing
                    .noted
                    .push(found.deferred("the backward change was dropped"));
            }
            for edit in change.ask().edits() {
                let blob = input.blob(&edit.path)?;
                if let Some(stage) = (change.plan.works().writers(&edit.path).first())
                    .map(|(stage, _)| (*stage).clone())
                {
                    landing.owners.insert(edit.path.clone(), stage);
                }
                if blob.is_none() {
                    landing.dropped.push(edit.path.clone());
                }
            }
            let named = change.id.to_string();
            let kind_of_drop = if parts.kind == LandKind::Cascade {
                &kinds::CASCADE_DROPPED
            } else {
                &kinds::DROPPED
            };
            for path in (change.ask().edits().iter()).map(|edit| edit.path.clone()) {
                let text = format!("{named} was dropped before it carried this output.");
                let found = fair_base::FindingKind::NOT_CARRIED;
                let noted = Noted::new(
                    kind_of_drop,
                    RowAt::Path(path),
                    found,
                    fair_base::said!(&text),
                );
                landing
                    .noted
                    .push(fair_propagate::row_of_noted(&noted.detailed(&change.id)));
            }
        }
        let rows_edited = !dropped && trees::rows_edited(&tip)?;
        let mut phases: Vec<BuildStep<'_>> = Vec::new();
        if !dropped {
            phases.extend(
                (layers.in_use().layers()).map(|layer| BuildStep::Layer(layer, LandStep::At)),
            );
        }
        if !dropped {
            phases.push(BuildStep::Stamps);
        }
        phases.extend([
            BuildStep::Works,
            BuildStep::Removals,
            BuildStep::Derived,
            BuildStep::Checked,
        ]);
        if !dropped {
            phases.push(BuildStep::Held);
            let after = LandStep::After { rows_edited };
            phases.extend((layers.in_use().layers()).map(|layer| BuildStep::Layer(layer, after)));
        }
        if matches!(change.ask(), Ask::Back { .. }) && !dropped {
            phases.push(BuildStep::Carried);
        }
        let mut landed_works = Works::default();
        let mut unrealized = fair_propagate::UnrealizedUnits::default();
        let mut carried = BTreeSet::new();
        let mut accepted_discovery = false;
        let mut moved_on_tip = fair_project::Diff::new();
        let mut phases = phases.into_iter().peekable();
        // Each tree the land builds is read once, by every phase over it until one writes.
        while phases.peek().is_some() {
            let built = {
                let at = engine.read(landed.at()?, self.found());
                let mut built = None;
                for phase in phases.by_ref() {
                    let tree = match phase {
                        BuildStep::Layer(layer, step) => {
                            let works = match step {
                                LandStep::At => (works, None),
                                LandStep::After { .. } => (&landed_works, Some(works)),
                            };
                            landing.step(&parts, layer, step, (&landed, &at), works)?
                        }
                        BuildStep::Stamps => trees::stamped(
                            &landed,
                            &BTreeMap::new(),
                            &BTreeMap::new(),
                            tip.ties()?,
                        )?,
                        BuildStep::Works => {
                            landed_works = Engine::works(&at)?;
                            landing.record.prune_agreements(&at)?;
                            let mut waits = landing.record.unchanged(&landing.open, &at)?;
                            waits.extend(
                                (slot.tasks.iter())
                                    .flat_map(|(_, run)| &run.rows)
                                    .filter_map(|row| Some(row.unchanged()?.0)),
                            );
                            unrealized = landed_works.unrealized(&at, &waits)?;
                            for (stage, unit) in std::mem::take(&mut landing.at_carried) {
                                if let Some(inputs) =
                                    landed_works.get(&stage).and_then(|work| work.inputs(&unit))
                                {
                                    landing.carried.push(((stage, unit), inputs));
                                }
                            }
                            if has_consolidators {
                                for tasked in &landing.tasked {
                                    if let Some(stage) = landed_works.stage_of(&tasked.stage)
                                        && let Some(inputs) = landed_works
                                            .get(stage)
                                            .and_then(|work| work.inputs(&tasked.unit))
                                    {
                                        landing
                                            .carried
                                            .push(((stage.clone(), tasked.unit.clone()), inputs));
                                    }
                                }
                            }
                            None
                        }
                        BuildStep::Removals => {
                            let mut record = landing.record.clone();
                            let mut noted = Vec::new();
                            let all = engine.whole_works(&landed, self.found())?;
                            let removed = removals(
                                change.id,
                                &landed,
                                all.as_ref().unwrap_or(&landed_works),
                                &mut record,
                                &mut noted,
                            )?;
                            landing.noted.extend(noted);
                            landing.record = record;
                            let mut out: Option<Snapshot<'_>> = None;
                            for (stage, writes) in &removed {
                                for path in writes.keys() {
                                    landing.owners.insert(path.clone(), stage.clone());
                                }
                                let base = out.as_ref().unwrap_or(&landed);
                                let by = WrittenBy::Stage(stage);
                                // The rows that place nodes on the gone deliverable's headings go with it.
                                let (tree, ()) = trees::wrote(base, by, |rows| {
                                    rows.place_pages(stage.deliverable, &[], None);
                                    Ok((writes.clone(), ()))
                                })?;
                                out = Some(tree);
                            }
                            out
                        }
                        BuildStep::Derived => trees::derived(layers, &landed)?,
                        BuildStep::Checked => {
                            if *head != change.parent {
                                let written = trees::since(&landed, &input)?;
                                let moved = trees::since(&tip, &parent)?;
                                // A table's rows of both reach the tip, so it overlaps nothing. A design written again stands only beside the design it was judged with.
                                let designs = matches!(change.ask(), Ask::Design(_));
                                let overlap: Vec<RepoPath> = (moved.keys())
                                    .filter(|&path| {
                                        !fair_project::merges_as_rows(path)
                                            && (written.contains_key(path)
                                                || designs
                                                    && fair_base::DesignFile::in_repo(path)
                                                        .is_some())
                                    })
                                    .cloned()
                                    .collect();
                                if !overlap.is_empty() {
                                    return Ok(Build::Unbuilt(Unbuilt(
                                        crate::job::UnbuiltKind::Moved {
                                            paths: overlap,
                                            rows: Vec::new(),
                                        },
                                    )));
                                }
                                moved_on_tip = moved;
                            }
                            if parts.kind == LandKind::Back && !dropped {
                                let was_design = before.design()?;
                                let changes = at.at().design().changes(was_design);
                                if let Ask::Discovery(found) = change.ask() {
                                    accepted_discovery = !changes.is_empty();
                                    if !accepted_discovery {
                                        let text = format!(
                                            "{} {} left the design unchanged. See the worker's decision in the land message.",
                                            found.citation(),
                                            change.id
                                        );
                                        let notice = Noted::new(
                                            &kinds::BACK_NO_DESIGN_EDIT,
                                            RowAt::Path(found.path.clone()),
                                            fair_base::ReportKind::DISAGREEMENT.into(),
                                            fair_base::said!(&text),
                                        );
                                        landing.noted.push(fair_propagate::row_of_noted(
                                            &notice.detailed(&change.id),
                                        ));
                                    }
                                }
                                (landing.noted)
                                    .extend(must_rewritten(change.id, was_design, &changes));
                                if changes.is_empty()
                                    && let Some(notice) =
                                        back_no_design_edit(change.id, change.ask())
                                {
                                    landing.noted.push(notice);
                                }
                            }
                            None
                        }
                        BuildStep::Held => match landing.held.take() {
                            Some(rows) if !rows_edited => {
                                let copy = WrittenBy::Taken;
                                let tree = trees::files(&landed, copy, &Writes::new())?;
                                // A link the table changed since the held change keeps its later word.
                                if let Ok(tied) = trees::tied(tree, &rows)? {
                                    Some(tied.standing(MergeSide::Ours)?)
                                } else {
                                    // A table that holds conflict markers takes no held row, which stays held.
                                    landing.held = Some(rows);
                                    None
                                }
                            }
                            kept => {
                                landing.held = kept;
                                None
                            }
                        },
                        BuildStep::Carried => {
                            carried = carried_back(slot, &at, &parent)?;
                            None
                        }
                    };
                    if tree.is_some() {
                        built = tree;
                        break;
                    }
                }
                built
            };
            if let Some(tree) = built {
                landed = tree;
            }
        }
        let mut written = trees::since(&landed, &input)?;
        let mut kept_on_tip = BTreeSet::new();
        if *head != change.parent {
            let mut kept_tip = Settled::default();
            // An after-land file a person changed on a moved tip keeps their edit rather than overwriting it.
            let after_overlap: Vec<RepoPath> = (written.keys())
                .filter(|&path| {
                    moved_on_tip.contains_key(path) && !fair_project::merges_as_rows(path)
                })
                .cloned()
                .collect();
            for path in after_overlap {
                if kept_tip.file(path.clone(), tip.file(&path)?).is_ok() {
                    kept_on_tip.insert(path.clone());
                }
                written.remove(&path);
            }
            let base = (&parent, &input);
            landed = match rebuilt_on(base, &landed, &tip, &kept_tip)? {
                Ok(rebuilt) => trees::kept_current(rebuilt, tip.ties()?)?,
                Err(unbuilt) => return Ok(Build::Unbuilt(unbuilt)),
            };
        }
        let mut outputs: BTreeMap<RepoPath, Option<BlobId>> = BTreeMap::new();
        for path in written.keys() {
            outputs.insert(path.clone(), landed.blob(path)?);
        }
        for path in &landing.dropped {
            outputs.insert(path.clone(), None);
        }
        // A carry back records the hand-edited outputs' current blobs so one that changes no design file still moves the record off the old blob.
        if matches!(change.ask(), Ask::Back { .. }) && !dropped {
            for edit in change.ask().edits() {
                if outputs.contains_key(&edit.path) {
                    continue;
                }
                let blob = landed.blob(&edit.path)?;
                if blob.is_some()
                    && let Some(owner) = (landing.record.outputs().get(&edit.path))
                        .and_then(fair_propagate::CarriedOutput::by)
                        .cloned()
                        .or_else(|| {
                            landed_works
                                .writers(&edit.path)
                                .first()
                                .map(|(stage, _)| (*stage).clone())
                        })
                {
                    landing.owners.entry(edit.path.clone()).or_insert(owner);
                }
                outputs.insert(edit.path.clone(), blob);
            }
        }
        // A unit its layer finds unrealized in the landed tree still owes work, whatever the change counted.
        let realized = |(stage, unit): &(Stage, UnitKey)| {
            !unrealized.contains(&LayerUnit::of(stage, unit.clone()))
        };
        landing.carried.retain(|(at, _)| realized(at));
        // A unit the change counts carried carries its outputs as they landed, those it found unchanged included.
        for ((stage, unit), _) in &landing.carried {
            let files = (landed_works
                .get(stage)
                .or_else(|| change.plan.works().get(stage)))
            .and_then(|work| work.units().get(unit))
            .into_iter()
            .flat_map(|unit| {
                (unit.stated().outputs().iter()).filter_map(fair_base::RepoEntry::as_file)
            });
            for path in files {
                if outputs.contains_key(path) || kept_on_tip.contains(path) {
                    continue;
                }
                if let Some(blob) = landed.blob(path)? {
                    outputs.insert(path.clone(), Some(blob));
                    (landing.owners)
                        .entry(path.clone())
                        .or_insert_with(|| stage.clone());
                }
            }
        }
        // A pass's rows say where outputs already are, so a unit carried before them stays carried at the inputs they give.
        if let (Ask::Pass, Some(stale), false) = (change.ask(), &change.from.behind, dropped) {
            (landing.carried).extend(
                (landed_works.moved_off(&landing.record, stale).into_iter())
                    .filter(|(at, _)| realized(at)),
            );
        }
        // Work on the design writes it to its code, so the code is carried, a node it adds with it, while an output of another kind that reads a node it wrote is carried on.
        if let (Ask::Design(_), Some(stale), false) = (change.ask(), &change.from.behind, dropped) {
            let kinds: BTreeSet<_> = (slot.tasks.iter())
                .filter_map(|(id, _)| change.stage_of(id, slot.tasks))
                .map(|stage| stage.layer.kind())
                .collect();
            (landing.carried).extend(
                (landed_works.off_record(&landing.record, stale))
                    .filter(|(at, _)| kinds.contains(at.0.layer.kind()) && realized(at)),
            );
        }
        let record = (landing
            .record
            .carried(&landing.carried, &outputs, &landing.owners))
        .pruned(&landed_works);
        let row_kinds = engine.row_kinds();
        let open = &landing.open;
        let mut rows = open.clone();
        for row in slot.tasks.iter().flat_map(|(_, run)| &run.rows) {
            // A worker spoke of what its change lands, so its row records the landed tree.
            rows.add(row.clone().landed_at(&landed)?, &row_kinds);
        }
        for row in &landing.noted {
            rows.add(row.clone(), &row_kinds);
        }
        let paths: BTreeSet<RepoPath> = outputs.keys().cloned().collect();
        let applied = change
            .ask()
            .rerun()
            .and_then(|rerun| rerun.applies.as_ref());
        let mut closed = rows.written_over(&paths, applied, &row_kinds);
        let worker_closes: BTreeMap<crate::RowId, fair_base::SentWords> = (slot.tasks.iter())
            .filter(|(id, _)| landing_tasks.contains(id))
            .flat_map(|(_, run)| run.closes.clone())
            .collect();
        closed.extend(rows.close(&worker_closes));
        if matches!(change.ask(), Ask::Back { rows: true, .. }) && !dropped {
            let took = crate::left_out::of_ties(engine, landed.design()?, &rows, ties_edited);
            closed.extend(rows.take(took.iter().map(|(id, _, _)| id)));
        }
        let opened = rows.opened_since(open);
        let mut looks = looked(repository, slot, &landing_tasks)?;
        if let Some(began) = self.owed().design().and_then(DesignRun::began)
            && !looks.is_empty()
        {
            let was = repository.at(began)?;
            let was = was.at()?.compared().map_err(trees::unreadable)?;
            let now = landed.at()?.compared().map_err(trees::unreadable)?;
            looks.extend(now.compared_again(&was, &looks));
        }
        if landed.ties()? != tip.ties()? {
            let before = tip.at()?.compared().map_err(trees::unreadable)?;
            let now = landed.at()?.compared().map_err(trees::unreadable)?;
            looks.extend(now.still_compared(&before, &looks));
        }
        let confirmed = if looks.is_empty() {
            None
        } else {
            let table = (landed.at()?.looked_at(&looks)).map_err(trees::unreadable)?;
            let table = table.as_ref().map(Written::of).transpose();
            table.map_err(|why| CarryError(Carried::Shared(why)))?
        };
        let shared = |record: &CarryRecord| -> Result<Writes, CarryError> {
            let record = Written::of(record).map_err(|why| CarryError(Carried::Shared(why)))?;
            let rows = rows.file().map(Written::of).transpose();
            let rows = rows.map_err(|why| CarryError(Carried::Shared(why)))?;
            let mut writes =
                Writes::from([(CarryRecord::path(), Some(record)), (Rows::path(), rows)]);
            if let Some(confirmed) = &confirmed {
                writes.insert(fair_project::confirmed_path(), Some(confirmed.clone()));
            }
            Ok(writes)
        };
        let finished = trees::files(&landed, WrittenBy::Engine, &shared(&record)?)?;
        let unchanged = finished.tree() == tip.tree();
        let (message, cause) = self.message(slot, dropped);
        let apart = apart_of(repository, &stands, &written, &landing.owners);
        let commit = if apart.is_empty() {
            repository.commit_of(&finished, &[head], &message)?
        } else {
            // The outputs that land apart keep what the change began with in the first commit, record included.
            let outside = |path: &RepoPath| !apart.contains(path);
            let carried: Vec<((Stage, UnitKey), fair_base::Digest)> = (landing.carried.iter())
                .filter(|((unit_stage, _), _)| {
                    !(landing.owners.iter())
                        .any(|(path, stage)| !outside(path) && *stage == *unit_stage)
                })
                .cloned()
                .collect();
            let kept: BTreeMap<RepoPath, Option<BlobId>> = (outputs.iter())
                .filter(|(path, _)| outside(path))
                .map(|(path, blob)| (path.clone(), blob.clone()))
                .collect();
            let first_record =
                (landing.record.carried(&carried, &kept, &landing.owners)).pruned(&landed_works);
            let mut back = Diff::new();
            for path in &apart {
                back.insert(path.clone(), tip.file(path)?);
            }
            let first = trees::moved(&landed, WrittenBy::Moved, &back)?;
            let first = trees::files(&first, WrittenBy::Engine, &shared(&first_record)?)?;
            let first = repository.commit_of(&first, &[head], &message)?;
            let what = format!(
                "Land the outputs {} carries apart in its own commit",
                change.id
            );
            let message = NewMessage::new(&what).cause(&cause);
            repository.commit_of(&finished, &[&first], &message)?
        };
        let mut leaves = Self::leaves_of(
            engine,
            change,
            &commit,
            carried,
            dropped,
            accepted_discovery,
        );
        leaves.ties_held = landing.held;
        leaves.round = compared_by(slot, &landing_tasks, (&tip, &landed))?;
        let leaves = Box::new(leaves);
        let leaving = if dropped {
            Leaving::Drop {
                change: change.id,
                leaves,
            }
        } else {
            Leaving::Change {
                change: change.id,
                leaves,
            }
        };
        Ok(Build::Built(Box::new(Built {
            commit,
            onto: head.clone(),
            unchanged,
            leaving,
            opened,
            closed,
            owed: None,
        })))
    }

    /// The land's message: what kind of change the change in `slot` is and its id, its tasks' summaries and the lines of the edit's readings, with the cause trailer; and the cause.
    fn message(&self, slot: InSlot<'_>, dropped: bool) -> (NewMessage, Cause<LandReason>) {
        let change = slot.change;
        let edit = self.edit();
        let what = match change.ask() {
            _ if dropped => "Record what a dropped change leaves in",
            Ask::Import => "Adopt existing outputs in",
            Ask::Carry if edit.owed.is_some() => "Cascade design edits in",
            Ask::Carry => "Carry design change",
            Ask::Back { .. } => "Carry back hand edits in",
            Ask::Discovery(_) => "Decide worker discovery in",
            Ask::Fresh { .. } => "Write removed outputs again in",
            Ask::Run(_) | Ask::Fix(_) => "Write outputs again in",
            Ask::Pass => "Decide a pass's batches in",
            Ask::Design(_) if !slot.tasks.iter().any(|(_, run)| run.state().carries()) => {
                "Record what unfinished work on the design leaves in"
            }
            Ask::Design(round) => crate::designing::subject(&round.batches),
        };
        let mut by_accept: Vec<_> = slot.tasks.iter().collect();
        by_accept.sort_by_key(|(id, run)| (run.accepted_at, *id));
        let mut summaries = fair_base::CitedText::<fair_base::Cited>::new();
        for (task, run) in by_accept {
            if !run.summary().is_empty() {
                if let Some(stage) = change.stage_of(task, slot.tasks) {
                    summaries =
                        summaries.text(&format!("- {} ({}): ", stage, run.entry().direction()));
                }
                summaries = summaries
                    .then(
                        &fair_base::WordsOf::<fair_base::Cited, fair_base::Sent>::from(
                            run.summary().clone(),
                        ),
                    )
                    .text("\n");
            }
        }
        let mut message = NewMessage::new(&format!("{what} {}", change.id)).paragraph(&summaries);
        if let Ask::Discovery(found) = change.ask() {
            let citation: fair_base::CrateWords = fair_base::said!(&found.citation());
            message = message.paragraph(&citation);
            for report in found.reports() {
                message = message.paragraph(
                    &fair_base::WordsOf::<fair_base::Cited, fair_base::Sent>::from(report.clone()),
                );
            }
        }
        if change.ask().carries_edit() {
            let body: fair_base::CrateWords = fair_base::said!(&edit.editing.lines());
            message = message.paragraph(&body);
        }
        let cause = if change.ask().carries_edit() && !edit.editing.taken().is_empty() {
            let ids = (edit.editing.taken().iter())
                .map(|commit| fair_project::Lined::id(commit).clone())
                .collect();
            Cause::read(ids)
        } else {
            match change.ask().rerun().and_then(|rerun| rerun.applies.clone()) {
                Some(key) => Cause::reason(LandReason(crate::job::LandReasonKind::Finding(key))),
                None if matches!(change.ask(), Ask::Run(_) | Ask::Fix(_) | Ask::Design(_)) => {
                    Cause::reason(LandReason(crate::job::LandReasonKind::Run))
                }
                None => Cause::reason(LandReason(crate::job::LandReasonKind::Start)),
            }
        };
        (message.cause(&cause), cause)
    }

    /// What a change leaves for the work after it, landed as `commit`, a carry back with `carried` the nodes it carried from its outputs' shape.
    fn leaves_of(
        engine: &Engine,
        change: &Change<Plan>,
        commit: &ReadCommit,
        carried: BTreeSet<NodeKey>,
        dropped: bool,
        accepted_discovery: bool,
    ) -> Leaves {
        let carries_back = matches!(change.ask(), Ask::Back { .. }) || accepted_discovery;
        let cascade = if carries_back && !dropped {
            Some(Cascade {
                base: change.parent.clone(),
                standing: if change.from.upstream {
                    Standing::Stands
                } else {
                    Standing::Carries
                },
                backs: vec![commit.clone()],
                stands: (change.ask().edits().iter())
                    .filter(|edit| edit.origin.stands())
                    .map(|edit| edit.path.clone())
                    .collect(),
                carried,
                removed: (change.ask().edits().iter())
                    .filter(|edit| edit.blobs.kept().is_none())
                    .map(|edit| edit.path.clone())
                    .collect(),
                intent: (change.ask().edits().iter())
                    .filter(|edit| !edit.origin.stands())
                    .filter_map(|edit| {
                        let (was, now) = edit.blobs.kept()?;
                        Some(crate::change::Intent {
                            path: edit.path.clone(),
                            was: was.cloned(),
                            now: now.clone(),
                        })
                    })
                    .collect(),
                blast: crate::change::Blast::Unjudged,
            })
        } else {
            None
        };
        let pass_in_use = engine.passes().next().is_some();
        Leaves {
            cascade,
            owes_pass: (matches!(change.ask(), Ask::Import) && pass_in_use
                || matches!(change.ask(), Ask::Pass))
                && !dropped,
            finished: Vec::new(),
            dropped,
            ties_held: None,
            by: change.ask().rerun().and_then(crate::Rerun::by),
            round: None,
        }
    }
}

impl Carrying {
    /// The change in the slot landed, or closed at its begin, leaving `leaves`: the slot frees, and what the land leaves stands; a landed change of the edit under way ends it once the edit owes no more. Gives the idle seats no plan keeps, which the host retires.
    pub(crate) fn change_landed(&mut self, leaves: Leaves) -> Vec<SeatId> {
        let ask = (self.in_slot()).map(|slot| slot.change.ask());
        let cascade = ask.is_some_and(|ask| matches!(ask, Ask::Carry));
        let forward = matches!(ask, Some(Ask::Discovery(_))) && leaves.cascade.is_some();
        let accepted = !leaves.dropped
            && (self.state.tasks.iter())
                .any(|(_, run)| matches!(run.state(), crate::TaskState::Accepted));
        let unfinished = match ask {
            Some(Ask::Design(round)) if !accepted => Some(round.about()),
            _ => None,
        };
        let built_on = matches!(ask, Some(Ask::Design(round)) if accepted && round.builds());
        let ends_edit =
            ask.is_some_and(Ask::carries_edit) && !leaves.dropped && !self.state.owed().owes_edit();
        // Follow just the decision's own carry into its possible recheck.
        let successor = self.in_slot().and_then(|slot| {
            let prior = &self.state.job.discoveries;
            match slot.change.ask() {
                Ask::Discovery(found) if forward => {
                    prior.iter().position(|known| found.repeats(known))
                }
                Ask::Carry if !leaves.dropped && self.state.edit.owed.is_some() => prior
                    .iter()
                    .position(|known| known.through.as_ref() == Some(&slot.change.parent)),
                _ => None,
            }
        });
        self.clear_slot();
        let state = &mut self.state;
        if let Some(round) = leaves.round {
            state.edit_owed().design_compared(round);
        }
        // The design moved on, so outputs that an earlier carry left owing may owe other work now, and its check may no longer find what it found.
        if built_on {
            state.work.edit(&mut state.clock).owed_carried.clear();
            state.wait(crate::waiting::Waiting::stamp);
        }
        // A round nobody finished, or that a person dropped, ends the run, so no work is asked over and over.
        if let Some(left) = unfinished {
            state.edit_owed().design_dropped(left);
        }
        if let Some(index) = successor {
            let tip = state.tip().cloned();
            state.job.edit(&mut state.clock).discoveries[index].through = tip;
        }
        if forward {
            state.edit_owed().look(Ask::Carry);
        }
        let edit = state.edit.edit(&mut state.clock);
        if cascade && !leaves.dropped {
            edit.owed = None;
        }
        if let Some(cascade) = leaves.cascade {
            match &mut edit.owed {
                Some(owed) => {
                    owed.backs.extend(cascade.backs);
                    owed.stands.extend(cascade.stands);
                    owed.removed.extend(cascade.removed);
                    owed.carried.extend(cascade.carried);
                    owed.intent.extend(cascade.intent);
                    if cascade.standing == Standing::Carries {
                        owed.standing = Standing::Carries;
                    }
                }
                None => edit.owed = Some(cascade),
            }
        }
        edit.editing.finish(leaves.finished);
        if state.job.ties_held != leaves.ties_held {
            state.job.edit(&mut state.clock).ties_held = leaves.ties_held;
        }
        if leaves.owes_pass && self.state.owed().pass_left().batches.is_empty() {
            self.owe_pass();
        }
        if ends_edit {
            self.edit_ended();
        }
        (self.state.seats).unplaced(&[], &self.state.job.settled, self.room())
    }

    /// Git refused the change's land over a person's edits of `paths`: the change waits on a person, who builds it again or sets it aside.
    pub(crate) fn conflicted(
        &mut self,
        paths: Vec<fair_base::RepoPath>,
        next: &mut crate::slot::Next,
    ) {
        let state = &mut self.state;
        if !matches!(*state.slot, Slot::Running(_) | Slot::Dropped(_)) {
            return;
        }
        let slot = state.slot.edit(&mut state.clock);
        let (change, dropped) = match std::mem::take(slot) {
            Slot::Running(change) => (change, false),
            Slot::Dropped(change) => (change, true),
            _ => unreachable!("a conflicted land is the land of the change in the slot"),
        };
        next.say(crate::Said::Conflicted(change.id));
        *slot = Slot::Conflicted {
            change,
            paths,
            dropped,
        };
    }

    /// A person chose to build the land again: the change runs again, or for a dropped change's land, it builds again what the change leaves. Refused unless its land conflicted.
    pub(crate) fn rebuild(&mut self) -> Result<(), StateFound> {
        let state = &mut self.state;
        if !matches!(*state.slot, Slot::Conflicted { .. }) {
            return Err(StateFound(crate::state::StateFoundKind::NotDone));
        }
        let slot = state.slot.edit(&mut state.clock);
        *slot = match std::mem::take(slot) {
            Slot::Conflicted {
                change,
                dropped: true,
                ..
            } => Slot::Dropped(change),
            Slot::Conflicted { change, .. } => Slot::Running(change),
            _ => unreachable!("only a conflicted land is built again"),
        };
        Ok(())
    }

    /// Drops the running change: its tasks stop and every file they wrote is discarded, accepted results included; its land, which holds only rows and the carry record, waits to build and land. Gives its id and the seats that held its tasks. Refused unless a change runs and no land of it does.
    pub(crate) fn drop_change(&mut self) -> Result<(ChangeId, Vec<SeatId>), StateFound> {
        let id = self.running()?.change.id;
        let seats = self.free_seats();
        let state = &mut self.state;
        let slot = state.slot.edit(&mut state.clock);
        if let Slot::Running(change) = std::mem::take(slot) {
            *slot = Slot::Dropped(change);
        }
        Ok((id, seats))
    }

    /// Ends the running change keeping what it accepted: each task not closed is unfinished, so the change is done and its ordinary land carries its accepted tasks' results and leaves the unfinished tasks' units owed. Gives its id and the seats that held its tasks. Refused unless a change runs, no land of it does, and [`InSlot::lands_accepted`] holds.
    pub(crate) fn land_accepted(&mut self) -> Result<(ChangeId, Vec<SeatId>), StateFound> {
        let running = self.running()?;
        running.lands_accepted()?;
        let id = running.change.id;
        let open: Vec<crate::TaskId> = (running.tasks.iter())
            .filter(|(_, run)| !run.state().closed())
            .map(|(task, _)| task)
            .collect();
        let seats = self.free_seats();
        let state = &mut self.state;
        state
            .accepts
            .edit(&mut state.clock)
            .audit_candidates
            .clear();
        for task in open {
            state.tasks.update(task, &mut state.clock, |run| {
                run.enter(crate::TaskState::Unfinished);
            });
        }
        Ok((id, seats))
    }

    /// A person sets the change in the slot aside with no land, telling its seated workers and saying so. Refused while its land runs, or with no change in the slot.
    pub(crate) fn set_aside(&mut self, next: &mut crate::slot::Next) -> Result<(), StateFound> {
        if self.change_landing() {
            return Err(StateFound(crate::state::StateFoundKind::Landing));
        }
        let (change, seats) = self
            .aside()
            .ok_or(StateFound(crate::state::StateFoundKind::NoChange))?;
        crate::slot::told(next, &seats, crate::TaskEnded::SetAside);
        next.say(crate::Said::SetAside(change));
        Ok(())
    }

    /// The change in the slot, whose land does not run, goes aside with no land: its id and the seats that held its tasks; none when no change is in the slot. What it was asked is owed again in its place, so the next look plans it on the tip as it then stands.
    pub(crate) fn aside(&mut self) -> Option<(ChangeId, Vec<SeatId>)> {
        let change = self.in_slot()?.change;
        let (id, owed) = (change.id, change.owed.clone());
        let seats = self.free_seats();
        self.clear_slot();
        let state = &mut self.state;
        state.edit_owed().again(owed);
        Some((id, seats))
    }

    /// Frees the seats that hold the tasks of the change in the slot, and gives them.
    fn free_seats(&mut self) -> Vec<SeatId> {
        let state = &mut self.state;
        state.seats.free_all(&mut state.clock)
    }
}

/// The change's tree `built`, built on the change's `input` over its `parent`, rebuilt on `tip`, which moved under it, before the record of what it lands: what it changed since its input replayed over the tip by [`trees::replayed_files`], each file it wrote as it holds it, its design text as the language takes it over the tip's design, its ids table as the rows it wrote and removed since its input, which sends the change back where the language takes none of it; and the rows the change wrote and removed of the ties table since its parent, its input's moved rows among them, applied to the tip's, or the change's rows of each link the tip changed too, which send the change back.
fn rebuilt_on<'r>(
    (parent, input): (&Snapshot<'_>, &Snapshot<'_>),
    built: &Snapshot<'_>,
    tip: &Snapshot<'r>,
    settled: &Settled,
) -> Result<Result<Snapshot<'r>, Unbuilt>, CarryError> {
    let replayed = (input, built);
    let files = match trees::replayed_files(tip, WrittenBy::Moved, replayed, settled)? {
        Ok(files) => files,
        Err(why) => {
            return Ok(Err(Unbuilt(crate::job::UnbuiltKind::Moved {
                paths: why.paths(),
                rows: Vec::new(),
            })));
        }
    };
    // A link both changed otherwise, or a table that holds markers, sends the change back as an overlapping file does.
    Ok(
        match trees::tied(files, &TiesEdited::between(parent, built)?)? {
            Ok(Tied::Rows(tree)) => Ok(tree),
            Ok(Tied::Met(met)) => Err(Unbuilt(crate::job::UnbuiltKind::Moved {
                paths: Vec::new(),
                rows: met.rows().rows().cloned().collect(),
            })),
            Err(_) => Err(Unbuilt(crate::job::UnbuiltKind::Moved {
                paths: vec![RepoPath::from(&fair_base::DesignFile::Ties)],
                rows: Vec::new(),
            })),
        },
    )
}
