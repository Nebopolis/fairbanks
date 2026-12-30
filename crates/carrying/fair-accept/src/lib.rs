//! Acceptance of agent-written tests: crate-level test plans (`plan.tsv`), frozen placed test
//! snapshots (`placed.tsv`), scratch-workspace execution of tests on real code, skeleton stubs,
//! and counterexample patches, and mechanical coverage/mutation evidence. No part of this crate
//! reads a design.

mod cargo;
/// The code an acceptance reads: an item's path and hash, a crate's public items, and a test's source.
mod code;
mod copy;
/// Mechanical review evidence: uncovered lines and surviving mutants in a scratch workspace.
mod evidence;
mod patch;
/// Frozen placed test sources and line diffs against their current text.
mod placed;
/// Per-crate budgeted test plans (`plan.tsv`), intent-linked staleness, and retained test guards.
mod plan;
mod scope;
/// Pre-body integration-test linting against stubbed crates in a scratch workspace.
mod stub_lint;
/// Shared TSV cell helpers and parse-error type for verification tables.
mod table;
mod types;
/// The words the shared types are written in.
mod words;

use std::collections::{BTreeMap, BTreeSet};

pub use code::{item_file, item_hashes, item_path, public_items, test_source, test_source_in};
pub use evidence::{
    Mutant, MutantLimit, MutationReport, Unmeasured, Unrun, probe_coverage, probe_mutants,
    survivors, uncovered,
};
pub use placed::{PlacedDiff, PlacedEntry, PlacedSnapshots, diff_placed};
pub use plan::{
    DeferKind, Deferral, Intent, IntentStatus, MAX_PLAN_REVISIONS, Placement, TestPlan,
    default_budget, stamp_statements,
};
pub use table::{Unrecorded, escape, fields, tests_cell, tests_in, unescape};
pub use types::{
    Direction, Failure, ItemHashes, ItemPath, Patch, RunOutcome, Scope, Statement, TestId,
    TestKind, TestTarget, Verdict,
};

use crate::cargo::Cargo;
use crate::copy::ScratchWorkspace;
pub use crate::copy::Workspace;
use crate::patch::Refused;

/// Runs each of `tests` in a scratch copy of `workspace`'s crates that `scopes`, the tests'
/// scopes, and `tests` touch, with `patch` applied first where one is given, and gives how each
/// ended, in order.
/// `workspace` holds every path dependency of those crates, as a checkout's top does, since the
/// copy keeps their manifests as they are. A test whose target the crate lacks is
/// [`RunOutcome::Missing`]. A compile-fail check passes where its rejected code fails to compile
/// for the reason it states and its permitted code compiles, and fails where the rejected code
/// compiles; it is unbuilt, with `src` built, where it fails otherwise. A test whose build or run
/// the machine ended is [`RunOutcome::Unanswered`], which says nothing of the test or the code.
///
/// A patch is a unified diff with git's `a/` and `b/` prefixes over paths from the workspace's
/// top. When `patch` is `Some`, rustc lints are capped (`--cap-lints=allow`) in a separate
/// `target-capped` build cache so behavioral counterexample patches compile even if they leave a
/// helper unused, while compile-fail test crates still enforce their own `#![deny]` / `#![forbid]`
/// attributes. Every test ends [`RunOutcome::OutOfScope`] when the patch changes a file that none
/// of `scopes` holds or touches a test, and [`RunOutcome::Unapplied`] when it does not apply. A
/// scope's files are, for an inline or integration test, the source file that defines each scope
/// item, and for a crate test the `src/` of each scope item's crate; a test's files and the test
/// code of a source file are no scope's.
#[must_use]
pub fn run(
    workspace: Workspace<'_>,
    tests: &[TestId],
    patch: Option<&Patch>,
    scopes: &[Scope],
) -> Vec<(TestId, RunOutcome)> {
    run_in(
        workspace,
        tests,
        scopes,
        patch.is_some(),
        |copy| match patch {
            Some(patch) => patch::apply(copy, patch, scopes),
            None => Ok(()),
        },
    )
}

/// Runs each of `tests` in a scratch copy of `workspace` with rustc lints capped
/// (`--cap-lints=allow`), matching `skeleton`'s compile check so crates with `dead_code = "deny"`
/// or `todo = "deny"` build their stubbed `src/` while placing and validating pre-body tests.
#[must_use]
pub fn run_on_stubs(
    workspace: Workspace<'_>,
    tests: &[TestId],
    scopes: &[Scope],
) -> Vec<(TestId, RunOutcome)> {
    run_in(workspace, tests, scopes, true, |_| Ok(()))
}

/// Runs `cargo clippy --no-deps -- -D warnings` on each distinct integration test target
/// (`TestTarget::Test`) of `tests` in a scratch copy of `workspace`, suppressing lints only in
/// stubbed `src/` crates (including transitive local path dependencies) so pre-body integration
/// tests are rejected immediately when they violate workspace clippy or doc lints.
///
/// Returns one formatted failure per offending integration test target (empty when all targets
/// pass or when `cargo-clippy` is not installed), or the one reason nothing could be linted.
#[must_use]
pub fn lint_tests_on_stubs(workspace: Workspace<'_>, tests: &[TestId]) -> Vec<String> {
    stub_lint::lint_tests_on_stubs(workspace, tests)
}

/// Runs each of `tests` in a scratch copy of `workspace`'s crates that `scopes` and `tests` touch,
/// once `prepare` changed the copy.
fn run_in(
    workspace: Workspace<'_>,
    tests: &[TestId],
    scopes: &[Scope],
    cap_lints: bool,
    prepare: impl FnOnce(&ScratchWorkspace<'_>) -> Result<(), Refused>,
) -> Vec<(TestId, RunOutcome)> {
    let every = |outcome: RunOutcome| {
        tests
            .iter()
            .map(|test| (test.clone(), outcome.clone()))
            .collect()
    };
    let crates: BTreeSet<_> = (scopes.iter().flat_map(|scope| &scope.items))
        .map(|item| item.krate.clone())
        .chain(tests.iter().map(|test| test.krate.clone()))
        .collect();
    let copy = match ScratchWorkspace::new(workspace, &crates) {
        Ok(copy) => copy,
        Err(reason) => return every(RunOutcome::Unanswered(reason)),
    };
    match prepare(&copy) {
        Err(Refused::OutOfScope(reason)) => return every(RunOutcome::OutOfScope(reason)),
        Err(Refused::Unapplied(reason)) => return every(RunOutcome::Unapplied(reason)),
        Err(Refused::Unanswered(reason)) => return every(RunOutcome::Unanswered(reason)),
        Ok(()) => {}
    }
    let mut targets: BTreeMap<_, Vec<&str>> = BTreeMap::new();
    for test in tests {
        (targets.entry((&test.krate, &test.target)).or_default()).push(&test.name);
    }
    let mut cargo = Cargo::new(&copy, cap_lints);
    let mut outcomes: BTreeMap<_, _> = BTreeMap::new();
    for ((krate, target), names) in targets {
        let ran = cargo.tests(krate, target, &names);
        for (name, outcome) in names.into_iter().zip(ran) {
            outcomes.insert((krate, target, name), outcome);
        }
    }
    tests
        .iter()
        .map(|test| {
            let outcome = outcomes.get(&(&test.krate, &test.target, test.name.as_str()));
            (
                test.clone(),
                outcome.cloned().unwrap_or(RunOutcome::Missing),
            )
        })
        .collect()
}
