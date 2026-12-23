//! A design whose view states the layout of a command's output, as a person
//! checks it: the design checks clean, and `design view` passes the output
//! that fits the layout and refuses the output that breaks it.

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

const NOTES: &str = "# fair
use std.view
record note { title: text, pinned: bool, words: int }
view.view listed {
  of = note,
  at = command { program = \"notes\", words = [\"list\"], layout = view.line_layout.table },
  shows = [title, pinned, words]
}
";

/// Writes `text` whole at `path`.
fn write(path: &Path, text: &str) {
    path.write_whole(&Whole(text.to_owned())).unwrap();
}

/// What a run printed, and whether it passed.
fn run(args: &[&str], dir: &Path) -> (bool, String) {
    let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    run.args(args).current_dir(dir);
    let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
    let printed = format!("{}{}", ran.printed().out(), ran.printed().err());
    (ran.succeeded(), printed)
}

#[test]
fn a_view_states_the_layout_of_a_commands_output_and_output_that_breaks_it_is_refused() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    Disk::make_dir(&top.join("design/notes")).unwrap();
    write(&top.join("design/project.fair"), "# fair 1.0\n");
    write(&top.join("design/notes/notes.fair"), NOTES);
    let (formatted, printed) = run(&["design", "fmt", "design"], top);
    assert!(formatted, "design fmt:\n{printed}");

    let (_, printed) = run(&["check", "-C", ".", "design"], top);
    let errors: Vec<&str> = (printed.lines())
        .filter(|line| line.starts_with("error[") || line.starts_with("warning["))
        .collect();
    assert!(
        errors.is_empty(),
        "a view that states its layout checks clean:\n{printed}"
    );

    let fits = "title        pinned  words\nshopping     true    12\nfirst draft  false   340\n";
    write(&top.join("fits.txt"), fits);
    let (passed, printed) = run(&["design", "view", "design", "listed", "fits.txt"], top);
    assert!(passed, "output that fits the layout passes:\n{printed}");

    let breaks = "title        pinned  words\nshopping     true    12\nfirst draft false    340\n";
    write(&top.join("breaks.txt"), breaks);
    let (passed, printed) = run(&["design", "view", "design", "listed", "breaks.txt"], top);
    assert!(
        !passed,
        "output that breaks the layout is refused:\n{printed}"
    );
    assert!(
        printed.contains("line 3: the value of `pinned` does not start at its column"),
        "the refusal names the line and the member:\n{printed}"
    );
}
