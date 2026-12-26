//! The work on a design itself that a person's run asks for: a rework, which
//! writes the design of one deliverable again, and after it the comparisons,
//! which find where the new text and the code disagree. A quiet tip does it, so
//! no edit waits on it and none of it runs while an output owes work.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NamedPath, NodeKey, NodePath, RepoPath, ShortHash};
use fair_lang::LayerName;
use fair_layer::engine::{Batch, StageAt};
use fair_layer::{DesignWork, LayerWords};
use fair_project::{Repository, Snapshot};
use fair_ties::{Tie, TieRows as _};
use serde::{Deserialize, Serialize};

use crate::engine::Look;
use crate::error::Carried;
use crate::state::StateRead;
use crate::{CarryError, Carrying, Engine, trees};

/// The batches one round asks at most.
const BATCHES: usize = 4;

/// Work on the design of one deliverable that a person's run asked for, with the rounds it had.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignRun {
    work: DesignWork,
    deliverable: NodeKey,
    rounds: u32,
}

/// What a quiet tip finds of the first design run it owes.
#[derive(Clone, Debug)]
pub(crate) enum Designs {
    /// Its next round.
    Round(Vec<Batch>),
    /// It has no round left, or nothing left to ask.
    Done,
    /// The deliverable owes other work, so its code does not follow its design yet and nobody can say which of the two is right.
    Owing(Option<NodePath>),
}

impl DesignRun {
    fn first(work: DesignWork, deliverable: NodeKey) -> DesignRun {
        DesignRun {
            work,
            deliverable,
            rounds: 0,
        }
    }

    /// The run after a round of it.
    pub(crate) fn after_round(self) -> DesignRun {
        DesignRun {
            rounds: self.rounds.saturating_add(1),
            ..self
        }
    }

    /// The run that follows it once it is done.
    pub(crate) fn then(&self) -> Option<DesignRun> {
        (self.work.then()).map(|work| DesignRun::first(work, self.deliverable))
    }

    /// The rounds it has at most: a rework is written once, and a comparison goes on over a large design in several rounds, but two workers who disagree on a node end.
    fn limit(&self) -> u32 {
        match self.work {
            DesignWork::Rework => 1,
            DesignWork::Compare => 6,
        }
    }
}

impl StateRead<'_> {
    /// What the quiet tip at `tree` finds of `run`, `look` having read what it owes. A comparison asks about at most [`BATCHES`] design files a round, those with nodes that changed first.
    pub(crate) fn designs(
        &self,
        engine: &Engine,
        tree: &Snapshot<'_>,
        look: &Look,
        run: &DesignRun,
    ) -> Result<Designs, CarryError> {
        if run.rounds >= run.limit() {
            return Ok(Designs::Done);
        }
        let at = engine.read(tree.at()?, self.found());
        if look.stale_deliverables().contains(&run.deliverable) {
            let label = at.at().design().label(run.deliverable);
            return Ok(Designs::Owing(
                label.and_then(|label| label.path().cloned()),
            ));
        }
        let compared = at.at().compared().map_err(trees::unreadable)?;
        let mut due = Vec::new();
        for layer in engine.designing(run.work) {
            for stage_at in at.of_layer(layer) {
                if stage_at.stage().deliverable == run.deliverable {
                    due.extend(batches(stage_at.as_ref(), &compared)?);
                }
            }
        }
        due.sort_by_key(|(why, _)| *why);
        due.truncate(BATCHES);
        Ok(if due.is_empty() {
            Designs::Done
        } else {
            Designs::Round(due.into_iter().map(|(_, batch)| batch).collect())
        })
    }
}

/// The batches of `stage_at`'s work on its deliverable's design.
fn batches(
    stage_at: &dyn StageAt,
    compared: &fair_project::Compared<'_>,
) -> Result<Vec<(fair_project::Due, Batch)>, CarryError> {
    (stage_at.design_batches(compared))
        .map_err(|e| CarryError(Carried::Layer(stage_at.stage().layer.name().clone(), e)))
}

/// The subject of the land of a round of `batches`.
pub(crate) fn subject(batches: &[Batch]) -> &'static str {
    let reworks = (batches.iter()).any(|batch| batch.design_work() == Some(DesignWork::Rework));
    if reworks {
        "Write the design again in"
    } else {
        "Compare the design with its code in"
    }
}

/// `after`, a design a worker wrote over that of `before`, with the ties it leaves: the rows of a node it took away go, and the code of each node it wrote or `compared` carries what the node says now, since the design was written to the code, so none of it starts work.
pub(crate) fn written<'r>(
    before: &Snapshot<'_>,
    after: Snapshot<'r>,
    compared: &BTreeSet<NodeKey>,
) -> Result<Snapshot<'r>, CarryError> {
    let (was, now) = (before.design()?, after.design()?);
    let gone: Vec<Tie> = (after.ties()?.rows())
        .filter(|row| {
            row.node().is_some_and(|node| {
                was.tied_nodes().contains_key(&node) && !now.tied_nodes().contains_key(&node)
            })
        })
        .cloned()
        .collect();
    let after = trees::unrowed(after, &gone)?;
    let ties = after.at()?.ties_at().map_err(trees::unreadable)?;
    let holds: BTreeMap<NodeKey, ShortHash> = (after.design()?.changed_nodes(was).iter())
        .chain(compared)
        .filter_map(|node| Some((*node, ties.fold(*node)?)))
        .collect();
    let stamped = trees::stamped(&after, &holds, &BTreeMap::new())?;
    Ok(stamped.unwrap_or(after))
}

/// Why `after` is no rework of the design of `before`: it takes more to say it, or code that a node carried or tested has no row since. Empty where it is one.
pub(crate) fn refused(
    before: &Snapshot<'_>,
    after: &Snapshot<'_>,
) -> Result<Vec<LayerWords>, CarryError> {
    let mut refused = Vec::new();
    let (was, now) = (before.at()?, after.at()?);
    let lines = |at: &fair_project::ProjectAt<'_>| at.stated_lines().map_err(trees::unreadable);
    let (took, takes) = (lines(&was)?, lines(&now)?);
    if takes > took {
        refused.push(fair_base::said!(&format!(
            "The design has {takes} lines that state something, and it had {took}. A rework says the same in less: find what is said twice, what follows from a line beside it, and what no caller relies on."
        )));
    }
    let lost = now.untied_since(&was).map_err(trees::unreadable)?;
    if !lost.is_empty() {
        refused.push(fair_base::said!(&format!(
            "No node holds this code any more. State with `ties` the node that carries or tests each now, or that none does and why:\n{}",
            lost.join("\n")
        )));
    }
    Ok(refused)
}

/// Asking what a run of design work reaches before it is owed.
impl Carrying {
    /// The runs that do the design work of `layer` over HEAD, one for each deliverable that takes it whose design lies in `paths`, or for each with none named; none where nothing lies there, or `layer` does no such work.
    ///
    /// # Errors
    /// The repository or a layer fails.
    pub fn design_runs(
        &self,
        engine: &Engine,
        repository: &Repository,
        layer: &LayerName,
        paths: &[NamedPath],
    ) -> Result<Vec<DesignRun>, CarryError> {
        let Some(work) = engine.design_work(layer) else {
            return Ok(Vec::new());
        };
        let head = repository.head()?;
        let tree = repository.at(&head)?;
        let at = engine.read(tree.at()?, StateRead::new(&self.state).found());
        let mut found = BTreeSet::new();
        for layer in engine.designing(work) {
            for stage_at in at.of_layer(layer) {
                let deliverable = stage_at.stage().deliverable;
                let design = at.at().design();
                let Some(of) = design.deliverables().get(&deliverable) else {
                    continue;
                };
                let lies = paths.is_empty()
                    || (design.parts().iter())
                        .filter(|part| design.holds_part(of, part))
                        .any(|part| {
                            let file = RepoPath::from(&part.file);
                            paths.iter().any(|path| path.covers(&file))
                        });
                if lies {
                    found.insert(deliverable);
                }
            }
        }
        Ok((found.into_iter())
            .map(|deliverable| DesignRun::first(work, deliverable))
            .collect())
    }
}
