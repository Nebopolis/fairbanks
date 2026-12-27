//! Git's merge of a design's tables as a person meets it: two branches of a repository on disk, `git merge`, and the driver git runs from its config.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

const BOUND: Duration = Duration::from_secs(120);

const IDS: &str = "models/design/meta/ids.tsv";
const TIES: &str = "models/design/meta/ties.tsv";
const CONFIRMED: &str = "models/design/meta/confirmed.tsv";

/// The lines that give the tables to the driver, which `merge setup` prints.
const ATTRIBUTES: &str = "\
**/design/meta/ids.tsv merge=fair-table
**/design/meta/ties.tsv merge=fair-table
**/design/meta/confirmed.tsv merge=fair-table
";

/// A repository whose design folder, `models/design`, lies below its top.
struct Repo {
    top: Scratch,
}

impl Repo {
    /// One commit on `main`: a formatted design of the node `kept`, with `attributes` as its `.gitattributes`.
    fn new(attributes: &str) -> Repo {
        let repo = Repo {
            top: Scratch::new().unwrap(),
        };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.write(".gitattributes", attributes);
        repo.write("models/design/project.fair", "# fair 1.0\n");
        repo.write(
            "models/design/kept.fair",
            "# fair\nfn kept(n: int) → int = n\n",
        );
        repo.commit();
        repo
    }

    /// One whose `.gitattributes` holds the lines `merge setup` gives, set up by it.
    fn set_up() -> Repo {
        let repo = Repo::new(ATTRIBUTES);
        let (ok, said) = repo.fairbanks(&["merge", "setup"]);
        assert!(ok, "{said}");
        repo
    }

    fn path(&self, path: &str) -> PathBuf {
        self.top.path().join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.path(path);
        Disk::make_dir(path.parent().unwrap()).unwrap();
        path.write_whole(&Whole(text.to_owned())).unwrap();
    }

    fn read(&self, path: &str) -> String {
        let held = Disk::read::<Whole>(&self.path(path)).unwrap();
        held.present()
            .unwrap()
            .map_or_else(String::new, |text| text.0)
    }

    /// Whether `program` passed, run at the top with this build of `fairbanks` first on its path, and all it printed.
    fn run(&self, program: &str, args: &[&str]) -> (bool, String) {
        let bin = Path::new(env!("CARGO_BIN_EXE_fairbanks"));
        let mut command = Command::new("sh");
        command
            .args(["-c", r#"PATH="$1:$PATH"; shift; exec "$@""#, "sh"])
            .arg(bin.parent().unwrap())
            .arg(program)
            .args(args)
            .current_dir(self.top.path());
        let end = Processes.wait(Run::new(command, BOUND)).unwrap();
        let printed = format!("{}{}", end.printed().out(), end.printed().err());
        (end.succeeded(), printed)
    }

    fn try_git(&self, args: &[&str]) -> (bool, String) {
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        self.run("git", &[&who, args].concat())
    }

    fn git(&self, args: &[&str]) -> String {
        let (ok, printed) = self.try_git(args);
        assert!(ok, "git {args:?}: {printed}");
        printed
    }

    fn fairbanks(&self, args: &[&str]) -> (bool, String) {
        self.run("fairbanks", args)
    }

    /// Commits every file, the design formatted.
    fn commit(&self) {
        let (ok, said) = self.fairbanks(&["design", "fmt", "models/design"]);
        assert!(ok, "{said}");
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "change"]);
    }

    /// A commit of `files` on a new branch `name` of `main`.
    fn branch(&self, name: &str, files: &[(&str, &str)]) {
        self.git(&["checkout", "-q", "-b", name, "main"]);
        for (path, text) in files {
            self.write(path, text);
        }
        self.commit();
    }

    /// `git merge` of `theirs` into `ours`, both branches left as they were.
    fn merge(&self, ours: &str, theirs: &str) -> (bool, String) {
        self.git(&["checkout", "-q", "-f", "--detach", ours]);
        self.try_git(&["merge", "-q", "-m", "merge", theirs])
    }

    /// The id that the ids table gives the node `name`.
    fn id_of(&self, name: &str) -> String {
        let ids = self.read(IDS);
        let row = (ids.lines()).find(|row| row.contains(&format!("\t{name}\t")));
        row.unwrap().split('\t').next().unwrap().to_owned()
    }
}

fn confirmed(rows: &[&str]) -> String {
    format!("# fair-confirmed 1\n\n{}\n", rows.join("\n\n"))
}

fn ties(rows: &[&str]) -> String {
    format!("# fair-ties 2\n{}\n", rows.join("\n"))
}

const ONE: &str = "aaaaaaa1\tbbbbbbb1:src/lib.rs\tone\tcarries\tworker";
const TWO: &str = "aaaaaaa2\tbbbbbbb1:src/lib.rs\ttwo\tcarries\tworker";

#[test]
fn branches_that_each_add_rows_merge_in_either_order_to_tables_that_read() {
    let repo = Repo::set_up();
    let (seen_one, seen_two) = ("aaaaaaa1\t00000001", "aaaaaaa2\t00000002");
    repo.branch(
        "one",
        &[
            (
                "models/design/one.fair",
                "# fair\nfn one(n: int) → int = n\n",
            ),
            (TIES, &ties(&[ONE])),
            (CONFIRMED, &confirmed(&[seen_one])),
        ],
    );
    repo.branch(
        "two",
        &[
            (
                "models/design/two.fair",
                "# fair\nfn two(n: int) → int = n\n",
            ),
            (TIES, &ties(&[TWO])),
            (CONFIRMED, &confirmed(&[seen_two])),
        ],
    );
    for (ours, theirs) in [("one", "two"), ("two", "one")] {
        let (ok, said) = repo.merge(ours, theirs);
        assert!(ok, "{said}");
        for name in ["kept", "one", "two"] {
            repo.id_of(name);
        }
        assert_eq!(repo.read(TIES), ties(&[ONE, TWO]));
        assert_eq!(repo.read(CONFIRMED), confirmed(&[seen_one, seen_two]));
        let (ok, said) = repo.fairbanks(&["design", "fmt", "--check", "models/design"]);
        assert!(ok, "{said}");
    }
}

#[test]
fn a_confirmation_that_both_branches_made_is_dropped_and_its_node_named() {
    let repo = Repo::set_up();
    let kept = "aaaaaaa1\t00000001";
    repo.branch(
        "one",
        &[(CONFIRMED, &confirmed(&[kept, "aaaaaaa2\t0000000a"]))],
    );
    repo.branch(
        "two",
        &[(CONFIRMED, &confirmed(&[kept, "aaaaaaa2\t0000000b"]))],
    );
    let (ok, said) = repo.merge("one", "two");
    assert!(ok, "{said}");
    assert!(
        said.contains(CONFIRMED) && said.contains("aaaaaaa2"),
        "{said}"
    );
    assert_eq!(repo.read(CONFIRMED), confirmed(&[kept]));
}

#[test]
fn a_row_the_branches_changed_apart_is_a_conflict_that_names_it() {
    let repo = Repo::set_up();
    let kept = repo.id_of("kept");
    for name in ["one", "two"] {
        let renamed = format!("# fair\nfn {name}(n: int) → int = n\n");
        repo.branch(name, &[("models/design/kept.fair", &renamed)]);
        assert_eq!(repo.id_of(name), kept);
    }
    let (ok, said) = repo.merge("one", "two");
    assert!(!ok && said.contains(IDS) && said.contains(&kept), "{said}");
    let marked = repo.read(IDS);
    assert!(
        marked.contains("<<<<<<< ours\n") && marked.contains(">>>>>>> theirs\n"),
        "{marked}"
    );
    let (ok, said) = repo.fairbanks(&["design", "fmt", "--check", "models/design"]);
    assert!(!ok, "{said}");
}

#[test]
fn a_tie_the_branches_changed_apart_is_a_conflict_that_says_what_the_other_side_did() {
    let repo = Repo::set_up();
    repo.write(TIES, &ties(&[ONE]));
    repo.commit();
    let ours = format!("{ONE}\t\tour reason");
    let theirs = format!("{ONE}\t\ttheir reason");
    repo.branch("ours", &[(TIES, &ties(&[&ours]))]);
    repo.branch("wrote", &[(TIES, &ties(&[&theirs]))]);
    repo.branch("removed", &[(TIES, &ties(&[]))]);
    for (side, did) in [
        ("wrote", format!("theirs wrote {theirs}")),
        ("removed", format!("theirs removed {ONE}")),
    ] {
        let (ok, said) = repo.merge("ours", side);
        assert!(!ok && said.contains(&did), "{did}: {said}");
        repo.git(&["merge", "--abort"]);
    }
}

#[test]
fn a_table_that_no_driver_merged_is_a_conflict_of_its_lines_and_never_one_side_alone() {
    let repo = Repo::set_up();
    repo.branch("one", &[(TIES, &ties(&[ONE]))]);
    // A table of a later version, which this build does not read.
    repo.git(&["checkout", "-q", "-b", "two", "main"]);
    repo.write(TIES, &format!("# fair-ties 9\n{TWO}\n"));
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "change"]);
    let (ok, said) = repo.merge("one", "two");
    assert!(!ok && said.contains("not merged by row"), "{said}");
    let marked = repo.read(TIES);
    assert!(
        marked.contains("<<<<<<< ours\n") && marked.contains(TWO),
        "{marked}"
    );

    // The same where git finds no fairbanks at all.
    repo.git(&["merge", "--abort"]);
    let driver = repo.git(&["config", "merge.fair-table.driver"]);
    let gone = driver.trim().replacen("fairbanks", "no-such-fairbanks", 1);
    repo.git(&["config", "merge.fair-table.driver", &gone]);
    let (ok, said) = repo.merge("one", "two");
    assert!(!ok, "{said}");
    assert_eq!(repo.read(TIES), marked);
}

#[test]
fn a_write_of_the_design_sets_git_up_once_where_the_attributes_ask_for_it() {
    let driver = ["config", "--get", "merge.fair-table.driver"];
    let repo = Repo::new(ATTRIBUTES);
    assert!(repo.try_git(&driver).0);
    let (ok, said) = repo.fairbanks(&["design", "fmt", "models/design"]);
    assert!(ok && !said.contains("by row"), "{said}");

    let without = Repo::new("");
    assert!(!without.try_git(&driver).0);
    let (ok, said) = without.fairbanks(&["merge", "setup"]);
    assert!(ok && said.contains(ATTRIBUTES), "{said}");
    assert!(without.try_git(&driver).0);
}
