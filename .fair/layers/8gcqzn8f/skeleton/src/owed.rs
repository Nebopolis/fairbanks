//! The work the job owes, one part of the state: every ask in the order the
//! look plans it, each under a key of its origin and an id only this module
//! mints, the pass's read state, and the units the fixes since the last other
//! change woke. Its methods on [`OwedEdit`] are the only writers of an owed
//! ask, so no code outside this module can obtain `&mut Owed` or replace the
//! whole part, and no id can be minted or deserialized outside this module.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Clock, NodeKey, PartVersion, Versioned};
use fair_layer::engine::Batch;
use fair_propagate::LayerUnit;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::pass::{PassDecided, PassLeft};
use crate::state::EditOwes;
use crate::{Ask, Fix, Rerun};

/// An owed ask's id, which only this module mints, in the order asks are owed. A call's run keeps it, so the call names the change its own run began. Saved as its number; deserializing one goes through this module's saved-state reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct OwedId(u64);

impl std::fmt::Display for OwedId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// Who owes an ask, in the order the look plans them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Origin {
    /// The fix a failed settle asks.
    Fix,
    /// A call's run.
    Call,
    /// The followed edit: its fresh, back and carry, in that order.
    Edit,
    /// What a quiet tip's look asks.
    Look,
    /// Review discoveries after any earlier decision's forward carry.
    Discovery,
    /// The pass.
    Pass,
    /// A run an answer, a revert or an override queues.
    Queued,
}

/// An entry's place in the order: its origin, then when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct EntryKey {
    by: Origin,
    id: OwedId,
}

/// Saved form of [`EntryKey`], private to this module so no caller outside `owed.rs` can deserialize an [`OwedId`].
#[derive(Deserialize)]
struct SavedKey {
    by: Origin,
    id: u64,
}

impl From<SavedKey> for EntryKey {
    fn from(saved: SavedKey) -> EntryKey {
        todo!()
    }
}

/// A planned ask with its place in the owed queue, which a plan read, `Unplanned` and the change it begins carry, so an aside hands it back whole. Saved with its change and read back only through [`read_ask`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct DueAsk {
    key: EntryKey,
    ask: Ask,
}

impl DueAsk {
    /// The change to plan.
    pub(crate) fn ask(&self) -> &Ask {
        todo!()
    }

    /// Its id, which [`crate::SlotView::began_from`] matches.
    pub(crate) fn id(&self) -> OwedId {
        todo!()
    }
}

/// Saved form of [`DueAsk`], read only through [`read_ask`].
#[derive(Deserialize)]
struct SavedAsk {
    key: SavedKey,
    ask: Ask,
}

/// Deserializes a [`DueAsk`] inside a saved change without giving [`DueAsk`] or [`OwedId`] a public `Deserialize` impl.
pub(crate) fn read_ask<'de, D: Deserializer<'de>>(deserializer: D) -> Result<DueAsk, D::Error> {
    todo!()
}

/// What one entry in the queue holds: a plan of its ask, or the pass's read, which comes before its batches plan.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Entry {
    Plan(Box<Ask>),
    ReadPass,
}

impl Entry {
    /// A plan of `ask`.
    fn plan(ask: Ask) -> Entry {
        todo!()
    }
}

/// The head of the owed work, which the look acts on between the index and the settle. An outcome: `free_work` alone matches it.
#[derive(Clone, Debug)]
pub(crate) enum Due {
    /// Plan the ask.
    Plan(Box<DueAsk>),
    /// Read the pass at the tip.
    ReadPass,
}

/// The inner state of [`Owed`], private to this module: every queued entry in order, the last minted id, the units fixes woke since the last other change, and what the pass read left.
#[derive(Clone, Debug, Default)]
struct Queue {
    entries: BTreeMap<EntryKey, Entry>,
    last: u64,
    fixed: BTreeSet<LayerUnit>,
    pass: PassLeft,
}

/// Serialized form of [`Queue`]: entries as a list of `(key, entry)` pairs in order, the last minted id, the fixed units, and the pass state.
#[derive(Serialize)]
struct WireOwed<'a> {
    entries: Vec<(EntryKey, &'a Entry)>,
    last: u64,
    fixed: &'a BTreeSet<LayerUnit>,
    pass: &'a PassLeft,
}

/// Saved form of [`Owed`], deserialized by the state reader and converted only through [`Owed::restored`].
#[derive(Clone, Debug)]
pub(crate) struct SavedOwed(Queue);

impl<'de> Deserialize<'de> for SavedOwed {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<SavedOwed, D::Error> {
        todo!()
    }
}

/// The work the job owes, one versioned part of the state: edited only through [`OwedEdit`] in this module.
#[derive(Clone, Debug)]
pub(crate) struct Owed(Versioned<Queue>);

impl Serialize for Owed {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        todo!()
    }
}

impl Owed {
    /// An empty owed queue at the first version.
    pub(crate) fn empty() -> Owed {
        todo!()
    }

    /// Restores [`Owed`] from its saved form at the first version.
    pub(crate) fn restored(saved: SavedOwed) -> Owed {
        todo!()
    }

    /// The version of its last move.
    pub(crate) fn at(&self) -> PartVersion {
        todo!()
    }

    /// Opens an edit handle over this queue using `clock`; the only way to mutate [`Owed`].
    pub(crate) fn edit<'a>(&'a mut self, clock: &'a mut Clock) -> OwedEdit<'a> {
        todo!()
    }

    /// The head, none when nothing is owed.
    pub(crate) fn next(&self) -> Option<Due> {
        todo!()
    }

    /// Whether the followed edit owes a change.
    pub(crate) fn owes_edit(&self) -> bool {
        todo!()
    }

    /// What the fixes since the last other change woke, which a later fix leaves out.
    pub(crate) fn fixed(&self) -> &BTreeSet<LayerUnit> {
        todo!()
    }

    /// What the pass's last read left for its change.
    pub(crate) fn pass_left(&self) -> &PassLeft {
        todo!()
    }

    /// What the pass decided with no worker, if any.
    pub(crate) fn pass_decided(&self) -> Option<&PassDecided> {
        todo!()
    }
}

/// The sole mutating handle to [`Owed`], keeping every invariant inside this module and handing out no `&mut Owed`.
pub(crate) struct OwedEdit<'a> {
    owed: &'a mut Versioned<Queue>,
    clock: &'a mut Clock,
}

impl OwedEdit<'_> {
    fn queue_mut(&mut self) -> &mut Queue {
        todo!()
    }

    /// Owes a failed settle's fix.
    pub(crate) fn fix(&mut self, fix: Fix) {
        todo!()
    }

    /// Owes a call's run behind any earlier one, and gives its id.
    pub(crate) fn call_run(&mut self, run: Rerun) -> OwedId {
        todo!()
    }

    /// Owes what a quiet tip's look asks: an import, the start's carry, a back or a design-moved run.
    pub(crate) fn look(&mut self, ask: Ask) {
        todo!()
    }

    /// A retry can supply a missing caller or distinction before the review begins.
    pub(crate) fn supplement(&mut self, retry: crate::change::Discovery) {
        todo!()
    }

    /// Owes a run an answer, a revert or an override queues, behind any earlier one.
    pub(crate) fn queue(&mut self, run: Rerun) {
        todo!()
    }

    /// Replaces the edit's entries with what its follow owes, in its order, as a follow reads the whole edit from where it began.
    pub(crate) fn followed(&mut self, asks: &EditOwes) {
        todo!()
    }

    /// Drops the edit's entries, as a revert ends the edit.
    pub(crate) fn reverted(&mut self) {
        todo!()
    }

    /// Owes a pass read, or reads an owed pass again in its place, and gives its id.
    pub(crate) fn owe_pass(&mut self) -> OwedId {
        todo!()
    }

    /// Records the result of a pass read: plans its batches when any remain, or ends the pass and clears its read state. Returns `true` when the pass ended.
    pub(crate) fn pass_read(
        &mut self,
        batches: Vec<Batch>,
        decided: Option<PassDecided>,
        asked: Vec<NodeKey>,
    ) -> bool {
        todo!()
    }

    /// `began`'s change began: its entry goes, a pass clears its taken batches and decided commit while keeping what it asked, and a fix's wakes join what the fixes woke, which any other begin empties.
    pub(crate) fn began(&mut self, began: &DueAsk) {
        todo!()
    }

    /// The plan of `ask` gave nothing: its entry goes.
    pub(crate) fn unplanned(&mut self, ask: &DueAsk) {
        todo!()
    }

    /// A change set aside before it landed owes its ask again under its own key, so it returns to its place; a set-aside pass reads again, as its begin took its batches.
    pub(crate) fn again(&mut self, set_aside: DueAsk) {
        todo!()
    }
}

impl Queue {
    /// The key of the pass's one entry, while it owes one.
    fn pass_key(&self) -> Option<EntryKey> {
        todo!()
    }

    /// Owes `entry` by `by` under a fresh key, and gives its id.
    fn owe(&mut self, by: Origin, entry: Entry) -> OwedId {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use fair_base::Clock;

    use super::{Due, DueAsk, Owed};
    use crate::{Ask, Rerun};

    /// Each ask `owed` holds, in the order the look plans them, a pass read as none; each is planned to nothing in turn.
    fn planned(mut owed: Owed) -> Vec<Option<Ask>> {
        todo!()
    }

    /// The head of `owed`, which is a plan.
    fn head(owed: &Owed) -> DueAsk {
        todo!()
    }

    /// A run of every stale output.
    fn stale() -> Rerun {
        todo!()
    }

    #[test]
    fn two_runs_owed_back_to_back_both_run_in_order() {
        todo!()
    }

    #[test]
    fn an_aside_with_its_place_taken_keeps_its_ask_ahead_of_the_later_one() {
        todo!()
    }
}
