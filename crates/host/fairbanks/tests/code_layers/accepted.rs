//! End-to-end host integration tests for the crate-level `accepted_tests` `TestPlan` pipeline.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use super::{
    Fact, FakeBackend, Repo, Report, ReportKind, Said, TIES_PATH, TestHost, answer, calls, common,
    init_rust_adapter_manifest_repo, layer_of, write,
};
use crate::common::Plain as _;
use fair_protocol::{Caller, Service as _};

const ROOT: &str = "# fair 1.0\ndeliver.verify spec { path = \"../verify\", accepted_tests = true, covers = { alpha } }\n";

const PLAN_PATH: &str = "verify/accepted/alpha/plan.tsv";
const PLACED_PATH: &str = "verify/accepted/alpha/placed.tsv";
const REVIEW_PATH: &str = "verify/accepted/alpha/review.tsv";

const DESIGN: &str = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                      pub fn flip(b: bool) → bool\n\
                      pub fn keep(b: bool) → bool\n\
                      pub fn same(b: bool) → bool\n\
                      rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                      rule keeps must then ∀ b ∈ bool · keep(b) = b\n\
                      rule sames must then ∀ b ∈ bool · same(b) = b\n";

const LIB: &str = "//! Three boolean helpers.

/// Inverts `b`.
pub fn flip(b: bool) -> bool {
    !b
}

/// Returns `b`.
pub fn keep(b: bool) -> bool {
    b
}

/// Returns `b`.
pub fn same(b: bool) -> bool {
    b
}
";

const ROWS: &str = "\
flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
keep\talpha:src/lib.rs\tkeep\tcarries\tworker\t\tfn\n\
same\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
keeps\talpha:src/lib.rs\tkeep\tcarries\tworker\t\tfn\n\
sames\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";

fn built_under(root: &str, design: &str, lib: &str, rows: &str) -> Repo {
    let repo = init_rust_adapter_manifest_repo(root, design);
    repo.write("alpha/src/lib.rs", lib);
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Seed crate and ties"]);
    repo
}

fn fresh() -> Repo {
    built_under(ROOT, DESIGN, LIB, ROWS)
}

fn folder(brief: &str) -> &str {
    let at = brief.find("Your working folder is `").unwrap() + "Your working folder is `".len();
    let rest = &brief[at..];
    rest[..rest.find('`').unwrap()].trim_end_matches('/')
}

fn line_patch_at(path: &str, text: &str, at: usize, new: &str) -> String {
    let old = text.lines().nth(at).unwrap();
    format!(
        "--- a/{path}\n+++ b/{path}\n@@ -{at},3 +{at},3 @@\n {}\n-{old}\n+{new}\n {}\n",
        text.lines().nth(at - 1).unwrap(),
        text.lines().nth(at + 1).unwrap(),
    )
}

fn body_patch(dir: &Path, path: &str, function: &str, body: &str) -> String {
    let text = common::text_of(dir.join(path)).unwrap();
    let head = format!("fn {function}(");
    let at = text
        .lines()
        .position(|line| {
            line.trim_start_matches("pub(crate) ")
                .trim_start_matches("pub ")
                .starts_with(&head)
        })
        .unwrap();
    line_patch_at(path, &text, at + 1, &format!("    {body}"))
}

fn report_edit(host: &TestHost, id: &fair_agent::SessionId, at: &str, said: &str) {
    let report = Report::Open {
        targets: Vec::new(),
        at: at.parse().unwrap(),
        kind: ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(common::sent(said)).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(id), calls::Finding { report })
        .unwrap();
}

fn settle_wire(host: &TestHost) -> String {
    (host.events(calls::Events { since: None }).iter().rev())
        .find_map(|event| match event.fact() {
            Fact::Engine(said @ (Said::Settled(_) | Said::ChecksFailed { .. })) => {
                Some(common::wire(said))
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// Configurable stand-ins for driving the crate-level `accepted_tests` roles.
struct Harness<'a> {
    plan: &'a dyn Fn(&str, &Path),
    plan_review: &'a dyn Fn(&str, &Path),
    write: &'a dyn Fn(&str, &Path),
    review: &'a dyn Fn(&str, &Path),
    judge: &'a dyn Fn(&str, &Path),
    code: &'a dyn Fn(&str) -> Option<String>,
    fix_lib: Option<(&'a str, &'a str)>,
    disputes: bool,
}

impl Default for Harness<'static> {
    fn default() -> Self {
        Self {
            plan: &default_plan,
            plan_review: &approve_plan,
            write: &write_strong_tests,
            review: &standard_review,
            judge: &standard_judge,
            code: &|_| None,
            fix_lib: None,
            disputes: false,
        }
    }
}

#[derive(Default)]
struct RunLog {
    roles: Vec<&'static str>,
    timeline: Vec<String>,
    briefs: Vec<(&'static str, String)>,
    sent_back: Vec<(String, String)>,
    reported: Vec<String>,
    disputed: Vec<String>,
    fixed: Vec<String>,
}

fn handle_accepted(
    host: &TestHost,
    id: &fair_agent::SessionId,
    brief_text: &str,
    dir: &Path,
    refused: &BTreeMap<String, String>,
    h: &Harness<'_>,
    log: &mut RunLog,
) {
    let role = if brief_text.contains("# You plan a crate's test suite") {
        (h.plan)(brief_text, dir);
        "plan"
    } else if brief_text.contains("# You review a crate's test plan") {
        (h.plan_review)(brief_text, dir);
        "plan-review"
    } else if brief_text.contains("# You write tests for a crate's approved test plan") {
        if brief_text.contains("the judge ruled the code at fault") {
            let lib = common::text_of(dir.join("alpha/src/lib.rs")).unwrap_or_default();
            let still_broken = !h.fix_lib.is_some_and(|(mark, _)| lib.contains(mark));
            if still_broken {
                let target = brief_text
                    .split_once("finding at `")
                    .and_then(|(_, rest)| rest.split_once('`'))
                    .map_or("alpha/src/lib.rs", |(path, _)| path);
                report_edit(
                    host,
                    id,
                    target,
                    "The code breaks `flips`: test `checks_flip` fails on it. Fix the code, not the test.",
                );
                log.reported.push("code breaks flips".to_owned());
            }
            "breaks"
        } else {
            let back = refused.get(&id.to_string()).map_or("", String::as_str);
            (h.write)(&format!("{brief_text}\n{back}"), dir);
            "write"
        }
    } else if brief_text.contains("# You adversarially review a crate's test suite") {
        (h.review)(brief_text, dir);
        "review"
    } else {
        (h.judge)(brief_text, dir);
        if brief_text.contains("filed a dispute finding") {
            "dispute-judge"
        } else {
            "judge"
        }
    };
    log.roles.push(role);
    log.timeline.push(format!("accepted:{role}"));
    log.briefs.push((role, brief_text.to_owned()));
}

fn drive(repo: &Repo, backend: &FakeBackend, host: &TestHost, h: &Harness<'_>) -> RunLog {
    drive_until(repo, backend, host, h, None)
}

fn drive_until(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    h: &Harness<'_>,
    stop_after_role: Option<&str>,
) -> RunLog {
    let mut log = RunLog::default();
    let mut refused: BTreeMap<String, String> = BTreeMap::new();
    for _ in 0..80 {
        host.arc().drained();
        let status = host.status(calls::Status {});
        let busy: Vec<_> = status
            .crew
            .into_iter()
            .filter(|w| w.task.is_some())
            .map(|w| w.session)
            .collect();
        if busy.is_empty() {
            return log;
        }
        for id in busy {
            let (_, launch, _) = backend
                .launched()
                .into_iter()
                .find(|(i, _, _)| *i == id)
                .unwrap();
            let dir = backend.worktree(&repo.0, launch.name());
            let brief = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
            let brief_owned = brief.as_str();
            let brief_text = brief_owned.as_str();
            let layer = layer_of(host, &id).unwrap_or_default();
            let mut rows = String::new();
            let (rep_before, disp_before) = (log.reported.len(), log.disputed.len());

            if layer == "accepted_tests" {
                handle_accepted(host, &id, brief_text, &dir, &refused, h, &mut log);
            } else {
                log.timeline.push(layer.clone());
                if let Some((_, fixed)) =
                    h.fix_lib.filter(|_| brief_text.contains("The code breaks"))
                {
                    write(&dir, "alpha/src/lib.rs", fixed);
                    log.fixed.push(layer.clone());
                }
                rows = answer(&layer, brief_text, &dir, h.code).0;
                if h.disputes
                    && let Some(back) = refused.get(&id.to_string())
                    && let Some((_, after)) = back.split_once("finding at `")
                    && let Some((at, _)) = after.split_once('`')
                {
                    let failed = back
                        .split_once("The guarding test `")
                        .and_then(|(_, r)| r.split_once('`'))
                        .map_or("", |(n, _)| n);
                    let said =
                        format!("The test `{failed}` asserts something the design leaves free.");
                    report_edit(host, &id, at, &said);
                    log.disputed.push(at.to_owned());
                    refused.remove(&id.to_string());
                }
            }

            let done = host.done_stating(&id, "as briefed", &rows);
            if rep_before < log.reported.len() || disp_before < log.disputed.len() {
                assert!(format!("{done:?}").contains("SetAside"), "{done:?}");
            } else if let Err(err) = done {
                let text = err.to_string();
                log.sent_back.push((layer, text.clone()));
                refused.insert(id.to_string(), text);
            } else if stop_after_role.is_some() && log.roles.last().copied() == stop_after_role {
                return log;
            }
        }
    }
    panic!("carry did not settle within 80 rounds");
}

fn default_plan(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/draft-plan.tsv"),
        concat!(
            "intent\tflip-behavior\tinterface\tplanned\trule:alpha.flips\t-\tflip inverts both booleans\n",
            "intent\tkeep-same\tinterface\tplanned\trule:alpha.keeps rule:alpha.sames\t-\tkeep and same return their input\n",
        ),
    );
}

fn approve_plan(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/plan-review.tsv"),
        "approve\tPlan covers core behaviors cleanly within budget.\n",
    );
}

fn write_strong_tests(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        "alpha/tests/alpha_behavior.rs",
        concat!(
            "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
            "#[test]\nfn checks_keep_same() { assert!(alpha::keep(true)); assert!(!alpha::keep(false)); assert!(alpha::same(true)); assert!(!alpha::same(false)); }\n",
        ),
    );
    write(
        dir,
        &format!("{at}/written.tsv"),
        concat!(
            "flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
            "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
        ),
    );
}

fn standard_review(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/wrong-1.diff"),
        &format!(
            "flip-behavior\tflip returns input unchanged\n{}",
            body_patch(dir, "alpha/src/lib.rs", "flip", "b")
        ),
    );
    write(
        dir,
        &format!("{at}/wrong-2.diff"),
        &format!(
            "keep-same\tkeep always returns true\n{}",
            body_patch(dir, "alpha/src/lib.rs", "keep", "true")
        ),
    );
    write(
        dir,
        &format!("{at}/permitted-1.diff"),
        &format!(
            "flip-behavior\tflip uses xor with true\n{}",
            body_patch(dir, "alpha/src/lib.rs", "flip", "b ^ true")
        ),
    );
}

fn standard_judge(brief: &str, dir: &Path) {
    let at = folder(brief);
    let disputed = brief.contains("filed a dispute finding");
    let mut out = String::new();
    for line in brief.lines() {
        if let Some(rest) = line.strip_prefix("- `real` test `") {
            let name = rest.split('`').next().unwrap();
            let call = if disputed { "test" } else { "code" };
            let _ = writeln!(out, "real\t{name}\t{call}\tjudged from design");
        } else if disputed
            && let Some(rest) = line.strip_prefix("- `")
            && let Some(test_ref) = rest.strip_suffix('`')
            && brief.contains(&format!("The test `{test_ref}` asserts"))
        {
            let _ = writeln!(out, "real\t{test_ref}\ttest\tover-specified test");
        } else if let Some(rest) = line.strip_prefix("- `counter` `") {
            let id = rest.split('`').next().unwrap();
            let call = if rest.contains("permitted patch") {
                "upheld"
            } else {
                "slip"
            };
            let _ = writeln!(out, "counter\t{id}\t{call}\tbreaks or allowed by design");
        }
    }
    write(dir, &format!("{at}/verdicts.tsv"), &out);
}

#[test]
fn crate_plan_to_settle_freezes_placed_snapshots_and_second_settle_does_zero_work() {
    let repo = fresh();
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let revise_once = |brief: &str, dir: &Path| {
        let at = folder(brief);
        if brief.contains("already used its one revision round") {
            write(
                dir,
                &format!("{at}/plan-review.tsv"),
                "approve\tRevised plan approved.\n",
            );
        } else {
            write(
                dir,
                &format!("{at}/plan-review.tsv"),
                "revise\tClarify boolean coverage.\n",
            );
        }
    };

    // First write has weak `checks_keep_same` (misses `keep(false)`), so `wrong-2.diff` survives,
    // judge rules `slip`, and rework strengthens it while `placed.tsv` keeps original snapshot!
    let write_weak_then_strong = |brief: &str, dir: &Path| {
        let at = folder(brief);
        let rework = brief.contains("Upheld review counterexamples");
        let keep_body = if rework {
            "assert!(alpha::keep(true)); assert!(!alpha::keep(false)); assert!(alpha::same(true)); assert!(!alpha::same(false));"
        } else {
            "assert!(alpha::keep(true)); assert!(alpha::same(true));"
        };
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            &format!(
                "#[test]\nfn checks_flip() {{ assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }}\n\
                 #[test]\nfn checks_keep_same() {{ {keep_body} }}\n"
            ),
        );
        let mut written = String::new();
        if !rework {
            written
                .push_str("flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n");
        }
        written.push_str(
            "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
        );
        write(dir, &format!("{at}/written.tsv"), &written);
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan_review: &revise_once,
            write: &write_weak_then_strong,
            ..Harness::default()
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    assert_eq!(
        log.roles,
        vec![
            "plan",
            "plan-review",
            "plan",
            "plan-review",
            "write",
            "review",
            "judge",
            "write",
            "review",
        ]
    );

    let plan_text = repo.read(PLAN_PATH);
    assert!(plan_text.contains("reviewed=true"), "{plan_text}");
    assert!(plan_text.contains("intent\tflip-behavior\taccepted"));
    assert!(plan_text.contains("intent\tkeep-same\taccepted"));

    let placed_text = repo.read(PLACED_PATH);
    assert!(placed_text.contains("checks_keep_same"), "{placed_text}");
    assert!(
        !placed_text.contains("!alpha::keep(false)"),
        "placed.tsv must keep original pre-rework source:\n{placed_text}"
    );
    assert!(repo.read(REVIEW_PATH).contains("# fair-review 1"));

    host.poke();
    let second = drive(&repo, &backend, &host, &Harness::default());
    assert!(second.roles.is_empty(), "{:?}", second.roles);
}

fn adopted_review(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/wrong-1.diff"),
        &format!(
            "incumbent-core\tflip returns input unchanged\n{}",
            body_patch(dir, "alpha/src/lib.rs", "flip", "b")
        ),
    );
    write(
        dir,
        &format!("{at}/wrong-2.diff"),
        &format!(
            "same-gap\tsame always returns true\n{}",
            body_patch(dir, "alpha/src/lib.rs", "same", "true")
        ),
    );
    write(
        dir,
        &format!("{at}/permitted-1.diff"),
        &format!(
            "incumbent-core\tflip uses xor with true\n{}",
            body_patch(dir, "alpha/src/lib.rs", "flip", "b ^ true")
        ),
    );
}

#[test]
fn adopted_crate_retains_existing_tests_and_guards_code_changes() {
    let repo = fresh();
    repo.write(
        "alpha/tests/incumbent.rs",
        "#[test]\nfn incumbent_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n\
         #[test]\nfn incumbent_keep() { assert!(alpha::keep(true)); assert!(!alpha::keep(false)); }\n",
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Add incumbent tests"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let adopted_plan = |brief: &str, dir: &Path| {
        assert!(brief.contains("test:incumbent:incumbent_flip"), "{brief}");
        assert!(brief.contains("test:incumbent:incumbent_keep"), "{brief}");
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/draft-plan.tsv"),
            concat!(
                "intent\tincumbent-core\tinterface\tretained\trule:alpha.flips rule:alpha.keeps\ttest:incumbent:incumbent_flip test:incumbent:incumbent_keep\tIncumbent tests cover flip and keep\n",
                "intent\tsame-gap\tinterface\tplanned\trule:alpha.sames\t-\tCover untested same function\n",
            ),
        );
    };
    let write_gap_only = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            "#[test]\nfn checks_same() { assert!(alpha::same(true)); assert!(!alpha::same(false)); }\n",
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "same-gap\tcrate\ttest:alpha_behavior\tchecks_same\talpha::same\n",
        );
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &adopted_plan,
            write: &write_gap_only,
            review: &adopted_review,
            ..Harness::default()
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    assert_eq!(log.roles, vec!["plan", "plan-review", "write", "review"]);
    let plan_text = repo.read(PLAN_PATH);
    assert!(plan_text.contains("intent\tincumbent-core\tretained"));
    assert!(plan_text.contains("intent\tsame-gap\taccepted"));

    let updated_design = DESIGN.replace(
        "rule sames must then ∀ b ∈ bool · same(b) = b",
        "rule sames must then ∀ b ∈ bool · same(same(b)) = b",
    );
    repo.write("design/alpha/alpha.fair", &updated_design);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Edit same rule"]);
    host.poke();

    let broken_flip = LIB.replace("    !b\n", "    b\n");
    let broke_once = std::cell::Cell::new(false);
    let code_fn = |path: &str| {
        if path != "alpha/src/lib.rs" {
            None
        } else if broke_once.replace(true) {
            Some(LIB.to_owned())
        } else {
            Some(broken_flip.clone())
        }
    };
    let guard_log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &adopted_plan,
            write: &write_gap_only,
            review: &adopted_review,
            code: &code_fn,
            ..Harness::default()
        },
    );
    assert!(
        guard_log
            .sent_back
            .iter()
            .any(|(layer, msg)| layer == "bodies" && msg.contains("incumbent_flip")),
        "retained incumbent test must guard bodies: {:?}",
        guard_log.sent_back
    );
}

fn inline_review(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/wrong-1.diff"),
        &format!(
            "secret-inline\tsecret returns b\n{}",
            body_patch(dir, "alpha/src/one.rs", "secret", "b")
        ),
    );
    write(
        dir,
        &format!("{at}/wrong-2.diff"),
        &format!(
            "secret-inline\tsecret returns true\n{}",
            body_patch(dir, "alpha/src/one.rs", "secret", "true")
        ),
    );
}

#[test]
fn inline_intent_wakes_wiring_in_same_change_and_unused_module_stays_unwired() {
    let design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                  pub fn flip(b: bool) → bool\n\
                  fn secret(b: bool) → bool\n\
                  rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                  rule secrets must then ∀ b ∈ bool · secret(b) ≠ b\n";
    let lib = "mod one;\nmod two;\npub fn flip(b: bool) -> bool { one::secret(b) }\n";
    let one = "pub(crate) fn secret(b: bool) -> bool {\n    !b\n}\n";
    let two = "pub(crate) fn unused(b: bool) -> bool {\n    b\n}\n";
    let rows = "\
flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
secret\talpha:src/one.rs\tsecret\tcarries\tworker\t\tfn\n\
flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
secrets\talpha:src/one.rs\tsecret\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";
    let repo = init_rust_adapter_manifest_repo(ROOT, design);
    repo.write("alpha/src/lib.rs", lib);
    repo.write("alpha/src/one.rs", one);
    repo.write("alpha/src/two.rs", two);
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Two-module crate"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let inline_plan = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/draft-plan.tsv"),
            concat!(
                "intent\tsecret-inline\tinline:alpha::one::secret\tplanned\trule:alpha.secrets\t-\tCheck private secret helper directly\n",
                "intent\tflip-pub\tinterface\tplanned\trule:alpha.flips\t-\tCheck public flip\n",
            ),
        );
    };
    let inline_write = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            "alpha/src/one/accepted_tests/secret_inline.rs",
            "#[test]\nfn checks_secret() { assert!(!super::super::secret(true)); assert!(super::super::secret(false)); }\n",
        );
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            concat!(
                "secret-inline\tinline\tlib\tone::accepted_tests::secret_inline::checks_secret\talpha::one::secret\n",
                "flip-pub\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
            ),
        );
    };
    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &inline_plan,
            write: &inline_write,
            review: &inline_review,
            ..Harness::default()
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    assert_eq!(log.roles, vec!["plan", "plan-review", "write", "review"]);
    let one_src = repo.read("alpha/src/one.rs");
    assert_eq!(one_src.matches("mod accepted_tests;").count(), 1);
    assert!(
        repo.read("alpha/src/one/accepted_tests.rs")
            .contains("mod secret_inline;")
    );
    assert!(!repo.read("alpha/src/two.rs").contains("accepted_tests"));
    assert!(common::text_of(repo.0.join("alpha/src/two/accepted_tests.rs")).is_none());

    host.poke();
    let second = drive(&repo, &backend, &host, &Harness::default());
    assert!(
        second.roles.is_empty(),
        "second settle did work: {:?}",
        second.roles
    );
}

#[test]
fn real_code_failure_ruled_code_parks_writer_and_clears_when_code_fixed() {
    let buggy_lib = LIB.replace("    !b\n", "    b\n");
    let repo = built_under(ROOT, DESIGN, &buggy_lib, ROWS);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &default_plan,
            plan_review: &approve_plan,
            write: &write_strong_tests,
            review: &standard_review,
            judge: &standard_judge,
            code: &|_| None,
            fix_lib: Some(("!b", LIB)),
            disputes: false,
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    assert!(!log.reported.is_empty(), "writer should report code break");
    assert!(!log.fixed.is_empty(), "code layer should fix buggy flip");
    assert!(repo.read("alpha/src/lib.rs").contains("!b"));
    assert!(
        repo.read(PLAN_PATH)
            .contains("intent\tflip-behavior\taccepted")
    );
}

fn write_overstrict(brief: &str, dir: &Path) {
    let at = folder(brief);
    let rework = brief.contains("Tests ruled at fault");
    let same_test = if rework {
        "assert!(alpha::same(true));"
    } else {
        "assert!(alpha::same(true)); assert!(!alpha::same(false));"
    };
    write(
        dir,
        "alpha/tests/alpha_behavior.rs",
        &format!(
            "#[test]\nfn checks_flip() {{ assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }}\n\
             #[test]\nfn checks_same() {{ {same_test} }}\n"
        ),
    );
    let mut written = String::new();
    if !rework {
        written.push_str("flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n");
    }
    written.push_str("truths-behavior\tcrate\ttest:alpha_behavior\tchecks_same\talpha::same\n");
    write(dir, &format!("{at}/written.tsv"), &written);
}

fn review_two(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/wrong-1.diff"),
        &format!(
            "flip-behavior\tflip returns b\n{}",
            body_patch(dir, "alpha/src/lib.rs", "flip", "b")
        ),
    );
    write(
        dir,
        &format!("{at}/wrong-2.diff"),
        &format!(
            "truths-behavior\tsame returns false\n{}",
            body_patch(dir, "alpha/src/lib.rs", "same", "false")
        ),
    );
}

#[test]
fn disputed_guarding_test_ruled_ahead_of_code_task_lets_valid_code_land() {
    let design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                  pub fn flip(b: bool) → bool\n\
                  pub fn same(b: bool) → bool\n\
                  rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                  rule truths must then ∀ b ∈ bool · b ⇒ same(b)\n";
    let two_lib = "//! Two boolean helpers.\n\n\
                   /// Inverts `b`.\npub fn flip(b: bool) -> bool {\n    !b\n}\n\n\
                   /// Returns `b`.\npub fn same(b: bool) -> bool {\n    b\n}\n";
    let rows = "\
flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
same\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
truths\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";
    let repo = built_under(ROOT, design, two_lib, rows);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let plan_two = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/draft-plan.tsv"),
            concat!(
                "intent\tflip-behavior\tinterface\tplanned\trule:alpha.flips\t-\tflip inverts bool\n",
                "intent\ttruths-behavior\tinterface\tplanned\trule:alpha.truths\t-\tsame(true) is true\n",
            ),
        );
    };

    let first = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_two,
            write: &write_overstrict,
            review: &review_two,
            ..Harness::default()
        },
    );
    assert!(first.sent_back.is_empty(), "{:?}", first.sent_back);

    repo.write(
        "design/alpha/alpha.fair",
        &format!("{design}pub fn keep(b: bool) → bool\n"),
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Add keep to trigger bodies"]);
    host.poke();

    let skel_lib =
        format!("{two_lib}\n/// Keeps `b`.\npub fn keep(b: bool) -> bool {{\n    todo!()\n}}\n");
    let permitted_lib = "//! Two boolean helpers.\n\n\
        /// Inverts `b`.\npub fn flip(b: bool) -> bool {\n    !b\n}\n\n\
        /// Returns `b`.\npub fn same(b: bool) -> bool {\n    b || true\n}\n\n\
        /// Keeps `b`.\npub fn keep(b: bool) -> bool {\n    b\n}\n";
    let second = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_two,
            write: &write_overstrict,
            review: &review_two,
            code: &|path| {
                if path.contains("/skeleton/") && path.ends_with("src/lib.rs") {
                    Some(skel_lib.clone())
                } else if path == "alpha/src/lib.rs" {
                    Some(permitted_lib.to_owned())
                } else {
                    None
                }
            },
            disputes: true,
            ..Harness::default()
        },
    );
    assert_eq!(
        second.disputed,
        vec![PLAN_PATH],
        "sent={:?}",
        second.sent_back
    );
    assert!(
        second.roles.contains(&"dispute-judge"),
        "{:?}",
        second.roles
    );
    let lib_now = repo.read("alpha/src/lib.rs");
    assert!(
        lib_now.contains("b || true\n}\n"),
        "lib={lib_now}\nsent={:?}\nroles={:?}",
        second.sent_back,
        second.roles
    );
    assert!(
        !repo
            .read("alpha/tests/alpha_behavior.rs")
            .contains("same(false)")
    );
}

#[test]
fn exhausted_send_backs_emits_unaccepted_finding() {
    let repo = fresh();
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    // Stubborn writer never checks `keep(false)`, even after rework (Wait: rework replay refuses
    // unless it fixes the old counterexample, so instead `wrong-2` passes after rework and round 2
    // review introduces a NEW surviving slip `wrong-3` on `same`!).
    let write_partial = |brief: &str, dir: &Path| {
        let at = folder(brief);
        let rework = brief.contains("Upheld review counterexamples");
        let keep_part = if rework {
            "assert!(alpha::keep(true)); assert!(!alpha::keep(false)); assert!(alpha::same(true));"
        } else {
            "assert!(alpha::keep(true)); assert!(alpha::same(true));"
        };
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            &format!(
                "#[test]\nfn checks_flip() {{ assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }}\n\
                 #[test]\nfn checks_keep_same() {{ {keep_part} }}\n"
            ),
        );
        let mut written = String::new();
        if !rework {
            written
                .push_str("flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n");
        }
        written.push_str(
            "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
        );
        write(dir, &format!("{at}/written.tsv"), &written);
    };
    let review_rounds = std::cell::Cell::new(0usize);
    let escalating_review = |brief: &str, dir: &Path| {
        let round = review_rounds.get();
        review_rounds.set(round + 1);
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/wrong-1.diff"),
            &format!(
                "flip-behavior\tflip returns b\n{}",
                body_patch(dir, "alpha/src/lib.rs", "flip", "b")
            ),
        );
        if round == 0 {
            write(
                dir,
                &format!("{at}/wrong-2.diff"),
                &format!(
                    "keep-same\tkeep returns true\n{}",
                    body_patch(dir, "alpha/src/lib.rs", "keep", "true")
                ),
            );
        } else {
            // Round 2 finds a new slip on `same(false)` after send-back budget is exhausted.
            write(
                dir,
                &format!("{at}/wrong-2.diff"),
                &format!(
                    "keep-same\tsame returns true\n{}",
                    body_patch(dir, "alpha/src/lib.rs", "same", "true")
                ),
            );
        }
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &default_plan,
            plan_review: &approve_plan,
            write: &write_partial,
            review: &escalating_review,
            judge: &standard_judge,
            code: &|_| None,
            fix_lib: None,
            disputes: false,
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    let wire = settle_wire(&host);
    assert!(wire.contains("verify.unaccepted"), "{wire}");
    // Second settle on Exhausted must do zero work and emit no extra zero-worker commit.
    let head_before = repo.git(&["rev-parse", "HEAD"]);
    host.poke();
    let second = drive(&repo, &backend, &host, &Harness::default());
    assert!(second.roles.is_empty(), "{:?}", second.roles);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head_before);
}

#[test]
fn accepted_tests_false_disables_layer_and_cost_statements_brief_counted_work() {
    let off_root = "# fair 1.0\ndeliver.verify spec { path = \"../verify\", accepted_tests = false, covers = { alpha } }\n";
    let repo = built_under(off_root, DESIGN, LIB, ROWS);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &default_plan,
            plan_review: &approve_plan,
            write: &write_strong_tests,
            review: &standard_review,
            judge: &standard_judge,
            code: &|_| None,
            fix_lib: None,
            disputes: false,
        },
    );
    assert!(log.roles.is_empty(), "{:?}", log.roles);
    assert!(common::text_of(repo.0.join(PLAN_PATH)).is_none());

    // A cost statement includes counted-work guidance in writer and reviewer briefs.
    let cost_design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                       use std.cost\n\
                       pub fn flip(b: bool) → bool\n\
                       pub fn keep(b: bool) → bool\n  via cost.budget\n\
                       pub fn same(b: bool) → bool\n\
                       rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                       rule keeps must then ∀ b ∈ bool · keep(b) = b\n\
                       rule sames must then ∀ b ∈ bool · same(b) = b\n";
    let cost_repo = built_under(ROOT, cost_design, LIB, ROWS);
    let cost_backend = FakeBackend::new();
    let cost_host = cost_repo.start(&cost_backend);
    cost_host.poke();
    let cost_log = drive(&cost_repo, &cost_backend, &cost_host, &Harness::default());
    assert!(
        cost_log
            .briefs
            .iter()
            .any(|(role, b)| *role == "write" && b.contains("Never time the code")),
        "writer brief should include cost guidance"
    );
    assert!(
        cost_log
            .briefs
            .iter()
            .any(|(role, b)| *role == "review" && b.contains("that times the code")),
        "reviewer brief should include cost guidance"
    );
}

#[test]
fn design_edit_stales_only_linked_intent_and_test_edit_wakes_review_with_placed_diff() {
    let repo = fresh();
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let first = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &default_plan,
            plan_review: &approve_plan,
            write: &write_strong_tests,
            review: &standard_review,
            judge: &standard_judge,
            code: &|_| None,
            fix_lib: None,
            disputes: false,
        },
    );
    assert!(first.sent_back.is_empty(), "{:?}", first.sent_back);

    // 1. Direct edit to a test file wakes Review with a `placed.tsv` diff!
    let edited_test = repo.read("alpha/tests/alpha_behavior.rs").replace(
        "assert!(!alpha::flip(true));",
        "assert!(alpha::flip(true) == false);",
    );
    repo.write("alpha/tests/alpha_behavior.rs", &edited_test);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Edit placed test directly"]);
    host.poke();

    let after_test_edit = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &default_plan,
            plan_review: &approve_plan,
            write: &write_strong_tests,
            review: &standard_review,
            judge: &standard_judge,
            code: &|_| None,
            fix_lib: None,
            disputes: false,
        },
    );
    assert_eq!(after_test_edit.roles, vec!["review"]);
    let review_brief = &after_test_edit.briefs[0].1;
    assert!(
        review_brief.contains("Tests changed since initial placement (`placed.tsv` diffs)"),
        "{review_brief}"
    );
    assert!(
        review_brief.contains("assert!(alpha::flip(true) == false);"),
        "{review_brief}"
    );

    // 2. Design edit to `keeps` stales ONLY `keep-same`, preserving `flip-behavior` as `accepted`!
    let edited_design = DESIGN.replace(
        "rule keeps must then ∀ b ∈ bool · keep(b) = b",
        "rule keeps must then ∀ b ∈ bool · keep(keep(b)) = b",
    );
    repo.write("design/alpha/alpha.fair", &edited_design);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Change keeps rule"]);
    host.poke();

    let updated_lib = LIB.replace(
        "/// Returns `b`.\npub fn keep(b: bool) -> bool {\n    b\n}",
        "/// Returns `b`.\npub fn keep(b: bool) -> bool {\n    !!b\n}",
    );
    let after_design_edit = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            write: &|brief, dir| {
                // Only `keep-same` should be assigned; `flip-behavior` stayed `accepted`!
                assert!(!brief.contains("- `flip-behavior`"), "{brief}");
                assert!(brief.contains("- `keep-same`"), "{brief}");
                let at = folder(brief);
                write(
                    dir,
                    &format!("{at}/written.tsv"),
                    "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
                );
            },
            code: &|path| (path == "alpha/src/lib.rs").then(|| updated_lib.clone()),
            ..Harness::default()
        },
    );
    assert!(
        after_design_edit.sent_back.is_empty(),
        "{:?}",
        after_design_edit.sent_back
    );
    let plan_brief = &after_design_edit.briefs[0].1;
    assert!(
        plan_brief.contains("Stale intents: keep-same"),
        "{plan_brief}"
    );
}

#[test]
fn retained_src_incumbent_false_reject_supersedes_cleanly_without_deadlock() {
    let design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                  pub fn flip(b: bool) → bool\n\
                  pub fn same(b: bool) → bool\n\
                  rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                  rule truths must then ∀ b ∈ bool · b ⇒ same(b)\n";
    let lib_with_src_test = "//! Two boolean helpers.\n\n\
        /// Inverts `b`.\npub fn flip(b: bool) -> bool {\n    !b\n}\n\n\
        /// Returns `b`.\npub fn same(b: bool) -> bool {\n    b\n}\n\n\
        #[cfg(test)]\nmod tests {\n    #[test]\n    fn over_pinned_same() {\n        assert!(super::same(true));\n        assert!(!super::same(false));\n    }\n}\n";
    let rows = "\
flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
same\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
truths\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";
    let repo = built_under(ROOT, design, lib_with_src_test, rows);
    repo.write(
        "alpha/tests/incumbent.rs",
        "#[test]\nfn incumbent_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Add incumbent src and tests"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let plan_src_retained = |brief: &str, dir: &Path| {
        assert!(brief.contains("lib:tests::over_pinned_same"), "{brief}");
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/draft-plan.tsv"),
            concat!(
                "intent\tincumbent-flip\tinterface\tretained\trule:alpha.flips\ttest:incumbent:incumbent_flip\tIncumbent flip check\n",
                "intent\tincumbent-truths\tinterface\tretained\trule:alpha.truths\tlib:tests::over_pinned_same\tIncumbent src test for truths\n",
            ),
        );
    };
    let review_with_permitted = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/wrong-1.diff"),
            &format!(
                "incumbent-flip\tflip returns b\n{}",
                body_patch(dir, "alpha/src/lib.rs", "flip", "b")
            ),
        );
        write(
            dir,
            &format!("{at}/wrong-2.diff"),
            &format!(
                "incumbent-truths\tsame returns false\n{}",
                body_patch(dir, "alpha/src/lib.rs", "same", "false")
            ),
        );
        write(
            dir,
            &format!("{at}/permitted-1.diff"),
            &format!(
                "*\tsame returns true for all bools\n{}",
                body_patch(dir, "alpha/src/lib.rs", "same", "b || true")
            ),
        );
    };
    let supersede_src_test = |brief: &str, dir: &Path| {
        assert!(brief.contains("lib:tests::over_pinned_same"), "{brief}");
        assert!(brief.contains("- `incumbent-truths`"), "{brief}");
        let at = folder(brief);
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            "#[test]\nfn checks_truths() { assert!(alpha::same(true)); }\n",
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "incumbent-truths\tcrate\ttest:alpha_behavior\tchecks_truths\talpha::same\n",
        );
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_src_retained,
            write: &supersede_src_test,
            review: &review_with_permitted,
            ..Harness::default()
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    assert_eq!(
        log.roles,
        vec!["plan", "plan-review", "review", "judge", "write", "review"]
    );
    let plan_text = repo.read(PLAN_PATH);
    assert!(!plan_text.contains("over_pinned_same"), "{plan_text}");
    assert!(plan_text.contains("checks_truths"), "{plan_text}");
    assert!(plan_text.contains("incumbent_flip"), "{plan_text}");
}

fn write_prebody_then_inline(brief: &str, dir: &Path) {
    let at = folder(brief);
    if brief.contains("Pre-body blind interface placement") {
        assert!(brief.contains("- `flip-pub`"), "{brief}");
        assert!(!brief.contains("- `secret-inline`"), "{brief}");
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "flip-pub\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
        );
    } else {
        assert!(brief.contains("Blind inline placement"), "{brief}");
        assert!(brief.contains("- `secret-inline`"), "{brief}");
        assert!(!brief.contains("- `flip-pub`"), "{brief}");
        assert!(
            brief.contains("todo!()"),
            "inline writer must see stubbed code:\n{brief}"
        );
        write(
            dir,
            "alpha/src/one/accepted_tests/secret_inline.rs",
            "#[test]\nfn checks_secret() { assert!(!super::super::secret(true)); assert!(super::super::secret(false)); }\n",
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "secret-inline\tinline\tlib\tone::accepted_tests::secret_inline::checks_secret\talpha::one::secret\n",
        );
    }
}

fn plan_both_prebody(brief: &str, dir: &Path) {
    assert!(brief.contains("compiling skeleton stubs"), "{brief}");
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/draft-plan.tsv"),
        concat!(
            "intent\tflip-pub\tinterface\tplanned\trule:alpha.flips\t-\tCheck public flip\n",
            "intent\tsecret-inline\tinline:alpha::one::secret\tplanned\trule:alpha.secrets\t-\tCheck private secret helper\n",
        ),
    );
}

#[test]
fn fresh_skeleton_places_blind_interface_tests_before_bodies_then_inline_and_review() {
    let design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                  pub fn flip(b: bool) → bool\n\
                  fn secret(b: bool) → bool\n\
                  rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                  rule secrets must then ∀ b ∈ bool · secret(b) ≠ b\n";
    let stub_lib =
        "// fair-skeleton-stub\nmod one;\npub fn flip(b: bool) -> bool { let _ = b; todo!() }\n";
    let stub_one =
        "// fair-skeleton-stub\npub(crate) fn secret(b: bool) -> bool { let _ = b; todo!() }\n";
    let rows = "\
flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
secret\talpha:src/one.rs\tsecret\tcarries\tworker\t\tfn\n\
flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
secrets\talpha:src/one.rs\tsecret\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";
    let repo = init_rust_adapter_manifest_repo(ROOT, design);
    repo.write("alpha/src/lib.rs", stub_lib);
    repo.write("alpha/src/one.rs", stub_one);
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Seed compiling skeleton stubs"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let tries = std::cell::Cell::new(0usize);
    let code_fn = |path: &str| {
        if path.contains("/skeleton/") && path.ends_with("src/lib.rs") {
            Some(stub_lib.to_owned())
        } else if path.contains("/skeleton/") && path.ends_with("src/one.rs") {
            Some(stub_one.to_owned())
        } else if path == "alpha/src/lib.rs" {
            let n = tries.get() + 1;
            tries.set(n);
            if n == 1 {
                Some("mod one;\npub fn flip(b: bool) -> bool {\n    b\n}\n".to_owned())
            } else {
                Some("mod one;\npub fn flip(b: bool) -> bool {\n    one::secret(b)\n}\n".to_owned())
            }
        } else if path == "alpha/src/one.rs" {
            Some("pub(crate) fn secret(b: bool) -> bool {\n    !b\n}\n".to_owned())
        } else {
            None
        }
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_both_prebody,
            write: &write_prebody_then_inline,
            review: &inline_review,
            code: &code_fn,
            ..Harness::default()
        },
    );
    // Pre-body plan -> plan-review -> write MUST happen BEFORE the first `bodies` turn!
    let first_bodies = log
        .timeline
        .iter()
        .position(|e| e == "bodies")
        .expect("bodies ran");
    let prebody_write = log
        .timeline
        .iter()
        .position(|e| e == "accepted:write")
        .expect("pre-body write ran");
    assert!(
        prebody_write < first_bodies,
        "pre-body interface tests must be placed before bodies: {:?}",
        log.timeline
    );
    // First `bodies` submission broke the placed interface test and was sent back!
    assert!(
        log.sent_back
            .iter()
            .any(|(layer, msg)| layer == "bodies" && msg.contains("checks_flip")),
        "placed interface test must guard bodies: {:?}",
        log.sent_back
    );
    assert_eq!(
        log.roles,
        vec!["plan", "plan-review", "write", "write", "review"]
    );
    assert!(
        repo.read("alpha/src/one.rs")
            .contains("mod accepted_tests;")
    );
    assert!(repo.read(PLACED_PATH).contains("checks_flip"));
    assert!(repo.read(PLACED_PATH).contains("checks_secret"));

    host.poke();
    let second = drive(&repo, &backend, &host, &Harness::default());
    assert!(
        second.roles.is_empty(),
        "second settle did work: {:?}",
        second.roles
    );
}

#[test]
fn pre_body_dispute_on_skeleton_placed_test_rewrites_and_lets_valid_bodies_land() {
    let design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                  pub fn flip(b: bool) → bool\n\
                  pub fn same(b: bool) → bool\n\
                  rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                  rule truths must then ∀ b ∈ bool · b ⇒ same(b)\n";
    let stub_lib = "// fair-skeleton-stub\n\
                    pub fn flip(b: bool) -> bool { let _ = b; todo!() }\n\
                    pub fn same(b: bool) -> bool { let _ = b; todo!() }\n";
    let rows = "\
flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
same\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
truths\talpha:src/lib.rs\tsame\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";
    let repo = built_under(ROOT, design, stub_lib, rows);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let plan_two = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/draft-plan.tsv"),
            concat!(
                "intent\tflip-behavior\tinterface\tplanned\trule:alpha.flips\t-\tflip inverts bool\n",
                "intent\ttruths-behavior\tinterface\tplanned\trule:alpha.truths\t-\tsame(true) is true\n",
            ),
        );
    };
    let valid_lib = "//! Two boolean helpers.\n\n\
                     /// Inverts `b`.\npub fn flip(b: bool) -> bool {\n    !b\n}\n\n\
                     /// Returns `true`.\npub fn same(b: bool) -> bool {\n    b || true\n}\n";
    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_two,
            write: &write_overstrict,
            review: &review_two,
            code: &|path| {
                if path.contains("/skeleton/") && path.ends_with("src/lib.rs") {
                    Some(stub_lib.to_owned())
                } else if path == "alpha/src/lib.rs" {
                    Some(valid_lib.to_owned())
                } else {
                    None
                }
            },
            disputes: true,
            ..Harness::default()
        },
    );
    assert_eq!(log.disputed, vec![PLAN_PATH], "sent={:?}", log.sent_back);
    assert!(log.roles.contains(&"dispute-judge"), "{:?}", log.roles);
    assert!(repo.read("alpha/src/lib.rs").contains("b || true\n}\n"));
    assert!(
        !repo
            .read("alpha/tests/alpha_behavior.rs")
            .contains("same(false)")
    );
    assert!(
        repo.read(PLAN_PATH)
            .contains("intent\ttruths-behavior\taccepted")
    );
}

fn cold_start_plan(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/draft-plan.tsv"),
        concat!(
            "intent\tflip-behavior\tinterface\tplanned\trule:alpha.flips\t-\tflip inverts bool\n",
            "intent\tkeep-behavior\tinterface\tplanned\trule:alpha.keeps\t-\tkeep returns input\n",
        ),
    );
}

fn cold_start_write(brief: &str, dir: &Path) {
    assert!(
        brief.contains("Pre-body blind interface placement"),
        "{brief}"
    );
    let at = folder(brief);
    write(
        dir,
        "alpha/tests/alpha_behavior.rs",
        "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n\
         #[test]\nfn checks_keep() { assert!(alpha::keep(true)); assert!(!alpha::keep(false)); }\n",
    );
    write(
        dir,
        &format!("{at}/written.tsv"),
        concat!(
            "flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
            "keep-behavior\tcrate\ttest:alpha_behavior\tchecks_keep\talpha::keep\n",
        ),
    );
}

fn cold_start_review(brief: &str, dir: &Path) {
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/wrong-1.diff"),
        &format!(
            "flip-behavior\tflip returns b\n{}",
            body_patch(dir, "alpha/src/lib.rs", "flip", "b")
        ),
    );
    write(
        dir,
        &format!("{at}/wrong-2.diff"),
        &format!(
            "keep-behavior\tkeep returns true\n{}",
            body_patch(dir, "alpha/src/lib.rs", "keep", "true")
        ),
    );
}

#[test]
fn cold_start_rebuild_places_blind_tests_after_skeleton_and_before_bodies() {
    let design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                  pub fn flip(b: bool) → bool\n\
                  pub fn keep(b: bool) → bool\n\
                  rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n\
                  rule keeps must then ∀ b ∈ bool · keep(b) = b\n";
    let alpha_toml = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let files = [
        (".cargo/config.toml", "[net]\noffline = true\n"),
        ("design/alpha/alpha.fair", design),
        ("alpha/Cargo.toml", alpha_toml),
    ];
    // Cold start: ZERO files under `alpha/src/` and ZERO rows in the design's `meta/ties.tsv`!
    let repo = Repo::init("cold_start_prebody", ROOT, &files);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let stub_lib = "// fair-skeleton-stub\n\
                    pub fn flip(b: bool) -> bool { let _ = b; todo!() }\n\
                    pub fn keep(b: bool) -> bool { let _ = b; todo!() }\n";
    let good_lib = "//! Boolean helpers.\n\n\
                    /// Inverts `b`.\npub fn flip(b: bool) -> bool {\n    !b\n}\n\n\
                    /// Returns `b`.\npub fn keep(b: bool) -> bool {\n    b\n}\n";
    let buggy_lib = good_lib.replace("    !b\n", "    b\n");
    let bodies_tries = std::cell::Cell::new(0usize);
    let code_fn = |path: &str| {
        if path.contains("/skeleton/") && path.ends_with("src/lib.rs") {
            Some(stub_lib.to_owned())
        } else if path == "alpha/src/lib.rs" {
            let n = bodies_tries.get() + 1;
            bodies_tries.set(n);
            Some(if n == 1 {
                buggy_lib.clone()
            } else {
                good_lib.to_owned()
            })
        } else {
            None
        }
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &cold_start_plan,
            write: &cold_start_write,
            review: &cold_start_review,
            code: &code_fn,
            ..Harness::default()
        },
    );
    let last_skel = log
        .timeline
        .iter()
        .rposition(|e| e == "skeleton")
        .expect("skeleton ran");
    let prebody_write = log
        .timeline
        .iter()
        .position(|e| e == "accepted:write")
        .expect("pre-body write ran");
    let first_bodies = log
        .timeline
        .iter()
        .position(|e| e == "bodies")
        .expect("bodies ran");
    let first_review = log
        .timeline
        .iter()
        .position(|e| e == "accepted:review")
        .expect("post-body review ran");
    assert!(
        last_skel < prebody_write && prebody_write < first_bodies && first_bodies < first_review,
        "expected skeleton < prebody write < bodies < review, got timeline: {:?}",
        log.timeline
    );
    assert!(
        log.sent_back
            .iter()
            .any(|(l, m)| l == "bodies" && m.contains("checks_flip")),
        "pre-body placed test must guard bodies on cold start: {:?}",
        log.sent_back
    );
    assert!(
        repo.read(PLAN_PATH)
            .contains("intent\tflip-behavior\taccepted")
    );
    assert!(repo.read(PLACED_PATH).contains("checks_flip"));
}

fn review_with_crate_wide_slip(brief: &str, dir: &Path) {
    assert!(brief.contains("Mechanical review evidence:"), "{brief}");
    let at = folder(brief);
    write(
        dir,
        &format!("{at}/wrong-1.diff"),
        &format!(
            "flip-behavior\tflip returns b\n{}",
            body_patch(dir, "alpha/src/lib.rs", "flip", "b")
        ),
    );
    write(
        dir,
        &format!("{at}/wrong-2.diff"),
        &format!(
            "*\tkeep returns true\n{}",
            body_patch(dir, "alpha/src/lib.rs", "keep", "true")
        ),
    );
}

#[test]
fn post_body_crate_wide_slip_triggers_single_bounded_plan_revision_and_mechanical_evidence() {
    let repo = built_under(ROOT, DESIGN, LIB, ROWS);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let plan_rev = |brief: &str, dir: &Path| {
        let at = folder(brief);
        if brief.contains("Post-body review found crate-wide blind spot(s)") {
            default_plan(brief, dir);
        } else {
            write(
                dir,
                &format!("{at}/draft-plan.tsv"),
                "intent\tflip-behavior\tinterface\tplanned\trule:alpha.flips\t-\tflip inverts both booleans\n",
            );
        }
    };
    let write_rev = |brief: &str, dir: &Path| {
        let at = folder(brief);
        if brief.contains("`keep-same`") {
            write(
                dir,
                "alpha/tests/alpha_behavior.rs",
                concat!(
                    "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
                    "#[test]\nfn checks_keep_same() { assert!(alpha::keep(true)); assert!(!alpha::keep(false)); assert!(alpha::same(true)); assert!(!alpha::same(false)); }\n",
                ),
            );
            write(
                dir,
                &format!("{at}/written.tsv"),
                "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
            );
        } else {
            write(
                dir,
                "alpha/tests/alpha_behavior.rs",
                "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
            );
            write(
                dir,
                &format!("{at}/written.tsv"),
                "flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
            );
        }
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_rev,
            write: &write_rev,
            review: &review_with_crate_wide_slip,
            ..Harness::default()
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    assert_eq!(
        log.roles,
        vec![
            "plan",
            "plan-review",
            "write",
            "review",
            "judge",
            "plan",
            "plan-review",
            "write",
            "review",
        ]
    );
    let plan_text = repo.read(PLAN_PATH);
    assert!(plan_text.contains("revision=1"), "{plan_text}");
    assert!(
        plan_text.contains("intent\tflip-behavior\taccepted"),
        "{plan_text}"
    );
    assert!(
        plan_text.contains("intent\tkeep-same\taccepted"),
        "{plan_text}"
    );
    // Second settle does zero work and emits no extra carry commit.
    let head_before = repo.git(&["rev-parse", "HEAD"]);
    host.poke();
    let second = drive(&repo, &backend, &host, &Harness::default());
    assert!(second.roles.is_empty(), "{:?}", second.roles);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head_before);
}

#[test]
fn mid_pipeline_restart_resumes_from_saved_plan_without_repeating_accepted_turns() {
    let repo = built_under(ROOT, DESIGN, LIB, ROWS);
    {
        let backend1 = FakeBackend::new();
        let host1 = repo.start(&backend1);
        host1.poke();
        let partial = drive_until(&repo, &backend1, &host1, &Harness::default(), Some("write"));
        assert_eq!(partial.roles, vec!["plan", "plan-review", "write"]);
        assert!(partial.sent_back.is_empty(), "{:?}", partial.sent_back);
    }

    // Restart on a brand-new host: must pick up at Review without repeating Plan/PlanReview/Write.
    let backend2 = FakeBackend::new();
    let host2 = repo.start(&backend2);
    host2.poke();
    let resumed = drive(&repo, &backend2, &host2, &Harness::default());
    assert!(resumed.sent_back.is_empty(), "{:?}", resumed.sent_back);
    assert_eq!(resumed.roles, vec!["review"]);
    assert!(
        repo.read(PLAN_PATH)
            .contains("intent\tflip-behavior\taccepted")
    );
}

#[test]
fn pre_body_dead_code_deny_stub_with_unused_helper_places_blind_tests_and_lands() {
    let design = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                  pub fn flip(b: bool) → bool\n\
                  rule flips must then ∀ b ∈ bool · flip(b) ≠ b\n";
    let stub_lib = "// fair-skeleton-stub\n\
                    #![deny(dead_code)]\n\
                    struct WireHelper { raw: bool }\n\
                    pub fn flip(b: bool) -> bool { let _ = b; todo!() }\n";
    let real_lib = "//! Boolean helper.\n\n\
                    #![deny(dead_code)]\n\
                    struct WireHelper { raw: bool }\n\
                    fn run_wire(w: WireHelper) -> bool { !w.raw }\n\
                    /// Inverts `b`.\n\
                    pub fn flip(b: bool) -> bool { run_wire(WireHelper { raw: b }) }\n";
    let rows = "flip\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
                flips\talpha:src/lib.rs\tflip\tcarries\tworker\t\tfn\n\
                helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
                helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";
    let repo = built_under(ROOT, design, stub_lib, rows);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let plan_one = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/draft-plan.tsv"),
            "intent\tflip-behavior\tinterface\tplanned\trule:alpha.flips\t-\tflip inverts bool\n",
        );
    };
    let write_one = |brief: &str, dir: &Path| {
        let at = folder(brief);
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
        );
    };
    let review_one = |brief: &str, dir: &Path| {
        let at = folder(brief);
        // Skipping `run_wire` triggers `dead_code` on `WireHelper` and `run_wire`; capped-lint
        // review patching must still build and catch the bug.
        write(
            dir,
            &format!("{at}/wrong-1.diff"),
            &format!(
                "flip-behavior\tflip skips wire helper\n{}",
                body_patch(dir, "alpha/src/lib.rs", "flip", "b")
            ),
        );
        write(
            dir,
            &format!("{at}/wrong-2.diff"),
            &format!(
                "flip-behavior\tflip always true\n{}",
                body_patch(dir, "alpha/src/lib.rs", "flip", "true")
            ),
        );
    };
    let code_fn = |path: &str| {
        if path.contains("/skeleton/") && path.ends_with("src/lib.rs") {
            Some(stub_lib.to_owned())
        } else if path == "alpha/src/lib.rs" {
            Some(real_lib.to_owned())
        } else {
            None
        }
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_one,
            write: &write_one,
            review: &review_one,
            code: &code_fn,
            ..Harness::default()
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    assert!(
        repo.read(PLAN_PATH)
            .contains("intent\tflip-behavior\taccepted")
    );
}

fn write_weak_revision_then_strong_rework(brief: &str, dir: &Path) {
    let at = folder(brief);
    if brief.contains("Upheld review counterexamples") {
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            concat!(
                "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
                "#[test]\nfn checks_keep_same() { assert!(alpha::keep(true)); assert!(!alpha::keep(false)); assert!(alpha::same(true)); assert!(!alpha::same(false)); }\n",
            ),
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            concat!(
                "flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
                "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
            ),
        );
    } else if brief.contains("`keep-same`") {
        // Weak revision-1 test: checks only `keep(true)` so carried `*` slip (`keep -> true`) still survives!
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            concat!(
                "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
                "#[test]\nfn checks_keep_same() { assert!(alpha::keep(true)); assert!(alpha::same(true)); }\n",
            ),
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
        );
    } else {
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
        );
    }
}

#[test]
fn plan_revision_replays_carried_star_slip_and_blocks_settle_if_still_uncaught() {
    let repo = built_under(ROOT, DESIGN, LIB, ROWS);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let plan_rev = |brief: &str, dir: &Path| {
        let at = folder(brief);
        if brief.contains("Post-body review found crate-wide blind spot(s)") {
            default_plan(brief, dir);
        } else {
            write(
                dir,
                &format!("{at}/draft-plan.tsv"),
                "intent\tflip-behavior\tinterface\tplanned\trule:alpha.flips\t-\tflip inverts both booleans\n",
            );
        }
    };
    let review_rounds = std::cell::Cell::new(0usize);
    let review_different_patches = |brief: &str, dir: &Path| {
        let round = review_rounds.get();
        review_rounds.set(round + 1);
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/wrong-1.diff"),
            &format!(
                "flip-behavior\tflip returns b\n{}",
                body_patch(dir, "alpha/src/lib.rs", "flip", "b")
            ),
        );
        if round == 0 {
            write(
                dir,
                &format!("{at}/wrong-2.diff"),
                &format!(
                    "*\tkeep returns true\n{}",
                    body_patch(dir, "alpha/src/lib.rs", "keep", "true")
                ),
            );
        } else {
            // Reviewer on round 1+ writes a DIFFERENT caught patch (testing `same -> false`),
            // NOT repeating `keep -> true` — the carried slip replay must still block settling!
            write(
                dir,
                &format!("{at}/wrong-2.diff"),
                &format!(
                    "keep-same\tsame returns false\n{}",
                    body_patch(dir, "alpha/src/lib.rs", "same", "false")
                ),
            );
        }
    };

    let log = drive(
        &repo,
        &backend,
        &host,
        &Harness {
            plan: &plan_rev,
            write: &write_weak_revision_then_strong_rework,
            review: &review_different_patches,
            ..Harness::default()
        },
    );
    assert!(log.sent_back.is_empty(), "{:?}", log.sent_back);
    // Round 1 review catches the surviving carried `*` slip and routes to rework Write (NOT Plan!),
    // then round 2 review settles cleanly.
    assert_eq!(
        log.roles,
        vec![
            "plan",
            "plan-review",
            "write",
            "review",
            "judge",
            "plan",
            "plan-review",
            "write",
            "review",
            "write",
            "review",
        ]
    );
    assert!(repo.read(PLAN_PATH).contains("revision=1"));
    assert!(repo.read(PLAN_PATH).contains("intent\tkeep-same\taccepted"));
}

fn write_weak_then_reworked_keep(brief: &str, dir: &Path) {
    let at = folder(brief);
    if brief.contains("Upheld review counterexamples") {
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            concat!(
                "//! Behavior tests.\n",
                "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
                "#[test]\nfn checks_keep_same() { assert!(alpha::keep(true)); assert!(!alpha::keep(false)); assert!(alpha::same(true)); assert!(!alpha::same(false)); }\n",
            ),
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
        );
    } else {
        write(
            dir,
            "alpha/tests/alpha_behavior.rs",
            concat!(
                "//! Behavior tests.\n",
                "#[test]\nfn checks_flip() { assert!(!alpha::flip(true)); assert!(alpha::flip(false)); }\n",
                "#[test]\nfn checks_keep_same() { assert!(alpha::keep(true)); assert!(alpha::same(true)); assert!(!alpha::same(false)); }\n",
            ),
        );
        write(
            dir,
            &format!("{at}/written.tsv"),
            concat!(
                "flip-behavior\tcrate\ttest:alpha_behavior\tchecks_flip\talpha::flip\n",
                "keep-same\tcrate\ttest:alpha_behavior\tchecks_keep_same\talpha::keep alpha::same\n",
            ),
        );
    }
}

fn body_patch_u3(dir: &Path, path: &str, function: &str, body: &str) -> String {
    let text = common::text_of(dir.join(path)).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let head = format!("fn {function}(");
    let at = lines
        .iter()
        .position(|line| line.trim_start_matches("pub ").starts_with(&head))
        .unwrap()
        + 1;
    let start = at.saturating_sub(3);
    let end = (at + 4).min(lines.len());
    let mut diff = format!(
        "--- a/{path}\n+++ b/{path}\n@@ -{},{} +{},{} @@\n",
        start + 1,
        end - start,
        start + 1,
        end - start,
    );
    for (idx, line) in lines.iter().enumerate().take(end).skip(start) {
        if idx == at {
            let _ = writeln!(diff, "-{line}");
            let _ = writeln!(diff, "+    {body}");
        } else {
            let _ = writeln!(diff, " {line}");
        }
    }
    diff
}

fn drive_comments_after_judge(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    h: &Harness<'_>,
    commented_lib: &str,
) -> (RunLog, bool) {
    let mut log = RunLog::default();
    let mut comments_landed = false;
    let refused: BTreeMap<String, String> = BTreeMap::new();
    for _ in 0..80 {
        host.arc().drained();
        let busy: Vec<_> = host
            .status(calls::Status {})
            .crew
            .into_iter()
            .filter(|w| w.task.is_some())
            .map(|w| w.session)
            .collect();
        if busy.is_empty() {
            return (log, comments_landed);
        }
        let saw_judge = log.roles.contains(&"judge");
        let has_comments = busy
            .iter()
            .any(|id| layer_of(host, id).as_deref() == Some("comments"));
        for id in busy {
            let layer = layer_of(host, &id).unwrap_or_default();
            if (layer == "comments" && !saw_judge)
                || (layer == "accepted_tests" && saw_judge && has_comments)
            {
                continue;
            }
            let (_, launch, _) = backend
                .launched()
                .into_iter()
                .find(|(i, _, _)| *i == id)
                .unwrap();
            let dir = backend.worktree(&repo.0, launch.name());
            let brief = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
            let brief_text = brief.as_str();
            let mut rows = String::new();
            if layer == "accepted_tests" {
                handle_accepted(host, &id, &brief_text, &dir, &refused, h, &mut log);
            } else {
                log.timeline.push(layer.clone());
                if layer == "comments" && !brief_text.contains("Review the comments in Rust crate")
                {
                    write(&dir, "alpha/src/lib.rs", commented_lib);
                    comments_landed = true;
                }
                rows = answer(&layer, &brief_text, &dir, h.code).0;
            }
            if let Err(err) = host.done_stating(&id, "as briefed", &rows) {
                log.sent_back.push((layer, err.to_string()));
            }
        }
    }
    panic!("carry did not settle within 80 rounds");
}

#[test]
fn rework_skips_stale_unapplied_counter_patch_after_src_drift_and_re_reviews() {
    let alpha_toml = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let files = [
        (".cargo/config.toml", "[net]\noffline = true\n"),
        ("design/alpha/alpha.fair", DESIGN),
        ("alpha/Cargo.toml", alpha_toml),
    ];
    let repo = Repo::init("rework_stale_unapplied", ROOT, &files);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let stub_lib = "// fair-skeleton-stub\n\
                    pub fn flip(b: bool) -> bool { let _ = b; todo!() }\n\
                    pub fn keep(b: bool) -> bool { let _ = b; todo!() }\n\
                    pub fn same(b: bool) -> bool { let _ = b; todo!() }\n";
    let plain_lib = "pub fn flip(b: bool) -> bool {\n    !b\n}\n\n\
                     pub fn keep(b: bool) -> bool {\n    b\n}\n\n\
                     pub fn same(b: bool) -> bool {\n    b\n}\n";
    let commented_lib = "//! Three boolean helpers.\n\n\
                         /// Inverts `b`.\npub fn flip(b: bool) -> bool {\n    !b\n}\n\n\
                         /// Returns the input boolean.\npub fn keep(b: bool) -> bool {\n    b\n}\n\n\
                         /// Returns `b`.\npub fn same(b: bool) -> bool {\n    b\n}\n";
    let code_fn = |path: &str| {
        if path.contains("/skeleton/") && path.ends_with("src/lib.rs") {
            Some(stub_lib.to_owned())
        } else if path == "alpha/src/lib.rs" {
            Some(plain_lib.to_owned())
        } else {
            None
        }
    };
    let review_rounds = std::cell::Cell::new(0usize);
    let review_fn = |brief: &str, dir: &Path| {
        let round = review_rounds.get();
        review_rounds.set(round + 1);
        if round > 0 {
            let src = common::text_of(dir.join("alpha/src/lib.rs")).unwrap_or_default();
            assert!(
                src.contains("/// Returns the input boolean."),
                "fresh review must see concurrent comments edits:\n{src}"
            );
        }
        let at = folder(brief);
        write(
            dir,
            &format!("{at}/wrong-1.diff"),
            &format!(
                "flip-behavior\tflip returns b\n{}",
                body_patch(dir, "alpha/src/lib.rs", "flip", "b")
            ),
        );
        // Round 0 emits a 3-line-context diff anchored to uncommented `keep`; round 1 verifies
        // the reworked test on the commented `alpha/src/lib.rs`.
        let diff = if round == 0 {
            body_patch_u3(dir, "alpha/src/lib.rs", "keep", "true")
        } else {
            body_patch(dir, "alpha/src/lib.rs", "keep", "true")
        };
        write(
            dir,
            &format!("{at}/wrong-2.diff"),
            &format!("keep-same\tkeep returns true\n{diff}"),
        );
    };
    let h = Harness {
        write: &write_weak_then_reworked_keep,
        review: &review_fn,
        code: &code_fn,
        ..Harness::default()
    };

    // Hold `comments` open until `judge` upholds `wrong-2`, then let `comments` land doc lines
    // above `keep` BEFORE rework `write` submits so `replay_upheld` hits `PatchOutcome::Unapplied`.
    let (log, comments_landed) =
        drive_comments_after_judge(&repo, &backend, &host, &h, commented_lib);
    assert!(
        comments_landed,
        "comments must land before rework: {:?}",
        log.timeline
    );
    assert!(
        log.sent_back.is_empty(),
        "stale unapplied patch must not deadlock rework: {:?}",
        log.sent_back
    );
    assert_eq!(
        log.roles,
        vec![
            "plan",
            "plan-review",
            "write",
            "review",
            "judge",
            "write",
            "review",
        ]
    );
    assert!(repo.read(PLAN_PATH).contains("intent\tkeep-same\taccepted"));
    assert!(
        repo.read("alpha/src/lib.rs")
            .contains("/// Returns the input boolean.")
    );
}
