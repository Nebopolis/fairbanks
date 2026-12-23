//! What an item is, sealed with the language's facts of each kind. Each
//! reader that moves per kind states its own row on [`item_kind`]'s types.

use fair_base::{Has, Is};

use super::NameCase;
use super::items::Signed;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Is)]
#[is(on = ItemKind, has)]
pub(crate) enum Kind {
    /// A free function.
    #[is(built)]
    Function,
    /// A function of an impl or a trait.
    #[is(built)]
    Method,
    /// A function that runs as a test, ignored or not.
    #[is(built)]
    Test,
    /// A struct.
    #[is(built)]
    Struct,
    /// A union.
    #[is(built)]
    Union,
    /// An enum.
    #[is(built)]
    Enum,
    /// An enum's variant.
    #[is(built = "pub(crate)")]
    Variant,
    /// A trait.
    #[is(built)]
    Trait,
    /// An impl block.
    #[is(built = "pub(crate)")]
    Impl,
    /// A type alias or associated type.
    #[is(built)]
    TypeAlias,
    /// A constant.
    #[is(built)]
    Const,
    /// A static.
    #[is(built)]
    Static,
    /// A module.
    #[is(built)]
    Module,
    /// A macro's definition.
    #[is(built)]
    Macro,
    /// A macro called where an item goes, which goes by the first item in its
    /// input.
    #[is(built = "pub(crate)")]
    MacroCall,
    /// An extern block, which goes by the first item in it.
    #[is(built = "pub(crate)")]
    ExternBlock,
    /// An item that brings in names from elsewhere.
    #[is(built = "pub(crate)")]
    Use,
    /// An extern crate, or a statement the grammar reads where Rust has none.
    #[is(built = "pub(crate)")]
    Other,
}

/// What an item is. A crate that reads items states its own facts of each
/// kind through [`fair_base::Has`] on the kind's type in [`item_kind`].
#[derive(Debug, Clone, Copy, PartialOrd, Ord)]
pub struct ItemKind(pub(crate) Kind);

/// What the language states internally of each kind of item.
#[derive(Clone, Copy)]
pub(crate) struct KindMeta {
    /// The Rust keyword that declares it, if one does.
    keyword: Option<&'static str>,
    /// Whether its name is one the file declares, which
    /// [`super::CodeItems::names`] lists.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by unit tests in items.rs")
    )]
    declares: bool,
}

impl ItemKind {
    /// The case its name is written in, for a kind whose names have one.
    /// A constant can ask it, as [`super::CasedKinds::__fixed`] does via `fair_base::fixed!`.
    #[must_use]
    pub const fn case(self) -> Option<NameCase> {
        self.facts()
    }

    /// Whether its name is one the file declares.
    #[cfg(test)]
    pub(crate) fn declares(self) -> bool {
        self.facts::<KindMeta>().declares
    }

    /// The kind the keyword `word` declares: the first that `word` is the keyword of.
    pub(crate) fn of_keyword(word: &str) -> Option<ItemKind> {
        (ItemKind::EVERY.iter().copied())
            .find(|kind| kind.facts::<KindMeta>().keyword == Some(word))
    }

    /// What a function reads as, by its attributes and place: a test where it runs as one, a method where it is a member; any other kind as itself.
    pub(crate) fn refined(self, test: bool, member: bool) -> ItemKind {
        match self.0 {
            Kind::Function if test => ItemKind::TEST,
            Kind::Function if member => ItemKind::METHOD,
            Kind::Function
            | Kind::Method
            | Kind::Test
            | Kind::Struct
            | Kind::Union
            | Kind::Enum
            | Kind::Variant
            | Kind::Trait
            | Kind::Impl
            | Kind::TypeAlias
            | Kind::Const
            | Kind::Static
            | Kind::Module
            | Kind::Macro
            | Kind::MacroCall
            | Kind::ExternBlock
            | Kind::Use
            | Kind::Other => self,
        }
    }

    /// Whether it runs as a test.
    #[must_use]
    pub fn is_test(self) -> bool {
        matches!(self.0, Kind::Test)
    }

    /// Whether its signature holds its members' signatures: a trait's.
    pub(crate) fn signs_members(self) -> bool {
        matches!(self.0, Kind::Trait)
    }

    /// Whether it is an enum's variant.
    pub(crate) fn is_variant(self) -> bool {
        matches!(self.0, Kind::Variant)
    }
}

/// One row per kind of item, each column a fact of [`KindMeta`], then
/// the case its names are written in and whether a skeleton compares its
/// signature.
macro_rules! item_facts {
    (@case -) => { None };
    (@case $case:ident) => { Some(NameCase::$case) };
    ($($kind:ident: $keyword:expr, $declares:literal, $case:tt, $signed:literal;)*) => {
        impl ItemKind {
            const EVERY: &'static [ItemKind] = &[$(ItemKind(Kind::$kind)),*];
        }

        $(
            impl Has<KindMeta> for item_kind::$kind {
                const FACTS: KindMeta = KindMeta {
                    keyword: $keyword,
                    declares: $declares,
                };
            }

            impl Has<Option<NameCase>> for item_kind::$kind {
                const FACTS: Option<NameCase> = item_facts!(@case $case);
            }

            impl Has<Signed> for item_kind::$kind {
                const FACTS: Signed = Signed($signed);
            }
        )*
    };
}

item_facts! {
    Function: Some("fn"), true, Snake, true;
    Method: Some("fn"), true, Snake, true;
    Test: Some("fn"), true, Snake, true;
    Struct: Some("struct"), true, Pascal, true;
    Union: Some("union"), true, Pascal, true;
    Enum: Some("enum"), true, Pascal, true;
    Variant: None, false, Pascal, false;
    Trait: Some("trait"), true, Pascal, true;
    Impl: Some("impl"), false, -, false;
    TypeAlias: Some("type"), true, Pascal, true;
    Const: Some("const"), true, Upper, true;
    Static: Some("static"), true, Upper, true;
    Module: Some("mod"), true, Snake, false;
    Macro: Some("macro_rules"), true, Snake, false;
    MacroCall: None, true, -, false;
    ExternBlock: None, true, -, false;
    Use: None, false, -, false;
    Other: None, false, -, false;
}
