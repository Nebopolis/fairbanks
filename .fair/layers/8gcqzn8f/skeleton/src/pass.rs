use std::collections::BTreeSet;

use fair_base::{NodeKey, NodePath, ObjectId, PartKey};
use fair_layer::Writes;
use fair_layer::engine::{Batch, Revision};
use fair_project::{NewMessage, ReadCommit, Repository, Snapshot, ViewCommit};
use fair_ties::MergeSide;

/// The subject of the commit of what a pass decided.
const DECIDED: &str = "fair: what the pass decided";
use serde::{Deserialize, Serialize};

use crate::error::Carried;
use crate::look::OwedCarry;
use crate::state::StateRead;
use crate::{CarryError, Carrying, Engine, IndexMade, Notice, trees};

/// The most pass batches one pass change runs at once, keeping worktrees bounded and landing incremental progress.
pub(crate) const PASS_CHANGE_BATCHES: usize = 4;

/// What a pass's reads leave for its changes, held inside [`crate::owed::Owed`]: the batches left, what it decided with no worker, which the next pass change holds as accepted, and the nodes the last round's batches asked about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PassLeft {
    pub(crate) batches: Vec<Batch>,
    pub(crate) decided: Option<PassDecided>,
    pub(crate) asked: Vec<NodeKey>,
}

/// What a pass decided with no worker: the commit it wrote that over, and the commit it wrote, whose files and rows a pass change writes over its input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PassDecided {
    pub(crate) over: ViewCommit,
    pub(crate) commit: ReadCommit,
}

/// What a pass read decided and left, read off the owner, which [`Carrying::pass_read`] takes; or the carry the tip owes first, which leaves the pass owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PassRead {
    tip: ViewCommit,
    carry: Option<OwedCarry>,
    batches: Vec<Batch>,
    decided: Option<PassDecided>,
    asked: Vec<NodeKey>,
    said: Vec<crate::LayerWords>,
    notices: Vec<Notice>,
    open: usize,
}

impl PassRead {
    /// The read of `tip`, which owes `carry` before the pass's next batch: the pass takes nothing from it.
    fn yields(tip: &ViewCommit, carry: OwedCarry) -> PassRead {
        todo!()
    }

    /// The carry the tip owes before the pass's next batch, which the read found in place of the pass's work.
    pub(crate) fn carry(&self) -> Option<&OwedCarry> {
        todo!()
    }

    /// What the pass could not decide or write, worded for a finding.
    pub(crate) fn said(&self) -> &[crate::LayerWords] {
        todo!()
    }

    /// What to raise: changed nodes with no id, and once the pass ends, the nodes its batches asked about that no row places.
    pub(crate) fn notices(&self) -> &[Notice] {
        todo!()
    }
}

/// The tip a pass read, and the commit of what it decided.
impl fair_base::Parts<ObjectId> for PassRead {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// The pass and the tip's code index, read off the owner through [`StateRead`].
impl StateRead<'_> {
    /// Reads the pass over `head` off the owner, with the tip's index and the repository's history: an import the tip owes first; else what each pass layer decides with no worker, written as blobs, the batches it leaves, only those over the deliverables of outputs that owe a carry while the tip owes one, and what it says; the carry itself once nothing of those deliverables is left; and when the pass leaves nothing, the nodes the last round's batches asked about that no row places.
    pub(crate) fn read_pass(
        &self,
        engine: &Engine,
        repository: &Repository,
        head: &ViewCommit,
    ) -> Result<PassRead, CarryError> {
        todo!()
    }

    /// What the tip at `tree` owes before the pass's batches, as the look at a quiet tip finds it; none where a design file does not read, which says nothing of what the tip owes.
    fn owed_before_pass(
        &self,
        engine: &Engine,
        tree: &Snapshot<'_>,
    ) -> Result<Option<OwedCarry>, CarryError> {
        todo!()
    }

    /// The commit over `input` with what the pass decided with no worker written over it, its rows applied to the input's table by the one rule an older edit reaches a newer table by, so a row of a link someone changed since the pass read the tip keeps that later word; which a pass change holds as accepted.
    pub(crate) fn pass_decided(
        &self,
        repository: &Repository,
        input: &ReadCommit,
    ) -> Result<ReadCommit, CarryError> {
        todo!()
    }

    /// The code tree of `tip` when the state keeps no index of the same code; none when already indexed.
    pub(crate) fn index_due(
        &self,
        repository: &Repository,
        tip: &ViewCommit,
    ) -> Result<Option<fair_base::TreeId>, CarryError> {
        todo!()
    }
}

/// The paths of the nodes among `asked`, which the pass's last round asked about, that no row places at `at`, raised once the pass ends.
fn undecided_paths(
    engine: &Engine,
    at: &Revision<'_>,
    asked: &[NodeKey],
) -> Result<Vec<NodePath>, CarryError> {
    todo!()
}

/// The pass and the tip's code index.
impl Carrying {
    /// Owes a pass read and gives its id.
    pub(crate) fn owe_pass(&mut self) -> crate::OwedId {
        todo!()
    }

    /// Takes a pass's read, read while a pass is owed over the pass as it stands: what it decided and its batches wait for `Ask::Pass`, or it ends when it leaves neither, with the decisions still open.
    pub(crate) fn pass_read(&mut self, read: PassRead) -> Option<usize> {
        todo!()
    }

    /// Keeps `made`, read while the state kept no index of its code, as the code index, which plans, wakes and passes read.
    pub(crate) fn index_made(&mut self, made: IndexMade) {
        todo!()
    }
}
