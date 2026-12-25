//! End-to-end integration tests for [`fair_protocol::HostMode::External`]:
//! `poll`, `bind`, `unbind`, blocking `check`, parallel worktree isolation,
//! `SentBack` and `ask`/`answer` delivery, `keep_edits`, and `fairbanks serve`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::{FakeBackend, Plain as _, Shows as _};
use fair_carry::{JobStands, Tell, Verdict};
use fair_os::Disk;
use fair_protocol::calls::{self, Connection, HostCall as _};
use fair_protocol::events::{EventChoice, Fact, Ruling, Told};
use fair_protocol::statements::{ReviewEnd, ReviewOf, ReviewRange};
use fair_protocol::views::{Brief, CheckReply, PollReply, ReviewReply, Reviewing, SlotKind};
use fair_protocol::{CallRefused, Caller, EventId, HostMode, OnDisk, Service, SlotId};

const PROJECT: &str = "# fair 1.0\n";
const CODE_PROJECT: &str = "# fair 1.0\nvia deliver.code { path = \"..\" }\ndeliver.check smoke { program = \"true\", args = [] }\n";
const CODE_DESIGN: &str = "# fair\nconst max_items: int = 100\n";
const MANIFEST: &str =
    "[package]\nname = \"extitems\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n";
const CODE_BODY: &str =
    "//! External test crate.\n\n/// Maximum items.\npub const MAX_ITEMS: i64 = 100;\n";

const GUIDE_A: &str = "deliver.page guide_a { path = \"../docs/a.md\", reach = internals, polish = false, about = \"Guide A.\", covers = { alpha } }\n";
const GUIDE_B: &str = "deliver.page guide_b { path = \"../docs/b.md\", reach = internals, polish = false, about = \"Guide B.\", covers = { beta } }\n";
const ALPHA_FAIR: &str = "# fair\nconst alpha_max: int = 10\n";
const BETA_FAIR: &str = "# fair\nconst beta_max: int = 20\n";

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        todo!()
    }

    fn git(&self, args: &[&str]) -> String {
        todo!()
    }

    fn write(&self, path: &str, text: &str) {
        todo!()
    }

    fn commit(&self, msg: &str) {
        todo!()
    }

    fn file(&self, path: &str) -> String {
        todo!()
    }

    fn start_external(&self) -> std::sync::Arc<fair_host::Host> {
        todo!()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        todo!()
    }
}

fn poll_until(
    host: &dyn Service,
    since: Option<EventId>,
    mut pred: impl FnMut(&PollReply) -> bool,
) -> PollReply {
    todo!()
}

/// Completes one code-layer task (`module_map`, `Cargo.toml`, `skeleton`, `bodies`, or `comments`)
/// in `worktree`, returning `true` when it exercised a blocking `check` call on the bodies task.
fn complete_code_task(
    host: &dyn Service,
    caller: &Caller,
    worktree: &Path,
    brief_text: &str,
) -> bool {
    todo!()
}

#[test]
fn external_multi_layer_code_carry_ties_blocking_check_and_settle() {
    todo!()
}

#[test]
fn external_parallel_seats_isolate_worktrees_and_deliver_sent_back() {
    todo!()
}

fn ask_and_answer(
    host: &dyn Service,
    worker: &fair_agent::SessionId,
    cursor: Option<EventId>,
) -> PollReply {
    todo!()
}

#[test]
fn external_ask_answer_and_unbind_keep_edits_roundtrip() {
    todo!()
}

#[test]
fn serve_subcommand_binds_custom_socket_and_exits_on_finish() {
    todo!()
}

fn submit_page(
    host: &dyn Service,
    worker: &fair_agent::SessionId,
    worktree: &Path,
    rel: &str,
    text: &str,
) {
    todo!()
}

fn run_external_review(host: &dyn Service, cursor: Option<EventId>) {
    todo!()
}

fn take_task_slot(host: &dyn Service, poll: &PollReply) -> (fair_agent::SessionId, PathBuf) {
    todo!()
}

#[test]
fn external_reader_and_reviewer_slots_complete_end_to_end() {
    todo!()
}

#[test]
fn external_mode_refusals_and_safe_keep_edits_unbind() {
    todo!()
}

#[test]
fn external_session_ended_skips_parking_and_observe_checks_without_stalling_workers() {
    todo!()
}

/// A repository with a check `built` that builds, and the folder its jobs build in, held as by a build of another job.
fn building(name: &str) -> (Repo, Option<fair_os::FileLock>) {
    todo!()
}

#[test]
fn a_host_ends_only_after_the_calls_that_wait_on_a_check_so_the_next_tells_nothing_twice() {
    todo!()
}

#[test]
fn an_external_workers_call_on_a_check_that_stands_still_ends_and_its_result_reaches_the_poll() {
    todo!()
}

#[test]
fn a_poll_names_a_worker_let_go_with_edits_that_do_not_read() {
    todo!()
}

#[test]
fn serve_ends_with_the_finish_it_resumed() {
    todo!()
}
