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
        let refused = || Unparsed::new("tile's key", text);
        let (deliverable, rest) = text.split_once('-').ok_or_else(refused)?;
        let (layer, hash) = rest.rsplit_once('-').ok_or_else(refused)?;
        let _: NodeKey = deliverable.parse().map_err(|_| refused())?;
        let _: LayerName = layer.parse().map_err(|_| refused())?;
        let _: ShortHash = hash.parse().map_err(|_| refused())?;
        Ok(TileKey(text.into()))
    }
}

impl fair_base::Word for TileKey {
    fn word(&self) -> impl std::fmt::Display + '_ {
        &*self.0
    }
}

impl TileKey {
    /// The key of the tile of `stage` that holds `parts`: its deliverable, its layer and eight hex digits of its parts' digest.
    fn of(stage: &StageKey, parts: &[TreeKey]) -> TileKey {
        let mut text = SavedText::new();
        for (at, part) in parts.iter().enumerate() {
            if at > 0 {
                text.fixed("\n");
            }
            part.spell(&mut text);
        }
        let digest = Digest::of_saved(&text);
        let mut key = SavedText::new();
        (key.add(&stage.deliverable).fixed("-"))
            .add(&stage.layer)
            .fixed("-")
            .add(&ShortHash::top(digest));
        TileKey(fair_base::Word::word(&key).to_string().into())
    }

    /// Whether `other` is a tile of this tile's stage: the same deliverable and layer.
    pub(crate) fn shares_stage(&self, other: &TileKey) -> bool {
        let stage = |key: &TileKey| key.0.rsplit_once('-').map(|(stage, _)| stage.to_owned());
        stage(self) == stage(other)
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
        Some(TileRecord {
            key: self.key,
            stage: f(self.stage)?,
            tile: self.tile,
            units: self.units,
            inherits: self.inherits,
        })
    }
}

/// One tile of one stage, cut within its deliverable's work or stated for work no cut placed: the tiling rule's tile, with its key, its live stage, the units below its parts, and the settled tile it goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanTile(TileRecord<Stage>);

impl Serialize for PlanTile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let saved = TileRecord {
            key: self.0.key.clone(),
            stage: self.0.stage.key(),
            tile: self.0.tile.clone(),
            units: self.0.units.clone(),
            inherits: self.0.inherits.clone(),
        };
        saved.serialize(serializer)
    }
}

/// One tile as a saved plan holds it on disk, before its stage key is resolved against the layers in use.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub(crate) struct SavedTile(pub(crate) TileRecord<StageKey>);

impl SavedTile {
    /// Resolves this saved tile's stage against `in_use`.
    pub(crate) fn into_plan(self, in_use: &InUse) -> Option<PlanTile> {
        self.0
            .map_stage(|stage| in_use.resolve(&stage))
            .map(PlanTile)
    }
}

impl PlanTile {
    /// The tile of `stage` that `cut` gives of `tree`, the stage's work as the plan sized it.
    fn cut(stage: &Stage, tree: &Part<TreeKey>, cut: Cut<'_, TreeKey, SettledTile>) -> PlanTile {
        let (tile, goes_on) = cut.into_parts();
        let units = (tree.leaves(tile.parts()).iter())
            .filter_map(TreeKey::as_unit)
            .cloned()
            .collect();
        PlanTile(TileRecord {
            key: TileKey::of(&stage.key(), tile.parts()),
            stage: stage.clone(),
            tile,
            units,
            inherits: goes_on.map(|settled| settled.key.clone()),
        })
    }

    /// The tiles of `units` of `stage`, which a result's rows brought into being after the plan's cut, cut within the stage's room by the one tiling rule.
    pub(crate) fn born(
        stage: &Stage,
        work: Option<&Work>,
        measures: &Measures,
        units: &[UnitKey],
    ) -> Vec<PlanTile> {
        let stage_key = stage.key();
        let keys: Vec<TreeKey> = units.iter().cloned().map(TreeKey::Unit).collect();
        let (tree, room) = match work {
            Some(work) => (measures.sized(stage, work), work.room()),
            None => (
                Part::node(
                    TreeKey::Top(stage_key.clone()),
                    keys.iter().cloned().map(|key| Part::leaf(key, 1)).collect(),
                ),
                usize::MAX,
            ),
        };
        tree.born(room, &keys)
            .into_iter()
            .map(|tile| {
                let units = (tile.parts().iter())
                    .filter_map(TreeKey::as_unit)
                    .cloned()
                    .collect();
                PlanTile(TileRecord {
                    key: TileKey::of(&stage_key, tile.parts()),
                    stage: stage.clone(),
                    tile,
                    units,
                    inherits: None,
                })
            })
            .collect()
    }

    /// The tile of a pass's batch over the part `part` of `stage`, which holds no unit.
    pub(crate) fn batch(stage: Stage, work: Option<&Work>, part: UnitKey) -> PlanTile {
        let stage_key = stage.key();
        let key = TreeKey::Part(part);
        let tile = match work {
            Some(work) => work.tree().batch(key),
            None => Part::node(TreeKey::Top(stage_key.clone()), Vec::new()).batch(key),
        };
        PlanTile(TileRecord {
            key: TileKey::of(&stage_key, tile.parts()),
            tile,
            stage,
            units: Vec::new(),
            inherits: None,
        })
    }

    /// Its key.
    #[must_use]
    pub fn key(&self) -> &TileKey {
        &self.0.key
    }

    /// Its deliverable and layer.
    #[must_use]
    pub fn stage(&self) -> &Stage {
        &self.0.stage
    }

    /// The parts above the leaves it holds, by the keys their layer gives them, in order.
    pub fn parts(&self) -> impl Iterator<Item = &UnitKey> {
        self.0.tile.parts().iter().filter_map(TreeKey::as_part)
    }

    /// The units below its parts, in order.
    pub(crate) fn units(&self) -> &[UnitKey] {
        &self.0.units
    }

    /// The settled tile it goes on from, whose seat it keeps.
    pub(crate) fn inherits(&self) -> Option<&TileKey> {
        self.0.inherits.as_ref()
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
        &self.tile
    }
}

impl SettledTile {
    /// `tile` with the sizes of `measures` that `work` still holds of its units.
    pub(crate) fn of(tile: &PlanTile, measures: &Measures, work: &Work) -> SettledTile {
        let sizes = (tile.0.units.iter())
            .filter_map(|unit| measures.get(&tile.0.stage, unit))
            .filter(|kept| kept.size_in(work).is_some())
            .cloned()
            .collect();
        SettledTile {
            key: tile.0.key.clone(),
            stage: tile.0.stage.key(),
            tile: tile.0.tile.clone(),
            measured: sizes,
        }
    }

    /// Its key.
    pub(crate) fn key(&self) -> &TileKey {
        &self.key
    }

    /// Its deliverable and layer, by key.
    pub(crate) fn stage(&self) -> &StageKey {
        &self.stage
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
        (work.inputs(&self.unit) == Some(self.inputs)).then_some(self.size)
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
        let mut out = BTreeMap::new();
        for (stage, work) in works.iter() {
            let stage_key = stage.key();
            let mut sizes: BTreeMap<UnitKey, Measured> = (settled.iter())
                .filter(|tile| tile.stage == stage_key)
                .flat_map(|tile| &tile.measured)
                .filter(|kept| kept.size_in(work).is_some())
                .map(|kept| (kept.unit.clone(), kept.clone()))
                .collect();
            let left: Vec<UnitKey> = (work.units().keys())
                .filter(|unit| !sizes.contains_key(*unit))
                .cloned()
                .collect();
            if !left.is_empty()
                && let Some(stage_at) = at.stage(stage)
            {
                let failed =
                    |error| ScheduleError(ScheduleFault::Layer(stage.layer.name().clone(), error));
                for (unit, size) in stage_at.measure(&left).map_err(failed)? {
                    if let Some(inputs) = work.inputs(&unit) {
                        let measured = Measured {
                            unit: unit.clone(),
                            inputs,
                            size: size.max(1),
                        };
                        sizes.insert(unit, measured);
                    }
                }
            }
            out.insert(stage.clone(), sizes);
        }
        Ok(Measures(out))
    }

    /// The size measured of `unit` of `stage`.
    fn get(&self, stage: &Stage, unit: &UnitKey) -> Option<&Measured> {
        self.0.get(stage)?.get(unit)
    }

    /// The tree of `work`, `stage`'s, each leaf at the size measured of its unit while that holds.
    fn sized(&self, stage: &Stage, work: &Work) -> Part<TreeKey> {
        work.tree().sized(&|key| {
            let measured = self.get(stage, key.as_unit()?)?;
            measured.size_in(work)
        })
    }
}

/// The tiles of one stage's work, sized by `measures`, keeping the parts and seats of `settled` by the one tiling rule.
pub(crate) fn cut(
    stage: &Stage,
    work: &Work,
    measures: &Measures,
    settled: &[SettledTile],
) -> Vec<PlanTile> {
    let stage_key = stage.key();
    let tree = measures.sized(stage, work);
    let settled = settled.iter().filter(|tile| tile.stage == stage_key);
    (tree.cut(work.room(), settled).into_iter())
        .map(|cut| PlanTile::cut(stage, &tree, cut))
        .collect()
}

#[cfg(test)]
mod tests {
    use fair_layer::engine::StageKey;
    use fair_propagate::TreeKey;

    use super::TileKey;

    /// A tile's key is the one a saved plan holds for the same parts.
    #[test]
    fn key_keeps_its_bytes() {
        let stage: StageKey = "3k9m2x7q/code".parse().unwrap();
        let parts = [
            TreeKey::Top(stage.clone()),
            TreeKey::Part("src".parse().unwrap()),
            TreeKey::Unit("src/lib.rs".parse().unwrap()),
        ];
        // FNV-1a of "top 3k9m2x7q/code\npart src\nunit src/lib.rs" is d6a71b1768b657c8.
        assert_eq!(&*TileKey::of(&stage, &parts).0, "3k9m2x7q-code-d6a71b17");
    }

    #[test]
    fn tile_key_validates_on_deserialize() {
        use serde::Deserialize as _;
        use serde::de::IntoDeserializer as _;
        use serde::de::value::{Error as DeError, StrDeserializer};

        let read = |text: &str| {
            let de: StrDeserializer<'_, DeError> = text.into_deserializer();
            TileKey::deserialize(de)
        };

        let ok = read("3k9m2x7q-code-d6a71b17");
        assert!(ok.is_ok(), "{ok:?}");
        for bad in [
            "",
            "notes",
            "code:0",
            "3k9m2x7q-code",
            "3k9m2x7q-code-nothex",
            "notkey-code-d6a71b17",
            "3k9m2x7q-bad layer-d6a71b17",
        ] {
            assert!(
                read(bad).is_err(),
                "expected {bad:?} to fail TileKey deserialize"
            );
        }
    }
}
