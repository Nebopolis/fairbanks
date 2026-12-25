//! Java's items: each class, interface, enum, record and annotation type, a
//! nested one under its holder, and in each type body its methods, its
//! constructors by the type's name, each variable a field declares, an
//! enum's constants and an annotation type's elements, `Constants.TRACK1`.
//! An annotation adds nothing to its item's name. Overloads share a name and
//! are one item.

use tree_sitter::Node;

use super::{Declared, field_name};
use crate::reader::children;

/// The items of the compilation unit whose parse is `root`, in source order.
pub(super) fn declared<'t>(src: &str, root: Node<'t>) -> Vec<Declared<'t>> {
    todo!()
}

/// Adds the items declared directly in `holder`, a unit or a body.
fn items<'t>(src: &str, holder: Node<'t>, steps: &mut Vec<String>, out: &mut Vec<Declared<'t>>) {
    todo!()
}
