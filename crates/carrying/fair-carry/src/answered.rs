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
    file.items().into_iter().flat_map(CodeItems::every)
}

/// The text of `file` less each of `items`.
fn less<'f>(file: &'f ReadFile, items: impl Iterator<Item = &'f CodeItem>) -> String {
    let text = file.text().unwrap_or_default().to_owned();
    items.fold(text, |text, item| text.replacen(item.written(), "", 1))
}

/// The items of `file` that have a symbol, each with whether it is test code and its fingerprint each time it is written.
fn named(file: &ReadFile) -> BTreeMap<&Symbol, (bool, Vec<Fingerprint>)> {
    let mut named: BTreeMap<&Symbol, (bool, Vec<Fingerprint>)> = BTreeMap::new();
    for item in items_of(file) {
        if let Some(symbol) = item.symbol() {
            let (_, written) = named.entry(symbol).or_insert((item.test(), Vec::new()));
            written.push(item.fingerprint());
        }
    }
    named
}

/// The paths `file` imports each name from, and under no name those it imports whole.
fn imported(
    reading: &CodeFiles,
    file: &ReadFile,
) -> BTreeMap<Option<String>, BTreeSet<Vec<String>>> {
    let mut imported: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for import in reading.imports(file.text().unwrap_or_default()) {
        imported.entry(import.name).or_default().insert(import.path);
    }
    imported
}

/// Whether a name that `was` imports from one place comes from another in `now`, so code that did not change means something else.
fn repoints(reading: &CodeFiles, was: &ReadFile, now: &ReadFile) -> bool {
    let now = imported(reading, now);
    imported(reading, was).iter().any(|(name, was)| {
        now.get(name)
            .is_some_and(|now| !was.is_subset(now) && !now.is_subset(was))
    })
}

/// Whether `item` only names other code for its own module: a private import, or a private module in a file of its own.
fn only_names(item: &CodeItem) -> bool {
    !item.is_public()
        && (item.kind() == ItemKind::USE
            || item.kind() == ItemKind::MODULE && item.written().ends_with(';'))
}

impl<'a> Answered<'a> {
    /// What is answered of the edit from `before` to `after`, `nodes` being what it left of what each node it changed said.
    pub(crate) fn of(
        before: ProjectAt<'a>,
        after: ProjectAt<'a>,
        nodes: &[SameNode],
    ) -> Result<Answered<'a>, Unreadable> {
        let compared = after.compared()?;
        let said = (nodes.iter())
            .filter(|node| is_said(node, after.ties()))
            .map(|node| node.key)
            .collect();
        Ok(Answered {
            before,
            after,
            compared,
            said,
        })
    }

    /// What someone compared, over the revision the edit led to.
    pub(crate) fn compared(&self) -> &Compared<'a> {
        &self.compared
    }

    /// Whether what the edit did to `node` asks nothing of its code.
    pub(crate) fn node(&self, node: NodeKey) -> Result<bool, Unreadable> {
        Ok(self.said.contains(&node) || self.compared.settles(node) || self.went(node)?)
    }

    /// Whether `node` is gone, and so is each item it was tied to, but for one that someone compared with another node since.
    fn went(&self, node: NodeKey) -> Result<bool, Unreadable> {
        if self.after.design().node(node).is_some() {
            return Ok(false);
        }
        let ties = self.after.ties_at()?;
        for row in self.before.ties_at()?.of_node(node) {
            let carries = [CodeRole::CARRIES, CodeRole::TESTS].map(TieRole::code);
            let (Some(path), Some(item)) = (row.path(), row.item()) else {
                if row.tie().item().is_none() && carries.contains(&row.tie().role()) {
                    return Ok(false);
                }
                continue;
            };
            let now = self.after.reading().read(path)?;
            let stands = now.is_some_and(|file| file.item(&item.name()).is_some());
            let compared = item.key().is_some_and(|key| {
                (ties.of_item(&key))
                    .filter_map(|row| row.tie().node())
                    .any(|node| self.compared.settles(node))
            });
            if stands && !compared {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether someone compared all that `edit` did to a Rust file: each item it changed, added or took away with every node it is or was tied to, while the edit left the rest of the file's production code as it was and each name it imports where it came from. An untied test that changed asks nothing of the design.
    pub(crate) fn code(&self, edit: &HandEdit<'_>) -> Result<bool, LayerError> {
        let (reading, path) = (self.after.reading(), edit.path());
        let was = if edit.added() {
            code_of(reading, path, "")?
        } else {
            edit.was_code(reading)?
        };
        let (Some(was), Some(now)) = (was, edit.now_code(reading)?) else {
            return Ok(false);
        };
        let (before, after) = (named(&was), named(&now));
        let mut compared = BTreeSet::new();
        for symbol in before.keys().chain(after.keys()).copied() {
            let (had, has) = (before.get(symbol), after.get(symbol));
            if had.map(|(_, written)| written) == has.map(|(_, written)| written) {
                continue;
            }
            let key = ItemKey::new(path.clone(), symbol.clone());
            let ties = if has.is_some() {
                &self.after
            } else {
                &self.before
            };
            let nodes: BTreeSet<NodeKey> = (ties.ties_at()?.of_item(&key))
                .filter_map(|row| row.tie().node())
                .collect();
            if nodes.is_empty() {
                // It shows in what is left of the two files, unless it is a test.
                continue;
            }
            let written_twice = had
                .into_iter()
                .chain(has)
                .any(|(_, written)| written.len() > 1);
            let mut answered = !written_twice;
            for node in nodes {
                answered = answered && (self.compared.settles(node) || self.went(node)?);
            }
            if !answered {
                return Ok(false);
            }
            compared.insert(symbol.clone());
        }
        if compared.is_empty() || repoints(reading, &was, &now) {
            return Ok(false);
        }
        let without = |file: &ReadFile| {
            let taken = (items_of(file)).filter(|item| {
                only_names(item) || item.symbol().is_some_and(|name| compared.contains(name))
            });
            let Some(left) = code_of(reading, path, &less(file, taken))? else {
                return Ok(None);
            };
            // A type's own impl block with nothing in it decides nothing.
            let blocks = left.items().into_iter().flat_map(CodeItems::impls);
            let empty = blocks
                .filter(|(block, of)| of.implements.is_none() && block.members().is_empty())
                .map(|(block, _)| block);
            code_of(reading, path, &less(&left, empty))
        };
        let (Some(was), Some(now)) = (without(&was)?, without(&now)?) else {
            return Ok(false);
        };
        Ok(was.same_slice(&now, SourceSlice::Production))
    }
}
