//! A person's rewrite of the design that leaves a node saying what it said:
//! its row keeps its stamp current, no worker is asked, and the tip settles;
//! while one that says something else is asked as any edit is.

use super::{DesignFile, Host, JobCommit, RepoPath, SHADE, Story, ViewCommit};

const DARK: &str = "\
# fair
via deliver.source { path = \"../src\" }
enum shade = light | dark
fn is_dark(of_shade: shade) → bool = match of_shade | shade.dark → true | shade.light → false
fn is_light(of_shade: shade) → bool = ¬ is_dark(of_shade)
";

/// A design whose `is_dark` is carried by the function `shade` of `src/lib.rs`, with its first work done.
fn carried(story: &Story) -> Host<'_> {
    let row = format!(
        "# fair-ties 1\n{}\t{}:lib.rs\tshade\tcarries\tworker\n",
        story.node("is_dark"),
        story.source()
    );
    let table = RepoPath::from(&DesignFile::Ties);
    let first = story.edit(&[(table.as_str(), Some(row.as_str()))], "Tie is_dark");
    let mut host = Host::on(story, crate::Carrying::default(), &first);
    host.work("Two colors.\n");
    assert!(lagging(story).is_empty(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
    host.landed();
    host
}

fn story() -> Story {
    let mut files = super::sourced();
    files.retain(|(path, _)| path != "design/code/source.fair");
    files.push(("design/code/source.fair".to_owned(), DARK.to_owned()));
    Story::new(&files, Vec::new())
}

/// The nodes a row of which lags at the head.
fn lagging(story: &Story) -> Vec<fair_base::NodeKey> {
    let tree = story.repo.at(&story.head()).unwrap();
    let at = tree.at().unwrap();
    let ties = at.ties_at().unwrap();
    (at.design().tied_nodes().keys())
        .filter(|node| ties.of_node(**node).any(|row| row.lags()))
        .copied()
        .collect()
}

/// `DARK` with each of `changes` made, followed as a person's edit.
fn follow(host: &mut Host<'_>, changes: &[(&str, &str)]) -> ViewCommit {
    let mut text = DARK.to_owned();
    for (from, to) in changes {
        assert!(text.contains(from), "{from}");
        text = text.replace(from, to);
    }
    host.follow(
        &[("design/code/source.fair", Some(&text))],
        "Rework the design",
    )
}

#[test]
fn a_rewrite_that_says_the_same_asks_no_worker_and_keeps_its_ties() {
    let rewrites: [&[(&str, &str)]; 4] = [
        // A new name of its own, and of the node that reads it.
        &[("is_dark", "x_1")],
        // Another form of the same table.
        &[(
            "match of_shade | shade.dark → true | shade.light → false",
            "of_shade = shade.dark",
        )],
        // Both at once, and both nodes renamed.
        &[
            (
                "match of_shade | shade.dark → true | shade.light → false",
                "¬ (of_shade ≠ shade.dark)",
            ),
            ("is_dark", "x_1"),
            ("is_light", "x_2"),
        ],
        // The node that reads it, alone.
        &[("¬ is_dark(of_shade)", "is_dark(of_shade) = false")],
    ];
    for changes in rewrites {
        let story = story();
        let mut host = carried(&story);
        let node = story.node("is_dark");
        follow(&mut host, changes);
        assert!(host.working.is_empty(), "{changes:?}: {:?}", host.said);
        assert!(lagging(&story).is_empty(), "{changes:?}: {:?}", host.said);
        assert_eq!(story.rows_of(node).len(), 1, "{changes:?}");
        let landed = host.landed_kinds();
        assert!(
            !landed.contains(&JobCommit::Change),
            "{changes:?}: {landed:?}"
        );
        let settled = host.carrying.slot().settled().cloned();
        assert_eq!(settled, Some(story.head()), "{changes:?}: {:?}", host.said);
    }
}

#[test]
fn a_rewrite_that_says_something_else_is_asked_of_a_worker() {
    let story = story();
    let mut host = carried(&story);
    follow(&mut host, &[("shade.dark → true", "shade.dark → false")]);
    assert!(!host.working.is_empty(), "{:?}", host.said);
    assert_eq!(lagging(&story).len(), 1);
}

#[test]
fn code_changed_beside_a_rewrite_that_says_the_same_still_shows() {
    let story = story();
    let mut host = carried(&story);
    let text = DARK.replace("is_dark", "x_1");
    let code = SHADE.replace('1', "7");
    assert_ne!(code, SHADE);
    host.follow(
        &[
            ("design/code/source.fair", Some(text.as_str())),
            ("src/lib.rs", Some(code.as_str())),
        ],
        "Rename a node and change its code",
    );
    assert!(lagging(&story).is_empty(), "{:?}", host.said);
    assert_eq!(
        story.text(&story.head(), &"src/lib.rs".parse().unwrap()),
        Some(code)
    );
}
