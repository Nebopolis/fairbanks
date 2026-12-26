use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::ops::Range;
use std::str::FromStr;
use std::sync::Arc;

use fair_base::{CrateName, Name, RustMap, ShortHash, Unparsed, Word};
use heck::{ToShoutySnakeCase as _, ToSnakeCase as _, ToUpperCamelCase as _};

use super::facts::Stated;
use super::kinds::Kind;
use super::{
    CodeConst, CodeSignature, CodeType, Holder, ImplShape, ItemKind, ItemShape, Symbol, TypePath,
    Visibility,
};

/// An identifier in code, without any `r#` prefix.
///
/// Parsing with `FromStr` accepts only ASCII identifiers.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CodeIdent(pub(crate) Box<str>);

impl CodeIdent {
    pub(crate) fn bare(raw: &str) -> &str {
        raw.strip_prefix("r#").unwrap_or(raw)
    }

    pub(crate) fn new(raw: &str) -> CodeIdent {
        CodeIdent(Self::bare(raw).into())
    }

    /// The identifier as a `Name`, if it is a valid one.
    #[must_use]
    pub fn as_name(&self) -> Option<Name> {
        self.0.parse().ok()
    }

    /// Like [`Self::as_name`], but prefixes `n` to an identifier that starts with `_`.
    #[must_use]
    pub fn to_design_name(&self) -> Option<Name> {
        if self.0.starts_with('_') {
            format!("n{}", self.0).parse().ok()
        } else {
            self.0.parse().ok()
        }
    }
}

impl fmt::Display for CodeIdent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Word for CodeIdent {
    fn word(&self) -> impl fmt::Display + '_ {
        &*self.0
    }
}

impl FromStr for CodeIdent {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<CodeIdent, Unparsed> {
        let bare = Self::bare(text);
        let valid = !bare.is_empty()
            && bare.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && bare.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if valid {
            Ok(CodeIdent(bare.into()))
        } else {
            Err(Unparsed::new("code identifier", text))
        }
    }
}

/// A `::`-separated path of identifiers.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct CodePath(Box<[CodeIdent]>);

impl CodePath {
    pub(crate) fn new(segments: impl IntoIterator<Item = CodeIdent>) -> CodePath {
        CodePath(segments.into_iter().collect())
    }

    /// Whether the leading segments of this path are those of `prefix`.
    #[must_use]
    pub fn starts_with(&self, prefix: &CodePath) -> bool {
        self.0.starts_with(&prefix.0)
    }

    pub(crate) fn steps(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn starts_with_first(&self, other: &CodePath, steps: usize) -> bool {
        self.0.starts_with(&other.0[..steps.min(other.0.len())])
    }

    /// The non-zero integer type this path names, such as `num::NonZeroU32`.
    ///
    /// The path leaves out the crate, which the caller must check.
    #[must_use]
    pub fn nonzero_integer(&self) -> Option<fair_base::NonZeroInt> {
        let [parent, child] = &*self.0 else {
            return None;
        };
        if parent.0.as_ref() != "num" {
            return None;
        }
        fair_base::NonZeroInt::from_str(&child.0).ok()
    }

    /// The kind of standard map this path names in the crate `krate`.
    ///
    /// The path leaves out the crate and starts at `collections`. `HashMap` is recognized only in `std`, and `BTreeMap` in `std` and `alloc`.
    #[must_use]
    pub fn map_kind(&self, krate: &CrateName) -> Option<RustMap> {
        let (parent, rest) = self.0.split_first()?;
        if parent.0.as_ref() != "collections" {
            return None;
        }
        let (name, via) = rest.split_last()?;
        let kind = RustMap::from_str(&name.0).ok()?;
        let module = match (krate.as_str(), kind) {
            ("std" | "alloc", RustMap::BTree) => "btree_map",
            ("std", RustMap::Hash) => "hash_map",
            _ => return None,
        };
        (via.is_empty() || matches!(via, [m] if m.0.as_ref() == module)).then_some(kind)
    }

    /// The item type of the standard iterator this path names, given its type arguments `args`.
    ///
    /// It knows the `Iter` and `IntoIter` types of slices, vectors, sets and maps, and the key and value iterators of maps. It returns `None` for any other iterator, or when `krate` is not `std`, `core` or `alloc`.
    #[must_use]
    pub fn iterator_item(&self, krate: &CrateName, args: &[CodeType]) -> Option<CodeType> {
        if !matches!(krate.as_str(), "std" | "core" | "alloc") {
            return None;
        }
        let [.., module, name] = &*self.0 else {
            return None;
        };
        let borrow = |of: &CodeType| CodeType::Ref {
            mutable: false,
            static_ref: false,
            to: Box::new(of.clone()),
        };
        let pair = |key: CodeType, value: CodeType| CodeType::Tuple(Box::new([key, value]));
        let map = matches!(module.0.as_ref(), "btree_map" | "hash_map");
        Some(match (module.0.as_ref(), name.0.as_ref(), args) {
            ("slice" | "btree_set" | "hash_set", "Iter", [member]) => borrow(member),
            ("vec" | "btree_set" | "hash_set", "IntoIter", [member]) => member.clone(),
            (_, "Iter", [key, value]) if map => pair(borrow(key), borrow(value)),
            (_, "IntoIter", [key, value]) if map => pair(key.clone(), value.clone()),
            (_, "Keys", [key, _]) if map => borrow(key),
            (_, "Values", [_, value]) if map => borrow(value),
            (_, "IntoKeys", [key, _]) if map => key.clone(),
            (_, "IntoValues", [_, value]) if map => value.clone(),
            _ => return None,
        })
    }

    /// The segments in snake case joined by `_`, or `None` for an empty path.
    #[must_use]
    pub fn snake_joined(&self) -> Option<CodeIdent> {
        if self.0.is_empty() {
            return None;
        }
        let mut out = String::new();
        for (at, step) in self.0.iter().enumerate() {
            if at > 0 {
                out.push('_');
            }
            out.push_str(&step.0.to_snake_case());
        }
        Some(CodeIdent(out.into_boxed_str()))
    }
}

impl fmt::Display for CodePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, segment) in self.0.iter().enumerate() {
            if at > 0 {
                f.write_str("::")?;
            }
            fmt::Display::fmt(segment, f)?;
        }
        Ok(())
    }
}

impl Word for CodePath {
    fn word(&self) -> impl fmt::Display + '_ {
        self
    }
}

impl FromStr for CodePath {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<CodePath, Unparsed> {
        if text.is_empty() {
            return Err(Unparsed::new("code path", text));
        }
        let mut segments = Vec::new();
        for part in text.split("::") {
            let ident = part
                .parse::<CodeIdent>()
                .map_err(|_| Unparsed::new("code path", text))?;
            segments.push(ident);
        }
        Ok(CodePath(segments.into_boxed_slice()))
    }
}

/// Where an item starts in its file. Values from different files do not compare meaningfully.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct SourceOrder(usize);

/// A kind of construct in non-test code that a hygiene check reports.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum HygieneKind {
    /// An `unsafe` block, function, trait, impl or extern block.
    Unsafe,
    /// An `allow` attribute, or an `expect` that is too broad, gives no reason, or hides dead code.
    Suppression,
    /// `unwrap`, `expect`, `panic!`, `todo!` or `unimplemented!` with no reasoned `expect` covering it.
    Panic,
    /// A result dropped by `let _ =` or a similar binding, or by an empty `Err` arm.
    SilentDrop,
    /// A `pub use` of a glob.
    GlobExport,
}

impl HygieneKind {
    /// A short, stable name for the kind.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            HygieneKind::Unsafe => "unsafe",
            HygieneKind::Suppression => "allow",
            HygieneKind::Panic => "panic",
            HygieneKind::SilentDrop => "silent_drop",
            HygieneKind::GlobExport => "glob_export",
        }
    }
}

/// One construct that a hygiene check reports.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct HygieneSite {
    /// What was found.
    pub kind: HygieneKind,
    /// The line it starts on.
    pub line: std::num::NonZeroU32,
    /// The source text or a short description of the construct.
    pub detail: Box<str>,
}

/// A comment line that cites an existing path inside a kept folder.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct KeptCitation {
    /// The line of the comment.
    pub line: std::num::NonZeroU32,
    /// The citation as the comment writes it.
    pub cited: Box<str>,
}

/// A part of a source file, compared and hashed apart from the others.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SourceSlice {
    /// The non-test code, including the doc comments that clap prints as help.
    Production,
    /// [`SourceSlice::Production`] without clap help text.
    Logic,
    /// The help text that clap prints.
    HelpDocs,
    /// The test code.
    Test,
    /// The comments and literal doc attributes.
    Comments,
}

/// One piece of command-line help that a clap derive prints.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct ClapHelpItem {
    /// The line it starts on.
    pub line: std::num::NonZeroU32,
    /// The names of the enclosing items, joined by `::`.
    pub anchor: Box<str>,
    /// `doc` for a doc comment, else the attribute key, such as `about`.
    pub kind: Box<str>,
    /// The doc text, or the source of the attribute entry.
    pub text: Box<str>,
}

/// The syntax of a comment.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CommentKind {
    /// `//`.
    Line,
    /// `/* */`.
    Block,
    /// `///`, `/** */` or an outer doc attribute.
    OuterDoc,
    /// `//!`, `/*! */` or an inner doc attribute.
    InnerDoc,
}

/// Which comments to act on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CommentScope {
    /// Comments outside test code.
    Production,
    /// Every comment.
    All,
}

/// A comment or literal doc attribute.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct SourceComment {
    /// The line it starts on.
    pub line: std::num::NonZeroU32,
    /// Its syntax.
    pub kind: CommentKind,
    /// Whether it is in test code.
    pub in_test: bool,
    /// The names of the items it belongs to, joined by `::`, or `None` outside any item.
    pub anchor: Option<Box<str>>,
    /// Its text without the comment markers.
    pub text: Box<str>,
}

/// The result of removing comments from a source text.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct StrippedComments {
    /// The comments removed.
    pub removed: Vec<SourceComment>,
    /// The source without them.
    pub text: String,
}

/// A method that a `facts` derive writes for one fact of a trait.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct FactsMethod {
    /// The method's name.
    pub name: Box<str>,
    /// The method's signature.
    pub signature: Box<str>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct FactsEntry {
    pub(crate) of: TypePath,
    pub(crate) fact: Symbol,
    pub(crate) method: FactsMethod,
    pub(crate) accessor: CodeItem,
}

/// A macro that a procedural macro crate exports.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct ProcMacroExport {
    /// The name users invoke, which for a derive is the derive name and not the function name.
    pub name: Box<str>,
    /// Whether a derive declares helper `attributes`.
    pub has_helper_attrs: bool,
    /// The function's outer docs.
    pub doc: Option<Box<str>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SelfValues {
    pub(crate) factories: Vec<Factory>,
    pub(crate) declared: Vec<(CodeIdent, Visibility)>,
    pub(crate) built: Vec<(CodeIdent, Visibility)>,
    pub(crate) equality: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Factory {
    pub(crate) name: CodeIdent,
    pub(crate) reach: Visibility,
    pub(crate) root_only: bool,
}

/// The items of one source file, with what the reading found about the file as a whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeItems {
    entries: Vec<Entry>,
    pub(crate) self_values: BTreeMap<Symbol, SelfValues>,
    by_symbol: Box<[Address]>,
    hygiene: Box<[HygieneSite]>,
    crate_forbids: Box<[Box<str>]>,
    crate_denies: Box<[Box<str>]>,
    crate_warns: Box<[Box<str>]>,
    facts_methods: Box<[FactsEntry]>,
    proc_macro_exports: Box<[ProcMacroExport]>,
    parse_error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Address(Box<[u32]>);

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "nearly every entry is an item, and boxing each costs an allocation per item"
)]
pub(crate) enum Entry {
    Item(CodeItem),
    Unread(Unread),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unread {
    span: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ItemFlags(u16);

impl ItemFlags {
    pub(crate) const EMPTY: ItemFlags = ItemFlags(0);
    pub(crate) const TEST: u16 = 1 << 0;
    pub(crate) const INLINE_MODULE: u16 = 1 << 1;
    pub(crate) const DERIVES_DEFAULT: u16 = 1 << 2;
    pub(crate) const SHOULD_PANIC: u16 = 1 << 3;
    pub(crate) const MUST_USE: u16 = 1 << 4;
    pub(crate) const NON_EXHAUSTIVE: u16 = 1 << 5;
    pub(crate) const MACRO_EXPORT: u16 = 1 << 6;
    pub(crate) const MACRO_GENERATED: u16 = 1 << 7;
    pub(crate) const CONDITIONAL: u16 = 1 << 8;
    pub(crate) const TEST_MODULE: u16 = 1 << 9;
    pub(crate) const GENERIC: u16 = 1 << 10;
    pub(crate) const BORROW_FIELDS: u16 = 1 << 11;

    pub(crate) const fn with(self, mask: u16, on: bool) -> ItemFlags {
        if on { ItemFlags(self.0 | mask) } else { self }
    }

    pub(crate) const fn has(self, mask: u16) -> bool {
        (self.0 & mask) != 0
    }
}

/// How a file declares a test module of a given name, as [`CodeItems::test_module`] finds it.
pub enum TestModule<'a> {
    /// No top-level module has the name.
    Absent,
    /// The name is taken by something else than the expected declaration, or the file does not read whole.
    Conflict,
    /// A single private `#[cfg(test)] mod name;`, with its name and the byte range of its text.
    Declared(&'a CodeIdent, Range<usize>),
}

/// One item of a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeItem {
    pub(crate) symbol: Option<Symbol>,
    pub(crate) span: Range<usize>,
    pub(crate) written: Range<usize>,
    pub(crate) line: Option<std::num::NonZeroU32>,
    pub(crate) flags: ItemFlags,
    pub(crate) kind: ItemKind,
    pub(crate) visibility: Visibility,
    pub(crate) signature: String,
    pub(crate) refs: Vec<CodeRef>,
    pub(crate) members: Vec<CodeItem>,
    pub(crate) body: Option<Body>,
    pub(crate) text: FileText,
    pub(crate) tokens: OwnTokens,
    pub(crate) fingerprint: Fingerprint,
    pub(crate) stated: Option<Box<Stated>>,
    pub(crate) shape: Option<Box<ItemShape>>,
    pub(crate) derives: Box<[String]>,
    pub(crate) doc: Option<Box<str>>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct FileText(pub(crate) Arc<str>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tok {
    at: u32,
    end: u32,
}

const LOCAL: u32 = u32::MAX;
const OWN: u32 = u32::MAX - 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnTokens {
    tokens: Box<[Tok]>,
    // For each member, the index in `tokens` before which that member's tokens belong.
    splits: Box<[u32]>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Part {
    Tok(Tok),
    Member(usize),
}

/// One token of an item, as [`CodeItem::tokens`] gives it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CodeToken<'t>(Token<'t>);

impl<'t> CodeToken<'t> {
    /// The source text, or `None` for a placeholder that stands for a local name or the item's own name.
    #[must_use]
    pub fn as_text(&self) -> Option<&'t str> {
        match self.0 {
            Token::Text(text) => Some(text),
            Token::Local(_) | Token::Own => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Token<'t> {
    Text(&'t str),
    Local(u32),
    Own,
}

// Keywords after which `(` opens a group or tuple and not a call.
const BEFORE_A_GROUP: [&str; 19] = [
    "as", "box", "break", "const", "do", "dyn", "else", "if", "impl", "in", "let", "match", "move",
    "mut", "ref", "return", "static", "while", "yield",
];

#[derive(Default)]
struct Brackets<'t> {
    open: Vec<Bracket>,
    before: [Option<Token<'t>>; 2],
}

struct Bracket {
    groups: bool,
    angles: u32,
    commas: u32,
}

impl<'t> Brackets<'t> {
    fn read(&mut self, token: Token<'t>) -> bool {
        let mut makes_tuple = false;
        match (token, self.open.last_mut()) {
            (Token::Text(mark @ ("(" | "[" | "{")), _) => self.open.push(Bracket {
                groups: mark == "(" && !self.after_a_callee(),
                angles: 0,
                commas: 0,
            }),
            (Token::Text(")" | "]" | "}"), Some(_)) => {
                let last = self.before[1] == Some(Token::Text(","));
                makes_tuple = (self.open.pop())
                    .is_some_and(|closed| closed.groups && closed.commas == 1 && last);
            }
            (Token::Text("<"), Some(at)) => at.angles += 1,
            (Token::Text(">"), Some(at)) => at.angles = at.angles.saturating_sub(1),
            (Token::Text(","), Some(at)) if at.angles == 0 => at.commas += 1,
            (Token::Text(_) | Token::Local(_) | Token::Own, _) => {}
        }
        self.before = [self.before[1], Some(token)];
        makes_tuple
    }

    fn after_a_callee(&self) -> bool {
        match self.before {
            [Some(Token::Text("'")), _] | [_, None] => false,
            [_, Some(Token::Local(_) | Token::Own)] => true,
            [_, Some(Token::Text(text))] => {
                matches!(text, ")" | "]" | ">" | "?" | "!")
                    || (text.starts_with(|c: char| c.is_alphabetic() || c == '_')
                        && !BEFORE_A_GROUP.contains(&text))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Body {
    pub(crate) span: Range<usize>,
    pub(crate) broken: bool,
}

/// Hashes of an item's tokens, one for its declaration and one for its body.
///
/// `Display` writes them as `shape.body`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Fingerprint {
    pub(crate) shape: ShortHash,
    pub(crate) body: ShortHash,
}

/// A naming convention of identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCase {
    /// `snake_case`.
    Snake,
    /// `PascalCase`.
    Pascal,
    /// `SCREAMING_SNAKE_CASE`.
    Upper,
}

impl NameCase {
    fn format_str(self, name: &str) -> String {
        match self {
            NameCase::Snake => name.to_snake_case(),
            NameCase::Pascal => name.to_upper_camel_case(),
            NameCase::Upper => name.to_shouty_snake_case(),
        }
    }

    /// The identifier that writes `name` in this case.
    #[must_use]
    pub fn of_name(self, name: &Name) -> CodeIdent {
        CodeIdent(self.format_str(name.as_str()).into_boxed_str())
    }

    /// Converts `ident` to this case.
    #[must_use]
    pub fn ident(self, ident: &CodeIdent) -> CodeIdent {
        CodeIdent(self.format_str(&ident.0).into_boxed_str())
    }

    /// Like [`Self::ident`] for any word, or `None` if nothing is left after conversion.
    #[must_use]
    pub fn of_word(self, word: &impl Word) -> Option<CodeIdent> {
        let raw = word.word().to_string();
        let cased = self.format_str(&raw);
        (!cased.is_empty()).then(|| CodeIdent(cased.into_boxed_str()))
    }

    /// The snake-case name of `ident`, if converting that name to this case gives `ident` back exactly.
    #[must_use]
    pub fn to_name(self, ident: &CodeIdent) -> Option<Name> {
        let snake = ident.0.to_snake_case();
        (self.format_str(&snake) == *ident.0)
            .then(|| snake.parse().ok())
            .flatten()
    }
}

/// A non-empty set of item kinds whose names all follow one [`NameCase`].
///
/// ```compile_fail
/// use fair_code::{CasedKinds, ItemKind};
///
/// // A function's name and a struct's name follow different cases.
/// const MIXED: CasedKinds = CasedKinds::__fixed(&[ItemKind::FUNCTION, ItemKind::STRUCT]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CasedKinds {
    kinds: &'static [ItemKind],
    case: NameCase,
}

impl CasedKinds {
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(kinds: &'static [ItemKind]) -> CasedKinds {
        assert!(!kinds.is_empty(), "cased kinds hold a kind");
        // A first kind with no case fails the loop's first assert, so the fallback is never kept.
        let case = match kinds[0].case() {
            Some(case) => case,
            None => NameCase::Snake,
        };
        let mut at = 0;
        while at < kinds.len() {
            assert!(
                matches!(kinds[at].case(), Some(other) if other as u8 == case as u8),
                "each of cased kinds has a case, and they share one"
            );
            at += 1;
        }
        CasedKinds { kinds, case }
    }

    /// The kinds.
    #[must_use]
    pub fn kinds(self) -> &'static [ItemKind] {
        self.kinds
    }

    /// The case they share.
    #[must_use]
    pub fn case(self) -> NameCase {
        self.case
    }
}

/// One thing a `use` item or `extern crate` rename brings into scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeImport {
    /// The segments of the imported path.
    pub path: Vec<String>,
    /// The name it is bound to, or `None` for a glob.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeRef {
    pub(crate) path: Vec<String>,
    pub(crate) shape: RefShape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefShape {
    Type,
    Value,
    Either,
    Macro,
    Method(Receiver),
    Import(String),
    Glob,
    ImplFor,
    Implements,
    Plumbing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Receiver {
    Unseen,
    Of(CodeType),
    Given(Vec<String>),
    Returned(Box<Receiver>, String),
    Field(Box<Receiver>, Field),
    Tried(Box<Receiver>),
    Iterated(Box<Receiver>),
    Matched(Box<Receiver>, Vec<String>, Field),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Field {
    Named(String),
    At(usize),
}

impl Receiver {
    pub(crate) fn then(self, then: impl FnOnce(Box<Receiver>) -> Receiver) -> Receiver {
        match self {
            Receiver::Unseen => Receiver::Unseen,
            seen => then(Box::new(seen)),
        }
    }
}

impl RefShape {
    pub(crate) fn is_method(&self) -> bool {
        matches!(self, RefShape::Method(_))
    }

    pub(crate) fn is_type(&self) -> bool {
        matches!(self, RefShape::Type)
    }

    pub(crate) fn is_impl_for(&self) -> bool {
        matches!(self, RefShape::ImplFor)
    }

    pub(crate) fn is_implements(&self) -> bool {
        matches!(self, RefShape::Implements)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Signed(pub(crate) bool);

impl CodeItems {
    pub(crate) fn new(entries: Vec<Entry>) -> CodeItems {
        let mut items = CodeItems {
            entries,
            self_values: BTreeMap::new(),
            by_symbol: Box::new([]),
            hygiene: Box::new([]),
            crate_forbids: Box::new([]),
            crate_denies: Box::new([]),
            crate_warns: Box::new([]),
            facts_methods: Box::new([]),
            proc_macro_exports: Box::new([]),
            parse_error: false,
        };
        let mut placed: Vec<Address> = (items.addressed())
            .filter(|(_, item)| item.symbol.is_some())
            .map(|(at, _)| at)
            .collect();
        // A stable sort keeps items that share a symbol in file order, so a lookup gives the first.
        placed.sort_by(|a, b| {
            (items.at(a).map(CodeItem::symbol)).cmp(&items.at(b).map(CodeItem::symbol))
        });
        items.by_symbol = placed.into_boxed_slice();
        items
    }

    pub(crate) fn addressed(&self) -> impl Iterator<Item = (Address, &CodeItem)> {
        let mut stack: Vec<(Vec<u32>, &CodeItem)> = Vec::new();
        for (at, entry) in self.entries.iter().enumerate().rev() {
            if let Entry::Item(item) = entry {
                stack.push((vec![index(at)], item));
            }
        }
        std::iter::from_fn(move || {
            let (at, item) = stack.pop()?;
            for (member, inner) in item.members.iter().enumerate().rev() {
                let mut deeper = at.clone();
                deeper.push(index(member));
                stack.push((deeper, inner));
            }
            Some((Address(at.into_boxed_slice()), item))
        })
    }

    pub(crate) fn at(&self, at: &Address) -> Option<&CodeItem> {
        let mut steps = at.steps();
        let mut item = self.entries.get(steps.next()?)?.item()?;
        for step in steps {
            item = item.members.get(step)?;
        }
        Some(item)
    }

    pub(crate) fn state(&mut self, at: &Address, stated: Stated) {
        let mut steps = at.steps();
        let mut item = match steps.next().and_then(|entry| self.entries.get_mut(entry)) {
            Some(Entry::Item(item)) => item,
            Some(Entry::Unread(_)) | None => return,
        };
        for step in steps {
            let Some(member) = item.members.get_mut(step) else {
                return;
            };
            item = member;
        }
        item.stated = Some(Box::new(stated));
    }

    pub(crate) fn address(&self, symbol: &Symbol) -> Option<&Address> {
        let first = (self.by_symbol)
            .partition_point(|at| self.at(at).and_then(CodeItem::symbol) < Some(symbol));
        let at = self.by_symbol.get(first)?;
        (self.at(at)?.symbol() == Some(symbol)).then_some(at)
    }

    /// The type and trait that hold the item of `symbol`, if an impl or a trait holds it.
    #[must_use]
    pub fn holder<'s>(&self, symbol: &'s Symbol) -> Option<Holder<'s>> {
        let owner = self.at(&self.address(symbol)?.owner()?)?;
        (matches!(owner.kind().0, Kind::Impl | Kind::Trait))
            .then(|| symbol.holder())
            .flatten()
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The hygiene findings in the non-test code of the file.
    #[must_use]
    pub fn hygiene(&self) -> &[HygieneSite] {
        &self.hygiene
    }

    pub(crate) fn set_hygiene(&mut self, sites: Vec<HygieneSite>) {
        self.hygiene = sites.into_boxed_slice();
    }

    /// The lints that inner `forbid` attributes of the file name.
    #[must_use]
    pub fn crate_forbids(&self) -> &[Box<str>] {
        &self.crate_forbids
    }

    /// The lints that inner `deny` attributes of the file name.
    #[must_use]
    pub fn crate_denies(&self) -> &[Box<str>] {
        &self.crate_denies
    }

    /// The lints that inner `warn` attributes of the file name.
    #[must_use]
    pub fn crate_warns(&self) -> &[Box<str>] {
        &self.crate_warns
    }

    pub(crate) fn set_crate_lints(
        &mut self,
        forbids: Vec<Box<str>>,
        denies: Vec<Box<str>>,
        warns: Vec<Box<str>>,
    ) {
        self.crate_forbids = forbids.into_boxed_slice();
        self.crate_denies = denies.into_boxed_slice();
        self.crate_warns = warns.into_boxed_slice();
    }

    pub(crate) fn facts_methods_for<'a>(
        &'a self,
        type_name: &'a str,
    ) -> impl Iterator<Item = &'a FactsMethod> {
        self.facts_methods
            .iter()
            .filter(move |entry| entry.of.last_name() == type_name)
            .map(|entry| &entry.method)
    }

    pub(crate) fn facts_accessors<'a>(
        &'a self,
        fact: &'a Symbol,
    ) -> impl Iterator<Item = (&'a TypePath, &'a CodeItem)> {
        (self.facts_methods.iter())
            .filter(move |entry| entry.fact == *fact)
            .map(|entry| (&entry.of, &entry.accessor))
    }

    pub(crate) fn set_facts_methods(&mut self, methods: Vec<FactsEntry>) {
        self.facts_methods = methods.into_boxed_slice();
    }

    #[must_use]
    pub(crate) fn proc_macro_exports(&self) -> &[ProcMacroExport] {
        &self.proc_macro_exports
    }

    pub(crate) fn set_proc_macro_exports(&mut self, exports: Vec<ProcMacroExport>) {
        self.proc_macro_exports = exports.into_boxed_slice();
    }

    /// Every item at any depth, each before its members.
    pub fn every(&self) -> impl Iterator<Item = &CodeItem> {
        (self.entries.iter())
            .filter_map(Entry::item)
            .flat_map(CodeItem::with_members)
    }

    /// The top-level items and the items of inline modules at any depth, but no other members.
    pub fn declared(&self) -> impl Iterator<Item = &CodeItem> {
        let mut todo: Vec<&CodeItem> = (self.entries.iter())
            .filter_map(Entry::item)
            .rev()
            .collect();
        std::iter::from_fn(move || {
            let item = todo.pop()?;
            if item.kind() == ItemKind::MODULE {
                todo.extend(item.members.iter().rev());
            }
            Some(item)
        })
    }

    /// Like [`Self::declared`], but enters only `pub` modules. A private module is still listed itself.
    pub fn reachable_declared(&self) -> impl Iterator<Item = &CodeItem> {
        let mut todo: Vec<&CodeItem> = (self.entries.iter())
            .filter_map(Entry::item)
            .rev()
            .collect();
        std::iter::from_fn(move || {
            let item = todo.pop()?;
            if item.kind() == ItemKind::MODULE && item.is_public() {
                todo.extend(item.members.iter().rev());
            }
            Some(item)
        })
    }

    /// The names of the top-level `mod name;` declarations.
    pub fn modules_declared(&self) -> impl Iterator<Item = &CodeIdent> {
        (self.entries.iter())
            .filter_map(Entry::item)
            .filter(|item| item.is_outline_module())
            .filter_map(CodeItem::name)
    }

    /// How the top level of the file declares the test module `name`.
    #[must_use]
    pub fn test_module(&self, name: &str) -> TestModule<'_> {
        if self.has_parse_error() {
            return TestModule::Conflict;
        }
        let mut found = self
            .entries
            .iter()
            .filter_map(Entry::item)
            .filter(|item| item.kind == ItemKind::MODULE && item.name_str() == Some(name));
        let Some(item) = found.next() else {
            return TestModule::Absent;
        };
        if found.next().is_none()
            && item.is_outline_module()
            && item.visibility == Visibility::Private
            && item.flags.has(ItemFlags::TEST_MODULE)
            && let Some(name) = item.name()
        {
            TestModule::Declared(name, item.written.clone())
        } else {
            TestModule::Conflict
        }
    }

    /// The impl blocks at any depth, each with its shape.
    pub fn impls(&self) -> impl Iterator<Item = (&CodeItem, &ImplShape)> {
        (self.every()).filter_map(|item| Some((item, item.shape()?.implemented()?)))
    }

    #[must_use]
    pub(crate) fn item(&self, symbol: &Symbol) -> Option<&CodeItem> {
        self.at(self.address(symbol)?)
    }

    /// The name of each item at any depth whose kind declares one, each
    /// once, in order.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn names(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        let declared = self.every().filter(|item| item.kind.declares());
        for name in declared.filter_map(CodeItem::name_str) {
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }

    pub(crate) fn bodies(&self) -> impl Iterator<Item = (&CodeItem, &Body)> {
        self.every()
            .filter_map(|item| Some((item, item.body.as_ref()?)))
    }

    pub(crate) fn set_parse_error(&mut self, parse_error: bool) {
        self.parse_error = parse_error;
    }

    /// Whether some of the file did not parse, so that items or their spans may be wrong.
    #[must_use]
    pub fn has_parse_error(&self) -> bool {
        self.parse_error
            || self
                .entries
                .iter()
                .any(|entry| matches!(entry, Entry::Unread(_)))
    }

    pub(crate) fn find(&self, written: &Symbol) -> Option<&CodeItem> {
        if let Some(exact) = self.item(written) {
            return Some(exact);
        }
        let mut best: Option<(super::symbol::Fit, &CodeItem)> = None;
        for item in self.every() {
            let Some(symbol) = item.symbol() else {
                continue;
            };
            let fit = symbol.fit(written).or_else(|| {
                item.macro_generated()
                    .then(|| symbol.fit_trait_path(written))
                    .flatten()
            });
            let Some(fit) = fit else {
                continue;
            };
            // Among equal fits, the first item in file order wins.
            if best.is_none_or(|(prev, _)| fit < prev) {
                best = Some((fit, item));
            }
        }
        best.map(|(_, item)| item)
    }
}

impl Address {
    pub(crate) fn steps(&self) -> impl Iterator<Item = usize> {
        self.0.iter().map(|&at| u32_index(at))
    }

    pub(crate) fn member(&self, at: usize) -> Address {
        let mut deeper = self.0.to_vec();
        deeper.push(index(at));
        Address(deeper.into_boxed_slice())
    }

    pub(crate) fn owner(&self) -> Option<Address> {
        let (_, up) = self.0.split_last()?;
        (!up.is_empty()).then(|| Address(up.into()))
    }
}

impl Entry {
    pub(crate) fn span(&self) -> Range<usize> {
        match self {
            Entry::Item(item) => item.span(),
            Entry::Unread(unread) => unread.span(),
        }
    }

    pub(crate) fn item(&self) -> Option<&CodeItem> {
        match self {
            Entry::Item(item) => Some(item),
            Entry::Unread(_) => None,
        }
    }

    pub(crate) fn starting(mut self, start: usize) -> Entry {
        match &mut self {
            Entry::Item(item) => item.span.start = start,
            Entry::Unread(unread) => unread.span.start = start,
        }
        self
    }

    pub(crate) fn ending(&mut self, end: usize) {
        match self {
            Entry::Item(item) => item.span.end = end,
            Entry::Unread(unread) => unread.span.end = end,
        }
    }
}

impl Unread {
    pub(crate) fn new(span: Range<usize>) -> Unread {
        Unread { span }
    }

    pub(crate) fn span(&self) -> Range<usize> {
        self.span.clone()
    }
}

impl CodeItem {
    /// The item's identity within its file, if it has one.
    #[must_use]
    pub fn symbol(&self) -> Option<&Symbol> {
        self.symbol.as_ref()
    }

    /// The item's name, if its symbol has one.
    #[must_use]
    pub fn name(&self) -> Option<&CodeIdent> {
        self.symbol.as_ref().and_then(Symbol::name)
    }

    pub(crate) fn name_str(&self) -> Option<&str> {
        self.name().map(|ident| &*ident.0)
    }

    /// The key that sorts items of one file by where they start.
    #[must_use]
    pub fn source_order(&self) -> SourceOrder {
        SourceOrder(self.span.start)
    }

    pub(crate) fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// The source text of the item, including its outer attributes and doc comments.
    #[must_use]
    pub fn written(&self) -> &str {
        &self.text.0[self.written.clone()]
    }

    /// Whether the item is test code.
    #[must_use]
    pub fn test(&self) -> bool {
        self.flags.has(ItemFlags::TEST)
    }

    /// Whether the item is not test code and carries no `cfg` or `cfg_attr`, on itself or on its file.
    ///
    /// Enclosing items are not considered. See [`CodeFiles::unconditional_item`](crate::CodeFiles::unconditional_item) for that.
    #[must_use]
    pub fn unconditional(&self) -> bool {
        !self.test() && !self.flags.has(ItemFlags::CONDITIONAL)
    }

    /// Whether the item has a `<...>` parameter list.
    #[must_use]
    pub fn has_generic_parameters(&self) -> bool {
        self.flags.has(ItemFlags::GENERIC)
    }

    /// Whether the item is a struct that no attribute can pack, so its fields can be borrowed.
    #[must_use]
    pub fn can_borrow_fields(&self) -> bool {
        self.flags.has(ItemFlags::BORROW_FIELDS)
    }

    /// What sort of item it is.
    #[must_use]
    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    /// Whether a `derive` names `Default`.
    #[must_use]
    pub fn derives_default(&self) -> bool {
        self.flags.has(ItemFlags::DERIVES_DEFAULT)
    }

    /// Whether it has `#[should_panic]`.
    #[must_use]
    pub fn should_panic(&self) -> bool {
        self.flags.has(ItemFlags::SHOULD_PANIC)
    }

    /// Whether it has `#[must_use]`.
    #[must_use]
    pub fn is_must_use(&self) -> bool {
        self.flags.has(ItemFlags::MUST_USE)
    }

    /// Whether it has `#[non_exhaustive]`.
    #[must_use]
    pub fn is_non_exhaustive(&self) -> bool {
        self.flags.has(ItemFlags::NON_EXHAUSTIVE)
    }

    /// Whether it is a `macro_rules!` with `#[macro_export]`.
    #[must_use]
    pub fn is_macro_export(&self) -> bool {
        self.flags.has(ItemFlags::MACRO_EXPORT)
    }

    /// Whether the item comes from expanding a macro call.
    #[must_use]
    pub fn macro_generated(&self) -> bool {
        self.flags.has(ItemFlags::MACRO_GENERATED)
    }

    /// The outer doc comments and doc attributes, without comment markers.
    #[must_use]
    pub fn doc(&self) -> Option<&str> {
        self.doc.as_deref()
    }

    /// The last path segment of each derive it lists.
    #[must_use]
    pub fn derived_names(&self) -> &[String] {
        &self.derives
    }

    pub(crate) fn is_outline_module(&self) -> bool {
        self.kind == ItemKind::MODULE && !self.flags.has(ItemFlags::INLINE_MODULE)
    }

    /// Whether its visibility is an unrestricted `pub`.
    #[must_use]
    pub fn is_public(&self) -> bool {
        self.visibility == Visibility::Public
    }

    /// Who may name the item.
    #[must_use]
    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// The items nested directly in this one, in source order.
    #[must_use]
    pub fn members(&self) -> &[CodeItem] {
        &self.members
    }

    /// The members that are functions, each with its signature.
    pub fn methods(&self) -> impl Iterator<Item = (&CodeItem, &CodeSignature)> {
        (self.members.iter()).filter_map(|member| Some((member, member.shape()?.signature()?)))
    }

    /// The code tokens of the item and its members.
    ///
    /// Local names and the item's own name are placeholders, so renaming them does not change the tokens.
    pub fn tokens(&self) -> impl Iterator<Item = CodeToken<'_>> {
        Spliced {
            stack: vec![(self, 0, 0)],
        }
    }

    pub(crate) fn reflow_hash(&self) -> fair_base::ShortHash {
        if self.macro_generated() {
            return self.fingerprint.hash();
        }
        let mut stream = String::new();
        let mut comma = None;
        let mut brackets = Brackets::default();
        // A trailing comma is formatting and is dropped, unless it makes a one-element tuple.
        for token in self.tokens() {
            let closes = matches!(token.0, Token::Text(")" | "]" | "}" | ">"));
            let makes_tuple = brackets.read(token.0);
            if let Some(held) = comma.take()
                && (makes_tuple || !closes)
            {
                push_token(&mut stream, held);
            }
            if token.0 == Token::Text(",") {
                comma = Some(token);
            } else {
                push_token(&mut stream, token);
            }
        }
        fair_base::ShortHash::wide(&stream)
    }

    /// The hashes of its tokens.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    /// What the item declares as structure, if it was read.
    #[must_use]
    pub fn shape(&self) -> Option<&ItemShape> {
        self.shape.as_deref()
    }

    /// The constant value the item states, if it was read.
    #[must_use]
    pub fn value(&self) -> Option<&CodeConst> {
        self.stated.as_deref()?.value.as_ref()
    }

    pub(crate) fn refs(&self) -> &[CodeRef] {
        &self.refs
    }

    /// The paths the item refers to, as their written segments.
    pub fn referenced_paths(&self) -> impl Iterator<Item = &[String]> {
        self.refs.iter().map(|r| r.path.as_slice())
    }

    /// The referenced paths that name a value, or may name either a value or a type.
    pub fn named_values(&self) -> impl Iterator<Item = &[String]> {
        (self.refs.iter())
            .filter(|r| matches!(r.shape, RefShape::Value | RefShape::Either))
            .map(|r| r.path.as_slice())
    }

    /// The referenced paths that name a type.
    pub fn named_types(&self) -> impl Iterator<Item = &[String]> {
        (self.refs.iter())
            .filter(|r| r.shape.is_type())
            .map(|r| r.path.as_slice())
    }

    pub(crate) fn signed(&self) -> bool {
        self.kind.facts::<Signed>().0
    }

    pub(crate) fn with_members(&self) -> impl Iterator<Item = &CodeItem> {
        Every {
            stack: vec![std::slice::from_ref(self).iter()],
        }
    }
}

struct Every<'i> {
    stack: Vec<std::slice::Iter<'i, CodeItem>>,
}

impl<'i> Iterator for Every<'i> {
    type Item = &'i CodeItem;

    fn next(&mut self) -> Option<&'i CodeItem> {
        loop {
            let level = self.stack.last_mut()?;
            match level.next() {
                Some(item) => {
                    self.stack.push(item.members.iter());
                    return Some(item);
                }
                None => {
                    self.stack.pop();
                }
            }
        }
    }
}

struct Spliced<'i> {
    stack: Vec<(&'i CodeItem, usize, usize)>,
}

impl<'i> Iterator for Spliced<'i> {
    type Item = CodeToken<'i>;

    fn next(&mut self) -> Option<CodeToken<'i>> {
        loop {
            let (item, own, member) = self.stack.last_mut()?;
            let item: &'i CodeItem = item;
            let split = item.tokens.splits.get(*member);
            if split.is_some_and(|&split| u32_index(split) <= *own) {
                *member += 1;
                if let Some(inner) = item.members.get(*member - 1) {
                    self.stack.push((inner, 0, 0));
                }
                continue;
            }
            if let Some(&tok) = item.tokens.tokens.get(*own) {
                *own += 1;
                return Some(item.text.token(tok));
            }
            self.stack.pop();
        }
    }
}

impl OwnTokens {
    pub(crate) fn empty(member_count: usize) -> OwnTokens {
        OwnTokens {
            tokens: Box::new([]),
            splits: vec![0; member_count].into_boxed_slice(),
        }
    }
}

impl Tok {
    pub(crate) const OWN: Tok = Tok { at: 0, end: OWN };

    pub(crate) fn span(span: Range<usize>) -> Tok {
        // Clamped so that an offset never equals the `LOCAL` or `OWN` marker.
        let at = |n: usize| u32::try_from(n).unwrap_or(u32::MAX).min(OWN - 1);
        Tok {
            at: at(span.start),
            end: at(span.end),
        }
    }

    pub(crate) fn local(nth: usize) -> Tok {
        Tok {
            at: u32::try_from(nth).unwrap_or(u32::MAX),
            end: LOCAL,
        }
    }
}

impl FileText {
    fn token(&self, tok: Tok) -> CodeToken<'_> {
        CodeToken(match tok.end {
            LOCAL => Token::Local(tok.at),
            OWN => Token::Own,
            end => {
                let at = |n: u32| usize::try_from(n).unwrap_or(usize::MAX);
                Token::Text(self.0.get(at(tok.at)..at(end)).unwrap_or_default())
            }
        })
    }

    pub(crate) fn own_tokens(
        &self,
        shape: &[Part],
        body: &[Part],
        members: &[CodeItem],
    ) -> (OwnTokens, Fingerprint) {
        let mut tokens = Vec::new();
        let mut splits = Vec::with_capacity(members.len());
        let mut streams = [String::new(), String::new()];
        for (parts, out) in [shape, body].into_iter().zip(&mut streams) {
            for part in parts {
                let upto = match *part {
                    Part::Tok(tok) => {
                        push_token(out, self.token(tok));
                        tokens.push(tok);
                        continue;
                    }
                    Part::Member(at) => at + 1,
                };
                while splits.len() < upto.min(members.len()) {
                    members[splits.len()]
                        .tokens()
                        .for_each(|t| push_token(out, t));
                    splits.push(index(tokens.len()));
                }
            }
        }
        let [shape_stream, mut body_stream] = streams;
        for member in &members[splits.len()..] {
            member
                .tokens()
                .for_each(|t| push_token(&mut body_stream, t));
            splits.push(index(tokens.len()));
        }
        let own = OwnTokens {
            tokens: tokens.into_boxed_slice(),
            splits: splits.into_boxed_slice(),
        };
        let fingerprint = Fingerprint {
            shape: ShortHash::wide(&shape_stream),
            body: ShortHash::wide(&body_stream),
        };
        (own, fingerprint)
    }
}

fn push_token(out: &mut String, token: CodeToken<'_>) {
    let _ = match token.0 {
        Token::Text(text) => write!(out, "{text}{TOKEN_END}"),
        Token::Local(at) => write!(out, "${at}{TOKEN_END}"),
        Token::Own => write!(out, "${TOKEN_END}"),
    };
}

pub(super) fn token_hash(text: impl fmt::Display) -> ShortHash {
    ShortHash::wide(&format!("{text}{TOKEN_END}"))
}

fn u32_index(at: u32) -> usize {
    usize::try_from(at).unwrap_or(usize::MAX)
}

const TOKEN_END: char = '\u{1f}';

fn index(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

impl fmt::Debug for FileText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FileText({} bytes)", self.0.len())
    }
}

impl Body {
    pub(crate) fn span(&self) -> Range<usize> {
        self.span.clone()
    }
}

impl Fingerprint {
    #[must_use]
    pub(crate) fn hash(self) -> ShortHash {
        struct StackBuf {
            bytes: [u8; 24],
            len: usize,
        }
        impl fmt::Write for StackBuf {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                let bytes = s.as_bytes();
                let end = self.len.saturating_add(bytes.len());
                if end > self.bytes.len() {
                    return Err(fmt::Error);
                }
                self.bytes[self.len..end].copy_from_slice(bytes);
                self.len = end;
                Ok(())
            }
        }
        let mut buf = StackBuf {
            bytes: [0u8; 24],
            len: 0,
        };
        if write!(buf, "{}.{}", self.shape, self.body).is_ok() {
            ShortHash::of(&buf.bytes[..buf.len])
        } else {
            ShortHash::of(format!("{}.{}", self.shape, self.body))
        }
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.shape, self.body)
    }
}
