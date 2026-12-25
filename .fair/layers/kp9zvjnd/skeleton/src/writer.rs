//! The one writer of what a lift adds, and the names it gives. Every
//! declaration and row goes through one of its entries: [`Writer::item`] for
//! an item's node with its tie row, [`Writer::effect`] for an effect tied to
//! its parameters (which [`Writer::calls`] and [`Writer::calls_when`] update
//! directly), [`Writer::carries`] for a row tying an item to an existing or
//! nested node, [`Writer::node`] for a node of no item, [`Writer::keyed`] for
//! keyed nodes such as outside types, [`Writer::line`] for a folder's line,
//! and [`Writer::touch`] for an empty file. A record that states less than
//! the code holds takes the mark [`Writer::open`] gives. A node takes the
//! first of its names its folder leaves free. A node
//! that stands for one thing wherever it is written, as a fact or an outside
//! type, is the node its folder already holds of that name where there is one,
//! and is not written again.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{DesignPath, FolderPath, Name, NodePath};
use fair_code::ItemKey;
use fair_lang::{Design, MadeCall, MadeLine, MadeVia};

use crate::heads::{Called, Params};
use crate::{LeftOut, LiftError, LiftReach, LiftTie, Lifted, Unlifted};

/// The std module whose `below` marks an open record, and the name its `use` line brings into a folder.
pub(crate) static BELOW_MODULE: Name = fair_base::fixed!(Name, "world");

/// What a lift adds, file by file, and the names each folder holds.
pub(crate) struct Writer {
    names: Names,
    files: BTreeMap<DesignPath, Blocks>,
    /// The nodes that carry each item, a row each, which a repeat of a row does not add to.
    ties: BTreeMap<ItemKey, BTreeSet<NodePath>>,
    /// The name each keyed node took, by its folder and the name it wanted.
    keyed: BTreeMap<(FolderPath, String), Name>,
    /// The folders whose files see [`BELOW_MODULE`].
    below: BTreeSet<FolderPath>,
    /// The files the design holds.
    held: BTreeSet<DesignPath>,
    /// The folders of crates the design carries, which a lift adds nothing to.
    carried: BTreeSet<FolderPath>,
    /// The carried folders the lift would add to.
    refused: BTreeSet<FolderPath>,
}

/// Where a node is written: its file, and how far in it stands, which says whether the writer marks it `pub`.
#[derive(Clone, Debug)]
pub(crate) struct WriteAt {
    pub(crate) file: DesignPath,
    pub(crate) reach: LiftReach,
}

impl WriteAt {
    /// The path in the design folder of the node `name` of its file, under the nodes `parents` from the
    /// top down.
    pub(crate) fn path(&self, parents: &[Name], name: Name) -> NodePath {
        todo!()
    }
}

/// An effect written into this writer, holding the slot where it was written
/// and the parameters its line gave it.
pub(crate) struct WrittenEffect {
    index: usize,
    params: Params,
}

/// A handle to one written effect's slot in the writer, which only
/// [`WrittenEffect`] gives.
#[derive(Clone)]
pub(crate) struct EffectSlot {
    file: DesignPath,
    index: usize,
    name: Name,
}

impl WrittenEffect {
    /// The parameters its line gave it.
    pub(crate) fn params(&self) -> &Params {
        todo!()
    }

    /// The handle to this effect's slot in the writer.
    pub(crate) fn slot(&self) -> EffectSlot {
        todo!()
    }
}

/// What one file gains: its folder's lines first, then its nodes.
#[derive(Default)]
struct Blocks {
    lines: Vec<MadeLine>,
    nodes: Vec<MadeLine>,
}

/// The names each folder holds, and those no folder gives a node.
struct Names {
    taken: BTreeMap<FolderPath, BTreeSet<Name>>,
    /// Std's core names, which every file sees, and [`BELOW_MODULE`].
    reserved: BTreeSet<Name>,
}

impl Writer {
    /// A writer of nothing yet over `design`, whose folders hold the names
    /// of its nodes and sub-folders.
    pub(crate) fn new(design: &Design) -> Writer {
        todo!()
    }

    /// Notes that `folder` and each folder above it exist.
    pub(crate) fn hold_folder(&mut self, folder: &FolderPath) {
        todo!()
    }

    /// Notes that `folder`'s files see `name`, as a `use` of a folder brings
    /// its name in.
    pub(crate) fn take(&mut self, folder: &FolderPath, name: Name) {
        todo!()
    }

    /// Whether `folder` holds a node or a folder named `name`.
    pub(crate) fn holds(&self, folder: &FolderPath, name: &Name) -> bool {
        todo!()
    }

    /// The name of a new node of `folder`: the first of `wanted` the folder
    /// leaves free, claimed, else the last with a number.
    pub(crate) fn fresh(&mut self, folder: &FolderPath, wanted: &[String]) -> Name {
        todo!()
    }

    /// Notes that the lift adds nothing to `folder`, a crate's the design
    /// carries.
    pub(crate) fn carry(&mut self, folder: FolderPath) {
        todo!()
    }

    /// Adds the node of the item `item` at `at`, marked `pub` as its reach says, with the row that ties
    /// it.
    pub(crate) fn item(&mut self, at: &WriteAt, item: ItemKey, made: MadeLine) {
        todo!()
    }

    /// Adds the effect of `item` at `params`'s home, marked `pub` as its reach
    /// says, with the row that ties it, and returns the handle through which
    /// its calls are later added.
    pub(crate) fn effect(
        &mut self,
        item: ItemKey,
        made: MadeLine,
        params: Params,
    ) -> WrittenEffect {
        todo!()
    }

    /// Adds the row that ties `item` to the node `node`, by its path in the design folder, which the lift
    /// writes or the design holds.
    pub(crate) fn carries(&mut self, node: NodePath, item: ItemKey) {
        todo!()
    }

    /// The first node this lift ties to `item`, by its path in the design folder.
    pub(crate) fn carrier(&self, item: &ItemKey) -> Option<&NodePath> {
        todo!()
    }

    /// Adds a node of no item at `at`, marked `pub` as its reach says, under a name `fresh` gave it.
    pub(crate) fn node(&mut self, at: &WriteAt, made: MadeLine) {
        todo!()
    }

    /// The mark that a record of `folder` states less than the code holds, whose module the folder's
    /// file imports from now on; none where a node or a folder the design holds has the module's name,
    /// which no `use` line may then bring in.
    pub(crate) fn open(&mut self, folder: &FolderPath) -> Option<MadeVia> {
        todo!()
    }

    /// The node of `file`'s folder that stands for the thing `wanted` names wherever it is written:
    /// of `wanted` and then `wanted` with each number, the first the folder holds that `fits`, else
    /// the first left free, under which `make` writes it.
    pub(crate) fn keyed(
        &mut self,
        file: &DesignPath,
        wanted: &str,
        fits: impl Fn(&Name) -> bool,
        make: impl FnOnce(&mut Writer, Name) -> MadeLine,
    ) -> Name {
        todo!()
    }

    /// Ends the effect `called` is bound to in `do` and its calls.
    pub(crate) fn calls(&mut self, called: Called) {
        todo!()
    }

    /// Puts under the effect `called` is bound to its rule
    /// `<name>_calls_when_ok`, that it makes those calls where its result is
    /// `ok`.
    pub(crate) fn calls_when(&mut self, called: Called) {
        todo!()
    }

    /// Adds a boolean hole function `<name>_may_call_when` and puts under the
    /// effect `called` is bound to its rule `<name>_may_call` guarded by that
    /// function.
    pub(crate) fn calls_may(&mut self, called: Called) {
        todo!()
    }

    /// Rewrites with `change` the written effect at `effect`.
    fn change(&mut self, effect: &EffectSlot, change: impl FnOnce(MadeLine) -> MadeLine) {
        todo!()
    }

    /// Adds a line of `file`'s folder: a `use` line, or its deliverable.
    pub(crate) fn line(&mut self, file: &DesignPath, made: MadeLine) {
        todo!()
    }

    /// Notes that `file` is written, though it gains nothing, where the
    /// design holds no such file.
    pub(crate) fn touch(&mut self, file: &DesignPath) {
        todo!()
    }

    /// What the lift adds beside `left_out`, which it does not add, or the carried folders it would
    /// add to.
    pub(crate) fn finish(self, left_out: Vec<LeftOut>) -> Result<Lifted, LiftError> {
        todo!()
    }

    fn add(&mut self, file: &DesignPath, made: MadeLine) -> usize {
        todo!()
    }

    /// Notes a refusal where `file` is of a carried folder.
    fn refuse(&mut self, file: &DesignPath) {
        todo!()
    }
}

impl Names {
    /// The names `design` holds in each folder, and those no folder gives a node.
    fn of(design: &Design) -> Names {
        todo!()
    }

    fn hold_folder(&mut self, folder: &FolderPath) {
        todo!()
    }

    fn holds(&self, folder: &FolderPath, name: &Name) -> bool {
        todo!()
    }

    /// Whether `folder` leaves `name` free. A reserved name, and a top
    /// folder's name, which a reference from the folder starts at, are not
    /// free.
    fn free(&self, folder: &FolderPath, name: &Name) -> bool {
        todo!()
    }

    /// The name [`unused`] picks of `wanted` among those `folder` leaves
    /// free, claimed.
    fn claim(&mut self, folder: &FolderPath, wanted: &[String]) -> Name {
        todo!()
    }
}

/// The module of std that declares the mark of an open record, by its path.
fn below_module() -> FolderPath {
    todo!()
}

/// The first of `wanted` that reads as a name and is `free`, else the last that reads as one with
/// the first number that is; `fallback` stands for them where none reads as a name.
pub(crate) fn unused(wanted: &[String], fallback: Name, free: impl Fn(&Name) -> bool) -> Name {
    todo!()
}

/// `name` with each number from 2 on.
fn numbered(name: &Name) -> impl Iterator<Item = Name> + use<> {
    todo!()
}

/// The name `text` is, with a leading `_` given a letter.
pub(crate) fn word(text: &str) -> Option<Name> {
    todo!()
}
