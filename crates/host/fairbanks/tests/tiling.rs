//! End-to-end tests for BP-4 (`skeleton` `places` consolidation with zero `module_map` wake cycle)
//! and BP-5 (coupling-aware hierarchical `ROOM = 8` tiling for 16-module and 30-module crates,
//! plus byte-for-byte determinism) driven through the real `fair-target-code` + `fair-carry` +
//! `fair-schedule` + `fair-tiles` stack via `TestHost`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{FakeBackend, Plain as _, Shows as _, Spelled as _, TestHost};
use fair_agent::SessionId;
use fair_os::Disk;
use fair_project::{StatedTie, StatedTies};
use fair_protocol::calls;
use fair_protocol::{Caller, Service};
use fair_ties::{CodeRole, TieRole};

const MANIFEST: &str =
    "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n";

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "fair-host-tiling-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = Disk::remove_dir(&dir);
        Disk::make_dir(&dir).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "--quiet", "-b", "main"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        for (path, text) in files {
            common::write_design(&repo.0, path, text);
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "--quiet", "-m", "Start"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        common::git_in(&self.0, args)
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        let options = common::options(backend.index(), false);
        let host = common::background_as(&self.0, "", backend, options);
        TestHost::new(host.unwrap(), &self.0)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = Disk::remove_dir(&self.0);
    }
}

/// Extracts every file listed as a writable bodies unit (`- `<path>`, from its copy ...`) from a brief.
fn bodies_files_from_brief(brief: &str) -> Vec<String> {
    let mut files = Vec::new();
    for line in brief.lines() {
        if !line.contains(", from its copy ") {
            continue;
        }
        let Some(rest) = line.strip_prefix("- `") else {
            continue;
        };
        let Some(end) = rest.find('`') else {
            continue;
        };
        files.push(rest[..end].to_owned());
    }
    files
}

/// Drives a forced `bodies` run over an already-adopted crate and returns every `bodies` tile in
/// execution order as `(tile_key, files_in_tile)`.
fn collect_bodies_tiles(name: &str, files: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
    let repo = Repo::new(name, files);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    // Wait until initial import settles (all existing files adopted with zero workers).
    assert_eq!(
        host.status(calls::Status {}).slot.change,
        None,
        "initial import should adopt existing files cleanly"
    );

    host.run(&["bodies".to_owned()], &[], None)
        .expect("bodies run starts");
    host.poke();
    host.arc().drained();

    let mut tiles: Vec<(String, Vec<String>)> = Vec::new();
    for _ in 0..80 {
        host.arc().drained();
        let busy: Vec<SessionId> = host
            .status(calls::Status {})
            .crew
            .into_iter()
            .filter(|w| w.task.is_some())
            .map(|w| w.session)
            .collect();
        if busy.is_empty() {
            break;
        }
        for id in busy {
            let shown = host.worker_shown(&id.to_string()).unwrap();
            let tile_key = shown
                .tile
                .as_ref()
                .expect("bodies worker holds a tile")
                .to_string();
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            if tile_key.contains("-bodies-") {
                let tile_files = bodies_files_from_brief(&brief);
                tiles.push((tile_key, tile_files));
            } else {
                assert!(
                    tile_key.contains("-comments-"),
                    "unexpected tile layer during forced bodies run: {tile_key}"
                );
            }
            host.done_stating(&id, "no-op verify", "")
                .expect("forced bodies tile accepts");
        }
    }
    assert_eq!(
        host.status(calls::Status {}).slot.change,
        None,
        "forced bodies run must settle cleanly"
    );
    tiles
}

/// Builds a 16-module crate matching `fair-ties`'s directory and import structure.
fn fair_ties_16_module_files() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "design/project.fair",
            "# fair 1.0\nvia deliver.code { path = \"..\" }\npub record Anchor { id: int }\n",
        ),
        ("Cargo.toml", MANIFEST),
        (
            "src/lib.rs",
            "mod codes;\nmod declared;\nmod error;\nmod follow;\nmod role;\nmod ties;\npub struct Anchor { pub id: i64 }\n",
        ),
        ("src/codes.rs", "pub const C: u32 = 1;\n"),
        ("src/error.rs", "pub struct Err;\n"),
        ("src/role.rs", "pub struct TieRole;\n"),
        (
            "src/declared.rs",
            "use crate::error::Err;\npub struct Decl(pub Err);\n",
        ),
        (
            "src/follow.rs",
            "use crate::ties::table::TiesTable;\nuse crate::ties::row::Row;\npub fn follow(_t: &TiesTable, _r: &Row) {}\n",
        ),
        (
            "src/ties/mod.rs",
            "pub mod at;\npub mod merge;\npub mod paths;\npub mod placed;\npub mod resolve;\npub mod row;\npub mod stamp;\npub mod table;\npub mod write;\npub struct ModAnchor;\n",
        ),
        ("src/ties/paths.rs", "pub struct Paths;\n"),
        ("src/ties/placed.rs", "pub struct Placed;\n"),
        ("src/ties/stamp.rs", "pub struct Stamp;\n"),
        (
            "src/ties/row.rs",
            "use crate::role::TieRole;\npub struct Row(pub TieRole);\n",
        ),
        (
            "src/ties/table.rs",
            "use super::row::Row;\npub struct TiesTable(pub Row);\n",
        ),
        (
            "src/ties/merge.rs",
            "use super::row::Row;\nuse super::table::TiesTable;\npub fn merge(_a: &TiesTable, _b: &Row) {}\n",
        ),
        (
            "src/ties/write.rs",
            "use super::row::Row;\nuse super::table::TiesTable;\npub fn write(_t: &TiesTable, _r: &Row) {}\n",
        ),
        (
            "src/ties/at.rs",
            "use super::paths::Paths;\nuse super::row::Row;\nuse super::table::TiesTable;\npub struct TiesAt(pub Paths, pub Row, pub TiesTable);\n",
        ),
        (
            "src/ties/resolve.rs",
            "use super::at::TiesAt;\nuse super::placed::Placed;\nuse super::row::Row;\npub fn resolve(_a: &TiesAt, _p: &Placed, _r: &Row) {}\n",
        ),
    ]
}

#[test]
fn fair_ties_shaped_16_module_crate_cuts_into_multiple_bodies_tiles_keeping_core_together() {
    let files = fair_ties_16_module_files();
    let tiles_a = collect_bodies_tiles("ties-16-a", &files);
    let tiles_b = collect_bodies_tiles("ties-16-b", &files);

    // Determinism: identical inputs produce byte-for-byte identical tile cuts (keys + files).
    assert_eq!(
        tiles_a, tiles_b,
        "tile cuts must be byte-for-byte identical across repeated runs"
    );

    // Multi-tile execution active at ROOM = 8: 16 modules + Cargo.toml = 17 units => >= 3 tiles.
    assert!(
        tiles_a.len() >= 2,
        "16-module crate must produce >= 2 bodies tiles at ROOM=8: {tiles_a:#?}"
    );
    for (key, tile_files) in &tiles_a {
        assert!(
            tile_files.len() <= 8,
            "tile {key} exceeds ROOM=8 with {} files: {tile_files:?}",
            tile_files.len()
        );
    }

    // Tightly coupled core (`ties/row.rs`, `ties/table.rs`, `ties/merge.rs`) must land in the SAME tile.
    let tile_of = |path: &str| -> usize {
        tiles_a
            .iter()
            .position(|(_, fs)| fs.iter().any(|f| f == path))
            .unwrap_or_else(|| panic!("{path} missing from bodies tiles: {tiles_a:#?}"))
    };
    assert_eq!(
        tile_of("src/ties/row.rs"),
        tile_of("src/ties/table.rs"),
        "src/ties/row.rs and src/ties/table.rs must share a tile: {tiles_a:#?}"
    );
    assert_eq!(
        tile_of("src/ties/row.rs"),
        tile_of("src/ties/merge.rs"),
        "src/ties/row.rs and src/ties/merge.rs must share a tile: {tiles_a:#?}"
    );

    // Crate root `src/lib.rs` must be in the last tile.
    let lib_tile = tile_of("src/lib.rs");
    assert_eq!(
        lib_tile,
        tiles_a.len() - 1,
        "src/lib.rs must be in the last tile (expected {}, got {}): {tiles_a:#?}",
        tiles_a.len() - 1,
        lib_tile
    );
}

fn thirty_module_files() -> Vec<(String, String)> {
    let mut owned: Vec<(String, String)> = vec![
        (
            "design/project.fair".to_owned(),
            "# fair 1.0\nvia deliver.code { path = \"..\" }\npub record Root { id: int }\n"
                .to_owned(),
        ),
        ("Cargo.toml".to_owned(), MANIFEST.to_owned()),
    ];
    let mut lib_src = String::from("mod sub;\n");
    for idx in 1..=17 {
        let _ = writeln!(lib_src, "mod top_{idx:02};");
        owned.push((
            format!("src/top_{idx:02}.rs"),
            format!("pub struct Top{idx:02};\n"),
        ));
    }
    lib_src.push_str("pub struct Root { pub id: i64 }\n");
    owned.push(("src/lib.rs".to_owned(), lib_src));
    owned.push((
        "src/sub/mod.rs".to_owned(),
        "pub mod alpha;\npub mod beta;\npub mod core_a;\npub mod core_b;\npub mod core_c;\npub mod delta;\npub mod epsilon;\npub mod gamma;\npub mod iota;\npub mod theta;\npub mod zeta;\npub struct SubMod;\n".to_owned(),
    ));
    for (name, ty) in [
        ("alpha", "AlphaItem"),
        ("beta", "BetaItem"),
        ("delta", "DeltaItem"),
        ("epsilon", "EpsilonItem"),
        ("gamma", "GammaItem"),
        ("iota", "IotaItem"),
        ("theta", "ThetaItem"),
        ("zeta", "ZetaItem"),
    ] {
        owned.push((format!("src/sub/{name}.rs"), format!("pub struct {ty};\n")));
    }
    owned.push((
        "src/sub/core_a.rs".to_owned(),
        "use super::core_b::CoreB;\npub struct CoreA(pub Option<Box<CoreB>>);\n".to_owned(),
    ));
    owned.push((
        "src/sub/core_b.rs".to_owned(),
        "use super::core_a::CoreA;\npub struct CoreB(pub Option<Box<CoreA>>);\n".to_owned(),
    ));
    owned.push((
        "src/sub/core_c.rs".to_owned(),
        "use super::core_a::CoreA;\nuse super::core_b::CoreB;\npub struct CoreC(pub CoreA, pub CoreB);\n".to_owned(),
    ));
    owned
}

#[test]
fn thirty_module_crate_with_twelve_module_submodule_cuts_within_room_deterministically() {
    let owned = thirty_module_files();
    let refs: Vec<(&str, &str)> = owned
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let tiles_a = collect_bodies_tiles("thirty-a", &refs);
    let tiles_b = collect_bodies_tiles("thirty-b", &refs);
    assert_eq!(
        tiles_a, tiles_b,
        "30-module tile cuts must be byte-for-byte deterministic"
    );

    assert!(
        tiles_a.len() >= 4,
        "30-module crate (+Cargo.toml = 31 units) must cut into >= 4 tiles at ROOM=8: {tiles_a:#?}"
    );
    let mut all_files = Vec::new();
    for (key, tile_files) in &tiles_a {
        assert!(
            tile_files.len() <= 8,
            "tile {key} exceeds ROOM=8 with {} files: {tile_files:?}",
            tile_files.len()
        );
        all_files.extend(tile_files.iter().cloned());
    }
    assert_eq!(all_files.len(), 31, "all 30 modules + Cargo.toml covered");

    let tile_of = |path: &str| -> usize {
        tiles_a
            .iter()
            .position(|(_, fs)| fs.iter().any(|f| f == path))
            .unwrap_or_else(|| panic!("{path} missing from bodies tiles: {tiles_a:#?}"))
    };
    assert_eq!(tile_of("src/sub/core_a.rs"), tile_of("src/sub/core_b.rs"));
    assert_eq!(tile_of("src/sub/core_a.rs"), tile_of("src/sub/core_c.rs"));
    assert_eq!(tile_of("src/lib.rs"), tiles_a.len() - 1);
}

fn active_workers(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Vec<(SessionId, PathBuf)> {
    common::workers_of(host, backend, layer)
        .into_iter()
        .filter(|(id, _)| {
            host.status(calls::Status {})
                .crew
                .iter()
                .any(|w| w.session == *id && w.task.is_some())
        })
        .map(|(id, launch)| (id, backend.worktree(&repo.0, launch.name())))
        .collect()
}

fn drive_relocation_skeleton(host: &TestHost, repo: &Repo, backend: &FakeBackend) -> bool {
    let mut relocated = false;
    for _ in 0..10 {
        host.arc().drained();
        let workers = active_workers(host, repo, backend, "skeleton");
        if workers.is_empty() {
            break;
        }
        for (id, dir) in workers {
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            let mut copy_paths: BTreeMap<String, String> = BTreeMap::new();
            for line in brief.lines().filter(|l| l.contains(", the copy of ")) {
                let copy = line.split('`').nth(1).unwrap().to_owned();
                let target = line.split('`').nth(3).unwrap().to_owned();
                copy_paths.insert(target, copy);
            }
            for (target, copy) in &copy_paths {
                let text = match target.as_str() {
                    "src/lib.rs" => {
                        "pub mod alpha;\npub mod beta;\npub struct Root { pub v: i64 }\n"
                    }
                    "src/alpha.rs" => {
                        "pub struct Alpha { pub id: i64 }\npub fn make_alpha(id: i64) -> Alpha { todo!() }\n"
                    }
                    "src/beta.rs" => "pub struct Beta { pub flag: bool }\n",
                    "Cargo.toml" => MANIFEST,
                    other => panic!("unexpected skeleton target: {other}"),
                };
                let full = dir.join(copy);
                Disk::make_dir(full.parent().unwrap()).unwrap();
                common::write(&full, text);
            }
            let ties = if !relocated
                && copy_paths.contains_key("src/alpha.rs")
                && copy_paths.contains_key("src/beta.rs")
            {
                relocated = true;
                StatedTies {
                    add: vec![StatedTie {
                        node: "make_alpha".parse().unwrap(),
                        place: Some("src/alpha.rs".parse().unwrap()),
                        item: None,
                        role: TieRole::code(CodeRole::PLACES),
                        reason: None,
                    }],
                    remove: vec![StatedTie {
                        node: "make_alpha".parse().unwrap(),
                        place: Some("src/beta.rs".parse().unwrap()),
                        item: None,
                        role: TieRole::code(CodeRole::PLACES),
                        reason: None,
                    }],
                }
            } else {
                StatedTies::default()
            };
            host.done_tying(&id, "consolidated skeleton", &ties)
                .expect("skeleton accepted");
        }
    }
    relocated
}

fn drive_relocation_bodies(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    for _ in 0..20 {
        host.arc().drained();
        let workers = active_workers(host, repo, backend, "bodies");
        if workers.is_empty() {
            break;
        }
        for (id, dir) in workers {
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            for file in bodies_files_from_brief(&brief) {
                let text = match file.as_str() {
                    "src/lib.rs" => {
                        "pub mod alpha;\npub mod beta;\npub struct Root { pub v: i64 }\n"
                    }
                    "src/alpha.rs" => {
                        "pub struct Alpha { pub id: i64 }\npub fn make_alpha(id: i64) -> Alpha { Alpha { id } }\n"
                    }
                    "src/beta.rs" => "pub struct Beta { pub flag: bool }\n",
                    "Cargo.toml" => MANIFEST,
                    other => panic!("unexpected bodies target: {other}"),
                };
                let full = dir.join(&file);
                Disk::make_dir(full.parent().unwrap()).unwrap();
                common::write(&full, text);
            }
            host.done_stating(&id, "wrote bodies", "")
                .expect("bodies accepted");
        }
    }
}

#[test]
fn real_code_target_skeleton_relocation_wakes_bodies_with_zero_module_map_cycle() {
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub record Root { v: int }
pub record Alpha { id: int }
pub fn make_alpha(id: int) → Alpha = Alpha { id = id }
pub record Beta { flag: bool }
";
    let repo = Repo::new("reloc-code", &[("design/project.fair", design)]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();

    let change_id = host
        .status(calls::Status {})
        .slot
        .change
        .expect("cold start opens a change")
        .id;

    let map_id = common::workers_of(&host, &backend, "module_map")
        .into_iter()
        .next()
        .expect("module_map worker")
        .0;
    let _ = host
        .brief(&Caller::worker(&map_id), calls::Brief {})
        .unwrap();
    host.done_stating(
        &map_id,
        "initial placement",
        "Root\tsrc/lib.rs\nAlpha\tsrc/alpha.rs\nmake_alpha\tsrc/beta.rs\nBeta\tsrc/beta.rs\n",
    )
    .expect("module_map accepted");
    host.arc().drained();

    assert!(
        drive_relocation_skeleton(&host, &repo, &backend),
        "skeleton must have relocated make_alpha from src/beta.rs to src/alpha.rs"
    );

    let (shown, _) = host.change_shown(&change_id.spelled()).unwrap();
    let map_tasks = shown
        .tasks
        .iter()
        .filter(|t| common::layer_of(&t.stage) == "module_map")
        .count();
    assert_eq!(
        map_tasks, 1,
        "skeleton relocating a places row must NOT wake module_map: {:?}",
        shown.tasks
    );

    drive_relocation_bodies(&host, &repo, &backend);
    drive_comments(&host, &repo, &backend);
    assert_eq!(
        host.status(calls::Status {}).slot.change,
        None,
        "change must settle cleanly with zero module_map <-> skeleton wake cycle"
    );
    let ties = common::text_of(repo.0.join("design/meta/ties.tsv")).unwrap();
    let make_alpha_id = common::id_of(&repo.0, "make_alpha");
    assert!(
        ties.lines().any(|line| {
            line.starts_with(&make_alpha_id) && line.contains(":src/alpha.rs\t\tplaces")
        }),
        "make_alpha must be placed in src/alpha.rs after landing:\n{ties}"
    );
    assert!(
        !ties.lines().any(|line| {
            line.starts_with(&make_alpha_id) && line.contains(":src/beta.rs\t\tplaces")
        }),
        "old src/beta.rs places row must be gone:\n{ties}"
    );
}

fn drain_forced_bodies(host: &TestHost) -> Vec<(String, Vec<String>)> {
    host.run(&["bodies".to_owned()], &[], None)
        .expect("bodies run starts");
    host.poke();
    host.arc().drained();
    let mut tiles: Vec<(String, Vec<String>)> = Vec::new();
    for _ in 0..80 {
        host.arc().drained();
        let busy: Vec<SessionId> = host
            .status(calls::Status {})
            .crew
            .into_iter()
            .filter(|w| w.task.is_some())
            .map(|w| w.session)
            .collect();
        if busy.is_empty() {
            break;
        }
        for id in busy {
            let shown = host.worker_shown(&id.to_string()).unwrap();
            let tile_key = shown.tile.as_ref().expect("tile").to_string();
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            if tile_key.contains("-bodies-") {
                tiles.push((tile_key, bodies_files_from_brief(&brief)));
            } else {
                assert!(
                    tile_key.contains("-comments-"),
                    "unexpected tile layer during forced bodies run: {tile_key}"
                );
            }
            host.done_stating(&id, "no-op verify", "")
                .expect("forced bodies tile accepts");
        }
    }
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    tiles
}

#[test]
fn standing_tiles_survive_sibling_import_change_that_shifts_cluster_min_leaf() {
    let files = fair_ties_16_module_files();
    let repo = Repo::new("standing-shift", &files);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // 1. First forced bodies run establishes standing tiles (`SettledTile`s) over the 16-module crate.
    let first_tiles = drain_forced_bodies(&host);
    assert!(
        first_tiles.len() >= 2,
        "expected >= 2 tiles: {first_tiles:#?}"
    );
    let first_sets: Vec<std::collections::BTreeSet<String>> = first_tiles
        .iter()
        .map(|(_, fs)| fs.iter().cloned().collect())
        .collect();

    // 2. Change 1 sibling file's imports (`src/ties/at.rs` adds private coupling to `row` and
    //    `table`, shifting the transparent coupling group's membership / minimum leaf to `at.rs`
    //    without altering any public item signature).
    common::write(
        repo.0.join("src/ties/at.rs"),
        "use super::paths::Paths;\nuse super::row::Row;\nuse super::table::TiesTable;\npub struct TiesAt(pub Paths, pub Row, pub TiesTable);\nfn _extra_couple(_r: &Row, _t: &TiesTable, _m: fn(&TiesTable, &Row)) { let _ = super::merge::merge; }\n",
    );
    repo.git(&["add", "src/ties/at.rs"]);
    repo.git(&["commit", "--quiet", "-m", "Edit at.rs private imports"]);
    host.poke();
    host.arc().drained();
    // Complete any carry triggered by the hand-edit if needed.
    while host.status(calls::Status {}).slot.change.is_some() {
        let busy: Vec<SessionId> = host
            .status(calls::Status {})
            .crew
            .into_iter()
            .filter(|w| w.task.is_some())
            .map(|w| w.session)
            .collect();
        if busy.is_empty() {
            break;
        }
        for id in busy {
            let _ = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
            host.done_stating(&id, "as briefed", "").unwrap();
        }
        host.arc().drained();
    }

    // 3. Second forced bodies run MUST preserve the exact same standing tile membership (zero dropped
    //    settled leaves and zero gratuitous recutting).
    let second_tiles = drain_forced_bodies(&host);
    let second_sets: Vec<std::collections::BTreeSet<String>> = second_tiles
        .iter()
        .map(|(_, fs)| fs.iter().cloned().collect())
        .collect();
    assert_eq!(
        second_sets.len(),
        first_sets.len(),
        "standing tile count must be preserved after sibling import change:\nfirst={first_tiles:#?}\nsecond={second_tiles:#?}"
    );
    assert_eq!(
        second_sets, first_sets,
        "standing tile membership must be preserved without dropping settled leaves:\nfirst={first_tiles:#?}\nsecond={second_tiles:#?}"
    );
}

fn setup_empty_bodies_repo() -> (Repo, String, String) {
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub record Root { v: int }
pub record Alpha { id: int }
pub record Temp { flag: bool }
";
    let mut initial: Vec<(String, String)> = vec![
        ("design/project.fair".to_owned(), design.to_owned()),
        ("Cargo.toml".to_owned(), MANIFEST.to_owned()),
        (
            "src/alpha.rs".to_owned(),
            "pub struct Alpha { pub id: i64 }\n".to_owned(),
        ),
    ];
    let mut lib_src = String::from("pub mod alpha;\n");
    for idx in 1..=6 {
        let _ = writeln!(lib_src, "pub mod m{idx:02};");
        initial.push((
            format!("src/m{idx:02}.rs"),
            format!("pub struct M{idx:02};\n"),
        ));
    }
    for idx in 1..=7 {
        let _ = writeln!(lib_src, "pub mod n{idx:02};");
        initial.push((
            format!("src/n{idx:02}.rs"),
            format!("pub struct N{idx:02};\n"),
        ));
    }
    lib_src.push_str("pub struct Root { pub v: i64 }\n");
    initial.push(("src/lib.rs".to_owned(), lib_src.clone()));

    let refs: Vec<(&str, &str)> = initial
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let repo = Repo::new("empty-bodies-tile", &refs);
    let root_id = common::id_of(&repo.0, "Root");
    let alpha_id = common::id_of(&repo.0, "Alpha");
    let temp_id = common::id_of(&repo.0, "Temp");
    let ids = common::text_of(repo.0.join("design/meta/ids.tsv")).unwrap();
    let deliv = ids
        .lines()
        .find(|l| l.split('\t').nth(1) == Some("via"))
        .and_then(|l| l.split('\t').next())
        .unwrap()
        .to_owned();
    let ties = format!(
        "# fair-ties 1\n\
         {root_id}\t{deliv}:src/lib.rs\t\tplaces\tworker\n\
         {root_id}\t{deliv}:src/lib.rs\tRoot\tcarries\tworker\n\
         {alpha_id}\t{deliv}:src/alpha.rs\t\tplaces\tworker\n\
         {alpha_id}\t{deliv}:src/alpha.rs\tAlpha\tcarries\tworker\n\
         {temp_id}\t{deliv}:src/temp.rs\t\tplaces\tworker\n"
    );
    common::write(repo.0.join("design/meta/ties.tsv"), &ties);
    repo.git(&["add", "design/meta/ties.tsv"]);
    repo.git(&["commit", "--quiet", "-m", "Pre-place Temp in src/temp.rs"]);
    (repo, deliv, lib_src)
}

fn drive_empty_temp_skeleton(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    deliv: &str,
    lib_src: &str,
) -> bool {
    let mut relocated = false;
    for _ in 0..10 {
        host.arc().drained();
        let workers = active_workers(host, repo, backend, "skeleton");
        if workers.is_empty() {
            break;
        }
        for (id, dir) in workers {
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            let mut copy_paths: BTreeMap<String, String> = BTreeMap::new();
            for line in brief.lines().filter(|l| l.contains(", the copy of ")) {
                let copy = line.split('`').nth(1).unwrap().to_owned();
                let target = line.split('`').nth(3).unwrap().to_owned();
                copy_paths.insert(target, copy);
            }
            for (target, copy) in &copy_paths {
                if target == "src/temp.rs" {
                    continue;
                }
                let text = match target.as_str() {
                    "src/lib.rs" => lib_src,
                    "src/alpha.rs" => {
                        "pub struct Alpha { pub id: i64 }\npub struct Temp { pub flag: bool }\n"
                    }
                    "Cargo.toml" => MANIFEST,
                    other => panic!("unexpected skeleton target: {other}"),
                };
                let full = dir.join(copy);
                Disk::make_dir(full.parent().unwrap()).unwrap();
                common::write(&full, text);
            }
            let ties = if !relocated && copy_paths.contains_key("src/temp.rs") {
                relocated = true;
                let skel_alpha = copy_paths
                    .get("src/alpha.rs")
                    .cloned()
                    .unwrap_or_else(|| format!(".fair/layers/{deliv}/skeleton/src/alpha.rs"));
                let alpha_full = dir.join(skel_alpha);
                Disk::make_dir(alpha_full.parent().unwrap()).unwrap();
                common::write(
                    &alpha_full,
                    "pub struct Alpha { pub id: i64 }\npub struct Temp { pub flag: bool }\n",
                );
                StatedTies {
                    add: vec![StatedTie {
                        node: "Temp".parse().unwrap(),
                        place: Some("src/alpha.rs".parse().unwrap()),
                        item: None,
                        role: TieRole::code(CodeRole::PLACES),
                        reason: None,
                    }],
                    remove: vec![StatedTie {
                        node: "Temp".parse().unwrap(),
                        place: Some("src/temp.rs".parse().unwrap()),
                        item: None,
                        role: TieRole::code(CodeRole::PLACES),
                        reason: None,
                    }],
                }
            } else {
                StatedTies::default()
            };
            host.done_tying(&id, "consolidate temp into alpha", &ties)
                .expect("skeleton accepted");
        }
    }
    relocated
}

#[test]
fn skeleton_emptying_waiting_bodies_module_skips_empty_bodies_worker() {
    // Tile 0: Cargo.toml + alpha + m01..m06 (8); Tile 1: n01..n07 + temp (8, ONLY `src/temp.rs`
    // stale); Tile 2: lib.rs (1). When `skeleton` consolidates `Temp` into `src/alpha.rs` and
    // omits `src/temp.rs`, Tile 1's waiting pre-cut `bodies` task hits `BodiesLayer::no_question`
    // and settles with zero worker launched for Tile 1.
    let (repo, deliv, lib_src) = setup_empty_bodies_repo();
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();

    assert!(
        drive_empty_temp_skeleton(&host, &repo, &backend, &deliv, &lib_src),
        "skeleton must relocate Temp out of src/temp.rs"
    );

    for _ in 0..20 {
        host.arc().drained();
        let workers = active_workers(&host, &repo, &backend, "bodies");
        if workers.is_empty() {
            break;
        }
        for (id, dir) in workers {
            let brief = host
                .brief(&Caller::worker(&id), calls::Brief {})
                .unwrap()
                .as_str();
            assert!(
                !brief.contains("src/temp.rs") && !brief.contains("src/n01.rs"),
                "emptied Tile 1 (src/temp.rs + n01..n07) must be skipped by BodiesLayer::no_question:\n{brief}"
            );
            let files = bodies_files_from_brief(&brief);
            assert!(
                !files.is_empty() || brief.contains("Other files in your tile"),
                "bodies worker must never launch with an empty grant:\n{brief}"
            );
            if files.iter().any(|f| f == "src/alpha.rs") || brief.contains("`src/alpha.rs`") {
                common::write(
                    dir.join("src/alpha.rs"),
                    "pub struct Alpha { pub id: i64 }\npub struct Temp { pub flag: bool }\n",
                );
            }
            host.done_stating(&id, "wrote bodies", "")
                .expect("bodies accepted");
        }
    }
    drive_comments(&host, &repo, &backend);
    assert_eq!(
        host.status(calls::Status {}).slot.change,
        None,
        "change must settle cleanly after emptying src/temp.rs"
    );
}

/// Submits any open `comments` tasks without changing code tokens so host tiling tests settle.
fn drive_comments(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    for _ in 0..20 {
        host.arc().drained();
        let workers = active_workers(host, repo, backend, "comments");
        if workers.is_empty() {
            break;
        }
        for (id, _dir) in workers {
            let _ = host.brief(&Caller::worker(&id), calls::Brief {}).unwrap();
            host.done_stating(&id, "wrote comments", "")
                .expect("comments accepted");
        }
    }
}
