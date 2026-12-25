//! Task-local drafts. Only the host translates a worker's choices into stored tie rows.
mod inventory;

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Cell, FieldsSchema, Files, NodeKey, RepoEntry, RepoPath};
use fair_lang::Design;
use fair_project::{StatedTie, StatedTies};
use fair_ties::{CodeRole, TestReason, TieRole};
use serde::{Deserialize, Serialize};

/// Inspect or edit a task's draft. Repeated puts replace the same link. An incomplete batch retains valid new links.
#[derive(Clone, Debug, Default, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
pub struct Ties {
    /// List available nodes, statements, and items in the task grant.
    #[serde(default)]
    pub pending: bool,
    /// Dry run layer acceptance after staging valid edits, or check the saved draft alone. Valid links survive a layer refusal.
    #[serde(default)]
    pub preflight: bool,
    /// Copy the snapshot returned by pending when using short references.
    pub snapshot: Option<Cell>,
    /// Implementation item references mapped to design node references.
    #[serde(default)]
    pub bind: BTreeMap<Cell, Vec<Cell>>,
    /// Accept the named suggestions from pending.
    #[serde(default)]
    pub confirm: Vec<Cell>,
    /// Associate discovered tests with their statements.
    #[serde(default)]
    pub claim: Vec<Claim>,
    /// Repository paths to inspect for exact declared symbols.
    #[serde(default)]
    pub files: Vec<RepoPath>,
    /// Design nodes to inspect for testable IDs.
    #[serde(default)]
    pub nodes: Vec<Cell>,
    /// Relationships to add or correct.
    #[serde(default)]
    pub put: Vec<Binding>,
    /// Existing relationships that no longer hold.
    #[serde(default)]
    pub remove: Vec<TieTarget>,
    /// Cancel pending changes to these links, leaving the underlying table alone.
    #[serde(default)]
    pub forget: Vec<TieTarget>,
    /// Discard all pending edits before applying these changes.
    #[serde(default)]
    pub clear: bool,
}

/// One test can establish statements of several design nodes.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// Discovered test reference.
    pub test: Cell,
    /// Statement references from the same snapshot.
    pub exercises: Vec<Cell>,
    /// Why this test contributes coverage.
    pub tag: Tag,
    /// Describe what the assertions establish.
    pub why: Cell,
}

/// Identify a link without restating its rationale.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
pub struct TieTarget {
    /// Design name or key, or a dot for unassigned code.
    pub node: Cell,
    /// File or page heading, if any.
    pub place: Option<Cell>,
    /// Symbol, if any.
    pub item: Option<Cell>,
    /// The role of the link.
    #[schemars(with = "String")]
    pub role: TieRole,
}

/// The worker's judgement about why a test is needed.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    /// An edge case outside symbolic coverage.
    CornerCase,
    /// A choice between plausible behaviours.
    Decision,
    /// Other code depends on this behaviour.
    ReliedOn,
}

/// One relationship. The host supplies the canonical reason syntax.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum Binding {
    /// An implementation, optionally a whole file.
    Carries {
        /// Design node.
        node: Cell,
        /// File in the deliverable.
        file: Cell,
        /// Declared symbol.
        item: Option<Cell>,
    },
    /// Where the node belongs.
    Places {
        /// Design node.
        node: Cell,
        /// File in the deliverable.
        file: Cell,
        /// Declared symbol.
        item: Option<Cell>,
    },
    /// A test and the specific design statements it covers.
    Tests {
        /// Design node.
        node: Cell,
        /// Repository path for a test in another deliverable.
        file: Cell,
        /// Test symbol.
        item: Option<Cell>,
        /// Category.
        tag: Tag,
        /// Exact statement IDs from the nodes inventory.
        #[serde(default)]
        statements: Vec<Cell>,
        /// Free text, without tag or IDs.
        why: Cell,
    },
    /// A node without code, or code carrying no node.
    None {
        /// Design node or a dot for unassigned code.
        node: Cell,
        /// File for unassigned code.
        file: Option<Cell>,
        /// Symbol for unassigned code.
        item: Option<Cell>,
        /// Explanation.
        why: Cell,
    },
    /// A page heading.
    Page {
        /// Design node.
        node: Cell,
        /// Page heading.
        heading: Cell,
    },
    /// A verification artifact.
    Verifies {
        /// Design node.
        node: Cell,
        /// Artifact path.
        file: Cell,
        /// Artifact item.
        item: Option<Cell>,
    },
}

impl TieTarget {
    fn row(self) -> StatedTie {
        todo!()
    }
}

fn matches_link(left: &StatedTie, right: &StatedTie) -> bool {
    todo!()
}

fn forget(draft: &mut StatedTies, row: &StatedTie) {
    todo!()
}

fn test_reason(tag: Tag, ids: &[Cell], why: &Cell) -> Result<Cell, String> {
    todo!()
}

impl Binding {
    fn row<'a>(
        self,
        ids: impl FnOnce(&Cell) -> Result<BTreeSet<&'a str>, String>,
    ) -> Result<StatedTie, String> {
        todo!()
    }
}

impl Ties {
    /// Try the whole batch first. Only independent additions can be salvaged.
    /// Never clear or overwrite a prior choice as a side effect of a partial call.
    pub(crate) fn preview<E>(
        self,
        prior: &StatedTies,
        mut report: Vec<String>,
        errors: Vec<String>,
        mut apply: impl FnMut(Self, &mut Vec<String>) -> Result<Result<StatedTies, String>, E>,
    ) -> Result<Preview, E> {
        todo!()
    }

    fn recover<E>(
        additions: &[Binding],
        prior: &StatedTies,
        why: &str,
        mut errors: Vec<String>,
        apply: &mut impl FnMut(Self, &mut Vec<String>) -> Result<Result<StatedTies, String>, E>,
    ) -> Result<Preview, E> {
        todo!()
    }

    /// Resolve shorthand only when there is exactly one possible file in the grant.
    /// An explicit repository path always disambiguates crates with matching layouts.
    fn resolve_tests<'a>(
        &mut self,
        design: &Design,
        own: NodeKey,
        grant: &[RepoEntry],
        files: &dyn Files,
        ids: impl Fn(&Cell) -> Result<BTreeSet<&'a str>, String>,
    ) -> Result<(), String> {
        todo!()
    }

    pub(crate) fn edit(
        mut self,
        design: &Design,
        own: NodeKey,
        grant: &[RepoEntry],
        files: &dyn Files,
        mut draft: StatedTies,
        report: &mut Vec<String>,
    ) -> Result<StatedTies, String> {
        todo!()
    }
}

/// A draft is only offered for persistence when every change checks out.
pub enum Preview {
    /// Inspection or idempotent call.
    Unchanged(String),
    /// A worker-correctable preflight failure.
    Refused(String),
    /// All links resolve.
    Save(StatedTies, String),
    /// Valid links survive a layer refusal, which is returned to the worker.
    Blocked(StatedTies, String),
}

impl Preview {
    pub(crate) fn checked<E>(
        self,
        prior: &StatedTies,
        check: impl FnOnce(&StatedTies) -> Result<Result<String, String>, E>,
    ) -> Result<Self, E> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reasons_are_built_from_separate_choices() {
        todo!()
    }

    #[test]
    #[ignore = "scripts/replay-toolbox supplies historical inputs"]
    fn replay_worker_tie_rows() {
        todo!()
    }
}
