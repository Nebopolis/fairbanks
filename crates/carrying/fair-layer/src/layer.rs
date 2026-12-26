use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use fair_base::{
    CitedText, DeclaredCode, NodeKey, Outlined, PartKey, RepoPath, StatedFinding, Tier,
};
use fair_lang::{DeliverableOf, Design, FindingCites, Form, Rule};

use crate::{
    Accepting, AfterLanding, AtLanding, BriefText, ChangedFiles, Deciding, Departing, Direction,
    Findings, Gone, HandEdit, Index, LandOver, LayerError, LayerFacts, LayerWords, Noted, Offered,
    OrderFacts, Over, PassFacts, Reads, Referrers, ShapeMoved, StatedCells, Steps, TaskOver,
    UnitKey, Units, Unrealized, Writing,
};

use crate::engine::sealed::Frame;

/// A layer, as a target defines it: a stage of its kind that reads one deliverable at one revision into its own shape and states its work, its steps, a task's brief and its judgement of a result over it. Everything every layer does alike, finding its deliverables and their own nodes, building its stage's work and tiles, its role's constants, the rows' mechanics, its kept folder's path, the wrapping of its findings, the units a cascade leaves behind, which holds are on its outputs, which units a lifted hold runs again and the path-level hold test, is the engine's. The engine holds it as an [`crate::engine::AnyLayer`].
pub trait Layer: Send + Sync + 'static {
    /// The layer's own reading of one deliverable at one revision, such as a page's sections or a crate's placement, which owns what it holds. The engine reads it once for each revision it holds, the first time a position over that revision asks, and hands it to every position over that revision.
    type Shape: 'static;

    /// What its kind's deliverables ship, the form its kind's declaration carries: a layer is held only by a kind of that form ([`crate::TargetKind`]).
    type Form: Form<Ships: Frame>;

    /// How its kind's deliverables take the design, the scope rule its kind's declaration carries.
    type Rule: Rule;

    /// Its facts: one answer per question, its name among them.
    fn facts(&self) -> &LayerFacts;

    /// Its reading of `over`, whose deliverable is `own`, with what it ships and its scope by its kind's form and scope rule.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, Self::Form, Self::Rule>,
    ) -> Result<Self::Shape, LayerError>;

    /// Its units over `over`, read as `shape`, stated into `units`.
    fn units(&self, over: &Over<'_>, shape: &Self::Shape, units: &mut Units);

    /// The steps a task of it runs in `direction`, in order; none for a direction it does not run.
    fn steps(&self, direction: Direction) -> Steps<'_, Self::Shape>;

    /// The layer's part of a task's brief; the engine adds what every task is told.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn brief(&self, task: &TaskOver<'_, Self::Shape>) -> Result<BriefText, LayerError>;

    /// Its judgement of a task's result, a worker's or its transforms': each of its rules the result breaks refused, each row the worker stated that it does not take refused with its reason ([`Writing::refuse_row`]), its own rows written, the files the result adds once it holds written, and what the result shows advised. The engine then takes each row the worker stated, added or removed, that it did not refuse; by default it refuses nothing.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn accept(
        &self,
        task: &TaskOver<'_, Self::Shape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        let _ = (task, offered, out);
        Ok(())
    }

    /// What a carry's result still owes as it would land, `task` read over the revision that holds the result's files and every row it takes, each a refusal of the result: the engine asks once the result's checks pass, so a refusal its worker's report may clear hides none of their failures, and a worker's preflight asks with no checks. None by default.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn owes(
        &self,
        task: &TaskOver<'_, Self::Shape>,
    ) -> Result<Vec<CitedText<FindingCites>>, LayerError> {
        let _ = task;
        Ok(Vec::new())
    }

    /// Which of `rows`, the rows its worker adds with a result, the layer refuses before the one reader of a worker's rows reads any, by their places in `rows`, with one refusal of them all in its own words: rows of something the layer or the host already writes for the worker, which that reader would refuse for a place or an item and so word for a fault the worker did not make. The engine reads the other rows as ever and refuses the result. None by default.
    fn refuses_first(
        &self,
        task: &TaskOver<'_, Self::Shape>,
        rows: &[StatedCells<'_>],
    ) -> Option<(BTreeSet<usize>, CitedText<FindingCites>)> {
        let _ = (task, rows);
        None
    }

    /// What `unit`'s output lacks against the design over `over`, read as `shape`, whatever the carry record says of it: the engine plans a unit that is not realized, and counts none carried at a land; it defaults to nothing lacking.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn unrealized(
        &self,
        over: &Over<'_>,
        shape: &Self::Shape,
        unit: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        let _ = (over, shape, unit);
        Ok(Unrealized::default())
    }

    /// What the layer writes, removes, counts carried and notes as part of a change's land, before the move check; it defaults to nothing.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn at_land(
        &self,
        land: &LandOver<'_, Self::Shape>,
        out: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let _ = (land, out);
        Ok(())
    }

    /// What the layer writes and notes to follow the tree a change lands, after the move check, such as its deliverable's kept files and rows; it defaults to nothing.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn after_land(
        &self,
        land: &LandOver<'_, Self::Shape>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        let _ = (land, out);
        Ok(())
    }

    /// The rows the layer opens of `gone`, a stage of its own whose deliverable the landed design lacks, of the outputs the land leaves; the land removes the stage's other outputs and its kept part whatever this says.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError> {
        let _ = gone;
        Ok(Vec::new())
    }

    /// What it finds of `over` for the whole design check, written into `found`.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn check(
        &self,
        over: &Over<'_>,
        shape: &Self::Shape,
        found: &mut Findings,
    ) -> Result<(), LayerError> {
        let _ = (over, shape, found);
        Ok(())
    }

    /// What it finds of `design` as a whole for the whole design check, once, whether or not the design declares a deliverable of its kind, each finding at the design place it names; none by default.
    fn check_design(&self, design: &Design) -> Vec<StatedFinding<FindingCites>> {
        let _ = design;
        Vec::new()
    }

    /// The rows of the kinds its target declares that recheck or that a land opens, as they hold of `over`.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn noted(&self, over: &Over<'_>, shape: &Self::Shape) -> Result<Vec<Noted>, LayerError> {
        let _ = (over, shape);
        Ok(Vec::new())
    }

    /// The sections of the outline it keeps of the deliverable that state one of `parts`, as its land writes them; none where it keeps no outline or no section states one.
    fn outline(&self, shape: &Self::Shape, parts: &BTreeSet<PartKey>) -> Option<Outlined> {
        let _ = (shape, parts);
        None
    }

    /// How it reads edits finer than the engine does, when it does.
    fn edits(&self) -> Option<&dyn ReadsEdits<Self::Shape>> {
        None
    }

    /// What it decides as a pass, when it runs as one.
    fn decides(&self) -> Option<&dyn Decides<Self::Shape>> {
        None
    }

    /// How its tasks run beyond their steps and brief, when they do.
    fn tasks(&self) -> Option<&dyn RunsTasks<Self::Shape>> {
        None
    }

    /// The programs that check its deliverable and its judgement of their outputs, when it has them.
    fn runs(&self) -> Option<&dyn RunsPrograms<Self::Shape>> {
        None
    }

    /// How its deliverables run an automatic post-carry adversarial critic and finding-scoped
    /// consolidator before settling, when it does.
    fn audits(&self) -> Option<&dyn Audits<Self::Shape>> {
        None
    }
}

/// How a layer reads edits and moves finer than the engine does; each answer defaults to the engine's own.
pub trait ReadsEdits<S>: Send + Sync {
    /// Whether a file added within a carried unit's outputs starts a carry back.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn addition_carries_back(
        &self,
        over: &Over<'_>,
        shape: &S,
        unit: &UnitKey,
        path: &RepoPath,
    ) -> Result<bool, LayerError> {
        let _ = (over, shape, unit, path);
        Ok(false)
    }

    /// The units a hand edit of one of its outputs reaches, when it can tell them finer than the file.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn units_of_edit(
        &self,
        over: &Over<'_>,
        shape: &S,
        edit: &HandEdit,
    ) -> Result<Option<Vec<UnitKey>>, LayerError> {
        let _ = (over, shape, edit);
        Ok(None)
    }

    /// Whether a person's removal of `unit`'s outputs carries back, while `left` says which other outputs stay; by default a removal stays with a row.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn removal_carries_back(
        &self,
        over: &Over<'_>,
        shape: &S,
        unit: &UnitKey,
        left: &dyn Fn(&RepoPath) -> bool,
    ) -> Result<bool, LayerError> {
        let _ = (over, shape, unit, left);
        Ok(false)
    }

    /// Whether a cascade whose edits removed the outputs `removed`, read over `over`, its input, runs every unit of the layer; a lifted hold is the engine's.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn forced(&self, over: &Over<'_>, shape: &S, removed: &[RepoPath]) -> Result<bool, LayerError> {
        let _ = (over, shape, removed);
        Ok(false)
    }

    /// Whether a carry back of its outputs that edited the paths `edited` takes the design from its outputs' shape, so the nodes it carried back stand as `over` holds them and the cascade after it writes none of them again.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn keeps_shape(
        &self,
        over: &Over<'_>,
        shape: &S,
        edited: &dyn Fn(&RepoPath) -> bool,
    ) -> Result<bool, LayerError> {
        let _ = (over, shape, edited);
        Ok(false)
    }

    /// The items of `changed` that are new or whose shape changed against `over`, the task's input, which wake what refers to them.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn shapes(
        &self,
        over: &Over<'_>,
        shape: &S,
        changed: ChangedFiles<'_>,
    ) -> Result<Vec<ShapeMoved>, LayerError> {
        let _ = (over, shape, changed);
        Ok(Vec::new())
    }

    /// Whether this layer says which shapes a result moved, by [`ReadsEdits::shapes`], and which units refer to them, by [`ReadsEdits::referrers`]. Neither is asked of a layer that does not, and no code index is made for its tasks.
    fn tracks_referrers(&self) -> bool {
        false
    }

    /// Its units that refer to an item of `shapes`, by the code index.
    ///
    /// # Errors
    /// A file or the index does not read.
    fn referrers(
        &self,
        over: &Over<'_>,
        shape: &S,
        shapes: &[ShapeMoved],
        index: Option<&Index>,
    ) -> Result<Referrers, LayerError> {
        let _ = (over, shape, shapes, index);
        Ok(Referrers::default())
    }

    /// The outputs of `changed` whose shape departs from what the design's copy states, which the job follows once between settles.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn departing(
        &self,
        over: &Over<'_>,
        shape: &S,
        changed: &[RepoPath],
    ) -> Result<Vec<Departing>, LayerError> {
        let _ = (over, shape, changed);
        Ok(Vec::new())
    }
}

/// What a pass decides over one deliverable of its kind.
pub trait Decides<S>: Send + Sync {
    /// What a pass over `over` decides with no worker, written into `out`, the batches it leaves and the nodes it asks batches about.
    ///
    /// # Errors
    /// A file, the index or the history does not read.
    fn pass(
        &self,
        over: &Over<'_>,
        shape: &S,
        facts: &PassFacts<'_>,
        out: &mut Writing<'_, Deciding>,
    ) -> Result<(), LayerError>;

    /// Which of `asked` stay open in `over` with no row that places them, once a change's batches are done.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn unplaced(
        &self,
        over: &Over<'_>,
        shape: &S,
        asked: &[NodeKey],
    ) -> Result<Vec<NodeKey>, LayerError> {
        let _ = (over, shape, asked);
        Ok(Vec::new())
    }

    /// How many decisions stay open in `over`, for a pass's end.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn open_count(&self, over: &Over<'_>, shape: &S) -> Result<usize, LayerError> {
        let _ = (over, shape);
        Ok(0)
    }

    /// Whether the deliverable takes the work on its design that the layer's facts name ([`crate::LayerFacts::design_work`]). The engine cuts those batches itself, asks them while the deliverable owes no other work, and drops one its worker cannot finish. By default each deliverable does.
    fn takes_design_work(&self, shape: &S) -> bool {
        let _ = shape;
        true
    }
}

/// How a layer's tasks run beyond their steps and brief; each answer defaults to the engine's own.
pub trait RunsTasks<S>: Send + Sync {
    /// Whether a task has no question for a tool or a worker, so it runs no step and counts as carried.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn no_question(&self, task: &TaskOver<'_, S>) -> Result<bool, LayerError> {
        let _ = task;
        Ok(false)
    }

    /// Whether a task's transforms leave nothing to judge, so it starts no worker.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn tools_settle(&self, task: &TaskOver<'_, S>) -> Result<bool, LayerError> {
        let _ = task;
        Ok(false)
    }

    /// The tier a task's worker runs on where it is not the layer's [`crate::LayerFacts::tier`], as when the layer's roles differ from task to task.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn tier(&self, task: &TaskOver<'_, S>) -> Result<Option<Tier>, LayerError> {
        let _ = task;
        Ok(None)
    }

    /// The size of each of `units` it measures by what its briefs render, which the engine keeps while the unit's inputs hold; a unit it leaves out keeps its stated size.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn measure(
        &self,
        over: &Over<'_>,
        shape: &S,
        units: &[UnitKey],
    ) -> Result<Vec<(UnitKey, usize)>, LayerError> {
        let _ = (over, shape, units);
        Ok(Vec::new())
    }

    /// What each unit of `facts.units` needs from the change's other tasks, and gives them beyond the content of its outputs, which the engine gives for every unit: tasks that write one output already run in turn.
    ///
    /// # Errors
    /// A file or the index does not read.
    fn order(
        &self,
        over: &Over<'_>,
        shape: &S,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let _ = (over, shape, facts);
        Ok(BTreeMap::new())
    }
}

/// A runnable program a layer names: identified by a path in the tree (`path`), and invoked either
/// as that executable file or as an explicit command with fixed arguments before the output file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageProgram {
    path: RepoPath,
    invocation: StageInvocation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum StageInvocation {
    File,
    Command { program: String, args: Vec<String> },
    Host,
}

impl StageProgram {
    /// A program run directly as the executable file `path` under the checkout root.
    #[must_use]
    pub fn file(path: RepoPath) -> StageProgram {
        StageProgram {
            path,
            invocation: StageInvocation::File,
        }
    }

    /// A program identified by `path` in the tree and run as `program` with `args` followed by
    /// the output file path.
    #[must_use]
    pub fn command(path: RepoPath, program: impl Into<String>, args: Vec<String>) -> StageProgram {
        StageProgram {
            path,
            invocation: StageInvocation::Command {
                program: program.into(),
                args,
            },
        }
    }

    /// A host-judged program identified by `path` in the tree whose verification runs directly in
    /// the layer's `judge` callback over the staged checkout directory with no subprocess protocol.
    #[must_use]
    pub fn host(path: RepoPath) -> StageProgram {
        StageProgram {
            path,
            invocation: StageInvocation::Host,
        }
    }

    /// Whether this program is executed directly in-process by the layer's `judge` method rather
    /// than spawned as an external process.
    #[must_use]
    pub fn is_host(&self) -> bool {
        matches!(self.invocation, StageInvocation::Host)
    }

    /// The path in the tree that identifies this program.
    #[must_use]
    pub fn path(&self) -> &RepoPath {
        &self.path
    }

    /// The checkout-relative executable file to mark executable before running, when this program
    /// runs as a file in the tree rather than an explicit command.
    #[must_use]
    pub fn file_to_run(&self, dir: &Path) -> Option<PathBuf> {
        match &self.invocation {
            StageInvocation::File => Some(dir.join(self.path.as_str())),
            StageInvocation::Command { .. } | StageInvocation::Host => None,
        }
    }

    /// The Cargo manifest path this program passes via `--manifest-path`, when it runs `cargo`.
    #[must_use]
    pub fn cargo_manifest(&self, dir: &Path) -> Option<PathBuf> {
        let StageInvocation::Command { program, args } = &self.invocation else {
            return None;
        };
        if program != "cargo" {
            return None;
        }
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if arg == "--manifest-path" {
                return iter.next().map(|manifest| dir.join(manifest));
            }
            if let Some(manifest) = arg.strip_prefix("--manifest-path=") {
                return Some(dir.join(manifest));
            }
        }
        None
    }

    /// Builds the process command to run this program in `dir`, writing its output to `output`,
    /// prefixed by any `wrapper` words.
    #[must_use]
    pub fn build_command(&self, dir: &Path, output: &Path, wrapper: &[String]) -> Command {
        let mut line: Vec<String> = wrapper.to_vec();
        match &self.invocation {
            StageInvocation::File | StageInvocation::Host => {
                line.push(dir.join(self.path.as_str()).display().to_string());
            }
            StageInvocation::Command { program, args } => {
                line.push(program.clone());
                line.extend(args.iter().cloned());
            }
        }
        line.push(output.display().to_string());
        let mut words = line.into_iter();
        let mut command = Command::new(words.next().unwrap_or_default());
        command.args(words).current_dir(dir);
        command
    }
}

/// A layer whose deliverable is checked by programs it names, each run on a staged tree, whose outputs it judges against the design: a model's adapters, or any covering target whose evidence a program writes.
pub trait RunsPrograms<S>: Send + Sync {
    /// The programs its deliverable names, each started in the checkout with the output file path as its final argument; none when it names none.
    fn programs(&self, shape: &S) -> Vec<StageProgram>;

    /// Whether a change of `nodes` reaches what its programs' outputs are judged against, so a result that changes them owes the run.
    fn reached(&self, shape: &S, nodes: &BTreeSet<NodeKey>) -> bool;

    /// Whether a result carried in `direction` owes a run of its programs where it reaches them: by default a result of every direction does.
    fn runs_on(&self, direction: Direction) -> bool {
        let _ = direction;
        true
    }

    /// What it finds of `outputs`, each program with the path of the file it wrote, in the order [`RunsPrograms::programs`] gives, against `over`, written into `found`. A program it starts of its own, and a wait for a place to start it in, ends when `stop` stops.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn judge(
        &self,
        over: &Over<'_>,
        shape: &S,
        outputs: &[(RepoPath, &Path)],
        stop: &fair_os::Stop,
        found: &mut Findings,
    ) -> Result<(), LayerError>;

    /// What a failing finding of `code` from [`RunsPrograms::judge`] asks, as the layer that states it says: by default a fault the worker must fix.
    fn gap_class(&self, code: &'static DeclaredCode) -> GapClass {
        let _ = code;
        GapClass::Fix
    }
}

/// What a failing finding of a stage's programs asks, which only the stage that states it says ([`RunsPrograms::gap_class`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapClass {
    /// A disagreement between the code and the design, which the worker must fix.
    Fix,
    /// What the code was seen to do departs from the design, and either may be wrong, or the record of what it did: somebody has to find out which.
    Investigate,
    /// Coverage the stage's own programs owe, not yet updated: a result that meets it wakes the stage, and an upstream task leaves it to the stage while the stage has a task open in the change.
    Owed,
    /// An observation the tool cannot make: no fault of the worker, and strict verification still fails.
    Unsupported,
}

/// Per-layer policy governing post-carry adversarial critic and finding-scoped consolidator rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditPolicy {
    /// Runs a single read-only critic round and spawns no consolidators.
    ReadOnly,
    /// Runs up to `max_passes` finding-scoped consolidator passes, optionally followed by a final
    /// verification critic round.
    Consolidate {
        /// Maximum number of finding-scoped consolidator passes per audit cycle.
        max_passes: std::num::NonZeroU32,
        /// Whether the engine runs a verification critic round after the final consolidator pass.
        verify_after_final: bool,
    },
}

impl AuditPolicy {
    /// Default two-pass policy with a final verification critic round.
    pub const DEFAULT: AuditPolicy = AuditPolicy::Consolidate {
        max_passes: std::num::NonZeroU32::MIN.saturating_add(1),
        verify_after_final: true,
    };

    /// Single-pass consolidation policy with no post-consolidation verification critic round.
    pub const ONE_PASS: AuditPolicy = AuditPolicy::Consolidate {
        max_passes: std::num::NonZeroU32::MIN,
        verify_after_final: false,
    };

    /// Maximum number of finding-scoped consolidator passes per audit cycle.
    #[must_use]
    pub const fn max_consolidator_passes(self) -> u32 {
        match self {
            AuditPolicy::ReadOnly => 0,
            AuditPolicy::Consolidate { max_passes, .. } => max_passes.get(),
        }
    }

    /// Whether a critic round after `completed_passes` consolidator passes may spawn another
    /// consolidator pass.
    #[must_use]
    pub const fn spawns_consolidators(self, completed_passes: u32) -> bool {
        completed_passes < self.max_consolidator_passes()
    }

    /// Whether the engine runs another critic round after consolidator pass `pass` closes.
    #[must_use]
    pub const fn verifies_after(self, pass: u32) -> bool {
        match self {
            AuditPolicy::ReadOnly => false,
            AuditPolicy::Consolidate {
                max_passes,
                verify_after_final,
            } => pass < max_passes.get() || verify_after_final,
        }
    }
}

/// One blocking finding emitted by a read-only adversarial critic and routed to a finding-scoped
/// cross-tile consolidator.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CriticFinding {
    /// Editable files under the deliverable targeted by this finding, in deterministic sorted order.
    pub files: Vec<RepoPath>,
    /// What the critic found.
    pub text: LayerWords,
    /// The fix the critic suggested, if any.
    pub suggested: LayerWords,
}

/// How a layer's deliverables run an automatic post-carry adversarial critic and finding-scoped
/// cross-tile consolidator before settling.
pub trait Audits<S>: Send + Sync {
    /// Whether this deliverable (read as `shape` over `over`) triggers the post-carry adversarial
    /// critic and consolidator cycle.
    fn audits(&self, over: &Over<'_>, shape: &S) -> bool;

    /// Consolidator pass and verification policy for this layer's audit cycles.
    fn policy(&self) -> AuditPolicy {
        AuditPolicy::DEFAULT
    }

    /// Whether `path` is an editable source or test file of this deliverable that a finding-scoped
    /// consolidator may be granted write access to.
    fn consolidator_path(&self, over: &Over<'_>, shape: &S, path: &RepoPath) -> bool;

    /// Populates the read-only adversarial critic's brief for `pass` (1-indexed) over `over`.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn critic_brief(
        &self,
        over: &Over<'_>,
        shape: &S,
        pass: u32,
        brief: &mut BriefText,
    ) -> Result<(), LayerError>;

    /// Populates a finding-scoped cross-tile consolidator's brief for one disjoint cluster of
    /// `files` and its `findings` on `pass` (1-indexed) over `over`.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn consolidator_brief(
        &self,
        over: &Over<'_>,
        shape: &S,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
        brief: &mut BriefText,
    ) -> Result<(), LayerError>;
}

/// A capability a layer leaves out: each answer its trait's default.
pub(crate) struct Absent;

impl<S> ReadsEdits<S> for Absent {}
impl<S> RunsTasks<S> for Absent {}

#[cfg(test)]
mod tests {
    use super::AuditPolicy;

    #[test]
    fn audit_policy_decisions_cover_read_only_one_pass_and_multi_pass() {
        assert_eq!(AuditPolicy::ReadOnly.max_consolidator_passes(), 0);
        assert!(!AuditPolicy::ReadOnly.spawns_consolidators(0));
        assert!(!AuditPolicy::ReadOnly.verifies_after(1));

        assert_eq!(AuditPolicy::ONE_PASS.max_consolidator_passes(), 1);
        assert!(AuditPolicy::ONE_PASS.spawns_consolidators(0));
        assert!(!AuditPolicy::ONE_PASS.spawns_consolidators(1));
        assert!(!AuditPolicy::ONE_PASS.verifies_after(1));

        assert_eq!(AuditPolicy::DEFAULT.max_consolidator_passes(), 2);
        assert!(AuditPolicy::DEFAULT.spawns_consolidators(0));
        assert!(AuditPolicy::DEFAULT.spawns_consolidators(1));
        assert!(!AuditPolicy::DEFAULT.spawns_consolidators(2));
        assert!(AuditPolicy::DEFAULT.verifies_after(1));
        assert!(AuditPolicy::DEFAULT.verifies_after(2));

        let two_no_verify = AuditPolicy::Consolidate {
            max_passes: std::num::NonZeroU32::MIN.saturating_add(1),
            verify_after_final: false,
        };
        assert!(two_no_verify.verifies_after(1));
        assert!(!two_no_verify.verifies_after(2));
    }
}
