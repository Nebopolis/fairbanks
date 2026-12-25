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
        todo!()
    }

    /// Returns the edit that turns `prior` into `after`.
    ///
    /// A new key, or a key whose tie changed recorder or reason, is added. A key with an identical tie and a different stamp is restamped.
    #[must_use]
    pub fn between(prior: &TiesTable, after: &TiesTable) -> TiesEdit {
        todo!()
    }

    /// Returns whether the edit adds, removes, and restamps no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Returns the ties the edit removes.
    pub fn removed(&self) -> impl Iterator<Item = &Tie> {
        todo!()
    }

    /// Returns the ties the edit adds. Excludes restamped rows.
    pub fn written(&self) -> impl Iterator<Item = &Tie> {
        todo!()
    }

    /// Returns removed ties, then added ties. Excludes restamped rows.
    pub fn rows(&self) -> impl Iterator<Item = &Tie> {
        todo!()
    }

    /// Returns the nodes of added and removed rows. Excludes restamped rows.
    #[must_use]
    pub fn nodes(&self) -> BTreeSet<NodeKey> {
        todo!()
    }

    /// Returns the subset of added, removed, and restamped rows whose ties satisfy `keep`.
    #[must_use]
    pub fn within(&self, keep: impl Fn(&Tie) -> bool) -> TiesEdit {
        todo!()
    }

    pub(crate) fn within_keys(&self, keys: &BTreeSet<TieKey>) -> TiesEdit {
        todo!()
    }

    fn kept(&self, keep: impl Fn(&TieKey, &Row) -> bool) -> TiesEdit {
        todo!()
    }

    fn write_added(&mut self, key: TieKey, row: Row) {
        todo!()
    }

    fn write_stamped(&mut self, key: TieKey, row: Row) {
        todo!()
    }

    fn index_page(&mut self, key: &TieKey, tie: &Tie) {
        todo!()
    }

    fn unindex_page(&mut self, key: &TieKey, tie: &Tie) {
        todo!()
    }

    fn overrides(&self, key: &TieKey) -> bool {
        todo!()
    }

    pub(crate) fn written_row(&self, key: &TieKey) -> Option<&Row> {
        todo!()
    }

    // A key lands in exactly one of `added`, `stamped` and `removed`, or in none when the base row stands.
    fn settle(&mut self, base: &TiesTable, key: TieKey, next: Option<Row>) {
        todo!()
    }
}

impl fmt::Display for TiesEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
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
        todo!()
    }

    /// Adds `tie` when its target resolves in the revision.
    ///
    /// The inner `Err` reports why the node or target is missing or unreadable, leaving the table unchanged. Replacing a row with the same link keeps its stamp when its role is stamped.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn tie(&mut self, tie: Tie) -> Result<Result<(), Fallen>, Unreadable> {
        todo!()
    }

    /// Adds `tie` as [`TiesEditing::tie`] does, except that a code or verifying row need not resolve to code yet.
    ///
    /// Such a row needs only a node in the design and a deliverable with a place. Any other tie behaves like [`TiesEditing::tie`].
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file. The inner `Err` reports why the node or deliverable is missing, or for other roles why the target is missing or unreadable.
    pub fn tie_ahead(&mut self, tie: Tie) -> Result<Result<(), Fallen>, Unreadable> {
        todo!()
    }

    /// Removes the row that holds the same code or place as `tie`, whatever recorded it and why, and returns whether a row was removed.
    pub fn untie(&mut self, tie: &Tie) -> bool {
        todo!()
    }

    /// Applies `moves`, so each moved row stands on its new code.
    ///
    /// A move applies only when its old row still stands with the same tie (ignoring stamp) and its new place resolves. A move is dropped when an unmoving row holds its destination. Dropping a move also drops any move waiting for its vacated key. Cyclic swaps succeed because destinations being vacated are not treated as blocked. A moved row keeps its stamp if its role takes one.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn move_rows(&mut self, moves: &Moves) -> Result<(), Unreadable> {
        todo!()
    }

    fn unblocked(&self, eligible: &[(TieKey, &MovedRow)]) -> BTreeSet<TieKey> {
        todo!()
    }

    /// Moves the node half of each stamp that is current but for nodes that say what they said, and returns whether any moved.
    ///
    /// `was` gives the fingerprint each such node had. A stamp moves when it holds the fold its node has with those fingerprints in place of the present ones. Its code half stays, so code that changed still shows. A stamp that lagged before, and one whose fold takes in any other change, stay as they are.
    pub fn restamp_same(&mut self, was: &BTreeMap<NodeKey, ShortHash>) -> bool {
        todo!()
    }

    /// Brings the stamps of carrying and testing rows up to date, and returns whether any changed.
    ///
    /// A node's rows restamp when every standing row is unstamped, matches the node's fold, or is a test row settled by a current sibling. They also restamp when `agreed` holds that fold, or when carrying code changed since it was stamped. A previously stamped test row whose code changed keeps its stamp.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn restamp(&mut self, agreed: &BTreeMap<NodeKey, ShortHash>) -> Result<bool, Unreadable> {
        todo!()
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
        todo!()
    }

    /// Returns the edited table, or `None` when the edit changes nothing.
    #[must_use]
    pub fn table(&self) -> Option<TiesTable> {
        todo!()
    }

    fn base(&self) -> &'a TiesTable {
        todo!()
    }

    fn current(&self, key: &TieKey) -> Option<&Row> {
        todo!()
    }

    fn settle(&mut self, key: TieKey, next: Option<Row>) {
        todo!()
    }

    fn put_preserving_stamp(&mut self, tie: Tie) {
        todo!()
    }

    fn editing_entries(&self) -> impl Iterator<Item = (&TieKey, &Row)> {
        todo!()
    }

    fn editing_rows(&self) -> impl Iterator<Item = &Row> {
        todo!()
    }

    fn node_rows(&self, node: NodeKey) -> impl Iterator<Item = &Row> {
        todo!()
    }

    fn page_rows(&self, page: NodeKey) -> impl Iterator<Item = (&TieKey, &Row)> {
        todo!()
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
        todo!()
    }
}

impl<'a, A, B> Iterator for MergeByKey<A, B>
where
    A: Iterator<Item = (&'a TieKey, &'a Row)>,
    B: Iterator<Item = (&'a TieKey, &'a Row)>,
{
    type Item = (&'a TieKey, &'a Row);

    fn next(&mut self) -> Option<Self::Item> {
        todo!()
    }
}

impl TieRows for TiesEditing<'_> {
    fn rows(&self) -> impl Iterator<Item = &Tie> {
        todo!()
    }

    fn of_node(&self, node: NodeKey) -> impl Iterator<Item = (&Tie, &Link)> {
        todo!()
    }

    fn pages_of(&self, page: NodeKey) -> impl Iterator<Item = (NodeKey, &Cell)> {
        todo!()
    }
}

fn effective_stamp(tie: &Tie, stamp: Option<Stamp>) -> Option<Stamp> {
    todo!()
}

fn follow_headings(
    rows: &mut BTreeMap<TieKey, Row>,
    page: NodeKey,
    current: &[Cell],
) -> Vec<TieKey> {
    todo!()
}

fn matching_heading_indices(from: &Cell, avail: &[&Cell]) -> Vec<usize> {
    todo!()
}

fn prefix_heading_indices(prefix: &str, avail: &[&Cell]) -> Vec<usize> {
    todo!()
}
