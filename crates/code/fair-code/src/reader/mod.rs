//! Source code read through a parser, behind one seam per language, and the
//! files whose items are found by a key: a revision's files read once each
//! into its one reading, the items a source file holds with what each
//! states, an item found by name in a file, and a code root's index over
//! the same reading.
//!
//! A file is parsed only while it is read. What any later question asks of
//! it, its items' facts among them, the reading kept then, so no answer
//! parses a file again or finds a node back by its span.
//!
//! A file need not parse. A reader answers from what it can read; in a file
//! that does not read whole, an item's span may be wrong.

use tree_sitter::Node;

/// What an edge of an index says and where it goes.
mod edges;
/// What a code item states: its signature, members and value.
mod facts;
/// A code root's items and the reference edges between them.
mod index;
/// A source file's items as the one reading gives them.
mod items;
/// A reading made outside the reader joined to a code root's items.
mod join;
/// The files a row names an item in by a key: proto, JSON, and source files read for their outline.
mod keyed;
/// What an item is.
mod kinds;
/// The outline reader of Python, Java, Kotlin, C++ and TypeScript files.
mod outline;
/// The proto reader.
mod proto;
/// A revision's one reading, and the files it read.
mod read;
/// The Rust reader.
pub(crate) mod rust;
/// The rustc driver's index joined to a code root's items, and the bodies' calls and writes it gives.
mod rustc;
/// A SCIP index's references joined to a code root's items.
mod scip;
/// What an item states as structure.
mod shape;
/// The items a file names by the steps of their names.
mod stepped;
/// What a code root's packages give, and what their items' types name.
mod surface;
/// An item's identity within its file, and across a code root.
mod symbol;
/// Who may name an item.
mod visible;

pub(crate) use edges::{EdgeKind, EdgeTarget};
pub use facts::{CodeConst, ItemFacts};
pub(crate) use facts::{CodeField, CodeMember, Facts, MemberKind, ProtoKind};
pub use index::CodeIndex;
pub(crate) use items::{Body, Entry, Unread};
pub use items::{
    CasedKinds, ClapHelpItem, CodeIdent, CodeImport, CodeItem, CodeItems, CodePath, CodeToken,
    CommentKind, CommentScope, FactsMethod, Fingerprint, HygieneKind, HygieneSite, KeptCitation,
    NameCase, ProcMacroExport, SourceComment, SourceOrder, SourceSlice, StrippedComments,
    TestModule,
};
pub use join::Outside;
pub use kinds::{ItemKind, item_kind};
pub use read::{
    Blobs, CodeFiles, ItemContents, ItemName, ReadFile, ReadFiles, ReadItem, SourceText,
};
pub use rustc::{CallMade, CodeBodies, CompiledBodies};
pub use scip::Scip;
pub(crate) use shape::PathSegment;
pub use shape::{
    CodeParam, CodeSignature, CodeType, FieldShape, ImplShape, ItemShape, Receiving, TypeParam,
    TypePath,
};
pub use visible::{Limit, Visibility};

pub(crate) use surface::PackageFacts;
pub use surface::{CodeSurface, Export, ExternalName, Named, Package};
pub use symbol::{Holder, ItemKey, Symbol};

#[cfg(test)]
pub(crate) use read::testing;
pub(crate) use read::{NamedCrate, Parsing};

/// A source file of a code language, read once from one parse into its
/// items, each with what it states. Every answer about the file comes from
/// that reading, which keeps no parse.
pub(crate) trait SourceFile: Send + Sync {
    /// The text it was read from, which its items' spans index.
    fn text(&self) -> &str;

    /// Its items.
    fn items(&self) -> &CodeItems;

    /// The text with every function body its items hold replaced by a
    /// stub, but for a body whose closing brace may be the next item's and
    /// the bodies inside an item that defines a macro.
    fn stub(&self) -> StubText;

    /// Comment lines in this file that cite a path existing in `files` inside a folder
    /// [`fair_base::KeptFolder`] names, reading each path token from the repository top or
    /// resolved against `from`.
    ///
    /// # Errors
    /// A directory or file in `files` does not read.
    fn kept_citations(
        &self,
        from: &fair_base::RepoDir,
        files: &dyn fair_base::Files,
    ) -> Result<Vec<KeptCitation>, fair_base::Unreadable>;

    /// Precomputed `Production`, `Test`, and `Comments` slices of this source file.
    fn slices(&self) -> &rust::FileSlices;

    /// The source text with `#![cfg(test)]` files and `#[cfg(test)]` subtrees blanked out while
    /// preserving line numbers.
    fn strip_cfg_test(&self) -> String;
}

/// A source file's text with its bodies stubbed, which a store writes as it prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StubText(pub(crate) String);

impl StubText {
    /// Wraps formatted or stubbed source text for writing.
    #[must_use]
    pub fn new(text: String) -> StubText {
        StubText(text)
    }

    /// Wraps source text with the leading `// fair-skeleton-stub` marker if not already present.
    #[must_use]
    pub fn seeded(text: &str) -> StubText {
        let body = text
            .strip_prefix(read::SKELETON_STUB_MARKER)
            .unwrap_or(text);
        StubText(format!("{}{body}", read::SKELETON_STUB_MARKER))
    }

    /// The underlying text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Its text is what a store writes.
impl fair_form::Print for StubText {
    fn print(&self, out: &mut fair_form::Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

fn text<'s>(src: &'s str, node: Node<'_>) -> &'s str {
    src.get(node.byte_range()).unwrap_or_default()
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

/// The line of a zero-based `row`, counted from one.
fn line(row: usize) -> std::num::NonZeroU32 {
    std::num::NonZeroU32::MIN.saturating_add(u32::try_from(row).unwrap_or(u32::MAX))
}

/// The tokens under `node`, each node of a kind in `comments` left out and
/// each of a kind in `strings` one token, so a comment or a reformat leaves
/// them as they were.
fn tokens<'s>(src: &'s str, node: Node<'_>, comments: &[&str], strings: &[&str]) -> Vec<&'s str> {
    let mut out = Vec::new();
    walk(node, |n| match n.kind() {
        kind if comments.contains(&kind) => false,
        kind if strings.contains(&kind) => {
            out.push(text(src, n));
            false
        }
        _ if n.child_count() == 0 => {
            if !n.is_missing() {
                out.push(text(src, n));
            }
            false
        }
        _ => true,
    });
    out
}

/// Calls `visit` on `root` and everything under it, in source order, going
/// under a node only when `visit` says so.
fn walk<'t>(root: Node<'t>, mut visit: impl FnMut(Node<'t>) -> bool) {
    let mut cursor = root.walk();
    let mut down = visit(cursor.node());
    loop {
        if down && cursor.goto_first_child() {
            down = visit(cursor.node());
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                down = visit(cursor.node());
                break;
            }
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}
