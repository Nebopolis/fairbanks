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
        let named: Vec<String> = checkouts.iter().map(|at| text(at)).collect();
        let at = text(&into);
        let mut args = vec!["scratch", "new", "trial", "--in", &at];
        args.extend(named.iter().map(String::as_str));
        let printed = self.passes(&self.path(""), &args);
        (into.join("trial"), printed)
    }
}

/// `path` as an argument.
fn text(path: &Path) -> String {
    path.display().to_string()
}

fn write(path: &Path, text: &str) {
    Disk::make_dir(path.parent().unwrap()).unwrap();
    path.write_whole(&Whole(text.to_owned())).unwrap();
}

fn read(path: &Path) -> String {
    let read = Disk::read::<Whole>(path).unwrap().present().unwrap();
    read.map_or_default(|text| text.0)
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
        !Disk::exists(&space.join("design/meta/settings.toml")),
        "{printed}"
    );
    machine.passes(&space, &["check", "design"]);
}

#[test]
fn a_space_takes_the_checkout_around_the_working_folder() {
    let machine = Machine::new();
    let plain = machine.plain();
    let into = machine.path("spaces");

    machine.passes(&plain, &["scratch", "new", "here", "--in", &text(&into)]);

    assert!(Disk::exists(&into.join("here/code/plain/README.md")));
}

#[test]
fn a_space_is_not_made_over_a_folder_that_is_there_or_two_codebases_of_one_name() {
    let machine = Machine::new();
    let plain = machine.plain();
    let into = machine.path("spaces");
    let refused = |args: &[&str], why: &str| {
        let at = text(&into);
        let mut all = vec!["scratch", "new"];
        all.extend(args);
        all.extend(["--in", &at]);
        let (ok, printed) = machine.fairbanks(&machine.path(""), &all);
        assert!(!ok && printed.contains(why), "{printed}");
    };
    let clone = machine.path("other");
    Disk::make_dir(&clone).unwrap();
    machine.git(&clone, &["clone", "--quiet", &text(&plain), "plain"]);
    let clone = clone.join("plain");
    // Both name the one origin, so both are named `plain`.
    refused(
        &["two", &text(&plain), &text(&clone)],
        "two codebases are named `plain`",
    );
    assert!(!Disk::exists(&into.join("two")));
    refused(&["a/b", &text(&plain)], "is no name of a folder");
    Disk::make_dir(&into.join("taken")).unwrap();
    refused(&["taken", &text(&plain)], "is there already");
    let unborn = machine.path("unborn");
    Disk::make_dir(&unborn).unwrap();
    machine.git(&unborn, &["init", "--quiet"]);
    refused(&["unborn-space", &text(&unborn)], "has no commit");
}

#[test]
fn a_space_that_cannot_be_committed_is_left_unmade() {
    let machine = Machine::new();
    let plain = machine.plain();
    write(
        &machine.path("gitconfig"),
        "[user]\n\tuseConfigOnly = true\n",
    );
    let into = machine.path("spaces");

    let (ok, printed) =
        machine.fairbanks(&plain, &["scratch", "new", "here", "--in", &text(&into)]);

    assert!(!ok, "{printed}");
    assert!(!Disk::exists(&into.join("here")), "{printed}");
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
            &text(&colors),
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

const PAINT: &str = "# fair\npub enum shade =\n  | dark\n  | light\n";

/// Ideas that name the landed design of `colors`, one another and, in `other`, a node by its folder.
const IDEAS: &str = "# fair\nuse extra.colors { color }\nuse extra.colors.paint { shade }\n\nenum mood =\n  | calm\n  | loud\n\nfn pick(m: mood, x: color, s: shade) → color = (match (m, s) | (mood.calm, shade.dark) → x | _ → color.red)\n\nfn other(m: ideas.mood) → ideas.mood = m\n  rule other_keeps must then result = m\n";

impl Machine {
    /// The repository of [`Machine::colors`] with a folder `paint` of its design, and a space over it that holds [`IDEAS`], the function `pick` tied to `Color`.
    fn ideas(&self) -> (PathBuf, PathBuf) {
        let colors = self.colors();
        self.commit(&colors, &[("design/paint/paint.fair", PAINT)]);
        self.passes(&colors, &["design", "fmt", "design"]);
        self.commit(&colors, &[]);
        let (space, _) = self.space(&[&colors]);
        write(&space.join("design/ideas/ideas.fair"), IDEAS);
        self.passes(&space, &["design", "fmt", "design"]);
        self.passes(
            &space,
            &[
                "design",
                "tie",
                "design",
                "ideas.pick",
                "code/colors/src/lib.rs",
                "Color",
            ],
        );
        self.passes(&space, &["check", "design"]);
        (space, colors)
    }

    /// Whether promoting `nodes` from `space` into `checkout`'s file `file`, written where `write`, passed, and what it printed.
    fn promote(
        &self,
        space: &Path,
        nodes: &[&str],
        checkout: &Path,
        file: &str,
        write: bool,
    ) -> (bool, String) {
        let checkout = text(checkout);
        let mut args = vec!["scratch", "promote"];
        args.extend(nodes);
        args.extend(["--into", &checkout, "--file", file]);
        if write {
            args.push("--write");
        }
        self.fairbanks(space, &args)
    }
}

const ALL: [&str; 3] = ["ideas.pick", "ideas.mood", "ideas.other"];

#[test]
fn a_promote_says_what_it_would_do_and_writes_nothing_until_asked() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    let head = machine.git(&colors, &["rev-parse", "HEAD"]);

    let (ok, preview) = machine.promote(&space, &ALL, &colors, "moods.fair", false);

    assert!(ok, "{preview}");
    assert!(preview.contains("would write "), "{preview}");
    assert!(preview.contains("+use paint { shade }"), "{preview}");
    assert!(
        preview.contains("+fn other(m: mood) → mood = m"),
        "{preview}"
    );
    assert!(
        preview.contains("brings tie pick carries src/lib.rs Color"),
        "{preview}"
    );
    assert!(preview.contains("  code ."), "{preview}");
    assert!(preview.contains("  the code in src/lib.rs"), "{preview}");
    assert_eq!(machine.git(&colors, &["status", "--porcelain"]), "");

    let (ok, wrote) = machine.promote(&space, &ALL, &colors, "moods.fair", true);

    assert!(ok, "{wrote}");
    let moved = read(&colors.join("design/moods.fair"));
    assert!(!moved.contains("extra."), "{moved}");
    assert!(!moved.contains("ideas."), "{moved}");
    assert!(moved.contains("use paint { shade }"), "{moved}");
    machine.passes(&colors, &["check", "design"]);
    let ties = read(&colors.join("design/meta/ties.tsv"));
    assert_eq!(
        ties.matches("src/lib.rs\tColor\tcarries").count(),
        2,
        "{ties}"
    );
    assert_eq!(machine.git(&colors, &["rev-parse", "HEAD"]), head);
    assert!(read(&space.join("design/ideas/ideas.fair")).contains("fn pick"));
    assert_eq!(
        machine.git(&space, &["status", "--porcelain", "design/ideas"]),
        "?? design/ideas/"
    );
}

#[test]
fn a_promote_is_refused_and_writes_nothing() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    let refused = |nodes: &[&str], into: &Path, why: &str| {
        let (ok, printed) = machine.promote(&space, nodes, into, "moods.fair", true);
        assert!(!ok && printed.contains(why), "{why}: {printed}");
        assert!(!Disk::exists(&into.join("design/moods.fair")), "{printed}");
    };

    // Both nodes that `pick` and `other` name and that stay are listed.
    refused(
        &["ideas.pick", "ideas.other"],
        &colors,
        "name those too or state them otherwise: ideas.mood",
    );
    refused(&["ideas.none"], &colors, "is no node of the space");
    refused(
        &["ideas.other.other_keeps"],
        &colors,
        "is no node at the top",
    );
    let elsewhere = machine.repo("elsewhere", &[("design/project.fair", COLORS)]);
    refused(&ALL, &elsewhere, "no codebase of this space is");

    write(
        &colors.join("design/taken.fair"),
        "# fair\nenum mood =\n  | sad\n",
    );
    machine.passes(&colors, &["design", "fmt", "design"]);
    refused(&ALL, &colors, "holds `mood` already");

    write(&colors.join("design/taken.fair"), "# fair\nfn ( = =\n");
    refused(&ALL, &colors, "does not parse");
}

#[test]
fn a_promote_that_adds_an_error_says_so_and_does_not_write() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    // The landed design lost the folder the ideas read since the space was made.
    Disk::remove_dir(&colors.join("design/paint")).unwrap();

    let (ok, printed) = machine.promote(&space, &ALL, &colors, "moods.fair", true);

    assert!(!ok && printed.contains("would not write "), "{printed}");
    assert!(printed.contains("adds error[names."), "{printed}");
    assert!(
        !Disk::exists(&colors.join("design/moods.fair")),
        "{printed}"
    );
}

#[test]
fn a_tie_whose_item_the_project_no_longer_holds_is_left_out_and_said() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    write(&colors.join("src/lib.rs"), "pub enum Shade { Dark }\n");

    let (_, printed) = machine.promote(&space, &ALL, &colors, "moods.fair", false);

    assert!(
        printed.contains("leaves out tie pick carries src/lib.rs Color"),
        "{printed}"
    );
    assert!(!printed.contains("brings tie"), "{printed}");
}

#[test]
fn a_promote_takes_an_import_only_where_the_project_has_one_of_its_name() {
    let machine = Machine::new();
    let colors = machine.colors();
    let people = machine.repo(
        "people",
        &[(
            "design/project.fair",
            "# fair 1.0\npub enum role =\n  | lead\n",
        )],
    );
    machine.passes(&people, &["design", "fmt", "design"]);
    machine.commit(&people, &[]);
    let (space, _) = machine.space(&[&colors, &people]);
    write(
        &space.join("design/idea.fair"),
        "# fair\nuse extra.people { role }\n\nfn keep(r: role) → role = r\n",
    );
    machine.passes(&space, &["design", "fmt", "design"]);

    let (ok, printed) = machine.promote(&space, &["keep"], &colors, "keep.fair", true);
    assert!(
        !ok && printed.contains("has no import named people"),
        "{printed}"
    );

    write(
        &colors.join("design/meta/settings.toml"),
        &format!(
            "[imports.people]\npath = \"{}\"\nversion = \"1.0\"\n",
            people.join("design").display()
        ),
    );
    let (ok, printed) = machine.promote(&space, &["keep"], &colors, "keep.fair", true);
    assert!(ok, "{printed}");
    assert!(read(&colors.join("design/keep.fair")).contains("use extra.people { role }"));
    machine.passes(&colors, &["check", "design"]);
}

#[test]
fn a_codebase_with_an_origin_is_named_by_it_and_held_at_the_commit_its_head_names() {
    let machine = Machine::new();
    let plain = machine.plain();
    let landed = machine.git(&plain, &["rev-parse", "HEAD"]);
    let address = "git@example.com:team/widget.git";
    machine.git(&plain, &["remote", "add", "origin", address]);
    machine.git(&plain, &["update-ref", "refs/remotes/origin/main", &landed]);
    machine.git(
        &plain,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    // A commit on the local default branch that origin does not hold.
    machine.commit(&plain, &[("more", "a\n")]);

    let (space, printed) = machine.space(&[&plain]);

    assert_eq!(
        machine.git(&space, &["rev-parse", "HEAD:code/widget"]),
        landed
    );
    assert_eq!(
        machine.git(&space.join("code/widget"), &["remote", "get-url", "origin"]),
        address
    );
    let modules = read(&space.join(".gitmodules"));
    assert!(modules.contains(&format!("url = {address}")), "{modules}");
    assert!(printed.contains(&landed), "{printed}");
}

#[test]
fn a_tie_that_no_deliverable_of_the_project_holds_is_left_out_and_said() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    machine.passes(
        &space,
        &[
            "design",
            "tie",
            "design",
            "ideas.pick",
            "code/colors/Cargo.toml",
        ],
    );
    let narrowed = read(&colors.join("design/project.fair")).replace("\"..\"", "\"../src\"");
    write(&colors.join("design/project.fair"), &narrowed);

    let (_, printed) = machine.promote(&space, &ALL, &colors, "moods.fair", false);

    assert!(
        printed.contains("no deliverable of the project holds Cargo.toml"),
        "{printed}"
    );
    assert!(
        printed.contains("brings tie pick carries src/lib.rs Color"),
        "{printed}"
    );
}

/// Ideas that name the landed design through a whole module, whole paths under it and a built-in module.
const SPELLINGS: &str = "# fair\nuse extra.colors { color }\nuse extra.colors.paint\nuse extra.linux { peer_cred }\n\nfn light(x: color, s: paint.shade) → color = (match s | paint.shade.dark → x | _ → color.red)\n\nfn owner(c: peer_cred) → int = c.uid\n";

impl Machine {
    /// The colors and their paint, a space over them, and `text` as the space's file `ideas/more.fair`.
    fn written(&self, text: &str) -> (PathBuf, PathBuf) {
        let (space, colors) = self.ideas();
        write(&space.join("design/ideas/more.fair"), text);
        self.passes(&space, &["design", "fmt", "design"]);
        self.passes(&space, &["check", "design"]);
        (space, colors)
    }
}

#[test]
fn a_promote_rewrites_each_way_of_writing_a_landed_name() {
    let machine = Machine::new();
    let (space, colors) = machine.written(SPELLINGS);
    let nodes = ["ideas.light", "ideas.owner"];

    let (ok, printed) = machine.promote(&space, &nodes, &colors, "moods.fair", true);

    assert!(ok, "{printed}");
    let moved = read(&colors.join("design/moods.fair"));
    assert!(!moved.contains("colors."), "{moved}");
    assert!(!moved.contains("use extra.colors"), "{moved}");
    assert!(moved.contains("use paint { shade }"), "{moved}");
    assert!(moved.contains("s: shade"), "{moved}");
    assert!(moved.contains("use extra.linux { peer_cred }"), "{moved}");
    machine.passes(&colors, &["check", "design"]);
}

#[test]
fn a_promote_into_a_folder_and_into_a_file_that_is_there_keeps_what_it_holds() {
    let machine = Machine::new();
    let (space, colors) = machine.written(SPELLINGS);
    let (ok, printed) = machine.promote(&space, &["ideas.owner"], &colors, "paint/use.fair", true);
    assert!(ok, "{printed}");

    let (ok, printed) = machine.promote(&space, &["ideas.light"], &colors, "paint/use.fair", true);

    assert!(ok, "{printed}");
    let moved = read(&colors.join("design/paint/use.fair"));
    // Both nodes, one line for the module's `use`, and none for the folder they are in.
    assert!(moved.contains("fn owner"), "{moved}");
    assert!(moved.contains("fn light"), "{moved}");
    assert_eq!(moved.matches("use extra.linux").count(), 1, "{moved}");
    assert!(!moved.contains("use paint"), "{moved}");
    assert!(!moved.contains("paint."), "{moved}");
    machine.passes(&colors, &["check", "design"]);
}

#[test]
fn a_name_that_another_folder_holds_is_free_at_the_top() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    write(
        &colors.join("design/paint/mood.fair"),
        "# fair\nenum mood =\n  | sad\n",
    );
    machine.passes(&colors, &["design", "fmt", "design"]);

    let (ok, printed) = machine.promote(&space, &ALL, &colors, "moods.fair", false);

    assert!(ok, "{printed}");
}

#[test]
fn a_promote_that_would_change_what_a_name_means_is_refused() {
    let machine = Machine::new();
    let (space, colors) = machine.written(SPELLINGS);
    // A folder of the project with a `color` of its own, which the moved bare name would take.
    write(
        &colors.join("design/paint/color.fair"),
        "# fair\nenum color =\n  | red\n  | green\n",
    );
    machine.passes(&colors, &["design", "fmt", "design"]);

    let (ok, printed) = machine.promote(&space, &["ideas.light"], &colors, "paint/use.fair", true);

    assert!(
        !ok && printed.contains("would mean something else"),
        "{printed}"
    );
    assert!(
        !Disk::exists(&colors.join("design/paint/use.fair")),
        "{printed}"
    );
}

#[test]
fn a_promote_says_the_ties_that_name_no_file_and_names_no_code_no_layer_writes() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    write(
        &space.join("design/meta/rows.tsv"),
        "ideas.mood\t../code/colors\t\tnone\n",
    );
    let ties = read(&space.join("design/meta/ties.tsv"));
    let mood = read(&space.join("design/meta/ids.tsv"))
        .lines()
        .find(|row| row.ends_with('\t') || row.contains("\tmood\t"))
        .and_then(|row| row.split('\t').next())
        .unwrap()
        .to_owned();
    let deliverable = ties
        .lines()
        .nth(1)
        .and_then(|row| row.split('\t').nth(1))
        .and_then(|file| file.split(':').next())
        .unwrap()
        .to_owned();
    write(
        &space.join("design/meta/ties.tsv"),
        &format!("{ties}{mood}\t{deliverable}\t\tnone\tworker\n"),
    );
    let ties_only = read(&colors.join("design/project.fair"))
        .replace("path = \"..\"", "path = \"..\", ties_only = true");
    write(&colors.join("design/project.fair"), &ties_only);

    let (_, printed) = machine.promote(&space, &ALL, &colors, "moods.fair", false);

    assert!(printed.contains("it names no file"), "{printed}");
    assert!(printed.contains("brings tie pick"), "{printed}");
    assert!(
        printed.contains("a host working on all deliverables would then write nothing"),
        "{printed}"
    );
}

#[test]
fn a_promote_lists_a_page_that_names_a_moved_node_s_section() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    let page = "deliver.page guide { path = \"../docs/guide.md\", covers = { shades } }\n\nsection shades\n\nenum tone =\n  | high\n";
    write(
        &colors.join("design/guide.fair"),
        &format!("# fair\n{page}"),
    );
    machine.passes(&colors, &["design", "fmt", "design"]);

    let (_, printed) = machine.promote(&space, &ALL, &colors, "guide.fair", false);

    assert!(printed.contains("page docs/guide.md"), "{printed}");
}

#[test]
fn a_promote_finds_its_space_from_inside_a_codebase_and_refuses_what_is_no_file_or_space() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();

    let (ok, printed) = machine.promote(
        &space.join("code/colors"),
        &ALL,
        &colors,
        "moods.fair",
        false,
    );
    assert!(ok, "{printed}");

    let (ok, printed) = machine.promote(&space, &ALL, &colors, "moods.txt", false);
    assert!(!ok && printed.contains("is no `.fair` file"), "{printed}");

    let (ok, printed) = machine.promote(&machine.path(""), &ALL, &colors, "moods.fair", false);
    assert!(
        !ok && printed.contains("lies in no git checkout"),
        "{printed}"
    );
}

#[test]
fn a_question_with_braces_and_a_codebase_with_a_hyphen_make_a_space_that_checks() {
    let machine = Machine::new();
    let named = machine.repo(
        "my-app",
        &[(
            "design/project.fair",
            "# fair 1.0\npub enum role =\n  | lead\n",
        )],
    );
    machine.passes(&named, &["design", "fmt", "design"]);
    machine.commit(&named, &[]);
    let into = machine.path("spaces");

    machine.passes(
        &named,
        &[
            "scratch",
            "new",
            "braces",
            "--about",
            "Can {} be {empty}?",
            "--in",
            &text(&into),
        ],
    );

    let space = into.join("braces");
    let settings = read(&space.join("design/meta/settings.toml"));
    assert!(settings.contains("[imports.my_app]"), "{settings}");
    write(
        &space.join("design/idea.fair"),
        "# fair\nuse extra.my_app { role }\n\nfn keep(r: role) → role = r\n",
    );
    machine.passes(&space, &["design", "fmt", "design"]);
    machine.passes(&space, &["check", "design"]);
    let (ok, printed) = machine.promote(&space, &["keep"], &named, "keep.fair", true);
    assert!(ok, "{printed}");
}

#[test]
fn the_list_reads_a_codebase_with_a_space_in_its_name_and_a_source_that_is_a_bare_repository() {
    let machine = Machine::new();
    let spaced = machine.repo("my app", &[("README.md", "a\n")]);
    let origin = machine.plain();
    machine.git(
        &machine.path(""),
        &["clone", "--quiet", "--bare", &text(&origin), "bare.git"],
    );
    machine.git(
        &machine.path("bare.git"),
        &[
            "worktree",
            "add",
            "--quiet",
            &text(&machine.path("tree")),
            "main",
        ],
    );
    machine.git(&machine.path("bare.git"), &["remote", "remove", "origin"]);
    let tree = machine.path("tree");
    machine.passes(
        &machine.path(""),
        &["scratch", "new", "two", &text(&spaced), &text(&tree)],
    );
    let space = machine.path("data/fairbanks/scratch/two");
    // A commit in the space's copy, which landed nowhere.
    let copy = space.join("code/my app");
    machine.commit(&copy, &[("README.md", "b\n")]);

    let printed = machine.passes(&machine.path(""), &["scratch", "list"]);

    assert!(printed.contains("code/my app holds "), "{printed}");
    assert!(printed.contains(", ahead of what landed"), "{printed}");
    // What landed on a bare repository is not known, so nothing is claimed of it.
    let bare = printed
        .lines()
        .find(|line| line.contains("code/bare"))
        .unwrap_or_default();
    assert!(!bare.is_empty() && !bare.contains("landed"), "{printed}");
}

/// Names of two folders that end alike, a word before a dot that is no folder, and a second member of a module the file may bring already.
const ALIKE: &str = "# fair\nuse extra.colors.paint\nuse extra.colors.ink\nuse extra.linux { fs_write }\n\nfn matches(a: paint.shade, b: ink.shade) → bool = a = paint.shade.dark ∧ b = ink.shade.blue\n\nrecord ticket { fee: int }\n\ninterface Desk\n  op Take(ticket) writes input.fee\n\nfn wrote(w: fs_write) → text = w.file\n";

#[test]
fn a_promote_keeps_a_folder_in_a_name_and_every_other_word_before_a_dot() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    write(
        &colors.join("design/ink/ink.fair"),
        "# fair\npub enum shade =\n  | blue\n  | red\n",
    );
    machine.passes(&colors, &["design", "fmt", "design"]);
    machine.commit(&colors, &[]);
    machine.git(
        &space.join("code/colors"),
        &["pull", "--quiet", "origin", "main"],
    );
    write(&space.join("design/ideas/alike.fair"), ALIKE);
    write(
        &space.join("design/ideas/owner.fair"),
        "# fair\nuse extra.linux { peer_cred }\n\nfn owner(c: peer_cred) → int = c.uid\n",
    );
    machine.passes(&space, &["design", "fmt", "design"]);
    machine.passes(&space, &["check", "design"]);
    let (ok, printed) = machine.promote(&space, &["ideas.owner"], &colors, "alike.fair", true);
    assert!(ok, "{printed}");

    let nodes = ["ideas.matches", "ideas.ticket", "ideas.Desk", "ideas.wrote"];
    let (ok, printed) = machine.promote(&space, &nodes, &colors, "alike.fair", true);

    assert!(ok, "{printed}");
    let moved = read(&colors.join("design/alike.fair"));
    assert!(moved.contains("paint.shade.dark"), "{moved}");
    assert!(moved.contains("ink.shade.blue"), "{moved}");
    assert!(moved.contains("writes input.fee"), "{moved}");
    // The second member of the module joins the line the file had.
    assert_eq!(moved.matches("use extra.linux").count(), 1, "{moved}");
    assert!(moved.contains("peer_cred, fs_write"), "{moved}");
    machine.passes(&colors, &["check", "design"]);
}

#[test]
fn a_promote_whose_bare_name_a_binder_would_take_is_refused() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    write(
        &colors.join("design/limits/limits.fair"),
        "# fair\npub const cap: int = 3\n",
    );
    machine.passes(&colors, &["design", "fmt", "design"]);
    machine.commit(&colors, &[]);
    machine.git(
        &space.join("code/colors"),
        &["pull", "--quiet", "origin", "main"],
    );
    write(
        &space.join("design/ideas/within.fair"),
        "# fair\nuse extra.colors.limits\n\nfn raised(xs: list[int]) → list[int] = each cap ∈ xs · cap + limits.cap\n",
    );
    machine.passes(&space, &["design", "fmt", "design"]);
    machine.passes(&space, &["check", "design"]);

    let (ok, printed) = machine.promote(&space, &["ideas.raised"], &colors, "limits/w.fair", true);

    assert!(
        !ok && printed.contains("would mean something else"),
        "{printed}"
    );
}

#[test]
fn the_list_claims_nothing_of_what_landed_on_a_shallow_source() {
    let machine = Machine::new();
    let plain = machine.plain();
    machine.commit(&plain, &[("more", "a\n")]);
    let address = format!("file://{}", text(&plain));
    machine.git(
        &machine.path(""),
        &["clone", "--quiet", "--depth", "1", &address, "shallow"],
    );
    let shallow = machine.path("shallow");
    machine.passes(
        &machine.path(""),
        &["scratch", "new", "thin", &text(&shallow)],
    );

    let printed = machine.passes(&machine.path(""), &["scratch", "list"]);

    assert!(printed.contains("holds "), "{printed}");
    assert!(!printed.contains("landed"), "{printed}");
}

#[test]
fn a_landed_name_keeps_its_meaning_beside_a_binder_spelled_as_its_folder() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    write(
        &space.join("design/ideas/held.fair"),
        "# fair\nuse extra.colors.paint { shade }\n\nfn held(paint: list[shade]) → bool = ∃ one ∈ paint · one = shade.dark\n",
    );
    machine.passes(&space, &["design", "fmt", "design"]);
    machine.passes(&space, &["check", "design"]);

    let (ok, printed) = machine.promote(&space, &["ideas.held"], &colors, "held.fair", true);

    assert!(ok, "{printed}");
    machine.passes(&colors, &["check", "design"]);
}

#[test]
fn a_promote_that_would_take_a_name_from_a_node_of_the_project_is_refused() {
    let machine = Machine::new();
    let (space, colors) = machine.ideas();
    write(
        &colors.join("design/paint/own.fair"),
        "# fair\nfn own(c: color) → color = c\n",
    );
    machine.passes(&colors, &["design", "fmt", "design"]);
    write(
        &space.join("design/other/color.fair"),
        "# fair\nenum color =\n  | blue\n",
    );
    machine.passes(&space, &["design", "fmt", "design"]);
    machine.passes(&space, &["check", "design"]);

    let (ok, printed) = machine.promote(&space, &["other.color"], &colors, "paint/new.fair", true);

    assert!(
        !ok && printed.contains("would mean something else") && printed.contains("paint.own"),
        "{printed}"
    );
    assert!(
        !Disk::exists(&colors.join("design/paint/new.fair")),
        "{printed}"
    );
}
