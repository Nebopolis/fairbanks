//! The refs a job keeps, and every land of the job in the order a host
//! that ends at any step reads back. A land begins with refs that name the
//! read commit it moves the branch to and the read commit it is built on,
//! then moves the branch with its `landed` mark in one ref transaction, and
//! ends once its host followed it. A begin deletes the entry's `landed` mark,
//! so a mark belongs to the land that last began. A restart reads the refs
//! of the land it asks about, by its commit and base: refs that name another
//! land read as unmoved, a land with its `landed` mark moved, and one
//! without did not, so its checkout goes back to the files it was built on.
//! Each step takes the value only the step before makes, so no caller skips
//! or reorders one.

use crate::error::GitResult as _;
use std::collections::BTreeMap;

use fair_base::{BranchName, CommitId, Is, Numbered, ObjectId, facts, oid};
use fair_git::{Land, RefMove, ReflogReason};

use crate::layouts::{Layout, Local};
use crate::{
    BegunLand, JobHash, JournalEntry, JournalStep, LandKey, LandRun, Landing, Marks, MovedLand,
    ProjectCommit, ProjectError, ReadCommit, RefName, RefStep, Repository, ViewCommit, Writer,
};

/// What a reflog says of a move of the journal's refs and a land's branch.
pub(crate) const WHY: ReflogReason = fair_base::fixed!(ReflogReason, "fair: land");

/// Where every job keeps its refs, one directory per job.
pub(crate) const JOBS_REFS: RefName = fair_base::fixed!(RefName, "refs/fair/jobs");

/// A mark a land leaves in the job's refs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Is)]
#[is(facts = MarkFacts, named)]
enum Mark {
    /// The commit its land moves the branch to.
    Land,
    /// The commit its land is built on.
    Onto,
    /// The view its land moves the refs to, there from before the first moves until the last did.
    Next,
    /// The commit it landed as.
    Landed,
    /// The commit its revert moves the branch to.
    Revert,
    /// The commit its revert is built on.
    RevertOnto,
    /// The view its revert moves the refs to, as [`Mark::Next`] is its land's.
    RevertNext,
    /// The commit its revert landed as.
    Undone,
}

/// A ref of a change in the journal: whose it is, the mark its name ends in when it names one, and what it points at.
struct Marked {
    key: LandKey,
    mark: Option<Mark>,
    name: RefName,
    object: CommitId,
}

/// What each mark states.
#[facts(of = Mark)]
trait MarkFacts: Is<Mark> {
    /// The last step of its ref's name.
    const NAME: &'static str;

    /// Its name as that step, checked when the crate builds.
    const STEP: RefStep = fair_base::fixed!(RefStep, Self::NAME);
}

impl MarkFacts for mark::Land {
    const NAME: &'static str = "land";
}

impl MarkFacts for mark::Onto {
    const NAME: &'static str = "onto";
}

impl MarkFacts for mark::Next {
    const NAME: &'static str = "next";
}

impl MarkFacts for mark::Landed {
    const NAME: &'static str = "landed";
}

impl MarkFacts for mark::Revert {
    const NAME: &'static str = "revert";
}

impl MarkFacts for mark::RevertOnto {
    const NAME: &'static str = "revert-onto";
}

impl MarkFacts for mark::RevertNext {
    const NAME: &'static str = "revert-next";
}

impl MarkFacts for mark::Undone {
    const NAME: &'static str = "undone";
}

/// The refs of one journal entry: where it names its commit, its base, the
/// view it is moving to, and what it landed as.
pub(crate) struct Refs {
    commit: RefName,
    onto: RefName,
    /// The view a land under way moves to.
    pub(crate) next: RefName,
    /// What it landed as.
    pub(crate) landed: RefName,
}

impl Refs {
    /// Each of its refs.
    fn all(self) -> [RefName; 4] {
        todo!()
    }
}

/// Where the job `job` keeps its refs.
pub(crate) fn job_refs(job: JobHash) -> RefName {
    todo!()
}

impl Repository {
    /// Where this job keeps its changes' refs, one folder per change.
    fn change_refs(&self) -> RefName {
        todo!()
    }

    /// Where this job keeps the land of a commit of its own.
    fn own_refs(&self) -> RefName {
        todo!()
    }

    /// The ref of `key`'s mark `mark`.
    fn mark_of(&self, key: &LandKey, mark: Mark) -> RefName {
        todo!()
    }

    fn refs_of(&self, entry: &JournalEntry) -> Refs {
        todo!()
    }

    /// What the job's change refs say.
    ///
    /// # Errors
    /// When git fails.
    pub fn marks(&self) -> Result<Marks, ProjectError> {
        todo!()
    }

    /// The greatest change id among the job's change refs, none when there is none.
    ///
    /// # Errors
    /// When git fails.
    pub fn last_change<T: Numbered + Ord>(&self) -> Result<Option<T>, ProjectError> {
        todo!()
    }

    /// Each ref of the job's changes that names a change and a mark; a ref this crate did not name holds no change of the job.
    fn marked(&self) -> Result<Vec<Marked>, ProjectError> {
        todo!()
    }

    /// The refs of lands begun that have no mark of having moved the branch: a change's `land`, `onto` and `next` with no `landed`, its `revert`, `revert-onto` and `revert-next` with no `undone`, and the job's own `land`, `onto` and `next` while its `land` is there.
    fn begun_refs(&self) -> Result<Vec<RefName>, ProjectError> {
        todo!()
    }

    /// The read commit the change `key` was built on, as its land recorded it.
    ///
    /// # Errors
    /// When git fails.
    pub fn landed_onto(&self, key: &LandKey) -> Result<Option<ViewCommit>, ProjectError> {
        todo!()
    }
}

impl Writer<'_> {
    /// Runs `step` of the land journal on the job branch `branch`: begins and moves a land, reading it back when git fails; or reads a land back. The one way a land begins, moves or is read back.
    ///
    /// # Errors
    /// When git fails and the journal reads the land back as unmoved, with git's error, or when the journal cannot be read back; the land stays begun.
    pub fn run_land(
        &self,
        step: JournalStep,
        branch: &BranchName,
    ) -> Result<LandRun, ProjectError> {
        todo!()
    }

    /// Begins the land of `entry`: one ref transaction points refs that name the read commit `commit` and its base `onto`, and deletes the entry's `landed` mark, so a mark always belongs to the land that last began.
    pub(crate) fn begin(
        &self,
        entry: JournalEntry,
        commit: ReadCommit,
        onto: ViewCommit,
    ) -> Result<BegunLand, ProjectError> {
        todo!()
    }

    /// Lands `begun` on the job branch `branch`: in tooled mode as a code commit and a design commit, with the land's `landed` mark moved in the same ref transaction. A land refused or gone stale is forgotten, and the checkout holds `onto`'s files with the person's own edits; the commits it made are left to git's gc, and no id of them is given out. A land git could not bring back is unrestored and stays begun, for [`Writer::moved_already`] to settle once the person's edits are out of the way.
    ///
    /// # Errors
    /// When git or a file write fails; the land stays begun, for [`Writer::moved_already`] to settle.
    pub(crate) fn land(
        &self,
        begun: BegunLand,
        branch: &BranchName,
    ) -> Result<Landing<MovedLand>, ProjectError> {
        todo!()
    }

    /// The land of `entry` that moves `branch` to `commit` built on `onto`, as its refs say after a host ended or git failed: moved when its `landed` mark is there; moved too when git ended between the refs of its transaction and the branch moved, once the refs that were left moved after it; unmoved, with the checkout untouched, when the refs name no land or another; else the branch did not move, so the checkout is brought back from the land's files to `onto`'s by the rule the land moved them, the person's own edits kept, and the land is forgotten, or the land stays begun when git refuses that over a person's edits. A restart cannot tell which local files the land wrote, so each that holds the land's content goes back, a person's edit that matches it among them.
    ///
    /// # Errors
    /// When git fails; the land then stays begun.
    pub(crate) fn moved_already(
        &self,
        entry: JournalEntry,
        commit: &ReadCommit,
        onto: &ViewCommit,
        branch: &BranchName,
    ) -> Result<LandRun, ProjectError> {
        todo!()
    }

    /// The view that the begun land with the refs `refs` landed as when its `branch` moved and its `landed` mark did not, since git moves the refs of one transaction one after another. The refs that were left move after it.
    fn moved_after_all(
        &self,
        refs: &Refs,
        commit: &ReadCommit,
        onto: &ViewCommit,
        branch: &BranchName,
    ) -> Result<Option<ViewCommit>, ProjectError> {
        todo!()
    }

    /// Ends `moved` once its host followed it; the code files its trees read of a path the landed tree lacks go.
    ///
    /// # Errors
    /// When git fails.
    pub fn end_land(&self, moved: &MovedLand) -> Result<(), ProjectError> {
        todo!()
    }

    /// Deletes the marks of lands begun that never moved the branch, which a start with no tip on record reads again. Every other mark stays.
    ///
    /// # Errors
    /// When git fails.
    pub fn drop_begun(&self) -> Result<(), ProjectError> {
        todo!()
    }

    /// Deletes the refs that begin the land of `entry`.
    fn forget(&self, entry: &JournalEntry) -> Result<(), ProjectError> {
        todo!()
    }
}

impl MovedLand {
    /// The view it landed as, which the host reads as HEAD.
    #[must_use]
    pub fn landed(&self) -> &ViewCommit {
        todo!()
    }
}

/// The commit a moved land landed as, which a host holds from gc.
impl fair_base::Parts<ObjectId> for MovedLand {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// The commit a land that moved landed as.
impl fair_base::Parts<ObjectId> for LandRun {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}
