//! Project-wide documentation catalog for cross-references and mechanical link/anchor validation.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Digest, Files, NodeKey, PartKey, RepoDir, RepoPath};
use fair_lang::{Deliverable, HeadedPath, HeadedTarget};
use fair_layer::{LayerError, Over};

use crate::markdown::{Cut, extract_links, heading_anchors, heading_slugs};
use crate::page::{DocConfig, DocKind, page_text};

/// One Markdown file in the project's documentation catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CatalogPage {
    /// Owning deliverable key.
    pub(crate) deliverable: NodeKey,
    /// Repository path of this Markdown file.
    pub(crate) path: RepoPath,
    /// Deliverable genre.
    pub(crate) kind: DocKind,
    /// Deliverable `about` summary.
    pub(crate) about: String,
    /// H1 title read from the live file (empty if not written yet).
    pub(crate) title: String,
    /// `(level, heading_text, gfm_slug)` for headings in this file.
    pub(crate) anchors: Vec<(usize, String, String)>,
    /// `.fair` item keys covered by this deliverable.
    pub(crate) covered_keys: BTreeSet<NodeKey>,
}

/// All documentation pages across the project, discovered from `deliver.page` deliverables.
#[derive(Clone, Debug, Default)]
pub(crate) struct DocCatalog {
    /// Every cataloged Markdown page in deterministic path order.
    pub(crate) pages: Vec<CatalogPage>,
}

impl DocCatalog {
    /// Discovers every `deliver.page` deliverable (both single-file and multi-page folder) and
    /// inspects its live Markdown files (when present) to populate titles and GFM `#anchors`.
    pub(crate) fn of(over: &Over<'_>) -> Result<DocCatalog, LayerError> {
        let design = over.design();
        let files = over.files();
        let mut pages = Vec::new();
        let mut seen_paths = BTreeSet::new();

        for shipping in design.deliverables().shipping::<HeadedTarget>() {
            let key = *shipping.key();
            let Some(deliverable) = design.deliverables().get(&key) else {
                continue;
            };
            let config = DocConfig::of(deliverable);
            let covered_keys = covered_node_keys(design, deliverable, &config.exclude);
            let paths = deliverable_markdown_paths(files, shipping.ships(), &config)?;
            for path in paths {
                if !seen_paths.insert(path.clone()) {
                    continue;
                }
                let text = page_text(files, &path)?.unwrap_or_default();
                let title = Cut::of(&text).title().unwrap_or("").to_owned();
                let anchors = heading_anchors(&text);
                pages.push(CatalogPage {
                    deliverable: key,
                    path,
                    kind: config.kind,
                    about: config.about.clone(),
                    title,
                    anchors,
                    covered_keys: covered_keys.clone(),
                });
            }
        }
        pages.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(DocCatalog { pages })
    }

    /// Returns all sibling pages (excluding `own_deliverable`).
    pub(crate) fn siblings(&self, own_deliverable: NodeKey) -> Vec<&CatalogPage> {
        self.pages
            .iter()
            .filter(|page| page.deliverable != own_deliverable)
            .collect()
    }

    /// Returns pages belonging to deliverables explicitly named in `indexes`, or all sibling
    /// pages when `indexes` is empty and the deliverable is a hub (`index` or `overview`).
    pub(crate) fn indexed_pages(
        &self,
        own_deliverable: NodeKey,
        indexes: &BTreeSet<PartKey>,
        is_hub: bool,
    ) -> Vec<&CatalogPage> {
        if !indexes.is_empty() {
            let indexed_keys: BTreeSet<NodeKey> =
                indexes.iter().filter_map(PartKey::node).collect();
            return self
                .pages
                .iter()
                .filter(|page| {
                    page.deliverable != own_deliverable && indexed_keys.contains(&page.deliverable)
                })
                .collect();
        }
        if is_hub {
            return self.siblings(own_deliverable);
        }
        Vec::new()
    }

    /// Deterministic digest over `pages` metadata (path, title, about, top-level headings),
    /// used so index/overview pages re-run when an indexed page's title or headings change.
    pub(crate) fn digest_of(pages: &[&CatalogPage]) -> Digest {
        let mut buf = String::new();
        for page in pages {
            buf.push_str(page.path.as_str());
            buf.push('\t');
            buf.push_str(&page.title);
            buf.push('\t');
            buf.push_str(&page.about);
            buf.push('\n');
            for (level, heading, slug) in &page.anchors {
                if *level <= 2 {
                    buf.push_str(heading);
                    buf.push('#');
                    buf.push_str(slug);
                    buf.push('\n');
                }
            }
        }
        Digest::of(buf.as_bytes())
    }
}

fn deliverable_markdown_paths(
    files: &dyn Files,
    ships: &HeadedPath,
    config: &DocConfig,
) -> Result<Vec<RepoPath>, LayerError> {
    match ships {
        HeadedPath::File(file) => Ok(vec![file.clone()]),
        HeadedPath::Folder(dir) => {
            let mut found: Vec<RepoPath> = files
                .paths(dir)?
                .into_iter()
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")))
                .collect();
            let index = dir.join(&config.index_name);
            if !found.contains(&index) {
                found.push(index);
            }
            found.sort();
            Ok(found)
        }
    }
}

fn covered_node_keys(
    design: &fair_lang::Design,
    deliverable: &Deliverable,
    exclude: &BTreeSet<PartKey>,
) -> BTreeSet<NodeKey> {
    let Some(covered) = deliverable.covered() else {
        return BTreeSet::new();
    };
    design
        .covered_items(covered, exclude, &fair_lang::Notes::default())
        .map_or_default(|items| items.into_iter().map(|i| i.key).collect())
}

/// Computes a clean relative Markdown link path from `from_file` to `to_file`
/// (for example `./architecture.md`, `../README.md`, or `concepts/lifecycle.md`).
pub(crate) fn relative_md_path(from_file: &RepoPath, to_file: &RepoPath) -> String {
    if from_file == to_file {
        return String::new();
    }
    let from_dir: Vec<&str> = from_file
        .as_str()
        .rsplit_once('/')
        .map_or_else(Vec::new, |(dir, _)| dir.split('/').collect());
    let to_parts: Vec<&str> = to_file.as_str().split('/').collect();
    let common = from_dir
        .iter()
        .zip(to_parts.iter().take(to_parts.len().saturating_sub(1)))
        .take_while(|(a, b)| a == b)
        .count();

    let mut out: Vec<&str> =
        std::iter::repeat_n("..", from_dir.len().saturating_sub(common)).collect();
    for seg in &to_parts[common..] {
        out.push(seg);
    }
    if out.is_empty() {
        return String::new();
    }
    let joined = out.join("/");
    if joined.starts_with("..") {
        joined
    } else {
        format!("./{joined}")
    }
}

/// Validates every internal `#anchor` and relative file/cross-page link in `markdown` (at `file`),
/// checking against `overrides` (files written in the same task) and `files` (the revision tree).
pub(crate) fn validate_links(
    file: &RepoPath,
    markdown: &str,
    files: &dyn Files,
    overrides: &BTreeMap<RepoPath, String>,
) -> Result<Vec<String>, LayerError> {
    let mut problems = Vec::new();
    let own_slugs = heading_slugs(markdown);
    let mut target_slugs: BTreeMap<RepoPath, BTreeSet<String>> = BTreeMap::new();

    for link in extract_links(markdown) {
        let dest = link.dest.trim();
        if dest.is_empty() || is_external_url(dest) {
            continue;
        }
        let (raw_path, fragment) = match dest.split_once('#') {
            Some((p, f)) => (p, Some(f)),
            None => (dest, None),
        };

        if raw_path.is_empty() {
            if let Some(anchor) = fragment
                && !own_slugs.contains(anchor)
            {
                problems.push(format!(
                    "{}:{}: broken internal anchor `#{anchor}` in link `[{}]`; heading slug does not exist in `{file}`",
                    file, link.line, link.label
                ));
            }
            continue;
        }

        let Some(resolved) = resolve_relative_link(file, raw_path) else {
            problems.push(format!(
                "{}:{}: link `[{}]({dest})` points outside the repository or uses an invalid relative path",
                file, link.line, link.label
            ));
            continue;
        };

        if let Some(target_text) = overrides.get(&resolved) {
            if let Some(anchor) = fragment
                && resolved
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            {
                let slugs = target_slugs
                    .entry(resolved.clone())
                    .or_insert_with(|| heading_slugs(target_text));
                if !slugs.contains(anchor) {
                    problems.push(format!(
                        "{}:{}: broken cross-page anchor `#{anchor}` in link `[{}]({dest})`; heading slug does not exist in `{resolved}`",
                        file, link.line, link.label
                    ));
                }
            }
            continue;
        }

        if files.is_file(&resolved)? {
            if let Some(anchor) = fragment
                && resolved
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            {
                let slugs = if let Some(cached) = target_slugs.get(&resolved) {
                    cached
                } else {
                    let target_text = page_text(files, &resolved)?.unwrap_or_default();
                    target_slugs
                        .entry(resolved.clone())
                        .or_insert_with(|| heading_slugs(&target_text))
                };
                if !slugs.contains(anchor) {
                    problems.push(format!(
                        "{}:{}: broken cross-page anchor `#{anchor}` in link `[{}]({dest})`; heading slug does not exist in `{resolved}`",
                        file, link.line, link.label
                    ));
                }
            }
            continue;
        }

        // Allow links to existing repository directories (such as `../examples/todo/`).
        if let Some(dir) = RepoDir::named(resolved.as_str())
            && files.is_dir(&dir)?
        {
            continue;
        }

        problems.push(format!(
            "{}:{}: broken relative link `[{}]({dest})`; `{resolved}` does not exist in the repository",
            file, link.line, link.label
        ));
    }

    Ok(problems)
}

fn is_external_url(dest: &str) -> bool {
    let lower = dest.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("data:")
}

/// Resolves a relative link path written in `from_file` against the repository root.
fn resolve_relative_link(from_file: &RepoPath, raw_path: &str) -> Option<RepoPath> {
    let clean = raw_path
        .split('?')
        .next()
        .unwrap_or(raw_path)
        .trim_end_matches('/');
    if clean.is_empty() || clean.starts_with('/') {
        return None;
    }
    let mut stack: Vec<&str> = from_file
        .as_str()
        .rsplit_once('/')
        .map_or_else(Vec::new, |(dir, _)| dir.split('/').collect());
    for seg in clean.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            other => stack.push(other),
        }
    }
    if stack.is_empty() {
        return None;
    }
    stack.join("/").parse::<RepoPath>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_md_path_computes_clean_links_across_folders() {
        let a: RepoPath = "docs/concepts/lifecycle.md".parse().expect("path");
        let b: RepoPath = "docs/reference/cli.md".parse().expect("path");
        let root: RepoPath = "README.md".parse().expect("path");
        let sibling: RepoPath = "docs/concepts/retries.md".parse().expect("path");

        assert_eq!(relative_md_path(&a, &b), "../reference/cli.md");
        assert_eq!(relative_md_path(&a, &root), "../../README.md");
        assert_eq!(relative_md_path(&a, &sibling), "./retries.md");
        assert_eq!(relative_md_path(&root, &b), "./docs/reference/cli.md");
    }

    #[test]
    fn validate_links_checks_internal_anchors_and_cross_page_fragments() {
        let guide: RepoPath = "docs/guide.md".parse().expect("path");
        let arch: RepoPath = "docs/arch.md".parse().expect("path");
        let files: BTreeMap<RepoPath, String> = BTreeMap::from([(
            arch.clone(),
            "# Architecture\n\n## State machine\n\nRuns steps.\n".to_owned(),
        )]);
        let good = "# Guide\n\n## Overview\n\nSee [State machine](./arch.md#state-machine), [top](#overview), and [GitHub](https://github.com).\n";
        let ok = validate_links(&guide, good, &files, &BTreeMap::new()).expect("validate");
        assert_eq!(ok, Vec::<String>::new());

        let bad = "# Guide\n\nSee [Missing](#nope), [Bad anchor](./arch.md#missing), and [Gone](./none.md).\n";
        let errs = validate_links(&guide, bad, &files, &BTreeMap::new()).expect("validate");
        assert_eq!(errs.len(), 3, "{errs:?}");
    }
}
