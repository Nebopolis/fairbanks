//! The stories' own target: three kinds. The kind `note` is a folder of notes
//! on the design, whose places are its files. Its `list` layer writes the
//! names of the design's nodes with no worker, and keeps their count in its
//! kept folder; its units read the ties table's rows of no code and `places`
//! rows of their nodes, and after a land it
//! places `listed` in its list when the design has it and no row ties it.
//! Its `summary` layer is a worker's, waits on the list, runs the
//! deliverable's checks, and judges the rows of no code: its judgement takes
//! nothing of its own and refuses a stated row of `listed`, the list's, so
//! the engine takes each other row its worker states; after a land it
//! places `summed` in its summary as the list places `listed`, and, in the
//! target that says so, carries a person's edit of its rows back through a
//! worker. So the list and the summary both write `places` rows, and the
//! summary alone judges the rows of no code. In the target that
//! says so, the list's unit reads only the nodes a row ties to no code and
//! stales by the names it lists, and a summary's result wakes what its rows
//! reach. Each reads the project's `lib.rs` as code when it asks whether a
//! task has a question, briefs the parts that changed, and hears the hand
//! edits a land tells it and the removals a cascade tells it. An import adopts
//! both as they stand. Its `pass` layer decides each notes folder's
//! `decided.txt` with no worker, and leaves a batch whose worker writes the
//! folder's `batch.txt`; in the target that says so, it asks instead about
//! each of its own nodes no row ties, as many to a batch as it says, whose
//! workers state rows of no code. A hold that names a layer holds each file a result
//! of it changes that a unit the hold holds writes, by the engine's own test;
//! in the target that says so, the
//! summary takes the holds that name no layer and tests a hold on a node by
//! its summary's line of the node, `NAME: ...`. An indexer of no tool indexes
//! the kind's code. The kind `source` is a folder of the project's code,
//! whose one layer, `link`, is a pass with no unit that judges the rows that
//! carry a node. The kind `draft` is a folder whose places are code
//! files, whose one layer, `draft`, is a worker's that writes its summary
//! as the note kind's does, reads only its deliverable's own nodes, and tests
//! holds by path. The kind `sheet` is a folder of sheets, whose one layer,
//! `sheet`, is a worker's with a unit for each of its deliverable's own
//! nodes, which reads that node and writes `NAME.txt`, and tests holds by
//! path.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use fair_base::{FilesAs as _, InDeliverable, Name, PartKey, RepoDir, RepoEntry, RepoPath, Tier};
use fair_form::Whole;
use fair_lang::{
    CodeFolder, Covering, DeliverableOf, Design, Extension, HeadedFile, KindDecl, KindName,
    LayerName,
};
use fair_layer::{
    Accepting, AfterLanding, AnyKind, AtLanding, BriefText, Decides, Deciding, Direction, HandEdit,
    Indexer, IndexerName, LandOver, Layer, LayerError, LayerFacts, Offered, OrderFacts, Over,
    PartRead, PassFacts, Reads, ReadsEdits, ResultWakes, RunsTasks, Steps, Target, TargetKind,
    TaskOver, Token, Transform, Transforming, UnitKey, Units, Unrealized, Writing,
};
use fair_os::Emitted;
use fair_ties::{CodeRole, TieRole};

/// A deliverable of one of the story's kinds, each a folder of code.
type FolderOf<'d> = DeliverableOf<'d, CodeFolder, Covering>;

/// What the note kind's design check finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, fair_base::Codes)]
#[codes(word = "note")]
enum NoteFinding {
    /// A line of the project's `unchecked.txt`: what the tool says it cannot check.
    #[codes(code = "unchecked", severity = Gap)]
    Unchecked,
}

/// The project's file whose each line the summary layer's design check states as a gap in the tool.
pub(super) static UNCHECKED: RepoPath = fair_base::fixed!(RepoPath, "unchecked.txt");

/// The note kind's declaration.
pub(super) static NOTE: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "note"),
    about: "a folder of notes on the design, whose places are its files",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: NoteFinding::DECLARED,
};

/// The draft kind's declaration.
pub(super) static DRAFT: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "draft"),
    about: "a folder of drafts whose places are code files",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: &[],
};

/// The sheet kind's declaration.
static SHEET: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "sheet"),
    about: "a folder of sheets, one for each of its own nodes",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: &[],
};

/// The source kind's declaration.
pub(super) static SOURCE: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "source"),
    about: "a folder of the project's code",
    fields: &[],
    scope: Covering,
    form: CodeFolder,
    codes: &[],
};

/// The page kind's declaration: one Markdown file whose outline lands in its kept folder.
static PAGE: KindDecl<HeadedFile, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "page"),
    about: "a Markdown page with an after-land outline",
    fields: &[],
    scope: Covering,
    form: HeadedFile {
        extensions: &[fair_base::fixed!(Extension, "md")],
    },
    codes: &[],
};

/// The outline file a page's `after_land` writes in its kept folder.
pub(super) static OUTLINE: RepoPath = fair_base::fixed!(RepoPath, "outline.md");

/// The list's file in the deliverable's folder.
pub(super) static LIST: InDeliverable = fair_base::fixed!(InDeliverable, "list.txt");
/// The summary's file in the deliverable's folder.
pub(super) static SUMMARY: InDeliverable = fair_base::fixed!(InDeliverable, "summary.txt");
/// The count's file in the deliverable's part of the kept folder.
pub(super) static COUNT: RepoPath = fair_base::fixed!(RepoPath, "count");
/// The file the pass decides with no worker, in the deliverable's folder.
pub(super) static DECIDED: InDeliverable = fair_base::fixed!(InDeliverable, "decided.txt");
/// The file a pass's batch has its worker write, in the deliverable's folder.
pub(super) static BATCH: InDeliverable = fair_base::fixed!(InDeliverable, "batch.txt");
/// The file a second pass layer's batch has its worker write, in the deliverable's folder.
pub(super) static SECOND_BATCH: InDeliverable = fair_base::fixed!(InDeliverable, "batch2.txt");
/// The node the list ties after a land, whose stated rows the summary refuses.
pub(super) const LISTED: &str = "listed";
/// The project's code file the layers read, at the repository's top.
pub(super) static LIB: RepoPath = fair_base::fixed!(RepoPath, "lib.rs");
/// The kept folder's name.
pub(super) const KEPT: &str = "notes";

/// The layers the stories' target carries, in the one typed enum of its layer names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StoryLayer {
    List,
    Summary,
    Pass,
    PassTwo,
    Link,
    Draft,
    Place,
    Sheet,
    Page,
}

impl StoryLayer {
    /// Its layer name.
    pub(super) const fn name(self) -> LayerName {
        todo!()
    }
}

/// How often each stage's shape was read over each revision, the revision told by its files, since the last count was taken: the stories' measure of the engine's one reading of a stage's shape per revision.
#[derive(Clone, Default)]
pub(super) struct ShapeReads {
    per_revision: Arc<Mutex<BTreeMap<(String, fair_base::Digest), u64>>>,
    total: Arc<std::sync::atomic::AtomicU64>,
}

impl ShapeReads {
    /// Counts a read of `layer`'s shape over `over`.
    fn read(&self, layer: &LayerName, over: &Over<'_>) -> Result<(), LayerError> {
        todo!()
    }

    /// The most reads of one stage's shape over one revision since the last count, which it clears.
    pub(super) fn most(&self) -> u64 {
        todo!()
    }

    /// Total shape reads across all stages since the last take, resetting the counter to zero.
    pub(super) fn take_total(&self) -> u64 {
        todo!()
    }
}

/// What one stage was told of a change's paths: its deliverable's folder and its layer, what told it, and the paths.
pub(super) type Told = (String, &'static str, Vec<String>);

/// What each stage was told of a change's paths since the last take, in the order told. A stage told no path is not heard.
#[derive(Clone, Default)]
pub(super) struct Heard(Arc<Mutex<Vec<Told>>>);

impl Heard {
    /// Hears `paths` told by `what` to `layer`'s stage over the deliverable that ships `folder`.
    fn tell<'p>(
        &self,
        folder: &RepoDir,
        layer: &LayerName,
        what: &'static str,
        paths: impl Iterator<Item = &'p RepoPath>,
    ) {
        todo!()
    }

    /// What was heard since the last take, which it clears, sorted.
    pub(super) fn take(&self) -> Vec<Told> {
        todo!()
    }
}

/// How many more times the list's judge refuses what its steps wrote, shared with the story that set it.
#[derive(Clone, Default)]
pub(super) struct Refusals(Arc<Mutex<u32>>);

impl Refusals {
    /// A judge that refuses `count` times, then takes what it is given.
    pub(super) fn times(count: u32) -> Refusals {
        todo!()
    }

    /// Whether the judge refuses this time, which counts it.
    fn refuses(&self) -> bool {
        todo!()
    }
}

/// Whether the list and the summary take the findings of workers that ask an edit of their outputs.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Findings {
    /// They take none.
    #[default]
    Left,
    /// They take each.
    Taken,
}

/// The target, whose summary carries a person's edit of its rows back when `back` says so and tests holds by item when `items` says so, whose list reads the tied nodes when `tied` says so and refuses what its steps wrote as `refusals` says, and whose pass asks about nodes when `asks` says so; its layers count their shape reads in `shapes` and tell `heard` what a change told them of its paths.
#[derive(Default)]
pub(super) struct StoryNotes {
    /// The nodes one batch of the note kind's pass asks about, where it asks about each of its own nodes no row ties, whose workers state rows of no code, and decides no file.
    pub asks: Option<usize>,
    /// The units one tile of the sheet layer holds; defaults to 100 when unset.
    pub sheet_room: Option<usize>,
    /// The summary layer carries a person's edit of its rows back.
    pub back: bool,
    /// The list's unit reads only the nodes a row ties to no code, and a summary's result wakes what its rows reach.
    pub tied: bool,
    /// The list and the summary take the findings of workers that ask an edit of their outputs.
    pub findings: Findings,
    /// Where its layers count their shape reads.
    pub shapes: ShapeReads,
    /// What its layers were told of a change's paths.
    pub heard: Heard,
    /// How many times the list's judge refuses what its steps wrote.
    pub refusals: Refusals,
}

/// The target with a second pass layer on the note kind, to test multi-pass staging.
pub(super) struct TwoPasses(pub(super) StoryNotes);

/// Which variant of the story target's kinds to build.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StoryVariant {
    Base,
    SecondPass,
    DirDrafts,
    WakeReads,
    PlacedSheets,
    OwnReads,
}

impl Target for TwoPasses {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

/// The target whose `draft` layer grants its whole folder so nested deliverables can overlap on a file.
pub(super) struct DirDrafts(pub(super) StoryNotes);

impl Target for DirDrafts {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

/// The target whose `draft` layer's `order` needs `notes/summary.txt` only while absent in the revision.
pub(super) struct WakeReadsNotes(pub(super) StoryNotes);

impl Target for WakeReadsNotes {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

/// The target with a fileless upstream `place` layer above `sheet` (room 2 per tile), mirroring `module_map` -> `skeleton`/`bodies`.
pub(super) struct PlacedSheets(pub(super) StoryNotes);

impl Target for PlacedSheets {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

/// The target whose `list` and `summary` layers read only their own deliverable's nodes.
pub(super) struct OwnReadNotes(pub(super) StoryNotes);

impl Target for OwnReadNotes {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

impl Target for StoryNotes {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

impl StoryNotes {
    fn sheet_kind(&self, placed: bool) -> AnyKind {
        todo!()
    }

    fn kinds_with(&self, variant: StoryVariant) -> Vec<AnyKind> {
        todo!()
    }
}

/// The story's page kind: one Markdown file with an after-land outline.
fn page_kind() -> AnyKind {
    todo!()
}

/// An indexer the stories never run: they give the engine its index.
struct NoIndexer;

impl Indexer for NoIndexer {
    fn name(&self) -> IndexerName {
        todo!()
    }

    fn indexes(&self, _: &fair_lang::Design, _: &dyn fair_base::Files) -> bool {
        todo!()
    }

    fn command(&self, _: &Path, _: &Path) -> Command {
        todo!()
    }

    fn failure(&self, out: &Emitted, err: &Emitted) -> fair_base::CrateWords {
        todo!()
    }
}

/// The unit key `name`, a plain one.
fn key(name: &str) -> UnitKey {
    todo!()
}

/// Resolves a node name in `over`'s design for story layers.
fn named_node(over: &Over<'_>, name: &str) -> Option<fair_base::NodeKey> {
    todo!()
}

/// Which of the design's nodes a note layer's unit reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NodesRead {
    /// Every node.
    All,
    /// The nodes a row ties to no code, staling by the names it lists.
    Tied,
    /// The deliverable's own nodes.
    Own,
    /// Each of the deliverable's own nodes, by a unit of its own that writes the node's sheet.
    Each,
}

/// A layer of the note kind: its facts, whether a worker writes its file, the nodes it ties after a land, the nodes whose stated rows it refuses, whether it carries a person's edit of its rows back, which nodes its unit reads, where it counts its shape reads and what it hears of a change's paths. One that takes the holds that name no layer tests holds by item.
struct NoteLayer {
    facts: LayerFacts,
    worker: bool,
    ties: &'static [&'static str],
    refuses: &'static [&'static str],
    back: bool,
    reads: NodesRead,
    shapes: ShapeReads,
    heard: Heard,
    refusals: Refusals,
    grant_dir: bool,
    wake_reads: Option<RepoPath>,
}

fn layer(
    name: StoryLayer,
    upstream: Vec<LayerName>,
    worker: bool,
    ties: &'static [&'static str],
    notes: &StoryNotes,
) -> NoteLayer {
    todo!()
}

/// A note layer's reading of its deliverable: its folder, the file it writes, the parts its unit reads, the names of the design's nodes, and for a sheet layer each own node's part with its sheet.
struct NoteShape {
    folder: RepoDir,
    file: RepoPath,
    reads: Vec<PartKey>,
    names: Vec<String>,
    sheets: Vec<(PartKey, RepoPath)>,
}

/// Each named node of `design`, in order.
pub(super) fn nodes(design: &Design) -> Vec<String> {
    todo!()
}

/// The list's one step, which writes the node names and keeps their count.
struct ListNodes;

static LIST_NODES: ListNodes = ListNodes;

impl Transform<NoteShape> for ListNodes {
    fn name(&self) -> crate::StepName {
        todo!()
    }

    fn run(
        &self,
        task: &TaskOver<'_, NoteShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

impl Layer for NoteLayer {
    type Shape = NoteShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    /// The nodes its deliverable's rows of no code tie are the tied nodes.
    fn shape(&self, over: &Over<'_>, own: FolderOf<'_>) -> Result<NoteShape, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, shape: &NoteShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, NoteShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, NoteShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    /// Refuses what its steps wrote while its refusals last, and each row its worker states of a node another layer ties itself; it takes nothing of its own, so the engine takes every other stated row.
    fn accept(
        &self,
        task: &TaskOver<'_, NoteShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// Hears the land's hand edits; writes nothing.
    fn at_land(
        &self,
        land: &LandOver<'_, NoteShape>,
        _: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// The nodes a `places` row puts in its file that no standing `carries` row there carries, as a note is carried whole.
    fn unrealized(
        &self,
        over: &Over<'_>,
        shape: &NoteShape,
        _: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        todo!()
    }

    /// The nodes the layer ties placed in its file, after the land, where the design has them and no row ties them.
    fn after_land(
        &self,
        land: &LandOver<'_, NoteShape>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<NoteShape>> {
        todo!()
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<NoteShape>> {
        todo!()
    }

    /// The summary layer states each line of the project's `unchecked.txt` as a gap in the tool at the line of the node `color`, which its unit reads.
    fn check(
        &self,
        over: &Over<'_>,
        _: &NoteShape,
        found: &mut fair_layer::Findings,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

/// The engine's answers, but that a cascade's removals are heard.
impl ReadsEdits<NoteShape> for NoteLayer {
    fn forced(
        &self,
        _: &Over<'_>,
        shape: &NoteShape,
        removed: &[RepoPath],
    ) -> Result<bool, LayerError> {
        todo!()
    }
}

impl RunsTasks<NoteShape> for NoteLayer {
    /// Every task has a question, once it read the project's code.
    fn no_question(&self, task: &TaskOver<'_, NoteShape>) -> Result<bool, LayerError> {
        todo!()
    }

    fn order(
        &self,
        over: &Over<'_>,
        _: &NoteShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }
}

/// A minimal page layer for stories: one unit writing the page file, with an outline written in `after_land`.
struct PageLayer {
    facts: LayerFacts,
}

impl PageLayer {
    fn new() -> PageLayer {
        todo!()
    }
}

struct PageShape {
    file: RepoPath,
    outline: RepoPath,
    nodes: Vec<PartKey>,
}

impl Layer for PageLayer {
    type Shape = PageShape;
    type Form = HeadedFile;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedFile, Covering>,
    ) -> Result<PageShape, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, shape: &PageShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, _: Direction) -> Steps<'_, PageShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, PageShape>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn after_land(
        &self,
        land: &LandOver<'_, PageShape>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

/// A pass of either kind: the note kind's, which decides over each notes folder in batches, or the source kind's, which decides nothing and words the rows it judges whose code it cannot place; with where it counts its shape reads.
struct PassLayer {
    facts: LayerFacts,
    of: PassOf,
    shapes: ShapeReads,
}

/// The kind a pass layer is of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PassOf {
    /// The note kind's pass.
    StoryNotes,
    /// A second pass layer on the note kind.
    Second,
    /// The note kind's pass that asks about its own nodes.
    Asks,
    /// The source kind's link pass.
    Source,
}

impl Layer for PassLayer {
    /// Its deliverable's folder.
    type Shape = RepoDir;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(&self, over: &Over<'_>, own: FolderOf<'_>) -> Result<RepoDir, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, _: &RepoDir, _: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, RepoDir> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, RepoDir>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn decides(&self) -> Option<&dyn Decides<RepoDir>> {
        todo!()
    }
}

/// The note kind's pass decides each folder's file and leaves a batch for the other, or asks about each of its own nodes no row ties, by its name; the link pass decides nothing.
impl Decides<RepoDir> for PassLayer {
    fn pass(
        &self,
        over: &Over<'_>,
        folder: &RepoDir,
        _: &PassFacts<'_>,
        out: &mut Writing<'_, Deciding>,
    ) -> Result<(), LayerError> {
        todo!()
    }
}

/// A fileless upstream placement layer for `PlacedSheets`: one unit per own node, no outputs, `find` pointing at the deliverable folder so existing sheets adopt it, and empty `Import` steps.
struct PlaceLayer {
    facts: LayerFacts,
}

impl PlaceLayer {
    fn new() -> PlaceLayer {
        todo!()
    }
}

struct PlaceShape {
    folder: RepoDir,
    nodes: Vec<PartKey>,
}

impl Layer for PlaceLayer {
    type Shape = PlaceShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(&self, over: &Over<'_>, own: FolderOf<'_>) -> Result<PlaceShape, LayerError> {
        todo!()
    }

    fn units(&self, _: &Over<'_>, shape: &PlaceShape, units: &mut Units) {
        todo!()
    }

    fn steps(&self, direction: Direction) -> Steps<'_, PlaceShape> {
        todo!()
    }

    fn brief(&self, task: &TaskOver<'_, PlaceShape>) -> Result<BriefText, LayerError> {
        todo!()
    }
}
