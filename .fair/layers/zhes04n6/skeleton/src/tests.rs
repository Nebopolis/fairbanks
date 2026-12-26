//! A project in a repository against real git in temporary repositories:
//! adopt in each layout, land a change, read a begun land back after a
//! restart, check a design at a revision, store a read's objects and remove
//! their directory, and refuse a writer without the claim.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::ProjectCommit;
use crate::layouts::Layout;
use crate::{
    Cause, Claim, DesignAtFinish, DesignEnded, DesignFinished, DesignOutcome, Diff, EnvMark,
    FileMode, Folder, GitCaller, Identity, JournalEntry, JournalStep, LandKey, LandRun, Landing,
    LiftKinds, LiftReach, LiftScope, Lined as _, Machine, Mode, MovedLand, NewMessage, Opening,
    ProjectError, ProjectFailed, ProjectRefused, ReadCommit, Repository, TookAs, TreeFile,
    ViewCommit,
};
use fair_base::{
    BlobId, BranchName, CommitId, Fails as _, Failure, Files, FilesAs as _, Plainly, RepoDir,
    RepoPath, RuntimeDir, TextFile,
};
use fair_form::{Format as _, Printout, Whole};
use fair_os::{Disk, Processes, Run as Bounded, Runner as _, WholeFile as _};

/// Runs git in `dir` as a person would, and gives what it printed.
fn git(dir: &Path, args: &[&str]) -> String {
    todo!()
}

/// Unpacks a test landing verdict in one exhaustive match.
fn landing_end(landing: Landing<MovedLand>) -> Result<MovedLand, Box<crate::Refusal>> {
    todo!()
}

/// Asserts that `run` landed as `expected`.
fn assert_run_landed(run: LandRun, expected: &MovedLand) {
    todo!()
}

/// The view a native land of `commit` gives, which is its own commit.
fn viewed(commit: &ReadCommit) -> ViewCommit {
    todo!()
}

/// The land of the change keyed `name` that moved the branch to `landed` from `onto`.
fn moved(name: &str, landed: &ViewCommit, onto: &ViewCommit) -> MovedLand {
    todo!()
}

/// The text of the file at `path`.
fn read(path: &Path) -> String {
    todo!()
}

/// The text of the file at `path` of `files`, none where there is none.
fn text_at(files: &dyn Files, path: &RepoPath) -> Option<String> {
    todo!()
}

/// Whether git in `dir`, run as a person would, succeeds.
fn git_ok(dir: &Path, args: &[&str]) -> bool {
    todo!()
}

/// Writes `files` into the checkout at `dir`.
fn write(dir: &Path, files: &[(&str, &str)]) {
    todo!()
}

/// Writes `files` and commits them as a person.
fn commit(dir: &Path, files: &[(&str, &str)], message: &str) -> CommitId {
    todo!()
}

/// A repository on `main` with one commit of `files`.
fn repo(files: &[(&str, &str)]) -> fair_os::Scratch {
    todo!()
}

/// The language loaded over the language's test kinds and the project's codes, and git access for these tests.
fn opening() -> Opening {
    todo!()
}

/// Git access for these tests.
fn caller() -> GitCaller {
    todo!()
}

/// A caller's reason to land: the one these tests land for.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::Variants)]
#[variants(spelled(what = "reason"))]
enum Why {
    Run,
}
use Why::Run;

fn path(text: &str) -> RepoPath {
    todo!()
}

/// A change as a caller numbers it, `c1`.
#[derive(Clone, Copy, fair_base::Numbered)]
#[numbered(prefix = "c", what = "change")]
struct Change(u64);

fn key(text: &str) -> LandKey {
    todo!()
}

/// A file of `blob`.
fn file(blob: BlobId) -> TreeFile {
    todo!()
}

/// A commit of `onto`'s files with `changes` over them, landed for the reason [`Run`].
fn built(repo: &Repository, onto: &ProjectCommit<impl crate::Whole>, changes: &Diff) -> ReadCommit {
    todo!()
}

/// A change of `a.txt` built on `onto`, landed for the reason [`Run`].
fn change(repo: &Repository, onto: &ProjectCommit<impl crate::Whole>, text: &str) -> ReadCommit {
    todo!()
}

#[test]
fn a_land_moves_the_job_branch_and_the_journal_names_it() {
    todo!()
}

#[test]
fn a_land_that_moved_the_branch_is_read_back_after_a_restart_and_one_that_did_not_is_forgotten() {
    todo!()
}

#[test]
fn a_tooled_land_that_moved_both_branches_is_read_back_after_a_restart_and_one_that_did_not_is_forgotten()
 {
     todo!()
 }

/// Runs a land of `commit` from `onto` on `work` as the change `c1`, or reads it back.
fn run_c1(repo: &Repository, claim: &Claim, find: bool, of: (&ReadCommit, &ViewCommit)) -> LandRun {
    todo!()
}

#[test]
fn a_land_whose_host_ended_between_its_refs_is_read_back_as_landed_with_the_rest_moved() {
    todo!()
}

/// A change built on the read commit `onto` that writes `code` to `a.txt` and `design` to the project's root file.
fn tooled_change(
    repo: &Repository,
    onto: &ProjectCommit<impl crate::Whole>,
    code: &str,
    design: &str,
) -> ReadCommit {
    todo!()
}

/// What a repository stores: its refs, its object files and its local exclude file.
fn stored(dir: &Path) -> (String, Vec<std::path::PathBuf>, String) {
    todo!()
}

/// A command that compares with the design at the fork says why it cannot, and does not fail.
#[test]
fn a_fork_whose_design_does_not_read_is_no_base() {
    todo!()
}

#[test]
fn a_hostless_open_of_a_tooled_checkout_and_a_read_through_a_worktree_write_nothing() {
    todo!()
}

#[test]
fn a_read_leaves_no_object_directory_once_a_writer_stores_its_objects() {
    todo!()
}

#[test]
fn a_writer_needs_the_claim_on_its_own_checkout() {
    todo!()
}

/// A project file that declares two checks, one of them under the design check's name.
const PROJECT: &str = "# fair 1.0\ndeliver.check design { program = \"cargo\", args = [\"test\"] }\ndeliver.check test { program = \"cargo\", args = [\"test\", \"--workspace\"] }\n";

/// The tool's settings, with a model of a layer of the language's test kinds.
const SETTINGS: &str = "[models]\nskeleton = \"sonnet\"\n";

#[test]
fn a_design_checks_at_a_revision_with_its_settings_its_checks_and_its_ties() {
    todo!()
}

#[test]
fn ties_rows_of_a_deliverable_whose_via_line_fails_rest_on_that_error_alone() {
    todo!()
}

#[test]
fn ties_rows_of_a_deliverable_left_out_for_its_path_rest_on_the_path_error_alone() {
    todo!()
}

/// A commit on `onto` of `files`, then one of the ids rows its design lacks.
fn keyed(
    repo: &Repository,
    onto: &ProjectCommit<impl crate::Whole>,
    files: &[(&str, &str)],
) -> ReadCommit {
    todo!()
}

#[test]
fn a_three_way_merge_keeps_the_keys_both_sides_minted_where_git_conflicts_on_their_rows() {
    todo!()
}

#[test]
fn a_design_is_read_once_whatever_tree_holds_its_files_and_again_once_they_change() {
    todo!()
}

#[test]
fn settings_that_name_a_layer_no_kind_gives_are_refused_at_their_line() {
    todo!()
}

#[test]
fn adopting_a_native_project_reads_its_design_at_head() {
    todo!()
}

#[test]
fn adopting_a_tooled_project_keeps_its_design_local_and_a_land_splits_code_from_design() {
    todo!()
}

/// A kind whose deliverables ship a folder ties name nothing of, derived from the parts of the design they cover.
static SUITE: fair_lang::KindDecl<fair_lang::PlainFolder, fair_lang::Covering> =
    fair_lang::KindDecl {
        name: fair_base::fixed!(fair_lang::KindName, "suite"),
        about: "a folder of files derived from the parts of the design it covers",
        fields: &[],
        scope: fair_lang::Covering,
        form: fair_lang::PlainFolder,
        codes: &[],
    };

/// The files that make the checkout at `dir` a tooled project whose design declares a suite on `suite/`.
fn write_suite_design(dir: &Path) {
    todo!()
}

/// The language over the suite kind alone, with git access for these tests.
fn suite_opening() -> Opening {
    todo!()
}

/// A tooled job started on `work` in a repository of `files`, whose design declares a suite on `suite/`.
fn suite_job(files: &[(&str, &str)]) -> (fair_os::Scratch, Repository, Claim) {
    todo!()
}

/// Lands `files` on `branch` as the change keyed `name`, built on HEAD's view; gives the view it landed as.
fn land_files(
    repo: &Repository,
    claim: &Claim,
    (branch, name): (&str, &str),
    files: &[(&str, &str)],
) -> ViewCommit {
    todo!()
}

/// The paths the commit `commit` changed, as git in `dir` lists them.
fn changed_in(dir: &Path, commit: &str) -> BTreeSet<String> {
    todo!()
}

#[test]
fn a_tooled_land_keeps_a_covering_folder_the_job_branch_does_not_hold_off_the_code_branch() {
    todo!()
}

#[test]
fn a_tooled_land_writes_a_covering_folder_the_job_branch_holds_a_file_of_as_an_output() {
    todo!()
}

#[test]
fn an_unmoved_tooled_land_brings_a_kept_folders_file_back() {
    todo!()
}

#[test]
fn a_finish_refuses_an_uncommitted_edit_in_a_kept_folder_unless_it_drops_the_design() {
    todo!()
}

#[test]
fn a_finish_merges_a_kept_folder_into_the_design_main_and_the_next_job_lays_it_off_its_branch() {
    todo!()
}

/// A repository whose checkout started once and whose job on `one`, in a worktree, landed `suite/one.spec`: the repository's folder, the folder of the worktree and of the merge's copies, and the job.
fn finishing_job() -> (fair_os::Scratch, fair_os::Scratch, (Claim, Repository)) {
    todo!()
}

#[test]
fn a_finish_never_drops_a_design_commit_made_after_it_was_decided() {
    todo!()
}

#[test]
fn a_finish_whose_merge_the_design_main_moved_on_from_counts_as_applied() {
    todo!()
}

#[test]
#[expect(clippy::too_many_lines, reason = "one story of three jobs")]
fn a_main_checkout_that_ran_a_code_only_job_keeps_another_jobs_design_when_a_third_finishes() {
    todo!()
}

#[test]
fn a_finish_takes_a_resolved_copy_of_the_ties_table_only_once_no_marker_line_is_left() {
    todo!()
}

#[test]
fn machine_settings_come_from_the_checkout_then_the_main_checkout_then_the_defaults() {
    todo!()
}

/// The language's test kinds of a crate and its workspace, which the lift declares folders of.
fn kinds() -> LiftKinds {
    todo!()
}

#[test]
fn a_lift_into_a_design_fmt_would_rewrite_refuses_until_it_is_normalized() {
    todo!()
}

#[test]
fn normalized_sorts_ties_and_lift_refuses_unsorted_ties_naming_file() {
    todo!()
}

#[test]
fn files_trait_object_from_code_files_is_send_and_sync() {
    todo!()
}

#[test]
fn folder_and_snapshot_write_files_return_next_revision_with_changes() {
    todo!()
}

/// No layer, so no outline.
struct NoOutlines;

impl crate::Outlines for NoOutlines {
    fn outlines(
        &self,
        _: &crate::Folder,
        _: &BTreeSet<fair_base::PartKey>,
    ) -> Result<Vec<fair_base::Outlined>, fair_lang::FindingWords> {
        todo!()
    }
}

#[test]
fn shape_with_no_scope_reads_the_whole_design_and_diff_review_and_trace_answer() {
    todo!()
}

#[test]
fn costs_list_each_budgeted_command_costliest_first() {
    todo!()
}

#[test]
fn folder_fmt_follows_unnamed_transitions_from_head_and_drops_deleted_nodes() {
    todo!()
}

#[test]
fn folder_fmt_gives_rows_in_doubt_away_only_where_no_file_names_them() {
    todo!()
}

#[test]
fn pinned_world_import_loads_world_contract_and_rejects_version_mismatch() {
    todo!()
}

#[test]
fn repository_open_loads_pinned_world_imports() {
    todo!()
}

/// The project findings of the design at `design`, one line each.
fn project_findings(design: &Path, open: &Opening) -> Vec<String> {
    todo!()
}

#[test]
fn an_import_that_does_not_stand_is_found_where_the_design_rests_on_it() {
    todo!()
}

#[test]
fn restore_paths_reverts_out_of_grant_files_and_keeps_in_grant_edits() {
    todo!()
}
