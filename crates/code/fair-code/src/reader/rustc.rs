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
        CallMade {
            always: paths.is_always(),
            unless_returned: paths.is_unless_returned(),
        }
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
        signature.writes_receiver && self.writes_slot(item, 0)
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
        let Some(param) = signature.params.get(param_index) else {
            return false;
        };
        if !param.ty.writes_through() {
            return false;
        }
        let slot = usize::from(signature.has_receiver) + param_index;
        self.writes_slot(item, slot)
    }

    /// Whether `item` may write to parameter slot `slot` (with `self` at 0 for methods).
    /// Returns `true` when bodies were not compiled or `item`'s body was not read by the compiler.
    fn writes_slot(&self, item: &ItemKey, slot: usize) -> bool {
        match self {
            CodeBodies::Compiled(compiled) => compiled
                .writes(item)
                .is_none_or(|places| places.iter().any(|place| place.param == slot)),
            CodeBodies::Unread | CodeBodies::Mentioned => true,
        }
    }

    /// The items of the root that the compiler read `item`'s body to call.
    pub(crate) fn calls_of(&self, item: &ItemKey) -> impl Iterator<Item = &ItemKey> {
        let calls: &[Call] = match self {
            CodeBodies::Compiled(compiled) => compiled
                .bodies
                .get(item)
                .map_or(&[][..], |body| &body.calls[..]),
            CodeBodies::Unread | CodeBodies::Mentioned => &[],
        };
        calls.iter().filter_map(|call| call.to.item())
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
        let mut graph = ReachWalk::new(self, body, targets, &through);
        graph.discover(body);
        if graph.targets.is_empty() {
            return (Vec::new(), graph.unread);
        }
        let strength = graph.solve();
        let ordered = graph.order(&strength);
        (ordered, graph.unread)
    }

    /// These and the bodies only the reading `later` holds, such as another crate's of the root: a body is unread where neither read it.
    pub(crate) fn with(mut self, later: CompiledBodies) -> CompiledBodies {
        self.unread.retain(|item| later.unread.contains(item));
        for (item, body) in later.bodies {
            self.bodies.entry(item).or_insert(body);
        }
        self
    }

    /// The places under `item`'s parameters it writes, itself or through a call that is
    /// lent one `&mut`; none where the compiler did not read `item`'s body (including unread
    /// bodies and unbodied trait declarations).
    fn writes(&self, item: &ItemKey) -> Option<&[ParamPlace]> {
        if self.unread.contains(item) {
            return None;
        }
        self.bodies.get(item).map(|body| &*body.writes)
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
        ReachWalk {
            compiled,
            root,
            targets_set,
            through,
            nodes: Vec::new(),
            node_ids: BTreeMap::new(),
            targets: Vec::new(),
            target_ids: BTreeMap::new(),
            unread: Vec::new(),
        }
    }

    fn discover(&mut self, body: &ItemKey) {
        let Some((key, joined)) = self.compiled.bodies.get_key_value(body) else {
            if !self.unread.contains(body) {
                self.unread.push(body.clone());
            }
            return;
        };
        if self.node_ids.contains_key(key) {
            return;
        }
        let id = self.nodes.len();
        self.nodes.push(key);
        self.node_ids.insert(key, id);
        for call in &joined.calls {
            let Some(to) = call.to.item() else {
                continue;
            };
            if to == self.root {
                continue;
            }
            if let Some(target) = self.targets_set.get(to) {
                if !self.target_ids.contains_key(target) {
                    let tid = self.targets.len();
                    self.targets.push(target);
                    self.target_ids.insert(target, tid);
                }
                continue;
            }
            if (self.through)(to) {
                self.discover(to);
            }
        }
    }

    /// Least fixed point of call strength `strength[node][target]` across CFG blocks and helpers.
    fn solve(&self) -> Vec<Vec<Option<CallPaths>>> {
        let count = self.nodes.len();
        let target_count = self.targets.len();
        let mut strength = vec![vec![None; target_count]; count];
        let mut call_blocks: Vec<Vec<Option<usize>>> = Vec::with_capacity(count);
        let mut cfg_flags: Vec<(bool, bool)> = Vec::with_capacity(count);
        for &node in &self.nodes {
            let Some(joined) = self.compiled.bodies.get(node) else {
                call_blocks.push(Vec::new());
                cfg_flags.push((false, false));
                continue;
            };
            let mut map = vec![None; joined.calls.len()];
            for (bi, block) in joined.blocks.iter().enumerate() {
                if let Some(ci) = block.call
                    && let Some(slot) = map.get_mut(ci)
                {
                    *slot = Some(bi);
                }
            }
            let returns = reaches_return(&joined.blocks, |_| false);
            let plain = reaches_return(&joined.blocks, |bi| joined.blocks[bi].residual);
            call_blocks.push(map);
            cfg_flags.push((returns, plain));
        }
        loop {
            let mut changed = false;
            for node_idx in 0..count {
                let Some(joined) = self.compiled.bodies.get(self.nodes[node_idx]) else {
                    continue;
                };
                for target_idx in 0..target_count {
                    let next = self.eval_node(
                        joined,
                        &call_blocks[node_idx],
                        cfg_flags[node_idx],
                        target_idx,
                        &strength,
                    );
                    if next > strength[node_idx][target_idx] {
                        strength[node_idx][target_idx] = next;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        strength
    }

    fn eval_node(
        &self,
        joined: &JoinedBody,
        call_to_block: &[Option<usize>],
        (returns, plain): (bool, bool),
        target_idx: usize,
        strength: &[Vec<Option<CallPaths>>],
    ) -> Option<CallPaths> {
        let target = self.targets[target_idx];
        if joined.blocks.is_empty() {
            let mut best: Option<CallPaths> = None;
            for call in &joined.calls {
                let Some(to) = call.to.item() else {
                    continue;
                };
                let step = if to == target {
                    Some(call.paths)
                } else if let Some(&helper) = self.node_ids.get(to)
                    && let Some(hp) = strength[helper][target_idx]
                {
                    Some(call.paths.followed(call.tried, hp))
                } else {
                    None
                };
                if step > best {
                    best = step;
                }
            }
            return best;
        }
        let mut always_blocks = vec![false; joined.blocks.len()];
        let mut unless_blocks = vec![false; joined.blocks.len()];
        let mut has_always = false;
        let mut has_unless = false;
        let mut best_weak: Option<CallPaths> = None;
        for (ci, call) in joined.calls.iter().enumerate() {
            let Some(to) = call.to.item() else {
                continue;
            };
            let direct = to == target;
            let helper_paths = if direct {
                Some(CallPaths::Always)
            } else if let Some(&helper) = self.node_ids.get(to) {
                strength[helper][target_idx]
            } else {
                None
            };
            let Some(hp) = helper_paths else {
                continue;
            };
            if call.paths.is_passed() {
                best_weak = best_weak.max(Some(CallPaths::Passed));
                continue;
            }
            let block = call_to_block.get(ci).copied().flatten();
            if let Some(bi) = block {
                if hp.is_always() {
                    always_blocks[bi] = true;
                    unless_blocks[bi] = true;
                    has_always = true;
                    has_unless = true;
                    best_weak = best_weak.max(Some(CallPaths::Sometimes));
                } else if hp.is_unless_returned() && call.tried {
                    unless_blocks[bi] = true;
                    has_unless = true;
                    best_weak = best_weak.max(Some(CallPaths::Sometimes));
                } else {
                    best_weak = best_weak.max(Some(hp.min(CallPaths::Sometimes)));
                }
            } else {
                best_weak = best_weak.max(Some(hp.min(CallPaths::Sometimes)));
            }
        }
        if has_always && returns && !reaches_return(&joined.blocks, |bi| always_blocks[bi]) {
            Some(CallPaths::Always)
        } else if has_unless
            && plain
            && !reaches_return(&joined.blocks, |bi| {
                unless_blocks[bi] || joined.blocks[bi].residual
            })
        {
            Some(CallPaths::UnlessReturned)
        } else {
            best_weak
        }
    }

    /// Places each reached target at its first contributing call site in body order.
    fn order(&self, strength: &[Vec<Option<CallPaths>>]) -> Vec<(&'t ItemKey, CallMade)> {
        let Some(root_strength) = strength.first() else {
            return Vec::new();
        };
        let mut placed = vec![false; self.targets.len()];
        let mut out = Vec::new();
        let mut active = vec![false; self.nodes.len()];
        self.place_order(
            0,
            root_strength,
            strength,
            &mut active,
            &mut placed,
            &mut out,
        );
        // Any reached target not placed by its strongest filter (such as passed/closure) goes in discovery order.
        for (tid, &target) in self.targets.iter().enumerate() {
            if !placed[tid]
                && let Some(paths) = root_strength[tid]
            {
                out.push((target, CallMade::of(paths)));
            }
        }
        out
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
        if active[node_idx] {
            return;
        }
        let Some(joined) = self.compiled.bodies.get(self.nodes[node_idx]) else {
            return;
        };
        active[node_idx] = true;
        for call in &joined.calls {
            let Some(to) = call.to.item() else {
                continue;
            };
            if to == self.root {
                continue;
            }
            if let Some(&tid) = self.target_ids.get(to) {
                if !placed[tid]
                    && let Some(paths) = root_strength[tid]
                    && (paths <= CallPaths::Sometimes || !call.paths.is_passed())
                {
                    placed[tid] = true;
                    out.push((self.targets[tid], CallMade::of(paths)));
                }
                continue;
            }
            if let Some(&helper) = self.node_ids.get(to) {
                // Only recurse if this helper contributes at full strength to an unplaced target.
                let contributes = (0..self.targets.len()).any(|tid| {
                    if placed[tid] {
                        return false;
                    }
                    let (Some(want), Some(hp)) = (root_strength[tid], strength[helper][tid]) else {
                        return false;
                    };
                    want.accepts_helper(hp, call.tried)
                });
                if contributes {
                    self.place_order(helper, root_strength, strength, active, placed, out);
                }
            }
        }
        active[node_idx] = false;
    }
}

/// Whether a path from block 0 reaches a returning block without visiting any block `avoid` holds.
fn reaches_return(blocks: &[JoinedBlock], avoid: impl Fn(usize) -> bool) -> bool {
    if blocks.is_empty() {
        return false;
    }
    let mut seen = vec![false; blocks.len()];
    let mut open = VecDeque::from([0usize]);
    while let Some(at) = open.pop_front() {
        let Some(block) = blocks.get(at) else {
            continue;
        };
        if avoid(at) || seen[at] {
            continue;
        }
        seen[at] = true;
        if block.returns {
            return true;
        }
        open.extend(block.next.iter().copied());
    }
    false
}

impl ParamPlace {
    /// The place `path` names.
    fn of(path: &ParamPath) -> ParamPlace {
        ParamPlace {
            param: usize::from(path.param),
            fields: path.fields.iter().cloned().collect(),
        }
    }

    /// The place `below` names under this one, cut at [`ParamPath::MAX_DEPTH`] fields.
    fn under(&self, below: &[FieldStep]) -> ParamPlace {
        ParamPlace {
            param: self.param,
            fields: (self.fields.iter().chain(below))
                .take(ParamPath::MAX_DEPTH)
                .cloned()
                .collect(),
        }
    }

    /// Whether `other` is this place or a place under it.
    fn holds(&self, other: &ParamPlace) -> bool {
        self.param == other.param && other.fields.starts_with(&self.fields)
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
    let at = Locator { places, items };
    let (shipped, tests): (Vec<&LiftCompile>, Vec<&LiftCompile>) =
        (index.compiles.iter()).partition(|compile| compile.compile == Compile::Prod);
    let compiles = shipped.into_iter().chain(tests);
    let mut edges = Vec::new();
    let mut named = Resolved::new();
    let mut bodies: BTreeMap<ItemKey, (JoinedBody, Vec<Lent>)> = BTreeMap::new();
    for compile in compiles {
        for name in compile.names.iter().filter(|name| name.origin.is_written()) {
            let to = name.trait_item.as_ref().unwrap_or(&name.to);
            if let (Some(from), Some(to)) = (at.holder(&name.at), at.target(to)) {
                edges.push(FoundEdge::rustc(from, to, EdgeKind::Refers));
            }
        }
        for implements in compile
            .implements
            .iter()
            .filter(|of| of.origin.is_in_source())
        {
            if let (Some(from), Some(to)) =
                (at.item(&implements.at), at.target(&implements.trait_item))
            {
                edges.push(FoundEdge::rustc(from, to, EdgeKind::Implements));
            }
        }
        for of in compile.impls.iter().filter(|of| of.origin.is_in_source()) {
            if let (Some(from), Some(to)) = (at.item(&of.at), at.target(&of.of_trait)) {
                edges.push(FoundEdge::rustc(from, to, EdgeKind::Implements));
            }
        }
        for path in &compile.paths {
            join_type_path(&at, items, path, &mut named);
        }
        for body in &compile.bodies {
            let Some(owner) = at.function(&body.owner) else {
                continue;
            };
            let Some(owner) = items
                .key(owner)
                .filter(|owner| !bodies.contains_key(*owner))
            else {
                continue;
            };
            let mut calls = Vec::new();
            let mut lent = Vec::new();
            let mut remap: Vec<Option<usize>> = Vec::with_capacity(body.calls.len());
            for call in &body.calls {
                let (joined, lends) = at.call(call);
                lent.extend(lends);
                if let Some(joined) = joined {
                    remap.push(Some(calls.len()));
                    calls.push(joined);
                } else {
                    remap.push(None);
                }
            }
            let blocks: Box<[JoinedBlock]> = body
                .blocks
                .iter()
                .map(|block| join_block(block, &remap, body.blocks.len()))
                .collect();
            let writes = body.writes.iter().map(ParamPlace::of).collect();
            bodies.insert(
                owner.clone(),
                (
                    JoinedBody {
                        calls: calls.into(),
                        blocks,
                        writes,
                    },
                    lent,
                ),
            );
        }
    }
    let unread = (places.bodies())
        .filter_map(|(path, item)| items.key(items.find(path, item.symbol()?)?))
        .filter(|key| !bodies.contains_key(*key))
        .cloned()
        .collect();
    Joined {
        edges,
        bodies: CompiledBodies::closed(bodies, unread),
        named,
    }
}

/// Resolves one `TypePathUse` and inserts it into `named` unless an earlier compile already did.
fn join_type_path(
    at: &Locator<'_, '_>,
    items: &RootItems,
    path: &fair_facts::TypePathUse,
    named: &mut Resolved,
) {
    let (Some(item), Some(target)) = (at.item(&path.at), at.target(&path.to)) else {
        return;
    };
    let Some(item) = items.key(item) else {
        return;
    };
    let resolved = match target {
        Ok(to) => {
            let Some(to) = items.key(to) else {
                return;
            };
            Named::Item(to.clone())
        }
        Err(krate) => {
            let segs: Vec<String> = path
                .to
                .path()
                .to_string()
                .split("::")
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            Named::External(ExternalName::new(krate, &segs))
        }
    };
    let words = path
        .words
        .iter()
        .map(|word| word.to_string().into_boxed_str())
        .collect();
    named.entry((item.clone(), words)).or_insert(resolved);
}

/// Joins one control-flow block, remapping its call index into the joined calls slice.
fn join_block(block: &CallBlock, remap: &[Option<usize>], block_count: usize) -> JoinedBlock {
    let call = block
        .call
        .and_then(|idx| usize::try_from(idx).ok())
        .and_then(|idx| remap.get(idx).copied().flatten());
    let next = block
        .next
        .iter()
        .filter_map(|&idx| usize::try_from(idx).ok().filter(|&i| i < block_count))
        .collect();
    JoinedBlock {
        call,
        returns: block.returns,
        residual: block.residual,
        next,
    }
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
        match &self.place {
            LentPlace::Exact(place) => place.under(below),
            LentPlace::Within(place) => place.clone(),
        }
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
        let mut writes: BTreeMap<ItemKey, Vec<ParamPlace>> = (bodies.iter())
            .map(|(key, (body, _))| (key.clone(), body.writes.to_vec()))
            .collect();
        loop {
            let mut gained: Vec<(&ItemKey, ParamPlace)> = Vec::new();
            for (key, (_, lent)) in &bodies {
                for lend in lent {
                    let callee = lend.callee.as_ref().and_then(|callee| writes.get(callee));
                    match callee {
                        Some(written) => gained.extend(
                            (written.iter())
                                .filter(|place| place.param == lend.param)
                                .map(|place| (key, lend.written(&place.fields))),
                        ),
                        None => gained.push((key, lend.written(&[]))),
                    }
                }
            }
            let mut grew = false;
            for (key, place) in gained {
                let Some(held) = writes.get_mut(key) else {
                    continue;
                };
                if held.iter().any(|kept| kept.holds(&place)) {
                    continue;
                }
                held.retain(|kept| !place.holds(kept));
                held.push(place);
                grew = true;
            }
            if !grew {
                break;
            }
        }
        let bodies = (bodies.into_iter())
            .map(|(key, (body, _))| {
                let written = writes.remove(&key).unwrap_or_default();
                let body = JoinedBody {
                    calls: body.calls,
                    blocks: body.blocks,
                    writes: written.into(),
                };
                (key, body)
            })
            .collect();
        CompiledBodies { bodies, unread }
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
        let place = self.places.get(&at.file)?;
        let chain = place.chain(place.char_byte(at.line, at.col)?);
        Some((at.file.clone(), chain))
    }

    /// The innermost item with a symbol around `at`.
    fn item(&self, at: &Pos) -> Option<TargetId> {
        let (path, chain) = self.chain(at)?;
        key_of(self.items, &path, &chain).map(|(key, _)| key)
    }

    /// The item a reference at `at` stands in.
    fn holder(&self, at: &Pos) -> Option<TargetId> {
        let (path, chain) = self.chain(at)?;
        holder(self.items, &path, &chain)
    }

    /// The file of `item`'s name and the items around it, where the root's source files
    /// hold it; else its crate, which lies outside the root.
    fn located(&self, item: &ItemRef) -> Result<(RepoPath, Vec<&'i CodeItem>), CrateName> {
        let found = item.at().and_then(|at| self.chain(at));
        found.ok_or_else(|| item.krate().clone())
    }

    /// The function `item` names, where its name is that of a function of the root.
    fn function(&self, item: &ItemRef) -> Option<TargetId> {
        let (path, chain) = self.located(item).ok()?;
        let (key, depth) = key_of(self.items, &path, &chain)?;
        chain[depth].kind().facts::<Bodied>().0.then_some(key)
    }

    /// Where an edge to `item` goes: an item of the root, or the crate outside the root
    /// that holds it. None for a place among the root's files that names no item.
    fn target(&self, item: &ItemRef) -> Option<Result<TargetId, CrateName>> {
        match self.located(item) {
            Ok((path, chain)) => key_of(self.items, &path, &chain).map(|(key, _)| Ok(key)),
            Err(krate) => Some(Err(krate)),
        }
    }

    /// `call` joined: its callee (a function of the root or a crate outside it), if located,
    /// together with every place it lends `&mut`. Unlocated or unbodied repository callees
    /// (such as derive- or macro-generated methods) yield `None` for the call while keeping
    /// their `&mut` lends with `callee: None` so write closure treats them conservatively.
    fn call(&self, call: &CallFact) -> (Option<Call>, Vec<Lent>) {
        let resolved = match self.target(&call.to) {
            Some(Ok(_)) => self
                .function(&call.to)
                .and_then(|id| self.items.key(id))
                .map(|key| (EdgeTarget::Item(key.clone()), Some(key.clone()))),
            Some(Err(krate)) => Some((EdgeTarget::External(krate), None)),
            None => None,
        };
        let callee = resolved.as_ref().and_then(|(_, c)| c.clone());
        let lent: Vec<Lent> = (call.args.iter().enumerate())
            .filter_map(|(param, arg)| {
                let arg: &ArgFrom = arg.as_ref().filter(|arg| arg.lent_mut)?;
                let place = match arg.place.exact() {
                    Some(path) => LentPlace::Exact(ParamPlace::of(path)),
                    None => LentPlace::Within(ParamPlace::of(arg.place.path())),
                };
                Some(Lent {
                    callee: callee.clone(),
                    param,
                    place,
                })
            })
            .collect();
        let joined = resolved.map(|(to, _)| Call {
            to,
            paths: call.callee_paths,
            tried: call.tried,
        });
        (joined, lent)
    }
}
