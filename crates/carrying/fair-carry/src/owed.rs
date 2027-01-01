//! The work the job owes, one part of the state: every ask in the order the
//! look plans it, each under a key of its origin and an id only this module
//! mints, the pass's read state, and the units the fixes since the last other
//! change woke. Its methods on [`OwedEdit`] are the only writers of an owed
//! ask, so no code outside this module can obtain `&mut Owed` or replace the
//! whole part, and no id can be minted or deserialized outside this module.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use fair_base::{Clock, NodeKey, PartVersion, ShortHash, Versioned};
use fair_layer::engine::Batch;
use fair_propagate::LayerUnit;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::designing::{DesignRound, RoundCompared};
use crate::pass::{PassDecided, PassLeft};
use crate::state::EditOwes;
use crate::{Ask, DesignRun, Fix, Rerun};

/// An owed ask's id, which only this module mints, in the order asks are owed. A call's run keeps it, so the call names the change its own run began. Saved as its number; deserializing one goes through this module's saved-state reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct OwedId(u64);

impl std::fmt::Display for OwedId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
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
        EntryKey {
            by: saved.by,
            id: OwedId(saved.id),
        }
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
        &self.ask
    }

    /// Its id, which [`crate::SlotView::began_from`] matches.
    pub(crate) fn id(&self) -> OwedId {
        self.key.id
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
    let saved = SavedAsk::deserialize(deserializer)?;
    Ok(DueAsk {
        key: EntryKey::from(saved.key),
        ask: saved.ask,
    })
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
        Entry::Plan(Box::new(ask))
    }
}

/// The head of the owed work, which the look acts on before the settle. An outcome: `free_work` alone matches it.
#[derive(Clone, Debug)]
pub(crate) enum Due {
    /// Plan the ask.
    Plan(Box<DueAsk>),
    /// Read the pass at the tip.
    ReadPass,
}

/// The inner state of [`Owed`], private to this module: every queued entry in order, the last minted id, the units fixes woke since the last other change, what the pass read left, the work on the design that a quiet tip does, in order, and what such work was about that nobody finished, each with the hash of what there was to see.
#[derive(Clone, Debug, Default)]
struct Queue {
    entries: BTreeMap<EntryKey, Entry>,
    last: u64,
    fixed: BTreeSet<LayerUnit>,
    pass: PassLeft,
    designs: VecDeque<DesignRun>,
    designs_left: BTreeMap<NodeKey, ShortHash>,
}

/// Serialized form of [`Queue`]: entries as a list of `(key, entry)` pairs in order, the last minted id, the fixed units, the pass state, the work on the design, and what of it nobody finished.
#[derive(Serialize)]
struct WireOwed<'a> {
    entries: Vec<(EntryKey, &'a Entry)>,
    last: u64,
    fixed: &'a BTreeSet<LayerUnit>,
    pass: &'a PassLeft,
    designs: &'a VecDeque<DesignRun>,
    designs_left: &'a BTreeMap<NodeKey, ShortHash>,
}

/// Saved form of [`Owed`], deserialized by the state reader and converted only through [`Owed::restored`].
#[derive(Clone, Debug)]
pub(crate) struct SavedOwed(Queue);

impl<'de> Deserialize<'de> for SavedOwed {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<SavedOwed, D::Error> {
        #[derive(Deserialize)]
        struct RawOwed {
            entries: Vec<(SavedKey, Entry)>,
            last: u64,
            fixed: BTreeSet<LayerUnit>,
            #[serde(default)]
            pass: PassLeft,
            #[serde(default)]
            designs: VecDeque<DesignRun>,
            #[serde(default)]
            designs_left: BTreeMap<NodeKey, ShortHash>,
        }
        let raw = RawOwed::deserialize(deserializer)?;
        Ok(SavedOwed(Queue {
            entries: raw
                .entries
                .into_iter()
                .map(|(k, v)| (EntryKey::from(k), v))
                .collect(),
            last: raw.last,
            fixed: raw.fixed,
            pass: raw.pass,
            designs: raw.designs,
            designs_left: raw.designs_left,
        }))
    }
}

/// The work the job owes, one versioned part of the state: edited only through [`OwedEdit`] in this module.
#[derive(Clone, Debug)]
pub(crate) struct Owed(Versioned<Queue>);

impl Serialize for Owed {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let queue = &*self.0;
        WireOwed {
            entries: queue.entries.iter().map(|(k, v)| (*k, v)).collect(),
            last: queue.last,
            fixed: &queue.fixed,
            pass: &queue.pass,
            designs: &queue.designs,
            designs_left: &queue.designs_left,
        }
        .serialize(serializer)
    }
}

impl Owed {
    /// An empty owed queue at the first version.
    pub(crate) fn empty() -> Owed {
        Owed(Versioned::default())
    }

    /// Restores [`Owed`] from its saved form at the first version.
    pub(crate) fn restored(saved: SavedOwed) -> Owed {
        Owed(Versioned::restored(saved.0))
    }

    /// The version of its last move.
    pub(crate) fn at(&self) -> PartVersion {
        self.0.at()
    }

    /// Opens an edit handle over this queue using `clock`; the only way to mutate [`Owed`].
    pub(crate) fn edit<'a>(&'a mut self, clock: &'a mut Clock) -> OwedEdit<'a> {
        OwedEdit {
            owed: &mut self.0,
            clock,
        }
    }

    /// The head, none when nothing is owed.
    pub(crate) fn next(&self) -> Option<Due> {
        let (key, entry) = self.0.entries.first_key_value()?;
        Some(match entry {
            Entry::Plan(ask) => Due::Plan(Box::new(DueAsk {
                key: *key,
                ask: Ask::clone(ask),
            })),
            Entry::ReadPass => Due::ReadPass,
        })
    }

    /// Whether the followed edit owes a change.
    pub(crate) fn owes_edit(&self) -> bool {
        self.0.entries.keys().any(|key| key.by == Origin::Edit)
    }

    /// What the fixes since the last other change woke, which a later fix leaves out.
    pub(crate) fn fixed(&self) -> &BTreeSet<LayerUnit> {
        &self.0.fixed
    }

    /// What the pass's last read left for its change.
    pub(crate) fn pass_left(&self) -> &PassLeft {
        &self.0.pass
    }

    /// What the pass decided with no worker, if any.
    pub(crate) fn pass_decided(&self) -> Option<&PassDecided> {
        self.0.pass.decided.as_ref()
    }

    /// The work on the design a quiet tip does next, none where the job owes none.
    pub(crate) fn design(&self) -> Option<&DesignRun> {
        self.0.designs.front()
    }

    /// The nodes that work on the design was about and nobody finished, each with the hash of what there was to see of it then.
    pub(crate) fn designs_left(&self) -> &BTreeMap<NodeKey, ShortHash> {
        &self.0.designs_left
    }
}

/// The sole mutating handle to [`Owed`], keeping every invariant inside this module and handing out no `&mut Owed`.
pub(crate) struct OwedEdit<'a> {
    owed: &'a mut Versioned<Queue>,
    clock: &'a mut Clock,
}

impl OwedEdit<'_> {
    fn queue_mut(&mut self) -> &mut Queue {
        self.owed.edit(self.clock)
    }

    /// Owes a failed settle's fix.
    pub(crate) fn fix(&mut self, fix: Fix) {
        self.queue_mut()
            .owe(Origin::Fix, Entry::plan(Ask::Fix(fix)));
    }

    /// Owes a call's run behind any earlier one, and gives its id.
    pub(crate) fn call_run(&mut self, run: Rerun) -> OwedId {
        self.queue_mut()
            .owe(Origin::Call, Entry::plan(Ask::Run(run)))
    }

    /// Owes what a quiet tip's look asks: an import, the start's carry, a back or a design-moved run.
    pub(crate) fn look(&mut self, ask: Ask) {
        let origin = if matches!(ask, Ask::Discovery(_)) {
            Origin::Discovery
        } else {
            Origin::Look
        };
        self.queue_mut().owe(origin, Entry::plan(ask));
    }

    /// Owes work on the design, behind any asked before it.
    pub(crate) fn call_designs(&mut self, runs: Vec<DesignRun>) {
        self.queue_mut().designs.extend(runs);
    }

    /// Owes the next round of the first work on the design.
    pub(crate) fn design_round(&mut self, round: DesignRound) {
        let q = self.queue_mut();
        if let Some(run) = q.designs.front_mut() {
            run.ask(&round);
        }
        q.owe(Origin::Look, Entry::plan(Ask::Design(round)));
    }

    /// Workers of the first work on the design did `round`.
    pub(crate) fn design_compared(&mut self, round: RoundCompared) {
        if let Some(run) = self.queue_mut().designs.front_mut() {
            run.compared(round);
        }
    }

    /// The first work on the design has nothing more to ask, and what follows it takes its place; its workers did not settle `left`.
    pub(crate) fn design_done(&mut self, left: BTreeMap<NodeKey, ShortHash>) {
        let q = self.queue_mut();
        if let Some(then) = q.design_ended(left).and_then(|run| run.then()) {
            q.designs.push_front(then);
        }
    }

    /// The first work on the design is not done, so it goes with what follows it; nobody finished `left`.
    pub(crate) fn design_dropped(&mut self, left: BTreeMap<NodeKey, ShortHash>) {
        self.queue_mut().design_ended(left);
    }

    /// A retry can supply a missing caller or distinction before the review begins.
    pub(crate) fn supplement(&mut self, retry: crate::change::Discovery) {
        for entry in self.queue_mut().entries.values_mut() {
            if let Entry::Plan(ask) = entry
                && let Ask::Discovery(found) = ask.as_mut()
                && retry.repeats(found)
                && !retry.observation.is_blank()
                && !found.reports().any(|report| report == &retry.observation)
            {
                found.additions.push(retry.observation);
                return;
            }
        }
    }

    /// Owes a run an answer, a revert or an override queues, behind any earlier one.
    pub(crate) fn queue(&mut self, run: Rerun) {
        self.queue_mut()
            .owe(Origin::Queued, Entry::plan(Ask::Run(run)));
    }

    /// Replaces the edit's entries with what its follow owes, in its order, as a follow reads the whole edit from where it began.
    pub(crate) fn followed(&mut self, asks: &EditOwes) {
        let q = self.queue_mut();
        q.entries.retain(|key, _| key.by != Origin::Edit);
        for ask in asks.asks() {
            q.owe(Origin::Edit, Entry::plan(ask));
        }
    }

    /// Drops the edit's entries, as a revert ends the edit.
    pub(crate) fn reverted(&mut self) {
        self.queue_mut()
            .entries
            .retain(|key, _| key.by != Origin::Edit);
    }

    /// Owes a pass read, or reads an owed pass again in its place, and gives its id.
    pub(crate) fn owe_pass(&mut self) -> OwedId {
        let q = self.queue_mut();
        match q.pass_key() {
            Some(key) => {
                q.entries.insert(key, Entry::ReadPass);
                key.id
            }
            None => q.owe(Origin::Pass, Entry::ReadPass),
        }
    }

    /// Records the result of a pass read: plans its batches when any remain, or ends the pass and clears its read state. Returns `true` when the pass ended.
    pub(crate) fn pass_read(
        &mut self,
        batches: Vec<Batch>,
        decided: Option<PassDecided>,
        asked: Vec<NodeKey>,
    ) -> bool {
        let ends = batches.is_empty() && decided.is_none();
        let q = self.queue_mut();
        if let Some(key) = q.pass_key() {
            if ends {
                q.entries.remove(&key);
            } else {
                q.entries.insert(key, Entry::plan(Ask::Pass));
            }
        }
        if ends {
            q.pass = PassLeft::default();
        } else {
            q.pass.batches = batches;
            q.pass.decided = decided;
            q.pass.asked = asked;
        }
        ends
    }

    /// `began`'s change began: its entry goes, a pass clears its taken batches and decided commit while keeping what it asked, and a fix's wakes join what the fixes woke, which any other begin empties.
    pub(crate) fn began(&mut self, began: &DueAsk) {
        let q = self.queue_mut();
        q.entries.remove(&began.key);
        if matches!(began.ask, Ask::Pass) {
            let taken = q.pass.batches.len().min(crate::pass::PASS_CHANGE_BATCHES);
            q.pass.batches.drain(..taken);
            q.pass.decided = None;
            if !q.pass.batches.is_empty() {
                q.entries.insert(began.key, Entry::plan(Ask::Pass));
            }
        }
        if let Some(fix) = began.ask.as_fix() {
            q.fixed.extend(fix.woke().iter().cloned());
        } else {
            q.fixed.clear();
        }
    }

    /// The plan of `ask` gave nothing: its entry goes, and a round of work on the design is cut again.
    pub(crate) fn unplanned(&mut self, ask: &DueAsk) {
        let q = self.queue_mut();
        q.entries.remove(&ask.key);
        if let Ask::Design(round) = &ask.ask {
            q.design_undone(round);
        }
    }

    /// A change set aside before it landed owes its ask again under its own key, so it returns to its place; a set-aside pass reads again, as its begin took its batches, and a round of work on the design is cut again once a tip is quiet.
    pub(crate) fn again(&mut self, set_aside: DueAsk) {
        let q = self.queue_mut();
        match set_aside.ask {
            Ask::Pass => {
                let key = q.pass_key().unwrap_or(set_aside.key);
                q.entries.insert(key, Entry::ReadPass);
            }
            Ask::Design(round) => q.design_undone(&round),
            ask => {
                q.entries.insert(set_aside.key, Entry::plan(ask));
            }
        }
    }
}

impl Queue {
    /// The key of the pass's one entry, while it owes one.
    fn pass_key(&self) -> Option<EntryKey> {
        (self.entries.keys())
            .find(|key| key.by == Origin::Pass)
            .copied()
    }

    /// Takes the first work on the design, which ended, and keeps what it `left` where a settled host would ask for it again.
    fn design_ended(&mut self, left: BTreeMap<NodeKey, ShortHash>) -> Option<DesignRun> {
        let run = self.designs.pop_front()?;
        if run.tended() {
            self.designs_left.extend(left);
        }
        Some(run)
    }

    /// Nobody finished `round` of the first work on the design, since the branch moved.
    fn design_undone(&mut self, round: &DesignRound) {
        if let Some(run) = self.designs.front_mut() {
            run.unask(&round.batches);
        }
    }

    /// Owes `entry` by `by` under a fresh key, and gives its id.
    fn owe(&mut self, by: Origin, entry: Entry) -> OwedId {
        self.last = self.last.saturating_add(1);
        let id = OwedId(self.last);
        self.entries.insert(EntryKey { by, id }, entry);
        id
    }
}

#[cfg(test)]
mod tests {
    use fair_base::Clock;

    use super::{Due, DueAsk, Owed};
    use crate::{Ask, Rerun};

    /// Each ask `owed` holds, in the order the look plans them, a pass read as none; each is planned to nothing in turn.
    fn planned(mut owed: Owed) -> Vec<Option<Ask>> {
        let mut clock = Clock::default();
        let mut asks = Vec::new();
        while let Some(due) = owed.next() {
            match due {
                Due::Plan(ask) => {
                    owed.edit(&mut clock).unplanned(&ask);
                    asks.push(Some(ask.ask().clone()));
                }
                Due::ReadPass => {
                    owed.edit(&mut clock)
                        .pass_read(Vec::new(), None, Vec::new());
                    asks.push(None);
                }
            }
        }
        asks
    }

    /// The head of `owed`, which is a plan.
    fn head(owed: &Owed) -> DueAsk {
        match owed.next() {
            Some(Due::Plan(ask)) => *ask,
            due @ (Some(Due::ReadPass) | None) => panic!("the head is a plan: {due:?}"),
        }
    }

    /// A run of every stale output.
    fn stale() -> Rerun {
        Rerun {
            stale: true,
            ..Rerun::default()
        }
    }

    #[test]
    fn two_runs_owed_back_to_back_both_run_in_order() {
        let mut clock = Clock::default();
        let mut owed = Owed::empty();
        let first = owed.edit(&mut clock).call_run(Rerun::default());
        let second = owed.edit(&mut clock).call_run(stale());
        let began = head(&owed);
        assert_eq!(began.id(), first);
        owed.edit(&mut clock).began(&began);
        let next = head(&owed);
        assert_eq!((next.id(), next.ask().rerun()), (second, Some(&stale())));
        owed.edit(&mut clock).began(&next);
        assert!(owed.next().is_none());
    }

    #[test]
    fn an_aside_with_its_place_taken_keeps_its_ask_ahead_of_the_later_one() {
        let mut clock = Clock::default();
        let mut owed = Owed::empty();
        owed.edit(&mut clock).call_run(Rerun::default());
        let began = head(&owed);
        owed.edit(&mut clock).began(&began);
        owed.edit(&mut clock).call_run(stale());
        owed.edit(&mut clock).again(began);
        let order = vec![Some(Ask::Run(Rerun::default())), Some(Ask::Run(stale()))];
        assert_eq!(planned(owed), order);
    }
}
