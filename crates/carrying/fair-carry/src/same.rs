//! The nodes an edit changed that still say what they said, which the rows
//! commit after its follow carries: a row of the ties table whose stamp shows
//! such a node as it was, and a unit carried from it, are current as they
//! were, so neither is asked of a worker.

use std::collections::BTreeMap;

use fair_base::{Digest, NodeKey, PartKey, ShortHash};
use fair_lang::Design;
use serde::{Deserialize, Serialize};

/// What a node was before the edits that left it saying the same, and is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Same {
    fingerprint: ShortHash,
    was: Digest,
    now: Digest,
}

/// The nodes that say what they said, each with what it was.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SameNodes(BTreeMap<NodeKey, Same>);

fn digest(design: &Design, node: NodeKey) -> Option<Digest> {
    design.part(&PartKey::Section(node)).map(|part| part.digest)
}

impl SameNodes {
    /// The nodes the edit from `before` to `after` changed that say what they said. None where the two do not compare, so each is asked of a worker.
    pub(crate) fn between(before: &Design, after: &Design) -> SameNodes {
        let nodes = after.sameness(before).unwrap_or_default();
        let was = before.tied_nodes();
        let same = nodes.iter().filter(|node| node.is.is_same());
        let same = same.filter_map(|node| {
            let same = Same {
                fingerprint: was.get(&node.key)?.fingerprint,
                was: digest(before, node.key)?,
                now: digest(after, node.key)?,
            };
            Some((node.key, same))
        });
        SameNodes(same.collect())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Adds `later`, the nodes of a later edit: one that says what it said through both keeps what it was before the first.
    pub(crate) fn then(&mut self, later: SameNodes) {
        for (node, mut same) in later.0 {
            if let Some(first) = self.0.get(&node).filter(|first| first.now == same.was) {
                (same.fingerprint, same.was) = (first.fingerprint, first.was);
            }
            self.0.insert(node, same);
        }
    }

    /// Those of `carried` no longer wait, but for one a later edit changed.
    pub(crate) fn landed(&mut self, carried: &SameNodes) {
        self.0
            .retain(|node, same| carried.0.get(node) != Some(same));
    }

    /// The nodes that stand in `design` as the follow read them.
    fn standing<'s>(&'s self, design: &'s Design) -> impl Iterator<Item = (NodeKey, &'s Same)> {
        (self.0.iter())
            .filter(|(node, same)| digest(design, **node) == Some(same.now))
            .map(|(node, same)| (*node, same))
    }

    /// The fingerprint each node that stands in `design` had.
    pub(crate) fn fingerprints(&self, design: &Design) -> BTreeMap<NodeKey, ShortHash> {
        (self
            .standing(design)
            .map(|(node, same)| (node, same.fingerprint)))
        .collect()
    }

    /// The digest each node that stands in `design` had.
    pub(crate) fn digests(&self, design: &Design) -> BTreeMap<NodeKey, Digest> {
        (self.standing(design).map(|(node, same)| (node, same.was))).collect()
    }
}
