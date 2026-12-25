use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fair_base::{Digest, NodeKey, PartKey, RepoPath, SavedText};
use fair_lang::Presence;
use fair_layer::engine::{
    OfUnits, Revision, Stage, StageAt, StageKey, StatedUnit, UnitPaths, UnitTree,
};
use fair_layer::{PartRead, RowRoles, StaleLine, Unit, UnitKey};
use fair_project::ProjectAt;
use fair_ties::{Tie, TieRole, TieRows as _, TiesEdit};
use fair_tiles::Part;

use crate::{PropagateError, TreeKey};

/// What a unit read of a design part: its content (with its digest if present), or only that it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadDigest {
    /// Its content's digest, or `None` when the part is absent in the design.
    Content(Option<Digest>),
    /// Only that the part is there.
    Presence,
    /// Its content, which stamps show and the unit's inputs leave out.
    Stamped,
}

/// A design part a unit reads, and what it read of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DesignRead {
    part: PartKey,
    read: ReadDigest,
}

/// One unit of a stage's work as the work keeps it: the unit its layer stated, which says what it reads, writes, keeps, waits on, follows, finds and imports, beside the design parts it reads with their digests at the work's revision and the digest of what it derives from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkUnit {
    stated: Arc<Unit>,
    design: Vec<DesignRead>,
    inputs: Digest,
}

impl WorkUnit {
    /// The unit its layer stated, read through [`StatedUnit`].
    #[must_use]
    pub fn stated(&self) -> &Unit {
        todo!()
    }

    /// The digest of what this unit derives from at `at`, had each node of `was` the digest it gives there.
    pub(crate) fn inputs_of(
        &self,
        rows: &RowRoles,
        at: &ProjectAt<'_>,
        was: &BTreeMap<NodeKey, Digest>,
    ) -> Digest {
        todo!()
    }

    /// The nodes that `was`, this unit at the revision beside it, derived from otherwise than it does at `at`: those whose content differs and those of a row that wakes it, each it derives from where it is new; none where anything else of what it derives from differs.
    pub(crate) fn rereads(
        &self,
        rows: &RowRoles,
        at: &ProjectAt<'_>,
        was: Option<(&WorkUnit, &ProjectAt<'_>)>,
    ) -> Option<BTreeSet<NodeKey>> {
        todo!()
    }

    /// Whether every design part this unit reads is either carried back or unchanged in `presence`.
    #[must_use]
    pub fn reads_unchanged(
        &self,
        presence: &BTreeMap<PartKey, Presence>,
        carried_back: &BTreeSet<PartKey>,
    ) -> bool {
        todo!()
    }

    /// Whether one of its outputs, or of what only its layer's land writes, covers `path`: the one rule of whether a unit writes a path, which a person's edit, a land's facts and a removal read.
    #[must_use]
    pub fn writes(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// Whether one of its outputs covers `path`: the one rule of whether its task may write a path.
    #[must_use]
    pub(crate) fn grants(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// Whether this unit writes `path` (via `outputs` or `landed`) or may edit `path` via
    /// forward-carry `extra_grants`.
    #[must_use]
    pub fn may_edit(&self, path: &RepoPath) -> bool {
        todo!()
    }
}

/// Which of a work's [`RowRoles`] a row reaches its units by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowUse {
    /// The rows its units read: what a carry's brief holds.
    Reads,
    /// The rows it judges over its deliverable ([`RowRoles::judges_over`]): what a person's edit carries back through, and what a back's or a finish's brief holds.
    Judges,
    /// The rows that stale its units and that a result wakes them by: those of a role its units read and its layer neither writes nor judges.
    Wakes,
}

impl RowUse {
    /// Whether a row of `role` reaches the units of a layer of `roles` by this use: the one rule of which roles each use takes.
    #[must_use]
    pub fn takes(self, roles: &RowRoles, role: TieRole) -> bool {
        todo!()
    }
}

/// The rows of an edit that reach some units of a work by one use, as [`Work::rows_of`] alone gives them: the one way the carrying crates read which nodes a row reaches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoutedRows(TiesEdit);

impl RoutedRows {
    /// The nodes its rows tie.
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "the one rule rows reach units by reads the rows it routed"
    )]
    pub fn nodes(&self) -> BTreeSet<NodeKey> {
        todo!()
    }

    /// It holds no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Whether any routed row carries a role in `roles`.
    #[must_use]
    pub fn has_role(&self, roles: &BTreeSet<TieRole>) -> bool {
        todo!()
    }
}

/// Written as the edit of its rows writes itself: each row removed as `-` and its line, then each written as `+` and its.
impl std::fmt::Display for RoutedRows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// A stage's work: its layer's units over one deliverable, a tree of parts in source order under the stage's top, each leaf a unit, and the room one tile has. Tiles are cut within it. Only [`Work::at`] makes one, from the units the layer stated, so each unit's inputs are the one rule's digest of what it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    tree: Part<TreeKey>,
    units: BTreeMap<UnitKey, WorkUnit>,
    room: usize,
    deliverable: NodeKey,
    rows: RowRoles,
    /// The nodes each unit read in the same stage's work over the table an edit began from and does not read now, which rows reach it by as well.
    before: BTreeMap<UnitKey, BTreeSet<NodeKey>>,
    /// Reverse index from each design node to the sorted units that reach it (either now or in `before`).
    by_node: BTreeMap<NodeKey, Vec<UnitKey>>,
}

/// Inserts `unit` into the sorted reverse index for each node in `nodes`.
fn index_nodes(
    by_node: &mut BTreeMap<NodeKey, Vec<UnitKey>>,
    unit: &UnitKey,
    nodes: impl IntoIterator<Item = NodeKey>,
) {
    todo!()
}

/// The part of the tree `tree` names, each leaf at the size its unit of `units` states.
fn part_of(
    tree: &UnitTree,
    top_key: &TreeKey,
    units: &BTreeMap<UnitKey, Arc<Unit>>,
) -> Part<TreeKey> {
    todo!()
}

/// The record of `unit`, a unit its layer stated over the deliverable at `at`, of a layer whose units read rows of `rows`: its design reads with their digests in `at`'s design, and its inputs the one rule's digest of those reads, by key and digest, then each row of its nodes of a role that wakes its units as `at`'s table holds it, then its other lines. A row of a role the layer writes or judges is its own statement, which no output of it depends on, so it is no input.
fn record_of(unit: &Arc<Unit>, rows: &RowRoles, at: &ProjectAt<'_>) -> WorkUnit {
    todo!()
}

/// Each row of the nodes of `unit` of a role that wakes its units, as `at`'s table holds it.
fn wakers<'t>(
    unit: &Unit,
    rows: &'t RowRoles,
    at: &'t ProjectAt<'_>,
) -> impl Iterator<Item = &'t Tie> {
    todo!()
}

/// The digest of a unit's inputs: a line of each design read but those stamps show, its part and the digest of its content where it reads its content, then each row's line as the ties table writes it, then each other line after a tab.
fn inputs<'t>(
    design: &[DesignRead],
    ties: impl Iterator<Item = &'t Tie>,
    also: &[StaleLine],
) -> Digest {
    todo!()
}

/// Keeps `lost`, nodes `unit` reads no more, among those rows reach it by, beside each it lost earlier.
fn still_reach(
    before: &mut BTreeMap<UnitKey, BTreeSet<NodeKey>>,
    by_node: &mut BTreeMap<NodeKey, Vec<UnitKey>>,
    unit: &UnitKey,
    lost: Vec<NodeKey>,
) {
    todo!()
}

impl Work {
    /// The work of `stage` over `revision`, from the units its layer states, with the room one tile of the layer holds: the tree under the stage's top, and each unit's record over the revision. None where the revision's design lacks the stage's deliverable.
    ///
    /// # Errors
    /// The layer fails.
    pub fn at(revision: &Revision<'_>, stage: &Stage) -> Result<Option<Work>, PropagateError> {
        todo!()
    }

    /// The live stage and work of `key` over `revision`; none where the revision's design lacks the stage's deliverable or its layer is not in use.
    ///
    /// # Errors
    /// The layer fails.
    pub fn at_key(
        revision: &Revision<'_>,
        key: &StageKey,
    ) -> Result<Option<(Stage, Work)>, PropagateError> {
        todo!()
    }

    /// The work of `stage_at`, over `at`, its revision.
    pub(crate) fn of(at: &ProjectAt<'_>, stage_at: &dyn StageAt) -> Result<Work, PropagateError> {
        todo!()
    }

    /// The tree, each leaf at the size its unit states.
    #[must_use]
    pub fn tree(&self) -> &Part<TreeKey> {
        todo!()
    }

    /// The size one tile holds.
    #[must_use]
    pub fn room(&self) -> usize {
        todo!()
    }

    /// Each leaf by key.
    #[must_use]
    pub fn units(&self) -> &BTreeMap<UnitKey, WorkUnit> {
        todo!()
    }

    /// The roles of the rows its units read, it writes and it judges, its layer's.
    #[must_use]
    pub fn rows(&self) -> &RowRoles {
        todo!()
    }

    /// The digest of what `unit` derives from; it is stale when the carry record holds another.
    #[must_use]
    pub fn inputs(&self, unit: &UnitKey) -> Option<Digest> {
        todo!()
    }

    /// What belongs to `units`, a task's of this work.
    #[must_use]
    pub fn paths_of(&self, units: &[UnitKey]) -> UnitPaths<'_, OfUnits> {
        todo!()
    }

    /// Whether it proves `unit` gone: it lists no such unit.
    #[must_use]
    pub(crate) fn proves_gone(&self, unit: &UnitKey) -> bool {
        todo!()
    }

    /// The nodes `unit` reads.
    pub fn nodes_of(&self, unit: &UnitKey) -> impl Iterator<Item = NodeKey> {
        todo!()
    }

    /// The nodes rows reach `unit` by: those it reads, and those it read in the table an edit began from.
    fn reached(&self, unit: &UnitKey) -> impl Iterator<Item = NodeKey> {
        todo!()
    }

    /// Whether the work takes `tie` by `by`: its layer takes the row's role for that use, and a row it judges is one it judges over its deliverable.
    fn takes(&self, by: RowUse, tie: &Tie) -> bool {
        todo!()
    }

    /// The sorted units of this work that reach `node` (by reading it now or before the edit).
    #[must_use]
    pub fn units_reaching(&self, node: NodeKey) -> &[UnitKey] {
        todo!()
    }

    /// Whether the work takes `tie` by `by`: its layer takes the row's role for that use, and a row it judges is one it judges over its deliverable.
    #[must_use]
    pub fn takes_row(&self, by: RowUse, tie: &Tie) -> bool {
        todo!()
    }

    /// The units of this work reached by any row of `rows` under `by`, computed in one pass over `rows`.
    #[must_use]
    pub fn units_reached(&self, rows: &TiesEdit, by: RowUse) -> BTreeSet<UnitKey> {
        todo!()
    }

    /// The rows of `rows` that reach any of `units` by `by`, as [`Work::reaches`] says.
    #[must_use]
    pub fn rows_of(&self, units: &[UnitKey], rows: &TiesEdit, by: RowUse) -> RoutedRows {
        todo!()
    }

    /// The design parts read by `units` that changed in `presence` (excluding `carried_back`): a part read for presence only counts as changed when added, while a part read for content counts whenever present in `presence` (including removal).
    #[must_use]
    pub fn changed_design_parts(
        &self,
        units: &[UnitKey],
        presence: &BTreeMap<PartKey, Presence>,
        carried_back: &BTreeSet<PartKey>,
    ) -> BTreeSet<PartKey> {
        todo!()
    }

    /// Whether `now`, the same stage's work over newer files, states a unit this work lacks or changes any existing unit's inputs or design reads.
    #[must_use]
    pub fn has_changes(&self, now: &Work) -> bool {
        todo!()
    }

    /// Each existing unit that reads in `now` a part in `changed` it did not read in this work, with those newly-read parts.
    #[must_use]
    pub fn gained_parts(
        &self,
        now: &Work,
        changed: &BTreeSet<PartKey>,
    ) -> Vec<(UnitKey, Vec<PartKey>)> {
        todo!()
    }

    /// Moves what each unit reads, its tree and its inputs to what `now`, the same stage's work over newer files, says, and takes each unit `now` states that it lacks; the nodes rows reach it by from the edit's start stay.
    pub fn reread(&mut self, now: &Work) {
        todo!()
    }

    /// The units `now`, the same stage's work over newer files, states that this work lacks: those a result's rows brought into being.
    #[must_use]
    pub fn born(&self, now: &Work) -> Vec<UnitKey> {
        todo!()
    }

    /// Reaches each unit, beside the nodes it reads, by those it read in `was`, the same stage's work over the table an edit began from, so a row reaches a unit that read its node in either table, and a unit that lost a node hears why.
    pub(crate) fn read_before(&mut self, was: &Work) {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use fair_base::{Digest, PartKey};

    use super::{DesignRead, ReadDigest, inputs};

    /// A unit's inputs are digested from the text a saved carry record's digest was taken of, so no saved unit goes stale.
    #[test]
    fn inputs_keep_their_bytes() {
        todo!()
    }
}
