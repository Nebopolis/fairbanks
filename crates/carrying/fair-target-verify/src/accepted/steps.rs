//! Step acceptance handlers, parsers, and scratch-workspace patch execution for the crate-level
//! `accepted_tests` pipeline.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use fair_accept::{
    DeferKind, Deferral, Direction, Failure, Intent, IntentStatus, ItemPath, Patch,
    PlacedSnapshots, Placement, RunOutcome, TestId, TestKind, TestPlan, TestTarget, Verdict,
    Workspace, default_budget, stamp_statements,
};
use fair_base::{CitedText, Files, FilesAs as _, RepoDir, RepoPath, Unparsed};
use fair_form::Printout;
use fair_layer::{Accepting, LayerError, Offered, Over, TaskOver, Writing};
use fair_os::{Disk, Scratch, WholeFile as _};

use crate::suite::PlainText;

use super::briefs::ran_word;
use super::review::{MAX_PLAN_SEND_BACKS, PatchOutcome, RealFailure, SuiteCounter, SuiteReview};
use super::{
    CrateSuite, Phase, Shape, crate_scope, krate_text_of, suites_of, test_source_in_files, wiring,
};

const DRAFT_PLAN: RepoPath = fair_base::fixed!(RepoPath, "draft-plan.tsv");
const PLAN_REVIEW: RepoPath = fair_base::fixed!(RepoPath, "plan-review.tsv");
const WRITTEN: RepoPath = fair_base::fixed!(RepoPath, "written.tsv");
const VERDICTS: RepoPath = fair_base::fixed!(RepoPath, "verdicts.tsv");

pub(super) fn accept_task(
    task: &TaskOver<'_, Shape>,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let shape = task.shape();
    let files = offered.files();
    for suite in suites_of(task) {
        let mut plan = suite.plan.clone();
        let mut placed = suite.placed.clone();
        let mut review = suite.review.clone();

        let direct_edits = direct_state_file_edits(suite, offered);
        let refused = if !direct_edits.is_empty() {
            direct_edits
        } else if suite.disputed(task) {
            accept_dispute(suite, files, &mut plan, &mut review, out)?
        } else {
            match suite.phase {
                Phase::Plan => accept_plan(
                    task.over(),
                    (suite, shape),
                    files,
                    &mut plan,
                    &mut review,
                    out,
                )?,
                Phase::PlanReview => accept_plan_review(
                    task.over(),
                    suite,
                    files,
                    (&mut plan, &mut placed, &mut review),
                    out,
                )?,
                Phase::Write => accept_write(
                    task.over(),
                    (suite, shape),
                    files,
                    (&mut plan, &mut placed, &mut review),
                    out,
                )?,
                Phase::Review => accept_review(
                    task.over(),
                    (suite, shape),
                    files,
                    (&mut plan, &mut review),
                    out,
                )?,
                Phase::Judge => accept_judge(suite, files, (&mut plan, &mut review), out)?,
                Phase::Breaks => {
                    rerun_breaking(task.over(), (suite, shape), files, &mut review, out)?
                }
                Phase::AwaitBodies | Phase::Exhausted | Phase::Settled => Vec::new(),
            }
        };

        for why in refused {
            out.refuse(CitedText::new().text(&format!("{}: {why}", suite.folder)));
        }
        if !out.has_refusals() {
            if let Some(next_plan) = &plan
                && suite.plan.as_ref() != Some(next_plan)
            {
                out.write(suite.plan_file(), next_plan)?;
            }
            if placed != suite.placed {
                out.write(suite.placed_file(), &placed)?;
            }
            if review != suite.review {
                out.write(suite.review_file(), &review)?;
            }
        }
    }
    Ok(())
}

/// Refuses direct worker edits to host-managed state files (`plan.tsv`, `placed.tsv`, `review.tsv`).
fn direct_state_file_edits(suite: &CrateSuite, offered: &Offered<'_>) -> Vec<String> {
    let mut refused = Vec::new();
    for path in [suite.plan_file(), suite.placed_file(), suite.review_file()] {
        if offered.changed().holds(&path) {
            refused.push(format!(
                "do not edit host-managed `{path}` directly; write only in your working folder"
            ));
        }
    }
    refused
}

fn accept_plan(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    plan_slot: &mut Option<TestPlan>,
    review: &mut SuiteReview,
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    let path = suite.step_file(&DRAFT_PLAN);
    let Some(PlainText(text)) = files.read_as::<PlainText>(&path)?.present()? else {
        return Ok(vec![format!("no `{DRAFT_PLAN}` holds your drafted plan")]);
    };
    let floor = default_budget(suite.statements.len(), suite.existing_tests.len());
    let budget = suite.plan.as_ref().map_or(floor, |p| p.budget.max(floor));
    let (mut next_plan, mut refused) = parse_draft_plan(suite, &text, budget);
    if !refused.is_empty() {
        return Ok(refused);
    }
    validate_inline_placements(over, (suite, shape), &mut next_plan, &mut refused)?;
    // Preserve `Accepted`/`Placed` status for unchanged, non-stale intents before checking budget.
    let mut preserved_tests = BTreeSet::new();
    if let Some(prev) = &suite.plan {
        let stale: BTreeSet<String> = prev.stale_intents(&suite.statements).into_iter().collect();
        for intent in &mut next_plan.intents {
            if intent.status == IntentStatus::Planned
                && !stale.contains(&intent.id)
                && let Some(old) = prev.intent(&intent.id)
                && old.placement == intent.placement
                && old.statements == intent.statements
                && old.summary == intent.summary
                && matches!(old.status, IntentStatus::Accepted | IntentStatus::Placed)
                && !old.tests.is_empty()
            {
                intent.status = old.status;
                intent.tests = old.tests.clone();
                intent.items = old.items.clone();
                preserved_tests.extend(old.tests.iter().cloned());
            } else if intent.status == IntentStatus::Retained {
                preserved_tests.extend(intent.tests.iter().cloned());
            }
        }
    }
    if next_plan.projected_size() > next_plan.budget {
        refused.push(format!(
            "projected test count {} exceeds crate budget {}",
            next_plan.projected_size(),
            next_plan.budget
        ));
    }
    refused.extend(next_plan.validate());
    if !refused.is_empty() {
        return Ok(refused);
    }
    let keep_carried_slips = review.plan_feedback.is_some();
    *plan_slot = Some(next_plan);
    review.turn += 1;
    review.plan_feedback = None;
    review.pre_body_send_backs = 0;
    review.send_backs = 0;
    review.reviewed_digest = None;
    review.failures.clear();
    review.counters.clear();
    if !keep_carried_slips {
        review.carried_slips.clear();
    }
    review
        .upheld_guards
        .retain(|(test, _)| preserved_tests.contains(test));
    clear_step(suite, files, out)?;
    Ok(Vec::new())
}

fn accept_plan_review(
    over: &Over<'_>,
    suite: &CrateSuite,
    files: &dyn Files,
    (plan_slot, placed, review): (
        &mut Option<TestPlan>,
        &mut PlacedSnapshots,
        &mut SuiteReview,
    ),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    let path = suite.step_file(&PLAN_REVIEW);
    let Some(PlainText(text)) = files.read_as::<PlainText>(&path)?.present()? else {
        return Ok(vec![format!(
            "no `{PLAN_REVIEW}` holds your plan review decision"
        )]);
    };
    let Some(line) = text
        .lines()
        .find(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
    else {
        return Ok(vec![format!("`{PLAN_REVIEW}` is empty")]);
    };
    let Some((decision, note)) = line.split_once('\t') else {
        return Ok(vec![format!(
            "`{line}`: write `approve<TAB><summary>` or `revise<TAB><feedback>`"
        )]);
    };
    let Some(plan) = plan_slot.as_mut() else {
        return Ok(vec!["no plan.tsv exists to review".to_owned()]);
    };
    match decision.trim() {
        "approve" => {
            if note.trim().is_empty() {
                return Ok(vec!["`approve` needs a short summary".to_owned()]);
            }
            plan.reviewed = true;
            review.plan_rounds = 0;
            review.plan_feedback = None;
            // Freeze incumbent retained test sources at approval so later edits surface diffs.
            for retained in plan.retained_tests() {
                if let Some(src) = fair_accept::test_source(over.reading(), &retained)? {
                    placed.freeze(retained, src);
                }
            }
        }
        "revise" => {
            if note.trim().is_empty() {
                return Ok(vec!["`revise` needs concrete feedback".to_owned()]);
            }
            if review.plan_rounds >= MAX_PLAN_SEND_BACKS {
                return Ok(vec![
                    "plan revision send-back is already spent; write `approve<TAB><notes>`"
                        .to_owned(),
                ]);
            }
            plan.reviewed = false;
            review.plan_rounds += 1;
            review.plan_feedback = Some(note.trim().to_owned());
        }
        other => {
            return Ok(vec![format!(
                "unknown decision `{other}`: write `approve` or `revise`"
            )]);
        }
    }
    review.turn += 1;
    clear_step(suite, files, out)?;
    Ok(Vec::new())
}

fn accept_write(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    (plan_slot, placed, review): (
        &mut Option<TestPlan>,
        &mut PlacedSnapshots,
        &mut SuiteReview,
    ),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    let Some(plan) = plan_slot.as_mut() else {
        return Ok(vec!["no plan.tsv exists".to_owned()]);
    };
    let path = suite.step_file(&WRITTEN);
    let Some(PlainText(text)) = files.read_as::<PlainText>(&path)?.present()? else {
        return Ok(vec![format!("no `{WRITTEN}` lists the tests you wrote")]);
    };
    let targets: BTreeSet<String> = suite.write_targets().into_iter().collect();
    let (mut written, mut refused) = parse_written(suite, plan, &targets, &text);
    if !refused.is_empty() {
        return Ok(refused);
    }
    validate_written_items(over, (suite, shape), &mut written, &mut refused)?;
    let reworkable = review.reworkable_tests();
    let other_active = check_preserved_tests(
        over,
        suite,
        files,
        plan,
        &targets,
        &reworkable,
        &mut refused,
    )?;
    if !refused.is_empty() {
        return Ok(refused);
    }

    let copy = materialized(over, shape, files)?;
    let workspace = Workspace::at(copy.path()).with_env(over.check_env());
    let tests_to_run: Vec<TestId> = written
        .iter()
        .map(|w| w.test.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let all_to_run: Vec<TestId> = tests_to_run
        .iter()
        .chain(other_active.iter())
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let scope = crate_scope(&suite.krate_path());
    let ran = if suite.has_skeleton_stubs() {
        fair_accept::run_on_stubs(workspace, &all_to_run, std::slice::from_ref(&scope))
    } else {
        fair_accept::run(workspace, &all_to_run, None, std::slice::from_ref(&scope))
    };
    let outcomes: BTreeMap<TestId, RunOutcome> = ran.into_iter().collect();
    validate_write_outcomes(suite, &written, &other_active, &outcomes, &mut refused);
    if refused.is_empty() && suite.has_skeleton_stubs() {
        refused.extend(fair_accept::lint_tests_on_stubs(workspace, &tests_to_run));
    }
    if !refused.is_empty() {
        return Ok(refused);
    }

    // Freeze exact Rust sources of newly placed tests in `placed.tsv` and update plan intents.
    freeze_and_apply_written(
        over,
        suite,
        files,
        &written,
        &tests_to_run,
        &reworkable,
        plan,
        placed,
    )?;

    if suite.has_skeleton_stubs() {
        finalize_pre_body_write(&targets, &tests_to_run, review);
        clear_step(suite, files, out)?;
        return Ok(Vec::new());
    }

    let real_failures = collect_real_failures(&written, &outcomes);
    let replay_refused =
        finalize_post_body_write(workspace, suite, plan, review, &tests_to_run, real_failures);
    if !replay_refused.is_empty() {
        return Ok(replay_refused);
    }
    clear_step(suite, files, out)?;
    Ok(Vec::new())
}

fn finalize_post_body_write(
    workspace: Workspace<'_>,
    suite: &CrateSuite,
    plan: &TestPlan,
    review: &mut SuiteReview,
    tests_to_run: &[TestId],
    real_failures: Vec<RealFailure>,
) -> Vec<String> {
    let had_upheld_counters = !review.upheld_problems().is_empty();
    let had_unfounded_failures = !review.unfounded_failures().is_empty();
    if had_upheld_counters {
        if real_failures.is_empty() {
            let refused = replay_upheld(workspace, suite, plan, review);
            if !refused.is_empty() {
                return refused;
            }
        }
        review.send_backs += 1;
        review.counters.clear();
    } else if had_unfounded_failures && !real_failures.is_empty() {
        review.send_backs += 1;
    }
    review.turn += 1;
    review.failures = real_failures;
    review.reviewed_digest = None;
    review
        .upheld_guards
        .retain(|(test, _)| !tests_to_run.contains(test));
    Vec::new()
}

fn validate_write_outcomes(
    suite: &CrateSuite,
    written: &[WrittenEntry],
    other_active: &[TestId],
    outcomes: &BTreeMap<TestId, RunOutcome>,
    refused: &mut Vec<String>,
) {
    let has_skeleton_stubs = suite.has_skeleton_stubs();
    for entry in written {
        let outcome = outcomes
            .get(&entry.test)
            .cloned()
            .unwrap_or(RunOutcome::Missing);
        let ok = if has_skeleton_stubs && entry.test.target == TestTarget::CompileFail {
            outcome == RunOutcome::Passed
        } else {
            matches!(outcome, RunOutcome::Passed | RunOutcome::Failed { .. })
        };
        if !ok {
            refused.push(format!(
                "`{}:{}` {} on the code",
                entry.test.target,
                entry.test.name,
                ran_word(&outcome)
            ));
        }
    }
    for test in other_active {
        let outcome = outcomes.get(test).cloned().unwrap_or(RunOutcome::Missing);
        let ok = if !has_skeleton_stubs || test.target == TestTarget::CompileFail {
            outcome == RunOutcome::Passed
        } else if outcome == RunOutcome::Passed {
            true
        } else {
            super::failure_hits_stub(suite, &outcome)
        };
        if !ok {
            refused.push(format!(
                "writing tests broke existing test `{}:{}` ({})",
                test.target,
                test.name,
                ran_word(&outcome)
            ));
        }
    }
}

/// Verifies untouched retained tests were neither removed nor edited, verifies non-targeted active
/// tests still exist, and returns those non-targeted active tests for regression checking.
fn check_preserved_tests(
    over: &Over<'_>,
    suite: &CrateSuite,
    files: &dyn Files,
    plan: &TestPlan,
    targets: &BTreeSet<String>,
    reworkable: &BTreeSet<TestId>,
    refused: &mut Vec<String>,
) -> Result<Vec<TestId>, LayerError> {
    for retained in plan.retained_tests() {
        if reworkable.contains(&retained) {
            continue;
        }
        match test_source_in_files(over.reading(), files, &suite.inlines, &retained)? {
            None => refused.push(format!(
                "retained incumbent test `{}:{}` was removed; keep untouched retained tests as they are",
                retained.target, retained.name
            )),
            Some(current) => {
                if let Some(diff) = suite.placed.diff(&retained, &current)
                    && diff.changed()
                {
                    refused.push(format!(
                        "retained incumbent test `{}:{}` was modified; keep untouched retained tests as they are",
                        retained.target, retained.name
                    ));
                }
            }
        }
    }
    let mut other_active = BTreeSet::new();
    for intent in &plan.intents {
        // A planned intent holds tests only where a dispute blamed another of them.
        if intent.status != IntentStatus::Planned && targets.contains(&intent.id) {
            continue;
        }
        for test in &intent.tests {
            if reworkable.contains(test) {
                continue;
            }
            if test_source_in_files(over.reading(), files, &suite.inlines, test)?.is_none() {
                refused.push(format!(
                    "existing test `{}:{}` of untouched intent `{}` was removed",
                    test.target, test.name, intent.id
                ));
            } else {
                other_active.insert(test.clone());
            }
        }
    }
    Ok(other_active.into_iter().collect())
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal write-acceptance helper"
)]
fn freeze_and_apply_written(
    over: &Over<'_>,
    suite: &CrateSuite,
    files: &dyn Files,
    written: &[WrittenEntry],
    tests_to_run: &[TestId],
    reworkable: &BTreeSet<TestId>,
    plan: &mut TestPlan,
    placed: &mut PlacedSnapshots,
) -> Result<(), LayerError> {
    for test in tests_to_run {
        if let Some(src) = test_source_in_files(over.reading(), files, &suite.inlines, test)? {
            placed.freeze(test.clone(), src);
        }
    }
    apply_written(written, reworkable, plan);
    Ok(())
}

/// Gives each intent `written` names its tests there. A retained intent, and a planned one whose
/// other tests a dispute left standing, keeps each test but those of `reworkable`.
pub(super) fn apply_written(
    written: &[WrittenEntry],
    reworkable: &BTreeSet<TestId>,
    plan: &mut TestPlan,
) {
    let mut by_intent: BTreeMap<String, (BTreeSet<TestId>, BTreeSet<ItemPath>)> = BTreeMap::new();
    for entry in written {
        let slot = by_intent.entry(entry.intent.clone()).or_default();
        slot.0.insert(entry.test.clone());
        slot.1.extend(entry.items.iter().cloned());
    }
    for (intent_id, (tests, items)) in by_intent {
        if let Some(intent) = plan.intent_mut(&intent_id) {
            if matches!(
                intent.status,
                IntentStatus::Retained | IntentStatus::Planned
            ) {
                // The blamed tests go, uneditable `src/` incumbent tests among them.
                intent.tests.retain(|t| !reworkable.contains(t));
                intent.tests.extend(tests);
            } else {
                intent.tests = tests;
            }
            if !items.is_empty() {
                intent.items = items;
            }
            intent.status = IntentStatus::Placed;
        }
    }
}

fn finalize_pre_body_write(
    targets: &BTreeSet<String>,
    tests_to_run: &[TestId],
    review: &mut SuiteReview,
) {
    let had_targeted_unfounded = review
        .unfounded_failures()
        .iter()
        .any(|f| targets.contains(&f.intent) || tests_to_run.contains(&f.test));
    if had_targeted_unfounded {
        review.pre_body_send_backs += 1;
    }
    review.turn += 1;
    review
        .failures
        .retain(|f| !targets.contains(&f.intent) && !tests_to_run.contains(&f.test));
    review.reviewed_digest = None;
    review
        .upheld_guards
        .retain(|(test, _)| !tests_to_run.contains(test));
}

fn collect_real_failures(
    written: &[WrittenEntry],
    outcomes: &BTreeMap<TestId, RunOutcome>,
) -> Vec<RealFailure> {
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    for entry in written {
        if let Some(outcome @ RunOutcome::Failed { .. }) = outcomes.get(&entry.test)
            && seen.insert(entry.test.clone())
        {
            failures.push(RealFailure {
                intent: entry.intent.clone(),
                test: entry.test.clone(),
                outcome: outcome.clone(),
                ruling: None,
            });
        }
    }
    failures
}

fn replay_upheld(
    workspace: Workspace<'_>,
    suite: &CrateSuite,
    plan: &TestPlan,
    review: &SuiteReview,
) -> Vec<String> {
    let active_tests: Vec<TestId> = plan
        .intents
        .iter()
        .filter(|i| i.status != IntentStatus::Planned)
        .flat_map(|i| i.tests.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut refused = Vec::new();
    for problem in review.upheld_problems() {
        let patch = Patch {
            direction: problem.direction,
            diff: problem.diff.clone(),
            claim: problem.claim.clone(),
        };
        match run_patch_on_suite(workspace, &suite.krate_path(), &active_tests, &patch) {
            Ok(outcome) => refused.extend(replay_upheld_refusal(problem, &outcome)),
            Err(why) => refused.push(unanswered_patch(&patch, &why)),
        }
    }
    refused
}

/// Returns a refusal when an applicable upheld patch is still undecided, or `None` when decided or
/// stale against `src/`.
pub(super) fn replay_upheld_refusal(
    problem: &SuiteCounter,
    outcome: &PatchOutcome,
) -> Option<String> {
    match (problem.direction, outcome) {
        (Direction::Wrong, PatchOutcome::Caught(_))
        | (Direction::Permitted, PatchOutcome::Clean)
        | (
            _,
            PatchOutcome::Unapplied(_)
            | PatchOutcome::OutOfScope(_)
            | PatchOutcome::Unbuilt { src: false, .. },
        ) => None,
        _ => Some(format!(
            "reworked suite still fails to decide upheld {} patch [{}] ({}): {}",
            problem.direction, problem.id, problem.claim, outcome
        )),
    }
}

fn accept_review(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    (plan_slot, review): (&mut Option<TestPlan>, &mut SuiteReview),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    let Some(plan) = plan_slot.as_mut() else {
        return Ok(vec!["no plan.tsv exists".to_owned()]);
    };
    let Some(step) = suite.step() else {
        return Ok(Vec::new());
    };
    let parsed = match offered_patches(plan, &step, files)? {
        Ok(parsed) => parsed,
        Err(refused) => return Ok(refused),
    };

    let copy = materialized(over, shape, files)?;
    let workspace = Workspace::at(copy.path()).with_env(over.check_env());
    let active_tests = suite.active_tests();

    // Baseline check: every active test must compile and pass on the unpatched crate before
    // counterexample patches can settle the suite.
    let scope = crate_scope(&suite.krate_path());
    let ran = fair_accept::run(workspace, &active_tests, None, &[scope]);
    let unpatched = match unpatched_failures(plan, ran) {
        Ok(failures) => failures,
        Err(unanswered) => return Ok(unanswered),
    };
    if !unpatched.is_empty() {
        review.turn += 1;
        review.failures = unpatched;
        review.counters.clear();
        review.reviewed_digest = None;
        clear_step(suite, files, out)?;
        return Ok(Vec::new());
    }

    let mut refused = Vec::new();
    let mut counters = Vec::new();
    let mut tested_wrong = 0usize;
    for (next_id, (_, intent, patch)) in (review.next_counter_id()..).zip(parsed) {
        let ran = run_patch_on_suite(workspace, &suite.krate_path(), &active_tests, &patch);
        let outcome = match ran {
            Ok(outcome) => outcome,
            Err(why) => {
                refused.push(unanswered_patch(&patch, &why));
                continue;
            }
        };
        if patch.direction == Direction::Wrong && outcome.tested_wrong() {
            tested_wrong += 1;
        }
        counters.push(SuiteCounter {
            id: next_id,
            intent,
            direction: patch.direction,
            claim: patch.claim,
            diff: patch.diff,
            outcome,
            verdict: None,
        });
    }
    if !refused.is_empty() {
        return Ok(refused);
    }
    if tested_wrong < 2 {
        let details: Vec<String> = counters
            .iter()
            .filter(|c| c.direction == Direction::Wrong && !c.outcome.tested_wrong())
            .map(|c| format!("`{}`: {}", c.claim, c.outcome))
            .collect();
        return Ok(vec![format!(
            "only {tested_wrong} wrong patch(es) compiled and ran the test suite; provide at least 2 runnable wrong patches ({})",
            details.join("; ")
        )]);
    }

    let unanswered = replay_carried_slips(workspace, suite, &active_tests, review, &mut counters);
    if !unanswered.is_empty() {
        return Ok(unanswered);
    }

    review.turn += 1;
    review.counters = counters;
    review.reviewed_digest = Some(suite.suite_digest.clone());
    // Settle immediately only when every new counter passed/caught AND no carried slip survived.
    if review.unruled_counters().is_empty() && review.upheld_problems().is_empty() {
        for intent in &mut plan.intents {
            if intent.status == IntentStatus::Placed {
                intent.status = IntentStatus::Accepted;
            }
        }
    }
    clear_step(suite, files, out)?;
    Ok(Vec::new())
}

/// A patch a reviewer wrote: its file, the intent it names, and what it changes.
type OfferedPatch = (RepoPath, String, Patch);

/// The patches a reviewer wrote in its folder `step`, each with its file and the intent it names, or why they are refused.
fn offered_patches(
    plan: &TestPlan,
    step: &RepoDir,
    files: &dyn Files,
) -> Result<Result<Vec<OfferedPatch>, Vec<String>>, LayerError> {
    let mut patch_files = Vec::new();
    for path in files.paths(step)? {
        if let Some(dir) = direction_of(&path) {
            patch_files.push((path, dir));
        }
    }
    if patch_files.is_empty() {
        return Ok(Err(vec![
            "write counterexample patches (`wrong-<n>.diff` and `permitted-<n>.diff`) in your working folder".to_owned(),
        ]));
    }
    let mut parsed = Vec::new();
    let mut refused = Vec::new();
    for (path, direction) in patch_files {
        let Some(PlainText(text)) = files.read_as::<PlainText>(&path)?.present()? else {
            continue;
        };
        match parse_patch(direction, &text) {
            Ok((intent, patch)) => {
                if intent != "*" && plan.intent(&intent).is_none() {
                    refused.push(format!(
                        "`{path}` names unknown intent `{intent}` (use a plan intent id or `*`)"
                    ));
                } else {
                    parsed.push((path, intent, patch));
                }
            }
            Err(why) => refused.push(format!("`{path}`: {why}")),
        }
    }
    refused.extend(repeated_patches(&parsed));
    Ok(if refused.is_empty() {
        Ok(parsed)
    } else {
        Err(refused)
    })
}

/// What tells a reviewer or writer that nothing says how the tests end under `patch`.
fn unanswered_patch(patch: &Patch, why: &str) -> String {
    format!(
        "the tests gave no answer under the {} patch `{}`: {why}; submit again, or take a patch of your own out that never ends",
        patch.direction, patch.claim
    )
}

/// Refuses each patch that makes the change another one makes, whatever each claims.
pub(super) fn repeated_patches(parsed: &[OfferedPatch]) -> Vec<String> {
    let mut seen: BTreeMap<Vec<&str>, &RepoPath> = BTreeMap::new();
    let mut refused = Vec::new();
    for (path, _, patch) in parsed {
        let change = (patch.diff.lines())
            .map(str::trim_end)
            .filter(|line| !line.is_empty() && !line.starts_with("index "))
            .collect();
        if let Some(first) = seen.get(&change) {
            refused.push(format!(
                "`{path}` makes the same change as `{first}`; each patch is a change of its own"
            ));
        } else {
            seen.insert(change, path);
        }
    }
    refused
}

/// Replays any crate-wide (`*`) wrong slips carried across a bounded plan revision so a weak
/// revision cannot settle while the blind spot that triggered it still survives: a slip the tests
/// do not decide goes on as a counter of this review. Gives a refusal for each whose replay gave
/// no answer.
fn replay_carried_slips(
    workspace: Workspace<'_>,
    suite: &CrateSuite,
    active_tests: &[TestId],
    review: &mut SuiteReview,
    counters: &mut Vec<SuiteCounter>,
) -> Vec<String> {
    let mut unanswered = Vec::new();
    let mut next_id = counters.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    for mut slip in std::mem::take(&mut review.carried_slips) {
        let patch = Patch {
            direction: Direction::Wrong,
            diff: slip.diff.clone(),
            claim: slip.claim.clone(),
        };
        match run_patch_on_suite(workspace, &suite.krate_path(), active_tests, &patch) {
            Ok(outcome) if replay_upheld_refusal(&slip, &outcome).is_some() => {
                slip.id = next_id;
                next_id += 1;
                slip.outcome = outcome;
                counters.push(slip);
            }
            Ok(_) => {}
            Err(why) => unanswered.push(unanswered_patch(&patch, &why)),
        }
    }
    unanswered
}

/// The `RealFailure` rows of `ran`, how every active test ended on the unpatched workspace: one
/// that fails is routed to `Phase::Judge`, and one that is missing or does not build beside a
/// `src` that does is its own fault, routed directly to `Phase::Write`.
///
/// # Errors
/// The machine ended a run, or the crate's own `src` does not build. Neither is a test's fault, so
/// the review has nothing to judge and is refused.
pub(super) fn unpatched_failures(
    plan: &TestPlan,
    ran: Vec<(TestId, RunOutcome)>,
) -> Result<Vec<RealFailure>, Vec<String>> {
    let mut failures = Vec::new();
    let mut unanswered = Vec::new();
    for (test, outcome) in ran {
        if outcome == RunOutcome::Passed {
            continue;
        }
        if matches!(
            outcome,
            RunOutcome::Unanswered(_) | RunOutcome::Unbuilt { src: false, .. }
        ) {
            unanswered.push(format!(
                "test `{}:{}` {} on unpatched code, which is no fault of the test",
                test.target,
                test.name,
                ran_word(&outcome)
            ));
            continue;
        }
        let intent = plan
            .intents
            .iter()
            .find(|i| i.tests.contains(&test))
            .map_or_else(|| "*".to_owned(), |i| i.id.clone());
        let ruling = match &outcome {
            RunOutcome::Failed { .. } => None,
            _ => Some(Failure::Test(format!(
                "test `{}:{}` {} on unpatched code",
                test.target,
                test.name,
                ran_word(&outcome)
            ))),
        };
        failures.push(RealFailure {
            intent,
            test,
            outcome,
            ruling,
        });
    }
    if unanswered.is_empty() {
        Ok(failures)
    } else {
        Err(unanswered)
    }
}

fn accept_judge(
    suite: &CrateSuite,
    files: &dyn Files,
    (plan_slot, review): (&mut Option<TestPlan>, &mut SuiteReview),
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    let path = suite.step_file(&VERDICTS);
    let Some(PlainText(text)) = files.read_as::<PlainText>(&path)?.present()? else {
        return Ok(vec![format!("no `{VERDICTS}` holds your rulings")]);
    };
    let unruled_tests: Vec<TestId> = review
        .failures
        .iter()
        .filter(|f| f.ruling.is_none())
        .map(|f| f.test.clone())
        .collect();
    let krate = suite.krate_path();
    let mut real_rulings: BTreeMap<TestId, (String, String)> = BTreeMap::new();
    let mut counter_rulings: BTreeMap<usize, (String, String)> = BTreeMap::new();
    let mut refused = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
    {
        match parse_verdict_line(line) {
            Ok(ParsedVerdict::Real { test, call, why }) => {
                match resolve_test_ref(&krate, &test, &unruled_tests) {
                    Ok(tid) => {
                        if real_rulings.insert(tid.clone(), (call, why)).is_some() {
                            refused.push(format!(
                                "duplicate real ruling for `{}:{}`",
                                tid.target, tid.name
                            ));
                        }
                    }
                    Err(err) => refused.push(format!("`{line}`: {err}")),
                }
            }
            Ok(ParsedVerdict::Counter { id, call, why }) => {
                if counter_rulings.insert(id, (call, why)).is_some() {
                    refused.push(format!("duplicate counter ruling for `{id}`"));
                }
            }
            Err(why) => refused.push(format!("`{line}`: {why}")),
        }
    }
    for failure in review.failures.iter_mut().filter(|f| f.ruling.is_none()) {
        let Some((call, why)) = real_rulings.remove(&failure.test) else {
            refused.push(format!(
                "no ruling on real failure `{}:{}`",
                failure.test.target, failure.test.name
            ));
            continue;
        };
        match Failure::read(&call, why) {
            Ok(ruling) => failure.ruling = Some(ruling),
            Err(err) => refused.push(format!(
                "`{}:{}`: {err}",
                failure.test.target, failure.test.name
            )),
        }
    }
    for counter in review
        .counters
        .iter_mut()
        .filter(|c| c.outcome.needs_judge() && c.verdict.is_none())
    {
        let Some((call, why)) = counter_rulings.remove(&counter.id) else {
            refused.push(format!("no ruling on counter `{}`", counter.id));
            continue;
        };
        match Verdict::read(counter.direction, &call, why) {
            Ok(verdict) => counter.verdict = Some(verdict),
            Err(err) => refused.push(format!("counter `{}`: {err}", counter.id)),
        }
    }
    for extra in real_rulings.keys() {
        refused.push(format!(
            "unexpected real ruling for `{}:{}`",
            extra.target, extra.name
        ));
    }
    for extra in counter_rulings.keys() {
        refused.push(format!("unexpected counter ruling for `{extra}`"));
    }
    if !refused.is_empty() {
        return Ok(refused);
    }

    if let Some(plan) = plan_slot.as_mut() {
        apply_judge_outcome(suite, plan, review);
    }
    review.turn += 1;
    clear_step(suite, files, out)?;
    Ok(Vec::new())
}

/// Applies post-review judge outcomes to `plan` and `review`: settles `Placed` intents when zero
/// problems were upheld, or triggers one bounded post-body plan revision (`revision: 0 -> 1`) when
/// only crate-wide (`*`) wrong slips were upheld.
fn apply_judge_outcome(suite: &CrateSuite, plan: &mut TestPlan, review: &mut SuiteReview) {
    if review.reviewed_digest.as_deref() != Some(suite.suite_digest.as_str())
        || review.has_code_break()
        || !review.unfounded_failures().is_empty()
    {
        return;
    }
    let upheld = review.upheld_problems();
    if upheld.is_empty() {
        for intent in &mut plan.intents {
            if intent.status == IntentStatus::Placed {
                intent.status = IntentStatus::Accepted;
            }
        }
        return;
    }
    if plan.can_revise()
        && upheld
            .iter()
            .all(|c| c.intent == "*" && c.direction == Direction::Wrong)
    {
        let carried: Vec<SuiteCounter> = upheld.iter().copied().cloned().collect();
        let mut summary = String::new();
        for counter in &carried {
            if !summary.is_empty() {
                summary.push_str("; ");
            }
            let why = counter
                .verdict
                .as_ref()
                .map_or("", fair_accept::Verdict::rationale);
            let _ = write!(summary, "[{}] {} ({why})", counter.id, counter.claim);
        }
        plan.revision += 1;
        plan.reviewed = false;
        review.plan_rounds = 0;
        review.plan_feedback = Some(summary);
        review.carried_slips = carried;
    }
}

/// Resolves `<target>:<name>` (or an unambiguous bare `<name>`) against `candidates`.
fn resolve_test_ref(krate: &Path, raw: &str, candidates: &[TestId]) -> Result<TestId, String> {
    if let Ok(parsed) = parse_short_test_ref(krate, raw) {
        if candidates.contains(&parsed) {
            return Ok(parsed);
        }
        return Err(format!(
            "`{}:{}` is not an open test item here",
            parsed.target, parsed.name
        ));
    }
    let matches: Vec<&TestId> = candidates.iter().filter(|t| t.name == raw).collect();
    match matches.as_slice() {
        [only] => Ok((*only).clone()),
        [] => Err(format!(
            "`{raw}` does not match any open test (use `<target>:<name>`)"
        )),
        _ => Err(format!(
            "`{raw}` is ambiguous across targets; qualify it as `<target>:<name>`"
        )),
    }
}

fn accept_dispute(
    suite: &CrateSuite,
    files: &dyn Files,
    plan_slot: &mut Option<TestPlan>,
    review: &mut SuiteReview,
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    let path = suite.dispute_dir().join(&VERDICTS);
    let Some(PlainText(text)) = files.read_as::<PlainText>(&path)?.present()? else {
        return Ok(vec![format!("no `{path}` holds your rulings")]);
    };
    let krate = suite.krate_path();
    let mut refused = Vec::new();
    let mut applied = 0usize;
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
    {
        let ParsedVerdict::Real { test, call, why } = (match parse_verdict_line(line) {
            Ok(v) => v,
            Err(why) => {
                refused.push(format!("`{line}`: {why}"));
                continue;
            }
        }) else {
            refused.push(format!("`{line}`: dispute rulings use `real`"));
            continue;
        };
        let guarded = match resolve_test_ref(&krate, &test, &suite.guarding) {
            Ok(tid) => tid,
            Err(err) => {
                refused.push(format!("`{test}`: {err}"));
                continue;
            }
        };
        let ruling = match Failure::read(&call, why) {
            Ok(r) => r,
            Err(err) => {
                refused.push(format!("`{test}`: {err}"));
                continue;
            }
        };
        applied += 1;
        match ruling {
            Failure::Code(why) => {
                review.record_guard_ruling(guarded, why);
            }
            Failure::Test(why) => {
                if let Some(plan) = plan_slot.as_mut() {
                    let mut matched_intent = String::new();
                    for intent in &mut plan.intents {
                        if intent.tests.contains(&guarded) {
                            intent.status = IntentStatus::Planned;
                            if matched_intent.is_empty() {
                                matched_intent.clone_from(&intent.id);
                            }
                        }
                    }
                    // Reset post-body rework budget for a new dispute (even on a mixed adopted +
                    // stub crate), while keeping `pre_body_send_backs` intact so pre-body disputes
                    // stay bounded.
                    review.send_backs = 0;
                    review.reviewed_digest = None;
                    review.counters.clear();
                    review.upheld_guards.retain(|(t, _)| t != &guarded);
                    review.failures.retain(|f| f.test != guarded);
                    review.failures.push(RealFailure {
                        intent: matched_intent,
                        test: guarded,
                        outcome: RunOutcome::Failed { site: None },
                        ruling: Some(Failure::Test(why)),
                    });
                }
            }
        }
    }
    if applied == 0 && refused.is_empty() {
        refused.push(format!("`{path}` rules on no guarding test"));
    }
    if !refused.is_empty() {
        return Ok(refused);
    }
    review.turn += 1;
    for file in files.paths(&suite.dispute_dir())? {
        out.remove(file);
    }
    Ok(Vec::new())
}

fn rerun_breaking(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    files: &dyn Files,
    review: &mut SuiteReview,
    out: &mut Writing<'_, Accepting>,
) -> Result<Vec<String>, LayerError> {
    let copy = materialized(over, shape, files)?;
    let workspace = Workspace::at(copy.path()).with_env(over.check_env());
    let scope = crate_scope(&suite.krate_path());
    let broken_tests: Vec<TestId> = review
        .code_breaks()
        .into_iter()
        .map(|f| f.test.clone())
        .collect();
    if broken_tests.is_empty() {
        return Ok(Vec::new());
    }
    let outcomes = fair_accept::run(workspace, &broken_tests, None, &[scope]);
    let still_broken: Vec<String> = outcomes
        .iter()
        .filter(|(_, o)| *o != RunOutcome::Passed)
        .map(|(t, o)| {
            if let RunOutcome::Unanswered(why) = o {
                return format!("`{}:{}` gave no answer on the code: {why}; submit again", t.target, t.name);
            }
            format!(
                "`{}:{}` still {} on the code; report a `concrete edit needed` finding on the production source file so code fixes it",
                t.target,
                t.name,
                ran_word(o)
            )
        })
        .collect();
    if !still_broken.is_empty() {
        return Ok(still_broken);
    }
    review.turn += 1;
    review
        .failures
        .retain(|f| !matches!(f.ruling, Some(Failure::Code(_))));
    review.reviewed_digest = None;
    clear_step(suite, files, out)?;
    Ok(Vec::new())
}

fn clear_step(
    suite: &CrateSuite,
    files: &dyn Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    if let Some(step) = suite.step() {
        for path in files.paths(&step)? {
            out.remove(path);
        }
    }
    Ok(())
}

/// How the crate's whole suite ends under `patch`; else why it gave no answer.
fn run_patch_on_suite(
    workspace: Workspace<'_>,
    krate: &Path,
    suite_tests: &[TestId],
    patch: &Patch,
) -> Result<PatchOutcome, String> {
    let scope = crate_scope(krate);
    let results = fair_accept::run(workspace, suite_tests, Some(patch), &[scope]);
    patch_outcome(patch.direction, &results)
}

/// What `results`, how each test ended under a patch of `direction`, say of the suite; else why
/// they say nothing, where the machine ended a test's run and no other test decides the patch.
pub(super) fn patch_outcome(
    direction: Direction,
    results: &[(TestId, RunOutcome)],
) -> Result<PatchOutcome, String> {
    if let Some((_, RunOutcome::OutOfScope(why))) = results
        .iter()
        .find(|(_, o)| matches!(o, RunOutcome::OutOfScope(_)))
    {
        return Ok(PatchOutcome::OutOfScope(why.clone()));
    }
    if let Some((_, RunOutcome::Unapplied(why))) = results
        .iter()
        .find(|(_, o)| matches!(o, RunOutcome::Unapplied(_)))
    {
        return Ok(PatchOutcome::Unapplied(why.clone()));
    }
    if let Some((_, RunOutcome::Unbuilt { src: false, reason })) = results
        .iter()
        .find(|(_, o)| matches!(o, RunOutcome::Unbuilt { src: false, .. }))
    {
        return Ok(PatchOutcome::Unbuilt {
            src: false,
            reason: reason.clone(),
        });
    }
    let unanswered = results.iter().find_map(|(test, outcome)| match outcome {
        RunOutcome::Unanswered(why) => Some(format!("`{}:{}`: {why}", test.target, test.name)),
        _ => None,
    });
    let failed: Vec<TestId> = results
        .iter()
        .filter(|(_, o)| matches!(o, RunOutcome::Failed { .. }))
        .map(|(t, _)| t.clone())
        .collect();
    match direction {
        Direction::Wrong => {
            if !failed.is_empty() {
                return Ok(PatchOutcome::Caught(failed));
            }
            if let Some(why) = unanswered {
                return Err(why);
            }
            if let Some((_, RunOutcome::Unbuilt { src: true, reason })) = results
                .iter()
                .find(|(_, o)| matches!(o, RunOutcome::Unbuilt { src: true, .. }))
            {
                return Ok(PatchOutcome::Unbuilt {
                    src: true,
                    reason: reason.clone(),
                });
            }
            Ok(PatchOutcome::Survived)
        }
        Direction::Permitted => {
            let broken: Vec<TestId> = results
                .iter()
                .filter(|(_, o)| !matches!(o, RunOutcome::Passed | RunOutcome::Unanswered(_)))
                .map(|(t, _)| t.clone())
                .collect();
            if !broken.is_empty() {
                Ok(PatchOutcome::FalseReject(broken))
            } else if let Some(why) = unanswered {
                Err(why)
            } else {
                Ok(PatchOutcome::Clean)
            }
        }
    }
}

pub(super) fn materialized(
    over: &Over<'_>,
    shape: &Shape,
    files: &dyn Files,
) -> Result<Scratch, LayerError> {
    let scratch = copied(files)?;
    let inlines = shape.crates.iter().flat_map(|s| s.inlines.values());
    wiring::wire_copy(over.reading(), files, inlines, scratch.path())?;
    Ok(scratch)
}

fn copied(files: &dyn Files) -> Result<Scratch, LayerError> {
    let fault = |path: &RepoPath| {
        let path = path.clone();
        move |error: fair_os::OsError| LayerError::malformed(path, error)
    };
    let scratch = Scratch::new().map_err(fault(&DRAFT_PLAN))?;
    for path in files.paths(&RepoDir::TOP)? {
        let text = path.as_str();
        if text.starts_with("design/") || text.starts_with(".fair/") {
            continue;
        }
        let Some(content) = files.read_as::<Printout>(&path)?.present()? else {
            continue;
        };
        let at = scratch.path().join(text);
        if let Some(parent) = at.parent() {
            Disk::make_dir(parent).map_err(fault(&path))?;
        }
        at.write_whole(&content).map_err(fault(&path))?;
    }
    Ok(scratch)
}

pub(super) fn parse_draft_plan(
    suite: &CrateSuite,
    text: &str,
    budget: usize,
) -> (TestPlan, Vec<String>) {
    let valid_stmts: BTreeSet<&str> = suite.statements.iter().map(|s| s.id.as_str()).collect();
    let existing: BTreeSet<&TestId> = suite.existing_tests.iter().collect();
    let krate = suite.krate_path();
    let krate_text = krate_text_of(&suite.code);
    let mut plan = TestPlan {
        budget,
        revision: suite.plan.as_ref().map_or(0, |p| p.revision),
        reviewed: false,
        intents: Vec::new(),
        deferrals: Vec::new(),
    };
    let mut refused = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
    {
        let cells: Vec<&str> = line.split('\t').collect();
        match cells.as_slice() {
            ["intent", id, placement, status, stmts, tests, summary] => {
                let placement = match parse_draft_placement(krate_text, placement) {
                    Ok(p) => p,
                    Err(err) => {
                        refused.push(format!("`{id}`: {err}"));
                        continue;
                    }
                };
                let status = match parse_draft_status(suite, id, status) {
                    Ok(s) => s,
                    Err(msg) => {
                        refused.push(msg);
                        continue;
                    }
                };
                let stmt_ids = parse_stmt_list(stmts, &valid_stmts, id, &mut refused);
                let mut test_set = BTreeSet::new();
                if status == IntentStatus::Retained {
                    for tok in tests.split_whitespace().filter(|t| *t != "-") {
                        match parse_short_test_ref(&krate, tok) {
                            Ok(tid) if existing.contains(&tid) => {
                                test_set.insert(tid);
                            }
                            Ok(tid) => {
                                refused.push(format!(
                                    "`{id}`: retained test `{}:{}` is not an existing test of this crate",
                                    tid.target, tid.name
                                ));
                            }
                            Err(why) => refused.push(format!("`{id}`: {why}")),
                        }
                    }
                }
                let mut items = BTreeSet::new();
                if let Placement::Inline(item) = &placement {
                    items.insert(item.clone());
                }
                plan.intents.push(Intent {
                    id: (*id).to_owned(),
                    summary: (*summary).to_owned(),
                    placement,
                    status,
                    statements: stamp_statements(
                        stmt_ids.iter().map(String::as_str),
                        &suite.statements,
                    ),
                    items,
                    tests: test_set,
                });
            }
            ["defer", id, kind, stmts, why] => {
                let kind = match kind.parse::<DeferKind>() {
                    Ok(k) => k,
                    Err(err) => {
                        refused.push(format!("`{id}`: {err}"));
                        continue;
                    }
                };
                let stmt_ids = parse_stmt_list(stmts, &valid_stmts, id, &mut refused);
                plan.deferrals.push(Deferral {
                    id: (*id).to_owned(),
                    kind,
                    why: (*why).to_owned(),
                    statements: stamp_statements(
                        stmt_ids.iter().map(String::as_str),
                        &suite.statements,
                    ),
                    items: BTreeSet::new(),
                });
            }
            _ => refused.push(format!(
                "`{line}`: expected 7-column `intent` row or 5-column `defer` row"
            )),
        }
    }
    if plan.intents.is_empty() && plan.deferrals.is_empty() && refused.is_empty() {
        refused.push("`draft-plan.tsv` contains no intents or deferrals".to_owned());
    }
    (plan, refused)
}

fn validate_inline_placements(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    plan: &mut TestPlan,
    refused: &mut Vec<String>,
) -> Result<(), LayerError> {
    let suite_krate = suite.krate_path();
    let krate_text = krate_text_of(&suite.code);
    for intent in &mut plan.intents {
        let Placement::Inline(item) = &mut intent.placement else {
            continue;
        };
        if item.krate != suite_krate {
            refused.push(format!(
                "inline placement target `{item}` is outside `{krate_text}`; use `inline:<module::item>` or `inline:{krate_text}::<module::item>`"
            ));
            continue;
        }
        if over.reading().item_at(&suite.code, &item.path)?.is_some() {
            continue;
        }
        if let Some(stripped) = strip_crate_name_prefix(&suite.crate_names, &item.path)
            && over.reading().item_at(&suite.code, stripped)?.is_some()
        {
            let old = item.clone();
            item.path = stripped.to_owned();
            intent.items.remove(&old);
            intent.items.insert(item.clone());
            continue;
        }
        if let Some((head, _)) = item.path.split_once("::")
            && head != krate_text
            && shape
                .all_code_dirs
                .iter()
                .any(|dir| krate_text_of(dir) == head)
        {
            refused.push(format!(
                "inline placement target `{}` is outside `{krate_text}`; use `inline:<module::item>` or `inline:{krate_text}::<module::item>`",
                item.path
            ));
            continue;
        }
        refused.push(format!(
            "inline placement target `{item}` is not in `{krate_text}`; use `inline:<module::item>` (for example `inline:resolve::fold_of_node`) or `inline:{krate_text}::<module::item>`"
        ));
    }
    Ok(())
}

/// Parses a crate-local or explicit `<crate-dir>::<item>` reference. Treats `head::rest` as an
/// explicit crate path only when `head` is unambiguously a directory (`head == "."`,
/// `head.contains('/')`, or nested `krate_text` with `'/'`); single-segment prefixes stay bound
/// to `krate_text` so validation checks crate-local module items before stripping own crate names
/// or matching single-segment sibling crates.
pub(super) fn parse_crate_item(krate_text: &str, raw: &str) -> Result<ItemPath, String> {
    let krate = std::path::PathBuf::from(krate_text);
    let item = if krate_text.contains('/')
        && let Some(local) = raw
            .strip_prefix(krate_text)
            .and_then(|s| s.strip_prefix("::"))
    {
        ItemPath {
            krate,
            path: local.to_owned(),
        }
    } else if let Some(local) = raw.strip_prefix("crate::") {
        ItemPath {
            krate,
            path: local.to_owned(),
        }
    } else if let Some((head, rest)) = raw.split_once("::")
        && (head == "." || head.contains('/'))
    {
        ItemPath {
            krate: std::path::PathBuf::from(head),
            path: rest.to_owned(),
        }
    } else if raw.contains('/') {
        raw.parse::<ItemPath>().map_err(|e| e.to_string())?
    } else {
        ItemPath {
            krate,
            path: raw.to_owned(),
        }
    };
    if item.path.is_empty() {
        return Err(format!("empty item path `{raw}`"));
    }
    Ok(item)
}

/// Parses a `draft-plan.tsv` placement cell (`interface`, `inline:<module::item>`,
/// `inline:crate::<module::item>`, or `inline:<crate-dir>::<module::item>`), defaulting
/// crate-local inline paths to `krate_text`.
pub(super) fn parse_draft_placement(krate_text: &str, raw: &str) -> Result<Placement, String> {
    if raw == "interface" {
        return Ok(Placement::Interface);
    }
    let Some(rest) = raw.strip_prefix("inline:") else {
        return Err(format!(
            "unknown placement `{raw}`; expected `interface` or `inline:<module::item>`"
        ));
    };
    let item = parse_crate_item(krate_text, rest).map_err(|_| {
        format!(
            "empty or malformed inline placement target `{raw}`; expected `inline:<module::item>`"
        )
    })?;
    Ok(Placement::Inline(item))
}

/// Rebinds a single-segment `<sibling-dir>::<path>` scope item to its sibling crate when no
/// matching local item exists in `suite.code`.
pub(super) fn rebind_single_segment_sibling(
    krate_text: &str,
    all_code_dirs: &[RepoDir],
    path: &str,
) -> Option<ItemPath> {
    let (head, rest) = path.split_once("::")?;
    if head == krate_text || rest.is_empty() {
        return None;
    }
    all_code_dirs
        .iter()
        .any(|dir| krate_text_of(dir) == head)
        .then(|| ItemPath {
            krate: std::path::PathBuf::from(head),
            path: rest.to_owned(),
        })
}

fn validate_written_items(
    over: &Over<'_>,
    (suite, shape): (&CrateSuite, &Shape),
    written: &mut [WrittenEntry],
    refused: &mut Vec<String>,
) -> Result<(), LayerError> {
    let suite_krate = suite.krate_path();
    let krate_text = krate_text_of(&suite.code);
    let mut external = Vec::new();
    for entry in written.iter_mut() {
        for item in &mut entry.items {
            if item.krate != suite_krate {
                external.push(item.clone());
                continue;
            }
            if over.reading().item_at(&suite.code, &item.path)?.is_some() {
                continue;
            }
            if let Some(stripped) = strip_crate_name_prefix(&suite.crate_names, &item.path)
                && over.reading().item_at(&suite.code, stripped)?.is_some()
            {
                item.path = stripped.to_owned();
                continue;
            }
            if let Some(sibling) =
                rebind_single_segment_sibling(krate_text, &shape.all_code_dirs, &item.path)
            {
                *item = sibling.clone();
                external.push(sibling);
                continue;
            }
            refused.push(format!(
                "scope item `{item}` is not in `{krate_text}`; use `<module::item>` or `{krate_text}::<module::item>`"
            ));
        }
    }
    if !external.is_empty() {
        let hashes = fair_accept::item_hashes(over.reading(), external.iter())?;
        for item in &external {
            if !hashes.contains_key(item) {
                refused.push(format!("scope item `{item}` is not in the crate's code"));
            }
        }
    }
    Ok(())
}

/// Strips a redundant `<crate-name>::` or `<crate_ident>::` prefix matching any authoritative
/// crate name in `crate_names`.
pub(super) fn strip_crate_name_prefix<'a>(
    crate_names: &[String],
    path: &'a str,
) -> Option<&'a str> {
    let (head, rest) = path.split_once("::")?;
    if rest.is_empty() {
        return None;
    }
    crate_names.iter().any(|name| name == head).then_some(rest)
}

fn parse_draft_status(suite: &CrateSuite, id: &str, status: &str) -> Result<IntentStatus, String> {
    match status {
        "retained" => Ok(IntentStatus::Retained),
        "planned" => Ok(IntentStatus::Planned),
        "accepted" | "placed" => {
            let stale_prior = suite
                .plan
                .as_ref()
                .is_some_and(|p| p.stale_intents(&suite.statements).iter().any(|s| s == id));
            let has_prior = suite
                .plan
                .as_ref()
                .and_then(|p| p.intent(id))
                .is_some_and(|old| {
                    matches!(old.status, IntentStatus::Accepted | IntentStatus::Placed)
                        && !old.tests.is_empty()
                });
            if has_prior && !stale_prior {
                Ok(IntentStatus::Planned)
            } else {
                Err(format!(
                    "`{id}`: intent is new or stale; write `planned` or `retained`, not `{status}`"
                ))
            }
        }
        other => Err(format!(
            "`{id}`: draft intent status must be `retained`, `planned`, or preserved `accepted`/`placed`, not `{other}`"
        )),
    }
}

fn parse_stmt_list(
    cell: &str,
    valid: &BTreeSet<&str>,
    row_id: &str,
    refused: &mut Vec<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for tok in cell.split_whitespace().filter(|t| *t != "-") {
        if valid.contains(tok) {
            out.push(tok.to_owned());
        } else {
            refused.push(format!("`{row_id}`: unknown statement id `{tok}`"));
        }
    }
    out
}

/// Parses `<target>:<name>` where `<target>` is `lib`, `test:<stem>`, `bin:<name>`, or
/// `compile-fail`.
pub(super) fn parse_short_test_ref(krate: &Path, token: &str) -> Result<TestId, String> {
    let (target, name) = if let Some(name) = token.strip_prefix("lib:") {
        (TestTarget::Lib, name)
    } else if let Some(name) = token.strip_prefix("compile-fail:") {
        (TestTarget::CompileFail, name)
    } else if let Some(rest) = token.strip_prefix("test:") {
        let Some((stem, name)) = rest.split_once(':') else {
            return Err(format!("invalid test reference `{token}`"));
        };
        (TestTarget::Test(stem.to_owned()), name)
    } else if let Some(rest) = token.strip_prefix("bin:") {
        let Some((bin, name)) = rest.split_once(':') else {
            return Err(format!("invalid test reference `{token}`"));
        };
        (TestTarget::Bin(bin.to_owned()), name)
    } else {
        return Err(format!(
            "test reference `{token}` must start with `lib:`, `test:<file>:`, `bin:<name>:`, or `compile-fail:`"
        ));
    };
    if name.trim().is_empty() {
        return Err(format!("test reference `{token}` has an empty test name"));
    }
    Ok(TestId {
        krate: krate.to_path_buf(),
        target,
        name: name.to_owned(),
    })
}

pub(super) struct WrittenEntry {
    pub(super) intent: String,
    pub(super) test: TestId,
    pub(super) items: Vec<ItemPath>,
}

fn parse_written(
    suite: &CrateSuite,
    plan: &TestPlan,
    targets: &BTreeSet<String>,
    text: &str,
) -> (Vec<WrittenEntry>, Vec<String>) {
    let krate = suite.krate_path();
    let krate_text = krate_text_of(&suite.code);
    let mut entries = Vec::new();
    let mut refused = Vec::new();
    let mut covered_intents = BTreeSet::new();
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
    {
        let cells: Vec<&str> = line.split('\t').collect();
        let [intent, kind, target, name, items] = cells.as_slice() else {
            refused.push(format!(
                "`{line}`: `written.tsv` rows have 5 tab-separated cells"
            ));
            continue;
        };
        let Some(plan_intent) = plan.intent(intent) else {
            refused.push(format!("`{intent}` is not an intent in `plan.tsv`"));
            continue;
        };
        if !targets.contains(*intent) {
            refused.push(format!(
                "`{intent}` is not an intent assigned to this write step"
            ));
            continue;
        }
        let words = |err: Unparsed| err.to_string();
        let kind = match kind.parse::<TestKind>().map_err(words) {
            Ok(k) => k,
            Err(why) => {
                refused.push(format!("`{line}`: {why}"));
                continue;
            }
        };
        let target = match target.parse::<TestTarget>().map_err(words) {
            Ok(t) => t,
            Err(why) => {
                refused.push(format!("`{line}`: {why}"));
                continue;
            }
        };
        if target == TestTarget::CompileFail && kind != TestKind::Crate {
            refused.push(format!(
                "`{line}`: compile-fail checks must use kind `crate`"
            ));
            continue;
        }
        if name.trim().is_empty() {
            refused.push(format!("`{line}`: test name must not be empty"));
            continue;
        }
        if let Err(msg) = validate_written_placement(suite, plan_intent, &target, name, line) {
            refused.push(msg);
            continue;
        }
        let items = match items
            .split_whitespace()
            .filter(|t| *t != "-")
            .map(|tok| parse_crate_item(krate_text, tok))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(list) => list,
            Err(err) => {
                refused.push(format!("`{line}`: {err}"));
                continue;
            }
        };
        covered_intents.insert((*intent).to_owned());
        entries.push(WrittenEntry {
            intent: (*intent).to_owned(),
            test: TestId {
                krate: krate.clone(),
                target,
                name: (*name).to_owned(),
            },
            items,
        });
    }
    for required in targets {
        if !covered_intents.contains(required) {
            refused.push(format!(
                "assigned intent `{required}` has no test in `{WRITTEN}`"
            ));
        }
    }
    (entries, refused)
}

fn validate_written_placement(
    suite: &CrateSuite,
    plan_intent: &Intent,
    target: &TestTarget,
    name: &str,
    line: &str,
) -> Result<(), String> {
    match &plan_intent.placement {
        Placement::Inline(_) => {
            if !matches!(target, TestTarget::Lib | TestTarget::Bin(_)) {
                return Err(format!(
                    "`{line}`: inline intent `{}` must use `lib` or `bin:<name>` target",
                    plan_intent.id
                ));
            }
            if let Some(inline) = suite.inlines.get(&plan_intent.id) {
                let prefix = format!("{}::", inline.module);
                if !name.starts_with(&prefix) {
                    return Err(format!(
                        "`{line}`: inline test `{name}` must live in `{}` (`{prefix}<fn>`)",
                        inline.file
                    ));
                }
            }
        }
        Placement::Interface => {
            if !matches!(target, TestTarget::Test(_) | TestTarget::CompileFail) {
                return Err(format!(
                    "`{line}`: interface intent `{}` must use `test:<file>` or `compile-fail` target",
                    plan_intent.id
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn direction_of(path: &RepoPath) -> Option<Direction> {
    let name = path.as_str().rsplit('/').next()?;
    let stem = name.strip_suffix(".diff")?;
    if stem.starts_with("wrong-") {
        Some(Direction::Wrong)
    } else if stem.starts_with("permitted-") {
        Some(Direction::Permitted)
    } else {
        None
    }
}

pub(super) fn parse_patch(direction: Direction, text: &str) -> Result<(String, Patch), String> {
    let (head, diff) = text.split_once('\n').ok_or("a patch holds a diff")?;
    let (intent, claim) = head
        .split_once('\t')
        .ok_or("a patch's first line is `<intent_id><TAB><claim>`")?;
    if intent.trim().is_empty() || claim.trim().is_empty() {
        return Err("a patch's first line needs a non-empty intent id and claim".to_owned());
    }
    Ok((
        intent.trim().to_owned(),
        Patch {
            direction,
            diff: diff.to_owned(),
            claim: claim.trim().to_owned(),
        },
    ))
}

pub(super) enum ParsedVerdict {
    Real {
        test: String,
        call: String,
        why: String,
    },
    Counter {
        id: usize,
        call: String,
        why: String,
    },
}

pub(super) fn parse_verdict_line(line: &str) -> Result<ParsedVerdict, String> {
    let cells: Vec<&str> = line.splitn(4, '\t').collect();
    let [kind, subject, call, why] = cells.as_slice() else {
        return Err("a ruling has 4 tab-separated cells".to_owned());
    };
    if why.trim().is_empty() {
        return Err("a ruling needs a non-empty rationale".to_owned());
    }
    match *kind {
        "real" => Ok(ParsedVerdict::Real {
            test: (*subject).to_owned(),
            call: (*call).to_owned(),
            why: (*why).to_owned(),
        }),
        "counter" => {
            let id = subject
                .parse::<usize>()
                .map_err(|_| format!("invalid counter id `{subject}`"))?;
            Ok(ParsedVerdict::Counter {
                id,
                call: (*call).to_owned(),
                why: (*why).to_owned(),
            })
        }
        other => Err(format!(
            "ruling kind must be `real` or `counter`, not `{other}`"
        )),
    }
}
