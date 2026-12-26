use std::collections::BTreeMap;
use std::num::NonZeroU32;

use fair_base::{Has, RepoPath};
use fair_facts::LiftIndex;

use super::index::{RootItems, TargetId};
use super::{CodeItem, CodeItems, ReadFile, Scip, item_kind};

/// A reading of the code made by another tool, which [`CodeIndex::joined`](super::CodeIndex::joined) adds to an index.
#[derive(Clone, Copy)]
pub enum Outside<'a> {
    /// A SCIP index. Its references do not tell calls from mentions.
    Scip(&'a Scip),
    /// The Rust compiler's index of calls, mentions, impls and writes.
    Rustc(&'a LiftIndex),
}

pub(crate) struct RootPlaces<'i> {
    files: BTreeMap<&'i RepoPath, Place<'i>>,
}

impl<'i> RootPlaces<'i> {
    pub(crate) fn of(files: &[&'i ReadFile]) -> RootPlaces<'i> {
        let files = (files.iter())
            .filter_map(|file| {
                let source = file.source_file()?;
                Some((file.path(), Place::of(source.items(), source.text())))
            })
            .collect();
        RootPlaces { files }
    }

    pub(crate) fn get(&self, path: &RepoPath) -> Option<&Place<'i>> {
        self.files.get(path)
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &'i RepoPath> + '_ {
        self.files.keys().copied()
    }

    pub(crate) fn bodies(&self) -> impl Iterator<Item = (&'i RepoPath, &'i CodeItem)> + '_ {
        (self.files.iter())
            .flat_map(|(path, place)| place.items.bodies().map(move |(item, _)| (*path, item)))
    }
}

pub(crate) struct Place<'i> {
    items: &'i CodeItems,
    text: &'i str,
    lines: Vec<usize>,
}

impl<'i> Place<'i> {
    fn of(items: &'i CodeItems, text: &'i str) -> Place<'i> {
        let mut lines = vec![0];
        lines.extend(text.match_indices('\n').map(|(at, _)| at + 1));
        Place { items, text, lines }
    }

    pub(crate) fn byte(&self, line: usize, column: usize) -> Option<usize> {
        // `line` and `column` are zero-based, and `column` counts bytes.
        Some(self.lines.get(line)? + column)
    }

    // `line` and `column` are one-based here, and `column` counts characters.
    pub(crate) fn char_byte(&self, line: NonZeroU32, column: NonZeroU32) -> Option<usize> {
        let start = *self.lines.get(usize::try_from(line.get() - 1).ok()?)?;
        let skip = usize::try_from(column.get() - 1).ok()?;
        let rest = self.text.get(start..)?;
        let into = (rest.char_indices().map(|(at, _)| at))
            .chain([rest.len()])
            .nth(skip)?;
        Some(start + into)
    }

    pub(crate) fn chain(&self, at: usize) -> Vec<&'i CodeItem> {
        let entries = self.items.entries();
        // The binary searches need ends that never decrease, which holds because entries and members are in source order.
        let first = entries.partition_point(|entry| entry.span().end <= at);
        let mut next = (entries.get(first))
            .and_then(super::Entry::item)
            .filter(|item| item.span.contains(&at));
        let mut chain: Vec<&'i CodeItem> = Vec::new();
        while let Some(item) = next {
            chain.push(item);
            let members = item.members();
            let first = members.partition_point(|member| member.span.end <= at);
            next = members
                .get(first)
                .filter(|member| member.span.contains(&at));
        }
        chain
    }
}

pub(crate) fn key_of(
    items: &RootItems,
    path: &RepoPath,
    chain: &[&CodeItem],
) -> Option<(TargetId, usize)> {
    let at = chain.iter().rposition(|item| item.symbol().is_some())?;
    Some((items.find(path, chain[at].symbol()?)?, at))
}

pub(crate) fn holder(items: &RootItems, path: &RepoPath, chain: &[&CodeItem]) -> Option<TargetId> {
    let held = match chain.last().map(|last| last.kind().facts::<HeldBy>()) {
        Some(HeldBy::Nobody) => None,
        Some(HeldBy::Owner) => key_of(items, path, &chain[..chain.len() - 1]),
        Some(HeldBy::Itself) | None => key_of(items, path, chain),
    };
    held.map(|(key, _)| key)
}

#[derive(Clone, Copy)]
pub(crate) enum HeldBy {
    Nobody,
    Owner,
    Itself,
}

macro_rules! held_by {
    ($($kind:ident: $held:ident;)*) => {$(
        impl Has<HeldBy> for item_kind::$kind {
            const FACTS: HeldBy = HeldBy::$held;
        }
    )*};
}

held_by! {
    Function: Itself;
    Method: Itself;
    Test: Itself;
    Struct: Itself;
    Union: Itself;
    Enum: Itself;
    Variant: Owner;
    Trait: Itself;
    Impl: Itself;
    TypeAlias: Itself;
    Const: Itself;
    Static: Itself;
    Module: Itself;
    Macro: Itself;
    MacroCall: Itself;
    ExternBlock: Itself;
    Use: Nobody;
    Other: Itself;
}
