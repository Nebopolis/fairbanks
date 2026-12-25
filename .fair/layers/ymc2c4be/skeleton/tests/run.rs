//! `run` on the fixture workspace: each outcome for an inline, a crate and an integration test.

use std::path::{Path, PathBuf};

use fair_accept::{
    Direction, ItemPath, Patch, RunOutcome, Scope, TestId, TestKind, TestTarget, Workspace,
    lint_tests_on_stubs, run, run_on_stubs,
};
use fair_form::{Print, Printer};
use fair_os::{Disk, Scratch, WholeFile as _};

struct RawText<'a>(&'a str);

impl Print for RawText<'_> {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

fn fixture() -> PathBuf {
    todo!()
}

fn item(krate: &str, path: &str) -> ItemPath {
    todo!()
}

/// The fixture's claiming test of `kind`, renamed to `name` where one is given, with its scope.
fn claim(kind: TestKind, name: Option<&str>) -> (TestId, Scope) {
    todo!()
}

fn patch(direction: Direction, diff: &str) -> Patch {
    todo!()
}

/// How the fixture's claiming test of `kind` ends under `patch`.
fn ends(kind: TestKind, name: Option<&str>, patch: Option<&Patch>) -> RunOutcome {
    todo!()
}

const KINDS: [TestKind; 3] = [TestKind::Inline, TestKind::Crate, TestKind::Integration];

/// Adds where `times` multiplies, which every claiming test catches, in one more line, which
/// moves the module's tests down a line.
const ADDS: &str = "\
--- a/alpha/src/math.rs
+++ b/alpha/src/math.rs
@@ -6,3 +6,4 @@
 fn times(n: u32, by: u32) -> u32 {
-    n * by
+    let sum = n + by;
+    sum
 }
";

#[test]
fn each_claiming_test_passes_on_the_real_code_and_under_a_patch_it_permits() {
    todo!()
}

#[test]
fn a_wrong_patch_fails_each_claiming_test_at_its_assertion() {
    todo!()
}

#[test]
fn a_test_its_target_does_not_list_is_missing() {
    todo!()
}

#[test]
fn a_test_whose_target_its_crate_lacks_is_missing() {
    todo!()
}

#[test]
fn a_crate_at_its_workspaces_top_runs_in_a_copy_of_the_whole_workspace() {
    todo!()
}

#[test]
fn a_permitted_patch_whose_src_builds_while_the_tests_do_not_is_unbuilt_with_its_src_built() {
    todo!()
}

#[test]
fn a_patch_whose_src_does_not_build_is_unbuilt_with_its_src_unbuilt() {
    todo!()
}

#[test]
fn a_patch_that_does_not_apply_runs_nothing() {
    todo!()
}

/// How the fixture's compile-fail check `name` ends under `patch`.
fn checked(name: &str, patch: Option<&Patch>) -> RunOutcome {
    todo!()
}

#[test]
fn a_compile_fail_check_passes_where_its_rejected_code_fails_for_its_stated_reason() {
    todo!()
}

#[test]
fn a_patch_that_leaves_its_scope_or_touches_a_test_runs_nothing() {
    todo!()
}

/// A statement whose tests have scopes in different files: a patch of either file runs every
/// test, and only a file outside all their scopes is refused.
#[test]
fn a_patch_of_any_of_its_tests_scopes_runs_them_all() {
    todo!()
}

#[test]
fn run_on_stubs_and_patches_cap_dead_code_lints() {
    todo!()
}

#[test]
fn lint_based_compile_fail_enforces_deny_even_when_src_is_lint_capped() {
    todo!()
}

#[cfg(unix)]
#[test]
fn a_clippy_that_gives_no_answer_lints_nothing_and_says_so() {
    todo!()
}

#[test]
fn lint_tests_on_stubs_rejects_test_lint_errors_while_ignoring_stub_src_and_path_dep_lints() {
    todo!()
}

/// A workspace of one crate, `lone`, at `top`, with `depends` in its manifest and one crate test.
fn lone(top: &Path, depends: &str, test: &str) -> Result<(TestId, Scope), fair_os::OsError> {
    todo!()
}

#[test]
fn a_run_gets_the_environment_the_workspace_is_given_under_what_the_run_sets() {
    todo!()
}

#[test]
fn a_manifest_that_does_not_load_is_reported_with_its_cause() {
    todo!()
}

/// The crate `lone` at `top` whose test target `api` holds `tests`, each by its name.
fn lone_with(
    top: &Path,
    source: &str,
    names: &[&str],
) -> Result<(Vec<TestId>, Scope), fair_os::OsError> {
    todo!()
}

#[test]
fn a_test_writes_only_into_the_runs_copy_and_the_next_run_starts_from_the_workspace() {
    todo!()
}

#[test]
fn a_test_passes_where_the_harness_counts_it_as_passed() {
    todo!()
}

#[test]
fn a_patch_that_renames_a_file_its_scopes_do_not_hold_is_refused() {
    todo!()
}

#[test]
fn a_compile_fail_check_states_an_error_of_its_own() {
    todo!()
}

#[test]
fn a_run_that_is_stopped_says_nothing_of_the_test() {
    todo!()
}
