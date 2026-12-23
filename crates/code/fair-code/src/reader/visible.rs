//! Who may name an item.

use super::CodePath;

/// Who may name an item: anyone, code within a limit it states, or only code near it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Visibility {
    /// Anyone. A variant and a trait's member are as visible as their
    /// container, and a trait impl's member counts as public.
    Public,
    /// Code of its crate: `pub(crate)` or `pub(in crate)`.
    Crate,
    /// Code within a narrower limit the item states: `pub(super)`, `pub(self)` or
    /// `pub(in path)`.
    Restricted(Limit),
    /// Only code near it.
    Private,
}

/// The module a restricted visibility reaches, which Rust allows only among the item's module's ancestors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Limit {
    /// So many steps up from the item's own module: `pub(self)` is 0, `pub(super)` 1, `pub(in super::super)` 2.
    Up(usize),
    /// So many steps under the crate root: `pub(in crate::a)` is 1.
    Below(usize),
}

impl Visibility {
    pub(crate) const PUBLIC: Visibility = Visibility::Public;
    pub(crate) const CRATE: Visibility = Visibility::Crate;
    pub(crate) const PRIVATE: Visibility = Visibility::Private;

    /// Whether anyone may name it.
    pub(crate) fn is_public(self) -> bool {
        match self {
            Visibility::Public => true,
            Visibility::Crate | Visibility::Restricted(_) | Visibility::Private => false,
        }
    }

    /// Whether only code near it may name it.
    pub(crate) fn is_private(self) -> bool {
        match self {
            Visibility::Private => true,
            Visibility::Public | Visibility::Crate | Visibility::Restricted(_) => false,
        }
    }

    /// Whether code of the module `from` may name an item of the module `own` that has this visibility, both modules of one crate by their paths under its root.
    #[must_use]
    pub fn reaches(self, own: &CodePath, from: &CodePath) -> bool {
        let steps = match self {
            Visibility::Public | Visibility::Crate => return true,
            Visibility::Private => own.steps(),
            Visibility::Restricted(Limit::Up(up)) => own.steps().saturating_sub(up),
            Visibility::Restricted(Limit::Below(below)) => below,
        };
        from.starts_with_first(own, steps)
    }
}
