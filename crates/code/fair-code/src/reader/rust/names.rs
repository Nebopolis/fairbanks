//! The names Rust gives every file: its primitive types, each integer's
//! width and sign among them, the words a path starts from that name no
//! crate of the code, and its prelude.

/// An integer type: its width in bits and whether it is signed.
#[derive(Clone, Copy)]
pub(super) struct IntType {
    pub(super) bits: u8,
    pub(super) signed: bool,
}

const fn int(bits: u8, signed: bool) -> IntType {
    IntType { bits, signed }
}

/// Rust's primitive types, each with its width and sign where it is an
/// integer.
const PRIMITIVES: [(&str, Option<IntType>); 17] = [
    ("bool", None),
    ("char", None),
    ("str", None),
    ("f32", None),
    ("f64", None),
    ("i8", Some(int(8, true))),
    ("i16", Some(int(16, true))),
    ("i32", Some(int(32, true))),
    ("i64", Some(int(64, true))),
    ("i128", Some(int(128, true))),
    ("isize", Some(int(64, true))),
    ("u8", Some(int(8, false))),
    ("u16", Some(int(16, false))),
    ("u32", Some(int(32, false))),
    ("u64", Some(int(64, false))),
    ("u128", Some(int(128, false))),
    ("usize", Some(int(64, false))),
];

/// The types, traits, values and functions the prelude gives every file,
/// beside the primitive types.
const PRELUDE: [&str; 39] = [
    "Option",
    "Some",
    "None",
    "Result",
    "Ok",
    "Err",
    "Vec",
    "String",
    "Box",
    "ToString",
    "ToOwned",
    "Clone",
    "Copy",
    "Send",
    "Sync",
    "Sized",
    "Drop",
    "Fn",
    "FnMut",
    "FnOnce",
    "Iterator",
    "IntoIterator",
    "Extend",
    "DoubleEndedIterator",
    "ExactSizeIterator",
    "Default",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "AsRef",
    "AsMut",
    "Into",
    "From",
    "TryFrom",
    "TryInto",
    "FromIterator",
    "Unpin",
    "drop",
];

/// The macros the prelude gives every file.
const PRELUDE_MACROS: [&str; 34] = [
    "println",
    "print",
    "eprintln",
    "eprint",
    "format",
    "vec",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "panic",
    "todo",
    "unimplemented",
    "unreachable",
    "write",
    "writeln",
    "matches",
    "concat",
    "stringify",
    "include_str",
    "include_bytes",
    "include",
    "env",
    "option_env",
    "cfg",
    "compile_error",
    "file",
    "line",
    "column",
    "module_path",
    "dbg",
    "format_args",
];

/// The row of the primitive type `name` names, or `None` when it names none.
fn primitive(name: &str) -> Option<&'static (&'static str, Option<IntType>)> {
    PRIMITIVES.iter().find(|(primitive, _)| *primitive == name)
}

impl IntType {
    /// The integer type `name` names.
    pub(super) fn named(name: &str) -> Option<IntType> {
        primitive(name)?.1
    }
}

/// Whether the prelude gives every file the type, trait, value or function
/// `name`.
pub(super) fn in_prelude(name: &str) -> bool {
    PRELUDE.contains(&name) || primitive(name).is_some()
}

/// Whether the prelude gives every file the macro `name`.
pub(super) fn macro_in_prelude(name: &str) -> bool {
    PRELUDE_MACROS.contains(&name)
}
