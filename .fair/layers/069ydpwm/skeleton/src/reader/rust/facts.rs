//! What a Rust file states of its items beside their signatures, read once
//! while its parse is alive: a constant's value, and the members of an
//! enum, struct or variant with how serde and a command line spell them. A
//! constant or function the code names is found by its symbol among the
//! file's items, by the address the items keep of it.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use fair_base::{Decimal, Digits, Has, Sign};
use fair_form::Format as _;
use tree_sitter::Node;

use super::attrs::{Attrs, MemberForm, Serde, clap_name, steps};
use super::items::{NodeAt, Parsed};
use super::names::IntType;
use super::nodes::{is_comment, type_name};
use crate::reader::facts::Stated;
use crate::reader::items::Address;
use crate::reader::{
    CodeConst, CodeField, CodeItem, CodeItems, CodeMember, MemberKind, Parsing, Symbol, children,
    item_kind, text,
};

/// How many constants deep one value may name others before the reader stops.
const DEPTH: usize = 8;

/// The items of `parsed`, a parse of `src`, each with what it states beside
/// its signature, a fragment parsed through `parsing`.
pub(super) fn state(parsed: Parsed<'_>, src: &str, parsing: &Parsing) -> CodeItems {
    todo!()
}

/// A Rust file's text and items with its parse, for the one reading of what
/// its items state.
struct File<'f, 't> {
    src: &'f str,
    parsed: &'f Parsed<'t>,
    parsing: &'f Parsing,
    /// The address of each item by its steps as code names it through a
    /// type, the first of two, made the first time a name is not found as
    /// written.
    typed: OnceCell<BTreeMap<Vec<String>, Address>>,
    /// The file's match arms that map a text to a variant, read the first
    /// time an enum's words are asked for.
    arms: OnceCell<Vec<Arm<'f>>>,
}

impl<'f, 't> File<'f, 't> {
    fn items(&self) -> &CodeItems {
        todo!()
    }

    /// The node the item at `at` was read from.
    fn node(&self, at: &Address) -> Option<Node<'t>> {
        todo!()
    }

    /// What `item`, at `at`, states beside its signature, when it states
    /// anything.
    fn stated(&self, at: &Address, item: &CodeItem) -> Option<Stated> {
        todo!()
    }

    /// The value of a constant, a static, or a macro call that goes by a
    /// constant in its input.
    fn value_of(&self, at: &Address, item: &CodeItem, depth: usize) -> Option<CodeConst> {
        todo!()
    }

    /// The value of an expression written as text, read in this file.
    fn value_text(&self, expression: &str, depth: usize) -> Option<CodeConst> {
        todo!()
    }

    /// The item code names by `path`, with its address: the one of that
    /// symbol, else the one it names through a type.
    fn named_item(&self, path: &str) -> Option<(&Address, &CodeItem)> {
        todo!()
    }

    /// The address of each item by its steps as code names it through a type.
    fn typed(&self) -> &BTreeMap<Vec<String>, Address> {
        todo!()
    }

    /// The value of the constant this file declares at `path`.
    fn named(&self, path: &str, depth: usize) -> Option<CodeConst> {
        todo!()
    }

    /// The value of the tail expression of the function at `path`.
    fn returned(&self, path: &str) -> Option<CodeConst> {
        todo!()
    }

    /// The expression the body of the function at `at` ends with.
    fn tail(&self, at: &Address) -> Option<Node<'t>> {
        todo!()
    }

    fn values<'v>(&'v self, src: &'v str, depth: usize) -> Values<'v, 'f, 't> {
        todo!()
    }

    /// The variants of the enum `item`, at `at`, or the fields of the
    /// struct or of the variant, each with how serde and a command line
    /// spell it.
    fn members(&self, at: &Address, item: &CodeItem) -> Option<Vec<CodeMember>> {
        todo!()
    }

    /// The value the `Default` impl of the struct `item` gives each field it
    /// writes out.
    fn defaults(&self, item: &CodeItem) -> BTreeMap<String, CodeConst> {
        todo!()
    }

    /// The word each variant of the enum `name` is read by, where a `match`
    /// on a text maps one to it: the arm's first text.
    fn words(&self, name: &str) -> BTreeMap<String, String> {
        todo!()
    }
}

/// A match arm that maps a text to a variant, as an enum's words read it:
/// the arm's first text, and the variant its value gives, `Name::V` or, in
/// an impl of the enum, `Self::V`, alone or as the one argument of `Some` or
/// `Ok`.
struct Arm<'s> {
    word: String,
    /// The enum the path names: `Name`, or for `Self`, the type of the impl
    /// it stands in.
    owner: String,
    variant: &'s str,
}

impl<'s> Arm<'s> {
    /// What `arm` maps, when it maps a text to a variant.
    fn read(src: &'s str, arm: Node<'_>) -> Option<Arm<'s>> {
        todo!()
    }
}

/// A string or byte string literal's value, a `concat!` of them, or such a
/// text made a `String`.
fn text_of(src: &str, node: Node<'_>) -> Option<String> {
    todo!()
}

/// The texts a pattern matches, when it is texts alone.
fn texts(src: &str, pattern: Node<'_>) -> Option<Vec<String>> {
    todo!()
}

/// Reads constant values in one source, naming the constants of a file.
struct Values<'a, 'f, 't> {
    file: &'a File<'f, 't>,
    src: &'a str,
    depth: usize,
}

impl Values<'_, '_, '_> {
    /// An expression's value: a literal, a text or a list of texts, a
    /// duration, an integer, or a constant of the file it names.
    fn of(&self, node: Node<'_>) -> Option<CodeConst> {
        todo!()
    }

    /// An integer: literals, `+ - * / % << >> & | ^`, a cast to an integer
    /// type as Rust casts it, an integer type's `MIN`, `MAX` or `BITS`, and a
    /// constant of the file it names.
    fn int(&self, node: Node<'_>) -> Option<i128> {
        todo!()
    }
}

/// The step a path takes past `Duration`, as `from_secs` in
/// `std::time::Duration::from_secs`.
fn duration(src: &str, path: Node<'_>) -> Option<String> {
    todo!()
}

/// A float literal's number, exact, as written.
fn ratio(literal: &str) -> Option<Decimal> {
    todo!()
}

impl IntType {
    fn min(self) -> i128 {
        todo!()
    }

    /// None for `u128::MAX`, which no `i128` holds.
    fn max(self) -> Option<i128> {
        todo!()
    }

    /// `n as` this type, wrapped as Rust wraps it.
    fn cast(self, n: i128) -> Option<i128> {
        todo!()
    }
}

/// A node's named children, with no comments.
fn operands(node: Node<'_>) -> Vec<Node<'_>> {
    todo!()
}

/// What an item of a kind states beside its signature.
#[derive(Clone, Copy)]
struct Beside {
    /// What it states.
    states: States,
    /// Whether its fields' defaults are read: a struct's.
    defaults: bool,
    /// Whether a macro call goes by it, the first constant of its input.
    goes_by: bool,
}

/// What an item states beside its signature.
#[derive(Clone, Copy)]
enum States {
    /// Its members: a struct's fields, an enum's variants, a variant's
    /// fields.
    Members,
    /// Its value: a constant's or a static's.
    Value,
    /// The value of the constant its input goes by: a macro call's.
    InputValue,
    /// Nothing.
    Nothing,
}

/// One row per kind of item, each column a field of [`Beside`].
macro_rules! beside {
    ($($kind:ident: $states:ident, $defaults:literal, $goes:literal;)*) => {$(
        impl Has<Beside> for item_kind::$kind {
            const FACTS: Beside = Beside {
                states: States::$states,
                defaults: $defaults,
                goes_by: $goes,
            };
        }
    )*};
}

beside! {
    Function: Nothing, false, false;
    Method: Nothing, false, false;
    Test: Nothing, false, false;
    Struct: Members, true, false;
    Union: Nothing, false, false;
    Enum: Members, false, false;
    Variant: Members, false, false;
    Trait: Nothing, false, false;
    Impl: Nothing, false, false;
    TypeAlias: Nothing, false, false;
    Const: Value, false, true;
    Static: Value, false, false;
    Module: Nothing, false, false;
    Macro: Nothing, false, false;
    MacroCall: InputValue, false, false;
    ExternBlock: Nothing, false, false;
    Use: Nothing, false, false;
    Other: Nothing, false, false;
}
