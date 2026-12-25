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
        &self.stated
    }

    /// The digest of what this unit derives from at `at`, had each node of `was` the digest it gives there.
    pub(crate) fn inputs_of(
        &self,
        rows: &RowRoles,
        at: &ProjectAt<'_>,
        was: &BTreeMap<NodeKey, Digest>,
    ) -> Digest {
        let mut design = self.design.clone();
        for read in &mut design {
            if let (PartKey::Section(node), ReadDigest::Content(Some(digest))) =
                (&read.part, &mut read.read)
                && let Some(was) = was.get(node)
            {
                *digest = *was;
            }
        }
        inputs(&design, wakers(&self.stated, rows, at), self.stated.also())
    }

    /// The nodes that `was`, this unit at the revision beside it, derived from otherwise than it does at `at`: those whose content differs and those of a row that wakes it, each it derives from where it is new; none where anything else of what it derives from differs.
    pub(crate) fn rereads(
        &self,
        rows: &RowRoles,
        at: &ProjectAt<'_>,
        was: Option<(&WorkUnit, &ProjectAt<'_>)>,
    ) -> Option<BTreeSet<NodeKey>> {
        if self.stated.also() != was.map_or(&[][..], |(was, _)| was.stated.also()) {
            return None;
        }
        let reads = |unit: &WorkUnit| -> BTreeMap<PartKey, ReadDigest> {
            (unit.design.iter())
                .filter(|read| read.read != ReadDigest::Stamped)
                .map(|read| (read.part.clone(), read.read))
                .collect()
        };
        let (now, before) = (reads(self), was.map_or_default(|(was, _)| reads(was)));
        let mut nodes = BTreeSet::new();
        for part in now.keys().chain(before.keys()) {
            if now.get(part) != before.get(part) {
                let PartKey::Section(node) = part else {
                    return None;
                };
                nodes.insert(*node);
            }
        }
        let now: BTreeSet<&Tie> = wakers(&self.stated, rows, at).collect();
        let before: BTreeSet<&Tie> = (was.into_iter())
            .flat_map(|(was, was_at)| wakers(&was.stated, rows, was_at))
            .collect();
        for tie in now.symmetric_difference(&before) {
            nodes.insert(tie.node()?);
        }
        Some(nodes)
    }

    /// Whether every design part this unit reads is either carried back or unchanged in `presence`.
    #[must_use]
    pub fn reads_unchanged(
        &self,
        presence: &BTreeMap<PartKey, Presence>,
        carried_back: &BTreeSet<PartKey>,
    ) -> bool {
        (self.design.iter())
            .all(|read| carried_back.contains(&read.part) || !presence.contains_key(&read.part))
    }

    /// Whether one of its outputs, or of what only its layer's land writes, covers `path`: the one rule of whether a unit writes a path, which a person's edit, a land's facts and a removal read.
    #[must_use]
    pub fn writes(&self, path: &RepoPath) -> bool {
        self.grants(path)
            || self
                .stated
                .landed()
                .iter()
                .any(|output| output.covers(path))
    }

    /// Whether one of its outputs covers `path`: the one rule of whether its task may write a path.
    #[must_use]
    pub(crate) fn grants(&self, path: &RepoPath) -> bool {
        self.stated
            .outputs()
            .iter()
            .any(|output| output.covers(path))
    }

    /// Whether this unit writes `path` (via `outputs` or `landed`) or may edit `path` via
    /// forward-carry `extra_grants`.
    #[must_use]
    pub fn may_edit(&self, path: &RepoPath) -> bool {
        self.writes(path)
            || self
                .stated
                .extra_grants()
                .iter()
                .any(|grant| grant.covers(path))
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
        match self {
            RowUse::Reads => roles.reads.contains(&role),
            RowUse::Judges => roles.judges.contains(&role),
            RowUse::Wakes => roles.reads.contains(&role) && !roles.may_write(role),
        }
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
        self.0.nodes()
    }

    /// It holds no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether any routed row carries a role in `roles`.
    #[must_use]
    pub fn has_role(&self, roles: &BTreeSet<TieRole>) -> bool {
        self.0.rows().any(|tie| roles.contains(&tie.role()))
    }
}

/// Written as the edit of its rows writes itself: each row removed as `-` and its line, then each written as `+` and its.
impl std::fmt::Display for RoutedRows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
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
    for node in nodes {
        let list = by_node.entry(node).or_default();
        if let Err(pos) = list.binary_search(unit) {
            list.insert(pos, unit.clone());
        }
    }
}

/// The part of the tree `tree` names, each leaf at the size its unit of `units` states.
fn part_of(
    tree: &UnitTree,
    top_key: &TreeKey,
    units: &BTreeMap<UnitKey, Arc<Unit>>,
) -> Part<TreeKey> {
    match tree {
        UnitTree::Unit(key) => Part::leaf(
            TreeKey::Unit(key.clone()),
            units.get(key).map_or(1, |unit| unit.size()),
        ),
        UnitTree::Part(key, under) => Part::node(
            TreeKey::Part(key.clone()),
            under
                .iter()
                .map(|tree| part_of(tree, top_key, units))
                .collect(),
        ),
        UnitTree::Group(under) => Part::group(
            top_key.clone(),
            under
                .iter()
                .map(|tree| part_of(tree, top_key, units))
                .collect(),
        ),
    }
}

/// The record of `unit`, a unit its layer stated over the deliverable at `at`, of a layer whose units read rows of `rows`: its design reads with their digests in `at`'s design, and its inputs the one rule's digest of those reads, by key and digest, then each row of its nodes of a role that wakes its units as `at`'s table holds it, then its other lines. A row of a role the layer writes or judges is its own statement, which no output of it depends on, so it is no input.
fn record_of(unit: &Arc<Unit>, rows: &RowRoles, at: &ProjectAt<'_>) -> WorkUnit {
    let design: Vec<DesignRead> = (unit.reads().iter())
        .map(|(part, how)| DesignRead {
            part: part.clone(),
            read: match how {
                PartRead::Content => ReadDigest::Content(at.design().part(part).map(|r| r.digest)),
                PartRead::Presence => ReadDigest::Presence,
                PartRead::Stamped => ReadDigest::Stamped,
            },
        })
        .collect();
    let inputs = inputs(&design, wakers(unit, rows, at), unit.also());
    WorkUnit {
        stated: Arc::clone(unit),
        design,
        inputs,
    }
}

/// Each row of the nodes of `unit` of a role that wakes its units, as `at`'s table holds it.
fn wakers<'t>(
    unit: &Unit,
    rows: &'t RowRoles,
    at: &'t ProjectAt<'_>,
) -> impl Iterator<Item = &'t Tie> {
    let nodes: BTreeSet<NodeKey> = unit.nodes().collect();
    (nodes.into_iter())
        .flat_map(|node| at.ties().of_node(node))
        .filter(|(_, link)| RowUse::Wakes.takes(rows, link.role()))
        .map(|(tie, _)| tie)
}

/// The digest of a unit's inputs: a line of each design read but those stamps show, its part and the digest of its content where it reads its content, then each row's line as the ties table writes it, then each other line after a tab.
fn inputs<'t>(
    design: &[DesignRead],
    ties: impl Iterator<Item = &'t Tie>,
    also: &[StaleLine],
) -> Digest {
    let mut text = SavedText::new();
    for read in design
        .iter()
        .filter(|read| read.read != ReadDigest::Stamped)
    {
        text.add(&read.part);
        if let ReadDigest::Content(Some(digest)) = &read.read {
            text.fixed("\t").add(digest);
        }
        text.fixed("\n");
    }
    for tie in ties {
        text.add(tie).fixed("\n");
    }
    for line in also {
        text.fixed("\t").add(line).fixed("\n");
    }
    Digest::of_saved(&text)
}

/// Keeps `lost`, nodes `unit` reads no more, among those rows reach it by, beside each it lost earlier.
fn still_reach(
    before: &mut BTreeMap<UnitKey, BTreeSet<NodeKey>>,
    by_node: &mut BTreeMap<NodeKey, Vec<UnitKey>>,
    unit: &UnitKey,
    lost: Vec<NodeKey>,
) {
    if !lost.is_empty() {
        index_nodes(by_node, unit, lost.iter().copied());
        before.entry(unit.clone()).or_default().extend(lost);
    }
}

impl Work {
    /// The work of `stage` over `revision`, from the units its layer states, with the room one tile of the layer holds: the tree under the stage's top, and each unit's record over the revision. None where the revision's design lacks the stage's deliverable.
    ///
    /// # Errors
    /// The layer fails.
    pub fn at(revision: &Revision<'_>, stage: &Stage) -> Result<Option<Work>, PropagateError> {
        match revision.stage(stage) {
            Some(stage_at) => Ok(Some(Work::of(revision.at(), stage_at.as_ref())?)),
            None => Ok(None),
        }
    }

    /// The live stage and work of `key` over `revision`; none where the revision's design lacks the stage's deliverable or its layer is not in use.
    ///
    /// # Errors
    /// The layer fails.
    pub fn at_key(
        revision: &Revision<'_>,
        key: &StageKey,
    ) -> Result<Option<(Stage, Work)>, PropagateError> {
        match revision.stage_of(key) {
            Some(stage_at) => {
                let stage = stage_at.stage().clone();
                let work = Work::of(revision.at(), stage_at.as_ref())?;
                Ok(Some((stage, work)))
            }
            None => Ok(None),
        }
    }

    /// The work of `stage_at`, over `at`, its revision.
    pub(crate) fn of(at: &ProjectAt<'_>, stage_at: &dyn StageAt) -> Result<Work, PropagateError> {
        let stage = stage_at.stage();
        let facts = stage_at.layer().facts();
        let (tree, units) = (stage_at.units()).map_err(|error| {
            PropagateError(crate::PropagateFailed::Layer(
                stage.layer.name().clone(),
                error,
            ))
        })?;
        let top_key = TreeKey::Top(stage.key());
        let top = Part::node(
            top_key.clone(),
            tree.iter()
                .map(|tree| part_of(tree, &top_key, units))
                .collect(),
        );
        let mut by_node = BTreeMap::new();
        let units: BTreeMap<UnitKey, WorkUnit> = (units.iter())
            .map(|(key, unit)| {
                index_nodes(&mut by_node, key, unit.nodes());
                (key.clone(), record_of(unit, &facts.rows, at))
            })
            .collect();
        Ok(Work {
            tree: top,
            units,
            room: facts.room,
            deliverable: stage.deliverable,
            rows: facts.rows.clone(),
            before: BTreeMap::new(),
            by_node,
        })
    }

    /// The tree, each leaf at the size its unit states.
    #[must_use]
    pub fn tree(&self) -> &Part<TreeKey> {
        &self.tree
    }

    /// The size one tile holds.
    #[must_use]
    pub fn room(&self) -> usize {
        self.room
    }

    /// Each leaf by key.
    #[must_use]
    pub fn units(&self) -> &BTreeMap<UnitKey, WorkUnit> {
        &self.units
    }

    /// The roles of the rows its units read, it writes and it judges, its layer's.
    #[must_use]
    pub fn rows(&self) -> &RowRoles {
        &self.rows
    }

    /// The digest of what `unit` derives from; it is stale when the carry record holds another.
    #[must_use]
    pub fn inputs(&self, unit: &UnitKey) -> Option<Digest> {
        self.units.get(unit).map(|unit| unit.inputs)
    }

    /// What belongs to `units`, a task's of this work.
    #[must_use]
    pub fn paths_of(&self, units: &[UnitKey]) -> UnitPaths<'_, OfUnits> {
        UnitPaths::of_units(
            units
                .iter()
                .filter_map(|unit| self.units.get(unit))
                .map(WorkUnit::stated),
        )
    }

    /// Whether it proves `unit` gone: it lists no such unit.
    #[must_use]
    pub(crate) fn proves_gone(&self, unit: &UnitKey) -> bool {
        !self.units.contains_key(unit)
    }

    /// The nodes `unit` reads.
    pub fn nodes_of(&self, unit: &UnitKey) -> impl Iterator<Item = NodeKey> {
        (self.units.get(unit).into_iter()).flat_map(|unit| unit.stated.nodes())
    }

    /// The nodes rows reach `unit` by: those it reads, and those it read in the table an edit began from.
    fn reached(&self, unit: &UnitKey) -> impl Iterator<Item = NodeKey> {
        (self.nodes_of(unit)).chain(self.before.get(unit).into_iter().flatten().copied())
    }

    /// Whether the work takes `tie` by `by`: its layer takes the row's role for that use, and a row it judges is one it judges over its deliverable.
    fn takes(&self, by: RowUse, tie: &Tie) -> bool {
        match by {
            RowUse::Judges => self.rows.judges_over(self.deliverable, tie),
            RowUse::Reads | RowUse::Wakes => by.takes(&self.rows, tie.role()),
        }
    }

    /// The sorted units of this work that reach `node` (by reading it now or before the edit).
    #[must_use]
    pub fn units_reaching(&self, node: NodeKey) -> &[UnitKey] {
        self.by_node.get(&node).map_or(&[], Vec::as_slice)
    }

    /// Whether the work takes `tie` by `by`: its layer takes the row's role for that use, and a row it judges is one it judges over its deliverable.
    #[must_use]
    pub fn takes_row(&self, by: RowUse, tie: &Tie) -> bool {
        self.takes(by, tie)
    }

    /// The units of this work reached by any row of `rows` under `by`, computed in one pass over `rows`.
    #[must_use]
    pub fn units_reached(&self, rows: &TiesEdit, by: RowUse) -> BTreeSet<UnitKey> {
        let mut units = BTreeSet::new();
        for tie in rows.rows() {
            if !self.takes(by, tie) {
                continue;
            }
            if let Some(node) = tie.node() {
                units.extend(self.units_reaching(node).iter().cloned());
            }
        }
        units
    }

    /// The rows of `rows` that reach any of `units` by `by`, as [`Work::reaches`] says.
    #[must_use]
    pub fn rows_of(&self, units: &[UnitKey], rows: &TiesEdit, by: RowUse) -> RoutedRows {
        if rows.is_empty() || units.is_empty() {
            return RoutedRows::default();
        }
        let nodes: BTreeSet<NodeKey> = (units.iter()).flat_map(|unit| self.reached(unit)).collect();
        #[expect(
            clippy::disallowed_methods,
            reason = "the one rule rows reach units by picks an edit's rows by node and use"
        )]
        let routed = rows.within(|tie| {
            self.takes(by, tie) && tie.node().is_some_and(|node| nodes.contains(&node))
        });
        RoutedRows(routed)
    }

    /// The design parts read by `units` that changed in `presence` (excluding `carried_back`): a part read for presence only counts as changed when added, while a part read for content counts whenever present in `presence` (including removal).
    #[must_use]
    pub fn changed_design_parts(
        &self,
        units: &[UnitKey],
        presence: &BTreeMap<PartKey, Presence>,
        carried_back: &BTreeSet<PartKey>,
    ) -> BTreeSet<PartKey> {
        let mut changed = BTreeSet::new();
        for read in units
            .iter()
            .filter_map(|key| self.units.get(key))
            .flat_map(|unit| &unit.design)
        {
            let same = match (presence.get(&read.part), read.read) {
                (None, _) => true,
                (Some(presence), ReadDigest::Presence) => !presence.is_added(),
                (Some(_), ReadDigest::Content(_) | ReadDigest::Stamped) => false,
            };
            if !same && !carried_back.contains(&read.part) {
                changed.insert(read.part.clone());
            }
        }
        changed
    }

    /// Whether `now`, the same stage's work over newer files, states a unit this work lacks or changes any existing unit's inputs or design reads.
    #[must_use]
    pub fn has_changes(&self, now: &Work) -> bool {
        !self.born(now).is_empty()
            || self.units.len() != now.units.len()
            || (now.units.iter()).any(|(key, read)| {
                self.units
                    .get(key)
                    .is_some_and(|was| was.inputs != read.inputs || was.design != read.design)
            })
    }

    /// Each existing unit that reads in `now` a part in `changed` it did not read in this work, with those newly-read parts.
    #[must_use]
    pub fn gained_parts(
        &self,
        now: &Work,
        changed: &BTreeSet<PartKey>,
    ) -> Vec<(UnitKey, Vec<PartKey>)> {
        let mut gained = Vec::new();
        for (key, read) in &now.units {
            let Some(was) = self.units.get(key) else {
                continue;
            };
            let had: BTreeSet<&PartKey> = was.design.iter().map(|read| &read.part).collect();
            let parts: Vec<PartKey> = (read.design.iter())
                .map(|read| &read.part)
                .filter(|part| !had.contains(part) && changed.contains(*part))
                .cloned()
                .collect();
            if !parts.is_empty() {
                gained.push((key.clone(), parts));
            }
        }
        gained
    }

    /// Moves what each unit reads, its tree and its inputs to what `now`, the same stage's work over newer files, says, and takes each unit `now` states that it lacks; the nodes rows reach it by from the edit's start stay.
    pub fn reread(&mut self, now: &Work) {
        self.tree = now.tree.clone();
        self.units.retain(|key, _| now.units.contains_key(key));
        self.before.retain(|key, _| now.units.contains_key(key));
        self.by_node.retain(|_, keys| {
            keys.retain(|key| now.units.contains_key(key));
            !keys.is_empty()
        });
        for (key, read) in &now.units {
            if let Some(unit) = self.units.get_mut(key) {
                let next_nodes: BTreeSet<NodeKey> = read.stated.nodes().collect();
                let dropped: Vec<NodeKey> = unit
                    .stated
                    .nodes()
                    .filter(|node| !next_nodes.contains(node))
                    .collect();
                still_reach(&mut self.before, &mut self.by_node, key, dropped);
                unit.stated = Arc::clone(&read.stated);
                unit.inputs = read.inputs;
                unit.design.clone_from(&read.design);
                index_nodes(&mut self.by_node, key, next_nodes);
            } else {
                index_nodes(&mut self.by_node, key, read.stated.nodes());
                self.units.insert(key.clone(), read.clone());
            }
        }
    }

    /// The units `now`, the same stage's work over newer files, states that this work lacks: those a result's rows brought into being.
    #[must_use]
    pub fn born(&self, now: &Work) -> Vec<UnitKey> {
        (now.units.keys())
            .filter(|key| !self.units.contains_key(*key))
            .cloned()
            .collect()
    }

    /// Reaches each unit, beside the nodes it reads, by those it read in `was`, the same stage's work over the table an edit began from, so a row reaches a unit that read its node in either table, and a unit that lost a node hears why.
    pub(crate) fn read_before(&mut self, was: &Work) {
        for key in self.units.keys() {
            let now: BTreeSet<NodeKey> = self.nodes_of(key).collect();
            let lost: Vec<NodeKey> = (was.nodes_of(key))
                .filter(|node| !now.contains(node))
                .collect();
            still_reach(&mut self.before, &mut self.by_node, key, lost);
        }
    }
}

#[cfg(test)]
mod tests {
    use fair_base::{Digest, PartKey};

    use super::{DesignRead, ReadDigest, inputs};

    /// A unit's inputs are digested from the text a saved carry record's digest was taken of, so no saved unit goes stale.
    #[test]
    fn inputs_keep_their_bytes() {
        let content = |part: &str, digest: &str| DesignRead {
            part: part.parse::<PartKey>().unwrap(),
            read: ReadDigest::Content(Some(digest.parse().unwrap())),
        };
        let presence = |part: &str| DesignRead {
            part: part.parse::<PartKey>().unwrap(),
            read: ReadDigest::Presence,
        };
        let design = [
            content("3k9m2x7q", "3c2f1bbad18642ad"),
            presence("design/jobs/"),
        ];
        // FNV-1a of "3k9m2x7q\t3c2f1bbad18642ad\ndesign/jobs/\n".
        let saved: Digest = "0cf16ed6da84722c".parse().unwrap();
        assert_eq!(inputs(&design, std::iter::empty(), &[]), saved);
    }
}
