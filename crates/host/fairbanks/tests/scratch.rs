//! `scratch` as a person runs it, on real repositories in temp folders: the
//! space it makes, what it lists and what it promotes.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

const BOUND: Duration = Duration::from_secs(120);

const COLORS: &str =
    "# fair 1.0\nvia deliver.code { path = \"..\" }\n\npub enum color =\n  | red\n  | green\n";

const LIB: &str = "pub enum Color { Red, Green }\n";

const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

/// A machine of its own: its repositories, its git config and its data folder.
struct Machine {
    top: Scratch,
}

impl Machine {
    fn new() -> Machine {
        let machine = Machine {
            top: Scratch::new().unwrap(),
        };
        write(
            &machine.path("gitconfig"),
            "[user]\n\tname = Test\n\temail = test@example.com\n",
        );
        machine
    }

    fn path(&self, path: &str) -> PathBuf {
        Disk::real(self.top.path()).join(path)
    }

    fn run(&self, program: &str, dir: &Path, args: &[&str]) -> (bool, String) {
        let mut run = Command::new(program);
        run.args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", self.path("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CACHE_HOME", self.path("cache"));
        let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
        let out = ran.printed().out().read::<Whole>().unwrap().unwrap().0;
        let err = ran.printed().err().read::<Whole>().unwrap().unwrap().0;
        (ran.succeeded(), out + &err)
    }

    /// What git printed, trimmed, in `dir`.
    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let (ok, printed) = self.run("git", dir, args);
        assert!(ok, "git {args:?}: {printed}");
        printed.trim().to_owned()
    }

    /// Whether `fairbanks` passed in `dir`, and what it printed.
    fn fairbanks(&self, dir: &Path, args: &[&str]) -> (bool, String) {
        self.run(env!("CARGO_BIN_EXE_fairbanks"), dir, args)
    }

    /// What `fairbanks` printed, which passed.
    fn passes(&self, dir: &Path, args: &[&str]) -> String {
        let (ok, printed) = self.fairbanks(dir, args);
        assert!(ok, "fairbanks {args:?}: {printed}");
        printed
    }

    /// A repository `name` whose main holds `files`.
    fn repo(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = self.path(name);
        Disk::make_dir(&dir).unwrap();
        self.git(&dir, &["init", "--quiet", "-b", "main"]);
        self.commit(&dir, files);
        dir
    }

    fn commit(&self, dir: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            write(&dir.join(path), text);
        }
        self.git(dir, &["add", "--all"]);
        self.git(dir, &["commit", "--quiet", "--allow-empty", "-m", "change"]);
    }

    /// A repository with a design of the enum `color`, its row kept and its tie to `Color`.
    fn colors(&self) -> PathBuf {
        let dir = self.repo(
            "colors",
            &[
                ("design/project.fair", COLORS),
                ("Cargo.toml", MANIFEST),
                ("src/lib.rs", LIB),
            ],
        );
        self.passes(&dir, &["design", "fmt", "design"]);
        self.passes(
            &dir,
            &["design", "tie", "design", "color", "src/lib.rs", "Color"],
        );
        self.commit(&dir, &[]);
        dir
    }

    /// A repository with no design.
    fn plain(&self) -> PathBuf {
        self.repo("plain", &[("README.md", "Plain.\n")])
    }

    /// A new space `trial` over `checkouts`, and what making it printed.
    fn space(&self, checkouts: &[&Path]) -> (PathBuf, String) {
        let into = self.path("spaces");
        let mut args = vec!["scratch", "new", "trial", "--in", into.to_str().unwrap()];
        args.extend(checkouts.iter().map(|at| at.to_str().unwrap()));
        let printed = self.passes(&self.path(""), &args);
        (into.join("trial"), printed)
    }
}

fn write(path: &Path, text: &str) {
    Disk::make_dir(path.parent().unwrap()).unwrap();
    path.write_whole(&Whole(text.to_owned())).unwrap();
}

fn read(path: &Path) -> String {
    let read = Disk::read::<Whole>(path).unwrap().present().unwrap();
    read.map(|text| text.0).unwrap_or_default()
}

#[test]
fn a_new_space_holds_each_codebase_at_its_landed_commit_and_passes_its_check() {
    let machine = Machine::new();
    let (colors, plain) = (machine.colors(), machine.plain());
    let landed = machine.git(&colors, &["rev-parse", "HEAD"]);
    // Work that did not land, on the branch the checkout is on.
    machine.git(&colors, &["switch", "--quiet", "-c", "work"]);
    machine.commit(&colors, &[("src/lib.rs", "pub enum Color { Blue }\n")]);

    let (space, printed) = machine.space(&[&colors, &plain]);

    assert_eq!(
        machine.git(&space, &["rev-parse", "HEAD:code/colors"]),
        landed
    );
    assert_eq!(read(&space.join("code/colors/src/lib.rs")), LIB);
    assert_eq!(
        machine.git(&space, &["branch", "--show-current"]),
        "scratch"
    );
    assert_eq!(machine.git(&space, &["status", "--porcelain"]), "");
    assert_eq!(read(&space.join(".gitignore")), "/.fairbanks\n");
    for name in ["colors", "plain"] {
        let line = read(&space.join(format!("design/{name}/{name}.fair")));
        assert!(
            line.contains(&format!("path = \"../code/{name}\", ties_only = true")),
            "{line}"
        );
    }
    let project = read(&space.join("design/project.fair"));
    assert!(project.contains("still to be written"), "{project}");
    let settings = read(&space.join("design/meta/settings.toml"));
    assert!(settings.contains("[imports.colors]"), "{settings}");
    assert!(!settings.contains("[imports.plain]"), "{settings}");
    assert!(printed.contains("use extra.colors.FOLDER"), "{printed}");
    assert!(printed.contains("it has no design to import"), "{printed}");
    machine.passes(&space, &["check", "design"]);
    write(
        &space.join("design/idea.fair"),
        "# fair\nuse extra.colors { color }\n\nfn pick(x: color) → color = x\n",
    );
    machine.passes(&space, &["design", "fmt", "design"]);
    machine.passes(&space, &["check", "design"]);
}

#[test]
fn a_design_that_does_not_read_is_left_out_of_the_imports_and_said() {
    let machine = Machine::new();
    let broken = machine.repo(
        "broken",
        &[("design/project.fair", "# fair 1.0\nfn ( = =\n")],
    );
    let later = machine.repo("later", &[("design/project.fair", "# fair 9.0\n")]);

    let (space, printed) = machine.space(&[&broken, &later]);

    assert_eq!(
        printed.matches("its design is not imported: ").count(),
        2,
        "{printed}"
    );
    assert!(
        !space.join("design/meta/settings.toml").exists(),
        "{printed}"
    );
    machine.passes(&space, &["check", "design"]);
}

#[test]
fn a_space_takes_the_checkout_around_the_working_folder() {
    let machine = Machine::new();
    let plain = machine.plain();
    let into = machine.path("spaces");

    machine.passes(
        &plain,
        &["scratch", "new", "here", "--in", into.to_str().unwrap()],
    );

    assert!(into.join("here/code/plain/README.md").exists());
}

#[test]
fn a_space_is_not_made_over_a_folder_that_is_there_or_two_codebases_of_one_name() {
    let machine = Machine::new();
    let plain = machine.plain();
    let into = machine.path("spaces");
    let refused = |args: &[&str], why: &str| {
        let mut all = vec!["scratch", "new"];
        all.extend(args);
        all.extend(["--in", into.to_str().unwrap()]);
        let (ok, printed) = machine.fairbanks(&machine.path(""), &all);
        assert!(!ok && printed.contains(why), "{printed}");
    };
    let clone = machine.path("other");
    Disk::make_dir(&clone).unwrap();
    machine.git(
        &clone,
        &["clone", "--quiet", plain.to_str().unwrap(), "plain"],
    );
    let clone = clone.join("plain");
    // Both name the one origin, so both are named `plain`.
    refused(
        &["two", plain.to_str().unwrap(), clone.to_str().unwrap()],
        "two codebases are named `plain`",
    );
    assert!(!into.join("two").exists());
    refused(&["a/b", plain.to_str().unwrap()], "is no name of a folder");
    Disk::make_dir(&into.join("taken")).unwrap();
    refused(&["taken", plain.to_str().unwrap()], "is there already");
    let unborn = machine.path("unborn");
    Disk::make_dir(&unborn).unwrap();
    machine.git(&unborn, &["init", "--quiet"]);
    refused(&["unborn-space", unborn.to_str().unwrap()], "has no commit");
}

#[test]
fn a_host_of_the_design_deliverable_starts_on_a_space() {
    let machine = Machine::new();
    let (space, _) = machine.space(&[&machine.colors()]);
    machine.git(&space, &["config", "user.name", "Test"]);
    machine.git(&space, &["config", "user.email", "test@example.com"]);
    let backend = common::FakeBackend::new();

    let options = common::options(backend.index(), false);
    let host = common::background(&space, &backend, options).unwrap();

    host.poke();
    host.drained();
}

#[test]
fn the_list_shows_each_space_of_the_data_folder_and_why_one_does_not_read() {
    let machine = Machine::new();
    let colors = machine.colors();
    assert_eq!(
        machine.passes(&machine.path(""), &["scratch", "list"]),
        "No scratch spaces.\n"
    );
    machine.passes(
        &machine.path(""),
        &[
            "scratch",
            "new",
            "trial",
            colors.to_str().unwrap(),
            "--about",
            "Which colors?",
        ],
    );
    let space = machine.path("data/fairbanks/scratch/trial");
    let held = machine.git(&space, &["rev-parse", "HEAD:code/colors"]);
    machine.commit(&colors, &[("more", "a\n")]);
    machine.commit(&colors, &[("more", "b\n")]);
    write(
        &space.join("design/idea.fair"),
        "# fair\nenum shade =\n  | dark\n  | light\n",
    );
    Disk::make_dir(&machine.path("data/fairbanks/scratch/empty")).unwrap();

    let printed = machine.passes(&machine.path(""), &["scratch", "list"]);

    assert!(printed.contains("trial  "), "{printed}");
    assert!(printed.contains("Which colors?"), "{printed}");
    let line = format!("code/colors holds {held}, 2 commits behind what landed");
    assert!(printed.contains(&line), "{printed}");
    assert!(printed.contains("1 node\n"), "{printed}");
    assert!(printed.contains("no host runs"), "{printed}");
    assert!(printed.contains("does not read: "), "{printed}");

    let backend = common::FakeBackend::new();
    let options = common::options(backend.index(), false);
    let host = common::background(&space, &backend, options).unwrap();
    let json = machine.passes(&machine.path(""), &["scratch", "list", "--json"]);
    drop(host);

    assert!(json.contains("\"host\":\"running\""), "{json}");
    assert!(json.contains("\"behind\":2"), "{json}");
}
