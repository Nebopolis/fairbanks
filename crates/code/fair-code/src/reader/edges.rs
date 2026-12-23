//! What an edge of a code index says and where it goes, crate-internal.

use fair_base::CrateName;

use super::ItemKey;

/// What an edge says: the source item's text names the target, or it implements it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EdgeKind {
    /// The source item's text names the target.
    Refers,
    /// The source item is an impl, or an impl's member, of the target trait or
    /// trait member. A call through a trait lands on the trait's member, and
    /// the edges of this kind into that member are the impls it reaches.
    Implements,
    /// The source item's code calls or mentions a path of the target crate that acts beyond a
    /// result: I/O, the clock, threads, interior mutability or a print macro.
    Acts,
    /// The source item is a struct or an enum with a field whose serde attribute names the target
    /// function, which serde calls for that field.
    Plumbs,
}

impl EdgeKind {
    /// Whether the source item's text names the target as a reference, rather than implementing
    /// it or saying what it does.
    pub(crate) fn refers(self) -> bool {
        match self {
            EdgeKind::Refers => true,
            EdgeKind::Implements | EdgeKind::Acts | EdgeKind::Plumbs => false,
        }
    }
}

/// Where an edge goes: an item of the code root, or a crate outside it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EdgeTarget {
    /// An item of the code root.
    Item(ItemKey),
    /// The named crate, which lies outside the code root.
    External(CrateName),
}

impl EdgeTarget {
    /// The item of the code root it is, when it is one.
    pub(crate) fn item(&self) -> Option<&ItemKey> {
        match self {
            EdgeTarget::Item(key) => Some(key),
            EdgeTarget::External(_) => None,
        }
    }

    /// The crate outside the code root it is, when it is one.
    pub(crate) fn external(&self) -> Option<&CrateName> {
        match self {
            EdgeTarget::External(krate) => Some(krate),
            EdgeTarget::Item(_) => None,
        }
    }
}
