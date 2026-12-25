//! The plugin at its three entries, its server, its hooks and its feed, on a
//! scripted host, a scripted runtime and empty repositories on disk.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use fair_agent::{FakeSession, HookAnswer, PluginHook, SessionId, SessionName};
use fair_base::{Fails, Failure, JobHash, SaidFailure};
use fair_checkout::Claim;
use fair_form::{Format as _, Json, Whole};
use fair_os::{Disk, LinesOf, Scratch, WakingLines, WholeFile as _};
use fair_protocol::calls::{self, Connection, HostCall as _};
use fair_protocol::events::{Event, Fact, FeedItem, Question, Told};
use fair_protocol::prelude::{Said, TileKey};
use fair_protocol::{
    Caller, EventId, FakeService, HostLock, HostMode, Hostless, HostlessTurn, Hosts, JobSession,
    JobStanding, OnDisk, Returns, Role, Service, SessionKind, StartedHost, UserDir,
};
use serde::Deserialize;

use crate::feed::Pace;
use crate::feed::{self, HostReached};
use crate::restart::Swap;
use crate::server::Carry;
use crate::words::{HookLine, Unserved, rendered};
use crate::{Error, FeedMarks, Plugin};

/// Words a test's party says.
#[derive(Debug)]
struct SaidWords(&'static str);

fair_base::error!(SaidWords: fair_base::Uncited {
    SaidWords(text) => [text(*text)],
});

impl Fails for SaidWords {
    fn failure(&self) -> Failure {
        todo!()
    }
}

/// How the test's runtime arms a person's feed.
const ARMS: SaidWords = SaidWords("The test runtime arms it.");

/// A directory in the temporary folder, canonicalized to match resolved checkout paths on macOS, removed on drop.
struct TempDir {
    _scratch: Scratch,
    path: PathBuf,
}

impl TempDir {
    fn new() -> TempDir {
        todo!()
    }

    /// A new empty repository, which git and the claims see as a job's checkout.
    fn repo() -> TempDir {
        todo!()
    }

    fn path(&self) -> &Path {
        todo!()
    }
}

/// A host side that serves one scripted host per checkout, starts each as the host does, and records each start.
#[derive(Default)]
struct Side {
    hosts: Mutex<BTreeMap<PathBuf, Arc<FakeService>>>,
    starts: Mutex<Vec<(Option<HostMode>, bool)>>,
    /// How many ends of a session that served hosts it heard.
    ended: AtomicUsize,
    /// Whether a start of a host fails.
    refuses: AtomicBool,
}

impl Side {
    /// The scripted host of the checkout `root`.
    fn host(&self, root: &Path) -> Arc<FakeService> {
        todo!()
    }

    fn starts(&self) -> Vec<(Option<HostMode>, bool)> {
        todo!()
    }
}

impl Hosts for Side {
    fn start(
        &self,
        lock: HostLock,
        mode: Option<HostMode>,
        paused: bool,
    ) -> Result<StartedHost, fair_protocol::Error> {
        todo!()
    }

    /// Every folder but the top is a project below it, which the refusal names.
    fn check_below(
        &self,
        root: &Path,
        dir: &Path,
        _: &calls::Check,
    ) -> Result<Option<fair_protocol::views::CheckReply>, fair_protocol::Error> {
        todo!()
    }
}

impl Hostless for Side {
    fn turn_ended(&self, _: &Path, _: &SessionId) -> Result<HostlessTurn, fair_protocol::Error> {
        todo!()
    }

    fn session_ended(&self, _: &[fair_base::Resolved]) -> Result<(), fair_protocol::Error> {
        todo!()
    }
}

/// A machine: the user's directory and the host side the plugin starts hosts through.
struct Machine {
    home: TempDir,
    side: Arc<Side>,
}

impl Machine {
    fn new() -> Machine {
        todo!()
    }

    fn home(&self) -> UserDir {
        todo!()
    }

    /// The plugin in the session `session`, launched under `name` when one is given.
    fn plugin(&self, session: &str, name: Option<&str>) -> Plugin {
        todo!()
    }

    /// The plugin in the session `session`, launched under `name` when one is given, whose end is a `/clear` when `replaced`.
    fn plugin_of(&self, session: &str, name: Option<&str>, replaced: bool) -> Plugin {
        todo!()
    }

    /// The plugin backed by the fake runtime `runtime`.
    fn plugin_with(&self, runtime: FakeSession) -> Plugin {
        todo!()
    }

    /// Records that the job `claim` holds launched the session `name` as `kind`, by its id when the job knows it, and links the job for the plugin to find.
    fn launched(&self, claim: &Claim, name: &str, id: Option<&str>, kind: SessionKind) {
        todo!()
    }
}

/// The claim on `root`, which only one holder takes at a time.
fn claim(root: &Path) -> Arc<Claim> {
    todo!()
}

/// A host the test serves on `root`'s socket, as another session would, with the claim it serves on.
fn serve(root: &Path, fake: &Arc<FakeService>) -> (fair_protocol::HostSocket, Arc<Claim>) {
    todo!()
}

/// The server's output, which a [`Script`] waits on.
#[derive(Clone, Default)]
struct Output(Arc<(Mutex<Vec<u8>>, Condvar)>);

/// A message the server wrote or a client sent, read as the parts a test checks.
#[derive(Debug, Deserialize)]
struct Message {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    result: Option<Answer>,
    #[serde(default)]
    error: Option<Refusal>,
}

/// A reply's result.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[serde(default)]
    content: Vec<Content>,
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    tools: Vec<Listed>,
    #[serde(default)]
    protocol_version: Option<String>,
    #[serde(default)]
    instructions: Option<String>,
}

/// A part of a tool's result.
#[derive(Debug, PartialEq, Deserialize)]
struct Content {
    text: String,
}

/// A tool as a listing names it.
#[derive(Debug, PartialEq, Deserialize)]
struct Listed {
    name: String,
    description: String,
    #[serde(default, rename = "inputSchema")]
    input_schema: Option<ToolSchema>,
}

/// The parts of a tool's rendered JSON schema a test checks.
#[derive(Debug, Default, PartialEq, Deserialize)]
struct ToolSchema {
    #[serde(default)]
    required: Vec<String>,
    #[serde(default)]
    properties: BTreeMap<String, PropertySchema>,
}

/// One field of a rendered JSON schema.
#[derive(Debug, Default, PartialEq, Deserialize)]
struct PropertySchema {
    #[serde(default)]
    description: Option<String>,
    #[serde(default, rename = "const")]
    const_value: Option<String>,
    #[serde(default, rename = "anyOf")]
    any_of: Vec<PropertySchema>,
}

/// A reply's error.
#[derive(Debug, Deserialize)]
struct Refusal {
    code: i64,
}

/// The messages of `text`, each whole line read as one; a line that is no message is none.
fn messages_of(text: &[u8]) -> Vec<Option<Message>> {
    todo!()
}

impl Output {
    /// How many replies to a request `text` holds.
    fn answered(text: &[u8]) -> usize {
        todo!()
    }

    /// Waits until `pred` holds on the written output, failing loudly if it does not arrive within 15 seconds.
    fn wait_until(&self, what: &str, pred: impl Fn(&[u8]) -> bool) {
        todo!()
    }

    /// Waits until it holds a reply to each of `requests`.
    fn wait_for(&self, requests: usize) {
        todo!()
    }

    fn messages(&self) -> Vec<Message> {
        todo!()
    }
}

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        todo!()
    }

    fn flush(&mut self) -> io::Result<()> {
        todo!()
    }
}

/// Input whose reads return each chunk in turn, as a client that waits for each reply before it goes on. `None` is a read that times out, an idle moment.
struct Script {
    chunks: Vec<Option<String>>,
    sent: String,
    output: Output,
}

impl Script {
    /// Waits for the reply to each request sent.
    fn wait(&self) {
        todo!()
    }

    /// Gives the next chunk.
    fn give(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        todo!()
    }
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        todo!()
    }
}

/// A request a test sends, as the wire text the server reads.
struct Request(String);

/// The request a client writes as `text`.
fn request(text: &str) -> Request {
    todo!()
}

fn line(request: &Request) -> String {
    todo!()
}

/// A call of the tool `name`, its arguments written as the JSON object `arguments`.
fn call(id: u64, name: &str, arguments: &str) -> Request {
    todo!()
}

fn list(id: u64) -> Request {
    todo!()
}

/// Serves `chunks` to `plugin` working in `cwd`, after what `carry` carried, and gives every message it wrote.
fn serve_script(
    plugin: Plugin,
    cwd: &Path,
    carry: Option<Carry>,
    chunks: Vec<Option<String>>,
) -> Vec<Message> {
    todo!()
}

/// Serves `requests` to `plugin` working in `cwd`, one after another's reply.
fn run(plugin: Plugin, cwd: &Path, requests: &[Request]) -> Vec<Message> {
    todo!()
}

fn result(reply: &Message) -> &Answer {
    todo!()
}

fn text(reply: &Message) -> &str {
    todo!()
}

fn failed(reply: &Message) -> bool {
    todo!()
}

fn names(reply: &Message) -> Vec<&str> {
    todo!()
}

/// What the plugin tells a worker it answers itself.
fn unserved(unserved: Unserved) -> String {
    todo!()
}

/// A new build that is always ready, whose exec fails and is recorded.
#[derive(Clone, Default)]
struct FakeSwap(Arc<Mutex<Vec<Carry>>>);

impl FakeSwap {
    fn execs(&self) -> Vec<Carry> {
        todo!()
    }
}

impl Swap for FakeSwap {
    fn ready(&mut self, args: &[String]) -> bool {
        todo!()
    }

    fn exec(&mut self, args: &[String]) -> Error {
        todo!()
    }
}

/// A pace that ends the feed at its first wait.
struct Once;

impl Pace for Once {
    fn wait(&self) -> bool {
        todo!()
    }
}

#[test]
fn the_handshake_falls_back_from_discover_to_initialize() {
    todo!()
}

#[test]
fn a_persons_session_starts_the_host_before_any_other_tool_works() {
    todo!()
}

#[test]
fn a_job_whose_host_does_not_start_is_not_linked() {
    todo!()
}

#[test]
fn an_argument_that_does_not_read_as_its_type_is_refused() {
    todo!()
}

#[test]
fn a_server_restarts_only_between_whole_requests_carrying_its_session() {
    todo!()
}

#[test]
fn a_server_that_serves_a_busy_host_waits_for_it_to_rest() {
    todo!()
}

/// Input that sends `start`, then a review the host holds, then `status`, and lets the review go once `status` is answered.
struct SlowReview {
    step: usize,
    output: Output,
    release: Sender<()>,
}

impl Read for SlowReview {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        todo!()
    }
}

#[test]
fn a_slow_call_holds_no_other_call() {
    todo!()
}

#[test]
fn a_held_tool_call_with_a_progress_token_emits_progress_notifications() {
    todo!()
}

#[test]
fn a_restarted_server_takes_back_its_host_in_its_mode_and_says_its_tools_changed() {
    todo!()
}

#[cfg(target_os = "linux")]
#[test]
fn a_restart_carries_each_host_whatever_bytes_its_checkouts_path_holds() {
    todo!()
}

/// A script whose client's other session ends the host it serves before the last chunk.
struct EndsHost<H> {
    script: Script,
    host: Option<H>,
}

impl<H> Read for EndsHost<H> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        todo!()
    }
}

#[test]
fn a_joined_job_that_ended_elsewhere_is_counted_no_more() {
    todo!()
}

#[test]
fn a_session_that_works_here_steps_and_submits_the_seats_task() {
    todo!()
}

#[test]
fn finish_ends_the_job_and_stops_serving_the_host() {
    todo!()
}

#[test]
fn finish_ends_a_parked_job_through_a_paused_host_in_its_saved_mode() {
    todo!()
}

#[test]
fn a_second_persons_session_joins_the_running_host() {
    todo!()
}

#[test]
fn one_persons_session_reaches_the_hosts_of_two_jobs() {
    todo!()
}

#[test]
fn a_worker_gets_the_worker_tools_and_reaches_the_host_by_its_launch_name() {
    todo!()
}

#[test]
fn a_worker_that_lists_its_tools_before_its_host_holds_it_gets_the_worker_tools() {
    todo!()
}

#[test]
fn a_worker_the_host_forgets_loses_the_worker_tools() {
    todo!()
}

#[test]
fn a_worker_with_no_host_is_told_why_in_the_protocols_words() {
    todo!()
}

#[test]
fn a_worker_told_it_is_unrecorded_hears_its_tools_changed_once_its_host_holds_it() {
    todo!()
}

#[test]
fn a_launched_sessions_hooks_answer_as_its_kind_hands_back() {
    todo!()
}

#[test]
fn the_job_supervisors_hooks_give_start_and_resume_instructions_and_hold_open_turn_ends() {
    todo!()
}

#[test]
fn supervisor_start_prompt_names_its_tools_and_boundaries() {
    todo!()
}

fn old_settle(seq: u64) -> Said {
    todo!()
}

#[test]
fn a_persons_feed_prints_each_event_once_and_names_its_job() {
    todo!()
}

#[test]
fn a_worker_hears_its_feed_by_its_launch_name_before_its_job_records_its_id() {
    todo!()
}

#[test]
fn the_job_supervisors_feed_hears_the_events_that_reach_it_alone() {
    todo!()
}

#[test]
fn a_feed_with_no_after_mark_reads_from_the_start_without_spurious_dropped() {
    todo!()
}

/// A runtime may refuse a whole tool list when one tool's input schema is not a plain object at its top.
#[test]
fn every_tool_of_every_role_takes_an_object() {
    todo!()
}

#[test]
fn finding_reads_repository_targets_and_refuses_ambiguous_commands() {
    todo!()
}

#[test]
fn check_and_shape_schemas_leave_scope_optional_and_name_no_dot_for_the_whole_design() {
    todo!()
}

#[test]
fn design_settle_calls_route_through_mcp_for_row_key_and_fresh() {
    todo!()
}

#[test]
fn carry_round_trips_through_display_and_from_str_and_rejects_bad_text() {
    todo!()
}

#[test]
fn every_worker_role_renders_non_empty_start_and_resume_prompts() {
    todo!()
}

#[test]
fn reviewer_unreturned_names_no_tool_its_list_lacks() {
    todo!()
}

#[test]
fn reader_start_and_unreturned_call_brief_and_name_no_ask() {
    todo!()
}

#[test]
fn a_persons_seated_session_gets_persons_tools_when_host_is_unheard() {
    todo!()
}

#[test]
fn reviewer_brief_renders_its_open_rows_by_key() {
    todo!()
}

#[test]
fn review_brief_includes_cross_crate_adversarial_checklist() {
    todo!()
}

#[test]
fn run_and_review_refusals_reach_caller_without_serde_wrapper_while_bad_json_stays_unparsed() {
    todo!()
}

struct UnitProgressReview {
    step: u8,
    output: Output,
    release: Sender<()>,
}

impl Read for UnitProgressReview {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        todo!()
    }
}

#[test]
fn mcp_unit_live_exec_rollback_keeps_hosts() {
    todo!()
}

#[test]
fn mcp_unit_busy_check_cached_once() {
    todo!()
}

#[test]
fn mcp_unit_build_watch_symlink_and_probe() {
    todo!()
}

#[test]
fn mcp_unit_tools_settled_and_progress_timeout() {
    todo!()
}

#[test]
fn worker_feed_points_to_pending_for_diagnostic_references() {
    todo!()
}

#[test]
fn worker_feed_check_ended_renders_concise_summary_instead_of_noisy_passing_output() {
    todo!()
}

#[test]
fn toolbox_is_the_only_wire_path_for_ties() {
    todo!()
}

#[test]
fn sent_back_feed_summarizes_large_refusal_lists_under_monitor_cap_and_points_to_brief() {
    todo!()
}

#[test]
fn feed_refusals_preserve_trailing_guidance_and_omit_brief_pointer_when_unavailable() {
    todo!()
}

fn open_task_slot(
    root: &Path,
    slot: &str,
    tier: fair_base::Tier,
) -> fair_protocol::views::OpenSlot {
    todo!()
}

#[test]
fn external_orchestrator_lists_slot_and_worker_tools_and_routes_by_worker_id() {
    todo!()
}

#[test]
fn env_session_side_worker_hides_orchestrator_tools_and_locks_identity() {
    todo!()
}

#[test]
fn external_check_without_worker_targets_job_even_with_warm_idle_seats() {
    todo!()
}

/// The host reads the design at the checkout's top, so a check from a project below it goes to that project unless the call names the job.
#[test]
fn a_check_from_a_project_below_the_top_reads_that_project() {
    todo!()
}

/// A serving session's check with a task under way is of the task's workspace, wherever the session stands.
#[test]
fn a_serving_sessions_check_with_a_task_under_way_goes_to_its_host() {
    todo!()
}

#[test]
fn env_session_side_reader_and_reviewer_and_dismissed_worker_never_escalate() {
    todo!()
}

#[test]
fn joining_background_host_with_external_mode_warns_about_mode_mismatch() {
    todo!()
}

#[test]
fn joining_external_host_lists_supervisor_tools_only_without_orchestrator_tools() {
    todo!()
}

#[test]
fn joining_external_host_with_explicit_external_mode_warns_about_mode_mismatch() {
    todo!()
}

#[test]
fn start_without_mode_delegates_to_configured_orchestrator_and_joins_as_supervisor() {
    todo!()
}

#[test]
fn start_with_explicit_external_mode_bypasses_configured_orchestrator() {
    todo!()
}

#[test]
fn failing_or_unanswered_orchestrator_returns_error_and_leaves_job_unlinked() {
    todo!()
}
