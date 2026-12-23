use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, NodeKey, PartKey, RepoEntry, RepoPath};
use fair_lang::{CheckCode, Covering, DeliverableOf, Design, HeadedFile, Section};
use fair_layer::{LayerError, Over, PartRead, UnitKey, Units};

use crate::markdown::Cut;
use crate::page::Page;
use crate::target::FINDINGS;

/// The head's unit key.
static HEAD: UnitKey = fair_base::fixed!(UnitKey, "head");

/// How the node `key` reads in the prose a page is written from, which a page's reader reads and names nothing back from.
pub(crate) fn prose(design: &Design, key: NodeKey) -> String {
    (design.label(key)).map_or_else(
        || design.shown(key).cited().to_string(),
        ToString::to_string,
    )
}

/// A unit of a page: its head, its title and opening above its first section, or one section of the parts it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PageUnit {
    /// The title and opening.
    Head,
    /// The section of these parts.
    Section(PartKey),
}

impl PageUnit {
    /// Its key, the one place a page's unit key is built: a section's is its lead's part key, as that part shows.
    fn key(&self) -> UnitKey {
        match self {
            PageUnit::Head => HEAD.clone(),
            PageUnit::Section(lead) => UnitKey::of_part(lead),
        }
    }
}

/// One section of a page as the layer carries it: the language's section, its unit and its heading.
pub(crate) struct PageSection {
    key: UnitKey,
    /// The heading its nodes' page rows hold, or one made from its name.
    heading: Cell,
    section: Section,
    /// What it says: the section's design lines, then its findings block.
    body: String,
    /// The block of the findings of the check it shows, none where it shows none.
    findings: String,
}

impl PageSection {
    /// Its heading.
    pub(crate) fn heading(&self) -> &Cell {
        &self.heading
    }

    /// The nodes it states, in file and line order.
    pub(crate) fn keys(&self) -> &[NodeKey] {
        &self.section.keys
    }

    /// The design facts it says, then its nodes' notes, then the findings it shows, as its outline holds them.
    pub(crate) fn body(&self) -> &str {
        &self.body
    }

    /// The block of the check findings it shows, empty where it shows none.
    pub(crate) fn findings(&self) -> &str {
        &self.findings
    }

    /// What it covers, as a brief names it.
    pub(crate) fn what(&self, design: &Design) -> String {
        if let Some(node) = self.section.lead.node() {
            let name = prose(design, node);
            if (design.node(node)).is_some_and(|part| part.kind.is_section()) {
                format!("the section `{name}`")
            } else {
                format!("the node `{name}` and the nodes under it")
            }
        } else {
            format!("the {}, outside its sections", self.section.lead)
        }
    }
}

/// A page as the layer reads it at one revision, its shape: its head, then each section of the parts it covers in the design's order, each under the heading its nodes' page rows hold; or a refusal when a covered part is absent from the design. Only [`Layout::of`] makes one, and the engine reads it once per revision, so every read of a page's units goes through it.
pub(crate) struct Layout {
    page: Page,
    sections: Vec<PageSection>,
    /// Each heading a page row holds that states none of the sections' nodes: a section the design removed.
    removed: Vec<Cell>,
    /// Why the page has no sections: a covered part the design lacks.
    pub(crate) refusal: Option<fair_lang::FindingWords>,
}

impl Layout {
    /// The page `over` holds, which is `own`, each section of the parts it covers headed as its nodes' page rows place it; or a refusal naming the covered part the design lacks, without failing the plan.
    ///
    /// # Errors
    /// The page's rows do not read.
    pub(crate) fn of(
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedFile, Covering>,
    ) -> Result<Layout, LayerError> {
        let page = Page::of(over, own.ships());
        let shows = own.deliverable().checks(&FINDINGS);
        let sections = match over.design().sections(own.covered(), &over.notes()) {
            Ok(sections) => sections,
            Err(why) => {
                return Ok(Layout {
                    page,
                    sections: Vec::new(),
                    removed: Vec::new(),
                    refusal: Some(fair_base::OwnWords::words(&why)),
                });
            }
        };
        let mut blocks = Vec::new();
        for section in sections {
            let block = if shows.is_empty() {
                String::new()
            } else {
                findings_block(over, &shows, &section.keys)?
            };
            blocks.push((section, block));
        }
        Ok(Layout::headed(page, blocks, &over.pages()?))
    }

    /// The same sections, headed as the page rows `pages` place them.
    pub(crate) fn again(&self, pages: &[(NodeKey, &Cell)]) -> Layout {
        if let Some(refusal) = &self.refusal {
            return Layout {
                page: self.page.clone(),
                sections: Vec::new(),
                removed: Vec::new(),
                refusal: Some(refusal.clone()),
            };
        }
        let sections = (self.sections.iter())
            .map(|placed| (placed.section.clone(), placed.findings.clone()))
            .collect();
        Layout::headed(self.page.clone(), sections, pages)
    }

    /// `sections` of `page`, each with its findings block, each headed as its nodes' page rows `pages` place it, or by its name where none does.
    fn headed(page: Page, sections: Vec<(Section, String)>, pages: &[(NodeKey, &Cell)]) -> Layout {
        let rows: BTreeMap<NodeKey, &Cell> = pages.iter().copied().collect();
        let mut taken: BTreeSet<Cell> = BTreeSet::new();
        let mut placed = Vec::new();
        for (section, findings) in sections {
            let held = section.keys.iter().find_map(|key| rows.get(key).copied());
            let held = held.filter(|heading| !taken.contains(*heading)).cloned();
            let Some(heading) = held.or_else(|| made(&section.name.cited().to_string(), &taken))
            else {
                continue;
            };
            taken.insert(heading.clone());
            let body = if findings.is_empty() {
                section.body.clone()
            } else {
                format!("{}\n\n{findings}", section.body.trim_end())
            };
            placed.push(PageSection {
                key: PageUnit::Section(section.lead.clone()).key(),
                heading,
                section,
                body,
                findings,
            });
        }
        let sections = placed;
        let stated: BTreeSet<NodeKey> = (sections.iter())
            .flat_map(|s| s.keys().iter().copied())
            .collect();
        let mut held: BTreeMap<&Cell, bool> = BTreeMap::new();
        for (node, heading) in &rows {
            *held.entry(heading).or_default() |= stated.contains(node);
        }
        let removed = (held.into_iter())
            .filter(|(_, states)| !states)
            .map(|(heading, _)| heading.clone())
            .collect();
        Layout {
            page,
            sections,
            removed,
            refusal: None,
        }
    }

    /// The page.
    pub(crate) fn page(&self) -> &Page {
        &self.page
    }

    /// Its sections, in order.
    pub(crate) fn sections(&self) -> &[PageSection] {
        &self.sections
    }

    /// The section whose unit is `key`.
    pub(crate) fn section(&self, key: &UnitKey) -> Option<&PageSection> {
        self.sections.iter().find(|section| section.key == *key)
    }

    /// Whether `key` is the page's head.
    pub(crate) fn is_head(key: &UnitKey) -> bool {
        *key == HEAD
    }

    /// Each heading of its sections that `now`, its sections headed again, gives another, with that one.
    pub(crate) fn renames<'l>(&'l self, now: &'l Layout) -> BTreeMap<&'l str, &'l str> {
        (self.sections.iter())
            .filter_map(|was| {
                Some((
                    was.heading.as_str(),
                    now.section(&was.key)?.heading.as_str(),
                ))
            })
            .filter(|(was, now)| was != now)
            .collect()
    }

    /// The headings of the sections the design removed.
    pub(crate) fn removed(&self) -> &[Cell] {
        &self.removed
    }

    /// Its units, each writing the page, which stands as found before any carry reaches it: the head, which reads the page's line, stales on its list of sections and keeps the outline, which only the land writes; then each section, which reads its parts, stales on what it says and is as large as that.
    pub(crate) fn units(&self, units: &mut Units) {
        if self.refusal.is_some() || self.sections.is_empty() {
            return;
        }
        let page = RepoEntry::File(self.page.file().clone());
        let head = units.unit(HEAD.clone());
        head.read(PartKey::Section(self.page.key()), PartRead::Content)
            .write(page.clone())
            .land(RepoEntry::File(self.page.outline().clone()))
            .find(page.clone());
        for section in &self.sections {
            head.stale_on(&section.key);
        }
        for section in &self.sections {
            let unit = units.unit(section.key.clone());
            for part in section.section.parts() {
                unit.read(part, PartRead::Content);
            }
            unit.stale_on(&fair_base::Digest::of(section.body().as_bytes()))
                .write(page.clone())
                .find(page.clone())
                .sized(section.body().lines().count());
        }
    }

    /// The page rows the sections state: each node with its section's heading.
    pub(crate) fn rows(&self) -> Vec<(NodeKey, Cell)> {
        (self.sections.iter())
            .flat_map(|s| s.keys().iter().map(|key| (*key, s.heading.clone())))
            .collect()
    }

    /// The page's outline: each section under its heading, with what it says.
    pub(crate) fn outline(&self) -> String {
        outline_of(&self.sections)
    }

    /// The sections of its outline that state one of `parts`, with the parts they state; every section where `parts` holds the page's own. None where none states one.
    pub(crate) fn outline_stating(
        &self,
        parts: &BTreeSet<PartKey>,
    ) -> Option<(String, BTreeSet<PartKey>)> {
        let own = PartKey::Section(self.page.key());
        let whole = parts.contains(&own);
        let mut states = BTreeSet::new();
        if whole {
            states.insert(own);
        }
        let mut sections = Vec::new();
        for section in &self.sections {
            let asked: Vec<PartKey> = (section.section.parts().into_iter())
                .filter(|part| parts.contains(part))
                .collect();
            if whole || !asked.is_empty() {
                sections.push(section);
            }
            states.extend(asked);
        }
        (!sections.is_empty()).then(|| (outline_of(sections), states))
    }

    /// The unit that writes piece `at` of `cut`: the head for what is above the first section, else the section headed by the nearest heading at or above it; none where no section is, as one a person added.
    pub(crate) fn owner(&self, cut: &Cut<'_>, at: usize) -> Option<UnitKey> {
        if self.sections.is_empty() {
            return None;
        }
        let pieces = cut.pieces();
        if pieces[at].level <= 1 {
            return Some(PageUnit::Head.key());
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
            let headed = (self.sections.iter()).find(|s| s.heading.as_str() == piece.heading);
            if let Some(section) = headed {
                return Some(section.key.clone());
            }
        }
        None
    }
}

/// The block of the findings on `keys` that the page shows, each with the code its node's ties point at, or else the nearest enclosing node's that has any, empty where none is shown.
fn findings_block(
    over: &Over<'_>,
    shows: &BTreeSet<CheckCode>,
    keys: &[NodeKey],
) -> Result<String, LayerError> {
    let mut text = String::new();
    for key in keys {
        let lines: Vec<String> = over
            .found(*key, shows)
            .map(|line| line.replace('\n', " "))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let tied = tied_code(over, *key)?;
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

/// The tied code lines of the node `key`, or where it has no code row, of its nearest enclosing node that has one, each saying which node that is.
fn tied_code(over: &Over<'_>, key: NodeKey) -> Result<Vec<String>, LayerError> {
    let design = over.design();
    let enclosing = std::iter::successors(Some(key), |at| design.node(*at)?.parent);
    for at in enclosing {
        let from = if at == key {
            String::new()
        } else {
            let kind = design.node(at).map_or("node", |part| part.kind.name());
            format!(" (from the {kind} `{}`)", prose(design, at))
        };
        let mut tied: Vec<String> = (over.code_rows(at)?)
            .map(|(file, row)| tied_line(&from, file, &row))
            .collect();
        if !tied.is_empty() {
            tied.sort();
            tied.dedup();
            return Ok(tied);
        }
    }
    Ok(Vec::new())
}

/// One tied code line, led by `from`, the enclosing node it comes from: the file, the item the row names and the item's line where the reader gives one; a tie to a whole file names the file alone.
fn tied_line(from: &str, file: &RepoPath, row: &fair_ties::ResolvedRow<'_>) -> String {
    let mut text = format!("Tied code{from}: `{file}`");
    if let Some(item) = row.tie().item() {
        let _ = write!(text, " `{item}`");
    }
    if let Some(line) = row.item().and_then(|item| item.line()) {
        let _ = write!(text, " line {line}");
    }
    text
}

/// The outline of `sections`: each under its heading, with what it says.
fn outline_of<'s>(sections: impl IntoIterator<Item = &'s PageSection>) -> String {
    let mut text = String::new();
    for section in sections {
        let _ = write!(
            text,
            "## {}\n\n{}\n\n",
            section.heading,
            section.body().trim_end()
        );
    }
    text
}

/// A heading made from a section's name, none of `taken`: the name (with tabs and line breaks as spaces), or the name and a count.
fn made(name: &str, taken: &BTreeSet<Cell>) -> Option<Cell> {
    let cleaned = name.replace(['\t', '\n', '\r'], " ");
    let name = Some(cleaned.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or("Overview");
    (1..=taken.len() + 1).find_map(|n| {
        let text = if n == 1 {
            name.to_owned()
        } else {
            format!("{name} {n}")
        };
        text.parse::<Cell>()
            .ok()
            .filter(|cell| !taken.contains(cell))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_name_with_tabs_or_line_breaks_still_gets_a_heading() {
        let taken = BTreeSet::new();
        assert_eq!(
            made("Alpha\tBeta\nGamma\rDelta", &taken).map(|cell| cell.as_str().to_owned()),
            Some("Alpha Beta Gamma Delta".to_owned())
        );
        assert_eq!(
            made("\t\n\r", &taken).map(|cell| cell.as_str().to_owned()),
            Some("Overview".to_owned())
        );
    }
}
