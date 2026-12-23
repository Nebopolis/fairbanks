//! World observations through the CLI and the host's settle programs.

#![expect(clippy::unwrap_used, reason = "fixture failures stop the test")]

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

fn put(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    Disk::make_dir(file.parent().unwrap()).unwrap();
    file.write_whole(&Whole(text.to_owned())).unwrap();
}

fn cli(root: &Path, args: &[&str]) -> (bool, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    cmd.current_dir(root).arg("design").args(args);
    let end = Processes
        .wait(Run::new(cmd, Duration::from_secs(60)))
        .unwrap();
    (
        end.succeeded(),
        format!("{}{}", end.printed().out(), end.printed().err()),
    )
}

fn project() -> Scratch {
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    put(
        root,
        "design/project.fair",
        r#"# fair 1.0
deliver.verify alpha_checks { path = "../checks/a", covers = { alpha } }
deliver.verify beta_checks { path = "../checks/b", covers = { beta }, ephemeral = true }
"#,
    );
    for name in ["alpha", "beta"] {
        put(
            root,
            &format!("design/{name}/{name}.fair"),
            "# fair
use std.observed { observed, outside }
pub component tool
  via outside
pub fn ready → bool
  via observed { of = tool }
",
        );
    }
    let (ok, log) = cli(root, &["fmt", "design"]);
    assert!(ok, "{log}");
    put(root, "checks/a/probes/alpha.toml", ALPHA);
    put(root, "checks/a/probes/misplaced.toml", BETA);
    put(root, "verify/probes/default.toml", BETA);
    scratch
}

const ALPHA: &str = r#"name = "alpha_check"
node = "alpha.ready"
metric = "answer"
command = "echo"
args = ["yes"]
expect_equals = "yes"
"#;
const BETA: &str = r#"name = "beta_check"
node = "beta.tool"
rule = "beta.ready"
metric = "answer"
command = "echo"
args = ["present"]
expect_equals = "present"
"#;

fn through_both(run: impl Fn(&Path) -> (bool, String)) {
    let scratch = project();
    let root = scratch.path();
    let (ok, log) = run(root);
    assert!(
        !ok && log.contains("checks/b/probes") && log.contains("beta.ready"),
        "{log}"
    );
    assert!(log.contains("alpha_check") && log.contains("yes"), "{log}");

    let path = "checks/b/probes/nested/beta.toml";
    put(
        root,
        path,
        &format!(
            "{}allow_unavailable = true\n",
            BETA.replace("echo", "./absent")
        ),
    );
    let (ok, log) = run(root);
    assert!(
        !ok && log.contains("unavailable") && log.contains("beta.ready"),
        "{log}"
    );

    put(root, path, BETA);
    let (ok, log) = run(root);
    assert!(
        ok && log.contains("beta_check") && log.contains("present"),
        "{log}"
    );

    put(root, path, &BETA.replace("[\"present\"]", "[\"gone\"]"));
    let (ok, log) = run(root);
    assert!(
        !ok && log.contains("contradict") && log.contains("gone"),
        "{log}"
    );
}

#[test]
fn cli_requires_each_scopes_own_observation() {
    through_both(|root| cli(root, &["verify", "design", "--probes"]));
}

#[test]
fn settle_requires_each_scopes_own_observation() {
    let jobs = fair_host::Jobs::new(
        Arc::new(fair_agent::Fake::new()),
        &[Box::new(fair_target_verify::Verify)],
    )
    .unwrap();
    through_both(|root| {
        let (ran, found) = jobs.run_adapters(root, None).unwrap();
        let log = found
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        (
            !found.iter().any(|f| f.severity().fails()),
            format!("ran {ran:?}\n{log}"),
        )
    });
}

#[test]
fn explicit_directory_replaces_the_declared_directories() {
    let scratch = project();
    let root = scratch.path();
    put(root, "manual/a.toml", ALPHA);
    put(root, "manual/b.toml", BETA);
    let (ok, log) = cli(
        root,
        &[
            "verify",
            "design",
            "--probes-dir",
            "manual",
            "--require-coverage",
            "--write-probes",
        ],
    );
    assert!(
        ok && log.contains("2/2") && log.contains("carried back 2 probe rows"),
        "{log}"
    );
}
