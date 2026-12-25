//! What a carry over code a carry wrote before may change of it: the items
//! that carry a node its change edited, and nothing else of the crate's
//! public surface or of the tests of other nodes.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NodeKey, PartKey, RepoPath, Word as _};
use fair_code::{CodeItem, CodeItems, ItemKey, ReadFile};
use fair_layer::{Accepting, LayerError, Offered, TaskOver, TaskWhy, Writing};
use fair_ties::{CodeRole, TieRole};

use crate::kinds::Referable;
use crate::krate::{Crate, unshown};

/// The nodes whose code `task` is to carry as their text now reads: those its
/// change added or changed among what its stale units read, and those its
/// stale modules carry that changed since a land showed their code carries
/// them, less those of the second a worker answered `unchanged`, which wait
/// on a person.
///
/// # Errors
/// A file a row names does not read.
pub(crate) fn owes(task: &TaskOver<'_, Crate>) -> Result<BTreeSet<NodeKey>, LayerError> {
    todo!()
}

/// The nodes a carry's change edited, each with the nodes under it, and the
/// nodes the deliverable's rows tie to an item its code holds: a carry over
/// code a carry wrote before changes only the code that carries an edited
/// node or one no item carried before.
pub(crate) struct ChangeScope {
    edited: BTreeSet<NodeKey>,
    tied: BTreeSet<NodeKey>,
}

impl ChangeScope {
    /// The scope of `task`: the nodes it [`owes`]. None for a carry that
    /// writes its units fresh, an audit's consolidation, a carry back or a
    /// finish, whose results any item of the crate may answer.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub(crate) fn of(task: &TaskOver<'_, Crate>) -> Result<Option<ChangeScope>, LayerError> {
        todo!()
    }

    /// Whether code that carries `nodes` is the change's to write: one of
    /// them is edited, lies under an edited node, holds one under it, or no
    /// item carried it before.
    pub(crate) fn holds(&self, task: &TaskOver<'_, Crate>, nodes: &BTreeSet<NodeKey>) -> bool {
        todo!()
    }

    /// Whether the result's form `now` of an item that carries `nodes` is
    /// the change's to judge: the change may write its code, or the result
    /// changes what its callers see of it against `was`, its file's items
    /// before.
    pub(crate) fn judges(
        &self,
        task: &TaskOver<'_, Crate>,
        nodes: &BTreeSet<NodeKey>,
        was: Option<&CodeItems>,
        now: &CodeItem,
    ) -> bool {
        todo!()
    }

    /// Refuses each change the result makes, in a Rust file of the crate
    /// that stood before, to code that carries no edited node: a public
    /// item it removes, adds, makes private or public, or whose signature,
    /// derives or value it changes, and a test of such nodes it changes or
    /// removes. A result's checks run every test, so a statement of such a
    /// node that held before still holds after.
    ///
    /// # Errors
    /// A file a row names, or one the result wrote, does not read.
    pub(crate) fn refuse_unasked(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// Refuses each public item of `path` whose face the result changes, from the items `was` to `now`, and whose nodes lie out of scope.
    fn refuse_surface(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        path: &RepoPath,
        (was, now): (&CodeItems, Option<&CodeItems>),
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// The tests that the deliverable's `tests` rows, with those the result states, tie only to nodes out of scope, by their file and name, each with those nodes.
    fn tests_out_of_scope(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
    ) -> Result<BTreeMap<RepoPath, BTreeMap<String, BTreeSet<NodeKey>>>, LayerError> {
        todo!()
    }
}

/// What a result changes of an item its callers see, from `before` to `after`, in words: none where they see the same, or neither is public.
fn face_change(before: Option<&CodeItem>, after: Option<&CodeItem>) -> Option<String> {
    todo!()
}

/// The items of `items` other code may name, outside tests, by their symbol's words.
fn faced(items: Option<&CodeItems>) -> BTreeMap<String, &CodeItem> {
    todo!()
}

/// The item of `items` whose symbol reads `name`.
fn named<'a>(items: &'a CodeItems, name: &str) -> Option<&'a CodeItem> {
    todo!()
}

/// Refuses the change `change` to code that `verb`s `nodes`, which the change did not edit: `lead` names the item and `path` its file.
fn refuse(
    task: &TaskOver<'_, Crate>,
    (lead, path, verb): (&str, &RepoPath, &str),
    nodes: &BTreeSet<NodeKey>,
    change: &str,
    out: &mut Writing<'_, Accepting>,
) {
    todo!()
}
