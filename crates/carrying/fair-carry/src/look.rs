//! The reads the slot asks off the owner, and the look's order. A read is a
//! value that says its own identity and lane, names only what it reads, and
//! runs itself over a copy of the state, reading any statement it takes off
//! that copy; its readout carries the version of the copy and goes back to
//! [`Carrying::took`], which takes it only when no part it read moved since,
//! and spends its key only when the copy was the state as it stands.
//! [`Carrying::due`] holds the look's order: every read the state makes
//! due, each statement that waits among them.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NodeKey, ObjectId, PartVersion, ReadKind, RepoPath, ShortHash};
use fair_project::{Repository, Snapshot, ViewCommit};
use fair_propagate::{CarryRecord, Rows, kinds};
use fair_run::{CheckOn, CheckResult, Checks};
use fair_schedule::Plan;

use crate::change::Change;
use crate::job::{Build, BuildOf, Built};
use crate::trees;

use crate::designing::{DesignRound, Designs};
use crate::engine::{Look, Seen};
use crate::error::Carried;
use crate::imports::Imported;
use crate::mismatch::WithPerson;
use crate::owed::{Due, DueAsk};
use crate::reading::Reading;
use crate::slot::{
    Action, Checking, Decided, Gaps, Head, Next, RefusedReading, ReportedFinding, Said, SeatMove,
    Settling, Slot, Start, TaskEnded, Tell, settle_asks,
};
use crate::state::{StateFoundKind, StateKey, StateRead};
use crate::task::{JudgeOut, NoticeKind};
use crate::waiting::Waiting;
use crate::{
    Ask, CarryError, Carrying, CheckedReading, Direction, Engine, Fix, Follow, HandEdited,
    IndexMade, MismatchId, PassRead, Plans, ReaderStart, ReadingRefused, ReportRead, ReportRefused,
    Rerun, ReviewAsk, Row, SeatId, StateFound, Stepped, TaskHolder, TaskId, TaskState, UnreadSpan,
    WhatIsWrong,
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
        ReadKey {
            kind: ReadKind::LOOK,
            build: None,
            task: None,
            commit: Some(head),
        }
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
    /// The steps of every import that waits on nothing but others.
    Imports,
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

/// What a read gave, with the version of the copy of the state it read and the parts of it it read. Only [`SlotRead::run`] makes one, and only `Carrying::took` takes it.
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
        &self.read
    }

    /// This read as one that failed with `error`, for a story of a read the machine fails.
    pub(crate) fn failed(mut self, error: CarryError) -> SlotReadout {
        self.out = Out::Failed(error);
        self
    }

    /// What it brings to the settle of `to`, which has not taken it: an event of the design's `SettleEvent`, with each value it carries.
    #[cfg(test)]
    pub(crate) fn settle_event(&self, to: &Carrying) -> Option<crate::slot::Came> {
        let findings_moved = |at: &ViewCommit, found: &Option<Seen>| {
            to.current(at)
                && (found.as_ref())
                    .is_some_and(|seen| seen.found != *to.state.found && !seen.layers.is_empty())
        };
        match &self.out {
            Out::Settle(_, Quiet::Checks(..)) => Some(("checks_due", Vec::new())),
            Out::ChecksFailed {
                at,
                fix,
                found,
                owing,
                ..
            } => Some((
                "checks_fail",
                vec![
                    ("fix", fix.is_some()),
                    ("findings_moved", findings_moved(at, found)),
                    ("rows_owed", !owing.rows.is_empty()),
                ],
            )),
            Out::Build(BuildOf::SettleChecks { at, .. }, Build::Built(built), found, _) => {
                let moved = findings_moved(at, found);
                // Evidence that is a commit lands later, unless the findings it was read with moved.
                (moved || built.unchanged).then(|| {
                    let mut brings = vec![("findings_moved", moved)];
                    brings.extend(built.leaving.owes_rows().map(|owes| ("rows_owed", owes)));
                    ("checks_landed", brings)
                })
            }
            _ => None,
        }
    }

    /// The report payload, when this readout is a successful report read.
    pub(crate) fn into_report(self) -> Option<(TaskId, ReportRead)> {
        if let Out::Report(task, Ok(read)) = self.out {
            Some((task, *read))
        } else {
            None
        }
    }
}

/// What a tip owes before any other work, a pass's next batch included: the look at a quiet tip and the pass's read both find it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwedCarry {
    /// Outputs exist that no carry reached: an import.
    Import,
    /// Someone compared these nodes with their code, each at its fold, and the stamps of their rows do not show it: a rows commit with no worker.
    Compared(BTreeMap<NodeKey, ShortHash>),
    /// Outputs owe work that the look did not start a carry of last, with the deliverables they belong to.
    Start {
        outputs: Vec<fair_base::RepoEntry>,
        deliverables: BTreeSet<NodeKey>,
    },
}

/// What a quiet tip owes, or the checks of its settle.
#[derive(Debug)]
enum Quiet {
    /// What the tip owes before anything else.
    Carry(OwedCarry),
    /// An output the job changed since its last settle departs from the design: one follow of it.
    Departs(Departed),
    /// Rows of the ties table to stamp, where no unit owes work: a rows commit with no worker.
    Stamps,
    /// The tip's settle stands, and it owes nothing before its checks, which ran.
    Stands,
    /// What it finds of the first work on the design that the job owes.
    Designs(crate::designing::Designs),
    /// The tip's settle stands, and the project has the host go on with this work on the design.
    Tends(crate::DesignRun),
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
    /// Whether the project has the host work on the design once the tip is settled, so the look reads the tip again then.
    tends: bool,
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

/// Why a read made no index of a tip's code: the indexer failed over the code tree `code`, or the tree did not read.
#[derive(Debug)]
struct NoIndexMade {
    code: Option<fair_base::TreeId>,
    error: CarryError,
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
    Imports(Box<Imported>),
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
        /// The review the tip's settle asks about the mismatches it found, if it can.
        review: Option<Box<ReviewAsk>>,
    },
    Pass(Box<PassRead>),
    Index(ViewCommit, Result<Option<Box<IndexMade>>, NoIndexMade>),
    Settle(ViewCommit, Quiet),
    Under(Box<crate::under::Under>),
}

/// The commits and blobs a read built, which the host holds from gc until `Carrying::took` takes them.
impl fair_base::Parts<ObjectId> for SlotReadout {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        match &self.out {
            Out::Follow(follow) => follow.parts(each),
            Out::Plan(Plans::Planned(planned)) => planned.parts(each),
            Out::Imports(imported) => imported.parts(each),
            Out::Step(stepped) => stepped.parts(each),
            Out::Judge(judged) => judged.parts(each),
            Out::Build(_, Build::Built(built), ..) | Out::Look(Looked::Ids(built)) => {
                built.parts(each);
            }
            Out::Pass(read) => read.parts(each),
            Out::Index(_, Ok(Some(made))) => made.parts(each),
            Out::Index(_, Ok(None) | Err(_))
            | Out::Failed(_)
            | Out::Look(Looked::Held | Looked::Span(_))
            | Out::Reader(_)
            | Out::HostRead(_)
            | Out::Reading(_)
            | Out::Plan(Plans::Nothing(_))
            | Out::Report(..)
            | Out::Build(_, Build::Unbuilt(_), ..)
            | Out::ChecksFailed { .. }
            | Out::Settle(..)
            | Out::Under(_) => {}
        }
    }
}

impl SlotRead {
    fn of(reads: ReadAsk) -> SlotRead {
        SlotRead { reads }
    }

    /// What the host's record and its events call it.
    #[must_use]
    pub fn kind(&self) -> ReadKind {
        match &self.reads {
            ReadAsk::Look { .. } => ReadKind::LOOK,
            ReadAsk::Reader => ReadKind::READER,
            ReadAsk::Reading => ReadKind::READING,
            ReadAsk::Follow => ReadKind::FOLLOW,
            ReadAsk::Plan { .. } => ReadKind::PLAN,
            ReadAsk::Imports | ReadAsk::Step(_) => ReadKind::STEP,
            ReadAsk::Judge(_) => ReadKind::JUDGE,
            ReadAsk::Report(_) => ReadKind::REPORT,
            ReadAsk::Build { .. } => ReadKind::BUILD,
            ReadAsk::Pass(_) => ReadKind::PASS,
            ReadAsk::Index(_) => ReadKind::INDEX,
            ReadAsk::Settle(_) => ReadKind::SETTLE,
            ReadAsk::Under { .. } => ReadKind::UNDER,
        }
    }

    /// The task it reads, if any.
    #[must_use]
    pub(crate) fn task(&self) -> Option<TaskId> {
        match &self.reads {
            ReadAsk::Step(task) | ReadAsk::Judge(task) | ReadAsk::Report(task) => Some(*task),
            ReadAsk::Look { .. }
            | ReadAsk::Reader
            | ReadAsk::Reading
            | ReadAsk::Follow
            | ReadAsk::Plan { .. }
            | ReadAsk::Imports
            | ReadAsk::Build { .. }
            | ReadAsk::Pass(_)
            | ReadAsk::Index(_)
            | ReadAsk::Settle(_)
            | ReadAsk::Under { .. } => None,
        }
    }

    /// The commit it reads, if it reads one the state names.
    #[must_use]
    pub(crate) fn commit(&self) -> Option<&ViewCommit> {
        match &self.reads {
            ReadAsk::Look { onto: head, .. }
            | ReadAsk::Build { head, .. }
            | ReadAsk::Under { head, .. } => Some(head),
            ReadAsk::Plan { parent, .. } => Some(parent),
            ReadAsk::Pass(tip) | ReadAsk::Index(tip) | ReadAsk::Settle(tip) => Some(tip),
            ReadAsk::Reader
            | ReadAsk::Reading
            | ReadAsk::Follow
            | ReadAsk::Imports
            | ReadAsk::Step(_)
            | ReadAsk::Judge(_)
            | ReadAsk::Report(_) => None,
        }
    }

    /// The kind of commit it builds, if it is a build read.
    #[must_use]
    pub(crate) fn build(&self) -> Option<crate::JobCommit> {
        match &self.reads {
            ReadAsk::Build { of, .. } => Some(of.kind()),
            _ => None,
        }
    }

    /// Its identity, by which the host runs one read of a key at a time.
    #[must_use]
    pub fn key(&self) -> ReadKey {
        ReadKey {
            kind: self.kind(),
            build: self.build(),
            task: self.task(),
            commit: self.commit().cloned(),
        }
    }

    /// Where it runs over `carrying`: a judge of a worker's workspace on the worktree lane of the seat that still holds its task, every other read off the owner.
    #[must_use]
    pub fn lane(&self, carrying: &Carrying) -> ReadLane {
        let ReadAsk::Judge(task) = &self.reads else {
            return ReadLane::Free;
        };
        match carrying.state.tasks.state(*task) {
            Some(TaskState::Handed { seat, .. })
                if carrying.state.seats.of_task(*task) == Some(*seat) =>
            {
                ReadLane::Worktree(*seat)
            }
            _ => ReadLane::Free,
        }
    }

    /// What a newer read of this kind does to an older one in flight: a look replaces an older look since it reads every commit the older read, and every other kind runs in turn.
    #[must_use]
    pub fn order(&self) -> ReadOrder {
        match &self.reads {
            ReadAsk::Look { .. } => ReadOrder::Replaces,
            ReadAsk::Reader
            | ReadAsk::Reading
            | ReadAsk::Follow
            | ReadAsk::Plan { .. }
            | ReadAsk::Imports
            | ReadAsk::Step(_)
            | ReadAsk::Judge(_)
            | ReadAsk::Report(_)
            | ReadAsk::Build { .. }
            | ReadAsk::Pass(_)
            | ReadAsk::Index(_)
            | ReadAsk::Settle(_)
            | ReadAsk::Under { .. } => ReadOrder::InTurn,
        }
    }

    /// Runs the read over `carrying`, a copy of the state the answer left: it reads git, the design and the checks, and any statement it takes off the copy, builds the git objects it needs, and moves nothing. Every part read is recorded through `StateRead`.
    #[must_use]
    pub fn run(
        self,
        carrying: &Carrying,
        engine: &Engine,
        repository: &Repository,
        checks: &Checks,
    ) -> SlotReadout {
        let key = self.key();
        let tracked = StateRead::new(&carrying.state);
        let out = run(self.reads, &tracked, engine, repository, checks).unwrap_or_else(Out::Failed);
        let read = tracked.into_keys();
        SlotReadout {
            at: carrying.version(),
            key,
            read,
            out,
        }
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
    Ok(match reads {
        ReadAsk::Look { tip, head, onto } => {
            // Look depends on tip, edit, slot and land machine standing as when scheduled.
            let _ = (read.tip(), read.edit(), read.slot());
            let builds = read.lands().builds_at(&onto);
            match StateRead::ids(repository, &tip, &onto)? {
                Some(_) if !builds => Out::Look(Looked::Held),
                Some(built) => Out::Look(Looked::Ids(Box::new(built))),
                None => Out::Look(Looked::Span(Box::new(Engine::span(
                    repository, &tip, &head,
                )?))),
            }
        }
        ReadAsk::Reader => read.reader(engine, repository)?,
        ReadAsk::Reading => Out::Reading(read.check_reading(repository)?.map(Box::new)),
        ReadAsk::Follow => {
            let _ = (read.tip(), read.slot());
            let head = (read.edit().editing.head().cloned()).ok_or(CarryError(
                Carried::Nothing(crate::StateFound(crate::state::StateFoundKind::EditClean)),
            ))?;
            let design = checks.design_of(&head)?;
            Out::Follow(Box::new(read.follow(
                engine,
                repository,
                (&head, &design),
            )?))
        }
        ReadAsk::Plan { ask, parent } => {
            let _ = (read.tip(), read.slot(), read.owed());
            Out::Plan(read.plan(engine, repository, *ask, &parent)?)
        }
        ReadAsk::Imports => Out::Imports(Box::new(read.import(engine, repository)?)),
        ReadAsk::Step(task) => Out::Step(Box::new(read.step(engine, repository, task)?)),
        ReadAsk::Judge(task) => Out::Judge(read.judge(engine, repository, task)?),
        ReadAsk::Report(task) => Out::Report(
            task,
            read.read_report(engine, repository, task)?.map(Box::new),
        ),
        ReadAsk::Build { of, head } => read.read_build(engine, repository, checks, of, &head)?,
        ReadAsk::Pass(tip) => {
            let _ = read.tip();
            Out::Pass(Box::new(read.read_pass(engine, repository, &tip)?))
        }
        ReadAsk::Index(tip) => {
            let failed = |code| move |error| NoIndexMade { code, error };
            let made = match read.index_due(repository, &tip).map_err(failed(None)) {
                Ok(Some(code)) => (engine.index(repository, checks, &tip, code.clone()))
                    .map(|made| Some(Box::new(made)))
                    .map_err(failed(Some(code))),
                Ok(None) => Ok(None),
                Err(none) => Err(none),
            };
            Out::Index(tip, made)
        }
        ReadAsk::Settle(tip) => {
            let _ = (read.tip(), read.slot(), read.owed(), read.lands());
            let quiet = read.quiet(engine, repository, &tip)?;
            Out::Settle(tip, quiet)
        }
        ReadAsk::Under { from, head } => {
            let _ = (read.tip(), read.work(), read.lands());
            Out::Under(Box::new(read.under(engine, repository, &from, &head)?))
        }
    })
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
        let _ = (self.tip(), self.lands());
        let mut found = None;
        let mut gaps = None;
        if let BuildOf::SettleChecks { at, heard } = &mut of {
            let run = checks.design_of(at).ok();
            let failed: Vec<_> = heard
                .iter()
                .filter(|result| !result.outcome().passed())
                .cloned()
                .collect();
            let unopened = match (&run, failed.is_empty()) {
                (Some(run), false) => self.unopened(engine, repository, at, run)?,
                _ => Vec::new(),
            };
            gaps = (run.as_ref())
                .and_then(|run| run.findings().ok().map(|found| Gaps::of(found, heard)));
            let tree = repository.at(at)?;
            found = match tree.at() {
                Ok(project) => engine.found_of(project.design(), || tree.at().ok(), || run),
                Err(_) => None,
            };
            if !failed.is_empty() {
                let tree = repository.at(at)?;
                let look = engine.look(&tree, self.found())?;
                let mismatched = failed.iter().any(|run| run.mismatches().next().is_some());
                let review = if mismatched || !self.job().mismatches.asked().is_empty() {
                    self.reviews().settle_ask(repository, at)?
                } else {
                    None
                };
                return Ok(Out::ChecksFailed {
                    review: review.map(Box::new),
                    at: at.clone(),
                    fix: look.fix(self, heard).map(Box::new),
                    failed,
                    found,
                    gaps,
                    owing: Box::new(StateRead::owing(repository, at, &tree)?),
                    unopened,
                });
            }
        }
        let build = self.build_own(engine, repository, checks, &of, head)?;
        Ok(Out::Build(of, build, found, gaps))
    }

    /// The rows of the findings of `design`, the design check of `at`, that the open rows at `at` lack, as the rows that wait leave them; none where `at`'s design, ties or rows do not read, as a tip whose design does not read owes its settle's checks alone.
    pub(crate) fn unopened(
        &self,
        engine: &Engine,
        repository: &Repository,
        at: &ViewCommit,
        design: &fair_run::DesignRun,
    ) -> Result<Vec<Row>, CarryError> {
        let tree = repository.at(at)?;
        let (Ok(project), read) = (tree.at(), Rows::at(&tree)?) else {
            return Ok(Vec::new());
        };
        let Ok(ties) = project.ties_at() else {
            return Ok(Vec::new());
        };
        if !read.bad.is_empty() || !project.design().unread().is_empty() {
            return Ok(Vec::new());
        }
        let kinds = engine.row_kinds();
        let mut open = read.rows;
        self.waiting().leave(&mut open, &kinds);
        let lost = crate::reading::lost_ties(&open, ties, &kinds);
        Ok(crate::reading::new_findings(design, &lost, &open))
    }

    /// The reader's read: the host's own readings of a span no reader needs to read, else the start of the reader that reads it.
    fn reader(&self, engine: &Engine, repository: &Repository) -> Result<Out, CarryError> {
        Ok(match self.host_readings(engine, repository)? {
            Some(readings) => Out::HostRead(readings),
            None => Out::Reader(Box::new(self.reader_start(repository)?)),
        })
    }

    /// What a quiet tip owes, in order: an import of outputs no carry reached, the stamps of nodes someone compared with their code, the carry of outputs that owe work, once for each set of them, one follow of an output the job changed since its last settle that departs from the design, the stamps of rows no unit's work stamps, a round of the work on the design that the job owes, the next such work or nothing where its settle already stands, else its settle's checks, with what a carry left stale and the open `unchanged:` and outdated rows, as the rows that wait leave them. A tip whose design does not read owes its settle's checks alone, unless they ran.
    fn quiet(
        &self,
        engine: &Engine,
        repository: &Repository,
        tip: &ViewCommit,
    ) -> Result<Quiet, CarryError> {
        let tree = repository.at(tip)?;
        // A design file that does not read would read as its nodes removed, so the look reads no owed work from the tip until it reads, and its settle's checks say what does not read.
        let (owes, docs) = if tree.at()?.design().unread().is_empty() {
            let changed: Vec<RepoPath> = match &self.work().since {
                Some(since) => tree.since(&repository.at(since)?)?.into_keys().collect(),
                None => Vec::new(),
            };
            let (look, departing) = engine.look_departing(&tree, &changed, self.found())?;
            if let Some(carry) = self.carry_owed(&tree, &look)? {
                return Ok(Quiet::Carry(carry));
            }
            let stale = look.stale();
            if let Some(departed) = self.departed(engine, &tree, departing)? {
                return Ok(Quiet::Departs(departed));
            }
            if stale.is_empty()
                && trees::stamped(&tree, &BTreeMap::new(), &BTreeMap::new(), tree.ties()?)?
                    .is_some()
            {
                return Ok(Quiet::Stamps);
            }
            if let Some(run) = self.owed().design() {
                return Ok(Quiet::Designs(
                    self.designs(engine, repository, &tree, &look, run)?,
                ));
            }
            if self.stands_at(tip) {
                let tends = self.tends(engine, &tree, &look)?;
                return Ok(tends.map_or(Quiet::Stands, Quiet::Tends));
            }
            let mut open = Rows::at(&tree)?.rows;
            self.waiting().leave(&mut open, &engine.row_kinds());
            let ties = tree.at()?.ties_at().map_err(trees::unreadable)?;
            let (unchanged, answered): (Vec<Row>, Vec<Row>) = (open.iter())
                .filter(|row| row.unchanged().is_some())
                .cloned()
                .partition(|row| {
                    (row.unchanged())
                        .is_some_and(|(node, _)| ties.of_node(node).any(|tied| tied.lags()))
                });
            let outdated = open.outdated(&tree)?.into_iter().cloned().collect();
            let docs = look.doc_deliverables();
            (
                Some(TipOwes {
                    stale,
                    unchanged,
                    answered,
                    outdated,
                    tends: tree.settings()?.tends_design,
                }),
                docs,
            )
        } else if self.stands_at(tip) {
            return Ok(Quiet::Stands);
        } else {
            (None, Vec::new())
        };
        let mut on = CheckOn::commit(repository, tip)?;
        let runs = match tree.at() {
            Ok(at) => {
                let in_use = engine.layers().in_use();
                if let Some(keys) = in_use.limited_to(at.design()) {
                    on = on.settling(keys, in_use.runs_project_checks(at.design()));
                }
                (in_use.read(at).runs())
                    .map_err(|(layer, e)| CarryError(Carried::Layer(layer, e)))?
            }
            Err(error) if fair_base::Fails::failure(&error).of_the_files() => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        let checking = Checking::settle(tip.clone(), settle_asks(&on, &runs, &docs));
        Ok(Quiet::Checks(on, runs, docs, checking, owes))
    }

    /// Whether the settle of `tip` ended, as a host before a restart may have left it.
    fn stands_at(&self, tip: &ViewCommit) -> bool {
        matches!(&self.work().settle, Settling::Settled { at, .. } if at == tip)
    }

    /// What `tree`, the tip `look` read, owes before any other work: an import of outputs no carry reached, else the stamps of nodes someone compared with their code, whose old stamps read as owed work, else the carry of outputs that owe work, once for each set of them, since each owed output has work a carry does.
    pub(crate) fn carry_owed(
        &self,
        tree: &Snapshot<'_>,
        look: &Look,
    ) -> Result<Option<OwedCarry>, CarryError> {
        if !look.adopted().is_empty() {
            return Ok(Some(OwedCarry::Import));
        }
        let compared = (tree.at()?.compared().map_err(trees::unreadable)?).unstamped();
        if !compared.is_empty()
            && trees::stamped(tree, &compared, &BTreeMap::new(), tree.ties()?)?.is_some()
        {
            return Ok(Some(OwedCarry::Compared(compared)));
        }
        let outputs = look.stale();
        let starts = !outputs.is_empty() && outputs != self.work().owed_carried;
        Ok(starts.then(|| OwedCarry::Start {
            outputs,
            deliverables: look.stale_deliverables(),
        }))
    }

    /// The first of `departing`, the outputs the job changed since its last settle that depart from the design at `tree`, the tip, that no decision or row names yet, with what its follow does: a person's edit moved it last when it no longer holds the blob its carry left.
    fn departed(
        &self,
        engine: &Engine,
        tree: &fair_project::Snapshot<'_>,
        departing: Vec<crate::Departing>,
    ) -> Result<Option<Departed>, CarryError> {
        if departing.is_empty() {
            return Ok(None);
        }
        let work = self.work();
        let open = Rows::at(tree)?.rows;
        let record = CarryRecord::at(tree, engine.layers())?;
        for departing in departing {
            let path = departing.path;
            let named = open.has_kind_at(&crate::RowAt::Path(path.clone()), &kinds::DEPARTS);
            if named || work.departs.contains_key(&path) {
                continue;
            }
            let now = tree.blob(&path)?;
            let carried = record
                .outputs()
                .get(&path)
                .map(|carried| carried.blob().clone());
            let moved_last = (carried.as_ref()).is_some_and(|was| now.as_ref() != Some(was));
            let follow = match (moved_last, work.followed.contains(&path), carried) {
                (true, false, Some(was)) => Following::BackAgain(HandEdited {
                    path: path.clone(),
                    blobs: fair_layer::engine::EditBlobs::Recorded { was, now },
                    origin: fair_base::CommitOrigin::Here,
                }),
                (true, _, _) => Following::PersonDecides,
                (false, false, _) => Following::CodeAgain,
                (false, true, _) => Following::RaiseRow,
            };
            return Ok(Some(Departed {
                path,
                what: departing.what,
                follow,
            }));
        }
        Ok(None)
    }
}

impl Carrying {
    /// Every read the state makes due now, in the look's order: the first own commit owed, else the rows that wait, while the land machine is free and HEAD is on the job branch past any own land git refused; a submitted reading or worker report; then, while work is not held, the slot's work: a free slot's next work, the reader's start, a running change's branch-move check, results, steps and land, or a dropped change's land. A read whose readout moved nothing at this version and HEAD is not due again.
    pub(crate) fn due(&self) -> Vec<SlotRead> {
        let mut reads = Vec::new();
        let state = &self.state;
        let read = SlotRead::of;
        let at = self.live.head.as_ref();
        let is_due = |read: &SlotRead| !self.live.spent.holds(&read.key(), state, at);
        let head = match at {
            Some(Head::On(head)) => Some(head),
            Some(Head::Off) | None => None,
        };
        let land_free = state.lands.free();
        if let Some(head) = head
            && state.lands.builds_at(head)
        {
            let rows = (!state.waiting.is_empty()).then_some(BuildOf::Rows);
            let build = (state.lands.owed.first().cloned().or(rows)).map(|of| {
                read(ReadAsk::Build {
                    of,
                    head: head.clone(),
                })
            });
            reads.extend(build.filter(is_due));
        }
        match &*state.slot {
            Slot::Reading(reading) if reading.given.is_some() => {
                reads.push(read(ReadAsk::Reading));
            }
            Slot::Running(_) if !state.lands.lands_change() => {
                for task in state.tasks.reported_ids() {
                    reads.push(read(ReadAsk::Report(task)));
                }
            }
            Slot::Free
            | Slot::Reading(_)
            | Slot::Running(_)
            | Slot::Dropped(_)
            | Slot::Conflicted { .. } => {}
        }
        if !self.live.paused {
            self.work_due(head, land_free, &mut reads);
        }
        reads.retain(is_due);
        reads
    }

    /// Reads that move the job's work, pushed only while work is not paused: a free slot's next work, the reader's start, a running change's branch-move check, code index, judges, steps and land, or a dropped change's land.
    fn work_due(&self, head: Option<&ViewCommit>, land_free: bool, reads: &mut Vec<SlotRead>) {
        let state = &self.state;
        let read = SlotRead::of;
        match &*state.slot {
            Slot::Free => {
                // A commit of the job's own moves the tip, and the stamps it holds may leave nothing to carry.
                let builds_own = !reads.is_empty();
                if let (Some(head), Some(tip), true) = (head, state.tip(), land_free)
                    && !builds_own
                {
                    reads.extend(self.free_work(head, tip).map(read));
                }
            }
            Slot::Reading(reading) => {
                // The room is no part of the state, so a start read while it is full would be spent and never asked again.
                let fits = (self.room())
                    .is_some_and(|room| self.state.seats.fits_one(room, self.outside()));
                if !reading.opened && reading.given.is_none() && fits {
                    reads.push(read(ReadAsk::Reader));
                }
            }
            Slot::Running(change) => {
                if !state.lands.lands_change() {
                    let from = state.tip();
                    let seen_here = |seen: &crate::slot::UnderSeen| {
                        seen.change == change.id && Some(&seen.head) == head
                    };
                    if let (Some(head), Some(from)) = (head, from)
                        && head != from
                        && !state.work.under_read.as_ref().is_some_and(seen_here)
                    {
                        reads.push(read(ReadAsk::Under {
                            from: from.clone(),
                            head: head.clone(),
                        }));
                    }
                    let unindexed = self.unindexed(change);
                    if let Some(tip) = unindexed {
                        reads.push(read(ReadAsk::Index(tip.clone())));
                    }
                    let judgeable = state.tasks.judging_ids().into_iter().filter(|task| {
                        !self.live.checks_asked.contains_key(task)
                            && state.tasks.get(*task).is_some_and(|r| r.report().is_none())
                            && (unindexed.is_none() || !self.moves_shapes(change, *task))
                    });
                    reads.extend(judgeable.map(|task| read(ReadAsk::Judge(task))));
                    let (imports, steps) = self.ready_by_import();
                    if !imports.is_empty() {
                        reads.push(read(ReadAsk::Imports));
                    }
                    reads.extend((steps.into_iter()).map(|task| read(ReadAsk::Step(task))));
                    if state.tasks.all_closed()
                        && !state.tasks.has_deciding()
                        && state.accepts.audits_done()
                        && land_free
                        && let Some(head) = head
                    {
                        reads.push(read(ReadAsk::Build {
                            of: BuildOf::Change,
                            head: head.clone(),
                        }));
                    }
                }
            }
            Slot::Dropped(_) => {
                if land_free && let Some(head) = head {
                    reads.push(read(ReadAsk::Build {
                        of: BuildOf::Drop,
                        head: head.clone(),
                    }));
                }
            }
            Slot::Conflicted { .. } => {}
        }
    }

    /// The commit `change` is over, while the look has yet to index its code and an open task of the change may move a shape that other code refers to. The index is made beside the workers, and their results wait for it.
    fn unindexed<'c>(&self, change: &'c Change<Plan>) -> Option<&'c ViewCommit> {
        let state = &self.state;
        (state.work.indexed.as_ref() != Some(&change.parent)
            && (state.tasks.open()).any(|(task, _)| self.moves_shapes(change, task)))
        .then_some(&change.parent)
    }

    /// Whether the result of `task` may move a shape that other code refers to: a layer that says so writes it, and it is no import, which writes no code.
    fn moves_shapes(&self, change: &Change<Plan>, task: TaskId) -> bool {
        let tasks = &self.state.tasks;
        let writes =
            (tasks.get(task)).is_some_and(|run| run.entry().direction() != Direction::Import);
        writes && (change.stage_of(task, tasks)).is_some_and(|stage| stage.layer.tracks_referrers())
    }

    /// The next work of a free slot at `head` over the tip `tip`, in order: the follow of the edit's commits, the commits past the tip, the head of the owed work ([`Owed::next`](crate::owed::Owed::next)), then the settle. A cascade that waits on its blast decision holds the slot free.
    fn free_work(&self, head: &ViewCommit, tip: &ViewCommit) -> Option<ReadAsk> {
        let state = &self.state;
        let work = &state.work;
        if state.edit.editing.unfollowed() {
            return Some(ReadAsk::Follow);
        }
        if let Some(under) = &work.under {
            return Some(ReadAsk::Look {
                tip: under.from.clone(),
                head: under.to.clone(),
                onto: head.clone(),
            });
        }
        if head != tip {
            return Some(ReadAsk::Look {
                tip: tip.clone(),
                head: head.clone(),
                onto: head.clone(),
            });
        }
        if let Some(due) = state.owed().next() {
            return match due {
                Due::Plan(owed) if matches!(owed.ask(), Ask::Carry) && self.blast_holds() => None,
                Due::Plan(owed) => Some(ReadAsk::Plan {
                    ask: owed,
                    parent: tip.clone(),
                }),
                Due::ReadPass => Some(ReadAsk::Pass(tip.clone())),
            };
        }
        match &work.settle {
            Settling::Checking { tip: at, .. } if at == tip => None,
            Settling::Settled { at, .. } if at == tip && self.live.looked.as_ref() == Some(tip) => {
                None
            }
            Settling::Unsettled | Settling::Checking { .. } | Settling::Settled { .. } => {
                Some(ReadAsk::Settle(tip.clone()))
            }
        }
    }

    /// A read failed with `error`: a read of tasks fails each of them, and a read of no task says the failure.
    fn read_failed(&mut self, key: &ReadKey, error: &CarryError, next: &mut Next) {
        let tasks = match key.task {
            Some(task) => vec![task],
            None if key.kind == ReadKind::STEP => self.ready_by_import().0,
            None => Vec::new(),
        };
        if tasks.is_empty() {
            next.say(Said::Failed {
                read: key.kind,
                error: fair_base::SaidFailure::of(error),
            });
        }
        for task in tasks {
            self.task_read_failed(task, key.kind, error, next);
        }
    }

    /// The read `read` of `task` failed with `error`: it is asked again once when the machine failed, else the task is stuck on the cause.
    pub(crate) fn task_read_failed(
        &mut self,
        task: TaskId,
        read: ReadKind,
        error: &CarryError,
        next: &mut Next,
    ) {
        let why = fair_base::SaidFailure::of(error);
        if self.retries_read(task, why.kind().of_the_files()) {
            return;
        }
        let on = crate::StuckOn(crate::slot::StuckOnKind::Failed {
            read,
            why: why.clone(),
        });
        if !self.stick(task, on, next) {
            next.say(Said::Failed { read, error: why });
        }
    }

    /// The tasks ready to step: the imports, which one read takes, then the others, each of which has a read of its own.
    fn ready_by_import(&self) -> (Vec<TaskId>, Vec<TaskId>) {
        let is_import = |task: &TaskId| {
            (self.state.tasks.get(*task))
                .is_some_and(|run| run.entry().direction() == Direction::Import)
        };
        self.ready().into_iter().partition(is_import)
    }

    /// Whether a reading waits in the state, whatever its check came to.
    #[must_use]
    pub fn reading_given(&self) -> bool {
        self.state.slot.given().is_some()
    }

    /// Whether the reading handed in waits on a check that has yet to answer.
    #[must_use]
    pub fn reading_judged(&self) -> bool {
        let key = SlotRead::of(ReadAsk::Reading).key();
        let head = self.live.head.as_ref();
        self.reading_given() && !self.live.spent.holds(&key, &self.state, head)
    }

    /// A read ended: its readout's move, and what follows. A job that ended takes none. A readout read over a part that moved since its copy is not taken, and its read is asked again while what it reads is due; one taken over a copy that was the state as it stands, which moved nothing, is not asked again until the state or HEAD moves.
    pub(crate) fn took(&mut self, readout: SlotReadout) -> Next {
        let mut next = Next::default();
        let before = self.version();
        let SlotReadout { at, key, read, out } = readout;
        if self.state.job.ended || !self.state.unmoved(&read, at) {
            return self.answer(next);
        }
        if self.live.paused && matches!(&out, Out::Build(BuildOf::Change | BuildOf::Drop, ..)) {
            return self.answer(next);
        }
        match out {
            Out::Failed(error) => self.read_failed(&key, &error, &mut next),
            Out::Look(Looked::Ids(built)) => self.begin_land(&mut next, *built),
            Out::Look(Looked::Held) => {}
            Out::Look(Looked::Span(span)) => self.take_span(&mut next, *span),
            Out::Reader(start) => self.open_reader(&mut next, *start),
            Out::HostRead(readings) => self.take_readings(readings),
            Out::Reading(Ok(checked)) => {
                self.take_reading(*checked);
                next.act(Action::Seat(SeatMove::Tell {
                    to: TaskHolder::Reader,
                    tell: Tell::Ended(TaskEnded::Done),
                }));
            }
            Out::Reading(Err(refused)) => {
                let of = self.reading_refused(&refused);
                next.act(Action::Seat(SeatMove::Tell {
                    to: TaskHolder::Reader,
                    tell: Tell::Refused(RefusedReading { of, why: refused }),
                }));
            }
            Out::Follow(follow) => self.followed(*follow),
            Out::Plan(Plans::Planned(planned)) => {
                if !self.blast_of(&planned, &mut next) {
                    let tasks = planned.tasks();
                    let nodes = planned.changed_nodes();
                    let (change, retire) = self.begin(*planned);
                    for seat in retire {
                        next.act(Action::Seat(SeatMove::Free(seat)));
                    }
                    next.say(Said::Began {
                        change,
                        tasks,
                        nodes,
                    });
                }
            }
            Out::Plan(Plans::Nothing(unplanned)) => {
                self.unplanned(&unplanned);
                next.say(Said::Unplanned(unplanned.why().clone()));
            }
            Out::Imports(imported) => self.imported(*imported, &mut next),
            Out::Step(stepped) => self.stepped(*stepped, &mut next),
            Out::Judge(out) => match out {
                JudgeOut::Verdict(judged) => self.take_judged(&mut next, *judged),
                JudgeOut::OweChecks { task, asks } => {
                    self.live.checks_asked.insert(task, asks.clone());
                    next.act(Action::Check(Checking::task(task, asks)));
                    return self.answer(next);
                }
                JudgeOut::Blocked(blocked) => {
                    self.take_blocked(&mut next, *blocked);
                }
            },
            Out::Report(task, Ok(read)) => self.take_report(&mut next, task, Some(*read)),
            Out::Report(task, Err(why)) => self.report_refused(&mut next, task, why),
            Out::Build(mut of, build, found, gaps) => {
                self.build_taken(&mut next, &mut of, build, (found, gaps));
            }
            Out::ChecksFailed {
                at,
                failed,
                fix,
                found,
                gaps,
                owing,
                unopened,
                review,
            } => self.checks_failed(
                &mut next,
                (at, failed, fix.map(|fix| *fix), *owing),
                (unopened, review.map(|review| *review)),
                (found, gaps),
            ),
            Out::Pass(read) => self.take_pass(&mut next, *read),
            Out::Index(tip, made) => self.index_taken(&mut next, tip, made),
            Out::Settle(tip, quiet) => self.take_quiet(&mut next, tip, quiet),
            Out::Under(under) => self.take_under(&mut next, *under),
        }
        let head = self.live.head.clone();
        if at == before && self.version() == before {
            self.live.spent.spend(key, (before, read), head.as_ref());
        }
        self.live.spent.prune(&self.state, head.as_ref());
        self.answer(next)
    }

    /// The tip settled at `at`: the job's changes since start from it, and the outputs the look followed may be followed again; an edit that owed no further change ends clean here too.
    pub(crate) fn settled_at(&mut self, at: &ViewCommit) {
        self.stood(at, false);
    }

    /// The settle of the tip ended at `at`, `owing` or not: only a tip that owes nothing moves the commit the job's changes start from.
    fn stood(&mut self, at: &ViewCommit, owing: bool) {
        let state = &mut self.state;
        let work = state.work.edit(&mut state.clock);
        work.settle = Settling::Settled {
            at: at.clone(),
            owing,
        };
        let departs_open = !work.departs.is_empty();
        if !departs_open && !owing {
            work.since = Some(at.clone());
        }
        work.followed.clear();
        self.live.settling_asked = None;
        if !departs_open
            && !self.state.owed().owes_edit()
            && self.in_slot().is_none()
            && self.state.edit.editing.followed()
        {
            self.edit_ended();
        }
    }

    /// Every settle ends here. One that fails by no more than the mismatches its runs found is not over while one of them is looked into or waits on a person: its end is said once the tip settles after that.
    pub(crate) fn stand(
        &mut self,
        at: &ViewCommit,
        owing: crate::own::Owing,
        (failed, review): (Vec<CheckResult>, Option<ReviewAsk>),
        next: &mut Next,
    ) {
        let owed = !owing.rows.is_empty();
        let checked = failed.is_empty();
        self.mismatches_found(at, &failed, review, next);
        let over = checked
            || !self.state.job.mismatches.hold_the_settle()
            || (failed.iter()).any(|run| !run.less_mismatches().outcome().passed());
        if !checked && over {
            next.say(Said::ChecksFailed {
                at: at.clone(),
                failed,
            });
        }
        if owed {
            self.stood(at, true);
            next.say(Said::Owed {
                at: at.clone(),
                rows: owing.rows,
            });
        } else {
            self.settled_at(at);
            if checked {
                next.say(Said::Settled(at.clone()));
            }
        }
        if over {
            next.mark_settled();
        }
    }

    /// Takes the mismatches a settle at `at` found among what `failed`, while its check is current: `review` is asked about each that no review looks into yet, and with none each goes to a person.
    fn mismatches_found(
        &mut self,
        at: &ViewCommit,
        failed: &[CheckResult],
        review: Option<ReviewAsk>,
        next: &mut Next,
    ) {
        let found: Vec<_> = failed.iter().flat_map(CheckResult::mismatches).collect();
        if !self.current(at) || (found.is_empty() && self.state.job.mismatches.is_empty()) {
            return;
        }
        let whole = !failed.iter().any(CheckResult::unjudged);
        let state = &mut self.state;
        let mismatches = &mut state.job.edit(&mut state.clock).mismatches;
        let mut waits = mismatches.found(&found, whole);
        let looked_into = state.reviews.looked_into();
        let mut open = mismatches.asked();
        open.retain(|id| !looked_into.contains(id));
        let ask = match review {
            Some(review) if !open.is_empty() => {
                let lines = (open.iter())
                    .filter_map(|id| Some((*id, mismatches.line(*id)?.to_owned())))
                    .collect();
                next.say(Said::LooksInto(lines));
                Some(review.about(open))
            }
            Some(_) => None,
            None => {
                waits.extend(mismatches.lost(&open));
                None
            }
        };
        let reviews = state.reviews.edit(&mut state.clock);
        reviews.settle_asks(ask);
        mismatches_wait(waits, next);
    }

    /// Takes what a review of mismatches ended with, none where it ended with no answer to those of `asked`: what it says is wrong is written again by one run, after which the tip settles again.
    pub(crate) fn mismatches_judged(
        &mut self,
        asked: &BTreeSet<MismatchId>,
        answers: Option<BTreeMap<MismatchId, WhatIsWrong>>,
        next: &mut Next,
    ) {
        if asked.is_empty() {
            return;
        }
        let state = &mut self.state;
        let mismatches = &mut state.job.edit(&mut state.clock).mismatches;
        let Some(answers) = answers else {
            mismatches_wait(mismatches.lost(asked), next);
            return;
        };
        let (answered, waits) = mismatches.judged(answers);
        mismatches_wait(waits, next);
        if !answered.wrong.is_empty() {
            let note = crate::RunNote::Mismatched(answered.wrong);
            let run = Rerun::of_paths(answered.files.into_iter().collect(), note);
            state.edit_owed().queue(run);
            self.unsettle();
        }
    }

    /// The mismatch `id` is investigated again or let stand, as `decided` says: the tip settles again, which asks a new review or ends.
    pub(crate) fn mismatch_decided(
        &mut self,
        id: MismatchId,
        decided: &Decided,
    ) -> Result<(), StateFound> {
        let state = &mut self.state;
        if !state.job.mismatches.waits(id) {
            return Err(StateFound(StateFoundKind::NoMismatch));
        }
        let again = matches!(decided, Decided::Investigate { .. });
        let job = state.job.edit(&mut state.clock);
        job.mismatches.decided(id, again);
        self.unsettle();
        Ok(())
    }

    /// Takes a build's read: the gaps and the findings its settle's check left, then the build, which waits for the run a move of the findings owes.
    fn build_taken(
        &mut self,
        next: &mut Next,
        of: &mut BuildOf,
        build: Build,
        (found, gaps): (Option<Seen>, Option<Gaps>),
    ) {
        if let BuildOf::SettleChecks { at, .. } = of {
            self.gaps_read(next, at, gaps);
            if self.found_read(self.current(at).then_some(found).flatten(), true) {
                self.unsettle();
                return;
            }
        }
        self.take_build(next, of, build);
    }

    /// Takes the gaps a settle's check left at `at`, none where it gave no verdict: while that check is current, says them where they differ from the ones last said.
    fn gaps_read(&mut self, next: &mut Next, at: &ViewCommit, gaps: Option<Gaps>) {
        let Some(gaps) = gaps.filter(|_| self.current(at)) else {
            return;
        };
        let state = &mut self.state;
        if gaps == state.work.gaps_named {
            return;
        }
        state.work.edit(&mut state.clock).gaps_named = gaps.clone();
        next.say(Said::Gaps {
            at: at.clone(),
            gaps,
        });
    }

    /// Whether a settle's check of `at` is still current: no change runs and `at` is the tip, so its findings are the ones the next carry plans over.
    fn current(&self, at: &ViewCommit) -> bool {
        self.in_slot().is_none() && self.state.tip.as_ref() == Some(at)
    }

    /// Drops the owed settle-checks build at `at`.
    fn drop_checks_build(&mut self, at: &ViewCommit) {
        let state = &mut self.state;
        state
            .lands
            .edit(&mut state.clock)
            .owed
            .retain(|own| !matches!(own, BuildOf::SettleChecks { at: of, .. } if of == at));
    }

    /// Whether the settle checks `at`, so what its checks gave settles the tip.
    pub(crate) fn settles_by(&self, at: &ViewCommit) -> bool {
        matches!(&self.state.work.settle, Settling::Checking { tip, .. } if tip == at)
    }

    /// Leaves the tip unsettled and drops the evidence builds a settle owes, so the next look plans what is owed and settles the tip after it.
    pub(crate) fn unsettle(&mut self) {
        let evidence = |own: &BuildOf| matches!(own, BuildOf::SettleChecks { .. });
        let state = &mut self.state;
        if state.lands.owed.iter().any(evidence) {
            (state.lands.edit(&mut state.clock).owed).retain(|own| !evidence(own));
        }
        if state.work.settle != Settling::Unsettled {
            state.work.edit(&mut state.clock).settle = Settling::Unsettled;
        }
        self.live.settling_asked = None;
    }

    /// Takes the index a read made of `tip`, if any, and marks the tip indexed. A read that made none says why once, and still marks the tip indexed, so the results that wait are judged by the references their own crate's text shows. An indexer that failed leaves an empty index of its code tree, so the same code is not indexed again.
    fn index_taken(
        &mut self,
        next: &mut Next,
        tip: ViewCommit,
        made: Result<Option<Box<IndexMade>>, NoIndexMade>,
    ) {
        match made {
            Ok(Some(made)) => self.index_made(Some(*made)),
            Ok(None) => {}
            Err(NoIndexMade { code, error }) => {
                self.index_made(code.map(|code| IndexMade::empty(code, tip.clone())));
                next.say(Said::Failed {
                    read: ReadKind::INDEX,
                    error: fair_base::SaidFailure::of(&error),
                });
            }
        }
        let state = &mut self.state;
        if state.work.indexed.as_ref() != Some(&tip) {
            state.work.edit(&mut state.clock).indexed = Some(tip);
        }
    }

    /// Takes what a check left of the findings the pages show, none where it gave no verdict, which leaves the snapshot as it is. A move of them owes, where `owes`, a run of the stale units of the layers that show findings. Whether it queued a run.
    pub(crate) fn found_read(&mut self, found: Option<Seen>, owes: bool) -> bool {
        let Some(Seen { found, layers }) = found else {
            return false;
        };
        let state = &mut self.state;
        if found == *state.found {
            return false;
        }
        state.found.set(found, &mut state.clock);
        if !owes || layers.is_empty() {
            return false;
        }
        let note = crate::RunNote::FindingsMoved;
        state.edit_owed().queue(Rerun::stale_of(layers, note));
        true
    }

    /// The read of `task`'s report refused it for `why`, which its seat is told.
    fn report_refused(&mut self, next: &mut Next, task: TaskId, why: ReportRefused) {
        let seat = self.state.seats.of_task(task);
        let of = self.state.tasks.first_finding(task);
        self.report_taken(task, None);
        if let Some(of) = of {
            self.report_sends_back(task, of, &why);
        }
        let outcome = crate::ReportOutcome::Refused(why);
        tell(next, seat, Tell::Reported(ReportedFinding { of, outcome }));
    }

    /// The settle's checks did not pass at `at`: the run that writes again what they name, or with nothing new to wake, the tip settles failed. A move of the findings the pages show owes its run in the same way, so the tip does not settle. While that check is current, the rows its design check finds that no row holds wait for a rows commit, and the tip settles again on it.
    fn checks_failed(
        &mut self,
        next: &mut Next,
        (at, failed, fix, owing): (ViewCommit, Vec<CheckResult>, Option<Fix>, crate::own::Owing),
        (unopened, review): (Vec<Row>, Option<ReviewAsk>),
        (found, gaps): (Option<Seen>, Option<Gaps>),
    ) {
        self.gaps_read(next, &at, gaps);
        if self.current(&at) && !unopened.is_empty() {
            self.state.wait(|waiting| waiting.add(unopened));
        }
        let moved = self.found_read(self.current(&at).then_some(found).flatten(), true);
        let owes = moved || fix.is_some();
        if let Some(fix) = fix {
            self.state.edit_owed().fix(fix);
        }
        if owes {
            self.unsettle();
        } else {
            self.drop_checks_build(&at);
            self.stand(&at, owing, (failed, review), next);
        }
    }

    /// Takes a pass's read: the carry the tip owes first, which leaves the pass owed to read again once it lands, else what the pass decided and left.
    fn take_pass(&mut self, next: &mut Next, read: PassRead) {
        if let Some(carry) = read.carry() {
            self.take_carry(next, carry.clone());
            return;
        }
        let said = read.said().to_vec();
        let notices = read.notices().to_vec();
        if let Some(open) = self.pass_read(read) {
            next.say(Said::PassEnded(open));
        }
        if !said.is_empty() {
            next.say(Said::PassSaid(said));
        }
        for notice in notices {
            next.say(Said::Notice(notice));
        }
    }

    /// Owes what a tip owes before any other work: an import, the stamps of compared nodes, or the carry of the outputs that owe work, which the look names as stale.
    fn take_carry(&mut self, next: &mut Next, carry: OwedCarry) {
        let state = &mut self.state;
        match carry {
            OwedCarry::Import => state.edit_owed().look(Ask::Import),
            OwedCarry::Compared(nodes) => state.wait(|waiting| {
                for (node, fold) in nodes {
                    waiting.agree(node, fold);
                }
            }),
            OwedCarry::Start { outputs, .. } => {
                let work = state.work.edit(&mut state.clock);
                // What a person's undo left owing is theirs to run again, so the look names it at the checks and starts no carry.
                if !std::mem::take(&mut work.undone) {
                    state.edit_owed().look(Ask::Carry);
                    next.say(Said::Stale(outputs.clone()));
                }
                state.work.edit(&mut state.clock).owed_carried = outputs;
            }
        }
    }

    /// Takes what a quiet tip owes, read at the tip with the slot free: an import, the carry at the job's start, one follow of a departing output, the settle's checks, or nothing where its settle stands.
    fn take_quiet(&mut self, next: &mut Next, tip: ViewCommit, quiet: Quiet) {
        let state = &mut self.state;
        match quiet {
            Quiet::Carry(carry) => self.take_carry(next, carry),
            Quiet::Departs(departed) => {
                let Departed { path, what, follow } = departed;
                let work = state.work.edit(&mut state.clock);
                work.followed.insert(path.clone());
                match follow {
                    Following::BackAgain(edit) => {
                        state.edit_owed().look(Ask::Back {
                            edits: vec![edit],
                            rows: false,
                        });
                    }
                    Following::CodeAgain => {
                        let note = crate::RunNote::DesignMoved(what);
                        let run = Rerun::of_paths(vec![path], note);
                        state.edit_owed().look(Ask::Run(run));
                    }
                    Following::PersonDecides => {
                        work.departs.insert(path.clone(), what);
                        next.say(Said::Departs(path));
                    }
                    Following::RaiseRow => {
                        let row = departs_row(path, &what);
                        state.wait(|waiting| waiting.add([row]));
                    }
                }
            }
            Quiet::Stamps => state.wait(Waiting::stamp),
            Quiet::Stands => self.live.looked = Some(tip),
            Quiet::Tends(run) => state.edit_owed().call_designs(vec![run]),
            Quiet::Designs(found) => match found {
                Designs::Round(batches) => {
                    state.edit_owed().design_round(DesignRound { batches, tip });
                }
                Designs::Done(left) => state.edit_owed().design_done(left),
                Designs::Owing(of) => {
                    state.edit_owed().design_dropped(BTreeMap::new());
                    let left = NoticeKind::DesignLeft(of.into_iter().collect());
                    next.say(Said::Notice(crate::Notice(left)));
                }
            },
            Quiet::Checks(on, runs, docs, asked, owes) => {
                let tends = owes.as_ref().is_some_and(|owes| owes.tends);
                // A tip whose design does not read says nothing of what is owed, so what the look holds of it stands.
                if let Some(TipOwes {
                    stale: outputs,
                    unchanged,
                    answered,
                    outdated,
                    tends: _,
                }) = owes
                {
                    if !outputs.is_empty() && outputs != state.work.stale_named {
                        next.say(Said::Stale(outputs.clone()));
                    }
                    if !answered.is_empty() {
                        let closes = (answered.iter())
                            .map(|row| (row.id(), fair_base::SentWords::default()))
                            .collect();
                        state.wait(|waiting| waiting.close(closes));
                    }
                    let work = state.work.edit(&mut state.clock);
                    work.unchanged = unchanged;
                    work.outdated = outdated;
                    work.undone = false;
                    if outputs.is_empty() {
                        work.owed_carried.clear();
                    }
                    work.stale_named = outputs;
                }
                let work = state.work.edit(&mut state.clock);
                work.settle = Settling::Checking {
                    tip: tip.clone(),
                    on,
                    runs,
                    docs,
                    heard: Vec::new(),
                };
                self.live.looked = (!tends).then(|| tip.clone());
                self.live.settling_asked = Some(tip);
                next.act(Action::Check(asked));
            }
        }
    }

    /// Takes a span the look read, over the edit and the free slot as they stand: commits to read begin the reader, or are taken at once as overrides say; none moves the tip to the head.
    fn take_span(&mut self, next: &mut Next, span: UnreadSpan) {
        if span.unread().commits.is_empty() {
            let state = &mut self.state;
            if state.work.under.is_some() {
                state.work.edit(&mut state.clock).under = None;
            } else {
                state.tip.set(Some(span.to().clone()), &mut state.clock);
            }
            return;
        }
        next.act(Action::Answers(span.unread().clone()));
        self.read_span(span);
    }

    /// Opens the reader's session with `start`, once the room has one.
    fn open_reader(&mut self, next: &mut Next, start: ReaderStart) {
        let Some(room) = self.room() else {
            return;
        };
        let made = self.make_room(room);
        if !Self::take_room(made, next) {
            return;
        }
        let state = &mut self.state;
        if let Slot::Reading(reading) = state.slot.edit(&mut state.clock) {
            reading.opened = true;
            reading.sent_back = None;
        }
        next.act(Action::Seat(SeatMove::Open(Start::Reader(start))));
    }

    /// Takes a judged result, which takes the result that waited: its accept, and the verdict its worker is told.
    fn take_judged(&mut self, next: &mut Next, judged: crate::Judged) {
        let task = judged.task();
        let verdict = judged.verdict().clone();
        let accepted = self.accept(judged, next);
        for notice in accepted.notices {
            next.say(Said::Notice(notice));
        }
        match &verdict {
            crate::Verdict::Holds { .. } => next.say(Said::Accepted(task)),
            crate::Verdict::SentBack { .. } | crate::Verdict::Stuck { .. } => {}
        }
        if let Some(of) = accepted.of {
            tell(next, accepted.seat, Tell::Judged { of, verdict });
        }
    }

    fn take_blocked(&mut self, next: &mut Next, blocked: crate::task::BlockedUpstream) {
        let refused = blocked.refused.clone();
        let (seat, of, cycle_stuck) = self.block_on_upstream(blocked, next);
        if let Some(words) = cycle_stuck {
            if let Some(of) = of {
                tell(
                    next,
                    seat,
                    Tell::Judged {
                        of,
                        verdict: crate::Verdict::Stuck {
                            refused: vec![words],
                        },
                    },
                );
            }
            return;
        }
        if let Some(of) = of {
            tell(
                next,
                seat,
                Tell::Judged {
                    of,
                    verdict: crate::Verdict::SentBack { refused },
                },
            );
        }
        tell(next, seat, Tell::Ended(crate::TaskEnded::SetAside));
    }

    /// Takes a read report, which takes the first report that waited, whose outcome its worker is told: a row of an edit that cannot be met, on a change that carries a person's edit, waits on a person's decision.
    pub(crate) fn take_report(&mut self, next: &mut Next, task: TaskId, read: Option<ReportRead>) {
        let seat = self.state.seats.of_task(task);
        let of = self.state.tasks.first_finding(task);
        let reported = match self.report_taken(task, read) {
            Some(crate::ReportTaken::Opened { row, woke }) => {
                let id = row.id();
                let reported = if woke.is_empty() && self.uncarried(task, &row, next) {
                    crate::ReportOutcome::Waits
                } else {
                    crate::ReportOutcome::Opened(id)
                };
                next.say(Said::Opened(vec![row]));
                reported
            }
            Some(crate::ReportTaken::Closes) => crate::ReportOutcome::Closes,
            Some(crate::ReportTaken::Woke) => crate::ReportOutcome::Woke,
            None => crate::ReportOutcome::Gone,
        };
        tell(
            next,
            seat,
            Tell::Reported(ReportedFinding {
                of,
                outcome: reported,
            }),
        );
    }
}

/// Says each mismatch of `waits` now waits on a person.
fn mismatches_wait(waits: Vec<WithPerson>, next: &mut Next) {
    for WithPerson { id, line, asked } in waits {
        next.say(Said::Mismatched {
            id,
            what: line,
            asked,
        });
    }
}

/// The row of an output that departs from the design after a follow, which the job settles with open.
fn departs_row(path: RepoPath, what: &crate::LayerWords) -> Row {
    let text = fair_base::said!(
        fair_base::CitedText::new()
            .cite(fair_base::Cited::from(path.clone()))
            .text(" departs from the design after a follow: ")
            .then(what)
            .text(". Say the same in the design, or write the output from it.")
    );
    let found = fair_base::FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED);
    let at = fair_layer::RowAt::Path(path);
    fair_propagate::row_of_noted(&fair_layer::Noted::new(&kinds::DEPARTS, at, found, text))
}

/// Tells the session of `seat`, when the task has one.
fn tell(next: &mut Next, seat: Option<SeatId>, tell: Tell) {
    if let Some(seat) = seat {
        next.act(Action::Seat(SeatMove::Tell {
            to: TaskHolder::Seat(seat),
            tell,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{NoIndexMade, ReadAsk, SlotRead};
    use crate::error::Carried;
    use crate::job::BuildOf;
    use crate::owed::Due;
    use crate::state::StateKey;
    use crate::stories::ReadFixture;
    use crate::{Ask, CarryError, ChangeId, Next, Said, TaskId};
    use fair_base::ReadKind;
    use fair_layer::engine::Made;

    fn run_ask(fixture: &ReadFixture, ask: ReadAsk) -> Vec<StateKey> {
        SlotRead::of(ask)
            .run(
                &fixture.carrying,
                &fixture.engine,
                &fixture.repo,
                &fixture.checks,
            )
            .read_keys()
            .to_vec()
    }

    fn assert_reads(fixture: &ReadFixture, label: &str, ask: ReadAsk, expected: &[StateKey]) {
        let keys = run_ask(fixture, ask);
        for key in expected {
            assert!(keys.contains(key), "{label} missing {key:?}: {keys:?}");
        }
    }

    fn check_idle_asks(fixture: &mut ReadFixture) {
        let head = fixture.head.clone();
        assert_reads(
            fixture,
            "Look",
            ReadAsk::Look {
                tip: head.clone(),
                head: head.clone(),
                onto: head.clone(),
            },
            &[
                StateKey::Tip,
                StateKey::Edit,
                StateKey::Slot,
                StateKey::Lands,
            ],
        );
        assert_reads(fixture, "Reader", ReadAsk::Reader, &[StateKey::Slot]);
        assert_reads(
            fixture,
            "Reading",
            ReadAsk::Reading,
            &[StateKey::Slot, StateKey::Edit],
        );
        assert_reads(
            fixture,
            "Follow",
            ReadAsk::Follow,
            &[StateKey::Tip, StateKey::Edit, StateKey::Slot],
        );

        fixture.carrying.state.edit_owed().look(Ask::Carry);
        let Some(Due::Plan(due_ask)) = fixture.carrying.state.owed().next() else {
            panic!("expected due plan ask");
        };
        assert_reads(
            fixture,
            "Plan",
            ReadAsk::Plan {
                ask: due_ask,
                parent: head.clone(),
            },
            &[
                StateKey::Tip,
                StateKey::Edit,
                StateKey::Slot,
                StateKey::Owed,
                StateKey::Job,
            ],
        );

        let task: TaskId = "t0".parse().expect("valid task id");
        assert_reads(fixture, "Step", ReadAsk::Step(task), &[StateKey::Slot]);
        assert_reads(fixture, "Judge", ReadAsk::Judge(task), &[StateKey::Slot]);
        let report_keys = run_ask(fixture, ReadAsk::Report(task));
        assert!(report_keys.contains(&StateKey::Slot), "{report_keys:?}");
        assert!(!report_keys.contains(&StateKey::Accepts), "{report_keys:?}");

        assert_reads(
            fixture,
            "Pass",
            ReadAsk::Pass(head.clone()),
            &[StateKey::Tip, StateKey::Owed],
        );
        assert_reads(
            fixture,
            "Index",
            ReadAsk::Index(head.clone()),
            &[StateKey::Index],
        );
        assert_reads(
            fixture,
            "Settle",
            ReadAsk::Settle(head),
            &[
                StateKey::Tip,
                StateKey::Slot,
                StateKey::Work,
                StateKey::Owed,
                StateKey::Lands,
            ],
        );
    }

    fn check_build_asks(fixture: &ReadFixture) {
        let head = fixture.head.clone();
        let cases: &[(&str, BuildOf, &[StateKey])] = &[
            (
                "Build(Rows)",
                BuildOf::Rows,
                &[StateKey::Tip, StateKey::Lands, StateKey::Waiting],
            ),
            (
                "Build(SettleChecks)",
                BuildOf::settle(head.clone(), Vec::new()),
                &[StateKey::Tip, StateKey::Lands],
            ),
            (
                "Build(Revert)",
                BuildOf::Revert,
                &[
                    StateKey::Tip,
                    StateKey::Lands,
                    StateKey::Edit,
                    StateKey::Slot,
                ],
            ),
            (
                "Build(Undo)",
                BuildOf::Undo(ChangeId::made(None)),
                &[StateKey::Tip, StateKey::Lands],
            ),
        ];
        for (label, of, expected) in cases {
            assert_reads(
                fixture,
                label,
                ReadAsk::Build {
                    of: of.clone(),
                    head: head.clone(),
                },
                expected,
            );
        }
    }

    /// A tip whose code tree does not read gets no index and is not asked for again, so no result waits on it for good.
    #[test]
    fn code_that_does_not_read_leaves_no_index_to_wait_for() {
        let (mut running, _) = crate::stories::running_read_fixture();
        let head = running.head.clone();
        let mut next = Next::default();
        let none = NoIndexMade {
            code: None,
            error: CarryError(Carried::Kept(Vec::new())),
        };
        (running.carrying).index_taken(&mut next, head.clone(), Err(none));
        assert!(matches!(next.said(), [Said::Failed { read, .. }] if *read == ReadKind::INDEX));
        assert!(running.carrying.state.index.is_none());
        assert_eq!(running.carrying.state.work.indexed, Some(head));
    }

    fn check_running_asks() {
        let (running, task) = crate::stories::running_read_fixture();
        let head = running.head.clone();
        assert_reads(
            &running,
            "running Step",
            ReadAsk::Step(task),
            &[
                StateKey::Slot,
                StateKey::Accepts,
                StateKey::Task(task),
                StateKey::Edit,
            ],
        );
        assert_reads(
            &running,
            "running Judge",
            ReadAsk::Judge(task),
            &[StateKey::Slot, StateKey::Accepts, StateKey::Task(task)],
        );
        let report_r = run_ask(&running, ReadAsk::Report(task));
        for key in [StateKey::Slot, StateKey::Task(task), StateKey::Edit] {
            assert!(
                report_r.contains(&key),
                "running Report missing {key:?}: {report_r:?}"
            );
        }
        assert!(!report_r.contains(&StateKey::Accepts), "{report_r:?}");
        assert_reads(
            &running,
            "Build(Change)",
            ReadAsk::Build {
                of: BuildOf::Change,
                head: head.clone(),
            },
            &[
                StateKey::Tip,
                StateKey::Lands,
                StateKey::Slot,
                StateKey::Accepts,
                StateKey::Task(task),
            ],
        );
        assert_reads(
            &running,
            "Build(Drop)",
            ReadAsk::Build {
                of: BuildOf::Drop,
                head: head.clone(),
            },
            &[
                StateKey::Tip,
                StateKey::Lands,
                StateKey::Slot,
                StateKey::Accepts,
            ],
        );
        assert_reads(
            &running,
            "Under",
            ReadAsk::Under {
                from: head.clone(),
                head,
            },
            &[StateKey::Tip, StateKey::Slot, StateKey::Work],
        );
    }

    /// Runs every `ReadAsk` variant (including every `BuildOf` variant) through `SlotRead::run` and asserts the recorded read keys include the state parts that ask actually reads.
    #[test]
    fn each_read_ask_records_the_parts_it_reads() {
        let mut fixture = crate::stories::read_fixture();
        check_idle_asks(&mut fixture);
        check_build_asks(&fixture);
        check_running_asks();
    }

    /// An owed own build and a change's build at the same head have distinct `ReadKey`s so neither collides in the host or spent memo.
    #[test]
    fn read_key_distinguishes_owed_own_build_from_change_build_at_one_head() {
        let fixture = crate::stories::read_fixture();
        let head = fixture.head;
        let change_key = SlotRead::of(ReadAsk::Build {
            of: BuildOf::Change,
            head: head.clone(),
        })
        .key();
        let rows_key = SlotRead::of(ReadAsk::Build {
            of: BuildOf::Rows,
            head: head.clone(),
        })
        .key();
        let revert_key = SlotRead::of(ReadAsk::Build {
            of: BuildOf::Revert,
            head,
        })
        .key();
        assert_ne!(change_key, rows_key);
        assert_ne!(change_key, revert_key);
        assert_ne!(rows_key, revert_key);
    }
}
