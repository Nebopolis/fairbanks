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
    let mut out = Vec::new();
    body(src, root, &mut Vec::new(), &mut out);
    out
}

/// Adds the items of the module or class body, or the block of it, `holder`.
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
            "if_statement" | "elif_clause" | "else_clause" | "try_statement" | "except_clause"
            | "finally_clause" | "with_statement" | "block" | "ERROR" => {
                body(src, node, steps, out);
            }
            _ => {}
        }
    }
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
    let Some((name, at)) = field_name(src, definition, "name") else {
        return;
    };
    out.push(Declared::new(steps, name, at, outer));
    if definition.kind() == "class_definition"
        && let Some(class_body) = definition.child_by_field_name("body")
    {
        steps.push(name.to_owned());
        body(src, class_body, steps, out);
        steps.pop();
    }
}

/// Adds each name the `assignment` of the statement `outer` binds.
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
    if let Some(right) = assignment.child_by_field_name("right")
        && right.kind() == "assignment"
    {
        assigned(src, right, outer, steps, out);
    }
}
