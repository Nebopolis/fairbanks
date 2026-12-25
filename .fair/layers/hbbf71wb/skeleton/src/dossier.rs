//! Deterministic zero-LLM documentation dossier renderer.
//!
//! Collects structured `.fair` item specs, constants, prover status, tied Rust symbols and
//! clap CLI `--help` entries, deterministic Mermaid scaffolds, Project Doc Catalog cross-refs,
//! and declared check findings into crisp appendices for the writer, critic, and consolidator.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{NodeKey, RepoPath};
use fair_lang::{CheckCode, DocDiagrams, DocItem};
use fair_layer::{LayerError, Over};

use crate::links::{DocCatalog, relative_md_path};
use crate::mermaid::scaffolds_for;
use crate::page::{DocDiagramsMode, DocTarget};

/// Renders structured `.fair` item specifications for `items`, including constants, provisional
/// marks, code ties, and optional check findings.
pub(crate) fn render_items_appendix(
    over: &Over<'_>,
    items: &[&DocItem],
    shows_findings: &BTreeSet<CheckCode>,
) -> Result<String, LayerError> {
    todo!()
}

/// Renders deterministic Mermaid diagram scaffolds derived from `.fair` structures when
/// `target.config().diagrams == DocDiagramsMode::Auto`.
pub(crate) fn render_diagrams_appendix(
    target: &DocTarget,
    diagrams: &DocDiagrams,
    scope_keys: Option<&BTreeSet<NodeKey>>,
) -> String {
    todo!()
}

/// Renders tied Rust code symbols and clap CLI `--help` metadata extracted via `fair-code` so
/// Markdown docs match real public APIs, CLI flags, subcommands, and usage text.
pub(crate) fn render_code_and_cli_appendix(
    over: &Over<'_>,
    items: &[&DocItem],
) -> Result<String, LayerError> {
    todo!()
}

/// Renders the Project Doc Catalog relative to each of the pages `from`, so the writer and critic
/// can link directly to sibling pages and exact GitHub `#anchors` instead of duplicating
/// explanations.
pub(crate) fn render_catalog_appendix(
    from: &[&RepoPath],
    target: &DocTarget,
    catalog: &DocCatalog,
) -> String {
    todo!()
}

/// Each other page of the catalog, with the link to it that `current_file` writes.
fn links_from(current_file: &RepoPath, target: &DocTarget, catalog: &DocCatalog) -> String {
    todo!()
}

/// Renders the check findings block for `keys` (used both in briefs and in `outline.md`).
pub(crate) fn findings_for_keys(
    over: &Over<'_>,
    shows: &BTreeSet<CheckCode>,
    keys: &[NodeKey],
) -> Result<String, LayerError> {
    todo!()
}

fn tied_code_lines(over: &Over<'_>, key: NodeKey) -> Result<Vec<String>, LayerError> {
    todo!()
}
