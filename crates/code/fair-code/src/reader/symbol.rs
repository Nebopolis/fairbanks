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

/// The type whose impl or trait holds an item, as [`CodeItems::holder`] gives it.
///
/// [`CodeItems::holder`]: crate::CodeItems::holder
#[derive(Clone, Copy, Debug)]
pub struct Holder<'s> {
    ty: &'s StepName,
    /// The trait's own name, without the path before it, in a trait's impl.
    tr: Option<&'s str>,
}

impl Holder<'_> {
    /// Whether both are one type, whatever modules hold it, and one trait where both are a trait's impl.
    #[must_use]
    pub fn is_one(&self, other: &Holder<'_>) -> bool {
        self.ty == other.ty && self.tr.zip(other.tr).is_none_or(|(one, two)| one == two)
    }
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
        Symbol { owners, own }
    }

    /// The steps of its members' owners: its owners' and its own.
    pub(crate) fn owning(owners: &[Step], own: Step) -> Arc<[Step]> {
        owners.iter().cloned().chain([own]).collect()
    }

    /// Its own identifier: an item's, or for an impl block the identifier of
    /// the type it implements when that type is a word. None for a written
    /// non-word impl target or a macro call.
    #[must_use]
    pub fn name(&self) -> Option<&CodeIdent> {
        match &self.own {
            Step::Name(named) | Step::As { ty: named, .. } | Step::Impl { ty: named, .. } => {
                named.ident()
            }
            Step::Macro(_) => None,
        }
    }

    /// Whether a trait impl owns it, so code names it through the trait and not by a path of its own.
    #[must_use]
    pub fn in_trait_impl(&self) -> bool {
        matches!(self.owners.last(), Some(Step::As { .. }))
    }

    /// The symbol of its member carrying the same own step as `member` (preserving raw identifiers).
    pub(crate) fn with_member_step(&self, member: &Symbol) -> Symbol {
        let owners = Symbol::owning(&self.owners, self.own.clone());
        Symbol::new(owners, member.own.clone())
    }

    /// The symbol of the member `name` of its type's impl of the trait `tr`,
    /// beside it. None when its own step is no name.
    pub(crate) fn trait_member(&self, tr: &str, name: &str) -> Option<Symbol> {
        let Step::Name(ty) = &self.own else {
            return None;
        };
        let owners = Symbol::owning(
            &self.owners,
            Step::As {
                ty: ty.clone(),
                tr: tr.into(),
            },
        );
        Some(Symbol::new(owners, Step::Name(StepName::new(name, None))))
    }

    /// How `written` names this symbol, or `None` when it does not.
    pub(crate) fn fit(&self, written: &Symbol) -> Option<Fit> {
        if self == written {
            return Some(Fit::Exact);
        }
        let ends = |word: fn(&Step) -> Cow<'_, str>| {
            let mut mine = self.steps().rev();
            (written.steps().rev()).all(|w| mine.next().is_some_and(|m| word(m) == w.written()))
        };
        let typed = ends(Step::path_word);
        if typed && self.owners.len() == written.owners.len() {
            return Some(Fit::Typed);
        }
        (typed || ends(Step::written)).then_some(Fit::Ends)
    }

    /// Compatible trait-path match for macro-generated impl items, where the call site does not
    /// spell the macro's internal trait path qualifier (for example `std::fmt::Display` vs
    /// `fmt::Display` or `Display`). Hand-written items do not use this fallback so a trait path
    /// edit in source invalidates stale ties.
    pub(crate) fn fit_trait_path(&self, written: &Symbol) -> Option<Fit> {
        let mut mine = self.steps().rev();
        let compat = (written.steps().rev())
            .all(|w| mine.next().is_some_and(|m| m.compatible_trait_step(w)));
        if !compat {
            return None;
        }
        if self.owners.len() == written.owners.len() {
            Some(Fit::TraitPath)
        } else {
            Some(Fit::EndsTraitPath)
        }
    }

    /// The words of its steps as code names an item through each, a type by
    /// its word: what a symbol written through a type spells of this one.
    pub(crate) fn typed_words(&self) -> Vec<String> {
        self.steps()
            .map(|step| step.path_word().into_owned())
            .collect()
    }

    /// The words of its steps as written, which name an item through a type
    /// when they are another symbol's [`Symbol::typed_words`].
    pub(crate) fn written_words(&self) -> Vec<String> {
        self.steps()
            .map(|step| step.written().into_owned())
            .collect()
    }

    /// Whether `self` and `other` name the same member of the same type, regardless of enclosing modules or how a trait path is spelled.
    #[must_use]
    pub fn same_member(&self, other: &Symbol) -> bool {
        fn owner_ty(symbol: &Symbol) -> Option<&StepName> {
            match symbol.owners.last() {
                Some(Step::As { ty, .. } | Step::Name(ty)) => Some(ty),
                Some(Step::Impl { .. } | Step::Macro(_)) | None => None,
            }
        }
        self.own == other.own && owner_ty(self).is_some() && owner_ty(self) == owner_ty(other)
    }

    /// The type its last owner names, and the trait's own name where that is a trait's impl; for an item an impl or a trait holds.
    pub(crate) fn holder(&self) -> Option<Holder<'_>> {
        match self.owners.last()? {
            Step::As { ty, tr } => Some(Holder {
                ty,
                tr: split_trait_segments(tr).last().copied(),
            }),
            Step::Name(ty) => Some(Holder { ty, tr: None }),
            Step::Impl { .. } | Step::Macro(_) => None,
        }
    }

    /// Sets the occurrence number of an impl block's symbol.
    pub(crate) fn set_impl_nth(&mut self, nth: u32) {
        if let Step::Impl { nth: slot, .. } = &mut self.own {
            *slot = nth;
        }
    }

    /// Whether this symbol names an impl block.
    pub(crate) fn is_impl(&self) -> bool {
        matches!(self.own, Step::Impl { .. })
    }

    /// Its steps, its owners' then its own.
    fn steps(&self) -> impl DoubleEndedIterator<Item = &Step> {
        self.owners.iter().chain(std::iter::once(&self.own))
    }
}

impl fair_base::Word for Symbol {
    fn word(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| {
            for owner in self.owners.iter() {
                write!(f, "{}::", owner.word())?;
            }
            fmt::Display::fmt(&self.own.word(), f)
        })
    }
}

/// The symbol `Display` spells.
impl FromStr for Symbol {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<Symbol, Unparsed> {
        let bad = || Unparsed::new("symbol", text);
        let mut steps = Vec::new();
        let mut rest = text;
        loop {
            if rest.starts_with("impl ") {
                steps.push(rest.parse().map_err(|_| bad())?);
                break;
            }
            let Some(at) = top_level(rest, "::").next() else {
                steps.push(rest.parse().map_err(|_| bad())?);
                break;
            };
            steps.push(rest[..at].parse().map_err(|_| bad())?);
            rest = &rest[at + 2..];
        }
        let own = steps.pop().ok_or_else(bad)?;
        Ok(Symbol::new(steps.into(), own))
    }
}

impl FromStr for Step {
    type Err = Unparsed;

    /// The step one part of a symbol's spelling writes.
    fn from_str(text: &str) -> Result<Step, Unparsed> {
        let bad = || Unparsed::new("symbol step", text);
        if text.is_empty() {
            return Err(bad());
        }
        if let Some(block) = text.strip_prefix("impl ") {
            return Step::impl_block(block).ok_or_else(bad);
        }
        if let Some(inner) = text.strip_prefix('<').and_then(|t| t.strip_suffix('>'))
            && let Some(at) = top_level(inner, " as ").last()
        {
            let (ty, tr) = (&inner[..at], &inner[at + 4..]);
            return (!ty.is_empty() && !tr.is_empty())
                .then(|| Step::As {
                    ty: StepName::from(ty),
                    tr: tr.into(),
                })
                .ok_or_else(bad);
        }
        Ok(match text.strip_suffix('!') {
            Some(name) if !name.is_empty() => Step::Macro(name.into()),
            _ => Step::Name(StepName::from(text)),
        })
    }
}

impl Step {
    /// The impl block `block` writes after `impl `: `T`, `Tr for T`, or either with `#n` for a later impl of the same type and trait.
    fn impl_block(block: &str) -> Option<Step> {
        let (block, nth) = match block.rsplit_once('#') {
            Some((head, tail))
                if !tail.is_empty()
                    && !tail.starts_with('0')
                    && tail.bytes().all(|b| b.is_ascii_digit()) =>
            {
                let nth = tail.parse::<u32>().ok()?;
                (head, nth)
            }
            _ => (block, 0),
        };
        let (ty, tr) = match top_level(block, " for ").last() {
            Some(at) => (&block[at + 5..], Some(&block[..at])),
            None => (block, None),
        };
        let empty = ty.is_empty() || tr.is_some_and(str::is_empty);
        (!empty).then(|| Step::Impl {
            ty: StepName::from(ty),
            tr: tr.map(Into::into),
            nth,
        })
    }

    /// The step as written.
    fn written(&self) -> Cow<'_, str> {
        match self {
            Step::Name(StepName::Word {
                word,
                raw: false,
                args: None,
            }) => Cow::Borrowed(&word.0),
            Step::Name(_) | Step::As { .. } | Step::Impl { .. } | Step::Macro(_) => {
                Cow::Owned(self.word().to_string())
            }
        }
    }

    /// The step as code names an item through it: a type by its word.
    fn path_word(&self) -> Cow<'_, str> {
        match self {
            Step::Name(ty) | Step::As { ty, .. } => ty.path_word(),
            Step::Impl { .. } | Step::Macro(_) => Cow::Owned(self.word().to_string()),
        }
    }

    /// Whether `self` matches `written` either verbatim or with a compatible trait path on a trait
    /// impl step (suffix match or `std`/`core`/`alloc` root equivalence, never conflicting module
    /// qualifiers like `a::Render` vs `b::Render`).
    fn compatible_trait_step(&self, written: &Step) -> bool {
        if self.written() == written.written() {
            return true;
        }
        match (self, written) {
            (
                Step::As {
                    ty: own_ty,
                    tr: own_trait,
                },
                Step::As {
                    ty: req_ty,
                    tr: req_trait,
                },
            ) => own_ty == req_ty && trait_paths_compatible(own_trait, req_trait),
            (
                Step::Impl {
                    ty: own_ty,
                    tr: Some(own_trait),
                    nth: own_nth,
                },
                Step::Impl {
                    ty: req_ty,
                    tr: Some(req_trait),
                    nth: req_nth,
                },
            ) => {
                own_ty == req_ty
                    && own_nth == req_nth
                    && trait_paths_compatible(own_trait, req_trait)
            }
            _ => false,
        }
    }
}

/// Splits a trait path into `::`-separated segments outside angle brackets (so `std::convert::From<a::B>`
/// yields `["std", "convert", "From<a::B>"]`).
fn split_trait_segments(tr: &str) -> Vec<&str> {
    let mut segs = Vec::new();
    let mut start = 0;
    for at in top_level(tr, "::") {
        let seg = &tr[start..at];
        if !seg.is_empty() {
            segs.push(seg);
        }
        start = at + 2;
    }
    let tail = &tr[start..];
    if !tail.is_empty() {
        segs.push(tail);
    }
    segs
}

/// Drops a leading `std`, `core`, or `alloc` root segment when more segments follow, so
/// `std::fmt::Display` and `core::fmt::Display` compare compatibly.
fn strip_std_root<'a>(segs: &'a [&'a str]) -> &'a [&'a str] {
    match segs.split_first() {
        Some((first, rest)) if !rest.is_empty() && matches!(*first, "std" | "core" | "alloc") => {
            rest
        }
        _ => segs,
    }
}

/// Whether two trait paths can name the same trait: one is a path suffix of the other, or they
/// agree after stripping a leading `std`/`core`/`alloc` root. Conflicting qualifiers such as
/// `a::Render` vs `b::Render` or `From<a::B>` vs `From<c::B>` return `false`.
fn trait_paths_compatible(left: &str, right: &str) -> bool {
    let a = split_trait_segments(left);
    let b = split_trait_segments(right);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a.ends_with(&b) || b.ends_with(&a) {
        return true;
    }
    let a_norm = strip_std_root(&a);
    let b_norm = strip_std_root(&b);
    a_norm.ends_with(b_norm) || b_norm.ends_with(a_norm)
}

impl StepName {
    /// The name or type the reader read as `name`, with the arguments
    /// `args` written after it: a word with them, or a type that is no word
    /// as written, which takes no arguments apart.
    pub(crate) fn new(name: &str, args: Option<String>) -> StepName {
        let (bare, raw) = match name.strip_prefix("r#") {
            Some(bare) => (bare, true),
            None => (name, false),
        };
        if is_word(bare) {
            StepName::Word {
                word: CodeIdent::new(bare),
                raw,
                args: args.map(Into::into),
            }
        } else {
            StepName::Written(name.into())
        }
    }

    /// The identifier when this step is a word.
    fn ident(&self) -> Option<&CodeIdent> {
        match self {
            StepName::Word { word, .. } => Some(word),
            StepName::Written(_) => None,
        }
    }

    /// The word code names an item through it by, or a written type whole.
    fn path_word(&self) -> Cow<'_, str> {
        match self {
            StepName::Word {
                word, raw: false, ..
            } => Cow::Borrowed(&word.0),
            StepName::Word {
                word, raw: true, ..
            } => Cow::Owned(format!("r#{word}")),
            StepName::Written(ty) => Cow::Borrowed(ty),
        }
    }
}

/// The name or type `text` spells: a word, with what its brackets hold
/// when they close the text, or else a type as written.
impl From<&str> for StepName {
    fn from(text: &str) -> StepName {
        if let Some(at) = top_level(text, "<").next()
            && let Some(args) = text[at + 1..].strip_suffix('>')
        {
            let head = &text[..at];
            let (bare, raw) = match head.strip_prefix("r#") {
                Some(bare) => (bare, true),
                None => (head, false),
            };
            if is_word(bare) {
                return StepName::Word {
                    word: CodeIdent::new(bare),
                    raw,
                    args: Some(args.into()),
                };
            }
        }
        StepName::new(text, None)
    }
}

/// The step as written, with its trait and a macro's name as the code wrote them.
impl Word for Step {
    fn word(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| match self {
            Step::Name(named) => fmt::Display::fmt(&named.word(), f),
            Step::As { ty, tr } => write!(f, "<{} as {tr}>", ty.word()),
            Step::Impl {
                ty,
                tr: None,
                nth: 0,
            } => write!(f, "impl {}", ty.word()),
            Step::Impl { ty, tr: None, nth } => write!(f, "impl {}#{nth}", ty.word()),
            Step::Impl {
                ty,
                tr: Some(tr),
                nth: 0,
            } => write!(f, "impl {tr} for {}", ty.word()),
            Step::Impl {
                ty,
                tr: Some(tr),
                nth,
            } => write!(f, "impl {tr} for {}#{nth}", ty.word()),
            Step::Macro(name) => write!(f, "{name}!"),
        })
    }
}

/// The name, with its arguments as written, or the written type.
impl Word for StepName {
    fn word(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| match self {
            StepName::Word {
                word,
                raw: false,
                args: None,
            } => f.write_str(&word.0),
            StepName::Word {
                word,
                raw: true,
                args: None,
            } => write!(f, "r#{word}"),
            StepName::Word {
                word,
                raw: false,
                args: Some(args),
            } => write!(f, "{word}<{args}>"),
            StepName::Word {
                word,
                raw: true,
                args: Some(args),
            } => write!(f, "r#{word}<{args}>"),
            StepName::Written(ty) => f.write_str(ty),
        })
    }
}

/// Whether `text` is one word, as a name is.
fn is_word(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Where `pattern` starts in `text` outside any bracket, in order. An
/// arrow's `>` closes nothing.
fn top_level<'t>(text: &'t str, pattern: &'t str) -> impl Iterator<Item = usize> + 't {
    let mut depth = 0_i32;
    let mut before = None;
    text.char_indices().filter_map(move |(at, c)| {
        let open = depth == 0 && text[at..].starts_with(pattern);
        match c {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' if before == Some('-') => {}
            '>' | ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        before = Some(c);
        open.then_some(at)
    })
}

impl ItemKey {
    /// The key of the item of `symbol` in the file at `path`.
    #[must_use]
    pub fn new(path: RepoPath, symbol: Symbol) -> ItemKey {
        ItemKey { path, symbol }
    }

    /// The key of the member `member` of this item, in the same file, where `member` has a symbol.
    #[must_use]
    pub fn member(&self, member: &CodeItem) -> Option<ItemKey> {
        Some(ItemKey::new(self.path.clone(), member.symbol()?.clone()))
    }

    /// The file's repository path.
    #[must_use]
    pub fn path(&self) -> &RepoPath {
        &self.path
    }

    /// The item's symbol.
    #[must_use]
    pub fn symbol(&self) -> &Symbol {
        &self.symbol
    }

    /// Its symbol's spelling as a cell, which [`ReadFile::find`] reads back.
    /// `None` where the spelling holds a tab or a line break, which no cell
    /// holds.
    ///
    /// [`ReadFile::find`]: crate::ReadFile::find
    #[must_use]
    pub fn cell(&self) -> Option<Cell> {
        self.symbol.word().to_string().parse().ok()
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
        let forms = "pub struct A;\npub trait Tr { fn m(); }\n\
                     impl Tr for [a::B; 2] { fn m() {} }\nimpl Tr for fn(A) -> a::B { fn m() {} }\n\
                     impl Tr for (A, a::B) { fn m() {} }\nimpl<'a> Tr for &'a dyn Fn(u8) -> u8 { fn m() {} }\n\
                     impl a::Tr<u8> for Opened<Vec<u8>> { fn m() {} }\nimpl Opened<[a::B; 4]> { fn n() {} }\n\
                     impl<T> Tr for <T as a::Up>::Out { fn m() {} }\n\
                     mod m { impl super::Tr for super::A { fn m() {} } }\nkinds! { Parse = 1 }\n\
                     fn outer() { struct Inner; impl Inner { fn deep() {} } }\n\
                     impl<'de> a::De<'de> for A { type Out = (); fn m() {} }\n\
                     impl From<&'static str> for Opened<[B<T>]> { fn from() {} }\n\
                     impl<'a> TryFrom<BTreeMap<&str, Mark<'a, C>>> for Option<A> { fn m() {} }\n\
                     impl crate::Tr for () { fn m() {} }\nimpl<T, const N: usize> Tr for [T; N] { fn m() {} }\n\
                     impl Tr for Build<S, (Vec<()>, &Id<Expr>)> { fn m() {} }\n\
                     mod t { impl crate::Tr<(u8, (A, B<()>))> for (A, a::B) { fn m() {} } }\n\
                     impl dyn Launch + '_ { fn placing() {} }\n\
                     impl A { fn n() {} }\nimpl A { fn o() {} }\n\
                     impl Tr for Seek<A> { fn m() {} }\nimpl Tr for Seek<A> { fn m() {} }\n\
                     mod k { opens! {} }\n\
                     macro_rules! unsigned { ($t:ty) => { fn wide() {} const W: u8 = 1; }; }\n\
                     leaves! { fn parts() {} const _: () = { fn pieces() {} }; }\n";
        let at = fair_base::fixed!(RepoPath, "src/x.rs");
        let tree = std::collections::BTreeMap::from([(at.clone(), forms.to_owned())]);
        let code = testing::reading(tree);
        let source = code.read(&at).unwrap().unwrap();
        let items = source.items().unwrap();
        let mut read = 0;
        for symbol in items.every().filter_map(|item| item.symbol()) {
            let spelled = symbol.to_string();
            assert_eq!(spelled.parse::<Symbol>().as_ref(), Ok(symbol), "{spelled}");
            read += 1;
        }
        assert!(read > 40, "{read}");
    }

    #[test]
    fn symbol_and_step_reject_invalid_text_with_unparsed() {
        for bad in [
            "",
            "a::",
            "::a",
            "a::::b",
            "impl ",
            "impl  for T",
            "impl Tr for ",
        ] {
            let err = bad.parse::<Symbol>().unwrap_err();
            assert_eq!(err, Unparsed::new("symbol", bad), "{bad:?}");
        }
        for step_text in [
            "Spec",
            "Opened<u16>",
            "<Spec as From<u8>>",
            "impl Spec",
            "impl Spec#1",
            "impl From<u8> for Spec",
            "impl From<u8> for Spec#2",
            "kinds!",
        ] {
            let step: Step = step_text.parse().unwrap();
            assert_eq!(step.word().to_string(), step_text);
            let again: Step = step.word().to_string().parse().unwrap();
            assert_eq!(again, step);
        }
        for bad in [
            "",
            "impl ",
            "impl  for T",
            "impl Tr for ",
            "< as Tr>",
            "<T as >",
        ] {
            let err = bad.parse::<Step>().unwrap_err();
            assert_eq!(err, Unparsed::new("symbol step", bad), "{bad:?}");
        }
    }

    #[test]
    fn symbol_fit_matches_compatible_trait_paths_without_conflicting_qualifiers_or_inverting_ends()
    {
        let sym = |s: &str| s.parse::<Symbol>().expect(s);

        // Strict `fit` (hand-written items) never matches across different trait path spellings.
        assert_eq!(
            sym("<Walker as Files>::read").fit(&sym("<Walker as base::Files>::read")),
            None
        );
        assert_eq!(
            sym("<Fallen as std::fmt::Display>::fmt").fit(&sym("<Fallen as Display>::fmt")),
            None
        );

        // `fit_trait_path` (macro-generated items) matches compatible suffixes and std/core/alloc equivalence.
        assert_eq!(
            sym("<Fallen as std::fmt::Display>::fmt")
                .fit_trait_path(&sym("<Fallen as Display>::fmt")),
            Some(Fit::TraitPath)
        );
        assert_eq!(
            sym("<Fallen as core::fmt::Display>::fmt")
                .fit_trait_path(&sym("<Fallen as std::fmt::Display>::fmt")),
            Some(Fit::TraitPath)
        );
        assert_eq!(
            sym("impl std::fmt::Display for Fallen#1")
                .fit_trait_path(&sym("impl Display for Fallen#1")),
            Some(Fit::TraitPath)
        );
        assert_eq!(
            sym("impl std::fmt::Display for Fallen#0")
                .fit_trait_path(&sym("impl Display for Fallen#1")),
            None
        );

        // Conflicting qualifiers and distinct generic args never match.
        assert_eq!(
            sym("<Foo as a::Render>::go").fit_trait_path(&sym("<Foo as b::Render>::go")),
            None
        );
        assert_eq!(
            sym("<Buf as fmt::Write>::write_str")
                .fit_trait_path(&sym("<Buf as io::Write>::write_str")),
            None
        );
        assert_eq!(
            sym("<Foo as From<a::B>>::from").fit_trait_path(&sym("<Foo as From<c::B>>::from")),
            None
        );
        assert_eq!(
            sym("<Foo as std::convert::From<u8>>::from")
                .fit_trait_path(&sym("<Foo as From<u8>>::from")),
            Some(Fit::TraitPath)
        );

        // Exact-trait suffix (`Fit::Ends`) ranks strictly ahead of relaxed trait path (`Fit::TraitPath`).
        let relaxed = sym("<Foo as crate::Check>::run").fit_trait_path(&sym("<Foo as Check>::run"));
        let exact_suffix = sym("m::<Foo as Check>::run").fit(&sym("<Foo as Check>::run"));
        assert_eq!(relaxed, Some(Fit::TraitPath));
        assert_eq!(exact_suffix, Some(Fit::Ends));
        assert!(exact_suffix < relaxed);
    }
}
