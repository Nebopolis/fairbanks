//! The rustc driver's index joined to a code root's items: each name, impl,
//! body and type path it read located among the root's files by its place,
//! and the view of each body's calls and writes the lift reads. A body that a
//! shipping compile and its test build both hold joins once, from the
//! shipping compile.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use fair_base::{CrateName, Has, RepoPath};
use fair_facts::{
    ArgFrom, CallBlock, CallFact, CallPaths, Compile, FieldStep, ItemRef, LiftCompile, LiftIndex,
    ParamPath, Pos,
};

use super::index::{FoundEdge, RootItems, TargetId};
use super::join::{RootPlaces, holder, key_of};
use super::surface::Resolved;
use super::{
    CodeItem, CodeSignature, EdgeKind, EdgeTarget, ExternalName, ItemKey, Named, item_kind,
};

/// What an index knows of what its items' bodies do, by what read them.
#[derive(Clone)]
pub enum CodeBodies {
    /// Nothing: the language reader alone.
    Unread,
    /// References only, in the index's edges, read from a SCIP index: each may be a call or a
    /// mention.
    Mentioned,
    /// The compiler's calls and writes, read from the rustc driver's index.
    Compiled(CompiledBodies),
}

/// On which paths of its caller's body a reached call is made.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CallMade {
    /// Made on every path to a return.
    pub always: bool,
    /// Made on every path to a return but one that returns an error before it, by a `?` or an
    /// explicit `Err`, and not always.
    pub unless_returned: bool,
}

impl CallMade {
    fn of(paths: CallPaths) -> CallMade {
        todo!()
    }
}

/// A place under a parameter of a function: the parameter, `self` first for a method, and
/// the fields below it.
#[derive(Clone, PartialEq, Eq)]
struct ParamPlace {
    param: usize,
    fields: Box<[FieldStep]>,
}

/// The calls and writes the compiler gave, as joined to the root's items: each joined body's
/// calls and closed writes, by its item, and each item whose body the source holds and the
/// compiler did not read. Only an index joined with [`super::Outside::Rustc`] holds one.
#[derive(Clone)]
pub struct CompiledBodies {
    bodies: BTreeMap<ItemKey, JoinedBody>,
    unread: BTreeSet<ItemKey>,
}

/// One joined body.
#[derive(Clone)]
struct JoinedBody {
    calls: Box<[Call]>,
    blocks: Box<[JoinedBlock]>,
    writes: Box<[ParamPlace]>,
}

/// One block of a joined body's control-flow graph.
#[derive(Clone)]
struct JoinedBlock {
    call: Option<usize>,
    returns: bool,
    residual: bool,
    next: Box<[usize]>,
}

/// One joined call.
#[derive(Clone)]
struct Call {
    to: EdgeTarget,
    paths: CallPaths,
    tried: bool,
}

impl CodeBodies {
    /// Whether `item`'s body may write through its `&mut self` receiver: always true when the
    /// signature takes `&mut self` and the compiler did not read the body, or when the compiler
    /// observed a write under `self`.
    #[must_use]
    pub fn writes_receiver(&self, item: &ItemKey, signature: &CodeSignature) -> bool {
        todo!()
    }

    /// Whether `item`'s body may write through its parameter at `param_index` (past `self`):
    /// true when that parameter's type is `&mut _` and either the compiler did not read the body
    /// or it observed a write under that parameter.
    #[must_use]
    pub fn writes_param(
        &self,
        item: &ItemKey,
        signature: &CodeSignature,
        param_index: usize,
    ) -> bool {
        todo!()
    }

    /// Whether `item` may write to parameter slot `slot` (with `self` at 0 for methods).
    /// Returns `true` when bodies were not compiled or `item`'s body was not read by the compiler.
    fn writes_slot(&self, item: &ItemKey, slot: usize) -> bool {
        todo!()
    }

    /// The items of the root that the compiler read `item`'s body to call.
    pub(crate) fn calls_of(&self, item: &ItemKey) -> impl Iterator<Item = &ItemKey> {
        todo!()
    }
}

impl CompiledBodies {
    /// The items in `targets` that `body` reaches directly or through any
    /// item `through` holds of, in body order, each with how strongly every
    /// path of `body` and its helpers makes it; and each body on the way
    /// (including `body` itself) that the compiler did not read.
    #[must_use]
    pub fn reached_calls<'t>(
        &self,
        body: &ItemKey,
        targets: &'t BTreeSet<ItemKey>,
        through: impl Fn(&ItemKey) -> bool,
    ) -> (Vec<(&'t ItemKey, CallMade)>, Vec<ItemKey>) {
        todo!()
    }

    /// These and the bodies only the reading `later` holds, such as another crate's of the root: a body is unread where neither read it.
    pub(crate) fn with(mut self, later: CompiledBodies) -> CompiledBodies {
        todo!()
    }

    /// The places under `item`'s parameters it writes, itself or through a call that is
    /// lent one `&mut`; none where the compiler did not read `item`'s body (including unread
    /// bodies and unbodied trait declarations).
    fn writes(&self, item: &ItemKey) -> Option<&[ParamPlace]> {
        todo!()
    }
}

/// Computes must-call strength across helpers and CFG blocks from one root body.
struct ReachWalk<'c, 'a, 't, F> {
    compiled: &'c CompiledBodies,
    root: &'a ItemKey,
    targets_set: &'t BTreeSet<ItemKey>,
    through: &'a F,
    /// Root at index 0, then each reachable `through` helper.
    nodes: Vec<&'c ItemKey>,
    node_ids: BTreeMap<&'c ItemKey, usize>,
    /// Unique target items reached from `root`, excluding `root` itself.
    targets: Vec<&'t ItemKey>,
    target_ids: BTreeMap<&'t ItemKey, usize>,
    /// Unread bodies met during discovery, in encounter order.
    unread: Vec<ItemKey>,
}

impl<'c, 'a, 't, F: Fn(&ItemKey) -> bool> ReachWalk<'c, 'a, 't, F> {
    fn new(
        compiled: &'c CompiledBodies,
        root: &'a ItemKey,
        targets_set: &'t BTreeSet<ItemKey>,
        through: &'a F,
    ) -> Self {
        todo!()
    }

    fn discover(&mut self, body: &ItemKey) {
        todo!()
    }

    /// Least fixed point of call strength `strength[node][target]` across CFG blocks and helpers.
    fn solve(&self) -> Vec<Vec<Option<CallPaths>>> {
        todo!()
    }

    fn eval_node(
        &self,
        joined: &JoinedBody,
        call_to_block: &[Option<usize>],
        (returns, plain): (bool, bool),
        target_idx: usize,
        strength: &[Vec<Option<CallPaths>>],
    ) -> Option<CallPaths> {
        todo!()
    }

    /// Places each reached target at its first contributing call site in body order.
    fn order(&self, strength: &[Vec<Option<CallPaths>>]) -> Vec<(&'t ItemKey, CallMade)> {
        todo!()
    }

    fn place_order(
        &self,
        node_idx: usize,
        root_strength: &[Option<CallPaths>],
        strength: &[Vec<Option<CallPaths>>],
        active: &mut [bool],
        placed: &mut [bool],
        out: &mut Vec<(&'t ItemKey, CallMade)>,
    ) {
        todo!()
    }
}

/// Whether a path from block 0 reaches a returning block without visiting any block `avoid` holds.
fn reaches_return(blocks: &[JoinedBlock], avoid: impl Fn(usize) -> bool) -> bool {
    todo!()
}

impl ParamPlace {
    /// The place `path` names.
    fn of(path: &ParamPath) -> ParamPlace {
        todo!()
    }

    /// The place `below` names under this one, cut at [`ParamPath::MAX_DEPTH`] fields.
    fn under(&self, below: &[FieldStep]) -> ParamPlace {
        todo!()
    }

    /// Whether `other` is this place or a place under it.
    fn holds(&self, other: &ParamPlace) -> bool {
        todo!()
    }
}

/// Whether an item of a kind has a body whose calls the compiler reads.
#[derive(Clone, Copy)]
struct Bodied(bool);

/// One row per kind of item: whether it has a body.
macro_rules! bodied {
    ($($kind:ident: $bodied:literal;)*) => {$(
        impl Has<Bodied> for item_kind::$kind {
            const FACTS: Bodied = Bodied($bodied);
        }
    )*};
}

bodied! {
    Function: true;
    Method: true;
    Test: true;
    Struct: false;
    Union: false;
    Enum: false;
    Variant: false;
    Trait: false;
    Impl: false;
    TypeAlias: false;
    Const: false;
    Static: false;
    Module: false;
    Macro: false;
    MacroCall: false;
    ExternBlock: false;
    Use: false;
    Other: false;
}

/// What the rustc driver's index gives a code root's index.
pub(crate) struct Joined {
    /// Its names and impls as edges.
    pub(crate) edges: Vec<FoundEdge>,
    /// Its bodies' calls and closed writes.
    pub(crate) bodies: CompiledBodies,
    /// What each type path it resolved of an item's shape names.
    pub(crate) named: Resolved,
}

/// `index` joined to the items of the root's files, placed by `places`.
pub(crate) fn read(index: &LiftIndex, places: &RootPlaces<'_>, items: &RootItems) -> Joined {
    todo!()
}

/// Resolves one `TypePathUse` and inserts it into `named` unless an earlier compile already did.
fn join_type_path(
    at: &Locator<'_, '_>,
    items: &RootItems,
    path: &fair_facts::TypePathUse,
    named: &mut Resolved,
) {
    todo!()
}

/// Joins one control-flow block, remapping its call index into the joined calls slice.
fn join_block(block: &CallBlock, remap: &[Option<usize>], block_count: usize) -> JoinedBlock {
    todo!()
}

/// A place a body lends `&mut` to a callee's parameter.
struct Lent {
    /// The callee, none where the root holds no body of it.
    callee: Option<ItemKey>,
    /// The callee's parameter.
    param: usize,
    /// The caller's place, exact or a part below it the driver does not name.
    place: LentPlace,
}

enum LentPlace {
    Exact(ParamPlace),
    Within(ParamPlace),
}

impl Lent {
    /// The caller's place the callee writes where it writes `below` under its parameter: the
    /// place under the one lent, or the place lent where it lends a part it does not name.
    fn written(&self, below: &[FieldStep]) -> ParamPlace {
        todo!()
    }
}

impl CompiledBodies {
    /// `bodies`, each with the places under its parameters it writes itself, closed over
    /// the places it lends `&mut`: one is written where the callee writes under the
    /// parameter it is lent to, and where the root holds no body of the callee. `unread`
    /// holds the items whose body the source holds and the compiler did not read.
    fn closed(
        bodies: BTreeMap<ItemKey, (JoinedBody, Vec<Lent>)>,
        unread: BTreeSet<ItemKey>,
    ) -> CompiledBodies {
        todo!()
    }
}

/// Places of the checkout located among the root's items.
struct Locator<'p, 'i> {
    places: &'p RootPlaces<'i>,
    items: &'p RootItems,
}

impl<'i> Locator<'_, 'i> {
    /// The file at `at` as a repository path, and the items around `at` there, outermost
    /// first; none outside the root's source files.
    fn chain(&self, at: &Pos) -> Option<(RepoPath, Vec<&'i CodeItem>)> {
        todo!()
    }

    /// The innermost item with a symbol around `at`.
    fn item(&self, at: &Pos) -> Option<TargetId> {
        todo!()
    }

    /// The item a reference at `at` stands in.
    fn holder(&self, at: &Pos) -> Option<TargetId> {
        todo!()
    }

    /// The file of `item`'s name and the items around it, where the root's source files
    /// hold it; else its crate, which lies outside the root.
    fn located(&self, item: &ItemRef) -> Result<(RepoPath, Vec<&'i CodeItem>), CrateName> {
        todo!()
    }

    /// The function `item` names, where its name is that of a function of the root.
    fn function(&self, item: &ItemRef) -> Option<TargetId> {
        todo!()
    }

    /// Where an edge to `item` goes: an item of the root, or the crate outside the root
    /// that holds it. None for a place among the root's files that names no item.
    fn target(&self, item: &ItemRef) -> Option<Result<TargetId, CrateName>> {
        todo!()
    }

    /// `call` joined: its callee (a function of the root or a crate outside it), if located,
    /// together with every place it lends `&mut`. Unlocated or unbodied repository callees
    /// (such as derive- or macro-generated methods) yield `None` for the call while keeping
    /// their `&mut` lends with `callee: None` so write closure treats them conservatively.
    fn call(&self, call: &CallFact) -> (Option<Call>, Vec<Lent>) {
        todo!()
    }
}
