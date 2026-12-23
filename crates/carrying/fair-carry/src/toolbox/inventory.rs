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
    value
        .parse()
        .map_err(|_| format!("Cannot name {value} in a tie."))
}

fn granted_rust(tree: &Snapshot<'_>, grant: &[RepoEntry]) -> Result<BTreeSet<RepoPath>, String> {
    let mut paths = BTreeSet::new();
    for entry in grant {
        match entry {
            RepoEntry::File(path) => {
                paths.insert(path.clone());
            }
            RepoEntry::Dir(dir) => {
                paths.extend(tree.paths(dir).map_err(|_| format!("Cannot read {dir}."))?);
            }
        }
    }

    paths.retain(|path| path.extension() == Some("rs"));
    Ok(paths)
}

fn source(
    design: &fair_lang::Design,
    stage: &dyn StageAt,
    path: &RepoPath,
    verify: bool,
) -> Option<FileAt> {
    if verify {
        let mut roots = design
            .deliverables()
            .iter()
            .filter(|d| d.kind == fair_base::fixed!(fair_lang::KindName, "code"))
            .filter_map(|d| {
                let RepoEntry::Dir(root) = d.entry() else {
                    return None;
                };
                Some(FileAt {
                    deliverable: d.key,
                    path: InDeliverable::within(&root, path)?,
                })
            });
        let at = roots.next()?;
        return roots.next().is_none().then_some(at);
    }
    Some(FileAt {
        deliverable: stage.stage().deliverable,
        path: InDeliverable::within(stage.tie_folder()?, path)?,
    })
}

fn links(
    ties: &TiesAt,
    draft: &StatedTies,
    at: &FileAt,
    file: &Cell,
    scope: &BTreeMap<NodeKey, Cell>,
    claims: &mut BTreeSet<String>,
) -> BTreeMap<Cell, BTreeSet<String>> {
    let mut held = BTreeMap::<Cell, BTreeSet<String>>::new();
    for row in ties.of_deliverable(at.deliverable) {
        let tie = row.tie();
        if row.fallen().is_some()
            || row.lags()
            || tie.file() != Some(at)
            || tie.role() == fair_ties::TieRole::code(CodeRole::PLACES)
        {
            continue;
        }
        if draft.remove.iter().chain(&draft.add).any(|change| {
            change.place.as_ref() == Some(file)
                && change.item.as_ref() == tie.item()
                && change.role == tie.role()
                && tie.node().map_or_else(
                    || change.node.as_str() == ".",
                    |node| {
                        scope.get(&node) == Some(&change.node)
                            || node.to_string() == change.node.as_str()
                    },
                )
        }) {
            continue;
        }
        if let Some(item) = tie.item() {
            let origin = match tie.recorder() {
                Recorder::Host => "host",
                Recorder::Worker => "worker",
            };
            let name = tie.node().map_or_else(
                || ".".to_owned(),
                |key| {
                    scope
                        .get(&key)
                        .map_or_else(|| key.to_string(), ToString::to_string)
                },
            );
            held.entry(item.clone())
                .or_default()
                .insert(format!("{origin} {} {name}", tie.role()));
        }
        claims.extend(
            tie.test_statements()
                .unwrap_or_default()
                .into_iter()
                .map(str::to_owned),
        );
    }
    for row in draft
        .add
        .iter()
        .filter(|r| r.place.as_ref() == Some(file) && r.role.tests())
    {
        // The draft can contain a previous revision. Project only claims with a current owner.
        if let Some((&key, _)) = scope
            .iter()
            .find(|(key, name)| **name == row.node || key.to_string() == row.node.as_str())
        {
            let tie = Tie::code(
                key,
                CodeRole::TESTS,
                CodeAt {
                    file: at.clone(),
                    item: row.item.clone(),
                },
                Recorder::Worker,
                row.reason.clone(),
            );
            claims.extend(
                tie.test_statements()
                    .unwrap_or_default()
                    .into_iter()
                    .map(str::to_owned),
            );
        }
    }
    held
}

impl Inventory {
    fn read(
        tree: &Snapshot<'_>,
        stage: &dyn StageAt,
        grant: &[RepoEntry],
        draft: &StatedTies,
    ) -> Result<Self, String> {
        let project = tree.at().map_err(|_| "Cannot inspect the project.")?;
        let design = project.design();
        let own = stage.stage().deliverable;
        let deliv = design
            .deliverables()
            .get(&own)
            .ok_or("Unknown deliverable.")?;
        let verify = deliv.kind == fair_base::fixed!(fair_lang::KindName, "verify");
        let mut catalog = Self::default();
        let mut scope = BTreeMap::new();
        for part in design
            .parts()
            .iter()
            .filter(|p| design.holds_part(deliv, p))
        {
            let Some(node) = part.as_node() else { continue };
            let name = cell(&node.name().to_string())?;
            let id = format!("N{}", catalog.nodes.len() + 1);
            catalog.lines.push(format!("{id} {name}"));
            scope.insert(node.key, name.clone());
            catalog.nodes.insert(id, name);
        }
        let ties = project
            .ties_at()
            .map_err(|_| "Cannot read the project's ties.")?;
        let mut claims = BTreeSet::new();
        // The linking pass can read existing code but has no file outputs.
        // Expand only its source inventory, never the worker's write grant.
        let root = deliv.entry();
        let sources = if grant.is_empty() && stage.stage().layer.to_string() == "ties" && !verify {
            std::slice::from_ref(&root)
        } else {
            grant
        };
        let mut entries = Vec::new();
        let mut counts = BTreeMap::<String, usize>::new();
        for path in granted_rust(tree, sources)? {
            let Some(at) = source(design, stage, &path, verify) else {
                continue;
            };
            let Some(read) = project
                .reading()
                .read(&path)
                .map_err(|_| format!("Cannot read {path}."))?
            else {
                continue;
            };
            let Some(items) = read.items() else { continue };
            let placed = if verify {
                cell(path.as_str())?
            } else {
                cell(&at.path.word().to_string())?
            };
            let held = links(ties, draft, &at, &placed, &scope, &mut claims);
            for item in items.every() {
                let Some(symbol) = item.symbol() else {
                    continue;
                };
                if (verify || item.test()) && !item.kind().is_test() {
                    continue;
                }
                let symbol = cell(&symbol.word().to_string())?;
                let mut links = held.get(&symbol).cloned().unwrap_or_default();
                for row in &draft.add {
                    if row.item.as_ref() == Some(&symbol) && row.place.as_ref() == Some(&placed) {
                        links.insert(format!("draft {} {}", row.role, row.node));
                    }
                }
                let test = item.kind().is_test();
                let leaf = symbol
                    .as_str()
                    .rsplit("::")
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                if !test {
                    *counts.entry(leaf.clone()).or_default() += 1;
                }
                entries.push((
                    Item {
                        file: placed.clone(),
                        symbol,
                        test,
                    },
                    links,
                    leaf,
                    item.macro_generated(),
                ));
            }
        }
        for (item, links, leaf, generated) in entries {
            let unique = !generated && counts.get(&leaf) == Some(&1);
            catalog.list_item(item, &links, unique);
        }
        if verify || catalog.items.values().any(|item| item.test) {
            catalog.list_statements(design, &scope, &claims)?;
        }
        Ok(catalog)
    }

    fn list_item(&mut self, item: Item, links: &BTreeSet<String>, unique: bool) {
        let prefix = if item.test { "T" } else { "I" };
        let id = format!("{prefix}{}", self.items.len() + 1);
        let mut state = if links.is_empty() {
            "unbound".to_owned()
        } else {
            format!(
                "linked {}",
                links.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        };
        if !item.test && unique {
            let leaf = item.symbol.as_str().rsplit("::").next();
            let mut candidates = self
                .nodes
                .iter()
                .filter(|(_, name)| name.as_str().rsplit('.').next() == leaf);
            if let Some((node, name)) = candidates.next()
                && candidates.next().is_none()
            {
                // Permit an exact replay, never silently add a second suggestion to a linked item.
                if links.is_empty() {
                    state = format!("suggest {node} (unique name)");
                    self.suggestions.insert(id.clone(), node.clone());
                } else if links.contains(&format!("draft carries {name}")) {
                    self.suggestions.insert(id.clone(), node.clone());
                }
            }
        }
        self.lines
            .push(format!("{id} {} {} {state}", item.file, item.symbol));
        self.items.insert(id, item);
    }

    fn list_statements(
        &mut self,
        design: &fair_lang::Design,
        scope: &BTreeMap<NodeKey, Cell>,
        claims: &BTreeSet<String>,
    ) -> Result<(), String> {
        let selected = scope.keys().copied().collect();
        for s in design.derived_obligations(&selected) {
            if !s.kind.is_test_nameable() {
                continue;
            }
            let Some(owner) = s.key.and_then(|key| scope.get(&key)) else {
                continue;
            };
            let id = format!("S{}", self.statements.len() + 1);
            let claimed = claims.contains(&s.id);
            let state = if claimed {
                "claimed".to_owned()
            } else {
                "open".to_owned()
            };
            self.lines.push(format!("{id} {} {state}", s.id));
            self.statements.insert(id, (owner.clone(), cell(&s.id)?));
        }
        Ok(())
    }

    fn bind(&self, item: &str, node: &str) -> Result<Binding, String> {
        let found = self
            .items
            .get(item)
            .filter(|i| !i.test)
            .ok_or_else(|| format!("Unknown implementation item {item}."))?;
        let node = self
            .nodes
            .get(node)
            .ok_or_else(|| format!("Unknown design reference {node}."))?;
        Ok(Binding::Carries {
            node: node.clone(),
            file: found.file.clone(),
            item: Some(found.symbol.clone()),
        })
    }

    fn claim(&self, claim: Claim) -> Result<Vec<Binding>, String> {
        let test = self
            .items
            .get(claim.test.as_str())
            .filter(|i| i.test)
            .ok_or_else(|| format!("Unknown test {}.", claim.test))?;
        if claim.exercises.is_empty() {
            return Err("Select at least one statement.".to_owned());
        }
        let mut groups: BTreeMap<Cell, Vec<Cell>> = BTreeMap::new();
        for reference in claim.exercises {
            let (owner, id) = self
                .statements
                .get(reference.as_str())
                .ok_or_else(|| format!("Unknown statement {reference}."))?;
            groups.entry(owner.clone()).or_default().push(id.clone());
        }
        Ok(groups
            .into_iter()
            .map(|(node, statements)| Binding::Tests {
                node,
                file: test.file.clone(),
                item: Some(test.symbol.clone()),
                tag: claim.tag,
                statements,
                why: claim.why.clone(),
            })
            .collect())
    }
}

impl Ties {
    pub(crate) fn inspect(&self) -> bool {
        self.bind.is_empty()
            && self.claim.is_empty()
            && self.confirm.is_empty()
            && self.put.is_empty()
            && self.remove.is_empty()
            && self.forget.is_empty()
            && !self.clear
    }

    pub(crate) fn resolve_references(
        &mut self,
        tree: &Snapshot<'_>,
        stage: &dyn StageAt,
        grant: &[RepoEntry],
        draft: &StatedTies,
        report: &mut Vec<String>,
    ) -> Result<Vec<String>, String> {
        let choosing = !self.bind.is_empty() || !self.confirm.is_empty() || !self.claim.is_empty();
        if !self.pending && !choosing && self.snapshot.is_none() {
            return Ok(Vec::new());
        }
        if self.pending && !self.inspect() {
            return Err("Inspect pending before changing the draft.".to_owned());
        }
        let inventory = Inventory::read(tree, stage, grant, draft)?;
        let binding = format!(
            "{:?} {:?} {:?} {:?} {:?}",
            tree.tree(),
            stage.stage(),
            inventory.nodes,
            inventory.items,
            inventory.statements
        );
        let snapshot = Digest::of(binding.as_bytes()).to_string();
        if self.pending {
            report.push(format!("snapshot {snapshot}"));
            report.extend(inventory.lines);
            return Ok(Vec::new());
        }
        if self.snapshot.as_ref().map(Cell::as_str) != Some(&snapshot) {
            return Err("Missing or stale snapshot. Call ties with pending=true and use the returned references.".to_owned());
        }
        let mut errors = Vec::new();
        for item in &self.confirm {
            let choice = inventory
                .suggestions
                .get(item.as_str())
                .ok_or_else(|| format!("No suggestion for {item}."))
                .and_then(|node| inventory.bind(item.as_str(), node));
            match choice {
                Ok(link) => self.put.push(link),
                Err(why) => errors.push(why),
            }
        }
        for (item, nodes) in &self.bind {
            if nodes.is_empty() {
                errors.push(format!("Select at least one node for {item}."));
            }
            for node in nodes {
                match inventory.bind(item.as_str(), node.as_str()) {
                    Ok(link) => self.put.push(link),
                    Err(why) => errors.push(format!("bind {item} {node}: {why}")),
                }
            }
        }
        for (index, claim) in std::mem::take(&mut self.claim).into_iter().enumerate() {
            match inventory.claim(claim) {
                Ok(links) => self.put.extend(links),
                Err(why) => errors.push(format!("claim[{index}] {why}")),
            }
        }
        Ok(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolbox::Tag;

    #[test]
    fn only_unambiguous_unlinked_items_offer_confirmations() {
        let mut catalog = Inventory::default();
        catalog
            .nodes
            .insert("N1".to_owned(), cell("a.count").unwrap());
        let add = |catalog: &mut Inventory, links, unique| {
            catalog.list_item(
                Item {
                    file: cell("src/lib.rs").unwrap(),
                    symbol: cell("List::count").unwrap(),
                    test: false,
                },
                &links,
                unique,
            );
        };
        add(&mut catalog, BTreeSet::new(), false);
        add(
            &mut catalog,
            BTreeSet::from(["host carries a.size".to_owned()]),
            true,
        );
        add(&mut catalog, BTreeSet::new(), true);
        catalog
            .nodes
            .insert("N2".to_owned(), cell("b.count").unwrap());
        add(&mut catalog, BTreeSet::new(), true);
        assert_eq!(
            catalog.suggestions,
            BTreeMap::from([("I3".to_owned(), "N1".to_owned())])
        );
        assert!(catalog.lines[1].contains("host carries a.size"));
    }

    #[test]
    fn a_claim_groups_versioned_statements_by_owner_without_losing_the_reason() {
        let value = |s: &str| cell(s).unwrap();
        let mut catalog = Inventory::default();
        catalog.list_item(
            Item {
                file: value("pkg/tests/sample.rs"),
                symbol: value("tests::empty"),
                test: true,
            },
            &BTreeSet::new(),
            false,
        );
        for (reference, owner, id) in [
            ("S1", "a.add", "branch:a.add@0.0"),
            ("S2", "a.size", "rule:a.size"),
            ("S3", "a.add", "branch:a.add@0.1"),
        ] {
            catalog
                .statements
                .insert(reference.to_owned(), (value(owner), value(id)));
        }
        let mut claim = Claim {
            test: value("T1"),
            exercises: ["S1", "S2", "S3"].map(value).to_vec(),
            tag: Tag::Decision,
            why: value("zero remains unchanged"),
        };
        let rows = catalog.claim(claim.clone()).unwrap();
        assert_eq!(rows.len(), 2);
        let Binding::Tests {
            node,
            statements,
            item,
            why,
            ..
        } = &rows[0]
        else {
            panic!("expected a test")
        };
        assert_eq!(node.as_str(), "a.add");
        assert_eq!(item.as_ref().unwrap().as_str(), "tests::empty");
        assert_eq!(
            statements,
            &["branch:a.add@0.0", "branch:a.add@0.1"].map(value)
        );
        assert_eq!(*why, claim.why);
        claim.exercises.push(value("S4"));
        assert!(catalog.claim(claim).is_err());
    }
}
