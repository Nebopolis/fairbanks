//! What a code item states: a Rust item's signature, its fields or variants
//! as serde and a command line spell them, and a constant's value; a protobuf
//! message's or enum's members; the name and line of an item of another
//! language, and the pointer of a JSON value.

use std::fmt;

use super::CodeItem;

/// What a source item states beside its signature, which its file's
/// reading keeps: its variants or fields, and a constant's value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Stated {
    pub(crate) members: Vec<CodeMember>,
    pub(crate) value: Option<CodeConst>,
}

/// What a code item states. `Display` writes it on one line: a Rust item's
/// signature, `; members` with each variant or field and what it states
/// beside its name, and `; value` with a constant's value; a protobuf
/// message's or enum's word and its fields or values; `item` with the name
/// and line of an item of another language; `value at` and a JSON pointer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ItemFacts(pub(crate) Facts);

/// What a code item states, by the language it is written in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Facts {
    /// A Rust item: its signature, its variants or fields as serde and clap
    /// spell them, and a constant's value.
    Rust {
        /// Its signature, as [`CodeItem::signature`] gives it.
        signature: String,
        /// Its variants or fields.
        members: Vec<CodeMember>,
        /// A constant's value, where the reader works it out.
        value: Option<CodeConst>,
    },
    /// A protobuf message or enum and its fields or values.
    Proto {
        /// Whether it is a message or an enum.
        kind: ProtoKind,
        /// Its fields or values.
        members: Vec<String>,
    },
    /// A source item of a language whose files are read for names alone.
    Named {
        /// Its name within its file.
        name: Box<str>,
        /// The line its name is on.
        line: std::num::NonZeroU32,
    },
    /// A JSON value, by its pointer, which is empty for the whole document.
    Value {
        /// Its JSON pointer.
        pointer: Box<str>,
    },
}

/// What a protobuf item is. `Display` writes the word that declares it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ProtoKind {
    /// A message.
    Message,
    /// An enum.
    Enum,
}

/// A member of a Rust type, a field or a variant: its name in the code, and
/// the names serde and a command line read it by.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct CodeMember {
    /// Its name as the code writes it.
    pub(crate) name: String,
    /// The name serde writes it as, when its type derives or configures
    /// serde and does not skip it, by serde's own rule of each case.
    pub(crate) serde: Option<String>,
    /// The word a command line reads it by: when its type derives clap, a
    /// field's long flag without its dashes or a subcommand's name, by
    /// clap's own rule of the default case; for an enum that does not, the
    /// first text a `match` on a text maps to the variant.
    pub(crate) cli: Option<String>,
    /// Whether it is a field or a variant.
    pub(crate) kind: MemberKind,
}

/// Whether a member is a field, with what only a field states, or a variant.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum MemberKind {
    /// A field of a struct or of a variant.
    Field(CodeField),
    /// A variant of an enum.
    Variant,
}

/// What a field states beside its names: its default and its type.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct CodeField {
    /// Its default value: clap's, else what the function serde's `default`
    /// names gives, else what the struct's `Default` impl gives it, where
    /// the reader works the value out.
    pub(crate) default: Option<CodeConst>,
    /// Its type as written, whitespace dropped.
    pub(crate) ty: String,
    /// Whether serde flattens it, so its keys are its struct's own.
    pub(crate) flatten: bool,
}

/// A constant's value as the code states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeConst {
    /// An integer.
    Int(i128),
    /// A number written with a point or an exponent, as written.
    Ratio(fair_base::Decimal),
    /// A duration, in milliseconds.
    Millis(i128),
    /// A truth value.
    Bool(bool),
    /// A text, its escapes read. A character is a text of one.
    Text(String),
    /// Texts in the code's order.
    Texts(Vec<String>),
}

/// The longest text, in characters, that `clip` shows whole.
const CLIP_WHOLE: usize = 300;
/// How many characters of a long text `clip` keeps at each end.
const CLIP_ENDS: usize = 120;

/// A text quoted, or for a long one its head and tail with the elided length
/// between.
fn clip(text: &str) -> String {
    todo!()
}

impl CodeItem {
    /// The name serde writes its member `member`, a variant or a field, as, from the member's own
    /// `rename` or its holder's `rename_all`; none where the holder has no serde form, serde skips
    /// the member, or it has no such member.
    #[must_use]
    pub fn serde_name(&self, member: &str) -> Option<&str> {
        todo!()
    }

    /// What it states: its signature, with what its reading kept beside it.
    pub(crate) fn facts(&self) -> ItemFacts {
        todo!()
    }
}

impl fmt::Display for ItemFacts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// A member's name, then in parentheses what it states beside it: its serde
/// name and its command line's word where they differ from it, and a
/// field's type, default and whether serde flattens it.
impl fmt::Display for CodeMember {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl CodeConst {
    /// The value as `Display` shows it, with each long text clipped to its
    /// ends.
    fn brief(&self) -> String {
        todo!()
    }
}

impl fmt::Display for CodeConst {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl fmt::Display for ProtoKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
