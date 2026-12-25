//! AST-based blanking of `#![cfg(test)]` files and `#[cfg(test)]` items, fields, variants,
//! initializers, statements, and expressions while preserving line numbers.

use std::ops::Range;

use tree_sitter::{Node, Tree};

use super::attrs::{inner_cfg_test, is_cfg_test_attr_node};
use super::nodes::is_comment;
use super::slices::classify_comment;
use crate::reader::{CommentKind, children, text};

/// Scans `tree` once for byte ranges guarded by `#![cfg(test)]` or `#[cfg(test)]` (including
/// compound test-only predicates such as `#[cfg(all(test, ...))]`).
pub(super) fn scan(src: &str, tree: &Tree) -> Box<[Range<usize>]> {
    todo!()
}

/// Blanks `spans` in `src` while keeping one `\n` per newline so line numbers stay intact.
pub(super) fn blank(src: &str, spans: &[Range<usize>]) -> String {
    todo!()
}

fn collect(src: &str, parent: Node<'_>, out: &mut Vec<Range<usize>>) {
    todo!()
}

fn has_direct_cfg_test_attr(src: &str, node: Node<'_>) -> bool {
    todo!()
}

fn has_inner_cfg_test_body(src: &str, node: Node<'_>) -> bool {
    todo!()
}

/// Container nodes whose direct `attribute_item` children attach to a following sibling element
/// rather than to the container as a whole.
fn is_attr_container(kind: &str) -> bool {
    todo!()
}

/// Comma-separated list containers where blanking an element should also blank its trailing `,`.
fn is_comma_list(kind: &str) -> bool {
    todo!()
}

fn is_delimiter_or_sep(kind: &str) -> bool {
    todo!()
}

fn is_word_byte(b: u8) -> bool {
    todo!()
}

fn merge_spans(mut spans: Vec<Range<usize>>) -> Vec<Range<usize>> {
    todo!()
}
