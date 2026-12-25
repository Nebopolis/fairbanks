//! Kotlin's items: each class, interface, object and enum class, a nested
//! one under its holder, each function and property at the top of a file or
//! of a type body, and an enum class's entries. A companion object's members
//! are named under the class that holds it, as code names them,
//! `Constants.TRACK1`. An annotation adds nothing to its item's name, and an
//! extension function is named by its own name. Overloads share a name and
//! are one item.

use tree_sitter::Node;

use super::{Declared, field_name};
use crate::reader::{children, text};

/// The items of the file whose parse is `root`, in source order.
pub(super) fn declared<'t>(src: &str, root: Node<'t>) -> Vec<Declared<'t>> {
    todo!()
}

/// Adds the items declared directly in `holder`, a file or a body.
fn items<'t>(src: &str, holder: Node<'t>, steps: &mut Vec<String>, out: &mut Vec<Declared<'t>>) {
    todo!()
}

/// Adds the name the `variable` of the property `outer` declares.
fn property<'t>(
    src: &str,
    variable: Node<'t>,
    outer: Node<'t>,
    steps: &[String],
    out: &mut Vec<Declared<'t>>,
) {
    todo!()
}
