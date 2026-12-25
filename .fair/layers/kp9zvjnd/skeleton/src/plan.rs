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
        todo!()
    }

    /// The reach of its node: inside for `Inside`, the surface for the others.
    fn reach(self) -> LiftReach {
        todo!()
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
        todo!()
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
    todo!()
}

/// Whether `item`'s home holds a value record beside its interface: a trait's, which stands
/// for `dyn T` and `impl T`.
pub(crate) fn holds_value(item: &CodeItem) -> bool {
    todo!()
}

/// What the plan reads.
struct Reading<'a> {
    code: &'a CodeFiles,
    surface: &'a CodeSurface,
    ties: &'a TiesAt,
}

impl Reading<'_> {
    fn tied(&self, key: &ItemKey) -> bool {
        todo!()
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
        todo!()
    }

    /// Plans every item the modules of each file of the scoped packages' crates declare, those the scope holds, as `Planned::Inside`, then the members of their impls.
    fn inside(&mut self, reading: &Reading<'_>, scope: &LiftScope, scoped: &[RepoDir]) {
        todo!()
    }

    /// Plans `key` at least as `planned` says; an item of a kind the lift
    /// writes no node of its own for, with no shape, or that serde calls, it leaves. Tied items
    /// stay through closure so their signatures still pull referenced types
    /// onto the surface, and are removed once closure finishes.
    fn want(&mut self, reading: &Reading<'_>, key: &ItemKey, planned: Planned) {
        todo!()
    }

    /// Plans the members of each inherent impl whose file `held` holds: on the surface, the public members of a type planned whole, as `Whole`; inside, every member of a type planned at all, as `Inside`. Each member is of a kind whose `Lifts::member` holds, has a shape, and is no test.
    fn members(
        &mut self,
        reading: &Reading<'_>,
        reach: LiftReach,
        held: impl Fn(&RepoPath) -> bool,
    ) {
        todo!()
    }

    /// Plans each type a planned item's node names, at any depth: `Inside` where the naming item is inside and the named item's package is among `scoped`, `Declared` otherwise.
    fn close(&mut self, reading: &Reading<'_>, scoped: &[RepoDir]) {
        todo!()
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
        todo!()
    }

    /// Each planned item with its node's reach, in the order of its key.
    pub(crate) fn items(&self) -> impl Iterator<Item = (&ItemKey, LiftReach)> {
        todo!()
    }

    /// Each item it would plan but that a row ties, with the reach its node would have, in the order
    /// of its key.
    pub(crate) fn tied(&self) -> &BTreeMap<ItemKey, LiftReach> {
        todo!()
    }

    /// The type and the impl of a planned member of an impl.
    pub(crate) fn owner(&self, key: &ItemKey) -> Option<&Owner<'a>> {
        todo!()
    }

    /// Each impl of the root.
    pub(crate) fn impls(&self) -> &[ImplAt<'a>] {
        todo!()
    }
}

/// Each impl of the root's files, with what its type and trait name.
fn impls<'a>(reading: &Reading<'a>) -> Vec<ImplAt<'a>> {
    todo!()
}

/// The folder of the package that holds the file `path`, as the surface
/// reads it.
pub(crate) fn package_dir(surface: &CodeSurface, path: &RepoPath) -> Option<RepoDir> {
    todo!()
}
