//! Production-code hygiene scan over a parsed Rust tree: records `unsafe`,
//! `#[allow(...)]` suppressions, and unguarded panic calls outside test code.

use tree_sitter::{Node, Tree};

use super::attrs::{Attrs, MetaAttr, inner_cfg_test, is_test_predicate};
use super::nodes::visibility_of;
use crate::reader::{HygieneKind, HygieneSite, Visibility, children, line, text};

const PANIC_METHODS: &[&str] = &["unwrap", "expect"];
const PANIC_MACROS: &[&str] = &["panic", "todo", "unimplemented"];

/// Scans `tree` for production-code hygiene sites when `!in_tests`.
pub(super) fn scan(src: &str, tree: &Tree, in_tests: bool) -> Vec<HygieneSite> {
    let root = tree.root_node();
    if in_tests || inner_cfg_test(src, root) {
        return Vec::new();
    }
    let mut out = Vec::new();
    visit(src, root, false, &mut out);
    out
}

/// Whether `attrs` contains an `#[expect(..., reason = "...")]` with a non-blank reason covering
/// panics/lints.
fn has_reasoned_expect(attrs: &Attrs) -> bool {
    attrs.has_non_empty_value("expect", "reason")
}

/// Checks whether a node's immediate sibling attributes include `#[cfg(test)]` or `#[test]`.
fn is_test_subtree(src: &str, node: Node<'_>) -> bool {
    let attrs = Attrs::before(src, node);
    attrs.cfg_test() || attrs.runs_as_test() || inner_cfg_test(src, node)
}

/// Whether a node kind can carry outer attributes that may guard panics or tests.
fn carries_outer_attrs(kind: &str) -> bool {
    matches!(
        kind,
        "function_item"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "impl_item"
            | "mod_item"
            | "const_item"
            | "static_item"
            | "type_item"
            | "use_declaration"
            | "let_declaration"
            | "expression_statement"
            | "call_expression"
            | "macro_invocation"
            | "match_arm"
            | "block"
    )
}

fn visit(src: &str, node: Node<'_>, expect_guarded: bool, out: &mut Vec<HygieneSite>) {
    let kind = node.kind();
    if carries_outer_attrs(kind) && is_test_subtree(src, node) {
        return;
    }

    let guarded = expect_guarded
        || (carries_outer_attrs(kind) && has_reasoned_expect(&Attrs::before(src, node)));

    match kind {
        "use_declaration" => {
            if is_pub_glob_reexport(node) {
                out.push(HygieneSite {
                    kind: HygieneKind::GlobExport,
                    line: line(node.start_position().row),
                    detail: text(src, node).trim().into(),
                });
            }
            return;
        }
        "attribute_item" | "inner_attribute_item" => {
            if is_disallowed_suppression(src, node) && !attached_to_test(src, node) {
                out.push(HygieneSite {
                    kind: HygieneKind::Suppression,
                    line: line(node.start_position().row),
                    detail: text(src, node).trim().into(),
                });
            }
            return;
        }
        "unsafe_block" => {
            out.push(HygieneSite {
                kind: HygieneKind::Unsafe,
                line: line(node.start_position().row),
                detail: "unsafe block".into(),
            });
        }
        "function_modifiers" | "trait_item" | "impl_item" | "foreign_mod_item" => {
            if children(node).into_iter().any(|c| c.kind() == "unsafe") {
                out.push(HygieneSite {
                    kind: HygieneKind::Unsafe,
                    line: line(node.start_position().row),
                    detail: format!("unsafe {kind}").into(),
                });
            }
        }
        "call_expression" if !guarded => {
            if let Some(func) = node.child_by_field_name("function")
                && func.kind() == "field_expression"
                && let Some(field) = func.child_by_field_name("field")
            {
                let name = text(src, field);
                if PANIC_METHODS.contains(&name) {
                    out.push(HygieneSite {
                        kind: HygieneKind::Panic,
                        line: line(node.start_position().row),
                        detail: format!(".{name}()").into(),
                    });
                }
            }
        }
        "macro_invocation" if !guarded => {
            if let Some(mac) = node.child_by_field_name("macro") {
                let raw = text(src, mac);
                let leaf = raw.rsplit("::").next().unwrap_or(raw);
                if PANIC_MACROS.contains(&leaf) {
                    out.push(HygieneSite {
                        kind: HygieneKind::Panic,
                        line: line(node.start_position().row),
                        detail: format!("{leaf}!()").into(),
                    });
                }
            }
        }
        "match_arm" if !guarded && is_silent_err_drop(src, node) => {
            out.push(HygieneSite {
                kind: HygieneKind::SilentDrop,
                line: line(node.start_position().row),
                detail: text(src, node).trim().into(),
            });
        }
        "let_declaration" if !guarded && is_silent_call_drop(src, node) => {
            out.push(HygieneSite {
                kind: HygieneKind::SilentDrop,
                line: line(node.start_position().row),
                detail: text(src, node).trim().into(),
            });
        }
        _ => {}
    }

    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            visit(src, cursor.node(), guarded, out);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Whether an outer `attribute_item` is immediately followed by a test item.
fn attached_to_test(src: &str, attr_node: Node<'_>) -> bool {
    attached_item(attr_node).is_some_and(|item| is_test_subtree(src, item))
}

/// The item an outer `attribute_item` attaches to, skipping sibling attributes and comments.
fn attached_item(attr_node: Node<'_>) -> Option<Node<'_>> {
    if attr_node.kind() != "attribute_item" {
        return None;
    }
    let mut next = attr_node.next_sibling();
    while let Some(sib) = next {
        let kind = sib.kind();
        if kind == "attribute_item" || kind == "line_comment" || kind == "block_comment" {
            next = sib.next_sibling();
            continue;
        }
        return carries_outer_attrs(kind).then_some(sib);
    }
    None
}

/// Whether `use_decl` is an unconditional public glob re-export (`pub use ...::*;`).
fn is_pub_glob_reexport(use_decl: Node<'_>) -> bool {
    visibility_of(use_decl) == Some(Visibility::PUBLIC) && contains_kind(use_decl, "use_wildcard")
}

/// Whether `node` or any descendant has tree-sitter kind `target`.
fn contains_kind(node: Node<'_>, target: &str) -> bool {
    if node.kind() == target {
        return true;
    }
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            if contains_kind(cursor.node(), target) {
                return true;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    false
}

/// Whether `attr_node` is a disallowed production suppression: any `#[allow]` / `#![allow]`,
/// any crate- or module-wide `#![expect]`, any `#[expect(...)]` missing a non-empty `reason = "..."`,
/// `#[expect(...dead_code...)]` silencing any production item other than a serde-deserialized `enum`,
/// or a non-`test` `cfg_attr(...)` wrapping any such suppression (recursively).
fn is_disallowed_suppression(src: &str, attr_node: Node<'_>) -> bool {
    let Some(meta) = MetaAttr::from_item(src, attr_node) else {
        return false;
    };
    let is_inner = attr_node.kind() == "inner_attribute_item";
    is_disallowed_meta_attr(src, &meta, is_inner, attr_node)
}

fn is_disallowed_meta_attr(
    src: &str,
    meta: &MetaAttr<'_>,
    is_inner: bool,
    attr_node: Node<'_>,
) -> bool {
    match meta.leaf_name() {
        Some("allow") => true,
        Some("expect") => {
            if is_inner || !meta.has_non_empty_reason() {
                return true;
            }
            if !meta.has_lint("dead_code") {
                return false;
            }
            attached_item(attr_node).is_some_and(|item| match item.kind() {
                "enum_item" => {
                    let attrs = Attrs::before(src, item);
                    !(attrs.has("serde") || attrs.derives(&["Deserialize"]))
                }
                "mod_item" | "function_item" | "struct_item" | "const_item" | "static_item"
                | "type_item" | "trait_item" | "impl_item" => true,
                _ => false,
            })
        }
        Some("cfg_attr") => {
            let Some((predicate, nested)) = meta.cfg_attr_parts() else {
                return false;
            };
            if is_test_predicate(src, &predicate) {
                return false;
            }
            nested.iter().any(|tokens| {
                MetaAttr::from_tokens(src, tokens)
                    .is_some_and(|inner| is_disallowed_meta_attr(src, &inner, is_inner, attr_node))
            })
        }
        _ => false,
    }
}

/// Whether `match_arm` matches `Err(...)` (without guard) and drops it in an empty body (`{}` or `()`).
fn is_silent_err_drop(src: &str, arm: Node<'_>) -> bool {
    let Some(pat) = arm.child_by_field_name("pattern") else {
        return false;
    };
    let Some(val) = arm.child_by_field_name("value") else {
        return false;
    };
    let pat_text = text(src, pat).trim();
    let is_err_pat = pat_text.starts_with("Err(") || pat_text.starts_with("Result::Err(");
    if !is_err_pat {
        return false;
    }
    let val_text = text(src, val).trim();
    val_text == "{}" || val_text == "()"
}

/// Methods whose return value is commonly discarded intentionally with `let _ =`.
const ALLOWED_DROP_METHODS: &[&str] = &["join", "write_str", "write_char", "write_fmt"];
/// Result/Option-discarding methods often used to evade `let _ =` checks via `let _ok = call().is_ok()`.
const DISCARD_RESULT_METHODS: &[&str] = &["is_ok", "is_err", "ok", "err"];

/// Whether `let_declaration` silently discards a call result (`let _ = <call>` or
/// `let _name = <expr>.is_ok()/.is_err()/.ok()/.err()`) without `?` or `#[expect]`.
fn is_silent_call_drop(src: &str, decl: Node<'_>) -> bool {
    let Some(pat) = decl.child_by_field_name("pattern") else {
        return false;
    };
    let pat_text = text(src, pat).trim();
    if !pat_text.starts_with('_') {
        return false;
    }
    let Some(val) = decl.child_by_field_name("value") else {
        return false;
    };
    if val.kind() != "call_expression" {
        return false;
    }
    let method = val
        .child_by_field_name("function")
        .filter(|func| func.kind() == "field_expression")
        .and_then(|func| func.child_by_field_name("field"))
        .map(|field| text(src, field));
    if pat_text == "_" {
        return !method.is_some_and(|m| ALLOWED_DROP_METHODS.contains(&m));
    }
    // Named underscore bindings like `let _guard = lock()` are legitimate RAII guards,
    // whereas `let _ok = fallible().is_ok()` / `.ok()` silently discard errors.
    method.is_some_and(|m| DISCARD_RESULT_METHODS.contains(&m))
}
