//! The code target's layers driven through the fake backend: the test writes
//! each worker's files into its workspace and submits them, as a worker would.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

#[path = "code_layers/accepted.rs"]
mod accepted;
mod common;

use common::cargo::{CannedCargo, CargoCall};
use common::{
    Began as _, FakeBackend, Given, Plain as _, Shows as _, Spelled, Taken, TestHost, check_call,
};
use fair_os::{Disk, Runner};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_agent::{SessionId, SessionState};
use fair_base::{EditKind, Plainly, ReportKind};
use fair_carry::{
    ChangeId, Decided, Decision, DecisionKind, JobStands, ReportOutcome, ReportedFinding, Said,
    TaskId, TaskState, Tell,
};
use fair_host::Host;
use fair_project::Report;
use fair_protocol::calls::{self, Decides};
use fair_protocol::events::{Fact, FeedItem, Ruling, Told};
use fair_protocol::statements::{ReviewOf, ReviewRange};
use fair_protocol::views::{Details, EventWaits};
use fair_protocol::{Caller, EventId, Hostless as _, HostlessTurn, Service};

/// The project's root file, which declares its crate on the top folder, at `ROOT_PATH`.
const ROOT: &str = "# fair 1.0\nvia deliver.code { path = \"..\" }\n";

const ROOT_PATH: &str = "design/project.fair";

/// The tool's settings file.
const SETTINGS: &str = "design/meta/settings.toml";

const DESIGN: &str = "# fair\nenum item_state = open | done\nconst max_items: int = 100\nrecord item { id: int, state: item_state }\nvar `count`: (int where 0 ≤ self ∧ self < max_items)\nrule r_bounded must then `count` ≤ max_items\n";

const MANIFEST: &str = "[package]\nname = \"items\"\nversion = \"0.1.0\"\n\n[workspace]\n";

const TIES_PATH: &str = "design/meta/ties.tsv";

const TREE: &str = "//! The item list.\n\n/// Where an item is.\npub enum ItemState {\n    Open,\n    Done,\n}\n\n/// One item of the list.\npub struct Item {\n    pub id: i64,\n    pub state: ItemState,\n}\n\n/// The most items a list holds.\npub const MAX_ITEMS: i64 = 100;\n\n/// Whether one more item fits.\npub fn fits(count: i64) -> bool {\n    todo!()\n}\n";

const CODE: &str = "//! The item list.\n\n/// Where an item is.\npub enum ItemState {\n    Open,\n    Done,\n}\n\n/// One item of the list.\npub struct Item {\n    pub id: i64,\n    pub state: ItemState,\n}\n\n/// The most items a list holds.\npub const MAX_ITEMS: i64 = 100;\n\n/// Whether one more item fits.\npub fn fits(count: i64) -> bool {\n    count < MAX_ITEMS\n}\n";

/// The row a bodies worker states with `CODE`: the item that carries out the rule.
const CODE_ROWS: &str = "r_bounded\tsrc/lib.rs\tfits\tcarries\n";

/// The item of `TREE` and `CODE` that carries each node of `DESIGN` a module carries; a node of another design is carried by an item of its own name.
const ITEMS: &[(&str, &str)] = &[
    ("item_state", "ItemState"),
    ("max_items", "MAX_ITEMS"),
    ("item", "Item"),
    ("count", "fits"),
    ("r_bounded", "fits"),
    ("min_items", "MIN_ITEMS"),
];

/// The item `text` declares for `node`, a node's name as a brief shows it: the one `ITEMS` names, or an item of its last name in the case Rust writes a function, a type or a constant in.
fn item_of(text: &str, node: &str) -> Option<String> {
    let last = node.rsplit('.').next().unwrap_or(node).trim_matches('`');
    let pascal: String = (last.split('_'))
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect();
    let named = ITEMS
        .iter()
        .find(|(name, _)| *name == node)
        .map(|(_, item)| (*item).to_owned());
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .collect();
    let declared = |item: &String| {
        words.windows(2).any(|pair| {
            [
                "fn", "struct", "enum", "const", "static", "trait", "type", "union",
            ]
            .contains(&pair[0])
                && pair[1] == item
        })
    };
    named
        .into_iter()
        .chain([last.to_owned(), pascal, last.to_uppercase()])
        .find(declared)
}

/// The nodes a brief's list line says its file carries, by name, each the first quoted name of its entry.
fn carried_on(line: &str) -> Vec<&str> {
    let Some((_, nodes)) = line.split_once(", which carries ") else {
        return Vec::new();
    };
    let nodes = nodes.split(", which declares").next().unwrap_or(nodes);
    (nodes.split(", "))
        .filter_map(|entry| entry.split('`').nth(1))
        .collect()
}

struct Repo(PathBuf);

impl Repo {
    /// A repository whose first commit holds the project root and `files`.
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        Self::init(name, ROOT, files)
    }

    fn init(name: &str, root: &str, files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // The build's own temporary directory, so a run that is killed leaves nothing in the system's.
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("fair-host-code-{name}-{}-{n}", std::process::id()));
        let _ = fair_os::Disk::remove_dir(&dir);
        fair_os::Disk::make_dir(&dir).unwrap();
        // Match the resolved repository root even when Cargo's temporary path includes "..".
        let repo = Self(Disk::real(&dir));
        repo.git(&["init", "--quiet", "-b", "main"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.write(ROOT_PATH, root);
        for (path, text) in files {
            repo.write(path, text);
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "--quiet", "-m", "Start"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        common::git_in(&self.0, args)
    }

    /// Writes `text` at `path`, as a person who runs `design fmt` does. A ties
    /// table's rows may name their nodes and crates, and are written by id, and
    /// a path under a crate's folder of layers, `layers/NAME/`, names a crate as [`at`] reads it.
    fn write(&self, path: &str, text: &str) {
        if path == TIES_PATH {
            return write(&self.0, path, &by_id(&self.0, text));
        }
        common::write_design(&self.0, &at(&self.0, path), text);
    }

    /// The text at `path`, as [`at`] reads it.
    fn read(&self, path: &str) -> String {
        common::text_of(self.0.join(self.at(path))).unwrap()
    }

    /// `path` as [`at`] reads it in this repository.
    fn at(&self, path: &str) -> String {
        at(&self.0, path)
    }

    /// The id of the design node `name`.
    fn id(&self, name: &str) -> String {
        common::id_of(&self.0, name)
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        self.start_as(backend, "")
    }

    /// A host the session `session` serves, as its MCP server claims it.
    fn start_as(&self, backend: &FakeBackend, session: &str) -> TestHost {
        self.start_on(backend, session, CannedCargo::passing())
    }

    /// A host the session `session` serves, whose checks `runner` runs.
    fn start_on(&self, backend: &FakeBackend, session: &str, runner: Arc<dyn Runner>) -> TestHost {
        let mut options = common::options(backend.index(), false);
        options.check_runner = runner;
        let host = common::background_as(&self.0, session, backend, options);
        TestHost::new(host.unwrap(), &self.0)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fair_os::Disk::remove_dir(&self.0);
    }
}

/// A cargo whose build fails while the code gives a function the type `name`, which nothing declares.
fn unknown_type(name: &'static str) -> Arc<dyn Runner> {
    CannedCargo::ending(move |call| {
        (call.is("check") && call.holds(&format!("-> {name}"))).then(|| {
            call.failed(&format!(
                "error[E0425]: cannot find type `{name}` in this scope\n --> src/lib.rs:1:29\n"
            ))
        })
    })
}

/// Writes `text` at `path` under `dir`, a path under a crate's folder of layers, `layers/NAME/`, read as [`at`] reads it.
fn write(dir: &Path, path: &str, text: &str) {
    let full = dir.join(at(dir, path));
    fair_os::Disk::make_dir(full.parent().unwrap()).unwrap();
    common::write(&full, text);
    if text.starts_with("#!")
        || full
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sh"))
    {
        fair_os::Disk::set_mode(&full, 0o755).unwrap();
    }
}

/// The key of the crate whose `via` line sits in the design folder `folder` of `dir`, `app` naming the top one.
fn crate_key(dir: &Path, folder: &str) -> Option<String> {
    let folder = if folder == "app" { "" } else { folder };
    let ids = common::text_of(dir.join("design/meta/ids.tsv"))?;
    let row = ids.lines().find(|l| {
        let cells: Vec<&str> = l.split('\t').collect();
        cells.get(1) == Some(&"via") && cells.get(2) == Some(&folder)
    })?;
    row.split('\t').next().map(str::to_owned)
}

/// `path`, where it lies in a crate's folder of layers, `layers/NAME/`, with NAME replaced by the crate's key as [`crate_key`] reads it in `dir`.
fn at(dir: &Path, path: &str) -> String {
    let Some(rest) = path.strip_prefix(".fair/layers/") else {
        return path.to_owned();
    };
    let (name, rest) = rest.split_once('/').unwrap_or((rest, ""));
    match crate_key(dir, name) {
        Some(key) => format!(".fair/layers/{key}/{rest}"),
        None => path.to_owned(),
    }
}

/// Ties rows with each node name in the first cell put as its id in `dir`,
/// a target cell's crate, `NAME:PATH`, put as its key, and a row with no
/// role given the one a stated row would get.
fn by_id(dir: &Path, rows: &str) -> String {
    if rows.trim().is_empty() {
        return String::new();
    }
    let ids = common::text_of(dir.join("design/meta/ids.tsv")).unwrap_or_default();
    let id = |name: &str| {
        let row = ids.lines().find(|l| l.split('\t').nth(4) == Some(name));
        row.and_then(|r| r.split('\t').next()).map(str::to_owned)
    };
    let mut out = String::from("# fair-ties 1\n");
    for line in rows.lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
        if let Some(id) = id(&cells[0]) {
            cells[0] = id;
        }
        if let Some((name, path)) = cells.get(1).and_then(|c| c.split_once(':'))
            && let Some(key) = crate_key(dir, name)
        {
            cells[1] = format!("{key}:{path}");
        }
        if (2..4).contains(&cells.len()) {
            cells.resize(3, String::new());
            let role = if cells[2].is_empty() {
                "places"
            } else {
                "carries"
            };
            cells.push(role.to_owned());
        }
        out.push_str(&cells.join("\t"));
        out.push('\n');
    }
    out
}

/// The layer of the task `id`'s seat works, from its tile key.
fn layer_of(host: &Host, id: &SessionId) -> Option<String> {
    let shown = host.worker_shown(&id.to_string()).ok()?;
    shown.tile.as_ref().map(common::layer_of_tile)
}

/// The workers that hold a task of `layer`, oldest first, and their workspaces.
fn workers(
    host: &Host,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Vec<(SessionId, PathBuf)> {
    let busy = host.status(calls::Status {}).crew;
    common::workers_of(host, backend, layer)
        .into_iter()
        .filter(|(id, _)| busy.iter().any(|w| w.session == *id && w.task.is_some()))
        .map(|(id, launch)| (id, backend.worktree(&repo.0, launch.name())))
        .collect()
}

/// The first worker that holds a task of `layer`, and its workspace.
fn worker(
    host: &Host,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Option<(SessionId, PathBuf)> {
    workers(host, repo, backend, layer).into_iter().next()
}

/// Whether a skeleton's or bodies' brief gives its worker the crate root `src/lib.rs` to write, as a copy or as code, and not only names it among the crate's files.
fn writes_lib(brief: &str) -> bool {
    brief.contains("src/lib.rs`, the copy of") || brief.contains("src/lib.rs`, from its copy")
}

/// Answers every worker that holds a task of `layer` but `except` as briefed, so the manifest's task, which runs beside the crate root's in a crate carried from nothing, settles.
fn answer_others(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
    except: &SessionId,
) {
    for (id, dir) in workers(host, repo, backend, layer) {
        if id == *except {
            continue;
        }
        let brief = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
        let (rows, _) = answer(layer, &brief.as_str(), &dir, &|_| None);
        host.done_stating(&id, "as briefed", &rows).unwrap();
    }
}

/// The first worker that holds a task of `layer` that writes the crate root `src/lib.rs`, and its workspace: in a crate carried from nothing, the manifest's own task runs beside it.
fn lib_worker(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Option<(SessionId, PathBuf)> {
    (workers(host, repo, backend, layer).into_iter()).find(|(id, _)| {
        (host.brief(&Caller::worker(id), calls::Brief {}))
            .is_ok_and(|brief| writes_lib(&brief.as_str()))
    })
}

/// Submits any active `comments` workers via [`answer`] until none remain active.
fn finish_comments(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    for _ in 0..16 {
        host.arc().drained();
        let active = workers(host, repo, backend, "comments");
        if active.is_empty() {
            return;
        }
        for (id, dir) in active {
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            let (rows, _) = answer("comments", &brief, &dir, &|_| None);
            assert_eq!(
                host.done_stating(&id, "wrote comments", &rows).unwrap(),
                Taken::default()
            );
        }
    }
    panic!("comments workers did not finish");
}

/// The code layers of a change's tasks, as `show` gives their stages, sorted.
fn task_layers(host: &TestHost, change: impl Spelled) -> Vec<String> {
    let (shown, _) = host.change_shown(&change.spelled()).unwrap();
    let mut layers: Vec<String> = (shown.tasks.iter())
        .map(|t| common::layer_of(&t.stage))
        .filter(|l| ["module_map", "skeleton", "bodies"].contains(&l.as_str()))
        .collect();
    layers.sort();
    layers
}

/// The cell between the first two backticks of `line`, a brief's list line that starts with a dash and a backtick.
fn first_quoted(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("- `")?;
    Some(&rest[..rest.find('`')?])
}

/// The text a test's worker writes at `file`, a path under its crate's folder, in `layer`, whose brief says it carries `nodes`, from `copy`, its copy in the skeleton's tree where there is one: the manifest; in the skeleton, the tree of the item list or a module's doc, with a stubbed item of each node's name it lacks; in the bodies, the copy with its stubs written, or the code of the item list from its tree.
fn standard(layer: &str, file: &str, nodes: &[&str], copy: Option<String>) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    if name == "Cargo.toml" {
        return MANIFEST.to_owned();
    }
    if layer == "bodies" {
        return match copy {
            Some(copy) => match copy.strip_prefix(TREE) {
                Some(more) => format!("{CODE}{}", more.replace("todo!()", "")),
                None => copy.replace("todo!()", ""),
            },
            None if name == "lib.rs" => CODE.to_owned(),
            None => format!("//! The module {file}.\n"),
        };
    }
    let mut text = if name == "lib.rs" {
        TREE.to_owned()
    } else {
        format!("//! The module {file}.\n")
    };
    for node in nodes {
        let last = node.rsplit('.').next().unwrap_or(node).trim_matches('`');
        let ident = !last.is_empty() && last.chars().all(|c| c.is_alphanumeric() || c == '_');
        if !ident || item_of(&text, node).is_some() {
            continue;
        }
        if last.starts_with(char::is_uppercase) {
            let _ = write!(text, "\npub struct {last};\n");
        } else {
            let _ = write!(text, "\npub fn {last}() {{\n    todo!()\n}}\n");
        }
    }
    text
}

/// What a test's worker hands back for `layer`, given its brief: for the map, a row placing each node it lists in `src/lib.rs`, or where `place` names; for the skeleton and the bodies, each file its brief lists that the workspace `dir` lacks, at its standard text, or the text `text` gives for its path. Gives the rows and the paths written.
fn answer(
    layer: &str,
    brief: &str,
    dir: &Path,
    text: &dyn Fn(&str) -> Option<String>,
) -> (String, Vec<String>) {
    let mut rows = String::new();
    let mut wrote = Vec::new();
    if !["module_map", "skeleton", "bodies", "comments", "ties"].contains(&layer) {
        // Another layer's worker writes each file its brief names that `text` gives.
        for path in brief.split('`').skip(1).step_by(2) {
            if let Some(given) = text(path).filter(|_| !wrote.iter().any(|w| w == path)) {
                write(dir, path, &given);
                wrote.push(path.to_owned());
            }
        }
    }
    if layer == "comments" {
        if brief.contains("Review the comments in Rust crate") {
            return (rows, wrote);
        }
        if let Some(stripped) = common::text_of(dir.join("src/lib.rs")) {
            let mut restored = stripped.clone();
            if restored.contains("pub enum ItemState {") && !restored.contains("//! The item list.")
            {
                restored = format!("//! The item list.\n\n{restored}");
            }
            for (decl, doc) in [
                ("pub enum ItemState {", "/// Where an item is.\n"),
                ("pub struct Item {", "/// One item of the list.\n"),
                ("pub const MAX_ITEMS:", "/// The most items a list holds.\n"),
                ("pub fn fits(", "/// Whether one more item fits.\n"),
            ] {
                if restored.contains(decl) && !restored.contains(doc) {
                    restored = restored.replacen(decl, &format!("{doc}{decl}"), 1);
                }
            }
            if restored != stripped {
                write(dir, "src/lib.rs", &restored);
            }
        }
        return (rows, wrote);
    }
    for line in brief.lines() {
        let Some(first) = first_quoted(line) else {
            continue;
        };
        match layer {
            "module_map" if line.ends_with("placed nowhere yet") => {
                let file = text(first).unwrap_or_else(|| "src/lib.rs".to_owned());
                let _ = writeln!(rows, "{first}\t{file}");
            }
            "skeleton" if !line.contains(", the copy of ") => {}
            "bodies" if !line.contains(", from its copy ") => {}
            "skeleton" | "bodies" => {
                let file = match layer {
                    "skeleton" => line.split('`').nth(3).unwrap_or(first),
                    _ => first,
                };
                let nodes = carried_on(line);
                let given = text(first);
                let kept = (given.is_none())
                    .then(|| common::text_of(dir.join(first)))
                    .flatten();
                if layer == "skeleton" {
                    // The skeleton names each node's item in its copy, as the stage that chooses the name, the copy it keeps among them.
                    let copy = (given.clone())
                        .or_else(|| kept.clone())
                        .unwrap_or_else(|| standard(layer, file, &nodes, None));
                    for node in &nodes {
                        if let Some(item) = item_of(&copy, node) {
                            let _ = writeln!(rows, "{node}\t{file}\t{item}\tcarries");
                        }
                    }
                }
                let copy = (layer == "bodies")
                    .then(|| line.split('`').nth(3))
                    .flatten()
                    .and_then(|copy| common::text_of(dir.join(copy)));
                // A file that holds an item of each node its copy declares one of is left as it is,
                // unless it is still a skeleton-seeded stub awaiting bodies.
                if let Some(kept) = &kept
                    && !kept.starts_with("// fair-skeleton-stub\n")
                    && copy.as_ref().is_none_or(|copy| {
                        (nodes.iter()).all(|node| {
                            item_of(copy, node).is_none() || item_of(kept, node).is_some()
                        })
                    })
                {
                    continue;
                }
                let written = given.unwrap_or_else(|| standard(layer, file, &nodes, copy));
                if layer == "bodies" && written == CODE {
                    rows.push_str(CODE_ROWS);
                }
                write(dir, first, &written);
                wrote.push(first.to_owned());
            }
            _ => {}
        }
    }
    (rows, wrote)
}

/// What a bodies worker whose brief lists nodes the change changed writes beside [`answer`], in the workspace `dir`: for each such node of a file, a new first statement in the function a `carries` row ties it to there, or a new term in the constant; where no row ties it to an item there, the row of the item [`item_of`] finds for it, or of a new function of its name that returns a new number. Gives the rows and the paths written.
fn show_changed(brief: &str, dir: &Path) -> (String, Vec<String>) {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let (mut rows, mut wrote) = (String::new(), Vec::new());
    let Some(changed) = (brief.lines())
        .find(|line| line.starts_with("The design nodes this change added or changed"))
    else {
        return (rows, wrote);
    };
    let changed: Vec<&str> = changed.split('`').skip(1).step_by(2).collect();
    let ids = common::text_of(dir.join("design/meta/ids.tsv")).unwrap_or_default();
    let ties = common::text_of(dir.join(TIES_PATH)).unwrap_or_default();
    for line in brief.lines() {
        let (Some(path), Some(copy)) = (first_quoted(line), line.split('`').nth(3)) else {
            continue;
        };
        let Some((_, file)) = copy.rsplit_once("/skeleton/") else {
            continue;
        };
        let nodes: Vec<&str> = (carried_on(line).into_iter())
            .filter(|node| changed.contains(node))
            .collect();
        let Some(was) = common::text_of(dir.join(path)).filter(|_| !nodes.is_empty()) else {
            continue;
        };
        let mut text = was.clone();
        for node in nodes {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let id = ids.lines().find(|row| row.split('\t').nth(4) == Some(node));
            let id = id.and_then(|row| row.split('\t').next()).unwrap_or(node);
            let item = ties.lines().find_map(|row| {
                let cells: Vec<&str> = row.split('\t').collect();
                let at = cells.get(1).and_then(|target| target.split_once(':'));
                (cells.first() == Some(&id)
                    && at.is_some_and(|(_, at)| at == file)
                    && cells.get(3) == Some(&"carries"))
                .then(|| cells.get(2).copied().unwrap_or_default().to_owned())
            });
            let body = item
                .as_ref()
                .and_then(|item| text.find(&format!("fn {item}(")))
                .and_then(|at| Some(at + text[at..].find("{\n")? + 2));
            let value = item
                .as_ref()
                .and_then(|item| text.find(&format!("const {item}:")))
                .and_then(|at| Some(at + text[at..].find("= ")? + 2));
            match (body, value) {
                (Some(at), _) => text.insert_str(at, &format!("    let _ = {n};\n")),
                (None, Some(at)) => text.insert_str(at, &format!("0 * {n} + ")),
                // A node no row ties to an item here is shown by its row: to the item that carries it, or a new one, which adds no public item a test owes.
                (None, None) if item.is_some() => {}
                (None, None) => {
                    let name = item_of(&text, node).unwrap_or_else(|| {
                        let name = node.rsplit('.').next().unwrap_or(node).trim_matches('`');
                        let _ = write!(text, "\npub(crate) fn {name}() -> u32 {{\n    {n}\n}}\n");
                        name.to_owned()
                    });
                    let _ = writeln!(rows, "{node}\t{file}\t{name}\tcarries");
                }
            }
        }
        if text != was {
            write(dir, path, &text);
            wrote.push(path.to_owned());
        }
    }
    (rows, wrote)
}

/// Has every worker with a task write what [`answer`] gives and submit, until none has one, and gives the worker that last wrote each path. Every result is taken.
fn carry(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> BTreeMap<String, SessionId> {
    carry_with(repo, backend, host, &|_| None)
}

/// As [`carry`], with `text` giving what a worker writes at a path in place of its standard text, and the map's file for a node.
fn carry_with(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    text: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<String, SessionId> {
    carry_until(repo, backend, host, text, &|_| false)
}

/// As [`carry_with`], stopping before it answers a task once `until` holds of the host.
fn carry_until(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    text: &dyn Fn(&str) -> Option<String>,
    until: &dyn Fn(&TestHost) -> bool,
) -> BTreeMap<String, SessionId> {
    let mut by = BTreeMap::new();
    let mut last = String::new();
    for _ in 0..100 {
        host.arc().drained();
        if until(host) {
            return by;
        }
        let busy: Vec<SessionId> = (host.status(calls::Status {}).crew.into_iter())
            .filter(|w| w.task.is_some())
            .map(|w| w.session)
            .collect();
        if busy.is_empty() && host.continue_blast() {
            continue;
        }
        if busy.is_empty() {
            return by;
        }
        for id in busy {
            let (_, launch, _) = (backend.launched().into_iter())
                .find(|(i, _, _)| *i == id)
                .unwrap();
            let dir = backend.worktree(&repo.0, launch.name());
            let brief = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
            let layer = layer_of(host, &id).unwrap_or_default();
            let (mut rows, mut wrote) = answer(&layer, &brief.as_str(), &dir, text);
            if layer == "bodies" {
                let (shown, more) = show_changed(&brief.as_str(), &dir);
                rows.push_str(&shown);
                wrote.extend(more);
            }
            last = format!("{}: {}", launch.name(), brief.as_str());
            let taken = (host.done_stating(&id, "as briefed", &rows)).unwrap_or_else(|error| {
                let events: Vec<String> = (host.events(calls::Events { since: None }).iter())
                    .map(common::event_text)
                    .collect();
                let copies: Vec<String> = (brief.as_str().lines())
                    .filter(|line| line.contains("skeleton/src/lib.rs`"))
                    .filter_map(first_quoted)
                    .map(|path| format!("{path}:\n{:?}", common::text_of(dir.join(path))))
                    .collect();
                panic!(
                    "{error:?}\nthe brief: {last}\nthe rows: {rows}\nthe copies: {}\nthe events:\n{}",
                    copies.join("\n"),
                    events.join("\n")
                )
            });
            assert_eq!(taken, Taken::default(), "{}", launch.name());
            for path in wrote {
                by.insert(path, id.clone());
            }
        }
    }
    panic!("the changes did not settle; the last brief:\n{last}");
}

/// A project whose design the code layers carried at its job's start, with the host started, and the worker that wrote `src/lib.rs`.
fn carried(name: &str, backend: &FakeBackend) -> (Repo, TestHost, SessionId) {
    carried_in(Repo::new(name, &[("design/items.fair", DESIGN)]), backend)
}

/// As [`carried`], in `repo`, whose design the test wrote.
fn carried_in(repo: Repo, backend: &FakeBackend) -> (Repo, TestHost, SessionId) {
    let host = repo.start(backend);
    host.poke();
    let by = carry(&repo, backend, &host);
    assert!(
        common::text_of(repo.0.join("src/lib.rs"))
            .unwrap()
            .starts_with(CODE)
    );
    let bodies = by["src/lib.rs"].clone();
    (repo, host, bodies)
}

/// The root with one more line.
fn root_with(line: &str) -> String {
    format!("{ROOT}{line}")
}

/// The events raised after `from` that hold a change or ask.
fn held_or_asked(host: &TestHost, from: Option<EventId>) -> Vec<String> {
    (host.events(calls::Events { since: from }).into_iter())
        .filter(|e| {
            matches!(
                e.fact(),
                Fact::Asked(_)
                    | Fact::Stalled { .. }
                    | Fact::Engine(
                        Said::Uncarried { .. }
                            | Said::Departs(_)
                            | Said::Conflicted(_)
                            | Said::Stuck { .. }
                    )
            )
        })
        .map(|e| common::event_text(&e))
        .collect()
}

/// The record's line for an output.
fn output_line(repo: &Repo, path: &str) -> String {
    let carry = common::text_of(repo.0.join(".fair/carry")).unwrap();
    carry
        .lines()
        .find(|l| l.starts_with(&format!("output\t{path}\t")))
        .unwrap_or_default()
        .to_owned()
}

/// The record's line for `path`, up to the blob it names, as it would name HEAD's.
fn head_line(repo: &Repo, path: &str) -> String {
    let blob = repo.git(&["rev-parse", &format!("HEAD:{path}")]);
    format!("output\t{path}\t{blob}")
}

/// The record's line for `path`, up to the blob it names.
fn recorded(repo: &Repo, path: &str) -> String {
    let line = output_line(repo, path);
    line.split('\t').take(3).collect::<Vec<_>>().join("\t")
}

/// Commits `files` as the user's own edit on the job branch.
fn commit_edit(repo: &Repo, files: &[(&str, &str)]) {
    for (path, text) in files {
        repo.write(path, text);
    }
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Edit"]);
}

/// Looks for what was committed and gives its reader `reading`.
fn read_as(host: &TestHost, given: Given) {
    host.arc().poke();
    host.arc().drained();
    let reader = host.status(calls::Status {}).reading.unwrap_or_else(|| {
        panic!(
            "no reading: {:?} {:?}",
            host.status(calls::Status {}),
            host.events(calls::Events { since: None })
        )
    });
    host.arc()
        .brief(&Caller::worker(&reader), calls::Brief {})
        .unwrap();
    let told = common::told(&*host.arc(), &reader, || {
        let given = host
            .arc()
            .reading(&Caller::worker(&reader), calls::Reading { given });
        host.arc().drained();
        given
    })
    .unwrap();
    let refused = told
        .iter()
        .find(|told| matches!(told, Told::Engine(Tell::Refused(_))));
    assert!(refused.is_none(), "{told:?}");
}

#[test]
fn a_design_edit_carries_the_code_layers_in_order_and_lands_one_commit() {
    let repo = Repo::new("order", &[]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/items.fair", DESIGN);
    host.poke();

    // The map places the nodes while the skeleton keeps the manifest, and the bodies wait on the skeleton.
    assert!(worker(&host, &repo, &backend, "bodies").is_none());
    let (map, _) = worker(&host, &repo, &backend, "module_map").unwrap();
    let brief = host
        .brief(&Caller::worker(&map), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        brief.contains("`item_state`, placed nowhere yet"),
        "{brief}"
    );
    let rows =
        "item_state\tsrc/lib.rs\nmax_items\tsrc/lib.rs\nitem\tsrc/lib.rs\ncount\tsrc/lib.rs\n";
    assert_eq!(
        host.done_stating(&map, "map", rows).unwrap(),
        Taken::default()
    );
    assert!(worker(&host, &repo, &backend, "bodies").is_none());

    // The file the map placed comes into the change: its tree copy waits on its placing, and its code on the tree.
    let tree = repo.at(".fair/layers/app/skeleton/src/lib.rs");
    let by = carry(&repo, &backend, &host);
    assert!(by.contains_key(&tree), "{by:?}");

    // The change landed as one commit on the scratch branch, after the open rows the start found.
    assert_eq!(repo.git(&["branch", "--show-current"]), "fair/scratch");
    let landed = repo.git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(landed.starts_with("Carry design change c1"), "{landed}");
    for path in [
        ".fair/layers/app/skeleton/Cargo.toml",
        ".fair/layers/app/skeleton/src/lib.rs",
        "Cargo.toml",
        "src/lib.rs",
        TIES_PATH,
        ".fair/carry",
    ] {
        let path = repo.at(path);
        assert!(landed.contains(&path), "{path} missing from {landed}");
    }
    assert_eq!(repo.read("src/lib.rs"), CODE);
    assert_eq!(repo.read(&tree), TREE);
    let ties = repo.read(TIES_PATH);
    let placed = format!(
        "{}\t{}:src/lib.rs\t\tplaces\t",
        repo.id("max_items"),
        crate_key(&repo.0, "app").unwrap()
    );
    assert!(ties.contains(&placed), "{ties}");

    // An edit to one rule plans the bodies of its file alone, on the worker that wrote it.
    let launched = backend.launched().len();
    repo.write(
        "design/items.fair",
        &DESIGN.replace("`count` ≤ max_items", "`count` < max_items"),
    );
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    assert_eq!(backend.launched().len(), launched);
    let bodies = task_worker(&host, change, "bodies");
    assert!(backend.woken().contains(&bodies));
    let brief = host
        .brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("- `src/lib.rs`"), "{brief}");
    assert_eq!(
        done_shown((&host, &repo, &backend), &bodies, "carried").unwrap(),
        Taken::default()
    );
    finish_comments(&host, &repo, &backend);
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // A run of the code with a note plans its bodies alone, and the note reaches the brief.
    let note = "Tighten the bound.";
    let change = began(
        &host,
        &format!(r#"{{"paths":["src/lib.rs"],"note":{note:?}}}"#),
    );
    assert_eq!(task_layers(&host, change), ["bodies"]);
    assert_eq!(task_worker(&host, change, "bodies"), bodies);
    let brief = host
        .brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains(note), "{brief}");
    assert_eq!(
        host.done_stating(&bodies, "unchanged", "").unwrap(),
        Taken::default()
    );
    finish_comments(&host, &repo, &backend);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn a_layers_model_setting_reaches_that_layers_workers_alone() {
    let settings = "[models]\nmodule_map = \"haiku\"\n";
    let repo = Repo::init("model", ROOT, &[(SETTINGS, settings)]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/items.fair", DESIGN);
    host.poke();
    carry(&repo, &backend, &host);

    let models: Vec<(String, Option<String>)> = (backend.launched().into_iter())
        .filter_map(|(id, launch, _)| {
            let layer = layer_of(&host, &id)?;
            Some((layer, launch.model().map(ToString::to_string)))
        })
        .collect();
    let of = |layer: &str| -> Vec<Option<&str>> {
        (models.iter())
            .filter(|(l, _)| l == layer)
            .map(|(_, m)| m.as_deref())
            .collect()
    };
    assert_eq!(of("module_map"), [Some("haiku")], "{models:?}");
    assert!(
        of("bodies").iter().all(|m| *m != Some("haiku")),
        "{models:?}"
    );
}

#[test]
fn a_reader_runs_its_model_setting_and_else_the_light_tier() {
    let sonnet: &[(&str, &str)] = &[(SETTINGS, "model_reader = \"sonnet\"\n")];
    for (files, model) in [(sonnet, "sonnet"), (&[][..], "light")] {
        let repo = Repo::init("reader-model", ROOT, files);
        let backend = FakeBackend::new();
        let host = repo.start(&backend);
        repo.write("design/items.fair", DESIGN);
        repo.git(&["add", "."]);
        repo.git(&["commit", "--quiet", "-m", "Edit the design"]);
        host.poke();

        let readers = backend.readers();
        assert_eq!(
            readers[0].1.model().map(ToString::to_string).as_deref(),
            Some(model)
        );
    }
}

/// A run that names a model runs its change on it, and the next change, on another model, runs on a new seat while the run's session stays idle, since an idle background seat takes no room.
#[test]
fn a_run_that_names_a_model_runs_its_change_on_it_and_the_next_change_goes_back() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("run-model", &backend);
    let model_of = |id: &SessionId| {
        let launched = backend.launched();
        let found = launched.iter().find(|(i, _, _)| i == id).unwrap();
        found.1.model().map(ToString::to_string)
    };
    let change = began(&host, r#"{"layers":["bodies"],"model":"opus"}"#);
    let opus = task_worker(&host, change, "bodies");
    assert_eq!(model_of(&opus).as_deref(), Some("opus"));
    carry(&repo, &backend, &host);

    let design = repo.read("design/items.fair");
    write(
        &repo.0,
        "design/items.fair",
        &design.replace("`count` ≤ max_items", "`count` < max_items"),
    );
    repo.git(&["commit", "--quiet", "-am", "Edit the rule"]);
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let standard = task_worker(&host, change, "bodies");
    assert_ne!(standard, opus);
    assert_eq!(model_of(&standard).as_deref(), Some("standard"));
    assert!(!backend.removed().contains(&opus));
}

#[test]
fn a_stuck_task_holds_its_change_until_the_user_resolves_it() {
    let repo = Repo::new("holdmap", &[]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/items.fair", DESIGN);
    host.poke();
    for _ in 0..=fair_carry::HOST_RELAUNCHES {
        let (map, _) = worker(&host, &repo, &backend, "module_map").unwrap();
        backend.set_state(&map, SessionState::Blocked);
        host.observe_workers().unwrap();
    }

    // After exhausting host relaunches, the stuck task holds the change and nothing lands.
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    assert!(matches!(&decisions[0], Decision::Stuck { .. }));
    let retry = decisions[0]
        .offers()
        .into_iter()
        .find(|offer| matches!(offer, Decided::Retry { .. }))
        .expect("stuck task offers retry");
    let before = repo.git(&["rev-parse", "HEAD"]);
    assert!(host.status(calls::Status {}).slot.change.is_some());

    // Relaunching resolves it, and the change lands whole.
    host.decide_engine(retry).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    carry(&repo, &backend, &host);
    let landed = repo.git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(landed.starts_with("Carry design change c1"), "{landed}");
    assert!(landed.contains("src/lib.rs"), "{landed}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn existing_code_is_adopted_before_a_design_edit_reaches_it() {
    let code = CODE.replace("= 100", "= 50");
    let repo = Repo::init(
        "adopt",
        ROOT,
        &[
            ("design/items.fair", DESIGN),
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", &code),
        ],
    );
    repo.write(TIES_PATH, "max_items\tapp:src/lib.rs\tMAX_ITEMS\tcarries\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Tie the cap"]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    // An edit made before the host first cuts waits for the first carry.
    repo.write(
        "design/items.fair",
        &DESIGN.replace("`count` ≤ max_items", "`count` < max_items"),
    );
    host.poke();

    // The adoption lands the stubbed tree and the record, and no code.
    let first = carry(&repo, &backend, &host);
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(
        subjects.contains("Adopt existing outputs in c1"),
        "{subjects}"
    );
    assert_eq!(repo.read("src/lib.rs"), code);
    let tree = repo.read(".fair/layers/app/skeleton/src/lib.rs");
    assert!(tree.contains("pub fn fits(count: i64) -> bool"), "{tree}");
    assert!(!tree.contains("count < MAX_ITEMS"), "{tree}");
    assert_eq!(
        recorded(&repo, "src/lib.rs"),
        head_line(&repo, "src/lib.rs")
    );
    assert!(!first.contains_key("src/lib.rs"), "{first:?}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(host.status(calls::Status {}).slot.decisions, Vec::new());
    assert!(
        !host
            .events(calls::Events { since: None })
            .iter()
            .any(|e| matches!(
                e.fact(),
                Fact::Engine(Said::Uncarried { .. } | Said::Departs(_) | Said::BlastAsked { .. })
            ))
    );
}

#[test]
fn adopted_code_stays_carried_through_the_pass_that_ties_it() {
    let repo = Repo::new(
        "adopt-pass",
        &[
            ("design/items.fair", DESIGN),
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", CODE),
        ],
    );
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    carry(&repo, &backend, &host);
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(
        subjects.contains("Decide a pass's batches in"),
        "{subjects}"
    );
    let status = host.status(calls::Status {});
    assert_eq!((status.slot.change, status.slot.stale), (None, Vec::new()));
}

#[test]
fn a_new_code_file_in_a_carried_root_is_imported_and_nothing_else_is_rewritten() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("newfile", &backend);
    let first = repo.git(&["rev-parse", "HEAD"]);

    // The user writes a new file, with a row that places a node in it.
    let extra = "//! Doubles a count.\n\npub fn twice(n: i64) -> i64 {\n    n * 2\n}\n";
    repo.write("src/extra.rs", extra);
    host.poke();
    carry(&repo, &backend, &host);

    // The import lands the new file's tree copy and records the file as the user's, and leaves the rest.
    let subjects = repo.git(&["log", "--format=%s", &format!("{first}..HEAD")]);
    assert!(subjects.contains("Adopt existing outputs in"), "{subjects}");
    assert_eq!(repo.read("src/extra.rs"), extra);
    assert_eq!(repo.read("src/lib.rs"), CODE);
    let copy = repo.read(".fair/layers/app/skeleton/src/extra.rs");
    assert!(copy.contains("pub fn twice(n: i64) -> i64"), "{copy}");
    assert_eq!(
        recorded(&repo, "src/extra.rs"),
        head_line(&repo, "src/extra.rs")
    );
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    // Once imported, the file plans nothing more.
    host.poke();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn the_todo_example_carries_every_code_layer() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/todo");
    let read = |path: &str| common::text_of(example.join(path)).unwrap();
    let paths = [
        "design/items.fair",
        "design/vocab.fair",
        "design/world.fair",
        "design/meta/ids.tsv",
        "Cargo.toml",
        "src/lib.rs",
    ];
    let texts: Vec<String> = paths.iter().map(|p| read(p)).collect();
    let files: Vec<(&str, &str)> = paths
        .iter()
        .copied()
        .zip(texts.iter().map(String::as_str))
        .collect();
    let repo = Repo::init("todo", &read(ROOT_PATH), &files);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    carry(&repo, &backend, &host);
    let items = read("design/items.fair");
    repo.write(
        "design/items.fair",
        &items.replace("max_items: int = 100", "max_items: int = 50"),
    );
    host.poke();
    // The doc the example ships declares no node's item, so this change writes the code: the item list's, with an item of each node of the example.
    // Because `deliver.verify spec` carries its deterministic `oracle` layer on initial startup alongside code, the `max_items` edit updates `MAX_ITEMS` in place.
    let by = carry(&repo, &backend, &host);
    let code = repo.read("src/lib.rs");
    assert!(by.contains_key("src/lib.rs"), "{by:?}");
    assert!(
        code.contains("pub enum ItemState")
            && code.contains("pub struct Item")
            && code.contains("pub const MAX_ITEMS: i64 =")
            && code.contains("pub fn fits(count: i64) -> bool")
            && code.contains("pub fn todos()")
            && !code.contains("pub fn may_reopen()"),
        "{code}"
    );
    assert!(
        repo.read("verify/vectors.jsonl").contains("max_items"),
        "deliver.verify oracle layer should write verify/vectors.jsonl"
    );
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(subjects.contains("Carry design change"), "{subjects}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

/// A crate folder that holds a manifest and no code is no code to adopt: the host's first change carries the crate whole from its design, with its skeleton and bodies tasks waiting on the module map, and no design edit or run is needed.
#[test]
fn a_crate_with_a_manifest_and_no_code_is_carried_whole_at_the_jobs_start() {
    let files = [("Cargo.toml", MANIFEST), ("design/items.fair", DESIGN)];
    let repo = Repo::init("blank", ROOT, &files);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    let first = host
        .status(calls::Status {})
        .slot
        .change
        .expect("the first change carries the crate")
        .id;
    let layers = task_layers(&host, first);
    for layer in ["module_map", "skeleton", "bodies"] {
        assert!(layers.iter().any(|l| l == layer), "{layers:?}");
    }
    let seated = |layer: &str| {
        (tasks_of(&host, first, layer).into_iter())
            .filter(|(_, worker)| worker.is_some())
            .count()
    };
    assert!(seated("module_map") > 0);
    assert_eq!(
        (seated("skeleton"), seated("bodies")),
        (0, 0),
        "the skeleton and the bodies wait on the module map"
    );
    let by = carry(&repo, &backend, &host);
    assert!(by.contains_key("src/lib.rs"), "{by:?}");
    assert_eq!(repo.read("src/lib.rs"), CODE);
    assert_eq!(repo.read("Cargo.toml"), MANIFEST);
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(!subjects.contains("Adopt existing outputs"), "{subjects}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

const PARTS: &str = "# fair\nenum colour = red | blue\nconst max_a: int = 10\nvar count_a: int\nrule r_a must then count_a ≤ max_a\nconst max_b: int = 20\nvar count_b: int\nrule r_b must then count_b ≤ max_b\n\nsection many\n";

/// `count` public functions of `lines` lines each, after a module doc.
fn source(doc: &str, name: &str, count: usize, lines: usize) -> String {
    let mut text = format!("//! {doc}\n");
    for i in 0..count {
        let _ = write!(text, "\npub fn {name}{i}() -> u32 {{\n");
        for _ in 4..lines {
            text.push_str("    // a step\n");
        }
        text.push_str("    0\n}\n");
    }
    text
}

/// The sections of [`two_crates_under`] that size its bodies modules, one per module.
fn bulk() -> String {
    let long = "a long value ".repeat(150);
    let mut text = "# fair\n".to_owned();
    for module in ["a_lib", "a_x", "b_lib", "b_y"] {
        let _ = writeln!(text, "\nsection bulk_{module}");
        for i in 0..10 {
            let _ = writeln!(text, "const {module}_{i}: text = \"{long}\"");
        }
    }
    text
}

/// A repository of two crates, `a` and `b`, each of two modules of about
/// 1,600 lines that read a section of about 20,000 characters of design, so
/// no two modules share a tile, under `root` and with `extra` files, whose
/// rows place each node.
fn two_crates_under(name: &str, root: &str, extra: &[(&str, &str)]) -> Repo {
    let manifest = |root: &str| format!("[package]\nname = \"{root}\"\nversion = \"0.1.0\"\n");
    let rows: String = [
        "colour\ta:src/lib.rs",
        "max_a\ta:src/x.rs",
        "count_a\ta:src/x.rs",
        "r_a\ta:src/x.rs",
        "max_b\tb:src/lib.rs",
        "count_b\tb:src/y.rs",
        "r_b\tb:src/y.rs",
        "bulk_a_lib\ta:src/lib.rs",
        "bulk_a_x\ta:src/x.rs",
        "bulk_b_lib\tb:src/lib.rs",
        "bulk_b_y\tb:src/y.rs",
    ]
    .map(|row| format!("{row}\t\tplaces\tworker\t\tthe module\n"))
    .concat();
    let krate = |root: &str| format!("# fair\nvia deliver.code {{ path = \"../{root}\" }}\n");
    let mut files: Vec<(String, String)> = vec![
        ("design/a/a.fair".to_owned(), krate("a")),
        ("design/b/b.fair".to_owned(), krate("b")),
        ("design/parts.fair".to_owned(), PARTS.to_owned()),
        ("design/bulk.fair".to_owned(), bulk()),
    ];
    for (root, other) in [("a", "x"), ("b", "y")] {
        let lib = (source("The crate root.", "f", 160, 10)).replacen(
            '\n',
            &format!("\n\nmod {other};\n"),
            1,
        );
        let work = source("The work.", "g", 400, 4);
        files.push((format!("{root}/Cargo.toml"), manifest(root)));
        files.push((format!("{root}/src/lib.rs"), lib));
        files.push((format!("{root}/src/{other}.rs"), work));
    }
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .chain(extra.iter().copied())
        .collect();
    let repo = Repo::init(name, root, &refs);
    repo.write(TIES_PATH, &rows);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Place the nodes"]);
    repo
}

/// [`two_crates_under`] with a check that fails as a build does: a use of
/// what an edit adds fails unless the edit that adds it is beside it, and a
/// `mod` line fails without its file.
const BUILDS: &str =
    "# fair 1.0\ndeliver.check builds { program = \"sh\", args = [\"builds.sh\"] }\n";

const BUILDS_SH: &str = "if grep -q crate::z a/src/x.rs && ! grep -q 'mod z;' a/src/lib.rs; then echo 'unresolved import crate::z'; exit 1; fi\n\
                         if grep -q 'mod z;' a/src/lib.rs && [ ! -f a/src/z.rs ]; then echo 'file not found for module z'; exit 1; fi\n";

/// [`two_crates_under`] [`BUILDS`], adopted and carried once, with the host started.
fn built_crates(name: &str, backend: &FakeBackend) -> (Repo, TestHost) {
    let repo = two_crates_under(name, BUILDS, &[("builds.sh", BUILDS_SH)]);
    let host = repo.start(backend);
    carry(&repo, backend, &host);
    repo.write("design/parts.fair", &PARTS.replace("= 10", "= 11"));
    host.poke();
    carry(&repo, backend, &host);
    (repo, host)
}

/// The tasks of `change` whose stage is `layer`, by place, each with its worker.
fn tasks_of(host: &TestHost, change: impl Spelled, layer: &str) -> Vec<(usize, Option<SessionId>)> {
    let (shown, seated) = host.change_shown(&change.spelled()).unwrap();
    (shown.tasks.iter().enumerate())
        .filter(|(_, t)| common::layer_of(&t.stage) == layer)
        .map(|(place, t)| {
            let worker = seated
                .iter()
                .find(|(task_id, _)| *task_id == t.id)
                .map(|(_, session)| session.clone());
            (place, worker)
        })
        .collect()
}

/// The change a run of `ask` began, once the host read what it waited on.
fn began(host: &TestHost, ask: &str) -> ChangeId {
    host.run_with(&common::ask(ask).unwrap()).unwrap();
    host.status(calls::Status {})
        .slot
        .change
        .expect("the run began a change")
        .id
}

/// The worker on the first task of `change` whose stage is `layer`.
fn task_worker(host: &TestHost, change: impl Spelled, layer: &str) -> SessionId {
    let tasks = tasks_of(host, change, layer);
    tasks
        .into_iter()
        .next()
        .and_then(|(_, worker)| worker)
        .expect("a worker holds the task")
}

#[test]
fn a_rule_edit_in_two_crates_runs_the_bodies_of_its_module_alone() {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("two", &backend);
    let y = repo.at("b/src/y.rs");
    let by = carry(&repo, &backend, &host);
    assert!(by.is_empty(), "{by:?}");

    repo.write(
        "design/parts.fair",
        &PARTS
            .replace("= 10", "= 11")
            .replace("count_b ≤", "count_b <"),
    );
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    let bodies = tasks_of(&host, change, "bodies");
    assert_eq!(
        bodies.len(),
        1,
        "{:?}",
        host.shown(&change.spelled()).unwrap()
    );
    let worker = bodies[0].1.clone().unwrap();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains(&format!("- `{y}`")), "{brief}");
    assert_eq!(
        done_shown((&host, &repo, &backend), &worker, "as briefed").unwrap(),
        Taken::default()
    );
    finish_comments(&host, &repo, &backend);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

/// The module edit: `mod z;` in a's lib.rs, a new a/src/z.rs, and a use of
/// it in a/src/x.rs, which another tile writes. Commits it and returns the
/// edited lib.rs and x.rs.
fn commit_module(repo: &Repo) -> (String, String) {
    let read = |path: &str| common::text_of(repo.0.join(path)).unwrap();
    let lib = read("a/src/lib.rs").replacen('\n', "\n\nmod z;\n", 1);
    let x = read("a/src/x.rs").replacen("    0", "    crate::z::KINDS", 1);
    let z = "//! The kinds.\n\npub const KINDS: u32 = 2;\n";
    commit_edit(
        repo,
        &[
            ("a/src/lib.rs", &lib),
            ("a/src/x.rs", &x),
            ("a/src/z.rs", z),
        ],
    );
    (lib, x)
}

#[test]
fn an_edit_that_spans_tiles_carries_back_and_settles_as_it_left_the_code() {
    use fair_form::{Format as _, Json};

    let backend = FakeBackend::new();
    let (repo, host) = built_crates("spans", &backend);
    let feed = host.feed(&Caller::default());
    let before = host.newest();
    let (lib, x) = commit_module(&repo);
    let kinds = ["a/src/lib.rs", "a/src/x.rs", "a/src/z.rs"]
        .map(|path| (path.parse().unwrap(), EditKind::TechnicalChange));
    read_as(
        &host,
        Given {
            intent: common::sent("Add a module."),
            kinds: kinds.into(),
            polish: common::sent("A note."),
            parts: Vec::new(),
            origins: BTreeMap::new(),
        },
    );
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let (shown, _) = host.change_shown(&running.spelled()).unwrap();
    let back = (shown.tasks.iter()).all(|t| t.direction.to_string() == "back");
    assert!(back, "{shown:?}");

    // The carry back carries the public edit to the design, keeps the code as the person left it,
    // and no later task writes it again.
    let back_worker = task_worker(&host, running, "bodies");
    host.brief(&Caller::worker(&back_worker), calls::Brief {})
        .unwrap();
    let back_dir = worker_dir(&backend, &repo, &back_worker);
    // The task grants the design's edits, but only the host records a comparison.
    let confirmed = back_dir.join("design/meta/confirmed.tsv");
    let recorded = common::text_of(&confirmed);
    let Json(call) =
        Json::<fair_project::ToolCall>::read_bytes(br#"{"op":"confirm","all":true}"#).unwrap();
    let answered = host
        .design(&Caller::worker(&back_worker), calls::Design { call })
        .unwrap();
    let words = fair_base::Plainly(&answered).to_string();
    assert!(words.contains("only the host records"), "{words}");
    assert_eq!(common::text_of(&confirmed), recorded);
    let was_parts = common::text_of(back_dir.join("design/parts.fair")).unwrap();
    write(
        &back_dir,
        "design/parts.fair",
        &format!("{was_parts}const kinds: int = 2\n"),
    );
    assert_eq!(
        host.done(&back_worker, "add kinds constant from z.rs")
            .unwrap(),
        Taken::default()
    );
    carry(&repo, &backend, &host);
    assert_eq!(repo.git(&["show", "HEAD:a/src/lib.rs"]), lib.trim_end());
    assert_eq!(repo.git(&["show", "HEAD:a/src/x.rs"]), x.trim_end());
    assert_eq!(held_or_asked(&host, before), Vec::<String>::new());
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let head = repo.git(&["rev-parse", "HEAD"]);
    host.drained();
    let expected = format!("settled at `{head}`");
    assert!(
        feed.try_iter().any(|item| {
            let line = match &item {
                FeedItem::Raised(event) => common::event_text(event),
                FeedItem::Worker(told) => common::render_told(told),
                FeedItem::Unsaved(error) => Plainly(error).to_string(),
            };
            line.contains(&expected)
        }),
        "no line on the feed held {expected}"
    );
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
}

#[test]
fn two_workers_that_submit_at_once_both_have_their_results_accepted() {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("together", &backend);
    let parts = PARTS.replace("= 10", "= 12").replace("= 20", "= 21");
    commit_edit(&repo, &[("design/parts.fair", &parts)]);
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let held: Vec<(SessionId, TaskId)> = (host.status(calls::Status {}).crew.into_iter())
        .filter_map(|w| Some((w.session, w.task?)))
        .take(2)
        .collect();
    assert_eq!(held.len(), 2, "two tasks run at once");
    // Each worker changes the code of the node its brief names.
    let rows: Vec<String> = (held.iter())
        .map(|(worker, _)| {
            let brief = host
                .brief(&Caller::worker(worker), calls::Brief {})
                .unwrap()
                .as_str();
            show_changed(&brief, &worker_dir(&backend, &repo, worker)).0
        })
        .collect();
    let service = host.arc();
    std::thread::scope(|scope| {
        let submits: Vec<_> = (held.iter().zip(&rows))
            .map(|((worker, _), rows)| {
                let service = &service;
                scope.spawn(move || {
                    common::stage_ties(&**service, worker, &common::stated_rows(rows))?;
                    service.submit(
                        &Caller::worker(worker),
                        calls::Submit {
                            summary: common::sent("as briefed"),
                            ..calls::Submit::default()
                        },
                    )
                })
            })
            .collect();
        for submit in submits {
            submit.join().unwrap().unwrap();
        }
    });
    host.arc().drained();
    // A change that landed took both results; one still running shows each accepted.
    if let Ok(Details::Change { change: shown, .. }) = host.shown(&change.spelled()) {
        for (_, task) in &held {
            let view = shown.tasks.iter().find(|t| t.id == *task).unwrap();
            assert_eq!(view.state, TaskState::Accepted, "{task}: {shown:?}");
        }
    }
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn a_carry_workers_finding_on_another_file_wakes_its_code_task_with_the_finding() {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("found", &backend);
    repo.write("design/parts.fair", &PARTS.replace("= 10", "= 12"));
    host.poke();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let bodies = tasks_of(&host, running, "bodies");
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let worker = bodies[0].1.clone().unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let said = "y.rs must check count_b against the new cap.";
    let found = Report::Open {
        targets: Vec::new(),
        at: "b/src/y.rs".parse().unwrap(),
        kind: ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(common::sent(said)).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report: found })
        .unwrap();
    host.arc().drained();
    assert_eq!(tasks_of(&host, running, "bodies").len(), 2);

    // The woken task's brief names the open row on its file, which the land leaves open.
    assert_eq!(
        done_shown((&host, &repo, &backend), &worker, "as briefed").unwrap(),
        Taken::default()
    );
    let woken = tasks_of(&host, running, "bodies")[1].clone();
    let other = woken.1.unwrap();
    let brief = host
        .brief(&Caller::worker(&other), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("Open rows on this task's work"), "{brief}");
    carry(&repo, &backend, &host);
    let rows = repo.read(".fair/findings");
    assert!(rows.contains(said), "{rows}");
}

/// A skeleton worker's finding on the code its bodies write asks for no seam: the bodies task runs after the skeleton's, so the skeleton's result is accepted and the bodies' brief carries the row.
#[test]
fn a_skeleton_workers_finding_on_the_code_its_bodies_write_blocks_nothing_and_reaches_the_bodies_brief()
 {
    let repo = Repo::new("skeleton-finding", &[("design/items.fair", DESIGN)]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    let (map, map_dir) = worker(&host, &repo, &backend, "module_map").unwrap();
    let brief = host.brief(&Caller::worker(&map), calls::Brief {}).unwrap();
    let (rows, _) = answer("module_map", &brief.as_str(), &map_dir, &|_| None);
    host.done_stating(&map, "placed", &rows).unwrap();

    let (skeleton, dir) = lib_worker(&host, &repo, &backend, "skeleton").unwrap();
    let brief = host
        .brief(&Caller::worker(&skeleton), calls::Brief {})
        .unwrap();
    let said = "src/lib.rs must take the cap from MAX_ITEMS.";
    let found = Report::Open {
        targets: Vec::new(),
        at: "src/lib.rs".parse().unwrap(),
        kind: ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(common::sent(said)).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&skeleton), calls::Finding { report: found })
        .unwrap();
    host.arc().drained();
    let inventory = host
        .arc()
        .ties(
            &Caller::worker(&skeleton),
            calls::Ties {
                pending: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(
        inventory.lines().any(|line| line.contains("Requested edit")
            && line.contains("src/lib.rs")
            && line.contains("waits on this task")),
        "{inventory}"
    );
    let (rows, _) = answer("skeleton", &brief.as_str(), &dir, &|_| None);
    assert_eq!(
        host.done_stating(&skeleton, "as briefed", &rows).unwrap(),
        Taken::default()
    );
    let status = host.status(calls::Status {});
    assert_eq!(status.slot.decisions, Vec::new(), "{status:?}");

    let (bodies, _) = lib_worker(&host, &repo, &backend, "bodies").unwrap();
    let brief = host
        .brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("Open rows on this task's work"), "{brief}");
    assert!(brief.contains(said), "{brief}");
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn a_changed_node_in_a_module_with_no_rule_edit_plans_bodies_whose_brief_names_it_and_is_accepted_with_no_review()
 {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("placednode", &backend);
    // `max_a` is placed in a module of crate `a`, and its text changes with no rule edit.
    repo.write("design/parts.fair", &PARTS.replace("= 10", "= 14"));
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    let worker = tasks_of(&host, change, "bodies")[0].1.clone().unwrap();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();

    // The task's result, which changes the code that carries the node, is accepted on its checks, and no reviewer launches.
    let before = backend.reviewers().len();
    let done = done_shown((&host, &repo, &backend), &worker, "as briefed");
    assert_eq!(backend.reviewers().len(), before, "{done:?}");
    assert!(done.is_ok(), "{done:?}");

    // The worker's brief names the changed node, and no node that did not change.
    let changed = (brief.lines())
        .find(|line| line.starts_with("The design nodes this change added or changed"))
        .unwrap_or_else(|| panic!("the brief names no changed node: {brief}"));
    assert!(changed.contains("`max_a`"), "{changed}");
    assert!(!changed.contains("count_a"), "{changed}");
}

#[test]
fn a_changed_function_placed_in_a_module_with_no_item_for_it_plans_its_bodies_and_is_accepted_with_no_review()
 {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("placedfn", &backend);
    // A design commit adds `spare` and places it in a module of crate `a` that holds no item for it.
    let with_spare = |body: u32| format!("{PARTS}fn spare(v: int) → int = {body}\n");
    repo.write("design/parts.fair", &with_spare(1));
    let table = repo.read(TIES_PATH);
    repo.write(
        TIES_PATH,
        &format!("{table}spare\ta:src/x.rs\t\tplaces\tworker\t\tthe module\n"),
    );
    host.poke();
    carry(&repo, &backend, &host);

    // A design commit changes its text.
    repo.write("design/parts.fair", &with_spare(2));
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    let worker = tasks_of(&host, change, "bodies")[0].1.clone().unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    // The task's result, which changes the code that carries the node, is accepted on its checks, and no reviewer launches.
    let before = backend.reviewers().len();
    let done = done_shown((&host, &repo, &backend), &worker, "as briefed");
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(backend.reviewers().len(), before);
}

#[test]
fn a_rule_added_under_an_effect_placed_in_a_module_plans_its_module_with_the_rule_changed() {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("nestedrule", &backend);
    // A design commit adds a machine whose step calls the effect `bump`, and places them in a module of crate `a`.
    let effect = format!(
        "{PARTS}enum tally_state = idle | busy\nenum tally_event = go\nrecord tally {{ state: tally_state, n: int }}\nmachine tallies over tally.state on tally_event initial idle otherwise stay\n  idle on go → busy do bump\neffect bump writes n\n"
    );
    repo.write("design/parts.fair", &effect);
    let placed: String = ["tally_state", "tally_event", "tally", "tallies", "bump"]
        .map(|node| format!("{node}\ta:src/x.rs\t\tplaces\tworker\t\tthe module\n"))
        .concat();
    let table = repo.read(TIES_PATH);
    repo.write(TIES_PATH, &format!("{table}{placed}"));
    host.poke();
    carry(&repo, &backend, &host);

    // A design commit adds a rule under the effect, and nothing else.
    repo.write(
        "design/parts.fair",
        &format!("{effect}  rule bump_sets must then n' := 1\n"),
    );
    host.poke();

    // The change it begins carries the bodies of the module that carries the effect.
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let layers = task_layers(&host, change);
    assert!(layers.iter().any(|layer| layer == "bodies"), "{layers:?}");
    let worker = tasks_of(&host, change, "bodies")[0].1.clone().unwrap();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let heard = common::heard(&brief);
    assert!(
        (heard.lines()).any(|line| line.starts_with("- `a/src/x.rs`") && line.contains("`bump`")),
        "{heard}"
    );
}

#[test]
fn an_unsatisfiable_report_on_a_node_another_tile_writes_wakes_that_tiles_task_and_reaches_only_it()
{
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("unsat", &backend);
    repo.write("design/parts.fair", &PARTS.replace("= 10", "= 12"));
    host.poke();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let bodies = tasks_of(&host, running, "bodies");
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let worker = bodies[0].1.clone().unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let said = "max_b cannot hold with the new cap.";
    let found = Report::Open {
        targets: Vec::new(),
        at: "max_b".parse().unwrap(),
        kind: ReportKind::UNSATISFIABLE,
        text: fair_project::NonBlankWords::try_from(common::sent(said)).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report: found })
        .unwrap();
    host.arc().drained();

    // The task of the tile that writes the node's code wakes and lists the row, which the reporter's own task does not.
    let tasks = tasks_of(&host, running, "bodies");
    assert_eq!(tasks.len(), 2, "{tasks:?}");
    let own = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(!own.contains("Open rows on this task's work"), "{own}");
    assert_eq!(
        done_shown((&host, &repo, &backend), &worker, "as briefed").unwrap(),
        Taken::default()
    );
    let woken = tasks_of(&host, running, "bodies")[1].clone();
    let other = woken.1.unwrap();
    let brief = host
        .brief(&Caller::worker(&other), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("Open rows on this task's work"), "{brief}");
    carry(&repo, &backend, &host);
    assert!(repo.read(".fair/findings").contains(said));
}

#[test]
fn a_hand_edit_to_carried_code_lands_its_design_edit_and_wakes_no_code() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("back", &backend);
    let before = host.newest();
    let edited = CODE.replace("= 100", "= 50");
    repo.write("src/lib.rs", &edited);
    host.poke();

    // The change carries the edit back on the bodies tile, and the brief shows it.
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let (shown, _) = host.change_shown(&running.spelled()).unwrap();
    let tasks = &shown.tasks;
    assert_eq!(tasks.len(), 1, "{shown:?}");
    assert_eq!(tasks[0].direction.to_string(), "back");
    let bodies = task_worker(&host, running, "bodies");
    let brief = host
        .brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("A person edited `src/lib.rs`"), "{brief}");

    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(i, _, _)| *i == bodies)
        .unwrap();
    let dir = backend.worktree(&repo.0, launch.name());
    write(&dir, "design/items.fair", &DESIGN.replace("= 100", "= 50"));
    assert_eq!(
        host.done(&bodies, "max_items is 50, as the code says")
            .unwrap(),
        Taken::default()
    );
    carry(&repo, &backend, &host);

    // The design edit lands with the code, which counts as carried, and the cascade wakes no code.
    let subjects = repo.git(&["log", "--format=%s", "-3"]);
    assert!(subjects.contains("Carry back"), "{subjects}");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(repo.read("src/lib.rs"), edited);
    assert_eq!(host.status(calls::Status {}).slot.stale, Vec::new());
    assert_eq!(
        recorded(&repo, "src/lib.rs"),
        head_line(&repo, "src/lib.rs")
    );
    host.poke();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(held_or_asked(&host, before), Vec::<String>::new());
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn a_node_a_carry_back_adds_has_no_row_finding_and_lands_with_its_minted_row() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("backnode", &backend);
    let edited = CODE.replace("= 100", "= 50");
    repo.write("src/lib.rs", &edited);
    host.poke();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let bodies = task_worker(&host, running, "bodies");
    host.brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap();
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(i, _, _)| *i == bodies)
        .unwrap();
    let dir = backend.worktree(&repo.0, launch.name());

    // The worker writes a new node by hand, with no row in the ids table, and its design check reads the row the host mints it.
    let design = format!(
        "{}const min_items: int = 0\n",
        DESIGN.replace("= 100", "= 50")
    );
    write(&dir, "design/items.fair", &design);
    let checked = common::worker_check(&host, &bodies, check_call("design"));
    assert!(
        !common::excerpt(&checked).contains("names.no_row"),
        "{}",
        common::excerpt(&checked)
    );
    assert_eq!(
        host.done(&bodies, "max_items is 50, as the code says")
            .unwrap(),
        Taken::default()
    );
    let landed = || repo.git(&["log", "--format=%H", "--grep=^Carry back", "-1"]);
    carry_until(&repo, &backend, &host, &|_| None, &|_| !landed().is_empty());

    // The tree the carry back lands holds the node's row, so no commit of the rows follows it.
    let ids = repo.git(&["show", &format!("{}:design/meta/ids.tsv", landed().trim())]);
    assert!(
        ids.lines()
            .any(|line| line.split('\t').nth(4) == Some("min_items")),
        "{ids}"
    );
    host.arc().drained();
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(!subjects.contains("Add the ids rows"), "{subjects}");
}

#[test]
fn a_hand_rename_fmt_cannot_follow_is_still_a_finding_of_a_workers_design_check() {
    let backend = FakeBackend::new();
    let pair = "# fair\nconst one: int = 1\nconst two: int = 1\n";
    let repo = Repo::new(
        "doubted",
        &[("design/items.fair", DESIGN), ("design/pair.fair", pair)],
    );
    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    let id = (host.status(calls::Status {}).crew.into_iter())
        .find(|w| w.task.is_some())
        .unwrap()
        .session;
    host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(i, _, _)| *i == id)
        .unwrap();
    let dir = backend.worktree(&repo.0, launch.name());

    // `uno` could be the rename of `one` or of `two`, so fmt mints it no row and the doubt stands.
    write(&dir, "design/pair.fair", "# fair\nconst uno: int = 1\n");
    let checked = common::worker_check(&host, &id, check_call("design"));
    assert!(
        common::excerpt(&checked).contains("names.row_ambiguous"),
        "{}",
        common::excerpt(&checked)
    );
}

/// The worker of a rework a person asks of `repo`'s one crate, and its workspace.
fn reworking(repo: &Repo, host: &TestHost, backend: &FakeBackend) -> (SessionId, PathBuf) {
    host.run(&["rework".to_owned()], &["design".to_owned()], None)
        .unwrap();
    host.arc().drained();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(host, running, "rework");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(id, _, _)| *id == worker)
        .unwrap();
    let dir = backend.worktree(&repo.0, launch.name());
    (worker, dir)
}

#[test]
fn a_rework_nobody_finishes_lands_what_its_worker_reported_and_says_no_more() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("unfinished", &backend);
    let (worker, dir) = reworking(&repo, &host, &backend);
    let report = Report::Open {
        targets: Vec::new(),
        at: format!("^{}", repo.id("max_items")).parse().unwrap(),
        kind: ReportKind::UNSATISFIABLE,
        text: fair_project::NonBlankWords::try_from(common::sent("No list is this long.")).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report })
        .unwrap();
    let longer = format!("{DESIGN}const min_items: int = 0\n");
    write(&dir, "design/items.fair", &longer);
    while host.status(calls::Status {}).slot.change.is_some() {
        let handed = host.done_stating(&worker, "longer", "min_items\t\t\tnone\tspec only\n");
        assert!(handed.is_err(), "{handed:?}");
        host.arc().drained();
    }
    assert!(!repo.read("design/items.fair").contains("min_items"));
    let subject = repo.git(&["log", "-1", "--format=%s"]);
    assert!(subject.starts_with("Record what unfinished"), "{subject}");
}

/// A rework states a thing under another name and another in other words, and ties both to the code that stands.
#[test]
fn a_rework_leaves_the_code_it_was_written_to_nothing_to_carry() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("reworked", &backend);
    let (worker, dir) = reworking(&repo, &host, &backend);
    let shorter = DESIGN
        .replace(
            "record item { id: int, state: item_state }",
            "record entry { state: item_state, number: int }",
        )
        .replace("= 100", "= 50 + 50");
    write(&dir, "design/items.fair", &shorter);
    let taken = host.done_stating(&worker, "shorter", "entry\tsrc/lib.rs\tItem\tcarries\n");
    assert_eq!(taken.unwrap(), Taken::default());
    host.arc().drained();

    assert!(repo.read("design/items.fair").contains("entry"));
    let next = host.status(calls::Status {}).slot.change.unwrap();
    let (shown, _) = host.change_shown(&next.id.spelled()).unwrap();
    let layers: Vec<String> = (shown.tasks.iter())
        .map(|task| task.stage.layer.to_string())
        .collect();
    assert_eq!(layers, ["compare"], "{shown:?}");
}

/// A design that ships nothing owes no work, and a person's run has two workers question it, each told what it is for. What one of them writes is refused.
#[test]
fn a_design_that_ships_nothing_is_questioned_by_two_who_may_not_write_it() {
    let backend = FakeBackend::new();
    let root = "# fair 1.0\nvia deliver.design { path = \"..\", about = \"Somebody keeps a list for others.\" }\n";
    let repo = Repo::init("questioned", root, &[("design/items.fair", DESIGN)]);
    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    assert!(host.status(calls::Status {}).slot.change.is_none());

    host.run(&["critique".to_owned()], &[], None).unwrap();
    host.arc().drained();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let readers = tasks_of(&host, running, "critique");
    assert_eq!(readers.len(), 2);
    for (_, reader) in readers {
        let reader = reader.expect("a worker holds the task");
        let brief = host.brief(&Caller::worker(&reader), calls::Brief {});
        let fair_protocol::views::Brief::Task(brief) = brief.unwrap() else {
            panic!("a reader has a task");
        };
        let brief = brief.task.to_string();
        assert!(
            brief.contains("Somebody keeps a list for others."),
            "{brief}"
        );
        let (_, launch, _) = (backend.launched().into_iter())
            .find(|(id, _, _)| *id == reader)
            .unwrap();
        let dir = backend.worktree(&repo.0, launch.name());
        write(&dir, "design/items.fair", &DESIGN.replace("100", "50"));
        assert!(host.done(&reader, "fewer items").is_err());
        write(&dir, "design/items.fair", DESIGN);
        assert_eq!(host.done(&reader, "read it").unwrap(), Taken::default());
    }
    host.arc().drained();
    assert!(host.status(calls::Status {}).slot.change.is_none());
    assert_eq!(repo.read("design/items.fair"), DESIGN);
}

/// A design that makes a crate is questioned and built on like one that makes nothing, and what the worker changes is carried to the code before anybody questions it again.
#[test]
fn the_code_of_a_design_that_was_built_on_is_carried_before_the_next_critique() {
    let backend = FakeBackend::new();
    let root = format!("{ROOT}via deliver.design {{ path = \"..\" }}\n");
    let repo = Repo::init("built-on", &root, &[("design/items.fair", DESIGN)]);
    let (repo, host, _) = carried_in(repo, &backend);
    let layers = || -> Vec<String> {
        host.arc().drained();
        let change = host.status(calls::Status {}).slot.change;
        let shown = change.map(|change| host.change_shown(&change.id.spelled()).unwrap().0);
        (shown.iter().flat_map(|shown| &shown.tasks))
            .map(|task| task.stage.layer.to_string())
            .collect()
    };
    host.run(&["build_on".to_owned()], &["design".to_owned()], None)
        .unwrap();
    assert_eq!(layers(), ["critique", "critique"]);
    let asked = host.status(calls::Status {}).slot.change.unwrap().id;
    for (_, reader) in tasks_of(&host, asked, "critique") {
        let reader = reader.expect("a worker holds the task");
        host.brief(&Caller::worker(&reader), calls::Brief {})
            .unwrap();
        let text = common::sent("Nobody says why a list holds so many.");
        let report = Report::Open {
            targets: Vec::new(),
            at: format!("^{}", repo.id("max_items")).parse().unwrap(),
            kind: ReportKind::DISAGREEMENT,
            text: fair_project::NonBlankWords::try_from(text).unwrap(),
            suggested: fair_base::SentWords::default(),
        };
        host.arc()
            .finding(&Caller::worker(&reader), calls::Finding { report })
            .unwrap();
        host.done(&reader, "read it").unwrap();
    }
    assert_eq!(layers(), ["build_on"]);
    let building = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(&host, building, "build_on");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(id, _, _)| *id == worker)
        .unwrap();
    let dir = backend.worktree(&repo.0, launch.name());
    write(&dir, "design/items.fair", &DESIGN.replace("100", "50"));
    host.done(&worker, "fewer items").unwrap();

    let next = layers();
    assert!(repo.read("design/items.fair").contains("50"));
    assert!(
        next.contains(&"bodies".to_owned()) && !next.contains(&"critique".to_owned()),
        "{next:?}"
    );
}

/// A project whose host tends its design gets a rework with nobody asking, once, and its job is settled and ends while the comparison runs.
#[test]
fn a_host_that_tends_the_design_works_on_it_by_itself_and_holds_up_no_finish() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("tended", &backend);
    host.arc().drained();
    assert!(host.status(calls::Status {}).slot.change.is_none());
    repo.write(SETTINGS, "tend_design = true\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Have the host tend the design"]);
    host.poke();
    let layers = || -> Vec<String> {
        host.arc().drained();
        let change = host.status(calls::Status {}).slot.change;
        let shown = change.map(|change| host.change_shown(&change.id.spelled()).unwrap().0);
        (shown.iter().flat_map(|shown| &shown.tasks))
            .map(|task| task.stage.layer.to_string())
            .collect()
    };
    assert_eq!(layers(), ["rework"]);
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(&host, running, "rework");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let taken = host.done_stating(&worker, "it says it already", "");
    assert_eq!(taken.unwrap(), Taken::default());

    assert_eq!(layers(), ["compare"]);
    assert_eq!(repo.read("design/items.fair"), DESIGN);
    host.finish(common::MERGE).unwrap();
}

/// A carried project whose person's edit of `src/lib.rs` the worker that carries it back finds breaks a must rule: the repository, the host, the worker and the decision it asks the person.
fn uncarried(name: &str, backend: &FakeBackend) -> (Repo, TestHost, SessionId, Decision) {
    let (repo, host, _) = carried(name, backend);
    repo.write("src/lib.rs", &CODE.replace("= 100", "= 50"));
    host.poke();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let (shown, _) = host.change_shown(&running.spelled()).unwrap();
    assert_eq!(shown.tasks[0].direction.to_string(), "back", "{shown:?}");
    let worker = task_worker(&host, running, "bodies");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let report = Report::Open {
        targets: Vec::new(),
        at: format!("^{}", repo.id("r_bounded")).parse().unwrap(),
        kind: ReportKind::UNSATISFIABLE,
        text: fair_project::NonBlankWords::try_from(common::sent(
            "Fifty items break the bound callers count on.",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    let told = common::told(&*host.arc(), &worker, || {
        let found = host.arc().finding(
            &Caller::worker(&worker),
            calls::Finding {
                report: report.clone(),
            },
        );
        host.arc().drained();
        found
    });
    let told = told.unwrap();
    assert!(
        told.iter().any(|t| matches!(
            t,
            Told::Engine(Tell::Reported(ReportedFinding {
                outcome: ReportOutcome::Waits,
                ..
            }))
        )),
        "the finding asked no decision: {told:?}"
    );
    let status = host.status(calls::Status {});
    let decision = status
        .slot
        .decisions
        .iter()
        .find(|d| matches!(d, Decision::Uncarried { .. }))
        .cloned()
        .unwrap_or_else(|| panic!("no uncarried decision: {status:?}"));
    let offers = decision.offers();
    assert_eq!(offers.len(), 2, "{offers:?}");
    assert!(matches!(offers[0], Decided::GoOn { .. }), "{offers:?}");
    assert!(
        matches!(offers[1], Decided::RevertEdit { .. }),
        "{offers:?}"
    );
    assert_eq!(
        status.slot.stands,
        JobStands::Decides {
            kind: DecisionKind::Uncarried
        }
    );
    // The decision's words hold the unsatisfiable row's text, and its wire name is `uncarried` (not `call_refused`).
    let words = Plainly(&decision).to_string();
    assert!(
        words.contains("Fifty items break the bound callers count on."),
        "{words}"
    );
    let wire = common::wire(&decision);
    assert!(wire.contains("\"uncarried\""), "{wire}");
    assert!(!wire.contains("call_refused"), "{wire}");
    (repo, host, worker, decision)
}

#[test]
fn an_edit_a_worker_cannot_carry_waits_on_the_person_and_revert_reverses_it() {
    let backend = FakeBackend::new();
    let (repo, host, _, decision) = uncarried("refused", &backend);
    let Decision::Uncarried { commits, .. } = decision else {
        panic!("expected uncarried decision: {decision:?}");
    };
    let edit = repo.git(&["rev-parse", "HEAD"]);

    // Revert reverses the edit in one host commit and ends its change.
    host.decide_engine(Decided::RevertEdit {
        commit: commits[0].clone(),
    })
    .unwrap();
    let subjects = repo.git(&["log", "--format=%s", &format!("{edit}..HEAD")]);
    assert!(subjects.starts_with("Revert"), "{subjects}");
    assert_eq!(repo.read("src/lib.rs"), CODE);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn lift_applies_once_the_worker_that_could_not_carry_the_edit_holds_no_seat() {
    let backend = FakeBackend::new();
    let (_repo, host, worker, decision) = uncarried("liftunseated", &backend);
    let Decision::Uncarried { change, task, .. } = decision else {
        panic!("expected uncarried decision: {decision:?}");
    };
    // The worker ends while the host is paused (no host relaunch while Uncarried is open), and a person's relaunch leaves its task in NeedsSeat with no seat.
    host.pause(calls::Pause {});
    backend.set_state(&worker, SessionState::Stopped);
    host.observe_workers().unwrap();
    let retry = host
        .status(calls::Status {})
        .slot
        .decisions
        .into_iter()
        .find(|d| matches!(d, Decision::Stuck { .. }))
        .expect("ended uncarried worker sticks for a person instead of auto-relaunching")
        .offers()
        .into_iter()
        .find(|offer| matches!(offer, Decided::Retry { .. }))
        .expect("stuck task offers retry");
    host.decide_engine(retry).unwrap();
    host.observe_workers().unwrap();

    // Go on is recorded once and closes the decision, so the job no longer waits on it.
    let go_on = Decided::GoOn { change, task };
    host.decide_engine(go_on.clone()).unwrap();
    let rulings = |host: &TestHost| {
        host.events(calls::Events { since: None })
            .into_iter()
            .filter(|e| {
                (e.fact().as_ruled()).is_some_and(|r| r.made == Ruling::Decided(go_on.clone()))
            })
            .count()
    };
    assert!(
        host.status(calls::Status {}).slot.decisions.is_empty(),
        "{:?}",
        host.status(calls::Status {}).slot.decisions
    );
    assert_eq!(rulings(&host), 1);
    // A second go on is refused and records nothing.
    assert!(host.decide_engine(go_on.clone()).is_err());
    assert_eq!(rulings(&host), 1);
}

/// A doc whose page states `max_items`, so a change to the cap reaches the page.
const LIMITS_DOC: &str = "deliver.page limits { path = \"../docs/limits.md\", polish = false, covers = { max_items } }\n";

#[test]
fn the_cascade_of_a_persons_edit_waits_on_its_blast_decision_until_continue() {
    let backend = FakeBackend::new();
    let repo = Repo::init(
        "blast",
        &root_with(LIMITS_DOC),
        &[("design/items.fair", DESIGN)],
    );
    let host = repo.start(&backend);
    host.poke();
    let page =
        |max: u32| format!("# Limits\n\n## Max items\n\nA list holds at most {max} items.\n");
    carry_with(&repo, &backend, &host, &|path| {
        (path == "docs/limits.md").then(|| page(100))
    });
    repo.write("src/lib.rs", &CODE.replace("= 100", "= 50"));
    host.poke();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let bodies = task_worker(&host, running, "bodies");
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(i, _, _)| *i == bodies)
        .unwrap();
    host.brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap();
    write(
        &backend.worktree(&repo.0, launch.name()),
        "design/items.fair",
        &DESIGN.replace("= 100", "= 50"),
    );
    assert_eq!(host.done(&bodies, "fifty").unwrap(), Taken::default());

    // The carry back landed, and its cascade waits on a decision the job's supervisor hears too.
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let (nodes, commit) = host
        .status(calls::Status {})
        .slot
        .decisions
        .into_iter()
        .find_map(|d| match d {
            Decision::Blast { nodes, commits, .. } => {
                Some((nodes, commits.into_iter().next().unwrap()))
            }
            _ => None,
        })
        .unwrap();
    let nodes: Vec<String> = nodes.iter().map(ToString::to_string).collect();
    assert_eq!(nodes, ["max_items"]);
    assert_ne!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );

    // A feed that connects now catches up from the log, and the blast event there shows with its decision open and both offers. The harness has no feed reader of a person's, so this reads what the catch-up reads.
    let events = host.events(calls::Events { since: None });
    let blast = (events.iter().find(|e| TestHost::is_blast_event(e)))
        .expect("the blast's event is in the log");
    let waits = host.event_waits(&blast.id().to_string());
    assert!(waits.is_open());
    let EventWaits::Decision(decision) = waits else {
        panic!("show gives the blast's decision");
    };
    let offers = decision.offers();
    assert!(
        matches!(
            offers.as_slice(),
            [Decided::Continue { .. }, Decided::RevertEdit { .. }]
        ),
        "{offers:?}"
    );

    // The supervisor may continue it, and continue runs the cascade.
    host.observe_workers().unwrap();
    let (supervisor, _, _) = backend.supervisors().pop().unwrap();
    (host.arc())
        .decide(
            &Caller::worker(&supervisor),
            calls::Decide {
                decides: Decides::Engine(Decided::Continue { commit }),
                why: "In proportion.".to_string().try_into().unwrap(),
                reverses: None,
            },
        )
        .unwrap();
    host.look();
    assert!(host.status(calls::Status {}).slot.change.is_some());
    carry_with(&repo, &backend, &host, &|path| {
        (path == "docs/limits.md").then(|| page(50))
    });
    host.poke();
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
}

#[test]
fn a_hand_edit_to_tooled_code_carries_back_and_stands() {
    let backend = FakeBackend::new();
    let repo = Repo::init("tooledback", "", &[]);
    repo.git(&["rm", "--quiet", ROOT_PATH]);
    repo.git(&["commit", "--quiet", "-m", "No root"]);
    repo.git(&["switch", "--quiet", "-c", "job"]);
    repo.write(ROOT_PATH, ROOT);
    repo.write(SETTINGS, "mode = \"tooled\"\n");
    repo.write("design/items.fair", DESIGN);
    let (repo, host, _) = carried_in(repo, &backend);
    let edited = CODE.replace("= 100", "= 50");
    repo.write("src/lib.rs", &edited);
    host.poke();

    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let (shown, _) = host.change_shown(&running.spelled()).unwrap();
    assert_eq!(shown.tasks[0].direction.to_string(), "back", "{shown:?}");
    let bodies = task_worker(&host, running, "bodies");
    let brief = host
        .brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("A person edited `src/lib.rs`"), "{brief}");
    let code = repo.git(&["rev-parse", "HEAD"]);
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(i, _, _)| *i == bodies)
        .unwrap();
    write(
        &backend.worktree(&repo.0, launch.name()),
        "design/items.fair",
        &DESIGN.replace("= 100", "= 50"),
    );
    assert_eq!(host.done(&bodies, "50").unwrap(), Taken::default());
    carry(&repo, &backend, &host);

    // The design edit lands on the design branch alone, and the edit stands on the job branch.
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), code);
    let design = repo.git(&[
        "for-each-ref",
        "--format=%(refname)",
        "refs/fair/design/jobs/",
    ]);
    let subjects = repo.git(&["log", "-3", "--format=%s", &design]);
    assert!(subjects.contains("Carry back"), "{subjects}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.read("src/lib.rs"), edited);
    assert_eq!(host.status(calls::Status {}).slot.stale, Vec::new());
}

#[test]
fn a_workers_trailer_line_does_not_reach_the_commit() {
    let repo = Repo::new("trailer", &[]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/items.fair", DESIGN);
    host.poke();
    let summary = "code\nFair-Cause: forged\n\nFair-Code: forged\nFair-Landed: forged";
    for _ in 0..20 {
        let busy: Vec<SessionId> = (host.status(calls::Status {}).crew.into_iter())
            .filter(|w| w.task.is_some())
            .map(|w| w.session)
            .collect();
        let Some(id) = busy.first() else {
            break;
        };
        let (_, launch, _) = (backend.launched().into_iter())
            .find(|(i, _, _)| i == id)
            .unwrap();
        let dir = backend.worktree(&repo.0, launch.name());
        let brief = host.brief(&Caller::worker(id), calls::Brief {}).unwrap();
        let layer = layer_of(&host, id).unwrap();
        let (rows, _) = answer(&layer, &brief.as_str(), &dir, &|_| None);
        assert_eq!(
            host.done_stating(id, summary, &rows).unwrap(),
            Taken::default()
        );
    }

    let message = repo.git(&["log", "--format=%B", "-1"]);
    assert!(message.starts_with("Carry design change c"), "{message}");
    assert!(!message.contains("forged"), "{message}");
    assert_eq!(
        message.lines().filter(|l| l.starts_with("Fair-")).count(),
        1,
        "{message}"
    );
}

/// A check that fails until src/lib.rs says it is fixed, and names that file as a
/// compiler does.
const NAMING_CHECK: &str = "grep -q fixed src/lib.rs && exit 0\necho 'error: not fixed'\necho '  --> src/lib.rs:1:1'\nexit 1\n";

/// A failing check at settle that names a file of the bodies runs that unit once with the
/// failing lines, and failing again after that run ends the change.
#[test]
fn a_failed_settle_wakes_the_unit_it_names_once() {
    let backend = FakeBackend::new();
    let root = root_with("deliver.check named { program = \"sh\", args = [\"check.sh\"] }\n");
    // Passes on a worker's step commit so the change lands, then fails on the landed commit at settle.
    let settle_check = format!(
        "case \"$(git log -1 --format=%s)\" in 'fair: steps'*) exit 0 ;; esac\n{NAMING_CHECK}"
    );
    let files = [
        ("check.sh", settle_check.as_str()),
        ("design/items.fair", DESIGN),
    ];
    let repo = Repo::init("settlewakes", &root, &files);
    let host = repo.start(&backend);
    host.poke();
    let fixing = |host: &TestHost| {
        (host.status(calls::Status {}).slot.change)
            .is_some_and(|change| change.id.spelled() != "c1")
    };
    carry_until(&repo, &backend, &host, &|_| None, &fixing);
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, running), ["bodies"]);
    let bodies = tasks_of(&host, running, "bodies")[0].1.clone().unwrap();
    let brief = host
        .brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        brief.contains("`named` on src/lib.rs:\nerror: not fixed\n  --> src/lib.rs:1:1"),
        "{brief}"
    );
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(i, _, _)| *i == bodies)
        .unwrap();
    write(
        &backend.worktree(&repo.0, launch.name()),
        "src/lib.rs",
        &format!("// tried\n{CODE}"),
    );
    assert_eq!(host.done(&bodies, "tried").unwrap(), Taken::default());
    finish_comments(&host, &repo, &backend);

    // It fails again, so the job settles with the check failing and nothing more to run.
    host.arc().drained();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let settled = last_settled(&host);
    assert!(settled.contains("where named did not pass"), "{settled}");
}

/// The text of the newest settled event.
fn last_settled(host: &TestHost) -> String {
    (host.events(calls::Events { since: None }).iter().rev())
        .find(|e| {
            matches!(
                e.fact(),
                Fact::Engine(Said::Settled(_) | Said::ChecksFailed { .. })
            )
        })
        .map_or_default(common::event_text)
}

/// A result whose check fails in a file the task writes goes back to its worker
/// with the failing lines, and the fixed result lands.
#[test]
fn a_result_failing_its_check_in_its_own_files_goes_back_with_the_failing_lines() {
    let backend = FakeBackend::new();
    let root = root_with("deliver.check named { program = \"sh\", args = [\"check.sh\"] }\n");
    let files = [("check.sh", NAMING_CHECK), ("design/items.fair", DESIGN)];
    let repo = Repo::init("sendsback", &root, &files);
    let host = repo.start(&backend);
    host.poke();
    // Every task but the code of src/lib.rs hands back as briefed.
    for _ in 0..20 {
        host.arc().drained();
        let id = (host.status(calls::Status {}).crew.into_iter())
            .find(|w| w.task.is_some())
            .unwrap()
            .session;
        let (_, launch, _) = (backend.launched().into_iter())
            .find(|(i, _, _)| *i == id)
            .unwrap();
        let dir = backend.worktree(&repo.0, launch.name());
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        let layer = layer_of(&host, &id).unwrap();
        if layer == "bodies" && brief.contains("- `src/lib.rs`") {
            write(&dir, "src/lib.rs", CODE);
            let feed = host.feed(&Caller::worker(&id));
            let reply = host
                .check(&Caller::worker(&id), check_call("named"))
                .unwrap();
            let outcome = if common::wire(&reply).contains("\"queued\"") {
                loop {
                    let item = feed
                        .recv_timeout(std::time::Duration::from_secs(30))
                        .expect("timed out waiting for check");
                    let wire = common::wire(&item);
                    if wire.contains("\"check_ended\"") {
                        host.arc().drained();
                        break wire;
                    }
                }
            } else {
                common::wire(&reply)
            };
            assert!(outcome.contains("\"failed\""), "{outcome}");
            let refused = host.done(&id, "code").unwrap_err().to_string();
            assert!(
                refused.contains(
                    "Your check `named` fails in files you write:\n`src/lib.rs`:\nerror: not fixed"
                ),
                "{refused}"
            );
            write(&dir, "src/lib.rs", &format!("// fixed\n{CODE}"));
            assert_eq!(host.done(&id, "fixed").unwrap(), Taken::default());
            return;
        }
        let (rows, _) = answer(&layer, &brief, &dir, &|_| None);
        match host.done_stating(&id, "as briefed", &rows) {
            Ok(taken) => assert_eq!(taken, Taken::default()),
            // A sibling bodies task (such as Cargo.toml) whose check fails on src/lib.rs is
            // blocked behind src/lib.rs rather than silently accepted.
            Err(why) if layer == "bodies" && why.to_string().contains("Ended(SetAside)") => {}
            Err(why) => panic!("unexpected submit failure on {layer}: {why}"),
        }
    }
    panic!("no task wrote the code");
}

/// A declared check that fails as the job's `cargo_check` did: its errors are in the crate root, which the bodies task writes, and the item they name is declared in `shape/src/lib.rs`, which no task writes.
const PRIVATE_SHAPE: &str = "cat <<'EOF'
error[E0603]: enum `LinkShape` is private
  --> src/lib.rs:1:11
   |
 1 | use code::LinkShape;
   |           ^^^^^^^^^ private enum
   |
note: the enum `LinkShape` is defined here
  --> shape/src/lib.rs:1:1
   |
 1 | enum LinkShape {}
   | ^^^^^^^^^^^^^^
EOF
exit 1
";

/// What one of the task's sessions did in the job's record after the supervisor's first retry.
#[derive(Clone, Copy, Debug)]
enum Did {
    /// It read its brief, asked, heard the supervisor's answer to hold for a person, and ended two turns without a submit.
    Asked,
    /// It read its brief, ran the check, ended its turn without a submit and sat idle.
    Ended,
    /// It read its brief, ran the check, ended its turn without a submit, and read as working with no progress.
    Quiet,
}

/// The session that holds `task`, if one does.
fn holder_of(host: &TestHost, task: TaskId) -> Option<SessionId> {
    (host.status(calls::Status {}).crew.into_iter())
        .find_map(|member| (member.task == Some(task)).then_some(member.session))
}

/// The open stuck decision, and the event that raised it.
fn open_stuck(host: &TestHost) -> Option<(Decision, fair_protocol::events::Event)> {
    let decision = (host.status(calls::Status {}).slot.decisions.into_iter())
        .find(|decision| matches!(decision, Decision::Stuck { .. }))?;
    let event = (host.events(calls::Events { since: None }).into_iter())
        .rfind(|event| matches!(event.fact(), Fact::Engine(Said::Stuck { .. })))?;
    Some((decision, event))
}

/// The job's supervisor, as a caller.
fn supervisor(backend: &FakeBackend) -> Caller {
    let (id, launch, _) = (backend.supervisors().last().cloned()).expect("a supervisor runs");
    Caller::launched(&id, launch.name())
}

/// The supervisor retries the task `decision` holds, on `model` when named.
fn supervisor_retries(
    host: &TestHost,
    backend: &FakeBackend,
    decision: &Decision,
    model: Option<&str>,
) -> Result<(), fair_protocol::Error> {
    let Some(Decided::Retry { change, task, .. }) =
        (decision.offers().into_iter()).find(|offer| matches!(offer, Decided::Retry { .. }))
    else {
        panic!("no retry offered on {decision:?}");
    };
    let decided = Decided::Retry {
        change,
        task,
        model: model.map(|model| model.parse().unwrap()),
    };
    let retried = host.arc().decide(
        &supervisor(backend),
        calls::Decide {
            decides: Decides::Engine(decided),
            why: "Retry with its saved edits.".to_string().try_into()?,
            reverses: None,
        },
    );
    host.read();
    retried
}

/// One observe pass, 15 seconds after the last, as the host's own timer runs them.
fn pass(host: &TestHost, now: &mut std::time::Instant) {
    *now += std::time::Duration::from_secs(15);
    host.observe_workers_at(*now).unwrap();
}

/// The session `worker` runs the declared check `named` and hears how it ended.
fn ran_check(host: &TestHost, worker: &SessionId) -> String {
    let feed = host.feed(&Caller::worker(worker));
    let reply = common::wire(
        &host
            .check(&Caller::worker(worker), check_call("named"))
            .unwrap(),
    );
    if !reply.contains("\"queued\"") {
        return reply;
    }
    loop {
        let item = (feed.recv_timeout(std::time::Duration::from_secs(30)))
            .expect("timed out waiting for check");
        let wire = common::wire(&item);
        if wire.contains("\"check_ended\"") {
            host.arc().drained();
            return wire;
        }
    }
}

/// The session `worker` does what `did` says the record's session did.
fn replay_session(
    host: &TestHost,
    backend: &FakeBackend,
    worker: &SessionId,
    did: Did,
    now: &mut std::time::Instant,
) {
    let caller = Caller::worker(worker);
    host.brief(&caller, calls::Brief {}).unwrap();
    match did {
        Did::Asked => {
            let question = (host.ask(
                &caller,
                calls::Ask {
                    question: common::sent(
                        "The check fails only on shape/src/lib.rs, which my grant excludes. Hold, or route around it?",
                    ),
                },
            ))
            .unwrap();
            (host.arc().answer(
                &supervisor(backend),
                calls::Answer {
                    id: question,
                    text: common::sent(
                        "Hold, and do not resubmit unchanged. This waits on a person's decision.",
                    ),
                    reverses: None,
                },
            ))
            .unwrap();
            host.read();
            // The answer reached the turn that asked, so that turn ends with no push, the next is pushed on, and the one after ends the session.
            for _ in 0..3 {
                let _ = host.turn_ends(&caller, calls::TurnEnds {});
            }
            host.read();
        }
        Did::Ended | Did::Quiet => {
            let ran = ran_check(host, worker);
            assert!(ran.contains("\"failed\""), "{ran}");
            let _ = host.turn_ends(&caller, calls::TurnEnds {});
            host.read();
            if matches!(did, Did::Ended) {
                backend.set_state(worker, SessionState::Idle);
                pass(host, now);
                pass(host, now);
            } else {
                // The record shows no event in the quarter hour after its last turn.
                for _ in 0..40 {
                    pass(host, now);
                }
            }
        }
    }
}

/// A replay of a job's bodies task whose check failed on an item another file declares: once the supervisor retried it, its sessions read the brief, ran the check and ended without a submit, the supervisor retried again, and the job went quiet with the task held.
#[test]
#[expect(clippy::too_many_lines, reason = "one replay of a job's record")]
fn a_task_whose_sessions_end_without_a_submit_asks_a_person_instead_of_starting_more() {
    let backend = FakeBackend::new();
    backend.measure_progress(std::time::Duration::from_mins(15));
    let root = root_with("deliver.check named { program = \"sh\", args = [\"check.sh\"] }\n");
    let files = [
        ("check.sh", PRIVATE_SHAPE),
        ("shape/src/lib.rs", "enum LinkShape {}\n"),
        ("design/items.fair", DESIGN),
    ];
    let repo = Repo::init("unsubmitted", &root, &files);
    let host = repo.start(&backend);
    host.poke();
    let mut now = std::time::Instant::now();

    // Every task but the code of src/lib.rs hands back as briefed.
    let mut first = None;
    for _ in 0..20 {
        host.arc().drained();
        let id = (host.status(calls::Status {}).crew.into_iter())
            .find(|w| w.task.is_some())
            .unwrap()
            .session;
        let (_, launch, _) = (backend.launched().into_iter())
            .find(|(i, _, _)| *i == id)
            .unwrap();
        let dir = backend.worktree(&repo.0, launch.name());
        let brief = (host.brief(&Caller::worker(&id), calls::Brief {}))
            .unwrap()
            .as_str();
        let layer = layer_of(&host, &id).unwrap();
        if layer == "bodies" && brief.contains("- `src/lib.rs`") {
            first = Some(id);
            break;
        }
        let (rows, _) = answer(&layer, &brief, &dir, &|_| None);
        match host.done_stating(&id, "as briefed", &rows) {
            Ok(taken) => assert_eq!(taken, Taken::default()),
            Err(why) if layer == "bodies" && why.to_string().contains("Ended(SetAside)") => {}
            Err(why) => panic!("unexpected submit failure on {layer}: {why}"),
        }
    }
    let first = first.expect("a bodies task writes src/lib.rs");
    let task = (host.status(calls::Status {}).crew.into_iter())
        .find(|w| w.session == first)
        .and_then(|w| w.task)
        .unwrap();

    // Its sessions submit until the check's send-backs stick it on repeats, and the supervisor retries it with its saved edits.
    for submit in 0.. {
        if open_stuck(&host).is_some() {
            break;
        }
        assert!(submit < 12, "the task never stuck on its send-backs");
        let worker = holder_of(&host, task).expect("a session holds the task");
        let (_, launch, _) = (backend.launched().into_iter())
            .find(|(i, _, _)| *i == worker)
            .unwrap();
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        write(
            &backend.worktree(&repo.0, launch.name()),
            "src/lib.rs",
            &format!("// submit {submit}\n{CODE}"),
        );
        let _ = host.done(&worker, "code");
        host.arc().drained();
    }
    pass(&host, &mut now);
    let (repeats, event) = open_stuck(&host).unwrap();
    assert!(event.reaches(fair_base::Speaker::Supervisor), "{event:?}");
    supervisor_retries(&host, &backend, &repeats, None).unwrap();
    let sup = backend.supervisors().last().unwrap().0.clone();
    backend.set_state(&sup, SessionState::Idle);

    // The sessions the record has after that retry, with its one more retry, on opus, of a stuck event that reaches the supervisor.
    let record = [
        Did::Asked,
        Did::Ended,
        Did::Ended,
        Did::Ended,
        Did::Asked,
        Did::Quiet,
    ];
    let mut sessions = Vec::new();
    let mut retries = 1;
    for did in record {
        if let Some((decision, event)) = open_stuck(&host) {
            if retries == 2 || !event.reaches(fair_base::Speaker::Supervisor) {
                break;
            }
            supervisor_retries(&host, &backend, &decision, Some("opus")).unwrap();
            backend.set_state(&sup, SessionState::Idle);
            retries += 1;
        }
        let Some(worker) = holder_of(&host, task) else {
            break;
        };
        sessions.push(worker.clone());
        replay_session(&host, &backend, &worker, did, &mut now);
    }

    // No more sessions ran on the same input than the bound, and a person sees the task's stuck event, which names what its sessions did and the file the cause is in.
    let open = host.status(calls::Status {}).open;
    assert_eq!(
        sessions.len(),
        3,
        "the host started {} sessions that ended without a submit, and the open events are {open:?}",
        sessions.len()
    );
    let (decision, event) = open_stuck(&host).expect("an open stuck decision");
    assert!(
        host.status(calls::Status {}).open.contains(&event.id()),
        "{event:?}"
    );
    assert!(event.reaches(fair_base::Speaker::Person), "{event:?}");
    assert!(!event.reaches(fair_base::Speaker::Supervisor), "{event:?}");
    let text = Plainly(&decision).to_string();
    for said in [
        "3 sessions in a row ended without a submit",
        "`named`",
        "`shape/src/lib.rs`",
    ] {
        assert!(text.contains(said), "{said}: {text}");
    }
    assert!(supervisor_retries(&host, &backend, &decision, None).is_err());
    assert_eq!(
        open_stuck(&host).map(|(_, event)| event.id()),
        Some(event.id())
    );
}

/// A machine of one move that the model covers.
const MACHINE: &str = "# fair\nenum st = a | b\nenum ev = go\nrecord r { st: st }\nmachine m over r.st on ev initial a terminal b otherwise refuse\n  a on go → b\n";

/// The verification deliverable that covers the machine, with an adapter in an ephemeral folder.
const MODEL: &str = "deliver.verify spec { path = \"../.fair/verify\", reach = internals, covers = { m }, ephemeral = true, adapters = { \"adapter.sh\" }, accepted_tests = false }\n";

/// The machine with an updated default clause, which changes its node while keeping `a on go → b` and still rejecting `b on go → a`.
const MACHINE_NOTED: &str = "# fair\nenum st = a | b\nenum ev = go\nrecord r { st: st }\nmachine m over r.st on ev initial a terminal b otherwise stay\n  a on go → b\n";

/// An adapter that logs each run to `log` and writes a trace of the machine: its one move, or a move it forbids while `src/lib.rs` says it departs.
fn adapter(log: &Path) -> String {
    let line = |state: &str, event: &str, next: &str| {
        format!(
            "{{\"machine\":\"m\",\"instance\":\"i\",\"state\":\"{state}\",\"event\":\"{event}\",\"next\":\"{next}\"}}"
        )
    };
    format!(
        "#!/bin/sh\necho ran >> '{}'\nprintf '# fair-trace 1\\n' > \"$1\"\nprintf '%s\\n' '{}' >> \"$1\"\nif grep -q departs src/lib.rs; then\n  printf '%s\\n' '{}' >> \"$1\"\nelse\n  printf '%s\\n' '{}' >> \"$1\"\nfi\n",
        log.display(),
        line("a", "INIT", "a"),
        line("b", "go", "a"),
        line("a", "go", "b"),
    )
}

/// A result whose adapter's trace departs from a machine its change touches goes back to its worker with the mismatch, the next result that conforms lands, and the settle runs the model again.
#[test]
fn a_result_departing_from_a_covered_machine_goes_back_and_the_settle_runs_the_model() {
    let backend = FakeBackend::new();
    let root = root_with(MODEL);
    let files = [
        ("design/items.fair", DESIGN),
        ("design/machine.fair", MACHINE),
    ];
    let repo = Repo::init("modelgate", &root, &files);
    let log = repo.0.with_extension("ran");
    // The folder is the job's checkout's alone: git ignores it, so no commit holds an adapter.
    common::write(repo.0.join(".git/info/exclude"), ".fair/verify/\n");
    let program = repo.0.join(".fair/verify/adapter.sh");
    Disk::make_dir(program.parent().unwrap()).unwrap();
    common::write(&program, &adapter(&log));
    Disk::set_mode(&program, 0o755).unwrap();
    let (repo, host, _) = carried_in(repo, &backend);
    // The code carried holds `r`, `st`, `ev` while `machine m` governs `src/lib.rs` (never forced into a standalone `fn m()`).
    let code = repo.read("src/lib.rs");
    assert!(!code.contains("fn m()"), "{code}");
    let shown = code.replacen("fn r() {}", "fn r() {\n    let _ = 0;\n}", 1);
    assert_ne!(shown, code);
    let before = common::text_of(&log).unwrap().lines().count();
    // A note on the machine reaches `src/lib.rs` because `m` governs the module carrying `r`, `st`, and `ev`.
    repo.write("design/machine.fair", MACHINE_NOTED);
    host.poke();
    for _ in 0..20 {
        host.arc().drained();
        let id = (host.status(calls::Status {}).crew.into_iter())
            .find(|w| w.task.is_some())
            .unwrap()
            .session;
        let (_, launch, _) = (backend.launched().into_iter())
            .find(|(i, _, _)| *i == id)
            .unwrap();
        let dir = backend.worktree(&repo.0, launch.name());
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        let layer = layer_of(&host, &id).unwrap();
        if layer == "bodies" && brief.contains("- `src/lib.rs`") {
            let m_row = "m\tsrc/lib.rs\tr\tcarries\n";
            write(&dir, "src/lib.rs", &format!("// departs\n{shown}"));
            let refused = host
                .done_stating(&id, "code", m_row)
                .unwrap_err()
                .to_string();
            assert!(
                refused.contains("Your change departs from the verification `spec`:"),
                "{refused}"
            );
            assert!(refused.contains("trace_mismatch"), "{refused}");
            write(&dir, "src/lib.rs", &shown);
            assert_eq!(
                host.done_stating(&id, "conforms", m_row).unwrap(),
                Taken::default()
            );
            finish_comments(&host, &repo, &backend);
            host.arc().drained();
            assert_eq!(host.status(calls::Status {}).slot.change, None);
            let ran = common::text_of(&log).unwrap().lines().count();
            assert_eq!(ran - before, 3, "two judged results, then the settle");
            let held = repo.git(&["log", "--all", "--name-only", "--format="]);
            assert!(!held.contains(".fair/verify"), "{held}");
            assert_eq!(
                host.status(calls::Status {}).slot.stands,
                JobStands::Settled
            );
            return;
        }
        let (rows, _) = answer(&layer, &brief, &dir, &|_| None);
        assert_eq!(
            host.done_stating(&id, "as briefed", &rows).unwrap(),
            Taken::default()
        );
    }
    panic!("no task wrote the code");
}

#[test]
fn a_layer_run_plans_that_layer_and_what_follows_it() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("layerrun", &backend);
    let change = began(&host, r#"{"layers":["skeleton"]}"#);
    let layers = task_layers(&host, change);
    assert!(layers.contains(&"skeleton".to_owned()), "{layers:?}");
    assert!(!layers.contains(&"module_map".to_owned()), "{layers:?}");
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.read("src/lib.rs"), CODE);
}

/// A repository whose host served the session `sup` launched workers for the item design, with its host dropped.
fn served_and_ended(name: &str, backend: &FakeBackend) -> (Repo, SessionId, SessionId) {
    let repo = Repo::new(name, &[]);
    let host = repo.start_as(backend, "sup");
    repo.write("design/items.fair", DESIGN);
    host.poke();
    // The map's worker places the nodes and sits idle with no task, and the skeleton's starts on what it placed and holds its task.
    let (map, map_dir) = worker(&host, &repo, backend, "module_map").unwrap();
    let brief = host.brief(&Caller::worker(&map), calls::Brief {}).unwrap();
    let (rows, _) = answer("module_map", &brief.as_str(), &map_dir, &|_| None);
    host.done_stating(&map, "placed", &rows).unwrap();
    let (skeleton, _) = worker(&host, &repo, backend, "skeleton").unwrap();
    host.brief(&Caller::worker(&skeleton), calls::Brief {})
        .unwrap();
    drop(host);
    (repo, map, skeleton)
}

/// Whether the fake parked `session`, which reads as stopped.
fn parked(backend: &FakeBackend, root: &Path, session: &SessionId) -> bool {
    let backend = fair_agent::Backends::backend(&**backend, root);
    (fair_agent::Backend::observe(backend.as_ref())
        .unwrap()
        .into_iter())
    .any(|seen| seen.id == *session && seen.state == SessionState::Stopped)
}

#[test]
fn the_end_of_a_serving_session_parks_its_jobs_idle_workers_and_one_in_a_turn_at_its_turn_end() {
    let backend = FakeBackend::new();
    let (repo, map, skeleton) = served_and_ended("parks", &backend);
    let jobs = common::jobs(&backend);
    backend.set_state(&map, SessionState::Idle);
    backend.set_state(&skeleton, SessionState::Working);

    jobs.session_ended(&[Disk::resolved(&repo.0).unwrap().unwrap()])
        .unwrap();
    assert!(parked(&backend, &repo.0, &map));
    assert!(!parked(&backend, &repo.0, &skeleton));
    assert_eq!(
        jobs.turn_ended(&repo.0, &skeleton).unwrap(),
        HostlessTurn::Parked
    );
    assert!(parked(&backend, &repo.0, &skeleton));

    // A new host wakes the parked worker that holds a task, as it starts.
    let host = repo.start(&backend);
    host.poke();
    host.observe_workers().unwrap();
    assert!(
        backend.resumed().contains(&map) || backend.resumed().contains(&skeleton),
        "{map} {skeleton} resumed {:?} woken {:?} removed {:?} {:?} {:?}",
        backend.resumed(),
        backend.woken(),
        backend.removed(),
        host.status(calls::Status {}),
        host.events(calls::Events { since: None })
    );
    assert!(
        host.events(calls::Events { since: None })
            .iter()
            .all(|e| !matches!(
                e.fact(),
                Fact::Stalled { .. } | Fact::Engine(Said::Stuck { .. })
            ))
    );
    carry(&repo, &backend, &host);
    assert_eq!(repo.read("src/lib.rs"), CODE);
}

#[test]
fn a_worker_whose_turn_ended_with_no_host_parks_when_the_serving_session_ends_unless_a_host_started()
 {
    for host_started in [false, true] {
        let backend = FakeBackend::new();
        let (repo, _, skeleton) = served_and_ended("hostless", &backend);
        let jobs = common::jobs(&backend);

        // The host ended first, so the worker's turn ended with no host, yet its session still lists as working.
        assert_eq!(
            jobs.turn_ended(&repo.0, &skeleton).unwrap(),
            HostlessTurn::Noted
        );
        backend.set_state(&skeleton, SessionState::Working);
        if host_started {
            // A new host goes on with the job, so the worker in a turn is left to finish it.
            drop(repo.start(&backend));
        }
        jobs.session_ended(&[Disk::resolved(&repo.0).unwrap().unwrap()])
            .unwrap();
        assert_eq!(parked(&backend, &repo.0, &skeleton), !host_started);
    }
}

/// The session `name` of `kind` that the fake runs in a turn on `root`, as its job records it.
fn in_a_turn(
    backend: &FakeBackend,
    root: &fair_base::Resolved,
    name: &str,
    access: fair_agent::Access,
    kind: fair_protocol::SessionKind,
) -> fair_protocol::JobSession {
    let name: fair_agent::SessionName = name.parse().unwrap();
    let launcher = fair_agent::Backends::launcher(&**backend, root).unwrap();
    let id = launcher
        .placing(&fair_agent::Launch::new(
            name.clone(),
            access,
            Vec::new(),
            None,
            None,
        ))
        .start(root.to_path_buf())
        .unwrap();
    backend.set_state(&id, SessionState::Working);
    fair_protocol::JobSession::launched(name, kind, None, Some(id))
}

/// Records `sessions` as the sessions of the job at `root`.
fn record_sessions(root: &Path, sessions: &[fair_protocol::JobSession]) {
    let claim = fair_project::Repository::claim(root).unwrap().unwrap();
    fair_protocol::OnDisk.record(&claim, sessions).unwrap();
}

#[test]
fn session_ended_stops_oversight_even_in_a_turn_and_removes_check_pool() {
    let backend = FakeBackend::new();
    let repo = Repo::new(
        "oversight-park",
        &[("design/items.fair", DESIGN), ("Cargo.toml", MANIFEST)],
    );
    let jobs = common::jobs(&backend);

    // Register a supervisor and reviewer in the fake backend, both actively in a turn, with zero workers.
    let root = Disk::resolved(&repo.0).unwrap().unwrap();
    let sup = in_a_turn(
        &backend,
        &root,
        "fair-sup",
        fair_agent::Access::EditsCheckout,
        fair_protocol::SessionKind::SUPERVISOR,
    );
    let rev = in_a_turn(
        &backend,
        &root,
        "fair-rev",
        fair_agent::Access::ReadsCheckout,
        fair_protocol::SessionKind::REVIEWER,
    );
    let (sup_id, rev_id) = (sup.id().unwrap().clone(), rev.id().unwrap().clone());
    record_sessions(&repo.0, &[sup, rev]);

    let pool_dir = repo.0.join(".git").join("fair-check-pool");
    Disk::make_dir(&pool_dir.join("0")).unwrap();
    assert!(Disk::exists(&pool_dir));

    jobs.session_ended(&[root]).unwrap();

    let removed = backend.removed();
    assert!(
        removed.contains(&sup_id),
        "supervisor must be removed: {removed:?}"
    );
    assert!(
        removed.contains(&rev_id),
        "reviewer must be removed: {removed:?}"
    );
    assert!(
        fair_protocol::OnDisk.sessions(&repo.0).is_empty(),
        "retired oversight sessions must be dropped from sessions.json"
    );
    assert!(
        !Disk::exists(&pool_dir),
        "check pool must be removed when serving session ends"
    );
}

#[test]
fn a_job_whose_oversight_session_would_not_stop_is_tried_again_at_the_next_end() {
    let backend = FakeBackend::new();
    let repo = Repo::new("oversight-retry", &[]);
    let jobs = common::jobs(&backend);
    let root = Disk::resolved(&repo.0).unwrap().unwrap();
    let sup = in_a_turn(
        &backend,
        &root,
        "fair-sup",
        fair_agent::Access::EditsCheckout,
        fair_protocol::SessionKind::SUPERVISOR,
    );
    let sup_id = sup.id().unwrap().clone();
    record_sessions(&repo.0, &[sup]);
    backend.fail_retires(1);

    assert!(jobs.session_ended(std::slice::from_ref(&root)).is_err());
    assert!(!backend.removed().contains(&sup_id));
    jobs.session_ended(&[root]).unwrap();
    assert!(backend.removed().contains(&sup_id));
}

#[test]
fn a_job_whose_worker_would_not_park_is_tried_again_at_the_next_end() {
    let backend = FakeBackend::new();
    let (repo, map, skeleton) = served_and_ended("park-retry", &backend);
    let jobs = common::jobs(&backend);
    backend.set_state(&map, SessionState::Idle);
    backend.set_state(&skeleton, SessionState::Idle);
    let root = Disk::resolved(&repo.0).unwrap().unwrap();
    backend.fail_parks(1);

    assert!(jobs.session_ended(std::slice::from_ref(&root)).is_err());
    assert!(!(parked(&backend, &repo.0, &map) && parked(&backend, &repo.0, &skeleton)));
    jobs.session_ended(&[root]).unwrap();
    assert!(parked(&backend, &repo.0, &map) && parked(&backend, &repo.0, &skeleton));
}

/// Each file under `dir` with its text.
fn held_in(dir: &Path) -> BTreeMap<PathBuf, String> {
    (Disk::files_under(dir, |_| false).unwrap().into_iter())
        .map(|file| {
            let text = common::text_of(&file).unwrap();
            (file, text)
        })
        .collect()
}

#[test]
fn the_next_end_of_a_session_takes_no_claim_and_writes_nothing_in_a_job_already_parked() {
    let backend = FakeBackend::new();
    let (repo, map, skeleton) = served_and_ended("parked-twice", &backend);
    let jobs = common::jobs(&backend);
    backend.set_state(&map, SessionState::Idle);
    backend.set_state(&skeleton, SessionState::Working);
    let root = Disk::resolved(&repo.0).unwrap().unwrap();

    jobs.session_ended(std::slice::from_ref(&root)).unwrap();
    // A claim taken again would make these two files again.
    let runtime = fair_base::RuntimeDir::of(&root);
    for made in ["claim", ".gitignore"] {
        Disk::remove_file(&runtime.path().join(made)).unwrap();
    }
    let parked = held_in(runtime.path());
    assert!(!parked.is_empty());

    jobs.session_ended(&[root]).unwrap();
    assert_eq!(held_in(runtime.path()), parked);
}

#[test]
fn the_end_of_a_session_passes_over_a_linked_folder_that_is_no_checkout_and_writes_nothing_in_it() {
    let backend = FakeBackend::new();
    let jobs = common::jobs(&backend);
    let folder = fair_os::Scratch::new().unwrap();
    let links = fair_os::Scratch::new().unwrap();
    let user = fair_protocol::UserDir::at(links.path().to_path_buf());
    let root = Disk::resolved(folder.path()).unwrap().unwrap();
    user.note(&root).unwrap();
    assert_eq!(Disk::list(links.path()).unwrap().unwrap().len(), 1);

    // The hook parks only checkouts, so it parks nothing here, and the folder's link stays while the folder does.
    assert_eq!(user.jobs(), Vec::<fair_base::Resolved>::new());
    jobs.session_ended(&user.jobs()).unwrap();
    assert_eq!(Disk::list(links.path()).unwrap().unwrap().len(), 1);
    assert_eq!(Disk::list(folder.path()).unwrap().unwrap().len(), 0);
    // A folder named outright is refused.
    assert!(jobs.session_ended(&[root]).is_err());
    assert_eq!(Disk::list(folder.path()).unwrap().unwrap().len(), 0);
}

#[test]
fn the_end_of_a_session_passes_over_a_linked_folder_inside_a_checkout_and_writes_nothing_in_it() {
    let backend = FakeBackend::new();
    let jobs = common::jobs(&backend);
    let repo = Repo::new("inside-checkout", &[]);
    let inside = repo.0.join("inside");
    Disk::make_dir(&inside).unwrap();
    let links = fair_os::Scratch::new().unwrap();
    let user = fair_protocol::UserDir::at(links.path().to_path_buf());
    let root = Disk::resolved(&inside).unwrap().unwrap();
    user.note(&root).unwrap();

    assert_eq!(user.jobs(), Vec::<fair_base::Resolved>::new());
    jobs.session_ended(&user.jobs()).unwrap();
    assert_eq!(Disk::list(links.path()).unwrap().unwrap().len(), 1);
    // A folder named outright is refused.
    assert!(jobs.session_ended(&[root]).is_err());
    // Neither the folder nor the checkout around it was claimed.
    assert_eq!(Disk::list(&inside).unwrap().unwrap().len(), 0);
    let outer = Disk::resolved(&repo.0).unwrap().unwrap();
    assert!(!Disk::exists(fair_base::RuntimeDir::of(&outer).path()));
}

#[test]
fn serving_a_folder_that_is_no_checkout_is_refused_and_writes_nothing_in_it() {
    let backend = FakeBackend::new();
    let jobs = common::jobs(&backend);
    let folder = fair_os::Scratch::new().unwrap();
    let root = Disk::resolved(folder.path()).unwrap().unwrap();

    assert!(
        fair_protocol::OnDisk
            .serve(&root, &jobs, fair_protocol::StartAsk::default(), false)
            .is_err()
    );
    assert_eq!(Disk::list(folder.path()).unwrap().unwrap().len(), 0);
}

#[test]
fn adding_a_new_top_level_state_rule_plans_a_bodies_task_for_its_target_module() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("state-rule", &backend);

    // Append a brand-new untied top-level state rule governing `count` (which lives in `src/lib.rs`).
    let updated = format!("{DESIGN}rule r_non_negative must then `count` ≥ 0\n");
    repo.write("design/items.fair", &updated);
    host.poke();

    let change = host
        .status(calls::Status {})
        .slot
        .change
        .expect("adding a state rule must plan a carry change")
        .id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    let bodies = task_worker(&host, change, "bodies");
    let brief = host
        .brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("r_non_negative"), "{brief}");
    assert!(brief.contains("`src/lib.rs`"), "{brief}");
}

#[test]
fn removing_a_node_and_its_tie_row_carries_forward_without_carrying_back() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("drop-node-and-tie", &backend);

    let rule_id = repo.id("r_bounded");
    let without_rule = "# fair\nenum item_state = open | done\nconst max_items: int = 100\nrecord item { id: int, state: item_state }\nvar `count`: (int where 0 ≤ self ∧ self < max_items)\n";
    repo.write("design/items.fair", without_rule);
    let rule_prefix = format!("{rule_id}\t");
    let ties = repo.read(TIES_PATH);
    let mut cleaned = String::new();
    for line in ties.lines() {
        if !line.starts_with(&rule_prefix) {
            cleaned.push_str(line);
            cleaned.push('\n');
        }
    }
    write(&repo.0, TIES_PATH, &cleaned);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Remove rule and its tie"]);
    host.poke();

    // No code reads the gone rule through a row any more, so a change that runs carries forward alone.
    if let Some(change) = host.status(calls::Status {}).slot.change {
        let (shown, _) = host.change_shown(&change.id.spelled()).unwrap();
        assert!(
            !shown
                .tasks
                .iter()
                .any(|t| t.direction == fair_carry::Direction::Back),
            "cleaning up a deleted node's tie row must not trigger a carry back: {:?}",
            shown.tasks
        );
    }
    carry(&repo, &backend, &host);
    let status = host.status(calls::Status {});
    assert_eq!((status.slot.change, status.slot.stale), (None, Vec::new()));
    let log = repo.git(&["log", "-n", "3", "--format=%s"]);
    assert!(!log.contains("Carry back"), "{log}");
}

#[test]
fn skeleton_stays_fresh_after_bodies_lands_new_carries_rows() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("skeleton-fresh", &backend);

    let updated = format!("{DESIGN}const min_items: int = 1\n");
    repo.write("design/items.fair", &updated);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Add min_items"]);
    host.poke();

    let next_tree = format!("{TREE}\n/// The fewest items.\npub const MIN_ITEMS: i64 = 1;\n");
    let next_code = format!("{CODE}\n/// The fewest items.\npub const MIN_ITEMS: i64 = 1;\n");
    let next_rows = format!("{CODE_ROWS}min_items\tsrc/lib.rs\tMIN_ITEMS\tcarries\n");
    while let Some(change) = host.status(calls::Status {}).slot.change {
        let _ = change;
        let Some((id, dir, layer)) = ["module_map", "skeleton", "bodies", "comments"]
            .into_iter()
            .find_map(|layer| {
                worker(&host, &repo, &backend, layer).map(|(id, dir)| (id, dir, layer))
            })
        else {
            panic!("expected an active worker");
        };
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        let (rows, _) = match layer {
            "skeleton" => {
                let (rows, _) = answer(layer, &brief, &dir, &|path| {
                    path.ends_with("src/lib.rs").then(|| next_tree.clone())
                });
                (rows, Vec::new())
            }
            "bodies" => {
                write(&dir, "src/lib.rs", &next_code);
                (next_rows.clone(), Vec::new())
            }
            _ => answer(layer, &brief, &dir, &|_| None),
        };
        assert_eq!(
            host.done_stating(&id, "carried", &rows).unwrap(),
            Taken::default()
        );
    }

    let status = host.status(calls::Status {});
    assert!(
        status.slot.stale.is_empty(),
        "skeleton must not be stale after bodies lands new carries rows: {:?}",
        status.slot.stale
    );
}

/// A design commit adds a node and the map places it in `src/lib.rs`, which exists. The skeleton and bodies workers hand back their files as they were. After the land the node is declared in the copy and the code, or the host still owes it.
#[test]
fn a_node_placed_in_an_existing_module_is_declared_there_or_still_owed() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("placed-unrealized", &backend);
    repo.write(
        "design/items.fair",
        &format!("{DESIGN}const min_items: int = 1\n"),
    );
    host.poke();

    // The map places the node in `src/lib.rs`, and the skeleton and the bodies write nothing, as a worker that finds its files unchanged does.
    let mut sent_back = Vec::new();
    let mut submitted = Vec::new();
    for _ in 0..20 {
        let Some((id, dir, layer)) =
            ["module_map", "skeleton", "bodies"]
                .into_iter()
                .find_map(|layer| {
                    worker(&host, &repo, &backend, layer).map(|(id, dir)| (id, dir, layer))
                })
        else {
            break;
        };
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        let (rows, _) = answer(layer, &brief, &dir, &|_| None);
        let taken = host.done_stating(&id, "the files stand as they are", &rows);
        submitted.push(layer);
        if !matches!(&taken, Ok(taken) if *taken == Taken::default()) {
            sent_back.push(format!("{layer}: {taken:?}"));
            break;
        }
    }
    let status = host.status(calls::Status {});
    if !sent_back.is_empty() {
        // Sent back: the change holds, unlanded, and the refusal names the node.
        assert!(status.slot.change.is_some(), "{sent_back:?}");
        assert_ne!(status.slot.stands, JobStands::Settled, "{sent_back:?}");
        assert!(
            sent_back.iter().any(|back| back.contains("min_items")),
            "{sent_back:?}"
        );
        return;
    }
    let placed = format!(
        "{}\t{}:src/lib.rs\t\tplaces\t",
        repo.id("min_items"),
        crate_key(&repo.0, "app").unwrap()
    );
    assert!(
        repo.read(TIES_PATH).contains(&placed),
        "{}",
        repo.read(TIES_PATH)
    );

    let copy = repo.read(".fair/layers/app/skeleton/src/lib.rs");
    let code = repo.read("src/lib.rs");
    let declared = copy.contains("MIN_ITEMS") && code.contains("MIN_ITEMS");
    let owed = status.slot.change.is_some() || !status.slot.stale.is_empty();
    assert!(
        declared || owed,
        "min_items is placed in src/lib.rs, neither its copy nor its code declares it, and the host owes nothing: {:?}\nsubmitted: {submitted:?}\nlanded: {}\ncopy:\n{copy}",
        status.slot.stands,
        repo.git(&["log", "-1", "--format=%s"]),
    );
}

/// Each worker of `layer` with a task answers its brief by [`answer`] with `text`, stating `more` beside its rows, and submits, until none of `layer` has a task or one is sent back: what each submit gave, as the test reads it.
fn submit_each(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
    text: &dyn Fn(&str) -> Option<String>,
    more: &str,
) -> Vec<String> {
    let taken = format!("{:?}", Ok::<_, ()>(Taken::default()));
    let mut gave = Vec::new();
    for _ in 0..10 {
        let round = submit_once(host, repo, backend, layer, text, more);
        let done = round.is_empty() || round.iter().any(|one| *one != taken);
        gave.extend(round);
        if done {
            break;
        }
    }
    gave
}

/// Each worker of `layer` with a task now answers and submits once, as [`submit_each`] has them.
fn submit_once(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
    text: &dyn Fn(&str) -> Option<String>,
    more: &str,
) -> Vec<String> {
    (workers(host, repo, backend, layer).into_iter())
        .map(|(id, dir)| {
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            let (rows, _) = answer(layer, &brief, &dir, text);
            format!(
                "{:?}",
                host.done_stating(&id, "as briefed", &format!("{rows}{more}"))
            )
        })
        .collect()
}

/// The project carried, then a design commit that adds `min_items`, which the map places in `src/lib.rs`.
fn min_items_placed(name: &str, backend: &FakeBackend) -> (Repo, TestHost) {
    let (repo, host, _) = carried(name, backend);
    repo.write(
        "design/items.fair",
        &format!("{DESIGN}const min_items: int = 1\n"),
    );
    host.poke();
    let taken = submit_each(&host, &repo, backend, "module_map", &|_| None, "");
    assert_eq!(taken, [format!("{:?}", Ok::<_, ()>(Taken::default()))]);
    (repo, host)
}

/// A skeleton that hands back its copy as it was, with no item for a node the map just placed in it, is sent back naming the node, and the module's bodies do not start.
#[test]
fn a_skeleton_that_declares_nothing_for_a_newly_placed_node_is_sent_back_naming_it() {
    let backend = FakeBackend::new();
    let (repo, host) = min_items_placed("skeleton-lacks", &backend);

    let taken = submit_each(&host, &repo, &backend, "skeleton", &|_| None, "");
    assert!(
        taken
            .iter()
            .any(|taken| taken.contains("min_items") && taken.contains("is placed in")),
        "{taken:?}"
    );
    assert!(
        worker(&host, &repo, &backend, "bodies").is_none(),
        "{taken:?}"
    );
}

/// A skeleton whose results are sent back repeatedly for the same refusal retries once on the next model tier and then goes stuck for a person, whose decision names the node, and the change does not land.
#[test]
fn a_task_sent_back_three_times_for_the_same_refusal_waits_on_a_persons_decision() {
    let backend = FakeBackend::new();
    let (repo, host) = min_items_placed("repeats", &backend);
    let before = repo.git(&["rev-parse", "HEAD"]);
    let expected =
        (1 + fair_carry::MODEL_ESCALATIONS as usize) * fair_carry::TASK_SEND_BACKS as usize;
    let mut sent_back = 0;
    for _ in 0..(expected + 4) {
        let taken = submit_once(&host, &repo, &backend, "skeleton", &|_| None, "");
        if taken.is_empty() {
            break;
        }
        sent_back += taken
            .iter()
            .filter(|taken| taken.contains("min_items"))
            .count();
    }
    assert_eq!(sent_back, expected);
    let status = host.status(calls::Status {});
    let decisions = format!("{:?}", status.slot.decisions);
    assert!(
        decisions.contains("Repeats") && decisions.contains("min_items"),
        "{decisions}"
    );
    assert!(status.slot.change.is_some());
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
}

/// A job started fresh on a tip whose record counts `src/lib.rs` carried, though the item that carries the placed node `item` is gone from its copy and its code, plans that file's skeleton and bodies.
#[test]
fn a_fresh_start_plans_the_units_of_a_file_that_lacks_a_placed_nodes_item() {
    let backend = FakeBackend::new();
    let (carried, host, _) = carried("fresh-carried", &backend);
    drop(host);
    let item = "/// One item of the list.\npub struct Item {\n    pub id: i64,\n    pub state: ItemState,\n}\n\n";
    let files: Vec<(String, String)> = (carried.git(&["ls-files"]).lines())
        .filter(|path| *path != ROOT_PATH)
        .map(|path| {
            let text = common::text_of(carried.0.join(path)).unwrap();
            (path.to_owned(), text.replace(item, ""))
        })
        .collect();
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let repo = Repo::init(
        "fresh-owed",
        &common::text_of(carried.0.join(ROOT_PATH)).unwrap(),
        &files,
    );
    assert!(!repo.read("src/lib.rs").contains("pub struct Item"));
    assert!(
        !repo
            .read(".fair/layers/app/skeleton/src/lib.rs")
            .contains("pub struct Item")
    );

    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    let change = host.status(calls::Status {}).slot.change.unwrap();
    let layers = task_layers(&host, change.id);
    assert!(
        layers.contains(&"skeleton".to_owned()) && layers.contains(&"bodies".to_owned()),
        "{layers:?}"
    );
}

/// A new repository named `name` of the files `carried` tracks, each with the text `kept` gives of its path and text, less those it gives none of.
fn fresh_from(carried: &Repo, name: &str, kept: &dyn Fn(&str, String) -> Option<String>) -> Repo {
    let files: Vec<(String, String)> = (carried.git(&["ls-files"]).lines())
        .filter(|path| *path != ROOT_PATH)
        .filter_map(|path| {
            let text = common::text_of(carried.0.join(path)).unwrap();
            Some((path.to_owned(), kept(path, text)?))
        })
        .collect();
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    Repo::init(
        name,
        &common::text_of(carried.0.join(ROOT_PATH)).unwrap(),
        &files,
    )
}

/// A job started fresh with no carry record and no skeleton copies, on code whose every placed node has its item, adopts the code with no worker: the import stubs each copy from the code, so nothing is lacking.
#[test]
fn a_fresh_start_with_no_record_and_no_copy_adopts_tied_code_with_no_worker() {
    let backend = FakeBackend::new();
    let (carried, host, _) = carried("nocopy-carried", &backend);
    drop(host);
    let copy = ".fair/layers/app/skeleton/src/lib.rs";
    let stubbed = carried.read(copy);
    let repo = fresh_from(&carried, "nocopy", &|path, text| {
        (path != ".fair/carry" && !path.starts_with(".fair/layers/")).then_some(text)
    });
    let launched = backend.launched().len();

    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    let subjects = repo.git(&["log", "--format=%s"]);
    let status = host.status(calls::Status {});
    assert_eq!(
        (status.slot.change, status.slot.stale),
        (None, Vec::new()),
        "{subjects}"
    );
    assert_eq!(backend.launched().len(), launched, "{subjects}");
    assert!(subjects.contains("Adopt existing outputs"), "{subjects}");
    assert_eq!(repo.read(copy), stubbed);
}

/// A job started fresh on a design that changed since its rows were stamped starts no worker for the nodes someone compared with their code, and stamps their rows, whether or not a carry record came with the code. For nodes nobody compared, it asks for the bodies.
#[test]
fn a_fresh_start_starts_no_worker_for_a_changed_node_someone_compared() {
    let backend = FakeBackend::new();
    let (carried, host, _) = carried("compared-carried", &backend);
    drop(host);
    for (name, recorded) in [("compared-record", true), ("compared-adopted", false)] {
        let started = |compared: &[&str]| {
            let name = format!("{name}-{}", compared.len());
            let repo = fresh_from(&carried, &name, &|path, text| {
                let shared = path == ".fair/carry" || path.starts_with(".fair/layers/");
                match path {
                    "design/items.fair" => Some(rule_changed()),
                    _ => (recorded || !shared).then_some(text),
                }
            });
            // An ids table behind the design would have the host follow it as a person's edit.
            design(&repo, &["fmt", "design"]);
            for node in compared {
                confirm(&repo, node);
            }
            repo.git(&["add", "design"]);
            repo.git(&["commit", "-qm", "Leave the design as its commands do"]);
            let backend = FakeBackend::new();
            let host = repo.start(&backend);
            host.poke();
            host.arc().drained();
            (repo, backend, host)
        };

        let (_repo, _, host) = started(&[]);
        assert_eq!(bodies_asked(&host).as_deref(), Some("carry"), "{name}");

        // `fits` carries both.
        let (repo, backend, host) = started(&["r_bounded", "count"]);
        finish_comments(&host, &repo, &backend);
        let subjects = repo.git(&["log", "--format=%s"]);
        let slot = host.status(calls::Status {}).slot;
        assert_eq!(
            (slot.change, slot.stale),
            (None, Vec::new()),
            "{name}: {subjects}"
        );
        // Code whose node someone compared is taken over with the rest, not in an import of its own.
        let adoptions = (subjects.lines())
            .filter(|subject| subject.starts_with("Adopt existing outputs"))
            .count();
        assert_eq!(adoptions, usize::from(!recorded), "{name}: {subjects}");
        for layer in ["module_map", "skeleton", "bodies"] {
            let workers = common::workers_of(&host, &backend, layer).len();
            assert_eq!(workers, 0, "{name}, {layer}: {subjects}");
        }
    }
}

/// A job started fresh with no carry record that reads, on a tip where the item that carries the placed node `item` is gone from its copy and its code, carries that file's skeleton and bodies. An import only reads code, so it cannot add the item, and the look does not ask for one of that file again and again.
#[test]
fn a_fresh_start_with_no_record_carries_a_file_that_lacks_a_placed_nodes_item() {
    let backend = FakeBackend::new();
    let (carried, host, _) = carried("norecord-carried", &backend);
    drop(host);
    let item = "/// One item of the list.\npub struct Item {\n    pub id: i64,\n    pub state: ItemState,\n}\n\n";
    let record = common::text_of(carried.0.join(".fair/carry")).unwrap();
    let retired = record.replacen("# fair-carry 2", "# fair-carry 1", 1);
    assert_ne!(retired, record);
    for (name, record) in [
        ("norecord-retired", Some(retired.as_str())),
        ("norecord-none", None),
    ] {
        let repo = fresh_from(&carried, name, &|path, text| match path {
            ".fair/carry" => record.map(str::to_owned),
            _ => Some(text.replace(item, "")),
        });
        assert!(!repo.read("src/lib.rs").contains("pub struct Item"));

        let host = repo.start(&backend);
        host.poke();
        host.arc().drained();
        let subjects = repo.git(&["log", "--format=%s"]);
        let status = host.status(calls::Status {});
        let change = (status.slot.change.clone())
            .unwrap_or_else(|| panic!("{name}: {:?}\n{subjects}", status.slot));
        let (shown, _) = host.change_shown(&change.id.spelled()).unwrap();
        let by_carry: Vec<String> = (shown.tasks.iter())
            .filter(|task| task.direction == fair_carry::Direction::Carry)
            .map(|task| common::layer_of(&task.stage))
            .collect();
        assert!(
            by_carry.contains(&"skeleton".to_owned()) && by_carry.contains(&"bodies".to_owned()),
            "{name}: {:?}\n{subjects}",
            shown.tasks
        );
        // The files that lack nothing were adopted once, and no import repeats.
        let adoptions = (subjects.lines())
            .filter(|subject| subject.starts_with("Adopt existing outputs"))
            .count();
        assert!(adoptions <= 1, "{name}: {subjects}");

        // The carry's accept holds for that file: a skeleton result that writes nothing is sent back naming the node.
        let taken = submit_each(&host, &repo, &backend, "skeleton", &|_| None, "");
        assert!(
            taken.iter().any(|back| back.contains("`item`")),
            "{name}: {taken:?}"
        );
    }
}

/// A bodies result that answers `none` for a node the map placed is sent back naming the node: only the map decides that a node needs no item.
#[test]
fn a_bodies_result_that_answers_none_for_a_placed_node_is_sent_back_naming_it() {
    let backend = FakeBackend::new();
    let (repo, host) = min_items_placed("bodies-none", &backend);
    let copy =
        format!("{TREE}\n/// The fewest items a list holds.\npub const MIN_ITEMS: i64 = 1;\n");
    let taken = submit_each(
        &host,
        &repo,
        &backend,
        "skeleton",
        &|path| path.ends_with("skeleton/src/lib.rs").then(|| copy.clone()),
        "",
    );
    assert!(
        taken.iter().all(|taken| taken.starts_with("Ok(")),
        "{taken:?}"
    );

    let code =
        format!("{CODE}\n/// The fewest items a list holds.\npub const MIN_ITEMS: i64 = 1;\n");
    let taken = submit_each(
        &host,
        &repo,
        &backend,
        "bodies",
        &|path| (path == "src/lib.rs").then(|| code.clone()),
        "min_items\t\t\tnone\tno code reads it\n",
    );
    assert!(
        taken
            .iter()
            .any(|taken| taken.contains("min_items") && taken.contains("cannot answer it")),
        "{taken:?}"
    );
}

/// The carry record's `part` lines of the bodies stage at HEAD: where each bodies unit is marked carried.
fn bodies_marks(repo: &Repo) -> Vec<String> {
    let record = repo.git(&["show", "HEAD:.fair/carry"]);
    (record.lines())
        .filter(|line| line.starts_with("part\t") && line.contains("/bodies\t"))
        .map(str::to_owned)
        .collect()
}

/// A design commit changes the formal content of the rule `r_bounded`, which `fits` in `src/lib.rs` carries, and the bodies worker hands back its file as it was. The result is sent back naming the rule, or the change lands with the bodies of `src/lib.rs` still marked at their old inputs.
#[test]
fn a_changed_rule_whose_bodies_hand_back_nothing_does_not_land_marked_carried() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("changed-rule-unshown", &backend);
    let marks = bodies_marks(&repo);
    let code = repo.git(&["rev-parse", "HEAD:src/lib.rs"]);
    repo.write(
        "design/items.fair",
        &DESIGN.replace(
            "must then `count` ≤ max_items",
            "must then `count` < max_items",
        ),
    );
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    // The host commits the person's edit before the change begins; the change's land would move HEAD past it.
    let head = repo.git(&["rev-parse", "HEAD"]);

    // Each worker hands back its files as they were, as one that finds nothing to change does.
    let mut sent_back = Vec::new();
    for _ in 0..10 {
        let Some((id, dir, layer)) =
            ["module_map", "skeleton", "bodies"]
                .into_iter()
                .find_map(|layer| {
                    worker(&host, &repo, &backend, layer).map(|(id, dir)| (id, dir, layer))
                })
        else {
            break;
        };
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        let (rows, wrote) = answer(layer, &brief, &dir, &|_| None);
        assert_eq!(wrote, Vec::<String>::new(), "{layer}: {brief}");
        let taken = host.done_stating(&id, "the files stand as they are", &rows);
        if !matches!(&taken, Ok(taken) if *taken == Taken::default()) {
            sent_back.push(format!("{layer}: {taken:?}"));
            break;
        }
    }
    let status = host.status(calls::Status {});
    if !sent_back.is_empty() {
        // Sent back: the refusal names the rule, and the change holds, unlanded.
        assert!(
            sent_back.iter().any(|back| back.contains("r_bounded")),
            "{sent_back:?}"
        );
        assert!(status.slot.change.is_some(), "{sent_back:?}");
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
        return;
    }
    assert_eq!(repo.git(&["rev-parse", "HEAD:src/lib.rs"]), code);
    assert_eq!(
        bodies_marks(&repo),
        marks,
        "r_bounded changed, src/lib.rs is byte-identical, and the land moved its bodies mark: {:?}\nlanded: {}",
        status.slot.stands,
        repo.git(&["log", "-1", "--format=%s"]),
    );
}

/// `DESIGN` with the rule `r_bounded` saying `<` where it said `≤`.
fn rule_changed() -> String {
    DESIGN.replace(
        "must then `count` ≤ max_items",
        "must then `count` < max_items",
    )
}

/// The project carried, then a design commit that changes `r_bounded`, with the worker of the bodies task it plans, briefed.
fn rule_change_planned(name: &str, backend: &FakeBackend) -> (Repo, TestHost, SessionId) {
    let (repo, host, _) = carried(name, backend);
    repo.write("design/items.fair", &rule_changed());
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    let worker = task_worker(&host, change, "bodies");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    (repo, host, worker)
}

/// Confirms `node` in the checkout as a person's `design confirm` does.
fn confirm(repo: &Repo, node: &str) {
    design(repo, &["confirm", "design", node]);
}

/// Runs `fairbanks design` with `words` in the checkout.
fn design(repo: &Repo, words: &[&str]) {
    let mut run = std::process::Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    run.current_dir(&repo.0).arg("design").args(words);
    assert!(common::ran(run).succeeded(), "design {words:?}");
}

/// The direction of the bodies task a look plans, if it plans one.
fn bodies_asked(host: &TestHost) -> Option<String> {
    host.poke();
    let change = host.status(calls::Status {}).slot.change?.id;
    let (shown, _) = host.change_shown(&change.spelled()).unwrap();
    (shown.tasks.iter())
        .find(|task| common::layer_of(&task.stage) == "bodies")
        .map(|task| task.direction.to_string())
}

/// Makes the crate's design `design` and its root `code` where the one is left alone and where someone confirms what it changes, and holds that the first asks for bodies to go `asked`, and the second for none until the next edit.
fn asked_until_confirmed(name: &str, design: &str, code: &str, asked: &str) {
    let edit = |repo: &Repo| {
        let written = repo.read("src/lib.rs").replace(CODE, code);
        repo.write("design/items.fair", design);
        repo.write("src/lib.rs", &written);
        written
    };
    let backend = FakeBackend::new();
    let (repo, host, _) = carried(name, &backend);
    edit(&repo);
    assert_eq!(bodies_asked(&host).as_deref(), Some(asked));

    let backend = FakeBackend::new();
    let (repo, host, _) = carried(name, &backend);
    let written = edit(&repo);
    // `fits` carries both.
    confirm(&repo, "r_bounded");
    confirm(&repo, "count");
    assert_eq!(bodies_asked(&host), None);
    finish_comments(&host, &repo, &backend);
    host.look();
    let slot = host.status(calls::Status {}).slot;
    assert_eq!(slot.stands, JobStands::Settled);
    assert_eq!(repo.read("src/lib.rs"), written);
    assert_eq!(
        recorded(&repo, "src/lib.rs"),
        head_line(&repo, "src/lib.rs")
    );
    repo.write("src/lib.rs", &written.replace("= 100", "= 99"));
    assert_eq!(bodies_asked(&host).as_deref(), Some("back"));
}

/// `CODE` with the same limit written another way.
fn limit_respelled() -> String {
    CODE.replace("count < MAX_ITEMS", "count <= MAX_ITEMS - 1")
}

#[test]
fn a_changed_node_that_someone_confirmed_asks_no_code_worker() {
    asked_until_confirmed("confirmed-node", &rule_changed(), CODE, "carry");
}

#[test]
fn a_hand_edit_of_code_that_someone_confirmed_asks_no_code_worker() {
    asked_until_confirmed("confirmed-code", DESIGN, &limit_respelled(), "back");
}

#[test]
fn a_node_and_its_code_changed_together_and_confirmed_ask_no_code_worker() {
    asked_until_confirmed(
        "confirmed-both",
        &rule_changed(),
        &limit_respelled(),
        "back",
    );
}

/// Moves `fits` into a new module beside a new constant, in the design, the code and the table, and confirms each node of `looked`.
fn module_split(repo: &Repo, looked: &[&str]) {
    let fits = "\n/// Whether one more item fits.\npub fn fits(count: i64) -> bool {\n    count < MAX_ITEMS\n}\n";
    let root = repo.read("src/lib.rs").replace(fits, "\nmod limits;\n");
    repo.write("src/lib.rs", &root);
    repo.write(
        "src/limits.rs",
        &format!("//! What a list holds.\n\nuse crate::MAX_ITEMS;\n\n/// The fewest items.\npub const MIN_ITEMS: i64 = 1;\n{fits}"),
    );
    repo.write(
        "design/items.fair",
        &format!("{DESIGN}const min_items: int = 1\n"),
    );
    let count = repo.id("count");
    let table: String = (repo.read(TIES_PATH).lines())
        .map(|line| {
            let moves = line.contains("\tfits\t") || line.starts_with(&format!("{count}\t"));
            let line = if moves {
                line.replace("src/lib.rs", "src/limits.rs")
            } else {
                line.to_owned()
            };
            line + "\n"
        })
        .collect();
    repo.write(
        TIES_PATH,
        &format!("{table}min_items\tapp:src/limits.rs\tMIN_ITEMS\tcarries\nmin_items\tapp:src/limits.rs\t\tplaces\n"),
    );
    let mut fmt = std::process::Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    fmt.current_dir(&repo.0).args(["design", "fmt", "design"]);
    assert!(common::ran(fmt).succeeded(), "fmt");
    for node in looked {
        confirm(repo, node);
    }
}

#[test]
fn a_new_file_whose_nodes_someone_confirmed_is_taken_as_it_stands() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("confirmed-file", &backend);
    module_split(&repo, &["count", "r_bounded", "min_items"]);
    let written = repo.read("src/limits.rs");
    host.poke();
    host.look();
    let slot = host.status(calls::Status {}).slot;
    let asked = slot.change.map(|change| {
        let (shown, _) = host.change_shown(&change.id.spelled()).unwrap();
        (shown.tasks.iter())
            .map(|task| format!("{} {} {:?}", task.stage, task.direction, task.why))
            .collect::<Vec<_>>()
    });
    assert_eq!((slot.stands, asked), (JobStands::Settled, None));
    assert_eq!(repo.read("src/limits.rs"), written);
    for path in ["src/lib.rs", "src/limits.rs"] {
        assert_eq!(recorded(&repo, path), head_line(&repo, path));
    }
    // The skeleton follows the code.
    let copy = |path: &str| repo.read(&format!(".fair/layers/app/skeleton/{path}"));
    assert!(copy("src/lib.rs").contains("mod limits;"));
    assert!(!copy("src/lib.rs").contains("fn fits"));
    assert!(copy("src/limits.rs").contains("todo!()"));
}

#[test]
fn a_new_file_that_holds_a_node_nobody_confirmed_asks_a_code_worker() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("unconfirmed-file", &backend);
    module_split(&repo, &["count", "r_bounded"]);
    assert!(bodies_asked(&host).is_some());
}

/// The stamp cell of each `carries` or `tests` row of `node` in the table at HEAD, in order.
fn stamps_of(repo: &Repo, node: &str) -> Vec<String> {
    let id = repo.id(node);
    let table = repo.git(&["show", &format!("HEAD:{TIES_PATH}")]);
    (table.lines())
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|cells| cells[0] == id && ["carries", "tests"].contains(&cells[3]))
        .map(|cells| cells.get(5).copied().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_changed_test_neither_carries_a_rule_nor_reopens_it_after_a_code_change() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("changed-test", &backend);
    let file = "src/lib.rs";
    let test = "#[test]\nfn boundary() { assert!(!fits(MAX_ITEMS)); }\n";
    repo.write(file, &format!("{}\n{test}", repo.read(file)));
    repo.write(
        TIES_PATH,
        &format!(
            "{}r_bounded\tapp:src/lib.rs\tboundary\ttests\n",
            repo.read(TIES_PATH)
        ),
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Carry\n\nFair-Cause: run"]);
    host.look();
    let stamps = stamps_of(&repo, "r_bounded");
    let [code, check] = stamps.as_slice() else {
        panic!("{stamps:?}")
    };
    assert_ne!(check, "");

    repo.write("design/items.fair", &rule_changed());
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(&host, change, "bodies");
    let dir = worker_dir(&backend, &repo, &worker);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let edited = repo.read(file).replace("!fits(MAX_ITEMS)", "fits(0)");
    write(&dir, file, &edited);
    let refused = host.done(&worker, "only edited the test").unwrap_err();
    assert!(refused.to_string().contains("r_bounded"), "{refused}");
    write(
        &dir,
        file,
        &edited.replace("count < MAX_ITEMS", "count <= MAX_ITEMS - 1"),
    );
    host.done(&worker, "adjusted the limit check").unwrap();
    finish_comments(&host, &repo, &backend);
    host.look();
    let current = stamps_of(&repo, "r_bounded");
    assert_ne!(&current[0], code);
    assert_eq!(&current[1], check);
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
}

/// The person agrees that no production change is needed. The only row is
/// a changed test, so there is no stamp that can record this decision.
#[test]
fn agreeing_to_a_changed_test_alone_survives_the_next_look() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("changed-test-only", &backend);
    let file = "src/lib.rs";
    let test = "#[test]\nfn boundary() { assert!(!fits(MAX_ITEMS)); }\n";
    repo.write(file, &format!("{}\n{test}", repo.read(file)));
    let id = repo.id("r_bounded");
    let ties = repo.read(TIES_PATH);
    let mut table = ties
        .lines()
        .filter(|line| {
            !(line.starts_with(&format!("{id}\t")) && line.split('\t').nth(3) == Some("carries"))
        })
        .collect::<Vec<_>>()
        .join("\n");
    table.push_str("\nr_bounded\tapp:src/lib.rs\tboundary\ttests\n");
    repo.write(TIES_PATH, &table);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Carry\n\nFair-Cause: run"]);
    host.look();
    let was = stamps_of(&repo, "r_bounded");
    assert!(
        matches!(was.as_slice(), [one] if !one.is_empty()),
        "{was:?}"
    );
    repo.write("design/items.fair", &rule_changed());
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(&host, change, "bodies");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = worker_dir(&backend, &repo, &worker);
    let edited = repo.read(file).replace("!fits(MAX_ITEMS)", "fits(0)");
    write(&dir, file, &edited);
    let launched = agree_unchanged(&repo, &host, &worker, &backend, &was);
    host.look();
    assert!(repo.read(file).contains("assert!(fits(0));"));
    assert_eq!(stamps_of(&repo, "r_bounded"), was);
    assert_eq!(backend.launched().len(), launched);
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    drop(host);
    let host = repo.start(&backend);
    host.look();
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    let next = rule_changed().replace(
        "must then `count` < max_items",
        "must then `count` + 1 ≤ max_items",
    );
    repo.write("design/items.fair", &next);
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(&host, change, "bodies");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let refused = host.done(&worker, "previous agreement").unwrap_err();
    assert!(refused.to_string().contains("r_bounded"), "{refused}");
}

/// A worker that answers `unchanged` for the changed rule, with why, has its result accepted and the change landed, while the rule's rows keep the stamp of its old text and the job waits on a person's decision with nothing stale. Agreeing stamps the rows anew, and the job settles.
#[test]
fn an_unchanged_answer_lands_the_change_and_the_rule_waits_on_a_persons_agreement() {
    let backend = FakeBackend::new();
    let (repo, host, worker) = rule_change_planned("unchanged-answer", &backend);
    let was = stamps_of(&repo, "r_bounded");
    assert!(was.iter().all(|stamp| !stamp.is_empty()), "{was:?}");
    let launched = agree_unchanged(&repo, &host, &worker, &backend, &was);
    assert_ne!(stamps_of(&repo, "r_bounded"), was);
    assert_eq!(backend.launched().len(), launched);
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
}

fn agree_unchanged(
    repo: &Repo,
    host: &TestHost,
    worker: &SessionId,
    backend: &FakeBackend,
    was: &[String],
) -> usize {
    let answer = Report::Open {
        targets: Vec::new(),
        at: "r_bounded".parse().unwrap(),
        kind: ReportKind::UNCHANGED,
        text: fair_project::NonBlankWords::try_from(common::sent(
            "fits already refuses a full list",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(worker), calls::Finding { report: answer })
        .unwrap();
    host.arc().drained();
    assert_eq!(
        host.done_stating(worker, "the code stands", "").unwrap(),
        Taken::default()
    );
    finish_comments(host, repo, backend);
    host.poke();
    host.arc().drained();

    // The change landed, the rule's rows wait at their old stamp, and the job waits on the person, not on stale code.
    let status = host.status(calls::Status {});
    assert_eq!(status.slot.change, None);
    assert_eq!(status.slot.stale, Vec::new());
    assert_eq!(stamps_of(repo, "r_bounded"), was);
    assert_eq!(
        status.slot.stands,
        JobStands::Decides {
            kind: DecisionKind::Unchanged
        }
    );
    let row = (status.slot.decisions.iter())
        .find_map(|decision| match decision {
            Decision::Unchanged { row } => Some(row.id()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{:?}", status.slot.decisions));

    // Agree at the fold the worker saw.
    let launched = backend.launched().len();
    host.decide_engine(Decided::Agree {
        row,
        why: fair_base::SentWords::default(),
    })
    .unwrap();
    host.poke();
    host.arc().drained();
    let status = host.status(calls::Status {});
    assert_eq!(status.slot.decisions, Vec::new());
    launched
}

/// A change that places a new node in `src/lib.rs` and changes `r_bounded`, whose bodies declare the new node and answer `unchanged` for `r_bounded`, lands with the module carried and nothing stale: only `r_bounded`'s rows wait on the person. A later change of the cap in the same module is accepted with the cap's code changed alone, and its brief names no waiting rule.
#[test]
fn an_unchanged_answer_holds_its_node_alone_and_no_later_task_owes_it() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("unchanged-beside", &backend);
    let added = "const min_items: int = 1\n";
    repo.write("design/items.fair", &format!("{}{added}", rule_changed()));
    host.poke();
    let ok = format!("{:?}", Ok::<_, ()>(Taken::default()));
    let taken = submit_each(&host, &repo, &backend, "module_map", &|_| None, "");
    assert_eq!(taken, std::slice::from_ref(&ok));
    let copy =
        format!("{TREE}\n/// The fewest items a list holds.\npub const MIN_ITEMS: i64 = 1;\n");
    let taken = submit_each(
        &host,
        &repo,
        &backend,
        "skeleton",
        &|path| path.ends_with("skeleton/src/lib.rs").then(|| copy.clone()),
        "",
    );
    assert!(taken.iter().all(|taken| *taken == ok), "{taken:?}");
    let (worker, _) = worker(&host, &repo, &backend, "bodies").unwrap();
    let answer = Report::Open {
        targets: Vec::new(),
        at: "r_bounded".parse().unwrap(),
        kind: ReportKind::UNCHANGED,
        text: fair_project::NonBlankWords::try_from(common::sent(
            "fits already refuses a full list",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report: answer })
        .unwrap();
    host.arc().drained();
    let code =
        format!("{CODE}\n/// The fewest items a list holds.\npub const MIN_ITEMS: i64 = 1;\n");
    let taken = submit_each(
        &host,
        &repo,
        &backend,
        "bodies",
        &|path| (path == "src/lib.rs").then(|| code.clone()),
        "",
    );
    assert!(taken.iter().all(|taken| *taken == ok), "{taken:?}");
    finish_comments(&host, &repo, &backend);
    host.poke();
    host.arc().drained();
    let status = host.status(calls::Status {});
    assert_eq!((status.slot.change, status.slot.stale), (None, Vec::new()));
    assert_eq!(
        status.slot.stands,
        JobStands::Decides {
            kind: DecisionKind::Unchanged
        }
    );

    // A person changes the cap, which `src/lib.rs` carries too.
    let capped = format!("{}{added}", rule_changed()).replace("= 100", "= 90");
    repo.write("design/items.fair", &capped);
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(&host, change, "bodies");
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    let changed = (brief.lines())
        .find(|line| line.starts_with("The design nodes this change added or changed"))
        .unwrap_or_else(|| panic!("{brief}"));
    assert!(changed.contains("max_items"), "{changed}");
    assert!(!changed.contains("r_bounded"), "{changed}");
    assert_eq!(
        done_shown((&host, &repo, &backend), &worker, "lowered the cap").unwrap(),
        Taken::default()
    );
    finish_comments(&host, &repo, &backend);
    host.poke();
    host.arc().drained();
    let status = host.status(calls::Status {});
    assert_eq!((status.slot.change, status.slot.stale), (None, Vec::new()));
    assert_eq!(
        status.slot.stands,
        JobStands::Decides {
            kind: DecisionKind::Unchanged
        }
    );
}

/// A bodies result for the changed rule that ties it to another item it leaves as it was is sent back naming the rule: a new row shows a node only when no item carried it before.
#[test]
fn a_new_row_to_an_unchanged_item_does_not_show_a_rule_that_had_an_item() {
    let backend = FakeBackend::new();
    let (_repo, host, worker) = rule_change_planned("retied", &backend);
    let taken = host.done_stating(
        &worker,
        "tied the rule to the cap",
        "r_bounded\tsrc/lib.rs\tMAX_ITEMS\tcarries\n",
    );
    let refused = format!("{taken:?}");
    assert!(
        refused.contains("`r_bounded` changed since its code was last shown to carry it"),
        "{refused}"
    );
}

/// A design commit that changes only comments and layout reaches no worker and no person, and leaves nothing stale.
#[test]
fn a_design_edit_of_comments_and_layout_alone_plans_no_task() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("gloss", &backend);
    let launched = backend.launched().len();
    let glossed = DESIGN.replace(
        "rule r_bounded must then `count` ≤ max_items\n",
        "# The list never overflows.\nrule r_bounded must then `count`  ≤  max_items  # checked on add\n",
    );
    repo.write("design/items.fair", &glossed);
    host.poke();
    host.arc().drained();
    let status = host.status(calls::Status {});
    assert_eq!(status.slot.change, None);
    assert_eq!(status.slot.stale, Vec::new());
    assert_eq!(status.slot.decisions, Vec::new());
    assert_eq!(backend.launched().len(), launched);
    assert!(
        held_or_asked(&host, None).is_empty(),
        "{:?}",
        held_or_asked(&host, None)
    );
}

/// A rule nested under an effect changes while the effect's item stays as it was: the module's bodies are sent back naming the effect, whose item carries the rule.
#[test]
fn a_changed_rule_nested_under_an_effect_needs_the_effects_item_changed() {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("nested-shown", &backend);
    let effect = format!(
        "{PARTS}enum tally_state = idle | busy\nenum tally_event = go\nrecord tally {{ state: tally_state, n: int }}\nmachine tallies over tally.state on tally_event initial idle otherwise stay\n  idle on go → busy do bump\neffect bump writes n\n  rule bump_sets must then n' := 1\n"
    );
    repo.write("design/parts.fair", &effect);
    let placed: String = ["tally_state", "tally_event", "tally", "tallies", "bump"]
        .map(|node| format!("{node}\ta:src/x.rs\t\tplaces\tworker\t\tthe module\n"))
        .concat();
    let table = repo.read(TIES_PATH);
    repo.write(TIES_PATH, &format!("{table}{placed}"));
    host.poke();
    carry(&repo, &backend, &host);
    assert!(
        stamps_of(&repo, "bump")
            .iter()
            .any(|stamp| !stamp.is_empty()),
        "{}",
        repo.read(TIES_PATH)
    );

    // A design commit changes the nested rule alone, and the worker hands the module back as it was.
    repo.write("design/parts.fair", &effect.replace("n' := 1", "n' := 2"));
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(&host, change, "bodies");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let refused = format!("{:?}", host.done_stating(&worker, "as it is", ""));
    assert!(
        refused.contains("`bump` (through `bump.bump_sets`)")
            && refused.contains("changed since its code was last shown"),
        "{refused}"
    );
}

/// A design commit adds an op under the enum `item_state` and leaves the enum's own line as it was. The bodies worker writes the op's method with its row and leaves the enum's code as it was: its result is accepted with no `unchanged` report, and the job settles with no person's decision and the enum's rows at their stamps.
#[test]
fn an_op_added_under_an_enum_lands_with_the_enums_code_as_it_was_and_no_persons_decision() {
    added_op_settles("added-op", None);
}

/// As above, with the worker also answering `unchanged` for the enum: the design shows its code carries it once the op's row is taken, so the host closes the answer and no person decides it.
#[test]
fn an_unchanged_answer_for_an_enum_whose_op_was_added_closes_with_no_persons_decision() {
    let answer = Report::Open {
        targets: Vec::new(),
        at: "item_state".parse().unwrap(),
        kind: ReportKind::UNCHANGED,
        text: fair_project::NonBlankWords::try_from(common::sent(
            "ItemState already has both variants",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    let repo = added_op_settles("added-op-unchanged", Some(answer));
    assert!(
        !common::text_of(repo.0.join(".fair/findings"))
            .unwrap_or_default()
            .contains("unchanged:"),
        "{:?}",
        common::text_of(repo.0.join(".fair/findings"))
    );
}

/// Adds an op under `item_state`, has the bodies worker write its method and row, and `report` where given, and checks that the job settles with no person's decision and the enum's rows at their stamps.
fn added_op_settles(name: &str, report: Option<Report<fair_carry::RowId>>) -> Repo {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried(name, &backend);
    let was = stamps_of(&repo, "item_state");
    assert!(
        matches!(was.as_slice(), [stamp] if !stamp.is_empty()),
        "{was:?}"
    );
    repo.write(
        "design/items.fair",
        &DESIGN.replace(
            "enum item_state = open | done\n",
            "enum item_state = open | done\n  op is_done(self) → bool = self = item_state.done\n",
        ),
    );
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
    let worker = task_worker(&host, change, "bodies");
    let dir = worker_dir(&backend, &repo, &worker);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let method = "\nimpl ItemState {\n    pub fn is_done(&self) -> bool {\n        matches!(self, ItemState::Done)\n    }\n}\n";
    write(
        &dir,
        "src/lib.rs",
        &format!("{}{method}", repo.read("src/lib.rs")),
    );
    if let Some(report) = report {
        host.arc()
            .finding(&Caller::worker(&worker), calls::Finding { report })
            .unwrap();
        host.arc().drained();
    }
    let taken = host.done_stating(
        &worker,
        "added is_done",
        "item_state.is_done\tsrc/lib.rs\tItemState::is_done\tcarries\n",
    );
    assert_eq!(taken.unwrap(), Taken::default());
    finish_comments(&host, &repo, &backend);
    host.poke();
    host.arc().drained();

    let status = host.status(calls::Status {});
    assert_eq!((status.slot.change, status.slot.stale), (None, Vec::new()));
    assert_eq!(status.slot.decisions, Vec::new());
    assert_eq!(status.slot.stands, JobStands::Settled);
    assert_eq!(stamps_of(&repo, "item_state"), was);
    assert!(
        stamps_of(&repo, "is_done")
            .iter()
            .any(|stamp| !stamp.is_empty()),
        "{}",
        repo.read(TIES_PATH)
    );
    repo
}

/// A job started fresh on a tip whose design changed a rule since its rows were stamped, its code as it was, plans the bodies of the rule's module.
#[test]
fn a_fresh_start_plans_the_bodies_of_a_rule_that_changed_since_its_stamp() {
    let backend = FakeBackend::new();
    let (carried, host, _) = carried("fresh-stamped", &backend);
    drop(host);
    let files: Vec<(String, String)> = (carried.git(&["ls-files"]).lines())
        .filter(|path| *path != ROOT_PATH)
        .map(|path| {
            let text = common::text_of(carried.0.join(path)).unwrap();
            let text = if path == "design/items.fair" {
                rule_changed()
            } else {
                text
            };
            (path.to_owned(), text)
        })
        .collect();
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let repo = Repo::init(
        "fresh-unshown",
        &common::text_of(carried.0.join(ROOT_PATH)).unwrap(),
        &files,
    );
    assert!(
        stamps_of(&repo, "r_bounded")
            .iter()
            .all(|stamp| !stamp.is_empty())
    );

    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    let change = host.status(calls::Status {}).slot.change.unwrap();
    assert_eq!(task_layers(&host, change.id), ["bodies"]);
}

/// A job started fresh on a tip whose design does not read, its code as a carry left it, starts no change, launches no worker, moves no branch and names the file that does not read: with the carry record its carry left, with one of a retired version, and with none.
#[test]
fn a_fresh_start_on_a_design_that_does_not_read_plans_nothing_and_names_the_file() {
    let backend = FakeBackend::new();
    let (carried, host, _) = carried("unread-carried", &backend);
    drop(host);
    let unread = DESIGN.replace(
        "const max_items: int = 100\n",
        "const max_items: int = 100\n  intent the cap keeps a list small\n",
    );
    let record = common::text_of(carried.0.join(".fair/carry")).unwrap();
    let retired = record.replacen("# fair-carry 2", "# fair-carry 1", 1);
    assert_ne!(retired, record);
    for (name, record) in [
        ("unread-current", Some(record.as_str())),
        ("unread-retired", Some(retired.as_str())),
        ("unread-none", None),
    ] {
        let files: Vec<(String, String)> = (carried.git(&["ls-files"]).lines())
            .filter(|path| *path != ROOT_PATH)
            .filter_map(|path| {
                let text = match path {
                    "design/items.fair" => unread.clone(),
                    ".fair/carry" => record?.to_owned(),
                    path => common::text_of(carried.0.join(path)).unwrap(),
                };
                Some((path.to_owned(), text))
            })
            .collect();
        let files: Vec<(&str, &str)> = (files.iter())
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        let repo = Repo::init(
            name,
            &common::text_of(carried.0.join(ROOT_PATH)).unwrap(),
            &files,
        );
        let head = repo.git(&["rev-parse", "HEAD"]);
        let launched = backend.launched().len();

        let host = repo.start(&backend);
        host.poke();
        host.arc().drained();
        let status = host.status(calls::Status {});
        let events = host.events(calls::Events { since: None });
        assert_eq!(status.slot.change, None, "{name}: {events:?}");
        assert_eq!(backend.launched().len(), launched, "{name}: {events:?}");
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), head, "{name}");
        assert_eq!(repo.git(&["status", "--porcelain"]), "", "{name}");
        let said = format!("{events:?}");
        assert!(
            ["ChecksFailed", "parse.syntax", "design/items.fair"]
                .iter()
                .all(|part| said.contains(part)),
            "{name}: {said}"
        );

        // Once the design reads again the job settles with no worker: the code stands as its carry left it, and a record that did not read is written anew.
        repo.write("design/items.fair", DESIGN);
        host.poke();
        host.arc().drained();
        let status = host.status(calls::Status {});
        assert_eq!(
            (status.slot.change, status.slot.stale, status.slot.stands),
            (None, Vec::new(), JobStands::Settled),
            "{name}: {}",
            repo.git(&["log", "--format=%s", "-6"])
        );
        assert_eq!(backend.launched().len(), launched, "{name}");
        let record = repo.read(".fair/carry");
        assert!(
            record.starts_with("# fair-carry 2\npart\t"),
            "{name}: {record}"
        );
    }
}

/// A person's undo leaves the code of a changed rule owing, which waits on the person. A design commit that does not read says nothing of what is owed: the code stays named stale, and no carry of it starts while the design does not read.
#[test]
fn a_design_that_does_not_read_leaves_what_an_undo_left_owing_as_it_stood() {
    let backend = FakeBackend::new();
    let (repo, host, worker) = rule_change_planned("unread-undone", &backend);
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(
        done_shown((&host, &repo, &backend), &worker, "made the bound strict").unwrap(),
        Taken::default()
    );
    finish_comments(&host, &repo, &backend);
    host.poke();
    host.arc().drained();
    host.undo(calls::Undo { change }).unwrap();
    host.poke();
    host.arc().drained();
    let status = host.status(calls::Status {});
    let owed = status.slot.stale.clone();
    assert_eq!(status.slot.change, None);
    assert!(!owed.is_empty(), "{:?}", status.slot);
    let launched = backend.launched().len();

    let unread = rule_changed().replace(
        "const max_items: int = 100\n",
        "const max_items: int = 100\n  intent the cap keeps a list small\n",
    );
    repo.write("design/items.fair", &unread);
    host.poke();
    host.arc().drained();
    let status = host.status(calls::Status {});
    assert_eq!((status.slot.change, status.slot.stale), (None, owed));
    assert_eq!(backend.launched().len(), launched);
}

/// A person's `carries` row on carried code plans no task and leaves nothing stale; a settle stamps it with no worker, so a later change of its node owes the code that carries it.
#[test]
fn a_persons_row_is_stamped_at_the_settle_and_a_later_change_of_its_node_is_owed() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("persons-row", &backend);
    let launched = backend.launched().len();
    let id = repo.id("r_bounded");
    let mut kept = String::new();
    for line in repo.read(TIES_PATH).lines() {
        if !line.starts_with(&format!("{id}\t")) {
            let _ = writeln!(kept, "{line}");
        }
    }
    repo.write(
        TIES_PATH,
        &format!("{kept}r_bounded\tapp:src/lib.rs\tMAX_ITEMS\tcarries\n"),
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Tie the rule to the cap"]);
    host.poke();
    carry(&repo, &backend, &host);
    let status = host.status(calls::Status {});
    assert_eq!((status.slot.change, status.slot.stale), (None, Vec::new()));
    assert_eq!(backend.launched().len(), launched);
    let stamps = stamps_of(&repo, "r_bounded");
    assert_eq!(stamps.len(), 1, "{}", repo.read(TIES_PATH));
    assert!(!stamps[0].is_empty(), "{}", repo.read(TIES_PATH));

    // The rule changes, and the code its one row ties it to owes work, once the cascade of the person's edit goes on.
    repo.write("design/items.fair", &rule_changed());
    host.poke();
    assert!(host.continue_blast());
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(task_layers(&host, change), ["bodies"]);
}

/// A bodies result that states a `tests` row of a node an earlier change's map placed, and writes no file, plans no task of the map, in its change or after its land.
#[test]
fn a_tests_row_a_result_states_of_a_placed_node_plans_no_map_task() {
    let backend = FakeBackend::new();
    let (repo, host, worker) = rule_change_planned("map-unwoken", &backend);
    let answer = Report::Open {
        targets: Vec::new(),
        at: "r_bounded".parse().unwrap(),
        kind: ReportKind::UNCHANGED,
        text: fair_project::NonBlankWords::try_from(common::sent(
            "fits already refuses a full list",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report: answer })
        .unwrap();
    host.arc().drained();
    let rows = "max_items\tsrc/lib.rs\tfits\ttests\tcorner_case: the cap bounds the count\n";
    assert_eq!(
        host.done_stating(&worker, "fits tests the cap", rows)
            .unwrap(),
        Taken::default()
    );
    finish_comments(&host, &repo, &backend);
    host.poke();
    host.arc().drained();
    let status = host.status(calls::Status {});
    assert_eq!(
        (status.slot.change, status.slot.stale),
        (None, Vec::new()),
        "{:?}",
        repo.git(&["log", "-3", "--format=%s"])
    );
    let ties = repo.read(TIES_PATH);
    assert!(ties.contains("src/lib.rs\tfits\ttests"), "{ties}");
    let landed = repo.git(&["log", "-1", "--format=%B"]);
    assert!(!landed.contains("module_map"), "{landed}");
}

fn two_tile_crate(name: &str, api_src: &str, use_src: &str) -> (Repo, String) {
    // Give `src/z.rs` a full `ROOM = 8` submodule branch (`src/z/c0..c6`) so `src/a.rs` and
    // `src/a_helper.rs` share Tile 1 while `src/z.rs` sits in its own `branch:src/z` Tile 2 even
    // under coupling-aware hierarchical tiling.
    let design = "# fair\nconst a_0: int = 0\nconst helper_val: int = 1\nconst z_0: int = 2\n";
    let lib = String::from("pub mod a;\npub mod a_helper;\npub mod z;\n");
    let mut z_mods = String::new();
    let mut owned: Vec<(String, String)> = vec![
        ("Cargo.toml".to_owned(), MANIFEST.to_owned()),
        ("src/a.rs".to_owned(), api_src.to_owned()),
        (
            "src/a_helper.rs".to_owned(),
            "pub const HELPER_VAL: i64 = 1;\n".to_owned(),
        ),
        ("design/items.fair".to_owned(), design.to_owned()),
    ];
    for i in 0..7 {
        let _ = writeln!(z_mods, "pub mod c{i};");
        owned.push((
            format!("src/z/c{i}.rs"),
            format!("pub const C{i}: i64 = {i};\n"),
        ));
    }
    owned.push(("src/z.rs".to_owned(), format!("{z_mods}{use_src}")));
    owned.push(("src/lib.rs".to_owned(), lib));
    let refs: Vec<(&str, &str)> = owned
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let repo = Repo::new(name, &refs);
    let ties = concat!(
        "a_0\tapp:src/a.rs\t\tplaces\n",
        "a_0\tapp:src/a.rs\tapi\tcarries\n",
        "helper_val\tapp:src/a_helper.rs\t\tplaces\n",
        "helper_val\tapp:src/a_helper.rs\tHELPER_VAL\tcarries\n",
        "z_0\tapp:src/z.rs\t\tplaces\n",
        "z_0\tapp:src/z.rs\tcall_api\tcarries\n",
    );
    repo.write(TIES_PATH, ties);
    repo.git(&["add", "."]);
    repo.git(&[
        "commit",
        "--quiet",
        "-m",
        "Place nodes in a, a_helper, and z",
    ]);
    (repo, design.to_owned())
}

#[test]
fn bodies_brief_lists_other_tile_files_and_cross_tile_shape_wakes_intra_crate_caller() {
    let backend = FakeBackend::new();
    let api_before = "pub fn api() -> i64 {\n    1\n}\n";
    let api_after = "pub fn api(scale: i64) -> i64 {\n    scale\n}\n";
    let use_before = "pub fn call_api() -> i64 {\n    crate::a::api()\n}\n";
    let mut z_mods = String::new();
    for i in 0..7 {
        let _ = writeln!(z_mods, "pub mod c{i};");
    }
    let use_after = format!("{z_mods}pub fn call_api() -> i64 {{\n    crate::a::api(2)\n}}\n");
    let (repo, design) = two_tile_crate("intra-crate-shapes", api_before, use_before);

    // `src/z.rs` does not compile between the change of `api` and its own.
    let cargo = CannedCargo::ending(|call| {
        let stale = call.holds("fn api(scale: i64)") && call.holds("crate::a::api()");
        (call.is("check") && stale).then(|| {
            call.failed("error[E0061]: this function takes 1 argument but 0 arguments were supplied\n --> src/z.rs:9:5\n")
        })
    });
    let host = repo.start_on(&backend, "", cargo);
    host.poke();
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // Edit only `a_0`: `bodies` runs on `a.rs`'s tile, changes `api`'s signature, and must wake `b.rs`'s tile by shape.
    let updated = design.replace("const a_0: int = 0", "const a_0: int = 99");
    repo.write("design/items.fair", &updated);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Update a_0"]);
    host.poke();

    let mut saw_other_tile_files = false;
    let mut a_brief = String::new();
    let mut saw_shape_wake_on_b = false;
    for _ in 0..16 {
        if host.status(calls::Status {}).slot.change.is_none() {
            break;
        }
        let Some((id, dir, layer)) = ["module_map", "skeleton", "bodies", "comments"]
            .into_iter()
            .find_map(|layer| {
                worker(&host, &repo, &backend, layer).map(|(id, dir)| (id, dir, layer))
            })
        else {
            panic!("expected an active worker");
        };
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        if layer == "skeleton" {
            let (rows, _) = answer(layer, &brief, &dir, &|path| {
                path.ends_with("src/a.rs")
                    .then(|| "pub fn api(scale: i64) -> i64 {\n    todo!()\n}\n".to_owned())
            });
            assert_eq!(
                host.done_stating(&id, "stubbed", &rows).unwrap(),
                Taken::default()
            );
            continue;
        }
        if layer == "bodies" && brief.contains("- `src/a.rs`") {
            a_brief.clone_from(&brief);
            if brief.contains("Other files in your tile you may update if a signature changes:")
                && brief.contains("`src/a_helper.rs`")
                && !brief.contains("`src/z.rs`")
            {
                saw_other_tile_files = true;
            }
            write(&dir, "src/a.rs", api_after);
            assert_eq!(
                host.done_stating(&id, "changed api signature", "").unwrap(),
                Taken::default()
            );
            continue;
        }
        if layer == "bodies" && brief.contains("- `src/z.rs`") {
            assert!(
                brief.contains("Items whose signatures changed:") && brief.contains("api"),
                "expected shape wake details in z.rs brief:\n{brief}"
            );
            saw_shape_wake_on_b = true;
            write(&dir, "src/z.rs", &use_after);
            assert_eq!(
                host.done_stating(&id, "updated caller in z", "").unwrap(),
                Taken::default()
            );
            continue;
        }
        let (rows, _) = answer(layer, &brief, &dir, &|_| None);
        assert_eq!(
            host.done_stating(&id, "done", &rows).unwrap(),
            Taken::default()
        );
    }

    assert!(
        saw_other_tile_files,
        "bodies brief must list other writable files in the tile:\n{a_brief}"
    );
    assert!(
        saw_shape_wake_on_b,
        "cross-tile intra-crate caller src/z.rs must wake by shape\na_brief:\n{a_brief}"
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.read("src/z.rs"), use_after);
}

#[test]
fn importing_existing_crate_preserves_manifest_dependencies() {
    let manifest_with_dep = concat!(
        "[package]\n",
        "name = \"items\"\n",
        "version = \"0.1.0\"\n",
        "\n",
        "[dependencies]\n",
        "helper = { path = \"helper\", features = [\"extra\"] }\n",
        "\n",
        "[workspace]\n",
    );
    let repo = Repo::new(
        "adopt-manifest",
        &[
            ("design/items.fair", DESIGN),
            ("Cargo.toml", manifest_with_dep),
            ("src/lib.rs", CODE),
        ],
    );
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    carry(&repo, &backend, &host);
    assert_eq!(repo.read("Cargo.toml"), manifest_with_dep);
}

#[test]
fn run_naming_ties_layer_triggers_a_tie_pass() {
    let backend = FakeBackend::new();
    // The skeleton ties each node it declares, so the pass ties a rule no worker tied to its test.
    let design = format!("{DESIGN}rule r_capped must then `count` ≤ max_items\n");
    let repo = Repo::new("run-ties", &[("design/items.fair", &design)]);
    let host = repo.start(&backend);
    host.poke();
    let code = format!("{CODE}\n#[cfg(test)]\n#[test]\nfn r_capped() {{}}\n");
    carry_with(&repo, &backend, &host, &|path| {
        (path == "src/lib.rs").then(|| code.clone())
    });
    let change = host.run(&["ties".to_owned()], &[], None).unwrap().began();
    carry(&repo, &backend, &host);
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(
        subjects.contains(&format!("Decide a pass's batches in {change}")),
        "{subjects}"
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn a_tie_pass_asks_nothing_of_a_placed_node_with_no_item_and_still_asks_an_untied_one() {
    // `min_items` is placed in `src/lib.rs`, which declares no item for it, and `r_bounded` has its item `fits` and no row.
    let repo = Repo::new(
        "pass-placed",
        &[
            (
                "design/items.fair",
                &format!("{DESIGN}const min_items: int = 1\n"),
            ),
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", CODE),
        ],
    );
    repo.write(TIES_PATH, "min_items\tapp:src/lib.rs\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Place the floor"]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    let asked = std::cell::RefCell::new(Vec::new());
    carry_until(&repo, &backend, &host, &|_| None, &|host| {
        for (id, _) in workers(host, &repo, &backend, "ties") {
            let brief = host.brief(&Caller::worker(&id), calls::Brief {});
            asked.borrow_mut().push(brief.unwrap().as_str());
            let pending = host
                .arc()
                .ties(
                    &Caller::worker(&id),
                    calls::Ties {
                        pending: true,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert!(pending.contains("src/lib.rs Item "), "{pending}");
        }
        !asked.borrow().is_empty()
    });
    let asked = asked.into_inner().join("\n");
    assert!(asked.contains("`r_bounded`"), "{asked}");
    assert!(!asked.contains("min_items"), "{asked}");
}

#[test]
fn the_tie_pass_after_adoption_asks_only_of_the_carried_crate_and_nothing_of_a_ties_only_one() {
    // Each `ties_only` crate holds a node no item answers by name, which a pass over it would ask.
    let ties_only = |root: &str| {
        format!(
            "# fair\nvia deliver.code {{ path = \"../{root}\", ties_only = true }}\npub record widget {{ id: int }}\n"
        )
    };
    let manifest = |root: &str| format!("[package]\nname = \"{root}\"\nversion = \"0.1.0\"\n");
    let mut files = vec![
        (
            "design/app/app.fair".to_owned(),
            DESIGN.replacen('\n', "\nvia deliver.code { path = \"../app\" }\n", 1),
        ),
        ("app/Cargo.toml".to_owned(), manifest("app")),
        ("app/src/lib.rs".to_owned(), CODE.to_owned()),
    ];
    for root in ["t1", "t2", "t3"] {
        files.push((format!("design/{root}/{root}.fair"), ties_only(root)));
        files.push((format!("{root}/Cargo.toml"), manifest(root)));
        files.push((
            format!("{root}/src/lib.rs"),
            "pub struct Gadget {\n    pub id: i64,\n}\n".to_owned(),
        ));
    }
    let refs: Vec<(&str, &str)> = (files.iter())
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let repo = Repo::init("pass-ties-only", "# fair 1.0\n", &refs);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    let asked = std::cell::RefCell::new(BTreeSet::new());
    carry_until(&repo, &backend, &host, &|_| None, &|host| {
        for (id, _) in workers(host, &repo, &backend, "ties") {
            let brief = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
            let brief = brief.as_str();
            let named = brief.split("the crate at `").nth(1);
            let named = named
                .and_then(|rest| rest.split('`').next())
                .unwrap_or_default();
            asked.borrow_mut().insert(named.to_owned());
        }
        false
    });
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(subjects.contains("Adopt existing outputs in"), "{subjects}");
    assert_eq!(asked.into_inner(), BTreeSet::from(["app/".to_owned()]));
}

/// A design commit that moves the cap to `cap` in the carried project, whose bodies worker reports each of `reports`, a place and what it says, as unsatisfiable before its change carries on to its settle.
fn reported_in_a_change(
    (repo, backend, host): (&Repo, &FakeBackend, &TestHost),
    cap: &str,
    reports: &[(&str, &str)],
) {
    repo.write("design/items.fair", &DESIGN.replace("= 100", cap));
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = task_worker(host, change, "bodies");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    for (at, said) in reports {
        let found = Report::Open {
            targets: Vec::new(),
            at: at.parse().unwrap(),
            kind: ReportKind::UNSATISFIABLE,
            text: fair_project::NonBlankWords::try_from(common::sent(said)).unwrap(),
            suggested: fair_base::SentWords::default(),
        };
        host.arc()
            .finding(&Caller::worker(&worker), calls::Finding { report: found })
            .unwrap();
    }
    host.arc().drained();
    carry(repo, backend, host);
}

/// The text cell of the open row at HEAD whose text holds `said`.
fn row_text(repo: &Repo, said: &str) -> String {
    let rows = repo.read(".fair/findings");
    let row = rows.lines().find(|line| line.contains(said));
    let row = row.unwrap_or_else(|| panic!("{rows}"));
    row.split('\t').nth(3).unwrap().to_owned()
}

#[test]
fn a_repeated_report_on_one_place_leaves_the_rows_text_as_it_was() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("repeat-report", &backend);
    let said = "max_items cannot hold with the new cap.";
    let on = (&repo, &backend, &host);
    reported_in_a_change(on, "= 120", &[("max_items", said)]);
    let first = row_text(&repo, said);
    reported_in_a_change(on, "= 140", &[("max_items", said)]);
    assert_eq!(row_text(&repo, said), first);
}

#[test]
fn a_repeated_report_joins_only_the_sentences_its_row_does_not_hold() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("repeat-sentence", &backend);
    let held = "max_items cannot hold with the new cap.";
    let on = (&repo, &backend, &host);
    reported_in_a_change(
        on,
        "= 120",
        &[("max_items", &format!("{held} The list overflows."))],
    );
    reported_in_a_change(
        on,
        "= 140",
        &[("max_items", &format!("{held} The floor moves too."))],
    );
    let text = row_text(&repo, held);
    assert_eq!(text.matches(held).count(), 1, "{text}");
    assert!(text.contains("The list overflows."), "{text}");
    assert!(text.contains("The floor moves too."), "{text}");
}

/// The rows the open `Outdated` decision lists, by the text each says.
fn outdated(host: &TestHost) -> Vec<String> {
    let decisions = host.status(calls::Status {}).slot.decisions;
    let rows = decisions.iter().find_map(|decision| match decision {
        Decision::Outdated { rows } => Some(rows),
        _ => None,
    });
    (rows.into_iter().flatten())
        .map(|row| Plainly(row.text()).to_string())
        .collect()
}

#[test]
fn a_row_reported_on_a_node_reads_as_outdated_after_a_land_changes_its_code_and_one_decision_closes_the_outdated_rows()
 {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("outdated-node", &backend);
    // The reporting change's own land leaves its rows as reported; a later change rewrites the cap's code, and leaves the item's.
    let (cap, item) = ("The cap cannot hold.", "The item cannot hold.");
    let on = (&repo, &backend, &host);
    reported_in_a_change(on, "= 120", &[("max_items", cap), ("item", item)]);
    host.poke();
    host.arc().drained();
    assert_eq!(outdated(&host), Vec::<String>::new());
    reported_in_a_change(on, "= 140", &[]);
    host.poke();
    host.arc().drained();
    assert_eq!(outdated(&host), [cap]);
    let status = host.status(calls::Status {});
    assert!(
        !matches!(status.slot.stands, JobStands::Decides { .. }),
        "{:?}",
        status.slot.stands
    );
    let page = host.rows(0);
    let shown = |rows: &[fair_carry::Row]| -> Vec<String> {
        (rows.iter())
            .map(|row| Plainly(row.text()).to_string())
            .collect()
    };
    assert_eq!(shown(&page.outdated), [cap]);
    assert!(shown(&page.rows).contains(&item.to_owned()), "{page:?}");

    // A person closes the outdated rows together, and the item's row stays open.
    let rows = (status.slot.decisions.iter())
        .find_map(|decision| match decision {
            Decision::Outdated { rows } => Some(rows.iter().map(fair_carry::Row::id).collect()),
            _ => None,
        })
        .unwrap();
    host.decide_engine(Decided::CloseOutdated {
        rows,
        why: fair_base::SentWords::default(),
    })
    .unwrap();
    host.poke();
    host.arc().drained();
    let open = repo.read(".fair/findings");
    assert!(!open.contains(cap), "{open}");
    assert!(open.contains(item), "{open}");
    assert_eq!(outdated(&host), Vec::<String>::new());
}

#[test]
fn a_row_reported_on_a_file_reads_as_outdated_after_a_land_changes_the_file_and_one_on_an_untouched_file_does_not()
 {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("outdated-file", &backend);
    let (code, manifest) = ("The code cannot hold.", "The manifest cannot hold.");
    let on = (&repo, &backend, &host);
    reported_in_a_change(
        on,
        "= 120",
        &[("src/lib.rs", code), ("Cargo.toml", manifest)],
    );
    reported_in_a_change(on, "= 140", &[]);
    host.poke();
    host.arc().drained();
    assert_eq!(outdated(&host), [code]);
}

#[test]
fn a_job_started_fresh_on_a_tip_holding_outdated_rows_shows_them_outdated() {
    let backend = FakeBackend::new();
    let (carried, host, _) = carried("outdated-fresh", &backend);
    let cap = "The cap cannot hold.";
    let on = (&carried, &backend, &host);
    reported_in_a_change(on, "= 120", &[("max_items", cap)]);
    reported_in_a_change(on, "= 140", &[]);
    drop(host);
    let files: Vec<(String, String)> = (carried.git(&["ls-files"]).lines())
        .filter(|path| *path != ROOT_PATH)
        .map(|path| {
            let text = common::text_of(carried.0.join(path)).unwrap();
            (path.to_owned(), text)
        })
        .collect();
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let repo = Repo::init(
        "outdated-fresh-start",
        &common::text_of(carried.0.join(ROOT_PATH)).unwrap(),
        &files,
    );
    let host = repo.start(&backend);
    host.poke();
    carry(&repo, &backend, &host);
    host.poke();
    host.arc().drained();
    assert_eq!(outdated(&host), [cap]);
}

#[test]
fn a_forced_carrys_brief_lists_each_open_row_by_its_whole_id_with_its_text_and_says_what_to_do() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("forced-rows", &backend);
    let said = "max_items cannot hold with the new cap.";
    reported_in_a_change((&repo, &backend, &host), "= 120", &[("max_items", said)]);
    let change = host
        .run(&["bodies".to_owned()], &["src/lib.rs".to_owned()], None)
        .unwrap()
        .began();
    let worker = task_worker(&host, change, "bodies");
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();

    // The row's line holds its whole id, as `finding` closes it by, and what it says.
    let id = format!("^{} reported:unsatisfiable", repo.id("max_items"));
    let line = (brief.lines())
        .find(|line| line.contains(&id))
        .unwrap_or_else(|| panic!("the brief names no row by {id}:\n{brief}"));
    assert!(line.contains(said), "{line}");
    assert!(
        brief.contains("Where a row is right, change this task's output so it no longer holds"),
        "{brief}"
    );
    assert!(brief.contains("This task was asked for again"), "{brief}");
}

#[test]
fn a_listed_row_its_worker_cannot_close_is_listed_apart_from_those_it_judges() {
    let backend = FakeBackend::new();
    let (repo, host, _) = carried("forced-kept-row", &backend);
    // A hand edit's row on the bodies' file, which only a person closes.
    let said = "src/lib.rs was edited by hand.";
    repo.write(
        ".fair/findings",
        &format!(
            "# fair-findings 1\nsrc/lib.rs\thand-edit\tconcrete edit needed\t{said}\t\t⟦crate fair_carry⟧\n"
        ),
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Note a hand edit"]);
    host.poke();
    carry(&repo, &backend, &host);
    let change = host
        .run(&["bodies".to_owned()], &["src/lib.rs".to_owned()], None)
        .unwrap()
        .began();
    let worker = task_worker(&host, change, "bodies");
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();

    let kept = "Open rows on this task's work that a recheck or a person closes";
    let (_, after) = brief
        .split_once(kept)
        .unwrap_or_else(|| panic!("the brief lists no row its worker cannot close:\n{brief}"));
    assert!(
        after.contains("- row `src/lib.rs hand-edit`: src/lib.rs was edited by hand."),
        "{brief}"
    );
    assert!(!brief.contains("that you judge"), "{brief}");
}

#[test]
#[ignore = "ML-6446: the run sometimes begins no change"]
fn run_with_path_targets_module_map_when_crate_has_no_src_yet() {
    let backend = FakeBackend::new();
    let repo = Repo::new(
        "scope-empty-src",
        &[
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/a/a.fair",
                "# fair\nvia deliver.code { path = \"../crates/a\" }\nrecord alpha { x: int }\n",
            ),
            (
                "design/b/b.fair",
                "# fair\nvia deliver.code { path = \"../crates/b\" }\nrecord beta { y: int }\n",
            ),
            (
                "crates/a/Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            (
                "crates/b/Cargo.toml",
                "[package]\nname = \"b\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
        ],
    );
    let host = repo.start(&backend);
    let change = host
        .run(&["module_map".to_owned()], &["crates/a".to_owned()], None)
        .expect(
            "run --path crates/a --layer module_map must target module_map even with no src/ yet",
        )
        .began();
    let layers = task_layers(&host, change);
    assert!(
        layers.iter().any(|layer| layer == "module_map"),
        "expected module_map in planned layers: {layers:?}"
    );
    let worker = task_worker(&host, change, "module_map");
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        brief.contains("alpha"),
        "expected crates/a node in brief:\n{brief}"
    );
    assert!(
        !brief.contains("beta"),
        "must not include crates/b node when scoped to crates/a:\n{brief}"
    );
}

#[test]
#[ignore = "ML-6446: the run sometimes begins no change"]
fn a_forced_module_map_run_over_a_crate_places_every_node_of_it_in_one_task() {
    let root = "# fair 1.0\nvia deliver.code { path = \"../app\" }\n";
    let design = "# fair\nconst max_items: int = 100\nconst min_items: int = 1\n";
    let repo = Repo::init(
        "map-scope",
        root,
        &[("design/items.fair", design), ("app/Cargo.toml", MANIFEST)],
    );
    repo.write(TIES_PATH, "max_items\tapp:src/main.rs\t\tplaces\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Place one node"]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let change = host
        .run(&["module_map".to_owned()], &["app".to_owned()], None)
        .unwrap()
        .began();
    let tasks = tasks_of(&host, change, "module_map");
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    let map = task_worker(&host, change, "module_map");
    let brief = host
        .brief(&Caller::worker(&map), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        brief.contains("`max_items`, placed in `src/main.rs`"),
        "{brief}"
    );
    assert!(brief.contains("`min_items`, placed nowhere yet"), "{brief}");
}

#[test]
fn disagreement_and_self_findings_do_not_wake_code_tasks_and_commit_message_labels_stages() {
    let backend = FakeBackend::new();
    let (repo, host) = built_crates("no-self-wake", &backend);
    repo.write("design/parts.fair", &PARTS.replace("= 10", "= 12"));
    host.poke();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let bodies = tasks_of(&host, running, "bodies");
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let worker = bodies[0].1.clone().unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    // A disagreement finding on another file opens a row without waking its bodies task.
    let disagreement = Report::Open {
        targets: Vec::new(),
        at: "b/src/y.rs".parse().unwrap(),
        kind: ReportKind::DISAGREEMENT,
        text: fair_project::NonBlankWords::try_from(common::sent(
            "design and skeleton disagree on visibility",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(
            &Caller::worker(&worker),
            calls::Finding {
                report: disagreement,
            },
        )
        .unwrap();
    host.arc().drained();
    assert_eq!(
        tasks_of(&host, running, "bodies").len(),
        1,
        "disagreement must not wake another bodies task"
    );

    // A concrete_edit_needed finding on a file in the worker's own tile must not self-wake it.
    let self_finding = Report::Open {
        targets: Vec::new(),
        at: "a/src/x.rs".parse().unwrap(),
        kind: ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(common::sent("self note on own file")).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(
            &Caller::worker(&worker),
            calls::Finding {
                report: self_finding,
            },
        )
        .unwrap();
    host.arc().drained();
    assert_eq!(
        tasks_of(&host, running, "bodies").len(),
        1,
        "finding on own tile must not wake a duplicate task on the same tile"
    );

    assert_eq!(
        done_shown(
            (&host, &repo, &backend),
            &worker,
            "updated a/src/x.rs bodies"
        )
        .unwrap(),
        Taken::default()
    );
    carry(&repo, &backend, &host);
    let message = repo.git(&["log", "-1", "--format=%B"]);
    assert!(
        message.contains("/bodies (carry): updated a/src/x.rs bodies"),
        "commit message must label task summary with stage and direction:\n{message}"
    );
}

/// Has the bodies worker `worker` change the code of each changed node its brief lists, by [`show_changed`], and submit with `summary`: what the submit gave.
fn done_shown(
    (host, repo, backend): (&TestHost, &Repo, &FakeBackend),
    worker: &SessionId,
    summary: &str,
) -> Result<Taken, fair_protocol::Error> {
    let brief = host
        .brief(&Caller::worker(worker), calls::Brief {})
        .unwrap()
        .as_str();
    let (rows, _) = show_changed(&brief, &worker_dir(backend, repo, worker));
    host.done_stating(worker, summary, &rows)
}

fn worker_dir(backend: &FakeBackend, repo: &Repo, session: &SessionId) -> std::path::PathBuf {
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(i, _, _)| i == session)
        .unwrap();
    backend.worktree(&repo.0, launch.name())
}

/// The worker on a task of `change` whose stage is `layer`: the one that writes the crate root `src/lib.rs` where one does, since the crate root is what these tests drive and the manifest's own task runs beside it, else the first seated.
fn first_worker(host: &TestHost, change: impl Spelled, layer: &str) -> SessionId {
    let seated: Vec<SessionId> = (tasks_of(host, change, layer).into_iter())
        .filter_map(|(_, worker)| worker)
        .collect();
    (seated.iter())
        .find(|id| {
            (host.brief(&Caller::worker(id), calls::Brief {}))
                .is_ok_and(|brief| writes_lib(&brief.as_str()))
        })
        .or_else(|| seated.first())
        .cloned()
        .unwrap()
}

#[test]
fn bodies_at_land_keeps_outputs_fresh_when_a_later_task_adds_carries_rows() {
    let backend = FakeBackend::new();
    let repo = Repo::new(
        "bodies-at-land-fresh",
        &[
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/a/a.fair",
                "# fair\nvia deliver.code { path = \"../crates/a\" }\npub record Alpha { x: int }\n",
            ),
            (
                "crates/a/Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            ("crates/a/tests/t.rs", "#[test]\nfn ok() {}\n"),
        ],
    );
    let host = repo.start(&backend);
    let change = host
        .run(&["module_map".to_owned()], &["crates/a".to_owned()], None)
        .unwrap()
        .began();

    let map = first_worker(&host, change, "module_map");
    host.brief(&Caller::worker(&map), calls::Brief {}).unwrap();
    host.done_stating(&map, "placed Alpha", "Alpha\tsrc/lib.rs\n")
        .unwrap();

    let skel = first_worker(&host, change, "skeleton");
    let skel_brief = host.brief(&Caller::worker(&skel), calls::Brief {}).unwrap();
    let skel_path = skel_brief
        .as_str()
        .lines()
        .find_map(|l| l.split('`').nth(1).filter(|p| p.ends_with("/src/lib.rs")))
        .unwrap()
        .to_owned();
    let code = "pub struct Alpha { pub x: i64 }\n";
    write(&worker_dir(&backend, &repo, &skel), &skel_path, code);
    host.done_stating(
        &skel,
        "wrote skeleton",
        "Alpha\tsrc/lib.rs\tAlpha\tcarries\n",
    )
    .unwrap();
    answer_others(&host, &repo, &backend, "skeleton", &skel);

    let worker_lib = first_worker(&host, change, "bodies");
    host.brief(&Caller::worker(&worker_lib), calls::Brief {})
        .unwrap();
    answer_others(&host, &repo, &backend, "bodies", &worker_lib);
    let wake_tests = Report::Open {
        targets: Vec::new(),
        at: "crates/a/tests/t.rs".parse().unwrap(),
        kind: ReportKind::UNSATISFIABLE,
        text: fair_project::NonBlankWords::try_from(common::sent("tie Alpha carries row")).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(
            &Caller::worker(&worker_lib),
            calls::Finding { report: wake_tests },
        )
        .unwrap();
    host.arc().drained();
    write(
        &worker_dir(&backend, &repo, &worker_lib),
        "crates/a/src/lib.rs",
        code,
    );
    host.done(&worker_lib, "wrote lib.rs").unwrap();

    // The finding woke the test file's bodies task, which the freed seat may take.
    let (worker_tests, _) = worker(&host, &repo, &backend, "bodies").unwrap();
    host.brief(&Caller::worker(&worker_tests), calls::Brief {})
        .unwrap();
    host.done_stating(
        &worker_tests,
        "stated carries row",
        "Alpha\tsrc/lib.rs\tAlpha\tcarries\n",
    )
    .unwrap();
    carry(&repo, &backend, &host);

    let status = host.status(calls::Status {});
    assert_eq!(status.slot.change, None);
    assert!(
        status.slot.stale.is_empty(),
        "stale after land: {:?}",
        status.slot.stale
    );
}

#[test]
fn a_carries_row_on_a_node_another_package_carries_refuses_the_result() {
    let backend = FakeBackend::new();
    let repo = Repo::new(
        "carries-duplicate",
        &[
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/shared/shared.fair",
                "# fair\nvia deliver.code { path = \"../crates/shared\" }\npub enum shade = red | blue\n",
            ),
            (
                "crates/shared/Cargo.toml",
                "[package]\nname = \"shared\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            ("crates/shared/tests/t.rs", "#[test]\nfn ok() {}\n"),
        ],
    );
    let host = repo.start(&backend);
    let shared_code = "pub enum Shade {\n    Red,\n    Blue,\n}\n";
    let (_, carried) = drive_crate(
        &host,
        &repo,
        &backend,
        "crates/shared",
        shared_code,
        "shade\tsrc/lib.rs\tShade\tcarries\n",
    );
    carried.unwrap();
    carry(&repo, &backend, &host);

    let consumer_code = "pub struct Swatch {\n    pub name: String,\n}\n";
    commit_edit(
        &repo,
        &[
            (
                "crates/consumer/Cargo.toml",
                "[package]\nname = \"consumer\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            ("crates/consumer/tests/t.rs", "#[test]\nfn ok() {}\n"),
            (
                "design/consumer/consumer.fair",
                "# fair\nvia deliver.code { path = \"../crates/consumer\" }\nuse shared { shade }\nrecord swatch { name: text }\n",
            ),
        ],
    );
    let (bodies, tied) = drive_crate(
        &host,
        &repo,
        &backend,
        "crates/consumer",
        consumer_code,
        "shade\tsrc/lib.rs\tSwatch\tcarries\n",
    );
    let refused = tied.unwrap_err().to_string();
    assert!(refused.contains("Swatch"), "{refused}");
    assert!(
        refused.contains(
            "carries imported node `shared.shade`, which `crates/shared/src/lib.rs` already carries"
        ),
        "{refused}"
    );
    // A refusal keeps the draft until the worker explicitly corrects it.
    host.arc()
        .ties(
            &Caller::worker(&bodies),
            calls::Ties {
                clear: true,
                ..calls::Ties::default()
            },
        )
        .unwrap();
    host.done_stating(&bodies, "tied nothing", "").unwrap();
}

/// Runs the module map, skeleton and bodies of the crate `krate` with `code` as its `src/lib.rs`, and submits its bodies stating `rows`: the bodies worker and the result of that submit.
fn drive_crate(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    krate: &str,
    code: &str,
    rows: &str,
) -> (SessionId, Result<Taken, fair_protocol::Error>) {
    host.run(&["module_map".to_owned()], &[krate.to_owned()], None)
        .unwrap();
    let began = host.status(calls::Status {}).slot.change.unwrap().id;
    for layer in ["module_map", "skeleton"] {
        let worker = first_worker(host, began, layer);
        let brief = host
            .brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        let dir = worker_dir(backend, repo, &worker);
        let (stated, _) = answer(layer, &brief.as_str(), &dir, &|path| {
            path.ends_with("src/lib.rs").then(|| code.to_owned())
        });
        host.done_stating(&worker, "as briefed", &stated).unwrap();
    }
    let bodies = first_worker(host, began, "bodies");
    host.brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap();
    write(
        &worker_dir(backend, repo, &bodies),
        &format!("{krate}/src/lib.rs"),
        code,
    );
    let tied = host.done_stating(&bodies, "tied shade", rows);
    (bodies, tied)
}

#[test]
fn submitted_worker_waiting_on_submit_checks_does_not_stall_idle() {
    let backend = FakeBackend::new();
    let repo = Repo::new(
        "submit-check-idle",
        &[
            (
                "design/project.fair",
                "# fair 1.0\ndeliver.check slow { program = \"sleep\", args = [\"2\"] }\n",
            ),
            (
                "design/a/a.fair",
                "# fair\nvia deliver.code { path = \"../crates/a\" }\npub record Alpha { x: int }\n",
            ),
            (
                "crates/a/Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            ("crates/a/tests/t.rs", "#[test]\nfn ok() {}\n"),
        ],
    );
    let host = repo.start(&backend);
    let change = host
        .run(&["module_map".to_owned()], &["crates/a".to_owned()], None)
        .unwrap()
        .began();

    let map = first_worker(&host, change, "module_map");
    host.brief(&Caller::worker(&map), calls::Brief {}).unwrap();
    host.done_stating(&map, "placed Alpha", "Alpha\tsrc/lib.rs\n")
        .unwrap();

    let skel = first_worker(&host, change, "skeleton");
    let skel_brief = host.brief(&Caller::worker(&skel), calls::Brief {}).unwrap();
    let skel_path = skel_brief
        .as_str()
        .lines()
        .find_map(|l| l.split('`').nth(1).filter(|p| p.ends_with("/src/lib.rs")))
        .unwrap()
        .to_owned();
    let code = "pub struct Alpha { pub x: i64 }\n";
    write(&worker_dir(&backend, &repo, &skel), &skel_path, code);
    host.done_stating(
        &skel,
        "wrote skeleton",
        "Alpha\tsrc/lib.rs\tAlpha\tcarries\n",
    )
    .unwrap();

    let bodies = first_worker(&host, change, "bodies");
    host.brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap();
    write(
        &worker_dir(&backend, &repo, &bodies),
        "crates/a/src/lib.rs",
        code,
    );
    common::stage_ties(
        &*host.arc(),
        &bodies,
        &common::stated_rows("Alpha\tsrc/lib.rs\tAlpha\tcarries\n"),
    )
    .unwrap();
    // Submit directly without draining so the slow submit-time check is still in flight.
    host.arc()
        .submit(
            &Caller::worker(&bodies),
            calls::Submit {
                summary: common::sent("wrote Alpha"),
                departures: fair_project::Departures::default(),
            },
        )
        .unwrap();

    // Observing the already-submitted worker as idle while submit-time checks run must not raise a stall.
    backend.set_state(&bodies, SessionState::Idle);
    host.arc().observe_workers().unwrap();
    host.arc().observe_workers().unwrap();
    host.arc().observe_workers().unwrap();
    let stalled: Vec<_> = host
        .events(calls::Events { since: None })
        .into_iter()
        .filter(|e| matches!(e.fact(), fair_protocol::events::Fact::Stalled { .. }))
        .collect();
    assert!(
        stalled.is_empty(),
        "submitted worker waiting on submit-time checks must not stall: {stalled:?}"
    );

    // Wait for the slow check, the manifest's and the comments' tasks, and the land to complete cleanly.
    carry(&repo, &backend, &host);
    host.arc().drained();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

/// A job of one crate, which declares the check `held` that runs `script`, on one check slot, carried until the crate root's bodies task is its only open task; with that task's worker, briefed. Each checkout holds the ignored file `own.txt`, which a check's slot copies in from the checkout it runs on.
fn one_open_bodies_task(backend: &FakeBackend, script: &Path) -> (Repo, TestHost, SessionId) {
    let crate_design = format!(
        "# fair\nvia deliver.code {{ path = \"../crates/a\" }}\npub record Alpha {{ x: int }}\ndeliver.check held {{ program = \"sh\", args = [\"{}\"] }}\n",
        script.display()
    );
    let repo = Repo::new(
        "stopped-submit",
        &[
            ("design/project.fair", "# fair 1.0\n"),
            ("design/a/a.fair", &crate_design),
            (
                "crates/a/Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            ("crates/a/tests/t.rs", "#[test]\nfn ok() {}\n"),
            (".fairbanks/local.toml", "check_concurrency = 1\n"),
            (".gitignore", "own.txt\n"),
            (".worktreeinclude", "own.txt\n"),
        ],
    );
    common::write(repo.0.join("own.txt"), "job\n");
    let host = repo.start(backend);
    let change = host
        .run(&["module_map".to_owned()], &["crates/a".to_owned()], None)
        .unwrap()
        .began();

    let map = first_worker(&host, change, "module_map");
    host.brief(&Caller::worker(&map), calls::Brief {}).unwrap();
    host.done_stating(&map, "placed Alpha", "Alpha\tsrc/lib.rs\n")
        .unwrap();
    let skel = first_worker(&host, change, "skeleton");
    let skel_brief = host.brief(&Caller::worker(&skel), calls::Brief {}).unwrap();
    let skel_path = (skel_brief.as_str().lines())
        .find_map(|l| l.split('`').nth(1).filter(|p| p.ends_with("/src/lib.rs")))
        .unwrap()
        .to_owned();
    write(&worker_dir(backend, &repo, &skel), &skel_path, ALPHA);
    host.done_stating(
        &skel,
        "wrote skeleton",
        "Alpha\tsrc/lib.rs\tAlpha\tcarries\n",
    )
    .unwrap();

    // Every other task of the crate goes first, so the crate root's checks run on its own submit and are deferred to none.
    answer_others(&host, &repo, backend, "skeleton", &skel);
    let bodies = first_worker(&host, change, "bodies");
    answer_others(&host, &repo, backend, "bodies", &bodies);
    host.arc().drained();
    host.brief(&Caller::worker(&bodies), calls::Brief {})
        .unwrap();
    (repo, host, bodies)
}

/// The crate root of [`one_open_bodies_task`]'s crate.
const ALPHA: &str = "pub struct Alpha { pub x: i64 }\n";

#[test]
fn a_worker_stopped_while_its_submits_checks_wait_for_a_slot_keeps_its_worktree_until_they_run() {
    let backend = FakeBackend::new();
    // The check runs a script outside the checkout, so the test can make one run of it hold the only slot.
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("fair-stopped-submit-{}", std::process::id()));
    let _ = Disk::remove_dir(&scratch);
    Disk::make_dir(&scratch).unwrap();
    let script = scratch.join("held.sh");
    common::write(&script, "exit 0\n");
    let (repo, host, bodies) = one_open_bodies_task(&backend, &script);
    let task = (host.status(calls::Status {}).crew.into_iter())
        .find_map(|member| (member.session == bodies).then_some(member.task)?)
        .unwrap();
    let dir = worker_dir(&backend, &repo, &bodies);
    write(&dir, "crates/a/src/lib.rs", ALPHA);
    common::write(dir.join("own.txt"), "worker\n");
    common::stage_ties(
        &*host.arc(),
        &bodies,
        &common::stated_rows("Alpha\tsrc/lib.rs\tAlpha\tcarries\n"),
    )
    .unwrap();

    // One run of the check takes the only slot, and holds it until the worker's worktree is gone or five seconds pass; the submit's run passes only on the worker's own file.
    let (hold, started, judge) = (
        scratch.join("hold"),
        scratch.join("started"),
        scratch.join("judge"),
    );
    common::write(&hold, "");
    let mut fifo = std::process::Command::new("mkfifo");
    fifo.arg(&started);
    assert!(common::ran(fifo).succeeded());
    common::write(
        &script,
        &format!(
            "if [ -e {hold} ]; then\n  rm {hold}\n  echo > {started}\n  i=0\n  while [ -d {dir} ] && [ $i -lt 100 ]; do sleep 0.05; i=$((i+1)); done\nelif [ -e {judge} ]; then\n  grep -q worker own.txt\nfi\n",
            hold = hold.display(),
            started = started.display(),
            judge = judge.display(),
            dir = dir.display()
        ),
    );
    let holding = {
        let host = host.arc();
        std::thread::spawn(move || host.check(&Caller::default(), check_call("a.held")))
    };
    let mut heard = std::process::Command::new("cat");
    heard.arg(&started);
    assert!(common::ran(heard).succeeded());

    // The submit's checks wait for the slot while the host finds the worker stopped and retires it.
    common::write(&judge, "");
    host.arc()
        .submit(
            &Caller::worker(&bodies),
            calls::Submit {
                summary: common::sent("wrote Alpha"),
                departures: fair_project::Departures::default(),
            },
        )
        .unwrap();
    backend.set_state(&bodies, SessionState::Stopped);
    let observing = {
        let host = host.arc();
        std::thread::spawn(move || host.observe_workers())
    };
    holding.join().unwrap().unwrap();
    observing.join().unwrap().unwrap();
    host.arc().drained();
    Disk::remove_file(&judge).unwrap();

    // The checks ran on the worker's worktree, which went once they had, and the result was accepted.
    let facts: Vec<Fact> = (host.events(calls::Events { since: None }).iter())
        .map(|event| event.fact().clone())
        .collect();
    assert!(
        facts.contains(&Fact::Engine(Said::Accepted(task))),
        "{facts:?}"
    );
    assert!(
        !facts
            .iter()
            .any(|fact| matches!(fact, Fact::Engine(Said::Stuck { .. }))),
        "{facts:?}"
    );
    assert!(!Disk::exists(&dir), "{}", dir.display());
    assert!(backend.removed().contains(&bodies));
    let _ = Disk::remove_dir(&scratch);
}

/// [`built_crates`] as a tooled job: its design is local files on the job branch, and the shared line holds the code alone.
fn tooled_crates(name: &str, backend: &FakeBackend) -> (Repo, TestHost) {
    let repo = two_crates_under(name, BUILDS, &[("builds.sh", BUILDS_SH)]);
    let kept = held_in(&repo.0.join("design"));
    repo.git(&["rm", "--quiet", "-r", "design"]);
    repo.git(&["commit", "--quiet", "-m", "No design"]);
    repo.git(&["switch", "--quiet", "-c", "job"]);
    for (path, text) in kept {
        Disk::make_dir(path.parent().unwrap()).unwrap();
        common::write(&path, &text);
    }
    common::write(repo.0.join(SETTINGS), "mode = \"tooled\"\n");
    let host = repo.start(backend);
    carry(&repo, backend, &host);
    repo.write("design/parts.fair", &PARTS.replace("= 10", "= 11"));
    host.poke();
    carry(&repo, backend, &host);
    (repo, host)
}

#[test]
fn a_tooled_jobs_running_change_with_an_accepted_result_has_its_range_reviewed() {
    let backend = FakeBackend::new();
    let (repo, host) = tooled_crates("tooledrange", &backend);
    repo.write("design/parts.fair", &PARTS.replace("= 10", "= 12"));
    host.poke();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let worker = tasks_of(&host, running, "bodies")[0].1.clone().unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    // A finding on another file wakes a second task, so the change still runs once this result is accepted.
    let found = Report::Open {
        targets: Vec::new(),
        at: "b/src/y.rs".parse().unwrap(),
        kind: ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(common::sent("y.rs must check the new cap."))
            .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report: found })
        .unwrap();
    host.arc().drained();
    let (_, launch, _) = (backend.launched().into_iter())
        .find(|(id, _, _)| *id == worker)
        .unwrap();
    let dir = backend.worktree(&repo.0, launch.name());
    let x = common::text_of(dir.join("a/src/x.rs")).unwrap();
    write(&dir, "a/src/x.rs", &format!("{x}\n// accepted\n"));
    // The settled job launched no reviewer, and the result is accepted on its checks.
    assert_eq!(backend.reviewers().len(), 0);
    assert_eq!(
        done_shown((&host, &repo, &backend), &worker, "as briefed").unwrap(),
        Taken::default()
    );
    let before = backend.reviewers().len();
    assert!(host.status(calls::Status {}).slot.change.is_some());

    // The accepted commit is built on the change's parent view, which the review forks and reads from.
    let asked = host.arc().review(calls::Review {
        of: ReviewOf::Reviewer(ReviewRange::Next),
    });
    let reviewers = backend.reviewers();
    assert_eq!(reviewers.len(), before + 1, "{asked:?}");
    let (_, _, workdir) = &reviewers[before];
    assert!(
        common::text_of(workdir.start().join("a/src/x.rs"))
            .unwrap()
            .contains("// accepted")
    );
}

struct MultiDeliverableFixture {
    repo: Repo,
    alpha: String,
    beta: String,
    gamma: String,
    alpha_rs: String,
    beta_rs: String,
    gamma_rs: String,
    run_sh: String,
    guide_md: String,
}

fn multi_deliverable_fixture() -> MultiDeliverableFixture {
    let root = "\
# fair 1.0
deliver.verify spec { path = \"../verify\", reach = internals, covers = { alpha, beta, gamma }, adapters = { \"run.sh\" }, accepted_tests = false }
deliver.page guide { path = \"../docs/guide.md\", reach = internals, polish = false, about = \"Guide for alpha, beta, and gamma.\", covers = { alpha, beta, gamma } }
";
    let alpha = "\
# fair
via deliver.code { path = \"../alpha\" }
pub enum AlphaMode = low | high
pub fn alpha_cap(m: AlphaMode) → int
  | AlphaMode.low → 10
  | AlphaMode.high → 20
";
    let beta = "\
# fair
via deliver.code { path = \"../beta\" }
pub enum BetaMode = low | high
pub fn beta_cap(m: BetaMode) → int
  | BetaMode.low → 30
  | BetaMode.high → 40
";
    let gamma = "\
# fair
via deliver.code { path = \"../gamma\" }
use alpha
pub fn gamma_cap(m: alpha.AlphaMode) → int = alpha.alpha_cap(m) + 1
";
    let alpha_rs = "pub enum AlphaMode { Low, High }\npub fn alpha_cap(m: AlphaMode) -> i64 { match m { AlphaMode::Low => 10, AlphaMode::High => 20 } }\n";
    let beta_rs = "pub enum BetaMode { Low, High }\npub fn beta_cap(m: BetaMode) -> i64 { match m { BetaMode::Low => 30, BetaMode::High => 40 } }\n";
    let gamma_rs = "pub fn gamma_cap(v: i64) -> i64 { v + 1 }\n";
    let manifest = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
    let run_sh = "#!/bin/sh\nout=\"$1\"\nprintf '# fair-vector-results 1\\n' > \"$out\"\nif [ -f verify/vectors.jsonl ]; then\n  sed -e '/^#/d' -e 's/\"expected\":/\"actual\":/' verify/vectors.jsonl >> \"$out\"\nfi\n";
    let guide_md = "# Guide\n\nGuide for alpha, beta, and gamma.\n\n## Alpha\n\nAlpha caps are 10 and 20.\n\n## Beta\n\nBeta caps are 30 and 40.\n\n## Gamma\n\nGamma adds one to alpha.\n";
    let files = [
        ("design/alpha/alpha.fair", alpha),
        ("design/beta/beta.fair", beta),
        ("design/gamma/gamma.fair", gamma),
        ("alpha/Cargo.toml", &manifest("alpha")),
        ("alpha/src/lib.rs", alpha_rs),
        ("beta/Cargo.toml", &manifest("beta")),
        ("beta/src/lib.rs", beta_rs),
        ("gamma/Cargo.toml", &manifest("gamma")),
        ("gamma/src/lib.rs", gamma_rs),
        ("verify/run.sh", run_sh),
        ("docs/guide.md", guide_md),
    ];
    let repo = Repo::init("multideliv", root, &files);
    let rows = "\
AlphaMode\talpha:src/lib.rs\t\tplaces\tworker\t\ttype\n\
alpha_cap\talpha:src/lib.rs\t\tplaces\tworker\t\tfn\n\
AlphaMode\talpha:src/lib.rs\tAlphaMode\tcarries\tworker\t\ttype\n\
alpha_cap\talpha:src/lib.rs\talpha_cap\tcarries\tworker\t\tfn\n\
BetaMode\tbeta:src/lib.rs\t\tplaces\tworker\t\ttype\n\
beta_cap\tbeta:src/lib.rs\t\tplaces\tworker\t\tfn\n\
BetaMode\tbeta:src/lib.rs\tBetaMode\tcarries\tworker\t\ttype\n\
beta_cap\tbeta:src/lib.rs\tbeta_cap\tcarries\tworker\t\tfn\n\
gamma_cap\tgamma:src/lib.rs\t\tplaces\tworker\t\tfn\n\
gamma_cap\tgamma:src/lib.rs\tgamma_cap\tcarries\tworker\t\tfn\n";
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&["update-index", "--chmod=+x", "verify/run.sh"]);
    repo.git(&["commit", "--quiet", "-m", "Place nodes"]);
    MultiDeliverableFixture {
        repo,
        alpha: alpha.to_owned(),
        beta: beta.to_owned(),
        gamma: gamma.to_owned(),
        alpha_rs: alpha_rs.to_owned(),
        beta_rs: beta_rs.to_owned(),
        gamma_rs: gamma_rs.to_owned(),
        run_sh: run_sh.to_owned(),
        guide_md: guide_md.to_owned(),
    }
}

fn active_multi_bodies(host: &TestHost, change: ChangeId) -> Vec<(String, SessionId)> {
    let (shown, seated) = host.change_shown(&change.spelled()).unwrap();
    shown
        .tasks
        .iter()
        .filter(|t| {
            common::layer_of(&t.stage) == "bodies" && matches!(t.state, TaskState::Working { .. })
        })
        .filter_map(|t| {
            let worker = seated
                .iter()
                .find(|(task_id, _)| *task_id == t.id)
                .map(|(_, s)| s.clone())?;
            let brief = host
                .brief(&Caller::worker(&worker), calls::Brief {})
                .unwrap()
                .as_str();
            let tag = if brief.contains("- `alpha/src/lib.rs`") {
                "alpha"
            } else if brief.contains("- `beta/src/lib.rs`") {
                "beta"
            } else if brief.contains("- `gamma/src/lib.rs`") {
                "gamma"
            } else {
                "unknown"
            };
            Some((tag.to_owned(), worker))
        })
        .collect()
}

fn finish_multi_body(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    worker: &SessionId,
    path: &str,
    text: &str,
    summary: &str,
) {
    write(&worker_dir(backend, repo, worker), path, text);
    assert_eq!(
        done_shown((host, repo, backend), worker, summary).unwrap(),
        Taken::default()
    );
}

impl MultiDeliverableFixture {
    fn start(&self, backend: &FakeBackend) -> TestHost {
        let host = self.repo.start(backend);
        let initial = |path: &str| match path {
            "docs/guide.md" => Some(self.guide_md.clone()),
            "verify/run.sh" => Some(self.run_sh.clone()),
            _ => None,
        };
        host.poke();
        carry_with(&self.repo, backend, &host, &initial);
        host.poke();
        carry_with(&self.repo, backend, &host, &initial);
        assert_eq!(host.status(calls::Status {}).slot.change, None);
        host
    }
}

fn assert_downstream_waiting(host: &TestHost, change: ChangeId) {
    assert!(
        tasks_of(host, change, "adapters")
            .iter()
            .all(|(_, w)| w.is_none()),
        "adapters must wait on code bodies"
    );
    assert!(
        tasks_of(host, change, "document")
            .iter()
            .all(|(_, w)| w.is_none()),
        "document must wait on code bodies"
    );
}

#[test]
fn multi_deliverable_ordering_runs_oracle_before_bodies_parallel_crates_and_docs_adapters_after() {
    let f = multi_deliverable_fixture();
    let backend = FakeBackend::new();
    let host = f.start(&backend);

    // Edit alpha, beta, and gamma together so oracle, all three code crates, adapters, and docs wake in one change.
    f.repo
        .write("design/alpha/alpha.fair", &f.alpha.replace("→ 10", "→ 11"));
    f.repo
        .write("design/beta/beta.fair", &f.beta.replace("→ 30", "→ 31"));
    f.repo
        .write("design/gamma/gamma.fair", &f.gamma.replace("+ 1", "+ 2"));
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;

    // 1. Oracle accepts deterministically before any bodies worker is seated.
    let (shown, _) = host.change_shown(&change.spelled()).unwrap();
    let oracle_tasks: Vec<_> = shown
        .tasks
        .iter()
        .filter(|t| common::layer_of(&t.stage) == "oracle")
        .collect();
    assert!(!oracle_tasks.is_empty(), "expected oracle tasks: {shown:?}");
    assert!(oracle_tasks.iter().all(|t| t.state == TaskState::Accepted));

    // 2. alpha and beta bodies run in parallel; gamma, adapters, and document wait.
    let wave1 = active_multi_bodies(&host, change);
    let w1: Vec<&str> = wave1.iter().map(|(n, _)| n.as_str()).collect();
    assert!(
        w1.contains(&"alpha") && w1.contains(&"beta") && !w1.contains(&"gamma"),
        "{w1:?}"
    );
    assert_downstream_waiting(&host, change);

    let alpha_w = wave1.iter().find(|(n, _)| n == "alpha").unwrap().1.clone();
    let vectors =
        common::text_of(worker_dir(&backend, &f.repo, &alpha_w).join("verify/vectors.jsonl"))
            .expect("oracle writes verify/vectors.jsonl before bodies start");
    assert!(vectors.contains("\"expected\":\"11\""), "{vectors}");

    // 3. Finish alpha -> gamma wakes in parallel with beta while adapters and document still wait.
    finish_multi_body(
        &host,
        &f.repo,
        &backend,
        &alpha_w,
        "alpha/src/lib.rs",
        &f.alpha_rs.replace("=> 10", "=> 11"),
        "updated alpha",
    );
    let wave2 = active_multi_bodies(&host, change);
    let w2: Vec<&str> = wave2.iter().map(|(n, _)| n.as_str()).collect();
    assert!(w2.contains(&"gamma") && w2.contains(&"beta"), "{w2:?}");
    assert_downstream_waiting(&host, change);

    // 4. Finish beta and gamma -> adapters and document wake in parallel.
    let beta_w = wave2.iter().find(|(n, _)| n == "beta").unwrap().1.clone();
    let gamma_w = wave2.iter().find(|(n, _)| n == "gamma").unwrap().1.clone();
    finish_multi_body(
        &host,
        &f.repo,
        &backend,
        &beta_w,
        "beta/src/lib.rs",
        &f.beta_rs.replace("=> 30", "=> 31"),
        "updated beta",
    );
    finish_multi_body(
        &host,
        &f.repo,
        &backend,
        &gamma_w,
        "gamma/src/lib.rs",
        &f.gamma_rs.replace("+ 1", "+ 2"),
        "updated gamma",
    );
    let adapters_active = tasks_of(&host, change, "adapters")
        .iter()
        .any(|(_, w)| w.is_some());
    let docs_active = tasks_of(&host, change, "document")
        .iter()
        .any(|(_, w)| w.is_some());
    assert!(
        adapters_active && docs_active,
        "adapters and document should wake in parallel"
    );

    // 5. Finish adapters and document -> change lands cleanly.
    let updated_guide = f
        .guide_md
        .replace("10 and 20", "11 and 20")
        .replace("30 and 40", "31 and 40")
        .replace("adds one", "adds two");
    carry_with(&f.repo, &backend, &host, &|path| match path {
        "docs/guide.md" => Some(updated_guide.clone()),
        "verify/run.sh" => Some(format!("{}# updated\n", f.run_sh)),
        _ => None,
    });
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(
        f.repo
            .read("verify/vectors.jsonl")
            .contains("\"expected\":\"11\"")
    );
    assert!(f.repo.read("alpha/src/lib.rs").contains("=> 11"));
    assert!(f.repo.read("beta/src/lib.rs").contains("=> 31"));
    assert!(f.repo.read("gamma/src/lib.rs").contains("+ 2"));
    assert!(f.repo.read("docs/guide.md").contains("11 and 20"));
}

#[test]
fn transitive_cargo_path_dep_waits_for_upstream_bodies_without_fair_use() {
    let root = "# fair 1.0\n";
    let alpha = "# fair\nvia deliver.code { path = \"../alpha\" }\npub const alpha_cap: int = 10\n";
    let beta = "# fair\nvia deliver.code { path = \"../beta\" }\npub const beta_cap: int = 20\n";
    let gamma = "# fair\nvia deliver.code { path = \"../gamma\" }\npub const gamma_cap: int = 30\n";
    let alpha_toml = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n";
    let beta_toml = "[package]\nname = \"beta\"\nversion = \"0.1.0\"\n[dependencies]\nalpha = { path = \"../alpha\" }\n";
    let gamma_toml = "[package]\nname = \"gamma\"\nversion = \"0.1.0\"\n[dependencies]\nbeta = { path = \"../beta\" }\n";
    let alpha_rs = "pub const ALPHA_CAP: i64 = 10;\n";
    let beta_rs = "pub const BETA_CAP: i64 = 20;\n";
    let gamma_rs = "pub const GAMMA_CAP: i64 = 30;\n";
    let files = [
        ("design/alpha/alpha.fair", alpha),
        ("design/beta/beta.fair", beta),
        ("design/gamma/gamma.fair", gamma),
        ("alpha/Cargo.toml", alpha_toml),
        ("alpha/src/lib.rs", alpha_rs),
        ("beta/Cargo.toml", beta_toml),
        ("beta/src/lib.rs", beta_rs),
        ("gamma/Cargo.toml", gamma_toml),
        ("gamma/src/lib.rs", gamma_rs),
    ];
    let repo = Repo::init("transdep", root, &files);
    let rows = "\
alpha_cap\talpha:src/lib.rs\t\tplaces\tworker\t\tconst\n\
alpha_cap\talpha:src/lib.rs\tALPHA_CAP\tcarries\tworker\t\tconst\n\
beta_cap\tbeta:src/lib.rs\t\tplaces\tworker\t\tconst\n\
beta_cap\tbeta:src/lib.rs\tBETA_CAP\tcarries\tworker\t\tconst\n\
gamma_cap\tgamma:src/lib.rs\t\tplaces\tworker\t\tconst\n\
gamma_cap\tgamma:src/lib.rs\tGAMMA_CAP\tcarries\tworker\t\tconst\n";
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Place nodes"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // Edit alpha and gamma together (leaving beta untouched). Even with zero `.fair` `use`,
    // gamma depends on alpha transitively through beta/Cargo.toml and must wait on alpha/bodies.
    repo.write("design/alpha/alpha.fair", &alpha.replace("= 10", "= 11"));
    repo.write("design/gamma/gamma.fair", &gamma.replace("= 30", "= 31"));
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;

    let wave1 = active_multi_bodies(&host, change);
    let w1: Vec<&str> = wave1.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        w1,
        ["alpha"],
        "gamma must wait on transitive dep alpha: {w1:?}"
    );

    let alpha_w = wave1[0].1.clone();
    finish_multi_body(
        &host,
        &repo,
        &backend,
        &alpha_w,
        "alpha/src/lib.rs",
        &alpha_rs.replace("= 10", "= 11"),
        "updated alpha",
    );

    let wave2 = active_multi_bodies(&host, change);
    let w2: Vec<&str> = wave2.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        w2,
        ["gamma"],
        "gamma should wake after alpha finishes: {w2:?}"
    );

    let gamma_w = wave2[0].1.clone();
    finish_multi_body(
        &host,
        &repo,
        &backend,
        &gamma_w,
        "gamma/src/lib.rs",
        &gamma_rs.replace("= 30", "= 31"),
        "updated gamma",
    );
    finish_comments(&host, &repo, &backend);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(repo.read("alpha/src/lib.rs").contains("= 11"));
    assert!(repo.read("gamma/src/lib.rs").contains("= 31"));
}

#[test]
fn auto_derived_adapter_judges_forward_and_carries_back_on_hand_edit() {
    let root = "# fair 1.0\n\
deliver.verify spec { path = \"../verify\", accepted_tests = false, covers = { alpha } }\n";
    let alpha = "# fair\n\
via deliver.code { path = \"../alpha\" }\n\
pub fn alpha_cap(x: int) → int = x + 10\n";
    let alpha_toml = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n";
    let alpha_rs = "pub fn alpha_cap(x: i64) -> i64 { x + 10 }\n";
    // Executable auto-derived adapter at `verify/adapters/alpha` (no `adapters = { ... }` in project.fair).
    // Reads the delta directly from `alpha/src/lib.rs` so stale code fails `AdaptersLayer::judge`.
    let adapter_sh = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
delta=$(sed -n 's/.*x + \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*alpha_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
    val=$((arg + delta))\n\
    printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\"\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";
    let files = [
        ("design/alpha/alpha.fair", alpha),
        ("alpha/Cargo.toml", alpha_toml),
        ("alpha/src/lib.rs", alpha_rs),
        ("verify/adapters/alpha", adapter_sh),
    ];
    let repo = Repo::init("autoadapt", root, &files);
    let rows = "\
alpha_cap\talpha:src/lib.rs\t\tplaces\tworker\t\tfn\n\
alpha_cap\talpha:src/lib.rs\talpha_cap\tcarries\tworker\t\tfn\n";
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&["update-index", "--chmod=+x", "verify/adapters/alpha"]);
    repo.git(&["commit", "--quiet", "-m", "Place nodes and auto adapter"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    carry_with(&repo, &backend, &host, &|path| match path {
        "verify/adapters/alpha" => Some(adapter_sh.to_owned()),
        _ => None,
    });
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // 1. Forward carry: edit alpha (+10 -> +20); submitting stale code (+10) must be rejected by
    //    auto-derived `verify/adapters/alpha`, and submitting matching code (+20) lands cleanly.
    repo.write("design/alpha/alpha.fair", &alpha.replace("+ 10", "+ 20"));
    host.poke();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let body_w = active_multi_bodies(&host, change)
        .into_iter()
        .find(|(n, _)| n == "alpha")
        .expect("alpha bodies worker")
        .1;

    // Submit changed-but-wrong code (+15): auto-derived adapter catches the vector mismatch and sends back.
    write(
        &worker_dir(&backend, &repo, &body_w),
        "alpha/src/lib.rs",
        "pub fn alpha_cap(x: i64) -> i64 { x + 15 }\n",
    );
    let err = done_shown((&host, &repo, &backend), &body_w, "wrong alpha").unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("verify.vector_mismatch") || msg.contains("vector `alpha.alpha_cap"),
        "expected auto-derived verify/adapters/alpha vector mismatch rejection, got: {msg}"
    );

    // Fix code to +20 -> accepted, then adapters finishes and change lands.
    finish_multi_body(
        &host,
        &repo,
        &backend,
        &body_w,
        "alpha/src/lib.rs",
        "pub fn alpha_cap(x: i64) -> i64 { x + 20 }\n",
        "updated alpha to +20",
    );
    carry_with(&repo, &backend, &host, &|path| match path {
        "verify/adapters/alpha" => Some(format!("{adapter_sh}# synced\n")),
        _ => None,
    });
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(repo.read("alpha/src/lib.rs").contains("+ 20"));

    // 2. Upward carry (`Direction::Back`): hand-editing `verify/adapters/alpha` wakes an adapters
    //    carry-back reading task that feeds back into the design.
    repo.write(
        "verify/adapters/alpha",
        &format!("{adapter_sh}# person edited expected behavior\n"),
    );
    repo.git(&["update-index", "--chmod=+x", "verify/adapters/alpha"]);
    host.poke();
    let back_change = host
        .status(calls::Status {})
        .slot
        .change
        .expect("hand edit to verify/adapters/alpha must wake a carry-back change")
        .id;
    let (shown, _) = host.change_shown(&back_change.spelled()).unwrap();
    assert!(
        shown
            .tasks
            .iter()
            .any(|t| common::layer_of(&t.stage) == "adapters"),
        "expected adapters carry-back task after hand-editing verify/adapters/alpha: {shown:?}"
    );
}

const OLD_CAP_ADAPTER: &str = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
if grep -q 'cap_limit' verify/vectors.jsonl; then\n\
  echo 'vectors left unanswered: [\"alpha.cap_limit#1\"]' >&2\n\
  exit 1\n\
fi\n\
delta=$(sed -n 's/.*x + \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*alpha_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
    val=$((arg + delta))\n\
    printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\"\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";

const NEW_CAP_ADAPTER: &str = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
delta=$(sed -n 's/.*x + \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
cap=$(sed -n 's/.*CAP_LIMIT: i64 = \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    case \"$id\" in\n\
      *cap_limit*) printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$cap\" ;;\n\
      *)\n\
        arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*alpha_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
        val=$((arg + delta))\n\
        printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\" ;;\n\
    esac\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";

fn finish_cap_cascade(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> bool {
    let mut saw_adapters_rejection = false;
    for _ in 0..40 {
        host.arc().drained();
        let status = host.status(calls::Status {});
        let Some(change) = status.slot.change else {
            break;
        };
        if let Some(adapt_w) = tasks_of(host, change.id, "adapters")
            .into_iter()
            .find_map(|(_, w)| w)
        {
            let _ = host
                .brief(&Caller::worker(&adapt_w), calls::Brief {})
                .unwrap();
            let err = host
                .done(&adapt_w, "left stale adapter")
                .expect_err("adapters task must strictly refuse unran/stale adapter");
            assert!(
                err.to_string().contains("vectors left unanswered"),
                "expected stale adapter failure on adapters task, got: {err}"
            );
            saw_adapters_rejection = true;
            let dir = worker_dir(backend, repo, &adapt_w);
            write(&dir, "verify/adapters/alpha", NEW_CAP_ADAPTER);
            Disk::set_mode(&dir.join("verify/adapters/alpha"), 0o755).unwrap();
            host.done(&adapt_w, "updated adapter for cap_limit")
                .expect("updated adapter must pass");
            continue;
        }
        let Some(worker) = status
            .crew
            .into_iter()
            .find(|w| w.task.is_some())
            .map(|w| w.session)
        else {
            break;
        };
        let brief = host
            .brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap()
            .as_str();
        let layer = layer_of(host, &worker).unwrap_or_default();
        let dir = worker_dir(backend, repo, &worker);
        let (mut rows, _) = answer(&layer, &brief, &dir, &|path| {
            path.ends_with("skeleton/src/lib.rs").then(|| {
                "pub const CAP_LIMIT: i64 = 100;\npub fn alpha_cap(x: i64) -> i64 { todo!() }\n"
                    .to_owned()
            })
        });
        if layer == "skeleton" && brief.contains("cap_limit") {
            rows.push_str("alpha.cap_limit\tsrc/lib.rs\tCAP_LIMIT\tcarries\n");
        }
        if layer == "bodies" {
            let (shown, _) = show_changed(&brief, &dir);
            rows.push_str(&shown);
        }
        host.done_stating(&worker, "carried", &rows)
            .expect("upstream task must not deadlock on pending stale adapter");
    }
    saw_adapters_rejection
}

#[test]
fn carry_back_ties_new_node_and_pending_adapter_does_not_deadlock_bodies() {
    let root = "# fair 1.0\n\
deliver.verify spec { path = \"../verify\", accepted_tests = false, covers = { alpha } }\n";
    let alpha = "# fair\n\
via deliver.code { path = \"../alpha\" }\n\
pub fn alpha_cap(x: int) → int = x + 10\n";
    let alpha_toml = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n";
    let alpha_rs = "pub fn alpha_cap(x: i64) -> i64 { x + 10 }\n";
    let files = [
        ("design/alpha/alpha.fair", alpha),
        ("alpha/Cargo.toml", alpha_toml),
        ("alpha/src/lib.rs", alpha_rs),
        ("verify/adapters/alpha", OLD_CAP_ADAPTER),
    ];
    let repo = Repo::init("backtie_deadlock", root, &files);
    let rows = "\
alpha_cap\talpha:src/lib.rs\t\tplaces\tworker\t\tfn\n\
alpha_cap\talpha:src/lib.rs\talpha_cap\tcarries\tworker\t\tfn\n";
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&["update-index", "--chmod=+x", "verify/adapters/alpha"]);
    repo.git(&["commit", "--quiet", "-m", "Place nodes and initial adapter"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    carry_with(&repo, &backend, &host, &|path| match path {
        "verify/adapters/alpha" => Some(OLD_CAP_ADAPTER.to_owned()),
        _ => None,
    });
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // 1. Hand-edit code to add `pub const CAP_LIMIT: i64 = 100`.
    let edited_rs = "pub const CAP_LIMIT: i64 = 100;\npub fn alpha_cap(x: i64) -> i64 { x + 10 }\n";
    repo.write("alpha/src/lib.rs", edited_rs);
    repo.git(&["add", "alpha/src/lib.rs"]);
    repo.git(&["commit", "--quiet", "-m", "Add CAP_LIMIT"]);
    host.poke();
    let back_change = host
        .status(calls::Status {})
        .slot
        .change
        .expect("hand edit wakes carry-back")
        .id;
    let back_w = first_worker(&host, back_change, "bodies");
    let _ = host
        .brief(&Caller::worker(&back_w), calls::Brief {})
        .unwrap();
    let updated_fair = format!("{alpha}pub const cap_limit: int = 100\n");
    write(
        &worker_dir(&backend, &repo, &back_w),
        "design/alpha/alpha.fair",
        &updated_fair,
    );
    host.done_stating(
        &back_w,
        "added cap_limit const and tied CAP_LIMIT",
        "alpha.cap_limit\tsrc/lib.rs\tCAP_LIMIT\tcarries\n",
    )
    .expect("carry-back must accept a carries tie to a node added in the same submit");
    for _ in 0..10 {
        host.arc().drained();
        let status = host.status(calls::Status {});
        if status.slot.change.as_ref().map(|c| c.id) != Some(back_change) {
            break;
        }
        let Some(w) = status
            .crew
            .into_iter()
            .find(|w| w.task.is_some())
            .map(|w| w.session)
        else {
            break;
        };
        let _ = host.brief(&Caller::worker(&w), calls::Brief {}).unwrap();
        host.done(&w, "back sibling unchanged").unwrap();
    }
    host.arc().drained();
    let ties_after_back = repo.read(TIES_PATH);
    assert!(
        ties_after_back.contains("CAP_LIMIT"),
        "expected landed ties.tsv to hold CAP_LIMIT:\n{ties_after_back}"
    );

    // 2. Continue the forward cascade: oracle adds `alpha.cap_limit#1`, OLD_CAP_ADAPTER exits 1 on
    //    it, yet bodies must NOT deadlock while `spec/adapters` is pending; then `spec/adapters`
    //    must reject the stale adapter and land cleanly once updated to `NEW_CAP_ADAPTER`.
    assert!(
        host.continue_blast(),
        "expected Blast decision after back-carry"
    );
    let saw_adapters_rejection = finish_cap_cascade(&repo, &backend, &host);
    host.arc().drained();
    assert!(
        saw_adapters_rejection,
        "expected adapters task to reject stale adapter before update"
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(
        repo.read("verify/vectors.jsonl")
            .contains("alpha.cap_limit"),
        "expected vectors.jsonl to hold alpha.cap_limit:\n{}",
        repo.read("verify/vectors.jsonl")
    );
}

const ALPHA_RUST_HOOK_RS: &str = "\
struct Carried;

impl crate::__fair_oracle::SpecHooks for Carried {
    fn alpha_cap(&self, x: &i128) -> i128 {
        i64::try_from(*x).map_or(0, |x| i128::from(crate::alpha_cap(x)))
    }
}

#[test]
fn oracle_alpha_cap_matches_spec() {
    for x in [-100_i64, -3, 0, 1, 5, 100] {
        let arg = i128::from(x);
        assert_eq!(
            i128::from(crate::alpha_cap(x)),
            crate::__fair_oracle::ops::alpha_cap(&Carried, &arg)
        );
    }
}
crate::__fair_oracle::case_tests!(Carried);
";

fn init_rust_adapter_manifest_repo(root: &str, alpha: &str) -> Repo {
    let alpha_toml = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nfake = []\n";
    let alpha_rs = "pub fn alpha_cap(x: i64) -> i64 { x + 10 }\n";
    let helper = "# fair\n\
via deliver.code { path = \"../helper\" }\n\
pub fn helper_id(x: int) → int = x\n";
    let helper_toml = "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nextra = []\n";
    let helper_rs = "pub fn helper_id(x: i64) -> i64 { x }\n";
    let files = [
        (".cargo/config.toml", "[net]\noffline = true\n"),
        ("design/alpha/alpha.fair", alpha),
        ("alpha/Cargo.toml", alpha_toml),
        ("alpha/src/lib.rs", alpha_rs),
        ("design/helper/helper.fair", helper),
        ("helper/Cargo.toml", helper_toml),
        ("helper/src/lib.rs", helper_rs),
    ];
    let repo = Repo::init("rust_adapt_manifest", root, &files);
    let rows = "\
alpha_cap\talpha:src/lib.rs\t\tplaces\tworker\t\tfn\n\
alpha_cap\talpha:src/lib.rs\talpha_cap\tcarries\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\t\tplaces\tworker\t\tfn\n\
helper_id\thelper:src/lib.rs\thelper_id\tcarries\tworker\t\tfn\n";
    repo.write(TIES_PATH, rows);
    repo.git(&["add", "."]);
    repo.git(&[
        "commit",
        "--quiet",
        "-m",
        "Seed alpha crate and verify deliverable",
    ]);
    repo
}

#[test]
fn host_asks_no_hooks_of_a_rust_crate_a_verify_covers() {
    let root = "# fair 1.0\ndeliver.verify spec { path = \"../verify\", accepted_tests = false, covers = { alpha } }\n";
    let alpha = "# fair\nvia deliver.code { path = \"../alpha\" }\n\
                 pub fn alpha_cap(b: bool) → bool\n\
                 rule changes must then ∀ b ∈ bool · alpha_cap(b) ≠ b\n\
                 rule twice must then ∀ b ∈ bool · alpha_cap(alpha_cap(b)) = b\n";
    let repo = init_rust_adapter_manifest_repo(root, alpha);
    repo.write(
        "alpha/src/lib.rs",
        "pub fn alpha_cap(b: bool) -> bool { !b }\n",
    );
    repo.write("verify/hooks/alpha.rs", ALPHA_RUST_HOOK_RS);
    repo.git(&["add", "."]);
    repo.git(&[
        "commit",
        "--quiet",
        "-m",
        "Leave a hook in the verify folder",
    ]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    let adapters = |host: &TestHost| {
        (host.status(calls::Status {}).crew.iter())
            .filter(|w| w.task.is_some())
            .any(|w| layer_of(host, &w.session).as_deref() == Some("adapters"))
    };
    carry_until(&repo, &backend, &host, &|_| None, &adapters);
    assert!(!adapters(&host), "a Rust crate was asked for hooks");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(
        repo.read("verify/obligations.jsonl")
            .contains("alpha.changes")
    );
    assert!(!repo.read(TIES_PATH).contains("hooks/alpha.rs"));
    assert_eq!(repo.read("verify/hooks/alpha.rs"), ALPHA_RUST_HOOK_RS);
}

#[test]
fn an_explicit_adapter_does_not_claim_a_new_crate_integration_test() {
    let f = multi_deliverable_fixture();
    let backend = FakeBackend::new();
    let host = f.start(&backend);
    let path = "alpha/tests/limits.rs";
    let test = "#[test]\nfn low() { assert_eq!(alpha::alpha_cap(alpha::AlphaMode::Low), 10); }\n";
    commit_edit(&f.repo, &[(path, test)]);
    host.look();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(f.repo.read(path), test);
}

#[test]
fn auto_derived_non_rust_adapter_runs_as_executable_file() {
    use std::sync::Arc;

    use fair_agent::Fake;
    use fair_carry::Target;
    use fair_host::Jobs;
    use fair_os::Scratch;
    use fair_target_code::Code;
    use fair_target_docs::Docs;
    use fair_target_verify::Verify;

    let root = "# fair 1.0\n\
deliver.verify spec { path = \"../verify\", accepted_tests = false, covers = { gamma } }\n";
    let gamma = "# fair\n\
via deliver.code { path = \"../gamma\" }\n\
pub fn gamma_cap(x: int) → int = x + 3\n";
    let gamma_sh = "DELTA=3\n";
    let adapter_sh = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
delta=$(sed -n 's/^DELTA=\\([0-9]*\\)$/\\1/p' gamma/cap.sh | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*gamma_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
    val=$((arg + delta))\n\
    printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\"\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";
    let files = [
        ("design/gamma/gamma.fair", gamma),
        ("gamma/cap.sh", gamma_sh),
        ("verify/adapters/gamma", adapter_sh),
    ];
    let repo = Repo::init("non_rust_adapt", root, &files);
    Disk::set_mode(&repo.0.join("verify/adapters/gamma"), 0o755).unwrap();

    // Generate deterministic hashed `verify/vectors.jsonl` from the design via `oracle`.
    let targets: Vec<Box<dyn Target>> = vec![Box::new(Code), Box::new(Docs), Box::new(Verify)];
    let jobs = Jobs::new(Arc::new(Fake::new()), &targets).expect("build jobs");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    carry_with(&repo, &backend, &host, &|_| None);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    drop(host);

    // Non-Rust deliverable (no Cargo.toml) must not derive verify/adapters/rust/Cargo.toml.
    let scratch = Scratch::new().expect("scratch");
    let written = jobs.write_derived(&repo.0, scratch.path()).expect("derive");
    assert!(
        !written
            .iter()
            .any(|p| p.as_str() == "verify/adapters/rust/Cargo.toml"),
        "non-Rust deliverable must not derive verify/adapters/rust/Cargo.toml: {written:?}"
    );

    // Executable file auto-derived adapter runs and passes when implementation matches (+3).
    let (programs, findings) = jobs
        .run_adapters(&repo.0, None)
        .expect("run non-Rust auto-derived adapter");
    assert_eq!(
        programs
            .iter()
            .map(fair_base::RepoPath::as_str)
            .collect::<Vec<_>>(),
        vec!["verify/adapters/gamma"]
    );
    assert!(
        findings.is_empty(),
        "expected no findings for matching non-Rust adapter: {findings:?}"
    );

    // Wrong implementation (DELTA=5) causes the executable adapter to report vector_mismatch.
    repo.write("gamma/cap.sh", "DELTA=5\n");
    let (_, bad_findings) = jobs
        .run_adapters(&repo.0, None)
        .expect("run non-Rust adapter on wrong impl");
    let shown: Vec<String> = bad_findings.iter().map(ToString::to_string).collect();
    assert!(
        shown
            .iter()
            .any(|m| m.contains("verify.vector_mismatch") || m.contains("gamma.gamma_cap")),
        "expected vector_mismatch from non-Rust auto-derived adapter, got: {shown:?}"
    );
}

const ALPHA_CAP_ADAPTER: &str = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
delta=$(sed -n 's/.*x + \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*alpha_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
    val=$((arg + delta))\n\
    printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\"\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";

fn finish_back_siblings(host: &TestHost, back_change: ChangeId) {
    for _ in 0..10 {
        host.arc().drained();
        let status = host.status(calls::Status {});
        if status.slot.change.as_ref().map(|c| c.id) != Some(back_change) {
            break;
        }
        let Some(w) = (status.crew.into_iter())
            .find(|w| w.task.is_some())
            .map(|w| w.session)
        else {
            break;
        };
        let _ = host.brief(&Caller::worker(&w), calls::Brief {}).unwrap();
        host.done(&w, "back sibling unchanged").unwrap();
    }
    host.arc().drained();
}

#[test]
fn back_carry_judges_against_derived_vectors_before_oracle_runs() {
    let root = "# fair 1.0\ndeliver.verify spec { path = \"../verify\", accepted_tests = false, covers = { alpha } }\n";
    let alpha = "# fair\nvia deliver.code { path = \"../alpha\" }\npub fn alpha_cap(x: int) → int = x + 10\n";
    let files = [
        ("design/alpha/alpha.fair", alpha),
        (
            "alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
        ),
        (
            "alpha/src/lib.rs",
            "pub fn alpha_cap(x: i64) -> i64 { x + 10 }\n",
        ),
        ("verify/adapters/alpha", ALPHA_CAP_ADAPTER),
    ];
    let repo = Repo::init("back_derived_vecs", root, &files);
    repo.write(
        TIES_PATH,
        "alpha_cap\talpha:src/lib.rs\t\tplaces\tworker\t\tfn\n\
         alpha_cap\talpha:src/lib.rs\talpha_cap\tcarries\tworker\t\tfn\n",
    );
    repo.git(&["add", "."]);
    repo.git(&["update-index", "--chmod=+x", "verify/adapters/alpha"]);
    repo.git(&["commit", "--quiet", "-m", "Place nodes and auto adapter"]);

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    carry_with(&repo, &backend, &host, &|path| {
        (path == "verify/adapters/alpha").then(|| ALPHA_CAP_ADAPTER.to_owned())
    });
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let stored_before = repo.read("verify/vectors.jsonl");
    assert!(
        stored_before.contains("\"expr\":\"alpha_cap(0)\",\"expected\":\"10\""),
        "expected initial oracle vector for alpha_cap(0) -> 10:\n{stored_before}"
    );

    // Hand-edit code to refine alpha_cap (+10 -> +20) alongside a tie row; the back carry
    // plans only back tasks, so it is judged before the oracle runs.
    repo.write(
        "alpha/src/lib.rs",
        "pub fn alpha_cap(x: i64) -> i64 { x + 20 }\n#[test]\nfn checks_cap() {}\n",
    );
    let updated_ties = format!(
        "{}{}\t{}:src/lib.rs\tchecks_cap\ttests\n",
        repo.read(TIES_PATH),
        repo.id("alpha_cap"),
        crate_key(&repo.0, "alpha").expect("alpha crate key")
    );
    write(&repo.0, TIES_PATH, &updated_ties);
    repo.git(&["add", "alpha/src/lib.rs", TIES_PATH]);
    repo.git(&["commit", "--quiet", "-m", "Refine alpha_cap to +20"]);
    host.poke();
    let back_change = host
        .status(calls::Status {})
        .slot
        .change
        .expect("hand edit wakes back carry")
        .id;
    let (shown, _) = host.change_shown(&back_change.spelled()).unwrap();
    assert!(
        shown
            .tasks
            .iter()
            .all(|t| common::layer_of(&t.stage) != "oracle"),
        "back carry must not plan an oracle task: {shown:?}"
    );
    let back_w = first_worker(&host, back_change, "bodies");
    let _ = host
        .brief(&Caller::worker(&back_w), calls::Brief {})
        .unwrap();
    let wdir = worker_dir(&backend, &repo, &back_w);

    // Code matching neither old (+10) nor refined (+30) is refused against the derived value (+30).
    write(
        &wdir,
        "design/alpha/alpha.fair",
        &alpha.replace("+ 10", "+ 30"),
    );
    let msg = host
        .done(&back_w, "wrong design +30")
        .expect_err("design matching neither old nor new code must be refused")
        .to_string();
    assert!(
        msg.contains("observed `20`, expected `30`"),
        "expected refusal against derived value 30, got:\n{msg}"
    );

    // Code matching the refined design (+20) is accepted with no person while `verify.stale` holds.
    write(
        &wdir,
        "design/alpha/alpha.fair",
        &alpha.replace("+ 10", "+ 20"),
    );
    let checked = common::worker_check(&host, &back_w, check_call("design"));
    assert!(
        common::excerpt(&checked).contains("verify.stale"),
        "check design must still flag verify.stale before oracle runs:\n{}",
        common::excerpt(&checked)
    );
    host.done(&back_w, "refined alpha_cap to +20")
        .expect("back carry matching refined design must be accepted without oracle");
    finish_back_siblings(&host, back_change);
    assert!(repo.read("design/alpha/alpha.fair").contains("+ 20"));
    assert!(
        repo.read("verify/vectors.jsonl")
            .contains("\"expr\":\"alpha_cap(0)\",\"expected\":\"10\"")
    );
}

/// The nodes one skeleton carry task newly writes at most, an interim number the code target states.
const SKELETON_ROOM: usize = 40;

/// A crate of `modules` modules, `src/m0.rs` on, that its root declares and that hold no code yet, with `per` constants `n<m>_<i>` placed in each and none carried, so the skeleton's one tile holds them all.
fn placed_crate(name: &str, modules: usize, per: usize) -> Repo {
    let (mut design, mut lib, mut rows) = ("# fair\n".to_owned(), String::new(), String::new());
    for m in 0..modules {
        let _ = writeln!(lib, "pub mod m{m};");
        for i in 0..per {
            let _ = writeln!(design, "const n{m}_{i}: int = {i}");
            let _ = writeln!(rows, "n{m}_{i}\tapp:src/m{m}.rs\t\tplaces");
        }
    }
    let files = [
        ("Cargo.toml", MANIFEST),
        ("src/lib.rs", lib.as_str()),
        ("design/items.fair", design.as_str()),
    ];
    let repo = Repo::new(name, &files);
    repo.write(TIES_PATH, &rows);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Place the nodes"]);
    repo
}

/// What a test's worker writes in a [`placed_crate`] whose design holds `nodes`, each named `<letter><m>_<i>`: at a module's path, its copy or its code, a function of each of its nodes; at the root, `lib`; and for the map, a node's module.
fn written<'a>(lib: &'a str, nodes: &'a [String]) -> impl Fn(&str) -> Option<String> + 'a {
    let module_of = |node: &str| node.get(1..)?.split('_').next().map(str::to_owned);
    move |path: &str| {
        if path.ends_with("src/lib.rs") {
            return Some(lib.to_owned());
        }
        if nodes.iter().any(|node| node == path) {
            return Some(format!("src/m{}.rs", module_of(path)?));
        }
        let m = path.rsplit_once("src/m")?.1.strip_suffix(".rs")?;
        let body = if path.contains("/skeleton/") {
            "todo!()"
        } else {
            ""
        };
        let mut text = format!("//! The module m{m}.\n");
        for node in nodes
            .iter()
            .filter(|node| module_of(node).as_deref() == Some(m))
        {
            let _ = write!(text, "\npub fn {node}() {{\n    {body}\n}}\n");
        }
        Some(text)
    }
}

/// The names `<letter><m>_<i>` of `per` nodes of each of `modules` modules.
fn named(letter: char, modules: usize, per: usize) -> Vec<String> {
    (0..modules)
        .flat_map(|m| (0..per).map(move |i| format!("{letter}{m}_{i}")))
        .collect()
}

/// Carries as [`carry_with`] does, giving each task of `layer` that ran, with its tile and the number of nodes `new` holds of that its brief lists.
fn shares_of(
    layer: &str,
    (repo, backend, host): (&Repo, &FakeBackend, &TestHost),
    text: &dyn Fn(&str) -> Option<String>,
    new: &dyn Fn(&str) -> bool,
) -> BTreeMap<TaskId, (String, usize)> {
    let shares = std::cell::RefCell::new(BTreeMap::new());
    carry_until(repo, backend, host, text, &|host| {
        let Some(change) = host.status(calls::Status {}).slot.change else {
            return false;
        };
        let (shown, _) = host.change_shown(&change.id.spelled()).unwrap();
        for held in host.status(calls::Status {}).crew {
            let Some(task) = held.task else { continue };
            let Some(view) = shown.tasks.iter().find(|view| view.id == task) else {
                continue;
            };
            if common::layer_of(&view.stage) != layer {
                continue;
            }
            let brief = host.brief(&Caller::worker(&held.session), calls::Brief {});
            let brief = brief.unwrap().as_str();
            let listed = brief.lines().flat_map(carried_on);
            let nodes = listed.filter(|node| new(node)).count();
            let share = (view.tile.to_string(), nodes);
            shares.borrow_mut().insert(task, share);
        }
        false
    });
    shares.into_inner()
}

/// The skeleton carry tasks of the change in the slot.
fn skeleton_carries(host: &TestHost) -> Vec<TaskId> {
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let (shown, _) = host.change_shown(&change.spelled()).unwrap();
    (shown.tasks.iter())
        .filter(|t| common::layer_of(&t.stage) == "skeleton" && t.direction.to_string() == "carry")
        .map(|t| t.id)
        .collect()
}

#[test]
fn a_tile_with_more_new_nodes_than_the_skeletons_room_plans_a_task_per_room_and_one_node_more_moves_no_tile()
 {
    let backend = FakeBackend::new();
    let repo = placed_crate("over-room", 5, 10);
    let lib = repo.read("src/lib.rs");
    let nodes = named('n', 5, 10);
    let host = repo.start(&backend);
    host.poke();
    let planned = skeleton_carries(&host);
    assert!(planned.len() > 1, "{planned:?}");

    // Each share's result is taken while the later shares' nodes have no row yet, and the next share then runs.
    let at = (&repo, &backend, &host);
    let shares = shares_of("skeleton", at, &written(&lib, &nodes), &|_| true);
    let tiles: BTreeSet<&String> = shares.values().map(|(tile, _)| tile).collect();
    assert!(
        shares.keys().eq(planned.iter()) && tiles.len() == 1,
        "{shares:?}"
    );
    assert!(
        shares.values().all(|(_, n)| *n <= SKELETON_ROOM),
        "{shares:?}"
    );
    let listed: usize = shares.values().map(|(_, n)| n).sum();
    assert_eq!(listed, 50, "{shares:?}");
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // One node more, which the map places in a module of the settled crate, plans one task, and every task it runs keeps the tile.
    let design = format!("{}const n0_10: int = 10\n", repo.read("design/items.fair"));
    commit_edit(&repo, &[("design/items.fair", &design)]);
    host.poke();
    assert_eq!(skeleton_carries(&host).len(), 1);
    let nodes = [nodes, vec!["n0_10".to_owned()]].concat();
    let more = shares_of("skeleton", at, &written(&lib, &nodes), &|_| true);
    let kept = more.values().all(|(tile, _)| tiles.contains(tile));
    assert!(kept, "{more:?} {tiles:?}");
}

#[test]
fn a_tile_within_the_skeletons_room_plans_one_skeleton_task() {
    let backend = FakeBackend::new();
    let repo = placed_crate("within-room", 4, 10);
    let host = repo.start(&backend);
    host.poke();
    let planned = skeleton_carries(&host);
    assert_eq!(planned.len(), 1, "{planned:?}");
}

#[test]
fn nodes_the_module_map_places_past_the_skeletons_room_in_the_same_change_give_skeleton_tasks_within_it()
 {
    let backend = FakeBackend::new();
    let repo = placed_crate("placed-past-room", 5, 1);
    let lib = repo.read("src/lib.rs");
    let host = repo.start(&backend);
    host.poke();
    let at = (&repo, &backend, &host);
    carry_with(&repo, &backend, &host, &written(&lib, &named('n', 5, 1)));

    let mut design = repo.read("design/items.fair");
    let added = named('p', 5, 10);
    for node in &added {
        let _ = writeln!(design, "const {node}: int = 0");
    }
    commit_edit(&repo, &[("design/items.fair", &design)]);
    host.poke();
    let nodes = [named('n', 5, 1), added].concat();
    let shares = shares_of("skeleton", at, &written(&lib, &nodes), &|node| {
        node.starts_with('p')
    });
    assert!(
        shares.len() > 1 && shares.values().all(|(_, n)| *n <= SKELETON_ROOM),
        "{shares:?}"
    );
    let listed: usize = shares.values().map(|(_, n)| n).sum();
    assert_eq!(listed, 50, "{shares:?}");
}

/// The nodes one bodies carry task newly writes at most, an interim number the code target states.
const BODIES_ROOM: usize = 15;

#[test]
fn a_planned_bodies_task_gives_up_a_module_the_map_then_fills_past_its_room() {
    let backend = FakeBackend::new();
    let repo = placed_crate("held-past-room", 5, 1);
    let lib = repo.read("src/lib.rs");
    let host = repo.start(&backend);
    host.poke();
    let at = (&repo, &backend, &host);
    carry_with(&repo, &backend, &host, &written(&lib, &named('n', 5, 1)));

    // Each module's one node changes, so one bodies task holds every module as planned, and the map then places ten new nodes in each.
    let mut design = repo.read("design/items.fair").replace("int = 0", "int = 1");
    let added = named('p', 5, 10);
    for node in &added {
        let _ = writeln!(design, "const {node}: int = 0");
    }
    commit_edit(&repo, &[("design/items.fair", &design)]);
    host.poke();
    let nodes = [named('n', 5, 1), added].concat();
    let new = |node: &str| node.starts_with('p');
    let shares = shares_of("bodies", at, &written(&lib, &nodes), &new);
    assert!(
        shares.values().all(|(_, n)| *n <= BODIES_ROOM),
        "{shares:?}"
    );
    let listed: usize = shares.values().map(|(_, n)| n).sum();
    assert_eq!(listed, 50, "{shares:?}");
}

#[test]
fn skeleton_seeds_compiling_stubs_refuses_broken_skeleton_and_bodies_requires_real_code() {
    let backend = FakeBackend::new();
    let repo = Repo::new(
        "skel-compile",
        &[("Cargo.toml", MANIFEST), ("design/items.fair", DESIGN)],
    );
    let host = repo.start_on(&backend, "", unknown_type("MissingType"));
    host.poke();

    // 1. Place all nodes in `src/lib.rs` via `module_map`.
    let (map_id, map_dir) = worker(&host, &repo, &backend, "module_map").unwrap();
    let map_brief = host
        .brief(&Caller::worker(&map_id), calls::Brief {})
        .unwrap()
        .as_str();
    let (map_rows, _) = answer("module_map", &map_brief, &map_dir, &|_| None);
    assert_eq!(
        host.done_stating(&map_id, "placed", &map_rows).unwrap(),
        Taken::default()
    );

    // 2. Submit an uncompilable skeleton copy (unknown type `MissingType`): `cargo check` must refuse it.
    let (skel_id, skel_dir) = lib_worker(&host, &repo, &backend, "skeleton").unwrap();
    let skel_brief = host
        .brief(&Caller::worker(&skel_id), calls::Brief {})
        .unwrap()
        .as_str();
    let broken_tree = TREE.replace("-> bool", "-> MissingType");
    let (skel_rows, _) = answer("skeleton", &skel_brief, &skel_dir, &|path| {
        path.ends_with("skeleton/src/lib.rs")
            .then(|| broken_tree.clone())
    });
    let err = host
        .done_stating(&skel_id, "broken skeleton", &skel_rows)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("MissingType") || err.contains("E0412"),
        "expected cargo check refusal on broken skeleton, got: {err}"
    );

    // 3. Fix the skeleton copy so it compiles: skeleton accepts and seeds `src/lib.rs` with the stub marker.
    let (skel_rows, _) = answer("skeleton", &skel_brief, &skel_dir, &|path| {
        path.ends_with("skeleton/src/lib.rs")
            .then(|| TREE.to_owned())
    });
    assert_eq!(
        host.done_stating(&skel_id, "compiling skeleton", &skel_rows)
            .unwrap(),
        Taken::default()
    );

    // 4. Bodies starts with `src/lib.rs` already seeded on disk and refuses submission while the stub marker remains.
    let (bodies_id, bodies_dir) = lib_worker(&host, &repo, &backend, "bodies").unwrap();
    host.brief(&Caller::worker(&bodies_id), calls::Brief {})
        .unwrap();
    let seeded = common::text_of(bodies_dir.join("src/lib.rs")).expect("seeded src/lib.rs");
    assert!(
        seeded.starts_with("// fair-skeleton-stub\n"),
        "expected skeleton-seeded stub in bodies worktree, got:\n{seeded}"
    );
    let err = host
        .done_stating(&bodies_id, "left stub marker", CODE_ROWS)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("fair-skeleton-stub"),
        "expected refusal for unreplaced skeleton stub, got: {err}"
    );

    // 5. Replacing the stub with real code without the marker accepts, and the manifest's and the comments' tasks settle the change.
    write(&bodies_dir, "src/lib.rs", CODE);
    assert_eq!(
        host.done_stating(&bodies_id, "real bodies", CODE_ROWS)
            .unwrap(),
        Taken::default()
    );
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn cross_tile_check_failure_wakes_owning_tile_with_failing_diagnostics() {
    // Two-tile crate (`ROOM = 8`) with a root-declared `cargo test` check.
    // Both Tile 1 (`src/a.rs`) and Tile 2 (`src/z.rs`) open in one change:
    // Tile 1 writes compiling code with a failing unit test (passes intermediate `cargo check`),
    // then Tile 2 runs full `crate_test`, blocks on Tile 1's failure, and wakes Tile 1 with the
    // exact failing diagnostics in Tile 1's brief.
    let (repo, _) = two_tile_crate(
        "cross-tile-heal",
        "pub const A_0: i64 = 0;\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_holds() { assert_eq!(super::A_0, 0); }\n}\n",
        "pub const Z_0: i64 = 2;\n",
    );
    let root = format!(
        "{ROOT}deliver.check crate_test {{ program = \"cargo\", args = [\"test\", \"--manifest-path\", \"Cargo.toml\"] }}\n"
    );
    repo.write("design/project.fair", &root);
    repo.git(&["add", "design/project.fair"]);
    repo.git(&["commit", "--quiet", "-m", "Declare crate test check"]);

    let backend = FakeBackend::new();
    let cargo = CannedCargo::ending(|call| {
        (call.is("test") && call.holds("assert_eq!(super::A_0, 999)")).then(|| {
            call.failed("test a::tests::a_holds ... FAILED\n\nthread 'a::tests::a_holds' panicked at src/a.rs:6:9:\nassertion `left == right` failed\n\ntest result: FAILED. 0 passed; 1 failed\n")
        })
    });
    let host = repo.start_on(&backend, "", cargo);
    host.poke();
    carry_with(&repo, &backend, &host, &|_| None);

    let design = repo
        .read("design/items.fair")
        .replace("a_0: int = 0", "a_0: int = 1")
        .replace("z_0: int = 2", "z_0: int = 3");
    repo.write("design/items.fair", &design);
    repo.git(&["add", "design/items.fair"]);
    repo.git(&["commit", "--quiet", "-m", "Edit a_0 and z_0"]);
    host.poke();

    let mut a_worker = None;
    let mut z_worker = None;
    for seat in &host.status(calls::Status {}).crew {
        if seat.task.is_none()
            || !seat
                .tile
                .as_ref()
                .is_some_and(|t| t.to_string().contains("-bodies-"))
        {
            continue;
        }
        let brief = host
            .brief(&Caller::worker(&seat.session), calls::Brief {})
            .unwrap()
            .as_str();
        if brief.contains("`src/a.rs`") {
            a_worker = Some(seat.session.clone());
        } else if brief.contains("`src/z.rs`") {
            z_worker = Some(seat.session.clone());
        }
    }
    let a_id = a_worker.expect("Tile 1 bodies worker");
    let z_id = z_worker.expect("Tile 2 bodies worker");

    write(
        &worker_dir(&backend, &repo, &a_id),
        "src/a.rs",
        "pub const A_0: i64 = 1;\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_holds() { assert_eq!(super::A_0, 999); }\n}\n",
    );
    assert_eq!(
        host.done_stating(&a_id, "updated a with failing test", "")
            .unwrap(),
        Taken::default()
    );

    let mut z_mods = String::new();
    for i in 0..7 {
        let _ = writeln!(z_mods, "pub mod c{i};");
    }
    let z_after = format!("{z_mods}pub const Z_0: i64 = 3;\n");
    write(&worker_dir(&backend, &repo, &z_id), "src/z.rs", &z_after);
    let blocked = host
        .done_stating(&z_id, "updated z", "")
        .unwrap_err()
        .to_string();
    assert!(
        blocked.contains("SetAside") || blocked.contains("src/a.rs") || blocked.contains("a_holds"),
        "expected Tile 2 to block on Tile 1 failure, got: {blocked}"
    );

    let (healer_id, healer_dir) = worker(&host, &repo, &backend, "bodies").unwrap();
    let healer_brief = host
        .brief(&Caller::worker(&healer_id), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        healer_brief.contains("A downstream tile's check failed in files this tile writes")
            && (healer_brief.contains("a_holds") || healer_brief.contains("src/a.rs")),
        "expected failing diagnostics in woken Tile 1 brief:\n{healer_brief}"
    );
    let healed_a = "pub const A_0: i64 = 1;\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_holds() { assert_eq!(super::A_0, 1); }\n}\n";
    write(&healer_dir, "src/a.rs", healed_a);
    let healed = host.done_stating(&healer_id, "fixed a_holds test", "");
    assert_eq!(healed.unwrap(), Taken::default());

    let (resumed_id, resumed_dir) = worker(&host, &repo, &backend, "bodies").unwrap();
    let _ = host
        .brief(&Caller::worker(&resumed_id), calls::Brief {})
        .unwrap();
    write(&resumed_dir, "src/z.rs", &z_after);
    let resumed = host.done_stating(&resumed_id, "updated z after heal", "");
    assert_eq!(resumed.unwrap(), Taken::default());
    finish_comments(&host, &repo, &backend);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn landing_skeleton_stubs_before_bodies_never_marks_bodies_carried() {
    let backend = FakeBackend::new();
    let repo = Repo::new(
        "skel-land-accepted",
        &[("Cargo.toml", MANIFEST), ("design/items.fair", DESIGN)],
    );
    let host = repo.start(&backend);
    host.poke();

    let (map_id, map_dir) = worker(&host, &repo, &backend, "module_map").unwrap();
    let map_brief = host
        .brief(&Caller::worker(&map_id), calls::Brief {})
        .unwrap()
        .as_str();
    let (map_rows, _) = answer("module_map", &map_brief, &map_dir, &|_| None);
    assert_eq!(
        host.done_stating(&map_id, "placed", &map_rows).unwrap(),
        Taken::default()
    );

    let (skel_id, skel_dir) = lib_worker(&host, &repo, &backend, "skeleton").unwrap();
    let skel_brief = host
        .brief(&Caller::worker(&skel_id), calls::Brief {})
        .unwrap()
        .as_str();
    let (skel_rows, _) = answer("skeleton", &skel_brief, &skel_dir, &|path| {
        path.ends_with("skeleton/src/lib.rs")
            .then(|| TREE.to_owned())
    });
    assert_eq!(
        host.done_stating(&skel_id, "compiling skeleton", &skel_rows)
            .unwrap(),
        Taken::default()
    );

    let mut stuck_change = None;
    for _ in 0..10 {
        let Some((cur_id, _)) = lib_worker(&host, &repo, &backend, "bodies") else {
            break;
        };
        let _ = host.brief(&Caller::worker(&cur_id), calls::Brief {});
        let _ = host.done_stating(&cur_id, "left stub marker", CODE_ROWS);
        let st = host.status(calls::Status {});
        if let Some(ch) = st.slot.decisions.iter().find_map(|d| match d {
            fair_carry::Decision::Stuck {
                change,
                lands_accepted: true,
                ..
            } => Some(*change),
            _ => None,
        }) {
            stuck_change = Some(ch);
            break;
        }
    }
    let change = stuck_change.expect("expected bodies task to become Stuck with lands_accepted");

    host.decide_engine(fair_carry::Decided::LandAccepted { change })
        .unwrap();
    let carry_text = repo.read(".fair/carry");
    assert!(
        !carry_text.contains("/bodies\tsrc/lib.rs"),
        "skeleton stub must never mark bodies carried in .fair/carry:\n{carry_text}"
    );
    let seeded = repo.read("src/lib.rs");
    assert!(
        seeded.starts_with("// fair-skeleton-stub\n"),
        "expected skeleton stub on HEAD:\n{seeded}"
    );

    let (next_bodies, next_dir) = lib_worker(&host, &repo, &backend, "bodies").unwrap();
    host.brief(&Caller::worker(&next_bodies), calls::Brief {})
        .unwrap();
    write(&next_dir, "src/lib.rs", CODE);
    assert_eq!(
        host.done_stating(&next_bodies, "real bodies", CODE_ROWS)
            .unwrap(),
        Taken::default()
    );
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

fn init_citation_repo(name: &str, tooled: bool, initial_code: &str) -> Repo {
    let repo = Repo::init(
        name,
        ROOT,
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", initial_code),
            ("design/items.fair", DESIGN),
        ],
    );
    if !tooled {
        return repo;
    }
    let kept = held_in(&repo.0.join("design"));
    repo.git(&["rm", "--quiet", "-r", "design"]);
    repo.git(&["commit", "--quiet", "-m", "No design"]);
    repo.git(&["switch", "--quiet", "-c", "job"]);
    for (path, text) in kept {
        Disk::make_dir(path.parent().unwrap()).unwrap();
        common::write(&path, &text);
    }
    common::write(repo.0.join(SETTINGS), "mode = \"tooled\"\n");
    repo
}

fn check_skeleton_citation_refusal(
    name: &str,
    host: &TestHost,
    id: &SessionId,
    dir: &Path,
    copy_path: &str,
) {
    let bad_tree = format!("/// design/items.fair\n{TREE}\npub const MIN_ITEMS: i64 = 1;\n");
    write(dir, copy_path, &bad_tree);
    let rows = "item_state\tsrc/lib.rs\tItemState\tcarries\n\
                max_items\tsrc/lib.rs\tMAX_ITEMS\tcarries\n\
                item\tsrc/lib.rs\tItem\tcarries\n\
                count\tsrc/lib.rs\tfits\tcarries\n\
                min_items\tsrc/lib.rs\tMIN_ITEMS\tcarries\n";
    let err = host
        .done_stating(id, "bad skeleton", rows)
        .expect_err("skeleton citing design/ must be refused")
        .to_string();
    let exact = format!("`{copy_path}`:1 ");
    assert!(
        err.contains(&exact),
        "{name} skeleton refusal must name {exact:?}: {err}"
    );
    let clean_tree = format!(
        "{}\npub const MIN_ITEMS: i64 = 1;\n",
        TREE.replace("= 100;", "= 50;")
    );
    write(dir, copy_path, &clean_tree);
    host.done_stating(id, "clean skeleton", rows).unwrap();
}

fn check_bodies_citation_refusal(name: &str, host: &TestHost, id: &SessionId, dir: &Path) {
    let ws_lib = common::text_of(dir.join("src/lib.rs")).unwrap();
    assert!(
        ws_lib.contains("// see design/items.fair"),
        "{name} existing comment must not be stripped before bodies worker runs:\n{ws_lib}"
    );
    let with_existing = format!(
        "{}\npub const MIN_ITEMS: i64 = 1;\n",
        ws_lib.replace("= 100;", "= 50;")
    );
    write(dir, "src/lib.rs", &with_existing);
    let rows = format!("{CODE_ROWS}min_items\tsrc/lib.rs\tMIN_ITEMS\tcarries\n");
    let err = host
        .done_stating(id, "kept existing comment", &rows)
        .expect_err("bodies keeping design/ comment must be refused")
        .to_string();
    assert!(
        err.contains("`src/lib.rs`:1 ") && err.contains("`src/lib.rs`:2 "),
        "{name} bodies refusal must name exact lines 1 and 2: {err}"
    );
    let clean_code = format!(
        "// Bounds check for item count.\n{}\npub const MIN_ITEMS: i64 = 1;\n",
        CODE.replace("= 100;", "= 50;")
    );
    write(dir, "src/lib.rs", &clean_code);
    host.done_stating(id, "clean bodies", &rows).unwrap();
}

#[test]
fn code_layers_refuse_kept_folder_citations_in_native_and_tooled_projects() {
    for tooled in [false, true] {
        let name = if tooled {
            "kept-cites-tooled"
        } else {
            "kept-cites-native"
        };
        let backend = FakeBackend::new();
        let initial_code =
            format!("// see design/items.fair\n// Bounds check per design/items.fair\n{CODE}");
        let repo = init_citation_repo(name, tooled, &initial_code);

        let host = repo.start(&backend);
        host.poke();
        carry(&repo, &backend, &host);

        let edited = format!(
            "{}\nconst min_items: int = 1\n",
            DESIGN.replace("max_items: int = 100", "max_items: int = 50")
        );
        repo.write("design/items.fair", &edited);
        host.poke();

        let mut saw_skeleton_refusal = false;
        let mut saw_bodies_refusal = false;
        for _ in 0..40 {
            host.arc().drained();
            let busy: Vec<SessionId> = (host.status(calls::Status {}).crew.into_iter())
                .filter(|w| w.task.is_some())
                .map(|w| w.session)
                .collect();
            if busy.is_empty() && host.continue_blast() {
                continue;
            }
            if busy.is_empty() {
                break;
            }
            for id in busy {
                let (_, launch, _) = (backend.launched().into_iter())
                    .find(|(i, _, _)| *i == id)
                    .unwrap();
                let dir = backend.worktree(&repo.0, launch.name());
                let brief = host
                    .brief(&Caller::worker(&id), calls::Brief {})
                    .unwrap()
                    .as_str();
                let layer = layer_of(&host, &id).unwrap_or_default();
                if matches!(layer.as_str(), "skeleton" | "bodies") {
                    assert!(
                        !brief.contains("design/"),
                        "{name} {layer} brief must hold no design/ path: {brief}"
                    );
                }
                if layer == "skeleton"
                    && !saw_skeleton_refusal
                    && let Some(copy_path) = brief
                        .lines()
                        .filter(|line| line.contains(", the copy of "))
                        .find_map(first_quoted)
                {
                    check_skeleton_citation_refusal(name, &host, &id, &dir, copy_path);
                    saw_skeleton_refusal = true;
                    continue;
                }
                if layer == "bodies" && !saw_bodies_refusal {
                    check_bodies_citation_refusal(name, &host, &id, &dir);
                    saw_bodies_refusal = true;
                    continue;
                }
                let (mut rows, _) = answer(&layer, &brief, &dir, &|_| None);
                if layer == "bodies" {
                    let (shown, _) = show_changed(&brief, &dir);
                    rows.push_str(&shown);
                }
                host.done_stating(&id, "as briefed", &rows).unwrap();
            }
        }

        assert!(
            saw_skeleton_refusal,
            "{name} must exercise skeleton refusal"
        );
        assert!(saw_bodies_refusal, "{name} must exercise bodies refusal");
        assert_eq!(host.status(calls::Status {}).slot.change, None);
        let landed = repo.read("src/lib.rs");
        assert!(
            !landed.contains("design/"),
            "{name} landed code must cite no kept folder:\n{landed}"
        );
    }
}

/// Alternating differing send-back refusals on one task hit the per-task send-back bound and stick for a person instead of looping without end.
#[test]
fn a_task_with_differing_send_back_refusals_sticks_after_bound() {
    let backend = FakeBackend::new();
    // Pin skeleton to a named model so this test checks the send-back bound directly without model-tier escalation.
    let settings = "[models]\nskeleton = \"haiku\"\n";
    let repo = Repo::init("differing-sendbacks", ROOT, &[(SETTINGS, settings)]);
    let host = repo.start(&backend);
    repo.write("design/items.fair", DESIGN);
    host.poke();
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    repo.write(
        "design/items.fair",
        &format!("{DESIGN}const min_items: int = 1\n"),
    );
    host.poke();
    let taken = submit_each(&host, &repo, &backend, "module_map", &|_| None, "");
    assert_eq!(taken, [format!("{:?}", Ok::<_, ()>(Taken::default()))]);

    let mut sent_back = 0;
    for round in 0..8 {
        let Some((id, dir)) = worker(&host, &repo, &backend, "skeleton") else {
            break;
        };
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        let (rows, _) = answer("skeleton", &brief, &dir, &|_| None);
        // Alternate between two different refusals outside the task's write grant.
        if round % 2 == 0 {
            let _ = fair_os::Disk::remove_file(&dir.join("stray_b.txt"));
            write(&dir, "stray_a.txt", "stray a\n");
        } else {
            let _ = fair_os::Disk::remove_file(&dir.join("stray_a.txt"));
            write(&dir, "stray_b.txt", "stray b\n");
        }
        let res = host.done_stating(&id, "as briefed", &rows);
        assert!(res.is_err(), "round {round} must be sent back: {res:?}");
        sent_back += 1;
        if !host.status(calls::Status {}).slot.decisions.is_empty() {
            break;
        }
    }

    assert_eq!(
        sent_back,
        fair_carry::TASK_SEND_BACKS as usize,
        "differing refusals must stick at TASK_SEND_BACKS instead of looping"
    );
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert!(
        decisions
            .iter()
            .any(|d| matches!(d, Decision::Stuck { .. }) && format!("{d:?}").contains("Repeats")),
        "expected Decision::Stuck(Repeats), got {decisions:?}"
    );
}

/// Initializes a multi-crate repo (`u1`..`u{UPSTREAM_BLOCKS+1}`, `app`) with `app_check.sh` and carries it cleanly.
fn reblock_bound_repo(name: &str, backend: &FakeBackend) -> (Repo, TestHost, String) {
    let root = "# fair 1.0\n";
    let app = "# fair\nvia deliver.code { path = \"../app\" }\npub const app_val: int = 4\ndeliver.check app_check { program = \"sh\", args = [\"app_check.sh\"] }\n";
    let toml = |n: &str| format!("[package]\nname = \"{n}\"\nversion = \"0.1.0\"\n");
    let total_upstreams = fair_carry::UPSTREAM_BLOCKS + 1;
    let mut owned: Vec<(String, String)> = Vec::new();
    let mut rows = String::new();
    for i in 1..=total_upstreams {
        let u = format!("u{i}");
        owned.push((
            format!("design/{u}/{u}.fair"),
            format!(
                "# fair\nvia deliver.code {{ path = \"../{u}\" }}\npub const {u}_val: int = {i}\n"
            ),
        ));
        owned.push((format!("{u}/Cargo.toml"), toml(&u)));
        owned.push((
            format!("{u}/src/lib.rs"),
            format!("pub const U{i}_VAL: i64 = {i};\n"),
        ));
        let _ = writeln!(rows, "{u}_val\t{u}:src/lib.rs\t\tplaces\tworker\t\tconst");
        let _ = writeln!(
            rows,
            "{u}_val\t{u}:src/lib.rs\tU{i}_VAL\tcarries\tworker\t\tconst"
        );
    }
    owned.push(("design/app/app.fair".to_owned(), app.to_owned()));
    owned.push(("app/Cargo.toml".to_owned(), toml("app")));
    owned.push((
        "app/src/lib.rs".to_owned(),
        "pub const APP_VAL: i64 = 4;\n".to_owned(),
    ));
    owned.push(("app_check.sh".to_owned(), "exit 0\n".to_owned()));
    rows.push_str(
        "app_val\tapp:src/lib.rs\t\tplaces\tworker\t\tconst\n\
         app_val\tapp:src/lib.rs\tAPP_VAL\tcarries\tworker\t\tconst\n",
    );
    let files: Vec<(&str, &str)> = owned
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let repo = Repo::init(name, root, &files);
    repo.write(TIES_PATH, &rows);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Place nodes"]);
    let host = repo.start(backend);
    host.poke();
    carry(&repo, backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    (repo, host, app.to_owned())
}

/// A task whose declared check repeatedly blames distinct upstream crates sticks after the per-task upstream re-block bound instead of re-blocking without end.
#[test]
fn a_task_reblocking_on_upstream_sticks_after_bound() {
    let counter_file = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("fair-reblock-count-{}.txt", std::process::id()));
    let _ = fair_os::Disk::remove_file(&counter_file);
    let final_idx = fair_carry::UPSTREAM_BLOCKS + 1;
    let check_script = format!(
        "#!/bin/sh\n\
         n=0\n\
         if [ -f '{counter}' ]; then n=$(wc -l < '{counter}'); fi\n\
         echo x >> '{counter}'\n\
         idx=$((n + 1))\n\
         if [ \"$idx\" -gt {final_idx} ]; then idx={final_idx}; fi\n\
         echo \"u${{idx}}/src/lib.rs:1: error in u${{idx}}\"\n\
         exit 1\n",
        counter = counter_file.display(),
        final_idx = final_idx
    );
    let backend = FakeBackend::new();
    let (repo, host, app) = reblock_bound_repo("reblock-bound", &backend);

    // Install the blaming check script and edit app so app/bodies runs.
    repo.write("app_check.sh", &check_script);
    repo.write("design/app/app.fair", &app.replace("= 4", "= 5"));
    host.poke();

    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let active_for = |prefix: &str| -> Option<SessionId> {
        let (shown, seated) = host.change_shown(&change.spelled()).unwrap();
        shown.tasks.iter().find_map(|t| {
            if common::layer_of(&t.stage) != "bodies"
                || !matches!(t.state, TaskState::Working { .. })
            {
                return None;
            }
            let w = seated
                .iter()
                .find(|(id, _)| *id == t.id)
                .map(|(_, s)| s.clone())?;
            let brief = host
                .brief(&Caller::worker(&w), calls::Brief {})
                .unwrap()
                .as_str();
            brief
                .contains(&format!("- `{prefix}/src/lib.rs`"))
                .then_some(w)
        })
    };

    assert_eq!(fair_carry::UPSTREAM_BLOCKS, 6);
    for wave in 1..=fair_carry::UPSTREAM_BLOCKS {
        let app_w = active_for("app").expect("app/bodies should run");
        write(
            &worker_dir(&backend, &repo, &app_w),
            "app/src/lib.rs",
            "pub const APP_VAL: i64 = 5;\n",
        );
        assert!(done_shown((&host, &repo, &backend), &app_w, "update app").is_err());
        let target = format!("u{wave}");
        let src = format!("pub const U{wave}_VAL: i64 = {wave};\n");
        let target_w =
            active_for(&target).expect("upstream bodies should wake before reblock bound");
        finish_multi_body(
            &host,
            &repo,
            &backend,
            &target_w,
            &format!("{target}/src/lib.rs"),
            &src,
            "upstream ok",
        );
    }

    // Final wave: app wakes, fails blaming u{final_idx} -> hits per-task upstream re-block bound and sticks without waking u{final_idx}.
    let app_w = active_for("app").expect("app/bodies should wake before hitting bound");
    write(
        &worker_dir(&backend, &repo, &app_w),
        "app/src/lib.rs",
        "pub const APP_VAL: i64 = 5;\n",
    );
    assert!(done_shown((&host, &repo, &backend), &app_w, "update app").is_err());

    let final_crate = format!("u{final_idx}");
    let final_file = format!("{final_crate}/src/lib.rs");
    assert!(
        active_for(&final_crate).is_none(),
        "must not wake {final_crate} past the per-task upstream re-block bound"
    );
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert!(
        decisions
            .iter()
            .any(|d| matches!(d, Decision::Stuck { .. }) && format!("{d:?}").contains(&final_file)),
        "expected Decision::Stuck naming {final_file}, got {decisions:?}"
    );
}

/// Checks that an escalated worker receives the prior send-back refusal on its feed, marks kept edits in its brief, and starts from the weaker worker's in-grant edit.
fn assert_escalated_handoff(
    host: &TestHost,
    worker_id: &SessionId,
    dir: &Path,
    expected_refusal: &str,
    kept_file: &str,
    expected_content: &str,
) {
    let caller = Caller::worker(worker_id);
    let feed = host.feed(&caller);
    host.roles(&caller, calls::Tools {}).unwrap();
    let mut told = Vec::new();
    while let Ok(item) = feed.try_recv() {
        if let FeedItem::Worker(line) = item {
            told.push(line);
        }
    }
    assert!(
        told.iter().any(|line| matches!(
            line,
            Told::Engine(Tell::Judged {
                verdict: fair_carry::Verdict::SentBack { .. },
                ..
            })
        ) && common::render_told(line).contains(expected_refusal)),
        "escalated worker must hear the refusal `{expected_refusal}`: {told:?}"
    );
    let brief = host.brief(&caller, calls::Brief {}).unwrap();
    assert!(
        matches!(&brief, fair_protocol::views::Brief::Task(task) if task.kept),
        "escalated worker's brief must mark kept edits: {brief:?}"
    );
    assert!(
        common::text_of(dir.join(kept_file))
            .unwrap()
            .contains(expected_content),
        "escalated worker must start from the weaker worker's in-grant edits in {kept_file}"
    );
}

/// The model name a launched worker was given on `backend`.
fn launched_model(backend: &FakeBackend, id: &SessionId) -> Option<String> {
    backend
        .launched()
        .into_iter()
        .find(|(i, _, _)| i == id)
        .and_then(|(_, launch, _)| launch.model().map(ToString::to_string))
}

/// Whether a launched worker on `backend` loads project-level instruction files.
fn launched_project_instructions(backend: &FakeBackend, id: &SessionId) -> Option<bool> {
    backend
        .launched()
        .into_iter()
        .find(|(i, _, _)| i == id)
        .map(|(_, launch, _)| launch.project_instructions())
}

/// Checks that a Standard-tier `bodies` task escalates once to Strong with its in-grant edits and refusals kept.
fn check_standard_to_strong_escalation() {
    let backend2 = FakeBackend::new();
    let (repo2, host2) = min_items_placed("escalate-standard", &backend2);
    let min_item = "/// Minimum items.\npub const MIN_ITEMS: i64 = 1;\n";
    let skeleton_done = submit_each(
        &host2,
        &repo2,
        &backend2,
        "skeleton",
        &|path| {
            path.ends_with("src/lib.rs")
                .then(|| format!("{TREE}{min_item}"))
        },
        "",
    );
    assert!(
        !skeleton_done.is_empty()
            && skeleton_done
                .iter()
                .all(|t| *t == format!("{:?}", Ok::<_, ()>(Taken::default()))),
        "{skeleton_done:?}"
    );
    let (bodies_w, _) = worker(&host2, &repo2, &backend2, "bodies").unwrap();
    assert_eq!(
        launched_model(&backend2, &bodies_w).as_deref(),
        Some("standard")
    );

    for round in 0..fair_carry::TASK_SEND_BACKS {
        let (id, dir) = worker(&host2, &repo2, &backend2, "bodies").unwrap();
        let _ = host2.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
        if round == 0 {
            let existing = common::text_of(dir.join("src/lib.rs")).unwrap();
            write(
                &dir,
                "src/lib.rs",
                &format!("// standard worker progress\n{existing}"),
            );
        }
        write(&dir, "stray_bodies.txt", "outside grant\n");
        assert!(host2.done_stating(&id, "bad write", "").is_err());
    }
    assert_eq!(host2.status(calls::Status {}).slot.decisions, Vec::new());
    let (strong_w, strong_dir) = worker(&host2, &repo2, &backend2, "bodies")
        .expect("strong-tier worker should launch for bodies");
    assert_ne!(strong_w, bodies_w);
    assert_eq!(
        launched_model(&backend2, &strong_w).as_deref(),
        Some("strong")
    );
    assert!(backend2.removed().contains(&bodies_w));
    assert_escalated_handoff(
        &host2,
        &strong_w,
        &strong_dir,
        "stray_bodies.txt",
        "src/lib.rs",
        "// standard worker progress",
    );
    assert!(
        common::text_of(strong_dir.join("stray_bodies.txt")).is_none(),
        "out-of-grant file must not carry into the strong worker's workspace"
    );
}

/// A task hitting the send-back bound retries once on the next model tier with its kept edits and refusals before waiting on a person, for both Light -> Standard and Standard -> Strong.
#[test]
fn a_task_hitting_send_back_bound_retries_once_on_next_model_tier_before_sticking() {
    // Part 1: Light (skeleton) escalates once to Standard ("standard"), keeping its in-grant edits and refusals, then sticks if Standard also hits the bound.
    let backend = FakeBackend::new();
    let (repo, host) = min_items_placed("escalate-light", &backend);
    let lib_skeleton = |host: &TestHost, repo: &Repo, backend: &FakeBackend| {
        workers(host, repo, backend, "skeleton")
            .into_iter()
            .find(|(id, _)| {
                host.brief(&Caller::worker(id), calls::Brief {})
                    .is_ok_and(|brief| {
                        brief.as_str().lines().any(|line| {
                            first_quoted(line).is_some_and(|path| path.ends_with("src/lib.rs"))
                        })
                    })
            })
    };
    let (first_worker, _) = loop {
        if let Some(found) = lib_skeleton(&host, &repo, &backend) {
            break found;
        }
        let round = submit_once(&host, &repo, &backend, "skeleton", &|_| None, "");
        assert!(
            !round.is_empty(),
            "expected a skeleton worker for src/lib.rs"
        );
    };
    assert_eq!(
        launched_model(&backend, &first_worker).as_deref(),
        Some("standard")
    );

    assert_eq!(fair_carry::MODEL_ESCALATIONS, 1);
    let mut skeleton_copy = String::new();
    for round in 0..fair_carry::TASK_SEND_BACKS {
        let (id, dir) = lib_skeleton(&host, &repo, &backend).unwrap();
        let brief = host
            .brief(&Caller::worker(&id), calls::Brief {})
            .unwrap()
            .as_str();
        if round == 0 {
            let (_, wrote) = answer("skeleton", &brief, &dir, &|path| {
                path.ends_with("src/lib.rs")
                    .then(|| format!("// light worker progress\n{TREE}"))
            });
            skeleton_copy = wrote
                .into_iter()
                .find(|path| path.ends_with("src/lib.rs"))
                .expect("skeleton must write its copy of src/lib.rs");
        }
        assert!(host.done_stating(&id, "missing min_items", "").is_err());
    }
    assert_eq!(host.status(calls::Status {}).slot.decisions, Vec::new());
    let (escalated_worker, escalated_dir) = workers(&host, &repo, &backend, "skeleton")
        .into_iter()
        .find(|(id, _)| launched_model(&backend, id).as_deref() == Some("strong"))
        .expect("escalated worker should launch on next tier");
    assert_ne!(escalated_worker, first_worker);
    assert!(backend.removed().contains(&first_worker));
    assert_escalated_handoff(
        &host,
        &escalated_worker,
        &escalated_dir,
        "min_items",
        &skeleton_copy,
        "// light worker progress",
    );

    // Failing the escalated round sticks for a person without escalating a second time.
    for _ in 0..fair_carry::TASK_SEND_BACKS {
        let (id, _) = lib_skeleton(&host, &repo, &backend).unwrap();
        let _ = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
        assert!(
            host.done_stating(&id, "still missing min_items", "")
                .is_err()
        );
    }
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert!(
        decisions
            .iter()
            .any(|d| matches!(d, Decision::Stuck { .. }) && format!("{d:?}").contains("Repeats")),
        "expected Decision::Stuck(Repeats) after escalated round, got {decisions:?}"
    );
    assert!(lib_skeleton(&host, &repo, &backend).is_none());

    // Part 2: Standard (bodies) escalates once to Strong ("strong"), keeping its in-grant edits and refusals.
    check_standard_to_strong_escalation();
}

/// A task check that gives `NoVerdict` (`TimedOut`) is retried once automatically: a transient no-verdict passes and lands, while a persistent no-verdict runs twice and then sticks for a person.
#[test]
fn a_no_verdict_check_retries_once_before_sticking() {
    let root = root_with("deliver.check slow { program = \"cargo\", args = [\"slow\"] }\n");
    let files = [("design/items.fair", DESIGN)];
    // A cargo whose `slow` times out its first `times` runs, and how many runs it had.
    let timing_out = |times: usize| {
        let runs = Arc::new(AtomicUsize::new(0));
        let ran = Arc::clone(&runs);
        let cargo = CannedCargo::ending(move |call| {
            (call.is("slow") && ran.fetch_add(1, Ordering::Relaxed) < times)
                .then(CargoCall::timed_out)
        });
        (cargo, runs)
    };

    // Case 1: the first run times out and the second passes, so the change lands.
    let repo = Repo::init("noverdict-pass", &root, &files);
    let backend = FakeBackend::new();
    let (cargo, runs) = timing_out(1);
    let host = repo.start_on(&backend, "", cargo);
    host.poke();
    carry(&repo, &backend, &host);
    assert_eq!(
        host.status(calls::Status {}).slot.change,
        None,
        "transient NoVerdict check should retry once, pass, and land"
    );
    let runs = runs.load(Ordering::Relaxed);
    assert!(
        runs >= 2,
        "expected the check to run at least twice (initial + retry), ran {runs}"
    );

    // Case 2: every run times out, so the check runs twice and then sticks for a person.
    let repo = Repo::init("noverdict-stuck", &root, &files);
    let backend = FakeBackend::new();
    let (cargo, runs) = timing_out(usize::MAX);
    let host = repo.start_on(&backend, "", cargo);
    host.poke();
    // Complete module_map and skeleton, then submit bodies tasks until `slow` runs and sticks.
    let _ = submit_each(&host, &repo, &backend, "module_map", &|_| None, "");
    let _ = submit_each(&host, &repo, &backend, "skeleton", &|_| None, "");
    while let Some((bodies_id, bodies_dir)) = worker(&host, &repo, &backend, "bodies") {
        let brief = host
            .brief(&Caller::worker(&bodies_id), calls::Brief {})
            .unwrap()
            .as_str();
        let (rows, _) = answer("bodies", &brief, &bodies_dir, &|_| None);
        let res = host.done_stating(&bodies_id, "as briefed", &rows);
        host.arc().drained();
        if res.is_err() {
            break;
        }
    }
    assert_eq!(
        runs.load(Ordering::Relaxed),
        1 + fair_carry::CHECK_RETRIES as usize,
        "persistent NoVerdict check must run 1 + CHECK_RETRIES times before sticking"
    );
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert!(
        decisions
            .iter()
            .any(|d| matches!(d, Decision::Stuck { .. }) && format!("{d:?}").contains("Judged")),
        "expected Decision::Stuck(Judged) after NoVerdict retry exhausted, got {decisions:?}"
    );
}

fn drive_critic_and_consolidator(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    bodies_id: &SessionId,
    lint_header: &str,
) -> (SessionId, SessionId) {
    // Read-only Critic pass 1 automatically opens on a fresh session isolated from bodies.
    let (critic1, critic1_dir) =
        worker(host, repo, backend, "bodies").expect("critic pass 1 must open");
    assert_ne!(
        &critic1, bodies_id,
        "critic session must be isolated from bodies session"
    );
    let first_audit_brief = host
        .brief(&Caller::worker(&critic1), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        first_audit_brief.contains("Read-only adversarial audit (pass 1)")
            && first_audit_brief.contains(
                "Holistic Review Standard (oversight against the Pass 1 engineering bar):"
            )
            && first_audit_brief.contains("pkg/src/lib.rs"),
        "unexpected critic brief:\n{first_audit_brief}"
    );
    write(
        &critic1_dir,
        "pkg/src/lib.rs",
        &format!("{lint_header}pub fn compute(x: i64) -> i64 {{\n    x + 999\n}}\n"),
    );
    let rogue_err = host.done_stating(&critic1, "rogue edit", "").unwrap_err();
    assert!(
        rogue_err.to_string().contains("outside"),
        "expected read-only critic refusal, got: {rogue_err}"
    );
    write(
        &critic1_dir,
        "pkg/src/lib.rs",
        &format!("{lint_header}pub fn compute(x: i64) -> i64 {{\n    x + 2\n}}\n"),
    );
    let report = fair_project::Report::Open {
        targets: Vec::new(),
        at: "pkg/src/lib.rs".parse().unwrap(),
        kind: fair_base::ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(fair_base::SentWords::for_test(
            "Add doc comment on compute in pkg/src/lib.rs",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::for_test("Document compute in pkg/src/lib.rs"),
    };
    host.arc()
        .finding(&Caller::worker(&critic1), calls::Finding { report })
        .unwrap();
    host.arc().drained();
    host.done_stating(&critic1, "audit pass 1 complete", "")
        .expect("critic pass 1 should accept");
    host.arc().drained();

    // Finding-scoped Consolidator opens and enforces BodiesLayer::accept (BP-7).
    let (consol, consol_dir) =
        worker(host, repo, backend, "bodies").expect("consolidator must open");
    assert_ne!(consol, critic1);
    let consol_brief = host
        .brief(&Caller::worker(&consol), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        consol_brief.contains("Finding-scoped cross-tile consolidation (pass 1)")
            && consol_brief.contains("pkg/src/lib.rs"),
        "unexpected consolidator brief:\n{consol_brief}"
    );
    write(
        &consol_dir,
        "pkg/src/lib.rs",
        &format!(
            "{lint_header}#[allow(dead_code)]\npub fn compute(x: i64) -> i64 {{\n    x + 2\n}}\n"
        ),
    );
    let allow_err = host
        .done_stating(
            &consol,
            "slipped allow",
            "pkg.compute\tsrc/lib.rs\tcompute\tcarries\t\n",
        )
        .unwrap_err();
    assert!(
        allow_err.to_string().contains("#[allow"),
        "expected BP-7 #[allow] refusal on consolidator, got: {allow_err}"
    );
    write(
        &consol_dir,
        "pkg/src/lib.rs",
        &format!("{lint_header}pub fn compute(x: i64) -> i64 {{\n    x.saturating_add(2)\n}}\n"),
    );
    host.done_stating(
        &consol,
        "consolidated compute",
        "pkg.compute\tsrc/lib.rs\tcompute\tcarries\t\n",
    )
    .expect("clean consolidator edit should accept");
    host.arc().drained();
    (critic1, consol)
}

#[test]
fn adopted_crate_runs_post_bodies_critic_and_enforces_consolidator_gates() {
    let root = "# fair 1.0\n";
    let pkg_fair = "# fair\n\
        via deliver.code { path = \"../pkg\", adopted = true }\n\
        pub fn compute(x: int) → int = x + 1\n";
    let pkg_toml = "[package]\n\
        name = \"pkg\"\n\
        version = \"0.1.0\"\n\
        edition = \"2024\"\n\n\
        [lints.rust]\n\
        unsafe_code = \"forbid\"\n";
    let lint_header = "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
        #![deny(dead_code, unreachable_pub, unnameable_types)]\n\n";
    // The crate has no code yet, so its first carry writes it fresh, which an audit follows.
    let repo = Repo::init(
        "adopted-critic",
        root,
        &[
            (".cargo/config.toml", "[net]\noffline = true\n"),
            ("design/pkg/pkg.fair", &pkg_fair.replace("+ 1", "+ 2")),
            ("pkg/Cargo.toml", pkg_toml),
        ],
    );

    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let _ = submit_each(&host, &repo, &backend, "module_map", &|_| None, "");
    let copy = format!("{lint_header}pub fn compute(x: i64) -> i64 {{\n    todo!()\n}}\n");
    let _ = submit_each(
        &host,
        &repo,
        &backend,
        "skeleton",
        &|path| path.ends_with("skeleton/src/lib.rs").then(|| copy.clone()),
        "",
    );
    let (bodies_id, bodies_dir) =
        worker(&host, &repo, &backend, "bodies").expect("bodies task must open");
    let bodies_brief = host
        .brief(&Caller::worker(&bodies_id), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        bodies_brief.contains("pkg/src/lib.rs")
            && !bodies_brief.contains("Read-only adversarial audit"),
        "expected normal bodies brief first:\n{bodies_brief}"
    );
    write(
        &bodies_dir,
        "pkg/src/lib.rs",
        &format!("{lint_header}pub fn compute(x: i64) -> i64 {{\n    x + 2\n}}\n"),
    );
    host.done_stating(
        &bodies_id,
        "implemented compute x + 2",
        "pkg.compute\tsrc/lib.rs\tcompute\tcarries\t\n",
    )
    .expect("bodies task should accept");
    host.arc().drained();

    let (critic1, consol) =
        drive_critic_and_consolidator(&host, &repo, &backend, &bodies_id, lint_header);
    let (critic2, _) =
        worker(&host, &repo, &backend, "bodies").expect("verification critic pass 2 must open");
    assert_ne!(critic2, critic1);
    assert_ne!(critic2, consol);
    let reaudit_brief = host
        .brief(&Caller::worker(&critic2), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        reaudit_brief.contains("Read-only adversarial audit (pass 2)"),
        "unexpected critic pass 2 brief:\n{reaudit_brief}"
    );
    host.done_stating(&critic2, "clean on pass 2", "")
        .expect("clean critic pass 2 should accept");
    host.arc().drained();
    finish_pkg_compute_comments(&host, &repo, &backend);
    assert_eq!(
        host.status(calls::Status {}).slot.change,
        None,
        "change should land and settle cleanly after critic pass 2 and comments"
    );
    let final_lib = repo.read("pkg/src/lib.rs");
    assert!(
        final_lib.contains("x.saturating_add(2)"),
        "consolidated production body must survive comments pass:\n{final_lib}"
    );
    assert!(
        final_lib.contains("Adds two to `x`."),
        "comments pass doc must land in pkg/src/lib.rs:\n{final_lib}"
    );
    assert!(
        !final_lib.contains("Redundant duplicate note."),
        "comments consolidator deletion must land in pkg/src/lib.rs:\n{final_lib}"
    );
}

fn assert_comments_launch(backend: &FakeBackend, id: &SessionId, model: &str) {
    assert_eq!(launched_model(backend, id).as_deref(), Some(model));
    assert_eq!(launched_project_instructions(backend, id), Some(false));
}

fn finish_pkg_compute_comments(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    let (comments_id, comments_dir) = worker(host, repo, backend, "comments")
        .expect("comments pass must open after critic pass 2");
    assert_comments_launch(backend, &comments_id, "standard");
    let _ = host
        .brief(&Caller::worker(&comments_id), calls::Brief {})
        .unwrap();
    let pkg_src = common::text_of(comments_dir.join("pkg/src/lib.rs")).unwrap();
    let commented = pkg_src.replacen(
        "pub fn compute(",
        "/// Adds two to `x`.\n// Redundant duplicate note.\npub fn compute(",
        1,
    );
    write(&comments_dir, "pkg/src/lib.rs", &commented);
    host.done_stating(&comments_id, "documented compute", "")
        .expect("comments pass should accept");
    host.arc().drained();

    // 1-pass senior-maintainer comments critic opens automatically on adopted crates on the strong tier.
    let (comments_critic, _) = worker(host, repo, backend, "comments")
        .expect("1-pass comments critic must open after comments carry");
    assert_ne!(comments_critic, comments_id);
    assert_comments_launch(backend, &comments_critic, "strong");
    let critic_brief = host
        .brief(&Caller::worker(&comments_critic), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        critic_brief.contains("Review the comments in Rust crate")
            && critic_brief.contains("(pass 1)")
            && critic_brief.contains("pkg/src/lib.rs")
            && critic_brief.contains("dossier.md"),
        "unexpected comments critic brief:\n{critic_brief}"
    );
    let report = fair_project::Report::Open {
        targets: Vec::new(),
        at: "pkg/src/lib.rs".parse().unwrap(),
        kind: fair_base::ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(fair_base::SentWords::for_test(
            "Delete redundant // comment in pkg/src/lib.rs",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::for_test(
            "Remove `// Redundant duplicate note.` in pkg/src/lib.rs",
        ),
    };
    host.arc()
        .finding(&Caller::worker(&comments_critic), calls::Finding { report })
        .unwrap();
    host.arc().drained();
    host.done_stating(&comments_critic, "flagged redundant comment", "")
        .expect("comments critic pass 1 should accept");
    host.arc().drained();

    // Comments-only consolidator runs on standard tier, enforces same_code, and ends without a 2nd critic round.
    let (comments_consol, consol_dir) = worker(host, repo, backend, "comments")
        .expect("comments consolidator must open after critic finding");
    assert_ne!(comments_consol, comments_critic);
    assert_comments_launch(backend, &comments_consol, "standard");
    let consol_brief = host
        .brief(&Caller::worker(&comments_consol), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        consol_brief.contains("Apply the review findings below to the comments in Rust crate")
            && consol_brief.contains("(pass 1)")
            && consol_brief.contains("Comments AST slice ONLY"),
        "unexpected comments consolidator brief:\n{consol_brief}"
    );
    let current = common::text_of(consol_dir.join("pkg/src/lib.rs")).unwrap();
    write(
        &consol_dir,
        "pkg/src/lib.rs",
        &current.replace("x.saturating_add(2)", "x.saturating_add(3)"),
    );
    let prod_err = host
        .done_stating(&comments_consol, "mutated code during comments", "")
        .unwrap_err();
    assert!(
        prod_err.to_string().contains("production or test code"),
        "expected same_code refusal on comments consolidator, got: {prod_err}"
    );
    write(
        &consol_dir,
        "pkg/src/lib.rs",
        &current.replace("// Redundant duplicate note.\n", ""),
    );
    host.done_stating(&comments_consol, "removed redundant comment", "")
        .expect("comment-only consolidator edit should accept");
    host.arc().drained();
    assert!(
        worker(host, repo, backend, "comments").is_none(),
        "1-pass comments audit must finish with zero 2nd critic round"
    );
}

#[test]
fn skeleton_worker_checks_projected_copies_via_compile_without_mutating_crate() {
    let root = "# fair 1.0\n";
    let alpha_fair = "# fair\n\
        via deliver.code { path = \"../alpha\" }\n\
        pub fn alpha_cap(x: int) → int = x + 10\n";
    let repo = Repo::init(
        "skeleton-compile-check",
        root,
        &[
            (".cargo/config.toml", "[net]\noffline = true\n"),
            ("design/alpha/alpha.fair", alpha_fair),
        ],
    );
    let backend = FakeBackend::new();
    let host = repo.start_on(&backend, "", unknown_type("NotARealType"));
    host.poke();

    let _ = submit_each(&host, &repo, &backend, "module_map", &|_| None, "");
    let (skel_id, skel_dir) = worker(&host, &repo, &backend, "skeleton").expect("skeleton opens");
    let brief = host
        .brief(&Caller::worker(&skel_id), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        brief.contains("Available `check` calls:") && brief.contains("`compile`"),
        "skeleton brief must list `compile` check:\n{brief}"
    );

    let wait_check = |name: &str| {
        let feed = host.feed(&Caller::worker(&skel_id));
        let reply = host
            .check(&Caller::worker(&skel_id), check_call(name))
            .unwrap();
        if common::wire(&reply).contains("\"queued\"") {
            loop {
                let item = feed
                    .recv_timeout(std::time::Duration::from_secs(60))
                    .expect("timed out waiting for check");
                let wire = common::wire(&item);
                if wire.contains("\"check_ended\"") {
                    host.arc().drained();
                    break wire;
                }
            }
        } else {
            common::wire(&reply)
        }
    };

    let manifest = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    write(
        &skel_dir,
        ".fair/layers/alpha/skeleton/Cargo.toml",
        manifest,
    );
    write(
        &skel_dir,
        ".fair/layers/alpha/skeleton/src/lib.rs",
        "pub fn alpha_cap(x: i64) -> NotARealType { todo!() }\n",
    );
    let failed = wait_check("compile");
    assert!(
        failed.contains("\"failed\"") && failed.contains("NotARealType"),
        "projected skeleton compile check must fail on invalid type:\n{failed}"
    );
    assert!(
        !fair_os::Disk::is_file(&skel_dir.join("alpha/Cargo.toml"))
            && !fair_os::Disk::is_file(&skel_dir.join("alpha/src/lib.rs")),
        "skeleton `check` must project in memory without mutating crate files on disk"
    );

    write(
        &skel_dir,
        ".fair/layers/alpha/skeleton/src/lib.rs",
        "pub fn alpha_cap(x: i64) -> i64 { todo!() }\n",
    );
    let passed = wait_check("compile");
    assert!(
        passed.contains("\"passed\""),
        "projected skeleton compile check must pass once fixed:\n{passed}"
    );
    assert!(
        !fair_os::Disk::is_file(&skel_dir.join("alpha/Cargo.toml"))
            && !fair_os::Disk::is_file(&skel_dir.join("alpha/src/lib.rs")),
        "skeleton `check` must still keep crate files untouched on disk"
    );
}

fn drive_skeleton_critic_and_consolidator(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    skel_id: &fair_agent::SessionId,
    tree_lib: &str,
    fixed_skel: &str,
) {
    assert!(
        worker(host, repo, backend, "bodies").is_none(),
        "bodies must wait for 1-pass skeleton audit"
    );
    let (critic_id, _) = worker(host, repo, backend, "skeleton").expect("skeleton critic opens");
    assert_ne!(&critic_id, skel_id);
    let critic_brief = host
        .brief(&Caller::worker(&critic_id), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(
        critic_brief.contains("Read-only architectural skeleton audit (pass 1)")
            && critic_brief.contains(tree_lib)
            && !critic_brief.contains("secret_entries"),
        "unexpected skeleton critic brief:\n{critic_brief}"
    );
    let report = fair_project::Report::Open {
        targets: Vec::new(),
        at: tree_lib.parse().unwrap(),
        kind: fair_base::ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(fair_base::SentWords::for_test(
            "Encapsulate pub(crate) entries field in src/lib.rs",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::for_test(format!(
            "Make Store::entries private in `{tree_lib}`"
        )),
    };
    host.arc()
        .finding(&Caller::worker(&critic_id), calls::Finding { report })
        .unwrap();
    host.arc().drained();
    host.done_stating(&critic_id, "flagged pub(crate) field", "")
        .expect("skeleton critic accepts");
    host.arc().drained();

    assert!(worker(host, repo, backend, "bodies").is_none());
    let (consol_id, consol_dir) =
        worker(host, repo, backend, "skeleton").expect("skeleton consolidator opens");
    let _ = host
        .brief(&Caller::worker(&consol_id), calls::Brief {})
        .unwrap();
    // Consolidator dropping a declared `pub op` must be refused by `skeleton::accept`.
    let broken_skel = "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
        pub struct Store { entries: Vec<i64> }\n";
    write(&consol_dir, tree_lib, broken_skel);
    let err = host
        .done_stating(&consol_id, "dropped len", "")
        .expect_err("skeleton consolidator dropping pub op must be refused");
    assert!(
        err.to_string().contains("Store::len"),
        "expected refusal naming Store::len, got: {err}"
    );
    write(&consol_dir, tree_lib, fixed_skel);
    host.done_stating(&consol_id, "encapsulated entries", "")
        .expect("skeleton consolidator accepts");
    host.arc().drained();
}

fn setup_adopted_skeleton_before_critic(
    name: &str,
) -> (Repo, FakeBackend, TestHost, fair_agent::SessionId, String) {
    let pkg_fair = concat!(
        "# fair\n",
        "via deliver.code { path = \"../pkg\", adopted = true }\n",
        "pub opaque record Store { secret_entries: set[int] }\n",
        "  pub op len(self) → int = 0\n",
    );
    let pkg_toml = "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n";
    let repo = Repo::init(
        name,
        "# fair 1.0\n",
        &[
            (".cargo/config.toml", "[net]\noffline = true\n"),
            ("design/pkg/pkg.fair", pkg_fair),
        ],
    );
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();

    let (mm_id, _) = worker(&host, &repo, &backend, "module_map").expect("module_map opens");
    let _ = host
        .brief(&Caller::worker(&mm_id), calls::Brief {})
        .unwrap();
    host.done_stating(&mm_id, "place Store", "pkg.Store\tsrc/lib.rs\t\tplaces\t\n")
        .expect("module_map accepts");
    host.arc().drained();

    let (skel_id, skel_dir) = worker(&host, &repo, &backend, "skeleton").expect("skeleton opens");
    let skel_brief = host
        .brief(&Caller::worker(&skel_id), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(!skel_brief.contains("secret_entries"), "{skel_brief}");
    let tree_lib = skel_brief
        .split('`')
        .find(|tok| tok.starts_with(".fair/layers/") && tok.ends_with("/skeleton/src/lib.rs"))
        .unwrap_or_else(|| panic!("missing skeleton tree path:\n{skel_brief}"))
        .to_owned();
    write(
        &skel_dir,
        &tree_lib.replace("/src/lib.rs", "/Cargo.toml"),
        pkg_toml,
    );
    let leaked_skel = "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
        pub struct Store { pub(crate) entries: Vec<i64> }\n\
        impl Store { pub fn len(&self) -> i64 { todo!() } }\n";
    write(&skel_dir, &tree_lib, leaked_skel);
    host.done_stating(&skel_id, "initial skeleton", "")
        .expect("skeleton accepts");
    host.arc().drained();
    (repo, backend, host, skel_id, tree_lib)
}

#[test]
fn adopted_crate_runs_one_pass_skeleton_critic_and_consolidator_before_bodies() {
    let (repo, backend, host, skel_id, tree_lib) =
        setup_adopted_skeleton_before_critic("adopted-skeleton-critic");
    let fixed_skel = "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
        pub struct Store { entries: Vec<i64> }\n\
        impl Store { pub fn len(&self) -> i64 { todo!() } }\n";
    drive_skeleton_critic_and_consolidator(&host, &repo, &backend, &skel_id, &tree_lib, fixed_skel);

    assert!(worker(&host, &repo, &backend, "skeleton").is_none());
    let (bodies_id, bodies_dir) =
        worker(&host, &repo, &backend, "bodies").expect("bodies unblocks");
    let _ = host
        .brief(&Caller::worker(&bodies_id), calls::Brief {})
        .unwrap();
    let seeded = common::text_of(bodies_dir.join("pkg/src/lib.rs")).expect("seeded pkg/src/lib.rs");
    let kept = common::text_of(bodies_dir.join(&tree_lib)).expect("kept skeleton copy");
    assert!(
        seeded.contains("entries: Vec<i64>")
            && !seeded.contains("pub(crate) entries")
            && kept.contains("entries: Vec<i64>")
            && !kept.contains("pub(crate) entries"),
        "consolidated skeleton must update both kept copy and seeded src/lib.rs:\nkept={kept}\nseeded={seeded}"
    );
}

#[test]
fn adopted_crate_skeleton_critic_clean_and_unroutable_findings_unblock_bodies() {
    // 1. Clean critic (zero findings) unblocks `bodies` directly without launching a consolidator.
    let (repo, backend, host, skel_id, _) =
        setup_adopted_skeleton_before_critic("adopted-skeleton-clean");
    let (critic_id, _) = worker(&host, &repo, &backend, "skeleton").expect("skeleton critic opens");
    assert_ne!(critic_id, skel_id);
    let _ = host
        .brief(&Caller::worker(&critic_id), calls::Brief {})
        .unwrap();
    host.done_stating(&critic_id, "clean skeleton", "")
        .expect("clean skeleton critic accepts");
    host.arc().drained();
    assert!(worker(&host, &repo, &backend, "skeleton").is_none());
    assert!(
        worker(&host, &repo, &backend, "bodies").is_some(),
        "clean skeleton critic must unblock bodies directly"
    );

    // 2. Unroutable-only critic finding (citing `Cargo.toml`, outside `consolidator_path`)
    //    closes the skeleton audit and unblocks `bodies` without reopening `skeleton`.
    let (repo2, backend2, host2, skel_id2, _) =
        setup_adopted_skeleton_before_critic("adopted-skeleton-unroutable");
    let (critic_id2, _) =
        worker(&host2, &repo2, &backend2, "skeleton").expect("skeleton critic opens");
    assert_ne!(critic_id2, skel_id2);
    let _ = host2
        .brief(&Caller::worker(&critic_id2), calls::Brief {})
        .unwrap();
    let report = fair_project::Report::Open {
        targets: Vec::new(),
        at: "pkg/Cargo.toml".parse().unwrap(),
        kind: fair_base::ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(fair_base::SentWords::for_test(
            "Consider adding serde to pkg/Cargo.toml",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::for_test("Add serde in pkg/Cargo.toml"),
    };
    host2
        .arc()
        .finding(&Caller::worker(&critic_id2), calls::Finding { report })
        .unwrap();
    host2.arc().drained();
    host2
        .done_stating(&critic_id2, "manifest-only advice", "")
        .expect("unroutable skeleton critic accepts");
    host2.arc().drained();
    assert!(
        worker(&host2, &repo2, &backend2, "skeleton").is_none(),
        "unroutable-only finding must not launch consolidator or reopen skeleton"
    );
    assert!(
        worker(&host2, &repo2, &backend2, "bodies").is_some(),
        "unroutable-only skeleton finding must unblock bodies"
    );
}

#[test]
fn toolbox_keeps_good_links_across_refusals_and_blocks_table_writes() {
    use fair_carry::toolbox::{Binding, Tag};
    let backend = FakeBackend::new();
    let (repo, host, worker) = rule_change_planned("toolbox-draft", &backend);
    let service = host.arc();
    let caller = Caller::worker(&worker);
    let inspect = || {
        service
            .ties(
                &caller,
                calls::Ties {
                    files: vec!["src/lib.rs".parse().unwrap()],
                    nodes: vec!["max_items".parse().unwrap()],
                    ..calls::Ties::default()
                },
            )
            .unwrap()
    };
    let dir = worker_dir(&backend, &repo, &worker);
    write(
        &dir,
        "src/lib.rs",
        &format!("{CODE}impl Item {{ fn number(&self) -> i64 {{ self.id }} }}\n"),
    );
    let inventory = inspect();
    assert!(
        inventory.contains("fits") && inventory.contains("Item::number"),
        "{inventory}"
    );
    let link = |item: &str, why: &str| Binding::Tests {
        node: "max_items".parse().unwrap(),
        file: "src/lib.rs".parse().unwrap(),
        item: Some(item.parse().unwrap()),
        tag: Tag::CornerCase,
        statements: Vec::new(),
        why: why.parse().unwrap(),
    };
    let put = |put| {
        service.ties(
            &caller,
            calls::Ties {
                put,
                ..calls::Ties::default()
            },
        )
    };
    put(vec![link("fits", "initial explanation")]).unwrap();
    let before = inspect();
    let error = put(vec![
        link("fits", "replacement"),
        link("missing", "invalid symbol"),
    ])
    .unwrap_err();
    assert!(error.to_string().contains("missing"), "{error}");
    assert_eq!(inspect(), before);
    put(vec![link("fits", "corrected")]).unwrap();
    put(vec![link("fits", "corrected")]).unwrap();
    let ready = inspect();
    assert_eq!(
        ready.matches("corner_case: corrected").count(),
        1,
        "{ready}"
    );
    assert!(!ready.contains("initial explanation"));
    let original = common::text_of(dir.join(TIES_PATH));
    write(&dir, TIES_PATH, "# fair-ties 1\n");
    let refused = host.done(&worker, "manual table change").unwrap_err();
    assert!(refused.to_string().contains("ties tool"), "{refused}");
    assert_eq!(common::text_of(dir.join(TIES_PATH)), original);
    let ledger = ".fair/findings";
    let saved = common::text_of(dir.join(ledger));
    write(&dir, ledger, "manually injected finding\n");
    let preview = service
        .ties(
            &caller,
            calls::Ties {
                preflight: true,
                ..Default::default()
            },
        )
        .unwrap_err()
        .to_string();
    assert!(preview.contains(ledger), "{preview}");
    let refused = host.done(&worker, "manual findings edit").unwrap_err();
    assert!(refused.to_string().contains("finding tool"), "{refused}");
    assert_eq!(common::text_of(dir.join(ledger)), saved);
    assert_eq!(inspect(), ready);
    service
        .ties(
            &caller,
            calls::Ties {
                clear: true,
                ..calls::Ties::default()
            },
        )
        .unwrap();
    assert!(!inspect().contains("corrected"));
}

#[test]
fn toolbox_inventory_rejects_stale_references_and_recovers_valid_additions() {
    use fair_carry::toolbox::Binding;
    let backend = FakeBackend::new();
    let (repo, host, worker) = rule_change_planned("toolbox-inventory", &backend);
    let service = host.arc();
    let caller = Caller::worker(&worker);
    let dir = worker_dir(&backend, &repo, &worker);
    write(
        &dir,
        "src/lib.rs",
        &format!("{CODE}impl Item {{ fn number(&self)->i64 {{self.id}} }}\n"),
    );
    let call = |args| service.ties(&caller, args);
    let pending = || {
        call(calls::Ties {
            pending: true,
            ..Default::default()
        })
        .unwrap()
    };
    let bind = |inventory: &str| {
        let find = |tag: &str| -> fair_base::Cell {
            inventory
                .lines()
                .find(|line| line.contains(tag))
                .unwrap_or_else(|| panic!("missing {tag} in {inventory}"))
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let revision = inventory
            .lines()
            .find_map(|line| line.strip_prefix("snapshot "))
            .unwrap()
            .parse()
            .unwrap();
        calls::Ties {
            snapshot: Some(revision),
            bind: [(find(" Item::number "), vec![find(" max_items")])]
                .into_iter()
                .collect(),
            ..Default::default()
        }
    };
    let first = pending();
    let old = bind(&first);
    write(
        &dir,
        "src/lib.rs",
        &format!("{CODE}impl Item {{ fn number(&self)->i64 {{self.id+1}} }}\n"),
    );
    let error = call(old).unwrap_err();
    assert!(error.to_string().contains("stale snapshot"), "{error}");
    let current = bind(&pending());
    let mut mixed = current.clone();
    mixed.confirm.push("I999".parse().unwrap());
    let partial = call(mixed).unwrap();
    assert!(
        partial.contains("Incomplete draft") && partial.contains("I999"),
        "{partial}"
    );
    call(current.clone()).unwrap();
    call(current).unwrap();
    let inspect = || call(calls::Ties::default()).unwrap();
    assert_eq!(inspect().matches("Item::number").count(), 1);

    let linked = pending();
    assert!(
        linked.contains("Item::number linked draft carries max_items"),
        "{linked}"
    );
    let entries = ["Item", "does_not_exist", "ItemState"].map(|name| Binding::Carries {
        node: "max_items".parse().unwrap(),
        file: "src/lib.rs".parse().unwrap(),
        item: Some(name.parse().unwrap()),
    });
    let result = call(calls::Ties {
        put: entries.to_vec(),
        ..Default::default()
    })
    .unwrap();
    assert!(
        result.contains("Incomplete draft") && result.contains("put[1]"),
        "{result}"
    );
    let after = inspect();
    assert!(
        after.contains("3 additions") && !after.contains("does_not_exist"),
        "{after}"
    );
}

#[test]
fn toolbox_recovery_requires_confirmation_of_the_saved_work() {
    let backend = FakeBackend::new();
    let (repo, host, first) = rule_change_planned("confirm-recovery", &backend);
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    let dir = worker_dir(&backend, &repo, &first);
    let file = "src/lib.rs";
    let read = |root: &Path, path: &str| common::text_of(root.join(at(root, path))).unwrap();
    let before = read(&dir, file);
    let edited = format!("{before}\npub fn added() {{}}\n");
    write(&dir, file, &edited);
    host.arc()
        .ties(
            &Caller::worker(&first),
            calls::Ties {
                put: vec![fair_carry::toolbox::Binding::Carries {
                    node: "max_items".parse().unwrap(),
                    file: file.parse().unwrap(),
                    item: Some("added".parse().unwrap()),
                }],
                ..Default::default()
            },
        )
        .unwrap();
    for _ in 0..=fair_carry::HOST_RELAUNCHES {
        let id = task_worker(&host, change, "bodies");
        let caller = Caller::worker(&id);
        let brief = host.brief(&caller, calls::Brief {}).unwrap();
        let fair_protocol::views::Brief::Task(brief) = brief else {
            panic!("expected a task")
        };
        let workspace = worker_dir(&backend, &repo, &id);
        assert_eq!(brief.workspace, Some(workspace.clone()));
        assert_eq!(read(&workspace, file), edited);
        let draft = host.arc().ties(&caller, calls::Ties::default()).unwrap();
        assert!(draft.contains("added"), "{draft}");
        backend.set_state(&id, SessionState::Blocked);
        host.observe_workers().unwrap();
    }

    let Details::Change { recovery, .. } = host.shown(&change.spelled()).unwrap() else {
        panic!("expected a change")
    };
    let [saved] = recovery.as_slice() else {
        panic!("expected a single stuck task")
    };
    assert_eq!(saved.changed_files, 1);
    assert_eq!(saved.pending_additions, 1);
    assert_eq!(saved.pending_removals, 0);
    let restart = |discard| {
        host.decide_engine(Decided::StartOver {
            change,
            task: saved.task,
            model: None,
            discard,
        })
    };
    for discard in [None, Some("previous".to_owned())] {
        let err = restart(discard).unwrap_err().to_string();
        assert!(err.contains("discard token"), "{err}");
    }
    restart(Some(saved.discard.clone())).unwrap();
    let id = task_worker(&host, change, "bodies");
    let caller = Caller::worker(&id);
    host.brief(&caller, calls::Brief {}).unwrap();
    assert_eq!(read(&worker_dir(&backend, &repo, &id), file), before);
    let draft = host.arc().ties(&caller, calls::Ties::default()).unwrap();
    assert!(!draft.contains("added"), "{draft}");
}

/// The sessions that hold a task of a tile another session's task is of too.
fn sharing(host: &TestHost) -> Vec<SessionId> {
    let crew = host.status(calls::Status {}).crew;
    let busy: Vec<_> = crew.iter().filter(|held| held.task.is_some()).collect();
    (busy.iter())
        .filter(|held| busy.iter().filter(|other| other.tile == held.tile).count() > 1)
        .map(|held| held.session.clone())
        .collect()
}

#[test]
fn an_answer_stays_in_the_brief_as_another_task_of_its_tile_is_accepted() {
    let backend = FakeBackend::new();
    let repo = placed_crate("shared-accept", 5, 1);
    let lib = repo.read("src/lib.rs");
    let host = repo.start(&backend);
    host.poke();
    carry_with(&repo, &backend, &host, &written(&lib, &named('n', 5, 1)));

    // More nodes than one bodies task writes, so two tasks of the tile run at once.
    let added = named('p', 5, 10);
    let mut design = repo.read("design/items.fair");
    for node in &added {
        let _ = writeln!(design, "const {node}: int = 0");
    }
    commit_edit(&repo, &[("design/items.fair", &design)]);
    host.poke();
    let nodes = [named('n', 5, 1), added].concat();
    let text = written(&lib, &nodes);
    carry_until(&repo, &backend, &host, &text, &|host| {
        sharing(host).len() > 1
    });
    let [asker, other]: [SessionId; 2] = sharing(&host).try_into().expect("two share a tile");

    let caller = Caller::worker(&asker);
    host.brief(&caller, calls::Brief {}).unwrap();
    let question = common::sent("Which name?");
    let question = host.ask(&caller, calls::Ask { question }).unwrap();
    host.answer(question, "Use the first name.").unwrap();
    let before = common::heard(&host.brief(&caller, calls::Brief {}).unwrap());
    assert!(before.contains("Use the first name."), "{before}");

    let brief = host
        .brief(&Caller::worker(&other), calls::Brief {})
        .unwrap()
        .as_str();
    let dir = worker_dir(&backend, &repo, &other);
    let (rows, _) = answer("bodies", &brief, &dir, &text);
    let taken = host.done_stating(&other, "as briefed", &rows);
    assert_eq!(taken.unwrap(), Taken::default());

    let after = common::heard(&host.brief(&caller, calls::Brief {}).unwrap());
    assert!(after.contains("Use the first name."), "{after}");
}

#[test]
fn a_limited_host_owes_no_compile_of_a_consumer_it_leaves_out_and_runs_the_projects_checks() {
    let backend = FakeBackend::new();
    let repo = Repo::init(
        "limited-consumer",
        "# fair 1.0\ndeliver.check layout { program = \"cargo\", args = [\"fmt\", \"--all\"] }\n",
        &[
            (
                "design/shared/shared.fair",
                "# fair\nvia deliver.code { path = \"../crates/shared\" }\npub enum shade = red | blue\n",
            ),
            (
                "crates/shared/Cargo.toml",
                "[package]\nname = \"shared\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            (
                "design/consumer/consumer.fair",
                "# fair\nvia deliver.code { path = \"../crates/consumer\" }\nrecord swatch { name: text }\n",
            ),
            (
                "crates/consumer/Cargo.toml",
                "[package]\nname = \"consumer\"\nversion = \"0.1.0\"\n\n[dependencies]\nshared = { path = \"../shared\" }\n\n[workspace]\n",
            ),
            ("crates/consumer/src/lib.rs", "pub fn old() {}\n"),
        ],
    );
    let formatted = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&formatted);
    let runner = CannedCargo::ending(move |call| {
        if call.is("fmt") {
            counted.fetch_add(1, Ordering::SeqCst);
        }
        call.runs_in("crates/consumer")
            .then(|| call.failed("error: the consumer does not build\n"))
    });
    let mut options = common::options(backend.index(), false);
    options.check_runner = runner;
    let host = common::background_on(&repo.0, &backend, options, &["shared"]);
    let host = TestHost::new(host.unwrap(), &repo.0);
    let code = "pub enum Shade {\n    Red,\n    Blue,\n}\n";
    let (_, carried) = drive_crate(
        &host,
        &repo,
        &backend,
        "crates/shared",
        code,
        "shade\tsrc/lib.rs\tShade\tcarries\n",
    );
    carried.unwrap();
    carry(&repo, &backend, &host);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(formatted.load(Ordering::SeqCst) > 0);
}

#[test]
fn a_limited_land_keeps_an_output_that_passes_to_a_deliverable_it_leaves_out() {
    let backend = FakeBackend::new();
    let shade = "pub enum shade = red | blue\n";
    let shared = format!("# fair\nvia deliver.code {{ path = \"../crates/shared\" }}\n{shade}");
    let repo = Repo::init(
        "limited-passed",
        "# fair 1.0\n",
        &[
            ("design/shared/shared.fair", &shared),
            (
                "crates/shared/Cargo.toml",
                "[package]\nname = \"shared\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            (
                "design/other/other.fair",
                "# fair\nvia deliver.code { path = \"../crates/other\" }\n",
            ),
            (
                "crates/other/Cargo.toml",
                "[package]\nname = \"other\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
        ],
    );
    let host = repo.start(&backend);
    let code = "pub enum Shade {\n    Red,\n    Blue,\n}\n";
    let (_, carried) = drive_crate(
        &host,
        &repo,
        &backend,
        "crates/shared",
        code,
        "shade\tsrc/lib.rs\tShade\tcarries\n",
    );
    carried.unwrap();
    carry(&repo, &backend, &host);
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = common::background_on(
        &repo.0,
        &backend,
        common::options(backend.index(), false),
        &["other"],
    );
    let host = TestHost::new(host.unwrap(), &repo.0);
    // The crate passes to a new declaration, which the host leaves out.
    repo.write("design/shared/shared.fair", &format!("# fair\n{shade}"));
    repo.write(
        "design/taken/taken.fair",
        "# fair\nvia deliver.code { path = \"../crates/shared\" }\n",
    );
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Move the declaration"]);
    host.poke();
    carry(&repo, &backend, &host);
    assert!(
        repo.git(&["show", "HEAD:crates/shared/src/lib.rs"])
            .contains("Shade")
    );
}

#[test]
fn a_limited_land_removes_a_dropped_crate_that_a_left_out_workspace_holds() {
    let backend = FakeBackend::new();
    let shade = "pub enum shade = red | blue\n";
    let shared = format!("# fair\nvia deliver.code {{ path = \"../crates/shared\" }}\n{shade}");
    let repo = Repo::init(
        "limited-dropped",
        "# fair 1.0\n",
        &[
            (
                "design/all/all.fair",
                "# fair\nvia deliver.workspace { path = \"../crates\" }\n",
            ),
            ("design/shared/shared.fair", &shared),
            (
                "crates/shared/Cargo.toml",
                "[package]\nname = \"shared\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
            (
                "design/other/other.fair",
                "# fair\nvia deliver.code { path = \"../crates/other\" }\n",
            ),
            (
                "crates/other/Cargo.toml",
                "[package]\nname = \"other\"\nversion = \"0.1.0\"\n\n[workspace]\n",
            ),
        ],
    );
    let host = repo.start(&backend);
    let code = "pub enum Shade {\n    Red,\n    Blue,\n}\n";
    let (_, carried) = drive_crate(
        &host,
        &repo,
        &backend,
        "crates/shared",
        code,
        "shade\tsrc/lib.rs\tShade\tcarries\n",
    );
    carried.unwrap();
    carry(&repo, &backend, &host);
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = common::background_on(
        &repo.0,
        &backend,
        common::options(backend.index(), false),
        &["other"],
    );
    let host = TestHost::new(host.unwrap(), &repo.0);
    // The crate's declaration goes, and the workspace left out still holds its folder.
    repo.write("design/shared/shared.fair", &format!("# fair\n{shade}"));
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Drop the declaration"]);
    host.poke();
    carry(&repo, &backend, &host);
    assert_eq!(repo.git(&["ls-files", "crates/shared/src/lib.rs"]), "");
}
