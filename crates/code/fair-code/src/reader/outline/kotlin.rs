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
    let mut out = Vec::new();
    items(src, root, &mut Vec::new(), &mut out);
    out
}

/// Adds the items declared directly in `holder`, a file or a body.
fn items<'t>(src: &str, holder: Node<'t>, steps: &mut Vec<String>, out: &mut Vec<Declared<'t>>) {
    for node in children(holder) {
        match node.kind() {
            "class_declaration" | "object_declaration" => {
                let Some((name, at)) = field_name(src, node, "name") else {
                    continue;
                };
                out.push(Declared::new(steps, name, at, node));
                steps.push(name.to_owned());
                items(src, node, steps, out);
                steps.pop();
            }
            "function_declaration" => {
                if let Some((name, at)) = field_name(src, node, "name") {
                    out.push(Declared::new(steps, name, at, node));
                }
            }
            "property_declaration" => {
                for variable in children(node) {
                    match variable.kind() {
                        "variable_declaration" => property(src, variable, node, steps, out),
                        "multi_variable_declaration" => {
                            for each in children(variable) {
                                property(src, each, node, steps, out);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "enum_entry" => {
                let name = children(node)
                    .into_iter()
                    .find(|n| n.kind() == "identifier");
                if let Some(name) = name {
                    out.push(Declared::new(steps, text(src, name), name, node));
                }
            }
            "class_body" | "enum_class_body" | "companion_object" | "ERROR" => {
                items(src, node, steps, out);
            }
            _ => {}
        }
    }
}

/// Adds the name the `variable` of the property `outer` declares.
fn property<'t>(
    src: &str,
    variable: Node<'t>,
    outer: Node<'t>,
    steps: &[String],
    out: &mut Vec<Declared<'t>>,
) {
    let name = children(variable)
        .into_iter()
        .find(|n| n.kind() == "identifier");
    if let Some(name) = name {
        out.push(Declared::new(steps, text(src, name), name, outer));
    }
}
