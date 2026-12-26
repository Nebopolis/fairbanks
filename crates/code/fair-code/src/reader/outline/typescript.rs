use tree_sitter::Node;

use super::{Declared, field_name};
use crate::reader::{children, text};

pub(super) fn declared<'t>(src: &str, root: Node<'t>) -> Vec<Declared<'t>> {
    let mut out = Vec::new();
    items(src, root, None, &mut Vec::new(), &mut out);
    out
}

fn items<'t>(
    src: &str,
    holder: Node<'t>,
    wrapper: Option<Node<'t>>,
    steps: &mut Vec<String>,
    out: &mut Vec<Declared<'t>>,
) {
    for node in children(holder) {
        // An `export` or `declare` wrapper is part of the declaration's text.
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
                    // A quoted module name is one step, even when it contains dots.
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
            // An enum member without a value is a bare name, not an `enum_assignment`.
            "property_identifier" | "string" if holder.kind() == "enum_body" => {
                if let Some(name) = member(src, node) {
                    out.push(Declared::new(steps, &name, node, node));
                }
            }
            // A namespace neither exported nor declared parses inside an `expression_statement`.
            "export_statement"
            | "ambient_declaration"
            | "expression_statement"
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

fn member(src: &str, name: Node<'_>) -> Option<String> {
    match name.kind() {
        "computed_property_name" => None,
        "string" => Some(text(src, name).trim_matches(['"', '\'']).to_owned()),
        _ => Some(text(src, name).to_owned()),
    }
}
