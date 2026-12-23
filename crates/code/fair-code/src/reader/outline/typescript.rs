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
    let mut out = Vec::new();
    items(src, root, None, &mut Vec::new(), &mut out);
    out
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
    for node in children(holder) {
        let written = wrapper.unwrap_or(node);
        match node.kind() {
            "function_declaration"
            | "generator_function_declaration"
            | "function_signature"
            | "type_alias_declaration" => {
                if let Some((name, at)) = field_name(src, node, "name") {
                    out.push(Declared::new(steps, name, at, written));
                }
            }
            "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "enum_declaration" => {
                let Some((name, at)) = field_name(src, node, "name") else {
                    continue;
                };
                out.push(Declared::new(steps, name, at, written));
                if let Some(body) = node.child_by_field_name("body") {
                    steps.push(name.to_owned());
                    items(src, body, None, steps, out);
                    steps.pop();
                }
            }
            "internal_module" | "module" => {
                let before = steps.len();
                if let Some((name, at)) = field_name(src, node, "name") {
                    // A string names one step, as a quoted member does.
                    if at.kind() == "string" {
                        steps.push(name.trim_matches(['"', '\'']).to_owned());
                    } else {
                        steps.extend(name.split('.').map(str::to_owned));
                    }
                }
                if let Some(body) = node.child_by_field_name("body") {
                    items(src, body, None, steps, out);
                }
                steps.truncate(before);
            }
            "lexical_declaration" | "variable_declaration" => {
                for each in children(node) {
                    if each.kind() == "variable_declarator"
                        && let Some(name) = each.child_by_field_name("name")
                        && name.kind() == "identifier"
                    {
                        out.push(Declared::new(steps, text(src, name), name, written));
                    }
                }
            }
            "method_definition"
            | "public_field_definition"
            | "abstract_method_signature"
            | "method_signature"
            | "property_signature"
            | "enum_assignment" => {
                if let Some(at) = node.child_by_field_name("name")
                    && let Some(name) = member(src, at)
                {
                    out.push(Declared::new(steps, &name, at, node));
                }
            }
            // A bare enum member.
            "property_identifier" | "string" if holder.kind() == "enum_body" => {
                if let Some(name) = member(src, node) {
                    out.push(Declared::new(steps, &name, node, node));
                }
            }
            "export_statement"
            | "ambient_declaration"
            | "class_body"
            | "interface_body"
            | "enum_body"
            | "ERROR" => {
                let wrap = matches!(node.kind(), "export_statement" | "ambient_declaration")
                    .then_some(node);
                items(src, node, wrap, steps, out);
            }
            _ => {}
        }
    }
}

/// A member's name as its source writes it, a string's without its quotes;
/// none for a computed one.
fn member(src: &str, name: Node<'_>) -> Option<String> {
    match name.kind() {
        "computed_property_name" => None,
        "string" => Some(text(src, name).trim_matches(['"', '\'']).to_owned()),
        _ => Some(text(src, name).to_owned()),
    }
}
