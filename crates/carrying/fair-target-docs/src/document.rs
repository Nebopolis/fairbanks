use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, FindingKind, NodeKey, Outlined, PartKey, RepoPath};
use fair_lang::{Covering, DeliverableOf, HeadedFile};
use fair_layer::{
    Accepting, AfterLanding, Appendix, AtLanding, BriefText, Direction, Findings, Gone, HandEdit,
    Joins, LandKind, LandOver, Layer, LayerError, LayerFacts, Noted, Offered, OrderFacts, Over,
    PLAIN_PROSE_STYLE, Reads, ReadsEdits, RowAt, RowHead, RowKind, RunsTasks, Seen, Steps,
    TaskOver, Token, UnitKey, Units, Writing, WrittenOver,
};
use fair_ties::{TieRole, TiesEditing};

use crate::layout::Layout;
use crate::markdown::{Cut, renamed, states_value};
use crate::page::{PageText, page_text};
use crate::target::DocsFinding;

/// The row of a page the shared repository tracks that a cascade whose edit stands leaves behind the design, with the edit a run of the layer applies; a repeat's edit joins the open row's.
pub(crate) static DOC_BEHIND: RowKind = RowKind {
    head: fair_base::fixed!(RowHead, "doc-behind"),
    rechecked: false,
    land_opens: false,
    joins: Joins::Suggestion,
    written_over: WrittenOver::Applied,
    worker_judges: false,
    reviewer_closes: false,
    seen: Seen::ByPlace,
};

/// The row of a page whose deliverable the design removed while the page stays, since it changed after its last land; a land that writes the page closes it.
pub(crate) static DOC_UNCOVERED: RowKind = RowKind {
    head: fair_base::fixed!(RowHead, "doc-uncovered"),
    rechecked: false,
    land_opens: false,
    joins: Joins::Never,
    written_over: WrittenOver::Always,
    worker_judges: false,
    reviewer_closes: false,
    seen: Seen::ByPlace,
};

/// The lines of design one tile writes the prose of, with room to spare.
const ROOM: usize = 2000;

/// The appendix a carry's brief gives each section's design in.
static SECTION_DESIGN: Appendix = fair_base::fixed!(Appendix, "Section design");

/// What a carry's brief says of how a section is written, up to the rule a renamed heading is followed by.
const WRITE: &str = "\nEdit only the sentences a changed part or a person's edit requires, and leave every other line of the page as it is, except that a section the design removed comes out. Other sections either did not change or belong to other tasks. Hold a person's rewording close to verbatim, with only minor grammar and spelling corrections.\n\n\
Start each section with a level-2 heading, then its prose. Write each section from its design in the appendix Section design, which states the design and the code facts the page states. Start from the heading this brief gives it. You may rename and restructure the page's headings so the page reads as one whole: the land follows a renamed heading that ";

/// What a carry's brief says of how a section is written, after the rule a renamed heading is followed by.
const WRITE_ON: &str = ", and refuses a section whose heading it cannot follow. Where the code and the design differ, follow the design. Describe what the project does and how to use it, for a reader who never sees the .fair files: do not mention node keys, the .fair language or this task. Check every sentence against the design lines it comes from. State only what they say, and keep each name, state, limit and value exact. State the value of each constant a section covers as the design writes it. A duration may be in other units that come to the same time, such as `90 minutes` for `1h30m`.\n\n\
Say how settled each point is by the kind of text. Running text that explains the project says plainly when a point is not settled: an interim value is the one in use for now and may change, an open or unclear point is not decided yet, and a node that holds only under another option is what happens if that option is taken. Reference content, such as a table of fields, operations or constants, states the current behavior, the interim value included, without hedging.\n\n";

/// What a carry back's brief says of a page edit.
const BACK: &str = "A page edit may be headings and notes rather than finished prose. Read what the edit says about the project. A heading or a note that says something the design does not say becomes design: a node, or a section with its nodes, in a design file the page covers, placed where the page puts it. A rewording that means the same changes no design. A removed sentence removes design only when the edit clearly means the project no longer does what it said. \
The page's title and opening, above its first section, come from the sections below them and from the page's own line, which is not yours to edit: when an edit there means something no section's design says, ask what it means. The page's outline under .fair/docs/ holds the facts the page states, section by section under the same headings: an edit to it means what the same edit to the page means.\n";

/// The page's one layer: a worker writes each stale section's prose from what it says, and the land writes the page's rows in the ties table and its outline. Its shape is the page's [`Layout`].
pub(crate) struct Document {
    facts: LayerFacts,
}

impl Document {
    /// The layer `document`, which judges the page rows a person edits and alone writes them at a land, its worker stating none, and applies the edit a `doc-behind` row suggests.
    pub(crate) fn new() -> Document {
        let mut facts = LayerFacts::new(crate::target::DocsLayer::Document.name());
        facts.room = ROOM;
        facts.rows.judges = BTreeSet::from([TieRole::PAGE]);
        facts.applies = vec![&DOC_BEHIND];
        Document { facts }
    }
}

/// A task of the layer, over a page's layout.
type PageTask<'a> = TaskOver<'a, Layout>;

/// The layer's part of a carry's or a finish's brief.
fn carry_brief(task: &PageTask<'_>) -> Result<BriefText, LayerError> {
    let layout = task.shape();
    let page = layout.page();
    let design = task.over().design();
    let text = page_text(task.over().files(), page.file())?.unwrap_or_default();
    let cut = Cut::of(&text);
    let on_page = cut.headings();
    let mut brief = task.new_brief();
    let mut body = format!(
        "You write the page in prose from the design, in the file `{}` from the top of your workspace, which is the repository's root. The design's page line gives this path from `design/`, not from the folder of the file that declares it.\n",
        page.file()
    );
    let about = page.about();
    if about.is_empty() {
        body.push_str("The design says nothing more of whom it is for, so write for a developer who uses the project.\n");
    } else {
        let _ = writeln!(body, "The page is for this: {about}");
    }
    body.push_str("\nThe page is cut into sections at headings. A section starts at a level-2 heading and runs to the next heading of that level or above. Its head is its level-1 title and its opening, above its first section.\n\nWrite only these parts:\n");
    for key in task.facts().stale {
        if Layout::is_head(key) {
            let listed: Vec<String> = (layout.sections().iter())
                .map(|section| format!("`{}`", section.heading()))
                .collect();
            let _ = writeln!(
                body,
                "- Its head. Write a level-1 title and an opening of one to three sentences that says what the page covers. Its sections, in order: {}. Keep a title and opening that still fit them. A section of the page that none of them covers stays as it is, since a person may have added it.",
                listed.join(", ")
            );
            if !layout.removed().is_empty() {
                let gone: Vec<String> = (layout.removed().iter())
                    .map(|heading| format!("`{heading}`"))
                    .collect();
                let _ = writeln!(
                    body,
                    "  The design no longer says what the sections under these headings say, so take them out: {}.",
                    gone.join(", ")
                );
            }
            continue;
        }
        let Some(section) = layout.section(key) else {
            continue;
        };
        let heading = section.heading();
        let _ = write!(body, "- Section `{heading}`: {}. ", section.what(design));
        if on_page.contains(heading) {
            let _ = write!(body, "It is under the heading `{heading}`. ");
        } else {
            let _ = write!(
                body,
                "The page has no heading `{heading}` yet: add the section under that heading, where it fits the page. "
            );
        }
        let changed: Vec<String> = (section.keys().iter())
            .filter(|key| task.facts().changed.contains(&PartKey::Section(**key)))
            .map(|key| format!("`{}`", crate::layout::prose(design, *key)))
            .collect();
        if cut.under(heading.as_str()).trim().is_empty() {
            body.push_str("It is new: write it whole.\n");
        } else if changed.is_empty() {
            body.push_str("None of its design lines changed since it was written. Check its text against them, and fix only what is wrong.\n");
        } else {
            let _ = writeln!(
                body,
                "These parts changed: {}. Change only the sentences they make wrong or incomplete, and keep the rest of its text as it is.",
                changed.join(", ")
            );
        }
        body.push_str("  Its design is in the appendix Section design.\n");
        if !section.findings().is_empty() {
            body.push_str("  Its design ends with check findings. Write each finding in prose: say what the rule says, how the check shows it breaks (the step and the values), and the tied code with its file and line, so a reader sees the rule break and the lines it is tied to. Keep what a person added there, as for any edit.\n");
        }
        let section_text = format!("- Section `{heading}`:\n{}\n", section.body());
        SECTION_DESIGN
            .clone()
            .add_to(&mut brief, fair_base::CitedText::from(&section_text));
    }
    body.push_str(WRITE);
    body.push_str(TiesEditing::HEADING_FOLLOW_RULE);
    body.push_str(WRITE_ON);
    body.push_str(PLAIN_PROSE_STYLE);
    brief.push(fair_base::CitedText::from(&body));
    Ok(brief)
}

/// The layer's part of a carry back's brief.
fn back_brief(task: &PageTask<'_>) -> BriefText {
    let layout = task.shape();
    let design = task.over().design();
    let mut body = format!(
        "The edited page `{}` is a document in prose, and each section was written from the design it covers:\n",
        layout.page().file()
    );
    for section in (task.facts().stale.iter()).filter_map(|key| layout.section(key)) {
        let _ = writeln!(
            body,
            "- section `{}`: {}",
            section.heading(),
            section.what(design)
        );
    }
    body.push_str(BACK);
    let mut brief = task.new_brief();
    brief.push(fair_base::CitedText::from(&body));
    brief
}

/// What a carry's or a finish's page breaks: a missing page, a head with no title, a change of a section another task writes, and a section of the task with no heading the land follows, empty, or missing a constant's value as the design writes it.
fn problems(task: &PageTask<'_>, offered: &Offered<'_>) -> Result<Vec<String>, LayerError> {
    let layout = task.shape();
    let file = layout.page().file();
    let stale = task.facts().stale;
    let before = page_text(task.over().files(), file)?.unwrap_or_default();
    let after = if offered.changed().holds(file) {
        (offered.changed().read::<PageText>(file)?)
            .present()?
            .map_or_else(String::new, |PageText(text)| text)
    } else {
        before.clone()
    };
    let mut problems = Vec::new();
    if after.trim().is_empty() {
        problems.push(format!("{file} is missing; write it"));
        return Ok(problems);
    }
    let (was, now) = (Cut::of(&before), Cut::of(&after));
    if stale.iter().any(Layout::is_head) && !now.titled() {
        problems.push(format!("{file} has no title; write its head"));
    }
    let mut others: BTreeSet<String> = BTreeSet::new();
    for (side, other) in [(&was, &now), (&now, &was)] {
        for at in side.differing(other) {
            let Some(owner) = layout.owner(side, at) else {
                continue;
            };
            if !stale.contains(&owner) {
                let piece = &side.pieces()[at];
                others.insert(if piece.level <= 1 {
                    "its head".to_owned()
                } else {
                    format!("section `{}`", piece.heading)
                });
            }
        }
    }
    problems.extend(others.into_iter().map(|what| {
        format!("{file}: {what} is not this task's to write. The edit lands with the result, so check that it belongs")
    }));
    let headings = now.headings();
    let placed = task.over().pages_placed(&layout.rows(), Some(&headings));
    let rows: BTreeMap<NodeKey, &Cell> = placed.iter().map(|(node, at)| (*node, at)).collect();
    let design = task.over().design();
    for section in stale.iter().filter_map(|key| layout.section(key)) {
        let heading = section.heading();
        let placed = (section.keys().iter()).find_map(|key| rows.get(key).copied());
        let Some(placed) = placed.filter(|placed| headings.contains(placed)) else {
            problems.push(format!("{file}: section `{heading}` has no heading the land can follow; write it under the heading `{heading}`, or under one that {}", TiesEditing::HEADING_FOLLOW_RULE));
            continue;
        };
        let text = now.under(placed.as_str());
        if text.trim().is_empty() {
            problems.push(format!("{file}: section `{heading}` is empty; write it"));
            continue;
        }
        for key in section.keys() {
            let Some((node, stated)) = design.node(*key).zip(design.const_stated(*key)) else {
                continue;
            };
            if !(stated.literals.iter()).all(|literal| states_value(&text, literal)) {
                problems.push(format!(
                    "{file}: section `{heading}` does not state that `{}` is {stated}, as the design does",
                    node.label
                ));
            }
        }
    }
    Ok(problems)
}

impl Layer for Document {
    type Shape = Layout;
    type Form = HeadedFile;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedFile, Covering>,
    ) -> Result<Layout, LayerError> {
        Layout::of(over, own)
    }

    /// A page's head and each section of the parts it covers.
    fn units(&self, _: &Over<'_>, layout: &Layout, units: &mut Units) {
        layout.units(units);
    }

    fn steps(&self, direction: Direction) -> Steps<'_, Layout> {
        match direction {
            Direction::Carry | Direction::Finish | Direction::Back => Steps::judgement(),
            Direction::Import => Steps::none(),
        }
    }

    fn brief(&self, task: &PageTask<'_>) -> Result<BriefText, LayerError> {
        match task.facts().direction {
            Direction::Back => Ok(back_brief(task)),
            Direction::Carry | Direction::Finish | Direction::Import => carry_brief(task),
        }
    }

    /// Refuses a carry's or a finish's page for each of its [`problems`].
    fn accept(
        &self,
        task: &PageTask<'_>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if matches!(task.facts().direction, Direction::Carry | Direction::Finish) {
            for problem in problems(task, offered)? {
                out.refuse(fair_base::CitedText::from(&problem));
            }
        }
        Ok(())
    }

    /// A cascade whose whole edit stands leaves a page the shared repository tracks as it is: the units it moves the design past count as carried, and unless the page itself stands with the edit, a `doc-behind` row holds the edit that brings it in line.
    fn at_land(
        &self,
        land: &LandOver<'_, Layout>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let facts = land.facts();
        let layout = land.shape();
        if layout.refusal.is_some() {
            return Ok(());
        }
        let file = layout.page().file();
        let standing = facts.kind == LandKind::Cascade && facts.stands.whole;
        let tracked = match facts.shared {
            Some(shared) => shared.is_file(file)?,
            None => false,
        };
        if !standing || facts.behind.is_empty() || !tracked {
            return Ok(());
        }
        for unit in facts.behind {
            out.count_carried(unit.clone());
        }
        if facts.stands.paths.contains(file) {
            return Ok(());
        }
        let mut suggested = String::new();
        for key in facts.behind {
            if Layout::is_head(key) {
                suggested.push_str("Write the page's title and opening again for its sections. ");
            } else if let Some(section) = layout.section(key) {
                let _ = write!(
                    suggested,
                    "Under the heading `{}`, say what the design now says:\n{}\n",
                    section.heading(),
                    section.body()
                );
            }
        }
        let text = format!(
            "{} moves the design past {file}, which stays as it is since the edit stands. The row suggests the edit that writes it.",
            facts.change
        );
        let at = RowAt::Path(file.clone());
        let noted = Noted::new(
            &DOC_BEHIND,
            at,
            FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED),
            fair_base::said!(&text),
        );
        out.note(noted.suggesting(fair_base::CitedText::from(suggested.trim_end())));
        Ok(())
    }

    /// The page's rows in the ties table, each section's nodes under its heading, a heading the change or a person renamed followed: on the page, or on the outline where a person's edit of the outline alone lands, whose renamed headings rename the page's too. Then its outline in its part of the kept folder, under the headings those rows hold.
    fn after_land(
        &self,
        land: &LandOver<'_, Layout>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        let (layout, over, facts) = (land.shape(), land.over(), land.facts());
        if layout.refusal.is_some() {
            return Ok(());
        }
        let (file, outline) = (layout.page().file(), layout.page().outline());
        let by_hand = facts.kind == LandKind::Back;
        let edited = |path: &RepoPath| facts.edits.iter().any(|edit| edit.path() == path);
        let page_written = facts.written.contains(file) || edited(file);
        let outline_leads = by_hand && edited(outline) && !page_written;
        // A page no task wrote, as a tracked page an import counts carried, still holds the headings its rows follow.
        let followed = if outline_leads { outline } else { file };
        let text = page_text(over.files(), followed)?;
        let headings = text.map(|text| Cut::of(&text).headings());
        out.rows()
            .place_pages(&layout.rows(), headings.as_deref())?;
        let placed = layout.again(&out.rows().pages());
        if outline_leads {
            let page = page_text(over.files(), file)?.unwrap_or_default();
            if let Some(page) = renamed(&page, &layout.renames(&placed)) {
                out.write(file.clone(), &PageText(page))?;
            }
        }
        let text = placed.outline();
        if page_text(over.files(), outline)?.as_deref() != Some(text.as_str()) {
            out.write(outline.clone(), &PageText(text))?;
        }
        Ok(())
    }

    /// A `doc-uncovered` row of each file of the gone page the land leaves, which changed since its last land.
    fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError> {
        let row = |file: &RepoPath| {
            let text = format!(
                "{} removes the page's deliverable and leaves {file}, which changed since its last land. Change or remove the page by hand if it should go.",
                gone.change()
            );
            let at = RowAt::Path(file.clone());
            Noted::new(
                &DOC_UNCOVERED,
                at,
                FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED),
                fair_base::said!(&text),
            )
        };
        Ok(gone.left().iter().map(row).collect())
    }

    /// Reports a `docs.covers` finding when a page covers a part the design lacks.
    fn check(&self, _: &Over<'_>, layout: &Layout, found: &mut Findings) -> Result<(), LayerError> {
        if let Some(why) = &layout.refusal {
            found.finding(DocsFinding::Covers.declared(), why.clone());
        }
        Ok(())
    }

    /// The page's outline sections that state one of `parts`, as [`Layer::after_land`] writes them under the headings the page rows hold now.
    fn outline(&self, layout: &Layout, parts: &BTreeSet<PartKey>) -> Option<Outlined> {
        let (sections, states) = layout.outline_stating(parts)?;
        Some(Outlined {
            of: layout.page().file().clone(),
            sections,
            states,
        })
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<Layout>> {
        Some(self)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<Layout>> {
        Some(self)
    }
}

impl RunsTasks<Layout> for Document {
    /// Each section needs the code files the rows of its nodes name, of any deliverable, as a change writes them, so its prose states the code as it lands.
    fn order(
        &self,
        over: &Over<'_>,
        layout: &Layout,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let mut out = BTreeMap::new();
        for unit in facts.units {
            let Some(section) = layout.section(unit) else {
                continue;
            };
            let mut needs = BTreeSet::new();
            for node in section.keys() {
                needs.insert(Token::Part(PartKey::Section(*node)));
                needs.extend(
                    over.code_rows(*node)?
                        .map(|(path, _)| Token::Content(path.clone())),
                );
            }
            if !needs.is_empty() {
                let gives = BTreeSet::new();
                out.insert(unit.clone(), Reads { gives, needs });
            }
        }
        Ok(out)
    }
}

impl ReadsEdits<Layout> for Document {
    /// The sections a hand edit of the page or its outline changed, when each piece it changed lies in a section of the page or its head; none leaves the whole page to a worker's judgement.
    fn units_of_edit(
        &self,
        _: &Over<'_>,
        layout: &Layout,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        let Some(now) = edit.now::<PageText>()? else {
            return Ok(None);
        };
        let (Ok(Some(PageText(was))), Ok(Some(PageText(now)))) =
            (edit.was()?.present(), now.present())
        else {
            return Ok(None);
        };
        let (was, now) = (Cut::of(&was), Cut::of(&now));
        let mut units = BTreeSet::new();
        for (side, other) in [(&was, &now), (&now, &was)] {
            for at in side.differing(other) {
                let Some(owner) = layout.owner(side, at) else {
                    return Ok(None);
                };
                units.insert(owner);
            }
        }
        Ok((!units.is_empty()).then(|| units.into_iter().collect()))
    }
}
