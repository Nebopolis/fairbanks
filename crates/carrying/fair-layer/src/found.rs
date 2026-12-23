use std::collections::BTreeSet;

use fair_base::{Cell, NodeKey, RepoPath};
use serde::{Deserialize, Serialize};

/// An output whose shape departs from what the design's copy of it states.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
pub struct Departing {
    /// The output.
    pub path: RepoPath,
    /// What departs, in the layer's words.
    #[parts(text)]
    pub what: crate::LayerWords,
}
/// What one unit's output lacks against the design, as its layer finds it ([`crate::Layer::unrealized`]): the one answer of whether a unit the record counts carried still owes work.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unrealized {
    /// The nodes placed in the output that no item there stands for.
    pub nodes: BTreeSet<NodeKey>,
    /// The items there that only rows of a node no code carries tie: one the design no longer has, or one that declares a deliverable or a check.
    pub items: BTreeSet<Cell>,
    /// The nodes an item there carries that changed since a land last showed the item carries them.
    pub unshown: BTreeSet<NodeKey>,
}

impl Unrealized {
    /// Whether the output realizes the design: it lacks no node, holds no item only rows of a node no code carries name, and shows each changed node it carries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.items.is_empty() && self.unshown.is_empty()
    }

    /// Whether it owes work beside the unshown nodes of `waits`, those a person decides whether their code carries them as it stands.
    #[must_use]
    pub fn owes_beside(&self, waits: &BTreeSet<NodeKey>) -> bool {
        !(self.nodes.is_empty() && self.items.is_empty() && self.unshown.is_subset(waits))
    }

    /// How many nodes the output must newly write beside the unshown nodes of `waits`: those no item stands for, and the changed nodes no land showed it carries.
    #[must_use]
    pub fn to_write(&self, waits: &BTreeSet<NodeKey>) -> usize {
        let unshown = self.unshown.difference(waits);
        let lagging = unshown.filter(|node| !self.nodes.contains(node)).count();
        self.nodes.len() + lagging
    }
}
