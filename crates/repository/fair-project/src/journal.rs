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
        [self.commit, self.onto, self.next, self.landed]
    }
}

/// Where the job `job` keeps its refs.
pub(crate) fn job_refs(job: JobHash) -> RefName {
    JOBS_REFS.join(&RefStep::from(job.hash()))
}

impl Repository {
    /// Where this job keeps its changes' refs, one folder per change.
    fn change_refs(&self) -> RefName {
        job_refs(self.job).join(&fair_base::fixed!(RefStep, "changes"))
    }

    /// Where this job keeps the land of a commit of its own.
    fn own_refs(&self) -> RefName {
        job_refs(self.job).join(&fair_base::fixed!(RefStep, "own"))
    }

    /// The ref of `key`'s mark `mark`.
    fn mark_of(&self, key: &LandKey, mark: Mark) -> RefName {
        self.change_refs().join(&key.0).join(&mark.step())
    }

    fn refs_of(&self, entry: &JournalEntry) -> Refs {
        match entry {
            JournalEntry::Land(key) => Refs {
                commit: self.mark_of(key, Mark::Land),
                onto: self.mark_of(key, Mark::Onto),
                next: self.mark_of(key, Mark::Next),
                landed: self.mark_of(key, Mark::Landed),
            },
            JournalEntry::Revert(key) => Refs {
                commit: self.mark_of(key, Mark::Revert),
                onto: self.mark_of(key, Mark::RevertOnto),
                next: self.mark_of(key, Mark::RevertNext),
                landed: self.mark_of(key, Mark::Undone),
            },
            JournalEntry::Own => {
                let own = |mark: Mark| self.own_refs().join(&mark.step());
                Refs {
                    commit: own(Mark::Land),
                    onto: own(Mark::Onto),
                    next: own(Mark::Next),
                    landed: own(Mark::Landed),
                }
            }
        }
    }

    /// What the job's change refs say.
    ///
    /// # Errors
    /// When git fails.
    pub fn marks(&self) -> Result<Marks, ProjectError> {
        let mut marks = Marks::default();
        for each in self.marked()? {
            match each.mark {
                Some(Mark::Landed) => {
                    marks
                        .landed
                        .insert(each.key.clone(), ProjectCommit::of(each.object));
                }
                Some(Mark::Undone) => {
                    marks.undone.insert(each.key.clone());
                }
                Some(
                    Mark::Land
                    | Mark::Onto
                    | Mark::Next
                    | Mark::Revert
                    | Mark::RevertOnto
                    | Mark::RevertNext,
                )
                | None => {}
            }
            marks.keys.insert(each.key);
        }
        Ok(marks)
    }

    /// The greatest change id among the job's change refs, none when there is none.
    ///
    /// # Errors
    /// When git fails.
    pub fn last_change<T: Numbered + Ord>(&self) -> Result<Option<T>, ProjectError> {
        Ok(self.marks()?.keys.iter().filter_map(LandKey::id::<T>).max())
    }

    /// Each ref of the job's changes that names a change and a mark; a ref this crate did not name holds no change of the job.
    fn marked(&self) -> Result<Vec<Marked>, ProjectError> {
        let mut marked = Vec::new();
        for each in (self.reader.git)
            .refs::<oid::Commit>(&self.change_refs())
            .git()?
        {
            let Ok([key, mark]) = <[RefStep; 2]>::try_from(each.steps) else {
                continue;
            };
            marked.push(Marked {
                key: LandKey::of_step(key),
                mark: mark.to_string().parse().ok(),
                name: each.name,
                object: each.object,
            });
        }
        Ok(marked)
    }

    /// The refs of lands begun that have no mark of having moved the branch: a change's `land`, `onto` and `next` with no `landed`, its `revert`, `revert-onto` and `revert-next` with no `undone`, and the job's own `land`, `onto` and `next` while its `land` is there.
    fn begun_refs(&self) -> Result<Vec<RefName>, ProjectError> {
        let marked = self.marked()?;
        let mut held: BTreeMap<&LandKey, Vec<Mark>> = BTreeMap::new();
        for each in &marked {
            if let Some(mark) = each.mark {
                held.entry(&each.key).or_default().push(mark);
            }
        }
        let has = |key: &LandKey, wanted: Mark| {
            held.get(key).is_some_and(|marks| marks.contains(&wanted))
        };
        let mut begun: Vec<RefName> = marked
            .iter()
            .filter(|each| match each.mark {
                Some(Mark::Land | Mark::Onto | Mark::Next) => {
                    has(&each.key, Mark::Land) && !has(&each.key, Mark::Landed)
                }
                Some(Mark::Revert | Mark::RevertOnto | Mark::RevertNext) => {
                    has(&each.key, Mark::Revert) && !has(&each.key, Mark::Undone)
                }
                Some(Mark::Landed | Mark::Undone) | None => false,
            })
            .map(|each| each.name.clone())
            .collect();
        let own: Vec<_> = (self.reader.git)
            .refs::<oid::Commit>(&self.own_refs())
            .git()?
            .into_iter()
            .filter_map(|each| {
                let mark = each.steps.last()?.to_string().parse::<Mark>().ok()?;
                Some((mark, each.name))
            })
            .collect();
        if own.iter().any(|(mark, _)| *mark == Mark::Land) {
            begun.extend(
                own.into_iter()
                    .filter(|(mark, _)| matches!(mark, Mark::Land | Mark::Onto | Mark::Next))
                    .map(|(_, name)| name),
            );
        }
        Ok(begun)
    }

    /// The read commit the change `key` was built on, as its land recorded it.
    ///
    /// # Errors
    /// When git fails.
    pub fn landed_onto(&self, key: &LandKey) -> Result<Option<ViewCommit>, ProjectError> {
        let onto = self
            .reader
            .git
            .ref_commit(&self.mark_of(key, Mark::Onto))
            .git()?;
        Ok(onto.map(ProjectCommit::of))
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
        match step {
            JournalStep::Begin {
                entry,
                commit,
                onto,
            } => {
                let landing = (self.begin(entry.clone(), commit.clone(), onto.clone()))
                    .and_then(|begun| self.land(begun, branch));
                match landing {
                    Ok(landing) => Ok(LandRun::Land(landing)),
                    // A land git failed on moved nothing when the journal says so, and fails with git's error.
                    Err(error) => match self.moved_already(entry, &commit, &onto, branch)? {
                        LandRun::Unmoved => Err(error),
                        read @ LandRun::Land(_) => Ok(read),
                    },
                }
            }
            JournalStep::Find {
                entry,
                commit,
                onto,
            } => self.moved_already(entry, &commit, &onto, branch),
        }
    }

    /// Begins the land of `entry`: one ref transaction points refs that name the read commit `commit` and its base `onto`, and deletes the entry's `landed` mark, so a mark always belongs to the land that last began.
    pub(crate) fn begin(
        &self,
        entry: JournalEntry,
        commit: ReadCommit,
        onto: ViewCommit,
    ) -> Result<BegunLand, ProjectError> {
        let refs = self.repository.refs_of(&entry);
        self.git
            .move_refs(
                &[
                    RefMove::Point {
                        name: refs.onto,
                        to: onto.id().object(),
                    },
                    RefMove::Point {
                        name: refs.commit,
                        to: commit.id().object(),
                    },
                    RefMove::Delete { name: refs.next },
                    RefMove::Delete { name: refs.landed },
                ],
                WHY,
            )
            .git()?;
        Ok(BegunLand {
            entry,
            commit,
            onto,
        })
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
        let repository = self.repository;
        let refs = repository.refs_of(&begun.entry);
        let landing = match &repository.layout {
            Layout::Tooled(local) => local.land(
                &repository.reader,
                &self.git,
                branch,
                &begun.commit,
                &begun.onto,
                &refs,
            )?,
            Layout::Native => {
                let with = [RefMove::Point {
                    name: refs.landed,
                    to: begun.commit.id().object(),
                }];
                let land = Land {
                    change: begun.commit.id(),
                    onto: begun.onto.id(),
                    branch,
                    files: &[],
                    exclude: &[],
                    with: &with,
                    why: WHY,
                };
                let commit = ProjectCommit::of(begun.commit.id().clone());
                self.git.land(&land).git()?.map(|()| commit)
            }
        };
        if landing.ended_unmoved() {
            self.forget(&begun.entry)?;
        }
        Ok(landing.map(|landed| MovedLand {
            entry: begun.entry,
            landed,
            onto: begun.onto,
        }))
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
        let repository = self.repository;
        let git = &self.git;
        let refs = repository.refs_of(&entry);
        let named = (
            git.ref_commit(&refs.commit).git()?,
            git.ref_commit(&refs.onto).git()?,
        );
        let (Some(named_commit), Some(named_onto)) = named else {
            return Ok(LandRun::Unmoved);
        };
        if named_commit != *commit.id() || named_onto != *onto.id() {
            return Ok(LandRun::Unmoved);
        }
        let landed = match git.ref_commit(&refs.landed).git()? {
            Some(landed) => Some(ProjectCommit::of(landed)),
            None => self.moved_after_all(&refs, commit, onto, branch)?,
        };
        if let Some(landed) = landed {
            return Ok(LandRun::Land(Landing::Landed(MovedLand {
                entry,
                landed,
                onto: onto.clone(),
            })));
        }
        // The branch did not move, so the checkout goes back from what the land may have written.
        let refused = match &repository.layout {
            Layout::Tooled(_) => Local::undo(&repository.reader, git, commit, onto)?,
            Layout::Native => git
                .undo_land(&git.tree_of(commit.id()).git()?, onto.id(), &[])
                .git()?,
        };
        if let Some(refusal) = refused {
            return Ok(LandRun::Land(Landing::Unrestored(refusal)));
        }
        self.forget(&entry)?;
        Ok(LandRun::Unmoved)
    }

    /// The view that the begun land with the refs `refs` landed as when its `branch` moved and its `landed` mark did not, since git moves the refs of one transaction one after another. The refs that were left move after it.
    fn moved_after_all(
        &self,
        refs: &Refs,
        commit: &ReadCommit,
        onto: &ViewCommit,
        branch: &BranchName,
    ) -> Result<Option<ViewCommit>, ProjectError> {
        let git = &self.git;
        let Some(tip) = git.ref_commit(&RefName::branch(branch)).git()? else {
            return Ok(None);
        };
        match &self.repository.layout {
            Layout::Tooled(local) => {
                let Some(next) = git.ref_commit(&refs.next).git()? else {
                    return Ok(None);
                };
                let next = ProjectCommit::of(next);
                Ok((local.rest_moved(git, &tip, &next, onto, refs)?).then_some(next))
            }
            Layout::Native => {
                if !git.is_ancestor(commit.id(), &tip).git()? {
                    return Ok(None);
                }
                let mark = RefMove::Point {
                    name: refs.landed.clone(),
                    to: commit.id().object(),
                };
                git.move_refs(&[mark], WHY).git()?;
                Ok(Some(ProjectCommit::of(commit.id().clone())))
            }
        }
    }

    /// Ends `moved` once its host followed it; the code files its trees read of a path the landed tree lacks go.
    ///
    /// # Errors
    /// When git fails.
    pub fn end_land(&self, moved: &MovedLand) -> Result<(), ProjectError> {
        let repository = self.repository;
        repository
            .reader
            .prune_code(&repository.at(&moved.landed)?)?;
        // A change's refs stay, since they name what it landed and its revert's base.
        match moved.entry {
            JournalEntry::Own => {
                let refs = self.repository.refs_of(&moved.entry).all();
                let deletes = refs.map(|name| RefMove::Delete { name });
                self.git.move_refs(&deletes, WHY).git()
            }
            JournalEntry::Land(_) | JournalEntry::Revert(_) => Ok(()),
        }
    }

    /// Deletes the marks of lands begun that never moved the branch, which a start with no tip on record reads again. Every other mark stays.
    ///
    /// # Errors
    /// When git fails.
    pub fn drop_begun(&self) -> Result<(), ProjectError> {
        let moves: Vec<RefMove> = (self.repository.begun_refs()?.into_iter())
            .map(|name| RefMove::Delete { name })
            .collect();
        self.git.move_refs(&moves, WHY).git()
    }

    /// Deletes the refs that begin the land of `entry`.
    fn forget(&self, entry: &JournalEntry) -> Result<(), ProjectError> {
        let refs = self.repository.refs_of(entry);
        let moves = [refs.commit, refs.onto, refs.next].map(|name| RefMove::Delete { name });
        self.git.move_refs(&moves, WHY).git()
    }
}

impl MovedLand {
    /// The view it landed as, which the host reads as HEAD.
    #[must_use]
    pub fn landed(&self) -> &ViewCommit {
        &self.landed
    }
}

/// The commit a moved land landed as, which a host holds from gc.
impl fair_base::Parts<ObjectId> for MovedLand {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        self.landed.parts(each);
    }
}

/// The commit a land that moved landed as.
impl fair_base::Parts<ObjectId> for LandRun {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        match self {
            LandRun::Land(landing) => landing.parts(each),
            LandRun::Unmoved => {}
        }
    }
}
