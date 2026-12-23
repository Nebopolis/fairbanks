//! Orthogonal AST slicing of a Rust source file into `Production`, `Test`, and `Comments`.
//!
//! Built once during the file's single tree-sitter parse so callers can compare slices for
//! token invariance, digest slices for staleness, and extract or strip comments without
//! re-parsing.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::ops::Range;

use fair_base::Digest;
use tree_sitter::{Node, Tree};

use super::attrs::{Attrs, doc_attr_literal, inner_cfg_test};
use super::nodes::{ItemNode, is_comment, is_inner, is_literal};
use crate::reader::{
    CommentKind, CommentScope, SourceComment, SourceSlice, StrippedComments, children, line, text,
};

/// Compact fingerprint of one AST slice's normalized token stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SliceHash {
    digest: Digest,
    check: u64,
    count: u32,
    has_error: bool,
}

impl SliceHash {
    fn invalid() -> SliceHash {
        hash_tokens(&[], true)
    }
}

/// One comment or literal doc attribute recorded during the single parse.
#[derive(Clone, Debug)]
struct CommentEntry {
    span: Range<usize>,
    line: NonZeroU32,
    kind: CommentKind,
    in_test: bool,
    anchor: Box<str>,
    text: Box<str>,
}

impl CommentEntry {
    fn to_public(&self) -> SourceComment {
        SourceComment {
            line: self.line,
            kind: self.kind,
            in_test: self.in_test,
            anchor: (!self.anchor.is_empty()).then(|| self.anchor.clone()),
            text: self.text.clone(),
        }
    }

    fn match_key(&self) -> (&str, CommentKind, bool, String) {
        (
            &self.anchor,
            self.kind,
            self.in_test,
            normalize_comment_key(&self.text),
        )
    }
}

/// Precomputed `Production`, `Test`, and `Comments` slices of one parsed Rust file.
#[derive(Clone, Debug)]
pub(crate) struct FileSlices {
    production: SliceHash,
    test: SliceHash,
    comments_hash: SliceHash,
    prod_comments_hash: SliceHash,
    comments: Box<[CommentEntry]>,
}

impl FileSlices {
    /// Slices for an unparseable file: marks every slice as having a parse error.
    pub(crate) fn unparsed() -> FileSlices {
        let bad = SliceHash::invalid();
        FileSlices {
            production: bad,
            test: bad,
            comments_hash: bad,
            prod_comments_hash: bad,
            comments: Box::default(),
        }
    }

    /// Stable 64-bit digest of `slice`.
    #[must_use]
    pub(crate) fn digest(&self, slice: SourceSlice) -> Digest {
        self.hash_of(slice).digest
    }

    /// Whether `self` and `other` have identical normalized tokens in `slice`.
    #[must_use]
    pub(crate) fn same_slice(
        &self,
        self_text: &str,
        other: &FileSlices,
        other_text: &str,
        slice: SourceSlice,
    ) -> bool {
        let left = self.hash_of(slice);
        let right = other.hash_of(slice);
        if self_text == other_text && left == right {
            return true;
        }
        !left.has_error && !right.has_error && left == right
    }

    /// Whether `self` and `other` have identical normalized production comments and doc attributes.
    #[must_use]
    pub(crate) fn same_production_comments(
        &self,
        self_text: &str,
        other: &FileSlices,
        other_text: &str,
    ) -> bool {
        let left = self.prod_comments_hash;
        let right = other.prod_comments_hash;
        if self_text == other_text && left == right {
            return true;
        }
        !left.has_error && !right.has_error && left == right
    }

    /// Strips comments in `scope` from `src`: all of them when `since` is `None`, or only
    /// comments added or edited relative to `since`.
    #[must_use]
    pub(crate) fn strip_comments(
        &self,
        src: &str,
        scope: CommentScope,
        since: Option<&FileSlices>,
    ) -> StrippedComments {
        let mut baseline: BTreeMap<(&str, CommentKind, bool, String), usize> = BTreeMap::new();
        if let Some(base) = since {
            for entry in &base.comments {
                *baseline.entry(entry.match_key()).or_default() += 1;
            }
        }

        let mut removed = Vec::new();
        let mut spans = Vec::new();
        for entry in &self.comments {
            if scope == CommentScope::Production && entry.in_test {
                continue;
            }
            if let Some(remaining) = baseline.get_mut(&entry.match_key())
                && *remaining > 0
            {
                *remaining -= 1;
                continue;
            }
            removed.push(entry.to_public());
            spans.push(trim_trailing_newlines(src, entry.span.clone()));
        }

        let stripped = remove_comment_spans(src, &spans);
        StrippedComments {
            removed,
            text: stripped,
        }
    }

    fn hash_of(&self, slice: SourceSlice) -> SliceHash {
        match slice {
            SourceSlice::Production => self.production,
            SourceSlice::Test => self.test,
            SourceSlice::Comments => self.comments_hash,
        }
    }
}

/// Scans `tree` once into its `Production`, `Test`, and `Comments` slices.
pub(super) fn scan(src: &str, tree: &Tree, in_tests: bool) -> FileSlices {
    let root = tree.root_node();
    let file_in_test = in_tests || inner_cfg_test(src, root);
    let mut state = Collector {
        src,
        prod_tokens: Vec::new(),
        test_tokens: Vec::new(),
        prod_error: false,
        test_error: false,
        comments_error: false,
        comments: Vec::new(),
        scope: Vec::new(),
    };
    state.walk_children(root, file_in_test);

    let mut comment_tokens: Vec<&str> = Vec::with_capacity(state.comments.len() * 4);
    let mut prod_comment_tokens: Vec<&str> = Vec::with_capacity(state.comments.len() * 3);
    for entry in &state.comments {
        let kind = match entry.kind {
            CommentKind::Line => "L",
            CommentKind::Block => "B",
            CommentKind::OuterDoc => "OD",
            CommentKind::InnerDoc => "ID",
        };
        let test = if entry.in_test { "T" } else { "P" };
        comment_tokens.push(kind);
        comment_tokens.push(test);
        comment_tokens.push(&entry.anchor);
        comment_tokens.push(&entry.text);
        if !entry.in_test {
            prod_comment_tokens.push(kind);
            prod_comment_tokens.push(&entry.anchor);
            prod_comment_tokens.push(&entry.text);
        }
    }

    FileSlices {
        production: hash_tokens(&state.prod_tokens, state.prod_error),
        test: hash_tokens(&state.test_tokens, state.test_error),
        comments_hash: hash_tokens(&comment_tokens, state.comments_error),
        prod_comments_hash: hash_tokens(&prod_comment_tokens, state.comments_error),
        comments: state.comments.into_boxed_slice(),
    }
}

struct Collector<'s> {
    src: &'s str,
    prod_tokens: Vec<&'s str>,
    test_tokens: Vec<&'s str>,
    prod_error: bool,
    test_error: bool,
    comments_error: bool,
    comments: Vec<CommentEntry>,
    scope: Vec<String>,
}

enum Pending<'t> {
    Comment(Node<'t>),
    DocAttr(Node<'t>, String),
    Attr(Node<'t>),
}

impl<'s> Collector<'s> {
    fn tokens_mut(&mut self, in_test: bool) -> &mut Vec<&'s str> {
        if in_test {
            &mut self.test_tokens
        } else {
            &mut self.prod_tokens
        }
    }

    fn mark_error(&mut self, in_test: bool) {
        if in_test {
            self.test_error = true;
        } else {
            self.prod_error = true;
        }
    }

    fn current_anchor(&self) -> Box<str> {
        self.scope.join("::").into_boxed_str()
    }

    fn child_anchor(&self, target: Node<'_>) -> Box<str> {
        let Some(name) = item_scope_name(self.src, target) else {
            return self.current_anchor();
        };
        if self.scope.is_empty() {
            name.into_boxed_str()
        } else {
            format!("{}::{name}", self.scope.join("::")).into_boxed_str()
        }
    }

    fn walk_children(&mut self, parent: Node<'_>, in_test: bool) {
        let can_partition_tests = matches!(parent.kind(), "source_file" | "declaration_list");
        let kids = children(parent);
        let mut pending: Vec<Pending<'_>> = Vec::new();
        let mut prod_uses: Vec<Vec<&'s str>> = Vec::new();
        let mut test_uses: Vec<Vec<&'s str>> = Vec::new();
        let mut prev_end_row: Option<usize> = None;
        let mut prev_in_test = in_test;
        let mut prev_anchor = self.current_anchor();

        for kid in kids {
            let kind = kid.kind();
            if is_comment(kind) {
                if is_inner(kid) {
                    let anchor = self.current_anchor();
                    self.flush_pending(&mut pending, in_test, &anchor);
                    self.record_comment(kid, in_test, &anchor);
                } else if pending.is_empty()
                    && prev_end_row == Some(kid.start_position().row)
                    && !is_outer_doc_comment(self.src, kid)
                {
                    self.record_comment(kid, prev_in_test, &prev_anchor);
                } else {
                    pending.push(Pending::Comment(kid));
                }
                continue;
            }
            if kind == "inner_attribute_item" {
                let anchor = self.current_anchor();
                self.flush_pending(&mut pending, in_test, &anchor);
                if let Some((_, value)) = doc_attr_literal(self.src, kid) {
                    self.record_doc_attr(kid, CommentKind::InnerDoc, in_test, &anchor, &value);
                } else {
                    self.flush_uses(&mut prod_uses, false);
                    self.flush_uses(&mut test_uses, true);
                    self.collect_node_tokens(kid, in_test);
                }
                prev_end_row = Some(kid.end_position().row);
                prev_in_test = in_test;
                prev_anchor = anchor;
                continue;
            }
            if kind == "attribute_item" {
                if let Some((_, value)) = doc_attr_literal(self.src, kid) {
                    pending.push(Pending::DocAttr(kid, value));
                } else {
                    pending.push(Pending::Attr(kid));
                }
                continue;
            }

            let target_in_test = in_test || (can_partition_tests && is_test_target(self.src, kid));
            let target_anchor = self.child_anchor(kid);

            if kind == "use_declaration" && !kid.has_error() {
                let mut use_tokens = Vec::new();
                for item in pending.drain(..) {
                    match item {
                        Pending::Comment(node) => {
                            self.record_comment(node, target_in_test, &target_anchor);
                        }
                        Pending::DocAttr(node, value) => {
                            self.record_doc_attr(
                                node,
                                CommentKind::OuterDoc,
                                target_in_test,
                                &target_anchor,
                                &value,
                            );
                        }
                        Pending::Attr(node) => {
                            self.collect_tokens_into(node, target_in_test, &mut use_tokens);
                        }
                    }
                }
                self.collect_use_tokens(kid, target_in_test, &target_anchor, &mut use_tokens);
                if target_in_test {
                    test_uses.push(use_tokens);
                } else {
                    prod_uses.push(use_tokens);
                }
            } else {
                if target_in_test {
                    self.flush_uses(&mut test_uses, true);
                } else {
                    self.flush_uses(&mut prod_uses, false);
                }
                if pending.iter().any(|item| self.is_outer_doc(item)) && prints_docs(self.src, kid)
                {
                    self.take_docs_as_code(&mut pending, target_in_test);
                }
                self.flush_pending(&mut pending, target_in_test, &target_anchor);
                self.visit_target(kid, target_in_test);
            }

            // Punctuation separators (such as `,` after a field or variant) keep the preceding
            // item's anchor so trailing end-of-line comments stay attached to that item.
            if kind != "," {
                prev_end_row = Some(kid.end_position().row);
                prev_in_test = target_in_test;
                prev_anchor = target_anchor;
            }
        }

        self.flush_uses(&mut prod_uses, false);
        self.flush_uses(&mut test_uses, true);
        let tail_anchor = self.current_anchor();
        self.flush_pending(&mut pending, in_test, &tail_anchor);
    }

    fn flush_uses(&mut self, uses: &mut Vec<Vec<&'s str>>, in_test: bool) {
        if uses.is_empty() {
            return;
        }
        uses.sort();
        let target = self.tokens_mut(in_test);
        for item in uses.drain(..) {
            target.extend(item);
        }
    }

    fn flush_pending(&mut self, pending: &mut Vec<Pending<'_>>, in_test: bool, anchor: &str) {
        for item in pending.drain(..) {
            match item {
                Pending::Comment(node) => self.record_comment(node, in_test, anchor),
                Pending::DocAttr(node, value) => {
                    self.record_doc_attr(node, CommentKind::OuterDoc, in_test, anchor, &value);
                }
                Pending::Attr(node) => self.collect_node_tokens(node, in_test),
            }
        }
    }

    fn is_outer_doc(&self, item: &Pending<'_>) -> bool {
        match item {
            Pending::Comment(node) => is_outer_doc_comment(self.src, *node),
            Pending::DocAttr(..) => true,
            Pending::Attr(_) => false,
        }
    }

    /// Moves the outer docs of `pending` into the code tokens, for an item whose derive prints them.
    fn take_docs_as_code(&mut self, pending: &mut Vec<Pending<'_>>, in_test: bool) {
        let (docs, rest) = std::mem::take(pending)
            .into_iter()
            .partition(|item| self.is_outer_doc(item));
        *pending = rest;
        for doc in docs {
            let (Pending::Comment(node) | Pending::DocAttr(node, _) | Pending::Attr(node)) = doc;
            if is_comment(node.kind()) {
                let doc = text(self.src, node).trim_end();
                self.tokens_mut(in_test).push(doc);
            } else {
                self.collect_node_tokens(node, in_test);
            }
        }
    }

    fn visit_target(&mut self, node: Node<'_>, in_test: bool) {
        if node.is_error() || node.is_missing() {
            self.mark_error(in_test);
        }
        let kind = node.kind();
        if is_comment(kind) {
            let anchor = self.current_anchor();
            self.record_comment(node, in_test, &anchor);
            return;
        }
        if is_literal(kind) {
            if node.has_error() {
                self.mark_error(in_test);
            }
            let tok = text(self.src, node);
            self.tokens_mut(in_test).push(tok);
            return;
        }
        if node.child_count() == 0 {
            if !node.is_missing() && !is_removable_trailing_comma(node) {
                let tok = text(self.src, node);
                self.tokens_mut(in_test).push(tok);
            }
            return;
        }

        let pushed = item_scope_name(self.src, node);
        if let Some(name) = pushed {
            self.scope.push(name);
            self.walk_children(node, in_test);
            self.scope.pop();
        } else {
            self.walk_children(node, in_test);
        }
    }

    fn collect_node_tokens(&mut self, node: Node<'_>, in_test: bool) {
        let mut buf = Vec::new();
        self.collect_tokens_into(node, in_test, &mut buf);
        self.tokens_mut(in_test).extend(buf);
    }

    fn collect_tokens_into(&mut self, node: Node<'_>, in_test: bool, out: &mut Vec<&'s str>) {
        if node.is_error() || node.is_missing() {
            self.mark_error(in_test);
        }
        let kind = node.kind();
        if is_comment(kind) {
            let anchor = self.current_anchor();
            self.record_comment(node, in_test, &anchor);
            return;
        }
        if is_literal(kind) {
            if node.has_error() {
                self.mark_error(in_test);
            }
            out.push(text(self.src, node));
            return;
        }
        if node.child_count() == 0 {
            if !node.is_missing() && !is_removable_trailing_comma(node) {
                out.push(text(self.src, node));
            }
            return;
        }
        for child in children(node) {
            self.collect_tokens_into(child, in_test, out);
        }
    }

    fn collect_use_tokens(
        &mut self,
        node: Node<'_>,
        in_test: bool,
        anchor: &str,
        out: &mut Vec<&'s str>,
    ) {
        let kind = node.kind();
        if is_comment(kind) {
            self.record_comment(node, in_test, anchor);
            return;
        }
        if kind == "use_list" {
            self.collect_use_list_tokens(node, in_test, anchor, out);
            return;
        }
        if node.child_count() == 0 {
            if !node.is_missing() {
                out.push(text(self.src, node));
            }
            return;
        }
        for child in children(node) {
            self.collect_use_tokens(child, in_test, anchor, out);
        }
    }

    fn collect_use_list_tokens(
        &mut self,
        list: Node<'_>,
        in_test: bool,
        anchor: &str,
        out: &mut Vec<&'s str>,
    ) {
        let mut arms: Vec<Vec<&'s str>> = Vec::new();
        for child in children(list) {
            let kind = child.kind();
            if is_comment(kind) {
                self.record_comment(child, in_test, anchor);
                continue;
            }
            if matches!(kind, "{" | "}" | ",") {
                continue;
            }
            let mut arm = Vec::new();
            self.collect_use_tokens(child, in_test, anchor, &mut arm);
            if !arm.is_empty() {
                arms.push(arm);
            }
        }
        arms.sort();
        if arms.len() == 1 && arms[0].as_slice() != ["self"] {
            out.extend(arms.into_iter().next().unwrap_or_default());
            return;
        }
        out.push("{");
        for (idx, arm) in arms.into_iter().enumerate() {
            if idx > 0 {
                out.push(",");
            }
            out.extend(arm);
        }
        out.push("}");
    }

    fn record_comment(&mut self, node: Node<'_>, in_test: bool, anchor: &str) {
        if node.has_error() {
            self.mark_error(in_test);
            self.comments_error = true;
        }
        let raw = text(self.src, node);
        let (kind, body) = classify_comment(node.kind(), raw);
        self.comments.push(CommentEntry {
            span: node.byte_range(),
            line: line(node.start_position().row),
            kind,
            in_test,
            anchor: anchor.into(),
            text: body.into_boxed_str(),
        });
    }

    fn record_doc_attr(
        &mut self,
        node: Node<'_>,
        kind: CommentKind,
        in_test: bool,
        anchor: &str,
        value: &str,
    ) {
        let cleaned = value.trim_end().to_owned();
        self.comments.push(CommentEntry {
            span: node.byte_range(),
            line: line(node.start_position().row),
            kind,
            in_test,
            anchor: anchor.into(),
            text: cleaned.into_boxed_str(),
        });
    }
}

/// Whether a derive of clap's prints the outer docs of `node`, an item or a field or variant of
/// one, as the command line's help.
fn prints_docs(src: &str, node: Node<'_>) -> bool {
    let mut at = Some(node);
    while let Some(node) = at {
        match node.kind() {
            "struct_item" | "enum_item" => {
                return Attrs::before(src, node).prints_docs();
            }
            "field_declaration"
            | "enum_variant"
            | "field_declaration_list"
            | "enum_variant_list" => at = node.parent(),
            _ => return false,
        }
    }
    false
}

fn is_test_target(src: &str, node: Node<'_>) -> bool {
    let attrs = Attrs::before(src, node);
    attrs.cfg_test()
        || (node.kind() == "function_item" && attrs.runs_as_test())
        || inner_cfg_test(src, node)
        || node
            .child_by_field_name("body")
            .is_some_and(|body| inner_cfg_test(src, body))
}

fn is_outer_doc_comment(src: &str, node: Node<'_>) -> bool {
    classify_comment(node.kind(), text(src, node)).0 == CommentKind::OuterDoc
}

fn item_scope_name(src: &str, node: Node<'_>) -> Option<String> {
    if node.kind() == "field_declaration" {
        return node
            .child_by_field_name("name")
            .map(|name| text(src, name).to_owned());
    }
    ItemNode::of(node)?.name(src, node)
}

fn next_non_comment_sibling(node: Node<'_>) -> Option<Node<'_>> {
    let mut next = node.next_sibling();
    while let Some(sib) = next {
        if !is_comment(sib.kind()) {
            return Some(sib);
        }
        next = sib.next_sibling();
    }
    None
}

/// Strips trailing commas only in non-macro Rust grammar lists where `rustfmt` freely adds or
/// removes them, keeping 1-element tuple commas and macro token trees intact.
fn is_removable_trailing_comma(node: Node<'_>) -> bool {
    if node.kind() != "," {
        return false;
    }
    let Some(parent) = node.parent() else {
        return false;
    };
    let next = next_non_comment_sibling(node);
    match parent.kind() {
        "enum_variant_list"
        | "field_declaration_list"
        | "ordered_field_declaration_list"
        | "parameters"
        | "arguments"
        | "array_expression"
        | "field_initializer_list"
        | "slice_pattern"
        | "tuple_struct_pattern"
        | "struct_pattern"
        | "match_block" => next.is_some_and(|s| matches!(s.kind(), ")" | "]" | "}")),
        "token_tree" => {
            parent
                .parent()
                .is_some_and(|grand| grand.kind() == "attribute")
                && next.is_some_and(|s| matches!(s.kind(), ")" | "]" | "}"))
        }
        "tuple_expression" | "tuple_type" | "tuple_pattern" => {
            let commas = children(parent)
                .into_iter()
                .filter(|child| child.kind() == ",")
                .count();
            commas >= 2 && next.is_some_and(|s| s.kind() == ")")
        }
        "type_parameters" | "type_arguments" | "for_lifetimes" => {
            next.is_some_and(|s| s.kind() == ">")
        }
        "where_clause" => next.is_none(),
        "match_arm" | "last_match_arm" => {
            next.is_none() && next_non_comment_sibling(parent).is_some_and(|s| s.kind() == "}")
        }
        _ => false,
    }
}

pub(super) fn classify_comment(node_kind: &str, raw: &str) -> (CommentKind, String) {
    if node_kind == "line_comment" {
        let trimmed = raw.trim_end_matches(['\r', '\n']);
        if let Some(body) = trimmed.strip_prefix("//!") {
            return (CommentKind::InnerDoc, strip_leading_space(body));
        }
        if let Some(body) = trimmed.strip_prefix("///")
            && !body.starts_with('/')
        {
            return (CommentKind::OuterDoc, strip_leading_space(body));
        }
        let body = trimmed.strip_prefix("//").unwrap_or(trimmed);
        return (CommentKind::Line, strip_leading_space(body));
    }

    let (kind, body) = if raw.starts_with("/*!") && raw.len() >= 5 {
        let inner = raw.strip_prefix("/*!").unwrap_or(raw);
        (
            CommentKind::InnerDoc,
            inner.strip_suffix("*/").unwrap_or(inner),
        )
    } else if raw.starts_with("/**") && !raw.starts_with("/***") && raw.len() >= 5 {
        let inner = raw.strip_prefix("/**").unwrap_or(raw);
        (
            CommentKind::OuterDoc,
            inner.strip_suffix("*/").unwrap_or(inner),
        )
    } else {
        let inner = raw.strip_prefix("/*").unwrap_or(raw);
        (
            CommentKind::Block,
            inner.strip_suffix("*/").unwrap_or(inner),
        )
    };

    let cleaned = body
        .lines()
        .map(|ln| {
            let trimmed = ln.trim_start();
            let without_star = trimmed.strip_prefix('*').unwrap_or(trimmed);
            strip_leading_space(without_star)
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned();
    (kind, cleaned)
}

fn strip_leading_space(s: &str) -> String {
    s.strip_prefix(' ').unwrap_or(s).trim_end().to_owned()
}

fn normalize_comment_key(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hash_tokens(tokens: &[&str], has_error: bool) -> SliceHash {
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    secondary.push(0xfe);
    for tok in tokens {
        primary.extend_from_slice(tok.as_bytes());
        primary.push(0xff);
        secondary.extend_from_slice(tok.as_bytes());
        secondary.push(0xfd);
    }
    if has_error {
        primary.push(0xfc);
        secondary.push(0xfb);
    }
    SliceHash {
        digest: Digest::of(&primary),
        check: Digest::of(&secondary).bits(),
        count: u32::try_from(tokens.len()).unwrap_or(u32::MAX),
        has_error,
    }
}

fn trim_trailing_newlines(src: &str, range: Range<usize>) -> Range<usize> {
    let bytes = src.as_bytes();
    let mut end = range.end.min(bytes.len());
    while end > range.start && matches!(bytes[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    range.start.min(end)..end
}

/// Removes comment byte ranges from `src`, dropping full comment-only lines and inserting
/// a space whenever an inline block comment separated two adjacent non-whitespace tokens.
fn remove_comment_spans(src: &str, spans: &[Range<usize>]) -> String {
    if spans.is_empty() {
        return src.to_owned();
    }
    let bytes = src.as_bytes();
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        if span.is_empty() {
            continue;
        }
        if let Some(last) = merged.last_mut()
            && last.end <= span.start
            && bytes[last.end..span.start]
                .iter()
                .all(|b| *b == b' ' || *b == b'\t')
        {
            last.end = span.end;
            continue;
        }
        merged.push(span.clone());
    }

    let mut edits: Vec<(Range<usize>, &'static str)> = Vec::with_capacity(merged.len());
    for range in merged {
        let line_start = bytes[..range.start]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |pos| pos + 1);
        let line_end = bytes[range.end..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |off| range.end + off);
        let after_nl = if line_end < bytes.len() && bytes[line_end] == b'\n' {
            line_end + 1
        } else {
            line_end
        };

        let only_ws_before = bytes[line_start..range.start]
            .iter()
            .all(|b| *b == b' ' || *b == b'\t');
        let only_ws_after = bytes[range.end..line_end]
            .iter()
            .all(|b| matches!(*b, b' ' | b'\t' | b'\r'));

        let edit = if only_ws_before && only_ws_after {
            (line_start..after_nl, "")
        } else if !only_ws_before && only_ws_after {
            let mut trim_start = range.start;
            while trim_start > line_start && matches!(bytes[trim_start - 1], b' ' | b'\t') {
                trim_start -= 1;
            }
            (trim_start..range.end, "")
        } else if only_ws_before {
            let mut trim_end = range.end;
            while trim_end < line_end && matches!(bytes[trim_end], b' ' | b'\t') {
                trim_end += 1;
            }
            (range.start..trim_end, "")
        } else {
            let before_ws = range.start == 0 || bytes[range.start - 1].is_ascii_whitespace();
            let after_ws = range.end >= bytes.len() || bytes[range.end].is_ascii_whitespace();
            let sep = if before_ws || after_ws { "" } else { " " };
            (range, sep)
        };
        edits.push(edit);
    }

    let mut out = String::with_capacity(src.len());
    let mut cursor = 0;
    for (range, replacement) in edits {
        let start = range.start.max(cursor);
        let end = range.end.max(start);
        out.push_str(&src[cursor..start]);
        out.push_str(replacement);
        cursor = end;
    }
    out.push_str(&src[cursor..]);
    out
}
