//! The calls of the effects a lift writes, read from the code root's
//! index: each effect's calls of the others and of the effects the design
//! holds already, made in its own body or in the body of a function it
//! calls that neither the lift nor the design has a node of. Read
//! through the compiler, each call takes a form by how it is made; read
//! through references alone, each is a call it may make, claiming no order
//! and no certainty. A call that reaches its own effect again is an error
//! in the design, so each call that would close a cycle is left out.

use std::collections::{BTreeMap, BTreeSet};

use fair_code::{CallMade, CodeIndex, CompiledBodies, ItemKey};

/// How an effect states a call of another.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallForm {
    /// In its `do`: made on every path to a return.
    Does,
    /// In its rule on `ok`: made unless a `?` returned, where its result is the lift's `result`.
    WhenOk,
    /// In a guarded rule over a boolean hole: made on some paths or read from references alone.
    May,
}

impl CallForm {
    /// The form of a call made `made` by an effect whose result is the lift's `result` where `ok_result`.
    fn of(made: CallMade, ok_result: bool) -> CallForm {
        todo!()
    }
}

/// The calls between the effects of one lift.
pub(crate) struct Calls {
    /// The effects each effect calls, each with its form, in order, with
    /// cycle-closing edges left out.
    kept: BTreeMap<ItemKey, Vec<(ItemKey, CallForm)>>,
}

impl Calls {
    /// The calls of `effects` to `targets`, `effects` among them, that the
    /// references of `index` give, followed through each other item
    /// `through` holds of, each as a call it may make, claiming no order and
    /// no certainty, with cycle-closing edges left out.
    pub(crate) fn mentioned(
        index: &CodeIndex,
        effects: &BTreeSet<ItemKey>,
        targets: &BTreeSet<ItemKey>,
        through: impl Fn(&ItemKey) -> bool,
    ) -> Calls {
        todo!()
    }

    /// The calls of `effects` to `targets`, `effects` among them, the
    /// compiler read in `compiled`, followed
    /// through each other function `through` holds of: each effect's
    /// callees in the order of its body, each once at its first place of
    /// its strongest kind across all paths of the body and its helpers, in
    /// the form that kind takes in an effect whose result is the lift's
    /// `result` where `ok_result` holds of it.
    pub(crate) fn compiled(
        compiled: &CompiledBodies,
        effects: &BTreeSet<ItemKey>,
        targets: &BTreeSet<ItemKey>,
        through: impl Fn(&ItemKey) -> bool,
        ok_result: impl Fn(&ItemKey) -> bool,
    ) -> Calls {
        todo!()
    }

    /// `calls` with cycle-closing edges left out: the edges a depth-first
    /// walk from each effect in turn, in key order, takes to an effect not
    /// on its path are kept.
    fn acyclic(calls: &BTreeMap<&ItemKey, Vec<(&ItemKey, CallForm)>>) -> Calls {
        todo!()
    }

    /// The effects `effect` calls that it states in `form`, in order.
    pub(crate) fn stated(
        &self,
        effect: &ItemKey,
        form: CallForm,
    ) -> impl Iterator<Item = &ItemKey> {
        todo!()
    }
}
