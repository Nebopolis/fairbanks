//! What a person edits of a deliverable that a limited host leaves out: the
//! edit waits in a row for the next host that works on the deliverable, and
//! holds up no other.

use fair_project::CheckLimits;
use fair_propagate::{CarryRecord, Row, Rows};

use super::{
    Checks, DesignFile, Diff, Host, JobCommit, RepoPath, RowAt, StatedTies, Story, Verdict,
    ViewCommit, git, note, notes, write,
};
use crate::{Carrying, Direction};

/// The story's design with `color` saying one thing more.
const WIDER: &str = "# fair 1.0\nenum color = red | green | blue\n";

/// The summary of the deliverable that the limited host leaves out.
const LEFT: &str = "notes1/summary.txt";

impl Story {
    /// The story, whose next hosts work on the deliverables `words` name, on every one where none.
    fn working_on(mut self, words: &[&str]) -> Story {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        self.engine = (self.engine).with_active(crate::Active::try_from(words).ok().as_ref());
        self.checks = Checks::of(
            self.engine.design_check(),
            &self.repo,
            CheckLimits::default(),
            self.runner.clone(),
        );
        self
    }

    /// Where a fresh job reads from.
    fn reads_from(&self) -> ViewCommit {
        let first = self.engine.first_tip(&self.repo, &self.head()).unwrap();
        self.engine.before_left_out(&self.repo, first).unwrap()
    }

    /// The open rows at `commit` of edits a limited host left out.
    fn left_out(&self, commit: &ViewCommit) -> Vec<Row> {
        let rows = Rows::at(&self.repo.at(commit).unwrap()).unwrap().rows;
        (rows.iter())
            .filter(|row| row.left_to().is_some())
            .cloned()
            .collect()
    }
}

/// Lands the work of `host` on a wider `color`, which moves the carry record.
fn widened(host: &mut Host<'_>) {
    host.landed();
    edited(host, &[("design/project.fair", Some(WIDER))]);
    host.work("Three colors.\n");
    assert!(
        host.landed_kinds().contains(&JobCommit::Change),
        "{:?}",
        host.said
    );
}

/// A story of two deliverables with their first work done by a full host.
fn carried(story: Story) -> Story {
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
    drop(host);
    story
}

/// The notes of two deliverables, carried, the summary of which carries an edit back where `back`.
fn two_notes(back: bool) -> Story {
    let of = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    carried(Story::with(&notes(2, None), Vec::new(), of))
}

/// A host of `story` on a job of its own, which reads from where a fresh job does.
fn next_host(story: &Story) -> Host<'_> {
    Host::on(story, Carrying::default(), &story.reads_from())
}

/// A person edits `files`, which the reader reads where `host` asks one, and the host does what that leaves it.
fn edited(host: &mut Host<'_>, files: &[(&str, Option<&str>)]) {
    host.edit(files, "A person's edit");
    if host.reader.is_some() {
        host.read();
    }
}

/// The text of a ties table that ties `shade1` to no code, in the deliverable that holds it.
fn tie_of_shade(story: &Story) -> String {
    let shade = story.node("part1.shade1");
    format!(
        "# fair-ties 1\n{shade}\t{}\t\tnone\tworker\n",
        story.holder(shade)
    )
}

#[test]
fn a_ties_edit_of_what_a_limited_host_leaves_out_waits_for_a_host_that_works_on_it() {
    let story = two_notes(true).working_on(&["part0"]);
    let (before, shade) = (story.head(), story.node("part1.shade1"));
    let ties = RepoPath::from(&DesignFile::Ties);
    let mut host = Host::start(&story);
    edited(
        &mut host,
        &[(ties.as_str(), Some(tie_of_shade(&story).as_str()))],
    );
    let rows = story.left_out(&story.head());
    assert_eq!(
        rows.iter().map(Row::at).collect::<Vec<_>>(),
        [&RowAt::Node(shade)],
        "{:?}",
        host.said
    );
    widened(&mut host);
    drop(host);
    assert_eq!(story.left_out(&story.head()), rows);

    // A host that leaves the deliverable out too reads from its own last land.
    let landed = story.engine.first_tip(&story.repo, &story.head()).unwrap();
    assert_ne!(landed, before);
    assert_eq!(story.reads_from(), landed);

    let story = story.working_on(&[]);
    assert_eq!(story.reads_from(), before);
    let mut host = next_host(&story);
    host.read();
    let start = host.working("summary");
    let tasks = host.carrying.slot().change().unwrap().tasks();
    assert!(
        tasks.iter().all(|task| task.direction == Direction::Back),
        "{tasks:?}"
    );
    let verdict = host.hand(&start, Diff::new(), StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(story.left_out(&story.head()), []);
    drop(host);
    assert_ne!(story.reads_from(), before);
}

#[test]
fn a_ties_edit_that_a_person_takes_back_waits_for_nobody() {
    let story = two_notes(true).working_on(&["part0"]);
    let ties = RepoPath::from(&DesignFile::Ties);
    let mut host = Host::start(&story);
    let empty = "# fair-ties 1\n";
    for text in [&tie_of_shade(&story), empty] {
        edited(&mut host, &[(ties.as_str(), Some(text))]);
    }
    assert_eq!(story.left_out(&story.head()), []);
}

#[test]
fn a_squash_of_a_left_out_edit_is_read_from_before_it() {
    let story = two_notes(true).working_on(&["part0"]);
    let before = story.head();
    let ties = RepoPath::from(&DesignFile::Ties);
    let mut host = Host::start(&story);
    edited(
        &mut host,
        &[
            (ties.as_str(), Some(tie_of_shade(&story).as_str())),
            (LEFT, Some("By hand.\n")),
        ],
    );
    widened(&mut host);
    drop(host);
    assert_eq!(story.left_out(&story.head()).len(), 2);
    let at = story.dir.path();
    let (base, tip) = (before.to_string(), story.head().to_string());
    git(at, &["switch", "--quiet", "-c", "squashed", &base]);
    git(at, &["merge", "--quiet", "--squash", &tip]);
    git(at, &["commit", "--quiet", "-m", "Squash"]);
    assert_eq!(story.working_on(&[]).reads_from(), before);
}

#[test]
fn a_left_out_edit_is_read_from_before_it_however_many_edits_follow() {
    let story = two_notes(true).working_on(&["part0"]);
    let before = story.head();
    let mut host = Host::start(&story);
    edited(&mut host, &[(LEFT, Some("By hand.\n"))]);
    widened(&mut host);
    drop(host);
    let at = story.dir.path();
    for edit in 0..101 {
        write(&at.join(LEFT), &format!("By hand, edit {edit}.\n"));
        git(at, &["commit", "--quiet", "-a", "-m", "A later edit"]);
    }
    assert_eq!(story.working_on(&[]).reads_from(), before);
}

#[test]
fn a_file_added_to_what_a_limited_host_leaves_out_waits_for_a_host_that_works_on_it() {
    let mut files = vec![("design/project.fair".to_owned(), "# fair 1.0\n".to_owned())];
    for at in 0..2 {
        files.push((
            format!("design/part{at}/draft.fair"),
            format!("# fair\nvia deliver.draft {{ path = \"../out{at}\" }}\nenum shade{at} = light | dark\n"),
        ));
    }
    let of = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let (shapes, heard) = (of.shapes.clone(), of.heard.clone());
    let target = Box::new(note::DirDrafts(of));
    let story = carried(Story::with_target(
        &files,
        Vec::new(),
        target,
        shapes,
        heard,
    ));
    let story = story.working_on(&["part0"]);
    let before = story.head();
    let added = fair_base::fixed!(RepoPath, "out1/extra.txt");
    let mut host = Host::start(&story);
    edited(&mut host, &[(added.as_str(), Some("By hand.\n"))]);
    let rows = story.left_out(&story.head());
    assert_eq!(
        rows.iter().map(Row::at).collect::<Vec<_>>(),
        [&RowAt::Path(added.clone())],
        "{:?}",
        host.said
    );
    drop(host);

    let story = story.working_on(&[]);
    assert_eq!(story.reads_from(), before);
    let mut host = next_host(&story);
    host.read();
    let start = host.working("draft");
    let verdict = host.hand(&start, Diff::new(), StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(story.left_out(&story.head()), []);
    let record = CarryRecord::at(
        &story.repo.at(&story.head()).unwrap(),
        story.engine.layers(),
    );
    assert!(record.unwrap().outputs().contains_key(&added));
}

#[test]
fn a_left_out_edit_that_the_next_host_keeps_closes_its_row_as_it_is_kept() {
    let story = two_notes(false).working_on(&["part0"]);
    let mut host = Host::start(&story);
    edited(&mut host, &[(LEFT, Some("By hand.\n"))]);
    assert_eq!(story.left_out(&story.head()).len(), 1, "{:?}", host.said);
    widened(&mut host);
    drop(host);

    let story = story.working_on(&[]);
    let mut host = next_host(&story);
    host.read();
    let landed = host.landed();
    let Some((_, kept)) = landed.iter().find(|(kind, _)| *kind == JobCommit::Rows) else {
        panic!("a rows commit keeps the edit: {landed:?}");
    };
    let text = story.text(kept, &Rows::path()).unwrap();
    assert!(text.contains("hand-edit"), "{text}");
    assert_eq!(story.left_out(kept), []);
}

#[test]
fn a_left_out_layer_that_fails_leaves_the_rows_standing_and_a_whole_check_runs_once_for_a_tree() {
    let files = [
        (
            "design/project.fair",
            "# fair 1.0\nenum color = red | green\n",
        ),
        (
            "design/part0/draft.fair",
            "# fair\nvia deliver.draft { path = \"../out\" }\nenum shade = light | dark\n",
        ),
        (
            "design/part1/note.fair",
            "# fair\nvia deliver.note { path = \"../notes\" }\nenum tone = low | high\n",
        ),
        ("unchecked.txt", "wrong\n"),
    ];
    let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
    let story = Story::new(&files, Vec::new());
    let tree = story.repo.at(&story.head()).unwrap();
    let whole = (story.engine.design_check().check(tree.at().unwrap())).unwrap();
    let open = Rows::from(
        (whole.findings().unwrap().iter())
            .filter_map(Row::found)
            .collect::<Vec<_>>(),
    );
    assert_eq!(open.iter().count(), 1, "{open:?}");
    let story = story.working_on(&["part0"]);
    let rechecked = || {
        let (head, engine) = (story.head(), &story.engine);
        let tree = story.repo.at(&head).unwrap();
        let run = engine.design_check().check(tree.at().unwrap()).unwrap();
        let record = CarryRecord::at(&tree, engine.layers()).unwrap();
        let found = fair_layer::Found::none();
        (engine.recheck(&story.repo, (&head, &run), &record, &open, found)).unwrap()
    };
    assert_eq!(rechecked(), open);
    assert_eq!(rechecked(), open);
    assert_eq!(story.engine.whole_checks(), 1);

    story.edit(&[("unchecked.txt", Some("fails\n"))], "Break the check");
    assert_eq!(rechecked(), open);
}
