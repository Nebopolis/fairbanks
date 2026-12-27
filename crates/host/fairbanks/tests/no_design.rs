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
    ("write-suites", &["suites"]),
    ("write-traces", &["all.jsonl"]),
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
fn a_function_no_answer_is_shown_for_is_counted_by_the_check_and_listed_by_the_audit() {
    let scratch = folders();
    let real = scratch.path().join("real");
    write(
        &real.join("design/two.fair"),
        "# fair\nfn told(t: text) → text ∈ text\n\
        fn untold(t: text) → text ∈ text where told(self) = t\n",
    );
    assert!(run(&["design", "fmt", "design"], &real).0);
    let counted = "No answer is shown to meet all that is stated of 1 function with no body.";
    let (passed, printed) = run(&["check", "design"], &real);
    assert!(passed && printed.contains(counted), "{printed}");
    let (_, printed) = run(&["check", "design", "two.told"], &real);
    assert!(!printed.contains("No answer is shown"), "{printed}");
    let (_, printed) = run(&["design", "audit", "design"], &real);
    assert!(printed.contains("- two.fair:3 undecided"), "{printed}");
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
            &["check", "--probes", "design"],
            "verify/probes: no .toml file is there",
        ),
        (
            &["check", "--traces", "empty.jsonl", "design"],
            "no trace event in empty.jsonl",
        ),
        (
            &["design", "write-traces", "still", "all.jsonl"],
            "declares no state machine",
        ),
        (
            &["check", "--require-coverage", "design"],
            "the following required arguments were not provided",
        ),
        (
            &["check", "--json", "--probes", "design"],
            "cannot be used with",
        ),
        (
            &["check", "--probes", "tests"],
            "apply only to `check design`",
        ),
    ] {
        let (passed, printed) = run(args, &real);
        assert!(!passed && printed.contains(said), "{args:?}: {printed}");
    }
    // A file the tree holds with no tie, and a design with a machine, are answers.
    assert!(run(&["design", "code_ties", "design", "src/lib.rs"], &real).0);
    let writes = ["design", "write-traces", "design", "all.jsonl"];
    let (passed, printed) = run(&writes, &real);
    assert!(
        passed && printed.contains("events into all.jsonl"),
        "{printed}"
    );
    let compares = ["check", "--traces", "all.jsonl", "design"];
    let (passed, printed) = run(&compares, &real);
    assert!(
        passed && printed.contains("design: passed") && printed.contains("[trace] all.jsonl: "),
        "{printed}"
    );
}

#[test]
fn a_trace_that_departs_fails_a_check_whose_design_passes() {
    let scratch = folders();
    let real = scratch.path().join("real");
    let stays =
        r#"{"machine":"m","instance":"i","state":"idle","event":"go","next":"idle","actions":[]}"#;
    write(
        &real.join("steps.jsonl"),
        &format!("# fair-trace 1\n{stays}\nno step\n"),
    );
    assert!(run(&["design", "fmt", "design"], &real).0);
    let (passed, printed) = run(&["check", "--traces", "steps.jsonl", "design"], &real);
    let said = "[trace] steps.jsonl: departs from the design in 1 ways, and 1 lines are no step";
    assert!(
        !passed && printed.contains("design: passed") && printed.contains(said),
        "{printed}"
    );
}

#[test]
fn a_design_with_an_error_is_compared_with_nothing_and_no_trace_is_written_of_it() {
    let scratch = folders();
    let real = scratch.path().join("real");
    let writes = ["design", "write-traces", "design", "all.jsonl"];
    assert!(run(&writes, &real).0);
    write(&real.join("design/broken.fair"), "# fair\nfn broken(\n");
    let (passed, printed) = run(&["check", "--traces", "all.jsonl", "design"], &real);
    let said = "nothing is compared while the design has an error";
    assert!(!passed && printed.contains(said), "{printed}");
    let (passed, printed) = run(&writes, &real);
    let said = "no trace is written while the design has an error";
    assert!(!passed && printed.contains(said), "{printed}");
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
