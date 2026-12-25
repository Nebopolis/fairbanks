//! The join as its readers see it: the design, settings, code deliverables,
//! ties table and files of one revision, each read through an accessor, and
//! the ties table as the join reads it, a node's rows, whether a rule's
//! evidence stands, and what a view shows of a row. A row's resolution to
//! its code is fair-ties's, through [`fair_ties::TiesAt`].

use fair_ties::{CodeAt, CodeRole, FileAt, Recorder, Tie, TiedParts, TiesTable};

use crate::{ProjectAt, ProjectError, ProjectFailed, Settings};
use fair_base::{CitedText, Files};
use fair_lang::{Design, NodeName};
use fair_lift::LiftTie;

impl<'a> ProjectAt<'a> {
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
