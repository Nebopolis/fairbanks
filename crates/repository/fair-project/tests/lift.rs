//! The lift through a design folder on disk: a workspace of two crates
//! lifted into a design that passes its check, whose every row stands,
//! that a second lift leaves as it is, and that a lift after the code gains
//! an item adds that item's node alone; it states no fact of the code's
//! references or impls, and ties each method of an impl of a lifted trait to
//! its op.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;
use std::time::Duration;

use fair_base::{DesignFile, RepoDir, RepoPath};
use fair_facts::{
    CallBlock, CallFact, CallPaths, Compile, DefPath, FnBody, ItemRef, LiftCompile, LiftIndex, Pos,
};
use fair_form::{Format as _, Json, Whole};
use fair_lang::fixture;
use fair_os::{Disk, WholeFile as _};
use fair_project::{
    EnvMark, Folder, GitCaller, Identity, IndexFile, LiftKinds, LiftReach, LiftScope, Opening,
    ToolCall,
};

/// No layer, so no outline.
struct NoOutlines;

impl fair_project::Outlines for NoOutlines {
    fn outlines(
        &self,
        _: &fair_project::Folder,
        _: &std::collections::BTreeSet<fair_base::PartKey>,
    ) -> Result<Vec<fair_base::Outlined>, fair_lang::FindingWords> {
        Ok(Vec::new())
    }
}

fn opening() -> Opening {
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_PROJECT_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_mins(1),
    };
    Opening::over(fixture::kinds().unwrap(), caller).unwrap()
}

/// The language's test kinds of a crate and its workspace, which the lift declares folders of.
fn kinds() -> LiftKinds {
    LiftKinds::new(&fixture::CRATE, &fixture::TIES_ONLY, &fixture::WORKSPACE).unwrap()
}

/// The text of a file the test or the lift wrote on disk.
fn text(path: &Path) -> String {
    let Some(Whole(text)) = Disk::read::<Whole>(path).unwrap().present().unwrap() else {
        panic!("{} is text", path.display());
    };
    text
}

fn write(top: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let at = top.join(path);
        fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
        at.write_whole(&Whole((*text).to_owned())).unwrap();
    }
}

/// Lifts the workspace at the top into `design`, with the SCIP index at
/// `scip` where given, writes what the lift changes, and gives it.
fn lift(design: &Path, scip: Option<&Path>) -> BTreeMap<DesignFile, Option<String>> {
    let folder = Folder::read_or_new(design, &opening()).unwrap();
    let index = scip.map(|scip| IndexFile::Scip(scip.to_path_buf()));
    let writes = folder
        .lift(
            &LiftScope::workspace(RepoDir::TOP),
            LiftReach::Surface,
            kinds(),
            index.as_ref(),
        )
        .unwrap();
    writes.writes().write(design).unwrap();
    (writes.writes().files())
        .map(|(file, text)| (file, text.map(|text| Whole::printed(text).0)))
        .collect()
}

/// Each finding that fails the check of the design in `design`, a warning among them, its rows' findings first.
fn failing(design: &Path) -> Vec<String> {
    let folder = Folder::read(design, &opening()).unwrap();
    let at = folder.at().unwrap();
    let stated = at.findings().unwrap();
    let failing: Vec<String> = (at.design().placed(stated.clone()).iter())
        .filter(|found| found.severity().fails())
        .map(ToString::to_string)
        .collect();
    assert_eq!(failing, Vec::<String>::new(), "every row stands");
    let checked = at.design().check(stated);
    (checked.findings().iter())
        .filter(|found| found.severity().fails())
        .map(|found| format!("{} {}", found.at(), fair_base::Plainly(found.text())))
        .collect()
}

/// The rows of the table `file` of the design in `design`, each as its tab-split cells.
fn cells(design: &Path, file: &str) -> Vec<Vec<String>> {
    (text(&design.join(file)).lines())
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

/// The code item of each `carries` row of the ties table whose node has the id `id`.
fn carried_by(design: &Path, id: &str) -> Vec<String> {
    (cells(design, "meta/ties.tsv").into_iter())
        .filter(|row| row[0] == id && row[3] == "carries")
        .map(|row| row[2].clone())
        .collect()
}

/// Writes the workspace of `base`, which holds a trait, and `app`, whose type implements it, under `top`.
fn lay_out(top: &Path) {
    write(
        top,
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"base\", \"app\"]\n"),
            ("base/Cargo.toml", "[package]\nname = \"base\"\n"),
            (
                "base/src/lib.rs",
                "pub struct Path(pub u32);\npub trait Files {\n    fn read(&self, at: &Path) -> Result<Vec<u8>, std::io::Error>;\n}\npub fn root() -> Path { Path(0) }\npub fn shown() -> std::fmt::Error { std::fmt::Error }\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\n[dependencies]\nbase = { path = \"../base\" }\n",
            ),
            (
                "app/src/lib.rs",
                "pub fn open(files: &dyn base::Files) -> Option<base::Path> {\n    let _ = base::root();\n    None\n}\npub struct Walker { pub at: base::Path, count: usize }\nimpl Walker {\n    pub fn step(&mut self) -> bool { true }\n}\nimpl base::Files for Walker { fn read(&self, at: &base::Path) -> Result<Vec<u8>, std::io::Error> { Ok(Vec::new()) } }\n",
            ),
        ],
    );
}

#[test]
fn a_lift_that_adds_only_rows_is_kept_and_changes_the_ties_table_alone() {
    let top = fair_os::Scratch::new().unwrap();
    lay_out(top.path());
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    lift(&design, None);
    let app = top.path().join("app/src/lib.rs");
    let mut code = text(&app);
    code.push_str("pub struct Cache;\n");
    app.write_whole(&Whole(code)).unwrap();
    lift(&design, None);
    let mut code = text(&app);
    code.push_str("impl base::Files for Cache { fn read(&self, at: &base::Path) -> Result<Vec<u8>, std::io::Error> { Ok(Vec::new()) } }\n");
    app.write_whole(&Whole(code)).unwrap();
    let added = lift(&design, None);
    let changed: Vec<String> = added.keys().map(ToString::to_string).collect();
    assert_eq!(changed, ["meta/ties.tsv"], "a new row and no new node");
    let ids = cells(&design, "meta/ids.tsv");
    let op = ids
        .iter()
        .find(|row| row.get(1).is_some_and(|kind| kind == "op"));
    let items = carried_by(&design, &op.unwrap()[0]);
    assert!(
        items.iter().any(|item| item.starts_with("<Cache as")),
        "{items:?}"
    );
    assert!(lift(&design, None).is_empty(), "and then nothing is new");
}

#[test]
fn a_lifted_workspace_checks_ties_every_node_and_impl_method_and_lifts_again_to_nothing_new() {
    let top = fair_os::Scratch::new().unwrap();
    lay_out(top.path());
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    let written = lift(&design, None);
    assert!(written.contains_key(&DesignFile::Ties));
    let outside = text(&design.join("outside/std/std.fair"));
    assert!(
        outside.contains("pub type io_error\n") && outside.contains("pub type fmt_error\n"),
        "two outside types of one last word are two nodes: {outside}"
    );

    let ids = cells(&design, "meta/ids.tsv");
    let ops: Vec<&Vec<String>> = ids
        .iter()
        .filter(|row| row.get(1).is_some_and(|kind| kind == "op"))
        .collect();
    assert_eq!(ops.len(), 1, "one op row: {ids:?}");
    let op = ops[0][0].clone();
    let items = carried_by(&design, &op);
    assert_eq!(
        items.len(),
        2,
        "the op carries its method and the impl's: {items:?}"
    );
    assert!(items.iter().any(|item| item == "Files::read"), "{items:?}");
    assert!(
        items
            .iter()
            .any(|item| item.starts_with("<Walker as") && item.ends_with(">::read")),
        "{items:?}"
    );
    for file in ["base/base.fair", "app/app.fair"] {
        let lifted = text(&design.join(file));
        assert!(
            !lifted.contains("_refers") && !lifted.contains("provides"),
            "no fact of references or impls: {lifted}"
        );
    }

    assert_eq!(failing(&design), Vec::<String>::new());
    let tied = text(&design.join("meta/ties.tsv")).lines().count();
    assert!(tied >= 6, "a row for each item node: {tied}");

    assert!(
        lift(&design, None).is_empty(),
        "a second lift changes nothing"
    );

    let app = top.path().join("app/src/lib.rs");
    let mut code = text(&app);
    code.push_str("pub fn extra() -> u8 { println!(); 1 }\n");
    code.push_str("pub struct Mem;\nimpl base::Files for Mem { fn read(&self, at: &base::Path) -> Result<Vec<u8>, std::io::Error> { Ok(Vec::new()) } }\n");
    app.write_whole(&Whole(code)).unwrap();
    let before = text(&design.join("app/app.fair"));
    let rows = text(&design.join("meta/ties.tsv"));
    let added = lift(&design, None);
    let after = text(&design.join("app/app.fair"));
    assert!(
        after.starts_with(&before),
        "the nodes it wrote stay as they were"
    );
    assert!(after.contains("pub effect extra → int"), "{after}");
    assert!(!after.contains("one_value"), "{after}");
    let changed: Vec<String> = added.keys().map(ToString::to_string).collect();
    assert_eq!(
        changed,
        ["app/app.fair", "meta/ids.tsv", "meta/ties.tsv"],
        "no other file changes"
    );
    let now = text(&design.join("meta/ties.tsv"));
    assert!(rows.lines().all(|row| now.lines().any(|kept| kept == row)));
    let items = carried_by(&design, &op);
    assert_eq!(
        items.len(),
        3,
        "a third impl method carries the op: {items:?}"
    );
    assert!(
        items.iter().any(|item| item.starts_with("<Mem as")),
        "a trait lifted earlier is reached through its method's row: {items:?}"
    );
}

#[test]
fn the_ties_views_show_the_line_of_each_item_a_row_names() {
    let top = fair_os::Scratch::new().unwrap();
    lay_out(top.path());
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    lift(&design, None);
    write(
        top.path(),
        &[(
            "app/src/jobs.py",
            "import os\n\nclass Job:\n    def run(self):\n        pass\n",
        )],
    );
    // A row of the lifted node of `open` names a method of a Python file.
    let ids = cells(&design, "meta/ids.tsv");
    let node = ids
        .iter()
        .find(|row| row.get(4).is_some_and(|name| name == "open"))
        .expect("open node in ids.tsv")[0]
        .clone();
    let table = design.join("meta/ties.tsv");
    let mut rows: Vec<String> = text(&table).lines().map(str::to_owned).collect();
    let krate = rows
        .iter()
        .find_map(|row| {
            let mut cols = row.split('\t');
            (cols.next() == Some(node.as_str()))
                .then(|| cols.next()?.split(':').next())
                .flatten()
        })
        .expect("open tie in ties.tsv")
        .to_owned();
    rows.push(format!(
        "{node}\t{krate}:src/jobs.py\tJob.run\tcarries\thost"
    ));
    rows.push(format!(
        "{node}\t{krate}:src/jobs.py\tJob.gone\tcarries\thost"
    ));
    rows.sort();
    table.write_whole(&Whole(rows.join("\n") + "\n")).unwrap();

    let folder = Folder::read(&design, &opening()).unwrap();
    let ask = |json: &str| {
        let Json(call) = Json::<ToolCall>::read_bytes(json.as_bytes()).unwrap();
        folder
            .answer(&opening(), &call, false, &NoOutlines)
            .unwrap()
            .to_string()
    };
    let ties = ask(&format!(r#"{{"op":"ties","node":"{node}"}}"#));
    let lines: Vec<&str> = ties.lines().collect();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("line 1: ") && line.ends_with("open\tcarries\thost")),
        "{ties}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("line 4: ") && line.ends_with("Job.run\tcarries\thost")),
        "{ties}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.ends_with("Job.gone\tcarries\thost")),
        "{ties}"
    );

    let code_ties = ask(&format!(
        r#"{{"op":"code_ties","file":"{krate}:src/jobs.py"}}"#
    ));
    assert!(
        code_ties.contains("Job.run") && code_ties.contains("line 4: "),
        "{code_ties}"
    );

    let trace = ask(&format!(r#"{{"op":"trace","node":"{node}"}}"#));
    let step = |line: &str, item: &str| {
        trace.lines().any(|step| {
            step.contains("ties")
                && step.contains(&format!("{line}: carries"))
                && step.contains(item)
        })
    };
    assert!(step("line 4", "src/jobs.py Job.run"), "{trace}");
    assert!(step("line 1", "src/lib.rs open"), "{trace}");

    // A standing item of a Python file states its name and line, never "the file", and the path to open.
    let facts = ask(&format!(r#"{{"op":"facts","node":"{node}"}}"#));
    assert!(
        facts.contains("src/jobs.py Job.run (app/src/jobs.py:4): item Job.run at line 4"),
        "{facts}"
    );
}

/// The bytes of a SCIP index of `src` holding one occurrence of each `(line, column, symbol, definition)`.
fn index(src: &str, occurrences: &[(i32, i32, &str, bool)]) -> Vec<u8> {
    use protobuf::Message as _;
    use scip::types::{Document, Index, Occurrence, SymbolRole};
    let occurrences = (occurrences.iter())
        .map(|(line, column, symbol, definition)| Occurrence {
            range: vec![*line, *column, column + 1],
            symbol: format!("rust-analyzer cargo app 0.1.0 {symbol}"),
            symbol_roles: if *definition {
                SymbolRole::Definition as i32
            } else {
                0
            },
            ..Occurrence::default()
        })
        .collect();
    let document = Document {
        relative_path: src.to_owned(),
        occurrences,
        ..Document::default()
    };
    let index = Index {
        documents: vec![document],
        ..Index::default()
    };
    index.write_to_bytes().unwrap()
}

#[test]
fn a_lift_with_a_scip_index_states_referenced_effects_as_may_call_with_no_do() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "pub struct Walker {\n    pub at: u32,\n}\nimpl Walker {\n    pub fn step(&mut self) -> bool {\n        self.turn()\n    }\n    fn turn(&mut self) -> bool {\n        self.done()\n    }\n    pub fn done(&self) -> bool { println!();\n        self.at > 0\n    }\n}\npub fn ping(n: u32) -> u32 {\n    pong(n)\n}\npub fn pong(n: u32) -> u32 { println!();\n    if n == 0 { 0 } else { ping(n - 1) }\n}\n",
            ),
        ],
    );
    let scip = top.path().join("index.scip");
    let written = index(
        "app/src/lib.rs",
        &[
            (4, 11, "Walker#step().", true),
            (5, 13, "Walker#turn().", false),
            (7, 7, "Walker#turn().", true),
            (8, 13, "Walker#done().", false),
            (10, 11, "Walker#done().", true),
            (14, 7, "ping().", true),
            (15, 4, "pong().", false),
            (17, 7, "pong().", true),
            (18, 27, "ping().", false),
        ],
    );
    scip.copy_whole(&mut written.as_slice()).unwrap();

    let (plain, design) = (top.path().join("plain"), top.path().join("design"));
    fair_os::Disk::make_dir(&plain).unwrap();
    fair_os::Disk::make_dir(&design).unwrap();
    lift(&plain, None);
    let app = text(&plain.join("app/app.fair"));
    assert!(!app.contains(" do "), "{app}");
    assert!(
        !app.contains("calls_unread"),
        "a lift with no call index writes no calls_unread prose fact: {app}"
    );

    lift(&design, Some(&scip));
    let app = text(&design.join("app/app.fair"));
    assert!(
        !app.contains(" do "),
        "a SCIP index alone writes no `do`: {app}"
    );
    assert!(
        app.contains("fn walker_step_may_call_when → bool = ? interim true")
            && app.contains(
                "rule walker_step_may_call must when walker_step_may_call_when then walker_done"
            ),
        "a call through a function of no node is stated as a guarded hole rule: {app}"
    );
    assert!(
        app.contains("rule ping_may_call must when ping_may_call_when then pong")
            && !app.contains("rule pong_may_call"),
        "mutually referenced effects keep one direction and drop the cycle-closing edge: {app}"
    );
    assert!(!app.contains("calls_unread"), "{app}");
    assert_eq!(failing(&design), Vec::<String>::new());
}

/// The function `path` of the crate `krate`, in its file `file` under `src/`, whose name starts at `line` and `col`, each from 1.
fn function(krate: &str, file: &str, path: &str, line: u32, col: u32) -> ItemRef {
    ItemRef::Repository {
        krate: krate.parse().unwrap(),
        path: DefPath::from(path),
        at: Pos {
            file: format!("{krate}/src/{file}").parse::<RepoPath>().unwrap(),
            line: NonZeroU32::new(line).unwrap(),
            col: NonZeroU32::new(col).unwrap(),
        },
    }
}

/// A call of `to` the body makes on `paths`, as it makes every call of `to`.
fn call(to: ItemRef, paths: CallPaths, tried: bool) -> CallFact {
    CallFact {
        to,
        trait_item: None,
        paths,
        callee_paths: paths,
        tried,
        takes_self: false,
        args: Vec::new(),
    }
}

#[test]
fn a_lift_with_the_rustc_index_states_a_call_after_a_question_mark_in_its_rule_on_ok() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"base\", \"app\"]\n"),
            ("base/Cargo.toml", "[package]\nname = \"base\"\n"),
            (
                "base/src/lib.rs",
                "pub fn check(n: u32) -> Result<u32, std::fmt::Error> {\n    println!();\n    Ok(n)\n}\npub fn save(n: u32) -> Result<u32, std::fmt::Error> {\n    println!();\n    Ok(n)\n}\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\n[dependencies]\nbase = { path = \"../base\" }\n",
            ),
            (
                "app/src/lib.rs",
                "pub fn load(base: u32) -> Result<u32, std::fmt::Error> {\n    base::check(base)?;\n    base::save(base)\n}\n",
            ),
        ],
    );
    let load = FnBody {
        owner: function("app", "lib.rs", "load", 1, 8),
        calls: vec![
            call(
                function("base", "lib.rs", "check", 1, 8),
                CallPaths::Always,
                true,
            ),
            call(
                function("base", "lib.rs", "save", 4, 8),
                CallPaths::UnlessReturned,
                false,
            ),
        ],
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let check = FnBody {
        owner: function("base", "lib.rs", "check", 1, 8),
        calls: Vec::new(),
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let index = LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: vec![load, check],
            paths: Vec::new(),
        }],
    };
    let file = top.path().join("index.lift");
    file.write_whole(&index).unwrap();

    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    let folder = Folder::read_or_new(&design, &opening()).unwrap();
    let writes = folder
        .lift(
            &LiftScope::workspace(RepoDir::TOP),
            LiftReach::Surface,
            kinds(),
            Some(&IndexFile::Rustc(file)),
        )
        .unwrap();
    writes.writes().write(&design).unwrap();
    let app = text(&design.join("app/app.fair"));
    assert!(
        app.contains("load(base_: int)"),
        "a parameter named as a top folder hides no call: {app}"
    );
    assert!(
        app.contains("rule load_calls must then base.check\n") && !app.contains(" do "),
        "a call made only at times leaves no `do`: {app}"
    );
    assert!(
        app.contains("rule load_calls_when_ok must then result is ok ⇒ base.save"),
        "the call a `?` may return before: {app}"
    );
    assert!(!app.contains("load_may_call"), "{app}");
    let base = text(&design.join("base/base.fair"));
    assert!(
        !base.contains("calls_unread"),
        "unread compiler bodies write no prose fact: {base}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
}

/// Lifts the workspace at the top into `design` as far in as `reach` says, with the rustc index at `index` where given, writes what the lift changes, and gives whether it changed anything.
fn lift_reaching(design: &Path, reach: LiftReach, index: Option<&Path>) -> bool {
    let folder = Folder::read_or_new(design, &opening()).unwrap();
    let index = index.map(|index| IndexFile::Rustc(index.to_path_buf()));
    let writes = folder
        .lift(
            &LiftScope::workspace(RepoDir::TOP),
            reach,
            kinds(),
            index.as_ref(),
        )
        .unwrap();
    writes.writes().write(design).unwrap();
    !writes.writes().is_empty()
}

#[test]
fn a_lift_inside_a_crate_writes_its_private_items_unexported_with_the_calls_between_them() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "mod store;\npub struct Sym(pub u32);\npub fn open(n: u32) -> Sym {\n    Sym(store::keep(n))\n}\n",
            ),
            (
                "app/src/store.rs",
                "pub(crate) struct Sym {\n    at: u32,\n}\npub(crate) fn keep(n: u32) -> u32 {\n    held(&Sym { at: n })\n}\nfn held(sym: &Sym) -> u32 {\n    println!();\n    sym.at\n}\n",
            ),
        ],
    );
    let body = |owner: ItemRef, calls: Vec<CallFact>| FnBody {
        owner,
        calls,
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let open = function("app", "lib.rs", "open", 3, 8);
    let keep = function("app", "store.rs", "store::keep", 4, 15);
    let held = function("app", "store.rs", "store::held", 7, 4);
    let index = LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: vec![
                body(
                    open.clone(),
                    vec![call(keep.clone(), CallPaths::Always, false)],
                ),
                body(keep, vec![call(held.clone(), CallPaths::Always, false)]),
                body(held, Vec::new()),
            ],
            paths: Vec::new(),
        }],
    };
    let file = top.path().join("index.lift");
    file.write_whole(&index).unwrap();

    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Inside, Some(&file)));
    let app = text(&design.join("app/app.fair"));
    assert!(app.contains("pub record sym { p0: int }"), "{app}");
    assert!(
        app.contains("pub effect open(n: int) → sym do keep"),
        "{app}"
    );
    let store = text(&design.join("app/store.fair"));
    let starts = |head: &str| store.lines().any(|line| line.starts_with(head));
    assert!(starts("record store_sym { at: int }"), "{store}");
    assert!(starts("effect keep(n: int) → int do held"), "{store}");
    assert!(starts("effect held("), "{store}");
    assert!(!starts("pub "), "{store}");
    assert_eq!(failing(&design), Vec::<String>::new());
    assert!(
        !lift_reaching(&design, LiftReach::Inside, Some(&file)),
        "a second lift changes nothing"
    );
}

#[test]
fn a_lift_inside_keeps_a_type_a_public_signature_names_exported_though_its_module_is_private() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "mod hidden;\npub fn make() -> hidden::Hid {\n    hidden::Hid(0)\n}\n",
            ),
            (
                "app/src/hidden.rs",
                "pub struct Hid(pub u32);\nfn local() -> u32 {\n    println!();\n    1\n}\n",
            ),
        ],
    );
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Inside, None));
    let hidden = text(&design.join("app/hidden.fair"));
    let starts = |head: &str| hidden.lines().any(|line| line.starts_with(head));
    assert!(starts("pub record hid"), "{hidden}");
    assert!(starts("effect local"), "{hidden}");
    assert_eq!(failing(&design), Vec::<String>::new());
}

#[test]
fn a_lift_inside_gives_each_method_the_generics_of_its_own_impl_when_two_impls_share_a_type() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "pub(crate) struct Miss;\npub(crate) enum Res<T = u8, M = Miss> {\n    Is(T),\n    Missed(M),\n}\nimpl<T, M> Res<T, M> {\n    fn is(self) -> Option<T> {\n        None\n    }\n}\nimpl<T> Res<T> {\n    fn broken(why: T) -> u8 {\n        1\n    }\n}\n",
            ),
        ],
    );
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Inside, None));
    let app = text(&design.join("app/app.fair"));
    let starts = |head: &str| app.lines().any(|line| line.starts_with(head));
    assert!(starts("fn res_is[T, M](own: res[T, M])"), "{app}");
    assert!(starts("fn res_broken[T]("), "{app}");
    assert_eq!(failing(&design), Vec::<String>::new());
}

#[test]
fn a_lift_inside_writes_no_node_for_a_test_module_file_nor_a_build_script_or_example() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "pub fn open() -> u8 {\n    1\n}\n#[cfg(test)]\nmod tests;\n",
            ),
            (
                "app/src/tests.rs",
                "mod nested;\nfn in_tests() -> u8 {\n    2\n}\n",
            ),
            (
                "app/src/tests/nested.rs",
                "fn in_nested() -> u8 {\n    3\n}\n",
            ),
            (
                "app/build.rs",
                "fn main() {}\nfn in_build() -> u8 {\n    4\n}\n",
            ),
            (
                "app/examples/demo.rs",
                "fn main() {}\nfn in_demo() -> u8 {\n    5\n}\n",
            ),
        ],
    );
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Inside, None));
    let app = text(&design.join("app/app.fair"));
    assert!(app.contains("pub fn open"), "{app}");
    for left_out in ["in_tests", "in_nested", "in_build", "in_demo"] {
        assert!(!app.contains(left_out), "{left_out}: {app}");
    }
    assert_eq!(failing(&design), Vec::<String>::new());
}

#[test]
fn a_lift_ties_one_impl_written_twice_under_cfg_arms_once() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"base\", \"app\"]\n"),
            ("base/Cargo.toml", "[package]\nname = \"base\"\n"),
            (
                "base/src/lib.rs",
                "pub struct Path(pub u32);\npub trait Files {\n    fn read(&self, at: &Path) -> Result<Vec<u8>, std::io::Error>;\n}\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\n[dependencies]\nbase = { path = \"../base\" }\n",
            ),
            (
                "app/src/lib.rs",
                "pub struct Walker;\n#[cfg(unix)]\nimpl base::Files for Walker {\n    fn read(&self, at: &base::Path) -> Result<Vec<u8>, std::io::Error> { Ok(Vec::new()) }\n}\n#[cfg(not(unix))]\nimpl base::Files for Walker {\n    fn read(&self, at: &base::Path) -> Result<Vec<u8>, std::io::Error> { Ok(Vec::new()) }\n}\n",
            ),
        ],
    );
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    lift(&design, None);
    let ids = cells(&design, "meta/ids.tsv");
    let op = ids
        .iter()
        .find(|row| row.get(1).is_some_and(|kind| kind == "op"))
        .unwrap()[0]
        .clone();
    let items = carried_by(&design, &op);
    assert_eq!(
        items.len(),
        2,
        "one row for the trait method and one for the duplicated cfg impl: {items:?}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
    assert!(lift(&design, None).is_empty(), "second lift adds nothing");
}

#[test]
fn a_lift_replaces_a_fallen_impl_method_row_without_leaving_a_stale_row() {
    let top = fair_os::Scratch::new().unwrap();
    lay_out(top.path());
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    lift(&design, None);
    let ids = cells(&design, "meta/ids.tsv");
    let op = ids
        .iter()
        .find(|row| row.get(1).is_some_and(|kind| kind == "op"))
        .unwrap()[0]
        .clone();
    let before = carried_by(&design, &op);
    assert!(
        before
            .iter()
            .any(|item| item == "<Walker as base::Files>::read"),
        "{before:?}"
    );
    // Change the trait path spelling in `impl` so the old row stops resolving.
    let app = top.path().join("app/src/lib.rs");
    let updated = text(&app).replace(
        "impl base::Files for Walker",
        "use base::Files;\nimpl Files for Walker",
    );
    app.write_whole(&Whole(updated)).unwrap();
    let added = lift(&design, None);
    let changed: Vec<String> = added.keys().map(ToString::to_string).collect();
    assert_eq!(changed, ["meta/ties.tsv"]);
    let after = carried_by(&design, &op);
    assert!(
        after.iter().any(|item| item == "<Walker as Files>::read"),
        "fresh row written: {after:?}"
    );
    assert!(
        !after
            .iter()
            .any(|item| item == "<Walker as base::Files>::read"),
        "stale row removed: {after:?}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
    assert!(lift(&design, None).is_empty(), "second lift adds nothing");
}

#[test]
fn a_lift_lifts_associated_consts_of_plain_and_generic_impls() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "pub struct Boxed<T>(pub T);\nimpl<T> Boxed<T> {\n    pub const MAX: u32 = 10;\n    pub const EMPTY: Option<T> = None;\n    pub fn get(&self) -> &T { &self.0 }\n}\npub struct Fixed(pub u32);\nimpl Fixed {\n    pub const LIMIT: u32 = 5;\n}\n",
            ),
        ],
    );
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    lift(&design, None);
    let app = text(&design.join("app/app.fair"));
    assert!(
        app.contains("pub const fixed_limit: int = 5"),
        "plain impl const lifted as const: {app}"
    );
    assert!(
        app.contains("pub fn boxed_max[T] → int = 10"),
        "generic impl const lifted as zero-arg generic fn: {app}"
    );
    assert!(
        app.contains("pub fn boxed_empty[T] → T? ∈ T?"),
        "generic impl const referencing T lifted with T in result type: {app}"
    );
    assert!(
        !app.contains("omits_"),
        "no omits_* prose fact for generic impl consts: {app}"
    );
    assert!(
        app.contains("boxed_get"),
        "generic impl method lifted: {app}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
    assert!(lift(&design, None).is_empty(), "second lift adds nothing");
}

#[test]
fn a_lift_names_no_parameter_and_no_folder_by_a_word_of_the_language() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"input\", \"app\"]\n",
            ),
            ("input/Cargo.toml", "[package]\nname = \"input\"\n"),
            (
                "input/src/lib.rs",
                "pub fn check(n: u32) -> u32 {\n    println!();\n    n\n}\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\n[dependencies]\ninput = { path = \"../input\" }\n",
            ),
            (
                "app/src/lib.rs",
                "pub fn run(input: u32) -> u32 {\n    input::check(input)\n}\n",
            ),
        ],
    );
    let run = FnBody {
        owner: function("app", "lib.rs", "run", 1, 8),
        calls: vec![call(
            function("input", "lib.rs", "check", 1, 8),
            CallPaths::Always,
            false,
        )],
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let check = FnBody {
        owner: function("input", "lib.rs", "check", 1, 8),
        calls: Vec::new(),
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let index = LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: vec![run, check],
            paths: Vec::new(),
        }],
    };
    let file = top.path().join("index.lift");
    file.write_whole(&index).unwrap();
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Surface, Some(&file)));
    let app = text(&design.join("app/app.fair"));
    assert!(
        app.contains("pub effect run(input_: int) → int do input_2.check\n"),
        "neither the parameter nor the folder is named by the word `input`: {app}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
}

#[test]
fn a_lift_renames_a_parameter_named_like_a_same_folder_call_head() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "pub fn step(n: u32) -> u32 {\n    println!();\n    n\n}\npub fn run(step: u32) -> u32 {\n    step(step)\n}\n",
            ),
        ],
    );
    let step = FnBody {
        owner: function("app", "lib.rs", "step", 1, 8),
        calls: Vec::new(),
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let run = FnBody {
        owner: function("app", "lib.rs", "run", 4, 8),
        calls: vec![call(
            function("app", "lib.rs", "step", 1, 8),
            CallPaths::Always,
            false,
        )],
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let index = LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: vec![step, run],
            paths: Vec::new(),
        }],
    };
    let file = top.path().join("index.lift");
    file.write_whole(&index).unwrap();
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Surface, Some(&file)));
    let app = text(&design.join("app/app.fair"));
    assert!(
        app.contains("pub effect run(step_: int) → int do step\n"),
        "parameter renamed past same-folder call head `step`: {app}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
}

#[test]
fn a_lift_with_the_rustc_index_orders_do_calls_in_call_order_not_key_order() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "pub fn alpha() -> u8 {\n    println!();\n    1\n}\npub fn zeta() -> u8 {\n    println!();\n    2\n}\npub fn run() -> u8 {\n    zeta() + alpha()\n}\n",
            ),
        ],
    );
    let alpha = function("app", "lib.rs", "alpha", 1, 8);
    let zeta = function("app", "lib.rs", "zeta", 4, 8);
    let run = function("app", "lib.rs", "run", 7, 8);
    let index = LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: vec![
                FnBody {
                    owner: alpha.clone(),
                    calls: Vec::new(),
                    blocks: Vec::new(),
                    writes: Vec::new(),
                },
                FnBody {
                    owner: zeta.clone(),
                    calls: Vec::new(),
                    blocks: Vec::new(),
                    writes: Vec::new(),
                },
                FnBody {
                    owner: run,
                    calls: vec![
                        call(zeta, CallPaths::Always, false),
                        call(alpha, CallPaths::Always, false),
                    ],
                    blocks: vec![
                        CallBlock {
                            call: Some(0),
                            returns: false,
                            residual: false,
                            next: vec![1],
                        },
                        CallBlock {
                            call: Some(1),
                            returns: false,
                            residual: false,
                            next: vec![2],
                        },
                        CallBlock {
                            call: None,
                            returns: true,
                            residual: false,
                            next: Vec::new(),
                        },
                    ],
                    writes: Vec::new(),
                },
            ],
            paths: Vec::new(),
        }],
    };
    let file = top.path().join("index.lift");
    file.write_whole(&index).unwrap();
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Surface, Some(&file)));
    let app = text(&design.join("app/app.fair"));
    assert!(
        app.contains("pub effect run → int do zeta, alpha\n"),
        "do list follows call order, not key order: {app}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
}

/// One block of a body's CFG for test fixtures.
fn block(call: Option<u32>, returns: bool, next: &[u32]) -> CallBlock {
    CallBlock {
        call,
        returns,
        residual: false,
        next: next.to_vec(),
    }
}

#[test]
fn a_callee_called_directly_in_one_arm_and_through_a_helper_in_another_is_stated_as_made() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "pub fn op() -> u8 {\n    println!();\n    1\n}\nfn always_helper() -> u8 {\n    op()\n}\nfn maybe_helper(c: bool) -> u8 {\n    if c { op() } else { 0 }\n}\npub fn both_arms(direct: bool) -> u8 {\n    if direct { op() } else { always_helper() }\n}\npub fn one_arm_maybe(direct: bool) -> u8 {\n    if direct { op() } else { maybe_helper(direct) }\n}\n",
            ),
        ],
    );
    let op = function("app", "lib.rs", "op", 1, 8);
    let always_helper = function("app", "lib.rs", "always_helper", 4, 4);
    let maybe_helper = function("app", "lib.rs", "maybe_helper", 7, 4);
    let both_arms = function("app", "lib.rs", "both_arms", 10, 8);
    let one_arm_maybe = function("app", "lib.rs", "one_arm_maybe", 13, 8);
    let fn_body = |owner, calls, blocks| FnBody {
        owner,
        calls,
        blocks,
        writes: Vec::new(),
    };
    let two_arms = vec![
        block(None, false, &[1, 2]),
        block(Some(0), false, &[3]),
        block(Some(1), false, &[3]),
        block(None, true, &[]),
    ];
    let index = LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: vec![
                fn_body(op.clone(), Vec::new(), Vec::new()),
                fn_body(
                    always_helper.clone(),
                    vec![call(op.clone(), CallPaths::Always, false)],
                    vec![block(Some(0), false, &[1]), block(None, true, &[])],
                ),
                fn_body(
                    maybe_helper.clone(),
                    vec![call(op.clone(), CallPaths::Sometimes, false)],
                    vec![
                        block(None, false, &[1, 2]),
                        block(Some(0), false, &[2]),
                        block(None, true, &[]),
                    ],
                ),
                fn_body(
                    both_arms,
                    vec![
                        call(op.clone(), CallPaths::Sometimes, false),
                        call(always_helper, CallPaths::Sometimes, false),
                    ],
                    two_arms.clone(),
                ),
                fn_body(
                    one_arm_maybe,
                    vec![
                        call(op, CallPaths::Sometimes, false),
                        call(maybe_helper, CallPaths::Sometimes, false),
                    ],
                    two_arms,
                ),
            ],
            paths: Vec::new(),
        }],
    };
    let file = top.path().join("index.lift");
    file.write_whole(&index).unwrap();
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Surface, Some(&file)));
    let app = text(&design.join("app/app.fair"));
    assert!(
        app.contains("pub effect both_arms(direct: bool) → int do `op`\n"),
        "direct arm plus always-calling helper arm is stated as made: {app}"
    );
    assert!(
        !app.contains("both_arms_may_call"),
        "no may_call rule when every path calls op: {app}"
    );
    assert!(
        app.contains("fn one_arm_maybe_may_call_when → bool = ? interim true")
            && app.contains(
                "rule one_arm_maybe_may_call must when one_arm_maybe_may_call_when then `op`"
            ),
        "helper that only sometimes calls op gets a guarded hole rule: {app}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
}

#[test]
fn a_relift_inside_exports_a_type_named_only_by_a_tied_surface_node() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
            (
                "app/src/lib.rs",
                "mod hidden;\npub fn make() -> hidden::Hid {\n    hidden::Hid { n: 0 }\n}\n",
            ),
            (
                "app/src/hidden.rs",
                "pub struct Hid { pub n: u32 }\nfn local() -> u32 {\n    1\n}\n",
            ),
        ],
    );
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    assert!(lift_reaching(&design, LiftReach::Surface, None));
    // Add a new type named only by the already-tied surface node `Hid`, then re-lift `--inside`.
    write(
        top.path(),
        &[(
            "app/src/hidden.rs",
            "pub struct Extra(pub u8);\npub struct Hid { pub n: u32, pub extra: Extra }\nfn local() -> u32 {\n    1\n}\n",
        )],
    );
    assert!(lift_reaching(&design, LiftReach::Inside, None));
    let hidden = text(&design.join("app/hidden.fair"));
    let starts = |head: &str| hidden.lines().any(|line| line.starts_with(head));
    assert!(
        starts("pub record extra"),
        "type named only by a tied surface node stays exported: {hidden}"
    );
    assert!(
        starts("fn local"),
        "private inside function stays unexported: {hidden}"
    );
    assert_eq!(failing(&design), Vec::<String>::new());
}

/// Lifts the one-crate workspace of `code`, which depends on `serde_json`, and gives the text
/// of its design file and the files the lift wrote.
fn lifted_app(code: &str) -> (String, Vec<String>) {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\n[dependencies]\nserde_json = \"1\"\n",
            ),
            ("app/src/lib.rs", code),
        ],
    );
    let design = top.path().join("design");
    fair_os::Disk::make_dir(&design).unwrap();
    let written = lift(&design, None);
    assert_eq!(failing(&design), Vec::<String>::new());
    let files = written.keys().map(ToString::to_string).collect();
    (text(&design.join("app/app.fair")), files)
}

/// A one-crate workspace that depends on `serde_json`, and its design, which each lift of new code adds to.
struct App {
    top: fair_os::Scratch,
}

impl App {
    fn new() -> App {
        let top = fair_os::Scratch::new().unwrap();
        write(
            top.path(),
            &[
                ("Cargo.toml", "[workspace]\nmembers = [\"app\"]\n"),
                (
                    "app/Cargo.toml",
                    "[package]\nname = \"app\"\n[dependencies]\nserde_json = \"1\"\n",
                ),
            ],
        );
        App { top }
    }

    /// Writes `code` as the crate's root file, lifts it with the rustc index of `bodies` where given, holds the design to its check, and gives what the lift says it left out.
    fn lift(&self, code: &str, bodies: Option<Vec<FnBody>>) -> Vec<String> {
        write(self.top.path(), &[("app/src/lib.rs", code)]);
        let index = bodies.map(|bodies| {
            let file = self.top.path().join("index.lift");
            let index = LiftIndex {
                compiles: vec![LiftCompile {
                    compile: Compile::Prod,
                    names: Vec::new(),
                    implements: Vec::new(),
                    impls: Vec::new(),
                    bodies,
                    paths: Vec::new(),
                }],
            };
            file.write_whole(&index).unwrap();
            IndexFile::Rustc(file)
        });
        let design = self.top.path().join("design");
        let folder = Folder::read_or_new(&design, &opening()).unwrap();
        let lifted = folder
            .lift(
                &LiftScope::workspace(RepoDir::TOP),
                LiftReach::Surface,
                kinds(),
                index.as_ref(),
            )
            .unwrap();
        lifted.writes().write(&design).unwrap();
        assert_eq!(failing(&design), Vec::<String>::new());
        lifted.left_out().iter().map(ToString::to_string).collect()
    }

    /// The text of the design file `file`.
    fn design(&self, file: &str) -> String {
        text(&self.top.path().join("design").join(file))
    }
}

#[test]
fn a_lifted_record_that_states_less_than_the_code_says_so_and_passes_the_check() {
    let app = App::new();
    let code = "pub trait Files { fn read(&self, at: u32) -> bool; }\n\
         pub struct Walker { pub at: u32, pub world: u32, count: usize }\n\
         pub struct World;\n\
         pub struct Whole { pub at: u32 }\n\
         pub fn table() -> serde_json::Table<u32> { todo!() }\n";
    app.lift(code, None);
    let text = app.design("app/app.fair");
    for line in [
        "use std.world\n",
        "pub record files { etc }\n  via world.below\n",
        "pub record walker { at: int, world_2: int, etc }\n  via world.below\n",
        "pub record World {}\n",
        "pub record whole { at: int }\n",
    ] {
        assert!(text.contains(line), "{line}in {text}");
    }
    let outside = app.design("outside/serde_json/serde_json.fair");
    assert!(
        outside.contains("pub record table[T0] { etc }\n  via world.below\n"),
        "{outside}"
    );
    app.lift(&format!("{code}pub struct Later {{ at: u32 }}\n"), None);
    let text = app.design("app/app.fair");
    assert_eq!(text.matches("use std.world").count(), 1, "{text}");
    assert!(
        text.contains("pub record later { etc }\n  via world.below\n"),
        "{text}"
    );
}

#[test]
fn each_file_of_a_lift_that_marks_an_open_record_imports_the_mark() {
    let app = App::new();
    let modules = "pub struct Queue { jobs: u32 }\n";
    write(
        app.top.path(),
        &[
            ("app/src/one.rs", modules),
            ("app/src/two.rs", "pub fn two(at: u32) -> u32 { at }\n"),
        ],
    );
    app.lift("pub mod one;\npub mod two;\n", None);
    let marked = "# fair\nuse std.world\npub record queue { etc }\n  via world.below\n";
    assert_eq!(app.design("app/one.fair"), marked);
    assert!(!app.design("app/app.fair").contains("use std.world"));
    write(
        app.top.path(),
        &[(
            "app/src/two.rs",
            "pub struct Stack { jobs: u32 }\npub fn two(at: u32) -> u32 { at }\n",
        )],
    );
    app.lift("pub mod one;\npub mod two;\n", None);
    assert_eq!(app.design("app/one.fair"), marked);
    let two = app.design("app/two.fair");
    assert_eq!(two.matches("use std.world\n").count(), 1, "{two}");
}

#[test]
fn a_later_lift_names_an_outside_type_by_the_node_an_earlier_one_wrote() {
    let app = App::new();
    let mut code = "pub fn a() -> serde_json::Duration { todo!() }\n".to_owned();
    app.lift(&code, None);
    for later in ["b", "c"] {
        code += &["pub fn ", later, "() -> serde_json::Duration { todo!() }\n"].concat();
        app.lift(&code, None);
    }
    let outside = app.design("outside/serde_json/serde_json.fair");
    assert_eq!(outside.matches("pub type").count(), 1, "{outside}");
}

#[test]
fn two_outside_types_whose_paths_join_to_one_name_are_two_nodes() {
    let app = App::new();
    app.lift(
        "pub fn a() -> serde_json::a_b::C { todo!() }\n\
         pub fn b() -> serde_json::a::b::C { todo!() }\n\
         pub fn c() -> serde_json::a::b::D { todo!() }\n",
        None,
    );
    let outside = app.design("outside/serde_json/serde_json.fair");
    for line in [
        "pub type a_b__C\n",
        "pub type a__b__C\n",
        "pub type a_b_d\n",
    ] {
        assert!(outside.contains(line), "{line}in {outside}");
    }
}

#[test]
fn an_outside_type_takes_the_parameters_its_fullest_use_writes() {
    let app = App::new();
    let first = "pub fn a(from: &dyn serde_json::Load<u32>) -> u32 { 1 }\n\
         pub fn b() -> serde_json::Load<u32> { todo!() }\n\
         pub fn c() -> serde_json::Table { todo!() }\n\
         pub fn d() -> serde_json::Table<String, u8> { todo!() }\n";
    app.lift(first, None);
    let text = app.design("app/app.fair");
    for line in [
        "pub fn a(from: outside.serde_json.load[int]) → int\n",
        "pub fn d → outside.serde_json.table[text, int]\n",
    ] {
        assert!(text.contains(line), "{line}in {text}");
    }
    // The node of an earlier lift takes one parameter, so a use that writes two has a node of its own.
    let later = format!("{first}pub fn e() -> serde_json::Load<u32, u8> {{ todo!() }}\n");
    app.lift(&later, None);
    let text = app.design("app/app.fair");
    assert!(
        text.contains("pub fn e → outside.serde_json.load_2[int, int]\n"),
        "{text}"
    );
    app.lift(
        &format!("{later}pub fn f() -> serde_json::Load<u8, u8> {{ todo!() }}\n"),
        None,
    );
    let outside = app.design("outside/serde_json/serde_json.fair");
    assert_eq!(outside.matches("record load").count(), 2, "{outside}");
}

#[test]
fn names_the_design_cannot_spell_or_that_meet_take_a_number_each() {
    let app = App::new();
    app.lift(
        "pub struct Été;\n\
         pub struct Âge;\n\
         pub enum Mot { Été, Âge { é: u32, à: u32 } }\n\
         pub struct Two { pub _a: u32, pub n_a: u32 }\n\
         pub trait Lit { fn é(&self); fn à(&self, é: u32, ü: u32); }\n",
        None,
    );
    let text = app.design("app/app.fair");
    for line in [
        "pub record unnamed {}\n",
        "pub record unnamed_2 {}\n",
        "= variant | variant_2 { field: int, field_2: int }\n",
        "pub record two { n_a: int, n_a_2: int }\n",
        "input: int, input_2: int }\n",
    ] {
        assert!(text.contains(line), "{line}in {text}");
    }
}

#[test]
fn the_result_of_a_std_module_reads_as_rusts_own() {
    let app = App::new();
    app.lift(
        "pub fn check(n: u32) -> std::io::Result<()> { Ok(()) }\n\
         pub fn shown(n: u32) -> std::fmt::Result { Ok(()) }\n\
         pub fn total(n: u32) -> std::io::Result<u32> { Ok(n) }\n",
        None,
    );
    let text = app.design("app/app.fair");
    for line in [
        "pub fn check(n: int)\n",
        "pub fn shown(n: int)\n",
        "pub fn total(n: int) → outside.std.outcome[int, outside.std.io_error]\n",
    ] {
        assert!(text.contains(line), "{line}in {text}");
    }
}

#[test]
fn a_later_lift_states_the_calls_of_effects_an_earlier_one_wrote() {
    let app = App::new();
    let first = "pub fn save(n: u32) { println!(); }\npub fn keep(n: u32) { save(n); }\n";
    let body = |owner: &ItemRef, calls: &[&ItemRef]| FnBody {
        owner: owner.clone(),
        calls: (calls.iter())
            .map(|to| call((*to).clone(), CallPaths::Always, false))
            .collect(),
        blocks: Vec::new(),
        writes: Vec::new(),
    };
    let save = function("app", "lib.rs", "save", 1, 8);
    let keep = function("app", "lib.rs", "keep", 2, 8);
    let run = function("app", "lib.rs", "run", 3, 8);
    let old = || vec![body(&save, &[]), body(&keep, &[&save])];
    app.lift(first, Some(old()));
    let mut both = old();
    both.push(body(&run, &[&keep]));
    app.lift(
        &format!("{first}pub fn run(n: u32) {{ keep(n); }}\n"),
        Some(both),
    );
    let text = app.design("app/app.fair");
    assert!(
        text.contains("pub effect run(n: int) do keep\n"),
        "it calls what the design holds, and not what that calls: {text}"
    );
}

#[test]
fn a_later_lift_names_each_member_it_leaves_out_of_a_node_the_design_holds() {
    let app = App::new();
    let left_out = app.lift(
        "pub trait Files { fn read(&self); }\n\
         pub enum Mode { Slow }\n\
         pub struct Walker { pub at: u32, pub world: u32, count: u32 }\n",
        None,
    );
    assert_eq!(left_out, Vec::<String>::new());
    let gained = "pub trait Files { fn read(&self); fn write(&self); }\n\
         pub enum Mode { Slow, VeryFast }\n\
         pub struct Walker { pub at: u32, pub world: u32, pub speed: u32, count: u32 }\n";
    let left_out = app.lift(gained, None);
    assert_eq!(
        left_out,
        [
            "`app.Files` states no `write` of `Files` in app/src/lib.rs",
            "`app.mode` states no `VeryFast` of `Mode` in app/src/lib.rs",
            "`app.walker` states no `speed` of `Walker` in app/src/lib.rs",
        ]
    );
}

#[test]
fn a_workspace_scope_reads_a_package_that_is_its_own_workspace() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[package]\nname = \"app\"\n"),
            ("src/lib.rs", "pub struct Entry { pub at: u32 }\n"),
        ],
    );
    let design = top.path().join("design");
    lift(&design, None);
    let app = text(&design.join("app/app.fair"));
    assert!(app.contains("pub record entry { at: int }\n"), "{app}");
}

#[test]
fn a_lift_keeps_standard_nonzero_numbers_as_integers() {
    let (app, _) = lifted_app(
        "use std::num::NonZeroI64 as Balance;\n\
         pub struct Entry { pub total: Balance, pub line: Option<core::num::NonZeroU32> }\n",
    );
    assert!(
        app.contains("total: int") && app.contains("line: int?"),
        "{app}"
    );
}

#[test]
fn a_lift_writes_the_wire_case_and_names_that_serde_spells() {
    let (app, _) = lifted_app(
        "#[derive(Serialize)]\n#[serde(rename_all = \"kebab-case\")]\npub enum Mode { InProgress, Done }\n\
         #[derive(Serialize)]\npub enum Plain { Quiet, Loud }\n\
         #[derive(Serialize)]\n#[serde(rename_all = \"camelCase\")]\n\
         pub struct Entry { pub max_size: u32, #[serde(rename = \"timeout_secs\")] pub timeout: u32 }\n",
    );
    assert!(app.contains("use std.wire\n"), "{app}");
    for line in [
        "pub enum mode = in_progress | done\n  via wire.wire { case = kebab }\n",
        "pub enum plain = quiet | loud\n  via wire.wire { case = pascal }\n",
        "pub record entry { max_size: int, timeout: int via wire.wire_name { name = \"timeout_secs\" } }\n  via wire.wire { case = camel }\n",
    ] {
        assert!(app.contains(line), "{line}in {app}");
    }
}

#[test]
fn a_lift_names_a_renamed_variant_and_leaves_an_untagged_enum_unspelt() {
    let (app, _) = lifted_app(
        "#[derive(Serialize)]\n#[serde(rename_all = \"kebab-case\")]\n\
         pub enum Mode { InProgress, #[serde(rename = \"finished\")] Done }\n\
         #[derive(Serialize)]\n#[serde(untagged)]\npub enum Loose { Num, Text }\n",
    );
    assert!(app.contains("use std.wire\n"), "{app}");
    assert!(
        app.contains("done via wire.wire_name { name = \"finished\" }"),
        "{app}"
    );
    assert!(app.contains("via wire.wire { case = kebab }"), "{app}");
    assert_eq!(app.matches("via wire.wire").count(), 2, "{app}");
}

#[test]
fn a_lift_writes_rust_paths_as_std_paths_path_with_one_import() {
    let app = App::new();
    let code = "use std::path::{Path, PathBuf};\n\
         pub struct Config { pub root: PathBuf }\n\
         pub fn join(base: &Path) -> PathBuf { base.to_path_buf() }\n";
    app.lift(code, None);
    let text = app.design("app/app.fair");
    assert_eq!(text.matches("use std.paths\n").count(), 1, "{text}");
    for line in [
        "pub record config { root: paths.path }\n",
        "pub fn join(base: paths.path) → paths.path\n",
    ] {
        assert!(text.contains(line), "{line}in {text}");
    }
    app.lift(
        &format!("{code}pub struct Extra {{ pub target: PathBuf }}\n"),
        None,
    );
    let text = app.design("app/app.fair");
    assert_eq!(text.matches("use std.paths\n").count(), 1, "{text}");
    assert!(
        text.contains("pub record extra { target: paths.path }\n"),
        "{text}"
    );
}

#[test]
fn a_lift_omits_wire_marks_and_falls_back_from_std_paths_when_a_node_hides_their_module_name() {
    let app = App::new();
    write(
        app.top.path(),
        &[
            ("design/project.fair", "# fair 1.0\n"),
            (
                "design/app/app.fair",
                "# fair\nvia deliver.crate { path = \"../app\", ties_only = true }\n\
                 pub type wire\n\
                 pub type paths\n",
            ),
        ],
    );
    let design = app.top.path().join("design");
    Folder::read(&design, &opening())
        .unwrap()
        .normalized()
        .unwrap()
        .write(&design)
        .unwrap();
    app.lift(
        "use std::path::PathBuf;\n\
         #[derive(Serialize)]\n#[serde(rename_all = \"kebab-case\")]\n\
         pub enum Mode { InProgress, Done }\n\
         pub struct Config { pub root: PathBuf }\n",
        None,
    );
    let text = app.design("app/app.fair");
    assert!(!text.contains("use std.wire"), "{text}");
    assert!(!text.contains("via wire."), "{text}");
    assert!(!text.contains("use std.paths"), "{text}");
    assert!(!text.contains("paths.path"), "{text}");
    assert!(
        text.contains("pub enum mode = in_progress | done\n"),
        "{text}"
    );
}

#[test]
fn a_lift_writes_a_newtype_variant_over_a_struct_as_a_spread_and_any_other_one_field_variant_as_p0()
{
    let (app, _) = lifted_app(
        "#[derive(Serialize)]\npub struct Parcel { pub weight: u32, pub label: String }\n\
         #[derive(Serialize)]\npub struct Wrap<T> { pub value: T, pub at: u32 }\n\
         #[derive(Serialize)]\npub enum Delivery<T> { Sent(Parcel), Name(String), Boxed(Wrap<T>) }\n",
    );
    assert!(app.contains("sent { ...parcel }"), "{app}");
    assert!(app.contains("boxed { ...wrap[T] }"), "{app}");
    assert!(app.contains("name { p0: text }"), "{app}");
}

#[test]
fn a_lift_leaves_out_the_functions_of_a_with_module_and_imports_a_crate_a_node_names() {
    let (app, files) = lifted_app(
        "#[derive(Serialize, Deserialize)]\n\
         pub struct Settings { #[serde(with = \"size\")] pub size: u32, pub extra: serde_json::Value }\n\
         pub mod size { pub fn serialize(n: &u32) -> u32 { *n } pub fn deserialize(n: u32) -> u32 { n } }\n\
         pub fn serde_json(n: u32) -> u32 { n }\n",
    );
    assert!(!app.contains("serialize"), "{app}");
    assert!(files.iter().any(|f| f.starts_with("outside")), "{files:?}");
}

#[test]
fn a_lift_leaves_out_a_helper_of_another_module_that_a_field_names_by_a_crate_path() {
    let (app, files) = lifted_app(
        "#[derive(Deserialize)]\n\
         pub struct Settings { #[serde(deserialize_with = \"crate::codec::parse_size\")] pub size: u32 }\n\
         pub mod codec { pub fn parse_size(text: &str) -> u32 { text.len() as u32 } }\n",
    );
    assert!(app.contains("pub record settings { size: int }\n"), "{app}");
    assert!(!app.contains("parse_size"), "{app}");
    assert!(!files.iter().any(|f| f.starts_with("outside")), "{files:?}");
}

#[test]
fn a_lift_writes_a_function_that_only_gives_its_result_as_a_fn_and_one_that_acts_as_an_effect() {
    let (app, files) = lifted_app(
        "use std::fs as f;\n\
         pub fn check(n: u32) -> Result<(), String> { if n == 0 { Err(String::new()) } else { Ok(()) } }\n\
         pub fn double(n: u32) -> u32 { n * 2 }\n\
         pub fn save(text: &str) { std::fs::write(\"out\", text).unwrap(); }\n\
         pub fn save_twice(text: &str) { save(text); save(text); }\n\
         pub fn aliased(text: &str) { f::write(\"out\", text).unwrap(); }\n\
         pub fn ping(n: u32) -> u32 { if n == 0 { save(\"x\"); 0 } else { pong(n - 1) } }\n\
         pub fn pong(n: u32) -> u32 { ping(n) }\n\
         pub fn push_all(out: &mut Vec<u32>, n: u32) { out.push(n); }\n\
         pub fn collect(n: u32) -> Vec<u32> { let mut v = Vec::new(); push_all(&mut v, n); v }\n\
         pub fn version() -> &'static str { env!(\"PKG_VERSION\") }\n\
         #[derive(Deserialize)]\npub struct Settings { #[serde(deserialize_with = \"parse_size\")] pub size: u32 }\n\
         pub fn parse_size(text: &str) -> u32 { text.len() as u32 }\n",
    );
    for line in [
        "pub fn check(n: int)\n",
        "pub fn double(n: int) → int\n",
        "pub effect save(text: text)\n",
        "pub effect save_twice(text: text)\n",
        "pub effect aliased(text: text)\n",
        "pub effect ping(n: int) → int\n",
        "pub effect pong(n: int) → int\n",
        "pub effect push_all(",
        "pub fn collect(n: int)",
        "pub fn version → text\n",
        "pub record settings { size: int }\n",
    ] {
        assert!(app.contains(line), "{line}in {app}");
    }
    assert!(!app.contains("parse_size"), "{app}");
    let outside: Vec<&String> = files.iter().filter(|f| f.starts_with("outside")).collect();
    assert_eq!(outside, Vec::<&String>::new(), "no outside folder");
}
