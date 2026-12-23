//! Scans a parsed Rust tree for comments (and `#[doc = "..."]` attributes) holding path tokens,
//! and resolves them against the repository tree to find citations of files or folders that exist
//! inside a folder [`fair_base::KeptFolder`] names.

use std::num::NonZeroU32;

use fair_base::{Files, KeptFolder, RepoDir, Unreadable};
use tree_sitter::{Node, Tree};

use super::attrs::doc_attr_literal;
use crate::reader::{KeptCitation, line, text};

/// One candidate path token found in a Rust comment while the parse tree lived.
pub(super) struct Candidate {
    line: NonZeroU32,
    cited: Box<str>,
    path: Box<str>,
}

/// Scans every comment (including doc comments, test modules, and doc attributes) in `tree`
/// for candidate path tokens.
pub(super) fn scan(src: &str, tree: &Tree) -> Box<[Candidate]> {
    let mut out = Vec::new();
    visit(src, tree.root_node(), &mut out);
    out.into_boxed_slice()
}

/// Resolves `candidates` from the repository top or from `from`, keeping each token that names
/// a file or folder existing in `files` inside a folder [`KeptFolder`] names.
pub(super) fn resolve(
    candidates: &[Candidate],
    from: &RepoDir,
    files: &dyn Files,
) -> Result<Vec<KeptCitation>, Unreadable> {
    let mut out = Vec::new();
    for candidate in candidates {
        if exists_in_kept(&candidate.path, from, files)? {
            out.push(KeptCitation {
                line: candidate.line,
                cited: candidate.cited.clone(),
            });
        }
    }
    Ok(out)
}

fn exists_in_kept(path: &str, from: &RepoDir, files: &dyn Files) -> Result<bool, Unreadable> {
    if resolves_to_kept(path, &RepoDir::TOP, files)? {
        return Ok(true);
    }
    if !from.is_top() && resolves_to_kept(path, from, files)? {
        return Ok(true);
    }
    Ok(false)
}

fn resolves_to_kept(path: &str, base: &RepoDir, files: &dyn Files) -> Result<bool, Unreadable> {
    if !path.ends_with('/')
        && let Some(file) = base.resolve_file(path)
        && KeptFolder::of(&file).is_some()
        && files.is_file(&file)?
    {
        return Ok(true);
    }
    if let Ok(dir) = base.resolve(path)
        && KeptFolder::of_dir(&dir).is_some()
        && files.is_dir(&dir)?
    {
        return Ok(true);
    }
    Ok(false)
}

fn visit(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    match node.kind() {
        "line_comment" => {
            scan_line_comment(src, node, out);
            return;
        }
        "block_comment" => {
            scan_block_comment(src, node, out);
            return;
        }
        "attribute_item" | "inner_attribute_item" => {
            scan_doc_attr(src, node, out);
            return;
        }
        _ => {}
    }
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            visit(src, cursor.node(), out);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

fn strip_line_comment_prefix(raw: &str) -> &str {
    // Tree-sitter doc comment nodes (`///`, `//!`) include their trailing newline.
    let body = raw
        .strip_prefix("//!")
        .unwrap_or_else(|| raw.trim_start_matches('/'));
    body.trim_end_matches(['\r', '\n'])
}

fn scan_line_comment(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    let inner = strip_line_comment_prefix(text(src, node));
    collect_candidates(line(node.start_position().row), inner, out);
}

fn strip_block_comment_delimiters(raw: &str) -> &str {
    let body = raw
        .strip_prefix("/**")
        .or_else(|| raw.strip_prefix("/*!"))
        .or_else(|| raw.strip_prefix("/*"))
        .unwrap_or(raw);
    body.strip_suffix("*/").unwrap_or(body)
}

fn scan_block_comment(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    let inner = strip_block_comment_delimiters(text(src, node));
    let start_row = node.start_position().row;
    for (offset, raw_line) in inner.split('\n').enumerate() {
        let cleaned = raw_line.trim_start().trim_start_matches('*');
        collect_candidates(line(start_row + offset), cleaned, out);
    }
}

fn scan_doc_attr(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    let Some((value_node, value)) = doc_attr_literal(src, node) else {
        return;
    };
    let start_row = value_node.start_position().row;
    for (offset, doc_line) in value.split('\n').enumerate() {
        collect_candidates(line(start_row + offset), doc_line, out);
    }
}

fn collect_candidates(ln: NonZeroU32, comment: &str, out: &mut Vec<Candidate>) {
    for piece in comment
        .split(is_citation_delimiter)
        .filter(|s| !s.is_empty())
    {
        if let Some((cited, path)) = extract_candidate(piece) {
            out.push(Candidate {
                line: ln,
                cited: cited.into(),
                path: path.into(),
            });
        }
    }
}

fn is_citation_delimiter(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '`' | '\'' | '"' | ',' | ';' | '='
        )
}

fn trim_citation_tail(token: &str) -> &str {
    token.trim_end_matches(['.', ':', '!', '?', '-'])
}

fn path_of(token: &str) -> Option<&str> {
    if token.is_empty() || token.contains("://") {
        return None;
    }
    let without_anchor = token.split('#').next().unwrap_or(token);
    let without_line = without_anchor.split(':').next().unwrap_or(without_anchor);
    without_line.contains('/').then_some(without_line)
}

fn extract_candidate(raw: &str) -> Option<(&str, &str)> {
    let trimmed = trim_citation_tail(raw);
    if trimmed.is_empty() || trimmed.contains("://") {
        return None;
    }
    if let Some(path) = path_of(trimmed) {
        return Some((trimmed, path));
    }
    let (_, after) = trimmed.split_once(':')?;
    let after = trim_citation_tail(after);
    path_of(after).map(|path| (after, path))
}
