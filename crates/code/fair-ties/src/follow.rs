use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, Fails as _, Has, NodeKey, Rename, RepoPath, Unreadable, distance};
use fair_code::{
    CodeIdent, CodeItem, CodeToken, ItemKey, ItemKind, ItemName, ReadFile, Symbol, item_kind,
};

use crate::at::{DeliverableDirs, FileAt};
use crate::declared::TiedParts;
use crate::tie::{Tie, TieHolder};

const LEAST_TOKENS: usize = 20;

pub(crate) const HEADING_FOLLOW_RULE: &str =
    "starts with the old heading, or changes at most a third of it";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MovedRow {
    pub(crate) was: Tie,
    pub(crate) now: Tie,
}

/// Rows moved by a commit and rows left without a single clear destination.
///
/// Returned by [`CommitSpan::follow`]. Rows that stay in place are omitted from both lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moves {
    moved: Vec<MovedRow>,
    /// Rows whose target moved or disappeared without a single clear destination.
    pub asked: Vec<Tie>,
}

impl Moves {
    /// Returns moves that hold no row.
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

    /// Returns each moved row as the tie it was and the tie it becomes.
    pub fn moved_pairs(&self) -> impl Iterator<Item = (&Tie, &Tie)> {
        self.moved.iter().map(|row| (&row.was, &row.now))
    }

    pub(crate) fn moved(&self) -> impl Iterator<Item = &MovedRow> {
        self.moved.iter()
    }
}

/// One commit seen as the revision before it, the revision after it, and its renames and changed files.
#[derive(Clone, Copy)]
pub struct CommitSpan<'a> {
    prior: TiedParts<'a>,
    after: TiedParts<'a>,
    renames: &'a [Rename],
    changed: &'a [RepoPath],
}

impl<'a> CommitSpan<'a> {
    /// Gathers a commit's two revisions with the files it renamed and changed.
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

    /// Follows the commit's rows to their new locations.
    ///
    /// Only code rows and unassigned item rows that hold the same link in both tables are followed, ignoring recorder, stamp, and reason. Moved rows keep the recorder and reason from `after`. Duplicate entries in `renames` keep the first mapping for each source path and for each destination path. Rows in untouched files, rows not standing in `prior`, and rows whose target file fails to read with a file-level error stay where they are.
    ///
    /// A whole-file row that was not renamed to a standing file also follows when every followed sibling item row of its node in that file agrees on one new destination file. Rows whose destination falls outside every deliverable in `after`, or cannot form a valid moved tie, are returned in [`Moves::asked`].
    ///
    /// Missing items are matched against newly appearing `.rs` items of the same kind in changed or renamed-to files, excluding variants, `impl` blocks, modules, `extern` blocks, `use` items, and other unclassified items. Shadowed symbols and items already present at the file's prior path are skipped. Non-test items never match test items. A unique same-named candidate wins regardless of token count. Otherwise, matching requires more than 20 tokens and a single candidate scoring at least 4/5 by normalized edit distance and leading the next candidate by at least 1/20.
    ///
    /// # Errors
    ///
    /// Returns `Unreadable` when reading fails for a cause beyond a single file.
    pub fn follow(&self) -> Result<Moves, Unreadable> {
        let span = Span::of(self);
        let prior_rows = self.prior.table().entries();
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

struct Reached {
    held: RepoPath,
    to: RepoPath,
    stands: bool,
    winner: Option<Winner>,
}

impl Reached {
    fn dest(&self) -> Option<&RepoPath> {
        match &self.winner {
            _ if self.stands => (self.to != self.held).then_some(&self.to),
            Some(winner) => Some(&winner.path),
            None => None,
        }
    }
}

#[derive(Clone)]
struct Winner {
    path: RepoPath,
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
    token_len: usize,
    tokens: OnceCell<Vec<CodeToken<'f>>>,
}

impl<'f> FollowCandidate<'f> {
    fn tokens(&self) -> &[CodeToken<'f>] {
        self.tokens.get_or_init(|| self.item.tokens().collect())
    }

    fn winner(&self) -> Option<Winner> {
        let item = ItemKey::new(self.path.clone(), self.symbol.clone()).cell()?;
        Some(Winner {
            path: self.path.clone(),
            item,
        })
    }
}

#[derive(Default)]
struct Appeared<'f> {
    all: Vec<FollowCandidate<'f>>,
    by_name: BTreeMap<&'f CodeIdent, Vec<usize>>,
    by_kind: BTreeMap<ItemKind, Vec<usize>>,
}

impl<'f> Appeared<'f> {
    fn at<'s>(&'s self, indices: &'s [usize]) -> impl Iterator<Item = &'s FollowCandidate<'f>> {
        indices.iter().filter_map(|at| self.all.get(*at))
    }

    fn within_floor(&self, kind: ItemKind, len: usize) -> &[usize] {
        // Slicing by binary search is sound only because `appeared_items` sorts each kind by token count.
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

// Exact fraction, so similarity thresholds avoid floating-point drift.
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
    scan: BTreeSet<&'a RepoPath>,
    appeared: OnceCell<Appeared<'a>>,
    matched: RefCell<BTreeMap<(RepoPath, Cell), Option<Winner>>>,
}

impl<'a> Span<'a> {
    fn of(span: &CommitSpan<'a>) -> Span<'a> {
        let mut renamed = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for rename in span.renames {
            // Duplicate rename entries keep the first mapping for each source and destination.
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
            scan: scan_paths(span.changed, span.renames),
            appeared: OnceCell::new(),
            matched: RefCell::new(BTreeMap::new()),
        }
    }

    fn rename_source_path(&self, to: &'a RepoPath) -> &'a RepoPath {
        self.sources.get(to).copied().unwrap_or(to)
    }

    fn place(&self, tie: &Tie) -> Result<Option<Reached>, Unreadable> {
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
        if matches!(now, FileState::Unreadable) {
            // A file-level read failure leaves the row untouched instead of asking for a destination.
            return Ok(None);
        }
        let stands = now.stands(item);
        let winner = match item {
            Some(cell) if !stands => self.matched_once(&held, was, cell)?,
            _ => None,
        };
        Ok(Some(Reached {
            held,
            to,
            stands,
            winner,
        }))
    }

    fn step(
        &self,
        tie: &Tie,
        place: Option<&Reached>,
        siblings: &BTreeMap<SiblingKey<'_>, &RepoPath>,
    ) -> FollowStep {
        let Some(reached) = place else {
            return FollowStep::Stays;
        };
        match (tie.item(), reached.stands) {
            (None, true) if reached.to != reached.held => self.move_to(tie, &reached.to, None),
            // A whole-file row still standing in its file still follows when every sibling item row agrees on one destination.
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
                Some(winner) => self.move_to(tie, &winner.path, Some(winner.item.clone())),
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
            Some(target) => FollowStep::Moves { to: target },
        }
    }

    fn matched_once(
        &self,
        held: &RepoPath,
        was: FileState<'a>,
        item: &Cell,
    ) -> Result<Option<Winner>, Unreadable> {
        // Rows that tie one item share this scan, so each held file and item scores candidates once.
        let key = (held.clone(), item.clone());
        if let Some(found) = self.matched.borrow().get(&key) {
            return Ok(found.clone());
        }
        let found = self.matched_item_target(was, item)?;
        self.matched.borrow_mut().insert(key, found.clone());
        Ok(found)
    }

    fn matched_item_target(
        &self,
        was: FileState<'a>,
        item: &Cell,
    ) -> Result<Option<Winner>, Unreadable> {
        let Some(old) = was.source_item(item) else {
            return Ok(None);
        };
        let appeared = self.appeared()?;
        let fits = |candidate: &&FollowCandidate<'a>| candidate_fits(old, candidate);
        if let Some(name) = old.name() {
            let mut same_named = appeared
                .at(appeared.by_name.get(name).map_or(&[], Vec::as_slice))
                .filter(fits);
            if let (Some(only), None) = (same_named.next(), same_named.next()) {
                // A unique same-named candidate wins regardless of token count or similarity.
                return Ok(only.winner());
            }
        }
        let old_tokens: Vec<CodeToken<'a>> = old.tokens().collect();
        if old_tokens.len() <= LEAST_TOKENS {
            return Ok(None);
        }
        let window = appeared.within_floor(old.kind(), old_tokens.len());
        let among = appeared.at(window).filter(fits);
        Ok(one_match(&old_tokens, among).and_then(FollowCandidate::winner))
    }

    fn appeared(&self) -> Result<&Appeared<'a>, Unreadable> {
        if let Some(appeared) = self.appeared.get() {
            return Ok(appeared);
        }
        let appeared = self.appeared_items()?;
        Ok(self.appeared.get_or_init(|| appeared))
    }

    fn appeared_items(&self) -> Result<Appeared<'a>, Unreadable> {
        let mut appeared = Appeared::default();
        for after_path in self.scan.iter().copied() {
            // Compare against the rename source path so items carried by a renamed file are not treated as new.
            let before = FileState::of(self.prior, self.rename_source_path(after_path))?.file();
            let Some(file) = FileState::of(self.after, after_path)?.file() else {
                continue;
            };
            let Some(items) = file.items() else {
                continue;
            };
            for item in items.every() {
                let Some(symbol) = item.symbol() else {
                    continue;
                };
                if !item.kind().facts::<Followable>().0 {
                    continue;
                }
                let name = ItemName::from(symbol.clone());
                // Skip shadowed symbols that do not resolve back to this item, and symbols already present before the commit.
                let named_so = (file.item(&name).and_then(|found| found.code()))
                    .is_some_and(|found| std::ptr::eq(found, item));
                if !named_so || before.is_some_and(|before| before.item(&name).is_some()) {
                    continue;
                }
                let at = appeared.all.len();
                if let Some(ident) = item.name() {
                    appeared.by_name.entry(ident).or_default().push(at);
                }
                appeared.by_kind.entry(item.kind()).or_default().push(at);
                appeared.all.push(FollowCandidate {
                    path: after_path,
                    item,
                    symbol,
                    token_len: item.tokens().count(),
                    tokens: OnceCell::new(),
                });
            }
        }
        let Appeared { all, by_kind, .. } = &mut appeared;
        for indices in by_kind.values_mut() {
            indices.sort_by_key(|at| all.get(*at).map_or(0, |candidate| candidate.token_len));
        }
        Ok(appeared)
    }
}

fn whole_file_sibling_dest<'r>(siblings: &[&'r Reached]) -> Option<&'r RepoPath> {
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

fn scan_paths<'p>(changed: &'p [RepoPath], renames: &'p [Rename]) -> BTreeSet<&'p RepoPath> {
    (changed.iter())
        .chain(renames.iter().map(|rename| &rename.to))
        .filter(|path| is_rust_source(path))
        .collect()
}

fn candidate_fits(old: &CodeItem, candidate: &FollowCandidate<'_>) -> bool {
    candidate.item.kind() == old.kind() && (old.test() || !candidate.item.test())
}

fn one_match<'a, 'b>(
    old_tokens: &[CodeToken<'_>],
    among: impl Iterator<Item = &'b FollowCandidate<'a>>,
) -> Option<&'b FollowCandidate<'a>> {
    let (mut best, mut next): (Option<(&FollowCandidate<'a>, Ratio)>, Ratio) = (None, Ratio::ZERO);
    for candidate in among {
        let Some(score) = kept_share(old_tokens, candidate.tokens(), next.max(Ratio::FLOOR)) else {
            continue;
        };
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
    // Ties set `next` equal to `top`, which fails `clear_above` and leaves the move ambiguous.
    (top >= Ratio::STRONG && top.clear_above(next)).then_some(winner)
}

// Returns None when length difference alone rules out `least`, skipping edit distance.
fn kept_share(left: &[CodeToken<'_>], right: &[CodeToken<'_>], least: Ratio) -> Option<Ratio> {
    let longer = left.len().max(right.len());
    if Ratio::new(left.len().min(right.len()), longer) < least {
        return None;
    }
    Some(Ratio::new(
        longer.saturating_sub(distance(left, right)),
        longer,
    ))
}
