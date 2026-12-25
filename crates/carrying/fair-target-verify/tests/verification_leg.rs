//! Integration tests for the unified bidirectional verification leg (`deliver.verify`).

#![allow(clippy::unwrap_used, reason = "integration tests assert loudly")]

use std::sync::Arc;

use fair_base::{Files, MemoryFiles, RepoDir, RepoPath};
use fair_code::CodeFiles;
use fair_target_verify::{
    check_boundaries, check_consumer_surface, check_prod_hygiene, consumer_workspaces,
    parse_boundaries,
};

#[test]
fn check_boundaries_catches_forbidden_calls_and_ignores_comments_and_tests() {
    let files = MemoryFiles::from_texts([
        (
            "crates/allowed/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"allowed\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/allowed/src/lib.rs".parse::<RepoPath>().unwrap(),
            "pub fn ok() { let _ = TiedParts::new(); }\n",
        ),
        (
            "crates/bad/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"bad\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/bad/src/clean.rs".parse::<RepoPath>().unwrap(),
            "// TiedParts::new() in comment\n\
             pub fn s() -> &'static str { \"TiedParts::new()\" }\n\
             #[test]\n\
             fn test_only() { let _ = TiedParts::new(); }\n",
        ),
        (
            "crates/bad/src/violator.rs".parse::<RepoPath>().unwrap(),
            "pub fn sneaky() { let _ = fair_ties::TiedParts::new(); }\n",
        ),
    ]);
    let files_arc: Arc<dyn Files + Send + Sync> = Arc::new(files);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::clone(&files_arc));
    let rules = parse_boundaries(
        "# fair-boundaries 1\n\
         tied_parts_new\tlanguage.ties\tTiedParts::new\tcrates/allowed/src/\tOnly allowed crate constructs TiedParts\n",
    )
    .unwrap();
    let verdicts = check_boundaries(&*files_arc, &reading, &rules).unwrap();
    assert_eq!(verdicts.len(), 1, "{verdicts:?}");
    assert!(
        verdicts[0]
            .to_string()
            .contains("crates/bad/src/violator.rs")
    );
}

#[test]
fn check_boundaries_enforces_dep_layering_rules() {
    let files = MemoryFiles::from_texts([
        (
            "crates/allowed/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"allowed\"\nversion = \"0.1.0\"\n[dependencies]\nrustix = \"1\"\n",
        ),
        (
            "crates/allowed/src/lib.rs".parse::<RepoPath>().unwrap(),
            "pub fn ok() {}\n",
        ),
        (
            "crates/bad/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"bad\"\nversion = \"0.1.0\"\n[dependencies]\nrustix = \"1\"\n",
        ),
        (
            "crates/bad/src/lib.rs".parse::<RepoPath>().unwrap(),
            "pub fn bad() {}\n",
        ),
    ]);
    let files_arc: Arc<dyn Files + Send + Sync> = Arc::new(files);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::clone(&files_arc));
    let rules = parse_boundaries(
        "# fair-boundaries 1\n\
         dep_rustix\tfoundation.os\tdep:rustix\tcrates/allowed/\tOnly allowed crate names rustix\n",
    )
    .unwrap();
    let verdicts = check_boundaries(&*files_arc, &reading, &rules).unwrap();
    assert_eq!(verdicts.len(), 1, "{verdicts:?}");
    assert!(verdicts[0].to_string().contains("package `bad`"));
}

#[test]
fn check_prod_hygiene_flags_unsafe_allow_and_unguarded_panics_but_skips_tests_and_expect() {
    let files = MemoryFiles::from_texts([
        (
            "crates/pkg/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/pkg/src/lib.rs".parse::<RepoPath>().unwrap(),
            "#[allow(dead_code)]\n\
             pub fn sneaky() -> usize {\n\
                 let x = Some(1usize).unwrap();\n\
                 unsafe { x }\n\
             }\n\
             #[expect(clippy::expect_used, reason = \"infallible constant\")]\n\
             pub fn guarded() -> usize {\n\
                 Some(2usize).expect(\"always some\")\n\
             }\n\
             #[cfg(test)]\n\
             mod tests {\n\
                 #[allow(dead_code)]\n\
                 #[test]\n\
                 fn ok_in_tests() { let _ = Some(1).unwrap(); panic!(\"test\"); }\n\
             }\n",
        ),
    ]);
    let files_arc: Arc<dyn Files + Send + Sync> = Arc::new(files);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::clone(&files_arc));
    let dir = RepoDir::named("crates/pkg").unwrap();
    let verdicts = check_prod_hygiene(&reading, &[dir]).unwrap();
    assert_eq!(
        verdicts.len(),
        3,
        "expected allow + unwrap + unsafe: {verdicts:?}"
    );
    let joined: Vec<String> = verdicts.iter().map(ToString::to_string).collect();
    assert!(joined.iter().any(|v| v.contains("`allow`")), "{joined:?}");
    assert!(joined.iter().any(|v| v.contains("`panic`")), "{joined:?}");
    assert!(joined.iter().any(|v| v.contains("`unsafe`")), "{joined:?}");
}

#[test]
fn check_prod_hygiene_flags_silent_call_drops_but_allows_writes_joins_try_and_expect() {
    let files = MemoryFiles::from_texts([
        (
            "crates/pkg/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/pkg/src/lib.rs".parse::<RepoPath>().unwrap(),
            "use std::fmt::Write as _;\n\
             pub fn fallible() -> Result<(), ()> { Ok(()) }\n\
             pub fn guard() -> () { () }\n\
             pub fn bad_drop() {\n\
                 let _ = fallible();\n\
                 let _evaded = fallible().is_ok();\n\
             }\n\
             pub fn allowed_drops(handle: std::thread::JoinHandle<()>) -> Result<String, ()> {\n\
                 let mut s = String::new();\n\
                 let _guard = guard();\n\
                 let _ = writeln!(s, \"ok\");\n\
                 let _ = handle.join();\n\
                 let _ = fallible()?;\n\
                 #[expect(clippy::let_underscore_must_use, reason = \"intentional test\")]\n\
                 let _ = fallible();\n\
                 Ok(s)\n\
             }\n",
        ),
    ]);
    let files_arc: Arc<dyn Files + Send + Sync> = Arc::new(files);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::clone(&files_arc));
    let dir = RepoDir::named("crates/pkg").unwrap();
    let verdicts = check_prod_hygiene(&reading, &[dir]).unwrap();
    assert_eq!(
        verdicts.len(),
        2,
        "expected bad_drop + evaded is_ok drop: {verdicts:?}"
    );
    assert!(verdicts[0].to_string().contains("`silent_drop`"));
    assert!(verdicts[0].to_string().contains("let _ = fallible()"));
    assert!(verdicts[1].to_string().contains("`silent_drop`"));
    assert!(
        verdicts[1]
            .to_string()
            .contains("let _evaded = fallible().is_ok()")
    );
}

#[test]
fn check_consumer_surface_catches_missing_export_and_discovers_consumer_workspaces() {
    let files = MemoryFiles::from_texts([
        (
            "crates/ws_target/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[workspace]\nmembers = [\"target-lib\"]\n",
        ),
        (
            "crates/ws_target/target-lib/Cargo.toml"
                .parse::<RepoPath>()
                .unwrap(),
            "[package]\nname = \"target-lib\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/ws_target/target-lib/src/lib.rs"
                .parse::<RepoPath>()
                .unwrap(),
            "pub struct Exported;\n",
        ),
        (
            "crates/ws_consumer/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[workspace]\nmembers = [\"consumer-app\"]\n",
        ),
        (
            "crates/ws_consumer/consumer-app/Cargo.toml"
                .parse::<RepoPath>()
                .unwrap(),
            "[package]\nname = \"consumer-app\"\nversion = \"0.1.0\"\n\
             [dependencies]\ntarget-lib = { path = \"../../ws_target/target-lib\" }\n",
        ),
        (
            "crates/ws_consumer/consumer-app/src/lib.rs"
                .parse::<RepoPath>()
                .unwrap(),
            "use target_lib::{Exported, Dropped};\n\
             pub fn use_both() -> (Exported, Dropped) { todo!() }\n",
        ),
    ]);
    let files_arc: Arc<dyn Files + Send + Sync> = Arc::new(files);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::clone(&files_arc));
    let target_dir = RepoDir::named("crates/ws_target/target-lib").unwrap();

    let workspaces =
        consumer_workspaces(&*files_arc, &reading, std::slice::from_ref(&target_dir)).unwrap();
    assert_eq!(
        workspaces,
        vec![RepoDir::named("crates/ws_consumer").unwrap()]
    );

    let verdicts = check_consumer_surface(&*files_arc, &reading, &[target_dir]).unwrap();
    assert_eq!(verdicts.len(), 1, "{verdicts:?}");
    assert!(verdicts[0].to_string().contains("target_lib::Dropped"));
    assert!(verdicts[0].to_string().contains("consumer_app"));
}

#[test]
fn check_consumer_surface_counts_a_macro_export_macro_and_not_a_plain_one() {
    let files = MemoryFiles::from_texts([
        (
            "crates/target-lib/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"target-lib\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/target-lib/src/lib.rs".parse::<RepoPath>().unwrap(),
            "mod spelling;\n\
             #[macro_export]\n\
             macro_rules! fixed { ($v:expr) => { $v }; }\n\
             macro_rules! hidden { () => {}; }\n",
        ),
        (
            "crates/target-lib/src/spelling.rs"
                .parse::<RepoPath>()
                .unwrap(),
            "#[macro_export]\nmacro_rules! spelt { () => {}; }\n",
        ),
        (
            "crates/consumer-app/Cargo.toml"
                .parse::<RepoPath>()
                .unwrap(),
            "[package]\nname = \"consumer-app\"\nversion = \"0.1.0\"\n\
             [dependencies]\ntarget-lib = { path = \"../target-lib\" }\n",
        ),
        (
            "crates/consumer-app/src/lib.rs"
                .parse::<RepoPath>()
                .unwrap(),
            "pub fn use_macros() -> u8 {\n\
                 target_lib::spelt!();\n\
                 target_lib::hidden!();\n\
                 target_lib::fixed!(1)\n\
             }\n",
        ),
    ]);
    let files_arc: Arc<dyn Files + Send + Sync> = Arc::new(files);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::clone(&files_arc));
    let target_dir = RepoDir::named("crates/target-lib").unwrap();

    let verdicts = check_consumer_surface(&*files_arc, &reading, &[target_dir]).unwrap();
    let shown: Vec<String> = verdicts.iter().map(ToString::to_string).collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains("`target_lib::hidden`"), "{shown:?}");
}

/// A design has no form for a macro, so an exported macro needs no `.fair`
/// declaration while an exported function still does.
#[test]
fn surface_check_asks_a_design_declaration_of_a_shaped_export_and_not_of_a_macro() {
    use fair_base::{DesignFile, DesignPath};
    use fair_code::ItemKey;
    use fair_form::Format as _;
    use fair_lang::{Declarations, Design, DesignFiles, DesignText, Kinds, NodeName, Std};
    use fair_target_verify::check_surface_and_opacity;

    let std = Std::load(
        &Declarations::new(Kinds::new(Vec::new()).unwrap(), Vec::new())
            .unwrap_or_else(|e| panic!("{e:?}")),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let path: DesignPath = "pkg/pkg.fair".parse().unwrap();
    let text = DesignText::read_bytes(b"# fair\npub record Token { id: text }\n").unwrap();
    let unkeyed = Design::load(
        &std,
        [(DesignFile::fair(path.clone()), text.clone())]
            .into_iter()
            .collect(),
    );
    let ids = unkeyed
        .minted(None)
        .expect("mint ids")
        .files()
        .get(&fair_base::TextFile::Ids)
        .cloned()
        .flatten()
        .expect("minted ids");
    let files: DesignFiles = [(DesignFile::fair(path), text), (DesignFile::IDS, ids)]
        .into_iter()
        .collect();
    let design = Design::load(&std, files);
    let node = design
        .resolve(&"pkg.Token".parse::<NodeName>().unwrap())
        .unwrap();

    let lib: RepoPath = "crates/pkg/src/lib.rs".parse().unwrap();
    let code = MemoryFiles::from_texts([
        (
            "crates/pkg/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\n",
        ),
        (
            lib.clone(),
            "pub struct Token { pub id: String }\n\
             pub fn loose() {}\n\
             #[macro_export]\n\
             macro_rules! spelt { () => {}; }\n",
        ),
    ]);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::new(code));
    let read = reading.read(&lib).unwrap().unwrap();
    let token = (read.items().unwrap().every())
        .find(|item| item.name().is_some_and(|name| name.to_string() == "Token"))
        .and_then(|item| Some(ItemKey::new(lib.clone(), item.symbol()?.clone())))
        .unwrap();
    let dir = RepoDir::named("crates/pkg").unwrap();

    let verdicts =
        check_surface_and_opacity(&design, &reading, &[dir], &[(node, lib, token)]).unwrap();
    let shown: Vec<String> = verdicts.iter().map(ToString::to_string).collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains("surface `pkg::loose`"), "{shown:?}");
}

#[expect(
    clippy::too_many_lines,
    reason = "end-to-end test walks oracle carry, disk emission, oracle check, and adapters brief"
)]
#[test]
fn deliver_verify_oracle_carry_check_and_adapters_brief_end_to_end() {
    use std::time::Duration;

    use fair_form::Whole;
    use fair_layer::engine::{InUse, Made as _};
    use fair_layer::{Direction, Target as _, TaskFacts};
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{EnvMark, Folder, GitCaller, Identity, Opening};
    use fair_target_verify::Verify;

    let in_use = InUse::new(Verify.kinds(), Verify.derived(), &[], &[]).expect("in_use");
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_VERIFY_LEG_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_secs(60),
    };
    let opening = Opening::over(in_use.language().clone(), caller).expect("opening");

    let scratch = Scratch::new().expect("scratch");
    let root = scratch.path();
    Disk::make_dir(&root.join("design/demo")).unwrap();
    Disk::make_dir(&root.join("verify")).unwrap();
    root.join("design/project.fair")
        .write_whole(&Whole(
            "# fair 1.0\ndeliver.verify spec { path = \"../verify\", covers = { demo } }\n"
                .to_owned(),
        ))
        .unwrap();
    root.join("design/demo/demo.fair")
        .write_whole(&Whole(
            r"# fair
pub opaque record Secret { token: text }
pub enum GateOutcome = opened | denied
  via must_use
const wait_bound: duration = 5s
pub fn expired(elapsed: duration) → bool = elapsed ≥ wait_bound
enum gate_phase = locked | unlocked
enum gate_event = unlock | lock
record gate_state { phase: gate_phase }
machine gate over gate_state.phase on gate_event initial locked otherwise refuse
  locked on unlock → unlocked
  unlocked on lock → locked
"
            .to_owned(),
        ))
        .unwrap();

    // Format design so all nodes have minted ids.
    let design_dir = root.join("design");
    let raw = Folder::read(&design_dir, &opening).expect("read design");
    let fmt_writes = raw.normalized().expect("normalize design");
    fmt_writes.write(&design_dir).expect("write ids");

    // 1. Run Layer 1 (`oracle`) downward carry from an empty verify/ directory.
    let folder = Folder::read(&design_dir, &opening).expect("re-read design");
    let at = folder.at().expect("project at");
    let revision = in_use.read(at);
    let oracle_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "oracle")
        .expect("oracle layer");
    let oracle_stage = revision
        .of_layer(oracle_layer)
        .next()
        .expect("oracle stage");
    let (transforms, needs_judgement) = oracle_stage.steps(Direction::Carry);
    assert!(!needs_judgement, "oracle downward carry must be zero-LLM");
    assert_eq!(transforms.len(), 1, "expected OracleCarryTransform");

    let facts = TaskFacts::made((&[][..], Direction::Carry));
    let mut rows = revision.at().editing();
    let wrote = transforms[0]
        .run(&facts, &mut rows)
        .expect("run oracle carry transform");
    assert!(
        wrote.refused().is_empty(),
        "oracle carry refused: {:?}",
        wrote.refused()
    );

    // Apply generated files and verifies ties to disk.
    for (rel, bytes) in wrote.files() {
        let dest = root.join(rel.as_str());
        if let Some(parent) = dest.parent() {
            Disk::make_dir(parent).unwrap();
        }
        if let Some(content) = bytes {
            dest.write_whole(content).unwrap();
        }
    }
    let updated_table = rows.table().expect("oracle carry must write verifies ties");
    let ties_text = Whole::printed(&updated_table);
    root.join("design/meta/ties.tsv")
        .write_whole(&ties_text)
        .unwrap();

    // Verify every artifact was deterministically generated and duration vectors cover both branches.
    assert!(Disk::exists(&root.join("verify/demo_gate.tla")));
    assert!(Disk::exists(&root.join("verify/demo_gate.cfg")));
    let vectors_text = Disk::read::<Whole>(&root.join("verify/vectors.jsonl"))
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0;
    assert!(
        vectors_text.contains(r#""node":"demo.expired""#)
            && vectors_text.contains(r#""expected":"false""#)
            && vectors_text.contains(r#""expected":"true""#),
        "duration threshold function must synthesize both false and true vectors:\n{vectors_text}"
    );
    let obligations_text = Disk::read::<Whole>(&root.join("verify/obligations.jsonl"))
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0;
    assert!(obligations_text.contains("opaque:demo.Secret"));
    assert!(obligations_text.contains("std.must_use:demo.GateOutcome"));
    let negatives_text = Disk::read::<Whole>(&root.join("verify/negative.jsonl"))
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0;
    assert!(negatives_text.contains("opaque:demo.Secret"));

    // 2. Reload and run OracleLayer::check -> must produce ZERO verify.* findings!
    let folder2 = Folder::read(&design_dir, &opening).expect("reload design");
    let at2 = folder2.at().expect("project at 2");
    let rev2 = in_use.read(at2);
    let oracle_stage2 = rev2.of_layer(oracle_layer).next().expect("oracle stage 2");
    let stated = oracle_stage2.findings().expect("oracle check");
    let checked = rev2.at().design().check(None, stated);
    let verify_findings: Vec<String> = checked
        .findings()
        .iter()
        .filter(|f| f.key().code.to_string().starts_with("verify."))
        .map(|f| format!("{}: {:?}", f.key().code, f))
        .collect();
    assert!(
        verify_findings.is_empty(),
        "expected zero verify.* findings after oracle carry, got:\n{verify_findings:#?}"
    );

    // 3. Generate Layer 2 (`adapters`) brief and verify it lists oracle specs and result schemas.
    let adapters_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "adapters")
        .expect("adapters layer");
    let adapters_stage = rev2
        .of_layer(adapters_layer)
        .next()
        .expect("adapters stage");
    let brief = adapters_stage.brief(&facts).expect("adapters brief");
    let rendered = format!("{brief:?}");
    for expected in [
        "verify/vectors.jsonl",
        "verify/obligations.jsonl",
        "verify/negative.jsonl",
        "# fair-trace 1",
        "# fair-vector-results 1",
        "demo.gate",
    ] {
        assert!(
            rendered.contains(expected),
            "adapters brief missing `{expected}`:\n{rendered}"
        );
    }
    for forbidden in [
        "FAIR_VERIFY_OUT",
        "FAIR_VERIFY_ROW",
        "adapters/rust/Cargo.toml",
        "executable (`chmod +x`)",
        "hook",
        "__fair_oracle",
    ] {
        assert!(
            !rendered.contains(forbidden),
            "adapters brief must not mention removed protocol token `{forbidden}`:\n{rendered}"
        );
    }
}

fn write_phase2_fixture(root: &std::path::Path, opening: &fair_project::Opening) {
    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};
    use fair_project::Folder;

    Disk::make_dir(&root.join("design/types")).unwrap();
    Disk::make_dir(&root.join("design/demo")).unwrap();
    Disk::make_dir(&root.join("verify")).unwrap();
    root.join("design/project.fair")
        .write_whole(&Whole(
            "# fair 1.0\ndeliver.verify spec { path = \"../verify\", covers = { demo } }\n"
                .to_owned(),
        ))
        .unwrap();
    root.join("design/types/types.fair")
        .write_whole(&Whole("# fair\npub enum Mode = fast | slow\n".to_owned()))
        .unwrap();
    root.join("design/demo/demo.fair")
        .write_whole(&Whole(
            "# fair\n\
             use types\n\
             const base_cap: int = 5\n\
             pub fn limit(m: types.Mode) → int\n  \
               | types.Mode.fast → base_cap + 5\n  \
               | types.Mode.slow → base_cap + 15\n\
             pub fn secret(x: int) → int = x + 1\n  \
               via restrict { callers = { \"demo\" } }\n"
                .to_owned(),
        ))
        .unwrap();
    let design_dir = root.join("design");
    let raw = Folder::read(&design_dir, opening).unwrap();
    raw.normalized().unwrap().write(&design_dir).unwrap();
    root.join("verify/vectors.jsonl")
        .write_whole(&Whole("# fair-vectors 1\n".to_owned()))
        .unwrap();
    root.join("verify/obligations.jsonl")
        .write_whole(&Whole("# fair-obligations 1\n".to_owned()))
        .unwrap();
}

/// Runs the oracle's carry over the project at `root` and writes what it wrote, and gives each file it wrote with each `verify.stale` finding left.
fn oracle_carried(
    root: &std::path::Path,
    in_use: &fair_layer::engine::InUse,
    opening: &fair_project::Opening,
) -> (Vec<String>, Vec<String>) {
    use fair_layer::engine::Made as _;
    use fair_layer::{Direction, TaskFacts};
    use fair_os::{Disk, WholeFile as _};
    use fair_project::Folder;

    let oracle = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "oracle")
        .unwrap();
    let folder = Folder::read(&root.join("design"), opening).unwrap();
    let revision = in_use.read(folder.at().unwrap());
    let stage = revision.of_layer(oracle).next().unwrap();
    let (transforms, _) = stage.steps(Direction::Carry);
    let facts = TaskFacts::made((&[][..], Direction::Carry));
    let mut rows = revision.at().editing();
    let wrote = transforms[0].run(&facts, &mut rows).unwrap();
    assert!(wrote.refused().is_empty(), "{:?}", wrote.refused());
    let mut files = Vec::new();
    for (path, content) in wrote.files() {
        let dest = root.join(path.as_str());
        Disk::make_dir(dest.parent().unwrap()).unwrap();
        dest.write_whole(content.as_ref().unwrap()).unwrap();
        files.push(path.to_string());
    }

    let folder = Folder::read(&root.join("design"), opening).unwrap();
    let revision = in_use.read(folder.at().unwrap());
    let stage = revision.of_layer(oracle).next().unwrap();
    let stated = stage.findings().unwrap();
    let checked = revision.at().design().check(None, stated);
    let left = (checked.findings().iter())
        .filter(|f| f.key().code.to_string() == "verify.stale")
        .map(fair_lang::Finding::unplaced)
        .collect();
    (files, left)
}

#[test]
fn a_suite_with_nothing_left_to_ask_is_written_empty_and_an_absent_one_is_not_made() {
    use std::time::Duration;

    use fair_form::Whole;
    use fair_layer::Target as _;
    use fair_layer::engine::InUse;
    use fair_os::{Scratch, WholeFile as _};
    use fair_project::{EnvMark, Folder, GitCaller, Identity, Opening};
    use fair_target_verify::Verify;

    let in_use = InUse::new(Verify.kinds(), Verify.derived(), &[], &[]).expect("in_use");
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_VERIFY_EMPTY_SUITE_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_secs(60),
    };
    let opening = Opening::over(in_use.language().clone(), caller).expect("opening");
    let scratch = Scratch::new().expect("scratch");
    let root = scratch.path();
    write_phase2_fixture(root, &opening);
    let (files, stale) = oracle_carried(root, &in_use, &opening);
    assert_eq!(stale, Vec::<String>::new());
    assert!(
        !files.contains(&"verify/negative.jsonl".to_owned()),
        "{files:?}"
    );

    let design = root.join("design");
    (design.join("demo/demo.fair"))
        .write_whole(&Whole("# fair\npub const base_cap: int = 5\n".to_owned()))
        .unwrap();
    let folder = Folder::read(&design, &opening).unwrap();
    folder.normalized().unwrap().write(&design).unwrap();
    let (files, stale) = oracle_carried(root, &in_use, &opening);
    assert_eq!(stale, Vec::<String>::new(), "wrote {files:?}");
    assert!(
        !files.contains(&"verify/negative.jsonl".to_owned()),
        "{files:?}"
    );
}

#[test]
fn oracle_vectors_reads_transitive_types_boundaries_orders_after_bodies_and_findings_stay_distinct()
{
    use std::collections::BTreeSet;
    use std::time::Duration;

    use fair_base::{NodeKey, PartKey};
    use fair_layer::engine::{InUse, Made as _, StatedUnit as _};
    use fair_layer::{OrderFacts, Target as _, Token, UnitKey};
    use fair_os::Scratch;
    use fair_project::{EnvMark, Folder, GitCaller, Identity, Opening};
    use fair_target_verify::Verify;

    let in_use = InUse::new(Verify.kinds(), Verify.derived(), &[], &[]).expect("in_use");
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_VERIFY_PHASE2_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_secs(60),
    };
    let opening = Opening::over(in_use.language().clone(), caller).expect("opening");

    let scratch = Scratch::new().expect("scratch");
    let root = scratch.path();
    write_phase2_fixture(root, &opening);
    let design_dir = root.join("design");

    let folder = Folder::read(&design_dir, &opening).expect("reload design");
    let at = folder.at().expect("project at");
    let design = at.design();
    let find_node = |suffix: &str| -> NodeKey {
        design
            .parts()
            .iter()
            .filter_map(fair_lang::Part::as_node)
            .find(|n| n.name().to_string().ends_with(suffix))
            .unwrap_or_else(|| panic!("missing node ending in `{suffix}`"))
            .key
    };
    let mode_key = find_node("Mode");
    let base_cap_key = find_node("base_cap");
    let limit_key = find_node("limit");
    let secret_key = find_node("secret");

    let rev = in_use.read(at);
    let oracle_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "oracle")
        .expect("oracle layer");
    let oracle_stage = rev.of_layer(oracle_layer).next().expect("oracle stage");

    // 1. `vectors` unit reads referenced types in imported folders (`types.Mode`) and own folder (`demo.base_cap`).
    let (_, units) = oracle_stage.units().expect("oracle units");
    let vec_key = fair_base::fixed!(UnitKey, "vectors");
    let vec_unit = units.get(&vec_key).expect("vectors unit");
    let vec_reads: BTreeSet<NodeKey> = vec_unit.nodes().collect();
    assert!(
        vec_reads.contains(&limit_key)
            && vec_reads.contains(&base_cap_key)
            && vec_reads.contains(&mode_key),
        "vectors unit must read own + transitively imported folder nodes: {vec_reads:?}"
    );

    // 2. `boundaries` unit exists for `std.restrict` even before `carries` ties exist, and orders after `bodies`.
    let bound_key = fair_base::fixed!(UnitKey, "boundaries");
    assert!(
        units.contains_key(&bound_key),
        "boundaries unit must be emitted for covered std.restrict nodes before carries ties exist"
    );
    let ordered = oracle_stage
        .order(&OrderFacts::made(&[vec_key.clone(), bound_key.clone()][..]))
        .expect("oracle order");
    let vec_reads_order = ordered.get(&vec_key).expect("vectors order");
    assert!(vec_reads_order.needs.is_empty());
    assert!(
        vec_reads_order
            .gives
            .contains(&Token::Oracle(PartKey::Section(limit_key)))
    );
    let bound_reads_order = ordered.get(&bound_key).expect("boundaries order");
    assert!(
        bound_reads_order.gives.is_empty(),
        "boundaries must not block bodies via Token::Oracle"
    );
    assert!(
        bound_reads_order
            .needs
            .contains(&Token::Part(PartKey::Section(secret_key))),
        "boundaries must wait on bodies via Token::Part: {:?}",
        bound_reads_order.needs
    );

    // 3. Multiple findings under the same verify.* code retain distinct keys instead of collapsing on `whole`.
    let stated = oracle_stage.findings().expect("oracle check");
    let checked = rev.at().design().check(None, stated);
    let stale_keys: BTreeSet<_> = checked
        .findings()
        .iter()
        .filter(|f| f.key().code.to_string() == "verify.stale")
        .map(|f| f.key().clone())
        .collect();
    assert_eq!(
        stale_keys.len(),
        2,
        "expected 2 distinct verify.stale rows (vectors.jsonl and obligations.jsonl): {stale_keys:?}"
    );
}

/// A sorted deliverable's statements reach the acceptance with their text, a fingerprint that
/// moves only with the statement, and the items their node's `carries` rows resolve to.
#[test]
fn sorted_statements_reach_the_acceptance_with_their_tied_items() {
    use fair_form::Whole;
    use fair_os::{Scratch, WholeFile as _};
    use fair_project::Folder;

    let (_, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    write_phase3_fixture(root, &opening);
    let statements = || {
        let folder = Folder::read(&root.join("design"), &opening).unwrap();
        let at = folder.at().unwrap();
        let ties = at.ties_at().unwrap();
        fair_target_verify::sort_statements(at.design(), ties, "crates/alpha")
            .unwrap()
            .statements()
    };
    let bare = statements();
    let bump = |all: &[fair_accept::Statement]| {
        (all.iter())
            .find(|statement| statement.id.contains("r_bump_increases"))
            .cloned()
            .unwrap_or_else(|| panic!("the rule's statement: {all:?}"))
    };
    let was = bump(&bare);
    assert!(
        was.tied.is_empty() && was.text.contains("bump(x) > x"),
        "{was:?}"
    );

    let folder = Folder::read(&root.join("design"), &opening).unwrap();
    let at = folder.at().unwrap();
    let key = |name: &str| {
        (at.design().parts().iter())
            .find_map(|part| {
                let node = part.as_node()?;
                (node.label.to_string() == name).then_some(node.key)
            })
            .unwrap_or_else(|| panic!("the node `{name}`"))
    };
    let table = format!(
        "# fair-ties 2\n{}\t{}:src/lib.rs\tbump\tcarries\tworker\t\t\n",
        key("alpha.r_bump_increases"),
        key("alpha_pkg"),
    );
    root.join("design/meta/ties.tsv")
        .write_whole(&Whole(table))
        .unwrap();
    let now = bump(&statements());
    assert_eq!(
        now.tied,
        [fair_accept::ItemPath {
            krate: "crates/alpha".into(),
            path: "bump".to_owned(),
        }]
    );
    assert_eq!(now.fingerprint, was.fingerprint);
}

fn write_phase3_fixture(
    root: &std::path::Path,
    opening: &fair_project::Opening,
) -> (
    Vec<fair_target_verify::VectorSpec>,
    Vec<fair_target_verify::NegativeSpec>,
    Vec<fair_lang::DerivedObligation>,
) {
    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};
    use fair_project::Folder;

    Disk::make_dir(&root.join("design/alpha")).unwrap();
    Disk::make_dir(&root.join("design/ext")).unwrap();
    Disk::make_dir(&root.join("crates/alpha/src")).unwrap();
    Disk::make_dir(&root.join("crates/ext/src")).unwrap();
    Disk::make_dir(&root.join("verify")).unwrap();
    root.join("crates/alpha/Cargo.toml")
        .write_whole(&Whole(
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".to_owned(),
        ))
        .unwrap();
    root.join("crates/alpha/src/lib.rs")
        .write_whole(&Whole(
            "pub struct Token {\n    value: i64,\n}\n\n\
             impl Token {\n    pub fn new(value: i64) -> Self { Self { value } }\n    pub fn value(&self) -> i64 { self.value }\n}\n\n\
             pub fn bump(x: i64) -> i64 { x + 1 }\n"
                .to_owned(),
        ))
        .unwrap();
    root.join("crates/ext/Cargo.toml")
        .write_whole(&Whole("[package]\nname = \"ext\"\n".to_owned()))
        .unwrap();
    root.join("design/project.fair")
        .write_whole(&Whole(
            "# fair 1.0\n\
             deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n\
             deliver.code ext_pkg { path = \"../crates/ext\", lang = rust, ties_only = true, covers = { ext } }\n\
             deliver.verify spec { path = \"../verify\", covers = { alpha, ext } }\n"
                .to_owned(),
        ))
        .unwrap();
    root.join("design/alpha/alpha.fair")
        .write_whole(&Whole(
            "# fair\n\
             pub fn bump(x: int) → int = x + 1\n\
             rule r_bump_increases must then ∀ x ∈ int · bump(x) > x\n\
             pub opaque record Token { value: int }\n"
                .to_owned(),
        ))
        .unwrap();
    root.join("design/ext/ext.fair")
        .write_whole(&Whole("# fair\npub const K: int = 1\n".to_owned()))
        .unwrap();

    let design_dir = root.join("design");
    let raw = Folder::read(&design_dir, opening).unwrap();
    raw.normalized().unwrap().write(&design_dir).unwrap();

    let folder = Folder::read(&design_dir, opening).unwrap();
    let at = folder.at().unwrap();
    let design = at.design();
    let vec_specs = fair_target_verify::derived_vectors_for(design, None);
    let neg_specs = fair_target_verify::derived_negatives_for(design, None);
    let ob_specs = fair_target_verify::derived_obligations_for(design, None);
    root.join("verify/vectors.jsonl")
        .write_whole(&Whole(fair_target_verify::format_vectors(&vec_specs)))
        .unwrap();
    root.join("verify/negative.jsonl")
        .write_whole(&Whole(fair_target_verify::format_negatives(&neg_specs)))
        .unwrap();
    root.join("verify/obligations.jsonl")
        .write_whole(&Whole(fair_target_verify::format_obligations(&ob_specs)))
        .unwrap();
    (vec_specs, neg_specs, ob_specs)
}

fn phase3_in_use() -> (fair_layer::engine::InUse, fair_project::Opening) {
    phase3_in_use_of(&fair_target_verify::Verify)
}

/// The fixture's code kind beside the kinds of `verify`, and the opening of a design over them.
fn phase3_in_use_of(
    verify: &dyn fair_layer::Target,
) -> (fair_layer::engine::InUse, fair_project::Opening) {
    use std::time::Duration;

    use fair_base::Name;
    use fair_lang::{CodeFolder, Covering, FieldType, KindDecl, KindField, KindName};
    use fair_layer::TargetKind;
    use fair_layer::engine::InUse;
    use fair_project::{EnvMark, GitCaller, Identity, Opening};

    static RUST_LANGS: [Name; 1] = [fair_base::fixed!(Name, "rust")];
    static LANG_FIELD: KindField = KindField {
        name: fair_base::fixed!(Name, "lang"),
        about: "language",
        ty: FieldType::choice(
            fair_base::fixed!(Name, "lang"),
            &RUST_LANGS,
            fair_base::fixed!(Name, "rust"),
        ),
    };
    static TIES_ONLY_FIELD: KindField = KindField {
        name: fair_base::fixed!(Name, "ties_only"),
        about: "ties only",
        ty: FieldType::bool(false),
    };
    static ADOPTED_FIELD: KindField = KindField {
        name: fair_base::fixed!(Name, "adopted"),
        about: "adopted",
        ty: FieldType::bool(false),
    };
    static PARAMS_FIELD: KindField = KindField {
        name: fair_base::fixed!(Name, "params"),
        about: "params",
        ty: FieldType::texts(),
    };
    static OWNS_FIELD: KindField = KindField {
        name: fair_base::fixed!(Name, "owns"),
        about: "owns",
        ty: FieldType::texts(),
    };
    static FAKE_CODE_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "code"),
        about: "code fixture",
        fields: &[
            &LANG_FIELD,
            &TIES_ONLY_FIELD,
            &ADOPTED_FIELD,
            &PARAMS_FIELD,
            &OWNS_FIELD,
        ],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    let mut kinds = vec![
        TargetKind::<CodeFolder, Covering> {
            decl: &FAKE_CODE_KIND,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "code"),
        }
        .into_any(),
    ];
    kinds.extend(verify.kinds());
    let in_use = InUse::new(kinds, verify.derived(), &[], &[]).unwrap();
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_VERIFY_PHASE3_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_secs(60),
    };
    let opening = Opening::over(in_use.language().clone(), caller).unwrap();
    (in_use, opening)
}

/// A project whose crate `alpha` answers `negated` as its design does, beside `unbounded`, an
/// existential over every int that the oracle does not lower, with pure tests of both.
fn write_gap_fixture(root: &std::path::Path, opening: &fair_project::Opening) {
    write_gap_crate(root);
    write_gap_design(root, opening);
}

/// The crate `alpha` of the gap fixture alone, with its pure tests.
fn write_gap_crate(root: &std::path::Path) {
    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};

    for dir in ["crates/alpha/src", "crates/alpha/tests"] {
        Disk::make_dir(&root.join(dir)).unwrap();
    }
    let put = |path: &str, text: &str| {
        root.join(path)
            .write_whole(&Whole(text.to_owned()))
            .unwrap();
    };
    put(
        "crates/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    put(
        "crates/alpha/src/lib.rs",
        "pub fn negated(x: i64) -> i64 {\n    -x\n}\n\npub fn unbounded(_n: i64) -> bool {\n    true\n}\n",
    );
    put("crates/alpha/tests/alpha.rs", GAP_PURE_TESTS_RS);
}

/// The module of the gap fixture's design: `negated` and `unbounded`.
const GAP_ALPHA_FAIR: &str = "# fair\n\
     pub fn negated(x: int) → int = 0 - x\n\
     pub fn unbounded(n: int) → bool = ∃ m ∈ int · m > n\n";

/// The design of the gap fixture alone: the Rust crate `alpha` of `negated` and `unbounded`.
fn write_gap_design(root: &std::path::Path, opening: &fair_project::Opening) {
    write_alpha_design(root, opening, GAP_ALPHA_FAIR);
}

/// The design of the Rust crate `alpha`, whose one module is `alpha_fair`, with a verify of it.
fn write_alpha_design(root: &std::path::Path, opening: &fair_project::Opening, alpha_fair: &str) {
    write_design(
        root,
        opening,
        "# fair 1.0\n\
         deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n\
         deliver.verify spec { path = \"../verify\", covers = { alpha } }\n",
        alpha_fair,
    );
}

/// The design whose project file is `project` and whose one module, `alpha`, is `alpha_fair`.
fn write_design(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    project: &str,
    alpha_fair: &str,
) {
    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};
    use fair_project::Folder;

    Disk::make_dir(&root.join("design/alpha")).unwrap();
    let put = |path: &str, text: &str| {
        root.join(path)
            .write_whole(&Whole(text.to_owned()))
            .unwrap();
    };
    put("design/project.fair", project);
    put("design/alpha/alpha.fair", alpha_fair);
    let design_dir = root.join("design");
    let raw = Folder::read(&design_dir, opening).unwrap();
    raw.normalized().unwrap().write(&design_dir).unwrap();
}

/// The findings of the whole design check of `folder`, joined as the check joins them.
fn whole_design_check(
    in_use: &fair_layer::engine::InUse,
    folder: &fair_project::Folder,
) -> fair_lang::Checked {
    let rev = in_use.read(folder.at().unwrap());
    let mut stated = rev.at().findings().unwrap();
    stated.extend(rev.design_findings());
    for stage in rev.stages() {
        stated.extend(stage.findings().unwrap());
    }
    rev.at().design().check(None, stated)
}

/// The pure tests of `alpha`.
const GAP_PURE_TESTS_RS: &str = "\
#[test]
fn negates_a_positive() {
    assert_eq!(alpha::negated(3), -3);
}

#[test]
fn negates_a_negative() {
    assert_eq!(alpha::negated(-4), 4);
}

#[test]
fn is_unbounded() {
    assert!(alpha::unbounded(3));
}
";

/// The hook file of `alpha`, bound to `negated`, with a test of it and the generated cases.
const GAP_HOOK_RS: &str = "\
struct Alpha;
impl crate::__fair_oracle::SpecHooks for Alpha {
    fn negated(&self, x: &i128) -> i128 {
        i128::from(crate::negated(i64::try_from(*x).unwrap()))
    }
}
#[test]
fn negated_answers_as_designed() {
    for x in [-3_i128, 0, 5] {
        assert_eq!(crate::__fair_oracle::ops::negated(&Alpha, &x), -x);
    }
}
crate::__fair_oracle::case_tests!(Alpha);
";

#[test]
fn a_design_with_no_verify_says_once_that_none_covers_its_crate_with_its_statements_and_fails_nothing()
 {
    use fair_os::Scratch;
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    write_design(
        root,
        &opening,
        "# fair 1.0\n\
         deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n",
        GAP_ALPHA_FAIR,
    );
    let checked = || {
        let folder = Folder::read(&root.join("design"), &opening).unwrap();
        whole_design_check(&in_use, &folder).findings().to_vec()
    };

    let absent = checked();
    let said: Vec<String> = absent.iter().map(ToString::to_string).collect();
    let unverified: Vec<&fair_lang::Finding> = (absent.iter())
        .filter(|f| f.key().code.to_string() == "verify.unverified_crate")
        .collect();
    let [finding] = unverified[..] else {
        panic!("one finding that no verify covers the crate: {said:#?}");
    };
    let line = finding.to_string();
    assert!(
        line.contains("`crates/alpha`") && line.contains(" 2 statements, "),
        "it names the crate and the count of its statements: {line}"
    );
    assert!(
        line.contains("`deliver.verify`") && !line.contains("the tool"),
        "it says what a person would add, and lays nothing on the tool: {line}"
    );
    let severity = finding.severity();
    assert!(
        severity.shown() && !severity.fails(),
        "a person sees it and it fails nothing: {line}"
    );
    assert!(
        !absent.iter().any(|f| f.severity().fails()),
        "nothing of the check fails: {said:#?}"
    );

    write_gap_crate(root);
    assert_eq!(checked(), absent, "the crate on disk moves nothing");
}

#[test]
fn a_crate_a_verify_with_its_own_adapters_covers_is_not_called_unverified() {
    use fair_os::Scratch;
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    write_design(
        root,
        &opening,
        "# fair 1.0\n\
         deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n\
         deliver.verify spec { path = \"../verify\", covers = { alpha }, adapters = { \"run.sh\" } }\n",
        GAP_ALPHA_FAIR,
    );
    let folder = Folder::read(&root.join("design"), &opening).unwrap();
    let checked = whole_design_check(&in_use, &folder);
    let said: Vec<String> = checked.findings().iter().map(ToString::to_string).collect();
    assert!(
        !(checked.findings().iter()).any(|f| f.key().code.to_string() == "verify.unverified_crate"),
        "a verify covers the crate, though no derived adapter reaches it: {said:#?}"
    );
}

#[test]
fn a_verify_that_still_sets_rust_tests_fails_and_names_accepted_tests() {
    use fair_os::Scratch;
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    write_design(
        root,
        &opening,
        "# fair 1.0\n\
         deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n\
         deliver.verify spec { path = \"../verify\", rust_tests = true, covers = { alpha } }\n",
        GAP_ALPHA_FAIR,
    );
    let folder = Folder::read(&root.join("design"), &opening).unwrap();
    let checked = whole_design_check(&in_use, &folder);
    let said: Vec<String> = checked.findings().iter().map(ToString::to_string).collect();
    let retired: Vec<&fair_lang::Finding> = (checked.findings().iter())
        .filter(|f| f.key().code.to_string() == "verify.rust_tests_retired")
        .collect();
    let [finding] = retired[..] else {
        panic!("one finding that `rust_tests` no longer writes tests: {said:#?}");
    };
    let line = finding.to_string();
    assert!(
        line.contains("`accepted_tests`") && finding.severity().fails(),
        "it fails and names the setting that writes the tests now: {line}"
    );
}

/// The design of `alpha`: `negated`, which its hook holds, beside a `pub opaque` record its
/// `opaque:` negative holds, a record whose construction the crate must reject, which no probe
/// holds, and an effect with a clock contract, which no check holds.
const HELD_AND_UNHELD_ALPHA_FAIR: &str = "# fair
use std.clock
pub fn negated(x: int) → int = 0 - x
pub opaque record Token { id: int }
pub record Sealed { n: int }
  via reject { kind = compile_fail }
effect wait_for_lock
  via clock.blocking
";

#[test]
fn a_verifies_row_already_written_for_a_node_no_check_holds_is_a_gap_once_and_fails_nothing() {
    use std::fmt::Write as _;

    use fair_form::Whole;
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    write_gap_fixture(root, &opening);
    write_alpha_design(root, &opening, HELD_AND_UNHELD_ALPHA_FAIR);
    write_alpha_suite(root, &opening);
    Disk::make_dir(&root.join("verify/hooks")).unwrap();
    root.join("verify/hooks/alpha.rs")
        .write_whole(&Whole(GAP_HOOK_RS.to_owned()))
        .unwrap();

    // Rows an earlier tool wrote: the clock contract's node and `negated` to the hook, which no
    // check runs, and to the list of what is asked, which is no check, and the reject to its
    // negative, which no check runs.
    let folder = Folder::read(&root.join("design"), &opening).unwrap();
    let at = folder.at().unwrap();
    let key = |name: &str| {
        (at.design().parts().iter())
            .find_map(|part| {
                let node = part.as_node()?;
                (node.label.to_string() == name).then_some(node.key)
            })
            .unwrap_or_else(|| panic!("the node `{name}`"))
    };
    let spec = key("spec");
    let mut table = String::from("# fair-ties 1\n");
    for (node, file, item) in [
        ("alpha.negated", "hooks/alpha.rs", ""),
        ("alpha.wait_for_lock", "hooks/alpha.rs", ""),
        ("alpha.wait_for_lock", "obligations.jsonl", ""),
        ("alpha.negated", "obligations.jsonl", "branch:alpha.negated"),
        ("alpha.Sealed", "negative.jsonl", "reject:alpha.Sealed"),
    ] {
        let _ = writeln!(
            table,
            "{}\t{spec}:{file}\t{item}\tverifies\thost\t\tA check of it.",
            key(node)
        );
    }
    root.join("design/meta/ties.tsv")
        .write_whole(&Whole(table))
        .unwrap();

    let folder = Folder::read(&root.join("design"), &opening).unwrap();
    let checked = whole_design_check(&in_use, &folder);
    let found: Vec<String> = checked.findings().iter().map(ToString::to_string).collect();
    let of_code = |code: &str| -> Vec<&fair_lang::Finding> {
        (checked.findings().iter())
            .filter(|f| f.key().code.to_string() == code)
            .collect()
    };
    let unheld = of_code("verify.unheld_tie");
    assert_eq!(unheld.len(), 5, "one for each row: {found:#?}");
    for (node, file) in [
        ("alpha.negated", "hooks/alpha.rs"),
        ("alpha.wait_for_lock", "hooks/alpha.rs"),
        ("alpha.wait_for_lock", "obligations.jsonl"),
        ("alpha.negated", "obligations.jsonl"),
        ("alpha.Sealed", "negative.jsonl"),
    ] {
        let naming: Vec<String> = (unheld.iter())
            .map(ToString::to_string)
            .filter(|line| line.contains(node) && line.contains(file))
            .collect();
        assert!(
            naming.len() == 1 && naming[0].contains("remove the row"),
            "the row to `{file}` is named once with what a person does: {found:#?}"
        );
    }
    assert!(
        unheld
            .iter()
            .all(|f| f.severity().shown() && !f.severity().fails()),
        "a person sees it and it fails nothing: {found:#?}"
    );
    let uncovered = of_code("verify.verify_uncovered");
    for node in ["alpha.wait_for_lock", "alpha.negated", "alpha.Sealed"] {
        assert!(
            !uncovered.iter().any(|f| f.to_string().contains(node)),
            "no check holds `{node}` without a row: {found:#?}"
        );
    }
    assert!(
        !uncovered
            .iter()
            .any(|f| f.to_string().contains("opaque:alpha.Token")),
        "no check runs the record's `opaque:` negative, so no row is owed: {found:#?}"
    );
    assert!(
        !unheld.iter().any(|f| f.to_string().contains("alpha.Token")),
        "{found:#?}"
    );
}

/// Writes the suite files of `alpha`'s verify under `root` from its design, as the oracle stage
/// carries them.
fn write_alpha_suite(root: &std::path::Path, opening: &fair_project::Opening) {
    let folder = fair_project::Folder::read(&root.join("design"), opening).unwrap();
    fair_target_verify::emit_suite(&root.join("verify"), folder.at().unwrap().design(), None)
        .unwrap();
}

/// The machine `panel.board`, whose three free dials of 22 settings, which its guards read, make 22^3 = 10 648 states, past the built-in search's bound of 10 000.
const CUT_DESIGN: &str = "# fair
pub enum phase = idle | busy
pub enum signal = go | halt
pub enum level = l0 | l1 | l2 | l3 | l4 | l5 | l6 | l7 | l8 | l9 | l10 | l11 | l12 | l13 | l14 | l15 | l16 | l17 | l18 | l19 | l20 | l21
pub record dials { phase: phase, x: level, y: level, z: level }
machine board over dials.phase on signal initial idle otherwise refuse
  idle on go
    | x = l0 → busy
    | or → stay
  busy on halt
    | y = l0 ∧ z = l0 → idle
    | or → stay
";

#[test]
fn a_machine_whose_search_the_bound_cuts_is_a_gap_the_design_check_states() {
    use fair_form::Whole;
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    Disk::make_dir(&root.join("design/panel")).unwrap();
    let put = |path: &str, text: &str| {
        root.join(path)
            .write_whole(&Whole(text.to_owned()))
            .unwrap();
    };
    put(
        "design/project.fair",
        "# fair 1.0\ndeliver.verify spec { path = \"../verify\", covers = { panel } }\n",
    );
    put("design/panel/panel.fair", CUT_DESIGN);
    let design_dir = root.join("design");
    let raw = Folder::read(&design_dir, &opening).unwrap();
    raw.normalized().unwrap().write(&design_dir).unwrap();

    let folder = Folder::read(&design_dir, &opening).unwrap();
    let checked = whole_design_check(&in_use, &folder);
    let found: Vec<String> = checked.findings().iter().map(ToString::to_string).collect();
    let gaps: Vec<&fair_lang::Finding> = (checked.findings().iter())
        .filter(|f| f.key().code.to_string() == "verify.unchecked")
        .collect();
    let [gap] = gaps[..] else {
        panic!("one gap in the design check: {found:#?}");
    };
    assert!(gap.to_string().contains("panel.board"), "{gap}");
    assert!(
        gap.severity().shown() && !gap.severity().fails(),
        "a person sees the gap and the check does not fail for it: {gap}"
    );
    assert!(
        !(checked.findings().iter()).any(|f| f.severity().fails()),
        "{found:#?}"
    );
}

/// [`accept_alpha_adapter`] as a carry of a crate built before, which changed the design parts
/// `changed`, or with none as the first carry of a fresh crate.
fn accept_alpha_adapter_over(
    root: &std::path::Path,
    folder: &fair_project::Folder,
    stage: &dyn fair_layer::engine::StageAt,
    writes: &fair_base::FileWrites,
    changed_list: &[fair_base::RepoPath],
    ties: fair_project::StatedTies,
    changed_parts: Option<&[fair_base::PartKey]>,
) -> (Vec<String>, Vec<fair_ties::Tie>) {
    use fair_ties::{CodeRole, TieRole};

    let (refused, rows) = accept_alpha_adapter_rows(
        root,
        folder,
        stage,
        writes,
        changed_list,
        ties,
        changed_parts,
    );
    let test_rows = (rows.into_iter())
        .filter(|tie| tie.role() == TieRole::code(CodeRole::TESTS))
        .collect();
    (refused, test_rows)
}

/// [`accept_alpha_adapter_over`] with every row the accept wrote, of every role.
fn accept_alpha_adapter_rows(
    root: &std::path::Path,
    folder: &fair_project::Folder,
    stage: &dyn fair_layer::engine::StageAt,
    writes: &fair_base::FileWrites,
    changed_list: &[fair_base::RepoPath],
    ties: fair_project::StatedTies,
    changed_parts: Option<&[fair_base::PartKey]>,
) -> (Vec<String>, Vec<fair_ties::Tie>) {
    use fair_base::{FileWrites, FilesWrite as _, MemoryFiles, RepoPath};
    use fair_form::Whole;
    use fair_layer::UnitKey;
    use fair_layer::engine::Made as _;
    use fair_os::Disk;
    use fair_project::Submitted;
    use fair_ties::TieRows as _;

    let mut offered_files = MemoryFiles::new();
    for p in [
        "verify/hooks/alpha.rs",
        "crates/alpha/Cargo.toml",
        "crates/alpha/src/lib.rs",
        "crates/alpha/src/inner.rs",
    ] {
        let full = root.join(p);
        if !Disk::is_file(&full) {
            continue;
        }
        let rp: RepoPath = p.parse().unwrap();
        let raw = Disk::read::<Whole>(&full)
            .unwrap()
            .present()
            .unwrap()
            .unwrap();
        let mut w = FileWrites::new();
        w.write(rp, &raw).unwrap();
        offered_files = offered_files.write_files(&w).unwrap();
    }
    offered_files = offered_files.write_files(writes).unwrap();
    let changed_paths: std::collections::BTreeSet<RepoPath> =
        changed_list.iter().cloned().collect();
    let changed = fair_layer::ChangedFiles::new(&offered_files, &changed_paths);
    let alpha_unit = fair_base::fixed!(UnitKey, "hooks/alpha.rs");
    let units_stale = [alpha_unit];
    let mut facts = fair_layer::TaskFacts::made((&units_stale[..], fair_layer::Direction::Carry));
    match changed_parts {
        Some(parts) => facts.changed = parts,
        None => facts.fresh = true,
    }
    let cur_at = folder.at().unwrap();
    let mut rows = cur_at.editing();
    let submitted = Submitted {
        ties,
        ..Submitted::default()
    };
    let wrote = stage
        .accept(
            &facts,
            cur_at.design(),
            &offered_files,
            changed,
            &submitted,
            &mut rows,
        )
        .unwrap();
    let refused = wrote
        .refused()
        .iter()
        .map(|w| fair_base::Plainly(w).to_string())
        .collect();
    (refused, rows.rows().cloned().collect())
}

#[test]
fn auto_derived_non_rust_adapter_uses_file_program_and_skips_manifest() {
    use fair_form::Whole;
    use fair_layer::UnitKey;
    use fair_layer::engine::StatedUnit as _;
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().expect("scratch");
    let root = scratch.path();
    let design_dir = root.join("design");
    Disk::make_dir(&design_dir.join("scripted")).unwrap();
    design_dir
        .join("project.fair")
        .write_whole(&Whole(
            "# fair 1.0\ndeliver.verify spec { path = \"../verify\", covers = { scripted } }\n"
                .to_owned(),
        ))
        .unwrap();
    design_dir
        .join("scripted/scripted.fair")
        .write_whole(&Whole(
            "# fair\nvia deliver.code { path = \"../scripted\" }\npub fn inc(x: int) → int = x + 1\n"
                .to_owned(),
        ))
        .unwrap();
    let folder = Folder::read(&design_dir, &opening).unwrap();
    let fmt = folder.fmt().unwrap().unwrap();
    let _ = folder.write(&fmt).unwrap();

    Disk::make_dir(&root.join("scripted")).unwrap();
    root.join("scripted/app.sh")
        .write_whole(&Whole("#!/bin/sh\necho ok\n".to_owned()))
        .unwrap();
    Disk::make_dir(&root.join("verify/adapters")).unwrap();
    root.join("verify/adapters/scripted")
        .write_whole(&Whole(
            "#!/bin/sh\necho '# fair-vector-results 1' > \"$1\"\n".to_owned(),
        ))
        .unwrap();

    let f = Folder::read(&design_dir, &opening).unwrap();
    let rev = in_use.read(f.at().unwrap());
    assert!(
        rev.derive().unwrap().is_empty(),
        "non-Rust deliverable must not derive verify/adapters/rust/Cargo.toml"
    );
    let adapters_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "adapters")
        .expect("adapters layer");
    let stage = rev.of_layer(adapters_layer).next().expect("adapters stage");
    let (_, units) = stage.units().unwrap();
    let unit_key = fair_base::fixed!(UnitKey, "adapters/scripted");
    assert!(
        units.contains_key(&unit_key),
        "{:?}",
        units.keys().collect::<Vec<_>>()
    );
    assert_eq!(
        units[&unit_key].outputs(),
        &[fair_base::RepoEntry::File(fair_base::fixed!(
            fair_base::RepoPath,
            "verify/adapters/scripted"
        ))]
    );
    let progs = stage.programs().unwrap();
    assert_eq!(progs.len(), 1);
    assert_eq!(progs[0].path().as_str(), "verify/adapters/scripted");
    assert!(progs[0].file_to_run(root).is_some());
}

#[expect(
    clippy::too_many_lines,
    reason = "integration test exercises adapters judging on stale suites, oracle staleness, and ephemeral judging"
)]
#[test]
fn adapters_judge_reconciles_stale_suites_and_keeps_ephemeral_as_written() {
    use std::fmt::Write as _;

    use fair_form::{Json, Whole};
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().expect("scratch");
    let root = scratch.path();
    let (vec_specs, neg_specs, ob_specs) = write_phase3_fixture(root, &opening);
    Disk::make_dir(&root.join("verify/adapters")).unwrap();
    root.join("verify/adapters/alpha")
        .write_whole(&Whole("#!/bin/sh\n".to_owned()))
        .unwrap();

    // Refine alpha.bump (+1 -> +10) and drop `Token` without regenerating stored verify/*.jsonl.
    let design_dir = root.join("design");
    root.join("design/alpha/alpha.fair")
        .write_whole(&Whole(
            "# fair\npub fn bump(x: int) → int = x + 10\n".to_owned(),
        ))
        .unwrap();
    let raw = Folder::read(&design_dir, &opening).unwrap();
    raw.normalized().unwrap().write(&design_dir).unwrap();

    let folder = Folder::read(&design_dir, &opening).unwrap();
    let rev = in_use.read(folder.at().unwrap());
    let adapters_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "adapters")
        .expect("adapters layer");
    let oracle_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "oracle")
        .expect("oracle layer");
    let stage = rev.of_layer(adapters_layer).next().expect("adapters stage");
    let prog = stage.programs().expect("programs")[0].path().clone();

    // Build adapter output using refined `x + 10` for all stored vectors plus failing retired
    // negative/obligation results for the removed `Token` node.
    let mut refined_with_retired = String::from("# fair-vector-results 1\n");
    for v in vec_specs.iter().filter(|v| v.node == "alpha.bump") {
        let id = Whole::printed(&Json(&v.id)).0;
        let arg: i64 = v
            .expr
            .strip_prefix("bump(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap()
            .parse()
            .unwrap();
        let actual = Whole::printed(&Json((arg + 10).to_string())).0;
        let _ = writeln!(refined_with_retired, "{{\"id\":{id},\"actual\":{actual}}}");
    }
    refined_with_retired.push_str("# fair-negative-results 1\n");
    for n in neg_specs.iter().filter(|n| n.node.starts_with("alpha.")) {
        let id = Whole::printed(&Json(&n.id)).0;
        let _ = writeln!(
            refined_with_retired,
            "{{\"id\":{id},\"outcome\":\"accepted\"}}"
        );
    }
    refined_with_retired.push_str("# fair-obligation-results 1\n");
    for o in ob_specs.iter().filter(|o| o.node.starts_with("alpha.")) {
        let id = Whole::printed(&Json(&o.id)).0;
        let _ = writeln!(refined_with_retired, "{{\"id\":{id},\"passed\":false}}");
    }
    let out_with_retired = root.join("refined_with_retired.out");
    out_with_retired
        .write_whole(&Whole(refined_with_retired))
        .unwrap();
    let findings = stage
        .judged(&[(prog.clone(), out_with_retired.as_path())])
        .expect("judge refined with retired");
    assert!(findings.is_empty(), "{findings:?}");

    // Omitting retired negative/obligation sections completely also passes.
    let mut refined_only_vecs = String::from("# fair-vector-results 1\n");
    for v in vec_specs.iter().filter(|v| v.node == "alpha.bump") {
        let id = Whole::printed(&Json(&v.id)).0;
        let arg: i64 = v
            .expr
            .strip_prefix("bump(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap()
            .parse()
            .unwrap();
        let actual = Whole::printed(&Json((arg + 10).to_string())).0;
        let _ = writeln!(refined_only_vecs, "{{\"id\":{id},\"actual\":{actual}}}");
    }
    let out_only_vecs = root.join("refined_only_vecs.out");
    out_only_vecs
        .write_whole(&Whole(refined_only_vecs))
        .unwrap();
    let findings_omitted = stage
        .judged(&[(prog.clone(), out_only_vecs.as_path())])
        .expect("judge refined omitting retired");
    assert!(findings_omitted.is_empty(), "{findings_omitted:?}");

    // Code matching neither old (+1) nor refined (+10) fails against the derived value (+10).
    let mut wrong_vecs = String::from("# fair-vector-results 1\n");
    for v in vec_specs.iter().filter(|v| v.node == "alpha.bump") {
        let id = Whole::printed(&Json(&v.id)).0;
        let arg: i64 = v
            .expr
            .strip_prefix("bump(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap()
            .parse()
            .unwrap();
        let actual = Whole::printed(&Json((arg + 5).to_string())).0;
        let _ = writeln!(wrong_vecs, "{{\"id\":{id},\"actual\":{actual}}}");
    }
    let out_wrong = root.join("wrong.out");
    out_wrong.write_whole(&Whole(wrong_vecs)).unwrap();
    let wrong_findings = rev.at().design().placed(
        stage
            .judged(&[(prog, out_wrong.as_path())])
            .expect("judge wrong"),
    );
    assert!(!wrong_findings.is_empty(), "expected mismatch against +10");
    assert!(
        wrong_findings
            .iter()
            .any(|f| f.key().code.to_string() == "verify.vector_mismatch"
                && f.to_string().contains("expected `10`")),
        "expected mismatch against derived value 10: {wrong_findings:?}"
    );

    // Oracle check still reports verify.stale for the unregenerated suite files.
    let oracle_stage = rev.of_layer(oracle_layer).next().expect("oracle stage");
    let oracle_findings = rev
        .at()
        .design()
        .placed(oracle_stage.findings().expect("oracle check"));
    assert!(
        oracle_findings
            .iter()
            .any(|f| f.key().code.to_string() == "verify.stale"),
        "oracle check must still report verify.stale: {oracle_findings:?}"
    );

    // Ephemeral verify judges its own suites strictly as written.
    let eph = Scratch::new().expect("ephemeral scratch");
    let eroot = eph.path();
    Disk::make_dir(&eroot.join("design/alpha")).unwrap();
    Disk::make_dir(&eroot.join("verify")).unwrap();
    eroot
        .join("design/project.fair")
        .write_whole(&Whole(
            "# fair 1.0\n\
             deliver.verify spec { path = \"../verify\", covers = { alpha }, ephemeral = true, adapters = { \"run.sh\" } }\n"
                .to_owned(),
        ))
        .unwrap();
    eroot
        .join("design/alpha/alpha.fair")
        .write_whole(&Whole(
            "# fair\npub fn bump(x: int) → int = x + 10\n".to_owned(),
        ))
        .unwrap();
    let edesign_dir = eroot.join("design");
    let eraw = Folder::read(&edesign_dir, &opening).unwrap();
    eraw.normalized().unwrap().write(&edesign_dir).unwrap();
    eroot
        .join("verify/run.sh")
        .write_whole(&Whole("#!/bin/sh\n".to_owned()))
        .unwrap();
    eroot
        .join("verify/vectors.jsonl")
        .write_whole(&Whole(
            "# fair-vectors 1\n\
             {\"id\":\"custom#1\",\"node\":\"alpha.bump\",\"folder\":\"alpha\",\"expr\":\"bump(0)\",\"expected\":\"99\"}\n"
                .to_owned(),
        ))
        .unwrap();

    let efolder = Folder::read(&edesign_dir, &opening).unwrap();
    let erev = in_use.read(efolder.at().unwrap());
    let estage = erev
        .of_layer(adapters_layer)
        .next()
        .expect("ephemeral stage");
    let eprog = estage.programs().expect("ephemeral programs")[0]
        .path()
        .clone();

    let eok = eroot.join("eok.out");
    eok.write_whole(&Whole(
        "# fair-vector-results 1\n{\"id\":\"custom#1\",\"actual\":\"99\"}\n".to_owned(),
    ))
    .unwrap();
    let eok_findings = estage
        .judged(&[(eprog.clone(), eok.as_path())])
        .expect("judge ephemeral ok");
    assert!(eok_findings.is_empty(), "{eok_findings:?}");

    let ebad = eroot.join("ebad.out");
    ebad.write_whole(&Whole(
        "# fair-vector-results 1\n{\"id\":\"custom#1\",\"actual\":\"10\"}\n".to_owned(),
    ))
    .unwrap();
    let ebad_findings = erev.at().design().placed(
        estage
            .judged(&[(eprog, ebad.as_path())])
            .expect("judge ephemeral bad"),
    );
    assert_eq!(ebad_findings.len(), 1, "{ebad_findings:?}");
    assert_eq!(
        ebad_findings[0].key().code.to_string(),
        "verify.vector_mismatch"
    );
}

#[test]
fn check_boundaries_ignores_worktree_and_hidden_dirs_but_catches_real_crates() {
    let files = MemoryFiles::from_texts([
        (
            "crates/allowed/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"allowed\"\nversion = \"0.1.0\"\n[dependencies]\nrustix = \"1\"\n",
        ),
        (
            "crates/allowed/src/lib.rs".parse::<RepoPath>().unwrap(),
            "pub fn ok() { let _ = TiedParts::new(); }\n",
        ),
        // Untracked worktree / hidden directories that must be ignored completely.
        (
            ".claude/worktrees/fair-xyz/crates/bad/Cargo.toml"
                .parse::<RepoPath>()
                .unwrap(),
            "[package]\nname = \"wt-bad\"\nversion = \"0.1.0\"\n[dependencies]\nrustix = \"1\"\n",
        ),
        (
            ".claude/worktrees/fair-xyz/crates/bad/src/violator.rs"
                .parse::<RepoPath>()
                .unwrap(),
            "pub fn sneaky() { let _ = fair_ties::TiedParts::new(); }\n",
        ),
        (
            "nested/.fair/scratch/src/violator.rs"
                .parse::<RepoPath>()
                .unwrap(),
            "pub fn sneaky() { let _ = fair_ties::TiedParts::new(); }\n",
        ),
        (
            ".git/hooks/src/violator.rs".parse::<RepoPath>().unwrap(),
            "pub fn sneaky() { let _ = fair_ties::TiedParts::new(); }\n",
        ),
        // Real production crate violations that MUST still be caught.
        (
            "crates/real_bad/Cargo.toml".parse::<RepoPath>().unwrap(),
            "[package]\nname = \"real-bad\"\nversion = \"0.1.0\"\n[dependencies]\nrustix = \"1\"\n",
        ),
        (
            "crates/real_bad/src/violator.rs"
                .parse::<RepoPath>()
                .unwrap(),
            "pub fn sneaky() { let _ = fair_ties::TiedParts::new(); }\n",
        ),
    ]);
    let files_arc: Arc<dyn Files + Send + Sync> = Arc::new(files);
    #[expect(
        clippy::disallowed_methods,
        reason = "integration test owns the revision it reads"
    )]
    let reading = CodeFiles::new(Arc::clone(&files_arc));
    let rules = parse_boundaries(
        "# fair-boundaries 1\n\
         tied_parts_new\tlanguage.ties\tTiedParts::new\tcrates/allowed/src/\tOnly allowed constructs TiedParts\n\
         dep_rustix\tfoundation.os\tdep:rustix\tcrates/allowed/\tOnly allowed names rustix\n",
    )
    .unwrap();
    let verdicts = check_boundaries(&*files_arc, &reading, &rules).unwrap();
    assert_eq!(verdicts.len(), 2, "{verdicts:?}");
    let texts: Vec<String> = verdicts.iter().map(ToString::to_string).collect();
    assert!(
        texts
            .iter()
            .any(|t| t.contains("crates/real_bad/src/violator.rs")),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("package `real_bad`")),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .all(|t| !t.contains(".claude") && !t.contains(".fair") && !t.contains(".git")),
        "{texts:?}"
    );
}

fn write_inherent_op_oracle_fixture(
    root: &std::path::Path,
) -> (fair_layer::engine::InUse, fair_project::Opening) {
    use std::time::Duration;

    use fair_form::Whole;
    use fair_layer::Target as _;
    use fair_layer::engine::InUse;
    use fair_os::{Disk, WholeFile as _};
    use fair_project::{EnvMark, Folder, GitCaller, Identity, Opening};
    use fair_target_verify::Verify;

    let in_use = InUse::new(Verify.kinds(), Verify.derived(), &[], &[]).unwrap();
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_VERIFY_INHERENT_OP_VECTORS_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_secs(60),
    };
    let opening = Opening::over(in_use.language().clone(), caller).unwrap();
    Disk::make_dir(&root.join("design/shared")).unwrap();
    Disk::make_dir(&root.join("design/ties")).unwrap();
    Disk::make_dir(&root.join("verify")).unwrap();
    root.join("design/project.fair")
        .write_whole(&Whole(
            "# fair 1.0\ndeliver.verify spec { path = \"../verify\", covers = { ties } }\n"
                .to_owned(),
        ))
        .unwrap();
    root.join("design/shared/types.fair")
        .write_whole(&Whole(
            "# fair\n\
             pub type NodeKey = text where length(self) = 8\n\
             pub record FileAt { deliverable: NodeKey, path: (text where self ≠ \"\") }\n"
                .to_owned(),
        ))
        .unwrap();
    root.join("design/ties/ties.fair")
        .write_whole(&Whole(
            r"# fair
use std.sets
use shared { FileAt, NodeKey }
var mut_count: int
pub enum Role = carries | tests
  pub op weight(self) → int
    | carries → 1
    | tests → 2
pub record Row { file: FileAt, role: Role }
pub record Table { rows: map[NodeKey, Row] }
  pub op empty() → Table = Table { rows = {} }
  pub op merged(self, ours: Table, theirs: Table) → list[int] = [
    length(sets.keys(self.rows)),
    length(sets.keys(ours.rows)),
    length(sets.keys(theirs.rows)),
    length(sets.keys(ours.rows) ∩ sets.keys(theirs.rows))
  ]
  op hidden_size(self) → int = length(sets.keys(self.rows))
  pub op bump(self) writes mut_count
  pub op bounded(self, hi: int) → int ∈ int where self ≥ 0 ∧ self ≤ hi
"
            .to_owned(),
        ))
        .unwrap();
    let design_dir = root.join("design");
    let raw = Folder::read(&design_dir, &opening).unwrap();
    raw.normalized().unwrap().write(&design_dir).unwrap();
    (in_use, opening)
}

#[test]
fn oracle_emits_and_checks_vectors_for_pub_inherent_ops_with_transitive_types() {
    use std::collections::BTreeSet;

    use fair_base::NodeKey;
    use fair_form::Whole;
    use fair_layer::engine::{Made as _, StatedUnit as _};
    use fair_layer::{Direction, TaskFacts, UnitKey};
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::Folder;
    use fair_target_verify::parse_vectors;

    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    let (in_use, opening) = write_inherent_op_oracle_fixture(root);
    let design_dir = root.join("design");

    let folder = Folder::read(&design_dir, &opening).unwrap();
    let at = folder.at().unwrap();
    let design = at.design();
    let file_at_key: NodeKey = design.resolve(&"shared.FileAt".parse().unwrap()).unwrap();
    let merged_key: NodeKey = design
        .resolve(&"ties.Table.merged".parse().unwrap())
        .unwrap();

    let revision = in_use.read(at);
    let oracle_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "oracle")
        .unwrap();
    let oracle_stage = revision.of_layer(oracle_layer).next().unwrap();

    let (_, units) = oracle_stage.units().unwrap();
    let vec_unit = units.get(&fair_base::fixed!(UnitKey, "vectors")).unwrap();
    let vec_reads: BTreeSet<NodeKey> = vec_unit.nodes().collect();
    assert!(vec_reads.contains(&merged_key) && vec_reads.contains(&file_at_key));

    let (transforms, needs_judgement) = oracle_stage.steps(Direction::Carry);
    assert!(!needs_judgement);
    let mut rows = revision.at().editing();
    let wrote = transforms[0]
        .run(&TaskFacts::made((&[][..], Direction::Carry)), &mut rows)
        .unwrap();
    assert!(wrote.refused().is_empty(), "refused: {:?}", wrote.refused());
    for (rel, bytes) in wrote.files() {
        let dest = root.join(rel.as_str());
        if let Some(parent) = dest.parent() {
            Disk::make_dir(parent).unwrap();
        }
        if let Some(content) = bytes {
            dest.write_whole(content).unwrap();
        }
    }
    let updated_table = rows.table().unwrap();
    root.join("design/meta/ties.tsv")
        .write_whole(&Whole::printed(&updated_table))
        .unwrap();

    let vectors_text = Disk::read::<Whole>(&root.join("verify/vectors.jsonl"))
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0;
    let specs = parse_vectors(&vectors_text).unwrap();
    assert!(specs.iter().any(|s| s.node == "ties.Table.empty"));
    assert!(
        specs
            .iter()
            .filter(|s| s.node == "ties.Table.merged")
            .count()
            >= 4
    );
    assert_eq!(
        specs
            .iter()
            .filter(|s| s.node == "ties.Role.weight")
            .count(),
        2
    );
    assert!(!specs.iter().any(|s| {
        s.node == "ties.Table.hidden_size"
            || s.node == "ties.Table.bump"
            || s.node == "ties.Table.bounded"
    }));

    let folder2 = Folder::read(&design_dir, &opening).unwrap();
    let rev2 = in_use.read(folder2.at().unwrap());
    let stated = rev2
        .of_layer(oracle_layer)
        .next()
        .unwrap()
        .findings()
        .unwrap();
    let verify_findings: Vec<String> = rev2
        .at()
        .design()
        .check(None, stated)
        .findings()
        .iter()
        .filter(|f| f.key().code.to_string().starts_with("verify."))
        .map(|f| format!("{}: {:?}", f.key().code, f))
        .collect();
    assert!(
        verify_findings.is_empty(),
        "verify findings: {verify_findings:#?}"
    );
}

fn setup_two_rule_inline_alpha_fixture(
    root: &std::path::Path,
    opening: &fair_project::Opening,
) -> fair_project::Folder {
    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};
    use fair_project::Folder;

    let project_fair = concat!(
        "# fair 1.0\n",
        "deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n",
        "deliver.verify spec { path = \"../verify\", covers = { alpha } }\n",
    );
    let design = concat!(
        "# fair\n",
        "pub const magic: int = 7\n",
        "pub fn bump(x: int) → int = x + 1\n",
        "rule r_first must then ∀ x ∈ int · bump(x) > x\n",
        "rule r_second must then ∀ x ∈ int · bump(x) = x + 1\n",
    );
    let files = [
        ("design/project.fair", project_fair),
        ("design/alpha/alpha.fair", design),
        (
            "crates/alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "crates/alpha/src/lib.rs",
            "// fair-skeleton-stub\nmod inner;\npub const MAGIC: i64 = 7;\npub use inner::Boxed;\npub fn bump(x: i64) -> i64 { let _ = inner::helper(x); todo!() }\n",
        ),
        (
            "crates/alpha/src/inner.rs",
            "// fair-skeleton-stub\npub struct Boxed { raw: i64 }\nimpl Boxed { pub fn new(v: i64) -> Self { todo!() } }\npub(crate) fn helper(v: i64) -> i64 { todo!() }\n",
        ),
        ("verify/hooks/alpha.rs", ""),
        ("verify/vectors.jsonl", ""),
        ("verify/negative.jsonl", ""),
        ("verify/obligations.jsonl", ""),
    ];
    for (rel, body) in files {
        let full = root.join(rel);
        Disk::make_dir(full.parent().unwrap()).unwrap();
        full.write_whole(&Whole(body.to_owned())).unwrap();
    }
    let design_dir = root.join("design");
    Folder::read(&design_dir, opening)
        .unwrap()
        .normalized()
        .unwrap()
        .write(&design_dir)
        .unwrap();
    Folder::read(&design_dir, opening).unwrap()
}

const TWO_RULE_BLACK_BOX_TESTS: &str = concat!(
    "#[test]\nfn const_magic() { assert_eq!(alpha::MAGIC, 7); }\n",
    "#[test]\nfn bump_increases() { assert_eq!(alpha::bump(1), 2); }\n",
    "#[test]\nfn hollow_pass() { let _ = alpha::bump; assert_eq!(2 + 2, 4); }\n",
);
const TWO_RULE_FULL_HOOK: &str = concat!(
    "#[cfg(test)]\nmod h {\n",
    "    use crate::__fair_oracle::{ops, rules};\n",
    "    #[test]\n    fn both_rules() {\n",
    "        assert_eq!(crate::bump(1), ops::bump(&Hooks, &1) as i64);\n",
    "        rules::check_rule_r_first(&1).unwrap();\n",
    "        rules::check_rule_r_second(&1).unwrap();\n",
    "        rules::assert_exercised_rules_non_vacuous();\n",
    "    }\n",
    "    struct Hooks;\n",
    "    impl crate::__fair_oracle::SpecHooks for Hooks {\n",
    "        fn bump(&self, x: &i128) -> i128 {\n",
    "            i128::from(crate::bump(i64::try_from(*x).unwrap()))\n",
    "        }\n",
    "    }\n",
    "    crate::__fair_oracle::case_tests!(Hooks);\n",
    "}\n",
);

fn write_and_judge_stage4_alpha(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    in_use: &fair_layer::engine::InUse,
    pure: &str,
    inner: &str,
    hook: &str,
) -> Vec<String> {
    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};
    use fair_project::Folder;

    for (rel, body) in [
        ("crates/alpha/tests/api.rs", pure),
        ("crates/alpha/src/inner.rs", inner),
        ("verify/hooks/alpha.rs", hook),
    ] {
        let full = root.join(rel);
        Disk::make_dir(full.parent().unwrap()).unwrap();
        full.write_whole(&Whole(body.to_owned())).unwrap();
    }
    let folder = Folder::read(&root.join("design"), opening).unwrap();
    let rev = in_use.read(folder.at().unwrap());
    let adapters_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "adapters")
        .unwrap();
    let stage = rev.of_layer(adapters_layer).next().unwrap();
    let meta = root.join("stage4.meta");
    meta.write_whole(&Whole(format!(
        "dir={}\ncompile_only=true\n",
        root.display()
    )))
    .unwrap();
    let hook_path: fair_base::RepoPath = "verify/hooks/alpha.rs".parse().unwrap();
    stage
        .judged(&[(hook_path, meta.as_path())])
        .unwrap()
        .into_iter()
        .map(|f| fair_base::Plainly(&f.into_parts().3).to_string())
        .collect()
}

#[test]
fn skeleton_anti_tautology_allows_all_passing_const_fn_and_model_only_scope() {
    use fair_form::Whole;
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::Folder;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();

    let files = [
        (
            "design/project.fair",
            concat!(
                "# fair 1.0\n",
                "deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n",
                "deliver.verify spec { path = \"../verify\", covers = { alpha } }\n",
            ),
        ),
        (
            "design/alpha/alpha.fair",
            concat!(
                "# fair\n",
                "pub fn double(x: int) → int = x + x\n",
                "rule r_model_only must then ∀ x ∈ int · x + 1 > x\n",
            ),
        ),
        (
            "crates/alpha/Cargo.toml",
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "crates/alpha/src/lib.rs",
            concat!(
                "// fair-skeleton-stub\n",
                "pub const fn double(x: i64) -> i64 { x + x }\n",
                "pub(crate) fn stub_helper() -> i64 { todo!() }\n",
            ),
        ),
        (
            "crates/alpha/tests/api.rs",
            "#[test]\nfn calls_double() { assert_eq!(alpha::double(1), 2); }\n",
        ),
        (
            "verify/hooks/alpha.rs",
            concat!(
                "#[cfg(test)]\nmod h {\n",
                "    struct Hooks;\n",
                "    impl crate::__fair_oracle::SpecHooks for Hooks {\n",
                "        fn double(&self, x: &i128) -> i128 { i128::from(crate::double(i64::try_from(*x).unwrap())) }\n",
                "    }\n",
                "    crate::__fair_oracle::case_tests!(Hooks);\n",
                "}\n",
            ),
        ),
        ("verify/vectors.jsonl", ""),
        ("verify/negative.jsonl", ""),
        ("verify/obligations.jsonl", ""),
    ];
    for (rel, body) in files {
        let full = root.join(rel);
        Disk::make_dir(full.parent().unwrap()).unwrap();
        full.write_whole(&Whole(body.to_owned())).unwrap();
    }
    let design_dir = root.join("design");
    Folder::read(&design_dir, &opening)
        .unwrap()
        .normalized()
        .unwrap()
        .write(&design_dir)
        .unwrap();

    let folder = Folder::read(&design_dir, &opening).unwrap();
    let rev = in_use.read(folder.at().unwrap());
    let adapters_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "adapters")
        .unwrap();
    let stage = rev.of_layer(adapters_layer).next().unwrap();
    let meta = root.join("stage4.meta");
    meta.write_whole(&Whole(format!(
        "dir={}\ncompile_only=true\n",
        root.display()
    )))
    .unwrap();
    let hook_path: fair_base::RepoPath = "verify/hooks/alpha.rs".parse().unwrap();
    let msgs: Vec<String> = stage
        .judged(&[(hook_path, meta.as_path())])
        .unwrap()
        .into_iter()
        .map(|f| fair_base::Plainly(&f.into_parts().3).to_string())
        .collect();
    assert!(
        !msgs.iter().any(|m| m.contains("failed to compile")),
        "all-const/model oracle hooks must compile cleanly: {msgs:?}"
    );
    assert!(
        !msgs
            .iter()
            .any(|m| m.contains("ephemeral `.fair` oracle hook test(s)")),
        "all-passing scope of const-fn and model-only cases must emit no oracle tautology finding: {msgs:?}"
    );
}

#[test]
fn partial_multi_tile_bodies_skips_skeleton_anti_tautology() {
    use fair_os::Scratch;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    let _folder = setup_two_rule_inline_alpha_fixture(root, &opening);

    // Mid-Stage 5 multi-tile partial implementation: `src/inner.rs` is implemented (no skeleton
    // marker, no `todo!()`), while `src/lib.rs` still holds `todo!()`. Passing tests for the
    // already-implemented tile must not be falsely flagged as skeleton tautologies.
    let implemented_inner = "\
pub struct Boxed { raw: i64 }
impl Boxed { pub fn new(v: i64) -> Self { Self { raw: v } } }
pub(crate) fn helper(v: i64) -> i64 { v + 1 }
#[cfg(test)]
mod tests {
    #[test]
    fn helper_works() { assert_eq!(super::helper(1), 2); }
}
";
    let partial_msgs = write_and_judge_stage4_alpha(
        root,
        &opening,
        &in_use,
        TWO_RULE_BLACK_BOX_TESTS,
        implemented_inner,
        TWO_RULE_FULL_HOOK,
    );
    assert!(
        !partial_msgs
            .iter()
            .any(|m| m.contains("passed against `todo!()` skeleton stubs")),
        "partial multi-tile implementation must not fire skeleton anti-tautology on implemented modules: {partial_msgs:?}"
    );
}

/// A crate of two ops and a fn, beside a const the fn compares with and an opaque record. The
/// statements a crate test is asked to name are the two branches of `Mode.tag`, `capped`'s body
/// and its two sides of `limit`, and `inc`'s rule; `opaque:alpha.Store` is a fact the host reads
/// from the code. Its ties table holds `rows`, each a `tests` row of a test in
/// `tests/named.rs` by its node, item and reason.
fn setup_named_alpha_fixture(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    rows: &[(&str, &str, &str)],
) -> fair_project::Folder {
    setup_named_fixture_with(root, opening, rows, ("", ""))
}

/// The named fixture with `more`'s design lines after `alpha.fair`'s and its Rust lines after
/// the crate's.
fn setup_named_fixture_with(
    root: &std::path::Path,
    opening: &fair_project::Opening,
    rows: &[(&str, &str, &str)],
    (more_design, more_rust): (&str, &str),
) -> fair_project::Folder {
    use fair_form::Whole;
    use fair_os::{Disk, WholeFile as _};
    use fair_project::Folder;
    use fair_ties::{CodeRole, Place, Recorder, Tie, TieRole};

    let design_dir = root.join("design");
    Disk::make_dir(&design_dir.join("alpha")).unwrap();
    design_dir
        .join("project.fair")
        .write_whole(&Whole(
            concat!(
                "# fair 1.0\n",
                "deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n",
                "deliver.verify spec { path = \"../verify\", covers = { alpha } }\n",
            )
            .to_owned(),
        ))
        .unwrap();
    design_dir
        .join("alpha/alpha.fair")
        .write_whole(&Whole(format!(
            "{}{more_design}",
            concat!(
                "# fair\n",
                "pub const limit: int = 3\n",
                "pub enum Mode = a | b\n",
                "  pub op tag(self) → int\n",
                "    | Mode.a → 1\n",
                "    | Mode.b → 2\n",
                "pub opaque record Store { count: int }\n",
                "  pub op inc(self, n: int) → int writes self.count\n",
                "    rule inc_pos must then self.count' = self.count + n ∧ result = self.count'\n",
                "pub fn capped(n: int) → bool = n ≤ limit\n",
            )
        )))
        .unwrap();
    Folder::read(&design_dir, opening)
        .unwrap()
        .normalized()
        .unwrap()
        .write(&design_dir)
        .unwrap();
    Disk::make_dir(&root.join("crates/alpha/src")).unwrap();
    Disk::make_dir(&root.join("crates/alpha/tests")).unwrap();
    Disk::make_dir(&root.join("verify/hooks")).unwrap();
    root.join("verify/hooks/alpha.rs")
        .write_whole(&Whole(String::new()))
        .unwrap();
    root.join("crates/alpha/Cargo.toml")
        .write_whole(&Whole(
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".to_owned(),
        ))
        .unwrap();
    root.join("crates/alpha/src/lib.rs")
        .write_whole(&Whole(format!(
            "{}{more_rust}",
            "pub const LIMIT: i64 = 3;\n\
             pub enum Mode { A, B }\n\
             impl Mode { pub fn tag(&self) -> i64 { match self { Self::A => 1, Self::B => 2 } } }\n\
             #[derive(Default)]\npub struct Store { count: i64 }\n\
             impl Store { pub fn inc(&mut self, n: i64) -> i64 { self.count += n; self.count } }\n\
             pub fn capped(n: i64) -> bool { n <= LIMIT }\n"
        )))
        .unwrap();
    root.join("crates/alpha/tests/named.rs")
        .write_whole(&Whole(NAMED_PURE_TESTS.to_owned()))
        .unwrap();
    let folder = Folder::read(&design_dir, opening).unwrap();
    let at = folder.at().unwrap();
    let design = at.design();
    let krate = (design.deliverables().iter())
        .find(|one| one.kind == fair_base::fixed!(fair_lang::KindName, "code"))
        .unwrap()
        .key;
    let mut editing = at.editing();
    for (node, item, reason) in rows {
        let tie = Tie::of(
            Some(node_key(design, node)),
            TieRole::code(CodeRole::TESTS),
            Some((krate, Some(Place::File("tests/named.rs".parse().unwrap())))),
            Some(item.parse().unwrap()),
            Recorder::Worker,
            Some(reason.parse().unwrap()),
        )
        .unwrap();
        editing.tie(tie).unwrap().unwrap();
    }
    if !rows.is_empty() {
        root.join("design/meta/ties.tsv")
            .write_whole(&editing.table().unwrap())
            .unwrap();
    }
    Folder::read(&design_dir, opening).unwrap()
}

/// The key of the node of `design` whose label ends in `label`.
fn node_key(design: &fair_lang::Design, label: &str) -> fair_base::NodeKey {
    (design.parts().iter())
        .filter_map(|part| part.as_node())
        .find(|node| node.label.to_string().ends_with(label))
        .unwrap_or_else(|| panic!("`{label}` is keyed"))
        .key
}

const NAMED_PURE_TESTS: &str = concat!(
    "use alpha::{Mode, Store, capped};\n",
    "#[test]\nfn tags_each_mode() { assert_eq!(Mode::A.tag(), 1); assert_eq!(Mode::B.tag(), 2); }\n",
    "#[test]\nfn caps_at_the_limit() { assert!(capped(3)); assert!(!capped(4)); }\n",
    "#[test]\nfn inc_adds_to_the_count() { let mut store = Store::default(); assert_eq!(store.inc(2), 2); assert_eq!(store.inc(3), 5); }\n",
);

/// The refusals of `refused` that are about the statements a crate test names.
fn about_statements(refused: &[String]) -> Vec<&String> {
    (refused.iter())
        .filter(|m| {
            m.contains("names no statement")
                || m.contains("no `tests` row names")
                || m.contains("names `")
                || m.contains("omit behavioral coverage")
        })
        .collect()
}

#[test]
fn a_stale_id_on_the_row_of_a_file_the_change_leaves_refuses_nothing() {
    use fair_form::Whole;
    use fair_os::Scratch;

    let (in_use, opening) = phase3_in_use();
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    let folder = setup_named_alpha_fixture(
        root,
        &opening,
        &[(
            "alpha.Mode.tag",
            "tags_each_mode",
            "corner_case [branch:alpha.Mode.tag@0.0 branch:alpha.Mode.tag@0.9]: each mode's tag",
        )],
    );
    let rev = in_use.read(folder.at().unwrap());
    let adapters_layer = in_use
        .layers()
        .find(|l| l.name().name().as_str() == "adapters")
        .unwrap();
    let stage = rev.of_layer(adapters_layer).next().unwrap();
    let hook_path: fair_base::RepoPath = "verify/hooks/alpha.rs".parse().unwrap();
    let mut writes = fair_base::FileWrites::new();
    writes
        .write(hook_path.clone(), &Whole("// hooks\n".to_owned()))
        .unwrap();
    let (refused, _) = accept_alpha_adapter_over(
        root,
        &folder,
        &*stage,
        &writes,
        &[hook_path],
        fair_project::StatedTies::default(),
        Some(&[]),
    );
    assert_eq!(about_statements(&refused), Vec::<&String>::new());
}
