//! The reads the slot asks off the owner, and the look's order. A read is a
//! value that says its own identity and lane, names only what it reads, and
//! runs itself over a copy of the state, reading any statement it takes off
//! that copy; its readout carries the version of the copy and goes back to
//! [`Carrying::took`], which takes it only when no part it read moved since,
//! and spends its key only when the copy was the state as it stands.
//! [`Carrying::due`] holds the look's order: every read the state makes
//! due, each statement that waits among them.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NodeKey, ObjectId, PartVersion, ReadKind, RepoPath};
use fair_project::{Repository, ViewCommit};
use fair_propagate::{CarryRecord, Rows, kinds};
use fair_run::{CheckOn, CheckResult, Checks};

use crate::job::{Build, BuildOf, Built};
use crate::trees;

use crate::engine::{Look, Seen};
use crate::error::Carried;
use crate::owed::{Due, DueAsk};
use crate::reading::Reading;
use crate::slot::{
    Action, Checking, Gaps, Head, Next, Said, SeatMove, Settling, Slot, Start, TaskEnded, Tell,
    settle_asks,
};
use crate::state::{StateKey, StateRead};
use crate::task::JudgeOut;
use crate::{
    Ask, CarryError, Carrying, CheckedReading, Engine, Fix, Follow, HandEdited, IndexMade,
    PassRead, Plans, ReaderStart, ReadingRefused, ReportRead, ReportRefused, Rerun, Row, SeatId,
    Stepped, TaskHolder, TaskId, TaskState, UnreadSpan,
};

/// Where a read runs: off the owner, or on a seat's worktree lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadLane {
    /// Off the owner, on no worktree.
    Free,
    /// On the worktree of the seat that holds its task.
    Worktree(SeatId),
}

/// What a newer read of the same kind does to an older one in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOrder {
    /// It replaces the older read in flight, whose result drops.
    Replaces,
    /// It waits its turn behind the older read.
    InTurn,
}

/// A read's identity: its kind, the build kind when it builds a commit, the task it reads, and the commit it reads. Two reads of one key are one read; two builds of different kinds at one head, or two reads of one kind on one commit for two tasks, are two.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadKey {
    kind: ReadKind,
    build: Option<crate::JobCommit>,
    task: Option<TaskId>,
    commit: Option<ViewCommit>,
}

impl ReadKey {
    /// The key of a look read at `head`.
    pub(crate) fn look(head: ViewCommit) -> ReadKey {
        todo!()
    }
}

/// What a read reads: what the state made due, with the statement it takes left in the state, read off the copy it runs over.
#[derive(Debug)]
enum ReadAsk {
    /// The span from `tip` to `head`, and the ids rows the design at HEAD, `onto`, left off.
    Look {
        tip: ViewCommit,
        head: ViewCommit,
        onto: ViewCommit,
    },
    Reader,
    Reading,
    Follow,
    Plan {
        ask: Box<DueAsk>,
        parent: ViewCommit,
    },
    Step(TaskId),
    Judge(TaskId),
    Report(TaskId),
    Build {
        of: BuildOf,
        head: ViewCommit,
    },
    Pass(ViewCommit),
    Index(ViewCommit),
    Settle(ViewCommit),
    Under {
        from: ViewCommit,
        head: ViewCommit,
    },
}

/// A read the slot asks, which the host runs off its owner over a copy of the state the answer left.
#[derive(Debug)]
pub struct SlotRead {
    reads: ReadAsk,
}

/// What a read gave, with the version of the copy of the state it read and the parts of it it read. Only [`SlotRead::run`] makes one, and only [`Carrying::took`] takes it.
#[derive(Debug)]
pub struct SlotReadout {
    at: PartVersion,
    key: ReadKey,
    read: Vec<StateKey>,
    out: Out,
}

#[cfg(test)]
impl SlotReadout {
    /// The state keys recorded during this read.
    pub(crate) fn read_keys(&self) -> &[StateKey] {
        todo!()
    }

    /// This read as one that failed with `error`, for a story of a read the machine fails.
    pub(crate) fn failed(mut self, error: CarryError) -> SlotReadout {
        todo!()
    }

    /// The report payload, when this readout is a successful report read.
    pub(crate) fn into_report(self) -> Option<(TaskId, ReportRead)> {
        todo!()
    }
}

/// The carry a tip owes before any other work, a pass's next batch included: the look at a quiet tip and the pass's read both find it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwedCarry {
    /// Outputs exist that no carry reached: an import.
    Import,
    /// Outputs owe work that the look did not start a carry of last, with the deliverables they belong to.
    Start {
        outputs: Vec<fair_base::RepoEntry>,
        deliverables: BTreeSet<NodeKey>,
    },
}

/// What a quiet tip owes, or the checks of its settle.
#[derive(Debug)]
enum Quiet {
    /// The carry the tip owes before anything else.
    Carry(OwedCarry),
    /// An output the job changed since its last settle departs from the design: one follow of it.
    Departs(Departed),
    /// Rows of the ties table to stamp, where no unit owes work: a rows commit with no worker.
    Stamps,
    /// The tip's settle stands, and it owes nothing before its checks, which ran.
    Stands,
    /// The settle's checks, with what the tip owes and the rows a person decides; none where the tip's design does not read, which says nothing of either.
    Checks(
        CheckOn,
        Vec<fair_layer::engine::StageKey>,
        Vec<NodeKey>,
        Checking,
        Option<TipOwes>,
    ),
}

/// What a quiet tip whose design reads owes beside its checks.
#[derive(Debug)]
struct TipOwes {
    /// The outputs a carry of them left stale, which the look names.
    stale: Vec<fair_base::RepoEntry>,
    /// The open `unchanged:` rows whose node still has a lagging row, each a person's decision.
    unchanged: Vec<Row>,
    /// The open `unchanged:` rows whose node has no lagging row at the tip: the design shows its code carries it as it stands, so the host closes them.
    answered: Vec<Row>,
    /// The open rows whose place changed since they were reported, which one decision of a person's closes.
    outdated: Vec<Row>,
}

/// An output that departs from the design, and what its follow does, by who moved it last and whether the look followed it since the last settle.
#[derive(Debug)]
struct Departed {
    path: RepoPath,
    what: crate::LayerWords,
    follow: Following,
}

/// What a follow of a departing output does.
#[derive(Debug)]
enum Following {
    /// A person moved it last: a carry back of it as it stands, so the design moves to the code.
    BackAgain(HandEdited),
    /// The design moved last: a run of it, so its code is written from the design.
    CodeAgain,
    /// The design moved last, and a follow did not bring it back: a row names it, and the job settles with it open.
    RaiseRow,
    /// A person moved it last, and a follow did not bring the design to it: only a person decides.
    PersonDecides,
}

/// What a look at commits past the tip found.
#[derive(Debug)]
enum Looked {
    /// The ids rows a design edit left off, to land first.
    Ids(Box<Built>),
    /// The ids rows a design edit left off, which wait, as every own commit does, while git refuses an own land at HEAD; the span is read once they land.
    Held,
    /// The span to read.
    Span(Box<UnreadSpan>),
}

/// What a read gave.
#[derive(Debug)]
enum Out {
    Failed(CarryError),
    Look(Looked),
    Reader(Box<ReaderStart>),
    /// The readings the host took of a span no reader needs to read.
    HostRead(Vec<Reading>),
    Reading(Result<Box<CheckedReading>, ReadingRefused>),
    Follow(Box<Follow>),
    Plan(Plans),
    Step(Box<Stepped>),
    Judge(JudgeOut),
    Report(TaskId, Result<Box<ReportRead>, ReportRefused>),
    Build(BuildOf, Build, Option<Seen>, Option<Gaps>),
    ChecksFailed {
        at: ViewCommit,
        failed: Vec<CheckResult>,
        fix: Option<Box<Fix>>,
        found: Option<Seen>,
        gaps: Option<Gaps>,
        owing: Box<crate::own::Owing>,
        /// The rows its design check finds that no row holds.
        unopened: Vec<Row>,
    },
    Pass(Box<PassRead>),
    Index(
        ViewCommit,
        Result<Option<Box<IndexMade>>, (fair_base::TreeId, CarryError)>,
    ),
    Settle(ViewCommit, Quiet),
    Under(Box<crate::under::Under>),
}

/// The commits and blobs a read built, which the host holds from gc until [`Carrying::took`] takes them.
impl fair_base::Parts<ObjectId> for SlotReadout {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

impl SlotRead {
    fn of(reads: ReadAsk) -> SlotRead {
        todo!()
    }

    /// What the host's record and its events call it.
    #[must_use]
    pub fn kind(&self) -> ReadKind {
        todo!()
    }

    /// The task it reads, if any.
    #[must_use]
    pub(crate) fn task(&self) -> Option<TaskId> {
        todo!()
    }

    /// The commit it reads, if it reads one the state names.
    #[must_use]
    pub(crate) fn commit(&self) -> Option<&ViewCommit> {
        todo!()
    }

    /// The kind of commit it builds, if it is a build read.
    #[must_use]
    pub(crate) fn build(&self) -> Option<crate::JobCommit> {
        todo!()
    }

    /// Its identity, by which the host runs one read of a key at a time.
    #[must_use]
    pub fn key(&self) -> ReadKey {
        todo!()
    }

    /// Where it runs over `carrying`: a judge of a worker's workspace on the worktree lane of the seat that still holds its task, every other read off the owner.
    #[must_use]
    pub fn lane(&self, carrying: &Carrying) -> ReadLane {
        todo!()
    }

    /// What a newer read of this kind does to an older one in flight: a look replaces an older look since it reads every commit the older read, and every other kind runs in turn.
    #[must_use]
    pub fn order(&self) -> ReadOrder {
        todo!()
    }

    /// Runs the read over `carrying`, a copy of the state the answer left: it reads git, the design and the checks, and any statement it takes off the copy, builds the git objects it needs, and moves nothing. Every part read is recorded through [`StateRead`].
    #[must_use]
    pub fn run(
        self,
        carrying: &Carrying,
        engine: &Engine,
        repository: &Repository,
        checks: &Checks,
    ) -> SlotReadout {
        todo!()
    }
}

/// What `reads` gives over `read`, recording every state part it accesses.
fn run(
    reads: ReadAsk,
    read: &StateRead<'_>,
    engine: &Engine,
    repository: &Repository,
    checks: &Checks,
) -> Result<Out, CarryError> {
    todo!()
}

impl StateRead<'_> {
    /// The read of the own build `of` over `head`: a settle's build whose checks failed gives them, with the rows its design check finds that no row holds, and any other build its commit.
    fn read_build(
        &self,
        engine: &Engine,
        repository: &Repository,
        checks: &Checks,
        mut of: BuildOf,
        head: &ViewCommit,
    ) -> Result<Out, CarryError> {
        todo!()
    }

    /// The rows of the findings of `design`, the design check of `at`, that the open rows at `at` lack, as the rows that wait leave them; none where `at`'s design, ties or rows do not read, as a tip whose design does not read owes its settle's checks alone.
    pub(crate) fn unopened(
        &self,
        engine: &Engine,
        repository: &Repository,
        at: &ViewCommit,
        design: &fair_run::DesignRun,
    ) -> Result<Vec<Row>, CarryError> {
        todo!()
    }

    /// The reader's read: the host's own readings of a span no reader needs to read, else the start of the reader that reads it.
    fn reader(&self, repository: &Repository) -> Result<Out, CarryError> {
        todo!()
    }

    /// What a quiet tip owes, in order: an import of outputs no carry reached, the carry of outputs that owe work, once for each set of them, one follow of an output the job changed since its last settle that departs from the design, the stamps of rows no unit's work stamps, nothing where its settle already stands, else its settle's checks, with what a carry left stale and the open `unchanged:` and outdated rows, as the rows that wait leave them. A tip whose design does not read owes its settle's checks alone, unless they ran.
    fn quiet(
        &self,
        engine: &Engine,
        repository: &Repository,
        tip: &ViewCommit,
    ) -> Result<Quiet, CarryError> {
        todo!()
    }

    /// Whether the settle of `tip` ended, as a host before a restart may have left it.
    fn stands_at(&self, tip: &ViewCommit) -> bool {
        todo!()
    }

    /// The carry the tip `look` read owes before any other work: an import of outputs no carry reached, else the carry of outputs that owe work, once for each set of them, since each owed output has work a carry does.
    pub(crate) fn carry_owed(&self, look: &Look) -> Option<OwedCarry> {
        todo!()
    }

    /// The first of `departing`, the outputs the job changed since its last settle that depart from the design at `tree`, the tip, that no decision or row names yet, with what its follow does: a person's edit moved it last when it no longer holds the blob its carry left.
    fn departed(
        &self,
        engine: &Engine,
        tree: &fair_project::Snapshot<'_>,
        departing: Vec<crate::Departing>,
    ) -> Result<Option<Departed>, CarryError> {
        todo!()
    }
}

impl Carrying {
    /// Every read the state makes due now, in the look's order: the first own commit owed, else the rows that wait, while the land machine is free and HEAD is on the job branch past any own land git refused; a submitted reading or worker report; then, while work is not held, the slot's work: a free slot's next work, the reader's start, a running change's branch-move check, results, steps and land, or a dropped change's land. A read whose readout moved nothing at this version and HEAD is not due again.
    pub(crate) fn due(&self) -> Vec<SlotRead> {
        todo!()
    }

    /// Reads that move the job's work, pushed only while work is not paused: a free slot's next work, the reader's start, a running change's branch-move check, judges, steps and land, or a dropped change's land.
    fn work_due(&self, head: Option<&ViewCommit>, land_free: bool, reads: &mut Vec<SlotRead>) {
        todo!()
    }

    /// The next work of a free slot at `head` over the tip `tip`, in order: the follow of the edit's commits, the commits past the tip, the tip's index, the head of the owed work ([`Owed::next`](crate::owed::Owed::next)), then the settle. A cascade that waits on its blast decision holds the slot free.
    fn free_work(&self, head: &ViewCommit, tip: &ViewCommit) -> Option<ReadAsk> {
        todo!()
    }

    /// A read failed with `error`: a read of a task is asked again once when the machine failed, else it sticks the task with the cause, and a read of no task says the failure.
    fn read_failed(&mut self, key: &ReadKey, error: &CarryError, next: &mut Next) {
        todo!()
    }

    /// A read ended: its readout's move, and what follows. A job that ended takes none. A readout read over a part that moved since its copy is not taken, and its read is asked again while what it reads is due; one taken over a copy that was the state as it stands, which moved nothing, is not asked again until the state or HEAD moves.
    pub(crate) fn took(&mut self, readout: SlotReadout) -> Next {
        todo!()
    }

    /// The tip settled at `at`: the job's changes since start from it, and the outputs the look followed may be followed again; an edit that owed no further change ends clean here too.
    pub(crate) fn settled_at(&mut self, at: &ViewCommit) {
        todo!()
    }

    /// The settle of the tip ended at `at`, `owing` or not: only a tip that owes nothing moves the commit the job's changes start from.
    fn stood(&mut self, at: &ViewCommit, owing: bool) {
        todo!()
    }

    /// Every settle ends here.
    pub(crate) fn stand(
        &mut self,
        at: &ViewCommit,
        owing: crate::own::Owing,
        failed: Vec<CheckResult>,
        next: &mut Next,
    ) {
        todo!()
    }

    /// Takes a build's read: the gaps and the findings its settle's check left, then the build, which waits for the run a move of the findings owes.
    fn build_taken(
        &mut self,
        next: &mut Next,
        of: &mut BuildOf,
        build: Build,
        (found, gaps): (Option<Seen>, Option<Gaps>),
    ) {
        todo!()
    }

    /// Takes the gaps a settle's check left at `at`, none where it gave no verdict: while that check is current, says them where they differ from the ones last said.
    fn gaps_read(&mut self, next: &mut Next, at: &ViewCommit, gaps: Option<Gaps>) {
        todo!()
    }

    /// Whether a settle's check of `at` is still current: no change runs and `at` is the tip, so its findings are the ones the next carry plans over.
    fn current(&self, at: &ViewCommit) -> bool {
        todo!()
    }

    /// Drops each owed evidence build of a settle's checks; one under way read the lands part, so it is not taken either.
    fn drop_checks_build(&mut self) {
        todo!()
    }

    /// Leaves the tip unsettled with no evidence build of a settle's checks owed, so no settle that began before stands, and the next look plans what is owed and settles the tip after it.
    pub(crate) fn unsettle(&mut self) {
        todo!()
    }

    /// Takes the index a read made of `tip`, if any, and marks the tip indexed. A failing indexer emits its failure once, records an empty index for its code tree so unchanged code is not re-indexed, and still marks the tip indexed so adoption, planning, and settling proceed on syntax edges.
    fn index_taken(
        &mut self,
        next: &mut Next,
        tip: ViewCommit,
        made: Result<Option<Box<IndexMade>>, (fair_base::TreeId, CarryError)>,
    ) {
        todo!()
    }

    /// Takes what a check left of the findings the pages show, none where it gave no verdict, which leaves the snapshot as it is. A move of them owes, where `owes`, a run of the stale units of the layers that show findings. Whether it queued a run.
    pub(crate) fn found_read(&mut self, found: Option<Seen>, owes: bool) -> bool {
        todo!()
    }

    /// The read of `task`'s report refused it for `why`, which its seat is told.
    fn report_refused(&mut self, next: &mut Next, task: TaskId, why: ReportRefused) {
        todo!()
    }

    /// The settle's checks did not pass at `at`: the run that writes again what they name, or with nothing new to wake, the tip settles failed. A move of the findings the pages show owes its run in the same way, so the tip does not settle. While that check is current, the rows its design check finds that no row holds wait for a rows commit, and the tip settles again on it.
    fn checks_failed(
        &mut self,
        next: &mut Next,
        (at, failed, fix, owing): (ViewCommit, Vec<CheckResult>, Option<Fix>, crate::own::Owing),
        unopened: Vec<Row>,
        (found, gaps): (Option<Seen>, Option<Gaps>),
    ) {
        todo!()
    }

    /// Takes a pass's read: the carry the tip owes first, which leaves the pass owed to read again once it lands, else what the pass decided and left.
    fn take_pass(&mut self, next: &mut Next, read: PassRead) {
        todo!()
    }

    /// Owes the carry a tip owes before any other work: an import, or the carry of the outputs that owe work, which the look names as stale.
    fn take_carry(&mut self, next: &mut Next, carry: OwedCarry) {
        todo!()
    }

    /// Takes what a quiet tip owes, read at the tip with the slot free: an import, the carry at the job's start, one follow of a departing output, the settle's checks, or nothing where its settle stands.
    fn take_quiet(&mut self, next: &mut Next, tip: ViewCommit, quiet: Quiet) {
        todo!()
    }

    /// Takes a span the look read, over the edit and the free slot as they stand: commits to read begin the reader, or are taken at once as overrides say; none moves the tip to the head.
    fn take_span(&mut self, next: &mut Next, span: UnreadSpan) {
        todo!()
    }

    /// Opens the reader's session with `start`, once the room has one.
    fn open_reader(&mut self, next: &mut Next, start: ReaderStart) {
        todo!()
    }

    /// Takes a judged result, which takes the result that waited: its accept, and the verdict its worker is told.
    fn take_judged(&mut self, next: &mut Next, judged: crate::Judged) {
        todo!()
    }

    fn take_blocked(&mut self, next: &mut Next, blocked: crate::task::BlockedUpstream) {
        todo!()
    }

    /// Takes a read report, which takes the first report that waited, whose outcome its worker is told: a row of an edit that cannot be met, on a change that carries a person's edit, waits on a person's decision.
    pub(crate) fn take_report(&mut self, next: &mut Next, task: TaskId, read: Option<ReportRead>) {
        todo!()
    }
}

/// The row of an output that departs from the design after a follow, which the job settles with open.
fn departs_row(path: RepoPath, what: &crate::LayerWords) -> Row {
    todo!()
}

/// Tells the session of `seat`, when the task has one.
fn tell(next: &mut Next, seat: Option<SeatId>, tell: Tell) {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::{ReadAsk, SlotRead};
    use crate::job::BuildOf;
    use crate::owed::Due;
    use crate::state::StateKey;
    use crate::stories::ReadFixture;
    use crate::{Ask, ChangeId, TaskId};
    use fair_layer::engine::Made;

    fn run_ask(fixture: &ReadFixture, ask: ReadAsk) -> Vec<StateKey> {
        todo!()
    }

    fn assert_reads(fixture: &ReadFixture, label: &str, ask: ReadAsk, expected: &[StateKey]) {
        todo!()
    }

    fn check_idle_asks(fixture: &mut ReadFixture) {
        todo!()
    }

    fn check_build_asks(fixture: &ReadFixture) {
        todo!()
    }

    fn check_running_asks() {
        todo!()
    }

    /// Runs every `ReadAsk` variant (including every `BuildOf` variant) through `SlotRead::run` and asserts the recorded read keys include the state parts that ask actually reads.
    #[test]
    fn each_read_ask_records_the_parts_it_reads() {
        todo!()
    }

    /// An owed own build and a change's build at the same head have distinct `ReadKey`s so neither collides in the host or spent memo.
    #[test]
    fn read_key_distinguishes_owed_own_build_from_change_build_at_one_head() {
        todo!()
    }
}
