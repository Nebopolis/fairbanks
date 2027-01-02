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

/// The std module whose `below` marks an open record, and the name its `use` line brings into a file.
pub(crate) static BELOW_MODULE: Name = fair_base::fixed!(Name, "world");

/// The std module whose `wire` and `wire_name` mark wire spellings, and the name its `use` line brings into a file.
pub(crate) static WIRE_MODULE: Name = fair_base::fixed!(Name, "wire");

/// The std module whose `path` record represents file paths, and the name its `use` line brings into a file.
pub(crate) static PATHS_MODULE: Name = fair_base::fixed!(Name, "paths");

/// The words of the language. Alone each is that word, so no node and no
/// parameter is named by one; a field is, since it is read of its record.
pub(crate) static WORDS: [Name; 5] = [
    fair_base::fixed!(Name, "self"),
    fair_base::fixed!(Name, "result"),
    fair_base::fixed!(Name, "input"),
    fair_base::fixed!(Name, "answer"),
    fair_base::fixed!(Name, "this"),
];

/// What a lift adds, file by file, and the names each folder holds.
pub(crate) struct Writer {
    names: Names,
    files: BTreeMap<DesignPath, Blocks>,
    /// The nodes that carry each item, a row each, which a repeat of a row does not add to.
    ties: BTreeMap<ItemKey, BTreeSet<NodePath>>,
    /// The name each keyed node took, by its folder and the name it wanted.
    keyed: BTreeMap<(FolderPath, String), Name>,
    /// The files this lift gives an import of [`BELOW_MODULE`].
    below: BTreeSet<DesignPath>,
    /// The files this lift gives an import of [`WIRE_MODULE`].
    wire: BTreeSet<DesignPath>,
    /// The files this lift gives an import of [`PATHS_MODULE`].
    paths: BTreeSet<DesignPath>,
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
        let above = (self.file.folder().names().iter()).chain(parents).cloned();
        NodePath::under(above, name)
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
        &self.params
    }

    /// The handle to this effect's slot in the writer.
    pub(crate) fn slot(&self) -> EffectSlot {
        let home = self.params.home();
        EffectSlot {
            file: home.node.file.clone(),
            index: self.index,
            name: home.name.clone(),
        }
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
    /// Std's core names, which every file sees, [`BELOW_MODULE`], [`WIRE_MODULE`],
    /// [`PATHS_MODULE`], and [`WORDS`].
    reserved: BTreeSet<Name>,
}

impl Writer {
    /// A writer of nothing yet over `design`, whose folders hold the names
    /// of its nodes and sub-folders.
    pub(crate) fn new(design: &Design) -> Writer {
        Writer {
            names: Names::of(design),
            files: BTreeMap::new(),
            ties: BTreeMap::new(),
            keyed: BTreeMap::new(),
            below: BTreeSet::new(),
            wire: BTreeSet::new(),
            paths: BTreeSet::new(),
            held: design.files().paths().cloned().collect(),
            carried: BTreeSet::new(),
            refused: BTreeSet::new(),
        }
    }

    /// Notes that `folder` and each folder above it exist.
    pub(crate) fn hold_folder(&mut self, folder: &FolderPath) {
        self.names.hold_folder(folder);
    }

    /// Notes that `folder`'s files see `name`, as a `use` of a folder brings
    /// its name in.
    pub(crate) fn take(&mut self, folder: &FolderPath, name: Name) {
        self.names
            .taken
            .entry(folder.clone())
            .or_default()
            .insert(name);
    }

    /// Whether `folder` holds a node or a folder named `name`.
    pub(crate) fn holds(&self, folder: &FolderPath, name: &Name) -> bool {
        self.names.holds(folder, name)
    }

    /// The name of a new node of `folder`: the first of `wanted` the folder
    /// leaves free, claimed, else the last with a number.
    pub(crate) fn fresh(&mut self, folder: &FolderPath, wanted: &[String]) -> Name {
        self.names.claim(folder, wanted)
    }

    /// Notes that the lift adds nothing to `folder`, a crate's the design
    /// carries.
    pub(crate) fn carry(&mut self, folder: FolderPath) {
        self.carried.insert(folder);
    }

    /// Adds the node of the item `item` at `at`, marked `pub` as its reach says, with the row that ties
    /// it.
    pub(crate) fn item(&mut self, at: &WriteAt, item: ItemKey, made: MadeLine) {
        if let Some(name) = made.name() {
            let node = at.path(&[], name.clone());
            self.carries(node, item);
        }
        self.add(&at.file, at.reach.mark(made));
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
        let at = &params.home().node;
        if let Some(name) = made.name() {
            let node = at.path(&[], name.clone());
            self.carries(node, item);
        }
        let index = self.add(&at.file, at.reach.mark(made));
        WrittenEffect { index, params }
    }

    /// Adds the row that ties `item` to the node `node`, by its path in the design folder, which the lift
    /// writes or the design holds.
    pub(crate) fn carries(&mut self, node: NodePath, item: ItemKey) {
        self.ties.entry(item).or_default().insert(node);
    }

    /// The first node this lift ties to `item`, by its path in the design folder.
    pub(crate) fn carrier(&self, item: &ItemKey) -> Option<&NodePath> {
        self.ties.get(item)?.iter().next()
    }

    /// Adds a node of no item at `at`, marked `pub` as its reach says, under a name `fresh` gave it.
    pub(crate) fn node(&mut self, at: &WriteAt, made: MadeLine) {
        self.add(&at.file, at.reach.mark(made));
    }

    /// The mark that a record of `file` states less than the code holds, whose module the file imports
    /// from now on; none where a node or a folder the design holds has the module's name, which no
    /// `use` line may then bring in.
    pub(crate) fn open(&mut self, file: &DesignPath) -> Option<MadeVia> {
        let hidden = |at: &FolderPath| self.holds(at, &BELOW_MODULE);
        if hidden(file.folder()) || hidden(&FolderPath::top()) {
            return None;
        }
        if self.below.insert(file.clone()) {
            self.line(file, MadeLine::import(below_module()));
        }
        let below = NodePath::under([BELOW_MODULE.clone()], fair_base::fixed!(Name, "below"));
        Some(MadeVia::new(below, Vec::new()))
    }

    /// Brings `std.wire` into `file` once so a `wire.*` mark resolves; returns `false` where a
    /// node or folder hides the module's name.
    pub(crate) fn use_wire(&mut self, file: &DesignPath) -> bool {
        let hidden = |at: &FolderPath| self.holds(at, &WIRE_MODULE);
        if hidden(file.folder()) || hidden(&FolderPath::top()) {
            return false;
        }
        if self.wire.insert(file.clone()) {
            self.line(file, MadeLine::import(wire_module()));
        }
        true
    }

    /// Brings `std.paths` into `file` once so `paths.path` resolves; returns `false` where a node
    /// or folder hides the module's name.
    pub(crate) fn use_paths(&mut self, file: &DesignPath) -> bool {
        let hidden = |at: &FolderPath| self.holds(at, &PATHS_MODULE);
        if hidden(file.folder()) || hidden(&FolderPath::top()) {
            return false;
        }
        if self.paths.insert(file.clone()) {
            self.line(file, MadeLine::import(paths_module()));
        }
        true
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
        let folder = file.folder();
        let key = (folder.clone(), wanted.to_owned());
        if let Some(written) = self.keyed.get(&key) {
            return written.clone();
        }
        let another = |name: &Name| {
            (self.keyed.iter()).any(|((at, _), written)| at == folder && written == name)
        };
        let ours = |name: &Name| self.holds(folder, name) && !another(name) && fits(name);
        // A thing whose name the design cannot spell has no name an earlier lift's node is known by.
        let held = word(wanted).and_then(|first| {
            std::iter::once(first.clone())
                .chain(numbered(&first))
                .find(|name| ours(name) || self.names.free(folder, name))
                .filter(ours)
        });
        let name = held.unwrap_or_else(|| {
            let name = self.fresh(folder, &[wanted.to_owned()]);
            let line = make(self, name.clone());
            self.add(file, line);
            name
        });
        self.keyed.insert(key, name.clone());
        name
    }

    /// Ends the effect `called` is bound to in `do` and its calls.
    pub(crate) fn calls(&mut self, called: Called) {
        let (effect, paths) = called.into_parts();
        let calls = paths.into_iter().map(MadeCall::effect).collect();
        self.change(&effect, |line| line.calling(calls));
    }

    /// Puts under the effect `called` is bound to its rule `<name>_calls`,
    /// that it makes those calls.
    pub(crate) fn calls_always(&mut self, called: Called) {
        let (effect, paths) = called.into_parts();
        let Some(rule) = word(&format!("{}_calls", effect.name)) else {
            return;
        };
        self.change(&effect, |line| line.calling_always(rule, paths));
    }

    /// Puts under the effect `called` is bound to its rule
    /// `<name>_calls_when_ok`, that it makes those calls where its result is
    /// `ok`.
    pub(crate) fn calls_when(&mut self, called: Called) {
        let (effect, paths) = called.into_parts();
        let Some(rule) = word(&format!("{}_calls_when_ok", effect.name)) else {
            return;
        };
        let ok = fair_base::fixed!(Name, "ok");
        self.change(&effect, |line| line.calling_when(rule, ok, paths));
    }

    /// Adds a boolean hole function `<name>_may_call_when` and puts under the
    /// effect `called` is bound to its rule `<name>_may_call` guarded by that
    /// function.
    pub(crate) fn calls_may(&mut self, called: Called) {
        let (effect, paths) = called.into_parts();
        let Some(rule) = word(&format!("{}_may_call", effect.name)) else {
            return;
        };
        let wanted = format!("{}_may_call_when", effect.name);
        let guard = self.fresh(effect.file.folder(), &[wanted]);
        self.add(&effect.file, MadeLine::bool_hole_fn(guard.clone(), true));
        let guard = NodePath::under([], guard);
        self.change(&effect, |line| line.calling_if(rule, guard, paths));
    }

    /// Rewrites with `change` the written effect at `effect`.
    fn change(&mut self, effect: &EffectSlot, change: impl FnOnce(MadeLine) -> MadeLine) {
        if let Some(line) = self
            .files
            .get_mut(&effect.file)
            .and_then(|blocks| blocks.nodes.get_mut(effect.index))
        {
            *line = change(line.clone());
        }
    }

    /// Adds a line of `file`'s folder: a `use` line, or its deliverable.
    pub(crate) fn line(&mut self, file: &DesignPath, made: MadeLine) {
        self.refuse(file);
        self.files.entry(file.clone()).or_default().lines.push(made);
    }

    /// Notes that `file` is written, though it gains nothing, where the
    /// design holds no such file.
    pub(crate) fn touch(&mut self, file: &DesignPath) {
        if !self.held.contains(file) {
            self.files.entry(file.clone()).or_default();
        }
    }

    /// What the lift adds beside `left_out`, which it does not add, or the carried folders it would
    /// add to.
    pub(crate) fn finish(self, left_out: Vec<LeftOut>) -> Result<Lifted, LiftError> {
        if !self.refused.is_empty() {
            return Err(Unlifted::Carried(self.refused.into_iter().collect()).into());
        }
        let files = (self.files.into_iter())
            .map(|(file, blocks)| {
                let mut added = blocks.lines;
                added.extend(blocks.nodes);
                (file, added)
            })
            .collect();
        let ties = (self.ties.into_iter())
            .flat_map(|(item, nodes)| {
                (nodes.into_iter()).map(move |node| LiftTie {
                    node,
                    item: item.clone(),
                })
            })
            .collect();
        Ok(Lifted {
            files,
            ties,
            left_out,
        })
    }

    fn add(&mut self, file: &DesignPath, made: MadeLine) -> usize {
        self.refuse(file);
        let nodes = &mut self.files.entry(file.clone()).or_default().nodes;
        let index = nodes.len();
        nodes.push(made);
        index
    }

    /// Notes a refusal where `file` is of a carried folder.
    fn refuse(&mut self, file: &DesignPath) {
        if self.carried.contains(file.folder()) {
            self.refused.insert(file.folder().clone());
        }
    }
}

impl Names {
    /// The names `design` holds in each folder, and those no folder gives a node.
    fn of(design: &Design) -> Names {
        let mut names = Names {
            taken: BTreeMap::new(),
            reserved: [&BELOW_MODULE, &WIRE_MODULE, &PATHS_MODULE]
                .into_iter()
                .chain(&WORDS)
                .cloned()
                .collect(),
        };
        for part in design.parts() {
            if let Some(node) = part.as_node()
                && node.parent.is_none()
                && let Some(path) = node.label.path()
            {
                let folder = part.file.folder().clone();
                (names.taken.entry(folder).or_default()).insert(path.last().clone());
            }
        }
        for file in design.files().paths() {
            names.hold_folder(file.folder());
        }
        for module in design.std().names() {
            if module.module.as_str() == "core" {
                names.reserved.extend(module.names().cloned());
            }
        }
        names
    }

    fn hold_folder(&mut self, folder: &FolderPath) {
        let steps = folder.names();
        for at in 1..=steps.len() {
            let parent = FolderPath::of(steps[..at - 1].iter().cloned());
            (self.taken.entry(parent).or_default()).insert(steps[at - 1].clone());
        }
    }

    fn holds(&self, folder: &FolderPath, name: &Name) -> bool {
        self.taken
            .get(folder)
            .is_some_and(|held| held.contains(name))
    }

    /// Whether `folder` leaves `name` free. A reserved name, and a top
    /// folder's name, which a reference from the folder starts at, are not
    /// free.
    fn free(&self, folder: &FolderPath, name: &Name) -> bool {
        !self.holds(folder, name)
            && !self.holds(&FolderPath::top(), name)
            && !self.reserved.contains(name)
    }

    /// The name [`unused`] picks of `wanted` among those `folder` leaves
    /// free, claimed.
    fn claim(&mut self, folder: &FolderPath, wanted: &[String]) -> Name {
        let unnamed = fair_base::fixed!(Name, "unnamed");
        let chosen = unused(wanted, unnamed, |name| self.free(folder, name));
        (self.taken.entry(folder.clone()).or_default()).insert(chosen.clone());
        chosen
    }
}

/// The module of std that declares the mark of an open record, by its path.
pub(crate) fn below_module() -> FolderPath {
    FolderPath::of([fair_base::fixed!(Name, "std"), BELOW_MODULE.clone()])
}

/// The module of std that declares wire-spelling marks, by its path.
pub(crate) fn wire_module() -> FolderPath {
    FolderPath::of([fair_base::fixed!(Name, "std"), WIRE_MODULE.clone()])
}

/// The module of std that declares the `path` record, by its path.
pub(crate) fn paths_module() -> FolderPath {
    FolderPath::of([fair_base::fixed!(Name, "std"), PATHS_MODULE.clone()])
}

/// The first of `wanted` that reads as a name and is `free`, else the last that reads as one with
/// the first number that is; `fallback` stands for them where none reads as a name.
pub(crate) fn unused(wanted: &[String], fallback: Name, free: impl Fn(&Name) -> bool) -> Name {
    let mut names: Vec<Name> = wanted.iter().filter_map(|text| word(text)).collect();
    if names.is_empty() {
        names.push(fallback.clone());
    }
    let last = names.last().unwrap_or(&fallback);
    (names.iter().cloned().chain(numbered(last)))
        .find(|name| free(name))
        .unwrap_or(fallback)
}

/// `name` with each number from 2 on.
fn numbered(name: &Name) -> impl Iterator<Item = Name> + use<> {
    let name = name.clone();
    (2_u32..).filter_map(move |n| word(&format!("{name}_{n}")))
}

/// The name `text` is, with a leading `_` given a letter.
pub(crate) fn word(text: &str) -> Option<Name> {
    let text = if text.starts_with('_') {
        format!("n{text}")
    } else {
        text.to_owned()
    };
    text.parse().ok()
}
