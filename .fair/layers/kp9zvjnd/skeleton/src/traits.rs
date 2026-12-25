//! A trait and its impls as the design states them until an interface is a
//! type values provide: an interface with an op per method, a record that
//! stands for `dyn T` and `impl T`, an ask record per op of several inputs,
//! and a row from each op to its method and to each method of an impl of the trait for a type the
//! design has a node of.

use std::collections::BTreeSet;

use fair_base::{Name, NodePath};
use fair_code::{CodeIdent, CodeItem, ItemKey, NameCase, TypeParam, TypePath};
use fair_lang::{MadeLine, MadeOp, MadeType};

use crate::layout::Home;
use crate::lifting::Lifting;
use crate::types::TypeAt;
use crate::writer::unused;

/// The names the op of the method `rust` takes, the first its interface leaves free.
pub(crate) fn op_names(rust: &CodeIdent) -> [String; 2] {
    todo!()
}

impl Lifting<'_> {
    /// A trait's value record, its interface with an op per method, the ask
    /// records of ops of more than one input, and the row that ties each op to its method.
    pub(crate) fn write_trait(
        &mut self,
        key: &ItemKey,
        item: &CodeItem,
        home: &Home,
        generics: &[TypeParam],
        supertraits: &[TypePath],
    ) {
        todo!()
    }

    /// Ties each method of an impl of the trait `tr` for the type `ty`, by its key, to the op node
    /// of the trait's method of its name, where the design has a node of `ty` and that op has a
    /// node.
    pub(crate) fn tie_impl(
        &mut self,
        ty: &ItemKey,
        tr: &ItemKey,
        methods: &[(ItemKey, &CodeIdent)],
    ) {
        todo!()
    }
}
