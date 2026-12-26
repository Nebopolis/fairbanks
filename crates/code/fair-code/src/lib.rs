//! Reads source code into items, signatures, facts, fingerprints and reference edges.
//!
//! [`CodeFiles`] is the reading of one revision's files. It reads each file on first use and keeps the answer, so later questions do not parse the file again. Readings built with [`CodeFiles::shared`] also reuse files across revisions through a [`ReadFiles`] store. Each [`ReadFile`] is either a Rust source file or a keyed file, such as a proto or JSON file or a source file read only for its outline. Its items are looked up by name or key as [`ReadItem`]s.
//!
//! [`CodeLanguage`] reads more than one file at a time. [`CodeLanguage::index`] builds a [`CodeIndex`] of a set of files and resolves references only among them. [`CodeIndex::joined`] adds what an [`Outside`] reading, from SCIP or the Rust compiler, found. [`CodeLanguage::surface`] builds a [`CodeSurface`] of what packages give to their callers.
//!
//! ```text
//! revision's files ─> CodeFiles ─┬─> ReadFile ─> ReadItem
//!                                ├─> CodeIndex ── joined(Outside) ─> CodeIndex
//!                                └─> CodeSurface
//! ```
//!
//! A file need not parse whole. The readers answer from what they can read, and an item's span in such a file may be wrong. The crate also reads Cargo manifests ([`Manifest`]) and edits them ([`ManifestText`]), reads the headings of Markdown pages ([`markdown`]), and reads the bans in a `clippy.toml` ([`banned()`]).

#![forbid(unsafe_code, clippy::disallowed_types)]
#![deny(
    dead_code,
    unreachable_pub,
    unnameable_types,
    clippy::disallowed_methods
)]

mod banned;
mod error;
mod language;
mod manifest;
pub mod markdown;
mod reader;
#[cfg(test)]
mod readers_tests;

pub use banned::{BanKind, Banned, banned};
pub use error::CodeError;
pub use language::{CodeLanguage, every_build_dir};
pub use manifest::{BuildEntry, InPackage, Manifest, ManifestText, build_entry};
pub use reader::{
    Blobs, CallMade, CasedKinds, ClapHelpItem, CodeBodies, CodeConst, CodeFiles, CodeIdent,
    CodeImport, CodeIndex, CodeItem, CodeItems, CodeParam, CodePath, CodeSignature, CodeSurface,
    CodeToken, CodeType, CommentKind, CommentScope, CompiledBodies, Export, ExternalName,
    FactsMethod, FieldShape, Fingerprint, Holder, HygieneKind, HygieneSite, ImplShape,
    ItemContents, ItemFacts, ItemKey, ItemKind, ItemName, ItemShape, KeptCitation, Limit, NameCase,
    Named, Outside, Package, ProcMacroExport, ReadFile, ReadFiles, ReadItem, Receiving, Scip,
    SourceComment, SourceOrder, SourceSlice, SourceText, StrippedComments, StubText, Symbol,
    TestModule, TypeParam, TypePath, Visibility, item_kind,
};
