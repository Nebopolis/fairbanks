//! What the commands that read a design say of a folder that holds none, and
//! of an argument that matches nothing in the design they read.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

/// The longest a run of the binary takes.
const BOUND: Duration = Duration::from_secs(120);

const DESIGN: &str = "\
# fair 1.0
via deliver.code { path = \"..\" }
enum st = idle | busy
enum ev = go
record item { state: st }
var it: item
machine m over it.state on ev initial idle terminal busy otherwise refuse
  idle on go → busy
";

/// The words each op of `design` takes after its folder. An op with none is not here.
const WORDS: &[(&str, &[&str])] = &[
    ("add", &["m", "x"]),
    ("blind", &["copy"]),
    ("code_ties", &["src/lib.rs"]),
    ("compare", &["export", "m"]),
    ("confirm", &["m"]),
    ("diff", &["."]),
    ("explain", &["m"]),
    ("export", &["m"]),
    ("facts", &["m"]),
    ("grants", &["m"]),
    ("interface", &["."]),
    ("merge_files", &["a.fair", "b.fair"]),
    ("merge_sections", &["a", "b"]),
    ("move", &["m", "a.fair"]),
    ("refs", &["m"]),
    ("rename", &["m", "n"]),
    ("render", &["m", "--view", "design"]),
    ("render_interface", &["."]),
    ("resolve", &["m", "1"]),
    ("review", &["m", "--base", "."]),
    ("set", &["m", "1"]),
    ("settle", &["m", "fresh"]),
    ("show", &["m"]),
    ("split_at", &["a", "m", "b"]),
    ("split_file", &["a", "a.fair"]),
    ("tie", &["m", "src/lib.rs"]),
    ("ties", &["m"]),
    ("trace", &["m"]),
    ("unexport", &["m"]),
    ("untie", &["m", "src/lib.rs"]),
    ("view", &["m", "-"]),
];

fn write(at: &Path, text: &str) {
    Disk::make_dir(at.parent().unwrap()).unwrap();
    at.write_whole(&Whole(text.to_owned())).unwrap();
}

/// Whether `fairbanks ARGS` run in `dir` exited 0, and all it printed.
fn run(args: &[&str], dir: &Path) -> (bool, String) {
    let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    run.args(args).current_dir(dir);
    let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
    let said = format!("{}{}", ran.printed().out(), ran.printed().err());
    (ran.succeeded(), said)
}

/// The project `real`, the folder `empty` and no folder `gone`.
fn folders() -> Scratch {
    let scratch = Scratch::new().unwrap();
    write(&scratch.path().join("real/design/project.fair"), DESIGN);
    write(&scratch.path().join("real/src/lib.rs"), "pub fn f() {}\n");
    write(
        &scratch.path().join("real/Cargo.toml"),
        "[package]\nname = \"real\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write(&scratch.path().join("empty/design/README.md"), "");
    scratch
}

/// What `design --help` prints.
fn help() -> String {
    run(&["design", "--help"], Path::new(".")).1
}

/// A call of each op of `design` that `help` lists and that reads a design, with `@` for its folder.
fn calls(help: &str) -> Vec<Vec<&str>> {
    let ops = (help.lines())
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|op| !matches!(*op, "reference" | "help"));
    let calls: Vec<Vec<&str>> = ops
        .map(|op| {
            let words = WORDS.iter().find(|(name, _)| *name == op);
            let words = words.map_or(&[][..], |(_, words)| words);
            [&["design", op, "@"], words].concat()
        })
        .collect();
    assert!(calls.len() > WORDS.len(), "{help}");
    calls
}

#[test]
fn a_command_that_leaves_a_file_out_names_it_and_does_not_pass() {
    let scratch = folders();
    let design = scratch.path().join("real/design");
    assert!(run(&["design", "fmt", "real/design"], scratch.path()).0);
    write(&design.join("broken.fair"), "# fair\nfn (\n");
    // A write of rows does all it is asked, whatever else does not read.
    let writes_rows = ["confirm", "tie", "untie"];
    let help = help();
    let reads = calls(&help).into_iter();
    for call in reads.filter(|call| !writes_rows.contains(&call[1])) {
        let args: Vec<&str> = (call.iter())
            .map(|word| if *word == "@" { "design" } else { word })
            .collect();
        let (passed, printed) = run(&args, &scratch.path().join("real"));
        assert!(
            !passed && printed.contains("broken.fair"),
            "{args:?}: {printed}"
        );
    }
}

#[test]
fn every_command_that_reads_a_design_refuses_a_folder_that_holds_none() {
    let scratch = folders();
    let help = help();
    let mut calls = calls(&help);
    calls.push(vec!["design", "fmt", "@", "--check"]);
    calls.push(vec!["lift", "@", "normalize"]);
    for call in calls {
        for (dir, said) in [
            ("gone", "gone: the folder is not there"),
            ("empty/design", "empty/design: it holds no .fair file"),
            ("real", "its design folder is "),
        ] {
            let args: Vec<&str> = call
                .iter()
                .map(|w| if *w == "@" { dir } else { w })
                .collect();
            let (passed, printed) = run(&args, scratch.path());
            assert!(!passed, "{args:?}: {printed}");
            assert!(
                printed.contains("no design in ") && printed.contains(said),
                "{args:?}: {printed}"
            );
        }
    }
    assert!(!Disk::exists(&scratch.path().join("gone")));
    assert!(!Disk::exists(&scratch.path().join("real/meta")));
}

#[test]
fn a_design_check_outside_a_repository_gives_no_verdict_where_there_is_no_design() {
    let scratch = folders();
    for (dir, said) in [
        ("gone", "gone/design: the folder is not there"),
        ("empty", "empty/design: it holds no .fair file"),
    ] {
        let (passed, printed) = run(&["check", "-C", dir, "design"], scratch.path());
        assert!(!passed && printed.contains(said), "{printed}");
    }
    assert!(run(&["design", "fmt", "real/design"], scratch.path()).0);
    let (passed, printed) = run(&["check", "-C", "real", "design"], scratch.path());
    assert!(
        passed && printed.contains("Read 1 .fair files."),
        "{printed}"
    );
}

#[test]
fn a_lift_starts_a_design_in_an_empty_folder_and_never_in_a_projects_own() {
    let scratch = folders();
    let real = scratch.path().join("real");
    let (passed, printed) = run(&["lift", ".", "crate", "."], &real);
    assert!(
        !passed && printed.contains("its design folder is "),
        "{printed}"
    );
    write(&real.join("src/lib.rs"), "mod bare;\npub fn f() {}\n");
    write(&real.join("src/bare.rs"), "// nothing\n");
    let (passed, printed) = run(&["lift", "new", "file", "src/bare.rs"], &real);
    assert!(
        !passed && printed.contains("still holds no design"),
        "{printed}"
    );
    assert!(
        !Disk::exists(&real.join("new")),
        "a lift that fails makes no folder"
    );
    let (passed, printed) = run(&["lift", "new", "crate", "."], &real);
    assert!(passed, "{printed}");
    assert!(run(&["design", "fmt", "new"], &real).0);
    write(&real.join("src/stray.rs"), "pub fn g() {}\n");
    for (words, said) in [
        (&["module", ".", "no::such"][..], "no::such"),
        (&["file", "src/stray.rs"], "src/stray.rs"),
    ] {
        let (passed, printed) = run(&[&["lift", "new"], words].concat(), &real);
        assert!(!passed && printed.contains(said), "{words:?}: {printed}");
    }
    let (passed, printed) = run(&["lift", "new", "crate", "."], &real);
    assert!(passed && printed.contains("0 files written"), "{printed}");
    assert!(!printed.contains("left out"), "{printed}");
}

#[test]
fn a_lift_names_what_it_leaves_out_and_normalize_takes_no_option_of_a_lift() {
    let scratch = folders();
    let real = scratch.path().join("real");
    write(&real.join("src/lib.rs"), "pub enum Mode { Slow }\n");
    let (passed, printed) = run(&["lift", "new", "workspace", "."], &real);
    assert!(passed, "{printed}");
    write(&real.join("src/lib.rs"), "pub enum Mode { Slow, Fast }\n");
    let (passed, printed) = run(&["lift", "new", "workspace", "."], &real);
    assert!(
        passed
            && printed.contains("0 files written\nleft out")
            && printed.contains("`real.mode` states no `Fast` of `Mode` in src/lib.rs"),
        "{printed}"
    );
    for option in [&["--inside"][..], &["--scip", "gone"], &["--rustc", "gone"]] {
        let (passed, printed) = run(&[&["lift", "new", "normalize"], option].concat(), &real);
        assert!(!passed && printed.contains(option[0]), "{printed}");
    }
    let (passed, printed) = run(&["lift", "new", "normalize"], &real);
    assert!(passed, "{printed}");
}

#[test]
fn an_argument_that_matches_nothing_in_the_design_is_refused() {
    let scratch = folders();
    let real = scratch.path().join("real");
    write(&real.join("empty.jsonl"), "# fair-trace 1\n");
    write(
        &real.join("still/project.fair"),
        "# fair 1.0\nenum st = idle | busy\n",
    );
    assert!(run(&["design", "fmt", "design"], &real).0);
    for (args, said) in [
        (&["check", "design", "nope"][..], "`nope` names no node"),
        (
            &["design", "blind", "design", "design/copy"],
            "design/copy is inside the design",
        ),
        (
            &["design", "audit", "design", "--crate", "nope"],
            "`nope` matches the folder of no crate",
        ),
        (
            &["design", "profile", "design", "nope"],
            "`nope` matches the file, line or node of no goal",
        ),
        (
            &["design", "render", "design", "--view", "design"],
            "no node or folder is named",
        ),
        (
            &["design", "code_ties", "design", "src/nope.rs"],
            "`src/nope.rs` is no code file",
        ),
        (
            &["design", "code_ties", "design", "src/lib.rs", "nope"],
            "`nope` is no item of the code file",
        ),
        (
            &["design", "verify", "design", "--probes"],
            "verify/probes: no .toml file is there",
        ),
        (
            &["design", "verify", "design", "--traces", "empty.jsonl"],
            "no trace event in empty.jsonl",
        ),
        (&["design", "verify", "still"], "declares no state machine"),
        (
            &["design", "verify", "design", "--require-coverage"],
            "--require-coverage",
        ),
    ] {
        let (passed, printed) = run(args, &real);
        assert!(!passed && printed.contains(said), "{args:?}: {printed}");
    }
    // A file the tree holds with no tie, and a design with a machine, are answers.
    assert!(run(&["design", "code_ties", "design", "src/lib.rs"], &real).0);
    let (passed, printed) = run(&["design", "verify", "design"], &real);
    assert!(
        passed && printed.contains("checked 1 machines in 1 .fair files"),
        "{printed}"
    );
}

#[test]
fn a_verify_counts_the_ways_a_trace_departs_apart_from_the_lines_it_cannot_read() {
    let scratch = folders();
    let real = scratch.path().join("real");
    let stays =
        r#"{"machine":"m","instance":"i","state":"idle","event":"go","next":"idle","actions":[]}"#;
    write(
        &real.join("steps.jsonl"),
        &format!("# fair-trace 1\n{stays}\nno step\n"),
    );
    let (passed, printed) = run(
        &["design", "verify", "design", "--traces", "steps.jsonl"],
        &real,
    );
    let said = "[trace] steps.jsonl: departs from the design in 1 ways, and 1 lines are no step";
    assert!(!passed && printed.contains(said), "{printed}");
}

#[test]
fn a_verify_that_asks_tlc_fails_where_tlc_does_not_run() {
    let scratch = folders();
    let mut verify = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    verify
        .args(["design", "verify", "real/design", "--tlc"])
        .current_dir(scratch.path())
        .env("PATH", scratch.path().join("empty"));
    let ran = Processes.wait(Run::new(verify, BOUND)).unwrap();
    let said = ran.printed().err().to_string();
    assert!(!ran.succeeded() && said.contains("TLC"), "{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn an_output_that_cannot_be_written_fails_with_its_own_code() {
    use fair_os::{By, Exit};

    for (line, code, said) in [
        ("version > /dev/full", 1, "fairbanks: "),
        ("--version > /dev/full", 1, "fairbanks: "),
        ("--help > /dev/full", 1, "fairbanks: "),
        ("design show gone m 2> /dev/full", 1, ""),
        ("check -C gone design 2> /dev/full", 2, ""),
        ("no-such-command 2> /dev/full", 2, ""),
        ("--version", 0, ""),
    ] {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("\"$0\" {line}")]);
        command.arg(env!("CARGO_BIN_EXE_fairbanks"));
        let ran = Processes.wait(Run::new(command, BOUND)).unwrap();
        let err = ran.printed().err().to_string();
        assert_eq!(*ran.by(), By::Exit(Exit::Code(code)), "{line}: {err}");
        assert!(err.starts_with(said), "{line}: {err}");
    }
}

#[test]
fn a_name_that_stands_in_a_file_left_out_is_refused_with_that_file() {
    let scratch = folders();
    let real = scratch.path().join("real");
    write(&real.join("design/two.fair"), "# fair\nfn (\n");
    for args in [
        &["design", "surface", "design", "--deliverable", "two"][..],
        &["design", "audit", "design", "--crate", "two"],
        &["design", "view", "design", "two", "Cargo.toml"],
    ] {
        let (passed, printed) = run(args, &real);
        assert!(
            !passed && printed.contains("two.fair"),
            "{args:?}: {printed}"
        );
    }
}

/// `machines` machines over one event enum, each stepping through eight states of its own on its own event.
fn stepping(machines: usize) -> String {
    let events: Vec<String> = (0..machines).map(|m| format!("step{m}")).collect();
    let mut design = vec![format!("# fair 1.0\nenum ev = {}\n", events.join(" | "))];
    for m in 0..machines {
        let states: Vec<String> = (0..8).map(|n| format!("s{m}_{n}")).collect();
        design.push(format!(
            "enum st{m} = {}\nrecord item{m} {{ state: st{m} }}\nvar it{m}: item{m}\nmachine m{m} over it{m}.state on ev initial s{m}_0\n",
            states.join(" | ")
        ));
        for (n, from) in states.iter().enumerate() {
            for (nth, event) in events.iter().enumerate() {
                let to = if nth == m { &states[(n + 1) % 8] } else { from };
                design.push(format!("  {from} on {event} → {to}\n"));
            }
        }
    }
    design.concat()
}

#[test]
fn a_joint_search_stopped_at_its_limit_does_not_pass() {
    let scratch = folders();
    // Eight states to the power of six pass the limit, and to the power of two do not.
    for (machines, whole) in [(2, true), (6, false)] {
        let dir = format!("of{machines}");
        write(
            &scratch.path().join(&dir).join("project.fair"),
            &stepping(machines),
        );
        let (passed, printed) = run(&["design", "verify", &dir, "--product"], scratch.path());
        assert_eq!(passed, whole, "{printed}");
        assert_eq!(printed.contains("stopped at"), !whole, "{printed}");
    }
}
