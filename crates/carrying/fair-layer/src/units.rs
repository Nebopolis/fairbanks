use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use fair_base::{
    InDeliverable, NodeKey, PartKey, RepoEntry, RepoPath, SavedWord, ShortHash, Unparsed, Word as _,
};
use fair_lang::LayerName;

use crate::engine::StatedUnit;

/// A unit of a layer's work, spelled by its layer: what the carry record keeps a digest for and a tile owns. One line with no tab, saved and sent as its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, SavedWord, fair_base::Leaf)]
pub struct UnitKey(#[parts(text)] Cow<'static, str>);

/// Whether `text` spells a key: not empty, and holding no tab or line break.
const fn is_key(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if matches!(bytes[at], b'\t' | b'\n' | b'\r') {
            return false;
        }
        at += 1;
    }
    !bytes.is_empty()
}

impl UnitKey {
    /// The key `text` spells, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> UnitKey {
        assert!(is_key(text), "a fixed unit key is one line with no tab");
        UnitKey(Cow::Borrowed(text))
    }

    /// The key of a unit of the design part `part`, spelled as the part's word, which is one line with no tab.
    #[must_use]
    pub fn of_part(part: &PartKey) -> UnitKey {
        UnitKey(Cow::Owned(part.word().to_string()))
    }

    /// The key of a comparison that begins at `node` as `seen` has it, so a node whose text or code changed since is another unit, which another worker's seat owns.
    #[must_use]
    pub(crate) fn of_seen(node: NodeKey, seen: ShortHash) -> UnitKey {
        let part = PartKey::Section(node);
        UnitKey(Cow::Owned(format!("{} {}", part.word(), seen.word())))
    }

    /// The key of a unit of the file `file` under a deliverable's folder, spelled as its path, which is one line with no tab.
    #[must_use]
    pub fn of_file(file: &InDeliverable) -> UnitKey {
        UnitKey(Cow::Owned(file.word().to_string()))
    }

    /// Its text, as the carry record writes it.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The key a text spells: not empty, and holding no tab or line break.
impl FromStr for UnitKey {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<UnitKey, Unparsed> {
        if !is_key(text) {
            return Err(Unparsed::new("unit key", text));
        }
        Ok(UnitKey(Cow::Owned(text.to_owned())))
    }
}

/// Its text.
impl fair_base::Word for UnitKey {
    fn word(&self) -> impl std::fmt::Display + '_ {
        &*self.0
    }
}

/// What a unit reads of a design part: its content, which the engine digests into the unit's inputs, or only that it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartRead {
    /// Its content.
    Content,
    /// That it is there.
    Presence,
    /// Its content, which the stamps of the rows that tie it to an item show rather than the unit's inputs: a change of it reaches the unit's task, and stales the unit only through its layer's [`crate::Unrealized::unshown`].
    Stamped,
}

/// A line a layer states to stale a unit on beside what it reads, such as what a section says: made only by [`Unit::stale_on`], and digested into the unit's inputs as its word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaleLine(String);

/// The line as the layer stated it.
impl fair_base::Word for StaleLine {
    fn word(&self) -> impl std::fmt::Display + '_ {
        self.0.as_str()
    }
}

/// One leaf of a layer's work as its layer states it, through [`Units::unit`] and the methods that say what it reads, writes and waits on. The engine digests the parts it reads, the rows of their nodes of a role the layer reads, and its other lines, into the unit's inputs, and its stage's work keeps its own record of the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    reads: Vec<(PartKey, PartRead)>,
    also: Vec<StaleLine>,
    watched: Vec<RepoPath>,
    outputs: Vec<RepoEntry>,
    extra_grants: Vec<RepoEntry>,
    edits: Vec<RepoEntry>,
    landed: Vec<RepoEntry>,
    waits_on: Vec<(LayerName, UnitKey)>,
    follows: Vec<(LayerName, UnitKey)>,
    found: Vec<RepoEntry>,
    new: Vec<RepoPath>,
    gone: Vec<RepoPath>,
    size: usize,
}

impl Unit {
    /// A unit that reads, writes and waits on nothing, of size one.
    fn new() -> Unit {
        Unit {
            reads: Vec::new(),
            also: Vec::new(),
            watched: Vec::new(),
            outputs: Vec::new(),
            extra_grants: Vec::new(),
            edits: Vec::new(),
            landed: Vec::new(),
            waits_on: Vec::new(),
            follows: Vec::new(),
            found: Vec::new(),
            new: Vec::new(),
            gone: Vec::new(),
            size: 1,
        }
    }

    /// It reads the design part `part`, as `how` says.
    pub fn read(&mut self, part: PartKey, how: PartRead) -> &mut Unit {
        self.reads.push((part, how));
        self
    }

    /// The value `value`, such as a section's key or digest, stales it beside what it reads.
    pub fn stale_on(&mut self, value: &impl fair_base::Word) -> &mut Unit {
        self.also.push(StaleLine(value.word().to_string()));
        self
    }

    /// An edit, creation or deletion of this input triggers planning. State the effective
    /// value with [`Unit::stale_on`] so irrelevant changes leave this unit fresh.
    pub fn watch(&mut self, path: RepoPath) -> &mut Unit {
        self.watched.push(path);
        self
    }

    /// It writes `output`, which is part of its tile's grant.
    pub fn write(&mut self, output: RepoEntry) -> &mut Unit {
        self.outputs.push(output);
        self
    }

    /// Extra path this unit's worker may also edit during forward carry without claiming ownership
    /// of it for hand-edit routing or carry-record attribution.
    pub fn grant(&mut self, entry: RepoEntry) -> &mut Unit {
        self.extra_grants.push(entry);
        self
    }

    /// Its worker may edit `entry`, which other units of its layer may edit too, without claiming ownership of it: a grant that orders the tasks of units that edit one entry as a shared output does.
    pub fn edit(&mut self, entry: RepoEntry) -> &mut Unit {
        self.extra_grants.push(entry.clone());
        self.edits.push(entry);
        self
    }

    /// It holds `output`, which only its layer's land writes: no task may write it, and a person's edit of it reaches the unit as an edit of an output it writes.
    pub fn land(&mut self, output: RepoEntry) -> &mut Unit {
        self.landed.push(output);
        self
    }

    /// A file under `output` shows its content already exists, so a part no carry reached is imported.
    pub fn find(&mut self, output: RepoEntry) -> &mut Unit {
        self.found.push(output);
        self
    }

    /// It waits on the unit `unit` of the upstream layer `layer` of the same deliverable.
    pub fn wait_on(&mut self, layer: LayerName, unit: UnitKey) -> &mut Unit {
        self.waits_on.push((layer, unit));
        self
    }

    /// It runs after, and follows, the unit `unit` of the upstream layer `layer` of the same deliverable.
    pub fn follow(&mut self, layer: LayerName, unit: UnitKey) -> &mut Unit {
        self.follows.push((layer, unit));
        self
    }

    /// It imports `path`, a file no carry reached in a part a carry did reach.
    pub fn import_new(&mut self, path: RepoPath) -> &mut Unit {
        self.new.push(path);
        self
    }

    /// It imports the loss of `path`, a file it lists that a carry wrote and the tree now lacks.
    pub fn import_gone(&mut self, path: RepoPath) -> &mut Unit {
        self.gone.push(path);
        self
    }

    /// Its size is `size`, as a tile's room counts it, at least one; a layer that measures sizes it again.
    pub fn sized(&mut self, size: usize) -> &mut Unit {
        self.size = size.max(1);
        self
    }
}

impl StatedUnit for Unit {
    fn reads(&self) -> &[(PartKey, PartRead)] {
        &self.reads
    }

    fn also(&self) -> &[StaleLine] {
        &self.also
    }

    fn watched(&self) -> &[RepoPath] {
        &self.watched
    }

    fn outputs(&self) -> &[RepoEntry] {
        &self.outputs
    }

    fn extra_grants(&self) -> &[RepoEntry] {
        &self.extra_grants
    }

    fn edits(&self) -> &[RepoEntry] {
        &self.edits
    }

    fn landed(&self) -> &[RepoEntry] {
        &self.landed
    }

    fn waits_on(&self) -> &[(LayerName, UnitKey)] {
        &self.waits_on
    }

    fn follows(&self) -> &[(LayerName, UnitKey)] {
        &self.follows
    }

    fn found(&self) -> &[RepoEntry] {
        &self.found
    }

    fn new_files(&self) -> &[RepoPath] {
        &self.new
    }

    fn gone(&self) -> &[RepoPath] {
        &self.gone
    }

    fn size(&self) -> usize {
        self.size
    }
}

/// A place in a layer's tree below its top: a unit at a leaf, a durable part above the leaves
/// spelled by its layer, or a transparent packing group, with what lies under it in source order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitTree {
    /// A leaf, which is a unit.
    Unit(UnitKey),
    /// A durable part above the leaves, such as a module's folder or a page's section.
    Part(UnitKey, Vec<UnitTree>),
    /// A transparent packing group that keeps cohesive siblings together during fresh tiling
    /// without persisting a group key into settled tiles.
    Group(Vec<UnitTree>),
}

impl UnitTree {
    /// Adds the key of each unit and of each part the tree states to `units` and `parts`, in source order.
    fn list<'t>(&'t self, units: &mut Vec<&'t UnitKey>, parts: &mut Vec<&'t UnitKey>) {
        let within = match self {
            UnitTree::Unit(key) => return units.push(key),
            UnitTree::Part(key, within) => {
                parts.push(key);
                within
            }
            UnitTree::Group(within) => within,
        };
        for tree in within {
            tree.list(units, parts);
        }
    }
}

/// The first of `keys` that stands there more than once.
fn repeated<'k>(keys: &[&'k UnitKey]) -> Option<&'k UnitKey> {
    let mut once = BTreeSet::new();
    let again: BTreeSet<_> = keys.iter().filter(|key| !once.insert(**key)).collect();
    keys.iter().find(|key| again.contains(key)).copied()
}

/// A layer's units over one deliverable, as it states them in source order. The engine makes the stage's work from it: the tree's top, each unit's inputs and the tiles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Units {
    tree: Vec<UnitTree>,
    units: BTreeMap<UnitKey, Unit>,
}

impl Units {
    /// No unit, which the engine hands a layer to state its units into.
    pub(crate) fn new() -> Units {
        Units::default()
    }

    /// The unit `key`, a leaf after those stated so far; stated again on one level, the same leaf.
    pub fn unit(&mut self, key: UnitKey) -> &mut Unit {
        let is_leaf = |tree: &UnitTree| matches!(tree, UnitTree::Unit(own) if *own == key);
        if !self.units.contains_key(&key) || !self.tree.iter().rev().any(is_leaf) {
            self.tree.push(UnitTree::Unit(key.clone()));
        }
        self.units.entry(key).or_insert_with(Unit::new)
    }

    /// The part `key` above the leaves, after those stated so far, holding the units and parts `within` states.
    pub fn part(&mut self, key: UnitKey, within: impl FnOnce(&mut Units)) {
        let mut inner = Units::new();
        within(&mut inner);
        self.units.append(&mut inner.units);
        self.tree.push(UnitTree::Part(key, inner.tree));
    }

    /// A transparent packing group after those stated so far, holding the units and parts `within`
    /// states so fresh tiling keeps them together when they fit within a tile's room, without
    /// persisting a group key into settled tiles.
    pub fn group(&mut self, within: impl FnOnce(&mut Units)) {
        let mut inner = Units::new();
        within(&mut inner);
        self.units.append(&mut inner.units);
        self.tree.push(UnitTree::Group(inner.tree));
    }

    /// The unit that is a leaf of the tree in two places, else the part that stands in two.
    pub(crate) fn stated_twice(&self) -> Option<&UnitKey> {
        let (mut units, mut parts) = (Vec::new(), Vec::new());
        for tree in &self.tree {
            tree.list(&mut units, &mut parts);
        }
        repeated(&units).or_else(|| repeated(&parts))
    }

    /// The tree and each unit by key, which the engine's face hands its work.
    pub(crate) fn into_parts(self) -> (Vec<UnitTree>, BTreeMap<UnitKey, Unit>) {
        (self.tree, self.units)
    }
}
