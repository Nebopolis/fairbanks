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
use super::{
    CodeConst, CodeSignature, CodeType, ImplShape, ItemKind, ItemShape, Symbol, TypePath,
    Visibility,
};

/// A Rust identifier as code reading normalizes it, with any leading `r#` raw
/// prefix stripped once.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CodeIdent(pub(crate) Box<str>);

impl CodeIdent {
    /// An identifier as Rust resolves its binding, including under a raw spelling.
    pub(crate) fn bare(raw: &str) -> &str {
        todo!()
    }

    /// Normalizes a Rust identifier read from source, stripping any leading `r#`.
    pub(crate) fn new(raw: &str) -> CodeIdent {
        todo!()
    }

    /// As a design [`Name`], when its spelling is already a valid one.
    #[must_use]
    pub fn as_name(&self) -> Option<Name> {
        todo!()
    }

    /// As a design [`Name`], prefixing a leading `_` with `n` so Rust identifiers like `_foo` become valid design names.
    #[must_use]
    pub fn to_design_name(&self) -> Option<Name> {
        todo!()
    }
}

impl fmt::Display for CodeIdent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl Word for CodeIdent {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

impl FromStr for CodeIdent {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<CodeIdent, Unparsed> {
        todo!()
    }
}

/// A Rust path of normalized identifiers, joined by `::` when displayed.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct CodePath(Box<[CodeIdent]>);

impl CodePath {
    /// Builds a path from its identifier segments.
    pub(crate) fn new(segments: impl IntoIterator<Item = CodeIdent>) -> CodePath {
        todo!()
    }

    /// Whether this path starts with `prefix`.
    #[must_use]
    pub fn starts_with(&self, prefix: &CodePath) -> bool {
        todo!()
    }

    /// How many segments it has.
    pub(crate) fn steps(&self) -> usize {
        todo!()
    }

    /// Whether this path starts with the first `steps` segments of `other`, or all of them where it has fewer.
    pub(crate) fn starts_with_first(&self, other: &CodePath, steps: usize) -> bool {
        todo!()
    }

    /// A `num::NonZero*` integer alias by path. The caller checks the crate.
    #[must_use]
    pub fn nonzero_integer(&self) -> Option<fair_base::NonZeroInt> {
        todo!()
    }

    /// A standard map in `krate`, directly in `collections` or through its defining module.
    #[must_use]
    pub fn map_kind(&self, krate: &CrateName) -> Option<RustMap> {
        todo!()
    }

    /// The item a standard named iterator in `krate` gives, of its type arguments `args`: a
    /// borrow of each member of a slice or set, each member a vector or set gives up, a map's
    /// entries as pairs, borrowed or given up, or its keys or values.
    #[must_use]
    pub fn iterator_item(&self, krate: &CrateName, args: &[CodeType]) -> Option<CodeType> {
        todo!()
    }

    /// Its segments in order, each converted to snake case and joined by `_` for a flat design stem.
    #[must_use]
    pub fn snake_joined(&self) -> Option<CodeIdent> {
        todo!()
    }
}

impl fmt::Display for CodePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl Word for CodePath {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

impl FromStr for CodePath {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<CodePath, Unparsed> {
        todo!()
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
        todo!()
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
        todo!()
    }

    pub(crate) const fn has(self, mask: u16) -> bool {
        todo!()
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
        todo!()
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
        todo!()
    }

    /// Whether the last token ends what a `(` after it calls or declares: a name but no lifetime, or
    /// the end of a bracket or of type arguments.
    fn after_a_callee(&self) -> bool {
        todo!()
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
        todo!()
    }

    /// `name`, a design name, written in this case as a Rust identifier.
    #[must_use]
    pub fn of_name(self, name: &Name) -> CodeIdent {
        todo!()
    }

    /// `ident`, written in this case.
    #[must_use]
    pub fn ident(self, ident: &CodeIdent) -> CodeIdent {
        todo!()
    }

    /// `word`, written in this case as a Rust identifier; `None` when empty.
    #[must_use]
    pub fn of_word(self, word: &impl Word) -> Option<CodeIdent> {
        todo!()
    }

    /// The snake [`Name`] of `ident`, where this case writes that form back as `ident`.
    #[must_use]
    pub fn to_name(self, ident: &CodeIdent) -> Option<Name> {
        todo!()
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
        todo!()
    }

    /// The kinds.
    #[must_use]
    pub fn kinds(self) -> &'static [ItemKind] {
        todo!()
    }

    /// The case their names are written in.
    #[must_use]
    pub fn case(self) -> NameCase {
        todo!()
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
        todo!()
    }
}

impl RefShape {
    /// Whether it is a call on a value.
    pub(crate) fn is_method(&self) -> bool {
        todo!()
    }

    /// Whether it names a type, a trait or a module.
    pub(crate) fn is_type(&self) -> bool {
        todo!()
    }

    /// Whether it is the type an impl block is for.
    pub(crate) fn is_impl_for(&self) -> bool {
        todo!()
    }

    /// Whether it is the trait an impl block implements.
    pub(crate) fn is_implements(&self) -> bool {
        todo!()
    }
}

/// Whether a skeleton compares an item's signature.
#[derive(Clone, Copy)]
pub(crate) struct Signed(pub(crate) bool);

impl CodeItems {
    /// The items of `entries`, each with a symbol placed by it.
    pub(crate) fn new(entries: Vec<Entry>) -> CodeItems {
        todo!()
    }

    /// Every item at any depth with its address, each before its members,
    /// in order.
    pub(crate) fn addressed(&self) -> impl Iterator<Item = (Address, &CodeItem)> {
        todo!()
    }

    /// The item at `at`.
    pub(crate) fn at(&self, at: &Address) -> Option<&CodeItem> {
        todo!()
    }

    /// Gives the item at `at` what it states beside its signature.
    pub(crate) fn state(&mut self, at: &Address, stated: Stated) {
        todo!()
    }

    /// The address of the item of `symbol` at any depth, the first of two
    /// that share it.
    pub(crate) fn address(&self, symbol: &Symbol) -> Option<&Address> {
        todo!()
    }

    /// Each top-level entry, in order.
    pub(crate) fn entries(&self) -> &[Entry] {
        todo!()
    }

    /// Production-code hygiene sites found in this file (empty for test files).
    #[must_use]
    pub fn hygiene(&self) -> &[HygieneSite] {
        todo!()
    }

    /// Records production-code hygiene sites collected during parsing.
    pub(crate) fn set_hygiene(&mut self, sites: Vec<HygieneSite>) {
        todo!()
    }

    /// Lint names enforced by inner `#![forbid(...)]` attributes on this file.
    #[must_use]
    pub fn crate_forbids(&self) -> &[Box<str>] {
        todo!()
    }

    /// Lint names enforced by inner `#![deny(...)]` attributes on this file.
    #[must_use]
    pub fn crate_denies(&self) -> &[Box<str>] {
        todo!()
    }

    /// Lint names weakened by inner `#![warn(...)]` attributes on this file.
    #[must_use]
    pub fn crate_warns(&self) -> &[Box<str>] {
        todo!()
    }

    /// Records inner `#![forbid(...)]`, `#![deny(...)]`, and `#![warn(...)]` lint names collected
    /// during parsing.
    pub(crate) fn set_crate_lints(
        &mut self,
        forbids: Vec<Box<str>>,
        denies: Vec<Box<str>>,
        warns: Vec<Box<str>>,
    ) {
        todo!()
    }

    /// Non-test inherent accessor methods generated by `#[facts(of = ...<type_name>)]` traits in
    /// this file, in source order.
    pub(crate) fn facts_methods_for<'a>(
        &'a self,
        type_name: &'a str,
    ) -> impl Iterator<Item = &'a FactsMethod> {
        todo!()
    }

    /// Each method a non-test `#[facts(of = ...)]` trait writes for its item `fact`, read as an
    /// item of the impl it stands in, with the path its attribute names that impl's type by.
    pub(crate) fn facts_accessors<'a>(
        &'a self,
        fact: &'a Symbol,
    ) -> impl Iterator<Item = (&'a TypePath, &'a CodeItem)> {
        todo!()
    }

    /// Records `#[facts(of = ...)]` methods collected during parsing.
    pub(crate) fn set_facts_methods(&mut self, methods: Vec<FactsEntry>) {
        todo!()
    }

    /// Non-test proc-macro exports declared in this file, in source order.
    #[must_use]
    pub(crate) fn proc_macro_exports(&self) -> &[ProcMacroExport] {
        todo!()
    }

    /// Records proc-macro exports collected during parsing.
    pub(crate) fn set_proc_macro_exports(&mut self, exports: Vec<ProcMacroExport>) {
        todo!()
    }

    /// Every item at any depth, each before its members, in order.
    pub fn every(&self) -> impl Iterator<Item = &CodeItem> {
        todo!()
    }

    /// Every item a module of the file declares, at any depth of inline modules, each before the items in it, in order: no member of an impl, a trait, an enum, a function's body or a macro.
    pub fn declared(&self) -> impl Iterator<Item = &CodeItem> {
        todo!()
    }

    /// Like [`CodeItems::declared`], descending only into `pub` inline modules so `pub` items
    /// inside private inline `mod inner { ... }` blocks are excluded.
    pub fn reachable_declared(&self) -> impl Iterator<Item = &CodeItem> {
        todo!()
    }

    /// The names of the out-of-line modules (`mod name;`) the file declares at its top, in order: each names a file of its own beside the file, and an inline `mod name { ... }` names none.
    pub fn modules_declared(&self) -> impl Iterator<Item = &CodeIdent> {
        todo!()
    }

    /// Find exactly one top-level `#[cfg(test)] mod name;` with no further attributes.
    #[must_use]
    pub fn test_module(&self, name: &str) -> TestModule<'_> {
        todo!()
    }

    /// Every impl block at any depth, in order, with its shape.
    pub fn impls(&self) -> impl Iterator<Item = (&CodeItem, &ImplShape)> {
        todo!()
    }

    /// The item of `symbol` at any depth, the first of two that share it.
    #[must_use]
    pub(crate) fn item(&self, symbol: &Symbol) -> Option<&CodeItem> {
        todo!()
    }

    /// The name of each item at any depth whose kind declares one, each
    /// once, in order.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn names(&self) -> Vec<&str> {
        todo!()
    }

    /// Each function with a body, at any depth, in order.
    pub(crate) fn bodies(&self) -> impl Iterator<Item = (&CodeItem, &Body)> {
        todo!()
    }

    /// Records whether the parser reported a syntax error in this file.
    pub(crate) fn set_parse_error(&mut self, parse_error: bool) {
        todo!()
    }

    /// Whether the parser reported a syntax error or left unread text in this file.
    #[must_use]
    pub fn has_parse_error(&self) -> bool {
        todo!()
    }

    /// The item a row's symbol names: the one of that symbol at any depth,
    /// else the best match (`Fit::Typed` before `Fit::Ends`, earliest in source
    /// order on ties; macro-generated items also accept compatible trait paths
    /// via `Fit::TraitPath` and `Fit::EndsTraitPath`). Every fact of a row's
    /// item is read from the item this finds.
    pub(crate) fn find(&self, written: &Symbol) -> Option<&CodeItem> {
        todo!()
    }
}

impl Address {
    /// Its places, its entry's first.
    pub(crate) fn steps(&self) -> impl Iterator<Item = usize> {
        todo!()
    }

    /// The address of the item's member at `at` among its members.
    pub(crate) fn member(&self, at: usize) -> Address {
        todo!()
    }

    /// The address of the item it is a member of, or `None` for an entry.
    pub(crate) fn owner(&self) -> Option<Address> {
        todo!()
    }
}

impl Entry {
    /// Its byte range in the file.
    pub(crate) fn span(&self) -> Range<usize> {
        todo!()
    }

    /// The item it is, when it is one.
    pub(crate) fn item(&self) -> Option<&CodeItem> {
        todo!()
    }

    /// Its span, made to start at `start`.
    pub(crate) fn starting(mut self, start: usize) -> Entry {
        todo!()
    }

    /// Its span, made to end at `end`.
    pub(crate) fn ending(&mut self, end: usize) {
        todo!()
    }
}

impl Unread {
    /// The text over `span`.
    pub(crate) fn new(span: Range<usize>) -> Unread {
        todo!()
    }

    /// Its byte range in the file.
    pub(crate) fn span(&self) -> Range<usize> {
        todo!()
    }
}

impl CodeItem {
    /// Its symbol, or `None` for an item that declares no name.
    #[must_use]
    pub fn symbol(&self) -> Option<&Symbol> {
        todo!()
    }

    /// Its name, when its symbol's own step is a Rust identifier.
    #[must_use]
    pub fn name(&self) -> Option<&CodeIdent> {
        todo!()
    }

    /// Its normalized identifier text, for crate-internal use.
    pub(crate) fn name_str(&self) -> Option<&str> {
        todo!()
    }

    /// Its source-order position within its file.
    #[must_use]
    pub fn source_order(&self) -> SourceOrder {
        todo!()
    }

    /// Its byte range in the file, crate-internal.
    pub(crate) fn span(&self) -> Range<usize> {
        todo!()
    }

    /// Its exact source text including outer attributes, before file spans widen to meet.
    #[must_use]
    pub fn written(&self) -> &str {
        todo!()
    }

    /// Whether it is test code: its file is a test's or a bench's, it is a
    /// test function, or it or an item around it is built only for tests.
    #[must_use]
    pub fn test(&self) -> bool {
        todo!()
    }

    /// Whether this item is production code without a configuration attribute
    /// on the item or file. Enclosing modules and imports are checked separately.
    #[must_use]
    pub fn unconditional(&self) -> bool {
        todo!()
    }

    /// Whether this item declares lifetime, type or const parameters, including defaults.
    #[must_use]
    pub fn has_generic_parameters(&self) -> bool {
        todo!()
    }

    /// Whether this declaration is a struct whose layout permits borrowing its fields.
    #[must_use]
    pub fn can_borrow_fields(&self) -> bool {
        todo!()
    }

    /// What it is.
    #[must_use]
    pub fn kind(&self) -> ItemKind {
        todo!()
    }

    /// Whether the item carries an outer `#[derive(...Default...)]` attribute.
    #[must_use]
    pub fn derives_default(&self) -> bool {
        todo!()
    }

    /// Whether the item carries an outer `#[should_panic]` (or `#[should_panic(...)]`) attribute.
    #[must_use]
    pub fn should_panic(&self) -> bool {
        todo!()
    }

    /// Whether the item carries an outer `#[must_use]` (or `#[must_use = "..."]`) attribute.
    #[must_use]
    pub fn is_must_use(&self) -> bool {
        todo!()
    }

    /// Whether the item carries an outer `#[non_exhaustive]` attribute.
    #[must_use]
    pub fn is_non_exhaustive(&self) -> bool {
        todo!()
    }

    /// Whether this item is a `macro_rules!` definition carrying `#[macro_export]`.
    #[must_use]
    pub fn is_macro_export(&self) -> bool {
        todo!()
    }

    /// Whether this item was synthesized from a macro invocation's `macro_rules!` template (such
    /// as a trait impl generated by `fair_base::words!` or `fair_base::error!`) rather than
    /// written directly in source.
    #[must_use]
    pub fn macro_generated(&self) -> bool {
        todo!()
    }

    /// Outer doc comment text attached directly to this item (`///`, `/** ... */`, or literal
    /// `#[doc = "..."]`), in source order with syntax delimiters removed.
    #[must_use]
    pub fn doc(&self) -> Option<&str> {
        todo!()
    }

    /// Last-segment names listed in outer `#[derive(...)]` attributes on this item.
    #[must_use]
    pub fn derived_names(&self) -> &[String] {
        todo!()
    }

    /// Whether this item is an out-of-line `mod foo;` declaration (not an inline `mod foo { ... }`).
    pub(crate) fn is_outline_module(&self) -> bool {
        todo!()
    }

    /// Whether anyone may name it.
    #[must_use]
    pub fn is_public(&self) -> bool {
        todo!()
    }

    /// Who may name it.
    #[must_use]
    pub fn visibility(&self) -> Visibility {
        todo!()
    }

    /// The items directly in it, in order: a module's, an impl's, a trait's,
    /// an enum's variants, those a function's body declares, and the
    /// functions and constants in a macro's input or a macro's definition.
    #[must_use]
    pub fn members(&self) -> &[CodeItem] {
        todo!()
    }

    /// Its members that are functions, in order, each with its signature: a trait's or an impl's methods.
    pub fn methods(&self) -> impl Iterator<Item = (&CodeItem, &CodeSignature)> {
        todo!()
    }

    /// Its tokens, the stream its [`Fingerprint`] hashes: its signature or
    /// type definition, then its body or value, leaving out comments,
    /// attributes and the paths that qualify a name. A member's tokens are
    /// its own stream, at its place.
    pub fn tokens(&self) -> impl Iterator<Item = CodeToken<'_>> {
        todo!()
    }

    /// One hash of its tokens less each comma that only closes a list, which a reflow of the layout adds and drops. The comma that makes a tuple of one, `(u8,)`, stays. A macro's synthetic item holds no tokens, so it has its fingerprint's hash.
    pub(crate) fn reflow_hash(&self) -> fair_base::ShortHash {
        todo!()
    }

    /// Its two hashes.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        todo!()
    }

    /// What it states as structure: a signature, fields, a type; none for a
    /// kind that states none, as a module or a macro.
    #[must_use]
    pub fn shape(&self) -> Option<&ItemShape> {
        todo!()
    }

    /// A constant's value, where the reader works it out.
    #[must_use]
    pub fn value(&self) -> Option<&CodeConst> {
        todo!()
    }

    /// What its signature and body refer to, each path once, in order,
    /// leaving out comments, attributes, strings and local names. A
    /// variant's are its enum's.
    pub(crate) fn refs(&self) -> &[CodeRef] {
        todo!()
    }

    /// Each path its signature and body refer to, as identifier segments, leaving out comments, attributes, strings and local names.
    pub fn referenced_paths(&self) -> impl Iterator<Item = &[String]> {
        todo!()
    }

    /// Each path its signature and body name a value by, as written: a function, a constant, a
    /// constructor or a variant, and a path that may name a type or a value (`Type::new`).
    pub fn named_values(&self) -> impl Iterator<Item = &[String]> {
        todo!()
    }

    /// Each path its signature and body name a type, a trait or a module by, as written.
    pub fn named_types(&self) -> impl Iterator<Item = &[String]> {
        todo!()
    }

    /// Whether a skeleton compares its signature.
    pub(crate) fn signed(&self) -> bool {
        todo!()
    }

    /// It and every item in it, each before its members.
    pub(crate) fn with_members(&self) -> impl Iterator<Item = &CodeItem> {
        todo!()
    }
}

/// Every item under a list of items, each before its members.
struct Every<'i> {
    stack: Vec<std::slice::Iter<'i, CodeItem>>,
}

impl<'i> Iterator for Every<'i> {
    type Item = &'i CodeItem;

    fn next(&mut self) -> Option<&'i CodeItem> {
        todo!()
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
        todo!()
    }
}

impl OwnTokens {
    /// An empty token stream with `member_count` zero-offset splits, for synthetic macro-generated
    /// items that own no source tokens of their own.
    pub(crate) fn empty(member_count: usize) -> OwnTokens {
        todo!()
    }
}

impl Tok {
    /// The item's own name.
    pub(crate) const OWN: Tok = Tok { at: 0, end: OWN };

    /// The text over `span`. A file past four gigabytes reads short.
    pub(crate) fn span(span: Range<usize>) -> Tok {
        todo!()
    }

    /// The local name used first in the item `nth`, from zero.
    pub(crate) fn local(nth: usize) -> Tok {
        todo!()
    }
}

impl FileText {
    /// The token `tok` is in this text.
    fn token(&self, tok: Tok) -> CodeToken<'_> {
        todo!()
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
        todo!()
    }
}

/// Adds `token` to a fingerprint's stream.
fn push_token(out: &mut String, token: CodeToken<'_>) {
    todo!()
}

/// A count an item's tokens keep as a `u32` read back as a place.
fn u32_index(at: u32) -> usize {
    todo!()
}

/// The mark that closes each token of a fingerprint's stream.
const TOKEN_END: char = '\u{1f}';

/// A place among a file's entries or an item's members as an address holds
/// it. No file holds more than a `u32` counts.
fn index(at: usize) -> u32 {
    todo!()
}

/// The text is the file's, so it shows as its length.
impl fmt::Debug for FileText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl Body {
    /// The byte range between its braces.
    pub(crate) fn span(&self) -> Range<usize> {
        todo!()
    }
}

impl Fingerprint {
    /// The item's one hash, as an evidence row's stamp holds it.
    #[must_use]
    pub(crate) fn hash(self) -> ShortHash {
        todo!()
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
