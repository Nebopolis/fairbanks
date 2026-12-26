use fair_base::{Has, Is};

use super::NameCase;
use super::items::Signed;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Is)]
#[is(on = ItemKind, has)]
pub(crate) enum Kind {
    /// A function that is neither a test nor a method.
    #[is(built)]
    Function,
    /// A non-test function of an impl or a trait.
    #[is(built)]
    Method,
    /// A function that an attribute such as `#[test]` runs as a test.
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
    /// An enum variant.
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
    /// A macro definition.
    #[is(built)]
    Macro,
    /// A macro call where an item goes.
    #[is(built = "pub(crate)")]
    MacroCall,
    /// An `extern` block.
    #[is(built = "pub(crate)")]
    ExternBlock,
    /// A `use` declaration.
    #[is(built)]
    Use,
    /// Any other item, such as an `extern crate` declaration.
    #[is(built = "pub(crate)")]
    Other,
}

/// What sort of item a [`CodeItem`](super::CodeItem) is.
#[derive(Debug, Clone, Copy, PartialOrd, Ord)]
pub struct ItemKind(pub(crate) Kind);

#[derive(Clone, Copy)]
pub(crate) struct KindMeta {
    keyword: Option<&'static str>,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by unit tests in items.rs")
    )]
    declares: bool,
}

impl ItemKind {
    /// The case that names of this kind follow, or `None` for a kind with no such convention.
    #[must_use]
    pub const fn case(self) -> Option<NameCase> {
        self.facts()
    }

    /// Whether its name is one the file declares.
    #[cfg(test)]
    pub(crate) fn declares(self) -> bool {
        self.facts::<KindMeta>().declares
    }

    pub(crate) fn of_keyword(word: &str) -> Option<ItemKind> {
        (ItemKind::EVERY.iter().copied())
            .find(|kind| kind.facts::<KindMeta>().keyword == Some(word))
    }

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

    /// Whether this is the kind of a test function. Other items in test code do not count.
    #[must_use]
    pub fn is_test(self) -> bool {
        matches!(self.0, Kind::Test)
    }

    pub(crate) fn signs_members(self) -> bool {
        matches!(self.0, Kind::Trait)
    }

    pub(crate) fn is_variant(self) -> bool {
        matches!(self.0, Kind::Variant)
    }
}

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
