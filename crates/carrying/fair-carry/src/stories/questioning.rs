//! A critique of a design, and building on it. Readers who may write nothing
//! question the design by themselves, and what they find stays open on it. A
//! run that builds on the design has one worker take that up, and has other
//! readers question what came of it, until they find nothing or the run built
//! on it as often as it may.

use super::designing::{
    DESIGN, SOURCE, answer, due, files, next_is, run, settled, story, story_of,
};
use super::results::disagreement_on;
use super::{Host, Said, StatedTies, Story, Verdict, note};
use crate::TaskStart;
use fair_layer::DesignWork;
use fair_project::{Diff, Due};

/// The starts of the tasks that do `work`, which are all that is at work.
fn all_at(host: &Host<'_>, work: DesignWork) -> Vec<TaskStart> {
    let starts: Vec<TaskStart> = host.working.values().cloned().collect();
    for start in &starts {
        let run = host.carrying.state.tasks.get(start.task).unwrap();
        assert_eq!(run.design_work(), Some(work), "{:?}", host.said);
        let may = if work.writes() {
            crate::DesignAccess::Edits
        } else {
            crate::DesignAccess::Reads
        };
        assert_eq!(start.design, Some(may));
    }
    starts
}

/// The readers of a critique at work, who may write nothing, hand back their answers: the first reports `finds` on the node `next`, where it finds something.
fn question(host: &mut Host<'_>, finds: Option<&str>) {
    let readers = all_at(host, DesignWork::Critique);
    assert_eq!(readers.len(), 2, "two read apart: {:?}", host.said);
    assert_ne!(readers[0].seat, readers[1].seat);
    if let Some(text) = finds {
        let report = disagreement_on("next", text);
        let told = host.carrying.mover().reported(readers[0].task, report);
        host.go(told.unwrap().0);
    }
    for reader in readers {
        let run = host.carrying.state.tasks.get(reader.task).unwrap();
        assert_eq!(run.entry().batch().unwrap().grant(), []);
        let verdict = host.hand(&reader, Diff::new(), StatedTies::default());
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
}

/// The one worker who builds on the design, told of the finding `finds`, closes it and hands back the design saying `design`.
fn build(host: &mut Host<'_>, finds: &str, design: &str) {
    let starts = all_at(host, DesignWork::BuildOn);
    let [start] = starts.as_slice() else {
        panic!("one builds on it: {starts:?}");
    };
    let story = host.story;
    let brief = (host.carrying).brief(&story.engine, &story.repo, start.task);
    let brief = brief.unwrap().to_string();
    assert!(brief.contains(finds), "{brief}");
    let row = (host.opened().into_iter().rev())
        .find(|row| *row.at() == fair_layer::RowAt::Node(story.node("next")))
        .expect("the finding is open");
    let close = fair_project::Report::Close {
        key: row.id(),
        reason: fair_project::NonBlankWords::try_from(super::sent("it says so now")).unwrap(),
    };
    let told = host.carrying.mover().reported(start.task, close);
    host.go(told.unwrap().0);
    let verdict = answer(host, start, Some(design));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

/// The notes that read the design are written again, saying `text`, before anybody questions it.
fn carry_on(host: &mut Host<'_>, text: &str) {
    let start = host.working("summary");
    let file = host.story.file_of(&host.stage(start.task));
    let notes = host.story.writing(file, &format!("{text}.\n"));
    let verdict = host.hand(&start, notes, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

fn design_at_head(story: &Story) -> String {
    (story.text(&story.head(), &SOURCE.parse().unwrap())).unwrap()
}

/// Nothing is left of the run, and the job settled.
fn ended(host: &Host<'_>) {
    assert!(host.carrying.state.owed().design().is_none());
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().settled(), Some(&host.story.head()));
}

#[test]
fn a_critique_writes_nothing_and_leaves_what_it_finds_open() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    run(&mut host, note::StoryLayer::Critique);
    question(&mut host, Some("which size follows the last one"));
    assert_eq!(design_at_head(&story), DESIGN);
    ended(&host);

    // Whoever builds on it takes up what is open, and another critique is not asked first.
    run(&mut host, note::StoryLayer::BuildOn);
    build(
        &mut host,
        "which size follows the last one",
        &next_is("2 + of_size"),
    );
}

#[test]
fn a_design_is_built_on_until_its_readers_find_nothing() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    run(&mut host, note::StoryLayer::BuildOn);
    question(&mut host, Some("which size follows the last one"));
    let more = format!("{DESIGN}fn is_largest(of_size: int) → bool = of_size = 9\n");
    build(
        &mut host,
        "which size follows the last one",
        &more.replace("of_size + 1", "of_size + 2"),
    );
    carry_on(&mut host, "Three");
    // The code stood for what the design said before, so it is not taken for the code of this.
    assert_eq!(due(&story, "next"), Some(Due::Changed));

    question(&mut host, None);
    assert!(design_at_head(&story).contains("fn is_largest"));
    ended(&host);
}

#[test]
fn a_design_whose_readers_always_find_something_is_built_on_twice() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    run(&mut host, note::StoryLayer::BuildOn);
    for (finds, says) in [("one", "of_size + 2"), ("two", "of_size + 3")] {
        question(&mut host, Some(finds));
        build(&mut host, finds, &next_is(says));
        carry_on(&mut host, finds);
    }
    question(&mut host, Some("three"));
    ended(&host);
    let stands = (host.said.iter().rev()).find_map(|said| match said {
        Said::Opened(rows) => Some(rows.len()),
        _ => None,
    });
    assert_eq!(stands, Some(1), "what was found last stays open");
}

/// A machine for which the design check cannot decide that each run of it ends.
const SHELF: &str = "\
use std.observed { outside }
component clock
  via outside
flow clock → desk { event.night }
enum shelf = kept | free
enum event = night
record Desk { shelf: shelf, nights: int } where 0 ≤ nights
component desk
  var d: Desk
  machine lending over d.shelf on event initial kept terminal free otherwise stay
    kept on night
      | d.nights < 3 → stay do wait
      | else → free
  effect wait writes d.nights
    rule waited must then d.nights' := d.nights + 1
";

#[test]
fn what_the_check_finds_is_built_on_too() {
    let mut files = files();
    for (_, text) in files.iter_mut().filter(|(path, _)| path == SOURCE) {
        text.push_str(SHELF);
    }
    let story = story_of(&files);
    let mut host = settled(&story, &["next", "twice"]);
    run(&mut host, note::StoryLayer::BuildOn);
    let starts = all_at(&host, DesignWork::BuildOn);
    let [start] = starts.as_slice() else {
        panic!("one builds on it: {starts:?}");
    };
    let brief = (host.carrying).brief(&story.engine, &story.repo, start.task);
    let brief = brief.unwrap().to_string();
    assert!(brief.contains("machines.end_undecided"), "{brief}");
    let rests = SHELF.replace(
        "  effect wait",
        "    via rests { at = { kept } }\n  effect wait",
    );
    let built = format!("{}{rests}", next_is("2 + of_size"));
    let verdict = answer(&mut host, start, Some(&built));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    carry_on(&mut host, "Three");

    // The host read the check's rows again, so what the worker answered is no reason to build once more.
    question(&mut host, None);
    ended(&host);
    let rows = story.text(&story.head(), &crate::Rows::path());
    assert_eq!(rows, None, "{} {:?}", design_at_head(&story), host.said);
}

#[test]
fn a_choice_left_to_a_person_is_outdated_once_the_design_answers_it() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    run(&mut host, note::StoryLayer::Critique);
    let readers = all_at(&host, DesignWork::Critique);
    let at = fair_project::FindingAt::Named("spare".parse().unwrap());
    let major = super::settle::major_at(at, "how many shelves stay free");
    let told = host.carrying.mover().reported(readers[0].task, major);
    host.go(told.unwrap().0);
    question(&mut host, None);
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().outdated().len(), 0);

    let answered = DESIGN.replace("spare: int = 3", "spare: int = 4");
    host.follow(&[(SOURCE, Some(&answered))], "Keep four shelves free");
    carry_on(&mut host, "Four");
    assert_eq!(host.carrying.slot().outdated().len(), 1, "{:?}", host.said);
}

#[test]
fn a_choice_on_a_node_that_its_worker_adds_reaches_the_person() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    run(&mut host, note::StoryLayer::Critique);
    question(&mut host, Some("how many shelves may stay empty"));
    run(&mut host, note::StoryLayer::BuildOn);
    let starts = all_at(&host, DesignWork::BuildOn);
    let [start] = starts.as_slice() else {
        panic!("one builds on it: {starts:?}");
    };
    let hole = "const most_empty: int = ?\nfn is_bare(empty: int) → bool = empty > most_empty\n";
    let design = format!("{DESIGN}{hole}");
    let leaves = |host: &mut Host<'_>, at: &str| {
        let at = fair_project::FindingAt::Named(at.parse().unwrap());
        let major = super::settle::major_at(at, "how many shelves may stay empty");
        let told = host.carrying.mover().reported(start.task, major);
        host.go(told.unwrap().0);
    };

    // Neither the design nor the result has this node, so the worker hears it while it holds the task.
    leaves(&mut host, "least_empty");
    let verdict = answer(&mut host, start, Some(&design));
    let Verdict::SentBack { refused } = &verdict else {
        panic!("{verdict:?}");
    };
    assert!(format!("{refused:?}").contains("finding 1"), "{refused:?}");

    leaves(&mut host, "most_empty");
    build(&mut host, "how many shelves may stay empty", &design);
    carry_on(&mut host, "As many as you say");
    question(&mut host, None);
    assert!(host.working.is_empty(), "{:?}", host.said);
    let rows = story.text(&story.head(), &crate::Rows::path()).unwrap();
    let choice = format!("^{}\treported:major", story.node("most_empty"));
    assert!(rows.contains(&choice), "{rows}");
}
