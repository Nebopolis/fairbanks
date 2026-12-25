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
        match self {
            AskedTies::Among(ties) => ties,
            AskedTies::Alone(ties) => ties,
        }
    }
}

impl<'a> ProjectAt<'a> {
    /// The rows of `node`, resolved, for a question that reads no other row.
    pub(crate) fn ties_of(&self, node: NodeKey) -> Result<AskedTies<'a>, Unreadable> {
        self.ties_where(|tie, _| tie.node() == Some(node))
    }

    /// The rows of the code file `file`, resolved, for a question that reads no other row.
    pub(crate) fn ties_in(&self, file: &FileAt) -> Result<AskedTies<'a>, Unreadable> {
        let asked = self.placed(file);
        self.ties_where(|_, path| path.is_some() && path == asked.as_ref())
    }

    /// Where `file` lies in the tree, while its deliverable is one the design declares.
    fn placed(&self, file: &FileAt) -> Option<RepoPath> {
        let code = (self.code.iter()).find(|code| code.key == file.deliverable)?;
        Some(file.path.under(&code.dir))
    }

    /// The code file each row names, where the row's deliverable is one the design declares.
    pub(crate) fn tied_files(&self) -> impl Iterator<Item = RepoPath> {
        let files = self.ties.rows().filter_map(Tie::file);
        files.filter_map(|file| self.placed(file))
    }

    fn ties_where(
        &self,
        asked: impl Fn(&Tie, Option<&RepoPath>) -> bool,
    ) -> Result<AskedTies<'a>, Unreadable> {
        if let Some(Ok(ties)) = self.ties_at.get() {
            return Ok(AskedTies::Among(ties));
        }
        let some = TiesAt::read_where(self.tied(), asked)?;
        Ok(AskedTies::Alone(Box::new(some)))
    }

    /// The tool's settings.
    #[must_use]
    pub fn settings(&self) -> &'a Settings {
        self.settings
    }

    /// The design.
    #[must_use]
    pub fn design(&self) -> &'a Design {
        self.design
    }

    /// The ties table.
    #[must_use]
    pub fn ties(&self) -> &'a TiesTable {
        self.ties
    }

    /// Counts `tests` ties in the ties table by structured reason.
    #[must_use]
    pub fn test_tie_counts(&self) -> fair_ties::TestTieCounts {
        self.ties.test_tie_counts()
    }

    /// The files of the same revision, which its reading of its code reads.
    #[must_use]
    pub fn files(&self) -> &'a dyn Files {
        self.reading.files()
    }
}

impl ProjectAt<'_> {
    /// A gap for each node with a `tests` row whose reason names a statement the design does not hold, as after a rename. A gap fails no check.
    pub(crate) fn reason_findings(&self) -> Vec<StatedFinding<FindingCites>> {
        let mut named: BTreeMap<NodeKey, BTreeSet<&str>> = BTreeMap::new();
        for tie in self.ties.rows() {
            if let (Some(node), Ok(names)) = (tie.node(), tie.test_statements())
                && !names.is_empty()
            {
                named.entry(node).or_default().extend(names);
            }
        }
        if named.is_empty() {
            return Vec::new();
        }
        let statements = self.design.derived_obligations(&BTreeSet::new());
        let held: BTreeSet<&str> = statements.iter().map(|one| one.id.as_str()).collect();
        (named.into_iter())
            // A node that is gone too is `ties.gone`.
            .filter(|(node, _)| self.design.node(*node).is_some())
            .filter_map(|(node, names)| {
                let missing: Vec<String> = (names.difference(&held))
                    .map(|name| {
                        let case = format!("{name}@");
                        let cases: Vec<&str> = (held.range(case.as_str()..))
                            .take_while(|id| id.starts_with(&case))
                            .copied()
                            .collect();
                        match cases.as_slice() {
                            [] => format!("`{name}`"),
                            [first, ..] => format!(
                                "`{name}`, which it states in {} from `{first}` on",
                                counted(cases.len(), "case"),
                            ),
                        }
                    })
                    .collect();
                if missing.is_empty() {
                    return None;
                }
                let said = format!(
                    "the reasons of its tests name no statement of the design: {}. `design obligations` lists the statements",
                    missing.join("; "),
                );
                let text: FindingWords = fair_base::said!(CitedText::new().text(&said));
                Some(StatedFinding::new(
                    TiesCode::Misnamed.declared(),
                    StatedAt::Node(node),
                    StatedSubject::row(RowKey::of(&node)),
                    text,
                ))
            })
            .collect()
    }

    /// The ties table with a `carries` row of each node `lifted` names, by
    /// the host, against this revision, replacing any fallen `carries` row of
    /// the same member on that node in the same deliverable; none where it is
    /// unchanged.
    ///
    /// # Errors
    /// A file a row names does not read, or a row does not stand.
    pub(crate) fn tie_lifted(&self, lifted: &[LiftTie]) -> Result<Option<TiesTable>, ProjectError> {
        let existing = self.ties_at()?;
        let mut editing = self.editing();
        for tie in lifted {
            let named = NodeName::from(tie.node().clone());
            let node = (self.design.resolve(&named)).map_err(ProjectError::from)?;
            let fallen = |why| {
                ProjectError(ProjectFailed::Untied {
                    node: tie.node().clone(),
                    why,
                })
            };
            let file = FileAt::of(self.code, tie.item().path()).ok_or_else(|| fallen(None))?;
            let deliverable = file.deliverable;
            let row = Tie::code(
                node,
                CodeRole::CARRIES,
                CodeAt {
                    file,
                    item: tie.item().cell(),
                },
                Recorder::Host,
                None,
            );
            editing.tie(row)?.map_err(|why| fallen(Some(why)))?;
            for old in existing.fallen_carries_same_member(node, deliverable, tie.item().symbol()) {
                editing.untie(old);
            }
        }
        Ok(editing.table())
    }
}

impl<'a> ProjectAt<'a> {
    /// A change of the ties table against this revision, as yet of no row: its design, table and code, which it resolves and stamps against, are this one value's. The engine opens one over the project each layer position writes for and hands it in; a reader opens one to read the table as a change would leave it.
    #[must_use]
    pub fn editing(&self) -> fair_ties::TiesEditing<'a> {
        fair_ties::TiesEditing::over(self.tied())
    }

    /// What ties read of this revision: its nodes, its deliverables by what their kinds say ties do with them, those whose places are code files with their folders and those whose places are headings with their pages, and its own table and reading.
    #[must_use]
    pub(crate) fn tied(&self) -> TiedParts<'a> {
        self.tied_over(self.ties)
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
        TiedParts::new(
            table,
            self.reading,
            self.design.tied_nodes(),
            self.code,
            self.pages,
            self.unplaced,
        )
        .with_folders(self.folders)
    }
    /// What a view of the design shows beside each node: the rows that tie it
    /// to code or to no code, each as `tie:` and its link (a page's row left
    /// to the page).
    #[must_use]
    pub fn notes(&self) -> fair_lang::Notes {
        let mut notes = fair_lang::Notes::default();
        for (key, link) in self.ties.design_notes() {
            notes.add_under(key, CitedText::from(&format!("tie: {link}")));
        }
        notes
    }
}
