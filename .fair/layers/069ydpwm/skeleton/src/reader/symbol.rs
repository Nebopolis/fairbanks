//! An item's identity: its symbol within its file, which the reader builds
//! once from the item's place, and its key across a code root, the file and
//! the symbol. Text becomes a symbol in one place, through [`ReadFile::find`]
//! or `FromStr`.
//!
//! [`ReadFile::find`]: crate::ReadFile::find

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use fair_base::{Cell, RepoPath, SavedWord, Unparsed, Word};
use serde::{Deserialize, Serialize};

use super::{CodeIdent, CodeItem};

/// An item's name within its file: the steps of its owners (a module, a
/// type, an impl, a function whose body declares it, a macro whose input
/// holds it) and its own step. Only the reader builds one from code, and
/// text is read as one by [`ReadFile::find`].
///
/// `Display` is its one spelling: the steps joined by `::`, such as
/// `tests::a_test` or `Spec::new`. An inherent impl's step is its type as
/// written, keeping the arguments that are not the impl's own parameters, as
/// in `Opened<u16>::params`; a trait impl's is `<Spec as From<u8>>`. An impl
/// block is `impl Spec` or `impl From<u8> for Spec`, and a macro call whose
/// input names no item is `kinds!`. Steps part at a `::` outside brackets,
/// and an impl block's step runs to the end.
///
/// [`ReadFile::find`]: crate::ReadFile::find
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, SavedWord)]
pub struct Symbol {
    /// The steps of its owners, which every member of one owner shares.
    owners: Arc<[Step]>,
    own: Step,
}

/// One step of a symbol.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Step {
    /// An item by its name, or an inherent impl that owns an item by its
    /// type.
    Name(StepName),
    /// A trait impl that owns an item: its type, and its trait as written.
    As {
        /// The type.
        ty: StepName,
        /// The trait.
        tr: Box<str>,
    },
    /// An impl block: its type, its trait as written for a trait impl, and
    /// its occurrence among impls of the same type and trait in its owner
    /// (0 for the first).
    Impl {
        /// The type.
        ty: StepName,
        /// The trait.
        tr: Option<Box<str>>,
        /// 0 for the first impl of this type and trait in its owner, 1 for the second, and so on.
        nth: u32,
    },
    /// A macro call whose input names no item, by the macro's name.
    Macro(Box<str>),
}

/// A name or a type as a step holds it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum StepName {
    /// A word, an item's name or a path type's last, with whether it was
    /// written as a raw `r#` identifier and any arguments written after it.
    Word {
        /// The normalized identifier.
        word: CodeIdent,
        /// Whether the source wrote a `r#` prefix.
        raw: bool,
        /// The arguments between its brackets, as written.
        args: Option<Box<str>>,
    },
    /// A type that is no word, such as a reference, a tuple or a
    /// function's type, as written.
    Written(Box<str>),
}

/// How a written symbol names an item's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Fit {
    /// It is the item's symbol.
    Exact,
    /// It is the item's symbol as code names the item through a type: each
    /// trait impl's step as its type's name, and an inherent impl's
    /// arguments dropped.
    Typed,
    /// The item's steps, as written or through a type, end with it.
    Ends,
    /// Same depth as the item, with at least one trait impl step matched by compatible trait path
    /// suffix or `std`/`core`/`alloc` root equivalence (for example `fmt::Display` vs `Display`).
    TraitPath,
    /// Suffix match with at least one trait impl step matched by compatible trait path.
    EndsTraitPath,
}

/// An item's stable name across a code root: its file and its symbol. Items
/// a file declares twice under one symbol, such as behind `cfg`, share a
/// key. It is saved as its file's path and its symbol's spelling.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct ItemKey {
    path: RepoPath,
    symbol: Symbol,
}

impl Symbol {
    /// The symbol of the step `own` under `owners`.
    pub(crate) fn new(owners: Arc<[Step]>, own: Step) -> Symbol {
        todo!()
    }

    /// The steps of its members' owners: its owners' and its own.
    pub(crate) fn owning(owners: &[Step], own: Step) -> Arc<[Step]> {
        todo!()
    }

    /// Its own identifier: an item's, or for an impl block the identifier of
    /// the type it implements when that type is a word. None for a written
    /// non-word impl target or a macro call.
    #[must_use]
    pub fn name(&self) -> Option<&CodeIdent> {
        todo!()
    }

    /// Whether a trait impl owns it, so code names it through the trait and not by a path of its own.
    #[must_use]
    pub fn in_trait_impl(&self) -> bool {
        todo!()
    }

    /// The symbol of its member carrying the same own step as `member` (preserving raw identifiers).
    pub(crate) fn with_member_step(&self, member: &Symbol) -> Symbol {
        todo!()
    }

    /// The symbol of the member `name` of its type's impl of the trait `tr`,
    /// beside it. None when its own step is no name.
    pub(crate) fn trait_member(&self, tr: &str, name: &str) -> Option<Symbol> {
        todo!()
    }

    /// How `written` names this symbol, or `None` when it does not.
    pub(crate) fn fit(&self, written: &Symbol) -> Option<Fit> {
        todo!()
    }

    /// Compatible trait-path match for macro-generated impl items, where the call site does not
    /// spell the macro's internal trait path qualifier (for example `std::fmt::Display` vs
    /// `fmt::Display` or `Display`). Hand-written items do not use this fallback so a trait path
    /// edit in source invalidates stale ties.
    pub(crate) fn fit_trait_path(&self, written: &Symbol) -> Option<Fit> {
        todo!()
    }

    /// The words of its steps as code names an item through each, a type by
    /// its word: what a symbol written through a type spells of this one.
    pub(crate) fn typed_words(&self) -> Vec<String> {
        todo!()
    }

    /// The words of its steps as written, which name an item through a type
    /// when they are another symbol's [`Symbol::typed_words`].
    pub(crate) fn written_words(&self) -> Vec<String> {
        todo!()
    }

    /// Whether `self` and `other` name the same member of the same type, regardless of enclosing modules or how a trait path is spelled.
    #[must_use]
    pub fn same_member(&self, other: &Symbol) -> bool {
        todo!()
    }

    /// Sets the occurrence number of an impl block's symbol.
    pub(crate) fn set_impl_nth(&mut self, nth: u32) {
        todo!()
    }

    /// Whether this symbol names an impl block.
    pub(crate) fn is_impl(&self) -> bool {
        todo!()
    }

    /// Its steps, its owners' then its own.
    fn steps(&self) -> impl DoubleEndedIterator<Item = &Step> {
        todo!()
    }
}

impl fair_base::Word for Symbol {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

/// The symbol `Display` spells.
impl FromStr for Symbol {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<Symbol, Unparsed> {
        todo!()
    }
}

impl FromStr for Step {
    type Err = Unparsed;

    /// The step one part of a symbol's spelling writes.
    fn from_str(text: &str) -> Result<Step, Unparsed> {
        todo!()
    }
}

impl Step {
    /// The impl block `block` writes after `impl `: `T`, `Tr for T`, or either with `#n` for a later impl of the same type and trait.
    fn impl_block(block: &str) -> Option<Step> {
        todo!()
    }

    /// The step as written.
    fn written(&self) -> Cow<'_, str> {
        todo!()
    }

    /// The step as code names an item through it: a type by its word.
    fn path_word(&self) -> Cow<'_, str> {
        todo!()
    }

    /// Whether `self` matches `written` either verbatim or with a compatible trait path on a trait
    /// impl step (suffix match or `std`/`core`/`alloc` root equivalence, never conflicting module
    /// qualifiers like `a::Render` vs `b::Render`).
    fn compatible_trait_step(&self, written: &Step) -> bool {
        todo!()
    }
}

/// Splits a trait path into `::`-separated segments outside angle brackets (so `std::convert::From<a::B>`
/// yields `["std", "convert", "From<a::B>"]`).
fn split_trait_segments(tr: &str) -> Vec<&str> {
    todo!()
}

/// Drops a leading `std`, `core`, or `alloc` root segment when more segments follow, so
/// `std::fmt::Display` and `core::fmt::Display` compare compatibly.
fn strip_std_root<'a>(segs: &'a [&'a str]) -> &'a [&'a str] {
    todo!()
}

/// Whether two trait paths can name the same trait: one is a path suffix of the other, or they
/// agree after stripping a leading `std`/`core`/`alloc` root. Conflicting qualifiers such as
/// `a::Render` vs `b::Render` or `From<a::B>` vs `From<c::B>` return `false`.
fn trait_paths_compatible(left: &str, right: &str) -> bool {
    todo!()
}

impl StepName {
    /// The name or type the reader read as `name`, with the arguments
    /// `args` written after it: a word with them, or a type that is no word
    /// as written, which takes no arguments apart.
    pub(crate) fn new(name: &str, args: Option<String>) -> StepName {
        todo!()
    }

    /// The identifier when this step is a word.
    fn ident(&self) -> Option<&CodeIdent> {
        todo!()
    }

    /// The word code names an item through it by, or a written type whole.
    fn path_word(&self) -> Cow<'_, str> {
        todo!()
    }
}

/// The name or type `text` spells: a word, with what its brackets hold
/// when they close the text, or else a type as written.
impl From<&str> for StepName {
    fn from(text: &str) -> StepName {
        todo!()
    }
}

/// The step as written, with its trait and a macro's name as the code wrote them.
impl Word for Step {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

/// The name, with its arguments as written, or the written type.
impl Word for StepName {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

/// Whether `text` is one word, as a name is.
fn is_word(text: &str) -> bool {
    todo!()
}

/// Where `pattern` starts in `text` outside any bracket, in order. An
/// arrow's `>` closes nothing.
fn top_level<'t>(text: &'t str, pattern: &'t str) -> impl Iterator<Item = usize> + 't {
    todo!()
}

impl ItemKey {
    /// The key of the item of `symbol` in the file at `path`.
    #[must_use]
    pub fn new(path: RepoPath, symbol: Symbol) -> ItemKey {
        todo!()
    }

    /// The key of the member `member` of this item, in the same file, where `member` has a symbol.
    #[must_use]
    pub fn member(&self, member: &CodeItem) -> Option<ItemKey> {
        todo!()
    }

    /// The file's repository path.
    #[must_use]
    pub fn path(&self) -> &RepoPath {
        todo!()
    }

    /// The item's symbol.
    #[must_use]
    pub fn symbol(&self) -> &Symbol {
        todo!()
    }

    /// Its symbol's spelling as a cell, which [`ReadFile::find`] reads back.
    /// `None` where the spelling holds a tab or a line break, which no cell
    /// holds.
    ///
    /// [`ReadFile::find`]: crate::ReadFile::find
    #[must_use]
    pub fn cell(&self) -> Option<Cell> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::testing;

    /// A row stores a symbol as its spelling, so every symbol the reader
    /// makes reads back as itself: the forms with brackets, arrows,
    /// lifetimes, tuples and paths inside a step, and a step's count.
    #[test]
    fn every_symbol_the_reader_makes_reads_back_as_itself() {
        todo!()
    }

    #[test]
    fn symbol_and_step_reject_invalid_text_with_unparsed() {
        todo!()
    }

    #[test]
    fn symbol_fit_matches_compatible_trait_paths_without_conflicting_qualifiers_or_inverting_ends()
    {
        todo!()
    }
}
