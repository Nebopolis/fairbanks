//! Explicit adapters run again at settle on the landed tree.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

mod common;

use std::path::Path;

use common::{FakeBackend, TestHost};
use fair_agent::SessionState;
use fair_carry::{
    AskedWhy, Decided, Decision, DecisionKind, JobStands, MismatchId, Rewritten, Said, WhatIsWrong,
};
use fair_os::{Disk, Scratch};
use fair_project::{NonBlankWords, Repository, ViewCommit};
use fair_protocol::events::Fact;
use fair_protocol::statements::{ReviewEnd, ReviewOf, ReviewRange};
use fair_protocol::views::Brief;
use fair_protocol::{Caller, Error, EventId, Service, calls};
use fair_target_verify::{
    BuiltinChecker, CheckOutcome, TraceEvent, check_design, format_jsonl_trace,
};

const PROJECT: &str = r#"# fair 1.0
deliver.verify spec {
  path = "../verify", reach = internals, covers = { item_lifecycle }, adapters = { "run.sh" }
}
"#;

const SMALL: &str = "# fair
enum item_state = active | done
enum item_event = finish
record item { state: item_state, finished: bool }
effect stamp_finished writes finished
  rule r_finished_stamped must then finished'
machine item_lifecycle over item.state on item_event initial active terminal done otherwise refuse
  active on finish → done do stamp_finished
";

const FINISH: &str = r#"state=active
stamp_finished() { finished=yes; }
finish() { state=done; stamp_finished; }
before=$state
finished=no
finish
actions=''
if [ "$finished" = yes ]; then actions='"stamp_finished"'; fi
echo '# fair-trace 1'
printf '{"machine":"item_lifecycle","instance":"i","state":"%s","event":"finish","next":"%s","actions":[%s]}\n' "$before" "$state" "$actions"
"#;

/// A trace of an item finished as its design says.
const STAMPED: &str = r#"# fair-trace 1
{"machine":"item_lifecycle","instance":"i","state":"active","event":"finish","next":"done","actions":["stamp_finished"]}
"#;

/// The adapter's file, which its task writes.
const ADAPTER: &str = "verify/run.sh";

/// A job whose tip records a step that departs from its design.
struct Mismatched {
    scratch: Scratch,
    backend: FakeBackend,
    host: TestHost,
    /// The one mismatch, with the line that says it.
    found: (MismatchId, String),
}

/// A job settled on `program`, whose steps its adapter records.
fn settled(files: &[(&str, &str)], program: &str) -> (Scratch, FakeBackend, TestHost) {
    let job = handed_in(files, program, |tip| vec![Said::Settled(tip)]);
    ran(job.0.path(), 2);
    job
}

/// A job whose adapter's task handed in a record of the steps of `program`, after which the job said what `ends` gives for its tip.
fn handed_in(
    files: &[(&str, &str)],
    program: &str,
    ends: impl Fn(ViewCommit) -> Vec<Said>,
) -> (Scratch, FakeBackend, TestHost) {
    let scratch = Scratch::new().unwrap();
    let root = scratch.path();
    common::git_in(root, &["init", "--quiet", "-b", "main"]);
    common::git_in(root, &["config", "user.name", "Test"]);
    common::git_in(root, &["config", "user.email", "test@example.com"]);
    common::git_in(root, &["config", "commit.gpgsign", "false"]);
    common::write_design(root, "design/project.fair", PROJECT);
    for &(path, text) in files {
        common::write_design(root, path, text);
    }
    common::write(root.join("items.sh"), program);
    common::git_in(root, &["add", "."]);
    common::git_in(root, &["commit", "--quiet", "-m", "Start"]);

    let backend = FakeBackend::new();
    let repo = Repository::open(root, &common::jobs(&backend).opening().unwrap()).unwrap();
    let tree = repo.at(&repo.head().unwrap()).unwrap();
    let checked = check_design(tree.design().unwrap(), &BuiltinChecker);
    assert!(
        matches!(
            checked.as_slice(),
            [(_, CheckOutcome::Passed { cut: None, .. })]
        ),
        "{checked:?}"
    );

    let options = common::options(backend.index(), false);
    let host = TestHost::new(common::background(root, &backend, options).unwrap(), root);
    host.poke();
    let workers = common::workers_of(&host, &backend, "adapters");
    let [(worker, launch)] = workers.as_slice() else {
        panic!(
            "expected an adapter task: {:?}",
            host.events(calls::Events { since: None })
        );
    };
    host.brief(&Caller::worker(worker), calls::Brief {})
        .unwrap();
    let log = root.join(LOG);
    write_adapter(
        &backend.worktree(root, launch.name()),
        &format!("sh -e items.sh > \"$1\"\necho ran >> '{}'\n", log.display()),
    );
    let since = host.newest();
    host.done(worker, "observe the item lifecycle").unwrap();
    assert_eq!(settles(&host, since), ends(repo.head().unwrap()));
    drop(repo);
    (scratch, backend, host)
}

/// A line for each run of the adapter.
const LOG: &str = ".git/runs";

fn ran(root: &Path, times: usize) {
    assert_eq!(
        common::text_of(root.join(LOG)).unwrap(),
        "ran\n".repeat(times)
    );
}

/// A job settled on `program`, then on `broken`, whose recorded step departs from the design by `reason`: the settle asks a review what is wrong.
fn carry(files: &[(&str, &str)], program: &str, broken: &str, reason: &str) -> Mismatched {
    let (scratch, backend, host) = settled(files, program);
    let since = host.newest();
    common::write(scratch.path().join("items.sh"), broken);
    host.poke();
    ran(scratch.path(), 3);
    assert_eq!(settles(&host, since), []);
    assert_eq!(stands(&host), JobStands::Checking);
    let found = asked_about(&host, &backend).expect("the review is asked about no mismatch");
    assert!(
        found.1.contains(ADAPTER) && found.1.contains(reason),
        "{found:?}"
    );
    Mismatched {
        scratch,
        backend,
        host,
        found,
    }
}

/// The mismatch the brief of the newest reviewer asks about, if any.
fn asked_about(host: &TestHost, backend: &FakeBackend) -> Option<(MismatchId, String)> {
    let brief = host.brief(&reviewer_of(backend), calls::Brief {}).unwrap();
    let Brief::Review(brief) = brief else {
        panic!("{brief:?}")
    };
    assert!(brief.mismatches.len() < 2, "{:?}", brief.mismatches);
    brief.mismatches.into_iter().next()
}

/// Writes the adapter that runs `body` in the worktree `dir`.
fn write_adapter(dir: &Path, body: &str) {
    let adapter = dir.join(ADAPTER);
    common::write(&adapter, &format!("#!/bin/sh\nset -eu\n{body}"));
    Disk::set_mode(&adapter, 0o755).unwrap();
}

/// What the engine said after `since` that a settle ends with.
fn settles(host: &TestHost, since: Option<EventId>) -> Vec<Said> {
    (host.events(calls::Events { since }).iter())
        .filter_map(|event| match event.fact() {
            Fact::Engine(said) if said.is_settle() => Some(said.clone()),
            _ => None,
        })
        .collect()
}

fn stands(host: &TestHost) -> JobStands {
    host.status(calls::Status {}).slot.stands
}

/// The newest reviewer launched.
fn reviewer_of(backend: &FakeBackend) -> Caller {
    let reviewers = backend.reviewers();
    Caller::worker(&reviewers.last().expect("no review was asked").0)
}

fn words(text: &str) -> NonBlankWords {
    NonBlankWords::try_from(common::sent(text)).unwrap()
}

impl Mismatched {
    /// A job whose code finishes an item without the stamp its design asks for.
    fn unstamped() -> Mismatched {
        carry(
            &[("design/items.fair", SMALL)],
            FINISH,
            &FINISH.replace(" stamp_finished;", ""),
            "stamp_finished",
        )
    }

    /// The newest reviewer ends with `answer` on the mismatch.
    fn answer(&self, answer: WhatIsWrong) -> Result<(), Error> {
        let end = ReviewEnd {
            mismatches: [(self.found.0, answer)].into(),
            ..ReviewEnd::default()
        };
        let ended = (self.host).reviewed(&reviewer_of(&self.backend), calls::Reviewed { end });
        self.host.drained();
        ended
    }

    /// The reviewer says the recording is wrong, and the task that writes it again leaves `body` in it.
    fn written_again(&self, body: &str) {
        self.answer(recording(ADAPTER)).unwrap();
        let workers = common::workers_of(&self.host, &self.backend, "adapters");
        let (worker, launch) = workers.last().unwrap();
        let brief = (self.host.brief(&Caller::worker(worker), calls::Brief {})).unwrap();
        let Brief::Task(brief) = brief else {
            panic!("{brief:?}")
        };
        let task = brief.task.to_string();
        assert!(
            task.contains("It reads the wrong program.") && task.contains(&self.found.1),
            "{task}"
        );
        write_adapter(
            &(self.backend).worktree(self.scratch.path(), launch.name()),
            body,
        );
        self.host.done(worker, "record the steps again").unwrap();
    }

    /// The job waits on a person over the mismatch, for `asked`.
    fn waits_on_a_person(&self, asked: impl Fn(&AskedWhy) -> bool) {
        let kind = DecisionKind::Mismatch;
        assert_eq!(stands(&self.host), JobStands::Decides { kind });
        let decisions = self.host.status(calls::Status {}).slot.decisions;
        let [Decision::Mismatch { id, asked: why, .. }] = decisions.as_slice() else {
            panic!("{decisions:?}")
        };
        assert_eq!(*id, self.found.0);
        assert!(asked(why), "{why:?}");
    }
}

/// The answer that `file` records the wrong steps.
fn recording(file: &str) -> WhatIsWrong {
    WhatIsWrong::Rewrite {
        wrong: Rewritten::Recording,
        files: vec![file.parse().unwrap()],
        why: words("It reads the wrong program."),
    }
}

#[test]
fn a_recording_a_reviewer_says_is_wrong_is_written_again_and_the_job_settles() {
    let job = Mismatched::unstamped();
    let since = job.host.newest();
    job.written_again(&format!("cat > \"$1\" <<'TRACE'\n{STAMPED}TRACE\n"));
    let ends = settles(&job.host, since);
    assert!(matches!(ends.as_slice(), [Said::Settled(_)]), "{ends:?}");
    assert_eq!(stands(&job.host), JobStands::Settled);
    assert_eq!(job.backend.reviewers().len(), 1);
}

#[test]
fn a_mismatch_there_again_after_its_fix_waits_on_a_person() {
    let job = Mismatched::unstamped();
    job.written_again("sh -e items.sh > \"$1\"\n# Written again.\n");
    job.waits_on_a_person(|asked| *asked == AskedWhy::NotCleared);
    assert_eq!(job.backend.reviewers().len(), 1);
}

#[test]
fn a_first_recording_that_departs_is_taken_and_a_review_is_asked_what_is_wrong() {
    let unstamped = FINISH.replace(" stamp_finished;", "");
    let files = [("design/items.fair", SMALL)];
    let (_scratch, backend, host) = handed_in(&files, &unstamped, |_| Vec::new());
    assert_eq!(stands(&host), JobStands::Checking);
    let (_, line) = asked_about(&host, &backend).unwrap();
    assert!(line.contains("stamp_finished"), "{line}");
}

#[test]
fn what_else_fails_a_run_with_a_mismatch_is_said_at_once() {
    let (scratch, backend, host) = settled(&[("design/items.fair", SMALL)], FINISH);
    let since = host.newest();
    let unstamped = FINISH.replace(" stamp_finished;", "");
    let unread = format!("{unstamped}echo 'no step'\n");
    common::write(scratch.path().join("items.sh"), &unread);
    host.poke();
    let ends = settles(&host, since);
    let [Said::ChecksFailed { failed, .. }] = ends.as_slice() else {
        panic!("{ends:?}")
    };
    let detail = common::excerpt(&failed[0]);
    assert!(detail.contains("verify.trace_unread"), "{detail}");
    assert!(asked_about(&host, &backend).is_some());
    assert_eq!(stands(&host), JobStands::Checking);
}

#[test]
fn a_recording_that_leaves_out_a_step_goes_back_to_its_task() {
    let job = Mismatched::unstamped();
    job.answer(recording(ADAPTER)).unwrap();
    let workers = common::workers_of(&job.host, &job.backend, "adapters");
    let (worker, launch) = workers.last().unwrap();
    (job.host.brief(&Caller::worker(worker), calls::Brief {})).unwrap();
    let dir = job.backend.worktree(job.scratch.path(), launch.name());
    write_adapter(&dir, "echo '# fair-trace 1' > \"$1\"\n");
    let refused = job.host.done(worker, "record no step").unwrap_err();
    assert!(refused.to_string().contains("no trace covers"), "{refused}");

    // One that prints its results leaves the file the run reads empty, and is told so.
    write_adapter(&dir, "sh -e items.sh\n");
    let refused = job.host.done(worker, "print the steps").unwrap_err();
    let refused = refused.to_string();
    assert!(
        refused.contains("wrote nothing to the file its last argument names")
            && refused.contains("it printed:\n# fair-trace 1"),
        "{refused}"
    );
}

#[test]
fn a_review_that_ends_with_no_answer_leaves_its_mismatch_to_a_person() {
    let job = Mismatched::unstamped();
    let reviewers = job.backend.reviewers();
    (job.backend).set_state(&reviewers[0].0, SessionState::Blocked);
    job.host.observe_workers().unwrap();
    job.waits_on_a_person(|asked| *asked == AskedWhy::ReviewLost);
}

#[test]
fn a_settle_asks_its_review_behind_one_that_runs() {
    let (scratch, backend, host) = settled(&[("design/items.fair", SMALL)], FINISH);
    let of = ReviewOf::Reviewer(ReviewRange::Next);
    (host.arc()).review(calls::Review { of }).unwrap();
    assert_eq!(asked_about(&host, &backend), None);

    let unstamped = FINISH.replace(" stamp_finished;", "");
    common::write(scratch.path().join("items.sh"), &unstamped);
    host.poke();
    assert_eq!(stands(&host), JobStands::Checking);
    assert_eq!(backend.reviewers().len(), 1);

    let end = ReviewEnd::default();
    (host.arc())
        .reviewed(&reviewer_of(&backend), calls::Reviewed { end })
        .unwrap();
    host.drained();
    assert_eq!(backend.reviewers().len(), 2);
    assert!(asked_about(&host, &backend).is_some());
}

#[test]
fn a_design_a_reviewer_says_is_wrong_waits_on_a_person_who_lets_it_stand() {
    let job = Mismatched::unstamped();
    let design = job.answer(WhatIsWrong::Design {
        edit: words("Drop the stamp from item_lifecycle."),
        why: words("Nothing reads the stamp."),
    });
    design.unwrap();
    job.waits_on_a_person(|asked| matches!(asked, AskedWhy::DesignWrong { .. }));

    let since = job.host.newest();
    let mismatch = job.found.0;
    let stand = Decided::LetStand { mismatch };
    job.host.decide_engine(stand.clone()).unwrap();
    let ends = settles(&job.host, since);
    let [Said::ChecksFailed { failed, .. }] = ends.as_slice() else {
        panic!("{ends:?}")
    };
    let detail = common::excerpt(&failed[0]);
    assert!(detail.contains("verify.trace_mismatch"), "{detail}");
    assert_eq!(stands(&job.host), JobStands::Settled);
    assert_eq!(job.backend.reviewers().len(), 1);
    assert!(job.host.decide_engine(stand).is_err());
}

#[test]
fn a_person_has_a_mismatch_investigated_again() {
    let job = Mismatched::unstamped();
    let unknown = || WhatIsWrong::Unknown {
        why: words("The design and the code are as old."),
    };
    job.answer(unknown()).unwrap();
    job.waits_on_a_person(|asked| matches!(asked, AskedWhy::NotTold { .. }));

    let mismatch = job.found.0;
    (job.host)
        .decide_engine(Decided::Investigate { mismatch })
        .unwrap();
    assert_eq!(stands(&job.host), JobStands::Checking);
    assert_eq!(job.backend.reviewers().len(), 2);
    job.answer(unknown()).unwrap();
    job.waits_on_a_person(|asked| matches!(asked, AskedWhy::NotTold { .. }));
}

#[test]
fn a_reviewer_answers_each_mismatch_with_files_a_task_writes() {
    let job = Mismatched::unstamped();
    let end = ReviewEnd::default();
    let silent = (job.host).reviewed(&reviewer_of(&job.backend), calls::Reviewed { end });
    assert!(silent.is_err());
    // The person's own program, which no task writes.
    assert!(job.answer(recording("items.sh")).is_err());
    assert_eq!(stands(&job.host), JobStands::Checking);
    job.answer(recording(ADAPTER)).unwrap();
}

#[test]
fn an_illegal_destination_fails_at_settle() {
    carry(
        &[("design/items.fair", SMALL)],
        FINISH,
        &FINISH.replace("state=done", "state=active"),
        "finish",
    );
}

#[test]
fn one_short_action_cannot_witness_two_distinct_calls() {
    let design = "# fair
use std.observed
enum item_state = active | done
enum item_event = finish
record item { state: item_state }
interface Log
  op Write(int) → bool
interface Disk
  op Write(int) → bool
component writer
component storage
component caller
  via observed.outside
flow caller → writer { item_event.finish }
flow writer → storage { Log.Write, Disk.Write }
machine item_lifecycle of writer over item.state on item_event initial active terminal done otherwise refuse
  active on finish → done do Log.Write(1), Disk.Write(1)
";
    let writes = |actions: &[&str]| {
        let finish = TraceEvent::step("item_lifecycle", Some("i"), "active", "finish", "done")
            .with_actions(actions.iter().copied());
        let trace = format_jsonl_trace(&[finish]).unwrap();
        format!("cat <<'TRACE'\n{trace}TRACE\n")
    };
    carry(
        &[("design/items.fair", design)],
        &writes(&["Log.Write", "Disk.Write"]),
        &writes(&["Write"]),
        "Disk.Write",
    );
}

#[test]
fn todo_allows_both_reopen_outcomes_but_requires_the_finish_stamp() {
    todo_without("stamp_finished");
}

#[test]
fn todo_reopening_to_active_requires_the_reopen_count() {
    todo_without("count_reopen");
}

fn todo_without(effect: &str) {
    let trace = include_str!("../../../../examples/todo/verify/traces/todo.jsonl");
    // The example covers both reopen branches. Exercise the other moves on fresh items.
    let mut other = Vec::new();
    let mut record = |id, state, events: &str, next, actions: &[&str]| {
        for event in events.split_whitespace() {
            other.push(
                TraceEvent::step("item_lifecycle", Some(id), state, event, next)
                    .with_actions(actions.iter().copied()),
            );
        }
    };
    record("a", "open", "block unblock finish reopen", "open", &[]);
    record("a", "open", "drop", "dropped", &["clear_blocker"]);
    record("b", "open", "start", "active", &[]);
    record("b", "active", "start unblock reopen", "active", &[]);
    record("b", "active", "block", "blocked", &["set_blocker"]);
    record("b", "blocked", "start block finish reopen", "blocked", &[]);
    record("b", "blocked", "unblock", "active", &["clear_blocker"]);
    record("b", "active", "drop", "dropped", &["clear_blocker"]);
    record("c", "open", "start", "active", &[]);
    record("c", "active", "block", "blocked", &["set_blocker"]);
    record("c", "blocked", "drop", "dropped", &["clear_blocker"]);
    record("d", "open", "start", "active", &[]);
    record("d", "active", "finish", "done", &["stamp_finished"]);
    record("d", "done", "start block unblock finish drop", "done", &[]);
    let other = format_jsonl_trace(&other).unwrap();
    let replay = format!("cat <<'TRACE'\n{trace}{other}TRACE\n");
    carry(
        &[
            (
                "design/vocab.fair",
                include_str!("../../../../examples/todo/design/vocab.fair"),
            ),
            (
                "design/items.fair",
                include_str!("../../../../examples/todo/design/items.fair"),
            ),
        ],
        &replay,
        &replay.replacen(&format!(r#","actions":["{effect}"]"#), "", 1),
        effect,
    );
}
