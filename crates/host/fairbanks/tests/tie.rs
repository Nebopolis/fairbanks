//! `design tie` and `design untie` as a person runs them, on a design on disk
//! beside its crate: what the binary prints, how it exits and what
//! `meta/ties.tsv` holds after.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

const BOUND: Duration = Duration::from_secs(120);

const DESIGN: &str = "# fair 1.0\nvia deliver.code { path = \"../crates/app\" }\nfn double(n: int) → int = n + n\nfn triple(n: int) → int = n + n + n\n";

const LIB: &str =
    "pub fn double(n: i64) -> i64 { n + n }\npub fn triple(n: i64) -> i64 { n + n + n }\n";

const LIB_RS: &str = "crates/app/src/lib.rs";

/// A scratch project: the design folder `design/` whose code is the crate
/// `crates/app`, with the files `a.rs` to `d.rs` beside its `lib.rs`.
struct Project {
    top: Scratch,
}

impl Project {
    fn new() -> Project {
        let project = Project {
            top: Scratch::new().unwrap(),
        };
        project.write("design/app/app.fair", DESIGN);
        project.write(
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        project.write(LIB_RS, LIB);
        for file in ["a", "b", "c", "d"] {
            project.write(&format!("crates/app/src/{file}.rs"), "pub fn part() {}\n");
        }
        let (ok, printed) = project.design("fmt", &[]);
        assert!(ok, "{printed}");
        project
    }

    fn path(&self, path: &str) -> PathBuf {
        self.top.path().join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.path(path);
        Disk::make_dir(path.parent().unwrap()).unwrap();
        path.write_whole(&Whole(text.to_owned())).unwrap();
    }

    /// Whether `design OP design/ WORDS` passed, and what it printed, its answer before its refusal.
    fn design(&self, op: &str, words: &[&str]) -> (bool, String) {
        let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        run.args(["design", op])
            .arg(self.path("design"))
            .args(words);
        let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
        let out = ran.printed().out().read::<Whole>().unwrap().unwrap().0;
        let err = ran.printed().err().read::<Whole>().unwrap().unwrap().0;
        let printed = out + &err;
        (ran.succeeded(), printed)
    }

    /// The rows of the ties table, without its header.
    fn rows(&self) -> Vec<String> {
        let table = Disk::read::<Whole>(&self.path("design/meta/ties.tsv"))
            .unwrap()
            .present()
            .unwrap();
        table.map_or_else(Vec::new, |table| {
            table.0.lines().skip(1).map(str::to_owned).collect()
        })
    }
}

#[test]
fn a_tie_writes_one_row_that_a_repeat_leaves_and_an_untie_removes() {
    let project = Project::new();
    let tie = ["app.double", LIB_RS, "double"];
    let (ok, printed) = project.design("tie", &tie);
    assert!(ok, "{printed}");
    assert_eq!(
        printed,
        format!("wrote app.double carries {LIB_RS} double\n")
    );
    let written = project.rows();
    assert_eq!(written.len(), 1, "{written:?}");
    assert!(
        written[0].ends_with("\tdouble\tcarries\tworker"),
        "{written:?}"
    );

    let (ok, printed) = project.design("tie", &tie);
    assert!(ok, "{printed}");
    assert_eq!(
        printed,
        format!("already there, so not written: app.double carries {LIB_RS} double\n")
    );
    assert_eq!(project.rows(), written);

    let (ok, printed) = project.design("tie", &["app.double", LIB_RS, "--role", "places"]);
    assert!(ok, "{printed}");
    assert_eq!(printed, format!("wrote app.double places {LIB_RS}\n"));
    assert_eq!(project.rows().len(), 2);

    let (ok, printed) = project.design("untie", &tie);
    assert!(ok, "{printed}");
    assert_eq!(
        printed,
        format!("removed app.double carries {LIB_RS} double\n")
    );
    assert_eq!(project.rows().len(), 1);

    let (ok, printed) = project.design("untie", &tie);
    assert!(!ok, "{printed}");
    assert_eq!(
        printed,
        format!("no row ties `app.double` to `{LIB_RS}` `double`, so nothing was removed\n")
    );

    let (ok, printed) = project.design("untie", &["app.double", LIB_RS]);
    assert!(ok, "{printed}");
    assert_eq!(project.rows(), Vec::<String>::new());
}

#[test]
fn the_rows_of_a_node_the_design_removed_are_untied_by_its_key() {
    let project = Project::new();
    let (ok, printed) = project.design("tie", &["app.triple", LIB_RS, "triple"]);
    assert!(ok, "{printed}");
    let rows = project.rows();
    let key = rows[0].split('\t').next().unwrap();
    project.write(
        "design/app/app.fair",
        DESIGN
            .lines()
            .take(3)
            .collect::<Vec<_>>()
            .join("\n")
            .as_str(),
    );
    let (ok, printed) = project.design("fmt", &[]);
    assert!(ok, "{printed}");

    // Its name is gone with it, and so is every other use of its key.
    let (ok, printed) = project.design("untie", &["app.triple", LIB_RS]);
    assert!(!ok, "{printed}");
    let (ok, printed) = project.design("tie", &[key, LIB_RS, "triple"]);
    assert!(!ok, "{printed}");
    assert_eq!(project.rows(), rows);

    let (ok, printed) = project.design("untie", &[key, LIB_RS, "triple"]);
    assert!(ok, "{printed}");
    assert_eq!(project.rows(), Vec::<String>::new());
    let (ok, printed) = project.design("untie", &[key, LIB_RS, "triple"]);
    assert!(!ok, "{printed}");
}

#[test]
fn a_tie_refuses_a_node_a_file_and_an_item_that_are_not_there() {
    let project = Project::new();
    for (words, why) in [
        (
            ["app.dubble", LIB_RS, "double"],
            "`app.dubble` is no node".to_owned(),
        ),
        (
            ["app.double", "crates/app/src/gone.rs", "double"],
            "`crates/app/src/gone.rs` is no code file".to_owned(),
        ),
        (
            ["app.double", LIB_RS, "doubel"],
            format!("`{LIB_RS}` has no item `doubel`; near: `double`"),
        ),
    ] {
        let (ok, printed) = project.design("tie", &words);
        assert!(!ok, "{printed}");
        assert!(printed.contains(&why), "{printed}");
        assert!(printed.contains("nothing was written"), "{printed}");
    }
    assert_eq!(project.rows(), Vec::<String>::new());
}

#[test]
fn a_rows_file_is_written_whole_or_not_at_all() {
    let project = Project::new();
    let tie = |text: &str| {
        project.write("rows.tsv", text);
        let from = project.path("rows.tsv").display().to_string();
        project.design("tie", &["--from", &from])
    };
    let good = format!("app.double\t{LIB_RS}\tdouble\n\napp.triple\t{LIB_RS}\ttriple\tplaces\n");

    let (ok, printed) = tie(&format!(
        "{good}app.dubble\t{LIB_RS}\napp.triple\t{LIB_RS}\ttripel\n"
    ));
    assert!(!ok, "{printed}");
    assert!(
        printed.contains("2 bad lines, and nothing was written"),
        "{printed}"
    );
    assert!(
        printed.contains("\nline 4: `app.dubble` is no node"),
        "{printed}"
    );
    assert!(
        printed.contains(&format!(
            "\nline 5: `{LIB_RS}` has no item `tripel`; near: `triple`"
        )),
        "{printed}"
    );
    assert_eq!(project.rows(), Vec::<String>::new());

    let (ok, printed) = tie("\n");
    assert!(!ok, "{printed}");
    assert!(printed.contains("no row"), "{printed}");

    let (ok, printed) = tie(&good);
    assert!(ok, "{printed}");
    assert_eq!(
        printed,
        format!(
            "wrote app.double carries {LIB_RS} double\nwrote app.triple places {LIB_RS} triple\n"
        )
    );
    assert_eq!(project.rows().len(), 2);
}

#[test]
fn a_node_carried_by_more_than_three_files_is_warned_of_and_written() {
    let project = Project::new();
    let tie = |file: &str| {
        let file = format!("crates/app/src/{file}.rs");
        let (ok, printed) = project.design("tie", &["app.double", &file, "part"]);
        assert!(ok, "{printed}");
        printed
    };
    for file in ["a", "b", "c"] {
        let printed = tie(file);
        assert!(!printed.contains("warning"), "{printed}");
    }
    let printed = tie("d");
    assert!(
        printed.contains("\nwarning: app.double has carries rows to 4 files"),
        "{printed}"
    );
    assert_eq!(project.rows().len(), 4);
}
