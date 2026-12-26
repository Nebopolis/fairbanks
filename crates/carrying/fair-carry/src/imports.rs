//! The import of outputs that stand, taken by one read for every import task of the change at once: no import asks a worker or is judged, so none of them needs a read of its own.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{ObjectId, RepoPath};
use fair_layer::{Direction, Writes};
use fair_project::{NewMessage, ReadCommit, Repository};
use fair_propagate::Work;
use fair_schedule::PlanTasks as _;

use crate::change::InSlot;
use crate::error::Carried;
use crate::input::{Context, with_read};
use crate::slot::{Next, StuckOnKind};
use crate::state::StateRead;
use crate::task::{effective_grant, said_stuck, step_writes};
use crate::trees::{self, WrittenBy};
use crate::{CarryError, Carrying, Engine, LayerWords, StepName, TaskId, TaskState};

/// What the imports of a change came to.
#[derive(Debug)]
pub(crate) struct Imported {
    /// The commit over what the change accepted before that holds what they wrote, none where they wrote nothing.
    left: Option<ReadCommit>,
    took: BTreeMap<TaskId, Took>,
}

/// What one import came to.
#[derive(Debug)]
enum Took {
    /// Its units are carried as they stand.
    Stands {
        /// The files it wrote that changed.
        written: Vec<RepoPath>,
        /// Each unit's inputs once every import wrote.
        carried: BTreeMap<fair_layer::UnitKey, fair_base::Digest>,
    },
    /// The layer's rules refused what its transform wrote.
    Broke {
        step: StepName,
        found: Vec<LayerWords>,
    },
}

/// The commit the imports built.
impl fair_base::Parts<ObjectId> for Imported {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        if let Some(left) = &self.left {
            each(left.id().object());
        }
    }
}

impl InSlot<'_> {
    /// The imports that wait on nothing but each other: none that `broke` names, and none that waits on one of those.
    fn imports(&self, broke: &BTreeMap<TaskId, Took>) -> Vec<TaskId> {
        let waiting = (self.tasks.open())
            .filter(|(id, run)| {
                run.entry().direction() == Direction::Import && !broke.contains_key(id)
            })
            .map(|(id, _)| id)
            .collect();
        let pending = self.pending_audit_stages();
        let unblocked = (self.change.plan).unblocked_ready(waiting, &pending, self.tasks);
        (self.tasks.graph()).ready_together(&BTreeSet::from_iter(unblocked))
    }
}

impl StateRead<'_> {
    /// Takes every import that waits on nothing but others as it stands: over one read of what the change accepted, the files and rows its layer's transform writes from the code, and each unit's inputs over what they all wrote.
    pub(crate) fn import(
        &self,
        engine: &Engine,
        repository: &Repository,
    ) -> Result<Imported, CarryError> {
        let slot = (self.in_slot_all()).map_err(|why| CarryError(Carried::Nothing(why)))?;
        let context = Context::of_change(self, repository, slot.change)?;
        let (plan, tasks) = (&slot.change.plan, slot.tasks);
        let accepted = repository.at(slot.accepted)?;
        let mut took: BTreeMap<TaskId, Took> = BTreeMap::new();
        let at = engine.read(accepted.at()?, self.found());
        let (imports, wrote, tree) = loop {
            let imports = slot.imports(&took);
            let mut wrote: Vec<(TaskId, Writes)> = Vec::new();
            let mut broke = BTreeMap::new();
            let ((), rows) = trees::open(&accepted, |rows| {
                for &task in &imports {
                    let (Some(run), Some(stage)) =
                        (tasks.get(task), slot.change.stage_of(task, tasks))
                    else {
                        continue;
                    };
                    let read = (&accepted, &at);
                    with_read(
                        engine,
                        (plan, tasks),
                        &context,
                        read,
                        task,
                        |layer, seen, _| {
                            let grant = effective_grant(seen, run);
                            let (transforms, _) = layer.steps(Direction::Import);
                            for step in &transforms {
                                match step_writes(
                                    layer,
                                    stage,
                                    step.as_ref(),
                                    &seen.facts,
                                    &grant,
                                    rows,
                                )? {
                                    Ok(files) => wrote.push((task, files)),
                                    Err(found) => {
                                        let step = step.name().clone();
                                        broke.insert(task, Took::Broke { step, found });
                                    }
                                }
                            }
                            Ok(())
                        },
                    )?;
                }
                Ok(())
            })?;
            // A refused import leaves its rows in the change of rows, so the others write into a new one.
            if broke.is_empty() {
                let by_stage = (wrote.iter()).filter_map(|(task, files)| {
                    let stage = slot.change.stage_of(*task, tasks)?;
                    Some((WrittenBy::Stage(stage), files))
                });
                let tree = rows.written(by_stage)?;
                break (imports, wrote, tree);
            }
            took.append(&mut broke);
        };
        let changed = trees::since(&tree, &accepted)?;
        let stands = tree.tree() == accepted.tree();
        let after;
        let now = if stands {
            &at
        } else {
            after = engine.read(tree.at()?, self.found());
            &after
        };
        let mut works: BTreeMap<&crate::Stage, Option<Work>> = BTreeMap::new();
        for task in imports {
            let Some(stage) = slot.change.stage_of(task, tasks) else {
                continue;
            };
            if !works.contains_key(stage) {
                works.insert(stage, Work::at(now, stage)?);
            }
            let work = works.get(stage).and_then(Option::as_ref);
            let carried = (plan.units_of(task, tasks).into_iter())
                .filter_map(|unit| {
                    let inputs = work?.inputs(&unit)?;
                    Some((unit, inputs))
                })
                .collect();
            let written = (wrote.iter())
                .filter(|(of, _)| *of == task)
                .flat_map(|(_, files)| files.keys())
                .filter(|path| changed.contains_key(*path))
                .cloned()
                .collect();
            took.insert(task, Took::Stands { written, carried });
        }
        let left = if stands {
            None
        } else {
            let message = NewMessage::new("fair: what the imports wrote");
            Some(repository.commit_of(&tree, &[slot.accepted], &message)?)
        };
        Ok(Imported { left, took })
    }
}

impl Carrying {
    /// Takes what the imports came to: each stands accepted, or is stuck on what its transform broke.
    pub(crate) fn imported(&mut self, imported: Imported, next: &mut Next) {
        let Imported { left, took } = imported;
        let change = self.in_slot().map(|slot| slot.change.id);
        let state = &mut self.state;
        for (task, took) in took {
            state
                .tasks
                .update(task, &mut state.clock, |run| match took {
                    Took::Stands { written, carried } => {
                        run.enter(TaskState::Accepted);
                        run.written = written;
                        run.left.clone_from(&left);
                        run.carried = carried;
                    }
                    Took::Broke { step, found } => {
                        let on = crate::StuckOn(StuckOnKind::Broke { step, found });
                        run.enter(TaskState::Stuck(on));
                        said_stuck(change, task, run, next);
                    }
                });
        }
        if left.is_some() {
            state.accepts.edit(&mut state.clock).accepted = left;
        }
        self.advance_audit();
    }
}
