//! What fair-git sends to git and reads back, driven against real git in
//! temporary repositories.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![allow(
    clippy::disallowed_methods,
    reason = "these tests drive git access's writes, which no claim holds here"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_base::{
    BlobId, BranchName, CommitId, Fails as _, Failure, ObjectId, RepoDir, RepoPath, oid,
};
use fair_checkout::take_claim;
use fair_form::{Format as _, Whole};
use fair_git::{
    CheckoutFiles, Diff, EnvMark, FileEnding, FileMode, FileMove, Git, GitCaller, GitWriter,
    Identity, Labels, Land, Landing, MarkerLabel, Patch, PathRule, RefMove, RefName, RefStep,
    ReflogReason, Refusal, Rev, TreeFile,
};
use fair_os::{Disk, Processes, Run, Runner as _};

/// The caller these tests open repositories for.
fn caller() -> GitCaller {
    todo!()
}

/// The repository that holds `dir`, opened for a caller of these tests.
fn open(dir: &Path) -> Git {
    todo!()
}

/// The writer of the repository that holds `dir`, made under the claim on its checkout.
fn writer(dir: &Path) -> GitWriter {
    todo!()
}

/// The commit `rev` names.
fn at(git: &Git, rev: &str) -> CommitId {
    todo!()
}

/// Runs git in `dir` as a person would, and gives what it printed.
fn git(dir: &Path, args: &[&str]) -> String {
    todo!()
}

/// The text of the file at `path`, which the test or git wrote.
fn text(path: &Path) -> String {
    todo!()
}

/// `text` stored as a blob.
fn blob_of(git: &Git, text: &str) -> BlobId {
    todo!()
}

/// The text of `blob`.
fn blob_text(git: &Git, blob: &BlobId) -> String {
    todo!()
}

/// A repository on `main` with one commit of `files`.
fn repo(files: &[(&str, &str)]) -> fair_os::Scratch {
    todo!()
}

/// Writes `files` and commits them as a person.
fn commit(dir: &Path, files: &[(&str, &str)], message: &str) -> CommitId {
    todo!()
}

fn path(text: &str) -> RepoPath {
    todo!()
}

fn branch(name: &str) -> BranchName {
    todo!()
}

fn file(blob: &fair_base::BlobId) -> TreeFile {
    todo!()
}

/// A commit of `onto`'s files with `changes` over them.
fn change(git: &Git, onto: &CommitId, changes: &Diff) -> CommitId {
    todo!()
}

/// Who refused a land, classified from the refusal's words.
fn refuser_of(refusal: &Refusal) -> &'static str {
    todo!()
}

/// Which end a land had, by name, with the paths and refuser of a refused or unrestored end.
fn end_of(landing: &Landing<()>) -> (&'static str, Option<(&[RepoPath], &'static str)>) {
    todo!()
}

#[test]
fn a_tree_written_from_a_diff_reads_back_and_a_fixed_commit_is_the_same_each_time() {
    todo!()
}

#[test]
fn a_move_whose_ref_another_writer_moved_is_refused_and_moves_nothing() {
    todo!()
}

#[test]
fn a_land_moves_its_files_beside_the_branch_and_refuses_over_a_persons_edit() {
    todo!()
}

#[test]
fn a_tracked_file_a_person_brought_to_what_a_land_writes_is_no_edit_but_over_another_index_entry() {
    todo!()
}

#[test]
fn a_file_the_index_does_not_hold_that_a_person_brought_to_what_a_land_adds_is_no_edit() {
    todo!()
}

/// The end of a land of `change` onto `onto` on `main`, which moves the refs `with` too.
fn landing(
    writer: &GitWriter,
    change: &CommitId,
    onto: &CommitId,
    with: &[RefMove],
) -> Result<Landing, fair_git::GitError> {
    todo!()
}

/// Writes `text` at `at` under `dir`, as a person would.
fn write(dir: &Path, at: &str, text: &str) {
    todo!()
}

#[test]
fn a_land_and_its_undo_move_a_files_mode() {
    todo!()
}

#[test]
fn a_land_whose_git_ends_part_way_leaves_the_checkout_as_it_was() {
    todo!()
}

#[test]
fn an_undo_brings_back_the_files_a_killed_git_wrote_over_an_index_that_never_moved() {
    todo!()
}

#[test]
fn no_undo_and_no_switch_writes_over_a_file_an_ignore_rule_hides() {
    todo!()
}

#[test]
fn a_checkout_file_reads_as_git_stores_it_through_the_filters() {
    todo!()
}

#[test]
fn a_merge_names_its_conflicts_and_a_squash_is_found_where_it_merged() {
    todo!()
}

#[test]
fn the_log_reads_each_commit_its_paths_and_its_renames_as_paths() {
    todo!()
}

#[test]
fn a_persons_patch_and_a_patch_this_writes_apply_to_the_tree_they_were_made_from() {
    todo!()
}

/// Applies a person's patch of what `edit` commits over `base`, made with each kind of prefix, and compares the tree it makes with the edit's.
fn repatched(base: &[(&str, &str)], edit: impl Fn(&Path)) {
    todo!()
}

#[test]
fn a_patch_changes_the_files_its_header_names_whatever_prefixes_it_was_made_with() {
    todo!()
}

#[test]
fn a_patch_replaces_no_file_it_does_not_name_and_reads_none_that_is_not_there() {
    todo!()
}

#[test]
fn a_removed_worktree_whose_branch_stays_is_an_error() {
    todo!()
}

#[test]
fn a_snapshot_takes_untracked_files_and_the_local_ones_the_exclude_file_hides() {
    todo!()
}

#[test]
fn merged_at_counts_a_root_commits_change_in_a_merged_orphan_history() {
    todo!()
}

/// Makes the reflog of the branch `name` a file nobody can append to, so a move of it fails once gix holds its lock.
fn close_log(dir: &Path, name: &str) {
    todo!()
}

#[test]
fn a_transaction_that_fails_part_way_takes_back_the_refs_it_moved() {
    todo!()
}

#[test]
fn a_land_whose_second_ref_fails_leaves_the_branch_and_its_files_where_they_were() {
    todo!()
}

#[test]
fn a_ref_deleted_from_a_commit_stays_once_it_moved_on() {
    todo!()
}

#[test]
fn a_worktree_another_claim_holds_is_neither_reset_nor_removed() {
    todo!()
}

#[test]
fn a_worktree_whose_folder_went_is_made_again_and_another_lost_one_keeps_its_entry() {
    todo!()
}

#[test]
fn a_new_file_stays_an_edit_once_it_is_staged_and_a_snapshot_keeps_one_an_ignore_rule_hides() {
    todo!()
}

#[test]
fn a_file_that_cannot_replace_a_link_leaves_the_link() {
    todo!()
}

/// A move of a ref that is not there from a commit it never held, so the transaction that holds it is stale.
fn lost_race(onto: &CommitId) -> [RefMove; 1] {
    todo!()
}

#[test]
fn a_land_that_lost_a_race_leaves_what_a_person_staged_or_deleted() {
    todo!()
}

#[test]
fn a_land_never_writes_back_a_file_a_person_deleted() {
    todo!()
}

#[test]
fn a_staged_file_stays_where_a_land_an_undo_or_a_switch_needs_its_folder_or_its_name() {
    todo!()
}

#[test]
fn a_land_and_its_undo_move_a_submodules_link() {
    todo!()
}

#[test]
fn a_land_that_lost_a_race_leaves_a_file_staged_as_the_change_and_edited_after() {
    todo!()
}
