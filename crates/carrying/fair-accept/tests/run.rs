//! `run` on the fixture workspace: each outcome for an inline, a crate and an integration test, with a cargo that builds nothing and answers as each test says.

#![allow(clippy::expect_used, reason = "test helpers fail loudly")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fair_accept::{
    Direction, ItemPath, Patch, RunOutcome, Scope, TestId, TestKind, TestTarget, Workspace,
    lint_tests_on_stubs, run, run_on_stubs,
};
use fair_form::Whole;
use fair_os::{By, Disk, Emitted, End, Exit, Printed, Run, Scratch, Scripted, WholeFile as _};

/// One cargo command, as a test reads it to answer.
struct Call {
    /// Its words, less those that each command over a crate gets.
    words: String,
    /// The crate's folder in the copy.
    dir: PathBuf,
    env: BTreeMap<String, String>,
}

impl Call {
    fn of(run: &Run) -> Call {
        let command = run.command();
        let text = |word: &std::ffi::OsStr| Path::new(word).display().to_string();
        let words: Vec<String> = command.get_args().map(text).collect();
        let dir = command.get_current_dir().unwrap_or(Path::new(""));
        let of_its_crate = format!(
            " --offline --color=never --manifest-path {}",
            dir.join("Cargo.toml").display()
        );
        Call {
            words: words.join(" ").replacen(&of_its_crate, "", 1),
            dir: dir.to_path_buf(),
            env: (command.get_envs())
                .filter_map(|(key, value)| Some((text(key), text(value?))))
                .collect(),
        }
    }

    /// The one test it runs, where it runs one.
    fn test(&self) -> Option<&str> {
        self.words.split_once(" --exact ")?.1.split(' ').next()
    }

    /// The text of the copy's file at `path` from the crate's folder, empty where there is none.
    fn reads(&self, path: &str) -> String {
        let read = Disk::read::<Whole>(&self.dir.join(path)).expect("a file reads");
        read.present()
            .expect("text")
            .map_or_else(String::new, |text| text.0)
    }

    /// The code of the compile-fail check it builds, empty where it builds none.
    fn checked_code(&self) -> String {
        self.reads("tests/fair_compile_fail.rs")
    }

    /// Whether it caps the lints of all it builds.
    fn caps_lints(&self) -> bool {
        ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"]
            .iter()
            .filter_map(|key| self.env.get(*key))
            .any(|flags| flags.ends_with("--cap-lints=allow"))
    }
}

/// A cargo that builds nothing, whose every command ends as `answer` says.
fn cargo(answer: impl Fn(&Call) -> End + Send + Sync + 'static) -> Scripted {
    Scripted::new(move |run| Ok(answer(&Call::of(run))))
}

/// The words of each command `cargo` was given.
fn asked(cargo: &Scripted) -> Vec<String> {
    cargo.given(|run, _| Call::of(run).words)
}

fn ended(code: i32, out: &str, err: &str) -> End {
    let whole = |text: &str| Emitted::whole(&Whole(text.to_owned()));
    End::fake(
        By::Exit(Exit::Code(code)),
        Printed::fake(whole(out), whole(err)),
    )
}

fn built() -> End {
    ended(
        0,
        "",
        "    Finished `test` profile [unoptimized] target(s)\n",
    )
}

/// A build that fails with `error`.
fn unbuilt(error: &str) -> End {
    let count = "error: could not compile `alpha` (lib) due to 1 previous error";
    ended(
        101,
        "",
        &format!("   Compiling alpha\n{error}\n\n{count}\n"),
    )
}

fn passed(test: &str) -> End {
    let said = format!("\nrunning 1 test\ntest {test} ... ok\n\ntest result: ok. 1 passed;\n");
    ended(0, &said, "")
}

/// A run whose one test `test` panics at `site`.
fn failed(test: &str, site: &str) -> End {
    let said = format!(
        "\nrunning 1 test\ntest {test} ... FAILED\n\nfailures:\n\n---- {test} stdout ----\n\n\
         thread '{test}' (3511776) panicked at {site}:\nassertion `left == right` failed\n\n\
         failures:\n    {test}\n\ntest result: FAILED. 0 passed; 1 failed;\n"
    );
    ended(101, &said, "error: test failed, to rerun pass `--lib`\n")
}

/// Each of the fixture's claiming tests, with the words that name its target and its assertion's place once `times` adds.
const CLAIMING: [(TestKind, &str, &str, &str); 3] = [
    (
        TestKind::Inline,
        "test --lib",
        "math::tests::times_multiplies",
        "alpha/src/math.rs:17:9",
    ),
    (
        TestKind::Crate,
        "test --test api",
        "doubles",
        "alpha/tests/api.rs:3:5",
    ),
    (
        TestKind::Integration,
        "test --test flow",
        "quadruples",
        "beta/tests/flow.rs:3:5",
    ),
];

/// What cargo answers of the fixture: a claiming test fails where the copy's `times` adds, and the integration test where its `quadruple` doubles once.
fn of_the_fixture(call: &Call) -> End {
    let claiming = CLAIMING.map(|(_, target, name, site)| (target, name, site));
    let Some((_, claims, site)) =
        (claiming.into_iter()).find(|(target, ..)| call.words.starts_with(target))
    else {
        let refusal = "error: no test target named `no_such_target` in default-run packages\n";
        return ended(101, "", refusal);
    };
    let adds = call.reads("../alpha/src/math.rs").contains("n + by");
    let halves = (call.reads("../beta/src/lib.rs")).contains("    alpha::double(n)\n");
    match call.test() {
        None => built(),
        Some(name) if name != claims => ended(
            0,
            "\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 2 filtered out\n",
            "",
        ),
        Some(name) if adds || (halves && name == "quadruples") => failed(name, site),
        Some(name) => passed(name),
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

/// How the fixture's claiming test of `kind` ends under `patch`, run by `cargo`.
fn ends(cargo: &Scripted, kind: TestKind, name: Option<&str>, patch: Option<&Patch>) -> RunOutcome {
    let (test, scope) = claim(kind, name);
    let mut ran = run(
        Workspace::at(&fixture()).run_by(cargo),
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

/// Turns `times`' operands round, which no claiming test minds.
const SWAPS: &str = "\
--- a/alpha/src/math.rs
+++ b/alpha/src/math.rs
@@ -6,3 +6,3 @@
 fn times(n: u32, by: u32) -> u32 {
-    n * by
+    by * n
 }
";

#[test]
fn each_claiming_test_passes_on_the_real_code_and_under_a_patch_it_permits() {
    let swapped = patch(Direction::Permitted, SWAPS);
    for (kind, target, name, _) in CLAIMING {
        let cargo = cargo(of_the_fixture);
        assert_eq!(
            ends(&cargo, kind, None, None),
            RunOutcome::Passed,
            "{kind:?}"
        );
        assert_eq!(
            ends(&cargo, kind, None, Some(&swapped)),
            RunOutcome::Passed,
            "{kind:?}"
        );
        // Each run builds the test's target alone, then runs the one test, ignored or not.
        let each = [
            format!("{target} --no-run"),
            format!("{target} -- --exact {name} --include-ignored --test-threads=1"),
        ];
        assert_eq!(asked(&cargo), [each.clone(), each].concat());
    }
}

#[test]
fn a_wrong_patch_fails_each_claiming_test_at_its_assertion() {
    let wrong = patch(Direction::Wrong, ADDS);
    for (kind, _, _, site) in CLAIMING {
        assert_eq!(
            ends(&cargo(of_the_fixture), kind, None, Some(&wrong)),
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
            ends(&cargo(of_the_fixture), kind, Some("no_such_test"), None),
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
            Workspace::at(&fixture()).run_by(&cargo(of_the_fixture)),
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
    let cargo = cargo(|call| match call.test() {
        None => built(),
        Some(name) if call.reads("src/lib.rs").contains("    n * 3\n") => passed(name),
        Some(name) => failed(name, "src/lib.rs:12:9"),
    });
    let ends = |patch| {
        run(
            Workspace::at(&single).run_by(&cargo),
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
    // The slot keeps its copy, and a run of the real code puts back what the patch changed.
    assert_eq!(ends(None), vec![(test.clone(), RunOutcome::Passed)]);
}

#[test]
fn a_test_that_does_not_build_is_unbuilt_and_says_whether_its_src_builds() {
    let swapped = patch(Direction::Permitted, SWAPS);
    for src in [true, false] {
        let cargo = cargo(move |call| {
            if src && call.words == "build" {
                return built();
            }
            unbuilt(
                "error[E0425]: cannot find function `times` in this scope\n  --> alpha/src/math.rs:16:20\n   |",
            )
        });
        assert_eq!(
            ends(&cargo, TestKind::Inline, None, Some(&swapped)),
            RunOutcome::Unbuilt {
                src,
                reason: "error[E0425]: cannot find function `times` in this scope at alpha/src/math.rs:16:20".to_owned(),
            }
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
        let cargo = cargo(of_the_fixture);
        let outcome = ends(&cargo, kind, None, Some(&stale));
        assert!(
            matches!(&outcome, RunOutcome::Unapplied(reason) if reason.starts_with("the patch does not apply")),
            "{kind:?}: {outcome:?}"
        );
        assert_eq!(asked(&cargo), Vec::<String>::new());
    }
}

/// The compile-fail check `name` of the fixture's `alpha`, with its scope.
fn check(name: &str) -> (TestId, Scope) {
    let test = TestId {
        krate: "alpha".into(),
        target: TestTarget::CompileFail,
        name: name.to_owned(),
    };
    let scope = Scope {
        kind: TestKind::Crate,
        items: vec![item("alpha", "double")],
    };
    (test, scope)
}

/// The compiler's error on code that names a private module.
const PRIVATE: &str =
    "error[E0603]: module `math` is private\n --> alpha/tests/fair_compile_fail.rs:4:20\n  |";
/// The compiler's error on a value of another type.
const MISMATCHED: &str =
    "error[E0308]: mismatched types\n --> alpha/tests/fair_compile_fail.rs:4:19\n  |";

#[test]
fn a_compile_fail_check_passes_where_its_rejected_code_fails_for_its_stated_reason() {
    let checked = |name: &str, patch: Option<&Patch>| {
        let cargo = cargo(|call| {
            let code = call.checked_code();
            if code.contains("alpha::math::") && !call.reads("src/lib.rs").contains("pub mod math")
            {
                unbuilt(PRIVATE)
            } else if code.contains("let _: bool") {
                unbuilt(MISMATCHED)
            } else {
                built()
            }
        });
        let (test, scope) = check(name);
        let mut ran = run(
            Workspace::at(&fixture()).run_by(&cargo),
            &[test],
            patch,
            &[scope],
        );
        assert_eq!(ran.len(), 1);
        ran.remove(0).1
    };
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
        let cargo = cargo(of_the_fixture);
        assert_eq!(
            ends(&cargo, kind, None, Some(&patch(Direction::Wrong, diff))),
            RunOutcome::OutOfScope(reason.to_owned()),
            "{kind:?}"
        );
        assert_eq!(asked(&cargo), Vec::<String>::new());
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
    let ends = |diff: &str| {
        run(
            Workspace::at(&fixture()).run_by(&cargo(of_the_fixture)),
            &tests,
            Some(&patch(Direction::Wrong, diff)),
            &scopes,
        )
    };
    let halves = "\
--- a/beta/src/lib.rs
+++ b/beta/src/lib.rs
@@ -4,3 +4,3 @@
 pub fn quadruple(n: u32) -> u32 {
-    alpha::double(alpha::double(n))
+    alpha::double(n)
 }
";
    assert_eq!(
        ends(halves),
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
        ends(ADDS),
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
    let outside = "\
--- a/alpha/src/lib.rs
+++ b/alpha/src/lib.rs
@@ -8,3 +8,3 @@
 pub fn add_one(n: u32) -> u32 {
-    n + 1
+    n + 2
 }
";
    let refused =
        RunOutcome::OutOfScope("`alpha/src/lib.rs` lies outside every scope's files".to_owned());
    assert_eq!(
        ends(outside),
        vec![(inline, refused.clone()), (flow, refused)]
    );
}

/// Stubs and wrong patches leave dead code, which a crate may deny, while a compile-fail check may state a lint.
#[test]
fn stubs_and_patches_cap_every_lint_but_those_of_a_compile_fail_checks_own_code() {
    let cargo = cargo(|call| {
        let code = call.checked_code();
        let keeps_its_own =
            call.words == "rustc --test fair_compile_fail --profile test -- --cap-lints=forbid";
        if !call.caps_lints() {
            unbuilt("error: struct `Wire` is never constructed\n --> alpha/src/lib.rs:2:8\n  |")
        } else if code.contains("alpha::math::") && keeps_its_own {
            unbuilt(PRIVATE)
        } else if code.is_empty() && call.words != "build" {
            of_the_fixture(call)
        } else {
            built()
        }
    });
    let workspace = fixture();
    let workspace = Workspace::at(&workspace).run_by(&cargo);
    let (test, scope) = claim(TestKind::Crate, None);
    let tests = [test, check("private_math").0];
    let scopes = [scope];
    let outcomes = |ran: Vec<(TestId, RunOutcome)>| -> Vec<RunOutcome> {
        ran.into_iter().map(|(_, outcome)| outcome).collect()
    };

    let passes = [RunOutcome::Passed, RunOutcome::Passed];
    assert_eq!(outcomes(run_on_stubs(workspace, &tests, &scopes)), passes);
    let swapped = patch(Direction::Permitted, SWAPS);
    assert_eq!(
        outcomes(run(workspace, &tests, Some(&swapped), &scopes)),
        passes
    );
    // The real code answers for its own lints.
    let dead = RunOutcome::Unbuilt {
        src: false,
        reason: "error: struct `Wire` is never constructed at alpha/src/lib.rs:2:8".to_owned(),
    };
    assert_eq!(outcomes(run(workspace, &tests[..1], None, &scopes)), [dead]);
}

#[test]
fn a_clippy_that_gives_no_answer_lints_nothing_and_says_so() {
    let (test, _) = claim(TestKind::Crate, None);
    let lints = |end: End| {
        lint_tests_on_stubs(
            Workspace::at(&fixture()).run_by(&cargo(move |_| end.clone())),
            std::slice::from_ref(&test),
        )
    };
    // A cargo with no clippy exits with a code, and one that is killed has said nothing.
    assert_eq!(
        lints(ended(101, "", "error: no such command: `clippy`\n")),
        Vec::<String>::new()
    );
    let killed = End::fake(
        By::Exit(Exit::Signal(9)),
        Printed::fake(Emitted::empty(), Emitted::empty()),
    );
    let unread = lints(killed);
    assert!(
        unread.len() == 1 && unread[0].contains("clippy"),
        "{unread:?}"
    );
}

#[test]
fn lint_tests_on_stubs_rejects_test_lint_errors_while_ignoring_stub_src_and_path_dep_lints() {
    let ws = Scratch::new().expect("scratch");
    let root = ws.path();
    // `stubby`, its second binary and the crate it depends on by path are all stubs.
    for (path, text) in [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"dep\", \"stubby\"]\nresolver = \"3\"\n\
             [workspace.lints.rust]\nunsafe_code = \"forbid\"\nmissing_docs = \"forbid\"\n",
        ),
        (
            "dep/Cargo.toml",
            "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             [lints]\nworkspace = true\n",
        ),
        ("dep/src/lib.rs", "pub fn seed() -> u32 { todo!() }\n"),
        (
            "stubby/Cargo.toml",
            "[package]\nname = \"stubby\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             [dependencies]\ndep = { path = \"../dep\" }\n\
             [lints]\nworkspace = true\n",
        ),
        ("stubby/src/bin/tool.rs", "fn main() { todo!() }\n"),
        (
            "stubby/src/lib.rs",
            "pub fn items() -> Vec<u32> { todo!() }\n",
        ),
    ] {
        write(&root.join(path), text);
    }
    let cargo = cargo(|call| {
        if call.words == "clippy --version" {
            return built();
        }
        assert_eq!(call.words, "clippy --no-deps --test api -- -D warnings");
        let stubs = ["src/lib.rs", "src/bin/tool.rs", "../dep/src/lib.rs"];
        let linted = (stubs.iter()).find(|stub| !call.reads(stub).starts_with("#![allow(warnings"));
        if let Some(stub) = linted {
            unbuilt(&format!(
                "error: `todo` should not be present\n --> stubby/{stub}:1:1\n  |"
            ))
        } else if (call.reads("../Cargo.toml")).contains("missing_docs = \"forbid\"") {
            unbuilt(
                "error[E0453]: allow(missing_docs) incompatible with previous forbid\n --> stubby/src/lib.rs:1:1\n  |",
            )
        } else if call.reads("tests/api.rs").contains("is_empty()") {
            unbuilt(
                "error: used `assert!` to check that a value is empty\n --> stubby/tests/api.rs:2:21\n  |",
            )
        } else {
            built()
        }
    });

    let test = TestId {
        krate: "stubby".into(),
        target: TestTarget::Test("api".to_owned()),
        name: "checks_empty".to_owned(),
    };
    let lints = |body: &str| {
        write(
            &root.join("stubby/tests/api.rs"),
            &format!("#[test]\nfn checks_empty() {{ {body} }}\n"),
        );
        lint_tests_on_stubs(
            Workspace::at(root).run_by(&cargo),
            std::slice::from_ref(&test),
        )
    };
    let failures = lints("assert!(stubby::items().is_empty());");
    assert_eq!(failures.len(), 1, "expected clippy failure: {failures:?}");
    assert!(
        failures[0].contains("tests/api.rs"),
        "expected error pointing at test file, not src/lib.rs: {}",
        failures[0]
    );
    // Once the test is clean nothing is left to say, though every `src` is still a stub.
    let clean = lints("assert_eq!(stubby::items(), Vec::<u32>::new());");
    assert_eq!(clean, Vec::<String>::new());
}

/// Writes `text` at `path`, in a folder made for it.
fn write(path: &Path, text: &str) {
    Disk::make_dir(path.parent().expect("a folder")).expect("folder");
    path.write_whole(&Whole(text.to_owned())).expect("write");
}

/// A workspace of the one crate `lone` at `top`, with one test target, `api`: the tests `names` of it, and their scope.
fn lone(top: &Path, names: &[&str]) -> (Vec<TestId>, Scope) {
    only(top, "lone", names)
}

/// [`lone`], its crate named `krate`.
fn only(top: &Path, krate: &str, names: &[&str]) -> (Vec<TestId>, Scope) {
    let folder = top.join(krate);
    for (path, text) in [
        (
            top.join("Cargo.toml"),
            format!("[workspace]\nmembers = [\"{krate}\"]\nresolver = \"2\"\n"),
        ),
        (
            folder.join("Cargo.toml"),
            format!("[package]\nname = \"{krate}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        ),
        (
            folder.join("src/lib.rs"),
            "pub fn one() -> u32 { 1 }\n".to_owned(),
        ),
        (
            folder.join("tests/api.rs"),
            "#[test]\nfn holds() {}\n".to_owned(),
        ),
    ] {
        write(&path, &text);
    }
    let of = |name: &&str| TestId {
        krate: krate.into(),
        target: TestTarget::Test("api".to_owned()),
        name: (*name).to_owned(),
    };
    let scope = Scope {
        kind: TestKind::Crate,
        items: vec![item(krate, "one")],
    };
    (names.iter().map(of).collect(), scope)
}

/// Gives `lone` at `top` the compile-fail check `refused`, whose rejected code states `expected`.
fn refused(top: &Path, expected: &str) -> TestId {
    let folder = top.join("lone/tests/compile_fail/refused");
    let rejected = format!("// expect-error: {expected}\nfn main() {{ let _: u8 = \"\"; }}\n");
    write(&folder.join("rejected.rs"), &rejected);
    write(&folder.join("permitted.rs"), "fn main() {}\n");
    TestId {
        krate: "lone".into(),
        target: TestTarget::CompileFail,
        name: "refused".to_owned(),
    }
}

#[test]
fn a_run_gets_the_environment_the_workspace_is_given_under_what_the_run_sets() {
    let scratch = Scratch::new().expect("scratch");
    let top = scratch.path();
    let (tests, scope) = lone(top, &["holds"]);
    let elsewhere = top.join("elsewhere").display().to_string();
    let env = [
        ("JOB_SETTING".to_owned(), "stated".to_owned()),
        ("CARGO_TARGET_DIR".to_owned(), elsewhere.clone()),
    ];
    let cargo = cargo(|call| match call.test() {
        Some(name) => passed(name),
        None => built(),
    });
    let ran = run(
        Workspace::at(top).with_env(&env).run_by(&cargo),
        &tests,
        None,
        &[scope],
    );
    assert_eq!(ran, [(tests[0].clone(), RunOutcome::Passed)]);
    let given = cargo.given(|run, _| Call::of(run).env);
    assert_eq!(given.len(), 2);
    for env in given {
        assert_eq!(env["JOB_SETTING"], "stated");
        assert_ne!(env["CARGO_TARGET_DIR"], elsewhere);
    }
}

#[test]
fn a_manifest_that_does_not_load_is_reported_with_its_cause() {
    let scratch = Scratch::new().expect("scratch");
    let (mut tests, scope) = lone(scratch.path(), &["holds"]);
    tests.push(refused(scratch.path(), "mismatched"));
    let cargo = cargo(|_| {
        ended(
            101,
            "",
            "error: failed to parse manifest at `lone/Cargo.toml`\n\nCaused by:\n  registry index was not found in any configuration: `unnamed-registry`\n",
        )
    });
    let ran = run(
        Workspace::at(scratch.path()).run_by(&cargo),
        &tests,
        None,
        &[scope],
    );
    let unloaded = RunOutcome::Unbuilt {
        src: false,
        reason: "error: failed to parse manifest at `lone/Cargo.toml`: registry index was not found in any configuration: `unnamed-registry`".to_owned(),
    };
    let every: Vec<_> = (tests.into_iter())
        .map(|test| (test, unloaded.clone()))
        .collect();
    assert_eq!(ran, every);
}

#[test]
fn a_test_writes_only_into_the_runs_copy_and_the_next_run_starts_from_the_workspace() {
    let scratch = Scratch::new().expect("scratch");
    let top = scratch.path();
    // A crate no other test names keeps both runs in one slot.
    let (tests, scope) = only(top, "written", &["holds"]);
    for file in ["data/deep/out.txt", "top.txt"] {
        write(&top.join(file), "old");
    }
    Disk::link(&top.join("linked.txt"), Path::new("top.txt")).expect("a link");
    // The test writes beside its crate, over files that are there and to one that is not.
    let cargo = cargo(|call| {
        let Some(name) = call.test() else {
            return built();
        };
        for file in ["../data/deep/out.txt", "../top.txt"] {
            assert_eq!(call.reads(file), "old");
            write(&call.dir.join(file), "new");
        }
        assert_eq!(call.reads("../data/more.txt"), "");
        write(&call.dir.join("../data/more.txt"), "new");
        assert_eq!(call.reads("../linked.txt"), "new");
        passed(name)
    });
    for _ in 0..2 {
        assert_eq!(
            run(
                Workspace::at(top).run_by(&cargo),
                &tests,
                None,
                std::slice::from_ref(&scope)
            ),
            [(tests[0].clone(), RunOutcome::Passed)]
        );
    }
    assert!(!Disk::exists(&top.join("data/more.txt")));
    for file in ["data/deep/out.txt", "top.txt"] {
        let read = Disk::read::<Whole>(&top.join(file)).expect("a file reads");
        assert_eq!(
            read.present().expect("text"),
            Some(Whole("old".to_owned())),
            "{file}"
        );
    }
}

#[test]
fn a_test_passes_where_the_harness_counts_it_as_passed() {
    let scratch = Scratch::new().expect("scratch");
    let (tests, scope) = lone(scratch.path(), &["panics", "starts_a_program", "leaves"]);
    let cargo = cargo(|call| {
        let said = match call.test() {
            None => return built(),
            Some("panics") => "panics - should panic ... ok\n\ntest result: ok. 1 passed;\n",
            Some("starts_a_program") => {
                "starts_a_program ... said\nok\n\ntest result: ok. 1 passed;\n"
            }
            // The test ends the whole harness, with code 0.
            Some(_) => "leaves ... ",
        };
        ended(0, &format!("\nrunning 1 test\ntest {said}"), "")
    });
    let ran = run(
        Workspace::at(scratch.path()).run_by(&cargo),
        &tests,
        None,
        &[scope],
    );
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
    let (tests, scope) = lone(top, &["holds"]);
    for file in ["lone/tests/other.rs", "data/kept.rs"] {
        write(&top.join(file), "// kept\n");
    }
    let cargo = cargo(|call| match call.test() {
        Some(name) => passed(name),
        None => built(),
    });
    let moved = |how: &str, from: &str| {
        let diff = format!(
            "diff --git a/{from} b/lone/src/new.rs\nsimilarity index 100%\n{how} from {from}\n{how} to lone/src/new.rs\n"
        );
        let ran = run(
            Workspace::at(top).run_by(&cargo),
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
    let (_, scope) = lone(top, &[]);
    let cargo = cargo(|call| {
        if call.checked_code().contains("let _: u8 = \"\"") {
            unbuilt(MISMATCHED)
        } else {
            built()
        }
    });
    let ends = |expected: &str| {
        let ran = run(
            Workspace::at(top).run_by(&cargo),
            &[refused(top, expected)],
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
    let (tests, scope) = lone(scratch.path(), &["holds"]);
    let stop = fair_os::Stop::default();
    // The stop comes as the build ends, so the test's own run ends by it.
    let stops = stop.clone();
    let cargo = cargo(move |_| {
        stops.stop();
        built()
    });
    let ran = run(
        Workspace::at(scratch.path())
            .run_by(&cargo)
            .stopped_by(&stop),
        &tests,
        None,
        &[scope],
    );
    assert_eq!(asked(&cargo).len(), 2);
    assert!(
        matches!(&ran[0].1, RunOutcome::Unanswered(why) if why.contains("stopped")),
        "{ran:?}"
    );
}
