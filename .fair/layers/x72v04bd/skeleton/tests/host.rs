//! The host driven through the fake backend over a real git repository.
//! Git is the boundary here, so each test makes a small temporary repo.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use common::{
    Began as _, DryRuns as _, FakeBackend, Plain as _, Shows as _, Spelled, Taken, TestHost,
    check_call, check_result_from_wire, excerpt, page, sent, texts, tool_words, worker_check,
};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use fair_agent::{Access, Backend, Fake, SessionId, SessionState};
use fair_base::{
    CallAgain, EditKind, Fails as _, Failure, JobHash, Plainly, RepoPath, ReportKind, RuntimeDir,
};
use fair_carry::{
    Decided, Decision, GivenIndex, IndexSource, JobStands, RowId, Said, TaskEnded, TaskId,
    TaskState, Tell, Verdict,
};
use fair_host::{Host, SlowKind, SlowWork, StateEdit};
use fair_os::{Disk, FileLock};
use fair_project::{DesignFinished, NonBlankWords, Report, Repository};
use fair_protocol::calls::{self, HostCall as _};
use fair_protocol::events::{
    Event, EventChoice, Fact, FeedItem, HostOp, Ruled, Ruling, Stall, Told,
};
use fair_protocol::statements::{ReviewEnd, ReviewOf, ReviewRange};
use fair_protocol::views::{
    Brief, CheckReply, Details, EventWaits, NextStep, ReviewBrief, ReviewReply, Reviewing,
};
use fair_protocol::{
    CallRefused, Caller, Error, EventId, Home, HostLock, HostMode, Hosts as _, OnDisk, Returns,
    Role, Service, UserDir,
};

/// An empty code index in place of rust-analyzer's.
fn given() -> IndexSource {
    todo!()
}

const ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\n";

/// The tool's settings file.
const SETTINGS: &str = "design/meta/settings.toml";

/// The tool's settings of a tooled project.
const TOOLED: &str = "mode = \"tooled\"\n";

/// The `notes` page, the one output the tests' design declares.
const PAGE: &str = common::PAGE;

/// The `notes` folder: its intent, saying `name`, and the one node the page
/// states.
fn notes(name: &str) -> String {
    todo!()
}

/// Where the tests' repositories go: the build's own temporary directory,
/// so a run that is killed leaves nothing in the system's.
fn scratch_dir() -> &'static Path {
    todo!()
}

/// Who `caller`, working in `cwd`, is among the job checkouts `jobs`, as a user directory that links them finds it.
fn home_among(caller: &Caller, cwd: &Path, jobs: &[PathBuf]) -> Home {
    todo!()
}

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        todo!()
    }

    fn on_branch(name: &str, branch: &str) -> Self {
        todo!()
    }

    /// A shared repository that holds no design. It tracks the page, so a
    /// tooled job writes the page on its branch rather than as a generated doc.
    fn shared(name: &str) -> Self {
        todo!()
    }

    fn with(name: &str, branch: &str, path: &str, text: &str) -> Self {
        todo!()
    }

    fn path(&self) -> &Path {
        todo!()
    }

    fn git(&self, args: &[&str]) -> String {
        todo!()
    }

    fn write(&self, path: &str, text: &str) {
        todo!()
    }

    /// Writes `root` as the design's root file, with the settings of a tooled project.
    fn write_tooled(&self, root: &str) {
        todo!()
    }

    fn read(&self, path: &str) -> String {
        todo!()
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        todo!()
    }
}

/// A host of the checkout `root` on `backend`'s sessions, which looks at HEAD once it started, as a session's start of its host does, and has run what that left due.
fn start_in(root: &Path, backend: &FakeBackend) -> TestHost {
    todo!()
}

/// A host of the checkout `root` on `backend`'s sessions, which looks at HEAD once it started, with what that left due still running.
fn started_in(root: &Path, backend: &FakeBackend) -> TestHost {
    todo!()
}

/// [`started_in`], the host started with `options`.
fn started_with(root: &Path, backend: &FakeBackend, options: fair_host::Options) -> TestHost {
    todo!()
}

impl Drop for Repo {
    fn drop(&mut self) {
        todo!()
    }
}

/// Renders one feed item to plain text for assertions.
fn render_feed_item(item: &FeedItem) -> String {
    todo!()
}

/// Each line the feed holds now, rendered plainly.
fn lines(feed: &Receiver<FeedItem>) -> Vec<String> {
    todo!()
}

/// Each raised event the feed holds now.
fn feed_events(feed: &Receiver<FeedItem>) -> Vec<Event> {
    todo!()
}

/// Drains every check and slow lane on `host`, then reads the settled or checks-failed event from `feed`.
fn settled_on_feed(host: &Host, feed: &Receiver<FeedItem>) -> Event {
    todo!()
}

/// Whether `fact` records a host stall, host fault, or engine stuck/unbuilt/failed condition.
fn is_stuck_fact(fact: &Fact) -> bool {
    todo!()
}

/// Non-blank words built from a test string.
fn non_blank(text: &str) -> NonBlankWords {
    todo!()
}

/// Whether `design` reports a merged design.
fn design_merged(design: Option<&DesignFinished>) -> bool {
    todo!()
}

/// Fetches a reviewer's typed review brief.
fn review_brief(host: &TestHost, reviewer: &SessionId) -> ReviewBrief {
    todo!()
}

/// Each worker's workspace, by its launch.
fn workspace(repo: &Repo, backend: &FakeBackend, worker: &SessionId) -> PathBuf {
    todo!()
}

/// Writes the page in a worker's workspace with `text` as its prose.
fn write_outputs(repo: &Repo, backend: &FakeBackend, worker: &SessionId, text: &str) {
    todo!()
}

/// Writes the page in a worker's workspace, hands it back, and gives what the worker's feed told it by then.
fn hand_back(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    worker: &SessionId,
    text: &str,
) -> Vec<Told> {
    todo!()
}

/// Has `worker` call submit with no rows, and gives the reply.
fn finished_call(host: &Host, worker: &SessionId) -> Result<fair_carry::HandBack, Error> {
    todo!()
}

/// Writes the page in a worker's workspace and submits it.
fn finish(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    worker: &SessionId,
    text: &str,
) -> Taken {
    todo!()
}

#[test]
fn design_edits_land_as_one_commit_per_change_on_the_scratch_branch() {
    todo!()
}

/// A host whose slow work of `kinds` waits until the test runs it, and that work, with the lands of its first settle run.
fn start_holding(repo: &Repo, backend: &FakeBackend, kinds: &[SlowKind]) -> (TestHost, SlowWork) {
    todo!()
}

/// Runs each held piece of `kind`, and what each leaves due, until none waits.
fn run_held(host: &TestHost, slow: &SlowWork, kind: SlowKind) {
    todo!()
}

/// A land moves the branch only from the commit it was read at: when another
/// commit arrives while the land waits to run, the land does not move, reads
/// HEAD, and the change lands again on top of the new commit, with no conflict.
#[test]
fn a_commit_that_arrives_while_a_change_lands_stays_under_it() {
    todo!()
}

#[test]
fn a_dirty_file_a_land_writes_becomes_a_conflict_and_retry_lands_the_change() {
    todo!()
}

#[test]
fn an_ignored_file_a_land_would_add_becomes_a_conflict_and_keeps_its_content() {
    todo!()
}

#[test]
fn a_repository_on_master_moves_to_the_scratch_branch() {
    todo!()
}

#[test]
fn a_repository_on_main_moves_to_the_settings_scratch_branch() {
    todo!()
}

#[test]
fn a_repository_on_another_branch_stays_on_it() {
    todo!()
}

#[test]
fn a_checkout_on_main_refuses_to_start_while_another_has_the_scratch_branch() {
    todo!()
}

/// Adds a linked worktree of `repo` at `dir`, on a new `branch` when one is given, from `start` or HEAD.
fn worktree_add(repo: &Repo, branch: Option<&str>, dir: &Path, start: Option<&str>) {
    todo!()
}

/// A linked worktree of a repository on its own branch, removed on drop.
struct Job(PathBuf);

impl Job {
    fn add(repo: &Repo, branch: &str) -> Self {
        todo!()
    }

    fn write(&self, path: &str, text: &str) {
        todo!()
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        todo!()
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        todo!()
    }
}

#[test]
fn hosts_in_two_job_checkouts_land_on_their_own_branches_with_their_own_workers() {
    todo!()
}

#[test]
fn a_starting_host_keeps_the_workers_of_a_removed_job_checkout() {
    todo!()
}

#[test]
fn orphans_lists_a_removed_jobs_refs_and_removes_them_on_request() {
    todo!()
}

#[test]
fn finish_on_a_host_that_never_resumed_retires_the_parked_workers_unwoken_and_unparks_the_job() {
    todo!()
}

#[test]
fn finish_retires_only_this_jobs_workers_and_stops_the_host() {
    todo!()
}

#[test]
fn a_host_after_finish_numbers_its_changes_from_c1() {
    todo!()
}

#[test]
fn a_next_start_after_finish_keeps_events_past_the_old_newest_seq_and_nothing_else() {
    todo!()
}

/// Starts a host, then lands one change with its worker's output.
fn landed_once(repo: &Repo, backend: &FakeBackend) -> TestHost {
    todo!()
}

#[test]
fn undo_commits_only_on_the_scratch_branch_and_once_per_change() {
    todo!()
}

#[test]
fn a_change_waits_with_an_event_while_head_is_off_the_scratch_branch() {
    todo!()
}

/// A change whose land waits while HEAD is off the job branch waits over a
/// restart, and lands once the new host sees HEAD back on the branch.
#[test]
fn a_restarted_host_lands_a_change_that_waited_off_the_branch() {
    todo!()
}

#[test]
fn run_is_refused_while_the_host_is_paused() {
    todo!()
}

#[test]
fn a_paused_host_launches_no_worker_until_it_resumes() {
    todo!()
}

#[test]
fn a_pause_holds_a_taken_tasks_result_until_resume() {
    todo!()
}

#[test]
fn a_pause_holds_a_land_of_an_accepted_change_until_resume() {
    todo!()
}

#[test]
fn a_pause_holds_a_land_of_a_dropped_change_until_resume() {
    todo!()
}

#[test]
fn a_host_that_starts_running_accepts_a_result_held_before_it_stopped() {
    todo!()
}

#[test]
fn the_host_is_quiet_between_worker_calls_while_a_change_runs() {
    todo!()
}

#[test]
fn a_restarted_host_goes_on_with_its_change_and_keeps_its_event_ids() {
    todo!()
}

#[test]
fn attention_with_no_host_says_why_a_saved_state_does_not_read() {
    todo!()
}

#[test]
fn attention_and_why_say_what_of_the_job_they_could_not_read() {
    todo!()
}

#[test]
fn attention_fails_when_a_part_of_the_job_does_not_read() {
    todo!()
}

#[test]
fn attention_reads_what_waits_on_a_person_from_saved_state_with_no_host() {
    todo!()
}

#[test]
fn why_walks_blame_from_a_line_to_the_edit_it_carried_and_the_answers_on_its_change() {
    todo!()
}

#[test]
fn a_host_that_ended_after_its_change_moved_the_branch_records_the_land_once() {
    todo!()
}

/// The commit the ref of change `id` says it landed at, in the repository's
/// one job with change refs.
fn landed_ref(repo: &Repo, id: &str) -> Option<String> {
    todo!()
}

/// The name of the ref that marks change `id` landed, with the commit it names.
fn landed_mark(repo: &Repo, id: &str) -> Option<(String, String)> {
    todo!()
}

/// Moves back what the one ref transaction of change `id`'s land moved, as a host that ended after the land wrote its files and index and before that transaction leaves them: each ref of `moves` to its commit, and the landed mark gone.
fn unland(repo: &Repo, id: &str, moves: &[(&str, &str)]) {
    todo!()
}

/// The tree of `commit`.
fn tree_at(repo: &Repo, commit: &str) -> String {
    todo!()
}

/// Asserts that a restarted host landed change `id` on `onto` once, at the
/// tree of `built`, set nothing aside and left the checkout and index clean.
fn assert_landed_once(repo: &Repo, host: &TestHost, id: &str, onto: &str, built: &str) {
    todo!()
}

#[test]
fn a_host_that_ended_between_its_lands_read_tree_and_update_ref_lands_once() {
    todo!()
}

#[test]
fn a_tooled_host_that_ended_between_its_lands_read_tree_and_update_ref_lands_once() {
    todo!()
}

#[test]
fn a_change_whose_land_moved_the_branch_stays_landed_when_its_state_does_not_read() {
    todo!()
}

/// Saves a line in the job's state file whose engine slot no build reads, as a later build that saved its slot in another shape leaves.
fn unreadable_state(repo: &Repo) {
    todo!()
}

#[test]
fn a_finish_a_crash_split_ends_the_job_at_the_next_start() {
    todo!()
}

#[test]
fn a_state_file_whose_event_lines_do_not_read_is_set_aside_as_it_names_no_version() {
    todo!()
}

#[test]
fn an_event_log_of_another_build_is_set_aside_with_its_state_and_the_job_starts() {
    todo!()
}

#[test]
fn state_files_of_another_version_are_set_aside_each_under_its_own_name() {
    todo!()
}

#[test]
fn a_tooled_host_that_ended_after_its_land_finds_it_under_a_later_commit() {
    todo!()
}

#[test]
fn a_host_that_ended_while_its_land_left_a_cascade_leaves_it_once() {
    todo!()
}

/// The refs the job's journal keeps for its changes, as `refname` lines.
fn change_refs(repo: &Repo) -> Vec<String> {
    todo!()
}

#[test]
fn a_saved_state_a_new_build_cannot_read_is_set_aside_and_the_job_starts_from_git_and_says_why_once()
 {
     todo!()
 }

/// Raises a `Stall::Unreadable` notice on `worker` without losing its worktree by temporarily hiding `.git` during `submit`.
fn stall_unreadable(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    worker: &SessionId,
) -> Event {
    todo!()
}

#[test]
fn a_stuck_choice_whose_task_moved_on_is_closed() {
    todo!()
}

#[test]
fn a_worker_whose_runtime_runs_it_where_the_host_makes_the_worktree_starts_in_it_at_its_tasks_input()
 {
     todo!()
 }

#[test]
fn brief_resets_a_worktree_the_runtime_made_from_another_commit() {
    todo!()
}

#[test]
fn a_second_host_on_the_same_project_is_refused() {
    todo!()
}

fn repo_file(dir: &Path, path: &str) -> String {
    todo!()
}

/// The last event whose fact matches `pred`.
fn last_matching(host: &TestHost, pred: impl Fn(&Fact) -> bool) -> Event {
    todo!()
}

/// The host's own stall events that still wait, as status lists them.
fn open_stalls(host: &TestHost) -> Vec<EventId> {
    todo!()
}

/// Starts a host and cuts one change, returning its worker.
fn one_worker(repo: &Repo, backend: &FakeBackend) -> (TestHost, SessionId) {
    todo!()
}

/// [`one_worker`] on a host whose worker's check call waits `wait` for its run to end.
fn one_worker_waiting(repo: &Repo, backend: &FakeBackend, wait: Duration) -> (TestHost, SessionId) {
    todo!()
}

/// `host` once a change launched its one worker.
fn worker_on(repo: &Repo, backend: &FakeBackend, host: TestHost) -> (TestHost, SessionId) {
    todo!()
}

#[test]
fn a_worker_waiting_on_an_answer_may_stop_and_is_woken_with_one_line() {
    todo!()
}

#[test]
fn an_answer_reaches_the_worker_that_asked_though_another_seat_stands_on_its_tile() {
    todo!()
}

#[test]
fn a_worker_that_reads_its_task_in_the_turn_it_was_told_is_pushed_on_and_then_relaunched() {
    todo!()
}

#[test]
fn a_persons_wait_holds_the_change_until_a_later_answer_moves_it_on() {
    todo!()
}

#[test]
fn a_blocked_worker_relaunches_unless_waiting_on_its_own_ask() {
    todo!()
}

/// The workers removed so far, readers left out.
fn removed_workers(backend: &FakeBackend) -> Vec<SessionId> {
    todo!()
}

/// What a woken worker that has not handed its task back hears on its feed.
fn unreturned() -> String {
    todo!()
}

/// The stuck/stall/fault events raised so far.
fn stuck_events(host: &Host) -> Vec<Event> {
    todo!()
}

#[test]
fn a_worker_stopped_at_a_limit_relaunches_and_a_stalled_worker_can_be_woken_or_relaunched_on_a_model()
 {
     todo!()
 }

/// The usage limit of the login `/logins/first` that refused a turn, as its runtime reads it, which resets at `resets`.
fn login_limit(resets: std::time::SystemTime) -> fair_agent::Limit {
    todo!()
}

/// A limit that resets in an hour, and one whose reset passed.
fn held_and_reset() -> (fair_agent::Limit, fair_agent::Limit) {
    todo!()
}

/// Each event the host recorded of a turn that ended on its login's usage limit.
fn limited_events(host: &Host) -> Vec<Event> {
    todo!()
}

#[test]
fn a_worker_stopped_by_its_logins_usage_limit_waits_for_the_reset_and_goes_on_in_its_session() {
    todo!()
}

#[test]
fn a_session_launched_while_a_worker_waits_on_its_logins_usage_limit_waits_for_the_reset() {
    todo!()
}

#[test]
fn a_task_held_on_a_usage_limit_relaunches_at_once_on_a_host_whose_login_lists_none_of_its_sessions()
 {
     todo!()
 }

#[test]
fn a_clean_job_launches_no_supervisor() {
    todo!()
}

#[test]
fn a_supervisor_launches_on_the_first_event_that_needs_it_and_again_once_it_is_lost() {
    todo!()
}

#[test]
fn a_supervisors_turn_is_held_while_open_questions_wait_until_answered_or_person_waits() {
    todo!()
}

#[test]
fn a_supervisors_turn_hold_refuses_wait_matches_unbound_and_resets_when_open_set_changes() {
    todo!()
}

#[test]
fn a_supervisors_turn_holds_on_stuck_task() {
    todo!()
}

#[test]
fn a_restarted_host_tells_its_live_supervisor_the_events_still_open_when_its_feed_connects() {
    todo!()
}

#[test]
#[expect(clippy::too_many_lines, reason = "one story, each call a struct")]
fn a_settled_tip_launches_no_reviewer_and_one_asked_for_reads_a_checkout_of_the_tip_with_a_small_input()
 {
     todo!()
 }

#[test]
fn the_supervisor_launches_one_reviewer_of_a_running_change_per_state() {
    todo!()
}

#[test]
fn a_worker_that_lost_its_session_is_relaunched_with_kept_edits() {
    todo!()
}

#[test]
fn a_worker_waiting_or_idle_only_briefly_raises_no_stuck() {
    todo!()
}

/// Sets the state `observe` reports for a worker and runs `n` observe passes.
fn read_as(
    host: &TestHost,
    backend: &FakeBackend,
    worker: &SessionId,
    state: SessionState,
    n: usize,
) {
    todo!()
}

#[test]
fn one_stall_raises_one_stuck_event_and_relaunch_closes_it() {
    todo!()
}

#[test]
fn toolbox_retires_unusable_free_sessions_without_asking_the_supervisor() {
    todo!()
}

#[test]
fn new_work_for_a_worker_whose_feed_is_away_waits_for_the_feed_and_relaunches_if_unfed() {
    todo!()
}

#[test]
fn a_blocked_or_stopped_workers_task_is_relaunched_and_never_dropped() {
    todo!()
}

#[test]
fn an_ended_worker_whose_edits_cannot_be_kept_stays_for_its_relaunch() {
    todo!()
}

#[test]
fn a_worker_that_stops_twice_without_done_raises_stuck_and_can_be_woken() {
    todo!()
}

#[test]
fn a_launch_that_failed_is_no_session_that_ended_without_a_submit() {
    todo!()
}

/// The longest a working session of a fake that measures progress may show none.
const BOUND: Duration = Duration::from_mins(15);
/// Well within the bound.
const MINUTE: Duration = Duration::from_mins(1);
/// Well past the bound.
const HOUR: Duration = Duration::from_hours(1);

#[test]
fn a_worker_working_with_no_progress_past_the_bound_is_relaunched_by_the_host() {
    todo!()
}

#[test]
fn a_worker_read_by_turns_as_idle_and_working_with_no_progress_is_relaunched() {
    todo!()
}

#[test]
fn a_worker_that_moves_between_idle_readings_is_left_alone() {
    todo!()
}

#[test]
fn a_worker_whose_progress_moves_is_not_raised_however_long_its_turn_runs() {
    todo!()
}

#[test]
fn an_unreadable_stall_closes_when_host_relaunches_a_hung_worker() {
    todo!()
}

#[test]
fn a_worker_its_runtime_cannot_measure_is_never_raised_as_hung_and_working_closes_its_stall() {
    todo!()
}

#[test]
fn a_worker_given_its_next_task_after_a_long_idle_gets_the_whole_bound_again() {
    todo!()
}

#[test]
fn a_worker_working_with_no_usage_reading_on_a_runtime_that_measures_is_relaunched_as_hung() {
    todo!()
}

#[test]
fn a_worker_blocked_past_the_bound_then_answered_and_working_is_not_raised_on_its_next_pass() {
    todo!()
}

/// One observe pass of the host as of `now`, which leaves a reader its reading, where the test host's pass would hand it one.
fn host_observes(host: &TestHost, now: Instant) {
    todo!()
}

/// A host on `backend`, which measures progress, whose reader of an edit read its brief and showed no progress from `start` past the bound, triggering a host relaunch.
fn hung_reader(repo: &Repo, backend: &FakeBackend, start: Instant) -> (TestHost, SessionId) {
    todo!()
}

#[test]
fn a_reader_reading_with_no_progress_past_the_bound_is_relaunched_and_reads_the_edit_into_a_plan() {
    todo!()
}

#[test]
fn a_reader_past_relaunch_bound_drops_the_reading_without_pausing() {
    todo!()
}

#[test]
fn a_reader_that_cannot_be_woken_relaunches_up_to_bound_then_drops_reading() {
    todo!()
}

#[test]
fn a_job_left_owing_work_with_nothing_running_raises_a_fault() {
    todo!()
}

/// Runs `program` with `args`, failing the test unless it succeeds.
fn runs(program: &str, args: &[&str]) {
    todo!()
}

/// A named pipe in the scratch folder, `name` unique among the tests: its reader waits until the test writes it.
fn fifo(name: &str) -> String {
    todo!()
}

#[test]
fn a_supervisor_waiting_on_its_own_check_past_the_bound_is_not_replaced() {
    todo!()
}

#[test]
fn a_supervisor_working_with_no_progress_past_the_bound_is_replaced_by_a_new_one_on_the_event_it_left_open()
 {
     todo!()
 }

#[test]
fn a_reviewer_working_with_no_progress_past_the_bound_ends_its_review_unfinished_so_the_next_call_reads_its_range_again()
 {
     todo!()
 }

/// The fullest a session's context may be, in tokens, for a fake that bounds it to take a new task.
const FULLEST: u64 = 1_000;

/// A host whose fake bounds a session's context at [`FULLEST`], with one worker that read its brief and whose context the last observe pass read as `context`.
fn one_filled_worker(repo: &Repo, backend: &FakeBackend, context: u64) -> (TestHost, SessionId) {
    todo!()
}

/// Finishes `worker`'s task, and has a second change give its seat the next.
fn second_task(repo: &Repo, backend: &FakeBackend, host: &TestHost, worker: &SessionId) {
    todo!()
}

#[test]
fn toolbox_retires_a_full_session_only_after_its_task_is_done() {
    todo!()
}

#[test]
fn a_seat_whose_session_context_is_past_the_bound_takes_its_next_task_on_a_new_session() {
    todo!()
}

#[test]
fn a_seat_whose_session_context_is_within_the_bound_wakes_it_for_its_next_task() {
    todo!()
}

#[test]
fn a_seat_whose_session_context_is_past_the_bound_keeps_it_when_it_opens_again_for_the_task_it_holds()
 {
     todo!()
 }

/// A worker's server can list its tools before the launch gives back the session's id: the host holds the session by the id it gives, and the launch's end keeps it.
#[test]
fn a_worker_that_lists_its_tools_while_its_launch_runs_is_held() {
    todo!()
}

/// A launched worker gets its task's line once its server lists its tools, and only then is sent back; repeated unbriefed stops route through host relaunch before sticking with `Stall::Unbriefed`.
#[test]
fn a_launched_worker_gets_its_task_once_seated_and_only_then_is_sent_back() {
    todo!()
}

/// A result diffed from the last task's tree against this task's input could reverse landed work.
#[test]
fn a_done_repeated_after_the_next_task_is_given_refuses_and_the_task_stays_working() {
    todo!()
}

#[test]
fn a_worker_that_cannot_be_woken_is_retired_before_its_replacement_launches() {
    todo!()
}

#[test]
fn an_answer_for_a_worker_that_cannot_be_woken_raises_stuck() {
    todo!()
}

#[test]
fn a_line_a_closed_feed_did_not_print_waits_for_the_next_feed() {
    todo!()
}

/// Asks and answers a question per entry of `answers`, and gives the line each tells the worker.
fn answered(host: &TestHost, worker: &SessionId, answers: &[&str]) -> Vec<String> {
    todo!()
}

#[test]
fn a_closed_feeds_queued_lines_reach_the_next_feed_in_the_order_told() {
    todo!()
}

#[test]
fn a_feed_closed_with_no_unprinted_line_keeps_its_queued_lines() {
    todo!()
}

#[test]
fn an_old_feed_closing_under_a_newer_one_gives_it_its_queued_lines() {
    todo!()
}

#[test]
fn a_newer_feed_closing_first_leaves_the_older_lines_ahead_of_its_own() {
    todo!()
}

#[test]
fn a_restarted_workers_new_feed_prints_its_new_work_once() {
    todo!()
}

#[test]
fn a_new_host_tells_each_worker_at_work_again_as_a_line_it_handed_may_be_lost() {
    todo!()
}

// No later pass moves a working task, so a job stopped between its start and its launch would hang.
#[test]
fn a_task_saved_working_before_its_worker_launched_gets_one_at_the_next_start() {
    todo!()
}

/// A design whose name `dup` is declared twice.
const DUP: &str = "# fair\nenum dup = a\nenum dup = b\n";
const NOTES_OK: &str = "# fair\nenum st = a | b\n";
const DOOR_OK: &str = "# fair\nenum other = p | q\n";
const DOOR_NAMES: &str = "# fair\nenum other = p | q\nenum other = r\n";

/// A repository at a commit that holds the root, `notes` and `door`.
fn two_designs(name: &str, notes: &str, door: &str) -> Repo {
    todo!()
}

/// The diff that writes `path` as `text`, leaving the checkout as it was.
fn diff_of(repo: &Repo, path: &str, text: &str) -> String {
    todo!()
}

const NOTES_MACHINE: &str = "# fair\nenum st = a | b\nenum ev = go\nrecord r { st: st }\nmachine m over r.st on ev initial a otherwise refuse\n  a on go → b\n";

/// A review compares whole lists: fixing an error names no finding it stood
/// in front of, and adding one hides no finding of a later kind.
#[test]
fn a_review_lists_only_new_findings_whatever_error_stands_in_front() {
    todo!()
}

#[test]
fn a_page_removed_by_hand_is_written_again_as_it_was_carried_with_no_worker() {
    todo!()
}

#[test]
fn a_fair_file_outside_the_design_directory_is_no_change() {
    todo!()
}

/// Commits `files` on the checked-out branch as another author, as a pull
/// brings them.
fn ann_commits(repo: &Repo, files: &[(&str, &str)]) {
    todo!()
}

/// Ann removes the page in a commit, an edit no layer carries back.
fn ann_removes_the_page(repo: &Repo) {
    todo!()
}

/// Commits what is staged as Ann, an upstream author.
fn commit_as_ann(repo: &Repo) {
    todo!()
}

#[test]
fn commits_that_move_the_branch_under_a_change_land_first_and_the_change_runs_again_on_top() {
    todo!()
}

/// The worker of the running change's first task, none when no change runs.
fn task_worker(host: &TestHost) -> Option<SessionId> {
    todo!()
}

/// Finishes each change that runs, writing `text` as the page, until none runs; gives the last worker.
fn drain_until_carry(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) -> SessionId {
    todo!()
}

#[test]
fn commits_that_change_what_a_running_change_writes_set_it_aside_at_once() {
    todo!()
}

#[test]
fn a_paused_host_tells_of_a_moved_branch_once_it_resumes() {
    todo!()
}

#[test]
fn an_extended_commit_is_in_later_briefs_and_its_reading_runs_after_the_land() {
    todo!()
}

#[test]
fn commits_that_change_what_a_running_change_writes_refuse_extend() {
    todo!()
}

#[test]
fn a_review_says_a_running_change_runs_again_on_top_of_what_it_would_bring() {
    todo!()
}

#[test]
fn a_tooled_host_tells_of_commits_that_move_its_branch_under_a_change() {
    todo!()
}

#[test]
fn a_commit_that_changes_nothing_a_running_change_writes_stays_under_it() {
    todo!()
}

#[test]
fn a_run_the_jobs_supervisor_asks_for_tells_a_person_when_it_lands() {
    todo!()
}

#[test]
fn a_run_set_aside_by_commits_that_move_the_branch_runs_again_on_top() {
    todo!()
}

#[test]
fn a_run_cancelled_over_commits_that_change_what_it_writes_runs_again() {
    todo!()
}

#[test]
fn a_run_whose_paths_do_not_resolve_is_refused_at_its_call_and_lets_the_cut_go_on() {
    todo!()
}

#[test]
fn a_design_edit_the_user_commits_cascades_too() {
    todo!()
}

// A finish must not lose the edit of the change it drops.
#[test]
fn the_next_job_carries_the_edit_of_the_change_a_finish_dropped() {
    todo!()
}

#[test]
fn a_review_reports_what_a_branch_or_a_diff_would_bring_and_applies_nothing() {
    todo!()
}

const TOOLED_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\n";

/// The commit of the one job design branch of a repository.
fn design_head(repo: &Repo) -> String {
    todo!()
}

/// The one job design branch of a repository.
fn job_design(repo: &Repo) -> String {
    todo!()
}

/// A tooled host whose second change, which writes the local carry record,
/// runs on its worker.
fn tooled_second_change(name: &str) -> (Repo, FakeBackend, TestHost, SessionId) {
    todo!()
}

/// A tooled host whose second change runs on its worker, with the slow work it runs, which a test may hold from then on.
fn tooled_second_change_held(name: &str) -> (Repo, FakeBackend, TestHost, SessionId, SlowWork) {
    todo!()
}

#[test]
fn a_tooled_change_whose_design_branch_cannot_move_lands_neither_half() {
    todo!()
}

#[test]
fn a_tooled_local_file_removed_while_the_host_was_stopped_stays_removed() {
    todo!()
}

#[test]
fn a_tooled_checkout_with_no_tip_on_record_takes_the_local_files_it_lacks() {
    todo!()
}

#[test]
fn a_tooled_host_with_no_state_file_stands_where_its_lands_and_writes_left_the_job() {
    todo!()
}

#[test]
fn a_native_host_with_no_state_file_stands_at_its_newest_land() {
    todo!()
}

#[test]
fn a_tooled_start_that_is_refused_writes_no_design_branch_or_exclude() {
    todo!()
}

#[test]
fn a_tooled_design_merge_that_conflicts_at_finish_finishes_once_its_copies_are_resolved() {
    todo!()
}

#[test]
fn finish_finds_a_tooled_jobs_code_rebased_with_other_commits_between() {
    todo!()
}

/// A tooled job whose squash on main was amended to leave out the page.
/// Finish refuses until the job merges main and commits to the squash's tree,
/// which it has done on return. Returns the squash.
fn tooled_job_at_an_amended_squash(name: &str) -> (Repo, TestHost, String) {
    todo!()
}

#[test]
fn finish_finds_a_tooled_jobs_code_by_the_tree_of_its_amended_squash() {
    todo!()
}

#[test]
fn finish_refuses_a_tooled_job_with_later_work_on_its_amended_squash() {
    todo!()
}

#[test]
fn a_tooled_job_whose_code_is_on_no_default_branch_does_not_finish_and_carries_on() {
    todo!()
}

#[test]
fn a_restart_applies_the_tooled_finish_it_saved_and_keeps_the_jobs_refs_while_it_cannot() {
    todo!()
}

#[test]
fn a_saved_finish_refused_over_a_later_design_commit_leaves_the_host_up_for_the_next_finish() {
    todo!()
}

#[test]
fn a_tooled_jobs_findings_stay_on_its_design_branch() {
    todo!()
}

#[test]
#[expect(clippy::too_many_lines, reason = "one story, each call a struct")]
fn a_tooled_job_keeps_its_design_local_and_finish_merges_it_after_a_squash() {
    todo!()
}

/// A second job starts from the merged design, and leaves another author's
/// commit on its branch as it is.
fn a_second_tooled_job_starts_from_the_merged_design(repo: &Repo, backend: &FakeBackend) {
    todo!()
}

/// A tooled root whose checks read the worker's files and write into a
/// local directory and into the outputs' directory, which the repository
/// does not ignore.
const TOOLED_CHECKED_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\ndeliver.check build { program = \"cp\", args = [\"-r\", \"docs\", \"layers\"] }\ndeliver.check log { program = \"sh\", args = [\"-c\", \"mkdir -p docs && cp design/root.fair docs/check.log\"] }\n";

#[test]
fn a_tooled_job_in_a_worktree_keeps_check_output_and_its_squash_out_and_leaves_the_main_checkouts_own_copy()
 {
     todo!()
 }

/// A root whose checks run git and read an ignored file.
const GIT_CHECKED_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\ndeliver.check status { program = \"git\", args = [\"status\", \"--porcelain\", \"--untracked-files=all\"] }\ndeliver.check env { program = \"cat\", args = [\".env\"] }\n";

#[test]
fn checks_a_root_gains_after_start_run_git_on_the_workers_files_and_read_its_included_files() {
    todo!()
}

#[test]
fn checks_of_two_worktrees_take_one_check_checkout_in_turn_and_finish_removes_the_pool() {
    todo!()
}

/// A line that arrives after `done` costs the worker one refused call.
#[test]
fn a_worker_that_holds_no_task_is_refused_a_check() {
    todo!()
}

#[test]
fn a_workers_design_check_reads_the_design_and_code_in_its_workspace() {
    todo!()
}

/// The doc line of a second document, `door_guide`, which covers the folder `door`.
const DOOR_DOC: &str = "deliver.page door_guide { path = \"../docs/door.md\", reach = internals, polish = false, covers = { door } }\n";

/// A folder `name` of more nodes than half a document tile holds, so each
/// page that covers one is a tile of its own.
fn many(name: &str) -> String {
    todo!()
}

/// Writes the page `brief` names in `dir`, the notes page or the door page,
/// with `text` as its prose, and submits the task under way.
fn submit_named(host: &Host, dir: &Path, brief: &str, text: &str) {
    todo!()
}

/// Writes the page in `dir` and submits the task under way.
fn submit_in(host: &Host, dir: &Path, text: &str) {
    todo!()
}

/// Submits the task under way and waits for the owner's drain so any land finishes before the caller reads state or drops the host.
fn submit(host: &Host) {
    todo!()
}

/// The task and workspace a step gives, past any reading, which it returns.
fn task(host: &Host) -> (TaskId, PathBuf, String) {
    todo!()
}

#[test]
fn settled_does_not_fire_while_a_commit_is_unread() {
    todo!()
}

/// Finishes each change that runs, writing `text` as the page.
fn drain(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) {
    todo!()
}

/// The ids of the open rows.
fn open_rows(host: &TestHost) -> Vec<RowId> {
    todo!()
}

// The open rows are what a person reads of a job's faults, so they must outlive the job and close once fixed.
#[test]
fn a_finding_outlives_its_job_and_a_merge_that_fixes_it_closes_it() {
    todo!()
}

// A rows file a person left unreadable must not lose the rows the job opens.
#[test]
fn a_row_the_file_cannot_take_waits_and_lands_once_the_file_reads() {
    todo!()
}

#[test]
fn a_commit_during_the_settle_checks_drops_the_event() {
    todo!()
}

#[test]
fn a_session_steps_through_every_task_in_one_worktree_until_settled() {
    todo!()
}

#[test]
fn a_scoped_run_in_the_session_writes_its_output_again() {
    todo!()
}

#[test]
fn a_host_with_background_workers_refuses_step() {
    todo!()
}

#[test]
fn a_restarted_session_job_reports_what_landed_after_the_last_step() {
    todo!()
}

/// What the job tells the holder of the serving seat's task, a result sent back with what it lacks, reaches the serving session at its next step, once.
#[test]
fn a_serving_sessions_result_sent_back_is_told_at_its_next_step() {
    todo!()
}

/// A decide and an undo settle the job twice with no step between, and the next
/// step still reports each event since the last one, once.
#[test]
fn a_step_reports_every_event_after_two_settled_events_since_the_last_step() {
    todo!()
}

#[test]
fn a_seat_that_holds_a_task_raises_no_stuck_though_no_session_lists_it() {
    todo!()
}

#[test]
fn a_job_keeps_the_way_it_runs_its_tasks_until_it_finishes() {
    todo!()
}

/// A root whose one check fails on what the worker wrote.
const FAILING_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\ndeliver.check fixed { program = \"grep\", args = [\"-q\", \"fixed\", \"docs/notes.md\"] }\n";

#[test]
fn a_result_whose_check_fails_lands_and_settled_lists_it() {
    todo!()
}

#[test]
fn a_check_that_fails_before_the_first_change_launches_no_supervisor() {
    todo!()
}

// An edit a worker cannot meet must still settle, with what the worker tried shown to a person.
#[test]
fn an_edit_a_worker_cannot_meet_reaches_settled_with_the_result_shown() {
    todo!()
}

// Nothing else reads the log's bytes or a settled event whose tip is gone.
#[test]
fn a_settled_event_saves_no_rows_and_a_lost_tip_shows_none() {
    todo!()
}

/// A design whose one step may break its one rule, which is only a step warning.
const STEP_WARNING: &str = "# fair\nenum power = off | `on`\nenum press = flip\nrecord lamp { power: power, lit: bool }\nmachine lamps over lamp.power on press initial off otherwise refuse\n  off on flip → `on`\n  `on` on flip → off\n  rule lit_when_on should when power = `on` then lit\n";

#[test]
fn a_step_warning_fails_the_settle_and_its_row_lands_once() {
    todo!()
}

/// A reported row on a design node reaches a later task that carries a change
/// of the node, and that task's worker closes it with its land.
#[test]
fn a_carry_lists_a_reported_row_on_a_node_it_changes_and_its_worker_closes_it() {
    todo!()
}

#[test]
fn a_result_outside_its_grant_is_sent_back_until_the_stray_file_goes() {
    todo!()
}

/// Submits the task under way and gives the hand-back it took with what the feed told by the time the engine judged it.
fn hand_again(host: &TestHost, worker: &SessionId) -> (fair_carry::HandBack, Vec<Told>) {
    todo!()
}

#[test]
fn a_worker_hears_each_verdict_with_its_hand_back_and_a_refusal_told_in_its_turn_is_not_sent_back_again()
 {
     todo!()
 }

#[test]
fn a_question_closes_when_its_asking_task_is_accepted_and_no_question_follows() {
    todo!()
}

#[test]
fn a_result_that_edits_the_design_is_sent_back_and_lands_once_undone() {
    todo!()
}

/// The text every worker writes in the first job: one number per line.
const LINES: &str = "1\n2\n3\n4\n5\n6\n7\n";

/// Squash-merges the outputs of `branch` onto the main checkout's branch,
/// as a forge does under the user's name and another email, with `merged`
/// as the files the merge wrote around other commits.
fn squash(repo: &Repo, branch: &str, merged: &[(&str, &str)]) {
    todo!()
}

/// The reader's worker and the brief it holds, once a reading began.
fn reader_brief(host: &TestHost) -> (SessionId, String) {
    todo!()
}

/// Commits what the test wrote, with no look at it yet.
fn commit(repo: &Repo, message: &str) -> String {
    todo!()
}

#[test]
fn a_commit_is_read_and_an_uncommitted_file_is_not() {
    todo!()
}

#[test]
fn a_look_that_ends_after_a_newer_one_was_handed_out_drops_and_the_newer_reads_every_commit() {
    todo!()
}

#[test]
fn origin_facts_reach_the_reader_and_a_merge_reads_as_here() {
    todo!()
}

#[test]
fn an_override_recomputes_an_edit_whether_it_is_running_or_already_landed() {
    todo!()
}

// A person's stated reading would otherwise be silently replaced by a reader's.
#[test]
#[ignore = "its cancel can reach the host before the poke's work settles"]
fn an_override_stands_through_a_later_set_aside_and_a_restart_until_its_commit_lands() {
    todo!()
}

// A person's edit amended into a landed commit has no commit to read, so it would otherwise go unseen.
#[test]
fn an_edit_amended_into_a_landed_commit_raises_a_finding_and_run_carries_it() {
    todo!()
}

#[test]
fn commit_writes_local_files_to_the_design_branch_the_host_reads_them_and_native_refuses() {
    todo!()
}

#[test]
fn a_landed_commit_names_its_cause_and_is_not_read_again() {
    todo!()
}

#[test]
fn a_reading_of_commits_that_cancel_out_names_no_kinds() {
    todo!()
}

#[test]
fn a_plan_does_not_start_while_a_commit_is_unread_and_it_builds_on_head() {
    todo!()
}

/// A reviewer's end call that closes the rows `closes` names, with their reasons.
fn reviewed_with(closes: &[(&str, &str)]) -> calls::Reviewed {
    todo!()
}

/// The supervisor's call for a review of the next range.
fn ask_next(host: &TestHost) -> ReviewReply {
    todo!()
}

/// The reviewer the supervisor's call for the next range launched.
fn launch_next(host: &TestHost) -> SessionId {
    todo!()
}

/// The `from..tip` the newest reviewer's brief says it covers.
fn newest_range(host: &TestHost, backend: &FakeBackend) -> String {
    todo!()
}

/// The `notes` folder's one node, `note`, which says `text`.
fn note(text: &str) -> String {
    todo!()
}

/// Edits the design so that a change writes `text`, and lands it, which settles the job.
fn settle_on(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) {
    todo!()
}

/// As [`settle_on`], with the job standing as `stands` once the change lands.
fn settle_as(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str, stands: &JobStands) {
    todo!()
}

#[test]
fn a_job_whose_net_diff_holds_only_rows_gets_no_reviewer() {
    todo!()
}

#[test]
fn status_counts_the_open_rows_and_show_pages_them_to_a_stated_end() {
    todo!()
}

#[test]
fn a_reviewer_reads_the_rows_on_its_range_and_a_whole_review_reads_every_row() {
    todo!()
}

#[test]
fn one_reviewer_runs_at_a_time_and_each_next_range_starts_at_the_last_tip_a_finished_review_read() {
    todo!()
}

#[test]
fn the_supervisor_reviews_a_chosen_range_or_the_whole_job_and_only_a_next_review_moves_the_next() {
    todo!()
}

#[test]
fn a_reviewer_closes_the_rows_it_names_with_a_reason_and_no_major_row() {
    todo!()
}

/// The commits on the job branch no reading has taken, oldest first, each by its object name without its line.
fn unread(host: &Host) -> Vec<String> {
    todo!()
}

#[test]
fn checkout_claim_and_refusals_cross_the_protocol_with_failure_refused_and_repository_words() {
    todo!()
}

#[test]
fn review_and_supervisor_state_survive_restart_without_manual_kept() {
    todo!()
}

#[test]
fn finished_job_reads_as_ended_across_restart_through_the_one_flag() {
    todo!()
}

/// The retry offer of an open `Decision::Stuck` raised by an ended session, or by sessions in a row that ended without a submit.
fn ended_retry_offer(host: &TestHost) -> Option<Decided> {
    todo!()
}

#[test]
fn a_worker_killed_mid_task_is_relaunched_with_kept_edits_before_any_person_acts() {
    todo!()
}

#[test]
fn a_worker_whose_session_failed_with_words_is_stuck_with_them_and_its_event_shows_the_open_decision()
 {
     todo!()
 }

#[test]
fn an_event_whose_task_is_stuck_shows_open_with_the_stuck_decisions_offers_and_closed_once_decided()
{
    todo!()
}

#[test]
fn a_workers_check_answers_queued_at_once_and_sends_the_result_on_its_feed() {
    todo!()
}

#[test]
fn a_workers_check_that_ends_within_the_wait_answers_with_its_result_and_its_feed_says_nothing_of_it()
 {
     todo!()
 }

#[test]
fn a_workers_check_that_outlasts_the_wait_answers_queued_and_its_result_reaches_its_feed() {
    todo!()
}

#[test]
fn a_fast_check_that_ends_before_turn_ends_still_lets_the_worker_end_its_turn_once() {
    todo!()
}

#[test]
fn a_worker_whose_check_results_wait_on_its_feed_at_turn_end_is_not_stalled_until_none_is_pending()
{
    todo!()
}

#[test]
fn a_worker_whose_question_is_answered_before_its_turn_ends_is_not_sent_back_or_stalled() {
    todo!()
}

#[test]
fn a_workers_declared_check_runs_with_the_machines_check_environment_and_a_bare_name_is_refused_naming_it()
 {
     todo!()
 }

#[test]
fn a_restarted_host_whose_state_file_was_set_aside_retires_the_sessions_of_the_old_file() {
    todo!()
}

#[test]
fn a_stuck_check_raises_an_event_and_stop_kills_it_for_waiting_workers() {
    todo!()
}

/// Holds the build folder the jobs of `repo`'s repository share, as a build of another job does.
fn build_folder_held(repo: &Repo) -> fair_os::FileLock {
    todo!()
}

/// A repository whose check `built` builds in the shared folder.
fn building(name: &str) -> Repo {
    todo!()
}

/// `repo` with a check `built` that runs cargo with `args` in the shared folder.
fn building_with(repo: Repo, args: &str) -> Repo {
    todo!()
}

/// The open event about a check that waits to run, once an observe pass past every bound of a check raised it; one raised while the check still set up closes again as it gets on.
fn standing_check(host: &Host) -> Event {
    todo!()
}

/// The open event about a check.
fn open_check(host: &Host) -> Option<Event> {
    todo!()
}

/// The result of the next check that ended for the session on `feed`.
fn check_ended(feed: &std::sync::mpsc::Receiver<FeedItem>) -> fair_run::CheckResult {
    todo!()
}

#[test]
fn a_check_that_waits_behind_a_build_that_stands_still_is_raised_and_can_be_stopped() {
    todo!()
}

#[test]
fn the_open_event_of_a_check_says_why_it_stands_still_now() {
    todo!()
}

#[test]
fn a_worker_that_asks_again_for_a_check_under_way_hears_its_end_once() {
    todo!()
}

#[test]
fn a_worker_whose_check_ended_with_its_host_hears_so_from_the_next() {
    todo!()
}

#[test]
fn a_call_that_waits_on_a_check_that_stands_still_says_so_once_and_the_next_waits_on() {
    todo!()
}

#[test]
fn forward_worker_and_reviewer_can_read_design_but_not_edit() {
    todo!()
}

/// Waits up to `limit` for the next raised event on `feed` matching `want`.
fn wait_for_event(
    feed: &Receiver<FeedItem>,
    limit: Duration,
    want: impl Fn(&Fact) -> bool,
) -> Event {
    todo!()
}

/// Starts a watched host, settles its initial note, edits the design's `meta/ids.tsv`
/// in the checkout, commits a new node without its ids row, and returns once
/// git has refused the ids land.
fn start_refused_ids_watch(name: &str) -> (Repo, FakeBackend, TestHost, Event) {
    todo!()
}

/// A refused land of the ids rows names the refusal, its kind and its path in
/// the job's status; once the person puts the refused file back in the
/// checkout, the watcher asks the look again and the ids rows land with no
/// further call.
#[test]
fn a_refused_ids_land_shows_in_status_and_lands_once_the_checkout_path_is_put_back() {
    todo!()
}

/// A refused ids land saved with its disk baseline stays quiet across a restart
/// while the checkout edit remains, and once the file is put back while the
/// host is down (before the first tick after restart), the watcher sees the
/// change on the first tick and lands the ids rows with no manual poke.
#[test]
fn a_refused_ids_land_lands_after_restart_when_put_back_before_first_tick() {
    todo!()
}

#[test]
fn a_silent_worker_past_bound_is_relaunched_and_accepted_when_second_submits() {
    todo!()
}

#[test]
fn a_silent_worker_past_relaunch_bound_sticks_task_for_a_person() {
    todo!()
}

#[test]
fn a_worker_waiting_on_an_ask_is_not_relaunched_until_answered() {
    todo!()
}

#[test]
fn a_reader_that_never_launched_leaves_job_unpaused() {
    todo!()
}

#[test]
fn a_worker_that_reported_uncarried_is_not_relaunched() {
    todo!()
}

#[test]
fn a_worker_launch_failure_records_each_attempts_fault_before_sticking() {
    todo!()
}

#[test]
fn a_handed_task_whose_session_disappears_raises_ended_stall_and_retires_on_relaunch() {
    todo!()
}

#[test]
fn a_task_that_loses_its_worker_on_assignment_sticks_after_relaunch_bound() {
    todo!()
}

#[test]
fn toolbox_diagnostic_is_bound_to_the_checked_workspace() {
    todo!()
}

/// `worker` asks `text`.
fn asks(host: &TestHost, worker: &SessionId, text: &str) -> EventId {
    todo!()
}

#[test]
fn a_turn_told_two_lines_ends_as_one_told_a_single_line() {
    todo!()
}

/// A worker that asked and whose session then stopped, which leaves its task stuck for a person.
fn asker_gone(repo: &Repo, backend: &FakeBackend) -> (TestHost, EventId, SessionId) {
    todo!()
}

/// The worker a person's retry gives the stuck task to, with the brief it first read.
fn retried(host: &TestHost, backend: &FakeBackend) -> (SessionId, String) {
    todo!()
}

/// Asserts that `heir`, whose first brief was `brief`, was shown the open `question`, is pushed on as it stops, and hears the answer.
fn hears_the_question_it_took_over(
    host: &TestHost,
    question: EventId,
    heir: &SessionId,
    brief: &str,
) {
    todo!()
}

#[test]
fn a_worker_a_person_retried_onto_the_task_hears_the_answer_to_its_open_question() {
    todo!()
}

#[test]
fn a_worker_a_person_relaunched_onto_the_task_hears_the_answer_to_its_open_question() {
    todo!()
}

#[test]
fn a_worker_that_took_over_a_task_with_an_open_question_stalls_as_any_other() {
    todo!()
}

#[test]
fn an_answer_given_while_no_worker_holds_the_task_is_in_the_next_workers_first_brief() {
    todo!()
}

#[test]
fn a_question_closes_once_the_worker_that_took_over_its_task_hands_it_back() {
    todo!()
}

#[test]
fn a_question_closes_with_its_dropped_change_and_no_longer_holds_the_supervisors_turn() {
    todo!()
}

/// A host whose newest settled range `launch_next` gave a reviewer that listed its tools and read its brief.
fn one_reviewer(repo: &Repo, backend: &FakeBackend) -> (TestHost, SessionId) {
    todo!()
}

/// The reviewer that runs.
fn reviewing(host: &TestHost) -> Option<SessionId> {
    todo!()
}

/// The stalls raised about `worker`, oldest first.
fn stalls_of(host: &TestHost, worker: &SessionId) -> Vec<Stall> {
    todo!()
}

#[test]
fn a_reviewer_that_stops_without_its_review_is_sent_back_once_then_its_review_ends() {
    todo!()
}

#[test]
fn an_idle_reviewer_has_as_many_passes_as_a_worker_and_then_its_review_ends() {
    todo!()
}

#[test]
fn a_blocked_reviewer_ends_its_review_and_an_event_says_why() {
    todo!()
}

#[test]
fn a_paused_reviewer_is_left_alone_and_is_told_what_it_owes_after_the_resume() {
    todo!()
}

#[test]
fn a_worker_whose_wake_fails_on_a_resume_leaves_its_edits_to_the_next() {
    todo!()
}

#[test]
fn a_new_file_a_worker_staged_past_an_ignore_rule_outlives_its_failed_wake() {
    todo!()
}

#[test]
fn a_blocked_worker_whose_task_is_handed_back_raises_one_stall_that_stays_open() {
    todo!()
}

#[test]
fn a_supervisor_that_cannot_launch_waits_on_a_persons_relaunch() {
    todo!()
}

#[test]
fn work_waits_for_the_save_of_the_move_that_asked_it() {
    todo!()
}

#[test]
fn work_that_panics_ends_the_host_and_a_start_goes_on() {
    todo!()
}

#[test]
fn a_launch_the_crew_does_not_list_works_no_task_of_the_serving_session() {
    todo!()
}

/// A host that holds each slow read of `held` for the test, once its one reader read its brief.
fn reader_held(
    repo: &Repo,
    backend: &FakeBackend,
    held: &[SlowKind],
) -> (TestHost, SlowWork, SessionId) {
    todo!()
}

/// The session of `reader` lists its tools, so its turns are answered.
fn listens(host: &TestHost, reader: &SessionId) {
    todo!()
}

/// The check of a reading, as slow work a test holds.
const CHECKS_READING: SlowKind = SlowKind::Read(fair_base::ReadKind::READING);

/// Sets the state `observe` reports for `worker` and runs `n` observe passes, each with no reading handed in by the test host.
fn passes(
    host: &TestHost,
    backend: &FakeBackend,
    worker: &SessionId,
    state: SessionState,
    n: usize,
) {
    todo!()
}

/// Hands in a reading that gives no kinds, which its check refuses, and gives its number.
fn hand_no_kinds(host: &TestHost, reader: &SessionId) -> String {
    todo!()
}

/// The line that refuses reading `of` for giving no kinds.
fn no_kinds_refused(of: u32) -> String {
    todo!()
}

/// The line the end of the turn of `worker` answers with.
fn turn_end(host: &TestHost, worker: &SessionId) -> Option<String> {
    todo!()
}

#[test]
fn a_reader_hears_each_refusal_by_number_and_is_left_alone_while_one_is_judged() {
    todo!()
}

#[test]
fn a_reader_opened_after_a_refusal_no_reader_heard_is_not_told_it() {
    todo!()
}

/// Hands in a reading whose check then fails, as git's objects are gone while it runs.
fn hand_to_a_failing_check(repo: &Repo, host: &TestHost, slow: &SlowWork, reader: &SessionId) {
    todo!()
}

#[test]
fn a_reader_whose_check_failed_is_let_go_and_the_check_asked_again() {
    todo!()
}

#[test]
fn a_lifted_limit_asks_a_failed_check_again_and_tells_its_reader_nothing() {
    todo!()
}

/// Ends the usage limit `worker` waits on, which the next pass finds lifted.
fn lift_a_limit(host: &TestHost, backend: &FakeBackend, worker: &SessionId) {
    todo!()
}

#[test]
fn a_lifted_limit_repeats_a_readers_refusal() {
    todo!()
}

#[test]
fn a_line_that_says_nothing_was_returned_goes_as_the_reading_arrives() {
    todo!()
}

#[test]
fn a_reading_refused_in_the_call_is_repeated_unless_an_earlier_one_is_being_judged() {
    todo!()
}

#[test]
fn a_reviewer_whose_end_was_refused_in_the_call_hears_why() {
    todo!()
}

#[test]
fn a_worker_woken_or_let_off_a_limit_hears_the_newest_refusal_of_its_result() {
    todo!()
}

#[test]
fn a_persons_wake_of_a_worker_being_judged_tells_it_nothing() {
    todo!()
}

#[test]
fn a_finding_is_refused_by_its_number_after_a_second_was_reported() {
    todo!()
}

#[test]
fn a_serving_sessions_refused_reading_is_told_by_its_number_at_its_next_step() {
    todo!()
}

#[test]
fn a_call_refused_while_a_result_is_judged_leaves_that_result_to_its_verdict() {
    todo!()
}

#[test]
fn a_reading_whose_arguments_do_not_read_is_what_the_end_of_the_turn_says() {
    todo!()
}

/// Returns once `slow` holds `count` pieces.
fn holds_pieces(slow: &SlowWork, count: usize) {
    todo!()
}

#[test]
fn a_call_refused_after_a_parallel_one_was_taken_leaves_that_one_to_its_verdict() {
    todo!()
}
