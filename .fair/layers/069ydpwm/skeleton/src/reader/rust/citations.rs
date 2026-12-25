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
    todo!()
}

/// Resolves `candidates` from the repository top or from `from`, keeping each token that names
/// a file or folder existing in `files` inside a folder [`KeptFolder`] names.
pub(super) fn resolve(
    candidates: &[Candidate],
    from: &RepoDir,
    files: &dyn Files,
) -> Result<Vec<KeptCitation>, Unreadable> {
    todo!()
}

fn exists_in_kept(path: &str, from: &RepoDir, files: &dyn Files) -> Result<bool, Unreadable> {
    todo!()
}

fn resolves_to_kept(path: &str, base: &RepoDir, files: &dyn Files) -> Result<bool, Unreadable> {
    todo!()
}

fn visit(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    todo!()
}

fn strip_line_comment_prefix(raw: &str) -> &str {
    todo!()
}

fn scan_line_comment(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    todo!()
}

fn strip_block_comment_delimiters(raw: &str) -> &str {
    todo!()
}

fn scan_block_comment(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    todo!()
}

fn scan_doc_attr(src: &str, node: Node<'_>, out: &mut Vec<Candidate>) {
    todo!()
}

fn collect_candidates(ln: NonZeroU32, comment: &str, out: &mut Vec<Candidate>) {
    todo!()
}

fn is_citation_delimiter(ch: char) -> bool {
    todo!()
}

fn trim_citation_tail(token: &str) -> &str {
    todo!()
}

fn path_of(token: &str) -> Option<&str> {
    todo!()
}

fn extract_candidate(raw: &str) -> Option<(&str, &str)> {
    todo!()
}
