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
    todo!()
}

#[test]
fn finish_without_the_required_stamp_fails_at_settle() {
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
