//! What fair-checkout finds and claims, driven against real git in temporary
//! repositories.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_base::{Fails as _, Failure};
use fair_checkout::{Checkout, Claimed, mark_claim, take_claim};
use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_os::{Disk, Processes, Run, Runner as _, WholeFile as _};

/// Runs git in `dir` as a person would, and gives what it printed.
fn git<I, S>(dir: &Path, args: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    todo!()
}

struct PlainText(String);

impl Print for PlainText {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        todo!()
    }
}

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Self, Self::Fault> {
        todo!()
    }
}

/// An empty repository on `main`.
fn repo() -> fair_os::Scratch {
    todo!()
}

/// A repository on `main` with one initial commit so linked worktrees can branch off it.
fn committed_repo() -> fair_os::Scratch {
    todo!()
}

#[test]
fn one_process_holds_a_checkouts_claim_which_says_when_it_restarts_and_frees_on_drop() {
    todo!()
}

#[test]
fn a_repository_whose_refs_gix_cannot_read_is_refused_when_it_is_found() {
    todo!()
}

#[test]
fn a_repository_whose_config_does_not_read_is_found_as_a_git_failure_not_as_no_repository() {
    todo!()
}

#[test]
fn found_returns_none_outside_repo_and_classifies_no_repository_as_not_found() {
    todo!()
}

#[test]
fn holding_of_accepts_same_repo_worktree_and_refuses_different_repo_as_elsewhere() {
    todo!()
}

#[test]
fn a_bare_repository_kept_as_dot_git_lists_its_linked_worktrees() {
    todo!()
}

#[test]
fn all_places_main_first_and_skips_removed_linked_worktrees() {
    todo!()
}

#[test]
fn ref_storage_is_checked_before_object_format_when_both_are_unsupported() {
    todo!()
}

#[test]
fn take_claim_preserves_existing_gitignore_and_refuses_missing_root() {
    todo!()
}

#[test]
fn dead_process_with_restarting_record_never_counts_as_restarting_and_all_works_from_worktree() {
    todo!()
}

#[test]
fn claimed_held_tracks_live_claim_lock() {
    todo!()
}
