//! The outline reader: the items of a Python, Java, Kotlin, C++ or
//! TypeScript file, read from the language's tree-sitter grammar for their
//! names, lines and token hashes alone. An item is a function, a method, a
//! class or another declared type, an enum and its constants, a field, a
//! constant, or an assignment at the top of a module or class, named within
//! its file by the steps its language writes a path in, `Job.run` or
//! `ns::Handler::create`. A file is read as far as it parses, and an item
//! inside a part that does not parse is read where its grammar finds it.
//! The reader resolves no import, reads no value and keeps no parse.

use fair_base::{RepoPath, ShortHash};
use tree_sitter::Node;

use super::stepped::{Found, NamedFile, Naming};
use super::{Parsing, line, text, tokens};

/// C++'s items.
mod cpp;
/// Java's items.
mod java;
/// Kotlin's items.
mod kotlin;
/// Python's items.
mod python;
/// TypeScript's items, and TSX's.
mod typescript;

/// A language whose files the reader reads for their outline alone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum OutlineLanguage {
    /// Python, `.py` and `.pyi`.
    Python,
    /// Java, `.java`.
    Java,
    /// Kotlin, `.kt` and `.kts`.
    Kotlin,
    /// C++, its sources and headers, `.h` among them.
    Cpp,
    /// TypeScript, `.ts`, `.mts` and `.cts`.
    TypeScript,
    /// TypeScript with JSX, `.tsx`.
    Tsx,
}

impl OutlineLanguage {
    /// The language whose file `path` is, by its extension.
    pub(super) fn of(path: &RepoPath) -> Option<OutlineLanguage> {
        todo!()
    }

    /// Its tree-sitter grammar, which [`Parsing`] makes its one parser of.
    pub(super) fn grammar(self) -> tree_sitter::Language {
        todo!()
    }

    /// The node kinds of its comments, which an item's hash leaves out.
    fn comments(self) -> &'static [&'static str] {
        todo!()
    }

    /// The node kinds of its string literals, each one token of an item's hash.
    fn strings(self) -> &'static [&'static str] {
        todo!()
    }

    /// What its names write between steps.
    fn separator(self) -> &'static str {
        todo!()
    }

    /// The outline of the file whose text is `src` and whose bytes hash to
    /// `whole`, as far as it parses through `parsing`: each item its walk
    /// declares, its tokens hashed by [`super::tokens`] with the language's
    /// comments and strings. A file its grammar gives no tree of has no items.
    pub(super) fn outline(self, src: &str, whole: ShortHash, parsing: &Parsing) -> NamedFile {
        todo!()
    }
}

/// One item a language's walk found: its steps from the file's top, the
/// node of its name, and the node its text is.
struct Declared<'t> {
    steps: Vec<String>,
    at: Node<'t>,
    node: Node<'t>,
}

impl<'t> Declared<'t> {
    /// The item named `name`, written at the node `at`, under `steps`,
    /// whose text is `node`'s.
    fn new(steps: &[String], name: &str, at: Node<'t>, node: Node<'t>) -> Declared<'t> {
        todo!()
    }
}

/// The text and node of `node`'s child of the field `field`, if it has one.
fn field_name<'s, 't>(src: &'s str, node: Node<'t>, field: &str) -> Option<(&'s str, Node<'t>)> {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fair_base::{Cell, RepoPath};

    use crate::reader::{ItemName, testing};

    fn cell(text: &str) -> Cell {
        todo!()
    }

    /// The line each of `cells` names in the file `at`, `None` for one that names nothing.
    fn lines(at: &RepoPath, src: &str, cells: &[&str]) -> Vec<Option<u32>> {
        todo!()
    }

    #[test]
    fn python_items_are_found_by_name_and_by_last_steps() {
        todo!()
    }

    #[test]
    fn java_items_are_found_by_name_and_by_last_steps() {
        todo!()
    }

    #[test]
    fn kotlin_items_are_found_by_name_and_by_last_steps() {
        todo!()
    }

    #[test]
    fn cpp_items_are_found_by_name_and_by_last_steps() {
        todo!()
    }

    #[test]
    fn typescript_items_are_found_by_name_and_by_last_steps() {
        todo!()
    }

    #[test]
    fn a_comment_or_a_reformat_leaves_an_items_hash_and_a_change_moves_it() {
        todo!()
    }

    #[test]
    fn items_of_one_name_share_a_hash_that_a_change_to_any_moves() {
        todo!()
    }

    #[test]
    fn a_rust_item_is_on_the_line_of_its_own_first_token() {
        todo!()
    }

    #[test]
    fn a_step_that_holds_the_separator_is_one_step_a_cell_never_splits() {
        todo!()
    }

    #[test]
    fn a_typedef_names_the_anonymous_type_it_gives_one() {
        todo!()
    }
}
