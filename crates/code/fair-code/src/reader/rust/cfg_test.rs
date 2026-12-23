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
    let root = tree.root_node();
    if inner_cfg_test(src, root) {
        return std::iter::once(0..src.len()).collect();
    }
    let mut spans = Vec::new();
    collect(src, root, &mut spans);
    merge_spans(spans).into_boxed_slice()
}

/// Blanks `spans` in `src` while keeping one `\n` per newline so line numbers stay intact.
pub(super) fn blank(src: &str, spans: &[Range<usize>]) -> String {
    if spans.is_empty() {
        return src.to_owned();
    }
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    for span in spans {
        let start = span.start.max(cursor).min(bytes.len());
        let end = span.end.max(start).min(bytes.len());
        out.push_str(&src[cursor..start]);
        let mut saw_newline = false;
        for &b in &bytes[start..end] {
            if b == b'\n' {
                out.push('\n');
                saw_newline = true;
            }
        }
        if !saw_newline
            && start > 0
            && end < bytes.len()
            && is_word_byte(bytes[start - 1])
            && is_word_byte(bytes[end])
        {
            out.push(' ');
        }
        cursor = end;
    }
    out.push_str(&src[cursor..]);
    out
}

fn collect(src: &str, parent: Node<'_>, out: &mut Vec<Range<usize>>) {
    let kids = children(parent);
    let mut pending_start: Option<usize> = None;
    let mut pending_last_attr: Option<usize> = None;
    let mut pending_cfg_test = false;
    let mut idx = 0usize;

    while idx < kids.len() {
        let child = kids[idx];
        let kind = child.kind();

        if kind == "attribute_item" {
            pending_start.get_or_insert(idx);
            pending_last_attr = Some(idx);
            if is_cfg_test_attr_node(src, child) {
                pending_cfg_test = true;
            }
            idx += 1;
            continue;
        }

        if is_comment(kind) {
            match classify_comment(kind, text(src, child)).0 {
                CommentKind::OuterDoc => {
                    pending_start.get_or_insert(idx);
                }
                CommentKind::InnerDoc => {
                    pending_start = None;
                    pending_last_attr = None;
                    pending_cfg_test = false;
                }
                CommentKind::Line | CommentKind::Block => {}
            }
            idx += 1;
            continue;
        }

        if kind == "inner_attribute_item" || is_delimiter_or_sep(kind) {
            if pending_cfg_test
                && let (Some(start_i), Some(end_i)) = (pending_start, pending_last_attr)
            {
                out.push(kids[start_i].start_byte()..kids[end_i].end_byte());
            }
            pending_start = None;
            pending_last_attr = None;
            pending_cfg_test = false;
            idx += 1;
            continue;
        }

        let mut end_idx = idx;
        if parent.kind() == "ordered_field_declaration_list" && kind == "visibility_modifier" {
            let mut next = idx + 1;
            while next < kids.len() && is_comment(kids[next].kind()) {
                next += 1;
            }
            if next < kids.len() && !is_delimiter_or_sep(kids[next].kind()) {
                end_idx = next;
            }
        }

        let test_gated = pending_cfg_test
            || has_direct_cfg_test_attr(src, child)
            || has_inner_cfg_test_body(src, child);

        if test_gated {
            let start_byte = kids[pending_start.unwrap_or(idx)].start_byte();
            if is_comma_list(parent.kind()) {
                let mut next = end_idx + 1;
                while next < kids.len() && is_comment(kids[next].kind()) {
                    next += 1;
                }
                if next < kids.len() && kids[next].kind() == "," {
                    end_idx = next;
                }
            }
            let end_byte = kids[end_idx].end_byte();
            out.push(start_byte..end_byte);
            pending_start = None;
            pending_last_attr = None;
            pending_cfg_test = false;
            idx = end_idx + 1;
            continue;
        }

        pending_start = None;
        pending_last_attr = None;
        pending_cfg_test = false;
        for &child in &kids[idx..=end_idx] {
            collect(src, child, out);
        }
        idx = end_idx + 1;
    }

    if pending_cfg_test && let (Some(start_i), Some(end_i)) = (pending_start, pending_last_attr) {
        out.push(kids[start_i].start_byte()..kids[end_i].end_byte());
    }
}

fn has_direct_cfg_test_attr(src: &str, node: Node<'_>) -> bool {
    if is_attr_container(node.kind()) {
        return false;
    }
    if children(node)
        .into_iter()
        .any(|c| c.kind() == "attribute_item" && is_cfg_test_attr_node(src, c))
    {
        return true;
    }
    if node.kind() == "expression_statement"
        && let Some(inner) = node.named_child(0)
    {
        return has_direct_cfg_test_attr(src, inner);
    }
    false
}

fn has_inner_cfg_test_body(src: &str, node: Node<'_>) -> bool {
    match node.kind() {
        "block" => inner_cfg_test(src, node),
        "expression_statement" => node
            .named_child(0)
            .is_some_and(|inner| inner.kind() == "block" && inner_cfg_test(src, inner)),
        _ => node
            .child_by_field_name("body")
            .is_some_and(|body| inner_cfg_test(src, body)),
    }
}

/// Container nodes whose direct `attribute_item` children attach to a following sibling element
/// rather than to the container as a whole.
fn is_attr_container(kind: &str) -> bool {
    matches!(
        kind,
        "source_file"
            | "declaration_list"
            | "block"
            | "field_declaration_list"
            | "ordered_field_declaration_list"
            | "enum_variant_list"
            | "field_initializer_list"
            | "match_block"
            | "parameters"
            | "closure_parameters"
            | "arguments"
            | "array_expression"
            | "tuple_expression"
            | "struct_pattern"
            | "tuple_struct_pattern"
            | "tuple_pattern"
            | "slice_pattern"
            | "use_list"
    )
}

/// Comma-separated list containers where blanking an element should also blank its trailing `,`.
fn is_comma_list(kind: &str) -> bool {
    matches!(
        kind,
        "field_declaration_list"
            | "ordered_field_declaration_list"
            | "enum_variant_list"
            | "field_initializer_list"
            | "match_block"
            | "parameters"
            | "closure_parameters"
            | "arguments"
            | "array_expression"
            | "tuple_expression"
            | "struct_pattern"
            | "tuple_struct_pattern"
            | "tuple_pattern"
            | "slice_pattern"
            | "use_list"
    )
}

fn is_delimiter_or_sep(kind: &str) -> bool {
    matches!(kind, "{" | "}" | "(" | ")" | "[" | "]" | "," | ";")
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn merge_spans(mut spans: Vec<Range<usize>>) -> Vec<Range<usize>> {
    if spans.is_empty() {
        return spans;
    }
    spans.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        if span.is_empty() {
            continue;
        }
        if let Some(last) = merged.last_mut()
            && span.start <= last.end
        {
            last.end = last.end.max(span.end);
            continue;
        }
        merged.push(span);
    }
    merged
}
