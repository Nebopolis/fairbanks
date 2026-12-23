use std::fmt;
use std::str::FromStr;

use fair_base::{Cell, InDeliverable, SavedWord, Unparsed, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum CodeKind {
    Carries,
    Places,
    Tests,
}

/// What a row's code does for its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CodeRole(CodeKind);

impl CodeRole {
    /// The code carries the node.
    pub const CARRIES: CodeRole = CodeRole(CodeKind::Carries);
    /// The code places the node.
    pub const PLACES: CodeRole = CodeRole(CodeKind::Places);
    /// The code tests the node.
    pub const TESTS: CodeRole = CodeRole(CodeKind::Tests);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum RoleKind {
    Code(CodeRole),
    Page,
    Verifies,
    None,
}

/// The role of a tie row: a [`CodeRole`], a page, a verification, or no code.
///
/// The text forms are `carries`, `places`, `tests`, `page`, `verifies` and `none`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, SavedWord)]
pub struct TieRole(RoleKind);

const ROLES: [TieRole; 6] = [
    TieRole::code(CodeRole::CARRIES),
    TieRole::code(CodeRole::PLACES),
    TieRole::code(CodeRole::TESTS),
    TieRole::PAGE,
    TieRole::VERIFIES,
    TieRole::NONE,
];

impl TieRole {
    /// The row ties a node to no code.
    pub const NONE: TieRole = TieRole(RoleKind::None);
    /// The row ties a node to a page heading.
    pub const PAGE: TieRole = TieRole(RoleKind::Page);
    /// The row ties a node to a file that verifies it.
    pub const VERIFIES: TieRole = TieRole(RoleKind::Verifies);
    /// The `carries`, `tests`, and `none` roles.
    pub const TIED: [TieRole; 3] = [
        TieRole(RoleKind::Code(CodeRole::CARRIES)),
        TieRole(RoleKind::Code(CodeRole::TESTS)),
        TieRole(RoleKind::None),
    ];

    /// Returns the role of a row whose code does `role`.
    #[must_use]
    pub const fn code(role: CodeRole) -> TieRole {
        TieRole(RoleKind::Code(role))
    }

    /// Returns whether this is the verifying role.
    #[must_use]
    pub fn verifies(self) -> bool {
        todo!()
    }

    /// Returns whether this is the testing role.
    #[must_use]
    pub fn tests(self) -> bool {
        todo!()
    }

    pub(crate) fn kind(self) -> RoleKind {
        todo!()
    }

    pub(crate) fn inner(self) -> RoleKind {
        todo!()
    }

    pub(crate) fn code_role(self) -> Option<CodeRole> {
        todo!()
    }

    pub(crate) fn is_page(self) -> bool {
        todo!()
    }

    pub(crate) fn holds_node(self) -> bool {
        todo!()
    }

    fn as_str(self) -> &'static str {
        todo!()
    }
}

impl Word for TieRole {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

impl FromStr for TieRole {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<TieRole, Unparsed> {
        todo!()
    }
}

/// The target of a row: a file or a page heading.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A file in a deliverable.
    File(InDeliverable),
    /// A heading of a page.
    Heading(Cell),
}

impl Place {
    /// Parses `raw` as the target of a row in `role`.
    ///
    /// Page roles accept any cell as a heading. All other roles parse a deliverable-relative file path and return `None` if it fails.
    #[must_use]
    pub fn in_role(role: TieRole, raw: &Cell) -> Option<Place> {
        todo!()
    }
}
