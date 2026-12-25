//! The one writer of what a lift adds, and the names it gives. Every
//! declaration and row goes through one of its entries: [`Writer::item`] for
//! an item's node with its tie row, [`Writer::effect`] for an effect tied to
//! its parameters (which [`Writer::calls`] and [`Writer::calls_when`] update
//! directly), [`Writer::carries`] for a row tying an item to an existing or
//! nested node, [`Writer::node`] for a node of no item, [`Writer::keyed`] and
//! [`Writer::keyed`] for keyed nodes such as outside types,
//! [`Writer::line`] for a folder's line, and [`Writer::touch`] for an empty
//! file. A node takes the first of its names its folder leaves free. A node
//! that stands for one thing wherever it is written, as a fact or an outside
//! type, is the node its folder already holds of that name where there is one,
//! and is not written again.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{DesignPath, FolderPath, Name, NodePath};
use fair_code::ItemKey;
use fair_lang::{Design, MadeCall, MadeLine};

use crate::heads::{Called, Params};
use crate::{LiftError, LiftReach, LiftTie, Lifted, Unlifted};

/// What a lift adds, file by file, and the names each folder holds.
pub(crate) struct Writer {
    names: Names,
    files: BTreeMap<DesignPath, Blocks>,
    /// The nodes that carry each item, a row each, which a repeat of a row does not add to.
    ties: BTreeMap<ItemKey, BTreeSet<NodePath>>,
    /// The name each keyed node took, by its folder and the name it wanted.
    keyed: BTreeMap<(FolderPath, String), Name>,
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
    /// The path from the design folder of the node `name` of its file, under the nodes `parents` from the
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

/// The names each folder holds, and those every file sees.
struct Names {
    taken: BTreeMap<FolderPath, BTreeSet<Name>>,
    core: BTreeSet<Name>,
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

    /// Adds the row that ties `item` to the node `node`, by its path from the design folder, which the lift
    /// writes or the design holds.
    pub(crate) fn carries(&mut self, node: NodePath, item: ItemKey) {
        self.ties.entry(item).or_default().insert(node);
    }

    /// The first node this lift ties to `item`, by its path from the design folder.
    pub(crate) fn carrier(&self, item: &ItemKey) -> Option<&NodePath> {
        self.ties.get(item)?.iter().next()
    }

    /// Adds a node of no item at `at`, marked `pub` as its reach says, under a name `fresh` gave it.
    pub(crate) fn node(&mut self, at: &WriteAt, made: MadeLine) {
        self.add(&at.file, at.reach.mark(made));
    }

    /// The node `wanted` of `file`'s folder that stands for one thing
    /// wherever it is written: the one the folder holds, else the one
    /// `make` writes under the name it is given.
    pub(crate) fn keyed(
        &mut self,
        file: &DesignPath,
        wanted: &str,
        make: impl FnOnce(Name) -> MadeLine,
    ) -> Name {
        let key = (file.folder().clone(), wanted.to_owned());
        if let Some(written) = self.keyed.get(&key) {
            return written.clone();
        }
        let held = word(wanted).filter(|name| self.holds(file.folder(), name));
        let name = if let Some(held) = held {
            held
        } else {
            let name = self.fresh(file.folder(), &[wanted.to_owned()]);
            self.add(file, make(name.clone()));
            name
        };
        self.keyed.insert(key, name.clone());
        name
    }

    /// Ends the effect `called` is bound to in `do` and its calls.
    pub(crate) fn calls(&mut self, called: Called) {
        let (effect, paths) = called.into_parts();
        let calls = paths.into_iter().map(MadeCall::effect).collect();
        self.change(&effect, |line| line.calling(calls));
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

    /// What the lift adds, or the carried folders it would add to.
    pub(crate) fn finish(self) -> Result<Lifted, LiftError> {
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
        Ok(Lifted { files, ties })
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
    /// The names `design` holds in each folder, and std's core names.
    fn of(design: &Design) -> Names {
        let mut names = Names {
            taken: BTreeMap::new(),
            core: BTreeSet::new(),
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
                names.core.extend(module.names().cloned());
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

    /// The first of `wanted` that `folder` leaves free, claimed; else the
    /// last with a number. A name std's core gives every file, and a top
    /// folder's name, which a reference from the folder starts at, are not
    /// free.
    fn claim(&mut self, folder: &FolderPath, wanted: &[String]) -> Name {
        let top = FolderPath::top();
        let free = |name: &Name, names: &Names| {
            !names.holds(folder, name) && !names.holds(&top, name) && !names.core.contains(name)
        };
        let chosen = (wanted.iter())
            .filter_map(|text| word(text))
            .find(|name| free(name, self))
            .or_else(|| {
                let last = wanted.last().and_then(|text| word(text))?;
                (2..)
                    .map(|n| word(&format!("{last}_{n}")))
                    .find_map(|name| name.filter(|name| free(name, self)))
            })
            .unwrap_or(fair_base::fixed!(Name, "unnamed"));
        (self.taken.entry(folder.clone()).or_default()).insert(chosen.clone());
        chosen
    }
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
