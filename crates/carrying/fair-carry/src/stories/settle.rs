//! A tip that does not settle while a major row stands on a node the job
//! changed, and settles beside a disagreement row that is not major, driven
//! through the stories' host.

use fair_form::Format as _;

use super::note::{Findings, StoryNotes, UNCHECKED};
use super::results::{CHECK, checked, disagreement_on, passing};
use super::{
    DesignFile, EditKind, Given, Host, PROJECT, RepoPath, SUMMARY, Said, StatedTies, Story, ended,
    sent,
};
use crate::{Checking, JobStands};

/// `PROJECT` with its declared check, and a third color.
fn with_blue() -> String {
    format!("{}{CHECK}", PROJECT.replace("green", "green | blue"))
}

/// The task of the summary layer hands back `text`.
fn hand_in(host: &mut Host<'_>, story: &Story, start: &crate::TaskStart, text: &str) {
    let written = story.writing(Story::notes(&SUMMARY), text);
    let next = host.handed(start, written, StatedTies::default());
    host.go(next);
}

/// A report of a major disagreement at `at`, in `text`, which only a person closes.
pub(super) fn major_at(
    at: fair_project::FindingAt,
    text: &str,
) -> fair_project::Report<crate::RowId> {
    fair_project::Report::Open {
        targets: Vec::new(),
        at,
        kind: fair_base::ReportKind::MAJOR,
        text: fair_project::NonBlankWords::try_from(super::sent(text)).unwrap(),
        suggested: fair_base::SentWords::default(),
    }
}

#[test]
fn a_disagreement_row_on_a_changed_node_does_not_hold_the_settle_and_wakes_no_fix_run() {
    let story = Story::new(&checked(&[]), passing(20));
    let color = story.node("color");
    let notes = story.notes_key(&story.head());
    let ties = RepoPath::from(&DesignFile::Ties);
    let placed = format!(
        "# fair-ties 1\n{color}\t{notes}:{SUMMARY}\t\tplaces\tworker\n{color}\t{notes}:{SUMMARY}\t\tcarries\tworker\n"
    );
    story.edit(&[(ties.as_str(), Some(&placed))], "Place color");
    let mut host = Host::start(&story);

    // The first change adds `color` and lands with a row its worker reported on the summary file that places it: the row stays open, and the tip settles with no fix run.
    let first = host.working("summary");
    let report = disagreement_on("notes/summary.txt", "the colors are not named");
    let (next, _) = host.carrying.mover().reported(first.task, report).unwrap();
    host.go(next);
    hand_in(&mut host, &story, &first, "Two colors.\n");
    assert!(!host.opened().is_empty(), "{:?}", host.said);
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert!(
        !host
            .said
            .iter()
            .any(|said| matches!(said, Said::Owed { .. })),
        "{:?}",
        host.said
    );
    let tip = story.head();
    assert_eq!(
        host.carrying.slot().stands(&crate::Head::On(tip.clone())),
        JobStands::Settled,
        "{:?}",
        host.said
    );
    assert!(
        host.said
            .iter()
            .any(|said| matches!(said, Said::Settled(at) if *at == tip)),
        "{:?}",
        host.said
    );
}

#[test]
fn a_major_row_on_a_changed_node_holds_the_settle_and_wakes_no_fix_run() {
    let story = Story::new(&checked(&[]), passing(20));
    let color = story.node("color");
    let notes = story.notes_key(&story.head());
    let ties = RepoPath::from(&DesignFile::Ties);
    let placed = format!(
        "# fair-ties 1\n{color}\t{notes}:{SUMMARY}\t\tplaces\tworker\n{color}\t{notes}:{SUMMARY}\t\tcarries\tworker\n"
    );
    story.edit(&[(ties.as_str(), Some(&placed))], "Place color");
    let mut host = Host::start(&story);

    let first = host.working("summary");
    let at = fair_project::FindingAt::Named("notes/summary.txt".parse().unwrap());
    let (next, _) = (host.carrying.mover())
        .reported(first.task, major_at(at, "the colors are not named"))
        .unwrap();
    host.go(next);
    hand_in(&mut host, &story, &first, "Two colors.\n");
    let row = (host.opened().into_iter().next()).expect("the report opened a row");
    let tip = story.head();
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert!(
        host.said.iter().any(|said| matches!(
            said,
            Said::Owed { at, rows, .. } if *at == tip && *rows == [row.id()]
        )),
        "{:?}",
        host.said
    );
    let slot = host.carrying.slot();
    assert_eq!(slot.settled(), None);
    assert_eq!(slot.stands(&crate::Head::On(tip)), JobStands::Owing);
}

#[test]
fn a_major_row_stands_owing_beside_a_failed_check() {
    // The first change takes two runs (its result's check and its settle), the second result's check one, and the settle that follows fails.
    let mut runs = passing(3);
    runs.push(ended(1, "the check failed"));
    runs.extend(passing(8));
    let story = Story::new(&checked(&[]), runs);
    let mut host = Host::start(&story);

    // The first change lands with a row on `color`, which no code is tied to.
    let first = host.working("summary");
    let at = fair_project::FindingAt::Named("color".parse().unwrap());
    let report = major_at(at, "the colors are not named");
    let (next, _) = host.carrying.mover().reported(first.task, report).unwrap();
    host.go(next);
    hand_in(&mut host, &story, &first, "Two colors.\n");
    let row = host
        .opened()
        .into_iter()
        .next()
        .expect("the report opened a row");

    // A person changes `color`, and the settle of the change that follows finds the row standing on it.
    host.follow(
        &[("design/project.fair", Some(&with_blue()))],
        "Add a color",
    );
    let start = host.working("summary");
    hand_in(&mut host, &story, &start, "Three colors.\n");

    let tip = story.head();
    assert!(
        host.said.iter().any(|said| matches!(
            said,
            Said::ChecksFailed { at, failed, .. } if *at == tip && !failed.is_empty()
        )),
        "{:?}",
        host.said
    );
    assert!(
        host.said.iter().any(|said| matches!(
            said,
            Said::Owed { at, rows, .. } if *at == tip && *rows == [row.id()]
        )),
        "{:?}",
        host.said
    );
    let slot = host.carrying.slot();
    assert_eq!(slot.settled(), None);
    assert_eq!(slot.stands(&crate::Head::On(tip)), JobStands::Owing);
}

/// The ids of the `unchanged:` rows the slot asks a person to decide.
fn unchanged_asked(host: &Host<'_>) -> Vec<crate::RowId> {
    (host.carrying.slot().decisions().iter())
        .filter_map(|decision| match decision {
            crate::Decision::Unchanged { row } => Some(row.id()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_persons_agree_on_an_unchanged_row_holds_while_its_rows_commit_lands_under_their_next_commit() {
    let story = Story::new(&super::sourced(), Vec::new());
    let tied = story.tie_shade();
    let mut host = Host::on(&story, crate::Carrying::default(), &tied);
    host.work("Two colors.\n");
    let findings: RepoPath = ".fair/findings".parse().unwrap();
    let open = || story.text(&story.head(), &findings).unwrap_or_default();

    // A person changes `shade`, and the summary's worker answers that the code carries it as it stands: the change lands, and its `unchanged` row waits on the person.
    let dim = "# fair\nvia deliver.source { path = \"../src\" }\nenum shade = light | dark | dim\n";
    host.follow(&[("design/code/source.fair", Some(dim))], "Add dim");
    let start = host.working("summary");
    let answer = fair_project::Report::Open {
        targets: Vec::new(),
        at: fair_project::FindingAt::Named("shade".parse().unwrap()),
        kind: fair_base::ReportKind::UNCHANGED,
        text: fair_project::NonBlankWords::try_from(sent("shade's code carries dim")).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    let (next, _) = host.carrying.mover().reported(start.task, answer).unwrap();
    host.go(next);
    hand_in(&mut host, &story, &start, "Two colors.\n");
    let Ok([row]) = <[crate::RowId; 1]>::try_from(unchanged_asked(&host)) else {
        panic!("the answer waits on the person: {:?}", host.said);
    };
    assert!(open().contains("unchanged:"), "{}", open());

    // The person agrees. As the job ran it, the settle of the tip the rows commit replaces is read while that commit lands.
    host.holds = super::JobCommit::Rows;
    host.held = Some(Vec::new());
    let agree = crate::Decided::Agree {
        row,
        why: sent("The code carries dim."),
    };
    let next = (host.carrying.mover())
        .decided(agree, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    assert_eq!(unchanged_asked(&host), [], "{:?}", host.said);

    // The rows commit lands, and the person's next commit comes on top of it before the job settles it.
    let held = host.held.take().unwrap();
    let Ok([land]) = <[crate::LandAsk; 1]>::try_from(held) else {
        panic!("one rows commit lands: {:?}", host.said);
    };
    let ran = {
        let claim = fair_project::Repository::claim(story.dir.path())
            .unwrap()
            .unwrap();
        let writer = story.repo.writer(&claim).unwrap();
        land.land(&writer, &story.branch)
    };
    let size = format!("{PROJECT}enum size = small | large\n");
    story.edit(&[("design/project.fair", Some(&size))], "Add size");
    let next = host.carrying.mover().landed(ran);
    host.go(next);
    host.seen();
    assert!(!open().contains("unchanged:"), "{}", open());
    assert_eq!(unchanged_asked(&host), [], "{:?}", host.said);

    // The person's commit is carried, and the tip settles with nothing to decide.
    host.read();
    host.work("Two colors.\n");
    assert_eq!(unchanged_asked(&host), [], "{:?}", host.said);
    assert_eq!(
        host.carrying.slot().settled(),
        Some(&story.head()),
        "{:?}",
        host.said
    );
}

/// The words a person reads of each fact the host was told that says the gaps.
fn gaps_said(host: &Host<'_>) -> Vec<String> {
    (host.said.iter())
        .filter(|said| matches!(said, Said::Gaps { .. }))
        .map(|said| fair_base::Plainly(said).to_string())
        .collect()
}

/// What a reader of the status's JSON takes of it here.
#[derive(serde::Deserialize)]
struct Standing {
    gaps: Vec<String>,
}

/// The gaps the status holds at the head, as its JSON gives them.
fn gaps_standing(host: &Host<'_>, story: &Story) -> Vec<String> {
    let status = host.carrying.slot().status(&crate::Head::On(story.head()));
    let line = serde_json::to_vec(&status).unwrap();
    let fair_form::Json(Standing { gaps }) = fair_form::Json::read_bytes(&line).unwrap();
    gaps
}

/// Commits a person's edit of a file no layer writes, which the reader reads as a technical change, and asserts the tip settles at it.
fn technical(host: &mut Host<'_>, story: &Story, path: &str, text: Option<&str>) {
    host.edit(&[(path, text)], "Edit outside the design");
    if host.reader.is_some() {
        let given = Given {
            intent: sent("Edit outside the design."),
            kinds: [(path.parse().unwrap(), EditKind::TechnicalChange)].into(),
            ..Given::default()
        };
        let (next, _) = host.carrying.mover().reading(given).unwrap();
        host.go(next);
    }
    assert_eq!(
        host.carrying.slot().settled(),
        Some(&story.head()),
        "{:?}",
        host.said
    );
}

#[test]
fn a_person_who_asks_to_follow_an_output_again_as_the_settle_ends_has_the_tip_looked_at_again() {
    let story = Story::new(&checked(&[]), passing(30));
    let mut host = Host::start(&story);
    let first = host.working("summary");
    hand_in(&mut host, &story, &first, "Two colors.\n");

    // The tip's checks all pass, and the person answers before what they gave is recorded.
    let checking = checks_of_an_edit(&mut host, "Notes.\n");
    let path = Story::notes(&SUMMARY);
    let state = &mut host.carrying.state;
    (state.work.edit(&mut state.clock).departs)
        .insert(path.clone(), fair_base::said!("departs from the design"));
    let mut last = crate::Next::default();
    for ask in checking.asks() {
        last = host.checked(&checking, story.check(ask));
    }
    let again = (host.carrying.mover())
        .decided(
            crate::Decided::FollowAgain { path },
            fair_base::Speaker::Person,
        )
        .unwrap();
    host.held_checks = Some(Vec::new());
    host.go(again);
    host.go(last);

    // The answer unsettled the tip, so its checks are asked again before it settles.
    assert!(
        host.held_checks.is_some_and(|held| !held.is_empty()),
        "{:?}",
        host.said
    );
}

/// The checks the settle of a tip asks for, held back: a person's edit outside the design moved it.
fn checks_of_an_edit(host: &mut Host<'_>, readme: &str) -> Checking {
    host.held_checks = Some(Vec::new());
    host.edit(&[("README.md", Some(readme))], "Edit outside the design");
    read_edit(host);
    let Ok([checking]) = <[Checking; 1]>::try_from(host.held_checks.take().unwrap()) else {
        panic!("the tip's checks are asked: {:?}", host.said);
    };
    checking
}

/// A reader, where one is open, reads the edit as a technical change.
fn read_edit(host: &mut Host<'_>) {
    if host.reader.is_some() {
        let given = Given {
            intent: sent("Edit outside the design."),
            kinds: [("README.md".parse().unwrap(), EditKind::TechnicalChange)].into(),
            ..Given::default()
        };
        let (next, _) = host.carrying.mover().reading(given).unwrap();
        host.go(next);
    }
}

#[test]
fn a_tips_check_that_gives_no_verdict_is_asked_again_and_holds_the_settle() {
    let story = Story::new(&checked(&[]), passing(30));
    let mut host = Host::start(&story);
    let first = host.working("summary");
    hand_in(&mut host, &story, &first, "Two colors.\n");
    let checking = checks_of_an_edit(&mut host, "Notes.\n");
    let (lost, rest) = checking.asks().split_last().unwrap();

    host.held_checks = Some(Vec::new());
    let mut results = vec![lost.lost()];
    results.extend(rest.iter().map(|ask| story.check(ask)));
    for result in results {
        let next = host.checked(&checking, result);
        host.go(next);
    }
    let again = host.held_checks.take().unwrap();
    let [again] = &again[..] else {
        panic!("the check with no verdict is asked again: {again:?}");
    };
    let [ask] = again.asks() else {
        panic!("no other check is: {again:?}");
    };
    assert_eq!(ask.check(), lost.check());
    assert_eq!(host.carrying.slot().settled(), None);

    let next = host.checked(again, story.check(ask));
    host.go(next);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}

#[test]
fn a_tips_check_heard_again_does_not_change_what_it_first_said() {
    // The runs of the task and its settle, then the tip's, which fails once.
    let mut runs = passing(2);
    runs.extend([ended(1, "a note is empty"), ended(0, "fine")]);
    let story = Story::new(&checked(&[]), runs);
    let mut host = Host::start(&story);
    let first = host.working("summary");
    hand_in(&mut host, &story, &first, "Two colors.\n");
    let checking = checks_of_an_edit(&mut host, "Notes.\n");
    let (last, rest) = checking.asks().split_last().unwrap();

    for ask in [last, last].into_iter().chain(rest) {
        let next = host.checked(&checking, story.check(ask));
        host.go(next);
    }
    assert!(
        (host.said.iter()).any(|said| matches!(said, Said::ChecksFailed { .. })),
        "{:?}",
        host.said
    );
}

#[test]
fn a_commit_seen_past_a_tip_whose_checks_run_ends_its_settle() {
    let story = Story::new(&checked(&[]), passing(30));
    let mut host = Host::start(&story);
    let first = host.working("summary");
    hand_in(&mut host, &story, &first, "Two colors.\n");
    let checking = checks_of_an_edit(&mut host, "Notes.\n");
    let tip = story.head();
    let (last, rest) = checking.asks().split_last().unwrap();
    for ask in rest {
        let next = host.checked(&checking, story.check(ask));
        host.go(next);
    }

    // The watcher sees a commit, and the tip's last check ends before that commit is read.
    let past = story.edit(&[("README.md", Some("More notes.\n"))], "Edit again");
    let seen = (host.carrying.mover()).seen(crate::Head::On(past));
    let heard = host.checked(&checking, story.check(last));
    host.go(heard);
    host.go(seen);
    read_edit(&mut host);
    assert!(
        !(host.said.iter()).any(|said| matches!(said, Said::Settled(at) if *at == tip)),
        "{:?}",
        host.said
    );
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}

#[test]
fn a_tip_whose_passing_checks_move_the_findings_its_notes_show_waits_for_their_run() {
    let shows = PROJECT.replace(
        "\"../notes\" }",
        "\"../notes\", findings = { steps.up_to } }",
    );
    let notes = StoryNotes {
        findings: Findings::Taken,
        ..StoryNotes::default()
    };
    // The law is checked up to a size alone, which the design check says as a gap and passes.
    let sized = format!(
        "{shows}fn twice(n: int) = n × (n + 1) ≥ 0\n  via law\n  via upto {{ size = 3 }}\n"
    );
    let files = [("design/project.fair".to_owned(), sized)];
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = Host::start(&story);

    // The job starts before any check ran, so its first settle finds the gap. The run that owes finds each note as it should be, and the tip's checks run again.
    host.work("Two colors.\n");
    let at = |is: fn(&Said) -> bool| host.said.iter().position(is);
    let ran = at(|said| matches!(said, Said::Unplanned(_)));
    let settled = at(|said| matches!(said, Said::Settled(_)));
    assert!(ran.is_some() && ran < settled, "{:?}", host.said);
    assert_eq!(host.checks_ran, 2);
}

#[test]
fn a_settle_says_the_gaps_in_the_tool_once_for_each_change_of_their_set() {
    let files = checked(&[(UNCHECKED.to_string(), "alpha\n".to_owned())]);
    let story = Story::new(&files, passing(30));
    let mut host = Host::start(&story);

    // The first settle says the one gap the design check states, which fails nothing, and the status holds it.
    let first = host.working("summary");
    hand_in(&mut host, &story, &first, "Two colors.\n");
    let tip = story.head();
    assert_eq!(
        host.carrying.slot().settled(),
        Some(&tip),
        "{:?}",
        host.said
    );
    let said = gaps_said(&host);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("1 gap") && said[0].contains("alpha") && said[0].contains("fail nothing"),
        "{said:?}"
    );
    let standing = gaps_standing(&host, &story);
    assert!(
        standing.len() == 1 && standing[0].contains("alpha"),
        "{standing:?}"
    );

    // A settle of a new tip with the same gaps says nothing of them.
    technical(&mut host, &story, "README.md", Some("Notes.\n"));
    assert_eq!(gaps_said(&host).len(), 1, "{:?}", host.said);

    // A settle whose gaps differ says them again, every one.
    technical(&mut host, &story, UNCHECKED.as_str(), Some("alpha\nbeta\n"));
    let said = gaps_said(&host);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[1].contains("2 gap") && said[1].contains("alpha") && said[1].contains("beta"),
        "{said:?}"
    );

    // A restart keeps the set last said, so the next settle with the same gaps says nothing.
    let mut host = host.restarted();
    technical(&mut host, &story, "README.md", Some("More notes.\n"));
    assert!(gaps_said(&host).is_empty(), "{:?}", host.said);
    assert_eq!(gaps_standing(&host, &story).len(), 2);

    // Once no gap holds, the settle says so, and the status holds none.
    technical(&mut host, &story, UNCHECKED.as_str(), None);
    let said = gaps_said(&host);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("no gap"), "{said:?}");
    assert_eq!(gaps_standing(&host, &story), Vec::<String>::new());
}

#[test]
fn a_gap_in_the_tool_opens_no_row_and_the_settle_says_it() {
    let files = checked(&[(UNCHECKED.to_string(), "alpha\n".to_owned())]);
    let story = Story::new(&files, passing(30));
    let mut host = Host::start(&story);
    let first = host.working("summary");
    hand_in(&mut host, &story, &first, "Two colors.\n");

    // A person's edit of the design is followed, and the summary, whose unit reads the node at whose line the gap is stated, carries it.
    host.follow(&[("design/project.fair", Some(&with_blue()))], "Add blue");
    let second = host.working("summary");
    let brief = (host.carrying)
        .brief(&story.engine, &story.repo, second.task)
        .unwrap();
    let brief = fair_base::Plainly(&brief).to_string();
    assert!(!brief.contains("alpha"), "{brief}");
    hand_in(&mut host, &story, &second, "Three colors.\n");
    let tip = story.head();
    assert_eq!(
        host.carrying.slot().settled(),
        Some(&tip),
        "{:?}",
        host.said
    );

    // The gap opened no row, and the settle said it.
    let findings: RepoPath = ".fair/findings".parse().unwrap();
    let open = story.text(&tip, &findings).unwrap_or_default();
    assert!(!open.contains("alpha"), "{open}");
    assert!(
        !(host.opened().iter())
            .any(|row| fair_base::Plainly(row.text()).to_string().contains("alpha")),
        "{:?}",
        host.said
    );
    let said = gaps_said(&host);
    assert!(said.len() == 1 && said[0].contains("alpha"), "{said:?}");
    assert_eq!(gaps_standing(&host, &story).len(), 1);
}
