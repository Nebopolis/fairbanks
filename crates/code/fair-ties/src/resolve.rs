use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::num::NonZeroU32;
use std::sync::OnceLock;

use fair_base::{
    Cell, DesignFile, Fails as _, FilesAs as _, InDeliverable, Located, NodeKey, OwnWords as _,
    RepoPath, ShortHash, StatedAt, StatedFinding, StatedSubject, TiedNode, Unreadable, Word as _,
};
use fair_code::{CodeFiles, ItemKey, ItemName, ReadFile, ReadItem, SourceText, Symbol, markdown};

use crate::at::{CodeAt, CodeDeliverable, DeliverableDirs, DocPlace, FileAt};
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
        match self {
            Standing::File(hash) | Standing::Item { hash, .. } => *hash,
        }
    }

    fn item_name(&self) -> Option<&ItemName> {
        match self {
            Standing::File(_) => None,
            Standing::Item { name, .. } => Some(name),
        }
    }
}

pub(crate) fn shows_carry(role: TieRole, stamp: Option<Stamp>, hash: ShortHash) -> bool {
    role == TieRole::code(CodeRole::CARRIES) && stamp.is_some_and(|saved| saved.item() != hash)
}

pub(crate) fn retains_test_stamp(role: TieRole, stamp: Option<Stamp>, hash: ShortHash) -> bool {
    role.tests() && stamp.is_some_and(|saved| saved.item() != hash)
}

pub(crate) fn is_settled_by_sibling(
    role: TieRole,
    has_current_sibling: impl FnOnce() -> bool,
) -> bool {
    role.tests() && has_current_sibling()
}

#[derive(Clone, Debug)]
struct Entry {
    tie: Tie,
    path: Option<RepoPath>,
    stamp: Option<Stamp>,
    outcome: Result<Option<Standing>, Fallen>,
    fold: Option<ShortHash>,
    line: Option<NonZeroU32>,
}

impl Entry {
    fn standing(&self) -> Option<&Standing> {
        self.outcome.as_ref().ok()?.as_ref()
    }

    fn hash(&self) -> Option<ShortHash> {
        self.standing().map(Standing::hash)
    }

    fn item_name(&self) -> Option<&ItemName> {
        self.standing().and_then(Standing::item_name)
    }

    /// Why the row's target is gone, as `ties.gone` states it: a broken deliverable has its own error.
    fn gone(&self) -> Option<&Fallen> {
        (self.outcome.as_ref().err()).filter(|why| !why.is_broken())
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
        f.debug_struct("ResolvedRow")
            .field("tie", &self.entry.tie)
            .field("path", &self.entry.path)
            .field("stamp", &self.entry.stamp)
            .field("outcome", &self.entry.outcome)
            .field("fold", &self.entry.fold)
            .field("line", &self.entry.line)
            .finish()
    }
}

impl<'a> ResolvedRow<'a> {
    /// Returns the tie.
    #[must_use]
    pub fn tie(&self) -> &'a Tie {
        &self.entry.tie
    }

    /// Returns why the row's target is gone, or `None` when it stands.
    #[must_use]
    pub fn fallen(&self) -> Option<&'a Fallen> {
        self.entry.outcome.as_ref().err()
    }

    /// Returns whether the row is one `ties.gone` reports.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.entry.gone().is_some()
    }

    /// Returns the stamp saved in the table, if the row has one.
    #[must_use]
    pub fn stamp(&self) -> Option<Stamp> {
        self.entry.stamp
    }

    /// Returns the repository path of the row's file, when its deliverable resolves to one.
    ///
    /// Missing items, missing verifying files and missing headings still return their path, as do standing page rows. Missing code files, missing pages, missing deliverables, and unreadable files return `None`.
    #[must_use]
    pub fn path(&self) -> Option<&'a RepoPath> {
        self.entry.path.as_ref()
    }

    /// Returns the file path, or `None` for a verifying row, a row with no file, or a row whose path did not resolve.
    #[must_use]
    pub fn code_path(&self) -> Option<&'a RepoPath> {
        let tie = &self.entry.tie;
        if tie.role().verifies() || tie.file().is_none() {
            return None;
        }
        self.path()
    }

    /// Returns whether the row's saved stamp differs from its node's current fold.
    ///
    /// Only a stamped row whose code resolved to a hash can lag.
    #[must_use]
    pub fn lags(&self) -> bool {
        self.entry.tie.is_stamped()
            && self.hash().is_some()
            && matches!(
                (self.entry.stamp, self.entry.fold),
                (Some(saved), Some(fold)) if saved.node() != fold
            )
    }

    /// Returns whether the code in `file` differs from the code hash the row's stamp saved.
    ///
    /// Returns `false` for unstamped or fallen rows, when `file` is `None`, or when a stamped item is absent from `file`.
    #[must_use]
    pub fn shown_in(&self, file: Option<&ReadFile>) -> bool {
        let (Some(saved), Some(file)) = (self.entry.stamp, file) else {
            return false;
        };
        match &self.entry.outcome {
            Err(_) => false,
            Ok(None | Some(Standing::File(_))) => file.hash() != saved.item(),
            Ok(Some(Standing::Item { name, .. })) => file
                .item(name)
                .is_some_and(|found| found.hash() != saved.item()),
        }
    }

    /// Returns whether `file` shows a change to carrying code.
    #[must_use]
    pub fn shows_carry_in(&self, file: Option<&ReadFile>) -> bool {
        self.entry.tie.role() == TieRole::code(CodeRole::CARRIES) && self.shown_in(file)
    }

    /// Returns the hash of the code the row stands on, if it has one.
    #[must_use]
    pub fn hash(&self) -> Option<ShortHash> {
        self.entry.hash()
    }

    /// Returns the code item the row names, if it resolved to one.
    #[must_use]
    pub fn item(&self) -> Option<ReadItem<'a>> {
        let name = self.entry.item_name()?;
        let path = self.entry.path.as_ref()?;
        self.ties.reading.file(path)?.item(name)
    }

    /// Returns what the row's code is, or `None` for a row with no file.
    ///
    /// A fallen row returns facts that say the code is gone.
    #[must_use]
    pub fn facts(&self) -> Option<CodeFacts> {
        self.entry.tie.file()?;
        match &self.entry.outcome {
            Err(why) => Some(CodeFacts::new(CodeFactsKind::Gone(why.clone()))),
            Ok(None | Some(Standing::File(_))) => Some(CodeFacts::new(CodeFactsKind::File)),
            Ok(Some(Standing::Item { .. })) => {
                let found = self.item()?;
                Some(CodeFacts::new(CodeFactsKind::Item(found.facts())))
            }
        }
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
        f.debug_struct("TiesAt")
            .field("entries", &self.entries.len())
            .field("unread", &self.unread.len())
            .field("folds", &self.folds.len())
            .finish_non_exhaustive()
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
        TiesAt::read_where(parts, |_, _| true)
    }

    /// Resolves each row of `parts` that `asked` picks, by the row and where its file lies in the tree, as [`TiesAt::read`] resolves every row, and reads no file that only the others name.
    ///
    /// Its lookups and findings know the picked rows alone. A fold is what [`TiesAt::read`] gives, for every node with a stamped row.
    ///
    /// # Errors
    ///
    /// As [`TiesAt::read`], for the picked rows.
    pub fn read_where(
        parts: TiedParts<'_>,
        asked: impl Fn(&Tie, Option<&RepoPath>) -> bool,
    ) -> Result<TiesAt, Unreadable> {
        let table = parts.table();
        // Include fallen stamped rows so folds cover every node with a stamped row in the table.
        let stamped: BTreeSet<NodeKey> = (table.entries().values())
            .filter(|row| row.tie.is_stamped())
            .filter_map(|row| row.tie.node())
            .collect();
        let mut ties = TiesAt {
            entries: Vec::with_capacity(table.entries().len()),
            by_node: BTreeMap::new(),
            by_deliverable: BTreeMap::new(),
            by_file: BTreeMap::new(),
            by_item: BTreeMap::new(),
            by_written_item: BTreeMap::new(),
            nodes_at: BTreeMap::new(),
            folds: folds_of(parts.nodes(), &stamped),
            code_shown: BTreeMap::new(),
            deliverables: parts.deliverables().to_vec(),
            dirs: OnceLock::new(),
            unread: table.unread().to_vec(),
            reading: parts.reading().clone(),
        };
        let mut resolver = Resolver::new(parts);
        let mut shown: BTreeMap<NodeKey, String> = BTreeMap::new();
        for row in table.entries().values() {
            if !asked(&row.tie, resolver.path(&row.tie).as_ref()) {
                continue;
            }
            let resolution = resolver.row(&row.tie)?;
            let fold = (row.tie.node())
                .filter(|_| row.tie.is_stamped())
                .and_then(|node| ties.folds.get(&node).copied());
            let entry = Entry {
                tie: row.tie.clone(),
                path: resolution.path,
                stamp: row.stamp,
                outcome: resolution.stands,
                fold,
                line: row.line,
            };
            if entry.tie.is_stamped()
                && let (Some(node), Some(hash)) = (entry.tie.node(), entry.hash())
            {
                push_word(shown.entry(node).or_default(), hash);
            }
            ties.index(entry);
        }
        ties.code_shown = (shown.into_iter())
            .map(|(node, hashes)| (node, ShortHash::of(&hashes)))
            .collect();
        Ok(ties)
    }

    fn index(&mut self, entry: Entry) {
        let at = self.entries.len();
        let node = entry.tie.node();
        if let Some(node) = node {
            self.by_node.entry(node).or_default().push(at);
        }
        if let Some(deliverable) = entry.tie.deliverable() {
            self.by_deliverable.entry(deliverable).or_default().push(at);
        }
        if entry.tie.file().is_some()
            && let Some(path) = &entry.path
        {
            self.by_file.entry(path.clone()).or_default().push(at);
            if let Some(name) = entry.item_name() {
                (self
                    .by_item
                    .entry((path.clone(), name.clone()))
                    .or_default())
                .push(at);
            }
            if let Some(cell) = entry.tie.item() {
                (self
                    .by_written_item
                    .entry((path.clone(), cell.clone()))
                    .or_default())
                .push(at);
            }
            if let Some(node) = node {
                self.nodes_at.entry(path.clone()).or_default().insert(node);
            }
        }
        self.entries.push(entry);
    }

    fn rows_at<'s>(
        &'s self,
        indices: Option<&'s Vec<usize>>,
    ) -> impl Iterator<Item = ResolvedRow<'s>> + 's {
        (indices.into_iter().flatten()).filter_map(move |at| {
            let entry = self.entries.get(*at)?;
            Some(ResolvedRow { entry, ties: self })
        })
    }

    /// Returns the fold hash for a node that has a stamped row.
    ///
    /// Hashes the node's own fingerprint with the fingerprints of descendants reachable without crossing another node that has a stamped row, in key order. Returns the node's own fingerprint when no such descendants exist.
    #[must_use]
    pub fn fold(&self, node: NodeKey) -> Option<ShortHash> {
        self.folds.get(&node).copied()
    }

    /// Returns a hash of the node's fold and its stamped rows.
    ///
    /// Returns `None` unless the node has at least one stamped row and every stamped row stands with a code path and is a lagging, previously stamped `tests` row whose code hash changed.
    #[must_use]
    pub fn agreement_input(&self, node: NodeKey) -> Option<ShortHash> {
        let mut lines = vec![self.fold(node)?.word().to_string()];
        for row in self.of_node(node).filter(|row| row.tie().is_stamped()) {
            let item = row.hash()?;
            if !row.lags() || !retains_test_stamp(row.tie().role(), row.stamp(), item) {
                return None;
            }
            lines.push(format!(
                "{}\t{}\t{}",
                row.tie().word(),
                row.code_path()?,
                item.word()
            ));
        }
        (lines.len() > 1).then(|| ShortHash::of(lines.join("\n")))
    }

    /// Returns the nodes tied to `file` in `deliverable` that have a lagging row not settled by a current sibling.
    ///
    /// Only a lagging `tests` row is settled by another standing stamped row of its node that does not lag.
    #[must_use]
    pub fn unshown(&self, deliverable: NodeKey, file: &InDeliverable) -> BTreeSet<NodeKey> {
        self.of_deliverable(deliverable)
            .filter(ResolvedRow::lags)
            .filter_map(|row| {
                let (node, _) = row.tie().node_code_at(file)?;
                let settled = is_settled_by_sibling(row.tie().role(), || {
                    self.of_node(node).any(|other| {
                        other.stamp().is_some() && other.hash().is_some() && !other.lags()
                    })
                });
                (!settled).then_some(node)
            })
            .collect()
    }

    /// Returns the hash of the code hashes of `node`'s standing stamped rows in table order, or `None` when none has code.
    #[must_use]
    pub fn code_shown(&self, node: NodeKey) -> Option<ShortHash> {
        self.code_shown.get(&node).copied()
    }

    /// Returns the rows that target `deliverable`, in table order.
    pub fn of_deliverable(&self, deliverable: NodeKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        self.rows_at(self.by_deliverable.get(&deliverable))
    }

    /// Returns each node tied to `page` with the heading it is tied under.
    pub fn pages_of(&self, page: NodeKey) -> impl Iterator<Item = (NodeKey, &Cell)> {
        self.of_deliverable(page).filter_map(|row| {
            let tie = row.tie();
            let (_, heading) = tie.page_heading()?;
            Some((tie.node()?, heading))
        })
    }

    /// Returns the verifying rows that target `deliverable`.
    pub fn verifies_of(&self, deliverable: NodeKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        self.of_deliverable(deliverable)
            .filter(|row| row.tie().role().verifies())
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
        (self.of_node(node))
            .filter(move |row| {
                let tie = row.tie();
                row.fallen().is_some()
                    && tie.role() == TieRole::code(CodeRole::CARRIES)
                    && tie.file().is_some_and(|at| at.deliverable == deliverable)
                    && tie
                        .item()
                        .is_some_and(|item| same_member_texts(item, symbol))
            })
            .map(|row| row.tie())
    }

    /// Returns the rows of `node`, in table order.
    pub fn of_node(&self, node: NodeKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        self.rows_at(self.by_node.get(&node))
    }

    /// Returns each code path the rows of `node` resolve to, once each.
    pub fn code_paths_of(&self, node: NodeKey) -> impl Iterator<Item = &RepoPath> {
        let mut seen: BTreeSet<&RepoPath> = BTreeSet::new();
        (self.of_node(node))
            .filter_map(|row| row.code_path())
            .filter(move |path| seen.insert(*path))
    }

    /// Returns the nodes whose rows resolve to the file at `path`, or an empty set.
    #[must_use]
    pub fn nodes_at(&self, path: &RepoPath) -> &BTreeSet<NodeKey> {
        self.nodes_at.get(path).unwrap_or(&NO_NODES)
    }

    /// Returns the rows whose code is the item at `key`.
    pub fn of_item(&self, key: &ItemKey) -> impl Iterator<Item = ResolvedRow<'_>> {
        let name = ItemName::from(key.symbol().clone());
        self.rows_at(self.by_item.get(&(key.path().clone(), name)))
    }

    /// Returns whether any row ties the item at `key`.
    #[must_use]
    pub fn ties_item(&self, key: &ItemKey) -> bool {
        self.of_item(key).next().is_some()
    }

    /// Returns the rows tied to `target`.
    ///
    /// When `target.item` is `None`, matches every row at that file. When `target.item` is `Some`, matches rows that write that item name or resolve to that canonical item, in table order. Returns nothing if the deliverable has no folder.
    pub fn of_code(&self, target: &CodeAt) -> impl Iterator<Item = ResolvedRow<'_>> {
        let path = (self
            .dirs
            .get_or_init(|| DeliverableDirs::of(&self.deliverables)))
        .repo_path(&target.file);
        let canonical = match (&path, &target.item) {
            (Some(path), Some(cell)) => (self.reading.file(path))
                .and_then(|file| file.find(cell))
                .map(|found| found.name()),
            _ => None,
        };
        let rows: Cow<'_, [usize]> = match (&path, &target.item) {
            (None, _) => Cow::Borrowed(&[]),
            (Some(path), None) => Cow::Borrowed(self.by_file.get(path).map_or(&[], Vec::as_slice)),
            (Some(path), Some(cell)) => {
                let written = self.by_written_item.get(&(path.clone(), cell.clone()));
                let named = canonical.and_then(|name| self.by_item.get(&(path.clone(), name)));
                let mut at: Vec<usize> = (written.into_iter().chain(named))
                    .flatten()
                    .copied()
                    .collect();
                // Indices are assigned sequentially in table order, so sorting preserves table order while deduplicating.
                at.sort_unstable();
                at.dedup();
                Cow::Owned(at)
            }
        };
        (0..rows.len()).filter_map(move |idx| {
            let entry = self.entries.get(rows[idx])?;
            Some(ResolvedRow { entry, ties: self })
        })
    }

    /// Returns a finding for each unread line and for each fallen row.
    ///
    /// A fallen row whose deliverable is listed as unplaced emits no finding.
    #[must_use]
    pub fn findings(&self) -> Vec<StatedFinding> {
        let unread = self.unread.iter().map(|bad| {
            StatedFinding::new(
                TiesCode::Unread.declared(),
                StatedAt::At(Located {
                    file: DesignFile::Ties,
                    line: Some(bad.line),
                }),
                StatedSubject::WHOLE,
                bad.why.words(),
            )
        });
        let fallen = self.entries.iter().filter_map(|entry| {
            let why = entry.gone()?;
            Some(StatedFinding::new(
                TiesCode::Gone.declared(),
                StatedAt::At(Located {
                    file: DesignFile::Ties,
                    line: entry.line,
                }),
                StatedSubject::row(entry.tie.row_key()),
                why.words(),
            ))
        });
        unread.chain(fallen).collect()
    }
}

fn same_member_texts(left: &Cell, right: &Symbol) -> bool {
    (left.as_str().parse::<Symbol>()).is_ok_and(|left| left.same_member(right))
}

struct Resolution {
    path: Option<RepoPath>,
    stands: Result<Option<Standing>, Fallen>,
}

impl Resolution {
    fn fallen(path: Option<RepoPath>, why: Fallen) -> Resolution {
        Resolution {
            path,
            stands: Err(why),
        }
    }

    fn stands(path: Option<RepoPath>, standing: Option<Standing>) -> Resolution {
        Resolution {
            path,
            stands: Ok(standing),
        }
    }

    fn unread(err: Unreadable) -> Result<Resolution, Unreadable> {
        if !err.failure().of_the_files() {
            return Err(err);
        }
        Ok(Resolution::fallen(None, Fallen::new(Absent::Unread(err))))
    }
}

pub(crate) struct Resolver<'p> {
    parts: TiedParts<'p>,
    dirs: DeliverableDirs,
    file_hashes: BTreeMap<RepoPath, ShortHash>,
    headings: BTreeMap<RepoPath, Option<BTreeSet<String>>>,
}

impl<'p> Resolver<'p> {
    pub(crate) fn new(parts: TiedParts<'p>) -> Resolver<'p> {
        Resolver {
            parts,
            dirs: DeliverableDirs::of(parts.deliverables()),
            file_hashes: BTreeMap::new(),
            headings: BTreeMap::new(),
        }
    }

    pub(crate) fn resolve_stands(
        &mut self,
        tie: &Tie,
    ) -> Result<Result<Option<Standing>, Fallen>, Unreadable> {
        Ok(self.row(tie)?.stands)
    }

    pub(crate) fn code_hash(&mut self, tie: &Tie) -> Result<Option<ShortHash>, Unreadable> {
        let is_code = tie
            .node_link()
            .is_some_and(|(_, link)| matches!(link.shape(), LinkShape::Code { .. }));
        if !is_code {
            return Ok(None);
        }
        let stands = self.resolve_stands(tie)?;
        Ok(stands.ok().flatten().map(|standing| standing.hash()))
    }

    fn row(&mut self, tie: &Tie) -> Result<Resolution, Unreadable> {
        // Resolve the target first so a missing-node row keeps its path and still propagates non-file read errors.
        let target = self.target(tie)?;
        match tie.node() {
            Some(key) if !self.parts.nodes().contains_key(&key) => Ok(Resolution::fallen(
                target.path,
                Fallen::new(Absent::Node { key }),
            )),
            _ => Ok(target),
        }
    }

    pub(crate) fn has_dir(&self, key: NodeKey) -> bool {
        self.dirs.dir(key).is_some()
    }

    /// Where the file of `tie` lies in the tree, or `None` for a row that names no file or one of a deliverable with no folder.
    fn path(&self, tie: &Tie) -> Option<RepoPath> {
        let file = tie.file()?;
        let verified = (tie.node_link())
            .filter(|(_, link)| matches!(link.shape(), LinkShape::Verifies { .. }))
            .and_then(|_| self.parts.folder(file.deliverable));
        match verified {
            Some(dir) => Some(file.path.under(dir)),
            None => self.dirs.repo_path(file),
        }
    }

    fn target(&mut self, tie: &Tie) -> Result<Resolution, Unreadable> {
        let link = match tie.holder() {
            TieHolder::Nothing { file, item } => return self.code(file, Some(item)),
            TieHolder::Node { link, .. } => link,
        };
        let resolution = match link.shape() {
            LinkShape::NoCode {
                deliverable: Some(deliverable),
            } if self.dirs.dir(*deliverable).is_none() => {
                Resolution::fallen(None, self.parts.lacking(*deliverable))
            }
            LinkShape::NoCode { .. } => Resolution::stands(None, None),
            LinkShape::Code { at, .. } => return self.code(&at.file, at.item.as_ref()),
            LinkShape::Verifies { at } => {
                let Some(path) = self.path(tie) else {
                    return Ok(Resolution::fallen(
                        None,
                        self.parts.lacking(at.file.deliverable),
                    ));
                };
                match self.parts.reading().files().is_file(&path) {
                    Err(err) => return Resolution::unread(err),
                    Ok(false) => Resolution::fallen(
                        Some(path),
                        Fallen::new(Absent::File {
                            at: at.file.clone(),
                        }),
                    ),
                    Ok(true) => Resolution::stands(Some(path), None),
                }
            }
            LinkShape::Page { page, heading } => {
                let Some(path) = self.parts.pages().get(page) else {
                    return Ok(Resolution::fallen(None, self.parts.lacking(*page)));
                };
                let gone = Absent::Heading {
                    page: *page,
                    heading: heading.clone(),
                };
                let folder = self.parts.folder(*page);
                let Some(place) = DocPlace::parse(heading, folder.is_some()) else {
                    return Ok(Resolution::fallen(Some(path.clone()), Fallen::new(gone)));
                };
                let written_in = match (&place, folder) {
                    (DocPlace::FileHeading { file, .. }, Some(dir)) => file.under(dir),
                    _ => path.clone(),
                };
                match self.headings_of(&written_in) {
                    Err(err) => return Resolution::unread(err),
                    Ok(None) if folder.is_none() => {
                        Resolution::fallen(None, Fallen::new(Absent::Page { key: *page }))
                    }
                    Ok(Some(found)) if found.contains(place.heading().as_str()) => {
                        Resolution::stands(Some(path.clone()), None)
                    }
                    Ok(_) => Resolution::fallen(Some(path.clone()), Fallen::new(gone)),
                }
            }
        };
        Ok(resolution)
    }

    /// The headings of the page at `path`, or `None` where no file is.
    fn headings_of(&mut self, path: &RepoPath) -> Result<Option<&BTreeSet<String>>, Unreadable> {
        if !self.headings.contains_key(path) {
            let page = (self.parts.reading().files().read_as::<SourceText>(path)?).present();
            // A page that is no text holds no heading.
            let found = match page {
                Ok(page) => page.map(|SourceText(text)| {
                    (markdown::headings(&text).into_iter())
                        .map(|heading| heading.text.to_owned())
                        .collect()
                }),
                Err(_) => Some(BTreeSet::new()),
            };
            self.headings.insert(path.clone(), found);
        }
        Ok(self.headings.get(path).and_then(Option::as_ref))
    }

    fn code(&mut self, file: &FileAt, item: Option<&Cell>) -> Result<Resolution, Unreadable> {
        let Some(path) = self.dirs.repo_path(file) else {
            return Ok(Resolution::fallen(
                None,
                self.parts.lacking(file.deliverable),
            ));
        };
        let read = match self.parts.reading().read(&path) {
            Ok(read) => read,
            Err(err) => return Resolution::unread(err),
        };
        let Some(read) = read else {
            return Ok(Resolution::fallen(
                None,
                Fallen::new(Absent::File { at: file.clone() }),
            ));
        };
        let Some(cell) = item else {
            let hash = *(self.file_hashes)
                .entry(path.clone())
                .or_insert_with(|| read.hash());
            return Ok(Resolution::stands(Some(path), Some(Standing::File(hash))));
        };
        let Some(found) = read.find(cell) else {
            let why = Absent::Item {
                at: file.clone(),
                item: cell.clone(),
            };
            return Ok(Resolution::fallen(Some(path), Fallen::new(why)));
        };
        let standing = Standing::Item {
            hash: found.hash(),
            name: found.name(),
        };
        Ok(Resolution::stands(Some(path), Some(standing)))
    }
}

pub(crate) fn folds_of(
    nodes: &BTreeMap<NodeKey, TiedNode>,
    tied: &BTreeSet<NodeKey>,
) -> BTreeMap<NodeKey, ShortHash> {
    let mut children: BTreeMap<NodeKey, Vec<NodeKey>> = BTreeMap::new();
    for (child, node) in nodes {
        // Stop traversal at descendants with their own stamped row so each change folds once.
        if !tied.contains(child)
            && let Some(parent) = node.within
        {
            children.entry(parent).or_default().push(*child);
        }
    }
    (tied.iter())
        .filter_map(|node| Some((*node, fold_of_node(nodes, &children, *node)?)))
        .collect()
}

fn fold_of_node(
    nodes: &BTreeMap<NodeKey, TiedNode>,
    children: &BTreeMap<NodeKey, Vec<NodeKey>>,
    node: NodeKey,
) -> Option<ShortHash> {
    let own = nodes.get(&node)?;
    let nested = untied_below(children, node);
    if nested.is_empty() {
        return Some(own.fingerprint);
    }
    let mut text = own.fingerprint.word().to_string();
    // A set of keys iterates in text order, which is the order the fold takes.
    for below in nested.iter().filter_map(|key| nodes.get(key)) {
        push_word(&mut text, below.fingerprint);
    }
    Some(ShortHash::of(&text))
}

fn push_word(text: &mut String, hash: ShortHash) {
    if !text.is_empty() {
        text.push(' ');
    }
    let _ = write!(text, "{}", hash.word());
}

fn untied_below(children: &BTreeMap<NodeKey, Vec<NodeKey>>, root: NodeKey) -> BTreeSet<NodeKey> {
    let mut reached = BTreeSet::new();
    let mut todo = vec![root];
    while let Some(at) = todo.pop() {
        for child in children.get(&at).into_iter().flatten() {
            if *child != root && reached.insert(*child) {
                todo.push(*child);
            }
        }
    }
    reached
}
