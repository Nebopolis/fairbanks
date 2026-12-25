//! The lift of one scope: its plan placed, each planned item written in the
//! form its shape takes, and each effect's calls of the others where a SCIP
//! index or the rustc driver's index joins the code's.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{DesignPath, FolderPath, Name, NodePath, PartKey};
use fair_code::{
    CodeBodies, CodeConst, CodeFiles, CodeIdent, CodeItem, CodeLanguage, CodeSignature,
    CodeSurface, FieldShape, ItemKey, ItemShape, Outside, SourceOrder,
};
use fair_lang::{Design, MadeLine, MadeSlot, MadeType, MadeValue, MadeVia, PartKind, wire_marks};
use fair_ties::TiesAt;

use crate::calls::{CallForm, Calls};
use crate::heads::{Heads, Params, SelfParam, qualified};
use crate::layout::{Home, Layout, candidates};
use crate::plan::{Plan, calls_through, package_dir};
use crate::traits::op_names;
use crate::types::{Gives, OutsideUses, Scalar, TypeAt, core_name};
use crate::writer::{BELOW_MODULE, Writer, WrittenEffect, unused, word};
use crate::{LeftOut, LiftError, LiftKinds, LiftReach, LiftScope, Lifted};

/// The lift of one scope: what it reads, where its nodes go, and the one
/// writer of what it adds.
pub(crate) struct Lifting<'a> {
    pub(crate) code: &'a CodeFiles,
    pub(crate) design: &'a Design,
    held: Held<'a>,
    pub(crate) surface: &'a CodeSurface,
    plan: Plan<'a>,
    pub(crate) layout: Layout<'a>,
    pub(crate) writer: Writer,
    /// What the code root writes of the types outside it.
    pub(crate) outside: OutsideUses,
    /// What read the bodies of the code.
    bodies: &'a CodeBodies,
    /// Each item it writes as an effect, bound to its written slot and parameters.
    effects: BTreeMap<ItemKey, WrittenEffect>,
    /// The effects whose result is the design's `result`.
    results: BTreeSet<ItemKey>,
    /// The functions it writes a node of, and how an effect names its
    /// parameters and those it calls.
    heads: Heads,
}

/// The fields a record is written with, and the name serde writes each as, in the fields' order.
struct WrittenFields {
    made: Vec<(Name, MadeType)>,
    more: bool,
    spelt: Vec<Option<String>>,
}

/// The variants an enum is written with, and the name serde writes each as, in the variants'
/// order.
struct WrittenVariants {
    made: Vec<(Name, Vec<MadeSlot>)>,
    spelt: Vec<Option<String>>,
}

/// A holder's own `via` mark, and each of its members with the mark it has.
type Marked<T> = (Option<MadeVia>, Vec<(Name, T, Option<MadeVia>)>);

/// The `via` mark of how a format spells the members `made` of a record or an enum, which it
/// writes as `spelt`, and each member with its own.
fn marked<T>(made: Vec<(Name, T)>, spelt: Vec<Option<String>>) -> Marked<T> {
    todo!()
}

/// An impl of a trait: its type, its trait, and each method's key with its name.
type ImplTie<'a> = (ItemKey, ItemKey, Vec<(ItemKey, &'a CodeIdent)>);

/// What a tied node of the design is to the lift: its kind, at the top of its
/// file or under another node.
#[derive(Clone, Copy)]
enum TiedKind {
    /// A node under no other.
    Top(PartKind),
    /// A node under another (such as an op of an interface).
    Nested(PartKind),
}

impl TiedKind {
    fn kind(self) -> PartKind {
        todo!()
    }

    fn top(self) -> Option<PartKind> {
        todo!()
    }
}

/// Lifts `scope` from `code` into `design`, whose ties are `ties`.
pub(crate) fn lift(
    code: &CodeFiles,
    design: &Design,
    ties: &TiesAt,
    scope: &LiftScope,
    reach: LiftReach,
    kinds: LiftKinds,
    outside: Option<Outside<'_>>,
) -> Result<Lifted, LiftError> {
    todo!()
}

/// The functions of the code root that the design holds a node of at the top of a file.
struct HeldFunctions {
    /// Those it holds as an effect, each with the folder and the name of its node.
    effects: BTreeMap<ItemKey, (FolderPath, Name)>,
    /// Those it holds as a `fn`, which makes no call.
    pure: BTreeSet<ItemKey>,
}

impl HeldFunctions {
    /// The functions the modules of `surface` declare in `code`, as `held` has them.
    fn of(code: &CodeFiles, surface: &CodeSurface, held: Held<'_>) -> HeldFunctions {
        todo!()
    }
}

/// The nodes a design holds and the rows that tie the code's items to them.
#[derive(Clone, Copy)]
struct Held<'a> {
    design: &'a Design,
    ties: &'a TiesAt,
}

impl<'a> Held<'a> {
    /// The first node a row ties to `key` whose kind `fits`, with its file's folder and its path
    /// in the design folder.
    fn node(
        self,
        key: &ItemKey,
        fits: impl Fn(TiedKind) -> bool,
    ) -> Option<(&'a FolderPath, &'a NodePath)> {
        todo!()
    }

    /// Each node a row ties to `key` whose kind `fits`, as [`Held::node`] gives the first.
    fn nodes(
        self,
        key: &ItemKey,
        fits: impl Fn(TiedKind) -> bool,
    ) -> impl Iterator<Item = (&'a FolderPath, &'a NodePath)> {
        todo!()
    }
}

impl<'a> Lifting<'a> {
    /// Writes each planned item's node, in the order of the code, then the
    /// rows of the methods of each impl of a trait.
    fn write(&mut self) {
        todo!()
    }

    /// The node of the planned item `key`, in the form its shape takes.
    fn write_item(&mut self, key: &ItemKey) {
        todo!()
    }

    /// A struct's or a variant's fields as a record writes them: its public
    /// ones, all of them where `all` (a variant's, or an inside record's),
    /// and whether more stand, with the name serde writes each as.
    fn fields(
        &mut self,
        holder: &CodeItem,
        fields: &[FieldShape],
        place: &TypeAt,
        all: bool,
    ) -> WrittenFields {
        todo!()
    }

    /// An enum's variants as its line writes them, with the name serde writes each as.
    fn variants(&mut self, key: &ItemKey, item: &CodeItem, place: &TypeAt) -> WrittenVariants {
        todo!()
    }

    /// A function or method by its signature: one that does not act beyond its result as a
    /// `fn`, whose signature shows it gives one value for each argument, and with no result
    /// where it is a check; any other as an effect, which claims no such thing. Where
    /// the compiler read the bodies, a `&mut` parameter is written only
    /// where the body writes under it; else every one is. Its parameters
    /// take the names [`Heads::params`] gives them.
    fn write_function(&mut self, key: &ItemKey, home: &Home, signature: &CodeSignature) {
        todo!()
    }

    /// States each effect's calls of the others it wrote, as `calls` has
    /// them from the root's index `read`: the `do` of those made always,
    /// the rule on `ok` of those made unless an error returned, and a boolean
    /// hole plus guarded rule for those it may make.
    fn state_calls(&mut self, calls: &Calls) {
        todo!()
    }

    /// Adds the row that ties `item` to the node `node`, where no row ties `item` yet.
    pub(crate) fn carry(&mut self, node: NodePath, item: ItemKey) {
        todo!()
    }

    /// The op node, by its path in the design folder, of the method `name` of the trait `tr`: the one
    /// this lift wrote, else the op a row ties that method to.
    pub(crate) fn op_of(&self, tr: &ItemKey, name: &CodeIdent) -> Option<NodePath> {
        todo!()
    }

    // ---- naming what a node refers to ----

    /// Whether the design has a node that stands for a value of `key`: a
    /// planned type, a trait's value record, or a record, enum or type a row
    /// ties to it.
    pub(crate) fn has_type(&self, key: &ItemKey) -> bool {
        todo!()
    }

    /// How a node of `from` names the node of the item `key` that stands
    /// for a value of it: a planned type, a trait's value record, or the
    /// record, enum or type a row ties to it.
    pub(crate) fn type_ref(&self, key: &ItemKey, from: &FolderPath) -> Option<NodePath> {
        todo!()
    }

    /// How a node of `from` names the interface of the trait `key`.
    pub(crate) fn interface_ref(&self, key: &ItemKey, from: &FolderPath) -> Option<NodePath> {
        todo!()
    }

    /// How a node of `from` names the first node under no other that a row
    /// ties to `key` and whose kind `fits`.
    fn tied_ref(
        &self,
        key: &ItemKey,
        from: &FolderPath,
        fits: impl Fn(PartKind) -> bool,
    ) -> Option<NodePath> {
        todo!()
    }

    // ---- what the design holds and the lift does not change ----

    /// Each member the code shows of an item the plan covers and no node the design ties to that item
    /// states: a method of a trait that no row ties, a variant of an enum, a field of a struct. A
    /// tied item of another form has no members to state.
    fn left_out(&self) -> Vec<LeftOut> {
        todo!()
    }

    /// Each member the code shows of the item `item` at `key` as far in as `reach` says, as the code
    /// names it, with the names its node may state it by; one a row ties to a node is left out.
    fn shown_members(
        &self,
        key: &ItemKey,
        item: &CodeItem,
        reach: LiftReach,
    ) -> Vec<(String, Vec<Name>)> {
        todo!()
    }
}

/// The fields a record shows, all of them where `all` and else its public ones, each by its own
/// name in the code, or `p` and its place where it has none, and the name its record states it by.
/// A record that shows only some of its fields states none by the name the mark of an open record
/// starts with.
fn shown_fields(fields: &[FieldShape], all: bool) -> Vec<(String, Name, &FieldShape)> {
    todo!()
}

/// The type parameters of a declaration.
fn params(generics: &[fair_code::TypeParam]) -> Vec<Name> {
    todo!()
}

/// A constant's value as the design writes a value of the type `ty`, where
/// it is one.
fn literal(value: &CodeConst, ty: &MadeType) -> Option<MadeValue> {
    todo!()
}

/// Whether a design's text literal holds `text`: it holds no control
/// character but a line's end.
fn written(text: &str) -> bool {
    todo!()
}
