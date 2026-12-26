use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};

use fair_base::{Cell, Fails as _, Has, NodeKey, Rename, RepoPath, Unreadable, distance};
use fair_code::{
    CodeIdent, CodeItem, CodeItems, CodeToken, Holder, ItemKey, ItemKind, ItemName, ReadFile,
    ReadItem, Symbol, item_kind,
};

use crate::at::{DeliverableDirs, FileAt};
use crate::declared::TiedParts;
use crate::tie::{Tie, TieHolder};

// An item of this many tokens or fewer is followed by its name only, never by likeness.
const LEAST_TOKENS: usize = 20;

pub(crate) const HEADING_FOLLOW_RULE: &str =
    "starts with the old heading, or changes at most a third of it";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MovedRow {
    pub(crate) was: Tie,
    pub(crate) now: Tie,
}

/// What [`CommitSpan::follow`] found for the rows whose code a change touched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moves {
    moved: Vec<MovedRow>,
    /// Rows left as they are because no new place could be chosen or written for them.
    pub asked: Vec<Tie>,
}

impl Moves {
    /// Returns a value with no moved and no asked rows.
    #[must_use]
    pub const fn empty() -> Moves {
        Moves {
            moved: Vec::new(),
            asked: Vec::new(),
        }
    }

    /// Returns whether any row moved.
    #[must_use]
    pub fn has_moved(&self) -> bool {
        !self.moved.is_empty()
    }

    /// Returns each moved row as it was and as it should become.
    pub fn moved_pairs(&self) -> impl Iterator<Item = (&Tie, &Tie)> {
        self.moved.iter().map(|row| (&row.was, &row.now))
    }

    pub(crate) fn moved(&self) -> impl Iterator<Item = &MovedRow> {
        self.moved.iter()
    }
}

/// The two revisions on either side of a change, between which tied code is followed.
#[derive(Clone, Copy)]
pub struct CommitSpan<'a> {
    prior: TiedParts<'a>,
    after: TiedParts<'a>,
    renames: &'a [Rename],
    changed: &'a [RepoPath],
}

impl<'a> CommitSpan<'a> {
    /// Gathers the revisions before and after a change.
    ///
    /// `renames` and `changed` hold repository paths. Where several renames share a source or a destination, the first one counts.
    #[must_use]
    pub fn new(
        prior: TiedParts<'a>,
        after: TiedParts<'a>,
        renames: &'a [Rename],
        changed: &'a [RepoPath],
    ) -> CommitSpan<'a> {
        CommitSpan {
            prior,
            after,
            renames,
            changed,
        }
    }

    /// Finds the new place of tied code that the change renamed, moved or removed.
    ///
    /// Only `carries`, `places`, `tests` and no-node rows that both tables hold with the same link are followed, and only if their file was renamed or is in `changed`. An item's new home is searched for only in Rust files. A row stays untouched when its code was not there before the change or its new file does not read.
    ///
    /// A missing item is matched to new or changed code of the same kind. A lone newly named item with its name, in the same type or trait, wins. Otherwise one item must be clearly the most similar. Items of 20 tokens or fewer are never matched by similarity. Code outside tests never moves into them.
    ///
    /// A whole-file row follows a rename. Without one, it follows its node's item rows when they all move to the same other file.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when a read fails for a reason other than the content of the files.
    pub fn follow(&self) -> Result<Moves, Unreadable> {
        let span = Span::of(self);
        let prior_rows = self.prior.table().entries();
        // A row whose link the change itself edited is already where its author put it.
        let kept: Vec<&Tie> = (self.after.table().entries().iter())
            .filter(|(key, row)| {
                is_followed_tie(&row.tie)
                    && prior_rows
                        .get(*key)
                        .is_some_and(|old| old.tie.holds_alike(&row.tie))
            })
            .map(|(_, row)| &row.tie)
            .collect();
        let places = (kept.iter())
            .map(|tie| span.place(tie))
            .collect::<Result<Vec<_>, _>>()?;
        let mut grouped: BTreeMap<SiblingKey<'_>, Vec<&Reached>> = BTreeMap::new();
        for (tie, place) in kept.iter().zip(&places) {
            if let (Some(_), Some(node), Some(reached)) = (tie.item(), tie.node(), place) {
                grouped
                    .entry((node, &reached.held))
                    .or_default()
                    .push(reached);
            }
        }
        let siblings: BTreeMap<SiblingKey<'_>, &RepoPath> = grouped
            .into_iter()
            .filter_map(|(key, found)| whole_file_sibling_dest(&found).map(|dest| (key, dest)))
            .collect();
        let mut moves = Moves::empty();
        for (tie, place) in kept.into_iter().zip(&places) {
            match span.step(tie, place.as_ref(), &siblings) {
                FollowStep::Stays => {}
                FollowStep::Moves { to } => {
                    moves.moved.push(MovedRow {
                        was: tie.clone(),
                        now: to,
                    });
                }
                FollowStep::Asks => moves.asked.push(tie.clone()),
            }
        }
        Ok(moves)
    }
}

type SiblingKey<'p> = (NodeKey, &'p RepoPath);

enum FollowStep {
    Stays,
    Moves { to: Tie },
    Asks,
}

// A row keeps its item at `to` when `stands` is set. Otherwise only `winner` gives it a new place.
struct Reached<'f> {
    held: RepoPath,
    to: RepoPath,
    stands: bool,
    winner: Option<Winner<'f>>,
}

impl Reached<'_> {
    fn dest(&self) -> Option<&RepoPath> {
        match &self.winner {
            _ if self.stands => (self.to != self.held).then_some(&self.to),
            Some(winner) => Some(winner.path),
            None => None,
        }
    }
}

#[derive(Clone)]
struct Winner<'f> {
    path: &'f RepoPath,
    code: &'f CodeItem,
    item: Cell,
}

#[derive(Clone, Copy)]
enum FileState<'f> {
    Missing,
    Unreadable,
    Code(&'f ReadFile),
}

impl<'f> FileState<'f> {
    fn of(parts: TiedParts<'f>, path: &RepoPath) -> Result<FileState<'f>, Unreadable> {
        match parts.reading().read(path) {
            Ok(Some(file)) => Ok(FileState::Code(file)),
            Ok(None) => Ok(FileState::Missing),
            Err(err) if err.failure().of_the_files() => Ok(FileState::Unreadable),
            Err(err) => Err(err),
        }
    }

    fn file(self) -> Option<&'f ReadFile> {
        match self {
            FileState::Code(file) => Some(file),
            FileState::Missing | FileState::Unreadable => None,
        }
    }

    fn stands(self, item: Option<&Cell>) -> bool {
        self.file()
            .is_some_and(|file| item.is_none_or(|cell| file.find(cell).is_some()))
    }

    fn source_item(self, item: &Cell) -> Option<&'f CodeItem> {
        let file = self.file()?;
        file.items()?;
        file.find(item)?.code()
    }
}

struct Followable(bool);

macro_rules! followable {
    ($($kind:ident: $follows:literal;)*) => {$(
        impl Has<Followable> for item_kind::$kind {
            const FACTS: Followable = Followable($follows);
        }
    )*};
}

followable! {
    Function: true;
    Method: true;
    Test: true;
    Struct: true;
    Union: true;
    Enum: true;
    Variant: false;
    Trait: true;
    Impl: false;
    TypeAlias: true;
    Const: true;
    Static: true;
    Module: false;
    Macro: true;
    MacroCall: true;
    ExternBlock: false;
    Use: false;
    Other: false;
}

struct FollowCandidate<'f> {
    path: &'f RepoPath,
    item: &'f CodeItem,
    symbol: &'f Symbol,
    holder: Option<Holder<'f>>,
    owner: Option<&'f CodeIdent>,
    alone_named: bool,
    token_len: usize,
    tokens: OnceCell<Tokens<'f>>,
}

impl<'f> FollowCandidate<'f> {
    fn tokens(&self) -> &Tokens<'f> {
        self.tokens.get_or_init(|| Tokens::of(self.item))
    }

    fn winner(&self) -> Option<Winner<'f>> {
        let item = ItemKey::new(self.path.clone(), self.symbol.clone()).cell()?;
        Some(Winner {
            path: self.path,
            code: self.item,
            item,
        })
    }
}

struct Tokens<'f> {
    all: Vec<CodeToken<'f>>,
    sorted: Vec<u64>,
}

impl<'f> Tokens<'f> {
    fn of(item: &'f CodeItem) -> Tokens<'f> {
        let all: Vec<CodeToken<'f>> = item.tokens().collect();
        let mut sorted: Vec<u64> = (all.iter())
            .map(|token| BuildHasherDefault::<DefaultHasher>::default().hash_one(token))
            .collect();
        sorted.sort_unstable();
        Tokens { all, sorted }
    }

    fn shared(&self, other: &Tokens<'_>) -> usize {
        let mut theirs = other.sorted.iter().peekable();
        (self.sorted.iter())
            .filter(|mine| {
                while theirs.next_if(|other| other < mine).is_some() {}
                theirs.next_if_eq(mine).is_some()
            })
            .count()
    }
}

#[derive(Default)]
struct Unpaired<'f> {
    all: Vec<FollowCandidate<'f>>,
    by_name: BTreeMap<(&'f CodeIdent, Option<&'f CodeIdent>), Vec<usize>>,
    by_kind: BTreeMap<ItemKind, Vec<usize>>,
}

impl<'f> Unpaired<'f> {
    fn of(all: Vec<FollowCandidate<'f>>) -> Unpaired<'f> {
        let mut unpaired = Unpaired {
            all,
            ..Unpaired::default()
        };
        for (at, candidate) in unpaired.all.iter().enumerate() {
            if let Some(ident) = candidate.item.name() {
                (unpaired
                    .by_name
                    .entry((ident, candidate.owner))
                    .or_default())
                .push(at);
            }
            (unpaired.by_kind.entry(candidate.item.kind()).or_default()).push(at);
        }
        for indices in unpaired.by_kind.values_mut() {
            indices.sort_by_key(|at| unpaired.all.get(*at).map_or(0, |held| held.token_len));
        }
        unpaired
    }

    fn at<'s>(&'s self, indices: &'s [usize]) -> impl Iterator<Item = &'s FollowCandidate<'f>> {
        indices.iter().filter_map(|at| self.all.get(*at))
    }

    // The binary search relies on `of` having sorted each kind by token count.
    fn within_floor(&self, kind: ItemKind, len: usize) -> &[usize] {
        let Some(indices) = self.by_kind.get(&kind) else {
            return &[];
        };
        let size = |at: &usize| {
            let count = self.all.get(*at).map_or(0, |candidate| candidate.token_len);
            u128::try_from(count).unwrap_or(u128::MAX)
        };
        let len = u128::try_from(len).unwrap_or(u128::MAX);
        let (num, den) = (Ratio::FLOOR.num, Ratio::FLOOR.den);
        let from = indices.partition_point(|at| size(at) * den < len * num);
        let to = indices.partition_point(|at| size(at) * num <= len * den);
        indices.get(from..to).unwrap_or(&[])
    }
}

// An exact fraction, so the similarity thresholds have no floating-point drift.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Ratio {
    num: u128,
    den: u128,
}

impl Ratio {
    const ZERO: Ratio = Ratio { num: 0, den: 1 };
    const STRONG: Ratio = Ratio { num: 4, den: 5 };
    const CLEAR: Ratio = Ratio { num: 1, den: 20 };
    const FLOOR: Ratio = Ratio { num: 3, den: 4 };

    fn new(num: usize, den: usize) -> Ratio {
        Ratio {
            num: u128::try_from(num).unwrap_or(u128::MAX),
            den: u128::try_from(den.max(1)).unwrap_or(u128::MAX),
        }
    }

    fn clear_above(self, other: Ratio) -> bool {
        let Some(diff) = (self.num * other.den).checked_sub(other.num * self.den) else {
            return false;
        };
        diff * Ratio::CLEAR.den >= Ratio::CLEAR.num * self.den * other.den
    }
}

impl Ord for Ratio {
    fn cmp(&self, other: &Ratio) -> Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }
}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Ratio) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct Span<'a> {
    prior: TiedParts<'a>,
    after: TiedParts<'a>,
    prior_dirs: DeliverableDirs,
    renamed: BTreeMap<&'a RepoPath, &'a RepoPath>,
    sources: BTreeMap<&'a RepoPath, &'a RepoPath>,
    changed: BTreeSet<&'a RepoPath>,
    fresh: OnceCell<Unpaired<'a>>,
    lost: OnceCell<Unpaired<'a>>,
    matched: RefCell<BTreeMap<*const CodeItem, Option<Winner<'a>>>>,
    taken: RefCell<BTreeMap<*const CodeItem, bool>>,
    owners: RefCell<BTreeMap<*const ReadFile, Owners<'a>>>,
}

type Owners<'f> = BTreeMap<*const CodeItem, &'f CodeIdent>;

fn owners_of(items: &CodeItems) -> Owners<'_> {
    let mut owners = BTreeMap::new();
    for item in items.every() {
        let Some(name) = item.name() else {
            continue;
        };
        for member in item.members() {
            let symbol = member.symbol();
            if symbol.is_some_and(|symbol| items.holder(symbol).is_some()) {
                owners.insert(std::ptr::from_ref(member), name);
            }
        }
    }
    owners
}

impl<'a> Span<'a> {
    fn of(span: &CommitSpan<'a>) -> Span<'a> {
        let mut renamed = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for rename in span.renames {
            renamed.entry(&rename.from).or_insert(&rename.to);
            sources.entry(&rename.to).or_insert(&rename.from);
        }
        Span {
            prior: span.prior,
            after: span.after,
            prior_dirs: DeliverableDirs::of(span.prior.deliverables()),
            renamed,
            sources,
            changed: span.changed.iter().collect(),
            fresh: OnceCell::new(),
            lost: OnceCell::new(),
            matched: RefCell::new(BTreeMap::new()),
            taken: RefCell::new(BTreeMap::new()),
            owners: RefCell::new(BTreeMap::new()),
        }
    }

    fn rename_source_path(&self, to: &'a RepoPath) -> &'a RepoPath {
        self.sources.get(to).copied().unwrap_or(to)
    }

    fn place(&self, tie: &Tie) -> Result<Option<Reached<'a>>, Unreadable> {
        let Some(held) = tie.file().and_then(|file| self.prior_dirs.repo_path(file)) else {
            return Ok(None);
        };
        let dest = self.renamed.get(&held).copied();
        if dest.is_none() && !self.changed.contains(&held) {
            return Ok(None);
        }
        let item = tie.item();
        let was = FileState::of(self.prior, &held)?;
        if !was.stands(item) {
            return Ok(None);
        }
        let to = dest.cloned().unwrap_or_else(|| held.clone());
        let now = FileState::of(self.after, &to)?;
        // A file that does not read leaves its rows as they are, without asking.
        if matches!(now, FileState::Unreadable) {
            return Ok(None);
        }
        let named = now.stands(item);
        let winner = match item.and_then(|cell| Some((cell, was.source_item(cell)?))) {
            Some((cell, old)) => {
                let new = now.source_item(cell);
                if new.is_some_and(|new| is_same_code(old, new)) {
                    None
                } else {
                    // Scan now, so that a read error fails the follow even if no match needs the scan.
                    self.fresh()?;
                    let goes = !named
                        || match new {
                            Some(new) => self.is_taken(new)?,
                            None => false,
                        };
                    if goes {
                        let holder = (was.file().and_then(ReadFile::items))
                            .and_then(|items| items.holder(old.symbol()?));
                        let owner = was.file().and_then(|file| self.owner_of(file, old));
                        self.matched_once(old, holder, owner)?
                    } else {
                        None
                    }
                }
            }
            None => None,
        };
        Ok(Some(Reached {
            held,
            to,
            stands: named && winner.is_none(),
            winner,
        }))
    }

    fn step(
        &self,
        tie: &Tie,
        place: Option<&Reached<'_>>,
        siblings: &BTreeMap<SiblingKey<'_>, &RepoPath>,
    ) -> FollowStep {
        let Some(reached) = place else {
            return FollowStep::Stays;
        };
        match (tie.item(), reached.stands) {
            (None, true) if reached.to != reached.held => self.move_to(tie, &reached.to, None),
            // A whole-file row follows its node's item rows even while its own file still stands.
            (None, stands) => match tie
                .node()
                .and_then(|node| siblings.get(&(node, &reached.held)))
            {
                Some(dest) => self.move_to(tie, dest, None),
                None if stands => FollowStep::Stays,
                None => FollowStep::Asks,
            },
            (Some(_), true) if reached.to == reached.held => FollowStep::Stays,
            (Some(cell), true) => self.move_to(tie, &reached.to, Some(cell.clone())),
            (Some(_), false) => match &reached.winner {
                Some(winner) => self.move_to(tie, winner.path, Some(winner.item.clone())),
                None => FollowStep::Asks,
            },
        }
    }

    fn move_to(&self, tie: &Tie, to_path: &RepoPath, item: Option<Cell>) -> FollowStep {
        let Some(dest) = FileAt::of(self.after.deliverables(), to_path) else {
            return FollowStep::Asks;
        };
        match tie.moved(dest, item) {
            None => FollowStep::Asks,
            Some(target) if target == *tie => FollowStep::Stays,
            Some(target)
                if (self.after.table().entries().get(&target.key()))
                    .is_some_and(|held| target.says_more_than(&held.tie)) =>
            {
                FollowStep::Asks
            }
            Some(target) => FollowStep::Moves { to: target },
        }
    }

    fn owner_of(&self, file: &'a ReadFile, member: &CodeItem) -> Option<&'a CodeIdent> {
        let mut owners = self.owners.borrow_mut();
        let owners = owners
            .entry(std::ptr::from_ref(file))
            .or_insert_with(|| file.items().map_or_default(owners_of));
        owners.get(&std::ptr::from_ref(member)).copied()
    }

    // Whether a lost item was matched to `now`, so the code under an old name may be another item's.
    fn is_taken(&self, now: &'a CodeItem) -> Result<bool, Unreadable> {
        let key = std::ptr::from_ref(now);
        if let Some(taken) = self.taken.borrow().get(&key) {
            return Ok(*taken);
        }
        let tokens = Tokens::of(now);
        let lost = self.lost()?;
        let mut taken = false;
        for item in lost.at(lost.within_floor(now.kind(), tokens.all.len())) {
            if is_alike(item.tokens(), &tokens)
                && (self.matched_once(item.item, item.holder, item.owner)?)
                    .is_some_and(|won| std::ptr::eq(won.code, now))
            {
                taken = true;
                break;
            }
        }
        self.taken.borrow_mut().insert(key, taken);
        Ok(taken)
    }

    // Cached by `old` alone, because every caller derives `holder` and `owner` from it.
    fn matched_once(
        &self,
        old: &'a CodeItem,
        holder: Option<Holder<'_>>,
        owner: Option<&'a CodeIdent>,
    ) -> Result<Option<Winner<'a>>, Unreadable> {
        let key = std::ptr::from_ref(old);
        if let Some(found) = self.matched.borrow().get(&key) {
            return Ok(found.clone());
        }
        let found = self.matched_item_target(old, holder, owner)?;
        self.matched.borrow_mut().insert(key, found.clone());
        Ok(found)
    }

    fn matched_item_target(
        &self,
        old: &'a CodeItem,
        holder: Option<Holder<'_>>,
        owner: Option<&'a CodeIdent>,
    ) -> Result<Option<Winner<'a>>, Unreadable> {
        let fresh = self.fresh()?;
        let fits = |candidate: &&FollowCandidate<'a>| candidate_fits(old, candidate);
        // A lone new item of the same name, held alike, wins whatever its size or likeness.
        if let Some(name) = old.name() {
            let mut same_named = fresh
                .at(fresh.by_name.get(&(name, owner)).map_or(&[], Vec::as_slice))
                .filter(fits)
                .filter(|candidate| {
                    candidate.alone_named && is_held_alike(holder, candidate.holder)
                });
            if let (Some(only), None) = (same_named.next(), same_named.next()) {
                return Ok(only.winner());
            }
        }
        let old_tokens = Tokens::of(old);
        if old_tokens.all.len() <= LEAST_TOKENS {
            return Ok(None);
        }
        let window = fresh.within_floor(old.kind(), old_tokens.all.len());
        let among = fresh.at(window).filter(fits);
        Ok(one_match(&old_tokens, among).and_then(FollowCandidate::winner))
    }

    fn fresh(&self) -> Result<&Unpaired<'a>, Unreadable> {
        if let Some(fresh) = self.fresh.get() {
            return Ok(fresh);
        }
        let mut all = Vec::new();
        for path in scan_paths(self.changed.iter().copied(), self.sources.keys().copied()) {
            // Compare with the rename source, so items that came with a renamed file are not new.
            let before = FileState::of(self.prior, self.rename_source_path(path))?;
            let now = FileState::of(self.after, path)?;
            all.extend(unpaired_items(path, now.file(), before.file()));
        }
        Ok(self.fresh.get_or_init(|| Unpaired::of(all)))
    }

    fn lost(&self) -> Result<&Unpaired<'a>, Unreadable> {
        if let Some(lost) = self.lost.get() {
            return Ok(lost);
        }
        let mut all = Vec::new();
        for path in scan_paths(self.changed.iter().copied(), self.renamed.keys().copied()) {
            let to = self.renamed.get(path).copied().unwrap_or(path);
            let before = FileState::of(self.prior, path)?;
            let now = FileState::of(self.after, to)?;
            all.extend(unpaired_items(path, before.file(), now.file()));
        }
        Ok(self.lost.get_or_init(|| Unpaired::of(all)))
    }
}

fn unpaired_items<'f>(
    path: &'f RepoPath,
    file: Option<&'f ReadFile>,
    beside: Option<&ReadFile>,
) -> Vec<FollowCandidate<'f>> {
    let Some((file, items)) = file.and_then(|file| Some((file, file.items()?))) else {
        return Vec::new();
    };
    let owners = owners_of(items);
    (items.every())
        .filter_map(|item| {
            let symbol = item.symbol()?;
            if !item.kind().facts::<Followable>().0 {
                return None;
            }
            let name = ItemName::from(symbol.clone());
            // Skip a shadowed item, which its own symbol does not lead back to.
            if !std::ptr::eq(file.item(&name)?.code()?, item) {
                return None;
            }
            let other = beside.and_then(|beside| beside.item(&name));
            let is_paired = (other.as_ref())
                .and_then(ReadItem::code)
                .is_some_and(|other| is_same_code(other, item));
            (!is_paired).then(|| FollowCandidate {
                path,
                item,
                symbol,
                holder: items.holder(symbol),
                owner: owners.get(&std::ptr::from_ref(item)).copied(),
                alone_named: other.is_none(),
                token_len: item.tokens().count(),
                tokens: OnceCell::new(),
            })
        })
        .collect()
}

fn is_same_code(one: &CodeItem, other: &CodeItem) -> bool {
    one.fingerprint() == other.fingerprint() || is_alike(&Tokens::of(one), &Tokens::of(other))
}

fn is_alike(one: &Tokens<'_>, other: &Tokens<'_>) -> bool {
    kept_share(one, other, Ratio::STRONG).is_some_and(|share| share >= Ratio::STRONG)
}

fn is_held_alike(one: Option<Holder<'_>>, other: Option<Holder<'_>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one.is_one(&other),
        (None, None) => true,
        _ => false,
    }
}

fn whole_file_sibling_dest<'r>(siblings: &[&'r Reached<'_>]) -> Option<&'r RepoPath> {
    let (first, rest) = siblings.split_first()?;
    let dest = first.dest()?;
    let shared = rest.iter().all(|sibling| sibling.dest() == Some(dest));
    (shared && *dest != first.held).then_some(dest)
}

fn is_followed_tie(tie: &Tie) -> bool {
    tie.file().is_some()
        && (tie.role().code_role().is_some() || matches!(tie.holder(), TieHolder::Nothing { .. }))
}

fn is_rust_source(path: &RepoPath) -> bool {
    path.extension() == Some("rs")
}

fn scan_paths<'p>(
    changed: impl Iterator<Item = &'p RepoPath>,
    renamed: impl Iterator<Item = &'p RepoPath>,
) -> BTreeSet<&'p RepoPath> {
    (changed.chain(renamed))
        .filter(|path| is_rust_source(path))
        .collect()
}

// Test code may move out of tests, but other code never moves into them.
fn candidate_fits(old: &CodeItem, candidate: &FollowCandidate<'_>) -> bool {
    candidate.item.kind() == old.kind() && (old.test() || !candidate.item.test())
}

fn one_match<'a, 'b>(
    old_tokens: &Tokens<'_>,
    among: impl Iterator<Item = &'b FollowCandidate<'a>>,
) -> Option<&'b FollowCandidate<'a>> {
    let (mut best, mut next): (Option<(&FollowCandidate<'a>, Ratio)>, Ratio) = (None, Ratio::ZERO);
    for candidate in among {
        let Some(score) = kept_share(old_tokens, candidate.tokens(), next.max(Ratio::FLOOR)) else {
            continue;
        };
        // A tie for best raises `next` to the top score, so neither candidate wins.
        match best {
            Some((_, top)) if score <= top => next = next.max(score),
            Some((_, top)) => {
                next = next.max(top);
                best = Some((candidate, score));
            }
            None => best = Some((candidate, score)),
        }
    }
    let (winner, top) = best?;
    (top >= Ratio::STRONG && top.clear_above(next)).then_some(winner)
}

fn kept_share(left: &Tokens<'_>, right: &Tokens<'_>, least: Ratio) -> Option<Ratio> {
    let longer = left.all.len().max(right.all.len());
    // Cheap upper bounds on the share, checked to skip the edit distance.
    if Ratio::new(left.all.len().min(right.all.len()), longer) < least
        || Ratio::new(left.shared(right), longer) < least
    {
        return None;
    }
    let (left, right) = (left.all.as_slice(), right.all.as_slice());
    // Trimming the common start and end leaves the distance unchanged.
    let same = |pairs: &mut dyn Iterator<Item = bool>| pairs.take_while(|same| *same).count();
    let begun = same(&mut left.iter().zip(right).map(|(l, r)| l == r));
    let (left, right) = (left.get(begun..)?, right.get(begun..)?);
    let ended = same(
        &mut left
            .iter()
            .rev()
            .zip(right.iter().rev())
            .map(|(l, r)| l == r),
    );
    let left = left.get(..left.len() - ended)?;
    let right = right.get(..right.len() - ended)?;
    Some(Ratio::new(
        longer.saturating_sub(distance(left, right)),
        longer,
    ))
}
