//! The code target's layers driven through the fake backend: the test writes
//! each worker's files into its workspace and submits them, as a worker would.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

#[path = "code_layers/accepted.rs"]
mod accepted;
mod common;

use common::{
    Began as _, FakeBackend, Given, Plain as _, Shows as _, Spelled, Taken, TestHost, check_call,
};
use fair_os::Disk;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_agent::{SessionId, SessionState};
use fair_base::{EditKind, Plainly, ReportKind};
use fair_carry::{
    ChangeId, Decided, Decision, DecisionKind, JobStands, ReportOutcome, ReportedFinding, Said,
    TaskId, TaskState, Tell,
};
use fair_host::Host;
use fair_project::Report;
use fair_protocol::calls::{self, Decides};
use fair_protocol::events::{Fact, FeedItem, Ruling, Told};
use fair_protocol::statements::{ReviewOf, ReviewRange};
use fair_protocol::views::{Details, EventWaits};
use fair_protocol::{Caller, EventId, Hostless as _, HostlessTurn, Service};

/// The project's root file, which declares its crate on the top folder, at `ROOT_PATH`.
const ROOT: &str = "# fair 1.0\nvia deliver.code { path = \"..\" }\n";

const ROOT_PATH: &str = "design/project.fair";

/// The tool's settings file.
const SETTINGS: &str = "design/meta/settings.toml";

const DESIGN: &str = "# fair\nenum item_state = open | done\nconst max_items: int = 100\nrecord item { id: int, state: item_state }\nvar `count`: (int where 0 ≤ self ∧ self < max_items)\nrule r_bounded must then `count` ≤ max_items\n";

const MANIFEST: &str = "[package]\nname = \"items\"\nversion = \"0.1.0\"\n\n[workspace]\n";

const TIES_PATH: &str = "design/meta/ties.tsv";

const TREE: &str = "//! The item list.\n\n/// Where an item is.\npub enum ItemState {\n    Open,\n    Done,\n}\n\n/// One item of the list.\npub struct Item {\n    pub id: i64,\n    pub state: ItemState,\n}\n\n/// The most items a list holds.\npub const MAX_ITEMS: i64 = 100;\n\n/// Whether one more item fits.\npub fn fits(count: i64) -> bool {\n    todo!()\n}\n";

const CODE: &str = "//! The item list.\n\n/// Where an item is.\npub enum ItemState {\n    Open,\n    Done,\n}\n\n/// One item of the list.\npub struct Item {\n    pub id: i64,\n    pub state: ItemState,\n}\n\n/// The most items a list holds.\npub const MAX_ITEMS: i64 = 100;\n\n/// Whether one more item fits.\npub fn fits(count: i64) -> bool {\n    count < MAX_ITEMS\n}\n";

/// The row a bodies worker states with `CODE`: the item that carries out the rule.
const CODE_ROWS: &str = "r_bounded\tsrc/lib.rs\tfits\tcarries\n";

/// The item of `TREE` and `CODE` that carries each node of `DESIGN` a module carries; a node of another design is carried by an item of its own name.
const ITEMS: &[(&str, &str)] = &[
    ("item_state", "ItemState"),
    ("max_items", "MAX_ITEMS"),
    ("item", "Item"),
    ("count", "fits"),
    ("r_bounded", "fits"),
    ("min_items", "MIN_ITEMS"),
];

/// The item `text` declares for `node`, a node's name as a brief shows it: the one `ITEMS` names, or an item of its last name in the case Rust writes a function, a type or a constant in.
fn item_of(text: &str, node: &str) -> Option<String> {
    todo!()
}

/// The nodes a brief's list line says its file carries, by name, each the first quoted name of its entry.
fn carried_on(line: &str) -> Vec<&str> {
    todo!()
}

struct Repo(PathBuf);

impl Repo {
    /// A repository whose first commit holds the project root and `files`.
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        todo!()
    }

    fn init(name: &str, root: &str, files: &[(&str, &str)]) -> Self {
        todo!()
    }

    fn git(&self, args: &[&str]) -> String {
        todo!()
    }

    /// Writes `text` at `path`, as a person who runs `design fmt` does. A ties
    /// table's rows may name their nodes and crates, and are written by id, and
    /// a path under a crate's folder of layers, `layers/NAME/`, names a crate as [`at`] reads it.
    fn write(&self, path: &str, text: &str) {
        todo!()
    }

    /// The text at `path`, as [`at`] reads it.
    fn read(&self, path: &str) -> String {
        todo!()
    }

    /// `path` as [`at`] reads it in this repository.
    fn at(&self, path: &str) -> String {
        todo!()
    }

    /// The id of the design node `name`.
    fn id(&self, name: &str) -> String {
        todo!()
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        todo!()
    }

    /// A host the session `session` serves, as its MCP server claims it.
    fn start_as(&self, backend: &FakeBackend, session: &str) -> TestHost {
        todo!()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        todo!()
    }
}

/// Writes `text` at `path` under `dir`, a path under a crate's folder of layers, `layers/NAME/`, read as [`at`] reads it.
fn write(dir: &Path, path: &str, text: &str) {
    todo!()
}

/// The key of the crate whose `via` line sits in the design folder `folder` of `dir`, `app` naming the top one.
fn crate_key(dir: &Path, folder: &str) -> Option<String> {
    todo!()
}

/// `path`, where it lies in a crate's folder of layers, `layers/NAME/`, with NAME replaced by the crate's key as [`crate_key`] reads it in `dir`.
fn at(dir: &Path, path: &str) -> String {
    todo!()
}

/// Ties rows with each node name in the first cell put as its id in `dir`,
/// a target cell's crate, `NAME:PATH`, put as its key, and a row with no
/// role given the one a stated row would get.
fn by_id(dir: &Path, rows: &str) -> String {
    todo!()
}

/// The layer of the task `id`'s seat works, from its tile key.
fn layer_of(host: &Host, id: &SessionId) -> Option<String> {
    todo!()
}

/// The workers that hold a task of `layer`, oldest first, and their workspaces.
fn workers(
    host: &Host,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Vec<(SessionId, PathBuf)> {
    todo!()
}

/// The first worker that holds a task of `layer`, and its workspace.
fn worker(
    host: &Host,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Option<(SessionId, PathBuf)> {
    todo!()
}

/// Whether a skeleton's or bodies' brief gives its worker the crate root `src/lib.rs` to write, as a copy or as code, and not only names it among the crate's files.
fn writes_lib(brief: &str) -> bool {
    todo!()
}

/// Answers every worker that holds a task of `layer` but `except` as briefed, so the manifest's task, which runs beside the crate root's in a crate carried from nothing, settles.
fn answer_others(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
    except: &SessionId,
) {
    todo!()
}

/// The first worker that holds a task of `layer` that writes the crate root `src/lib.rs`, and its workspace: in a crate carried from nothing, the manifest's own task runs beside it.
fn lib_worker(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
) -> Option<(SessionId, PathBuf)> {
    todo!()
}

/// Submits any active `comments` workers via [`answer`] until none remain active.
fn finish_comments(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    todo!()
}

/// The code layers of a change's tasks, as `show` gives their stages, sorted.
fn task_layers(host: &TestHost, change: impl Spelled) -> Vec<String> {
    todo!()
}

/// The cell between the first two backticks of `line`, a brief's list line that starts with a dash and a backtick.
fn first_quoted(line: &str) -> Option<&str> {
    todo!()
}

/// The text a test's worker writes at `file`, a path under its crate's folder, in `layer`, whose brief says it carries `nodes`, from `copy`, its copy in the skeleton's tree where there is one: the manifest; in the skeleton, the tree of the item list or a module's doc, with a stubbed item of each node's name it lacks; in the bodies, the copy with its stubs written, or the code of the item list from its tree.
fn standard(layer: &str, file: &str, nodes: &[&str], copy: Option<String>) -> String {
    todo!()
}

/// What a test's worker hands back for `layer`, given its brief: for the map, a row placing each node it lists in `src/lib.rs`, or where `place` names; for the skeleton and the bodies, each file its brief lists that the workspace `dir` lacks, at its standard text, or the text `text` gives for its path. Gives the rows and the paths written.
fn answer(
    layer: &str,
    brief: &str,
    dir: &Path,
    text: &dyn Fn(&str) -> Option<String>,
) -> (String, Vec<String>) {
    todo!()
}

/// What a bodies worker whose brief lists nodes the change changed writes beside [`answer`], in the workspace `dir`: for each such node of a file, a new first statement in the function a `carries` row ties it to there, or a new term in the constant; where no row ties it to an item there, the row of the item [`item_of`] finds for it, or of a new function of its name that returns a new number. Gives the rows and the paths written.
fn show_changed(brief: &str, dir: &Path) -> (String, Vec<String>) {
    todo!()
}

/// Has every worker with a task write what [`answer`] gives and submit, until none has one, and gives the worker that last wrote each path. Every result is taken.
fn carry(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> BTreeMap<String, SessionId> {
    todo!()
}

/// As [`carry`], with `text` giving what a worker writes at a path in place of its standard text, and the map's file for a node.
fn carry_with(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    text: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<String, SessionId> {
    todo!()
}

/// As [`carry_with`], stopping before it answers a task once `until` holds of the host.
fn carry_until(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    text: &dyn Fn(&str) -> Option<String>,
    until: &dyn Fn(&TestHost) -> bool,
) -> BTreeMap<String, SessionId> {
    todo!()
}

/// A project whose design the code layers carried at its job's start, with the host started, and the worker that wrote `src/lib.rs`.
fn carried(name: &str, backend: &FakeBackend) -> (Repo, TestHost, SessionId) {
    todo!()
}

/// As [`carried`], in `repo`, whose design the test wrote.
fn carried_in(repo: Repo, backend: &FakeBackend) -> (Repo, TestHost, SessionId) {
    todo!()
}

/// The root with one more line.
fn root_with(line: &str) -> String {
    todo!()
}

/// The events raised after `from` that hold a change or ask.
fn held_or_asked(host: &TestHost, from: Option<EventId>) -> Vec<String> {
    todo!()
}

/// The record's line for an output.
fn output_line(repo: &Repo, path: &str) -> String {
    todo!()
}

/// The record's line for `path`, up to the blob it names, as it would name HEAD's.
fn head_line(repo: &Repo, path: &str) -> String {
    todo!()
}

/// The record's line for `path`, up to the blob it names.
fn recorded(repo: &Repo, path: &str) -> String {
    todo!()
}

/// Commits `files` as the user's own edit on the job branch.
fn commit_edit(repo: &Repo, files: &[(&str, &str)]) {
    todo!()
}

/// Looks for what was committed and gives its reader `reading`.
fn read_as(host: &TestHost, given: Given) {
    todo!()
}

#[test]
fn a_design_edit_carries_the_code_layers_in_order_and_lands_one_commit() {
    todo!()
}

#[test]
fn a_layers_model_setting_reaches_that_layers_workers_alone() {
    todo!()
}

#[test]
fn a_reader_runs_its_model_setting_and_else_the_light_tier() {
    todo!()
}

/// A run that names a model runs its change on it, and the next change, on another model, runs on a new seat while the run's session stays idle, since an idle background seat takes no room.
#[test]
fn a_run_that_names_a_model_runs_its_change_on_it_and_the_next_change_goes_back() {
    todo!()
}

#[test]
fn a_stuck_task_holds_its_change_until_the_user_resolves_it() {
    todo!()
}

#[test]
fn existing_code_is_adopted_before_a_design_edit_reaches_it() {
    todo!()
}

#[test]
fn adopted_code_stays_carried_through_the_pass_that_ties_it() {
    todo!()
}

#[test]
fn a_new_code_file_in_a_carried_root_is_imported_and_nothing_else_is_rewritten() {
    todo!()
}

#[test]
fn the_todo_example_carries_every_code_layer() {
    todo!()
}

/// A crate folder that holds a manifest and no code is no code to adopt: the host's first change carries the crate whole from its design, with its skeleton and bodies tasks waiting on the module map, and no design edit or run is needed.
#[test]
fn a_crate_with_a_manifest_and_no_code_is_carried_whole_at_the_jobs_start() {
    todo!()
}

const PARTS: &str = "# fair\nenum colour = red | blue\nconst max_a: int = 10\nvar count_a: int\nrule r_a must then count_a ≤ max_a\nconst max_b: int = 20\nvar count_b: int\nrule r_b must then count_b ≤ max_b\n\nsection many\n";

/// `count` public functions of `lines` lines each, after a module doc.
fn source(doc: &str, name: &str, count: usize, lines: usize) -> String {
    todo!()
}

/// The sections of [`two_crates_under`] that size its bodies modules, one per module.
fn bulk() -> String {
    todo!()
}

/// A repository of two crates, `a` and `b`, each of two modules of about
/// 1,600 lines that read a section of about 20,000 characters of design, so
/// no two modules share a tile, under `root` and with `extra` files, whose
/// rows place each node.
fn two_crates_under(name: &str, root: &str, extra: &[(&str, &str)]) -> Repo {
    todo!()
}

/// [`two_crates_under`] with a check that fails as a build does: a use of
/// what an edit adds fails unless the edit that adds it is beside it, and a
/// `mod` line fails without its file.
const BUILDS: &str =
    "# fair 1.0\ndeliver.check builds { program = \"sh\", args = [\"builds.sh\"] }\n";

const BUILDS_SH: &str = "if grep -q crate::z a/src/x.rs && ! grep -q 'mod z;' a/src/lib.rs; then echo 'unresolved import crate::z'; exit 1; fi\n\
                         if grep -q 'mod z;' a/src/lib.rs && [ ! -f a/src/z.rs ]; then echo 'file not found for module z'; exit 1; fi\n";

/// [`two_crates_under`] [`BUILDS`], adopted and carried once, with the host started.
fn built_crates(name: &str, backend: &FakeBackend) -> (Repo, TestHost) {
    todo!()
}

/// The tasks of `change` whose stage is `layer`, by place, each with its worker.
fn tasks_of(host: &TestHost, change: impl Spelled, layer: &str) -> Vec<(usize, Option<SessionId>)> {
    todo!()
}

/// The change a run of `ask` began, once the host read what it waited on.
fn began(host: &TestHost, ask: &str) -> ChangeId {
    todo!()
}

/// The worker on the first task of `change` whose stage is `layer`.
fn task_worker(host: &TestHost, change: impl Spelled, layer: &str) -> SessionId {
    todo!()
}

#[test]
fn a_rule_edit_in_two_crates_runs_the_bodies_of_its_module_alone() {
    todo!()
}

/// The module edit: `mod z;` in a's lib.rs, a new a/src/z.rs, and a use of
/// it in a/src/x.rs, which another tile writes. Commits it and returns the
/// edited lib.rs and x.rs.
fn commit_module(repo: &Repo) -> (String, String) {
    todo!()
}

#[test]
fn an_edit_that_spans_tiles_carries_back_and_settles_as_it_left_the_code() {
    todo!()
}

#[test]
fn two_workers_that_submit_at_once_both_have_their_results_accepted() {
    todo!()
}

#[test]
fn a_carry_workers_finding_on_another_file_wakes_its_code_task_with_the_finding() {
    todo!()
}

/// A skeleton worker's finding on the code its bodies write asks for no seam: the bodies task runs after the skeleton's, so the skeleton's result is accepted and the bodies' brief carries the row.
#[test]
fn a_skeleton_workers_finding_on_the_code_its_bodies_write_blocks_nothing_and_reaches_the_bodies_brief()
 {
     todo!()
 }

#[test]
fn a_changed_node_in_a_module_with_no_rule_edit_plans_bodies_whose_brief_names_it_and_is_accepted_with_no_review()
 {
     todo!()
 }

#[test]
fn a_changed_function_placed_in_a_module_with_no_item_for_it_plans_its_bodies_and_is_accepted_with_no_review()
 {
     todo!()
 }

#[test]
fn a_rule_added_under_an_effect_placed_in_a_module_plans_its_module_with_the_rule_changed() {
    todo!()
}

#[test]
fn an_unsatisfiable_report_on_a_node_another_tile_writes_wakes_that_tiles_task_and_reaches_only_it()
{
    todo!()
}

#[test]
fn a_hand_edit_to_carried_code_lands_its_design_edit_and_wakes_no_code() {
    todo!()
}

#[test]
fn a_node_a_carry_back_adds_has_no_row_finding_and_lands_with_its_minted_row() {
    todo!()
}

#[test]
fn a_hand_rename_fmt_cannot_follow_is_still_a_finding_of_a_workers_design_check() {
    todo!()
}

/// A carried project whose person's edit of `src/lib.rs` the worker that carries it back finds breaks a must rule: the repository, the host, the worker and the decision it asks the person.
fn uncarried(name: &str, backend: &FakeBackend) -> (Repo, TestHost, SessionId, Decision) {
    todo!()
}

#[test]
fn an_edit_a_worker_cannot_carry_waits_on_the_person_and_revert_reverses_it() {
    todo!()
}

#[test]
fn lift_applies_once_the_worker_that_could_not_carry_the_edit_holds_no_seat() {
    todo!()
}

/// A doc whose page states `max_items`, so a change to the cap reaches the page.
const LIMITS_DOC: &str = "deliver.page limits { path = \"../docs/limits.md\", polish = false, covers = { max_items } }\n";

#[test]
fn the_cascade_of_a_persons_edit_waits_on_its_blast_decision_until_continue() {
    todo!()
}

#[test]
fn a_hand_edit_to_tooled_code_carries_back_and_stands() {
    todo!()
}

#[test]
fn a_workers_trailer_line_does_not_reach_the_commit() {
    todo!()
}

/// A check that fails until src/lib.rs says it is fixed, and names that file as a
/// compiler does.
const NAMING_CHECK: &str = "grep -q fixed src/lib.rs && exit 0\necho 'error: not fixed'\necho '  --> src/lib.rs:1:1'\nexit 1\n";

/// A failing check at settle that names a file of the bodies runs that unit once with the
/// failing lines, and failing again after that run ends the change.
#[test]
fn a_failed_settle_wakes_the_unit_it_names_once() {
    todo!()
}

/// The text of the newest settled event.
fn last_settled(host: &TestHost) -> String {
    todo!()
}

/// A result whose check fails in a file the task writes goes back to its worker
/// with the failing lines, and the fixed result lands.
#[test]
fn a_result_failing_its_check_in_its_own_files_goes_back_with_the_failing_lines() {
    todo!()
}

/// A declared check that fails as the job's `cargo_check` did: its errors are in the crate root, which the bodies task writes, and the item they name is declared in `shape/src/lib.rs`, which no task writes.
const PRIVATE_SHAPE: &str = "cat <<'EOF'
error[E0603]: enum `LinkShape` is private
  --> src/lib.rs:1:11
   |
 1 | use code::LinkShape;
   |           ^^^^^^^^^ private enum
   |
note: the enum `LinkShape` is defined here
  --> shape/src/lib.rs:1:1
   |
 1 | enum LinkShape {}
   | ^^^^^^^^^^^^^^
EOF
exit 1
";

/// What one of the task's sessions did in the job's record after the supervisor's first retry.
#[derive(Clone, Copy, Debug)]
enum Did {
    /// It read its brief, asked, heard the supervisor's answer to hold for a person, and ended two turns without a submit.
    Asked,
    /// It read its brief, ran the check, ended its turn without a submit and sat idle.
    Ended,
    /// It read its brief, ran the check, ended its turn without a submit, and read as working with no progress.
    Quiet,
}

/// The session that holds `task`, if one does.
fn holder_of(host: &TestHost, task: TaskId) -> Option<SessionId> {
    todo!()
}

/// The open stuck decision, and the event that raised it.
fn open_stuck(host: &TestHost) -> Option<(Decision, fair_protocol::events::Event)> {
    todo!()
}

/// The job's supervisor, as a caller.
fn supervisor(backend: &FakeBackend) -> Caller {
    todo!()
}

/// The supervisor retries the task `decision` holds, on `model` when named.
fn supervisor_retries(
    host: &TestHost,
    backend: &FakeBackend,
    decision: &Decision,
    model: Option<&str>,
) -> Result<(), fair_protocol::Error> {
    todo!()
}

/// One observe pass, 15 seconds after the last, as the host's own timer runs them.
fn pass(host: &TestHost, now: &mut std::time::Instant) {
    todo!()
}

/// The session `worker` runs the declared check `named` and hears how it ended.
fn ran_check(host: &TestHost, worker: &SessionId) -> String {
    todo!()
}

/// The session `worker` does what `did` says the record's session did.
fn replay_session(
    host: &TestHost,
    backend: &FakeBackend,
    worker: &SessionId,
    did: Did,
    now: &mut std::time::Instant,
) {
    todo!()
}

/// A replay of a job's bodies task whose check failed on an item another file declares: once the supervisor retried it, its sessions read the brief, ran the check and ended without a submit, the supervisor retried again, and the job went quiet with the task held.
#[test]
#[expect(clippy::too_many_lines, reason = "one replay of a job's record")]
fn a_task_whose_sessions_end_without_a_submit_asks_a_person_instead_of_starting_more() {
    todo!()
}

/// A machine of one move that the model covers.
const MACHINE: &str = "# fair\nenum st = a | b\nenum ev = go\nrecord r { st: st }\nmachine m over r.st on ev initial a terminal b otherwise refuse\n  a on go → b\n";

/// The verification deliverable that covers the machine, with an adapter in an ephemeral folder.
const MODEL: &str = "deliver.verify spec { path = \"../.fair/verify\", reach = internals, covers = { m }, ephemeral = true, adapters = { \"adapter.sh\" }, accepted_tests = false }\n";

/// The machine with an updated default clause, which changes its node while keeping `a on go → b` and still rejecting `b on go → a`.
const MACHINE_NOTED: &str = "# fair\nenum st = a | b\nenum ev = go\nrecord r { st: st }\nmachine m over r.st on ev initial a terminal b otherwise stay\n  a on go → b\n";

/// An adapter that logs each run to `log` and writes a trace of the machine: its one move, or a move it forbids while `src/lib.rs` says it departs.
fn adapter(log: &Path) -> String {
    todo!()
}

/// A result whose adapter's trace departs from a machine its change touches goes back to its worker with the mismatch, the next result that conforms lands, and the settle runs the model again.
#[test]
fn a_result_departing_from_a_covered_machine_goes_back_and_the_settle_runs_the_model() {
    todo!()
}

#[test]
fn a_layer_run_plans_that_layer_and_what_follows_it() {
    todo!()
}

/// A repository whose host served the session `sup` launched workers for the item design, with its host dropped.
fn served_and_ended(name: &str, backend: &FakeBackend) -> (Repo, SessionId, SessionId) {
    todo!()
}

/// Whether the fake parked `session`, which reads as stopped.
fn parked(backend: &FakeBackend, root: &Path, session: &SessionId) -> bool {
    todo!()
}

#[test]
fn the_end_of_a_serving_session_parks_its_jobs_idle_workers_and_one_in_a_turn_at_its_turn_end() {
    todo!()
}

#[test]
fn a_worker_whose_turn_ended_with_no_host_parks_when_the_serving_session_ends_unless_a_host_started()
 {
     todo!()
 }

/// The session `name` of `kind` that the fake runs in a turn on `root`, as its job records it.
fn in_a_turn(
    backend: &FakeBackend,
    root: &fair_base::Resolved,
    name: &str,
    access: fair_agent::Access,
    kind: fair_protocol::SessionKind,
) -> fair_protocol::JobSession {
    todo!()
}

/// Records `sessions` as the sessions of the job at `root`.
fn record_sessions(root: &Path, sessions: &[fair_protocol::JobSession]) {
    todo!()
}

#[test]
fn session_ended_stops_oversight_even_in_a_turn_and_removes_check_pool() {
    todo!()
}

#[test]
fn a_job_whose_oversight_session_would_not_stop_is_tried_again_at_the_next_end() {
    todo!()
}

#[test]
fn a_job_whose_worker_would_not_park_is_tried_again_at_the_next_end() {
    todo!()
}

/// Each file under `dir` with its text.
fn held_in(dir: &Path) -> BTreeMap<PathBuf, String> {
    todo!()
}

#[test]
fn the_next_end_of_a_session_takes_no_claim_and_writes_nothing_in_a_job_already_parked() {
    todo!()
}

#[test]
fn the_end_of_a_session_passes_over_a_linked_folder_that_is_no_checkout_and_writes_nothing_in_it() {
    todo!()
}

#[test]
fn the_end_of_a_session_passes_over_a_linked_folder_inside_a_checkout_and_writes_nothing_in_it() {
    todo!()
}

#[test]
fn serving_a_folder_that_is_no_checkout_is_refused_and_writes_nothing_in_it() {
    todo!()
}

#[test]
fn adding_a_new_top_level_state_rule_plans_a_bodies_task_for_its_target_module() {
    todo!()
}

#[test]
fn removing_a_node_and_its_tie_row_carries_forward_without_carrying_back() {
    todo!()
}

#[test]
fn skeleton_stays_fresh_after_bodies_lands_new_carries_rows() {
    todo!()
}

/// A design commit adds a node and the map places it in `src/lib.rs`, which exists. The skeleton and bodies workers hand back their files as they were. After the land the node is declared in the copy and the code, or the host still owes it.
#[test]
fn a_node_placed_in_an_existing_module_is_declared_there_or_still_owed() {
    todo!()
}

/// Each worker of `layer` with a task answers its brief by [`answer`] with `text`, stating `more` beside its rows, and submits, until none of `layer` has a task or one is sent back: what each submit gave, as the test reads it.
fn submit_each(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
    text: &dyn Fn(&str) -> Option<String>,
    more: &str,
) -> Vec<String> {
    todo!()
}

/// Each worker of `layer` with a task now answers and submits once, as [`submit_each`] has them.
fn submit_once(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    layer: &str,
    text: &dyn Fn(&str) -> Option<String>,
    more: &str,
) -> Vec<String> {
    todo!()
}

/// The project carried, then a design commit that adds `min_items`, which the map places in `src/lib.rs`.
fn min_items_placed(name: &str, backend: &FakeBackend) -> (Repo, TestHost) {
    todo!()
}

/// A skeleton that hands back its copy as it was, with no item for a node the map just placed in it, is sent back naming the node, and the module's bodies do not start.
#[test]
fn a_skeleton_that_declares_nothing_for_a_newly_placed_node_is_sent_back_naming_it() {
    todo!()
}

/// A skeleton whose results are sent back repeatedly for the same refusal retries once on the next model tier and then goes stuck for a person, whose decision names the node, and the change does not land.
#[test]
fn a_task_sent_back_three_times_for_the_same_refusal_waits_on_a_persons_decision() {
    todo!()
}

/// A job started fresh on a tip whose record counts `src/lib.rs` carried, though the item that carries the placed node `item` is gone from its copy and its code, plans that file's skeleton and bodies.
#[test]
fn a_fresh_start_plans_the_units_of_a_file_that_lacks_a_placed_nodes_item() {
    todo!()
}

/// A new repository named `name` of the files `carried` tracks, each with the text `kept` gives of its path and text, less those it gives none of.
fn fresh_from(carried: &Repo, name: &str, kept: &dyn Fn(&str, String) -> Option<String>) -> Repo {
    todo!()
}

/// A job started fresh with no carry record and no skeleton copies, on code whose every placed node has its item, adopts the code with no worker: the import stubs each copy from the code, so nothing is lacking.
#[test]
fn a_fresh_start_with_no_record_and_no_copy_adopts_tied_code_with_no_worker() {
    todo!()
}

/// A job started fresh with no carry record that reads, on a tip where the item that carries the placed node `item` is gone from its copy and its code, carries that file's skeleton and bodies. An import only reads code, so it cannot add the item, and the look does not ask for one of that file again and again.
#[test]
fn a_fresh_start_with_no_record_carries_a_file_that_lacks_a_placed_nodes_item() {
    todo!()
}

/// A bodies result that answers `none` for a node the map placed is sent back naming the node: only the map decides that a node needs no item.
#[test]
fn a_bodies_result_that_answers_none_for_a_placed_node_is_sent_back_naming_it() {
    todo!()
}

/// The carry record's `part` lines of the bodies stage at HEAD: where each bodies unit is marked carried.
fn bodies_marks(repo: &Repo) -> Vec<String> {
    todo!()
}

/// A design commit changes the formal content of the rule `r_bounded`, which `fits` in `src/lib.rs` carries, and the bodies worker hands back its file as it was. The result is sent back naming the rule, or the change lands with the bodies of `src/lib.rs` still marked at their old inputs.
#[test]
fn a_changed_rule_whose_bodies_hand_back_nothing_does_not_land_marked_carried() {
    todo!()
}

/// `DESIGN` with the rule `r_bounded` saying `<` where it said `≤`.
fn rule_changed() -> String {
    todo!()
}

/// The project carried, then a design commit that changes `r_bounded`, with the worker of the bodies task it plans, briefed.
fn rule_change_planned(name: &str, backend: &FakeBackend) -> (Repo, TestHost, SessionId) {
    todo!()
}

/// Confirms `node` in the checkout as a person's `design confirm` does.
fn confirm(repo: &Repo, node: &str) {
    todo!()
}

/// The direction of the bodies task a look plans, if it plans one.
fn bodies_asked(host: &TestHost) -> Option<String> {
    todo!()
}

/// Makes the crate's design `design` and its root `code` where the one is left alone and where someone confirms what it changes, and holds that the first asks for bodies to go `asked`, and the second for none until the next edit.
fn asked_until_confirmed(name: &str, design: &str, code: &str, asked: &str) {
    todo!()
}

/// `CODE` with the same limit written another way.
fn limit_respelled() -> String {
    todo!()
}

#[test]
fn a_changed_node_that_someone_confirmed_asks_no_code_worker() {
    todo!()
}

#[test]
fn a_hand_edit_of_code_that_someone_confirmed_asks_no_code_worker() {
    todo!()
}

#[test]
fn a_node_and_its_code_changed_together_and_confirmed_ask_no_code_worker() {
    todo!()
}

/// Moves `fits` into a new module beside a new constant, in the design, the code and the table, and confirms each node of `looked`.
fn module_split(repo: &Repo, looked: &[&str]) {
    todo!()
}

#[test]
fn a_new_file_whose_nodes_someone_confirmed_is_taken_as_it_stands() {
    todo!()
}

#[test]
fn a_new_file_that_holds_a_node_nobody_confirmed_asks_a_code_worker() {
    todo!()
}

/// The stamp cell of each `carries` or `tests` row of `node` in the table at HEAD, in order.
fn stamps_of(repo: &Repo, node: &str) -> Vec<String> {
    todo!()
}

#[test]
fn a_changed_test_neither_carries_a_rule_nor_reopens_it_after_a_code_change() {
    todo!()
}

/// The person agrees that no production change is needed. The only row is
/// a changed test, so there is no stamp that can record this decision.
#[test]
fn agreeing_to_a_changed_test_alone_survives_the_next_look() {
    todo!()
}

/// A worker that answers `unchanged` for the changed rule, with why, has its result accepted and the change landed, while the rule's rows keep the stamp of its old text and the job waits on a person's decision with nothing stale. Agreeing stamps the rows anew, and the job settles.
#[test]
fn an_unchanged_answer_lands_the_change_and_the_rule_waits_on_a_persons_agreement() {
    todo!()
}

fn agree_unchanged(
    repo: &Repo,
    host: &TestHost,
    worker: &SessionId,
    backend: &FakeBackend,
    was: &[String],
) -> usize {
    todo!()
}

/// A change that places a new node in `src/lib.rs` and changes `r_bounded`, whose bodies declare the new node and answer `unchanged` for `r_bounded`, lands with the module carried and nothing stale: only `r_bounded`'s rows wait on the person. A later change of the cap in the same module is accepted with the cap's code changed alone, and its brief names no waiting rule.
#[test]
fn an_unchanged_answer_holds_its_node_alone_and_no_later_task_owes_it() {
    todo!()
}

/// A bodies result for the changed rule that ties it to another item it leaves as it was is sent back naming the rule: a new row shows a node only when no item carried it before.
#[test]
fn a_new_row_to_an_unchanged_item_does_not_show_a_rule_that_had_an_item() {
    todo!()
}

/// A design commit that changes only comments and layout reaches no worker and no person, and leaves nothing stale.
#[test]
fn a_design_edit_of_comments_and_layout_alone_plans_no_task() {
    todo!()
}

/// A rule nested under an effect changes while the effect's item stays as it was: the module's bodies are sent back naming the effect, whose item carries the rule.
#[test]
fn a_changed_rule_nested_under_an_effect_needs_the_effects_item_changed() {
    todo!()
}

/// A design commit adds an op under the enum `item_state` and leaves the enum's own line as it was. The bodies worker writes the op's method with its row and leaves the enum's code as it was: its result is accepted with no `unchanged` report, and the job settles with no person's decision and the enum's rows at their stamps.
#[test]
fn an_op_added_under_an_enum_lands_with_the_enums_code_as_it_was_and_no_persons_decision() {
    todo!()
}

/// As above, with the worker also answering `unchanged` for the enum: the design shows its code carries it once the op's row is taken, so the host closes the answer and no person decides it.
#[test]
fn an_unchanged_answer_for_an_enum_whose_op_was_added_closes_with_no_persons_decision() {
    todo!()
}

/// Adds an op under `item_state`, has the bodies worker write its method and row, and `report` where given, and checks that the job settles with no person's decision and the enum's rows at their stamps.
fn added_op_settles(name: &str, report: Option<Report<fair_carry::RowId>>) -> Repo {
    todo!()
}

/// A job started fresh on a tip whose design changed a rule since its rows were stamped, its code as it was, plans the bodies of the rule's module.
#[test]
fn a_fresh_start_plans_the_bodies_of_a_rule_that_changed_since_its_stamp() {
    todo!()
}

/// A job started fresh on a tip whose design does not read, its code as a carry left it, starts no change, launches no worker, moves no branch and names the file that does not read: with the carry record its carry left, with one of a retired version, and with none.
#[test]
fn a_fresh_start_on_a_design_that_does_not_read_plans_nothing_and_names_the_file() {
    todo!()
}

/// A person's undo leaves the code of a changed rule owing, which waits on the person. A design commit that does not read says nothing of what is owed: the code stays named stale, and no carry of it starts while the design does not read.
#[test]
fn a_design_that_does_not_read_leaves_what_an_undo_left_owing_as_it_stood() {
    todo!()
}

/// A person's `carries` row on carried code plans no task and leaves nothing stale; a settle stamps it with no worker, so a later change of its node owes the code that carries it.
#[test]
fn a_persons_row_is_stamped_at_the_settle_and_a_later_change_of_its_node_is_owed() {
    todo!()
}

/// A bodies result that states a `tests` row of a node an earlier change's map placed, and writes no file, plans no task of the map, in its change or after its land.
#[test]
fn a_tests_row_a_result_states_of_a_placed_node_plans_no_map_task() {
    todo!()
}

fn two_tile_crate(name: &str, api_src: &str, use_src: &str) -> (Repo, String) {
    todo!()
}

#[test]
fn bodies_brief_lists_other_tile_files_and_cross_tile_shape_wakes_intra_crate_caller() {
    todo!()
}

#[test]
fn importing_existing_crate_preserves_manifest_dependencies() {
    todo!()
}

#[test]
fn run_naming_ties_layer_triggers_a_tie_pass() {
    todo!()
}

#[test]
fn a_tie_pass_asks_nothing_of_a_placed_node_with_no_item_and_still_asks_an_untied_one() {
    todo!()
}

#[test]
fn the_tie_pass_after_adoption_asks_only_of_the_carried_crate_and_nothing_of_a_ties_only_one() {
    todo!()
}

/// A design commit that moves the cap to `cap` in the carried project, whose bodies worker reports each of `reports`, a place and what it says, as unsatisfiable before its change carries on to its settle.
fn reported_in_a_change(
    (repo, backend, host): (&Repo, &FakeBackend, &TestHost),
    cap: &str,
    reports: &[(&str, &str)],
) {
    todo!()
}

/// The text cell of the open row at HEAD whose text holds `said`.
fn row_text(repo: &Repo, said: &str) -> String {
    todo!()
}

#[test]
fn a_repeated_report_on_one_place_leaves_the_rows_text_as_it_was() {
    todo!()
}

#[test]
fn a_repeated_report_joins_only_the_sentences_its_row_does_not_hold() {
    todo!()
}

/// The rows the open `Outdated` decision lists, by the text each says.
fn outdated(host: &TestHost) -> Vec<String> {
    todo!()
}

#[test]
fn a_row_reported_on_a_node_reads_as_outdated_after_a_land_changes_its_code_and_one_decision_closes_the_outdated_rows()
 {
     todo!()
 }

#[test]
fn a_row_reported_on_a_file_reads_as_outdated_after_a_land_changes_the_file_and_one_on_an_untouched_file_does_not()
 {
     todo!()
 }

#[test]
fn a_job_started_fresh_on_a_tip_holding_outdated_rows_shows_them_outdated() {
    todo!()
}

#[test]
fn a_forced_carrys_brief_lists_each_open_row_by_its_whole_id_with_its_text_and_says_what_to_do() {
    todo!()
}

#[test]
fn a_listed_row_its_worker_cannot_close_is_listed_apart_from_those_it_judges() {
    todo!()
}

#[test]
#[ignore = "ML-6446: the run sometimes begins no change"]
fn run_with_path_targets_module_map_when_crate_has_no_src_yet() {
    todo!()
}

#[test]
#[ignore = "ML-6446: the run sometimes begins no change"]
fn a_forced_module_map_run_over_a_crate_places_every_node_of_it_in_one_task() {
    todo!()
}

#[test]
fn disagreement_and_self_findings_do_not_wake_code_tasks_and_commit_message_labels_stages() {
    todo!()
}

/// Has the bodies worker `worker` change the code of each changed node its brief lists, by [`show_changed`], and submit with `summary`: what the submit gave.
fn done_shown(
    (host, repo, backend): (&TestHost, &Repo, &FakeBackend),
    worker: &SessionId,
    summary: &str,
) -> Result<Taken, fair_protocol::Error> {
    todo!()
}

fn worker_dir(backend: &FakeBackend, repo: &Repo, session: &SessionId) -> std::path::PathBuf {
    todo!()
}

/// The worker on a task of `change` whose stage is `layer`: the one that writes the crate root `src/lib.rs` where one does, since the crate root is what these tests drive and the manifest's own task runs beside it, else the first seated.
fn first_worker(host: &TestHost, change: impl Spelled, layer: &str) -> SessionId {
    todo!()
}

#[test]
fn bodies_at_land_keeps_outputs_fresh_when_a_later_task_adds_carries_rows() {
    todo!()
}

#[test]
fn a_carries_row_on_a_node_another_package_carries_refuses_the_result() {
    todo!()
}

/// Runs the module map, skeleton and bodies of the crate `krate` with `code` as its `src/lib.rs`, and submits its bodies stating `rows`: the bodies worker and the result of that submit.
fn drive_crate(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    krate: &str,
    code: &str,
    rows: &str,
) -> (SessionId, Result<Taken, fair_protocol::Error>) {
    todo!()
}

#[test]
fn submitted_worker_waiting_on_submit_checks_does_not_stall_idle() {
    todo!()
}

/// A job of one crate, which declares the check `held` that runs `script`, on one check slot, carried until the crate root's bodies task is its only open task; with that task's worker, briefed. Each checkout holds the ignored file `own.txt`, which a check's slot copies in from the checkout it runs on.
fn one_open_bodies_task(backend: &FakeBackend, script: &Path) -> (Repo, TestHost, SessionId) {
    todo!()
}

/// The crate root of [`one_open_bodies_task`]'s crate.
const ALPHA: &str = "pub struct Alpha { pub x: i64 }\n";

#[test]
fn a_worker_stopped_while_its_submits_checks_wait_for_a_slot_keeps_its_worktree_until_they_run() {
    todo!()
}

/// [`built_crates`] as a tooled job: its design is local files on the job branch, and the shared line holds the code alone.
fn tooled_crates(name: &str, backend: &FakeBackend) -> (Repo, TestHost) {
    todo!()
}

#[test]
fn a_tooled_jobs_running_change_with_an_accepted_result_has_its_range_reviewed() {
    todo!()
}

struct MultiDeliverableFixture {
    repo: Repo,
    alpha: String,
    beta: String,
    gamma: String,
    alpha_rs: String,
    beta_rs: String,
    gamma_rs: String,
    run_sh: String,
    guide_md: String,
}

fn multi_deliverable_fixture() -> MultiDeliverableFixture {
    todo!()
}

fn active_multi_bodies(host: &TestHost, change: ChangeId) -> Vec<(String, SessionId)> {
    todo!()
}

fn finish_multi_body(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    worker: &SessionId,
    path: &str,
    text: &str,
    summary: &str,
) {
    todo!()
}

impl MultiDeliverableFixture {
    fn start(&self, backend: &FakeBackend) -> TestHost {
        todo!()
    }
}

fn assert_downstream_waiting(host: &TestHost, change: ChangeId) {
    todo!()
}

#[test]
fn multi_deliverable_ordering_runs_oracle_before_bodies_parallel_crates_and_docs_adapters_after() {
    todo!()
}

#[test]
fn transitive_cargo_path_dep_waits_for_upstream_bodies_without_fair_use() {
    todo!()
}

#[test]
fn auto_derived_adapter_judges_forward_and_carries_back_on_hand_edit() {
    todo!()
}

const OLD_CAP_ADAPTER: &str = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
if grep -q 'cap_limit' verify/vectors.jsonl; then\n\
  echo 'vectors left unanswered: [\"alpha.cap_limit#1\"]' >&2\n\
  exit 1\n\
fi\n\
delta=$(sed -n 's/.*x + \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*alpha_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
    val=$((arg + delta))\n\
    printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\"\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";

const NEW_CAP_ADAPTER: &str = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
delta=$(sed -n 's/.*x + \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
cap=$(sed -n 's/.*CAP_LIMIT: i64 = \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    case \"$id\" in\n\
      *cap_limit*) printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$cap\" ;;\n\
      *)\n\
        arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*alpha_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
        val=$((arg + delta))\n\
        printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\" ;;\n\
    esac\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";

fn finish_cap_cascade(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> bool {
    todo!()
}

#[test]
fn carry_back_ties_new_node_and_pending_adapter_does_not_deadlock_bodies() {
    todo!()
}

const ALPHA_RUST_HOOK_RS: &str = "\
struct Carried;

impl crate::__fair_oracle::SpecHooks for Carried {
    fn alpha_cap(&self, x: &i128) -> i128 {
        i64::try_from(*x).map_or(0, |x| i128::from(crate::alpha_cap(x)))
    }
}

#[test]
fn oracle_alpha_cap_matches_spec() {
    for x in [-100_i64, -3, 0, 1, 5, 100] {
        let arg = i128::from(x);
        assert_eq!(
            i128::from(crate::alpha_cap(x)),
            crate::__fair_oracle::ops::alpha_cap(&Carried, &arg)
        );
    }
}
crate::__fair_oracle::case_tests!(Carried);
";

fn init_rust_adapter_manifest_repo(root: &str, alpha: &str) -> Repo {
    todo!()
}

#[test]
fn host_asks_no_hooks_of_a_rust_crate_a_verify_covers() {
    todo!()
}

#[test]
fn an_explicit_adapter_does_not_claim_a_new_crate_integration_test() {
    todo!()
}

#[test]
fn auto_derived_non_rust_adapter_runs_as_executable_file() {
    todo!()
}

const ALPHA_CAP_ADAPTER: &str = "#!/bin/sh\n\
set -eu\n\
out=\"$1\"\n\
delta=$(sed -n 's/.*x + \\([0-9]*\\).*/\\1/p' alpha/src/lib.rs | head -n 1)\n\
{\n\
  echo '# fair-vector-results 1'\n\
  while IFS= read -r line; do\n\
    case \"$line\" in ''|'#'*) continue ;; esac\n\
    id=$(printf '%s\\n' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n\
    arg=$(printf '%s\\n' \"$line\" | sed -n 's/.*alpha_cap(\\(-*[0-9]*\\)).*/\\1/p')\n\
    val=$((arg + delta))\n\
    printf '{\"id\":\"%s\",\"actual\":\"%s\"}\\n' \"$id\" \"$val\"\n\
  done < verify/vectors.jsonl\n\
} > \"$out\"\n";

fn finish_back_siblings(host: &TestHost, back_change: ChangeId) {
    todo!()
}

#[test]
fn back_carry_judges_against_derived_vectors_before_oracle_runs() {
    todo!()
}

/// The nodes one skeleton carry task newly writes at most, an interim number the code target states.
const SKELETON_ROOM: usize = 40;

/// A crate of `modules` modules, `src/m0.rs` on, that its root declares and that hold no code yet, with `per` constants `n<m>_<i>` placed in each and none carried, so the skeleton's one tile holds them all.
fn placed_crate(name: &str, modules: usize, per: usize) -> Repo {
    todo!()
}

/// What a test's worker writes in a [`placed_crate`] whose design holds `nodes`, each named `<letter><m>_<i>`: at a module's path, its copy or its code, a function of each of its nodes; at the root, `lib`; and for the map, a node's module.
fn written<'a>(lib: &'a str, nodes: &'a [String]) -> impl Fn(&str) -> Option<String> + 'a {
    todo!()
}

/// The names `<letter><m>_<i>` of `per` nodes of each of `modules` modules.
fn named(letter: char, modules: usize, per: usize) -> Vec<String> {
    todo!()
}

/// Carries as [`carry_with`] does, giving each task of `layer` that ran, with its tile and the number of nodes `new` holds of that its brief lists.
fn shares_of(
    layer: &str,
    (repo, backend, host): (&Repo, &FakeBackend, &TestHost),
    text: &dyn Fn(&str) -> Option<String>,
    new: &dyn Fn(&str) -> bool,
) -> BTreeMap<TaskId, (String, usize)> {
    todo!()
}

/// The skeleton carry tasks of the change in the slot.
fn skeleton_carries(host: &TestHost) -> Vec<TaskId> {
    todo!()
}

#[test]
fn a_tile_with_more_new_nodes_than_the_skeletons_room_plans_a_task_per_room_and_one_node_more_moves_no_tile()
 {
     todo!()
 }

#[test]
fn a_tile_within_the_skeletons_room_plans_one_skeleton_task() {
    todo!()
}

#[test]
fn nodes_the_module_map_places_past_the_skeletons_room_in_the_same_change_give_skeleton_tasks_within_it()
 {
     todo!()
 }

/// The nodes one bodies carry task newly writes at most, an interim number the code target states.
const BODIES_ROOM: usize = 15;

#[test]
fn a_planned_bodies_task_gives_up_a_module_the_map_then_fills_past_its_room() {
    todo!()
}

#[test]
fn skeleton_seeds_compiling_stubs_refuses_broken_skeleton_and_bodies_requires_real_code() {
    todo!()
}

#[test]
fn cross_tile_check_failure_wakes_owning_tile_with_failing_diagnostics() {
    todo!()
}

#[test]
fn landing_skeleton_stubs_before_bodies_never_marks_bodies_carried() {
    todo!()
}

fn init_citation_repo(name: &str, tooled: bool, initial_code: &str) -> Repo {
    todo!()
}

fn check_skeleton_citation_refusal(
    name: &str,
    host: &TestHost,
    id: &SessionId,
    dir: &Path,
    copy_path: &str,
) {
    todo!()
}

fn check_bodies_citation_refusal(name: &str, host: &TestHost, id: &SessionId, dir: &Path) {
    todo!()
}

#[test]
fn code_layers_refuse_kept_folder_citations_in_native_and_tooled_projects() {
    todo!()
}

/// Alternating differing send-back refusals on one task hit the per-task send-back bound and stick for a person instead of looping without end.
#[test]
fn a_task_with_differing_send_back_refusals_sticks_after_bound() {
    todo!()
}

/// Initializes a multi-crate repo (`u1`..`u{UPSTREAM_BLOCKS+1}`, `app`) with `app_check.sh` and carries it cleanly.
fn reblock_bound_repo(name: &str, backend: &FakeBackend) -> (Repo, TestHost, String) {
    todo!()
}

/// A task whose declared check repeatedly blames distinct upstream crates sticks after the per-task upstream re-block bound instead of re-blocking without end.
#[test]
fn a_task_reblocking_on_upstream_sticks_after_bound() {
    todo!()
}

/// Checks that an escalated worker receives the prior send-back refusal on its feed, marks kept edits in its brief, and starts from the weaker worker's in-grant edit.
fn assert_escalated_handoff(
    host: &TestHost,
    worker_id: &SessionId,
    dir: &Path,
    expected_refusal: &str,
    kept_file: &str,
    expected_content: &str,
) {
    todo!()
}

/// The model name a launched worker was given on `backend`.
fn launched_model(backend: &FakeBackend, id: &SessionId) -> Option<String> {
    todo!()
}

/// Whether a launched worker on `backend` loads project-level instruction files.
fn launched_project_instructions(backend: &FakeBackend, id: &SessionId) -> Option<bool> {
    todo!()
}

/// Checks that a Standard-tier `bodies` task escalates once to Strong with its in-grant edits and refusals kept.
fn check_standard_to_strong_escalation() {
    todo!()
}

/// A task hitting the send-back bound retries once on the next model tier with its kept edits and refusals before waiting on a person, for both Light -> Standard and Standard -> Strong.
#[test]
fn a_task_hitting_send_back_bound_retries_once_on_next_model_tier_before_sticking() {
    todo!()
}

/// A task check that gives `NoVerdict` (`TimedOut`) is retried once automatically: a transient no-verdict passes and lands, while a persistent no-verdict runs twice and then sticks for a person.
#[test]
#[ignore = "its one-second check bound also bounds the real cargo check"]
fn a_no_verdict_check_retries_once_before_sticking() {
    todo!()
}

fn drive_critic_and_consolidator(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    bodies_id: &SessionId,
    lint_header: &str,
) -> (SessionId, SessionId) {
    todo!()
}

#[test]
fn adopted_crate_runs_post_bodies_critic_and_enforces_consolidator_gates() {
    todo!()
}

fn assert_comments_launch(backend: &FakeBackend, id: &SessionId, model: &str) {
    todo!()
}

fn finish_pkg_compute_comments(host: &TestHost, repo: &Repo, backend: &FakeBackend) {
    todo!()
}

#[test]
fn skeleton_worker_checks_projected_copies_via_compile_without_mutating_crate() {
    todo!()
}

fn drive_skeleton_critic_and_consolidator(
    host: &TestHost,
    repo: &Repo,
    backend: &FakeBackend,
    skel_id: &fair_agent::SessionId,
    tree_lib: &str,
    fixed_skel: &str,
) {
    todo!()
}

fn setup_adopted_skeleton_before_critic(
    name: &str,
) -> (Repo, FakeBackend, TestHost, fair_agent::SessionId, String) {
    todo!()
}

#[test]
fn adopted_crate_runs_one_pass_skeleton_critic_and_consolidator_before_bodies() {
    todo!()
}

#[test]
fn adopted_crate_skeleton_critic_clean_and_unroutable_findings_unblock_bodies() {
    todo!()
}

#[test]
fn toolbox_keeps_good_links_across_refusals_and_blocks_table_writes() {
    todo!()
}

#[test]
fn toolbox_inventory_rejects_stale_references_and_recovers_valid_additions() {
    todo!()
}

#[test]
fn toolbox_recovery_requires_confirmation_of_the_saved_work() {
    todo!()
}

/// The sessions that hold a task of a tile another session's task is of too.
fn sharing(host: &TestHost) -> Vec<SessionId> {
    todo!()
}

#[test]
fn an_answer_stays_in_the_brief_as_another_task_of_its_tile_is_accepted() {
    todo!()
}
