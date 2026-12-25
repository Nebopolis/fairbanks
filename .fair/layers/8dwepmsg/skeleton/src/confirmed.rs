//! The table of what each tied item was when someone last confirmed its tie, kept beside the ties table so its readers read that table as before.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::num::NonZeroU32;

use fair_base::{Cell, NodeKey, ShortHash, TiedNode, Word as _};
use fair_form::{Format, Print, Printer, Raw};

use crate::at::FileAt;
use crate::declared::{Unread, Unresolved};
use crate::tie::{Tie, TieRows};

const HEADER: &str = "# fair-confirmed 1";

/// What a confirmation is of: a node's tie to one item of a file, whatever the roles of its rows.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TiedItem {
    /// The node.
    pub node: NodeKey,
    /// The file.
    pub file: FileAt,
    /// The item.
    pub item: Cell,
}

impl TiedItem {
    /// The item `tie` ties its node to, or none for a row that is no code row of a node to an item.
    #[must_use]
    pub fn of(tie: &Tie) -> Option<TiedItem> {
        todo!()
    }
}

/// What a row of the table is of.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Of {
    /// A tied item, whose code the row's hash is of.
    Item(TiedItem),
    /// A node someone compared with its code, whose hash is of all they saw.
    Node(NodeKey),
}

/// The hash of each confirmed item's code, and of what someone saw of each node they compared with its code.
///
/// The text holds one row a line with an empty line between rows, so that git merges changes of different rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmedTable {
    rows: BTreeMap<Of, ShortHash>,
}

impl ConfirmedTable {
    /// The hash confirmed for `of`, if anyone confirmed it.
    #[must_use]
    pub fn get(&self, of: &TiedItem) -> Option<ShortHash> {
        todo!()
    }

    /// Records `hash` as confirmed for `of`.
    pub fn record(&mut self, of: TiedItem, hash: ShortHash) {
        todo!()
    }

    /// The hash of what someone saw of `node` when they last compared it with its code, if anyone did.
    #[must_use]
    pub fn looked(&self, node: NodeKey) -> Option<ShortHash> {
        todo!()
    }

    /// Records that someone compared `node` with its code while what they saw hashed to `seen`.
    pub fn look(&mut self, node: NodeKey, seen: ShortHash) {
        todo!()
    }

    /// Drops each row of an item whose tie `ties` no longer holds.
    pub fn retain_tied(&mut self, ties: &impl TieRows) {
        todo!()
    }

    /// Drops what someone saw of each node that is not one of `nodes`.
    pub fn retain_nodes(&mut self, nodes: &BTreeMap<NodeKey, TiedNode>) {
        todo!()
    }
}

fn row(line: &str) -> Option<(Of, ShortHash)> {
    todo!()
}

impl Format for ConfirmedTable {
    type Fault = Unresolved;

    fn read(raw: Raw<'_>) -> Result<ConfirmedTable, Unresolved> {
        todo!()
    }
}

impl Print for ConfirmedTable {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        todo!()
    }
}
