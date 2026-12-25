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
        out.text(self.0);
        Ok(())
    }
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture")
}

fn item(krate: &str, path: &str) -> ItemPath {
    ItemPath {
        krate: krate.into(),
        path: path.to_owned(),
    }
}

/// The fixture's claiming test of `kind`, renamed to `name` where one is given, with its scope.
fn claim(kind: TestKind, name: Option<&str>) -> (TestId, Scope) {
    let (krate, target, real, items) = match kind {
        TestKind::Inline => (
            "alpha",
            TestTarget::Lib,
            "math::tests::times_multiplies",
            vec![item("alpha", "math::times")],
        ),
        TestKind::Crate => (
            "alpha",
            TestTarget::Test("api".to_owned()),
            "doubles",
            vec![item("alpha", "double")],
        ),
        TestKind::Integration => (
            "beta",
            TestTarget::Test("flow".to_owned()),
            "quadruples",
            vec![item("beta", "quadruple"), item("alpha", "math::times")],
        ),
    };
    let test = TestId {
        krate: krate.into(),
        target,
        name: name.unwrap_or(real).to_owned(),
    };
    (test, Scope { kind, items })
}

fn patch(direction: Direction, diff: &str) -> Patch {
    Patch {
        direction,
        diff: diff.to_owned(),
        claim: "fixture".to_owned(),
    }
}

/// How the fixture's claiming test of `kind` ends under `patch`.
fn ends(kind: TestKind, name: Option<&str>, patch: Option<&Patch>) -> RunOutcome {
    let (test, scope) = claim(kind, name);
    let mut ran = run(
        Workspace::at(&fixture()),
        std::slice::from_ref(&test),
        patch,
        std::slice::from_ref(&scope),
    );
    assert_eq!(ran.len(), 1);
    let (id, outcome) = ran.remove(0);
    assert_eq!(id, test);
    outcome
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
    let swapped = patch(
        Direction::Permitted,
        "\
--- a/alpha/src/math.rs
+++ b/alpha/src/math.rs
@@ -6,3 +6,3 @@
 fn times(n: u32, by: u32) -> u32 {
-    n * by
+    by * n
 }
",
    );
    for kind in KINDS {
        assert_eq!(ends(kind, None, None), RunOutcome::Passed, "{kind:?}");
        assert_eq!(
            ends(kind, None, Some(&swapped)),
            RunOutcome::Passed,
            "{kind:?}"
        );
    }
}

#[test]
fn a_wrong_patch_fails_each_claiming_test_at_its_assertion() {
    let wrong = patch(Direction::Wrong, ADDS);
    let sites = [
        "alpha/src/math.rs:17:9",
        "alpha/tests/api.rs:3:5",
        "beta/tests/flow.rs:3:5",
    ];
    for (kind, site) in KINDS.into_iter().zip(sites) {
        assert_eq!(
            ends(kind, None, Some(&wrong)),
            RunOutcome::Failed {
                site: Some(site.to_owned())
            },
            "{kind:?}"
        );
    }
}

#[test]
fn a_test_its_target_does_not_list_is_missing() {
    for kind in KINDS {
        assert_eq!(
            ends(kind, Some("no_such_test"), None),
            RunOutcome::Missing,
            "{kind:?}"
        );
    }
}

#[test]
fn a_test_whose_target_its_crate_lacks_is_missing() {
    for kind in [TestKind::Crate, TestKind::Integration] {
        let (mut test, scope) = claim(kind, None);
        test.target = TestTarget::Test("no_such_target".to_owned());
        let ran = run(
            Workspace::at(&fixture()),
            std::slice::from_ref(&test),
            None,
            std::slice::from_ref(&scope),
        );
        assert_eq!(ran, vec![(test, RunOutcome::Missing)], "{kind:?}");
    }
}

#[test]
fn a_crate_at_its_workspaces_top_runs_in_a_copy_of_the_whole_workspace() {
    let single = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/single");
    let test = TestId {
        krate: ".".into(),
        target: TestTarget::Lib,
        name: "tests::triples".to_owned(),
    };
    let scope = Scope {
        kind: TestKind::Inline,
        items: vec![item(".", "triple")],
    };
    let wrong = patch(
        Direction::Wrong,
        "\
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -4,3 +4,3 @@
 pub fn triple(n: u32) -> u32 {
-    n * 3
+    n + 3
 }
",
    );
    let ends = |patch| {
        run(
            Workspace::at(&single),
            std::slice::from_ref(&test),
            patch,
            std::slice::from_ref(&scope),
        )
    };
    assert_eq!(ends(None), vec![(test.clone(), RunOutcome::Passed)]);
    assert_eq!(
        ends(Some(&wrong)),
        vec![(
            test.clone(),
            RunOutcome::Failed {
                site: Some("src/lib.rs:12:9".to_owned())
            }
        )]
    );
    // The slot keeps the patched build, and a run of the real code rebuilds what the patch changed.
    assert_eq!(ends(None), vec![(test.clone(), RunOutcome::Passed)]);
}

#[test]
fn a_permitted_patch_whose_src_builds_while_the_tests_do_not_is_unbuilt_with_its_src_built() {
    let renames = [
        (
            TestKind::Inline,
            "\
--- a/alpha/src/math.rs
+++ b/alpha/src/math.rs
@@ -1,8 +1,8 @@
 /// Twice `n`.
 pub fn double(n: u32) -> u32 {
-    times(n, 2)
+    product(n, 2)
 }

-fn times(n: u32, by: u32) -> u32 {
+fn product(n: u32, by: u32) -> u32 {
     n * by
 }
",
        ),
        (
            TestKind::Crate,
            "\
--- a/alpha/src/lib.rs
+++ b/alpha/src/lib.rs
@@ -4,3 +4,3 @@

-pub use math::double;
+pub use math::double as twice;

",
        ),
        (
            TestKind::Integration,
            "\
--- a/beta/src/lib.rs
+++ b/beta/src/lib.rs
@@ -3,3 +3,3 @@
 /// Four times `n`.
-pub fn quadruple(n: u32) -> u32 {
+pub fn fourfold(n: u32) -> u32 {
     alpha::double(alpha::double(n))
",
        ),
    ];
    for (kind, diff) in renames {
        let outcome = ends(kind, None, Some(&patch(Direction::Permitted, diff)));
        assert!(
            matches!(&outcome, RunOutcome::Unbuilt { src: true, reason } if reason.starts_with("error")),
            "{kind:?}: {outcome:?}"
        );
    }
}

#[test]
fn a_patch_whose_src_does_not_build_is_unbuilt_with_its_src_unbuilt() {
    let broken = patch(
        Direction::Wrong,
        "\
--- a/alpha/src/math.rs
+++ b/alpha/src/math.rs
@@ -6,3 +6,3 @@
 fn times(n: u32, by: u32) -> u32 {
-    n * by
+    n * by;
 }
",
    );
    for kind in KINDS {
        let outcome = ends(kind, None, Some(&broken));
        assert!(
            matches!(&outcome, RunOutcome::Unbuilt { src: false, reason } if reason.contains("alpha/src/math.rs")),
            "{kind:?}: {outcome:?}"
        );
    }
}

#[test]
fn a_patch_that_does_not_apply_runs_nothing() {
    let stale = patch(
        Direction::Wrong,
        "\
--- a/alpha/src/math.rs
+++ b/alpha/src/math.rs
@@ -6,3 +6,3 @@
 fn times(n: u32, by: u32) -> u32 {
-    n / by
+    n + by
 }
",
    );
    for kind in KINDS {
        let outcome = ends(kind, None, Some(&stale));
        assert!(
            matches!(&outcome, RunOutcome::Unapplied(reason) if reason.starts_with("the patch does not apply")),
            "{kind:?}: {outcome:?}"
        );
    }
}

/// How the fixture's compile-fail check `name` ends under `patch`.
fn checked(name: &str, patch: Option<&Patch>) -> RunOutcome {
    let test = TestId {
        krate: "alpha".into(),
        target: TestTarget::CompileFail,
        name: name.to_owned(),
    };
    let scope = Scope {
        kind: TestKind::Crate,
        items: vec![item("alpha", "double")],
    };
    let mut ran = run(
        Workspace::at(&fixture()),
        std::slice::from_ref(&test),
        patch,
        std::slice::from_ref(&scope),
    );
    assert_eq!(ran.len(), 1);
    ran.remove(0).1
}

#[test]
fn a_compile_fail_check_passes_where_its_rejected_code_fails_for_its_stated_reason() {
    assert_eq!(checked("private_math", None), RunOutcome::Passed);
    // Under a patch that makes the module public, the rejected code compiles.
    let public = patch(
        Direction::Wrong,
        "\
--- a/alpha/src/lib.rs
+++ b/alpha/src/lib.rs
@@ -2,3 +2,3 @@

-mod math;
+pub mod math;

",
    );
    assert_eq!(
        checked("private_math", Some(&public)),
        RunOutcome::Failed {
            site: Some("alpha/tests/compile_fail/private_math/rejected.rs".to_owned())
        }
    );
    let other = checked("other_reason", None);
    assert!(
        matches!(&other, RunOutcome::Unbuilt { src: true, reason } if reason.contains("no error that holds `E0603`") && reason.contains("E0308")),
        "{other:?}"
    );
    assert_eq!(checked("no_such_check", None), RunOutcome::Missing);
}

#[test]
fn a_patch_that_leaves_its_scope_or_touches_a_test_runs_nothing() {
    let refused = [
        // An inline test's scope is its items' module outside the module's tests.
        (
            TestKind::Inline,
            "\
--- a/alpha/src/math.rs
+++ b/alpha/src/math.rs
@@ -15,3 +15,3 @@
     fn times_multiplies() {
-        assert_eq!(times(3, 2), 6);
+        assert_eq!(times(3, 2), times(2, 3));
     }
",
            "`alpha/src/math.rs`: the patch changes test code",
        ),
        // A crate test's scope is its crate's `src/`.
        (
            TestKind::Crate,
            "\
--- a/alpha/tests/api.rs
+++ b/alpha/tests/api.rs
@@ -2,3 +2,3 @@
 fn doubles() {
-    assert_eq!(alpha::double(3), 6);
+    assert_eq!(alpha::double(3), alpha::double(3));
 }
",
            "`alpha/tests/api.rs` lies outside every scope's files",
        ),
        // A module a `#[cfg(test)] mod` line declares is a test's, though it lies in `src/`.
        (
            TestKind::Crate,
            "\
--- a/alpha/src/checks.rs
+++ b/alpha/src/checks.rs
@@ -2,3 +2,3 @@
 fn adds_one_to_zero() {
-    assert_eq!(crate::add_one(0), 1);
+    assert_eq!(crate::add_one(0), crate::add_one(0));
 }
",
            "`alpha/src/checks.rs` is a test's file",
        ),
        // An integration test's scope is its items' files, in any crate.
        (
            TestKind::Integration,
            "\
--- a/alpha/src/lib.rs
+++ b/alpha/src/lib.rs
@@ -8,3 +8,3 @@
 pub fn add_one(n: u32) -> u32 {
-    n + 1
+    n + 2
 }
",
            "`alpha/src/lib.rs` lies outside every scope's files",
        ),
    ];
    for (kind, diff, reason) in refused {
        assert_eq!(
            ends(kind, None, Some(&patch(Direction::Wrong, diff))),
            RunOutcome::OutOfScope(reason.to_owned()),
            "{kind:?}"
        );
    }
}

/// A statement whose tests have scopes in different files: a patch of either file runs every
/// test, and only a file outside all their scopes is refused.
#[test]
fn a_patch_of_any_of_its_tests_scopes_runs_them_all() {
    let (inline, inline_scope) = claim(TestKind::Inline, None);
    let flow = TestId {
        krate: "beta".into(),
        target: TestTarget::Test("flow".to_owned()),
        name: "quadruples".to_owned(),
    };
    let flow_scope = Scope {
        kind: TestKind::Integration,
        items: vec![item("beta", "quadruple")],
    };
    let tests = [inline.clone(), flow.clone()];
    let scopes = [inline_scope, flow_scope];
    let halves = patch(
        Direction::Wrong,
        "\
--- a/beta/src/lib.rs
+++ b/beta/src/lib.rs
@@ -4,3 +4,3 @@
 pub fn quadruple(n: u32) -> u32 {
-    alpha::double(alpha::double(n))
+    alpha::double(n)
 }
",
    );
    assert_eq!(
        run(Workspace::at(&fixture()), &tests, Some(&halves), &scopes),
        vec![
            (inline.clone(), RunOutcome::Passed),
            (
                flow.clone(),
                RunOutcome::Failed {
                    site: Some("beta/tests/flow.rs:3:5".to_owned())
                }
            ),
        ]
    );
    // A patch of the inline test's file runs the integration test too, which reads `times`.
    assert_eq!(
        run(
            Workspace::at(&fixture()),
            &tests,
            Some(&patch(Direction::Wrong, ADDS)),
            &scopes
        ),
        vec![
            (
                inline.clone(),
                RunOutcome::Failed {
                    site: Some("alpha/src/math.rs:17:9".to_owned())
                }
            ),
            (
                flow.clone(),
                RunOutcome::Failed {
                    site: Some("beta/tests/flow.rs:3:5".to_owned())
                }
            ),
        ]
    );
    let outside = patch(
        Direction::Wrong,
        "\
--- a/alpha/src/lib.rs
+++ b/alpha/src/lib.rs
@@ -8,3 +8,3 @@
 pub fn add_one(n: u32) -> u32 {
-    n + 1
+    n + 2
 }
",
    );
    let refused =
        RunOutcome::OutOfScope("`alpha/src/lib.rs` lies outside every scope's files".to_owned());
    assert_eq!(
        run(Workspace::at(&fixture()), &tests, Some(&outside), &scopes),
        vec![(inline, refused.clone()), (flow, refused)]
    );
}

#[test]
fn run_on_stubs_and_patches_cap_dead_code_lints() {
    let ws = Scratch::new().expect("scratch");
    let root = ws.path();
    Disk::make_dir(&root.join("stubby/src")).expect("src dir");
    Disk::make_dir(&root.join("stubby/tests")).expect("tests dir");
    root.join("stubby/Cargo.toml")
        .write_whole(&RawText(
            "[package]\nname = \"stubby\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ))
        .expect("manifest");
    // Mirrors a skeleton stub with `#![deny(dead_code)]` and an unused private wire helper struct.
    root.join("stubby/src/lib.rs")
        .write_whole(&RawText(
            "#![deny(dead_code)]\n\
             struct Wire { raw: u32 }\n\
             pub fn double(n: u32) -> u32 { let _ = n; todo!() }\n",
        ))
        .expect("stub lib");
    root.join("stubby/tests/api.rs")
        .write_whole(&RawText(
            "#[test]\nfn checks_double() { assert_eq!(stubby::double(2), 4); }\n",
        ))
        .expect("test file");

    let test = TestId {
        krate: "stubby".into(),
        target: TestTarget::Test("api".to_owned()),
        name: "checks_double".to_owned(),
    };
    let scope = Scope {
        kind: TestKind::Crate,
        items: vec![item("stubby", "double")],
    };

    // Uncapped `run` rejects `#![deny(dead_code)]` on the stubbed helper struct.
    let uncapped = run(
        Workspace::at(root),
        std::slice::from_ref(&test),
        None,
        std::slice::from_ref(&scope),
    );
    assert!(
        matches!(
            uncapped.as_slice(),
            [(_, RunOutcome::Unbuilt { src: false, .. })]
        ),
        "expected uncapped run to fail dead_code: {uncapped:?}"
    );

    // `run_on_stubs` caps lints so the stub builds and runs to its `todo!()` panic.
    let on_stubs = run_on_stubs(
        Workspace::at(root),
        std::slice::from_ref(&test),
        std::slice::from_ref(&scope),
    );
    assert!(
        matches!(
            on_stubs.as_slice(),
            [(_, RunOutcome::Failed { site: Some(loc) })] if loc.contains("src/lib.rs")
        ),
        "expected stub run to compile and panic in src/lib.rs: {on_stubs:?}"
    );

    // Real body uses `Wire`; a wrong patch that skips `Wire` triggers `dead_code`, yet `run` with
    // a patch caps lints so the test still builds and catches the behavioral bug.
    root.join("stubby/src/lib.rs")
        .write_whole(&RawText(
            "#![deny(dead_code)]\n\
             struct Wire { raw: u32 }\n\
             fn helper(w: Wire) -> u32 { w.raw * 2 }\n\
             pub fn double(n: u32) -> u32 { helper(Wire { raw: n }) }\n",
        ))
        .expect("real lib");
    let skip_helper = patch(
        Direction::Wrong,
        "\
--- a/stubby/src/lib.rs
+++ b/stubby/src/lib.rs
@@ -3,2 +3,2 @@
 fn helper(w: Wire) -> u32 { w.raw * 2 }
-pub fn double(n: u32) -> u32 { helper(Wire { raw: n }) }
+pub fn double(n: u32) -> u32 { n + 1 }
",
    );
    let patched = run(
        Workspace::at(root),
        std::slice::from_ref(&test),
        Some(&skip_helper),
        std::slice::from_ref(&scope),
    );
    assert!(
        matches!(
            patched.as_slice(),
            [(_, RunOutcome::Failed { site: Some(loc) })] if loc.contains("tests/api.rs")
        ),
        "expected patched run to compile past dead_code and fail test assertion: {patched:?}"
    );
}

#[test]
fn lint_based_compile_fail_enforces_deny_even_when_src_is_lint_capped() {
    let ws = Scratch::new().expect("scratch");
    let root = ws.path();
    Disk::make_dir(&root.join("stubby/src")).expect("src dir");
    Disk::make_dir(&root.join("stubby/tests/compile_fail/must_use_check")).expect("cf dir");
    root.join("stubby/Cargo.toml")
        .write_whole(&RawText(
            "[package]\nname = \"stubby\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ))
        .expect("manifest");
    root.join("stubby/src/lib.rs")
        .write_whole(&RawText(
            "#![deny(dead_code)]\n\
             struct Wire { raw: u32 }\n\
             #[must_use]\n\
             pub fn important(n: u32) -> u32 { let _ = n; todo!() }\n",
        ))
        .expect("stub lib");
    root.join("stubby/tests/compile_fail/must_use_check/rejected.rs")
        .write_whole(&RawText(
            "// expect-error: unused\n\
             #![deny(unused_must_use)]\n\
             #[test]\nfn drops_result() { stubby::important(1); }\n",
        ))
        .expect("rejected");
    root.join("stubby/tests/compile_fail/must_use_check/permitted.rs")
        .write_whole(&RawText(
            "#![deny(unused_must_use)]\n\
             #[test]\nfn uses_result() { let _ = stubby::important(1); }\n",
        ))
        .expect("permitted");

    let cf_test = TestId {
        krate: "stubby".into(),
        target: TestTarget::CompileFail,
        name: "must_use_check".to_owned(),
    };
    let scope = Scope {
        kind: TestKind::Crate,
        items: vec![item("stubby", "important")],
    };

    // On skeleton stubs with `#![deny(dead_code)]`, `src/` builds capped while `rejected.rs`
    // still fails `#![deny(unused_must_use)]`, so the compile-fail check passes.
    assert_eq!(
        run_on_stubs(
            Workspace::at(root),
            std::slice::from_ref(&cf_test),
            std::slice::from_ref(&scope)
        ),
        vec![(cf_test.clone(), RunOutcome::Passed)]
    );

    // Real code + unrelated patch: `CompileFail` must still pass (never false-fail on an
    // unrelated patch), and a patch removing `#[must_use]` must make `CompileFail` fail.
    root.join("stubby/src/lib.rs")
        .write_whole(&RawText(
            "#![deny(dead_code)]\n\
             struct Wire { raw: u32 }\n\
             fn helper(w: Wire) -> u32 { w.raw + 1 }\n\
             #[must_use]\n\
             pub fn important(n: u32) -> u32 { helper(Wire { raw: n }) }\n",
        ))
        .expect("real lib");
    let unrelated = patch(
        Direction::Wrong,
        "\
--- a/stubby/src/lib.rs
+++ b/stubby/src/lib.rs
@@ -4,2 +4,2 @@
 #[must_use]
-pub fn important(n: u32) -> u32 { helper(Wire { raw: n }) }
+pub fn important(n: u32) -> u32 { n }
",
    );
    assert_eq!(
        run(
            Workspace::at(root),
            std::slice::from_ref(&cf_test),
            Some(&unrelated),
            std::slice::from_ref(&scope)
        ),
        vec![(cf_test.clone(), RunOutcome::Passed)]
    );
    let drops_must_use = patch(
        Direction::Wrong,
        "\
--- a/stubby/src/lib.rs
+++ b/stubby/src/lib.rs
@@ -3,3 +3,2 @@
 fn helper(w: Wire) -> u32 { w.raw + 1 }
-#[must_use]
 pub fn important(n: u32) -> u32 { helper(Wire { raw: n }) }
",
    );
    assert!(matches!(
        run(
            Workspace::at(root),
            std::slice::from_ref(&cf_test),
            Some(&drops_must_use),
            std::slice::from_ref(&scope)
        )
        .as_slice(),
        [(_, RunOutcome::Failed { site: Some(loc) })] if loc.ends_with("rejected.rs")
    ));
}

#[cfg(unix)]
#[test]
fn a_clippy_that_gives_no_answer_lints_nothing_and_says_so() {
    let ws = Scratch::new().expect("scratch");
    let cargo = ws.path().join("cargo");
    let answers = |script: &str| {
        cargo
            .write_whole(&RawText(&format!("#!/bin/sh\n{script}\n")))
            .expect("fake cargo");
        Disk::set_mode(&cargo, 0o755).expect("mode");
        let env = [("PATH".to_owned(), ws.path().display().to_string())];
        let test = TestId {
            krate: "stubby".into(),
            target: TestTarget::Test("api".to_owned()),
            name: "checks".to_owned(),
        };
        lint_tests_on_stubs(Workspace::at(ws.path()).with_env(&env), &[test])
    };
    // A cargo with no clippy exits with a code, and one that is killed has said nothing.
    assert_eq!(answers("exit 101"), Vec::<String>::new());
    let unread = answers("kill -9 $$");
    assert!(
        unread.len() == 1 && unread[0].contains("clippy"),
        "{unread:?}"
    );
}

#[test]
fn lint_tests_on_stubs_rejects_test_lint_errors_while_ignoring_stub_src_and_path_dep_lints() {
    let ws = Scratch::new().expect("scratch");
    let root = ws.path();
    Disk::make_dir(&root.join("dep/src")).expect("dep src");
    Disk::make_dir(&root.join("stubby/src/bin")).expect("src/bin dir");
    Disk::make_dir(&root.join("stubby/tests")).expect("tests dir");
    root.join("Cargo.toml")
        .write_whole(&RawText(
            "[workspace]\nmembers = [\"dep\", \"stubby\"]\nresolver = \"3\"\n\
             [workspace.lints.rust]\nunsafe_code = \"forbid\"\nmissing_docs = \"forbid\"\ndead_code = \"deny\"\n\
             [workspace.lints.clippy]\npedantic = { level = \"warn\", priority = -1 }\ntodo = \"deny\"\nunwrap_used = \"deny\"\nallow_attributes = \"deny\"\n",
        ))
        .expect("ws manifest");
    // Stubbed local path dependency with dead helper and `todo!()`.
    root.join("dep/Cargo.toml")
        .write_whole(&RawText(
            "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             [lints]\nworkspace = true\n",
        ))
        .expect("dep manifest");
    root.join("dep/src/lib.rs")
        .write_whole(&RawText(
            "#![warn(missing_docs)]\n\
             struct UnusedDepWire { raw: u32 }\n\
             pub fn seed(n: u32) -> u32 { let _ = n; todo!() }\n",
        ))
        .expect("dep lib");
    root.join("stubby/Cargo.toml")
        .write_whole(&RawText(
            "[package]\nname = \"stubby\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             [dependencies]\ndep = { path = \"../dep\" }\n\
             [lints]\nworkspace = true\n",
        ))
        .expect("manifest");
    // Stubbed secondary binary (`src/bin/tool.rs`) with unused helper and `todo!()`.
    root.join("stubby/src/bin/tool.rs")
        .write_whole(&RawText(
            "struct UnusedBinWire { raw: u32 }\nfn main() { todo!() }\n",
        ))
        .expect("stub bin");
    // Stubbed `src/lib.rs` with `#![forbid]`, `#![deny]`, string literal holding `#![deny(`,
    // `unwrap()`, missing docs, unused helper, and `todo!()`.
    root.join("stubby/src/lib.rs")
        .write_whole(&RawText(
            "#![forbid(unsafe_code, missing_docs)]\n\
             #![deny(dead_code, unreachable_pub)]\n\
             struct Wire { raw: u32 }\n\
             pub const LITERAL: &str = \"#![deny(dead_code)]\";\n\
             pub fn items(n: u32) -> Vec<u32> { let _ = Some(dep::seed(n)).unwrap(); todo!() }\n",
        ))
        .expect("stub lib");
    // Integration test violates both `missing_docs` and `clippy::assert_is_empty`.
    root.join("stubby/tests/api.rs")
        .write_whole(&RawText(
            "#[test]\nfn checks_empty() { assert!(stubby::items(0).is_empty()); }\n",
        ))
        .expect("bad test");

    let test = TestId {
        krate: "stubby".into(),
        target: TestTarget::Test("api".to_owned()),
        name: "checks_empty".to_owned(),
    };
    let failures = lint_tests_on_stubs(Workspace::at(root), std::slice::from_ref(&test));
    assert_eq!(failures.len(), 1, "expected clippy failure: {failures:?}");
    assert!(
        failures[0].contains("tests/api.rs"),
        "expected error pointing at test file, not src/lib.rs: {}",
        failures[0]
    );
    assert!(
        !failures[0].contains("src/lib.rs"),
        "stub src/lib.rs lints must be suppressed: {}",
        failures[0]
    );

    // Fixing both lint errors makes `lint_tests_on_stubs` pass cleanly while both `stubby/src`
    // and its path dependency `dep/src` are still stubbed (and literal text stayed intact).
    root.join("stubby/tests/api.rs")
        .write_whole(&RawText(
            "//! Public API tests.\n\n\
             #[test]\nfn checks_empty() { assert_eq!(stubby::LITERAL, \"#![deny(dead_code)]\"); assert_eq!(stubby::items(0), Vec::<u32>::new()); }\n",
        ))
        .expect("clean test");
    let clean = lint_tests_on_stubs(Workspace::at(root), std::slice::from_ref(&test));
    assert_eq!(clean, Vec::<String>::new());
}

/// A workspace of one crate, `lone`, at `top`, with `depends` in its manifest and one crate test.
fn lone(top: &Path, depends: &str, test: &str) -> Result<(TestId, Scope), fair_os::OsError> {
    let write = |path: &str, text: &str| top.join(path).write_whole(&RawText(text));
    Disk::make_dir(&top.join("lone/src"))?;
    Disk::make_dir(&top.join("lone/tests"))?;
    write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"lone\"]\nresolver = \"2\"\n",
    )?;
    write(
        "lone/Cargo.toml",
        &format!("[package]\nname = \"lone\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{depends}"),
    )?;
    write("lone/src/lib.rs", "pub fn one() -> u32 { 1 }\n")?;
    write("lone/tests/api.rs", test)?;
    let test = TestId {
        krate: "lone".into(),
        target: TestTarget::Test("api".to_owned()),
        name: "holds".to_owned(),
    };
    let scope = Scope {
        kind: TestKind::Crate,
        items: vec![item("lone", "one")],
    };
    Ok((test, scope))
}

#[test]
fn a_run_gets_the_environment_the_workspace_is_given_under_what_the_run_sets() {
    let scratch = Scratch::new().expect("scratch");
    let top = scratch.path();
    let (test, scope) = lone(
        top,
        "",
        "#[test]\nfn holds() {\n    assert_eq!(std::env::var(\"JOB_SETTING\").as_deref(), Ok(\"stated\"));\n}\n",
    )
    .expect("a workspace");
    let elsewhere = top.join("elsewhere");
    let env = [
        ("JOB_SETTING".to_owned(), "stated".to_owned()),
        (
            "CARGO_TARGET_DIR".to_owned(),
            elsewhere.display().to_string(),
        ),
    ];
    let ran = |workspace: Workspace<'_>| {
        run(
            workspace,
            std::slice::from_ref(&test),
            None,
            std::slice::from_ref(&scope),
        )
    };
    assert!(matches!(
        ran(Workspace::at(top)).as_slice(),
        [(_, RunOutcome::Failed { .. })]
    ));
    assert_eq!(
        ran(Workspace::at(top).with_env(&env)),
        [(test.clone(), RunOutcome::Passed)]
    );
    assert!(!Disk::is_folder(&elsewhere));
}

#[test]
fn a_manifest_that_does_not_load_is_reported_with_its_cause() {
    let scratch = Scratch::new().expect("scratch");
    let (test, scope) = lone(
        scratch.path(),
        "[dependencies]\nheld = { version = \"1\", registry = \"unnamed-registry\" }\n",
        "#[test]\nfn holds() {}\n",
    )
    .expect("a workspace");
    let check = scratch.path().join("lone/tests/compile_fail/refused");
    Disk::make_dir(&check).expect("folder");
    for (file, text) in [
        ("rejected.rs", "// expect-error: mismatched\nfn main() {}\n"),
        ("permitted.rs", "fn main() {}\n"),
    ] {
        check.join(file).write_whole(&RawText(text)).expect("write");
    }
    let compile_fail = TestId {
        krate: "lone".into(),
        target: TestTarget::CompileFail,
        name: "refused".to_owned(),
    };
    let tests = [test, compile_fail];
    let ran = run(Workspace::at(scratch.path()), &tests, None, &[scope]);
    assert_eq!(ran.len(), tests.len());
    for (test, outcome) in ran {
        assert!(
            matches!(
                &outcome,
                RunOutcome::Unbuilt { src: false, reason }
                    if reason.starts_with("error: ") && reason.contains("`unnamed-registry`")
            ),
            "{test:?}: {outcome:?}"
        );
    }
}

/// The crate `lone` at `top` whose test target `api` holds `tests`, each by its name.
fn lone_with(
    top: &Path,
    source: &str,
    names: &[&str],
) -> Result<(Vec<TestId>, Scope), fair_os::OsError> {
    let (test, scope) = lone(top, "", source)?;
    let of = |name: &&str| TestId {
        name: (*name).to_owned(),
        ..test.clone()
    };
    Ok((names.iter().map(of).collect(), scope))
}

#[test]
fn a_test_writes_only_into_the_runs_copy_and_the_next_run_starts_from_the_workspace() {
    let scratch = Scratch::new().expect("scratch");
    let top = scratch.path();
    let (tests, scope) = lone_with(
        top,
        "#[test]
fn holds() {
    for file in [\"../data/deep/out.txt\", \"../top.txt\"] {
        assert_eq!(std::fs::read_to_string(file).unwrap(), \"old\");
        std::fs::write(file, \"new\").unwrap();
    }
    assert!(!std::path::Path::new(\"../data/more.txt\").exists());
    std::fs::write(\"../data/more.txt\", \"new\").unwrap();
    assert_eq!(std::fs::read_to_string(\"../linked.txt\").unwrap(), \"new\");
}
",
        &["holds"],
    )
    .expect("a workspace");
    Disk::make_dir(&top.join("data/deep")).expect("folder");
    for file in ["data/deep/out.txt", "top.txt"] {
        (top.join(file).write_whole(&RawText("old"))).expect("write");
    }
    Disk::link(&top.join("linked.txt"), Path::new("top.txt")).expect("a link");
    for _ in 0..2 {
        assert_eq!(
            run(
                Workspace::at(top),
                &tests,
                None,
                std::slice::from_ref(&scope)
            ),
            [(tests[0].clone(), RunOutcome::Passed)]
        );
    }
    assert!(!Disk::exists(&top.join("data/more.txt")));
    for file in ["data/deep/out.txt", "top.txt"] {
        let facts = Disk::facts(&top.join(file)).expect("facts");
        assert_eq!(facts.map(|facts| facts.len()), Some(3), "{file}");
    }
}

#[test]
fn a_test_passes_where_the_harness_counts_it_as_passed() {
    let scratch = Scratch::new().expect("scratch");
    let (tests, scope) = lone_with(
        scratch.path(),
        "#[test]
#[should_panic(expected = \"as told\")]
fn panics() { panic!(\"as told\"); }
#[test]
fn starts_a_program() {
    assert!(std::process::Command::new(\"echo\").arg(\"said\").status().unwrap().success());
}
#[test]
fn leaves() { std::process::exit(0); }
",
        &["panics", "starts_a_program", "leaves"],
    )
    .expect("a workspace");
    let ran = run(Workspace::at(scratch.path()), &tests, None, &[scope]);
    let ends: Vec<RunOutcome> = ran.into_iter().map(|(_, outcome)| outcome).collect();
    assert_eq!(
        ends,
        [
            RunOutcome::Passed,
            RunOutcome::Passed,
            RunOutcome::Failed { site: None }
        ]
    );
}

#[test]
fn a_patch_that_renames_a_file_its_scopes_do_not_hold_is_refused() {
    let scratch = Scratch::new().expect("scratch");
    let top = scratch.path();
    let (tests, scope) =
        lone_with(top, "#[test]\nfn holds() {}\n", &["holds"]).expect("a workspace");
    Disk::make_dir(&top.join("data")).expect("folder");
    for file in ["lone/tests/other.rs", "data/kept.rs"] {
        (top.join(file).write_whole(&RawText("// kept\n"))).expect("write");
    }
    let moved = |how: &str, from: &str| {
        let diff = format!(
            "diff --git a/{from} b/lone/src/new.rs\nsimilarity index 100%\n{how} from {from}\n{how} to lone/src/new.rs\n"
        );
        let ran = run(
            Workspace::at(top),
            &tests,
            Some(&patch(Direction::Wrong, &diff)),
            std::slice::from_ref(&scope),
        );
        ran[0].1.clone()
    };
    for from in ["lone/tests/other.rs", "data/kept.rs"] {
        assert!(
            matches!(moved("rename", from), RunOutcome::OutOfScope(why) if why.contains(from)),
            "{from}"
        );
    }
    // A copy leaves the file it reads as it was.
    assert_eq!(moved("copy", "data/kept.rs"), RunOutcome::Passed);
}

#[test]
fn a_compile_fail_check_states_an_error_of_its_own() {
    let scratch = Scratch::new().expect("scratch");
    let top = scratch.path();
    let (_, scope) = lone_with(top, "#[test]\nfn holds() {}\n", &[]).expect("a workspace");
    let ends = |expected: &str| {
        let check = top.join("lone/tests/compile_fail/refused");
        Disk::make_dir(&check).expect("folder");
        for (file, text) in [
            (
                "rejected.rs",
                format!("// expect-error: {expected}\nfn main() {{ let _: u8 = \"\"; }}\n"),
            ),
            ("permitted.rs", "fn main() {}\n".to_owned()),
        ] {
            check
                .join(file)
                .write_whole(&RawText(&text))
                .expect("write");
        }
        let test = TestId {
            krate: "lone".into(),
            target: TestTarget::CompileFail,
            name: "refused".to_owned(),
        };
        let ran = run(
            Workspace::at(top),
            &[test],
            None,
            std::slice::from_ref(&scope),
        );
        ran[0].1.clone()
    };
    for stated in ["error", "error:", "could not compile"] {
        assert!(
            matches!(ends(stated), RunOutcome::Unbuilt { src: true, .. }),
            "{stated}"
        );
    }
    for stated in ["E0308", "error[E0308]", "mismatched types"] {
        assert_eq!(ends(stated), RunOutcome::Passed, "{stated}");
    }
}

#[test]
fn a_run_that_is_stopped_says_nothing_of_the_test() {
    let scratch = Scratch::new().expect("scratch");
    let top = scratch.path();
    let begun = top.join("begun");
    let source = format!(
        "#[test]\nfn holds() {{ std::fs::write({begun:?}, \"\").unwrap(); std::thread::sleep(std::time::Duration::from_secs(600)); }}\n"
    );
    let (tests, scope) = lone_with(top, &source, &["holds"]).expect("a workspace");
    let stop = fair_os::Stop::default();
    let ran = std::thread::scope(|threads| {
        let ran =
            threads.spawn(|| run(Workspace::at(top).stopped_by(&stop), &tests, None, &[scope]));
        while !Disk::exists(&begun) && !ran.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        stop.stop();
        ran.join().expect("the run ended")
    });
    assert!(
        matches!(&ran[0].1, RunOutcome::Unanswered(why) if why.contains("stopped")),
        "{ran:?}"
    );
}
