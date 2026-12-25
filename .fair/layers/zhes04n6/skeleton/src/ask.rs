//! The design tool's reads that join the design with its ties and code: a
//! node's rows, the nodes a code file ties, what a node's code states, how
//! a node is carried, a render beside a code file, and what a change
//! reaches; and the text the tool prints of each.

use std::collections::BTreeSet;
use std::fmt;
use std::num::NonZeroU32;

use fair_base::{NodeKey, Word as _};
use fair_lang::{Design, NodeAt, NodeName, Notes, Query};
use fair_ties::{CodeAt, FileAt, Link, ResolvedRow, TieRows as _};

use crate::{
    Fact, ProjectAnswer, ProjectAt, ProjectError, ProjectQuery, ProjectReach, RowAtLine, TieLine,
    TraceStage, TraceStep,
};

impl ProjectAt<'_> {
    /// The node `key` as a read heads it.
    fn node_at(&self, key: NodeKey) -> NodeAt {
        todo!()
    }

    /// The rows that tie a node to the code `at` names, as the ties resolve
    /// each row.
    pub(crate) fn code_rows(&self, at: &CodeAt) -> Result<Vec<RowAtLine<TieLine>>, ProjectError> {
        todo!()
    }

    /// What the code each of `key`'s code rows names states.
    fn facts_of(&self, key: NodeKey) -> Result<Vec<Fact>, ProjectError> {
        todo!()
    }

    /// The steps of `key`'s trace that the language knows: its intent, the
    /// rules on it, what discharges them, and their marks.
    fn design_steps(&self, key: NodeKey) -> Vec<TraceStep> {
        todo!()
    }

    /// How `key` is carried, step by step: what the language knows, then
    /// its row in the ids table, the rows that tie it, and their code.
    fn trace(&self, key: NodeKey) -> Result<Vec<TraceStep>, ProjectError> {
        todo!()
    }

    /// Answers a read of the design tool.
    ///
    /// # Errors
    /// What it asks for is not there, or a code file a row names does not
    /// read.
    pub(crate) fn ask(&self, query: &ProjectQuery) -> Result<ProjectAnswer, ProjectError> {
        todo!()
    }

    /// What the change from `before` to `after` reaches, with the rows of
    /// this revision that tie it and the code files they name.
    #[must_use]
    pub(crate) fn reach(&self, before: &Design, after: &Design) -> ProjectReach {
        todo!()
    }
}

/// The line of the item `row` names, where it stands and has one.
fn line_of(row: &ResolvedRow<'_>) -> Option<NonZeroU32> {
    todo!()
}

/// `shown`, led by the line of its item as `line N: ` when it has one.
fn lined(line: Option<NonZeroU32>, shown: impl fmt::Display) -> String {
    todo!()
}

/// A trace's stage as its line names it.
fn stage_word(stage: TraceStage) -> &'static str {
    todo!()
}

/// What a row's code states, on one line: its link and what the code states.
impl fmt::Display for Fact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// The text the design tool prints of an answer.
impl fmt::Display for ProjectAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
