//! The job's own commits. Every commit the job lands, a change's land among
//! them, is a [`Built`] the engine's one writer of trees made onto the
//! commit it read, begun in the state's one land machine, landed through the
//! one call that moves the branch ([`LandAsk::land`]), and ended, or read
//! back after a restart, by its own kind's record step in
//! [`Carrying::landed`]. One land runs at a time; the own commits a call or
//! a settle owes wait behind it in the state, so a restart loses none.

use std::path::Path;

use fair_base::{BranchName, NodeKey, ObjectId, RepoPath};
use fair_project::{
    JournalEntry, JournalStep, LandKey, LandRun, Landing, MovedLand, OnLine, ProjectError,
    ReadCommit, ViewCommit, Writer,
};
use serde::{Deserialize, Serialize};

use crate::change::Leaves;
use crate::{ChangeId, Rerun, Row, RowId};

/// What kind of commit the job lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobCommit(pub(crate) JobCommitKind);

/// Each kind of commit the job lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum JobCommitKind {
    /// The running change's land.
    Change,
    /// A dropped change's land, of rows only.
    Drop,
    /// The open rows that wait, with the hand edits a follow kept that no layer carries back.
    Rows,
    /// The settle's checks of a commit.
    SettleChecks,
    /// The ids rows a design edit left off.
    Ids,
    /// A person's edit reversed on a decision about it.
    Revert,
    /// The revert of a landed change.
    Undo,
}

/// A commit of the job's own the state owes built: the change's land or a dropped change's, which the slot owes, the rows that wait, or one a call or a settle owes, which waits behind the land in flight. Each states its kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BuildOf {
    /// The running change's land.
    Change,
    /// The dropped change's land, which discards every file its tasks wrote and holds only rows and the carry record.
    Drop,
    /// The rows that wait.
    Rows,
    /// The settle's checks of the commit, with the result each gave as the settle heard it.
    SettleChecks {
        /// The commit.
        at: ViewCommit,
        /// Each check's result, the design check's first.
        heard: Vec<fair_run::CheckResult>,
    },
    /// The reverse of the edit under way.
    Revert,
    /// The revert of a landed change.
    Undo(ChangeId),
}

impl BuildOf {
    pub(crate) fn settle(at: ViewCommit, heard: Vec<fair_run::CheckResult>) -> Self {
        Self::SettleChecks { at, heard }
    }

    /// Its kind.
    pub(crate) fn kind(&self) -> JobCommit {
        JobCommit(match self {
            BuildOf::Change => JobCommitKind::Change,
            BuildOf::Drop => JobCommitKind::Drop,
            BuildOf::Rows => JobCommitKind::Rows,
            BuildOf::SettleChecks { .. } => JobCommitKind::SettleChecks,
            BuildOf::Revert => JobCommitKind::Revert,
            BuildOf::Undo(_) => JobCommitKind::Undo,
        })
    }
}

/// The waiting rows and kept edits a rows commit wrote, which its land stops from waiting.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RowsCarried {
    pub(crate) rows: Vec<Row>,
    pub(crate) closes: Vec<RowId>,
    pub(crate) kept: Vec<RepoPath>,
    /// The nodes a person agreed their code carries as it stands, whose rows it stamped.
    #[serde(default)]
    pub(crate) agreed: Vec<NodeKey>,
    /// The nodes that say what they said, whose rows and units it moved to them as they stand.
    #[serde(default)]
    pub(crate) same: crate::same::SaysSame,
    /// It stamped the rows a settle found to stamp.
    #[serde(default)]
    pub(crate) stamped: bool,
}

/// What a land leaves once it moved, by its kind, which the state saves with the land.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Leaving {
    /// The running change's land.
    Change {
        change: ChangeId,
        leaves: Box<Leaves>,
    },
    /// A dropped change's land, of rows only.
    Drop {
        change: ChangeId,
        leaves: Box<Leaves>,
    },
    /// The open rows.
    Rows(RowsCarried),
    /// Settle's checks of a commit finished, with what the settle still owes in what it leaves.
    SettleChecks {
        at: ViewCommit,
        #[serde(default)]
        owing: Box<crate::own::Owing>,
    },
    /// The ids rows.
    Ids,
    /// The edit under way reversed, with the run it queues.
    Revert { run: Option<Rerun> },
    /// A landed change reverted.
    Undo(ChangeId),
}

impl Leaving {
    /// Whether the settle whose evidence it is owes rows, none where it is no settle's evidence.
    #[cfg(test)]
    pub(crate) fn owes_rows(&self) -> Option<bool> {
        match self {
            Leaving::SettleChecks { owing, .. } => Some(!owing.rows.is_empty()),
            _ => None,
        }
    }

    /// The kind of commit it lands.
    pub(crate) fn kind(&self) -> JobCommit {
        JobCommit(match self {
            Leaving::Change { .. } => JobCommitKind::Change,
            Leaving::Drop { .. } => JobCommitKind::Drop,
            Leaving::Rows(_) => JobCommitKind::Rows,
            Leaving::SettleChecks { .. } => JobCommitKind::SettleChecks,
            Leaving::Ids => JobCommitKind::Ids,
            Leaving::Revert { .. } => JobCommitKind::Revert,
            Leaving::Undo(_) => JobCommitKind::Undo,
        })
    }

    /// Whether it lands the change in the slot, as its land or a dropped change's.
    pub(crate) fn lands_change(&self) -> bool {
        matches!(self, Leaving::Change { .. } | Leaving::Drop { .. })
    }

    /// The change it lands, drops or undoes, for those kinds.
    pub(crate) fn change(&self) -> Option<ChangeId> {
        match self {
            Leaving::Change { change, .. }
            | Leaving::Drop { change, .. }
            | Leaving::Undo(change) => Some(*change),
            Leaving::Rows(_)
            | Leaving::SettleChecks { .. }
            | Leaving::Ids
            | Leaving::Revert { .. } => None,
        }
    }

    /// Where the journal keeps its land: a change's land under its id, an undo as that change's revert, every other commit as the job's own.
    fn entry(&self) -> JournalEntry {
        match self {
            Leaving::Change { change, .. } => JournalEntry::Land(LandKey::of(change)),
            Leaving::Undo(change) => JournalEntry::Revert(LandKey::of(change)),
            Leaving::Drop { .. }
            | Leaving::Rows(_)
            | Leaving::SettleChecks { .. }
            | Leaving::Ids
            | Leaving::Revert { .. } => JournalEntry::Own,
        }
    }
}

/// A commit the job lands, built off the owner by the engine's one writer onto the commit it read, with what its land leaves: the one value the land machine begins. A build that changes no file closes at its begin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Built {
    pub(crate) commit: ReadCommit,
    pub(crate) onto: ViewCommit,
    pub(crate) unchanged: bool,
    pub(crate) leaving: Leaving,
    pub(crate) opened: Vec<Row>,
    pub(crate) closed: Vec<Row>,
    /// The owed commit it lands, which its end takes off what is owed.
    pub(crate) owed: Option<BuildOf>,
}

/// The commits it made.
impl fair_base::Parts<ObjectId> for Built {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        each(self.commit.id().object());
        each(self.onto.id().object());
        self.leaving.parts(each);
    }
}

impl Leaving {
    /// The objects it names.
    pub(crate) fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        if let Leaving::Change { leaves, .. } | Leaving::Drop { leaves, .. } = self {
            if let Some(cascade) = &leaves.cascade {
                each(cascade.base.id().object());
                for intent in &cascade.intent {
                    fair_base::Parts::parts(intent, each);
                }
            }
            if let Some(held) = &leaves.ties_held {
                held.parts(each);
            }
        }
    }
}

/// What a build gave: a commit to land, or why it gives none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Build {
    /// The commit.
    Built(Box<Built>),
    /// Why no commit.
    Unbuilt(Unbuilt),
}

/// Why a build of the job's own commit gives no commit, which the host tells a person in the protocol's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Unbuilt(pub(crate) UnbuiltKind);

/// Each reason a build of the job's own commit gives no commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UnbuiltKind {
    /// Commits that moved the branch under a change changed what it writes: the files both changed, and the links of the ties table both changed.
    Moved {
        /// The files.
        paths: Vec<RepoPath>,
        /// The rows of those links, as the change wrote them, which the engine keeps and no fact carries.
        #[serde(skip)]
        rows: Vec<fair_ties::Tie>,
    },
    /// The rows file holds these lines, quoted, in no known form, so no writer rewrites it.
    Unreadable(Vec<crate::UnreadRow>),
    /// A file a kept edit names moved since the follow read it, so the follow reads it again.
    EditMoved(Vec<RepoPath>),
    /// The person's checkout holds an edit of the ties table, which evidence waits on.
    TableEdited,
    /// A commit to reverse is no longer on its line.
    Gone(OnLine),
    /// Reversing a commit or merging an undo conflicts with what is there.
    Conflicts {
        /// The commit that conflicted, when one commit failed to reverse or undo.
        commit: Option<fair_base::CommitId>,
        /// The paths that conflicted.
        paths: Vec<RepoPath>,
    },
    /// No edit is under way to reverse.
    NoEdit,
    /// The change did not land.
    NotLanded(ChangeId),
    /// The change was undone already.
    Undone(ChangeId),
}

/// A land begun, as the state saves it: its commit, built on `onto`, what it leaves, the rows it opens and closes, and the owed commit it lands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Begun {
    pub(crate) commit: ReadCommit,
    pub(crate) onto: ViewCommit,
    pub(crate) leaving: Leaving,
    pub(crate) opened: Vec<Row>,
    pub(crate) closed: Vec<Row>,
    pub(crate) owed: Option<BuildOf>,
}

impl Begun {
    /// The land of `built`.
    pub(crate) fn of(built: Built) -> Begun {
        Begun {
            commit: built.commit,
            onto: built.onto,
            leaving: built.leaving,
            opened: built.opened,
            closed: built.closed,
            owed: built.owed,
        }
    }

    /// The objects it names.
    pub(crate) fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        each(self.commit.id().object());
        each(self.onto.id().object());
        self.leaving.parts(each);
    }
}

/// The job branch's one land, as the state saves it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Flight {
    /// No land runs.
    #[default]
    Free,
    /// No land runs, and git refused an own land of `kind` at `at` over a person's edits of `paths` (holding `facts` on disk when git refused), so no own commit is built there again until HEAD moves or those paths change.
    RefusedAt {
        at: ViewCommit,
        #[serde(default)]
        kind: Option<JobCommit>,
        paths: Vec<RepoPath>,
        #[serde(default)]
        facts: Option<Vec<Option<fair_os::Facts>>>,
    },
    /// A land runs.
    UnderWay(Box<Begun>),
    /// A land did not move, and git could not bring the checkout back over a person's edits: it stays begun until the journal reads it back.
    Unrestored(Box<Begun>),
}

impl Flight {
    /// The land begun, while one is.
    pub(crate) fn begun(&self) -> Option<&Begun> {
        match self {
            Flight::UnderWay(begun) | Flight::Unrestored(begun) => Some(begun),
            Flight::Free | Flight::RefusedAt { .. } => None,
        }
    }
}

/// The land machine: the one land in flight, and the own commits owed behind it, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lands {
    pub(crate) flight: Flight,
    pub(crate) owed: Vec<BuildOf>,
}

/// One run of the journal a move asks for: the begin and move of a land, its read back, or the end of a land that moved. Only a move makes one, and only [`LandAsk::land`] reaches the journal.
#[must_use]
#[derive(Clone, Debug)]
pub struct LandAsk {
    run: Journal,
}

/// What a [`LandAsk`] runs.
#[derive(Clone, Debug)]
enum Journal {
    Begin(Box<Begun>),
    Find(Box<Begun>),
    End(MovedLand),
}

/// How the journal's run ended, for the land it ran: its commit and base. Only [`LandAsk::land`] makes one, and only [`crate::Carrying::landed`] takes it.
#[must_use]
#[derive(Debug)]
pub struct LandRan(pub(crate) Ran);

/// What a run of the journal gave.
#[derive(Debug)]
pub(crate) enum Ran {
    /// The begin and move of the land of this commit and base, or its read back: how it ended, the disk facts of any refused paths taken right when git refused, or that git failed and the land stays begun.
    Land {
        of: (ReadCommit, ViewCommit),
        ran: Result<LandRun, ProjectError>,
        refused_facts: Vec<Option<fair_os::Facts>>,
    },
    /// The end of a land that moved, or how it failed.
    Ended(Result<(), ProjectError>),
}

/// The commit a moved land landed as.
impl fair_base::Parts<ObjectId> for LandRan {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        match &self.0 {
            Ran::Land { ran: Ok(run), .. } => run.parts(each),
            Ran::Land { ran: Err(_), .. } | Ran::Ended(_) => {}
        }
    }
}

/// The commits a land names.
impl fair_base::Parts<ObjectId> for LandAsk {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        match &self.run {
            Journal::Begin(begun) | Journal::Find(begun) => begun.parts(each),
            Journal::End(moved) => moved.parts(each),
        }
    }
}

impl LandAsk {
    /// The begin and move of `begun`.
    pub(crate) fn begin(begun: Begun) -> LandAsk {
        LandAsk {
            run: Journal::Begin(Box::new(begun)),
        }
    }

    /// The journal's read of `begun`, after a restart or once a person's edits are out of the way.
    pub(crate) fn find(begun: Begun) -> LandAsk {
        LandAsk {
            run: Journal::Find(Box::new(begun)),
        }
    }

    /// The end of `moved`, once its record step is saved.
    pub(crate) fn end(moved: MovedLand) -> LandAsk {
        LandAsk {
            run: Journal::End(moved),
        }
    }

    /// Whether the settle whose evidence it lands owes rows, none where it lands no settle's evidence.
    #[cfg(test)]
    pub(crate) fn settle_owes_rows(&self) -> Option<bool> {
        match &self.run {
            Journal::Begin(begun) | Journal::Find(begun) => begun.leaving.owes_rows(),
            Journal::End(_) => None,
        }
    }

    /// The kind of commit it lands.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn kind(&self) -> Option<JobCommit> {
        match &self.run {
            Journal::Begin(begun) | Journal::Find(begun) => Some(begun.leaving.kind()),
            Journal::End(_) => None,
        }
    }

    /// Runs it on the job branch `branch` through `writer`: begins and moves a land, reading it back when git fails; reads a land back; or ends a land that moved. The one call that reaches the land journal.
    pub fn land(self, writer: &Writer<'_>, branch: &BranchName) -> LandRan {
        LandRan(match self.run {
            Journal::Begin(begun) => {
                let of = (begun.commit.clone(), begun.onto.clone());
                let step = JournalStep::Begin {
                    entry: begun.leaving.entry(),
                    commit: begun.commit,
                    onto: begun.onto,
                };
                let ran = writer.run_land(step, branch);
                let refused_facts = refused_facts_of(writer.root(), &ran);
                Ran::Land {
                    of,
                    ran,
                    refused_facts,
                }
            }
            Journal::Find(begun) => {
                let of = (begun.commit.clone(), begun.onto.clone());
                let step = JournalStep::Find {
                    entry: begun.leaving.entry(),
                    commit: begun.commit,
                    onto: begun.onto,
                };
                let ran = writer.run_land(step, branch);
                let refused_facts = refused_facts_of(writer.root(), &ran);
                Ran::Land {
                    of,
                    ran,
                    refused_facts,
                }
            }
            Journal::End(moved) => Ran::Ended(writer.end_land(&moved)),
        })
    }
}

/// What the disk holds at each path of `paths` under `root`, in order.
pub(crate) fn path_facts(root: &Path, paths: &[RepoPath]) -> Vec<Option<fair_os::Facts>> {
    paths
        .iter()
        .map(|path| {
            fair_os::Disk::facts(&root.join(path.as_str()))
                .ok()
                .flatten()
        })
        .collect()
}

/// Disk facts of the refused paths when `ran` ended in [`Landing::Refused`], taken right after git refused under the writer's checkout claim.
fn refused_facts_of(
    root: &Path,
    ran: &Result<LandRun, ProjectError>,
) -> Vec<Option<fair_os::Facts>> {
    match ran {
        Ok(LandRun::Land(Landing::Refused(refusal))) => path_facts(root, refusal.paths()),
        _ => Vec::new(),
    }
}

impl Lands {
    /// The change in the slot is gone at a restart, since git lost its input, so a land of it begun goes too.
    pub(crate) fn change_lost(&mut self) {
        if self.lands_change() {
            self.flight = Flight::Free;
        }
    }

    /// Whether the land in flight lands the change in the slot.
    pub(crate) fn lands_change(&self) -> bool {
        (self.flight.begun()).is_some_and(|begun| begun.leaving.lands_change())
    }

    /// Whether no land runs.
    pub(crate) fn free(&self) -> bool {
        matches!(self.flight, Flight::Free | Flight::RefusedAt { .. })
    }

    /// Whether an own commit may be built on `head`: no land runs, and git refused none there.
    pub(crate) fn builds_at(&self, head: &ViewCommit) -> bool {
        match &self.flight {
            Flight::Free => true,
            Flight::RefusedAt { at, .. } => at != head,
            Flight::UnderWay(_) | Flight::Unrestored(_) => false,
        }
    }
}

/// Why the job lands a commit, which a cause trailer holds where the commit carries no reading; a carry of the edit's readings names the commits they read, as the repository spells a cause. Every commit the job lands names one, and only the engine writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandReason(pub(crate) LandReasonKind);

/// Each reason the job lands a commit.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::Variants)]
#[variants(crate_tag, spelled(sep = " ", what = "land's reason", phrased))]
pub(crate) enum LandReasonKind {
    /// A change applies the edit a row asks, by the row's key.
    Finding(RowId),
    /// A change writes outputs again as a run or a settle's fix asked.
    Run,
    /// A change carries the project at the job's start.
    Start,
    /// The revert of a landed change.
    Undo(ChangeId),
    /// A person's edit reversed, by its oldest commit, named whole.
    Reverted(OnLine),
    /// The ids rows a design edit left off.
    Ids,
    /// The open rows, with the hand edits a follow kept.
    Rows,
}

impl std::str::FromStr for LandReason {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<LandReason, fair_base::Unparsed> {
        text.parse().map(LandReason)
    }
}

impl fair_base::Word for LandReason {
    fn word(&self) -> impl std::fmt::Display + '_ {
        fair_base::Word::word(&self.0)
    }
}

/// A person reads a land's reason as a phrase that names what it carries.
impl std::fmt::Display for LandReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            LandReasonKind::Finding(row) => write!(f, "the finding {row}"),
            LandReasonKind::Run => f.write_str("a run"),
            LandReasonKind::Start => f.write_str("the job's start"),
            LandReasonKind::Undo(change) => write!(f, "the undo of {change}"),
            LandReasonKind::Reverted(commit) => write!(f, "the revert of the edit from {commit}"),
            LandReasonKind::Ids => f.write_str("the ids rows a design edit left off"),
            LandReasonKind::Rows => f.write_str("the open rows"),
        }
    }
}
