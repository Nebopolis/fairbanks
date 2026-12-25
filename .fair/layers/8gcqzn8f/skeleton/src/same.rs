//! What an edit left saying what it said, which the rows commit after its
//! follow carries. A row of the ties table whose stamp shows such a node as it
//! was, and a unit carried from it, are current as they were, so neither is
//! asked of a worker.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Digest, NodeKey, PartKey, ShortHash};
use fair_lang::{Design, SameNode};
use fair_propagate::{LayerUnit, Works};
use fair_ties::{TieRows as _, TiesTable};
use serde::{Deserialize, Serialize};

/// What a node was before the edits that left it saying the same, and is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Same {
    fingerprint: ShortHash,
    was: Digest,
    now: Digest,
}

/// What a unit derived from before the edits that asked nothing of it, none where they made it, and derives from now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Derives {
    was: Option<Digest>,
    now: Digest,
}

/// The nodes that say what they said, each with what it was, and the units the edits asked nothing of.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SaysSame {
    nodes: BTreeMap<NodeKey, Same>,
    /// Each unit once, by its key.
    units: Vec<(LayerUnit, Derives)>,
}

fn digest(design: &Design, node: NodeKey) -> Option<Digest> {
    todo!()
}

/// What the edit from `before` to `after` left of what each node it changed said. Nothing where the two do not compare, so each is asked of a worker.
pub(crate) fn nodes_said(before: &Design, after: &Design) -> Vec<SameNode> {
    todo!()
}

/// Whether the edit left nothing said by `node` that was not: it says what it said, or it is a helper that is new, or one that is gone and has no tie of `ties`.
pub(crate) fn is_said(node: &SameNode, ties: &TiesTable) -> bool {
    todo!()
}

/// Whether the edit from `before` to `after` changes the text of the design and leaves all of it saying what it said: each reads whole, and each part that changed is a node that says what it said, or a helper that is new, or one that is gone and had no tie of `ties`. `nodes` is asked only where the answer rests on it.
pub(crate) fn says_what_it_said(
    before: &Design,
    (after, ties): (&Design, &TiesTable),
    nodes: impl FnOnce() -> Vec<SameNode>,
) -> bool {
    todo!()
}

impl SaysSame {
    /// Those of `nodes` that the edit from `before` to `after` left saying what they said, each with what it was.
    pub(crate) fn of(nodes: &[SameNode], before: &Design, after: &Design) -> SaysSame {
        todo!()
    }

    /// Adds each unit the edit made, or whose inputs it moved from those in `before` to those in `after`, that `asks_nothing`, told which it made, says it asks nothing of.
    pub(crate) fn with_units<E>(
        mut self,
        before: &Works,
        after: &Works,
        asks_nothing: impl Fn(&LayerUnit, bool) -> Result<bool, E>,
    ) -> Result<SaysSame, E> {
        todo!()
    }

    pub(crate) fn is_empty(&self) -> bool {
        todo!()
    }

    /// Adds `later`, what a later edit left so: what says what it said through both keeps what it was before the first.
    pub(crate) fn then(&mut self, later: SaysSame) {
        todo!()
    }

    /// Those of `carried` no longer wait, but for one a later edit changed.
    pub(crate) fn landed(&mut self, carried: &SaysSame) {
        todo!()
    }

    /// The nodes that stand in `design` as the follow read them.
    fn standing<'s>(&'s self, design: &'s Design) -> impl Iterator<Item = (NodeKey, &'s Same)> {
        todo!()
    }

    /// The fingerprint each node that stands in `design` had.
    pub(crate) fn fingerprints(&self, design: &Design) -> BTreeMap<NodeKey, ShortHash> {
        todo!()
    }

    /// The digest each node that stands in `design` had.
    pub(crate) fn digests(&self, design: &Design) -> BTreeMap<NodeKey, Digest> {
        todo!()
    }

    /// What each unit that stands in `works` derived from, none for one the edits made.
    pub(crate) fn derived(&self, works: &Works) -> BTreeMap<LayerUnit, Option<Digest>> {
        todo!()
    }
}
