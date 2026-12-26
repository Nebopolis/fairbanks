//! What a person's look at a node answers of the code it is tied to.

use super::{DesignFile, RepoPath, Story, ViewCommit};
use crate::answered::Answered;
use crate::same::nodes_said;
use fair_layer::HandEdit;
use fair_layer::engine::{EditBlobs, Made as _};
use fair_os::WholeFile as _;
use fair_ties::ConfirmedTable;

const LIB: &str = "src/lib.rs";

const DESIGN: &str = "\
# fair
via deliver.source { path = \"../src\" }
enum shade = light | dark
fn half(of_size: int) → int = of_size / 2
";

const CODE: &str = "\
use std::cmp::max as pick;
use std::fmt;
#[derive(Debug)]
pub struct Kept;
impl fmt::Display for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(\"kept\")
    }
}
fn loose(x: i64) -> i64 {
    x / 3
}
fn half(x: i64) -> i64 {
    x / 2
}
pub fn shade(x: i64) -> i64 {
    half(x)
}
#[cfg(test)]
mod tests {
    #[test]
    fn halves() {
        assert_eq!(super::shade(4), 2);
    }
}
";

/// A story whose nodes `shade` and `half` the functions of those names carry.
fn story() -> Story {
    let mut files = super::sourced();
    files.retain(|(path, _)| !path.ends_with("source.fair") && path != LIB);
    files.push(("design/code/source.fair".to_owned(), DESIGN.to_owned()));
    files.push((LIB.to_owned(), CODE.to_owned()));
    let story = Story::new(&files, Vec::new());
    tie(&story, &["shade", "half"]);
    story
}

/// Ties each of `nodes` to the function of its name, and nothing else.
pub(super) fn tie(story: &Story, nodes: &[&str]) {
    let rows: Vec<(&str, &str)> = nodes.iter().map(|node| (*node, *node)).collect();
    tie_each(story, &rows);
}

/// Ties each node of `rows` to the function beside it, and nothing else.
fn tie_each(story: &Story, rows: &[(&str, &str)]) {
    let mut rows: Vec<String> = (rows.iter())
        .map(|(node, item)| {
            format!(
                "{}\t{}:lib.rs\t{item}\tcarries\tworker\n",
                story.node(node),
                story.source()
            )
        })
        .collect();
    rows.sort();
    let table = format!("# fair-ties 1\n{}", rows.concat());
    let path = RepoPath::from(&DesignFile::Ties);
    story.edit(&[(path.as_str(), Some(table.as_str()))], "Tie");
}

/// Records that someone compared each of `nodes` with its code as the head holds both.
pub(super) fn look(story: &Story, nodes: &[&str]) {
    let mut table = ConfirmedTable::default();
    {
        let tree = story.repo.at(&story.head()).unwrap();
        let compared = tree.at().unwrap().compared().unwrap();
        for node in nodes {
            let node = story.node(node);
            table.look(node, compared.seen(node).unwrap());
        }
    }
    if !nodes.is_empty() {
        let path = story.dir.path().join("design/meta/confirmed.tsv");
        path.write_whole(&table).unwrap();
        story.edit(&[], "Look");
    }
}

/// Whether what the commits from `before` to the head did to the library is answered.
fn answered(story: &Story, before: &ViewCommit) -> bool {
    let (from, to) = (
        story.repo.at(before).unwrap(),
        story.repo.at(&story.head()).unwrap(),
    );
    let path: RepoPath = LIB.parse().unwrap();
    let blobs = EditBlobs::Recorded {
        was: from.blob(&path).unwrap().unwrap(),
        now: to.blob(&path).unwrap(),
    };
    let (from, to) = (from.at().unwrap(), to.at().unwrap());
    let nodes = nodes_said(from.design(), to.design());
    let answered = Answered::of(from, to, &nodes).unwrap();
    (answered.code(&HandEdit::made((&path, &blobs, &story.repo)))).unwrap()
}

/// What to replace in a text, each with what takes its place.
type Changes<'t> = &'t [(&'t str, &'t str)];

/// `CODE` with each of `changes` made.
fn changed(changes: Changes) -> String {
    let mut text = CODE.to_owned();
    for (from, to) in changes {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    text
}

#[test]
fn an_edit_of_code_is_answered_where_someone_compared_all_of_it() {
    let more = ("    half(x)\n", "    half(x) + 1\n");
    let edits: [(Changes, &[&str], bool); 12] = [
        (&[more], &["shade"], true),
        // What decides nothing of the design.
        (
            &[more, ("use std::fmt;", "use std::fmt::{self, Write as _};")],
            &["shade"],
            true,
        ),
        (&[more, ("shade(4), 2", "shade(4), 3")], &["shade"], true),
        (&[more, ("x / 2", "x / 4")], &["shade", "half"], true),
        (
            &[more, ("pub struct Kept;", "pub struct Kept;\nimpl Kept {}")],
            &["shade"],
            true,
        ),
        // Something nobody compared beside what someone did.
        (&[more, ("cmp::max as", "cmp::min as")], &["shade"], false),
        (&[more, ("x / 2", "x / 4")], &["shade"], false),
        (&[more, ("x / 3", "x / 4")], &["shade", "half"], false),
        (&[more, ("#[derive(Debug)]\n", "")], &["shade"], false),
        (&[more, ("\"kept\"", "\"held\"")], &["shade"], false),
        (
            &[more, ("use std::fmt;", "pub use std::fmt;")],
            &["shade"],
            false,
        ),
        (&[more], &[], false),
    ];
    for (changes, looked, is_answered) in edits {
        let story = story();
        let before = story.head();
        story.edit(&[(LIB, Some(&changed(changes)))], "Change the code");
        look(&story, looked);
        assert_eq!(answered(&story, &before), is_answered, "{changes:?}");
        // Whatever someone saw is not what stands once it changes again.
        let later = changed(changes).replace("    half(x)", "    1 + half(x)");
        story.edit(&[(LIB, Some(&later))], "Change it again");
        assert!(!answered(&story, &before), "{changes:?}");
    }
}

#[test]
fn a_node_taken_away_is_answered_where_someone_compared_what_is_left_of_its_code() {
    let without = DESIGN.replace("fn half(of_size: int) → int = of_size / 2\n", "");
    let design = "design/code/source.fair";
    for (looked, is_answered) in [(&["shade"][..], true), (&[], false)] {
        let story = story();
        let (before, half) = (story.head(), story.node("half"));
        story.edit(&[(design, Some(without.as_str()))], "Drop a node");
        // Its function stands, and carries the other node now.
        tie_each(&story, &[("shade", "shade"), ("shade", "half")]);
        look(&story, looked);
        let (from, to) = (
            story.repo.at(&before).unwrap(),
            story.repo.at(&story.head()).unwrap(),
        );
        let answered = Answered::of(from.at().unwrap(), to.at().unwrap(), &[]).unwrap();
        assert_eq!(answered.node(half).unwrap(), is_answered, "{looked:?}");
    }
}

#[test]
fn an_item_taken_away_is_answered_where_its_node_is_gone_or_compared_without_it() {
    let inlined = changed(&[("    half(x)\n", "    x / 2\n")]);
    let inlined = inlined.replace("fn half(x: i64) -> i64 {\n    x / 2\n}\n", "");
    let without = DESIGN.replace("fn half(of_size: int) → int = of_size / 2\n", "");
    let design = "design/code/source.fair";
    for (text, tied, looked, is_answered) in [
        // The node went with its code.
        (without.as_str(), &["shade"][..], &["shade"][..], true),
        // The node stands, and someone saw that nothing carries it.
        (DESIGN, &["shade"], &["shade", "half"], true),
        (DESIGN, &["shade"], &["shade"], false),
    ] {
        let story = story();
        let before = story.head();
        story.edit(
            &[(LIB, Some(inlined.as_str())), (design, Some(text))],
            "Fold a function back in",
        );
        tie(&story, tied);
        look(&story, looked);
        assert_eq!(answered(&story, &before), is_answered, "{text} {looked:?}");
    }
}
