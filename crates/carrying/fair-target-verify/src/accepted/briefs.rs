//! Brief builders for each role in the crate-level `accepted_tests` pipeline.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use fair_accept::{
    Failure, IntentStatus, MutantLimit, MutationReport, RunOutcome, TestId, Unmeasured, Unrun,
    default_budget,
};
use fair_base::{CitedText, RepoDir};
use fair_code::ItemKind;
use fair_layer::{BriefText, LayerError, Over, TaskOver};

use super::review::MAX_PLAN_SEND_BACKS;
use super::{
    CrateSuite, JUDGE, JUDGE_COST, PLAN_REVIEWER, PLANNER, PLANNER_COST, Phase, REVIEWER,
    REVIEWER_COST, SOURCE, Shape, TESTS, WRITER, WRITER_COST, suites_of, test_source_in_files,
    workspace_at,
};

/// Upper bound on `cargo-llvm-cov` execution when building a post-body `Review` brief.
const COVERAGE_BOUND: Duration = Duration::from_secs(120);
/// Upper bound on bounded `cargo-mutants` execution when building a post-body `Review` brief.
const MUTANTS_BOUND: Duration = Duration::from_secs(180);
/// Maximum number of uncovered files or surviving mutants printed in one `Review` brief.
const MAX_EVIDENCE_ITEMS: usize = 25;
/// Maximum number of item filters passed to `cargo-mutants -F` before falling back to file scope.
const MAX_MUTANT_ITEMS: usize = 24;

pub(super) fn build_brief(task: &TaskOver<'_, Shape>) -> Result<BriefText, LayerError> {
    let mut brief = task.new_brief();
    for suite in suites_of(task) {
        if suite.disputed(task) {
            brief.push(CitedText::new().text(JUDGE));
            if suite.has_cost_statement() {
                brief.push(CitedText::new().text(JUDGE_COST));
            }
            let asks = dispute_asks(suite);
            brief.push(CitedText::new().text(&format!(
                "Your working folder is `{}`, and the crate's is `{}`.\n\n{asks}",
                suite.dispute_dir(),
                suite.code,
            )));
            continue;
        }
        let Some(step) = suite.step() else {
            continue;
        };
        let (role, cost_note, asks) = match suite.phase {
            Phase::Plan => (PLANNER, Some(PLANNER_COST), plan_asks(task.over(), suite)?),
            Phase::PlanReview => (
                PLAN_REVIEWER,
                Some(PLANNER_COST),
                plan_review_asks(task.over(), suite)?,
            ),
            Phase::Write => (WRITER, Some(WRITER_COST), write_asks(task.over(), suite)?),
            Phase::Breaks => (WRITER, None, breaks_asks(task.over(), suite)?),
            Phase::Review => (
                REVIEWER,
                Some(REVIEWER_COST),
                review_asks(task.over(), suite, task.shape())?,
            ),
            Phase::Judge => (JUDGE, Some(JUDGE_COST), judge_asks(suite)),
            Phase::AwaitBodies | Phase::Exhausted | Phase::Settled => continue,
        };
        brief.push(CitedText::new().text(role));
        if suite.has_cost_statement()
            && let Some(cost_text) = cost_note
        {
            brief.push(CitedText::new().text(cost_text));
        }
        brief.push(CitedText::new().text(&format!(
            "Your working folder is `{step}`, and the crate's is `{}`.\n\n{asks}",
            suite.code,
        )));
    }
    Ok(brief)
}

fn plan_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    let budget = suite.plan.as_ref().map_or_else(
        || default_budget(suite.statements.len(), suite.existing_tests.len()),
        |p| {
            p.budget.max(default_budget(
                suite.statements.len(),
                suite.existing_tests.len(),
            ))
        },
    );
    let mut out = format!(
        "Plan the test suite for `{}` (budget: at most {budget} projected tests).\n",
        suite.code
    );
    if suite.has_skeleton_stubs() {
        out.push_str(
            "\nThe crate currently holds compiling skeleton stubs before bodies run: `interface` intents are placed blind on the skeleton first so bodies must pass them, and `inline` intents are written by a separate blind writer once bodies land.\n",
        );
    }
    if !suite.missing_inlines.is_empty() {
        out.push_str(
            "\nInline intents whose private target items are no longer present in `src/` after bodies landed (retarget to the current item or switch placement to `interface`):\n",
        );
        for (intent_id, item) in &suite.missing_inlines {
            let _ = writeln!(out, "- `{intent_id}`: missing `{item}`");
        }
    }
    if let Some(feedback) = &suite.review.plan_feedback {
        if suite.plan.as_ref().is_some_and(|p| p.revision > 0) && suite.review.plan_rounds == 0 {
            let _ = writeln!(
                out,
                "\nPost-body review found crate-wide blind spot(s) not covered by any existing intent (bounded plan revision 1/1; keep unchanged accepted/placed/retained intents and add only targeted new intent(s) within budget):\n{feedback}"
            );
        } else {
            let _ = writeln!(
                out,
                "\nThe plan reviewer sent the previous draft back with this feedback:\n{feedback}"
            );
        }
    }
    if let Some(plan) = &suite.plan {
        let stale_intents = plan.stale_intents(&suite.statements);
        let stale_deferrals = plan.stale_deferrals(&suite.statements);
        if !stale_intents.is_empty() || !stale_deferrals.is_empty() {
            let _ = writeln!(
                out,
                "\nLinked design statements moved. Update only affected intents/deferrals and keep unchanged intents intact."
            );
            if !stale_intents.is_empty() {
                let _ = writeln!(out, "Stale intents: {}", stale_intents.join(", "));
            }
            if !stale_deferrals.is_empty() {
                let _ = writeln!(out, "Stale deferrals: {}", stale_deferrals.join(", "));
            }
        }
        out.push_str("\nCurrent plan:\n");
        push_plan_summary(&mut out, plan);
    }
    let managed_by_plan: BTreeSet<TestId> = suite.plan.as_ref().map_or_else(BTreeSet::new, |p| {
        p.intents
            .iter()
            .filter(|i| {
                matches!(
                    i.status,
                    fair_accept::IntentStatus::Accepted | fair_accept::IntentStatus::Placed
                )
            })
            .flat_map(|i| i.tests.iter().cloned())
            .collect()
    });
    let unmanaged: Vec<&TestId> = suite
        .existing_tests
        .iter()
        .filter(|t| !managed_by_plan.contains(*t))
        .collect();
    if unmanaged.is_empty() && managed_by_plan.is_empty() {
        out.push_str("\nThis crate currently has no existing tests (fresh build).\n");
    } else if !unmanaged.is_empty() {
        let _ = writeln!(
            out,
            "\nIncumbent tests in `{}` ({} tests; retain working incumbent tests with `retained` unless intentionally replacing):",
            suite.code,
            unmanaged.len()
        );
        for test in unmanaged {
            let _ = writeln!(out, "- `{}:{}`", test.target, test.name);
        }
    }
    push_statements(&mut out, &suite.statements);
    push_source(over, &suite.code, &mut out)?;
    Ok(out)
}

fn plan_review_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    let mut out = format!("Review the drafted test plan for `{}`.\n", suite.code);
    if suite.review.plan_rounds >= MAX_PLAN_SEND_BACKS {
        out.push_str(
            "\nNote: the planner has already used its one revision round. Write `approve` with any cautions for the writer/reviewer.\n",
        );
    }
    if let Some(plan) = &suite.plan {
        let _ = writeln!(
            out,
            "\nBudget: {} (projected size: {}).\n",
            plan.budget,
            plan.projected_size()
        );
        push_plan_summary(&mut out, plan);
        if !suite.existing_tests.is_empty() {
            let tracked = plan.distinct_tests();
            let dropped: Vec<&TestId> = suite
                .existing_tests
                .iter()
                .filter(|t| !tracked.contains(*t))
                .collect();
            if dropped.is_empty() {
                let _ = writeln!(
                    out,
                    "\nAll {} existing tests are accounted for in the plan.",
                    suite.existing_tests.len()
                );
            } else {
                let _ = writeln!(
                    out,
                    "\nExisting tests NOT accounted for in the plan ({} of {}):",
                    dropped.len(),
                    suite.existing_tests.len()
                );
                for test in dropped {
                    let _ = writeln!(out, "- `{}:{}`", test.target, test.name);
                }
            }
        }
    }
    push_statements(&mut out, &suite.statements);
    push_source(over, &suite.code, &mut out)?;
    Ok(out)
}

fn write_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    let targets: BTreeSet<String> = suite.write_targets().into_iter().collect();
    let default_path = suite.code.below(&TESTS).join(&suite.test_file);
    let mut out = format!(
        "Write tests for the assigned intents of `{}`.\nYour default crate test file is `{default_path}`.\n",
        suite.code
    );
    if suite.has_skeleton_stubs() {
        out.push_str(
            "\nPre-body blind interface placement: production functions currently hold `todo!()` skeleton stubs. Write interface tests that compile against the public API and assert the design's behavior; tests are expected to hit `todo!()` until bodies are implemented.\n",
        );
    } else if suite.review.upheld_problems().is_empty()
        && let Some(plan) = &suite.plan
        && !targets.is_empty()
        && plan
            .intents
            .iter()
            .filter(|i| targets.contains(&i.id))
            .all(|i| matches!(i.placement, fair_accept::Placement::Inline(_)))
    {
        out.push_str(
            "\nBlind inline placement: write these private-member tests solely from the design statements, intent summaries, and the stubbed signatures below. Do not open production files in `src/` to read implementation bodies.\n",
        );
    }
    if let Some(plan) = &suite.plan {
        out.push_str("\nAssigned intents:\n");
        for intent in plan.intents.iter().filter(|i| targets.contains(&i.id)) {
            let _ = writeln!(
                out,
                "- `{}` ({}): {}",
                intent.id, intent.placement, intent.summary
            );
            if !intent.statements.is_empty() {
                let ids: Vec<&str> = intent.statements.keys().map(String::as_str).collect();
                let _ = writeln!(out, "  Linked statements: {}", ids.join(", "));
            }
            if let Some(inline) = suite.inlines.get(&intent.id) {
                let _ = writeln!(
                    out,
                    "  Inline test file: `{}` (module `{}`; reach private items via `super::super::<item>`).",
                    inline.file, inline.module
                );
            }
        }
        let reworkable = suite.review.reworkable_tests();
        let retained = plan.retained_tests();
        let protected: Vec<&TestId> = retained
            .iter()
            .filter(|t| !reworkable.contains(*t))
            .collect();
        let replaceable: Vec<&TestId> = retained
            .iter()
            .filter(|t| reworkable.contains(*t))
            .collect();
        if !protected.is_empty() {
            let _ = writeln!(
                out,
                "\nProtected incumbent retained tests (keep untouched; do not edit or delete):"
            );
            for test in protected {
                let _ = writeln!(out, "- `{}:{}`", test.target, test.name);
            }
        }
        if !replaceable.is_empty() {
            let _ = writeln!(
                out,
                "\nRetained tests ruled over-pinned or failing (update in `tests/`, or for `src/` incumbent tests add a replacement in `{default_path}` to supersede them in `plan.tsv`):"
            );
            for test in replaceable {
                let _ = writeln!(out, "- `{}:{}`", test.target, test.name);
            }
        }
    }
    push_write_feedback(suite, &targets, &mut out);
    push_statements(&mut out, &suite.statements);
    push_source(over, &suite.code, &mut out)?;
    Ok(out)
}

fn push_write_feedback(suite: &CrateSuite, targets: &BTreeSet<String>, out: &mut String) {
    let unfounded: Vec<_> = suite
        .review
        .unfounded_failures()
        .into_iter()
        .filter(|failure| {
            targets.contains(&failure.intent)
                || suite.plan.as_ref().is_some_and(|p| {
                    p.intents
                        .iter()
                        .any(|i| targets.contains(&i.id) && i.tests.contains(&failure.test))
                })
        })
        .collect();
    if !unfounded.is_empty() {
        out.push_str(
            "\nTests ruled at fault on the real code (fix the test to match the design):\n",
        );
        for failure in unfounded {
            if let Some(Failure::Test(why)) = &failure.ruling {
                let _ = writeln!(
                    out,
                    "- `{}:{}` (intent `{}`): {why}",
                    failure.test.target, failure.test.name, failure.intent
                );
            }
        }
    }
    if suite.has_skeleton_stubs() {
        return;
    }
    let problems = suite.review.upheld_problems();
    if !problems.is_empty() {
        out.push_str(
            "\nUpheld review counterexamples (rework your tests so every wrong slip fails and every permitted rewrite passes):\n",
        );
        for problem in problems {
            let _ = write!(
                out,
                "- [{}] {} patch on `{}` ({}): {}\n```diff\n{}\n```\n",
                problem.id,
                problem.direction,
                problem.intent,
                problem.outcome,
                problem.claim,
                problem.diff
            );
        }
    }
}

fn breaks_asks(over: &Over<'_>, suite: &CrateSuite) -> Result<String, LayerError> {
    let mut out = format!(
        "A test of `{}` failed on the real code and the judge ruled the code at fault.\n",
        suite.code
    );
    let src_dir = suite.code.below(&SOURCE);
    for failure in suite.review.code_breaks() {
        let Some(Failure::Code(why)) = &failure.ruling else {
            continue;
        };
        let mut target_files = BTreeSet::new();
        if let Some(plan) = &suite.plan
            && let Some(intent) = plan.intent(&failure.intent)
        {
            for item in &intent.items {
                if let Some(file) = fair_accept::item_file(over.reading(), item)? {
                    target_files.insert(file.to_string());
                }
            }
            for stmt_id in intent.statements.keys() {
                if let Some(stmt) = suite.statements.iter().find(|s| s.id == *stmt_id) {
                    for item in &stmt.tied {
                        if let Some(file) = fair_accept::item_file(over.reading(), item)? {
                            target_files.insert(file.to_string());
                        }
                    }
                }
            }
        }
        let targets: Vec<String> = if target_files.is_empty() {
            vec![format!("`{src_dir}`")]
        } else {
            target_files.into_iter().map(|f| format!("`{f}`")).collect()
        };
        let _ = writeln!(
            out,
            "- Test `{}` (intent `{}`): {why}\n  Run it first. If it passes now, the code was fixed: report nothing and hand back unchanged. If it still fails, report a `concrete edit needed` finding at {} stating: \"The code breaks `{}`: test `{}` fails on it ({why}). Fix the code, not the test.\" Hand back unchanged.",
            failure.test.name,
            failure.intent,
            targets.join(" and "),
            failure.intent,
            failure.test.name
        );
    }
    push_source(over, &suite.code, &mut out)?;
    Ok(out)
}

fn review_asks(over: &Over<'_>, suite: &CrateSuite, shape: &Shape) -> Result<String, LayerError> {
    let mut out = format!(
        "Counter the active test suite of `{}` with wrong and permitted patches.\n",
        suite.code
    );
    if let Some(plan) = &suite.plan {
        out.push_str("\nApproved plan:\n");
        push_plan_summary(&mut out, plan);
    }
    let active = suite.active_tests();
    let mut changed_diffs = Vec::new();
    let mut changed_tests = BTreeSet::new();
    for test in &active {
        if let Some(current) =
            test_source_in_files(over.reading(), over.files(), &suite.inlines, test)?
            && let Some(diff) = suite.placed.diff(test, &current)
            && diff.changed()
        {
            changed_tests.insert(test.clone());
            changed_diffs.push(diff.to_string());
        }
    }
    if !changed_diffs.is_empty() {
        out.push_str("\nTests changed since initial placement (`placed.tsv` diffs):\n");
        for diff in changed_diffs {
            let _ = writeln!(out, "{diff}");
        }
    }
    let evidence = collect_mechanical_evidence(over, suite, shape, &changed_tests)?;
    out.push_str(&format_mechanical_evidence(
        &evidence.coverage,
        &evidence.mutation,
    ));
    push_statements(&mut out, &suite.statements);
    Ok(out)
}

struct MechanicalEvidence {
    coverage: Result<Vec<Unrun>, Unmeasured>,
    mutation: Result<MutationReport, Unmeasured>,
}

/// Probes external coverage and mutation tools before materializing any scratch workspace, then
/// collects available mechanical evidence bounded to `suite`'s active files and items.
fn collect_mechanical_evidence(
    over: &Over<'_>,
    suite: &CrateSuite,
    shape: &Shape,
    changed_tests: &BTreeSet<TestId>,
) -> Result<MechanicalEvidence, LayerError> {
    let (cov_probe, mut_probe) = (
        fair_accept::probe_coverage(over.check_runner(), over.check_env()),
        fair_accept::probe_mutants(over.check_runner(), over.check_env()),
    );
    let (cov_ok, mut_ok) = match (cov_probe, mut_probe) {
        (Err(coverage), Err(mutation)) => {
            return Ok(MechanicalEvidence {
                coverage: Err(coverage),
                mutation: Err(mutation),
            });
        }
        pair => pair,
    };
    let copy = super::steps::materialized(over, shape, over.files())?;
    let workspace = workspace_at(over, copy.path());
    let krate = suite.krate_path();
    let coverage = match cov_ok {
        Ok(()) => fair_accept::uncovered(workspace, &krate, COVERAGE_BOUND),
        Err(err) => Err(err),
    };
    let mutation = match mut_ok {
        Ok(()) => {
            let limit = mutant_limit_for_suite(over, suite, changed_tests)?;
            fair_accept::survivors(workspace, &krate, &limit, MUTANTS_BOUND)
        }
        Err(err) => Err(err),
    };
    Ok(MechanicalEvidence { coverage, mutation })
}

/// Builds a bounded `MutantLimit` scoped to the crate's own source files and file-local
/// functions/methods of newly placed or changed intents. Falls back to file-only scope (`items`
/// empty) whenever any focused item is a type/trait impl that does not map directly to a single
/// `cargo-mutants -F` function pattern.
fn mutant_limit_for_suite(
    over: &Over<'_>,
    suite: &CrateSuite,
    changed_tests: &BTreeSet<TestId>,
) -> Result<MutantLimit, LayerError> {
    let Some(plan) = &suite.plan else {
        return Ok(MutantLimit::default());
    };
    let focus: Vec<&fair_accept::Intent> = plan
        .intents
        .iter()
        .filter(|i| {
            i.status == IntentStatus::Placed || i.tests.iter().any(|t| changed_tests.contains(t))
        })
        .collect();
    let mut files = BTreeSet::new();
    let mut items = BTreeSet::new();
    let mut all_items_mappable = true;
    for intent in focus {
        let mut all_items: Vec<&fair_accept::ItemPath> = intent.items.iter().collect();
        for stmt_id in intent.statements.keys() {
            if let Some(stmt) = suite.statements.iter().find(|s| s.id == *stmt_id) {
                all_items.extend(stmt.tied.iter());
            }
        }
        for item in all_items {
            let Some(read_item) = over.reading().item_at(&suite.code, &item.path)? else {
                continue;
            };
            let Some(key) = read_item.key() else {
                continue;
            };
            let Some(rel) = suite.code.holds(key.path()) else {
                continue;
            };
            files.insert(PathBuf::from(rel.as_str()));
            let symbol = key.symbol().to_string();
            let pattern = read_item
                .code()
                .and_then(|code| mutant_symbol_pattern(code.kind(), &symbol));
            match pattern {
                Some(pat) => {
                    items.insert(pat);
                }
                None => all_items_mappable = false,
            }
        }
    }
    let items = if all_items_mappable && items.len() <= MAX_MUTANT_ITEMS {
        items.into_iter().collect()
    } else {
        Vec::new()
    };
    Ok(MutantLimit {
        files: files.into_iter().collect(),
        items,
    })
}

/// Formats a file-local Rust symbol from `fair-code` as a literal regex for `cargo-mutants -F`
/// when it is a free function or inherent method (`fn_name` or `Type::method`). Returns `None`
/// for non-function items (structs, enums, consts) and trait impl methods (`<Type as Trait>::m`)
/// so callers fall back to file-level `-f` scoping rather than matching zero mutants.
pub(super) fn mutant_symbol_pattern(kind: ItemKind, symbol: &str) -> Option<String> {
    if (kind != ItemKind::FUNCTION && kind != ItemKind::METHOD)
        || symbol.is_empty()
        || symbol.contains('<')
    {
        return None;
    }
    let mut escaped = String::with_capacity(symbol.len());
    for ch in symbol.chars() {
        if matches!(
            ch,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
        ) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    Some(escaped)
}

/// Formats coverage and mutation telemetry (or transparent unavailability notes) for a `Review`
/// brief.
pub(super) fn format_mechanical_evidence(
    coverage: &Result<Vec<Unrun>, Unmeasured>,
    mutation: &Result<MutationReport, Unmeasured>,
) -> String {
    let mut out = String::from("\nMechanical review evidence:\n");
    match coverage {
        Ok(unrun) if unrun.is_empty() => {
            out.push_str(
                "- Coverage (`cargo-llvm-cov`): all executable lines under `src/` were run by the suite.\n",
            );
        }
        Ok(unrun) => {
            let _ = writeln!(
                out,
                "- Coverage (`cargo-llvm-cov`): {} file(s) have unrun or partially covered lines (prioritize wrong patches targeting these branches):",
                unrun.len()
            );
            for entry in unrun.iter().take(MAX_EVIDENCE_ITEMS) {
                let _ = writeln!(out, "  - {entry}");
            }
            if unrun.len() > MAX_EVIDENCE_ITEMS {
                let _ = writeln!(
                    out,
                    "  - ... and {} more file(s)",
                    unrun.len() - MAX_EVIDENCE_ITEMS
                );
            }
        }
        Err(err) => {
            let _ = writeln!(
                out,
                "- Coverage unavailable: {err}. Review without coverage telemetry."
            );
        }
    }
    match mutation {
        Ok(report) => {
            let _ = writeln!(
                out,
                "- Mutation (`cargo-mutants`): {} survived, {} caught, {} unviable, {} timed out.",
                report.survivors.len(),
                report.caught,
                report.unviable,
                report.timeouts
            );
            if !report.survivors.is_empty() {
                out.push_str(
                    "  Treat surviving mutants as strong leads for wrong patches (filter out equivalent or contrived mutations):\n",
                );
                for mutant in report.survivors.iter().take(MAX_EVIDENCE_ITEMS) {
                    let _ = writeln!(out, "  - {mutant}");
                }
                if report.survivors.len() > MAX_EVIDENCE_ITEMS {
                    let _ = writeln!(
                        out,
                        "  - ... and {} more survivor(s)",
                        report.survivors.len() - MAX_EVIDENCE_ITEMS
                    );
                }
            }
        }
        Err(err) => {
            let _ = writeln!(
                out,
                "- Mutation telemetry unavailable: {err}. Review without mutation telemetry."
            );
        }
    }
    out
}

fn judge_asks(suite: &CrateSuite) -> String {
    let mut out = format!(
        "Rule on each item below for `{}` from the design statements and code.\n",
        suite.code
    );
    let unruled_failures = suite.review.unruled_failures();
    if !unruled_failures.is_empty() {
        out.push_str("\nReal-code test failures (rule `real<TAB><target>:<test_name><TAB><code|test><TAB><rationale>`):\n");
        for failure in unruled_failures {
            let _ = writeln!(
                out,
                "- `real` test `{}:{}` (intent `{}`): {} on the real code.",
                failure.test.target,
                failure.test.name,
                failure.intent,
                ran_word(&failure.outcome),
            );
        }
    }
    let unruled_counters = suite.review.unruled_counters();
    if !unruled_counters.is_empty() {
        out.push_str("\nCounterexamples (rule `counter<TAB><id><TAB><slip|contrived|upheld|overturned><TAB><rationale>`):\n");
        for counter in unruled_counters {
            let _ = write!(
                out,
                "- `counter` `{}` (intent `{}`, {} patch, {}): {}\n```diff\n{}\n```\n",
                counter.id,
                counter.intent,
                counter.direction,
                counter.outcome,
                counter.claim,
                counter.diff,
            );
        }
    }
    push_statements(&mut out, &suite.statements);
    out
}

fn dispute_asks(suite: &CrateSuite) -> String {
    let mut out = format!(
        "A code task's result failed one or more guarding tests of `{}`, and its worker filed a dispute finding.\nRule on each disputed test as `real<TAB><target>:<test_name><TAB><code|test><TAB><rationale>`:\n- `code`: the result breaks the design (keep the test guarding).\n- `test`: the result satisfies the design and the test over-specifies it (send test back to writer and allow the result).\n\nGuarding tests:\n",
        suite.code
    );
    for test in &suite.guarding {
        let _ = writeln!(out, "- `{}:{}`", test.target, test.name);
    }
    push_statements(&mut out, &suite.statements);
    out
}

pub(super) fn failed_test_told(suite: &CrateSuite, test: &TestId, outcome: &RunOutcome) -> String {
    let mut told = format!(
        "The guarding test `{}:{}` of `{}` {} on this result.",
        test.target,
        test.name,
        test.krate.display(),
        ran_word(outcome),
    );
    if let Some(why) = suite.review.guard_ruling(test) {
        let _ = write!(
            told,
            " A judge ruled that this test checks the design: {why}"
        );
    }
    told.push_str(" Fix the code so the test passes.");
    if suite.review.guard_ruling(test).is_none() {
        let _ = write!(
            told,
            " If the test asserts something the design leaves free, report a `concrete edit needed` finding at `{}` naming `{}:{}` with the failure and why the design allows your result; a judge rules on it ahead of this task.",
            suite.plan_file(),
            test.target,
            test.name,
        );
    }
    told
}

fn push_plan_summary(out: &mut String, plan: &fair_accept::TestPlan) {
    for intent in &plan.intents {
        let stmts: Vec<&str> = intent.statements.keys().map(String::as_str).collect();
        let tests: Vec<String> = intent
            .tests
            .iter()
            .map(|t| format!("{}:{}", t.target, t.name))
            .collect();
        let _ = writeln!(
            out,
            "- `{}` [{} | {}] stmts=[{}] tests=[{}]: {}",
            intent.id,
            intent.status,
            intent.placement,
            stmts.join(", "),
            tests.join(", "),
            intent.summary,
        );
    }
    if !plan.deferrals.is_empty() {
        out.push_str("Deferrals:\n");
        for defer in &plan.deferrals {
            let stmts: Vec<&str> = defer.statements.keys().map(String::as_str).collect();
            let _ = writeln!(
                out,
                "- `{}` [{}] stmts=[{}]: {}",
                defer.id,
                defer.kind,
                stmts.join(", "),
                defer.why
            );
        }
    }
}

fn push_statements(out: &mut String, statements: &[fair_accept::Statement]) {
    out.push_str("\nDesign statements of this crate (vocabulary for links):\n");
    for stmt in statements {
        let tied: Vec<String> = stmt.tied.iter().map(|i| format!("`{i}`")).collect();
        let _ = writeln!(
            out,
            "- `{}` ({}, {}): {} [tied: {}]",
            stmt.id,
            stmt.class,
            stmt.obligation,
            stmt.text,
            tied.join(", "),
        );
    }
}

/// Pushes stubbed production source of `dir` (`todo!()` bodies), omitting accepted inline tests.
fn push_source(over: &Over<'_>, dir: &RepoDir, out: &mut String) -> Result<(), LayerError> {
    out.push_str("\nThe crate's source, with function bodies cut to `todo!()`:\n");
    let code = over.reading();
    for path in over.files().paths(&dir.below(&SOURCE))? {
        if path.extension() != Some("rs") || fair_rust_tests::accepted_file(dir, &path) {
            continue;
        }
        let Some(stub) = code.read(&path)?.and_then(fair_code::ReadFile::stub) else {
            continue;
        };
        let _ = write!(out, "\n`{path}`:\n```rust\n{}\n```\n", stub.as_str());
    }
    Ok(())
}

pub(super) fn ran_word(outcome: &RunOutcome) -> String {
    match outcome {
        RunOutcome::Passed => "passed".to_owned(),
        RunOutcome::Failed { site: Some(site) } => format!("failed at {site}"),
        RunOutcome::Failed { site: None } => "failed".to_owned(),
        RunOutcome::Missing => "is not in its target".to_owned(),
        RunOutcome::Unbuilt { src, reason } => format!(
            "did not build ({} built): {reason}",
            if *src { "`src`" } else { "not even `src`" }
        ),
        RunOutcome::OutOfScope(why) => {
            format!("did not run, since the patch left scope: {why}")
        }
        RunOutcome::Unapplied(why) => format!("did not run, since the patch did not apply: {why}"),
        RunOutcome::Unanswered(why) => format!("gave no answer: {why}"),
    }
}
