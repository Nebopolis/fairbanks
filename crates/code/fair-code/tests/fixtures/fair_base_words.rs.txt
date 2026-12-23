//! Text a reader is told: text pieces and typed references, in order. A
//! text hands its pieces to a renderer ([`TypedText`], [`Render`]); a
//! reference has its phrase, its kind and what it links to
//! ([`Citation`]); and [`WordsOf`] is words told to a reader, with their
//! author.

use std::fmt::{self, Write as _};
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use crate::{CommitId, CrateName, NodeKey, NodePath, RepoDir, RepoPath, SentWords, Unparsed, Word};

/// The word a reference's kind is written by in a saved mark, `path` in
/// `⟦path src/a.rs⟧`: one lowercase word.
#[derive(Clone, Copy, Debug)]
pub struct CiteKind(&'static str);

impl CiteKind {
    /// The kind `word` writes, built at compile time through [`crate::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(word: &'static str) -> CiteKind {
        let bytes = word.as_bytes();
        assert!(!bytes.is_empty(), "a reference's kind is not empty");
        let mut at = 0;
        while at < bytes.len() {
            assert!(
                bytes[at].is_ascii_lowercase(),
                "a reference's kind is lowercase letters"
            );
            at += 1;
        }
        CiteKind(word)
    }
}

/// The kind's word, which a mark writes.
impl Word for CiteKind {
    fn word(&self) -> impl fmt::Display + '_ {
        self.0
    }
}

/// The word.
impl fmt::Display for CiteKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// A thing a text names: its `Display` is the phrase a reader reads, and it states its kind and what a reader can open of it.
pub trait Citation: Clone + fmt::Display {
    /// Its kind, as a saved mark writes it.
    fn kind(&self) -> CiteKind;

    /// What a reader can open of it: a file, a node or a commit; none when it names nothing a reader opens, such as a crate or a layer.
    fn link(&self) -> Option<Cited>;
}

/// A citation a saved mark reads back: `⟦kind word⟧`, its kind's word and its own [`Word`].
pub trait CitationMark: Citation + Word + Sized {
    /// The citation a mark of `kind` and `word` names.
    ///
    /// # Errors
    /// `kind` is none of its kinds, or `word` spells none of that kind.
    fn unmark(kind: &str, word: &str) -> Result<Self, Unparsed>;
}

/// A citation as its mark, `⟦kind word⟧`, with each `⟧` in its word doubled: the one writer of a mark, saved text a program reads back, so its [`Word`].
#[derive(Clone, Copy, Debug)]
pub struct Mark<'c, C>(pub &'c C);

/// The mark.
impl<C: CitationMark> Word for Mark<'_, C> {
    fn word(&self) -> impl fmt::Display + '_ {
        Written(self)
    }
}

/// A saved form as its text: the [`Word`] of a [`Mark`] or of [`MarkedWords`].
struct Written<'v, V>(&'v V);

impl<C: CitationMark> fmt::Display for Written<'_, Mark<'_, C>> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cited = self.0.0;
        write!(f, "{OPEN}{} ", cited.kind())?;
        let word = cited.word().to_string();
        f.write_str(&word.replace(CLOSE, CLOSE_TWICE))?;
        f.write_char(CLOSE)
    }
}

/// What opens a mark; doubled in text, it is one `⟦` of the text.
const OPEN: char = '⟦';
/// An opening mark's sign twice: one `⟦` of a text.
const OPEN_TWICE: &str = "⟦⟦";
/// What closes a mark; doubled in a mark's word, it is one `⟧` of the word.
const CLOSE: char = '⟧';
/// A closing mark's sign twice: one `⟧` of a mark's word.
const CLOSE_TWICE: &str = "⟧⟧";
/// One `⟧` of a text, which no mark starts with, since a mark's kind is never empty.
const CLOSE_IN_TEXT: &str = "⟦⟧";

/// What a renderer is handed, a piece at a time: a reader's view, a commit's message, a saved file.
pub trait Render<R: ?Sized> {
    /// Writes a piece of text.
    ///
    /// # Errors
    /// The writer refuses the text.
    fn text(&mut self, text: &str) -> fmt::Result;

    /// Writes a reference.
    ///
    /// # Errors
    /// The writer refuses the text it writes of the reference.
    fn reference(&mut self, to: &R) -> fmt::Result;
}

/// A text with typed references, which hands its text pieces and its references, in order, to a renderer.
pub trait TypedText {
    /// The references it holds.
    type Ref: Citation;

    /// Hands each piece, in order, to `to`.
    ///
    /// # Errors
    /// `to` refuses a piece.
    fn render<T: Render<Self::Ref> + ?Sized>(&self, to: &mut T) -> fmt::Result;

    /// Hands each piece, in order, to `to`, a renderer of a wider owner's references, each reference made `Into` its own.
    ///
    /// # Errors
    /// `to` refuses a piece.
    fn render_into<R, T: Render<R> + ?Sized>(&self, to: &mut T) -> fmt::Result
    where
        Self::Ref: Into<R>,
    {
        self.render(&mut Widened(to, PhantomData))
    }
}

/// The renderer [`TypedText::render_into`] hands a text to: each piece passed on to a renderer of references `R`, each reference made `Into` one.
struct Widened<'t, T: ?Sized, R>(&'t mut T, PhantomData<fn(R)>);

impl<R, F: Clone + Into<R>, T: Render<R> + ?Sized> Render<F> for Widened<'_, T, R> {
    fn text(&mut self, text: &str) -> fmt::Result {
        self.0.text(text)
    }

    fn reference(&mut self, to: &F) -> fmt::Result {
        self.0.reference(&to.clone().into())
    }
}

/// A value whose words its own crate says: an error, a program's output, a rows file's form. Another crate that tells a reader of it takes these words, so they keep their author, the crate that declared the value.
pub trait OwnWords {
    /// The references its words hold.
    type Ref: Citation;

    /// Its words, by the crate that declared it.
    fn words(&self) -> WordsOf<Self::Ref, OwnCrate>;
}

/// Writes [`TypedText`] for each type named, its `Display` read as one text piece that names nothing, and [`OwnWords`], its words by the crate the line is written in: the one-line default for a value whose words name no value, such as a program's output. Words that name values come from [`words!`](crate::words), and an error's from [`error!`](crate::error). Written in the crate that declares the type, so the words' author is that crate.
#[macro_export]
macro_rules! typed_text {
    ($($ty:ty),+ $(,)?) => {$(
        impl $crate::TypedText for $ty {
            type Ref = $crate::Uncited;

            fn render<T: $crate::Render<$crate::Uncited> + ?Sized>(
                &self,
                to: &mut T,
            ) -> ::core::fmt::Result {
                to.text(&::std::string::ToString::to_string(self))
            }
        }

        impl $crate::OwnWords for $ty {
            type Ref = $crate::Cited;

            fn words(&self) -> $crate::CrateWords {
                $crate::said!(self)
            }
        }
    )+};
}

/// Writes a type's words from one table, and from them its [`TypedText`] with references `$cites`, its `Display` through [`Plainly`] and its [`OwnWords`] by the crate the table is written in. `$words($cases)` is a struct over the private enum `$cases`, matched as its field `0`; `$words` alone is matched as itself. Each row is a pattern, with an optional guard, and its words' parts in order:
///
/// - a string literal, written as it is;
/// - `cite(x)`, a reference to `x`, cloned and made `Into` `$cites`;
/// - `text(x)`, `x`'s `Display` as text, for a value no reader opens: a count, a kind, an id, or a path outside the repository; a citation, typed words, an error or a design name, as it is or behind a reference, `Box`, `Rc` or `Arc`, fails to compile here;
/// - `then(x)`, the pieces of the [`TypedText`] `x`, such as words a field holds; an error, as it is or behind one of those, fails to compile here;
/// - `each(list, "between", |item| [parts])`, each item's parts, with `between` written between two items.
///
/// An error's table, [`error!`](crate::error), takes two parts more, which name its source. Written beside the type, in its crate, so the words' author is that crate.
///
/// ```
/// struct Named(fair_base::RepoPath, usize);
/// fair_base::words!(Named: fair_base::Cited { Named(path, lines) => [cite(path), " has ", text(lines), " lines"] });
/// ```
///
/// A citation, behind an `Arc` here, goes in `cite`, not `text`:
///
/// ```compile_fail
/// struct Named(std::sync::Arc<fair_base::RepoPath>);
/// fair_base::words!(Named: fair_base::Cited { Named(path) => [text(path)] });
/// ```
///
/// A design name goes in `cite`, as the path it is declared at, not `text`:
///
/// ```compile_fail
/// struct Named(fair_base::Name);
/// fair_base::words!(Named: fair_base::Cited { Named(name) => [text(name)] });
/// ```
///
/// Typed words go in `then`, not `text`:
///
/// ```compile_fail
/// struct Out;
/// impl std::fmt::Display for Out {
///     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
///         f.write_str("out")
///     }
/// }
/// fair_base::typed_text!(Out);
/// struct Told(Out);
/// fair_base::words!(Told: fair_base::Cited { Told(out) => [text(out)] });
/// ```
///
/// An error goes in an error's `source`, not `text`:
///
/// ```compile_fail
/// struct Told(fair_base::Unparsed);
/// fair_base::words!(Told: fair_base::Cited { Told(why) => [text(why)] });
/// ```
///
/// Nor in `then`, here behind an `Rc`:
///
/// ```compile_fail
/// struct Told(std::rc::Rc<fair_base::Unparsed>);
/// fair_base::words!(Told: fair_base::Cited { Told(why) => [then(why)] });
/// ```
///
/// Words pass on no error, so `source` belongs to an error's table:
///
/// ```compile_fail
/// struct Told(fair_base::Unparsed);
/// fair_base::words!(Told: fair_base::Cited { Told(why) => [source(why)] });
/// ```
///
/// An error of this repository, which has typed words, is an error's `source`, not `foreign`:
///
/// ```compile_fail
/// #[derive(Debug)]
/// struct Failed(fair_base::Unparsed);
/// fair_base::error!(Failed: fair_base::Cited { Failed(why) => [foreign(why)] });
/// ```
#[macro_export]
macro_rules! words {
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*];) => {{
        $($done)*
        ::core::result::Result::Ok($($source)*)
    }};
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*]; $text:literal $(, $($rest:tt)*)?) => {
        $crate::words!(@parts $to $cites; [
            $($done)*
            $crate::Render::<$cites>::text(&mut *$to, $text)?;
        ] [$($source)*]; $($($rest)*)?)
    };
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*]; cite($it:expr) $(, $($rest:tt)*)?) => {
        $crate::words!(@parts $to $cites; [
            $($done)*
            $crate::Render::<$cites>::reference(
                &mut *$to,
                &::core::convert::Into::<$cites>::into(::core::clone::Clone::clone($it)),
            )?;
        ] [$($source)*]; $($($rest)*)?)
    };
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*]; text($it:expr) $(, $($rest:tt)*)?) => {
        $crate::words!(@parts $to $cites; [
            $($done)*
            $crate::Render::<$cites>::text(
                &mut *$to,
                &::std::string::ToString::to_string($crate::__derived::text_part(&$it)),
            )?;
        ] [$($source)*]; $($($rest)*)?)
    };
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*]; then($it:expr) $(, $($rest:tt)*)?) => {
        $crate::words!(@parts $to $cites; [
            $($done)*
            {
                use $crate::TypedText as _;
                $crate::__derived::then_part(&$it).render_into::<$cites, _>(&mut *$to)?;
            }
        ] [$($source)*]; $($($rest)*)?)
    };
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*]; source($it:expr) $(, $($rest:tt)*)?) => {
        $crate::words!(@parts $to $cites; [
            $($done)*
            {
                use $crate::TypedText as _;
                $it.render_into::<$cites, _>(&mut *$to)?;
            }
        ] [{
            let source: &(dyn ::std::error::Error + 'static) = $it;
            ::core::option::Option::Some(source)
        }]; $($($rest)*)?)
    };
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*]; foreign($it:expr) $(, $($rest:tt)*)?) => {
        $crate::words!(@parts $to $cites; [
            $($done)*
            $crate::Render::<$cites>::text(
                &mut *$to,
                &::std::string::ToString::to_string($crate::__derived::foreign_part($it)),
            )?;
        ] [{
            let source: &(dyn ::std::error::Error + 'static) = $it;
            ::core::option::Option::Some(source)
        }]; $($($rest)*)?)
    };
    (@parts $to:ident $cites:ty; [$($done:tt)*] [$($source:tt)*]; each($list:expr, $between:literal, |$item:pat_param| [$($inner:tt)*]) $(, $($rest:tt)*)?) => {
        $crate::words!(@parts $to $cites; [
            $($done)*
            for (at, $item) in ::core::iter::Iterator::enumerate(::core::iter::IntoIterator::into_iter($list)) {
                if at > 0 {
                    $crate::Render::<$cites>::text(&mut *$to, $between)?;
                }
                // An item's parts give no source, so a `source` or `foreign` among them fails to compile.
                let told: ::core::result::Result<
                    ::core::option::Option<$crate::__derived::PassesOnNoError>,
                    ::core::fmt::Error,
                > = $crate::words!(@parts $to $cites; [] [::core::option::Option::None]; $($inner)*);
                told?;
            }
        ] [$($source)*]; $($($rest)*)?)
    };
    (@faces $ty:ty, $cites:ty, $pieces:ident) => {
        impl $crate::TypedText for $ty {
            type Ref = $cites;

            fn render<T: $crate::Render<$cites> + ?Sized>(&self, to: &mut T) -> ::core::fmt::Result {
                $pieces(self, to).map(|_| ())
            }
        }

        /// Its words, by the crate its table is written in.
        impl $crate::OwnWords for $ty {
            type Ref = $cites;

            fn words(&self) -> $crate::WordsOf<$cites, $crate::OwnCrate> {
                $crate::said!(self)
            }
        }

        /// Its words, read plainly.
        impl ::core::fmt::Display for $ty {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&$crate::Plainly(self), f)
            }
        }
    };
    (@impl $ty:ty, $cases:ty, $cites:ty, |$it:ident| $cased:expr, {
        $($pat:pat $(if $guard:expr)? => [$($part:tt)*]),+ $(,)?
    }) => {
        const _: () = {
            /// Hands each piece of `words` to `to`. Its words pass on no error, so a `source` or `foreign` part fails to compile.
            fn pieces<T: $crate::Render<$cites> + ?Sized>(
                $it: &$ty,
                to: &mut T,
            ) -> ::core::result::Result<
                ::core::option::Option<$crate::__derived::PassesOnNoError>,
                ::core::fmt::Error,
            > {
                let cases: &$cases = $cased;
                match cases {
                    $($pat $(if $guard)? => $crate::words!(
                        @parts to $cites; [] [::core::option::Option::None]; $($part)*
                    ),)+
                }
            }

            $crate::words!(@faces $ty, $cites, pieces);
        };
    };
    ($words:ident($cases:ty): $cites:ty { $($rows:tt)* }) => {
        $crate::words!(@impl $words, $cases, $cites, |words| &words.0, { $($rows)* });
    };
    ($words:ident: $cites:ty { $($rows:tt)* }) => {
        $crate::words!(@impl $words, $words, $cites, |words| words, { $($rows)* });
    };
}

/// Writes an error's words from one table, as [`words!`](crate::words) does, and its `std::error::Error` with its source. Its rows take the parts of [`words!`](crate::words) and two more:
///
/// - `source(x)`, the pieces of the error `x`, which is the source `std::error::Error::source` gives;
/// - `foreign(x)`, a foreign library's error `x`, which has no pieces: its `Display` as text, and the source `std::error::Error::source` gives; an error of this repository, which has typed words, fails to compile here.
///
/// An item's parts in `each` give no source. Written beside the error, in its crate, so the words' author is that crate.
#[macro_export]
macro_rules! error {
    (@impl $error:ty, $cases:ty, $cites:ty, |$it:ident| $cased:expr, {
        $($pat:pat $(if $guard:expr)? => [$($part:tt)*]),+ $(,)?
    }) => {
        const _: () = {
            /// Hands each piece of `error`'s words to `to`, and gives the error they pass on, if any.
            fn pieces<'e, T: $crate::Render<$cites> + ?Sized>(
                $it: &'e $error,
                to: &mut T,
            ) -> ::core::result::Result<
                ::core::option::Option<&'e (dyn ::std::error::Error + 'static)>,
                ::core::fmt::Error,
            > {
                let cases: &$cases = $cased;
                match cases {
                    $($pat $(if $guard)? => $crate::words!(
                        @parts to $cites; [] [::core::option::Option::None]; $($part)*
                    ),)+
                }
            }

            $crate::words!(@faces $error, $cites, pieces);

            /// The error its words pass on.
            impl ::std::error::Error for $error {
                fn source(&self) -> ::core::option::Option<&(dyn ::std::error::Error + 'static)> {
                    /// A renderer that keeps nothing, for the source alone.
                    struct Unkept;

                    impl<R: ?Sized> $crate::Render<R> for Unkept {
                        fn text(&mut self, _: &str) -> ::core::fmt::Result {
                            ::core::result::Result::Ok(())
                        }

                        fn reference(&mut self, _: &R) -> ::core::fmt::Result {
                            ::core::result::Result::Ok(())
                        }
                    }

                    pieces(self, &mut Unkept).ok().flatten()
                }
            }
        };
    };
    ($error:ident($cases:ty): $cites:ty { $($rows:tt)* }) => {
        $crate::error!(@impl $error, $cases, $cites, |error| &error.0, { $($rows)* });
    };
    ($error:ident: $cites:ty { $($rows:tt)* }) => {
        $crate::error!(@impl $error, $error, $cites, |error| error, { $($rows)* });
    };
}

/// A foreign library's error, kept whole and passed on as `source(x)`: its words are the library's, as one piece that names nothing, and its source is the library's. It is shared, so a value that holds it clones, and two are alike when their words are.
#[derive(Clone, Debug)]
pub struct Foreign(std::sync::Arc<dyn std::error::Error + Send + Sync>);

impl Foreign {
    /// The library's error `error`.
    #[must_use]
    pub fn new(error: impl std::error::Error + Send + Sync + 'static) -> Foreign {
        Foreign(std::sync::Arc::new(error))
    }
}

/// Two are alike when their words are.
impl PartialEq for Foreign {
    fn eq(&self, other: &Foreign) -> bool {
        self.0.to_string() == other.0.to_string()
    }
}

impl Eq for Foreign {}

/// The library's words, as one piece.
impl TypedText for Foreign {
    type Ref = Uncited;

    fn render<T: Render<Uncited> + ?Sized>(&self, to: &mut T) -> fmt::Result {
        to.text(&self.0.to_string())
    }
}

/// The library's words.
impl fmt::Display for Foreign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// It stands for the library's error, so its source is the library's.
impl std::error::Error for Foreign {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.source()
    }
}

/// Writes `Display`, [`Citation`], [`Word`] and [`CitationMark`] for a sum of citations, `$sum`, a struct over the private enum `$cases`, from its rows: each case and the citation it holds. Each answer is its case's citation's, and a mark reads back as the first case whose citation reads it. Written beside the sum, in its module.
#[macro_export]
macro_rules! citation_sum {
    ($sum:ident($cases:ident) { $($case:ident($cited:ty)),+ $(,)? }) => {
        /// The phrase of what it names.
        impl ::core::fmt::Display for $sum {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                match &self.0 {
                    $($cases::$case(it) => ::core::fmt::Display::fmt(it, f),)+
                }
            }
        }

        impl $crate::Citation for $sum {
            fn kind(&self) -> $crate::CiteKind {
                match &self.0 {
                    $($cases::$case(it) => <$cited as $crate::Citation>::kind(it),)+
                }
            }

            fn link(&self) -> ::core::option::Option<$crate::Cited> {
                match &self.0 {
                    $($cases::$case(it) => <$cited as $crate::Citation>::link(it),)+
                }
            }
        }

        /// The word of what it names.
        impl $crate::Word for $sum {
            fn word(&self) -> impl ::core::fmt::Display + '_ {
                ::core::fmt::from_fn(move |f| match &self.0 {
                    $($cases::$case(it) => {
                        ::core::fmt::Display::fmt(&<$cited as $crate::Word>::word(it), f)
                    })+
                })
            }
        }

        /// A mark reads back as the first case whose citation reads it.
        impl $crate::CitationMark for $sum {
            fn unmark(kind: &str, word: &str) -> ::core::result::Result<$sum, $crate::Unparsed> {
                $(if let ::core::result::Result::Ok(it) =
                    <$cited as $crate::CitationMark>::unmark(kind, word)
                {
                    return ::core::result::Result::Ok($sum($cases::$case(it)));
                })+
                ::core::result::Result::Err($crate::Unparsed::new("reference's kind", kind))
            }
        }
    };
}

/// A text as a reader reads it plainly, each reference by its phrase set off as code, `` `src/a.rs` ``.
#[derive(Clone, Copy, Debug)]
pub struct Plainly<'w, W: ?Sized>(pub &'w W);

impl<W: TypedText + ?Sized> fmt::Display for Plainly<'_, W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.render(&mut PlainTo(f))
    }
}

/// The renderer behind [`Plainly`]: text as it is, a reference's phrase in backticks.
struct PlainTo<'f, 'a>(&'f mut fmt::Formatter<'a>);

impl<R: Citation> Render<R> for PlainTo<'_, '_> {
    fn text(&mut self, text: &str) -> fmt::Result {
        self.0.write_str(text)
    }

    fn reference(&mut self, to: &R) -> fmt::Result {
        write!(self.0, "`{to}`")
    }
}

/// No reference: the references of a text that names nothing, such as a value's `Display` read as one piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Uncited {}

impl fmt::Display for Uncited {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

impl Citation for Uncited {
    fn kind(&self) -> CiteKind {
        match *self {}
    }

    fn link(&self) -> Option<Cited> {
        match *self {}
    }
}

/// Each kind of the foundation's values a text names, which only [`Cited`]'s own answers match.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Cites {
    /// A file.
    File(RepoPath),
    /// A folder of the repository.
    Dir(RepoDir),
    /// A node, by its path.
    Node(NodePath),
    /// A node, by its key.
    Key(NodeKey),
    /// A commit.
    Commit(CommitId),
}

/// What the foundation's values a text names are: a file, a folder, a node by its path or its key, or a commit. It is also what a reader opens of any citation, which opens as itself. An owner whose text names more kinds wraps it in its own sum; an owner whose text names one kind takes that leaf. Made by `From` of each value. A reader asks it, through [`Citation`] and [`Word`], its phrase, its kind, what it opens and its mark's word, and none reads its kind's value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Cited(Cites);

/// A text that names a file cites it.
impl From<RepoPath> for Cited {
    fn from(file: RepoPath) -> Cited {
        Cited(Cites::File(file))
    }
}

/// A text that names a folder cites it.
impl From<RepoDir> for Cited {
    fn from(dir: RepoDir) -> Cited {
        Cited(Cites::Dir(dir))
    }
}

/// A text that names a node by its path cites it.
impl From<NodePath> for Cited {
    fn from(node: NodePath) -> Cited {
        Cited(Cites::Node(node))
    }
}

/// A text that names a node by its key cites it.
impl From<NodeKey> for Cited {
    fn from(key: NodeKey) -> Cited {
        Cited(Cites::Key(key))
    }
}

/// A text that names a commit cites it.
impl From<CommitId> for Cited {
    fn from(commit: CommitId) -> Cited {
        Cited(Cites::Commit(commit))
    }
}

/// A text that names nothing names none of these.
impl From<Uncited> for Cited {
    fn from(none: Uncited) -> Cited {
        match none {}
    }
}

crate::citation_sum!(Cited(Cites) {
    File(RepoPath),
    Dir(RepoDir),
    Node(NodePath),
    Key(NodeKey),
    Commit(CommitId),
});

/// The crate whose code wrote some words: an author. Made only by [`this_crate!`](crate::this_crate), in the crate it names, so no crate authors words as another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnCrate(CrateName);

impl OwnCrate {
    /// The kind of a crate.
    const KIND: CiteKind = crate::fixed!(CiteKind, "crate");

    /// The crate `name`, which only [`this_crate!`](crate::this_crate) passes, from the compiler's own name of the crate it is written in.
    #[doc(hidden)]
    #[must_use]
    pub const fn written_in(name: &'static str) -> OwnCrate {
        OwnCrate(CrateName::__fixed(name))
    }
}

/// The crate's name.
impl fmt::Display for OwnCrate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Citation for OwnCrate {
    fn kind(&self) -> CiteKind {
        OwnCrate::KIND
    }

    fn link(&self) -> Option<Cited> {
        None
    }
}

/// Its crate's word.
impl Word for OwnCrate {
    fn word(&self) -> impl fmt::Display + '_ {
        self.0.word()
    }
}

/// A mark `⟦crate fair_carry⟧` reads back as its crate.
impl CitationMark for OwnCrate {
    fn unmark(kind: &str, word: &str) -> Result<OwnCrate, Unparsed> {
        if kind != OwnCrate::KIND.0 {
            return Err(Unparsed::new("crate's mark", kind));
        }
        word.parse().map(OwnCrate)
    }
}

/// Words a worker or a person sent: an author. Made only by `From<SentWords>`, so no crate's own text reads as a sender's. Who sent them is the protocol's to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent(());

impl Sent {
    /// The kind of a sender.
    const KIND: CiteKind = crate::fixed!(CiteKind, "sender");
    /// A sender's word.
    const WORD: &'static str = "sent";
}

/// The phrase of a sender.
impl fmt::Display for Sent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the sender")
    }
}

impl Citation for Sent {
    fn kind(&self) -> CiteKind {
        Sent::KIND
    }

    fn link(&self) -> Option<Cited> {
        None
    }
}

/// A sender's word.
impl Word for Sent {
    fn word(&self) -> impl fmt::Display + '_ {
        Sent::WORD
    }
}

/// A mark `⟦sender sent⟧` reads back as a sender.
impl CitationMark for Sent {
    fn unmark(kind: &str, word: &str) -> Result<Sent, Unparsed> {
        if kind == Sent::KIND.0 && word == Sent::WORD {
            Ok(Sent(()))
        } else {
            Err(Unparsed::new("sender's mark", word))
        }
    }
}

/// Each piece of a text: text, or a reference.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Piece<R> {
    Text(String),
    Ref(R),
}

/// A text with references of type `R` and no author: what a caller hands an owner that tells it as its own, such as a layer's refusal, and what words hold beside their author. Built by [`CitedText::text`], [`CitedText::cite`] and [`CitedText::then`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CitedText<R>(Vec<Piece<R>>);

/// Cited text holds no part of a design's versions: its references are names, not parts a version maps.
impl<R> crate::Text for CitedText<R> {}

/// No text.
impl<R> Default for CitedText<R> {
    fn default() -> CitedText<R> {
        CitedText::new()
    }
}

/// The text `text`, naming nothing.
impl<R> From<&str> for CitedText<R> {
    fn from(text: &str) -> CitedText<R> {
        let mut pieces = Vec::new();
        add_text(&mut pieces, text);
        CitedText(pieces)
    }
}

/// The text `text`, naming nothing.
impl<R> From<&String> for CitedText<R> {
    fn from(text: &String) -> CitedText<R> {
        CitedText::from(text.as_str())
    }
}

/// The pieces of `text`, each reference made `Into` this text's.
impl<R: Citation, W: TypedText + ?Sized> From<&W> for CitedText<R>
where
    W::Ref: Into<R>,
{
    fn from(text: &W) -> CitedText<R> {
        CitedText::new().then(text)
    }
}

impl<R> CitedText<R> {
    /// No text yet.
    #[must_use]
    pub const fn new() -> CitedText<R> {
        CitedText(Vec::new())
    }

    /// Whether it says nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<R: Citation> CitedText<R> {
    /// It with `text` after it; empty text adds nothing.
    #[must_use]
    pub fn text(mut self, text: &str) -> CitedText<R> {
        add_text(&mut self.0, text);
        self
    }

    /// It with a reference to `to` after it.
    #[must_use]
    pub fn cite(mut self, to: impl Into<R>) -> CitedText<R> {
        self.0.push(Piece::Ref(to.into()));
        self
    }

    /// It with each piece of `text` after it.
    #[must_use]
    pub fn then<W: TypedText + ?Sized>(mut self, text: &W) -> CitedText<R>
    where
        W::Ref: Into<R>,
    {
        let added = text.render_into(&mut Gather(&mut self.0));
        debug_assert!(added.is_ok(), "gathering pieces refuses none");
        self
    }

    /// The same text in a wider owner's references, each made by `From`.
    fn widen<R2: From<R>>(self) -> CitedText<R2> {
        CitedText(
            (self.0.into_iter())
                .map(|piece| match piece {
                    Piece::Text(text) => Piece::Text(text),
                    Piece::Ref(to) => Piece::Ref(R2::from(to)),
                })
                .collect(),
        )
    }

    /// It with each text piece as `each` maps it, cut where its plain form, as [`Plainly`] writes it, passes `room` bytes: a reference that would pass it goes whole, and a text piece is cut at a character's edge.
    #[must_use]
    pub fn refit(&self, mut each: impl FnMut(&str) -> String, mut room: usize) -> CitedText<R> {
        let mut fit = Vec::new();
        for piece in &self.0 {
            match piece {
                Piece::Text(text) => {
                    let text = each(text);
                    let end = if text.len() <= room {
                        text.len()
                    } else {
                        (0..=room)
                            .rev()
                            .find(|&at| text.is_char_boundary(at))
                            .unwrap_or(0)
                    };
                    add_text(&mut fit, text.get(..end).unwrap_or_default());
                    if end < text.len() {
                        break;
                    }
                    room -= end;
                }
                Piece::Ref(to) => {
                    let shown = Plainly(&CitedText(vec![Piece::Ref(to.clone())]))
                        .to_string()
                        .len();
                    if shown > room {
                        break;
                    }
                    room -= shown;
                    fit.push(Piece::Ref(to.clone()));
                }
            }
        }
        CitedText(fit)
    }
}

impl<R: Citation> TypedText for CitedText<R> {
    type Ref = R;

    fn render<T: Render<R> + ?Sized>(&self, to: &mut T) -> fmt::Result {
        for piece in &self.0 {
            match piece {
                Piece::Text(text) => to.text(text)?,
                Piece::Ref(at) => to.reference(at)?,
            }
        }
        Ok(())
    }
}

/// Words told to a reader: a [`CitedText`] with references of type `R`, and its author, of type `A`. The owner of the words chooses `R`, its own sum where its text names several kinds, and `A`, who may author its words. It is saved as its author and its pieces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordsOf<R, A>(Box<Said<R, A>>);

/// What words hold, behind one pointer, so a value that holds words stays small.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Said<R, A> {
    by: A,
    text: CitedText<R>,
}

/// A crate's own words below the language: what a failure says, citing the foundation's values.
pub type CrateWords = WordsOf<Cited, OwnCrate>;

/// The crate this is written in, as the author of its own words: an [`OwnCrate`].
#[macro_export]
macro_rules! this_crate {
    () => {
        const { $crate::OwnCrate::written_in(::core::env!("CARGO_CRATE_NAME")) }
    };
}

/// Words by the crate this is written in, in the words of whichever owner keeps them, whose author is made `From` an [`OwnCrate`]: `$text`, a [`CitedText`], a `&str`, or a reference to any [`TypedText`].
#[macro_export]
macro_rules! said {
    ($text:expr) => {
        $crate::WordsOf::new(
            ::core::convert::From::from($crate::this_crate!()),
            $crate::CitedText::from($text),
        )
    };
}

impl<R, A> WordsOf<R, A> {
    /// The words `text`, by `by`.
    #[must_use]
    pub fn new(by: A, text: CitedText<R>) -> WordsOf<R, A> {
        WordsOf(Box::new(Said { by, text }))
    }

    /// `text`, by the author of these words.
    #[must_use]
    pub fn retold(&self, text: CitedText<R>) -> WordsOf<R, A>
    where
        A: Clone,
    {
        WordsOf::new(self.0.by.clone(), text)
    }

    /// Its author.
    #[must_use]
    pub fn by(&self) -> &A {
        &self.0.by
    }

    /// Its text, without its author.
    #[must_use]
    pub fn text(&self) -> &CitedText<R> {
        &self.0.text
    }
}

impl<R: Citation, A> WordsOf<R, A> {
    /// The same words in a wider owner's references and authors, each made by `From`.
    #[must_use]
    pub fn widen<R2: From<R>, A2: From<A>>(self) -> WordsOf<R2, A2> {
        let Said { by, text } = *self.0;
        WordsOf::new(A2::from(by), text.widen())
    }
}

/// Adds `text` after `pieces`, joined to a text piece that ends them, so no two text pieces stand side by side.
fn add_text<R>(pieces: &mut Vec<Piece<R>>, text: &str) {
    if text.is_empty() {
        return;
    }
    match pieces.last_mut() {
        Some(Piece::Text(last)) => last.push_str(text),
        Some(Piece::Ref(_)) | None => pieces.push(Piece::Text(text.to_owned())),
    }
}

/// The renderer [`CitedText::then`] hands a text to: each piece added after the text's own.
struct Gather<'p, R>(&'p mut Vec<Piece<R>>);

impl<R: Clone> Render<R> for Gather<'_, R> {
    fn text(&mut self, text: &str) -> fmt::Result {
        add_text(self.0, text);
        Ok(())
    }

    fn reference(&mut self, to: &R) -> fmt::Result {
        self.0.push(Piece::Ref(to.clone()));
        Ok(())
    }
}

/// What a worker or a person sent, in any owner's words that take a sender: the one way words are a sender's.
impl<R: Citation, A: Citation + From<Sent>> From<SentWords> for WordsOf<R, A> {
    fn from(sent: SentWords) -> WordsOf<R, A> {
        WordsOf::new(A::from(Sent(())), CitedText::from(sent.as_str()))
    }
}

/// Its text's pieces.
impl<R: Citation, A> TypedText for WordsOf<R, A> {
    type Ref = R;

    fn render<T: Render<R> + ?Sized>(&self, to: &mut T) -> fmt::Result {
        self.0.text.render(to)
    }
}

/// The marked form of words, which a saved text file holds and a digest is taken of: each text piece with each `⟦` doubled and each `⟧` written `⟦⟧`, and each reference as its [`Mark`]. Its author is written apart, as its own [`Mark`].
#[derive(Clone, Copy, Debug)]
pub struct MarkedWords<'w, R, A>(pub &'w WordsOf<R, A>);

/// The marked form.
impl<R: CitationMark, A> Word for MarkedWords<'_, R, A> {
    fn word(&self) -> impl fmt::Display + '_ {
        Written(self)
    }
}

impl<R: CitationMark, A> fmt::Display for Written<'_, MarkedWords<'_, R, A>> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for piece in &self.0.0.0.text.0 {
            match piece {
                Piece::Text(text) => {
                    f.write_str(&text.replace(OPEN, OPEN_TWICE).replace(CLOSE, CLOSE_IN_TEXT))?;
                }
                Piece::Ref(to) => Mark(to).word().fmt(f)?,
            }
        }
        Ok(())
    }
}

impl<R: CitationMark, A> WordsOf<R, A> {
    /// The words `text`, in their marked form, holds, by `by`: the one reader of the marked form.
    ///
    /// # Errors
    /// A mark of `text` does not read.
    pub fn read_marked(by: A, text: &str) -> Result<WordsOf<R, A>, Unparsed> {
        let pieces = marked_pieces(text).ok_or_else(|| Unparsed::new("marked words", text))?;
        Ok(WordsOf::new(by, CitedText(pieces)))
    }
}

impl<C: CitationMark> Mark<'_, C> {
    /// The citation `text`, one whole mark as [`Mark`] writes it, names: the one reader of a single mark.
    ///
    /// # Errors
    /// `text` is not one mark, or its mark names none of `C`.
    pub fn read(text: &str) -> Result<C, Unparsed> {
        let unread = || Unparsed::new("reference's mark", text);
        let rest = text.strip_prefix(OPEN).ok_or_else(unread)?;
        match marked_at(rest) {
            Some((cited, "")) => Ok(cited),
            Some(_) | None => Err(unread()),
        }
    }
}

/// The citation a mark names whose opening sign is just before `rest`, and the text after the mark; none when it does not read.
fn marked_at<R: CitationMark>(rest: &str) -> Option<(R, &str)> {
    let (kind, mut tail) = rest.split_once(' ')?;
    let mut word = String::new();
    loop {
        let close = tail.find(CLOSE)?;
        word.push_str(tail.get(..close)?);
        tail = tail.get(close + CLOSE.len_utf8()..)?;
        match tail.strip_prefix(CLOSE) {
            Some(after) => {
                word.push(CLOSE);
                tail = after;
            }
            None => break,
        }
    }
    Some((R::unmark(kind, &word).ok()?, tail))
}

/// The pieces the marked form `text` holds; none when a mark does not read.
fn marked_pieces<R: CitationMark>(text: &str) -> Option<Vec<Piece<R>>> {
    let mut pieces = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(OPEN) {
        plain.push_str(rest.get(..at)?);
        rest = rest.get(at + OPEN.len_utf8()..)?;
        if let Some(sign) = rest
            .chars()
            .next()
            .filter(|sign| [OPEN, CLOSE].contains(sign))
        {
            plain.push(sign);
            rest = rest.get(sign.len_utf8()..)?;
            continue;
        }
        let (cited, tail) = marked_at(rest)?;
        add_text(&mut pieces, &plain);
        plain.clear();
        pieces.push(Piece::Ref(cited));
        rest = tail;
    }
    plain.push_str(rest);
    add_text(&mut pieces, &plain);
    Some(pieces)
}

/// Words hold no part of a design's versions: their references are names, not parts a version maps.
impl<R, A> crate::Text for WordsOf<R, A> {}

/// Saved as its author and its pieces.
impl<R: Serialize, A: Serialize> Serialize for WordsOf<R, A> {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        Whole {
            by: &self.0.by,
            said: &self.0.text.0,
        }
        .serialize(to)
    }
}

/// Words as they are saved: their author and their pieces.
#[derive(Serialize)]
struct Whole<'w, R, A> {
    by: &'w A,
    said: &'w [Piece<R>],
}

/// Words as a save holds them: their author and their pieces.
#[derive(Deserialize)]
struct Saved<R, A> {
    by: A,
    said: Vec<Piece<R>>,
}

/// Read as its author and its pieces, normalizing adjacent or empty text runs.
impl<'de, R: Deserialize<'de>, A: Deserialize<'de>> Deserialize<'de> for WordsOf<R, A> {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<WordsOf<R, A>, D::Error> {
        let Saved { by, said } = Saved::deserialize(from)?;
        let mut normalized = Vec::with_capacity(said.len());
        for piece in said {
            match piece {
                Piece::Text(text) => add_text(&mut normalized, &text),
                Piece::Ref(cited) => normalized.push(Piece::Ref(cited)),
            }
        }
        Ok(WordsOf::new(by, CitedText(normalized)))
    }
}

/// Implements [`Citation`] and [`CitationMark`] for a foundation value, as its kind's word and what a reader opens of it.
macro_rules! citations {
    ($($ty:ty, $kind:literal, |$it:ident| $link:expr;)*) => {$(
        impl $ty {
            /// Its kind.
            const KIND: CiteKind = $crate::fixed!($crate::CiteKind, $kind);
        }

        impl Citation for $ty {
            fn kind(&self) -> CiteKind {
                <$ty>::KIND
            }

            fn link(&self) -> Option<Cited> {
                let $it = self;
                $link
            }
        }

        impl CitationMark for $ty {
            fn unmark(kind: &str, word: &str) -> Result<$ty, Unparsed> {
                if kind == <$ty>::KIND.0 {
                    word.parse()
                } else {
                    Err(Unparsed::new($kind, word))
                }
            }
        }
    )*};
}

citations! {
    RepoPath, "path", |path| Some(Cited::from(path.clone()));
    RepoDir, "dir", |dir| Some(Cited::from(dir.clone()));
    NodePath, "node", |path| Some(Cited::from(path.clone()));
    NodeKey, "key", |key| Some(Cited::from(*key));
    CommitId, "commit", |commit| Some(Cited::from(commit.clone()));
}
