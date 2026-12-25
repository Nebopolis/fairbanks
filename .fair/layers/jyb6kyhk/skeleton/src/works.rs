use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fair_base::{Files, NamedPath, NodeKey, RepoEntry, RepoPath};
use fair_layer::engine::{
    LayerInUse, OfDeliverable, Revision, Stage, StageKey, StatedUnit as _, UnitPaths,
};

use crate::{CarryRecord, LayerUnit, PropagateError, TreeKey, Work, WorkUnit};
use fair_lang::LayerName;
use fair_layer::UnitKey;
use fair_project::ProjectAt;

/// The units whose layer finds their output unrealized ([`Works::unrealized`]), each with the nodes it must newly write ([`fair_layer::Unrealized::to_write`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnrealizedUnits(BTreeMap<LayerUnit, usize>);

impl UnrealizedUnits {
    /// Takes `lacks`, what the layer of `at` finds its output lacks, beside the unshown nodes of `waits`: the unit owes work while it lacks more than those, and its count is what it must newly write.
    pub fn read(
        &mut self,
        at: LayerUnit,
        lacks: &fair_layer::Unrealized,
        waits: &BTreeSet<NodeKey>,
    ) {
        todo!()
    }

    /// Whether `at` owes work whatever the record says.
    #[must_use]
    pub fn contains(&self, at: &LayerUnit) -> bool {
        todo!()
    }

    /// The nodes `at` must newly write: none where it owes nothing.
    #[must_use]
    pub fn to_write(&self, at: &LayerUnit) -> usize {
        todo!()
    }
}

/// Each stage's work over one project: each layer's over each deliverable of its kind the design declares, as [`Works::of`] reads them. Each stage's work is shared, so a copy copies none, and a move of one stage's copies that stage's alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Works {
    stages: BTreeMap<StageKey, (Stage, Arc<Work>)>,
    entries: BTreeMap<NodeKey, RepoEntry>,
}

impl Works {
    /// The work of each stage of `revision` whose layer `only` keeps.
    ///
    /// # Errors
    /// A layer fails.
    pub fn of(
        revision: &Revision<'_>,
        only: &dyn Fn(&LayerInUse) -> bool,
    ) -> Result<Works, PropagateError> {
        todo!()
    }

    /// The works of a set of stages.
    fn from_stages(works: BTreeMap<Stage, Work>, entries: BTreeMap<NodeKey, RepoEntry>) -> Works {
        todo!()
    }

    /// The work of `stage`.
    #[must_use]
    pub fn get(&self, stage: &Stage) -> Option<&Work> {
        todo!()
    }

    /// The live stage held for `key`.
    #[must_use]
    pub fn stage_of(&self, key: &StageKey) -> Option<&Stage> {
        todo!()
    }

    /// The work of `stage`, to move what its units read; a work another copy shares is copied first.
    pub fn get_mut(&mut self, stage: &Stage) -> Option<&mut Work> {
        todo!()
    }

    /// Holds `work` as the work of `stage`, as a pass's batch adds its stage's.
    pub fn insert(&mut self, stage: Stage, work: Work) {
        todo!()
    }

    /// Reaches each stage's units, beside the nodes they read, by those they read in `was`, the works over the table an edit began from, by [`Work::read_before`].
    pub fn read_before(&mut self, was: &Works) {
        todo!()
    }

    /// The unit `unit` names.
    #[must_use]
    pub fn unit(&self, unit: &LayerUnit) -> Option<&WorkUnit> {
        todo!()
    }

    /// The digest of what the unit `unit` names derives from, by its work's one rule.
    #[must_use]
    pub fn inputs(&self, unit: &LayerUnit) -> Option<fair_base::Digest> {
        todo!()
    }

    /// Each stage's work.
    pub fn iter(&self) -> impl Iterator<Item = (&Stage, &Work)> {
        todo!()
    }

    /// Each unit of every stage, with the stage it is of.
    fn units(&self) -> impl Iterator<Item = (&Stage, LayerUnit, &WorkUnit)> {
        todo!()
    }

    /// The units whose record differs from their work.
    #[must_use]
    pub fn stale_units(&self, record: &CarryRecord) -> BTreeSet<LayerUnit> {
        todo!()
    }

    /// The units that owe work: those whose record differs from their work, and `unrealized`, those their layer finds unrealized at the revision these works were read at ([`Works::unrealized`]), whatever the record says. The one answer of owed work.
    #[must_use]
    pub fn owed(&self, record: &CarryRecord, unrealized: &UnrealizedUnits) -> BTreeSet<LayerUnit> {
        todo!()
    }

    /// The units whose layer finds their output unrealized over `revision`, the revision these works were read at ([`fair_layer::Layer::unrealized`]), whatever the record says of them, beside the unshown nodes of `waits`, which wait on a person's agreement, each with the nodes it must newly write.
    ///
    /// # Errors
    /// A layer fails.
    pub fn unrealized(
        &self,
        revision: &Revision<'_>,
        waits: &BTreeSet<NodeKey>,
    ) -> Result<UnrealizedUnits, PropagateError> {
        todo!()
    }

    /// Each unit the record holds at other inputs than its work's that `stale_before` does not hold, with its inputs now: the units a change moved off their record that were carried before it.
    #[must_use]
    pub fn moved_off(
        &self,
        record: &CarryRecord,
        stale_before: &BTreeSet<LayerUnit>,
    ) -> Vec<((Stage, UnitKey), fair_base::Digest)> {
        todo!()
    }

    /// Each unit whose inputs differ from those in `was`, with those, none where it is new, then its inputs here.
    pub fn moved_since(
        &self,
        was: &Works,
    ) -> impl Iterator<Item = (LayerUnit, Option<fair_base::Digest>, fair_base::Digest)> {
        todo!()
    }

    /// The nodes `unit` derives from otherwise here, at `at`, than in `was`, at `was_at`, each it derives from where it is new; none where anything else of what it derives from differs.
    #[must_use]
    pub fn rereads(
        &self,
        unit: &LayerUnit,
        at: &ProjectAt<'_>,
        (was, was_at): (&Works, &ProjectAt<'_>),
    ) -> Option<BTreeSet<NodeKey>> {
        todo!()
    }

    /// Each unit the record holds at the inputs `derived` gives it, or does not hold where `derived` gives none, and each it holds at those it would have at `at` had each node of `was` the digest it gives there, with its inputs now: the units carried from what those were, and current but for them.
    #[must_use]
    pub fn moved_by(
        &self,
        record: &CarryRecord,
        at: &ProjectAt<'_>,
        was: &BTreeMap<NodeKey, fair_base::Digest>,
        derived: &BTreeMap<LayerUnit, Option<fair_base::Digest>>,
    ) -> Vec<((Stage, UnitKey), fair_base::Digest)> {
        todo!()
    }

    /// The units whose outputs the tree already holds and no carry reached, which an import adopts: those of each part below a tree's top that no carry reached, while a file lies where the unit says its content is found; those with a new file the record does not hold; and those that list a file the tree lacks. None of `unrealized`, the units their layer finds unrealized ([`Works::unrealized`]): a layer answers that of what a unit finds where it has written nothing yet, so an import of such a unit would leave it lacking, and it owes a carry ([`Works::owed`]).
    ///
    /// # Errors
    /// A listing of `present` does not read.
    pub fn adopted(
        &self,
        record: &CarryRecord,
        present: &dyn Files,
        unrealized: &UnrealizedUnits,
    ) -> Result<BTreeSet<LayerUnit>, PropagateError> {
        todo!()
    }

    /// The outputs of `units`, as a person reads what they write.
    #[must_use]
    pub fn outputs_of(&self, units: &BTreeSet<LayerUnit>) -> Vec<RepoEntry> {
        todo!()
    }

    /// The forward-carry extra grants of `units`, sorted and deduplicated.
    #[must_use]
    pub fn extra_grants_of(&self, units: &BTreeSet<LayerUnit>) -> Vec<RepoEntry> {
        todo!()
    }

    /// What belongs to the deliverable `deliverable`: every unit of each stage over it, whatever its layer, so a deliverable nested in another's folder keeps its own paths.
    #[must_use]
    pub fn paths_of(&self, deliverable: NodeKey) -> UnitPaths<'_, OfDeliverable> {
        todo!()
    }

    /// The units that write `path`, each with its live stage.
    #[must_use]
    pub fn writers(&self, path: &RepoPath) -> Vec<(&Stage, &UnitKey)> {
        todo!()
    }

    /// The units whose `extra_grants` cover `path`, each with its live stage.
    #[must_use]
    pub fn granters(&self, path: &RepoPath) -> Vec<(&Stage, &UnitKey)> {
        todo!()
    }

    /// The units the paths `paths` name, with the units upstream of them, forcing those of `named`: with no path, every unit of `named` takes the place of those with an output there, and with no layer named, the run forces the units its paths name. When `named` explicitly requests a layer, its `extra_grants` match alongside `outputs`.
    ///
    /// # Errors
    /// A path no unit writes, or a layer the scope holds no unit of.
    pub fn scope(&self, paths: &[NamedPath], named: &[LayerName]) -> Result<Scope, Unscoped> {
        todo!()
    }

    /// `units` and every unit upstream of them in their deliverable, directly or through others: each unit they wait on, which a stage's read holds to an upstream layer.
    #[must_use]
    pub fn upstream(&self, units: BTreeSet<LayerUnit>) -> BTreeSet<LayerUnit> {
        todo!()
    }
}

/// Each unit of `work` with its group, the part below the tree's top that holds it (the unit itself when it sits directly below the root), and the groups a carry reached: those where the record holds a part of one of its units, or an output under where one of them is found.
fn groups(
    stage: &Stage,
    work: &Work,
    record: &CarryRecord,
) -> (BTreeMap<UnitKey, TreeKey>, BTreeSet<TreeKey>) {
    todo!()
}

/// Whether `files` holds a file `output` covers.
fn holds(files: &dyn Files, output: &RepoEntry) -> Result<bool, PropagateError> {
    todo!()
}

/// The units a run scoped to some outputs reaches, and those it writes again though current.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    /// The units that write the named outputs and the upstream units they wait on.
    pub units: BTreeSet<LayerUnit>,
    /// The units written again though current.
    pub forced: BTreeSet<LayerUnit>,
}

/// Why a run has no scope.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unscoped {
    /// The named paths no layer writes.
    Unwritten(Vec<NamedPath>),
    /// The named layers have no unit in the scope, named by paths or not.
    NoUnit {
        /// The layers.
        layers: Vec<LayerName>,
        /// The scope was named by paths.
        by_paths: bool,
    },
}

/// The words a run's refusal says.
impl std::fmt::Display for Unscoped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// What a change's hand edits reach: the outputs edited, and the units a layer placed an edit in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edited {
    /// The outputs.
    pub paths: BTreeSet<RepoPath>,
    /// The units.
    pub units: BTreeSet<LayerUnit>,
}
