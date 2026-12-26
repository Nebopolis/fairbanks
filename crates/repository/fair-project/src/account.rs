//! What a rework of a design did to its ties: each code item another node holds since, and each that no row holds.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, FileOf, FilesAs as _, NodeKey, RepoPath, Unreadable};
use fair_lang::{Design, SameNode, Sameness};
use fair_ties::{FileAt, Tie, TieRows as _, TiedItem, TiesTable};
use serde::Serialize;

use crate::said::SameSaid;
use crate::surface::SourceText;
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
    let mut holders: BTreeMap<Item, BTreeSet<NodeKey>> = BTreeMap::new();
    let items = ties.rows().filter_map(TiedItem::of);
    for of in items.filter(|of| design.node(of.node).is_some()) {
        holders
            .entry((of.file, of.item))
            .or_default()
            .insert(of.node);
    }
    holders
}

/// The item `tie` says no node carries, if it says that.
fn untied(tie: &Tie) -> Option<Item> {
    tie.node().is_none().then_some(())?;
    Some((tie.file()?.clone(), tie.item()?.clone()))
}

/// What the change left of what `node` said, as `same` prints it, with whether someone compared it since, or no code is tied to a new one.
fn node_said(node: &SameNode, compared: &Compared<'_>) -> String {
    let name = node.name.cited();
    match node.is {
        Sameness::Look(_) if compared.settles(node.key) => {
            format!("compared {name}: someone compared it with its code as both stand")
        }
        Sameness::New if !node.is_helper && !compared.has_code(node.key) => {
            format!("{node}: no code is tied to it")
        }
        _ => node.to_string(),
    }
}

impl ProjectAt<'_> {
    /// Each code item that a node carried or tested in `before` and that no row of this revision holds, though it still stands, in the words `same` lists it.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub fn untied_since(&self, before: &ProjectAt<'_>) -> Result<Vec<String>, Unreadable> {
        let before = Before {
            design: before.design().clone(),
            ties: before.ties().clone(),
        };
        Ok(self.items_moved(&before)?.lost)
    }

    /// The lines of the design's files that are neither blank nor a comment: how much it takes to say what it says.
    ///
    /// # Errors
    /// A design file does not read.
    pub fn stated_lines(&self) -> Result<usize, Unreadable> {
        let files: BTreeSet<RepoPath> = (self.design().parts().iter())
            .map(|part| RepoPath::from(&part.file))
            .collect();
        let mut lines = 0;
        for file in files {
            if let FileOf::Read(SourceText(text)) = self.files().read_as(&file)? {
                lines += (text.lines().map(str::trim))
                    .filter(|line| !line.is_empty() && !line.starts_with('#'))
                    .count();
            }
        }
        Ok(lines)
    }

    /// What the change from `before` to this revision did to the item of each row that ties code to a node: moved, where a node that held it does so no more and another does, or lost, where it still stands and no row holds it.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub(crate) fn items_moved(&self, before: &Before) -> Result<ItemsMoved, Unreadable> {
        let now = holders(self.design(), self.ties());
        let answered: BTreeSet<Item> = self.ties().rows().filter_map(untied).collect();
        let shown = |design: &Design, nodes: Vec<&NodeKey>| {
            let names: Vec<String> = (nodes.into_iter())
                .map(|node| design.shown(*node).to_string())
                .collect();
            names.join(", ")
        };
        let mut items = ItemsMoved::default();
        for (item, was) in holders(&before.design, &before.ties) {
            let held = now.get(&item);
            let off: Vec<&NodeKey> = (was.iter())
                .filter(|node| held.is_none_or(|held| !held.contains(node)))
                .collect();
            if off.is_empty() {
                continue;
            }
            let (file, name) = &item;
            let off = shown(&before.design, off);
            let line = format!("{} {}: off {off}", self.shown_file(file), name.as_str());
            match held {
                Some(held) => {
                    let onto: Vec<&NodeKey> = held.difference(&was).collect();
                    let to = if onto.is_empty() {
                        format!("still on {}", shown(self.design(), held.iter().collect()))
                    } else {
                        format!("onto {}", shown(self.design(), onto))
                    };
                    items.moved.push(format!("moved {line}, {to}"));
                }
                None if answered.contains(&item) || !self.holds_item(file, name)? => {}
                None => items
                    .lost
                    .push(format!("lost {line}, and no row ties it now")),
            }
        }
        Ok(items)
    }

    /// Whether the code holds `item` in `file`.
    fn holds_item(&self, file: &FileAt, item: &Cell) -> Result<bool, Unreadable> {
        let Some(path) = self.file_path(file) else {
            return Ok(false);
        };
        let read = self.reading().read(&path)?;
        Ok(read.is_some_and(|read| read.find(item).is_some()))
    }

    /// What the change from `before` to this revision did to `nodes`, each it reached, and to the code tied to them.
    pub(crate) fn same_said(
        &self,
        nodes: &[SameNode],
        before: &Before,
    ) -> Result<SameSaid, Unreadable> {
        let compared = self.compared()?;
        Ok(SameSaid::of(
            nodes,
            |node| node_said(node, &compared),
            |node| compared.settles(node.key),
            self.items_moved(before)?,
        ))
    }
}
