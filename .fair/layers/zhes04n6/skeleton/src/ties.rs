//! The join as its readers see it: the design, settings, code deliverables,
//! ties table and files of one revision, each read through an accessor, and
//! the ties table as the join reads it, a node's rows, whether a rule's
//! evidence stands, and what a view shows of a row. A row's resolution to
//! its code is fair-ties's, through [`fair_ties::TiesAt`].

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;

use fair_ties::codes::TiesCode;
use fair_ties::{
    CodeAt, CodeRole, FileAt, Recorder, Tie, TieRows as _, TiedParts, TiesAt, TiesTable,
};

use crate::confirming::counted;
use crate::{ProjectAt, ProjectError, ProjectFailed, Settings};
use fair_base::{
    CitedText, Files, NodeKey, RepoPath, RowKey, StatedAt, StatedFinding, StatedSubject, Unreadable,
};
use fair_lang::{Design, FindingCites, FindingWords, NodeName};
use fair_lift::LiftTie;

/// The rows of the ties table a question is about, resolved: among every row where the revision resolved them all already, else alone.
pub(crate) enum AskedTies<'a> {
    Among(&'a TiesAt),
    Alone(Box<TiesAt>),
}

impl Deref for AskedTies<'_> {
    type Target = TiesAt;

    fn deref(&self) -> &TiesAt {
        todo!()
    }
}

impl<'a> ProjectAt<'a> {
    /// The rows of `node`, resolved, for a question that reads no other row.
    pub(crate) fn ties_of(&self, node: NodeKey) -> Result<AskedTies<'a>, Unreadable> {
        todo!()
    }

    /// The rows of the code file `file`, resolved, for a question that reads no other row.
    pub(crate) fn ties_in(&self, file: &FileAt) -> Result<AskedTies<'a>, Unreadable> {
        todo!()
    }

    /// Where `file` lies in the tree, while its deliverable is one the design declares.
    fn placed(&self, file: &FileAt) -> Option<RepoPath> {
        todo!()
    }

    /// The code file each row names, where the row's deliverable is one the design declares.
    pub(crate) fn tied_files(&self) -> impl Iterator<Item = RepoPath> {
        todo!()
    }

    fn ties_where(
        &self,
        asked: impl Fn(&Tie, Option<&RepoPath>) -> bool,
    ) -> Result<AskedTies<'a>, Unreadable> {
        todo!()
    }

    /// The tool's settings.
    #[must_use]
    pub fn settings(&self) -> &'a Settings {
        todo!()
    }

    /// The design.
    #[must_use]
    pub fn design(&self) -> &'a Design {
        todo!()
    }

    /// The ties table.
    #[must_use]
    pub fn ties(&self) -> &'a TiesTable {
        todo!()
    }

    /// Counts `tests` ties in the ties table by structured reason.
    #[must_use]
    pub fn test_tie_counts(&self) -> fair_ties::TestTieCounts {
        todo!()
    }

    /// The files of the same revision, which its reading of its code reads.
    #[must_use]
    pub fn files(&self) -> &'a dyn Files {
        todo!()
    }
}

impl ProjectAt<'_> {
    /// A gap for each node with a `tests` row whose reason names a statement the design does not hold, as after a rename. A gap fails no check.
    pub(crate) fn reason_findings(&self) -> Vec<StatedFinding<FindingCites>> {
        todo!()
    }

    /// The ties table with a `carries` row of each node `lifted` names, by
    /// the host, against this revision, replacing any fallen `carries` row of
    /// the same member on that node in the same deliverable; none where it is
    /// unchanged.
    ///
    /// # Errors
    /// A file a row names does not read, or a row does not stand.
    pub(crate) fn tie_lifted(&self, lifted: &[LiftTie]) -> Result<Option<TiesTable>, ProjectError> {
        todo!()
    }
}

impl<'a> ProjectAt<'a> {
    /// A change of the ties table against this revision, as yet of no row: its design, table and code, which it resolves and stamps against, are this one value's. The engine opens one over the project each layer position writes for and hands it in; a reader opens one to read the table as a change would leave it.
    #[must_use]
    pub fn editing(&self) -> fair_ties::TiesEditing<'a> {
        todo!()
    }

    /// What ties read of this revision: its nodes, its deliverables by what their kinds say ties do with them, those whose places are code files with their folders and those whose places are headings with their pages, and its own table and reading.
    #[must_use]
    pub(crate) fn tied(&self) -> TiedParts<'a> {
        todo!()
    }

    /// [`ProjectAt::tied`] with `table` in place of the revision's own.
    #[expect(
        clippy::disallowed_methods,
        reason = "the revision is the owner of its parts"
    )]
    pub(crate) fn tied_over<'t>(&self, table: &'t TiesTable) -> TiedParts<'t>
    where
        'a: 't,
    {
        todo!()
    }
    /// What a view of the design shows beside each node: the rows that tie it
    /// to code or to no code, each as `tie:` and its link (a page's row left
    /// to the page).
    #[must_use]
    pub fn notes(&self) -> fair_lang::Notes {
        todo!()
    }
}
