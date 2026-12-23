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
    let mut out = Vec::new();
    items(src, root, None, &mut Vec::new(), &mut out);
    out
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
    for node in children(holder) {
        let written = template.unwrap_or(node);
        match node.kind() {
            "namespace_definition" => {
                let before = steps.len();
                if let Some((name, _)) = field_name(src, node, "name") {
                    steps.extend(name.split("::").map(str::to_owned));
                }
                if let Some(body) = node.child_by_field_name("body") {
                    items(src, body, None, steps, out);
                }
                steps.truncate(before);
            }
            "class_specifier" | "struct_specifier" | "union_specifier" | "enum_specifier" => {
                specifier(src, node, None, written, steps, out);
            }
            "function_definition" | "declaration" | "field_declaration" | "type_definition" => {
                let mut cursor = node.walk();
                let mut names = (node.children_by_field_name("declarator", &mut cursor))
                    .filter_map(declarator)
                    .map(|name| (name, path(src, name)));
                let first = names.next();
                let mut skip_first = false;
                if let Some(declared) = node.child_by_field_name("type")
                    && matches!(
                        declared.kind(),
                        "class_specifier"
                            | "struct_specifier"
                            | "union_specifier"
                            | "enum_specifier"
                    )
                {
                    // A typedef's name is the name of the anonymous type it gives one.
                    let typedef_name = first.as_ref().filter(|_| node.kind() == "type_definition");
                    skip_first = typedef_name.is_some()
                        && declared.child_by_field_name("name").is_none()
                        && declared.child_by_field_name("body").is_some();
                    specifier(src, declared, typedef_name, written, steps, out);
                }
                for (index, (at, name)) in first.into_iter().chain(names).enumerate() {
                    if !(skip_first && index == 0) {
                        out.push(under(steps, at, &name, written));
                    }
                }
            }
            "preproc_def" | "preproc_function_def" => {
                if let Some((name, at)) = field_name(src, node, "name") {
                    out.push(Declared::new(steps, name, at, node));
                }
            }
            "template_declaration" => items(src, node, Some(written), steps, out),
            "linkage_specification"
            | "declaration_list"
            | "preproc_if"
            | "preproc_ifdef"
            | "preproc_else"
            | "preproc_elif"
            | "preproc_elifdef"
            | "field_declaration_list"
            | "ERROR" => items(src, node, None, steps, out),
            _ => {}
        }
    }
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
    let Some(body) = node.child_by_field_name("body") else {
        return;
    };
    let name = (node
        .child_by_field_name("name")
        .map(|name| (name, path(src, name))))
    .or_else(|| typedef_name.cloned());
    let before = steps.len();
    if let Some((at, name)) = &name {
        out.push(under(steps, *at, name, written));
        steps.extend(name.iter().cloned());
    }
    if node.kind() == "enum_specifier" {
        for each in children(body) {
            if each.kind() == "enumerator"
                && let Some((name, at)) = field_name(src, each, "name")
            {
                out.push(Declared::new(steps, name, at, each));
            }
        }
    } else {
        items(src, body, None, steps, out);
    }
    steps.truncate(before);
}

/// The item whose steps are `name`, written at the node `at`, under `steps`.
fn under<'t>(steps: &[String], at: Node<'t>, name: &[String], node: Node<'t>) -> Declared<'t> {
    let mut all = steps.to_vec();
    all.extend(name.iter().cloned());
    Declared {
        steps: all,
        at,
        node,
    }
}

/// The node that names what the declarator `node` declares, under its
/// pointers, references, arrays, parentheses and initializer.
fn declarator(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "identifier"
        | "type_identifier"
        | "field_identifier"
        | "qualified_identifier"
        | "destructor_name"
        | "operator_name"
        | "template_function"
        | "template_method" => Some(node),
        "function_declarator"
        | "init_declarator"
        | "pointer_declarator"
        | "array_declarator"
        | "reference_declarator"
        | "parenthesized_declarator"
        | "attributed_declarator" => node
            .child_by_field_name("declarator")
            .or_else(|| children(node).into_iter().find(Node::is_named))
            .and_then(declarator),
        _ => None,
    }
}

/// The steps a name is written in, with no template arguments.
fn path(src: &str, node: Node<'_>) -> Vec<String> {
    match node.kind() {
        "qualified_identifier" => {
            let mut steps = node
                .child_by_field_name("scope")
                .map_or_else(Vec::new, |scope| path(src, scope));
            if let Some(name) = node.child_by_field_name("name") {
                steps.extend(path(src, name));
            }
            steps
        }
        "template_type" | "template_function" | "template_method" => node
            .child_by_field_name("name")
            .map_or_else(Vec::new, |name| path(src, name)),
        _ => vec![text(src, node).to_owned()],
    }
}
