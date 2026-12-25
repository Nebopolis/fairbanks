use std::collections::BTreeSet;

use fair_base::{NodeKey, PartKey};
use fair_lang::{CheckCode, Design, Finding, Notes, Section};
use serde::{Deserialize, Serialize};

/// One finding's line on its node, with the spelling of its code, `word.code`, which a deliverable's check codes select it by.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Line {
    node: NodeKey,
    code: String,
    text: String,
}

/// The findings a design check reported that some deliverable would show, each kept as its report line without its place, on its node, with its code, in sorted order so equal findings are equal snapshots.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    lines: Vec<Line>,
}

/// What a read with no check results holds.
static NONE: Found = Found { lines: Vec::new() };

/// A deliverable that holds check codes, with the nodes and parts its sections state.
struct Showing {
    codes: BTreeSet<CheckCode>,
    nodes: BTreeSet<NodeKey>,
    parts: BTreeSet<PartKey>,
    own: PartKey,
}

/// Each deliverable of `design` that holds check codes, leaving out one whose coverage does not read, which the design check reports itself.
fn showing(design: &Design) -> Vec<Showing> {
    todo!()
}

impl Found {
    /// No finding at all, which a read without a check's results has.
    #[must_use]
    pub fn none() -> &'static Found {
        todo!()
    }

    /// Whether a deliverable of `design` that holds check codes is named by `parts` or has a section that states one of them.
    #[must_use]
    pub fn asked_of(design: &Design, parts: &BTreeSet<PartKey>) -> bool {
        todo!()
    }

    /// The findings of `findings` that a deliverable of `design` shows: its codes take the finding's code and its sections state the finding's node.
    #[must_use]
    pub fn of(design: &Design, findings: &[Finding]) -> Found {
        todo!()
    }

    /// Whether it holds no finding.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// The lines on `node` whose code one of `shows` takes, in sorted order.
    pub(crate) fn lines<'a>(
        &'a self,
        node: NodeKey,
        shows: &'a BTreeSet<CheckCode>,
    ) -> impl Iterator<Item = &'a str> {
        todo!()
    }
}
