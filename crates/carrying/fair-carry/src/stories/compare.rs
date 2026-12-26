//! The comparisons of a quiet tip: a node whose code or text changed since
//! someone compared the two is compared again, by a worker who may correct the
//! design; a corrected node is compared by another; a fault of the code opens
//! a row; and a comparison no worker finishes asks nobody and ends.

use super::answered::{look, tie};
use super::results::disagreement_on;
use super::{Host, RepoPath, Said, StatedTies, Story, Verdict, note};
use crate::TaskStart;
use fair_project::{Diff, Due};

const LIB: &str = "src/lib.rs";
const SOURCE: &str = "design/code/source.fair";

const DESIGN: &str = "\
# fair
via deliver.source { path = \"../src\" }
fn next(of_size: int) → int = of_size + 1
fn twice(of_size: int) → int = of_size + of_size
";

const CODE: &str = "\
pub fn next(x: i64) -> i64 {
    x + 1
}
pub fn twice(x: i64) -> i64 {
    x * 2
}
";

/// A story whose nodes `next` and `twice` the functions of those names carry, `looked` of them compared with their code as both stand, its notes carried and its tip settled.
fn carried<'s>(story: &'s Story, looked: &[&str]) -> Host<'s> {
    tie(story, &["next", "twice"]);
    look(story, looked);
    Host::start(story)
}

fn story() -> Story {
    let notes = note::StoryNotes {
        back: true,
        ..note::StoryNotes::default()
    };
    let mut files = super::sourced();
    files.retain(|(path, _)| path != SOURCE && path != LIB);
    files.push((SOURCE.to_owned(), DESIGN.to_owned()));
    files.push((LIB.to_owned(), CODE.to_owned()));
    let (shapes, heard) = (notes.shapes.clone(), notes.heard.clone());
    let target = Box::new(note::ComparedSource(notes));
    Story::with_target(&files, Vec::new(), target, shapes, heard)
}

/// Why `node` is due a comparison at the head.
fn due(story: &Story, node: &str) -> Option<Due> {
    let tree = story.repo.at(&story.head()).unwrap();
    let compared = tree.at().unwrap().compared().unwrap();
    compared.due(story.node(node)).map(|(why, _)| why)
}

/// The nodes the one comparison at work asks about, with its start.
fn comparing(host: &Host<'_>) -> (Vec<fair_base::NodeKey>, TaskStart) {
    let start = host.working("link");
    assert_eq!(start.design, Some(crate::DesignAccess::Edits));
    let run = host.carrying.state.tasks.get(start.task).unwrap();
    let asked = crate::compare::compared_by(run.entry().batch()).unwrap();
    (asked.keys().copied().collect(), start)
}

/// `start`'s worker hands back the design with `next` saying `says`, or nothing written.
fn answer(host: &mut Host<'_>, start: &TaskStart, says: Option<&str>) -> Verdict {
    let diff = says.map_or_else(Diff::new, |says| {
        let text = DESIGN.replace("of_size + 1", says);
        let path: RepoPath = SOURCE.parse().unwrap();
        host.story.writing(path, &text)
    });
    host.hand(start, diff, StatedTies::default())
}

/// A person changes what the function `next` does, as an override reads it.
fn skip_one(host: &mut Host<'_>) {
    let code = CODE.replace("x + 1", "x + 2");
    host.edit(&[(LIB, Some(&code))], "Skip one");
    if host.reader.is_some() {
        host.read();
    }
}

#[test]
fn a_node_whose_code_changed_is_compared_and_corrected_and_another_worker_compares_the_correction()
{
    let story = story();
    let mut host = carried(&story, &["next", "twice"]);
    host.work("Two.\n");
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));

    skip_one(&mut host);
    assert_eq!(due(&story, "next"), Some(Due::Changed));
    let (asked, start) = comparing(&host);
    assert_eq!(asked, [story.node("next")]);
    let verdict = answer(&mut host, &start, Some("of_size + 2"));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // The notes read the design, so they are carried on before anyone looks at the correction.
    assert_eq!(due(&story, "next"), Some(Due::Changed));
    host.work("Two still.\n");
    let (asked, again) = comparing(&host);
    assert_eq!(asked, [story.node("next")]);
    assert_ne!(again.seat, start.seat);
    let verdict = answer(&mut host, &again, None);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(due(&story, "next"), None);
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}

#[test]
fn a_fault_of_the_code_opens_a_row_and_the_node_is_not_asked_again() {
    let story = story();
    let mut host = carried(&story, &["next", "twice"]);
    host.work("Two.\n");
    skip_one(&mut host);
    let (_, start) = comparing(&host);
    let report = disagreement_on("next", "1 is followed by 3");
    let (next, _) = host.carrying.mover().reported(start.task, report).unwrap();
    host.go(next);
    let verdict = answer(&mut host, &start, None);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    let next_node = fair_layer::RowAt::Node(story.node("next"));
    assert!(
        (host.opened().iter()).any(|row| *row.at() == next_node),
        "{:?}",
        host.said
    );
    assert_eq!(due(&story, "next"), None);
    assert!(host.working.is_empty(), "{:?}", host.said);
}

#[test]
fn a_node_nobody_compared_is_asked_about_once_for_an_edit() {
    let story = story();
    let mut host = carried(&story, &["next"]);
    host.work("Two.\n");
    let (asked, start) = comparing(&host);
    assert_eq!(asked, [story.node("twice")]);
    let _ = answer(&mut host, &start, None);
    assert_eq!(due(&story, "twice"), None);
    assert!(host.working.is_empty(), "{:?}", host.said);
}

#[test]
fn a_correction_that_breaks_the_design_goes_back_and_a_comparison_nobody_finishes_asks_no_person() {
    let story = story();
    let mut host = carried(&story, &["next", "twice"]);
    host.work("Two.\n");
    skip_one(&mut host);
    let before = story.head();
    let mut handed = 0;
    while host.carrying.slot().change().is_some() {
        let (_, start) = comparing(&host);
        let _ = answer(&mut host, &start, Some("of_width + 2"));
        handed += 1;
        assert!(handed < 40, "the comparisons end: {:?}", host.said);
    }
    // Each round sends results back to a worker and then a stronger one, and none of them lands.
    assert!(handed > 3, "{handed}");
    assert_eq!(story.text(&story.head(), &SOURCE.parse().unwrap()), {
        story.text(&before, &SOURCE.parse().unwrap())
    });
    assert!(
        !(host.said.iter()).any(|said| matches!(said, Said::Stuck { .. })),
        "{:?}",
        host.said
    );
    assert!(host.asked.is_empty(), "{:?}", host.asked);
    assert_eq!(due(&story, "next"), Some(Due::Changed));
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}
