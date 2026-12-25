use std::collections::BTreeSet;

use fair_base::{Files, RepoPath};
use fair_lang::Design;

use crate::engine::{Made, OfDeliverable, Scoped};
use crate::{ChangeId, HandEdit, Over, Stands, UnitKey};

/// Which change a land lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandKind {
    /// A carry, import, run or pass.
    Carry,
    /// A cascade of design edits that landed without their outputs.
    Cascade,
    /// A carry back of hand edits.
    Back,
}

/// What the change that lands says to each deliverable's land steps beside the deliverable as it lands so far. The engine makes them as the land builds ([`Made`]).
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct LandFacts<'a> {
    /// The change that lands, which its rows name.
    pub change: ChangeId,
    /// Which change lands.
    pub kind: LandKind,
    /// The design before the change, or at the cascade's base.
    pub before: &'a Design,
    /// The paths of the stage's deliverable the change's tasks and the earlier layers' land writes wrote.
    pub written: &'a Scoped<OfDeliverable, BTreeSet<RepoPath>>,
    /// The hand edits the change carries of the stage's deliverable.
    pub edits: &'a Scoped<OfDeliverable, Vec<HandEdit<'a>>>,
    /// What stands of the edit under way; `whole` when the change is a cascade whose edits all stand.
    pub stands: &'a Stands,
    /// The units of the stage the change's tasks carried.
    pub tasked: &'a BTreeSet<UnitKey>,
    /// The units of the stage a cascade moves the design past: those not carried at their present inputs that were not stale at the cascade's base; none for any other change.
    pub behind: &'a BTreeSet<UnitKey>,
    /// Each output the stage wrote, by the record, that no unit of any stage writes any more, outside the stage's kept part, whose file at the change's input still holds the blob it was carried as.
    pub leftover: &'a BTreeSet<RepoPath>,
    /// The files the shared repository tracks at the change's parent; none in a native layout.
    pub shared: Option<&'a dyn Files>,
    /// Whether any tie row belonging to the stage's deliverable changed between `before` and the landed tree.
    pub ties_changed: bool,
}

static NO_PATHS: Scoped<OfDeliverable, BTreeSet<RepoPath>> = Scoped::empty_set();
static NO_EDITS: Scoped<OfDeliverable, Vec<HandEdit<'static>>> = Scoped::empty_vec();
static NO_UNITS: BTreeSet<UnitKey> = BTreeSet::new();
static NO_LEFTOVER: BTreeSet<RepoPath> = BTreeSet::new();

/// The land of the change of the kind over the design before it is made of, with nothing written, carried, behind or edited and no shared repository.
impl<'a> Made for LandFacts<'a> {
    type Of = (ChangeId, LandKind, &'a Design);

    fn made((change, kind, before): (ChangeId, LandKind, &'a Design)) -> LandFacts<'a> {
        LandFacts {
            change,
            kind,
            before,
            written: &NO_PATHS,
            edits: &NO_EDITS,
            stands: &crate::change::NO_STANDS,
            tasked: &NO_UNITS,
            behind: &NO_UNITS,
            leftover: &NO_LEFTOVER,
            shared: None,
            ties_changed: false,
        }
    }
}

/// What a land step of a layer reads: its deliverable as the land builds it so far, every deliverable of the layers before this one written in, its layer's shape of that, and the land's facts. Only the engine's face makes one.
pub struct LandOver<'a, S> {
    over: &'a Over<'a>,
    shape: &'a S,
    facts: &'a LandFacts<'a>,
}

impl<'a, S> LandOver<'a, S> {
    /// The land of `facts` over `over`, read as `shape`.
    pub(crate) fn new(over: &'a Over<'a>, shape: &'a S, facts: &'a LandFacts<'a>) -> Self {
        LandOver { over, shape, facts }
    }

    /// The deliverable as the land builds it so far.
    #[must_use]
    pub fn over(&self) -> &'a Over<'a> {
        self.over
    }

    /// The layer's shape of the deliverable as the land builds it so far.
    #[must_use]
    pub fn shape(&self) -> &'a S {
        self.shape
    }

    /// The land's facts.
    #[must_use]
    pub fn facts(&self) -> &'a LandFacts<'a> {
        self.facts
    }
}

/// A stage the carry record holds whose deliverable the landed design lacks, as the land removes it. The engine removes the outputs only that stage wrote that still hold the blob they were carried as, and the stage's kept part, and drops the stage's record. It leaves each other output of the stage no unit writes, as a person changed it since its last land; the layer only notes rows of those. Only the engine's face makes one.
pub struct Gone<'a> {
    change: ChangeId,
    left: &'a BTreeSet<RepoPath>,
}

impl<'a> Gone<'a> {
    /// The removal of a stage by `change`, which leaves `left`.
    pub(crate) fn new(change: ChangeId, left: &'a BTreeSet<RepoPath>) -> Gone<'a> {
        Gone { change, left }
    }

    /// The change that lands.
    #[must_use]
    pub fn change(&self) -> ChangeId {
        self.change
    }

    /// The outputs of the stage outside its kept part that the land leaves, each still in the tree and changed since its last land.
    #[must_use]
    pub fn left(&self) -> &'a BTreeSet<RepoPath> {
        self.left
    }
}
