use std::collections::{BTreeMap, BTreeSet};

use fair_base::{BlobId, Files, NodeKey, RepoPath};
use fair_lang::Design;
use fair_layer::engine::{EditBlobs, LayerInUse, Made as _, Revision, Stage, StatedUnit as _};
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
        todo!()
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
        todo!()
    }

    /// `tree` with each layer's `at_land` over it in turn, each of which reads what those before it wrote.
    fn each_at<'r>(
        &mut self,
        engine: &Engine,
        parts: &LandParts<'_>,
        (mut tree, works): (Snapshot<'r>, &Works),
        found: &Found,
    ) -> Result<Snapshot<'r>, CarryError> {
        todo!()
    }

    /// The inputs each unit of `stage` is carried from, as the land records them so far.
    fn carried_of(&self, stage: &Stage) -> BTreeMap<UnitKey, fair_base::Digest> {
        todo!()
    }

    /// The units of `stage` a cascade moves the design past: each of `work` not carried at its present inputs, as the land records them so far, that was not stale at the cascade's base, `stale_at_base`; none for any other change.
    fn behind_of(
        &self,
        stage: &Stage,
        work: &fair_propagate::Work,
        stale_at_base: Option<&BTreeSet<LayerUnit>>,
    ) -> BTreeSet<UnitKey> {
        todo!()
    }

    /// Takes what a layer's `at_land` noted and counted carried for `stage`, each unit at its inputs in `work`, and gives the files it writes.
    fn take_at(
        &mut self,
        stage: &Stage,
        work: &fair_propagate::Work,
        at: &fair_layer::engine::Wrote<fair_layer::AtLanding>,
    ) -> Writes {
        todo!()
    }

    /// Takes what a layer's `after_land` noted for `stage`, and gives the files it writes.
    fn take_after(
        &mut self,
        stage: &Stage,
        after: &fair_layer::engine::Wrote<fair_layer::AfterLanding>,
    ) -> Writes {
        todo!()
    }
}

/// `tree` with the file of each of `edits` as it was carried.
fn before_edits<'r>(
    tree: &Snapshot<'r>,
    edits: &[(&RepoPath, EditBlobs)],
) -> Result<Snapshot<'r>, CarryError> {
    todo!()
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
        todo!()
    }
}

/// The rows of each `must` rule of `was` that the carry back `change` landed rewritten or removed in the design diff, so it does not pass unseen.
fn must_rewritten(change: ChangeId, was: &Design, changes: &[fair_lang::Described]) -> Vec<Row> {
    todo!()
}

/// A supervisor-visible notice row when a carry back `change` lands without editing any `.fair` design node, so the carry record moving forward without a design update does not pass unseen.
fn back_no_design_edit(change: ChangeId, ask: &Ask) -> Option<Row> {
    todo!()
}

/// The row of what a layer could not write at a land.
fn refused_row(stage: &Stage, text: &crate::LayerWords) -> Row {
    todo!()
}

/// The paths `tree` holds under `dir`.
fn paths_under(tree: &Snapshot<'_>, dir: &fair_base::RepoDir) -> Result<Vec<RepoPath>, CarryError> {
    todo!()
}

/// The paths of `written` that land as a commit of their own after the rest, as the repository's layout allows: those `owners` gives a stage whose layer's facts say it lands apart, when the edit under way stands whole and the change writes something else too.
fn apart_of(
    repository: &Repository,
    stands: &Stands,
    written: &Diff,
    owners: &BTreeMap<RepoPath, Stage>,
) -> Vec<RepoPath> {
    todo!()
}

/// The design nodes the carry back `change` carried from hand edits to their outputs, landed from `parent` to `staged`, whose shape those outputs hold since the edits came from them: each node the land changed, when every accepted task's layer says the edits keep its outputs' shape; none else.
fn carried_back(
    slot: InSlot<'_>,
    staged: &Revision<'_>,
    parent: &Snapshot<'_>,
) -> Result<BTreeSet<NodeKey>, CarryError> {
    todo!()
}

/// What kind of change `ask` lands as: a forward carry that carries on what landed backs left, `owed`, lands as a cascade.
fn kind_of(ask: &Ask, owed: Option<&Cascade>) -> LandKind {
    todo!()
}

/// Each output `record` says `stage` wrote that no unit of `works` writes any more, outside the stage's kept part.
fn unwritten<'r>(
    record: &'r CarryRecord,
    stage: &'r Stage,
    works: &'r Works,
) -> impl Iterator<Item = (&'r RepoPath, &'r fair_propagate::CarriedOutput)> {
    todo!()
}

/// Of the outputs `stage` wrote that no unit of `works` writes any more, those whose file in `input` still holds its carried blob.
fn leftover_of(
    record: &CarryRecord,
    stage: &Stage,
    works: &Works,
    input: &Snapshot<'_>,
) -> Result<BTreeSet<RepoPath>, CarryError> {
    todo!()
}

/// The land of the stages the record holds whose deliverables the landed design lacks: of the outputs only that stage wrote that no unit of `works` writes, those that still hold their carried blob, and its kept part; and the rows their layers note of the others it leaves in the tree.
fn removals(
    change: ChangeId,
    landed: &Snapshot<'_>,
    works: &Works,
    record: &mut CarryRecord,
    noted: &mut Vec<Row>,
) -> Result<BTreeMap<Stage, Writes>, CarryError> {
    todo!()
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
        todo!()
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
        todo!()
    }

    /// The land's message: what kind of change the change in `slot` is and its id, its tasks' summaries and the lines of the edit's readings, with the cause trailer; and the cause.
    fn message(&self, slot: InSlot<'_>, dropped: bool) -> (NewMessage, Cause<LandReason>) {
        todo!()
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
        todo!()
    }
}

impl Carrying {
    /// The change in the slot landed, or closed at its begin, leaving `leaves`: the slot frees, and what the land leaves stands; a landed change of the edit under way ends it once the edit owes no more. Gives the idle seats no plan keeps, which the host retires.
    pub(crate) fn change_landed(&mut self, leaves: Leaves) -> Vec<SeatId> {
        todo!()
    }

    /// Git refused the change's land over a person's edits of `paths`: the change waits on a person, who builds it again or sets it aside.
    pub(crate) fn conflicted(
        &mut self,
        paths: Vec<fair_base::RepoPath>,
        next: &mut crate::slot::Next,
    ) {
        todo!()
    }

    /// A person chose to build the land again: the change runs again, or for a dropped change's land, it builds again what the change leaves. Refused unless its land conflicted.
    pub(crate) fn rebuild(&mut self) -> Result<(), StateFound> {
        todo!()
    }

    /// Drops the running change: its tasks stop and every file they wrote is discarded, accepted results included; its land, which holds only rows and the carry record, waits to build and land. Gives its id and the seats that held its tasks. Refused unless a change runs and no land of it does.
    pub(crate) fn drop_change(&mut self) -> Result<(ChangeId, Vec<SeatId>), StateFound> {
        todo!()
    }

    /// Ends the running change keeping what it accepted: each task not closed is unfinished, so the change is done and its ordinary land carries its accepted tasks' results and leaves the unfinished tasks' units owed. Gives its id and the seats that held its tasks. Refused unless a change runs, no land of it does, and [`InSlot::lands_accepted`] holds.
    pub(crate) fn land_accepted(&mut self) -> Result<(ChangeId, Vec<SeatId>), StateFound> {
        todo!()
    }

    /// A person sets the change in the slot aside with no land, telling its seated workers and saying so. Refused while its land runs, or with no change in the slot.
    pub(crate) fn set_aside(&mut self, next: &mut crate::slot::Next) -> Result<(), StateFound> {
        todo!()
    }

    /// The change in the slot, whose land does not run, goes aside with no land: its id and the seats that held its tasks; none when no change is in the slot. What it was asked is owed again in its place, so the next look plans it on the tip as it then stands.
    pub(crate) fn aside(&mut self) -> Option<(ChangeId, Vec<SeatId>)> {
        todo!()
    }

    /// Frees the seats that hold the tasks of the change in the slot, and gives them.
    fn free_seats(&mut self) -> Vec<SeatId> {
        todo!()
    }
}

/// The change's tree `built`, built on the change's `input` over its `parent`, rebuilt on `tip`, which moved under it, before the record of what it lands: what it changed since its input replayed over the tip by [`trees::replayed_files`], each file it wrote as it holds it, its design text as the language takes it over the tip's design, its ids table as the rows it wrote and removed since its input, which sends the change back where the language takes none of it; and the rows the change wrote and removed of the ties table since its parent, its input's moved rows among them, applied to the tip's, or the change's rows of each link the tip changed too, which send the change back.
fn rebuilt_on<'r>(
    (parent, input): (&Snapshot<'_>, &Snapshot<'_>),
    built: &Snapshot<'_>,
    tip: &Snapshot<'r>,
    settled: &Settled,
) -> Result<Result<Snapshot<'r>, Unbuilt>, CarryError> {
    todo!()
}
