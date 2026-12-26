use tree_sitter::Node;

use super::{Declared, field_name};
use crate::reader::{children, text};

pub(super) fn declared<'t>(src: &str, root: Node<'t>) -> Vec<Declared<'t>> {
    let mut out = Vec::new();
    body(src, root, &mut Vec::new(), &mut out);
    out
}

fn body<'t>(src: &str, holder: Node<'t>, steps: &mut Vec<String>, out: &mut Vec<Declared<'t>>) {
    for node in children(holder) {
        match node.kind() {
            "class_definition" | "function_definition" => define(src, node, node, steps, out),
            "decorated_definition" => {
                if let Some(definition) = node.child_by_field_name("definition") {
                    define(src, definition, node, steps, out);
                }
            }
            "expression_statement" => {
                for assignment in children(node) {
                    if assignment.kind() == "assignment" {
                        assigned(src, assignment, node, steps, out);
                    }
                }
            }
            // Blocks open no scope in Python, so their items belong to the enclosing module or class.
            "if_statement" | "elif_clause" | "else_clause" | "for_statement"
            | "while_statement" | "match_statement" | "case_clause" | "try_statement"
            | "except_clause" | "finally_clause" | "with_statement" | "block" | "ERROR" => {
                body(src, node, steps, out);
            }
            _ => {}
        }
    }
}

fn define<'t>(
    src: &str,
    definition: Node<'t>,
    outer: Node<'t>,
    steps: &mut Vec<String>,
    out: &mut Vec<Declared<'t>>,
) {
    let Some((name, at)) = field_name(src, definition, "name") else {
        return;
    };
    // `outer` includes any decorators, so they count toward the item's hash.
    out.push(Declared::new(steps, name, at, outer));
    // Function bodies are not entered: their locals are not items.
    if definition.kind() == "class_definition"
        && let Some(class_body) = definition.child_by_field_name("body")
    {
        steps.push(name.to_owned());
        body(src, class_body, steps, out);
        steps.pop();
    }
}

fn assigned<'t>(
    src: &str,
    assignment: Node<'t>,
    outer: Node<'t>,
    steps: &[String],
    out: &mut Vec<Declared<'t>>,
) {
    if let Some(left) = assignment.child_by_field_name("left") {
        let targets = match left.kind() {
            "identifier" => vec![left],
            "pattern_list" | "tuple_pattern" => children(left)
                .into_iter()
                .filter(|part| part.kind() == "identifier")
                .collect(),
            _ => Vec::new(),
        };
        for target in targets {
            out.push(Declared::new(steps, text(src, target), target, outer));
        }
    }
    // A chain such as `a = b = 1` nests the later targets on the right.
    if let Some(right) = assignment.child_by_field_name("right")
        && right.kind() == "assignment"
    {
        assigned(src, right, outer, steps, out);
    }
}
