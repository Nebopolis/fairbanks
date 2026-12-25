use std::collections::BTreeSet;
use std::marker::PhantomData;

use fair_base::{CitedText, NodeKey, NodePath, PartKey, RepoEntry, RepoPath};
use fair_lang::{FindingCites, LayerName};

use crate::pass::Batch;
use crate::stage::StageKey;
use fair_form::Print;

use crate::{
    LayerError, LayerWords, Noted, Offered, StatedRow, Teller, TiesOf, UnitKey, Writes, Written,
};

/// The moment a transform of a task's steps runs at: a refusal leaves the task stuck.
#[derive(Clone, Copy, Debug)]
pub struct Transforming;

/// The moment a task's result is handed back, by its transforms or its worker: a refusal sends it back to its worker, or leaves a task no worker wrote stuck.
#[derive(Clone, Copy, Debug)]
pub struct Accepting;

/// A land's first step, before the move check.
#[derive(Clone, Copy, Debug)]
pub struct AtLanding;

/// A land's step after the move check, which follows the tree the change lands.
#[derive(Clone, Copy, Debug)]
pub struct AfterLanding;

/// A pass deciding over one deliverable.
#[derive(Clone, Copy, Debug)]
pub struct Deciding;

/// A moment whose position may open rows of the open findings.
pub trait OpensRows {}
impl OpensRows for AtLanding {}
impl OpensRows for AfterLanding {}

/// What a position at the moment `M` writes: files, through the engine's one writer of trees; rows, through [`TiesOf`]; and what the moment takes beside, each method only on the moments that take it. Only the engine's face makes one.
///
/// A transform cannot drop a record row, which only a land's first step does:
///
/// ```compile_fail,E0599
/// fn drops(out: &mut fair_layer::Writing<'_, fair_layer::Transforming>, path: fair_base::RepoPath) {
///     out.drop_record(path);
/// }
/// ```
pub struct Writing<'w, M> {
    rows: TiesOf<'w>,
    /// The layer whose position writes, the teller of the words it states.
    by: LayerName,
    wrote: Wrote<M>,
}

/// What a position at the moment `M` wrote beside its rows, which the engine reads back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrote<M> {
    files: Writes,
    refused: Vec<LayerWords>,
    discoveries: BTreeSet<RepoPath>,
    advice: Vec<LayerWords>,
    noted: Vec<Noted>,
    dropped: Vec<RepoPath>,
    carried: Vec<UnitKey>,
    batches: Vec<Batch>,
    /// Each node asked about, with the line its batch names it by, which the layer tells.
    asks: Vec<(NodeKey, CitedText<FindingCites>)>,
    unnamed: Vec<NodePath>,
    /// The places of the stated rows the layer refused, which the engine does not take.
    turned: BTreeSet<usize>,
    moment: PhantomData<M>,
}

impl<M> Wrote<M> {
    /// Nothing written.
    pub(crate) fn new() -> Wrote<M> {
        todo!()
    }

    /// The files it writes or removes.
    #[must_use]
    pub fn files(&self) -> &Writes {
        todo!()
    }

    /// Each refusal, worded for the worker, a row or a finding as the moment says, by its layer or the contract.
    #[must_use]
    pub fn refused(&self) -> &[LayerWords] {
        todo!()
    }
}

impl<M: OpensRows> Wrote<M> {
    /// The rows it opens.
    #[must_use]
    pub fn noted(&self) -> &[Noted] {
        todo!()
    }
}

impl Wrote<Accepting> {
    /// Refused files whose behavior needs a backward judgement by their owning unit.
    pub fn discoveries(&self) -> impl Iterator<Item = &RepoPath> {
        todo!()
    }

    /// The text of each row the result shows, which lands with it.
    #[must_use]
    pub fn advice(&self) -> &[LayerWords] {
        todo!()
    }
}

impl Wrote<AtLanding> {
    /// The outputs whose record rows go though the land leaves their files.
    #[must_use]
    pub fn dropped(&self) -> &[RepoPath] {
        todo!()
    }

    /// The units it counts carried at their inputs, as a cascade that stands leaves them.
    #[must_use]
    pub fn carried(&self) -> &[UnitKey] {
        todo!()
    }
}

impl Wrote<Deciding> {
    /// The batches left, in order.
    #[must_use]
    pub fn batches(&self) -> &[Batch] {
        todo!()
    }

    /// The nodes the batches ask about.
    pub fn asked(&self) -> impl Iterator<Item = NodeKey> + '_ {
        todo!()
    }

    /// The changed nodes with no id, which no row can name.
    #[must_use]
    pub fn unnamed(&self) -> &[NodePath] {
        todo!()
    }

    /// Keeps of the nodes it asks about those `node` keeps, and of the nodes with no id those `path` keeps.
    pub(crate) fn keep_scope(
        &mut self,
        node: impl Fn(NodeKey) -> bool,
        path: impl Fn(&NodePath) -> bool,
    ) {
        todo!()
    }

    /// Leaves the nodes it asks about to batches of `deliverable` of at most `room` nodes each, in the order asked: each batch named by its first node's part, its worker reading the line of each of its nodes.
    pub(crate) fn cut(&mut self, deliverable: NodeKey, room: usize, by: &LayerName) {
        todo!()
    }
}

impl<'w, M> Writing<'w, M> {
    /// Nothing written yet by the layer `by`, with the rows `rows`.
    pub(crate) fn new(rows: TiesOf<'w>, by: LayerName) -> Writing<'w, M> {
        todo!()
    }

    /// The layer's words of `text`.
    fn said(&self, text: CitedText<FindingCites>) -> LayerWords {
        todo!()
    }

    /// What it wrote beside its rows.
    pub(crate) fn wrote(self) -> Wrote<M> {
        todo!()
    }

    /// Writes `value` printed at `path`, in place of what is there.
    ///
    /// # Errors
    /// The value does not print.
    pub fn write(&mut self, path: RepoPath, value: &dyn Print) -> Result<(), LayerError> {
        todo!()
    }

    /// Removes the file at `path`.
    pub fn remove(&mut self, path: RepoPath) {
        todo!()
    }

    /// The change of rows the position writes.
    pub fn rows(&mut self) -> &mut TiesOf<'w> {
        todo!()
    }

    /// Refuses what the position was handed, or says what it could not write, in the layer's words worded for the reader the moment has.
    pub fn refuse(&mut self, why: CitedText<FindingCites>) {
        todo!()
    }

    /// Whether any refusal has been recorded so far.
    #[must_use]
    pub fn has_refusals(&self) -> bool {
        todo!()
    }

    /// Refuses as `refuse` does, in the contract's own words.
    pub(crate) fn refuse_own(&mut self, why: LayerWords) {
        todo!()
    }
}

impl<M: OpensRows> Writing<'_, M> {
    /// Opens `row`, of a kind its target declares.
    pub fn note(&mut self, row: Noted) {
        todo!()
    }
}

impl Writing<'_, Accepting> {
    /// Refuses a result and asks for a separate judgement of the worker's reproducer.
    pub fn refuse_discovery(&mut self, path: RepoPath, why: CitedText<FindingCites>) {
        todo!()
    }

    /// Shows `text`, the layer's words, of the result as a row that lands with it.
    pub fn advise(&mut self, text: CitedText<FindingCites>) {
        todo!()
    }

    /// Refuses `row`, a row the worker stated, saying `why`, the layer's words, to the worker: the engine does not take it, and the result goes back to its worker.
    pub fn refuse_row(&mut self, row: &StatedRow, why: CitedText<FindingCites>) {
        todo!()
    }

    /// Takes each row the worker stated with `offered` that the layer did not refuse, whole and as the worker's, and refuses each that does not stand, worded for the worker: the engine's one take of a worker's rows, after the layer's judgement.
    pub(crate) fn take_stated(&mut self, offered: &Offered<'_>) -> Result<(), LayerError> {
        todo!()
    }
}

impl Writing<'_, AtLanding> {
    /// Drops the record row of the output at `path` though the land leaves its file, as a page the shared repository keeps.
    pub fn drop_record(&mut self, path: RepoPath) {
        todo!()
    }

    /// Counts the unit `unit` carried at its inputs as the change's plan has them.
    pub fn count_carried(&mut self, unit: UnitKey) {
        todo!()
    }
}

impl Writing<'_, Deciding> {
    /// Leaves the part `part` of the deliverable to a batch whose worker reads `text`, the layer's words, and may write `grant`.
    pub fn batch(&mut self, part: UnitKey, text: CitedText<FindingCites>, grant: Vec<RepoEntry>) {
        todo!()
    }

    /// Asks a batch about `node`, which the batch names by `line`, the layer's words; the engine keeps it only where it lies in the deliverable's scope, and cuts the nodes asked into batches of the layer's room.
    pub fn ask(&mut self, node: NodeKey, line: CitedText<FindingCites>) {
        todo!()
    }

    /// Says the changed node at `path` has no id, so no row can name it; the engine keeps it only where it lies in the deliverable's scope.
    pub fn unnamed(&mut self, path: NodePath) {
        todo!()
    }
}
