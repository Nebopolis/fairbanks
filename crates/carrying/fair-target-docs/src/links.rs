//! Project-wide documentation catalog for cross-references and mechanical link/anchor validation.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Digest, Files, NodeKey, PartKey, RepoDir, RepoPath};
use fair_form::Format as _;
use fair_lang::{Deliverable, HeadedPath, HeadedTarget};
use fair_layer::{LayerError, Over};

use crate::markdown::{Cut, extract_links, heading_anchors, page_anchors};
use crate::page::{DocConfig, DocKind, DocTarget, PageText, page_text};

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

    /// The other deliverables' pages the index of `target` lists.
    pub(crate) fn listed_by(&self, target: &DocTarget) -> Vec<&CatalogPage> {
        let config = target.config();
        self.indexed_pages(target.key(), &config.indexes, config.kind.is_hub())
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
    let joined = percent_encoded(&out.join("/"));
    if out[0] == ".." {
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
    let own_slugs = page_anchors(markdown);
    let mut target_slugs: BTreeMap<RepoPath, BTreeSet<String>> = BTreeMap::new();

    for link in extract_links(markdown) {
        let dest = link.dest.trim();
        if dest.is_empty() || is_external_url(dest) {
            continue;
        }
        let (raw_path, fragment) = match dest.split_once('#') {
            Some((p, f)) => (p, Some(percent_decoded(f))),
            None => (dest, None),
        };
        let fragment = fragment.as_deref();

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

        let resolved = match resolve_relative_link(file, raw_path) {
            Some(LinkPlace::At(path)) => path,
            Some(LinkPlace::Top) => continue,
            None => {
                problems.push(format!(
                    "{}:{}: link `[{}]({dest})` points outside the repository or uses an invalid relative path",
                    file, link.line, link.label
                ));
                continue;
            }
        };

        if let Some(target_text) = overrides.get(&resolved) {
            if let Some(anchor) = fragment
                && resolved
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            {
                let slugs = target_slugs
                    .entry(resolved.clone())
                    .or_insert_with(|| page_anchors(target_text));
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
                        .or_insert_with(|| page_anchors(&target_text))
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

/// `text` with each `%XX` read as its byte, as a browser reads a link; as it stands where the bytes are no text.
fn percent_decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = after
            .first_chunk::<2>()
            .filter(|_| first == b'%')
            .and_then(|[high, low]| {
                let digit = |byte: u8| char::from(byte).to_digit(16);
                u8::try_from(digit(*high)? * 16 + digit(*low)?).ok()
            });
        bytes.push(code.unwrap_or(first));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    PageText::read_bytes(&bytes).map_or_else(|_| text.to_owned(), |PageText(read)| read)
}

/// `path` with each character that would end or change a Markdown link written as `%XX`.
fn percent_encoded(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for ch in path.chars() {
        match ch {
            '%' => out.push_str("%25"),
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            _ => out.push(ch),
        }
    }
    out
}

/// Where a relative link leads.
enum LinkPlace {
    /// The repository's top folder.
    Top,
    /// A file or folder below it.
    At(RepoPath),
}

/// Resolves a relative link path written in `from_file` against the repository root.
fn resolve_relative_link(from_file: &RepoPath, raw_path: &str) -> Option<LinkPlace> {
    let clean = percent_decoded(raw_path.split('?').next().unwrap_or(raw_path));
    let clean = clean.trim_end_matches('/');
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
        return Some(LinkPlace::Top);
    }
    (stack.join("/").parse().ok()).map(LinkPlace::At)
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

    #[test]
    fn a_link_reads_as_github_reads_it() {
        let guide: RepoPath = "docs/guide.md".parse().expect("path");
        let files: BTreeMap<RepoPath, String> = BTreeMap::from([
            (
                "docs/my notes.md".parse().expect("path"),
                "# Notes\n\n## Café\n\n<a name=\"by-hand\"></a>Text.\n".to_owned(),
            ),
            (
                "docs/a/b.md".parse().expect("path"),
                "# See [this](../guide.md)\n".to_owned(),
            ),
        ]);
        let problems =
            |text: &str| validate_links(&guide, text, &files, &BTreeMap::new()).expect("validate");
        for link in [
            "my%20notes.md",
            "<my notes.md>",
            "my%20notes.md#café",
            "my%20notes.md#caf%C3%A9",
            "my%20notes.md#by-hand",
            "a/b.md#see-this",
            "../",
            "..",
            "a/",
            "#here",
        ] {
            let page = format!("# Guide\n\n<a id=\"here\"></a>\n\n[x]({link})\n");
            assert_eq!(problems(&page), Vec::<String>::new(), "{link}");
        }
        for link in [
            "my%20note.md",
            "my%2",
            "my%20notes.md#nope",
            "../../",
            "../../out.md",
            "%2e%2e/%2e%2e/out.md",
            "#there",
        ] {
            let page =
                format!("# Guide\n\n<a id=\"here\"></a>\n\n`<a id=\"there\">`\n\n[x]({link})\n");
            assert_eq!(problems(&page).len(), 1, "{link}");
        }
    }
}
