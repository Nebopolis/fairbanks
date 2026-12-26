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
        if lacks.owes_beside(waits) {
            self.0.insert(at, lacks.to_write(waits));
        } else {
            self.0.remove(&at);
        }
    }

    /// Whether `at` owes work whatever the record says.
    #[must_use]
    pub fn contains(&self, at: &LayerUnit) -> bool {
        self.0.contains_key(at)
    }

    /// The nodes `at` must newly write: none where it owes nothing.
    #[must_use]
    pub fn to_write(&self, at: &LayerUnit) -> usize {
        self.0.get(at).copied().unwrap_or(0)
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
        let mut works = BTreeMap::new();
        let mut entries = BTreeMap::new();
        let deliverables = revision.at().design().deliverables();
        for stage_at in revision.stages() {
            if only(stage_at.layer()) {
                let stage = stage_at.stage().clone();
                if let Some(deliverable) = deliverables.get(&stage.deliverable) {
                    entries.insert(stage.deliverable, deliverable.entry());
                }
                let work = Work::of(revision.at(), stage_at.as_ref())?;
                works.insert(stage, work);
            }
        }
        Ok(Works::from_stages(works, entries))
    }

    /// The works of a set of stages.
    fn from_stages(works: BTreeMap<Stage, Work>, entries: BTreeMap<NodeKey, RepoEntry>) -> Works {
        Works {
            stages: (works.into_iter())
                .map(|(stage, work)| (stage.key(), (stage, Arc::new(work))))
                .collect(),
            entries,
        }
    }

    /// The work of `stage`.
    #[must_use]
    pub fn get(&self, stage: &Stage) -> Option<&Work> {
        self.stages.get(&stage.key()).map(|(_, work)| work.as_ref())
    }

    /// The live stage held for `key`.
    #[must_use]
    pub fn stage_of(&self, key: &StageKey) -> Option<&Stage> {
        self.stages.get(key).map(|(stage, _)| stage)
    }

    /// The work of `stage`, to move what its units read; a work another copy shares is copied first.
    pub fn get_mut(&mut self, stage: &Stage) -> Option<&mut Work> {
        self.stages
            .get_mut(&stage.key())
            .map(|(_, work)| Arc::make_mut(work))
    }

    /// Holds `work` as the work of `stage`, as a pass's batch adds its stage's.
    pub fn insert(&mut self, stage: Stage, work: Work) {
        self.stages.insert(stage.key(), (stage, Arc::new(work)));
    }

    /// Reaches each stage's units, beside the nodes they read, by those they read in `was`, the works over the table an edit began from, by [`Work::read_before`].
    pub fn read_before(&mut self, was: &Works) {
        for (stage, work) in self.stages.values_mut() {
            if let Some(before) = was.get(stage) {
                Arc::make_mut(work).read_before(before);
            }
        }
    }

    /// The unit `unit` names.
    #[must_use]
    pub fn unit(&self, unit: &LayerUnit) -> Option<&WorkUnit> {
        self.stages.get(&unit.stage)?.1.units().get(&unit.unit)
    }

    /// The digest of what the unit `unit` names derives from, by its work's one rule.
    #[must_use]
    pub fn inputs(&self, unit: &LayerUnit) -> Option<fair_base::Digest> {
        self.stages.get(&unit.stage)?.1.inputs(&unit.unit)
    }

    /// Each stage's work.
    pub fn iter(&self) -> impl Iterator<Item = (&Stage, &Work)> {
        self.stages.values().map(|(stage, work)| (stage, &**work))
    }

    /// Each unit of every stage, with the stage it is of.
    fn units(&self) -> impl Iterator<Item = (&Stage, LayerUnit, &WorkUnit)> {
        self.stages.iter().flat_map(|(key, (stage, work))| {
            (work.units().iter()).map(move |(unit, of)| {
                let at = LayerUnit {
                    stage: key.clone(),
                    unit: unit.clone(),
                };
                (stage, at, of)
            })
        })
    }

    /// The units whose record differs from their work.
    #[must_use]
    pub fn stale_units(&self, record: &CarryRecord) -> BTreeSet<LayerUnit> {
        (self.units())
            .filter(|(_, at, _)| record.part(at) != self.inputs(at))
            .map(|(_, at, _)| at)
            .collect()
    }

    /// The units that owe work: those whose record differs from their work, and `unrealized`, those their layer finds unrealized at the revision these works were read at ([`Works::unrealized`]), whatever the record says. The one answer of owed work.
    #[must_use]
    pub fn owed(&self, record: &CarryRecord, unrealized: &UnrealizedUnits) -> BTreeSet<LayerUnit> {
        let mut owed = self.stale_units(record);
        owed.extend(unrealized.0.keys().cloned());
        owed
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
        let mut unrealized = UnrealizedUnits::default();
        for (key, (stage, work)) in &self.stages {
            let Some(at) = revision.stage(stage) else {
                continue;
            };
            for unit in work.units().keys() {
                let lacks = (at.unrealized(unit)).map_err(|error| {
                    PropagateError(crate::PropagateFailed::Layer(
                        stage.layer.name().clone(),
                        error,
                    ))
                })?;
                let at = LayerUnit {
                    stage: key.clone(),
                    unit: unit.clone(),
                };
                unrealized.read(at, &lacks, waits);
            }
        }
        Ok(unrealized)
    }

    /// Each unit the record holds at other inputs than its work's that `stale_before` does not hold, with its inputs now: the units a change moved off their record that were carried before it.
    #[must_use]
    pub fn moved_off(
        &self,
        record: &CarryRecord,
        stale_before: &BTreeSet<LayerUnit>,
    ) -> Vec<((Stage, UnitKey), fair_base::Digest)> {
        (self.off_record(record, stale_before))
            .filter(|((stage, unit), _)| {
                (record.part(&LayerUnit::of(stage, unit.clone()))).is_some()
            })
            .collect()
    }

    /// Those of [`Works::moved_off`], and each unit the record does not hold that `stale_before` does not either: one that the change made.
    pub fn off_record(
        &self,
        record: &CarryRecord,
        stale_before: &BTreeSet<LayerUnit>,
    ) -> impl Iterator<Item = ((Stage, UnitKey), fair_base::Digest)> {
        (self.units())
            .filter(|(_, at, _)| !stale_before.contains(at))
            .filter_map(|(stage, at, _)| {
                let now = self.inputs(&at)?;
                (record.part(&at) != Some(now)).then(|| ((stage.clone(), at.unit), now))
            })
    }

    /// Each unit whose inputs differ from those in `was`, with those, none where it is new, then its inputs here.
    pub fn moved_since(
        &self,
        was: &Works,
    ) -> impl Iterator<Item = (LayerUnit, Option<fair_base::Digest>, fair_base::Digest)> {
        self.units().filter_map(|(_, unit, _)| {
            let (before, now) = (was.inputs(&unit), self.inputs(&unit)?);
            (before != Some(now)).then_some((unit, before, now))
        })
    }

    /// The nodes `unit` derives from otherwise here, at `at`, than in `was`, at `was_at`, each it derives from where it is new; none where anything else of what it derives from differs.
    #[must_use]
    pub fn rereads(
        &self,
        unit: &LayerUnit,
        at: &ProjectAt<'_>,
        (was, was_at): (&Works, &ProjectAt<'_>),
    ) -> Option<BTreeSet<NodeKey>> {
        let rows = self.stages.get(&unit.stage)?.1.rows();
        (self.unit(unit)?).rereads(rows, at, was.unit(unit).map(|was| (was, was_at)))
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
        (self.stages.values())
            .flat_map(|(stage, work)| work.units().iter().map(move |unit| (stage, work, unit)))
            .filter_map(|(stage, work, (key, unit))| {
                let of = LayerUnit::of(stage, key.clone());
                let (carried, now) = (record.part(&of), work.inputs(key)?);
                (carried != Some(now)
                    && (derived.get(&of) == Some(&carried)
                        || carried.is_some_and(|carried| {
                            carried == unit.inputs_of(work.rows(), at, was)
                        })))
                .then(|| ((stage.clone(), key.clone()), now))
            })
            .collect()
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
        let mut adopted = BTreeSet::new();
        for (stage, work) in self.stages.values() {
            let (top, reached) = groups(stage, work, record);
            for (key, unit) in work.units() {
                if unrealized.contains(&LayerUnit::of(stage, key.clone())) {
                    continue;
                }
                let unit = unit.stated();
                let new =
                    (unit.new_files().iter()).any(|path| !record.outputs().contains_key(path));
                let unreached = !top.get(key).is_some_and(|group| reached.contains(group));
                if new
                    || !unit.gone().is_empty()
                    || (unreached && lies_found(unit.found(), present)?)
                {
                    adopted.insert(LayerUnit::of(stage, key.clone()));
                }
            }
        }
        Ok(adopted)
    }

    /// Whether the content of the unit `at` stood before a carry of it: `record` holds that one reached it, or a file of `present` lies where the unit says its content is found.
    ///
    /// # Errors
    /// A listing of `present` does not read.
    pub fn stood(
        &self,
        at: &LayerUnit,
        record: &CarryRecord,
        present: &dyn Files,
    ) -> Result<bool, PropagateError> {
        if record.part(at).is_some() {
            return Ok(true);
        }
        match self.unit(at) {
            Some(unit) => lies_found(unit.stated().found(), present),
            None => Ok(false),
        }
    }

    /// The outputs of `units`, as a person reads what they write.
    #[must_use]
    pub fn outputs_of(&self, units: &BTreeSet<LayerUnit>) -> Vec<RepoEntry> {
        let mut outputs: Vec<RepoEntry> = (units.iter())
            .filter_map(|at| self.unit(at))
            .flat_map(|unit| unit.stated().outputs().iter().cloned())
            .collect();
        outputs.sort();
        outputs.dedup();
        outputs
    }

    /// The forward-carry extra grants of `units`, sorted and deduplicated.
    #[must_use]
    pub fn extra_grants_of(&self, units: &BTreeSet<LayerUnit>) -> Vec<RepoEntry> {
        let mut grants: Vec<RepoEntry> = (units.iter())
            .filter_map(|at| self.unit(at))
            .flat_map(|unit| unit.stated().extra_grants().iter().cloned())
            .collect();
        grants.sort();
        grants.dedup();
        grants
    }

    /// What belongs to the deliverable `deliverable`: every unit of each stage over it, whatever its layer, so a deliverable nested in another's folder keeps its own paths.
    #[must_use]
    pub fn paths_of(&self, deliverable: NodeKey) -> UnitPaths<'_, OfDeliverable> {
        UnitPaths::of_deliverable(
            (self.stages.values())
                .filter(move |(stage, _)| stage.deliverable == deliverable)
                .flat_map(|(_, work)| work.units().values().map(WorkUnit::stated)),
        )
    }

    /// The units that write `path`, each with its live stage.
    #[must_use]
    pub fn writers(&self, path: &RepoPath) -> Vec<(&Stage, &UnitKey)> {
        (self.stages.values())
            .flat_map(|(stage, work)| {
                (work.units().iter())
                    .filter(move |(_, unit)| unit.writes(path))
                    .map(move |(unit, _)| (stage, unit))
            })
            .collect()
    }

    /// The units whose `extra_grants` cover `path`, each with its live stage.
    #[must_use]
    pub fn granters(&self, path: &RepoPath) -> Vec<(&Stage, &UnitKey)> {
        (self.stages.values())
            .flat_map(|(stage, work)| {
                (work.units().iter())
                    .filter(move |(_, unit)| {
                        unit.stated()
                            .extra_grants()
                            .iter()
                            .any(|grant| grant.covers(path))
                    })
                    .map(move |(unit, _)| (stage, unit))
            })
            .collect()
    }

    /// The units the paths `paths` name, with the units upstream of them, forcing those of `named`: with no path, every unit of `named` takes the place of those with an output there, and with no layer named, the run forces the units its paths name. When `named` explicitly requests a layer, its `extra_grants` match alongside `outputs`.
    ///
    /// # Errors
    /// A path no unit writes, or a layer the scope holds no unit of.
    pub fn scope(&self, paths: &[NamedPath], named: &[LayerName]) -> Result<Scope, Unscoped> {
        let mut targets: BTreeSet<LayerUnit> = if paths.is_empty() {
            (self.units())
                .filter(|(_, at, _)| named.contains(&at.stage.layer))
                .map(|(_, at, _)| at)
                .collect()
        } else {
            BTreeSet::new()
        };
        let mut unwritten = Vec::new();
        for path in paths {
            let written: Vec<LayerUnit> = (self.units())
                .filter(|(stage, at, unit)| {
                    if unit.stated().outputs().is_empty() {
                        // Zero-output stages (such as `module_map`, which writes ties rows rather than source files) match when `path` covers their deliverable's shipping path.
                        self.entries
                            .get(&stage.deliverable)
                            .is_some_and(|entry| match entry {
                                RepoEntry::File(file) => path.covers(file),
                                RepoEntry::Dir(dir) => path.covers_dir(dir),
                            })
                    } else {
                        let matches_output =
                            (unit.stated().outputs().iter()).any(|output| path.names(output));
                        let stage_outputs_match =
                            self.stages.get(&stage.key()).is_some_and(|(_, work)| {
                                work.units()
                                    .values()
                                    .any(|u| u.stated().outputs().iter().any(|o| path.names(o)))
                            });
                        let matches_grant = !stage_outputs_match
                            && named.contains(&at.stage.layer)
                            && (unit.stated().extra_grants().iter()).any(|grant| path.names(grant));
                        matches_output || matches_grant
                    }
                })
                .map(|(_, at, _)| at)
                .collect();
            if written.is_empty() {
                unwritten.push(path.clone());
            }
            targets.extend(written);
        }
        if !unwritten.is_empty() {
            return Err(Unscoped::Unwritten(unwritten));
        }
        let units = self.upstream(targets.clone());
        let forced: BTreeSet<LayerUnit> = if named.is_empty() {
            targets
        } else {
            (units.iter())
                .filter(|at| named.contains(&at.stage.layer))
                .cloned()
                .collect()
        };
        let missing: Vec<LayerName> = (named.iter())
            .filter(|layer| !forced.iter().any(|at| at.stage.layer == **layer))
            .cloned()
            .collect();
        if !missing.is_empty() {
            return Err(Unscoped::NoUnit {
                layers: missing,
                by_paths: !paths.is_empty(),
            });
        }
        Ok(Scope { units, forced })
    }

    /// `units` and every unit upstream of them in their deliverable, directly or through others: each unit they wait on, which a stage's read holds to an upstream layer.
    #[must_use]
    pub fn upstream(&self, units: BTreeSet<LayerUnit>) -> BTreeSet<LayerUnit> {
        let mut next: Vec<LayerUnit> = units.iter().cloned().collect();
        let mut out = units;
        while let Some(at) = next.pop() {
            let Some(unit) = self.unit(&at) else {
                continue;
            };
            for (layer, key) in unit.stated().waits_on() {
                let waited = LayerUnit {
                    stage: StageKey {
                        deliverable: at.stage.deliverable,
                        layer: layer.clone(),
                    },
                    unit: key.clone(),
                };
                if self.unit(&waited).is_some() && out.insert(waited.clone()) {
                    next.push(waited);
                }
            }
        }
        out
    }
}

/// Each unit of `work` with its group, the part below the tree's top that holds it (the unit itself when it sits directly below the root), and the groups a carry reached: those where the record holds a part of one of its units, or an output under where one of them is found.
fn groups(
    stage: &Stage,
    work: &Work,
    record: &CarryRecord,
) -> (BTreeMap<UnitKey, TreeKey>, BTreeSet<TreeKey>) {
    let root = work.tree().root();
    let top: BTreeMap<UnitKey, TreeKey> = (work.tree().tops())
        .filter_map(|(key, top)| {
            let unit = key.as_unit()?.clone();
            let group = if top == root.key() {
                key.clone()
            } else {
                top.clone()
            };
            Some((unit, group))
        })
        .collect();
    let outputs: BTreeSet<RepoPath> = record.outputs().keys().cloned().collect();
    let reached = (work.units().iter())
        .filter(|(key, unit)| {
            let at = LayerUnit::of(stage, (*key).clone());
            record.part(&at).is_some()
                || (unit.stated().found().iter()).any(|found| found.covers_any(&outputs))
        })
        .filter_map(|(key, _)| top.get(key).cloned())
        .collect();
    (top, reached)
}

/// Whether `files` holds one of the outputs `found`, where a unit says its content is found.
fn lies_found(found: &[RepoEntry], files: &dyn Files) -> Result<bool, PropagateError> {
    for output in found {
        if holds(files, output)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `files` holds a file `output` covers.
fn holds(files: &dyn Files, output: &RepoEntry) -> Result<bool, PropagateError> {
    Ok(output
        .held_in(files)
        .map_err(fair_project::ProjectError::from)?)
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
        let list = |names: Vec<String>| names.join(", ");
        match self {
            Unscoped::Unwritten(paths) => write!(
                f,
                "no layer writes {}",
                list(paths.iter().map(ToString::to_string).collect())
            ),
            Unscoped::NoUnit { layers, by_paths } => {
                let missing = list(layers.iter().map(ToString::to_string).collect());
                if *by_paths {
                    write!(
                        f,
                        "no unit of {missing} writes those paths or what they wait on"
                    )
                } else {
                    write!(f, "the project has no unit of {missing}")
                }
            }
        }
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
