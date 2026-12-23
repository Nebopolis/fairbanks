use fair_facts::{CodeOrigin, NameUse, Segment, TypePathUse};
use rustc_hir::def::{CtorKind, CtorOf, DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{
    AmbigArg, Expr, ExprKind, HirId, Item, ItemKind, Pat, PatKind, Path, QPath, TyKind, UseTree,
};
use rustc_middle::hir::nested_filter;
use rustc_middle::ty::{self, Instance, TyCtxt, TypeckResults, Unnormalized};
use rustc_span::Span;
use rustc_span::hygiene::{ExpnKind, MacroKind};

use crate::facts::Builder;
use crate::items;

/// Walks the crate's items and bodies for its names of another repository crate's items and its type paths.
pub(crate) fn walk(facts: &mut Builder<'_>) {
    let tcx = facts.tcx;
    let mut walker = Walker {
        facts,
        typeck: None,
        in_use: false,
        item_origin: None,
        in_bang: 0,
    };
    tcx.hir_walk_toplevel_module(&mut walker);
}

struct Walker<'a, 'tcx> {
    facts: &'a mut Builder<'tcx>,
    typeck: Option<&'tcx TypeckResults<'tcx>>,
    /// Whether the walk is inside a `use` item.
    in_use: bool,
    /// The origin of the macro-made item the walk is inside, none for an item of the source.
    item_origin: Option<CodeOrigin>,
    /// How many function-like macro calls the walk is inside.
    in_bang: u32,
}

impl<'tcx> Walker<'_, 'tcx> {
    fn tcx(&self) -> TyCtxt<'tcx> {
        self.facts.tcx
    }

    /// How the code at `span` came to be compiled.
    fn origin(&self, span: Span) -> CodeOrigin {
        if let Some(origin) = self.item_origin.filter(|origin| origin.is_generated()) {
            return origin;
        }
        if let Some(origin) = Builder::expansion(span) {
            return origin;
        }
        if self.in_bang > 0 || self.item_origin.is_some() {
            CodeOrigin::MacroInput
        } else {
            CodeOrigin::Source
        }
    }

    /// The typeck results that hold `id`; a node in a nested item's signature has none.
    fn typeck_of(&self, id: HirId) -> Option<&'tcx TypeckResults<'tcx>> {
        self.typeck.filter(|typeck| typeck.hir_owner == id.owner)
    }

    /// Records a name of `def_id` at `span`, through the trait's item `trait_item` when the name is a call through a trait, when it names an item of another crate of the repository outside a `use` item.
    fn reference(&mut self, def_id: DefId, span: Span, trait_item: Option<DefId>) {
        if self.in_use {
            return;
        }
        let tcx = self.tcx();
        let def_id = self.facts.named(def_id);
        if matches!(
            tcx.def_kind(def_id),
            DefKind::TyParam | DefKind::ConstParam | DefKind::LifetimeParam
        ) {
            return;
        }
        // The lift joins a crate's own items from its sources, so it reads only names of another crate's.
        if !self.of_another_crate(def_id)
            && !trait_item.is_some_and(|item| self.of_another_crate(item))
        {
            return;
        }
        let Some(at) = self.facts.place(span) else {
            return;
        };
        let origin = self.origin(span);
        let to = self.facts.item(def_id);
        let trait_item = trait_item.map(|item| self.facts.item(item));
        self.facts.names.push(NameUse {
            to,
            trait_item,
            at,
            origin,
        });
    }

    /// Whether `def_id` is an item of another crate whose sources are in the checkout.
    fn of_another_crate(&mut self, def_id: DefId) -> bool {
        !def_id.is_local() && self.facts.is_repository(def_id.krate)
    }

    /// A name resolved by type: the item, and for a call through a trait the impl's item that runs.
    fn resolved(&mut self, id: HirId, def_id: DefId, span: Span) {
        let tcx = self.tcx();
        if tcx.trait_of_assoc(def_id).is_none() {
            self.reference(def_id, span, None);
            return;
        }
        let ran = self.typeck_of(id).and_then(|typeck| {
            let args = tcx.erase_and_anonymize_regions(typeck.node_args(id));
            let env = ty::TypingEnv::post_analysis(tcx, id.owner.to_def_id());
            Instance::try_resolve(tcx, env, def_id, args).ok().flatten()
        });
        match ran.map(|instance| instance.def_id()) {
            Some(impl_item) if impl_item != def_id => {
                self.reference(impl_item, span, Some(def_id));
            }
            _ => self.reference(def_id, span, None),
        }
    }

    /// A type-relative path of a signature or a bound written in the source, such as `Self::Fault`, with the struct, enum or union rustc normalizes it to.
    fn type_path(&mut self, hir_ty: &'tcx rustc_hir::Ty<'tcx>) {
        let TyKind::Path(QPath::TypeRelative(own, last)) = hir_ty.kind else {
            return;
        };
        let TyKind::Path(QPath::Resolved(None, path)) = own.kind else {
            return;
        };
        if hir_ty.span.from_expansion() || self.typeck_of(hir_ty.hir_id).is_some() {
            return;
        }
        let tcx = self.tcx();
        let lowered = rustc_hir_analysis::lower_ty(tcx, hir_ty);
        let owner = tcx.hir_get_parent_item(hir_ty.hir_id).to_def_id();
        let env = ty::TypingEnv::post_analysis(tcx, owner);
        let Ok(normal) = tcx.try_normalize_erasing_regions(env, Unnormalized::new(lowered)) else {
            return;
        };
        let (Some(adt), Some(at)) = (normal.ty_adt_def(), self.facts.place(own.span)) else {
            return;
        };
        let words = (path.segments.iter().map(|segment| segment.ident))
            .chain([last.ident])
            .map(|ident| Segment::from(ident.as_str()))
            .collect();
        let to = self.facts.item(adt.did());
        self.facts.paths.push(TypePathUse { at, words, to });
    }

    fn res(&mut self, res: Res, span: Span) {
        if let Res::Def(_, def_id) = res {
            self.reference(def_id, span, None);
        }
    }

    /// Walks an item whose origin is `def_id`'s with `walk`.
    fn within(&mut self, def_id: DefId, walk: impl FnOnce(&mut Self)) {
        let old = self.item_origin;
        let origin = items::origin(self.facts, def_id);
        if !origin.is_source() && !old.is_some_and(CodeOrigin::is_generated) {
            self.item_origin = Some(origin);
        }
        walk(self);
        self.item_origin = old;
    }
}

impl<'tcx> Visitor<'tcx> for Walker<'_, 'tcx> {
    type NestedFilter = nested_filter::All;
    type MaybeTyCtxt = TyCtxt<'tcx>;

    fn maybe_tcx(&mut self) -> TyCtxt<'tcx> {
        self.facts.tcx
    }

    fn visit_nested_body(&mut self, id: rustc_hir::BodyId) {
        let tcx = self.tcx();
        let old = self.typeck.replace(tcx.typeck_body(id));
        let body = tcx.hir_body(id);
        self.visit_body(body);
        self.typeck = old;
    }

    fn visit_item(&mut self, item: &'tcx Item<'tcx>) {
        self.within(item.owner_id.to_def_id(), |walker| {
            let in_use = walker.in_use;
            walker.in_use = matches!(item.kind, ItemKind::Use(..));
            intravisit::walk_item(walker, item);
            walker.in_use = in_use;
        });
    }

    fn visit_impl_item(&mut self, item: &'tcx rustc_hir::ImplItem<'tcx>) {
        self.within(item.owner_id.to_def_id(), |walker| {
            intravisit::walk_impl_item(walker, item);
        });
    }

    fn visit_trait_item(&mut self, item: &'tcx rustc_hir::TraitItem<'tcx>) {
        self.within(item.owner_id.to_def_id(), |walker| {
            intravisit::walk_trait_item(walker, item);
        });
    }

    fn visit_use(
        &mut self,
        tree: &'tcx UseTree<'tcx>,
        id: HirId,
        _def_id: rustc_hir::def_id::LocalDefId,
    ) {
        let in_use = self.in_use;
        self.in_use = true;
        intravisit::walk_use(self, tree, id);
        self.in_use = in_use;
    }

    fn visit_path(&mut self, path: &Path<'tcx>, _id: HirId) {
        // The last segment names what the whole path resolves to, which a `use` path holds only on the path.
        if let Some((last, before)) = path.segments.split_last() {
            for segment in before {
                self.res(segment.res, segment.ident.span);
            }
            self.res(path.res, last.ident.span);
        }
        intravisit::walk_path(self, path);
    }

    fn visit_qpath(&mut self, qpath: &'tcx QPath<'tcx>, id: HirId, _span: Span) {
        if let QPath::TypeRelative(_, segment) = qpath
            && let Some((_, def_id)) = self
                .typeck_of(id)
                .and_then(|typeck| typeck.type_dependent_def(id))
        {
            self.resolved(id, def_id, segment.ident.span);
        }
        intravisit::walk_qpath(self, qpath, id);
    }

    fn visit_ty(&mut self, hir_ty: &'tcx rustc_hir::Ty<'tcx, AmbigArg>) {
        self.type_path(hir_ty.as_unambig_ty());
        intravisit::walk_ty(self, hir_ty);
    }

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if let Some(typeck) = self.typeck_of(expr.hir_id) {
            match expr.kind {
                ExprKind::MethodCall(segment, ..) => {
                    if let Some(def_id) = typeck.type_dependent_def_id(expr.hir_id) {
                        self.resolved(expr.hir_id, def_id, segment.ident.span);
                    }
                }
                ExprKind::Field(base, ident) => {
                    if let Some(adt) = typeck.expr_ty_adjusted(base).peel_refs().ty_adt_def()
                        && let Some(index) = typeck.opt_field_index(expr.hir_id)
                        && (adt.is_struct() || adt.is_union())
                    {
                        self.reference(adt.non_enum_variant().fields[index].did, ident.span, None);
                    }
                }
                ExprKind::Struct(qpath, fields, _) => {
                    let res = typeck.qpath_res(qpath, expr.hir_id);
                    if let Some(adt) = typeck.expr_ty(expr).ty_adt_def() {
                        let variant = adt.variant_of_res(res);
                        for field in fields {
                            if let Some(index) = typeck.opt_field_index(field.hir_id) {
                                self.reference(variant.fields[index].did, field.ident.span, None);
                            }
                        }
                    }
                }
                ExprKind::Path(_) => {
                    // A tuple constructor, called or passed as a function, builds every field.
                    if let ty::FnDef(ctor, _) = typeck.expr_ty(expr).kind()
                        && let DefKind::Ctor(of, CtorKind::Fn) = self.tcx().def_kind(*ctor)
                    {
                        let tcx = self.tcx();
                        let adt = match of {
                            CtorOf::Struct => tcx.adt_def(tcx.parent(*ctor)),
                            CtorOf::Variant => tcx.adt_def(tcx.parent(tcx.parent(*ctor))),
                        };
                        let fields: Vec<DefId> = (adt.variant_with_ctor_id(*ctor).fields.iter())
                            .map(|field| field.did)
                            .collect();
                        for field in fields {
                            self.reference(field, expr.span, None);
                        }
                    }
                }
                _ => {}
            }
        }
        let bang = expr.span.from_expansion()
            && matches!(
                expr.span.ctxt().outer_expn_data().kind,
                ExpnKind::Macro(MacroKind::Bang, _)
            );
        self.in_bang += u32::from(bang);
        intravisit::walk_expr(self, expr);
        self.in_bang -= u32::from(bang);
    }

    fn visit_pat(&mut self, pat: &'tcx Pat<'tcx>) {
        if let Some(typeck) = self.typeck_of(pat.hir_id)
            && let Some(adt) = typeck.pat_ty(pat).ty_adt_def()
        {
            match &pat.kind {
                PatKind::Struct(qpath, fields, _) => {
                    let variant = adt.variant_of_res(typeck.qpath_res(qpath, pat.hir_id));
                    for field in *fields {
                        if let Some(index) = typeck.opt_field_index(field.hir_id) {
                            self.reference(variant.fields[index].did, field.ident.span, None);
                        }
                    }
                }
                PatKind::TupleStruct(qpath, parts, dots) => {
                    let variant = adt.variant_of_res(typeck.qpath_res(qpath, pat.hir_id));
                    // The parts after a `..` stand for the last fields.
                    let skipped = variant.fields.len().saturating_sub(parts.len());
                    for (at, part) in parts.iter().enumerate() {
                        let index = match dots.as_opt_usize() {
                            Some(dots) if at >= dots => at + skipped,
                            _ => at,
                        };
                        if let Some(field) = variant.fields.iter().nth(index) {
                            self.reference(field.did, part.span, None);
                        }
                    }
                }
                _ => {}
            }
        }
        intravisit::walk_pat(self, pat);
    }
}
