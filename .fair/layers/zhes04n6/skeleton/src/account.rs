//! What a rework of a design did to its ties: each code item another node holds since, and each that no row holds.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, NodeKey, Unreadable};
use fair_lang::{Design, SameNode, Sameness};
use fair_ties::{FileAt, Tie, TieRows as _, TiedItem, TiesTable};
use serde::Serialize;

use crate::said::SameSaid;
use crate::{Compared, ProjectAt};

/// A design before a change, with its ties table.
pub(crate) struct Before {
    pub(crate) design: Design,
    pub(crate) ties: TiesTable,
}

/// The code items a change moved to other nodes and those it lost, each as `same` prints it.
#[derive(Default, Serialize)]
pub(crate) struct ItemsMoved {
    pub(crate) moved: Vec<String>,
    pub(crate) lost: Vec<String>,
}

type Item = (FileAt, Cell);

/// The nodes of `design` that carry or test each item of `ties`.
fn holders(design: &Design, ties: &TiesTable) -> BTreeMap<Item, BTreeSet<NodeKey>> {
    todo!()
}

/// The item `tie` says no node carries, if it says that.
fn untied(tie: &Tie) -> Option<Item> {
    todo!()
}

/// What the change left of what `node` said, as `same` prints it, with whether someone compared it since, or no code is tied to a new one.
fn node_said(node: &SameNode, compared: &Compared<'_>) -> String {
    todo!()
}

impl ProjectAt<'_> {
    /// What the change from `before` to this revision did to the item of each row that ties code to a node: moved, where a node that held it does so no more and another does, or lost, where it still stands and no row holds it.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub(crate) fn items_moved(&self, before: &Before) -> Result<ItemsMoved, Unreadable> {
        todo!()
    }

    /// Whether the code holds `item` in `file`.
    fn holds_item(&self, file: &FileAt, item: &Cell) -> Result<bool, Unreadable> {
        todo!()
    }

    /// What the change from `before` to this revision did to `nodes`, each it reached, and to the code tied to them.
    pub(crate) fn same_said(
        &self,
        nodes: &[SameNode],
        before: &Before,
    ) -> Result<SameSaid, Unreadable> {
        todo!()
    }
}
