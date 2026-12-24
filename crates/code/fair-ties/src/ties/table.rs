use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::iter::Peekable;

use fair_base::{Cell, NodeKey, ShortHash, Unreadable, Word as _, closest};

use crate::declared::{Absent, Fallen, TiedParts};
use crate::follow::{MovedRow, Moves};
use crate::resolve::{Resolver, folds_of, is_settled_by_sibling, retains_test_stamp, shows_carry};
use crate::tie::{Link, Row, Stamp, Tie, TieKey, TieRows};
use crate::ties::{TiesTable, node_range};

/// The delta from one ties table to another: the rows added, removed, and restamped.
///
/// Its `Display` text lists each removed row after `-`, then each added or restamped row after `+`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TiesEdit {
    added: BTreeMap<TieKey, Row>,
    removed: BTreeMap<TieKey, Row>,
    stamped: BTreeMap<TieKey, Row>,
    written_by_page: BTreeMap<NodeKey, BTreeSet<TieKey>>,
}

impl TiesEdit {
    /// Returns an edit that changes nothing.
    #[must_use]
    pub const fn new() -> TiesEdit {
        TiesEdit {
            added: BTreeMap::new(),
            removed: BTreeMap::new(),
            stamped: BTreeMap::new(),
            written_by_page: BTreeMap::new(),
        }
    }

    /// Returns the edit that turns `prior` into `after`.
    ///
    /// A new key, or a key whose tie changed recorder or reason, is added. A key with an identical tie and a different stamp is restamped.
    #[must_use]
    pub fn between(prior: &TiesTable, after: &TiesTable) -> TiesEdit {
        let mut edit = TiesEdit::new();
        for (key, row) in &after.entries {
            match prior.entries.get(key) {
                Some(old) if old.tie == row.tie => {
                    if old.stamp != row.stamp {
                        edit.write_stamped(key.clone(), row.clone());
                    }
                }
                _ => edit.write_added(key.clone(), row.clone()),
            }
        }
        for (key, old) in &prior.entries {
            if !after.entries.contains_key(key) {
                edit.removed.insert(key.clone(), old.clone());
            }
        }
        edit
    }

    /// Returns whether the edit adds, removes, and restamps no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.stamped.is_empty()
    }

    /// Returns the ties the edit removes.
    pub fn removed(&self) -> impl Iterator<Item = &Tie> {
        self.removed.values().map(|row| &row.tie)
    }

    /// Returns the ties the edit adds. Excludes restamped rows.
    pub fn written(&self) -> impl Iterator<Item = &Tie> {
        self.added.values().map(|row| &row.tie)
    }

    /// Returns removed ties, then added ties. Excludes restamped rows.
    pub fn rows(&self) -> impl Iterator<Item = &Tie> {
        self.removed().chain(self.written())
    }

    /// Returns the nodes of added and removed rows. Excludes restamped rows.
    #[must_use]
    pub fn nodes(&self) -> BTreeSet<NodeKey> {
        (self.added.values().chain(self.removed.values()))
            .filter_map(|row| row.tie.node())
            .collect()
    }

    /// Returns the subset of added, removed, and restamped rows whose ties satisfy `keep`.
    #[must_use]
    pub fn within(&self, keep: impl Fn(&Tie) -> bool) -> TiesEdit {
        self.kept(|_, row| keep(&row.tie))
    }

    pub(crate) fn within_keys(&self, keys: &BTreeSet<TieKey>) -> TiesEdit {
        self.kept(|key, _| keys.contains(key))
    }

    fn kept(&self, keep: impl Fn(&TieKey, &Row) -> bool) -> TiesEdit {
        let mut edit = TiesEdit::new();
        for (key, row) in &self.added {
            if keep(key, row) {
                edit.write_added(key.clone(), row.clone());
            }
        }
        for (key, row) in &self.stamped {
            if keep(key, row) {
                edit.write_stamped(key.clone(), row.clone());
            }
        }
        edit.removed = (self.removed.iter())
            .filter(|(key, row)| keep(key, row))
            .map(|(key, row)| (key.clone(), row.clone()))
            .collect();
        edit
    }

    fn write_added(&mut self, key: TieKey, row: Row) {
        self.index_page(&key, &row.tie);
        self.added.insert(key, row);
    }

    fn write_stamped(&mut self, key: TieKey, row: Row) {
        self.stamped.insert(key, row);
    }

    fn index_page(&mut self, key: &TieKey, tie: &Tie) {
        if let Some((page, _)) = tie.page_heading() {
            (self.written_by_page.entry(page).or_default()).insert(key.clone());
        }
    }

    fn unindex_page(&mut self, key: &TieKey, tie: &Tie) {
        if let Some((page, _)) = tie.page_heading()
            && let Some(keys) = self.written_by_page.get_mut(&page)
        {
            keys.remove(key);
            if keys.is_empty() {
                self.written_by_page.remove(&page);
            }
        }
    }

    fn overrides(&self, key: &TieKey) -> bool {
        self.removed.contains_key(key)
            || self.added.contains_key(key)
            || self.stamped.contains_key(key)
    }

    pub(crate) fn written_row(&self, key: &TieKey) -> Option<&Row> {
        self.added.get(key).or_else(|| self.stamped.get(key))
    }

    // A key lands in exactly one of `added`, `stamped` and `removed`, or in none when the base row stands.
    fn settle(&mut self, base: &TiesTable, key: TieKey, next: Option<Row>) {
        if let Some(row) = (self.added.remove(&key)).or_else(|| self.stamped.remove(&key)) {
            self.unindex_page(&key, &row.tie);
        }
        self.removed.remove(&key);
        let prior = base.entries.get(&key);
        match (prior, next) {
            (None, None) => {}
            (Some(old), None) => {
                self.removed.insert(key, old.unlined());
            }
            (Some(old), Some(row)) if old.tie == row.tie => {
                if old.stamp != row.stamp {
                    self.write_stamped(key, row);
                }
            }
            (_, Some(row)) => self.write_added(key, row),
        }
    }
}

impl fmt::Display for TiesEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for row in self.removed.values() {
            writeln!(f, "-{}", row.word())?;
        }
        for row in self.added.values().chain(self.stamped.values()) {
            writeln!(f, "+{}", row.word())?;
        }
        Ok(())
    }
}

/// An edit of the ties table of one revision, built one change at a time.
///
/// [`TiesEditing::table`] returns the result.
pub struct TiesEditing<'a> {
    revision: TiedParts<'a>,
    edit: TiesEdit,
    resolver: Resolver<'a>,
}

impl<'a> TiesEditing<'a> {
    /// The rule by which a page row follows a changed heading, worded for messages.
    pub const HEADING_FOLLOW_RULE: &'static str = crate::follow::HEADING_FOLLOW_RULE;

    /// Starts an edit over the table of `revision`.
    #[must_use]
    pub fn over(revision: TiedParts<'a>) -> TiesEditing<'a> {
        TiesEditing {
            revision,
            edit: TiesEdit::new(),
            resolver: Resolver::new(revision),
        }
    }

    /// Adds `tie` when its target resolves in the revision.
    ///
    /// The inner `Err` reports why the node or target is missing or unreadable, leaving the table unchanged. Replacing a row with the same link keeps its stamp when its role is stamped.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn tie(&mut self, tie: Tie) -> Result<Result<(), Fallen>, Unreadable> {
        if let Err(why) = self.resolver.resolve_stands(&tie)? {
            return Ok(Err(why));
        }
        self.put_preserving_stamp(tie);
        Ok(Ok(()))
    }

    /// Adds `tie` as [`TiesEditing::tie`] does, except that a code or verifying row need not resolve to code yet.
    ///
    /// Such a row needs only a node in the design and a deliverable with a place. Any other tie behaves like [`TiesEditing::tie`].
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file. The inner `Err` reports why the node or deliverable is missing, or for other roles why the target is missing or unreadable.
    pub fn tie_ahead(&mut self, tie: Tie) -> Result<Result<(), Fallen>, Unreadable> {
        let role = tie.role();
        let ahead = role.code_role().is_some() || role.verifies();
        let (Some(node), Some(file), true) = (tie.node(), tie.file(), ahead) else {
            return self.tie(tie);
        };
        let parts = self.revision;
        if !parts.nodes().contains_key(&node) {
            return Ok(Err(Fallen::new(Absent::Node { key: node })));
        }
        let deliverable = file.deliverable;
        let placed = self.resolver.has_dir(deliverable)
            || (role.verifies() && parts.folder(deliverable).is_some());
        if !placed {
            return Ok(Err(parts.lacking(deliverable)));
        }
        self.put_preserving_stamp(tie);
        Ok(Ok(()))
    }

    /// Removes the row that holds the same code or place as `tie`, whatever recorded it and why, and returns whether a row was removed.
    pub fn untie(&mut self, tie: &Tie) -> bool {
        let key = tie.key();
        let held = self
            .current(&key)
            .is_some_and(|row| row.tie.holds_alike(tie));
        if held {
            self.settle(key, None);
        }
        held
    }

    /// Applies `moves`, so each moved row stands on its new code.
    ///
    /// A move applies only when its old row still stands with the same tie (ignoring stamp) and its new place resolves. A move is dropped when an unmoving row holds its destination. Dropping a move also drops any move waiting for its vacated key. Cyclic swaps succeed because destinations being vacated are not treated as blocked. A moved row keeps its stamp if its role takes one.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn move_rows(&mut self, moves: &Moves) -> Result<(), Unreadable> {
        let mut eligible: Vec<(TieKey, &MovedRow)> = Vec::new();
        for pair in moves.moved() {
            let was = pair.was.key();
            let stands = self.current(&was).is_some_and(|row| row.tie == pair.was);
            if stands && self.resolver.resolve_stands(&pair.now)?.is_ok() {
                eligible.push((was, pair));
            }
        }
        let accepted = self.unblocked(&eligible);
        let mut placed: Vec<(TieKey, Row)> = Vec::new();
        for (was, pair) in eligible {
            if !accepted.contains(&was) {
                continue;
            }
            if let Some(orig) = self.current(&was) {
                let row = Row {
                    tie: pair.now.clone(),
                    stamp: effective_stamp(&pair.now, orig.stamp),
                    line: None,
                };
                placed.push((pair.now.key(), row));
            }
        }
        // Remove all accepted sources before inserting destinations so swaps never clobber a moving row.
        for was in accepted {
            self.settle(was, None);
        }
        for (key, row) in placed {
            self.settle(key, Some(row));
        }
        Ok(())
    }

    fn unblocked(&self, eligible: &[(TieKey, &MovedRow)]) -> BTreeSet<TieKey> {
        let mut alive: BTreeMap<TieKey, TieKey> = (eligible.iter())
            .map(|(was, pair)| (was.clone(), pair.now.key()))
            .collect();
        let mut into: BTreeMap<TieKey, Vec<TieKey>> = BTreeMap::new();
        for (was, now) in &alive {
            into.entry(now.clone()).or_default().push(was.clone());
        }
        let blocked = |alive: &BTreeMap<TieKey, TieKey>, now: &TieKey| {
            self.current(now).is_some() && !alive.contains_key(now)
        };
        let mut drop: Vec<TieKey> = (alive.iter())
            .filter(|(_, now)| blocked(&alive, now))
            .map(|(was, _)| was.clone())
            .collect();
        // A dropped move leaves its old row standing, which blocks any move waiting for that key.
        while let Some(was) = drop.pop() {
            if alive.remove(&was).is_none() {
                continue;
            }
            for waiting in into.get(&was).into_iter().flatten() {
                if alive.contains_key(waiting) && blocked(&alive, &was) {
                    drop.push(waiting.clone());
                }
            }
        }
        alive.into_keys().collect()
    }

    /// Moves the node half of each stamp that is current but for nodes that say what they said, and returns whether any moved.
    ///
    /// `was` gives the fingerprint each such node had. A stamp moves when it holds the fold its node has with those fingerprints in place of the present ones. Its code half stays, so code that changed still shows. A stamp that lagged before, and one whose fold takes in any other change, stay as they are.
    pub fn restamp_same(&mut self, was: &BTreeMap<NodeKey, ShortHash>) -> bool {
        if was.is_empty() {
            return false;
        }
        let rows: Vec<(NodeKey, TieKey, Row)> = (self.editing_entries())
            .filter_map(|(key, row)| {
                let node = row.tie.node().filter(|_| row.tie.is_stamped())?;
                Some((node, key.clone(), row.clone()))
            })
            .collect();
        let tied: BTreeSet<NodeKey> = rows.iter().map(|(node, ..)| *node).collect();
        let mut nodes = self.revision.nodes().clone();
        for (node, fingerprint) in was {
            if let Some(node) = nodes.get_mut(node) {
                node.fingerprint = *fingerprint;
            }
        }
        let (before, now) = (
            folds_of(&nodes, &tied),
            folds_of(self.revision.nodes(), &tied),
        );
        let mut moved = false;
        for (node, key, row) in rows {
            let (Some(before), Some(now), Some(stamp)) =
                (before.get(&node), now.get(&node), row.stamp)
            else {
                continue;
            };
            if stamp.node() == *before && before != now {
                let stamp = Some(Stamp::new(*now, stamp.item()));
                self.settle(
                    key,
                    Some(Row {
                        stamp,
                        line: None,
                        tie: row.tie,
                    }),
                );
                moved = true;
            }
        }
        moved
    }

    /// Brings the stamps of carrying and testing rows up to date, and returns whether any changed.
    ///
    /// A node's rows restamp when every standing row is unstamped, matches the node's fold, or is a test row settled by a current sibling. They also restamp when `agreed` holds that fold, or when carrying code changed since it was stamped. A previously stamped test row whose code changed keeps its stamp.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn restamp(&mut self, agreed: &BTreeMap<NodeKey, ShortHash>) -> Result<bool, Unreadable> {
        let stamped_rows: Vec<(NodeKey, TieKey, Row)> = (self.editing_entries())
            .filter_map(|(key, row)| {
                let node = row.tie.node().filter(|_| row.tie.is_stamped())?;
                Some((node, key.clone(), row.clone()))
            })
            .collect();
        let mut by_node: BTreeMap<NodeKey, Vec<(TieKey, Row, ShortHash)>> = BTreeMap::new();
        for (node, key, row) in stamped_rows {
            let hashed = by_node.entry(node).or_default();
            // Record `node` in `by_node` even for fallen rows so `tied` stops ancestor folds; only standing rows enter `hashed`.
            if let Some(hash) = self.resolver.code_hash(&row.tie)? {
                hashed.push((key, row, hash));
            }
        }
        let tied: BTreeSet<NodeKey> = by_node.keys().copied().collect();
        let folds = folds_of(self.revision.nodes(), &tied);
        let mut restamped: Vec<(TieKey, Row)> = Vec::new();
        for (node, hashed) in by_node {
            let Some(&fold) = folds.get(&node) else {
                continue;
            };
            let has_current = (hashed.iter())
                .any(|(_, row, _)| row.stamp.is_some_and(|stamp| stamp.node() == fold));
            let settled = (hashed.iter()).all(|(_, row, _)| {
                row.stamp.is_none_or(|stamp| stamp.node() == fold)
                    || is_settled_by_sibling(row.tie.role(), || has_current)
            });
            let shown_moved =
                (hashed.iter()).any(|(_, row, hash)| shows_carry(row.tie.role(), row.stamp, *hash));
            if !(settled || agreed.get(&node) == Some(&fold) || shown_moved) {
                continue;
            }
            for (key, row, hash) in hashed {
                if retains_test_stamp(row.tie.role(), row.stamp, hash) {
                    continue;
                }
                let stamp = Stamp::new(fold, hash);
                if row.stamp != Some(stamp) {
                    restamped.push((
                        key,
                        Row {
                            tie: row.tie,
                            stamp: Some(stamp),
                            line: None,
                        },
                    ));
                }
            }
        }
        let changed = !restamped.is_empty();
        for (key, row) in restamped {
            self.settle(key, Some(row));
        }
        Ok(changed)
    }

    /// Sets the page rows of `page` to exactly `pages`, and returns whether any row changed.
    ///
    /// Rows not in `pages` are removed and missing rows are added. When `headings` lists the headings currently written, any resulting row whose heading is absent moves to a free heading that matches it by closest edit distance within one third of the longer heading, or by prefix when no close match exists. A move applies only when both the absent heading and the target free heading match each other uniquely.
    pub fn place_pages(
        &mut self,
        page: NodeKey,
        pages: &[(NodeKey, Cell)],
        headings: Option<&[Cell]>,
    ) -> bool {
        let before: BTreeMap<TieKey, Row> = (self.page_rows(page))
            .map(|(key, row)| (key.clone(), row.clone()))
            .collect();
        let wanted: BTreeSet<(NodeKey, &Cell)> = pages
            .iter()
            .map(|(node, heading)| (*node, heading))
            .collect();
        let mut kept: BTreeMap<TieKey, Row> = BTreeMap::new();
        let mut dropped: Vec<TieKey> = Vec::new();
        for (key, row) in &before {
            let held = (row.tie.node().zip(row.tie.page_heading()))
                .is_some_and(|(node, (_, heading))| wanted.contains(&(node, heading)));
            if held {
                kept.insert(key.clone(), row.clone());
            } else {
                dropped.push(key.clone());
            }
        }
        let held_pairs: BTreeSet<(NodeKey, Cell)> = (kept.values())
            .filter_map(|row| Some((row.tie.node()?, row.tie.page_heading()?.1.clone())))
            .collect();
        for (node, heading) in &wanted {
            if !held_pairs.contains(&(*node, (*heading).clone())) {
                let tie = Tie::page(*node, page, (*heading).clone());
                let key = tie.key();
                kept.insert(
                    key,
                    Row {
                        tie,
                        stamp: None,
                        line: None,
                    },
                );
            }
        }
        if let Some(current) = headings {
            dropped.extend(follow_headings(&mut kept, page, current));
        }
        let changed = kept != before;
        for key in dropped {
            self.settle(key, None);
        }
        for (key, row) in kept {
            self.settle(key, Some(row));
        }
        changed
    }

    /// Returns the edited table, or `None` when the edit changes nothing.
    #[must_use]
    pub fn table(&self) -> Option<TiesTable> {
        if self.edit.is_empty() {
            return None;
        }
        let entries = (self.editing_entries())
            .map(|(key, row)| (key.clone(), row.clone()))
            .collect();
        Some(TiesTable::of_rows(entries, self.base().unread().to_vec()))
    }

    fn base(&self) -> &'a TiesTable {
        self.revision.table()
    }

    fn current(&self, key: &TieKey) -> Option<&Row> {
        if self.edit.removed.contains_key(key) {
            return None;
        }
        (self.edit.written_row(key)).or_else(|| self.base().entries.get(key))
    }

    fn settle(&mut self, key: TieKey, next: Option<Row>) {
        let base = self.base();
        self.edit.settle(base, key, next);
    }

    fn put_preserving_stamp(&mut self, tie: Tie) {
        let key = tie.key();
        let kept = (self.current(&key))
            .filter(|row| row.tie.holds_alike(&tie))
            .and_then(|row| row.stamp);
        let row = Row {
            stamp: effective_stamp(&tie, kept),
            tie,
            line: None,
        };
        self.settle(key, Some(row));
    }

    fn editing_entries(&self) -> impl Iterator<Item = (&TieKey, &Row)> {
        let edit = &self.edit;
        let standing = (self.base().entries.iter()).filter(move |(key, _)| !edit.overrides(key));
        MergeByKey::new(
            standing,
            MergeByKey::new(edit.added.iter(), edit.stamped.iter()),
        )
    }

    fn editing_rows(&self) -> impl Iterator<Item = &Row> {
        self.editing_entries().map(|(_, row)| row)
    }

    fn node_rows(&self, node: NodeKey) -> impl Iterator<Item = &Row> {
        let edit = &self.edit;
        let standing =
            node_range(&self.base().entries, node).filter(move |(key, _)| !edit.overrides(key));
        let added = node_range(&edit.added, node);
        let stamped = node_range(&edit.stamped, node);
        MergeByKey::new(standing, MergeByKey::new(added, stamped)).map(|(_, row)| row)
    }

    fn page_rows(&self, page: NodeKey) -> impl Iterator<Item = (&TieKey, &Row)> {
        let base = self.base();
        let edit = &self.edit;
        let standing = (base.by_page.get(&page).into_iter().flatten())
            .filter(move |key| !edit.overrides(key))
            .filter_map(move |key| Some((key, base.entries.get(key)?)));
        let written = (edit.written_by_page.get(&page).into_iter().flatten())
            .filter_map(move |key| Some((key, edit.written_row(key)?)));
        MergeByKey::new(standing, written)
    }
}

struct MergeByKey<A, B>
where
    A: Iterator,
    B: Iterator<Item = A::Item>,
{
    left: Peekable<A>,
    right: Peekable<B>,
}

impl<A, B> MergeByKey<A, B>
where
    A: Iterator,
    B: Iterator<Item = A::Item>,
{
    fn new(left: A, right: B) -> MergeByKey<A, B> {
        MergeByKey {
            left: left.peekable(),
            right: right.peekable(),
        }
    }
}

impl<'a, A, B> Iterator for MergeByKey<A, B>
where
    A: Iterator<Item = (&'a TieKey, &'a Row)>,
    B: Iterator<Item = (&'a TieKey, &'a Row)>,
{
    type Item = (&'a TieKey, &'a Row);

    fn next(&mut self) -> Option<Self::Item> {
        // Callers pass disjoint sorted iterators, so each key is yielded once in order.
        match (self.left.peek(), self.right.peek()) {
            (Some((l, _)), Some((r, _))) if l <= r => self.left.next(),
            (_, Some(_)) => self.right.next(),
            (Some(_), None) => self.left.next(),
            (None, None) => None,
        }
    }
}

impl TieRows for TiesEditing<'_> {
    fn rows(&self) -> impl Iterator<Item = &Tie> {
        self.editing_rows().map(|row| &row.tie)
    }

    fn of_node(&self, node: NodeKey) -> impl Iterator<Item = (&Tie, &Link)> {
        (self.node_rows(node)).filter_map(move |row| {
            let (key, link) = row.tie.node_link()?;
            (key == node).then_some((&row.tie, link))
        })
    }

    fn pages_of(&self, page: NodeKey) -> impl Iterator<Item = (NodeKey, &Cell)> {
        (self.page_rows(page)).filter_map(move |(_, row)| {
            let (at, heading) = row.tie.page_heading()?;
            (at == page).then_some((row.tie.node()?, heading))
        })
    }
}

fn effective_stamp(tie: &Tie, stamp: Option<Stamp>) -> Option<Stamp> {
    stamp.filter(|_| tie.is_stamped())
}

fn follow_headings(
    rows: &mut BTreeMap<TieKey, Row>,
    page: NodeKey,
    current: &[Cell],
) -> Vec<TieKey> {
    let written: BTreeSet<&Cell> = current.iter().collect();
    let held: BTreeSet<Cell> = (rows.values())
        .filter_map(|row| row.tie.page_heading())
        .filter(|(at, _)| *at == page)
        .map(|(_, heading)| heading.clone())
        .collect();
    let avail: Vec<&Cell> = current.iter().filter(|h| !held.contains(*h)).collect();
    let missing: Vec<&Cell> = held.iter().filter(|h| !written.contains(*h)).collect();
    if missing.is_empty() || avail.is_empty() {
        return Vec::new();
    }
    let matches: BTreeMap<&Cell, Vec<usize>> = (missing.iter())
        .map(|heading| (*heading, matching_heading_indices(heading, &avail)))
        .collect();
    let mut claims: BTreeMap<usize, usize> = BTreeMap::new();
    for found in matches.values() {
        for idx in found {
            *claims.entry(*idx).or_default() += 1;
        }
    }
    let replacement = |heading: &Cell| -> Option<Cell> {
        match matches.get(heading)?.as_slice() {
            [idx] if claims.get(idx) == Some(&1) => avail.get(*idx).map(|h| (*h).clone()),
            _ => None,
        }
    };
    let mut moved: Vec<(TieKey, Row)> = Vec::new();
    for (key, row) in rows.iter() {
        let Some((at, heading)) = row.tie.page_heading() else {
            continue;
        };
        if at != page || written.contains(heading) {
            continue;
        }
        let Some(to) = replacement(heading) else {
            continue;
        };
        let Some(tie) = row.tie.with_page_heading(to) else {
            continue;
        };
        moved.push((
            key.clone(),
            Row {
                tie,
                stamp: None,
                line: None,
            },
        ));
    }
    let mut left = Vec::with_capacity(moved.len());
    for (key, row) in moved {
        rows.remove(&key);
        rows.insert(row.tie.key(), row);
        left.push(key);
    }
    left
}

fn matching_heading_indices(from: &Cell, avail: &[&Cell]) -> Vec<usize> {
    let all: Vec<usize> = (0..avail.len()).collect();
    let near = closest(from.as_str(), &all, |idx| {
        avail.get(idx).map_or("", |heading| heading.as_str())
    });
    if near.is_empty() {
        prefix_heading_indices(from.as_str(), avail)
    } else {
        near
    }
}

fn prefix_heading_indices(prefix: &str, avail: &[&Cell]) -> Vec<usize> {
    (avail.iter().enumerate())
        .filter(|(_, heading)| heading.as_str().starts_with(prefix))
        .map(|(idx, _)| idx)
        .collect()
}
