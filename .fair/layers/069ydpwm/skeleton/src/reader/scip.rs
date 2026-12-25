//! A SCIP index's references, joined to a code root's items. The `scip`
//! crate decodes the index; this places its occurrences by the line starts
//! of each file and the bytes SCIP counts.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use fair_base::{CrateName, RepoPath};
use fair_form::{Format, Raw};
use protobuf::{Enum as _, Message as _};
use scip::types::descriptor::Suffix;
use scip::types::{Document, Index, SymbolRole};

use super::CodeItem;
use super::index::{FoundEdge, RootItems, TargetId};
use super::join::{Place, RootPlaces, holder, key_of};
use crate::{CodeError, ItemKind};

/// One occurrence of a symbol, as far as the index needs it.
struct Occurrence<'b> {
    line: usize,
    column: usize,
    /// It ends on a later line, as only a whole file's module does.
    many_lines: bool,
    symbol: &'b str,
    definition: bool,
    /// The symbol is a name local to a body.
    local: bool,
}

impl<'b> Occurrence<'b> {
    fn of(found: &'b scip::types::Occurrence) -> Occurrence<'b> {
        todo!()
    }
}

/// A SCIP index a language server wrote for one tree, decoded once: each document by its repository path, and the packages it defines something of, which are the project's own. Every code root of that tree joins its references from it.
pub struct Scip {
    documents: BTreeMap<RepoPath, Document>,
    packages: BTreeSet<CrateName>,
}

/// An index read from its protobuf bytes.
impl Format for Scip {
    type Fault = CodeError;

    fn read(raw: Raw<'_>) -> Result<Scip, CodeError> {
        todo!()
    }
}

impl Scip {
    /// The index the bytes `scip` hold, a document whose path is no repository path left out.
    fn decode(scip: &[u8]) -> Result<Scip, CodeError> {
        todo!()
    }

    /// The occurrences of the document of `path`, none where the index has no document of it.
    fn occurrences(&self, path: &RepoPath) -> Vec<Occurrence<'_>> {
        todo!()
    }
}

/// A global symbol's package.
fn package(symbol: &str) -> Option<CrateName> {
    todo!()
}

/// The module a symbol names, when its last descriptor is a namespace.
fn module(symbol: &str) -> Option<String> {
    todo!()
}

/// The byte an occurrence starts at in the file of `place`, with the items
/// around it, outermost first. The range counts bytes, as rust-analyzer
/// writes it.
fn locate<'i>(place: &Place<'i>, found: &Occurrence<'_>) -> Option<(usize, Vec<&'i CodeItem>)> {
    todo!()
}

/// A definition's item.
struct Definition<'a> {
    file: &'a RepoPath,
    key: TargetId,
    /// The item is test code.
    test: bool,
    /// The span of the item around it, empty at a file's top level.
    parent: Range<usize>,
    depth: usize,
}

/// The definitions a reference at `at` in `file` means, as a symbol can have
/// several: test crates share a package's symbols, and so do items of two
/// bodies in a file. In its own file, the deepest whose parent holds it wins,
/// or else the shallowest. In another file, one that is no test code wins.
fn nearest<'s, 'a>(
    sites: &'s [Definition<'a>],
    file: &RepoPath,
    at: usize,
) -> Vec<&'s Definition<'a>> {
    todo!()
}

/// Where each symbol of the index is defined.
#[derive(Default)]
struct Definitions<'a> {
    sites: BTreeMap<&'a str, Vec<Definition<'a>>>,
    /// The `mod name;` item that names each module, which is defined outside
    /// any item, by a range over its whole file.
    module_lines: BTreeMap<&'a str, TargetId>,
}

impl<'a> Definitions<'a> {
    fn read(
        documents: &'a [(&'a RepoPath, Vec<Occurrence<'a>>)],
        places: &RootPlaces<'_>,
        items: &RootItems,
    ) -> Self {
        todo!()
    }
}

/// The edges `scip`, written for the tree the root is in, gives between the
/// items of the root's files, placed by `places`. Only the documents of the
/// root's files are read. A reference joins to the innermost named item
/// whose span holds it, a variant's to its enum, as the reader's are. Its
/// symbol's definition joins the same way, so a field's use reaches its
/// struct.
pub(crate) fn edges(scip: &Scip, places: &RootPlaces<'_>, items: &RootItems) -> Vec<FoundEdge> {
    todo!()
}

#[cfg(test)]
mod tests {
    use scip::types::Occurrence as Found;

    use super::*;
    use crate::reader::index::EdgeSource;
    use crate::reader::{EdgeKind, EdgeTarget, testing};
    use crate::{CodeFiles, CodeIndex, CodeLanguage, ItemKey, Outside};

    /// One occurrence, a definition or not.
    fn occurrence(range: &[i32], symbol: &str, definition: bool) -> Found {
        todo!()
    }

    /// A definition at a line and column.
    fn def(line: i32, column: i32, symbol: &str) -> Found {
        todo!()
    }

    /// A reference at a line and column.
    fn at(line: i32, column: i32, symbol: &str) -> Found {
        todo!()
    }

    fn scip(documents: &[(&str, Vec<Found>)]) -> Vec<u8> {
        todo!()
    }

    fn key(path: &str, symbol: &str) -> ItemKey {
        todo!()
    }

    /// The files `files` lists, as a revision holds them.
    fn tree(files: &[(&str, &str)]) -> BTreeMap<RepoPath, String> {
        todo!()
    }

    /// The index of every file of the revision `code` reads, with the SCIP
    /// `documents` added.
    fn indexed(code: &CodeFiles, documents: &[(&str, Vec<Found>)]) -> CodeIndex {
        todo!()
    }

    /// Each edge out of an item that SCIP backs.
    fn from_scip(index: &CodeIndex, from: &ItemKey) -> Vec<EdgeTarget> {
        todo!()
    }

    const P: &str = "rust-analyzer cargo app 0.1.0 ";

    fn sym(descriptor: &str) -> String {
        todo!()
    }

    /// An occurrence joins to the innermost item, a field to its struct, and a
    /// symbol nobody defines to its package.
    #[test]
    fn references_join_to_items_and_external_packages() {
        todo!()
    }

    /// Test crates and a file's bodies share symbols, so a reference takes the
    /// definition nearest it, and an edge both readings find has both sources.
    #[test]
    fn a_shared_symbol_resolves_to_the_nearest_definition() {
        todo!()
    }

    /// A whole file's module has no item of its own, so `mod name;` stands for it.
    #[test]
    fn a_files_module_is_the_item_that_names_it() {
        todo!()
    }

    /// A call through a trait reaches its impls by the trait member's edges in.
    #[test]
    fn an_impl_member_implements_the_trait_member_of_its_name() {
        todo!()
    }

    #[test]
    fn bytes_that_do_not_read_are_an_error() {
        todo!()
    }
}
