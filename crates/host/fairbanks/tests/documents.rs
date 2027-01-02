//! The document layer driven through the fake backend: the test writes each
//! section's prose into the worker's workspace and submits it, as a worker
//! would.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use common::{FakeBackend, Plain as _, Taken, TestHost};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_agent::SessionId;
use fair_carry::{NoChange, Said};
use fair_os::Disk;
use fair_protocol::events::Fact;
use fair_protocol::{Caller, Service, calls};

const PROJECT: &str = "# fair 1.0\n";

/// The guide covers the folder `items`, whose nodes are not exported: a
/// section for the folder's own lines, then one for each of its sections.
const GUIDE: &str = "deliver.page guide { path = \"../docs/guide.md\", reach = internals, about = \"A guide for people who keep a list.\", covers = { items } }\n";

const PUB: &str = "# fair\nconst list_label: text = \"A short list of items.\"\n";

const ITEMS: &str = "# fair\nrecord item { title: text }\n\nsection limits\nconst max_items: int = 100\n\nsection stages\nenum item_state = open | done\n";

/// The states section of [`ITEMS`].
const STATES: &str = "\nsection stages\nenum item_state = open | done\n";

const PAGE: &str = "docs/guide.md";

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // The build's own temporary directory, so a run that is killed leaves nothing in the system's.
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "fair-host-documents-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = fair_os::Disk::remove_dir(&dir);
        fair_os::Disk::make_dir(&dir.join("design")).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "--quiet", "-b", "main"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.write("design/project.fair", PROJECT);
        repo.write("design/items/pub.fair", PUB);
        repo.write("design/items/items.fair", ITEMS);
        repo.git(&["add", "."]);
        repo.git(&["commit", "--quiet", "-m", "Start"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        common::git_in(&self.0, args)
    }

    fn write(&self, path: &str, text: &str) {
        common::write_design(&self.0, path, text);
    }

    fn file(&self, path: &str) -> String {
        common::text_of(self.0.join(path)).unwrap()
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        let options = common::options(backend.index(), false);
        TestHost::new(
            common::background(&self.0, backend, options).unwrap(),
            &self.0,
        )
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fair_os::Disk::remove_dir(&self.0);
    }
}

/// The workers with a task, each with its workspace and whether it is the
/// document layer's.
fn busy(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> Vec<(SessionId, PathBuf, bool)> {
    backend
        .launched()
        .into_iter()
        .filter(|(id, _, _)| {
            host.status(calls::Status {})
                .crew
                .iter()
                .any(|w| w.session == *id && w.task.is_some())
        })
        .map(|(id, l, _)| {
            let document = common::workers_of(host, backend, "document")
                .iter()
                .any(|(worker, _)| *worker == id);
            (id, backend.worktree(&repo.0, l.name()), document)
        })
        .collect()
}

/// The document worker with a task, its workspace and its brief.
fn document_task(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
) -> (SessionId, PathBuf, String) {
    let (id, dir, _) = (busy(repo, backend, host).into_iter())
        .find(|(_, _, document)| *document)
        .expect("a document task");
    let brief = host
        .brief(&Caller::worker(&id), calls::Brief {})
        .unwrap()
        .as_str();
    (id, dir, brief)
}

/// Says no change is left, since only the document layer runs.
fn settle(repo: &Repo, backend: &FakeBackend, host: &TestHost) {
    let busy = busy(repo, backend, host);
    assert!(busy.is_empty(), "{busy:?}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

/// The page as a worker writes it, with the given text for the limits and
/// the states.
fn page(limits: &str, states: &str) -> String {
    format!(
        "# Guide\n\nHow to keep a list.\n\n## Items\n\nA short list of items.\n\n## Limits\n\n{limits}\n\n## Stages\n\n{states}\n"
    )
}

/// The page with its first wording.
fn first_page() -> String {
    page(
        "A list holds at most 100 items.",
        "An item is open or done.",
    )
}

/// Writes the page into a workspace, as a worker does.
fn write_page(dir: &Path, text: &str) {
    fair_os::Disk::make_dir(&dir.join("docs")).unwrap();
    common::write(dir.join(PAGE), text);
}

/// Declares the guide, and returns its document task.
fn guide_task(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> (SessionId, PathBuf, String) {
    repo.write("design/project.fair", &format!("{PROJECT}{GUIDE}"));
    host.poke();
    document_task(repo, backend, host)
}

/// Approves an open editorial polish critic task (`Editorial review of documentation`) with zero findings.
fn approve_editorial_critic(repo: &Repo, backend: &FakeBackend, host: &TestHost) {
    for _ in 0..4 {
        let Some((worker, _, _)) = busy(repo, backend, host)
            .into_iter()
            .find(|(_, _, document)| *document)
        else {
            break;
        };
        let brief = host
            .brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap()
            .as_str();
        if !brief.contains("Editorial review of documentation") {
            break;
        }
        assert_eq!(host.done(&worker, "clean").unwrap(), Taken::default());
    }
}

/// Declares the guide and has its worker write `written`, then approves the default editorial polish pass.
fn land_guide(repo: &Repo, backend: &FakeBackend, host: &TestHost, written: &str) {
    let (worker, dir, _) = guide_task(repo, backend, host);
    write_page(&dir, written);
    assert_eq!(host.done(&worker, "guide").unwrap(), Taken::default());
    approve_editorial_critic(repo, backend, host);
    assert_eq!(repo.file(PAGE), written);
}

/// A page's path in the design is read from the design folder, though a worker that reads it from its file's own folder takes it as a path under the design folder.
#[test]
fn a_documents_brief_names_its_page_by_its_repository_path() {
    let repo = Repo::new("page-path");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let (_, _, brief) = guide_task(&repo, &backend, &host);
    assert!(
        brief.contains(
            "Write the documentation page in `docs/guide.md` from the top of your workspace"
        ),
        "{brief}"
    );
    assert_eq!(brief.matches("docs/guide.md").count(), 1, "{brief}");
}

/// A page whose path lies in a folder the host keeps, the shared folder or the design folder, is an error of the design check on its declaration, and the host plans it no task; the same page at the repository's top checks clean, and its task's page lands.
#[test]
fn a_page_whose_path_lies_in_a_kept_folder_is_a_finding_and_plans_nothing() {
    for (path, fields, kept) in [
        ("../.fair/guide.md", "", true),
        ("../.fair/guide.md", ", ephemeral = true", true),
        ("guide.md", "", true),
        ("guide.md", ", ephemeral = true", true),
        ("../guide.md", "", false),
    ] {
        let repo = Repo::new("keptpath");
        let backend = FakeBackend::new();
        let host = repo.start(&backend);
        let guide = GUIDE
            .replace("../docs/guide.md", path)
            .replace(" }\n", &format!("{fields} }}\n"));
        repo.write("design/project.fair", &format!("{PROJECT}{guide}"));
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        command.args(["check", "-C"]).arg(&repo.0).arg("design");
        let ran = common::ran(command);
        let out = common::out_of(&ran);
        host.poke();
        let planned = busy(&repo, &backend, &host);
        if kept {
            let found = (out.lines()).any(|line| {
                line.starts_with("error[deliver.path]")
                    && line.contains("project.fair:2")
                    && line.contains("guide")
                    && line.contains(path)
                    && line.contains("design/")
                    && line.contains(".fair/")
            });
            assert!(
                ran.by().verdict().failed() && found && planned.is_empty(),
                "{path}{fields}: {out}\nplanned: {planned:?}"
            );
            assert_eq!(
                host.status(calls::Status {}).slot.change,
                None,
                "{path}{fields}"
            );
        } else {
            assert!(ran.by().verdict().passed(), "{path}: {out}");
            let (worker, dir, _) = document_task(&repo, &backend, &host);
            let page = path.strip_prefix("../").unwrap();
            Disk::make_dir(dir.join(page).parent().unwrap()).unwrap();
            common::write(dir.join(page), &first_page());
            assert_eq!(
                host.done(&worker, "guide").unwrap(),
                Taken::default(),
                "{path}"
            );
            approve_editorial_critic(&repo, &backend, &host);
            assert_eq!(repo.file(page), first_page(), "{path}");
        }
    }
}

/// A `deliver.verify` whose path lies in a folder the host keeps fails `check design` with a `deliver.path` finding naming the declaration and where a path may lie, and the host plans no task; the same declaration at the repository's top, or an ephemeral plain folder strictly under the host's own folder, checks clean.
#[test]
fn a_verify_deliverable_in_a_kept_folder_is_a_finding_and_plans_nothing() {
    let machine = "# fair\nenum st = open | done\nenum ev = go\nrecord r { st: st }\nmachine m over r.st on ev initial open terminal done otherwise refuse\n  open on go → done\n";
    for (path, fields, kept) in [
        ("../.fair/verify", "", true),
        ("../.fair", ", ephemeral = true", true),
        ("verify", "", true),
        ("verify", ", ephemeral = true", true),
        ("../verify", "", false),
        ("..", "", false),
        ("../.fair/verify", ", ephemeral = true", false),
    ] {
        let repo = Repo::new("keptverify");
        let backend = FakeBackend::new();
        let host = repo.start(&backend);
        repo.write("design/items/machine.fair", machine);
        let verify = format!(
            "deliver.verify spec {{ path = \"{path}\", reach = internals, covers = {{ items.m }}{fields} }}\n"
        );
        repo.write("design/project.fair", &format!("{PROJECT}{verify}"));
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        command.args(["check", "-C"]).arg(&repo.0).arg("design");
        let ran = common::ran(command);
        let out = common::out_of(&ran);
        host.poke();
        host.arc().drained();
        let planned = busy(&repo, &backend, &host);
        if kept {
            let found = (out.lines()).any(|line| {
                line.starts_with("error[deliver.path]")
                    && line.contains("project.fair:2")
                    && line.contains("spec")
                    && line.contains(path)
                    && line.contains("design/")
                    && line.contains(".fair/")
            });
            assert!(
                ran.by().verdict().failed() && found && planned.is_empty(),
                "{path}{fields}: {out}\nplanned: {planned:?}"
            );
            assert_eq!(
                host.status(calls::Status {}).slot.change,
                None,
                "{path}{fields}"
            );
        } else {
            assert!(ran.by().verdict().passed(), "{path}{fields}: {out}");
        }
    }
}

#[test]
fn a_document_is_written_by_section_and_an_edit_rewrites_only_its_section() {
    let repo = Repo::new("sections");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);

    // No transform lays the page out, and the worker writes every section.
    let (worker, dir, brief) = guide_task(&repo, &backend, &host);
    for part in [
        "in `docs/guide.md`",
        "- Page head",
        "Section `items` (covers `items.item`, `items.list_label`)",
        "Section `limits` (covers `items.max_items`)",
        "Section `stages` (covers `items.item_state`)",
    ] {
        assert!(brief.contains(part), "{part} missing from {brief}");
    }
    assert!(!Disk::exists(&dir.join(PAGE)));
    write_page(&dir, &first_page());
    assert_eq!(host.done(&worker, "guide").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    assert_eq!(repo.file(PAGE), first_page());

    // An edit to the states section plans that section alone.
    repo.write(
        "design/items/items.fair",
        &ITEMS.replace("open | done", "open | done | dropped"),
    );
    host.poke();
    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    assert!(brief.contains("Section `Stages`"), "{brief}");
    assert!(brief.contains("currently under `## Stages`"), "{brief}");
    assert!(
        brief.contains("Changed items: `items.item_state`"),
        "{brief}"
    );
    assert!(
        brief.contains("enum item_state = open | done | dropped"),
        "{brief}"
    );
    assert!(!brief.contains("Section `Limits`"), "{brief}");
    assert!(!brief.contains("- Page head"), "{brief}");
    let wide = page(
        "A list holds up to 100 items.",
        "An item is open, done or dropped.",
    );
    // A result that rewrites another task's section goes back to its worker.
    common::write(dir.join(PAGE), &wide);
    let refused = host.done(&worker, "states").unwrap_err().to_string();
    assert!(
        refused.contains("section `Limits` is not this task's"),
        "{refused}"
    );
    let states = page(
        "A list holds at most 100 items.",
        "An item is open, done or dropped.",
    );
    common::write(dir.join(PAGE), &states);
    assert_eq!(host.done(&worker, "states").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    assert_eq!(repo.file(PAGE), states);

    // A run scoped to the page writes every section of it again.
    host.run(&[], &[PAGE.to_owned()], None).unwrap();
    let (worker, _, brief) = document_task(&repo, &backend, &host);
    for part in [
        "- Page head",
        "Section `Items`",
        "Section `Limits`",
        "Section `Stages`",
    ] {
        assert!(brief.contains(part), "{part} missing from {brief}");
    }
    assert_eq!(host.done(&worker, "kept").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    assert_eq!(repo.file(PAGE), states);
}

#[test]
fn a_project_whose_crates_only_ties_read_runs_no_code_index() {
    let repo = Repo::new("tiesonly");
    repo.write("native/limit.cpp", "int limit() { return 3; }\n");
    repo.write(
        "design/native/native.fair",
        "# fair\nvia deliver.code { path = \"../../native\", ties_only = true }\nconst limit: int = 3\n",
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Add native code"]);
    let backend = FakeBackend::new();
    // An index run would fail as a Rust indexer does over code with no Cargo manifest.
    backend.fail_code_index("Error: no projects");
    let host = repo.start(&backend);

    guide_task(&repo, &backend, &host);
    let events = host.events(calls::Events { since: None });
    assert!(
        events
            .iter()
            .all(|e| !matches!(e.fact(), Fact::Faulted { .. })),
        "{events:?}"
    );
}

#[test]
fn a_one_line_page_edit_stales_its_section_alone() {
    let repo = Repo::new("onesection");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());

    let edited = first_page().replace("An item is open or done.", "Each item is open or done.");
    repo.write(PAGE, &edited);
    host.poke();
    // The carry back reads the edited page whole, and judges the section the edit is in.
    let (worker, _, brief) = document_task(&repo, &backend, &host);
    assert!(brief.contains("A person edited `docs/guide.md`"), "{brief}");
    assert!(brief.contains("- section `Stages`"), "{brief}");
    for other in ["- section `Limits`", "- section `Items`"] {
        assert!(!brief.contains(other), "{other} in {brief}");
    }

    // A rewording that means the same changes no design, so nothing lands and the page keeps it.
    assert_eq!(host.done(&worker, "same").unwrap(), Taken::default());
    settle(&repo, &backend, &host);
    assert_eq!(repo.file(PAGE), edited);
    assert!(
        host.status(calls::Status {}).slot.stale.is_empty(),
        "{:?}",
        host.status(calls::Status {}).slot.stale
    );
}

/// An upstream design edit's page lands with the edit as its cause, and an
/// undo of the change takes the page and its record back.
#[test]
fn an_upstream_edit_lands_its_page_with_its_cause_and_undo_takes_it_back() {
    let repo = Repo::new("followup");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());
    let guide = repo.git(&["rev-parse", &format!("HEAD:{PAGE}")]);
    let carry = repo.file(".fair/carry");
    repo.write("design/items/items.fair", &ITEMS.replace("= 100", "= 50"));
    repo.git(&[
        "-c",
        "user.name=Ann",
        "-c",
        "user.email=ann@example.com",
        "commit",
        "--quiet",
        "-am",
        "Lower the cap",
    ]);
    let ann = repo.git(&["rev-parse", "HEAD"]);
    host.look();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let (worker, dir, _) = document_task(&repo, &backend, &host);
    let written = page("A list holds at most 50 items.", "An item is open or done.");
    common::write(dir.join(PAGE), &written);
    assert_eq!(host.done(&worker, "the cap").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);

    let landed = repo.git(&["log", "--format=%B", "-1", "HEAD"]);
    assert!(landed.contains("the cap"), "{landed}");
    assert!(landed.contains(&format!("Fair-Cause: {ann}")), "{landed}");
    assert_eq!(repo.file(PAGE), written);
    assert!(
        host.status(calls::Status {}).slot.stale.is_empty(),
        "{:?}",
        host.status(calls::Status {}).slot.stale
    );

    host.undo(calls::Undo { change }).unwrap();
    assert_eq!(repo.git(&["rev-parse", &format!("HEAD:{PAGE}")]), guide);
    assert_eq!(repo.file(".fair/carry"), carry);
}

/// Has each worker of a folder's change write what its brief asks for: the plan `plan`, or each of `pages` the brief names.
fn write_folder(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    plan: &str,
    pages: &[(&str, &str)],
) {
    for _ in 0..8 {
        for (worker, dir, _) in busy(repo, backend, host) {
            let brief = host
                .brief(&Caller::worker(&worker), calls::Brief {})
                .unwrap()
                .as_str();
            if brief.contains("Plan the reader-first Markdown documentation tree") {
                let saved = (brief.split('`')).find(|word| word.ends_with("plan.json"));
                common::write(dir.join(saved.unwrap()), plan);
            }
            for (path, text) in pages {
                if brief.contains(&format!("- `{path}` (")) {
                    Disk::make_dir(&dir.join("docs")).unwrap();
                    common::write(dir.join(path), text);
                }
            }
            assert_eq!(host.done(&worker, "handbook").unwrap(), Taken::default());
        }
    }
    settle(repo, backend, host);
}

/// A page a person keeps in a folder that a docs target writes stands through every land of the folder, and a page the target wrote goes once the plan leaves it out.
#[test]
fn a_persons_page_in_a_docs_folder_stands_and_a_page_the_plan_drops_goes() {
    let repo = Repo::new("persons-page");
    let mine = "# Mine\n\nA page I wrote.\n";
    repo.write("docs/mine.md", mine);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "My page"]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let index = "# Handbook\n\n## Contents\n\nAll of it.\n";
    let limits = "# Limits\n\n## Limits\n\nA list holds at most 100 items.\n";
    let pages = [("docs/README.md", index), ("docs/limits.md", limits)];
    let plan = |repo: &Repo, topic: bool| {
        let ids = repo.file("design/meta/ids.tsv");
        let key = |name: &str| {
            let row = (ids.lines()).find(|row| row.split('\t').any(|cell| cell == name));
            format!("\"{}\"", row.unwrap().split('\t').next().unwrap())
        };
        let section = |id: &str, heading: &str, items: &[&str]| {
            let items: Vec<String> = items.iter().map(|name| key(name)).collect();
            format!(
                r#"{{"id":"{id}","heading":"{heading}","items":[{}]}}"#,
                items.join(",")
            )
        };
        let contents = section(
            "contents",
            "Contents",
            &["list_label", "item", "max_items", "item_state"],
        );
        let topic = topic.then(|| {
            format!(
                r#",{{"file":"limits.md","title":"Limits","sections":[{}]}}"#,
                section("limits", "Limits", &["max_items"])
            )
        });
        format!(
            r#"{{"pages":[{{"file":"README.md","title":"Handbook","is_index":true,"sections":[{contents}]}}{}]}}"#,
            topic.unwrap_or_default()
        )
    };

    let handbook = "deliver.page handbook { path = \"../docs\", reach = internals, polish = false, covers = { items } }\n";
    repo.write("design/project.fair", &format!("{PROJECT}{handbook}"));
    host.poke();
    write_folder(&repo, &backend, &host, &plan(&repo, true), &pages);
    assert_eq!(repo.file("docs/limits.md"), limits);
    assert_eq!(repo.file("docs/mine.md"), mine);

    // A new purpose has the folder planned again, and this plan leaves the topic page out.
    let restated = handbook.replace("polish", "about = \"The list.\", polish");
    repo.write("design/project.fair", &format!("{PROJECT}{restated}"));
    host.poke();
    write_folder(&repo, &backend, &host, &plan(&repo, false), &pages);
    assert!(!fair_os::Disk::is_file(&repo.0.join("docs/limits.md")));
    assert_eq!(repo.file("docs/README.md"), index);
    assert_eq!(repo.file("docs/mine.md"), mine);
}

/// A project with the guide and the notes, which cover the limits; its
/// settings, the design's `meta/settings.toml`, make it tooled.
fn tooled_project() -> String {
    format!(
        "{PROJECT}{GUIDE}deliver.page notes {{ path = \"../docs/notes.md\", reach = internals, covers = {{ items.limits }} }}\n"
    )
}

/// A tooled job on a branch that tracks the `tracked` pages, with its design
/// laid beside them.
fn tooled_job(name: &str, backend: &FakeBackend, tracked: &[&str]) -> (Repo, TestHost) {
    let repo = Repo::new(name);
    repo.git(&["rm", "--quiet", "-r", "design"]);
    fair_os::Disk::make_dir(&repo.0.join("docs")).unwrap();
    for path in tracked {
        repo.write(path, &page("A list holds at most 100.", "Open or done."));
    }
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "No design"]);
    repo.git(&["switch", "--quiet", "-c", "job"]);
    repo.write("design/project.fair", &tooled_project());
    repo.write("design/meta/settings.toml", "mode = \"tooled\"\n");
    repo.write("design/items/pub.fair", PUB);
    repo.write("design/items/items.fair", ITEMS);
    let host = repo.start(backend);
    (repo, host)
}

/// The one job design branch of a repository.
fn job_design(repo: &Repo) -> String {
    repo.git(&[
        "for-each-ref",
        "--format=%(refname)",
        "refs/fair/design/jobs/",
    ])
}

/// A design edit plans a document task on the tracked page it reaches, and
/// leaves the one it does not reach as it was.
#[test]
fn a_design_edit_plans_no_document_task_on_a_tracked_page_it_does_not_reach() {
    let backend = FakeBackend::new();
    let (repo, host) = tooled_job(
        "toolednotreached",
        &backend,
        &["docs/guide.md", "docs/notes.md"],
    );
    let notes = repo.git(&["rev-parse", "HEAD:docs/notes.md"]);
    // A started host looks at once, as `Jobs::start` does.
    host.look();

    repo.write("design/items/pub.fair", &PUB.replace("A short", "A brief"));
    host.commit_local(&["design/items/pub.fair"]).unwrap();
    host.look();
    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    assert!(brief.contains("in `docs/guide.md`"), "{brief}");
    assert!(brief.contains("Section `Items`"), "{brief}");
    assert!(!brief.contains("Section `Limits`"), "{brief}");
    assert!(
        !brief.contains("Write the documentation page in `docs/notes.md`"),
        "{brief}"
    );
    let written = page("A list holds at most 100.", "Open or done.").replace("short", "brief");
    write_page(&dir, &written);
    assert_eq!(host.done(&worker, "guide").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);

    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(
        repo.git(&["show", "HEAD:docs/guide.md"]),
        written.trim_end()
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD:docs/notes.md"]), notes);
}

/// A person adds a node, their formatter mints its row into the checkout's
/// ids table and writes the file, and they commit the `.fair` file alone: the
/// job lands the row with the formatter's key, git refuses nothing, and the
/// edit is carried.
#[test]
fn a_tooled_jobs_ids_land_takes_the_row_a_formatter_minted_into_the_checkout() {
    let backend = FakeBackend::new();
    let (repo, host) = tooled_job("tooledminted", &backend, &[PAGE, "docs/notes.md"]);
    host.look();

    // The row is minted over the file as written, which the formatter then writes as fmt does.
    let hint = "const list_hint: text = \"Keep it short.\"\n";
    let unformatted = hint.replace("= ", "=  ");
    repo.write("design/items/pub.fair", &format!("{PUB}{unformatted}"));
    common::write(
        repo.0.join("design/items/pub.fair"),
        &format!("{PUB}{hint}"),
    );
    host.commit_local(&["design/items/pub.fair"]).unwrap();
    host.look();

    let events = host.events(calls::Events { since: None });
    let refused = (events.iter()).any(|e| matches!(e.fact(), Fact::Engine(Said::Refused { .. })));
    assert!(!refused, "{events:?}");
    let ids = "design/meta/ids.tsv";
    let landed = repo.git(&["show", &format!("{}:{ids}", job_design(&repo))]);
    assert_eq!(landed, repo.file(ids).trim_end(), "{events:?}");
    assert!(landed.contains("\tlist_hint\t"), "{landed}");
    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    assert!(brief.contains("list_hint"), "{brief}");
    let written = page("A list holds at most 100.", "Open or done.");
    write_page(
        &dir,
        &written.replace("of items.", "of items. Keep it short."),
    );
    assert_eq!(host.done(&worker, "hint").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

/// A page the job branch does not track is generated: it lands on the job's
/// design branch alone, and the exclude file hides it.
#[test]
fn a_generated_doc_stays_out_of_the_job_branch() {
    let backend = FakeBackend::new();
    let (repo, host) = tooled_job("toolednew", &backend, &[]);
    repo.write("design/items/pub.fair", &PUB.replace("A short", "A brief"));
    host.commit_local(&["design/items/pub.fair"]).unwrap();
    host.look();
    let written = first_page().replace("A short", "A brief");
    while host.status(calls::Status {}).slot.change.is_some() {
        for (worker, dir, _) in busy(&repo, &backend, &host) {
            let brief = host
                .brief(&Caller::worker(&worker), calls::Brief {})
                .unwrap()
                .as_str();
            if !brief.contains("Editorial review of documentation") {
                for page in ["docs/guide.md", "docs/notes.md"] {
                    if brief.contains(&format!("in `{page}`")) {
                        fair_os::Disk::make_dir(&dir.join("docs")).unwrap();
                        common::write(dir.join(page), &written);
                    }
                }
            }
            assert_eq!(host.done(&worker, "guide").unwrap(), Taken::default());
        }
    }

    let shared = repo.git(&["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(!shared.contains("docs/"), "{shared}");
    let local = repo.git(&["ls-tree", "-r", "--name-only", &job_design(&repo)]);
    assert!(local.contains(PAGE), "{local}");
    assert_eq!(repo.file(PAGE), written);
    assert!(repo.file(".git/info/exclude").contains("/docs/guide.md"));
    assert_eq!(repo.git(&["status", "--porcelain", "--", "docs"]), "");
}

/// A folder the design starts to keep local after the job opened, once a
/// land wrote it and the exclude file hides it, still yields a worker's new
/// file in it: the result holds the file, which lies outside the task's grant.
#[test]
fn a_workers_new_file_in_a_folder_the_design_keeps_local_since_the_job_opened_reaches_its_result() {
    let backend = FakeBackend::new();
    let (repo, host) = tooled_job("tooledfolder", &backend, &[PAGE, "docs/notes.md"]);
    host.look();
    // The design gains a verification folder, which its oracle writes and the land keeps local.
    repo.write(
        "design/calc/calc.fair",
        "# fair\npub fn cap(x: int) → int = x + 10\n",
    );
    let verify =
        "deliver.verify spec { path = \"../verify\", reach = internals, covers = { calc } }\n";
    repo.write(
        "design/project.fair",
        &format!("{}{verify}", tooled_project()),
    );
    // The write minted the new nodes' rows in the ids table, which the commit takes with them.
    host.commit_local(&[
        "design/project.fair",
        "design/calc/calc.fair",
        "design/meta/ids.tsv",
    ])
    .unwrap();
    host.look();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let exclude = repo.file(".git/info/exclude");
    assert!(exclude.lines().any(|line| line == "/verify"), "{exclude}");
    let local = repo.git(&["ls-tree", "-r", "--name-only", &job_design(&repo)]);
    assert!(local.contains("verify/"), "{local}");

    repo.write("design/items/pub.fair", &PUB.replace("A short", "A brief"));
    host.commit_local(&["design/items/pub.fair"]).unwrap();
    host.look();
    let (worker, dir, _) = document_task(&repo, &backend, &host);
    let written = page("A list holds at most 100.", "Open or done.").replace("short", "brief");
    write_page(&dir, &written);
    common::write(dir.join("verify/extra.txt"), "extra\n");
    let refused = host.done(&worker, "guide").unwrap_err().to_string();
    assert!(refused.contains("verify/extra.txt"), "{refused}");
}

#[test]
fn a_design_file_that_does_not_read_plans_nothing_and_its_fix_carries_nothing() {
    let repo = Repo::new("unread");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());
    let before = repo.file(".fair/carry");
    let from = host.newest();
    let edit = |host: &TestHost, text: &str| {
        common::write(repo.0.join("design/items/items.fair"), text);
        repo.git(&["commit", "--quiet", "-am", "Edit"]);
        host.look();
        assert_eq!(host.status(calls::Status {}).slot.change, None);
        assert_eq!(repo.file(".fair/carry"), before);
        assert_eq!(repo.file(PAGE), first_page());
    };
    // Its nodes would read as removed, so no section is taken out and the finding names the file.
    edit(&host, "not compact\n");
    let unread = host.events(calls::Events { since: from });
    assert!(
        unread.iter().any(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Unplanned(NoChange::Unread(files)))
                if files.iter().any(|f| f.to_string().contains("items/items.fair"))
        )),
        "{unread:?}"
    );

    // Once it reads again, what it says was carried already.
    edit(&host, ITEMS);
}

#[test]
fn a_set_aside_document_run_whose_doc_values_commits_removed_is_dropped_with_a_notice() {
    let repo = Repo::new("droppedrun");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());
    host.run(&["document".to_owned()], &[], None).unwrap();
    document_task(&repo, &backend, &host);
    repo.write("design/project.fair", PROJECT);
    repo.git(&["rm", "--quiet", PAGE]);
    repo.git(&["commit", "--quiet", "-am", "Drop the guide"]);
    let from = host.newest();
    // The task writes the page the commit removed, so the host sets it aside rather than drop the commit's work.
    host.poke();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let events = host.events(calls::Events { since: from });
    assert!(
        events
            .iter()
            .all(|e| !matches!(e.fact(), Fact::Faulted { .. } | Fact::Stalled { .. })),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::SetAside(_)))),
        "{events:?}"
    );
    // The run is not asked again over a project with no unit of it, so the page stays removed.
    assert!(!Disk::exists(&repo.0.join(PAGE)));
    let table = common::text_of(repo.0.join("design/meta/ties.tsv")).unwrap_or_default();
    assert!(!table.contains("\tpage\t"), "{table}");
}

#[test]
fn a_removed_doc_value_takes_its_page_and_its_page_rows_away() {
    let repo = Repo::new("removed");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());
    let ties = "design/meta/ties.tsv";
    let pages = |table: &str| table.lines().filter(|l| l.contains("\tpage\t")).count();
    assert!(pages(&repo.file(ties)) > 0, "{}", repo.file(ties));
    repo.write("design/project.fair", PROJECT);
    host.poke();
    let landed = repo.git(&["show", "--name-status", "--format=%s", "HEAD"]);
    assert!(landed.contains(&format!("D\t{PAGE}")), "{landed}");
    let table = common::text_of(repo.0.join(ties)).unwrap_or_default();
    assert_eq!(pages(&table), 0, "{table}");
}

#[test]
fn a_removed_section_is_named_and_a_persons_own_section_is_not_told_to_go() {
    let repo = Repo::new("removedsection");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let written = format!("{}\n## Getting help\n\nAsk on the list.\n", first_page());
    land_guide(&repo, &backend, &host, &written);
    repo.write("design/items/items.fair", &ITEMS.replace(STATES, ""));
    host.poke();
    let (_, _, brief) = document_task(&repo, &backend, &host);
    assert!(brief.contains("- Page head"), "{brief}");
    assert_eq!(
        brief
            .matches("Remove sections whose `.fair` items were deleted: `Stages`.")
            .count(),
        1,
        "{brief}"
    );
    assert!(!brief.contains("Getting help"), "{brief}");
    assert!(
        brief.contains("Keep any person-added sections intact."),
        "{brief}"
    );
}

#[test]
fn a_carry_back_that_removes_a_section_drops_its_carry_record_part() {
    let repo = Repo::new("backprune");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());
    let states = format!("\tsec-{}\t", common::id_of(&repo.0, "item_state"));
    let parts = || {
        repo.git(&["show", "HEAD:.fair/carry"])
            .lines()
            .filter(|l| l.starts_with("part\t") && l.contains("/document\t") && l.contains(&states))
            .count()
    };
    assert_eq!(parts(), 1);
    let rough = first_page().replace("An item is open or done.", "TODO no states");
    repo.write(PAGE, &rough);
    host.poke();
    let (worker, dir, _) = document_task(&repo, &backend, &host);
    common::write_design(&dir, "design/items/items.fair", &ITEMS.replace(STATES, ""));
    assert_eq!(host.done(&worker, "no states").unwrap(), Taken::default());
    let landed = repo.git(&["log", "--format=%s", "-1"]);
    assert!(
        landed.starts_with("Carry back hand edits in c2"),
        "{landed}"
    );
    assert_eq!(parts(), 0);
}

#[test]
fn a_rough_hand_edit_to_a_page_carries_back_and_the_page_is_written_again() {
    let repo = Repo::new("back");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());
    let rough = first_page()
        .replace(
            "A list holds at most 100 items.",
            "No list holds more than 100 items.",
        )
        .replace(
            "An item is open or done.",
            "An item is open or done.\n\nTODO archived state for old items",
        );
    repo.write(PAGE, &rough);
    host.poke();
    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    assert!(
        brief.contains("+TODO archived state for old items"),
        "{brief}"
    );
    assert!(
        brief.contains("- section `Stages`: `items.item_state`"),
        "{brief}"
    );
    common::write_design(
        &dir,
        "design/items/items.fair",
        &ITEMS.replace("open | done", "open | done | archived"),
    );
    assert_eq!(host.done(&worker, "archived").unwrap(), Taken::default());
    let landed = repo.git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(
        landed.starts_with("Carry back hand edits in c2"),
        "{landed}"
    );
    assert!(host.continue_blast());
    // The cascade writes the section whose design the carry back changed, and keeps the person's rewording of the other.
    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    for part in [
        "Section `Stages`",
        "Changed items: `items.item_state`",
        "keep standing wording close to verbatim",
    ] {
        assert!(brief.contains(part), "{part} missing from {brief}");
    }
    assert!(!brief.contains("Section `Limits`"), "{brief}");
    assert_eq!(common::text_of(dir.join(PAGE)).unwrap(), rough);
    let finished = rough.replace(
        "An item is open or done.\n\nTODO archived state for old items",
        "An item is open, done or archived. An old item is archived.",
    );
    common::write(dir.join(PAGE), &finished);
    assert_eq!(host.done(&worker, "archived").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    let landed = repo.git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(landed.starts_with("Cascade design edits in c3"), "{landed}");
    assert_eq!(repo.file(PAGE), finished);
}

#[test]
fn a_standing_cascade_opens_a_doc_behind_row_on_a_tracked_page_and_apply_updates_it() {
    let backend = FakeBackend::new();
    let (repo, host) = tooled_job("standingbehind", &backend, &[PAGE, "docs/notes.md"]);
    host.look();
    let notes_before = repo.git(&["show", "HEAD:docs/notes.md"]);

    // An upstream author edits docs/guide.md, carrying back to design/items/items.fair.
    let edited_guide = page("A list holds at most 50.", "Open or done.");
    repo.write(PAGE, &edited_guide);
    repo.git(&[
        "-c",
        "user.name=Ann",
        "-c",
        "user.email=ann@example.com",
        "commit",
        "--quiet",
        "-am",
        "Lower limit in guide",
    ]);
    host.look();

    let (worker, dir, _) = document_task(&repo, &backend, &host);
    common::write_design(
        &dir,
        "design/items/items.fair",
        &ITEMS.replace("= 100", "= 50"),
    );
    assert_eq!(host.done(&worker, "50").unwrap(), Taken::default());
    host.arc().drained();

    // The standing cascade plans no task on tracked docs/notes.md, lands, and opens a doc-behind row.
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.git(&["show", "HEAD:docs/notes.md"]), notes_before);
    let rows = host.rows(0).rows;
    let behind = rows
        .iter()
        .find(|row| row.id().to_string().contains("doc-behind"))
        .unwrap_or_else(|| panic!("expected doc-behind row, got: {rows:?}"));

    // Applying the doc-behind row runs the document layer on docs/notes.md and closes the row.
    host.apply(&behind.id().to_string()).unwrap();
    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    assert!(brief.contains("docs/notes.md"), "{brief}");
    // The page covers the limits alone, so its other sections are a person's and stay.
    let updated_notes = page("A list holds at most 50.", "Open or done.");
    common::write(dir.join("docs/notes.md"), &updated_notes);
    assert_eq!(host.done(&worker, "50").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    host.arc().drained();

    assert_eq!(
        repo.git(&["show", "HEAD:docs/notes.md"]),
        updated_notes.trim_end()
    );
    assert!(
        host.rows(0)
            .rows
            .iter()
            .all(|row| !row.id().to_string().contains("doc-behind")),
        "{:?}",
        host.rows(0).rows
    );
}

/// What `design render DIR NAMES --view doc` prints over the repository's design, with no host.
fn doc_view(repo: &Repo, names: &[&str]) -> String {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    command
        .args(["design", "render"])
        .arg(repo.0.join("design"));
    command.args(names).args(["--view", "doc"]);
    common::out_of(&common::ran(command))
}

#[test]
fn the_doc_view_prints_the_outline_sections_a_land_writes() {
    let repo = Repo::new("docview");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_guide(&repo, &backend, &host, &first_page());
    let guide = common::id_of(&repo.0, "guide");
    let outline = repo.file(&format!(".fair/docs/{guide}/document/outline.md"));

    // The page's own node names every section, under the headings the land placed.
    assert_eq!(
        doc_view(&repo, &["guide"]),
        format!("== {PAGE}\n{}\n", outline.trim_end())
    );
    // A folder names the section of its own lines, and a node the section that states it.
    let shown = doc_view(&repo, &["items", "items.item_state"]);
    assert!(
        shown.contains("## Items\n") && shown.contains("## Stages\n"),
        "{shown}"
    );
    assert!(!shown.contains("## Limits"), "{shown}");
    // A node no page covers is named as such.
    repo.write(
        "design/spare/spare.fair",
        "# fair\nconst spare_slots: int = 2\n",
    );
    let shown = doc_view(&repo, &["spare.spare_slots"]);
    assert_eq!(shown, "`spare.spare_slots`: no outline states it\n");
}

/// A machine whose one step breaks its `must` rule.
const LAMPS_BREAK: &str = "# fair\nenum power = off | `on`\nenum press = flip\nrecord lamp { power: power, lit: bool }\nmachine lamps over lamp.power on press initial off otherwise refuse\n  off on flip → `on`\n  `on` on flip → off\n  rule lit_when_on must when power = `on` then lit\n";

/// The same machine, whose step lights the lamp so its rule holds.
const LAMPS_HOLD: &str = "# fair\nenum power = off | `on`\nenum press = flip\nrecord lamp { power: power, lit: bool }\nmachine lamps over lamp.power on press initial off otherwise refuse\n  off on flip → `on` do light\n  `on` on flip → off\n  rule lit_when_on must when power = `on` then lit\neffect light writes lit\n  rule lights must then lit' := true\n";

/// The finding line the broken rule gives.
const BREAKS: &str = "error[steps.breaks]";

/// Declares the guide with its `findings` field.
fn show_findings(repo: &Repo) {
    let guide = GUIDE.replace(
        "covers = { items } }",
        "covers = { items }, findings = { steps.breaks } }",
    );
    repo.write("design/project.fair", &format!("{PROJECT}{guide}"));
}

/// Has each document task that stands write the page as `text` says (approving editorial polish critics) and land.
fn carry_page(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) -> Vec<String> {
    let mut briefs = Vec::new();
    for _ in 0..8 {
        host.poke();
        if !busy(repo, backend, host)
            .iter()
            .any(|(_, _, document)| *document)
        {
            break;
        }
        let (worker, dir, brief) = document_task(repo, backend, host);
        if !brief.contains("Editorial review of documentation") {
            briefs.push(brief);
            write_page(&dir, text);
        }
        assert_eq!(host.done(&worker, "page").unwrap(), Taken::default());
    }
    briefs
}

#[test]
fn a_page_shows_the_findings_of_its_nodes_until_the_rule_holds() {
    let repo = Repo::new("findings");
    repo.write("design/items/lamps.fair", LAMPS_BREAK);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    show_findings(&repo);

    // The settle's failed check moves the findings the page shows, which owes a run that names them.
    let briefs = carry_page(&repo, &backend, &host, &first_page());
    assert!(
        briefs.iter().any(|brief| brief.contains(BREAKS)),
        "{briefs:?}"
    );
    let guide = common::id_of(&repo.0, "guide");
    let outline = format!(".fair/docs/{guide}/document/outline.md");
    assert!(
        repo.file(&outline).contains(BREAKS),
        "{}",
        repo.file(&outline)
    );

    // The doc view runs the design check itself and shows the finding too.
    assert!(doc_view(&repo, &["guide"]).contains(BREAKS));

    // A tie of the rule's node names its code, at the line the reader finds the item on.
    let table = repo.file("design/meta/ties.tsv");
    repo.write(
        "native/lamps.py",
        "def other():\n    pass\n\n\ndef light():\n    pass\n",
    );
    repo.write(
        "design/native/native.fair",
        "# fair\nvia deliver.code { path = \"../native\", ties_only = true }\n",
    );
    let row = format!(
        "{}\t{}:lamps.py\tlight\tcarries\n",
        common::id_of(&repo.0, "lit_when_on"),
        common::deliverable_id(&repo.0)
    );
    repo.write("design/meta/ties.tsv", &format!("{table}{row}"));
    let tied = "Tied code: `native/lamps.py` `light` line 5";
    let shown = doc_view(&repo, &["guide"]);
    assert!(shown.contains(tied), "{shown}");

    // The landed outline holds the tied line too, from the carry the moved tie owes the section that holds the finding.
    let briefs = carry_page(&repo, &backend, &host, &first_page());
    assert_eq!(briefs.len(), 1, "{briefs:?}");
    assert!(briefs[0].contains(tied), "{}", briefs[0]);
    assert!(
        repo.file(&outline).contains(tied),
        "{}",
        repo.file(&outline)
    );

    // Once the rule holds, the next carry and settle leave the outline without it.
    repo.write("design/items/lamps.fair", LAMPS_HOLD);
    let briefs = carry_page(&repo, &backend, &host, &first_page());
    briefs.first().expect("the fixing edit carries a section");
    assert!(
        briefs.iter().all(|brief| !brief.contains(BREAKS)),
        "{briefs:?}"
    );
    assert!(
        !repo.file(&outline).contains(BREAKS),
        "{}",
        repo.file(&outline)
    );
    assert!(!doc_view(&repo, &["guide"]).contains(BREAKS));
}

#[test]
fn a_findings_run_writes_the_sections_that_hold_a_finding_alone() {
    let repo = Repo::new("scoped");
    repo.write("design/items/lamps.fair", LAMPS_BREAK);
    show_findings(&repo);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Show findings"]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);

    // The job's start carries the whole page before any check ran.
    let from = host.newest();
    host.poke();
    let (worker, dir, first) = document_task(&repo, &backend, &host);
    assert!(!first.contains(BREAKS), "{first}");
    write_page(&dir, &first_page());
    assert_eq!(host.done(&worker, "page").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    host.poke();

    // The settle's check then finds the broken rule, and the tip does not settle while that run is owed.
    let events = host.events(calls::Events { since: from });
    assert!(
        events.iter().all(|e| !matches!(
            e.fact(),
            Fact::Engine(Said::Settled(_) | Said::ChecksFailed { .. })
        )),
        "{events:?}"
    );
    let briefs = carry_page(&repo, &backend, &host, &first_page());
    assert_eq!(briefs.len(), 1, "{briefs:?}");
    let brief = &briefs[0];
    assert!(brief.contains(BREAKS), "{brief}");
    assert!(brief.contains("Section `Items`"), "{brief}");
    for other in ["Section `Limits`", "Section `Stages`", "- Page head"] {
        assert!(!brief.contains(other), "{other} in {brief}");
    }
}

#[test]
fn a_page_without_findings_reads_no_check_results_and_owes_no_run() {
    let repo = Repo::new("nofield");
    repo.write("design/items/lamps.fair", LAMPS_BREAK);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let from = host.newest();
    land_guide(&repo, &backend, &host, &first_page());
    host.poke();

    // The step check breaks, so the tip settles on its failed check, with nothing owed after it.
    let events = host.events(calls::Events { since: from });
    let settled = events.iter().position(|e| {
        matches!(
            e.fact(),
            Fact::Engine(Said::Settled(_) | Said::ChecksFailed { .. })
        )
    });
    let settled = settled.expect("the tip settles");
    assert!(
        events[settled..]
            .iter()
            .all(|e| !matches!(e.fact(), Fact::Engine(Said::Unplanned(_)))),
        "{events:?}"
    );
    let busy = busy(&repo, &backend, &host);
    assert!(busy.iter().all(|(_, _, document)| !document), "{busy:?}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn a_finding_on_a_rule_with_no_ties_names_the_code_of_its_machine() {
    let repo = Repo::new("enclosing");
    repo.write("design/items/lamps.fair", LAMPS_BREAK);
    repo.write(
        "native/lamps.py",
        "def other():\n    pass\n\n\ndef light():\n    pass\n",
    );
    repo.write(
        "design/native/native.fair",
        "# fair\nvia deliver.code { path = \"../native\", ties_only = true }\n",
    );
    show_findings(&repo);
    // The machine is tied to one item and to its whole file, and its rule to nothing.
    let (machine, root) = (
        common::id_of(&repo.0, "lamps"),
        common::deliverable_id(&repo.0),
    );
    let rows = format!(
        "{machine}\t{root}:lamps.py\tlight\tcarries\n{machine}\t{root}:lamps.py\t\tcarries\n"
    );
    let table = common::text_of(repo.0.join("design/meta/ties.tsv"))
        .unwrap_or_else(|| "# fair-ties 1\n".to_owned());
    repo.write("design/meta/ties.tsv", &format!("{table}{rows}"));

    let shown = doc_view(&repo, &["guide"]);
    let from = "Tied code (from the machine `";
    let tied: Vec<&str> = shown.lines().filter(|line| line.contains(from)).collect();
    assert_eq!(tied.len(), 2, "{shown}");
    assert!(
        tied.iter()
            .any(|line| line.ends_with("`native/lamps.py` `light` line 5")),
        "{shown}"
    );
    assert!(
        tied.iter().any(|line| line.ends_with("`native/lamps.py`")),
        "{shown}"
    );
}

#[test]
fn the_doc_view_in_a_linked_worktree_reads_a_submodule_it_does_not_hold() {
    let repo = Repo::new("submodule");
    // The tied code is a repository of its own, which the project holds as a submodule.
    let native = Repo(repo.0.with_extension("native"));
    common::write_design(
        &native.0,
        "lamps.py",
        "def other():\n    pass\n\n\ndef light():\n    pass\n",
    );
    native.git(&["init", "--quiet", "-b", "main"]);
    native.git(&["add", "--all"]);
    native.git(&["config", "user.name", "Test"]);
    native.git(&["config", "user.email", "test@example.com"]);
    native.git(&["config", "commit.gpgsign", "false"]);
    native.git(&["commit", "--quiet", "-m", "Start"]);
    let add = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "--quiet",
    ];
    let add: Vec<&OsStr> = (add.iter().map(OsStr::new))
        .chain([native.0.as_os_str(), OsStr::new("native")])
        .collect();
    common::git_os(&repo.0, &add);
    repo.write("design/items/lamps.fair", LAMPS_BREAK);
    repo.write(
        "design/native/native.fair",
        "# fair\nvia deliver.code { path = \"../native\", ties_only = true }\n",
    );
    show_findings(&repo);
    let (machine, root) = (
        common::id_of(&repo.0, "lamps"),
        common::deliverable_id(&repo.0),
    );
    let table = common::text_of(repo.0.join("design/meta/ties.tsv"))
        .unwrap_or_else(|| "# fair-ties 1\n".to_owned());
    let row = format!("{machine}\t{root}:lamps.py\tlight\tcarries\n");
    repo.write("design/meta/ties.tsv", &format!("{table}{row}"));
    repo.git(&["add", "--all"]);
    repo.git(&["commit", "--quiet", "-m", "Tie the lamps"]);

    // A linked worktree leaves the submodule empty, its repository in the main checkout's git folder.
    let linked = Repo(repo.0.with_extension("linked"));
    let add = [
        OsStr::new("worktree"),
        OsStr::new("add"),
        OsStr::new("--quiet"),
    ];
    common::git_os(&repo.0, &[&add[..], &[linked.0.as_os_str()]].concat());
    assert!(!Disk::is_file(&linked.0.join("native/lamps.py")));
    let tied = "Tied code (from the machine `items.lamps`): `native/lamps.py` `light` line 5";
    for checkout in [&repo, &linked] {
        let shown = doc_view(checkout, &["guide"]);
        assert!(shown.contains(tied), "{shown}");
    }
}

/// Returns the active task for a named layer (`doc_map` or `document`), its worktree, and its brief.
fn layer_task(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    layer: &str,
) -> Option<(SessionId, PathBuf, String)> {
    let workers = common::workers_of(host, backend, layer);
    let active: std::collections::BTreeSet<SessionId> = host
        .status(calls::Status {})
        .crew
        .into_iter()
        .filter(|w| w.task.is_some())
        .map(|w| w.session)
        .collect();
    let (id, _) = workers.into_iter().find(|(id, _)| active.contains(id))?;
    let launch = backend
        .launched()
        .into_iter()
        .find(|(w, _, _)| *w == id)
        .expect("launched worker");
    let dir = backend.worktree(&repo.0, launch.1.name());
    let brief = host
        .brief(&Caller::worker(&id), calls::Brief {})
        .unwrap()
        .as_str();
    Some((id, dir, brief))
}

#[test]
fn editorial_polish_critic_raises_finding_and_consolidator_rewrites_across_sections() {
    let repo = Repo::new("polish");
    repo.write("design/items/lamps.fair", LAMPS_HOLD);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);

    let (worker, dir, brief) = guide_task(&repo, &backend, &host);
    assert!(
        brief.contains("Appendix: Mermaid diagram scaffolds") && brief.contains("stateDiagram-v2"),
        "machine in scope must include Mermaid scaffold appendix:\n{brief}"
    );
    write_page(&dir, &first_page());
    assert_eq!(host.done(&worker, "draft").unwrap(), Taken::default());

    // Default `polish = true` launches the read-only editorial critic on `strong` tier.
    let (critic, _, critic_brief) = document_task(&repo, &backend, &host);
    assert_ne!(critic, worker);
    assert!(
        critic_brief.contains("Editorial review of documentation")
            && critic_brief.contains("(pass 1)")
            && critic_brief.contains("docs/guide.md"),
        "{critic_brief}"
    );
    let critic_model = backend
        .launched()
        .into_iter()
        .find(|(id, _, _)| *id == critic)
        .and_then(|(_, l, _)| l.model().map(ToString::to_string));
    assert_eq!(critic_model.as_deref(), Some("strong"));

    let report = fair_project::Report::Open {
        targets: Vec::new(),
        at: PAGE.parse().unwrap(),
        kind: fair_base::ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(fair_base::SentWords::for_test(
            "Add a Mermaid state diagram for lamp power transitions and link to #limits",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::for_test(
            "Include stateDiagram-v2 under Items and add [Limits](#limits) in the intro",
        ),
    };
    host.arc()
        .finding(&Caller::worker(&critic), calls::Finding { report })
        .unwrap();
    host.arc().drained();
    assert_eq!(
        host.done(&critic, "polish notes").unwrap(),
        Taken::default()
    );

    // Consolidator runs with whole-document edit access across sections and lands with zero 2nd pass.
    let (consol, consol_dir, consol_brief) = document_task(&repo, &backend, &host);
    assert_ne!(consol, critic);
    assert!(
        consol_brief.contains("Polish the documentation `docs/guide.md`")
            && consol_brief.contains("Mermaid state diagram"),
        "{consol_brief}"
    );
    let polished = concat!(
        "# Guide\n\n",
        "Manage bounded item lists and lamp state. See [Limits](#limits) for capacity bounds.\n\n",
        "## Items\n\n",
        "A short list of items.\n\n",
        "```mermaid\n",
        "stateDiagram-v2\n",
        "    [*] --> off\n",
        "    off --> on : flip\n",
        "    on --> off : flip\n",
        "```\n\n",
        "## Limits\n\n",
        "A list holds at most 100 items.\n\n",
        "## Stages\n\n",
        "An item is open or done.\n",
    );
    common::write(consol_dir.join(PAGE), polished);
    assert_eq!(host.done(&consol, "polished").unwrap(), Taken::default());
    settle(&repo, &backend, &host);
    assert_eq!(repo.file(PAGE), polished);
}

fn handbook_plan_json(repo: &Repo) -> String {
    let item_k = common::id_of(&repo.0, "item");
    let label_k = common::id_of(&repo.0, "list_label");
    let max_k = common::id_of(&repo.0, "max_items");
    let state_k = common::id_of(&repo.0, "item_state");
    format!(
        r#"{{
  "pages": [
    {{
      "file": "README.md",
      "title": "Item List Handbook",
      "is_index": true,
      "sections": [
        {{
          "id": "overview",
          "heading": "Documentation Map",
          "items": ["{item_k}", "{label_k}", "{max_k}", "{state_k}"],
          "summary": "Entry point linking to concepts and capacity limits.",
          "diagrams": [],
          "cross_refs": ["./concepts/items.md", "./limits.md"]
        }}
      ]
    }},
    {{
      "file": "concepts/items.md",
      "title": "Items and Lifecycle",
      "is_index": false,
      "sections": [
        {{
          "id": "item-model",
          "heading": "Item Model",
          "items": ["{item_k}", "{label_k}"],
          "summary": "Core item record and label.",
          "diagrams": [],
          "cross_refs": ["../limits.md#capacity-limits"]
        }},
        {{
          "id": "item-lifecycle",
          "heading": "Lifecycle States",
          "items": ["{state_k}"],
          "summary": "Item open and done stages.",
          "diagrams": [],
          "cross_refs": []
        }}
      ]
    }},
    {{
      "file": "limits.md",
      "title": "Capacity Limits",
      "is_index": false,
      "sections": [
        {{
          "id": "capacity-limits",
          "heading": "Capacity Limits",
          "items": ["{max_k}"],
          "summary": "List capacity cap.",
          "diagrams": [],
          "cross_refs": ["./concepts/items.md#item-model"]
        }}
      ]
    }}
  ]
}}"#
    )
}

/// Declares a multi-page folder deliverable (`docs/`), runs `doc_map` -> topic pages -> `README.md`
/// -> editorial polish, and returns once settled.
fn land_folder_handbook(repo: &Repo, backend: &FakeBackend, host: &TestHost) {
    let handbook = concat!(
        "deliver.page handbook {\n",
        "  path = \"../docs\",\n",
        "  reach = internals,\n",
        "  kind = architecture,\n",
        "  about = \"Architecture handbook for item lists.\",\n",
        "  covers = { items }\n",
        "}\n",
    );
    repo.write("design/project.fair", &format!("{PROJECT}{handbook}"));
    host.poke();

    // 1. `doc_map` opens FIRST with seeded `plan.json` already written by `SEED_PLAN`.
    let (map_worker, map_dir, map_brief) =
        layer_task(repo, backend, host, "doc_map").expect("doc_map task");
    let handbook_key = common::id_of(&repo.0, "handbook");
    let plan_rel = format!(".fair/docs/{handbook_key}/doc_map/plan.json");
    assert!(map_brief.contains(&plan_rel), "{map_brief}");
    assert!(
        Disk::is_file(&map_dir.join(&plan_rel)),
        "SEED_PLAN transform must write {plan_rel}"
    );
    common::write(map_dir.join(&plan_rel), &handbook_plan_json(repo));
    assert_eq!(
        host.done(&map_worker, "doc plan").unwrap(),
        Taken::default()
    );

    // 2. `document` runs topic pages (`concepts/items.md`, `limits.md`) BEFORE `docs/README.md`,
    //    then runs editorial polish critic.
    let mut saw_index_after_topics = false;
    let mut wrote_topics = 0usize;
    for _ in 0..8 {
        let Some((worker, dir, brief)) = layer_task(repo, backend, host, "document") else {
            break;
        };
        if brief.contains("Editorial review of documentation") {
            assert_eq!(host.done(&worker, "clean").unwrap(), Taken::default());
            continue;
        }
        if brief.contains("`docs/concepts/items.md`") {
            Disk::make_dir(&dir.join("docs/concepts")).unwrap();
            common::write(
                dir.join("docs/concepts/items.md"),
                concat!(
                    "# Items and Lifecycle\n\n",
                    "See [Capacity Limits](../limits.md#capacity-limits) for bounds.\n\n",
                    "## Item Model\n\n",
                    "A short list of items.\n\n",
                    "## Lifecycle States\n\n",
                    "Each item is open or done.\n",
                ),
            );
            wrote_topics += 1;
        }
        if brief.contains("`docs/limits.md`") {
            Disk::make_dir(&dir.join("docs")).unwrap();
            common::write(
                dir.join("docs/limits.md"),
                concat!(
                    "# Capacity Limits\n\n",
                    "## Capacity Limits\n\n",
                    "A list holds at most 100 items.\n",
                ),
            );
            wrote_topics += 1;
        }
        if brief.contains("`docs/README.md`") {
            assert!(
                wrote_topics >= 2,
                "folder index docs/README.md must open only after topic pages finish"
            );
            saw_index_after_topics = true;
            Disk::make_dir(&dir.join("docs")).unwrap();
            common::write(
                dir.join("docs/README.md"),
                concat!(
                    "# Item List Handbook\n\n",
                    "## Documentation Map\n\n",
                    "- [Items and Lifecycle](./concepts/items.md#item-model)\n",
                    "- [Capacity Limits](./limits.md#capacity-limits)\n",
                ),
            );
        }
        assert_eq!(host.done(&worker, "folder page").unwrap(), Taken::default());
    }
    assert!(saw_index_after_topics, "expected docs/README.md task");
    settle(repo, backend, host);
}

#[test]
fn folder_deliverable_runs_doc_map_then_topic_pages_then_readme_index_and_polish_end_to_end() {
    let repo = Repo::new("folder-e2e");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_folder_handbook(&repo, &backend, &host);

    let ties = repo.file("design/meta/ties.tsv");
    assert!(
        ties.contains("concepts/items.md#Item Model")
            && ties.contains("concepts/items.md#Lifecycle States")
            && ties.contains("limits.md#Capacity Limits"),
        "expected opaque file#heading ties in meta/ties.tsv:\n{ties}"
    );
    let handbook_key = common::id_of(&repo.0, "handbook");
    let outline = repo.file(&format!(".fair/docs/{handbook_key}/document/outline.md"));
    assert!(
        outline.contains("## concepts/items.md#Item Model")
            && outline.contains("## limits.md#Capacity Limits"),
        "{outline}"
    );
}

#[test]
fn folder_deliverable_carry_back_routes_page_edit_follows_rename_and_updates_design() {
    let repo = Repo::new("folder-back");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    land_folder_handbook(&repo, &backend, &host);

    // 1. Pure prose rewording on `docs/concepts/items.md`: carry-back routes ONLY to that page,
    //    leaves `.fair` unchanged, and keeps the person's wording with no follow-on cascade.
    let reworded = repo.file("docs/concepts/items.md").replace(
        "Each item is open or done.",
        "Items move from open to done.",
    );
    repo.write("docs/concepts/items.md", &reworded);
    host.poke();
    let (worker, _, brief) = layer_task(&repo, &backend, &host, "document").expect("back task");
    assert!(brief.contains("docs/concepts/items.md"), "{brief}");
    assert!(!brief.contains("file `docs/limits.md`"), "{brief}");
    assert_eq!(host.done(&worker, "prose only").unwrap(), Taken::default());
    settle(&repo, &backend, &host);
    assert_eq!(repo.file("docs/concepts/items.md"), reworded);

    // 2. Behavioral edit + heading rename on `docs/limits.md`: carry-back updates `.fair` constant,
    //    follows the renamed heading `Rate Limits` into `meta/ties.tsv`, and cascades cleanly.
    let edited_limits = concat!(
        "# Capacity Limits\n\n",
        "## Rate Limits\n\n",
        "A list holds at most 250 items.\n",
    );
    repo.write("docs/limits.md", edited_limits);
    host.poke();
    let (worker, dir, brief) =
        layer_task(&repo, &backend, &host, "document").expect("limits back task");
    assert!(brief.contains("docs/limits.md"), "{brief}");
    assert!(brief.contains("items.max_items"), "{brief}");
    common::write_design(
        &dir,
        "design/items/items.fair",
        &ITEMS.replace("= 100", "= 250"),
    );
    assert_eq!(
        host.done(&worker, "raise cap to 250").unwrap(),
        Taken::default()
    );
    let ties = repo.file("design/meta/ties.tsv");
    assert!(
        ties.contains("limits.md#Rate Limits"),
        "folder carry-back must record renamed heading in meta/ties.tsv:\n{ties}"
    );
    assert!(host.continue_blast());

    // Cascade refreshes only the affected pages (`docs/limits.md` and `docs/README.md`).
    for _ in 0..6 {
        let Some((worker, dir, brief)) = layer_task(&repo, &backend, &host, "document") else {
            break;
        };
        if !brief.contains("Editorial review of documentation")
            && brief.contains("`docs/limits.md`")
        {
            assert!(
                brief.contains("Rate Limits"),
                "expected reconciled Rate Limits in brief:\n{brief}\nHEAD limits.md:\n{}\nHEAD ties:\n{}",
                repo.git(&["show", "HEAD:docs/limits.md"]),
                repo.git(&["show", "HEAD:design/meta/ties.tsv"]),
            );
            common::write(dir.join("docs/limits.md"), edited_limits);
        }
        assert_eq!(host.done(&worker, "cascade").unwrap(), Taken::default());
    }
    settle(&repo, &backend, &host);
    assert_eq!(repo.file("docs/limits.md"), edited_limits);
}

#[test]
fn free_natural_headings_with_stated_page_ties_survive_land_and_carry_back_end_to_end() {
    let repo = Repo::new("natural-ties");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let (worker, dir, _) = guide_task(&repo, &backend, &host);

    let natural = concat!(
        "# Task List Guide\n\n",
        "Keep work organized with simple lists.\n\n",
        "## Working With Items\n\n",
        "A short list of items.\n\n",
        "## Capacity Quotas\n\n",
        "A list holds at most 100 items.\n\n",
        "## Lifecycle Transitions\n\n",
        "An item is open or done.\n",
    );
    write_page(&dir, natural);

    let mut ties = fair_project::StatedTies::default();
    for (name, heading) in [
        ("item", "Working With Items"),
        ("list_label", "Working With Items"),
        ("max_items", "Capacity Quotas"),
        ("item_state", "Lifecycle Transitions"),
    ] {
        ties.add.push(fair_project::StatedTie {
            node: common::id_of(&repo.0, name).parse().unwrap(),
            role: fair_ties::TieRole::PAGE,
            place: Some(heading.parse().unwrap()),
            item: None,
            reason: None,
        });
    }
    assert_eq!(
        host.done_tying(&worker, "natural headings", &ties).unwrap(),
        Taken::default()
    );
    approve_editorial_critic(&repo, &backend, &host);
    settle(&repo, &backend, &host);

    let table = repo.file("design/meta/ties.tsv");
    assert!(
        table.contains("Capacity Quotas") && table.contains("Lifecycle Transitions"),
        "expected natural headings persisted in meta/ties.tsv:\n{table}"
    );

    // Human hand-edits under `## Lifecycle Transitions`; carry-back routes via the opaque tie
    // straight to `items.item_state` even though no `.fair` name appears in Markdown.
    let edited = natural.replace(
        "An item is open or done.",
        "An item is open, paused, or done.",
    );
    repo.write(PAGE, &edited);
    host.poke();
    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    assert!(
        brief.contains("- section `Lifecycle Transitions`: `items.item_state`"),
        "{brief}"
    );
    assert!(!brief.contains("Capacity Quotas"), "{brief}");
    common::write_design(
        &dir,
        "design/items/items.fair",
        &ITEMS.replace("open | done", "open | paused | done"),
    );
    assert_eq!(host.done(&worker, "paused").unwrap(), Taken::default());
    assert!(host.continue_blast());

    let (worker, dir, brief) = document_task(&repo, &backend, &host);
    assert!(brief.contains("Section `Lifecycle Transitions`"), "{brief}");
    assert!(!brief.contains("Section `Capacity Quotas`"), "{brief}");
    common::write(dir.join(PAGE), &edited);
    assert_eq!(host.done(&worker, "paused").unwrap(), Taken::default());
    approve_editorial_critic(&repo, &backend, &host);
    settle(&repo, &backend, &host);
    assert_eq!(repo.file(PAGE), edited);
}
