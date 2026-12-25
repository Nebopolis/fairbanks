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
        todo!()
    }

    /// Another index of this one's root with `outside` joined, and what each type path of an
    /// item's shape names where the reading resolved it.
    pub(crate) fn join(&self, outside: Outside<'_>) -> (CodeIndex, Resolved) {
        todo!()
    }
}

/// Where each of a root's files' places falls among its items.
pub(crate) struct RootPlaces<'i> {
    files: BTreeMap<&'i RepoPath, Place<'i>>,
}

impl<'i> RootPlaces<'i> {
    /// The places of the source files among `files`.
    fn of(files: &[&'i ReadFile]) -> RootPlaces<'i> {
        todo!()
    }

    /// The place of the file at `path`, none for a file of no source.
    pub(crate) fn get(&self, path: &RepoPath) -> Option<&Place<'i>> {
        todo!()
    }

    /// The paths of the source files, in order.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &'i RepoPath> + '_ {
        todo!()
    }

    /// Each function of the source files with a body, by its file.
    pub(crate) fn bodies(&self) -> impl Iterator<Item = (&'i RepoPath, &'i CodeItem)> + '_ {
        todo!()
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
        todo!()
    }

    /// The byte at `column` bytes into the line `line`, from 0, as SCIP counts.
    pub(crate) fn byte(&self, line: usize, column: usize) -> Option<usize> {
        todo!()
    }

    /// The byte at the column `column` in characters of the line `line`, each from 1, as
    /// rustc counts.
    pub(crate) fn char_byte(&self, line: NonZeroU32, column: NonZeroU32) -> Option<usize> {
        todo!()
    }

    /// The items around the byte `at`, outermost first.
    pub(crate) fn chain(&self, at: usize) -> Vec<&'i CodeItem> {
        todo!()
    }
}

/// The id of the innermost item of `chain` with a symbol, and its depth.
pub(crate) fn key_of(
    items: &RootItems,
    path: &RepoPath,
    chain: &[&CodeItem],
) -> Option<(TargetId, usize)> {
    todo!()
}

/// The item a reference among `chain` stands in: none in a `use` item, a
/// variant's enum, else the innermost item with a symbol.
pub(crate) fn holder(items: &RootItems, path: &RepoPath, chain: &[&CodeItem]) -> Option<TargetId> {
    todo!()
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
