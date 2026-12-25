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
        write!(f, "`{}` in `{}`", self.item, self.file)
    }
}

/// Formats up to [`MAX_SHOWN_VALID_IDS`] valid statement ids for `tied`.
fn write_valid_ids(f: &mut fmt::Formatter<'_>, tied: &str, valid: &[String]) -> fmt::Result {
    write!(f, "; valid statement ids of `{tied}`: ")?;
    let shown = valid.len().min(MAX_SHOWN_VALID_IDS);
    for (idx, id) in valid.iter().take(shown).enumerate() {
        if idx > 0 {
            f.write_str(", ")?;
        }
        write!(f, "`{id}`")?;
    }
    if valid.len() > shown {
        write!(f, " (+{} more)", valid.len() - shown)?;
    }
    Ok(())
}

impl fmt::Display for Misnamed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Misnamed::Unread(why) => write!(f, "{why}"),
            Misnamed::Nothing { tied, valid } => {
                write!(
                    f,
                    "its row of `{tied}` names no statement: write the ids of the statements of `{tied}` the test exercises in brackets after the tag, as `corner_case [<id> <id>]: <why>`"
                )?;
                write_valid_ids(f, tied, valid)
            }
            Misnamed::Unstated(node) => write!(
                f,
                "its row of `{node}` names no statement, and the design states none of `{node}` a test can name: tie the test to the node whose statement it exercises (a rule is its own node) and name that statement, or remove the test if the design states nothing it checks, since a crate test of the verify layer carries a statement"
            ),
            Misnamed::Stale { id, tied, valid } => {
                if valid.is_empty() {
                    write!(
                        f,
                        "it names `{id}`, which is no statement of the crate's design, and `{tied}` declares no statement a test may name: tie the test to the node whose statement it exercises (a rule is its own node) and name that statement, or remove the test if the design states nothing it checks"
                    )
                } else {
                    write!(
                        f,
                        "it names `{id}`, which is no statement of the crate's design: drop it, or write the id the statement has now"
                    )?;
                    write_valid_ids(f, tied, valid)
                }
            }
            Misnamed::HostReads { id, tied, valid } => {
                if valid.is_empty() {
                    write!(
                        f,
                        "it names `{id}`, a fact the host reads from the code and checks itself, and `{tied}` declares no statement a test may name: tie the test to the node whose statement it exercises (a rule is its own node) and name that statement, or remove the test if the design states nothing it checks"
                    )
                } else {
                    write!(
                        f,
                        "it names `{id}`, a fact the host reads from the code and checks itself, which a test does not restate: name the behaviour the test exercises instead"
                    )?;
                    write_valid_ids(f, tied, valid)
                }
            }
            Misnamed::OfAnother { id, node, tied } => write!(
                f,
                "its row of `{tied}` names `{id}`, a statement of `{node}`: name it on a `tests` row of `{node}`"
            ),
        }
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
        if !tie.role().tests() {
            return None;
        }
        let node = tie.node()?;
        let file = tie.file()?.path.clone();
        let (ids, faults) = Self::names(design, statements, tie, node);
        let Some(item) = tie.item() else {
            return Some(TestBinding::MissingItem {
                node,
                file,
                ids,
                faults,
            });
        };
        let test = CrateTest {
            file,
            item: item.to_string(),
        };
        self.faults
            .extend(faults.into_iter().map(|fault| (test.clone(), fault)));
        for id in &ids {
            self.by.entry(id.clone()).or_default().insert(test.clone());
            self.of.entry(test.clone()).or_default().insert(id.clone());
        }
        Some(TestBinding::Item {
            node,
            test,
            ids,
            contents: row
                .and_then(fair_ties::ResolvedRow::item)
                .map(|item| item.contents()),
            stamped: row.is_some_and(|r| r.stamp().is_some()),
            problem: row
                .and_then(fair_ties::ResolvedRow::fallen)
                .map(ToString::to_string),
        })
    }

    fn names(
        design: &Design,
        for_tests: &BTreeMap<&str, (&DerivedObligation, ForTests)>,
        tie: &Tie,
        tied: NodeKey,
    ) -> (BTreeSet<String>, Vec<Misnamed>) {
        let mut valid = BTreeSet::new();
        let mut faults = Vec::new();
        let shown = |key: NodeKey| design.shown(key).to_string();
        let ids = match tie.test_statements() {
            Ok(ids) => ids,
            Err(why) => {
                faults.push(Misnamed::Unread(why));
                return (valid, faults);
            }
        };
        let mut cached_valid: Option<Vec<String>> = None;
        let mut valid_for_tied = || {
            cached_valid
                .get_or_insert_with(|| {
                    let mut admitted = Vec::new();
                    for (id, (statement, ask)) in for_tests {
                        if !statement
                            .key
                            .is_none_or(|key| design.declared_in(key, tied))
                        {
                            continue;
                        }
                        if *ask == ForTests::Admitted {
                            admitted.push((*id).to_owned());
                        }
                    }
                    admitted
                })
                .clone()
        };
        if ids.is_empty() {
            let valid = valid_for_tied();
            let fault = if valid.is_empty() {
                Misnamed::Unstated(shown(tied))
            } else {
                Misnamed::Nothing {
                    tied: shown(tied),
                    valid,
                }
            };
            faults.push(fault);
        }
        for id in ids {
            let fault = match for_tests.get(id) {
                None => Misnamed::Stale {
                    id: id.to_owned(),
                    tied: shown(tied),
                    valid: valid_for_tied(),
                },
                Some((_, ForTests::HostReads)) => Misnamed::HostReads {
                    id: id.to_owned(),
                    tied: shown(tied),
                    valid: valid_for_tied(),
                },
                Some((statement, _))
                    if !statement
                        .key
                        .is_none_or(|key| design.declared_in(key, tied)) =>
                {
                    Misnamed::OfAnother {
                        id: id.to_owned(),
                        node: statement.node.clone(),
                        tied: shown(tied),
                    }
                }
                Some(_) => {
                    valid.insert(id.to_owned());
                    continue;
                }
            };
            faults.push(fault);
        }
        (valid, faults)
    }
}

/// Whether the negative of id `id` is of no statement, such as a `private_exports` one, which the
/// oracle stage ties as its suite holds it.
pub(crate) fn of_no_statement(id: &str) -> bool {
    Check::of_negative(id).is_none()
}

impl Check {
    /// The check of the target that would hold a statement of `kind`, none where no check does.
    pub(crate) fn of(kind: ObligationKind) -> Option<Check> {
        match kind {
            ObligationKind::OpaqueType => Some(Check::OpaqueNegative),
            ObligationKind::MustUse => Some(Check::MustUseNegative),
            ObligationKind::RejectContract => Some(Check::RejectProbe),
            ObligationKind::RestrictContract => Some(Check::Boundary),
            ObligationKind::ConstValue
            | ObligationKind::MachineTransition
            | ObligationKind::CostContract
            | ObligationKind::ClockContract
            | ObligationKind::LoadContract
            | ObligationKind::StoreContract
            | ObligationKind::ProcessContract
            | ObligationKind::LockContract
            | ObligationKind::WorldContract
            | ObligationKind::Branch
            | ObligationKind::Law
            | ObligationKind::Contract
            | ObligationKind::Invariant
            | ObligationKind::Refinement
            | ObligationKind::ConstantSide => None,
        }
    }

    /// Whether it holds that code outside the crate must not compile, which a compile-fail check
    /// of the acceptance of agent-written tests holds too.
    fn compile_fails(self) -> bool {
        match self {
            Check::OpaqueNegative | Check::RejectProbe => true,
            Check::MustUseNegative | Check::Boundary => false,
        }
    }

    /// The check of the target that the negative of id `id` is a case of, none for a negative of
    /// no statement, such as a `private_exports` one.
    fn of_negative(id: &str) -> Option<Check> {
        [
            ("opaque:", Check::OpaqueNegative),
            ("must_use:", Check::MustUseNegative),
            ("reject:", Check::RejectProbe),
        ]
        .into_iter()
        .find_map(|(prefix, check)| id.starts_with(prefix).then_some(check))
    }
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Check::OpaqueNegative => {
                "the static `opaque:` negative the judge runs over the crate's exports"
            }
            Check::MustUseNegative => {
                "the static `must_use:` negative the judge runs over the crate's exports"
            }
            Check::RejectProbe => "the compile-fail probe of the reject that the judge runs",
            Check::Boundary => {
                "the `boundaries.tsv` check of the calls into the code that carries it"
            }
        })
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
    let code = CodeScope::named(design, deliverable)?;
    let (statements, rules) = design.sort_deliverable(&code.nodes);
    let agreement = code.agreement(design, ties, &statements);
    let carries = TieRole::code(CodeRole::CARRIES);
    let ops: BTreeMap<String, Vec<(String, NodeKey)>> = (statements.iter())
        .filter_map(|sorted| Some((sorted.statement.id.clone(), law_ops(design, sorted)?)))
        .collect();
    Ok(SortedScopes([SortedScope {
        tied: (statements.iter())
            .map(|sorted| {
                let id = &sorted.statement.id;
                let read = ops.get(id).into_iter().flatten().map(|(_, key)| *key);
                let mut items: Vec<fair_accept::ItemPath> = Vec::new();
                for item in (sorted.statement.key.into_iter().chain(read))
                    .flat_map(|key| ties.of_node(key))
                    .filter(|row| row.tie().role() == carries)
                    .filter_map(|row| fair_accept::item_path(&row.item()?))
                {
                    if !items.contains(&item) {
                        items.push(item);
                    }
                }
                (id.clone(), items)
            })
            .collect(),
        ops: (ops.into_iter())
            .map(|(id, ops)| (id, ops.into_iter().map(|(path, _)| path).collect()))
            .collect(),
        dependencies: statements
            .iter()
            .map(|sorted| {
                (
                    sorted.statement.id.clone(),
                    design.statement_dependencies(sorted),
                )
            })
            .collect(),
        difference: None,
        covered: !agreement.scopes.is_empty(),
        dir: code.dir,
        statements,
        rules,
        agreement,
    }]))
}

/// Each op of the scope's code a law reads, by its path and key, from the names its row lists;
/// none where the statement is no law.
fn law_ops(design: &Design, sorted: &Sorted) -> Option<Vec<(String, NodeKey)>> {
    if sorted.statement.kind != ObligationKind::Law {
        return None;
    }
    let ops = (sorted.names.iter())
        .filter(|named| named.standing == Standing::Carried)
        .filter_map(|named| {
            let path: NodePath = named.path.parse().ok()?;
            let key = design.resolve(&NodeName::from(path)).ok()?;
            let kind = design.node(key)?.kind;
            (kind.is_called() || kind.is_op()).then(|| (named.path.clone(), key))
        })
        .collect();
    Some(ops)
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
        let [scope] = &self.0;
        (scope.statements.iter())
            .map(|sorted| {
                let statement = &sorted.statement;
                fair_accept::Statement {
                    id: statement.id.clone(),
                    text: statement.text(),
                    class: sorted.class.to_string(),
                    obligation: statement.kind.to_string(),
                    compile_fail: Check::of(statement.kind).is_some_and(Check::compile_fails),
                    cost: statement.kind == ObligationKind::CostContract,
                    fingerprint: statement.fingerprint().word().to_string(),
                    tied: scope.tied.get(&statement.id).cloned().unwrap_or_default(),
                }
            })
            .collect()
    }

    /// The node each statement of [`SortedScopes::statements`] is of, and the paths of the ops it
    /// reads where it is a law, in its order.
    fn nodes(&self) -> Vec<(Option<NodeKey>, Option<Vec<String>>)> {
        let [scope] = &self.0;
        (scope.statements.iter())
            .map(|sorted| {
                let ops = scope.ops.get(&sorted.statement.id).cloned();
                (sorted.statement.key, ops)
            })
            .collect()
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
    let sorted = match sort_statements(design, ties, dir.path_text()) {
        Ok(sorted) => sorted,
        Err(NoAccount::Unread(error)) => return Err(error),
        Err(NoAccount::Unnamed { .. } | NoAccount::Ambiguous { .. }) => return Ok(Vec::new()),
    };
    Ok((sorted.statements().into_iter())
        .zip(sorted.nodes())
        .map(|(statement, (node, ops))| Taken {
            statement,
            node: node.unwrap_or(code),
            ops,
        })
        .collect())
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
        !matches!(self, Self::Item { problem: None, .. })
    }
}

impl fmt::Display for TestBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Item {
                node,
                test,
                problem,
                ..
            } => writeln!(
                f,
                "binding\t{node}\t{}\t{}\t{}",
                test.file,
                test.item,
                problem.as_deref().unwrap_or("item found")
            ),
            Self::MissingItem {
                node,
                file,
                ids,
                faults,
            } => {
                writeln!(f, "binding\t{node}\t{file}\tno test item named")?;
                for id in ids {
                    writeln!(f, "unbound\t{id}\t{file}")?;
                }
                for fault in faults {
                    writeln!(f, "invalid claim\t{file}\t{fault}")?;
                }
                Ok(())
            }
        }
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
        if code.ties_only {
            return Self::default();
        }
        let mut claims = Named::default();
        let bindings: Vec<_> = ties
            .of_deliverable(code.key)
            .filter_map(|row| claims.record(design, statements, row.tie(), Some(&row)))
            .collect();
        let invalid = !claims.faults.is_empty() || bindings.iter().any(TestBinding::invalid);
        Self {
            invalid,
            claims,
            bindings,
        }
    }
}

impl CodeScope {
    pub(crate) fn agreement<'a>(
        &self,
        design: &Design,
        ties: &TiesAt,
        statements: impl IntoIterator<Item = &'a Sorted>,
    ) -> Agreement {
        let mut scopes = BTreeMap::new();
        let mut by_node: BTreeMap<NodeKey, BTreeSet<NodeKey>> = BTreeMap::new();
        for (verify, dir, adapters) in verification_scopes(design) {
            let mut intersects = false;
            for &node in &self.nodes {
                if design
                    .part(&PartKey::Section(node))
                    .is_some_and(|part| design.holds_part(verify, part))
                {
                    by_node.entry(node).or_default().insert(verify.key);
                    intersects = true;
                }
            }
            if intersects {
                scopes.insert(verify.key, DeclaredScope { dir, adapters });
            }
        }
        let mut requirements = BTreeMap::new();
        let mut for_tests = BTreeMap::new();
        for sorted in statements {
            let statement = &sorted.statement;
            let eligibility = if statement.kind.is_test_nameable() {
                ForTests::Admitted
            } else {
                ForTests::HostReads
            };
            for_tests.insert(statement.id.as_str(), (statement, eligibility));
            if sorted.class == Class::Design {
                continue;
            }
            let node = sorted.statement.key;
            let scopes = node
                .and_then(|key| by_node.get(&key))
                .cloned()
                .unwrap_or_default();
            requirements.insert(sorted.statement.id.clone(), Assignment { node, scopes });
        }
        let required = requirements.len();
        let assigned = requirements
            .values()
            .filter(|row| !row.scopes.is_empty())
            .count();
        let status = if self.ties_only {
            ScopeStatus::TiesOnly
        } else if self.nodes.is_empty() {
            ScopeStatus::EmptyScope
        } else if for_tests.is_empty() {
            ScopeStatus::NoStatements
        } else if required == 0 {
            ScopeStatus::DesignOnly
        } else if assigned < required {
            ScopeStatus::Failed
        } else {
            ScopeStatus::Matched
        };
        Agreement {
            tests: TestClaims::of(self, design, ties, &for_tests),
            code: self.key,
            status,
            required,
            assigned,
            scopes,
            requirements,
        }
    }
}

impl fmt::Display for Agreement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = match self.status {
            ScopeStatus::TiesOnly => "excluded (ties_only)",
            ScopeStatus::EmptyScope => "empty code scope",
            ScopeStatus::NoStatements => "no extracted statements",
            ScopeStatus::DesignOnly => "design only",
            ScopeStatus::Failed => "failed",
            ScopeStatus::Matched => "matched",
        };
        writeln!(
            f,
            "agreement\t{status}\t{} required\t{} assigned\t{} uncovered\tcode {}",
            self.required,
            self.assigned,
            self.required - self.assigned,
            self.code
        )?;
        for (key, scope) in &self.scopes {
            write!(f, "scope\t{key}\t{}", scope.dir)?;
            for adapter in &scope.adapters {
                write!(f, "\tadapter {adapter}")?;
            }
            writeln!(f)?;
        }
        // The uncovered rows and invalid claims come before the rows that stand.
        let (uncovered, assigned): (Vec<_>, Vec<_>) =
            (self.requirements.iter()).partition(|(_, assignment)| assignment.scopes.is_empty());
        for (id, assignment) in uncovered {
            write!(f, "uncovered\t{id}\tno verification scope")?;
            assignment.write_node(f)?;
        }
        self.tests.write_faults(f)?;
        for (id, assignment) in assigned {
            write!(f, "assigned\t{id}")?;
            for key in &assignment.scopes {
                write!(f, "\t{key}")?;
            }
            assignment.write_node(f)?;
        }
        self.tests.write_standing(f)
    }
}

impl Assignment {
    /// The end of its row: the node that states it, where one does.
    fn write_node(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(node) = self.node {
            write!(f, "\tnode {node}")?;
        }
        writeln!(f)
    }
}

impl TestClaims {
    /// The line that counts its rows and says whether they hold, then the lines of the claims
    /// that do not.
    fn write_faults(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.bindings.is_empty() {
            let status = if self.invalid { "invalid" } else { "named" };
            writeln!(
                f,
                "test claims\t{status}\t{} rows\texecution unknown",
                self.bindings.len()
            )?;
        }
        for binding in (self.bindings.iter()).filter(|binding| binding.invalid()) {
            write!(f, "{binding}")?;
        }
        for (test, fault) in &self.claims.faults {
            writeln!(f, "invalid claim\t{test}\t{fault}")?;
        }
        Ok(())
    }

    /// The lines of the claims that hold.
    fn write_standing(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for binding in (self.bindings.iter()).filter(|binding| !binding.invalid()) {
            write!(f, "{binding}")?;
        }
        for (id, tests) in &self.claims.by {
            for test in tests {
                writeln!(f, "claim\t{id}\t{test}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for SortedScopes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [scope] = &self.0;
        writeln!(f, "{}", scope.dir)?;
        write!(f, "{}", scope.agreement)?;
        if let Some(difference) = &scope.difference {
            write!(f, "{difference}")?;
        }
        write!(f, "{}", scope.rules)?;
        writeln!(f, "{}", Sorted::COLUMNS)?;
        let mut by_class: BTreeMap<Class, usize> = BTreeMap::new();
        for statement in &scope.statements {
            writeln!(f, "{statement}")?;
            *by_class.entry(statement.class).or_insert(0) += 1;
        }
        let count = |class| by_class.get(&class).copied().unwrap_or(0);
        write!(
            f,
            "summary: {} statements: {} surface, {} private, {} design",
            scope.statements.len(),
            count(Class::Surface),
            count(Class::Private),
            count(Class::Design)
        )?;
        // A statement the walk does not sort is counted apart from the three classes.
        for (class, count) in by_class.iter().filter(|(class, _)| !class.sorted()) {
            write!(f, "; {count} {class}")?;
        }
        writeln!(f)
    }
}

/// The finding of each code deliverable of `design` that no `deliver.verify` covers and whose
/// scope holds a statement, at the line that declares it, read from the design alone.
pub(crate) fn unverified_crates(design: &Design) -> Vec<StatedFinding<FindingCites>> {
    let unverified = unverified_code(design);
    if unverified.is_empty() {
        return Vec::new();
    }
    let derived = design.derived_obligations(&BTreeSet::new());
    (unverified.into_iter())
        .filter_map(|(at, dir, nodes)| {
            let held = (derived.iter()).filter(|one| one.key.is_some_and(|key| nodes.contains(&key)));
            let statements = held.count();
            if statements == 0 {
                return None;
            }
            let text = format!(
                "the crate `{}`: {statements} statements, none held: no `deliver.verify` covers the crate, so no carry writes or runs a check of it; a `deliver.verify` whose `covers` reaches the crate would check it",
                dir.path_text(),
            );
            let subject = format!("unverified:{}", dir.path_text());
            Some(StatedFinding::new(
                VerifyFinding::UnverifiedCrate.declared(),
                StatedAt::At(at),
                StatedSubject::row(verdict_row_key(&subject)),
                fair_base::said!(text.as_str()),
            ))
        })
        .collect()
}

/// The finding of each `deliver.verify` of `design` that still sets the retired `rust_tests`, at
/// the line that declares it.
pub(crate) fn retired_rust_tests(design: &Design) -> Vec<StatedFinding<FindingCites>> {
    (verification_scopes(design))
        .filter(|(verify, _, _)| verify.truth_of(&RUST_TESTS.name))
        .map(|(verify, dir, _)| {
            let text = format!(
                "the verify `{}` sets `rust_tests`, which no longer generates any test: set `accepted_tests` to have agents write the tests of each crate it covers",
                dir.path_text(),
            );
            let subject = format!("rust_tests_retired:{}", dir.path_text());
            StatedFinding::new(
                VerifyFinding::RustTestsRetired.declared(),
                StatedAt::At(verify.at.clone()),
                StatedSubject::row(verdict_row_key(&subject)),
                fair_base::said!(text.as_str()),
            )
        })
        .collect()
}

impl fmt::Display for NoAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (asked, known) = match self {
            NoAccount::Unnamed { asked, known } => (asked, known),
            NoAccount::Ambiguous { asked, folders } => {
                let choices = folders.iter().map(RepoDir::path_text).collect::<Vec<_>>();
                return write!(
                    f,
                    "more than one code deliverable matches `{asked}`, specify a unique folder from {}",
                    choices.join(", ")
                );
            }
            NoAccount::Unread(why) => {
                return write!(f, "a file of the verify that covers it did not read: {why}");
            }
        };
        write!(
            f,
            "no code deliverable `{asked}` is available for this report"
        )?;
        if known.is_empty() {
            return f.write_str(", and no other code folders are available");
        }
        let known: Vec<String> = (known.iter())
            .map(|dir| format!("{dir} ({})", slug_of_dir(dir)))
            .collect();
        write!(f, "; those it has: {}", known.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use fair_lang::ObligationKind;

    use super::{Check, MAX_SHOWN_VALID_IDS, Misnamed};

    #[test]
    fn check_of_matches_obligation_kind_is_test_nameable_for_every_variant() {
        let all = [
            ObligationKind::OpaqueType,
            ObligationKind::MachineTransition,
            ObligationKind::CostContract,
            ObligationKind::ClockContract,
            ObligationKind::LoadContract,
            ObligationKind::StoreContract,
            ObligationKind::ProcessContract,
            ObligationKind::LockContract,
            ObligationKind::WorldContract,
            ObligationKind::MustUse,
            ObligationKind::RejectContract,
            ObligationKind::RestrictContract,
            ObligationKind::Branch,
            ObligationKind::Law,
            ObligationKind::Contract,
            ObligationKind::Invariant,
            ObligationKind::Refinement,
            ObligationKind::ConstantSide,
            ObligationKind::ConstValue,
        ];
        for kind in all {
            assert_eq!(
                Check::of(kind).is_none(),
                kind.is_test_nameable(),
                "Check::of and ObligationKind::is_test_nameable must agree for {kind:?}"
            );
        }
    }

    #[test]
    fn misnamed_display_caps_valid_ids_at_max_shown() {
        let valid: Vec<String> = (0..(MAX_SHOWN_VALID_IDS + 3))
            .map(|i| format!("branch:demo.op@{i}"))
            .collect();
        let shown = Misnamed::Stale {
            id: "branch:demo.bad".to_owned(),
            tied: "demo.op".to_owned(),
            valid,
        }
        .to_string();
        assert!(shown.contains("`branch:demo.op@0`"), "{shown}");
        assert!(shown.contains("(+3 more)"), "{shown}");
        assert!(
            !shown.contains(&format!("`branch:demo.op@{MAX_SHOWN_VALID_IDS}`")),
            "{shown}"
        );
    }
}
