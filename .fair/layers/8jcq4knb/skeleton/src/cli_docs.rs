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
        todo!()
    }

    fn empty(krate: Crate) -> CliDocsShape {
        todo!()
    }

    fn krate(&self) -> &Crate {
        todo!()
    }

    fn primary_cli_module(&self) -> Option<&InDeliverable> {
        todo!()
    }

    fn file_of_unit(&self, key: &UnitKey) -> Option<&InDeliverable> {
        todo!()
    }

    fn logic_digest(&self, file: &InDeliverable) -> Digest {
        todo!()
    }

    fn line_count(&self, file: &InDeliverable) -> usize {
        todo!()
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
        todo!()
    }
}

impl Layer for CliDocsLayer {
    type Shape = CliDocsShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<CliDocsShape, LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<CliDocsShape>> {
        todo!()
    }

    fn audits(&self) -> Option<&dyn Audits<CliDocsShape>> {
        todo!()
    }

    fn units(&self, over: &Over<'_>, shape: &CliDocsShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, CliDocsShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, CliDocsShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn accept(
        &self,
        task: &TaskOver<'_, CliDocsShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

impl RunsTasks<CliDocsShape> for CliDocsLayer {
    fn order(
        &self,
        _over: &Over<'_>,
        shape: &CliDocsShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

impl Audits<CliDocsShape> for CliDocsLayer {
    fn audits(&self, _over: &Over<'_>, shape: &CliDocsShape) -> bool {
        todo!()
    }

    fn policy(&self) -> AuditPolicy {
        todo!()
    }

    fn consolidator_path(&self, over: &Over<'_>, shape: &CliDocsShape, path: &RepoPath) -> bool {
        todo!()
    }

    fn critic_brief(
        &self,
        over: &Over<'_>,
        shape: &CliDocsShape,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError> {
        todo!()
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
        todo!()
    }
}

/// Zero-LLM transform writing the crate's kept `cli_docs/dossier.md` and per-module stamps.
struct BuildCliDossier;

impl Transform<CliDocsShape> for BuildCliDossier {
    fn name(&self) -> StepName {
        todo!()
    }

    fn run(
        &self,
        task: &TaskOver<'_, CliDocsShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

fn cli_dossier_path(over: &Over<'_>) -> RepoPath {
    todo!()
}

fn cli_stamp_path(over: &Over<'_>, file: &InDeliverable) -> RepoPath {
    todo!()
}

fn collect_cli_scope_nodes(over: &Over<'_>, krate: &Crate) -> BTreeSet<NodeKey> {
    todo!()
}

fn compute_cli_dossier_digest(
    design: &Design,
    scope_nodes: &BTreeSet<NodeKey>,
    overlapping: &[OverlappingPage],
    logic_buf: &str,
) -> Digest {
    todo!()
}

fn render_cli_dossier(over: &Over<'_>, shape: &CliDocsShape) -> Result<String, LayerError> {
    todo!()
}

fn refuse_kept_cli_mutations(
    over: &Over<'_>,
    shape: &CliDocsShape,
    units: &[UnitKey],
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

fn read_before_file<'a>(
    over: &'a Over<'_>,
    path: &RepoPath,
    out: &mut Writing<'_, Accepting>,
) -> Result<Option<&'a ReadFile>, LayerError> {
    todo!()
}

fn read_after_file(
    over: &Over<'_>,
    path: &RepoPath,
    files: &dyn fair_base::Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<Option<ReadFile>, LayerError> {
    todo!()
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
        todo!()
    }

    fn build_crate_project(opening: &Opening, main_rs: &str) -> Scratch {
        todo!()
    }

    #[test]
    fn non_cli_library_crate_emits_zero_cli_docs_units_and_skips_audit() {
        todo!()
    }

    #[test]
    fn cli_crate_accepts_help_polish_and_refuses_flag_or_logic_edits() {
        todo!()
    }
}
