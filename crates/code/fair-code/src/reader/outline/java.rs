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
    let mut out = Vec::new();
    items(src, root, &mut Vec::new(), &mut out);
    out
}

/// Adds the items declared directly in `holder`, a unit or a body.
fn items<'t>(src: &str, holder: Node<'t>, steps: &mut Vec<String>, out: &mut Vec<Declared<'t>>) {
    for node in children(holder) {
        match node.kind() {
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration" => {
                let Some((name, at)) = field_name(src, node, "name") else {
                    continue;
                };
                out.push(Declared::new(steps, name, at, node));
                if let Some(body) = node.child_by_field_name("body") {
                    steps.push(name.to_owned());
                    items(src, body, steps, out);
                    steps.pop();
                }
            }
            "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration"
            | "annotation_type_element_declaration"
            | "enum_constant" => {
                if let Some((name, at)) = field_name(src, node, "name") {
                    out.push(Declared::new(steps, name, at, node));
                }
            }
            "field_declaration" | "constant_declaration" => {
                let mut cursor = node.walk();
                for declarator in node.children_by_field_name("declarator", &mut cursor) {
                    if let Some((name, at)) = field_name(src, declarator, "name") {
                        out.push(Declared::new(steps, name, at, node));
                    }
                }
            }
            "enum_body" | "enum_body_declarations" | "ERROR" => {
                items(src, node, steps, out);
            }
            _ => {}
        }
    }
}
