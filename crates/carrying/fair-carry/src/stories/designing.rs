//! The work on a design that a person's run asks for. A comparison asks a
//! worker whether each node and its code agree: the worker may correct the
//! design, a corrected node is compared by another worker, and a fault of the
//! code opens a row. A rework writes the design again, and the comparison
//! follows it. Work that no worker finishes leaves the design as it was and
//! asks nobody.

use super::answered::{look, tie};
use super::results::disagreement_on;
use super::{Host, RepoPath, Said, StatedTies, Story, Verdict, git, note, refused_kinds, write};
use crate::TaskStart;
use crate::job::JobCommitKind as JobCommit;
use crate::task::NoticeKind;
use fair_base::DesignFile;
use fair_layer::DesignWork;
use fair_os::WholeFile as _;
use fair_project::{Diff, Due};

const LIB: &str = "src/lib.rs";
pub(super) const SOURCE: &str = "design/code/source.fair";

pub(super) const DESIGN: &str = "\
# fair
via deliver.source { path = \"../src\" }
const spare: int = 3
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
pub(super) fn settled<'s>(story: &'s Story, looked: &[&str]) -> Host<'s> {
    settled_with(story, &["next", "twice"], looked)
}

/// As [`settled`], each node of `tied` carried by the function of its name.
fn settled_with<'s>(story: &'s Story, tied: &[&str], looked: &[&str]) -> Host<'s> {
    tie(story, tied);
    look(story, looked);
    let mut host = Host::start(story);
    host.work("Two.\n");
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
    host
}

pub(super) fn files() -> Vec<(String, String)> {
    let mut files = super::sourced();
    files.retain(|(path, _)| path != SOURCE && path != LIB);
    files.push((SOURCE.to_owned(), DESIGN.to_owned()));
    files.push((LIB.to_owned(), CODE.to_owned()));
    files
}

pub(super) fn story() -> Story {
    story_of(&files())
}

pub(super) fn story_of(files: &[(String, String)]) -> Story {
    let notes = note::StoryNotes {
        back: true,
        ..note::StoryNotes::default()
    };
    let (shapes, heard) = (notes.shapes.clone(), notes.heard.clone());
    let target = Box::new(note::DesignedSource(notes));
    Story::with_target(files, Vec::new(), target, shapes, heard)
}

/// A person runs the source kind's layer `layer`, which works on the design in the source's folder.
pub(super) fn run(host: &mut Host<'_>, layer: note::StoryLayer) {
    let story = host.story;
    let paths = ["design/code".parse().unwrap()];
    let runs = (host.carrying)
        .design_runs(&story.engine, &story.repo, &layer.name(), &paths)
        .unwrap();
    assert_eq!(runs.len(), 1, "one deliverable lies there");
    let next = host.carrying.mover().run_design(runs);
    host.go(next);
}

/// Why `node` is due a comparison at the head.
pub(super) fn due(story: &Story, node: &str) -> Option<Due> {
    let tree = story.repo.at(&story.head()).unwrap();
    let compared = tree.at().unwrap().compared().unwrap();
    compared.due(story.node(node)).map(|(why, _)| why)
}

/// The start of the task of `layer` at work, which does `work` and may write the design.
fn at_work(host: &Host<'_>, layer: note::StoryLayer, work: DesignWork) -> TaskStart {
    let start = host.working(&layer.name().to_string());
    assert_eq!(start.design, Some(crate::DesignAccess::Edits));
    let run = host.carrying.state.tasks.get(start.task).unwrap();
    assert_eq!(run.design_work(), Some(work));
    start
}

/// The nodes the one comparison at work asks about, with its start.
fn comparing(host: &Host<'_>) -> (Vec<fair_base::NodeKey>, TaskStart) {
    let start = at_work(host, note::StoryLayer::Link, DesignWork::Compare);
    let run = host.carrying.state.tasks.get(start.task).unwrap();
    let asked = run.entry().batch().unwrap().compares().unwrap();
    (asked.keys().copied().collect(), start)
}

/// What a comparison asks of a node besides whether it is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Looks {
    Open,
    TruthAlone,
    TooMuch,
}

/// The looks that the brief of `start` asks for, each of some node.
fn looks_asked(host: &Host<'_>, start: &TaskStart) -> Vec<Looks> {
    let brief = (host.carrying)
        .brief(&host.story.engine, &host.story.repo, start.task)
        .unwrap()
        .to_string();
    [
        (Looks::Open, "Compare each of these nodes with its code"),
        (
            Looks::TruthAlone,
            "Say of each only whether what it states now is true of its code",
        ),
        (Looks::TooMuch, "say whether it earns its place"),
    ]
    .into_iter()
    .filter_map(|(looks, asked)| brief.contains(asked).then_some(looks))
    .collect()
}

/// `start`'s worker hands back the source's design saying `design`, or nothing written.
pub(super) fn answer(host: &mut Host<'_>, start: &TaskStart, design: Option<&str>) -> Verdict {
    let diff = design.map_or_else(Diff::new, |text| {
        let path: RepoPath = SOURCE.parse().unwrap();
        host.story.writing(path, text)
    });
    host.hand(start, diff, StatedTies::default())
}

/// The design with `next` saying `says`.
pub(super) fn next_is(says: &str) -> String {
    DESIGN.replace("of_size + 1", says)
}

/// A person changes what the function `next` does, as an override reads it, and the job settles with nobody asked to compare it.
fn skip_one(host: &mut Host<'_>) {
    let code = CODE.replace("x + 1", "x + 2");
    host.edit(&[(LIB, Some(&code))], "Skip one");
    if host.reader.is_some() {
        host.read();
    }
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(due(host.story, "next"), Some(Due::Changed));
}

/// Whether the host said that no worker finished work on a design.
fn said_unfinished(host: &Host<'_>) -> bool {
    (host.said.iter()).any(|said| {
        matches!(
            said,
            Said::Notice(crate::Notice(NoticeKind::DesignUnfinished { .. }))
        )
    })
}

/// Nothing of the design moved since `before`, a person heard why and was asked nothing, and the job settled with no run left.
fn left_as_it_was(host: &Host<'_>, before: &fair_project::ViewCommit) {
    let story = host.story;
    let source: RepoPath = SOURCE.parse().unwrap();
    assert_eq!(
        story.text(&story.head(), &source),
        story.text(before, &source)
    );
    let stuck = (host.said.iter()).any(|said| matches!(said, Said::Stuck { .. }));
    assert!(!stuck, "{:?}", host.said);
    assert!(said_unfinished(host), "{:?}", host.said);
    assert!(host.asked.is_empty(), "{:?}", host.asked);
    assert!(host.carrying.state.owed().design().is_none());
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}

#[test]
fn a_node_whose_code_changed_is_compared_and_corrected_and_another_worker_compares_the_correction()
{
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    run(&mut host, note::StoryLayer::Link);
    let (asked, start) = comparing(&host);
    assert!(asked.contains(&story.node("next")), "{asked:?}");
    assert_eq!(looks_asked(&host, &start), [Looks::Open]);
    let verdict = answer(&mut host, &start, Some(&next_is("of_size + 2")));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // The notes read the design, so they are carried on before anyone looks at the correction.
    assert_eq!(due(&story, "next"), Some(Due::Changed));
    host.work("Two still.\n");
    let (asked, again) = comparing(&host);
    assert_eq!(asked, [story.node("next")]);
    assert_ne!(again.seat, start.seat);
    assert_eq!(looks_asked(&host, &again), [Looks::TooMuch]);
    let brief = (host.carrying)
        .brief(&story.engine, &story.repo, again.task)
        .unwrap()
        .to_string();
    assert!(
        brief.contains("of_size + 1") && brief.contains("of_size + 2"),
        "it reads what the design said before beside what it says now: {brief}"
    );
    let verdict = answer(&mut host, &again, None);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(due(&story, "next"), None);
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}

#[test]
fn a_worker_that_corrects_only_which_code_carries_a_node_leaves_it_compared() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    run(&mut host, note::StoryLayer::Link);
    let (_, start) = comparing(&host);
    let verdict = host.hand(&start, Diff::new(), carries_twice("next"));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let landed = story.repo.at(&story.head()).unwrap();
    let rows = (landed.at().unwrap().ties_at().unwrap())
        .of_node(story.node("next"))
        .count();
    assert_eq!(rows, 2, "the row the worker added landed");
    assert_eq!(due(&story, "next"), None);
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}

#[test]
fn a_part_that_a_comparing_worker_ties_is_compared_with_its_node() {
    let ruled = next_is("of_size + 1\n  rule grows must then result > of_size");
    let mut files = files();
    files.retain(|(path, _)| path != SOURCE);
    files.push((SOURCE.to_owned(), ruled));
    let story = story_of(&files);
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    run(&mut host, note::StoryLayer::Link);
    let (_, start) = comparing(&host);
    let verdict = host.hand(&start, Diff::new(), carries_twice("code.next.grows"));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let grows = story.node("code.next.grows");
    let landed = story.repo.at(&story.head()).unwrap();
    let compared = landed.at().unwrap().compared().unwrap();
    assert!(compared.seen(grows).is_some());
    assert_eq!(compared.due(grows), None);
    assert_eq!(compared.due(story.node("next")), None);
    assert!(host.working.is_empty(), "{:?}", host.said);
}

#[test]
fn a_node_stays_compared_where_its_worker_unties_a_part_of_it() {
    let ruled = next_is("of_size + 1\n  rule grows must then result > of_size");
    let mut files = files();
    files.retain(|(path, _)| path != SOURCE);
    files.push((SOURCE.to_owned(), ruled));
    let story = story_of(&files);
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    run(&mut host, note::StoryLayer::Link);
    let (_, start) = comparing(&host);
    let verdict = host.hand(&start, Diff::new(), carries_twice("code.next.grows"));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let code = CODE.replace("x + 1", "x + 3").replace("x * 2", "x + x");
    host.edit(&[(LIB, Some(&code))], "Change both");
    if host.reader.is_some() {
        host.read();
    }
    run(&mut host, note::StoryLayer::Link);
    let (asked, start) = comparing(&host);
    for node in ["next", "code.next.grows"] {
        assert!(asked.contains(&story.node(node)), "{asked:?}");
    }
    let unties = StatedTies {
        add: Vec::new(),
        remove: carries_twice("code.next.grows").add,
    };
    let verdict = host.hand(&start, Diff::new(), unties);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    // The next round asks about the node this one had no room for.
    let (asked, _) = comparing(&host);
    assert_eq!(asked, [story.node("twice")]);
}

#[test]
fn a_node_whose_rows_another_worker_changed_is_compared_again() {
    for its_own_first in [false, true] {
        let story = story_in_two_files();
        let mut host = settled_with(&story, &["next", "twice", "past"], &[]);
        run(&mut host, note::StoryLayer::Link);
        let past = story.node("past");
        let mut starts: Vec<(bool, TaskStart)> = (host.working.values().cloned())
            .map(|start| {
                let run = host.carrying.state.tasks.get(start.task).unwrap();
                let asked = run.entry().batch().unwrap().compares().unwrap();
                (asked.contains_key(&past), start)
            })
            .collect();
        assert_eq!(starts.len(), 2, "one worker compares each file");
        starts.sort_by_key(|(its_own, _)| *its_own != its_own_first);
        for (its_own, start) in starts {
            let rows = if its_own {
                StatedTies::default()
            } else {
                carries_twice("past")
            };
            let verdict = host.hand(&start, Diff::new(), rows);
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }

        assert_eq!(due(&story, "next"), None);
        let (asked, _) = comparing(&host);
        assert_eq!(asked, [past]);
    }
}

#[test]
fn another_worker_judges_what_a_comparing_worker_adds_and_may_take_it_out() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    run(&mut host, note::StoryLayer::Link);
    let (_, start) = comparing(&host);
    let more = DESIGN.replace(
        "= of_size + of_size\n",
        "= doubled(of_size)\nfn doubled(of_size: int) → int = of_size + of_size\n",
    );
    let diff = host.story.writing(SOURCE.parse().unwrap(), &more);
    let verdict = host.hand(&start, diff, carries_twice("code.doubled"));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    host.work("Three.\n");
    let (asked, start) = comparing(&host);
    let added = story.node("doubled");
    assert!(asked.contains(&added), "{asked:?}");
    assert_eq!(looks_asked(&host, &start), [Looks::TooMuch]);
    let verdict = answer(&mut host, &start, Some(DESIGN));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    let landed = story.repo.at(&story.head()).unwrap();
    assert!(landed.design().unwrap().node(added).is_none());

    // Somebody had compared the words that `twice` has again.
    host.work("Two again.\n");
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(due(&story, "twice"), None);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
}

/// A row of no code says that an addition only serves the design, which nobody but its writer would have said.
#[test]
fn another_worker_judges_an_addition_that_no_row_ties_to_code_and_judges_it_once() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    run(&mut host, note::StoryLayer::Link);
    let (_, start) = comparing(&host);
    let more = format!("{DESIGN}rule r_twice must then ∀ n ∈ int · twice(n) = n + n\n");
    let verdict = answer(&mut host, &start, Some(&more));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    host.work("Three.\n");
    let (asked, start) = comparing(&host);
    let added = story.node("r_twice");
    assert_eq!(asked, [added]);
    assert_eq!(looks_asked(&host, &start), [Looks::TooMuch]);
    let verdict = answer(&mut host, &start, None);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
    let landed = story.repo.at(&story.head()).unwrap();
    let confirmed = landed.at().unwrap().compared().unwrap();
    assert!(
        !confirmed.settles(added),
        "nobody compared it with any code"
    );
}

#[test]
fn a_comparison_that_adds_a_definition_nothing_uses_goes_back() {
    let alone = "fn doubled(of_size: int) → int = more(of_size)\nfn more(of_size: int) → int = of_size + of_size\n  rule grows must when of_size > 0 then result > of_size\n";
    for (added, unused) in [
        (alone.to_owned(), true),
        // A rule needs nobody to use it, and it uses what it names.
        (
            format!("{alone}rule r_twice must then ∀ n ∈ int · doubled(n) = twice(n)\n"),
            false,
        ),
    ] {
        let story = story();
        let mut host = settled(&story, &["next", "twice"]);
        skip_one(&mut host);
        run(&mut host, note::StoryLayer::Link);
        let (_, start) = comparing(&host);
        let diff = (host.story).writing(SOURCE.parse().unwrap(), &format!("{DESIGN}{added}"));
        let verdict = host.hand(&start, diff, carries_twice("code.doubled"));
        if unused {
            let Verdict::SentBack { refused } = &verdict else {
                panic!("{verdict:?}");
            };
            let said = format!("{refused:?}");
            assert!(
                said.contains("code.doubled") && said.contains("code.more"),
                "{said}"
            );
            assert!(!said.contains("code.spare"), "{said}");
        } else {
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }
    }
}

#[test]
fn a_node_whose_worker_did_not_finish_is_looked_at_in_full_again() {
    let story = story_in_two_files();
    let mut host = settled_with(&story, &["next", "twice", "past"], &[]);
    run(&mut host, note::StoryLayer::Link);
    let past = story.node("past");
    let round = host.change();
    let starts: Vec<TaskStart> = host.working.values().cloned().collect();
    assert_eq!(starts.len(), 2, "one worker compares each file");
    for start in starts {
        let run = host.carrying.state.tasks.get(start.task).unwrap();
        let asked = run.entry().batch().unwrap().compares().unwrap();
        if asked.contains_key(&past) {
            let verdict = answer(&mut host, &start, None);
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }
    }
    while host.change() == round {
        let (_, start) = comparing(&host);
        let _ = answer(&mut host, &start, Some(&next_is("of_width + 2")));
    }

    let (_, start) = comparing(&host);
    assert_eq!(looks_asked(&host, &start), [Looks::Open]);
}

#[test]
fn a_fault_of_the_code_opens_a_row_and_the_node_is_not_asked_again() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    run(&mut host, note::StoryLayer::Link);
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
fn a_run_compares_the_nodes_that_nobody_compared_too() {
    let story = story();
    let mut host = settled(&story, &["next"]);
    run(&mut host, note::StoryLayer::Link);
    let (asked, start) = comparing(&host);
    assert!(asked.contains(&story.node("twice")), "{asked:?}");
    assert!(!asked.contains(&story.node("next")), "{asked:?}");
    let _ = answer(&mut host, &start, None);
    assert_eq!(due(&story, "twice"), None);
    assert!(host.working.is_empty(), "{:?}", host.said);
}

const MORE: &str = "design/code/more.fair";

/// A story where a second file of the source, [`MORE`], holds the node `past`.
fn story_in_two_files() -> Story {
    let mut files = files();
    let more = "# fair\nfn past(of_size: int) → int = of_size + 3\n";
    files.push((MORE.to_owned(), more.to_owned()));
    let code = format!("{CODE}pub fn past(x: i64) -> i64 {{\n    x + 3\n}}\n");
    files.retain(|(path, _)| path != LIB);
    files.push((LIB.to_owned(), code));
    story_of(&files)
}

/// The design files each comparison at work may write, the table of ids aside, where the nodes `looked` were compared before.
fn compared_together(looked: &[&str]) -> Vec<Vec<String>> {
    let story = story_in_two_files();
    let mut host = settled_with(&story, &["next", "twice", "past"], looked);
    run(&mut host, note::StoryLayer::Link);
    let mut held: Vec<Vec<String>> = (host.working.values())
        .map(|start| {
            let run = host.carrying.state.tasks.get(start.task).unwrap();
            (run.entry().batch().unwrap().grant().iter())
                .filter_map(fair_base::RepoEntry::as_file)
                .map(ToString::to_string)
                .filter(|path| [SOURCE, MORE].contains(&path.as_str()))
                .collect()
        })
        .collect();
    held.sort();
    held
}

#[test]
fn one_worker_compares_the_files_it_can_hold_together_and_no_two_write_one() {
    // The layer has room for two nodes.
    assert_eq!(
        compared_together(&["next"]),
        [["design/code/more.fair", SOURCE]]
    );
    assert_eq!(
        compared_together(&[]),
        [["design/code/more.fair"], [SOURCE]]
    );
}

#[test]
fn a_correction_that_breaks_the_design_goes_back_and_a_comparison_nobody_finishes_asks_no_person() {
    let story = story();
    let mut host = settled(&story, &["next", "twice"]);
    skip_one(&mut host);
    let before = story.head();
    run(&mut host, note::StoryLayer::Link);
    let mut handed = 0;
    while host.carrying.slot().change().is_some() {
        let (_, start) = comparing(&host);
        let _ = answer(&mut host, &start, Some(&next_is("of_width + 2")));
        handed += 1;
        assert!(handed < 60, "the comparisons end: {:?}", host.said);
    }
    // The one round nobody finishes ends the run.
    assert_eq!(handed, crate::TASK_SEND_BACKS);
    left_as_it_was(&host, &before);
    assert_eq!(due(&story, "next"), Some(Due::Changed));
}

#[test]
fn a_rework_that_says_the_same_in_less_lands_and_another_worker_compares_what_it_wrote() {
    let story = story();
    let mut host = settled(&story, &["next", "twice", "spare"]);
    run(&mut host, note::StoryLayer::Rework);
    let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let shorter = next_is("1 + of_size").replace("const spare: int = 3\n", "");
    let verdict = answer(&mut host, &start, Some(&shorter));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    host.work("Two still.\n");
    let (asked, compares) = comparing(&host);
    assert_eq!(asked, [story.node("next")]);
    assert_ne!(compares.seat, start.seat);
    let verdict = answer(&mut host, &compares, None);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(due(&story, "next"), None);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));

    // A person's next edit of what a worker wrote is an edit of the design.
    host.edit(
        &[(SOURCE, Some(&shorter.replace("1 +", "2 +")))],
        "Skip one",
    );
    if host.reader.is_some() {
        host.read();
    }
    for start in host.working.values() {
        assert_eq!(start.design, None, "{start:?}");
    }
}

/// A story whose project has a settled host go on with work on the design.
fn tended() -> Story {
    tended_with(&[])
}

/// As [`tended`], with the files `more` in place of any at their paths.
fn tended_with(more: &[(&str, &str)]) -> Story {
    let mut files = files();
    files.retain(|(path, _)| more.iter().all(|(other, _)| path != other));
    for (path, text) in [("design/meta/settings.toml", "tend_design = true\n")]
        .iter()
        .chain(more)
    {
        files.push(((*path).to_owned(), (*text).to_owned()));
    }
    story_of(&files)
}

#[test]
fn a_settled_host_works_on_the_design_with_nobody_asking_until_nothing_is_left() {
    let story = tended();
    let mut host = settled(&story, &["next"]);
    let rework = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let verdict = answer(&mut host, &rework, None);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // The comparison that follows asks what nobody compared.
    let (asked, compares) = comparing(&host);
    assert_eq!(asked, [story.node("twice")]);
    let _ = answer(&mut host, &compares, None);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));
    assert!(host.working.is_empty(), "{:?}", host.said);

    // Somebody's change of the code is compared, and the design is not written again.
    let code = CODE.replace("x + 1", "x + 2");
    host.edit(&[(LIB, Some(&code))], "Skip one");
    if host.reader.is_some() {
        host.read();
    }
    let (asked, compares) = comparing(&host);
    assert_eq!(asked, [story.node("next")]);
    let _ = answer(&mut host, &compares, None);
    assert!(host.working.is_empty(), "{:?}", host.said);
}

#[test]
fn a_settled_host_writes_a_design_again_after_the_design_it_reads() {
    let story = tended_with(&[
        (SOURCE, &DESIGN.replace("fn next", "pub fn next")),
        (
            "design/ahead/ahead.fair",
            "# fair\nuse code { next }\nvia deliver.source { path = \"../ahead\" }\nfn after_next(of_size: int) → int = next(next(of_size))\n",
        ),
    ]);
    let mut host = settled(&story, &["next", "twice"]);
    let read = story.source();
    for is_read in [true, false] {
        let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
        let run = host.carrying.state.tasks.get(start.task).unwrap();
        let about = run.entry().batch().unwrap().about().unwrap();
        assert_eq!(about.contains_key(&read), is_read);
        let verdict = answer(&mut host, &start, None);
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
}

#[test]
fn work_on_the_design_that_nobody_finishes_is_asked_again_once_the_design_changes() {
    let story = tended();
    let mut host = settled(&story, &["next", "twice"]);
    let mut handed = 0;
    while host.carrying.slot().change().is_some() {
        let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
        let _ = answer(&mut host, &start, Some(&next_is("of_width + 2")));
        handed += 1;
        assert!(handed < 60, "the rework ends: {:?}", host.said);
    }
    assert_eq!(handed, crate::TASK_SEND_BACKS);
    assert!(said_unfinished(&host), "{:?}", host.said);
    assert_eq!(host.carrying.slot().settled(), Some(&story.head()));

    let more = format!("{DESIGN}const room: int = 4\n");
    host.edit(&[(SOURCE, Some(&more))], "Say the room");
    if host.reader.is_some() {
        host.read();
    }
    at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
}

/// The rows by which `node` carries the function `twice` too.
fn carries_twice(node: &str) -> StatedTies {
    StatedTies {
        add: vec![fair_project::StatedTie {
            node: node.parse().unwrap(),
            place: Some("lib.rs".parse().unwrap()),
            item: Some("twice".parse().unwrap()),
            role: fair_ties::TieRole::code(fair_ties::CodeRole::CARRIES),
            reason: None,
        }],
        remove: Vec::new(),
    }
}

#[test]
fn the_check_of_a_rework_reads_the_design_with_the_ties_that_would_land() {
    let story = story();
    let mut host = settled(&story, &["next", "twice", "spare"]);
    run(&mut host, note::StoryLayer::Rework);
    let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let (kept, _) = DESIGN.split_once("fn twice").unwrap();
    let dir = story.workspace(&start);
    let whole = fair_form::Whole(kept.to_owned());
    dir.join(SOURCE).write_whole(&whole).unwrap();
    let ties = carries_twice("next");
    let next = (host.carrying.mover()).stage_ties(start.task, ties.clone());
    host.go(next);
    let local = fair_project::LocalFiles::default();
    let checked = (host.carrying)
        .worker_check_plan(
            &story.engine,
            &story.repo,
            start.task,
            &dir,
            &local,
            &start.input,
        )
        .unwrap()
        .on;

    let result = story.check(&checked.design_check());
    assert!(result.outcome().passed(), "{result:?}");
    assert!(result.excerpt().to_string().contains("0 warnings"));

    let source: RepoPath = SOURCE.parse().unwrap();
    let verdict = host.hand(&start, story.writing(source, kept), ties);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

#[test]
fn the_code_of_a_node_carries_a_part_of_it_that_a_rework_wrote_again() {
    let ruled = "of_size + 1\n  rule grows must then result > of_size";
    let design = next_is(ruled);
    let mut files = files();
    files.retain(|(path, _)| path != SOURCE);
    files.push((SOURCE.to_owned(), design.clone()));
    let story = story_of(&files);
    let mut host = settled(&story, &["next", "twice", "spare"]);
    run(&mut host, note::StoryLayer::Rework);
    let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let again = design.replace("result > of_size", "of_size < result");
    let verdict = answer(&mut host, &start, Some(&again));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let landed = story.repo.at(&story.head()).unwrap();
    let at = landed.at().unwrap();
    let ties = at.ties_at().unwrap();
    let rows: Vec<bool> = (ties.of_node(story.node("next")))
        .map(|row| row.lags())
        .collect();
    assert_eq!(rows, [false]);
}

/// A rule that moves to another node with its key leaves its old node less to see too, but nobody compared that node without it.
#[test]
fn a_comparison_ends_where_a_part_moves_to_another_node() {
    const GROWS: &str = "\n  rule grows must then result > of_size";
    let under = |node: &str| DESIGN.replace(node, &format!("{node}{GROWS}"));
    let mut files = files();
    files.retain(|(path, _)| path != SOURCE);
    files.push((SOURCE.to_owned(), under("of_size + 1")));
    let story = story_of(&files);
    tie(&story, &["next", "twice"]);
    look(&story, &["next"]);
    let (next, part, before) = (
        story.node("next"),
        story.node("code.next.grows"),
        story.head(),
    );
    story.edit(
        &[(SOURCE, Some(under("of_size + of_size").as_str()))],
        "Move the rule",
    );
    assert_eq!(
        story.node("code.twice.grows"),
        part,
        "the rule keeps its key"
    );

    let (was, now) = (
        story.repo.at(&before).unwrap(),
        story.repo.at(&story.head()).unwrap(),
    );
    let (was, now) = (was.at().unwrap(), now.at().unwrap());
    let (was, now) = (was.compared().unwrap(), now.compared().unwrap());
    assert!(was.settles(next));
    let kept = now.still_compared(&was, &std::collections::BTreeMap::new());
    assert!(!kept.contains_key(&next), "{kept:?}");

    // Nor does it stand where one worker compared both nodes and moved the rule.
    let looks = [next, story.node("twice")].map(|node| (node, was.seen(node).unwrap()));
    let left = now.left_by(&was, &looks.into());
    for (node, _) in looks {
        assert_ne!(left.get(&node).copied(), now.seen(node));
    }
}

#[test]
fn a_rework_of_a_design_that_fails_its_check_elsewhere_answers_for_what_it_adds() {
    let broken = "# fair\nrule r_three must then 1 + 1 = 3\n";
    let mut files = files();
    files.push(("design/other.fair".to_owned(), broken.to_owned()));
    let story = story_of(&files);
    let mut host = settled(&story, &["next", "twice", "spare"]);
    run(&mut host, note::StoryLayer::Rework);
    let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let worse = DESIGN.replace("const spare: int = 3", "rule r_four must then 1 + 1 = 4");
    let verdict = answer(&mut host, &start, Some(&worse));
    let Verdict::SentBack { refused } = &verdict else {
        panic!("{verdict:?}");
    };
    let said = format!("{refused:?}");
    assert!(
        said.contains("r_four") && !said.contains("r_three"),
        "{said}"
    );
    let shorter = DESIGN.replace("const spare: int = 3\n", "");
    let verdict = answer(&mut host, &start, Some(&shorter));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

#[test]
fn a_rework_that_grows_or_leaves_code_with_no_node_goes_back_and_ends_with_the_design_as_it_was() {
    let grown = DESIGN.replace("const spare", "const other: int = 4\nconst spare");
    let (kept, _) = DESIGN.split_once("fn twice").unwrap();
    for (design, why) in [
        (grown.as_str(), "lines that state something"),
        (kept, "No node holds this code"),
    ] {
        let story = story();
        let mut host = settled(&story, &["next", "twice", "spare"]);
        let before = story.head();
        run(&mut host, note::StoryLayer::Rework);
        let mut handed = 0;
        while host.carrying.slot().change().is_some() {
            let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
            let verdict = answer(&mut host, &start, Some(design));
            let Verdict::SentBack { refused } = &verdict else {
                panic!("{why}: {verdict:?}");
            };
            assert!(format!("{refused:?}").contains(why), "{refused:?}");
            handed += 1;
            assert!(handed < 20, "the rework ends: {:?}", host.said);
        }
        left_as_it_was(&host, &before);
    }
}

#[test]
fn an_edit_of_the_design_sets_a_rework_aside_which_starts_again_on_top_of_it() {
    let story = story();
    let mut host = settled(&story, &["next", "twice", "spare"]);
    run(&mut host, note::StoryLayer::Rework);
    let before = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let edited = DESIGN.replace("spare: int = 3", "spare: int = 4");
    host.edit(&[(SOURCE, Some(&edited))], "Keep one more");
    assert!(
        (host.said.iter()).any(|said| matches!(said, Said::SetAside(_))),
        "{:?}",
        host.said
    );
    if host.reader.is_some() {
        host.read();
    }
    while host.working.values().any(|start| start.design.is_none()) {
        host.work("Two still.\n");
    }
    let again = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    assert_ne!(again.input, before.input);
    let source: RepoPath = SOURCE.parse().unwrap();
    assert_eq!(
        story.text(&story.head(), &source).as_deref(),
        Some(edited.as_str())
    );
}

#[test]
fn a_rework_a_person_drops_ends_its_run_and_nothing_compares_the_design() {
    let story = story();
    let mut host = settled(&story, &["next"]);
    let before = story.head();
    run(&mut host, note::StoryLayer::Rework);
    let _ = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let change = host.change().unwrap();
    let drop = crate::Decided::Drop { change };
    let next = (host.carrying.mover())
        .decided(drop, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert!(host.carrying.state.owed().design().is_none());
    let source: RepoPath = SOURCE.parse().unwrap();
    assert_eq!(
        story.text(&story.head(), &source),
        story.text(&before, &source)
    );
}

#[test]
fn a_rework_goes_on_after_a_restart_and_is_asked_once() {
    let story = story();
    let mut host = settled(&story, &["next", "twice", "spare"]);
    run(&mut host, note::StoryLayer::Rework);
    let _ = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let mut host = host.restarted();
    let start = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
    let verdict = answer(&mut host, &start, None);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert!(host.working.is_empty(), "{:?}", host.said);
    assert!(host.carrying.state.owed().design().is_none());
}

/// The stamps of a compared node wait where git refuses their commit: the look asks for them once, starts nothing, and they land once the checkout lets them.
#[test]
fn stamps_that_cannot_land_are_asked_for_once() {
    let story = story();
    drop(settled(&story, &[]));
    story.edit(&[(SOURCE, Some(&next_is("1 + of_size")))], "Turn it round");
    look(&story, &["next"]);
    let table = RepoPath::from(&DesignFile::Ties);
    let stood = story.text(&story.head(), &table).unwrap();
    write(
        &story.dir.path().join(table.as_str()),
        &format!("{stood}# mine\n"),
    );

    let mut host = Host::start(&story);
    assert_eq!(refused_kinds(&host), [JobCommit::Rows], "{:?}", host.said);
    assert!(host.working.is_empty(), "{:?}", host.said);

    git(story.dir.path(), &["checkout", "--", table.as_str()]);
    host.seen();
    assert_eq!(host.landed_kinds(), [JobCommit::Rows], "{:?}", host.said);
    assert_ne!(story.text(&story.head(), &table).unwrap(), stood);
}

#[test]
fn a_rework_asked_while_the_settle_checks_run_does_not_wait_for_them() {
    let story = story();
    tie(&story, &["next", "twice"]);
    let mut host = Host::start(&story);
    host.held_checks = Some(Vec::new());
    host.work("Two.\n");
    assert!(
        (host.held_checks.as_ref()).is_some_and(|held| !held.is_empty()),
        "the tip's checks run: {:?}",
        host.said
    );
    run(&mut host, note::StoryLayer::Rework);
    let _ = at_work(&host, note::StoryLayer::Rework, DesignWork::Rework);
}
