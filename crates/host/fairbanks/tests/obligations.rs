//! `design obligations --deliverable` as a person runs it: each statement of a code
//! deliverable's set with its class and what it names, and with `--fates` each statement with
//! its fate, and the totals by fate.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

/// The longest a run of the binary takes.
const BOUND: Duration = Duration::from_secs(120);

/// `negated`, which the oracle holds; `unbounded`, which does not lower; and a rule over a
/// private const, which is of the design alone.
const ALPHA: &str = "# fair
pub fn negated(x: int) → int = 0 - x
pub fn unbounded(n: int) → bool = ∃ m ∈ int · m > n

const least: int = 1
rule r_least_positive must then least > 0
";

/// Writes `text` whole at `path`.
fn write(path: &Path, text: &str) {
    path.write_whole(&Whole(text.to_owned())).unwrap();
}

/// What a run printed on stdout, what it printed in all, and whether it passed.
fn run(args: &[&str], dir: &Path) -> (bool, String, String) {
    let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    run.args(args).current_dir(dir);
    let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
    let out = ran.printed().out().to_string();
    let all = format!("{out}{}", ran.printed().err());
    (ran.succeeded(), out, all)
}

/// The project file of the code deliverable `alpha` and a `deliver.verify` that covers it.
const VERIFIED: &str = "# fair 1.0\n\
     deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n\
     deliver.verify spec { path = \"../verify\", covers = { alpha } }\n";

#[test]
fn changing_verify_scopes_assigns_the_same_ten_rules() {
    use std::fmt::Write as _;

    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    Disk::make_dir(&top.join("design/alpha")).unwrap();
    let mut alpha = String::from("# fair\n");
    for i in 0..10 {
        writeln!(alpha, "pub fn value_{i}(b: bool) → bool").unwrap();
        writeln!(
            alpha,
            "pub rule r_case_{i} must then ∀ b ∈ bool · value_{i}(b) = b"
        )
        .unwrap();
    }
    write(&top.join("design/alpha/alpha.fair"), &alpha);
    let rules = |range: std::ops::Range<usize>| {
        range
            .map(|i| format!("alpha.r_case_{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for (scopes, assigned) in [
        (vec![rules(0..9)], 9),
        (vec![String::from("alpha")], 10),
        (vec![rules(0..5), rules(5..10)], 10),
        (vec![rules(0..7), rules(4..10)], 10),
        (vec![], 0),
    ] {
        let mut project = String::from(
            "# fair 1.0\ndeliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n",
        );
        for (i, scope) in scopes.iter().enumerate() {
            writeln!(
                project,
                "deliver.verify spec_{i} {{ path = \"../verify_{i}\", covers = {{ {scope} }} }}"
            )
            .unwrap();
        }
        write(&top.join("design/project.fair"), &project);
        let (formatted, _, printed) = run(&["design", "fmt", "design"], top);
        assert!(formatted, "{printed}");
        let args = ["design", "obligations", "design", "--deliverable", "alpha"];
        let (passed, out, printed) = run(&args, top);
        assert!(passed, "{printed}");
        for i in 0..10 {
            let id = format!("rule:alpha.r_case_{i}");
            let mut rows = out
                .lines()
                .filter(|line| line.starts_with(&format!("{id}\t")));
            let row = rows
                .next()
                .unwrap_or_else(|| panic!("missing {id}:\n{out}"));
            assert!(
                rows.next().is_none() && row.contains("\tsurface\t"),
                "{out}"
            );
            assert_eq!(
                out.contains(&format!("uncovered\t{id}\tno verification scope")),
                i >= assigned,
                "{out}"
            );
        }
        let status = if assigned == 10 { "matched" } else { "failed" };
        assert!(
            out.contains(&format!(
                "agreement\t{status}\t10 required\t{assigned} assigned"
            )),
            "{out}"
        );
    }
}

#[test]
fn an_explicit_adapter_and_an_automatic_scope_leave_their_shared_helper_unassigned() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    Disk::make_dir(&top.join("design/alpha")).unwrap();
    write(
        &top.join("design/project.fair"),
        "# fair 1.0
deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }
deliver.code linked_pkg { path = \"../crates/linked\", ties_only = true, covers = { alpha } }
deliver.verify left { path = \"../.fair/left\", ephemeral = true, covers = { alpha.r_left }, adapters = { \"run.sh\" } }
deliver.verify right { path = \"../right\", covers = { alpha.r_right } }
",
    );
    write(
        &top.join("design/alpha/alpha.fair"),
        "# fair
fn invert(b: int) → int = 0 - b
pub fn left(b: int) → int
pub fn right(b: int) → int
pub rule r_left must then ∀ b ∈ int · left(b) = invert(b)
pub rule r_right must then ∀ b ∈ int · right(b) = invert(b)
",
    );
    let (formatted, _, printed) = run(&["design", "fmt", "design"], top);
    assert!(formatted, "{printed}");
    let report = |name| {
        let (passed, out, printed) = run(
            &[
                "design",
                "obligations",
                "design",
                "--deliverable",
                name,
                "--json",
            ],
            top,
        );
        assert!(passed, "{printed}");
        out
    };
    let alpha = report("alpha");
    assert!(
        alpha.contains(r#""status":"failed","required":3,"assigned":2"#),
        "{alpha}"
    );
    assert!(alpha.contains(r#""adapters":["run.sh"]"#), "{alpha}");
    assert!(
        alpha.contains(r#""branch:alpha.invert":{"node":""#),
        "{alpha}"
    );
    assert_eq!(alpha.matches(r#""scopes":[]"#).count(), 1, "{alpha}");
    assert_eq!(alpha.matches(r#""class":"private""#).count(), 3, "{alpha}");
    let linked = report("linked");
    assert!(
        linked.contains(r#""status":"ties_only","required":0"#),
        "{linked}"
    );
    assert!(!linked.contains("alpha.invert"), "{linked}");
}

#[test]
fn obligations_of_a_deliverable_print_each_statement_with_its_class_and_what_it_names() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    Disk::make_dir(&top.join("design/alpha")).unwrap();
    write(&top.join("design/project.fair"), VERIFIED);
    write(&top.join("design/alpha/alpha.fair"), ALPHA);
    let (formatted, _, printed) = run(&["design", "fmt", "design"], top);
    assert!(formatted, "design fmt:\n{printed}");

    let (passed, out, printed) = run(
        &["design", "obligations", "design", "--deliverable", "alpha"],
        top,
    );
    assert!(passed, "{printed}");
    let row = |id: &str| {
        (out.lines())
            .find(|line| line.starts_with(&format!("{id}\t")))
            .unwrap_or_else(|| panic!("a row for `{id}`:\n{out}"))
            .to_owned()
    };
    assert!(
        row("branch:alpha.negated").ends_with("\tsurface\tcarried: alpha.negated"),
        "{out}"
    );
    assert!(
        row("rule:alpha.r_least_positive").ends_with("\tdesign\tvalue: alpha.least"),
        "{out}"
    );
    assert_eq!(
        out.lines().last(),
        Some("summary: 5 statements: 2 surface, 0 private, 3 design"),
        "the last line counts the classes:\n{out}"
    );

    let (passed, out, printed) = run(
        &[
            "design",
            "obligations",
            "design",
            "--deliverable",
            "alpha",
            "--json",
        ],
        top,
    );
    assert!(passed, "--json:\n{printed}");
    assert!(
        out.contains(r#""id":"branch:alpha.negated","#)
            && out.contains(
                r#""class":"surface","names":[{"path":"alpha.negated","standing":"carried"}]"#
            ),
        "--json prints each statement's class and names:\n{out}"
    );
}

#[test]
fn the_design_check_names_a_crate_no_verify_covers_once_with_its_count() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    Disk::make_dir(&top.join("design/alpha")).unwrap();
    write(
        &top.join("design/project.fair"),
        "# fair 1.0\n\
         deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n",
    );
    write(&top.join("design/alpha/alpha.fair"), ALPHA);
    let (formatted, _, printed) = run(&["design", "fmt", "design"], top);
    assert!(formatted, "design fmt:\n{printed}");

    let (passed, _, printed) = run(&["check", "-C", ".", "design"], top);
    assert!(passed, "it fails nothing:\n{printed}");
    let said: Vec<&str> = (printed.lines())
        .filter(|line| line.contains("[verify.unverified_crate]"))
        .collect();
    assert!(
        said.len() == 1
            && said[0].contains("`crates/alpha`")
            && said[0].contains(" 5 statements, "),
        "the design check says it once, with the crate and its count:\n{printed}"
    );
}

/// `rare`, which the generator builds inputs of; `rare_of_49`, whose premise no input it builds
/// meets; and `later` and `sooner`, of whose parameters' kind it builds no value.
const UNCASED: &str = "# fair
pub fn rare(n: int) → int
  | @x when x × 7 = 343 → 1
  | @x → 2
rule rare_of_49 must then ∀ n ∈ int · n × 7 = 343 ⇒ rare(n) = 1
pub fn later(t: time, u: time) → bool = (match t > u | true → true | false → false)
pub fn sooner(a: time, b: time) → bool = (match a < b | true → true | false → false)
";

/// No check states an `uncased` gap.
#[test]
fn a_verified_crate_has_no_uncased_gap() {
    let uncased = |root: &str| {
        let scratch = Scratch::new().unwrap();
        let top = scratch.path();
        Disk::make_dir(&top.join("design/alpha")).unwrap();
        write(&top.join("design/project.fair"), root);
        write(&top.join("design/alpha/alpha.fair"), UNCASED);
        let (formatted, _, printed) = run(&["design", "fmt", "design"], top);
        assert!(formatted, "design fmt:\n{printed}");
        let (_, _, printed) = run(&["check", "-C", ".", "design"], top);
        let count = (printed.lines())
            .filter(|line| line.contains("[verify.uncased]"))
            .count();
        (count, printed)
    };
    let verified = VERIFIED.replace("../verify\", ", "../verify\", accepted_tests = false, ");
    let (count, printed) = uncased(&verified);
    assert!(
        count == 0 && printed.contains("design: passed"),
        "{verified}\n{printed}"
    );
}

#[test]
fn a_law_over_ops_no_row_ties_is_a_finding_that_names_them() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    Disk::make_dir(&top.join("design/alpha")).unwrap();
    Disk::make_dir(&top.join("crates/alpha/src")).unwrap();
    write(
        &top.join("design/project.fair"),
        &VERIFIED.replace("../verify\", ", "../verify\", accepted_tests = true, "),
    );
    write(
        &top.join("design/alpha/alpha.fair"),
        "# fair
pub fn flip(b: bool) → bool
pub fn same(b: bool) → bool
rule flips must then ∀ b ∈ bool · flip(b) ≠ b
rule sames must then ∀ b ∈ bool · same(same(b)) = b
",
    );
    write(
        &top.join("crates/alpha/Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
    );
    write(
        &top.join("crates/alpha/src/lib.rs"),
        "pub fn flip(b: bool) -> bool { !b }\npub fn same(b: bool) -> bool { b }\n",
    );
    let (formatted, _, printed) = run(&["design", "fmt", "design"], top);
    assert!(formatted, "{printed}");
    let flip = id_of(top, "fn", "flip");
    let krate = id_of(top, "const", "alpha_pkg");
    write(
        &top.join("design/meta/ties.tsv"),
        &format!("# fair-ties 2\n{flip}\t{krate}:src/lib.rs\tflip\tcarries\tworker\t\t\n"),
    );

    let (_, _, printed) = run(&["check", "-C", ".", "design"], top);
    let said: Vec<&str> = (printed.lines())
        .filter(|line| line.contains("[verify.untied_statement]"))
        .collect();
    assert!(
        said.len() == 1
            && said[0].contains("`rule:alpha.sames`")
            && said[0].contains("`alpha.same`"),
        "the law over `flip` is tied, and the one over `same` names it:\n{printed}"
    );
}

/// Two ops and a fn beside a const the fn compares with and an opaque record: the statements a
/// crate test is asked to name are `tag`'s two branches, `capped`'s body and its two sides of
/// `limit`, and `inc`'s rule.
const NAMED: &str = "# fair
pub const limit: int = 3
pub enum Mode = a | b
  pub op tag(self) → int
    | Mode.a → 1
    | Mode.b → 2
pub opaque record Store { count: int }
  pub op inc(self, n: int) → int writes self.count
    rule inc_pos must then self.count' := self.count + n ∧ result := self.count'
pub fn capped(n: int) → bool = n ≤ limit
";

/// The key the ids table of the design at `top` gives the declaration of `kind` named `name`.
fn id_of(top: &Path, kind: &str, name: &str) -> String {
    let Some(Whole(ids)) = Disk::read::<Whole>(&top.join("design/meta/ids.tsv"))
        .unwrap()
        .present()
        .unwrap()
    else {
        panic!("the ids table");
    };
    (ids.lines())
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|cells| cells.get(1) == Some(&kind) && cells.get(4) == Some(&name))
        .unwrap_or_else(|| panic!("an id for {kind} `{name}`:\n{ids}"))[0]
        .to_owned()
}

#[test]
fn the_preview_reconciles_test_claims_even_outside_the_verify_scope() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    Disk::make_dir(&top.join("design/alpha")).unwrap();
    write(
        &top.join("design/project.fair"),
        &VERIFIED.replace(
            "../verify\", covers = { alpha }",
            "../verify\", covers = { alpha.capped }",
        ),
    );
    write(&top.join("design/alpha/alpha.fair"), NAMED);
    let (formatted, _, printed) = run(&["design", "fmt", "design"], top);
    assert!(formatted, "{printed}");
    let tag = id_of(top, "op", "tag");
    let krate = id_of(top, "const", "alpha_pkg");
    let store = id_of(top, "record", "Store");
    let limit = id_of(top, "const", "limit");
    let test = format!("{krate}:tests/named.rs");
    let first = "branch:alpha.Mode.tag@0.0";
    let second = "branch:alpha.Mode.tag@0.1";
    write(
        &top.join("design/meta/ties.tsv"),
        &format!(
            "# fair-ties 1\n\
            {tag}\t{test}\ttags\ttests\tworker\t\tcorner_case [{first} {second} branch:alpha.invented]: tags\n\
            {tag}\t{test}\tagain\ttests\tworker\t\tdecision [{first} branch:alpha.capped]: another tag case\n\
            {store}\t{test}\tsealed\ttests\tworker\t\tdecision [opaque:alpha.Store]: sealed\n\
            {limit}\t{test}\tconstant\ttests\tworker\t\tdecision [value:alpha.limit]: constant\n\
            {tag}\t{test}\t\ttests\tworker\t\tcorner_case [{first} branch:alpha.gone]: whole file\n"
        ),
    );
    Disk::make_dir(&top.join("crates/alpha/tests")).unwrap();
    write(
        &top.join("crates/alpha/Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
    );
    write(
        &top.join("crates/alpha/tests/named.rs"),
        "#[test]\nfn tags() {}\n",
    );
    let args = ["design", "obligations", "design", "--deliverable", "alpha"];
    let (passed, out, printed) = run(&args, top);
    assert!(passed, "{printed}");
    assert!(
        out.contains(&format!("uncovered\t{first}\tno verification scope")),
        "{out}"
    );
    assert_eq!(
        out.matches(&format!("claim\t{first}\t")).count(),
        2,
        "{out}"
    );
    assert_eq!(
        out.matches(&format!("claim\t{second}\t")).count(),
        1,
        "{out}"
    );
    assert!(out.contains("it names `branch:alpha.invented`"), "{out}");
    assert!(out.contains("a statement of `alpha.capped`"), "{out}");
    assert!(out.contains("a fact the host reads"), "{out}");
    assert!(
        out.contains("test claims\tinvalid\t5 rows\texecution unknown"),
        "{out}"
    );
    assert!(out.contains("tags\titem found"), "{out}");
    assert!(out.contains("has no item `again`"), "{out}");
    assert!(out.contains("no test item named"), "{out}");
    assert!(out.contains("it names `branch:alpha.gone`"), "{out}");
    let mut args = args.to_vec();
    args.push("--json");
    let (passed, json, printed) = run(&args, top);
    assert!(passed, "{printed}");
    for field in [
        r#""by":{"branch:alpha.Mode.tag@0.0":["#,
        r#""Stale":{"id":"branch:alpha.invented""#,
        r#""OfAnother":{"id":"branch:alpha.capped""#,
        r#""HostReads":{"id":"opaque:alpha.Store""#,
        r#""item":"tags""#,
        r#""binding":"missing_item""#,
        r#""Stale":{"id":"branch:alpha.gone""#,
    ] {
        assert!(json.contains(field), "{field}: {json}");
    }
    assert!(
        !json.contains(r#""HostReads":{"id":"value:alpha.limit""#),
        "no check reads a const's value, so a test may claim it: {json}"
    );
}

/// Compare the two neighboring trees in a single scratch directory.
fn compare_trees(top: &Path, more: &[&str]) -> String {
    let mut args = vec![
        "design",
        "obligations",
        "now/design",
        "--against",
        "was/design",
        "--deliverable",
        "alpha",
    ];
    args.extend_from_slice(more);
    let (ok, out, said) = run(&args, top);
    assert!(ok, "{said}");
    out
}

/// The trees start with identical declarations, keys and code.
fn matching_trees(top: &Path, source: &str, test: &str) -> String {
    for tree in ["was", "now"] {
        let root = top.join(tree);
        Disk::make_dir(&root.join("design/alpha")).unwrap();
        Disk::make_dir(&root.join("crates/alpha/tests")).unwrap();
        write(&root.join("design/project.fair"), VERIFIED);
        write(&root.join("design/alpha/alpha.fair"), source);
        write(
            &root.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
        );
        write(&root.join("crates/alpha/tests/cases.rs"), test);
    }
    let before = top.join("was");
    let (ok, _, said) = run(&["design", "fmt", "design"], &before);
    assert!(ok, "{said}");
    let Some(Whole(ids)) = Disk::read::<Whole>(&before.join("design/meta/ids.tsv"))
        .unwrap()
        .present()
        .unwrap()
    else {
        panic!("expected ids");
    };
    Disk::make_dir(&top.join("now/design/meta")).unwrap();
    write(&top.join("now/design/meta/ids.tsv"), &ids);
    ids
}

fn claim(top: &Path, node: &str, item: &str, id: &str) -> String {
    let code = id_of(&top.join("was"), "const", "alpha_pkg");
    let row = format!(
        "# fair-ties 2\n{node}\t{code}:tests/cases.rs\t{item}\ttests\tworker\t12345678.23456789\tdecision [{id}]: both inputs\n"
    );
    for root in ["was", "now"] {
        write(&top.join(root).join("design/meta/ties.tsv"), &row);
    }
    row
}

#[test]
fn a_comparison_sees_attributes_and_paths_in_just_the_named_test() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    let test = "mod cases { #[test] fn count() { real::check(); } fn other() {} }";
    matching_trees(top, NAMED, test);
    let op = id_of(&top.join("was"), "op", "inc");
    claim(top, &op, "cases::count", "rule:alpha.Store.inc.inc_pos");
    let file = top.join("now/crates/alpha/tests/cases.rs");
    write(&file, &test.replace("other", "another"));
    let unchanged = compare_trees(top, &[]);
    assert!(
        unchanged.contains("comparison\tchanged statement IDs\t0"),
        "{unchanged}"
    );
    for edit in [
        test.replace("#[test]", "#[test] #[should_panic]"),
        test.replace("real::check", "stub::check"),
    ] {
        write(&file, &edit);
        let changed = compare_trees(top, &[]);
        assert!(
            changed.contains("change\trule:alpha.Store.inc.inc_pos\ttest changed\t`cases::count` in `tests/cases.rs`"),
            "{edit}\n{changed}"
        );
    }
}

#[test]
fn a_comparison_tracks_just_the_branch_reading_a_changed_constant() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    let source = "# fair
const limit: int = 3
pub enum Mode = a | b
  pub op tag(self) → int
    | Mode.a → limit
    | Mode.b → 2
pub fn choose(b: bool) → int = match b | true → limit | false → 2
";
    matching_trees(top, source, "");
    write(
        &top.join("now/design/alpha/alpha.fair"),
        &source.replace("limit: int = 3", "limit: int = 4"),
    );
    let changed = compare_trees(top, &[]);
    assert_eq!(
        changed
            .lines()
            .filter(|line| line.starts_with("change\t"))
            .collect::<Vec<_>>(),
        [
            "change\tbranch:alpha.Mode.tag@0.0\tdesign dependencies changed",
            "change\tbranch:alpha.choose@0.0\tdesign dependencies changed",
        ],
        "{changed}",
    );
}

#[test]
fn a_comparison_drops_a_replaced_rules_claim_even_when_its_op_stays_tied() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    let ids = matching_trees(top, NAMED, "#[test] fn count() {}");
    let op = id_of(&top.join("was"), "op", "inc");
    let rule = id_of(&top.join("was"), "rule", "inc_pos");
    let id = "rule:alpha.Store.inc.inc_pos";
    claim(top, &op, "count", id);
    write(
        &top.join("now/design/meta/ids.tsv"),
        &ids.replace(&rule, "00000000"),
    );
    let changed = compare_trees(top, &["--json"]);
    for kind in ["removed", "added", "claim_removed", "claim_added"] {
        assert!(
            changed.contains(&format!(r#""kind":"{kind}""#)),
            "{changed}"
        );
    }
    assert!(changed.contains(r#""integrity_failed":true"#), "{changed}");
    let text = compare_trees(top, &[]);
    assert!(
        text.contains("integrity failed\t")
            && text.contains(&format!("change\t{id}\tclaim removed\t`count`")),
        "{text}"
    );
}

#[test]
fn a_comparison_distinguishes_test_edits_losses_and_design_changes() {
    let scratch = Scratch::new().unwrap();
    let top = scratch.path();
    let source = "# fair
pub fn flip(b: bool) → bool
pub rule twice must then ∀ b ∈ bool · flip(flip(b)) = b
pub rule change must then ∀ b ∈ bool · flip(b) ≠ b
";
    let test = "#[test]\nfn both() { assert!(flip(false)); assert!(!flip(true)); }\n";
    matching_trees(top, source, test);
    let before = top.join("was");
    let after = top.join("now");
    let rule = id_of(&before, "rule", "change");
    let row = claim(top, &rule, "both", "rule:alpha.change");
    let preview = || compare_trees(top, &["--json"]);
    let same = preview();
    assert!(same.contains(r#""changes":{}"#), "{same}");
    let file = after.join("crates/alpha/tests/cases.rs");
    write(&file, "#[test]\nfn both() { assert!(flip(false)); }\n");
    let weakened = preview();
    assert!(weakened.contains(r#""test_changed""#), "{weakened}");
    assert_eq!(preview(), weakened);
    write(&file, "#[test]\nfn something_else() {}\n");
    let missing = preview();
    assert!(missing.contains(r#""test_missing""#), "{missing}");
    write(&file, test);
    let table = after.join("design/meta/ties.tsv");
    write(&table, &row.replace("12345678.23456789", ""));
    let cleared = preview();
    assert!(
        cleared.contains(r#""stamp_removed""#) && cleared.contains(r#""integrity_failed":true"#),
        "{cleared}"
    );
    let twice = id_of(&before, "rule", "twice");
    write(
        &table,
        &row.replace(&rule, &twice)
            .replace("rule:alpha.change", "rule:alpha.twice"),
    );
    let moved = preview();
    assert!(
        moved.contains(r#""claim_removed""#) && moved.contains(r#""claim_added""#),
        "{moved}"
    );
    write(&table, "# fair-ties 2\n");
    let removed = preview();
    assert!(
        removed.contains(r#""claim_removed""#) && removed.contains(r#""integrity_failed":true"#),
        "{removed}"
    );
    write(
        &after.join("design/alpha/alpha.fair"),
        &source.replace("flip(b) ≠ b", "flip(b) = b"),
    );
    write(
        &after.join("design/project.fair"),
        &VERIFIED.replace(
            "../verify\", covers = { alpha }",
            "../verify\", covers = { alpha.twice }",
        ),
    );
    let revised = preview();
    assert!(
        revised.contains(r#""statement_changed""#) && revised.contains(r#""assignment_changed""#),
        "{revised}"
    );
}
