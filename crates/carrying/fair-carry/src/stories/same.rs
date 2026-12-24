//! A person's rewrite of the design that leaves a node saying what it said:
//! its row keeps its stamp current, no worker is asked, and the tip settles;
//! while one that says something else is asked as any edit is.

use super::{DesignFile, Host, JobCommit, RepoPath, SHADE, Story, note};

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

fn files() -> Vec<(String, String)> {
    let mut files = super::sourced();
    files.retain(|(path, _)| path != "design/code/source.fair");
    files.push(("design/code/source.fair".to_owned(), DARK.to_owned()));
    files
}

fn story() -> Story {
    Story::new(&files(), Vec::new())
}

/// A story one layer of which derives from the name of each node, which no digest of a node shows it.
fn naming() -> Story {
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: true,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    Story::with(&files(), Vec::new(), notes)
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

/// `DARK` with each of `changes` made.
fn rewritten(changes: &[(&str, &str)]) -> String {
    let mut text = DARK.to_owned();
    for (from, to) in changes {
        assert!(text.contains(from), "{from}");
        text = text.replace(from, to);
    }
    text
}

#[test]
fn a_rewrite_that_says_the_same_asks_no_reader_and_no_worker_and_keeps_its_ties() {
    let rewrites: [&[(&str, &str)]; 7] = [
        // A new name of its own, and of the node that reads it.
        &[("is_dark", "x_1")],
        // Another form of the same table.
        &[(
            "match of_shade | shade.dark → true | shade.light → false",
            "of_shade = shade.dark",
        )],
        // The same table with other lines.
        &[(
            "shade.dark → true | shade.light → false",
            "shade.light → false | _ → true",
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
        // A part cut out of it.
        &[(
            "fn is_dark(of_shade: shade) → bool = match of_shade | shade.dark → true | shade.light → false",
            "fn is_dark(of_shade: shade) → bool = is_the(of_shade, shade.dark)\nfn is_the(left: shade, right: shade) → bool = left = right",
        )],
        // An untied part gone, which nothing reads.
        &[(
            "fn is_light(of_shade: shade) → bool = ¬ is_dark(of_shade)\n",
            "",
        )],
        // The node that reads it, alone.
        &[("¬ is_dark(of_shade)", "is_dark(of_shade) = false")],
    ];
    for changes in rewrites {
        let story = story();
        let mut host = carried(&story);
        let node = story.node("is_dark");
        let text = rewritten(changes);
        host.edit(
            &[("design/code/source.fair", Some(&text))],
            "Rework the design",
        );
        assert!(host.reader.is_none(), "{changes:?}: {:?}", host.said);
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
    let text = rewritten(&[("shade.dark → true", "shade.dark → false")]);
    host.follow(
        &[("design/code/source.fair", Some(&text))],
        "Rework the design",
    );
    assert!(!host.working.is_empty(), "{:?}", host.said);
    assert_eq!(lagging(&story).len(), 1);
}

#[test]
fn a_node_that_is_new_or_gone_is_read_where_it_says_something_of_its_own() {
    let light = "fn is_light(of_shade: shade) → bool = ¬ is_dark(of_shade)\n";
    let edits: [&[(&str, &str)]; 3] = [
        // The tied function, put back into the one that reads it.
        &[
            (
                "fn is_dark(of_shade: shade) → bool = match of_shade | shade.dark → true | shade.light → false\n",
                "",
            ),
            ("¬ is_dark(of_shade)", "of_shade ≠ shade.dark"),
        ],
        // A function others may read.
        &[(
            light,
            "fn is_light(of_shade: shade) → bool = ¬ is_dark(of_shade)\npub fn both(of_shade: shade) → bool = is_dark(of_shade)\n",
        )],
        // A function that says what it gives by a contract alone.
        &[(
            light,
            "fn is_light(of_shade: shade) → bool = ¬ is_dark(of_shade)\nfn some(of_shade: shade) → int ∈ int where self > 2\n",
        )],
    ];
    for changes in edits {
        let story = story();
        let mut host = carried(&story);
        let text = rewritten(changes);
        host.edit(
            &[("design/code/source.fair", Some(&text))],
            "Change what the design holds",
        );
        assert!(host.reader.is_some(), "{changes:?}: {:?}", host.said);
    }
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

#[test]
fn a_rename_that_says_the_same_leaves_a_layer_that_derives_from_the_names_current() {
    let story = naming();
    let mut host = carried(&story);
    let text = rewritten(&[("is_dark", "x_1"), ("is_light", "x_2")]);
    host.edit(
        &[("design/code/source.fair", Some(&text))],
        "Rename both functions",
    );
    let landed = host.landed_kinds();
    assert!(!landed.contains(&JobCommit::Change), "{landed:?}");
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));

    // A name that says something else beside a rename has that layer read them all again.
    let text = text.replace("shade.dark → true", "shade.dark → false");
    let text = text.replace("x_1", "x_3");
    host.follow(
        &[("design/code/source.fair", Some(&text))],
        "Rename one and change it",
    );
    let stages: Vec<String> = (host.tasks().into_iter())
        .map(|(_, stage)| stage.layer.name().to_string())
        .collect();
    assert!(stages.contains(&"list".to_owned()), "{stages:?}");
}
