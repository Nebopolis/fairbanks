//! The Rust reader, over tree-sitter's parse tree: a file read once into its
//! items, each with what it states, every answer about it a filter over
//! them, and a code root's index of the references between its files'
//! items.

use std::ops::Range;
use std::sync::Arc;

use super::items::RefShape;
use super::{CodeImport, CodeItems, KeptCitation, Parsing, SourceFile, StubText};
use crate::InPackage;
use crate::manifest::PackagePlace;

/// An item's attributes, and the names serde and clap give a member.
mod attrs;
/// AST-based blanking of `#[cfg(test)]` and `#![cfg(test)]` subtrees.
mod cfg_test;
/// Comment citations of paths existing in host-kept folders.
mod citations;
/// What a Rust file states of an item.
mod facts;
/// Production-code hygiene scan over the parse tree.
mod hygiene;
/// A file's items, read once.
mod items;
/// Trait impl template extraction and instantiation for `macro_rules!`.
mod macros;
/// The names Rust gives every file.
mod names;
/// The grammar's node kinds the reader reads as items.
mod nodes;
/// An item's references.
mod refs;
/// A code root's index and surface.
mod resolve;
/// The packages a code root holds, by their manifests.
mod root;
/// What an item states as structure.
mod shape;
/// Orthogonal `Production`, `Test`, and `Comments` AST slices.
mod slices;

pub(crate) use macros::{
    CalledMacros, MacroEnv, MacroScope, RawMacroDef, ScopedMacroDef, extract_defs_from_text,
    scan_called_macros,
};
pub(crate) use resolve::{ModuleLevels, index, module_ancestors, surface};
pub(crate) use slices::FileSlices;

/// Checks whether `src` declares the out-of-line module at the path `module` from it, through its
/// inline modules, and whether every matching declaration is gated by `#[cfg(test)]` (or inside a
/// `#![cfg(test)]` file/module). Returns `None` when `src` does not declare it.
pub(crate) fn outline_mod_is_cfg_test(
    src: &str,
    module: &super::Symbol,
    parsing: &Parsing,
) -> Option<bool> {
    todo!()
}

/// What the `use` items and `extern crate` renames of `src` bring in,
/// wherever they stand in it.
pub(crate) fn imports(src: &str, parsing: &Parsing) -> Vec<CodeImport> {
    todo!()
}

/// The Rust file at `in_package` under its package, read once from its
/// text through `parsing`, marked as test code when `in_tests` holds, using
/// external and sibling `macro_rules!` definitions from `macros`.
pub(crate) fn read(
    in_package: &InPackage,
    in_tests: bool,
    text: String,
    parsing: &Parsing,
    macros: &MacroEnv,
    own_crate: Option<&str>,
) -> Box<dyn SourceFile> {
    todo!()
}

/// A Rust file read once into its items, each with what it states, for
/// every question about it. It keeps no parse tree.
struct RustFile {
    text: Arc<str>,
    items: CodeItems,
    comments: Box<[citations::Candidate]>,
    slices: FileSlices,
    cfg_test: Box<[Range<usize>]>,
}

impl RustFile {
    /// Parses `text`, the file at `in_package` under its package, and reads
    /// its items and what they state while the parse lives. A file that
    /// does not parse is no error.
    fn new(
        in_package: &InPackage,
        in_tests: bool,
        text: String,
        parsing: &Parsing,
        macros: &MacroEnv,
        own_crate: Option<&str>,
    ) -> RustFile {
        todo!()
    }
}

/// Each question is answered from the one reading of the items. A file that
/// does not parse answers from no items.
impl SourceFile for RustFile {
    fn text(&self) -> &str {
        todo!()
    }

    fn items(&self) -> &CodeItems {
        todo!()
    }

    fn stub(&self) -> StubText {
        todo!()
    }

    fn kept_citations(
        &self,
        from: &fair_base::RepoDir,
        files: &dyn fair_base::Files,
    ) -> Result<Vec<KeptCitation>, fair_base::Unreadable> {
        todo!()
    }

    fn slices(&self) -> &FileSlices {
        todo!()
    }

    fn strip_cfg_test(&self) -> String {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use fair_base::RepoPath;

    use crate::ItemFacts;
    use crate::reader::items::Receiver;
    use crate::reader::{
        CodeConst, CodeFiles, CodeIdent, CodeItem, CodePath, CodeType, Entry, Facts, ItemKind,
        Limit, PathSegment, Symbol, TypePath, Visibility, testing,
    };

    /// The reading of `src` as a crate's `src/lib.rs`, the one file it holds.
    fn lib(src: &str) -> CodeFiles {
        todo!()
    }

    fn path() -> RepoPath {
        todo!()
    }

    fn items(code: &CodeFiles) -> &CodeItems {
        todo!()
    }

    fn symbol(text: &str) -> Symbol {
        todo!()
    }

    fn const_value(src: &str, item: &str) -> Option<CodeConst> {
        todo!()
    }

    /// Spans, kinds and symbols are what a later step reads an item's body by.
    #[test]
    fn items_nest_with_symbols_kinds_and_spans() {
        todo!()
    }

    /// A restricted item is seen in the module its visibility names and under it, and nowhere else.
    #[test]
    fn a_restricted_visibility_reaches_the_module_its_path_names_and_those_under_it() {
        todo!()
    }

    /// A body's references split into the values, the types and the methods called on a value,
    /// so a method's name is never read as a path.
    #[test]
    fn a_body_names_values_and_types_apart_from_the_methods_it_calls() {
        todo!()
    }

    /// A call on a value keeps what the code writes of the value's type: a parameter's or a
    /// `let`'s type, a struct literal's, what a call of a path gives, a local bound to one of
    /// those, in a macro's tokens too; and nothing for `self` or a value it cannot see.
    #[test]
    fn a_call_on_a_value_keeps_what_the_code_writes_of_its_type() {
        todo!()
    }

    /// A type's rename leaves its impl's body and each method's body as they
    /// hash, so a row follows them under the new name.
    #[test]
    fn a_renamed_types_impl_and_methods_keep_their_body_hashes() {
        todo!()
    }

    /// A function in a macro's input holds the items its body declares, so
    /// no two members of one item overlap.
    #[test]
    fn a_macros_function_holds_the_items_its_body_declares() {
        todo!()
    }

    /// A local, a generic and a string or comment is no reference.
    #[test]
    fn references_leave_out_what_binds_locally_and_literals() {
        todo!()
    }

    #[test]
    fn reads_rust_consts() {
        todo!()
    }

    /// A tie's constant inside a macro's input is still there, as the macro
    /// call it names and as a member of its own.
    #[test]
    fn reads_consts_in_a_macros_input() {
        todo!()
    }

    /// A test function is told by its attributes, past qualifiers and an
    /// attribute's own arguments.
    #[test]
    fn reads_test_attributes_past_qualifiers() {
        todo!()
    }

    /// A stub keeps every item's head and empties each body the items hold,
    /// a function in a macro's input among them, but for an item that
    /// defines a macro.
    #[test]
    fn a_stub_empties_each_body_but_a_macros() {
        todo!()
    }
}
