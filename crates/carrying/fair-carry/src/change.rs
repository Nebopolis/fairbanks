use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use fair_base::{
    BlobId, CommitOrigin, ModelName, NamedPath, NodeKey, ObjectId, PartKey, RepoPath, Speaker,
    Versioned,
};
use fair_lang::{LayerName, NodeLabel};
use fair_layer::engine::{Batch, Made as _, Revision, Stage, StatedUnit as _};
use fair_layer::{Direction, Found, HandEdit, ShapeMoved, Stands, UnitKey};
use fair_project::{Compared, NewMessage, ProjectAt, ReadCommit, Repository, TreeFile, ViewCommit};
use fair_propagate::{CarryRecord, Edited, LayerUnit, Row, RowId, RowUse, Rows, Scope, Works};
use fair_schedule::{NewTasks, Plan, PlanAsk, PlanTile, SavedPlan};
use fair_ties::TiesEdit;
use serde::{Deserialize, Serialize};

use crate::designing::{DesignRound, RoundCompared};
use crate::error::Carried;
use crate::mismatch::Rewritten;
use crate::owed::DueAsk;
use crate::state::{StateFoundKind, StateRead};
use crate::task::{TaskRun, Tasks};
use crate::{
    CarryError, Carrying, ChangeId, Engine, Fix, SeatId, StateFound, TaskId, TaskState, TaskView,
    TiesEdited, Unscoped, WhatIsWrong,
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
        for blob in self.was.iter().chain([&self.now]) {
            each(blob.object());
        }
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
        HandEdit::made((&self.path, &self.blobs, repository))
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
    /// The code was seen to depart from its design, and a reviewer says what this run writes again is wrong.
    Mismatched(Vec<crate::mismatch::Wrong>),
}

impl RunNote {
    /// The line a brief carries, each piece by its own teller: a person's words as sent, the checks' and a layer's or a row's teller's as told, and this crate's around them.
    pub(crate) fn words(&self) -> Vec<fair_layer::LayerWords> {
        const FROM_DESIGN: &str = "Write these outputs from the design as it stands.";
        match self {
            RunNote::Asked(words) => vec![words.clone().into()],
            RunNote::Failing(failing) => vec![
                fair_base::said!("The project's checks fail in what this run writes again:"),
                fair_base::OwnWords::words(failing).widen(),
            ],
            RunNote::Suggested(row) => vec![row.suggested().clone()],
            RunNote::DesignMoved(what) => vec![
                what.clone(),
                fair_base::said!(". The design moved last, so write this output from it."),
            ],
            RunNote::Reverted => vec![fair_base::said!(&format!(
                "The user reverted an edit. {FROM_DESIGN}"
            ))],
            RunNote::FindingsMoved => vec![fair_base::said!(
                "The check findings a page shows moved since its last land."
            )],
            RunNote::Mismatched(wrong) => {
                let mut words = vec![fair_base::said!(
                    "The code was seen to depart from its design, and the design is right."
                )];
                for each in wrong {
                    let side = match each.what {
                        Rewritten::Recording => "What records the code's steps",
                        Rewritten::Code => "The code",
                    };
                    let line = format!("\n- {}\n  {side} is wrong: ", each.line);
                    words.extend([fair_base::said!(&line), each.why.clone()]);
                }
                words
            }
        }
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
        Rerun {
            stale: layers.is_empty() && paths.is_empty(),
            layers,
            paths,
            base,
            note: note.map(RunNote::Asked),
            model,
            by: Some(by),
            ..Rerun::default()
        }
    }

    /// Who asked it, none for a run the job's own work makes.
    #[must_use]
    pub(crate) fn by(&self) -> Option<Speaker> {
        self.by
    }

    /// The run an override asks of a landed edit's outputs `span`, planned as edited by hand.
    pub(crate) fn again(span: Vec<RepoPath>, note: RunNote) -> Rerun {
        Rerun {
            span,
            note: Some(note),
            ..Rerun::default()
        }
    }

    /// The run of the files `paths` an answer or a follow leaves, with `note`.
    pub(crate) fn of_paths(paths: Vec<RepoPath>, note: RunNote) -> Rerun {
        Rerun {
            paths: paths.into_iter().map(NamedPath::from).collect(),
            note: Some(note),
            ..Rerun::default()
        }
    }

    /// The run of the stale units of `layers`, with `note`: it forces none.
    pub(crate) fn stale_of(layers: Vec<LayerName>, note: RunNote) -> Rerun {
        Rerun {
            layers,
            note: Some(note),
            unforced: true,
            ..Rerun::default()
        }
    }

    /// The run of every stale output an answer or a revert leaves, with `note`.
    pub(crate) fn stale(note: RunNote) -> Rerun {
        Rerun {
            note: Some(note),
            stale: true,
            ..Rerun::default()
        }
    }

    /// The units its layers and paths reach in `works`, with those it forces; none where it names neither.
    fn scope(&self, works: &Works) -> Result<Option<Scope>, Unscoped> {
        if self.paths.is_empty() && self.layers.is_empty() {
            return Ok(None);
        }
        let mut scope = works.scope(&self.paths, &self.layers)?;
        if self.unforced {
            scope.forced.clear();
        }
        Ok(Some(scope))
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
        self.owner == earlier.owner
            && self.blob == earlier.blob
            && self.path == earlier.path
            && (self.source == earlier.source || earlier.through.as_ref() == Some(&self.source))
    }

    pub(crate) fn reports(&self) -> impl Iterator<Item = &fair_base::SentWords> {
        std::iter::once(&self.observation)
            .chain(&self.additions)
            .filter(|report| !report.is_blank())
    }

    pub(crate) fn deferred(&self, why: &str) -> Row {
        let text = format!(
            "{} Deferred because {why}. Worker report: {}",
            self.citation(),
            self.reports()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        );
        let note = fair_layer::Noted::new(
            &fair_propagate::kinds::DROPPED,
            fair_layer::RowAt::Path(self.path.clone()),
            fair_base::FindingKind::NOT_CARRIED,
            fair_base::said!(&text),
        );
        fair_propagate::row_of_noted(&note.detailed(self.kept.id()))
    }

    pub(crate) fn citation(&self) -> String {
        format!(
            "Worker discovery in `{}` at {} (reproducer {}:{}).",
            self.path,
            self.source.id(),
            self.kept.id(),
            self.path
        )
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
    /// Do a round of the work on a design.
    Design(DesignRound),
}

impl Ask {
    /// Whether it is a change of the edit under way, whose input writes the rows the follow moved and whose tasks read the rows the edit moved.
    pub(crate) fn carries_edit(&self) -> bool {
        matches!(self, Ask::Carry | Ask::Back { .. } | Ask::Fresh { .. })
    }

    /// Whether a land of only its accepted tasks keeps the carry record true: a cascade, run or fix writes outputs from the design, each unit on its own, while a carry back or import records every edit it carries as one and a pass or restore lands a seeded tree whole.
    pub(crate) fn lands_accepted(&self) -> bool {
        matches!(self, Ask::Carry | Ask::Run(_) | Ask::Fix(_))
    }

    /// The hand edits it carries back.
    pub(crate) fn edits(&self) -> &[HandEdited] {
        match self {
            Ask::Back { edits, .. } => edits,
            Ask::Discovery(_)
            | Ask::Import
            | Ask::Carry
            | Ask::Fresh { .. }
            | Ask::Run(_)
            | Ask::Fix(_)
            | Ask::Pass
            | Ask::Design(_) => &[],
        }
    }

    /// The fix a failed settle asked, for what it wakes.
    pub(crate) fn as_fix(&self) -> Option<&Fix> {
        if let Ask::Fix(fix) = self {
            Some(fix)
        } else {
            None
        }
    }

    /// The run it asks for, a fix's among them.
    pub(crate) fn rerun(&self) -> Option<&Rerun> {
        match self {
            Ask::Run(rerun) => Some(rerun),
            Ask::Fix(fix) => Some(fix.rerun()),
            Ask::Discovery(_)
            | Ask::Import
            | Ask::Carry
            | Ask::Back { .. }
            | Ask::Fresh { .. }
            | Ask::Pass
            | Ask::Design(_) => None,
        }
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
        PlanAsk {
            layers: engine.layers(),
            at: parts.at,
            changes: parts.changes,
            record: parts.record,
            settled: parts.settled,
            force: &self.force,
            only: self.only,
            edited: &parts.edited,
            blocked: &self.blocked,
            scope: parts.scope.as_ref(),
            carried_back: &self.carried_back,
            rows: parts.rows,
            was: parts.was,
            behind: self.behind.as_ref(),
            quiet_behind: self.quiet_behind,
            upstream: self.upstream,
            reworks: &self.reworks,
            waits: &parts.waits,
        }
    }
}

/// The values a plan ask borrows that a plan's inputs read.
pub(crate) struct PlanParts<'a> {
    pub(crate) at: &'a Revision<'a>,
    pub(crate) changes: &'a [fair_lang::Described],
    pub(crate) record: &'a CarryRecord,
    pub(crate) settled: &'a [fair_schedule::SettledTile],
    pub(crate) rows: &'a TiesEdit,
    pub(crate) was: Option<&'a Works>,
    pub(crate) edited: Edited,
    pub(crate) scope: Option<Scope>,
    /// The nodes of the open `unchanged:` rows at the input, whose code waits on a person.
    pub(crate) waits: BTreeSet<NodeKey>,
}

impl<'a> PlanParts<'a> {
    /// The parts of `from` over `at`, with `rows` the rows of the ties table the edit under way moved that the change carries, and `was` the works over the table the edit began from when it moved some.
    pub(crate) fn of(
        from: &PlanFrom,
        at: &'a Revision<'a>,
        (changes, record): (&'a [fair_lang::Described], &'a CarryRecord),
        settled: &'a [fair_schedule::SettledTile],
        (rows, was): (&'a TiesEdit, Option<&'a Works>),
        waits: BTreeSet<NodeKey>,
    ) -> PlanParts<'a> {
        PlanParts {
            at,
            changes,
            record,
            settled,
            rows,
            was,
            waits,
            edited: Edited {
                paths: from.edited_paths.clone(),
                units: from.edited_units.clone(),
            },
            scope: from
                .scope
                .clone()
                .map(|(units, forced)| Scope { units, forced }),
        }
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
    /// What its workers did as they compared nodes with their code, where they did.
    #[serde(default)]
    pub(crate) round: Option<RoundCompared>,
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
        self.audit_candidates
            .iter()
            .all(|stage| self.audited.get(stage) == Some(&crate::audit::AuditProgress::Done))
    }

    /// Current 1-indexed audit cycle for `stage` (0 before its first critic, 1 for states saved
    /// with an `audited` entry before `audit_cycles` existed).
    pub(crate) fn audit_cycle(&self, stage: &crate::StageKey) -> u32 {
        self.audit_cycles
            .get(stage)
            .copied()
            .unwrap_or_else(|| u32::from(self.audited.contains_key(stage)))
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
        let read = InputRead::default();
        let _ = read.0.ties.set(ties);
        read
    }
}

/// It holds reads of the change's input.
impl std::fmt::Debug for InputRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InputRead")
    }
}

/// The value `cell` holds, made by `read` the first time.
pub(crate) fn read_once<T>(
    cell: &OnceLock<T>,
    read: impl FnOnce() -> Result<T, CarryError>,
) -> Result<&T, CarryError> {
    if let Some(value) = cell.get() {
        return Ok(value);
    }
    let value = read()?;
    Ok(cell.get_or_init(|| value))
}

impl<P> Change<P> {
    /// What kind of change it is.
    pub(crate) fn ask(&self) -> &Ask {
        self.owed.ask()
    }

    /// The rows open at its input, read once.
    pub(crate) fn open_rows(&self, repository: &Repository) -> Result<&Rows, CarryError> {
        read_once(&self.read.0.rows, || {
            Ok(Rows::at(&repository.at(&self.input)?)?.rows)
        })
    }

    /// The carry record shared by all task inputs. Each task checks its
    /// agreements against the revision including the results accepted so far.
    pub(crate) fn input_record(
        &self,
        engine: &Engine,
        tree: &fair_project::Snapshot<'_>,
    ) -> Result<&CarryRecord, CarryError> {
        read_once(&self.read.0.record, || {
            Ok(CarryRecord::at(tree, engine.layers())?)
        })
    }

    /// Its ask's hand edits as a layer reads them, each file read as the layer asks.
    pub(crate) fn hand_edits<'a>(&'a self, repository: &'a Repository) -> Vec<HandEdit<'a>> {
        (self.ask().edits().iter())
            .map(|edit| edit.hand(repository))
            .collect()
    }

    /// The rows of the ties table the edit under way moved that it carries, read once; none for a change of no edit. Each task's input takes those that reach its units by [`fair_propagate::Work::rows_of`].
    pub(crate) fn ties_edited(&self, repository: &Repository) -> Result<&TiesEdit, CarryError> {
        read_once(&self.read.0.ties, || match &self.rows {
            Some(edited) => edited.read(repository),
            None => Ok(TiesEdit::new()),
        })
    }

    /// Each commit it names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        each(&self.parent);
        each(&self.input);
        each(&self.before);
    }
}

impl Change<SavedPlan> {
    /// The change with its plan read again over its input, its `tasks`, with `editing` the edit under way, and moved to what the works its accepts' rows wake read over `accepted`, what it accepted, as its accepts moved it.
    pub(crate) fn restore(
        self,
        engine: &Engine,
        repository: &Repository,
        (editing, accepted): (&crate::reading::Editing, Option<&ReadCommit>),
        tasks: &Tasks,
        found: &Found,
    ) -> Result<Change<Plan>, CarryError> {
        let Self {
            id,
            owed,
            parent,
            input: input_commit,
            before: before_commit,
            rows: edited_rows,
            from,
            plan: saved_plan,
            models,
            model,
            read,
        } = self;
        let input = repository.at(&input_commit)?;
        let before = repository.at(&before_commit)?;
        let at = engine.read(input.at()?, found);
        let record = CarryRecord::at(&input, engine.layers())?;
        let changes = at.at().design().changes(before.design()?);
        let mut plan = {
            let rows = read_once(&read.0.ties, || match &edited_rows {
                Some(edited) => edited.read(repository),
                None => Ok(TiesEdit::new()),
            })?;
            let was = editing.works_before(engine, repository, rows, found)?;
            let waits = record.unchanged(&Rows::at(&input)?.rows, &at)?;
            let parts = PlanParts::of(
                &from,
                &at,
                (&changes, &record),
                &[],
                (rows, was.as_ref()),
                waits,
            );
            let ask = from.ask(engine, &parts);
            saved_plan
                .restore(&ask, tasks)
                .map_err(CarryError::from_schedule)?
        };
        if let Some(accepted) = accepted.filter(|accepted| **accepted != input_commit) {
            let accepted = repository.at(accepted)?;
            let accepted_at = engine.read(accepted.at()?, found);
            let moved = crate::trees::rows_since(&accepted, &input)?;
            let now = crate::task::waking_works(&accepted_at, plan.works(), &moved, None)?;
            plan.reread_all(&now);
        }
        Ok(Change {
            id,
            owed,
            parent,
            input: input_commit,
            before: before_commit,
            rows: edited_rows,
            from,
            plan,
            models,
            model,
            read,
        })
    }
}

impl Change<Plan> {
    /// The stage of task `id` of `tasks`.
    pub(crate) fn stage_of(&self, id: TaskId, tasks: &Tasks) -> Option<&Stage> {
        self.plan.tile_of(id, tasks).map(PlanTile::stage)
    }

    /// Each task as a status shows it, with its run in `tasks`.
    pub(crate) fn views(&self, tasks: &Tasks) -> Vec<TaskView> {
        (tasks.iter())
            .filter_map(|(id, run)| {
                let task = run.entry();
                let tile = self.plan.task_tile(task)?;
                Some(TaskView {
                    id,
                    stage: tile.stage().key(),
                    tile: tile.key().clone(),
                    direction: task.direction(),
                    why: task.why().to_vec(),
                    state: run.state().clone(),
                    summary: run.summary().clone(),
                })
            })
            .collect()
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
        self.tasks.all_closed() && self.accepts.audits_done()
    }

    /// Stages whose post-carry audit cycle has not finished: every `audit_candidates` stage not
    /// yet at [`crate::audit::AuditProgress::Done`], plus any `Audits`-enabled stage holding an
    /// open non-audit forward-carry task that has not reached `Done`.
    pub(crate) fn pending_audit_stages(&self) -> BTreeSet<crate::StageKey> {
        let is_done = |stage: &crate::StageKey| {
            self.accepts.audited.get(stage) == Some(&crate::audit::AuditProgress::Done)
        };
        let mut pending: BTreeSet<crate::StageKey> = self
            .accepts
            .audit_candidates
            .iter()
            .filter(|stage| !is_done(stage))
            .cloned()
            .collect();
        for stage in self.change.plan.open_auditing_carry_stages(self.tasks) {
            if !is_done(&stage) {
                pending.insert(stage);
            }
        }
        pending
    }

    /// Whether the change can land what it accepted, or why not: its ask lands in part, and a task of it has an accepted result.
    pub(crate) fn lands_accepted(&self) -> Result<(), StateFound> {
        if !self.change.ask().lands_accepted() {
            return Err(StateFound(StateFoundKind::LandsWhole));
        }
        if (self.tasks.iter()).any(|(_, run)| run.state().carries()) {
            Ok(())
        } else {
            Err(StateFound(StateFoundKind::NoneAccepted))
        }
    }

    /// The task `id`'s run, or why there is none.
    pub(crate) fn run(&self, id: TaskId) -> Result<&TaskRun, StateFound> {
        self.tasks.get(id).ok_or(StateFound(StateFoundKind::NoTask))
    }

    /// The accepted task whose result last wrote `path`, by the order of their accepts.
    pub(crate) fn written_by(&self, path: &RepoPath) -> Option<TaskId> {
        self.tasks.written_by(path)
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
        self.nodes.clone()
    }

    /// Its tasks, none started.
    pub(crate) fn tasks(&self) -> Vec<TaskView> {
        let plan = &self.change.plan;
        (self.tasks.iter())
            .filter_map(|(id, task)| {
                let tile = plan.task_tile(task)?;
                Some(TaskView {
                    id,
                    stage: tile.stage().key(),
                    tile: tile.key().clone(),
                    direction: task.direction(),
                    why: task.why().to_vec(),
                    state: TaskState::Waiting,
                    summary: fair_base::SentWords::default(),
                })
            })
            .collect()
    }
}

/// Each value a read makes names the objects it built, which the host holds from gc until a move takes the value or the host drops it.
impl fair_base::Parts<ObjectId> for Planned {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        each(self.change.input.id().object());
        each(self.change.before.id().object());
        each(self.accepted.id().object());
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
        &self.why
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
    /// The branch moved since a round of work on the design was cut, so a quiet tip cuts it again.
    Recut,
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
        f.write_str(match self.0 {
            PhaseKind::Free => "free",
            PhaseKind::Reading => "reading",
            PhaseKind::Running => "running",
            PhaseKind::Dropped => "dropped",
            PhaseKind::Conflicted => "conflicted",
        })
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
        f.debug_struct("ChangeView")
            .field("id", &self.slot.change.id)
            .finish_non_exhaustive()
    }
}

impl<'c> ChangeView<'c> {
    /// The view of `slot`.
    pub(crate) fn of(slot: InSlot<'c>) -> ChangeView<'c> {
        ChangeView { slot }
    }

    /// Its id.
    #[must_use]
    pub fn id(&self) -> ChangeId {
        self.slot.change.id
    }

    /// The commit it began on.
    #[must_use]
    pub(crate) fn parent(&self) -> &'c ViewCommit {
        &self.slot.change.parent
    }

    /// Its input with each result it accepted so far, which a review of the running change reads.
    #[must_use]
    pub(crate) fn accepted(&self) -> &'c ReadCommit {
        self.slot.accepted
    }

    /// Its tasks.
    #[must_use]
    pub(crate) fn tasks(&self) -> Vec<TaskView> {
        self.slot.change.views(self.slot.tasks)
    }
}

/// Who judges a person's edit of the ties table, by the one rule that picks a row's judge ([`fair_layer::RowRoles::judges_over`]): the units of each row's judge that carries back and that read its node, which the edit carries back through; and each node of a row no such unit reaches, none for a row of no node, which the engine words.
pub(crate) struct RowsJudged {
    pub(crate) units: BTreeSet<LayerUnit>,
    pub(crate) unjudged: BTreeSet<Option<NodeKey>>,
    /// Each node whose row such a unit judges, after that unit's deliverable.
    pub(crate) pairs: BTreeSet<(NodeKey, NodeKey)>,
}

impl RowsJudged {
    /// Who judges `edit` among the units of `works` at `at`, in one pass over `edit`'s rows using each stage's node index: a removed row whose node the design no longer states, or whose node declares a deliverable or a check, is cleanup rather than a hand edit to carry back. A node `compared` settles was compared with its rows as they are, so nobody judges them.
    pub(crate) fn of(
        works: &Works,
        edit: &TiesEdit,
        at: &ProjectAt<'_>,
        compared: &Compared<'_>,
    ) -> RowsJudged {
        let design = at.design();
        if edit.is_empty() {
            return RowsJudged {
                units: BTreeSet::new(),
                unjudged: BTreeSet::new(),
                pairs: BTreeSet::new(),
            };
        }
        let judges: Vec<_> = works
            .iter()
            .filter(|(stage, _)| stage.layer.carries_back())
            .collect();
        let mut units = BTreeSet::new();
        let mut unjudged = BTreeSet::new();
        let mut pairs = BTreeSet::new();
        let rows = edit
            .removed()
            .filter(|tie| {
                tie.node().is_none_or(|node| {
                    design.node(node).is_some() && !design.deliverables().declares(&node)
                })
            })
            .chain(edit.written())
            .filter(|tie| tie.node().is_none_or(|node| !compared.settles(node)));
        for tie in rows {
            let mut any = false;
            if let Some(node) = tie.node() {
                for (stage, work) in &judges {
                    if !work.takes_row(RowUse::Judges, tie) {
                        continue;
                    }
                    let reached = work.units_reaching(node);
                    if !reached.is_empty() {
                        any = true;
                        pairs.insert((stage.deliverable, node));
                        for unit in reached {
                            units.insert(LayerUnit::of(stage, unit.clone()));
                        }
                    }
                }
            }
            if !any {
                unjudged.insert(tie.node());
            }
        }
        RowsJudged {
            units,
            unjudged,
            pairs,
        }
    }
}

/// The units the cascade `cascade` forces at `at`, its input, with `works` the works there: every unit of each stage whose layer says a person's removal of the outputs of its deliverable the cascade removed runs it all.
fn forced_units(
    at: &Revision<'_>,
    works: &Works,
    cascade: &crate::Cascade,
) -> Result<BTreeSet<LayerUnit>, CarryError> {
    let mut forced = BTreeSet::new();
    for stage_at in at.stages() {
        let stage = stage_at.stage();
        let removed = works.paths_of(stage.deliverable).paths(&cascade.removed);
        let runs = (stage_at.forced(&removed))
            .map_err(|e| CarryError(Carried::Layer(stage.layer.name().clone(), e)))?;
        if let (true, Some(work)) = (runs, works.get(stage)) {
            forced.extend(
                work.units()
                    .keys()
                    .map(|unit| LayerUnit::of(stage, unit.clone())),
            );
        }
    }
    Ok(forced)
}

/// What each hand edit of `edits` names: the units each writer stage tells finer than the file, or each writer stage's own units when it tells none (and the path itself when no stage writes it).
fn edited_of(
    repository: &Repository,
    at: &Revision<'_>,
    works: &Works,
    edits: &[HandEdited],
) -> Result<Edited, CarryError> {
    let mut edited = Edited::default();
    for edit in edits {
        let hand = edit.hand(repository);
        let writers = works.writers(&edit.path);
        let stages: BTreeSet<&Stage> = writers.iter().map(|(stage, _)| *stage).collect();
        if stages.is_empty() {
            edited.paths.insert(edit.path.clone());
            continue;
        }
        for stage in stages {
            let failed = |e| CarryError(Carried::Layer(stage.layer.name().clone(), e));
            let named = match at.stage(stage) {
                Some(stage_at) => stage_at.units_of_edit(&hand).map_err(failed)?,
                None => None,
            };
            match named {
                Some(named) => {
                    for key in named {
                        edited.units.insert(LayerUnit::of(stage, key));
                    }
                }
                None => {
                    for (writer_stage, unit) in &writers {
                        if *writer_stage == stage {
                            edited.units.insert(LayerUnit::of(stage, (*unit).clone()));
                        }
                    }
                }
            }
        }
    }
    Ok(edited)
}

/// Planning a change through a tracked state read.
impl<'c> StateRead<'c> {
    /// Plans `ask` on `parent` from this state: the edit under way, what its backs left its forward carry, the settled tiles, the pass, and the open stops, whose holds' units it leaves out. Read off the owner. The change's input it builds holds each kind's derived files over the parent, and for every change of the edit under way, the rows of the ties table the follow moved, written where their code went until they land.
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
        let nothing = |why| {
            Ok(Plans::Nothing(Box::new(Unplanned {
                ask: owed.clone(),
                why,
            })))
        };
        let ask = owed.ask();
        if matches!(ask, Ask::Design(round) if round.tip != *parent) {
            return nothing(NoChange::Recut);
        }
        let edit = self.edit();
        let before_commit = match ask {
            Ask::Carry => edit
                .editing
                .from()
                .or_else(|| edit.owed.as_ref().map(|cascade| &cascade.base))
                .unwrap_or(parent)
                .clone(),
            Ask::Fresh { .. } => edit.editing.from().unwrap_or(parent).clone(),
            Ask::Run(rerun) => rerun.base.clone().unwrap_or_else(|| parent.clone()),
            _ => parent.clone(),
        };
        let parent_tree = repository.at(parent)?;
        let parent_rows = crate::trees::rows_blob(&parent_tree)?;
        let (input_tree, writes_derived) = plan_input(engine, parent_tree)?;
        let input_tree = if ask.carries_edit() {
            (edit.editing).moved_rows(input_tree)?
        } else {
            input_tree
        };
        let moves_rows = crate::trees::rows_blob(&input_tree)? != parent_rows;
        let input = repository.commit_of(
            &input_tree,
            &[parent],
            &NewMessage::new("fair: change input"),
        )?;
        let before_tree = repository.at(&before_commit)?;
        let edit_from = (edit.editing.from()).filter(|_| ask.carries_edit());
        let rows = match edit_from {
            Some(from) => Some(TiesEdited::between(&repository.at(from)?, &input_tree)?),
            None => None,
        };
        let ties = match &rows {
            Some(rows) => rows.read(repository)?,
            None => TiesEdit::new(),
        };
        let found = self.found();
        let at = engine.read(input_tree.at()?, found);
        // A design file that does not read would read as its nodes removed, so nothing is planned until it reads.
        let unread = at.at().design().unread();
        if !unread.is_empty() {
            return nothing(NoChange::Unread(unread.to_vec()));
        }
        let record = CarryRecord::at(&input_tree, engine.layers())?;
        let was = if ask.carries_edit() {
            edit.editing
                .works_before(engine, repository, &ties, found)?
        } else {
            None
        };
        let mut works = Engine::works(&at)?;
        if let Some(was) = &was {
            works.read_before(was);
        }
        let before_design = before_tree.design()?;
        let changes = at.at().design().changes(before_design);
        let mut from = PlanFrom::default();
        let mut standing_behind = false;
        match ask {
            Ask::Import => from.only = Some(Direction::Import),
            Ask::Discovery(found) => {
                from.only = Some(Direction::Back);
                from.edited_units.insert(found.owner.clone());
            }
            Ask::Back { edits, rows } => {
                from.only = Some(Direction::Back);
                from.upstream = !edits.is_empty() && edits.iter().all(|e| e.origin.stands());
                if *rows {
                    let person = edit.editing.rows_edited(repository)?;
                    let compared = at.at().compared().map_err(crate::trees::unreadable)?;
                    (from.edited_units)
                        .extend(RowsJudged::of(&works, &person, at.at(), &compared).units);
                }
            }
            Ask::Carry => {
                if let Some(cascade) = &edit.owed {
                    from.carried_back = cascade
                        .carried
                        .iter()
                        .map(|key| PartKey::Section(*key))
                        .collect();
                    let base_tree = repository.at(&cascade.base)?;
                    let base_record = CarryRecord::at(&base_tree, engine.layers())?;
                    let base_rev = engine.read(base_tree.at()?, found);
                    let base_works = Engine::works(&base_rev)?;
                    let base_waits =
                        base_record.unchanged(&Rows::at(&base_tree)?.rows, &base_rev)?;
                    let base_unrealized = base_works.unrealized(&base_rev, &base_waits)?;
                    from.behind = Some(base_works.owed(&base_record, &base_unrealized));
                    from.quiet_behind = true;
                    from.blocked = standing_outputs(&works, &cascade.stands);
                    if edit.editing.stands().whole && cascade.standing == Standing::Stands {
                        let shared = repository.code_files(parent)?;
                        let tracked = standing_tracked(&works, &*shared)?;
                        if !tracked.is_empty() {
                            let stale_now = works.stale_units(&record);
                            let stale_base = from.behind.as_ref();
                            standing_behind = stale_now.iter().any(|at| {
                                !stale_base.is_some_and(|b| b.contains(at))
                                    && works.unit(at).is_some_and(|unit| {
                                        tracked.iter().any(|path| unit.writes(path))
                                    })
                            });
                            from.blocked.extend(tracked);
                        }
                    }
                    from.force = forced_units(&at, &works, cascade)?;
                    from.reworks = (cascade.intent.iter())
                        .map(|intent| intent.path.clone())
                        .collect();
                } else if !changes.is_empty()
                    && edit
                        .editing
                        .from()
                        .is_some_and(|from_commit| from_commit != parent)
                {
                    let touched = touched_deliverables(at.at().design(), before_design, &changes);
                    from.behind = unchanged_behind(engine, &before_tree, found, &touched)?;
                }
            }
            Ask::Run(_) | Ask::Fix(_) => {
                if let Some(rerun) = ask.rerun() {
                    let pass = (engine.passes()).find(|layer| rerun.layers.contains(layer.name()));
                    if let Some(pass) = pass
                        && (rerun.layers.len() > 1 || !rerun.paths.is_empty())
                    {
                        return Err(CarryError(Carried::PassRunsAlone(pass.name().clone())));
                    }
                    match rerun.scope(&works) {
                        Ok(scope) => from.scope = scope.map(|scope| (scope.units, scope.forced)),
                        Err(unscoped) => return nothing(NoChange::Unscoped(unscoped)),
                    }
                    // A landed edit's outputs are carried again from the override, never carried back as a person's edit.
                    if !rerun.span.is_empty() {
                        from.edited_paths = rerun.span.iter().cloned().collect();
                        from.only = Some(Direction::Carry);
                    }
                }
            }
            Ask::Pass | Ask::Design(_) => {
                from.behind = Some(works.stale_units(&record));
                from.quiet_behind = true;
            }
            Ask::Fresh { restores } => {
                if !restores.is_empty() || !changes.is_empty() {
                    let mut touched =
                        touched_deliverables(at.at().design(), before_design, &changes);
                    for path in restores.keys() {
                        for (stage, _) in works.writers(path) {
                            touched.insert(stage.deliverable);
                        }
                    }
                    from.behind = unchanged_behind(engine, &before_tree, found, &touched)?;
                }
            }
        }
        if !ask.edits().is_empty() {
            let edited = edited_of(repository, &at, &works, ask.edits())?;
            from.edited_paths = edited.paths;
            from.edited_units.extend(edited.units);
        }
        let settled = &self.job().settled;
        let waits = record.unchanged(&Rows::at(&input_tree)?.rows, &at)?;
        let parts = PlanParts::of(
            &from,
            &at,
            (&changes, &record),
            settled,
            (&ties, was.as_ref()),
            waits,
        );
        let (plan, tasks) = match ask {
            Ask::Pass | Ask::Design(_) => {
                let batches: Vec<Batch> = if let Ask::Design(round) = ask {
                    round.batches.clone()
                } else {
                    let left = self.owed().pass_left();
                    if left.batches.is_empty() && left.decided.is_none() {
                        return nothing(NoChange::NoBatch);
                    }
                    (left.batches.iter())
                        .take(crate::pass::PASS_CHANGE_BATCHES)
                        .cloned()
                        .collect()
                };
                let mut plan = Plan::of_works(&at, works).map_err(CarryError::from_schedule)?;
                let mut tasks = NewTasks::default();
                let mut pass_works = BTreeMap::new();
                let mut seen = BTreeSet::new();
                for batch in &batches {
                    let stage = batch.stage();
                    if !seen.insert(stage) {
                        continue;
                    }
                    if let Some((live, work)) = fair_propagate::Work::at_key(&at, stage)? {
                        pass_works.insert(live, work);
                    }
                }
                (plan.add_pass(batches, pass_works, &mut tasks))
                    .map_err(CarryError::from_schedule)?;
                (plan, tasks)
            }
            _ => Plan::of(&from.ask(engine, &parts), works).map_err(CarryError::from_schedule)?,
        };
        // A change with no task still lands outputs written again, what a pass decided, a standing cascade's tracked behind outputs, the rows an edit's commits moved, derived files whose contents changed, and the removal of a stage the record holds whose deliverable the design lost.
        let removes = (record.stages().iter()).any(|stage| {
            at.at()
                .design()
                .deliverables()
                .get(&stage.deliverable)
                .is_none()
        });
        let writes = match ask {
            Ask::Fresh { .. } => true,
            Ask::Pass => self.owed().pass_decided().is_some(),
            Ask::Carry => moves_rows || standing_behind || writes_derived,
            _ => moves_rows,
        };
        if tasks.is_empty() && !writes && !removes {
            let direction = from.only.unwrap_or(Direction::Carry);
            return nothing(NoChange::NoTask(direction));
        }
        let settings = input_tree.settings()?;
        let nodes: Vec<NodeLabel> = (changes.iter())
            .filter_map(|described| described.changed_node().map(|node| node.label.clone()))
            .collect();
        let model = ask.rerun().and_then(|rerun| rerun.model.clone());
        let accepted = match ask {
            Ask::Fresh { restores } => restored(repository, &record, restores, &input)?,
            Ask::Pass => self.pass_decided(repository, &input)?,
            _ => input.clone(),
        };
        let change = Change {
            id: self.job().next(),
            owed,
            parent: parent.clone(),
            input,
            before: before_commit,
            rows,
            from,
            plan,
            models: settings.models.clone(),
            model,
            read: InputRead::with_ties(ties),
        };
        Ok(Plans::Planned(Box::new(Planned {
            change: Box::new(change),
            tasks,
            accepted,
            nodes,
        })))
    }

    /// The code index a result of `layer` is judged with, read once for every copy of the state; none where the state keeps none, or where `layer` says nothing of who refers to what.
    pub(crate) fn index_of(
        &self,
        repository: &Repository,
        layer: &fair_layer::engine::LayerInUse,
    ) -> Result<Option<&'c fair_layer::Index>, CarryError> {
        if !layer.tracks_referrers() {
            return Ok(None);
        }
        Ok(match self.index() {
            Some(index) => index.indexes(repository)?.get(layer.kind()),
            None => None,
        })
    }

    /// What stands of the edit `ask` carries: the edit under way's, and for its forward carry after landed backs, the paths those backs left standing too, the whole only when both stand whole.
    pub(crate) fn stands_of(&self, ask: &Ask) -> Stands {
        let edit = self.edit();
        let stands = edit.editing.stands();
        match (ask, &edit.owed) {
            (Ask::Carry, Some(cascade)) => Stands {
                whole: stands.whole && cascade.standing == Standing::Stands,
                paths: (stands.paths.iter())
                    .chain(&cascade.stands)
                    .cloned()
                    .collect(),
            },
            _ => stands,
        }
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
        let (input, _) = plan_input(engine, repository.at(&repository.head()?)?)?;
        let at = engine.read(input.at()?, StateRead::new(&self.state).found());
        if !at.at().design().unread().is_empty() {
            return Ok(None);
        }
        Ok(rerun.scope(&Engine::works(&at)?).err())
    }

    /// Why the files a reviewer's `answers` say are wrong cannot be written again; none where a unit writes each, or where they name none.
    ///
    /// # Errors
    /// The repository or a layer fails.
    pub fn unwritten<'a>(
        &self,
        engine: &Engine,
        repository: &Repository,
        answers: impl Iterator<Item = &'a WhatIsWrong>,
    ) -> Result<Option<Unscoped>, CarryError> {
        let paths: Vec<NamedPath> = answers
            .flat_map(WhatIsWrong::files)
            .cloned()
            .map(NamedPath::from)
            .collect();
        if paths.is_empty() {
            return Ok(None);
        }
        let run = Rerun {
            paths,
            ..Rerun::default()
        };
        self.unscoped(engine, repository, &run)
    }
}

/// The tree a plan over `parent` reads: `parent` with each kind's derived files written, and whether it writes any.
fn plan_input<'r>(
    engine: &Engine,
    parent: fair_project::Snapshot<'r>,
) -> Result<(fair_project::Snapshot<'r>, bool), CarryError> {
    Ok(match crate::trees::derived(engine.layers(), &parent)? {
        Some(derived) => (derived, true),
        None => (parent, false),
    })
}

/// Beginning a change.
impl Carrying {
    /// Whether `planned` waits on a blast decision before it begins, asked now and said: the first plan of a cascade a person's edit's landed carry backs set off, when it changes design nodes and has tasks. False for any other plan.
    pub(crate) fn blast_of(&mut self, planned: &Planned, next: &mut crate::slot::Next) -> bool {
        let edit = &self.state.edit;
        let Some(first) = edit.editing.persons().into_iter().next() else {
            return false;
        };
        if !matches!(planned.change.ask(), Ask::Carry) {
            return false;
        }
        let Some(cascade) = edit.owed.as_ref() else {
            return false;
        };
        if cascade.blast != Blast::Unjudged || cascade.backs.is_empty() {
            return false;
        }
        let (nodes, tasks) = (planned.changed_nodes(), planned.tasks());
        if nodes.is_empty() || tasks.is_empty() {
            return false;
        }
        let edit = self.state.edit.edit(&mut self.state.clock);
        if let Some(cascade) = &mut edit.owed {
            cascade.blast = Blast::Asked { nodes, tasks };
        }
        next.say(crate::Said::BlastAsked { commit: first });
        true
    }

    /// The blast decision the owed cascade waits on, while one is asked.
    pub(crate) fn blast_decision(&self) -> Option<crate::slot::Decision> {
        let edit = &self.state.edit;
        let cascade = edit.owed.as_ref()?;
        let Blast::Asked { nodes, tasks } = &cascade.blast else {
            return None;
        };
        Some(crate::slot::Decision::Blast {
            nodes: nodes.clone(),
            tasks: tasks.clone(),
            commits: edit.editing.persons(),
            backs: cascade.backs.clone(),
        })
    }

    /// A person continued the cascade the blast decision holds, so its plan begins. Refused unless one is asked.
    pub(crate) fn continue_cascade(&mut self) -> Result<(), StateFound> {
        if !self.blast_holds() {
            return Err(StateFound(StateFoundKind::NoBlast));
        }
        let edit = self.state.edit.edit(&mut self.state.clock);
        if let Some(cascade) = &mut edit.owed {
            cascade.blast = Blast::Continued;
        }
        Ok(())
    }

    /// Whether `row`, which `task`'s worker reported, says an edit cannot be met on a change that carries back or finishes a person's hand edits, which then waits on a person's decision and says so.
    pub(crate) fn uncarried(
        &mut self,
        task: TaskId,
        row: &Row,
        next: &mut crate::slot::Next,
    ) -> bool {
        if self
            .state
            .tasks
            .get(task)
            .is_some_and(|run| run.entry().audit().is_some())
        {
            return false;
        }
        let persons = !self.state.edit.editing.persons().is_empty();
        let change = (self.in_slot())
            .filter(|slot| !slot.change.ask().edits().is_empty())
            .map(|slot| slot.change.id);
        let Some(change) = change.filter(|_| row.kind().unsatisfiable() && persons) else {
            return false;
        };
        self.state.tasks.update(task, &mut self.state.clock, |run| {
            run.uncarried = Some(row.clone());
        });
        next.say(crate::Said::Uncarried { change, task });
        true
    }

    /// A person let the edit `task` could not carry give way: the seat whose worker goes on, none when no seat holds the task now. Refused unless such a decision is open.
    pub(crate) fn go_on(&mut self, task: TaskId) -> Result<Option<SeatId>, StateFound> {
        if (self.state.tasks.get(task)).is_none_or(|run| run.uncarried.is_none()) {
            return Err(StateFound(StateFoundKind::NoTaskDecision));
        }
        self.state.tasks.update(task, &mut self.state.clock, |run| {
            run.uncarried = None;
            run.departures = fair_project::Departures::default();
        });
        self.advance_audit();
        Ok(self.state.seats.of_task(task))
    }

    /// Whether the owed cascade waits on its blast decision.
    pub(crate) fn blast_holds(&self) -> bool {
        (self.state.edit.owed.as_ref())
            .is_some_and(|cascade| matches!(cascade.blast, Blast::Asked { .. }))
    }

    /// Begins `planned` in the free slot under the id the next change takes, each of its tasks a part of its own that waits; its tiles settle, the seats follow the tiles that inherit theirs, and the idle seats no plan keeps are given to retire. The owed work moves past its ask ([`crate::owed::Owed::began`]). Only a current plan's readout reaches here, read over a free slot.
    pub(crate) fn begin(&mut self, planned: Planned) -> (ChangeId, Vec<SeatId>) {
        let Planned {
            change,
            tasks,
            accepted,
            ..
        } = planned;
        let mut change = *change;
        let room = self.room();
        let state = &mut self.state;
        let settled = change.plan.settled(&state.job.settled);
        let job = state.job.edit(&mut state.clock);
        let id = job.begin();
        job.settled.clone_from(&settled);
        state.edit_owed().began(&change.owed);
        state.seats.inherit(change.plan.tiles(), &mut state.clock);
        let retire = state.seats.unplaced(change.plan.tiles(), &settled, room);
        state.tasks = Tasks::of(tasks, &mut state.clock);
        change.plan.begun(&mut state.clock);
        state.accepts = Versioned::new(
            Accepts {
                accepted: Some(accepted),
                ..Accepts::default()
            },
            &mut state.clock,
        );
        *state.slot.edit(&mut state.clock) = crate::slot::Slot::Running(Box::new(change));
        (id, retire)
    }

    /// A plan gave nothing, so the owed work moves past its ask, and the edit ends once it owes no more and no change runs; a pass with nothing to land ends.
    pub(crate) fn unplanned(&mut self, unplanned: &Unplanned) {
        if let Ask::Discovery(found) = unplanned.ask.ask() {
            self.state
                .waiting
                .edit(&mut self.state.clock)
                .add([found.deferred("the backward task could not be planned")]);
        }
        if matches!(unplanned.ask.ask(), Ask::Carry)
            && self.state.edit.owed.is_some()
            && self.state.edit.editing.from().is_none()
        {
            self.state.edit.edit(&mut self.state.clock).owed = None;
        }
        self.state.edit_owed().unplanned(&unplanned.ask);
        let owes = self.state.owed().owes_edit();
        if !owes && self.in_slot().is_none() && self.state.edit.editing.followed() {
            self.edit_ended();
        }
    }

    /// The change in the slot, in any state, with what it accepted and its tasks.
    pub(crate) fn in_slot(&self) -> Option<InSlot<'_>> {
        let state = &self.state;
        let accepts: &Accepts = &state.accepts;
        Some(InSlot {
            change: state.slot.change()?,
            accepts,
            accepted: accepts.accepted.as_ref()?,
            tasks: &state.tasks,
        })
    }

    /// The change in the slot, or why there is none.
    pub(crate) fn slot_change(&self) -> Result<InSlot<'_>, StateFound> {
        self.in_slot().ok_or(StateFound(StateFoundKind::NoChange))
    }

    /// The running change, while its tasks may move: in the slot, and no land of it runs.
    pub(crate) fn running(&self) -> Result<InSlot<'_>, StateFound> {
        if let Some(found) = self.state.slot.stops_tasks() {
            return Err(found);
        }
        if self.change_landing() {
            return Err(StateFound(StateFoundKind::Landing));
        }
        self.slot_change()
    }

    /// Whether the land in flight is the change's in the slot.
    pub(crate) fn change_landing(&self) -> bool {
        (self.state.lands.flight.begun()).is_some_and(|begun| begun.leaving.lands_change())
    }
}

/// The own outputs of each unit of a layer that stands with an edit whose own file outputs all stand in `stands`, which no task of a cascade writes: they stand as the edit left them.
fn standing_outputs(works: &Works, stands: &BTreeSet<RepoPath>) -> BTreeSet<RepoPath> {
    let mut blocked = BTreeSet::new();
    for (stage, work) in works.iter() {
        if !stage.layer.facts().stands_with_edit {
            continue;
        }
        for unit in work.units().values() {
            let own: Vec<&RepoPath> = (unit.stated().outputs().iter())
                .filter_map(fair_base::RepoEntry::as_file)
                .collect();
            if !own.is_empty() && own.iter().all(|path| stands.contains(*path)) {
                blocked.extend(own.into_iter().cloned());
            }
        }
    }
    blocked
}

/// The tracked outputs of layers that apply behind rows (`applies` non-empty): a cascade whose whole edit stands leaves them as they are and lets `at_land` count their units carried and open a behind row.
fn standing_tracked(
    works: &Works,
    shared: &dyn fair_base::Files,
) -> Result<BTreeSet<RepoPath>, CarryError> {
    let mut blocked = BTreeSet::new();
    for (stage, work) in works.iter() {
        if stage.layer.facts().applies.is_empty() {
            continue;
        }
        for unit in work.units().values() {
            let own: Vec<&RepoPath> = (unit.stated().outputs().iter())
                .filter_map(fair_base::RepoEntry::as_file)
                .collect();
            let mut all_tracked = !own.is_empty();
            for path in &own {
                if !shared.is_file(path).map_err(|err| {
                    CarryError(Carried::Project(fair_project::ProjectError::from(err)))
                })? {
                    all_tracked = false;
                    break;
                }
            }
            if all_tracked {
                blocked.extend(own.into_iter().cloned());
            }
        }
    }
    Ok(blocked)
}

/// The commit over `input` with each output of `restores` written again as the file it was carried as, each by the stage that wrote it.
fn restored(
    repository: &Repository,
    record: &CarryRecord,
    restores: &BTreeMap<RepoPath, TreeFile>,
    input: &ReadCommit,
) -> Result<ReadCommit, CarryError> {
    let mut tree = repository.at(input)?;
    let mut by_stage: BTreeMap<Option<Stage>, fair_project::Diff> = BTreeMap::new();
    // An output written since it was removed stays as written, and one still removed takes the blob the record carries now.
    for (path, file) in restores {
        let Some(carried) = record.outputs().get(path) else {
            continue;
        };
        if tree.blob(path)?.is_some() {
            continue;
        }
        let file = TreeFile {
            mode: file.mode,
            blob: carried.blob().clone(),
        };
        (by_stage.entry(carried.by().cloned()).or_default()).insert(path.clone(), Some(file));
    }
    for (owner, diff) in &by_stage {
        let by = owner.as_ref().map_or(
            crate::trees::WrittenBy::Taken,
            crate::trees::WrittenBy::Stage,
        );
        tree = crate::trees::moved(&tree, by, diff)?;
    }
    Ok(repository.commit_of(
        &tree,
        &[input],
        &NewMessage::new("fair: removed outputs written again"),
    )?)
}

/// The unit keys of `units` in `stage`.
pub(crate) fn in_stage(units: &BTreeSet<LayerUnit>, stage: &Stage) -> BTreeSet<UnitKey> {
    let key = stage.key();
    (units.iter())
        .filter(|unit| unit.stage == key)
        .map(|unit| unit.unit.clone())
        .collect()
}

/// Deliverables holding any part whose presence or content changed between `before` and `now`.
fn touched_deliverables(
    now: &fair_lang::Design,
    before: &fair_lang::Design,
    changes: &[fair_lang::Described],
) -> BTreeSet<NodeKey> {
    now.deliverables()
        .iter()
        .filter(|deliv| {
            changes.iter().any(|change| {
                let Some((part_key, _)) = change.changed_presence() else {
                    return false;
                };
                now.part(&part_key)
                    .is_some_and(|part| now.holds_part(deliv, part))
                    || before
                        .part(&part_key)
                        .is_some_and(|part| before.holds_part(deliv, part))
            })
        })
        .map(|deliv| deliv.key)
        .collect()
}

/// Pre-existing owed (stale or unrealized) units at `before_tree` outside `touched` deliverables, skipped by forward carries and restores so unrelated deliverables do not wake.
fn unchanged_behind(
    engine: &Engine,
    before_tree: &fair_project::Snapshot<'_>,
    found: &Found,
    touched: &BTreeSet<NodeKey>,
) -> Result<Option<BTreeSet<LayerUnit>>, CarryError> {
    let base_record = CarryRecord::at(before_tree, engine.layers())?;
    if base_record.stages().is_empty() {
        return Ok(None);
    }
    let base_rev = engine.read(before_tree.at()?, found);
    let base_works = Engine::works(&base_rev)?;
    let base_waits = base_record.unchanged(&Rows::at(before_tree)?.rows, &base_rev)?;
    let base_unrealized = base_works.unrealized(&base_rev, &base_waits)?;
    let behind: BTreeSet<LayerUnit> = base_works
        .owed(&base_record, &base_unrealized)
        .into_iter()
        .filter(|at| !touched.contains(&at.stage.deliverable))
        .collect();
    Ok((!behind.is_empty()).then_some(behind))
}
