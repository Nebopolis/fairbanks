use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fair_base::{Clock, ObjectId, PartVersion, RepoPath, Versioned};
use fair_layer::Found;
use fair_layer::engine::Made as _;
use fair_project::{Given, OnLine, Repository, TreeFile, ViewCommit};
use fair_schedule::{Plan, PlanTiles, SavedPlan, Seats, SettledTile};
use serde::{Deserialize, Serialize};

use crate::aside::{Reviews, Supervising};
use crate::change::{Accepts, Change, InSlot};
use crate::job::Lands;
use crate::mismatch::Mismatches;
use crate::owed::{Owed, OwedEdit, SavedOwed};
use crate::reading::Editing;
use crate::slot::{Head, LookWork, Slot};
use crate::task::{TaskRun, Tasks};
use crate::waiting::Waiting;
use crate::{
    Ask, CarryError, Cascade, ChangeId, Engine, HandEdited, IndexMade, SeatId, TaskId, TaskState,
    TiesEdited,
};

/// The changes a follow finds an edit owes, in the order to try them: the write again of the outputs a person removed, the back of what a person edited, and one forward carry, which a back's land folds what it leaves into. It holds at most one of each, so an edit owes one forward carry whatever its backs leave.
#[derive(Clone, Debug)]
pub(crate) struct EditOwes {
    fresh: Option<BTreeMap<RepoPath, TreeFile>>,
    back: Option<(Vec<HandEdited>, bool)>,
    carry: bool,
}

impl EditOwes {
    /// What a follow owes: `fresh` written again, a back of `back` and, when `rows`, of a person's edit of the ties table, and a forward carry when `carry` or a back is owed.
    pub(crate) fn of_follow(
        fresh: BTreeMap<RepoPath, TreeFile>,
        back: Vec<HandEdited>,
        rows: bool,
        carry: bool,
    ) -> EditOwes {
        let back = (!back.is_empty() || rows).then_some((back, rows));
        EditOwes {
            fresh: (!fresh.is_empty()).then_some(fresh),
            carry: carry || back.is_some(),
            back,
        }
    }

    /// Whether it owes a forward carry, which plans the stale sections anyway.
    pub(crate) fn carries(&self) -> bool {
        self.carry
    }

    /// The changes owed, in the order to try them.
    pub(crate) fn asks(&self) -> Vec<Ask> {
        let fresh = (self.fresh.iter()).map(|restores| Ask::Fresh {
            restores: restores.clone(),
        });
        let back = (self.back.iter()).map(|(edits, rows)| Ask::Back {
            edits: edits.clone(),
            rows: *rows,
        });
        let carry = self.carry.then_some(Ask::Carry);
        fresh.chain(back).chain(carry).collect()
    }
}

/// The edit under way, one part: its readings, what its landed backs leave its forward carry, and the readings overrides give its commits. What it owes is the owed work's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Underway {
    pub(crate) editing: Editing,
    /// What the edit's landed backs leave its forward carry.
    pub(crate) owed: Option<Cascade>,
    pub(crate) overrides: BTreeMap<OnLine, Given<OnLine>>,
}

/// What the job keeps across its changes, one part: the last change it began, none before its first, the settled tiles, an after-land change of the ties table a land held back, and whether `finish` ended the job.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Job {
    last: Option<ChangeId>,
    /// The first submission of each discovery, including those already decided.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) discoveries: Vec<crate::change::Discovery>,
    /// The mismatches its settles found.
    #[serde(default, skip_serializing_if = "Mismatches::is_empty")]
    pub(crate) mismatches: Mismatches,
    pub(crate) settled: Vec<SettledTile>,
    /// An after-land change of the ties table a land held back while the person's checkout held an edit of the table, by the table's blob before and after it, which the next write of the table the checkout allows applies.
    pub(crate) ties_held: Option<TiesEdited>,
    /// `finish` ended the job at its tip, and no start went on since.
    pub(crate) ended: bool,
}

impl Job {
    /// The id the next change takes.
    pub(crate) fn next(&self) -> ChangeId {
        ChangeId::made(self.last)
    }

    /// The job goes on from the change `last`, the greatest id taken before this state, so the next change takes an id past it.
    pub(crate) fn resumed_after(&mut self, last: ChangeId) {
        self.last = Some(last);
    }

    /// Whether any change began in the job.
    pub(crate) fn began(&self) -> bool {
        self.last.is_some()
    }

    /// Mints the id of a change that begins.
    pub(crate) fn begin(&mut self) -> ChangeId {
        let id = self.next();
        self.last = Some(id);
        id
    }
}

/// The name of one part of the carrying state, which a save keys it by: one per part, one per task of the change in the slot, and one per seat. It is saved as its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Variants)]
#[variants(crate_tag, spelled(sep = "/", what = "state part's name"))]
pub enum StateKey {
    /// The job's own: the next change's id, the settled tiles, a held change of the ties table and its end.
    Job,
    /// The tip.
    Tip,
    /// The edit under way and what it owes.
    Edit,
    /// The change slot, with its change.
    Slot,
    /// The tiles of the plan of the change in the slot.
    Tiles,
    /// What the change in the slot accepted.
    Accepts,
    /// One task of the change in the slot.
    Task(TaskId),
    /// The seats' table: the id the next seat takes.
    Seats,
    /// One seat.
    Seat(SeatId),
    /// The land machine.
    Lands,
    /// The rows and kept edits that wait.
    Waiting,
    /// The look's own marks: the settle, the tip indexed, what it named and followed.
    Work,
    /// The work the job owes, in order, including the pass.
    Owed,
    /// The tip's code index.
    Index,
    /// The findings of the last settle's design check that deliverables show.
    Found,
    /// The job's reviews.
    Reviews,
    /// The job's supervisor.
    Supervising,
}

/// What a move found that made it refuse. The protocol carries it as a refused call's reason, as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StateFound(pub(crate) StateFoundKind);

/// Each reason a move found that made it refuse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StateFoundKind {
    /// No change is in the slot.
    NoChange,
    /// A change is in the slot.
    ChangeRuns,
    /// The change's tasks are not all accepted.
    NotDone,
    /// No task of the change has an accepted result to land.
    NoneAccepted,
    /// The change lands whole or is dropped, since its land records all its tasks as one.
    LandsWhole,
    /// A land is under way.
    Landing,
    /// The change is dropped, every file its tasks wrote discarded, accepted results included, and its land, which holds only rows, waits to land.
    Dropped,
    /// The change's land met a conflict a person decides.
    Conflicted,
    /// No edit is under way.
    EditClean,
    /// The edit's commits are being read.
    EditReading,
    /// The change has no such task.
    NoTask,
    /// The task is in another state.
    Task(TaskState),
    /// The state moved past the read the value was made on.
    Moved,
    /// No cascade waits on its blast decision.
    NoBlast,
    /// No decision on the departing output is open.
    NoDeparture,
    /// No decision on that `unchanged:` row is open.
    NoUnchanged,
    /// A row the choice names is not among the outdated rows open.
    NoOutdated,
    /// No decision on that mismatch is open.
    NoMismatch,
    /// Only a person makes the choice.
    PersonDecides,
    /// No decision on the task is open.
    NoTaskDecision,
    /// No commit the look read moved the job branch under the running change.
    Unmoved,
    /// Commits under the change changed what it writes, these outputs, so it was set aside.
    Touches(Vec<fair_base::RepoPath>),
    /// The choice names this change, and the slot holds another or none.
    OtherChange(crate::ChangeId),
    /// The choice names this edit's commit, and the edit under way starts at another.
    OtherEdit(fair_project::OnLine),
}

/// A move's refusal: what it was given, and the state it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused<E> {
    /// What the move was given.
    pub(crate) asked: Box<E>,
    /// What it found.
    pub found: StateFound,
}

impl<E> Refused<E> {
    /// The refusal of `asked` over `found`.
    pub(crate) fn of(asked: E, found: StateFound) -> Refused<E> {
        Refused {
            asked: Box::new(asked),
            found,
        }
    }
}

/// The carrying state, in parts, each a versioned part behind its own `Arc` with the version of its last move: what the job keeps, the tip, the edit under way, the change slot with its change and plan, whose tiles are a part apart, what the change accepted and each of its tasks with its plan entry, the seats, the land machine, the open stops, the rows that wait, the look's marks, the work the job owes (including the pass), the tip's code index and the findings of the settle's check that deliverables show.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub(crate) clock: Clock,
    pub(crate) job: Versioned<Job>,
    /// The tip: the commit the job's work stands on, which every land and follow moves.
    pub(crate) tip: Versioned<Option<ViewCommit>>,
    pub(crate) edit: Versioned<Underway>,
    /// The change slot's one machine, with its change and the change's plan.
    pub(crate) slot: Versioned<Slot<Plan>>,
    /// What the change in the slot accepted.
    pub(crate) accepts: Versioned<Accepts>,
    /// Each task of the change in the slot with its plan entry, a part apart.
    pub(crate) tasks: Tasks,
    /// The seats, each a part apart.
    pub(crate) seats: Seats,
    /// The land machine: the one land in flight and the job's own commits owed behind it.
    pub(crate) lands: Versioned<Lands>,
    /// The rows and kept edits that wait for a rows commit.
    pub(crate) waiting: Versioned<Waiting>,
    /// The look's own marks.
    pub(crate) work: Versioned<LookWork>,
    /// The work the job owes, including the pass, edited only through [`State::edit_owed`].
    owed: Owed,
    pub(crate) index: Versioned<Option<IndexMade>>,
    /// The findings of the last settle's design check that deliverables show.
    pub(crate) found: Versioned<Found>,
    /// The job's reviews, scheduled inside the engine's room.
    pub(crate) reviews: Versioned<Reviews>,
    /// The job's supervisor, which takes no room.
    pub(crate) supervising: Versioned<Supervising>,
}

impl Default for State {
    fn default() -> State {
        State {
            clock: Clock::default(),
            job: Versioned::default(),
            tip: Versioned::default(),
            edit: Versioned::default(),
            slot: Versioned::default(),
            accepts: Versioned::default(),
            tasks: Tasks::default(),
            seats: Seats::default(),
            lands: Versioned::default(),
            waiting: Versioned::default(),
            work: Versioned::default(),
            owed: Owed::empty(),
            index: Versioned::default(),
            found: Versioned::default(),
            reviews: Versioned::default(),
            supervising: Versioned::default(),
        }
    }
}

impl State {
    /// The work the job owes, read-only.
    pub(crate) fn owed(&self) -> &Owed {
        &self.owed
    }

    /// Opens the sole edit handle for [`Owed`], handing out no `&mut Owed`.
    pub(crate) fn edit_owed(&mut self) -> OwedEdit<'_> {
        self.owed.edit(&mut self.clock)
    }

    /// Adds to what waits as `add` does. Where all of it waits already nothing moves, so a read that asks for it again is spent, and a commit being built over what waits stands.
    pub(crate) fn wait(&mut self, add: impl FnOnce(&mut Waiting)) {
        let mut waiting = Waiting::clone(&self.waiting);
        add(&mut waiting);
        self.waiting.set(waiting, &mut self.clock);
    }

    /// The version of `key`'s last move, none for a task the slot's change does not have.
    pub(crate) fn at(&self, key: StateKey) -> Option<PartVersion> {
        Some(match key {
            StateKey::Job => self.job.at(),
            StateKey::Tip => self.tip.at(),
            StateKey::Edit => self.edit.at(),
            StateKey::Slot => self.slot.at(),
            StateKey::Tiles => return self.slot.change().map(|change| change.plan.tiles_at()),
            StateKey::Accepts => self.accepts.at(),
            StateKey::Task(task) => return self.tasks.at(task),
            StateKey::Seats => self.seats.table_at(),
            StateKey::Seat(seat) => return self.seats.at(seat),
            StateKey::Lands => self.lands.at(),
            StateKey::Waiting => self.waiting.at(),
            StateKey::Work => self.work.at(),
            StateKey::Owed => self.owed.at(),
            StateKey::Index => self.index.at(),
            StateKey::Found => self.found.at(),
            StateKey::Reviews => self.reviews.at(),
            StateKey::Supervising => self.supervising.at(),
        })
    }

    /// Whether no part of `reads` moved since `at`.
    pub(crate) fn unmoved(&self, reads: &[StateKey], at: PartVersion) -> bool {
        (reads.iter()).all(|key| self.at(*key).is_some_and(|moved| moved <= at))
    }

    /// The tip, which a started state holds.
    pub(crate) fn tip(&self) -> Option<&ViewCommit> {
        self.tip.as_ref()
    }
}

/// A tracked read over [`State`]: every getter records the [`StateKey`] it accessed, so each off-owner read's key set comes directly from the parts its code reads and cannot lag behind it.
pub(crate) struct StateRead<'a> {
    state: &'a State,
    read: RefCell<BTreeSet<StateKey>>,
}

impl<'a> StateRead<'a> {
    /// Starts a tracked read over `state`.
    pub(crate) fn new(state: &'a State) -> StateRead<'a> {
        StateRead {
            state,
            read: RefCell::new(BTreeSet::new()),
        }
    }

    /// The keys of every part read through this handle, in key order.
    pub(crate) fn into_keys(self) -> Vec<StateKey> {
        self.read.into_inner().into_iter().collect()
    }

    fn record(&self, key: StateKey) {
        self.read.borrow_mut().insert(key);
    }

    /// Reads the job part.
    pub(crate) fn job(&self) -> &'a Job {
        self.record(StateKey::Job);
        &self.state.job
    }

    /// Reads the tip part.
    pub(crate) fn tip(&self) -> Option<&'a ViewCommit> {
        self.record(StateKey::Tip);
        self.state.tip.as_ref()
    }

    /// Reads the edit-under-way part.
    pub(crate) fn edit(&self) -> &'a Underway {
        self.record(StateKey::Edit);
        &self.state.edit
    }

    /// Reads the change slot part.
    pub(crate) fn slot(&self) -> &'a Slot<Plan> {
        self.record(StateKey::Slot);
        &self.state.slot
    }

    /// Reads the accepts part.
    pub(crate) fn accepts(&self) -> &'a Accepts {
        self.record(StateKey::Accepts);
        &self.state.accepts
    }

    /// Reads the tasks table for a single task's read, recording `StateKey::Task(task)`.
    pub(crate) fn tasks_of(&self, task: TaskId) -> &'a Tasks {
        self.record(StateKey::Task(task));
        &self.state.tasks
    }

    /// Reads every task in the change, recording `StateKey::Task(id)` for each.
    pub(crate) fn all_tasks(&self) -> &'a Tasks {
        for (id, _) in self.state.tasks.iter() {
            self.record(StateKey::Task(id));
        }
        &self.state.tasks
    }

    /// Reads the land machine part.
    pub(crate) fn lands(&self) -> &'a Lands {
        self.record(StateKey::Lands);
        &self.state.lands
    }

    /// Reads the waiting rows and kept edits part.
    pub(crate) fn waiting(&self) -> &'a Waiting {
        self.record(StateKey::Waiting);
        &self.state.waiting
    }

    /// Reads the look's marks part.
    pub(crate) fn work(&self) -> &'a LookWork {
        self.record(StateKey::Work);
        &self.state.work
    }

    /// Reads the owed work part (including pass state).
    pub(crate) fn owed(&self) -> &'a Owed {
        self.record(StateKey::Owed);
        self.state.owed()
    }

    /// Reads the job's reviews.
    pub(crate) fn reviews(&self) -> &'a Reviews {
        self.record(StateKey::Reviews);
        &self.state.reviews
    }

    /// Reads the code index part.
    pub(crate) fn index(&self) -> Option<&'a IndexMade> {
        self.record(StateKey::Index);
        self.state.index.as_ref()
    }

    /// Reads the findings of the last settle's design check that deliverables show.
    pub(crate) fn found(&self) -> &'a Found {
        self.record(StateKey::Found);
        &self.state.found
    }

    /// Reads the change in the slot, its accepts and task `task`.
    pub(crate) fn in_slot_for(&self, task: TaskId) -> Result<InSlot<'a>, StateFound> {
        let change = self
            .slot()
            .change()
            .ok_or(StateFound(StateFoundKind::NoChange))?;
        let accepts = self.accepts();
        let accepted = accepts
            .accepted
            .as_ref()
            .ok_or(StateFound(StateFoundKind::NoChange))?;
        Ok(InSlot {
            change,
            accepts,
            accepted,
            tasks: self.tasks_of(task),
        })
    }

    /// Reads the change in the slot, its accepts and all of its tasks.
    pub(crate) fn in_slot_all(&self) -> Result<InSlot<'a>, StateFound> {
        let change = self
            .slot()
            .change()
            .ok_or(StateFound(StateFoundKind::NoChange))?;
        let accepts = self.accepts();
        let accepted = accepts
            .accepted
            .as_ref()
            .ok_or(StateFound(StateFoundKind::NoChange))?;
        Ok(InSlot {
            change,
            accepts,
            accepted,
            tasks: self.all_tasks(),
        })
    }

    /// Reads the change in the slot and task `task` without touching `Accepts` (for report reads).
    pub(crate) fn change_for_task(
        &self,
        task: TaskId,
    ) -> Result<(&'a Change<Plan>, &'a Tasks), StateFound> {
        let change = self
            .slot()
            .change()
            .ok_or(StateFound(StateFoundKind::NoChange))?;
        Ok((change, self.tasks_of(task)))
    }
}

/// What the host's runtime gives the machine and memory alone holds: the head the watcher last saw, the room for sessions, whether work is held, the reads whose readouts moved nothing, which are not asked again until the state or HEAD moves, and the change a restore dropped, which the start says.
#[derive(Clone, Debug, Default)]
pub(crate) struct Live {
    pub(crate) head: Option<Head>,
    pub(crate) room: Option<fair_schedule::Room>,
    pub(crate) paused: bool,
    pub(crate) spent: Spent,
    pub(crate) lost: Option<ChangeId>,
    /// Submit-time checks currently in flight per task; unsaved so a restart judges again.
    pub(crate) checks_asked: BTreeMap<TaskId, Vec<fair_run::CheckAsk>>,
    /// The tip whose settle checks have already been acted in this process; unsaved so a restart re-asks missing checks.
    pub(crate) settling_asked: Option<ViewCommit>,
    /// The tip this process last read as quiet; unsaved, so a restart reads a settled tip again with the layers it carries with now.
    pub(crate) looked: Option<ViewCommit>,
}

/// The reads whose readouts moved nothing, each with the version of the copy it read, the parts it read and HEAD: a read stays spent while none of those parts moved and HEAD is where it was. Shared behind `Arc` so cloning [`Carrying`] for a read copies no map entries.
#[derive(Clone, Debug, Default)]
pub(crate) struct Spent(Arc<BTreeMap<crate::look::ReadKey, SpentAt>>);

/// Where a spent read was read.
#[derive(Clone, Debug)]
struct SpentAt {
    at: PartVersion,
    read: Vec<StateKey>,
    head: Option<Head>,
    dropped_reading: bool,
}

impl Spent {
    /// Keeps `key` spent, read at `at` over the parts `read` with HEAD at `head`.
    pub(crate) fn spend(
        &mut self,
        key: crate::look::ReadKey,
        (at, read): (PartVersion, Vec<StateKey>),
        head: Option<&Head>,
    ) {
        self.insert(key, (at, read), head, false);
    }

    /// Keeps `key` spent because a reading was dropped at `at` over the parts `read` with HEAD at `head`, so resuming clears only this spent look.
    pub(crate) fn spend_dropped_reading(
        &mut self,
        key: crate::look::ReadKey,
        (at, read): (PartVersion, Vec<StateKey>),
        head: Option<&Head>,
    ) {
        self.insert(key, (at, read), head, true);
    }

    fn insert(
        &mut self,
        key: crate::look::ReadKey,
        (at, read): (PartVersion, Vec<StateKey>),
        head: Option<&Head>,
        dropped_reading: bool,
    ) {
        let head = head.cloned();
        Arc::make_mut(&mut self.0).insert(
            key,
            SpentAt {
                at,
                read,
                head,
                dropped_reading,
            },
        );
    }

    /// Whether `key` is spent on `state` with HEAD at `head`.
    pub(crate) fn holds(
        &self,
        key: &crate::look::ReadKey,
        state: &State,
        head: Option<&Head>,
    ) -> bool {
        (self.0.get(key)).is_some_and(|spent| spent.holds(state, head))
    }

    /// Forgets each read whose parts moved or whose HEAD went, so the memo holds only reads spent now.
    pub(crate) fn prune(&mut self, state: &State, head: Option<&Head>) {
        if self.0.is_empty() {
            return;
        }
        Arc::make_mut(&mut self.0).retain(|_, spent| spent.holds(state, head));
    }

    /// Forgets only a dropped reading's spent `Look` read so a person's resume retries it at the same HEAD without clearing other spent looks.
    pub(crate) fn clear_dropped_reading(&mut self) {
        if self.0.is_empty() {
            return;
        }
        Arc::make_mut(&mut self.0).retain(|_, spent| !spent.dropped_reading);
    }
}

impl SpentAt {
    /// Whether no part it read moved on `state` and HEAD is still `head`.
    fn holds(&self, state: &State, head: Option<&Head>) -> bool {
        self.head.as_ref() == head && state.unmoved(&self.read, self.at)
    }
}

/// The job's carrying state, which the host saves and moves only through these methods. It is saved part by part, each under its key ([`Carrying::parts`]), and [`SavedCarrying`] reads the parts back.
#[derive(Clone, Debug, Default)]
pub struct Carrying {
    pub(crate) state: State,
    pub(crate) live: Live,
}

/// One part of the carrying state as a save reads it: its key, the version of its last move, the objects it names and its saved form.
#[derive(Clone, Copy, Debug)]
pub struct StatePart<'c> {
    key: StateKey,
    at: PartVersion,
    value: PartOf<'c>,
}

/// The value of one part, saved with its tag.
#[derive(Clone, Copy, Debug, Serialize)]
enum PartOf<'c> {
    Job(&'c Job),
    Tip(&'c Option<ViewCommit>),
    Edit(&'c Underway),
    Slot(&'c Slot<Plan>),
    Tiles(&'c PlanTiles),
    Accepts(&'c Accepts),
    Task(&'c TaskRun),
    Seats(SeatId),
    Seat(&'c fair_schedule::Seat),
    Lands(&'c Lands),
    Waiting(&'c Waiting),
    Work(&'c LookWork),
    Owed(&'c Owed),
    Index(&'c Option<IndexMade>),
    Found(&'c Found),
    Reviews(&'c Reviews),
    Supervising(&'c Supervising),
}

/// The serializable value of one carrying state part, written under its key in the state file.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(transparent)]
pub struct StatePartValue<'c>(PartOf<'c>);

impl<'c> StatePart<'c> {
    /// Its key.
    #[must_use]
    pub fn key(&self) -> StateKey {
        self.key
    }

    /// The version of its last move: a save writes it again only once this moved.
    #[must_use]
    pub fn version(&self) -> PartVersion {
        self.at
    }

    /// Its serializable value, saved under its key.
    #[must_use]
    pub fn value(&self) -> StatePartValue<'c> {
        StatePartValue(self.value)
    }
}

/// The objects one part names, which the host holds from gc while a part names them.
impl fair_base::Parts<ObjectId> for StatePart<'_> {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        let mut commit = |commit: &dyn fair_base::Parts<ObjectId>| commit.parts(each);
        match self.value {
            PartOf::Job(job) => {
                for discovery in &job.discoveries {
                    commit(&discovery.source);
                    commit(&discovery.kept);
                    if let Some(tip) = &discovery.through {
                        commit(tip);
                    }
                }
                if let Some(held) = &job.ties_held {
                    held.parts(each);
                }
            }
            PartOf::Tip(tip) => tip.iter().for_each(|tip| commit(tip)),
            PartOf::Edit(edit) => {
                edit.editing.commits(&mut commit);
                if let Some(cascade) = &edit.owed {
                    commit(&cascade.base);
                    cascade.backs.iter().for_each(|back| commit(back));
                    for intent in &cascade.intent {
                        intent.parts(each);
                    }
                }
            }
            PartOf::Slot(slot) => slot.commits(&mut commit),
            PartOf::Accepts(accepts) => accepts
                .accepted
                .iter()
                .for_each(|accepted| commit(accepted)),
            PartOf::Task(run) => run.parts(each),
            PartOf::Seats(_)
            | PartOf::Seat(_)
            | PartOf::Tiles(_)
            | PartOf::Waiting(_)
            | PartOf::Found(_)
            | PartOf::Supervising(_) => {}
            PartOf::Owed(owed) => {
                if let Some(decided) = owed.pass_decided() {
                    commit(&decided.over);
                    commit(&decided.commit);
                }
            }
            PartOf::Work(work) => {
                if let crate::slot::Settling::Checking { tip, on, .. } = &work.settle {
                    commit(tip);
                    fair_base::Parts::parts(on, each);
                }
            }
            PartOf::Lands(lands) => {
                if let Some(begun) = lands.flight.begun() {
                    begun.parts(each);
                }
            }
            PartOf::Index(index) => {
                if let Some(index) = index {
                    commit(&index.tip);
                    for blob in index.blobs.values() {
                        each(blob.object());
                    }
                }
            }
            PartOf::Reviews(reviews) => reviews.commits(&mut commit),
        }
    }
}

impl Carrying {
    /// The version of the state: the count of its moves.
    #[must_use]
    pub(crate) fn version(&self) -> PartVersion {
        self.state.clock.now()
    }

    /// Each part of the state, a task's for each task of the change in the slot and a seat's for each seat: a save writes those whose version moved since it last wrote them, and drops each key it holds that is no longer here.
    #[must_use]
    pub fn parts(&self) -> Vec<StatePart<'_>> {
        // Every field is named, so a part added to the state and not saved fails to compile here.
        let State {
            clock: _,
            job,
            tip,
            edit,
            slot,
            accepts,
            tasks,
            seats,
            lands,
            waiting,
            work,
            owed,
            index,
            found,
            reviews,
            supervising,
        } = &self.state;
        let part = |key, at, value| StatePart { key, at, value };
        let mut parts = vec![
            part(StateKey::Job, job.at(), PartOf::Job(job)),
            part(StateKey::Tip, tip.at(), PartOf::Tip(tip)),
            part(StateKey::Edit, edit.at(), PartOf::Edit(edit)),
            part(StateKey::Slot, slot.at(), PartOf::Slot(slot)),
            part(StateKey::Accepts, accepts.at(), PartOf::Accepts(accepts)),
            part(
                StateKey::Seats,
                seats.table_at(),
                PartOf::Seats(seats.next()),
            ),
            part(StateKey::Lands, lands.at(), PartOf::Lands(lands)),
            part(StateKey::Waiting, waiting.at(), PartOf::Waiting(waiting)),
            part(StateKey::Work, work.at(), PartOf::Work(work)),
            part(StateKey::Owed, owed.at(), PartOf::Owed(owed)),
            part(StateKey::Index, index.at(), PartOf::Index(index)),
            part(StateKey::Found, found.at(), PartOf::Found(found)),
            part(StateKey::Reviews, reviews.at(), PartOf::Reviews(reviews)),
            part(
                StateKey::Supervising,
                supervising.at(),
                PartOf::Supervising(supervising),
            ),
        ];
        if let Some(change) = slot.change() {
            let plan = &change.plan;
            parts.push(part(
                StateKey::Tiles,
                plan.tiles_at(),
                PartOf::Tiles(plan.saved()),
            ));
        }
        for (task, at, run) in tasks.parts() {
            parts.push(part(StateKey::Task(task), at, PartOf::Task(run)));
        }
        for (seat, at, value) in seats.parts() {
            parts.push(part(StateKey::Seat(seat), at, PartOf::Seat(value)));
        }
        parts
    }

    /// Number of task entries visited by indexed task queries since the last take, resetting to zero.
    #[cfg(test)]
    pub(crate) fn take_task_walks(&self) -> usize {
        self.state.tasks.take_walks()
    }

    /// Number of tile entries visited by [`fair_schedule::Plan::tiles_of`] since the last take, resetting to zero.
    #[cfg(test)]
    pub(crate) fn take_tile_walks(&self) -> usize {
        (self.state.slot.change()).map_or(0, |change| change.plan.take_tile_walks())
    }

    /// The task `seat` holds or opens for.
    #[must_use]
    pub fn task_of(&self, seat: SeatId) -> Option<TaskId> {
        self.state.seats.get(seat)?.task()
    }
}

/// The carrying state as a save holds it, before what its change reads is read again: the parts [`Carrying::parts`] gave, each by its key.
#[derive(Clone, Debug, Default)]
pub struct SavedCarrying {
    parts: BTreeMap<StateKey, Saved>,
}

/// One part as a save holds it, read with its tag matching [`PartOf`].
#[derive(Clone, Debug, Deserialize)]
enum Saved {
    Job(Job),
    Tip(Option<ViewCommit>),
    Edit(Underway),
    Slot(Slot<SavedPlan>),
    Tiles(SavedPlan),
    Accepts(Accepts),
    Task(Box<TaskRun>),
    Seats(SeatId),
    Seat(fair_schedule::Seat),
    Lands(Lands),
    Waiting(Waiting),
    Work(Box<LookWork>),
    Owed(SavedOwed),
    Index(Option<IndexMade>),
    Found(Found),
    Reviews(Box<Reviews>),
    Supervising(Supervising),
}

impl Saved {
    /// Whether this saved part's variant matches `key`.
    fn matches_key(&self, key: StateKey) -> bool {
        matches!(
            (key, self),
            (StateKey::Job, Saved::Job(_))
                | (StateKey::Tip, Saved::Tip(_))
                | (StateKey::Edit, Saved::Edit(_))
                | (StateKey::Slot, Saved::Slot(_))
                | (StateKey::Tiles, Saved::Tiles(_))
                | (StateKey::Accepts, Saved::Accepts(_))
                | (StateKey::Task(_), Saved::Task(_))
                | (StateKey::Seats, Saved::Seats(_))
                | (StateKey::Seat(_), Saved::Seat(_))
                | (StateKey::Lands, Saved::Lands(_))
                | (StateKey::Waiting, Saved::Waiting(_))
                | (StateKey::Work, Saved::Work(_))
                | (StateKey::Owed, Saved::Owed(_))
                | (StateKey::Index, Saved::Index(_))
                | (StateKey::Found, Saved::Found(_))
                | (StateKey::Reviews, Saved::Reviews(_))
                | (StateKey::Supervising, Saved::Supervising(_))
        )
    }
}

/// The parts one save wrote, each read as its key's part: what one line of a save holds, read once into the parts' types.
#[derive(Deserialize)]
#[serde(try_from = "BTreeMap<StateKey, Saved>")]
pub struct SavedParts(BTreeMap<StateKey, Saved>);

impl TryFrom<BTreeMap<StateKey, Saved>> for SavedParts {
    type Error = &'static str;

    fn try_from(parts: BTreeMap<StateKey, Saved>) -> Result<SavedParts, Self::Error> {
        if parts.iter().all(|(key, saved)| saved.matches_key(*key)) {
            Ok(SavedParts(parts))
        } else {
            Err("a state part's value does not match its key")
        }
    }
}

impl SavedCarrying {
    /// Takes `later`'s parts in place of what it held, and drops each part of `gone`, as a save's later line moved them; the state is whole once `restore` reads it.
    pub fn apply(&mut self, later: SavedParts, gone: &[StateKey]) {
        for key in gone {
            self.parts.remove(key);
        }
        self.parts.extend(later.0);
    }

    /// The state and slot its parts make; a part the save lacks starts empty.
    fn assembled(self) -> (State, Slot<SavedPlan>) {
        let mut state = State::default();
        let mut slot: Slot<SavedPlan> = Slot::default();
        let mut tiles = SavedPlan::default();
        let mut tasks: BTreeMap<TaskId, TaskRun> = BTreeMap::new();
        let mut seats: BTreeMap<SeatId, fair_schedule::Seat> = BTreeMap::new();
        let mut next = SeatId::default();
        for (key, saved) in self.parts {
            match saved {
                Saved::Job(job) => state.job = Versioned::restored(job),
                Saved::Tip(tip) => state.tip = Versioned::restored(tip),
                Saved::Edit(edit) => state.edit = Versioned::restored(edit),
                Saved::Slot(saved) => slot = saved,
                Saved::Tiles(saved) => tiles = saved,
                Saved::Accepts(accepts) => state.accepts = Versioned::restored(accepts),
                Saved::Task(run) => {
                    if let StateKey::Task(task) = key {
                        tasks.insert(task, *run);
                    }
                }
                Saved::Seats(id) => next = id,
                Saved::Seat(seat) => {
                    if let StateKey::Seat(id) = key {
                        seats.insert(id, seat);
                    }
                }
                Saved::Lands(lands) => state.lands = Versioned::restored(lands),
                Saved::Waiting(waiting) => state.waiting = Versioned::restored(waiting),
                Saved::Work(work) => state.work = Versioned::restored(*work),
                Saved::Owed(owed) => state.owed = Owed::restored(owed),
                Saved::Index(index) => state.index = Versioned::restored(index),
                Saved::Found(found) => state.found = Versioned::restored(found),
                Saved::Reviews(reviews) => state.reviews = Versioned::restored(*reviews),
                Saved::Supervising(supervising) => {
                    state.supervising = Versioned::restored(supervising);
                }
            }
        }
        if let Some(change) = slot.change_mut() {
            change.plan = tiles;
        }
        state.tasks = Tasks::restored(tasks);
        state.seats = Seats::of(seats, next);
        (state, slot)
    }

    /// Whether the save holds a tip, so its checkout ran the job before.
    #[must_use]
    pub fn ran(&self) -> bool {
        matches!(self.parts.get(&StateKey::Tip), Some(Saved::Tip(Some(_))))
    }
    /// The state whole: its change's plan with the same tasks under the same ids and waits, each task's run as it was, with each stage's work, the design and the record read again; a change whose input git no longer holds is dropped with its tasks, its seats freed, and the land it began goes with it, which the start says, and what it was asked is owed again in its place. A span being read is read again, and a followed edit's commits are followed again to the same head. Every part starts at the state's first version, so a save part by part counts what it restored from as written at that version.
    ///
    /// # Errors
    /// The project or a layer fails.
    pub fn restore(self, engine: &Engine, repository: &Repository) -> Result<Carrying, CarryError> {
        let (mut state, slot) = self.assembled();
        let accepted = state.accepts.accepted.clone();
        let reading = matches!(slot, Slot::Reading(_));
        let from = (&state.edit.editing, accepted.as_ref());
        let indexes = match &*state.index {
            Some(index) => crate::engine::Indexes::of_read(index.indexes(repository)?),
            None => crate::engine::Indexes::NONE,
        };
        let index_of = indexes.as_map();
        let (slot, dropped) = slot.restore(
            engine,
            repository,
            from,
            &state.tasks,
            &index_of,
            &state.found,
        )?;
        // A slot or a part the restore moved off what was saved is a move, which a save writes.
        state.slot = if reading || dropped.is_some() {
            Versioned::new(slot, &mut state.clock)
        } else {
            Versioned::restored(slot)
        };
        let dropped = dropped.map(|(change, ask)| {
            state.edit_owed().again(ask);
            state.tasks = Tasks::default();
            state.accepts = Versioned::new(Accepts::default(), &mut state.clock);
            let _ = state.seats.free_all(&mut state.clock);
            let mut lands = Lands::clone(&state.lands);
            lands.change_lost();
            state.lands.set(lands, &mut state.clock);
            change
        });
        let mut edit = Underway::clone(&state.edit);
        edit.editing = edit.editing.restored(repository)?;
        state.edit = Versioned::restored(edit);
        Ok(Carrying {
            state,
            live: Live {
                lost: dropped,
                ..Live::default()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{State, StateKey, StateRead};
    use crate::TaskId;

    #[test]
    fn state_read_records_every_part_accessed() {
        let state = State::default();

        let r = StateRead::new(&state);
        let _ = r.job();
        assert_eq!(r.into_keys(), [StateKey::Job]);

        let r = StateRead::new(&state);
        let _ = r.tip();
        assert_eq!(r.into_keys(), [StateKey::Tip]);

        let r = StateRead::new(&state);
        let _ = r.edit();
        assert_eq!(r.into_keys(), [StateKey::Edit]);

        let r = StateRead::new(&state);
        let _ = r.slot();
        assert_eq!(r.into_keys(), [StateKey::Slot]);

        let r = StateRead::new(&state);
        let _ = r.accepts();
        assert_eq!(r.into_keys(), [StateKey::Accepts]);

        let r = StateRead::new(&state);
        let t0: TaskId = "t0".parse().expect("valid task id");
        let _ = r.tasks_of(t0);
        assert_eq!(r.into_keys(), [StateKey::Task(t0)]);

        let r = StateRead::new(&state);
        let _ = r.lands();
        assert_eq!(r.into_keys(), [StateKey::Lands]);

        let r = StateRead::new(&state);
        let _ = r.waiting();
        assert_eq!(r.into_keys(), [StateKey::Waiting]);

        let r = StateRead::new(&state);
        let _ = r.work();
        assert_eq!(r.into_keys(), [StateKey::Work]);

        let r = StateRead::new(&state);
        let _ = r.owed();
        assert_eq!(r.into_keys(), [StateKey::Owed]);

        let r = StateRead::new(&state);
        let _ = r.index();
        assert_eq!(r.into_keys(), [StateKey::Index]);
    }
}
