use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::num::NonZeroU32;
use std::sync::OnceLock;

use fair_base::{
    Cell, DesignFile, Fails as _, InDeliverable, Located, NodeKey, OwnWords as _, RepoPath,
    ShortHash, StatedAt, StatedFinding, StatedSubject, TiedNode, Unreadable, Word as _,
};
use fair_code::{CodeFiles, ItemKey, ItemName, ReadFile, ReadItem, Symbol};

use crate::at::{CodeAt, CodeDeliverable, DeliverableDirs, FileAt};
use crate::codes::TiesCode;
use crate::declared::{Absent, CodeFacts, CodeFactsKind, Fallen, TiedParts};
use crate::role::{CodeRole, TieRole};
use crate::tie::{LinkShape, Stamp, Tie, TieHolder, UnreadRow};

#[derive(Clone, Debug)]
pub(crate) enum Standing {
    File(ShortHash),
    Item { hash: ShortHash, name: ItemName },
}

impl Standing {
    fn hash(&self) -> ShortHash {
        todo!()
    }

    fn item_name(&self) -> Option<&ItemName> {
        todo!()
    }
}

pub(crate) fn shows_carry(role: TieRole, stamp: Option<Stamp>, hash: ShortHash) -> bool {
    todo!()
}

pub(crate) fn retains_test_stamp(role: TieRole, stamp: Option<Stamp>, hash: ShortHash) -> bool {
    todo!()
}

pub(crate) fn is_settled_by_sibling(
    role: TieRole,
    has_current_sibling: impl FnOnce() -> bool,
) -> bool {
    todo!()
}

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    tie: Tie,
    path: Option<RepoPath>,
    stamp: Option<Stamp>,
    pub(crate) outcome: Result<Option<Standing>, Fallen>,
    fold: Option<ShortHash>,
    line: Option<NonZeroU32>,
}

impl Entry {
    pub(crate) fn new(
        tie: Tie,
        path: Option<RepoPath>,
        stamp: Option<Stamp>,
        outcome: Result<Option<Standing>, Fallen>,
        fold: Option<ShortHash>,
        line: Option<NonZeroU32>,
    ) -> Entry {
        todo!()
    }

    fn standing(&self) -> Option<&Standing> {
        todo!()
    }

    fn hash(&self) -> Option<ShortHash> {
        todo!()
    }

    fn item_name(&self) -> Option<&ItemName> {
        todo!()
    }
}

/// One tie row resolved against a revision, borrowed from its [`TiesAt`].
#[derive(Clone, Copy)]
pub struct ResolvedRow<'a> {
    entry: &'a Entry,
    ties: &'a TiesAt,
}

impl fmt::Debug for ResolvedRow<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl<'a> ResolvedRow<'a> {
    /// Returns the tie.
    #[must_use]
    pub fn tie(&self) -> &'a Tie {
        todo!()
    }

    /// Returns why the row's target is gone, or `None` when it stands.
    #[must_use]
    pub fn fallen(&self) -> Option<&'a Fallen> {
        todo!()
    }

    /// Returns the stamp saved in the table, if the row has one.
    #[must_use]
    pub fn stamp(&self) -> Option<Stamp> {
        todo!()
    }

    /// Returns the repository path of the row's file, when its deliverable resolves to one.
    ///
    /// Missing items and missing verifying files still return their path, as do standing page rows. Missing code files, missing pages, missing deliverables, and unreadable files return `None`.
    #[must_use]
    pub fn path(&self) -> Option<&'a RepoPath> {
        todo!()
    }

    /// Returns the file path, or `None` for a verifying row, a row with no file, or a row whose path did not resolve.
    #[must_use]
    pub fn code_path(&self) -> Option<&'a RepoPath> {
        todo!()
    }

    /// Returns whether the row's saved stamp differs from its node's current fold.
    ///
    /// Only a stamped row whose code resolved to a hash can lag.
    #[must_use]
    pub fn lags(&self) -> bool {
        todo!()
    }

    /// Returns whether the code in `file` differs from the code hash the row's stamp saved.
    ///
    /// Returns `false` for unstamped or fallen rows, when `file` is `None`, or when a stamped item is absent from `file`.
    #[must_use]
    pub fn shown_in(&self, file: Option<&ReadFile>) -> bool {
        todo!()
    }

    /// Returns whether `file` shows a change to carrying code.
    #[must_use]
    pub fn shows_carry_in(&self, file: Option<&ReadFile>) -> bool {
        todo!()
    }

    /// Returns the hash of the code the row stands on, if it has one.
    #[must_use]
    pub fn hash(&self) -> Option<ShortHash> {
        todo!()
    }

    /// Returns the code item the row names, if it resolved to one.
    #[must_use]
    pub fn item(&self) -> Option<ReadItem<'a>> {
        todo!()
    }

    /// Returns what the row's code is, or `None` for a row with no file.
    ///
    /// A fallen row returns facts that say the code is gone.
    #[must_use]
    pub fn facts(&self) -> Option<CodeFacts> {
        todo!()
    }

    pub(crate) fn outcome(&self) -> &Result<Option<Standing>, Fallen> {
        todo!()
    }
}

static NO_NODES: BTreeSet<NodeKey> = BTreeSet::new();

/// A ties table resolved against one revision.
///
/// [`TiesAt::read`] builds it. Its lookups by node, deliverable, file, item, and code return rows in table order.
pub struct TiesAt {
    entries: Vec<Entry>,
    by_node: BTreeMap<NodeKey, Vec<usize>>,
    by_deliverable: BTreeMap<NodeKey, Vec<usize>>,
    by_file: BTreeMap<RepoPath, Vec<usize>>,
    by_item: BTreeMap<(RepoPath, ItemName), Vec<usize>>,
    by_written_item: BTreeMap<(RepoPath, Cell), Vec<usize>>,
    nodes_at: BTreeMap<RepoPath, BTreeSet<NodeKey>>,
    folds: BTreeMap<NodeKey, ShortHash>,
    code_shown: BTreeMap<NodeKey, ShortHash>,
    deliverables: Vec<CodeDeliverable>,
    dirs: OnceLock<DeliverableDirs>,
    unread: Vec<UnreadRow>,
    reading: CodeFiles,
}

impl fmt::Debug for TiesAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl TiesAt {
    /// Resolves every row of `parts` against its revision.
    ///
    /// A row whose node or target is missing, or whose file fails to read with a file-level error, resolves as fallen.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn read(parts: TiedParts<'_>) -> Result<TiesAt, Unreadable> {
        todo!()
    }

    fn index(&mut self, entry: Entry) {
        todo!()
    }

    fn rows_at<'s>(
        &'s self,
        indices: Option<&'s Vec<usize>>,
    ) -> impl Iterator<Item = ResolvedRow<'s>> + 's {
        std::iter::from_fn(|| todo!())
    }

    /// Returns the fold hash for a node that has a stamped row.
    ///
    /// Hashes the node's own fingerprint with the fingerprints of descendants reachable without crossing another node that has a stamped row, in key order. Returns the node's own fingerprint when no such descendants exist.
    #[must_use]
    pub fn fold(&self, node: NodeKey) -> Option<ShortHash> {
        todo!()
    }

    /// Returns a hash of the node's fold and its stamped rows.
    ///
    /// Returns `None` unless the node has at least one stamped row and every stamped row stands with a code path and is a lagging, previously stamped `tests` row whose code hash changed.
    #[must_use]
    pub fn agreement_input(&self, node: NodeKey) -> Option<ShortHash> {
        todo!()
    }

    /// Returns the nodes tied to `file` in `deliverable` that have a lagging row not settled by a current sibling.
    ///
    /// Only a lagging `tests` row is settled by another standing stamped row of its node that does not lag.
    #[must_use]
    pub fn unshown(&self, deliverable: NodeKey, file: &InDeliverable) -> BTreeSet<NodeKey> {
        todo!()
    }

    /// Returns the hash of the code hashes of `node`'s standing stamped rows in table order, or `None` when none has code.
    #[must_use]
    pub fn code_shown(&self, node: NodeKey) -> Option<ShortHash> {
        todo!()
    }

    /// Returns the rows that target `deliverable`, in table order.
    pub fn of_deliverable(&self, deliverable: NodeKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns each node tied to `page` with the heading it is tied under.
    pub fn pages_of(&self, page: NodeKey) -> impl Iterator<Item = (NodeKey, &Cell)> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns the verifying rows that target `deliverable`.
    pub fn verifies_of(&self, deliverable: NodeKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns the fallen carrying rows of `node` in `deliverable` whose item names the same member as `symbol`.
    ///
    /// Two names match when they name one member of one type, however each spells the modules around it.
    pub fn fallen_carries_same_member(
        &self,
        node: NodeKey,
        deliverable: NodeKey,
        symbol: &Symbol,
    ) -> impl Iterator<Item = &Tie> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns the rows of `node`, in table order.
    pub fn of_node(&self, node: NodeKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns each code path the rows of `node` resolve to, once each.
    pub fn code_paths_of(&self, node: NodeKey) -> impl Iterator<Item = &RepoPath> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns the nodes whose rows resolve to the file at `path`, or an empty set.
    #[must_use]
    pub fn nodes_at(&self, path: &RepoPath) -> &BTreeSet<NodeKey> {
        todo!()
    }

    /// Returns the rows whose code is the item at `key`.
    pub fn of_item(&self, key: &ItemKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns whether any row ties the item at `key`.
    #[must_use]
    pub fn ties_item(&self, key: &ItemKey) -> bool {
        todo!()
    }

    /// Returns the rows tied to `target`.
    ///
    /// When `target.item` is `None`, matches every row at that file. When `target.item` is `Some`, matches rows that write that item name or resolve to that canonical item, in table order. Returns nothing if the deliverable has no folder.
    pub fn of_code(&self, target: &CodeAt) -> impl Iterator<Item = ResolvedRow<'_>> {
        std::iter::from_fn(|| todo!())
    }

    /// Returns a finding for each unread line and for each fallen row.
    ///
    /// A fallen row whose deliverable is listed as unplaced emits no finding.
    #[must_use]
    pub fn findings(&self) -> Vec<StatedFinding> {
        todo!()
    }
}

fn same_member_texts(left: &Cell, right: &Symbol) -> bool {
    todo!()
}

pub(crate) struct Resolution {
    path: Option<RepoPath>,
    pub(crate) stands: Result<Option<Standing>, Fallen>,
}

impl Resolution {
    pub(crate) fn fallen(path: Option<RepoPath>, why: Fallen) -> Resolution {
        todo!()
    }

    pub(crate) fn stands(path: Option<RepoPath>, standing: Option<Standing>) -> Resolution {
        todo!()
    }

    fn unread(err: Unreadable) -> Result<Resolution, Unreadable> {
        todo!()
    }
}

pub(crate) struct Resolver<'p> {
    parts: TiedParts<'p>,
    dirs: DeliverableDirs,
    file_hashes: BTreeMap<RepoPath, ShortHash>,
}

impl<'p> Resolver<'p> {
    pub(crate) fn new(parts: TiedParts<'p>) -> Resolver<'p> {
        todo!()
    }

    pub(crate) fn resolve_stands(
        &mut self,
        tie: &Tie,
    ) -> Result<Result<Option<Standing>, Fallen>, Unreadable> {
        todo!()
    }

    pub(crate) fn code_hash(&mut self, tie: &Tie) -> Result<Option<ShortHash>, Unreadable> {
        todo!()
    }

    fn row(&mut self, tie: &Tie) -> Result<Resolution, Unreadable> {
        todo!()
    }

    pub(crate) fn has_dir(&self, key: NodeKey) -> bool {
        todo!()
    }

    fn target(&mut self, tie: &Tie) -> Result<Resolution, Unreadable> {
        todo!()
    }

    fn code(&mut self, file: &FileAt, item: Option<&Cell>) -> Result<Resolution, Unreadable> {
        todo!()
    }
}

pub(crate) fn folds_of(
    nodes: &BTreeMap<NodeKey, TiedNode>,
    tied: &BTreeSet<NodeKey>,
) -> BTreeMap<NodeKey, ShortHash> {
    todo!()
}

pub(crate) fn fold_of_node(
    nodes: &BTreeMap<NodeKey, TiedNode>,
    children: &BTreeMap<NodeKey, Vec<NodeKey>>,
    node: NodeKey,
) -> Option<ShortHash> {
    todo!()
}

fn push_word(text: &mut String, hash: ShortHash) {
    todo!()
}

fn untied_below(children: &BTreeMap<NodeKey, Vec<NodeKey>>, root: NodeKey) -> BTreeSet<NodeKey> {
    todo!()
}
