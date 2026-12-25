//! C++'s items: each class, struct, union and enum, its enumerators under
//! it, each function declared or defined, each method and field of a class
//! body, each variable declared at the top of a namespace, and each macro a
//! `#define` names, and each name a `typedef` gives, which names the
//! anonymous type it defines. A namespace is a step of the names under it and no item
//! itself, and an anonymous one adds no step. A template's item is the item
//! it declares, named with no template arguments, and an attribute or a
//! `extern "C"` block adds nothing. A definition outside its class is named
//! by the steps its declarator writes, under its namespaces,
//! `ns::Handler::create`. Overloads, and a declaration and its definition in
//! one file, share a name and are one item.

use tree_sitter::Node;

use super::{Declared, field_name};
use crate::reader::{children, text};

/// The items of the translation unit whose parse is `root`, in source order.
pub(super) fn declared<'t>(src: &str, root: Node<'t>) -> Vec<Declared<'t>> {
    todo!()
}

/// Adds the items declared directly in `holder`, each written as the
/// template `template` where `holder` is one's declaration.
fn items<'t>(
    src: &str,
    holder: Node<'t>,
    template: Option<Node<'t>>,
    steps: &mut Vec<String>,
    out: &mut Vec<Declared<'t>>,
) {
    todo!()
}

/// Adds the class, struct, union or enum `node` declares as `written`, with
/// its body, and what the body declares. One with no body is no item, and one
/// with no name of its own goes by `typedef_name`, which a typedef gives it.
fn specifier<'t>(
    src: &str,
    node: Node<'t>,
    typedef_name: Option<&(Node<'t>, Vec<String>)>,
    written: Node<'t>,
    steps: &mut Vec<String>,
    out: &mut Vec<Declared<'t>>,
) {
    todo!()
}

/// The item whose steps are `name`, written at the node `at`, under `steps`.
fn under<'t>(steps: &[String], at: Node<'t>, name: &[String], node: Node<'t>) -> Declared<'t> {
    todo!()
}

/// The node that names what the declarator `node` declares, under its
/// pointers, references, arrays, parentheses and initializer.
fn declarator(node: Node<'_>) -> Option<Node<'_>> {
    todo!()
}

/// The steps a name is written in, with no template arguments.
fn path(src: &str, node: Node<'_>) -> Vec<String> {
    todo!()
}
