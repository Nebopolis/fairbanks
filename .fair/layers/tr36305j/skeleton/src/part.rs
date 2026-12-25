use std::collections::{BTreeMap, BTreeSet};

use crate::{Cut, Root, Tile};

/// A part of a structure: a leaf with a size, a durable node over the parts at the next bound
/// below it, or a transparent packing group over cohesive siblings. Every durable part in a tree
/// must carry a distinct key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part<K> {
    key: K,
    size: usize,
    leaves: usize,
    below: Below<K>,
}

/// What lies below a part.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Below<K> {
    /// Nothing: the part is a leaf, a piece of work.
    Leaf,
    /// The parts at the next durable bound, in order; a part over none holds no leaf, so no tile holds it.
    Parts(Vec<Part<K>>),
    /// A transparent packing group: keeps its children together during fresh packing when they fit
    /// in `room`, while persisting only durable child keys into tiles and never acting as a bound.
    Group(Vec<Part<K>>),
}

impl<K: Clone> Part<K> {
    /// A leaf of `size`.
    #[must_use]
    pub fn leaf(key: K, size: usize) -> Part<K> {
        todo!()
    }

    /// A durable part over `parts`, its size their sum.
    #[must_use]
    pub fn node(key: K, parts: Vec<Part<K>>) -> Part<K> {
        todo!()
    }

    /// A transparent packing group over `parts`, its size their sum. Fresh cuts keep `parts`
    /// together in one tile when their combined size fits in `room`, while persisting only the
    /// durable keys of `parts` into `Tile.parts()` and binding to the enclosing durable node
    /// (`fallback` is used only if this group itself is passed as the root of a cut).
    #[must_use]
    pub fn group(fallback: K, parts: Vec<Part<K>>) -> Part<K> {
        todo!()
    }

    /// This tree's root key, as a bound for [`Tile::under`].
    #[must_use]
    pub fn root(&self) -> Root<K> {
        todo!()
    }

    /// The tile of a pass's batch over `part` under this tree's root.
    #[must_use]
    pub fn batch(&self, part: K) -> Tile<K> {
        todo!()
    }

    /// The part with each leaf `size` names at that size, and each part above the sum of its parts.
    #[must_use]
    pub fn sized(&self, size: &dyn Fn(&K) -> Option<usize>) -> Part<K> {
        todo!()
    }
}

impl<K> Part<K> {
    /// The parts below it, in order.
    fn parts(&self) -> &[Part<K>] {
        todo!()
    }

    /// Each durable part below it, in order, with its bound: the durable part right below this
    /// root that holds that part, or this root itself for a leaf right below it (looking through
    /// transparent packing groups).
    pub fn tops(&self) -> impl Iterator<Item = (&K, &K)> {
        todo!()
    }
}

impl<K: Ord + Clone> Part<K> {
    /// The keys of the leaves below `parts`, each once, in the tree's order.
    #[must_use]
    pub fn leaves(&self, parts: &[K]) -> Vec<K> {
        todo!()
    }

    fn leaves_under(&self, wanted: &BTreeSet<&K>, inside: bool, out: &mut Vec<K>) {
        todo!()
    }

    /// The tiles of this tree in order, each no more than `room` but a leaf over it, keeping `settled`, the tiles that stand from the last cut. A tile's bound is the part right below the root that holds its first part, or the root where that part is a leaf.
    ///
    /// A part that fits is one piece, and a part over its room splits into the parts below it, down to leaves. Pieces that fit together share a tile in order, across bounds, and a leaf over its room is a tile of its own. A settled tile keeps its parts that remain, and a part that holds one of them stays split, but a settled tile whose parts that remain are over its room and hold more than one leaf is cut afresh, and the new tile that holds most of its leaves goes on from it. A run of new parts beside or inside a settled tile joins it when the run lies within that tile's bound and fits there, the tile before it first, and the rest is cut afresh.
    #[must_use]
    pub fn cut<'s, S: AsRef<Tile<K>>>(
        &self,
        room: usize,
        settled: impl IntoIterator<Item = &'s S>,
    ) -> Vec<Cut<'s, K, S>> {
        todo!()
    }

    /// Tiles of the newly born leaves `keys` of this tree, packed in tree order within `room`, each bound by its top in this tree.
    #[must_use]
    pub fn born(&self, room: usize, keys: &[K]) -> Vec<Tile<K>> {
        todo!()
    }

    /// Builds a [`Tile`] for `run`, binding it to its first part's top in `tops` or this root.
    fn tile_of(&self, tops: &BTreeMap<&K, &K>, run: &[&Part<K>]) -> Tile<K> {
        todo!()
    }
}

/// Each part by key, with the leaves it spans in the structure's order.
type Spans<'p, K> = BTreeMap<&'p K, (&'p Part<K>, usize, usize)>;

/// The sum of the sizes of `parts`.
fn size_of<K>(parts: &[&Part<K>]) -> usize {
    todo!()
}

/// The places of the leaves that the parts `keys` names in `spans` hold.
fn leaves_of<'k, K: Ord + 'k>(
    spans: &Spans<'_, K>,
    keys: impl IntoIterator<Item = &'k K>,
) -> BTreeSet<usize> {
    todo!()
}

/// Whether the parts of settled `tile` that remain are over `room` and hold more than one leaf.
fn over<K: Ord>(spans: &Spans<'_, K>, room: usize, tile: &Tile<K>) -> bool {
    todo!()
}

/// A settled tile as it stands: its parts that remain, their size, the leaves it spans and its place in the standing tiles.
struct Remaining<'p, K> {
    parts: Vec<&'p Part<K>>,
    size: usize,
    first: usize,
    end: usize,
    index: usize,
}

/// Joins to each of `kept` the run of new leaves beside it that lies within its bound and fits in `room` there, the tile before a run first, and gives the runs of leaves left between them, which are cut afresh; `bound` gives a standing tile's bound as the leaves it spans.
fn joined<'p, K>(
    whole: &'p Part<K>,
    kept: &mut [Remaining<'p, K>],
    count: usize,
    room: usize,
    bound: &dyn Fn(usize) -> (usize, usize),
) -> Vec<(usize, usize)> {
    todo!()
}

/// The standing tiles that remain, in the structure's order. A leaf goes to the first standing tile that names it. A tile's run stops at leaves no standing tile names unless they may join it and fit in `room` with it.
fn kept_tiles<'p, K: Ord, S: AsRef<Tile<K>>>(
    whole: &'p Part<K>,
    spans: &Spans<'p, K>,
    standing: &[&S],
    room: usize,
    count: usize,
    joins: &dyn Fn(usize, usize, usize) -> bool,
) -> Vec<Remaining<'p, K>> {
    todo!()
}

/// The fewest durable parts of `whole` that hold exactly the leaves `start` up to `end`, in order
/// (never emitting transparent packing groups).
fn cover<K>(whole: &Part<K>, start: usize, end: usize) -> Vec<&Part<K>> {
    todo!()
}

/// Fills `spans` for every durable part under `part`, from the leaf `at` (transparent packing
/// groups advance `at` across their children without registering a key).
fn span<'p, K: Ord>(part: &'p Part<K>, at: &mut usize, spans: &mut Spans<'p, K>) {
    todo!()
}

/// A cut under way: the tiles cut so far, each with the standing tile it goes on from, and the run still open with its size.
struct Cutting<'p, 's, K, S> {
    room: usize,
    open: Vec<&'p Part<K>>,
    open_size: usize,
    tiles: Vec<(Vec<&'p Part<K>>, Option<&'s S>)>,
}

impl<'p, K: Ord, S> Cutting<'p, '_, K, S> {
    fn flush(&mut self) {
        todo!()
    }

    /// Cuts afresh the leaves `start` up to `end` of `part` starting at leaf index `at`.
    fn gap(&mut self, part: &'p Part<K>, at: usize, start: usize, end: usize) {
        todo!()
    }

    /// Packs a transparent group atomically (flushing the open tile first if needed so the group
    /// stays together), then emits only its durable child parts into the open tile.
    fn group_piece(&mut self, group: &'p Part<K>) {
        todo!()
    }

    fn piece(&mut self, part: &'p Part<K>) {
        todo!()
    }
}
