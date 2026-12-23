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
        todo!()
    }

    /// Returns whether any row moved.
    #[must_use]
    pub fn has_moved(&self) -> bool {
        todo!()
    }

    /// Returns each moved row as the tie it was and the tie it becomes.
    pub fn moved_pairs(&self) -> impl Iterator<Item = (&Tie, &Tie)> {
        std::iter::from_fn(|| todo!())
    }

    pub(crate) fn moved(&self) -> impl Iterator<Item = &MovedRow> {
        std::iter::from_fn(|| todo!())
    }
}

/// One commit seen as the revision before it, the revision after it, and its renames and changed files.
#[derive(Clone, Copy)]
pub struct CommitSpan<'a> {
    pub(crate) prior: TiedParts<'a>,
    pub(crate) after: TiedParts<'a>,
    pub(crate) renames: &'a [Rename],
    pub(crate) changed: &'a [RepoPath],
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
        todo!()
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
        todo!()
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
        todo!()
    }
}

#[derive(Clone)]
struct Winner {
    path: RepoPath,
    item: Cell,
}

#[derive(Clone, Copy)]
pub(crate) enum FileState<'f> {
    Missing,
    Unreadable,
    Code(&'f ReadFile),
}

impl<'f> FileState<'f> {
    fn of(parts: TiedParts<'f>, path: &RepoPath) -> Result<FileState<'f>, Unreadable> {
        todo!()
    }

    fn file(self) -> Option<&'f ReadFile> {
        todo!()
    }

    fn stands(self, item: Option<&Cell>) -> bool {
        todo!()
    }

    fn source_item(self, item: &Cell) -> Option<&'f CodeItem> {
        todo!()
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

pub(crate) struct FollowCandidate<'f> {
    path: &'f RepoPath,
    item: &'f CodeItem,
    symbol: &'f Symbol,
    token_len: usize,
    tokens: OnceCell<Vec<CodeToken<'f>>>,
}

impl<'f> FollowCandidate<'f> {
    pub(crate) fn new(
        path: &'f RepoPath,
        item: &'f CodeItem,
        symbol: &'f Symbol,
        token_len: usize,
    ) -> FollowCandidate<'f> {
        todo!()
    }

    fn tokens(&self) -> &[CodeToken<'f>] {
        todo!()
    }

    fn winner(&self) -> Option<Winner> {
        todo!()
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
        std::iter::from_fn(|| todo!())
    }

    fn within_floor(&self, kind: ItemKind, len: usize) -> &[usize] {
        todo!()
    }
}

// Exact fraction, so similarity thresholds avoid floating-point drift.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ratio {
    num: u128,
    den: u128,
}

impl Ratio {
    const ZERO: Ratio = Ratio { num: 0, den: 1 };
    const STRONG: Ratio = Ratio { num: 4, den: 5 };
    const CLEAR: Ratio = Ratio { num: 1, den: 20 };
    const FLOOR: Ratio = Ratio { num: 3, den: 4 };

    fn new(num: usize, den: usize) -> Ratio {
        todo!()
    }

    fn clear_above(self, other: Ratio) -> bool {
        todo!()
    }
}

impl Ord for Ratio {
    fn cmp(&self, other: &Ratio) -> Ordering {
        todo!()
    }
}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Ratio) -> Option<Ordering> {
        todo!()
    }
}

pub(crate) struct Span<'a> {
    pub(crate) prior: TiedParts<'a>,
    pub(crate) after: TiedParts<'a>,
    prior_dirs: DeliverableDirs,
    renamed: BTreeMap<&'a RepoPath, &'a RepoPath>,
    sources: BTreeMap<&'a RepoPath, &'a RepoPath>,
    pub(crate) changed: BTreeSet<&'a RepoPath>,
    scan: BTreeSet<&'a RepoPath>,
    appeared: OnceCell<Appeared<'a>>,
    matched: RefCell<BTreeMap<(RepoPath, Cell), Option<Winner>>>,
}

impl<'a> Span<'a> {
    pub(crate) fn of(span: &CommitSpan<'a>) -> Span<'a> {
        todo!()
    }

    pub(crate) fn renames(&self) -> &BTreeMap<&'a RepoPath, &'a RepoPath> {
        todo!()
    }

    fn rename_source_path(&self, to: &'a RepoPath) -> &'a RepoPath {
        todo!()
    }

    fn place(&self, tie: &Tie) -> Result<Option<Reached>, Unreadable> {
        todo!()
    }

    fn step(
        &self,
        tie: &Tie,
        place: Option<&Reached>,
        siblings: &BTreeMap<SiblingKey<'_>, &RepoPath>,
    ) -> FollowStep {
        todo!()
    }

    fn move_to(&self, tie: &Tie, to_path: &RepoPath, item: Option<Cell>) -> FollowStep {
        todo!()
    }

    fn matched_once(
        &self,
        held: &RepoPath,
        was: FileState<'a>,
        item: &Cell,
    ) -> Result<Option<Winner>, Unreadable> {
        todo!()
    }

    fn matched_item_target(
        &self,
        was: FileState<'a>,
        item: &Cell,
    ) -> Result<Option<Winner>, Unreadable> {
        todo!()
    }

    fn appeared(&self) -> Result<&Appeared<'a>, Unreadable> {
        todo!()
    }

    fn appeared_items(&self) -> Result<Appeared<'a>, Unreadable> {
        todo!()
    }
}

fn whole_file_sibling_dest<'r>(siblings: &[&'r Reached]) -> Option<&'r RepoPath> {
    todo!()
}

pub(crate) fn is_followed_tie(tie: &Tie) -> bool {
    todo!()
}

pub(crate) fn is_rust_source(path: &RepoPath) -> bool {
    todo!()
}

pub(crate) fn scan_paths<'p>(
    changed: &'p [RepoPath],
    renames: &'p [Rename],
) -> BTreeSet<&'p RepoPath> {
    todo!()
}

pub(crate) fn candidate_fits(old: &CodeItem, candidate: &FollowCandidate<'_>) -> bool {
    todo!()
}

pub(crate) fn one_match<'a, 'b>(
    old_tokens: &[CodeToken<'_>],
    among: impl Iterator<Item = &'b FollowCandidate<'a>>,
) -> Option<&'b FollowCandidate<'a>> {
    todo!()
}

// Returns None when length difference alone rules out `least`, skipping edit distance.
pub(crate) fn kept_share(
    left: &[CodeToken<'_>],
    right: &[CodeToken<'_>],
    least: Ratio,
) -> Option<Ratio> {
    todo!()
}
