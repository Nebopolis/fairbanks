use fair_facts::{CodeOrigin, Implements, TraitImpl};
use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::TyCtxt;

use crate::facts::Builder;

/// Gathers the crate's trait impls of repository traits and their items.
pub(crate) fn gather(facts: &mut Builder<'_>) {
    let tcx = facts.tcx;
    for local in tcx.iter_local_def_id() {
        let def_id = local.to_def_id();
        if let DefKind::Impl { of_trait: true } = tcx.def_kind(def_id) {
            trait_impl(facts, local);
        } else if in_trait_impl(tcx, def_id) {
            implements(facts, def_id);
        }
    }
}

/// How the item `def_id` came to be compiled: a macro's output by its span, a derive's by its `automatically_derived` impl, else the source.
pub(crate) fn origin(facts: &Builder<'_>, def_id: DefId) -> CodeOrigin {
    let tcx = facts.tcx;
    let expansion = Builder::expansion(tcx.def_span(def_id));
    if expansion.is_some_and(CodeOrigin::is_generated) {
        return expansion.unwrap_or(CodeOrigin::Derive);
    }
    let mut at = Some(def_id);
    while let Some(def_id) = at {
        if tcx.is_automatically_derived(def_id) {
            return CodeOrigin::Derive;
        }
        at = tcx.opt_parent(def_id);
    }
    expansion.unwrap_or(CodeOrigin::Source)
}

/// Whether `def_id` is an item of a trait impl.
fn in_trait_impl(tcx: TyCtxt<'_>, def_id: DefId) -> bool {
    tcx.opt_parent(def_id)
        .is_some_and(|parent| matches!(tcx.def_kind(parent), DefKind::Impl { of_trait: true }))
}

/// An impl of a repository trait.
fn trait_impl(facts: &mut Builder<'_>, local: LocalDefId) {
    let tcx = facts.tcx;
    let def_id = local.to_def_id();
    let trait_id = tcx.impl_trait_id(def_id);
    if !facts.is_repository(trait_id.krate) {
        return;
    }
    let Some(at) = facts.place(tcx.def_span(def_id)) else {
        return;
    };
    let origin = origin(facts, def_id);
    let of_trait = facts.item(trait_id);
    facts.impls.push(TraitImpl {
        at,
        of_trait,
        origin,
    });
}

/// An item of a trait impl, which implements the trait's item.
fn implements(facts: &mut Builder<'_>, def_id: DefId) {
    let tcx = facts.tcx;
    let Some(trait_item) = tcx.trait_item_of(def_id) else {
        return;
    };
    if !facts.is_repository(trait_item.krate) {
        return;
    }
    let Some(at) = tcx
        .def_ident_span(def_id)
        .and_then(|span| facts.place(span))
    else {
        return;
    };
    let origin = origin(facts, def_id);
    let trait_item = facts.item(trait_item);
    facts.implements.push(Implements {
        trait_item,
        at,
        origin,
    });
}
