use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{
    BySeverity, CheckEnd, CitedText, DeclaredCode, Digest, Fails as _, Failure, NoVerdict,
    NodePath, OwnWords as _, RepoPath, TreeId, Word as _,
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
        self.limits.is_default() && self.part.is_none()
    }
}

/// One run of the whole design check of a tree or a folder: its findings whole, or why its design did not read by the tree's fault. Its result, whole or narrowed to a scope, holds the verdict of the checks' one rule. Copies share the run.
#[derive(Clone, Debug)]
pub struct DesignRun {
    of: Arc<RunOf>,
    /// The run of the tree its asker's work started from, whose failing findings fail nothing here.
    before: Option<Arc<RunOf>>,
}

/// What a run of the design check read: the language's check, or why the design, its settings, its ties table or a file they read did not read, which names the file where the failure names one.
#[derive(Debug)]
struct RunOf {
    read: Result<Checked, RunError>,
    /// The folder or node it checked alone, none where it checked the whole design.
    only: Option<NodePath>,
    /// The deliverables whose findings it read, every one where none.
    active: Option<fair_layer::Active>,
    /// A word of them that names no deliverable of the design it read, which fails it.
    unnamed: Option<String>,
}

/// Why a revision's design check could not be joined: the project's part, or one stage's.
enum Unjoined {
    Project(ProjectError),
    Layer(LayerName, LayerError),
}

impl Unjoined {
    /// Whose fault it is.
    fn failure(&self) -> Failure {
        match self {
            Unjoined::Project(error) => error.failure(),
            Unjoined::Layer(_, error) => error.failure(),
        }
    }
}

impl From<ProjectError> for Unjoined {
    fn from(error: ProjectError) -> Unjoined {
        Unjoined::Project(error)
    }
}

impl From<Unjoined> for RunError {
    fn from(error: Unjoined) -> RunError {
        match error {
            Unjoined::Project(error) => RunError(RunFault::Project(error)),
            Unjoined::Layer(layer, error) => RunError(RunFault::Layer(layer, error)),
        }
    }
}

impl DesignCheck {
    /// The design check over `in_use`, the kinds the targets in use declare.
    #[must_use]
    pub fn over(in_use: Arc<InUse>) -> DesignCheck {
        DesignCheck {
            in_use,
            asking: Asking::EVERY,
            only: None,
        }
    }

    /// Returns a copy of this design check that asks its goals as `asking` says.
    #[must_use]
    pub fn asking(&self, asking: Asking) -> DesignCheck {
        DesignCheck {
            in_use: Arc::clone(&self.in_use),
            asking,
            only: self.only.clone(),
        }
    }

    /// Returns a copy of this design check that answers `call` alone, so where it asks about one folder or node only the goals that bear on that are decided. Custom limits decide each goal.
    #[must_use]
    pub fn answering(&self, call: &CheckCall) -> DesignCheck {
        let scope = match &call.0 {
            crate::call::CallKind::Design { scope } if self.asking.is_default() => scope.clone(),
            _ => None,
        };
        DesignCheck {
            only: scope,
            ..self.clone()
        }
    }

    /// The run of the design check of `at`, for a tree a dry run tries, whose findings it reads; a layer whose reading of its deliverable does not read states that as a finding, and a design or a file the project reads that does not read is the run's.
    ///
    /// # Errors
    /// Git or the disk fails while a layer reads.
    pub fn check(&self, at: ProjectAt<'_>) -> Result<DesignRun, RunError> {
        self.ran(Ok(at))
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
        let crate::call::CallKind::Design { scope } = &call.0 else {
            return Ok(None);
        };
        let scope = scope.as_ref();
        let check = self.answering(call);
        let folder = fair_project::Folder::read(design_dir, opening)?;
        let run = check.ran(folder.at())?;
        Ok(Some(run.result(scope, None)))
    }

    /// The one join: the project's own findings, each layer's of the design as a whole, each stage's, a stage whose reading does not read as that stage's finding, and the language's check of the design with them.
    fn join(&self, at: ProjectAt<'_>) -> Result<Checked, Unjoined> {
        let mut stated = at.findings()?;
        let revision = self.in_use.read(at);
        stated.extend(revision.design_findings());
        for stage_at in revision.stages() {
            let stage = stage_at.stage();
            match stage_at.findings() {
                Ok(found) => stated.extend(found),
                Err(error) if error.failure().of_the_files() => {
                    let at = revision.at();
                    stated.push(at.unread(stage.deliverable, stage.layer.name(), &error));
                }
                Err(error) => return Err(Unjoined::Layer(stage.layer.name().clone(), error)),
            }
        }
        let design = revision.at().design();
        let Asking { limits, part } = self.asking;
        Ok(match (&self.only, part) {
            (Some(path), _) => design.check_on(path, stated),
            (None, Some(part)) => design.check_part(stated, limits, part),
            (None, None) if limits.is_default() => design.check(stated),
            (None, None) => design.check_with_limits(stated, limits),
        })
    }

    /// The run of the design check of what `at` reads, which holds why a design or a file the project reads did not read.
    fn ran(&self, at: Result<ProjectAt<'_>, ProjectError>) -> Result<DesignRun, RunError> {
        let unnamed = at.as_ref().ok().and_then(|at| {
            let active = self.in_use.active()?;
            let unnamed = active.unnamed(self.in_use.language(), at.design())?;
            Some(unnamed.word)
        });
        let read = match at.map_err(Unjoined::from).and_then(|at| self.join(at)) {
            Ok(checked) => Ok(checked),
            Err(error) if error.failure().of_the_files() => Err(RunError::from(error)),
            Err(error) => return Err(RunError::from(error)),
        };
        Ok(DesignRun {
            of: Arc::new(RunOf {
                read,
                only: self.only.clone(),
                active: self.in_use.active().cloned(),
                unnamed,
            }),
            before: None,
        })
    }

    /// The run of the design check on `tree`, read through `repository`: its findings, or why its design or a file the project reads did not read, which the run holds.
    ///
    /// # Errors
    /// Git or the disk failed, so the run gives no verdict.
    pub(crate) fn run(
        &self,
        repository: &Repository,
        tree: &TreeId,
    ) -> Result<DesignRun, RunError> {
        self.ran(repository.at_tree(tree).at())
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
        let tree = repository.at_tree(on.tree());
        let revision = self.in_use.read(tree.at()?);
        let Some(view) = revision.stage_of(stage) else {
            return Err(RunError(RunFault::NoSuchRun(stage.clone())));
        };
        let layer = |error| RunError(RunFault::Layer(stage.layer.clone(), error));
        let programs = view.programs().map_err(layer)?;
        let outputs = match run(&programs) {
            Ok(outputs) => outputs,
            Err(failed) => return Ok(*failed),
        };
        let files: Vec<(RepoPath, &Path)> = (outputs.iter())
            .map(|(program, file)| (program.clone(), file.as_path()))
            .collect();
        let judged = view.judgement(&files, stop).map_err(layer)?;
        let design = revision.at().design();
        let mut findings = design.placed(judged.into_found());
        let mut lines = Vec::new();
        let mut counted = BySeverity::default();
        let failed = listed(
            &mut findings,
            Some(&mut lines),
            &mut BTreeMap::new(),
            &mut counted,
        );
        // Stage notes record what the host observed even when every check passed.
        lines.extend(
            findings
                .iter()
                .filter(|finding| finding.severity() == fair_base::Severity::Note)
                .map(ToString::to_string),
        );
        let departures = departures(&findings, |code| view.gap_class(code));
        let gaps = gap_lines(&findings).collect();
        let mut to_fix = (findings.iter().filter(|finding| finding.severity().fails()))
            .map(|finding| view.gap_class(finding.key().code))
            .filter(|class| *class != GapClass::Investigate)
            .peekable();
        let only_unsupported =
            to_fix.peek().is_some() && to_fix.all(|class| class == GapClass::Unsupported);
        Ok(concluded(
            (call, Some(on.digest())),
            lines,
            &counted,
            failed,
            BTreeMap::new(),
        )
        .departing(
            design.shown(stage.deliverable),
            departures,
            gaps,
            only_unsupported,
        ))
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
        let revision = self.in_use.read(at);
        let stages = revision
            .runs()
            .map_err(|(layer, error)| RunError(RunFault::Layer(layer, error)))?;
        let scratch = fair_os::Scratch::new().map_err(|e| RunError(RunFault::System(e)))?;
        let mut ran_programs = Vec::new();
        let mut all_findings = Vec::new();
        let bound = std::time::Duration::from_secs(300);

        for stage in &stages {
            let Some(view) = revision.stage_of(stage) else {
                continue;
            };
            let layer = |error| RunError(RunFault::Layer(stage.layer.clone(), error));
            let programs = view.programs().map_err(layer)?;
            if programs.is_empty() {
                continue;
            }
            let mut outputs: Vec<(RepoPath, PathBuf)> = Vec::new();
            for (idx, program) in programs.iter().enumerate() {
                let out_file = scratch.path().join(format!("{}-{idx}.out", stage.layer));
                if program.is_host() {
                    let mut meta = format!("dir={}\n", root.display());
                    if let Some(td) = target_dir {
                        use std::fmt::Write as _;
                        let _ = writeln!(meta, "target_dir={}", td.display());
                    }
                    let mut cursor = std::io::Cursor::new(meta.into_bytes());
                    fair_os::WholeFile::copy_whole(out_file.as_path(), &mut cursor)
                        .map_err(|e| RunError(RunFault::System(e)))?;
                    ran_programs.push(program.path().clone());
                    outputs.push((program.path().clone(), out_file));
                    continue;
                }
                if let Some(exe) = program.file_to_run(root) {
                    let _ = fair_os::Disk::ensure_executable(&exe);
                }
                let _seeded_lock = crate::checks::seed_cargo_lock(root, program);
                let mut cmd = program.build_command(root, &out_file, &[]);
                if let Some(td) = target_dir {
                    crate::rust::build_in(&mut cmd, td);
                }
                let end = fair_os::Runner::wait(&fair_os::Processes, fair_os::Run::new(cmd, bound))
                    .map_err(|e| RunError(RunFault::System(e)))?;
                if !end.by().verdict().passed() {
                    return Err(RunError(RunFault::Io {
                        path: root.join(program.path().as_str()),
                        kind: std::io::ErrorKind::Other,
                    }));
                }
                ran_programs.push(program.path().clone());
                outputs.push((program.path().clone(), out_file));
            }
            let files: Vec<(RepoPath, &Path)> = outputs
                .iter()
                .map(|(prog, file)| (prog.clone(), file.as_path()))
                .collect();
            let judged = view.judged(&files).map_err(layer)?;
            all_findings.extend(revision.at().design().placed(judged));
        }

        Ok((ran_programs, all_findings))
    }

    /// Writes every derived file produced for `at` under `out_dir` (whether or not `at` already
    /// holds the same bytes), returning the relative paths written.
    ///
    /// # Errors
    /// A target derive fails or writing to `out_dir` fails.
    #[cfg(feature = "testing")]
    pub fn write_derived(&self, at: ProjectAt, out_dir: &Path) -> Result<Vec<RepoPath>, RunError> {
        use fair_os::{Disk, WholeFile as _};

        let writes = self
            .in_use
            .read(at)
            .derived_files()
            .map_err(|(name, error)| RunError(RunFault::Derived(name, error)))?;
        let mut paths = Vec::new();
        for (path, written) in writes {
            if let Some(written) = written {
                let dest = out_dir.join(path.as_str());
                if let Some(parent) = dest.parent() {
                    Disk::make_dir(parent).map_err(|e| RunError(RunFault::System(e)))?;
                }
                dest.write_whole(&written)
                    .map_err(|e| RunError(RunFault::System(e)))?;
                paths.push(path);
            }
        }
        Ok(paths)
    }
}

impl RunOf {
    /// Its findings whole, or why nothing read.
    fn findings(&self) -> Result<&[Finding], RunError> {
        match &self.read {
            Ok(checked) => Ok(checked.findings()),
            Err(why) => Err(why.clone()),
        }
    }
}

impl DesignRun {
    /// Its findings whole, for a reader that makes rows of them and decides nothing.
    ///
    /// # Errors
    /// The design, its settings, its ties table or a file they read did not read, which states nothing of the design.
    pub fn findings(&self) -> Result<&[Finding], RunError> {
        self.of.findings()
    }

    /// This run for work that started from the tree `before` ran on, which answers for what it adds alone.
    pub(crate) fn since(self, before: DesignRun) -> DesignRun {
        DesignRun {
            before: Some(before.of),
            ..self
        }
    }

    /// Takes out of `findings` each that fails and that the tree this work started from has too, wherever its line stands now, and counts them.
    fn less_stood(&self, findings: &mut Vec<Finding>) -> usize {
        let stood: BTreeSet<String> = (self.before.iter())
            .flat_map(|before| before.findings().unwrap_or_default())
            .filter(|finding| finding.severity().fails())
            .map(|finding| finding.key().word().to_string())
            .collect();
        let all = findings.len();
        findings.retain(|finding| {
            !finding.severity().fails() || !stood.contains(&finding.key().word().to_string())
        });
        all - findings.len()
    }

    /// Its result for an asker whose tree, commit and ignored files `on` digests, none for a folder no repository holds: the run read the tree alone, so it answers each ask of that tree. It is whole, or narrowed to the folder or node `scope` names, which it resolves against the design it read, with the verdict of the checks' one rule over those findings: failed on an error or a warning, or where the design did not read, and no verdict where the design holds no `.fair` file or `scope` names nothing. The only maker of a design check's result with a verdict.
    pub(crate) fn result(&self, scope: Option<&NodePath>, on: Option<Digest>) -> CheckResult {
        // A run of one part says that it is of that part, whoever asks.
        let scope = self.of.only.as_ref().or(scope);
        let call: Called = CheckCall::design(scope.cloned()).into();
        let checked = match &self.of.read {
            Ok(checked) => checked,
            Err(why) => {
                let said: FindingWords = fair_base::said!(
                    &CitedText::<FindingCites>::from("The design does not read: ")
                        .then(&why.words())
                );
                let block = fair_base::Plainly(&said).to_string();
                let named = why
                    .file()
                    .map(|file| (file.clone(), vec![block]))
                    .into_iter()
                    .collect();
                return CheckResult::of((call, on), CheckEnd::Failed, Shown::Said(said), named);
            }
        };
        let files = checked.files_read();
        if files == 0 {
            return CheckResult::of(
                (call, on),
                CheckEnd::NoVerdict(NoVerdict::NoDesign),
                Shown::Said(fair_base::said!("design/ holds no .fair file")),
                BTreeMap::new(),
            );
        }
        let mut lines = Vec::new();
        let mut found: BTreeMap<RepoPath, Vec<String>> = BTreeMap::new();
        let mut counted = BySeverity::default();
        let stood;
        let failed = match scope {
            None => {
                let mut findings = checked.findings().to_vec();
                stood = self.less_stood(&mut findings);
                listed(&mut findings, Some(&mut lines), &mut found, &mut counted)
            }
            Some(path) => {
                let mut scoped = match checked.scope(path) {
                    Ok(scoped) => scoped,
                    Err(why) => {
                        return CheckResult::of(
                            (call, on),
                            CheckEnd::NoVerdict(NoVerdict::NoScope),
                            Shown::Said(why.words().widen()),
                            BTreeMap::new(),
                        );
                    }
                };
                // A file that does not read may hold what bears on any scope, so its findings are each scope's.
                for finding in checked.findings() {
                    if finding.key().code.to_string().starts_with("parse.")
                        && !scoped.findings.contains(finding)
                    {
                        scoped.findings.push(finding.clone());
                    }
                }
                stood = self.less_stood(&mut scoped.findings);
                let failed = listed(&mut scoped.findings, None, &mut found, &mut counted);
                let shown = scoped.to_string();
                let trimmed = shown.trim_end();
                if !trimmed.is_empty() {
                    lines.push(trimmed.to_owned());
                }
                failed
            }
        };
        if let Some(active) = &self.of.active {
            lines.push(format!("Checked for the deliverables {active} alone."));
        }
        if let Some(word) = &self.of.unnamed {
            lines.push(format!(
                "`{word}` names no deliverable of the design, so nothing of it is carried. Finish the job and start it with the words the design has."
            ));
        }
        lines.push(format!("Read {files} .fair files."));
        if stood > 0 {
            lines.push(format!(
                "{stood} more errors and warnings were there before this work, so they fail nothing here."
            ));
        }
        // A word that named nothing before this work is no fault of it.
        let orphaned = self.of.unnamed.is_some()
            && (self.before.as_ref()).is_none_or(|before| before.unnamed.is_none());
        let failed = failed || orphaned;
        concluded((call, on), lines, &counted, failed, found)
    }
}

/// The findings that fail a stage run by what `class` says each asks, each warning beside the errors since both fail it, with those its worker must fix one code after another in turn.
fn departures(
    findings: &[Finding],
    class: impl Fn(&'static DeclaredCode) -> GapClass,
) -> Departures {
    let mut by_code: BTreeMap<String, VecDeque<String>> = BTreeMap::new();
    let mut found = Departures::default();
    for finding in findings {
        if !finding.severity().fails() {
            continue;
        }
        let code = finding.key().code;
        match class(code) {
            GapClass::Owed => found.missing.push(finding.to_string()),
            GapClass::Investigate => found.mismatches.push(Mismatch {
                key: finding.key().word().to_string(),
                line: finding.to_string(),
            }),
            GapClass::Fix | GapClass::Unsupported => by_code
                .entry(code.word().to_string())
                .or_default()
                .push_back(finding.to_string()),
        }
    }
    while by_code.values().any(|queue| !queue.is_empty()) {
        (found.errors).extend(by_code.values_mut().filter_map(VecDeque::pop_front));
    }
    found
}

/// Each gap among `findings`, by its line without its place: how a settle says it, so a gap whose
/// line moved, or that two checks state, is one.
pub fn gap_lines(findings: &[Finding]) -> impl Iterator<Item = String> + '_ {
    (findings.iter())
        .filter(|finding| finding.severity().is_gap())
        .map(Finding::unplaced)
}

/// Orders `findings` by severity (errors and warnings before non-failing findings, preserving relative order within each severity), counts each into `counted`, files each shown finding under its design file in `found`, optionally appends shown lines to `lines`, and says whether any fails by the checks' one rule.
fn listed(
    findings: &mut [Finding],
    mut lines: Option<&mut Vec<String>>,
    found: &mut BTreeMap<RepoPath, Vec<String>>,
    counted: &mut BySeverity,
) -> bool {
    findings.sort_by_key(Finding::severity);
    let mut failed = false;
    for finding in findings.iter() {
        counted.add(finding.severity());
        failed |= finding.severity().fails();
        if !finding.severity().shown() {
            continue;
        }
        let line = finding.to_string();
        if let Some(file) = finding.repository_path() {
            found.entry(file).or_default().push(line.clone());
        }
        if let Some(out) = lines.as_deref_mut() {
            out.push(line);
        }
    }
    failed
}

/// The one maker of a result from findings: `lines` with their count, failed where `failed` says so.
fn concluded(
    (call, on): (Called, Option<Digest>),
    mut lines: Vec<String>,
    counted: &BySeverity,
    failed: bool,
    found: BTreeMap<RepoPath, Vec<String>>,
) -> CheckResult {
    lines.push(format!(
        "{} errors, {} warnings and {} gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.",
        counted.errors(),
        counted.warnings(),
        counted.gaps()
    ));
    let outcome = if failed {
        CheckEnd::Failed
    } else {
        CheckEnd::Passed
    };
    CheckResult::of((call, on), outcome, Shown::Printed(lines.join("\n")), found)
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
        GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        }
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
        Quiet,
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
            &self.facts
        }

        fn shape(
            &self,
            _: &Over<'_>,
            _: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<(), LayerError> {
            Ok(())
        }

        fn units(&self, _: &Over<'_>, (): &(), _: &mut Units) {}

        fn steps(&self, _: Direction) -> Steps<'_, ()> {
            Steps::none()
        }

        fn brief(&self, task: &TaskOver<'_, ()>) -> Result<BriefText, LayerError> {
            Ok(task.new_brief())
        }

        fn check(&self, over: &Over<'_>, (): &(), found: &mut Findings) -> Result<(), LayerError> {
            match self.mode {
                CheckMode::Quiet => Ok(()),
                CheckMode::LayerError => {
                    // Trigger a `fair_lang::Error` wrapped into `LayerError(Laid::Language(..))`,
                    // a fault of the layer rather than of the project's files.
                    let _ = over.design().folder("no_such_folder")?;
                    Ok(())
                }
                CheckMode::UndeclaredCode => {
                    found.finding(RogueCode::Undeclared.declared(), fair_base::said!("rogue"));
                    Ok(())
                }
                CheckMode::MixedSeverities => {
                    found.finding(MixedCode::Gap.declared(), fair_base::said!("first gap"));
                    found.finding(
                        MixedCode::Warning.declared(),
                        fair_base::said!("only warning"),
                    );
                    found.finding(MixedCode::Error.declared(), fair_base::said!("first error"));
                    found.finding(MixedCode::Gap.declared(), fair_base::said!("second gap"));
                    found.finding(
                        MixedCode::Error.declared(),
                        fair_base::said!("second error"),
                    );
                    Ok(())
                }
            }
        }
    }

    fn design_check_with(mode: CheckMode) -> (Arc<InUse>, Opening) {
        let layer = TestLayer {
            facts: LayerFacts::new(fair_base::fixed!(LayerName, "test_layer")),
            mode,
        };
        let kind = TargetKind {
            decl: &TEST_CRATE,
            layers: vec![Box::new(layer)],
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(fair_base::Name, "test"),
        };
        let in_use = Arc::new(InUse::new(vec![kind.into_any()], Vec::new(), &[], &[]).unwrap());
        let opening = Opening::over(in_use.language().clone(), test_caller()).unwrap();
        (in_use, opening)
    }

    fn formatted_crate_folder(opening: &Opening) -> (Scratch, Folder) {
        let scratch = Scratch::new().unwrap();
        let design_dir = scratch.path().join("design");
        let pkg_dir = design_dir.join("pkg");
        Disk::make_dir(&pkg_dir).unwrap();
        design_dir
            .join("project.fair")
            .write_whole(&Whole("# fair 1.0\n".to_owned()))
            .unwrap();
        pkg_dir
            .join("pkg.fair")
            .write_whole(&Whole(
                "# fair\nvia deliver.code { path = \"../pkg\" }\n".to_owned(),
            ))
            .unwrap();
        let folder = Folder::read(&design_dir, opening).unwrap();
        let writes = folder.fmt().unwrap().unwrap();
        let folder = folder.write(&writes).unwrap();
        (scratch, folder)
    }

    #[test]
    fn a_word_that_named_nothing_before_a_work_fails_no_run_of_it() {
        let (in_use, opening) = design_check_with(CheckMode::Quiet);
        let (_scratch, folder) = formatted_crate_folder(&opening);
        let words = fair_layer::Active::try_from(vec!["gone".to_owned()]).unwrap();
        let check = DesignCheck::over(Arc::new(in_use.with_active(Some(&words))));
        let run = check.check(folder.at().unwrap()).unwrap();
        assert!(!run.result(None, None).outcome().passed());
        let before = check.check(folder.at().unwrap()).unwrap();
        assert!(run.since(before).result(None, None).outcome().passed());
    }

    #[test]
    fn layer_own_error_reaches_caller_as_broken_with_no_project_unread_finding() {
        let (in_use, opening) = design_check_with(CheckMode::LayerError);
        let (_scratch, folder) = formatted_crate_folder(&opening);
        let at = folder.at().unwrap();
        let check = DesignCheck::over(in_use);
        let err = check
            .check(at)
            .expect_err("layer own error must not become project.unread");
        assert_eq!(err.failure(), Failure::BROKEN, "{err}");
        assert!(!err.failure().of_the_files(), "{err}");
    }

    #[test]
    fn target_stating_undeclared_code_reports_std_undeclared_and_not_project_unread() {
        let (in_use, opening) = design_check_with(CheckMode::UndeclaredCode);
        let (_scratch, folder) = formatted_crate_folder(&opening);
        let at = folder.at().unwrap();
        let check = DesignCheck::over(in_use);
        let run = check.check(at).unwrap();
        let lines: Vec<String> = run
            .findings()
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(
            lines.iter().any(|line| line.contains("std.undeclared")),
            "expected std.undeclared finding: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("project.unread")),
            "undeclared code must not produce project.unread: {lines:?}"
        );
    }

    /// The host checks a tree whether or not it holds a design.
    #[test]
    fn a_run_that_read_no_design_gives_no_verdict() {
        let (in_use, opening) = design_check_with(CheckMode::MixedSeverities);
        let scratch = Scratch::new().unwrap();
        let folder = Folder::read_or_new(scratch.path(), &opening).unwrap();
        let run = DesignCheck::over(in_use)
            .check(folder.at().unwrap())
            .unwrap();
        assert_eq!(
            run.result(None, None).outcome(),
            CheckEnd::NoVerdict(NoVerdict::NoDesign)
        );
    }

    #[test]
    fn work_answers_for_the_findings_it_adds_alone() {
        let run = |mode| {
            let (in_use, opening) = design_check_with(mode);
            let (_scratch, folder) = formatted_crate_folder(&opening);
            DesignCheck::over(in_use)
                .check(folder.at().unwrap())
                .unwrap()
        };
        let scope = NodePath::scope("pkg").unwrap().expect("pkg scope");
        for scope in [None, Some(&scope)] {
            let same = run(CheckMode::MixedSeverities).since(run(CheckMode::MixedSeverities));
            let same = same.result(scope, None);
            assert!(same.outcome().passed(), "{same:?}");
            let shown = same.excerpt().to_string();
            assert!(shown.contains("3 more errors and warnings"), "{shown}");
            assert!(shown.contains("first gap"), "{shown}");
            assert!(!shown.contains("first error"), "{shown}");

            let more = run(CheckMode::MixedSeverities).since(run(CheckMode::UndeclaredCode));
            let more = more.result(scope, None);
            assert!(more.outcome().failed(), "{more:?}");
            assert!(more.excerpt().to_string().contains("first error"));
        }
    }

    #[test]
    fn result_orders_failing_severities_before_gaps_preserving_relative_order() {
        let (in_use, opening) = design_check_with(CheckMode::MixedSeverities);
        let (_scratch, folder) = formatted_crate_folder(&opening);
        let at = folder.at().unwrap();
        let run = DesignCheck::over(in_use).check(at).unwrap();
        let assert_order = |excerpt: &str| {
            let pos = |needle: &str| {
                excerpt
                    .find(needle)
                    .unwrap_or_else(|| panic!("missing `{needle}` in:\n{excerpt}"))
            };
            let err1 = pos("first error");
            let err2 = pos("second error");
            let warn = pos("only warning");
            let gap1 = pos("first gap");
            let gap2 = pos("second gap");
            assert!(
                err1 < err2 && err2 < warn && warn < gap1 && gap1 < gap2,
                "expected errors, warning, then gaps in relative order:\n{excerpt}"
            );
        };

        let whole = run.result(None, None);
        assert!(!whole.outcome().passed());
        assert_order(&whole.excerpt().to_string());

        let scope = NodePath::scope("pkg").unwrap().expect("pkg scope");
        let scoped = run.result(Some(&scope), None);
        assert!(!scoped.outcome().passed());
        assert_order(&scoped.excerpt().to_string());
    }

    /// A warning fails a run, so it stands among what the run departs by, where a run less the errors it inherited still fails for it.
    #[test]
    fn a_warning_that_fails_a_stage_run_is_among_its_departures() {
        let (in_use, opening) = design_check_with(CheckMode::MixedSeverities);
        let (_scratch, folder) = formatted_crate_folder(&opening);
        let run = DesignCheck::over(in_use)
            .check(folder.at().unwrap())
            .unwrap();
        let findings = run.findings().unwrap();
        let holds = |lines: &[String], what: &str| lines.iter().any(|line| line.contains(what));

        let Departures {
            errors, missing, ..
        } = departures(findings, |_| GapClass::Fix);
        assert!(holds(&errors, "only warning"), "{errors:?}");
        assert!(holds(&errors, "first error") && holds(&errors, "second error"));
        assert!(!holds(&errors, "gap") && missing.is_empty(), "{errors:?}");

        let warned = MixedCode::Warning.declared();
        let warned_as = |class: GapClass| {
            departures(
                findings,
                |code| {
                    if code == warned { class } else { GapClass::Fix }
                },
            )
        };
        let found = warned_as(GapClass::Owed);
        assert!(!holds(&found.errors, "only warning") && holds(&found.missing, "only warning"));
        let found = warned_as(GapClass::Investigate);
        assert!(!holds(&found.errors, "only warning") && found.missing.is_empty());
        let [mismatch] = found.mismatches.as_slice() else {
            panic!("{found:?}")
        };
        assert!(mismatch.line.contains("only warning"));
    }
}
