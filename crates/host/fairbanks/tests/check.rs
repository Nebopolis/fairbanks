//! `check design` as a person runs it: on the example projects the
//! repository ships, with `design fmt --check` on them, on a design of more
//! findings than an agent's excerpt keeps, whole and with `--cut`, and on a
//! repository whose design ties into a submodule.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use fair_base::{CheckEnd, Plainly};
use fair_carry::Target;
use fair_form::Whole;
use fair_os::{By, Disk, End, Exit, Processes, Run, Runner as _, Scratch, WholeFile as _};

/// The longest a run of the binary over an example takes.
const BOUND: Duration = Duration::from_secs(120);

fn example(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(path)
}

/// Copies `from` recursively into `to`, skipping nothing.
fn copy_tree(from: &Path, to: &Path) {
    for path in Disk::files_under(from, |_| false).unwrap() {
        let rel = path.strip_prefix(from).unwrap();
        let dest = to.join(rel);
        Disk::make_dir(dest.parent().unwrap()).unwrap();
        let text = Disk::read::<Whole>(&path)
            .unwrap()
            .present()
            .unwrap()
            .unwrap();
        dest.write_whole(&text).unwrap();
    }
}

/// The todo example passes `check design` with zero errors and zero warnings,
/// its committed trace has no mismatch with its lifecycle model, which says what it left unchecked, and its probe holds.
#[test]
fn every_example_checks_cleanly_in_canonical_form() {
    let todo = example("examples/todo");
    let (verdict, printed) = checked(&todo);
    let is_finding = |line: &str| line.starts_with("error[") || line.starts_with("warning[");
    assert!(!printed.lines().any(is_finding), "{printed}");
    assert!(verdict.passed(), "{printed}");
    let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    run.args(["check", "-C"]).arg(&todo);
    run.arg("--traces")
        .arg(todo.join("verify/traces/todo.jsonl"));
    run.args(["--probes", "design"]);
    let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
    let (out, err) = (ran.printed().out(), ran.printed().err());
    let printed = out.to_string();
    assert!(
        ran.succeeded()
            && printed.contains("not checked at 9 steps: the trace leaves out `title`")
            && printed.contains("[verified] cargo_version"),
        "{out}{err}"
    );
}

/// What `check -C DIR design` exits with and prints of a copy of `dir` outside this repository, and what `design fmt --check` prints of its canonical form.
fn checked(dir: &Path) -> (CheckEnd, String) {
    let scratch = Scratch::new().unwrap();
    copy_tree(dir, scratch.path());
    let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    run.args(["check", "-C"]).arg(scratch.path()).arg("design");
    let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
    let out = ran.printed().out().to_string();
    let err = ran.printed().err().to_string();
    let verdict = ran.by().verdict();
    assert!(
        verdict.no_verdict().is_none() && !out.is_empty(),
        "check -C {} design gave no verdict or empty output ({}): {err}{out}",
        scratch.path().display(),
        ran.by()
    );

    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"])
        .arg(dir.join("design"))
        .arg("--check");
    let ran = Processes.wait(Run::new(fmt, BOUND)).unwrap();
    assert!(
        ran.succeeded(),
        "design fmt {} --check: {}{}",
        dir.display(),
        ran.printed().err(),
        ran.printed().out()
    );
    (verdict, out)
}

/// Runs the binary with `args`, to its end.
fn binary(args: &[&str], dir: &Path) -> End {
    let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    run.args(["check", "-C"]).arg(dir).args(args);
    Processes.wait(Run::new(run, BOUND)).unwrap()
}

/// What a run printed on its standard output, whole.
fn out_of(end: &End) -> String {
    end.printed().out().read::<Whole>().unwrap().unwrap().0
}

/// Runs git in `dir`.
fn git(dir: &Path, args: &[&str]) {
    let mut run = Command::new("git");
    run.arg("-C").arg(dir).args(args);
    for (key, value) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
        run.env(format!("GIT_AUTHOR_{key}"), value);
        run.env(format!("GIT_COMMITTER_{key}"), value);
    }
    let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
    assert!(ran.succeeded(), "git {args:?}: {}", ran.printed().err());
}

/// Writes `text` at `path` under `dir`.
fn write(dir: &Path, path: &str, text: &str) {
    let at = dir.join(path);
    Disk::make_dir(at.parent().unwrap()).unwrap();
    at.write_whole(&Whole(text.to_owned())).unwrap();
}

/// A project whose ties table has 300 rows that do not read, each a finding.
fn many_findings() -> Scratch {
    let scratch = Scratch::new().unwrap();
    write(scratch.path(), "design/project.fair", "# fair 1.0\n");
    let rows: String = (1..=300).fold(String::from("# fair-ties 1\n"), |mut rows, n| {
        let _ = writeln!(rows, "row {n} does not read");
        rows
    });
    write(scratch.path(), "design/meta/ties.tsv", &rows);
    scratch
}

#[test]
fn a_person_reads_every_finding_in_text_and_in_json() {
    let scratch = many_findings();
    for args in [&["design"][..], &["--json", "design"]] {
        let ran = binary(args, scratch.path());
        let out = out_of(&ran);
        assert!(ran.by().verdict().failed(), "{out}");
        assert!(out.len() > 16 * 1024 && !out.contains("bytes left out"));
        for n in 2..=301 {
            assert!(out.contains(&format!("meta/ties.tsv:{n}:")), "{args:?} {n}");
        }
    }
}

#[test]
fn cut_prints_the_head_and_tail_of_the_findings_with_what_it_left_out() {
    let scratch = many_findings();
    let whole = out_of(&binary(&["design"], scratch.path()));
    let ran = binary(&["--cut", "design"], scratch.path());
    let cut = out_of(&ran);
    assert!(ran.by().verdict().failed(), "{cut}");
    assert!(
        cut.len() < 9 * 1024 && cut.contains("bytes left out]"),
        "{cut}"
    );
    // The first finding, under the verdict's line, and the last line, which counts them.
    assert_eq!(cut.lines().nth(1), whole.lines().nth(1));
    assert_eq!(cut.lines().last(), whole.lines().last());
}

#[test]
fn ties_into_a_submodule_resolve_as_the_repositorys_own_and_one_not_here_is_a_finding() {
    let scratch = Scratch::new().unwrap();
    let (sub, top) = (scratch.path().join("sub"), scratch.path().join("top"));
    write(&sub, "Cargo.toml", "[package]\nname = \"sub\"\n");
    write(&sub, "src/lib.rs", "pub const MAX_ITEMS: i64 = 100;\n");
    git(&sub, &["init", "--quiet", "-b", "main"]);
    git(&sub, &["add", "--all"]);
    git(&sub, &["commit", "--quiet", "-m", "Start"]);
    Disk::make_dir(&top).unwrap();
    git(&top, &["init", "--quiet", "-b", "main"]);
    let from = sub.display().to_string();
    let add = ["-c", "protocol.file.allow=always", "submodule", "add"];
    git(&top, &[&add[..], &["--quiet", &from, "repos/sub"]].concat());
    let via = "via deliver.code { path = \"../repos/sub\", ties_only = true }";
    let design =
        format!("# fair 1.0\n{via}\nconst max_items: int = 100\nconst max_gone: int = 1\n");
    write(&top, "design/project.fair", &design);
    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"]).arg(top.join("design"));
    assert!(Processes.wait(Run::new(fmt, BOUND)).unwrap().succeeded());
    let ids = Disk::read::<Whole>(&top.join("design/meta/ids.tsv"));
    let ids = ids.unwrap().present().unwrap().unwrap().0;
    let id = |kind: &str, name: &str| {
        let mut rows = ids
            .lines()
            .filter(|row| !row.starts_with('#'))
            .map(|row| row.split('\t').collect::<Vec<_>>());
        let row = rows.find(|row| row[1] == kind && row[4] == name);
        row.unwrap()[0].to_owned()
    };
    let file = format!("{}:src/lib.rs", id("via", ""));
    let rows = format!(
        "# fair-ties 1\n{}\t{file}\tMAX_ITEMS\tcarries\n{}\t{file}\tMAX_GONE\tcarries\n",
        id("const", "max_items"),
        id("const", "max_gone")
    );
    write(&top, "design/meta/ties.tsv", &rows);
    git(&top, &["add", "--all"]);
    git(&top, &["commit", "--quiet", "-m", "Start"]);
    let ran = binary(&["design"], &top);
    let out = out_of(&ran);
    let gone: Vec<&str> = (out.lines())
        .filter(|line| line.starts_with("error[ties."))
        .collect();
    assert!(ran.by().verdict().failed(), "{out}");
    assert!(
        matches!(gone.as_slice(), [line] if line.contains("no item `MAX_GONE`")),
        "{out}"
    );
    assert!(!out.contains("code.submodule"), "{out}");
    // A crate the layers would write in the submodule is an error that names it.
    let carried = design.replace(", ties_only = true", "");
    write(&top, "design/project.fair", &carried);
    let out = out_of(&binary(&["design"], &top));
    assert!(
        (out.lines()).any(|line| line.starts_with("error[code.submodule]")
            && line.contains("the crate at `repos/sub/` lies in the git submodule `repos/sub/`")),
        "{out}"
    );
    write(&top, "design/project.fair", &design);
    git(
        &top,
        &["submodule", "deinit", "--quiet", "--force", "repos/sub"],
    );
    Disk::remove_dir(&top.join(".git/modules/repos/sub")).unwrap();
    let ran = binary(&["design"], &top);
    let out = out_of(&ran);
    assert!(ran.by().verdict().failed(), "{out}");
    assert!(
        out.contains("the submodule `repos/sub/` is not here"),
        "{out}"
    );
}

/// Work on a branch may delete and change what the design at the default branch exports.
#[test]
fn a_design_check_compares_with_no_other_version_of_the_design() {
    let dir = Scratch::new().unwrap();
    let export = "# fair\npub fn kept(n: int) → int = n\npub fn gone(n: int) → int = n\n";
    write(dir.path(), "design/project.fair", "# fair 1.0\n");
    write(dir.path(), "design/a/a.fair", export);
    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"]).arg(dir.path().join("design"));
    assert!(Processes.wait(Run::new(fmt, BOUND)).unwrap().succeeded());
    git(dir.path(), &["init", "--quiet", "-b", "main"]);
    git(dir.path(), &["add", "--all"]);
    git(dir.path(), &["commit", "--quiet", "-m", "Start"]);
    git(dir.path(), &["checkout", "--quiet", "-b", "topic"]);
    let narrowed = "# fair\npub fn kept(n: (int where self > 0)) → int = n\n";
    write(dir.path(), "design/a/a.fair", narrowed);
    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"]).arg(dir.path().join("design"));
    assert!(Processes.wait(Run::new(fmt, BOUND)).unwrap().succeeded());

    let ran = binary(&["design"], dir.path());
    let out = out_of(&ran);
    assert!(ran.by().verdict().passed(), "{out}");
    assert!(!out.contains("interface"), "{out}");
}

/// The check of a design of 20 files is kept in the user's cache folder, and the next one, over a changed design too, finds what a check from nothing does. That of 19 files is not kept.
#[test]
fn the_check_of_a_large_design_is_kept_and_the_next_finds_the_same() {
    let design = |files: usize| {
        let dir = Scratch::new().unwrap();
        for n in 0..files {
            let text = format!("# fair\nrule r_{n} must then ∀ a ∈ int · a + {n} ≥ a\n");
            write(dir.path(), &format!("design/f{n}/f{n}.fair"), &text);
        }
        write(dir.path(), "design/project.fair", "# fair 1.0\n");
        dir
    };
    let found = |dir: &Scratch, cache: &Scratch| {
        let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        run.args(["check", "design"]).current_dir(dir.path());
        run.env("XDG_CACHE_HOME", cache.path());
        let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
        (ran.by().verdict(), out_of(&ran))
    };
    let kept = |cache: &Scratch| {
        let checks = cache.path().join("fairbanks/checks");
        Disk::files_under(&checks, |_| false).is_ok_and(|files| !files.is_empty())
    };

    let cache = Scratch::new().unwrap();
    let small = design(18);
    found(&small, &cache);
    assert!(!kept(&cache));

    let large = design(19);
    let first = found(&large, &cache);
    assert!(kept(&cache), "{first:?}");
    assert_eq!(found(&large, &cache), first);
    let broken = "# fair\nrule r_3 must then ∀ a ∈ int · a > 3\n";
    write(large.path(), "design/f3/f3.fair", broken);
    let after = found(&large, &cache);
    assert!(after.1.contains("r_3"), "{after:?}");
    assert_eq!(after, found(&large, &Scratch::new().unwrap()));
}

#[test]
fn check_design_runs_in_a_tooled_worktree_before_start() {
    let dir = Scratch::new().unwrap();
    write(dir.path(), "src/lib.rs", "pub fn ok() -> i64 { 1 }\n");
    git(dir.path(), &["init", "--quiet", "-b", "main"]);
    git(dir.path(), &["add", "--all"]);
    git(dir.path(), &["commit", "--quiet", "-m", "Start"]);

    // Place an uncommitted tooled design in the checkout before any `start`.
    write(dir.path(), "design/project.fair", "# fair 1.0\n");
    write(
        dir.path(),
        "design/meta/settings.toml",
        "mode = \"tooled\"\n",
    );

    let ran = binary(&["design"], dir.path());
    let out = out_of(&ran);
    assert!(ran.by().verdict().passed(), "{out}");
}

/// A project below a repository's top is checked on its own design, and a check that finds no design gives no verdict.
#[test]
fn a_project_below_the_top_is_checked_on_its_own_design() {
    let top = Scratch::new().unwrap();
    let nested = top.path().join("lib");
    write(&nested, "src/lib.rs", "");
    write(
        &nested,
        "design/x.fair",
        "# fair 1.0\nfn f → int = 1\nrule r_false must then f = 2\n",
    );
    git(top.path(), &["init", "--quiet", "-b", "main"]);
    git(top.path(), &["add", "--all"]);
    git(top.path(), &["commit", "--quiet", "-m", "Start"]);

    for dir in [nested.clone(), nested.join("src"), nested.join("design")] {
        let ran = binary(&["design"], &dir);
        let out = out_of(&ran);
        assert!(ran.by().verdict().failed(), "{}: {out}", dir.display());
        assert!(out.contains("error[steps.breaks]"), "{out}");
    }
    for (args, dir, said) in [
        (["design"], top.path(), "no design in "),
        (["test"], nested.as_path(), "is a project below the top of "),
    ] {
        let ran = binary(&args, dir);
        let err = ran.printed().err().to_string();
        assert!(!ran.succeeded(), "{err}");
        assert!(err.contains(said), "{err}");
    }
}

/// The list holds the design check, the declared ones and those of each package, and `check` runs each by its name.
#[test]
fn checks_lists_what_check_runs_by_name() {
    let top = Scratch::new().unwrap();
    let list = |dir: &Path| {
        let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        run.args(["checks", "-C"]).arg(dir);
        Processes.wait(Run::new(run, BOUND)).unwrap()
    };
    assert!(!list(top.path()).succeeded(), "no repository, no list");
    let write = |path, text| write(top.path(), path, text);
    write(
        "design/project.fair",
        "# fair 1.0\ndeliver.check held { program = \"true\", args = [] }\n",
    );
    write(
        "design/app/app.fair",
        "# fair\nvia deliver.code { path = \"../crates/app\" }\nconst most: int = 3\n",
    );
    write(
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write(
        "crates/app/src/lib.rs",
        "//! Leads [nowhere].\npub const MOST: i64 = 3;\n",
    );
    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"]).arg(top.path().join("design"));
    assert!(Processes.wait(Run::new(fmt, BOUND)).unwrap().succeeded());
    git(top.path(), &["init", "--quiet", "-b", "main"]);
    git(top.path(), &["add", "--all"]);
    git(top.path(), &["commit", "--quiet", "-m", "Start"]);

    let listed = list(top.path());
    let out = out_of(&listed);
    assert!(listed.succeeded(), "{out}");
    let names: Vec<&str> = (out.lines())
        .map(|line| line.split('\t').next().unwrap())
        .collect();
    let [design, held, docs, doctest] = names[..] else {
        panic!("{out}");
    };
    assert_eq!([design, held], ["design", "held"]);
    assert!(docs.starts_with("cargo_doc_"), "{out}");
    assert!(doctest.starts_with("cargo_doctest_"), "{out}");
    assert!(out.contains("held\ttrue\n"), "{out}");
    assert!(binary(&[held], top.path()).succeeded());
    let ran = binary(&[docs], top.path());
    assert!(ran.by().verdict().failed(), "{}", out_of(&ran));
    assert!(out_of(&ran).contains("nowhere"), "{}", out_of(&ran));
}

#[test]
fn a_scoped_check_fails_where_the_ids_table_does_not_read() {
    let dir = Scratch::new().unwrap();
    write(dir.path(), "design/project.fair", "# fair 1.0\n");
    write(dir.path(), "design/a/a.fair", "# fair\nconst x: int = 1\n");
    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"]).arg(dir.path().join("design"));
    assert!(Processes.wait(Run::new(fmt, BOUND)).unwrap().succeeded());
    assert!(binary(&["design", "a"], dir.path()).succeeded());

    let ids = dir.path().join("design/meta/ids.tsv");
    let table = Disk::read::<Whole>(&ids).unwrap().present().unwrap();
    let (_, rows) = table.as_ref().unwrap().0.split_once('\n').unwrap();
    write(dir.path(), "design/meta/ids.tsv", rows);
    for scope in [".", "a"] {
        let ran = binary(&["design", scope], dir.path());
        let out = out_of(&ran);
        assert!(ran.by().verdict().failed(), "{scope}: {out}");
        assert_eq!(out.matches("meta/ids.tsv:1").count(), 1, "{scope}: {out}");
    }
}

#[test]
fn a_scoped_check_fails_where_a_file_of_another_folder_does_not_read() {
    let dir = Scratch::new().unwrap();
    write(dir.path(), "design/project.fair", "# fair 1.0\n");
    write(dir.path(), "design/a/a.fair", "# fair\nconst x: int = 1\n");
    write(dir.path(), "design/b/b.fair", "# fair\nconst y: int = 1\n");
    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"]).arg(dir.path().join("design"));
    assert!(Processes.wait(Run::new(fmt, BOUND)).unwrap().succeeded());

    write(dir.path(), "design/b/b.fair", "# fair\nfn (\n");
    for scope in [".", "a"] {
        let ran = binary(&["design", scope], dir.path());
        let out = out_of(&ran);
        assert!(ran.by().verdict().failed(), "{scope}: {out}");
        assert_eq!(out.matches("b/b.fair:").count(), 1, "{scope}: {out}");
    }
    // A finding of another folder whose files all read stays that folder's.
    write(dir.path(), "design/b/b.fair", "# fair\nconst y: int = no\n");
    assert!(binary(&["design", "b"], dir.path()).by().verdict().failed());
    assert!(binary(&["design", "a"], dir.path()).succeeded());
}

static DECIDED: AtomicUsize = AtomicUsize::new(0);

fn counted(count: usize, one: &(dyn Fn(usize) + Sync)) {
    DECIDED.fetch_add(count, Ordering::Relaxed);
    (0..count).for_each(one);
}

#[test]
fn a_check_of_one_place_finds_what_the_whole_one_does_there_and_decides_no_goal_elsewhere() {
    let dir = Scratch::new().unwrap();
    write(
        dir.path(),
        "design/project.fair",
        "# fair 1.0\ndeliver.page guide { path = \"../guide.md\", about = \"A guide.\", covers = { app } }\n",
    );
    write(
        dir.path(),
        "design/app/app.fair",
        "# fair\nvia deliver.code { path = \"../crates/app\" }\nconst most: int = ? ∈ 1 .. 9\n\
         fn double(n: int) → int = n + n\n  rule r_double must then result = n + n\n\
         rule r_more must then ∀ n ∈ int · double(n) > n\nrule r_most must then most > 3\n",
    );
    write(
        dir.path(),
        "design/app/below/below.fair",
        "# fair\nconst low: int = 0\nrule r_low must then low > 0\n",
    );
    write(
        dir.path(),
        "design/lone/lone.fair",
        "# fair\nfn triple(n: int) → int = n + n + n\nrule r_few must then ∀ n ∈ int · triple(n) = n + n + n\nrule r_few_double must then ∀ n ∈ int · triple(n) + triple(n) = n + n + n + n + n + n\n",
    );
    write(
        dir.path(),
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write(
        dir.path(),
        "crates/app/src/lib.rs",
        "pub fn double(n: i64) -> i64 { n + n }\n",
    );
    let mut fmt = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.args(["design", "fmt"]).arg(dir.path().join("design"));
    assert!(Processes.wait(Run::new(fmt, BOUND)).unwrap().succeeded());

    let targets: [Box<dyn Target>; 4] = [
        Box::new(fair_target_code::Code),
        Box::new(fair_target_docs::Docs),
        Box::new(fair_target_design::Design),
        Box::new(fair_target_verify::Verify),
    ];
    let jobs = fair_host::Jobs::new(Arc::new(fair_agent::Fake::new()), &targets).unwrap();
    let jobs = jobs.deciding_by(counted);
    let asked = |scope: &str, asking: fair_run::Asking| {
        let call = fair_run::CheckCall::read("design", vec![scope.to_owned()]).unwrap();
        DECIDED.store(0, Ordering::Relaxed);
        let result = jobs.check(dir.path(), call, asking, &mut |_| {}).unwrap();
        let printed = Plainly(&result.excerpt()).to_string();
        let said: BTreeSet<String> = (printed.lines())
            .filter(|line| line.contains(".fair:") && !line.starts_with("scope "))
            .map(str::to_owned)
            .collect();
        (said, DECIDED.load(Ordering::Relaxed))
    };
    let checked = |scope: &str| asked(scope, fair_run::Asking::EVERY);
    // First a folder alone, then the checkout of a repository.
    for in_checkout in [false, true] {
        if in_checkout {
            git(dir.path(), &["init", "--quiet", "-b", "main"]);
            git(dir.path(), &["add", "--all"]);
            git(dir.path(), &["commit", "--quiet", "-m", "Start"]);
        }
        let (whole, every) = checked(".");
        for (scope, file) in [
            ("app", " app/"),
            ("app.below", " app/below/"),
            ("lone", " lone/"),
        ] {
            let (said, some) = checked(scope);
            let there: BTreeSet<String> = (whole.iter())
                .filter(|line| line.contains(file))
                .cloned()
                .collect();
            assert_eq!(said, there, "{scope}");
            assert!(some < every, "{scope}: {some} of {every} goals");
        }
        for (scope, found) in [("app.r_more", "steps."), ("app.below.r_low", "steps.")] {
            let (said, some) = checked(scope);
            assert!(said.iter().any(|line| line.contains(found)), "{said:?}");
            assert!(said.is_subset(&whole), "{scope}: {said:?} of {whole:?}");
            assert!(some < every, "{scope}: {some} of {every} goals");
        }
        let (mut found, mut goals) = (BTreeSet::new(), 0);
        for part in ["1/3", "2/3", "3/3"] {
            let part = Some(part.parse().unwrap());
            let (said, some) = asked(
                ".",
                fair_run::Asking {
                    part,
                    ..fair_run::Asking::EVERY
                },
            );
            found.extend(said);
            goals += some;
        }
        assert_eq!((found, goals), (whole, every));
    }
}

#[test]
fn plugin_protocol_mismatch_refuses_to_run() {
    let dir = Scratch::new().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    cmd.current_dir(dir.path())
        .env("FAIRBANKS_PLUGIN_PROTOCOL", "3")
        .arg("version");
    let ran = Processes.wait(Run::new(cmd, BOUND)).unwrap();
    assert!(!ran.succeeded());
    let err = ran.printed().err().to_string();
    assert!(
        err.contains(&format!(
            "protocol version 3 does not match expected version {}",
            fair_protocol::PROTOCOL_VERSION
        )),
        "{err}"
    );

    let mut check = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    check
        .current_dir(dir.path())
        .env("FAIRBANKS_PLUGIN_PROTOCOL", "3")
        .args(["check", "design"]);
    let ran = Processes.wait(Run::new(check, BOUND)).unwrap();
    assert_eq!(*ran.by(), By::Exit(Exit::Code(2)));
}

/// Every number that comes right after `mark` in the repository's `file`.
fn numbers_after(file: &str, mark: &str) -> BTreeSet<u32> {
    let text = Disk::read::<Whole>(&example(file)).unwrap();
    let text = text.present().unwrap().unwrap().0.replace("\": ", "\":");
    text.split(mark)
        .skip(1)
        .filter_map(|rest| {
            rest.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .collect()
}

#[test]
fn the_pages_and_the_plugin_speak_the_protocol_of_the_binary() {
    let spoken = BTreeSet::from([fair_protocol::PROTOCOL_VERSION]);
    let refused = numbers_after("docs/api.md", "\"found\":");
    assert!(refused.is_disjoint(&spoken), "{refused:?}");
    let shown = numbers_after("docs/api.md", "\"protocol\":");
    assert_eq!(&shown - &refused, spoken);
    for (file, mark) in [
        ("docs/api.md", "The protocol version is "),
        ("docs/api.md", "\"expected\":"),
        ("docs/integration.md", "\"protocol\":"),
        ("plugin/bin/fairbanks", "FAIRBANKS_PLUGIN_PROTOCOL="),
    ] {
        assert_eq!(numbers_after(file, mark), spoken, "{file}: {mark}");
    }
}
