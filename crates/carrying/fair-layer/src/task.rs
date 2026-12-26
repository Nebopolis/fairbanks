use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use fair_base::{
    FileOf, Files, FilesAs as _, NodeKey, PartKey, Rename, RepoEntry, RepoPath, SavedWord,
    SentWords, Unparsed,
};
use fair_form::{Format, Print, Printer, Printout};
use fair_lang::LayerName;
use serde::{Deserialize, Serialize};

use fair_code::{Fingerprint, ItemKey, Scip};

use crate::engine::{Made, OfDeliverable, OfGranted, OfUnits, Scoped};
use crate::error::Laid;
use crate::{CriticFinding, HandEdit, LayerError, Over, Stands, Transforming, UnitKey, Writing};

/// Files a layer writes, by path from the repository's top; `None` removes the file. The ties table is no file of it: a layer writes rows only through [`crate::TiesOf`].
pub type Writes = BTreeMap<RepoPath, Option<Written>>;

/// A file a layer wrote, printed from its own form, or a person wrote, read from its blob: a store takes it as a printed value, and nothing reads it back.
#[derive(Clone, PartialEq, Eq)]
pub struct Written(Printout);

impl Written {
    /// `value` printed.
    ///
    /// # Errors
    /// The value does not print.
    pub fn of(value: &(impl Print + ?Sized)) -> Result<Written, LayerError> {
        Printout::of(value)
            .map(Written)
            .map_err(|why| LayerError(Laid::Unprinted(why.kind())))
    }

    /// No bytes, as an empty file holds.
    #[must_use]
    pub fn empty() -> Written {
        match Printout::read_bytes(&[]) {
            Ok(none) => Written(none),
            Err(_) => unreachable!("a printout is any bytes"),
        }
    }

    /// UTF-8 text printed verbatim as a file written by a layer.
    #[must_use]
    pub fn text(content: &str) -> Written {
        match Printout::read_bytes(content.as_bytes()) {
            Ok(printed) => Written(printed),
            Err(_) => unreachable!("a printout is any bytes"),
        }
    }

    /// It as printed, as a store compares it with what it holds.
    pub(crate) fn printout(&self) -> &Printout {
        &self.0
    }
}

/// A store writes it as it was printed.
impl Print for Written {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        self.0.print(out)
    }
}

impl std::fmt::Debug for Written {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Written({:?})", self.0)
    }
}

/// What a task's result changed over its input: each path it wrote or removed, whose file the result's tree holds, read only into a form.
#[derive(Clone, Copy)]
pub struct ChangedFiles<'a> {
    files: &'a dyn Files,
    paths: &'a BTreeSet<RepoPath>,
}

impl<'a> ChangedFiles<'a> {
    /// The paths `paths` the result wrote or removed, whose files `files`, the result's tree, holds.
    #[must_use]
    pub fn new(files: &'a dyn Files, paths: &'a BTreeSet<RepoPath>) -> ChangedFiles<'a> {
        ChangedFiles { files, paths }
    }

    /// Each path it wrote or removed.
    pub fn paths(&self) -> impl Iterator<Item = &'a RepoPath> + use<'a> {
        self.paths.iter()
    }

    /// Whether it wrote or removed `path`.
    #[must_use]
    pub fn holds(&self, path: &RepoPath) -> bool {
        self.paths.contains(path)
    }

    /// The file it wrote at `path`, read as `F`; none where it wrote nothing there or removed the file.
    ///
    /// # Errors
    /// The file does not read.
    pub fn read<F: Format>(&self, path: &RepoPath) -> Result<FileOf<F>, LayerError> {
        if !self.holds(path) {
            return Ok(FileOf::Absent);
        }
        Ok(self.files.read_as::<F>(path)?)
    }

    /// The result's tree, which holds what it wrote.
    #[must_use]
    pub fn files(&self) -> &'a dyn Files {
        self.files
    }
}

/// The code index a target's indexer wrote for one tip, decoded once from the bytes its indexer wrote, which every position over that tip reads by reference.
pub struct Index(Scip);

/// An index read from the bytes its indexer wrote.
impl fair_form::Format for Index {
    type Fault = LayerError;

    fn read(raw: fair_form::Raw<'_>) -> Result<Index, LayerError> {
        Scip::read(raw)
            .map(Index)
            .map_err(|why| LayerError(Laid::Index(why)))
    }
}

impl Index {
    /// The index, as code reading joins a code root's references from it.
    #[must_use]
    pub fn scip(&self) -> &Scip {
        &self.0
    }
}

/// Which way a task moves content between the design and a layer's outputs.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    fair_base::Leaf,
)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// From the design to the outputs.
    Carry,
    /// Adopts outputs that exist but no carry reached.
    Import,
    /// From outputs edited by hand up to the design.
    Back,
    /// Brings a person's edit of an output to the design's standard, before it carries back.
    Finish,
}

impl Direction {
    /// Whether a task of it runs from the design toward the outputs, a carry or an import: it takes its tile's units whole and reads the rows its units read, where one toward the design takes its stale units and the rows its layer judges.
    #[must_use]
    pub const fn is_outward(self) -> bool {
        matches!(self, Direction::Carry | Direction::Import)
    }

    /// Whether a result moving this way runs its deliverable's checks: every way but an import, which adopts the outputs as they stand.
    #[must_use]
    pub const fn runs_checks(self) -> bool {
        !matches!(self, Direction::Import)
    }

    /// Whether a task of it is a carry from the design toward the outputs.
    #[must_use]
    pub const fn is_carry(self) -> bool {
        matches!(self, Direction::Carry)
    }

    /// Whether a task of it is a carry back from hand edits to the design.
    #[must_use]
    pub const fn is_back(self) -> bool {
        matches!(self, Direction::Back)
    }

    /// Whether a task of it carries changes between design and outputs, a carry or a carry back.
    #[must_use]
    pub const fn carries_changes(self) -> bool {
        matches!(self, Direction::Carry | Direction::Back)
    }
}

/// A person reads a direction as one plain word.
impl std::fmt::Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Direction::Carry => "carry",
            Direction::Import => "import",
            Direction::Back => "back",
            Direction::Finish => "finish",
        })
    }
}

/// A person reads why a task works as plain words.
impl std::fmt::Display for TaskWhy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            TaskWhy::Import => "import",
            TaskWhy::Follows => "follows",
            TaskWhy::NotCarried => "not carried",
            TaskWhy::InputsChanged => "inputs changed",
            TaskWhy::HandEdit => "hand edit",
            TaskWhy::Upstream => "upstream",
            TaskWhy::Forced => "forced",
            TaskWhy::Pass => "pass",
            TaskWhy::Decided => "decided",
            TaskWhy::Stated => "stated",
            TaskWhy::Shape => "shape",
            TaskWhy::Found => "found",
            TaskWhy::Unrealized => "unrealized",
            TaskWhy::Critic => "critic",
            TaskWhy::Consolidate => "consolidate",
        })
    }
}

/// Why a plan gave a task its work.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    fair_base::Leaf,
)]
#[serde(rename_all = "snake_case")]
pub enum TaskWhy {
    /// It imports files no carry reached.
    Import,
    /// It holds no stale unit and follows an upstream task.
    Follows,
    /// The record holds no part for a stale unit.
    NotCarried,
    /// A stale unit's inputs differ from the record.
    InputsChanged,
    /// A stale unit writes an output edited by hand.
    HandEdit,
    /// It carries back outputs upstream commits alone changed.
    Upstream,
    /// The change forces a stale unit.
    Forced,
    /// It decides a batch of a pass, and holds no unit.
    Pass,
    /// A row a layer whose rows count as foreseen stated in this change woke it.
    Decided,
    /// A row a worker stated in this change woke it, which no row foresaw.
    Stated,
    /// An item it refers to changed shape in this change.
    Shape,
    /// A worker's finding in this change named its output.
    Found,
    /// Its layer finds a unit's output lacks a node placed in it, holds an item of no node, or carries a node that changed since a land last showed it does.
    Unrealized,
    /// Post-carry read-only adversarial critic pass over an audited deliverable.
    Critic,
    /// Finding-scoped cross-tile consolidator resolving critic findings in one disjoint file cluster.
    Consolidate,
}

/// An output item a result added or changed the shape of: the item, and its new fingerprint, none when it went. A saved task holds the shapes that woke it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ShapeMoved {
    /// The item, in its file.
    pub item: ItemKey,
    /// Its new fingerprint, none when it went.
    pub shape: Option<Fingerprint>,
}

/// What one unit gives the other tasks of a change and needs from them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// What its task leaves for others beyond the content of the outputs it writes, which the engine gives for every task.
    pub gives: BTreeSet<Token>,
    /// What its task waits on others for.
    pub needs: BTreeSet<Token>,
}

/// What one task gives another, which every target in use names alike: an output's content, an output's shape, a design part's verification oracle, or a design part as an output carries it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Token {
    /// The content of the output at a path, as a task writes it.
    Content(RepoPath),
    /// The shape of the output at a path, such as a code file's signatures.
    Shape(RepoPath),
    /// The generated verification oracle for a design part, produced before tests and code bodies run.
    Oracle(PartKey),
    /// The compiling public API skeleton for a code deliverable, produced before test generation and bodies.
    Skeleton(PartKey),
    /// Placed pre-body blind interface tests for a code deliverable, produced after `Skeleton` and before `bodies`.
    Tests(PartKey),
    /// A design part, as some output carries it.
    Part(PartKey),
}

impl Token {
    /// Whether an output written by a task (`output`) directly provides this token's content.
    #[must_use]
    pub fn covered_by_output(&self, output: &RepoEntry) -> bool {
        match self {
            Token::Content(path) => output.covers(path),
            Token::Shape(_)
            | Token::Oracle(_)
            | Token::Skeleton(_)
            | Token::Tests(_)
            | Token::Part(_) => false,
        }
    }
}

/// Units of a layer that refer to items whose shape moved: those sure to, and candidates one worker looks over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Referrers {
    /// Each unit sure to refer to the shapes, with them.
    pub sure: Vec<(UnitKey, Vec<ShapeMoved>)>,
    /// Each unit that may, with them.
    pub candidates: Vec<(UnitKey, Vec<ShapeMoved>)>,
}

/// One accepted upstream worker submission summary for a deliverable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpstreamSummary {
    /// Upstream layer that produced the summary.
    pub layer: LayerName,
    /// Summary words submitted by the worker.
    pub summary: SentWords,
}

/// One resolved critic finding from an accepted upstream audit pass for a deliverable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpstreamFinding {
    /// Upstream layer whose audit resolved the finding.
    pub layer: LayerName,
    /// Critic finding with its target files, problem text, and suggested fix.
    pub finding: CriticFinding,
}

/// One check or verification outcome recorded on an accepted upstream task.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UpstreamCheck {
    /// Upstream layer whose task ran the check.
    pub layer: LayerName,
    /// Check identifier (for example `code_lint` or a verification run stage).
    pub check: String,
    /// Whether the check passed.
    pub passed: bool,
    /// Compact outcome text (for example `passed`, `failed`, or no-verdict reason).
    pub summary: String,
}

/// Upstream summaries, resolved critic findings, and verification outcomes collected for a deliverable in the active change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpstreamHints {
    /// Summaries submitted by accepted upstream tasks of the deliverable.
    pub summaries: Vec<UpstreamSummary>,
    /// Resolved critic findings from accepted audit consolidation passes of the deliverable.
    pub findings: Vec<UpstreamFinding>,
    /// Verification and check outcomes recorded on accepted upstream tasks of the deliverable.
    pub verify_outcomes: Vec<UpstreamCheck>,
}

/// What the plan says of one task: the facts a task position reads beside its deliverable and its layer's shape. The engine makes them from its plan ([`Made`]).
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct TaskFacts<'a> {
    /// The units the tile owns, in order.
    pub units: &'a [UnitKey],
    /// The parts above the leaves the tile owns, by key.
    pub parts: &'a [UnitKey],
    /// The owned units that are stale, or a carry back's units across tiles.
    pub stale: &'a [UnitKey],
    /// The design parts the stale units read that changed.
    pub changed: &'a [PartKey],
    /// The nodes whose code a worker answered carries them as it stands, which wait on a person: those open at the task's input and those its own worker answered.
    pub unchanged: &'a BTreeSet<NodeKey>,
    /// No stale unit was carried before.
    pub fresh: bool,
    /// The stale units the change forces.
    pub forced: &'a [UnitKey],
    /// Which way the task moves content.
    pub direction: Direction,
    /// Outputs of the task's deliverable removed by hand, which a carry writes nowhere again.
    pub removed: &'a Scoped<OfDeliverable, Vec<RepoPath>>,
    /// Hand-edited outputs of the task's own units the task writes again whole.
    pub reworks: &'a Scoped<OfGranted, Vec<RepoPath>>,
    /// What stands of the edit under way.
    pub stands: &'a Stands,
    /// The design nodes carry backs carried from hand edits to their outputs.
    pub carried: &'a BTreeSet<NodeKey>,
    /// The files of the task's deliverable git found renamed in the edit's commits.
    pub renamed: &'a Scoped<OfDeliverable, Vec<Rename>>,
    /// The items whose change of shape woke the task.
    pub shapes: &'a [ShapeMoved],
    /// It holds its stale units as candidates across tiles.
    pub wide: bool,
    /// Why the plan gave it work.
    pub why: &'a [TaskWhy],
    /// The change's hand edits of what the task's units write.
    pub edits: &'a Scoped<OfUnits, Vec<HandEdit<'a>>>,
    /// Whether this task's worker has reported at least one finding.
    pub reported: bool,
    /// The nodes a batch asks its worker to compare with their code that no finding of the worker's is on, each of which its result answers; empty for any other task.
    pub compares: &'a BTreeSet<NodeKey>,
    /// Read-only files of the change's parent commit, when available (for incremental transforms).
    pub base_files: Option<&'a dyn Files>,
    /// Accepted upstream worker summaries, resolved critic findings, and verify outcomes for this deliverable.
    pub upstream_hints: &'a UpstreamHints,
}

static NO_NODES: BTreeSet<NodeKey> = BTreeSet::new();
static NO_REMOVED: Scoped<OfDeliverable, Vec<RepoPath>> = Scoped::empty_vec();
static NO_REWORKS: Scoped<OfGranted, Vec<RepoPath>> = Scoped::empty_vec();
static NO_RENAMED: Scoped<OfDeliverable, Vec<Rename>> = Scoped::empty_vec();
static NO_TASK_EDITS: Scoped<OfUnits, Vec<HandEdit<'static>>> = Scoped::empty_vec();
static NO_HINTS: UpstreamHints = UpstreamHints {
    summaries: Vec::new(),
    findings: Vec::new(),
    verify_outcomes: Vec::new(),
};

/// The task that owns the units and moves content in the direction it is made of, with none of them stale, no part changed, and nothing forced, removed, edited, renamed or woken by a shape.
impl<'a> Made for TaskFacts<'a> {
    type Of = (&'a [UnitKey], Direction);

    fn made((units, direction): (&'a [UnitKey], Direction)) -> TaskFacts<'a> {
        TaskFacts {
            units,
            parts: &[],
            stale: &[],
            changed: &[],
            unchanged: &NO_NODES,
            fresh: false,
            forced: &[],
            direction,
            removed: &NO_REMOVED,
            reworks: &NO_REWORKS,
            stands: &crate::change::NO_STANDS,
            carried: &NO_NODES,
            renamed: &NO_RENAMED,
            shapes: &[],
            wide: false,
            why: &[],
            edits: &NO_TASK_EDITS,
            reported: false,
            compares: &NO_NODES,
            base_files: None,
            upstream_hints: &NO_HINTS,
        }
    }
}

/// What one task of a layer sees: its deliverable at the task's input, its layer's shape of it, and the plan's facts of the task. Only the engine's face makes one.
pub struct TaskOver<'a, S> {
    over: &'a Over<'a>,
    shape: &'a S,
    facts: &'a TaskFacts<'a>,
    /// The layer whose task it is, which tells its brief.
    layer: fair_lang::LayerName,
}

impl<'a, S> TaskOver<'a, S> {
    /// The task of `facts` over `over`, read as `shape`, of the layer `layer`.
    pub(crate) fn new(
        over: &'a Over<'a>,
        shape: &'a S,
        facts: &'a TaskFacts<'a>,
        layer: fair_lang::LayerName,
    ) -> Self {
        TaskOver {
            over,
            shape,
            facts,
            layer,
        }
    }

    /// An empty brief of the task, its text the layer's.
    #[must_use]
    pub fn new_brief(&self) -> crate::BriefText {
        crate::BriefText::told_by(crate::Teller::layer(self.layer.clone()))
    }

    /// The deliverable at the task's input: the change's input and the results accepted before it started.
    #[must_use]
    pub fn over(&self) -> &'a Over<'a> {
        self.over
    }

    /// The layer's shape of the deliverable at the task's input.
    #[must_use]
    pub fn shape(&self) -> &'a S {
        self.shape
    }

    /// The plan's facts of the task.
    #[must_use]
    pub fn facts(&self) -> &'a TaskFacts<'a> {
        self.facts
    }
}

/// What a layer reads to order the tasks of a change over one deliverable, beside its shape. The engine makes them from its plan ([`Made`]).
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct OrderFacts<'a> {
    /// The units of its tasks to order.
    pub units: &'a [UnitKey],
    /// The design parts `units` read that the change asks to carry.
    pub changed: &'a Scoped<OfUnits, BTreeSet<PartKey>>,
    /// The parts of `changed` the design before lacks.
    pub added: &'a Scoped<OfUnits, BTreeSet<PartKey>>,
    /// The items whose change of shape woke each unit's task.
    pub shapes: &'a BTreeMap<UnitKey, Vec<ShapeMoved>>,
    /// The code index of the change's tip, when its target has one and a plan reads it.
    pub index: Option<&'a Index>,
}

static NO_PARTS: Scoped<OfUnits, BTreeSet<PartKey>> = Scoped::empty_set();
static NO_SHAPES: BTreeMap<UnitKey, Vec<ShapeMoved>> = BTreeMap::new();

/// The order of the units it is made of, with no part changed, nothing woken by a shape and no index.
impl<'a> Made for OrderFacts<'a> {
    type Of = &'a [UnitKey];

    fn made(units: &'a [UnitKey]) -> OrderFacts<'a> {
        OrderFacts {
            units,
            changed: &NO_PARTS,
            added: &NO_PARTS,
            shapes: &NO_SHAPES,
            index: None,
        }
    }
}

/// Code the engine runs as a step of a task, over the layer's shape `S`: what the task's outputs become.
pub trait Transform<S>: Send + Sync {
    /// What a stuck event calls it.
    fn name(&self) -> StepName;

    /// Writes the task's files and rows into `out`, or refuses, which leaves the task stuck.
    ///
    /// # Errors
    /// A file it reads does not read.
    fn run(
        &self,
        task: &TaskOver<'_, S>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError>;
}

/// A transform's name, as a stuck event shows it and the state saves it: one non-empty line.
#[derive(Clone, Debug, PartialEq, Eq, SavedWord)]
pub struct StepName(std::borrow::Cow<'static, str>);

impl StepName {
    /// The name `text`, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> StepName {
        assert!(
            crate::target::is_label(text),
            "a fixed step name is one non-empty line"
        );
        StepName(std::borrow::Cow::Borrowed(text))
    }
}

impl FromStr for StepName {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<StepName, Unparsed> {
        if crate::target::is_label(text) {
            Ok(StepName(std::borrow::Cow::Owned(text.to_owned())))
        } else {
            Err(Unparsed::new("step's name", text))
        }
    }
}

impl fair_base::Word for StepName {
    fn word(&self) -> impl std::fmt::Display + '_ {
        &*self.0
    }
}

/// The steps a layer's task runs in one direction: zero or more transforms in order, and whether a worker's judgement follows them.
pub struct Steps<'l, S> {
    transforms: Vec<&'l dyn Transform<S>>,
    judgement: bool,
}

impl<'l, S> Steps<'l, S> {
    /// No step: the layer does not run in this direction.
    #[must_use]
    pub fn none() -> Steps<'l, S> {
        Steps {
            transforms: Vec::new(),
            judgement: false,
        }
    }

    /// A worker's judgement alone, with no transform ahead of it.
    #[must_use]
    pub fn judgement() -> Steps<'l, S> {
        Steps {
            transforms: Vec::new(),
            judgement: true,
        }
    }

    /// One transform alone, with no worker's judgement after it.
    #[must_use]
    pub fn transform(transform: &'l dyn Transform<S>) -> Steps<'l, S> {
        Steps {
            transforms: vec![transform],
            judgement: false,
        }
    }

    /// Appends a worker's judgement after this step sequence's transforms.
    #[must_use]
    pub fn then_judgement(mut self) -> Steps<'l, S> {
        self.judgement = true;
        self
    }

    /// Whether the layer runs no step in this direction.
    pub(crate) fn is_empty(&self) -> bool {
        self.transforms.is_empty() && !self.judgement
    }

    /// The transforms in order, and whether a worker's judgement follows them.
    pub(crate) fn into_parts(self) -> (Vec<&'l dyn Transform<S>>, bool) {
        (self.transforms, self.judgement)
    }
}
