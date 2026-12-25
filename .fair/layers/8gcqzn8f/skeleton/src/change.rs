use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use fair_base::{
    BlobId, CommitOrigin, ModelName, NamedPath, NodeKey, ObjectId, PartKey, RepoPath, Speaker,
    Versioned,
};
use fair_lang::{KindName, LayerName, NodeLabel};
use fair_layer::engine::{Made as _, Revision, Stage, StatedUnit as _};
use fair_layer::{Direction, Found, HandEdit, ShapeMoved, Stands, UnitKey};
use fair_project::{Compared, NewMessage, ProjectAt, ReadCommit, Repository, TreeFile, ViewCommit};
use fair_propagate::{CarryRecord, Edited, LayerUnit, Row, RowId, RowUse, Rows, Scope, Works};
use fair_schedule::{NewTasks, Plan, PlanAsk, PlanTile, SavedPlan};
use fair_ties::TiesEdit;
use serde::{Deserialize, Serialize};

use crate::engine::Indexes;
use crate::error::Carried;
use crate::owed::DueAsk;
use crate::state::{StateFoundKind, StateRead};
use crate::task::{TaskRun, Tasks};
use crate::{
    CarryError, Carrying, ChangeId, Engine, Fix, SeatId, StateFound, TaskId, TaskState, TaskView,
    TiesEdited, Unscoped,
};

/// Whether a cascade's edits all stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Standing {
    /// Every edit stands.
    Stands,
    /// Some edit may move the code.
    Carries,
}

/// A hand-edited output a cascade writes again from the design.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Intent {
    /// The output.
    pub(crate) path: RepoPath,
    /// Its blob as last carried, absent for an addition.
    pub(crate) was: Option<BlobId>,
    /// Its blob as the person left it.
    pub(crate) now: BlobId,
}

impl fair_base::Parts<ObjectId> for Intent {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// What an edit's landed backs leave its one forward carry: design edits that landed without their outputs, which that carry carries on with the edit's own, as a cascade.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cascade {
    /// The commit whose design it carries from.
    pub(crate) base: ViewCommit,
    /// Whether its edits stand.
    pub(crate) standing: Standing,
    /// The carry backs that landed among what it carries.
    pub(crate) backs: Vec<ReadCommit>,
    /// The outputs whose hand edits came from upstream, which stand as they are.
    pub(crate) stands: BTreeSet<RepoPath>,
    /// The design nodes carry backs carried from hand edits.
    pub(crate) carried: BTreeSet<fair_base::NodeKey>,
    /// Outputs removed by hand, which it writes nowhere again.
    pub(crate) removed: Vec<RepoPath>,
    /// The hand edits it writes again from the design.
    pub(crate) intent: Vec<Intent>,
    /// Where it stands on the decision on its blast.
    #[serde(default)]
    pub(crate) blast: Blast,
}

/// Where a cascade stands on the decision on its blast, which a person's edit's landed carry backs set off: it begins only once a person continues it, or the edit is reverted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Blast {
    /// No decision was asked of it.
    #[default]
    Unjudged,
    /// A person decides whether it runs, from the design nodes its plan changes and the tasks it would run.
    Asked {
        nodes: Vec<NodeLabel>,
        tasks: Vec<TaskView>,
    },
    /// It runs.
    Continued,
}

/// A person's edit of one output a change carries back or finishes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HandEdited {
    /// The output.
    pub(crate) path: RepoPath,
    /// The recorded edit or new file.
    #[serde(flatten)]
    pub(crate) blobs: fair_layer::engine::EditBlobs,
    /// Where the commits that made it came from: upstream, or a person here.
    pub(crate) origin: CommitOrigin,
}

impl HandEdited {
    pub(crate) fn hand<'a>(&'a self, repository: &'a Repository) -> HandEdit<'a> {
        todo!()
    }
}

/// The note a run's briefs carry, as the value its source makes it of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunNote {
    /// A person's words: a run's note, or the intent a person's override gives an edit it runs again.
    Asked(fair_base::SentWords),
    /// The failed checks' blocks on the paths a fix writes again.
    Failing(fair_run::Failing),
    /// The row a run applies, whose suggested edit the note quotes.
    Suggested(Row),
    /// An output departs from the design, which moved last, in the layer's words.
    DesignMoved(fair_layer::LayerWords),
    /// The user reverted an edit.
    Reverted,
    /// The check findings a page shows moved since its last land.
    FindingsMoved,
}

impl RunNote {
    /// The line a brief carries, each piece by its own teller: a person's words as sent, the checks' and a layer's or a row's teller's as told, and this crate's around them.
    pub(crate) fn words(&self) -> Vec<fair_layer::LayerWords> {
        todo!()
    }
}

/// What a run asks to write again, made by its cause's one maker and saved in its one form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rerun {
    /// The layers it names.
    pub(crate) layers: Vec<LayerName>,
    /// The outputs it names, each a file or a folder of them.
    pub(crate) paths: Vec<NamedPath>,
    /// The outputs of a landed edit an override asks for again, planned as edited by hand.
    pub(crate) span: Vec<RepoPath>,
    /// A note every task's brief carries.
    pub(crate) note: Option<RunNote>,
    /// It also takes every stale output.
    pub(crate) stale: bool,
    /// It forces no unit of its layers: only their stale units are carried.
    #[serde(default)]
    pub(crate) unforced: bool,
    /// The commit whose design it carries from, when not the tip's.
    pub(crate) base: Option<ViewCommit>,
    /// The row whose edit it applies.
    pub(crate) applies: Option<RowId>,
    /// A model in place of the project's.
    pub(crate) model: Option<ModelName>,
    /// Who asked it, none for a run the job's own work makes.
    #[serde(default)]
    pub(crate) by: Option<Speaker>,
}

impl Rerun {
    /// The run `by` asked of `layers` and `paths`, at `base`'s design when given, with `note` in every brief and `model` in place of the project's; none of either names every stale output.
    #[must_use]
    pub fn asked(
        by: Speaker,
        layers: Vec<LayerName>,
        paths: Vec<NamedPath>,
        base: Option<ViewCommit>,
        note: Option<fair_base::SentWords>,
        model: Option<ModelName>,
    ) -> Rerun {
        todo!()
    }

    /// Who asked it, none for a run the job's own work makes.
    #[must_use]
    pub(crate) fn by(&self) -> Option<Speaker> {
        todo!()
    }

    /// The run an override asks of a landed edit's outputs `span`, planned as edited by hand.
    pub(crate) fn again(span: Vec<RepoPath>, note: RunNote) -> Rerun {
        todo!()
    }

    /// The run of the files `paths` an answer or a follow leaves, with `note`.
    pub(crate) fn of_paths(paths: Vec<RepoPath>, note: RunNote) -> Rerun {
        todo!()
    }

    /// The run of the stale units of `layers`, with `note`: it forces none.
    pub(crate) fn stale_of(layers: Vec<LayerName>, note: RunNote) -> Rerun {
        todo!()
    }

    /// The run of every stale output an answer or a revert leaves, with `note`.
    pub(crate) fn stale(note: RunNote) -> Rerun {
        todo!()
    }

    /// The units its layers and paths reach in `works`, with those it forces; none where it names neither.
    fn scope(&self, works: &Works) -> Result<Option<Scope>, Unscoped> {
        todo!()
    }
}

/// A refused reproducer, retained outside the outputs with the worker's account of what it exposed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Discovery {
    pub(crate) owner: LayerUnit,
    pub(crate) path: RepoPath,
    pub(crate) blob: BlobId,
    pub(crate) source: ViewCommit,
    pub(crate) kept: ReadCommit,
    pub(crate) observation: fair_base::SentWords,
    #[serde(default)]
    pub(crate) additions: Vec<fair_base::SentWords>,
    /// Only the tip carrying this decision and its verification recheck.
    #[serde(default)]
    pub(crate) through: Option<ViewCommit>,
}

impl Discovery {
    /// A retry of the same source test, including one echoed while carrying its decision forward.
    pub(crate) fn repeats(&self, earlier: &Discovery) -> bool {
        todo!()
    }

    pub(crate) fn reports(&self) -> impl Iterator<Item = &fair_base::SentWords> {
        todo!()
    }

    pub(crate) fn deferred(&self, why: &str) -> Row {
        todo!()
    }

    pub(crate) fn citation(&self) -> String {
        todo!()
    }
}

/// What kind of change to plan, each with what only it needs; the edit under way, what its backs leave its forward carry and the pass are the state's own. Each ask owed waits in the owed work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Ask {
    /// Adopt outputs that exist and no carry reached.
    Import,
    /// The edit under way's one forward carry: its design edits, and those its landed backs left as a cascade, carried on to every output that reads them, and the rows of the ties table it moved, which stale and brief the units that read them.
    Carry,
    /// Decide a refused worker test without treating it as an edit to the project's outputs.
    Discovery(Box<Discovery>),
    /// Carry hand edits back to the design.
    Back {
        /// The edits of outputs.
        edits: Vec<HandEdited>,
        /// It carries back the person's edit of the ties table through the units of each row's judge that read its node.
        rows: bool,
    },
    /// Write outputs a person removed again, each as it was carried.
    Fresh {
        /// Each output with the blob the record carried it as and the mode it had before it was removed.
        restores: BTreeMap<RepoPath, TreeFile>,
    },
    /// Write outputs again as a run asks, scoped to what it names.
    Run(Rerun),
    /// Write again the outputs failed checks named, as a settle's [`Look::fix`](crate::Look::fix) gave them; its begin records what the fix wakes, which the begin of any other ask forgets.
    Fix(Fix),
    /// Decide the batches the pass left.
    Pass,
}

impl Ask {
    /// Whether it is a change of the edit under way, whose input writes the rows the follow moved and whose tasks read the rows the edit moved.
    pub(crate) fn carries_edit(&self) -> bool {
        todo!()
    }

    /// Whether a land of only its accepted tasks keeps the carry record true: a cascade, run or fix writes outputs from the design, each unit on its own, while a carry back or import records every edit it carries as one and a pass or restore lands a seeded tree whole.
    pub(crate) fn lands_accepted(&self) -> bool {
        todo!()
    }

    /// The hand edits it carries back.
    pub(crate) fn edits(&self) -> &[HandEdited] {
        todo!()
    }

    /// The fix a failed settle asked, for what it wakes.
    pub(crate) fn as_fix(&self) -> Option<&Fix> {
        todo!()
    }

    /// The run it asks for, a fix's among them.
    pub(crate) fn rerun(&self) -> Option<&Rerun> {
        todo!()
    }
}

/// What a plan is planned from beside the project it reads: the asks of the plan the change's restore asks again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlanFrom {
    pub(crate) force: BTreeSet<LayerUnit>,
    pub(crate) only: Option<Direction>,
    pub(crate) edited_paths: BTreeSet<RepoPath>,
    pub(crate) edited_units: BTreeSet<LayerUnit>,
    pub(crate) scope: Option<(BTreeSet<LayerUnit>, BTreeSet<LayerUnit>)>,
    pub(crate) carried_back: BTreeSet<PartKey>,
    /// For a cascade, a pass, or a direct edit over a carried base, the pre-existing stale/owed units at its base.
    pub(crate) behind: Option<BTreeSet<LayerUnit>>,
    /// Whether `behind` comes from a cascade or pass and should also absorb quiet row-only lag.
    #[serde(default)]
    pub(crate) quiet_behind: bool,
    pub(crate) upstream: bool,
    /// The outputs no task may write: under a cascade, each own output of a unit of a layer that stands with an edit, where every own output of the unit stands.
    pub(crate) blocked: BTreeSet<RepoPath>,
    /// The hand-edited outputs a cascade's intents rework.
    #[serde(default)]
    pub(crate) reworks: Vec<RepoPath>,
}

impl PlanFrom {
    /// The plan ask of this over `at`, whose design diff from before is `parts.changes`.
    pub(crate) fn ask<'a>(&'a self, engine: &'a Engine, parts: &'a PlanParts<'a>) -> PlanAsk<'a> {
        todo!()
    }
}

/// The values a plan ask borrows that a plan's inputs read.
pub(crate) struct PlanParts<'a> {
    pub(crate) at: &'a Revision<'a>,
    pub(crate) changes: &'a [fair_lang::Described],
    pub(crate) record: &'a CarryRecord,
    pub(crate) settled: &'a [fair_schedule::SettledTile],
    pub(crate) indexes: &'a BTreeMap<KindName, &'a fair_layer::Index>,
    pub(crate) rows: &'a TiesEdit,
    pub(crate) was: Option<&'a Works>,
    pub(crate) edited: Edited,
    pub(crate) scope: Option<Scope>,
    /// The nodes of the open `unchanged:` rows at the input, whose code waits on a person.
    pub(crate) waits: BTreeSet<NodeKey>,
}

impl<'a> PlanParts<'a> {
    /// The parts of `from` over `at`, with `indexes` each kind's code index, `rows` the rows of the ties table the edit under way moved that the change carries, and `was` the works over the table the edit began from when it moved some.
    pub(crate) fn of(
        from: &PlanFrom,
        at: &'a Revision<'a>,
        (changes, record): (&'a [fair_lang::Described], &'a CarryRecord),
        settled: &'a [fair_schedule::SettledTile],
        indexes: &'a BTreeMap<KindName, &'a fair_layer::Index>,
        (rows, was): (&'a TiesEdit, Option<&'a Works>),
        waits: BTreeSet<NodeKey>,
    ) -> PlanParts<'a> {
        todo!()
    }
}

/// What a change's land leaves for the work after it, which a restart resumes with the land.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Leaves {
    pub(crate) cascade: Option<Cascade>,
    pub(crate) owes_pass: bool,
    pub(crate) finished: Vec<RepoPath>,
    /// It is a dropped change's land, which holds rows only, none of the change's results.
    pub(crate) dropped: bool,
    /// The after-land change of the ties table the engine holds back as the land leaves it: the state's, grown by what this land held while the person's checkout held an edit of the table, and none once a land applied it.
    pub(crate) ties_held: Option<TiesEdited>,
    /// Who asked the run it carries, when one did.
    #[serde(default)]
    pub(crate) by: Option<Speaker>,
}

/// What a task's steps were built on, and the commit they left, which its result is judged against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskBase {
    /// The commit the steps were built on.
    pub(crate) base: ReadCommit,
    /// The commit the steps left, which a worker's kept edits are over.
    pub(crate) steps: ReadCommit,
}

/// The change in the slot with its plan in the form `P` takes: what it is, set at its begin, and its plan. The slot's part saves what it is; the plan's tiles, what it accepted and each of its tasks with its plan entry are parts apart.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound(serialize = "", deserialize = "P: Default"))]
pub(crate) struct Change<P> {
    pub(crate) id: ChangeId,
    /// What it was asked, in its place in the owed work.
    #[serde(deserialize_with = "crate::owed::read_ask")]
    pub(crate) owed: DueAsk,
    /// The commit it began on.
    pub(crate) parent: ViewCommit,
    /// Its input: the parent with each kind's derived files.
    pub(crate) input: ReadCommit,
    /// The commit whose design is the design before it.
    pub(crate) before: ViewCommit,
    /// The rows of the ties table the edit under way moved that it carries, a person's and the follow's: the table from the edit's start to its input, whose moved rows the input wrote; none for a change of no edit.
    pub(crate) rows: Option<TiesEdited>,
    pub(crate) from: PlanFrom,
    /// Its plan, whose tiles the state saves under a key of their own.
    #[serde(skip)]
    pub(crate) plan: P,
    /// The model each layer's tasks run on, as the settings named them when it was planned.
    pub(crate) models: BTreeMap<LayerName, ModelName>,
    /// The model its tasks run on in place of the project's.
    pub(crate) model: Option<ModelName>,
    /// What its tasks read alike of its input and ask, read once; not saved, since they give it again.
    #[serde(skip)]
    read: InputRead,
}

/// What the change in the slot accepted, one part: the input with each accepted result, the shapes results moved, each of which wakes what refers to it once in the change, the units a shape woke, which no later shape wakes again, and the per-stage post-carry adversarial audit state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Accepts {
    pub(crate) accepted: Option<ReadCommit>,
    pub(crate) shapes_seen: BTreeSet<ShapeMoved>,
    pub(crate) chained: BTreeSet<LayerUnit>,
    /// Stages whose forward-carry tasks accepted and whose layer opts into post-carry adversarial
    /// auditing once every task of that stage closes.
    #[serde(default)]
    pub(crate) audit_candidates: BTreeSet<crate::StageKey>,
    /// Per-stage progress through the automatic post-carry critic and consolidator cycle.
    #[serde(default)]
    pub(crate) audited: BTreeMap<crate::StageKey, crate::audit::AuditProgress>,
    /// Number of post-carry audit cycles started per stage in this change (1-indexed once the
    /// first critic spawns; defaults to 0 for states saved before cycle tracking).
    #[serde(default)]
    pub(crate) audit_cycles: BTreeMap<crate::StageKey, u32>,
}

impl Accepts {
    /// Whether every stage marked as an audit candidate has completed its audit cycle.
    pub(crate) fn audits_done(&self) -> bool {
        todo!()
    }

    /// Current 1-indexed audit cycle for `stage` (0 before its first critic, 1 for states saved
    /// with an `audited` entry before `audit_cycles` existed).
    pub(crate) fn audit_cycle(&self, stage: &crate::StageKey) -> u32 {
        todo!()
    }
}

/// What a change's tasks read alike, each the first time one asks, shared by every copy of the state: the rows open at its input, which no task writes, its ask's hand edits, and the rows of the ties table the edit moved that it carries, as a layer reads them.
#[derive(Clone, Default)]
pub(crate) struct InputRead(Arc<InputHeld>);

#[derive(Default)]
struct InputHeld {
    rows: OnceLock<Rows>,
    ties: OnceLock<TiesEdit>,
    record: OnceLock<CarryRecord>,
}

impl InputRead {
    /// What a change reads, the rows of the ties table it carries read already as `ties`.
    fn with_ties(ties: TiesEdit) -> InputRead {
        todo!()
    }
}

/// It holds reads of the change's input.
impl std::fmt::Debug for InputRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// The value `cell` holds, made by `read` the first time.
pub(crate) fn read_once<T>(
    cell: &OnceLock<T>,
    read: impl FnOnce() -> Result<T, CarryError>,
) -> Result<&T, CarryError> {
    todo!()
}

impl<P> Change<P> {
    /// What kind of change it is.
    pub(crate) fn ask(&self) -> &Ask {
        todo!()
    }

    /// The rows open at its input, read once.
    pub(crate) fn open_rows(&self, repository: &Repository) -> Result<&Rows, CarryError> {
        todo!()
    }

    /// The carry record shared by all task inputs. Each task checks its
    /// agreements against the revision including the results accepted so far.
    pub(crate) fn input_record(
        &self,
        engine: &Engine,
        tree: &fair_project::Snapshot<'_>,
    ) -> Result<&CarryRecord, CarryError> {
        todo!()
    }

    /// Its ask's hand edits as a layer reads them, each file read as the layer asks.
    pub(crate) fn hand_edits<'a>(&'a self, repository: &'a Repository) -> Vec<HandEdit<'a>> {
        todo!()
    }

    /// The rows of the ties table the edit under way moved that it carries, read once; none for a change of no edit. Each task's input takes those that reach its units by [`fair_propagate::Work::rows_of`].
    pub(crate) fn ties_edited(&self, repository: &Repository) -> Result<&TiesEdit, CarryError> {
        todo!()
    }

    /// Each commit it names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        todo!()
    }
}

impl Change<SavedPlan> {
    /// The change with its plan read again over its input, its `tasks` and `indexes` (each kind's saved code index), with `editing` the edit under way, and moved to what the works its accepts' rows wake read over `accepted`, what it accepted, as its accepts moved it.
    pub(crate) fn restore(
        self,
        engine: &Engine,
        repository: &Repository,
        (editing, accepted): (&crate::reading::Editing, Option<&ReadCommit>),
        tasks: &Tasks,
        indexes: &BTreeMap<KindName, &fair_layer::Index>,
        found: &Found,
    ) -> Result<Change<Plan>, CarryError> {
        todo!()
    }
}

impl Change<Plan> {
    /// The stage of task `id` of `tasks`.
    pub(crate) fn stage_of(&self, id: TaskId, tasks: &Tasks) -> Option<&Stage> {
        todo!()
    }

    /// Each task as a status shows it, with its run in `tasks`.
    pub(crate) fn views(&self, tasks: &Tasks) -> Vec<TaskView> {
        todo!()
    }
}

/// The change in the slot, read with what it accepted and each of its tasks.
#[derive(Clone, Copy)]
pub(crate) struct InSlot<'c> {
    pub(crate) change: &'c Change<Plan>,
    pub(crate) accepts: &'c Accepts,
    pub(crate) accepted: &'c ReadCommit,
    pub(crate) tasks: &'c Tasks,
}

impl InSlot<'_> {
    /// Whether every task is closed and every audited stage finished its audit cycle.
    pub(crate) fn done(&self) -> bool {
        todo!()
    }

    /// Stages whose post-carry audit cycle has not finished: every `audit_candidates` stage not
    /// yet at [`crate::audit::AuditProgress::Done`], plus any `Audits`-enabled stage holding an
    /// open non-audit forward-carry task that has not reached `Done`.
    pub(crate) fn pending_audit_stages(&self) -> BTreeSet<crate::StageKey> {
        todo!()
    }

    /// Whether the change can land what it accepted, or why not: its ask lands in part, and a task of it has an accepted result.
    pub(crate) fn lands_accepted(&self) -> Result<(), StateFound> {
        todo!()
    }

    /// The task `id`'s run, or why there is none.
    pub(crate) fn run(&self, id: TaskId) -> Result<&TaskRun, StateFound> {
        todo!()
    }

    /// The accepted task whose result last wrote `path`, by the order of their accepts.
    pub(crate) fn written_by(&self, path: &RepoPath) -> Option<TaskId> {
        todo!()
    }
}

/// A planned change before it begins.
#[derive(Clone, Debug)]
pub(crate) struct Planned {
    change: Box<Change<Plan>>,
    tasks: NewTasks,
    accepted: ReadCommit,
    nodes: Vec<NodeLabel>,
}

impl Planned {
    /// The design nodes it asks the outputs to carry, as a person reads them.
    pub(crate) fn changed_nodes(&self) -> Vec<NodeLabel> {
        todo!()
    }

    /// Its tasks, none started.
    pub(crate) fn tasks(&self) -> Vec<TaskView> {
        todo!()
    }
}

/// Each value a read makes names the objects it built, which the host holds from gc until a move takes the value or the host drops it.
impl fair_base::Parts<ObjectId> for Planned {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// What a plan gave.
#[derive(Clone, Debug)]
pub(crate) enum Plans {
    /// A change to read and begin.
    Planned(Box<Planned>),
    /// Nothing to do, and why.
    Nothing(Box<Unplanned>),
}

/// A plan that gave no change, read off the owner: its ask and why. The owed work moves past its ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unplanned {
    ask: DueAsk,
    why: NoChange,
}

impl Unplanned {
    /// Why it gave no change.
    #[must_use]
    pub(crate) fn why(&self) -> &NoChange {
        todo!()
    }
}

/// Why a plan gave no change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoChange {
    /// A change of one direction found no task of it.
    NoTask(Direction),
    /// A run has no scope.
    Unscoped(Unscoped),
    /// The pass leaves nothing to land: no row decided with no worker and no batch.
    NoBatch,
    /// These design files do not read, so the units of what they say are unknown.
    Unread(Vec<fair_base::DesignPath>),
}

/// Where the change slot stands: the public projection of its one machine. A land of its change is the land machine's to say.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, fair_base::Leaf,
)]
#[serde(transparent)]
pub struct Phase(pub(crate) PhaseKind);

/// Each phase of the change slot.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, fair_base::Leaf,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PhaseKind {
    /// No change holds the slot and no reader reads.
    Free,
    /// The reader reads the commits past the tip.
    Reading,
    /// A change's tasks run, or its land runs.
    Running,
    /// A change is dropped, its files discarded, and its land of rows only is to land.
    Dropped,
    /// A change's land met a conflict a person decides.
    Conflicted,
}

/// A person reads a phase as one plain word.
impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// The change in the slot, as status reads it.
#[derive(Clone, Copy)]
pub struct ChangeView<'c> {
    slot: InSlot<'c>,
}

/// It shows its id.
impl std::fmt::Debug for ChangeView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl<'c> ChangeView<'c> {
    /// The view of `slot`.
    pub(crate) fn of(slot: InSlot<'c>) -> ChangeView<'c> {
        todo!()
    }

    /// Its id.
    #[must_use]
    pub fn id(&self) -> ChangeId {
        todo!()
    }

    /// The commit it began on.
    #[must_use]
    pub(crate) fn parent(&self) -> &'c ViewCommit {
        todo!()
    }

    /// Its input with each result it accepted so far, which a review of the running change reads.
    #[must_use]
    pub(crate) fn accepted(&self) -> &'c ReadCommit {
        todo!()
    }

    /// Its tasks.
    #[must_use]
    pub(crate) fn tasks(&self) -> Vec<TaskView> {
        todo!()
    }
}

/// Who judges a person's edit of the ties table, by the one rule that picks a row's judge ([`fair_layer::RowRoles::judges_over`]): the units of each row's judge that carries back and that read its node, which the edit carries back through; and each node of a row no such unit reaches, none for a row of no node, which the engine words.
pub(crate) struct RowsJudged {
    pub(crate) units: BTreeSet<LayerUnit>,
    pub(crate) unjudged: BTreeSet<Option<NodeKey>>,
}

impl RowsJudged {
    /// Who judges `edit` among the units of `works` at `at`, in one pass over `edit`'s rows using each stage's node index: a removed row whose node the design no longer states, or whose node declares a deliverable or a check, is cleanup rather than a hand edit to carry back. A node `compared` settles was compared with its rows as they are, so nobody judges them.
    pub(crate) fn of(
        works: &Works,
        edit: &TiesEdit,
        at: &ProjectAt<'_>,
        compared: &Compared<'_>,
    ) -> RowsJudged {
        todo!()
    }
}

/// The units the cascade `cascade` forces at `at`, its input, with `works` the works there: every unit of each stage whose layer says a person's removal of the outputs of its deliverable the cascade removed runs it all.
fn forced_units(
    at: &Revision<'_>,
    works: &Works,
    cascade: &crate::Cascade,
) -> Result<BTreeSet<LayerUnit>, CarryError> {
    todo!()
}

/// What each hand edit of `edits` names: the units each writer stage tells finer than the file, or each writer stage's own units when it tells none (and the path itself when no stage writes it).
fn edited_of(
    repository: &Repository,
    at: &Revision<'_>,
    works: &Works,
    edits: &[HandEdited],
) -> Result<Edited, CarryError> {
    todo!()
}

/// Planning a change through a tracked state read.
impl<'c> StateRead<'c> {
    /// Plans `ask` on `parent` from this state: the edit under way, what its backs left its forward carry, the settled tiles, the pass, the tip's index, and the open stops, whose holds' units it leaves out. Read off the owner. The change's input it builds holds each kind's derived files over the parent, and for every change of the edit under way, the rows of the ties table the follow moved, written where their code went until they land.
    #[expect(
        clippy::too_many_lines,
        reason = "each kind of ask states what its plan reads in one match"
    )]
    pub(crate) fn plan(
        &self,
        engine: &Engine,
        repository: &Repository,
        owed: DueAsk,
        parent: &ViewCommit,
    ) -> Result<Plans, CarryError> {
        todo!()
    }

    /// The code index the state keeps, each kind's read once for every copy of the state.
    pub(crate) fn indexes(&self, repository: &Repository) -> Result<Indexes<'c>, CarryError> {
        todo!()
    }

    /// What stands of the edit `ask` carries: the edit under way's, and for its forward carry after landed backs, the paths those backs left standing too, the whole only when both stand whole.
    pub(crate) fn stands_of(&self, ask: &Ask) -> Stands {
        todo!()
    }
}

/// Asking whether a run has a scope before it is owed.
impl Carrying {
    /// Why `rerun` has no scope in the works of HEAD as a plan of it reads them now; none where it has one, or where HEAD's design does not read, which its plan says.
    ///
    /// # Errors
    /// The repository or a layer fails.
    pub fn unscoped(
        &self,
        engine: &Engine,
        repository: &Repository,
        rerun: &Rerun,
    ) -> Result<Option<Unscoped>, CarryError> {
        todo!()
    }
}

/// The tree a plan over `parent` reads: `parent` with each kind's derived files written, and whether it writes any.
fn plan_input<'r>(
    engine: &Engine,
    parent: fair_project::Snapshot<'r>,
) -> Result<(fair_project::Snapshot<'r>, bool), CarryError> {
    todo!()
}

/// Beginning a change.
impl Carrying {
    /// Whether `planned` waits on a blast decision before it begins, asked now and said: the first plan of a cascade a person's edit's landed carry backs set off, when it changes design nodes and has tasks. False for any other plan.
    pub(crate) fn blast_of(&mut self, planned: &Planned, next: &mut crate::slot::Next) -> bool {
        todo!()
    }

    /// The blast decision the owed cascade waits on, while one is asked.
    pub(crate) fn blast_decision(&self) -> Option<crate::slot::Decision> {
        todo!()
    }

    /// A person continued the cascade the blast decision holds, so its plan begins. Refused unless one is asked.
    pub(crate) fn continue_cascade(&mut self) -> Result<(), StateFound> {
        todo!()
    }

    /// Whether `row`, which `task`'s worker reported, says an edit cannot be met on a change that carries back or finishes a person's hand edits, which then waits on a person's decision and says so.
    pub(crate) fn uncarried(
        &mut self,
        task: TaskId,
        row: &Row,
        next: &mut crate::slot::Next,
    ) -> bool {
        todo!()
    }

    /// A person let the edit `task` could not carry give way: the seat whose worker goes on, none when no seat holds the task now. Refused unless such a decision is open.
    pub(crate) fn go_on(&mut self, task: TaskId) -> Result<Option<SeatId>, StateFound> {
        todo!()
    }

    /// Whether the owed cascade waits on its blast decision.
    pub(crate) fn blast_holds(&self) -> bool {
        todo!()
    }

    /// Begins `planned` in the free slot under the id the next change takes, each of its tasks a part of its own that waits; its tiles settle, the seats follow the tiles that inherit theirs, and the idle seats no plan keeps are given to retire. The owed work moves past its ask ([`crate::owed::Owed::began`]). Only a current plan's readout reaches here, read over a free slot.
    pub(crate) fn begin(&mut self, planned: Planned) -> (ChangeId, Vec<SeatId>) {
        todo!()
    }

    /// A plan gave nothing, so the owed work moves past its ask, and the edit ends once it owes no more and no change runs; a pass with nothing to land ends.
    pub(crate) fn unplanned(&mut self, unplanned: &Unplanned) {
        todo!()
    }

    /// The change in the slot, in any state, with what it accepted and its tasks.
    pub(crate) fn in_slot(&self) -> Option<InSlot<'_>> {
        todo!()
    }

    /// The change in the slot, or why there is none.
    pub(crate) fn slot_change(&self) -> Result<InSlot<'_>, StateFound> {
        todo!()
    }

    /// The running change, while its tasks may move: in the slot, and no land of it runs.
    pub(crate) fn running(&self) -> Result<InSlot<'_>, StateFound> {
        todo!()
    }

    /// Whether the land in flight is the change's in the slot.
    pub(crate) fn change_landing(&self) -> bool {
        todo!()
    }
}

/// The own outputs of each unit of a layer that stands with an edit whose own file outputs all stand in `stands`, which no task of a cascade writes: they stand as the edit left them.
fn standing_outputs(works: &Works, stands: &BTreeSet<RepoPath>) -> BTreeSet<RepoPath> {
    todo!()
}

/// The tracked outputs of layers that apply behind rows (`applies` non-empty): a cascade whose whole edit stands leaves them as they are and lets `at_land` count their units carried and open a behind row.
fn standing_tracked(
    works: &Works,
    shared: &dyn fair_base::Files,
) -> Result<BTreeSet<RepoPath>, CarryError> {
    todo!()
}

/// The commit over `input` with each output of `restores` written again as the file it was carried as, each by the stage that wrote it.
fn restored(
    repository: &Repository,
    record: &CarryRecord,
    restores: &BTreeMap<RepoPath, TreeFile>,
    input: &ReadCommit,
) -> Result<ReadCommit, CarryError> {
    todo!()
}

/// The unit keys of `units` in `stage`.
pub(crate) fn in_stage(units: &BTreeSet<LayerUnit>, stage: &Stage) -> BTreeSet<UnitKey> {
    todo!()
}

/// Deliverables holding any part whose presence or content changed between `before` and `now`.
fn touched_deliverables(
    now: &fair_lang::Design,
    before: &fair_lang::Design,
    changes: &[fair_lang::Described],
) -> BTreeSet<NodeKey> {
    todo!()
}

/// Pre-existing owed (stale or unrealized) units at `before_tree` outside `touched` deliverables, skipped by forward carries and restores so unrelated deliverables do not wake.
fn unchanged_behind(
    engine: &Engine,
    before_tree: &fair_project::Snapshot<'_>,
    found: &Found,
    touched: &BTreeSet<NodeKey>,
) -> Result<Option<BTreeSet<LayerUnit>>, CarryError> {
    todo!()
}
