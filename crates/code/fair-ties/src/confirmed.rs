//! The table of what each tied item was when someone last confirmed its tie, kept beside the ties table so its readers read that table as before.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::num::NonZeroU32;

use fair_base::{Cell, NodeKey, ShortHash, Word as _};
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

/// The hash of each confirmed item's code.
///
/// The text holds one row a line with an empty line between rows, so that git merges changes of different rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmedTable {
    rows: BTreeMap<TiedItem, ShortHash>,
}

impl ConfirmedTable {
    /// The hash confirmed for `of`, if anyone confirmed it.
    #[must_use]
    pub fn get(&self, of: &TiedItem) -> Option<ShortHash> {
        self.rows.get(of).copied()
    }

    /// Records `hash` as confirmed for `of`.
    pub fn record(&mut self, of: TiedItem, hash: ShortHash) {
        self.rows.insert(of, hash);
    }

    /// Drops each row whose tie `ties` no longer holds.
    pub fn retain_tied(&mut self, ties: &impl TieRows) {
        let held: std::collections::BTreeSet<TiedItem> =
            ties.rows().filter_map(TiedItem::of).collect();
        self.rows.retain(|of, _| held.contains(of));
    }
}

fn row(line: &str) -> Option<(TiedItem, ShortHash)> {
    let mut cells = line.split('\t');
    let of = TiedItem {
        node: cells.next()?.parse().ok()?,
        file: cells.next()?.parse().ok()?,
        item: cells.next()?.parse().ok()?,
    };
    let hash = cells.next()?.parse().ok()?;
    cells.next().is_none().then_some((of, hash))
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
            let _ = writeln!(
                text,
                "\n{}\t{}\t{}\t{}",
                of.node.word(),
                of.file.word(),
                of.item.as_str(),
                hash.word()
            );
        }
        out.text(&text);
        Ok(())
    }
}
