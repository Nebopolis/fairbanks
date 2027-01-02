//! A crate's layers over design folders, through the engine's face of the layer contract: the units each stage states and where it writes, the import's stubbed tree in the skeleton's own part, the manifest the two derives write in turn, and the crate's own finding.

#![allow(clippy::expect_used, reason = "test helpers fail loudly")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_base::{
    Cell, DesignFile, DesignPath, FilesAs as _, InDeliverable, NodeKey, RepoEntry, RepoPath,
    SentWords,
};
use fair_form::Whole;
use fair_lang::{Design, DesignFiles, LayerName};
use fair_layer::engine::{EditBlobs, InUse, Made, StageAt, StatedUnit};
use fair_layer::{ChangedFiles, Direction, Target, TaskFacts, Unit, UnitKey};
use fair_os::{Processes, Run, Runner as _, WholeFile as _};
use fair_project::{
    Departures, Folder, GitCaller, Identity, Opening, ProjectAt, Repository, StatedTie, StatedTies,
    Submitted,
};
use fair_target_code::Code;
use fair_ties::{CodeRole, Place, Recorder, Tie, TieRole, TieRows as _};

/// A crate at the repository's top, with a function and a record.
const CRATE: &str = "# fair 1.0\nvia deliver.code { path = \"..\" }\npub fn next_item(n: int) → int = n + 1\npub record job_spec { id: int }\n";
/// The crate's code.
const LIB: &str = "pub fn next_item(n: i64) -> i64 {\n    n + 1\n}\n\npub struct JobSpec {\n    pub id: i64,\n}\n";
/// The crate's manifest.
const MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

/// The language over the code target's kinds.
fn opening() -> Opening {
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let caller = GitCaller {
        mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_CODE_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_mins(1),
    };
    Opening::over(in_use.language().clone(), caller).expect("std loads")
}

/// A folder whose design is `design`, and the ids fmt mints them, and `files` beside it.
fn project(opening: &Opening, design: &[(&str, &str)], files: &[(&str, &str)]) -> fair_os::Scratch {
    let dir = fair_os::Scratch::new().expect("a folder");
    let top = dir.path();
    let write = |path: &str, text: &str| {
        let path = top.join(path);
        fair_os::Disk::make_dir(path.parent().expect("a folder")).expect("the folder");
        path.write_whole(&Whole(text.to_owned())).expect("a file");
    };
    for (name, text) in design {
        write(&format!("design/{name}"), text);
    }
    for (name, text) in files {
        write(name, text);
    }
    let sources: DesignFiles = (design.iter())
        .map(|(name, text)| {
            let path: DesignPath = name.parse().expect("a design path");
            let text = <fair_lang::DesignText as fair_form::Format>::read_bytes(text.as_bytes())
                .expect("design text");
            (DesignFile::fair(path), text)
        })
        .collect();
    let minted = (Design::load(opening.std(), sources))
        .minted(None)
        .expect("fmt");
    let ids = minted
        .files()
        .get(&fair_base::TextFile::Ids)
        .cloned()
        .flatten();
    write(
        "design/meta/ids.tsv",
        &Whole::printed(&ids.expect("fmt mints ids")).0,
    );
    dir
}

/// The project in `dir`.
fn folder(dir: &fair_os::Scratch, opening: &Opening) -> Folder {
    Folder::read(&dir.path().join("design"), opening).expect("the folder reads")
}

/// The stage of `layer` over the first crate of `at`, read through `in_use`, handed to `then`.
fn with_stage<T>(
    in_use: &InUse,
    at: ProjectAt<'_>,
    layer: &str,
    then: impl FnOnce(&dyn StageAt, &ProjectAt<'_>) -> T,
) -> T {
    let revision = in_use.read(at);
    let layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == layer)
        .expect("a layer's name");
    let stage = revision.of_layer(layer).next().expect("the crate's stage");
    then(stage.as_ref(), revision.at())
}

/// The one crate's part of the kept folder in `at`, `.fair/layers/KEY/`.
fn part(at: &ProjectAt<'_>) -> String {
    let krate = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate");
    format!(".fair/layers/{}/", krate.key)
}

/// A path.
fn path(text: &str) -> RepoPath {
    text.parse().expect("a path")
}

/// The units of `stage`.
fn units(stage: &dyn StageAt) -> BTreeMap<UnitKey, std::sync::Arc<Unit>> {
    stage.units().expect("the units read").1.clone()
}

#[test]
fn the_map_places_nodes_the_skeleton_writes_its_own_part_and_the_bodies_wait_on_it() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    let map = with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, _| {
            let noted = stage.noted().expect("the map notes");
            (units(stage), noted.len())
        },
    );
    assert_eq!((map.0.len(), map.1), (2, 2), "two nodes, neither placed");
    let (skeleton, tree) = with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, at| (units(stage), part(at)),
    );
    let lib: UnitKey = "src/lib.rs".parse().expect("a key");
    let copy = path(&format!("{tree}skeleton/src/lib.rs"));
    assert_eq!(
        skeleton[&lib]
            .outputs()
            .iter()
            .map(RepoEntry::as_file)
            .collect::<Vec<_>>(),
        [Some(&copy)]
    );
    let bodies = with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        units(stage)
    });
    assert_eq!(
        bodies[&lib]
            .outputs()
            .iter()
            .map(RepoEntry::as_file)
            .collect::<Vec<_>>(),
        [Some(&path("src/lib.rs"))]
    );
    let skeleton_name = "skeleton".parse::<LayerName>().expect("a layer's name");
    assert_eq!(bodies[&lib].waits_on(), [(skeleton_name, lib.clone())]);
}

#[test]
fn an_import_stubs_the_code_into_the_skeletons_own_part() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, at| {
            let lib: UnitKey = "src/lib.rs".parse().expect("a key");
            let owned = [lib];
            let facts = TaskFacts::made((&owned[..], Direction::Import));
            let mut rows = at.editing();
            let (transforms, _) = stage.steps(Direction::Import);
            let wrote = transforms[0].run(&facts, &mut rows).expect("the import");
            let copy = path(&format!("{}skeleton/src/lib.rs", part(at)));
            let stub = (wrote.files().get(&copy).cloned().flatten()).expect("the copy");
            let Whole(stub) = Whole::printed(&stub);
            assert!(stub.contains("pub fn next_item(n: i64) -> i64"), "{stub}");
            assert!(stub.contains("pub struct JobSpec"), "{stub}");
            assert!(!stub.contains("n + 1"), "{stub}");
            assert_eq!(
                wrote.files().len(),
                1,
                "the import writes its own part alone"
            );
        },
    );
}

#[test]
fn a_crate_and_its_workspace_on_one_folder_write_one_manifest_in_turn() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let top = "# fair 1.0\nvia deliver.workspace { path = \"..\" }\nvia deliver.code { path = \"..\" }\nuse jobs { job }\nfn run(j: job) → int = 1\n";
    let jobs = "# fair\nvia deliver.code { path = \"../jobs\" }\nrecord job { id: int }\n";
    let jobs_manifest = "[package]\nname = \"jobs\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let dir = project(
        &opening,
        &[("project.fair", top), ("jobs/jobs.fair", jobs)],
        &[("Cargo.toml", MANIFEST), ("jobs/Cargo.toml", jobs_manifest)],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let revision = in_use.read(at);
    let wrote = revision.derive().expect("the derives");
    let top = path("Cargo.toml");
    let manifest = (wrote.get(&top).cloned().flatten()).expect("the top manifest");
    let Whole(manifest) = Whole::printed(&manifest);
    assert!(
        manifest.contains("members = [\".\", \"jobs\"]"),
        "{manifest}"
    );
    assert!(
        !manifest.contains("jobs = { path = \"jobs\" }"),
        "crate path dependencies belong to the Rust worker, not Manifests::derive: {manifest}"
    );
    assert!(manifest.starts_with(MANIFEST), "{manifest}");
}

#[test]
fn a_crate_folder_with_files_and_no_manifest_is_a_warning() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(&opening, &[("project.fair", CRATE)], &[("src/lib.rs", LIB)]);
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("the check");
        let checked = at.design().check(stated);
        let codes: Vec<String> = (checked.findings().iter())
            .map(|finding| finding.key().code.to_string())
            .collect();
        assert!(codes.iter().any(|c| c == "code.manifest"), "{codes:?}");
    });
}

#[test]
fn a_registry_dependency_not_named_by_imports_is_a_warning() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let manifest = "\
[package]
name = \"app\"
version = \"0.1.0\"
edition = \"2024\"

[dependencies]
secret = { version = \"1\", registry = \"corp\" }
";
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", manifest), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("the check");
        let checked = at.design().check(stated);
        let codes: Vec<String> = (checked.findings().iter())
            .map(|finding| finding.key().code.to_string())
            .collect();
        assert!(codes.iter().any(|c| c == "code.dependency"), "{codes:?}");
    });
}

#[test]
fn a_registry_dependency_named_by_imports_is_no_warning() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let top = "\
# fair 1.0
via deliver.code { path = \"..\" }
use jobs { job }
use outside.ext_lib { ext_id }
fn run(j: job, id: ext_id) → int = 1
";
    let jobs = "# fair\nvia deliver.code { path = \"../jobs\" }\nrecord job { id: int }\n";
    let ext = "# fair\npub record ext_id { raw: int }\n";
    let jobs_manifest = "[package]\nname = \"jobs\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let app_manifest = "\
[package]
name = \"app\"
version = \"0.1.0\"
edition = \"2024\"

[dependencies]
jobs_alias = { package = \"jobs\", version = \"0.1.0\", registry = \"corp\" }
ext-lib = { version = \"1\", registry = \"corp\" }
";
    let dir = project(
        &opening,
        &[
            ("project.fair", top),
            ("jobs/jobs.fair", jobs),
            ("outside/ext_lib/ext_lib.fair", ext),
        ],
        &[
            ("Cargo.toml", app_manifest),
            ("src/lib.rs", LIB),
            ("jobs/Cargo.toml", jobs_manifest),
        ],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("the check");
        let checked = at.design().check(stated);
        let codes: Vec<String> = (checked.findings().iter())
            .map(|finding| finding.key().code.to_string())
            .collect();
        assert!(!codes.iter().any(|c| c == "code.dependency"), "{codes:?}");
    });
}

#[test]
fn a_malformed_manifest_is_a_finding_and_fails_derive() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let bad = "[package\nname = \"app\"\n";
    let both = "# fair 1.0\nvia deliver.workspace { path = \"..\" }\nvia deliver.code { path = \"..\" }\nrecord item { id: int }\n";
    let dir = project(
        &opening,
        &[("project.fair", both)],
        &[("Cargo.toml", bad), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("the check");
        let checked = at.design().check(stated);
        let codes: Vec<String> = (checked.findings().iter())
            .map(|finding| finding.key().code.to_string())
            .collect();
        assert!(codes.iter().any(|c| c == "code.manifest"), "{codes:?}");
    });
    let revision = in_use.read(read.at().expect("reads"));
    let Err((name, error)) = revision.derive() else {
        panic!("expected malformed Cargo.toml to fail derive");
    };
    assert_eq!(
        name,
        fair_base::fixed!(fair_layer::DeriveName, "a package's manifest")
    );
    assert_eq!(error.file(), Some(&path("Cargo.toml")));
}

#[test]
fn module_map_refuses_places_row_for_non_rust_file() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", LIB),
            ("README.md", "# app\n"),
        ],
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let fn_key = node(at, "next_item");
            let unit: UnitKey = fn_key.to_string().parse().expect("unit key");
            let owned = [unit];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty_paths = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty_paths);
            let bad = Submitted {
                summary: SentWords::default(),
                ties: StatedTies {
                    add: vec![StatedTie {
                        node: "next_item".parse().expect("cell"),
                        place: Some("README.md".parse().expect("cell")),
                        item: None,
                        role: TieRole::code(CodeRole::PLACES),
                        reason: None,
                    }],
                    remove: Vec::new(),
                },
                departures: Departures::default(),
            };
            let mut rows = at.editing();
            let wrote = stage
                .accept(&facts, at.design(), at.files(), changed, &bad, &mut rows)
                .expect("accept runs");
            assert!(
                !wrote.refused().is_empty(),
                "expected README.md places row to be refused"
            );
            assert!(
                rows.rows().next().is_none(),
                "refused row must not be taken"
            );

            let good = Submitted {
                summary: SentWords::default(),
                ties: StatedTies {
                    add: vec![StatedTie {
                        node: "next_item".parse().expect("cell"),
                        place: Some("src/lib.rs".parse().expect("cell")),
                        item: None,
                        role: TieRole::code(CodeRole::PLACES),
                        reason: None,
                    }],
                    remove: Vec::new(),
                },
                departures: Departures::default(),
            };
            let mut rows = at.editing();
            let wrote = stage
                .accept(&facts, at.design(), at.files(), changed, &good, &mut rows)
                .expect("accept runs");
            assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
            assert_eq!(rows.rows().count(), 1);
        },
    );
}

/// Runs `git` in `dir` for tests that pass a repository to a pass stage.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Fixed")
        .env("GIT_AUTHOR_EMAIL", "fixed@example.com")
        .env("GIT_COMMITTER_NAME", "Fixed")
        .env("GIT_COMMITTER_EMAIL", "fixed@example.com");
    let end = Processes
        .wait(Run::new(command, Duration::from_mins(1)))
        .expect("git runs");
    assert!(end.succeeded(), "git {args:?}: {end}");
}

#[test]
fn the_ties_pass_writes_answered_carries_row_asks_unanswered_and_skips_nested_nodes() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub fn next_item(n: int) → int = n + 1
pub record job_spec { id: int }
interface store
  op load(int) → int
";
    // `next_item` is answered by one exact-cased function; `job_spec` has an inexact struct name
    // (`TaskSpec`), so it is asked; `store` is answered by trait `Store`; nested `op load` has a
    // parent and is neither auto-tied nor asked independently.
    let lib = "\
pub fn next_item(n: i64) -> i64 {
    n + 1
}

pub struct TaskSpec {
    pub id: i64,
}

pub trait Store {
    fn load(&self, id: i64) -> i64;
}
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", lib)],
    );
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let fn_key = node(at, "next_item");
        let spec_key = node(at, "job_spec");
        let store_key = node(at, "store");
        let mut rows = at.editing();
        let wrote = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        let carried: BTreeSet<(Option<NodeKey>, TieRole, Option<&str>)> = rows
            .rows()
            .map(|tie| (tie.node(), tie.role(), tie.item().map(Cell::as_str)))
            .collect();
        assert_eq!(
            carried,
            BTreeSet::from([
                (
                    Some(fn_key),
                    TieRole::code(CodeRole::CARRIES),
                    Some("next_item")
                ),
                (
                    Some(store_key),
                    TieRole::code(CodeRole::CARRIES),
                    Some("Store")
                ),
            ])
        );
        let asked: Vec<NodeKey> = wrote.asked().collect();
        assert_eq!(asked, vec![spec_key]);
    });
}

#[test]
fn where_no_verify_covers_the_crate_the_ties_pass_ties_a_rule_to_the_test_of_its_name() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub fn next_item(n: int) → int = n + 1
rule r_next_grows must then ∀ n ∈ int · next_item(n) > n
rule r_next_is_one_more must then ∀ n ∈ int · next_item(n) = n + 1
";
    let test = "#[test]\nfn r_next_grows() {\n    assert!(app::next_item(1) > 1);\n}\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            (
                "src/lib.rs",
                "pub fn next_item(n: i64) -> i64 {\n    n + 1\n}\n",
            ),
            ("tests/grows.rs", test),
        ],
    );
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let grows = node(at, "r_next_grows");
        let one_more = node(at, "r_next_is_one_more");
        let mut rows = at.editing();
        let wrote = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        let tested: Vec<(Option<NodeKey>, Option<&str>)> = (rows.rows())
            .filter(|tie| tie.role().tests())
            .map(|tie| (tie.node(), tie.item().map(Cell::as_str)))
            .collect();
        assert_eq!(tested, vec![(Some(grows), Some("r_next_grows"))]);
        let asked: Vec<NodeKey> = wrote.asked().collect();
        assert_eq!(
            asked,
            vec![one_more],
            "the rule no test is named for is asked"
        );
    });
}

#[test]
fn a_ties_worker_states_no_tests_row() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub fn next_item(n: int) → int = n + 1
rule r_next_grows must then ∀ n ∈ int · next_item(n) > n
";
    let test = "#[test]\nfn the_next_item_is_larger() {\n    assert!(app::next_item(1) > 1);\n}\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            (
                "src/lib.rs",
                "pub fn next_item(n: i64) -> i64 {\n    n + 1\n}\n",
            ),
            ("tests/grows.rs", test),
        ],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let facts = TaskFacts::made((&[][..], Direction::Carry));
        let submitted = Submitted {
            summary: SentWords::default(),
            ties: StatedTies {
                add: vec![StatedTie {
                    node: "r_next_grows".parse().expect("node"),
                    place: Some("tests/grows.rs".parse().expect("place")),
                    item: Some("the_next_item_is_larger".parse().expect("item")),
                    role: TieRole::code(CodeRole::TESTS),
                    reason: Some(
                        "Checks that the next item is larger."
                            .parse()
                            .expect("reason"),
                    ),
                }],
                remove: Vec::new(),
            },
            departures: Departures::default(),
        };
        let changed = BTreeSet::new();
        let mut rows = at.editing();
        let refused: Vec<String> = stage
            .accept(
                &facts,
                at.design(),
                at.files(),
                ChangedFiles::new(at.files(), &changed),
                &submitted,
                &mut rows,
            )
            .expect("accept runs")
            .refused()
            .iter()
            .map(|said| fair_base::Plainly(said).to_string())
            .collect();
        assert!(
            refused.iter().any(|said| said.contains("`tests`")),
            "a ties worker's `tests` row is refused: {refused:?}"
        );
        assert!(
            !rows.rows().any(|tie| tie.role().tests()),
            "no `tests` row is taken"
        );
    });
}

#[test]
fn auto_ties_ignores_macro_generated_methods_when_matching_fn_names() {
    let base_words = include_str!("fixtures/fair_base_words.rs.txt");
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"../crates/demo\" }
pub fn render(x: int) → int = x + 1
pub fn words(x: int) → int = x + 2
";
    let lib = r#"
pub enum Fallen { Gone }
fair_base::words!(Fallen: fair_base::Cited {
    Fallen::Gone => ["gone"],
});
pub fn render(x: i64) -> i64 { x + 1 }
"#;
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            (
                "crates/fair-base/Cargo.toml",
                "[package]\nname = \"fair-base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/fair-base/src/words.rs", base_words),
            (
                "crates/demo/Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nfair-base = { path = \"../fair-base\" }\n",
            ),
            ("crates/demo/src/lib.rs", lib),
        ],
    );
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let render_key = node(at, "render");
        let words_key = node(at, "words");
        let mut rows = at.editing();
        let _ = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        let carried: Vec<(Option<NodeKey>, Option<&str>)> = rows
            .rows()
            .map(|tie| (tie.node(), tie.item().map(Cell::as_str)))
            .collect();
        assert!(
            carried.contains(&(Some(render_key), Some("render"))),
            "expected `pub fn render` to auto-tie cleanly without ambiguity from macro-generated `TypedText::render`: {carried:?}"
        );
        assert!(
            !carried.iter().any(|(n, _)| *n == Some(words_key)),
            "missing `pub fn words` must NOT falsely auto-tie to macro-generated `OwnWords::words`: {carried:?}"
        );
    });
}

/// A project whose crates `alpha` and `beta` both cover the folder `claims`, which holds the record `claim`; only `beta`'s code declares it. Committed.
fn claims_in_two_crates(opening: &Opening) -> fair_os::Scratch {
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let dir = project(
        opening,
        &[
            (
                "project.fair",
                "# fair 1.0\n\
                 deliver.code alpha { path = \"../crates/alpha\", lang = rust, reach = internals, covers = { claims } }\n\
                 deliver.code beta { path = \"../crates/beta\", lang = rust, reach = internals, covers = { claims } }\n",
            ),
            (
                "claims/claims.fair",
                "# fair\npub record claim { id: int }\n",
            ),
        ],
        &[
            ("crates/alpha/Cargo.toml", &manifest("alpha")),
            ("crates/alpha/src/lib.rs", "pub fn other() {}\n"),
            ("crates/beta/Cargo.toml", &manifest("beta")),
            (
                "crates/beta/src/lib.rs",
                "pub struct Claim {\n    pub id: i64,\n}\n",
            ),
        ],
    );
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    dir
}

#[test]
fn a_test_worker_can_see_a_carrying_edit_already_in_another_crate() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = claims_in_two_crates(&opening);
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let claim = node(&at, "claims.claim");
    let key = |entry: &str| {
        at.design()
            .deliverables()
            .iter()
            .find(|d| d.entry().to_string() == entry)
            .expect("crate")
            .key
    };
    let (alpha, beta) = (key("crates/alpha/"), key("crates/beta/"));
    let test = "#[test]\nfn checks_claim() { assert!(true); }\n";
    dir.path()
        .join("crates/alpha/src/lib.rs")
        .write_whole(&Whole(test.into()))
        .expect("test");
    let table = dir.path().join("design/meta/ties.tsv");
    table.write_whole(&Whole(format!(
        "# fair-ties 2\n{claim}\t{alpha}:src/lib.rs\tchecks_claim\ttests\n{claim}\t{beta}:src/lib.rs\tClaim\tcarries\n"
    ))).expect("ties");
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let mut rows = at.editing();
    assert!(rows.restamp(&BTreeMap::new()).expect("first stamps"));
    // Give both stamps an earlier design fold while keeping the actual item hashes.
    let saved = Whole::printed(&rows.table().expect("stamps")).0;
    let fold = at.ties_at().expect("ties").fold(claim).expect("fold");
    table
        .write_whole(&Whole(
            saved.replace(&fair_base::Word::word(&fold).to_string(), "12345678"),
        ))
        .expect("old fold");
    let layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "bodies")
        .expect("bodies");
    let stale = ["src/lib.rs".parse().expect("unit")];
    let edited = [fair_base::PartKey::Section(claim)];
    let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
    facts.stale = &stale;
    facts.changed = &edited;
    // What the result owes, read over the revision that holds it.
    let submit = |id: &str| {
        (dir.path().join("crates/alpha/src/lib.rs"))
            .write_whole(&Whole(test.replace("true", "1 < 2")))
            .expect("test");
        (dir.path().join("crates/beta/src/lib.rs"))
            .write_whole(&Whole(format!(
                "pub struct Claim {{\n    pub id: {id},\n}}\n"
            )))
            .expect("claim");
        let read = folder(&dir, &opening);
        let revision = in_use.read(read.at().expect("reads"));
        let bodies = revision
            .of_layer(layer)
            .find(|s| s.stage().deliverable == alpha)
            .expect("alpha's bodies");
        (bodies.owes(&facts).expect("owes").iter())
            .map(|why| fair_base::Plainly(why).to_string())
            .collect::<Vec<_>>()
    };
    let refused = submit("i64");
    assert!(
        refused.iter().any(|why| why.contains("claim")),
        "{refused:?}"
    );
    assert_eq!(submit("u64"), Vec::<String>::new());
}

/// A result that states a `none` row of `node` for `reason`.
fn stated_none(node: NodeKey, reason: &str) -> Submitted {
    Submitted {
        ties: StatedTies {
            add: vec![StatedTie {
                node: node.to_string().parse().expect("cell"),
                role: TieRole::NONE,
                place: None,
                item: None,
                reason: Some(reason.parse().expect("cell")),
            }],
            remove: Vec::new(),
        },
        ..Submitted::default()
    }
}

#[test]
fn a_none_row_one_crates_ties_pass_states_answers_for_that_crate_and_another_crate_is_still_asked()
{
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = claims_in_two_crates(&opening);
    let delivs = |at: &ProjectAt<'_>| {
        let of = |entry: &str| {
            (at.design().deliverables().iter())
                .find(|d| d.entry().to_string() == entry)
                .expect("the crate")
                .key
        };
        (of("crates/alpha/"), of("crates/beta/"))
    };
    let read = folder(&dir, &opening);
    let (alpha, beta) = delivs(&read.at().expect("reads"));
    let ties = (in_use.layers())
        .find(|one| one.name().name().as_str() == "ties")
        .expect("the ties layer");

    // Alpha's ties pass states that no item of alpha carries the claim.
    let revision = in_use.read(read.at().expect("reads"));
    let alpha_ties = (revision.of_layer(ties))
        .find(|stage| stage.stage().deliverable == alpha)
        .expect("alpha's ties");
    let at = revision.at();
    let claim = node(at, "claims.claim");
    let unit: UnitKey = claim.to_string().parse().expect("unit");
    let owned = [unit];
    let facts = TaskFacts::made((&owned[..], Direction::Carry));
    let empty = BTreeSet::new();
    let submitted = stated_none(claim, "No item of alpha declares the claim.");
    let mut rows = at.editing();
    let wrote = alpha_ties
        .accept(
            &facts,
            at.design(),
            at.files(),
            ChangedFiles::new(at.files(), &empty),
            &submitted,
            &mut rows,
        )
        .expect("accept runs");
    assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
    let stated: Vec<&Tie> = rows.of_node(claim).map(|(tie, _)| tie).collect();
    let [none] = stated[..] else {
        panic!("alpha states one row of the claim: {stated:?}");
    };
    let alphas_alone = none.role() == TieRole::NONE && none.is_of(alpha) && !none.is_of(beta);
    let none = format!("{none:?}");
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&rows.table().expect("ties written"))
        .expect("writes ties");

    // Beta's pass, after it, still ties the claim to beta's own item, and alpha's asks nothing.
    let read = folder(&dir, &opening);
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    let revision = in_use.read(read.at().expect("reads"));
    let at = revision.at();
    for (deliverable, ties_claim) in [(alpha, None), (beta, Some("Claim"))] {
        let stage = (revision.of_layer(ties))
            .find(|stage| stage.stage().deliverable == deliverable)
            .expect("the crate's ties");
        let mut rows = at.editing();
        let wrote = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        let carried: Vec<(TieRole, Option<&str>)> = (rows.rows())
            .filter(|tie| tie.node() == Some(claim) && tie.role() != TieRole::NONE)
            .map(|tie| (tie.role(), tie.item().map(Cell::as_str)))
            .collect();
        assert_eq!(
            carried,
            (ties_claim.into_iter())
                .map(|item| (TieRole::code(CodeRole::CARRIES), Some(item)))
                .collect::<Vec<_>>(),
            "{ties_claim:?}: the crate's own item of the claim, and only its own, carries it"
        );
        assert_eq!(wrote.asked().collect::<Vec<_>>(), []);
    }
    assert!(
        alphas_alone,
        "the `none` row alpha's pass states is alpha's alone: {none}"
    );
}

#[test]
fn a_comparison_may_answer_that_no_code_does_what_a_node_says() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub enum Carried = a | b
fn law_alone(c: Carried) → bool = c = Carried.a
  rule r_part must when result then c ≠ Carried.b
";
    let with_more = format!("{design}fn taken_out(c: Carried) → bool = law_alone(c)\n");
    let manifest = [("Cargo.toml", MANIFEST)];
    let dir = project(&opening, &[("project.fair", &with_more)], &manifest);
    let read = folder(&dir, &opening);
    // The worker's design keeps the ids of the nodes it left.
    let edited = project(&opening, &[("project.fair", design)], &manifest);
    let ids = path("design/meta/ids.tsv");
    let at = read.at().expect("reads");
    let fair_base::FileOf::Read(Whole(minted)) = at.files().read_as(&ids).expect("ids") else {
        panic!("the ids read");
    };
    let is_left = |line: &&str| !line.contains("taken_out");
    let left: String = (minted.split_inclusive('\n').filter(is_left)).collect();
    let kept_ids = edited.path().join("design/meta/ids.tsv");
    (kept_ids.write_whole(&Whole(left))).expect("the ids");
    let handed_back = folder(&edited, &opening);
    let handed_back = handed_back.at().expect("reads");
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "compare",
        |stage, at| {
            // A part with no row of its own is answered with its node, and a node that the worker took out with itself.
            let asked = ["law_alone", "law_alone.r_part", "taken_out"].map(|name| node(at, name));
            assert!(handed_back.design().node(asked[0]).is_some(), "it stands");
            assert!(handed_back.design().node(asked[2]).is_none(), "it is gone");
            let asked = BTreeSet::from(asked);
            let mut facts = TaskFacts::made((&[], Direction::Carry));
            facts.compares = &asked;
            let submitted = stated_none(node(at, "law_alone"), "Only the design's rules read it.");
            let mut rows = at.editing();
            let wrote = stage
                .accept(
                    &facts,
                    handed_back.design(),
                    at.files(),
                    ChangedFiles::new(at.files(), &BTreeSet::new()),
                    &submitted,
                    &mut rows,
                )
                .expect("accept runs");
            assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
            let stated: Vec<TieRole> = (rows.of_node(node(at, "law_alone")))
                .map(|(tie, _)| tie.role())
                .collect();
            assert_eq!(stated, [TieRole::NONE]);
        },
    );
}

/// The key of the node `name` in `at`'s design.
fn node(at: &ProjectAt<'_>, name: &str) -> NodeKey {
    (at.design().parts().iter())
        .find_map(|part| {
            let node = part.as_node()?;
            (node.label.to_string() == name).then_some(node.key)
        })
        .expect("the node")
}

#[test]
fn non_utf8_module_is_refused_in_accept() {
    struct RawFiles(BTreeMap<RepoPath, Vec<u8>>);

    impl fair_base::Files for RawFiles {
        fn open(
            &self,
            at: &RepoPath,
            into: &mut fair_base::Sink<'_>,
        ) -> Result<bool, fair_base::Unreadable> {
            let Some(bytes) = self.0.get(at) else {
                return Ok(false);
            };
            into.take(bytes);
            Ok(true)
        }

        fn paths(&self, dir: &fair_base::RepoDir) -> Result<Vec<RepoPath>, fair_base::Unreadable> {
            Ok(dir.within(&self.0).map(|(p, _)| p.clone()).collect())
        }

        fn is_file(&self, at: &RepoPath) -> Result<bool, fair_base::Unreadable> {
            Ok(self.0.contains_key(at))
        }

        fn is_dir(&self, dir: &fair_base::RepoDir) -> Result<bool, fair_base::Unreadable> {
            Ok(dir.within(&self.0).next().is_some())
        }
    }

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("pub.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let unit: UnitKey = "src/lib.rs".parse().expect("unit");
        let stale = [unit];
        let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
        facts.stale = &stale;
        let files = RawFiles(BTreeMap::from([(path("src/lib.rs"), vec![0xff, 0xfe])]));
        let paths = BTreeSet::from([path("src/lib.rs")]);
        let changed = ChangedFiles::new(&files, &paths);
        let mut rows = at.editing();
        let wrote = stage
            .accept(
                &facts,
                at.design(),
                &files,
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept returns refusal instead of LayerError");
        let refused: Vec<String> = wrote
            .refused()
            .iter()
            .map(|words| fair_base::Plainly(words).to_string())
            .collect();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].contains("src/lib.rs"), "{refused:?}");
    });
}

#[test]
fn bodies_accept_and_check_catch_a_skeleton_const_missing_from_code() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = format!("{CRATE}const max_retries: int = 3\n");
    let dir = project(
        &opening,
        &[("project.fair", &design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let tree = part(&at);
    let copy_rel = format!("{tree}skeleton/src/lib.rs");
    let skeleton_with_const = "pub const MAX_RETRIES: i64 = 3;\n\npub fn next_item(n: i64) -> i64 {\n    todo!()\n}\n\npub struct JobSpec {\n    pub id: i64,\n}\n";
    let copy_disk = dir.path().join(&copy_rel);
    fair_os::Disk::make_dir(copy_disk.parent().expect("parent")).expect("dir");
    copy_disk
        .write_whole(&Whole(skeleton_with_const.to_owned()))
        .expect("writes skeleton");

    // 1. Skeleton declares `MAX_RETRIES`, code lacks it: both `check` and `accept` catch it.
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("check");
        let checked = at.design().check(stated);
        let findings: Vec<(String, String)> = (checked.findings().iter())
            .map(|f| {
                (
                    f.key().code.to_string(),
                    fair_base::Plainly(f.text()).to_string(),
                )
            })
            .collect();
        assert!(
            findings
                .iter()
                .any(|(code, text)| code == "code.skeleton" && text.contains("MAX_RETRIES")),
            "{findings:?}"
        );

        let unit: UnitKey = "src/lib.rs".parse().expect("unit");
        let stale = [unit];
        let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
        facts.stale = &stale;
        let empty = BTreeSet::new();
        let changed = ChangedFiles::new(at.files(), &empty);
        let mut rows = at.editing();
        let wrote = stage
            .accept(
                &facts,
                at.design(),
                at.files(),
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept runs");
        let refused: Vec<String> = wrote
            .refused()
            .iter()
            .map(|words| fair_base::Plainly(words).to_string())
            .collect();
        assert!(
            refused.iter().any(|msg| msg.contains("MAX_RETRIES")),
            "expected accept to refuse missing const MAX_RETRIES: {refused:?}"
        );
    });

    // 2. Once code declares `MAX_RETRIES`, both `check` and `accept` pass.
    let lib_with_const = format!("pub const MAX_RETRIES: i64 = 3;\n\n{LIB}");
    dir.path()
        .join("src/lib.rs")
        .write_whole(&Whole(lib_with_const))
        .expect("writes lib");
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("check");
        let checked = at.design().check(stated);
        let codes: Vec<String> = (checked.findings().iter())
            .map(|f| f.key().code.to_string())
            .collect();
        assert!(!codes.iter().any(|c| c == "code.skeleton"), "{codes:?}");

        let unit: UnitKey = "src/lib.rs".parse().expect("unit");
        let stale = [unit];
        let mut facts = TaskFacts::made((&stale[..], Direction::Carry));
        facts.stale = &stale;
        let empty = BTreeSet::new();
        let changed = ChangedFiles::new(at.files(), &empty);
        let mut rows = at.editing();
        let wrote = stage
            .accept(
                &facts,
                at.design(),
                at.files(),
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept runs");
        assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
    });
}

#[test]
fn module_map_refuses_empty_result_for_unplaced_stale_nodes() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let accept_empty = |dir: &fair_os::Scratch, direction: Direction| -> Vec<String> {
        let read = folder(dir, &opening);
        with_stage(
            &in_use,
            read.at().expect("reads"),
            "module_map",
            |stage, at| {
                let unit: UnitKey = node(at, "next_item").to_string().parse().expect("unit");
                let owned = [unit];
                let mut facts = TaskFacts::made((&owned[..], direction));
                facts.stale = &owned[..];
                let empty = BTreeSet::new();
                let changed = ChangedFiles::new(at.files(), &empty);
                let mut rows = at.editing();
                stage
                    .accept(
                        &facts,
                        at.design(),
                        at.files(),
                        changed,
                        &Submitted::default(),
                        &mut rows,
                    )
                    .expect("accept runs")
                    .refused()
                    .iter()
                    .map(|w| fair_base::Plainly(w).to_string())
                    .collect()
            },
        )
    };

    // Carry with 0 stated rows for an unplaced node is refused; Import is accepted.
    let refused = accept_empty(&dir, Direction::Carry);
    assert!(
        refused
            .iter()
            .any(|msg| msg.contains("next_item") && msg.contains("unplaced")),
        "{refused:?}"
    );
    assert_eq!(accept_empty(&dir, Direction::Import), Vec::<String>::new());

    // Once placed in `src/lib.rs`, a carry with 0 stated rows is accepted.
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let file: InDeliverable = "src/lib.rs".parse().expect("file");
    let mut rows = at.editing();
    let tie = Tie::of(
        Some(node(&at, "next_item")),
        TieRole::code(CodeRole::PLACES),
        Some((krate_key, Some(Place::File(file)))),
        None,
        Recorder::Host,
        None,
    )
    .expect("valid tie");
    rows.tie(tie).expect("tie reads").expect("tie stands");
    let table = rows.table().expect("ties written");
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&table)
        .expect("writes ties");
    assert_eq!(accept_empty(&dir, Direction::Carry), Vec::<String>::new());
}

#[test]
fn module_map_excludes_components_and_flows_from_code_placement() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
component alpha
component beta
const ping: int = 1
flow alpha → beta { ping }
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let (_, units) = stage.units().expect("units");
            let ping = (at.design().parts().iter())
                .filter_map(|part| part.as_node())
                .find(|node| node.label.to_string().ends_with("ping"))
                .expect("ping node");
            let ping_unit: UnitKey = ping.key.to_string().parse().expect("unit key");
            assert!(units.contains_key(&ping_unit), "const ping must be placed");
            for node in at.design().parts().iter().filter_map(|p| p.as_node()) {
                let kind = fair_base::Word::word(&node.kind).to_string();
                if kind == "component" || kind == "flow" {
                    let key: UnitKey = node.key.to_string().parse().expect("unit key");
                    assert!(
                        !units.contains_key(&key),
                        "architecture `{kind}` node must not be placed in module_map"
                    );
                }
            }
        },
    );
}

#[test]
fn a_new_top_level_state_rule_wakes_its_targets_module_and_unreached_rules_are_noted() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
const max_items: int = 100
var `count`: int
rule r_probe must then `count` ≤ max_items
rule r_standalone must then true
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    // Place `count` and `max_items` in `src/lib.rs`; leave both rules untied.
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let file: InDeliverable = "src/lib.rs".parse().expect("file");
    let mut rows = at.editing();
    for name in ["count", "max_items"] {
        let tie = Tie::of(
            Some(node(&at, name)),
            TieRole::code(CodeRole::PLACES),
            Some((krate_key, Some(Place::File(file.clone())))),
            None,
            Recorder::Host,
            None,
        )
        .expect("valid tie");
        rows.tie(tie).expect("tie reads").expect("tie stands");
    }
    let table = rows.table().expect("ties written");
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&table)
        .expect("writes ties");

    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let probe_key = node(at, "r_probe");
        let standalone_key = node(at, "r_standalone");
        let all = units(stage);
        let lib: UnitKey = "src/lib.rs".parse().expect("unit");
        let reads: Vec<fair_base::PartKey> = all[&lib]
            .reads()
            .iter()
            .map(|(part, _)| part.clone())
            .collect();
        assert!(
            reads.contains(&fair_base::PartKey::Section(probe_key)),
            "expected src/lib.rs bodies unit to read r_probe: {reads:?}"
        );
        assert!(
            !reads.contains(&fair_base::PartKey::Section(standalone_key)),
            "standalone rule should not attach to unrelated module: {reads:?}"
        );

        let owned = [lib];
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        let brief = stage.brief(&facts).expect("brief");
        let text = fair_base::Plainly(&brief).to_string();
        assert!(text.contains("r_probe"), "{text}");

        let noted = stage.noted().expect("noted");
        let noted_nodes: Vec<fair_layer::RowAt> =
            noted.into_iter().map(|n| n.at().clone()).collect();
        assert_eq!(noted_nodes, vec![fair_layer::RowAt::Node(standalone_key)]);
    });
}

#[test]
fn a_module_reads_the_rule_nested_under_an_effect_placed_in_it() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
enum tally_state = idle | busy
enum tally_event = go
record tally { state: tally_state, n: int }
machine tallies over tally.state on tally_event initial idle otherwise stay
  idle on go → busy do bump
effect bump writes n
  rule bump_sets must then n' := 1
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    // Place the effect in `src/lib.rs`; its rule is never placed on its own.
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let file: InDeliverable = "src/lib.rs".parse().expect("file");
    let mut rows = at.editing();
    let tie = Tie::of(
        Some(node(&at, "bump")),
        TieRole::code(CodeRole::PLACES),
        Some((krate_key, Some(Place::File(file)))),
        None,
        Recorder::Host,
        None,
    )
    .expect("valid tie");
    rows.tie(tie).expect("tie reads").expect("tie stands");
    let table = rows.table().expect("ties written");
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&table)
        .expect("writes ties");

    // The bodies read it; the skeleton's copy, stubbed from the code, reads no node's content.
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let rule = fair_base::PartKey::Section(node(at, "bump.bump_sets"));
        let lib: UnitKey = "src/lib.rs".parse().expect("unit");
        let reads: Vec<fair_base::PartKey> = units(stage)[&lib]
            .reads()
            .iter()
            .map(|(part, _)| part.clone())
            .collect();
        assert!(reads.contains(&rule), "{reads:?}");
    });
}

#[test]
fn doc_comment_only_lib_rs_is_not_found() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub enum Color = red | blue
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", "//! Placeholder crate root.\n"),
        ],
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, _| {
            let all = units(stage);
            assert!(!all.is_empty());
            for unit in all.values() {
                assert_eq!(unit.found(), []);
            }
        },
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let all = units(stage);
            let lib: UnitKey = "src/lib.rs".parse().expect("unit");
            assert_eq!(
                all[&lib].found(),
                [],
                "a doc-only src/lib.rs is no code to adopt"
            );
            assert!(
                !all[&lib].waits_on().is_empty(),
                "the root waits for module_map before the skeleton writes it"
            );
        },
    );
}

/// A result that adds a source file no unit holds yet adds each of the file's items.
#[test]
fn the_bodies_shapes_list_the_items_of_a_new_source_file() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let files = BTreeMap::from([
            (path("src/lib.rs"), format!("{LIB}pub mod extra;\n")),
            (
                path("src/extra.rs"),
                "pub fn more(n: i64) -> i64 {\n    n + 2\n}\n".to_owned(),
            ),
        ]);
        let changed = files.keys().cloned().collect();
        let shapes = stage
            .shapes(ChangedFiles::new(&files, &changed))
            .expect("the shapes read");
        let added: Vec<String> = (shapes.iter())
            .filter(|moved| moved.shape.is_some())
            .map(|moved| format!("{} {}", moved.item.path(), moved.item.symbol()))
            .collect();
        assert!(added.contains(&"src/extra.rs more".to_owned()), "{added:?}");
    });
}

#[test]
fn submodule_placement_without_lib_rs_synthesizes_lib_rs() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub enum Color = red | blue
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let color_key = node(&at, "Color");
    let ties_text =
        format!("# fair-ties 1\n{color_key}\t{krate_key}:src/color.rs\t\tplaces\tworker\t\t\n");
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&fair_form::Whole(ties_text))
        .expect("writes ties");

    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let all = units(stage);
            let lib: UnitKey = "src/lib.rs".parse().expect("unit");
            assert!(
                all.contains_key(&lib),
                "expected synthesized src/lib.rs unit, got {:?}",
                all.keys().collect::<Vec<_>>()
            );
            assert!(
                !all[&lib].waits_on().is_empty(),
                "synthesized src/lib.rs must wait on module_map"
            );
            let owned = [lib];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
            assert!(text.contains("`mod color;`"), "{text}");
        },
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let all = units(stage);
        let lib: UnitKey = "src/lib.rs".parse().expect("unit");
        assert!(all.contains_key(&lib));
        assert_eq!(all[&lib].found(), []);
    });
}

#[test]
fn tests_only_crate_with_no_src_is_not_found_and_runs_module_map() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub enum Color = red | blue
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            ("tests/smoke.rs", "#[test]\nfn checks_color() {}\n"),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let color_key = node(&at, "Color");
    let ties_text = format!(
        "# fair-ties 1\n{color_key}\t{krate_key}:tests/smoke.rs\tchecks_color\ttests\tworker\t\t\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&fair_form::Whole(ties_text))
        .expect("writes ties");

    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, _| {
            let all = units(stage);
            let unit = UnitKey::of_part(&fair_base::PartKey::Section(color_key));
            assert_eq!(
                all[&unit].found(),
                [],
                "tests/smoke.rs must not mark module_map as found when src/ is empty"
            );
            let owned = [unit];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let brief = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
            assert!(
                brief.contains("placed nowhere yet"),
                "a tests tie alone must not count as implementation placement: {brief}"
            );
        },
    );

    // Ties pass must produce zero batches when a carried crate has no src/ implementation files yet.
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let mut rows = at.editing();
        let passed = stage.pass((&repo, &head), &mut rows).expect("ties pass");
        assert!(
            passed.batches().is_empty(),
            "ties pass must not ask workers before src/ exists: {:?}",
            passed.batches()
        );
    });
}

#[test]
fn rust_analyzer_indexes_only_when_root_manifest_exists() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let (_, indexer) = in_use
        .indexers()
        .find(|(_, indexer)| {
            indexer.name() == fair_base::fixed!(fair_layer::IndexerName, "rust-analyzer")
        })
        .expect("rust-analyzer indexer");

    // Multi-workspace layout with no root Cargo.toml: indexer skips root SCIP.
    let sub_design = "\
# fair 1.0
via deliver.code { path = \"../crates/sub\" }
pub enum Color = red | blue
";
    let no_root = project(
        &opening,
        &[("project.fair", sub_design)],
        &[("crates/sub/Cargo.toml", MANIFEST)],
    );
    assert!(!indexer.indexes(&folder(&no_root, &opening)));

    // Single-workspace layout with root Cargo.toml: indexer runs.
    let with_root = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST)],
    );
    assert!(indexer.indexes(&folder(&with_root, &opening)));
}

#[test]
fn skeleton_module_waits_on_unplaced_sibling_nodes_but_not_none_ties() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub enum Placed = a | b
pub enum Pending = c | d
pub enum Skipped = e | f
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = at
        .design()
        .deliverables()
        .iter()
        .next()
        .expect("deliverable")
        .key;
    let placed_key = node(&at, "Placed");
    let pending_key = node(&at, "Pending");
    let skipped_key = node(&at, "Skipped");
    let ties = format!(
        "# fair-ties 2\n\
         {placed_key}\t{krate_key}:src/a.rs\t\tplaces\tworker\t\t\n\
         {skipped_key}\t{krate_key}\t\tnone\tworker\t\tspec only\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&fair_form::Whole(ties))
        .expect("writes ties");
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let all = units(stage);
            let a_unit: UnitKey = "src/a.rs".parse().expect("unit");
            let waits: BTreeSet<(String, UnitKey)> = all[&a_unit]
                .waits_on()
                .iter()
                .map(|(layer, key)| (layer.to_string(), key.clone()))
                .collect();
            let placed_u = UnitKey::of_part(&fair_base::PartKey::Section(placed_key));
            let pending_u = UnitKey::of_part(&fair_base::PartKey::Section(pending_key));
            let skipped_u = UnitKey::of_part(&fair_base::PartKey::Section(skipped_key));
            assert!(waits.contains(&("module_map".to_owned(), placed_u)));
            assert!(
                waits.contains(&("module_map".to_owned(), pending_u)),
                "skeleton module must wait on still-unplaced sibling nodes so multi-tile module maps finish first: {waits:?}"
            );
            assert!(
                !waits.contains(&("module_map".to_owned(), skipped_u)),
                "skeleton module must not wait on nodes explicitly tied as none: {waits:?}"
            );
        },
    );
}

#[test]
fn a_rework_owes_a_row_for_each_definition_it_leaves_with_no_code() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub enum Carried = a | b
fn story(c: Carried) → Carried = c
pub enum Skipped = e | f
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", "pub enum Carried {\n    A,\n    B,\n}\n"),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate = (at.design().deliverables().iter().next())
        .expect("deliverable")
        .key;
    let (carried, story, skipped) = (
        node(&at, "Carried"),
        node(&at, "story"),
        node(&at, "Skipped"),
    );
    let owed = |rows: &str| {
        let ties = format!(
            "# fair-ties 2\n\
             {carried}\t{krate}:src/lib.rs\tCarried\tcarries\tworker\t\t\n\
             {rows}\
             {skipped}\t{krate}\t\tnone\tworker\t\tspec only\n"
        );
        (dir.path().join("design/meta/ties.tsv"))
            .write_whole(&fair_form::Whole(ties))
            .expect("writes ties");
        let read = folder(&dir, &opening);
        with_stage(&in_use, read.at().expect("reads"), "rework", |stage, _| {
            let facts = TaskFacts::made((&[], Direction::Carry));
            (stage.owes(&facts).expect("owes").iter())
                .map(|why| fair_base::Plainly(why).to_string())
                .collect::<Vec<_>>()
        })
    };
    let said = owed("");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("story"), "{said:?}");
    assert!(!said[0].contains("Carried") && !said[0].contains("Skipped"));
    let row = format!("{story}\t{krate}:src/lib.rs\tCarried\tcarries\tworker\t\t\n");
    assert_eq!(owed(&row), Vec::<String>::new());
}

/// A manifest beside no Rust source is no code to adopt, so the crate owes its carry: no unit of a code layer stands as found, and the skeleton holds the library root as a module of its own beside the manifest, both waiting on the placing of every node, so no tile of theirs runs before the map. Beside the crate's source, the manifest stands as found, and waits on the placing of each node still unplaced.
#[test]
fn a_manifest_beside_no_code_is_not_found_and_waits_with_the_root_on_the_module_map() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let manifest: UnitKey = "Cargo.toml".parse().expect("a key");
    let lib: UnitKey = "src/lib.rs".parse().expect("a key");
    let map_name = "module_map".parse::<LayerName>().expect("a layer's name");
    let map_waits = |unit: &Unit| -> BTreeSet<UnitKey> {
        (unit.waits_on().iter())
            .filter(|(layer, _)| *layer == map_name)
            .map(|(_, unit)| unit.clone())
            .collect()
    };
    let bare = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST)],
    );
    let read = folder(&bare, &opening);
    let at = read.at().expect("reads");
    let nodes: BTreeSet<UnitKey> = ["next_item", "job_spec"]
        .iter()
        .map(|name| UnitKey::of_part(&fair_base::PartKey::Section(node(&at, name))))
        .collect();
    for layer in ["module_map", "skeleton", "bodies"] {
        with_stage(&in_use, read.at().expect("reads"), layer, |stage, _| {
            let all = units(stage);
            assert!(
                all.values().all(|unit| unit.found().is_empty()),
                "{layer} finds code in a crate that holds none"
            );
        });
    }
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let all = units(stage);
            assert_eq!(
                all.keys().cloned().collect::<BTreeSet<_>>(),
                BTreeSet::from([lib.clone(), manifest.clone()]),
                "the root and the manifest, before any node is placed"
            );
            assert_eq!(map_waits(&all[&lib]), nodes);
            assert_eq!(map_waits(&all[&manifest]), nodes);
        },
    );
    // The crate's source holds the items of two nodes, which the map placed, and the design adds a third.
    let design = format!("{CRATE}pub enum color = red | blue\n");
    let held = project(
        &opening,
        &[("project.fair", &design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&held, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .next()
        .expect("deliverable")
        .key;
    let placed = format!(
        "# fair-ties 1\n{}\t{krate_key}:src/lib.rs\t\tplaces\tworker\t\t\n{}\t{krate_key}:src/lib.rs\t\tplaces\tworker\t\t\n",
        node(&at, "next_item"),
        node(&at, "job_spec")
    );
    held.path()
        .join("design/meta/ties.tsv")
        .write_whole(&Whole(placed))
        .expect("writes ties");
    let read = folder(&held, &opening);
    let at = read.at().expect("reads");
    let color = UnitKey::of_part(&fair_base::PartKey::Section(node(&at, "color")));
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let all = units(stage);
            assert_eq!(
                all[&manifest].found(),
                [RepoEntry::File(path("Cargo.toml"))]
            );
            assert_eq!(map_waits(&all[&manifest]), BTreeSet::from([color]));
        },
    );
}

/// A module map that places a node in a file directly under `src/` of a crate with no root yet is accepted, since the skeleton writes `src/lib.rs` with the `mod` line that declares it.
#[test]
fn a_module_map_places_a_node_in_a_top_level_module_of_a_crate_with_no_root_yet() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST)],
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let owned: Vec<UnitKey> = ["next_item", "job_spec"]
                .iter()
                .map(|name| UnitKey::of_part(&fair_base::PartKey::Section(node(at, name))))
                .collect();
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty_paths = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty_paths);
            let places = |name: &str, file: &str| StatedTie {
                node: name.parse().expect("cell"),
                place: Some(file.parse().expect("cell")),
                item: None,
                role: TieRole::code(CodeRole::PLACES),
                reason: None,
            };
            let top_level = Submitted {
                summary: SentWords::default(),
                ties: StatedTies {
                    add: vec![
                        places("next_item", "src/items.rs"),
                        places("job_spec", "src/jobs.rs"),
                    ],
                    remove: Vec::new(),
                },
                departures: Departures::default(),
            };
            let mut rows = at.editing();
            let wrote = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    &top_level,
                    &mut rows,
                )
                .expect("accept runs");
            assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
            assert_eq!(rows.rows().count(), 2);
        },
    );
}

/// Writes `text` at `rel` under the project's top.
fn put(dir: &fair_os::Scratch, rel: &str, text: &str) {
    let disk = dir.path().join(rel);
    fair_os::Disk::make_dir(disk.parent().expect("a folder")).expect("the folder");
    disk.write_whole(&Whole(text.to_owned())).expect("a file");
}

/// Writes a `places` row for each `(node, file)` of the first crate's design.
fn place(dir: &fair_os::Scratch, opening: &Opening, rows: &[(&str, &str)]) {
    let rows: Vec<(&str, &str, Option<&str>)> = rows
        .iter()
        .map(|(node, file)| (*node, *file, None))
        .collect();
    place_carried(dir, opening, &rows, "");
}

/// Writes a `places` row for each `(node, file, item)` of the first crate's design, and a `carries` row of the node to `item` in that file where it names one, then the lines `more`, each `KRATE` in it the crate's key.
fn place_carried(
    dir: &fair_os::Scratch,
    opening: &Opening,
    rows: &[(&str, &str, Option<&str>)],
    more: &str,
) {
    let read = folder(dir, opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let mut text = "# fair-ties 1\n".to_owned();
    for (name, file, item) in rows {
        let key = node(&at, name);
        let _ = writeln!(text, "{key}\t{krate_key}:{file}\t\tplaces\tworker\t\t");
        if let Some(item) = item {
            let _ = writeln!(
                text,
                "{key}\t{krate_key}:{file}\t{item}\tcarries\tworker\t\t"
            );
        }
    }
    text.push_str(&more.replace("KRATE", &krate_key.to_string()));
    put(dir, "design/meta/ties.tsv", &text);
}

/// What the stage `layer` refuses of a carry of the stale units `stale` that states no row, as one text each.
fn refused_carry(in_use: &InUse, read: &Folder, layer: &str, stale: &[&str]) -> Vec<String> {
    with_stage(in_use, read.at().expect("reads"), layer, |stage, at| {
        let owned: Vec<UnitKey> = stale.iter().map(|key| key.parse().expect("unit")).collect();
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        let empty = BTreeSet::new();
        let changed = ChangedFiles::new(at.files(), &empty);
        let mut rows = at.editing();
        let wrote = stage
            .accept(
                &facts,
                at.design(),
                at.files(),
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept runs");
        (wrote.refused().iter())
            .map(|words| fair_base::Plainly(words).to_string())
            .collect()
    })
}

/// The skeleton's units of a crate at the top with `src/lib.rs` and a crate test `tests/claims.rs`
/// that a `tests` row ties, under the project file `root`, and the bodies' brief of `src/lib.rs`.
fn units_beside_a_crate_test(root: &str) -> (BTreeSet<UnitKey>, String) {
    static VERIFY: fair_lang::KindDecl<fair_lang::PlainFolder, fair_lang::Covering> =
        fair_lang::KindDecl {
            name: fair_base::fixed!(fair_lang::KindName, "verify"),
            about: "test verify deliverable whose agents write a crate's tests",
            fields: &[&fair_rust_tests::ACCEPTED_TESTS],
            scope: fair_lang::Covering,
            form: fair_lang::PlainFolder,
            codes: &[],
        };
    let (in_use, opening) = with_verify(&VERIFY);
    let dir = project(
        &opening,
        &[("project.fair", root)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", LIB),
            (
                "tests/claims.rs",
                "#[test]\nfn a_job_spec_keeps_its_id() {}\n",
            ),
        ],
    );
    let job_spec = node(&folder(&dir, &opening).at().expect("reads"), "job_spec");
    place_carried(
        &dir,
        &opening,
        &[
            ("next_item", "src/lib.rs", Some("next_item")),
            ("job_spec", "src/lib.rs", Some("JobSpec")),
        ],
        &format!("{job_spec}\tKRATE:tests/claims.rs\ta_job_spec_keeps_its_id\ttests\tworker\t\t\n"),
    );
    let read = folder(&dir, &opening);
    let units = with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| units(stage).into_keys().collect(),
    );
    let read = folder(&dir, &opening);
    let brief = with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let owned: [UnitKey; 1] = ["src/lib.rs".parse().expect("unit")];
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string()
    });
    (units, brief)
}

#[test]
fn a_crate_test_a_verify_s_agents_write_is_no_module_of_the_crate() {
    let tests: UnitKey = "tests/claims.rs".parse().expect("unit");
    let code = "# fair 1.0\nvia deliver.code { path = \"..\" }\n";
    let design = "pub fn next_item(n: int) → int = n + 1\npub record job_spec { id: int }\n";
    // A verify's agents write the tests unless it turns them off.
    for setting in ["", ", accepted_tests = true"] {
        let accepting =
            format!("{code}via deliver.verify {{ path = \"../verify\"{setting} }}\n{design}");
        let (units, brief) = units_beside_a_crate_test(&accepting);
        assert!(!units.contains(&tests));
        assert!(brief.contains("write, tie and change none"), "{brief}");
        // A result must pass the accepted tests of statements the change leaves, and a change the
        // design demands goes ahead past a test of a statement it changes.
        assert!(
            brief.contains("sends a result that fails one back to you"),
            "{brief}"
        );
        assert!(
            brief.contains("Where the design changes a statement and the change fails one of its tests, make the change"),
            "{brief}"
        );
        assert!(
            !brief.contains("Write focused unit and integration tests"),
            "{brief}"
        );
    }
    let off = format!(
        "{code}via deliver.verify {{ path = \"../verify\", accepted_tests = false }}\n{design}"
    );
    let (units, brief) = units_beside_a_crate_test(&off);
    assert!(units.contains(&tests));
    assert!(
        brief.contains("Write focused unit and integration tests"),
        "{brief}"
    );
}

#[test]
fn a_skeleton_copy_declaring_a_mod_no_tile_owns_or_lacking_a_placed_file_is_refused() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    place_carried(
        &dir,
        &opening,
        &[
            ("next_item", "src/color.rs", None),
            ("job_spec", "src/lib.rs", Some("JobSpec")),
        ],
        "",
    );
    let tree = part(&folder(&dir, &opening).at().expect("reads"));
    let copy = format!("{tree}skeleton/src/lib.rs");
    put(
        &dir,
        &copy,
        "mod extra;\n\npub struct JobSpec {\n    pub id: i64,\n}\n",
    );
    let read = folder(&dir, &opening);
    let refused = refused_carry(&in_use, &read, "skeleton", &["src/lib.rs"]);
    assert!(
        refused
            .iter()
            .any(|text| text.contains("mod extra;") && text.contains("mod color;")),
        "{refused:?}"
    );

    put(
        &dir,
        &copy,
        "mod color;\n\npub struct JobSpec {\n    pub id: i64,\n}\n",
    );
    let read = folder(&dir, &opening);
    let refused = refused_carry(&in_use, &read, "skeleton", &["src/lib.rs"]);
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn a_crate_with_both_roots_keeps_a_module_under_the_root_that_declares_it_and_a_new_one_in_the_library()
 {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", LIB),
            ("src/main.rs", "mod cli;\n\nfn main() {}\n"),
            ("src/cli.rs", "pub fn run() {}\n"),
        ],
    );
    place(
        &dir,
        &opening,
        &[("next_item", "src/cli.rs"), ("job_spec", "src/color.rs")],
    );
    let tree = part(&folder(&dir, &opening).at().expect("reads"));
    let lib = format!("{tree}skeleton/src/lib.rs");
    put(&dir, &lib, "mod color;\n");
    put(&dir, &format!("{tree}skeleton/src/main.rs"), "mod cli;\n");
    let read = folder(&dir, &opening);
    let in_lib = refused_carry(&in_use, &read, "skeleton", &["src/lib.rs"]);
    assert!(in_lib.is_empty(), "{in_lib:?}");
    let in_main = refused_carry(&in_use, &read, "skeleton", &["src/main.rs"]);
    assert!(in_main.is_empty(), "{in_main:?}");

    put(&dir, &lib, "mod color;\nmod cli;\n");
    let read = folder(&dir, &opening);
    let in_lib = refused_carry(&in_use, &read, "skeleton", &["src/lib.rs"]);
    assert!(
        in_lib.iter().any(|text| text.contains("mod cli;")),
        "{in_lib:?}"
    );
}

#[test]
fn a_test_module_in_its_own_file_is_a_module_the_crate_holds() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let lib = format!("#[cfg(test)]\nmod tests;\n\n{LIB}");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", &lib),
            ("src/tests.rs", "#[test]\nfn works() {}\n"),
        ],
    );
    place_carried(
        &dir,
        &opening,
        &[
            ("next_item", "src/lib.rs", Some("next_item")),
            ("job_spec", "src/lib.rs", Some("JobSpec")),
        ],
        "",
    );
    let tree = part(&folder(&dir, &opening).at().expect("reads"));
    put(&dir, &format!("{tree}skeleton/src/lib.rs"), &lib);
    put(
        &dir,
        &format!("{tree}skeleton/src/tests.rs"),
        "#[test]\nfn works() {}\n",
    );
    let read = folder(&dir, &opening);
    for layer in ["skeleton", "bodies"] {
        let refused = refused_carry(&in_use, &read, layer, &["src/lib.rs"]);
        assert!(refused.is_empty(), "{layer}: {refused:?}");
    }
}

/// A module lacks each node placed in it that no `carries` row names an item of it for, and keeps each item only rows of a node the design no longer has name, in its copy and in its code alike.
#[test]
fn a_module_lacks_each_placed_node_no_item_carries_and_each_item_of_a_gone_node() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    place_carried(
        &dir,
        &opening,
        &[
            ("next_item", "src/lib.rs", Some("next_item")),
            ("job_spec", "src/lib.rs", None),
        ],
        // A row of a node the design no longer has.
        "0000000z\tKRATE:src/lib.rs\tJobSpec\tcarries\tworker\t\t\n",
    );
    let tree = part(&folder(&dir, &opening).at().expect("reads"));
    put(&dir, &format!("{tree}skeleton/src/lib.rs"), LIB);
    let read = folder(&dir, &opening);
    for layer in ["skeleton", "bodies"] {
        let (lacks, job_spec) =
            with_stage(&in_use, read.at().expect("reads"), layer, |stage, at| {
                let unit: UnitKey = "src/lib.rs".parse().expect("unit");
                (
                    stage.unrealized(&unit).expect("reads"),
                    node(at, "job_spec"),
                )
            });
        assert_eq!(lacks.nodes, BTreeSet::from([job_spec]), "{layer}");
        let items: Vec<String> = lacks.items.iter().map(ToString::to_string).collect();
        assert_eq!(items, ["JobSpec"], "{layer}");
    }
}

/// A skeleton carry that writes the item of each new node placed in a module and states no row is accepted, and the host states each node's `carries` row to the one item of its name and kind; a copy that leaves a node's item out is refused, naming the node.
#[test]
fn the_skeleton_accept_states_the_carries_row_of_a_node_its_copy_answers_by_name() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST)],
    );
    place(
        &dir,
        &opening,
        &[("next_item", "src/lib.rs"), ("job_spec", "src/lib.rs")],
    );
    let copy = format!(
        "{}skeleton/src/lib.rs",
        part(&folder(&dir, &opening).at().expect("reads"))
    );
    let accept = |text: &str| {
        put(&dir, &copy, text);
        let read = folder(&dir, &opening);
        with_stage(
            &in_use,
            read.at().expect("reads"),
            "skeleton",
            |stage, at| {
                let owned: Vec<UnitKey> = vec!["src/lib.rs".parse().expect("unit")];
                let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
                facts.stale = &owned[..];
                let empty = BTreeSet::new();
                let changed = ChangedFiles::new(at.files(), &empty);
                let mut rows = at.editing();
                let wrote = stage
                    .accept(
                        &facts,
                        at.design(),
                        at.files(),
                        changed,
                        &Submitted::default(),
                        &mut rows,
                    )
                    .expect("accept runs");
                let refused: Vec<String> = (wrote.refused().iter())
                    .map(|words| fair_base::Plainly(words).to_string())
                    .collect();
                let carried: BTreeSet<(Option<NodeKey>, Option<String>)> = (rows.rows())
                    .filter(|tie| tie.role() == TieRole::code(CodeRole::CARRIES))
                    .map(|tie| (tie.node(), tie.item().map(|item| item.as_str().to_owned())))
                    .collect();
                (
                    refused,
                    carried,
                    node(at, "next_item"),
                    node(at, "job_spec"),
                )
            },
        )
    };

    let (refused, carried, next_item, job_spec) = accept(
        "pub fn next_item(n: i64) -> i64 {\n    todo!()\n}\n\npub struct JobSpec {\n    pub id: i64,\n}\n",
    );
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(
        carried,
        BTreeSet::from([
            (Some(next_item), Some("next_item".to_owned())),
            (Some(job_spec), Some("JobSpec".to_owned())),
        ])
    );

    let (refused, _, _, _) = accept("pub fn next_item(n: i64) -> i64 {\n    todo!()\n}\n");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("job_spec"), "{refused:?}");

    // The brief names the item whose row the host states for each node.
    let read = folder(&dir, &opening);
    let text = with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let owned: Vec<UnitKey> = vec!["src/lib.rs".parse().expect("unit")];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string()
        },
    );
    assert!(
        text.contains("`job_spec` (item `JobSpec`)")
            && text.contains("`next_item` (item `next_item`)"),
        "{text}"
    );
}

/// When a skeleton task owns multiple module copies and declares an associated constant (or item)
/// inside its owning type's sibling copy rather than the originally placed module, `Skeleton::accept`
/// auto-ties the node across sibling copies and migrates its `places` row cleanly.
#[test]
fn the_skeleton_accept_auto_ties_across_sibling_copies_and_migrates_places() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = format!("{CRATE}\npub const heading_follow_rule: int = 1\n");
    let dir = project(
        &opening,
        &[("project.fair", &design)],
        &[("Cargo.toml", MANIFEST)],
    );
    place(
        &dir,
        &opening,
        &[
            ("job_spec", "src/edit.rs"),
            ("next_item", "src/follow.rs"),
            ("heading_follow_rule", "src/follow.rs"),
        ],
    );
    let tree = part(&folder(&dir, &opening).at().expect("reads"));
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "mod edit;\nmod follow;\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/edit.rs"),
        "pub struct JobSpec {\n    pub id: i64,\n}\n\nimpl JobSpec {\n    pub const HEADING_FOLLOW_RULE: i64 = 1;\n}\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/follow.rs"),
        "pub fn next_item(n: i64) -> i64 {\n    let _ = n;\n    todo!()\n}\n",
    );

    let read = folder(&dir, &opening);
    let (refused, carried, places, rule_node) = with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, at| {
            let owned: Vec<UnitKey> = vec![
                "src/lib.rs".parse().expect("unit"),
                "src/edit.rs".parse().expect("unit"),
                "src/follow.rs".parse().expect("unit"),
            ];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let mut rows = at.editing();
            let wrote = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    &Submitted::default(),
                    &mut rows,
                )
                .expect("accept runs");
            let refused: Vec<String> = (wrote.refused().iter())
                .map(|words| fair_base::Plainly(words).to_string())
                .collect();
            let rule_node = node(at, "heading_follow_rule");
            let carried: Vec<(String, Option<String>)> = (rows.rows())
                .filter(|tie| {
                    tie.node() == Some(rule_node) && tie.role() == TieRole::code(CodeRole::CARRIES)
                })
                .map(|tie| {
                    (
                        tie.file().expect("file").path.to_string(),
                        tie.item().map(|item| item.as_str().to_owned()),
                    )
                })
                .collect();
            let places: Vec<String> = (rows.rows())
                .filter(|tie| {
                    tie.node() == Some(rule_node) && tie.role() == TieRole::code(CodeRole::PLACES)
                })
                .map(|tie| tie.file().expect("file").path.to_string())
                .collect();
            (refused, carried, places, rule_node)
        },
    );
    let _ = rule_node;
    assert!(refused.is_empty(), "expected 0 refusals, got {refused:?}");
    assert_eq!(
        carried,
        vec![(
            "src/edit.rs".to_owned(),
            Some("JobSpec::HEADING_FOLLOW_RULE".to_owned())
        )]
    );
    assert_eq!(places, vec!["src/edit.rs".to_owned()]);
}

/// Where the tree holds no copy of a module yet, the skeleton answers what the module lacks from the code it finds, which an import stubs the copy from: nothing where each placed node has its item, and the placed node that has none.
#[test]
fn a_module_with_no_copy_yet_lacks_what_its_found_code_lacks() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    for item in [Some("JobSpec"), None] {
        let dir = project(
            &opening,
            &[("project.fair", CRATE)],
            &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
        );
        place_carried(
            &dir,
            &opening,
            &[
                ("next_item", "src/lib.rs", Some("next_item")),
                ("job_spec", "src/lib.rs", item),
            ],
            "",
        );
        let read = folder(&dir, &opening);
        let (lacks, job_spec) = with_stage(
            &in_use,
            read.at().expect("reads"),
            "skeleton",
            |stage, at| {
                let unit: UnitKey = "src/lib.rs".parse().expect("unit");
                (
                    stage.unrealized(&unit).expect("reads"),
                    node(at, "job_spec"),
                )
            },
        );
        let lacking = match item {
            Some(_) => BTreeSet::new(),
            None => BTreeSet::from([job_spec]),
        };
        assert_eq!(lacks.nodes, lacking, "{item:?}");
    }
}

#[test]
fn a_map_result_placing_a_node_below_a_folder_no_module_holds_is_refused() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let owned: Vec<UnitKey> = ["next_item", "job_spec"]
                .iter()
                .map(|name| node(at, name).to_string().parse().expect("unit key"))
                .collect();
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let row = |node: &str, place: &str| StatedTie {
                node: node.parse().expect("cell"),
                place: Some(place.parse().expect("cell")),
                item: None,
                role: TieRole::code(CodeRole::PLACES),
                reason: None,
            };
            let submitted = |add: Vec<StatedTie>| Submitted {
                summary: SentWords::default(),
                ties: StatedTies {
                    add,
                    remove: Vec::new(),
                },
                departures: Departures::default(),
            };
            let orphan = submitted(vec![
                row("next_item", "src/x/y.rs"),
                row("job_spec", "src/lib.rs"),
            ]);
            let mut rows = at.editing();
            let wrote = stage
                .accept(&facts, at.design(), at.files(), changed, &orphan, &mut rows)
                .expect("accept runs");
            assert!(
                !wrote.refused().is_empty(),
                "a node placed in src/x/y.rs with no parent is refused"
            );
            let mut rows = at.editing();
            let parented = submitted(vec![
                row("next_item", "src/x/y.rs"),
                row("job_spec", "src/x.rs"),
            ]);
            let wrote = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    &parented,
                    &mut rows,
                )
                .expect("accept runs");
            assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
            assert_eq!(rows.rows().count(), 2);
        },
    );
}

#[test]
fn each_parent_body_task_waits_on_the_files_its_mods_name_and_the_brief_grants_only_its_tile() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = format!("{CRATE}const max_retries: int = 3\n");
    let dir = project(
        &opening,
        &[("project.fair", &design)],
        &[("Cargo.toml", MANIFEST)],
    );
    place(
        &dir,
        &opening,
        &[
            ("next_item", "src/lib.rs"),
            ("job_spec", "src/a.rs"),
            ("max_retries", "src/a/x.rs"),
        ],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let keys: Vec<UnitKey> = ["src/lib.rs", "src/a.rs", "src/a/x.rs"]
            .iter()
            .map(|key| key.parse().expect("unit"))
            .collect();
        let order = stage
            .order(&fair_layer::OrderFacts::made(&keys[..]))
            .expect("the order reads");
        let needs_content = |key: &UnitKey| -> Vec<fair_layer::Token> {
            order.get(key).map_or_else(Vec::new, |reads| {
                reads
                    .needs
                    .iter()
                    .filter(|tok| matches!(tok, fair_layer::Token::Content(_)))
                    .cloned()
                    .collect()
            })
        };
        let needs_oracle_count = |key: &UnitKey| -> usize {
            order.get(key).map_or(0, |reads| {
                reads
                    .needs
                    .iter()
                    .filter(|tok| matches!(tok, fair_layer::Token::Oracle(_)))
                    .count()
            })
        };
        assert_eq!(
            needs_content(&keys[0]),
            [fair_layer::Token::Content(path("src/a.rs"))]
        );
        assert_eq!(
            needs_content(&keys[1]),
            [fair_layer::Token::Content(path("src/a/x.rs"))]
        );
        assert_eq!(needs_content(&keys[2]), []);
        assert_eq!(needs_oracle_count(&keys[0]), 1);
        assert_eq!(needs_oracle_count(&keys[1]), 1);
        assert_eq!(needs_oracle_count(&keys[2]), 1);
        let owned = [keys[0].clone()];
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
        assert!(text.contains("`mod a;`"), "{text}");
        assert!(text.contains("concrete edit needed"), "{text}");
    });
}

#[test]
fn every_layers_brief_lists_the_declared_checks_for_the_crate() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let root_design = "\
# fair 1.0
deliver.check root_test { program = \"cargo\", args = [\"test\"] }
";
    let crate_design = "\
# fair
via deliver.code { path = \"../crates/a\" }
deliver.check crate_clippy { program = \"cargo\", args = [\"clippy\"] }
pub enum Flag = yes | no
";
    let dir = project(
        &opening,
        &[("project.fair", root_design), ("a/a.fair", crate_design)],
        &[
            ("crates/a/Cargo.toml", MANIFEST),
            ("crates/a/src/lib.rs", "pub enum Flag { Yes, No }\n"),
        ],
    );
    let read = folder(&dir, &opening);
    // `deliver.check` inside a crate folder is not a code node for `module_map` to place.
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, _| {
            let (_, map) = stage.units().expect("units");
            assert_eq!(
                map.len(),
                1,
                "only Flag should be a module_map unit, not deliver.check: {map:?}"
            );
        },
    );
    // `bodies` brief lists both crate-scoped and project-root declared checks.
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
        let owned = [lib_unit];
        let mut task = TaskFacts::made((&owned[..], Direction::Carry));
        task.stale = &owned[..];
        let brief = stage.brief(&task).expect("brief");
        let text = fair_base::Plainly(&brief).to_string();
        assert!(
            text.contains("`root_test`") && text.contains("`a.crate_clippy`"),
            "bodies brief must list both project-root and crate-scoped checks: {text}"
        );
        assert!(
            text.contains("`check` tool"),
            "bodies brief must tell workers to use the check tool: {text}"
        );
        assert!(!text.contains("Bash"), "{text}");
    });
    // The engine adds the same list to a layer whose own brief names none.
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let task = TaskFacts::made((&[][..], Direction::Carry));
            let text = fair_base::Plainly(&stage.brief(&task).expect("brief")).to_string();
            assert!(
                text.contains("`root_test`") && text.contains("`a.crate_clippy`"),
                "skeleton brief must list the declared checks: {text}"
            );
            assert!(!text.contains("Bash"), "{text}");
        },
    );
}

/// A crate's folder that declares a check beside its one function.
const CHECKED: &str = "\
# fair
via deliver.code { path = \"../app\" }
deliver.check lint { program = \"cargo\", args = [\"clippy\", \"-p\", \"app\"] }
section app
pub fn cap(x: int) → int = x + 10
";

/// The crate of [`CHECKED`], committed, with `cap` placed in `src/lib.rs` and carried by its item there, and its skeleton's copy `copy`.
fn checked_crate(opening: &Opening, copy: &str) -> fair_os::Scratch {
    let lib = "pub fn cap(x: i64) -> i64 {\n    x + 10\n}\n";
    let dir = project(
        opening,
        &[("app/app.fair", CHECKED)],
        &[("app/Cargo.toml", MANIFEST), ("app/src/lib.rs", lib)],
    );
    place_carried(&dir, opening, &[("app.cap", "src/lib.rs", Some("cap"))], "");
    let tree = part(&folder(&dir, opening).at().expect("reads"));
    put(&dir, &format!("{tree}skeleton/src/lib.rs"), copy);
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    dir
}

/// The line of a skeleton carry's brief of the copy of `src/lib.rs`.
fn lib_copy_line(in_use: &InUse, read: &Folder) -> String {
    with_stage(in_use, read.at().expect("reads"), "skeleton", |stage, _| {
        let owned: Vec<UnitKey> = vec!["src/lib.rs".parse().expect("unit")];
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
        (text.lines())
            .find(|line| line.contains("the copy of `src/lib.rs`"))
            .expect("the copy's line")
            .to_owned()
    })
}

/// A check is no node a crate's layers carry: the skeleton's brief names no node for it, its accept takes a copy with nothing for it, and the ties pass asks nothing of it.
#[test]
fn a_check_in_a_crate_folder_is_no_node_the_crate_carries() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let copy = "pub fn cap(x: i64) -> i64 {\n    todo!()\n}\n";
    let dir = checked_crate(&opening, copy);
    let read = folder(&dir, &opening);
    let carries = lib_copy_line(&in_use, &read);
    assert!(
        carries.contains("app.cap") && !carries.contains("lint"),
        "{carries}"
    );
    let refused = refused_carry(&in_use, &read, "skeleton", &["src/lib.rs"]);
    assert!(refused.is_empty(), "{refused:?}");
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let mut rows = at.editing();
        let wrote = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        assert_eq!(wrote.asked().collect::<Vec<_>>(), []);
    });
}

/// A `carries` row a project already holds of a check names a dead item: the skeleton finds the copy's item of it gone, its brief names the item, and its accept refuses the copy that keeps it and takes one that drops the item and the row.
#[test]
fn a_carries_row_of_a_check_names_a_dead_item() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let copy =
        "pub fn cap(x: i64) -> i64 {\n    todo!()\n}\n\npub const LINT: &[&str] = &[\"clippy\"];\n";
    let dir = checked_crate(&opening, copy);
    let lint = node(&folder(&dir, &opening).at().expect("reads"), "app.lint");
    place_carried(
        &dir,
        &opening,
        &[("app.cap", "src/lib.rs", Some("cap"))],
        &format!("{lint}\tKRATE:src/lib.rs\tLINT\tcarries\tworker\t\t\n"),
    );
    let read = folder(&dir, &opening);
    let lacks = with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            let unit: UnitKey = "src/lib.rs".parse().expect("unit");
            stage.unrealized(&unit).expect("reads")
        },
    );
    let items: Vec<String> = lacks.items.iter().map(ToString::to_string).collect();
    assert_eq!(
        (lacks.nodes, items),
        (BTreeSet::new(), vec!["LINT".to_owned()])
    );
    let keeps = lib_copy_line(&in_use, &read);
    assert!(keeps.contains("`LINT`"), "{keeps}");
    let refused = refused_carry(&in_use, &read, "skeleton", &["src/lib.rs"]);
    assert!(
        refused.iter().any(|text| text.contains("`LINT`")),
        "{refused:?}"
    );
    let tree = part(&read.at().expect("reads"));
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "pub fn cap(x: i64) -> i64 {\n    todo!()\n}\n",
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, at| {
            let owned: Vec<UnitKey> = vec!["src/lib.rs".parse().expect("unit")];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let dropped = Submitted {
                summary: SentWords::default(),
                ties: StatedTies {
                    add: Vec::new(),
                    remove: vec![StatedTie {
                        node: lint.to_string().parse().expect("cell"),
                        place: Some("src/lib.rs".parse().expect("cell")),
                        item: Some("LINT".parse().expect("cell")),
                        role: TieRole::code(CodeRole::CARRIES),
                        reason: None,
                    }],
                },
                departures: Departures::default(),
            };
            let mut rows = at.editing();
            let wrote = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    &dropped,
                    &mut rows,
                )
                .expect("accept runs");
            assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
        },
    );
}

/// A held `none` row of a check stays and checks clean, and no layer plans a unit, dead item or tie question for it.
#[test]
fn a_none_row_of_a_check_checks_clean_and_plans_nothing() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let copy = "pub fn cap(x: i64) -> i64 {\n    todo!()\n}\n";
    let dir = checked_crate(&opening, copy);
    let lint = node(&folder(&dir, &opening).at().expect("reads"), "app.lint");
    let cap = node(&folder(&dir, &opening).at().expect("reads"), "app.cap");
    place_carried(
        &dir,
        &opening,
        &[("app.cap", "src/lib.rs", Some("cap"))],
        &format!("{lint}\t\t\tnone\tworker\t\tcheck declaration\n"),
    );
    git(dir.path(), &["add", "design/meta/ties.tsv"]);
    git(
        dir.path(),
        &["commit", "-q", "-m", "Hold none row for check"],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let mut stated = at.findings().expect("project findings");
    let revision = in_use.read(at);
    for layer in in_use.layers() {
        for stage in revision.of_layer(layer) {
            stated.extend(stage.findings().expect("stage findings"));
        }
    }
    let checked = revision.at().design().check(stated);
    assert!(
        (checked.findings().iter()).all(|found| !found.severity().fails()),
        "expected clean check, got: {:?}",
        checked.findings()
    );
    let cap_unit: UnitKey = cap.to_string().parse().expect("unit");
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, _| {
            assert_eq!(
                units(stage).into_keys().collect::<Vec<_>>(),
                vec![cap_unit.clone()]
            );
        },
    );
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
    for layer in ["skeleton", "bodies"] {
        with_stage(&in_use, read.at().expect("reads"), layer, |stage, _| {
            let lacks = stage.unrealized(&lib_unit).expect("unrealized");
            assert!(
                lacks.nodes.is_empty() && lacks.items.is_empty(),
                "{layer} unrealized: {lacks:?}"
            );
        });
    }
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        assert_eq!(stage.open_count().expect("open count"), 0);
        let mut rows = at.editing();
        let wrote = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        assert_eq!(wrote.asked().collect::<Vec<_>>(), []);
        let stays = rows
            .of_node(lint)
            .any(|(row, _)| row.role() == TieRole::NONE);
        assert!(stays, "none row for deliver.check must stay");
    });
}

#[test]
fn module_map_accepts_none_tie_and_clears_unrealized_finding() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
record helper_state { id: int }
record job_spec { id: int }
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let none_tie = |key: NodeKey, reason: &str| StatedTie {
        node: key.to_string().parse().expect("cell"),
        role: TieRole::NONE,
        place: None,
        item: None,
        reason: Some(reason.parse().expect("cell")),
    };
    let read = folder(&dir, &opening);
    let table = with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let (helper_key, spec_key) = (node(at, "helper_state"), node(at, "job_spec"));
            let owned = [helper_key.to_string().parse().expect("unit")];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let run = |tie: StatedTie| {
                let mut rows = at.editing();
                let submitted = Submitted {
                    ties: StatedTies {
                        add: vec![tie],
                        remove: Vec::new(),
                    },
                    ..Submitted::default()
                };
                let out = stage
                    .accept(
                        &facts,
                        at.design(),
                        at.files(),
                        changed,
                        &submitted,
                        &mut rows,
                    )
                    .expect("accept runs");
                (out.refused().len(), rows.table())
            };
            assert!(run(none_tie(spec_key, "scaffold only")).0 > 0);
            let (refused, table) = run(none_tie(helper_key, "abstract spec record"));
            assert_eq!(refused, 0);
            table.expect("ties written")
        },
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&table)
        .expect("writes ties");

    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let (helper_key, spec_key) = (node(at, "helper_state"), node(at, "job_spec"));
            let noted = stage.noted().expect("noted");
            assert!(
                !noted
                    .iter()
                    .any(|n| matches!(n.at(), fair_layer::RowAt::Node(k) if *k == helper_key))
            );
            assert!(
                noted
                    .iter()
                    .any(|n| matches!(n.at(), fair_layer::RowAt::Node(k) if *k == spec_key))
            );
            let unit_map = units(stage);
            let helper_unit: UnitKey = helper_key.to_string().parse().expect("unit");
            let spec_unit: UnitKey = spec_key.to_string().parse().expect("unit");
            assert_eq!(
                unit_map[&helper_unit].reads(),
                &[(
                    fair_base::PartKey::Section(helper_key),
                    fair_layer::PartRead::Presence,
                )]
            );
            assert_eq!(
                unit_map[&spec_unit].reads(),
                &[(
                    fair_base::PartKey::Section(spec_key),
                    fair_layer::PartRead::Content,
                )]
            );
        },
    );
}

#[test]
fn module_map_refuses_none_tie_on_owned_pub_api_node() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
use std.observed { observed }
pub record PublicApi { id: int }
pub fn world_fact → bool
  via observed { by = filesystem }
record PrivateState { n: int }
fn private_helper(n: int) → int = n + 1
interface InternalPort
  op ping(int) → int
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let none_tie = |key: NodeKey, reason: &str| StatedTie {
        node: key.to_string().parse().expect("cell"),
        role: TieRole::NONE,
        place: None,
        item: None,
        reason: Some(reason.parse().expect("cell")),
    };
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let pub_key = node(at, "PublicApi");
            let obs_key = node(at, "world_fact");
            let priv_state_key = node(at, "PrivateState");
            let priv_fn_key = node(at, "private_helper");
            let priv_iface_key = node(at, "InternalPort");
            let map_units = units(stage);
            let priv_fn_unit: UnitKey = priv_fn_key.to_string().parse().expect("unit");
            let priv_state_unit: UnitKey = priv_state_key.to_string().parse().expect("unit");
            assert!(
                !map_units.contains_key(&priv_fn_unit),
                "private top-level fn must not produce a module_map placement unit"
            );
            assert!(
                !map_units.contains_key(&priv_state_unit),
                "private top-level record in pub-bearing crate must govern rather than produce a module_map placement unit"
            );
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let try_none = |key: NodeKey| {
                let owned = [key.to_string().parse().expect("unit")];
                let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
                facts.stale = &owned[..];
                let mut rows = at.editing();
                let submitted = Submitted {
                    ties: StatedTies {
                        add: vec![none_tie(key, "not implemented")],
                        remove: Vec::new(),
                    },
                    ..Submitted::default()
                };
                let out = stage
                    .accept(
                        &facts,
                        at.design(),
                        at.files(),
                        changed,
                        &submitted,
                        &mut rows,
                    )
                    .expect("accept runs");
                out.refused().len()
            };
            assert!(
                try_none(pub_key) > 0,
                "owned pub record must not be accepted as none"
            );
            assert_eq!(try_none(obs_key), 0, "via observed pub fn may be tied none");
            assert_eq!(
                try_none(priv_iface_key),
                0,
                "non-pub interface may be tied none"
            );
        },
    );
}

#[test]
fn skeleton_and_bodies_briefs_distinguish_fair_pub_from_rust_pub() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[
            ("Cargo.toml", MANIFEST),
            ("clippy.toml", "disallowed-methods = []\n"),
            ("src/lib.rs", LIB),
            ("tests/smoke.rs", "#[test]\nfn checks_api() {}\n"),
        ],
    );
    place(&dir, &opening, &[("next_item", "src/lib.rs")]);
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let owned = [node(at, "job_spec").to_string().parse().expect("unit")];
            let mut task = TaskFacts::made((&owned[..], Direction::Carry));
            task.stale = &owned[..];
            let text = fair_base::Plainly(&stage.brief(&task).expect("brief")).to_string();
            assert!(
                text.contains("`Cargo.toml`")
                    && text.contains("`clippy.toml`")
                    && text.contains("`tests/smoke.rs`"),
                "module_map brief must list manifest, lint config, and existing tests: {text}"
            );
        },
    );
    for layer_name in ["skeleton", "bodies"] {
        with_stage(
            &in_use,
            read.at().expect("reads"),
            layer_name,
            |stage, _| {
                let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
                let owned = [lib_unit];
                let mut task = TaskFacts::made((&owned[..], Direction::Carry));
                task.stale = &owned[..];
                task.fresh = true;
                let brief = stage.brief(&task).expect("brief");
                let text = fair_base::Plainly(&brief).to_string();
                assert!(
                    !text.contains("`pub` design nodes are `pub` in Rust")
                        && !text.contains("`pub` nodes are `pub`"),
                    "{layer_name} brief must not force .fair pub into Rust pub: {text}"
                );
                assert!(
                    text.contains("design visibility") || text.contains("design-module visibility"),
                    "{layer_name} brief should explain .fair pub vs Rust visibility: {text}"
                );
                if layer_name == "skeleton" {
                    assert!(
                        text.contains("`Cargo.toml`") && text.contains("`tests/smoke.rs`"),
                        "skeleton brief must list manifest and existing tests: {text}"
                    );
                }
            },
        );
    }
}

#[test]
fn deliver_code_validates_lang_enum_and_rust_params() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");

    // Valid `lang = rust` and supported Rust `params` pass check and appear in `module_map` brief.
    let valid_design = "# fair 1.0\nvia deliver.code { path = \"..\", lang = rust, params = { \"edition=2024\", \"lints=pedantic\" } }\nfn ping(x: int) → int = x\n";
    let dir = project(
        &opening,
        &[("project.fair", valid_design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let checked = at.design().check(Vec::new());
    assert!(
        checked.findings().is_empty(),
        "valid deliver.code must have no design findings: {:?}",
        checked.findings()
    );
    with_stage(&in_use, at, "bodies", |stage, at| {
        let stated = stage.findings().expect("the check");
        let checked = at.design().check(stated);
        let codes: Vec<String> = (checked.findings().iter())
            .map(|finding| finding.key().code.to_string())
            .collect();
        assert!(
            !codes.iter().any(|c| c == "code.param"),
            "valid rust params must produce no code.param finding: {codes:?}"
        );
    });
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let owned = [node(at, "ping").to_string().parse().expect("unit")];
            let mut task = TaskFacts::made((&owned[..], Direction::Carry));
            task.stale = &owned[..];
            let text = fair_base::Plainly(&stage.brief(&task).expect("brief")).to_string();
            assert!(
                text.contains("Implementor: `rust`") && text.contains("`edition=2024`"),
                "module_map brief must surface implementor and params: {text}"
            );
        },
    );

    // An unknown implementor in `lang` fails `.fair` checking because `deliver.code_lang` knows only implemented targets.
    let bad_lang = "# fair 1.0\nvia deliver.code { path = \"..\", lang = python }\nfn ping(x: int) → int = x\n";
    let bad_lang_dir = project(
        &opening,
        &[("project.fair", bad_lang)],
        &[("Cargo.toml", MANIFEST)],
    );
    let bad_lang_read = folder(&bad_lang_dir, &opening);
    let bad_lang_at = bad_lang_read.at().expect("reads");
    let bad_lang_checked = bad_lang_at.design().check(Vec::new());
    assert!(
        !bad_lang_checked.findings().is_empty(),
        "unimplemented lang variant must fail design check"
    );

    // An unknown Rust param raises `code.param`.
    let bad_param = "# fair 1.0\nvia deliver.code { path = \"..\", lang = rust, params = { \"unknown=1\" } }\nfn ping(x: int) → int = x\n";
    let bad_param_dir = project(
        &opening,
        &[("project.fair", bad_param)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", LIB)],
    );
    let bad_param_read = folder(&bad_param_dir, &opening);
    with_stage(
        &in_use,
        bad_param_read.at().expect("reads"),
        "bodies",
        |stage, at| {
            let stated = stage.findings().expect("the check");
            let checked = at.design().check(stated);
            let codes: Vec<String> = (checked.findings().iter())
                .map(|finding| finding.key().code.to_string())
                .collect();
            assert!(
                codes.iter().any(|c| c == "code.param"),
                "unknown rust param must raise code.param: {codes:?}"
            );
        },
    );
}

#[test]
fn skeleton_and_bodies_accept_refuse_omitted_stale_module_files() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", CRATE)],
        &[("Cargo.toml", MANIFEST)],
    );
    place(
        &dir,
        &opening,
        &[("next_item", "src/color.rs"), ("job_spec", "src/lib.rs")],
    );

    // 1. Skeleton carry omitting a stale module copy is refused.
    let read = folder(&dir, &opening);
    let refused = refused_carry(&in_use, &read, "skeleton", &["src/lib.rs", "src/color.rs"]);
    assert!(
        refused
            .iter()
            .any(|text| text.contains("skeleton/src/lib.rs") && text.contains("was not written")),
        "expected missing skeleton copy refusal for src/lib.rs: {refused:?}"
    );
    assert!(
        refused
            .iter()
            .any(|text| text.contains("skeleton/src/color.rs") && text.contains("was not written")),
        "expected missing skeleton copy refusal for src/color.rs: {refused:?}"
    );

    // 2. Bodies carry omitting a stale module whose skeleton has only `mod` declarations is refused.
    let tree = part(&read.at().expect("reads"));
    put(&dir, &format!("{tree}skeleton/src/lib.rs"), "mod color;\n");
    let read = folder(&dir, &opening);
    let refused = refused_carry(&in_use, &read, "bodies", &["src/lib.rs"]);
    assert!(
        refused
            .iter()
            .any(|text| text.contains("src/lib.rs") && text.contains("was not written")),
        "expected missing body module refusal for src/lib.rs: {refused:?}"
    );
}

#[test]
fn covering_code_deliverables_split_conceptual_folder_across_packages() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let root = "# fair 1.0\n\
        deliver.code pkg_a { path = \"../crates/a\", lang = rust, reach = internals, covers = { domain.alpha } }\n\
        deliver.code pkg_b { path = \"../crates/b\", lang = rust, reach = internals, covers = { domain.beta } }\n";
    let domain = "# fair\n\
        section alpha\n\
        pub fn alpha_fn(x: int) → int = x + 1\n\
        section beta\n\
        pub fn beta_fn(x: int) → int = x + 2\n";
    let dir = project(
        &opening,
        &[("project.fair", root), ("domain/domain.fair", domain)],
        &[
            (
                "crates/a/Cargo.toml",
                "[package]\nname = \"pkg-a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/a/src/lib.rs",
                "pub fn alpha_fn(x: i64) -> i64 { x + 1 }\n",
            ),
            (
                "crates/b/Cargo.toml",
                "[package]\nname = \"pkg-b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/b/src/lib.rs",
                "pub fn beta_fn(x: i64) -> i64 { x + 2 }\n",
            ),
        ],
    );
    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let design = revision.at().design();
    let alpha_key = design
        .resolve(&"domain.alpha_fn".parse().expect("alpha_fn"))
        .expect("alpha key");
    let beta_key = design
        .resolve(&"domain.beta_fn".parse().expect("beta_fn"))
        .expect("beta key");

    let mut stated = Vec::new();
    for layer in in_use.layers() {
        for stage in revision.of_layer(layer) {
            stated.extend(stage.findings().expect("findings"));
        }
    }
    let checked = design.check(stated);
    let errors: Vec<String> = (checked.findings().iter())
        .map(ToString::to_string)
        .collect();
    assert!(errors.is_empty(), "expected clean check, got: {errors:?}");

    let mm_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "module_map")
        .expect("module_map layer");
    let mut seen = BTreeMap::new();
    for stage in revision.of_layer(mm_layer) {
        let path = design
            .deliverables()
            .get(&stage.stage().deliverable)
            .expect("deliverable")
            .entry()
            .to_string();
        let unit_keys: BTreeSet<UnitKey> = units(stage.as_ref()).into_keys().collect();
        seen.insert(path, unit_keys);
    }
    let a_units = seen.get("crates/a/").expect("pkg_a module_map units");
    let b_units = seen.get("crates/b/").expect("pkg_b module_map units");
    assert!(
        a_units.contains(&UnitKey::of_part(&fair_base::PartKey::Section(alpha_key))),
        "pkg_a must cover alpha_fn: {a_units:?}"
    );
    assert!(
        !a_units.contains(&UnitKey::of_part(&fair_base::PartKey::Section(beta_key))),
        "pkg_a must not cover beta_fn: {a_units:?}"
    );
    assert!(
        b_units.contains(&UnitKey::of_part(&fair_base::PartKey::Section(beta_key))),
        "pkg_b must cover beta_fn: {b_units:?}"
    );
    assert!(
        !b_units.contains(&UnitKey::of_part(&fair_base::PartKey::Section(alpha_key))),
        "pkg_b must not cover alpha_fn: {b_units:?}"
    );
}

fn shared_consumer_fixture(
    opening: &fair_project::Opening,
) -> (
    fair_os::Scratch,
    fair_base::NodeKey,
    fair_base::NodeKey,
    fair_base::NodeKey,
    fair_base::NodeKey,
) {
    let dir = project(
        opening,
        &[
            ("project.fair", "# fair 1.0\n"),
            (
                "shared/shared.fair",
                "# fair\nvia deliver.code { path = \"../crates/shared\", lang = rust }\npub record Token { raw: text }\n",
            ),
            (
                "consumer/consumer.fair",
                "# fair\nvia deliver.code { path = \"../crates/consumer\", lang = rust }\nuse shared { Token }\npub fn inspect(t: Token) = t.raw\n",
            ),
        ],
        &[
            (
                "crates/shared/Cargo.toml",
                "[package]\nname = \"shared\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/shared/src/lib.rs",
                "pub struct Token { pub raw: String }\n",
            ),
            (
                "crates/consumer/Cargo.toml",
                "[package]\nname = \"consumer\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nshared = { path = \"../shared\" }\n",
            ),
            (
                "crates/consumer/src/lib.rs",
                "pub fn inspect(t: &shared::Token) -> &str { &t.raw }\n",
            ),
        ],
    );
    let read = folder(&dir, opening);
    let at = read.at().expect("reads");
    let shared_deliv = (at.design().deliverables().iter())
        .find(|d| d.entry().to_string() == "crates/shared/")
        .expect("shared deliverable")
        .key;
    let consumer_deliv = (at.design().deliverables().iter())
        .find(|d| d.entry().to_string() == "crates/consumer/")
        .expect("consumer deliverable")
        .key;
    let token_key = at
        .design()
        .resolve(&"shared.Token".parse().expect("Token"))
        .expect("Token key");
    let inspect_key = at
        .design()
        .resolve(&"consumer.inspect".parse().expect("inspect"))
        .expect("inspect key");
    (dir, shared_deliv, consumer_deliv, token_key, inspect_key)
}

#[test]
fn use_imports_surface_shared_bindings_in_code_briefs() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let (dir, shared_deliv, consumer_deliv, token_key, inspect_key) =
        shared_consumer_fixture(&opening);

    let skel_rel = format!(".fair/layers/{shared_deliv}/skeleton/src/lib.rs");
    let skel_path = dir.path().join(&skel_rel);
    fair_os::Disk::make_dir(skel_path.parent().expect("parent")).expect("mkdir");
    skel_path
        .write_whole(&fair_form::Whole(
            "pub struct Token { pub raw: String }\n".to_owned(),
        ))
        .expect("writes skeleton");
    let ties_text = format!(
        "# fair-ties 1\n{token_key}\t{shared_deliv}:src/lib.rs\tToken\tcarries\tworker\t\t\n{inspect_key}\t{consumer_deliv}:src/lib.rs\tinspect\tcarries\tworker\t\t\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&fair_form::Whole(ties_text))
        .expect("writes ties");

    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    for layer_name in ["module_map", "bodies"] {
        let layer = in_use
            .layers()
            .find(|one| one.name().name().as_str() == layer_name)
            .expect("layer");
        let consumer_stage = revision
            .of_layer(layer)
            .find(|s| s.stage().deliverable == consumer_deliv)
            .expect("consumer stage");
        let all_units: Vec<UnitKey> = units(consumer_stage.as_ref()).into_keys().collect();
        let mut facts = TaskFacts::made((&all_units[..], Direction::Carry));
        facts.stale = &all_units[..];
        let brief = fair_base::Plainly(&consumer_stage.brief(&facts).expect("brief")).to_string();
        assert!(
            brief.contains("Shared vocabulary from imported packages"),
            "{brief}"
        );
        assert!(
            brief.contains(
                "`shared.Token` -> `crates/shared/src/lib.rs`: `Token` (`pub struct Token"
            ),
            "{brief}"
        );
        assert!(brief.contains(&skel_rel), "{brief}");
    }
}

#[test]
fn duplicate_carry_for_imported_node_is_flagged() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let (dir, shared_deliv, consumer_deliv, token_key, inspect_key) =
        shared_consumer_fixture(&opening);
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");

    let clean_ties = format!(
        "# fair-ties 1\n{token_key}\t{shared_deliv}:src/lib.rs\tToken\tcarries\tworker\t\t\n{inspect_key}\t{consumer_deliv}:src/lib.rs\tinspect\tcarries\tworker\t\t\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&fair_form::Whole(clean_ties))
        .expect("writes ties");
    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let consumer_bodies = revision
        .of_layer(bodies_layer)
        .find(|s| s.stage().deliverable == consumer_deliv)
        .expect("consumer bodies");
    let rendered: Vec<String> = revision
        .at()
        .design()
        .check(consumer_bodies.findings().expect("findings"))
        .findings()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        !rendered.iter().any(|f| f.contains("code.duplicate_carry")),
        "{rendered:?}"
    );

    let dup_ties = format!(
        "# fair-ties 1\n{token_key}\t{shared_deliv}:src/lib.rs\tToken\tcarries\tworker\t\t\n{token_key}\t{consumer_deliv}:src/lib.rs\tinspect\tcarries\tworker\t\t\n{inspect_key}\t{consumer_deliv}:src/lib.rs\tinspect\tcarries\tworker\t\t\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&fair_form::Whole(dup_ties))
        .expect("writes dup ties");
    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let consumer_bodies = revision
        .of_layer(bodies_layer)
        .find(|s| s.stage().deliverable == consumer_deliv)
        .expect("consumer bodies");
    let rendered: Vec<String> = revision
        .at()
        .design()
        .check(consumer_bodies.findings().expect("findings"))
        .findings()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        rendered.iter().any(|f| f.contains("code.duplicate_carry")),
        "{rendered:?}"
    );
}

#[test]
fn an_impl_of_another_packages_trait_carries_its_op_beside_the_trait() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[
            ("project.fair", "# fair 1.0\n"),
            (
                "shared/shared.fair",
                "# fair\nvia deliver.code { path = \"../crates/shared\", lang = rust }\npub interface Files\n  op Read(int) → bool\n",
            ),
            (
                "consumer/consumer.fair",
                "# fair\nvia deliver.code { path = \"../crates/consumer\", lang = rust }\nuse shared { Files }\npub record Disk {}\n",
            ),
        ],
        &[
            (
                "crates/shared/Cargo.toml",
                "[package]\nname = \"shared\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/shared/src/lib.rs",
                "pub trait Files { fn read(at: u32) -> bool; }\n",
            ),
            (
                "crates/consumer/Cargo.toml",
                "[package]\nname = \"consumer\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nshared = { path = \"../shared\" }\n",
            ),
            (
                "crates/consumer/src/lib.rs",
                "pub struct Disk;\nimpl shared::Files for Disk { fn read(at: u32) -> bool { at > 0 } }\npub fn read(at: u32) -> bool { at > 0 }\n",
            ),
        ],
    );
    let read = folder(&dir, &opening);
    let (shared, consumer, op) = {
        let at = read.at().expect("reads");
        let of = |entry: &str| {
            let deliverables = at.design().deliverables();
            let mut each = deliverables.iter();
            each.find(|one| one.entry().to_string() == entry)
                .expect("a deliverable")
                .key
        };
        let op = "shared.Files.Read".parse().expect("the op");
        let op = at.design().resolve(&op).expect("its key");
        (of("crates/shared/"), of("crates/consumer/"), op)
    };
    for (item, duplicate) in [("<Disk as shared::Files>::read", false), ("read", true)] {
        let ties = format!(
            "# fair-ties 1\n{op}\t{shared}:src/lib.rs\tFiles::read\tcarries\tworker\t\t\n{op}\t{consumer}:src/lib.rs\t{item}\tcarries\tworker\t\t\n"
        );
        (dir.path().join("design/meta/ties.tsv"))
            .write_whole(&fair_form::Whole(ties))
            .expect("writes ties");
        let read = folder(&dir, &opening);
        let revision = in_use.read(read.at().expect("reads"));
        let bodies = in_use
            .layers()
            .find(|one| one.name().name().as_str() == "bodies")
            .expect("bodies");
        let bodies = revision
            .of_layer(bodies)
            .find(|stage| stage.stage().deliverable == consumer)
            .expect("the consumer's bodies");
        let stated = bodies.findings().expect("findings");
        let checked = revision.at().design().check(stated);
        let found = (checked.findings().iter())
            .any(|found| found.to_string().contains("code.duplicate_carry"));
        assert_eq!(found, duplicate, "{item}: {:?}", checked.findings());
    }
}

#[test]
fn out_of_scope_ties_are_ignored_in_bodies_and_units() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let (dir, _, consumer_deliv, token_key, inspect_key) = shared_consumer_fixture(&opening);

    // Consumer crate covers only `consumer`, not `shared.Token`. A stale `places`/`carries` row
    // tying `shared.Token` to `consumer/src/lib.rs` must not leak into `bodies` units or briefs.
    let stale_ties = format!(
        "# fair-ties 1\n{token_key}\t{consumer_deliv}:src/lib.rs\t\tplaces\tworker\t\t\n{token_key}\t{consumer_deliv}:src/lib.rs\tstale_token\tcarries\tworker\t\t\n{inspect_key}\t{consumer_deliv}:src/lib.rs\t\tplaces\tworker\t\t\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&fair_form::Whole(stale_ties))
        .expect("writes ties");

    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let consumer_bodies = revision
        .of_layer(bodies_layer)
        .find(|s| s.stage().deliverable == consumer_deliv)
        .expect("consumer bodies");
    let unit_map = units(consumer_bodies.as_ref());
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
    assert!(
        !unit_map[&lib_unit]
            .reads()
            .iter()
            .any(|(part, _)| *part == fair_base::PartKey::Section(token_key)),
        "out-of-scope node must not appear in bodies unit reads: {:?}",
        unit_map[&lib_unit].reads()
    );
    let owned = [lib_unit];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    let brief = fair_base::Plainly(&consumer_bodies.brief(&facts).expect("brief")).to_string();
    assert!(
        !brief.contains("`shared.Token`"),
        "out-of-scope tie must not appear as carried node in bodies brief: {brief}"
    );
}

#[test]
fn transitive_cargo_path_deps_order_bodies_and_surface_downstream_checks() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let root = "\
# fair 1.0
deliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"crates/code/Cargo.toml\", \"--workspace\"] }
deliver.check repo_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"crates/repo/Cargo.toml\", \"--workspace\"] }
deliver.check sessions_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path=crates/sessions/Cargo.toml\", \"--workspace\"] }
";
    let alpha_fair = "# fair\nvia deliver.code { path = \"../crates/code/alpha\" }\npub const alpha_n: int = 1\n";
    let mid_fair =
        "# fair\nvia deliver.code { path = \"../crates/repo/mid\" }\npub const mid_n: int = 2\n";
    let leaf_fair = "# fair\nvia deliver.code { path = \"../crates/sessions/leaf\" }\npub const leaf_n: int = 3\n";
    let alpha_toml = "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n";
    let mid_toml = "[package]\nname = \"mid\"\nversion = \"0.1.0\"\n[dependencies]\nalpha = { path = \"../../code/alpha\" }\n";
    let leaf_toml = "[package]\nname = \"leaf\"\nversion = \"0.1.0\"\n[dependencies]\nmid = { path = \"../../repo/mid\" }\n";
    let dir = project(
        &opening,
        &[
            ("project.fair", root),
            ("alpha/alpha.fair", alpha_fair),
            ("mid/mid.fair", mid_fair),
            ("leaf/leaf.fair", leaf_fair),
        ],
        &[
            ("crates/code/alpha/Cargo.toml", alpha_toml),
            (
                "crates/code/alpha/src/lib.rs",
                "pub const ALPHA_N: i64 = 1;\n",
            ),
            ("crates/repo/mid/Cargo.toml", mid_toml),
            ("crates/repo/mid/src/lib.rs", "pub const MID_N: i64 = 2;\n"),
            ("crates/sessions/leaf/Cargo.toml", leaf_toml),
            (
                "crates/sessions/leaf/src/lib.rs",
                "pub const LEAF_N: i64 = 3;\n",
            ),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let delivs: BTreeMap<String, fair_base::NodeKey> = at
        .design()
        .deliverables()
        .iter()
        .map(|d| {
            (
                d.entry().to_string().trim_end_matches('/').to_owned(),
                d.key,
            )
        })
        .collect();
    let (alpha_deliv, mid_deliv, leaf_deliv) = (
        delivs["crates/code/alpha"],
        delivs["crates/repo/mid"],
        delivs["crates/sessions/leaf"],
    );
    let revision = in_use.read(at);
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");

    // leaf depends on alpha transitively through mid's Cargo.toml (with zero .fair `use`).
    let leaf_bodies = revision
        .of_layer(bodies_layer)
        .find(|s| s.stage().deliverable == leaf_deliv)
        .expect("leaf bodies");
    let order = leaf_bodies
        .order(&fair_layer::OrderFacts::made(std::slice::from_ref(
            &lib_unit,
        )))
        .expect("leaf order");
    let leaf_needs = &order[&lib_unit].needs;
    let tok = |k| fair_layer::Token::Part(fair_base::PartKey::Section(k));
    assert!(leaf_needs.contains(&tok(mid_deliv)), "{leaf_needs:?}");
    assert!(leaf_needs.contains(&tok(alpha_deliv)), "{leaf_needs:?}");
    assert!(!leaf_needs.contains(&tok(leaf_deliv)), "{leaf_needs:?}");

    // alpha's brief lists downstream consumer crates/repo/mid and its downstream check repo_lint (not code_lint).
    let owned = [lib_unit];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    assert_downstream_consumer_briefs(&in_use, &revision, alpha_deliv, leaf_deliv, &facts);
}

fn assert_downstream_consumer_briefs(
    in_use: &InUse,
    revision: &fair_layer::engine::Revision<'_>,
    alpha_deliv: NodeKey,
    leaf_deliv: NodeKey,
    facts: &TaskFacts<'_>,
) {
    let mut bodies_layer = None;
    for name in ["skeleton", "bodies"] {
        let layer = in_use
            .layers()
            .find(|one| one.name().name().as_str() == name)
            .expect(name);
        if name == "bodies" {
            bodies_layer = Some(layer);
        }
        let alpha_stage = revision
            .of_layer(layer)
            .find(|s| s.stage().deliverable == alpha_deliv)
            .expect("alpha stage");
        let brief = fair_base::Plainly(&alpha_stage.brief(facts).expect("brief")).to_string();
        assert!(brief.contains("`crates/repo/mid/`"), "{brief}");
        assert!(
            brief.contains(
                "verify downstream callers compile against your public API: `repo_lint`."
            ),
            "{brief}"
        );
        let list_pos = brief.find("- `crates/repo/mid/`").expect("consumer bullet");
        let note_pos = brief
            .find("Where `.fair` declares the public API, follow the design.")
            .expect("scoped design note");
        assert!(
            note_pos > list_pos,
            "consumer note should sit after the consumer list:\n{brief}"
        );
        assert!(
            brief.contains("For Rust details `.fair` cannot express (lifetimes, borrows, iterators, traits, and concrete workspace error types), match the downstream consumers listed above."),
            "{name} brief must scope consumer matching to Rust-only details:\n{brief}"
        );
    }
    let leaf_bodies = revision
        .of_layer(bodies_layer.expect("bodies"))
        .find(|s| s.stage().deliverable == leaf_deliv)
        .expect("leaf bodies");
    let leaf_brief = fair_base::Plainly(&leaf_bodies.brief(facts).expect("brief")).to_string();
    assert!(
        !leaf_brief.contains("Downstream consumers")
            && !leaf_brief.contains("For Rust details `.fair` cannot express"),
        "crate with no downstream consumers must omit downstream consumer guidance:\n{leaf_brief}"
    );
}

fn run_adopted_bodies_accept(
    design_text: &str,
    lib_src: &str,
    skel_src: &str,
    ties: Vec<fair_project::StatedTie>,
) -> Vec<String> {
    use fair_base::{RepoPath, SentWords};
    use fair_layer::{ChangedFiles, Direction, TaskFacts, UnitKey};
    use fair_project::{Departures, StatedTies, Submitted};

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = project(
        &opening,
        &[("project.fair", design_text)],
        &[
            ("crates/alpha/Cargo.toml", MANIFEST),
            ("crates/alpha/src/lib.rs", lib_src),
            (".fair/code/alpha/skeleton/src/lib.rs", skel_src),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let revision = in_use.read(at);
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let stage = revision.of_layer(bodies_layer).next().expect("bodies");
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
    let owned = [lib_unit];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    facts.fresh = true;
    let lib_path: RepoPath = "crates/alpha/src/lib.rs".parse().expect("path");
    let changed_set = BTreeSet::from([lib_path]);
    let changed = ChangedFiles::new(revision.at().files(), &changed_set);
    let submitted = Submitted {
        summary: SentWords::default(),
        ties: StatedTies {
            add: ties,
            remove: Vec::new(),
        },
        departures: Departures::default(),
    };
    let mut rows = revision.at().editing();
    stage
        .accept(
            &facts,
            revision.at().design(),
            revision.at().files(),
            changed,
            &submitted,
            &mut rows,
        )
        .expect("accept runs")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect()
}

#[test]
fn bodies_accept_refuses_allow_dead_code_and_production_unwrap_but_allows_cfg_test() {
    use fair_project::StatedTie;
    use fair_ties::{CodeRole, TieRole};

    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let skel = "pub fn val(x: i64) -> i64 { todo!() }\n";
    let run_accept = |lib_src: &str| {
        let mut add = vec![StatedTie {
            node: "val".parse().expect("cell"),
            place: Some("src/lib.rs".parse().expect("cell")),
            item: Some("val".parse().expect("cell")),
            role: TieRole::code(CodeRole::CARRIES),
            reason: None,
        }];
        if lib_src.contains("fn ok()") {
            add.push(StatedTie {
                node: "val".parse().expect("cell"),
                place: Some("src/lib.rs".parse().expect("cell")),
                item: Some("tests::ok".parse().expect("cell")),
                role: TieRole::code(CodeRole::TESTS),
                reason: Some("corner_case: checks identity".parse().expect("cell")),
            });
        }
        run_adopted_bodies_accept(design, lib_src, skel, add)
    };

    let dirty =
        run_accept("#![allow(dead_code)]\npub fn val(x: i64) -> i64 { Some(x).unwrap() }\n");
    assert!(
        dirty.iter().any(|s| s.contains("`allow`")),
        "expected #![allow(dead_code)] refusal: {dirty:?}"
    );
    assert!(
        dirty.iter().any(|s| s.contains("panic")),
        "expected .unwrap() refusal: {dirty:?}"
    );

    let expect_dead = run_accept(
        "#![expect(dead_code, reason = \"unused mirrors\")]\npub fn val(x: i64) -> i64 { x }\n",
    );
    assert!(
        expect_dead.iter().any(|s| s.contains("`allow`")),
        "expected #![expect(dead_code)] refusal: {expect_dead:?}"
    );

    let clean = run_accept(
        "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
         #![deny(dead_code, unreachable_pub, unnameable_types)]\n\
         pub fn val(x: i64) -> i64 { x }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             #[test]\n\
             fn ok() { assert_eq!(Some(super::val(1)).unwrap(), 1); }\n\
         }\n",
    );
    assert!(
        clean.is_empty(),
        "clean production + #[cfg(test)] must pass: {clean:?}"
    );
}

/// The code target's kinds beside `verify`, a stand-in for the verification target's, and the
/// opening of a project over them.
fn with_verify(
    verify: &'static fair_lang::KindDecl<fair_lang::PlainFolder, fair_lang::Covering>,
) -> (InUse, Opening) {
    let mut kinds = Code.kinds();
    kinds.push(
        fair_layer::TargetKind {
            decl: verify,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(fair_base::Name, "verify"),
        }
        .into_any(),
    );
    let in_use = InUse::new(kinds, Code.derived(), &[], &[]).expect("the kinds read");
    let caller = GitCaller {
        mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_CODE_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_mins(1),
    };
    let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
    (in_use, opening)
}

fn init_blob_repo(dir: &fair_os::Scratch, opening: &Opening) -> fair_project::Repository {
    let git = dir.path().join(".git");
    fair_os::Disk::make_dir(&git.join("objects")).expect("objects");
    fair_os::Disk::make_dir(&git.join("refs")).expect("refs");
    git.join("HEAD")
        .as_path()
        .write_whole(&Whole("ref: refs/heads/main\n".to_owned()))
        .expect("head");
    fair_project::Repository::open(dir.path(), opening).expect("repo")
}

fn back_edit_project(
    opening: &Opening,
    now_public_src: &str,
) -> (fair_os::Scratch, fair_project::Repository) {
    let design = "\
# fair 1.0
via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }
pub enum Role = carries | places | tests | `none`
pub fn use_tied(x: int) → int = x
";
    let dir = project(
        opening,
        &[("project.fair", design)],
        &[
            ("crates/alpha/Cargo.toml", MANIFEST),
            ("crates/alpha/src/lib.rs", now_public_src),
        ],
    );
    let read = folder(&dir, opening);
    let at = read.at().expect("reads");
    let role_key = node(&at, "Role");
    let use_key = node(&at, "use_tied");
    let deliv = at
        .design()
        .deliverables()
        .iter()
        .next()
        .expect("deliverable")
        .key;
    let ties = format!(
        "# fair-ties 1\n\
         {role_key}\t{deliv}:src/lib.rs\tRole\tcarries\tworker\n\
         {role_key}\t{deliv}:src/lib.rs\tRole::TIED\tcarries\tworker\n\
         {use_key}\t{deliv}:src/lib.rs\tuse_tied\tcarries\tworker\n\
         {use_key}\t{deliv}:src/lib.rs\tprivate_helper\tcarries\tworker\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&Whole(ties))
        .expect("ties");
    let repository = init_blob_repo(&dir, opening);
    (dir, repository)
}

#[test]
fn bodies_back_brief_includes_call_context_and_accept_refuses_silent_public_noop() {
    use fair_base::RepoPath;
    use fair_layer::engine::UnitPaths;
    use fair_layer::{ChangedFiles, Direction, HandEdit, TaskFacts, UnitKey};
    use fair_project::Submitted;

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let was_src = "\
#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]
pub enum Role { Carries, Places, Tests, None }
impl Role {
    pub const TIED: [Role; 3] = [Role::Carries, Role::Places, Role::Tests];
}
pub fn use_tied() -> usize { Role::TIED.len() }
fn private_helper() -> usize { 1 }
";
    let now_public_src = was_src.replace("Role::Places, Role::Tests", "Role::Tests, Role::None");
    let now_private_src = was_src.replace("-> usize { 1 }", "-> usize { 2 }");
    let (dir, repository) = back_edit_project(&opening, &now_public_src);
    let was_blob = repository
        .put(&Whole(was_src.to_owned()))
        .expect("was blob");
    let now_pub_blob = repository
        .put(&Whole(now_public_src))
        .expect("now pub blob");
    let now_priv_blob = repository
        .put(&Whole(now_private_src))
        .expect("now priv blob");

    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let stage = revision.of_layer(bodies_layer).next().expect("bodies");
    let (_, units) = stage.units().expect("units");
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
    let lib_path: RepoPath = "crates/alpha/src/lib.rs".parse().expect("path");
    let owned = [lib_unit.clone()];
    let own_paths =
        UnitPaths::of_units(units.get(&lib_unit).into_iter().map(std::sync::Arc::as_ref));
    let blobs = EditBlobs::Recorded {
        was: was_blob.clone(),
        now: Some(now_pub_blob),
    };
    let pub_edits = own_paths.edits(&[HandEdit::made((&lib_path, &blobs, &repository))]);
    let mut facts = TaskFacts::made((&owned[..], Direction::Back));
    facts.stale = &owned[..];
    facts.edits = &pub_edits;

    let brief = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
    assert!(
        brief.contains("A person hand-edited code") && !brief.contains("You write the code of"),
        "expected dedicated carry-back header:\n{brief}"
    );
    assert!(
        brief.contains("Edited `Role::TIED`")
            && brief.contains("references `Role`")
            && brief.contains("called by `use_tied`"),
        "expected symbol/callee/caller context in back brief:\n{brief}"
    );

    let submitted = Submitted::default();
    let at = revision.at();
    let empty_set = BTreeSet::new();
    let empty_changed = ChangedFiles::new(at.files(), &empty_set);
    let run = |f: &TaskFacts<'_>, c: ChangedFiles<'_>| {
        let mut rows = at.editing();
        stage
            .accept(f, at.design(), at.files(), c, &submitted, &mut rows)
            .expect("accept")
            .refused()
            .iter()
            .map(|w| fair_base::Plainly(w).to_string())
            .collect::<Vec<_>>()
    };

    let refused_noop = run(&facts, empty_changed);
    assert!(
        refused_noop.iter().any(|s| s.contains("Role::TIED")),
        "expected refusal on zero-design-diff public edit: {refused_noop:?}"
    );

    let fair_set = BTreeSet::from(["design/project.fair".parse::<RepoPath>().expect("path")]);
    assert_eq!(
        run(&facts, ChangedFiles::new(at.files(), &fair_set)),
        Vec::<String>::new()
    );

    facts.reported = true;
    assert_eq!(run(&facts, empty_changed), Vec::<String>::new());

    let blobs = EditBlobs::Recorded {
        was: was_blob,
        now: Some(now_priv_blob),
    };
    let priv_edits = own_paths.edits(&[HandEdit::made((&lib_path, &blobs, &repository))]);
    facts.reported = false;
    facts.edits = &priv_edits;
    assert_eq!(run(&facts, empty_changed), Vec::<String>::new());
}

#[test]
fn machine_governs_modules_without_forcing_module_map_placement() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
enum tally_state = idle | busy
enum tally_event = go
record tally { state: tally_state, n: int }
machine tallies over tally.state on tally_event initial idle otherwise stay
  idle on go → busy do bump
effect bump writes n
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", "mod runner;\npub fn existing() {}\n"),
            ("src/runner.rs", "pub fn run() {}\n"),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let lib_file: InDeliverable = "src/lib.rs".parse().expect("file");
    let run_file: InDeliverable = "src/runner.rs".parse().expect("file");
    let mut rows = at.editing();
    for (name, file) in [
        ("tally_state", &lib_file),
        ("tally_event", &lib_file),
        ("tally", &lib_file),
        ("bump", &run_file),
    ] {
        let tie = Tie::of(
            Some(node(&at, name)),
            TieRole::code(CodeRole::PLACES),
            Some((krate_key, Some(Place::File(file.clone())))),
            None,
            Recorder::Host,
            None,
        )
        .expect("valid tie");
        rows.tie(tie).expect("tie reads").expect("tie stands");
    }
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&rows.table().expect("ties"))
        .expect("writes ties");

    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let m_unit = UnitKey::of_part(&fair_base::PartKey::Section(node(at, "tallies")));
            assert!(
                !units(stage).contains_key(&m_unit),
                "machine must not be placed as a standalone module_map unit"
            );
        },
    );
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let m_part = fair_base::PartKey::Section(node(at, "tallies"));
        for unit_name in ["src/lib.rs", "src/runner.rs"] {
            let unit: UnitKey = unit_name.parse().expect("unit");
            let reads: Vec<fair_base::PartKey> = units(stage)[&unit]
                .reads()
                .iter()
                .map(|(part, _)| part.clone())
                .collect();
            assert!(
                reads.contains(&m_part),
                "bodies for {unit_name} should read governing machine: {reads:?}"
            );
        }
    });
}

#[test]
fn bodies_accept_refuses_glob_reexport_dropped_lints_and_surface_leaks() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\", adopted = true }
pub opaque record Secret { inner: int }
fn private_helper(x: int) → int = x
";
    let initial_lib = "#![forbid(clippy::disallowed_methods)]\npub struct Secret { inner: i64 }\nfn private_helper(x: i64) -> i64 { x }\nmod priv_mod { pub struct Hidden; }\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", initial_lib)],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let krate_key = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let file: InDeliverable = "src/lib.rs".parse().expect("file");
    let mut rows = at.editing();
    for (name, sym) in [
        ("Secret", "Secret"),
        ("private_helper", "private_helper"),
        ("private_helper", "priv_mod::Hidden"),
    ] {
        let tie = Tie::of(
            Some(node(&at, name)),
            TieRole::code(CodeRole::CARRIES),
            Some((krate_key, Some(Place::File(file.clone())))),
            Some(sym.parse().expect("cell")),
            Recorder::Host,
            None,
        )
        .expect("valid tie");
        rows.tie(tie).expect("tie reads").expect("tie stands");
    }
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&rows.table().expect("ties"))
        .expect("writes ties");

    let bad_lib = "pub use inner::*;\npub struct Secret { pub inner: i64 }\npub fn private_helper(x: i64) -> i64 { x }\nmod priv_mod { pub struct Hidden; }\n";
    let read = folder(&dir, &opening);
    let rev = in_use.read(read.at().expect("reads"));
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let stage = rev.of_layer(bodies_layer).next().expect("bodies");
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
    let lib_path: RepoPath = "src/lib.rs".parse().expect("path");
    let owned = [lib_unit];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    facts.fresh = true;
    let offered_files = fair_base::MemoryFiles::from_texts(vec![
        (fair_base::fixed!(RepoPath, "Cargo.toml"), MANIFEST),
        (lib_path.clone(), bad_lib),
    ]);
    let changed_set = BTreeSet::from([lib_path]);
    let mut editing = rev.at().editing();
    let wrote = stage
        .accept(
            &facts,
            rev.at().design(),
            &offered_files,
            ChangedFiles::new(&offered_files, &changed_set),
            &Submitted::default(),
            &mut editing,
        )
        .expect("accept");
    let refused: Vec<String> = wrote
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    for needle in [
        "glob_export",
        "clippy::disallowed_methods",
        "private_helper",
        "Secret.inner",
    ] {
        assert!(
            refused.iter().any(|s| s.contains(needle)),
            "expected refusal containing `{needle}`: {refused:?}"
        );
    }
    assert!(
        !refused.iter().any(|s| s.contains("Hidden")),
        "private inline module items must not be flagged: {refused:?}"
    );
}

#[test]
fn skeleton_uses_standard_tier_compile_check_and_accepts_symbol_reshape() {
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let skeleton = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "skeleton")
        .expect("skeleton layer");
    let bodies = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "bodies")
        .expect("bodies layer");
    assert_eq!(skeleton.facts().tier, Some(fair_base::Tier::STANDARD));
    assert!(skeleton.facts().runs_compile);
    assert_eq!(bodies.facts().room, 8);
    assert!(bodies.facts().runs_compile);

    // Reshaping a skeleton-declared `pub enum` into an opaque `pub struct` of the same symbol
    // must be accepted by `bodies` so workers can fix broken skeleton shapes.
    let opening = opening();
    let design = format!("{CRATE}pub opaque record Secret {{ inner: text }}\n");
    let dir = project(
        &opening,
        &[("project.fair", &design)],
        &[
            ("Cargo.toml", MANIFEST),
            (
                "src/lib.rs",
                "pub fn next_item(n: i64) -> i64 { n + 1 }\npub struct JobSpec { pub id: i64 }\npub struct Secret { inner: String }\n",
            ),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let tree = part(&at);
    let copy_rel = format!("{tree}skeleton/src/lib.rs");
    let skeleton_enum = "pub fn next_item(n: i64) -> i64 { todo!() }\npub struct JobSpec { pub id: i64 }\npub enum Secret { Raw(String) }\n";
    let copy_disk = dir.path().join(&copy_rel);
    fair_os::Disk::make_dir(copy_disk.parent().expect("parent")).expect("dir");
    copy_disk
        .write_whole(&Whole(skeleton_enum.to_owned()))
        .expect("writes skeleton");

    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("check");
        let checked = at.design().check(stated);
        let skeleton_findings: Vec<String> = checked
            .findings()
            .iter()
            .filter(|f| f.key().code.to_string() == "code.skeleton")
            .map(|f| fair_base::Plainly(f.text()).to_string())
            .collect();
        assert!(
            skeleton_findings.is_empty(),
            "reshaped Secret struct should satisfy skeleton symbol presence: {skeleton_findings:?}"
        );
    });

    // A `#[test] fn` or incompatible kind (`const`) must NOT mask a missing skeleton item.
    dir.path()
        .join("src/lib.rs")
        .write_whole(&Whole(
            "#[test] fn next_item() {}\npub struct JobSpec { pub id: i64 }\npub const Secret: i64 = 1;\n"
                .to_owned(),
        ))
        .expect("writes mismatched lib");
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("check");
        let checked = at.design().check(stated);
        let skeleton_findings: Vec<String> = checked
            .findings()
            .iter()
            .filter(|f| f.key().code.to_string() == "code.skeleton")
            .map(|f| fair_base::Plainly(f.text()).to_string())
            .collect();
        assert!(
            skeleton_findings.iter().any(|s| s.contains("next_item")),
            "#[test] fn must not satisfy missing production fn: {skeleton_findings:?}"
        );
        assert!(
            skeleton_findings.iter().any(|s| s.contains("Secret")),
            "const must not satisfy missing skeleton type: {skeleton_findings:?}"
        );
    });
}

#[test]
fn bodies_accept_refuses_untied_tests_and_coarse_parent_ties() {
    use fair_project::StatedTie;
    use fair_ties::{CodeRole, TieRole};

    let design = concat!(
        "# fair 1.0\n",
        "via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n",
        "pub record Widget { id: int }\n",
        "pub fn compute(w: Widget) → int = w.id\n",
    );
    let src = concat!(
        "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n",
        "#![deny(dead_code, unreachable_pub, unnameable_types)]\n",
        "pub struct Widget { pub id: i64 }\n",
        "pub fn compute(w: &Widget) -> i64 { w.id }\n",
        "impl Widget {\n",
        "    pub fn run(&self) -> i64 { compute(self) }\n",
        "    pub fn id(&self) -> i64 { self.id }\n",
        "}\n",
        "#[cfg(test)]\n",
        "mod tests {\n",
        "    #[test]\n",
        "    fn checks_run() { assert_eq!(super::Widget { id: 1 }.run(), 1); }\n",
        "}\n",
    );
    let skel = "pub struct Widget { pub id: i64 }\npub fn compute(w: &Widget) -> i64 { todo!() }\n";
    let tie = |node: &str, item: &str, role: TieRole, reason: Option<&str>| StatedTie {
        node: node.parse().expect("node"),
        place: Some("src/lib.rs".parse().expect("place")),
        item: Some(item.parse().expect("item")),
        role,
        reason: reason.map(|r| r.parse().expect("reason")),
    };
    let carries = TieRole::code(CodeRole::CARRIES);
    let tests = TieRole::code(CodeRole::TESTS);

    let base_ties = vec![
        tie("Widget", "Widget", carries, None),
        tie("compute", "compute", carries, None),
        tie("Widget", "Widget::run", carries, None),
        tie("Widget", "Widget::id", carries, None),
    ];
    let bad = run_adopted_bodies_accept(design, src, skel, base_ties.clone());
    assert!(
        bad.iter().any(|s| s.contains("tests::checks_run")),
        "expected untied #[test] refusal: {bad:?}"
    );
    assert!(
        bad.iter().any(|s| s.contains("Widget::run")),
        "expected coarse parent-only refusal for Widget::run: {bad:?}"
    );
    assert!(
        !bad.iter().any(|s| s.contains("Widget::id")),
        "Widget::id invokes no behavioral item and must not be refused: {bad:?}"
    );

    let mut good_ties = base_ties;
    good_ties.push(tie("compute", "Widget::run", carries, None));
    good_ties.push(tie(
        "compute",
        "tests::checks_run",
        tests,
        Some("corner_case: checks run"),
    ));
    let good = run_adopted_bodies_accept(design, src, skel, good_ties);
    assert!(
        good.is_empty(),
        "granular ties + test tie must pass: {good:?}"
    );
}

#[test]
fn bodies_accept_defers_submodule_pub_while_unowned_root_reexports_and_refuses_root() {
    use fair_base::{RepoPath, SentWords};
    use fair_layer::{ChangedFiles, Direction, TaskFacts, UnitKey};
    use fair_project::{Departures, StatedTies, Submitted};

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = concat!(
        "# fair 1.0\n",
        "via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n",
        "pub record PublicItem { id: int }\n",
        "record InternalHelper { flag: bool }\n",
    );
    let lib_src = "mod sub;\npub use sub::{InternalHelper, PublicItem};\n";
    let sub_src =
        "pub struct PublicItem { pub id: i64 }\npub struct InternalHelper { pub flag: bool }\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("crates/alpha/Cargo.toml", MANIFEST),
            ("crates/alpha/src/lib.rs", lib_src),
            ("crates/alpha/src/sub.rs", sub_src),
            (
                ".fair/code/alpha/skeleton/src/lib.rs",
                "mod sub;\npub use sub::PublicItem;\n",
            ),
            (
                ".fair/code/alpha/skeleton/src/sub.rs",
                "pub struct PublicItem { pub id: i64 }\npub(crate) struct InternalHelper { pub flag: bool }\n",
            ),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let deliv = at.design().deliverables().iter().next().expect("deliv").key;
    let pub_key = node(&at, "PublicItem");
    let int_key = node(&at, "InternalHelper");
    let ties = format!(
        "# fair-ties 1\n\
         {pub_key}\t{deliv}:src/sub.rs\tPublicItem\tcarries\tworker\n\
         {int_key}\t{deliv}:src/sub.rs\tInternalHelper\tcarries\tworker\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&Whole(ties))
        .expect("ties");

    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let stage = revision.of_layer(bodies_layer).next().expect("bodies");
    let run = |unit_str: &str, path_str: &str| -> Vec<String> {
        let unit: UnitKey = unit_str.parse().expect("unit");
        let owned = [unit];
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        facts.fresh = true;
        let changed_set = BTreeSet::from([path_str.parse::<RepoPath>().expect("path")]);
        let changed = ChangedFiles::new(revision.at().files(), &changed_set);
        let submitted = Submitted {
            summary: SentWords::default(),
            ties: StatedTies {
                add: Vec::new(),
                remove: Vec::new(),
            },
            departures: Departures::default(),
        };
        let mut rows = revision.at().editing();
        stage
            .accept(
                &facts,
                revision.at().design(),
                revision.at().files(),
                changed,
                &submitted,
                &mut rows,
            )
            .expect("accept")
            .refused()
            .iter()
            .map(|w| fair_base::Plainly(w).to_string())
            .collect()
    };

    // Child submodule `src/sub.rs` must NOT deadlock while unowned `src/lib.rs` still `pub use`s `InternalHelper`.
    let sub_refused = run("src/sub.rs", "crates/alpha/src/sub.rs");
    assert!(
        sub_refused.is_empty(),
        "child submodule must not deadlock on unowned root re-export: {sub_refused:?}"
    );

    // Crate root `src/lib.rs` MUST be refused if it keeps `pub use sub::InternalHelper`.
    let lib_refused = run("src/lib.rs", "crates/alpha/src/lib.rs");
    assert!(
        lib_refused
            .iter()
            .any(|s| s.contains("InternalHelper") && s.contains("pub use")),
        "crate root must refuse pub use of non-pub node InternalHelper: {lib_refused:?}"
    );
}

struct Overlay<'a> {
    base: &'a dyn fair_base::Files,
    top: BTreeMap<RepoPath, Vec<u8>>,
}

impl fair_base::Files for Overlay<'_> {
    fn open(
        &self,
        at: &RepoPath,
        into: &mut fair_base::Sink<'_>,
    ) -> Result<bool, fair_base::Unreadable> {
        if let Some(bytes) = self.top.get(at) {
            into.take(bytes);
            return Ok(true);
        }
        self.base.open(at, into)
    }

    fn paths(&self, dir: &fair_base::RepoDir) -> Result<Vec<RepoPath>, fair_base::Unreadable> {
        let mut all: BTreeSet<RepoPath> = self.base.paths(dir)?.into_iter().collect();
        all.extend(dir.within(&self.top).map(|(p, _)| p.clone()));
        Ok(all.into_iter().collect())
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, fair_base::Unreadable> {
        Ok(self.top.contains_key(at) || self.base.is_file(at)?)
    }

    fn is_dir(&self, dir: &fair_base::RepoDir) -> Result<bool, fair_base::Unreadable> {
        Ok(dir.within(&self.top).next().is_some() || self.base.is_dir(dir)?)
    }
}

/// Runs `layer`'s `accept` on `src/lib.rs` in `direction` over `offered` overlaid onto the
/// project's files and returns the rendered refusal strings.
fn accept_refusals(
    in_use: &InUse,
    read: &Folder,
    layer: &str,
    direction: Direction,
    offered: Vec<(RepoPath, Vec<u8>)>,
    changed: &BTreeSet<RepoPath>,
) -> Vec<String> {
    with_stage(in_use, read.at().expect("reads"), layer, |stage, at| {
        let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
        let owned = [lib_unit];
        let mut facts = TaskFacts::made((&owned[..], direction));
        facts.stale = &owned[..];
        let offered_files = Overlay {
            base: at.files(),
            top: offered.into_iter().collect(),
        };
        let mut rows = at.editing();
        stage
            .accept(
                &facts,
                at.design(),
                &offered_files,
                ChangedFiles::new(&offered_files, changed),
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept")
            .refused()
            .iter()
            .map(|w| fair_base::Plainly(w).to_string())
            .collect()
    })
}

fn assert_refused_at(refused: &[String], file: &str, line: u32) {
    let exact = format!("`{file}`:{line} ");
    assert!(
        refused.iter().any(|msg| msg.contains(&exact)),
        "expected refusal naming {exact:?}: {refused:?}"
    );
}

fn assert_not_refused_at(refused: &[String], file: &str, line: u32) {
    let exact = format!("`{file}`:{line} ");
    assert!(
        !refused.iter().any(|msg| msg.contains(&exact)),
        "unexpected refusal naming {exact:?}: {refused:?}"
    );
}

fn assert_briefs_hold_no_design_path(in_use: &InUse, read: &Folder) {
    let design_prefix = fair_base::KeptFolder::Design.dir().to_string();
    for layer_name in ["skeleton", "bodies"] {
        for direction in [Direction::Carry, Direction::Back] {
            with_stage(in_use, read.at().expect("reads"), layer_name, |stage, _| {
                let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
                let owned = [lib_unit];
                let mut facts = TaskFacts::made((&owned[..], direction));
                facts.stale = &owned[..];
                let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
                assert!(
                    !text.contains(&design_prefix),
                    "{layer_name} ({direction:?}) brief must not contain `{design_prefix}`: {text}"
                );
            });
        }
    }
}

fn citation_project(opening: &Opening) -> fair_os::Scratch {
    let app_fair =
        "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn run(n: int) → int = n + 1\n";
    let dir = project(
        opening,
        &[("project.fair", "# fair 1.0\n"), ("app/cli.fair", app_fair)],
        &[
            ("crates/app/Cargo.toml", MANIFEST),
            ("crates/app/design/schema.json", "{}\n"),
            ("crates/app/src/design/mod.rs", "pub fn ok() {}\n"),
            (
                "crates/app/src/lib.rs",
                "mod design;\npub fn run(n: i64) -> i64 {\n    n + 1\n}\n",
            ),
        ],
    );
    place_carried(&dir, opening, &[("app.run", "src/lib.rs", Some("run"))], "");
    dir
}

#[test]
fn skeleton_refuses_kept_folder_citations_and_unreadable_files_and_briefs_hold_no_design_path() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = citation_project(&opening);
    let read = folder(&dir, &opening);
    assert_briefs_hold_no_design_path(&in_use, &read);

    let tree = part(&read.at().expect("reads"));
    let skel_rel = format!("{tree}skeleton/src/lib.rs");
    let skel_path = path(&skel_rel);
    let skel_design_mod = path(&format!("{tree}skeleton/src/design/mod.rs"));
    let manifest_path = path("crates/app/Cargo.toml");

    // Citation-only `///` doc comment on line 1 and existing skeleton copy path on line 6 are
    // refused; crate-local `../design/schema.json` and `design/mod.rs` are not citations.
    let bad_skeleton = format!(
        "\
/// design/app/cli.fair
// see ../design/schema.json
// see design/mod.rs
mod design;
pub fn run(n: i64) -> i64 {{
    // from {skel_rel}
    todo!()
}}
"
    );
    let skel_refused = accept_refusals(
        &in_use,
        &read,
        "skeleton",
        Direction::Carry,
        vec![
            (manifest_path, MANIFEST.as_bytes().to_vec()),
            (skel_design_mod, b"pub fn ok() { todo!() }\n".to_vec()),
            (skel_path.clone(), bad_skeleton.into_bytes()),
        ],
        &BTreeSet::from([skel_path.clone()]),
    );
    assert_refused_at(&skel_refused, &skel_rel, 1);
    assert_refused_at(&skel_refused, &skel_rel, 6);
    assert_not_refused_at(&skel_refused, &skel_rel, 2);
    assert_not_refused_at(&skel_refused, &skel_rel, 3);

    // An unreadable changed Rust file in skeleton accept is refused instead of failing with a LayerError.
    let bad_skel_extra = path(&format!("{tree}skeleton/tests/bad.rs"));
    let clean_skeleton = "\
// see ../design/schema.json
// see design/mod.rs
// design/build notes
mod design;
pub fn run(n: i64) -> i64 {
    todo!()
}
";
    let skel_unreadable = accept_refusals(
        &in_use,
        &read,
        "skeleton",
        Direction::Carry,
        vec![
            (skel_path.clone(), clean_skeleton.as_bytes().to_vec()),
            (bad_skel_extra.clone(), vec![0xff, 0xfe]),
        ],
        &BTreeSet::from([skel_path, bad_skel_extra.clone()]),
    );
    assert!(
        skel_unreadable
            .iter()
            .any(|msg| msg.contains(bad_skel_extra.as_str())),
        "unreadable skeleton file must be refused, not a LayerError: {skel_unreadable:?}"
    );
    assert!(
        !skel_unreadable.iter().any(|msg| msg.contains("cites")),
        "crate-local design paths must not be refused: {skel_unreadable:?}"
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "integration test compares normal carry vs ripple accept on pre-existing gone-node debt"
)]
#[test]
fn bodies_accept_shape_only_ripple_skips_preexisting_gone_node_debt() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let design = "\
# fair 1.0
via deliver.code { path = \"../crates/beta\", adopted = true, lang = rust }
pub record LiveItem { id: int }
";
    let lib_src = "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
         #![deny(dead_code, unreachable_pub, unnameable_types)]\n\
         pub struct LiveItem { pub id: i64 }\npub struct LegacyWork { pub count: usize }\n";
    let dir = project(
        &opening,
        &[("beta.fair", design)],
        &[
            ("crates/beta/Cargo.toml", MANIFEST),
            ("crates/beta/src/lib.rs", lib_src),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let deliv = at.design().deliverables().iter().next().expect("deliv").key;
    let live_key = node(&at, "LiveItem");
    // `zzzzzzzz` is a pre-existing gone node (not in design/beta.fair).
    let ties = format!(
        "# fair-ties 1\n\
         {live_key}\t{deliv}:src/lib.rs\tLiveItem\tcarries\tworker\n\
         zzzzzzzz\t{deliv}:src/lib.rs\tLegacyWork\tcarries\tworker\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&Whole(ties))
        .expect("ties");

    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let stage = revision.of_layer(bodies_layer).next().expect("bodies");
    let unit: UnitKey = "src/lib.rs".parse().expect("unit");
    let owned = [unit];
    let changed_set = BTreeSet::from(["crates/beta/src/lib.rs".parse::<RepoPath>().expect("path")]);
    let submitted = Submitted {
        summary: SentWords::default(),
        ties: StatedTies {
            add: Vec::new(),
            remove: Vec::new(),
        },
        departures: Departures::default(),
    };

    // Normal carry still refuses pre-existing dead-node item `LegacyWork`.
    let mut normal_facts = TaskFacts::made((&owned[..], Direction::Carry));
    normal_facts.stale = &owned[..];
    let mut rows = revision.at().editing();
    let normal_refused: Vec<String> = stage
        .accept(
            &normal_facts,
            revision.at().design(),
            revision.at().files(),
            ChangedFiles::new(revision.at().files(), &changed_set),
            &submitted,
            &mut rows,
        )
        .expect("accept")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    assert!(
        normal_refused.iter().any(|s| s.contains("LegacyWork")),
        "normal carry must refuse gone-node item LegacyWork: {normal_refused:?}"
    );

    // Shape-only downstream ripple skips pre-existing gone-node debt in untouched downstream crate.
    let upstream_item = fair_code::ItemKey::new(
        fair_base::fixed!(RepoPath, "crates/alpha/src/lib.rs"),
        "UpstreamType".parse().expect("symbol"),
    );
    let shapes = [fair_layer::ShapeMoved {
        item: upstream_item,
        shape: None,
    }];
    let why = [fair_layer::TaskWhy::Shape];
    let mut ripple_facts = TaskFacts::made((&owned[..], Direction::Carry));
    ripple_facts.stale = &owned[..];
    ripple_facts.shapes = &shapes;
    ripple_facts.why = &why;
    let mut rows = revision.at().editing();
    let ripple_refused: Vec<String> = stage
        .accept(
            &ripple_facts,
            revision.at().design(),
            revision.at().files(),
            ChangedFiles::new(revision.at().files(), &changed_set),
            &submitted,
            &mut rows,
        )
        .expect("accept")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    assert!(
        ripple_refused.is_empty(),
        "shape-only downstream ripple must not refuse pre-existing gone-node debt: {ripple_refused:?}"
    );
}

#[test]
fn bodies_accept_allows_removed_orphan_module_and_relocated_skeleton_symbol() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let design = "\
# fair 1.0
via deliver.code { path = \"../crates/beta\", adopted = true, lang = rust }
pub record MovedType { id: int }
pub record KeptType { id: int }
";
    let dir = project(
        &opening,
        &[("beta.fair", design)],
        &[
            ("crates/beta/Cargo.toml", MANIFEST),
            (
                "crates/beta/src/lib.rs",
                "pub mod kept;\npub mod moved;\npub use kept::KeptType;\npub use moved::MovedType;\n",
            ),
            (
                "crates/beta/src/kept.rs",
                "pub struct KeptType { pub id: i64 }\n",
            ),
            (
                "crates/beta/src/moved.rs",
                "pub struct MovedType { pub id: i64 }\n",
            ),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let deliv = at.design().deliverables().iter().next().expect("deliv").key;
    let moved_key = node(&at, "MovedType");
    let kept_key = node(&at, "KeptType");
    // Place MovedType in src/moved.rs and KeptType in src/kept.rs; src/orphan.rs has zero placed nodes.
    let ties = format!(
        "# fair-ties 1\n\
         {kept_key}\t{deliv}:src/kept.rs\t\tplaces\tworker\n\
         {kept_key}\t{deliv}:src/kept.rs\tKeptType\tcarries\tworker\n\
         {moved_key}\t{deliv}:src/moved.rs\t\tplaces\tworker\n\
         {moved_key}\t{deliv}:src/moved.rs\tMovedType\tcarries\tworker\n"
    );
    dir.path()
        .join("design/meta/ties.tsv")
        .write_whole(&Whole(ties))
        .expect("ties");
    // Write stale skeleton copies: src/kept.rs still declares MovedType, and src/orphan.rs still exists in skeleton.
    let skel_dir = dir
        .path()
        .join(format!(".fair/layers/{deliv}/skeleton/src"));
    fair_os::Disk::make_dir(&skel_dir).expect("mkdir skeleton");
    skel_dir
        .join("kept.rs")
        .write_whole(&Whole(
            "pub struct KeptType { pub id: i64 }\npub struct MovedType { pub id: i64 }\n".into(),
        ))
        .expect("skel kept");
    skel_dir
        .join("orphan.rs")
        .write_whole(&Whole("pub struct OldOrphan;\n".into()))
        .expect("skel orphan");

    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let stage = revision.of_layer(bodies_layer).next().expect("bodies");
    let kept_unit: UnitKey = "src/kept.rs".parse().expect("unit");
    let orphan_unit: UnitKey = "src/orphan.rs".parse().expect("unit");
    let owned = [kept_unit, orphan_unit];
    let changed_set =
        BTreeSet::from(["crates/beta/src/kept.rs".parse::<RepoPath>().expect("path")]);
    let submitted = Submitted {
        summary: SentWords::default(),
        ties: StatedTies {
            add: Vec::new(),
            remove: Vec::new(),
        },
        departures: Departures::default(),
    };
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    let mut rows = revision.at().editing();
    let refused: Vec<String> = stage
        .accept(
            &facts,
            revision.at().design(),
            revision.at().files(),
            ChangedFiles::new(revision.at().files(), &changed_set),
            &submitted,
            &mut rows,
        )
        .expect("accept")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    assert!(
        refused.is_empty(),
        "removed orphan module and relocated skeleton symbol must be accepted: {refused:?}"
    );
}

#[test]
fn bodies_removal_carries_back_for_non_root_module_when_root_stays() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let design = "\
# fair 1.0
via deliver.code { path = \"../crates/beta\", adopted = true, lang = rust }
pub record LiveItem { id: int }
";
    let dir = project(
        &opening,
        &[("beta.fair", design)],
        &[
            ("crates/beta/Cargo.toml", MANIFEST),
            (
                "crates/beta/src/lib.rs",
                "pub struct LiveItem { pub id: i64 }\n",
            ),
        ],
    );
    let read = folder(&dir, &opening);
    let revision = in_use.read(read.at().expect("reads"));
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let stage = revision.of_layer(bodies_layer).next().expect("bodies");
    let none_left = |_: &RepoPath| false;

    let old_mod: UnitKey = "src/old_mod.rs".parse().expect("unit");
    assert!(
        stage
            .removal_carries_back(&old_mod, &none_left)
            .expect("removal_carries_back"),
        "removing a non-root module while src/lib.rs exists must carry back rather than restore"
    );
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
    assert!(
        !stage
            .removal_carries_back(&lib_unit, &none_left)
            .expect("removal_carries_back"),
        "removing crate root src/lib.rs must not carry back as a partial refactor"
    );
    let manifest_unit: UnitKey = "Cargo.toml".parse().expect("unit");
    assert!(
        !stage
            .removal_carries_back(&manifest_unit, &none_left)
            .expect("removal_carries_back"),
        "removing Cargo.toml must not carry back as a partial refactor"
    );
}

#[test]
fn bodies_carry_and_finish_refuse_kept_folder_citations_including_new_rust_files() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let dir = citation_project(&opening);
    let read = folder(&dir, &opening);

    let tree = part(&read.at().expect("reads"));
    let skel_rel = format!("{tree}skeleton/src/lib.rs");
    let skel_path = path(&skel_rel);
    let code_path = path("crates/app/src/lib.rs");
    let manifest_path = path("crates/app/Cargo.toml");
    let new_test_path = path("crates/app/tests/x.rs");
    let new_build_path = path("crates/app/build.rs");
    let clean_skeleton = "mod design;\npub fn run(n: i64) -> i64 {\n    todo!()\n}\n";

    // Line 10 must not falsely satisfy line 1; citation-only `///` doc comment, new `tests/x.rs`,
    // and new `build.rs` are refused; manifest comments and crate-local `../design/schema.json` /
    // `design/mod.rs` are not refused.
    let bad_body_line_10_only = format!(
        "\
//! CLI helpers.
// see ../design/schema.json
// see design/mod.rs
mod design;
pub fn run(n: i64) -> i64 {{
    n + 1
}}
#[cfg(test)]
mod tests {{
    // See {skel_rel}
    #[test]
    fn ok() {{}}
}}
"
    );
    let bad_manifest = format!("# see design/project.fair\n{MANIFEST}");
    let bad_new_test = "/// design/app/cli.fair\n#[test]\nfn ok() {}\n";
    let bad_new_build = "// see design/app/cli.fair\nfn main() {}\n";
    let bodies_refused = accept_refusals(
        &in_use,
        &read,
        "bodies",
        Direction::Carry,
        vec![
            (manifest_path.clone(), bad_manifest.into_bytes()),
            (skel_path, clean_skeleton.as_bytes().to_vec()),
            (code_path.clone(), bad_body_line_10_only.into_bytes()),
            (new_test_path.clone(), bad_new_test.as_bytes().to_vec()),
            (new_build_path.clone(), bad_new_build.as_bytes().to_vec()),
        ],
        &BTreeSet::from([
            code_path.clone(),
            manifest_path.clone(),
            new_test_path.clone(),
            new_build_path.clone(),
        ]),
    );
    assert_refused_at(&bodies_refused, "crates/app/src/lib.rs", 10);
    assert_not_refused_at(&bodies_refused, "crates/app/src/lib.rs", 1);
    assert_not_refused_at(&bodies_refused, "crates/app/src/lib.rs", 2);
    assert_not_refused_at(&bodies_refused, "crates/app/src/lib.rs", 3);
    assert_refused_at(&bodies_refused, "crates/app/tests/x.rs", 1);
    assert_refused_at(&bodies_refused, "crates/app/build.rs", 1);
    assert!(
        !bodies_refused
            .iter()
            .any(|msg| msg.contains("Cargo.toml") && msg.contains("cites")),
        "manifest comments must not be scanned: {bodies_refused:?}"
    );

    // Bodies finish accept shares the same path, including new `tests/x.rs`.
    let finish_body = "\
/// design/app/cli.fair
mod design;
pub fn run(n: i64) -> i64 {
    n + 1
}
";
    let finish_refused = accept_refusals(
        &in_use,
        &read,
        "bodies",
        Direction::Finish,
        vec![
            (manifest_path, MANIFEST.as_bytes().to_vec()),
            (code_path.clone(), finish_body.as_bytes().to_vec()),
            (new_test_path.clone(), bad_new_test.as_bytes().to_vec()),
        ],
        &BTreeSet::from([code_path, new_test_path]),
    );
    assert_refused_at(&finish_refused, "crates/app/src/lib.rs", 1);
    assert_refused_at(&finish_refused, "crates/app/tests/x.rs", 1);
}

#[test]
fn project_check_warns_once_per_file_with_held_kept_folder_citations() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let app_fair =
        "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn run(n: int) → int = n + 1\n";
    let citing_lib = "\
/// design/app/cli.fair
// see ../design/schema.json
// see design/mod.rs
mod design;
pub fn run(n: i64) -> i64 {
    // per design/app/cli.fair
    n + 1
}
";
    let clean_mod = "\
// see ../design/schema.json
// design/build notes
pub fn ok() {}
";
    let dir = project(
        &opening,
        &[("project.fair", "# fair 1.0\n"), ("app/cli.fair", app_fair)],
        &[
            ("crates/app/Cargo.toml", MANIFEST),
            ("crates/app/design/schema.json", "{}\n"),
            ("crates/app/src/design/mod.rs", clean_mod),
            ("crates/app/src/lib.rs", citing_lib),
        ],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let stated = stage.findings().expect("the check");
        let checked = at.design().check(stated);
        let citations: Vec<_> = checked
            .findings()
            .iter()
            .filter(|f| f.key().code.to_string() == "code.kept_citation")
            .collect();
        assert_eq!(
            citations.len(),
            1,
            "expected one finding per citing file: {citations:?}"
        );
        let finding = citations[0];
        assert_eq!(finding.severity(), fair_base::Severity::Warning);
        let msg = fair_base::Plainly(finding.text()).to_string();
        assert!(
            msg.contains("`crates/app/src/lib.rs`") && msg.contains("lines 1, 6"),
            "warning must name citing file and every citing line: {msg}"
        );
    });
}

#[test]
fn briefs_inline_scoped_fair_source_and_deduplicate_governing_rules() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let app_fair = "\
# fair
via deliver.code { path = \"../crates/app\" }
section core
pub record JobSpec { id: int, name: text }
pub interface Runner
  op run(j: JobSpec) → bool
pub fn validate(j: JobSpec) → bool = j.id ≥ 0
pub enum State = idle | running | done
machine lifecycle over State initial idle terminal done
  idle on start → running
  running on finish → done
rule r_shared_invariant must then ∀ j ∈ JobSpec · validate(j) ⇔ j.id ≥ 0
";
    let dir = project(
        &opening,
        &[
            ("project.fair", "# fair 1.0\n"),
            ("app/core.fair", app_fair),
        ],
        &[
            ("crates/app/Cargo.toml", MANIFEST),
            ("crates/app/src/lib.rs", "mod a;\nmod b;\n"),
            (
                "crates/app/src/a.rs",
                "pub struct JobSpec { pub id: i64, pub name: String }\npub trait Runner { fn run(&self, j: &JobSpec) -> bool; }\npub enum State { Idle, Running, Done }\n",
            ),
            (
                "crates/app/src/b.rs",
                "pub fn validate(id: i64) -> bool { id >= 0 }\n",
            ),
        ],
    );
    place_carried(
        &dir,
        &opening,
        &[
            ("app.JobSpec", "src/a.rs", Some("JobSpec")),
            ("app.Runner", "src/a.rs", Some("Runner")),
            ("app.State", "src/a.rs", Some("State")),
            ("app.validate", "src/b.rs", Some("validate")),
        ],
        "",
    );
    let read = folder(&dir, &opening);
    let owned = [
        "src/a.rs".parse::<UnitKey>().expect("unit"),
        "src/b.rs".parse::<UnitKey>().expect("unit"),
    ];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    let common = [
        "pub record JobSpec { id: int, name: text }",
        "pub interface Runner",
        "op run(j: JobSpec) → bool",
        "pub fn validate(j: JobSpec) → bool",
        "machine lifecycle over State initial idle terminal done",
        "idle on start → running",
        "rule r_shared_invariant must then ∀ j ∈ JobSpec · validate(j) ⇔ j.id ≥ 0",
    ];
    for layer_name in ["skeleton", "bodies"] {
        with_stage(
            &in_use,
            read.at().expect("reads"),
            layer_name,
            |stage, _| {
                let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
                let header = if layer_name == "skeleton" {
                    "Scoped `.fair` public surface and laws"
                } else {
                    "Scoped `.fair` definitions (verbatim):"
                };
                assert!(
                    text.contains(header),
                    "{layer_name} missing `{header}`:\n{text}"
                );
                for needle in common {
                    assert!(
                        text.contains(needle),
                        "{layer_name} missing `{needle}`:\n{text}"
                    );
                }
                assert_eq!(
                    text.contains("pub fn validate(j: JobSpec) → bool = j.id ≥ 0"),
                    layer_name == "bodies",
                    "{layer_name} body-stripping mismatch:\n{text}"
                );
                assert_eq!(text.matches(common[6]).count(), 1, "dup rule:\n{text}");
                assert_eq!(text.matches(common[4]).count(), 1, "dup machine:\n{text}");
                assert_eq!(text.matches(common[2]).count(), 1, "dup child op:\n{text}");
                assert!(
                    !text.contains("design/"),
                    "{layer_name} cited design/:\n{text}"
                );
            },
        );
    }
}

#[test]
fn briefs_deduplicate_explicitly_tied_nested_child_under_parent() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let app_fair = "\
# fair
via deliver.code { path = \"../crates/app\" }
section core
pub record JobSpec { id: int }
pub interface Runner
  op run(j: JobSpec) → bool
";
    let dir = project(
        &opening,
        &[
            ("project.fair", "# fair 1.0\n"),
            ("app/core.fair", app_fair),
        ],
        &[
            ("crates/app/Cargo.toml", MANIFEST),
            (
                "crates/app/src/lib.rs",
                "pub struct JobSpec { pub id: i64 }\npub trait Runner { fn run(&self, j: &JobSpec) -> bool; }\n",
            ),
        ],
    );
    place_carried(
        &dir,
        &opening,
        &[
            ("app.JobSpec", "src/lib.rs", Some("JobSpec")),
            ("app.Runner", "src/lib.rs", Some("Runner")),
            ("app.Runner.run", "src/lib.rs", Some("Runner::run")),
        ],
        "",
    );
    let read = folder(&dir, &opening);
    let owned = ["src/lib.rs".parse::<UnitKey>().expect("unit")];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    for layer_name in ["skeleton", "bodies"] {
        with_stage(
            &in_use,
            read.at().expect("reads"),
            layer_name,
            |stage, _| {
                let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
                assert_eq!(
                    text.matches("op run(j: JobSpec) → bool").count(),
                    1,
                    "{layer_name} must not duplicate nested child already included in parent whole():\n{text}"
                );
            },
        );
    }
}

#[test]
fn briefs_omit_verbatim_header_when_first_node_exceeds_inline_cap() {
    use std::fmt::Write as _;

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let mut huge_fair = String::from(
        "# fair\nvia deliver.code { path = \"../crates/huge\" }\nsection huge\npub record Huge {\n",
    );
    for idx in 0..900usize {
        let _ = writeln!(huge_fair, "  field_name_padding_{idx:04}: int,");
    }
    huge_fair.push_str("  final_field: int\n}\n");
    let dir = project(
        &opening,
        &[
            ("project.fair", "# fair 1.0\n"),
            ("huge/huge.fair", &huge_fair),
        ],
        &[
            ("crates/huge/Cargo.toml", MANIFEST),
            ("crates/huge/src/lib.rs", "pub struct Huge;\n"),
        ],
    );
    place_carried(
        &dir,
        &opening,
        &[("huge.Huge", "src/lib.rs", Some("Huge"))],
        "",
    );
    let read = folder(&dir, &opening);
    let owned = ["src/lib.rs".parse::<UnitKey>().expect("unit")];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    for layer_name in ["skeleton", "bodies"] {
        with_stage(
            &in_use,
            read.at().expect("reads"),
            layer_name,
            |stage, _| {
                let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
                let header = if layer_name == "skeleton" {
                    "Scoped `.fair` public surface and laws"
                } else {
                    "Scoped `.fair` definitions (verbatim):"
                };
                assert!(
                    !text.contains(header),
                    "{layer_name} must omit scoped header when even the first node exceeds cap:\n{text}"
                );
                assert!(
                    text.contains(
                        "Remaining scoped `.fair` nodes omitted (exceeded 24000-byte inline cap"
                    ) && text.contains("`huge.Huge`")
                        && text.contains("huge/huge.fair:"),
                    "{layer_name} must emit overflow pointer for oversized first node:\n{text}"
                );
            },
        );
    }
}

#[test]
fn briefs_cap_overflow_pointer_list_at_64_entries() {
    use std::fmt::Write as _;

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let mut big_fair =
        String::from("# fair\nvia deliver.code { path = \"../crates/big\" }\nsection big\n");
    let mut placements: Vec<(String, &'static str, Option<String>)> = Vec::new();
    let mut lib_rs = String::new();
    for idx in 0..190usize {
        let name = format!("compute_metric_{idx:03}");
        let _ = writeln!(
            big_fair,
            "pub fn {name}(alpha_input_value: int, beta_input_value: int, gamma_input_value: int, delta_input_value: int, epsilon_input_value: int, zeta_input_value: int, eta_input_value: int, theta_input_value: int) → bool = (\n  alpha_input_value ≥ {idx} ∧ beta_input_value ≥ {idx} ∧ gamma_input_value ≥ {idx} ∧ delta_input_value ≥ {idx}\n)"
        );
        let _ = writeln!(
            lib_rs,
            "pub fn {name}(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64) -> bool {{ a >= {idx} && b >= {idx} && c >= {idx} && d >= {idx} && e + f + g + h >= 0 }}"
        );
        placements.push((format!("big.{name}"), "src/lib.rs", Some(name)));
    }
    let dir = project(
        &opening,
        &[
            ("project.fair", "# fair 1.0\n"),
            ("big/big.fair", &big_fair),
        ],
        &[
            ("crates/big/Cargo.toml", MANIFEST),
            ("crates/big/src/lib.rs", &lib_rs),
        ],
    );
    let refs: Vec<(&str, &str, Option<&str>)> = placements
        .iter()
        .map(|(n, f, i)| (n.as_str(), *f, i.as_deref()))
        .collect();
    place_carried(&dir, &opening, &refs, "");
    let read = folder(&dir, &opening);
    let owned = ["src/lib.rs".parse::<UnitKey>().expect("unit")];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];

    let overflow_marker =
        "\nRemaining scoped `.fair` nodes omitted (exceeded 24000-byte inline cap";
    for layer_name in ["skeleton", "bodies"] {
        with_stage(
            &in_use,
            read.at().expect("reads"),
            layer_name,
            |stage, _| {
                let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
                let start = text
                    .find(overflow_marker)
                    .unwrap_or_else(|| panic!("{layer_name} missing overflow section:\n{text}"));
                let tail = &text[start..];
                let overflow_bullets = tail
                    .lines()
                    .skip(2)
                    .take_while(|line| line.starts_with("- `big.compute_metric_"))
                    .count();
                assert_eq!(
                    overflow_bullets, 64,
                    "{layer_name} must cap overflow pointers at 64 entries (got {overflow_bullets}):\n{tail}"
                );
                assert!(
                    tail.contains("- ... and ") && tail.contains(" more scoped nodes omitted"),
                    "{layer_name} must emit summary line for remaining omitted nodes:\n{tail}"
                );
            },
        );
    }
}

#[test]
fn briefs_truncate_oversized_fair_excerpts_at_node_boundary_with_file_line_pointers() {
    use std::fmt::Write as _;

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let mut big_fair =
        String::from("# fair\nvia deliver.code { path = \"../crates/big\" }\nsection big\n");
    let mut placements: Vec<(String, &'static str, Option<String>)> = Vec::new();
    let mut lib_rs = String::new();
    for idx in 0..110usize {
        let name = format!("compute_metric_{idx:03}");
        let _ = writeln!(
            big_fair,
            "pub fn {name}(alpha_input_value: int, beta_input_value: int, gamma_input_value: int, delta_input_value: int, epsilon_input_value: int, zeta_input_value: int, eta_input_value: int, theta_input_value: int) → bool = (\n  alpha_input_value ≥ {idx} ∧ beta_input_value ≥ {idx} ∧ gamma_input_value ≥ {idx} ∧ delta_input_value ≥ {idx}\n)"
        );
        let _ = writeln!(
            lib_rs,
            "pub fn {name}(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64) -> bool {{ a >= {idx} && b >= {idx} && c >= {idx} && d >= {idx} && e + f + g + h >= 0 }}"
        );
        placements.push((format!("big.{name}"), "src/lib.rs", Some(name)));
    }
    let dir = project(
        &opening,
        &[
            ("project.fair", "# fair 1.0\n"),
            ("big/big.fair", &big_fair),
        ],
        &[
            ("crates/big/Cargo.toml", MANIFEST),
            ("crates/big/src/lib.rs", &lib_rs),
        ],
    );
    let refs: Vec<(&str, &str, Option<&str>)> = placements
        .iter()
        .map(|(n, f, i)| (n.as_str(), *f, i.as_deref()))
        .collect();
    place_carried(&dir, &opening, &refs, "");
    let read = folder(&dir, &opening);
    let lib_unit: UnitKey = "src/lib.rs".parse().expect("unit");
    let owned = [lib_unit];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];

    let overflow = "\nRemaining scoped `.fair` nodes omitted (exceeded 24000-byte inline cap";

    for layer_name in ["skeleton", "bodies"] {
        with_stage(
            &in_use,
            read.at().expect("reads"),
            layer_name,
            |stage, _| {
                let text = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
                let header = if layer_name == "skeleton" {
                    "\nScoped `.fair` public surface and laws (private model fields of `pub opaque` records are abstract state, not required Rust struct fields):\n"
                } else {
                    "\nScoped `.fair` definitions (verbatim):\n"
                };
                let start = text
                    .find(header)
                    .unwrap_or_else(|| panic!("{layer_name} brief missing scoped header:\n{text}"));
                let overflow_start = text.find(overflow).unwrap_or_else(|| {
                    panic!("{layer_name} brief missing overflow summary:\n{text}")
                });
                let verbatim_section = &text[start..overflow_start];
                assert!(
                    verbatim_section.len() <= 24_000,
                    "{layer_name} verbatim section exceeded 24000 bytes: {} bytes",
                    verbatim_section.len()
                );
                let open_fences = verbatim_section.matches("```fair\n").count();
                let total_fences = verbatim_section.matches("```").count();
                assert!(
                    open_fences > 0,
                    "{layer_name} should inline at least one node"
                );
                assert_eq!(
                    total_fences,
                    open_fences * 2,
                    "{layer_name} truncated mid-fence (open={open_fences}, total={total_fences})"
                );
                let overflow_tail = &text[overflow_start..];
                assert!(
                    overflow_tail.contains("big.compute_metric_109")
                        && overflow_tail.contains("big/big.fair:"),
                    "{layer_name} overflow summary must name omitted node path and file:line span:\n{overflow_tail}"
                );
                // First node is inlined and not repeated in overflow; last node is in overflow and not inlined.
                assert!(verbatim_section.contains("pub fn compute_metric_000("));
                assert!(!verbatim_section.contains("pub fn compute_metric_109("));
            },
        );
    }
}

#[test]
fn inherent_op_not_placed_in_module_map_and_auto_ties_to_method() {
    use fair_ties::{CodeRole, TieRole};

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = concat!(
        "# fair 1.0\n",
        "via deliver.code { path = \"..\" }\n",
        "pub record Store { value: int }\n",
        "  pub op merged(self, delta: int) → Store = Store { value = self.value + delta }\n",
        "pub enum Mode = fast | slow\n",
        "  pub op weight(self) → int\n",
        "    | fast → 1\n",
        "    | slow → 2\n",
    );
    let lib = concat!(
        "pub struct Store { pub value: i64 }\n",
        "impl Store {\n",
        "    pub fn merged(&self, delta: i64) -> Store { Store { value: self.value + delta } }\n",
        "}\n",
        "pub enum Mode { Fast, Slow }\n",
        "impl Mode {\n",
        "    pub fn weight(&self) -> i64 { match self { Mode::Fast => 1, Mode::Slow => 2 } }\n",
        "}\n",
    );
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST), ("src/lib.rs", lib)],
    );
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    let read = folder(&dir, &opening);

    // 1. Inherent ops must NOT be placed as independent units in `module_map`.
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let unit_keys: BTreeSet<String> =
                units(stage).keys().map(ToString::to_string).collect();
            assert!(unit_keys.contains(&node(at, "Store").to_string()));
            assert!(unit_keys.contains(&node(at, "Mode").to_string()));
            assert!(!unit_keys.contains(&node(at, "Store.merged").to_string()));
            assert!(!unit_keys.contains(&node(at, "Mode.weight").to_string()));
        },
    );

    // 2. Ties pass automatically ties inherent ops to `Type::op` (`ItemKind::METHOD`).
    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let mut rows = at.editing();
        let wrote = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        let role = TieRole::code(CodeRole::CARRIES);
        let carried: BTreeSet<(Option<NodeKey>, TieRole, Option<&str>)> = rows
            .rows()
            .map(|tie| (tie.node(), tie.role(), tie.item().map(Cell::as_str)))
            .collect();
        assert_eq!(
            carried,
            BTreeSet::from([
                (Some(node(at, "Store")), role, Some("Store")),
                (Some(node(at, "Store.merged")), role, Some("Store::merged")),
                (Some(node(at, "Mode")), role, Some("Mode")),
                (Some(node(at, "Mode.weight")), role, Some("Mode::weight")),
            ])
        );
        assert!(
            wrote.asked().next().is_none(),
            "all types and inherent ops should auto-tie cleanly"
        );
    });
}

#[test]
fn inherent_op_satisfies_coarse_parent_tie_check() {
    use fair_project::StatedTie;
    use fair_ties::{CodeRole, TieRole};

    let adopted_design = concat!(
        "# fair 1.0\n",
        "via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n",
        "pub record Store { value: int }\n",
        "  pub op merged(self, delta: int) → Store = Store { value = self.value + delta }\n",
    );
    let adopted_src = concat!(
        "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n",
        "#![deny(dead_code, unreachable_pub, unnameable_types)]\n",
        "pub struct Store { pub value: i64 }\n",
        "impl Store {\n",
        "    pub fn merged(&self, delta: i64) -> Store { Store { value: self.value + delta } }\n",
        "    pub fn bump(&self) -> Store { Store::merged(self, 1) }\n",
        "}\n",
    );
    let adopted_skel = concat!(
        "pub struct Store { pub value: i64 }\n",
        "impl Store {\n",
        "    pub fn merged(&self, delta: i64) -> Store { todo!() }\n",
        "}\n",
    );
    let tie = |n: &str, item: &str| StatedTie {
        node: n.parse().expect("node"),
        place: Some("src/lib.rs".parse().expect("place")),
        item: Some(item.parse().expect("item")),
        role: TieRole::code(CodeRole::CARRIES),
        reason: None,
    };
    let coarse = run_adopted_bodies_accept(
        adopted_design,
        adopted_src,
        adopted_skel,
        vec![
            tie("Store", "Store"),
            tie("Store.merged", "Store::merged"),
            tie("Store", "Store::bump"),
        ],
    );
    assert!(
        coarse.iter().any(|s| s.contains("Store::bump")),
        "tying caller of Store::merged only to coarse parent Store must be refused: {coarse:?}"
    );
    let granular = run_adopted_bodies_accept(
        adopted_design,
        adopted_src,
        adopted_skel,
        vec![
            tie("Store", "Store"),
            tie("Store.merged", "Store::merged"),
            tie("Store.merged", "Store::bump"),
        ],
    );
    assert!(
        granular.is_empty(),
        "tying Store::merged and Store::bump to behavioral inherent op Store.merged must pass: {granular:?}"
    );
}

#[test]
fn inherent_op_auto_ties_when_impl_lives_in_submodule() {
    use fair_ties::{CodeRole, TieRole};

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = concat!(
        "# fair 1.0\n",
        "via deliver.code { path = \"..\" }\n",
        "pub record Store { value: int }\n",
        "  pub op merged(self, delta: int) → Store = Store { value = self.value + delta }\n",
    );
    let lib = "pub mod store;\n";
    let store_mod = concat!(
        "mod ops;\n",
        "pub struct Store {\n",
        "    pub value: i64,\n",
        "}\n",
    );
    let store_ops = concat!(
        "use super::Store;\n",
        "impl Store {\n",
        "    pub fn merged(&self, delta: i64) -> Store {\n",
        "        Store { value: self.value + delta }\n",
        "    }\n",
        "}\n",
    );
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", lib),
            ("src/store.rs", store_mod),
            ("src/store/ops.rs", store_ops),
        ],
    );
    // Explicitly place `Store` in `src/store.rs` so `krate.placed_in(parent)` is non-empty
    // and points only to `src/store.rs`, while `impl Store` lives in `src/store/ops.rs`.
    place(&dir, &opening, &[("Store", "src/store.rs")]);
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "Init"]);
    let repo = Repository::open(dir.path(), &opening).expect("repo opens");
    let (head, _) = repo.head_on().expect("head reads");
    let read = folder(&dir, &opening);

    with_stage(&in_use, read.at().expect("reads"), "ties", |stage, at| {
        let mut rows = at.editing();
        let wrote = stage
            .pass((&repo, &head), &mut rows)
            .expect("ties pass runs");
        let role = TieRole::code(CodeRole::CARRIES);
        let carried: BTreeSet<_> = rows
            .rows()
            .filter(|tie| tie.role() == role)
            .map(|tie| {
                (
                    tie.node(),
                    tie.role(),
                    tie.item().map(Cell::as_str),
                    tie.file().map(|f| f.path.to_string()),
                )
            })
            .collect();
        assert_eq!(
            carried,
            BTreeSet::from([
                (
                    Some(node(at, "Store")),
                    role,
                    Some("Store"),
                    Some("src/store.rs".to_owned()),
                ),
                (
                    Some(node(at, "Store.merged")),
                    role,
                    Some("Store::merged"),
                    Some("src/store/ops.rs".to_owned()),
                ),
            ])
        );
        assert!(
            wrote.asked().next().is_none(),
            "submodule impl Store::merged must auto-tie cleanly without asking"
        );
    });
}

fn assert_private_fn_bodies_semantics(stage: &dyn fair_layer::engine::StageAt, at: &ProjectAt<'_>) {
    let helper_a = node(at, "helper_a");
    let helper_b = node(at, "helper_b");
    let rule_helper = node(at, "rule_helper");
    let orphan_solo = node(at, "orphan_solo");
    let orphan_a = node(at, "orphan_a");
    let orphan_b = node(at, "orphan_b");
    let legacy = node(at, "legacy_helper");

    let all = units(stage);
    let api_unit: UnitKey = "src/api.rs".parse().expect("unit");
    let widget_unit: UnitKey = "src/widget.rs".parse().expect("unit");

    let api_reads: BTreeSet<fair_base::PartKey> = all[&api_unit]
        .reads()
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    assert!(
        api_reads.contains(&fair_base::PartKey::Section(helper_b))
            && api_reads.contains(&fair_base::PartKey::Section(helper_a)),
        "src/api.rs must read both direct (helper_b) and transitive (helper_a) private helpers: {api_reads:?}"
    );
    assert!(
        !api_reads.contains(&fair_base::PartKey::Section(orphan_solo)),
        "orphan private fn must not attach to src/api.rs"
    );

    let widget_reads: BTreeSet<fair_base::PartKey> = all[&widget_unit]
        .reads()
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    assert!(
        widget_reads.contains(&fair_base::PartKey::Section(rule_helper)),
        "src/widget.rs must read rule_helper referenced by widget_ok: {widget_reads:?}"
    );

    let noted_nodes: BTreeSet<NodeKey> = stage
        .noted()
        .expect("noted")
        .into_iter()
        .filter_map(|n| match n.at() {
            fair_layer::RowAt::Node(k) => Some(*k),
            _ => None,
        })
        .collect();
    assert!(
        noted_nodes.contains(&orphan_solo)
            && noted_nodes.contains(&orphan_a)
            && noted_nodes.contains(&orphan_b),
        "orphaned private fns (solo and mutual-cycle) must be flagged in noted(): {noted_nodes:?}"
    );
    assert!(
        !noted_nodes.contains(&helper_a)
            && !noted_nodes.contains(&helper_b)
            && !noted_nodes.contains(&rule_helper)
            && !noted_nodes.contains(&legacy),
        "reached or legacy-tied private fns must not be flagged as unreached: {noted_nodes:?}"
    );

    let owned = [api_unit];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    let empty = BTreeSet::new();
    let changed = ChangedFiles::new(at.files(), &empty);
    let mut rows = at.editing();
    let wrote = stage
        .accept(
            &facts,
            at.design(),
            at.files(),
            changed,
            &Submitted::default(),
            &mut rows,
        )
        .expect("accept runs");
    assert!(
        wrote.refused().is_empty(),
        "bodies accept must not demand standalone Rust mirrors for private helpers: {:?}",
        wrote.refused()
    );

    let stated = stage.findings().expect("check");
    let checked = at.design().check(stated);
    let codes: Vec<String> = checked
        .findings()
        .iter()
        .map(|f| f.key().code.to_string())
        .collect();
    assert!(
        !codes.iter().any(|c| c == "code.dangling"),
        "legacy tied private fn must not trigger code.dangling: {codes:?}"
    );
    assert!(
        stage
            .unrealized(&widget_unit)
            .expect("unrealized")
            .is_empty(),
        "legacy tied private fn must not trigger unrealized"
    );
}

#[test]
fn private_fn_helpers_are_unplaced_govern_transitively_and_flag_orphans() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\", adopted = true }
pub record Widget { x: int }
pub fn entry(n: int) → int = helper_b(n)
fn helper_b(n: int) → int = helper_a(n) + 1
fn helper_a(n: int) → int = n + n
fn rule_helper(w: Widget) → bool = w.x ≥ 0
rule widget_ok must then ∀ w ∈ Widget · rule_helper(w)
fn orphan_solo(n: int) → int = n + 7
fn orphan_a(n: int) → int = orphan_b(n) + 1
fn orphan_b(n: int) → int = orphan_a(n) + 1
fn legacy_helper(n: int) → int = n - 1
";
    let lib_rs = "mod api;\nmod widget;\npub use api::entry;\npub use widget::Widget;\n";
    let api_rs = "pub fn entry(n: i64) -> i64 { n * 2 + 1 }\n";
    let widget_rs = "pub struct Widget { pub x: i64 }\nfn legacy_helper(n: i64) -> i64 { n - 1 }\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", lib_rs),
            ("src/api.rs", api_rs),
            ("src/widget.rs", widget_rs),
        ],
    );
    place_carried(
        &dir,
        &opening,
        &[
            ("entry", "src/api.rs", Some("entry")),
            ("Widget", "src/widget.rs", Some("Widget")),
            ("legacy_helper", "src/widget.rs", Some("legacy_helper")),
        ],
        "",
    );
    let read = folder(&dir, &opening);

    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let map_units = units(stage);
            let expected: BTreeSet<UnitKey> = [node(at, "Widget"), node(at, "entry")]
                .into_iter()
                .map(|k| k.to_string().parse().expect("unit"))
                .collect();
            let actual: BTreeSet<UnitKey> = map_units.keys().cloned().collect();
            assert_eq!(
                actual, expected,
                "only pub declarations and structural types should be placed in module_map"
            );
        },
    );

    with_stage(
        &in_use,
        read.at().expect("reads"),
        "bodies",
        assert_private_fn_bodies_semantics,
    );
}

#[test]
fn module_map_brief_includes_deterministic_sectioned_type_reference_graph() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
section core
pub enum Status = open | closed
pub record Ticket { id: int, status: Status }
section ops
pub interface Store
  op load(int) → Ticket
fn normalize(t: Ticket) → Status = t.status
pub fn ticket_status(t: Ticket) → Status = normalize(t)
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    let read = folder(&dir, &opening);

    let render_once = || {
        with_stage(
            &in_use,
            read.at().expect("reads"),
            "module_map",
            |stage, _| {
                let owned: Vec<UnitKey> = units(stage).keys().cloned().collect();
                let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
                facts.stale = &owned[..];
                fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string()
            },
        )
    };

    let brief_a = render_once();
    let brief_b = render_once();
    assert_eq!(brief_a, brief_b, "module_map brief must be deterministic");
    assert!(
        brief_a.contains("Design type-reference graph"),
        "expected type-reference graph header:\n{brief_a}"
    );
    assert!(
        brief_a.contains("- Section `core` (2 decls):")
            && brief_a.contains("- Section `ops` (2 decls, 1 op):"),
        "expected weighted sections in type-reference graph:\n{brief_a}"
    );
    assert!(
        brief_a.contains("`Ticket` (record) -> `Status`"),
        "expected record -> enum edge:\n{brief_a}"
    );
    assert!(
        brief_a.contains("`Store` (interface, 1 op) -> `Ticket`"),
        "expected interface -> record edge with op weight:\n{brief_a}"
    );
    assert!(
        brief_a.contains("`ticket_status` (fn) -> `Status`, `Ticket`"),
        "expected pub fn -> type edges (including through private helper):\n{brief_a}"
    );
    assert!(
        !brief_a.contains("`normalize`"),
        "private fn helper must not appear as a placed node in module_map brief:\n{brief_a}"
    );
}

fn places_tie(node_name: &str, file: &str) -> StatedTie {
    StatedTie {
        node: node_name.parse().expect("cell"),
        place: Some(file.parse().expect("cell")),
        item: None,
        role: TieRole::code(CodeRole::PLACES),
        reason: None,
    }
}

fn assert_skeleton_places_accept(stage: &dyn fair_layer::engine::StageAt, at: &ProjectAt<'_>) {
    let owned: Vec<UnitKey> = ["src/alpha.rs", "src/beta.rs", "src/lib.rs"]
        .into_iter()
        .map(|s| s.parse().expect("unit"))
        .collect();
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    let empty = BTreeSet::new();
    let changed = ChangedFiles::new(at.files(), &empty);

    let drop_only = Submitted {
        ties: StatedTies {
            add: Vec::new(),
            remove: vec![places_tie("make_alpha", "src/beta.rs")],
        },
        ..Submitted::default()
    };
    let mut rows = at.editing();
    let refused_drop = stage
        .accept(
            &facts,
            at.design(),
            at.files(),
            changed,
            &drop_only,
            &mut rows,
        )
        .expect("accept runs");
    let msgs: Vec<String> = refused_drop
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    assert!(
        msgs.iter()
            .any(|m| m.contains("make_alpha") && m.contains("replacement")),
        "expected refusal when removing places row without replacement: {msgs:?}"
    );

    let relocate = Submitted {
        ties: StatedTies {
            add: vec![places_tie("make_alpha", "src/alpha.rs")],
            remove: vec![places_tie("make_alpha", "src/beta.rs")],
        },
        ..Submitted::default()
    };
    let mut rows = at.editing();
    let accepted = stage
        .accept(
            &facts,
            at.design(),
            at.files(),
            changed,
            &relocate,
            &mut rows,
        )
        .expect("accept runs");
    assert!(
        accepted.refused().is_empty(),
        "relocating places row to sibling module must be accepted: {:?}",
        accepted.refused()
    );
    let make_alpha_key = node(at, "make_alpha");
    assert!(
        rows.rows().any(|tie| {
            tie.node() == Some(make_alpha_key)
                && tie.role() == TieRole::code(CodeRole::CARRIES)
                && tie
                    .file()
                    .is_some_and(|f| f.path.to_string() == "src/alpha.rs")
                && tie.item().map(Cell::as_str) == Some("make_alpha")
        }),
        "relocated node must be auto-tied in target module src/alpha.rs"
    );
    assert!(
        rows.rows().any(|tie| {
            tie.node() == Some(make_alpha_key)
                && tie.role() == TieRole::code(CodeRole::PLACES)
                && tie
                    .file()
                    .is_some_and(|f| f.path.to_string() == "src/alpha.rs")
        }),
        "relocated places row must be recorded"
    );
}

#[test]
fn skeleton_accept_allows_places_relocation_and_refuses_unplaced_drop() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub record Alpha { id: int }
pub fn make_alpha(id: int) → Alpha = Alpha { id = id }
pub record Beta { flag: bool }
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    place(
        &dir,
        &opening,
        &[
            ("Alpha", "src/alpha.rs"),
            ("make_alpha", "src/beta.rs"),
            ("Beta", "src/beta.rs"),
        ],
    );
    let read = folder(&dir, &opening);
    let at = read.at().expect("reads");
    let tree = part(&at);
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "mod alpha;\nmod beta;\npub use alpha::{Alpha, make_alpha};\npub use beta::Beta;\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/alpha.rs"),
        "pub struct Alpha { pub id: i64 }\npub fn make_alpha(id: i64) -> Alpha { let _ = id; todo!() }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/beta.rs"),
        "pub struct Beta { pub flag: bool }\n",
    );

    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        assert_skeleton_places_accept,
    );
}

fn collect_tree_leaves(nodes: &[fair_layer::engine::UnitTree], out: &mut Vec<String>) {
    for node in nodes {
        match node {
            fair_layer::engine::UnitTree::Unit(k) => out.push(k.to_string()),
            fair_layer::engine::UnitTree::Part(_, children)
            | fair_layer::engine::UnitTree::Group(children) => collect_tree_leaves(children, out),
        }
    }
}

fn find_tree_part<'a>(
    nodes: &'a [fair_layer::engine::UnitTree],
    target: &str,
) -> Option<&'a [fair_layer::engine::UnitTree]> {
    for node in nodes {
        match node {
            fair_layer::engine::UnitTree::Part(k, children) => {
                if k.to_string() == target {
                    return Some(children);
                }
                if let Some(found) = find_tree_part(children, target) {
                    return Some(found);
                }
            }
            fair_layer::engine::UnitTree::Group(children) => {
                if let Some(found) = find_tree_part(children, target) {
                    return Some(found);
                }
            }
            fair_layer::engine::UnitTree::Unit(_) => {}
        }
    }
    None
}

fn core_cluster_holding(
    branch: &[fair_layer::engine::UnitTree],
    member: &str,
) -> Option<Vec<String>> {
    branch.iter().find_map(|child| match child {
        fair_layer::engine::UnitTree::Group(items) => {
            let mut leaves = Vec::new();
            collect_tree_leaves(items, &mut leaves);
            leaves.iter().any(|l| l == member).then_some(leaves)
        }
        _ => None,
    })
}

fn fair_ties_layout_files() -> Vec<(&'static str, &'static str)> {
    vec![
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
fn bodies_hierarchical_unit_tree_groups_submodules_deterministically_and_keeps_lib_last() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "# fair 1.0\nvia deliver.code { path = \"..\" }\npub record Anchor { id: int }\n";
    let files = fair_ties_layout_files();
    let dir = project(&opening, &[("project.fair", design)], &files);
    let read_tree = || {
        let read = folder(&dir, &opening);
        with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
            stage.units().expect("units").0.to_vec()
        })
    };

    let tree_a = read_tree();
    let tree_b = read_tree();
    assert_eq!(
        tree_a, tree_b,
        "hierarchical UnitTree must be strictly deterministic"
    );

    let mut all_leaves = Vec::new();
    collect_tree_leaves(&tree_a, &mut all_leaves);
    assert_eq!(all_leaves.last().map(String::as_str), Some("src/lib.rs"));
    assert_eq!(all_leaves.len(), 17, "16 modules + Cargo.toml");

    let ties_branch = find_tree_part(&tree_a, "branch:src/ties")
        .unwrap_or_else(|| panic!("expected branch:src/ties in {tree_a:#?}"));
    let mut ties_leaves = Vec::new();
    collect_tree_leaves(ties_branch, &mut ties_leaves);
    assert_eq!(
        ties_leaves.last().map(String::as_str),
        Some("src/ties/mod.rs")
    );

    let core_cluster = core_cluster_holding(ties_branch, "src/ties/row.rs").unwrap_or_else(|| {
        panic!("expected tightly coupled core cluster holding src/ties/row.rs in {ties_branch:#?}")
    });
    assert!(
        core_cluster.len() <= 8,
        "core cluster must fit within ROOM=8"
    );
    assert!(
        core_cluster.iter().any(|l| l == "src/ties/row.rs")
            && core_cluster.iter().any(|l| l == "src/ties/table.rs")
            && core_cluster.iter().any(|l| l == "src/ties/merge.rs"),
        "row.rs, table.rs, and merge.rs must be co-located in the same cluster: {core_cluster:?}"
    );
}

fn thirty_module_layout_files() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = vec![("Cargo.toml".to_owned(), MANIFEST.to_owned())];
    let mut lib_src = String::from("mod sub;\n");
    for idx in 1..=17 {
        let _ = std::fmt::Write::write_fmt(&mut lib_src, format_args!("mod top_{idx:02};\n"));
        files.push((
            format!("src/top_{idx:02}.rs"),
            format!("pub struct Top{idx:02};\n"),
        ));
    }
    lib_src.push_str("pub struct Root { pub id: i64 }\n");
    files.push(("src/lib.rs".to_owned(), lib_src));
    files.push((
        "src/sub/mod.rs".to_owned(),
        "pub mod alpha;\npub mod beta;\npub mod core_a;\npub mod core_b;\npub mod core_c;\npub mod delta;\npub mod epsilon;\npub mod gamma;\npub mod iota;\npub mod theta;\npub mod zeta;\npub struct SubMod;\n".to_owned(),
    ));
    for name in [
        "alpha", "beta", "delta", "epsilon", "gamma", "iota", "theta", "zeta",
    ] {
        files.push((
            format!("src/sub/{name}.rs"),
            format!("pub struct {name}_item;\n"),
        ));
    }
    files.push((
        "src/sub/core_a.rs".to_owned(),
        "use super::core_b::CoreB;\npub struct CoreA(pub Option<Box<CoreB>>);\n".to_owned(),
    ));
    files.push((
        "src/sub/core_b.rs".to_owned(),
        "use super::core_a::CoreA;\npub struct CoreB(pub Option<Box<CoreA>>);\n".to_owned(),
    ));
    files.push((
        "src/sub/core_c.rs".to_owned(),
        "use super::core_a::CoreA;\nuse super::core_b::CoreB;\npub struct CoreC(pub CoreA, pub CoreB);\n".to_owned(),
    ));
    files
}

#[test]
fn bodies_hierarchical_unit_tree_handles_30_module_crate_with_12_module_submodule() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "# fair 1.0\nvia deliver.code { path = \"..\" }\npub record Root { id: int }\n";
    let files = thirty_module_layout_files();
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let dir = project(&opening, &[("project.fair", design)], &refs);
    let read_tree = || {
        let read = folder(&dir, &opening);
        with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
            stage.units().expect("units").0.to_vec()
        })
    };

    let tree_a = read_tree();
    let tree_b = read_tree();
    assert_eq!(tree_a, tree_b, "30-module UnitTree must be deterministic");

    let mut all_leaves = Vec::new();
    collect_tree_leaves(&tree_a, &mut all_leaves);
    assert_eq!(all_leaves.len(), 31, "30 modules + Cargo.toml");
    assert_eq!(all_leaves.last().map(String::as_str), Some("src/lib.rs"));

    let sub_branch = find_tree_part(&tree_a, "branch:src/sub")
        .unwrap_or_else(|| panic!("expected branch:src/sub in {tree_a:#?}"));
    let mut sub_leaves = Vec::new();
    collect_tree_leaves(sub_branch, &mut sub_leaves);
    assert_eq!(sub_leaves.len(), 12);
    assert_eq!(
        sub_leaves.last().map(String::as_str),
        Some("src/sub/mod.rs")
    );

    let core_cluster = core_cluster_holding(sub_branch, "src/sub/core_a.rs")
        .unwrap_or_else(|| panic!("expected core cluster in branch:src/sub: {sub_branch:#?}"));
    assert!(core_cluster.len() <= 8, "cluster must fit in ROOM=8");
    assert!(
        core_cluster.iter().any(|l| l == "src/sub/core_a.rs")
            && core_cluster.iter().any(|l| l == "src/sub/core_b.rs")
            && core_cluster.iter().any(|l| l == "src/sub/core_c.rs"),
        "core_a, core_b, and core_c must be co-located in the same cluster: {core_cluster:?}"
    );
}

#[test]
fn bodies_order_has_zero_content_cycles_with_lib_rs_and_parent_modules() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "# fair 1.0\nvia deliver.code { path = \"..\" }\npub record RootSym { id: int }\n";
    let files = [
        ("Cargo.toml", MANIFEST),
        (
            "src/lib.rs",
            "pub mod modern;\npub mod ties;\npub struct RootSym { pub id: i64 }\n",
        ),
        (
            "src/ties/mod.rs",
            "pub mod child;\nuse crate::RootSym;\npub struct Shared(pub RootSym);\n",
        ),
        (
            "src/ties/child.rs",
            "use crate::RootSym;\nuse super::Shared;\npub fn use_both(_r: &RootSym, _s: &Shared) {}\n",
        ),
        (
            "src/modern.rs",
            "pub mod child;\nuse crate::RootSym;\npub struct ModernShared(pub RootSym);\n",
        ),
        (
            "src/modern/child.rs",
            "use crate::RootSym;\nuse super::ModernShared;\npub fn use_modern(_r: &RootSym, _m: &ModernShared) {}\n",
        ),
    ];
    let dir = project(&opening, &[("project.fair", design)], &files);
    let read = folder(&dir, &opening);

    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let all_units: Vec<UnitKey> = units(stage).keys().cloned().collect();
        let order = stage
            .order(&fair_layer::OrderFacts::made(&all_units[..]))
            .expect("order runs");

        // Build the combined Token::Content dependency graph across all modules.
        let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (unit, reads) in &order {
            let from = unit.to_string();
            let deps = graph.entry(from.clone()).or_default();
            for tok in &reads.needs {
                if let fair_layer::Token::Content(p) = tok {
                    let to = p.to_string();
                    assert_ne!(
                        to, "src/lib.rs",
                        "submodule {from} must NEVER emit a Token::Content need on src/lib.rs"
                    );
                    deps.insert(to);
                }
            }
        }
        assert!(
            !graph["src/ties/child.rs"].contains("src/ties/mod.rs"),
            "child must not depend on parent src/ties/mod.rs: {graph:#?}"
        );
        assert!(
            graph["src/ties/mod.rs"].contains("src/ties/child.rs"),
            "parent src/ties/mod.rs must still need its child: {graph:#?}"
        );
        assert!(
            !graph["src/modern/child.rs"].contains("src/modern.rs"),
            "Rust 2018+ child must not depend on parent src/modern.rs: {graph:#?}"
        );
        assert!(
            graph["src/modern.rs"].contains("src/modern/child.rs"),
            "Rust 2018+ parent src/modern.rs must still need its child: {graph:#?}"
        );

        // Verify the entire combined graph is strictly acyclic via Kahn's topological sort.
        let mut indeg: BTreeMap<String, usize> =
            graph.keys().map(|k| (k.clone(), 0_usize)).collect();
        for deps in graph.values() {
            for dep in deps {
                if let Some(entry) = indeg.get_mut(dep) {
                    *entry += 1;
                }
            }
        }
        let mut ready: Vec<String> = indeg
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(k, _)| k.clone())
            .collect();
        let mut visited = 0_usize;
        while let Some(cur) = ready.pop() {
            visited += 1;
            if let Some(deps) = graph.get(&cur) {
                for dep in deps {
                    if let Some(entry) = indeg.get_mut(dep) {
                        *entry -= 1;
                        if *entry == 0 {
                            ready.push(dep.clone());
                        }
                    }
                }
            }
        }
        assert_eq!(
            visited,
            graph.len(),
            "combined children_of + intra_crate_dag graph must be strictly acyclic: {graph:#?}"
        );
    });
}

fn accept_skeleton_on(
    in_use: &InUse,
    dir: &fair_os::Scratch,
    opening: &Opening,
    owned: &[&str],
    submitted: &Submitted,
) -> Vec<String> {
    let read = folder(dir, opening);
    with_stage(
        in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, at| {
            let owned_keys: Vec<UnitKey> = owned.iter().map(|s| s.parse().expect("unit")).collect();
            let mut facts = TaskFacts::made((&owned_keys[..], Direction::Carry));
            facts.stale = &owned_keys[..];
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let mut rows = at.editing();
            stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    submitted,
                    &mut rows,
                )
                .expect("accept runs")
                .refused()
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect()
        },
    )
}

#[test]
fn skeleton_refuses_emptying_parent_with_surviving_child_or_ties_and_accepts_emptying_subtree() {
    const OWNED: &[&str] = &[
        "src/lib.rs",
        "src/other.rs",
        "src/parent/mod.rs",
        "src/parent/child.rs",
    ];
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "# fair 1.0\nvia deliver.code { path = \"..\" }\npub record ParentType { id: int }\npub record ChildType { v: int }\npub record OtherType { flag: bool }\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    place(
        &dir,
        &opening,
        &[
            ("ParentType", "src/parent/mod.rs"),
            ("ChildType", "src/parent/child.rs"),
            ("OtherType", "src/other.rs"),
        ],
    );
    let tree = part(&folder(&dir, &opening).at().expect("reads"));

    // Case 1: Relocate ParentType -> src/other.rs and omit src/parent/mod.rs while child survives -> REFUSED.
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "pub mod other;\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/other.rs"),
        "pub struct OtherType { pub flag: bool }\npub struct ParentType { pub id: i64 }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/parent/child.rs"),
        "pub struct ChildType { pub v: i64 }\n",
    );
    let move_parent_only = Submitted {
        ties: StatedTies {
            add: vec![places_tie("ParentType", "src/other.rs")],
            remove: vec![places_tie("ParentType", "src/parent/mod.rs")],
        },
        ..Submitted::default()
    };
    let refused = accept_skeleton_on(&in_use, &dir, &opening, OWNED, &move_parent_only);
    assert!(
        refused
            .iter()
            .any(|msg| msg.contains("src/parent/mod.rs") || msg.contains("mod parent")),
        "emptying parent module while child survives must be refused: {refused:?}"
    );

    // Case 2: Relocate BOTH ParentType and ChildType to src/other.rs and omit both copies -> ACCEPTED.
    fair_os::Disk::remove_file(
        &dir.path()
            .join(format!("{tree}skeleton/src/parent/child.rs")),
    )
    .expect("remove child copy");
    put(
        &dir,
        &format!("{tree}skeleton/src/other.rs"),
        "pub struct OtherType { pub flag: bool }\npub struct ParentType { pub id: i64 }\npub struct ChildType { pub v: i64 }\n",
    );
    let move_subtree = Submitted {
        ties: StatedTies {
            add: vec![
                places_tie("ParentType", "src/other.rs"),
                places_tie("ChildType", "src/other.rs"),
            ],
            remove: vec![
                places_tie("ParentType", "src/parent/mod.rs"),
                places_tie("ChildType", "src/parent/child.rs"),
            ],
        },
        ..Submitted::default()
    };
    let accepted = accept_skeleton_on(&in_use, &dir, &opening, OWNED, &move_subtree);
    assert!(
        accepted.is_empty(),
        "emptying both parent and child together must be accepted: {accepted:?}"
    );

    // Case 3: A file with an unremoved `carries` tie row cannot be emptied even if its `places` row is removed.
    place_carried(
        &dir,
        &opening,
        &[
            ("ParentType", "src/parent/mod.rs", None),
            ("ChildType", "src/parent/child.rs", Some("ChildType")),
            ("OtherType", "src/other.rs", None),
        ],
        "",
    );
    let refused_carries = accept_skeleton_on(&in_use, &dir, &opening, OWNED, &move_subtree);
    assert!(
        refused_carries
            .iter()
            .any(|msg| msg.contains("src/parent/child.rs") || msg.contains("src/parent/mod.rs")),
        "emptying a module with a surviving carries tie must be refused: {refused_carries:?}"
    );
}

#[test]
fn bodies_no_question_returns_true_when_skeleton_emptied_every_module_in_tile() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub record Alpha { id: int }
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    place(&dir, &opening, &[("Alpha", "src/alpha.rs")]);
    let read = folder(&dir, &opening);

    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let emptied: Vec<UnitKey> = vec!["src/emptied.rs".parse().expect("unit")];
        let mut carry_emptied = TaskFacts::made((&emptied[..], Direction::Carry));
        carry_emptied.stale = &emptied[..];
        assert!(
            stage.no_question(&carry_emptied).expect("no_question"),
            "carry task whose modules were all emptied must return no_question == true"
        );

        let follow_emptied = TaskFacts::made((&emptied[..], Direction::Carry));
        assert!(
            stage.no_question(&follow_emptied).expect("no_question"),
            "follower carry task with empty stale whose units are all emptied must return no_question == true"
        );

        let back_emptied = TaskFacts::made((&emptied[..], Direction::Back));
        assert!(
            !stage.no_question(&back_emptied).expect("no_question"),
            "non-carry direction must not be suppressed by no_question"
        );

        let mixed: Vec<UnitKey> = vec![
            "src/emptied.rs".parse().expect("unit"),
            "src/alpha.rs".parse().expect("unit"),
        ];
        let mut carry_mixed = TaskFacts::made((&mixed[..], Direction::Carry));
        carry_mixed.stale = &mixed[..];
        assert!(
            !stage.no_question(&carry_mixed).expect("no_question"),
            "carry task still containing a live module must return no_question == false"
        );
    });
}

#[test]
fn crate_root_extra_grants_include_nested_submodules_for_carry_only_and_never_back() {
    use fair_base::RepoEntry;

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub record TiesTable { count: int }
pub record MergePlan { step: int }
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", "mod ties;\npub use ties::TiesTable;\n"),
            (
                "src/ties.rs",
                "mod merge;\npub struct TiesTable { pub count: i64 }\n",
            ),
            (
                "src/ties/merge.rs",
                "pub struct MergePlan { pub step: i64 }\n",
            ),
        ],
    );
    place(
        &dir,
        &opening,
        &[
            ("TiesTable", "src/ties.rs"),
            ("MergePlan", "src/ties/merge.rs"),
        ],
    );
    let read = folder(&dir, &opening);
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let (_, units) = stage.units().expect("units");
        let lib_key: UnitKey = "src/lib.rs".parse().expect("unit");
        let merge_key: UnitKey = "src/ties/merge.rs".parse().expect("unit");
        let lib_unit = units.get(&lib_key).expect("lib unit");
        let merge_unit = units.get(&merge_key).expect("merge unit");

        let extras: BTreeSet<RepoPath> = lib_unit
            .extra_grants()
            .iter()
            .filter_map(RepoEntry::as_file)
            .cloned()
            .collect();
        assert!(
            extras.contains(&path("src/ties.rs")) && extras.contains(&path("src/ties/merge.rs")),
            "crate-root extra_grants must include nested submodules transitively: {extras:?}"
        );

        // CRITICAL: extra_grants must NEVER appear in outputs(), which drives Direction::Back
        // hand-edit routing (`writes_edited` / `back_units`).
        let lib_outputs: BTreeSet<RepoPath> = lib_unit
            .outputs()
            .iter()
            .filter_map(RepoEntry::as_file)
            .cloned()
            .collect();
        assert_eq!(
            lib_outputs,
            BTreeSet::from([path("src/lib.rs")]),
            "src/lib.rs outputs must stay strictly src/lib.rs so nested hand-edits never route to Direction::Back on src/lib.rs"
        );
        let merge_outputs: BTreeSet<RepoPath> = merge_unit
            .outputs()
            .iter()
            .filter_map(RepoEntry::as_file)
            .cloned()
            .collect();
        assert_eq!(merge_outputs, BTreeSet::from([path("src/ties/merge.rs")]));
    });
}

#[test]
fn skeleton_checks_sibling_seams_internal_interfaces_and_formats_canonically() {
    use fair_project::StatedTie;
    use fair_ties::{CodeRole, TieRole};

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\" }
pub record Token { id: int }
pub fn consume(t: Token) → int = t.id
interface Pace
  op tick() → int
";
    let edition_2024_manifest =
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", edition_2024_manifest)],
    );
    place(
        &dir,
        &opening,
        &[
            ("Token", "src/a.rs"),
            ("Pace", "src/a.rs"),
            ("consume", "src/b.rs"),
        ],
    );
    let tree = part(&folder(&dir, &opening).at().expect("reads"));
    assert_skeleton_brief_surfaces_pace(&in_use, &dir, &opening);
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "mod a;\nmod b;\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/a.rs"),
        "pub(crate) struct Token { id: i64 }\n\
         impl Token { fn new(id: i64) -> Self { let _ = id; todo!() } }\n\
         #[derive(Default)]\n\
         pub(super) struct Opaque { secret: i64 }\n\
         trait Pace { fn tick(&self) -> i64; }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/b.rs"),
        "use crate::a::{Opaque, Token};\n\
         pub fn consume(t: Token) -> i64 { let _ = t; todo!() }\n\
         pub(crate) fn inspect(o: &Opaque) -> i64 { let _ = o; todo!() }\n",
    );
    let carries_pace = Submitted {
        ties: StatedTies {
            add: vec![StatedTie {
                node: "Pace".parse().expect("node"),
                place: Some("src/a.rs".parse().expect("place")),
                item: Some("Pace".parse().expect("item")),
                role: TieRole::code(CodeRole::CARRIES),
                reason: None,
            }],
            remove: Vec::new(),
        },
        ..Submitted::default()
    };
    let refused = accept_skeleton_on(
        &in_use,
        &dir,
        &opening,
        &["src/lib.rs", "src/a.rs", "src/b.rs"],
        &carries_pace,
    );
    assert!(
        refused
            .iter()
            .any(|msg| msg.contains("`Token`") && msg.contains("no visible constructor")),
        "private-only constructor must not satisfy sibling constructibility: {refused:?}"
    );
    assert!(
        refused
            .iter()
            .any(|msg| msg.contains("`Opaque`") && msg.contains("no visible accessors")),
        "all-private struct referenced in sibling stub must require visible accessors: {refused:?}"
    );
    assert!(
        refused
            .iter()
            .any(|msg| msg.contains("`Pace`") && msg.contains("module-private")),
        "private internal interface trait must be refused: {refused:?}"
    );
    assert_skeleton_formats_canonically(&in_use, &dir, &opening, &tree, &carries_pace);
}

fn assert_skeleton_brief_surfaces_pace(in_use: &InUse, dir: &fair_os::Scratch, opening: &Opening) {
    let read = folder(dir, opening);
    with_stage(in_use, read.at().expect("reads"), "skeleton", |stage, _| {
        let owned: Vec<UnitKey> = ["src/lib.rs", "src/a.rs", "src/b.rs"]
            .iter()
            .map(|u| u.parse().expect("unit"))
            .collect();
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        let brief = fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string();
        assert!(
            brief.contains("Internal `.fair` interface(s)") && brief.contains("`Pace`"),
            "skeleton brief must surface internal interface DI guidance:\n{brief}"
        );
    });
}

fn assert_skeleton_formats_canonically(
    in_use: &InUse,
    dir: &fair_os::Scratch,
    opening: &Opening,
    tree: &str,
    submitted: &Submitted,
) {
    // Valid visible seams with unformatted source -> accepted AND canonically formatted via rustfmt.
    put(
        dir,
        &format!("{tree}skeleton/src/a.rs"),
        "use std::fmt;\nuse std::collections::BTreeMap;\npub(crate) struct Token{id:i64}\nimpl Token{pub(crate) fn new(id:i64)->Self{let _=(id,BTreeMap::<u8,u8>::new());todo!()}pub(crate) fn id(&self)->i64{todo!()}}\n#[derive(Default)]\npub(super) struct Opaque{secret:i64}\nimpl Opaque{pub(super) fn secret(&self)->i64{let _=fmt::Error;todo!()}}\npub(crate) trait Pace{fn tick(&self)->i64;}\n",
    );
    let read = folder(dir, opening);
    with_stage(
        in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, at| {
            let owned: Vec<UnitKey> = ["src/lib.rs", "src/a.rs", "src/b.rs"]
                .iter()
                .map(|u| u.parse().expect("unit"))
                .collect();
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let mut rows = at.editing();
            let wrote = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    submitted,
                    &mut rows,
                )
                .expect("accept runs");
            assert!(
                wrote.refused().is_empty(),
                "valid visible seams must be accepted: {:?}",
                wrote
                    .refused()
                    .iter()
                    .map(|w| fair_base::Plainly(w).to_string())
                    .collect::<Vec<_>>()
            );
            let a_copy_path: RepoPath = format!("{tree}skeleton/src/a.rs").parse().expect("path");
            if let Some(Some(formatted)) = wrote.files().get(&a_copy_path) {
                let Whole(text) = Whole::printed(formatted);
                assert!(
                    text.contains("pub(crate) struct Token {\n"),
                    "accepted skeleton copy must be canonically rustfmt-formatted:\n{text}"
                );
            }
        },
    );
}

const VALID_CRATE_LINTS: &str = "\
#![forbid(
    unsafe_code,
    clippy::disallowed_methods,
    clippy::disallowed_types,
)]
#![deny(
    dead_code,
    unreachable_pub,
    unnameable_types,
)]
";

#[test]
fn bp7_ratchet_enforces_crate_root_lints_and_prod_allows() {
    use fair_project::StatedTie;
    use fair_ties::{CodeRole, TieRole};

    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let skel = "pub fn val(x: i64) -> i64 { todo!() }\n";
    let base_tie = |item: &str| StatedTie {
        node: "val".parse().expect("node"),
        place: Some("src/lib.rs".parse().expect("place")),
        item: Some(item.parse().expect("item")),
        role: TieRole::code(CodeRole::CARRIES),
        reason: None,
    };

    // 1. Rejects downgraded `#![deny(clippy::disallowed_methods)]` and missing `#![deny(dead_code, unreachable_pub, unnameable_types)]`.
    let downgraded = run_adopted_bodies_accept(
        design,
        "#![forbid(unsafe_code, clippy::disallowed_types)]\n\
         #![deny(clippy::disallowed_methods)]\n\
         pub fn val(x: i64) -> i64 { x }\n",
        skel,
        vec![base_tie("val")],
    );
    assert!(
        downgraded
            .iter()
            .any(|s| s.contains("clippy::disallowed_methods") && s.contains("downgraded")),
        "expected downgrade refusal for clippy::disallowed_methods: {downgraded:?}"
    );
    assert!(
        downgraded.iter().any(|s| s.contains("dead_code")
            && s.contains("unreachable_pub")
            && s.contains("unnameable_types")),
        "expected missing deny lints refusal: {downgraded:?}"
    );

    // 2. Rejects comment/docstring spoofed `#![forbid(...)]` / `#![deny(...)]`.
    let spoofed = run_adopted_bodies_accept(
        design,
        "//! #![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
         // #![deny(dead_code, unreachable_pub, unnameable_types)]\n\
         /* #![forbid(unsafe_code)] */\n\
         pub fn val(x: i64) -> i64 { x }\n",
        skel,
        vec![base_tie("val")],
    );
    assert!(
        spoofed
            .iter()
            .any(|s| s.contains("lacks required `#![forbid(...)]`")),
        "comment/docstring spoofed #![forbid] must be refused: {spoofed:?}"
    );
}

#[test]
fn bp7_ratchet_enforces_prod_allows_and_reasoned_expects() {
    use fair_project::StatedTie;
    use fair_ties::{CodeRole, TieRole};

    let valid_lints = VALID_CRATE_LINTS;
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let skel = "pub fn val(x: i64) -> i64 { todo!() }\n";
    let base_tie = |item: &str| StatedTie {
        node: "val".parse().expect("node"),
        place: Some("src/lib.rs".parse().expect("place")),
        item: Some(item.parse().expect("item")),
        role: TieRole::code(CodeRole::CARRIES),
        reason: None,
    };

    // Accepts multi-line `#![forbid(...)]` + `#![deny(...)]`, reasoned `#[expect(..., reason = "...")]`,
    // and `#[cfg(test)]` scoped `#[allow(...)]`; rejects `#[allow(dead_code)]` on prod fn and unreasoned `#[expect(...)]`.
    let good_multiline = run_adopted_bodies_accept(
        design,
        &format!(
            "{valid_lints}\
             #[expect(clippy::too_many_lines, reason = \"justified production expect\")]\n\
             pub fn val(x: i64) -> i64 {{ x }}\n\
             #[derive(serde::Deserialize)]\n\
             #[expect(dead_code, reason = \"deserialized wire variants\")]\n\
             enum Wire {{ Ping }}\n\
             #[cfg(test)]\n\
             mod tests {{\n\
                 #[allow(dead_code)]\n\
                 fn helper() -> i64 {{ 1 }}\n\
                 #[test]\n\
                 fn checks_val() {{ assert_eq!(super::val(helper()), 1); }}\n\
             }}\n"
        ),
        skel,
        vec![
            base_tie("val"),
            base_tie("Wire"),
            StatedTie {
                node: "val".parse().expect("node"),
                place: Some("src/lib.rs".parse().expect("place")),
                item: Some("tests::checks_val".parse().expect("item")),
                role: TieRole::code(CodeRole::TESTS),
                reason: Some("corner_case: verifies val".parse().expect("reason")),
            },
        ],
    );
    assert!(
        good_multiline.is_empty(),
        "multi-line lints + reasoned expect + cfg(test) allow must pass: {good_multiline:?}"
    );

    let prod_allow = run_adopted_bodies_accept(
        design,
        &format!(
            "{valid_lints}\
             #[allow(dead_code)]\n\
             pub fn val(x: i64) -> i64 {{ x }}\n"
        ),
        skel,
        vec![base_tie("val")],
    );
    assert!(
        prod_allow.iter().any(|s| s.contains("`allow`")),
        "production #[allow(dead_code)] must be refused: {prod_allow:?}"
    );

    let unreasoned_expect = run_adopted_bodies_accept(
        design,
        &format!(
            "{valid_lints}\
             #[expect(clippy::too_many_lines)]\n\
             pub fn val(x: i64) -> i64 {{ x }}\n"
        ),
        skel,
        vec![base_tie("val")],
    );
    assert!(
        unreasoned_expect.iter().any(|s| s.contains("`allow`")),
        "unreasoned #[expect(...)] without reason must be refused: {unreasoned_expect:?}"
    );
}

// What the bodies refuse of a module that a task changes from `before` to `after`, either written
// fresh or kept to what its change edited.
fn module_refusals(
    opening: &Opening,
    (before, after): (&fair_os::Scratch, &fair_os::Scratch),
    fresh: bool,
    (unit, path): (&str, &str),
) -> Vec<String> {
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let bodies = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let (read, offered) = (folder(before, opening), folder(after, opening));
    let revision = in_use.read(read.at().expect("reads"));
    let stage = revision.of_layer(bodies).next().expect("bodies");
    let at = revision.at();
    let offered = offered.at().expect("reads").files();
    let owned = [unit.parse::<UnitKey>().expect("unit")];
    let why = [fair_layer::TaskWhy::Found];
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    facts.why = &why;
    facts.fresh = fresh;
    let changed = BTreeSet::from([path.parse::<RepoPath>().expect("path")]);
    let mut rows = at.editing();
    stage
        .accept(
            &facts,
            at.design(),
            offered,
            ChangedFiles::new(offered, &changed),
            &Submitted::default(),
            &mut rows,
        )
        .expect("accept")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect()
}

#[test]
fn bp7_ratchet_enforces_scattered_inherent_impls_across_module_tree() {
    let opening = opening();
    let dir = scattered_impls_fixture(&opening);
    let judged = |dirs: (&fair_os::Scratch, &fair_os::Scratch), fresh, unit, path| {
        module_refusals(&opening, dirs, fresh, (unit, path))
    };
    let check_module = |dir, unit, path| judged((dir, dir), true, unit, path);

    let bar_refused = check_module(&dir, "src/bar.rs", "crates/alpha/src/bar.rs");
    assert!(
        bar_refused
            .iter()
            .any(|s| s.contains("scattered inherent `impl Foo`")),
        "sibling inherent `impl<'a, T> Foo<'a, T>` in src/bar.rs must be refused: {bar_refused:?}"
    );
    assert!(
        !bar_refused
            .iter()
            .any(|s| s.contains("Display") || s.contains("From")),
        "trait impls must never be flagged as scattered inherent impls: {bar_refused:?}"
    );
    let paths_refused = check_module(&dir, "src/ties/paths.rs", "crates/alpha/src/ties/paths.rs");
    assert!(
        paths_refused
            .iter()
            .any(|s| s.contains("scattered inherent `impl At`")),
        "sibling inherent `impl At` in src/ties/paths.rs must be refused: {paths_refused:?}"
    );
    for (unit, file) in [
        ("src/foo.rs", "crates/alpha/src/foo.rs"),
        ("src/foo/ext.rs", "crates/alpha/src/foo/ext.rs"),
        (
            "src/ties/table/merge.rs",
            "crates/alpha/src/ties/table/merge.rs",
        ),
    ] {
        let res = check_module(&dir, unit, file);
        assert!(
            !res.iter().any(|s| s.contains("scattered inherent")),
            "{unit} must be accepted: {res:?}"
        );
    }

    let bar = ("src/bar.rs", "crates/alpha/src/bar.rs");
    let stood = judged((&dir, &dir), false, bar.0, bar.1);
    assert!(
        !stood.iter().any(|s| s.contains("scattered inherent")),
        "a change kept to its nodes may not move an impl that stood: {stood:?}"
    );

    // Clean sibling (only trait impl + #[cfg(test)] inherent impl) passes.
    let clean = scattered_impls_fixture(&opening);
    put(
        &clean,
        "crates/alpha/src/bar.rs",
        "pub struct Bar { pub v: i64 }\n\
         impl std::fmt::Display for Bar {\n\
             fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, \"{}\", self.v) }\n\
         }\n\
         #[cfg(test)]\n\
         mod tests {\n\
             use crate::foo::Foo;\n\
             impl<'a, T> Foo<'a, T> { fn test_only(&self) {} }\n\
         }\n",
    );
    let bar_clean = check_module(&clean, bar.0, bar.1);
    assert!(
        !bar_clean.iter().any(|s| s.contains("scattered inherent")),
        "trait impl + #[cfg(test)] inherent impl must be accepted: {bar_clean:?}"
    );
    let added = judged((&clean, &dir), false, bar.0, bar.1);
    assert!(
        (added.iter()).any(|s| s.contains("scattered inherent `impl Foo`")),
        "an impl that a kept change adds away from its type must be refused: {added:?}"
    );
}

fn scattered_impls_fixture(opening: &Opening) -> fair_os::Scratch {
    let mod_design = "\
# fair 1.0
via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }
pub record Foo { v: int }
pub record Bar { v: int }
pub record At { v: int }
pub record TiesTable { v: int }
";
    let dir = project(
        opening,
        &[("project.fair", mod_design)],
        &[
            ("crates/alpha/Cargo.toml", MANIFEST),
            (
                "crates/alpha/src/lib.rs",
                &format!(
                    "{VALID_CRATE_LINTS}\
                     mod foo;\nmod bar;\nmod ties;\n\
                     pub use foo::Foo;\npub use bar::Bar;\n\
                     pub use ties::at::At;\npub use ties::table::TiesTable;\n"
                ),
            ),
            (
                "crates/alpha/src/foo.rs",
                "mod ext;\npub struct Foo<'a, T> { pub v: &'a T }\nimpl<'a, T> Foo<'a, T> { pub fn get(&self) -> &'a T { self.v } }\n",
            ),
            (
                "crates/alpha/src/foo/ext.rs",
                "use super::Foo;\nimpl<'a, T> Foo<'a, T> { pub fn extra(&self) -> &'a T { self.v } }\n",
            ),
            (
                "crates/alpha/src/bar.rs",
                "use crate::foo::Foo;\n\
                 pub struct Bar { pub v: i64 }\n\
                 impl<'a, T> Foo<'a, T> { pub fn scattered(&self) -> &'a T { self.v } }\n\
                 impl std::fmt::Display for Bar {\n\
                     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, \"{}\", self.v) }\n\
                 }\n\
                 impl<'a> From<&'a Bar> for i64 { fn from(b: &'a Bar) -> i64 { b.v } }\n\
                 #[cfg(test)]\n\
                 mod tests {\n\
                     use crate::foo::Foo;\n\
                     impl<'a, T> Foo<'a, T> { fn test_only(&self) {} }\n\
                 }\n",
            ),
            (
                "crates/alpha/src/ties.rs",
                "pub(crate) mod at;\npub(crate) mod paths;\npub(crate) mod table;\n",
            ),
            (
                "crates/alpha/src/ties/at.rs",
                "pub struct At { pub v: i64 }\n",
            ),
            (
                "crates/alpha/src/ties/paths.rs",
                "use super::at::At;\nimpl At { pub fn scattered_at(&self) -> i64 { self.v } }\n",
            ),
            (
                "crates/alpha/src/ties/table.rs",
                "mod merge;\npub struct TiesTable { pub v: i64 }\n",
            ),
            (
                "crates/alpha/src/ties/table/merge.rs",
                "use super::TiesTable;\nimpl TiesTable { pub fn merge(&self) -> i64 { self.v } }\n",
            ),
        ],
    );
    place(
        &dir,
        opening,
        &[
            ("Foo", "src/foo.rs"),
            ("Bar", "src/bar.rs"),
            ("At", "src/ties/at.rs"),
            ("TiesTable", "src/ties/table.rs"),
        ],
    );
    dir
}

#[test]
fn bp7_ratchet_enforces_binary_firewall() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    // Binary crate (`src/main.rs` + `src/app.rs` firewall) handled cleanly.
    let bin_design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/binapp\", adopted = true, lang = rust }\n\
        pub fn run(x: int) → int = x\n";
    let bin_dir = project(
        &opening,
        &[("project.fair", bin_design)],
        &[
            ("crates/binapp/Cargo.toml", MANIFEST),
            (
                "crates/binapp/src/main.rs",
                "#![deny(dead_code, unreachable_pub, unnameable_types, clippy::disallowed_methods, clippy::disallowed_types)]\n\
                 mod app;\n\
                 fn main() { let _ = app::run(0); }\n",
            ),
            (
                "crates/binapp/src/app.rs",
                "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
                 pub fn run(x: i64) -> i64 { x }\n",
            ),
        ],
    );
    place(&bin_dir, &opening, &[("run", "src/app.rs")]);
    let run_bin_accept = |bin_dir: &fair_os::Scratch| {
        let r = folder(bin_dir, &opening);
        let rev = in_use.read(r.at().expect("reads"));
        let st = rev.of_layer(bodies_layer).next().expect("bodies");
        let u_main: UnitKey = "src/main.rs".parse().expect("unit");
        let owned = [u_main];
        let why = [fair_layer::TaskWhy::Found];
        let mut f = TaskFacts::made((&owned[..], Direction::Carry));
        f.stale = &owned[..];
        f.fresh = true;
        f.why = &why;
        let cset = BTreeSet::from(["crates/binapp/src/main.rs"
            .parse::<RepoPath>()
            .expect("path")]);
        let mut rows = rev.at().editing();
        st.accept(
            &f,
            rev.at().design(),
            rev.at().files(),
            ChangedFiles::new(rev.at().files(), &cset),
            &Submitted::default(),
            &mut rows,
        )
        .expect("accept")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect::<Vec<_>>()
    };
    let bin_ok = run_bin_accept(&bin_dir);
    assert!(
        !bin_ok.iter().any(|s| s.contains("lacks required")),
        "binary crate with main.rs + app.rs firewall must pass: {bin_ok:?}"
    );
    // Remove `clippy::disallowed_types` from `src/app.rs` -> now downgraded to deny only -> REFUSED.
    put(
        &bin_dir,
        "crates/binapp/src/app.rs",
        "#![forbid(unsafe_code, clippy::disallowed_methods)]\npub fn run(x: i64) -> i64 { x }\n",
    );
    let bin_bad = run_bin_accept(&bin_dir);
    assert!(
        bin_bad
            .iter()
            .any(|s| s.contains("clippy::disallowed_types")),
        "binary crate missing forbid(clippy::disallowed_types) in both main.rs and app.rs must be refused: {bin_bad:?}"
    );
}

#[test]
fn bp7_ratchet_runs_on_carry_back_for_adopted_crates() {
    use fair_layer::HandEdit;
    use fair_layer::engine::UnitPaths;

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    // Direction::Back enforces BP-7 ratchet on adopted crates (refuses #[allow(dead_code)]).
    let back_src = format!(
        "{VALID_CRATE_LINTS}\
         #[allow(dead_code)]\n\
         pub enum Role {{ Carries, Places, Tests, None }}\n\
         impl Role {{ pub const TIED: [Role; 3] = [Role::Carries, Role::Places, Role::Tests]; }}\n\
         pub fn use_tied() -> usize {{ Role::TIED.len() }}\n"
    );
    let (back_dir, back_repo) = back_edit_project(&opening, &back_src);
    let was_b = back_repo.put(&Whole(back_src.clone())).expect("blob");
    let now_b = back_repo.put(&Whole(back_src)).expect("blob");
    let back_read = folder(&back_dir, &opening);
    let back_rev = in_use.read(back_read.at().expect("reads"));
    let back_stage = back_rev.of_layer(bodies_layer).next().expect("bodies");
    let (_, back_units) = back_stage.units().expect("units");
    let lib_u: UnitKey = "src/lib.rs".parse().expect("unit");
    let lib_p: RepoPath = "crates/alpha/src/lib.rs".parse().expect("path");
    let owned_back = [lib_u.clone()];
    let own_paths = UnitPaths::of_units(
        back_units
            .get(&lib_u)
            .into_iter()
            .map(std::sync::Arc::as_ref),
    );
    let blobs = EditBlobs::Recorded {
        was: was_b,
        now: Some(now_b),
    };
    let edits = own_paths.edits(&[HandEdit::made((&lib_p, &blobs, &back_repo))]);
    let mut back_facts = TaskFacts::made((&owned_back[..], Direction::Back));
    back_facts.stale = &owned_back[..];
    back_facts.edits = &edits;
    let fair_set = BTreeSet::from(["design/project.fair".parse::<RepoPath>().expect("path")]);
    let mut back_rows = back_rev.at().editing();
    let back_refused: Vec<String> = back_stage
        .accept(
            &back_facts,
            back_rev.at().design(),
            back_rev.at().files(),
            ChangedFiles::new(back_rev.at().files(), &fair_set),
            &Submitted::default(),
            &mut back_rows,
        )
        .expect("accept")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    assert!(
        back_refused.iter().any(|s| s.contains("`allow`")),
        "Direction::Back must enforce BP-7 ratchet on adopted crates: {back_refused:?}"
    );
}

const WS_LINTS_MANIFEST: &str = "\
[workspace]
members = [\"crates/alpha\"]

[workspace.lints.rust]
unsafe_code = \"forbid\"
dead_code = \"deny\"
unreachable_pub = \"deny\"
unnameable_types = \"deny\"
";

const PKG_INHERITING_LINTS: &str = "\
[package]
name = \"alpha\"
version = \"0.1.0\"
edition = \"2024\"

[lints]
workspace = true
";

const PKG_NO_LINTS: &str = "\
[package]
name = \"alpha\"
version = \"0.1.0\"
edition = \"2024\"
";

// What the bodies refuse of a module as `dir` holds it, written fresh.
fn accept_bodies_unit_changed(
    dir: &fair_os::Scratch,
    opening: &Opening,
    stale_unit: &str,
    changed_path: &str,
) -> Vec<String> {
    module_refusals(opening, (dir, dir), true, (stale_unit, changed_path))
}

#[test]
fn a_carry_is_refused_for_written_code_it_marks_as_a_stub_and_not_for_a_neighbours_stub() {
    let opening = opening();
    let (written, marked) = (
        scattered_impls_fixture(&opening),
        scattered_impls_fixture(&opening),
    );
    let bar = "crates/alpha/src/bar.rs";
    put(
        &marked,
        bar,
        "// fair-skeleton-stub\npub struct Bar { pub v: i64 }\n",
    );
    let refused = |before, after| {
        let refused = module_refusals(&opening, (before, after), false, ("src/foo.rs", bar));
        refused.iter().any(|s| s.contains("fair-skeleton-stub"))
    };
    assert!(refused(&written, &marked));
    assert!(!refused(&marked, &marked));
}

#[test]
fn a_carry_is_refused_for_a_lint_it_drops_and_not_for_one_the_crate_lacked() {
    let opening = opening();
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let crate_with = |lints: &str| {
        let lib = format!("{lints}pub fn val(x: i64) -> i64 {{ x }}\n");
        let dir = project(
            &opening,
            &[("project.fair", design)],
            &[
                ("crates/alpha/Cargo.toml", MANIFEST),
                ("crates/alpha/src/lib.rs", &lib),
            ],
        );
        place(&dir, &opening, &[("val", "src/lib.rs")]);
        dir
    };
    let (whole, lacking) = (
        crate_with(VALID_CRATE_LINTS),
        crate_with("#![forbid(unsafe_code)]\n#![deny(clippy::disallowed_methods)]\n"),
    );
    let lib = ("src/lib.rs", "crates/alpha/src/lib.rs");
    let refused = |before, after, fresh| {
        let refused = module_refusals(&opening, (before, after), fresh, lib);
        refused.iter().any(|s| s.contains("lacks required"))
    };
    assert!(!refused(&lacking, &lacking, false));
    assert!(refused(&whole, &lacking, false));
    assert!(refused(&lacking, &lacking, true));
}

#[test]
fn a_carry_is_refused_for_an_oracle_word_it_adds_and_not_for_one_the_file_held() {
    let opening = opening();
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let crate_with = |words: &str| {
        let lib = format!("{VALID_CRATE_LINTS}{words}pub fn val(x: i64) -> i64 {{ x }}\n");
        let dir = project(
            &opening,
            &[("project.fair", design)],
            &[
                ("crates/alpha/Cargo.toml", MANIFEST),
                ("crates/alpha/src/lib.rs", &lib),
            ],
        );
        place(&dir, &opening, &[("val", "src/lib.rs")]);
        dir
    };
    let held = "const HELD: &str = \"SpecHooks\";\n";
    let (clean, holds, adds) = (
        crate_with(""),
        crate_with(held),
        crate_with(&format!("{held}const ADDED: &str = \"UnboundHooks\";\n")),
    );
    let lib = ("src/lib.rs", "crates/alpha/src/lib.rs");
    let refused = |before, after, fresh| -> Vec<&str> {
        let refused = module_refusals(&opening, (before, after), fresh, lib);
        (["SpecHooks", "UnboundHooks"].into_iter())
            .filter(|word| refused.iter().any(|said| said.contains(word)))
            .collect()
    };
    assert_eq!(refused(&holds, &holds, false), Vec::<&str>::new());
    assert_eq!(refused(&holds, &adds, false), ["UnboundHooks"]);
    assert_eq!(refused(&clean, &holds, false), ["SpecHooks"]);
    assert_eq!(refused(&holds, &holds, true), ["SpecHooks"]);
}

/// Several test targets of a crate may declare one module, whose file only one of them can own.
#[test]
fn a_carry_is_refused_for_a_mod_line_it_adds_and_not_for_one_the_file_held() {
    let opening = opening();
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let crate_with = |mods: &str| {
        let lib = format!("{VALID_CRATE_LINTS}pub fn val(x: i64) -> i64 {{ x }}\n");
        let test = format!("{mods}#[test]\nfn works() {{}}\n");
        let dir = project(
            &opening,
            &[("project.fair", design)],
            &[
                ("crates/alpha/Cargo.toml", MANIFEST),
                ("crates/alpha/src/lib.rs", &lib),
                ("crates/alpha/tests/one.rs", &test),
                ("crates/alpha/tests/common/mod.rs", "pub fn shared() {}\n"),
            ],
        );
        place(&dir, &opening, &[("val", "src/lib.rs")]);
        let tree = part(&folder(&dir, &opening).at().expect("reads"));
        put(&dir, &format!("{tree}skeleton/tests/one.rs"), &test);
        dir
    };
    let (without, with) = (crate_with(""), crate_with("mod common;\n"));
    let refused = |before, after, fresh| {
        let one = ("tests/one.rs", "crates/alpha/tests/one.rs");
        let refused = module_refusals(&opening, (before, after), fresh, one);
        refused.iter().any(|said| said.contains("`mod common;`"))
    };
    assert!(!refused(&with, &with, false));
    assert!(refused(&without, &with, false));
    assert!(refused(&with, &with, true));
}

#[test]
fn bp7_ratchet_catches_warn_downgrade_and_dual_roots() {
    let opening = opening();
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";

    // 1. `#![warn(dead_code)]` downgrade over `[lints] workspace = true` must be refused.
    let warn_dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", WS_LINTS_MANIFEST),
            ("crates/alpha/Cargo.toml", PKG_INHERITING_LINTS),
            (
                "crates/alpha/src/lib.rs",
                "#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\n\
                 #![warn(dead_code)]\n\
                 pub fn val(x: i64) -> i64 { x }\n",
            ),
        ],
    );
    place(&warn_dir, &opening, &[("val", "src/lib.rs")]);
    let warn_refused =
        accept_bodies_unit_changed(&warn_dir, &opening, "src/lib.rs", "crates/alpha/src/lib.rs");
    assert!(
        warn_refused
            .iter()
            .any(|s| s.contains("dead_code") && s.contains("#![warn(...)]")),
        "#![warn(dead_code)] downgrade over workspace lints must be refused: {warn_refused:?}"
    );

    // 2. Dual `src/lib.rs` + `src/main.rs`: compliant `src/lib.rs` must not hide missing lints on `src/main.rs`.
    put(
        &warn_dir,
        "crates/alpha/src/lib.rs",
        &format!("{VALID_CRATE_LINTS}pub fn val(x: i64) -> i64 {{ x }}\n"),
    );
    put(
        &warn_dir,
        "crates/alpha/src/main.rs",
        "fn main() { let _ = alpha::val(1); }\n",
    );
    let dual_refused =
        accept_bodies_unit_changed(&warn_dir, &opening, "src/lib.rs", "crates/alpha/src/lib.rs");
    assert!(
        dual_refused
            .iter()
            .any(|s| s.contains("src/main.rs") && s.contains("clippy::disallowed_methods")),
        "dual lib.rs + main.rs must independently check src/main.rs: {dual_refused:?}"
    );
    put(
        &warn_dir,
        "crates/alpha/src/main.rs",
        "#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\nfn main() { let _ = alpha::val(1); }\n",
    );
    let dual_ok =
        accept_bodies_unit_changed(&warn_dir, &opening, "src/lib.rs", "crates/alpha/src/lib.rs");
    assert!(
        !dual_ok.iter().any(|s| s.contains("lacks required")),
        "dual lib.rs + compliant main.rs must pass: {dual_ok:?}"
    );
}

#[test]
fn bp7_ratchet_catches_cargo_toml_edits_on_carry_and_back() {
    use fair_layer::HandEdit;
    use fair_layer::engine::UnitPaths;

    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let bodies_layer = in_use
        .layers()
        .find(|one| one.name().name().as_str() == "bodies")
        .expect("bodies");
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";

    let cargo_only_dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", WS_LINTS_MANIFEST),
            ("crates/alpha/Cargo.toml", PKG_NO_LINTS),
            (
                "crates/alpha/src/lib.rs",
                "#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\n\
                 pub fn val(x: i64) -> i64 { x }\n",
            ),
        ],
    );
    place(&cargo_only_dir, &opening, &[("val", "src/lib.rs")]);
    let cargo_carry = accept_bodies_unit_changed(
        &cargo_only_dir,
        &opening,
        "Cargo.toml",
        "crates/alpha/Cargo.toml",
    );
    assert!(
        cargo_carry
            .iter()
            .any(|s| s.contains("unsafe_code") || s.contains("dead_code")),
        "Cargo.toml-only Carry removing [lints] workspace = true must be refused: {cargo_carry:?}"
    );

    let back_repo = init_blob_repo(&cargo_only_dir, &opening);
    let was_toml = back_repo
        .put(&Whole(PKG_INHERITING_LINTS.to_owned()))
        .expect("blob");
    let now_toml = back_repo
        .put(&Whole(PKG_NO_LINTS.to_owned()))
        .expect("blob");
    let back_read = folder(&cargo_only_dir, &opening);
    let back_rev = in_use.read(back_read.at().expect("reads"));
    let back_stage = back_rev.of_layer(bodies_layer).next().expect("bodies");
    let (_, back_units) = back_stage.units().expect("units");
    let toml_u: UnitKey = "Cargo.toml".parse().expect("unit");
    let toml_p: RepoPath = "crates/alpha/Cargo.toml".parse().expect("path");
    let owned_back = [toml_u.clone()];
    let own_paths = UnitPaths::of_units(
        back_units
            .get(&toml_u)
            .into_iter()
            .map(std::sync::Arc::as_ref),
    );
    let blobs = EditBlobs::Recorded {
        was: was_toml,
        now: Some(now_toml),
    };
    let edits = own_paths.edits(&[HandEdit::made((&toml_p, &blobs, &back_repo))]);
    let mut back_facts = TaskFacts::made((&owned_back[..], Direction::Back));
    back_facts.stale = &owned_back[..];
    back_facts.edits = &edits;
    let fair_set = BTreeSet::from(["design/project.fair".parse::<RepoPath>().expect("path")]);
    let mut back_rows = back_rev.at().editing();
    let cargo_back: Vec<String> = back_stage
        .accept(
            &back_facts,
            back_rev.at().design(),
            back_rev.at().files(),
            ChangedFiles::new(back_rev.at().files(), &fair_set),
            &Submitted::default(),
            &mut back_rows,
        )
        .expect("accept")
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    assert!(
        cargo_back
            .iter()
            .any(|s| s.contains("unsafe_code") || s.contains("dead_code")),
        "Cargo.toml-only Back removing [lints] workspace = true must be refused: {cargo_back:?}"
    );
}

#[test]
fn bp7_ratchet_requires_explicit_workspace_lint_inheritance_on_root_packages() {
    let opening = opening();
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let root_pkg_no_inherit = "\
[package]
name = \"alpha\"
version = \"0.1.0\"
edition = \"2024\"

[workspace]
members = []

[workspace.lints.rust]
unsafe_code = \"forbid\"
dead_code = \"deny\"
unreachable_pub = \"deny\"
unnameable_types = \"deny\"
";
    let root_pkg_dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("crates/alpha/Cargo.toml", root_pkg_no_inherit),
            (
                "crates/alpha/src/lib.rs",
                "#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\n\
                 pub fn val(x: i64) -> i64 { x }\n",
            ),
        ],
    );
    place(&root_pkg_dir, &opening, &[("val", "src/lib.rs")]);
    let root_no_inherit_refused = accept_bodies_unit_changed(
        &root_pkg_dir,
        &opening,
        "src/lib.rs",
        "crates/alpha/src/lib.rs",
    );
    assert!(
        root_no_inherit_refused
            .iter()
            .any(|s| s.contains("unsafe_code") && s.contains("lacks required `#![forbid(...)]`")),
        "root package without [lints] workspace = true must NOT inherit [workspace.lints]: {root_no_inherit_refused:?}"
    );
    put(
        &root_pkg_dir,
        "crates/alpha/Cargo.toml",
        &format!("{root_pkg_no_inherit}\n[lints]\nworkspace = true\n"),
    );
    let root_with_inherit_ok = accept_bodies_unit_changed(
        &root_pkg_dir,
        &opening,
        "src/lib.rs",
        "crates/alpha/src/lib.rs",
    );
    assert!(
        !root_with_inherit_ok
            .iter()
            .any(|s| s.contains("lacks required")),
        "root package with [lints] workspace = true must inherit its own [workspace.lints]: {root_with_inherit_ok:?}"
    );
}

#[test]
fn bp7_ratchet_catches_cfg_attr_warn_downgrades() {
    let opening = opening();
    let design = "# fair 1.0\n\
        via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }\n\
        pub fn val(x: int) → int = x\n";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[
            ("Cargo.toml", WS_LINTS_MANIFEST),
            ("crates/alpha/Cargo.toml", PKG_INHERITING_LINTS),
            (
                "crates/alpha/src/lib.rs",
                "#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\n\
                 #![cfg_attr(not(test), warn(dead_code))]\n\
                 pub fn val(x: i64) -> i64 { x }\n",
            ),
        ],
    );
    place(&dir, &opening, &[("val", "src/lib.rs")]);
    let refused =
        accept_bodies_unit_changed(&dir, &opening, "src/lib.rs", "crates/alpha/src/lib.rs");
    assert!(
        refused
            .iter()
            .any(|s| s.contains("dead_code") && s.contains("#![warn(...)]")),
        "#![cfg_attr(not(test), warn(dead_code))] downgrade must be refused: {refused:?}"
    );

    put(
        &dir,
        "crates/alpha/src/lib.rs",
        "#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\n\
         #![cfg_attr(test, warn(dead_code))]\n\
         pub fn val(x: i64) -> i64 { x }\n",
    );
    let ok = accept_bodies_unit_changed(&dir, &opening, "src/lib.rs", "crates/alpha/src/lib.rs");
    assert!(
        !ok.iter().any(|s| s.contains("lacks required")),
        "#![cfg_attr(test, warn(dead_code))] must be accepted: {ok:?}"
    );
}

#[test]
fn piece3a_private_helper_types_govern_instead_of_placing() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let design = "\
# fair 1.0
via deliver.code { path = \"..\", lang = rust }
type HelperNum = int where self ≥ 0
const HELPER_LIMIT: int = 10
enum HelperPhase = idle | busy
record HelperRow { phase: HelperPhase, n: HelperNum }
fn helper_ok(r: HelperRow) → bool = r.n ≤ HELPER_LIMIT
pub opaque record PublicTable { rows: list[HelperRow] }
  pub op is_valid(self) → bool = ∀ r ∈ self.rows · helper_ok(r)
interface InternalPort
  op fetch(int) → int
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    let read = folder(&dir, &opening);
    with_stage(
        &in_use,
        read.at().expect("reads"),
        "module_map",
        |stage, at| {
            let map_units = units(stage);
            let placed_names: BTreeSet<String> = map_units
                .keys()
                .filter_map(|u| {
                    let key: NodeKey = u.to_string().parse().ok()?;
                    Some(at.design().shown(key).cited().to_string())
                })
                .collect();
            assert!(
                placed_names.contains("PublicTable") && placed_names.contains("InternalPort"),
                "pub record and internal interface must stay placed: {placed_names:?}"
            );
            for helper in [
                "HelperNum",
                "HELPER_LIMIT",
                "HelperPhase",
                "HelperRow",
                "helper_ok",
            ] {
                assert!(
                    !placed_names.contains(helper),
                    "private modeling helper `{helper}` must NOT be placed in module_map: {placed_names:?}"
                );
            }
        },
    );
}

#[test]
fn piece3c_pub_rule_only_crate_stays_internal() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let pub_rule_only = "\
# fair 1.0
via deliver.code { path = \"..\", lang = rust }
record JobSpec { n: int }
pub rule positive must then ∀ j ∈ JobSpec · j.n ≥ 0 ∨ j.n < 0
";
    let dir1 = project(
        &opening,
        &[("project.fair", pub_rule_only)],
        &[("Cargo.toml", MANIFEST)],
    );
    let read1 = folder(&dir1, &opening);
    with_stage(
        &in_use,
        read1.at().expect("reads"),
        "module_map",
        |stage, at| {
            let placed: BTreeSet<String> = units(stage)
                .keys()
                .filter_map(|u| {
                    let key: NodeKey = u.to_string().parse().ok()?;
                    Some(at.design().shown(key).cited().to_string())
                })
                .collect();
            assert!(
                placed.contains("JobSpec"),
                "pub rule-only crate must stay InternalOnly and keep JobSpec placed: {placed:?}"
            );
        },
    );
}

const PIECE3D_DESIGN: &str = "\
# fair 1.0
via deliver.code { path = \"../crates/alpha\", lang = rust }
enum MPhase = idle | busy
enum MEvent = go
record MState { phase: MPhase, n: int } where m_ok(n)
fn m_ok(n: int) → bool = n ≥ 0
machine m_machine over MState.phase on MEvent initial idle otherwise stay
  idle on go → busy
fn merge_helper(x: int) → int = x + 1
pub record Table { n: int }
  op hidden_step(self) → int = self.n
  pub op merged(self, x: int) → int = merge_helper(self.n + x)
";

#[test]
fn piece3d_private_helper_routing_machine_fn_and_unshown() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let dir2 = project(
        &opening,
        &[("project.fair", PIECE3D_DESIGN)],
        &[
            (
                "crates/alpha/Cargo.toml",
                "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/alpha/src/lib.rs",
                "mod merge;\nmod table;\npub use table::Table;\n",
            ),
            (
                "crates/alpha/src/table.rs",
                "pub struct Table { pub n: i64 }\n",
            ),
            (
                "crates/alpha/src/merge.rs",
                "use crate::Table;\nimpl Table { pub fn merged(&self, x: i64) -> i64 { self.n + x + 1 } }\n",
            ),
        ],
    );
    place(
        &dir2,
        &opening,
        &[("Table", "src/table.rs"), ("Table.merged", "src/merge.rs")],
    );
    let read2 = folder(&dir2, &opening);
    with_stage(
        &in_use,
        read2.at().expect("reads"),
        "bodies",
        |stage, at| {
            let design = at.design();
            let helper_key = design
                .resolve(&"merge_helper".parse().unwrap())
                .expect("merge_helper");
            let hidden_op_key = design
                .resolve(&"Table.hidden_step".parse().unwrap())
                .expect("Table.hidden_step");
            let body_units = units(stage);
            let merge_reads = body_units[&"src/merge.rs".parse().unwrap()].reads();
            let table_reads = body_units[&"src/table.rs".parse().unwrap()].reads();
            assert!(
                merge_reads
                    .iter()
                    .any(|(k, _)| *k == fair_base::PartKey::Section(helper_key)),
                "private helper used by sibling-placed Table.merged must govern src/merge.rs: {merge_reads:?}"
            );
            assert!(
                !table_reads
                    .iter()
                    .any(|(k, _)| *k == fair_base::PartKey::Section(helper_key)),
                "helper used only by Table.merged (src/merge.rs) should not falsely govern src/table.rs"
            );
            // No unplaceable UNREALIZED finding for machine-only private fn `m_ok`.
            let noted = stage.noted().expect("noted");
            assert!(
                noted.is_empty(),
                "machine-only private fn m_ok must not emit UNREALIZED: {noted:?}"
            );
            // Incremental `.fair` edit to untied `merge_helper` must NOT be refused by refuse_unshown,
            // and private `Table.hidden_step` must NOT be required as a Rust method.
            let owned = ["src/merge.rs".parse::<UnitKey>().unwrap()];
            let changed_parts = [fair_base::PartKey::Section(helper_key)];
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            facts.changed = &changed_parts[..];
            let changed_paths = BTreeSet::from([path("crates/alpha/src/merge.rs")]);
            let changed = ChangedFiles::new(at.files(), &changed_paths);
            let mut rows = at.editing();
            let out = stage
                .accept(
                    &facts,
                    design,
                    at.files(),
                    changed,
                    &Submitted::default(),
                    &mut rows,
                )
                .expect("accept");
            let refused: Vec<String> = out
                .refused()
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect();
            assert!(
                refused.is_empty(),
                "incremental edit to untied private helper must not be refused by refuse_unshown: {refused:?}"
            );
            let _ = hidden_op_key;
        },
    );
}

#[test]
fn piece4a_skeleton_enforces_cost_table_crate_lints_and_keeps_stub_seeding() {
    let (opening, in_use, dir, tree) = piece4_cost_table_fixture();
    let read = folder(&dir, &opening);

    let brief_text =
        skeleton_brief_for(&in_use, &read, &["src/lib.rs", "src/table.rs", "src/at.rs"]);
    assert!(
        brief_text.contains("unsafe_code")
            && brief_text
                .contains("do not add `#![deny(dead_code, unreachable_pub, unnameable_types)]`")
            && brief_text.contains("via cost.table"),
        "skeleton brief must state forbid lints, defer deny lints to bodies, and state cost.table guidance:\n{brief_text}"
    );

    // Replay v27's exact metadata-map bypass: TiesTable has `row_lines: BTreeMap` + flat `BTreeSet`,
    // and TiesAt has `folds: BTreeMap` + flat `Vec` (zero table-indexing maps!), plus missing forbid
    // lint (`unsafe_code`) and an un-reexported `pub` item in a private module despite omitting
    // `#![deny(unreachable_pub)]` in the skeleton.
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\n\
         mod at;\nmod table;\n\
         pub use at::TiesAt;\npub use table::TiesTable;\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/table.rs"),
        "use std::collections::{BTreeMap, BTreeSet};\n\
         pub struct LeakedHelper;\n\
         pub struct TiesTable { entries: BTreeSet<i64>, row_lines: BTreeMap<i64, i64>, unread: Vec<String> }\n\
         impl TiesTable { pub fn new() -> Self { todo!() } pub fn len(&self) -> i64 { todo!() } }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/at.rs"),
        "use std::collections::BTreeMap;\n\
         pub struct TiesAt { entries: Vec<i64>, folds: BTreeMap<i64, i64> }\n\
         impl TiesAt { pub fn new() -> Self { todo!() } pub fn count_all(&self) -> i64 { todo!() } }\n",
    );
    let skel_bad = refused_carry(
        &in_use,
        &read,
        "skeleton",
        &["src/lib.rs", "src/table.rs", "src/at.rs"],
    );
    assert!(
        skel_bad.iter().any(|m| m.contains("unsafe_code"))
            && !skel_bad.iter().any(|m| m.contains("dead_code"))
            && skel_bad
                .iter()
                .any(|m| m.contains("LeakedHelper") && m.contains("unreachable_pub")),
        "skeleton must enforce forbid and unreachable_pub without requiring dead_code: {skel_bad:?}"
    );
    assert!(
        skel_bad
            .iter()
            .any(|m| m.contains("TiesTable") && m.contains("via cost.table"))
            && skel_bad
                .iter()
                .any(|m| m.contains("TiesAt") && m.contains("via cost.table")),
        "metadata-only maps must NOT bypass cost.table checks: {skel_bad:?}"
    );

    // Accept valid alias (`type RowMap = BTreeMap<i64, i64>`) + secondary `Vec<usize>` index map
    // with `#![forbid(...)]` only (omitting `#![deny(dead_code, unreachable_pub, unnameable_types)]`),
    // and verify `src/lib.rs` still seeds with `// fair-skeleton-stub` so re-seeding & `bodies` work.
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
         mod at;\nmod table;\n\
         pub use at::TiesAt;\npub use table::TiesTable;\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/table.rs"),
        "use std::collections::BTreeMap;\n\
         type RowMap = BTreeMap<i64, i64>;\n\
         pub struct TiesTable { rows: RowMap, unread: Vec<String> }\n\
         impl TiesTable { pub fn new() -> Self { todo!() } pub fn len(&self) -> i64 { todo!() } }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/at.rs"),
        "use std::collections::BTreeMap;\n\
         pub struct TiesAt { rows: Vec<i64>, nodes: BTreeMap<i64, Vec<usize>>, folds: BTreeMap<i64, i64> }\n\
         impl TiesAt { pub fn new() -> Self { todo!() } pub fn count_all(&self) -> i64 { todo!() } }\n",
    );
    let (skel_ok_refused, seeded_files) = accept_skeleton_and_collect_files(
        &in_use,
        &read,
        &["src/lib.rs", "src/table.rs", "src/at.rs"],
    );
    assert!(
        skel_ok_refused.is_empty(),
        "clean indexed skeleton (without #![deny(dead_code, ...)]) must be accepted: {skel_ok_refused:?}"
    );
    assert!(
        seeded_files["crates/alpha/src/lib.rs"].starts_with("// fair-skeleton-stub"),
        "src/lib.rs must keep // fair-skeleton-stub so skeleton re-seeding and bodies gating work"
    );
    assert!(
        seeded_files["crates/alpha/src/table.rs"].starts_with("// fair-skeleton-stub"),
        "stubbed submodule src/table.rs must carry // fair-skeleton-stub"
    );
}

#[test]
fn piece4c_cost_table_wrappers_bypasses_non_adopted_back_and_unreadable_lint_root() {
    let (opening, in_use, dir, tree) = piece4_cost_table_fixture();
    let read = folder(&dir, &opening);

    // Flat wrapper `struct Flat(Vec<i64>)`, `Box<[i64]>`, and `Vec<BTreeMap<i64, i64>>` must be refused;
    // valid wrapper `struct TableIndex { by_key: BTreeMap<i64, i64> }` must be accepted.
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
         #![deny(dead_code, unreachable_pub, unnameable_types)]\n\
         mod at;\nmod table;\n\
         pub use at::TiesAt;\npub use table::TiesTable;\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/table.rs"),
        "struct Flat(Vec<i64>);\n\
         pub struct TiesTable { rows: Flat }\n\
         impl TiesTable { pub fn new() -> Self { todo!() } pub fn len(&self) -> i64 { todo!() } }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/at.rs"),
        "pub struct TiesAt { rows: Box<[i64]> }\n\
         impl TiesAt { pub fn new() -> Self { todo!() } pub fn count_all(&self) -> i64 { todo!() } }\n",
    );
    let wrap_bad = refused_carry(
        &in_use,
        &read,
        "skeleton",
        &["src/lib.rs", "src/table.rs", "src/at.rs"],
    );
    assert!(
        wrap_bad
            .iter()
            .any(|m| m.contains("TiesTable") && m.contains("via cost.table")),
        "Flat(Vec<i64>) wrapper must not bypass cost.table check: {wrap_bad:?}"
    );
    assert!(
        wrap_bad
            .iter()
            .any(|m| m.contains("TiesAt") && m.contains("via cost.table")),
        "Box<[i64]> slice must not bypass cost.table check: {wrap_bad:?}"
    );

    // Valid wrapper struct with inner BTreeMap must pass!
    put(
        &dir,
        &format!("{tree}skeleton/src/table.rs"),
        "use std::collections::BTreeMap;\n\
         struct TableIndex { by_key: BTreeMap<i64, i64> }\n\
         pub struct TiesTable { index: TableIndex, unread: Vec<String> }\n\
         impl TiesTable { pub fn new() -> Self { todo!() } pub fn len(&self) -> i64 { todo!() } }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/src/at.rs"),
        "use std::collections::BTreeMap;\n\
         pub struct TiesAt { rows: Vec<i64>, nodes: BTreeMap<i64, Vec<usize>> }\n\
         impl TiesAt { pub fn new() -> Self { todo!() } pub fn count_all(&self) -> i64 { todo!() } }\n",
    );
    let wrap_ok = refused_carry(
        &in_use,
        &read,
        "skeleton",
        &["src/lib.rs", "src/table.rs", "src/at.rs"],
    );
    assert!(
        wrap_ok.is_empty(),
        "valid TableIndex wrapper struct must be accepted: {wrap_ok:?}"
    );

    // Unreadable non-UTF-8 src/lib.rs in skeleton tree must yield a refusal, not Err(LayerError).
    let bad_lib = path(&format!("{tree}skeleton/src/lib.rs"));
    let bad_utf8 = accept_refusals(
        &in_use,
        &read,
        "skeleton",
        Direction::Carry,
        vec![(bad_lib.clone(), vec![0xff, 0xfe])],
        &BTreeSet::from([bad_lib]),
    );
    assert!(
        !bad_utf8.is_empty(),
        "unreadable non-UTF-8 src/lib.rs must produce a refusal rather than Err"
    );
}

#[test]
fn piece4b_bodies_enforces_cost_table_and_crate_lints_even_on_non_stale_stub_lib_root() {
    let (opening, in_use, dir, _) = piece4_cost_table_fixture();
    let read = folder(&dir, &opening);
    put(
        &dir,
        "crates/alpha/src/lib.rs",
        "// fair-skeleton-stub\n\
         #![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n\
         #![deny(unreachable_pub, unnameable_types)]\n\
         mod at;\nmod table;\n\
         pub use at::TiesAt;\npub use table::TiesTable;\n",
    );
    put(
        &dir,
        "crates/alpha/src/table.rs",
        "use std::collections::{BTreeMap, BTreeSet};\n\
         pub struct TiesTable { entries: BTreeSet<i64>, row_lines: BTreeMap<i64, i64> }\n\
         impl TiesTable { pub fn len(&self) -> i64 { self.entries.len() as i64 } }\n",
    );
    put(
        &dir,
        "crates/alpha/src/at.rs",
        "use std::collections::BTreeMap;\n\
         pub struct TiesAt { rows: Vec<i64>, nodes: BTreeMap<i64, Vec<usize>> }\n\
         impl TiesAt { pub fn count_all(&self) -> i64 { self.rows.len() as i64 } }\n",
    );
    let bodies_refused = with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let owned: Vec<UnitKey> = ["src/table.rs"]
            .into_iter()
            .map(|s| s.parse().expect("unit"))
            .collect();
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        let changed_paths = BTreeSet::from([
            path("crates/alpha/src/lib.rs"),
            path("crates/alpha/src/table.rs"),
        ]);
        let changed = ChangedFiles::new(at.files(), &changed_paths);
        let mut rows = at.editing();
        let out = stage
            .accept(
                &facts,
                at.design(),
                at.files(),
                changed,
                &Submitted::default(),
                &mut rows,
            )
            .expect("accept");
        out.refused()
            .iter()
            .map(|w| fair_base::Plainly(w).to_string())
            .collect::<Vec<_>>()
    });
    assert!(
        bodies_refused
            .iter()
            .any(|m| m.contains("TiesTable") && m.contains("via cost.table")),
        "bodies must refuse unindexed BTreeSet TiesTable even with row_lines map: {bodies_refused:?}"
    );
    assert!(
        bodies_refused.iter().any(|m| m.contains("dead_code")),
        "bodies must refuse missing dead_code on src/lib.rs even if non-stale with stub marker: {bodies_refused:?}"
    );
    assert!(
        bodies_refused
            .iter()
            .any(|m| m.contains("src/lib.rs") && m.contains("fair-skeleton-stub")),
        "bodies must refuse lingering // fair-skeleton-stub on crate root even when non-stale: {bodies_refused:?}"
    );
}

#[test]
fn bodies_manifest_tile_checks_forbids_without_requiring_denies_on_untouched_stub_root() {
    let (opening, in_use, dir, _) = piece4_cost_table_fixture();
    let read = folder(&dir, &opening);
    put(
        &dir,
        "crates/alpha/src/lib.rs",
        "// fair-skeleton-stub\n\
         #![forbid(clippy::disallowed_methods, clippy::disallowed_types)]\n\
         mod at;\nmod table;\n\
         pub use at::TiesAt;\npub use table::TiesTable;\n",
    );
    put(
        &dir,
        "crates/alpha/src/table.rs",
        "use std::collections::BTreeMap;\n\
         pub struct TiesTable { rows: BTreeMap<i64, i64> }\n\
         impl TiesTable { pub fn len(&self) -> i64 { self.rows.len() as i64 } }\n",
    );
    put(
        &dir,
        "crates/alpha/src/at.rs",
        "use std::collections::BTreeMap;\n\
         pub struct TiesAt { rows: Vec<i64>, nodes: BTreeMap<i64, Vec<usize>> }\n\
         impl TiesAt { pub fn count_all(&self) -> i64 { self.rows.len() as i64 } }\n",
    );
    let manifest_tile_refused =
        with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
            let owned: Vec<UnitKey> = ["Cargo.toml", "src/table.rs"]
                .into_iter()
                .map(|s| s.parse().expect("unit"))
                .collect();
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let changed_paths = BTreeSet::from([path("crates/alpha/src/table.rs")]);
            let changed = ChangedFiles::new(at.files(), &changed_paths);
            let mut rows = at.editing();
            let out = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    &Submitted::default(),
                    &mut rows,
                )
                .expect("accept");
            out.refused()
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect::<Vec<_>>()
        });
    assert!(
        manifest_tile_refused
            .iter()
            .any(|m| m.contains("unsafe_code")),
        "Cargo.toml tile must still run forbid lint check on sibling stub src/lib.rs: {manifest_tile_refused:?}"
    );
    assert!(
        !manifest_tile_refused
            .iter()
            .any(|m| m.contains("dead_code") || m.contains("unreachable_pub")),
        "Cargo.toml tile must not be blocked on missing deny lints in an untouched sibling stub src/lib.rs: {manifest_tile_refused:?}"
    );
}

#[test]
fn track_c_cost_table_refuses_record_set_even_with_extra_map() {
    let (opening, in_use, dir, _) = piece4_cost_table_fixture();
    put(
        &dir,
        "crates/alpha/src/table.rs",
        "use std::collections::{BTreeMap, BTreeSet};\n\
         struct Row { key: i64, val: i64 }\n\
         pub struct TiesTable { rows: BTreeSet<Row>, extra: BTreeMap<i64, i64> }\n\
         impl TiesTable { pub fn len(&self) -> i64 { self.rows.len() as i64 } }\n",
    );
    let read2 = folder(&dir, &opening);
    let record_set_refused = with_stage(
        &in_use,
        read2.at().expect("reads"),
        "bodies",
        |stage, at| {
            let owned: Vec<UnitKey> = ["src/table.rs"]
                .into_iter()
                .map(|s| s.parse().expect("unit"))
                .collect();
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let changed_paths = BTreeSet::from([path("crates/alpha/src/table.rs")]);
            let changed = ChangedFiles::new(at.files(), &changed_paths);
            let mut rows = at.editing();
            let out = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    &Submitted::default(),
                    &mut rows,
                )
                .expect("accept");
            out.refused()
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect::<Vec<_>>()
        },
    );
    assert!(
        record_set_refused
            .iter()
            .any(|m| m.contains("TiesTable") && m.contains("unindexed record set")),
        "bodies must refuse BTreeSet<Row> on via cost.table struct even with extra BTreeMap: {record_set_refused:?}"
    );
}

fn skeleton_brief_for(in_use: &InUse, read: &Folder, stale: &[&str]) -> String {
    with_stage(in_use, read.at().expect("reads"), "skeleton", |stage, _| {
        let owned: Vec<UnitKey> = stale.iter().map(|s| s.parse().expect("unit")).collect();
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        fair_base::Plainly(&stage.brief(&facts).expect("brief")).to_string()
    })
}

fn accept_skeleton_and_collect_files(
    in_use: &InUse,
    read: &Folder,
    stale: &[&str],
) -> (Vec<String>, BTreeMap<String, String>) {
    with_stage(
        in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, at| {
            let owned: Vec<UnitKey> = stale.iter().map(|s| s.parse().expect("unit")).collect();
            let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
            facts.stale = &owned[..];
            let empty = BTreeSet::new();
            let changed = ChangedFiles::new(at.files(), &empty);
            let mut rows = at.editing();
            let out = stage
                .accept(
                    &facts,
                    at.design(),
                    at.files(),
                    changed,
                    &Submitted::default(),
                    &mut rows,
                )
                .expect("accept");
            let refused = out
                .refused()
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect();
            let written = out
                .files()
                .iter()
                .filter_map(|(p, bytes)| Some((p.to_string(), Whole::printed(bytes.as_ref()?).0)))
                .collect();
            (refused, written)
        },
    )
}

fn piece4_cost_table_fixture() -> (Opening, InUse, fair_os::Scratch, String) {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let design = "\
# fair 1.0
use std.cost
via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }
pub opaque record TiesTable { n: int, row_lines: map[int, int] }
  via cost.table
  pub op len(self) → int = self.n
pub opaque record TiesAt { n: int, folds: map[int, int] }
  via cost.table
  pub op count_all(self) → int = self.n
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[(
            "crates/alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )],
    );
    place(
        &dir,
        &opening,
        &[("TiesTable", "src/table.rs"), ("TiesAt", "src/at.rs")],
    );
    let read = folder(&dir, &opening);
    let tree = with_stage(&in_use, read.at().expect("reads"), "skeleton", |_, at| {
        part(at)
    });
    (opening, in_use, dir, tree)
}

#[test]
fn skeleton_brief_checklist_includes_pub_ops_and_prioritizes_placed_over_governing() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let mut laws = String::from("# fair 1.0\n");
    for i in 0..220 {
        use std::fmt::Write as _;
        let _ = writeln!(
            laws,
            "rule law_{i:03}_with_a_long_descriptive_name_exceeding_cap must then ∀ x ∈ FileAt · ∀ t ∈ TiesAt · x.tag = x.tag ∧ t.n = t.n"
        );
    }
    let types = "\
# fair 1.0
via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }
pub record FileAt { tag: int }
  pub op label(self) → int = self.tag
pub opaque record TiesAt { n: int }
  pub op fold(self, x: int) → int = self.n + x
";
    let dir = project(
        &opening,
        &[("a_laws.fair", &laws), ("z_types.fair", types)],
        &[(
            "crates/alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )],
    );
    place(
        &dir,
        &opening,
        &[("FileAt", "src/lib.rs"), ("TiesAt", "src/lib.rs")],
    );
    let read = folder(&dir, &opening);
    let brief = skeleton_brief_for(&in_use, &read, &["src/lib.rs"]);
    assert!(
        brief.contains("Declared public surface checklist"),
        "missing checklist header:\n{brief}"
    );
    assert!(
        brief.contains("[transparent: all fields pub]"),
        "transparent pub record must be marked with public fields:\n{brief}"
    );
    assert!(
        brief.contains("[opaque: all fields private]"),
        "opaque pub record must be marked with private fields:\n{brief}"
    );
    assert!(
        brief.contains("required pub op `FileAt::label`")
            && brief.contains("required pub op `TiesAt::fold`"),
        "missing required pub op checklist entries:\n{brief}"
    );
    assert!(
        brief.contains("pub op fold(self, x: int)"),
        "placed z_types.fair must not be truncated out by alphabetically earlier a_laws.fair:\n{brief}"
    );
}

#[test]
fn skeleton_accept_refuses_omitted_declared_pub_op_before_cargo_checks() {
    let (opening, in_use, dir, tree) = piece4_cost_table_fixture();
    let lib_src = concat!(
        "#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]\n",
        "#![deny(dead_code, unreachable_pub, unnameable_types)]\n",
        "mod at;\n",
        "mod table;\n",
        "pub use at::TiesAt;\n",
        "pub use table::TiesTable;\n",
    );
    let table_src = concat!(
        "use std::collections::BTreeMap;\n",
        "pub struct TiesTable { n: i64, row_lines: BTreeMap<i64, i64>, by_key: BTreeMap<i64, i64> }\n",
        "impl TiesTable {\n",
        "    pub fn new() -> Self { todo!() }\n",
        "    pub fn len(&self) -> i64 { todo!() }\n",
        "}\n",
    );
    let at_missing = concat!(
        "use std::collections::BTreeMap;\n",
        "pub struct TiesAt { n: i64, folds: BTreeMap<i64, i64>, by_node: BTreeMap<i64, i64> }\n",
        "impl TiesAt {\n",
        "    pub fn new() -> Self { todo!() }\n",
        "}\n",
    );
    put(&dir, &format!("{tree}skeleton/src/lib.rs"), lib_src);
    put(&dir, &format!("{tree}skeleton/src/table.rs"), table_src);
    put(&dir, &format!("{tree}skeleton/src/at.rs"), at_missing);

    let read = folder(&dir, &opening);
    let (refused, _) = accept_skeleton_and_collect_files(
        &in_use,
        &read,
        &["src/lib.rs", "src/table.rs", "src/at.rs"],
    );
    assert!(
        refused
            .iter()
            .any(|msg| msg.contains("missing declared `pub op` `TiesAt::count_all`")),
        "omitted pub op TiesAt::count_all must be refused by skeleton::accept: {refused:?}"
    );

    let at_complete = concat!(
        "use std::collections::BTreeMap;\n",
        "pub struct TiesAt { n: i64, folds: BTreeMap<i64, i64>, by_node: BTreeMap<i64, i64> }\n",
        "impl TiesAt {\n",
        "    pub fn new() -> Self { todo!() }\n",
        "    pub fn count_all(&self) -> i64 { todo!() }\n",
        "}\n",
    );
    put(&dir, &format!("{tree}skeleton/src/at.rs"), at_complete);
    let read = folder(&dir, &opening);
    let (refused, _) = accept_skeleton_and_collect_files(
        &in_use,
        &read,
        &["src/lib.rs", "src/table.rs", "src/at.rs"],
    );
    assert!(
        refused.is_empty(),
        "declaring all pub ops must pass skeleton::accept: {refused:?}"
    );
}

#[test]
fn cost_budget_guidance_surfaces_in_skeleton_and_bodies_briefs() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let design = "\
# fair 1.0
use std.cost
via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }
pub opaque record Store { entries: set[int] }
  via cost.table
  pub op merge_with(self, other: Store) → Store = self
    via cost.budget { all = true }
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[(
            "crates/alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )],
    );
    place(&dir, &opening, &[("Store", "src/store.rs")]);
    let read = folder(&dir, &opening);

    let skel_brief = skeleton_brief_for(&in_use, &read, &["src/store.rs"]);
    assert!(
        skel_brief.contains("Complexity-budgeted `via cost.budget` operation(s)")
            && skel_brief.contains("Store.merge_with"),
        "skeleton brief must surface budgeted child op:\n{skel_brief}"
    );

    let bodies_brief = with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let owned: Vec<UnitKey> = vec!["src/store.rs".parse().expect("unit")];
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        fair_base::Plainly(&stage.brief(&facts).expect("bodies brief")).to_string()
    });
    assert!(
        bodies_brief.contains("Complexity-budgeted `via cost.budget` operation(s)")
            && bodies_brief.contains("Store.merge_with")
            && bodies_brief.contains("`.values().any(...)`")
            && bodies_brief.contains("Precompute loop-invariant indexes"),
        "bodies brief must surface budgeted op and sub-quadratic indexing hints:\n{bodies_brief}"
    );
}

fn assert_skeleton_surface_stripped(skel: &str) {
    for forbidden in [
        "row_lines",
        "secret_rows",
        "hidden_secret",
        "helper_lookup",
        "private_compact",
        "InternalModel",
        "from_secret_rows",
        "# internal",
        "# public field",
    ] {
        assert!(!skel.contains(forbidden), "{forbidden} leaked:\n{skel}");
    }
    for required in [
        "[opaque: all fields private]",
        "[opaque: only pub fields = visible_label]",
        "pub opaque record Table { etc }",
        "pub opaque record Partial { pub visible_label: text, etc }",
        "record Config { max_items: int }",
        "record MachineBox { phase: Phase }",
        "enum Phase = idle | busy",
        "pub record PublicRow { id: int, tag: text }",
        "pub const MAGIC: int = 42",
        "via cost.table",
        "provides Named",
        "pub op lookup(self, cfg: Config, id: int) → int",
        "rule r_table_nonempty",
    ] {
        assert!(skel.contains(required), "missing {required}:\n{skel}");
    }
    assert_eq!(
        skel.matches("via cost.budget { all = true }").count(),
        1,
        "private op's via clause must not leak onto previous pub op:\n{skel}"
    );
}

#[test]
fn skeleton_brief_strips_opaque_model_fields_op_bodies_and_private_helpers_while_bodies_keeps_them()
{
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let design = "\
# fair 1.0
use std.cost
via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }
pub const MAGIC: int = 42
pub interface Named
  op label() → text
record InternalModel { raw_secret: int }
record Config { max_items: int }
enum Phase = idle | busy
record MachineBox { phase: Phase }
pub enum CycleEvent = go
fn helper_lookup(items: set[InternalModel], id: int) → int = id
pub record PublicRow { id: int, tag: text }
pub opaque record Table {
  # internal \"raw\" model { , }
  secret_rows: set[InternalModel],
  row_lines: map[int, int]
} where length(secret_rows) ≥ 0
  via cost.table
  provides Named
    op label = \"from_secret_rows\"
  pub op lookup(self, cfg: Config, id: int) → int = helper_lookup(self.secret_rows, id)
    via cost.budget { all = true }
  op private_compact(self) → bool = true
    via cost.budget { all = true }
pub opaque record Partial {
  # private \"hidden\" { , }
  hidden_secret: int,
  # public field comment
  pub visible_label: text
}
  pub op tag(self) → text = self.visible_label
machine cycle over MachineBox.phase on CycleEvent initial idle otherwise stay
  idle on go → busy
rule r_table_nonempty must then ∀ t ∈ Table · ∀ c ∈ Config · t.lookup(c, 0) ≥ 0
";
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[(
            "crates/alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )],
    );
    place_carried(
        &dir,
        &opening,
        &[
            ("MAGIC", "src/lib.rs", None),
            ("Named", "src/lib.rs", None),
            ("CycleEvent", "src/lib.rs", None),
            ("PublicRow", "src/lib.rs", None),
            ("Table", "src/lib.rs", None),
            ("Partial", "src/lib.rs", None),
            ("Table.lookup", "src/ops.rs", Some("Table::lookup")),
            ("Named.label", "src/ops.rs", Some("Named::label")),
            ("helper_lookup", "src/ops.rs", Some("helper_lookup")),
        ],
        "",
    );
    let read = folder(&dir, &opening);
    let skel = skeleton_brief_for(&in_use, &read, &["src/lib.rs"]);
    assert_skeleton_surface_stripped(&skel);

    let ops_skel = skeleton_brief_for(&in_use, &read, &["src/ops.rs"]);
    assert!(
        ops_skel.contains("pub op lookup(self, cfg: Config, id: int) → int")
            && ops_skel.contains("op label() → text")
            && !ops_skel.contains("helper_lookup")
            && !ops_skel.contains("secret_rows"),
        "tied standalone pub op and interface op must render surface and omit private fn:\n{ops_skel}"
    );

    let bodies = with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, _| {
        let owned: Vec<UnitKey> = vec!["src/lib.rs".parse().expect("unit")];
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        fair_base::Plainly(&stage.brief(&facts).expect("bodies brief")).to_string()
    });
    assert!(
        bodies.contains("row_lines") && bodies.contains("helper_lookup(self.secret_rows, id)"),
        "{bodies}"
    );
}

fn assert_stubbed_skeleton_audit_stage(
    stage: &dyn fair_layer::engine::StageAt,
    tree_lib: &RepoPath,
    tree_manifest: &RepoPath,
    src_lib: &RepoPath,
) {
    assert!(stage.audits().expect("audits"));
    assert_eq!(
        stage.layer().audit_policy(),
        Some(fair_layer::AuditPolicy::ONE_PASS)
    );
    assert!(stage.consolidator_path(tree_lib).expect("tree lib"));
    assert!(
        !stage
            .consolidator_path(tree_manifest)
            .expect("tree manifest")
    );
    assert!(!stage.consolidator_path(src_lib).expect("src lib"));

    let critic_text = fair_base::Plainly(&stage.critic_brief(1).expect("critic")).to_string();
    assert!(
        critic_text.contains("Read-only architectural skeleton audit (pass 1)")
            && critic_text.contains(tree_lib.as_str())
            && critic_text.contains("Architectural skeleton audit checklist")
            && !critic_text.contains("secret_rows"),
        "unexpected skeleton critic brief:\n{critic_text}"
    );

    let finding = fair_layer::CriticFinding {
        files: vec![tree_lib.clone()],
        text: fair_base::said!("Keep Store::entries private behind constructors"),
        suggested: fair_base::said!("Change `pub(crate) entries` to `entries`"),
    };
    let consol = stage
        .consolidator_brief(1, std::slice::from_ref(tree_lib), &[finding])
        .expect("consolidator brief");
    let consol_text = fair_base::Plainly(&consol).to_string();
    assert!(
        consol_text.contains("Finding-scoped skeleton consolidation (pass 1)")
            && consol_text.contains(tree_lib.as_str())
            && consol_text.contains("Keep Store::entries private behind constructors")
            && !consol_text.contains("secret_rows"),
        "unexpected skeleton consolidator brief:\n{consol_text}"
    );
}

#[test]
fn skeleton_audits_adopted_rust_crates_with_one_pass_policy_and_tree_paths() {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let adopted_design = "\
# fair 1.0
via deliver.code { path = \"../crates/alpha\", adopted = true, lang = rust }
pub opaque record Store { secret_rows: set[int] }
  pub op len(self) → int = 0
";
    let dir = project(
        &opening,
        &[("project.fair", adopted_design)],
        &[
            (
                "crates/alpha/Cargo.toml",
                "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/alpha/src/lib.rs",
                "// fair-skeleton-stub\npub struct Store;\n",
            ),
        ],
    );
    place(&dir, &opening, &[("Store", "src/lib.rs")]);
    let read = folder(&dir, &opening);
    let tree = part(&read.at().expect("reads"));
    put(
        &dir,
        &format!("{tree}skeleton/src/lib.rs"),
        "pub struct Store { pub(crate) entries: Vec<i64> }\nimpl Store { pub fn len(&self) -> i64 { todo!() } }\n",
    );
    put(
        &dir,
        &format!("{tree}skeleton/Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    let read = folder(&dir, &opening);
    let tree_lib: RepoPath = format!("{tree}skeleton/src/lib.rs").parse().expect("path");
    let tree_manifest: RepoPath = format!("{tree}skeleton/Cargo.toml").parse().expect("path");
    let src_lib: RepoPath = "crates/alpha/src/lib.rs".parse().expect("path");

    with_stage(
        &in_use,
        read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            assert_stubbed_skeleton_audit_stage(stage, &tree_lib, &tree_manifest, &src_lib);
        },
    );

    put(
        &dir,
        "crates/alpha/src/lib.rs",
        "pub struct Store { entries: Vec<i64> }\nimpl Store { pub fn len(&self) -> i64 { self.entries.len() as i64 } }\n",
    );
    let impl_read = folder(&dir, &opening);
    with_stage(
        &in_use,
        impl_read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            assert!(
                !stage
                    .audits()
                    .expect("implemented src skips skeleton audit")
            );
            assert!(
                !stage
                    .consolidator_path(&tree_lib)
                    .expect("implemented src not consolidator_path")
            );
        },
    );

    let plain_design = adopted_design.replace("adopted = true, ", "");
    let plain_dir = project(
        &opening,
        &[("project.fair", &plain_design)],
        &[("crates/alpha/Cargo.toml", MANIFEST)],
    );
    place(&plain_dir, &opening, &[("Store", "src/lib.rs")]);
    let plain_read = folder(&plain_dir, &opening);
    with_stage(
        &in_use,
        plain_read.at().expect("reads"),
        "skeleton",
        |stage, _| {
            assert!(!stage.audits().expect("unadopted audits"));
        },
    );
}

/// fair-facts' design as one revision of it stated it, with the two folders it imports reduced to the types it names.
const FACTS_DESIGN: [(&str, &str); 6] = [
    ("project.fair", "# fair 1.0\n"),
    ("facts/facts.fair", include_str!("facts_cascade/facts.fair")),
    ("facts/laws.fair", include_str!("facts_cascade/laws.fair")),
    ("facts/paths.fair", include_str!("facts_cascade/paths.fair")),
    (
        "foundation/form/form.fair",
        "# fair\npub opaque record Fault { why: text }\n",
    ),
    (
        "language/base/base.fair",
        "# fair\npub record CrateName { written: text, rust: text }\npub record RepoPath { steps: list[text] }\n",
    ),
];

/// Where fair-facts' crate stands.
const FACTS_CRATE: &str = "crates/facts/fair-facts";

/// The nodes that revision changed or added among those `src/lib.rs` reads, as the cascade's bodies brief named them.
const FACTS_EDITED: [&str; 14] = [
    "facts.Segment",
    "facts.Segment.of",
    "facts.Segment.display",
    "facts.DefPath",
    "facts.DefPath.of",
    "facts.def_path_from_str",
    "facts.def_path_display",
    "facts.item_ref_display",
    "facts.r_source_implies_in_source",
    "facts.r_in_source_implies_written",
    "facts.r_written_disjoint_from_generated",
    "facts.r_accepts_helper_matches_strong_followed",
    "facts.r_def_path_round_trips",
    "facts.r_lift_index_round_trips",
];

/// The changed nodes the cascade's bodies worker answered `unchanged`.
const FACTS_UNCHANGED: [&str; 10] = [
    "facts.Segment.of",
    "facts.Segment.display",
    "facts.DefPath.of",
    "facts.def_path_from_str",
    "facts.def_path_display",
    "facts.item_ref_display",
    "facts.r_source_implies_in_source",
    "facts.r_in_source_implies_written",
    "facts.r_written_disjoint_from_generated",
    "facts.r_accepts_helper_matches_strong_followed",
];

/// fair-facts' design with its crate's library `lib`, its test file `tests` and its tie rows `ties`, each row's node by its name and its crate as `KRATE`.
fn facts_project(opening: &Opening, lib: &str, tests: &str, ties: &str) -> fair_os::Scratch {
    let manifest = "[package]\nname = \"fair-facts\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let dir = project(
        opening,
        &FACTS_DESIGN,
        &[
            (&format!("{FACTS_CRATE}/Cargo.toml"), manifest),
            (&format!("{FACTS_CRATE}/src/lib.rs"), lib),
            (&format!("{FACTS_CRATE}/tests/facts_invariants.rs"), tests),
        ],
    );
    let read = folder(&dir, opening);
    let at = read.at().expect("reads");
    let krate = (at.design().deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .expect("the crate")
        .key;
    let mut table = "# fair-ties 2\n".to_owned();
    for line in ties.lines() {
        let (name, rest) = line.split_once('\t').expect("a row");
        let rest = rest.replace("KRATE", &krate.to_string());
        let _ = writeln!(table, "{}\t{rest}", node(&at, name));
    }
    put(&dir, "design/meta/ties.tsv", &table);
    dir
}

/// The `carries` and `tests` rows of `after` that `before` lacks, as the bodies worker states them.
fn stated_rows(before: &str, after: &str) -> Vec<StatedTie> {
    let had: BTreeSet<&str> = before.lines().collect();
    (after.lines())
        .filter(|line| !had.contains(line))
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            let cell = |text: &str| (!text.is_empty()).then(|| text.parse().expect("a cell"));
            let role = match cells[3] {
                "carries" => TieRole::code(CodeRole::CARRIES),
                "tests" => TieRole::code(CodeRole::TESTS),
                _ => return None,
            };
            Some(StatedTie {
                node: cells[0].parse().expect("a cell"),
                place: cell(cells[1].trim_start_matches("KRATE:")),
                item: cell(cells[2]),
                role,
                reason: cells.get(6).copied().and_then(cell),
            })
        })
        .collect()
}

/// What the bodies stage of fair-facts' crate refuses of the result of the cascade a revision of its design set off: its code as it stood before is the revision `before`, the cascade's rows with `lib` as its library and `tests` as its test file are handed as the worker's result, and the task carries the changed nodes, with the ones its worker answered `unchanged`.
fn facts_cascade_refusals(lib: &str, tests: &str) -> Vec<String> {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("the kinds read");
    let ties_before = include_str!("facts_cascade/ties-before.tsv");
    let ties_after = include_str!("facts_cascade/ties-after.tsv");
    let before = facts_project(
        &opening,
        include_str!("facts_cascade/before-lib.rs.txt"),
        include_str!("facts_cascade/before-facts_invariants.rs.txt"),
        ties_before,
    );
    let after = facts_project(&opening, lib, tests, ties_before);
    let read = folder(&before, &opening);
    let result = folder(&after, &opening);
    let result_at = result.at().expect("reads");
    with_stage(&in_use, read.at().expect("reads"), "bodies", |stage, at| {
        let owned: Vec<UnitKey> = ["src/lib.rs", "tests/facts_invariants.rs"]
            .map(|key| key.parse().expect("unit"))
            .into();
        let edited: Vec<fair_base::PartKey> = (FACTS_EDITED.iter())
            .map(|name| fair_base::PartKey::Section(node(at, name)))
            .collect();
        let unchanged: BTreeSet<NodeKey> =
            FACTS_UNCHANGED.iter().map(|name| node(at, name)).collect();
        let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
        facts.stale = &owned[..];
        facts.changed = &edited[..];
        facts.unchanged = &unchanged;
        let paths: BTreeSet<RepoPath> = ["src/lib.rs", "tests/facts_invariants.rs"]
            .map(|file| path(&format!("{FACTS_CRATE}/{file}")))
            .into();
        let changed = ChangedFiles::new(result_at.files(), &paths);
        let submitted = Submitted {
            summary: SentWords::default(),
            ties: StatedTies {
                add: stated_rows(ties_before, ties_after),
                remove: Vec::new(),
            },
            departures: Departures::default(),
        };
        let mut rows = result_at.editing();
        let wrote = stage
            .accept(
                &facts,
                result_at.design(),
                result_at.files(),
                changed,
                &submitted,
                &mut rows,
            )
            .expect("accept runs");
        (wrote.refused().iter())
            .map(|words| fair_base::Plainly(words).to_string())
            .collect()
    })
}

/// A revision of fair-facts' design changed fourteen nodes of code that already met them, and its cascade's workers handed back code that also made `FORMAT_VERSION` private, added `ParamPath::new` and derived `Clone`, `Debug`, `PartialEq` and `Eq` on the index's records, none of whose nodes the revision touched. Accept refuses each of those, naming the item, its node and the change, and refuses nothing of the items that carry a changed node.
#[test]
fn a_cascade_result_that_changes_the_surface_of_nodes_its_edit_left_is_refused_naming_each() {
    let refused = facts_cascade_refusals(FACTS_LIB_AFTER, FACTS_TESTS_AFTER);
    let names = |item: &str, node: &str, change: &str| {
        refused
            .iter()
            .any(|words| words.contains(item) && words.contains(node) && words.contains(change))
    };
    assert!(
        names("`FORMAT_VERSION`", "facts.format_version", "private"),
        "{refused:#?}"
    );
    assert!(
        names("`ParamPath::new`", "facts.ParamPath", "adds"),
        "{refused:#?}"
    );
    assert!(
        names("`CallFact`", "facts.CallFact", "`Clone`"),
        "{refused:#?}"
    );
    assert!(
        !refused
            .iter()
            .any(|words| words.contains("TryFrom<String>")),
        "{refused:#?}"
    );
}

/// The cascade's library, which its workers rewrote.
const FACTS_LIB_AFTER: &str = include_str!("facts_cascade/after-lib.rs.txt");

/// The cascade's test file, which its workers rewrote.
const FACTS_TESTS_AFTER: &str = include_str!("facts_cascade/after-facts_invariants.rs.txt");

/// The cascade's result that also exports `HEADER_MAGIC`, which carries the non-`pub` node `facts.header_magic` the revision did not change: the surface check judges the item, since the result changes what callers see of it, and refuses its leak and its new export.
#[test]
fn a_cascade_result_that_exports_an_item_of_an_unchanged_private_node_is_refused_as_a_leak() {
    let lib = FACTS_LIB_AFTER.replacen(
        "\nconst HEADER_MAGIC: &[u8; 8]",
        "\npub const HEADER_MAGIC: &[u8; 8]",
        1,
    );
    assert_ne!(lib, FACTS_LIB_AFTER);
    let refused = facts_cascade_refusals(&lib, FACTS_TESTS_AFTER);
    assert!(
        refused
            .iter()
            .any(|words| words.contains("exports `pub` item `HEADER_MAGIC`")),
        "{refused:#?}"
    );
    assert!(
        refused.iter().any(|words| {
            words.contains("`HEADER_MAGIC`")
                && words.contains("facts.header_magic")
                && words.contains("makes it public")
        }),
        "{refused:#?}"
    );
}

/// The cascade's result with one more edit, to the test of `facts.lift_index_read`, a node the revision did not change, which the cascade left as it was: accept refuses it, naming the test, its node and the change.
#[test]
fn a_cascade_result_that_edits_a_test_of_a_node_its_edit_left_is_refused() {
    let lib = FACTS_LIB_AFTER.replacen(
        "assert!(decoded.compiles.is_empty());",
        "assert_eq!(decoded.compiles.len(), 0);",
        1,
    );
    assert_ne!(lib, FACTS_LIB_AFTER);
    let refused = facts_cascade_refusals(&lib, FACTS_TESTS_AFTER);
    assert!(
        refused.iter().any(|words| {
            words.contains("lift_index_requires_exact_format_version_header")
                && words.contains("facts.lift_index_read")
                && words.contains("changes it")
        }),
        "{refused:#?}"
    );
}

/// The folders of the repository's own design that the fair-ties design reads, as the fair-ties carry read them.
const TIES_DESIGN: &[&str] = &[
    "language/ties",
    "language/base",
    "language/code",
    "facts",
    "foundation/form",
];

/// Where the fair-ties skeleton placed each node, as its first skeleton brief listed them.
const TIES_PLACED: &[(&str, &[&str])] = &[
    ("src/at.rs", &["TiesAt"]),
    ("src/codes.rs", &["TiesCode"]),
    ("src/declared.rs", &["CodeDeliverable", "TiedParts"]),
    (
        "src/follow.rs",
        &[
            "Unresolved",
            "Fallen",
            "CodeFacts",
            "ResolvedRow",
            "Moves",
            "CommitSpan",
        ],
    ),
    (
        "src/ties/code.rs",
        &["FileAt", "CodeAt", "Link", "Stamp", "LinkFault"],
    ),
    (
        "src/ties/editing.rs",
        &["heading_follow_rule", "TiesEditing"],
    ),
    (
        "src/ties/merge.rs",
        &["MergeSide", "MarkedTable", "TiesMeeting", "TiesMerged"],
    ),
    (
        "src/ties/role.rs",
        &[
            "tied_roles",
            "CodeRole",
            "TieRole",
            "Recorder",
            "TestReason",
            "Place",
        ],
    ),
    (
        "src/ties.rs",
        &["UnreadNames", "TestTieCounts", "Tie", "TieRows"],
    ),
    ("src/ties/table.rs", &["TiesTable", "TiesEdit"]),
];

/// The design files in `folders` of the copy of the repository's own design that the fair-ties carry read, each by its path in the design folder.
fn ties_design(folders: &[&str]) -> Vec<(String, String)> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ties-skeleton/design");
    let mut files = Vec::new();
    for folder in folders {
        let listed = fair_os::Disk::list(&top.join(folder)).expect("the folder lists");
        for entry in listed.expect("the folder") {
            let path = entry.path();
            let name = entry.name().display().to_string();
            let Some(name) = name.strip_suffix(".fair.txt") else {
                continue;
            };
            let read = fair_os::Disk::read::<Whole>(path).expect("the file reads");
            let Whole(text) = read.present().expect("reads").expect("the file");
            files.push((format!("{folder}/{name}.fair"), text));
        }
    }
    files
}

/// The key of the fair-ties crate in `at`.
fn ties_key(at: &ProjectAt<'_>) -> NodeKey {
    (at.design().deliverables().iter())
        .find(|one| one.folder.to_string() == "language/ties")
        .expect("the crate")
        .key
}

/// The project of the fair-ties design with its nodes placed as [`TIES_PLACED`] holds, its crate's manifest, and the copies `copies` in the crate's skeleton tree.
fn ties_skeleton_project(opening: &Opening, copies: &[(&str, &str)]) -> fair_os::Scratch {
    let design = ties_design(TIES_DESIGN);
    let design: Vec<(&str, &str)> = (design.iter())
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let manifest = "[package]\nname = \"fair-ties\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let dir = project(
        opening,
        &design,
        &[("crates/code/fair-ties/Cargo.toml", manifest)],
    );
    let read = folder(&dir, opening);
    let at = read.at().expect("reads");
    let krate = ties_key(&at);
    let mut rows = "# fair-ties 1\n".to_owned();
    for (file, names) in TIES_PLACED {
        for name in *names {
            let key = node(&at, &format!("language.ties.{name}"));
            let _ = writeln!(rows, "{key}\t{krate}:{file}\t\tplaces\tworker\t\t");
        }
    }
    put(&dir, "design/meta/ties.tsv", &rows);
    for (file, text) in copies {
        put(&dir, &format!(".fair/layers/{krate}/skeleton/{file}"), text);
    }
    dir
}

/// What the fair-ties skeleton refuses of a carry of the stale units `stale` that states no row, and the carry's brief.
fn ties_skeleton_carry(in_use: &InUse, read: &Folder, stale: &[&str]) -> (Vec<String>, String) {
    let at = read.at().expect("reads");
    let tree: fair_base::RepoDir = format!(".fair/layers/{}/skeleton/", ties_key(&at))
        .parse()
        .expect("a folder");
    let revision = in_use.read(at);
    let layer = (in_use.layers())
        .find(|one| one.name().name().as_str() == "skeleton")
        .expect("the skeleton");
    let skeleton = (revision.of_layer(layer))
        .find(|one| one.tie_folder() == Some(&tree))
        .expect("the crate's stage");
    let at = revision.at();
    let owned: Vec<UnitKey> = stale.iter().map(|key| key.parse().expect("unit")).collect();
    let mut facts = TaskFacts::made((&owned[..], Direction::Carry));
    facts.stale = &owned[..];
    let brief = fair_base::Plainly(&skeleton.brief(&facts).expect("brief")).to_string();
    let empty = BTreeSet::new();
    let changed = ChangedFiles::new(at.files(), &empty);
    let mut rows = at.editing();
    let wrote = skeleton
        .accept(
            &facts,
            at.design(),
            at.files(),
            changed,
            &Submitted::default(),
            &mut rows,
        )
        .expect("accept runs");
    let refused = (wrote.refused().iter())
        .map(|words| fair_base::Plainly(words).to_string())
        .collect();
    (refused, brief)
}

/// The copies of `src/ties/code.rs` and `src/ties/role.rs` a fresh carry of fair-ties accepted, less the `mod statements;` verification declares after, whose bodies then could not read `Link`'s shape from `src/ties.rs` and `src/ties/table.rs`.
const TIES_CODE: &str = include_str!("ties-skeleton/code.rs.txt");
const TIES_ROLE: &str = include_str!("ties-skeleton/role.rs.txt");

#[test]
fn the_skeleton_refuses_a_field_and_shape_type_private_to_their_module_that_the_design_reads_from_another()
 {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let stale = ["src/ties/code.rs", "src/ties/role.rs"];
    let dir = ties_skeleton_project(
        &opening,
        &[
            ("src/ties/code.rs", TIES_CODE),
            ("src/ties/role.rs", TIES_ROLE),
        ],
    );
    let (refused, brief) = ties_skeleton_carry(&in_use, &folder(&dir, &opening), &stale);
    let link = (brief.lines())
        .find(|line| line.starts_with("- `pub opaque record Link"))
        .expect("the checklist names `Link`");
    assert!(
        link.contains("the design reads `inner` (from ")
            && link.contains("`src/ties/table.rs`")
            && link.contains(
                "so each of those fields, or a `fn` of its name reading it, is `pub(crate)`"
            ),
        "{link}"
    );
    let kept = |what: &str| {
        (refused.iter()).any(|words| {
            words.contains(&format!("declares {what} where")) && words.contains("cannot")
        })
    };
    assert!(
        kept("`LinkShape`")
            && kept("the field `inner` of `Link`")
            && kept("`RoleKind`")
            && kept("the field `inner` of `TieRole`"),
        "{refused:#?}"
    );
    assert!(
        (refused.iter()).all(|words| words.contains("declare") && words.contains("`pub(crate)`")),
        "{refused:#?}"
    );

    let seen = |text: &str, private: &[(&str, &str)]| {
        (private.iter()).fold(text.to_owned(), |text, (from, to)| {
            assert!(text.contains(from), "{from}");
            text.replace(from, to)
        })
    };
    let code = seen(
        TIES_CODE,
        &[
            ("enum LinkShape {", "pub(crate) enum LinkShape {"),
            (
                "pub struct Link(LinkShape);",
                "pub struct Link(pub(crate) LinkShape);",
            ),
            ("    node: ShortHash,", "    pub(crate) node: ShortHash,"),
            ("    item: ShortHash,", "    pub(crate) item: ShortHash,"),
            (
                "pub struct LinkFault(LinkFaultKind);",
                "pub struct LinkFault(pub(crate) LinkFaultKind);",
            ),
        ],
    );
    let role = seen(
        TIES_ROLE,
        &[
            ("\nenum RoleKind {", "\npub(crate) enum RoleKind {"),
            (
                "pub struct TieRole(RoleKind);",
                "pub struct TieRole(pub(crate) RoleKind);",
            ),
        ],
    );
    let dir = ties_skeleton_project(
        &opening,
        &[("src/ties/code.rs", &code), ("src/ties/role.rs", &role)],
    );
    let (refused, _) = ties_skeleton_carry(&in_use, &folder(&dir, &opening), &stale);
    assert!(refused.is_empty(), "{refused:#?}");
}

/// What the skeleton refuses of a carry of every module of the crate at the top of a project of `design`, its nodes placed and carried as `rows` hold, with the copies `copies` in its skeleton tree, and the lines `more` beside those rows.
fn refused_skeleton_of(
    design: &str,
    rows: &[(&str, &str, Option<&str>)],
    more: &dyn Fn(&ProjectAt<'_>) -> String,
    copies: &[(&str, &str)],
) -> Vec<String> {
    let opening = opening();
    let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds");
    let dir = project(
        &opening,
        &[("project.fair", design)],
        &[("Cargo.toml", MANIFEST)],
    );
    let more = more(&folder(&dir, &opening).at().expect("reads"));
    place_carried(&dir, &opening, rows, &more);
    let tree = part(&folder(&dir, &opening).at().expect("reads"));
    for (file, text) in copies {
        put(&dir, &format!("{tree}skeleton/{file}"), text);
    }
    let stale: Vec<&str> = copies.iter().map(|(file, _)| *file).collect();
    refused_carry(&in_use, &folder(&dir, &opening), "skeleton", &stale)
}

/// A token read across the crate: its record placed in `src/outer/token.rs`, and the fn reading its field in `src/other/reader.rs`, a cousin.
const COUSIN_DESIGN: &str = "# fair 1.0
via deliver.code { path = \"..\" }
pub opaque record Token { id: int }
pub fn read_id(t: Token) → int = t.id
pub fn outer_marker(n: int) → int = n
pub fn other_marker(n: int) → int = n
";

/// The copies of [`COUSIN_DESIGN`]'s modules, `Token`'s field declared as `field`, beside a private `Token` of `src/outer.rs` that carries no node.
fn cousin_copies(field: &str) -> Vec<(&'static str, String)> {
    vec![
        ("src/lib.rs", "pub mod other;\npub mod outer;\n".to_owned()),
        (
            "src/outer.rs",
            "pub mod token;\nstruct Token;\npub fn outer_marker(n: i64) -> i64 {\n    let _ = n;\n    todo!()\n}\n".to_owned(),
        ),
        (
            "src/outer/token.rs",
            format!(
                "pub struct Token {{\n    {field},\n}}\nimpl Token {{\n    pub fn new(id: i64) -> Self {{\n        let _ = id;\n        todo!()\n    }}\n    pub fn is_zero(&self) -> bool {{\n        todo!()\n    }}\n}}\n"
            ),
        ),
        (
            "src/other.rs",
            "pub mod reader;\npub fn other_marker(n: i64) -> i64 {\n    let _ = n;\n    todo!()\n}\n".to_owned(),
        ),
        (
            "src/other/reader.rs",
            "use crate::outer::token::Token;\npub fn read_id(t: Token) -> i64 {\n    let _ = t;\n    todo!()\n}\n".to_owned(),
        ),
    ]
}

#[test]
fn the_skeleton_refuses_a_restricted_field_that_does_not_reach_the_cousin_module_reading_it() {
    let rows = [
        ("Token", "src/outer/token.rs", Some("Token")),
        ("read_id", "src/other/reader.rs", Some("read_id")),
        ("outer_marker", "src/outer.rs", Some("outer_marker")),
        ("other_marker", "src/other.rs", Some("other_marker")),
    ];
    let refused_with = |field: &str| {
        let copies = cousin_copies(field);
        let copies: Vec<(&str, &str)> = (copies.iter())
            .map(|(file, text)| (*file, text.as_str()))
            .collect();
        refused_skeleton_of(COUSIN_DESIGN, &rows, &|_| String::new(), &copies)
    };
    let refused = refused_with("pub(super) id: i64");
    assert!(
        (refused.iter()).any(|words| words.contains("the field `id` of `Token`")
            && words.contains("`src/other/reader.rs`")
            && words.contains("`pub(crate)`")),
        "{refused:#?}"
    );
    let refused = refused_with("pub(crate) id: i64");
    assert!(refused.is_empty(), "{refused:#?}");
}

/// A lamp whose machine, carried by a step fn beside its switch, reads the lamp's fields.
const MACHINE_DESIGN: &str = "# fair 1.0
via deliver.code { path = \"..\" }
pub enum Mode = off | lit
pub opaque record Lamp { mode: Mode, locked: bool }
pub enum Switch = press | reset
machine lamp_cycle over Lamp.mode on Switch initial off otherwise stay
  off on press
    | locked → stay
    | else → lit
  lit on reset → off
";

#[test]
fn the_skeleton_refuses_a_private_field_a_machine_reads_from_another_module() {
    let rows = [
        ("Mode", "src/lamp.rs", Some("Mode")),
        ("Lamp", "src/lamp.rs", Some("Lamp")),
        ("Switch", "src/switch.rs", Some("Switch")),
    ];
    let machine = |at: &ProjectAt<'_>| {
        let krate = (at.design().deliverables().iter())
            .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
            .expect("the crate")
            .key;
        let key = node(at, "lamp_cycle");
        format!(
            "{key}\t{krate}:src/switch.rs\t\tplaces\tworker\t\t\n{key}\t{krate}:src/switch.rs\tstep\tcarries\tworker\t\t\n"
        )
    };
    let refused_with = |fields: &str| {
        let lamp = format!(
            "#[derive(Clone, Copy)]\npub enum Mode {{\n    Off,\n    Lit,\n}}\npub struct Lamp {{\n{fields}}}\nimpl Lamp {{\n    pub fn new() -> Self {{\n        todo!()\n    }}\n    pub fn is_lit(&self) -> bool {{\n        todo!()\n    }}\n}}\n"
        );
        refused_skeleton_of(
            MACHINE_DESIGN,
            &rows,
            &machine,
            &[
                ("src/lib.rs", "pub mod lamp;\npub mod switch;\n"),
                ("src/lamp.rs", &lamp),
                (
                    "src/switch.rs",
                    "use crate::lamp::Lamp;\npub enum Switch {\n    Press,\n    Reset,\n}\npub fn step(lamp: &mut Lamp, switch: Switch) {\n    let _ = (lamp, switch);\n    todo!()\n}\n",
                ),
            ],
        )
    };
    let refused = refused_with("    mode: Mode,\n    locked: bool,\n");
    for field in ["mode", "locked"] {
        assert!(
            (refused.iter()).any(
                |words| words.contains(&format!("the field `{field}` of `Lamp`"))
                    && words.contains("`src/switch.rs`")
            ),
            "{field}: {refused:#?}"
        );
    }
    let refused = refused_with("    pub(crate) mode: Mode,\n    pub(crate) locked: bool,\n");
    assert!(refused.is_empty(), "{refused:#?}");
}

/// Two records whose fields a fn of another module reads, each kept private behind an accessor: `Token`'s in a module under its own, and `Count`'s in an impl of one instance of it.
const ACCESSOR_DESIGN: &str = "# fair 1.0
via deliver.code { path = \"..\" }
pub opaque record Token { id: int }
pub opaque record Count { n: int }
pub fn read_id(t: Token) → int = t.id
pub fn read_n(c: Count) → int = c.n
pub fn token_view(t: Token) → int = 0
";

#[test]
fn an_accessor_in_another_file_or_an_impl_of_a_generic_instance_meets_a_field_read() {
    let rows = [
        ("Token", "src/token.rs", Some("Token")),
        ("Count", "src/token.rs", Some("Count")),
        ("token_view", "src/token/view.rs", Some("token_view")),
        ("read_id", "src/reader.rs", Some("read_id")),
        ("read_n", "src/reader.rs", Some("read_n")),
    ];
    let refused = refused_skeleton_of(
        ACCESSOR_DESIGN,
        &rows,
        &|_| String::new(),
        &[
            ("src/lib.rs", "pub mod reader;\npub mod token;\n"),
            (
                "src/token.rs",
                "pub mod view;\npub struct Token {\n    id: i64,\n}\nimpl Token {\n    pub fn new(id: i64) -> Self {\n        let _ = id;\n        todo!()\n    }\n    pub fn is_zero(&self) -> bool {\n        todo!()\n    }\n}\npub struct Count<T> {\n    n: T,\n}\nimpl<T> Count<T> {\n    pub fn new(n: T) -> Self {\n        let _ = n;\n        todo!()\n    }\n}\nimpl Count<i64> {\n    pub(crate) fn n(&self) -> i64 {\n        todo!()\n    }\n}\n",
            ),
            (
                "src/token/view.rs",
                "use super::Token;\nimpl Token {\n    pub(crate) fn id(&self) -> i64 {\n        todo!()\n    }\n}\npub fn token_view(t: Token) -> i64 {\n    let _ = t;\n    todo!()\n}\n",
            ),
            (
                "src/reader.rs",
                "use crate::token::{Count, Token};\npub fn read_id(t: Token) -> i64 {\n    let _ = t;\n    todo!()\n}\npub fn read_n(c: Count<i64>) -> i64 {\n    let _ = c;\n    todo!()\n}\n",
            ),
        ],
    );
    assert!(refused.is_empty(), "{refused:#?}");
}
