//! The work on a design itself, that a person's run asks for or a settled
//! host goes on with where its project has it do so: a rework, which
//! writes the design of one deliverable again, and after it the comparisons,
//! which find where the new text and the code disagree. A person's run alone
//! asks for a critique, which leaves findings on the design, and for building
//! on it, which takes up what critiques find. A quiet tip does it, so
//! no edit waits on it and none of it runs while an output owes work.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NamedPath, NodeKey, NodePath, RepoPath, ShortHash};
use fair_lang::{Design, LayerName, Part, PartKind};
use fair_layer::engine::{AskedBefore, Batch, StageAt};
use fair_layer::{DesignWork, LayerWords};
use fair_project::{Compared, Due, Repository, Snapshot, ViewCommit};
use fair_propagate::{Row, Rows};
use fair_ties::{Tie, TieRows as _, TiesAt};
use serde::{Deserialize, Serialize};

use crate::engine::Look;
use crate::error::Carried;
use crate::slot::Settling;
use crate::state::StateRead;
use crate::{CarryError, Carrying, Engine, trees};

/// The batches one round asks at most.
const BATCHES: usize = 4;

/// How often one run builds on a design. Readers find something in any design, so the run ends by this count where they never find nothing, and what they found last stays open.
const BUILDS: u32 = 2;

/// Work on the design of one deliverable, with how often its rounds asked about each node; work on the whole design asks about the deliverable itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignRun {
    work: DesignWork,
    deliverable: NodeKey,
    asked: BTreeMap<NodeKey, u32>,
    /// The nodes its workers compared, and those they added as they did.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    compared: BTreeSet<NodeKey>,
    /// The nodes its workers added or changed as they compared, and no other worker judged since.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    wrote: BTreeSet<NodeKey>,
    /// The tip its first round was cut from, which holds what the design said before the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    began: Option<ViewCommit>,
    /// How often it may still build on the design, this time with it; zero for any run but one that a person asked to build on it.
    #[serde(default, skip_serializing_if = "is_zero")]
    builds: u32,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde hands a field to this by reference"
)]
const fn is_zero(builds: &u32) -> bool {
    *builds == 0
}

/// The nodes that the comparisons of one round settled.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RoundCompared {
    /// Those its workers compared, and those they added as they did.
    pub(crate) compared: BTreeSet<NodeKey>,
    /// Those they added or changed.
    pub(crate) wrote: BTreeSet<NodeKey>,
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

    /// Whether it builds on the design, so the code behind it is to be carried on.
    pub(crate) fn builds(&self) -> bool {
        (self.batches.iter()).any(|batch| batch.design_work() == Some(DesignWork::BuildOn))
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
            wrote: BTreeSet::new(),
            began: None,
            builds: 0,
        }
    }

    /// Whether a settled host goes on with such work by itself, so what nobody finished of it is kept from being asked again.
    pub(crate) fn tended(&self) -> bool {
        self.work.follows_code()
    }

    /// Counts `round`.
    pub(crate) fn ask(&mut self, round: &DesignRound) {
        for node in round.about().into_keys() {
            *self.asked.entry(node).or_default() += 1;
        }
        self.began.get_or_insert_with(|| round.tip.clone());
    }

    /// Takes back the count of a round of `batches`, which nobody finished since the branch moved.
    pub(crate) fn unask(&mut self, batches: &[Batch]) {
        for node in about(batches).into_keys() {
            if let Some(times) = self.asked.get_mut(&node) {
                *times = times.saturating_sub(1);
            }
        }
    }

    /// Records what the workers of a round compared and wrote. What a worker compared, another one wrote before is judged with it.
    pub(crate) fn compared(&mut self, round: RoundCompared) {
        self.wrote.retain(|node| !round.compared.contains(node));
        self.compared.extend(round.compared);
        self.wrote.extend(round.wrote);
    }

    /// The tip its first round was cut from, none before that round.
    pub(crate) fn began(&self) -> Option<&ViewCommit> {
        self.began.as_ref()
    }

    /// The run that follows it once it is done. Workers who did not write a design look at it next: a rework is compared with the code, and a design that somebody built on is questioned again. What a critique found is built on where the run may still do so.
    pub(crate) fn then(&self) -> Option<DesignRun> {
        let next = |work, builds| {
            Some(DesignRun {
                builds,
                ..DesignRun::first(work, self.deliverable)
            })
        };
        match self.work {
            DesignWork::Rework => next(DesignWork::Compare, 0),
            DesignWork::Critique if self.builds > 0 => next(DesignWork::BuildOn, self.builds),
            // Nobody built on a design that no finding is open on, so there is nothing new to question.
            DesignWork::BuildOn if !self.asked.is_empty() => {
                next(DesignWork::Critique, self.builds.saturating_sub(1))
            }
            DesignWork::Compare | DesignWork::Critique | DesignWork::BuildOn => None,
        }
    }

    /// What its earlier rounds did, at a tip whose design is `now` and holds something to take up where it `finds` a finding. It asks about a node no more once a worker wrote the whole design or questioned it, or two workers disagree on it.
    fn before(
        &self,
        repository: &Repository,
        now: &Design,
        finds: bool,
    ) -> Result<AskedBefore, CarryError> {
        let spent = (self.asked.iter()).filter(|(_, times)| **times >= most_asks(self.work));
        let wrote = match &self.began {
            Some(began) if !self.wrote.is_empty() => {
                let was = repository.at(began)?;
                (now.changes(was.design()?).iter())
                    .filter_map(|change| Some((change.node_key()?, change)))
                    .filter(|(node, _)| self.wrote.contains(node) && now.node(*node).is_some())
                    .map(|(node, change)| {
                        (node, change.lines().map(|line| line.to_string()).collect())
                    })
                    .filter(|(_, lines): &(_, Vec<String>)| !lines.is_empty())
                    .collect()
            }
            _ => BTreeMap::new(),
        };
        Ok(AskedBefore {
            compared: self.compared.clone(),
            spent: spent.map(|(node, _)| *node).collect(),
            finds,
            wrote,
        })
    }
}

/// How often a run of `work` asks about one node.
const fn most_asks(work: DesignWork) -> u32 {
    match work {
        DesignWork::Rework | DesignWork::Critique | DesignWork::BuildOn => 1,
        DesignWork::Compare => 3,
    }
}

/// The design of one deliverable, as a finding sits on it.
pub(crate) struct OwnDesign {
    nodes: BTreeSet<NodeKey>,
    files: BTreeSet<RepoPath>,
}

impl OwnDesign {
    /// That of `deliverable` in `design`; empty for a deliverable it lacks.
    pub(crate) fn of(design: &Design, deliverable: NodeKey) -> OwnDesign {
        let of = design.deliverables().get(&deliverable);
        let parts = || {
            (design.parts().iter()).filter(|part| of.is_some_and(|of| design.holds_part(of, part)))
        };
        OwnDesign {
            nodes: (parts().filter_map(|part| Some(part.as_node()?.key)))
                .chain([deliverable])
                .collect(),
            files: parts().map(|part| RepoPath::from(&part.file)).collect(),
        }
    }

    /// Whether `row` sits on it: on a node, or on a file that holds one.
    pub(crate) fn holds(&self, row: &Row) -> bool {
        let at = row.at();
        at.node().is_some_and(|node| self.nodes.contains(&node))
            || at.path().is_some_and(|path| self.files.contains(path))
    }
}

impl StateRead<'_> {
    /// What the quiet tip at `tree` finds of `run`, `look` having read what it owes. A comparison takes at most [`BATCHES`] batches a round, those with nodes that changed first.
    pub(crate) fn designs(
        &self,
        engine: &Engine,
        repository: &Repository,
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
        let design = at.at().design();
        let own = OwnDesign::of(design, run.deliverable);
        let finds = self.finds(engine, tree, &own)?;
        let mut asks = due(&run.before(repository, design, finds)?)?;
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

    /// Whether a finding is open on `own` at `tree` that a worker can take up: one that it may close, or one that a recheck closes once the design no longer holds it.
    fn finds(
        &self,
        engine: &Engine,
        tree: &Snapshot<'_>,
        own: &OwnDesign,
    ) -> Result<bool, CarryError> {
        let kinds = engine.row_kinds();
        let mut open = Rows::at(tree)?.rows;
        self.waiting().leave(&mut open, &kinds);
        let closes = |row: &Row| {
            open.worker_judges(&row.id(), &kinds)
                || kinds.kind_of(row).is_some_and(|kind| kind.rechecked)
        };
        Ok((open.iter()).any(|row| own.holds(row) && closes(row)))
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
    match batches.iter().find_map(Batch::design_work) {
        Some(DesignWork::Rework) => "Write the design again in",
        Some(DesignWork::Critique) => "Question the design in",
        Some(DesignWork::BuildOn) => "Build on the design in",
        Some(DesignWork::Compare) | None => "Compare the design with its code in",
    }
}

/// `after`, a design a worker wrote over that of `before` as `work` asks, with the ties it leaves, and why it is no such work: the rows of a node it took away go, and where the work follows the code, the code of each node it wrote, wrote a part of or `compared` carries what the node says now, so none of it starts work. Code behind a design that somebody built on is carried on, as after a person's edit.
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
    if !work.follows_code() {
        return Ok((after, Vec::new()));
    }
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
        DesignWork::Compare => unused_additions(was, after.design()?),
        DesignWork::Critique | DesignWork::BuildOn => Vec::new(),
    };
    Ok((after, refused))
}

/// Why `now` is no comparison's correction of the design `was`: it adds definitions that nothing `was` held uses, so they say nothing of what the design is about. Empty where it adds none.
///
/// A rule uses what it names and needs nobody to use it, and so does a part of a node that was there.
fn unused_additions(was: &Design, now: &Design) -> Vec<LayerWords> {
    // The added definition at the top of a file that `node` is or lies in; none for any other node.
    let added = |node: NodeKey| -> Option<NodeKey> {
        let mut part = now.node(node)?;
        while was.node(part.key).is_none() {
            let Some(parent) = part.parent else {
                return defines(part.kind).then_some(part.key);
            };
            part = now.node(parent)?;
        }
        None
    };
    let mut users: BTreeMap<NodeKey, BTreeSet<Option<NodeKey>>> = BTreeMap::new();
    for part in now.parts() {
        let Some(node) = part.as_node() else { continue };
        if let Some(of) = added(node.key) {
            let using = now.readers(node.key).map(&added);
            (users.entry(of).or_default()).extend(using.filter(|by| *by != Some(of)));
        }
    }
    let mut unused: BTreeSet<NodeKey> = users.keys().copied().collect();
    loop {
        let left = unused.len();
        // A definition is used once a node that is not an unused addition reads it.
        let kept = |by: &Option<NodeKey>| by.is_none_or(|by| !unused.contains(&by));
        let still: BTreeSet<NodeKey> = (unused.iter())
            .filter(|node| !users[*node].iter().any(kept))
            .copied()
            .collect();
        unused = still;
        if unused.len() == left {
            break;
        }
    }
    if unused.is_empty() {
        return Vec::new();
    }
    let names: Vec<String> = (unused.iter())
        .filter_map(|node| Some(format!("`{}`", now.node(*node)?.name())))
        .collect();
    vec![fair_base::said!(&format!(
        "Nothing that the design held before uses what you added: {}. Take it out. Where a caller of the code counts on what it says, say that in the node whose promise it is, or report a `finding` on that node.",
        names.join(", ")
    ))]
}

/// Whether a node of `kind` only gives a name to something, which says nothing by itself until another node uses it.
const fn defines(kind: PartKind) -> bool {
    matches!(
        kind,
        PartKind::Record
            | PartKind::Enum
            | PartKind::Type
            | PartKind::Unit
            | PartKind::Const
            | PartKind::Fn
    )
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
    /// The runs that do the design work of `layer` over HEAD, one for each deliverable whose design lies in `paths`, or for each with none named, and has such work to do; none where nothing lies there, or `layer` does no such work. A run that builds on a design with no finding to take up starts with a critique.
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
        let read = StateRead::new(&self.state);
        let at = engine.read(tree.at()?, read.found());
        let compared = at.at().compared().map_err(trees::unreadable)?;
        let whole = AskedBefore {
            finds: true,
            ..AskedBefore::default()
        };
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
                if lies && !batches(stage_at.as_ref(), &compared, &whole)?.is_empty() {
                    found.insert(deliverable);
                }
            }
        }
        let run = |deliverable| {
            let mut run = DesignRun::first(work, deliverable);
            if work == DesignWork::BuildOn {
                run.builds = BUILDS;
                let own = OwnDesign::of(at.at().design(), deliverable);
                if !read.finds(engine, &tree, &own)? {
                    run.work = DesignWork::Critique;
                }
            }
            Ok(run)
        };
        found.into_iter().map(run).collect()
    }
}
