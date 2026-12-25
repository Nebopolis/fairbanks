//! What of a person's edit is answered before any worker is asked: a node that
//! says what it said, a node someone compared with its code as both are now,
//! and the code those nodes are tied to.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NodeKey, Unreadable};
use fair_code::{
    CodeFiles, CodeItem, CodeItems, Fingerprint, ItemKey, ItemKind, ReadFile, SourceSlice, Symbol,
};
use fair_lang::SameNode;
use fair_layer::{HandEdit, LayerError, code_of};
use fair_project::{Compared, ProjectAt};
use fair_ties::{CodeRole, TieRole};

use crate::same::is_said;

/// What of the edit between two revisions is answered.
pub(crate) struct Answered<'a> {
    before: ProjectAt<'a>,
    after: ProjectAt<'a>,
    compared: Compared<'a>,
    /// The nodes the edit changed that say nothing else than they did.
    said: BTreeSet<NodeKey>,
}

/// Every item of `file`, at any depth.
fn items_of(file: &ReadFile) -> impl Iterator<Item = &CodeItem> {
    todo!()
}

/// The text of `file` less each of `items`.
fn less<'f>(file: &'f ReadFile, items: impl Iterator<Item = &'f CodeItem>) -> String {
    todo!()
}

/// The items of `file` that have a symbol, each with whether it is test code and its fingerprint each time it is written.
fn named(file: &ReadFile) -> BTreeMap<&Symbol, (bool, Vec<Fingerprint>)> {
    todo!()
}

/// The paths `file` imports each name from, and under no name those it imports whole.
fn imported(
    reading: &CodeFiles,
    file: &ReadFile,
) -> BTreeMap<Option<String>, BTreeSet<Vec<String>>> {
    todo!()
}

/// Whether a name that `was` imports from one place comes from another in `now`, so code that did not change means something else.
fn repoints(reading: &CodeFiles, was: &ReadFile, now: &ReadFile) -> bool {
    todo!()
}

/// Whether `item` only names other code for its own module: a private import, or a private module in a file of its own.
fn only_names(item: &CodeItem) -> bool {
    todo!()
}

impl<'a> Answered<'a> {
    /// What is answered of the edit from `before` to `after`, `nodes` being what it left of what each node it changed said.
    pub(crate) fn of(
        before: ProjectAt<'a>,
        after: ProjectAt<'a>,
        nodes: &[SameNode],
    ) -> Result<Answered<'a>, Unreadable> {
        todo!()
    }

    /// What someone compared, over the revision the edit led to.
    pub(crate) fn compared(&self) -> &Compared<'a> {
        todo!()
    }

    /// Whether what the edit did to `node` asks nothing of its code.
    pub(crate) fn node(&self, node: NodeKey) -> Result<bool, Unreadable> {
        todo!()
    }

    /// Whether `node` is gone, and so is each item it was tied to, but for one that someone compared with another node since.
    fn went(&self, node: NodeKey) -> Result<bool, Unreadable> {
        todo!()
    }

    /// Whether someone compared all that `edit` did to a Rust file: each item it changed, added or took away with every node it is or was tied to, while the edit left the rest of the file's production code as it was and each name it imports where it came from. An untied test that changed asks nothing of the design.
    pub(crate) fn code(&self, edit: &HandEdit<'_>) -> Result<bool, LayerError> {
        todo!()
    }
}
