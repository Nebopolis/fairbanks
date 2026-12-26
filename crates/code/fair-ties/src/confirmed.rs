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

/// A node's tie to one code item.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TiedItem {
    /// The node.
    pub node: NodeKey,
    /// The file that holds the item.
    pub file: FileAt,
    /// The item as the row writes it.
    pub item: Cell,
}

impl TiedItem {
    /// Returns the item of a `carries`, `places` or `tests` row of a node, or `None` when the row names no item.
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Of {
    Item(TiedItem),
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

/// What each tied item and each node was when someone last compared them.
///
/// Its file is the header `# fair-confirmed 1` and one tab-separated row per line. An empty table is an empty file. Reading fails with [`Unresolved`] on text that is not UTF-8, a wrong header, or a row that is not written exactly as it prints or that repeats an item or node.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmedTable {
    rows: BTreeMap<Of, ShortHash>,
}

impl ConfirmedTable {
    /// Returns the hash recorded for an item.
    #[must_use]
    pub fn get(&self, of: &TiedItem) -> Option<ShortHash> {
        self.rows.get(&Of::Item(of.clone())).copied()
    }

    /// Records the hash of an item as confirmed, replacing any earlier one.
    pub fn record(&mut self, of: TiedItem, hash: ShortHash) {
        self.rows.insert(Of::Item(of), hash);
    }

    /// Returns the hash recorded by [`look`](ConfirmedTable::look).
    #[must_use]
    pub fn looked(&self, node: NodeKey) -> Option<ShortHash> {
        self.rows.get(&Of::Node(node)).copied()
    }

    /// Records that the whole of `node` was compared when it hashed to `seen`.
    pub fn look(&mut self, node: NodeKey, seen: ShortHash) {
        self.rows.insert(Of::Node(node), seen);
    }

    /// Merges `theirs` into this table, where `base` is their common ancestor.
    ///
    /// A record that both sides changed differently is dropped, and its node is in the returned set. The result does not depend on which side is which.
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

    /// Drops item records that no row in `ties` names. Node records stay.
    pub fn retain_tied(&mut self, ties: &impl TieRows) {
        let held: BTreeSet<TiedItem> = ties.rows().filter_map(TiedItem::of).collect();
        self.rows.retain(|of, _| match of {
            Of::Item(of) => held.contains(of),
            Of::Node(_) => true,
        });
    }

    /// Drops node records whose node is not in `nodes`. Item records stay.
    pub fn retain_nodes(&mut self, nodes: &BTreeMap<NodeKey, TiedNode>) {
        self.rows.retain(|of, _| match of {
            Of::Item(_) => true,
            Of::Node(node) => nodes.contains_key(node),
        });
    }
}

fn line_of(of: &Of, hash: ShortHash) -> String {
    match of {
        Of::Item(of) => format!(
            "{}\t{}\t{}\t{}",
            of.node.word(),
            of.file.word(),
            of.item.as_str(),
            hash.word()
        ),
        Of::Node(node) => format!("{}\t{}", node.word(), hash.word()),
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
                    // A row reads only in the exact form it prints in.
                    let (of, hash) = row(text)
                        .filter(|(of, hash)| line_of(of, *hash) == text)
                        .ok_or_else(|| refused(line))?;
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
        let mut lines: Vec<(bool, String)> = (self.rows.iter())
            .map(|(of, hash)| (matches!(of, Of::Node(_)), line_of(of, *hash)))
            .collect();
        // Items print before nodes, each group in text order rather than key or path order.
        lines.sort_unstable();
        let mut text = format!("{HEADER}\n");
        for (_, line) in lines {
            let _ = writeln!(text, "\n{line}");
        }
        out.text(&text);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use fair_base::InDeliverable;
    use fair_form::Whole;

    use super::*;
    use crate::at::CodeAt;
    use crate::role::CodeRole;
    use crate::tie::Recorder;

    type Check = Result<(), &'static str>;

    fn read(text: &str) -> Result<ConfirmedTable, Unresolved> {
        ConfirmedTable::read_bytes(text.as_bytes())
    }

    #[test]
    fn items_print_before_nodes_each_in_text_order() -> Check {
        // As paths `a/b.rs` sorts before `a-c.rs`; as text it sorts after.
        let text = "# fair-confirmed 1\n\naaaaaaa1\tbbbbbbb1:src/a-c.rs\tx\t00000001\n\naaaaaaa1\tbbbbbbb1:src/a/b.rs\tx\t00000002\n\naaaaaaa0\t00000003\n";
        let table = read(text).map_err(|_| "a table")?;
        assert_eq!(Whole::printed(&table).0, text);
        Ok(())
    }

    #[test]
    fn an_empty_table_and_a_bare_header_read_as_nothing() {
        assert_eq!(read(""), Ok(ConfirmedTable::default()));
        assert_eq!(read("# fair-confirmed 1\n"), Ok(ConfirmedTable::default()));
        assert_eq!(Whole::printed(&ConfirmedTable::default()).0, "");
    }

    #[test]
    fn a_line_that_is_not_a_row_as_it_prints_is_refused() {
        let row = "aaaaaaa1\t0000000a";
        let upper = "aaaaaaa1\t0000000A";
        for (body, line) in [
            (upper.to_owned(), 2),
            (format!("{row}\n{row}"), 3),
            (format!("{row}\naaaaaaa1\t0000000b"), 3),
            (format!(" {row}"), 2),
            ("aaaaaaa1".to_owned(), 2),
        ] {
            let refused = NonZeroU32::new(line).map(|line| Unread::Confirmed { line });
            assert_eq!(
                read(&format!("# fair-confirmed 1\n{body}\n")).err(),
                refused.map(Unresolved::new),
                "{body:?}"
            );
        }
        assert!(read("# fair-confirmed 2\n").is_err());
    }

    #[test]
    fn retaining_keeps_only_what_still_has_a_tie_or_a_node() -> Check {
        let node: NodeKey = "aaaaaaa1".parse().map_err(|_| "a key")?;
        let file: FileAt = "bbbbbbb1:src/a.rs".parse().map_err(|_| "a file")?;
        let tie = Tie::code(
            node,
            CodeRole::CARRIES,
            CodeAt {
                file: FileAt {
                    deliverable: file.deliverable,
                    path: InDeliverable::clone(&file.path),
                },
                item: "x".parse().ok(),
            },
            Recorder::Host,
            None,
        );
        let held = TiedItem::of(&tie).ok_or("an item")?;
        let whole = Tie::verifies(
            node,
            CodeAt {
                file,
                item: "x".parse().ok(),
            },
            Recorder::Host,
            None,
        );
        assert_eq!(TiedItem::of(&whole), None);

        let hash: ShortHash = "0000000a".parse().map_err(|_| "a hash")?;
        let mut table = ConfirmedTable::default();
        table.record(held.clone(), hash);
        table.look(node, hash);
        table.retain_nodes(&BTreeMap::new());
        assert_eq!((table.get(&held), table.looked(node)), (Some(hash), None));
        table.retain_tied(&crate::ties::TiesTable::default());
        assert_eq!(table, ConfirmedTable::default());
        Ok(())
    }
}
