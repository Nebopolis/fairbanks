//! CLI `--help` documentation polish layer (`cli_docs`) for clap-derived Rust CLI crates.
//!
//! Runs after `bodies` and overlapping `deliver.page` documentation, and before `comments`.
//! Emits zero units on non-CLI library crates (detected deterministically via
//! [`ReadFile::has_clap_cli`]). On CLI crates, builds a zero-LLM dossier combining the extracted
//! clap help surface, covered `.fair` items, and overlapping Markdown documentation, then lets a
//! worker polish `--help` summaries, descriptions, and usage examples while enforcing
//! [`ReadFile::same_non_help_code`] so flags, options, types, defaults, and logic never change.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use fair_base::{
    Digest, FilesAs as _, InDeliverable, NodeKey, Plainly, RepoDir, RepoEntry, RepoPath, Tier,
    Word as _,
};
use fair_code::{ClapHelpItem, ReadFile, SourceSlice, SourceText};
use fair_lang::{CodeFolder, Covering, Design};
use fair_layer::{
    Accepting, AuditPolicy, Audits, BriefText, CriticFinding, Direction, Layer, LayerError,
    LayerFacts, Offered, OrderFacts, Over, Reads, ResultWakes, RunsTasks, StepName, Steps,
    TaskOver, Token, Transform, Transforming, UnitKey, Units, Writing, Written,
};
use fair_ties::{CodeRole, TieRole};

use crate::comments::{
    COMMENTS_ROOM, OverlappingPage, collect_crate_src_modules, collect_overlapping_pages,
    is_src_module,
};
use crate::krate::{Crate, CrateOf, read_module, refuse_kept_citations_for_files};
use crate::stages::CodeLayer;

/// CLI `--help` prose standard shared by `cli_docs` writer, critic, and consolidator briefs.
const CLI_HELP_STYLE: &str = "\
Write crisp, scannable CLI `--help` documentation modeled on `git`, `cargo`, and `ripgrep`.\n\
\n\
Core standard:\n\
- Lead each command, subcommand, and flag with a short one-line summary (under ~70 characters, plain imperative verb, no redundant filler like 'This command...' or 'The path to...').\n\
- Put deeper behavior, defaults, exit codes, and side effects in `long_about` / `long_help` or paragraph 2+ of `///` doc comments.\n\
- Include concise, realistic usage examples in `after_help` (or `after_long_help`) on the top-level CLI and key subcommands.\n\
- State defaults, units, and environment/side effects concretely instead of repeating the Rust type name.\n\
- Keep terminology, command names, and examples consistent with any overlapping Markdown docs in the dossier.\n\
- Describe only current CLI behavior; never cite `.fair/`, `design/`, or internal helper names.\n";

/// Senior-maintainer review focus for the `cli_docs` critic pass.
const CLI_CRITIC_FOCUS: &str = "\nWhat to flag (and nothing else):\n\
1. Missing, vague, or overly verbose one-line summaries (`about` / first `///` line) on commands, subcommands, or flags.\n\
2. Missing concrete usage examples (`after_help` / `long_about`) on the main CLI or complex subcommands.\n\
3. Mismatches with overlapping Markdown docs, wrong defaults/units, or internal jargon leaked into `--help`.\n\
4. Any `.fair/` or `design/` path citations in help text.\n\
\n\
Never ask to add, rename, or remove flags, short names, types, defaults, or execution logic.\n";

/// Precomputed crate state for one revision of [`CliDocsLayer`].
pub(crate) struct CliDocsShape {
    krate: Crate,
    cli_modules: Vec<InDeliverable>,
    units_by_key: BTreeMap<UnitKey, InDeliverable>,
    logic_digests: BTreeMap<InDeliverable, Digest>,
    dossier_digest: Digest,
    line_counts: BTreeMap<InDeliverable, usize>,
    overlapping_pages: Vec<RepoPath>,
}

impl CliDocsShape {
    fn from_over(over: &Over<'_>, own: CrateOf<'_>) -> Result<CliDocsShape, LayerError> {
        let krate = Crate::of(over, own)?;
        if !krate.carried() || krate.lang().as_str() != "rust" {
            return Ok(Self::empty(krate));
        }
        let raw_modules = collect_crate_src_modules(over, &krate)?;
        if raw_modules.is_empty() {
            return Ok(Self::empty(krate));
        }

        let absent = Digest::of(b"absent");
        let mut cli_modules = Vec::new();
        let mut logic_digests = BTreeMap::new();
        let mut line_counts = BTreeMap::new();
        let mut logic_buf = String::new();
        for file in &raw_modules {
            let path = krate.path(file);
            let Some(read) = read_module(over, &path)? else {
                continue;
            };
            if !read.has_clap_cli() {
                continue;
            }
            let logic = read.slice_digest(SourceSlice::Logic).unwrap_or(absent);
            let lines = read.text().map_or(1, |text| text.lines().count().max(1));
            cli_modules.push(file.clone());
            logic_digests.insert(file.clone(), logic);
            line_counts.insert(file.clone(), lines);
            let _ = writeln!(logic_buf, "{file}\t{logic}");
        }
        if cli_modules.is_empty() {
            return Ok(Self::empty(krate));
        }

        let scope_nodes = collect_cli_scope_nodes(over, &krate);
        let overlapping = collect_overlapping_pages(over.design(), &scope_nodes, over.files())?;
        let dossier_digest =
            compute_cli_dossier_digest(over.design(), &scope_nodes, &overlapping.pages, &logic_buf);
        let overlapping_pages: Vec<RepoPath> = overlapping
            .pages
            .iter()
            .flat_map(|p| p.wait_paths.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let units_by_key = cli_modules
            .iter()
            .map(|file| (UnitKey::of_file(file), file.clone()))
            .collect();

        Ok(CliDocsShape {
            krate,
            cli_modules,
            units_by_key,
            logic_digests,
            dossier_digest,
            line_counts,
            overlapping_pages,
        })
    }

    fn empty(krate: Crate) -> CliDocsShape {
        CliDocsShape {
            krate,
            cli_modules: Vec::new(),
            units_by_key: BTreeMap::new(),
            logic_digests: BTreeMap::new(),
            dossier_digest: Digest::of(b"empty"),
            line_counts: BTreeMap::new(),
            overlapping_pages: Vec::new(),
        }
    }

    fn krate(&self) -> &Crate {
        &self.krate
    }

    fn primary_cli_module(&self) -> Option<&InDeliverable> {
        self.cli_modules.first()
    }

    fn file_of_unit(&self, key: &UnitKey) -> Option<&InDeliverable> {
        self.units_by_key.get(key)
    }

    fn logic_digest(&self, file: &InDeliverable) -> Digest {
        self.logic_digests
            .get(file)
            .copied()
            .unwrap_or_else(|| Digest::of(b"absent"))
    }

    fn line_count(&self, file: &InDeliverable) -> usize {
        self.line_counts.get(file).copied().unwrap_or(1)
    }
}

/// Dedicated layer for polishing clap CLI `--help` output without touching flags or logic.
pub(crate) struct CliDocsLayer {
    facts: LayerFacts,
}

static BUILD_CLI_DOSSIER: BuildCliDossier = BuildCliDossier;

impl CliDocsLayer {
    /// Creates the `cli_docs` layer wired after `bodies` (and before `comments`).
    pub(crate) fn new() -> CliDocsLayer {
        let mut facts = LayerFacts::new(CodeLayer::CliDocs.name());
        facts.tier = Some(Tier::STANDARD);
        facts.critic_tier = Some(Tier::STRONG);
        facts.omit_project_instructions = true;
        facts.upstream = vec![CodeLayer::Bodies.name()];
        facts.rows.reads = [CodeRole::PLACES, CodeRole::CARRIES, CodeRole::TESTS]
            .map(TieRole::code)
            .into();
        facts.runs_checks = true;
        facts.runs_docs = false;
        facts.takes_findings = true;
        facts.result_wakes = ResultWakes::UnlessStanding;
        facts.room = COMMENTS_ROOM;
        CliDocsLayer { facts }
    }
}

impl Layer for CliDocsLayer {
    type Shape = CliDocsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<CliDocsShape, LayerError> {
        CliDocsShape::from_over(over, own)
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<CliDocsShape>> {
        Some(self)
    }

    fn audits(&self) -> Option<&dyn Audits<CliDocsShape>> {
        Some(self)
    }

    fn units(&self, over: &Over<'_>, shape: &CliDocsShape, units: &mut Units) {
        if shape.cli_modules.is_empty() {
            return;
        }
        let krate = shape.krate();
        let primary = shape.primary_cli_module();
        let dossier = cli_dossier_path(over);
        for file in &shape.cli_modules {
            let key = UnitKey::of_file(file);
            let unit = units.unit(key);
            unit.write(RepoEntry::File(cli_stamp_path(over, file)));
            if primary == Some(file) {
                unit.write(RepoEntry::File(dossier.clone()));
            }
            unit.grant(RepoEntry::File(krate.path(file)));
            if krate.is_found(file) {
                unit.find(RepoEntry::File(krate.path(file)));
            }
            unit.sized(shape.line_count(file));
            unit.stale_on(&shape.logic_digest(file));
            unit.stale_on(&shape.dossier_digest);
            if let Some((bodies_key, _)) = krate.unit_of(file) {
                unit.wait_on(CodeLayer::Bodies.name(), bodies_key);
            } else {
                for (bodies_key, _) in krate.carried_modules() {
                    unit.wait_on(CodeLayer::Bodies.name(), bodies_key);
                }
            }
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, CliDocsShape> {
        match direction {
            Direction::Carry => Steps::transform(&BUILD_CLI_DOSSIER).then_judgement(),
            Direction::Back | Direction::Import | Direction::Finish => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, CliDocsShape>) -> Result<BriefText, LayerError> {
        let over = task.over();
        let shape = task.shape();
        let krate = shape.krate();
        let target_keys = if task.facts().stale.is_empty() {
            task.facts().units
        } else {
            task.facts().stale
        };
        let modules: Vec<&InDeliverable> = target_keys
            .iter()
            .filter_map(|key| shape.file_of_unit(key))
            .collect();
        let dossier = cli_dossier_path(over);

        let mut body = format!(
            "Polish the clap CLI `--help` documentation for Rust crate {} (in `{}`).\n\n\
            Read `{dossier}` first, then inspect the CLI files below. Focus strictly on `--help` ergonomics (`///` summaries, `about`, `long_about`, `help`, `long_help`, `before_help`, `after_help`, `before_long_help`, `after_long_help`, `help_heading`).\n",
            krate.shown(),
            krate.folder(),
        );
        if !modules.is_empty() {
            body.push_str("\nCLI modules in this task:\n");
            for file in &modules {
                let _ = writeln!(body, "- `{}`", krate.path(file));
            }
        }
        body.push('\n');
        body.push_str(CLI_HELP_STYLE);
        body.push_str(
            "\nHard gates enforced on submission:\n\
            - Edit ONLY clap help text (`///` doc comments on clap types/fields/variants and clap help-only attributes). Never edit flags (`short`/`long`), types, defaults, parsers, logic, or `#[cfg(test)]` (`same_non_help_code` is enforced on submission).\n\
            - Never modify or delete host-managed dossier or stamp files under `.fair/`.\n\
            - Run the crate's listed `check` calls and confirm all pass before calling `submit`.\n",
        );

        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&body));
        Ok(brief)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, CliDocsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !task.facts().direction.is_carry() {
            return Ok(());
        }
        let over = task.over();
        let shape = task.shape();
        let krate = shape.krate();
        let kept = over.kept();

        refuse_kept_cli_mutations(over, shape, task.facts().units, offered, out)?;

        let mut citation_files = BTreeSet::new();
        for path in offered.changed().paths() {
            if kept.holds(path).is_some() {
                continue;
            }
            let Some(file) = krate.file_of(path) else {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(" lies outside this crate's `src/` modules; `cli_docs` may edit clap CLI `src/*.rs` files only"),
                );
                continue;
            };
            if !is_src_module(krate.folder(), &file) || !shape.cli_modules.contains(&file) {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(" is not a clap CLI module in this crate; `cli_docs` may edit clap CLI `src/*.rs` files only"),
                );
                continue;
            }
            citation_files.insert(file);

            let Some(before) = read_before_file(over, path, out)? else {
                continue;
            };
            let Some(after) = read_after_file(over, path, offered.files(), out)? else {
                continue;
            };
            if !before.same_non_help_code(&after) {
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(path.clone()))
                        .text(" changed non-help Rust code, clap flags/defaults, or tests; `cli_docs` may edit only clap `///` docs and help attributes (`about`, `long_about`, `help`, `long_help`, `before_help`, `after_help`, `help_heading`)"),
                );
            }
        }

        if !citation_files.is_empty() {
            refuse_kept_citations_for_files(
                over,
                krate,
                offered,
                krate.folder(),
                &citation_files,
                &BTreeSet::new(),
                out,
            )?;
        }
        Ok(())
    }
}

impl RunsTasks<CliDocsShape> for CliDocsLayer {
    fn order(
        &self,
        _over: &Over<'_>,
        shape: &CliDocsShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        if shape.overlapping_pages.is_empty() {
            return Ok(BTreeMap::new());
        }
        let needs: BTreeSet<Token> = shape
            .overlapping_pages
            .iter()
            .cloned()
            .map(Token::Content)
            .collect();
        let mut out = BTreeMap::new();
        for unit in facts.units {
            if shape.file_of_unit(unit).is_some() {
                out.insert(
                    unit.clone(),
                    Reads {
                        gives: BTreeSet::new(),
                        needs: needs.clone(),
                    },
                );
            }
        }
        Ok(out)
    }
}

impl Audits<CliDocsShape> for CliDocsLayer {
    fn audits(&self, _over: &Over<'_>, shape: &CliDocsShape) -> bool {
        let krate = shape.krate();
        krate.adopted()
            && krate.carried()
            && krate.lang().as_str() == "rust"
            && !shape.cli_modules.is_empty()
    }

    fn policy(&self) -> AuditPolicy {
        AuditPolicy::ONE_PASS
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &CliDocsShape, path: &RepoPath) -> bool {
        let krate = shape.krate();
        let Some(file) = krate.file_of(path) else {
            return false;
        };
        shape.cli_modules.contains(&file) && over.files().is_file(path).unwrap_or(false)
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        shape: &CliDocsShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let krate = shape.krate();
        let mut body = format!(
            "Review the clap CLI `--help` text in Rust crate {} (in `{}`) as a senior CLI designer (pass {pass}).\n\n\
            This session is read-only. Audit ONLY clap `--help` prose (`///`, `about`, `long_about`, `help`, `long_help`, `after_help`, etc.). Never flag flag names, types, or code logic.\n",
            krate.shown(),
            krate.folder(),
        );
        body.push_str("\nCLI `src/` files:\n");
        for file in &shape.cli_modules {
            let path = krate.path(file);
            if over.files().is_file(&path)? {
                let _ = writeln!(body, "- `{path}`");
            }
        }
        let dossier = cli_dossier_path(over);
        if over.files().is_file(&dossier)? {
            let _ = writeln!(body, "\nReference CLI dossier (read-only): `{dossier}`");
        }
        body.push('\n');
        body.push_str(CLI_HELP_STYLE);
        body.push_str(CLI_CRITIC_FOCUS);
        body.push_str(
            "\nReporting findings:\n\
            - Call `finding` with kind `concrete edit needed`, the affected CLI `src/*.rs` path in `node`, and a concrete rewrite in `suggested`.\n\
            - If `--help` output is already crisp, clear, and well-illustrated with examples, call `submit` with zero findings.\n",
        );
        brief.push(fair_base::CitedText::from(&body));
        Ok(())
    }

    fn consolidator_brief(
        &self,
        over: &Over<'_>,
        shape: &CliDocsShape,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        let krate = shape.krate();
        let mut body = format!(
            "Apply the CLI `--help` review findings below in Rust crate {} (in `{}`) (pass {pass}).\n\n\
            Strict write grant (edit ONLY these CLI `src/*.rs` files):\n",
            krate.shown(),
            krate.folder(),
        );
        for path in files {
            let _ = writeln!(body, "- `{path}`");
        }
        let dossier = cli_dossier_path(over);
        if over.files().is_file(&dossier)? {
            let _ = writeln!(body, "\nReference CLI dossier (read-only): `{dossier}`");
        }
        body.push_str("\nReview findings to resolve:\n");
        for (idx, finding) in findings.iter().enumerate() {
            let cited: Vec<String> = finding.files.iter().map(|p| format!("`{p}`")).collect();
            let _ = write!(
                body,
                "{}. [{}] {}",
                idx + 1,
                cited.join(", "),
                Plainly(&finding.text),
            );
            let suggested = Plainly(&finding.suggested).to_string();
            if !suggested.is_empty() {
                let _ = write!(body, " Suggested fix: {suggested}");
            }
            body.push('\n');
        }
        body.push('\n');
        body.push_str(CLI_HELP_STYLE);
        body.push_str(
            "\nHard gate: edit ONLY clap help text (`same_non_help_code` is enforced on submission). Never edit `.fair/` files.\n",
        );
        brief.push(fair_base::CitedText::from(&body));
        Ok(())
    }
}

/// Zero-LLM transform writing `.fair/layers/<KEY>/cli_docs/dossier.md` and per-module stamps.
struct BuildCliDossier;

impl Transform<CliDocsShape> for BuildCliDossier {
    fn name(&self) -> StepName {
        fair_base::fixed!(StepName, "build-cli-dossier")
    }

    fn run(
        &self,
        task: &TaskOver<'_, CliDocsShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        let over = task.over();
        let shape = task.shape();
        let target_keys = if task.facts().stale.is_empty() {
            task.facts().units
        } else {
            task.facts().stale
        };
        let modules: Vec<&InDeliverable> = target_keys
            .iter()
            .filter_map(|key| shape.file_of_unit(key))
            .collect();
        if modules.is_empty() {
            return Ok(());
        }

        let dossier_md = render_cli_dossier(over, shape)?;
        if shape
            .primary_cli_module()
            .is_some_and(|p| modules.contains(&p))
        {
            out.write(cli_dossier_path(over), &Written::text(&dossier_md))?;
        }
        for file in modules {
            let stamp = format!(
                "logic={}\ndossier={}\n",
                shape.logic_digest(file),
                shape.dossier_digest
            );
            out.write(cli_stamp_path(over, file), &Written::text(&stamp))?;
        }
        Ok(())
    }
}

fn cli_dossier_path(over: &Over<'_>) -> RepoPath {
    over.kept_of(&CodeLayer::CliDocs.name())
        .join(&fair_base::fixed!(RepoPath, "dossier.md"))
}

fn cli_stamp_path(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    let base = over.kept_of(&CodeLayer::CliDocs.name());
    let stamps = base.below(&RepoDir::from(&fair_base::fixed!(
        fair_base::Name,
        "stamps"
    )));
    let stem = format!("{}.stamp", file.word());
    let rel: RepoPath = stem
        .parse()
        .unwrap_or(fair_base::fixed!(RepoPath, "cli.stamp"));
    stamps.join(&rel)
}

fn collect_cli_scope_nodes(over: &Over<'_>, krate: &Crate) -> BTreeSet<NodeKey> {
    let mut nodes: BTreeSet<NodeKey> = krate.carried_nodes().map(|(_, node)| node).collect();
    for part in over.design().parts() {
        if let Some(node) = part.as_node()
            && over.design().holds_part(over.deliverable(), part)
        {
            nodes.insert(node.key);
        }
    }
    nodes
}

fn compute_cli_dossier_digest(
    design: &Design,
    scope_nodes: &BTreeSet<NodeKey>,
    overlapping: &[OverlappingPage],
    logic_buf: &str,
) -> Digest {
    let mut buf = format!("logic:\n{logic_buf}\nnodes:\n");
    for &node in scope_nodes {
        let digest = design
            .part(&fair_base::PartKey::Section(node))
            .map(|p| p.digest);
        let _ = writeln!(buf, "{node}\t{digest:?}");
    }
    for page in overlapping {
        let _ = writeln!(buf, "page:{}\t{:?}", page.key, page.vocab_digest);
    }
    Digest::of(buf.as_bytes())
}

fn render_cli_dossier(over: &Over<'_>, shape: &CliDocsShape) -> Result<String, LayerError> {
    let krate = shape.krate();
    let scope_nodes = collect_cli_scope_nodes(over, krate);
    let overlapping = collect_overlapping_pages(over.design(), &scope_nodes, over.files())?;

    let mut out = format!("# CLI Help Dossier (`{}`)\n\n", krate.folder());
    out.push_str("## Extracted clap help surface\n\n");
    for file in &shape.cli_modules {
        let path = krate.path(file);
        let _ = writeln!(out, "### `{path}`");
        let items: &[ClapHelpItem] = match read_module(over, &path)? {
            Some(read) => read.clap_help(),
            None => &[],
        };
        if items.is_empty() {
            out.push_str(
                "- (clap derive present; no help attributes or `///` text written yet)\n\n",
            );
            continue;
        }
        for item in items {
            let text = item.text.replace('\n', " ");
            let _ = writeln!(
                out,
                "- line {} `{}` ({}): {}",
                item.line, item.anchor, item.kind, text
            );
        }
        out.push('\n');
    }

    if let Some(covered) = over.deliverable().covered()
        && let Ok(items) = over
            .design()
            .covered_items(covered, &BTreeSet::new(), &over.notes())
        && !items.is_empty()
    {
        out.push_str("## Covered `.fair` specifications\n\n");
        for item in &items {
            let written = item.written.trim();
            if written.is_empty() {
                continue;
            }
            let _ = writeln!(
                out,
                "### `{}` (`{}`)\n```fair\n{written}\n```\n",
                item.label,
                item.kind.name()
            );
        }
    }

    if !overlapping.pages.is_empty() {
        out.push_str("## Overlapping Markdown documentation\n\n");
        for page in &overlapping.pages {
            let _ = writeln!(out, "### `{}`", page.path);
            if !page.about.is_empty() {
                let _ = writeln!(out, "About: {}", page.about);
            }
            if let Some(excerpt) = &page.vocab_excerpt {
                let _ = writeln!(out, "```markdown\n{}\n```\n", excerpt.trim());
            }
        }
    }
    Ok(out)
}

fn refuse_kept_cli_mutations(
    over: &Over<'_>,
    shape: &CliDocsShape,
    units: &[UnitKey],
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let kept = over.kept();
    let mut kept_paths = BTreeSet::new();
    for key in units {
        if let Some(file) = shape.file_of_unit(key) {
            kept_paths.insert(cli_stamp_path(over, file));
        }
    }
    if !units.is_empty() {
        kept_paths.insert(cli_dossier_path(over));
    }
    for path in offered.changed().paths() {
        if kept.holds(path).is_some() {
            kept_paths.insert(path.clone());
        }
    }
    for kept_path in kept_paths {
        let before = over
            .files()
            .read_as::<SourceText>(&kept_path)?
            .present()
            .map_err(|fault| LayerError::malformed(kept_path.clone(), fault))?
            .map(|SourceText(text)| text);
        let same = match offered.files().read_as::<SourceText>(&kept_path)?.present() {
            Ok(after) => before == after.map(|SourceText(text)| text),
            Err(_) => false,
        };
        if !same {
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(kept_path))
                    .text(" lies in the host-managed `cli_docs` dossier/stamp folder; do not modify or delete kept files"),
            );
        }
    }
    Ok(())
}

fn read_before_file<'a>(
    over: &'a Over<'_>,
    path: &RepoPath,
    out: &mut Writing<'_, Accepting>,
) -> Result<Option<&'a ReadFile>, LayerError> {
    match over.reading().read(path) {
        Ok(Some(read)) => Ok(Some(read)),
        Ok(None) => {
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(path.clone()))
                    .text(" did not exist before `cli_docs`; do not create new source files"),
            );
            Ok(None)
        }
        Err(why) if why.file().is_some() => {
            out.refuse(fair_base::CitedText::from(&why));
            Ok(None)
        }
        Err(why) => Err(why.into()),
    }
}

fn read_after_file(
    over: &Over<'_>,
    path: &RepoPath,
    files: &dyn fair_base::Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<Option<ReadFile>, LayerError> {
    match over.reading().read_in(path, files) {
        Ok(Some(read)) => Ok(Some(read)),
        Ok(None) => {
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(path.clone()))
                    .text(" was removed; `cli_docs` may not delete source files"),
            );
            Ok(None)
        }
        Err(why) if why.file().is_some() => {
            out.refuse(fair_base::CitedText::from(&why));
            Ok(None)
        }
        Err(why) => Err(why.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;
    use std::time::Duration;

    use fair_base::{DesignFile, DesignPath, RepoPath, TextFile};
    use fair_form::{Format as _, Whole};
    use fair_lang::{Design, DesignFiles};
    use fair_layer::engine::{InUse, Made};
    use fair_layer::{ChangedFiles, Direction, Target as _, TaskFacts, UnitKey};
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{Folder, GitCaller, Identity, Opening, Submitted};

    use crate::stages::CodeLayer;

    fn test_opening() -> Opening {
        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_CLI_DOCS_TEST"),
            identity: fair_base::fixed!(Identity, "Test <test@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        Opening::over(in_use.language().clone(), caller).expect("std loads")
    }

    fn build_crate_project(opening: &Opening, main_rs: &str) -> Scratch {
        let dir = Scratch::new().expect("scratch");
        let design = dir.path().join("design");
        Disk::make_dir(&design.join("meta")).expect("meta");
        Disk::make_dir(&design.join("app")).expect("design/app");
        Disk::make_dir(&dir.path().join("app/src")).expect("src");
        let project = "# fair 1.0\n";
        let app_fair = "# fair\nvia deliver.code { path = \"../app\", adopted = true }\npub fn run(x: int) → int = x\n";
        Path::new(&design.join("project.fair"))
            .write_whole(&Whole(project.to_owned()))
            .expect("project.fair");
        Path::new(&design.join("app/app.fair"))
            .write_whole(&Whole(app_fair.to_owned()))
            .expect("app.fair");
        let sources: DesignFiles = [
            (
                DesignFile::fair("project.fair".parse::<DesignPath>().expect("path")),
                fair_lang::DesignText::read_bytes(project.as_bytes()).expect("design text"),
            ),
            (
                DesignFile::fair("app/app.fair".parse::<DesignPath>().expect("path")),
                fair_lang::DesignText::read_bytes(app_fair.as_bytes()).expect("design text"),
            ),
        ]
        .into_iter()
        .collect();
        let minted = Design::load(opening.std(), sources)
            .minted(None)
            .expect("mint");
        let ids = minted
            .files()
            .get(&TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids");
        Path::new(&design.join("meta/ids.tsv"))
            .write_whole(&ids)
            .expect("ids.tsv");
        Path::new(&dir.path().join("app/Cargo.toml"))
            .write_whole(&Whole(
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".to_owned(),
            ))
            .expect("Cargo.toml");
        Path::new(&dir.path().join("app/src/main.rs"))
            .write_whole(&Whole(main_rs.to_owned()))
            .expect("main.rs");
        dir
    }

    #[test]
    fn non_cli_library_crate_emits_zero_cli_docs_units_and_skips_audit() {
        let opening = test_opening();
        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds");
        let dir = build_crate_project(&opening, "pub fn run() -> i32 { 0 }\n");
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let rev = in_use.read(folder.at().expect("at"));
        let cli_stage = rev
            .stages()
            .find(|s| s.stage().layer.name() == &CodeLayer::CliDocs.name())
            .expect("cli_docs stage");
        let (tree, units) = cli_stage.units().expect("units");
        assert!(tree.is_empty() && units.is_empty());
        assert!(!cli_stage.audits().expect("audits"));
    }

    #[test]
    fn cli_crate_accepts_help_polish_and_refuses_flag_or_logic_edits() {
        let opening = test_opening();
        let in_use =
            InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[]).expect("kinds");
        let base_main = concat!(
            "use clap::Parser;\n\n",
            "/// Run the tool.\n",
            "#[derive(Parser)]\n",
            "#[command(name = \"app\", about = \"Run app\")]\n",
            "struct Cli {\n",
            "    /// Input path.\n",
            "    #[arg(short = 'i', long)]\n",
            "    input: String,\n",
            "}\n",
            "pub fn run() -> i32 { 0 }\n",
        );
        let dir = build_crate_project(&opening, base_main);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let rev = in_use.read(folder.at().expect("at"));
        let cli_stage = rev
            .stages()
            .find(|s| s.stage().layer.name() == &CodeLayer::CliDocs.name())
            .expect("cli_docs stage");
        let (_, units) = cli_stage.units().expect("units");
        assert_eq!(units.len(), 1);
        assert!(cli_stage.audits().expect("audits"));

        let stale: Vec<UnitKey> = units.keys().cloned().collect();
        let main_path: RepoPath = "app/src/main.rs".parse().expect("path");
        let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
        facts.stale = &stale;

        // 1. Polishing `///`, `about`, `after_help`, and `long_help` accepts cleanly.
        let polished = concat!(
            "use clap::Parser;\n\n",
            "/// Run the app workflow on an input file.\n",
            "#[derive(Parser)]\n",
            "#[command(name = \"app\", about = \"Process an input file\", after_help = \"Example:\\n  app -i data.txt\")]\n",
            "struct Cli {\n",
            "    /// Path to the input file to process.\n",
            "    #[arg(short = 'i', long, long_help = \"Reads UTF-8 text from this path.\")]\n",
            "    input: String,\n",
            "}\n",
            "pub fn run() -> i32 { 0 }\n",
        );
        let merged = BTreeMap::from([(main_path.clone(), polished.to_owned())]);
        let changed_paths = BTreeSet::from([main_path.clone()]);
        let changed = ChangedFiles::new(&merged, &changed_paths);
        let mut rows = rev.at().editing();
        let wrote = cli_stage
            .accept(
                &facts,
                rev.at().design(),
                &merged,
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept polished");
        assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());

        // 2. Changing a flag (`short = 'f'`) is refused by `same_non_help_code`.
        let flag_mutated = base_main.replace("short = 'i'", "short = 'f'");
        let merged = BTreeMap::from([(main_path.clone(), flag_mutated)]);
        let changed_paths = BTreeSet::from([main_path]);
        let changed = ChangedFiles::new(&merged, &changed_paths);
        let mut rows = rev.at().editing();
        let wrote = cli_stage
            .accept(
                &facts,
                rev.at().design(),
                &merged,
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept flag edit");
        assert!(
            wrote.refused().iter().any(|w| fair_base::Plainly(w)
                .to_string()
                .contains("non-help Rust code")),
            "{:?}",
            wrote.refused()
        );
    }
}
