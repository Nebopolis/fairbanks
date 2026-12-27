use fair_base::{Files, NodeKey};
use fair_lang::Design;
use fair_ties::Tie;

use crate::ChangedFiles;

/// What a worker stated of one row: that it holds, or that it no longer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stated {
    /// The row holds.
    Holds,
    /// The row no longer holds.
    Gone,
}

/// One tie row a worker stated with its result, read against its task's deliverable: its node a key the design holds, its file a path within that deliverable's folder, its role one the layer may write; added, or said to no longer hold. Only the engine's face reads one from a worker's cells, and refuses a row it cannot read so, worded for the worker, before the layer sees any. The engine takes each such row after the layer's judgement, unless the layer refuses it ([`crate::Writing::refuse_row`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatedRow {
    tie: Tie,
    stated: Stated,
    /// Its place among the rows its worker stated.
    at: usize,
}

impl StatedRow {
    /// The row `tie` a worker added, the `at`th it stated.
    pub(crate) fn holds(tie: Tie, at: usize) -> StatedRow {
        StatedRow {
            tie,
            stated: Stated::Holds,
            at,
        }
    }

    /// The row `tie` a worker said no longer holds, the `at`th it stated.
    pub(crate) fn gone(tie: Tie, at: usize) -> StatedRow {
        StatedRow {
            tie,
            stated: Stated::Gone,
            at,
        }
    }

    /// Its place among the rows its worker stated.
    pub(crate) fn at(&self) -> usize {
        self.at
    }

    /// Its node, none for code that carries nothing.
    #[must_use]
    pub fn node(&self) -> Option<NodeKey> {
        self.tie.node()
    }

    /// The row as the worker stated it, recorded as the worker's.
    #[must_use]
    pub fn tie(&self) -> &Tie {
        &self.tie
    }

    /// Whether the worker said it no longer holds.
    #[must_use]
    pub fn removes(&self) -> bool {
        self.stated == Stated::Gone
    }
}

/// A task's result as its layer judges it: the files it changed over the task's input, merged over the results accepted since and with each kind's derived files in place, the files of that merged tree and its design, and the rows its worker stated with it. Only the engine's face makes one.
pub struct Offered<'a> {
    files: &'a dyn Files,
    design: &'a Design,
    changed: ChangedFiles<'a>,
    stated: Vec<StatedRow>,
}

impl<'a> Offered<'a> {
    /// The result `changed` over `files`, whose design is `design`, with the worker's rows.
    pub(crate) fn new(
        (files, design): (&'a dyn Files, &'a Design),
        changed: ChangedFiles<'a>,
        stated: Vec<StatedRow>,
    ) -> Offered<'a> {
        Offered {
            files,
            design,
            changed,
            stated,
        }
    }

    /// The files of the merged result.
    #[must_use]
    pub fn files(&self) -> &'a dyn Files {
        self.files
    }

    /// The design of the merged result, which lacks a node its worker took out.
    #[must_use]
    pub fn design(&self) -> &'a Design {
        self.design
    }

    /// What the result changed, each file whole, `None` for a removal.
    #[must_use]
    pub fn changed(&self) -> ChangedFiles<'a> {
        self.changed
    }

    /// The rows the worker stated, those it added and those it said no longer hold, in the order it stated them.
    #[must_use]
    pub fn stated(&self) -> &[StatedRow] {
        &self.stated
    }
}
