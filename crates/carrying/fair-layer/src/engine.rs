//! The engine's face of the contract. [`InUse`] is the kinds the targets in use declare, read once at the contract's edge. A layer is held as an [`AnyLayer`], which hides its shape. [`Revision`] owns one project at one revision with each layer of each kind in use over each deliverable of its kind, each by its [`Stage`], made once as the revision is read: the one place a deliverable is paired with a layer, so a position never runs over a deliverable of another kind. Each stage's shape and units are read the first time a position over the revision asks, and kept while the revision lives, and the holds of the design on the stage are resolved from them then, by the one rule of which stage a hold is on. [`StageAt`] is one stage over its revision, and every position the engine calls is a call of it. Only this module makes the values a position reads and writes, and the engine makes the facts it hands a position through [`Made`] alone.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use fair_base::{
    BlobId, DeclaredCode, Files, KeptFolder, Name, NamedPath, NodeKey, Outlined, PartKey, RepoDir,
    RepoEntry, RepoPath, StatedFinding, Tier,
};
use fair_lang::{
    AnyDecl, DeliverableOf, Design, FindingCites, Form, Kind, KindDecl, KindName, Kinds, LayerName,
    Rule,
};
use fair_os::{Processes, Runner};
use fair_project::{CodeCommit, Compared, Due, ProjectAt, Repository, StatedTies, Submitted};
use fair_ties::{TieRole, TiesEditing};

use crate::{
    Accepting, Active, AfterLanding, AnyDerives, AnyKind, AtLanding, AuditPolicy, BriefText,
    ChangeId, ChangedFiles, CriticFinding, Deciding, Departing, DeriveName, DesignWork, Direction,
    Findings, Found, GapClass, Gone, HandEdit, Index, Indexer, LandFacts, LandOver, Layer,
    LayerError, LayerFacts, LayerWords, Noted, Offered, OrderFacts, Over, PartRead, PassFacts,
    Reads, ReadsEdits, Referrers, RowHead, RowKind, Runs, RunsTasks, ShapeMoved, StageProgram,
    StatedCells, StepName, TargetKind, TaskFacts, TaskOver, Teller, TiesOf, Transform,
    Transforming, Unit, UnitKey, Units, Unrealized, Writes, Writing,
};

use crate::error::Laid;
use crate::layer::Absent;
use crate::pass::History;
use sealed::{CheckRuns, Frame as _};

pub use crate::pass::{AskedBefore, Batch};
pub use crate::paths::{OfDeliverable, OfGranted, OfUnits, Scoped, UnitPaths};
pub use crate::stage::{LayerInUse, Stage, StageKey};
pub use crate::units::UnitTree;
pub use crate::writing::Wrote;

/// A value the engine makes for a position from its own state, of what it names, with every other field unset, which the engine then sets: a task's, an order's and a land's facts, a code index and a change's id. Only this crate's values are made so.
///
/// A target makes none of its own:
///
/// ```compile_fail,E0277
/// struct Forged;
/// impl fair_layer::engine::Made for Forged {
///     type Of = ();
///     fn made((): ()) -> Forged {
///         Forged
///     }
/// }
/// ```
pub trait Made: sealed::Own + Sized {
    /// What it is made of.
    type Of;

    /// It, made of `of`.
    fn made(of: Self::Of) -> Self;
}

/// What the engine reads of a unit its layer stated, once, as the stage's work keeps its own record of it. Only [`Unit`] is one.
///
/// A target states no unit of its own:
///
/// ```compile_fail,E0277
/// use fair_base::RepoEntry;
/// use fair_layer::{PartRead, UnitKey};
/// struct Forged;
/// impl fair_layer::engine::StatedUnit for Forged {
///     fn reads(&self) -> &[(fair_base::PartKey, PartRead)] { &[] }
///     fn also(&self) -> &[fair_layer::StaleLine] { &[] }
///     fn outputs(&self) -> &[RepoEntry] { &[] }
///     fn landed(&self) -> &[RepoEntry] { &[] }
///     fn waits_on(&self) -> &[(fair_lang::LayerName, UnitKey)] { &[] }
///     fn follows(&self) -> &[(fair_lang::LayerName, UnitKey)] { &[] }
///     fn found(&self) -> &[RepoEntry] { &[] }
///     fn new_files(&self) -> &[fair_base::RepoPath] { &[] }
///     fn gone(&self) -> &[fair_base::RepoPath] { &[] }
///     fn size(&self) -> usize { 1 }
/// }
/// ```
pub trait StatedUnit: sealed::Own {
    /// The design parts it reads.
    fn reads(&self) -> &[(PartKey, PartRead)];

    /// The design nodes it reads, of the parts it reads: the one rule of which nodes a unit reads.
    fn nodes(&self) -> impl Iterator<Item = NodeKey> {
        self.reads().iter().filter_map(|(part, _)| part.node())
    }

    /// The lines that stale it beside what it reads.
    fn also(&self) -> &[crate::StaleLine];

    /// Repository inputs whose edits require reconsidering this unit's digest.
    fn watched(&self) -> &[RepoPath];

    /// What it writes, which is its tile's grant.
    fn outputs(&self) -> &[RepoEntry];

    /// Extra paths a forward-carry worker may also edit (for example, crate-root boundary cleanup
    /// in already-waited child modules) without claiming ownership of them for hand-edit routing.
    fn extra_grants(&self) -> &[RepoEntry] {
        &[]
    }

    /// The extra grants that order its tasks beside other units' tasks that edit them, as shared outputs do.
    fn edits(&self) -> &[RepoEntry] {
        &[]
    }

    /// What only its layer's land writes, which no grant holds.
    fn landed(&self) -> &[RepoEntry];

    /// The units of upstream layers it waits on.
    fn waits_on(&self) -> &[(LayerName, UnitKey)];

    /// The units of upstream layers it runs after and follows.
    fn follows(&self) -> &[(LayerName, UnitKey)];

    /// The outputs whose files show its content already exists.
    fn found(&self) -> &[RepoEntry];

    /// The files no carry reached that it imports.
    fn new_files(&self) -> &[RepoPath];

    /// The files a carry wrote and the tree lacks that it imports.
    fn gone(&self) -> &[RepoPath];

    /// Its size, as a tile's room counts it.
    fn size(&self) -> usize;
}

#[expect(
    unnameable_types,
    reason = "the seal of the layers and kinds the engine holds, of their stages and of a stage's shape"
)]
pub(crate) mod sealed {
    use std::sync::Arc;

    use fair_base::{Name, RepoDir, RepoPath, StatedFinding};
    use fair_lang::{AnyDecl, DeliverableOf, Design, FindingCites, Form, KindName, Rule};
    use fair_os::Runner;

    use super::{AnyLayer, Gone, LayerError, LayerFacts, LayerInUse, Noted, ProjectAt, Stage};
    use super::{Found, Indexer, RowKind, StageAt};

    /// One kind in use as the contract's edge reads it: its name as the language read it, the target's kind with its layers, rows and indexer, and its kept folder, `.fair/NAME/`, read from its name.
    pub struct KindInUse {
        pub(super) name: KindName,
        pub(super) kind: Box<dyn Erased>,
        pub(super) kept: RepoDir,
        pub(super) layers: Vec<LayerInUse>,
    }

    /// How this machine runs each check of the project: the environment it gives it, and what runs it.
    #[derive(Clone, Copy)]
    pub struct CheckRuns<'a> {
        pub(crate) env: &'a [(String, String)],
        pub(crate) runner: &'a dyn Runner,
    }

    /// Seals [`super::AnyLayer`]: only a [`crate::Layer`] is held.
    pub trait Sealed {
        /// The rows it opens of `gone`.
        fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError>;

        /// What it finds of `design` as a whole.
        fn check_design(&self, design: &Design) -> Vec<StatedFinding<FindingCites>>;
    }

    /// Seals [`super::LayerOf`]: only the engine's face pairs a layer with a deliverable, of its kind's form `F` and scope rule `R`.
    pub trait Typed<F: Form, R: Rule> {
        /// The layer over `own`, a deliverable of its kind `kind`, with its handle `layer`, its shape not yet read.
        fn slot<'a>(
            &'a self,
            kind: &'a KindInUse,
            layer: LayerInUse,
            own: DeliverableOf<'a, F, R>,
            found: &'a Found,
            runs: CheckRuns<'a>,
        ) -> Box<dyn Slot + 'a>;
    }

    /// Seals [`crate::AnyKind`]: a target's kind as the engine holds it, its form and scope rule hidden. Only a [`crate::TargetKind`] is one.
    pub(crate) trait Erased: Send + Sync {
        /// Its declaration, as the language reads it.
        fn decl(&self) -> &'static dyn AnyDecl;

        /// Its layer at `at` in the order they run; none past the last.
        fn layer(&self, at: usize) -> Option<Arc<dyn AnyLayer>>;

        /// The kinds of rows its layers open.
        fn rows(&self) -> &[&'static RowKind];

        /// What indexes its code.
        fn indexer(&self) -> Option<&dyn Indexer>;

        /// The name of its folder in the shared folder.
        fn kept(&self) -> &Name;

        /// Each of its layers over each deliverable of it `design` declares, in layer order, then the design's order, `kind` being it as the edge read it: the one place a deliverable is paired with a layer.
        fn slots<'a>(
            &'a self,
            kind: &'a KindInUse,
            design: &'a Design,
            found: &'a Found,
            runs: CheckRuns<'a>,
        ) -> Vec<Box<dyn Slot + 'a>>;
    }

    /// One layer over one deliverable, held by the revision it was made for, its shape and units read the first time a position over that revision asks.
    pub trait Slot {
        /// Its stage.
        fn stage(&self) -> &Stage;

        /// The layer's facts.
        fn facts(&self) -> &LayerFacts;

        /// The stage over `at`, the revision that holds it.
        fn view<'s>(&'s self, at: &'s ProjectAt<'s>) -> Box<dyn StageAt + 's>;

        /// Whether the layer says a result carried in `direction` that changes `nodes` reaches what it judges of its programs' outputs over `at`, the revision that holds it.
        fn runs_reached(
            &self,
            at: &ProjectAt<'_>,
            nodes: &std::collections::BTreeSet<fair_base::NodeKey>,
            direction: super::Direction,
        ) -> Result<bool, LayerError>;
    }

    /// Seals [`super::StageAt`]: only this module's view of a stage is one.
    pub trait Viewed {}

    /// Seals [`super::Made`] and [`super::StatedUnit`]: only this crate's values are made by the engine or stated as a unit.
    pub trait Own {}

    /// What a deliverable ships, as the engine frames a row's file and a code selector's place in it.
    pub trait Frame {
        /// The folder it is, where it is one.
        fn folder(&self) -> Option<&RepoDir>;
    }

    impl Frame for RepoDir {
        fn folder(&self) -> Option<&RepoDir> {
            Some(self)
        }
    }

    impl Frame for RepoPath {
        fn folder(&self) -> Option<&RepoDir> {
            None
        }
    }

    impl Frame for fair_lang::HeadedPath {
        fn folder(&self) -> Option<&RepoDir> {
            self.as_folder()
        }
    }
}

/// The versions of an output in a hand edit. Recorded edits retain the original saved fields.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum EditBlobs {
    /// The file was carried before this edit.
    Recorded {
        /// Its last carried version.
        was: BlobId,
        /// Its new version, absent on removal.
        now: Option<BlobId>,
    },
    /// A file added under a carried unit.
    Added {
        /// The version added.
        now: BlobId,
    },
}

impl EditBlobs {
    /// The versions a cascade can rework, absent for a removal.
    #[must_use]
    pub fn kept(&self) -> Option<(Option<&BlobId>, &BlobId)> {
        match self {
            Self::Recorded { was, now } => Some((Some(was), now.as_ref()?)),
            Self::Added { now } => Some((None, now)),
        }
    }
}

impl sealed::Own for ChangeId {}
impl sealed::Own for HandEdit<'_> {}
impl sealed::Own for LandFacts<'_> {}
impl sealed::Own for OrderFacts<'_> {}
impl sealed::Own for TaskFacts<'_> {}
impl sealed::Own for Unit {}

/// A layer as the engine holds it, its shape hidden. It is implemented for every [`Layer`] and no other type.
pub trait AnyLayer: sealed::Sealed + Send + Sync {
    /// Its facts.
    fn facts(&self) -> &LayerFacts;

    /// How it runs: as a pass where it decides as one, else planned.
    fn runs(&self) -> Runs;

    /// Whether it carries its outputs back to the design: it runs a step in that direction.
    fn carries_back(&self) -> bool;

    /// Whether it reports units referring to moved shapes.
    fn tracks_referrers(&self) -> bool;

    /// Post-carry adversarial audit policy for this layer, or `None` when it does not audit.
    fn audit_policy(&self) -> Option<AuditPolicy>;

    /// Whether its layer supports post-carry adversarial critic + consolidator auditing.
    fn has_audits(&self) -> bool {
        self.audit_policy().is_some()
    }
}

/// A layer of a kind whose declaration carries the form `F` and the scope rule `R`, as that kind holds it ([`TargetKind`]). It is implemented for every [`Layer`] of that form and rule and no other type.
pub trait LayerOf<F: Form, R: Rule>: AnyLayer + sealed::Typed<F, R> {}

impl<L: Layer> LayerOf<L::Form, L::Rule> for L {}

/// A target kind with its layers stored behind `Arc`, so each [`Stage`] holds its layer value directly.
struct ErasedKind<F: Form, R: Rule> {
    decl: &'static KindDecl<F, R>,
    layers: Vec<Arc<dyn LayerOf<F, R>>>,
    rows: Vec<&'static RowKind>,
    indexer: Option<Box<dyn Indexer>>,
    kept: Name,
}

/// Erases `kind`'s form and scope rule for [`AnyKind`].
pub(crate) fn erase_kind<F: Form, R: Rule>(kind: TargetKind<F, R>) -> Box<dyn sealed::Erased> {
    Box::new(ErasedKind {
        decl: kind.decl,
        layers: kind.layers.into_iter().map(Arc::from).collect(),
        rows: kind.rows,
        indexer: kind.indexer,
        kept: kind.kept,
    })
}

impl<F: Form, R: Rule> sealed::Erased for ErasedKind<F, R> {
    fn decl(&self) -> &'static dyn AnyDecl {
        self.decl
    }

    fn layer(&self, at: usize) -> Option<Arc<dyn AnyLayer>> {
        let layer: Arc<dyn LayerOf<F, R>> = Arc::clone(self.layers.get(at)?);
        Some(layer)
    }

    fn rows(&self) -> &[&'static RowKind] {
        &self.rows
    }

    fn indexer(&self) -> Option<&dyn Indexer> {
        self.indexer.as_deref()
    }

    fn kept(&self) -> &fair_base::Name {
        &self.kept
    }

    fn slots<'a>(
        &'a self,
        kind: &'a KindInUse,
        design: &'a Design,
        found: &'a Found,
        runs: CheckRuns<'a>,
    ) -> Vec<Box<dyn sealed::Slot + 'a>> {
        let mut slots = Vec::new();
        for (layer, handle) in self.layers.iter().zip(kind.layers()) {
            for own in design.deliverables().of(self.decl) {
                slots.push(layer.slot(kind, handle.clone(), own, found, runs));
            }
        }
        slots
    }
}

/// One transform step of a stage over its revision, ready to run without re-indexing.
pub trait StageTransform: sealed::Viewed {
    /// What a stuck event calls it.
    fn name(&self) -> StepName;

    /// Runs the transform over `facts`, writing its rows into `rows`, a change opened over the tree it writes over.
    ///
    /// # Errors
    /// The layer fails.
    fn run(
        &self,
        facts: &TaskFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Transforming>, LayerError>;
}

/// The units of a stage: its tree in source order and each unit by key behind a shared `Arc`.
pub type StageUnits<'a> = (&'a [UnitTree], &'a BTreeMap<UnitKey, Arc<Unit>>);

/// One layer over one deliverable of its kind at one revision: every position of the layer the engine calls, each over that revision, its shape the one the revision keeps. Only a [`Revision`] gives one.
pub trait StageAt: sealed::Viewed {
    /// The layer, whose facts, steps and capabilities every reader of a stage asks through it.
    fn layer(&self) -> &LayerInUse;

    /// Its stage: the deliverable's key and the layer.
    fn stage(&self) -> &Stage;

    /// The layer's units over the deliverable, as the revision keeps them: its tree in source order, and each unit by key behind a shared `Arc`.
    ///
    /// # Errors
    /// The layer's shape does not read, it states a unit or a part in two places, or a unit waits on a layer not upstream.
    fn units(&self) -> Result<StageUnits<'_>, LayerError>;

    /// The size of each of `units` the layer measures.
    ///
    /// # Errors
    /// The layer fails.
    fn measure(&self, units: &[UnitKey]) -> Result<Vec<(UnitKey, usize)>, LayerError>;

    /// What each unit of `facts.units` gives and needs.
    ///
    /// # Errors
    /// The layer fails.
    fn order(&self, facts: &OrderFacts<'_>) -> Result<BTreeMap<UnitKey, Reads>, LayerError>;

    /// Whether the task of `facts` has no question.
    ///
    /// # Errors
    /// The layer fails.
    fn no_question(&self, facts: &TaskFacts<'_>) -> Result<bool, LayerError>;

    /// The transforms of this stage in `direction`, in order, and whether a worker's judgement follows them.
    fn steps(&self, direction: Direction) -> (Vec<Box<dyn StageTransform + '_>>, bool);

    /// Whether the task's transforms leave nothing to judge.
    ///
    /// # Errors
    /// The layer fails.
    fn tools_settle(&self, facts: &TaskFacts<'_>) -> Result<bool, LayerError>;

    /// The tier the task's worker runs on where the layer gives it one of its own.
    ///
    /// # Errors
    /// The layer fails.
    fn tier(&self, facts: &TaskFacts<'_>) -> Result<Option<Tier>, LayerError>;

    /// The layer's part of the task's brief.
    ///
    /// # Errors
    /// The layer fails.
    fn brief(&self, facts: &TaskFacts<'_>) -> Result<BriefText, LayerError>;

    /// The folder from which the layer reads its own code rows, including stage copies.
    fn tie_folder(&self) -> Option<&RepoDir>;

    /// Read declared symbols and preflight the same rows that acceptance will read.
    ///
    /// # Errors
    /// The workspace cannot be read.
    fn preview_ties(
        &self,
        facts: &TaskFacts<'_>,
        design: &Design,
        files: &dyn Files,
        ties: &StatedTies,
        paths: &[RepoPath],
        report: &mut Vec<String>,
    ) -> Result<Vec<String>, LayerError>;

    /// The layer's judgement of the task's result `changed` over the merged tree `files` and its `design`, with what its worker handed back, its rows written into `rows`, a change opened over that tree: each worker's row read against the deliverable and `design` first, a row that does not read refused for the worker before the layer is asked, and after the layer's judgement each row the worker stated that the layer did not refuse taken.
    ///
    /// # Errors
    /// The layer fails.
    fn accept(
        &self,
        facts: &TaskFacts<'_>,
        design: &Design,
        files: &dyn Files,
        changed: ChangedFiles<'_>,
        submitted: &Submitted,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Accepting>, LayerError>;

    /// What the task of `facts` still owes, read over this revision, the one that holds its result's files and every row the result takes ([`crate::Layer::owes`]).
    ///
    /// # Errors
    /// The layer fails.
    fn owes(&self, facts: &TaskFacts<'_>) -> Result<Vec<LayerWords>, LayerError>;

    /// What the layer finds `unit`'s output lacks against the design at this revision, whatever the carry record says.
    ///
    /// # Errors
    /// The layer fails.
    fn unrealized(&self, unit: &UnitKey) -> Result<Unrealized, LayerError>;
    /// The layer's land step before the move check, its rows written into `rows`.
    ///
    /// # Errors
    /// The layer fails.
    fn at_land(
        &self,
        facts: &LandFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<AtLanding>, LayerError>;

    /// The layer's land step after the move check, its rows written into `rows`.
    ///
    /// # Errors
    /// The layer fails.
    fn after_land(
        &self,
        facts: &LandFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<AfterLanding>, LayerError>;

    /// The layer's findings for the whole design check, each stated under a code its target declares at the place stated, the deliverable's own line for none.
    ///
    /// # Errors
    /// The layer fails.
    fn findings(&self) -> Result<Vec<StatedFinding<FindingCites>>, LayerError>;

    /// The programs that check the deliverable; none when the layer runs none.
    ///
    /// # Errors
    /// The layer's shape does not read.
    fn programs(&self) -> Result<Vec<StageProgram>, LayerError>;

    /// Whether this layer implements [`RunsPrograms`](crate::RunsPrograms), even before any program files exist on disk.
    fn is_program_runner(&self) -> bool;

    /// The layer's findings of its programs' `outputs`, in the order [`StageAt::programs`] gives, each stated under a code its target declares.
    ///
    /// # Errors
    /// The layer fails.
    fn judged(
        &self,
        outputs: &[(RepoPath, &Path)],
    ) -> Result<Vec<StatedFinding<FindingCites>>, LayerError> {
        Ok(self
            .judgement(outputs, &fair_os::Stop::default())?
            .into_found())
    }

    /// The stage's findings and the test observations that accompanied them, whose own programs `stop` ends.
    ///
    /// # Errors
    /// The layer fails.
    fn judgement(
        &self,
        outputs: &[(RepoPath, &Path)],
        stop: &fair_os::Stop,
    ) -> Result<Findings, LayerError>;

    /// What a failing finding `code` from [`StageAt::judged`] asks, as the layer says ([`crate::RunsPrograms::gap_class`]); a fault the worker must fix where the layer runs no program.
    fn gap_class(&self, code: &'static DeclaredCode) -> GapClass;

    /// The rows of the kinds that recheck or that a land opens, as they hold.
    ///
    /// # Errors
    /// The layer fails.
    fn noted(&self) -> Result<Vec<Noted>, LayerError>;

    /// The sections of the layer's outline that state one of `parts`, when it keeps one.
    ///
    /// # Errors
    /// The layer fails.
    fn outline(&self, parts: &BTreeSet<PartKey>) -> Result<Option<Outlined>, LayerError>;

    /// The units a hand edit reaches, when the layer tells them finer than the file.
    ///
    /// # Errors
    /// The layer fails.
    fn units_of_edit(&self, edit: &HandEdit) -> Result<Option<Vec<UnitKey>>, LayerError>;

    /// Whether a new file in this unit's outputs carries back.
    ///
    /// # Errors
    /// The layer fails.
    fn addition_carries_back(&self, unit: &UnitKey, path: &RepoPath) -> Result<bool, LayerError>;

    /// Whether a person's removal of `unit`'s outputs carries back, while `left` says which other outputs stay.
    ///
    /// # Errors
    /// The layer fails.
    fn removal_carries_back(
        &self,
        unit: &UnitKey,
        left: &dyn Fn(&RepoPath) -> bool,
    ) -> Result<bool, LayerError>;

    /// Whether a cascade whose edits removed the outputs `removed` runs every unit of the layer.
    ///
    /// # Errors
    /// The layer fails.
    fn forced(&self, removed: &Scoped<OfDeliverable, Vec<RepoPath>>) -> Result<bool, LayerError>;

    /// Whether a carry back of the layer's outputs that edited `edited` keeps the outputs' shape.
    ///
    /// # Errors
    /// The layer fails.
    fn keeps_shape(&self, edited: &dyn Fn(&RepoPath) -> bool) -> Result<bool, LayerError>;

    /// The items of `changed` that are new or whose shape changed against this revision.
    ///
    /// # Errors
    /// The layer fails.
    fn shapes(&self, changed: ChangedFiles<'_>) -> Result<Vec<ShapeMoved>, LayerError>;

    /// The layer's units that refer to an item of `shapes`.
    ///
    /// # Errors
    /// The layer fails.
    fn referrers(
        &self,
        shapes: &[ShapeMoved],
        index: Option<&Index>,
    ) -> Result<Referrers, LayerError>;

    /// The outputs of `changed` whose shape departs from the design's copy.
    ///
    /// # Errors
    /// The layer fails.
    fn departing(
        &self,
        changed: &Scoped<OfDeliverable, Vec<RepoPath>>,
    ) -> Result<Vec<Departing>, LayerError>;

    /// What the layer, a pass, decides over the deliverable with the history of `repository` up to its code commit `head`, its rows written into `rows`; nothing for a layer that decides nothing. The nodes it asks about and those it says have no id are kept only where they lie in the deliverable's scope.
    ///
    /// # Errors
    /// The layer fails.
    fn pass(
        &self,
        history: (&Repository, &CodeCommit),
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Deciding>, LayerError>;

    /// Which of `asked` that lie in the deliverable's scope stay open with no row that places them.
    ///
    /// # Errors
    /// The layer fails.
    fn unplaced(&self, asked: &[NodeKey]) -> Result<Vec<NodeKey>, LayerError>;

    /// How many decisions stay open.
    ///
    /// # Errors
    /// The layer fails.
    fn open_count(&self) -> Result<usize, LayerError>;

    /// The batches of the layer's work on the deliverable's design, where it does any and the deliverable takes it: one that writes the design again, those that compare the nodes due it by `compared` with their code, those that changed first, those that question the design, or the one that builds on it where `before.finds` says that it has something to take up. None asks about a node of `before.spent`, a comparison asks less of a node of `before.compared`, and work on the whole design asks about the deliverable.
    ///
    /// # Errors
    /// The layer's shape, a design file or a file a row names does not read.
    fn design_batches(
        &self,
        compared: &Compared<'_>,
        before: &AskedBefore,
    ) -> Result<Vec<(Due, Batch)>, LayerError>;

    /// Whether this deliverable runs the post-carry adversarial critic and consolidator cycle.
    ///
    /// # Errors
    /// The layer's shape does not read.
    fn audits(&self) -> Result<bool, LayerError>;

    /// Whether `path` is an editable source or test file of this deliverable eligible for a
    /// finding-scoped consolidator write grant.
    ///
    /// # Errors
    /// The layer's shape does not read.
    fn consolidator_path(&self, path: &RepoPath) -> Result<bool, LayerError>;

    /// The read-only adversarial critic's brief for `pass` (1-indexed).
    ///
    /// # Errors
    /// The layer fails.
    fn critic_brief(&self, pass: u32) -> Result<BriefText, LayerError>;

    /// The finding-scoped consolidator's brief for one disjoint cluster of `files` and `findings`
    /// on `pass` (1-indexed).
    ///
    /// # Errors
    /// The layer fails.
    fn consolidator_brief(
        &self,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
    ) -> Result<BriefText, LayerError>;
}

impl<L: Layer> AnyLayer for L {
    fn facts(&self) -> &LayerFacts {
        Layer::facts(self)
    }

    fn runs(&self) -> Runs {
        match Layer::decides(self) {
            Some(_) => Runs::Pass,
            None => Runs::Planned,
        }
    }

    fn carries_back(&self) -> bool {
        !Layer::steps(self, Direction::Back).is_empty()
    }

    fn tracks_referrers(&self) -> bool {
        Layer::edits(self).is_some_and(ReadsEdits::tracks_referrers)
    }

    fn audit_policy(&self) -> Option<AuditPolicy> {
        Layer::audits(self).map(crate::Audits::policy)
    }
}

impl<L: Layer> sealed::Sealed for L {
    fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError> {
        Layer::removed(self, gone)
    }

    fn check_design(&self, design: &Design) -> Vec<StatedFinding<FindingCites>> {
        Layer::check_design(self, design)
    }
}

impl<L: Layer> sealed::Typed<L::Form, L::Rule> for L {
    fn slot<'a>(
        &'a self,
        kind: &'a KindInUse,
        handle: LayerInUse,
        own: DeliverableOf<'a, L::Form, L::Rule>,
        found: &'a Found,
        runs: CheckRuns<'a>,
    ) -> Box<dyn sealed::Slot + 'a> {
        let key = own.deliverable().key;
        let kept = handle.kept_of(key);
        Box::new(Lazy {
            layer: self,
            kind,
            stage: Stage {
                deliverable: key,
                layer: handle,
            },
            own,
            part: kind.part_of(key),
            kept,
            found,
            runs,
            shape: OnceCell::new(),
            units: OnceCell::new(),
        })
    }
}

/// The units one stage lays over its revision.
struct LaidUnits {
    tree: Vec<UnitTree>,
    units: BTreeMap<UnitKey, Arc<Unit>>,
}

/// A layer over one deliverable of its kind, by its stage, typed by its kind's declaration, its shape and its units each read once, when first asked.
struct Lazy<'a, L: Layer> {
    layer: &'a L,
    kind: &'a KindInUse,
    stage: Stage,
    own: DeliverableOf<'a, L::Form, L::Rule>,
    part: RepoDir,
    kept: RepoDir,
    found: &'a Found,
    runs: CheckRuns<'a>,
    shape: OnceCell<Result<L::Shape, LayerError>>,
    units: OnceCell<Result<LaidUnits, LayerError>>,
}

impl<'a, L: Layer> Lazy<'a, L> {
    /// The deliverable at `at`, the revision that holds it, as every position of the stage reads it.
    fn over<'s>(&'s self, at: &'s ProjectAt<'s>) -> Over<'s> {
        Over::new(
            at,
            self.own.deliverable(),
            &self.part,
            &self.kept,
            self.found,
            self.runs,
        )
    }

    /// The folder its deliverable ships, where it ships one: the frame of a row's file.
    fn folder(&self) -> Option<&'a RepoDir> {
        self.own.ships().folder()
    }

    /// The layer's shape of `over`, its deliverable at the revision that holds it.
    fn shape(&self, over: &Over<'_>) -> Result<&L::Shape, LayerError> {
        let shape = self.shape.get_or_init(|| self.layer.shape(over, self.own));
        shape.as_ref().map_err(Clone::clone)
    }

    /// The units the layer lays over its shape of `over`.
    fn units(&self, over: &Over<'_>) -> Result<&LaidUnits, LayerError> {
        let units = self.units.get_or_init(|| {
            let mut units = Units::new();
            self.layer.units(over, self.shape(over)?, &mut units);
            if let Some(key) = units.stated_twice() {
                return Err(LayerError(Laid::StatedTwice(key.clone())));
            }
            let (tree, units) = units.into_parts();
            let name = &Layer::facts(self.layer).name;
            for (key, unit) in &units {
                let waited = unit.waits_on().iter().chain(unit.follows());
                if let Some((layer, _)) = waited
                    .into_iter()
                    .find(|(on, _)| !self.kind.above(name, on))
                {
                    return Err(LayerError(Laid::Downstream {
                        unit: key.clone(),
                        layer: layer.clone(),
                    }));
                }
            }
            let units = units
                .into_iter()
                .map(|(key, unit)| (key, Arc::new(unit)))
                .collect();
            Ok(LaidUnits { tree, units })
        });
        units.as_ref().map_err(Clone::clone)
    }
}

impl<L: Layer> sealed::Slot for Lazy<'_, L> {
    fn stage(&self) -> &Stage {
        &self.stage
    }

    fn facts(&self) -> &LayerFacts {
        Layer::facts(self.layer)
    }

    fn view<'s>(&'s self, at: &'s ProjectAt<'s>) -> Box<dyn StageAt + 's> {
        Box::new(Shaped {
            lazy: self,
            over: self.over(at),
        })
    }

    fn runs_reached(
        &self,
        at: &ProjectAt<'_>,
        nodes: &BTreeSet<NodeKey>,
        direction: Direction,
    ) -> Result<bool, LayerError> {
        let Some(runs) = self.layer.runs().filter(|runs| runs.runs_on(direction)) else {
            return Ok(false);
        };
        Ok(runs.reached(self.shape(&self.over(at))?, nodes))
    }
}

/// A layer over one deliverable at one revision, by its stage, with what its revision keeps of the stage.
struct Shaped<'s, 'a, L: Layer> {
    lazy: &'s Lazy<'a, L>,
    over: Over<'s>,
}

impl<L: Layer> sealed::Viewed for Shaped<'_, '_, L> {}

impl<'s, L: Layer> Shaped<'s, '_, L> {
    /// The layer's shape of the deliverable at this revision.
    fn shape(&self) -> Result<&'s L::Shape, LayerError> {
        self.lazy.shape(&self.over)
    }

    /// The task of `facts` over this revision.
    fn task<'t>(&'t self, facts: &'t TaskFacts<'t>) -> Result<TaskOver<'t, L::Shape>, LayerError> {
        Ok(TaskOver::new(
            &self.over,
            self.shape()?,
            facts,
            self.layer(),
        ))
    }

    /// The land of `facts` over this revision.
    fn land<'t>(&'t self, facts: &'t LandFacts<'t>) -> Result<LandOver<'t, L::Shape>, LayerError> {
        Ok(LandOver::new(&self.over, self.shape()?, facts))
    }

    /// The layer, with its shape's type.
    fn typed(&self) -> &'s L {
        self.lazy.layer
    }

    /// The layer's name, the teller of the words its positions state.
    fn layer(&self) -> LayerName {
        Layer::facts(self.typed()).name.clone()
    }

    /// The layer's way of running its tasks, its defaults where it has none.
    fn works(&self) -> &'s dyn RunsTasks<L::Shape> {
        self.typed().tasks().unwrap_or(&Absent)
    }

    /// The change `rows` bound to this deliverable and the layer's roles.
    fn rows<'w>(&'w self, rows: &'w mut TiesEditing<'_>) -> TiesOf<'w> {
        TiesOf::new(
            rows,
            self.over.deliverable().key,
            &Layer::facts(self.typed()).rows,
        )
    }

    /// Whether the node at `path` lies in the deliverable's scope, whether or not it has an id.
    fn holds_path(&self, path: &fair_base::NodePath) -> bool {
        if let Ok(key) = self
            .over
            .design()
            .resolve(&fair_lang::NodeName::from(path.clone()))
        {
            return self.over.holds_node(key);
        }
        let steps = path.steps();
        let folder = (self.over.design().parts().iter())
            .map(|part| part.file.folder())
            .filter(|folder| {
                let names = folder.names();
                names.len() < steps.len() && steps.starts_with(names)
            })
            .max_by_key(|folder| folder.names().len());
        folder.is_some_and(|folder| self.over.deliverable().holds(folder))
    }
}

/// One bound transform of a stage over its revision.
struct BoundTransform<'t, 's, 'a, L: Layer> {
    shaped: &'t Shaped<'s, 'a, L>,
    transform: &'t dyn Transform<L::Shape>,
}

impl<L: Layer> sealed::Viewed for BoundTransform<'_, '_, '_, L> {}

impl<L: Layer> StageTransform for BoundTransform<'_, '_, '_, L> {
    fn name(&self) -> StepName {
        self.transform.name()
    }

    fn run(
        &self,
        facts: &TaskFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Transforming>, LayerError> {
        let task = self.shaped.task(facts)?;
        let mut out = Writing::new(self.shaped.rows(rows), self.shaped.layer());
        self.transform.run(&task, &mut out)?;
        Ok(out.wrote())
    }
}

impl<L: Layer> StageAt for Shaped<'_, '_, L> {
    fn layer(&self) -> &LayerInUse {
        &self.lazy.stage.layer
    }

    fn stage(&self) -> &Stage {
        &self.lazy.stage
    }

    fn units(&self) -> Result<StageUnits<'_>, LayerError> {
        let laid = self.lazy.units(&self.over)?;
        Ok((&laid.tree, &laid.units))
    }

    fn measure(&self, units: &[UnitKey]) -> Result<Vec<(UnitKey, usize)>, LayerError> {
        let measured = self.works().measure(&self.over, self.shape()?, units)?;
        Ok(measured
            .into_iter()
            .map(|(unit, size)| (unit, size.max(1)))
            .collect())
    }

    fn order(&self, facts: &OrderFacts<'_>) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        self.works().order(&self.over, self.shape()?, facts)
    }

    fn no_question(&self, facts: &TaskFacts<'_>) -> Result<bool, LayerError> {
        self.works().no_question(&self.task(facts)?)
    }

    fn steps(&self, direction: Direction) -> (Vec<Box<dyn StageTransform + '_>>, bool) {
        let (transforms, judges) = Layer::steps(self.typed(), direction).into_parts();
        let bound = transforms
            .into_iter()
            .map(|transform| -> Box<dyn StageTransform + '_> {
                Box::new(BoundTransform {
                    shaped: self,
                    transform,
                })
            })
            .collect();
        (bound, judges)
    }

    fn tools_settle(&self, facts: &TaskFacts<'_>) -> Result<bool, LayerError> {
        self.works().tools_settle(&self.task(facts)?)
    }

    fn tier(&self, facts: &TaskFacts<'_>) -> Result<Option<Tier>, LayerError> {
        self.works().tier(&self.task(facts)?)
    }

    fn brief(&self, facts: &TaskFacts<'_>) -> Result<BriefText, LayerError> {
        let task = self.task(facts)?;
        let mut brief = self.typed().brief(&task)?;
        let over = task.over();
        let key = over.deliverable().key;
        let checks: Vec<_> = (over.design().deliverables().checks().iter())
            .filter(|c| c.of.is_none() || c.of == Some(key))
            .collect();
        if !checks.is_empty() && facts.direction != Direction::Back {
            let mut text = fair_base::CitedText::<FindingCites>::from(
                "\nThe checks your tree declares for this deliverable: ",
            );
            for (at, check) in checks.iter().enumerate() {
                if at > 0 {
                    text = text.text(", ");
                }
                text = text.cite(check.name.clone());
            }
            text = text.text(
                ". Run each with the `check` tool by that name. It runs them with this machine's check settings, which your own commands do not get.\n",
            );
            brief.push_own(fair_base::said!(text));
        }
        Ok(brief)
    }

    fn tie_folder(&self) -> Option<&RepoDir> {
        if Layer::facts(self.typed()).states_in_kept {
            Some(self.over.kept())
        } else {
            self.lazy.folder()
        }
    }

    fn preview_ties(
        &self,
        facts: &TaskFacts<'_>,
        design: &Design,
        files: &dyn Files,
        ties: &StatedTies,
        paths: &[RepoPath],
        report: &mut Vec<String>,
    ) -> Result<Vec<String>, LayerError> {
        for path in paths {
            let inventory = match self.over.reading().read_in(path, files) {
                Ok(Some(file)) => file
                    .items()
                    .into_iter()
                    .flat_map(fair_code::CodeItems::every)
                    .filter_map(fair_code::CodeItem::symbol)
                    .map(|symbol| fair_base::Word::word(symbol).to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                Ok(None) => "no file".to_owned(),
                Err(err) if err.file().is_some() => "cannot parse file".to_owned(),
                Err(err) => return Err(err.into()),
            };
            report.push(format!("{path} [{inventory}]"));
        }
        let task = self.task(facts)?;
        let cells: Vec<_> = ties.add.iter().map(StatedCells::of).collect();
        if let Some((_, why)) = self.typed().refuses_first(&task, &cells) {
            return Ok(vec![fair_base::Plainly(&why).to_string()]);
        }
        let layer = Layer::facts(self.typed());
        let read = crate::stated::read(
            ties,
            &self.over,
            design,
            self.lazy.folder(),
            layer.states_in_kept.then(|| self.over.kept()),
            &layer.rows,
            files,
        )?;
        Ok(match read {
            Ok(_) => Vec::new(),
            Err(errors) => errors
                .iter()
                .map(|why| fair_base::Plainly(&fair_base::OwnWords::words(why)).to_string())
                .collect(),
        })
    }

    fn accept(
        &self,
        facts: &TaskFacts<'_>,
        design: &Design,
        files: &dyn Files,
        changed: ChangedFiles<'_>,
        submitted: &Submitted,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Accepting>, LayerError> {
        let task = self.task(facts)?;
        let layer_facts = Layer::facts(self.typed());
        let mut out = Writing::new(self.rows(rows), self.layer());
        let cells: Vec<StatedCells<'_>> =
            (submitted.ties.add.iter()).map(StatedCells::of).collect();
        let first = self.typed().refuses_first(&task, &cells);
        let rest = first.as_ref().map(|(at, _)| StatedTies {
            add: (submitted.ties.add.iter().enumerate())
                .filter(|(place, _)| !at.contains(place))
                .map(|(_, tie)| tie.clone())
                .collect(),
            remove: submitted.ties.remove.clone(),
        });
        let read = crate::stated::read(
            rest.as_ref().unwrap_or(&submitted.ties),
            &self.over,
            design,
            self.lazy.folder(),
            layer_facts.states_in_kept.then(|| self.over.kept()),
            &layer_facts.rows,
            files,
        )?;
        if let Some((_, words)) = first {
            out.refuse(words);
        }
        let stated = match read {
            Ok(read) if rest.is_none() => read,
            Ok(_) => return Ok(out.wrote()),
            Err(refused) => {
                for why in refused {
                    out.refuse_own(fair_base::OwnWords::words(&why).widen());
                }
                return Ok(out.wrote());
            }
        };
        let offered = Offered::new((files, design), changed, stated);
        self.typed().accept(&task, &offered, &mut out)?;
        out.take_stated(&offered)?;
        Ok(out.wrote())
    }

    fn owes(&self, facts: &TaskFacts<'_>) -> Result<Vec<LayerWords>, LayerError> {
        let task = self.task(facts)?;
        let owed = self.typed().owes(&task)?;
        Ok((owed.into_iter())
            .map(|line| LayerWords::new(Teller::layer(self.layer()), line))
            .collect())
    }

    fn unrealized(&self, unit: &UnitKey) -> Result<Unrealized, LayerError> {
        self.typed().unrealized(&self.over, self.shape()?, unit)
    }
    fn at_land(
        &self,
        facts: &LandFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<AtLanding>, LayerError> {
        let land = self.land(facts)?;
        let mut out = Writing::new(self.rows(rows), self.layer());
        self.typed().at_land(&land, &mut out)?;
        Ok(out.wrote())
    }

    fn after_land(
        &self,
        facts: &LandFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<AfterLanding>, LayerError> {
        let land = self.land(facts)?;
        let mut out = Writing::new(self.rows(rows), self.layer());
        self.typed().after_land(&land, &mut out)?;
        Ok(out.wrote())
    }

    fn findings(&self) -> Result<Vec<StatedFinding<FindingCites>>, LayerError> {
        let mut found = Findings::new(self.over.deliverable().at.clone());
        (self.typed()).check(&self.over, self.shape()?, &mut found)?;
        Ok(found.into_found())
    }

    fn programs(&self) -> Result<Vec<StageProgram>, LayerError> {
        let Some(runs) = self.typed().runs() else {
            return Ok(Vec::new());
        };
        Ok(runs.programs(self.shape()?))
    }

    fn is_program_runner(&self) -> bool {
        self.typed().runs().is_some()
    }

    fn judgement(
        &self,
        outputs: &[(RepoPath, &Path)],
        stop: &fair_os::Stop,
    ) -> Result<Findings, LayerError> {
        let mut found = Findings::new(self.over.deliverable().at.clone());
        if let Some(runs) = self.typed().runs() {
            runs.judge(&self.over, self.shape()?, outputs, stop, &mut found)?;
        }
        Ok(found)
    }

    fn gap_class(&self, code: &'static DeclaredCode) -> GapClass {
        self.typed()
            .runs()
            .map_or(GapClass::Fix, |runs| runs.gap_class(code))
    }

    fn noted(&self) -> Result<Vec<Noted>, LayerError> {
        self.typed().noted(&self.over, self.shape()?)
    }

    fn outline(&self, parts: &BTreeSet<PartKey>) -> Result<Option<Outlined>, LayerError> {
        Ok(self.typed().outline(self.shape()?, parts))
    }

    fn units_of_edit(&self, edit: &HandEdit) -> Result<Option<Vec<UnitKey>>, LayerError> {
        let Some(edits) = self.typed().edits() else {
            return Ok(None);
        };
        edits.units_of_edit(&self.over, self.shape()?, edit)
    }

    fn addition_carries_back(&self, unit: &UnitKey, path: &RepoPath) -> Result<bool, LayerError> {
        let Some(edits) = self.typed().edits() else {
            return Ok(false);
        };
        edits.addition_carries_back(&self.over, self.shape()?, unit, path)
    }

    fn removal_carries_back(
        &self,
        unit: &UnitKey,
        left: &dyn Fn(&RepoPath) -> bool,
    ) -> Result<bool, LayerError> {
        let Some(edits) = self.typed().edits() else {
            return Ok(false);
        };
        edits.removal_carries_back(&self.over, self.shape()?, unit, left)
    }

    fn forced(&self, removed: &Scoped<OfDeliverable, Vec<RepoPath>>) -> Result<bool, LayerError> {
        let Some(edits) = self.typed().edits() else {
            return Ok(false);
        };
        edits.forced(&self.over, self.shape()?, removed.as_slice())
    }

    fn keeps_shape(&self, edited: &dyn Fn(&RepoPath) -> bool) -> Result<bool, LayerError> {
        let Some(edits) = self.typed().edits() else {
            return Ok(false);
        };
        edits.keeps_shape(&self.over, self.shape()?, edited)
    }

    fn shapes(&self, changed: ChangedFiles<'_>) -> Result<Vec<ShapeMoved>, LayerError> {
        let Some(edits) = self.typed().edits().filter(|e| e.tracks_referrers()) else {
            return Ok(Vec::new());
        };
        edits.shapes(&self.over, self.shape()?, changed)
    }

    fn referrers(
        &self,
        shapes: &[ShapeMoved],
        index: Option<&Index>,
    ) -> Result<Referrers, LayerError> {
        let Some(edits) = self.typed().edits().filter(|e| e.tracks_referrers()) else {
            return Ok(Referrers::default());
        };
        edits.referrers(&self.over, self.shape()?, shapes, index)
    }

    fn departing(
        &self,
        changed: &Scoped<OfDeliverable, Vec<RepoPath>>,
    ) -> Result<Vec<Departing>, LayerError> {
        let Some(edits) = self.typed().edits() else {
            return Ok(Vec::new());
        };
        edits.departing(&self.over, self.shape()?, changed.as_slice())
    }

    fn pass(
        &self,
        (repository, head): (&Repository, &CodeCommit),
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Deciding>, LayerError> {
        let Some(decides) = self.typed().decides() else {
            return Ok(Wrote::new());
        };
        let shape = self.shape()?;
        let history = History::of(repository, head);
        let facts = PassFacts { history: &history };
        let mut out = Writing::new(self.rows(rows), self.layer());
        decides.pass(&self.over, shape, &facts, &mut out)?;
        let mut wrote = out.wrote();
        wrote.keep_scope(
            |node| self.over.holds_node(node),
            |path| self.holds_path(path),
        );
        let room = Layer::facts(self.typed()).room;
        wrote.cut(self.over.deliverable().key, room, &self.layer());
        Ok(wrote)
    }

    fn unplaced(&self, asked: &[NodeKey]) -> Result<Vec<NodeKey>, LayerError> {
        let Some(decides) = self.typed().decides() else {
            return Ok(Vec::new());
        };
        let asked: Vec<NodeKey> = (asked.iter().copied())
            .filter(|node| self.over.holds_node(*node))
            .collect();
        decides.unplaced(&self.over, self.shape()?, &asked)
    }

    fn open_count(&self) -> Result<usize, LayerError> {
        match self.typed().decides() {
            Some(decides) => decides.open_count(&self.over, self.shape()?),
            None => Ok(0),
        }
    }

    fn design_batches(
        &self,
        compared: &Compared<'_>,
        before: &AskedBefore,
    ) -> Result<Vec<(Due, Batch)>, LayerError> {
        let facts = Layer::facts(self.typed());
        let (Some(work), Some(decides)) = (facts.design_work, self.typed().decides()) else {
            return Ok(Vec::new());
        };
        if !decides.takes_design_work(self.shape()?) {
            return Ok(Vec::new());
        }
        let (over, by) = (&self.over, self.layer());
        let whole_asked = before.spent.contains(&over.deliverable().key);
        Ok(match work {
            DesignWork::Compare => {
                crate::pass::comparisons(over, &by, facts.room, compared, before)?
            }
            _ if whole_asked => Vec::new(),
            DesignWork::Rework => Vec::from_iter(crate::pass::rework(over, &by, compared)),
            DesignWork::Critique => crate::pass::critiques(over, &by, compared),
            DesignWork::BuildOn => (before.finds)
                .then(|| crate::pass::build_on(over, &by, compared))
                .flatten()
                .into_iter()
                .collect(),
        })
    }

    fn audits(&self) -> Result<bool, LayerError> {
        let Some(audits) = self.typed().audits() else {
            return Ok(false);
        };
        Ok(audits.audits(&self.over, self.shape()?))
    }

    fn consolidator_path(&self, path: &RepoPath) -> Result<bool, LayerError> {
        let Some(audits) = self.typed().audits() else {
            return Ok(false);
        };
        Ok(audits.consolidator_path(&self.over, self.shape()?, path))
    }

    fn critic_brief(&self, pass: u32) -> Result<BriefText, LayerError> {
        let mut brief = BriefText::told_by(Teller::layer(self.layer()));
        if let Some(audits) = self.typed().audits() {
            audits.critic_brief(&self.over, self.shape()?, pass, &mut brief)?;
        }
        Ok(brief)
    }

    fn consolidator_brief(
        &self,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
    ) -> Result<BriefText, LayerError> {
        let mut brief = BriefText::told_by(Teller::layer(self.layer()));
        if let Some(audits) = self.typed().audits() {
            audits.consolidator_brief(
                &self.over,
                self.shape()?,
                pass,
                files,
                findings,
                &mut brief,
            )?;
        }
        Ok(brief)
    }
}

pub(crate) use sealed::KindInUse;

impl KindInUse {
    /// `kind`, which the language read as `read`, with its kept folder in the shared folder.
    fn read(kind: AnyKind, read: &Kind) -> KindInUse {
        let kept = (fair_project::SharedDir::at_top().dir()).below(&RepoDir::from(kind.0.kept()));
        let name = read.name().clone();
        let layers = (0..)
            .map_while(|at| {
                let layer = kind.0.layer(at)?;
                Some(LayerInUse::new(layer, name.clone(), kept.clone(), at))
            })
            .collect();
        KindInUse {
            name,
            kind: kind.0,
            kept,
            layers,
        }
    }

    /// Refuses what its layers state that breaks a rule of one kind: two judge one role, a layer names upstream one that does not run before it, declares `runs_docs` without `runs_checks` or while deferring doc lints, applies a kind of row its kind does not declare, or lets its worker state a role it may not write.
    fn check(&self) -> Result<(), LayerError> {
        let mut judging: BTreeMap<TieRole, &LayerName> = BTreeMap::new();
        let mut before: Vec<&LayerName> = Vec::new();
        for layer in self.layers() {
            let facts = layer.facts();
            let name = &facts.name;
            if let Some(up) = (facts.upstream.iter()).find(|up| !before.contains(up)) {
                return Err(LayerError(Laid::Upstream(name.clone(), up.clone())));
            }
            if facts.runs_docs && (!facts.runs_checks || facts.defers_doc_lints) {
                return Err(LayerError(Laid::RunsDocsInvalid(name.clone())));
            }
            before.push(name);
            for role in &facts.rows.judges {
                if let Some(first) = judging.insert(*role, name) {
                    return Err(LayerError(Laid::TwoJudges(
                        first.clone(),
                        name.clone(),
                        *role,
                    )));
                }
            }
            if let Some(role) = facts.rows.unwritable_state() {
                return Err(LayerError(Laid::StatesUnwritable(name.clone(), role)));
            }
            let declared = |kind: &&'static RowKind| self.kind.rows().iter().any(|own| own == kind);
            if let Some(kind) = facts.applies.iter().find(|kind| !declared(kind)) {
                return Err(LayerError(Laid::AppliesUndeclared(name.clone(), kind.head)));
            }
        }
        Ok(())
    }

    /// Whether `other` lies upstream of `layer` among the kind's layers, directly or through layers between: the one rule of which layer a unit may wait on or follow, which a stage's read holds its units to.
    fn above(&self, layer: &LayerName, other: &LayerName) -> bool {
        let facts_of = |name: &LayerName| {
            (self.layers.iter())
                .map(LayerInUse::facts)
                .find(|facts| facts.name == *name)
        };
        let mut seen: BTreeSet<&LayerName> = BTreeSet::new();
        let mut next: Vec<&LayerName> = vec![layer];
        while let Some(at) = next.pop() {
            let Some(found) = facts_of(at) else {
                continue;
            };
            for up in &found.upstream {
                if up == other {
                    return true;
                }
                if seen.insert(up) {
                    next.push(up);
                }
            }
        }
        false
    }

    /// Its name, as the design's deliverables name their kind.
    #[must_use]
    pub(crate) fn name(&self) -> &KindName {
        &self.name
    }

    /// Its layers, in the order they run.
    pub(crate) fn layers(&self) -> &[LayerInUse] {
        &self.layers
    }

    /// The part of `deliverable` in its kept folder, `.fair/NAME/KEY/`, which holds each of its stages' parts.
    fn part_of(&self, deliverable: NodeKey) -> RepoDir {
        self.kept.below(&RepoDir::from(&deliverable))
    }
}

/// The kinds of deliverable the targets in use declare, read once at the contract's edge and checked there across every target, with the kinds as the language loads over them and every kind of row in use: the one way the engine reaches a layer over a deliverable, and the one value every fact of a kind or a layer is read from. Only [`InUse::new`] makes one, so every value of it holds its checks.
#[derive(Clone)]
pub struct InUse {
    kinds: Arc<[KindInUse]>,
    derived: Arc<[AnyDerives]>,
    language: Kinds,
    rows: Vec<&'static RowKind>,
    /// The environment this machine gives each check of the project it reads.
    check_env: Vec<(String, String)>,
    /// What runs each check of the project it reads.
    check_runner: Arc<dyn Runner>,
    /// The deliverables it works on, all where none.
    active: Option<Active>,
}

impl InUse {
    /// The kinds `declared`, in order, with the targets' derives `derived`, beside `own`, the kinds of rows the engine and the host open, and `shared`, the engine's files in the shared folder: each kind read once as the language takes it, and every rule of the kinds and their layers checked here alone.
    ///
    /// # Errors
    /// A kind does not read as the language takes it, or two share a name, a layer's name or a code; two kinds of row take one head, or one starts another; two layers apply one kind of row; a layer applies a kind of row its kind does not declare, sets `runs_docs` without `runs_checks` or while deferring doc lints, or lets its worker state a role it may not write; two layers of one kind judge one role; a layer names upstream one its kind runs after it; or a kind keeps its state where another kind or a shared file does.
    pub fn new(
        declared: Vec<AnyKind>,
        derived: Vec<AnyDerives>,
        own: &[&'static RowKind],
        shared: &[NamedPath],
    ) -> Result<InUse, LayerError> {
        let named = (declared.iter())
            .map(|kind| {
                let layers = (0..).map_while(|at| kind.0.layer(at));
                let names = layers.map(|layer| layer.facts().name.clone());
                (kind.0.decl(), names.collect())
            })
            .collect();
        let language = Kinds::new(named).map_err(|why| LayerError(Laid::Kind(why)))?;
        let kinds: Vec<KindInUse> = (declared.into_iter().zip(language.iter()))
            .map(|(kind, read)| KindInUse::read(kind, read))
            .collect();
        let mut rows: Vec<&'static RowKind> = own.to_vec();
        rows.extend(
            kinds
                .iter()
                .flat_map(|kind| kind.kind.rows().iter().copied()),
        );
        for (at, kind) in rows.iter().enumerate() {
            let clash = rows[..at].iter().any(|other| {
                other.head.0.starts_with(kind.head.0) || kind.head.0.starts_with(other.head.0)
            });
            if clash {
                return Err(LayerError(Laid::TwoRowHeads(kind.head)));
            }
        }
        let in_use = InUse {
            kinds: kinds.into(),
            derived: derived.into(),
            language,
            rows,
            check_env: Vec::new(),
            check_runner: Arc::new(Processes),
            active: None,
        };
        in_use.check(shared)?;
        Ok(in_use)
    }

    /// Refuses a fact of a kind, a layer or a derive that breaks a rule across the kinds in use: two layers apply one kind of row, two derives claim one file, a kind's layers break a rule of one kind ([`KindInUse::check`]), or a kind keeps its state where another kind or one of `shared` does.
    fn check(&self, shared: &[NamedPath]) -> Result<(), LayerError> {
        let mut applied: BTreeSet<RowHead> = BTreeSet::new();
        for facts in self.layers().map(LayerInUse::facts) {
            if let Some(kind) = facts.applies.iter().find(|kind| !applied.insert(kind.head)) {
                return Err(LayerError(Laid::TwoApply(kind.head)));
            }
        }
        let mut derived_files: BTreeMap<fair_base::InDeliverable, DeriveName> = BTreeMap::new();
        for derives in self.derived.iter() {
            let file = derives.0.file();
            let name = derives.0.name();
            if let Some(first) = derived_files.insert(file.clone(), name) {
                return Err(LayerError(Laid::TwoDerives(first, name, file)));
            }
        }
        let mut kept: BTreeSet<&RepoDir> = BTreeSet::new();
        for kind in self.kinds.iter() {
            kind.check()?;
            // A kept folder at a shared file's place, or under it, would take that file's place.
            let is_shared = shared.iter().any(|file| file.covers_dir(&kind.kept));
            if is_shared || !kept.insert(&kind.kept) {
                return Err(LayerError(Laid::KeptTaken(kind.kept.clone())));
            }
        }
        Ok(())
    }

    /// The kinds as the language loads over them, with their layers' names and finding codes, which a repository reads designs over.
    #[must_use]
    pub fn language(&self) -> &Kinds {
        &self.language
    }

    /// Every kind of row in use: the engine's and the host's, then each kind's.
    #[must_use]
    pub fn rows(&self) -> &[&'static RowKind] {
        &self.rows
    }

    /// Each layer of each kind, in order.
    pub fn layers(&self) -> impl Iterator<Item = &LayerInUse> {
        self.kinds.iter().flat_map(|kind| kind.layers().iter())
    }

    /// The layers of the kinds whose deliverables in `design` hold check codes: the layers whose outputs show findings.
    #[must_use]
    pub fn layers_showing(&self, design: &Design) -> Vec<LayerName> {
        let holding: BTreeSet<&KindName> = (design.deliverables().iter())
            .filter(|deliverable| !deliverable.shown_checks().is_empty())
            .map(|deliverable| &deliverable.kind)
            .collect();
        (self.layers())
            .filter(|layer| holding.contains(layer.kind()) && layer.facts().takes_findings)
            .map(|layer| layer.name().clone())
            .collect()
    }

    /// Resolves a persisted or wire [`StageKey`] into a live [`Stage`] holding its layer; none for a layer no kind in use holds.
    #[must_use]
    pub fn resolve(&self, key: &StageKey) -> Option<Stage> {
        let layer = self.layers().find(|layer| *layer.name() == key.layer)?;
        Some(Stage {
            deliverable: key.deliverable,
            layer: layer.clone(),
        })
    }

    /// Each kind with an indexer, by its name, with the indexer.
    pub fn indexers(&self) -> impl Iterator<Item = (&KindName, &dyn Indexer)> {
        (self.kinds.iter()).filter_map(|kind| Some((kind.name(), kind.kind.indexer()?)))
    }

    /// Whether any target in use declares a derived file.
    #[must_use]
    pub fn has_derives(&self) -> bool {
        !self.derived.is_empty()
    }

    /// Whether any path in `paths` could change a derived file: in the design folder, or matching a derive's file name or any extra input file name it reads, the shared folder left out.
    pub fn derives_touch<'p>(&self, paths: impl IntoIterator<Item = &'p RepoPath>) -> bool {
        if self.derived.is_empty() {
            return false;
        }
        let files: Vec<RepoPath> = self
            .derived
            .iter()
            .flat_map(|d| {
                std::iter::once(d.0.file())
                    .chain(d.0.reads())
                    .map(|file| file.under(&RepoDir::TOP))
            })
            .collect();
        paths.into_iter().any(|path| match KeptFolder::of(path) {
            Some(KeptFolder::Shared) => false,
            Some(KeptFolder::Design) => true,
            None => {
                let s = path.as_str();
                files.iter().any(|file| {
                    let f = file.as_str();
                    s == f
                        || s.strip_suffix(f)
                            .is_some_and(|prefix| prefix.ends_with('/'))
                })
            }
        })
    }

    /// The same kinds for a project whose checks this machine gives the environment `env`.
    #[must_use]
    pub fn with_check_env(&self, env: &[(String, String)]) -> InUse {
        InUse {
            check_env: env.to_vec(),
            ..self.clone()
        }
    }

    /// The same kinds for a project whose checks `runner` runs.
    #[must_use]
    pub fn with_check_runner(&self, runner: Arc<dyn Runner>) -> InUse {
        InUse {
            check_runner: runner,
            ..self.clone()
        }
    }

    /// The same kinds for a host that works on the deliverables `active` names, all where none.
    #[must_use]
    pub fn with_active(&self, active: Option<&Active>) -> InUse {
        InUse {
            active: active.cloned(),
            ..self.clone()
        }
    }

    /// The deliverables it works on, all where none.
    #[must_use]
    pub fn active(&self) -> Option<&Active> {
        self.active.as_ref()
    }

    /// Whether it works on the deliverable `key` of `design`.
    #[must_use]
    pub fn works_on(&self, design: &Design, key: NodeKey) -> bool {
        self.active.as_ref().is_none_or(|active| {
            (design.deliverables().get(&key))
                .is_some_and(|deliverable| active.holds(design, deliverable))
        })
    }

    /// The deliverables of `design` it works on, where it works on some alone.
    #[must_use]
    pub fn limited_to(&self, design: &Design) -> Option<BTreeSet<NodeKey>> {
        self.active.as_ref()?;
        let keys = (design.deliverables().iter()).map(|deliverable| deliverable.key);
        Some(keys.filter(|key| self.works_on(design, *key)).collect())
    }

    /// Whether it works on a deliverable of `design` whose layers run checks, which the project's own checks then settle too.
    #[must_use]
    pub fn runs_project_checks(&self, design: &Design) -> bool {
        self.kinds.iter().any(|kind| {
            kind.layers().iter().any(|layer| layer.facts().runs_checks)
                && (design.deliverables().iter()).any(|deliverable| {
                    deliverable.kind == *kind.name() && self.works_on(design, deliverable.key)
                })
        })
    }

    /// The project `at`, read with each layer of each kind over each deliverable of its kind its design declares that it works on, in layer order, then the design's order; no shape is read yet, nor any hold resolved to a stage.
    #[must_use]
    pub fn read<'a>(&'a self, at: ProjectAt<'a>) -> Revision<'a> {
        self.read_found(at, Found::none())
    }

    /// [`InUse::read`] of `at` with the findings `found` of a settle's check, which each deliverable shows what it asks of.
    #[must_use]
    pub fn read_found<'a>(&'a self, at: ProjectAt<'a>, found: &'a Found) -> Revision<'a> {
        let design = at.design();
        let runs = CheckRuns {
            env: &self.check_env,
            runner: &*self.check_runner,
        };
        let mut stages: Vec<Box<dyn sealed::Slot + 'a>> = Vec::new();
        let mut index = BTreeMap::new();
        for kind in self.kinds.iter() {
            for slot in kind.kind.slots(kind, design, found, runs) {
                if !self.works_on(design, slot.stage().deliverable) {
                    continue;
                }
                index.insert(slot.stage().key(), stages.len());
                stages.push(slot);
            }
        }
        Revision {
            in_use: self,
            at,
            stages,
            index,
        }
    }
}

/// One project at one revision, as the engine reads it through its layers: the project, and each layer of each kind in use over each deliverable of its kind, by its stage, made once as the revision is read, each stage's shape read the first time a position over this revision asks and kept while this lives. It owns its project, so a revision has one of it.
pub struct Revision<'a> {
    in_use: &'a InUse,
    at: ProjectAt<'a>,
    stages: Vec<Box<dyn sealed::Slot + 'a>>,
    index: BTreeMap<StageKey, usize>,
}

impl<'a> Revision<'a> {
    /// The project at the revision.
    #[must_use]
    pub fn at(&self) -> &ProjectAt<'a> {
        &self.at
    }

    /// Each stage, in layer order, then the design's order.
    pub fn stages(&self) -> impl Iterator<Item = Box<dyn StageAt + '_>> {
        self.stages.iter().map(|slot| slot.view(&self.at))
    }

    /// What each layer in use finds of the design as a whole, in layer order, beside its stages' findings: stated once whether or not the design declares a deliverable of its kind.
    #[must_use]
    pub fn design_findings(&self) -> Vec<StatedFinding<FindingCites>> {
        let design = self.at.design();
        (self.in_use.layers())
            .flat_map(|layer| layer.check_design(design))
            .collect()
    }

    /// The layer `layer` over each deliverable of its kind, in the design's order.
    pub fn of_layer(&self, layer: &LayerInUse) -> impl Iterator<Item = Box<dyn StageAt + '_>> {
        (self.stages.iter())
            .filter(move |slot| slot.stage().layer == *layer)
            .map(|slot| slot.view(&self.at))
    }

    /// Each stage whose layer names programs that check its deliverable, which a settle owes a run of.
    ///
    /// # Errors
    /// A layer's shape does not read, with the layer.
    pub fn runs(&self) -> Result<Vec<StageKey>, (LayerName, LayerError)> {
        let mut owing = Vec::new();
        for slot in &self.stages {
            if self.owes_run(slot.as_ref())? {
                owing.push(slot.stage().key());
            }
        }
        Ok(owing)
    }

    /// Whether the stage of `slot` owes a run: its layer names programs.
    fn owes_run(&self, slot: &dyn sealed::Slot) -> Result<bool, (LayerName, LayerError)> {
        let programs =
            (slot.view(&self.at).programs()).map_err(|e| (slot.facts().name.clone(), e))?;
        Ok(!programs.is_empty())
    }

    /// Each stage whose layer names programs and says a result carried in `direction` that changes `nodes` reaches what it judges, which such a result owes a run of.
    ///
    /// # Errors
    /// A layer's shape does not read, with the layer.
    pub fn runs_reached(
        &self,
        nodes: &BTreeSet<NodeKey>,
        direction: Direction,
    ) -> Result<Vec<StageKey>, (LayerName, LayerError)> {
        let mut owing = Vec::new();
        for slot in &self.stages {
            if self.owes_run(slot.as_ref())?
                && (slot.runs_reached(&self.at, nodes, direction))
                    .map_err(|e| (slot.facts().name.clone(), e))?
            {
                owing.push(slot.stage().key());
            }
        }
        Ok(owing)
    }

    /// The stage `stage` over the revision, when the design declares its deliverable, of the layer's kind.
    #[must_use]
    pub fn stage(&self, stage: &Stage) -> Option<Box<dyn StageAt + '_>> {
        self.stage_of(&stage.key())
    }

    /// The stage named by `key` over the revision, when the design declares its deliverable, of the layer's kind.
    #[must_use]
    pub fn stage_of(&self, key: &StageKey) -> Option<Box<dyn StageAt + '_>> {
        let at = *self.index.get(key)?;
        Some(self.stages.get(at)?.view(&self.at))
    }

    /// Whether its host works on the deliverable `key`.
    #[must_use]
    pub fn works_on(&self, key: NodeKey) -> bool {
        self.in_use.works_on(self.at.design(), key)
    }

    /// Whether a deliverable its host leaves out ships `path`.
    #[must_use]
    pub fn leaves(&self, path: &RepoPath) -> bool {
        (self.at.design().deliverables().iter())
            .any(|deliverable| !self.works_on(deliverable.key) && deliverable.entry().covers(path))
    }

    /// The files the targets' derives write at this revision, each derived once from the revision's file, each the revision does not already hold so.
    ///
    /// # Errors
    /// A derive fails, named.
    pub fn derive(&self) -> Result<Writes, (DeriveName, LayerError)> {
        let mut out = Writes::new();
        for derives in self.in_use.derived.iter() {
            let writes = (derives.0.writes(self.at.design(), self.at.files(), &|key| {
                self.in_use.works_on(self.at.design(), key)
            }))
            .map_err(|error| (derives.0.name(), error))?;
            out.extend(writes);
        }
        Ok(out)
    }

    /// Every file the targets' derives produce at this revision, whether or not the revision already holds the same bytes.
    ///
    /// # Errors
    /// A derive fails, named.
    pub fn derived_files(&self) -> Result<Writes, (DeriveName, LayerError)> {
        let mut out = Writes::new();
        for derives in self.in_use.derived.iter() {
            let writes = (derives
                .0
                .derived(self.at.design(), self.at.files(), &|key| {
                    self.in_use.works_on(self.at.design(), key)
                }))
            .map_err(|error| (derives.0.name(), error))?;
            out.extend(writes);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use fair_base::{Files, InDeliverable, RepoDir};
    use fair_form::Printout;
    use fair_lang::Design;

    use super::{InUse, Laid};
    use crate::{DeriveName, Derives, LayerError};

    struct FixedDerive {
        name: DeriveName,
        file: InDeliverable,
        reads: Vec<InDeliverable>,
    }

    impl Derives for FixedDerive {
        type File = Printout;

        fn name(&self) -> DeriveName {
            self.name
        }

        fn file(&self) -> InDeliverable {
            self.file.clone()
        }

        fn reads(&self) -> Vec<InDeliverable> {
            self.reads.clone()
        }

        fn derive(
            &self,
            _: &Design,
            _: &dyn Files,
            _: &dyn Fn(fair_base::NodeKey) -> bool,
        ) -> Result<Vec<(RepoDir, Printout)>, LayerError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn two_derives_claiming_one_file_are_refused_naming_both() {
        let first = FixedDerive {
            name: fair_base::fixed!(DeriveName, "first manifest"),
            file: fair_base::fixed!(InDeliverable, "Cargo.toml"),
            reads: Vec::new(),
        };
        let second = FixedDerive {
            name: fair_base::fixed!(DeriveName, "second manifest"),
            file: fair_base::fixed!(InDeliverable, "Cargo.toml"),
            reads: Vec::new(),
        };
        let result = InUse::new(
            Vec::new(),
            vec![first.into_any(), second.into_any()],
            &[],
            &[],
        );
        let Err(error) = result else {
            panic!("expected overlapping derives to fail");
        };
        assert_eq!(
            error,
            LayerError(Laid::TwoDerives(
                fair_base::fixed!(DeriveName, "first manifest"),
                fair_base::fixed!(DeriveName, "second manifest"),
                fair_base::fixed!(InDeliverable, "Cargo.toml"),
            ))
        );
        let text = error.to_string();
        assert!(text.contains("first manifest"), "{text}");
        assert!(text.contains("second manifest"), "{text}");
        assert!(text.contains("Cargo.toml"), "{text}");
    }

    #[test]
    fn derives_claiming_disjoint_files_succeed() {
        let first = FixedDerive {
            name: fair_base::fixed!(DeriveName, "manifest"),
            file: fair_base::fixed!(InDeliverable, "Cargo.toml"),
            reads: Vec::new(),
        };
        let second = FixedDerive {
            name: fair_base::fixed!(DeriveName, "lock"),
            file: fair_base::fixed!(InDeliverable, "Cargo.lock"),
            reads: Vec::new(),
        };
        let result = InUse::new(
            Vec::new(),
            vec![first.into_any(), second.into_any()],
            &[],
            &[],
        );
        assert!(result.is_ok());
    }

    #[test]
    fn derives_touch_watches_design_derived_file_and_declared_reads() {
        let derive = FixedDerive {
            name: fair_base::fixed!(DeriveName, "Rust adapters manifest"),
            file: fair_base::fixed!(InDeliverable, "adapters/rust/Cargo.toml"),
            reads: vec![fair_base::fixed!(InDeliverable, "Cargo.toml")],
        };
        let in_use = InUse::new(Vec::new(), vec![derive.into_any()], &[], &[]).unwrap();
        let design = fair_base::fixed!(fair_base::RepoPath, "design/alpha/alpha.fair");
        let adapters_toml =
            fair_base::fixed!(fair_base::RepoPath, "verify/adapters/rust/Cargo.toml");
        let crate_toml = fair_base::fixed!(fair_base::RepoPath, "crates/alpha/Cargo.toml");
        let lib_rs = fair_base::fixed!(fair_base::RepoPath, "crates/alpha/src/lib.rs");
        let vectors = fair_base::fixed!(fair_base::RepoPath, "verify/vectors.jsonl");
        let kept = fair_base::fixed!(fair_base::RepoPath, ".fair/layers/x/Cargo.toml");
        assert!(in_use.derives_touch([&design]));
        assert!(in_use.derives_touch([&adapters_toml]));
        assert!(in_use.derives_touch([&crate_toml]));
        assert!(!in_use.derives_touch([&lib_rs]));
        assert!(!in_use.derives_touch([&vectors]));
        assert!(!in_use.derives_touch([&kept]));
    }

    static TEST_CRATE: fair_lang::KindDecl<fair_lang::CodeFolder, fair_lang::Covering> =
        fair_lang::KindDecl {
            name: fair_base::fixed!(fair_lang::KindName, "code"),
            about: "a crate",
            fields: &[],
            scope: fair_lang::Covering,
            form: fair_lang::CodeFolder,
            codes: &[],
        };

    struct PassLayer {
        facts: crate::LayerFacts,
        states: fn(&mut crate::Units),
        emit: Vec<fair_base::NodePath>,
    }

    /// The kind `code` with `layer` alone.
    fn code_kind(layer: PassLayer) -> crate::AnyKind {
        crate::TargetKind {
            decl: &TEST_CRATE,
            layers: vec![Box::new(layer)],
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(fair_base::Name, "code"),
        }
        .into_any()
    }

    /// How a test opens a project over the kinds of `in_use`.
    fn opening_over(in_use: &InUse) -> fair_project::Opening {
        let caller = fair_project::GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_LAYER_TEST"),
            identity: fair_base::fixed!(fair_project::Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: std::time::Duration::from_mins(1),
        };
        fair_project::Opening::over(in_use.language().clone(), caller).expect("std loads")
    }

    impl crate::Layer for PassLayer {
        type Shape = ();
        type Form = fair_lang::CodeFolder;
        type Rule = fair_lang::Covering;

        fn facts(&self) -> &crate::LayerFacts {
            &self.facts
        }

        fn shape(
            &self,
            _: &crate::Over<'_>,
            _: fair_lang::DeliverableOf<'_, fair_lang::CodeFolder, fair_lang::Covering>,
        ) -> Result<(), LayerError> {
            Ok(())
        }

        fn units(&self, _: &crate::Over<'_>, (): &(), units: &mut crate::Units) {
            (self.states)(units);
        }

        fn steps(&self, _: crate::Direction) -> crate::Steps<'_, ()> {
            crate::Steps::none()
        }

        fn brief(&self, task: &crate::TaskOver<'_, ()>) -> Result<crate::BriefText, LayerError> {
            Ok(task.new_brief())
        }

        fn decides(&self) -> Option<&dyn crate::Decides<()>> {
            Some(self)
        }
    }

    impl crate::Decides<()> for PassLayer {
        fn pass(
            &self,
            _: &crate::Over<'_>,
            (): &(),
            _: &crate::PassFacts<'_>,
            out: &mut crate::Writing<'_, crate::Deciding>,
        ) -> Result<(), LayerError> {
            for path in &self.emit {
                out.unnamed(path.clone());
            }
            Ok(())
        }
    }

    fn run_git(dir: &std::path::Path, args: &[&str]) {
        use fair_os::{Processes, Run, Runner as _};
        let mut command = std::process::Command::new("git");
        command
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_AUTHOR_NAME", "Fixed")
            .env("GIT_AUTHOR_EMAIL", "fixed@example.com")
            .env("GIT_COMMITTER_NAME", "Fixed")
            .env("GIT_COMMITTER_EMAIL", "fixed@example.com");
        let end = Processes
            .wait(Run::new(command, std::time::Duration::from_mins(1)))
            .expect("git");
        assert!(end.succeeded(), "git {args:?}: {end}");
    }

    #[test]
    fn pass_keep_scope_keeps_keyless_node_in_deliverable_scope() {
        use std::path::Path;

        use fair_base::{DesignFile, DesignPath, NodePath};
        use fair_form::Whole;
        use fair_lang::{DesignFiles, LayerName};
        use fair_os::WholeFile as _;
        use fair_project::{Folder, Repository};

        let in_scope: NodePath = "alpha.keyless_fn".parse().expect("path");
        let out_of_scope: NodePath = "beta.other_fn".parse().expect("path");
        let kind = code_kind(PassLayer {
            facts: crate::LayerFacts::new(fair_base::fixed!(LayerName, "ties")),
            states: |_| {},
            emit: vec![in_scope.clone(), out_of_scope],
        });
        let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).expect("kinds read");
        let opening = opening_over(&in_use);

        let dir = fair_os::Scratch::new().expect("scratch");
        let design_dir = dir.path().join("design");
        fair_os::Disk::make_dir(&design_dir.join("alpha")).expect("alpha");
        fair_os::Disk::make_dir(&design_dir.join("beta")).expect("beta");
        fair_os::Disk::make_dir(&design_dir.join("meta")).expect("meta");
        let alpha = "# fair\nvia deliver.code { path = \"../crates/alpha\" }\n";
        let beta = "# fair\nfn other_fn(x: int) → int = x\n";
        let minted = Design::load(
            opening.std(),
            [(
                DesignFile::fair("alpha/pub.fair".parse::<DesignPath>().expect("p")),
                <fair_lang::DesignText as fair_form::Format>::read_bytes(alpha.as_bytes())
                    .expect("design text"),
            )]
            .into_iter()
            .collect::<DesignFiles>(),
        )
        .minted(None)
        .expect("mint");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids");
        Path::new(&design_dir.join("meta/ids.tsv"))
            .write_whole(&ids)
            .expect("write ids");
        let alpha_with_keyless = format!("{alpha}fn keyless_fn(x: int) → int = x\n");
        Path::new(&design_dir.join("alpha/pub.fair"))
            .write_whole(&Whole(alpha_with_keyless))
            .expect("write alpha");
        Path::new(&design_dir.join("beta/pub.fair"))
            .write_whole(&Whole(beta.to_owned()))
            .expect("write beta");

        run_git(dir.path(), &["init", "-b", "main"]);
        run_git(dir.path(), &["add", "."]);
        run_git(dir.path(), &["commit", "-m", "init"]);
        let repo = Repository::open(dir.path(), &opening).expect("open");
        let head = repo.head().expect("head");
        let code_head = repo.laid(&head).expect("laid").code;

        let folder = Folder::read(&design_dir, &opening).expect("folder");
        let at = folder.at().expect("at");
        let rev = in_use.read(at);
        let stage = rev.stages().next().expect("stage");
        let mut rows = rev.at().editing();
        let wrote = stage.pass((&repo, &code_head), &mut rows).expect("pass");
        assert_eq!(wrote.unnamed(), &[in_scope]);
    }

    #[test]
    fn a_unit_or_a_part_stated_in_two_places_is_refused() {
        use crate::{UnitKey, Units};
        use fair_lang::LayerName;
        use fair_os::WholeFile as _;

        const A: UnitKey = fair_base::fixed!(UnitKey, "a");
        const B: UnitKey = fair_base::fixed!(UnitKey, "b");
        const PART: UnitKey = fair_base::fixed!(UnitKey, "part");
        let units_of = |states: fn(&mut Units)| {
            let kind = code_kind(PassLayer {
                facts: crate::LayerFacts::new(fair_base::fixed!(LayerName, "bodies")),
                states,
                emit: Vec::new(),
            });
            let in_use = InUse::new(vec![kind], Vec::new(), &[], &[]).expect("kinds read");
            let dir = fair_os::Scratch::new().expect("scratch");
            let alpha = dir.path().join("alpha");
            fair_os::Disk::make_dir(&alpha).expect("alpha");
            let text = "# fair\nvia deliver.code { path = \"../crates/alpha\" }\n";
            (alpha
                .join("pub.fair")
                .write_whole(&fair_form::Whole(text.to_owned())))
            .expect("write alpha");
            let folder =
                fair_project::Folder::read(dir.path(), &opening_over(&in_use)).expect("folder");
            let folder = folder
                .write(&folder.normalized().expect("ids"))
                .expect("write ids");
            let revision = in_use.read(folder.at().expect("at"));
            let stage = revision.stages().next().expect("stage");
            stage.units().map(|(tree, _)| tree.to_vec())
        };

        let unit_twice = units_of(|units| {
            units.part(PART, |within| {
                within.unit(A);
            });
            units.part(PART, |within| {
                let downstream = fair_base::fixed!(LayerName, "comments");
                within.unit(A).wait_on(downstream, B);
            });
        });
        assert_eq!(unit_twice, Err(LayerError(Laid::StatedTwice(A))));

        let in_a_part_and_outside = units_of(|units| {
            units.part(PART, |within| {
                within.unit(A);
            });
            units.unit(A);
        });
        assert_eq!(in_a_part_and_outside, Err(LayerError(Laid::StatedTwice(A))));

        let part_twice = units_of(|units| {
            units.part(PART, |within| {
                within.unit(A);
            });
            units.group(|within| {
                within.part(PART, |within| {
                    within.unit(B);
                });
            });
        });
        assert_eq!(part_twice, Err(LayerError(Laid::StatedTwice(PART))));

        let stated_again = units_of(|units| {
            units.unit(A);
            units.unit(A).sized(2);
        });
        assert_eq!(stated_again, Ok(vec![super::UnitTree::Unit(A)]));
    }

    #[test]
    fn runs_docs_requires_runs_checks_and_no_deferred_doc_lints() {
        use fair_lang::LayerName;

        let make_kind = |runs_checks: bool, runs_docs: bool, defers_doc_lints: bool| {
            let mut facts = crate::LayerFacts::new(fair_base::fixed!(LayerName, "comments"));
            facts.runs_checks = runs_checks;
            facts.runs_docs = runs_docs;
            facts.defers_doc_lints = defers_doc_lints;
            code_kind(PassLayer {
                facts,
                states: |_| {},
                emit: Vec::new(),
            })
        };

        let Err(no_checks) = InUse::new(vec![make_kind(false, true, false)], Vec::new(), &[], &[])
        else {
            panic!("runs_docs without runs_checks must fail");
        };
        assert_eq!(
            no_checks,
            LayerError(Laid::RunsDocsInvalid(fair_base::fixed!(
                LayerName, "comments"
            )))
        );

        let Err(deferred) = InUse::new(vec![make_kind(true, true, true)], Vec::new(), &[], &[])
        else {
            panic!("runs_docs with defers_doc_lints must fail");
        };
        assert_eq!(
            deferred,
            LayerError(Laid::RunsDocsInvalid(fair_base::fixed!(
                LayerName, "comments"
            )))
        );

        assert!(InUse::new(vec![make_kind(true, true, false)], Vec::new(), &[], &[]).is_ok());
    }
}
