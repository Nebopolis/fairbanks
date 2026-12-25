//! The engine's stories at its public interface, against real git in
//! temporary repositories and the stories' own target, driven by a host
//! that does what each answer says and nothing else: a design carried
//! through its plan, tiles, layers, a worker's seat and its checks to a land
//! and a settle; a person's edit read, followed and carried across a restart
//! that resumes the land under way, which the journal reads back unmoved, so
//! it is built again; a deliverable the design drops removed at a land, but
//! for what a person edited; a project adopted as it stands, its design and
//! code read and its code indexed as often whatever its size, and its pass
//! deciding what the import left; a pass over more nodes than one batch
//! holds, which asks about them across batches and asks again about a node a
//! round left open; a failed settle written again once; a
//! dropped change discarding its files and landing only rows, and a refused land waiting on a
//! person; two runs owed back to back, each begun once in order as the change
//! its call names; parallel results judged side by side, a worker's kept edit
//! granted as any write; a change's rows of the ties table standing with a
//! person's after a land over a tip that moved; rows two parallel tasks
//! state both landing; a person's edit of the ties table alone carried back
//! by the units of the judge of its rows, then carried on to exactly the
//! units that read them, or, where no unit carries back, carried on all the
//! same with a row on each node that says no layer judges it, which lands as
//! the job's own rows commit; two layers that write rows of one role, which
//! one judges, neither woken by the other's rows; a worker's row of a role
//! its layer may not write sent back to it; a row whose code left with
//! nothing to say where worded by the pass that judges its role; a moved row
//! met on a moved tip, which sets the change aside; an after-land change
//! held while the person's checkout holds an edit of the table; results
//! over holds with no key, with no layer, of one deliverable's item and of a
//! node; a person's edit and removal in a nested deliverable told to its own
//! stages alone; a stop lifted under the change that raised it, whose lift
//! lands as the job's own commit and frees the stuck task; an edit beside a
//! hold, which raises no stop; a stop kept under the change that raised it,
//! which keeps what the hold holds and lands the rest; a hand edit no
//! layer carries back recorded with its row in one commit; and a landed
//! change undone.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a story fails loudly"
)]

mod answered;
mod comments;
mod critic;
mod note;
mod results;
mod same;
mod settle;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::aside::SupervisorState;
use crate::change::PhaseKind as Phase;
use crate::job::{JobCommitKind as JobCommit, UnbuiltKind as Unbuilt};
use crate::kept::KEPT_BEFORE_WAITING;
use crate::slot::StuckOnKind;
use crate::state::StateFoundKind;
use crate::{
    Action, Carrying, CheckedFor, Decided, Decision, Engine, GivenIndex, Handed, Head, IndexSource,
    LayerWords, Next, Owe, ReaderStart, Rerun, Room, Row, Said, SavedCarrying, SavedParts, SeatId,
    SeatMove, SessionEnd, StageKey, Start, TaskHolder, TaskId, TaskStart, Tell, Verdict,
};
use fair_base::{
    BranchName, CommitOrigin, DesignFile, EditKind, FilesAs as _, InDeliverable, ReadKind, RepoPath,
};
use fair_form::{Format as _, Whole};
use fair_lang::FindingCites;
use fair_layer::{Found, RowAt};
use fair_os::{
    By, Emitted, End, Exit, Printed, Processes, Run, Runner as _, Scripted, WholeFile as _,
};
use fair_project::{
    CheckLimits, Diff, FileMode, GitCaller, Given, Identity, LocalFiles, Opening, Repository,
    StatedTie, StatedTies, Submitted, TreeFile, ViewCommit,
};
use fair_run::{CheckAsk, CheckOn, Checks, Hear, RunNumber};
use fair_ties::{CodeRole, TieRole, TieRows as _};
use note::{BATCH, COUNT, DECIDED, KEPT, LIB, LIST, LISTED, SUMMARY, StoryLayer};

/// The design every story with one deliverable starts from: one note deliverable and one node.
const PROJECT: &str =
    "# fair 1.0\nvia deliver.note { path = \"../notes\" }\nenum color = red | green\n";

/// The files of a design with `count` note deliverables, each in a folder of its own with a node, and of their outputs as they stand, `list` and `summary` in each, when given.
fn notes(count: usize, outputs: Option<(&str, &str)>) -> Vec<(String, String)> {
    todo!()
}

/// Runs git in `dir` as a person would, and gives what it printed.
fn git(dir: &Path, args: &[&str]) -> String {
    todo!()
}

/// A run that exited with `code` and printed `out`.
fn ended(code: i32, out: &str) -> End {
    todo!()
}

/// `text` as a worker sent it.
fn sent(text: &str) -> fair_base::SentWords {
    todo!()
}

/// Writes `text` whole to the file at `at`.
fn write(at: &Path, text: &str) {
    todo!()
}

/// The plain words of each refusal.
fn refusals(refused: &[LayerWords]) -> Vec<String> {
    todo!()
}

/// A repository with the engine of the stories' target, its checks' runner scripted with `runs`, the index the engine is given, the most times one stage's shape was read over one revision in one engine read the story measured, and what the target's stages heard of a change's paths.
struct Story {
    dir: fair_os::Scratch,
    engine: Engine,
    index: GivenIndex,
    repo: Repository,
    runner: Arc<Scripted>,
    checks: Checks,
    branch: BranchName,
    shapes: note::ShapeReads,
    most: std::cell::Cell<u64>,
    heard: note::Heard,
    /// The folder workers' workspaces are checked out in, and how many there are.
    workers: (fair_os::Scratch, std::cell::Cell<u32>),
}

impl Story {
    /// A repository on `main` whose first commit holds `files`, its design keyed, and whose job works on the scratch branch, with the target whose summary carries a person's edit of its rows back.
    fn new(files: &[(String, String)], runs: Vec<End>) -> Story {
        todo!()
    }

    /// Runs `read`, one engine read, and keeps the most times it read one stage's shape over one revision.
    fn measured<T>(&self, read: impl FnOnce() -> T) -> T {
        todo!()
    }

    /// As [`Story::new`], with the target `notes`.
    fn with(files: &[(String, String)], runs: Vec<End>, notes: note::StoryNotes) -> Story {
        todo!()
    }

    /// As [`Story::new`], with an explicit target and its read counters.
    fn with_target(
        files: &[(String, String)],
        runs: Vec<End>,
        target: Box<dyn fair_layer::Target>,
        shapes: note::ShapeReads,
        heard: note::Heard,
    ) -> Story {
        todo!()
    }

    /// As [`Story::with_target`], with a deterministic per-command runner closure.
    fn with_target_script(
        files: &[(String, String)],
        target: Box<dyn fair_layer::Target>,
        shapes: note::ShapeReads,
        heard: note::Heard,
        script: impl Fn(&fair_os::Run) -> End + Send + Sync + 'static,
    ) -> Story {
        todo!()
    }

    /// A repository whose design is [`PROJECT`].
    fn one(runs: Vec<End>) -> Story {
        todo!()
    }

    /// Writes each file of `files`, or removes it for `None`, and commits as a person, the design keyed.
    fn edit(&self, files: &[(&str, Option<&str>)], message: &str) -> ViewCommit {
        todo!()
    }

    /// Writes the ids table fmt gives the head's design, keeping the keys of the design at `since`, and commits it.
    fn key(&self, message: &str, since: Option<&ViewCommit>) -> ViewCommit {
        todo!()
    }

    /// Formats the checkout's design as a person's formatter does: each file as fmt writes it, and a row minted for each node no row keys, by the files as the person left them.
    fn format_checkout(&self) {
        todo!()
    }

    fn head(&self) -> ViewCommit {
        todo!()
    }

    /// The text of `path` in the tree `start`'s worker begins from.
    fn text_from(&self, start: &TaskStart, path: &RepoPath) -> Option<String> {
        todo!()
    }

    /// The text `commit` holds at `path`.
    fn text(&self, commit: &ViewCommit, path: &RepoPath) -> Option<String> {
        todo!()
    }

    /// The path of `file` in the notes deliverable's folder.
    fn notes(file: &InDeliverable) -> RepoPath {
        todo!()
    }

    /// The key of the notes deliverable at `commit`.
    fn notes_key(&self, commit: &ViewCommit) -> fair_base::NodeKey {
        todo!()
    }

    /// The path of `file` in the part of the notes deliverable's `list` stage, which writes it.
    fn kept(&self, commit: &ViewCommit, file: &RepoPath) -> RepoPath {
        todo!()
    }

    /// The file a worker of `stage` writes: its pass's batch, or its summary, in its deliverable's folder.
    fn file_of(&self, stage: &StageKey) -> RepoPath {
        todo!()
    }

    /// The diff that writes `text` at `path`.
    fn writing(&self, path: RepoPath, text: &str) -> Diff {
        todo!()
    }

    /// A fresh worker worktree checked out at `start.input`.
    fn workspace(&self, start: &TaskStart) -> std::path::PathBuf {
        todo!()
    }

    /// The workspace a worker of the task `start` names hands back, which `carrying` holds: a worktree of its input with `diff` written over it, as it stands, saying `summary`.
    fn handed(&self, carrying: &Carrying, start: &TaskStart, diff: Diff, summary: &str) -> Handed {
        todo!()
    }

    /// Runs `ask` in the checks' pool to its result, as the host's check queue does.
    fn check(&self, ask: &CheckAsk) -> fair_run::CheckResult {
        todo!()
    }

    /// The key of the node named `name` at the head.
    fn node(&self, name: &str) -> fair_base::NodeKey {
        todo!()
    }

    /// The key of the source deliverable at the head.
    fn source(&self) -> fair_base::NodeKey {
        todo!()
    }

    /// The key of the one deliverable whose scope holds the node `node` at the head, which a row of no code of it speaks for.
    fn holder(&self, node: fair_base::NodeKey) -> fair_base::NodeKey {
        todo!()
    }

    /// Commits, as a person, the table that ties `shade` to its function in `src/lib.rs`, and gives the commit.
    fn tie_shade(&self) -> ViewCommit {
        todo!()
    }

    /// The rows of `node` the head's table holds, as lines.
    fn rows_of(&self, node: fair_base::NodeKey) -> Vec<String> {
        todo!()
    }
}

/// The host's side of a story: it runs each read over a copy of the state, each land through the journal and each settle's checks in the pool, and keeps what the engine said, the decisions open, the seats it opened, each verdict its workers were told and the reader.
struct Host<'s> {
    story: &'s Story,
    carrying: Carrying,
    said: Vec<Said>,
    asked: Vec<Decision>,
    working: BTreeMap<TaskId, TaskStart>,
    verdicts: BTreeMap<TaskId, Verdict>,
    reader: Option<ReaderStart>,
    freed: Vec<SeatId>,
    /// Reviews opened by the engine's room.
    reviews_opened: Vec<crate::ReviewRun>,
    /// Count of supervisor opens emitted by the engine's room.
    supervisor_opens: usize,
    told: Vec<(TaskHolder, Tell)>,
    /// Lands held back, for a story that restarts with one under way or reads a change before it lands.
    held: Option<Vec<crate::LandAsk>>,
    /// The kind of commit whose lands `held` holds back.
    holds: JobCommit,
    /// Reads of tasks' steps and judges held back, for a story that reads a change before its tasks run.
    steps: Option<Vec<crate::SlotRead>>,
    /// Checks held back, for a story that restarts mid-settle.
    held_checks: Option<Vec<crate::Checking>>,
    /// Number of check asks executed by this host.
    checks_ran: usize,
    /// The failures the next judge reads give in place of their answers, in order.
    failing: VecDeque<crate::CarryError>,
}

impl<'s> Host<'s> {
    /// A host started on `carrying` at the head, its job's first tip `first`, with room for two background workers.
    fn on(story: &'s Story, carrying: Carrying, first: &ViewCommit) -> Host<'s> {
        todo!()
    }

    /// A host started on a new job at the head.
    fn start(story: &'s Story) -> Host<'s> {
        todo!()
    }

    /// The host restarted on the state as it saves it.
    fn restarted(self) -> Host<'s> {
        todo!()
    }

    /// Does every action `next` and what follows it ask, until none is left.
    fn go(&mut self, next: Next) {
        todo!()
    }

    /// Queues `next`'s actions, each read of a key once, and keeps what it said.
    fn take(
        &mut self,
        next: Next,
        queue: &mut VecDeque<Action>,
        pending: &mut BTreeSet<crate::ReadKey>,
    ) {
        todo!()
    }

    /// Does a session effect, as the runtime would: a verdict ends the worker's task unless it goes back.
    fn seat(&mut self, effect: SeatMove) {
        todo!()
    }

    /// The watcher saw HEAD at the head.
    fn seen(&mut self) {
        todo!()
    }

    /// Commits a person's edit, and the watcher sees it.
    fn edit(&mut self, files: &[(&str, Option<&str>)], message: &str) -> ViewCommit {
        todo!()
    }

    /// The reader, open, reads the edit as a technical change of the root design file.
    fn read(&mut self) {
        todo!()
    }

    /// Commits a person's edit, which the reader reads and the follow follows.
    fn follow(&mut self, files: &[(&str, Option<&str>)], message: &str) -> ViewCommit {
        todo!()
    }

    /// The task its seat works, of `layer`.
    fn working(&self, layer: &str) -> TaskStart {
        todo!()
    }

    /// Each task of the change in the slot, with its stage.
    fn tasks(&self) -> Vec<(TaskId, StageKey)> {
        todo!()
    }

    /// The stage of `task`.
    fn stage(&self, task: TaskId) -> StageKey {
        todo!()
    }

    /// The answer to `start`'s worker handing back `diff` saying `summary` and stating `ties`: the move, and the read it asks, not yet run.
    fn handed(&mut self, start: &TaskStart, diff: Diff, ties: StatedTies) -> Next {
        todo!()
    }

    /// `start`'s worker hands back `diff` and states `ties`; the verdict on it.
    fn hand(&mut self, start: &TaskStart, diff: Diff, ties: StatedTies) -> Verdict {
        todo!()
    }

    /// The last verdict `task`'s worker was told.
    fn verdict(&self, task: TaskId) -> Verdict {
        todo!()
    }

    /// Runs a land the host held back, through the journal.
    fn land(&mut self, ask: crate::LandAsk) {
        todo!()
    }

    /// Runs the reads of tasks' steps and judges the host held back, and stops holding them.
    fn release_steps(&mut self) {
        todo!()
    }

    /// The change in the slot.
    fn change(&self) -> Option<crate::ChangeId> {
        todo!()
    }

    /// Hands back each working task's result of the change in the slot until it leaves the slot or none works: a carry back's with no change, every other's writing `text` as its file; each holds.
    fn work(&mut self, text: &str) {
        todo!()
    }

    /// As [`Host::work`], until a result is handed back that no verdict answers, since its task is stuck.
    fn work_to_stuck(&mut self, text: &str) {
        todo!()
    }

    /// The kinds of commit that landed since the last call, each with what it landed as.
    fn landed(&mut self) -> Vec<(JobCommit, ViewCommit)> {
        todo!()
    }

    /// The kinds of commit that landed since the last call.
    fn landed_kinds(&mut self) -> Vec<JobCommit> {
        todo!()
    }

    /// Each change that began, in order.
    fn began(&self) -> Vec<crate::ChangeId> {
        todo!()
    }

    /// Every row the job's lands opened.
    fn opened(&self) -> Vec<Row> {
        todo!()
    }
}

#[test]
fn a_design_is_carried_through_its_layers_a_seat_and_its_checks_to_a_land_and_a_settle() {
    todo!()
}

#[test]
fn a_dropped_deliverable_is_removed_at_its_land_but_for_what_a_person_edited() {
    todo!()
}

#[test]
fn an_edit_is_read_followed_and_carried_across_a_restart_that_reads_its_land_back() {
    todo!()
}

/// Adopts a project of `count` note deliverables whose outputs stand, then runs the pass its import owes to its end, and gives how many designs the adoption read, how many code files it read, how many indexes it made, and the most times one engine read read one stage's shape over one revision.
fn adopt(count: usize) -> [u64; 4] {
    todo!()
}

/// At 2 tasks and at 8, an adoption reads its design once and its one code file once, indexes its code once before it and once more when the pass writes code, and each engine read reads a stage's shape once over each revision it reads.
#[test]
fn an_adoption_reads_its_design_and_code_and_indexes_as_often_at_any_size_and_its_pass_decides_what_it_left()
 {
     todo!()
 }

/// When the code indexer fails (for example on a multi-workspace repository with no root manifest), the engine records the failure once and still proceeds to adopt, run the tie pass, and settle.
#[test]
fn an_index_failure_does_not_block_adoption_or_settle() {
    todo!()
}

/// Deleting the carry record resets a repository for fresh adoption: `first_tip` stays at `head` even when later commits sit above the deletion commit.
#[test]
fn first_tip_stays_at_head_when_carry_record_was_deleted() {
    todo!()
}

/// Stepping back stops at a commit that did not itself change a lagging output, and stops at the last valid record if an older ancestor holds an unreadable legacy carry record.
#[test]
fn first_tip_only_steps_back_when_commit_changed_lagging_output_and_stops_before_legacy_record() {
    todo!()
}

#[test]
fn a_pass_ties_more_nodes_than_one_batch_holds_across_batches_and_asks_again_about_a_node_left_open()
 {
     todo!()
 }

#[test]
fn two_pass_layers_stage_each_layers_batches_under_its_own_stage() {
    todo!()
}

#[test]
fn a_failed_settle_is_written_again_once_and_a_pass_after_it_keeps_the_settled_seats() {
    todo!()
}

#[test]
fn a_dropped_change_discards_its_results_and_lands_only_its_rows_and_a_refused_land_waits_on_a_person()
 {
     todo!()
 }

#[test]
fn a_close_of_outdated_rows_is_a_persons_choice_alone() {
    todo!()
}

#[test]
fn an_answer_to_an_unchanged_row_is_a_persons_choice_alone() {
    todo!()
}

/// A seat's session that could not launch.
fn refused_launch() -> SessionEnd {
    todo!()
}

/// The decisions open for `task`'s stuck state, as the change's slot offers them.
fn stuck_offers(host: &Host<'_>, task: TaskId) -> Vec<Decided> {
    todo!()
}

#[test]
fn a_change_ended_landing_what_it_accepted_lands_those_results_and_leaves_the_unfinished_task_owed()
{
    todo!()
}

#[test]
fn a_carry_back_with_a_stuck_task_is_not_offered_to_land_what_it_accepted_and_refuses_it() {
    todo!()
}

#[test]
fn a_change_whose_only_task_is_stuck_is_not_offered_to_land_what_it_accepted_and_refuses_it() {
    todo!()
}

#[test]
fn two_runs_owed_back_to_back_each_begin_once_in_order_as_the_change_each_call_names() {
    todo!()
}

#[test]
fn a_changes_rows_and_a_persons_stand_after_a_land_over_a_tip_that_moved() {
    todo!()
}

#[test]
fn parallel_results_stand_side_by_side_and_a_kept_edit_outside_the_grant_never_reaches_the_tree() {
    todo!()
}

#[test]
fn two_judges_read_over_one_copy_and_taken_out_of_order_both_hold() {
    todo!()
}

/// A failure of the machine: no file is at fault, so a read that gives it is asked again once.
fn machine_fault(found: StateFoundKind) -> crate::CarryError {
    todo!()
}

/// A failure of the files the read read.
fn files_fault() -> crate::CarryError {
    todo!()
}

/// How many times the engine said a task stuck.
fn stuck_said(host: &Host<'_>) -> usize {
    todo!()
}

/// The reason of the task's open stuck decision when it is a failed read.
fn failed_read_of(host: &Host<'_>) -> Option<(ReadKind, fair_base::SaidFailure<FindingCites>)> {
    todo!()
}

#[test]
fn a_judge_read_that_fails_once_on_the_machines_fault_is_asked_again_and_the_task_is_judged() {
    todo!()
}

#[test]
fn a_judge_read_that_fails_twice_sticks_its_task_once_with_the_second_failure() {
    todo!()
}

#[test]
fn a_judge_read_that_fails_of_the_files_sticks_its_task_at_once_with_its_cause() {
    todo!()
}

#[test]
fn a_task_its_judge_leaves_stuck_steps_again_on_a_retry() {
    todo!()
}

/// The rows a worker states that tie the node named `node` to no code.
fn stating(node: &str) -> StatedTies {
    todo!()
}

#[test]
fn rows_two_parallel_tasks_state_both_land() {
    todo!()
}

/// Carries [`PROJECT`] to a land, then has a person tie `color` to no code and change nothing else, which the reader reads and the follow follows, with `hold` the tasks' steps after it held back: the node.
fn color_tied(host: &mut Host<'_>, hold: bool) -> fair_base::NodeKey {
    todo!()
}

/// The change that runs, its tasks' steps held back, carries on the edit: its one task with a stale unit is the list's, the one unit that reads the rows `node`'s edit moved, briefed with the row; its end ends the edit.
fn carries_on(host: &mut Host<'_>, node: fair_base::NodeKey) {
    todo!()
}

#[test]
fn a_commit_that_edits_only_the_ties_table_carries_back_through_its_rows_units_and_carries_on_with_their_nodes()
 {
     todo!()
 }

#[test]
fn a_commit_that_edits_only_the_ties_table_where_no_unit_carries_back_carries_its_nodes_on_and_says_so()
 {
     todo!()
 }

#[test]
fn a_node_a_person_adds_with_no_ids_row_is_carried() {
    todo!()
}

#[test]
fn a_land_of_the_ids_rows_git_refuses_waits_until_the_person_puts_their_edit_of_the_table_back() {
    todo!()
}

#[test]
fn a_lands_part_saved_by_main_with_refused_at_loads_and_asks_the_look_once() {
    todo!()
}

/// The kind of each land git refused, in order.
fn refused_kinds(host: &Host<'_>) -> Vec<JobCommit> {
    todo!()
}

#[test]
fn a_land_of_the_ids_rows_takes_the_rows_a_formatter_minted_into_the_checkout_for_the_nodes_a_commit_adds()
 {
     todo!()
 }

#[test]
fn a_land_of_the_ids_rows_takes_the_formatters_rows_where_the_commit_adds_a_node_it_did_not_key() {
    todo!()
}

#[test]
fn a_first_design_committed_without_the_table_its_formatter_wrote_lands_that_table() {
    todo!()
}

/// A person commits `shade` alone over a checkout table their formatter minted for `nodes` and `edit` changed: git refuses the ids land once, and once they put the table back it lands and the edit is carried.
fn refused_once_over(nodes: &str, edit: impl FnOnce(&str) -> String) {
    todo!()
}

#[test]
fn a_land_of_the_ids_rows_is_refused_once_over_a_checkout_table_with_a_row_of_a_node_the_design_at_head_lacks()
 {
     todo!()
 }

#[test]
fn a_land_of_the_ids_rows_is_refused_once_over_a_checkout_table_with_a_line_that_does_not_read() {
    todo!()
}

#[test]
fn two_layers_write_rows_of_one_role_that_one_judges_and_neither_wakes_on_the_others_rows() {
    todo!()
}

#[test]
fn a_workers_row_of_a_role_its_layer_may_not_state_is_sent_back_to_it() {
    todo!()
}

#[test]
fn a_result_sent_back_is_told_by_its_hand_back_and_kept_until_the_next_is_handed() {
    todo!()
}

#[test]
fn relaunching_a_repeats_stuck_task_delivers_its_refusals_to_the_new_seat() {
    todo!()
}

#[test]
fn a_judgement_that_takes_no_row_of_its_own_still_takes_each_stated_row_it_does_not_refuse() {
    todo!()
}

/// The function `src/lib.rs` holds at the start of a story with a source deliverable.
const SHADE: &str = "pub fn shade() -> u8 {\n    1\n}\n";

/// The files of a project of [`PROJECT`] and a source deliverable in `src`, whose node `shade` the function [`SHADE`] in its `lib.rs` carries.
fn sourced() -> Vec<(String, String)> {
    todo!()
}

#[test]
fn a_row_whose_code_left_with_no_word_where_opens_a_row_of_it() {
    todo!()
}

#[test]
fn a_moved_row_met_on_a_moved_tip_sets_the_change_aside_and_leaves_a_persons_re_point_alone() {
    todo!()
}

#[test]
fn a_held_after_land_change_survives_a_second_land_and_leaves_a_row_the_person_committed_since() {
    todo!()
}

#[test]
fn an_edit_and_a_removal_in_a_deliverable_nested_in_anothers_folder_reach_its_stages_alone() {
    todo!()
}

/// The sheet of `shade` and of `tone`, which one sheet deliverable states.
static SHADE_SHEET: RepoPath = fair_base::fixed!(RepoPath, "sheets/shade.txt");
static TONE_SHEET: RepoPath = fair_base::fixed!(RepoPath, "sheets/tone.txt");

/// The grant and reworked paths `task` sees in `host`.
fn task_grant(host: &Host<'_>, task: TaskId) -> (Vec<fair_base::RepoEntry>, Vec<RepoPath>) {
    todo!()
}

#[test]
fn saved_hand_edits_keep_their_versions_and_require_at_least_one_blob() {
    todo!()
}

/// Carries each unit of a two-unit sheet deliverable on its own tile to a land, then queues a cascade whose `intent` reworks `SHADE_SHEET` alone.
fn sheet_cascade(story: &Story) -> Host<'_> {
    todo!()
}

#[test]
fn a_cascades_reworks_stay_within_each_tasks_own_units() {
    todo!()
}

#[test]
fn a_hand_edit_no_layer_carries_back_lands_with_its_row_in_one_rows_commit() {
    todo!()
}

// A row whose text holds the language's mark sign and a cited path reads back unchanged from the rows file, save after save, and from the engine's saved state; a line with no teller cell is in no known form.
#[test]
fn a_row_reads_back_unchanged_from_the_rows_file_and_the_saved_state() {
    todo!()
}

#[test]
fn a_cascade_a_persons_carry_back_set_off_waits_on_its_blast_until_a_person_continues_it() {
    todo!()
}

#[test]
fn a_landed_change_is_undone_as_the_jobs_own_revert() {
    todo!()
}

#[test]
fn an_override_of_a_landed_commit_runs_its_edit_again_or_names_what_to_undo() {
    todo!()
}

#[test]
fn submit_check_timeout_sticks_task_instead_of_accepting() {
    todo!()
}

#[test]
fn a_workers_own_run_with_no_verdict_does_not_answer_the_engines_later_ask() {
    todo!()
}

#[test]
fn each_asked_check_on_a_task_gets_its_own_no_verdict_retry() {
    todo!()
}

#[test]
fn submit_check_failing_outside_grant_blocks_and_grows_owning_deliverable_then_sticks_on_repeat() {
    todo!()
}

#[test]
fn blast_cascade_skips_preexisting_not_carried_units() {
    todo!()
}

#[test]
fn direct_fair_edit_skips_preexisting_not_carried_units() {
    todo!()
}

#[test]
fn settle_keeps_heard_results_across_restart_and_runs_only_missing_checks() {
    todo!()
}

/// Fixture for `look::tests`, keeping its scratch directory alive until dropped.
pub(crate) struct ReadFixture {
    _dir: fair_os::Scratch,
    pub(crate) carrying: Carrying,
    pub(crate) engine: Engine,
    pub(crate) repo: Repository,
    pub(crate) checks: Checks,
    pub(crate) head: ViewCommit,
}

/// Fixture for `look::tests`: an empty `Carrying` over a fresh story repo.
pub(crate) fn read_fixture() -> ReadFixture {
    todo!()
}

/// Fixture for `look::tests`: a `Carrying` with an active running change and a working task.
pub(crate) fn running_read_fixture() -> (ReadFixture, TaskId) {
    todo!()
}

/// Measures the incremental saved bytes after a wake on a project with `count` note deliverables.
fn wake_save_bytes(count: usize) -> usize {
    todo!()
}

#[test]
fn wake_save_bytes_grow_at_most_linearly_from_4_to_32_deliverables() {
    todo!()
}

#[test]
fn move_started_after_finish_resumes_cleanly_by_the_one_ended_flag() {
    todo!()
}

#[test]
fn reviews_share_the_engines_room_and_the_supervisor_takes_none() {
    todo!()
}

/// Hands back every working task in the current change, writing its granted file for `sheet` tasks and `story.file_of` for other tasks.
fn finish_change(host: &mut Host<'_>, text: &str) {
    todo!()
}

/// Runs a wake on one `note` deliverable in a project with `count` untouched `draft` deliverables and `count` `sheet` units/tiles (after `count - 1` `sheet` tasks have already closed), returning `[work_reads, tile_walks, task_walks]` for that single wake + step + judge + schedule cycle.
fn wake_change_cost(count: usize) -> [usize; 3] {
    todo!()
}

/// Runs a one-node design edit on a `sheet` deliverable holding `count` nodes (one unit and one tile per node), returning `[work_reads, task_walks]` for `follow` + `plan` + `step` + `hand` + `land`.
fn sheet_edit_cost(count: usize) -> [usize; 2] {
    todo!()
}

#[test]
fn small_change_cost_stays_constant_as_untouched_units_and_tasks_grow() {
    todo!()
}

#[test]
fn works_before_reads_the_edits_start_once_across_follow_back_and_carry() {
    todo!()
}

#[test]
fn an_accepted_task_records_its_units_from_the_work_at_its_input_when_the_plan_moves() {
    todo!()
}

/// A task stuck twice on different reasons: only the second stuck fact opens the decision, which holds `why`.
fn only_the_last_stuck_fact_opens_the_decision(
    host: &Host<'_>,
    why: &fair_base::SaidFailure<FindingCites>,
) {
    todo!()
}

/// A summary worker ends after writing part of the summary.
fn stuck_with_saved_edits(story: &Story) -> (Host<'_>, TaskId) {
    todo!()
}

#[test]
fn only_a_person_can_start_over_and_discard_saved_edits() {
    todo!()
}

#[test]
fn retry_keeps_saved_edits_even_after_a_failed_launch() {
    todo!()
}

#[test]
fn reopening_a_saved_state_with_a_handed_result_does_not_restart_its_worker() {
    todo!()
}

#[test]
fn a_judge_of_a_handed_task_whose_seat_closed_runs_on_the_free_lane() {
    todo!()
}

/// Three nested `DirDrafts` deliverables (`out`, `out/mid`, `out/mid/leaf`) that can overlap on shared paths.
fn nested_drafts_story() -> Story {
    todo!()
}

/// Starts a fresh host on `story` with `cap` parallel worker seats.
fn start_with_cap(story: &Story, cap: usize) -> Host<'_> {
    todo!()
}

#[test]
fn a_restart_preserves_accept_order_for_overlap_rows_and_record_owners() {
    todo!()
}

#[test]
fn a_carry_back_of_a_hand_edited_output_fills_cascade_intent_and_fires_reworks() {
    todo!()
}

#[test]
fn a_lost_tie_opens_exactly_one_row_not_both_lost_row_and_ties_gone() {
    todo!()
}

#[test]
fn carry_back_worker_writing_ties_or_settings_refuses_naming_table_not_kept_folder() {
    todo!()
}

#[test]
fn a_page_whose_path_is_left_out_is_not_removed_at_land() {
    todo!()
}

#[test]
fn an_outline_edited_by_hand_on_a_moved_tip_stands_after_the_land() {
    todo!()
}

#[test]
fn a_waiting_tasks_reads_after_a_wake_equal_a_fresh_plan_over_the_wakes_revision() {
    todo!()
}

#[test]
fn a_report_for_a_task_whose_run_is_gone_does_not_tell_closes() {
    todo!()
}

#[test]
fn finishing_a_worker_with_a_departure_on_an_uncarried_edit_carries_it_on_the_decision() {
    todo!()
}

#[test]
fn an_override_with_no_commit_while_no_edit_is_under_way_is_refused() {
    todo!()
}

#[test]
fn a_carry_back_that_changes_no_design_file_updates_the_outputs_blob_in_the_record() {
    todo!()
}

#[test]
fn a_task_check_that_gives_unheard_no_verdict_sticks_the_task_instead_of_looping() {
    todo!()
}

#[test]
fn a_declared_check_the_worker_never_ran_is_owed_at_submit_and_sends_back_when_failing() {
    todo!()
}

#[test]
fn an_import_task_skips_submit_checks_even_when_failing() {
    todo!()
}

#[test]
fn an_adoption_records_fileless_upstream_units_and_real_input_hashes_so_a_one_constant_edit_stays_bounded()
 {
     todo!()
 }

#[test]
fn a_refused_or_stale_decide_returns_refusal_and_records_no_choice() {
    todo!()
}

#[test]
fn a_restore_dropping_an_unresolved_tile_preserves_remaining_task_tiles() {
    todo!()
}

/// A pass holds no carry behind its batches over other deliverables: a tip that owes the carry of an output no carry wrote carries it before the pass's batch over the imported note, and the pass reads the tip again and goes on once the carry lands.
#[test]
fn a_pass_yields_to_the_carry_a_tip_owes_and_goes_on_after_it() {
    todo!()
}

#[test]
fn a_pass_chunks_more_than_four_batches_across_changes() {
    todo!()
}

#[test]
fn an_unlaunched_reader_drops_reading_without_pausing_or_looping() {
    todo!()
}

#[test]
fn a_zero_edit_relaunch_refreshes_onto_accepted_tip_instead_of_stale_input() {
    todo!()
}

#[test]
fn a_root_declared_check_targeting_deliverable_path_is_owed_at_submit_and_refuses_failing_code() {
    todo!()
}

#[test]
fn fresh_restore_skips_preexisting_behind_deliverables() {
    todo!()
}

#[test]
fn resume_clears_only_a_dropped_readings_spent_look() {
    todo!()
}

#[test]
fn relaunch_reading_leaves_free_slot_unmoved_and_ended_reader_keeps_returned_reading() {
    todo!()
}

#[test]
fn saved_task_state_without_new_bound_counts_still_loads() {
    todo!()
}

mod reloc_target {
    use std::collections::{BTreeMap, BTreeSet};

    use fair_base::{InDeliverable, Name, NodeKey, PartKey, RepoDir, RepoEntry, Tier};
    use fair_lang::{CodeFolder, Covering, DeliverableOf, KindDecl, KindName, LayerName};
    use fair_layer::{
        AnyKind, AtLanding, BriefText, Direction, LandOver, Layer, LayerError, LayerFacts, Over,
        PartRead, ResultWakes, RunsTasks, Steps, Target, TargetKind, TaskOver, TaskWhy, UnitKey,
        Units, Writing,
    };
    use fair_ties::{CodeRole, TieRole};

    static RELOC_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "reloc"),
        about: "three-layer test target modeling module_map -> skeleton -> bodies",
        fields: &[],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    #[derive(Clone)]
    struct RelocShape {
        folder: RepoDir,
        tree: RepoDir,
        nodes: Vec<NodeKey>,
        placed: BTreeMap<InDeliverable, Vec<NodeKey>>,
    }

    impl RelocShape {
        fn of(
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<Self, LayerError> {
            todo!()
        }
    }

    struct MapLayer(LayerFacts);
    impl Layer for MapLayer {
        type Shape = RelocShape;
        type Form = CodeFolder;
        type Rule = Covering;
        fn facts(&self) -> &LayerFacts {
            todo!()
        }
        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<RelocShape, LayerError> {
            todo!()
        }
        fn units(&self, _: &Over<'_>, shape: &RelocShape, units: &mut Units) {
            todo!()
        }
        fn steps(&self, d: Direction) -> Steps<'_, RelocShape> {
            todo!()
        }
        fn brief(&self, task: &TaskOver<'_, RelocShape>) -> Result<BriefText, LayerError> {
            todo!()
        }
        fn at_land(
            &self,
            land: &LandOver<'_, RelocShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            todo!()
        }
        fn tasks(&self) -> Option<&dyn RunsTasks<RelocShape>> {
            todo!()
        }
    }
    impl RunsTasks<RelocShape> for MapLayer {}

    struct SkelLayer(LayerFacts);
    impl Layer for SkelLayer {
        type Shape = RelocShape;
        type Form = CodeFolder;
        type Rule = Covering;
        fn facts(&self) -> &LayerFacts {
            todo!()
        }
        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<RelocShape, LayerError> {
            todo!()
        }
        fn units(&self, _: &Over<'_>, shape: &RelocShape, units: &mut Units) {
            todo!()
        }
        fn steps(&self, d: Direction) -> Steps<'_, RelocShape> {
            todo!()
        }
        fn brief(&self, task: &TaskOver<'_, RelocShape>) -> Result<BriefText, LayerError> {
            todo!()
        }
        fn at_land(
            &self,
            land: &LandOver<'_, RelocShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            todo!()
        }
        fn tasks(&self) -> Option<&dyn RunsTasks<RelocShape>> {
            todo!()
        }
    }
    impl RunsTasks<RelocShape> for SkelLayer {}

    struct BodyLayer(LayerFacts);
    impl Layer for BodyLayer {
        type Shape = RelocShape;
        type Form = CodeFolder;
        type Rule = Covering;
        fn facts(&self) -> &LayerFacts {
            todo!()
        }
        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<RelocShape, LayerError> {
            todo!()
        }
        fn units(&self, _: &Over<'_>, shape: &RelocShape, units: &mut Units) {
            todo!()
        }
        fn steps(&self, d: Direction) -> Steps<'_, RelocShape> {
            todo!()
        }
        fn brief(&self, task: &TaskOver<'_, RelocShape>) -> Result<BriefText, LayerError> {
            todo!()
        }
        fn at_land(
            &self,
            land: &LandOver<'_, RelocShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            todo!()
        }
        fn tasks(&self) -> Option<&dyn RunsTasks<RelocShape>> {
            todo!()
        }
    }
    impl RunsTasks<RelocShape> for BodyLayer {}

    pub(super) struct RelocTarget;
    impl Target for RelocTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    pub(super) fn places_tie(node: &str, file: &str) -> fair_project::StatedTie {
        todo!()
    }
}

#[test]
fn skeleton_places_relocation_wakes_bodies_with_zero_module_map_cycle() {
    todo!()
}

/// Minimal single-layer multi-tile target (`room = 1`, `takes_findings = true`) for exercising
/// cross-tile `SeamNeeded` (`ReportKind::CONCRETE_EDIT_NEEDED`) park-and-wake, cycle detection,
/// and `UPSTREAM_BLOCKS` bounding without requiring shell checks or compile errors.
mod seam_target {
    use fair_base::{InDeliverable, Name, NodeKey, PartKey, RepoDir, RepoEntry, Tier};
    use fair_lang::{CodeFolder, Covering, DeliverableOf, KindDecl, KindName, LayerName};
    use fair_layer::{
        AnyKind, AtLanding, BriefText, Direction, LandOver, Layer, LayerError, LayerFacts, Over,
        PartRead, ResultWakes, RunsTasks, Steps, Target, TargetKind, TaskOver, UnitKey, Units,
        Writing,
    };

    use std::collections::{BTreeMap, BTreeSet};

    static SEAM_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "seam"),
        about: "multi-tile deliverable for cross-tile seam negotiation stories",
        fields: &[],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    struct SeamShape {
        folder: RepoDir,
        files: Vec<(InDeliverable, NodeKey)>,
    }

    impl SeamShape {
        fn of(over: &Over<'_>, own: DeliverableOf<'_, CodeFolder, Covering>) -> SeamShape {
            todo!()
        }
    }

    struct SeamLayer {
        facts: LayerFacts,
        c_grants_a: bool,
    }

    impl SeamLayer {
        fn new(facts: LayerFacts) -> Self {
            todo!()
        }
    }

    impl Layer for SeamLayer {
        type Shape = SeamShape;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            todo!()
        }

        fn units(&self, over: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            todo!()
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            todo!()
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn accept(
            &self,
            _task: &TaskOver<'_, SeamShape>,
            offered: &fair_layer::Offered<'_>,
            out: &mut Writing<'_, fair_layer::Accepting>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            todo!()
        }
    }

    impl RunsTasks<SeamShape> for SeamLayer {
        fn order(
            &self,
            over: &Over<'_>,
            shape: &SeamShape,
            facts: &fair_layer::OrderFacts<'_>,
        ) -> Result<BTreeMap<UnitKey, fair_layer::Reads>, LayerError> {
            todo!()
        }
    }

    struct CrossLayer {
        facts: LayerFacts,
        dir: &'static str,
        node_name: &'static str,
    }

    impl Layer for CrossLayer {
        type Shape = SeamShape;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            todo!()
        }

        fn units(&self, _: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            todo!()
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            todo!()
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            todo!()
        }
    }

    impl RunsTasks<SeamShape> for CrossLayer {}

    pub(super) struct CrossLayerTarget;

    impl Target for CrossLayerTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    pub(super) struct SeamTarget;

    impl Target for SeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    pub(super) struct CheckedSeamTarget;

    impl Target for CheckedSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    /// Bodies over a crate cut into tiles of `room` files that each task writes whole, with the crate's compile check.
    pub(super) struct CompiledTilesSeamTarget {
        pub(super) room: usize,
    }

    impl Target for CompiledTilesSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    pub(super) struct ExtraGrantSeamTarget;

    impl Target for ExtraGrantSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    pub(super) struct KeptMultiUnitSeamTarget;

    impl KeptMultiUnitSeamTarget {
        fn build_kinds(runs_compile: bool) -> Vec<AnyKind> {
            todo!()
        }
    }

    impl Target for KeptMultiUnitSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    pub(super) struct KeptCompileSeamTarget;

    impl Target for KeptCompileSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    struct OrderedSeamLayer {
        facts: LayerFacts,
        wait_on_skeleton: bool,
        reads_design: bool,
    }

    impl Layer for OrderedSeamLayer {
        type Shape = SeamShape;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            todo!()
        }

        fn units(&self, over: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            todo!()
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            todo!()
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            todo!()
        }
    }

    impl RunsTasks<SeamShape> for OrderedSeamLayer {
        fn order(
            &self,
            over: &Over<'_>,
            shape: &SeamShape,
            facts: &fair_layer::OrderFacts<'_>,
        ) -> Result<BTreeMap<UnitKey, fair_layer::Reads>, LayerError> {
            todo!()
        }
    }

    pub(super) struct OrderedSkeletonBodiesTarget;

    impl Target for OrderedSkeletonBodiesTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }

    static SUITE_KIND: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "suite"),
        about: "a test suite written into another kind's crate, as the verify target's adapters",
        fields: &[],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    /// The one unit of a suite: it writes `pkg/tests/`, as the adapters layer writes the tests of
    /// the crate it checks, while the `seam` kind's bodies write each `pkg/src/<node>.rs`.
    struct SuiteLayer(LayerFacts);

    impl Layer for SuiteLayer {
        type Shape = SeamShape;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            todo!()
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            todo!()
        }

        fn units(&self, _: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            todo!()
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            todo!()
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            todo!()
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            todo!()
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            todo!()
        }
    }

    impl RunsTasks<SeamShape> for SuiteLayer {}

    /// The `seam` kind's bodies beside a `suite` kind whose one unit writes the crate's `tests/`.
    pub(super) struct SuiteOverBodiesTarget;

    impl Target for SuiteOverBodiesTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            todo!()
        }
    }
}

fn seam_report(
    path: &str,
    text: &str,
    suggested: &str,
) -> fair_project::Report<fair_propagate::RowId> {
    todo!()
}

fn seam_report_for(
    path: &str,
    text: &str,
    suggested: &str,
    targets: &[&str],
) -> fair_project::Report<fair_propagate::RowId> {
    todo!()
}

fn read_text(snap: &fair_project::Snapshot<'_>, path: &RepoPath) -> Option<String> {
    todo!()
}

fn landed_row_texts(story: &Story) -> Vec<String> {
    todo!()
}

fn report_seam(host: &mut Host<'_>, task: TaskId, path: &str, text: &str, suggested: &str) {
    todo!()
}

fn report_seam_for(
    host: &mut Host<'_>,
    task: TaskId,
    path: &str,
    text: &str,
    suggested: &str,
    targets: &[&str],
) {
    todo!()
}

fn working_for_path(host: &Host<'_>, target: &str) -> TaskStart {
    todo!()
}

fn verify_seam_needed_open_owner() {
    todo!()
}

fn verify_seam_needed_settled_owner() {
    todo!()
}

#[test]
fn a_suites_finding_on_a_body_it_may_not_change_wakes_the_body_and_keeps_its_test() {
    todo!()
}

#[test]
fn kept_edits_come_back_over_a_landing_and_name_each_file_both_changed() {
    todo!()
}

#[test]
fn cross_tile_seam_needed_parks_requester_wakes_owner_and_resumes_cleanly() {
    todo!()
}

fn report_kept_seam_findings(
    host: &mut Host<'_>,
    tile_c: TaskId,
    deliv: fair_base::NodeKey,
    kept_a: &RepoPath,
) {
    todo!()
}

fn assert_reopened_kept_tile(host: &Host<'_>, story: &Story, reopened: TaskId) {
    todo!()
}

#[test]
fn states_in_kept_seam_finding_wakes_all_cited_units_on_settled_sibling_tile() {
    todo!()
}

fn report_cross_deliverable_noise(
    host: &mut Host<'_>,
    tile_other: TaskId,
    other_deliv: fair_base::NodeKey,
    other_kept_a: &RepoPath,
) {
    todo!()
}

fn assert_resumed_kept_sibling_brief(resumed_brief: &str) {
    todo!()
}

fn kept_sibling_story() -> Story {
    todo!()
}

#[test]
fn states_in_kept_reported_seam_finding_reaches_waiting_sibling_brief() {
    todo!()
}

#[test]
fn rows_of_dedups_matching_targets_and_ignores_paths_in_prose() {
    todo!()
}

fn verify_direct_seam_to_a_waiting_owner() {
    todo!()
}

fn verify_transitive_seam_to_a_waiting_owner() {
    todo!()
}

/// A seam asked of a tile that already waits on the asker, directly or through tasks between, blocks nothing: the asker's result holds, and the owner reads the row when its turn comes.
#[test]
fn a_seam_asked_of_a_tile_that_waits_on_the_asker_blocks_nothing_and_its_row_reaches_the_owner() {
    todo!()
}

/// Each module of the crate the replayed job carried, in the order its bodies tiles hold them, with the modules its skeleton's imports read.
const REPLAYED_MODULES: [(&str, &[&str]); 10] = [
    ("at", &["follow", "ties", "code", "declared"]),
    ("codes", &[]),
    ("declared", &["table"]),
    ("follow", &["code", "ties", "declared"]),
    ("code", &["role", "declared"]),
    (
        "editing",
        &["code", "table", "ties", "at", "follow", "declared"],
    ),
    ("merge", &["table", "ties"]),
    ("role", &[]),
    ("table", &["ties", "code", "merge", "role", "follow"]),
    (
        "ties",
        &["code", "editing", "merge", "role", "table", "follow"],
    ),
];

/// The replayed reader's finding on the owner's file, as the job raised it.
const REPLAYED_FINDING: &str = "src/ties/table.rs and src/ties.rs build and read a Tie's Link (Tie::code, Tie::verifies, Tie::of, make_node_tie, key_target_of, tie_deliverable, file, item, node_code_at, design_notes, table_pages_of, row_code_target_in), and src/ties/code.rs keeps LinkShape and the field of Link private to its module, so the parent module cannot name them. I wrote those bodies against the shapes in the skeleton and reverted my own visibility edit since code.rs is outside this task's grant.";

/// The edit the replayed finding suggests.
const REPLAYED_SUGGESTED: &str = "In src/ties/code.rs make `enum LinkShape` `pub(crate) enum LinkShape` (variants Code { role: CodeRole, at: CodeAt }, Page { page: NodeKey, heading: Cell }, Verifies { at: CodeAt }, NoCode { deliverable: Option<NodeKey> }, unchanged) and Link's field `pub struct Link(pub(crate) LinkShape);`. Nothing else in code.rs changes.";

/// The replayed crate's compile check: it fails in the reader's files, as the job's did, until the owner's file makes `Link`'s shape crate-visible.
fn replayed_compile(run: &fair_os::Run) -> End {
    todo!()
}

/// A story over the crate `modules` lay out, each module's skeleton reading the modules named beside it, whose bodies tiles hold `room` files each and whose compile check is [`replayed_compile`].
fn compiled_tiles_story(modules: &[(&str, &[&str])], room: usize) -> Story {
    todo!()
}

/// Hands back each working task's result until none works, each writing `// done` over the first file of its grant but `code.rs`; each holds.
fn finish_compiled_tiles(story: &Story, host: &mut Host<'_>) {
    todo!()
}

/// A replay of a bodies job whose reader needed an edit in a file of the owner's tile, which waits on the reader. Its plan cut the crate into two tiles whose files read each other's types, so the tile of `code.rs` waits on the tile of `table.rs`; that reader files a `concrete edit needed` finding on `code.rs` and hands back files that compile only once `code.rs` makes `Link`'s shape crate-visible. The reader parks on its kept edits, a task of the owner's tile writes `code.rs` ahead of it with the finding in its brief, the reader then lands, and the change lands.
#[test]
fn a_reader_whose_check_needs_an_edit_in_a_waiting_owners_file_gets_it_within_the_change() {
    todo!()
}

/// A waiting owner task that holds only the file a reader asks an edit of runs ahead of the reader whole, and no task is added.
#[test]
fn a_waiting_owner_task_that_holds_only_the_asked_file_runs_ahead_of_the_reader_whole() {
    todo!()
}

/// The reader of `table.rs` files the replayed finding on `code.rs`, whose owner waits on it, and hands back what it may write of `table.rs` and `ties.rs`, which compile only once `code.rs` makes `Link`'s shape crate-visible: it parks on its kept edits, a task that writes `code.rs` runs ahead of it with the finding in its brief, and the reader then lands on its kept edits. Gives the task that ran ahead.
fn reader_lands_after_the_owners_edit(story: &Story, host: &mut Host<'_>) -> TaskId {
    todo!()
}

#[test]
fn a_task_parked_again_with_nothing_new_still_holds_its_kept_edits() {
    todo!()
}

/// Retries the one stuck task of `host` from its saved edits: whether its next worker starts from kept edits, and the summary it starts with.
fn retried_from_saved_edits(host: &mut Host<'_>, story: &Story) -> (bool, Option<String>) {
    todo!()
}

#[test]
fn a_handed_result_whose_check_the_machine_loses_twice_is_kept_for_a_retry() {
    todo!()
}

#[test]
fn a_handed_result_whose_judge_read_fails_twice_is_kept_for_a_retry() {
    todo!()
}

#[test]
fn a_chosen_review_of_a_running_change_leaves_the_next_range_where_it_was() {
    todo!()
}

#[test]
fn a_reader_refused_room_opens_once_the_review_ends() {
    todo!()
}

#[test]
fn a_run_whose_input_git_lost_is_owed_again() {
    todo!()
}

#[test]
fn a_change_whose_land_runs_is_not_set_aside() {
    todo!()
}

/// In the person's own session, a later change whose last tile keeps the only seat still starts its first task.
#[test]
fn a_session_of_one_seat_starts_the_next_change() {
    todo!()
}

#[test]
fn an_answer_that_unsettles_the_tip_drops_the_settle_commit_owed_before_it() {
    todo!()
}

#[test]
fn a_build_read_before_a_finish_lands_nothing_after_it() {
    todo!()
}

#[test]
fn a_build_that_changes_nothing_leaves_a_refused_land_refused() {
    todo!()
}

#[test]
fn cross_tile_reblock_cap_bounds_negotiation() {
    todo!()
}

#[test]
fn cross_tile_settled_owner_structural_cycle_sticks_with_zero_orphans() {
    todo!()
}

#[test]
fn cross_tile_settled_owner_structural_cycle_with_passing_edits_lands_first_and_wakes_owner_after()
{
    todo!()
}

#[test]
fn consumed_sibling_seam_row_waits_for_all_open_same_stage_owners() {
    todo!()
}

#[test]
fn open_reporter_seam_row_is_not_dropped_when_parallel_sibling_accepts_first() {
    todo!()
}

#[test]
fn same_place_mixed_then_pure_seam_reports_do_not_drop_mixed_row_on_accept() {
    todo!()
}

#[test]
fn states_in_kept_sibling_seam_clears_pure_same_stage_row_and_retains_external_target() {
    todo!()
}

#[test]
fn cross_tile_settled_owner_structural_cycle_with_failing_edits_sends_back_with_cycle_and_recovers()
{
    todo!()
}

#[test]
fn cross_tile_settled_owner_structural_cycle_relaunched_on_kept_edits_lands_and_wakes_owner() {
    todo!()
}

#[test]
fn same_deliverable_cross_layer_finding_routes_via_finding_growth_not_seam_block() {
    todo!()
}

#[test]
fn skeleton_own_path_finding_clears_when_downstream_bodies_accepts() {
    todo!()
}

#[test]
fn mixed_waiting_and_blocking_sibling_seams_preserve_waiting_row_across_park() {
    todo!()
}

#[test]
fn parallel_cross_layer_pre_report_accept_does_not_clear_pending_finding() {
    todo!()
}

#[test]
fn incremental_follow_skeleton_finding_clears_when_growth_woken_bodies_accepts() {
    todo!()
}

#[test]
fn mixed_waiting_and_blocking_sibling_seams_sharing_row_id_preserve_waiting_row() {
    todo!()
}

#[test]
fn single_row_citing_waiting_and_blocking_siblings_notifies_both_without_reblock_loop() {
    todo!()
}

#[test]
fn extra_grant_accept_does_not_clear_sibling_pending_seam_row() {
    todo!()
}

#[test]
fn cyclic_unowned_check_failure_defers_to_downstream_sibling_and_passes_diagnostics() {
    todo!()
}

#[test]
fn cyclic_unowned_check_failure_with_uncovered_path_sticks() {
    todo!()
}

#[test]
fn cyclic_unowned_check_deferral_caps_at_upstream_blocks_without_looping() {
    todo!()
}

/// Replay real reports through the worker protocol. Check file routing against a
/// scratch tree, without interpreting paths from prose or writing historical files.
#[test]
#[ignore = "scripts/replay-toolbox supplies captured worker requests"]
fn replay_worker_findings() {
    todo!()
}
