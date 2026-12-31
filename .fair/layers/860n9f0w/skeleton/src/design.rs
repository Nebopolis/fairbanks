use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{
    BySeverity, CheckEnd, CitedText, DeclaredCode, Digest, Fails as _, Failure, NoVerdict,
    NodePath, OwnWords as _, RepoPath, Word as _,
};
use fair_lang::{CheckPart, Checked, Finding, FindingCites, FindingWords, LayerName, ProverLimits};
use fair_layer::engine::{InUse, StageKey};
use fair_layer::{GapClass, LayerError};
use fair_project::{ProjectAt, ProjectError, Repository};

use crate::call::Called;
use crate::check::{Departures, Mismatch, Shown};
use crate::error::RunFault;
use crate::{CheckCall, CheckOn, CheckResult, RunError};

/// The whole design check over the kinds of deliverable in use: the language's check of a revision's design, with the project's own findings and each layer's joined in. Nothing else joins the three.
#[derive(Clone)]
pub struct DesignCheck {
    in_use: Arc<InUse>,
    asking: Asking,
    /// The folder or node its one asker asks about, none where others may hear its run.
    only: Option<NodePath>,
}

/// How a design check asks its goals.
#[derive(Clone, Copy, Debug)]
pub struct Asking {
    /// What the prover may spend on each.
    pub limits: ProverLimits,
    /// The part of them it asks, none where it asks them all.
    pub part: Option<CheckPart>,
}

impl Asking {
    /// Every goal, within the default limits.
    pub const EVERY: Asking = Asking {
        limits: ProverLimits::defaults(),
        part: None,
    };

    /// Whether it asks every goal within the default limits, as a check with no options does.
    #[must_use]
    pub fn is_default(self) -> bool {
        todo!()
    }
}

/// One run of the whole design check of a tree or a folder: its findings whole, or why its design did not read by the tree's fault. Its result, whole or narrowed to a scope, holds the verdict of the checks' one rule. Copies share the run.
#[derive(Clone, Debug)]
pub struct DesignRun(Arc<RunOf>);

/// What a run of the design check read: the language's check, or why the design, its settings, its ties table or a file they read did not read, which names the file where the failure names one.
#[derive(Debug)]
struct RunOf {
    read: Result<Checked, RunError>,
    /// The folder or node it checked alone, none where it checked the whole design.
    only: Option<NodePath>,
}

/// Why a revision's design check could not be joined: the project's part, or one stage's.
enum Unjoined {
    Project(ProjectError),
    Layer(LayerName, LayerError),
}

impl Unjoined {
    /// Whose fault it is.
    fn failure(&self) -> Failure {
        todo!()
    }
}

impl From<ProjectError> for Unjoined {
    fn from(error: ProjectError) -> Unjoined {
        todo!()
    }
}

impl From<Unjoined> for RunError {
    fn from(error: Unjoined) -> RunError {
        todo!()
    }
}

impl DesignCheck {
    /// The design check over `in_use`, the kinds the targets in use declare.
    #[must_use]
    pub fn over(in_use: Arc<InUse>) -> DesignCheck {
        todo!()
    }

    /// Returns a copy of this design check that asks its goals as `asking` says.
    #[must_use]
    pub fn asking(&self, asking: Asking) -> DesignCheck {
        todo!()
    }

    /// Returns a copy of this design check that answers `call` alone, so where it asks about one folder or node only the goals that bear on that are decided. Custom limits decide each goal.
    #[must_use]
    pub fn answering(&self, call: &CheckCall) -> DesignCheck {
        todo!()
    }

    /// The run of the design check of `at`, for a tree a dry run tries, whose findings it reads; a layer whose reading of its deliverable does not read states that as a finding, and a design or a file the project reads that does not read is the run's.
    ///
    /// # Errors
    /// Git or the disk fails while a layer reads.
    pub fn check(&self, at: ProjectAt<'_>) -> Result<DesignRun, RunError> {
        todo!()
    }

    /// The result of the design check of the design folder `design_dir`, read in place, when `call` asks the design check (whole or narrowed to its scope); `None` when `call` asks a declared check.
    ///
    /// # Errors
    /// Git fails, or the disk fails while reading the folder or a layer.
    pub fn folder(
        &self,
        design_dir: &std::path::Path,
        opening: &fair_project::Opening,
        call: &CheckCall,
    ) -> Result<Option<CheckResult>, RunError> {
        todo!()
    }

    /// The one join: the project's own findings, each layer's of the design as a whole, each stage's, a stage whose reading does not read as that stage's finding, and the language's check of the design with them.
    fn join(&self, at: ProjectAt<'_>) -> Result<Checked, Unjoined> {
        todo!()
    }

    /// The run of the design check of what `at` reads, which holds why a design or a file the project reads did not read.
    fn ran(&self, at: Result<ProjectAt<'_>, ProjectError>) -> Result<DesignRun, RunError> {
        todo!()
    }

    /// The run of the design check on `on`, read through `repository`, own tree or standing alike: its findings, or why its design or a file the project reads did not read, which the run holds.
    ///
    /// # Errors
    /// Git or the disk failed, so the run gives no verdict.
    pub(crate) fn run(&self, repository: &Repository, on: &CheckOn) -> Result<DesignRun, RunError> {
        todo!()
    }
}

impl DesignCheck {
    /// The run of the programs of `stage` over `on`'s tree: `run` runs the programs the stage's layer names and gives each its output, or the failed result of one that did not run; then the layer judges the outputs against the tree's design, and the findings it states make the result by the checks' one rule, with those of its error findings a refusal names.
    ///
    /// # Errors
    /// The tree's design does not read, declares no such stage, or the layer fails.
    pub(crate) fn run_stage(
        &self,
        repository: &Repository,
        on: &CheckOn,
        stage: &StageKey,
        (call, stop): (Called, &fair_os::Stop),
        run: impl FnOnce(
            &[fair_layer::StageProgram],
        ) -> Result<Vec<(RepoPath, PathBuf)>, Box<CheckResult>>,
    ) -> Result<CheckResult, RunError> {
        todo!()
    }

    /// Runs every layer's declared programs on `at` rooted at `root` and returns every program
    /// path executed along with all findings stated by judging their outputs.
    ///
    /// # Errors
    /// A layer fails, a program fails to launch or exits non-zero, or the scratch directory fails.
    pub fn run_all_programs(
        &self,
        at: ProjectAt,
        root: &Path,
        target_dir: Option<&Path>,
    ) -> Result<(Vec<RepoPath>, Vec<Finding>), RunError> {
        todo!()
    }

    /// Writes every derived file produced for `at` under `out_dir` (whether or not `at` already
    /// holds the same bytes), returning the relative paths written.
    ///
    /// # Errors
    /// A target derive fails or writing to `out_dir` fails.
    #[cfg(feature = "testing")]
    pub fn write_derived(&self, at: ProjectAt, out_dir: &Path) -> Result<Vec<RepoPath>, RunError> {
        todo!()
    }
}

impl DesignRun {
    /// Its findings whole, for a reader that makes rows of them and decides nothing.
    ///
    /// # Errors
    /// The design, its settings, its ties table or a file they read did not read, which states nothing of the design.
    pub fn findings(&self) -> Result<&[Finding], RunError> {
        todo!()
    }

    /// Its result for an asker whose tree, commit and ignored files `on` digests, none for a folder no repository holds: the run read the tree alone, so it answers each ask of that tree. It is whole, or narrowed to the folder or node `scope` names, which it resolves against the design it read, with the verdict of the checks' one rule over those findings: failed on an error or a warning, or where the design did not read, and no verdict where the design holds no `.fair` file or `scope` names nothing. The only maker of a design check's result with a verdict.
    pub(crate) fn result(&self, scope: Option<&NodePath>, on: Option<Digest>) -> CheckResult {
        todo!()
    }
}

/// The findings that fail a stage run by what `class` says each asks, each warning beside the errors since both fail it, with those its worker must fix one code after another in turn.
fn departures(
    findings: &[Finding],
    class: impl Fn(&'static DeclaredCode) -> GapClass,
) -> Departures {
    todo!()
}

/// Each gap among `findings`, by its line without its place: how a settle says it, so a gap whose
/// line moved, or that two checks state, is one.
pub fn gap_lines(findings: &[Finding]) -> impl Iterator<Item = String> + '_ {
    todo!()
}

/// Orders `findings` by severity (errors and warnings before non-failing findings, preserving relative order within each severity), counts each into `counted`, files each shown finding under its design file in `found`, optionally appends shown lines to `lines`, and says whether any fails by the checks' one rule.
fn listed(
    findings: &mut [Finding],
    mut lines: Option<&mut Vec<String>>,
    found: &mut BTreeMap<RepoPath, Vec<String>>,
    counted: &mut BySeverity,
) -> bool {
    todo!()
}

/// The one maker of a result from findings: `lines` with their count, failed where `failed` says so.
fn concluded(
    (call, on): (Called, Option<Digest>),
    mut lines: Vec<String>,
    counted: &BySeverity,
    failed: bool,
    found: BTreeMap<RepoPath, Vec<String>>,
) -> CheckResult {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    use fair_form::Whole;
    use fair_lang::{CodeFolder, Covering, DeliverableOf, KindDecl, KindName};
    use fair_layer::{
        BriefText, Direction, Findings, Layer, LayerFacts, Over, Steps, TargetKind, TaskOver, Units,
    };
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{Folder, GitCaller, Identity, Opening};

    fn test_caller() -> GitCaller {
        todo!()
    }

    static TEST_CRATE: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "code"),
        about: "test crate",
        fields: &[],
        scope: Covering,
        form: CodeFolder,
        codes: MixedCode::DECLARED,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq, fair_base::Codes)]
    #[codes(word = "test")]
    enum MixedCode {
        #[codes(code = "gap", severity = Gap)]
        Gap,
        #[codes(code = "warn", severity = Warning)]
        Warning,
        #[codes(code = "err", severity = Error)]
        Error,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, fair_base::Codes)]
    #[codes(word = "rogue")]
    enum RogueCode {
        #[codes(code = "undeclared", severity = Error)]
        Undeclared,
    }

    enum CheckMode {
        LayerError,
        UndeclaredCode,
        MixedSeverities,
    }

    struct TestLayer {
        facts: LayerFacts,
        mode: CheckMode,
    }

    impl Layer for TestLayer {
        type Shape = ();
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            _: &Over<'_>,
            _: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn units(&self, _: &Over<'_>, (): &(), _: &mut Units) {
            todo!()
        }

        fn steps(&self, _: Direction) -> Steps<'_, ()> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, ()>) -> Result<BriefText, LayerError> {
            todo!()
        }

        fn check(&self, over: &Over<'_>, (): &(), found: &mut Findings) -> Result<(), LayerError> {
            todo!()
        }
    }

    fn design_check_with(mode: CheckMode) -> (Arc<InUse>, Opening) {
        todo!()
    }

    fn formatted_crate_folder(opening: &Opening) -> (Scratch, Folder) {
        todo!()
    }

    #[test]
    fn layer_own_error_reaches_caller_as_broken_with_no_project_unread_finding() {
        todo!()
    }

    #[test]
    fn target_stating_undeclared_code_reports_std_undeclared_and_not_project_unread() {
        todo!()
    }

    /// The host checks a tree whether or not it holds a design.
    #[test]
    fn a_run_that_read_no_design_gives_no_verdict() {
        todo!()
    }

    #[test]
    fn result_orders_failing_severities_before_gaps_preserving_relative_order() {
        todo!()
    }

    /// A warning fails a run, so it stands among what the run departs by, where a run less the errors it inherited still fails for it.
    #[test]
    fn a_warning_that_fails_a_stage_run_is_among_its_departures() {
        todo!()
    }
}
