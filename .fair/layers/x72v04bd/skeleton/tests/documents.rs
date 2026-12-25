//! The document layer driven through the fake backend: the test writes each
//! section's prose into the worker's workspace and submits it, as a worker
//! would.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use common::{FakeBackend, Plain as _, Taken, TestHost};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use fair_agent::SessionId;
use fair_carry::{NoChange, Said};
use fair_os::Disk;
use fair_protocol::events::Fact;
use fair_protocol::{Caller, Service, calls};

const PROJECT: &str = "# fair 1.0\n";

/// The guide covers the folder `items`, whose nodes are not exported: a
/// section for the folder's own lines, then one for each of its sections.
const GUIDE: &str = "deliver.page guide { path = \"../docs/guide.md\", reach = internals, about = \"A guide for people who keep a list.\", covers = { items } }\n";

const PUB: &str = "# fair\nconst list_label: text = \"A short list of items.\"\n";

const ITEMS: &str = "# fair\nrecord item { title: text }\n\nsection limits\nconst max_items: int = 100\n\nsection stages\nenum item_state = open | done\n";

/// The states section of [`ITEMS`].
const STATES: &str = "\nsection stages\nenum item_state = open | done\n";

const PAGE: &str = "docs/guide.md";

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

    fn file(&self, path: &str) -> String {
        todo!()
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        todo!()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        todo!()
    }
}

/// The workers with a task, each with its workspace and whether it is the
/// document layer's.
fn busy(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> Vec<(SessionId, PathBuf, bool)> {
    todo!()
}

/// The document worker with a task, its workspace and its brief.
fn document_task(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
) -> (SessionId, PathBuf, String) {
    todo!()
}

/// Says no change is left, since only the document layer runs.
fn settle(repo: &Repo, backend: &FakeBackend, host: &TestHost) {
    todo!()
}

/// The page as a worker writes it, with the given text for the limits and
/// the states.
fn page(limits: &str, states: &str) -> String {
    todo!()
}

/// The page with its first wording.
fn first_page() -> String {
    todo!()
}

/// Writes the page into a workspace, as a worker does.
fn write_page(dir: &Path, text: &str) {
    todo!()
}

/// Declares the guide, and returns its document task.
fn guide_task(repo: &Repo, backend: &FakeBackend, host: &TestHost) -> (SessionId, PathBuf, String) {
    todo!()
}

/// Approves an open editorial polish critic task (`Editorial review of documentation`) with zero findings.
fn approve_editorial_critic(repo: &Repo, backend: &FakeBackend, host: &TestHost) {
    todo!()
}

/// Declares the guide and has its worker write `written`, then approves the default editorial polish pass.
fn land_guide(repo: &Repo, backend: &FakeBackend, host: &TestHost, written: &str) {
    todo!()
}

/// A page's path in the design is read from the design folder, though a worker that reads it from its file's own folder takes it as a path under the design folder.
#[test]
fn a_documents_brief_names_its_page_by_its_repository_path() {
    todo!()
}

/// A page whose path lies in a folder the host keeps, the shared folder or the design folder, is an error of the design check on its declaration, and the host plans it no task; the same page at the repository's top checks clean, and its task's page lands.
#[test]
fn a_page_whose_path_lies_in_a_kept_folder_is_a_finding_and_plans_nothing() {
    todo!()
}

/// A `deliver.verify` whose path lies in a folder the host keeps fails `check design` with a `deliver.path` finding naming the declaration and where a path may lie, and the host plans no task; the same declaration at the repository's top, or an ephemeral plain folder strictly under the host's own folder, checks clean.
#[test]
fn a_verify_deliverable_in_a_kept_folder_is_a_finding_and_plans_nothing() {
    todo!()
}

#[test]
fn a_document_is_written_by_section_and_an_edit_rewrites_only_its_section() {
    todo!()
}

#[test]
fn a_project_whose_crates_only_ties_read_runs_no_code_index() {
    todo!()
}

#[test]
fn a_one_line_page_edit_stales_its_section_alone() {
    todo!()
}

/// An upstream design edit's page lands with the edit as its cause, and an
/// undo of the change takes the page and its record back.
#[test]
fn an_upstream_edit_lands_its_page_with_its_cause_and_undo_takes_it_back() {
    todo!()
}

/// Has each worker of a folder's change write what its brief asks for: the plan `plan`, or each of `pages` the brief names.
fn write_folder(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    plan: &str,
    pages: &[(&str, &str)],
) {
    todo!()
}

/// A page a person keeps in a folder that a docs target writes stands through every land of the folder, and a page the target wrote goes once the plan leaves it out.
#[test]
fn a_persons_page_in_a_docs_folder_stands_and_a_page_the_plan_drops_goes() {
    todo!()
}

/// A project with the guide and the notes, which cover the limits; its
/// settings, the design's `meta/settings.toml`, make it tooled.
fn tooled_project() -> String {
    todo!()
}

/// A tooled job on a branch that tracks the `tracked` pages, with its design
/// laid beside them.
fn tooled_job(name: &str, backend: &FakeBackend, tracked: &[&str]) -> (Repo, TestHost) {
    todo!()
}

/// The one job design branch of a repository.
fn job_design(repo: &Repo) -> String {
    todo!()
}

/// A design edit plans a document task on the tracked page it reaches, and
/// leaves the one it does not reach as it was.
#[test]
fn a_design_edit_plans_no_document_task_on_a_tracked_page_it_does_not_reach() {
    todo!()
}

/// A person adds a node, their formatter mints its row into the checkout's
/// ids table and writes the file, and they commit the `.fair` file alone: the
/// job lands the row with the formatter's key, git refuses nothing, and the
/// edit is carried.
#[test]
fn a_tooled_jobs_ids_land_takes_the_row_a_formatter_minted_into_the_checkout() {
    todo!()
}

/// A page the job branch does not track is generated: it lands on the job's
/// design branch alone, and the exclude file hides it.
#[test]
fn a_generated_doc_stays_out_of_the_job_branch() {
    todo!()
}

/// A folder the design starts to keep local after the job opened, once a
/// land wrote it and the exclude file hides it, still yields a worker's new
/// file in it: the result holds the file, which lies outside the task's grant.
#[test]
fn a_workers_new_file_in_a_folder_the_design_keeps_local_since_the_job_opened_reaches_its_result() {
    todo!()
}

#[test]
fn a_design_file_that_does_not_read_plans_nothing_and_its_fix_carries_nothing() {
    todo!()
}

#[test]
fn a_set_aside_document_run_whose_doc_values_commits_removed_is_dropped_with_a_notice() {
    todo!()
}

#[test]
fn a_removed_doc_value_takes_its_page_and_its_page_rows_away() {
    todo!()
}

#[test]
fn a_removed_section_is_named_and_a_persons_own_section_is_not_told_to_go() {
    todo!()
}

#[test]
fn a_carry_back_that_removes_a_section_drops_its_carry_record_part() {
    todo!()
}

#[test]
fn a_rough_hand_edit_to_a_page_carries_back_and_the_page_is_written_again() {
    todo!()
}

#[test]
fn a_standing_cascade_opens_a_doc_behind_row_on_a_tracked_page_and_apply_updates_it() {
    todo!()
}

/// What `design render DIR NAMES --view doc` prints over the repository's design, with no host.
fn doc_view(repo: &Repo, names: &[&str]) -> String {
    todo!()
}

#[test]
fn the_doc_view_prints_the_outline_sections_a_land_writes() {
    todo!()
}

/// A machine whose one step breaks its `must` rule.
const LAMPS_BREAK: &str = "# fair\nenum power = off | `on`\nenum press = flip\nrecord lamp { power: power, lit: bool }\nmachine lamps over lamp.power on press initial off otherwise refuse\n  off on flip → `on`\n  `on` on flip → off\n  rule lit_when_on must when power = `on` then lit\n";

/// The same machine, whose step lights the lamp so its rule holds.
const LAMPS_HOLD: &str = "# fair\nenum power = off | `on`\nenum press = flip\nrecord lamp { power: power, lit: bool }\nmachine lamps over lamp.power on press initial off otherwise refuse\n  off on flip → `on` do light\n  `on` on flip → off\n  rule lit_when_on must when power = `on` then lit\neffect light writes lit\n  rule lights must then lit'\n";

/// The finding line the broken rule gives.
const BREAKS: &str = "error[steps.breaks]";

/// Declares the guide with its `findings` field.
fn show_findings(repo: &Repo) {
    todo!()
}

/// Has each document task that stands write the page as `text` says (approving editorial polish critics) and land.
fn carry_page(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) -> Vec<String> {
    todo!()
}

#[test]
fn a_page_shows_the_findings_of_its_nodes_until_the_rule_holds() {
    todo!()
}

#[test]
fn a_findings_run_writes_the_sections_that_hold_a_finding_alone() {
    todo!()
}

#[test]
fn a_page_without_findings_reads_no_check_results_and_owes_no_run() {
    todo!()
}

#[test]
fn a_finding_on_a_rule_with_no_ties_names_the_code_of_its_machine() {
    todo!()
}

#[test]
fn the_doc_view_in_a_linked_worktree_reads_a_submodule_it_does_not_hold() {
    todo!()
}

/// Returns the active task for a named layer (`doc_map` or `document`), its worktree, and its brief.
fn layer_task(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    layer: &str,
) -> Option<(SessionId, PathBuf, String)> {
    todo!()
}

#[test]
fn editorial_polish_critic_raises_finding_and_consolidator_rewrites_across_sections() {
    todo!()
}

fn handbook_plan_json(repo: &Repo) -> String {
    todo!()
}

/// Declares a multi-page folder deliverable (`docs/`), runs `doc_map` -> topic pages -> `README.md`
/// -> editorial polish, and returns once settled.
fn land_folder_handbook(repo: &Repo, backend: &FakeBackend, host: &TestHost) {
    todo!()
}

#[test]
fn folder_deliverable_runs_doc_map_then_topic_pages_then_readme_index_and_polish_end_to_end() {
    todo!()
}

#[test]
fn folder_deliverable_carry_back_routes_page_edit_follows_rename_and_updates_design() {
    todo!()
}

#[test]
fn free_natural_headings_with_stated_page_ties_survive_land_and_carry_back_end_to_end() {
    todo!()
}
