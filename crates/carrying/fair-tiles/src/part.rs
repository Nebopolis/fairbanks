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
        Part {
            key,
            size,
            leaves: 1,
            below: Below::Leaf,
        }
    }

    /// A durable part over `parts`, its size their sum.
    #[must_use]
    pub fn node(key: K, parts: Vec<Part<K>>) -> Part<K> {
        let size = (parts.iter()).fold(0, |sum: usize, part| sum.saturating_add(part.size));
        let leaves = (parts.iter()).fold(0, |sum: usize, part| sum.saturating_add(part.leaves));
        Part {
            key,
            size,
            leaves,
            below: Below::Parts(parts),
        }
    }

    /// A transparent packing group over `parts`, its size their sum. Fresh cuts keep `parts`
    /// together in one tile when their combined size fits in `room`, while persisting only the
    /// durable keys of `parts` into `Tile.parts()` and binding to the enclosing durable node
    /// (`fallback` is used only if this group itself is passed as the root of a cut).
    #[must_use]
    pub fn group(fallback: K, parts: Vec<Part<K>>) -> Part<K> {
        let size = (parts.iter()).fold(0, |sum: usize, part| sum.saturating_add(part.size));
        let leaves = (parts.iter()).fold(0, |sum: usize, part| sum.saturating_add(part.leaves));
        Part {
            key: fallback,
            size,
            leaves,
            below: Below::Group(parts),
        }
    }

    /// This tree's root key, as a bound for [`Tile::under`].
    #[must_use]
    pub fn root(&self) -> Root<K> {
        Root::of(self.key.clone())
    }

    /// The tile of a pass's batch over `part` under this tree's root.
    #[must_use]
    pub fn batch(&self, part: K) -> Tile<K> {
        Tile::under(self.root(), vec![part])
    }

    /// The part with each leaf `size` names at that size, and each part above the sum of its parts.
    #[must_use]
    pub fn sized(&self, size: &dyn Fn(&K) -> Option<usize>) -> Part<K> {
        match &self.below {
            Below::Leaf => Part::leaf(self.key.clone(), size(&self.key).unwrap_or(self.size)),
            Below::Parts(parts) => Part::node(
                self.key.clone(),
                parts.iter().map(|part| part.sized(size)).collect(),
            ),
            Below::Group(parts) => Part::group(
                self.key.clone(),
                parts.iter().map(|part| part.sized(size)).collect(),
            ),
        }
    }
}

impl<K> Part<K> {
    /// The parts below it, in order.
    fn parts(&self) -> &[Part<K>] {
        match &self.below {
            Below::Leaf => &[],
            Below::Parts(parts) | Below::Group(parts) => parts,
        }
    }

    /// Each durable part below it, in order, with its bound: the durable part right below this
    /// root that holds that part, or this root itself for a leaf right below it (looking through
    /// transparent packing groups).
    pub fn tops(&self) -> impl Iterator<Item = (&K, &K)> {
        fn walk<'p, K>(part: &'p Part<K>, top: &'p K, out: &mut Vec<(&'p K, &'p K)>) {
            match &part.below {
                Below::Leaf | Below::Parts(_) => {
                    out.push((&part.key, top));
                    for below in part.parts() {
                        walk(below, top, out);
                    }
                }
                Below::Group(parts) => {
                    for below in parts {
                        walk(below, top, out);
                    }
                }
            }
        }
        fn walk_root<'p, K>(child: &'p Part<K>, root: &'p K, out: &mut Vec<(&'p K, &'p K)>) {
            match &child.below {
                Below::Leaf => walk(child, root, out),
                Below::Parts(_) => walk(child, &child.key, out),
                Below::Group(parts) => {
                    for below in parts {
                        walk_root(below, root, out);
                    }
                }
            }
        }
        let mut out = Vec::new();
        for child in self.parts() {
            walk_root(child, &self.key, &mut out);
        }
        out.into_iter()
    }
}

impl<K: Ord + Clone> Part<K> {
    /// The keys of the leaves below `parts`, each once, in the tree's order.
    #[must_use]
    pub fn leaves(&self, parts: &[K]) -> Vec<K> {
        let wanted: BTreeSet<&K> = parts.iter().collect();
        let mut out = Vec::new();
        self.leaves_under(&wanted, false, &mut out);
        out
    }

    fn leaves_under(&self, wanted: &BTreeSet<&K>, inside: bool, out: &mut Vec<K>) {
        match &self.below {
            Below::Leaf => {
                if inside || wanted.contains(&self.key) {
                    out.push(self.key.clone());
                }
            }
            Below::Parts(parts) => {
                let inside = inside || wanted.contains(&self.key);
                for part in parts {
                    part.leaves_under(wanted, inside, out);
                }
            }
            Below::Group(parts) => {
                for part in parts {
                    part.leaves_under(wanted, inside, out);
                }
            }
        }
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
        let mut spans = BTreeMap::new();
        let mut count = 0;
        span(self, &mut count, &mut spans);
        let (standing, recut): (Vec<&'s S>, Vec<&'s S>) =
            (settled.into_iter()).partition(|tile| !over(&spans, room, tile.as_ref()));
        let bound = |index: usize| {
            spans
                .get(standing[index].as_ref().bound())
                .map_or((0, 0), |&(_, s, e)| (s, e))
        };
        let joins = |from: usize, to: usize, index: usize| {
            let (low, high) = bound(index);
            low <= from && to <= high
        };
        let mut kept = kept_tiles(self, &spans, &standing, room, count, &joins);
        let gaps = joined(self, &mut kept, count, room, &bound);
        let mut cutting = Cutting {
            room,
            open: Vec::new(),
            open_size: 0,
            tiles: Vec::new(),
        };
        let mut gaps = gaps.into_iter().peekable();
        for tile in kept {
            while let Some(&(a, b)) = gaps.peek().filter(|(a, _)| *a < tile.first) {
                cutting.gap(self, 0, a, b);
                cutting.flush();
                gaps.next();
            }
            cutting
                .tiles
                .push((tile.parts, standing.get(tile.index).copied()));
        }
        for (a, b) in gaps {
            cutting.gap(self, 0, a, b);
            cutting.flush();
        }
        let mut runs = cutting.tiles;
        for old in recut {
            let had = leaves_of(&spans, old.as_ref().parts());
            let best = (runs.iter().enumerate())
                .filter(|(_, (_, goes_on))| goes_on.is_none())
                .map(|(at, (run, _))| {
                    let held = leaves_of(&spans, run.iter().map(|part| &part.key));
                    (held.intersection(&had).count(), at)
                })
                .filter(|(held, _)| *held > 0)
                .min_by_key(|&(held, at)| (std::cmp::Reverse(held), at));
            if let Some((_, at)) = best {
                runs[at].1 = Some(old);
            }
        }
        let tops: BTreeMap<&K, &K> = self.tops().collect();
        runs.into_iter()
            .map(|(run, goes_on)| Cut::of(self.tile_of(&tops, &run), goes_on))
            .collect()
    }

    /// Tiles of the newly born leaves `keys` of this tree, packed in tree order within `room`, each bound by its top in this tree.
    #[must_use]
    pub fn born(&self, room: usize, keys: &[K]) -> Vec<Tile<K>> {
        fn collect<'p, K: Ord>(
            part: &'p Part<K>,
            wanted: &BTreeSet<&K>,
            out: &mut Vec<&'p Part<K>>,
        ) {
            match &part.below {
                Below::Leaf if wanted.contains(&part.key) => out.push(part),
                Below::Leaf => {}
                Below::Parts(parts) | Below::Group(parts) => {
                    for below in parts {
                        collect(below, wanted, out);
                    }
                }
            }
        }
        let wanted: BTreeSet<&K> = keys.iter().collect();
        let mut leaves = Vec::new();
        collect(self, &wanted, &mut leaves);
        let mut cutting: Cutting<'_, '_, K, Tile<K>> = Cutting {
            room,
            open: Vec::new(),
            open_size: 0,
            tiles: Vec::new(),
        };
        for leaf in leaves {
            cutting.piece(leaf);
        }
        cutting.flush();
        let tops: BTreeMap<&K, &K> = self.tops().collect();
        cutting
            .tiles
            .into_iter()
            .map(|(run, _)| self.tile_of(&tops, &run))
            .collect()
    }

    /// Builds a [`Tile`] for `run`, binding it to its first part's top in `tops` or this root.
    fn tile_of(&self, tops: &BTreeMap<&K, &K>, run: &[&Part<K>]) -> Tile<K> {
        let bound = (run.first())
            .and_then(|first| tops.get(&first.key))
            .map_or_else(|| self.key.clone(), |top| (*top).clone());
        let parts = run.iter().map(|p| p.key.clone()).collect();
        Tile::cut(parts, bound)
    }
}

/// Each part by key, with the leaves it spans in the structure's order.
type Spans<'p, K> = BTreeMap<&'p K, (&'p Part<K>, usize, usize)>;

/// The sum of the sizes of `parts`.
fn size_of<K>(parts: &[&Part<K>]) -> usize {
    (parts.iter()).fold(0, |sum: usize, part| sum.saturating_add(part.size))
}

/// The places of the leaves that the parts `keys` names in `spans` hold.
fn leaves_of<'k, K: Ord + 'k>(
    spans: &Spans<'_, K>,
    keys: impl IntoIterator<Item = &'k K>,
) -> BTreeSet<usize> {
    (keys.into_iter())
        .filter_map(|key| spans.get(key))
        .flat_map(|&(_, start, end)| start..end)
        .collect()
}

/// Whether the leaves that settled `tile` holds are over `room` and more than one.
fn over<K: Ord>(spans: &Spans<'_, K>, room: usize, tile: &Tile<K>) -> bool {
    let mut held: Vec<_> = (tile.parts().iter())
        .filter_map(|key| spans.get(key).copied())
        .collect();
    held.sort_by_key(|&(_, start, end)| (start, std::cmp::Reverse(end)));
    let (mut size, mut leaves, mut past) = (0_usize, 0, 0);
    for (part, start, end) in held {
        // A part below another that the tile names adds nothing.
        if end > past {
            size = size.saturating_add(part.size);
            leaves += end - start;
            past = end;
        }
    }
    size > room && leaves > 1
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
    let mut gaps: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    let mut place = 0;
    while at < count {
        let next = kept.get(place).map_or(count, |t| t.first);
        if at >= next {
            at = kept[place].end;
            place += 1;
            continue;
        }
        let mut from = at;
        if place > 0 && kept[place - 1].end == at {
            let before = &mut kept[place - 1];
            let (low, high) = bound(before.index);
            let upto = if low <= at {
                next.min(high).max(at)
            } else {
                at
            };
            if upto > at {
                let run = cover(whole, at, upto);
                let size = before.size.saturating_add(size_of(&run));
                if size <= room {
                    before.parts.extend(run);
                    before.size = size;
                    before.end = upto;
                    from = upto;
                }
            }
        }
        let mut to = next;
        if from < next && place < kept.len() {
            let after = &mut kept[place];
            let (low, high) = bound(after.index);
            let start = if next <= high {
                from.max(low).min(next)
            } else {
                next
            };
            if start < next {
                let mut run = cover(whole, start, next);
                let size = size_of(&run).saturating_add(after.size);
                if size <= room {
                    run.extend(after.parts.iter().copied());
                    after.parts = run;
                    after.size = size;
                    after.first = start;
                    to = start;
                }
            }
        }
        if from < to {
            gaps.push((from, to));
        }
        at = next;
    }
    gaps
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
    let mut named = vec![false; count];
    for key in standing.iter().flat_map(|s| s.as_ref().parts()) {
        if let Some(&(_, start, end)) = spans.get(key) {
            named[start..end].fill(true);
        }
    }
    let mut claimed = vec![false; count];
    let mut out = Vec::new();
    for (index, tile) in standing.iter().enumerate() {
        let mut parts: Vec<(&Part<K>, usize, usize)> = (tile.as_ref().parts().iter())
            .filter_map(|k| spans.get(k).copied())
            .filter(|&(_, start, end)| start < end)
            .collect();
        parts.sort_by_key(|p| (p.1, std::cmp::Reverse(p.2)));
        let mut run: Vec<&Part<K>> = Vec::new();
        let mut size = 0;
        let (mut first, mut end) = (0, 0);
        for (part, start, stop) in parts {
            if claimed[start..stop].iter().any(|c| *c) || (!run.is_empty() && start < end) {
                continue;
            }
            if run.is_empty() {
                (first, end) = (start, stop);
                run.push(part);
                size = part.size;
                continue;
            }
            let mut next_size = size;
            let hole = if start > end {
                if named[end..start].iter().any(|n| *n) || !joins(end, start, index) {
                    break;
                }
                let hole = cover(whole, end, start);
                next_size = next_size.saturating_add(size_of(&hole));
                Some(hole)
            } else {
                None
            };
            next_size = next_size.saturating_add(part.size);
            if next_size > room {
                break;
            }
            if let Some(hole) = hole {
                run.extend(hole);
            }
            run.push(part);
            size = next_size;
            end = stop;
        }
        if run.is_empty() {
            continue;
        }
        claimed[first..end].fill(true);
        out.push(Remaining {
            parts: run,
            size,
            first,
            end,
            index,
        });
    }
    out.sort_by_key(|t| t.first);
    out
}

/// The fewest durable parts of `whole` that hold exactly the leaves `start` up to `end`, in order
/// (never emitting transparent packing groups).
fn cover<K>(whole: &Part<K>, start: usize, end: usize) -> Vec<&Part<K>> {
    fn walk<'p, K>(
        part: &'p Part<K>,
        at: usize,
        start: usize,
        end: usize,
        out: &mut Vec<&'p Part<K>>,
    ) {
        let s = at;
        let e = at.saturating_add(part.leaves);
        if s == e || e <= start || s >= end {
            return;
        }
        if !matches!(part.below, Below::Group(_)) && s >= start && e <= end {
            out.push(part);
            return;
        }
        let mut cursor = at;
        for p in part.parts() {
            walk(p, cursor, start, end, out);
            cursor = cursor.saturating_add(p.leaves);
        }
    }
    let mut out = Vec::new();
    walk(whole, 0, start, end, &mut out);
    out
}

/// Fills `spans` for every durable part under `part`, from the leaf `at` (transparent packing
/// groups advance `at` across their children without registering a key).
fn span<'p, K: Ord>(part: &'p Part<K>, at: &mut usize, spans: &mut Spans<'p, K>) {
    let start = *at;
    match &part.below {
        Below::Leaf => {
            *at += 1;
            spans.insert(&part.key, (part, start, *at));
        }
        Below::Parts(parts) => {
            for p in parts {
                span(p, at, spans);
            }
            spans.insert(&part.key, (part, start, *at));
        }
        Below::Group(parts) => {
            for p in parts {
                span(p, at, spans);
            }
        }
    }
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
        if !self.open.is_empty() {
            let run = std::mem::take(&mut self.open);
            self.open_size = 0;
            self.tiles.push((run, None));
        }
    }

    /// Cuts afresh the leaves `start` up to `end` of `part` starting at leaf index `at`.
    fn gap(&mut self, part: &'p Part<K>, at: usize, start: usize, end: usize) {
        let s = at;
        let e = at.saturating_add(part.leaves);
        if s == e || e <= start || s >= end {
            return;
        }
        if s >= start && e <= end {
            match &part.below {
                Below::Leaf => {
                    self.piece(part);
                    return;
                }
                Below::Parts(_) if part.size <= self.room => {
                    self.piece(part);
                    return;
                }
                Below::Group(_) if part.size <= self.room => {
                    self.group_piece(part);
                    return;
                }
                Below::Parts(_) | Below::Group(_) => {}
            }
        }
        let mut cursor = at;
        for p in part.parts() {
            self.gap(p, cursor, start, end);
            cursor = cursor.saturating_add(p.leaves);
        }
    }

    /// Packs a transparent group atomically (flushing the open tile first if needed so the group
    /// stays together), then emits only its durable child parts into the open tile.
    fn group_piece(&mut self, group: &'p Part<K>) {
        fn push_durable<'p, K>(part: &'p Part<K>, open: &mut Vec<&'p Part<K>>) {
            if part.leaves == 0 {
                return;
            }
            match &part.below {
                Below::Leaf | Below::Parts(_) => open.push(part),
                Below::Group(parts) => {
                    for child in parts {
                        push_durable(child, open);
                    }
                }
            }
        }
        let size = self.open_size.saturating_add(group.size);
        if !self.open.is_empty() && size > self.room {
            self.flush();
            self.open_size = group.size;
        } else {
            self.open_size = size;
        }
        push_durable(group, &mut self.open);
    }

    fn piece(&mut self, part: &'p Part<K>) {
        if part.size > self.room {
            self.flush();
            self.tiles.push((vec![part], None));
            return;
        }
        let size = self.open_size.saturating_add(part.size);
        if !self.open.is_empty() && size > self.room {
            self.flush();
            self.open_size = part.size;
        } else {
            self.open_size = size;
        }
        self.open.push(part);
    }
}
