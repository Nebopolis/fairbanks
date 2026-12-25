use std::collections::BTreeMap;
use std::str::FromStr;

use fair_base::{Digest, NodeKey, SavedText, SavedWord, ShortHash, Unparsed};
use fair_lang::LayerName;
use fair_layer::UnitKey;
use fair_layer::engine::{InUse, Revision, Stage, StageKey};
use fair_propagate::{TreeKey, Work, Works};
use fair_tiles::{Cut, Part, Tile};
use serde::{Deserialize, Serialize};

use crate::ScheduleError;
use crate::error::ScheduleFault;

/// A tile's key: its stage, and for a tile cut from a tree a digest of its parts' keys (`<deliverable>-<layer>-<hash>`); saved and sent as its text, which worker names show.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf, SavedWord)]
pub struct TileKey(#[parts(text)] Box<str>);

impl FromStr for TileKey {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<TileKey, Unparsed> {
        todo!()
    }
}

impl fair_base::Word for TileKey {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

impl TileKey {
    /// The key of the tile of `stage` that holds `parts`: its deliverable, its layer and eight hex digits of its parts' digest.
    fn of(stage: &StageKey, parts: &[TreeKey]) -> TileKey {
        todo!()
    }

    /// Whether `other` is a tile of this tile's stage: the same deliverable and layer.
    pub(crate) fn shares_stage(&self, other: &TileKey) -> bool {
        todo!()
    }
}

/// Shared representation of a tile parameterized over its stage (`StageKey` when saved on disk, `Stage` when live).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TileRecord<S> {
    key: TileKey,
    pub(crate) stage: S,
    tile: Tile<TreeKey>,
    units: Vec<UnitKey>,
    inherits: Option<TileKey>,
}

impl<S> TileRecord<S> {
    /// Converts the stage field via `f`, keeping all other fields unchanged.
    fn map_stage<T>(self, f: impl FnOnce(S) -> Option<T>) -> Option<TileRecord<T>> {
        todo!()
    }
}

/// One tile of one stage, cut within its deliverable's work or stated for work no cut placed: the tiling rule's tile, with its key, its live stage, the units below its parts, and the settled tile it goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanTile(TileRecord<Stage>);

impl Serialize for PlanTile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        todo!()
    }
}

/// One tile as a saved plan holds it on disk, before its stage key is resolved against the layers in use.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub(crate) struct SavedTile(pub(crate) TileRecord<StageKey>);

impl SavedTile {
    /// Resolves this saved tile's stage against `in_use`.
    pub(crate) fn into_plan(self, in_use: &InUse) -> Option<PlanTile> {
        todo!()
    }
}

impl PlanTile {
    /// The tile of `stage` that `cut` gives of `tree`, the stage's work as the plan sized it.
    fn cut(stage: &Stage, tree: &Part<TreeKey>, cut: Cut<'_, TreeKey, SettledTile>) -> PlanTile {
        todo!()
    }

    /// The tiles of `units` of `stage`, which a result's rows brought into being after the plan's cut, cut within the stage's room by the one tiling rule.
    pub(crate) fn born(
        stage: &Stage,
        work: Option<&Work>,
        measures: &Measures,
        units: &[UnitKey],
    ) -> Vec<PlanTile> {
        todo!()
    }

    /// The tile of a pass's batch over the part `part` of `stage`, which holds no unit.
    pub(crate) fn batch(stage: Stage, work: Option<&Work>, part: UnitKey) -> PlanTile {
        todo!()
    }

    /// Its key.
    #[must_use]
    pub fn key(&self) -> &TileKey {
        todo!()
    }

    /// Its deliverable and layer.
    #[must_use]
    pub fn stage(&self) -> &Stage {
        todo!()
    }

    /// The parts above the leaves it holds, by the keys their layer gives them, in order.
    pub fn parts(&self) -> impl Iterator<Item = &UnitKey> {
        todo!()
    }

    /// The units below its parts, in order.
    pub(crate) fn units(&self) -> &[UnitKey] {
        todo!()
    }

    /// The settled tile it goes on from, whose seat it keeps.
    pub(crate) fn inherits(&self) -> Option<&TileKey> {
        todo!()
    }
}

/// A tile as the last plan cut it, so the next cut keeps its parts and its seat; the carrying state saves it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettledTile {
    key: TileKey,
    stage: StageKey,
    tile: Tile<TreeKey>,
    measured: Vec<Measured>,
}

/// The next cut keeps a settled tile's parts.
impl AsRef<Tile<TreeKey>> for SettledTile {
    fn as_ref(&self) -> &Tile<TreeKey> {
        todo!()
    }
}

impl SettledTile {
    /// `tile` with the sizes of `measures` that `work` still holds of its units.
    pub(crate) fn of(tile: &PlanTile, measures: &Measures, work: &Work) -> SettledTile {
        todo!()
    }

    /// Its key.
    pub(crate) fn key(&self) -> &TileKey {
        todo!()
    }

    /// Its deliverable and layer, by key.
    pub(crate) fn stage(&self) -> &StageKey {
        todo!()
    }
}

/// The size a layer measured a unit at, while its inputs digest to `inputs`, which a settled tile keeps and saves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Measured {
    unit: UnitKey,
    inputs: Digest,
    size: usize,
}

impl Measured {
    /// Its size, while `work` gives its unit the inputs it was measured at: the one rule of how long a measured size holds.
    fn size_in(&self, work: &Work) -> Option<usize> {
        todo!()
    }
}

/// The sizes a plan's layers measured each stage's units at.
#[derive(Clone, Debug, Default)]
pub(crate) struct Measures(BTreeMap<Stage, BTreeMap<UnitKey, Measured>>);

impl Measures {
    /// The size of each unit of `works`: the size a tile of `settled` measured it at while it holds, else its layer's measure over `at`; a unit its layer leaves out keeps the size it states.
    ///
    /// # Errors
    /// A layer fails.
    pub(crate) fn of(
        at: &Revision<'_>,
        works: &Works,
        settled: &[SettledTile],
    ) -> Result<Measures, ScheduleError> {
        todo!()
    }

    /// The size measured of `unit` of `stage`.
    fn get(&self, stage: &Stage, unit: &UnitKey) -> Option<&Measured> {
        todo!()
    }

    /// The tree of `work`, `stage`'s, each leaf at the size measured of its unit while that holds.
    fn sized(&self, stage: &Stage, work: &Work) -> Part<TreeKey> {
        todo!()
    }
}

/// The tiles of one stage's work, sized by `measures`, keeping the parts and seats of `settled` by the one tiling rule.
pub(crate) fn cut(
    stage: &Stage,
    work: &Work,
    measures: &Measures,
    settled: &[SettledTile],
) -> Vec<PlanTile> {
    todo!()
}

#[cfg(test)]
mod tests {
    use fair_layer::engine::StageKey;
    use fair_propagate::TreeKey;

    use super::TileKey;

    /// A tile's key is the one a saved plan holds for the same parts.
    #[test]
    fn key_keeps_its_bytes() {
        todo!()
    }

    #[test]
    fn tile_key_validates_on_deserialize() {
        todo!()
    }
}
