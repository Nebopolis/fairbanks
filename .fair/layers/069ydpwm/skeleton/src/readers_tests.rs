//! The code readers, reached through the reading of a revision's files and
//! the language that owns each: what an item a row names states, its
//! fingerprint and symbol, which items a file lists, and a code root's index.

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

use std::collections::BTreeMap;

use crate::reader::testing;
use crate::{
    CodeFiles, CodeItem, CodeItems, CodeLanguage, CommentKind, CommentScope, Export, InPackage,
    ItemKey, Named, ReadFile, SourceSlice,
};
use fair_base::{Cell, Files, RepoDir, RepoPath, ShortHash, Sink, Unreadable};

fn path(text: &str) -> RepoPath {
    todo!()
}

fn cell(text: &str) -> Cell {
    todo!()
}

/// The reading of the revision that holds the files `files` lists.
fn reading(files: &[(&str, &str)]) -> CodeFiles {
    todo!()
}

fn uses_foundation(src: &str, library: &str) -> CodeFiles {
    todo!()
}

fn owner(name: &str) -> ItemKey {
    todo!()
}

#[test]
fn is_derived_constants_and_equality_require_a_known_library() {
    // Compile and read the same declaration so the real derive checks the contract.
    macro_rules! example {
        ($($item:item)*) => {
            mod sample { $($item)* }
            const SOURCE: &str = stringify!($($item)*);
        };
    }
    example! {
        #[derive(PartialEq, Eq, fair_base::Is)]
        #[is(on = Mode)]
        enum Kind {
            #[is(built)]
            On,
            #[is(built = "pub (crate)")]
            StandBy,
        }
        pub(crate) struct Mode(Kind);
    }
    assert!(sample::Mode::ON != sample::Mode::STAND_BY);
    let src = SOURCE;
    let key = owner("Mode");
    for code in [source("src/lib.rs", src), uses_foundation(src, "other")] {
        assert!(code.self_constants(&key).next().is_none());
        assert!(code.generated_traits(&key).next().is_none());
    }
    let code = uses_foundation(src, "fair-base");
    assert!(code.generated_traits(&key).eq(["PartialEq", "Eq"]));
    let values: Vec<_> = code
        .self_constants(&key)
        .map(|(name, reach)| (name.to_string(), *reach))
        .collect();
    assert_eq!(
        values,
        [
            ("ON".to_owned(), crate::Visibility::Public),
            ("STAND_BY".to_owned(), crate::Visibility::Crate),
        ]
    );
}

#[test]
fn self_constants_exclude_conditional_declarations() {
    todo!()
}

#[test]
fn a_shadowed_is_supplies_neither_constants_nor_equality() {
    todo!()
}

#[test]
fn a_shadowed_is_in_a_same_named_library_has_no_foundation_traits() {
    todo!()
}

#[test]
fn only_a_plain_owner_sealed_without_no_eq_gets_equality() {
    todo!()
}

#[test]
fn self_constants_from_the_declared_is_derive_are_only_built_units() {
    todo!()
}

/// A revision a test writes byte by byte, whose files need not be text.
struct Bytes(BTreeMap<RepoPath, Vec<u8>>);

impl Files for Bytes {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        todo!()
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        todo!()
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        todo!()
    }
}

/// The reading of the file `at` among `files`, read.
fn read(files: &[(&str, &str)], at: &str) -> CodeFiles {
    todo!()
}

/// The file `at` of `code`.
fn file<'c>(code: &'c CodeFiles, at: &str) -> &'c ReadFile {
    todo!()
}

/// The source file `at` holding `src`.
fn source(at: &str, src: &str) -> CodeFiles {
    todo!()
}

/// The items of the source file `src/lib.rs` of `code`.
fn items(code: &CodeFiles) -> &CodeItems {
    todo!()
}

/// A source file whose bytes are not UTF-8 does not read, as its own fault;
/// a file of no format stays bytes, hashed as they are.
#[test]
fn only_a_file_of_no_format_reads_when_it_is_not_text() {
    todo!()
}

/// What a formatting change, a comment, a local's name or a move must leave
/// alone, and what a signature or body change must move.
#[test]
fn an_items_fingerprint_moves_only_when_its_code_does() {
    todo!()
}

/// An item's definition path reads back to the same item, in a nested module, a `mod.rs`
/// module, an inline module and the crate root, and a path no file holds finds nothing.
#[test]
fn an_items_definition_path_finds_it_again() {
    todo!()
}

#[test]
fn item_at_root_resolves_declared_submodules_without_leaking_peer_targets() {
    todo!()
}

/// Each kind of item has a symbol that names it alone, and a row written as
/// code names it through a type finds the impl's member, not the trait's.
#[test]
fn a_symbol_names_one_item_of_each_kind() {
    todo!()
}

/// A trait impl's members stand in a trait impl, and a trait's own, an inherent impl's and a
/// type do not.
#[test]
fn only_a_trait_impls_members_stand_in_a_trait_impl() {
    todo!()
}

/// A file declares the names of its items, and no word of a type: a
/// lifetime's `static` and a pointer's `const` declare nothing.
#[test]
fn a_file_declares_its_items_names_and_no_word_of_a_type() {
    todo!()
}

/// An index resolves among the files of its root and nowhere else, so two
/// packages of one crate name in one reading never reach each other,
/// whatever else the reading read.
#[test]
fn an_index_resolves_only_among_the_files_of_its_root() {
    todo!()
}

/// A call on a value whose type the code writes means the method of that type alone, and one
/// whose type it does not write, or that a trait impl's member answers, stays unresolved.
#[test]
fn an_index_resolves_a_call_by_the_type_its_code_writes() {
    todo!()
}

/// Three types that each have a method `turn`, the receivers of the tests below.
const TURNERS: &str = "pub struct Knob { pub lever: Lever }\n\
                       impl Knob {\n    pub fn new() -> Self { Knob { lever: Lever } }\n    \
                       pub fn lever(&self) -> &Lever { &self.lever }\n    \
                       pub fn find(&self) -> Option<Lever> { None }\n    \
                       pub fn get(&self) -> Result<Dial, String> { Ok(Dial) }\n    \
                       pub fn turn(&self) -> bool { true }\n}\n\
                       pub struct Lever;\n\
                       impl Lever {\n    pub fn pull(&self) -> Dial { Dial }\n    \
                       pub fn turn(&self) -> bool { false }\n}\n\
                       pub struct Dial;\n\
                       impl Dial {\n    pub fn read(&self) -> bool { true }\n    \
                       pub fn turn(&self) -> bool { true }\n}\n";

/// The items of `src`, after [`TURNERS`], that call each method of [`TURNERS`] the index
/// resolves a call to, and the names of the calls each item makes that it does not resolve.
fn turned(src: &str) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, Vec<String>>) {
    todo!()
}

/// [`turned`], with the files `beside` beside `src/lib.rs`.
fn turned_beside(
    beside: &[(&str, &str)],
    src: &str,
) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, Vec<String>>) {
    todo!()
}

/// A call on a value another call gives means the method of the type that call's written result
/// names, through a chain, a local bound to it and a field, in a macro's tokens too, and a method
/// of the same name on another type is not it.
#[test]
fn an_index_resolves_a_call_on_a_value_another_call_gives() {
    todo!()
}

/// A call on what a reference, `?`, `.unwrap()` or `.expect()` gives of a value means the method
/// of the type the value's `Option` or `Result` holds. A call on what a generic function or a
/// closure gives, even one named as a function of the module, and a call on a value of a type
/// outside the root, stay unresolved.
#[test]
fn an_index_follows_references_and_unwrapping_to_a_receivers_type() {
    todo!()
}

/// The names of `calls`, owned.
fn calls(names: &[&str]) -> Vec<String> {
    todo!()
}

/// A crate's own type alias names the type it is for, each parameter bound to the argument the
/// code writes for it, so a call on what `?` or `.unwrap()` gives of its `Result` means the method
/// of the type it holds.
#[test]
fn an_index_follows_a_crates_own_type_alias_to_a_receivers_type() {
    todo!()
}

/// A dependency a package names `std` is not Rust's own library, so `.unwrap()` of its `Option`
/// gives no type the index reads.
#[test]
fn an_index_reads_no_unwrapping_of_a_dependency_named_std() {
    todo!()
}

/// A `for` binds an item of the value it iterates where the code writes its type: a slice's or an
/// array's element, the first argument of Rust's own collections, and an iterator's `Item`; a
/// tuple's field by its index is its element.
#[test]
fn an_index_reads_an_item_a_for_binds_and_a_tuples_element() {
    todo!()
}

/// A pattern binds what the code writes of its value's type: a `let … else`, an `if let` and a
/// `match` arm bind the field of the variant or struct the pattern's path names, `Some` what the
/// `Option` holds, and a tuple pattern each element, a `_` before it counted.
#[test]
fn an_index_reads_what_a_pattern_binds() {
    todo!()
}

/// Test code is one fact per item: a file a package's tests hold, a module
/// built only for tests, and a test function, but not a module named tests
/// under `src/`.
#[test]
fn an_item_is_test_code_by_its_package_place_or_its_attributes() {
    todo!()
}

/// A tied item's facts: a constant's value however the file states it, a
/// field's default, a member's names as serde and a command line spell them,
/// and a JSON value by its pointer, which states nothing.
#[test]
fn an_items_facts_read_values_defaults_and_words() {
    todo!()
}

/// The name serde writes a variant or a field as, from its own `rename` or its container's
/// `rename_all`, and none where the container has no serde form or serde skips it.
#[test]
fn an_items_serde_names_follow_rename_and_rename_all() {
    todo!()
}

/// A root's surface: what each package's root gives through `pub use`, a
/// glob and a `pub mod`, and what each type of a signature names, an item
/// of another package of the root, an external path of a declared crate,
/// or unread.
#[test]
fn a_surface_gives_each_roots_exports_and_what_each_type_names() {
    todo!()
}

/// A `#[macro_export]` macro is a macro its crate's root gives, wherever it
/// stands, apart from the root's items, and a macro without the attribute is
/// none.
#[test]
fn a_macro_export_macro_is_a_root_macro_and_a_plain_macro_is_not() {
    todo!()
}

#[test]
fn a_root_crate_alias_binds_names_in_nested_modules() {
    todo!()
}

#[test]
fn a_dependency_renamed_to_core_is_outside_the_rust_library() {
    todo!()
}

/// Setting path dependencies keeps a renamed dependency under its table key
/// and updates or removes path entries across every dependency table.
#[test]
fn set_path_dependencies_keeps_renamed_key_and_updates_every_dependency_table() {
    todo!()
}

/// A binary-only package with no library follows its main binary's module tree in `Package::modules`.
#[test]
fn a_binary_only_package_lists_its_main_module_tree_in_modules() {
    todo!()
}

/// Two impl blocks of one type in the same file have distinct keys, each returning its own block.
#[test]
fn two_impl_blocks_of_one_type_have_distinct_keys_returning_each_block() {
    todo!()
}

/// A file loaded by `#[cfg(test)] mod tests;` (and its child modules) marks every item as test code.
#[test]
fn a_file_loaded_by_a_cfg_test_mod_marks_its_items_as_test() {
    todo!()
}

/// The first item of the file at `at` among `files` is test code, as a read of the tree says and as a
/// read of another revision's files says.
fn first_is_test(files: &[(&str, &str)], at: &str) -> [bool; 2] {
    todo!()
}

/// A file read from another revision is test code where the tree's own read says so: a helper that a
/// test module's file declares, a module of an inline test module, and no file for a test module of
/// its name elsewhere.
#[test]
fn a_file_of_another_revision_is_test_code_by_the_whole_path_that_loads_it() {
    todo!()
}

/// The modules of a program of one file sit beside that file, so no `mod` line of it declares a file
/// in the folder of its name.
#[test]
fn a_program_of_one_file_declares_no_file_in_the_folder_of_its_name() {
    todo!()
}

/// A closing comma is layout everywhere but in a tuple of one, which it makes.
#[test]
fn a_reflow_keeps_the_comma_that_makes_a_tuple_of_one() {
    todo!()
}

/// Production hygiene flags public glob re-exports (`pub use ...::*;`) and dead-code expects on
/// non-serde items, while keeping internal globs, test globs, and serde enums clean.
#[test]
fn hygiene_flags_pub_glob_reexports_and_non_serde_dead_code_expects() {
    todo!()
}

/// `cfg_attr` only exempts bare `cfg_attr(test, ...)`; non-test `cfg_attr` wrappers around
/// `allow(...)` or disallowed `expect(...)` (including nested `cfg_attr`) are flagged as
/// suppressions, and blank whitespace `reason = "   "` neither satisfies `expect` nor guards
/// panics.
#[test]
fn hygiene_catches_cfg_attr_bypasses_and_blank_expect_reasons() {
    todo!()
}

#[test]
fn kept_citations_resolve_existing_kept_paths_and_ignore_non_citations() {
    todo!()
}

#[test]
fn must_use_non_exhaustive_and_parse_errors_are_recorded_on_items() {
    todo!()
}

#[test]
fn rust_slices_separate_production_test_and_comments() {
    todo!()
}

#[test]
fn rust_production_slice_rejects_code_attribute_and_syntax_edits() {
    todo!()
}

#[test]
fn strip_comments_handles_fresh_incremental_and_inline_block_cases() {
    todo!()
}

#[test]
fn rust_slices_guard_bodies_parse_errors_tuples_macros_and_test_placement() {
    todo!()
}

#[test]
fn strip_comments_handles_headers_doc_attrs_anchors_and_scope() {
    todo!()
}

#[test]
fn rust_facts_methods_align_with_fair_derive_and_ignore_comments() {
    todo!()
}

#[test]
fn a_facts_const_reads_as_the_method_the_derive_writes_on_its_type() {
    // Compile and read the same declaration so the real derive names the method.
    macro_rules! example {
        ($($item:item)*) => {
            mod sample { $($item)* }
            const SOURCE: &str = stringify!($($item)*);
        };
    }
    example! {
        use fair_base::Is;
        #[derive(Clone, Copy, PartialEq, Eq, fair_base::Is)]
        #[is(on = Mode, facts = ModeFacts)]
        enum Kind {
            #[is(built)]
            On,
        }
        #[derive(Clone, Copy)]
        pub(crate) struct Mode(Kind);
        #[fair_base::facts(of = self::Mode)]
        pub(crate) trait ModeFacts: Is<Mode> {
            const OF_THE_FILES: bool;
            const TYPE: u8;
        }
        impl ModeFacts for mode::On {
            const OF_THE_FILES: bool = true;
            const TYPE: u8 = 3;
        }
    }
    assert!(sample::Mode::ON.of_the_files());
    assert_eq!(sample::Mode::ON.type_(), 3);
    let code = source("src/lib.rs", SOURCE);
    for (fact, method) in [("OF_THE_FILES", "of_the_files"), ("TYPE", "type_")] {
        let key = owner(&format!("ModeFacts::{fact}"));
        let read: Vec<_> = (code.facts_accessors(&key))
            .map(|(of, accessor)| {
                let Some(crate::ItemShape::Fn(sig)) = accessor.shape() else {
                    panic!("{fact}'s method is no fn");
                };
                (
                    of.last_name(),
                    accessor.name().map(ToString::to_string),
                    accessor.is_public(),
                    sig.has_receiver && sig.params.is_empty(),
                )
            })
            .collect();
        assert_eq!(
            read,
            [("Mode", Some(method.to_owned()), true, true)],
            "{fact}"
        );
    }
    assert!(code.facts_accessors(&owner("Mode")).next().is_none());
}

#[test]
fn strip_cfg_test_handles_block_initializers_and_comparisons() {
    todo!()
}

#[test]
fn strip_cfg_test_handles_inner_attrs_stacked_attrs_and_compounds() {
    todo!()
}

#[test]
fn macro_export_outer_doc_and_proc_macro_exports_avoid_hand_lexing_bugs() {
    todo!()
}

#[test]
fn imports_are_each_name_a_texts_use_items_bind_wherever_they_stand() {
    todo!()
}

/// clap's derives print an outer doc comment as the command line's help, so it is code: an edit
/// of one moves Production and no strip removes it, while other comments stay comments.
#[test]
fn a_doc_comment_a_clap_derive_prints_is_code() {
    todo!()
}

#[test]
fn clap_help_docs_slice_separates_help_prose_from_executable_logic() {
    todo!()
}
