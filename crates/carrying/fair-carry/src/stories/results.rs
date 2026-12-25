//! A result accepted on its checks, and a worker's report on a placed node,
//! each driven through the stories' host.

use super::{Host, PROJECT, SUMMARY, Said, StatedTies, Story, Verdict, ended};
use fair_os::End;

/// The check the notes deliverable declares, which each result and each settle runs.
pub(super) const CHECK: &str =
    "deliver.check notes_check { program = \"check-notes\", args = [] }\n";

/// The files of a project that declares its check, and no extra node yet, beside `others`.
pub(super) fn checked(others: &[(String, String)]) -> Vec<(String, String)> {
    let mut files = vec![(
        "design/project.fair".to_owned(),
        format!("{PROJECT}{CHECK}"),
    )];
    files.extend(others.iter().cloned());
    files
}

/// A report of a disagreement at `at`, in `text`.
pub(super) fn disagreement_at(
    at: fair_project::FindingAt,
    text: &str,
) -> fair_project::Report<crate::RowId> {
    fair_project::Report::Open {
        targets: Vec::new(),
        at,
        kind: fair_base::ReportKind::DISAGREEMENT,
        text: fair_project::NonBlankWords::try_from(super::sent(text)).unwrap(),
        suggested: fair_base::SentWords::default(),
    }
}

/// `runs` passing runs of the declared check.
pub(super) fn passing(runs: usize) -> Vec<End> {
    (0..runs).map(|_| ended(0, "fine")).collect()
}

/// A report of a disagreement on the file `path`, in `text`.
pub(super) fn disagreement_on(path: &str, text: &str) -> fair_project::Report<crate::RowId> {
    disagreement_at(fair_project::FindingAt::Named(path.parse().unwrap()), text)
}

#[test]
fn a_result_whose_worker_closes_its_listed_row_is_accepted_with_no_review_and_the_row_closes() {
    let story = Story::new(&checked(&super::sourced()[1..]), passing(12));
    let mut host = Host::start(&story);

    // The first change lands with a row its worker reported, which stays open.
    let first = host.working("summary");
    let report = disagreement_on("notes/summary.txt", "the colors are not named");
    let (next, _) = host.carrying.mover().reported(first.task, report).unwrap();
    host.go(next);
    host.work("Two colors.\n");
    let row = (host.opened().into_iter().next()).expect("the report opened a row");

    // A person adds a node, and the change they ask begins.
    let with_node = format!("{PROJECT}{CHECK}enum size = small | large\n");
    host.follow(&[("design/project.fair", Some(&with_node))], "Add a node");
    let start = host.working("summary");

    // Its first hand back is accepted with no review, and its worker closes the listed row.
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let close = fair_project::Report::Close {
        key: row.id(),
        reason: fair_project::NonBlankWords::try_from(super::sent("the colors are named")).unwrap(),
    };
    let (next, _) = host.carrying.mover().reported(start.task, close).unwrap();
    host.go(next);
    let next = host.handed(&start, written, StatedTies::default());
    host.go(next);
    assert!(host.reviews_opened.is_empty(), "{:?}", host.reviews_opened);
    assert!(
        matches!(host.verdict(start.task), Verdict::Holds { .. }),
        "{:?}",
        host.said
    );

    // As the change lands, the row closes.
    assert!(
        host.said.iter().any(|said| matches!(
            said,
            Said::Closed(rows) if rows.iter().any(|closed| closed.id() == row.id())
        )),
        "{:?}",
        host.said
    );
}

#[test]
fn a_result_whose_change_adds_a_node_with_no_rule_is_accepted_on_its_checks_with_no_review() {
    let story = Story::new(&checked(&[]), passing(8));
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    let with_node = format!("{PROJECT}{CHECK}enum size = small | large\n");
    host.follow(&[("design/project.fair", Some(&with_node))], "Add a node");
    let start = host.working("summary");

    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let next = host.handed(&start, written, StatedTies::default());
    host.go(next);
    assert!(host.reviews_opened.is_empty(), "{:?}", host.reviews_opened);
    assert!(
        matches!(host.verdict(start.task), Verdict::Holds { .. }),
        "{:?}",
        host.said
    );
}

/// A story whose design places `listed` in the list's file and `summed` in the summary's, whose first change landed, then a person's edit that adds a node, and the summary task it begins.
fn placing(story: &Story) -> (Host<'_>, crate::TaskStart) {
    let mut host = Host::start(story);
    host.work("Two colors.\n");
    // The nodes placed after the first land have no item in the notes, so the job carries them once more before the edit.
    host.work("Two colors.\n");
    let edited = format!(
        "{}enum size = small | large\n",
        placed_design().replace("c | d", "c | d | e")
    );
    host.follow(&[("design/project.fair", Some(&edited))], "Add a node");
    let start = host.working("summary");
    (host, start)
}

/// A design of two nodes the note target places in its files after a land.
fn placed_design() -> String {
    format!("{PROJECT}enum listed = a | b\nenum summed = c | d\n")
}

/// A story over [`placed_design`], whose layers take findings as `findings` says.
fn placed_story(findings: super::note::Findings) -> Story {
    let notes = super::note::StoryNotes {
        findings,
        ..Default::default()
    };
    Story::with(
        &[("design/project.fair".to_owned(), placed_design())],
        Vec::new(),
        notes,
    )
}

/// What the engine told the reporting worker its last report came to.
fn reported_as(host: &Host<'_>) -> Option<crate::ReportOutcome> {
    (host.told.iter()).rev().find_map(|(_, tell)| match tell {
        super::Tell::Reported(said) => Some(said.outcome.clone()),
        _ => None,
    })
}

/// `task`'s worker reports a disagreement on the node `node`.
fn reporting(host: &mut Host<'_>, task: crate::TaskId, node: &str) {
    let report = disagreement_on(node, "nothing realizes the node");
    let (next, _) = host.carrying.mover().reported(task, report).unwrap();
    host.go(next);
}

#[test]
fn a_disagreement_on_a_node_placed_in_a_file_another_task_writes_opens_no_row_and_wakes_that_task()
{
    let story = placed_story(super::note::Findings::Taken);
    let (mut host, start) = placing(&story);
    let before = host.tasks().len();

    // `listed` is placed in the list's file, which no item carries, and the list takes findings.
    reporting(&mut host, start.task, "listed");
    assert_eq!(
        reported_as(&host),
        Some(crate::ReportOutcome::Woke),
        "{:?}",
        host.said
    );
    assert!(host.tasks().len() > before, "{:?}", host.tasks());
    host.work("Two colors again.\n");
    assert!(host.opened().is_empty(), "{:?}", host.opened());
}

#[test]
fn a_disagreement_on_a_node_placed_in_a_file_its_own_task_writes_is_refused_naming_the_file() {
    let story = placed_story(super::note::Findings::Taken);
    let (mut host, start) = placing(&story);

    // `summed` is placed in the summary's file, which the reporting task writes.
    reporting(&mut host, start.task, "summed");
    let Some(crate::ReportOutcome::Refused(crate::ReportRefused(
        crate::task::ReportRefusedKind::Placed { path, .. },
    ))) = reported_as(&host)
    else {
        panic!("the report is refused: {:?}", host.said);
    };
    assert_eq!(path.as_str(), "notes/summary.txt");
    host.work("Two colors again.\n");
    assert!(host.opened().is_empty(), "{:?}", host.opened());
}

#[test]
fn a_disagreement_on_a_node_placed_where_no_layer_takes_findings_opens_its_row() {
    let story = placed_story(super::note::Findings::Left);
    let (mut host, start) = placing(&story);

    reporting(&mut host, start.task, "summed");
    assert!(
        matches!(reported_as(&host), Some(crate::ReportOutcome::Opened(_))),
        "{:?}",
        host.said
    );
    host.work("Two colors again.\n");
    let summed = story.node("summed");
    let opened = host.opened();
    let row = opened
        .iter()
        .find(|row| row.at().node() == Some(summed))
        .unwrap_or_else(|| panic!("the report opened a row: {opened:?}"));

    // The row is not major, so it holds no tip: it stays open as a report.
    assert!(
        !host
            .said
            .iter()
            .any(|said| matches!(said, Said::Owed { rows, .. } if rows.contains(&row.id()))),
        "{:?}",
        host.said
    );
}
