//! TypeScript's items, of `.tsx` files too: each function, class, interface,
//! type alias and enum, an enum's members under it, a class's methods and
//! fields and an interface's members under them, and each name a `const`,
//! `let` or `var` declares at the top of a module or namespace. An `export`
//! adds nothing to the name, an `export default` of a named function or
//! class is that item, and an anonymous one is no item. A decorator adds
//! nothing to its item's name. A namespace or module declaration is a step
//! of the names under it. Overloads share a name and are one item.

use tree_sitter::Node;

use super::{Declared, field_name};
use crate::reader::{children, text};

/// The items of the program whose parse is `root`, in source order.
pub(super) fn declared<'t>(src: &str, root: Node<'t>) -> Vec<Declared<'t>> {
    todo!()
}

/// Adds the items declared directly in `holder`, each written as the
/// `export` or `declare` statement `wrapper` where `holder` is one.
fn items<'t>(
    src: &str,
    holder: Node<'t>,
    wrapper: Option<Node<'t>>,
    steps: &mut Vec<String>,
    out: &mut Vec<Declared<'t>>,
) {
    todo!()
}

/// A member's name as its source writes it, a string's without its quotes;
/// none for a computed one.
fn member(src: &str, name: Node<'_>) -> Option<String> {
    todo!()
}
