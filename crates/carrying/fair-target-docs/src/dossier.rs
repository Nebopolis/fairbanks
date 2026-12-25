//! Deterministic zero-LLM documentation dossier renderer.
//!
//! Collects structured `.fair` item specs, constants, prover status, tied Rust symbols and
//! clap CLI `--help` entries, deterministic Mermaid scaffolds, Project Doc Catalog cross-refs,
//! and declared check findings into crisp appendices for the writer, critic, and consolidator.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{NodeKey, RepoPath};
use fair_lang::{CheckCode, Deliverable, Design, DocDiagrams, DocItem};
use fair_layer::{LayerError, Over};

use crate::links::{DocCatalog, relative_md_path};
use crate::mermaid::scaffolds_for;
use crate::page::{DocDiagramsMode, DocTarget};

/// What `item` rests on that `design` leaves open, as the reader of the deliverable `page` is shown it.
pub(crate) fn provisional(design: &Design, page: NodeKey, item: &DocItem) -> Vec<String> {
    (design.deliverables().get(&page))
        .and_then(Deliverable::covered)
        .map_or_else(Vec::new, |covered| design.provisional(item, covered))
}

/// Renders structured `.fair` item specifications for `items`, including constants, provisional
/// marks, code ties, and optional check findings.
pub(crate) fn render_items_appendix(
    over: &Over<'_>,
    items: &[&DocItem],
    shows_findings: &BTreeSet<CheckCode>,
) -> Result<String, LayerError> {
    let mut out = String::new();
    for item in items {
        let _ = writeln!(
            out,
            "### `{}` (`{}` | key `{}`)",
            item.label,
            item.kind.name(),
            item.key
        );
        out.push_str("```fair\n");
        out.push_str(item.written.trim_end());
        out.push_str("\n```\n");
        if !item.consts.is_empty() {
            out.push_str("Constants (exact values required in prose):\n");
            for c in &item.consts {
                let _ = writeln!(out, "- `{}` = {}", c.label, c.stated);
            }
        }
        let open = provisional(over.design(), over.deliverable().key, item);
        if !open.is_empty() {
            out.push_str("Provisional / open points:\n");
            for p in &open {
                let _ = writeln!(out, "- {p}");
            }
        }
        if !item.notes.is_empty() {
            out.push_str("Notes and code ties:\n");
            for note in &item.notes {
                let _ = writeln!(out, "- {note}");
            }
        }
        if !shows_findings.is_empty() {
            let block = findings_for_keys(over, shows_findings, &item.member_keys)?;
            if !block.is_empty() {
                out.push_str(&block);
            }
        }
        out.push('\n');
    }
    Ok(out)
}

/// Renders deterministic Mermaid diagram scaffolds derived from `.fair` structures when
/// `target.config().diagrams == DocDiagramsMode::Auto`.
pub(crate) fn render_diagrams_appendix(
    target: &DocTarget,
    diagrams: &DocDiagrams,
    scope_keys: Option<&BTreeSet<NodeKey>>,
) -> String {
    if target.config().diagrams == DocDiagramsMode::None {
        return String::new();
    }
    let scaffolds = scaffolds_for(diagrams, scope_keys);
    if scaffolds.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "Use or refine these `.fair`-derived Mermaid scaffolds where a visual diagram clarifies the prose. Quote any flowchart label containing parentheses or brackets (`id[\"Label (info)\"]`), keep state names faithful to the design, and omit any diagram that adds clutter instead of clarity.\n\n",
    );
    for scaffold in scaffolds {
        let _ = writeln!(out, "### {} (`{}`)\n", scaffold.title, scaffold.kind);
        out.push_str("```mermaid\n");
        out.push_str(&scaffold.source);
        out.push_str("```\n\n");
    }
    out
}

/// Renders tied Rust code symbols and clap CLI `--help` metadata extracted via `fair-code` so
/// Markdown docs match real public APIs, CLI flags, subcommands, and usage text.
pub(crate) fn render_code_and_cli_appendix(
    over: &Over<'_>,
    items: &[&DocItem],
) -> Result<String, LayerError> {
    let mut tied_files: BTreeMap<RepoPath, BTreeSet<String>> = BTreeMap::new();
    for item in items {
        for &member in &item.member_keys {
            for (path, row) in over.code_rows(member)? {
                let entry = tied_files.entry(path.clone()).or_default();
                if let Some(sym) = row.tie().item() {
                    entry.insert(sym.as_str().to_owned());
                }
            }
        }
    }
    if tied_files.is_empty() {
        return Ok(String::new());
    }

    let reading = over.reading();
    let mut out = String::new();
    let mut cli_lines = Vec::new();
    for (path, symbols) in &tied_files {
        let sym_list = if symbols.is_empty() {
            String::new()
        } else {
            let joined: Vec<String> = symbols.iter().map(|s| format!("`{s}`")).collect();
            format!(" ({})", joined.join(", "))
        };
        let _ = writeln!(out, "- `{path}`{sym_list}");
        if let Ok(Some(read_file)) = reading.read(path)
            && read_file.has_clap_cli()
        {
            for help in read_file.clap_help() {
                cli_lines.push(format!(
                    "- `{path}` `{}` ({}): {}",
                    help.anchor, help.kind, help.text
                ));
            }
        }
    }
    if !cli_lines.is_empty() {
        out.push_str("\nCLI `--help` metadata from clap derives:\n");
        for line in cli_lines {
            out.push_str(&line);
            out.push('\n');
        }
    }
    Ok(out)
}

/// Renders the Project Doc Catalog relative to each of the pages `from`, so the writer and critic
/// can link directly to sibling pages and exact GitHub `#anchors` instead of duplicating
/// explanations.
pub(crate) fn render_catalog_appendix(
    from: &[&RepoPath],
    target: &DocTarget,
    catalog: &DocCatalog,
) -> String {
    let mut out = String::new();
    for current_file in from {
        let links = links_from(current_file, target, catalog);
        if links.is_empty() {
            continue;
        }
        if from.len() > 1 {
            let _ = writeln!(out, "From `{current_file}`:");
        }
        out.push_str(&links);
        out.push('\n');
    }
    if out.is_empty() {
        return out;
    }
    format!(
        "Link to these pages with relative Markdown paths instead of repeating explanations that live there. Every `#anchor` below is verified against GitHub's heading slug rules:\n\n{}",
        out.trim_end_matches('\n')
    ) + "\n"
}

/// Each other page of the catalog, with the link to it that `current_file` writes.
fn links_from(current_file: &RepoPath, target: &DocTarget, catalog: &DocCatalog) -> String {
    let mut out = String::new();
    for page in &catalog.pages {
        if page.path == *current_file {
            continue;
        }
        let rel = relative_md_path(current_file, &page.path);
        let title = if page.title.is_empty() {
            page.path.as_str()
        } else {
            page.title.as_str()
        };
        let same_set = if page.deliverable == target.key() {
            " [same doc folder]"
        } else {
            ""
        };
        let _ = write!(
            out,
            "- [{title}]({rel}) (`{}`{same_set}, kind: `{}`)",
            page.path,
            page.kind.as_str()
        );
        if !page.about.is_empty() {
            let _ = write!(out, " — {}", page.about);
        }
        out.push('\n');
        let h2s: Vec<String> = page
            .anchors
            .iter()
            .filter(|(level, _, _)| *level == 2)
            .map(|(_, heading, slug)| format!("`{heading}` (`#{slug}`)"))
            .collect();
        if !h2s.is_empty() {
            let _ = writeln!(out, "  Headings: {}", h2s.join(", "));
        }
    }
    out
}

/// Renders the check findings block for `keys` (used both in briefs and in `outline.md`).
pub(crate) fn findings_for_keys(
    over: &Over<'_>,
    shows: &BTreeSet<CheckCode>,
    keys: &[NodeKey],
) -> Result<String, LayerError> {
    let mut text = String::new();
    for &key in keys {
        let lines: Vec<String> = over
            .found(key, shows)
            .map(|line| line.replace('\n', " "))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let tied = tied_code_lines(over, key)?;
        for line in lines {
            let _ = writeln!(text, "- {line}");
            for tied in &tied {
                let _ = writeln!(text, "  {tied}");
            }
        }
    }
    if text.is_empty() {
        return Ok(text);
    }
    Ok(format!("Findings:\n{text}"))
}

fn tied_code_lines(over: &Over<'_>, key: NodeKey) -> Result<Vec<String>, LayerError> {
    let design = over.design();
    let enclosing = std::iter::successors(Some(key), |at| design.node(*at)?.parent);
    for at in enclosing {
        let from = if at == key {
            String::new()
        } else {
            let kind = design.node(at).map_or("node", |part| part.kind.name());
            let label = design
                .label(at)
                .map_or_else(|| design.shown(at).cited().to_string(), ToString::to_string);
            format!(" (from the {kind} `{label}`)")
        };
        let mut tied: Vec<String> = (over.code_rows(at)?)
            .map(|(file, row)| {
                let mut text = format!("Tied code{from}: `{file}`");
                if let Some(item) = row.tie().item() {
                    let _ = write!(text, " `{item}`");
                }
                if let Some(line) = row.item().and_then(|item| item.line()) {
                    let _ = write!(text, " line {line}");
                }
                text
            })
            .collect();
        if !tied.is_empty() {
            tied.sort();
            tied.dedup();
            return Ok(tied);
        }
    }
    Ok(Vec::new())
}
