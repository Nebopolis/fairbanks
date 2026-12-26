//! Code reading: a revision's code files read once through a parser into
//! that revision's one reading, each source file into its items, each item
//! with its symbol, signature, body, tokens, fingerprint and what it states,
//! and a code root's index of the reference edges between the items of its
//! files in that same reading. It knows no folder of any tool that reads
//! code and no rule of the ties. A code language is a seam: each
//! [`CodeLanguage`] reads a source file once and indexes a code root. A
//! [`CodeFiles`] is a revision's reading, made with the revision's files
//! and reading from those alone, a source file at its place in its package
//! and a keyed file, a proto, JSON, Python, Java, Kotlin, C++ or TypeScript
//! file, in its format, and a [`ReadFile`] finds an item by name in it. It
//! does no I/O: a caller passes a
//! [`fair_base::Files`] for what it reads.

#![forbid(unsafe_code, clippy::disallowed_types)]
#![deny(
    dead_code,
    unreachable_pub,
    unnameable_types,
    clippy::disallowed_methods
)]

/// The methods and types a repository's `clippy.toml` bans.
mod banned;
/// What code reading returns when it fails.
mod error;
/// The languages code is read in.
mod language;
/// A Cargo manifest read through its typed schema, and where a file stands in its package.
mod manifest;
pub mod markdown;
/// The readers, one per language and format, and what they read.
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
