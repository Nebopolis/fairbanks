//! Python's items: each class and function, a decorated one among them, each
//! method under its class, and each name a plain or annotated assignment
//! binds at the top of a module or class body, `Track.LAYOUT`. A block a
//! module or class body runs at its top, as `if`, `try` or `with`, adds its
//! items to that body's. Nothing inside a function is an item.

use tree_sitter::Node;

use super::{Declared, field_name};
use crate::reader::{children, text};

/// The items of the module whose parse is `root`, in source order.
pub(super) fn declared<'t>(src: &str, root: Node<'t>) -> Vec<Declared<'t>> {
    todo!()
}

/// Adds the items of the module or class body, or the block of it, `holder`.
fn body<'t>(src: &str, holder: Node<'t>, steps: &mut Vec<String>, out: &mut Vec<Declared<'t>>) {
    todo!()
}

/// Adds the class or function `definition`, written as `outer`, and a
/// class's body.
fn define<'t>(
    src: &str,
    definition: Node<'t>,
    outer: Node<'t>,
    steps: &mut Vec<String>,
    out: &mut Vec<Declared<'t>>,
) {
    todo!()
}

/// Adds each name the `assignment` of the statement `outer` binds.
fn assigned<'t>(
    src: &str,
    assignment: Node<'t>,
    outer: Node<'t>,
    steps: &[String],
    out: &mut Vec<Declared<'t>>,
) {
    todo!()
}
