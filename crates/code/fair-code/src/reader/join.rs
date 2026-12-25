//! A reading of the code made outside the reader, joined to a code root's
//! items: each place it names located among the items of the root's files
//! as the reader read them, a reference to the innermost item whose span
//! holds it.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use fair_base::{Has, RepoPath};
use fair_facts::LiftIndex;

use super::index::{RootItems, TargetId};
use super::rustc::CodeBodies;
use super::surface::Resolved;
use super::{CodeIndex, CodeItem, CodeItems, ReadFile, Scip, item_kind};

/// A reading of the code made outside the reader, which a code root's index joins.
#[derive(Clone, Copy)]
pub enum Outside<'a> {
    /// A SCIP index a language server wrote: references, each a call or a mention.
    Scip(&'a Scip),
    /// The rustc driver's index: calls, mentions, impls and writes, each told apart.
    Rustc(&'a LiftIndex),
}

impl CodeIndex {
    /// Another index of this one's root, with `outside` joined to the items of each of the
    /// root's files as its reading read them: a reference to the innermost item whose span
    /// holds it, as today's SCIP join does, and with the rustc reading each call, write
    /// and impl written in the source too.
    #[must_use]
    pub fn joined(&self, outside: Outside<'_>) -> CodeIndex {
        self.join(outside).0
    }

    /// Another index of this one's root with `outside` joined, and what each type path of an
    /// item's shape names where the reading resolved it.
    pub(crate) fn join(&self, outside: Outside<'_>) -> (CodeIndex, Resolved) {
        let code = self.code();
        let (paths, items, mut found, unresolved) = self.found();
        let files: Vec<&ReadFile> = paths.iter().filter_map(|path| code.file(path)).collect();
        let places = RootPlaces::of(&files);
        let (bodies, named) = match outside {
            Outside::Scip(scip) => {
                found.extend(super::scip::edges(scip, &places, &items));
                let bodies = match self.bodies() {
                    CodeBodies::Compiled(compiled) => CodeBodies::Compiled(compiled.clone()),
                    CodeBodies::Unread | CodeBodies::Mentioned => CodeBodies::Mentioned,
                };
                (bodies, Resolved::new())
            }
            Outside::Rustc(index) => {
                let read = super::rustc::read(index, &places, &items);
                found.extend(read.edges);
                let bodies = match self.bodies() {
                    CodeBodies::Compiled(earlier) => earlier.clone().with(read.bodies),
                    CodeBodies::Unread | CodeBodies::Mentioned => read.bodies,
                };
                (CodeBodies::Compiled(bodies), read.named)
            }
        };
        let index = CodeIndex::new(code.clone(), paths, items, &found, unresolved).read_by(bodies);
        (index, named)
    }
}

/// Where each of a root's files' places falls among its items.
pub(crate) struct RootPlaces<'i> {
    files: BTreeMap<&'i RepoPath, Place<'i>>,
}

impl<'i> RootPlaces<'i> {
    /// The places of the source files among `files`.
    fn of(files: &[&'i ReadFile]) -> RootPlaces<'i> {
        let files = (files.iter())
            .filter_map(|file| {
                let source = file.source_file()?;
                Some((file.path(), Place::of(source.items(), source.text())))
            })
            .collect();
        RootPlaces { files }
    }

    /// The place of the file at `path`, none for a file of no source.
    pub(crate) fn get(&self, path: &RepoPath) -> Option<&Place<'i>> {
        self.files.get(path)
    }

    /// The paths of the source files, in order.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &'i RepoPath> + '_ {
        self.files.keys().copied()
    }

    /// Each function of the source files with a body, by its file.
    pub(crate) fn bodies(&self) -> impl Iterator<Item = (&'i RepoPath, &'i CodeItem)> + '_ {
        (self.files.iter())
            .flat_map(|(path, place)| place.items.bodies().map(move |(item, _)| (*path, item)))
    }
}

/// Where a file's places fall among its items: its items, its text, and
/// where each of its lines starts.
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

    /// The byte at `column` bytes into the line `line`, from 0, as SCIP counts.
    pub(crate) fn byte(&self, line: usize, column: usize) -> Option<usize> {
        Some(self.lines.get(line)? + column)
    }

    /// The byte at the column `column` in characters of the line `line`, each from 1, as
    /// rustc counts.
    pub(crate) fn char_byte(&self, line: NonZeroU32, column: NonZeroU32) -> Option<usize> {
        let start = *self.lines.get(usize::try_from(line.get() - 1).ok()?)?;
        let skip = usize::try_from(column.get() - 1).ok()?;
        let rest = self.text.get(start..)?;
        let into = (rest.char_indices().map(|(at, _)| at))
            .chain([rest.len()])
            .nth(skip)?;
        Some(start + into)
    }

    /// The items around the byte `at`, outermost first.
    pub(crate) fn chain(&self, at: usize) -> Vec<&'i CodeItem> {
        let mut top = self.items.entries().iter().filter_map(super::Entry::item);
        let mut chain: Vec<&'i CodeItem> = Vec::new();
        let mut next = top.find(|item| item.span.contains(&at));
        while let Some(item) = next {
            chain.push(item);
            next = item
                .members()
                .iter()
                .find(|member| member.span.contains(&at));
        }
        chain
    }
}

/// The id of the innermost item of `chain` with a symbol, and its depth.
pub(crate) fn key_of(
    items: &RootItems,
    path: &RepoPath,
    chain: &[&CodeItem],
) -> Option<(TargetId, usize)> {
    let at = chain.iter().rposition(|item| item.symbol().is_some())?;
    Some((items.find(path, chain[at].symbol()?)?, at))
}

/// The item a reference among `chain` stands in: none in a `use` item, a
/// variant's enum, else the innermost item with a symbol.
pub(crate) fn holder(items: &RootItems, path: &RepoPath, chain: &[&CodeItem]) -> Option<TargetId> {
    let held = match chain.last().map(|last| last.kind().facts::<HeldBy>()) {
        Some(HeldBy::Nobody) => None,
        Some(HeldBy::Owner) => key_of(items, path, &chain[..chain.len() - 1]),
        Some(HeldBy::Itself) | None => key_of(items, path, chain),
    };
    held.map(|(key, _)| key)
}

/// Whom a reference inside an item of a kind is held by, as an index keys it.
#[derive(Clone, Copy)]
pub(crate) enum HeldBy {
    /// No item: a `use` item's references are no item's.
    Nobody,
    /// The item it belongs to: a variant's enum.
    Owner,
    /// The item itself.
    Itself,
}

/// One row per kind of item, the holder of a reference inside it.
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
