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
    todo!()
}

/// A job whose adapter's task handed in a record of the steps of `program`, after which the job said what `ends` gives for its tip.
fn handed_in(
    files: &[(&str, &str)],
    program: &str,
    ends: impl Fn(ViewCommit) -> Vec<Said>,
) -> (Scratch, FakeBackend, TestHost) {
    todo!()
}

/// A line for each run of the adapter.
const LOG: &str = ".git/runs";

fn ran(root: &Path, times: usize) {
    todo!()
}

/// A job settled on `program`, then on `broken`, whose recorded step departs from the design by `reason`: the settle asks a review what is wrong.
fn carry(files: &[(&str, &str)], program: &str, broken: &str, reason: &str) -> Mismatched {
    todo!()
}

/// The mismatch the brief of the newest reviewer asks about, if any.
fn asked_about(host: &TestHost, backend: &FakeBackend) -> Option<(MismatchId, String)> {
    todo!()
}

/// Writes the adapter that runs `body` in the worktree `dir`.
fn write_adapter(dir: &Path, body: &str) {
    todo!()
}

/// What the engine said after `since` that a settle ends with.
fn settles(host: &TestHost, since: Option<EventId>) -> Vec<Said> {
    todo!()
}

fn stands(host: &TestHost) -> JobStands {
    todo!()
}

/// The newest reviewer launched.
fn reviewer_of(backend: &FakeBackend) -> Caller {
    todo!()
}

fn words(text: &str) -> NonBlankWords {
    todo!()
}

impl Mismatched {
    /// A job whose code finishes an item without the stamp its design asks for.
    fn unstamped() -> Mismatched {
        todo!()
    }

    /// The newest reviewer ends with `answer` on the mismatch.
    fn answer(&self, answer: WhatIsWrong) -> Result<(), Error> {
        todo!()
    }

    /// The reviewer says the recording is wrong, and the task that writes it again leaves `body` in it.
    fn written_again(&self, body: &str) {
        todo!()
    }

    /// The job waits on a person over the mismatch, for `asked`.
    fn waits_on_a_person(&self, asked: impl Fn(&AskedWhy) -> bool) {
        todo!()
    }
}

/// The answer that `file` records the wrong steps.
fn recording(file: &str) -> WhatIsWrong {
    todo!()
}

#[test]
fn a_recording_a_reviewer_says_is_wrong_is_written_again_and_the_job_settles() {
    todo!()
}

#[test]
fn a_mismatch_there_again_after_its_fix_waits_on_a_person() {
    todo!()
}

#[test]
fn a_first_recording_that_departs_is_taken_and_a_review_is_asked_what_is_wrong() {
    todo!()
}

#[test]
fn what_else_fails_a_run_with_a_mismatch_is_said_at_once() {
    todo!()
}

#[test]
fn a_recording_that_leaves_out_a_step_goes_back_to_its_task() {
    todo!()
}

#[test]
fn a_review_that_ends_with_no_answer_leaves_its_mismatch_to_a_person() {
    todo!()
}

#[test]
fn a_settle_asks_its_review_behind_one_that_runs() {
    todo!()
}

#[test]
fn a_design_a_reviewer_says_is_wrong_waits_on_a_person_who_lets_it_stand() {
    todo!()
}

#[test]
fn a_person_has_a_mismatch_investigated_again() {
    todo!()
}

#[test]
fn a_reviewer_answers_each_mismatch_with_files_a_task_writes() {
    todo!()
}

#[test]
fn an_illegal_destination_fails_at_settle() {
    todo!()
}

#[test]
fn one_short_action_cannot_witness_two_distinct_calls() {
    todo!()
}

#[test]
fn todo_allows_both_reopen_outcomes_but_requires_the_finish_stamp() {
    todo!()
}

#[test]
fn todo_reopening_to_active_requires_the_reopen_count() {
    todo!()
}

fn todo_without(effect: &str) {
    todo!()
}
