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
    todo!()
}

/// What a run printed, and whether it passed.
fn run(args: &[&str], dir: &Path) -> (bool, String) {
    todo!()
}

#[test]
fn a_view_states_the_layout_of_a_commands_output_and_output_that_breaks_it_is_refused() {
    todo!()
}
