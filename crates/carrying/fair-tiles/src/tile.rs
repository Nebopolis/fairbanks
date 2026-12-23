use serde::{Deserialize, Serialize};

/// The root key of a tree of parts, taken only from a [`crate::Part`] ([`crate::Part::root`]), so [`Tile::under`] can be bound only by a root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root<K>(K);

impl<K> Root<K> {
    /// The root key of a tree.
    pub(crate) fn of(key: K) -> Root<K> {
        Root(key)
    }

    /// Its key.
    #[must_use]
    pub fn key(&self) -> &K {
        &self.0
    }
}

/// A tile: the keys of the parts it holds, each with every part below it, in order, and its bound, the part a new part must lie within to join it. A cut makes it, or a caller states it for parts no cut placed ([`Tile::under`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Tile<K> {
    parts: Vec<K>,
    bound: K,
}

impl<K> Tile<K> {
    /// A tile of `parts` and its bound, as a cut makes it.
    pub(crate) fn cut(parts: Vec<K>, bound: K) -> Tile<K> {
        Tile { parts, bound }
    }

    /// The tile of `parts`, which no cut placed, bound by `top`, the root of their structure, so a new part anywhere in it may join the tile.
    #[must_use]
    pub fn under(top: Root<K>, parts: Vec<K>) -> Tile<K> {
        Tile {
            parts,
            bound: top.0,
        }
    }

    /// Its parts, in order.
    #[must_use]
    pub fn parts(&self) -> &[K] {
        &self.parts
    }

    /// Its bound.
    #[must_use]
    pub fn bound(&self) -> &K {
        &self.bound
    }
}

/// A tile stands for itself among the settled tiles a cut keeps.
impl<K> AsRef<Tile<K>> for Tile<K> {
    fn as_ref(&self) -> &Tile<K> {
        self
    }
}

/// A tile as one cut gives it: the tile, and the settled tile it goes on from, one of those the cut was given.
#[derive(Debug)]
pub struct Cut<'s, K, S> {
    tile: Tile<K>,
    goes_on: Option<&'s S>,
}

impl<'s, K, S> Cut<'s, K, S> {
    /// A cut tile, going on from `goes_on`.
    pub(crate) fn of(tile: Tile<K>, goes_on: Option<&'s S>) -> Cut<'s, K, S> {
        Cut { tile, goes_on }
    }

    /// The tile, and the settled tile it goes on from, whose parts it keeps or most of whose leaves it holds.
    #[must_use]
    pub fn into_parts(self) -> (Tile<K>, Option<&'s S>) {
        (self.tile, self.goes_on)
    }
}
