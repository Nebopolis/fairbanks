//! Structured documentation plan (`DocPlan`) for flexible reader-first organization,
//! multi-page folder trees, index pages, and opaque `.fair` item-to-section ties.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, NodeKey, PartKey, RepoPath};
use fair_form::Json;
use fair_lang::{DocDiagrams, DocItem};
use fair_layer::{LayerError, Over};
use fair_ties::DocPlace;
use serde::{Deserialize, Serialize};

use crate::links::DocCatalog;
use crate::page::{DocCoverage, DocTarget};

/// Kind of planned Mermaid diagram attached to a section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlannedDiagramKind {
    /// `stateDiagram-v2` from a `.fair` state machine.
    State,
    /// `flowchart` for components, calls, or user workflows.
    Flowchart,
    /// `sequenceDiagram` for protocol or multi-actor steps.
    Sequence,
    /// `classDiagram` or `erDiagram` for records, enums, and interfaces.
    Structure,
}

/// One planned Mermaid diagram in a section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedDiagram {
    /// Diagram kind.
    pub(crate) kind: PlannedDiagramKind,
    /// `.fair` item keys backing this diagram.
    #[serde(default)]
    pub(crate) items: Vec<NodeKey>,
    /// Short statement of what the diagram clarifies for the reader.
    pub(crate) purpose: String,
}

/// One planned section inside a Markdown page, tied to `.fair` objects/items without requiring
/// `.fair` section structure or `.fair` naming.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedSection {
    /// Stable lowercase identifier for incremental unit tracking (decoupled from heading text).
    pub(crate) id: String,
    /// Reader-facing level-2 heading text (no `#` prefix, no `.fair` naming required).
    pub(crate) heading: String,
    /// `.fair` item keys (or indexed deliverable keys on index pages) documented in this section.
    #[serde(default)]
    pub(crate) items: Vec<NodeKey>,
    /// Short description of what this section explains to the reader.
    #[serde(default)]
    pub(crate) summary: String,
    /// Planned Mermaid diagrams in this section.
    #[serde(default)]
    pub(crate) diagrams: Vec<PlannedDiagram>,
    /// Planned cross-references to sibling pages or sections.
    #[serde(default)]
    pub(crate) cross_refs: Vec<String>,
}

/// One planned Markdown file inside a documentation deliverable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlannedPage {
    /// Relative `.md` path inside a folder deliverable (for example `README.md` or
    /// `concepts/lifecycle.md`), or the file's repo path in single-file mode.
    pub(crate) file: String,
    /// Reader-facing level-1 page title.
    pub(crate) title: String,
    /// Whether this page serves as an index/navigation hub ordered after topic pages.
    #[serde(default)]
    pub(crate) is_index: bool,
    /// Ordered sections of this page.
    pub(crate) sections: Vec<PlannedSection>,
}

/// Complete documentation plan for a `deliver.page` deliverable, persisted as
/// `plan.json` in the `doc_map` layer's kept folder via [`fair_form::Json`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DocPlan {
    /// Planned Markdown pages in reading order.
    pub(crate) pages: Vec<PlannedPage>,
}

impl DocPlan {
    /// Reads the plan `files` keep for `target`; returns `None` when absent. The root page of a folder is its index, whatever the plan says of it.
    pub(crate) fn read(
        files: &dyn fair_base::Files,
        target: &DocTarget,
    ) -> Result<Option<DocPlan>, LayerError> {
        use fair_base::FilesAs as _;
        let path = target.plan_path();
        let read = files.read_as::<Json<DocPlan>>(path)?;
        let present = read.present();
        let Some(Json(mut plan)) =
            present.map_err(|fault| LayerError::malformed(path.clone(), fault))?
        else {
            return Ok(None);
        };
        for page in &mut plan.pages {
            page.is_index |= target.is_folder()
                && target.resolve_page(&page.file).as_ref() == Some(target.primary_file());
        }
        Ok(Some(plan))
    }
}

/// Builds a deterministic default [`DocPlan`] for `target` over `items`, `diagrams`, `catalog`,
/// and any existing `page` ties in `meta/ties.tsv`.
///
/// Existing tied headings are preserved so incremental carries never churn human titles.
/// Untied items are grouped into clean topic sections (or topic pages + root index in folder mode).
pub(crate) fn seed_plan(
    target: &DocTarget,
    items: &[DocItem],
    diagrams: &DocDiagrams,
    catalog: &DocCatalog,
    existing_ties: &[(NodeKey, &Cell)],
    explicit_parts: &BTreeSet<PartKey>,
) -> DocPlan {
    let item_by_key: BTreeMap<NodeKey, &DocItem> = items.iter().map(|i| (i.key, i)).collect();
    let machine_owners: BTreeSet<NodeKey> = diagrams.machines.iter().map(|m| m.key).collect();

    if target.is_folder() {
        return seed_folder_plan(
            target,
            items,
            &item_by_key,
            &machine_owners,
            catalog,
            existing_ties,
        );
    }
    seed_single_file_plan(
        target,
        items,
        &item_by_key,
        &machine_owners,
        catalog,
        existing_ties,
        explicit_parts,
    )
}

fn seed_single_file_plan(
    target: &DocTarget,
    items: &[DocItem],
    item_by_key: &BTreeMap<NodeKey, &DocItem>,
    machine_owners: &BTreeSet<NodeKey>,
    catalog: &DocCatalog,
    existing_ties: &[(NodeKey, &Cell)],
    explicit_parts: &BTreeSet<PartKey>,
) -> DocPlan {
    let SingleFileGroups {
        by_heading,
        untied: untied_groups,
    } = group_single_file_items(items, item_by_key, existing_ties, explicit_parts);

    let item_order: BTreeMap<NodeKey, usize> = items
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.key, idx))
        .collect();
    let mut sections = Vec::new();
    let mut used_ids = BTreeSet::new();
    let mut used_headings = BTreeSet::new();

    for (heading, mut keys) in by_heading {
        keys.sort_by_key(|k| (item_order.get(k).copied().unwrap_or(usize::MAX), *k));
        keys.dedup();
        let id = unique_slug(&heading, &mut used_ids);
        used_headings.insert(heading.clone());
        sections.push(make_section(id, heading, keys, machine_owners));
    }
    for (group_name, keys) in untied_groups {
        let heading = unique_heading(&group_name, &mut used_headings);
        let id = unique_slug(&heading, &mut used_ids);
        sections.push(make_section(id, heading, keys, machine_owners));
    }

    // Index/overview pages with indexed siblings but no own items still get an index section tied
    // to the indexed deliverables.
    let indexed = catalog.indexed_pages(
        target.key(),
        &target.config().indexes,
        target.config().kind.is_hub(),
    );
    if sections.is_empty() && !indexed.is_empty() {
        let deliv_keys: Vec<NodeKey> = indexed
            .iter()
            .map(|p| p.deliverable)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let cross_refs = indexed
            .iter()
            .map(|p| crate::links::relative_md_path(target.primary_file(), &p.path))
            .collect();
        sections.push(PlannedSection {
            id: "documentation".to_owned(),
            heading: "Documentation".to_owned(),
            items: deliv_keys,
            summary: "Index of project documentation pages.".to_owned(),
            diagrams: Vec::new(),
            cross_refs,
        });
    }

    let title = title_from_path(target.primary_file());
    DocPlan {
        pages: vec![PlannedPage {
            file: target.primary_file().as_str().to_owned(),
            title,
            is_index: target.config().kind.is_hub(),
            sections,
        }],
    }
}

struct SingleFileGroups {
    by_heading: BTreeMap<String, Vec<NodeKey>>,
    untied: Vec<(String, Vec<NodeKey>)>,
}

fn group_single_file_items(
    items: &[DocItem],
    item_by_key: &BTreeMap<NodeKey, &DocItem>,
    existing_ties: &[(NodeKey, &Cell)],
    explicit_parts: &BTreeSet<PartKey>,
) -> SingleFileGroups {
    let mut by_heading: BTreeMap<String, Vec<NodeKey>> = BTreeMap::new();
    let mut tied_keys = BTreeSet::new();
    let mut heading_by_hint: BTreeMap<String, String> = BTreeMap::new();
    let mut heading_by_folder: BTreeMap<fair_base::FolderPath, String> = BTreeMap::new();
    for &(key, cell) in existing_ties {
        if let Some(&item) = item_by_key.get(&key)
            && let Some(place) = DocPlace::parse(cell, false)
        {
            let heading = place.heading().as_str().to_owned();
            by_heading.entry(heading.clone()).or_default().push(key);
            tied_keys.insert(key);
            if let Some(hint) = item.group_hint.as_deref().filter(|h| !h.trim().is_empty()) {
                heading_by_hint
                    .entry(hint.to_ascii_lowercase())
                    .or_insert_with(|| heading.clone());
            } else {
                heading_by_folder
                    .entry(item.folder.clone())
                    .or_insert(heading);
            }
        }
    }
    let heading_ci: BTreeMap<String, String> = by_heading
        .keys()
        .map(|h| (h.to_ascii_lowercase(), h.clone()))
        .collect();

    let mut untied_groups: Vec<(String, Vec<NodeKey>)> = Vec::new();
    let mut untied_index: BTreeMap<String, usize> = BTreeMap::new();
    for item in items {
        if tied_keys.contains(&item.key) {
            continue;
        }
        let group_name = single_file_group_name(item, explicit_parts);
        let existing_match = item
            .group_hint
            .as_deref()
            .filter(|h| !h.trim().is_empty())
            .and_then(|h| heading_by_hint.get(&h.to_ascii_lowercase()))
            .or_else(|| {
                (item.group_hint.is_none() && !explicit_parts.contains(&PartKey::Section(item.key)))
                    .then(|| heading_by_folder.get(&item.folder))
                    .flatten()
            })
            .or_else(|| heading_ci.get(&group_name.to_ascii_lowercase()));
        if let Some(existing_heading) = existing_match {
            by_heading
                .entry(existing_heading.clone())
                .or_default()
                .push(item.key);
            continue;
        }
        if let Some(&idx) = untied_index.get(&group_name) {
            untied_groups[idx].1.push(item.key);
        } else {
            let idx = untied_groups.len();
            untied_index.insert(group_name.clone(), idx);
            untied_groups.push((group_name, vec![item.key]));
        }
    }
    SingleFileGroups {
        by_heading,
        untied: untied_groups,
    }
}

fn single_file_group_name(item: &DocItem, explicit_parts: &BTreeSet<PartKey>) -> String {
    item.group_hint
        .clone()
        .filter(|h| !h.trim().is_empty())
        .or_else(|| {
            if explicit_parts.contains(&PartKey::Section(item.key)) {
                None
            } else {
                item.folder.names().last().map(|n| n.as_str().to_owned())
            }
        })
        .unwrap_or_else(|| item.label.to_string())
}

fn seed_folder_plan(
    target: &DocTarget,
    items: &[DocItem],
    item_by_key: &BTreeMap<NodeKey, &DocItem>,
    machine_owners: &BTreeSet<NodeKey>,
    catalog: &DocCatalog,
    existing_ties: &[(NodeKey, &Cell)],
) -> DocPlan {
    let index_rel = target.config().index_name.as_str().to_owned();
    let mut existing_pages: BTreeMap<String, BTreeMap<String, Vec<NodeKey>>> = BTreeMap::new();
    let mut tied_keys = BTreeSet::new();

    for &(key, cell) in existing_ties {
        if item_by_key.contains_key(&key)
            && let Some(DocPlace::FileHeading { file, heading }) = DocPlace::parse(cell, true)
        {
            existing_pages
                .entry(file.to_string())
                .or_default()
                .entry(heading.as_str().to_owned())
                .or_default()
                .push(key);
            tied_keys.insert(key);
        }
    }

    // Group untied items into topic files by top-level design folder or advisory group hint.
    let mut topic_groups: BTreeMap<String, Vec<&DocItem>> = BTreeMap::new();
    for item in items {
        if tied_keys.contains(&item.key) {
            continue;
        }
        let folder_slug = item
            .folder
            .names()
            .first()
            .map(|n| slugify(n.as_str()))
            .filter(|s| !s.is_empty())
            .or_else(|| {
                item.group_hint
                    .as_deref()
                    .map(slugify)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| "guide".to_owned());
        let mut file = format!("{folder_slug}.md");
        if file.eq_ignore_ascii_case(&index_rel) {
            file = format!("{folder_slug}-topic.md");
        }
        topic_groups.entry(file).or_default().push(item);
    }

    let mut pages = Vec::new();
    let mut used_ids = BTreeSet::new();
    let mut topic_refs = Vec::new();

    let item_order: BTreeMap<NodeKey, usize> = items
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.key, idx))
        .collect();
    // Emit existing pages (excluding index, emitted first/last cleanly).
    let existing_index_sections = existing_pages.remove(&index_rel).unwrap_or_default();
    for (file, sections_map) in existing_pages {
        let mut sections = Vec::new();
        let mut used_headings = BTreeSet::new();
        for (heading, mut keys) in sections_map {
            keys.sort_by_key(|k| (item_order.get(k).copied().unwrap_or(usize::MAX), *k));
            keys.dedup();
            let id = unique_slug(&format!("{file}-{heading}"), &mut used_ids);
            used_headings.insert(heading.clone());
            sections.push(make_section(id, heading, keys, machine_owners));
        }
        // The untied items whose topic is this page join it, so no file is planned twice.
        if let Some(joining) = topic_groups.remove(&file) {
            let place = (file.as_str(), &mut used_headings, &mut used_ids);
            sections.extend(topic_sections(place, &joining, machine_owners));
        }
        topic_refs.push(format!("./{file}"));
        pages.push(PlannedPage {
            title: title_from_rel(&file),
            file,
            is_index: false,
            sections,
        });
    }

    // Emit topic pages for untied items.
    for (file, group_items) in topic_groups {
        topic_refs.push(format!("./{file}"));
        pages.push(build_topic_page(
            file,
            &group_items,
            machine_owners,
            &mut used_ids,
        ));
    }

    let index_page = build_folder_index_page(
        target,
        items,
        machine_owners,
        catalog,
        existing_index_sections,
        topic_refs,
        &mut used_ids,
    );
    pages.insert(0, index_page);

    DocPlan { pages }
}

fn build_topic_page(
    file: String,
    group_items: &[&DocItem],
    machine_owners: &BTreeSet<NodeKey>,
    used_ids: &mut BTreeSet<String>,
) -> PlannedPage {
    let place = (file.as_str(), &mut BTreeSet::new(), used_ids);
    let sections = topic_sections(place, group_items, machine_owners);
    PlannedPage {
        title: title_from_rel(&file),
        file,
        is_index: false,
        sections,
    }
}

/// A section of the page `file` for each group of `group_items`, under headings and ids not used yet.
fn topic_sections(
    (file, used_headings, used_ids): (&str, &mut BTreeSet<String>, &mut BTreeSet<String>),
    group_items: &[&DocItem],
    machine_owners: &BTreeSet<NodeKey>,
) -> Vec<PlannedSection> {
    let mut by_hint: BTreeMap<String, Vec<NodeKey>> = BTreeMap::new();
    for item in group_items {
        let hint = item
            .group_hint
            .clone()
            .filter(|h| !h.trim().is_empty())
            .unwrap_or_else(|| title_case(&item.label.to_string()));
        by_hint.entry(hint).or_default().push(item.key);
    }
    (by_hint.into_iter())
        .map(|(hint, keys)| {
            let heading = unique_heading(&title_case(&hint), used_headings);
            let id = unique_slug(&format!("{file}-{heading}"), used_ids);
            make_section(id, heading, keys, machine_owners)
        })
        .collect()
}

fn build_folder_index_page(
    target: &DocTarget,
    items: &[DocItem],
    machine_owners: &BTreeSet<NodeKey>,
    catalog: &DocCatalog,
    existing_index_sections: BTreeMap<String, Vec<NodeKey>>,
    topic_refs: Vec<String>,
    used_ids: &mut BTreeSet<String>,
) -> PlannedPage {
    let index_rel = target.config().index_name.as_str().to_owned();
    let item_order: BTreeMap<NodeKey, usize> = items
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.key, idx))
        .collect();
    let mut index_sections = Vec::new();
    for (heading, mut keys) in existing_index_sections {
        keys.sort_by_key(|k| (item_order.get(k).copied().unwrap_or(usize::MAX), *k));
        keys.dedup();
        let id = unique_slug(&format!("index-{heading}"), used_ids);
        index_sections.push(make_section(id, heading, keys, machine_owners));
    }
    if index_sections.is_empty() {
        let mut anchor_keys: Vec<NodeKey> = items.iter().map(|i| i.key).collect();
        if anchor_keys.is_empty() {
            anchor_keys = catalog
                .indexed_pages(target.key(), &target.config().indexes, true)
                .into_iter()
                .map(|p| p.deliverable)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
        }
        let id = unique_slug("index-contents", used_ids);
        index_sections.push(PlannedSection {
            id,
            heading: "Contents".to_owned(),
            items: anchor_keys,
            summary: "Overview and links to each topic page in this documentation set.".to_owned(),
            diagrams: Vec::new(),
            cross_refs: topic_refs,
        });
    }

    let index_title = target.folder().map_or_else(
        || "Documentation".to_owned(),
        |d| title_case(d.path_text().trim_end_matches('/')),
    );
    PlannedPage {
        file: index_rel,
        title: index_title,
        is_index: true,
        sections: index_sections,
    }
}

fn make_section(
    id: String,
    heading: String,
    items: Vec<NodeKey>,
    machine_owners: &BTreeSet<NodeKey>,
) -> PlannedSection {
    let diagrams = items
        .iter()
        .filter(|k| machine_owners.contains(k))
        .map(|&k| PlannedDiagram {
            kind: PlannedDiagramKind::State,
            items: vec![k],
            purpose: "Illustrate state transitions and terminal conditions.".to_owned(),
        })
        .collect();
    PlannedSection {
        id,
        heading,
        items,
        summary: String::new(),
        diagrams,
        cross_refs: Vec::new(),
    }
}

/// Validates a [`DocPlan`] against `target`, covered `items`, and valid indexed deliverables.
/// Returns human-readable refusal reasons when any invariant fails.
pub(crate) fn validate_plan(
    over: &Over<'_>,
    target: &DocTarget,
    items: &[DocItem],
    plan: &DocPlan,
) -> Vec<String> {
    let mut problems = Vec::new();
    if plan.pages.is_empty() {
        problems.push("plan has no pages; declare at least one page".to_owned());
        return problems;
    }

    let covered_set: BTreeSet<NodeKey> = items.iter().map(|i| i.key).collect();
    let valid_indexed: BTreeSet<NodeKey> = over
        .design()
        .deliverables()
        .iter()
        .filter(|d| d.key != target.key())
        .map(|d| d.key)
        .collect();

    if !target.is_folder() && plan.pages.len() != 1 {
        problems.push(format!(
            "single-file deliverable `{}` must plan exactly 1 page, found {}",
            target.primary_file(),
            plan.pages.len()
        ));
    }

    let mut seen_files = BTreeSet::new();
    let mut seen_ids = BTreeSet::new();
    let mut mapped_items = BTreeSet::new();
    let mut has_index_file = false;

    for page in &plan.pages {
        let Some(resolved) = target.resolve_page(&page.file) else {
            problems.push(format!(
                "planned file `{}` is invalid for deliverable `{}`; use a relative `.md` path inside the deliverable",
                page.file,
                target.primary_file()
            ));
            continue;
        };
        if !seen_files.insert(resolved.clone()) {
            problems.push(format!("planned file `{resolved}` appears more than once"));
        }
        if resolved == *target.primary_file() {
            has_index_file = true;
        }
        if page.title.trim().is_empty() {
            problems.push(format!("planned page `{}` has an empty title", page.file));
        }
        if page.sections.is_empty() {
            problems.push(format!("planned page `{}` has no sections", page.file));
        }

        validate_page_sections(
            page,
            &covered_set,
            &valid_indexed,
            &mut seen_ids,
            &mut mapped_items,
            &mut problems,
        );
    }

    if target.is_folder() && !has_index_file {
        problems.push(format!(
            "folder deliverable must include its index page `{}` in the plan",
            target.config().index_name
        ));
    }

    if target.config().coverage == DocCoverage::Complete {
        let missing: Vec<String> = items
            .iter()
            .filter(|item| !mapped_items.contains(&item.key))
            .map(|item| format!("`{}` ({})", item.label, item.key))
            .collect();
        if !missing.is_empty() {
            problems.push(format!(
                "complete coverage requires every covered `.fair` item to appear in at least one section; unmapped: {}",
                missing.join(", ")
            ));
        }
    } else if !items.is_empty() && mapped_items.is_empty() {
        problems.push(
            "selective coverage still requires tying at least one covered `.fair` item".to_owned(),
        );
    }

    problems
}

fn validate_page_sections(
    page: &PlannedPage,
    covered_set: &BTreeSet<NodeKey>,
    valid_indexed: &BTreeSet<NodeKey>,
    seen_ids: &mut BTreeSet<String>,
    mapped_items: &mut BTreeSet<NodeKey>,
    problems: &mut Vec<String>,
) {
    let mut seen_headings = BTreeSet::new();
    for section in &page.sections {
        if section.id.trim().is_empty() {
            problems.push(format!(
                "page `{}` has a section with an empty `id`",
                page.file
            ));
        } else if !seen_ids.insert(section.id.clone()) {
            problems.push(format!(
                "section id `{}` is duplicated across the plan",
                section.id
            ));
        }
        let heading = section.heading.trim();
        if heading.is_empty() || heading.parse::<Cell>().is_err() {
            problems.push(format!(
                "page `{}` section `{}` has an invalid heading `{heading}`",
                page.file, section.id
            ));
        } else if !seen_headings.insert(heading.to_owned()) {
            problems.push(format!(
                "page `{}` repeats heading `{heading}`; every section heading on a page must be unique",
                page.file
            ));
        }
        if section.items.is_empty() {
            problems.push(format!(
                "page `{}` section `{heading}` ties to zero `.fair` items; every section must tie back to at least one `.fair` item or indexed deliverable",
                page.file
            ));
        }
        for &key in &section.items {
            if covered_set.contains(&key) {
                mapped_items.insert(key);
            } else if !(page.is_index && valid_indexed.contains(&key)) {
                problems.push(format!(
                    "page `{}` section `{heading}` references unknown or out-of-scope node key `{key}`",
                    page.file
                ));
            }
        }
    }
}

/// Generates a stable lowercase slug unique within `used`.
pub(crate) fn unique_slug(raw: &str, used: &mut BTreeSet<String>) -> String {
    let base = slugify(raw);
    let base = if base.is_empty() {
        "section".to_owned()
    } else {
        base
    };
    if used.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}-{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn unique_heading(raw: &str, used: &mut BTreeSet<String>) -> String {
    let clean = raw.replace(['\t', '\n', '\r'], " ");
    let base = clean.trim();
    let base = if base.is_empty() { "Overview" } else { base };
    if used.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base} {n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn title_case(raw: &str) -> String {
    let words: Vec<String> = raw
        .split(|c: char| matches!(c, '_' | '-' | '/' | '.') || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(i, w)| {
            if i == 0 {
                let mut chars = w.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            } else {
                w.to_owned()
            }
        })
        .collect();
    if words.is_empty() {
        "Overview".to_owned()
    } else {
        words.join(" ")
    }
}

fn title_from_path(path: &RepoPath) -> String {
    title_from_rel(path.as_str())
}

fn title_from_rel(rel: &str) -> String {
    let stem = rel
        .rsplit('/')
        .next()
        .unwrap_or(rel)
        .strip_suffix(".md")
        .or_else(|| rel.rsplit('/').next().unwrap_or(rel).strip_suffix(".MD"))
        .unwrap_or(rel);
    if stem.eq_ignore_ascii_case("readme") || stem.eq_ignore_ascii_case("index") {
        "Documentation".to_owned()
    } else {
        title_case(stem)
    }
}
