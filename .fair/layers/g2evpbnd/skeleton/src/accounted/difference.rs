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
        todo!()
    }
}

impl SortedScopes {
    /// Attach the changes from `previous`, read from its own design and ties.
    /// This never transfers credit across revisions.
    pub fn compare_with(&mut self, previous: &Self) {
        todo!()
    }
}

impl SortedScope {
    fn by_id(&self) -> BTreeMap<&str, &Sorted> {
        todo!()
    }
}

impl Difference {
    fn add(&mut self, id: &str, change: Change) {
        todo!()
    }

    fn statements(&mut self, was: &SortedScope, now: &SortedScope) {
        todo!()
    }

    /// Only claims of the same statement can match, even where its row ties a shared ancestor.
    fn claims(&mut self, was: &SortedScope, now: &SortedScope, shared: &BTreeSet<&str>) {
        todo!()
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
