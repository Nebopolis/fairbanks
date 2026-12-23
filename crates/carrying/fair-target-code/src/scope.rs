//! What a carry over code a carry wrote before may change of it: the items
//! that carry a node its change edited, and nothing else of the crate's
//! public surface or of the tests of other nodes.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{NodeKey, PartKey, RepoPath, Word as _};
use fair_code::{CodeItem, CodeItems, ItemKey, ReadFile};
use fair_layer::{Accepting, LayerError, Offered, TaskOver, TaskWhy, Writing};
use fair_ties::{CodeRole, TieRole};

use crate::kinds::Referable;
use crate::krate::{Crate, unshown};

/// The nodes whose code `task` is to carry as their text now reads: those its
/// change added or changed among what its stale units read, and those its
/// stale modules carry that changed since a land showed their code carries
/// them, less those of the second a worker answered `unchanged`, which wait
/// on a person.
///
/// # Errors
/// A file a row names does not read.
pub(crate) fn owes(task: &TaskOver<'_, Crate>) -> Result<BTreeSet<NodeKey>, LayerError> {
    let (over, krate, facts) = (task.over(), task.shape(), task.facts());
    let mut owed: BTreeSet<NodeKey> = facts.changed.iter().filter_map(PartKey::node).collect();
    for (_, file) in krate.modules_among(facts.stale) {
        owed.extend(unshown(over, file)?.difference(facts.unchanged));
    }
    Ok(owed)
}

/// The nodes a carry's change edited, each with the nodes under it, and the
/// nodes the deliverable's rows tie to an item its code holds: a carry over
/// code a carry wrote before changes only the code that carries an edited
/// node or one no item carried before.
pub(crate) struct ChangeScope {
    edited: BTreeSet<NodeKey>,
    tied: BTreeSet<NodeKey>,
}

impl ChangeScope {
    /// The scope of `task`: the nodes it [`owes`]. None for a carry that
    /// writes its units fresh, an audit's consolidation, a carry back or a
    /// finish, whose results any item of the crate may answer.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub(crate) fn of(task: &TaskOver<'_, Crate>) -> Result<Option<ChangeScope>, LayerError> {
        let facts = task.facts();
        if !facts.direction.is_carry() || facts.fresh || facts.why.contains(&TaskWhy::Consolidate) {
            return Ok(None);
        }
        let over = task.over();
        let design = over.design();
        let edited = owes(task)?
            .into_iter()
            .flat_map(|node| design.under(node))
            .collect();
        let roles = [CodeRole::CARRIES, CodeRole::TESTS].map(TieRole::code);
        let tied = (over.rows()?)
            .filter(|row| roles.contains(&row.tie().role()) && row.hash().is_some())
            .filter_map(|row| row.tie().node())
            .collect();
        Ok(Some(ChangeScope { edited, tied }))
    }

    /// Whether code that carries `nodes` is the change's to write: one of
    /// them is edited, lies under an edited node, holds one under it, or no
    /// item carried it before.
    pub(crate) fn holds(&self, task: &TaskOver<'_, Crate>, nodes: &BTreeSet<NodeKey>) -> bool {
        let design = task.over().design();
        nodes.iter().any(|&node| {
            !self.tied.contains(&node)
                || self.edited.contains(&node)
                || (design.under(node).iter()).any(|under| self.edited.contains(under))
        })
    }

    /// Whether the result's form `now` of an item that carries `nodes` is
    /// the change's to judge: the change may write its code, or the result
    /// changes what its callers see of it against `was`, its file's items
    /// before.
    pub(crate) fn judges(
        &self,
        task: &TaskOver<'_, Crate>,
        nodes: &BTreeSet<NodeKey>,
        was: Option<&CodeItems>,
        now: &CodeItem,
    ) -> bool {
        let before = (now.symbol()).and_then(|symbol| named(was?, &symbol.word().to_string()));
        self.holds(task, nodes) || face_change(before, Some(now)).is_some()
    }

    /// Refuses each change the result makes, in a Rust file of the crate
    /// that stood before, to code that carries no edited node: a public
    /// item it removes, adds, makes private or public, or whose signature,
    /// derives or value it changes, and a test of such nodes it changes or
    /// removes. A result's checks run every test, so a statement of such a
    /// node that held before still holds after.
    ///
    /// # Errors
    /// A file a row names, or one the result wrote, does not read.
    pub(crate) fn refuse_unasked(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        let (over, krate) = (task.over(), task.shape());
        let tested = self.tests_out_of_scope(task, offered)?;
        for path in offered.changed().paths() {
            let Some(file) = krate.file_of(path) else {
                continue;
            };
            if !crate::hygiene::is_src_rust_file(&file) && !krate.is_test_path(path) {
                continue;
            }
            let Some(was) = over.reading().read(path)?.and_then(ReadFile::items) else {
                continue;
            };
            let now = match over.reading().read_in(path, offered.files()) {
                Ok(now) => now,
                Err(why) if why.file().is_some() => continue,
                Err(why) => return Err(why.into()),
            };
            let now = now.as_ref().and_then(ReadFile::items);
            self.refuse_surface(task, offered, path, (was, now), out)?;
            for (name, nodes) in tested.get(path).into_iter().flatten() {
                let Some(test) = named(was, name) else {
                    continue;
                };
                let change = match now.and_then(|now| named(now, name)) {
                    None => "removes it",
                    Some(kept) if kept.fingerprint() == test.fingerprint() => continue,
                    Some(_) => "changes it",
                };
                let lead = format!("The test `{name}` in ");
                refuse(task, (&lead, path, "checks"), nodes, change, out);
            }
        }
        Ok(())
    }

    /// Refuses each public item of `path` whose face the result changes, from the items `was` to `now`, and whose nodes lie out of scope.
    fn refuse_surface(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        path: &RepoPath,
        (was, now): (&CodeItems, Option<&CodeItems>),
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        let carries = TieRole::code(CodeRole::CARRIES);
        let (was, now) = (faced(Some(was)), faced(now));
        let symbols: BTreeSet<&String> = was.keys().chain(now.keys()).collect();
        for symbol in symbols {
            let (before, after) = (was.get(symbol).copied(), now.get(symbol).copied());
            let Some(change) = face_change(before, after) else {
                continue;
            };
            let Some(item) = before.or(after).and_then(CodeItem::symbol) else {
                continue;
            };
            let key = ItemKey::new(path.clone(), item.clone());
            let mut nodes: BTreeSet<NodeKey> = (task.over().of_item(&key)?)
                .filter(|row| row.tie().role() == carries)
                .filter_map(|row| row.tie().node())
                .collect();
            nodes.extend(
                (offered.stated().iter())
                    .filter(|row| !row.removes() && row.tie().role() == carries)
                    .filter(|row| {
                        (row.tie().item()).is_some_and(|named| named.word().to_string() == *symbol)
                    })
                    .filter_map(|row| row.tie().node()),
            );
            if nodes.is_empty() || self.holds(task, &nodes) {
                continue;
            }
            let lead = format!("`{symbol}` in ");
            refuse(task, (&lead, path, "carries"), &nodes, &change, out);
        }
        Ok(())
    }

    /// The tests that the deliverable's `tests` rows, with those the result states, tie only to nodes out of scope, by their file and name, each with those nodes.
    fn tests_out_of_scope(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
    ) -> Result<BTreeMap<RepoPath, BTreeMap<String, BTreeSet<NodeKey>>>, LayerError> {
        let krate = task.shape();
        let role = TieRole::code(CodeRole::TESTS);
        let stated = (offered.stated().iter())
            .filter(|row| !row.removes())
            .map(fair_layer::StatedRow::tie);
        let standing = task.over().rows_of(role)?.map(|row| row.tie().clone());
        let mut tests: BTreeMap<RepoPath, BTreeMap<String, BTreeSet<NodeKey>>> = BTreeMap::new();
        for tie in standing
            .chain(stated.cloned())
            .filter(|tie| tie.role() == role)
        {
            let (Some(node), Some(file), Some(item)) = (tie.node(), tie.file(), tie.item()) else {
                continue;
            };
            (tests.entry(krate.path(&file.path)).or_default())
                .entry(item.word().to_string())
                .or_default()
                .insert(node);
        }
        for named in tests.values_mut() {
            named.retain(|_, nodes| !self.holds(task, nodes));
        }
        Ok(tests)
    }
}

/// What a result changes of an item its callers see, from `before` to `after`, in words: none where they see the same, or neither is public.
fn face_change(before: Option<&CodeItem>, after: Option<&CodeItem>) -> Option<String> {
    let (was, now) = match (before, after) {
        (Some(was), Some(now)) => (was, now),
        (Some(was), None) => return was.is_public().then(|| "removes it".to_owned()),
        (None, Some(now)) => return now.is_public().then(|| "adds it".to_owned()),
        (None, None) => return None,
    };
    match (was.is_public(), now.is_public()) {
        (true, false) => return Some("makes it private".to_owned()),
        (false, true) => return Some("makes it public".to_owned()),
        (false, false) => return None,
        (true, true) => {}
    }
    if was.shape() != now.shape() {
        return Some("changes its signature".to_owned());
    }
    let derives =
        |item: &CodeItem| -> BTreeSet<String> { item.derived_names().iter().cloned().collect() };
    let (had, has) = (derives(was), derives(now));
    if had != has {
        let listed = |from: &BTreeSet<String>, to: &BTreeSet<String>| -> Vec<String> {
            from.difference(to)
                .map(|name| format!("`{name}`"))
                .collect()
        };
        let (added, dropped) = (listed(&has, &had), listed(&had, &has));
        let mut words = Vec::new();
        if !added.is_empty() {
            words.push(format!("derives {}", added.join(", ")));
        }
        if !dropped.is_empty() {
            words.push(format!("drops the derives {}", dropped.join(", ")));
        }
        return Some(words.join(" and "));
    }
    (was.value().is_some() && was.value() != now.value()).then(|| "changes its value".to_owned())
}

/// The items of `items` other code may name, outside tests, by their symbol's words.
fn faced(items: Option<&CodeItems>) -> BTreeMap<String, &CodeItem> {
    let mut faced = BTreeMap::new();
    for item in items.into_iter().flat_map(CodeItems::every) {
        if item.test() || !item.kind().facts::<Referable>().0 {
            continue;
        }
        if let Some(symbol) = item.symbol() {
            faced.entry(symbol.word().to_string()).or_insert(item);
        }
    }
    faced
}

/// The item of `items` whose symbol reads `name`.
fn named<'a>(items: &'a CodeItems, name: &str) -> Option<&'a CodeItem> {
    (items.every())
        .find(|item| (item.symbol()).is_some_and(|symbol| symbol.word().to_string() == name))
}

/// Refuses the change `change` to code that `verb`s `nodes`, which the change did not edit: `lead` names the item and `path` its file.
fn refuse(
    task: &TaskOver<'_, Crate>,
    (lead, path, verb): (&str, &RepoPath, &str),
    nodes: &BTreeSet<NodeKey>,
    change: &str,
    out: &mut Writing<'_, Accepting>,
) {
    let design = task.over().design();
    let mut words = fair_base::CitedText::new()
        .text(lead)
        .cite(fair_base::Cited::from(path.clone()))
        .text(&format!(" {verb} "));
    for (at, node) in nodes.iter().enumerate() {
        if at > 0 {
            words = words.text(", ");
        }
        words = words.cite(design.shown(*node).cited());
    }
    out.refuse(words.text(&format!(
        ", which this change did not edit, and the result {change}. Leave it as it stands: a carry changes only the code of the nodes its change edited"
    )));
}
