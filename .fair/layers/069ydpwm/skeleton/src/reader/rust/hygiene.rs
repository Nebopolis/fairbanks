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
    todo!()
}

/// Whether `attrs` contains an `#[expect(..., reason = "...")]` with a non-blank reason covering
/// panics/lints.
fn has_reasoned_expect(attrs: &Attrs) -> bool {
    todo!()
}

/// Checks whether a node's immediate sibling attributes include `#[cfg(test)]` or `#[test]`.
fn is_test_subtree(src: &str, node: Node<'_>) -> bool {
    todo!()
}

/// Whether a node kind can carry outer attributes that may guard panics or tests.
fn carries_outer_attrs(kind: &str) -> bool {
    todo!()
}

fn visit(src: &str, node: Node<'_>, expect_guarded: bool, out: &mut Vec<HygieneSite>) {
    todo!()
}

/// Whether an outer `attribute_item` is immediately followed by a test item.
fn attached_to_test(src: &str, attr_node: Node<'_>) -> bool {
    todo!()
}

/// The item an outer `attribute_item` attaches to, skipping sibling attributes and comments.
fn attached_item(attr_node: Node<'_>) -> Option<Node<'_>> {
    todo!()
}

/// Whether `use_decl` is an unconditional public glob re-export (`pub use ...::*;`).
fn is_pub_glob_reexport(use_decl: Node<'_>) -> bool {
    todo!()
}

/// Whether `node` or any descendant has tree-sitter kind `target`.
fn contains_kind(node: Node<'_>, target: &str) -> bool {
    todo!()
}

/// Whether `attr_node` is a disallowed production suppression: any `#[allow]` / `#![allow]`,
/// any crate- or module-wide `#![expect]`, any `#[expect(...)]` missing a non-empty `reason = "..."`,
/// `#[expect(...dead_code...)]` silencing any production item other than a serde-deserialized `enum`,
/// or a non-`test` `cfg_attr(...)` wrapping any such suppression (recursively).
fn is_disallowed_suppression(src: &str, attr_node: Node<'_>) -> bool {
    todo!()
}

fn is_disallowed_meta_attr(
    src: &str,
    meta: &MetaAttr<'_>,
    is_inner: bool,
    attr_node: Node<'_>,
) -> bool {
    todo!()
}

/// Whether `match_arm` matches `Err(...)` (without guard) and drops it in an empty body (`{}` or `()`).
fn is_silent_err_drop(src: &str, arm: Node<'_>) -> bool {
    todo!()
}

/// Methods whose return value is commonly discarded intentionally with `let _ =`.
const ALLOWED_DROP_METHODS: &[&str] = &["join", "write_str", "write_char", "write_fmt"];
/// Result/Option-discarding methods often used to evade `let _ =` checks via `let _ok = call().is_ok()`.
const DISCARD_RESULT_METHODS: &[&str] = &["is_ok", "is_err", "ok", "err"];

/// Whether `let_declaration` silently discards a call result (`let _ = <call>` or
/// `let _name = <expr>.is_ok()/.is_err()/.ok()/.err()`) without `?` or `#[expect]`.
fn is_silent_call_drop(src: &str, decl: Node<'_>) -> bool {
    todo!()
}
