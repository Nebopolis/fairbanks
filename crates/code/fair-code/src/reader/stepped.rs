//! The files whose items a row names by the steps of their names: a
//! protobuf file's messages and enums, and a Python, Java, Kotlin, C++ or
//! TypeScript file's items. An item is its name's steps, its line and its
//! token hash, and a proto item states its kind and members besides. Items
//! sharing a name are one item, with the first's line and all their tokens.

use std::collections::HashMap;
use std::num::NonZeroU32;

use fair_base::ShortHash;

use super::ProtoKind;

/// A file's named items in source order, and the hash of the whole file.
pub(super) struct NamedFile {
    items: Vec<NamedItem>,
    /// What its names write between steps.
    separator: &'static str,
    /// The hash of the whole file: of a proto file's items' tokens, of an outline file's bytes.
    pub(super) whole: ShortHash,
}

/// One named item.
pub(super) struct NamedItem {
    /// What names and places it.
    pub(super) naming: Naming,
    /// The hash of its tokens, comments left out, so a comment or a
    /// reformat leaves it as it was.
    pub(super) hash: ShortHash,
}

/// What a reader finds of an item before its tokens are hashed.
pub(super) struct Naming {
    /// Its name, step by step.
    pub(super) steps: Box<[Box<str>]>,
    /// The line its own name is on, counted from one.
    pub(super) line: NonZeroU32,
    /// What it states beyond its name and line.
    pub(super) declares: Option<Declares>,
}

/// What a proto message or enum states.
#[derive(Clone)]
pub(super) struct Declares {
    /// Whether it is a message or an enum.
    pub(super) kind: ProtoKind,
    /// A message's field names, a oneof's among them, or an enum's value names.
    pub(super) members: Vec<String>,
}

/// An item as a reader found it, before items of one name are merged.
pub(super) struct Found<'s> {
    pub(super) naming: Naming,
    pub(super) tokens: Vec<&'s str>,
}

impl NamedFile {
    /// The file of the items `found`, merged by name, whose names write
    /// `separator` between steps, and whose whole is hashed to `whole`.
    pub(super) fn of(found: Vec<Found<'_>>, separator: &'static str, whole: ShortHash) -> Self {
        let mut merged: Vec<Found<'_>> = Vec::new();
        let mut at = HashMap::<Box<[Box<str>]>, usize>::new();
        for each in found {
            if let Some(&index) = at.get(&each.naming.steps) {
                merged[index].tokens.extend(each.tokens);
            } else {
                at.insert(each.naming.steps.clone(), merged.len());
                merged.push(each);
            }
        }
        let items = (merged.into_iter())
            .map(|each| NamedItem {
                hash: ShortHash::of(each.tokens.join(" ")),
                naming: each.naming,
            })
            .collect();
        NamedFile {
            items,
            separator,
            whole,
        }
    }

    /// The item `cell` names: the one whose steps are the cell's, else the
    /// first whose steps end with them, as a Rust symbol's last steps name
    /// its item. The cell is read into steps by the file's separator.
    pub(super) fn find(&self, cell: &str) -> Option<&NamedItem> {
        let cell: Vec<&str> = cell.split(self.separator).collect();
        let is_cell = |item: &&NamedItem| {
            item.naming
                .steps
                .iter()
                .map(|step| &**step)
                .eq(cell.iter().copied())
        };
        let ends_with_cell = |item: &&NamedItem| {
            let steps = &item.naming.steps;
            steps.len() >= cell.len()
                && steps[steps.len() - cell.len()..]
                    .iter()
                    .map(|step| &**step)
                    .eq(cell.iter().copied())
        };
        (self.items.iter().find(is_cell)).or_else(|| self.items.iter().find(ends_with_cell))
    }

    /// The item whose own name, [`NamedFile::name_of`], is `name`: the
    /// file finding again a name it gave, the first where two join alike.
    pub(super) fn named(&self, name: &str) -> Option<&NamedItem> {
        self.items.iter().find(|item| *self.name_of(item) == *name)
    }

    /// The name of `item`: its steps joined by the file's separator.
    pub(super) fn name_of(&self, item: &NamedItem) -> Box<str> {
        item.naming.steps.join(self.separator).into()
    }
}
