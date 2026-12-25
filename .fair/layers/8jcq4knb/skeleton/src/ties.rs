//! The ties pass, a crate's last layer: it ties the crate's top-level nodes
//! to its items. Reach and naming rules:
//! - Only the crate's nodes an item answers by name participate
//!   ([`Crate::answered`]): top-level nodes whose kind has an answering item
//!   kind and inherent `op` nodes declared directly inside a `record`, `enum`,
//!   or `type` (answering to `Type::op` methods), less those that declare a
//!   deliverable or a check; other nested nodes (such as interface `op`,
//!   `transition`, `case`, `provided`) belong to their enclosing node and are
//!   neither tied nor asked independently.
//! - The linker writes a row automatically only when exactly one untied item
//!   of an answering kind matches the node's last name segment converted to
//!   Rust's case for those kinds, searching the files where the node is placed
//!   (or every module of the crate when placed nowhere).
//! - Any participating node with zero matches (including an inexact item name)
//!   or multiple matches is left untied and asked of a batch worker, unless
//!   the module map places it in a carried crate's file that ties no item
//!   to it, so a carry owes it its item ([`Crate::owes_item`]).
//! - A rule a `deliver.verify` covers is asked with no candidate: the linker
//!   writes no `tests` row in such a crate ([`links_by_test`]).
//! It writes rows of the roles the bodies judge, and its worker states no
//! `tests` row.

use std::collections::BTreeMap;

use fair_base::{Cell, InDeliverable, NodeKey, Tier, Word as _};
use fair_code::{ItemKey, ReadFile};
use fair_layer::{
    Accepting, BriefText, Decides, Deciding, Direction, Layer, LayerError, LayerFacts, Offered,
    Over, PassFacts, Steps, TaskOver, TiesOf, Units, Writing,
};
use fair_ties::{CodeRole, TieRole};

use crate::bodies::{refuse_duplicate_carries, refuse_placed_none};
use crate::krate::{Answer, Crate, CrateOf};
use crate::parts::AnswerName;
use crate::stages::CodeLayer;

/// The nodes one light worker ties in one batch.
const ROOM: usize = 20;

/// What a tie worker's brief says a row is.
const RULES: &str = "A tie says that a design node and an item of code are the same thing at two levels. `carries` says the item declares or carries out the node, so someone changing the node would change this item. State no `tests` row: a test's row is stated by the task that writes the test. One item may carry many nodes, and one node many items, so add every row that holds and no others. A helper a node's item merely calls does not carry the node, and neither does code that only mentions its name. A node no item of this crate carries gets a row of role `none` with no place and a reason, unless the module map placed it in a file: a placed node needs its `carries` row. The row speaks for this crate alone. A record or enum that no item declares, though items hold its parts, gets `none` with the items that hold its parts in its reason. Each file path is relative to the crate's folder (such as `src/lib.rs`, never prefixed with the crate's repository path). In Rust files, qualify associated items with `::` (such as `Type::method`); in non-code files such as Markdown, omit `item` to tie the whole file. Tie only what the code holds now, write no file, and run no check.\n";

/// Newly auto-tied `(node, file)` pairs alongside any still-ambiguous nodes.
pub(crate) type TieRecording = (Vec<(NodeKey, InDeliverable)>, Vec<(NodeKey, Candidates)>);

/// The ties pass of a crate: a pass, a light worker per batch, writing and stating the rows that tie code to nodes.
pub(crate) struct Ties {
    facts: LayerFacts,
}

impl Ties {
    /// The layer `ties`.
    pub(crate) fn new() -> Ties {
        todo!()
    }
}

/// Whether a row of the crate ties `node`: of a role the pass writes.
fn tied(over: &Over<'_>, node: NodeKey) -> Result<bool, LayerError> {
    todo!()
}

/// The items that may answer a node, each with its module.
type Candidates = Vec<(InDeliverable, Cell)>;

/// The items that may answer each of some nodes by name and kind, and the one rule of an answer for certain, which the ties pass and the skeleton's accept tie by alike.
#[derive(Default)]
pub(crate) struct Answers {
    /// Each node added, with the role of its row and the items that may answer it.
    nodes: Vec<(NodeKey, CodeRole, Candidates)>,
    /// How many of the nodes added each item may answer.
    counts: BTreeMap<(InDeliverable, Cell), usize>,
}

impl Answers {
    /// Whether any untied item in `files` matches `answer`.
    fn has_match<'r>(
        over: &Over<'_>,
        krate: &Crate,
        (name, kinds, _): &Answer,
        files: &[(&'r InDeliverable, &'r ReadFile)],
    ) -> Result<bool, LayerError> {
        todo!()
    }

    /// Adds `node`, which `answer` says an item answers by name, with each item of `files`, each a module of `krate` and its read, of the node's name and one of its kinds that no row names yet.
    ///
    /// # Errors
    /// The ties table does not read.
    pub(crate) fn add<'r>(
        &mut self,
        over: &Over<'_>,
        krate: &Crate,
        (node, (name, kinds, role)): (NodeKey, &Answer),
        files: impl IntoIterator<Item = (&'r InDeliverable, &'r ReadFile)>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// Writes the row of each node added to the one item that answers it for certain: its only item, which may answer no other node added. Each other node, with the items that may answer it, is left.
    ///
    /// # Errors
    /// The layer may not write the row's role, or a file the row reads does not read.
    pub(crate) fn tie(
        self,
        rows: &mut TiesOf<'_>,
    ) -> Result<Vec<(NodeKey, Candidates)>, LayerError> {
        todo!()
    }

    /// Like [`Answers::tie`], also returning each `(node, target_file)` pair that was newly tied.
    ///
    /// # Errors
    /// The layer may not write the row's role, or a file the row reads does not read.
    pub(crate) fn tie_recording(self, rows: &mut TiesOf<'_>) -> Result<TieRecording, LayerError> {
        todo!()
    }
}

impl Layer for Ties {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        todo!()
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        todo!()
    }

    /// None: a pass decides in batches.
    fn units(&self, _: &Over<'_>, _: &Crate, _: &mut Units) {
        todo!()
    }

    /// A worker's judgement per batch.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        todo!()
    }

    /// The rules of a row; the batch's own text names its nodes.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        todo!()
    }

    /// Refuses each `carries` row the worker added on a node another package already carries, and each `none` row of a node a row places in the crate.
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    fn decides(&self) -> Option<&dyn Decides<Crate>> {
        todo!()
    }
}

/// Reads each module in `list` that exists in `over`.
fn read_module_files<'r>(
    over: &'r Over<'_>,
    krate: &'r Crate,
    list: &[&'r InDeliverable],
) -> Result<Vec<(&'r InDeliverable, &'r ReadFile)>, LayerError> {
    todo!()
}

impl Decides<Crate> for Ties {
    /// The linker's rows: each node an item answers for certain tied to it; the rest asked of the batches, with the items that may answer each. A `ties_only` crate takes none, since its rows are read as a person states them, and neither does a crate with no code yet.
    fn pass(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        _: &PassFacts<'_>,
        out: &mut Writing<'_, Deciding>,
    ) -> Result<(), LayerError> {
        todo!()
    }

    /// Each of `asked` that no row of the crate ties yet.
    fn unplaced(
        &self,
        over: &Over<'_>,
        _: &Crate,
        asked: &[NodeKey],
    ) -> Result<Vec<NodeKey>, LayerError> {
        todo!()
    }

    /// How many nodes an item answers by name that no row of the crate ties yet and no carry owes an item; none of a `ties_only` crate, which the pass does not ask.
    fn open_count(&self, over: &Over<'_>, krate: &Crate) -> Result<usize, LayerError> {
        todo!()
    }
}
