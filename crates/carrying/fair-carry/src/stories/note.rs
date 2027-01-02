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
    CodeFolder, Covering, DeliverableOf, Design, Extension, FieldType, HeadedFile, KindDecl,
    KindField, KindName, LayerName,
};
use fair_layer::{
    Accepting, AfterLanding, AnyKind, AtLanding, BriefText, Decides, Deciding, DesignWork,
    Direction, HandEdit, Indexer, IndexerName, LandOver, Layer, LayerError, LayerFacts, Offered,
    OrderFacts, Over, PartRead, PassFacts, Reads, ReadsEdits, ResultWakes, RunsTasks, Steps,
    Target, TargetKind, TaskOver, Token, Transform, Transforming, UnitKey, Units, Unrealized,
    Writing,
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
    /// A line `wrong` of that file: a fault of each deliverable, at its own line.
    #[codes(code = "wrong", severity = Error)]
    Wrong,
}

/// The project's file whose each line the summary layer's design check states as a gap in the tool.
pub(super) static UNCHECKED: RepoPath = fair_base::fixed!(RepoPath, "unchecked.txt");

/// The findings the notes show.
static FINDINGS: KindField = KindField {
    name: fair_base::fixed!(Name, "findings"),
    ty: FieldType::checks(),
    about: "the check kinds and codes whose findings the notes show",
};

/// The note kind's declaration.
pub(super) static NOTE: KindDecl<CodeFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "note"),
    about: "a folder of notes on the design, whose places are its files",
    fields: &[&FINDINGS],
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
    Rework,
    Critique,
    BuildOn,
    Link,
    Draft,
    Place,
    Sheet,
    Page,
}

impl StoryLayer {
    /// Its layer name.
    pub(super) const fn name(self) -> LayerName {
        match self {
            StoryLayer::List => fair_base::fixed!(LayerName, "list"),
            StoryLayer::Summary => fair_base::fixed!(LayerName, "summary"),
            StoryLayer::Pass => fair_base::fixed!(LayerName, "pass"),
            StoryLayer::PassTwo => fair_base::fixed!(LayerName, "pass_two"),
            StoryLayer::Rework => fair_base::fixed!(LayerName, "rework"),
            StoryLayer::Critique => fair_base::fixed!(LayerName, "critique"),
            StoryLayer::BuildOn => fair_base::fixed!(LayerName, "build_on"),
            StoryLayer::Link => fair_base::fixed!(LayerName, "link"),
            StoryLayer::Draft => fair_base::fixed!(LayerName, "draft"),
            StoryLayer::Place => fair_base::fixed!(LayerName, "place"),
            StoryLayer::Sheet => fair_base::fixed!(LayerName, "sheet"),
            StoryLayer::Page => fair_base::fixed!(LayerName, "page"),
        }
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
        self.total
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut files = String::new();
        for path in over.files().paths(&fair_base::RepoDir::TOP)? {
            let read = over.files().read_as::<fair_base::Digest>(&path)?;
            let digest = read
                .present()?
                .unwrap_or_else(|| fair_base::Digest::of(&[]));
            let _ = writeln!(files, "{path}\t{digest}");
        }
        let stage = format!("{}/{layer}", over.deliverable().key);
        let revision = fair_base::Digest::of(files.as_bytes());
        let mut reads = self
            .per_revision
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *reads.entry((stage, revision)).or_default() += 1;
        Ok(())
    }

    /// The most reads of one stage's shape over one revision since the last count, which it clears.
    pub(super) fn most(&self) -> u64 {
        let mut reads = self
            .per_revision
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let most = reads.values().max().copied().unwrap_or(0);
        reads.clear();
        most
    }

    /// Total shape reads across all stages since the last take, resetting the counter to zero.
    pub(super) fn take_total(&self) -> u64 {
        self.total.swap(0, std::sync::atomic::Ordering::Relaxed)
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
        let mut paths: Vec<String> = paths.map(ToString::to_string).collect();
        if paths.is_empty() {
            return;
        }
        paths.sort();
        let stage = format!("{folder}{layer}");
        let mut heard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        heard.push((stage, what, paths));
    }

    /// What was heard since the last take, which it clears, sorted.
    pub(super) fn take(&self) -> Vec<Told> {
        let mut heard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut taken = std::mem::take(&mut *heard);
        taken.sort();
        taken
    }
}

/// How many more times the list's judge refuses what its steps wrote, shared with the story that set it.
#[derive(Clone, Default)]
pub(super) struct Refusals(Arc<Mutex<u32>>);

impl Refusals {
    /// A judge that refuses `count` times, then takes what it is given.
    pub(super) fn times(count: u32) -> Refusals {
        Refusals(Arc::new(Mutex::new(count)))
    }

    /// Whether the judge refuses this time, which counts it.
    fn refuses(&self) -> bool {
        let mut left = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let refuses = *left > 0;
        *left = left.saturating_sub(1);
        refuses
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
    /// The nodes one batch of the note kind's pass asks about, where it asks about each of its own nodes no row ties, whose workers state rows of the code that carries a node or of no code, and decides no file.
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
    Designs,
}

/// The target whose source kind reworks its design, and compares its nodes with their code, two to a batch.
pub(super) struct DesignedSource(pub(super) StoryNotes);

impl Target for DesignedSource {
    fn kinds(&self) -> Vec<AnyKind> {
        self.0.kinds_with(StoryVariant::Designs)
    }
}

impl Target for TwoPasses {
    fn kinds(&self) -> Vec<AnyKind> {
        self.0.kinds_with(StoryVariant::SecondPass)
    }
}

/// The target whose `draft` layer grants its whole folder so nested deliverables can overlap on a file.
pub(super) struct DirDrafts(pub(super) StoryNotes);

impl Target for DirDrafts {
    fn kinds(&self) -> Vec<AnyKind> {
        self.0.kinds_with(StoryVariant::DirDrafts)
    }
}

/// The target whose `draft` layer's `order` needs `notes/summary.txt` only while absent in the revision.
pub(super) struct WakeReadsNotes(pub(super) StoryNotes);

impl Target for WakeReadsNotes {
    fn kinds(&self) -> Vec<AnyKind> {
        self.0.kinds_with(StoryVariant::WakeReads)
    }
}

/// The target with a fileless upstream `place` layer above `sheet` (room 2 per tile), mirroring `module_map` -> `skeleton`/`bodies`.
pub(super) struct PlacedSheets(pub(super) StoryNotes);

impl Target for PlacedSheets {
    fn kinds(&self) -> Vec<AnyKind> {
        self.0.kinds_with(StoryVariant::PlacedSheets)
    }
}

/// The target whose `list` and `summary` layers read only their own deliverable's nodes.
pub(super) struct OwnReadNotes(pub(super) StoryNotes);

impl Target for OwnReadNotes {
    fn kinds(&self) -> Vec<AnyKind> {
        self.0.kinds_with(StoryVariant::OwnReads)
    }
}

impl Target for StoryNotes {
    fn kinds(&self) -> Vec<AnyKind> {
        self.kinds_with(StoryVariant::Base)
    }
}

impl StoryNotes {
    fn sheet_kind(&self, placed: bool) -> AnyKind {
        let mut sheet = layer(StoryLayer::Sheet, Vec::new(), true, &[], self);
        sheet.reads = NodesRead::Each;
        if let Some(room) = self.sheet_room {
            sheet.facts.room = room;
        }
        let mut kind = TargetKind {
            decl: &SHEET,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "sheets"),
        };
        if placed {
            let mut place = PlaceLayer::new();
            place.facts.room = 2;
            sheet.facts.upstream = vec![StoryLayer::Place.name()];
            kind.layers.push(Box::new(place));
        }
        kind.layers.push(Box::new(sheet));
        kind.into_any()
    }

    /// The source kind: its link pass, and with `designs` a rework, a critique and the work that builds on a design before it, and the comparisons in its place.
    fn source_kind(&self, designs: bool) -> AnyKind {
        let pass = |layer: StoryLayer| PassLayer {
            facts: LayerFacts::new(layer.name()),
            of: PassOf::Source,
            shapes: self.shapes.clone(),
        };
        let mut link = pass(StoryLayer::Link);
        link.facts.rows.judges = BTreeSet::from([TieRole::code(CodeRole::CARRIES)]);
        let mut layers: Vec<Box<dyn fair_layer::engine::LayerOf<CodeFolder, Covering>>> =
            Vec::new();
        if designs {
            link.facts.room = 2;
            link.facts.design_work = Some(DesignWork::Compare);
            link.facts.rows.states = BTreeSet::from([TieRole::code(CodeRole::CARRIES)]);
            link.facts.rows.writes = BTreeSet::from([TieRole::code(CodeRole::CARRIES)]);
            let mut rework = pass(StoryLayer::Rework);
            rework.facts.design_work = Some(DesignWork::Rework);
            rework.facts.rows.states = BTreeSet::from([TieRole::code(CodeRole::CARRIES)]);
            rework.facts.rows.writes = BTreeSet::from([TieRole::code(CodeRole::CARRIES)]);
            layers.push(Box::new(rework));
            for (layer, work) in [
                (StoryLayer::Critique, DesignWork::Critique),
                (StoryLayer::BuildOn, DesignWork::BuildOn),
            ] {
                let mut whole = pass(layer);
                whole.facts.design_work = Some(work);
                layers.push(Box::new(whole));
            }
        }
        layers.push(Box::new(link));
        TargetKind {
            decl: &SOURCE,
            layers,
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "sources"),
        }
        .into_any()
    }

    fn kinds_with(&self, variant: StoryVariant) -> Vec<AnyKind> {
        let none = BTreeSet::from([TieRole::NONE]);
        let places = BTreeSet::from([TieRole::code(CodeRole::PLACES)]);
        let mut list = layer(StoryLayer::List, Vec::new(), false, &[LISTED], self);
        list.refusals = self.refusals.clone();
        list.facts.rows.reads = none.union(&places).copied().collect();
        list.facts.rows.writes.clone_from(&places);
        list.facts.takes_findings = self.findings == Findings::Taken;
        if self.tied {
            list.reads = NodesRead::Tied;
        } else if variant == StoryVariant::OwnReads {
            list.reads = NodesRead::Own;
        }
        let upstream = vec![StoryLayer::List.name()];
        let mut summary = layer(StoryLayer::Summary, upstream, true, &["summed"], self);
        if variant == StoryVariant::OwnReads {
            summary.reads = NodesRead::Own;
        }
        summary.facts.runs_checks = true;
        summary.facts.takes_findings = self.findings == Findings::Taken;
        summary.facts.rows.states.clone_from(&none);
        summary.facts.rows.judges = none;
        summary.facts.rows.writes = places;
        summary.back = self.back;
        summary.refuses = list.ties;
        if self.tied {
            summary.facts.result_wakes = ResultWakes::Always;
        }
        let mut pass = PassLayer {
            facts: LayerFacts::new(StoryLayer::Pass.name()),
            of: PassOf::StoryNotes,
            shapes: self.shapes.clone(),
        };
        if let Some(room) = self.asks {
            pass.of = PassOf::Asks;
            pass.facts.room = room;
            let roles = BTreeSet::from([TieRole::NONE, TieRole::code(CodeRole::CARRIES)]);
            pass.facts.rows.states.clone_from(&roles);
            pass.facts.rows.writes = roles;
        }
        let mut draft = layer(StoryLayer::Draft, Vec::new(), true, &[], self);
        draft.reads = NodesRead::Own;
        draft.grant_dir = variant == StoryVariant::DirDrafts;
        draft.back = draft.grant_dir && self.back;
        draft.wake_reads = (variant == StoryVariant::WakeReads).then(|| {
            "notes/summary.txt"
                .parse()
                .unwrap_or_else(|_| unreachable!("valid path"))
        });
        let mut note_kind = TargetKind {
            decl: &NOTE,
            layers: vec![Box::new(list), Box::new(summary), Box::new(pass)],
            rows: Vec::new(),
            indexer: Some(Box::new(NoIndexer)),
            kept: fair_base::fixed!(Name, KEPT),
        };
        if variant == StoryVariant::SecondPass {
            let pass_two = PassLayer {
                facts: LayerFacts::new(StoryLayer::PassTwo.name()),
                of: PassOf::Second,
                shapes: self.shapes.clone(),
            };
            note_kind.layers.push(Box::new(pass_two));
        }
        vec![
            note_kind.into_any(),
            self.source_kind(variant == StoryVariant::Designs),
            TargetKind {
                decl: &DRAFT,
                layers: vec![Box::new(draft)],
                rows: Vec::new(),
                indexer: None,
                kept: fair_base::fixed!(Name, "drafts"),
            }
            .into_any(),
            self.sheet_kind(variant == StoryVariant::PlacedSheets),
            page_kind(),
        ]
    }
}

/// The story's page kind: one Markdown file with an after-land outline.
fn page_kind() -> AnyKind {
    TargetKind {
        decl: &PAGE,
        layers: vec![Box::new(PageLayer::new())],
        rows: Vec::new(),
        indexer: None,
        kept: fair_base::fixed!(Name, "pages"),
    }
    .into_any()
}

/// An indexer the stories never run: they give the engine its index.
pub(super) struct NoIndexer;

impl Indexer for NoIndexer {
    fn name(&self) -> IndexerName {
        fair_base::fixed!(IndexerName, "none")
    }

    fn indexes(&self, _: &dyn fair_base::Files) -> bool {
        true
    }

    fn command(&self, _: &Path, _: &Path) -> Command {
        Command::new("true")
    }

    fn failure(&self, out: &Emitted, err: &Emitted) -> fair_base::CrateWords {
        fair_base::said!(&format!("{out}{err}"))
    }
}

/// The unit key `name`, a plain one.
fn key(name: &str) -> UnitKey {
    name.parse().unwrap_or_else(|_| unreachable!("a plain key"))
}

/// Resolves a node name in `over`'s design for story layers.
fn named_node(over: &Over<'_>, name: &str) -> Option<fair_base::NodeKey> {
    let parsed: fair_lang::NodeName = name.parse().ok()?;
    over.design().resolve(&parsed).ok()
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
    let mut facts = LayerFacts::new(name.name());
    facts.upstream = upstream;
    facts.tier = Some(Tier::LIGHT);
    facts.room = 100;
    NoteLayer {
        facts,
        worker,
        ties,
        refuses: &[],
        back: false,
        reads: NodesRead::All,
        shapes: notes.shapes.clone(),
        heard: notes.heard.clone(),
        refusals: Refusals::default(),
        grant_dir: false,
        wake_reads: None,
    }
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
    let mut names: Vec<String> = (design.parts().iter())
        .filter_map(|part| Some(part.as_node()?.label.path()?.to_string()))
        .collect();
    names.sort();
    names
}

/// The list's one step, which writes the node names and keeps their count.
struct ListNodes;

static LIST_NODES: ListNodes = ListNodes;

impl Transform<NoteShape> for ListNodes {
    fn name(&self) -> crate::StepName {
        fair_base::fixed!(crate::StepName, "list")
    }

    fn run(
        &self,
        task: &TaskOver<'_, NoteShape>,
        out: &mut Writing<'_, Transforming>,
    ) -> Result<(), LayerError> {
        let names = &task.shape().names;
        let list = format!("{}\n", names.join("\n"));
        out.write(task.shape().file.clone(), &Whole(list))?;
        let kept = task.over().kept();
        out.write(kept.join(&COUNT), &Whole(names.len().to_string()))?;
        Ok(())
    }
}

impl Layer for NoteLayer {
    type Shape = NoteShape;
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    /// The nodes its deliverable's rows of no code tie are the tied nodes.
    fn shape(&self, over: &Over<'_>, own: FolderOf<'_>) -> Result<NoteShape, LayerError> {
        let folder = own.ships();
        self.shapes.read(&self.facts.name, over)?;
        let tied: BTreeSet<fair_base::NodeKey> = (over.rows_of(TieRole::NONE)?)
            .filter_map(|row| row.tie().node())
            .collect();
        let reads = (over.design().parts().iter())
            .filter_map(|part| Some((part.key(), part.as_node()?.key)))
            .filter(|(_, node)| match self.reads {
                NodesRead::All => true,
                NodesRead::Tied => tied.contains(node),
                NodesRead::Own | NodesRead::Each => over.holds_node(*node),
            })
            .map(|(part, _)| part)
            .collect();
        let sheets = (over.design().parts().iter())
            .filter(|_| self.reads == NodesRead::Each)
            .filter_map(|part| {
                let node = part.as_node()?;
                let name = node.label.path()?.last();
                let sheet = folder.join(&format!("{name}.txt").parse().unwrap());
                over.holds_node(node.key).then(|| (part.key(), sheet))
            })
            .collect();
        Ok(NoteShape {
            folder: folder.clone(),
            file: (if self.worker { &SUMMARY } else { &LIST }).under(folder),
            reads,
            names: nodes(over.design()),
            sheets,
        })
    }

    fn units(&self, _: &Over<'_>, shape: &NoteShape, units: &mut Units) {
        if self.reads == NodesRead::Each {
            for (part, sheet) in &shape.sheets {
                let file = RepoEntry::File(sheet.clone());
                let unit_key = UnitKey::of_part(part);
                let unit = units.unit(unit_key.clone());
                unit.read(part.clone(), PartRead::Content);
                unit.write(file.clone()).find(file);
                for upstream in &self.facts.upstream {
                    unit.wait_on(upstream.clone(), unit_key.clone());
                }
            }
            return;
        }
        let unit = units.unit(key(self.facts.name.name().as_str()));
        for part in &shape.reads {
            unit.read(part.clone(), PartRead::Content);
        }
        if self.reads == NodesRead::Tied {
            for name in &shape.names {
                unit.stale_on(&fair_base::Digest::of(name.as_bytes()));
            }
        }
        let file = RepoEntry::File(shape.file.clone());
        unit.write(file.clone()).find(file);
        if self.grant_dir {
            unit.write(RepoEntry::Dir(shape.folder.clone()));
        }
        for upstream in &self.facts.upstream {
            unit.wait_on(upstream.clone(), key(upstream.name().as_str()));
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, NoteShape> {
        match (direction, self.worker) {
            (Direction::Carry, false) => Steps::transform(&LIST_NODES),
            (Direction::Back, true) if self.back => Steps::judgement(),
            (Direction::Carry, true) => Steps::judgement(),
            (Direction::Import | Direction::Finish | Direction::Back, _) => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, NoteShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        let changed: Vec<String> = (task.facts().changed.iter())
            .map(PartKey::to_string)
            .collect();
        let line = format!(
            "Summarize the design in {}. Changed: {}.",
            task.shape().file,
            changed.join(", ")
        );
        brief.push(fair_base::CitedText::from(&line));
        Ok(brief)
    }

    /// Refuses what its steps wrote while its refusals last, and each row its worker states of a node another layer ties itself; it takes nothing of its own, so the engine takes every other stated row.
    fn accept(
        &self,
        task: &TaskOver<'_, NoteShape>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        if !self.worker && self.refusals.refuses() {
            out.refuse(fair_base::CitedText::from("The list does not read."));
        }
        for row in offered.stated() {
            let refused = (self.refuses.iter())
                .find(|name| row.node().is_some() && named_node(task.over(), name) == row.node());
            if let Some(name) = refused {
                let why = format!("The list ties {name} itself: state no row of it.");
                out.refuse_row(row, fair_base::CitedText::from(&why));
            }
        }
        Ok(())
    }

    /// Hears the land's hand edits; writes nothing.
    fn at_land(
        &self,
        land: &LandOver<'_, NoteShape>,
        _: &mut Writing<'_, AtLanding>,
    ) -> Result<(), LayerError> {
        let edits = land.facts().edits.iter().map(HandEdit::path);
        self.heard
            .tell(&land.shape().folder, &self.facts.name, "land", edits);
        Ok(())
    }

    /// The nodes a `places` row puts in its file that no standing `carries` row there carries, as a note is carried whole.
    fn unrealized(
        &self,
        over: &Over<'_>,
        shape: &NoteShape,
        _: &UnitKey,
    ) -> Result<Unrealized, LayerError> {
        let in_file = |row: &fair_ties::ResolvedRow<'_>| {
            row.tie()
                .file()
                .is_some_and(|file| file.path.under(&shape.folder) == shape.file)
        };
        let itemed: BTreeSet<fair_base::NodeKey> = (over
            .rows_of(TieRole::code(CodeRole::CARRIES))?)
        .filter(|row| in_file(row) && row.fallen().is_none())
        .filter_map(|row| row.tie().node())
        .collect();
        let mut lacks = Unrealized::default();
        for row in over.rows_of(TieRole::code(CodeRole::PLACES))? {
            if let Some(node) = row
                .tie()
                .node()
                .filter(|node| in_file(&row) && !itemed.contains(node))
            {
                lacks.nodes.insert(node);
            }
        }
        Ok(lacks)
    }

    /// The nodes the layer ties placed in its file, after the land, where the design has them and no row ties them.
    fn after_land(
        &self,
        land: &LandOver<'_, NoteShape>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        let file = if self.worker { &SUMMARY } else { &LIST };
        for name in self.ties {
            let Some(node) = named_node(land.over(), name) else {
                continue;
            };
            if land.over().of_node(node)?.next().is_none() {
                let _ = out
                    .rows()
                    .code(node, CodeRole::PLACES, file.clone(), None)?;
            }
        }
        Ok(())
    }

    fn tasks(&self) -> Option<&dyn RunsTasks<NoteShape>> {
        Some(self)
    }

    fn edits(&self) -> Option<&dyn ReadsEdits<NoteShape>> {
        Some(self)
    }

    /// The summary layer states each line of the project's `unchecked.txt` as a gap in the tool at the line of the node `color`, which its unit reads; but `wrong` as an error, and `fails` as its own failure.
    fn check(
        &self,
        over: &Over<'_>,
        _: &NoteShape,
        found: &mut fair_layer::Findings,
    ) -> Result<(), LayerError> {
        if self.facts.name != StoryLayer::Summary.name() {
            return Ok(());
        }
        let Some(color) = named_node(over, "color") else {
            return Ok(());
        };
        let Some(part) = over.design().part(&PartKey::Section(color)) else {
            return Ok(());
        };
        if let Some(Whole(text)) = over.files().read_as::<Whole>(&UNCHECKED)?.present()? {
            for line in text.lines() {
                if line == "fails" {
                    return Err(LayerError::unanswered("the check fails".to_owned()));
                }
                if line == "wrong" {
                    let code = NoteFinding::Wrong.declared();
                    found.finding(code, fair_base::said!(line));
                    continue;
                }
                let code = NoteFinding::Unchecked.declared();
                found.finding_at(code, &part.at(), fair_base::said!(line));
            }
        }
        Ok(())
    }
}

/// The engine's answers, but that a layer that writes its whole folder carries a file added there back, and that a cascade's removals are heard.
impl ReadsEdits<NoteShape> for NoteLayer {
    fn addition_carries_back(
        &self,
        _: &Over<'_>,
        _: &NoteShape,
        _: &UnitKey,
        _: &RepoPath,
    ) -> Result<bool, LayerError> {
        Ok(self.grant_dir)
    }

    fn forced(
        &self,
        _: &Over<'_>,
        shape: &NoteShape,
        removed: &[RepoPath],
    ) -> Result<bool, LayerError> {
        self.heard
            .tell(&shape.folder, &self.facts.name, "forced", removed.iter());
        Ok(false)
    }
}

impl RunsTasks<NoteShape> for NoteLayer {
    /// Every task has a question, once it read the project's code.
    fn no_question(&self, task: &TaskOver<'_, NoteShape>) -> Result<bool, LayerError> {
        (task.over().reading().read(&LIB)).map_err(LayerError::from)?;
        Ok(false)
    }

    fn order(
        &self,
        over: &Over<'_>,
        _: &NoteShape,
        facts: &OrderFacts<'_>,
    ) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        let Some(target) = &self.wake_reads else {
            return Ok(BTreeMap::new());
        };
        if over.files().is_file(target)? {
            return Ok(BTreeMap::new());
        }
        let mut out = BTreeMap::new();
        for unit in facts.units {
            out.insert(
                unit.clone(),
                Reads {
                    gives: BTreeSet::new(),
                    needs: BTreeSet::from([Token::Content(target.clone())]),
                },
            );
        }
        Ok(out)
    }
}

/// A minimal page layer for stories: one unit writing the page file, with an outline written in `after_land`.
struct PageLayer {
    facts: LayerFacts,
}

impl PageLayer {
    fn new() -> PageLayer {
        let mut facts = LayerFacts::new(StoryLayer::Page.name());
        facts.tier = Some(Tier::LIGHT);
        facts.room = 100;
        PageLayer { facts }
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
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        own: DeliverableOf<'_, HeadedFile, Covering>,
    ) -> Result<PageShape, LayerError> {
        let nodes = (over.design().parts().iter())
            .filter_map(|part| Some(PartKey::Section(part.as_node()?.key)))
            .collect();
        Ok(PageShape {
            file: own.ships().clone(),
            outline: over.kept().join(&OUTLINE),
            nodes,
        })
    }

    fn units(&self, _: &Over<'_>, shape: &PageShape, units: &mut Units) {
        let unit = units.unit(key("page"));
        unit.write(RepoEntry::File(shape.file.clone()))
            .land(RepoEntry::File(shape.outline.clone()))
            .find(RepoEntry::File(shape.file.clone()));
        for part in &shape.nodes {
            unit.read(part.clone(), PartRead::Content);
        }
    }

    fn steps(&self, _: Direction) -> Steps<'_, PageShape> {
        Steps::judgement()
    }

    fn brief(&self, task: &TaskOver<'_, PageShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&format!(
            "Write {}.",
            task.shape().file
        )));
        Ok(brief)
    }

    fn after_land(
        &self,
        land: &LandOver<'_, PageShape>,
        out: &mut Writing<'_, AfterLanding>,
    ) -> Result<(), LayerError> {
        let shape = land.shape();
        let page = land
            .over()
            .files()
            .read_as::<Whole>(&shape.file)?
            .present()?
            .map_or_else(String::new, |Whole(text)| text);
        let text = format!("# Outline\n\n{page}");
        out.write(shape.outline.clone(), &Whole(text))?;
        Ok(())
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
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: FolderOf<'_>) -> Result<RepoDir, LayerError> {
        self.shapes.read(&self.facts.name, over)?;
        Ok(own.ships().clone())
    }

    fn units(&self, _: &Over<'_>, _: &RepoDir, _: &mut Units) {}

    fn steps(&self, direction: Direction) -> Steps<'_, RepoDir> {
        match direction {
            Direction::Carry => Steps::judgement(),
            Direction::Import | Direction::Back | Direction::Finish => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, RepoDir>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        let line = format!("Decide the batch in {}.", BATCH.under(task.shape()));
        brief.push(fair_base::CitedText::from(&line));
        Ok(brief)
    }

    fn decides(&self) -> Option<&dyn Decides<RepoDir>> {
        Some(self)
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
        match self.of {
            PassOf::StoryNotes => {}
            PassOf::Second => {
                let batch = SECOND_BATCH.under(folder);
                if !over.files().is_file(&batch)? {
                    let text = fair_base::CitedText::from("Write ")
                        .cite(fair_base::Cited::from(batch.clone()))
                        .text(".");
                    out.batch(
                        fair_base::fixed!(UnitKey, "batch2"),
                        text,
                        vec![RepoEntry::File(batch)],
                    );
                }
                return Ok(());
            }
            PassOf::Source => return Ok(()),
            PassOf::Asks => {
                for node in over.nodes().filter_map(|part| part.as_node()) {
                    if over.of_node(node.key)?.next().is_none()
                        && let Some(path) = node.label.path()
                    {
                        let question =
                            fair_base::CitedText::new().cite(fair_base::Cited::from(path.clone()));
                        out.ask(node.key, question);
                    }
                }
                return Ok(());
            }
        }
        let decided = DECIDED.under(folder);
        if !over.files().is_file(&decided)? {
            out.write(decided, &Whole("decided\n".to_owned()))?;
        }
        let batch = BATCH.under(folder);
        if !over.files().is_file(&batch)? {
            let text = fair_base::CitedText::from("Write ")
                .cite(fair_base::Cited::from(batch.clone()))
                .text(".");
            out.batch(
                fair_base::fixed!(UnitKey, "batch"),
                text,
                vec![RepoEntry::File(batch)],
            );
        }
        Ok(())
    }
}

/// A fileless upstream placement layer for `PlacedSheets`: one unit per own node, no outputs, `find` pointing at the deliverable folder so existing sheets adopt it, and empty `Import` steps.
struct PlaceLayer {
    facts: LayerFacts,
}

impl PlaceLayer {
    fn new() -> PlaceLayer {
        let mut facts = LayerFacts::new(StoryLayer::Place.name());
        facts.tier = Some(Tier::LIGHT);
        facts.room = 2;
        PlaceLayer { facts }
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
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: FolderOf<'_>) -> Result<PlaceShape, LayerError> {
        let nodes = (over.nodes())
            .filter_map(|part| {
                let node = part.as_node()?;
                node.label.path().map(|_| part.key())
            })
            .collect();
        Ok(PlaceShape {
            folder: own.ships().clone(),
            nodes,
        })
    }

    fn units(&self, _: &Over<'_>, shape: &PlaceShape, units: &mut Units) {
        for part in &shape.nodes {
            units
                .unit(UnitKey::of_part(part))
                .read(part.clone(), PartRead::Content)
                .find(RepoEntry::Dir(shape.folder.clone()));
        }
    }

    fn steps(&self, direction: Direction) -> Steps<'_, PlaceShape> {
        if direction.carries_changes() {
            Steps::judgement()
        } else {
            Steps::none()
        }
    }

    fn brief(&self, task: &TaskOver<'_, PlaceShape>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from("Place the nodes."));
        Ok(brief)
    }
}
