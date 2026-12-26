//! The work on a design itself, that a person's run asks for or a settled
//! host goes on with where its project has it do so: a rework, which
//! writes the design of one deliverable again, and after it the comparisons,
//! which find where the new text and the code disagree. A quiet tip does it, so
//! no edit waits on it and none of it runs while an output owes work.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NamedPath, NodeKey, NodePath, RepoPath, ShortHash};
use fair_lang::{Design, LayerName, Part};
use fair_layer::engine::{AskedBefore, Batch, StageAt};
use fair_layer::{DesignWork, LayerWords};
use fair_project::{Compared, Due, Repository, Snapshot, ViewCommit};
use fair_ties::{Tie, TieRows as _, TiesAt};
use serde::{Deserialize, Serialize};

use crate::engine::Look;
use crate::error::Carried;
use crate::slot::Settling;
use crate::state::StateRead;
use crate::{CarryError, Carrying, Engine, trees};

/// The batches one round asks at most.
const BATCHES: usize = 4;

/// Work on the design of one deliverable, with how often its rounds asked about each node; a rework asks about the deliverable itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignRun {
    work: DesignWork,
    deliverable: NodeKey,
    asked: BTreeMap<NodeKey, u32>,
    /// The nodes its workers compared, and those they added as they did.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    compared: BTreeSet<NodeKey>,
}

/// One round of a design run: its batches, and the tip they were cut from, the only one they are asked on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DesignRound {
    pub(crate) batches: Vec<Batch>,
    pub(crate) tip: ViewCommit,
}

impl DesignRound {
    /// The nodes its batches are about, each with the hash of what there was to see of it.
    pub(crate) fn about(&self) -> BTreeMap<NodeKey, ShortHash> {
        about(&self.batches)
    }
}

/// The nodes `batches` are about, each with the hash of what there was to see of it.
fn about(batches: &[Batch]) -> BTreeMap<NodeKey, ShortHash> {
    (batches.iter())
        .filter_map(Batch::about)
        .flatten()
        .map(|(node, seen)| (*node, *seen))
        .collect()
}

/// What a quiet tip finds of the first design run it owes.
#[derive(Clone, Debug)]
pub(crate) enum Designs {
    /// Its next round.
    Round(Vec<Batch>),
    /// It has nothing left to ask. Its workers did not settle these nodes, each with the hash of what there is to see of it.
    Done(BTreeMap<NodeKey, ShortHash>),
    /// The deliverable owes other work, so its code does not follow its design yet and nobody can say which of the two is right.
    Owing(Option<NodePath>),
}

impl DesignRun {
    fn first(work: DesignWork, deliverable: NodeKey) -> DesignRun {
        DesignRun {
            work,
            deliverable,
            asked: BTreeMap::new(),
            compared: BTreeSet::new(),
        }
    }

    /// Counts a round of `batches`.
    pub(crate) fn ask(&mut self, batches: &[Batch]) {
        for node in about(batches).into_keys() {
            *self.asked.entry(node).or_default() += 1;
        }
    }

    /// Takes back the count of a round of `batches`, which nobody finished since the branch moved.
    pub(crate) fn unask(&mut self, batches: &[Batch]) {
        for node in about(batches).into_keys() {
            if let Some(times) = self.asked.get_mut(&node) {
                *times = times.saturating_sub(1);
            }
        }
    }

    /// Records that workers of a round compared `nodes`, or added them.
    pub(crate) fn compared(&mut self, nodes: BTreeSet<NodeKey>) {
        self.compared.extend(nodes);
    }

    /// The run that follows it once it is done.
    pub(crate) fn then(&self) -> Option<DesignRun> {
        (self.work.then()).map(|work| DesignRun::first(work, self.deliverable))
    }

    /// What its earlier rounds did. It asks about a node no more once a rework wrote it, or two workers disagree on it.
    fn before(&self) -> AskedBefore {
        let spent = (self.asked.iter()).filter(|(_, times)| **times >= most_asks(self.work));
        AskedBefore {
            compared: self.compared.clone(),
            spent: spent.map(|(node, _)| *node).collect(),
        }
    }
}

/// How often a run of `work` asks about one node.
const fn most_asks(work: DesignWork) -> u32 {
    match work {
        DesignWork::Rework => 1,
        DesignWork::Compare => 3,
    }
}

impl StateRead<'_> {
    /// What the quiet tip at `tree` finds of `run`, `look` having read what it owes. A comparison takes at most [`BATCHES`] batches a round, those with nodes that changed first.
    pub(crate) fn designs(
        &self,
        engine: &Engine,
        tree: &Snapshot<'_>,
        look: &Look,
        run: &DesignRun,
    ) -> Result<Designs, CarryError> {
        let at = engine.read(tree.at()?, self.found());
        if look.stale_deliverables().contains(&run.deliverable) {
            let label = at.at().design().label(run.deliverable);
            return Ok(Designs::Owing(
                label.and_then(|label| label.path().cloned()),
            ));
        }
        let compared = at.at().compared().map_err(trees::unreadable)?;
        let due = |before: &AskedBefore| -> Result<Vec<(Due, Batch)>, CarryError> {
            let mut due = Vec::new();
            for layer in engine.designing(run.work) {
                for stage_at in at.of_layer(layer) {
                    if stage_at.stage().deliverable == run.deliverable {
                        due.extend(batches(stage_at.as_ref(), &compared, before)?);
                    }
                }
            }
            Ok(due)
        };
        let mut asks = due(&run.before())?;
        if asks.is_empty() {
            let left = due(&AskedBefore::default())?
                .into_iter()
                .map(|(_, batch)| batch);
            return Ok(Designs::Done(about(&left.collect::<Vec<_>>())));
        }
        asks.sort_by_key(|(why, _)| *why);
        asks.truncate(BATCHES);
        Ok(Designs::Round(
            asks.into_iter().map(|(_, batch)| batch).collect(),
        ))
    }

    /// The work on the design that a host does by itself at the settled `tree`, `look` having read what it owes; none where the project does not have it do any, the settle holds on a person, or nothing is left. Somebody's change is compared before a design that no worker wrote again is reworked. Of the designs that wait for one of the two, it takes the one that reads the fewest others of them, so a design is worked on after those it stands on. Nodes that such work left unfinished are not asked about until what there is to see of them changes.
    pub(crate) fn tends(
        &self,
        engine: &Engine,
        tree: &Snapshot<'_>,
        look: &Look,
    ) -> Result<Option<DesignRun>, CarryError> {
        let settled = matches!(self.work().settle, Settling::Settled { owing: false, .. });
        if !settled || !tree.settings()?.tends_design {
            return Ok(None);
        }
        let at = engine.read(tree.at()?, self.found());
        let compared = at.at().compared().map_err(trees::unreadable)?;
        let left = self.owed().designs_left();
        let stale = look.stale_deliverables();
        for work in [DesignWork::Compare, DesignWork::Rework] {
            let mut waiting = Vec::new();
            for layer in engine.designing(work) {
                for stage_at in at.of_layer(layer) {
                    let deliverable = stage_at.stage().deliverable;
                    let reworked = compared.reworked(deliverable);
                    if stale.contains(&deliverable) || reworked != (work == DesignWork::Compare) {
                        continue;
                    }
                    let asks = batches(stage_at.as_ref(), &compared, &AskedBefore::default())?;
                    let asks: Vec<Batch> = asks.into_iter().map(|(_, batch)| batch).collect();
                    let (spent, fresh): (Vec<_>, Vec<_>) = (about(&asks).into_iter())
                        .partition(|(node, seen)| left.get(node) == Some(seen));
                    if !fresh.is_empty() {
                        let mut run = DesignRun::first(work, deliverable);
                        run.asked = (spent.into_iter())
                            .map(|(node, _)| (node, most_asks(work)))
                            .collect();
                        waiting.push(run);
                    }
                }
            }
            let all: Vec<NodeKey> = waiting.iter().map(|run| run.deliverable).collect();
            let reads = |run: &DesignRun| reads_among(at.at().design(), run.deliverable, &all);
            if let Some(run) = waiting.into_iter().min_by_key(reads) {
                return Ok(Some(run));
            }
        }
        Ok(None)
    }
}

/// How many of the deliverables `waiting` have a node that the design of `deliverable` reads.
fn reads_among(design: &Design, deliverable: NodeKey, waiting: &[NodeKey]) -> usize {
    let deliverables = design.deliverables();
    let Some(own) = deliverables.get(&deliverable) else {
        return 0;
    };
    let read = design.external_uses(own);
    let read: Vec<&Part> = (design.parts().iter())
        .filter(|part| part.as_node().is_some_and(|node| read.contains(&node.key)))
        .collect();
    (waiting.iter())
        .filter_map(|other| deliverables.get(other))
        .filter(|other| read.iter().any(|part| design.holds_part(other, part)))
        .count()
}

/// The batches of `stage_at`'s work on its deliverable's design, for a run that asked `before`.
fn batches(
    stage_at: &dyn StageAt,
    compared: &Compared<'_>,
    before: &AskedBefore,
) -> Result<Vec<(Due, Batch)>, CarryError> {
    (stage_at.design_batches(compared, before))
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

/// `after`, a design a worker wrote over that of `before` as `work` asks, with the ties it leaves, and why it is no such work: the rows of a node it took away go, and the code of each node it wrote, wrote a part of or `compared` carries what the node says now, since the design was written to the code, so none of it starts work.
pub(crate) fn written<'r>(
    work: DesignWork,
    before: &Snapshot<'_>,
    after: Snapshot<'r>,
    compared: &BTreeSet<NodeKey>,
) -> Result<(Snapshot<'r>, Vec<LayerWords>), CarryError> {
    let was = before.design()?;
    let gone: Vec<Tie> = {
        let now = after.design()?;
        let left = |node: &NodeKey| {
            was.tied_nodes().contains_key(node) && !now.tied_nodes().contains_key(node)
        };
        (after.ties()?.rows())
            .filter(|row| row.node().as_ref().is_some_and(left))
            .cloned()
            .collect()
    };
    let after = trees::unrowed(after, &gone)?;
    let now = after.design()?;
    let (at_was, at_now) = (before.at()?, after.at()?);
    let old_ties = at_was.ties_at().map_err(trees::unreadable)?;
    let ties = at_now.ties_at().map_err(trees::unreadable)?;
    let lags = |ties: &TiesAt, node: NodeKey| ties.of_node(node).any(|row| row.lags());
    let parts_written =
        (now.tied_nodes().keys()).filter(|node| lags(ties, **node) && !lags(old_ties, **node));
    let holds: BTreeMap<NodeKey, ShortHash> = (now.changed_nodes(was).iter())
        .chain(parts_written)
        .chain(compared)
        .filter_map(|node| Some((*node, ties.fold(*node)?)))
        .collect();
    let after = trees::stamped(&after, &holds, &BTreeMap::new(), after.ties()?)?.unwrap_or(after);
    let refused = match work {
        DesignWork::Rework => refused(before, &after)?,
        DesignWork::Compare => Vec::new(),
    };
    Ok((after, refused))
}

/// Why `after` is no rework of the design of `before`: it takes more to say it, or code that a node carried or tested has no row since. Empty where it is one.
fn refused(before: &Snapshot<'_>, after: &Snapshot<'_>) -> Result<Vec<LayerWords>, CarryError> {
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
    /// The runs that do the design work of `layer` over HEAD, one for each deliverable whose design lies in `paths`, or for each with none named, and has such work to do; none where nothing lies there, or `layer` does no such work.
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
        let compared = at.at().compared().map_err(trees::unreadable)?;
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
                if lies
                    && !batches(stage_at.as_ref(), &compared, &AskedBefore::default())?.is_empty()
                {
                    found.insert(deliverable);
                }
            }
        }
        Ok((found.into_iter())
            .map(|deliverable| DesignRun::first(work, deliverable))
            .collect())
    }
}
