//! A source file's items as the one reading gives them: each item read once
//! with its symbol, kind, visibility, signature, references, members, body,
//! tokens and fingerprint, and the text the reader cannot read as an item
//! as a case of its own. Every list a caller asks of a file is a filter
//! over these items.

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

/// A Rust identifier as code reading normalizes it, with any leading `r#` raw
/// prefix stripped once.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CodeIdent(pub(crate) Box<str>);

impl CodeIdent {
    /// An identifier as Rust resolves its binding, including under a raw spelling.
    pub(crate) fn bare(raw: &str) -> &str {
        raw.strip_prefix("r#").unwrap_or(raw)
    }

    /// Normalizes a Rust identifier read from source, stripping any leading `r#`.
    pub(crate) fn new(raw: &str) -> CodeIdent {
        CodeIdent(Self::bare(raw).into())
    }

    /// As a design [`Name`], when its spelling is already a valid one.
    #[must_use]
    pub fn as_name(&self) -> Option<Name> {
        self.0.parse().ok()
    }

    /// As a design [`Name`], prefixing a leading `_` with `n` so Rust identifiers like `_foo` become valid design names.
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

/// A Rust path of normalized identifiers, joined by `::` when displayed.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct CodePath(Box<[CodeIdent]>);

impl CodePath {
    /// Builds a path from its identifier segments.
    pub(crate) fn new(segments: impl IntoIterator<Item = CodeIdent>) -> CodePath {
        CodePath(segments.into_iter().collect())
    }

    /// Whether this path starts with `prefix`.
    #[must_use]
    pub fn starts_with(&self, prefix: &CodePath) -> bool {
        self.0.starts_with(&prefix.0)
    }

    /// How many segments it has.
    pub(crate) fn steps(&self) -> usize {
        self.0.len()
    }

    /// Whether this path starts with the first `steps` segments of `other`, or all of them where it has fewer.
    pub(crate) fn starts_with_first(&self, other: &CodePath, steps: usize) -> bool {
        self.0.starts_with(&other.0[..steps.min(other.0.len())])
    }

    /// A `num::NonZero*` integer alias by path. The caller checks the crate.
    #[must_use]
    pub fn nonzero_integer(&self) -> Option<fair_base::NonZeroInt> {
        let [parent, child] = &*self.0 else {
            return None;
        };
        if parent.0.as_ref() != "num" {
            return None;
        }
        child.0.parse().ok()
    }

    /// A standard map in `krate`, directly in `collections` or through its defining module.
    #[must_use]
    pub fn map_kind(&self, krate: &CrateName) -> Option<RustMap> {
        let (parent, rest) = self.0.split_first()?;
        if parent.0.as_ref() != "collections" {
            return None;
        }
        let (name, via) = rest.split_last()?;
        let kind = name.0.parse().ok()?;
        let module = match (krate.as_str(), kind) {
            ("std" | "alloc", RustMap::BTree) => "btree_map",
            ("std", RustMap::Hash) => "hash_map",
            _ => return None,
        };
        (via.is_empty() || matches!(via, [m] if m.0.as_ref() == module)).then_some(kind)
    }

    /// The item a standard named iterator in `krate` gives, of its type arguments `args`: a
    /// borrow of each member of a slice or set, each member a vector or set gives up, a map's
    /// entries as pairs, borrowed or given up, or its keys or values.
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

    /// Its segments in order, each converted to snake case and joined by `_` for a flat design stem.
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

/// An opaque ordering key for items within one source file, in source order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct SourceOrder(usize);

/// Language-agnostic category of a production-code hygiene site.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum HygieneKind {
    /// An `unsafe` block or unsafe item in production code.
    Unsafe,
    /// An `#[allow(...)]` or `#![allow(...)]` suppression in production code.
    Suppression,
    /// An unguarded panic call (`unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`) in production code.
    Panic,
    /// A silently swallowed error (`Err(_) => {}` or `Err(_) => ()`) in production code.
    SilentDrop,
    /// A public glob re-export (`pub use foo::*;`) in production code.
    GlobExport,
}

impl HygieneKind {
    /// Short lowercase label for diagnostics.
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

/// One production-code hygiene finding recorded while reading a source file.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct HygieneSite {
    /// Category of the finding.
    pub kind: HygieneKind,
    /// 1-based line number in the source file.
    pub line: std::num::NonZeroU32,
    /// Short description of the construct found.
    pub detail: Box<str>,
}

/// One comment line in a source file that cites a path existing in a folder
/// [`fair_base::KeptFolder`] names.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct KeptCitation {
    /// 1-based line number in the file.
    pub line: std::num::NonZeroU32,
    /// The cited path as written in the comment.
    pub cited: Box<str>,
}

/// One orthogonal AST slice of a Rust source file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SourceSlice {
    /// Non-test code tokens (items, non-doc attributes, crate lints), excluding comments. The
    /// outer docs a clap derive prints as help are code.
    Production,
    /// Non-test executable code tokens, excluding both regular comments and clap CLI help docs
    /// or help-only attributes (`about`, `long_about`, `help`, `long_help`, `before_help`,
    /// `after_help`, `before_long_help`, `after_long_help`, `help_heading`).
    Logic,
    /// Clap CLI help doc comments and help-only attribute arguments on `Parser`, `Args`,
    /// `Subcommand`, and `ValueEnum` items.
    HelpDocs,
    /// Test-only code tokens (`#[cfg(test)]`, `#[test]` items), excluding comments.
    Test,
    /// Comments and literal `#[doc = "..."]` / `#![doc = "..."]` attributes, less the outer docs
    /// a clap derive prints.
    Comments,
}

/// One clap CLI help entry extracted from a Rust source file (`///` doc or help attribute).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct ClapHelpItem {
    /// 1-based starting line number in the file.
    pub line: std::num::NonZeroU32,
    /// Nearest enclosing or attached Rust symbol path (for example `Cli::env` or `Command::List`).
    pub anchor: Box<str>,
    /// Source kind (`"doc"`, `"about"`, `"long_about"`, `"after_help"`, `"help"`, etc.).
    pub kind: Box<str>,
    /// Help text body.
    pub text: Box<str>,
}

/// Syntax kind of a Rust comment or literal doc attribute.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CommentKind {
    /// Plain `//` line comment.
    Line,
    /// Plain `/* ... */` block comment.
    Block,
    /// Outer doc comment (`///`, `/** ... */`, or `#[doc = "..."]`).
    OuterDoc,
    /// Inner doc comment (`//!`, `/*! ... */`, or `#![doc = "..."]`).
    InnerDoc,
}

/// Which comments [`crate::ReadFile::strip_comments`] targets.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CommentScope {
    /// Comments outside `#[cfg(test)]` and `#[test]` items.
    Production,
    /// Every comment in the file, including inside test code.
    All,
}

/// One comment or literal doc attribute extracted from a Rust source file.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub struct SourceComment {
    /// 1-based starting line number in the file.
    pub line: std::num::NonZeroU32,
    /// Comment form.
    pub kind: CommentKind,
    /// Whether the comment sits inside or attaches to test code.
    pub in_test: bool,
    /// Nearest enclosing or attached item symbol, or `None` for unattached file-level comments.
    pub anchor: Option<Box<str>>,
    /// Comment body with syntax delimiters removed.
    pub text: Box<str>,
}

/// Result of stripping selected comments from a Rust source file.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct StrippedComments {
    /// Comments removed from the source file, in source order.
    pub removed: Vec<SourceComment>,
    /// Source text with every comment in `removed` cleanly stripped.
    pub text: String,
}

/// One inherent accessor method generated by `#[facts(of = <Type>)]` on a trait.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct FactsMethod {
    /// Generated accessor method name (snake case with a trailing `_` for Rust 2024 keywords on
    /// associated constants).
    pub name: Box<str>,
    /// Normalized single-line accessor signature (`fn name(self, ...) -> Ret`) with comments
    /// removed.
    pub signature: Box<str>,
}

/// A method `#[facts(of = <target>)]` writes on its target for one item of the trait.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct FactsEntry {
    /// The target's path as the attribute writes it.
    pub(crate) of: TypePath,
    /// The symbol of the trait's `const` or `fn` the method is written for.
    pub(crate) fact: Symbol,
    pub(crate) method: FactsMethod,
    /// The method, read as an item of the target's impl.
    pub(crate) accessor: CodeItem,
}

/// Proc-macro item metadata recorded from `#[proc_macro]`, `#[proc_macro_attribute]`, or
/// `#[proc_macro_derive(Name, ...)]` on a non-test function.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct ProcMacroExport {
    /// Exported macro or derive name (`Name` for `#[proc_macro_derive(Name, ...)]`, or the
    /// function's own name).
    pub name: Box<str>,
    /// Whether `#[proc_macro_derive(..., attributes(...))]` declares helper attributes.
    pub has_helper_attrs: bool,
    /// Outer doc comment text attached to the proc-macro function, if any.
    pub doc: Option<Box<str>>,
}

/// Values and equality on one owner, kept apart until the revision establishes the derive's origin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SelfValues {
    pub(crate) factories: Vec<Factory>,
    pub(crate) declared: Vec<(CodeIdent, Visibility)>,
    pub(crate) built: Vec<(CodeIdent, Visibility)>,
    pub(crate) equality: bool,
}

/// A safe, synchronous inherent function with no inputs returning its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Factory {
    pub(crate) name: CodeIdent,
    pub(crate) reach: Visibility,
    /// The result names the type relative to the crate root.
    pub(crate) root_only: bool,
}

/// A file's items as far as they read: each top-level entry in order.
/// The spans of the entries run on from one another, so each starts where
/// the one before ended and holds the comments and attributes in between,
/// past the file's own header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeItems {
    entries: Vec<Entry>,
    /// Values and constructors of their owner’s type, including constants built by Is.
    pub(crate) self_values: BTreeMap<Symbol, SelfValues>,
    /// The place of each item with a symbol, by its symbol, two of one
    /// symbol in the order the file holds them.
    by_symbol: Box<[Address]>,
    /// Production-code hygiene sites recorded while the parse lived.
    hygiene: Box<[HygieneSite]>,
    /// Lint names enforced by inner `#![forbid(...)]` attributes on the file.
    crate_forbids: Box<[Box<str>]>,
    /// Lint names enforced by inner `#![deny(...)]` attributes on the file.
    crate_denies: Box<[Box<str>]>,
    /// Lint names weakened by inner `#![warn(...)]` attributes on the file.
    crate_warns: Box<[Box<str>]>,
    /// Inherent accessor methods generated by non-test `#[facts(of = ...)]` traits in this file.
    facts_methods: Box<[FactsEntry]>,
    /// Non-test proc-macro exports declared in this file.
    proc_macro_exports: Box<[ProcMacroExport]>,
    /// Whether the parser reported a syntax error anywhere in the file.
    parse_error: bool,
}

/// Where an item stands among a file's items: its entry, then its place
/// among the members of each item down to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Address(Box<[u32]>);

/// One top-level stretch of a file: an item the reader reads, or text it
/// cannot read as one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "nearly every entry is an item, and boxing each costs an allocation per item"
)]
pub(crate) enum Entry {
    /// An item.
    Item(CodeItem),
    /// Text the reader cannot read as an item, whatever it seems to declare.
    Unread(Unread),
}

/// Text the reader cannot read as an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unread {
    span: Range<usize>,
}

/// Compact boolean metadata flags parsed for a [`CodeItem`].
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

/// Whether a file can host a private out-of-line test module of a given name.
pub enum TestModule<'a> {
    /// No such declaration.
    Absent,
    /// Another declaration uses that name, or the file does not parse.
    Conflict,
    /// The unique declaration, including its attribute in the source range.
    Declared(&'a CodeIdent, Range<usize>),
}

/// One item of a file, read once. A member's span is its own text, from its
/// first token to its last. Only the reader makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeItem {
    /// None for an item that declares no name: a use, an extern crate, a
    /// statement the grammar reads where Rust has none.
    pub(crate) symbol: Option<Symbol>,
    pub(crate) span: Range<usize>,
    /// Its exact source with its outer attributes, before file spans widen to meet.
    pub(crate) written: Range<usize>,
    /// The line its own first token is on, which a top-level item's widened
    /// span does not give; none for a macro item with no head or body token.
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
    /// What it states beside its signature, read while its file's parse
    /// was alive, for an item that states anything more.
    pub(crate) stated: Option<Box<Stated>>,
    /// What it states as structure, for a kind that states any.
    pub(crate) shape: Option<Box<ItemShape>>,
    /// Last-segment names listed in outer `#[derive(...)]` attributes on this item.
    pub(crate) derives: Box<[String]>,
    /// Outer doc comment text attached directly to this item (`///`, `/** ... */`, or literal
    /// `#[doc = "..."]`), in source order with syntax delimiters removed.
    pub(crate) doc: Option<Box<str>>,
}

/// The text of the file an item was read from, which its tokens index.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct FileText(pub(crate) Arc<str>);

/// One token of an item as the reading keeps it, in two words, since an
/// item keeps every token of its code: text of the file by its byte range,
/// a local name by the order of its first use in the item, or the item's
/// own name where its body names it. Only its constructors make one, so a
/// text's end is never one of the marks the other two end with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tok {
    at: u32,
    end: u32,
}

/// The end a local name's token holds.
const LOCAL: u32 = u32::MAX;
/// The end the item's own name's token holds.
const OWN: u32 = u32::MAX - 1;

/// The tokens of an item's own code, outside its members, with the place
/// among them where each member's stream goes, so each token of a file is
/// held once, by the innermost item whose code it is. Only
/// [`FileText::own_tokens`] makes one, and only [`CodeItem::tokens`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnTokens {
    tokens: Box<[Tok]>,
    /// For each member in order, how many of the tokens come before its
    /// stream, never fewer than the member before it.
    splits: Box<[u32]>,
}

/// One part of an item's code as its reader walks it: a token of its own,
/// or the place of the member at that index.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Part {
    Tok(Tok),
    Member(usize),
}

/// One token of an item as its fingerprint reads it, opaque outside this crate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CodeToken<'t>(Token<'t>);

impl<'t> CodeToken<'t> {
    /// The token's raw source text when it is a word, punctuation mark, or literal (rather than a normalized local or own-name placeholder).
    #[must_use]
    pub fn as_text(&self) -> Option<&'t str> {
        match self.0 {
            Token::Text(text) => Some(text),
            Token::Local(_) | Token::Own => None,
        }
    }
}

/// Internal token representation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Token<'t> {
    /// A word, a mark or a literal as written.
    Text(&'t str),
    /// A name local to the innermost item whose code uses it, by the order
    /// of its first use there.
    Local(u32),
    /// The innermost item's own name, or the name of an item around it,
    /// where its body names it.
    Own,
}

/// The keywords an expression, a pattern or a type may follow, so a `(` after one opens a group or a
/// tuple and no arguments.
const BEFORE_A_GROUP: [&str; 19] = [
    "as", "box", "break", "const", "do", "dyn", "else", "if", "impl", "in", "let", "match", "move",
    "mut", "ref", "return", "static", "while", "yield",
];

/// The brackets open at a place in an item's tokens, read one token at a time.
#[derive(Default)]
struct Brackets<'t> {
    open: Vec<Bracket>,
    /// The last two tokens, the nearer last.
    before: [Option<Token<'t>>; 2],
}

/// An open bracket.
struct Bracket {
    /// It is a `(` that opens a group or a tuple, and no arguments, parameters or fields.
    groups: bool,
    /// The type arguments open in it.
    angles: u32,
    /// The commas read in it, outside its type arguments.
    commas: u32,
}

impl<'t> Brackets<'t> {
    /// Reads `token`. Whether it closes a tuple of one, whose only comma is the token before it.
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

    /// Whether the last token ends what a `(` after it calls or declares: a name but no lifetime, or
    /// the end of a bracket or of type arguments.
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

/// A function's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Body {
    pub(crate) span: Range<usize>,
    /// Its closing brace may be the next item's: a parse error lies under it
    /// and its brackets do not match, or a string over several lines holds
    /// an item. A stub leaves such a body as it is.
    pub(crate) broken: bool,
}

/// An item's two short hashes, from its tokens, so a row can tell whether the
/// item it names changed. A formatting change, a comment, a local's name, a
/// qualifying path and the file it stands in change neither.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Fingerprint {
    /// Its signature or type definition, with parameter names dropped.
    pub(crate) shape: ShortHash,
    /// Its body or value, with its own name and the names of the items
    /// around it blanked, and locals numbered by first use in the innermost
    /// item that uses each.
    pub(crate) body: ShortHash,
}

/// The case the language writes a kind of item's name in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCase {
    /// `snake_case`, as a function's.
    Snake,
    /// `UpperCamelCase`, as a type's.
    Pascal,
    /// `SHOUTY_SNAKE_CASE`, as a constant's.
    Upper,
}

impl NameCase {
    /// Internal case conversion over raw text.
    fn format_str(self, name: &str) -> String {
        match self {
            NameCase::Snake => name.to_snake_case(),
            NameCase::Pascal => name.to_upper_camel_case(),
            NameCase::Upper => name.to_shouty_snake_case(),
        }
    }

    /// `name`, a design name, written in this case as a Rust identifier.
    #[must_use]
    pub fn of_name(self, name: &Name) -> CodeIdent {
        CodeIdent(self.format_str(name.as_str()).into_boxed_str())
    }

    /// `ident`, written in this case.
    #[must_use]
    pub fn ident(self, ident: &CodeIdent) -> CodeIdent {
        CodeIdent(self.format_str(&ident.0).into_boxed_str())
    }

    /// `word`, written in this case as a Rust identifier; `None` when empty.
    #[must_use]
    pub fn of_word(self, word: &impl Word) -> Option<CodeIdent> {
        let raw = word.word().to_string();
        let cased = self.format_str(&raw);
        (!cased.is_empty()).then(|| CodeIdent(cased.into_boxed_str()))
    }

    /// The snake [`Name`] of `ident`, where this case writes that form back as `ident`.
    #[must_use]
    pub fn to_name(self, ident: &CodeIdent) -> Option<Name> {
        let snake = ident.0.to_snake_case();
        (self.format_str(&snake) == *ident.0)
            .then(|| snake.parse().ok())
            .flatten()
    }
}

/// Kinds of item whose names the language writes in one case, which it
/// holds, so a name of one of them is written in that case. Built at compile
/// time with [`fair_base::fixed!`]; no kind, a kind whose names have no case,
/// or kinds of two cases fail to compile.
///
/// ```compile_fail
/// use fair_code::{CasedKinds, ItemKind};
/// const _: CasedKinds = fair_base::fixed!(CasedKinds, &[ItemKind::STRUCT, ItemKind::FUNCTION]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CasedKinds {
    kinds: &'static [ItemKind],
    case: NameCase,
}

impl CasedKinds {
    /// The kinds `kinds`, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(kinds: &'static [ItemKind]) -> CasedKinds {
        let Some(first) = kinds.first() else {
            panic!("cased kinds hold a kind");
        };
        let Some(case) = first.case() else {
            panic!("each of cased kinds has a case");
        };
        let mut at = 1;
        while at < kinds.len() {
            assert!(
                matches!(kinds[at].case(), Some(other) if other as u8 == case as u8),
                "cased kinds share one case"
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

    /// The case their names are written in.
    #[must_use]
    pub fn case(self) -> NameCase {
        self.case
    }
}

/// One name a `use` item or an `extern crate` rename brings in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeImport {
    /// The path it names, as written. A leading `::` is a segment of its own.
    pub path: Vec<String>,
    /// The name it binds, or `None` for a glob, which binds every name under `path`.
    pub name: Option<String>,
}

/// One path or name an item refers to, as written. Only a code root's
/// index says what it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeRef {
    /// The path's segments as written. A leading `::` is a segment of its own,
    /// and a call on `self` reads as `self` then the method.
    pub(crate) path: Vec<String>,
    /// Where it stands in the code.
    pub(crate) shape: RefShape,
}

/// Where a reference stands in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefShape {
    /// Names a type, a trait or a module.
    Type,
    /// Names a function, a constant or another value.
    Value,
    /// A path where either a type or a value may go.
    Either,
    /// Names a macro.
    Macro,
    /// A call on a value, whose type alone says which method it means.
    Method(Receiver),
    /// Brings in one item under the given name.
    Import(String),
    /// Brings in everything a module holds.
    Glob,
    /// The type an impl block is for.
    ImplFor,
    /// The trait an impl block implements.
    Implements,
    /// A function serde calls for a field of the item, named by the field's attribute.
    Plumbing,
}

/// What the code writes of the type of the value a method is called on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Receiver {
    /// Nothing, or the value is `self`, which the call's path writes.
    Unseen,
    /// A value of the type: a struct literal's, `self`'s, or a `let`'s or a parameter's written type.
    Of(CodeType),
    /// What the function the path names gives, for a call of it.
    Given(Vec<String>),
    /// What the method of the name gives, called on the value.
    Returned(Box<Receiver>, String),
    /// The value's field.
    Field(Box<Receiver>, Field),
    /// What `?` gives of the value.
    Tried(Box<Receiver>),
    /// An item a `for` takes of the value.
    Iterated(Box<Receiver>),
    /// What a pattern of the struct or variant the path names binds of its field, matched
    /// against the value, which `Some(..)` and `Ok(..)` read.
    Matched(Box<Receiver>, Vec<String>, Field),
}

/// A field of a value: one of a struct by its name, or one of a tuple by its index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Field {
    Named(String),
    At(usize),
}

impl Receiver {
    /// What `then` makes of this value, unless the code writes nothing of its type.
    pub(crate) fn then(self, then: impl FnOnce(Box<Receiver>) -> Receiver) -> Receiver {
        match self {
            Receiver::Unseen => Receiver::Unseen,
            seen => then(Box::new(seen)),
        }
    }
}

impl RefShape {
    /// Whether it is a call on a value.
    pub(crate) fn is_method(&self) -> bool {
        matches!(self, RefShape::Method(_))
    }

    /// Whether it names a type, a trait or a module.
    pub(crate) fn is_type(&self) -> bool {
        matches!(self, RefShape::Type)
    }

    /// Whether it is the type an impl block is for.
    pub(crate) fn is_impl_for(&self) -> bool {
        matches!(self, RefShape::ImplFor)
    }

    /// Whether it is the trait an impl block implements.
    pub(crate) fn is_implements(&self) -> bool {
        matches!(self, RefShape::Implements)
    }
}

/// Whether a skeleton compares an item's signature.
#[derive(Clone, Copy)]
pub(crate) struct Signed(pub(crate) bool);

impl CodeItems {
    /// The items of `entries`, each with a symbol placed by it.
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
        // A stable sort keeps two items of one symbol in the file's order.
        placed.sort_by(|a, b| {
            (items.at(a).map(CodeItem::symbol)).cmp(&items.at(b).map(CodeItem::symbol))
        });
        items.by_symbol = placed.into_boxed_slice();
        items
    }

    /// Every item at any depth with its address, each before its members,
    /// in order.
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

    /// The item at `at`.
    pub(crate) fn at(&self, at: &Address) -> Option<&CodeItem> {
        let mut steps = at.steps();
        let mut item = self.entries.get(steps.next()?)?.item()?;
        for step in steps {
            item = item.members.get(step)?;
        }
        Some(item)
    }

    /// Gives the item at `at` what it states beside its signature.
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

    /// The address of the item of `symbol` at any depth, the first of two
    /// that share it.
    pub(crate) fn address(&self, symbol: &Symbol) -> Option<&Address> {
        let first = (self.by_symbol)
            .partition_point(|at| self.at(at).and_then(CodeItem::symbol) < Some(symbol));
        let at = self.by_symbol.get(first)?;
        (self.at(at)?.symbol() == Some(symbol)).then_some(at)
    }

    /// The type whose impl or trait holds the item of `symbol` directly, or `None` where no type does, whatever modules hold it.
    #[must_use]
    pub fn holder<'s>(&self, symbol: &'s Symbol) -> Option<Holder<'s>> {
        let owner = self.at(&self.address(symbol)?.owner()?)?;
        (matches!(owner.kind().0, Kind::Impl | Kind::Trait))
            .then(|| symbol.holder())
            .flatten()
    }

    /// Each top-level entry, in order.
    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Production-code hygiene sites found in this file (empty for test files).
    #[must_use]
    pub fn hygiene(&self) -> &[HygieneSite] {
        &self.hygiene
    }

    /// Records production-code hygiene sites collected during parsing.
    pub(crate) fn set_hygiene(&mut self, sites: Vec<HygieneSite>) {
        self.hygiene = sites.into_boxed_slice();
    }

    /// Lint names enforced by inner `#![forbid(...)]` attributes on this file.
    #[must_use]
    pub fn crate_forbids(&self) -> &[Box<str>] {
        &self.crate_forbids
    }

    /// Lint names enforced by inner `#![deny(...)]` attributes on this file.
    #[must_use]
    pub fn crate_denies(&self) -> &[Box<str>] {
        &self.crate_denies
    }

    /// Lint names weakened by inner `#![warn(...)]` attributes on this file.
    #[must_use]
    pub fn crate_warns(&self) -> &[Box<str>] {
        &self.crate_warns
    }

    /// Records inner `#![forbid(...)]`, `#![deny(...)]`, and `#![warn(...)]` lint names collected
    /// during parsing.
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

    /// Non-test inherent accessor methods generated by `#[facts(of = ...<type_name>)]` traits in
    /// this file, in source order.
    pub(crate) fn facts_methods_for<'a>(
        &'a self,
        type_name: &'a str,
    ) -> impl Iterator<Item = &'a FactsMethod> {
        self.facts_methods
            .iter()
            .filter(move |entry| entry.of.last_name() == type_name)
            .map(|entry| &entry.method)
    }

    /// Each method a non-test `#[facts(of = ...)]` trait writes for its item `fact`, read as an
    /// item of the impl it stands in, with the path its attribute names that impl's type by.
    pub(crate) fn facts_accessors<'a>(
        &'a self,
        fact: &'a Symbol,
    ) -> impl Iterator<Item = (&'a TypePath, &'a CodeItem)> {
        (self.facts_methods.iter())
            .filter(move |entry| entry.fact == *fact)
            .map(|entry| (&entry.of, &entry.accessor))
    }

    /// Records `#[facts(of = ...)]` methods collected during parsing.
    pub(crate) fn set_facts_methods(&mut self, methods: Vec<FactsEntry>) {
        self.facts_methods = methods.into_boxed_slice();
    }

    /// Non-test proc-macro exports declared in this file, in source order.
    #[must_use]
    pub(crate) fn proc_macro_exports(&self) -> &[ProcMacroExport] {
        &self.proc_macro_exports
    }

    /// Records proc-macro exports collected during parsing.
    pub(crate) fn set_proc_macro_exports(&mut self, exports: Vec<ProcMacroExport>) {
        self.proc_macro_exports = exports.into_boxed_slice();
    }

    /// Every item at any depth, each before its members, in order.
    pub fn every(&self) -> impl Iterator<Item = &CodeItem> {
        (self.entries.iter())
            .filter_map(Entry::item)
            .flat_map(CodeItem::with_members)
    }

    /// Every item a module of the file declares, at any depth of inline modules, each before the items in it, in order: no member of an impl, a trait, an enum, a function's body or a macro.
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

    /// Like [`CodeItems::declared`], descending only into `pub` inline modules so `pub` items
    /// inside private inline `mod inner { ... }` blocks are excluded.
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

    /// The names of the out-of-line modules (`mod name;`) the file declares at its top, in order: each names a file of its own beside the file, and an inline `mod name { ... }` names none.
    pub fn modules_declared(&self) -> impl Iterator<Item = &CodeIdent> {
        (self.entries.iter())
            .filter_map(Entry::item)
            .filter(|item| item.is_outline_module())
            .filter_map(CodeItem::name)
    }

    /// Find exactly one top-level `#[cfg(test)] mod name;` with no further attributes.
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

    /// Every impl block at any depth, in order, with its shape.
    pub fn impls(&self) -> impl Iterator<Item = (&CodeItem, &ImplShape)> {
        (self.every()).filter_map(|item| Some((item, item.shape()?.implemented()?)))
    }

    /// The item of `symbol` at any depth, the first of two that share it.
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

    /// Each function with a body, at any depth, in order.
    pub(crate) fn bodies(&self) -> impl Iterator<Item = (&CodeItem, &Body)> {
        self.every()
            .filter_map(|item| Some((item, item.body.as_ref()?)))
    }

    /// Records whether the parser reported a syntax error in this file.
    pub(crate) fn set_parse_error(&mut self, parse_error: bool) {
        self.parse_error = parse_error;
    }

    /// Whether the parser reported a syntax error or left unread text in this file.
    #[must_use]
    pub fn has_parse_error(&self) -> bool {
        self.parse_error
            || self
                .entries
                .iter()
                .any(|entry| matches!(entry, Entry::Unread(_)))
    }

    /// The item a row's symbol names: the one of that symbol at any depth,
    /// else the best match (`Fit::Typed` before `Fit::Ends`, earliest in source
    /// order on ties; macro-generated items also accept compatible trait paths
    /// via `Fit::TraitPath` and `Fit::EndsTraitPath`). Every fact of a row's
    /// item is read from the item this finds.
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
            if best.is_none_or(|(prev, _)| fit < prev) {
                best = Some((fit, item));
            }
        }
        best.map(|(_, item)| item)
    }
}

impl Address {
    /// Its places, its entry's first.
    pub(crate) fn steps(&self) -> impl Iterator<Item = usize> {
        self.0.iter().map(|&at| u32_index(at))
    }

    /// The address of the item's member at `at` among its members.
    pub(crate) fn member(&self, at: usize) -> Address {
        let mut deeper = self.0.to_vec();
        deeper.push(index(at));
        Address(deeper.into_boxed_slice())
    }

    /// The address of the item it is a member of, or `None` for an entry.
    pub(crate) fn owner(&self) -> Option<Address> {
        let (_, up) = self.0.split_last()?;
        (!up.is_empty()).then(|| Address(up.into()))
    }
}

impl Entry {
    /// Its byte range in the file.
    pub(crate) fn span(&self) -> Range<usize> {
        match self {
            Entry::Item(item) => item.span(),
            Entry::Unread(unread) => unread.span(),
        }
    }

    /// The item it is, when it is one.
    pub(crate) fn item(&self) -> Option<&CodeItem> {
        match self {
            Entry::Item(item) => Some(item),
            Entry::Unread(_) => None,
        }
    }

    /// Its span, made to start at `start`.
    pub(crate) fn starting(mut self, start: usize) -> Entry {
        match &mut self {
            Entry::Item(item) => item.span.start = start,
            Entry::Unread(unread) => unread.span.start = start,
        }
        self
    }

    /// Its span, made to end at `end`.
    pub(crate) fn ending(&mut self, end: usize) {
        match self {
            Entry::Item(item) => item.span.end = end,
            Entry::Unread(unread) => unread.span.end = end,
        }
    }
}

impl Unread {
    /// The text over `span`.
    pub(crate) fn new(span: Range<usize>) -> Unread {
        Unread { span }
    }

    /// Its byte range in the file.
    pub(crate) fn span(&self) -> Range<usize> {
        self.span.clone()
    }
}

impl CodeItem {
    /// Its symbol, or `None` for an item that declares no name.
    #[must_use]
    pub fn symbol(&self) -> Option<&Symbol> {
        self.symbol.as_ref()
    }

    /// Its name, when its symbol's own step is a Rust identifier.
    #[must_use]
    pub fn name(&self) -> Option<&CodeIdent> {
        self.symbol.as_ref().and_then(Symbol::name)
    }

    /// Its normalized identifier text, for crate-internal use.
    pub(crate) fn name_str(&self) -> Option<&str> {
        self.name().map(|ident| &*ident.0)
    }

    /// Its source-order position within its file.
    #[must_use]
    pub fn source_order(&self) -> SourceOrder {
        SourceOrder(self.span.start)
    }

    /// Its byte range in the file, crate-internal.
    pub(crate) fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// Its exact source text including outer attributes, before file spans widen to meet.
    #[must_use]
    pub fn written(&self) -> &str {
        &self.text.0[self.written.clone()]
    }

    /// Whether it is test code: its file is a test's or a bench's, it is a
    /// test function, or it or an item around it is built only for tests.
    #[must_use]
    pub fn test(&self) -> bool {
        self.flags.has(ItemFlags::TEST)
    }

    /// Whether this item is production code without a configuration attribute
    /// on the item or file. Enclosing modules and imports are checked separately.
    #[must_use]
    pub fn unconditional(&self) -> bool {
        !self.test() && !self.flags.has(ItemFlags::CONDITIONAL)
    }

    /// Whether this item declares lifetime, type or const parameters, including defaults.
    #[must_use]
    pub fn has_generic_parameters(&self) -> bool {
        self.flags.has(ItemFlags::GENERIC)
    }

    /// Whether this declaration is a struct whose layout permits borrowing its fields.
    #[must_use]
    pub fn can_borrow_fields(&self) -> bool {
        self.flags.has(ItemFlags::BORROW_FIELDS)
    }

    /// What it is.
    #[must_use]
    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    /// Whether the item carries an outer `#[derive(...Default...)]` attribute.
    #[must_use]
    pub fn derives_default(&self) -> bool {
        self.flags.has(ItemFlags::DERIVES_DEFAULT)
    }

    /// Whether the item carries an outer `#[should_panic]` (or `#[should_panic(...)]`) attribute.
    #[must_use]
    pub fn should_panic(&self) -> bool {
        self.flags.has(ItemFlags::SHOULD_PANIC)
    }

    /// Whether the item carries an outer `#[must_use]` (or `#[must_use = "..."]`) attribute.
    #[must_use]
    pub fn is_must_use(&self) -> bool {
        self.flags.has(ItemFlags::MUST_USE)
    }

    /// Whether the item carries an outer `#[non_exhaustive]` attribute.
    #[must_use]
    pub fn is_non_exhaustive(&self) -> bool {
        self.flags.has(ItemFlags::NON_EXHAUSTIVE)
    }

    /// Whether this item is a `macro_rules!` definition carrying `#[macro_export]`.
    #[must_use]
    pub fn is_macro_export(&self) -> bool {
        self.flags.has(ItemFlags::MACRO_EXPORT)
    }

    /// Whether this item was synthesized from a macro invocation's `macro_rules!` template (such
    /// as a trait impl generated by `fair_base::words!` or `fair_base::error!`) rather than
    /// written directly in source.
    #[must_use]
    pub fn macro_generated(&self) -> bool {
        self.flags.has(ItemFlags::MACRO_GENERATED)
    }

    /// Outer doc comment text attached directly to this item (`///`, `/** ... */`, or literal
    /// `#[doc = "..."]`), in source order with syntax delimiters removed.
    #[must_use]
    pub fn doc(&self) -> Option<&str> {
        self.doc.as_deref()
    }

    /// Last-segment names listed in outer `#[derive(...)]` attributes on this item.
    #[must_use]
    pub fn derived_names(&self) -> &[String] {
        &self.derives
    }

    /// Whether this item is an out-of-line `mod foo;` declaration (not an inline `mod foo { ... }`).
    pub(crate) fn is_outline_module(&self) -> bool {
        self.kind == ItemKind::MODULE && !self.flags.has(ItemFlags::INLINE_MODULE)
    }

    /// Whether anyone may name it.
    #[must_use]
    pub fn is_public(&self) -> bool {
        self.visibility == Visibility::Public
    }

    /// Who may name it.
    #[must_use]
    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// The items directly in it, in order: a module's, an impl's, a trait's,
    /// an enum's variants, those a function's body declares, and the
    /// functions and constants in a macro's input or a macro's definition.
    #[must_use]
    pub fn members(&self) -> &[CodeItem] {
        &self.members
    }

    /// Its members that are functions, in order, each with its signature: a trait's or an impl's methods.
    pub fn methods(&self) -> impl Iterator<Item = (&CodeItem, &CodeSignature)> {
        (self.members.iter()).filter_map(|member| Some((member, member.shape()?.signature()?)))
    }

    /// Its tokens, the stream its [`Fingerprint`] hashes: its signature or
    /// type definition, then its body or value, leaving out comments,
    /// attributes and the paths that qualify a name. A member's tokens are
    /// its own stream, at its place.
    pub fn tokens(&self) -> impl Iterator<Item = CodeToken<'_>> {
        Spliced {
            stack: vec![(self, 0, 0)],
        }
    }

    /// One hash of its tokens less each comma that only closes a list, which a reflow of the layout adds and drops. The comma that makes a tuple of one, `(u8,)`, stays. A macro's synthetic item holds no tokens, so it has its fingerprint's hash.
    pub(crate) fn reflow_hash(&self) -> fair_base::ShortHash {
        if self.macro_generated() {
            return self.fingerprint.hash();
        }
        let mut stream = String::new();
        let mut comma = None;
        let mut brackets = Brackets::default();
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

    /// Its two hashes.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    /// What it states as structure: a signature, fields, a type; none for a
    /// kind that states none, as a module or a macro.
    #[must_use]
    pub fn shape(&self) -> Option<&ItemShape> {
        self.shape.as_deref()
    }

    /// A constant's value, where the reader works it out.
    #[must_use]
    pub fn value(&self) -> Option<&CodeConst> {
        self.stated.as_deref()?.value.as_ref()
    }

    /// What its signature and body refer to, each path once, in order,
    /// leaving out comments, attributes, strings and local names. A
    /// variant's are its enum's.
    pub(crate) fn refs(&self) -> &[CodeRef] {
        &self.refs
    }

    /// Each path its signature and body refer to, as identifier segments, leaving out comments, attributes, strings and local names.
    pub fn referenced_paths(&self) -> impl Iterator<Item = &[String]> {
        self.refs.iter().map(|r| r.path.as_slice())
    }

    /// Each path its signature and body name a value by, as written: a function, a constant, a
    /// constructor or a variant, and a path that may name a type or a value (`Type::new`).
    pub fn named_values(&self) -> impl Iterator<Item = &[String]> {
        (self.refs.iter())
            .filter(|r| matches!(r.shape, RefShape::Value | RefShape::Either))
            .map(|r| r.path.as_slice())
    }

    /// Each path its signature and body name a type, a trait or a module by, as written.
    pub fn named_types(&self) -> impl Iterator<Item = &[String]> {
        (self.refs.iter())
            .filter(|r| r.shape.is_type())
            .map(|r| r.path.as_slice())
    }

    /// Whether a skeleton compares its signature.
    pub(crate) fn signed(&self) -> bool {
        self.kind.facts::<Signed>().0
    }

    /// It and every item in it, each before its members.
    pub(crate) fn with_members(&self) -> impl Iterator<Item = &CodeItem> {
        Every {
            stack: vec![std::slice::from_ref(self).iter()],
        }
    }
}

/// Every item under a list of items, each before its members.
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

/// An item's stream: each item on the stack with how many of its own
/// tokens and members are past.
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
    /// An empty token stream with `member_count` zero-offset splits, for synthetic macro-generated
    /// items that own no source tokens of their own.
    pub(crate) fn empty(member_count: usize) -> OwnTokens {
        OwnTokens {
            tokens: Box::new([]),
            splits: vec![0; member_count].into_boxed_slice(),
        }
    }
}

impl Tok {
    /// The item's own name.
    pub(crate) const OWN: Tok = Tok { at: 0, end: OWN };

    /// The text over `span`. A file past four gigabytes reads short.
    pub(crate) fn span(span: Range<usize>) -> Tok {
        let at = |n: usize| u32::try_from(n).unwrap_or(u32::MAX).min(OWN - 1);
        Tok {
            at: at(span.start),
            end: at(span.end),
        }
    }

    /// The local name used first in the item `nth`, from zero.
    pub(crate) fn local(nth: usize) -> Tok {
        Tok {
            at: u32::try_from(nth).unwrap_or(u32::MAX),
            end: LOCAL,
        }
    }
}

impl FileText {
    /// The token `tok` is in this text.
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

    /// The own tokens of an item whose code is `shape` then `body`, among
    /// the `members` those parts place, and its fingerprint: each part
    /// hashed as its stream, each token closed by a mark of its own. A
    /// member no part places goes before the next one placed.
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

/// Adds `token` to a fingerprint's stream.
fn push_token(out: &mut String, token: CodeToken<'_>) {
    let _ = match token.0 {
        Token::Text(text) => write!(out, "{text}{TOKEN_END}"),
        Token::Local(at) => write!(out, "${at}{TOKEN_END}"),
        Token::Own => write!(out, "${TOKEN_END}"),
    };
}

/// The hash of `text` as a fingerprint's stream of one token, so a change of its last letter reaches it.
pub(super) fn token_hash(text: impl fmt::Display) -> ShortHash {
    ShortHash::wide(&format!("{text}{TOKEN_END}"))
}

/// A count an item's tokens keep as a `u32` read back as a place.
fn u32_index(at: u32) -> usize {
    usize::try_from(at).unwrap_or(usize::MAX)
}

/// The mark that closes each token of a fingerprint's stream.
const TOKEN_END: char = '\u{1f}';

/// A place among a file's entries or an item's members as an address holds
/// it. No file holds more than a `u32` counts.
fn index(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

/// The text is the file's, so it shows as its length.
impl fmt::Debug for FileText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FileText({} bytes)", self.0.len())
    }
}

impl Body {
    /// The byte range between its braces.
    pub(crate) fn span(&self) -> Range<usize> {
        self.span.clone()
    }
}

impl Fingerprint {
    /// The item's one hash, as an evidence row's stamp holds it.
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
