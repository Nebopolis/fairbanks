//! Crate-level budgeted test plans (`plan.tsv`): a compact set of behavioral test intents linked
//! to design statements as staling vocabulary rather than per-statement obligations, with explicit
//! support for adopted-crate retained tests and bounded post-body revision.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::PathBuf;
use std::str::FromStr;

use fair_base::Unparsed;
use fair_form::{Format, Print, Printer, Printout, Raw};

use crate::table::{entries, escape, fields, unescape};
use crate::{ItemPath, Statement, TestId, TestTarget, Unrecorded};

/// The version header of `plan.tsv`.
const HEADER: &str = "# fair-plan 1";
/// Prefix of the metadata line carrying crate budget, revision, and review state.
const META_PREFIX: &str = "# meta\t";
/// Column header comment written below the metadata line.
const COLUMNS: &str = "# kind\tid\tstatus\tplacement\tstatements\titems\ttests\tsummary";
/// Placeholder cell for unused columns on deferral rows.
const EMPTY_CELL: &str = "-";

/// Maximum post-body plan revisions allowed after the initial plan (0 = initial, 1 = revised).
pub const MAX_PLAN_REVISIONS: u8 = 1;

/// Computes a bounded default test budget for a crate given its design statement count and the
/// number of incumbent tests already present in an adopted crate.
///
/// Fresh crates (`existing_tests == 0`) target a compact suite proportional to the design surface
/// (at least 6, at most 36). Adopted crates preserve headroom for incumbent tests while leaving
/// room for targeted gap tests without forcing rewrites.
#[must_use]
pub fn default_budget(statements: usize, existing_tests: usize) -> usize {
    let design_cap = (statements / 2).clamp(6, 36);
    if existing_tests == 0 {
        design_cap
    } else {
        let gap_headroom = (statements / 6).clamp(4, 16);
        existing_tests.saturating_add(gap_headroom).max(design_cap)
    }
}

/// Stamps the current fingerprints of `ids` from `statements`; IDs absent from `statements` are
/// omitted.
#[must_use]
pub fn stamp_statements<'a>(
    ids: impl IntoIterator<Item = &'a str>,
    statements: &[Statement],
) -> BTreeMap<String, String> {
    let by_id = current_fingerprints(statements);
    let mut stamped = BTreeMap::new();
    for id in ids {
        if let Some(&fp) = by_id.get(id) {
            stamped.insert(id.to_owned(), fp.to_owned());
        }
    }
    stamped
}

/// Where tests fulfilling an intent live.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Placement {
    /// Public API / crate-level test (`tests/<file>.rs` or `compile-fail`), written blind to
    /// function bodies against the skeleton or stubbed interface.
    Interface,
    /// Inline test placed in the module defining a named private item, written only where a
    /// private-member test is simpler than driving through the public API.
    Inline(ItemPath),
}

impl fmt::Display for Placement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Placement::Interface => f.write_str("interface"),
            Placement::Inline(item) => write!(f, "inline:{item}"),
        }
    }
}

impl FromStr for Placement {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<Placement, Unparsed> {
        if word == "interface" {
            return Ok(Placement::Interface);
        }
        if let Some(rest) = word.strip_prefix("inline:") {
            let item = rest
                .parse::<ItemPath>()
                .map_err(|_| Unparsed::new("inline placement item path", word))?;
            return Ok(Placement::Inline(item));
        }
        Err(Unparsed::new("intent placement", word))
    }
}

/// Lifecycle state of one planned test intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntentStatus {
    /// Planned but not yet written.
    Planned,
    /// Tests written, compiled, and frozen in `placed.tsv`, awaiting bodies or post-body review.
    Placed,
    /// Incumbent test(s) from an adopted crate, kept in place and guarding immediately.
    Retained,
    /// Verified by adversarial review and judge, actively guarding the crate.
    Accepted,
}

impl IntentStatus {
    /// Whether this intent is settled and needs no further writer or review step unless staled.
    #[must_use]
    pub const fn is_settled(self) -> bool {
        matches!(self, IntentStatus::Accepted | IntentStatus::Retained)
    }
}

impl fmt::Display for IntentStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IntentStatus::Planned => "planned",
            IntentStatus::Placed => "placed",
            IntentStatus::Retained => "retained",
            IntentStatus::Accepted => "accepted",
        })
    }
}

impl FromStr for IntentStatus {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<IntentStatus, Unparsed> {
        match word {
            "planned" => Ok(IntentStatus::Planned),
            "placed" => Ok(IntentStatus::Placed),
            "retained" => Ok(IntentStatus::Retained),
            "accepted" => Ok(IntentStatus::Accepted),
            _ => Err(Unparsed::new("intent status", word)),
        }
    }
}

/// One budgeted test intent inside a crate's [`TestPlan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intent {
    /// Stable identifier unique within this crate's plan.
    pub id: String,
    /// Plain description of the behavior, edge case, invariant, or error path this intent checks.
    pub summary: String,
    /// Where its tests sit (`Interface` or `Inline(private_item)`).
    pub placement: Placement,
    /// Current lifecycle status.
    pub status: IntentStatus,
    /// Design statements linked to this intent (`statement_id -> fingerprint`) for targeted
    /// staleness when the design moves. Statements are vocabulary, not obligations.
    pub statements: BTreeMap<String, String>,
    /// Rust items in the crate exercised by this intent.
    pub items: BTreeSet<ItemPath>,
    /// Concrete test cases currently fulfilling this intent. Non-empty once `Placed`, `Retained`,
    /// or `Accepted`.
    pub tests: BTreeSet<TestId>,
}

/// Why a design area or set of statements is intentionally omitted from standalone intents.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeferKind {
    /// Observed sufficiently by the named intent's tests.
    CoveredBy(String),
    /// Enforced statically by Rust types or visibility so no compiling code can violate it.
    TypeHeld,
    /// Not directly observable by Rust tests at this layer.
    Unobservable,
    /// Lower priority than selected intents under the crate's test budget.
    OutOfBudget,
}

impl fmt::Display for DeferKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeferKind::CoveredBy(id) => write!(f, "covered:{id}"),
            DeferKind::TypeHeld => f.write_str("type-held"),
            DeferKind::Unobservable => f.write_str("unobservable"),
            DeferKind::OutOfBudget => f.write_str("out-of-budget"),
        }
    }
}

impl FromStr for DeferKind {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<DeferKind, Unparsed> {
        if let Some(id) = word.strip_prefix("covered:") {
            if id.trim().is_empty() {
                return Err(Unparsed::new("covered deferral target", word));
            }
            return Ok(DeferKind::CoveredBy(id.to_owned()));
        }
        match word {
            "type-held" => Ok(DeferKind::TypeHeld),
            "unobservable" => Ok(DeferKind::Unobservable),
            "out-of-budget" => Ok(DeferKind::OutOfBudget),
            _ => Err(Unparsed::new("deferral kind", word)),
        }
    }
}

/// Optional explicit note explaining why a group of statements needs no standalone intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deferral {
    /// Stable identifier unique among deferrals in this plan.
    pub id: String,
    /// Reason category.
    pub kind: DeferKind,
    /// Short rationale shown to plan reviewers.
    pub why: String,
    /// Linked statements (`statement_id -> fingerprint`) so a design edit stales the deferral.
    pub statements: BTreeMap<String, String>,
    /// Related Rust items, if any.
    pub items: BTreeSet<ItemPath>,
}

/// A crate's budgeted test plan (`plan.tsv`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestPlan {
    /// Target maximum number of tests for this crate.
    pub budget: usize,
    /// Plan revision count (`0` = initial plan, `1` = post-body revision).
    pub revision: u8,
    /// Whether plan review accepted this revision of the plan.
    pub reviewed: bool,
    /// Ordered behavioral test intents.
    pub intents: Vec<Intent>,
    /// Optional explicit deferrals for areas intentionally left without standalone intents.
    pub deferrals: Vec<Deferral>,
}

impl Default for TestPlan {
    fn default() -> TestPlan {
        TestPlan {
            budget: default_budget(0, 0),
            revision: 0,
            reviewed: false,
            intents: Vec::new(),
            deferrals: Vec::new(),
        }
    }
}

impl TestPlan {
    /// Checks structural invariants on this plan, returning every violation found. A plan with none reads back as it was written.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let mut errors = self.broken_rules();
        if errors.is_empty()
            && let Err(why) = self.reads_back()
        {
            errors.push(format!("the plan does not read back once written: {why}"));
        }
        errors
    }

    /// Whether `plan.tsv` holds this plan whole.
    fn reads_back(&self) -> Result<(), String> {
        let printed = Printout::of(self).map_err(|why| why.to_string())?;
        let mut bytes = Vec::new();
        (printed.write_to(&mut bytes)).map_err(|why| why.to_string())?;
        let read = TestPlan::read_bytes(&bytes).map_err(|why| why.to_string())?;
        if read == *self {
            Ok(())
        } else {
            Err("its text says another plan".to_owned())
        }
    }

    /// Every structural invariant this plan breaks.
    fn broken_rules(&self) -> Vec<String> {
        let mut errors = Vec::new();
        validate_meta(self, &mut errors);
        let mut intent_ids = BTreeSet::new();
        for intent in &self.intents {
            validate_intent(intent, &mut errors);
            if !intent.id.trim().is_empty() && !intent_ids.insert(intent.id.as_str()) {
                errors.push(format!("duplicate intent id `{}`", intent.id));
            }
        }
        let mut defer_ids = BTreeSet::new();
        for defer in &self.deferrals {
            validate_defer(defer, &mut errors);
            if !defer.id.trim().is_empty() && !defer_ids.insert(defer.id.as_str()) {
                errors.push(format!("duplicate deferral id `{}`", defer.id));
            }
            if let DeferKind::CoveredBy(target) = &defer.kind
                && !intent_ids.contains(target.as_str())
            {
                errors.push(format!(
                    "deferral `{}` references unknown intent `{target}`",
                    defer.id
                ));
            }
        }
        errors
    }

    /// Whether a post-body revision is still within the plan revision budget.
    #[must_use]
    pub fn can_revise(&self) -> bool {
        self.revision < MAX_PLAN_REVISIONS
    }

    /// Distinct tests currently listed across all intents.
    #[must_use]
    pub fn distinct_tests(&self) -> BTreeSet<TestId> {
        self.intents
            .iter()
            .flat_map(|intent| intent.tests.iter().cloned())
            .collect()
    }

    /// Projected suite size: distinct tests already named plus one slot per unplaced `Planned`
    /// intent that does not yet list tests.
    #[must_use]
    pub fn projected_size(&self) -> usize {
        let existing = self.distinct_tests().len();
        let unplaced = self
            .intents
            .iter()
            .filter(|intent| intent.status == IntentStatus::Planned && intent.tests.is_empty())
            .count();
        existing + unplaced
    }

    /// Intents whose linked statements changed fingerprint or were removed from `statements`.
    ///
    /// Statements not linked to any intent never stale an intent on their own.
    #[must_use]
    pub fn stale_intents(&self, statements: &[Statement]) -> Vec<String> {
        let current = current_fingerprints(statements);
        let mut stale: Vec<String> = self
            .intents
            .iter()
            .filter(|intent| links_moved(&intent.statements, &current))
            .map(|intent| intent.id.clone())
            .collect();
        stale.sort();
        stale
    }

    /// Deferrals whose linked statements changed fingerprint or were removed from `statements`, or
    /// whose [`DeferKind::CoveredBy`] target intent is stale or missing.
    #[must_use]
    pub fn stale_deferrals(&self, statements: &[Statement]) -> Vec<String> {
        let current = current_fingerprints(statements);
        let fresh_intents: BTreeSet<&str> = self
            .intents
            .iter()
            .filter(|intent| !links_moved(&intent.statements, &current))
            .map(|intent| intent.id.as_str())
            .collect();
        let mut stale: Vec<String> = self
            .deferrals
            .iter()
            .filter(|defer| {
                links_moved(&defer.statements, &current)
                    || matches!(&defer.kind, DeferKind::CoveredBy(target) if !fresh_intents.contains(target.as_str()))
            })
            .map(|defer| defer.id.clone())
            .collect();
        stale.sort();
        stale
    }

    /// Tests that actively guard the crate against regressions while code tasks run.
    ///
    /// Always includes tests of non-stale [`IntentStatus::Accepted`] and
    /// [`IntentStatus::Retained`] intents so adopted crates keep incumbent test protection
    /// immediately. When `include_placed` is `true`, also includes non-stale
    /// [`IntentStatus::Placed`] tests so `bodies` runs blind interface tests placed on the
    /// skeleton. Any test also listed by a stale intent is excluded so a moved design statement
    /// does not falsely block code updates.
    #[must_use]
    pub fn guarding_tests(&self, statements: &[Statement], include_placed: bool) -> Vec<TestId> {
        let current = current_fingerprints(statements);
        let mut stale_tests = BTreeSet::new();
        let mut guarded = BTreeSet::new();
        for intent in &self.intents {
            if links_moved(&intent.statements, &current) {
                stale_tests.extend(intent.tests.iter());
                continue;
            }
            let active = match intent.status {
                IntentStatus::Accepted | IntentStatus::Retained => true,
                IntentStatus::Placed => include_placed,
                IntentStatus::Planned => false,
            };
            if active {
                guarded.extend(intent.tests.iter().cloned());
            }
        }
        guarded.retain(|test| !stale_tests.contains(test));
        guarded.into_iter().collect()
    }

    /// All incumbent tests currently held under [`IntentStatus::Retained`] intents.
    #[must_use]
    pub fn retained_tests(&self) -> BTreeSet<TestId> {
        self.intents
            .iter()
            .filter(|intent| intent.status == IntentStatus::Retained)
            .flat_map(|intent| intent.tests.iter().cloned())
            .collect()
    }

    /// Planned intents placed at the public interface that still need a writer pass.
    pub fn pending_interface(&self) -> impl Iterator<Item = &Intent> {
        self.intents.iter().filter(|intent| {
            intent.status == IntentStatus::Planned
                && matches!(intent.placement, Placement::Interface)
        })
    }

    /// Planned intents placed inline on a private member that still need a writer pass.
    pub fn pending_inline(&self) -> impl Iterator<Item = &Intent> {
        self.intents.iter().filter(|intent| {
            intent.status == IntentStatus::Planned
                && matches!(intent.placement, Placement::Inline(_))
        })
    }

    /// Whether this plan is completely settled against `statements`: reviewed, zero stale intents
    /// or deferrals, and every intent is either `Accepted` or `Retained`.
    #[must_use]
    pub fn is_settled(&self, statements: &[Statement]) -> bool {
        self.reviewed
            && self.validate().is_empty()
            && self.stale_intents(statements).is_empty()
            && self.stale_deferrals(statements).is_empty()
            && self.intents.iter().all(|intent| intent.status.is_settled())
    }

    /// Looks up an intent by its ID.
    #[must_use]
    pub fn intent(&self, id: &str) -> Option<&Intent> {
        self.intents.iter().find(|intent| intent.id == id)
    }

    /// Mutably looks up an intent by its ID.
    #[must_use]
    pub fn intent_mut(&mut self, id: &str) -> Option<&mut Intent> {
        self.intents.iter_mut().find(|intent| intent.id == id)
    }
}

fn validate_meta(plan: &TestPlan, errors: &mut Vec<String>) {
    if plan.budget == 0 {
        errors.push("plan budget must be at least 1".to_owned());
    }
    if plan.revision > MAX_PLAN_REVISIONS {
        errors.push(format!(
            "plan revision {} exceeds maximum {}",
            plan.revision, MAX_PLAN_REVISIONS
        ));
    }
}

fn validate_intent(intent: &Intent, errors: &mut Vec<String>) {
    if intent.id.trim().is_empty() {
        errors.push("intent id must not be empty".to_owned());
    }
    if intent.summary.trim().is_empty() {
        errors.push(format!("intent `{}` has an empty summary", intent.id));
    }
    if intent.status != IntentStatus::Planned && intent.tests.is_empty() {
        errors.push(format!(
            "intent `{}` with status `{}` must name at least one test",
            intent.id, intent.status
        ));
    }
    for test in &intent.tests {
        if test.krate.as_os_str().is_empty() || test.name.trim().is_empty() {
            errors.push(format!(
                "intent `{}` names an incomplete test `{}:{}`",
                intent.id,
                test.krate.display(),
                test.name
            ));
        }
    }
}

fn validate_defer(defer: &Deferral, errors: &mut Vec<String>) {
    if defer.id.trim().is_empty() {
        errors.push("deferral id must not be empty".to_owned());
    }
    if defer.why.trim().is_empty() {
        errors.push(format!("deferral `{}` has an empty rationale", defer.id));
    }
    if let DeferKind::CoveredBy(target) = &defer.kind
        && target.trim().is_empty()
    {
        errors.push(format!(
            "deferral `{}` has an empty covered target",
            defer.id
        ));
    }
}

fn current_fingerprints(statements: &[Statement]) -> BTreeMap<&str, &str> {
    statements
        .iter()
        .map(|s| (s.id.as_str(), s.fingerprint.as_str()))
        .collect()
}

fn links_moved(linked: &BTreeMap<String, String>, current: &BTreeMap<&str, &str>) -> bool {
    linked
        .iter()
        .any(|(id, fp)| current.get(id.as_str()).copied() != Some(fp.as_str()))
}

impl Format for TestPlan {
    type Fault = Unrecorded;

    fn read(raw: Raw<'_>) -> Result<TestPlan, Unrecorded> {
        let body = raw
            .text()
            .map_err(|fault| Unrecorded::for_file("plan.tsv", 0, fault.to_string()))?;
        let mut plan: Option<TestPlan> = None;
        let mut seen_intents = BTreeSet::new();
        let mut seen_deferrals = BTreeSet::new();
        let mut saw_header = false;

        for (at, line) in body.lines().enumerate() {
            let fault = |why: String| Unrecorded::for_file("plan.tsv", at + 1, why);
            if at == 0 {
                if line != HEADER {
                    return Err(fault(format!("the first line is not `{HEADER}`")));
                }
                saw_header = true;
                continue;
            }
            if let Some(meta) = line.strip_prefix(META_PREFIX) {
                if plan.is_some() {
                    return Err(fault("duplicate `# meta` line".to_owned()));
                }
                let parsed = parse_meta(meta).map_err(fault)?;
                let mut errors = Vec::new();
                validate_meta(&parsed, &mut errors);
                if let Some(err) = errors.into_iter().next() {
                    return Err(fault(err));
                }
                plan = Some(parsed);
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some(plan_ref) = plan.as_mut() else {
                return Err(fault("row appeared before `# meta` line".to_owned()));
            };
            let cells: Vec<&str> = line.split('\t').collect();
            let [
                kind,
                id,
                status,
                placement,
                statements,
                items,
                tests,
                summary,
            ] = cells[..]
            else {
                return Err(fault(format!("{} cells, not 8", cells.len())));
            };
            match kind {
                "intent" => {
                    let intent =
                        parse_intent([id, status, placement, statements, items, tests, summary])
                            .map_err(fault)?;
                    let mut errors = Vec::new();
                    validate_intent(&intent, &mut errors);
                    if let Some(err) = errors.into_iter().next() {
                        return Err(fault(err));
                    }
                    if !seen_intents.insert(intent.id.clone()) {
                        return Err(fault(format!("duplicate intent id `{}`", intent.id)));
                    }
                    plan_ref.intents.push(intent);
                }
                "defer" => {
                    if placement != EMPTY_CELL || tests != EMPTY_CELL {
                        return Err(fault(format!(
                            "defer row `{id}` must hold `{EMPTY_CELL}` in placement and tests columns"
                        )));
                    }
                    let defer =
                        parse_defer([id, status, statements, items, summary]).map_err(fault)?;
                    let mut errors = Vec::new();
                    validate_defer(&defer, &mut errors);
                    if let Some(err) = errors.into_iter().next() {
                        return Err(fault(err));
                    }
                    if !seen_deferrals.insert(defer.id.clone()) {
                        return Err(fault(format!("duplicate deferral id `{}`", defer.id)));
                    }
                    plan_ref.deferrals.push(defer);
                }
                other => return Err(fault(format!("unknown plan row kind `{other}`"))),
            }
        }

        if !saw_header {
            return Err(Unrecorded::for_file(
                "plan.tsv",
                0,
                format!("empty file; expected `{HEADER}`"),
            ));
        }
        let plan = plan.ok_or_else(|| {
            Unrecorded::for_file("plan.tsv", 0, "missing `# meta` line".to_owned())
        })?;
        if let Some(err) = plan.broken_rules().into_iter().next() {
            return Err(Unrecorded::for_file("plan.tsv", 0, err));
        }
        Ok(plan)
    }
}

impl Print for TestPlan {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        let mut buf = String::new();
        let _ = writeln!(buf, "{HEADER}");
        let _ = writeln!(
            buf,
            "{META_PREFIX}budget={}\trevision={}\treviewed={}",
            self.budget, self.revision, self.reviewed
        );
        let _ = writeln!(buf, "{COLUMNS}");
        for intent in &self.intents {
            let _ = writeln!(
                buf,
                "intent\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                escape(&intent.id),
                intent.status,
                escape(&intent.placement.to_string()),
                format_statements(&intent.statements),
                format_items(&intent.items),
                format_tests(&intent.tests),
                escape(&intent.summary),
            );
        }
        for defer in &self.deferrals {
            let _ = writeln!(
                buf,
                "defer\t{}\t{}\t{EMPTY_CELL}\t{}\t{}\t{EMPTY_CELL}\t{}",
                escape(&defer.id),
                escape(&defer.kind.to_string()),
                format_statements(&defer.statements),
                format_items(&defer.items),
                escape(&defer.why),
            );
        }
        out.text(&buf);
        Ok(())
    }
}

fn parse_meta(meta: &str) -> Result<TestPlan, String> {
    let mut budget = None;
    let mut revision = None;
    let mut reviewed = None;
    for part in meta.split('\t') {
        let Some((key, val)) = part.split_once('=') else {
            return Err(format!("invalid meta field `{part}`"));
        };
        match key {
            "budget" => {
                if budget.is_some() {
                    return Err("duplicate meta field `budget`".to_owned());
                }
                budget = Some(
                    val.parse::<usize>()
                        .map_err(|_| format!("invalid budget `{val}`"))?,
                );
            }
            "revision" => {
                if revision.is_some() {
                    return Err("duplicate meta field `revision`".to_owned());
                }
                revision = Some(
                    val.parse::<u8>()
                        .map_err(|_| format!("invalid revision `{val}`"))?,
                );
            }
            "reviewed" => {
                if reviewed.is_some() {
                    return Err("duplicate meta field `reviewed`".to_owned());
                }
                reviewed = Some(
                    val.parse::<bool>()
                        .map_err(|_| format!("invalid reviewed flag `{val}`"))?,
                );
            }
            other => return Err(format!("unknown meta field `{other}`")),
        }
    }
    Ok(TestPlan {
        budget: budget.ok_or_else(|| "meta line missing `budget`".to_owned())?,
        revision: revision.ok_or_else(|| "meta line missing `revision`".to_owned())?,
        reviewed: reviewed.ok_or_else(|| "meta line missing `reviewed`".to_owned())?,
        intents: Vec::new(),
        deferrals: Vec::new(),
    })
}

fn parse_intent(
    [id, status, placement, statements, items, tests, summary]: [&str; 7],
) -> Result<Intent, String> {
    Ok(Intent {
        id: unescape(id)?,
        summary: unescape(summary)?,
        placement: unescape(placement)?
            .parse::<Placement>()
            .map_err(|err| err.to_string())?,
        status: status
            .parse::<IntentStatus>()
            .map_err(|err| err.to_string())?,
        statements: parse_statements(statements)?,
        items: parse_items(items)?,
        tests: parse_tests(tests)?,
    })
}

fn parse_defer([id, kind, statements, items, why]: [&str; 5]) -> Result<Deferral, String> {
    Ok(Deferral {
        id: unescape(id)?,
        kind: unescape(kind)?
            .parse::<DeferKind>()
            .map_err(|err| err.to_string())?,
        why: unescape(why)?,
        statements: parse_statements(statements)?,
        items: parse_items(items)?,
    })
}

fn format_statements(statements: &BTreeMap<String, String>) -> String {
    statements
        .iter()
        .map(|(id, fp)| format!("{}={}", escape(id), escape(fp)))
        .collect::<Vec<_>>()
        .join(";")
}

fn parse_statements(cell: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for entry in entries(cell) {
        let [id, fp] = fields(entry, '=')[..] else {
            return Err(format!("statement link `{entry}` is not `id=fingerprint`"));
        };
        let id = unescape(id)?;
        let fp = unescape(fp)?;
        if id.trim().is_empty() || fp.trim().is_empty() {
            return Err(format!(
                "statement link `{entry}` must have non-empty id and fingerprint"
            ));
        }
        if out.insert(id.clone(), fp).is_some() {
            return Err(format!("duplicate statement link `{id}`"));
        }
    }
    Ok(out)
}

fn format_items(items: &BTreeSet<ItemPath>) -> String {
    items
        .iter()
        .map(|item| escape(&item.to_string()))
        .collect::<Vec<_>>()
        .join(";")
}

fn parse_items(cell: &str) -> Result<BTreeSet<ItemPath>, String> {
    let mut out = BTreeSet::new();
    for entry in entries(cell) {
        let item = unescape(entry)?
            .parse::<ItemPath>()
            .map_err(|err| err.to_string())?;
        out.insert(item);
    }
    Ok(out)
}

fn format_tests(tests: &BTreeSet<TestId>) -> String {
    tests
        .iter()
        .map(|test| {
            format!(
                "{},{},{}",
                escape(&test.krate.display().to_string()),
                escape(&test.target.to_string()),
                escape(&test.name),
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn parse_tests(cell: &str) -> Result<BTreeSet<TestId>, String> {
    let mut out = BTreeSet::new();
    for entry in entries(cell) {
        let [krate, target, name] = fields(entry, ',')[..] else {
            return Err(format!("test entry `{entry}` is not `crate,target,name`"));
        };
        let test = TestId {
            krate: PathBuf::from(unescape(krate)?),
            target: unescape(target)?
                .parse::<TestTarget>()
                .map_err(|err| err.to_string())?,
            name: unescape(name)?,
        };
        out.insert(test);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;

    use fair_form::{Format as _, Printout};

    use super::{
        DeferKind, Deferral, Intent, IntentStatus, Placement, TestPlan, default_budget,
        stamp_statements,
    };
    use crate::{ItemPath, Statement, TestId, TestTarget};

    fn stmt(id: &str, fp: &str) -> Statement {
        Statement {
            id: id.to_owned(),
            text: format!("statement {id}"),
            class: "rule".to_owned(),
            obligation: "rule".to_owned(),
            compile_fail: false,
            cost: false,
            fingerprint: fp.to_owned(),
            tied: Vec::new(),
        }
    }

    fn item(krate: &str, path: &str) -> ItemPath {
        ItemPath {
            krate: PathBuf::from(krate),
            path: path.to_owned(),
        }
    }

    fn test_id(krate: &str, target: TestTarget, name: &str) -> TestId {
        TestId {
            krate: PathBuf::from(krate),
            target,
            name: name.to_owned(),
        }
    }

    #[test]
    fn a_plan_its_file_would_not_read_back_is_not_valid() {
        let deferring = |links: [(&str, &str); 1], krate: &str| TestPlan {
            deferrals: vec![Deferral {
                id: "held".to_owned(),
                kind: DeferKind::TypeHeld,
                why: "the type holds it".to_owned(),
                statements: links.map(|(id, fp)| (id.to_owned(), fp.to_owned())).into(),
                items: BTreeSet::from([item(krate, "Row")]),
            }],
            ..TestPlan::default()
        };
        assert_eq!(deferring([("a.b", "fp")], "crates/a").validate(), [""; 0]);
        for unread in [
            deferring([(" ", "fp")], "crates/a"),
            deferring([("a.b", "")], "crates/a"),
        ] {
            assert_eq!(unread.validate().len(), 1, "{unread:?}");
        }
    }

    #[test]
    fn plan_round_trips_through_tsv_and_enforces_structural_invariants() {
        let statements = vec![
            stmt("rows.round_trip", "fp1"),
            stmt("follow.threshold", "fp2"),
            stmt("row.opaque", "fp3"),
        ];
        let retained_test = test_id(
            "crates/code/fair-ties",
            TestTarget::Test("rows".to_owned()),
            "rows_round_trip",
        );
        let plan = TestPlan {
            budget: default_budget(30, 12),
            revision: 0,
            reviewed: true,
            intents: vec![
                Intent {
                    id: "rows-round-trip".to_owned(),
                    summary: "Rows print and read back identically; preserves escapes".to_owned(),
                    placement: Placement::Interface,
                    status: IntentStatus::Retained,
                    statements: stamp_statements(["rows.round_trip"], &statements),
                    items: BTreeSet::from([item("crates/code/fair-ties", "rows::Rows")]),
                    tests: BTreeSet::from([retained_test.clone()]),
                },
                Intent {
                    id: "follow-threshold".to_owned(),
                    summary: "Stops matching moved items below 20 shared tokens".to_owned(),
                    placement: Placement::Inline(item(
                        "crates/code/fair-ties",
                        "follow::match_moved",
                    )),
                    status: IntentStatus::Planned,
                    statements: stamp_statements(["follow.threshold"], &statements),
                    items: BTreeSet::from([item("crates/code/fair-ties", "follow::match_moved")]),
                    tests: BTreeSet::new(),
                },
            ],
            deferrals: vec![Deferral {
                id: "opaque-fields".to_owned(),
                kind: DeferKind::TypeHeld,
                why: "Rust privacy enforces opaque struct fields".to_owned(),
                statements: stamp_statements(["row.opaque"], &statements),
                items: BTreeSet::from([item("crates/code/fair-ties", "Row")]),
            }],
        };

        assert_eq!(plan.validate(), Vec::<String>::new());
        assert_eq!(plan.projected_size(), 2);
        assert!(plan.can_revise());
        assert!(!plan.is_settled(&statements));
        assert_eq!(plan.retained_tests(), BTreeSet::from([retained_test]));

        let printed = Printout::of(&plan).expect("prints plan");
        let mut bytes = Vec::new();
        printed.write_to(&mut bytes).expect("writes bytes");
        let decoded = TestPlan::read_bytes(&bytes).expect("reads plan");
        assert_eq!(decoded, plan);
    }

    #[test]
    fn staleness_tracks_linked_statements_shared_guards_and_covered_deferrals() {
        let v1 = vec![
            stmt("s.one", "fp1"),
            stmt("s.two", "fp2"),
            stmt("s.unlinked", "fp3"),
            stmt("s.defer", "fp4"),
        ];
        let t_shared = test_id(
            "crates/ties",
            TestTarget::Test("rows".to_owned()),
            "t_shared",
        );
        let t_placed = test_id("crates/ties", TestTarget::Test("gaps".to_owned()), "t_plc");
        let t_accepted = test_id("crates/ties", TestTarget::Lib, "tests::t_acc");

        let plan = TestPlan {
            budget: 20,
            revision: 0,
            reviewed: true,
            intents: vec![
                Intent {
                    id: "incumbent".to_owned(),
                    summary: "Incumbent rows behavior".to_owned(),
                    placement: Placement::Interface,
                    status: IntentStatus::Retained,
                    statements: stamp_statements(["s.one"], &v1),
                    items: BTreeSet::new(),
                    tests: BTreeSet::from([t_shared.clone()]),
                },
                Intent {
                    id: "peer-sharing-test".to_owned(),
                    summary: "Peer behavior sharing the same incumbent test".to_owned(),
                    placement: Placement::Interface,
                    status: IntentStatus::Retained,
                    statements: stamp_statements(["s.two"], &v1),
                    items: BTreeSet::new(),
                    tests: BTreeSet::from([t_shared.clone()]),
                },
                Intent {
                    id: "fresh-interface".to_owned(),
                    summary: "Placed blind interface test".to_owned(),
                    placement: Placement::Interface,
                    status: IntentStatus::Placed,
                    statements: stamp_statements(["s.two"], &v1),
                    items: BTreeSet::new(),
                    tests: BTreeSet::from([t_placed.clone()]),
                },
                Intent {
                    id: "verified-inline".to_owned(),
                    summary: "Verified inline helper check".to_owned(),
                    placement: Placement::Inline(item("crates/ties", "helper")),
                    status: IntentStatus::Accepted,
                    statements: BTreeMap::new(),
                    items: BTreeSet::new(),
                    tests: BTreeSet::from([t_accepted.clone()]),
                },
            ],
            deferrals: vec![Deferral {
                id: "covered-by-incumbent".to_owned(),
                kind: DeferKind::CoveredBy("incumbent".to_owned()),
                why: "Observed by incumbent rows test".to_owned(),
                statements: stamp_statements(["s.defer"], &v1),
                items: BTreeSet::new(),
            }],
        };

        // Unlinked statement changes never stale any intent or deferral.
        let v2_unlinked_moved = vec![
            stmt("s.one", "fp1"),
            stmt("s.two", "fp2"),
            stmt("s.unlinked", "fp3_changed"),
            stmt("s.defer", "fp4"),
        ];
        assert_eq!(plan.stale_intents(&v2_unlinked_moved), Vec::<String>::new());
        assert_eq!(
            plan.stale_deferrals(&v2_unlinked_moved),
            Vec::<String>::new()
        );
        assert_eq!(
            plan.guarding_tests(&v2_unlinked_moved, false),
            vec![t_accepted.clone(), t_shared.clone()]
        );
        assert_eq!(
            plan.guarding_tests(&v2_unlinked_moved, true),
            vec![t_accepted.clone(), t_placed.clone(), t_shared]
        );

        // Moving `s.one` stales `incumbent`, excludes `t_shared` even though `peer-sharing-test`
        // still lists it, and stales the `CoveredBy("incumbent")` deferral even though `s.defer`
        // did not move.
        let v3_one_moved = vec![
            stmt("s.one", "fp1_new"),
            stmt("s.two", "fp2"),
            stmt("s.defer", "fp4"),
        ];
        assert_eq!(plan.stale_intents(&v3_one_moved), vec!["incumbent"]);
        assert_eq!(
            plan.stale_deferrals(&v3_one_moved),
            vec!["covered-by-incumbent"]
        );
        assert_eq!(
            plan.guarding_tests(&v3_one_moved, false),
            vec![t_accepted.clone()]
        );
        assert_eq!(
            plan.guarding_tests(&v3_one_moved, true),
            vec![t_accepted, t_placed]
        );
    }

    #[test]
    fn invalid_plan_tsv_reports_line_numbers_and_rejects_silent_drops() {
        let bad_header = TestPlan::read_bytes(b"# wrong\n").expect_err("rejects bad header");
        assert!(bad_header.to_string().contains("plan.tsv"), "{bad_header}");
        assert_eq!(bad_header.line, 1);

        let dup_meta = concat!(
            "# fair-plan 1\n",
            "# meta\tbudget=10\tbudget=20\trevision=0\treviewed=true\n",
        );
        let err = TestPlan::read_bytes(dup_meta.as_bytes()).expect_err("rejects dup meta key");
        assert_eq!(err.line, 2);
        assert!(err.why.contains("duplicate meta field"), "{err}");

        let dup_stmt = concat!(
            "# fair-plan 1\n",
            "# meta\tbudget=10\trevision=0\treviewed=true\n",
            "intent\ta\tplanned\tinterface\ts1=fp1;s1=fp2\t\t\tSummary\n",
        );
        let err = TestPlan::read_bytes(dup_stmt.as_bytes()).expect_err("rejects dup stmt");
        assert_eq!(err.line, 3);
        assert!(err.why.contains("duplicate statement link"), "{err}");

        let bad_defer_cells = concat!(
            "# fair-plan 1\n",
            "# meta\tbudget=10\trevision=0\treviewed=true\n",
            "defer\td1\ttype-held\tinterface\t\t\t-\tReason\n",
        );
        let err =
            TestPlan::read_bytes(bad_defer_cells.as_bytes()).expect_err("rejects bad defer cell");
        assert_eq!(err.line, 3);
        assert!(err.why.contains("placement and tests"), "{err}");

        let two_blank_ids = concat!(
            "# fair-plan 1\n",
            "# meta\tbudget=10\trevision=0\treviewed=true\n",
            "intent\t\tplanned\tinterface\t\t\t\tFirst\n",
            "intent\t\tplanned\tinterface\t\t\t\tSecond\n",
        );
        let err =
            TestPlan::read_bytes(two_blank_ids.as_bytes()).expect_err("rejects blank id on row 3");
        assert_eq!(err.line, 3);
        assert!(err.why.contains("must not be empty"), "{err}");

        let incomplete_test = concat!(
            "# fair-plan 1\n",
            "# meta\tbudget=10\trevision=0\treviewed=true\n",
            "intent\ta\tretained\tinterface\t\t\t,lib,\tSummary\n",
        );
        let err =
            TestPlan::read_bytes(incomplete_test.as_bytes()).expect_err("rejects incomplete test");
        assert_eq!(err.line, 3);
        assert!(err.why.contains("incomplete test"), "{err}");

        let empty_why = concat!(
            "# fair-plan 1\n",
            "# meta\tbudget=10\trevision=0\treviewed=true\n",
            "defer\td1\ttype-held\t-\t\t\t-\t   \n",
        );
        let err = TestPlan::read_bytes(empty_why.as_bytes()).expect_err("rejects empty defer why");
        assert_eq!(err.line, 3);
        assert!(err.why.contains("empty rationale"), "{err}");
    }
}
