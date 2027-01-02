//! `design confirm`, `design stale` and what `check design` says of them, as a person runs them on a design on disk beside its crate.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use fair_base::CheckEnd;
use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

const BOUND: Duration = Duration::from_secs(120);

const DESIGN: &str = "# fair 1.0
via deliver.code { path = \"../crates/app\" }
const Factor: int = 2
fn double(n: int) → int = n + Factor
  rule r_double must then result = n + Factor
fn quad(n: int) → int = double(double(n))
  rule r_quad must then result = double(double(n))
fn lone(n: int) → int = n
";

const LIB: &str = "pub const FACTOR: i64 = 2;
pub fn double(n: i64) -> i64 { let twice = n * FACTOR; twice.max(i64::MIN) }
pub fn quad(n: i64) -> i64 { double(double(n)) }
pub fn lone(n: i64) -> i64 { n }
";

const LIB_RS: &str = "crates/app/src/lib.rs";

/// A scratch project: the design folder whose code is the crate `crates/app`.
struct Project {
    top: Scratch,
}

impl Project {
    fn new() -> Project {
        let project = Project {
            top: Scratch::new().unwrap(),
        };
        project.write("design/app/app.fair", DESIGN);
        project.write(
            "crates/app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        project.write(LIB_RS, LIB);
        project.passes("fmt", &[]);
        project
    }

    /// A project with `factor`, `double` and `lone` tied.
    fn tied() -> Project {
        let project = Project::new();
        for [node, item] in [
            ["app.Factor", "FACTOR"],
            ["app.double", "double"],
            ["app.lone", "lone"],
        ] {
            project.passes("tie", &[node, LIB_RS, item]);
        }
        project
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
        let held = Disk::read::<Whole>(&self.path(path)).unwrap().present();
        held.unwrap().map_or_else(String::new, |held| held.0)
    }

    /// Changes the one `from` of the library to `to`.
    fn change(&self, from: &str, to: &str) {
        let lib = self.read(LIB_RS);
        assert_eq!(lib.matches(from).count(), 1, "{from}");
        self.write(LIB_RS, &lib.replace(from, to));
    }

    fn run(&self, words: &[&str]) -> (CheckEnd, String) {
        let mut run = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        run.current_dir(self.top.path()).args(words);
        let ran = Processes.wait(Run::new(run, BOUND)).unwrap();
        let out = ran.printed().out().read::<Whole>().unwrap().unwrap().0;
        let err = ran.printed().err().read::<Whole>().unwrap().unwrap().0;
        (ran.by().verdict(), out + &err)
    }

    /// Whether `design OP design WORDS` passed, and what it printed.
    fn design(&self, op: &str, words: &[&str]) -> (bool, String) {
        let mut all = vec!["design", op, "design"];
        all.extend(words);
        let (end, printed) = self.run(&all);
        (end == CheckEnd::Passed, printed)
    }

    fn passes(&self, op: &str, words: &[&str]) -> String {
        let (ok, printed) = self.design(op, words);
        assert!(ok, "{printed}");
        printed
    }

    fn fails(&self, op: &str, words: &[&str]) -> String {
        let (ok, printed) = self.design(op, words);
        assert!(!ok, "{printed}");
        printed
    }

    fn check(&self) -> (CheckEnd, String) {
        self.run(&["check", "design"])
    }
}

/// The lines of `printed` that hold `word`.
fn holding<'a>(printed: &'a str, word: &str) -> Vec<&'a str> {
    printed.lines().filter(|line| line.contains(word)).collect()
}

#[test]
fn a_changed_body_is_stale_until_confirmed_and_fails_no_check() {
    let project = Project::tied();
    let (before, printed) = project.check();
    assert!(!printed.contains("ties.stale"), "{printed}");
    assert!(!printed.contains("ties.unconfirmed"), "{printed}");

    project.change("n * FACTOR;", "n * FACTOR + 0;");
    let (after, printed) = project.check();
    assert_eq!(after, before, "{printed}");
    let stale = holding(&printed, "ties.stale");
    assert_eq!(stale.len(), 1, "{printed}");
    assert!(stale[0].contains("app.double"), "{printed}");
    assert!(
        stale[0].contains("`double`") || stale[0].contains(" double "),
        "{printed}"
    );

    let printed = project.passes("stale", &[]);
    assert!(
        printed.contains(&format!("changed {LIB_RS}:2 double")),
        "{printed}"
    );
    assert!(printed.contains("r_double"), "{printed}");
    assert!(printed.contains("r_quad"), "{printed}");
    assert!(printed.contains("1 node to look at again"), "{printed}");

    let printed = project.passes("confirm", &["app.double"]);
    assert_eq!(
        printed,
        format!("confirmed app.double {LIB_RS} double\ncompared app.double with its code\n")
    );
    let printed = project.passes("stale", &[]);
    assert!(printed.starts_with("0 nodes to look at again"), "{printed}");
}

#[test]
fn a_node_whose_text_changed_is_stale_until_compared() {
    let project = Project::tied();
    project.passes("confirm", &["app.double"]);
    project.write(
        "design/app/app.fair",
        &DESIGN.replace("n + Factor", "Factor + n"),
    );
    project.passes("fmt", &[]);
    let printed = project.passes("stale", &[]);
    assert!(
        printed.contains("app.double: 2 rules rest on it\n  nobody compared the whole node"),
        "{printed}"
    );
    assert!(printed.contains("1 node to look at again"), "{printed}");

    project.passes("confirm", &["app.double"]);
    let printed = project.passes("stale", &[]);
    assert!(printed.starts_with("0 nodes to look at again"), "{printed}");
}

#[test]
fn a_node_stays_compared_when_a_part_of_it_gets_its_first_tie_until_the_part_loses_it() {
    let project = Project::tied();
    project.passes("confirm", &["app.double"]);
    for part in [
        &["app.double.r_double", LIB_RS, "double"][..],
        &["app.double.r_double", LIB_RS],
    ] {
        project.passes("tie", part);
        let printed = project.passes("stale", &[]);
        assert!(printed.starts_with("0 nodes to look at again"), "{printed}");

        project.passes("untie", part);
        let printed = project.passes("stale", &[]);
        assert!(
            printed.contains("app.double: 2 rules rest on it\n  nobody compared the whole node"),
            "{printed}"
        );
        project.passes("confirm", &["app.double"]);
    }
}

#[test]
fn a_node_stays_compared_when_other_code_changes_in_the_file_that_places_it() {
    let project = Project::tied();
    project.passes("tie", &["app.double", LIB_RS, "--role", "places"]);
    project.passes("confirm", &["app.double"]);
    project.write(
        LIB_RS,
        &LIB.replace("double(double(n))", "double(n) * FACTOR"),
    );
    let printed = project.passes("stale", &[]);
    assert!(printed.starts_with("0 nodes to look at again"), "{printed}");
}

#[test]
fn a_node_that_changed_since_a_host_stamped_it_is_stale_until_compared() {
    let project = Project::tied();
    let ties = project.read("design/meta/ties.tsv");
    let row = (ties.lines())
        .find(|row| row.split('\t').nth(2) == Some("double"))
        .unwrap();
    let stamped: Vec<&str> = row
        .split('\t')
        .take(5)
        .chain(["00000000.00000000"])
        .collect();
    project.write(
        "design/meta/ties.tsv",
        &ties.replace(row, &stamped.join("\t")),
    );
    let printed = project.passes("stale", &[]);
    assert!(
        printed.starts_with("app.double: 2 rules rest on it\n  nobody compared the whole node"),
        "{printed}"
    );
    assert!(
        printed.contains("1 node to look at again, 1 of which a host starts work on"),
        "{printed}"
    );

    project.passes("confirm", &["app.double"]);
    let printed = project.passes("stale", &[]);
    assert!(printed.starts_with("0 nodes to look at again"), "{printed}");
}

/// The `ties.misnamed` line of the check once the rule that a test of `app.double` names reads as `rule`, which changes no verdict.
fn misnamed_once_the_rule_reads(rule: &str) -> String {
    let project = Project::tied();
    let ids = project.read("design/meta/ids.tsv");
    let node = (ids.lines())
        .find(|row| row.contains("\tfn\t") && row.contains("\tdouble\t"))
        .and_then(|row| row.split('\t').next())
        .unwrap();
    let ties = project.read("design/meta/ties.tsv");
    let deliverable = (ties.lines())
        .find_map(|row| row.split('\t').nth(1)?.strip_suffix(":src/lib.rs"))
        .unwrap();
    project.write(
        "design/meta/ties.tsv",
        &format!(
            "{ties}{node}\t{deliverable}:src/lib.rs\tquad\ttests\tworker\t\tdecision [rule:app.double.r_double]: twice as much\n"
        ),
    );
    let (before, printed) = project.check();
    assert!(!printed.contains("ties.misnamed"), "{printed}");

    let was = "rule r_double must then result = n + Factor";
    let design = project.read("design/app/app.fair");
    assert_eq!(design.matches(was).count(), 1, "{design}");
    project.write("design/app/app.fair", &design.replace(was, rule));
    project.passes("fmt", &[]);
    let (after, printed) = project.check();
    assert_eq!(after, before, "{printed}");
    let misnamed = holding(&printed, "ties.misnamed");
    assert_eq!(misnamed.len(), 1, "{printed}");
    assert!(misnamed[0].contains("app.double"), "{printed}");
    misnamed[0].to_owned()
}

#[test]
fn a_test_reason_that_names_a_renamed_rule_is_a_gap_on_its_node() {
    let line = misnamed_once_the_rule_reads("rule r_twice must then result = n + Factor");
    assert!(
        line.contains("no statement of the design: `rule:app.double.r_double`."),
        "{line}"
    );
}

#[test]
fn a_test_reason_that_names_a_rule_stated_by_cases_says_where_they_begin() {
    let line = misnamed_once_the_rule_reads(
        "rule r_double must then (match n | 0 → result = Factor | _ → result = n + Factor)",
    );
    assert!(
        line.contains("`rule:app.double.r_double`, which it states in 2 cases from `rule:app.double.r_double@0.0` on."),
        "{line}"
    );
}

#[test]
fn comments_layout_and_place_in_the_file_leave_a_tie_current() {
    let project = Project::tied();
    project.change(
        "pub fn double(n: i64) -> i64 { let twice = n * FACTOR; twice.max(i64::MIN) }\n",
        "",
    );
    let lib = project.read(LIB_RS);
    project.write(
        LIB_RS,
        &format!(
            "{lib}\n/// Twice.\npub fn double(\n    n: i64,\n) -> i64 {{\n    // why\n    let twice = n * FACTOR;\n    twice.max(\n        i64::MIN,\n    )\n}}\n"
        ),
    );
    let printed = project.passes("stale", &[]);
    assert_eq!(
        printed,
        "0 nodes to look at again; 3 ties confirmed, 0 never confirmed, 0 gone\n"
    );
}

#[test]
fn a_renamed_item_is_gone_and_not_also_stale() {
    let project = Project::tied();
    project.change(
        "fn lone(n: i64) -> i64 { n }",
        "fn alone(n: i64) -> i64 { n + 1 }",
    );
    let (_, printed) = project.check();
    assert_eq!(holding(&printed, "ties.gone").len(), 1, "{printed}");
    assert!(!printed.contains("ties.stale"), "{printed}");
    let printed = project.passes("stale", &[]);
    assert_eq!(
        printed,
        format!(
            "app.lone: 0 rules rest on it\n  gone {LIB_RS} lone\n\
             1 node to look at again; 2 ties confirmed, 0 never confirmed, 1 gone\n"
        )
    );
    let json = project.passes("stale", &["--json"]);
    let json: String = json.split_whitespace().collect();
    let gone = format!("\"changed\":[],\"gone\":[{{\"file\":\"{LIB_RS}\",\"item\":\"lone\"}}]");
    assert!(json.contains(&gone), "{json}");
}

#[test]
fn the_rules_declared_inside_a_node_rest_on_it_once_each() {
    let project = Project::new();
    project.write(
        "design/app/app.fair",
        &format!(
            "{DESIGN}enum Light = dark | lit
enum press = tap
component lamp
  var l: Light
  machine m over l on press initial dark otherwise stay
    dark on tap → lit do flip
    lit on tap → dark
    rule r_lamp must then l = dark ∨ l = lit
  effect flip writes l
    rule r_flip must then l' := lit
"
        ),
    );
    project.passes("fmt", &[]);
    for [node, item] in [
        ["app.lamp", "double"],
        ["app.lamp.m", "quad"],
        ["app.lamp.flip", "lone"],
    ] {
        project.passes("tie", &[node, LIB_RS, item]);
    }
    project.change("n * FACTOR;", "n * FACTOR + 0;");
    project.change("double(double(n))", "double(double(n)) + 0");
    project.change("-> i64 { n }", "-> i64 { n + 0 }");

    let printed = project.passes("stale", &[]);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines[0], "app.lamp: 2 rules rest on it", "{printed}");
    let both = lines[2];
    assert_eq!(both.matches("r_lamp").count(), 1, "{printed}");
    assert_eq!(both.matches("r_flip").count(), 1, "{printed}");
    assert_eq!(both.matches(", ").count(), 1, "{printed}");
    for node in ["app.lamp.flip", "app.lamp.m"] {
        let head = format!("{node}: 1 rule rests on it");
        assert!(lines.contains(&head.as_str()), "{printed}");
    }
    let (_, checked) = project.check();
    let lamp: Vec<&str> = holding(&checked, "ties.stale")
        .into_iter()
        .filter(|line| line.contains(" app.lamp: "))
        .collect();
    assert_eq!(lamp.len(), 1, "{checked}");
    assert!(lamp[0].contains("2 rules rest on this node"), "{checked}");
}

#[test]
fn ties_nobody_confirmed_are_one_line_and_confirm_all_records_them() {
    let project = Project::tied();
    project.write("design/meta/confirmed.tsv", "");
    project.change("n * FACTOR;", "n * FACTOR + 0;");
    let (_, printed) = project.check();
    assert_eq!(holding(&printed, "ties.unconfirmed").len(), 1, "{printed}");
    assert!(printed.contains("3 ties never confirmed"), "{printed}");
    assert!(!printed.contains("ties.stale"), "{printed}");
    let printed = project.passes("stale", &[]);
    assert_eq!(
        printed,
        "0 nodes to look at again; 0 ties confirmed, 3 never confirmed, 0 gone\n"
    );

    let printed = project.passes("confirm", &["app.lone", LIB_RS, "lone"]);
    assert_eq!(printed, format!("confirmed app.lone {LIB_RS} lone\n"));
    let printed = project.passes("confirm", &["--all"]);
    assert_eq!(holding(&printed, "confirmed ").len(), 2, "{printed}");
    let printed = project.passes("stale", &[]);
    assert!(
        printed.ends_with("3 ties confirmed, 0 never confirmed, 0 gone\n"),
        "{printed}"
    );
}

#[test]
fn a_confirm_that_records_nothing_fails() {
    let project = Project::tied();
    project.passes("confirm", &["app.double"]);
    for words in [&["--all"][..], &["app.double"]] {
        let printed = project.fails("confirm", words);
        assert!(printed.contains("already confirmed"), "{printed}");
        assert!(printed.contains("nothing was recorded"), "{printed}");
    }

    project.change("fn lone", "fn alone");
    let printed = project.fails("confirm", &["app.lone"]);
    assert!(printed.contains("gone"), "{printed}");
    assert!(printed.contains("nothing was recorded"), "{printed}");

    let empty = Project::new();
    let printed = empty.fails("confirm", &["--all"]);
    assert!(printed.contains("nothing was recorded"), "{printed}");
    assert_eq!(empty.read("design/meta/confirmed.tsv"), "");
}

#[test]
fn a_list_of_nodes_is_recorded_in_one_run_and_a_bad_line_records_none_of_it() {
    let project = Project::tied();
    project.write("design/meta/confirmed.tsv", "");
    let list = |lines: &str| {
        project.write("nodes.tsv", lines);
        ["--from".to_owned(), "nodes.tsv".to_owned()]
    };
    let run = |words: [String; 2]| project.design("confirm", &[&words[0], &words[1]]);

    let bad = format!("app.double\n\napp.nothing\napp.quad\t{LIB_RS}\na\tb\tc\td\n");
    let (ok, printed) = run(list(&bad));
    assert!(!ok, "{printed}");
    for line in [
        "3 bad lines",
        "line 3:",
        "line 4: no tie asked",
        "line 5: a line is",
    ] {
        assert!(printed.contains(line), "{line}: {printed}");
    }
    assert_eq!(project.read("design/meta/confirmed.tsv"), "");

    let named = format!("app.double\napp.lone\t{LIB_RS}\tlone\n");
    let (ok, printed) = run(list(&named));
    assert!(ok, "{printed}");
    assert_eq!(
        printed,
        format!(
            "confirmed app.double {LIB_RS} double\nconfirmed app.lone {LIB_RS} lone\ncompared app.double with its code\n"
        )
    );
    let (ok, printed) = run(list("app.double\napp.quad\n"));
    assert!(ok, "{printed}");
    assert_eq!(
        printed,
        "compared app.quad with its code\nalready confirmed as it stands: app.double\n"
    );
    for (lines, why) in [
        ("app.double\napp.quad\n", "already confirmed"),
        ("\n", "holds no row"),
    ] {
        let (ok, printed) = run(list(lines));
        assert!(!ok && printed.contains(why), "{printed}");
    }
}

#[test]
fn only_a_node_named_whole_is_compared_and_until_it_or_its_code_changes() {
    let project = Project::tied();
    let nodes = || {
        let held = project.read("design/meta/confirmed.tsv");
        (held.lines())
            .filter(|line| line.split('\t').count() == 2)
            .count()
    };
    project.write("design/meta/confirmed.tsv", "");
    project.passes("confirm", &["--all"]);
    assert_eq!(nodes(), 0, "nobody compared a node");
    project.change("n * FACTOR;", "n * FACTOR + 0;");
    project.passes("confirm", &["app.double", LIB_RS]);
    assert_eq!(nodes(), 0, "it may have code in another file");

    let compared = |node: &str| format!("compared {node} with its code\n");
    assert_eq!(
        project.passes("confirm", &["app.double"]),
        compared("app.double")
    );
    assert_eq!(nodes(), 1);
    project.fails("confirm", &["app.double"]);
    let design = project.read("design/app/app.fair");
    let changed = design.replace("n + Factor", "n + Factor + 0");
    assert_ne!(changed, design);
    project.write("design/app/app.fair", &changed);
    project.passes("fmt", &[]);
    assert_eq!(
        project.passes("confirm", &["app.double"]),
        compared("app.double")
    );

    // A node nothing is tied to is compared with the code of those that read it.
    assert_eq!(
        project.passes("confirm", &["app.quad"]),
        compared("app.quad")
    );
    assert_eq!(nodes(), 2);
}

#[test]
fn the_next_write_drops_the_confirmation_of_a_tie_that_is_gone() {
    let project = Project::tied();
    assert!(
        project
            .read("design/meta/confirmed.tsv")
            .contains("\tlone\t")
    );
    project.passes("untie", &["app.lone", LIB_RS]);
    let held = project.read("design/meta/confirmed.tsv");
    assert!(!held.contains("\tlone\t"), "{held}");
    assert!(held.contains("\tdouble\t"), "{held}");
}

#[test]
fn a_design_in_a_subfolder_ties_to_code_anywhere_in_its_repository() {
    let project = Project {
        top: Scratch::new().unwrap(),
    };
    let mut init = Command::new("git");
    init.current_dir(project.top.path())
        .args(["init", "--quiet", "-b", "main"]);
    assert!(Processes.wait(Run::new(init, BOUND)).unwrap().succeeded());
    project.write(
        "models/design/app/app.fair",
        &DESIGN.replace("../crates/app", "../../crates/app"),
    );
    project.write(
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    project.write(LIB_RS, LIB);
    let design = |op: &str, words: &[&str]| {
        let mut all = vec!["design", op, "models/design"];
        all.extend(words);
        let (end, printed) = project.run(&all);
        assert_eq!(end, CheckEnd::Passed, "{printed}");
        printed
    };
    design("fmt", &[]);
    design("tie", &["app.double", LIB_RS, "double"]);
    assert!(design("ties", &["app.double"]).contains("double"));
    assert!(design("code_ties", &[LIB_RS]).contains("app.double"));

    project.change("n * FACTOR;", "n * FACTOR + 0;");
    let printed = design("stale", &[]);
    assert!(
        printed.contains(&format!("changed {LIB_RS}:2 double")),
        "{printed}"
    );
    let (end, printed) = project.run(&["check", "-C", "models", "design"]);
    assert_eq!(end, CheckEnd::Passed, "{printed}");
    assert!(printed.contains("ties.stale"), "{printed}");
    design("confirm", &["app.double"]);
    assert!(design("stale", &[]).starts_with("0 nodes to look at again"));

    project.change("fn double(n", "fn twice(n");
    let (end, printed) = project.run(&["check", "-C", "models", "design"]);
    assert_eq!(end, CheckEnd::Failed, "{printed}");
    assert!(
        printed.contains("error[ties.gone] models/design/meta/ties.tsv:2:"),
        "{printed}"
    );
    let (_, json) = project.run(&["check", "-C", "models", "--json", "design"]);
    assert!(json.contains("\"models/design/meta/ties.tsv\""), "{json}");
    design("untie", &["app.double", LIB_RS]);
}

#[test]
fn stale_fails_where_a_deliverable_does_not_read() {
    for (path, code) in [
        ("../../elsewhere", "deliver.path"),
        ("../crates/gone", "ties.gone"),
    ] {
        let project = Project::tied();
        let design = project.read("design/app/app.fair");
        project.write(
            "design/app/app.fair",
            &design.replace("../crates/app", path),
        );
        let printed = project.fails("stale", &[]);
        assert!(printed.contains("nothing of it was compared"), "{printed}");
        assert!(printed.contains(code), "{printed}");
        assert!(!printed.contains("to look at again"), "{printed}");
    }
}

#[test]
fn stale_answers_a_design_with_no_ties_whose_code_is_not_written() {
    let project = Project::new();
    let design = project.read("design/app/app.fair");
    project.write(
        "design/app/app.fair",
        &design.replace("../crates/app", "../crates/later"),
    );
    let printed = project.passes("stale", &[]);
    assert!(printed.starts_with("0 nodes to look at again"), "{printed}");
}

#[test]
fn stale_lists_the_rules_design_reach_finds_most_rested_on_first() {
    let project = Project::tied();
    let reached = project.passes("reach", &["set", "app.Factor", "3"]);
    let reached: Vec<&str> = (reached.lines())
        .filter_map(|line| line.strip_prefix("reaches rule "))
        .collect();
    assert_eq!(reached.len(), 2, "{reached:?}");

    project.change("i64 = 2;", "i64 = 3;");
    project.change("-> i64 { n }", "-> i64 { n + 1 }");
    let printed = project.passes("stale", &[]);
    let under = (printed.lines())
        .skip_while(|line| !line.starts_with("app.Factor:"))
        .nth(2);
    let names: Vec<&str> = (reached.iter())
        .filter_map(|rule| rule.split_whitespace().next())
        .collect();
    let names = format!("  {}", names.join(", "));
    assert_eq!(under, Some(names.as_str()), "{printed}");
    assert!(
        printed.find("app.Factor:") < printed.find("app.lone:"),
        "{printed}"
    );
}

/// Keeps the design of `project` as it stands in the folder it names.
fn kept(project: &Project) -> &'static str {
    for path in ["app/app.fair", "meta/ids.tsv", "meta/ties.tsv"] {
        let held = project.read(&format!("design/{path}"));
        project.write(&format!("before/{path}"), &held);
    }
    "before"
}

#[test]
fn a_rework_accounts_for_the_code_of_each_node_it_took_away() {
    let project = Project::tied();
    let base = kept(&project);
    project.write(
        "design/app/app.fair",
        "# fair 1.0
via deliver.code { path = \"../crates/app\" }
enum Size = small | large
fn quad(n: int) → int = n + 5
  rule r_quad must then result = n + 5
fn lone(n: int) → int = n
",
    );
    project.passes("fmt", &[]);
    let printed = project.fails("same", &["--base", base]);
    for line in [
        "lost crates/app/src/lib.rs FACTOR: off app.Factor, and no row ties it now",
        "lost crates/app/src/lib.rs double: off app.double, and no row ties it now",
        "new app.Size: no code is tied to it",
    ] {
        assert_eq!(holding(&printed, line).len(), 1, "{line}: {printed}");
    }
    assert!(
        printed.ends_with("; 0 code items moved, 2 lost\n"),
        "{printed}"
    );

    // Tied to the node they went into, and one gone from the code.
    project.passes("tie", &["app.quad", LIB_RS, "double"]);
    project.write(
        LIB_RS,
        "pub fn double(n: i64) -> i64 { n + 3 }
pub fn quad(n: i64) -> i64 { double(double(n)) }
pub fn lone(n: i64) -> i64 { n }
",
    );
    let printed = project.passes("same", &["--base", base]);
    let moved = "moved crates/app/src/lib.rs double: off app.double, onto app.quad";
    assert_eq!(holding(&printed, moved).len(), 1, "{printed}");
    assert!(
        printed.contains("; 1 code items moved, 0 lost"),
        "{printed}"
    );

    project.passes("confirm", &["app.quad"]);
    let printed = project.passes("same", &["--base", base]);
    assert_eq!(holding(&printed, "compared app.quad").len(), 2, "{printed}");
    assert!(printed.contains(" 0 to look at, 2 compared,"), "{printed}");
}

#[test]
fn a_rework_lists_which_nodes_say_what_they_said() {
    let project = Project::tied();
    let base = kept(&project);
    let printed = project.passes("same", &["--base", base]);
    assert_eq!(
        printed.trim(),
        "0 nodes changed: 0 same, 0 to look at, 0 compared, 0 new, 0 gone; 0 code items moved, 0 lost"
    );

    let reworked = (project.read("design/app/app.fair"))
        .replace("Factor", "Doubling")
        .replace("= double(double(n))\n", "= n + Doubling + Doubling\n")
        .replace("int) → int = n\n", "int) → int = n + 1\n");
    project.write("design/app/app.fair", &reworked);
    let printed = project.passes("same", &["--base", base]);
    assert!(
        printed.starts_with("look app.lone: it says something else"),
        "{printed}"
    );
    for node in ["app.double", "app.quad", "app.Doubling"] {
        assert!(printed.contains(&format!("same {node}: ")), "{printed}");
    }
    assert!(
        printed.contains(": 5 same, 1 to look at, 0 compared, 0 new, 0 gone; "),
        "{printed}"
    );

    let none = project.fails("same", &["--base", "nowhere"]);
    assert!(none.contains("nowhere"), "{none}");
}

#[test]
fn an_edit_is_told_the_small_changes_it_left_unnoticed_itself() {
    let project = Project::tied();
    let base = kept(&project);
    let since = ["--changed", "--base", base];
    let printed = project.passes("poke", &since);
    assert!(printed.starts_with("no small change to try"), "{printed}");

    let app = project.read("design/app/app.fair");
    let edited = format!("{app}\nfn loose(n: int) → bool = n ≥ 7\n");
    project.write("design/app/app.fair", &edited);
    let all = project.passes("poke", &[]);
    assert!(all.contains("app.Factor"), "{all}");
    let printed = project.passes("poke", &since);
    assert!(
        printed.contains("app.loose: no goal reads it, so 2 of 2"),
        "{printed}"
    );
    assert!(!printed.contains("app.Factor"), "{printed}");
}
