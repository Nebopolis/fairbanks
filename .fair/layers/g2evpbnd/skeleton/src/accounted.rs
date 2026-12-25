mod difference;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use fair_base::{
    InDeliverable, NodeKey, NodePath, PartKey, RepoDir, ShortHash, StatedAt, StatedFinding,
    StatedSubject, Word as _,
};
use fair_lang::{
    Class, DerivedObligation, Design, FindingCites, NodeName, ObligationKind, RuleInventory,
    Sorted, Standing,
};
use fair_layer::LayerError;
use fair_rust_tests::slug_of_dir;
use fair_ties::{CodeRole, Tie, TieRole, TiesAt};
use serde::Serialize;

use crate::oracle::verdict_row_key;
use crate::target::{CodeScope, RUST_TESTS, VerifyFinding, unverified_code, verification_scopes};

/// A check of the target that holds a statement the oracle writes no check for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Check {
    /// The static `opaque:` negative, which the judge runs over the crate's exports.
    OpaqueNegative,
    /// The static `must_use:` negative, which the judge runs over the crate's exports.
    MustUseNegative,
    /// The compile-fail probe of a reject, which the judge runs.
    RejectProbe,
    /// The `boundaries.tsv` check of the calls into the code that carries the node.
    Boundary,
}

/// What a crate test's `tests` row may name of a statement of the set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForTests {
    /// A test that exercises it may name it.
    Admitted,
    /// What the code is, which the host reads from the code and checks itself.
    HostReads,
}

/// One crate test: its file in the crate and its item.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct CrateTest {
    /// Its file, in the crate.
    pub(crate) file: InDeliverable,
    /// Its item, as its row names it.
    pub(crate) item: String,
}

/// What the `tests` rows of one crate's tests name, read against its account
/// ([`CrateAccount::named`]). A row is a claim: nothing yet checks that its test exercises what
/// it names.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Named {
    /// Each statement some row names, by its id, with the tests whose rows name it.
    by: BTreeMap<String, BTreeSet<CrateTest>>,
    /// Each test some row names a statement of, with the statements its rows name: `by` read the
    /// other way, so it is not written out again.
    #[serde(skip)]
    of: BTreeMap<CrateTest, BTreeSet<String>>,
    /// Each row that names what it may not, with its test, in the rows' order.
    faults: Vec<(CrateTest, Misnamed)>,
}

/// Maximum number of valid statement IDs shown inline in a `Misnamed` refusal.
const MAX_SHOWN_VALID_IDS: usize = 12;

/// What a `tests` row names that it may not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Misnamed {
    /// Its reason does not read: no tag, or a bracket of ids that does not read.
    Unread(fair_ties::UnreadNames),
    /// It names no statement of the node it ties, by the node, with the valid ids declared in it.
    Nothing {
        /// The node the row ties.
        tied: String,
        /// Valid test-nameable statement ids declared in `tied`.
        #[serde(skip)]
        valid: Vec<String>,
    },
    /// It names no statement, and the node it ties, by the node, holds none a test may name.
    Unstated(String),
    /// An id the set does not hold, with the node the row ties and its valid statement ids.
    Stale {
        /// The invalid id named by the row.
        id: String,
        /// The node the row ties.
        tied: String,
        /// Valid test-nameable statement ids declared in `tied`.
        #[serde(skip)]
        valid: Vec<String>,
    },
    /// A statement the host reads from the code and checks itself, with the tied node and its valid ids.
    HostReads {
        /// The host-read id named by the row.
        id: String,
        /// The node the row ties.
        tied: String,
        /// Valid test-nameable statement ids declared in `tied`.
        #[serde(skip)]
        valid: Vec<String>,
    },
    /// A statement of a node the row does not tie or hold.
    OfAnother {
        /// The statement's id.
        id: String,
        /// The node it is a statement of.
        node: String,
        /// The node the row ties.
        tied: String,
    },
}

impl fmt::Display for CrateTest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Formats up to [`MAX_SHOWN_VALID_IDS`] valid statement ids for `tied`.
fn write_valid_ids(f: &mut fmt::Formatter<'_>, tied: &str, valid: &[String]) -> fmt::Result {
    todo!()
}

impl fmt::Display for Misnamed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl Named {
    /// A row may name both a valid and a stale statement. Keep both answers,
    /// even when the row names a whole file and no test can take its claims.
    fn record(
        &mut self,
        design: &Design,
        statements: &BTreeMap<&str, (&DerivedObligation, ForTests)>,
        tie: &Tie,
        row: Option<&fair_ties::ResolvedRow<'_>>,
    ) -> Option<TestBinding> {
        todo!()
    }

    fn names(
        design: &Design,
        for_tests: &BTreeMap<&str, (&DerivedObligation, ForTests)>,
        tie: &Tie,
        tied: NodeKey,
    ) -> (BTreeSet<String>, Vec<Misnamed>) {
        todo!()
    }
}

/// Whether the negative of id `id` is of no statement, such as a `private_exports` one, which the
/// oracle stage ties as its suite holds it.
pub(crate) fn of_no_statement(id: &str) -> bool {
    todo!()
}

impl Check {
    /// The check of the target that would hold a statement of `kind`, none where no check does.
    pub(crate) fn of(kind: ObligationKind) -> Option<Check> {
        todo!()
    }

    /// Whether it holds that code outside the crate must not compile, which a compile-fail check
    /// of the acceptance of agent-written tests holds too.
    fn compile_fails(self) -> bool {
        todo!()
    }

    /// The check of the target that the negative of id `id` is a case of, none for a negative of
    /// no statement, such as a `private_exports` one.
    fn of_negative(id: &str) -> Option<Check> {
        todo!()
    }
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Why a code deliverable cannot be reported.
#[derive(Debug)]
pub enum NoAccount {
    /// No code deliverable in the requested report is named so.
    Unnamed {
        /// What was asked for.
        asked: String,
        /// The available code folders.
        known: Vec<RepoDir>,
    },
    /// More than one code deliverable matches the request.
    Ambiguous {
        /// What was asked for.
        asked: String,
        /// Folders with the requested slug.
        folders: Vec<RepoDir>,
    },
    /// A file of the `deliver.verify` that covers it did not read.
    Unread(LayerError),
}

/// Each statement of the whole code deliverable with its class and declared verification scopes.
/// The test claims come from the revision's `ties`. They do not affect the statement set.
///
/// # Errors
/// The folder or slug does not name one code deliverable.
pub fn sort_statements(
    design: &Design,
    ties: &TiesAt,
    deliverable: &str,
) -> Result<SortedScopes, NoAccount> {
    todo!()
}

/// Each op of the scope's code a law reads, by its path and key, from the names its row lists;
/// none where the statement is no law.
fn law_ops(design: &Design, sorted: &Sorted) -> Option<Vec<(String, NodeKey)>> {
    todo!()
}

/// A code deliverable's statements, counted once across all declared verification scopes.
#[derive(Debug, Serialize)]
pub struct SortedScopes([SortedScope; 1]);

impl SortedScopes {
    /// Each statement as the acceptance of agent-written tests takes it: its id, its text, class
    /// and kind, its fingerprint, and the items its node's `carries` rows resolve to, with a law's
    /// the items the `carries` rows of the ops it reads resolve to.
    #[must_use]
    pub fn statements(&self) -> Vec<fair_accept::Statement> {
        todo!()
    }

    /// The node each statement of [`SortedScopes::statements`] is of, and the paths of the ops it
    /// reads where it is a law, in its order.
    fn nodes(&self) -> Vec<(Option<NodeKey>, Option<Vec<String>>)> {
        todo!()
    }
}

/// A statement as the acceptance of agent-written tests takes it, with the node it is of and,
/// where it is a law, the paths of the ops of the crate's code it reads.
pub(crate) struct Taken {
    pub(crate) statement: fair_accept::Statement,
    pub(crate) node: NodeKey,
    pub(crate) ops: Option<Vec<String>>,
}

/// Each statement of the code deliverable `code`, whose folder is `dir`, as the acceptance of
/// agent-written tests takes it, of its node, or of `code` where it names none.
///
/// # Errors
/// A file of the `deliver.verify` that covers it does not read.
pub(crate) fn statements_of(
    design: &Design,
    ties: &TiesAt,
    code: NodeKey,
    dir: &RepoDir,
) -> Result<Vec<Taken>, LayerError> {
    todo!()
}

/// The sorted statements of one scope.
#[derive(Debug, Serialize)]
struct SortedScope {
    /// The code deliverable's folder.
    dir: RepoDir,
    /// Whether a `deliver.verify`'s `covers` reaches the crate.
    covered: bool,
    statements: Vec<Sorted>,
    /// The items each statement's node's `carries` rows resolve to, and a law's ops', by the
    /// statement's id, since `Sorted` is the language's and the ties are read only while sorting.
    #[serde(skip)]
    tied: BTreeMap<String, Vec<fair_accept::ItemPath>>,
    /// The paths of the ops of the scope's code each law reads, by the law's id.
    #[serde(skip)]
    ops: BTreeMap<String, Vec<String>>,
    #[serde(skip)]
    dependencies: BTreeMap<String, BTreeMap<NodeKey, ShortHash>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    difference: Option<difference::Difference>,
    rules: RuleInventory,
    agreement: Agreement,
}

/// Assignment to a declared scope is independent of binding, rendering and execution.
#[derive(Debug, Serialize)]
pub(crate) struct Agreement {
    code: NodeKey,
    status: ScopeStatus,
    required: usize,
    assigned: usize,
    scopes: BTreeMap<NodeKey, DeclaredScope>,
    requirements: BTreeMap<String, Assignment>,
    tests: TestClaims,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum ScopeStatus {
    TiesOnly,
    EmptyScope,
    NoStatements,
    DesignOnly,
    Failed,
    Matched,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct DeclaredScope {
    dir: RepoDir,
    adapters: BTreeSet<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Assignment {
    node: Option<NodeKey>,
    scopes: BTreeSet<NodeKey>,
}

/// The source of a test claim and whether the revision contains the named item.
/// Even a resolved item may be disabled or fail to exercise the claim.
#[derive(Debug, Serialize)]
#[serde(tag = "binding", rename_all = "snake_case")]
enum TestBinding {
    Item {
        node: NodeKey,
        #[serde(flatten)]
        test: CrateTest,
        #[serde(skip)]
        ids: BTreeSet<String>,
        #[serde(skip)]
        contents: Option<fair_code::ItemContents>,
        #[serde(skip)]
        stamped: bool,
        problem: Option<String>,
    },
    MissingItem {
        node: NodeKey,
        file: InDeliverable,
        ids: BTreeSet<String>,
        faults: Vec<Misnamed>,
    },
}

impl TestBinding {
    fn invalid(&self) -> bool {
        todo!()
    }
}

impl fmt::Display for TestBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Whether the revision can account for the claims its test rows make.
/// No row is evidence that the test ran.
#[derive(Debug, Default, Serialize)]
struct TestClaims {
    invalid: bool,
    claims: Named,
    bindings: Vec<TestBinding>,
}

impl TestClaims {
    fn of(
        code: &CodeScope,
        design: &Design,
        ties: &TiesAt,
        statements: &BTreeMap<&str, (&DerivedObligation, ForTests)>,
    ) -> Self {
        todo!()
    }
}

impl CodeScope {
    pub(crate) fn agreement<'a>(
        &self,
        design: &Design,
        ties: &TiesAt,
        statements: impl IntoIterator<Item = &'a Sorted>,
    ) -> Agreement {
        todo!()
    }
}

impl fmt::Display for Agreement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl Assignment {
    /// The end of its row: the node that states it, where one does.
    fn write_node(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl TestClaims {
    /// The line that counts its rows and says whether they hold, then the lines of the claims
    /// that do not.
    fn write_faults(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }

    /// The lines of the claims that hold.
    fn write_standing(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl fmt::Display for SortedScopes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// The finding of each code deliverable of `design` that no `deliver.verify` covers and whose
/// scope holds a statement, at the line that declares it, read from the design alone.
pub(crate) fn unverified_crates(design: &Design) -> Vec<StatedFinding<FindingCites>> {
    todo!()
}

/// The finding of each `deliver.verify` of `design` that still sets the retired `rust_tests`, at
/// the line that declares it.
pub(crate) fn retired_rust_tests(design: &Design) -> Vec<StatedFinding<FindingCites>> {
    todo!()
}

impl fmt::Display for NoAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use fair_lang::ObligationKind;

    use super::{Check, MAX_SHOWN_VALID_IDS, Misnamed};

    #[test]
    fn check_of_matches_obligation_kind_is_test_nameable_for_every_variant() {
        todo!()
    }

    #[test]
    fn misnamed_display_caps_valid_ids_at_max_shown() {
        todo!()
    }
}
