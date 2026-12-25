//! The table of what each tied item was when someone last confirmed its tie, kept beside the ties table so its readers read that table as before.

use std::collections::{BTreeMap, BTreeSet};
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
        tie.role().code_role()?;
        Some(TiedItem {
            node: tie.node()?,
            file: tie.file()?.clone(),
            item: tie.item()?.clone(),
        })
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

impl Of {
    fn node(&self) -> NodeKey {
        match self {
            Of::Item(of) => of.node,
            Of::Node(node) => *node,
        }
    }
}

/// The hash of each confirmed item's code, and of what someone saw of each node they compared with its code.
///
/// The text holds one row a line with an empty line between rows, so that a merge of its lines keeps changes of rows that stand apart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmedTable {
    rows: BTreeMap<Of, ShortHash>,
}

impl ConfirmedTable {
    /// The hash confirmed for `of`, if anyone confirmed it.
    #[must_use]
    pub fn get(&self, of: &TiedItem) -> Option<ShortHash> {
        self.rows.get(&Of::Item(of.clone())).copied()
    }

    /// Records `hash` as confirmed for `of`.
    pub fn record(&mut self, of: TiedItem, hash: ShortHash) {
        self.rows.insert(Of::Item(of), hash);
    }

    /// The hash of what someone saw of `node` when they last compared it with its code, if anyone did.
    #[must_use]
    pub fn looked(&self, node: NodeKey) -> Option<ShortHash> {
        self.rows.get(&Of::Node(node)).copied()
    }

    /// Records that someone compared `node` with its code while what they saw hashed to `seen`.
    pub fn look(&mut self, node: NodeKey, seen: ShortHash) {
        self.rows.insert(Of::Node(node), seen);
    }

    /// Merges the rows `theirs` changed since `base` into this table, ours, and gives the nodes of the rows it drops.
    ///
    /// A row that both sides changed apart is dropped: each side confirmed code of its own, and nobody saw what the two give together.
    #[must_use]
    pub fn merged(
        &self,
        base: &ConfirmedTable,
        theirs: &ConfirmedTable,
    ) -> (ConfirmedTable, BTreeSet<NodeKey>) {
        let mut rows = BTreeMap::new();
        let mut dropped = BTreeSet::new();
        for of in self.rows.keys().chain(theirs.rows.keys()) {
            let [was, own, other] = [base, self, theirs].map(|table| table.rows.get(of));
            let kept = if own == other || other == was {
                own
            } else if own == was {
                other
            } else {
                dropped.insert(of.node());
                None
            };
            if let Some(hash) = kept {
                rows.insert(of.clone(), *hash);
            }
        }
        (ConfirmedTable { rows }, dropped)
    }

    /// Drops each row of an item whose tie `ties` no longer holds.
    pub fn retain_tied(&mut self, ties: &impl TieRows) {
        let held: BTreeSet<TiedItem> = ties.rows().filter_map(TiedItem::of).collect();
        self.rows.retain(|of, _| match of {
            Of::Item(of) => held.contains(of),
            Of::Node(_) => true,
        });
    }

    /// Drops what someone saw of each node that is not one of `nodes`.
    pub fn retain_nodes(&mut self, nodes: &BTreeMap<NodeKey, TiedNode>) {
        self.rows.retain(|of, _| match of {
            Of::Item(_) => true,
            Of::Node(node) => nodes.contains_key(node),
        });
    }
}

fn row(line: &str) -> Option<(Of, ShortHash)> {
    let cells: Vec<&str> = line.split('\t').collect();
    let (of, hash) = match cells.as_slice() {
        [node, seen] => (Of::Node(node.parse().ok()?), seen),
        [node, file, item, hash] => {
            let of = TiedItem {
                node: node.parse().ok()?,
                file: file.parse().ok()?,
                item: item.parse().ok()?,
            };
            (Of::Item(of), hash)
        }
        _ => return None,
    };
    Some((of, hash.parse().ok()?))
}

impl Format for ConfirmedTable {
    type Fault = Unresolved;

    fn read(raw: Raw<'_>) -> Result<ConfirmedTable, Unresolved> {
        let mut lines = (raw.text()?.lines().zip(1..))
            .filter(|(line, _)| !line.trim().is_empty())
            .map(|(line, number)| {
                (
                    line,
                    NonZeroU32::saturating_add(NonZeroU32::MIN, number - 1),
                )
            });
        let refused = |line| Unresolved::new(Unread::Confirmed { line });
        let mut rows = BTreeMap::new();
        match lines.next() {
            None => {}
            Some((HEADER, _)) => {
                for (text, line) in lines {
                    let (of, hash) = row(text).ok_or_else(|| refused(line))?;
                    if rows.insert(of, hash).is_some() {
                        return Err(refused(line));
                    }
                }
            }
            Some((_, line)) => return Err(refused(line)),
        }
        Ok(ConfirmedTable { rows })
    }
}

impl Print for ConfirmedTable {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        if self.rows.is_empty() {
            return Ok(());
        }
        let mut text = format!("{HEADER}\n");
        for (of, hash) in &self.rows {
            let _ = match of {
                Of::Item(of) => writeln!(
                    text,
                    "\n{}\t{}\t{}\t{}",
                    of.node.word(),
                    of.file.word(),
                    of.item.as_str(),
                    hash.word()
                ),
                Of::Node(node) => writeln!(text, "\n{}\t{}", node.word(), hash.word()),
            };
        }
        out.text(&text);
        Ok(())
    }
}
