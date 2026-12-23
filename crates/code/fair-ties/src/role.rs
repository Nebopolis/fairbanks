use std::fmt;
use std::str::FromStr;

use fair_base::{Cell, InDeliverable, SavedWord, Unparsed, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CodeKind {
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
        self.0 == RoleKind::Verifies
    }

    /// Returns whether this is the testing role.
    #[must_use]
    pub fn tests(self) -> bool {
        self.0 == RoleKind::Code(CodeRole::TESTS)
    }

    pub(crate) fn kind(self) -> RoleKind {
        self.0
    }

    pub(crate) fn code_role(self) -> Option<CodeRole> {
        match self.0 {
            RoleKind::Code(role) => Some(role),
            RoleKind::Page | RoleKind::Verifies | RoleKind::None => None,
        }
    }

    pub(crate) fn is_page(self) -> bool {
        self.0 == RoleKind::Page
    }

    pub(crate) fn holds_node(self) -> bool {
        self == TieRole::code(CodeRole::CARRIES) || self == TieRole::code(CodeRole::PLACES)
    }

    fn as_str(self) -> &'static str {
        match self.0 {
            RoleKind::Code(CodeRole(CodeKind::Carries)) => "carries",
            RoleKind::Code(CodeRole(CodeKind::Places)) => "places",
            RoleKind::Code(CodeRole(CodeKind::Tests)) => "tests",
            RoleKind::Page => "page",
            RoleKind::Verifies => "verifies",
            RoleKind::None => "none",
        }
    }
}

impl Word for TieRole {
    fn word(&self) -> impl fmt::Display + '_ {
        self.as_str()
    }
}

impl FromStr for TieRole {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<TieRole, Unparsed> {
        ROLES
            .into_iter()
            .find(|role| role.as_str() == text)
            .ok_or_else(|| Unparsed::new("role", text))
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
        if role.is_page() {
            return Some(Place::Heading(raw.clone()));
        }
        raw.as_str().parse().ok().map(Place::File)
    }
}
