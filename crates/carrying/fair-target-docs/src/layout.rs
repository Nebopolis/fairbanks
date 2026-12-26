//! Unified reading of a `deliver.page` deliverable (single Markdown file or multi-page folder)
//! into [`DocLayout`]: its resolved plan, covered `.fair` items, diagram facts, Project Doc
//! Catalog, units, opaque `page` ties, and outline generation.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, Digest, NodeKey, PartKey, RepoEntry, RepoPath};
use fair_lang::{Covering, DeliverableOf, Design, DocDiagrams, DocItem, HeadedTarget};
use fair_layer::{LayerError, Over, PartRead, UnitKey, Units};
use fair_ties::DocPlace;

use crate::dossier::{findings_for_keys, provisional};
use crate::links::{CatalogPage, DocCatalog};
use crate::markdown::Cut;
use crate::page::DocTarget;
use crate::plan::{DocPlan, PlannedPage, PlannedSection, seed_plan};
use crate::target::DocsFinding;

/// The head unit key for a single-file deliverable (title + opening above the first `##` section).
static HEAD: UnitKey = fair_base::fixed!(UnitKey, "head");

/// One resolved section inside a planned page, carrying its unit key, heading, tied `.fair`
/// items and findings block.
pub(crate) struct ResolvedSection {
    /// Unit key (used as the task unit in single-file mode).
    pub(crate) unit_key: UnitKey,
    /// Planned section metadata (`id`, `heading`, `items`, `summary`, `diagrams`, `cross_refs`).
    pub(crate) planned: PlannedSection,
    /// Heading cell for tie placement.
    pub(crate) heading: Cell,
    /// Check findings block for the items tied to this section (empty if none).
    pub(crate) findings: String,
    /// All `.fair` node keys (item keys + nested member keys) owned by this section.
    pub(crate) all_member_keys: Vec<NodeKey>,
}

/// One resolved Markdown page inside [`DocLayout`].
pub(crate) struct ResolvedPage {
    /// Unit key for this page as a whole (used in folder mode).
    pub(crate) unit_key: UnitKey,
    /// Plan-relative file string (for example `README.md` or `concepts/lifecycle.md`).
    pub(crate) rel: String,
    /// Repository path of this Markdown file.
    pub(crate) repo_path: RepoPath,
    /// Page title and index flag.
    pub(crate) planned: PlannedPage,
    /// Resolved sections in document order.
    pub(crate) sections: Vec<ResolvedSection>,
    states: OnceCell<PageStates>,
}

/// What the design's text states of a page, which makes the page stale and sizes it. The prover's answers are no part of it, so a plan asks for none.
struct PageStates {
    /// What is stated of each section, in the page's order.
    sections: Vec<SectionStates>,
    /// Combined digest over every section's text + diagram scaffolds + index catalog.
    digest: Digest,
    /// Approximate line size for tiling.
    lines: usize,
}

/// What the design's text states of one section.
struct SectionStates {
    /// Digest over its items, the holes they rest on, notes and findings.
    digest: Digest,
    /// Approximate `.fair` + notes + findings line count for tiling (excludes markdown fences).
    source_lines: usize,
}

/// Complete resolved layout of one `deliver.page` deliverable at one revision.
pub(crate) struct DocLayout {
    /// The design it was read from, which says what its items rest on once a page's text is asked.
    design: Design,
    /// Deliverable target, output mode, and config.
    pub(crate) target: DocTarget,
    /// Every covered `.fair` object/item visible under `reach` and not in `exclude`.
    pub(crate) items: Vec<DocItem>,
    /// Fast lookup from item key to index in `items`.
    item_index: BTreeMap<NodeKey, usize>,
    /// Structured diagram facts extracted from `.fair` for covered items.
    pub(crate) diagrams: DocDiagrams,
    /// Project-wide catalog of sibling Markdown pages.
    pub(crate) catalog: DocCatalog,
    /// Resolved pages (1 page in single-file mode, 1+ pages including root index in folder mode).
    pub(crate) pages: Vec<ResolvedPage>,
    /// Headings or file#heading cells previously tied in `meta/ties.tsv` whose nodes are all gone.
    pub(crate) removed: Vec<Cell>,
    /// Why the deliverable can have no page: its `covers` names a part absent from the design, or its folder's `index` no Markdown file.
    pub(crate) refusal: Option<(DocsFinding, fair_lang::FindingWords)>,
}

impl DocLayout {
    /// Reads one revision of `own` over `over` into a [`DocLayout`].
    pub(crate) fn of(
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocLayout, LayerError> {
        let target = DocTarget::of(over, own.ships());
        if let Some(why) = target.index_refusal() {
            return Ok(DocLayout::refused(over, target, (DocsFinding::Index, why)));
        }
        let config = target.config();
        let items = match over
            .design()
            .covered_items(own.covered(), &config.exclude, &over.notes())
        {
            Ok(items) => items,
            Err(why) => {
                let why = (DocsFinding::Covers, fair_base::OwnWords::words(&why));
                return Ok(DocLayout::refused(over, target, why));
            }
        };

        let item_index: BTreeMap<NodeKey, usize> = items
            .iter()
            .enumerate()
            .map(|(idx, item)| (item.key, idx))
            .collect();
        let covered_keys: BTreeSet<NodeKey> = item_index.keys().copied().collect();
        let diagrams = over.design().doc_diagrams(&covered_keys);
        let catalog = DocCatalog::of(over)?;
        let existing_ties = over.pages()?;

        // In folder mode, wait for `doc_map/plan.json` (unless existing folder ties are already
        // present) so `document` grows cleanly from `doc_map` with full page-to-index ordering.
        let plan = if let Some(mut saved) = DocPlan::read(over.files(), &target)? {
            if target.is_folder() {
                reconcile_folder_plan_with_ties(&target, over.files(), &existing_ties, &mut saved)?;
            }
            saved
        } else if target.is_folder()
            && !existing_ties.iter().any(|(_, cell)| {
                matches!(
                    DocPlace::parse(cell, true),
                    Some(DocPlace::FileHeading { .. })
                )
            })
        {
            DocPlan { pages: Vec::new() }
        } else {
            seed_plan(
                &target,
                &items,
                &diagrams,
                &catalog,
                &existing_ties,
                own.covered().parts(),
            )
        };

        let mut pages = Vec::with_capacity(plan.pages.len());
        let mut page_keys = BTreeSet::new();
        for planned_page in plan.pages {
            let Some(repo_path) = target.resolve_page(&planned_page.file) else {
                continue;
            };
            let spelled = page_unit_key(&planned_page.file);
            let unit_key = free_key(spelled, &planned_page.file, &mut page_keys);
            pages.push(resolve_page(
                over,
                &target,
                &items,
                &item_index,
                planned_page,
                (unit_key, repo_path),
            )?);
        }

        let stated_nodes: BTreeSet<NodeKey> = pages
            .iter()
            .flat_map(|p| p.sections.iter())
            .flat_map(|s| s.planned.items.iter().copied())
            .collect();
        let mut held: BTreeMap<&Cell, bool> = BTreeMap::new();
        for &(node, heading) in &existing_ties {
            *held.entry(heading).or_default() |= stated_nodes.contains(&node);
        }
        let removed: Vec<Cell> = held
            .into_iter()
            .filter(|(_, states)| !states)
            .map(|(cell, _)| cell.clone())
            .collect();

        Ok(DocLayout {
            design: over.design().clone(),
            target,
            items,
            item_index,
            diagrams,
            catalog,
            pages,
            removed,
            refusal: None,
        })
    }

    fn refused(
        over: &Over<'_>,
        target: DocTarget,
        why: (DocsFinding, fair_lang::FindingWords),
    ) -> DocLayout {
        DocLayout {
            design: over.design().clone(),
            target,
            items: Vec::new(),
            item_index: BTreeMap::new(),
            diagrams: DocDiagrams::default(),
            catalog: DocCatalog::default(),
            pages: Vec::new(),
            removed: Vec::new(),
            refusal: Some(why),
        }
    }

    /// Of `leftover`, files this layer wrote that no unit writes any more, the pages that left the plan; none where the folder has no plan.
    pub(crate) fn pages_dropped<'p>(
        &self,
        leftover: impl IntoIterator<Item = &'p RepoPath>,
    ) -> Vec<&'p RepoPath> {
        if !self.target.is_folder() || self.pages.is_empty() {
            return Vec::new();
        }
        (leftover.into_iter())
            .filter(|path| self.target.owns_markdown(path) && self.page_by_path(path).is_none())
            .collect()
    }

    /// The other deliverables' pages that `page` lists, whose changes make it stale and which it waits for: those of an index page.
    pub(crate) fn pages_listed(&self, page: &ResolvedPage) -> Vec<&CatalogPage> {
        if page.planned.is_index {
            self.catalog.listed_by(&self.target)
        } else {
            Vec::new()
        }
    }

    /// The headings of `page` the ties table places items under, those of items now gone included.
    pub(crate) fn headings_tied(
        &self,
        page: &ResolvedPage,
        ties: &[(NodeKey, &Cell)],
    ) -> BTreeSet<Cell> {
        (headings_by_node(self.target.is_folder(), &page.rel, ties).into_values())
            .flatten()
            .collect()
    }

    /// Looks up a covered [`DocItem`] by key.
    pub(crate) fn item(&self, key: NodeKey) -> Option<&DocItem> {
        self.item_index
            .get(&key)
            .and_then(|&idx| self.items.get(idx))
    }

    /// Whether `key` is the single-file head unit.
    pub(crate) fn is_head(key: &UnitKey) -> bool {
        *key == HEAD
    }

    /// Single-file page shortcut (first resolved page).
    pub(crate) fn single_page(&self) -> Option<&ResolvedPage> {
        (!self.target.is_folder())
            .then(|| self.pages.first())
            .flatten()
    }

    /// What a writer of `section` is to say: its items, each with all that its reader is shown to be open under it, notes and findings. The first read for a reader of internals decides every goal of the design.
    pub(crate) fn body_of(&self, section: &ResolvedSection) -> String {
        let open = |item: &DocItem| provisional(&self.design, self.target.key(), item);
        self.body_with(section, open).0
    }

    /// The text of `section` where `open` says what is open under an item, and its lines without fences.
    fn body_with(
        &self,
        section: &ResolvedSection,
        open: impl Fn(&DocItem) -> Vec<String>,
    ) -> (String, usize) {
        let mut body = String::new();
        let mut source_lines = 0usize;
        for item in (section.planned.items.iter()).filter_map(|&key| self.item(key)) {
            let written = item.written.trim_end();
            source_lines += written.lines().count().max(1);
            let _ = writeln!(body, "```fair\n{written}\n```");
            for open in open(item) {
                source_lines += open.lines().count().max(1);
                let _ = writeln!(body, "Provisional: {open}");
            }
            for note in &item.notes {
                source_lines += note.lines().count().max(1);
                let _ = writeln!(body, "{note}");
            }
        }
        if !section.findings.is_empty() {
            source_lines += section.findings.lines().count();
            let _ = write!(body, "\n{}", section.findings);
        }
        (body, source_lines.max(1))
    }

    fn states<'l>(&self, page: &'l ResolvedPage) -> &'l PageStates {
        page.states.get_or_init(|| self.stated_of(page))
    }

    fn stated_of(&self, page: &ResolvedPage) -> PageStates {
        let config = self.target.config();
        let mut digest_buf = format!(
            "{}\n{}\n{}\n",
            config.digest_key(),
            page.planned.title,
            page.rel
        );
        let mut sections = Vec::with_capacity(page.sections.len());
        for section in &page.sections {
            let (body, source_lines) =
                self.body_with(section, |item| self.design.holes_under(item));

            // Include diagram scaffolds in staleness digest when enabled.
            if config.diagrams == crate::page::DocDiagramsMode::Auto {
                let keys: BTreeSet<NodeKey> = section.planned.items.iter().copied().collect();
                for scaffold in crate::mermaid::scaffolds_for(&self.diagrams, Some(&keys)) {
                    digest_buf.push_str(&scaffold.source);
                }
            }
            digest_buf.push_str(section.heading.as_str());
            digest_buf.push('\n');
            digest_buf.push_str(&body);
            sections.push(SectionStates {
                digest: Digest::of(body.as_bytes()),
                source_lines,
            });
        }

        if page.planned.is_index {
            digest_buf.push_str(&DocCatalog::digest_of(&self.pages_listed(page)).to_string());
        }
        PageStates {
            digest: Digest::of(digest_buf.as_bytes()),
            lines: sections.iter().map(|states| states.source_lines).sum(),
            sections,
        }
    }

    /// Finds a section across all pages by its unit key.
    pub(crate) fn section_by_unit(
        &self,
        key: &UnitKey,
    ) -> Option<(&ResolvedPage, &ResolvedSection)> {
        for page in &self.pages {
            for section in &page.sections {
                if section.unit_key == *key {
                    return Some((page, section));
                }
            }
        }
        None
    }

    /// Finds a page in folder mode by its page unit key.
    pub(crate) fn page_by_unit(&self, key: &UnitKey) -> Option<&ResolvedPage> {
        self.pages.iter().find(|p| p.unit_key == *key)
    }

    /// Finds a page by its repository path.
    pub(crate) fn page_by_path(&self, path: &RepoPath) -> Option<&ResolvedPage> {
        self.pages.iter().find(|p| p.repo_path == *path)
    }

    /// Registers units for the `document` layer:
    /// - Single-file mode: `head` + one unit per planned section (with `outline.md` owned by land).
    /// - Folder mode: one unit per planned Markdown file (with `outline.md` owned by the index).
    pub(crate) fn units(&self, units: &mut Units) {
        if self.refusal.is_some() || self.pages.is_empty() {
            return;
        }
        let outline = RepoEntry::File(self.target.outline_path().clone());

        if self.target.is_folder() {
            let plan_unit = fair_base::fixed!(UnitKey, "plan");
            let doc_map = crate::target::DocsLayer::DocMap.name();
            for page in &self.pages {
                let states = self.states(page);
                let unit = units.unit(page.unit_key.clone());
                let file_entry = RepoEntry::File(page.repo_path.clone());
                unit.read(PartKey::Section(self.target.key()), PartRead::Content)
                    .write(file_entry.clone())
                    .find(file_entry)
                    .stale_on(&states.digest)
                    .sized(states.lines.max(1))
                    .wait_on(doc_map.clone(), plan_unit.clone());
                if page.planned.is_index {
                    unit.land(outline.clone());
                }
                for section in &page.sections {
                    for &member in &section.all_member_keys {
                        unit.read(PartKey::Section(member), PartRead::Content);
                    }
                }
            }
            return;
        }

        // Single-file mode: head + per-section units.
        let Some(page) = self.pages.first() else {
            return;
        };
        let file_entry = RepoEntry::File(page.repo_path.clone());
        let head = units.unit(HEAD.clone());
        head.read(PartKey::Section(self.target.key()), PartRead::Content)
            .write(file_entry.clone())
            .land(outline)
            .find(file_entry.clone());
        if self.target.config().kind.is_hub() || !self.target.config().indexes.is_empty() {
            head.stale_on(&DocCatalog::digest_of(
                &self.catalog.listed_by(&self.target),
            ));
        }
        for section in &page.sections {
            head.stale_on(&section.unit_key);
        }
        for (section, states) in page.sections.iter().zip(&self.states(page).sections) {
            let unit = units.unit(section.unit_key.clone());
            for &member in &section.all_member_keys {
                unit.read(PartKey::Section(member), PartRead::Content);
            }
            if page.planned.is_index {
                unit.stale_on(&DocCatalog::digest_of(&self.pages_listed(page)));
            }
            unit.stale_on(&states.digest)
                .write(file_entry.clone())
                .find(file_entry.clone())
                .sized(states.source_lines);
        }
    }

    /// Opaque `page` tie rows implied by this layout (`(NodeKey, Cell)`).
    pub(crate) fn rows(&self) -> Vec<(NodeKey, Cell)> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for page in &self.pages {
            for section in &page.sections {
                let Some(place) =
                    DocPlace::new(self.target.is_folder(), &page.rel, section.heading.as_str())
                else {
                    continue;
                };
                let Some(cell) = place.to_cell() else {
                    continue;
                };
                for &key in &section.planned.items {
                    if seen.insert((key, cell.clone())) {
                        out.push((key, cell.clone()));
                    }
                }
            }
        }
        out
    }

    /// Renders `outline.md` of the layer's kept folder across all pages and sections.
    pub(crate) fn outline(&self) -> String {
        let mut text = String::new();
        for page in &self.pages {
            for section in &page.sections {
                let head = self.outline_head(page, section);
                let _ = write!(
                    text,
                    "## {head}\n\n{}\n\n",
                    self.body_of(section).trim_end()
                );
            }
        }
        text
    }

    /// The heading of `section` of `page` in the outline.
    fn outline_head(&self, page: &ResolvedPage, section: &ResolvedSection) -> String {
        if self.target.is_folder() {
            format!("{}#{}", page.rel, section.heading)
        } else {
            section.heading.as_str().to_owned()
        }
    }

    /// Renders the outline sections stating at least one part in `parts`.
    pub(crate) fn outline_stating(
        &self,
        parts: &BTreeSet<PartKey>,
    ) -> Option<(String, BTreeSet<PartKey>)> {
        let own = PartKey::Section(self.target.key());
        let whole = parts.contains(&own);
        let mut states = BTreeSet::new();
        if whole {
            states.insert(own);
        }
        let is_folder_root_item = |item: &DocItem| {
            item.group_hint.as_deref().is_none_or(|hint| {
                hint == item.folder.to_string()
                    || item
                        .folder
                        .names()
                        .last()
                        .is_some_and(|n| n.as_str() == hint)
            })
        };
        let folders_with_root_items: BTreeSet<fair_base::FolderPath> = self
            .items
            .iter()
            .filter(|item| is_folder_root_item(item))
            .map(|item| item.folder.clone())
            .collect();
        let mut text = String::new();
        for page in &self.pages {
            for section in &page.sections {
                let mut asked: Vec<PartKey> = section
                    .all_member_keys
                    .iter()
                    .map(|k| PartKey::Section(*k))
                    .filter(|p| parts.contains(p))
                    .collect();
                for &item_key in &section.planned.items {
                    if let Some(item) = self.item(item_key) {
                        let folder_part = PartKey::Folder(item.folder.clone());
                        if parts.contains(&folder_part)
                            && (is_folder_root_item(item)
                                || !folders_with_root_items.contains(&item.folder))
                        {
                            asked.push(folder_part);
                        }
                    }
                }
                if whole || !asked.is_empty() {
                    let head = self.outline_head(page, section);
                    let _ = write!(
                        text,
                        "## {head}\n\n{}\n\n",
                        self.body_of(section).trim_end()
                    );
                }
                states.extend(asked);
            }
        }
        (!text.is_empty()).then_some((text, states))
    }

    /// Maps piece `at` of `cut` (from `file`) to the owning [`UnitKey`] for edit/scope checking.
    pub(crate) fn owner(&self, file: &RepoPath, cut: &Cut<'_>, at: usize) -> Option<UnitKey> {
        if self.target.is_folder() {
            return self.page_by_path(file).map(|p| p.unit_key.clone());
        }
        let page = self.pages.first()?;
        if page.sections.is_empty() {
            return None;
        }
        let pieces = cut.pieces();
        if pieces[at].level <= 1 {
            return Some(HEAD.clone());
        }
        let mut level = pieces[at].level + 1;
        for piece in pieces[..=at].iter().rev() {
            if piece.level <= 1 {
                break;
            }
            if piece.level >= level {
                continue;
            }
            level = piece.level;
            if let Some(section) = page
                .sections
                .iter()
                .find(|s| s.heading.as_str() == piece.heading)
            {
                return Some(section.unit_key.clone());
            }
        }
        None
    }

    /// Re-projects this layout using the updated opaque `page` ties `pages` after a land.
    pub(crate) fn with_ties(&self, pages_ties: &[(NodeKey, &Cell)]) -> String {
        let is_folder = self.target.is_folder();
        let mut text = String::new();
        for page in &self.pages {
            let tied = headings_by_node(is_folder, &page.rel, pages_ties);
            for (section, heading) in page.sections.iter().zip(headings_now(page, &tied)) {
                let file = if is_folder {
                    format!("{}#", page.rel)
                } else {
                    String::new()
                };
                let body = self.body_of(section);
                let _ = write!(text, "## {file}{heading}\n\n{}\n\n", body.trim_end());
            }
        }
        text
    }

    /// Heading renames between `self` and updated `pages_ties` (for single-file outline edits).
    pub(crate) fn renames(&self, pages_ties: &[(NodeKey, &Cell)]) -> BTreeMap<&str, Cell> {
        let Some(page) = self.pages.first() else {
            return BTreeMap::new();
        };
        let tied = headings_by_node(false, &page.rel, pages_ties);
        (page.sections.iter().zip(headings_now(page, &tied)))
            .filter(|(section, now)| section.heading != *now)
            .map(|(section, now)| (section.heading.as_str(), now))
            .collect()
    }

    /// Human-readable description of the items covered by `section`.
    pub(crate) fn describe_section(design: &Design, section: &ResolvedSection) -> String {
        let names: Vec<String> = section
            .planned
            .items
            .iter()
            .map(|&key| {
                let name = design.label(key).map_or_else(
                    || design.shown(key).cited().to_string(),
                    ToString::to_string,
                );
                format!("`{name}`")
            })
            .collect();
        if names.is_empty() {
            "index content".to_owned()
        } else {
            names.join(", ")
        }
    }
}

fn resolve_page(
    over: &Over<'_>,
    target: &DocTarget,
    items: &[DocItem],
    item_index: &BTreeMap<NodeKey, usize>,
    planned: PlannedPage,
    (unit_key, repo_path): (UnitKey, RepoPath),
) -> Result<ResolvedPage, LayerError> {
    let shows = &target.config().findings;
    let mut sections = Vec::with_capacity(planned.sections.len());
    let mut unit_keys = BTreeSet::new();
    for planned_section in &planned.sections {
        let heading = planned_section
            .heading
            .trim()
            .parse::<Cell>()
            .or_else(|_| "Overview".parse::<Cell>())
            .map_err(|err| LayerError::malformed(repo_path.clone(), err))?;
        let mut all_member_keys = Vec::new();

        for &key in &planned_section.items {
            if let Some(&idx) = item_index.get(&key) {
                all_member_keys.extend(items[idx].member_keys.iter().copied());
            } else {
                all_member_keys.push(key);
            }
        }
        all_member_keys.sort();
        all_member_keys.dedup();

        let findings = if shows.is_empty() {
            String::new()
        } else {
            findings_for_keys(over, shows, &all_member_keys)?
        };

        let spelled = section_unit_key(planned_section);
        let unit_key = free_key(spelled, &planned_section.id, &mut unit_keys);
        sections.push(ResolvedSection {
            unit_key,
            planned: planned_section.clone(),
            heading,
            findings,
            all_member_keys,
        });
    }

    let rel = planned.file.clone();
    Ok(ResolvedPage {
        unit_key,
        rel,
        repo_path,
        planned,
        sections,
        states: OnceCell::new(),
    })
}

fn section_unit_key(section: &PlannedSection) -> UnitKey {
    if let Some(first_key) = section.items.iter().min() {
        let raw = format!("sec-{first_key}");
        if let Ok(key) = raw.parse::<UnitKey>() {
            return key;
        }
    }
    let clean = format!("sec-{}", section.id);
    clean
        .parse::<UnitKey>()
        .unwrap_or(fair_base::fixed!(UnitKey, "section"))
}

fn page_unit_key(rel: &str) -> UnitKey {
    let slug: String = rel
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!("page-{slug}")
        .parse::<UnitKey>()
        .unwrap_or(fair_base::fixed!(UnitKey, "page"))
}

/// `key`, or where `taken` holds it, `key` told apart by the digest of `name`, which a key can hold whatever `name` holds; no two units of one page or folder share a key.
fn free_key(key: UnitKey, name: &str, taken: &mut BTreeSet<UnitKey>) -> UnitKey {
    let mut free = key;
    while !taken.insert(free.clone()) {
        free = format!("{free}-{}", Digest::of(name.as_bytes()))
            .parse()
            .unwrap_or(free);
    }
    free
}

fn reconcile_folder_plan_with_ties(
    target: &DocTarget,
    files: &dyn fair_base::Files,
    existing_ties: &[(NodeKey, &Cell)],
    plan: &mut DocPlan,
) -> Result<(), LayerError> {
    for page in &mut plan.pages {
        let tied = headings_by_node(true, &page.file, existing_ties);
        if tied.is_empty() {
            continue;
        }
        let Some(repo_path) = target.resolve_page(&page.file) else {
            continue;
        };
        let Some(live_text) = crate::page::page_text(files, &repo_path)? else {
            continue;
        };
        let live_headings: BTreeSet<Cell> = Cut::of(&live_text).headings().into_iter().collect();
        // A heading one section has, or took, is no other's.
        let mut taken: BTreeSet<Cell> = (page.sections.iter())
            .filter_map(|section| section.heading.trim().parse().ok())
            .collect();
        for section in &mut page.sections {
            let planned_live = section
                .heading
                .trim()
                .parse::<Cell>()
                .is_ok_and(|c| live_headings.contains(&c));
            if planned_live {
                continue;
            }
            let free = (section.items.iter())
                .filter_map(|key| tied.get(key))
                .flatten()
                .find(|heading| live_headings.contains(heading) && !taken.contains(heading));
            if let Some(heading) = free {
                taken.insert(heading.clone());
                section.heading = heading.as_str().to_owned();
            }
        }
    }
    Ok(())
}

/// The headings `ties` place each node under on the page `rel`.
fn headings_by_node(
    is_folder: bool,
    rel: &str,
    ties: &[(NodeKey, &Cell)],
) -> BTreeMap<NodeKey, BTreeSet<Cell>> {
    let mut by_node: BTreeMap<NodeKey, BTreeSet<Cell>> = BTreeMap::new();
    for &(node, cell) in ties {
        let heading = match DocPlace::parse(cell, is_folder) {
            Some(DocPlace::Heading(heading)) => heading,
            Some(DocPlace::FileHeading { file, heading }) if file.to_string() == rel => heading,
            Some(DocPlace::FileHeading { .. }) | None => continue,
        };
        by_node.entry(node).or_default().insert(heading);
    }
    by_node
}

/// The heading each section of `page` stands under by `tied`, in order: its own while an item of it is tied there, else one its items are tied to that no other section has.
fn headings_now(page: &ResolvedPage, tied: &BTreeMap<NodeKey, BTreeSet<Cell>>) -> Vec<Cell> {
    let mut taken: BTreeSet<&Cell> = page.sections.iter().map(|s| &s.heading).collect();
    (page.sections.iter())
        .map(|section| {
            let own: BTreeSet<&Cell> = (section.planned.items.iter())
                .filter_map(|key| tied.get(key))
                .flatten()
                .collect();
            if own.contains(&section.heading) {
                return section.heading.clone();
            }
            let Some(&free) = own.iter().find(|heading| !taken.contains(**heading)) else {
                return section.heading.clone();
            };
            taken.insert(free);
            free.clone()
        })
        .collect()
}
