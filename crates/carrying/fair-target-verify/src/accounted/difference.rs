//! Changes in a deliverable's statements, verification assignments and named tests.
//! Both sides are read from their own revisions. Neither is a record of execution.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use fair_base::NodeKey;
use fair_code::ItemContents;
use fair_lang::Sorted;
use serde::Serialize;

use super::{CrateTest, SortedScope, SortedScopes, TestClaims};

/// A difference is a report, never a verdict about exercise or a license to restamp an item.
#[derive(Debug, Default, Serialize)]
pub(super) struct Difference {
    integrity_failed: bool,
    changes: BTreeMap<String, Vec<Change>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "test")]
enum Change {
    Added,
    Removed,
    StatementChanged,
    DependenciesChanged,
    AssignmentChanged,
    ClaimAdded(CrateTest),
    ClaimRemoved(CrateTest),
    TestMissing(CrateTest),
    TestRestored(CrateTest),
    TestChanged(CrateTest),
    StampRemoved(CrateTest),
}

/// The claim of a specific row, including its tied node. A test can have several rows.
#[derive(PartialOrd, Ord, PartialEq, Eq)]
struct Claim<'a> {
    id: &'a str,
    node: NodeKey,
    test: &'a CrateTest,
}

type Item<'a> = (Option<&'a ItemContents>, bool);

impl TestClaims {
    fn items(&self) -> BTreeMap<Claim<'_>, Item<'_>> {
        let mut items = BTreeMap::new();
        for binding in &self.bindings {
            if let super::TestBinding::Item {
                node,
                test,
                ids,
                contents,
                stamped,
                ..
            } = binding
            {
                for id in ids {
                    items.insert(
                        Claim {
                            id,
                            node: *node,
                            test,
                        },
                        (contents.as_ref(), *stamped),
                    );
                }
            }
        }
        items
    }
}

impl SortedScopes {
    /// Attach the changes from `previous`, read from its own design and ties.
    /// This never transfers credit across revisions.
    pub fn compare_with(&mut self, previous: &Self) {
        let [now] = &mut self.0;
        let [was] = &previous.0;
        let mut difference = Difference::default();
        difference.statements(was, now);
        now.difference = Some(difference);
    }
}

impl SortedScope {
    fn by_id(&self) -> BTreeMap<&str, &Sorted> {
        self.statements
            .iter()
            .map(|s| (s.statement.id.as_str(), s))
            .collect()
    }
}

impl Difference {
    fn add(&mut self, id: &str, change: Change) {
        self.changes.entry(id.to_owned()).or_default().push(change);
    }

    fn statements(&mut self, was: &SortedScope, now: &SortedScope) {
        let before = was.by_id();
        let after = now.by_id();
        let mut shared = BTreeSet::new();
        let ids: BTreeSet<_> = before.keys().chain(after.keys()).copied().collect();
        for id in ids {
            match (before.get(id), after.get(id)) {
                (None, Some(_)) => self.add(id, Change::Added),
                (Some(_), None) => self.add(id, Change::Removed),
                (Some(left), Some(right)) => {
                    if was.agreement.code != now.agreement.code
                        || left.statement.key != right.statement.key
                    {
                        self.add(id, Change::Removed);
                        self.add(id, Change::Added);
                        continue;
                    }
                    shared.insert(id);
                    if left != right {
                        self.add(id, Change::StatementChanged);
                    }
                    if was.dependencies.get(id) != now.dependencies.get(id) {
                        self.add(id, Change::DependenciesChanged);
                    }
                    let older = was.agreement.requirements.get(id);
                    if older != now.agreement.requirements.get(id)
                        || older.is_some_and(|assigned| {
                            assigned.scopes.iter().any(|key| {
                                was.agreement.scopes.get(key) != now.agreement.scopes.get(key)
                            })
                        })
                    {
                        self.add(id, Change::AssignmentChanged);
                    }
                }
                (None, None) => {}
            }
        }
        self.claims(was, now, &shared);
    }

    /// Only claims of the same statement can match, even where its row ties a shared ancestor.
    fn claims(&mut self, was: &SortedScope, now: &SortedScope, shared: &BTreeSet<&str>) {
        let before = was.agreement.tests.items();
        let after = now.agreement.tests.items();
        for (claim, (contents, stamped)) in &before {
            let test = claim.test;
            let protected = *stamped && contents.is_some();
            let Some((current, still_stamped)) =
                after.get(claim).filter(|_| shared.contains(claim.id))
            else {
                self.add(claim.id, Change::ClaimRemoved(test.clone()));
                self.integrity_failed |= protected;
                continue;
            };
            match (contents, current) {
                (Some(_), None) => {
                    self.add(claim.id, Change::TestMissing(test.clone()));
                    self.integrity_failed |= protected;
                }
                (None, Some(_)) => self.add(claim.id, Change::TestRestored(test.clone())),
                (Some(old), Some(new)) if old != new => {
                    self.add(claim.id, Change::TestChanged(test.clone()));
                }
                _ => {}
            }
            if *stamped && !still_stamped {
                self.add(claim.id, Change::StampRemoved(test.clone()));
                self.integrity_failed |= protected;
            }
        }
        for claim in after.keys() {
            if !shared.contains(claim.id) || !before.contains_key(claim) {
                self.add(claim.id, Change::ClaimAdded(claim.test.clone()));
            }
        }
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "comparison\tchanged statement IDs\t{}",
            self.changes.len()
        )?;
        if self.integrity_failed {
            writeln!(
                f,
                "integrity failed\ta previously stamped test claim lost its binding or stamp"
            )?;
        }
        for (id, changes) in &self.changes {
            for change in changes {
                write!(f, "change\t{id}\t")?;
                match change {
                    Change::Added => writeln!(f, "statement added"),
                    Change::Removed => writeln!(f, "statement removed"),
                    Change::StatementChanged => writeln!(f, "statement changed"),
                    Change::DependenciesChanged => writeln!(f, "design dependencies changed"),
                    Change::AssignmentChanged => writeln!(f, "verification assignment changed"),
                    Change::ClaimAdded(test) => writeln!(f, "claim added\t{test}"),
                    Change::ClaimRemoved(test) => writeln!(f, "claim removed\t{test}"),
                    Change::TestMissing(test) => writeln!(f, "test missing\t{test}"),
                    Change::TestRestored(test) => writeln!(f, "test restored\t{test}"),
                    Change::TestChanged(test) => writeln!(f, "test changed\t{test}"),
                    Change::StampRemoved(test) => writeln!(f, "stamp removed\t{test}"),
                }?;
            }
        }
        Ok(())
    }
}
