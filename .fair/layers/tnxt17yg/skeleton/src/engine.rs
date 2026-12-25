//! The engine's face of the contract. [`InUse`] is the kinds the targets in use declare, read once at the contract's edge. A layer is held as an [`AnyLayer`], which hides its shape. [`Revision`] owns one project at one revision with each layer of each kind in use over each deliverable of its kind, each by its [`Stage`], made once as the revision is read: the one place a deliverable is paired with a layer, so a position never runs over a deliverable of another kind. Each stage's shape and units are read the first time a position over the revision asks, and kept while the revision lives, and the holds of the design on the stage are resolved from them then, by the one rule of which stage a hold is on. [`StageAt`] is one stage over its revision, and every position the engine calls is a call of it but for what a hold holds of a stage, which only a [`HeldStage`] asks. Only this module makes the values a position reads and writes, and the engine makes the facts it hands a position through [`Made`] alone.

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
use fair_project::{CodeCommit, ProjectAt, Repository, StatedTies, Submitted};
use fair_ties::{TieRole, TiesEditing};

use crate::{
    Accepting, AfterLanding, AnyDerives, AnyKind, AtLanding, AuditPolicy, BriefText, ChangeId,
    ChangedFiles, CriticFinding, Deciding, Departing, DeriveName, Direction, Findings, Found,
    GapClass, Gone, HandEdit, Index, Indexer, LandFacts, LandOver, Layer, LayerError, LayerFacts,
    LayerWords, Noted, Offered, OrderFacts, Over, PartRead, PassFacts, Reads, ReadsEdits,
    Referrers, RowHead, RowKind, Runs, RunsTasks, ShapeMoved, StageProgram, StatedCells, StepName,
    TargetKind, TaskFacts, TaskOver, Teller, TiesOf, Transform, Transforming, Unit, UnitKey, Units,
    Unrealized, Writes, Writing,
};

use crate::error::Laid;
use crate::layer::Absent;
use crate::pass::History;
use sealed::Frame as _;

pub use crate::pass::Batch;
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
        todo!()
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
        todo!()
    }

    /// The extra grants that order its tasks beside other units' tasks that edit them, as shared outputs do.
    fn edits(&self) -> &[RepoEntry] {
        todo!()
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

    use super::{AnyLayer, Gone, LayerError, LayerFacts, LayerInUse, Noted, ProjectAt, Stage};
    use super::{Found, Indexer, RowKind, StageAt};

    /// One kind in use as the contract's edge reads it: its name as the language read it, the target's kind with its layers, rows and indexer, and its kept folder, `.fair/NAME/`, read from its name.
    pub struct KindInUse {
        pub(super) name: KindName,
        pub(super) kind: Box<dyn Erased>,
        pub(super) kept: RepoDir,
        pub(super) layers: Vec<LayerInUse>,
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
            check_env: &'a [(String, String)],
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
            check_env: &'a [(String, String)],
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
            todo!()
        }
    }

    impl Frame for RepoPath {
        fn folder(&self) -> Option<&RepoDir> {
            todo!()
        }
    }

    impl Frame for fair_lang::HeadedPath {
        fn folder(&self) -> Option<&RepoDir> {
            todo!()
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
        todo!()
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
        todo!()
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
    todo!()
}

impl<F: Form, R: Rule> sealed::Erased for ErasedKind<F, R> {
    fn decl(&self) -> &'static dyn AnyDecl {
        todo!()
    }

    fn layer(&self, at: usize) -> Option<Arc<dyn AnyLayer>> {
        todo!()
    }

    fn rows(&self) -> &[&'static RowKind] {
        todo!()
    }

    fn indexer(&self) -> Option<&dyn Indexer> {
        todo!()
    }

    fn kept(&self) -> &fair_base::Name {
        todo!()
    }

    fn slots<'a>(
        &'a self,
        kind: &'a KindInUse,
        design: &'a Design,
        found: &'a Found,
        check_env: &'a [(String, String)],
    ) -> Vec<Box<dyn sealed::Slot + 'a>> {
        todo!()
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
    /// The layer's shape does not read.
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

    /// Whether this layer implements [`RunsPrograms`], even before any program files exist on disk.
    fn is_program_runner(&self) -> bool;

    /// The layer's findings of its programs' `outputs`, in the order [`StageAt::programs`] gives, each stated under a code its target declares.
    ///
    /// # Errors
    /// The layer fails.
    fn judged(
        &self,
        outputs: &[(RepoPath, &Path)],
    ) -> Result<Vec<StatedFinding<FindingCites>>, LayerError> {
        todo!()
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

    /// What the layer, a pass, decides over the deliverable with the code index `index` and the history of `repository` up to its code commit `head`, its rows written into `rows`; nothing for a layer that decides nothing. The nodes it asks about and those it says have no id are kept only where they lie in the deliverable's scope.
    ///
    /// # Errors
    /// The layer fails.
    fn pass(
        &self,
        index: Option<&Index>,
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
        todo!()
    }

    fn runs(&self) -> Runs {
        todo!()
    }

    fn carries_back(&self) -> bool {
        todo!()
    }

    fn tracks_referrers(&self) -> bool {
        todo!()
    }

    fn audit_policy(&self) -> Option<AuditPolicy> {
        todo!()
    }
}

impl<L: Layer> sealed::Sealed for L {
    fn removed(&self, gone: &Gone<'_>) -> Result<Vec<Noted>, LayerError> {
        todo!()
    }

    fn check_design(&self, design: &Design) -> Vec<StatedFinding<FindingCites>> {
        todo!()
    }
}

impl<L: Layer> sealed::Typed<L::Form, L::Rule> for L {
    fn slot<'a>(
        &'a self,
        kind: &'a KindInUse,
        handle: LayerInUse,
        own: DeliverableOf<'a, L::Form, L::Rule>,
        found: &'a Found,
        check_env: &'a [(String, String)],
    ) -> Box<dyn sealed::Slot + 'a> {
        todo!()
    }
}

/// What one stage reads of its revision, once, the first time a position over it asks: its layer's shape and its units.
struct StageRead<S> {
    shape: S,
    tree: Vec<UnitTree>,
    units: BTreeMap<UnitKey, Arc<Unit>>,
}

/// A layer over one deliverable of its kind, by its stage, typed by its kind's declaration, what the stage reads of its revision read once, when first asked.
struct Lazy<'a, L: Layer> {
    layer: &'a L,
    kind: &'a KindInUse,
    stage: Stage,
    own: DeliverableOf<'a, L::Form, L::Rule>,
    part: RepoDir,
    kept: RepoDir,
    found: &'a Found,
    check_env: &'a [(String, String)],
    read: OnceCell<Result<StageRead<L::Shape>, LayerError>>,
}

impl<'a, L: Layer> Lazy<'a, L> {
    /// The deliverable at `at`, the revision that holds it, as every position of the stage reads it.
    fn over<'s>(&'s self, at: &'s ProjectAt<'s>) -> Over<'s> {
        todo!()
    }

    /// The folder its deliverable ships, where it ships one: the frame of a row's file.
    fn folder(&self) -> Option<&'a RepoDir> {
        todo!()
    }

    /// What the stage reads of `over`, its deliverable at the revision that holds it, read the first time a position asks.
    fn read(&self, over: &Over<'_>) -> Result<&StageRead<L::Shape>, LayerError> {
        todo!()
    }
}

impl<L: Layer> sealed::Slot for Lazy<'_, L> {
    fn stage(&self) -> &Stage {
        todo!()
    }

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn view<'s>(&'s self, at: &'s ProjectAt<'s>) -> Box<dyn StageAt + 's> {
        todo!()
    }

    fn runs_reached(
        &self,
        at: &ProjectAt<'_>,
        nodes: &BTreeSet<NodeKey>,
        direction: Direction,
    ) -> Result<bool, LayerError> {
        todo!()
    }
}

/// A layer over one deliverable at one revision, by its stage, with what its revision keeps of the stage.
struct Shaped<'s, 'a, L: Layer> {
    lazy: &'s Lazy<'a, L>,
    over: Over<'s>,
}

impl<L: Layer> sealed::Viewed for Shaped<'_, '_, L> {}

impl<'s, L: Layer> Shaped<'s, '_, L> {
    /// What the stage reads of this revision, read the first time a position asks.
    fn read(&self) -> Result<&'s StageRead<L::Shape>, LayerError> {
        todo!()
    }

    /// The layer's shape of the deliverable at this revision.
    fn shape(&self) -> Result<&'s L::Shape, LayerError> {
        todo!()
    }

    /// The task of `facts` over this revision.
    fn task<'t>(&'t self, facts: &'t TaskFacts<'t>) -> Result<TaskOver<'t, L::Shape>, LayerError> {
        todo!()
    }

    /// The land of `facts` over this revision.
    fn land<'t>(&'t self, facts: &'t LandFacts<'t>) -> Result<LandOver<'t, L::Shape>, LayerError> {
        todo!()
    }

    /// The layer, with its shape's type.
    fn typed(&self) -> &'s L {
        todo!()
    }

    /// The layer's name, the teller of the words its positions state.
    fn layer(&self) -> LayerName {
        todo!()
    }

    /// The layer's way of running its tasks, its defaults where it has none.
    fn works(&self) -> &'s dyn RunsTasks<L::Shape> {
        todo!()
    }

    /// The change `rows` bound to this deliverable and the layer's roles.
    fn rows<'w>(&'w self, rows: &'w mut TiesEditing<'_>) -> TiesOf<'w> {
        todo!()
    }

    /// Whether the node at `path` lies in the deliverable's scope, whether or not it has an id.
    fn holds_path(&self, path: &fair_base::NodePath) -> bool {
        todo!()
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
        todo!()
    }

    fn run(
        &self,
        facts: &TaskFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Transforming>, LayerError> {
        todo!()
    }
}

impl<L: Layer> StageAt for Shaped<'_, '_, L> {
    fn layer(&self) -> &LayerInUse {
        todo!()
    }

    fn stage(&self) -> &Stage {
        todo!()
    }

    fn units(&self) -> Result<StageUnits<'_>, LayerError> {
        todo!()
    }

    fn measure(&self, units: &[UnitKey]) -> Result<Vec<(UnitKey, usize)>, LayerError> {
        todo!()
    }

    fn order(&self, facts: &OrderFacts<'_>) -> Result<BTreeMap<UnitKey, Reads>, LayerError> {
        todo!()
    }

    fn no_question(&self, facts: &TaskFacts<'_>) -> Result<bool, LayerError> {
        todo!()
    }

    fn steps(&self, direction: Direction) -> (Vec<Box<dyn StageTransform + '_>>, bool) {
        todo!()
    }

    fn tools_settle(&self, facts: &TaskFacts<'_>) -> Result<bool, LayerError> {
        todo!()
    }

    fn tier(&self, facts: &TaskFacts<'_>) -> Result<Option<Tier>, LayerError> {
        todo!()
    }

    fn brief(&self, facts: &TaskFacts<'_>) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn tie_folder(&self) -> Option<&RepoDir> {
        todo!()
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
        todo!()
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
        todo!()
    }

    fn owes(&self, facts: &TaskFacts<'_>) -> Result<Vec<LayerWords>, LayerError> {
        todo!()
    }

    fn unrealized(&self, unit: &UnitKey) -> Result<Unrealized, LayerError> {
        todo!()
    }
    fn at_land(
        &self,
        facts: &LandFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<AtLanding>, LayerError> {
        todo!()
    }

    fn after_land(
        &self,
        facts: &LandFacts<'_>,
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<AfterLanding>, LayerError> {
        todo!()
    }

    fn findings(&self) -> Result<Vec<StatedFinding<FindingCites>>, LayerError> {
        todo!()
    }

    fn programs(&self) -> Result<Vec<StageProgram>, LayerError> {
        todo!()
    }

    fn is_program_runner(&self) -> bool {
        todo!()
    }

    fn judgement(
        &self,
        outputs: &[(RepoPath, &Path)],
        stop: &fair_os::Stop,
    ) -> Result<Findings, LayerError> {
        todo!()
    }

    fn gap_class(&self, code: &'static DeclaredCode) -> GapClass {
        todo!()
    }

    fn noted(&self) -> Result<Vec<Noted>, LayerError> {
        todo!()
    }

    fn outline(&self, parts: &BTreeSet<PartKey>) -> Result<Option<Outlined>, LayerError> {
        todo!()
    }

    fn units_of_edit(&self, edit: &HandEdit) -> Result<Option<Vec<UnitKey>>, LayerError> {
        todo!()
    }

    fn addition_carries_back(&self, unit: &UnitKey, path: &RepoPath) -> Result<bool, LayerError> {
        todo!()
    }

    fn removal_carries_back(
        &self,
        unit: &UnitKey,
        left: &dyn Fn(&RepoPath) -> bool,
    ) -> Result<bool, LayerError> {
        todo!()
    }

    fn forced(&self, removed: &Scoped<OfDeliverable, Vec<RepoPath>>) -> Result<bool, LayerError> {
        todo!()
    }

    fn keeps_shape(&self, edited: &dyn Fn(&RepoPath) -> bool) -> Result<bool, LayerError> {
        todo!()
    }

    fn shapes(&self, changed: ChangedFiles<'_>) -> Result<Vec<ShapeMoved>, LayerError> {
        todo!()
    }

    fn referrers(
        &self,
        shapes: &[ShapeMoved],
        index: Option<&Index>,
    ) -> Result<Referrers, LayerError> {
        todo!()
    }

    fn departing(
        &self,
        changed: &Scoped<OfDeliverable, Vec<RepoPath>>,
    ) -> Result<Vec<Departing>, LayerError> {
        todo!()
    }

    fn pass(
        &self,
        index: Option<&Index>,
        (repository, head): (&Repository, &CodeCommit),
        rows: &mut TiesEditing<'_>,
    ) -> Result<Wrote<Deciding>, LayerError> {
        todo!()
    }

    fn unplaced(&self, asked: &[NodeKey]) -> Result<Vec<NodeKey>, LayerError> {
        todo!()
    }

    fn open_count(&self) -> Result<usize, LayerError> {
        todo!()
    }

    fn audits(&self) -> Result<bool, LayerError> {
        todo!()
    }

    fn consolidator_path(&self, path: &RepoPath) -> Result<bool, LayerError> {
        todo!()
    }

    fn critic_brief(&self, pass: u32) -> Result<BriefText, LayerError> {
        todo!()
    }

    fn consolidator_brief(
        &self,
        pass: u32,
        files: &[RepoPath],
        findings: &[CriticFinding],
    ) -> Result<BriefText, LayerError> {
        todo!()
    }
}

pub(crate) use sealed::KindInUse;

impl KindInUse {
    /// `kind`, which the language read as `read`, with its kept folder in the shared folder.
    fn read(kind: AnyKind, read: &Kind) -> KindInUse {
        todo!()
    }

    /// Refuses what its layers state that breaks a rule of one kind: two judge one role, a layer names upstream one that does not run before it, declares `runs_docs` without `runs_checks` or while deferring doc lints, applies a kind of row its kind does not declare, or lets its worker state a role it may not write.
    fn check(&self) -> Result<(), LayerError> {
        todo!()
    }

    /// Whether `other` lies upstream of `layer` among the kind's layers, directly or through layers between: the one rule of which layer a unit may wait on or follow, which a stage's read holds its units to.
    fn above(&self, layer: &LayerName, other: &LayerName) -> bool {
        todo!()
    }

    /// Its name, as the design's deliverables name their kind.
    #[must_use]
    pub(crate) fn name(&self) -> &KindName {
        todo!()
    }

    /// Its layers, in the order they run.
    pub(crate) fn layers(&self) -> &[LayerInUse] {
        todo!()
    }

    /// The part of `deliverable` in its kept folder, `.fair/NAME/KEY/`, which holds each of its stages' parts.
    fn part_of(&self, deliverable: NodeKey) -> RepoDir {
        todo!()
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
}

impl InUse {
    /// The kinds `declared`, in order, with the targets' derives `derived`, beside `own`, the kinds of rows the engine and the host open, and `shared`, the engine's files in the shared folder: each kind read once as the language takes it, and every rule of the kinds and their layers checked here alone.
    ///
    /// # Errors
    /// A kind does not read as the language takes it, or two share a name, a layer's name or a code; two kinds of row take one head, or one starts another; two layers take holds that name none, or apply one kind of row; a layer applies a kind of row its kind does not declare, sets `runs_docs` without `runs_checks` or while deferring doc lints, or lets its worker state a role it may not write; two layers of one kind judge one role; a layer names upstream one its kind runs after it; or a kind keeps its state where another kind or a shared file does.
    pub fn new(
        declared: Vec<AnyKind>,
        derived: Vec<AnyDerives>,
        own: &[&'static RowKind],
        shared: &[NamedPath],
    ) -> Result<InUse, LayerError> {
        todo!()
    }

    /// Refuses a fact of a kind, a layer or a derive that breaks a rule across the kinds in use: two layers take holds that name none, two apply one kind of row, two derives claim one file, a kind's layers break a rule of one kind ([`KindInUse::check`]), or a kind keeps its state where another kind or one of `shared` does.
    fn check(&self, shared: &[NamedPath]) -> Result<(), LayerError> {
        todo!()
    }

    /// The kinds as the language loads over them, with their layers' names and finding codes, which a repository reads designs over.
    #[must_use]
    pub fn language(&self) -> &Kinds {
        todo!()
    }

    /// Every kind of row in use: the engine's and the host's, then each kind's.
    #[must_use]
    pub fn rows(&self) -> &[&'static RowKind] {
        todo!()
    }

    /// Each layer of each kind, in order.
    pub fn layers(&self) -> impl Iterator<Item = &LayerInUse> {
        todo!()
    }

    /// The layers of the kinds whose deliverables in `design` hold check codes: the layers whose outputs show findings.
    #[must_use]
    pub fn layers_showing(&self, design: &Design) -> Vec<LayerName> {
        todo!()
    }

    /// Resolves a persisted or wire [`StageKey`] into a live [`Stage`] holding its layer; none for a layer no kind in use holds.
    #[must_use]
    pub fn resolve(&self, key: &StageKey) -> Option<Stage> {
        todo!()
    }

    /// Each kind with an indexer, by its name, with the indexer.
    pub fn indexers(&self) -> impl Iterator<Item = (&KindName, &dyn Indexer)> {
        todo!()
    }

    /// Whether any target in use declares a derived file.
    #[must_use]
    pub fn has_derives(&self) -> bool {
        todo!()
    }

    /// Whether any path in `paths` could change a derived file: in the design folder, or matching a derive's file name or any extra input file name it reads, the shared folder left out.
    pub fn derives_touch<'p>(&self, paths: impl IntoIterator<Item = &'p RepoPath>) -> bool {
        todo!()
    }

    /// The same kinds for a project whose checks this machine gives the environment `env`.
    #[must_use]
    pub fn with_check_env(&self, env: &[(String, String)]) -> InUse {
        todo!()
    }

    /// The project `at`, read with each layer of each kind over each deliverable of its kind its design declares, in layer order, then the design's order; no shape is read yet, nor any hold resolved to a stage.
    #[must_use]
    pub fn read<'a>(&'a self, at: ProjectAt<'a>) -> Revision<'a> {
        todo!()
    }

    /// [`InUse::read`] of `at` with the findings `found` of a settle's check, which each deliverable shows what it asks of.
    #[must_use]
    pub fn read_found<'a>(&'a self, at: ProjectAt<'a>, found: &'a Found) -> Revision<'a> {
        todo!()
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
        todo!()
    }

    /// Each stage, in layer order, then the design's order.
    pub fn stages(&self) -> impl Iterator<Item = Box<dyn StageAt + '_>> {
        todo!()
    }

    /// What each layer in use finds of the design as a whole, in layer order, beside its stages' findings: stated once whether or not the design declares a deliverable of its kind.
    #[must_use]
    pub fn design_findings(&self) -> Vec<StatedFinding<FindingCites>> {
        todo!()
    }

    /// The layer `layer` over each deliverable of its kind, in the design's order.
    pub fn of_layer(&self, layer: &LayerInUse) -> impl Iterator<Item = Box<dyn StageAt + '_>> {
        todo!()
    }

    /// Each stage whose layer names programs that check its deliverable, which a settle owes a run of.
    ///
    /// # Errors
    /// A layer's shape does not read, with the layer.
    pub fn runs(&self) -> Result<Vec<StageKey>, (LayerName, LayerError)> {
        todo!()
    }

    /// Whether the stage of `slot` owes a run: its layer names programs.
    fn owes_run(&self, slot: &dyn sealed::Slot) -> Result<bool, (LayerName, LayerError)> {
        todo!()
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
        todo!()
    }

    /// The stage `stage` over the revision, when the design declares its deliverable, of the layer's kind.
    #[must_use]
    pub fn stage(&self, stage: &Stage) -> Option<Box<dyn StageAt + '_>> {
        todo!()
    }

    /// The stage named by `key` over the revision, when the design declares its deliverable, of the layer's kind.
    #[must_use]
    pub fn stage_of(&self, key: &StageKey) -> Option<Box<dyn StageAt + '_>> {
        todo!()
    }

    /// The files the targets' derives write at this revision, each derived once from the revision's file, each the revision does not already hold so.
    ///
    /// # Errors
    /// A derive fails, named.
    pub fn derive(&self) -> Result<Writes, (DeriveName, LayerError)> {
        todo!()
    }

    /// Every file the targets' derives produce at this revision, whether or not the revision already holds the same bytes.
    ///
    /// # Errors
    /// A derive fails, named.
    pub fn derived_files(&self) -> Result<Writes, (DeriveName, LayerError)> {
        todo!()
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
            todo!()
        }

        fn file(&self) -> InDeliverable {
            todo!()
        }

        fn reads(&self) -> Vec<InDeliverable> {
            todo!()
        }

        fn derive(
            &self,
            _: &Design,
            _: &dyn Files,
        ) -> Result<Vec<(RepoDir, Printout)>, LayerError> {
            todo!()
        }
    }

    #[test]
    fn two_derives_claiming_one_file_are_refused_naming_both() {
        todo!()
    }

    #[test]
    fn derives_claiming_disjoint_files_succeed() {
        todo!()
    }

    #[test]
    fn derives_touch_watches_design_derived_file_and_declared_reads() {
        todo!()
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
        emit: Vec<fair_base::NodePath>,
    }

    impl crate::Layer for PassLayer {
        type Shape = ();
        type Form = fair_lang::CodeFolder;
        type Rule = fair_lang::Covering;

        fn facts(&self) -> &crate::LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            _: &crate::Over<'_>,
            _: fair_lang::DeliverableOf<'_, fair_lang::CodeFolder, fair_lang::Covering>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn units(&self, _: &crate::Over<'_>, (): &(), _: &mut crate::Units) {
            todo!()
        }

        fn steps(&self, _: crate::Direction) -> crate::Steps<'_, ()> {
            todo!()
        }

        fn brief(&self, task: &crate::TaskOver<'_, ()>) -> Result<crate::BriefText, LayerError> {
            todo!()
        }

        fn decides(&self) -> Option<&dyn crate::Decides<()>> {
            todo!()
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
            todo!()
        }
    }

    fn run_git(dir: &std::path::Path, args: &[&str]) {
        todo!()
    }

    #[test]
    fn pass_keep_scope_keeps_keyless_node_in_deliverable_scope() {
        todo!()
    }

    #[test]
    fn runs_docs_requires_runs_checks_and_no_deferred_doc_lints() {
        todo!()
    }
}
