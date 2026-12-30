//! The `document` layer: drafts and maintains GitHub-ready Markdown files (single pages and
//! multi-page folders with indexes), validates constants, GFM links/anchors, Mermaid diagrams,
//! and opaque item-level ties, runs post-generation editorial polish (`Audits` critic +
//! whole-doc consolidator), and supports full carry-back (`Direction::Back`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{Cell, FindingKind, NodeKey, Outlined, PartKey, Plainly, RepoPath, Tier};
use fair_lang::{Covering, DeliverableOf, HeadedTarget};
use fair_layer::{
    Accepting, AfterLanding, Appendix, AtLanding, AuditPolicy, Audits, BriefText, CriticFinding,
    Direction, Findings, Gone, HandEdit, Joins, LandKind, LandOver, Layer, LayerError, LayerFacts,
    Noted, Offered, OrderFacts, Over, PLAIN_PROSE_STYLE, Reads, ReadsEdits, RowAt, RowHead,
    RowKind, RunsTasks, Seen, Steps, TaskOver, TaskWhy, Token, UnitKey, Units, Writing,
    WrittenOver,
};
use fair_ties::{DocPlace, TieRole};

use crate::dossier::{
    render_catalog_appendix, render_code_and_cli_appendix, render_diagrams_appendix,
    render_items_appendix,
};
use crate::layout::{DocLayout, ResolvedPage};
use crate::links::validate_links;
use crate::markdown::{Cut, hygiene_problems, renamed, states_value};
use crate::mermaid::validate_mermaid_blocks;
use crate::page::{DocCoverage, DocKind, PageText, existing_markdown_files, page_text};
use crate::target::{DocsFinding, DocsLayer};

/// Row opened when a standing cascade leaves a tracked doc behind the design.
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

/// Row opened when a deliverable is removed while its human-modified file stays on disk.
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

/// Line budget per drafting tile.
const ROOM: usize = 2_000;

/// Brief appendices carrying deterministic factual dossiers.
static ITEM_SPECS: Appendix = fair_base::fixed!(Appendix, "Item specifications");
static DIAGRAM_SCAFFOLDS: Appendix = fair_base::fixed!(Appendix, "Mermaid diagram scaffolds");
static CODE_AND_CLI: Appendix = fair_base::fixed!(Appendix, "Code and CLI surface");
static DOC_CATALOG: Appendix = fair_base::fixed!(Appendix, "Project documentation catalog");

/// Publication-grade GitHub Markdown writing rules shared by writer, critic, and consolidator.
const DOC_CRAFT_RULES: &str = "\
Write GitHub-Flavored Markdown that reads as well as or better than hand-written prose by a staff engineer:\n\
- Lead with the reader's goal and mental model, never a mechanical field-by-field dump of `.fair` declarations.\n\
- Choose natural, reader-facing `##` headings (never raw `.fair` identifiers such as `next_item` or `r_list_bounded`).\n\
- Describe what the project does and how to use it for a reader who never sees `.fair` files: never mention node keys, `.fair` syntax, or host-internal paths.\n\
- Use concrete examples, crisp tables for reference data (options, states, constants, errors), and GitHub Alerts (`> [!NOTE]`, `> [!WARNING]`) sparingly when a trap really matters.\n\
- Include Mermaid diagrams (` ```mermaid `) where visual flow, state transitions, or architecture boundaries genuinely beat prose. Quote flowchart labels that contain parentheses or brackets (`id[\"Label (info)\"]`).\n\
- Link to sibling pages and exact `#anchor` headings from the Project documentation catalog using relative paths instead of repeating explanations.\n\
- Keep every name, state, limit, default, and constant value exact. A duration may use any equivalent units (such as `90 minutes` or `1h30m` for `90m`).\n\
- In explanatory prose, state plainly when a point is interim, open, or conditional; in reference tables, state current behavior directly without hedging.\n\n";

/// Editorial critic rubric for post-generation whole-doc polish.
const EDITORIAL_CRITIC_RUBRIC: &str = "\
Review the documentation as a senior technical editor and staff engineer checking for publication quality.\n\
\n\
What to flag (and nothing else):\n\
1. Prose craft and voice: stiff or mechanical phrasing, AI filler words, passive constructions, spec-dump paragraphs that merely recite fields/types instead of explaining concepts clearly, walls of text, or awkward transitions between sections.\n\
2. Structure and reader flow: confusing section order, raw `.fair` identifier headings, missing high-level mental model or concrete usage example, or duplicated explanations across sections or sibling pages.\n\
3. Cross-references and navigation: places where prose duplicates a sibling page instead of linking to it with a descriptive relative Markdown link, missing index entries, or weak link labels.\n\
4. Diagrams: dense state-machine, architecture, or interaction prose that a clean Mermaid diagram from the scaffolds would clarify immediately, OR cluttered/inaccurate diagrams whose labels drift from the prose.\n\
5. Factual accuracy: any mismatch with the `.fair` item specifications, constant values, tied Rust APIs, or CLI `--help` surface.\n\
\n\
If the documentation already reads cleanly, accurately, and naturally like strong hand-written technical prose, call `submit` with zero findings.\n";

/// Carry-back brief instructions for human edits to Markdown docs or outlines.
const BACK_RULES: &str = "\
A documentation edit may be finished prose, rough notes, renamed headings, updated tables, or edited Mermaid diagrams.\n\
- Determine whether the edit changes what the project does, its limits, its states/transitions, its API/CLI contract, or its invariants.\n\
- If the edit is purely rewording, tightening prose, improving clarity, or polishing formatting without changing behavior, leave `.fair` unchanged so the person's wording stands.\n\
- If the edit changes a value, rule, state transition, type, or capability, update the tied `.fair` item(s) accurately (or add new `.fair` item(s) when the edit introduces new behavior).\n\
- A removed sentence removes `.fair` behavior only when the edit clearly means the project no longer does what it said.\n";

/// The `document` layer: drafts, validates, polishes (`Audits`), and carries back Markdown docs.
pub(crate) struct Document {
    facts: LayerFacts,
}

impl Document {
    /// Creates `document` ordered after `doc_map`, judging and allowing worker-stated `page` ties,
    /// with a strong-tier editorial critic and `doc-behind` application.
    pub(crate) fn new() -> Document {
        let mut facts = LayerFacts::new(DocsLayer::Document.name());
        facts.tier = Some(Tier::STANDARD);
        facts.critic_tier = Some(Tier::STRONG);
        facts.upstream = vec![DocsLayer::DocMap.name()];
        facts.room = ROOM;
        facts.rows.judges = BTreeSet::from([TieRole::PAGE]);
        facts.rows.states = BTreeSet::from([TieRole::PAGE]);
        facts.takes_findings = true;
        facts.reads_covered_inputs = true;
        facts.applies = vec![&DOC_BEHIND];
        Document { facts }
    }
}

type DocTask<'a> = TaskOver<'a, DocLayout>;

impl Layer for Document {
    type Shape = DocLayout;
    type Form = HeadedTarget;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedTarget, Covering>,
    ) -> Result<DocLayout, LayerError> {
        DocLayout::of(over, own)
    }

    fn units(&self, _: &Over<'_>, layout: &DocLayout, units: &mut Units) {
        layout.units(units);
    }

    fn steps(&self, direction: Direction) -> Steps<'_, DocLayout> {
        match direction {
            Direction::Carry | Direction::Finish | Direction::Back => Steps::judgement(),
            Direction::Import => Steps::none(),
        }
    }

    fn brief(&self, task: &DocTask<'_>) -> Result<BriefText, LayerError> {
        match task.facts().direction {
            Direction::Back => back_brief(task),
            Direction::Carry | Direction::Finish | Direction::Import => carry_brief(task),
        }
    }

    fn accept(
        &self,
        task: &DocTask<'_>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !matches!(task.facts().direction, Direction::Carry | Direction::Finish) {
            return Ok(());
        }
        let problems = check_submission(task, offered)?;
        for problem in problems {
            out.refuse(fair_base::CitedText::from(&problem));
        }
        Ok(())
    }

    fn at_land(
        &self,
        land: &LandOver<'_, DocLayout>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let (facts, layout) = (land.facts(), land.shape());
        if layout.refusal.is_some() {
            return Ok(());
        }
        // On a carry-back whose edits change no `.fair` design (pure prose polish or rewording),
        // count edited doc units carried so the follow-on cascade preserves the person's wording.
        if facts.kind == LandKind::Back
            && !facts.edits.is_empty()
            && land.over().design().changes(facts.before).is_empty()
        {
            for unit in facts.tasked {
                out.count_carried(unit.clone());
            }
        }
        let standing = facts.kind == LandKind::Cascade && facts.stands.whole;
        if !standing || facts.behind.is_empty() {
            return Ok(());
        }
        let primary = layout.target.primary_file();
        let tracked = match facts.shared {
            Some(shared) => shared.is_file(primary)?,
            None => false,
        };
        if !tracked {
            return Ok(());
        }
        for unit in facts.behind {
            out.count_carried(unit.clone());
        }
        if facts.stands.paths.contains(primary) {
            return Ok(());
        }
        let suggested = build_behind_suggestion(layout, facts.behind);
        let text = format!(
            "{} moves the design past {primary}, which stays as it is since the edit stands. The row suggests the edit that brings it in line.",
            facts.change
        );
        let noted = Noted::new(
            &DOC_BEHIND,
            RowAt::Path(primary.clone()),
            FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED),
            fair_base::said!(&text),
        );
        out.note(noted.suggesting(fair_base::CitedText::from(suggested.trim_end())));
        Ok(())
    }

    fn after_land(
        &self,
        land: &LandOver<'_, DocLayout>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        let (layout, over, facts) = (land.shape(), land.over(), land.facts());
        if layout.refusal.is_some() {
            return Ok(());
        }
        let outline_path = layout.target.outline_path();
        if layout.target.is_folder() {
            let rows = if facts.kind == LandKind::Back {
                resolve_folder_back_ties(over, layout)?
            } else {
                layout.rows()
            };
            out.rows().place_pages(&rows, None)?;
            // A page this layer wrote goes when it leaves the plan. Every other file of the folder is somebody else's.
            if facts.kind != LandKind::Back {
                for page in layout.pages_dropped(facts.leftover) {
                    out.remove(page.clone());
                }
            }
            let current_pages: Vec<(NodeKey, Cell)> = out
                .rows()
                .pages()
                .into_iter()
                .map(|(n, c)| (n, c.clone()))
                .collect();
            let borrowed: Vec<(NodeKey, &Cell)> =
                current_pages.iter().map(|(n, c)| (*n, c)).collect();
            let text = if facts.kind == LandKind::Back {
                layout.with_ties(&borrowed)
            } else {
                layout.outline()
            };
            if page_text(over.files(), outline_path)?.as_deref() != Some(text.as_str()) {
                out.write(outline_path.clone(), &PageText(text))?;
            }
            return Ok(());
        }

        // Single-file mode: preserve explicit worker-stated ties pointing to live headings,
        // fall back to layout/rename-following for untied covered items, and sync outline.md.
        let file = layout.target.primary_file();
        let by_hand = facts.kind == LandKind::Back;
        let edited = |path: &RepoPath| facts.edits.iter().any(|edit| edit.path() == path);
        let page_written = facts.written.contains(file) || edited(file);
        let outline_leads = by_hand && edited(outline_path) && !page_written;
        let followed = if outline_leads { outline_path } else { file };
        let live_text = page_text(over.files(), followed)?.unwrap_or_default();
        let live_headings: BTreeSet<Cell> = Cut::of(&live_text).headings().into_iter().collect();

        if outline_leads {
            let heading_vec: Vec<Cell> = live_headings.iter().cloned().collect();
            out.rows()
                .place_pages(&layout.rows(), Some(heading_vec.as_slice()))?;
            let current_pages: Vec<(NodeKey, Cell)> = out
                .rows()
                .pages()
                .into_iter()
                .map(|(n, c)| (n, c.clone()))
                .collect();
            let borrowed: Vec<(NodeKey, &Cell)> =
                current_pages.iter().map(|(n, c)| (*n, c)).collect();
            let renames = layout.renames(&borrowed);
            let page = page_text(over.files(), file)?.unwrap_or_default();
            if let Some(updated) = renamed(&page, &renames) {
                out.write(file.clone(), &PageText(updated))?;
            }
            let outline_text = layout.with_ties(&borrowed);
            if page_text(over.files(), outline_path)?.as_deref() != Some(outline_text.as_str()) {
                out.write(outline_path.clone(), &PageText(outline_text))?;
            }
            return Ok(());
        }

        let final_rows = resolve_single_file_land_ties(over, layout, &live_headings)?;
        let heading_vec: Vec<Cell> = live_headings.iter().cloned().collect();
        // If every row already targets a live heading (for example worker-stated natural prose
        // headings), write them verbatim (`headings = None`) so no edit-distance rule rejects them.
        let all_live = final_rows
            .iter()
            .all(|(_, heading)| live_headings.contains(heading));
        let follow = (!all_live && !heading_vec.is_empty()).then_some(heading_vec.as_slice());
        out.rows().place_pages(&final_rows, follow)?;

        let current_pages = out.rows().pages();
        let outline_text = layout.with_ties(&current_pages);
        if page_text(over.files(), outline_path)?.as_deref() != Some(outline_text.as_str()) {
            out.write(outline_path.clone(), &PageText(outline_text))?;
        }
        Ok(())
    }

    fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError> {
        let row = |file: &RepoPath| {
            let text = format!(
                "{} removes the documentation deliverable and leaves {file}, which changed since its last land. Update or remove the file by hand if it should go.",
                gone.change()
            );
            Noted::new(
                &DOC_UNCOVERED,
                RowAt::Path(file.clone()),
                FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED),
                fair_base::said!(&text),
            )
        };
        Ok(gone.left().iter().map(row).collect())
    }

    fn check(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        if let Some((what, why)) = &layout.refusal {
            found.finding(what.declared(), why.clone());
            return Ok(());
        }
        // Check live Markdown files for broken links or malformed Mermaid blocks.
        let existing = existing_markdown_files(over.files(), &layout.target)?;
        for path in existing {
            let Some(text) = page_text(over.files(), &path)? else {
                continue;
            };
            for link_err in validate_links(&path, &text, over.files(), &BTreeMap::new())? {
                found.finding(DocsFinding::Link.declared(), fair_base::said!(&link_err));
            }
            for diagram_err in validate_mermaid_blocks(path.as_str(), &text) {
                found.finding(
                    DocsFinding::Diagram.declared(),
                    fair_base::said!(&diagram_err),
                );
            }
        }
        Ok(())
    }

    fn outline(&self, layout: &DocLayout, parts: &BTreeSet<PartKey>) -> Option<Outlined> {
        let (sections, states) = layout.outline_stating(parts)?;
        Some(Outlined {
            of: layout.target.primary_file().clone(),
            sections,
            states,
        })
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<DocLayout>> {
        Some(self)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<DocLayout>> {
        Some(self)
    }

    fn audits(&self) -> Option<&dyn Audits<DocLayout>> {
        Some(self)
    }
}

impl RunsTasks<DocLayout> for Document {
    /// Orders doc units after tied code files, orders index/overview pages after the sibling
    /// pages they index, and orders folder index pages after non-index topic pages in the folder.
    fn order(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let mut out = BTreeMap::new();
        let content = |page: &crate::links::CatalogPage| Token::Content(page.path.clone());

        if layout.target.is_folder() {
            let topic_paths: Vec<RepoPath> = layout
                .pages
                .iter()
                .filter(|p| !p.planned.is_index)
                .map(|p| p.repo_path.clone())
                .collect();
            for unit in facts.units {
                let Some(page) = layout.page_by_unit(unit) else {
                    continue;
                };
                let mut needs = BTreeSet::new();
                for section in &page.sections {
                    for &member in &section.all_member_keys {
                        needs.insert(Token::Part(PartKey::Section(member)));
                        needs.extend(
                            over.code_rows(member)?
                                .map(|(path, _)| Token::Content(path.clone())),
                        );
                    }
                }
                if page.planned.is_index {
                    for topic in &topic_paths {
                        needs.insert(Token::Content(topic.clone()));
                    }
                }
                needs.extend(layout.pages_listed(page).into_iter().map(content));
                if !needs.is_empty() {
                    out.insert(
                        unit.clone(),
                        Reads {
                            gives: BTreeSet::new(),
                            needs,
                        },
                    );
                }
            }
            return Ok(out);
        }

        // Single-file mode: each section waits on tied code files; head & index sections wait on
        // indexed sibling pages.
        for unit in facts.units {
            let mut needs = BTreeSet::new();
            if DocLayout::is_head(unit) {
                let listed = layout.catalog.listed_by(&layout.target);
                needs.extend(listed.into_iter().map(content));
            } else if let Some((page, section)) = layout.section_by_unit(unit) {
                for &member in &section.all_member_keys {
                    needs.insert(Token::Part(PartKey::Section(member)));
                    needs.extend(
                        over.code_rows(member)?
                            .map(|(path, _)| Token::Content(path.clone())),
                    );
                }
                needs.extend(layout.pages_listed(page).into_iter().map(content));
            }
            if !needs.is_empty() {
                out.insert(
                    unit.clone(),
                    Reads {
                        gives: BTreeSet::new(),
                        needs,
                    },
                );
            }
        }
        Ok(out)
    }
}

impl ReadsEdits<DocLayout> for Document {
    fn addition_carries_back(
        &self,
        _: &Over<'_>,
        layout: &DocLayout,
        _: &UnitKey,
        path: &RepoPath,
    ) -> Result<bool, LayerError> {
        Ok(layout.target.owns_markdown(path))
    }

    fn units_of_edit(
        &self,
        _: &Over<'_>,
        layout: &DocLayout,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        if layout.target.is_folder() {
            if let Some(page) = layout.page_by_path(edit.path()) {
                return Ok(Some(vec![page.unit_key.clone()]));
            }
            return Ok(None);
        }
        let Some(now) = edit.now::<PageText>()? else {
            return Ok(None);
        };
        let (Ok(Some(PageText(was))), Ok(Some(PageText(now)))) =
            (edit.was()?.present(), now.present())
        else {
            return Ok(None);
        };
        let (was_cut, now_cut) = (Cut::of(&was), Cut::of(&now));
        let mut units = BTreeSet::new();
        for (side, other) in [(&was_cut, &now_cut), (&now_cut, &was_cut)] {
            for at in side.differing(other) {
                let Some(owner) = layout.owner(edit.path(), side, at) else {
                    return Ok(None);
                };
                units.insert(owner);
            }
        }
        Ok((!units.is_empty()).then(|| units.into_iter().collect()))
    }
}

impl Audits<DocLayout> for Document {
    fn audits(&self, _over: &Over<'_>, layout: &DocLayout) -> bool {
        layout.target.config().polish && layout.refusal.is_none() && !layout.pages.is_empty()
    }

    fn policy(&self) -> AuditPolicy {
        AuditPolicy::ONE_PASS
    }

    fn consolidator_path(&self, over: &Over<'_>, layout: &DocLayout, path: &RepoPath) -> bool {
        layout.page_by_path(path).is_some() && over.files().is_file(path).unwrap_or(false)
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let config = layout.target.config();
        let mut body = format!(
            "Editorial review of documentation `{}` (pass {pass}).\n\n\
            This session is strictly read-only with an empty write grant. Do not edit any files or submit tie changes.\n",
            layout.target.primary_file()
        );
        if !config.about.is_empty() {
            let _ = writeln!(body, "Audience and purpose: {}", config.about);
        }
        let _ = writeln!(
            body,
            "Genre: `{}` — {}",
            config.kind.as_str(),
            config.kind.guidance()
        );
        body.push_str("\nDocumentation files to review:\n");
        for page in &layout.pages {
            let _ = writeln!(body, "- `{}`", page.repo_path);
        }
        body.push('\n');
        body.push_str(EDITORIAL_CRITIC_RUBRIC);
        body.push('\n');
        body.push_str(PLAIN_PROSE_STYLE);
        body.push_str(
            "\nReporting findings:\n\
            - For each editorial or factual improvement, call `finding` with kind `concrete edit needed`, the primary Markdown file path in `node`, any additional Markdown file paths in `targets`, and a specific rewrite, diagram refinement, or cross-reference fix in `suggested`.\n\
            - Never target `.fair/` or `design/` files.\n",
        );

        brief.push(fair_base::CitedText::from(&body));
        attach_whole_doc_appendices(over, layout, brief)?;
        Ok(())
    }

    fn consolidator_brief(
        &self,
        over: &Over<'_>,
        layout: &DocLayout,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let mut body = format!(
            "Polish the documentation `{}` by applying the editorial findings below (pass {pass}).\n\n\
            Write grant (edit ONLY these Markdown files):\n",
            layout.target.primary_file()
        );
        for path in files {
            let _ = writeln!(body, "- `{path}`");
        }
        body.push_str("\nEditorial findings to address:\n");
        for (idx, finding) in findings.iter().enumerate() {
            let cited: Vec<String> = finding.files.iter().map(|p| format!("`{p}`")).collect();
            let _ = write!(
                body,
                "{}. [{}] {}",
                idx + 1,
                cited.join(", "),
                Plainly(&finding.text)
            );
            let suggested = Plainly(&finding.suggested).to_string();
            if !suggested.is_empty() {
                let _ = write!(body, " Suggested improvement: {suggested}");
            }
            body.push('\n');
        }
        body.push('\n');
        body.push_str(DOC_CRAFT_RULES);
        body.push_str(PLAIN_PROSE_STYLE);
        body.push_str(
            "\nHard gates enforced on submission:\n\
            - Keep every constant value exact (equivalent duration units accepted).\n\
            - Keep every `#anchor` link and relative cross-page/file link valid.\n\
            - Keep every ```` ```mermaid ```` diagram syntactically valid for GitHub.\n\
            - If you rename a `##` heading to read more naturally in single-file mode, update its `page` ties through the `ties` tool (`role: \"page\"`, `heading: \"<New Heading>\"`) so every covered `.fair` item stays tied.\n\
            - Leave each section that no covered item is tied to as it stands: a person wrote it.\n\
            - Keep exactly one `#` H1 title per file and never cite `.fair/` host paths or raw node keys.\n",
        );

        brief.push(fair_base::CitedText::from(&body));
        attach_whole_doc_appendices(over, layout, brief)?;
        Ok(())
    }
}

fn attach_whole_doc_appendices(
    over: &Over<'_>,
    layout: &DocLayout,
    brief: &mut BriefText,
) -> Result<(), LayerError> {
    let all_items: Vec<&fair_lang::DocItem> = layout.items.iter().collect();
    let specs = render_items_appendix(over, &all_items, &layout.target.config().findings)?;
    if !specs.is_empty() {
        ITEM_SPECS
            .clone()
            .add_to(brief, fair_base::CitedText::from(&specs));
    }
    let diagrams = render_diagrams_appendix(&layout.target, &layout.diagrams, None);
    if !diagrams.is_empty() {
        DIAGRAM_SCAFFOLDS
            .clone()
            .add_to(brief, fair_base::CitedText::from(&diagrams));
    }
    let code_cli = render_code_and_cli_appendix(over, &all_items)?;
    if !code_cli.is_empty() {
        CODE_AND_CLI
            .clone()
            .add_to(brief, fair_base::CitedText::from(&code_cli));
    }
    let paths: Vec<&RepoPath> = if layout.target.is_folder() {
        layout.pages.iter().map(|page| &page.repo_path).collect()
    } else {
        vec![layout.target.primary_file()]
    };
    let catalog = render_catalog_appendix(&paths, &layout.target, &layout.catalog);
    if !catalog.is_empty() {
        DOC_CATALOG
            .clone()
            .add_to(brief, fair_base::CitedText::from(&catalog));
    }
    Ok(())
}

fn carry_brief(task: &DocTask<'_>) -> Result<BriefText, LayerError> {
    let layout = task.shape();
    let over = task.over();
    let config = layout.target.config();
    let mut brief = task.new_brief();

    if layout.target.is_folder() {
        return folder_carry_brief(task, &mut brief);
    }

    let file = layout.target.primary_file();
    let text = page_text(over.files(), file)?.unwrap_or_default();
    let cut = Cut::of(&text);
    let on_page = cut.headings();
    let Some(page) = layout.single_page() else {
        return Ok(brief);
    };

    let mut body = format!(
        "Write the documentation page in `{file}` from the top of your workspace (the repository root).\n"
    );
    if config.about.is_empty() {
        body.push_str("Audience: a developer or user learning and using this project.\n");
    } else {
        let _ = writeln!(body, "Audience and purpose: {}", config.about);
    }
    let _ = writeln!(
        body,
        "Genre: `{}` — {}",
        config.kind.as_str(),
        config.kind.guidance()
    );
    let _ = writeln!(body, "Coverage: `{}`.", config.coverage.as_str());
    body.push_str("\nWrite only these parts:\n");

    let mut stale_items: Vec<&fair_lang::DocItem> = Vec::new();
    let mut stale_keys = BTreeSet::new();
    write_single_page_stale_list(
        task,
        page,
        &cut,
        &on_page,
        &mut body,
        &mut stale_items,
        &mut stale_keys,
    );

    body.push_str(
        "\nHeadings and opaque item ties:\n\
        - You may choose natural, human-readable `##` headings instead of raw `.fair` names.\n\
        - Whenever you use a heading different from the current heading listed above, state a `page` tie for each item placed under that heading via the `ties` tool (`role: \"page\"`, `node: \"<item key or name>\"`, `heading: \"<Exact Heading Text>\"`).\n\
        - Edit only the parts listed above (leaving untouched sections intact).\n\n",
    );
    body.push_str(DOC_CRAFT_RULES);
    body.push_str(PLAIN_PROSE_STYLE);
    brief.push(fair_base::CitedText::from(&body));

    attach_scoped_appendices(over, layout, &[file], &stale_items, &stale_keys, &mut brief)?;
    Ok(brief)
}

fn write_single_page_stale_list<'a>(
    task: &'a DocTask<'_>,
    page: &'a crate::layout::ResolvedPage,
    cut: &Cut<'_>,
    on_page: &[Cell],
    body: &mut String,
    stale_items: &mut Vec<&'a fair_lang::DocItem>,
    stale_keys: &mut BTreeSet<NodeKey>,
) {
    let layout = task.shape();
    let over = task.over();
    for key in task.facts().stale {
        if DocLayout::is_head(key) {
            let headings: Vec<String> = page
                .sections
                .iter()
                .map(|s| format!("`{}`", s.heading))
                .collect();
            let _ = writeln!(
                body,
                "- Page head (`#` title and 1-3 sentence opening). Planned sections: {}. Keep any person-added sections intact.",
                headings.join(", ")
            );
            if !layout.removed.is_empty() {
                let gone: Vec<String> = layout.removed.iter().map(|h| format!("`{h}`")).collect();
                let _ = writeln!(
                    body,
                    "  Remove sections whose `.fair` items were deleted: {}.",
                    gone.join(", ")
                );
            }
            continue;
        }
        let Some((_, section)) = layout.section_by_unit(key) else {
            continue;
        };
        let heading = &section.heading;
        let _ = write!(
            body,
            "- Section `{heading}` (covers {}): ",
            DocLayout::describe_section(over.design(), section)
        );
        if on_page.contains(heading) {
            let _ = write!(body, "currently under `## {heading}`. ");
        } else {
            let _ = write!(body, "new section — add it where it fits the reader flow. ");
        }
        let changed: Vec<String> = section
            .all_member_keys
            .iter()
            .filter(|k| task.facts().changed.contains(&PartKey::Section(**k)))
            .map(|k| {
                let name = over.design().label(*k).map_or_else(
                    || over.design().shown(*k).cited().to_string(),
                    ToString::to_string,
                );
                format!("`{name}`")
            })
            .collect();
        if cut.under(heading.as_str()).trim().is_empty() {
            body.push_str("Write it fresh.\n");
        } else if changed.is_empty() {
            body.push_str("Verify against the specifications and fix only what drifted.\n");
        } else {
            let _ = writeln!(
                body,
                "Changed items: {}. Update what changed and keep standing wording close to verbatim.",
                changed.join(", ")
            );
        }
        if !section.findings.is_empty() {
            body.push_str(
                "  Explain each check finding in prose: the rule, how it breaks, and the tied code file and line.\n",
            );
        }
        for &item_key in &section.planned.items {
            if stale_keys.insert(item_key)
                && let Some(item) = layout.item(item_key)
            {
                stale_items.push(item);
            }
        }
    }
}

fn folder_carry_brief(task: &DocTask<'_>, brief: &mut BriefText) -> Result<BriefText, LayerError> {
    let layout = task.shape();
    let over = task.over();
    let config = layout.target.config();
    let mut body = format!(
        "Write the Markdown documentation pages for folder `{}` from the top of your workspace.\n",
        layout
            .target
            .folder()
            .map_or("", fair_base::RepoDir::path_text)
    );
    if !config.about.is_empty() {
        let _ = writeln!(body, "Audience and purpose: {}", config.about);
    }
    let _ = writeln!(
        body,
        "Genre: `{}` — {}\n",
        config.kind.as_str(),
        config.kind.guidance()
    );

    let mut stale_items = Vec::new();
    let mut stale_keys = BTreeSet::new();
    let mut asked: Vec<&RepoPath> = Vec::new();
    let existing_ties = over.pages()?;

    body.push_str("Pages to write in this task:\n");
    for unit in task.facts().stale {
        let Some(page) = layout.page_by_unit(unit) else {
            continue;
        };
        asked.push(&page.repo_path);
        let role = if page.planned.is_index {
            "index page"
        } else {
            "topic page"
        };
        let _ = writeln!(
            body,
            "- `{}` ({role}, title `# {}`)",
            page.repo_path, page.planned.title
        );
        for section in &page.sections {
            let _ = write!(
                body,
                "  - `## {}` (covers {})",
                section.heading,
                DocLayout::describe_section(over.design(), section)
            );
            if !section.planned.summary.is_empty() {
                let _ = write!(body, ": {}", section.planned.summary);
            }
            body.push('\n');
            if !section.planned.cross_refs.is_empty() {
                let _ = writeln!(
                    body,
                    "    Planned cross-references: {}",
                    section.planned.cross_refs.join(", ")
                );
            }
            for &item_key in &section.planned.items {
                if stale_keys.insert(item_key)
                    && let Some(item) = layout.item(item_key)
                {
                    stale_items.push(item);
                }
            }
        }
        let planned: BTreeSet<&Cell> = page.sections.iter().map(|s| &s.heading).collect();
        for gone in layout.headings_tied(page, &existing_ties) {
            if !planned.contains(&gone) {
                let _ = writeln!(body, "  - Remove `## {gone}`: the plan no longer has it.");
            }
        }
    }

    body.push_str(
        "\nA person may have added other `##` sections to these pages. Leave each as it stands.\n\n",
    );
    body.push_str(DOC_CRAFT_RULES);
    body.push_str(PLAIN_PROSE_STYLE);
    brief.push(fair_base::CitedText::from(&body));

    attach_scoped_appendices(over, layout, &asked, &stale_items, &stale_keys, brief)?;
    Ok(brief.clone())
}

fn attach_scoped_appendices(
    over: &Over<'_>,
    layout: &DocLayout,
    pages: &[&RepoPath],
    items: &[&fair_lang::DocItem],
    keys: &BTreeSet<NodeKey>,
    brief: &mut BriefText,
) -> Result<(), LayerError> {
    let specs = render_items_appendix(over, items, &layout.target.config().findings)?;
    if !specs.is_empty() {
        ITEM_SPECS
            .clone()
            .add_to(brief, fair_base::CitedText::from(&specs));
    }
    let diagrams = render_diagrams_appendix(&layout.target, &layout.diagrams, Some(keys));
    if !diagrams.is_empty() {
        DIAGRAM_SCAFFOLDS
            .clone()
            .add_to(brief, fair_base::CitedText::from(&diagrams));
    }
    let code_cli = render_code_and_cli_appendix(over, items)?;
    if !code_cli.is_empty() {
        CODE_AND_CLI
            .clone()
            .add_to(brief, fair_base::CitedText::from(&code_cli));
    }
    let catalog = render_catalog_appendix(pages, &layout.target, &layout.catalog);
    if !catalog.is_empty() {
        DOC_CATALOG
            .clone()
            .add_to(brief, fair_base::CitedText::from(&catalog));
    }
    Ok(())
}

fn back_brief(task: &DocTask<'_>) -> Result<BriefText, LayerError> {
    let layout = task.shape();
    let over = task.over();
    let mut body = format!(
        "A person edited the documentation deliverable `{}`.\n\nEdited areas and their tied `.fair` items:\n",
        layout.target.primary_file()
    );

    let mut tied_items = Vec::new();
    let mut seen = BTreeSet::new();
    for unit in task.facts().stale {
        if layout.target.is_folder() {
            if let Some(page) = layout.page_by_unit(unit) {
                let _ = writeln!(body, "- file `{}`:", page.repo_path);
                for section in &page.sections {
                    let _ = writeln!(
                        body,
                        "  - section `{}`: {}",
                        section.heading,
                        DocLayout::describe_section(over.design(), section)
                    );
                    for &key in &section.planned.items {
                        if seen.insert(key)
                            && let Some(item) = layout.item(key)
                        {
                            tied_items.push(item);
                        }
                    }
                }
            }
        } else if let Some((_, section)) = layout.section_by_unit(unit) {
            let _ = writeln!(
                body,
                "- section `{}`: {}",
                section.heading,
                DocLayout::describe_section(over.design(), section)
            );
            for &key in &section.planned.items {
                if seen.insert(key)
                    && let Some(item) = layout.item(key)
                {
                    tied_items.push(item);
                }
            }
        }
    }
    body.push('\n');
    body.push_str(BACK_RULES);
    let mut brief = task.new_brief();
    brief.push(fair_base::CitedText::from(&body));
    let specs = render_items_appendix(over, &tied_items, &BTreeSet::new())?;
    if !specs.is_empty() {
        ITEM_SPECS
            .clone()
            .add_to(&mut brief, fair_base::CitedText::from(&specs));
    }
    Ok(brief)
}

/// Validates a `Carry`, `Finish`, or `Consolidate` submission mechanically:
/// titles, headings, opaque ties, section ownership, constants, GFM links/anchors, Mermaid
/// syntax, and Markdown hygiene.
fn check_submission(task: &DocTask<'_>, offered: &Offered<'_>) -> Result<Vec<String>, LayerError> {
    let layout = task.shape();
    let is_consolidate = task.facts().why.contains(&TaskWhy::Consolidate);
    if layout.target.is_folder() {
        return check_folder_submission(task, offered, is_consolidate);
    }
    check_single_file_submission(task, offered, is_consolidate)
}

fn check_single_file_submission(
    task: &DocTask<'_>,
    offered: &Offered<'_>,
    is_consolidate: bool,
) -> Result<Vec<String>, LayerError> {
    let layout = task.shape();
    let file = layout.target.primary_file();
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
    if (is_consolidate || stale.iter().any(DocLayout::is_head)) && !now.titled() {
        problems.push(format!("{file} has no `#` title; write its head"));
    }

    // Section-scope isolation applies to regular incremental carries, not whole-doc consolidators.
    if !is_consolidate {
        check_untouched_sections(layout, file, &was, &now, stale, &mut problems);
    }
    if let Some(page) = layout.single_page() {
        let mut own = own_headings(task, page)?;
        let followed = (task.over()).pages_placed(&layout.rows(), Some(&was.headings()));
        own.extend(followed.into_iter().map(|(_, heading)| heading));
        check_persons_sections(file, &own, (&was, &now), &mut problems);
    }

    let headings_list = now.headings();
    let heading_set: BTreeSet<Cell> = headings_list.iter().cloned().collect();

    // Collect worker-stated `page` ties (if any) and validate that each named heading exists.
    let mut stated_by_node: BTreeMap<NodeKey, Vec<Cell>> = BTreeMap::new();
    for row in offered.stated() {
        if row.removes() {
            continue;
        }
        if let Some((node, heading)) = stated_page_heading(row.tie(), layout.target.key()) {
            if heading_set.contains(&heading) {
                stated_by_node.entry(node).or_default().push(heading);
            } else {
                problems.push(format!(
                    "{file}: stated `page` tie for node `{node}` names heading `{heading}`, which does not exist in `{file}`"
                ));
            }
        }
    }

    // Check sections covered by this task (all sections during consolidation).
    let placed_fallback = task
        .over()
        .pages_placed(&layout.rows(), Some(&headings_list));
    let fallback_by_node: BTreeMap<NodeKey, &Cell> =
        placed_fallback.iter().map(|(n, c)| (*n, c)).collect();

    if let Some(page) = layout.single_page() {
        let sections_to_check: Vec<_> = if is_consolidate {
            page.sections.iter().collect()
        } else {
            stale
                .iter()
                .filter_map(|key| layout.section_by_unit(key).map(|(_, s)| s))
                .collect()
        };
        let selective = layout.target.config().coverage == DocCoverage::Selective;
        let mut matched_any = false;
        for section in &sections_to_check {
            if check_single_section_content(
                layout,
                file,
                &now,
                &heading_set,
                &stated_by_node,
                &fallback_by_node,
                section,
                selective,
                &mut problems,
            ) {
                matched_any = true;
            }
        }
        if selective && !sections_to_check.is_empty() && !matched_any && stated_by_node.is_empty() {
            problems.push(format!(
                "{file}: selective documentation must still cover and tie at least one covered `.fair` item"
            ));
        }
    }

    // Whole-file length and hygiene, Mermaid validation, and GFM link/anchor validation.
    problems.extend(length_problem(layout, file, &after));
    problems.extend(hygiene_problems(file.as_str(), &after));
    problems.extend(validate_mermaid_blocks(file.as_str(), &after));
    let overrides = BTreeMap::from([(file.clone(), after)]);
    problems.extend(validate_links(
        file,
        &overrides[file],
        offered.files(),
        &overrides,
    )?);

    Ok(problems)
}

/// Why `text` is too long for the page `file` of its kind, if it is.
fn length_problem(layout: &DocLayout, file: &RepoPath, text: &str) -> Option<String> {
    let most = layout.target.config().kind.most_words()?;
    let count = text.split_whitespace().count();
    (count > most).then(|| {
        format!("{file} has {count} words, and a summary holds at most {most}; shorten it")
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "validates one section against heading placement, stated ties, and constants"
)]
fn check_single_section_content(
    layout: &DocLayout,
    file: &RepoPath,
    now: &Cut<'_>,
    heading_set: &BTreeSet<Cell>,
    stated_by_node: &BTreeMap<NodeKey, Vec<Cell>>,
    fallback_by_node: &BTreeMap<NodeKey, &Cell>,
    section: &crate::layout::ResolvedSection,
    selective: bool,
    problems: &mut Vec<String>,
) -> bool {
    // Resolve the section's heading(s): worker-stated ties take full precedence over default names.
    let mut section_headings: BTreeSet<Cell> = BTreeSet::new();
    for &key in &section.planned.items {
        if let Some(stated) = stated_by_node.get(&key) {
            section_headings.extend(stated.iter().cloned());
        } else if heading_set.contains(&section.heading) {
            section_headings.insert(section.heading.clone());
        } else if let Some(&placed) = fallback_by_node.get(&key)
            && heading_set.contains(placed)
        {
            section_headings.insert(placed.clone());
        }
    }

    if section_headings.is_empty() {
        if !selective {
            problems.push(format!(
                "{file}: section `{}` has no matching heading in `{file}`; either keep `## {}` or state a `page` tie (`role: \"page\"`, `heading: \"<Your Heading>\"`) for its covered item(s)",
                section.heading, section.heading
            ));
        }
        return false;
    }

    let mut combined_text = String::new();
    for heading in &section_headings {
        let under = now.under(heading.as_str());
        if under.trim().is_empty() {
            problems.push(format!("{file}: section `{heading}` is empty; write it"));
        }
        combined_text.push_str(&under);
        combined_text.push('\n');
    }

    // A summary leaves the values to the longer pages.
    if layout.target.config().kind == DocKind::Summary {
        return true;
    }
    // Check every constant owned by the items tied to this section.
    for &item_key in &section.planned.items {
        let Some(item) = layout.item(item_key) else {
            continue;
        };
        // An item under several headings states its value under any of them.
        let elsewhere: String = (layout.pages.iter().flat_map(|page| &page.sections))
            .filter(|other| other.planned.items.contains(&item_key))
            .filter(|other| !section_headings.contains(&other.heading))
            .map(|other| now.under(other.heading.as_str()) + "\n")
            .collect();
        for doc_const in &item.consts {
            if !doc_const
                .stated
                .literals
                .iter()
                .all(|lit| states_value(&combined_text, lit) || states_value(&elsewhere, lit))
            {
                problems.push(format!(
                    "{file}: section `{}` does not state that `{}` is {}, as the design does",
                    section.heading, doc_const.label, doc_const.stated
                ));
            }
        }
    }
    true
}

/// Extracts `(node, heading)` from a worker-stated `page` tie via `Link`'s display format
/// (`fair-ties` is host-managed and does not expose a direct heading getter).
fn stated_page_heading(tie: &fair_ties::Tie, expected_page: NodeKey) -> Option<(NodeKey, Cell)> {
    let (node, link) = tie.node_link()?;
    if link.role() != TieRole::PAGE {
        return None;
    }
    let rendered = link.to_string();
    let prefix = format!("page {expected_page}:");
    let heading = rendered.strip_prefix(&prefix)?;
    Some((node, heading.parse::<Cell>().ok()?))
}

/// The headings of `page` that stand for covered items: those its plan gives, and those the ties table places items under, items now gone included.
fn own_headings(task: &DocTask<'_>, page: &ResolvedPage) -> Result<BTreeSet<Cell>, LayerError> {
    let mut own = (task.shape()).headings_tied(page, &task.over().pages()?);
    own.extend(page.sections.iter().map(|section| section.heading.clone()));
    Ok(own)
}

/// Refuses a page that no longer holds a section as it stood, where the section is under none of the headings `own`: a person wrote it, and no task may drop or change it.
fn check_persons_sections(
    file: &RepoPath,
    own: &BTreeSet<Cell>,
    (was, now): (&Cut<'_>, &Cut<'_>),
    problems: &mut Vec<String>,
) {
    let kept = now.sections_beside(own);
    for section in was.sections_beside(own) {
        if !kept.contains(&section)
            && let Some((_, heading, _)) = section.first()
        {
            problems.push(format!(
                "{file}: section `{heading}` is no covered item's, so a person wrote it. Put it back as it was, with its subsections"
            ));
        }
    }
}

fn check_untouched_sections(
    layout: &DocLayout,
    file: &RepoPath,
    was: &Cut<'_>,
    now: &Cut<'_>,
    stale: &[UnitKey],
    problems: &mut Vec<String>,
) {
    let mut others = BTreeSet::new();
    for (side, other) in [(was, now), (now, was)] {
        for at in side.differing(other) {
            let Some(owner) = layout.owner(file, side, at) else {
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
    for what in others {
        problems.push(format!(
            "{file}: {what} is not this task's to write. Edit only the stale sections assigned to this task"
        ));
    }
}

fn check_folder_submission(
    task: &DocTask<'_>,
    offered: &Offered<'_>,
    is_consolidate: bool,
) -> Result<Vec<String>, LayerError> {
    let layout = task.shape();
    let mut problems = Vec::new();
    // A task may write every page of its tile, so each page it changed is read beside those it owes.
    let owed = |page: &ResolvedPage| !is_consolidate && task.facts().stale.contains(&page.unit_key);
    let target_pages: Vec<&ResolvedPage> = (layout.pages.iter())
        .filter(|page| offered.changed().holds(&page.repo_path) || owed(page))
        .collect();

    // Build overrides map of all changed Markdown files in this submission for cross-page links.
    let mut overrides = BTreeMap::new();
    for path in offered.changed().paths() {
        if layout.target.owns_markdown(path)
            && let Some(PageText(text)) = offered.changed().read::<PageText>(path)?.present()?
        {
            overrides.insert(path.clone(), text);
        }
    }

    for page in target_pages {
        let path = &page.repo_path;
        let text = if let Some(text) = overrides.get(path) {
            text.clone()
        } else {
            page_text(offered.files(), path)?.unwrap_or_default()
        };
        if text.trim().is_empty() {
            problems.push(format!("{path} is missing; write it"));
            continue;
        }
        let cut = Cut::of(&text);
        if !cut.titled() {
            problems.push(format!("{path} has no `#` title; write a level-1 title"));
        }
        let before = page_text(task.over().files(), path)?.unwrap_or_default();
        let own = own_headings(task, page)?;
        check_persons_sections(path, &own, (&Cut::of(&before), &cut), &mut problems);
        let heading_set: BTreeSet<Cell> = cut.headings().into_iter().collect();
        for section in &page.sections {
            if !heading_set.contains(&section.heading) {
                problems.push(format!(
                    "{path}: planned heading `## {}` is missing",
                    section.heading
                ));
                continue;
            }
            let under = cut.under(section.heading.as_str());
            if under.trim().is_empty() {
                problems.push(format!(
                    "{path}: section `{}` is empty; write it",
                    section.heading
                ));
                continue;
            }
            if !page.planned.is_index && layout.target.config().kind != DocKind::Summary {
                for &item_key in &section.planned.items {
                    let Some(item) = layout.item(item_key) else {
                        continue;
                    };
                    for doc_const in &item.consts {
                        if !doc_const
                            .stated
                            .literals
                            .iter()
                            .all(|lit| states_value(&under, lit))
                        {
                            problems.push(format!(
                                "{path}: section `{}` does not state that `{}` is {}, as the design does",
                                section.heading, doc_const.label, doc_const.stated
                            ));
                        }
                    }
                }
            }
        }
        problems.extend(length_problem(layout, path, &text));
        problems.extend(hygiene_problems(path.as_str(), &text));
        problems.extend(validate_mermaid_blocks(path.as_str(), &text));
        problems.extend(validate_links(path, &text, offered.files(), &overrides)?);
    }

    Ok(problems)
}

/// Resolves folder-mode `file#heading` ties on carry-back, following any headings renamed by hand
/// inside live Markdown files so `meta/ties.tsv` and `outline.md` track human edits.
fn resolve_folder_back_ties(
    over: &Over<'_>,
    layout: &DocLayout,
) -> Result<Vec<(NodeKey, Cell)>, LayerError> {
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for page in &layout.pages {
        let live_text = page_text(over.files(), &page.repo_path)?.unwrap_or_default();
        let live_headings = Cut::of(&live_text).headings();
        let live_set: BTreeSet<&Cell> = live_headings.iter().collect();
        let page_rows: Vec<(NodeKey, Cell)> = page
            .sections
            .iter()
            .flat_map(|s| s.planned.items.iter().map(|&key| (key, s.heading.clone())))
            .collect();
        let mut placed = over.pages_placed(
            &page_rows,
            (!live_headings.is_empty()).then_some(live_headings.as_slice()),
        );
        // When a human freely renames one section heading beyond edit-distance bounds, a unique
        // 1-to-1 bijection between the sole missing heading and the sole unused live heading
        // resolves it deterministically.
        let matched_live: BTreeSet<Cell> = placed
            .iter()
            .filter(|(_, h)| live_set.contains(h))
            .map(|(_, h)| h.clone())
            .collect();
        let missing: BTreeSet<Cell> = placed
            .iter()
            .filter(|(_, h)| !live_set.contains(h))
            .map(|(_, h)| h.clone())
            .collect();
        let unused_live: Vec<&Cell> = live_headings
            .iter()
            .filter(|h| !matched_live.contains(*h))
            .collect();
        if missing.len() == 1
            && unused_live.len() == 1
            && let (Some(old), Some(&new_heading)) = (missing.iter().next(), unused_live.first())
        {
            for (_, heading) in &mut placed {
                if heading == old {
                    *heading = new_heading.clone();
                }
            }
        }
        for (node, heading) in placed {
            let cell = DocPlace::new(layout.target.is_folder(), &page.rel, heading.as_str())
                .and_then(|place| place.to_cell())
                .unwrap_or_else(|| heading.clone());
            if seen.insert((node, cell.clone())) {
                rows.push((node, cell));
            }
        }
    }
    Ok(rows)
}

/// Computes the final `(NodeKey, Cell)` page ties on land for a single-file deliverable:
/// keeps live existing ties (including newly accepted worker-stated natural prose headings),
/// falls back to the layout's default heading for any covered item without a live tie, and
/// filters to items still in scope (preserving selective coverage).
fn resolve_single_file_land_ties(
    over: &Over<'_>,
    layout: &DocLayout,
    live_headings: &BTreeSet<Cell>,
) -> Result<Vec<(NodeKey, Cell)>, LayerError> {
    let existing = over.pages()?;
    let valid_nodes: BTreeSet<NodeKey> = layout
        .pages
        .iter()
        .flat_map(|p| p.sections.iter())
        .flat_map(|s| s.planned.items.iter().copied())
        .collect();

    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    let mut tied_nodes = BTreeSet::new();

    for (node, heading) in existing {
        if valid_nodes.contains(&node)
            && live_headings.contains(heading)
            && seen.insert((node, heading.clone()))
        {
            tied_nodes.insert(node);
            rows.push((node, heading.clone()));
        }
    }

    for (node, heading) in layout.rows() {
        if !tied_nodes.contains(&node)
            && (layout.target.config().coverage == DocCoverage::Complete
                || live_headings.contains(&heading))
            && seen.insert((node, heading.clone()))
        {
            rows.push((node, heading));
        }
    }

    Ok(rows)
}

fn build_behind_suggestion(layout: &DocLayout, behind: &BTreeSet<UnitKey>) -> String {
    let mut suggested = String::new();
    for key in behind {
        if DocLayout::is_head(key) {
            suggested.push_str("Update the page's title and opening for its current sections. ");
        } else if let Some(page) = layout.page_by_unit(key) {
            let _ = writeln!(
                suggested,
                "Update `{}` for its changed items:",
                page.repo_path
            );
            for (section, says) in layout.told(page) {
                let _ = writeln!(
                    suggested,
                    "Under `## {}`:\n{}\n",
                    section.heading,
                    says.body.trim_end()
                );
            }
        } else if let Some((section, says)) = (layout.pages.iter())
            .flat_map(|page| layout.told(page))
            .find(|(section, _)| section.unit_key == *key)
        {
            let _ = writeln!(
                suggested,
                "Under the heading `{}`, say what the design now says:\n{}\n",
                section.heading,
                says.body.trim_end()
            );
        }
    }
    suggested
}
