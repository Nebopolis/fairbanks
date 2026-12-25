//! Which items a lift writes a node for, read from the code alone: the
//! exports of the scope's packages, the members of each type it lifts whole,
//! and each type their shapes name, less every item a row ties. Under
//! [`LiftReach::Inside`], an inside sweep ([`Plan::inside`]) then adds every
//! item declared by the scope's modules, the members of their impls, and each
//! type those shapes name.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Has, RepoDir, RepoPath};
use fair_code::{
    CodeFiles, CodeIdent, CodeItem, CodeSurface, ImplShape, ItemKey, ItemShape, Named, TypePath,
    item_kind,
};
use fair_ties::TiesAt;

use crate::{LiftReach, LiftScope};

/// What a lift writes nodes for. Only [`Plan::of`] makes one.
pub(crate) struct Plan<'a> {
    /// Each item it writes a node for, and how much of it.
    items: BTreeMap<ItemKey, Planned>,
    /// Each item it would write a node for but that a row ties, with the reach that node would have.
    tied: BTreeMap<ItemKey, LiftReach>,
    /// The type and the impl of each planned member of an impl.
    owners: BTreeMap<ItemKey, Owner<'a>>,
    /// Each impl of the root, with what its type and its trait name.
    impls: Vec<ImplAt<'a>>,
}

/// The impl a planned member belongs to: the type it is an impl of, and the impl block with
/// its shape.
pub(crate) struct Owner<'a> {
    pub(crate) ty: ItemKey,
    pub(crate) block: ItemKey,
    pub(crate) shape: &'a ImplShape,
}

/// How much of an item the lift writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Planned {
    /// Its node alone, not on its crate's surface: an item of a scoped package that only a lift inside plans.
    Inside,
    /// Its declaration alone, since a shape the lift writes names it.
    Declared,
    /// What its crate's root gives of it: a type with its methods.
    Whole,
}

impl Planned {
    /// How a reach plans an item of its own: whole on the surface, inside inside.
    fn of(reach: LiftReach) -> Planned {
        match reach {
            LiftReach::Surface => Planned::Whole,
            LiftReach::Inside => Planned::Inside,
        }
    }

    /// The reach of its node: inside for `Inside`, the surface for the others.
    fn reach(self) -> LiftReach {
        match self {
            Planned::Inside => LiftReach::Inside,
            Planned::Declared | Planned::Whole => LiftReach::Surface,
        }
    }
}

/// An impl of the root, with what its type and its trait name.
pub(crate) struct ImplAt<'a> {
    pub(crate) key: ItemKey,
    /// The block itself.
    item: &'a CodeItem,
    pub(crate) shape: &'a ImplShape,
    pub(crate) of: Option<ItemKey>,
    pub(crate) implements: Option<ItemKey>,
}

impl<'a> ImplAt<'a> {
    /// Each method of the block that is no test, by its key (`<Disk as Store>::read` in an impl of a
    /// trait), with its name.
    pub(crate) fn methods(&self) -> impl Iterator<Item = (ItemKey, &'a CodeIdent)> + '_ {
        (self.item.methods()).filter_map(|(member, _)| {
            if member.test() {
                return None;
            }
            let key = self.key.member(member)?;
            Some((key, member.name()?))
        })
    }
}

/// When the lift writes a node for an item of a kind.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Alone {
    /// Never on its own.
    Never,
    /// Wherever its crate's root gives it or a shape the lift writes names it.
    Named,
    /// Only where its crate's root gives it.
    ExportGives,
}

/// What the lift does with an item of a kind: when it writes a node for
/// it, whether it writes one for it as a member of an inherent impl of a
/// type it lifts, whether an effect that calls it
/// calls what it calls, and whether its home
/// holds a value record beside its node.
#[derive(Clone, Copy)]
struct Lifts {
    alone: Alone,
    member: bool,
    through: bool,
    value: bool,
}

/// One row per kind of item, each column a field of [`Lifts`].
macro_rules! lifts {
    ($($kind:ident: $alone:ident, $member:literal, $through:literal, $value:literal;)*) => {$(
        impl Has<Lifts> for item_kind::$kind {
            const FACTS: Lifts = Lifts {
                alone: Alone::$alone,
                member: $member,
                through: $through,
                value: $value,
            };
        }
    )*};
}

lifts! {
    Function: ExportGives, true, true, false;
    Method: Never, true, true, false;
    Test: Never, false, false, false;
    Struct: Named, false, false, false;
    Union: Named, false, false, false;
    Enum: Named, false, false, false;
    Variant: Never, false, false, false;
    Trait: Named, false, false, true;
    Impl: Never, false, false, false;
    TypeAlias: Named, false, false, false;
    Const: ExportGives, true, false, false;
    Static: ExportGives, false, false, false;
    Module: Never, false, false, false;
    Macro: Never, false, false, false;
    MacroCall: Never, false, false, false;
    ExternBlock: Never, false, false, false;
    Use: Never, false, false, false;
    Other: Never, false, false, false;
}

/// Whether an effect that calls `item`, of which the lift writes no node,
/// calls what it calls: a function's or a method's body runs in its
/// caller's step.
pub(crate) fn calls_through(item: &CodeItem) -> bool {
    item.kind().facts::<Lifts>().through && !item.test()
}

/// Whether `item`'s home holds a value record beside its interface: a trait's, which stands
/// for `dyn T` and `impl T`.
pub(crate) fn holds_value(item: &CodeItem) -> bool {
    item.kind().facts::<Lifts>().value
}

/// What the plan reads.
struct Reading<'a> {
    code: &'a CodeFiles,
    surface: &'a CodeSurface,
    ties: &'a TiesAt,
}

impl Reading<'_> {
    fn tied(&self, key: &ItemKey) -> bool {
        self.ties.ties_item(key)
    }
}

impl<'a> Plan<'a> {
    /// What lifting `scope`, whose packages are `scoped`, writes nodes for,
    /// read from `code` through `surface`, each item a row of `ties` ties
    /// left out.
    pub(crate) fn of(
        code: &'a CodeFiles,
        surface: &'a CodeSurface,
        ties: &'a TiesAt,
        scope: &LiftScope,
        reach: LiftReach,
        scoped: &[RepoDir],
    ) -> Plan<'a> {
        let reading = Reading {
            code,
            surface,
            ties,
        };
        let mut plan = Plan {
            items: BTreeMap::new(),
            tied: BTreeMap::new(),
            owners: BTreeMap::new(),
            impls: impls(&reading),
        };
        for dir in scoped {
            let Some(package) = surface.package(dir) else {
                continue;
            };
            if package.proc_macro {
                continue;
            }
            for export in &package.exports {
                if let Named::Item(key) = &export.named
                    && package_dir(reading.surface, key.path()).as_ref() == Some(dir)
                    && scope.holds(dir, key.path())
                    && reading
                        .code
                        .item(key)
                        .is_none_or(|item| item.shape().is_some())
                {
                    plan.want(&reading, key, Planned::Whole);
                }
            }
        }
        plan.members(&reading, LiftReach::Surface, |_| true);
        // The surface closes first, over tied and untied items alike, so any type named by a
        // tied surface node is on the surface before the inside sweep plans it unexported.
        plan.close(&reading, scoped);
        if reach == LiftReach::Inside {
            plan.inside(&reading, scope, scoped);
            plan.close(&reading, scoped);
        }
        let (held, items) =
            (std::mem::take(&mut plan.items).into_iter()).partition(|(key, _)| reading.tied(key));
        plan.items = items;
        plan.tied = BTreeMap::into_iter(held)
            .map(|(key, planned)| (key, Planned::reach(planned)))
            .collect();
        plan.owners.retain(|key, _| !reading.tied(key));
        plan
    }

    /// Plans every item the modules of each file of the scoped packages' crates declare, those the scope holds, as `Planned::Inside`, then the members of their impls.
    fn inside(&mut self, reading: &Reading<'_>, scope: &LiftScope, scoped: &[RepoDir]) {
        let mut held: BTreeSet<&RepoPath> = BTreeSet::new();
        for dir in scoped {
            let Some(package) = reading.surface.package(dir) else {
                continue;
            };
            if package.proc_macro {
                continue;
            }
            held.extend(package.modules.iter().filter(|path| scope.holds(dir, path)));
        }
        for &path in &held {
            let Some(items) = reading.code.file(path).and_then(|file| file.items()) else {
                continue;
            };
            for item in items.declared() {
                let Some(symbol) = item.symbol().filter(|_| !item.test()) else {
                    continue;
                };
                let key = ItemKey::new(path.clone(), symbol.clone());
                self.want(reading, &key, Planned::Inside);
            }
        }
        self.members(reading, LiftReach::Inside, |path| held.contains(path));
    }

    /// Plans `key` at least as `planned` says; an item of a kind the lift
    /// writes no node of its own for, with no shape, or that serde calls, it leaves. Tied items
    /// stay through closure so their signatures still pull referenced types
    /// onto the surface, and are removed once closure finishes.
    fn want(&mut self, reading: &Reading<'_>, key: &ItemKey, planned: Planned) {
        let Some(item) = reading.code.item(key) else {
            return;
        };
        let writes = match item.kind().facts::<Lifts>().alone {
            Alone::Never => false,
            Alone::Named => true,
            Alone::ExportGives => planned != Planned::Declared,
        };
        // A helper serde calls for a field is plumbing, which carries no design of its own.
        if !writes || item.shape().is_none() || reading.surface.index().serde_plumbing(key) {
            return;
        }
        let held = self.items.entry(key.clone()).or_insert(planned);
        *held = (*held).max(planned);
    }

    /// Plans the members of each inherent impl whose file `held` holds: on the surface, the public members of a type planned whole, as `Whole`; inside, every member of a type planned at all, as `Inside`. Each member is of a kind whose `Lifts::member` holds, has a shape, and is no test.
    fn members(
        &mut self,
        reading: &Reading<'_>,
        reach: LiftReach,
        held: impl Fn(&RepoPath) -> bool,
    ) {
        let planned = Planned::of(reach);
        let public_only = planned != Planned::Inside;
        let mut found = Vec::new();
        for at in &self.impls {
            let (Some(ty), None) = (&at.of, &at.shape.implements) else {
                continue;
            };
            if !held(at.key.path()) {
                continue;
            }
            let type_planned = self.items.get(ty);
            if type_planned.is_none_or(|type_planned| public_only && *type_planned != planned) {
                continue;
            }
            for member in at.item.members() {
                let shown = member.is_public() || !public_only;
                if !(shown && member.kind().facts::<Lifts>().member) {
                    continue;
                }
                let Some(key) = at.key.member(member) else {
                    continue;
                };
                let owner = Owner {
                    ty: ty.clone(),
                    block: at.key.clone(),
                    shape: at.shape,
                };
                found.push((key, owner));
            }
        }
        for (key, owner) in found {
            let item = reading.code.item(&key);
            let planable = item.is_some_and(|item| item.shape().is_some() && !item.test());
            if planable {
                let held = self.items.entry(key.clone()).or_insert(planned);
                *held = (*held).max(planned);
                self.owners.insert(key, owner);
            }
        }
    }

    /// Plans each type a planned item's node names, at any depth: `Inside` where the naming item is inside and the named item's package is among `scoped`, `Declared` otherwise.
    fn close(&mut self, reading: &Reading<'_>, scoped: &[RepoDir]) {
        let mut todo: Vec<ItemKey> = self.items.keys().cloned().collect();
        let mut seen: BTreeSet<ItemKey> = BTreeSet::new();
        while let Some(key) = todo.pop() {
            if !seen.insert(key.clone()) {
                continue;
            }
            let reach = self
                .items
                .get(&key)
                .map_or(LiftReach::Surface, |p| p.reach());
            for (at, path) in self.paths_of(reading, &key, reach) {
                if let Some(named) = reading.surface.item_of(&at, path).cloned()
                    && !self.items.contains_key(&named)
                {
                    let in_scope = package_dir(reading.surface, named.path())
                        .is_some_and(|dir| scoped.contains(&dir));
                    let planned = if in_scope && Planned::of(reach) == Planned::Inside {
                        Planned::Inside
                    } else {
                        Planned::Declared
                    };
                    self.want(reading, &named, planned);
                    if self.items.contains_key(&named) {
                        todo.push(named);
                    }
                }
            }
        }
    }

    /// Each path the node of `key` names, with the item that resolves it:
    /// its own shape's, its variants', its trait methods', and for a member
    /// its impl's type.
    fn paths_of<'r>(
        &self,
        reading: &Reading<'r>,
        key: &ItemKey,
        reach: LiftReach,
    ) -> Vec<(ItemKey, &'r TypePath)>
    where
        'a: 'r,
    {
        let Some(item) = reading.code.item(key) else {
            return Vec::new();
        };
        let mut out: Vec<(ItemKey, &'r TypePath)> = (item
            .shape()
            .map_or_else(Vec::new, |shape| shape.written_paths(reach.shows_private())))
        .into_iter()
        .map(|path| (key.clone(), path))
        .collect();
        if item.shape().is_some_and(ItemShape::members_typed) {
            for member in item.members() {
                if let Some(at) = key.member(member) {
                    out.extend(
                        (member.shape())
                            .map_or_else(Vec::new, |shape| shape.written_paths(true))
                            .into_iter()
                            .map(|path| (at.clone(), path)),
                    );
                }
            }
        }
        if let Some(owner) = self.owners.get(key) {
            let paths = owner.shape.ty.paths().into_iter();
            out.extend(paths.map(|path| (owner.block.clone(), path)));
        }
        out
    }

    /// Each planned item with its node's reach, in the order of its key.
    pub(crate) fn items(&self) -> impl Iterator<Item = (&ItemKey, LiftReach)> {
        self.items
            .iter()
            .map(|(key, planned)| (key, planned.reach()))
    }

    /// Each item it would plan but that a row ties, with the reach its node would have, in the order
    /// of its key.
    pub(crate) fn tied(&self) -> &BTreeMap<ItemKey, LiftReach> {
        &self.tied
    }

    /// The type and the impl of a planned member of an impl.
    pub(crate) fn owner(&self, key: &ItemKey) -> Option<&Owner<'a>> {
        self.owners.get(key)
    }

    /// Each impl of the root.
    pub(crate) fn impls(&self) -> &[ImplAt<'a>] {
        &self.impls
    }
}

/// Each impl of the root's files, with what its type and trait name.
fn impls<'a>(reading: &Reading<'a>) -> Vec<ImplAt<'a>> {
    let mut out = Vec::new();
    for path in reading.surface.modules() {
        let Some(items) = reading.code.file(path).and_then(|file| file.items()) else {
            continue;
        };
        for (item, shape) in items.impls() {
            let Some(symbol) = item.symbol() else {
                continue;
            };
            let key = ItemKey::new(path.clone(), symbol.clone());
            let of = reading.surface.item_of_type(&key, &shape.ty).cloned();
            let implements = (shape.implements.as_ref())
                .and_then(|path| reading.surface.item_of(&key, path).cloned());
            out.push(ImplAt {
                key,
                item,
                shape,
                of,
                implements,
            });
        }
    }
    out
}

/// The folder of the package that holds the file `path`, as the surface
/// reads it.
pub(crate) fn package_dir(surface: &CodeSurface, path: &RepoPath) -> Option<RepoDir> {
    surface.package_of(path).map(|package| package.dir.clone())
}
