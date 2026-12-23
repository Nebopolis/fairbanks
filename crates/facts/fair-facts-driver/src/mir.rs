use std::collections::{HashMap, HashSet, VecDeque};

use fair_facts::{
    ArgFrom, ArgPlace, CallBlock, CallFact, CallPaths, FieldStep, FnBody, ParamPath, Segment,
};
use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::mir::visit::Visitor;
use rustc_middle::mir::{
    AggregateKind, BasicBlock, BasicBlockData, Body, Local, Location, Operand, Place, PlaceTy,
    ProjectionElem, RETURN_PLACE, Rvalue, START_BLOCK, StatementKind, Terminator, TerminatorKind,
};
use rustc_middle::ty::{self, GenericArgsRef, Instance, InstanceKind, Ty, TyCtxt};
use rustc_span::Spanned;

use crate::facts::Builder;

/// Each function's body, its closures' calls with its own: the calls it makes in the order of its blocks and the places under its parameters it writes, from its optimized MIR with no callee inlined.
pub(crate) fn bodies(facts: &mut Builder<'_>) {
    let tcx = facts.tcx;
    let mut slots: HashMap<DefId, usize> = HashMap::new();
    for local in tcx.hir_body_owners() {
        let def_id = local.to_def_id();
        let kind = tcx.def_kind(def_id);
        if !matches!(kind, DefKind::Fn | DefKind::AssocFn | DefKind::Closure)
            || !tcx.is_mir_available(def_id)
        {
            continue;
        }
        let root = tcx.typeck_root_def_id(def_id);
        let read = Read::of(facts, tcx.optimized_mir(def_id), root != def_id);
        let (calls, blocks) = read.calls(facts);
        let writes = read.writes();
        let slot = *slots.entry(root).or_insert_with(|| {
            let owner = facts.item(root);
            facts.bodies.push(FnBody {
                owner,
                calls: Vec::new(),
                blocks: Vec::new(),
                writes: Vec::new(),
            });
            facts.bodies.len() - 1
        });
        if let Some(body) = facts.bodies.get_mut(slot) {
            let base = u32::try_from(body.calls.len()).unwrap_or(u32::MAX);
            body.calls.extend(calls);
            body.writes.extend(writes);
            if root == def_id {
                body.blocks = blocks
                    .into_iter()
                    .map(|mut block| {
                        block.call = block.call.map(|at| at.saturating_add(base));
                        block
                    })
                    .collect();
            }
        }
    }
}

/// The calls whose blocks a call's paths are read over: those of one item whose result a `?` takes alike, from the same exact argument places, or with any arguments.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Group {
    to: DefId,
    tried: bool,
    /// Each argument's place where the body names it exactly, else none; none for any arguments.
    places: Option<Vec<Option<ParamPath>>>,
}

/// One body read for its calls and writes.
struct Read<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    /// A closure's body, whose calls are made sometimes and whose parameters are not its root's.
    in_closure: bool,
    /// The place under a parameter each argument and each written place names, by its operand's or its place's spot in the body.
    under: HashMap<Place<'tcx>, ArgPlace>,
    /// The blocks that return an error: a `?`'s early return, or an explicit `Err`.
    residual: HashSet<BasicBlock>,
    /// The locals a `?` takes, each the result of a call.
    tried: HashSet<Local>,
}

impl<'a, 'tcx> Read<'a, 'tcx> {
    fn of(facts: &mut Builder<'tcx>, body: &'a Body<'tcx>, in_closure: bool) -> Read<'a, 'tcx> {
        let tcx = facts.tcx;
        let items = tcx.lang_items();
        let calls_to = |data: &BasicBlockData<'tcx>, item: Option<DefId>| {
            let TerminatorKind::Call { func, args, .. } = &data.terminator().kind else {
                return None;
            };
            let (callee, _) = func.const_fn_def()?;
            (Some(callee) == item).then(|| args.clone())
        };
        let err = items.result_err_variant();
        let returns_err = |data: &BasicBlockData<'tcx>| {
            data.statements.iter().any(|statement| {
                let StatementKind::Assign(assign) = &statement.kind else {
                    return false;
                };
                let (to, value) = &**assign;
                let Rvalue::Aggregate(kind, _) = value else {
                    return false;
                };
                let AggregateKind::Adt(adt, variant, ..) = **kind else {
                    return false;
                };
                *to == Place::return_place()
                    && err == Some(tcx.adt_def(adt).variant(variant).def_id)
            })
        };
        let mut residual = HashSet::new();
        let mut tried = HashSet::new();
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            if calls_to(data, items.from_residual_fn()).is_some() || returns_err(data) {
                residual.insert(bb);
            }
            if let Some(args) = calls_to(data, items.branch_fn())
                && let Some(Operand::Move(place) | Operand::Copy(place)) =
                    args.first().map(|arg| &arg.node)
                && place.projection.is_empty()
            {
                tried.insert(place.local);
            }
        }
        let mut read = Read {
            tcx,
            body,
            in_closure,
            under: HashMap::new(),
            residual,
            tried,
        };
        if !in_closure {
            read.under = read.places(facts);
        }
        read
    }

    /// The place under a parameter each place the body passes, borrows or writes names, through the locals assigned once, in the order of the blocks, from such a place by value, by a borrow or by a cast.
    fn places(&self, facts: &mut Builder<'tcx>) -> HashMap<Place<'tcx>, ArgPlace> {
        let mut assigned: HashMap<Local, u32> = HashMap::new();
        for data in self.body.basic_blocks.iter() {
            for statement in &data.statements {
                if let StatementKind::Assign(assign) = &statement.kind
                    && assign.0.projection.is_empty()
                {
                    *assigned.entry(assign.0.local).or_default() += 1;
                }
            }
            if let TerminatorKind::Call { destination, .. } = &data.terminator().kind
                && destination.projection.is_empty()
            {
                *assigned.entry(destination.local).or_default() += 2;
            }
        }
        let mut holds: HashMap<Local, ArgPlace> = HashMap::new();
        let mut under: HashMap<Place<'tcx>, ArgPlace> = HashMap::new();
        let mut name = |place: Place<'tcx>, holds: &HashMap<Local, ArgPlace>| {
            let named = self.under_in(facts, holds, place);
            if let Some(named) = &named {
                under.insert(place, named.clone());
            }
            named
        };
        for bb in self.body.basic_blocks.reverse_postorder() {
            let data = &self.body.basic_blocks[*bb];
            for statement in &data.statements {
                let StatementKind::Assign(assign) = &statement.kind else {
                    continue;
                };
                let (to, value) = &**assign;
                name(*to, &holds);
                if let Rvalue::Aggregate(_, operands) = value {
                    for operand in operands {
                        if let Operand::Copy(place) | Operand::Move(place) = operand {
                            name(*place, &holds);
                        }
                    }
                }
                let Some(named) = source(value).and_then(|from| name(*from, &holds)) else {
                    continue;
                };
                if to.projection.is_empty()
                    && !self.is_param(to.local)
                    && assigned.get(&to.local) == Some(&1)
                {
                    holds.insert(to.local, named);
                }
            }
            if let TerminatorKind::Call {
                args, destination, ..
            } = &data.terminator().kind
            {
                name(*destination, &holds);
                for arg in args {
                    if let Operand::Copy(place) | Operand::Move(place) = &arg.node {
                        name(*place, &holds);
                    }
                }
            }
        }
        under
    }

    /// Whether `local` is a parameter.
    fn is_param(&self, local: Local) -> bool {
        (1..=self.body.arg_count).contains(&local.as_usize())
    }

    /// The place under a parameter `place` names, through the locals `holds` knows: its fields named where each is a struct's of the checkout or a tuple's, through derefs. At the first projection that is none of these, or past [`ParamPath::MAX_DEPTH`] fields, it is within the place before.
    fn under_in(
        &self,
        facts: &mut Builder<'tcx>,
        holds: &HashMap<Local, ArgPlace>,
        place: Place<'tcx>,
    ) -> Option<ArgPlace> {
        let mut path = if self.is_param(place.local) {
            ParamPath {
                param: u16::try_from(place.local.as_usize() - 1).ok()?,
                fields: Vec::new(),
            }
        } else {
            let held = holds.get(&place.local)?;
            let Some(path) = held.exact() else {
                return Some(held.clone());
            };
            path.clone()
        };
        let mut ty = PlaceTy::from_ty(self.body.local_decls[place.local].ty);
        for elem in place.projection {
            match elem {
                ProjectionElem::Deref => {}
                ProjectionElem::Field(field, _) if path.fields.len() < ParamPath::MAX_DEPTH => {
                    match Self::field(facts, ty, field.as_usize()) {
                        Some(name) => path.fields.push(name),
                        None => return Some(ArgPlace::Within(path)),
                    }
                }
                _ => return Some(ArgPlace::Within(path)),
            }
            ty = ty.projection_ty(self.tcx, elem);
        }
        Some(ArgPlace::Exact(path))
    }

    /// The field step `at` of a place of type `ty`: a struct's of the checkout by its name, a tuple's by its number, none for any other.
    fn field(facts: &mut Builder<'tcx>, ty: PlaceTy<'tcx>, at: usize) -> Option<FieldStep> {
        if ty.variant_index.is_some() {
            return None;
        }
        match ty.ty.kind() {
            ty::Adt(adt, _) if adt.is_struct() && facts.is_repository(adt.did().krate) => {
                let field = adt.non_enum_variant().fields.iter().nth(at)?;
                Some(FieldStep::Named(Segment::from(field.name.as_str())))
            }
            ty::Tuple(_) => u16::try_from(at).ok().map(FieldStep::Tuple),
            _ => None,
        }
    }

    /// Whether a value of `ty` lends what it points at `&mut`.
    fn lends(ty: Ty<'tcx>) -> bool {
        matches!(ty.kind(), ty::Ref(_, _, mutability) if mutability.is_mut())
    }

    /// The places under its parameters the body writes: by an assignment or a call's result through a deref of a parameter or of a local that holds a `&mut` borrow of one, each one it lends `&mut` into a closure or a value it builds, and each one it returns a `&mut` borrow of, which its caller writes through.
    fn writes(&self) -> Vec<ParamPath> {
        let mut found: Vec<&ParamPath> = Vec::new();
        let mut write = |place: &Place<'tcx>| {
            if let Some(under) = self.under.get(place)
                && !found.contains(&under.path())
            {
                found.push(under.path());
            }
        };
        let through = |place: &Place<'tcx>| {
            place.projection.first() == Some(&ProjectionElem::Deref)
                && Self::lends(self.body.local_decls[place.local].ty)
        };
        for data in self.body.basic_blocks.iter() {
            for statement in &data.statements {
                let StatementKind::Assign(assign) = &statement.kind else {
                    continue;
                };
                let (to, value) = &**assign;
                if through(to) {
                    write(to);
                }
                if to.local == RETURN_PLACE
                    && Self::lends(value.ty(self.body, self.tcx))
                    && let Some(from) = source(value)
                {
                    write(from);
                }
                if let Rvalue::Aggregate(_, operands) = value {
                    for operand in operands {
                        if let Operand::Copy(place) | Operand::Move(place) = operand
                            && Self::lends(place.ty(self.body, self.tcx).ty)
                        {
                            write(place);
                        }
                    }
                }
            }
            if let TerminatorKind::Call { destination, .. } = &data.terminator().kind
                && through(destination)
            {
                write(destination);
            }
        }
        found.into_iter().cloned().collect()
    }

    /// The body's calls and the function items it passes as values, in the order of its blocks, with its compressed control-flow graph. A call is made on the paths that pass it or another call of its callee from the same exact argument places whose result a `?` takes alike, so a call made in every arm of a match is made always; its callee is made on the paths that pass any call of it whose result a `?` takes alike.
    fn calls(&self, facts: &mut Builder<'tcx>) -> (Vec<CallFact>, Vec<CallBlock>) {
        let mut out = Vec::new();
        // Each call's spot in `out`, with its group by its places and its group with any arguments.
        let mut sites: Vec<(usize, Group, Group)> = Vec::new();
        // The blocks of the calls of each group.
        let mut blocks: HashMap<Group, HashSet<BasicBlock>> = HashMap::new();
        // The call in `out` each block makes, for the body's control-flow graph.
        let mut block_call: HashMap<BasicBlock, u32> = HashMap::new();
        for bb in self.body.basic_blocks.reverse_postorder() {
            let data = &self.body.basic_blocks[*bb];
            let mut passed = Passed { found: Vec::new() };
            passed.visit_basic_block_data(*bb, data);
            for callee in passed.found {
                out.extend(self.call(facts, callee, &[]).map(|(_, call)| CallFact {
                    paths: CallPaths::Passed,
                    callee_paths: CallPaths::Passed,
                    ..call
                }));
            }
            let TerminatorKind::Call {
                func,
                args,
                destination,
                ..
            } = &data.terminator().kind
            else {
                continue;
            };
            let Some(callee) = func.const_fn_def() else {
                continue;
            };
            let tried =
                destination.projection.is_empty() && self.tried.contains(&destination.local);
            if let Some((ran, call)) = self.call(facts, callee, args) {
                let exact = (args.iter())
                    .map(|arg| self.place(&arg.node).and_then(ArgPlace::exact).cloned())
                    .collect();
                let by_places = Group {
                    to: ran,
                    tried,
                    places: Some(exact),
                };
                let any = Group {
                    places: None,
                    ..by_places.clone()
                };
                for group in [&by_places, &any] {
                    blocks.entry(group.clone()).or_default().insert(*bb);
                }
                if let Ok(slot) = u32::try_from(out.len()) {
                    block_call.insert(*bb, slot);
                }
                sites.push((out.len(), by_places, any));
                out.push(CallFact { tried, ..call });
            }
        }
        let returns = self.reaches_return(|_| false);
        let plain = self.reaches_return(|bb| self.residual.contains(&bb));
        let made = |at: &HashSet<BasicBlock>| {
            if self.in_closure {
                CallPaths::Sometimes
            } else if returns && !self.reaches_return(|bb| at.contains(&bb)) {
                CallPaths::Always
            } else if plain
                && !self.reaches_return(|bb| at.contains(&bb) || self.residual.contains(&bb))
            {
                CallPaths::UnlessReturned
            } else {
                CallPaths::Sometimes
            }
        };
        let paths: HashMap<Group, CallPaths> = (blocks.into_iter())
            .map(|(group, at)| (group, made(&at)))
            .collect();
        for (slot, by_places, any) in sites {
            if let (Some(call), Some(by_places), Some(any)) =
                (out.get_mut(slot), paths.get(&by_places), paths.get(&any))
            {
                call.paths = *by_places;
                call.callee_paths = *any;
            }
        }
        let cfg = if self.in_closure || !returns || block_call.is_empty() {
            Vec::new()
        } else {
            self.call_blocks(&block_call)
        };
        (out, cfg)
    }

    /// The blocks reachable from the entry that can reach a return.
    fn live_blocks(&self) -> HashSet<BasicBlock> {
        let mut forward = HashSet::new();
        let mut open = VecDeque::from([START_BLOCK]);
        let mut preds: HashMap<BasicBlock, Vec<BasicBlock>> = HashMap::new();
        let mut returns = Vec::new();
        while let Some(bb) = open.pop_front() {
            if !forward.insert(bb) {
                continue;
            }
            let term = self.body.basic_blocks[bb].terminator();
            if matches!(term.kind, TerminatorKind::Return) {
                returns.push(bb);
            }
            for succ in term.successors() {
                preds.entry(succ).or_default().push(bb);
                open.push_back(succ);
            }
        }
        let mut live = HashSet::new();
        let mut back = VecDeque::from(returns);
        while let Some(bb) = back.pop_front() {
            if !live.insert(bb) {
                continue;
            }
            if let Some(ps) = preds.get(&bb) {
                back.extend(ps.iter().copied());
            }
        }
        live
    }

    /// The compressed control-flow graph of the body: blocks reachable from the entry that can reach a return, with empty single-successor pass-through blocks contracted.
    fn call_blocks(&self, block_call: &HashMap<BasicBlock, u32>) -> Vec<CallBlock> {
        let live = self.live_blocks();
        if !live.contains(&START_BLOCK) {
            return Vec::new();
        }
        let is_return = |bb: BasicBlock| {
            matches!(
                self.body.basic_blocks[bb].terminator().kind,
                TerminatorKind::Return
            )
        };
        let live_succs = |bb: BasicBlock| -> Vec<BasicBlock> {
            let mut out = Vec::new();
            for succ in self.body.basic_blocks[bb].terminator().successors() {
                if live.contains(&succ) && !out.contains(&succ) {
                    out.push(succ);
                }
            }
            out
        };
        let succs_map: HashMap<BasicBlock, Vec<BasicBlock>> =
            live.iter().map(|&bb| (bb, live_succs(bb))).collect();
        let pass_through = |bb: BasicBlock| {
            bb != START_BLOCK
                && !is_return(bb)
                && !self.residual.contains(&bb)
                && !block_call.contains_key(&bb)
                && succs_map.get(&bb).is_some_and(|s| s.len() == 1)
        };
        let resolve = |mut bb: BasicBlock| -> BasicBlock {
            let mut seen = HashSet::new();
            while pass_through(bb) && seen.insert(bb) {
                if let Some(next) = succs_map.get(&bb).and_then(|s| s.first()) {
                    bb = *next;
                } else {
                    break;
                }
            }
            bb
        };
        let mut order: Vec<BasicBlock> = Vec::new();
        let mut index_of: HashMap<BasicBlock, u32> = HashMap::new();
        let mut walk = VecDeque::from([START_BLOCK]);
        while let Some(bb) = walk.pop_front() {
            if index_of.contains_key(&bb) {
                continue;
            }
            let Ok(id) = u32::try_from(order.len()) else {
                return Vec::new();
            };
            index_of.insert(bb, id);
            order.push(bb);
            if let Some(succs) = succs_map.get(&bb) {
                for &succ in succs {
                    walk.push_back(resolve(succ));
                }
            }
        }
        order
            .into_iter()
            .map(|bb| {
                let mut next = Vec::new();
                if let Some(succs) = succs_map.get(&bb) {
                    for &succ in succs {
                        if let Some(&id) = index_of.get(&resolve(succ))
                            && !next.contains(&id)
                        {
                            next.push(id);
                        }
                    }
                }
                CallBlock {
                    call: block_call.get(&bb).copied(),
                    returns: is_return(bb),
                    residual: self.residual.contains(&bb),
                    next,
                }
            })
            .collect()
    }

    /// The item a call of `callee` reaches, and its fact with `args`, made sometimes until its sites are kinded; none where a callee outside the checkout is lent no place `&mut`, which alone a lift reads of such a call.
    fn call(
        &self,
        facts: &mut Builder<'tcx>,
        (callee, generics): (DefId, GenericArgsRef<'tcx>),
        args: &[Spanned<Operand<'tcx>>],
    ) -> Option<(DefId, CallFact)> {
        let tcx = self.tcx;
        let ran = match Instance::try_resolve(tcx, self.body.typing_env(tcx), callee, generics) {
            Ok(Some(instance)) => match instance.def {
                InstanceKind::Item(item) if !tcx.is_closure_like(item) => item,
                _ => callee,
            },
            _ => callee,
        };
        let args: Vec<Option<ArgFrom>> = args.iter().map(|arg| self.arg(&arg.node)).collect();
        let lends = args.iter().flatten().any(|arg| arg.lent_mut);
        if !facts.is_repository(ran.krate) && !lends {
            return None;
        }
        let trait_item = tcx.trait_of_assoc(callee).map(|_| facts.item(callee));
        let call = CallFact {
            to: facts.item(ran),
            trait_item,
            paths: CallPaths::Sometimes,
            callee_paths: CallPaths::Sometimes,
            tried: false,
            takes_self: tcx.is_method(callee),
            args,
        };
        Some((ran, call))
    }

    /// The place under a parameter an argument comes from, which part of it the argument is, and whether it is lent `&mut`.
    fn arg(&self, operand: &Operand<'tcx>) -> Option<ArgFrom> {
        let (Operand::Copy(place) | Operand::Move(place)) = operand else {
            return None;
        };
        Some(ArgFrom {
            place: self.under.get(place)?.clone(),
            lent_mut: Self::lends(place.ty(self.body, self.tcx).ty),
        })
    }

    /// The place under a parameter an argument comes from.
    fn place(&self, operand: &Operand<'tcx>) -> Option<&ArgPlace> {
        let (Operand::Copy(place) | Operand::Move(place)) = operand else {
            return None;
        };
        self.under.get(place)
    }

    /// Whether a path from the start reaches a return without passing a block `avoid` holds.
    fn reaches_return(&self, avoid: impl Fn(BasicBlock) -> bool) -> bool {
        let mut seen = HashSet::new();
        let mut open = VecDeque::from([START_BLOCK]);
        while let Some(at) = open.pop_front() {
            if avoid(at) || !seen.insert(at) {
                continue;
            }
            let terminator = self.body.basic_blocks[at].terminator();
            if matches!(terminator.kind, TerminatorKind::Return) {
                return true;
            }
            open.extend(terminator.successors());
        }
        false
    }
}

/// The place `value` is read from: by value, by a borrow or by a cast; none for any other value.
fn source<'v, 'tcx>(value: &'v Rvalue<'tcx>) -> Option<&'v Place<'tcx>> {
    match value {
        Rvalue::Ref(_, _, from)
        | Rvalue::CopyForDeref(from)
        | Rvalue::Use(Operand::Copy(from) | Operand::Move(from), _)
        | Rvalue::Cast(_, Operand::Copy(from) | Operand::Move(from), _) => Some(from),
        _ => None,
    }
}

/// The function items a block uses as values, not as the callee of a call.
struct Passed<'tcx> {
    found: Vec<(DefId, GenericArgsRef<'tcx>)>,
}

impl<'tcx> Visitor<'tcx> for Passed<'tcx> {
    fn visit_terminator(&mut self, terminator: &Terminator<'tcx>, location: Location) {
        if let TerminatorKind::Call { args, .. } = &terminator.kind {
            for arg in args {
                self.visit_operand(&arg.node, location);
            }
            return;
        }
        self.super_terminator(terminator, location);
    }

    fn visit_operand(&mut self, operand: &Operand<'tcx>, _location: Location) {
        if let Operand::Constant(constant) = operand
            && let ty::FnDef(def, args) = *constant.const_.ty().kind()
            && let Some(args) = args.no_bound_vars()
        {
            self.found.push((def, args));
        }
    }
}
