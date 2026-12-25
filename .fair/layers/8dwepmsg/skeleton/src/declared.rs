use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use fair_base::{DesignFile, NodeKey, RepoDir, RepoPath, TiedNode, Unreadable, Word as _};
use fair_code::{CodeFiles, ItemFacts};
use fair_form::Fault;

use crate::at::{CodeDeliverable, FileAt};
use crate::tie::accepted_headers;
use crate::ties::TiesTable;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Unread {
    Marked { lines: Vec<std::num::NonZeroU32> },
    NotText,
    Version { found: Option<String> },
    Confirmed { line: std::num::NonZeroU32 },
}

/// Why a ties file could not be parsed.
///
/// Returned when the file holds conflict markers, is not UTF-8 text, or has a missing or unknown version header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unresolved(Unread);

impl Unresolved {
    pub(crate) fn new(reason: Unread) -> Unresolved {
        todo!()
    }
}

impl From<Fault> for Unresolved {
    fn from(_fault: Fault) -> Unresolved {
        todo!()
    }
}

fair_base::error!(Unresolved(Unread): fair_base::Cited {
    Unread::Marked { lines } => [
        "it holds git's conflict markers at lines ",
        each(lines, ", ", |line| [text(line)]),
        ": keep one side's rows of each block and remove the markers",
    ],
    Unread::NotText => ["it is not UTF-8 text"],
    Unread::Confirmed { line } => [
        "line ",
        text(line),
        " does not read: line 1 is `# fair-confirmed 1` and each later line a node, a file, an item and a hash, each item once, split by tabs",
    ],
    Unread::Version { found: None } => ["line 1 must be ", text(accepted_headers())],
    Unread::Version { found: Some(found) } => [
        "it declares ties version ",
        text(found),
        ", but this crate reads ",
        text(accepted_headers()),
    ],
});

/// The inputs used to resolve one revision's ties table.
#[derive(Clone, Copy)]
pub struct TiedParts<'a> {
    table: &'a TiesTable,
    reading: &'a CodeFiles,
    nodes: &'a BTreeMap<NodeKey, TiedNode>,
    deliverables: &'a [CodeDeliverable],
    pages: &'a BTreeMap<NodeKey, RepoPath>,
    folders: Option<&'a BTreeMap<NodeKey, RepoDir>>,
    unplaced: &'a BTreeSet<NodeKey>,
}

impl fmt::Debug for TiedParts<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl<'a> TiedParts<'a> {
    /// Gathers the inputs for one revision.
    ///
    /// `unplaced` lists deliverables that lack a settled location because of a design error. Rows targeting them still resolve as fallen but emit no [`crate::codes::TiesCode::Gone`] finding. Duplicate deliverable keys keep the first entry's folder.
    #[must_use]
    pub fn new(
        table: &'a TiesTable,
        reading: &'a CodeFiles,
        nodes: &'a BTreeMap<NodeKey, TiedNode>,
        deliverables: &'a [CodeDeliverable],
        pages: &'a BTreeMap<NodeKey, RepoPath>,
        unplaced: &'a BTreeSet<NodeKey>,
    ) -> TiedParts<'a> {
        todo!()
    }

    /// Adds deliverable folders keyed by node.
    ///
    /// For verifying rows, these override `deliverables` and allow targeting a deliverable that has only a folder.
    #[must_use]
    pub fn with_folders(self, folders: &'a BTreeMap<NodeKey, RepoDir>) -> TiedParts<'a> {
        todo!()
    }

    pub(crate) fn table(&self) -> &'a TiesTable {
        todo!()
    }

    pub(crate) fn reading(&self) -> &'a CodeFiles {
        todo!()
    }

    pub(crate) fn nodes(&self) -> &'a BTreeMap<NodeKey, TiedNode> {
        todo!()
    }

    pub(crate) fn deliverables(&self) -> &'a [CodeDeliverable] {
        todo!()
    }

    pub(crate) fn pages(&self) -> &'a BTreeMap<NodeKey, RepoPath> {
        todo!()
    }

    pub(crate) fn folder(&self, key: NodeKey) -> Option<&'a RepoDir> {
        todo!()
    }

    pub(crate) fn lacking(&self, key: NodeKey) -> Fallen {
        todo!()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Absent {
    Node { key: NodeKey },
    Deliverable { key: NodeKey },
    Broken { key: NodeKey },
    File { at: FileAt },
    Item { at: FileAt, item: fair_base::Cell },
    Page { key: NodeKey },
    Unread(Unreadable),
}

/// Why a row's target cannot be resolved: a node, deliverable, file, item, or page is missing, or the code cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fallen {
    why: Absent,
}

impl Fallen {
    pub(crate) fn new(why: Absent) -> Fallen {
        todo!()
    }

    pub(crate) fn is_broken(&self) -> bool {
        todo!()
    }
}

impl fmt::Display for Fallen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

fair_base::typed_text!(Fallen);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CodeFactsKind {
    Gone(Fallen),
    File,
    Item(ItemFacts),
}

/// Facts reported for a row's code at one revision: missing or unreadable, the whole file, or one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeFacts {
    inner: CodeFactsKind,
}

impl CodeFacts {
    pub(crate) fn new(inner: CodeFactsKind) -> CodeFacts {
        todo!()
    }
}

impl fmt::Display for CodeFacts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
