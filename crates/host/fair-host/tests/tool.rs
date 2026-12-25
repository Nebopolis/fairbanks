//! The design tool over a design on disk: an edit follows every name it
//! changes and keeps the keys, and the tile brief restates what a node reads
//! and rests on.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use fair_form::{Format as _, Whole};
use fair_host::{DesignTool, Jobs};
use fair_os::{Disk, Scratch, WholeFile as _};
use fair_protocol::Hosts as _;

const JOBS: &str = "# fair\nrecord pool { held: int, most: int }\nconst quota: int = ? ∈ 1 .. 10\nfn spare(p: pool) → int = p.most - p.held\nfn full(p: pool) = spare(p) > quota\nrule r_spare must then ∀ p ∈ pool · spare(p) ≥ 0\n";

/// The jobs of a runtime that starts nothing, with no target, so the tool reads the design over the engine's kinds and no target adds any.
fn jobs() -> Jobs {
    Jobs::new(Arc::new(fair_agent::Fake::new()), &[]).unwrap()
}

/// A design folder holding `jobs/x.fair` in its stored spelling and the ids
/// table fmt mints, in a scratch directory.
fn design() -> Scratch {
    let dir = Scratch::new().unwrap();
    Disk::make_dir(&dir.path().join("jobs")).unwrap();
    (dir.path()
        .join("jobs/x.fair")
        .write_whole(&Whole(JOBS.to_owned())))
    .unwrap();
    let folder = fair_project::Folder::read(dir.path(), &jobs().opening().unwrap()).unwrap();
    folder.fmt().unwrap().unwrap().write(dir.path()).unwrap();
    dir
}

/// The text of `bytes`, which the tool printed, as the test compares it.
fn text(bytes: &[u8]) -> String {
    Whole::read_bytes(bytes).unwrap().0
}

/// The text of the file at `path`, which the tool wrote.
fn written(path: &Path) -> String {
    Disk::read::<Whole>(path)
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0
}

/// What the tool prints for `op` and `words` over `dir`, and whether it answered.
fn tool(dir: &Path, op: &str, words: &[&str]) -> (bool, String) {
    use clap::{FromArgMatches as _, Subcommand as _};
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = DesignTool::augment_subcommands(clap::Command::new("design"));
    let all = [OsStr::new("design"), OsStr::new(op), dir.as_os_str()]
        .into_iter()
        .chain(words.iter().map(OsStr::new));
    let matches = args
        .try_get_matches_from(all)
        .expect("a request of the tool");
    let ok = (jobs().design_tool(
        DesignTool::from_arg_matches(&matches).unwrap(),
        &mut out,
        &mut err,
    ))
    .unwrap();
    out.extend(err);
    (ok, text(&out))
}

/// The key `show` heads the node `name` with.
fn key(dir: &Path, name: &str) -> String {
    let (_, shown) = tool(dir, "show", &[name]);
    let head = shown.lines().next().unwrap_or_default();
    head.split_whitespace()
        .nth(2)
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn a_rename_rewrites_every_name_and_the_node_keeps_its_key() {
    let dir = design();
    let path = dir.path();
    let before = key(path, "jobs.spare");
    assert_eq!(before.len(), 8, "{before}");
    let (_, reach) = tool(path, "reach", &["rename", "jobs.spare", "room"]);
    assert!(reach.contains("reaches rule jobs.r_spare"), "{reach}");
    // No row ties the design to code, and the answer says so.
    assert!(reach.contains("\nno code: "), "{reach}");
    let (ok, printed) = tool(path, "rename", &["jobs.spare", "room"]);
    assert!(ok, "{printed}");
    let text = written(&path.join("jobs/x.fair"));
    assert!(!text.contains("spare("), "{text}");
    assert_eq!(text.matches("room").count(), 3, "{text}");
    assert_eq!(key(path, "jobs.room"), before);
}

#[test]
fn a_reach_or_a_compare_of_an_edit_that_is_refused_does_not_pass() {
    let dir = design();
    let path = dir.path();
    let sound = ["rename", "jobs.spare", "room"];
    let refused = ["resolve", "jobs.quota", "true"];
    let unread = ["rename", "jobs.nope", "room"];
    for (op, words, stands) in [
        ("reach", sound.to_vec(), true),
        ("reach", refused.to_vec(), false),
        ("compare", [&sound[..], &["--or"], &sound].concat(), true),
        ("compare", [&sound[..], &["--or"], &refused].concat(), false),
        ("compare", [&sound[..], &["--or"], &unread].concat(), false),
    ] {
        let (ok, printed) = tool(path, op, &words);
        assert_eq!(ok, stands, "{op} {words:?}: {printed}");
    }
}

#[test]
fn resolving_a_hole_const_inlines_its_value_and_removes_it() {
    let dir = design();
    let path = dir.path();
    let (ok, printed) = tool(path, "resolve", &["jobs.quota", "4"]);
    assert!(ok, "{printed}");
    let text = written(&path.join("jobs/x.fair"));
    assert!(!text.contains("quota"), "{text}");
    assert!(text.contains("spare(p) > 4"), "{text}");
}

#[test]
fn the_tile_restates_what_a_node_calls_the_rules_about_it_and_what_it_rests_on() {
    let dir = design();
    let path = dir.path();
    let (ok, tile) = tool(path, "render", &["jobs.full", "--view", "tile"]);
    assert!(ok, "{tile}");
    assert!(
        tile.contains("provisional: rests on jobs.quota (hole)"),
        "{tile}"
    );
    assert!(
        tile.contains("spare = jobs.spare: fn spare(p: pool)"),
        "{tile}"
    );
    let called = tile.split("## what they call and read\n").nth(1);
    let called = called.and_then(|rest| rest.split("\n## ").next());
    assert!(
        called.is_some_and(|called| called
            .lines()
            .any(|line| line.starts_with("jobs.quota jobs/x.fair:3"))),
        "{tile}"
    );
    assert!(
        tile.contains("## types they name\njobs.pool: record pool"),
        "{tile}"
    );
}

#[test]
fn settle_pairs_and_mints_rows_for_doubted_nodes_over_the_cli() {
    let dir = Scratch::new().unwrap();
    let path = dir.path();
    Disk::make_dir(&path.join("a")).unwrap();
    let before = "# fair\nuse std.clock\ninterface Api\n  op A(text) → int\n  op B(text) → int\ncomponent client\ncomponent server\nflow client → server { Api.A }\nflow client → server { Api.B }\n";
    (path.join("a/x.fair").write_whole(&Whole(before.to_owned()))).unwrap();
    let folder = fair_project::Folder::read(path, &jobs().opening().unwrap()).unwrap();
    folder.fmt().unwrap().unwrap().write(path).unwrap();
    let ids = written(&path.join("meta/ids.tsv"));
    let flow_keys: Vec<String> = ids
        .lines()
        .filter_map(|line| {
            let mut cells = line.split('\t');
            let id = cells.next()?;
            let kind = cells.next()?;
            (kind == "flow").then(|| id.to_owned())
        })
        .collect();
    assert_eq!(flow_keys.len(), 2, "{ids}");

    let after = "# fair\nuse std.clock\ninterface Api\n  op A(text) → int\n  op B(text) → int\ncomponent client\ncomponent server\nflow client → server { Api.A }\n  via clock.limit { most = 5s }\nflow client → server { Api.B }\n  via clock.limit { most = 5s }\n";
    (path.join("a/x.fair").write_whole(&Whole(after.to_owned()))).unwrap();

    // Mint a fresh row for flow 1 (line 8), leaving flow 2 in doubt beside both old rows.
    let (ok, printed) = tool(path, "settle", &["a/x.fair:8", "fresh"]);
    assert!(ok, "{printed}");
    assert!(printed.contains("meta/ids.tsv"), "{printed}");

    // Pair flow 2 (line 10) with the second old row key.
    let (ok, printed) = tool(path, "settle", &["a/x.fair:10", &flow_keys[1]]);
    assert!(ok, "{printed}");
    let settled_ids = written(&path.join("meta/ids.tsv"));
    assert!(settled_ids.contains(&flow_keys[1]), "{settled_ids}");
    assert!(!settled_ids.contains(&flow_keys[0]), "{settled_ids}");
    let flow_count = settled_ids
        .lines()
        .filter(|line| line.split('\t').nth(1) == Some("flow"))
        .count();
    assert_eq!(flow_count, 2, "{settled_ids}");

    // Settling again once resolved is refused.
    let (ok, refused) = tool(path, "settle", &["a/x.fair:10", "fresh"]);
    assert!(!ok, "{refused}");
}

/// Makes `dir` the top of an empty repository.
fn repository(dir: &Path) {
    let git = dir.join(".git");
    Disk::make_dir(&git.join("objects")).unwrap();
    Disk::make_dir(&git.join("refs")).unwrap();
    (git.join("HEAD")
        .write_whole(&Whole("ref: refs/heads/main\n".to_owned())))
    .unwrap();
}

/// A session's check reads the project it stands in below its host's top, which a checkout of its own under the top is not.
#[test]
fn a_check_below_the_top_reads_the_project_that_holds_the_folder() {
    let top = Scratch::new().unwrap();
    repository(top.path());
    let project = top.path().join("lib");
    Disk::make_dir(&project.join("design")).unwrap();
    Disk::make_dir(&project.join("src")).unwrap();
    let file = project.join("design/x.fair");
    file.write_whole(&Whole(JOBS.to_owned())).unwrap();
    let root = Disk::real(top.path());
    let call = fair_run::CheckCall::read("design", Vec::new()).unwrap();
    let below = |dir: &Path| jobs().check_below(&root, dir, &call).unwrap().is_some();
    assert!(!below(&root));
    assert!(below(&project));
    assert!(below(&project.join("src")));
    let declared = fair_run::CheckCall::read("test", Vec::new()).unwrap();
    assert!(jobs().check_below(&root, &project, &declared).is_err());
    repository(&project);
    assert!(!below(&project));
}
