//! Short references exist only for the exact inventory in which they were offered.
use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, Digest, Files, InDeliverable, NodeKey, RepoEntry, RepoPath, Word as _};
use fair_layer::engine::StageAt;
use fair_project::{Snapshot, StatedTies};

use fair_ties::{CodeAt, CodeRole, FileAt, Recorder, Tie, TiesAt};

use super::{Binding, Claim, Ties};

#[derive(Debug)]
struct Item {
    file: Cell,
    symbol: Cell,
    test: bool,
}

#[derive(Default)]
struct Inventory {
    nodes: BTreeMap<String, Cell>,
    items: BTreeMap<String, Item>,
    statements: BTreeMap<String, (Cell, Cell)>,
    suggestions: BTreeMap<String, String>,
    lines: Vec<String>,
}

fn cell(value: &str) -> Result<Cell, String> {
    todo!()
}

fn granted_rust(tree: &Snapshot<'_>, grant: &[RepoEntry]) -> Result<BTreeSet<RepoPath>, String> {
    todo!()
}

fn source(
    design: &fair_lang::Design,
    stage: &dyn StageAt,
    path: &RepoPath,
    verify: bool,
) -> Option<FileAt> {
    todo!()
}

fn links(
    ties: &TiesAt,
    draft: &StatedTies,
    at: &FileAt,
    file: &Cell,
    scope: &BTreeMap<NodeKey, Cell>,
    claims: &mut BTreeSet<String>,
) -> BTreeMap<Cell, BTreeSet<String>> {
    todo!()
}

impl Inventory {
    fn read(
        tree: &Snapshot<'_>,
        stage: &dyn StageAt,
        grant: &[RepoEntry],
        draft: &StatedTies,
    ) -> Result<Self, String> {
        todo!()
    }

    fn list_item(&mut self, item: Item, links: &BTreeSet<String>, unique: bool) {
        todo!()
    }

    fn list_statements(
        &mut self,
        design: &fair_lang::Design,
        scope: &BTreeMap<NodeKey, Cell>,
        claims: &BTreeSet<String>,
    ) -> Result<(), String> {
        todo!()
    }

    fn bind(&self, item: &str, node: &str) -> Result<Binding, String> {
        todo!()
    }

    fn claim(&self, claim: Claim) -> Result<Vec<Binding>, String> {
        todo!()
    }
}

impl Ties {
    pub(crate) fn inspect(&self) -> bool {
        todo!()
    }

    pub(crate) fn resolve_references(
        &mut self,
        tree: &Snapshot<'_>,
        stage: &dyn StageAt,
        grant: &[RepoEntry],
        draft: &StatedTies,
        report: &mut Vec<String>,
    ) -> Result<Vec<String>, String> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolbox::Tag;

    #[test]
    fn only_unambiguous_unlinked_items_offer_confirmations() {
        todo!()
    }

    #[test]
    fn a_claim_groups_versioned_statements_by_owner_without_losing_the_reason() {
        todo!()
    }
}
