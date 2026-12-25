use fair_layer::UnitKey;
use fair_layer::engine::StageKey;
use serde::{Deserialize, Serialize};

/// A part of a stage's tree over one deliverable: its top, a part its layer names, or a unit at a leaf.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeKey {
    /// The tree's top, the deliverable at its layer.
    Top(StageKey),
    /// A part above the leaves, spelled by its layer, such as a module's folder or a page's section.
    Part(UnitKey),
    /// A leaf, which is a unit.
    Unit(UnitKey),
}

impl TreeKey {
    /// The unit, at a leaf.
    #[must_use]
    pub fn as_unit(&self) -> Option<&UnitKey> {
        todo!()
    }

    /// The part its layer names, above the leaves.
    #[must_use]
    pub fn as_part(&self) -> Option<&UnitKey> {
        todo!()
    }

    /// Writes this tree key's canonical words into `text`, as a tile key's digest reads it.
    pub fn spell(&self, text: &mut fair_base::SavedText) {
        todo!()
    }
}
