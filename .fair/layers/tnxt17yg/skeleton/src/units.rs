use std::borrow::Cow;
use std::collections::BTreeMap;
use std::str::FromStr;

use fair_base::{InDeliverable, PartKey, RepoEntry, RepoPath, SavedWord, Unparsed, Word as _};
use fair_lang::LayerName;

use crate::engine::StatedUnit;

/// A unit of a layer's work, spelled by its layer: what the carry record keeps a digest for and a tile owns. One line with no tab, saved and sent as its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, SavedWord, fair_base::Leaf)]
pub struct UnitKey(#[parts(text)] Cow<'static, str>);

/// Whether `text` spells a key: not empty, and holding no tab or line break.
const fn is_key(text: &str) -> bool {
    todo!()
}

impl UnitKey {
    /// The key `text` spells, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> UnitKey {
        todo!()
    }

    /// The key of a unit of the design part `part`, spelled as the part's word, which is one line with no tab.
    #[must_use]
    pub fn of_part(part: &PartKey) -> UnitKey {
        todo!()
    }

    /// The key of a unit of the file `file` under a deliverable's folder, spelled as its path, which is one line with no tab.
    #[must_use]
    pub fn of_file(file: &InDeliverable) -> UnitKey {
        todo!()
    }

    /// Its text, as the carry record writes it.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        todo!()
    }
}

/// The key a text spells: not empty, and holding no tab or line break.
impl FromStr for UnitKey {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<UnitKey, Unparsed> {
        todo!()
    }
}

/// Its text.
impl fair_base::Word for UnitKey {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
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
        todo!()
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
        todo!()
    }

    /// It reads the design part `part`, as `how` says.
    pub fn read(&mut self, part: PartKey, how: PartRead) -> &mut Unit {
        todo!()
    }

    /// The value `value`, such as a section's key or digest, stales it beside what it reads.
    pub fn stale_on(&mut self, value: &impl fair_base::Word) -> &mut Unit {
        todo!()
    }

    /// An edit, creation or deletion of this input triggers planning. State the effective
    /// value with [`Unit::stale_on`] so irrelevant changes leave this unit fresh.
    pub fn watch(&mut self, path: RepoPath) -> &mut Unit {
        todo!()
    }

    /// It writes `output`, which is part of its tile's grant.
    pub fn write(&mut self, output: RepoEntry) -> &mut Unit {
        todo!()
    }

    /// Extra path this unit's worker may also edit during forward carry without claiming ownership
    /// of it for hand-edit routing or carry-record attribution.
    pub fn grant(&mut self, entry: RepoEntry) -> &mut Unit {
        todo!()
    }

    /// Its worker may edit `entry`, which other units of its layer may edit too, without claiming ownership of it: a grant that orders the tasks of units that edit one entry as a shared output does.
    pub fn edit(&mut self, entry: RepoEntry) -> &mut Unit {
        todo!()
    }

    /// It holds `output`, which only its layer's land writes: no task may write it, and a person's edit of it reaches the unit as an edit of an output it writes.
    pub fn land(&mut self, output: RepoEntry) -> &mut Unit {
        todo!()
    }

    /// A file under `output` shows its content already exists, so a part no carry reached is imported.
    pub fn find(&mut self, output: RepoEntry) -> &mut Unit {
        todo!()
    }

    /// It waits on the unit `unit` of the upstream layer `layer` of the same deliverable.
    pub fn wait_on(&mut self, layer: LayerName, unit: UnitKey) -> &mut Unit {
        todo!()
    }

    /// It runs after, and follows, the unit `unit` of the upstream layer `layer` of the same deliverable.
    pub fn follow(&mut self, layer: LayerName, unit: UnitKey) -> &mut Unit {
        todo!()
    }

    /// It imports `path`, a file no carry reached in a part a carry did reach.
    pub fn import_new(&mut self, path: RepoPath) -> &mut Unit {
        todo!()
    }

    /// It imports the loss of `path`, a file it lists that a carry wrote and the tree now lacks.
    pub fn import_gone(&mut self, path: RepoPath) -> &mut Unit {
        todo!()
    }

    /// Its size is `size`, as a tile's room counts it, at least one; a layer that measures sizes it again.
    pub fn sized(&mut self, size: usize) -> &mut Unit {
        todo!()
    }
}

impl StatedUnit for Unit {
    fn reads(&self) -> &[(PartKey, PartRead)] {
        todo!()
    }

    fn also(&self) -> &[StaleLine] {
        todo!()
    }

    fn watched(&self) -> &[RepoPath] {
        todo!()
    }

    fn outputs(&self) -> &[RepoEntry] {
        todo!()
    }

    fn extra_grants(&self) -> &[RepoEntry] {
        todo!()
    }

    fn edits(&self) -> &[RepoEntry] {
        todo!()
    }

    fn landed(&self) -> &[RepoEntry] {
        todo!()
    }

    fn waits_on(&self) -> &[(LayerName, UnitKey)] {
        todo!()
    }

    fn follows(&self) -> &[(LayerName, UnitKey)] {
        todo!()
    }

    fn found(&self) -> &[RepoEntry] {
        todo!()
    }

    fn new_files(&self) -> &[RepoPath] {
        todo!()
    }

    fn gone(&self) -> &[RepoPath] {
        todo!()
    }

    fn size(&self) -> usize {
        todo!()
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

/// A layer's units over one deliverable, as it states them in source order. The engine makes the stage's work from it: the tree's top, each unit's inputs and the tiles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Units {
    tree: Vec<UnitTree>,
    units: BTreeMap<UnitKey, Unit>,
}

impl Units {
    /// No unit, which the engine hands a layer to state its units into.
    pub(crate) fn new() -> Units {
        todo!()
    }

    /// The unit `key`, a leaf after those stated so far; stated again, the same unit.
    pub fn unit(&mut self, key: UnitKey) -> &mut Unit {
        todo!()
    }

    /// The part `key` above the leaves, after those stated so far, holding the units and parts `within` states.
    pub fn part(&mut self, key: UnitKey, within: impl FnOnce(&mut Units)) {
        todo!()
    }

    /// A transparent packing group after those stated so far, holding the units and parts `within`
    /// states so fresh tiling keeps them together when they fit within a tile's room, without
    /// persisting a group key into settled tiles.
    pub fn group(&mut self, within: impl FnOnce(&mut Units)) {
        todo!()
    }

    /// The tree and each unit by key, which the engine's face hands its work.
    pub(crate) fn into_parts(self) -> (Vec<UnitTree>, BTreeMap<UnitKey, Unit>) {
        todo!()
    }
}
