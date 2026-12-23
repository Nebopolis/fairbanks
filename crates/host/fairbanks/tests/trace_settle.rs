//! Explicit adapters run again at settle on the landed tree.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

mod common;

use common::{FakeBackend, TestHost};
use fair_carry::Said;
use fair_os::{Disk, Scratch};
use fair_project::Repository;
use fair_protocol::events::{Event, Fact};
use fair_protocol::{Caller, Service, calls};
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

fn carry(files: &[(&str, &str)], program: &str, broken: &str, reason: &str) {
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
    let dir = backend.worktree(root, launch.name());
    let log = root.join(".git/runs");
    let adapter = dir.join("verify/run.sh");
    common::write(
        &adapter,
        &format!(
            "#!/bin/sh\nset -eu\nsh -e items.sh > \"$1\"\necho ran >> '{}'\n",
            log.display()
        ),
    );
    Disk::set_mode(&adapter, 0o755).unwrap();
    let outcome = |since| {
        let events = host.events(calls::Events { since });
        let mut ends = events.iter().map(Event::fact).filter(|f| f.is_settle());
        let (Some(Fact::Engine(said)), None) = (ends.next(), ends.next()) else {
            panic!("expected one settle: {events:?}");
        };
        said.clone()
    };
    let since = host.newest();
    host.done(worker, "observe the item lifecycle").unwrap();
    assert_eq!(outcome(since), Said::Settled(repo.head().unwrap()));
    assert_eq!(common::text_of(&log).unwrap(), "ran\nran\n");

    let since = host.newest();
    common::write(root.join("items.sh"), broken);
    host.poke();
    let result = outcome(since);
    assert_eq!(common::text_of(&log).unwrap(), "ran\nran\nran\n");
    let Said::ChecksFailed { at, failed, .. } = result else {
        panic!("expected a failed settle for {reason}: {result:?}");
    };
    assert_eq!(at, repo.head().unwrap());
    let [failure] = failed.as_slice() else {
        panic!("{failed:?}")
    };
    let check = format!("run:{}/adapters", common::id_of(root, "spec"));
    assert_eq!(failure.check(), check.parse().unwrap());
    let detail = common::excerpt(failure);
    assert!(
        detail.contains("verify.trace_mismatch") && detail.contains(reason),
        "{detail}"
    );
}

#[test]
fn finish_without_the_required_stamp_fails_at_settle() {
    carry(
        &[("design/items.fair", SMALL)],
        FINISH,
        &FINISH.replace(" stamp_finished;", ""),
        "stamp_finished",
    );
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
