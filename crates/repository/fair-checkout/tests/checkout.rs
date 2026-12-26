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
    let mut command = Command::new("git");
    command.arg("-C").arg(dir).args(args);
    let end = Processes
        .wait(Run::new(command, Duration::from_mins(1)))
        .unwrap();
    assert!(end.succeeded(), "git: {end}");
    end.printed().out().to_string().trim().to_owned()
}

struct PlainText(String);

impl Print for PlainText {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        io::Write::write_all(out, self.0.as_bytes())
    }
}

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Self, Self::Fault> {
        Ok(Self(raw.text()?.to_owned()))
    }
}

/// An empty repository on `main`.
fn repo() -> fair_os::Scratch {
    let dir = fair_os::Scratch::new().unwrap();
    git(dir.path(), ["init", "-q", "-b", "main"]);
    dir
}

/// A repository on `main` with one initial commit so linked worktrees can branch off it.
fn committed_repo() -> fair_os::Scratch {
    let dir = repo();
    git(dir.path(), ["config", "user.name", "Test"]);
    git(dir.path(), ["config", "user.email", "test@example.com"]);
    git(dir.path(), ["commit", "-q", "--allow-empty", "-m", "init"]);
    dir
}

#[test]
fn one_process_holds_a_checkouts_claim_which_says_when_it_restarts_and_frees_on_drop() {
    let dir = repo();
    let claim = take_claim(dir.path()).unwrap().unwrap();
    assert!(take_claim(dir.path()).unwrap().is_none());
    assert!(!Claimed::of(dir.path()).unwrap().restarts());
    mark_claim(&claim, true).unwrap();
    assert!(Claimed::of(dir.path()).unwrap().restarts());
    // The runtime folder the claim made hides itself from git.
    assert_eq!(git(dir.path(), ["status", "--porcelain"]), "");
    drop(claim);
    assert!(take_claim(dir.path()).unwrap().is_some());
}

#[test]
fn a_repository_whose_refs_gix_cannot_read_is_refused_when_it_is_found() {
    let dir = fair_os::Scratch::new().unwrap();
    // Written as config, since a git older than 2.45 has no `init --ref-format`.
    git(dir.path(), ["init", "-q"]);
    git(dir.path(), ["config", "core.repositoryformatversion", "1"]);
    git(dir.path(), ["config", "extensions.refStorage", "reftable"]);
    let err = Checkout::found(dir.path()).unwrap_err();
    assert_eq!(err.failure(), Failure::GIT);
    assert!(err.to_string().contains("a reftable ref store"), "{err}");
}

#[test]
fn a_repository_whose_config_does_not_read_is_found_as_a_git_failure_not_as_no_repository() {
    let dir = committed_repo();
    let config = dir.path().join(".git/config");
    // A config caught mid-write, as a reader that races its writer sees it.
    (config.as_path())
        .write_whole(&PlainText(
            "[core]\n\trepositoryformatversion = 0\n[us".to_owned(),
        ))
        .unwrap();
    let err = Checkout::found(dir.path()).unwrap_err();
    assert_eq!(err.failure(), Failure::GIT);
    assert!(err.to_string().contains("does not open"), "{err}");
}

#[test]
fn found_returns_none_outside_repo_and_classifies_no_repository_as_not_found() {
    let outside = fair_os::Scratch::new().unwrap();
    assert_eq!(Checkout::found(outside.path()).unwrap(), None);
    let err = Checkout::holding(outside.path()).unwrap_err();
    assert_eq!(err.failure(), Failure::NOT_FOUND);
    assert!(
        err.to_string().contains("is not inside a git repository"),
        "{err}"
    );
}

#[test]
fn holding_of_accepts_same_repo_worktree_and_refuses_different_repo_as_elsewhere() {
    let main_dir = committed_repo();
    let other_dir = repo();
    let wt_parent = fair_os::Scratch::new().unwrap();
    let wt_path = wt_parent.path().join("linked");
    git(
        main_dir.path(),
        [
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("-q"),
            OsStr::new("-b"),
            OsStr::new("wt-branch"),
            wt_path.as_os_str(),
        ],
    );
    let main_checkout = Checkout::holding(main_dir.path()).unwrap();
    assert_eq!(main_checkout.root(), main_checkout.main_root());

    let linked = Checkout::holding_of(main_checkout.main_root(), &wt_path).unwrap();
    assert_eq!(linked.main_root(), main_checkout.main_root());
    assert_ne!(linked.root(), main_checkout.main_root());
    assert_eq!(main_checkout.whole_write_root(), main_checkout.main_root());
    assert_eq!(linked.whole_write_root(), main_checkout.main_root());

    let err = Checkout::holding_of(main_checkout.main_root(), other_dir.path()).unwrap_err();
    assert_eq!(err.failure(), Failure::GIT);
    assert!(
        err.to_string()
            .contains("is a checkout of another repository"),
        "{err}"
    );
}

#[test]
fn a_bare_repository_kept_as_dot_git_lists_its_linked_worktrees() {
    let source = committed_repo();
    let top = fair_os::Scratch::new().unwrap();
    let bare = top.path().join(".git");
    git(
        top.path(),
        [
            OsStr::new("clone"),
            OsStr::new("-q"),
            OsStr::new("--bare"),
            source.path().as_os_str(),
            bare.as_os_str(),
        ],
    );
    let linked = top.path().join("feature");
    git(
        &bare,
        [
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("-q"),
            OsStr::new("-b"),
            OsStr::new("feature"),
            linked.as_os_str(),
        ],
    );

    let held = Checkout::holding(&linked).unwrap();
    let linked = Disk::resolved(&linked).unwrap().unwrap();
    assert_eq!(held.root(), &linked);
    assert_eq!(held.whole_write_root(), held.root());
    assert_eq!(held.all().unwrap(), vec![linked]);
}

#[test]
fn take_claim_refuses_a_symlinked_claim_file_and_leaves_its_target_alone() {
    let outside = fair_os::Scratch::new().unwrap();
    let kept = outside.path().join("kept");
    kept.write_whole(&PlainText("known".to_owned())).unwrap();
    let dangling = outside.path().join("dangling");

    for target in [&kept, &dangling] {
        let dir = repo();
        let runtime = dir.path().join(".fairbanks");
        Disk::make_dir(&runtime).unwrap();
        Disk::link(&runtime.join("claim"), target).unwrap();
        let err = take_claim(dir.path()).unwrap_err();
        assert_eq!(err.failure(), Failure::GIT);
    }

    let content = Disk::read::<PlainText>(&kept)
        .unwrap()
        .present()
        .unwrap()
        .unwrap();
    assert_eq!(content.0, "known");
    assert!(!Disk::exists(&dangling));
}

#[test]
fn all_places_main_first_and_skips_removed_linked_worktrees() {
    let main_dir = committed_repo();
    let wt_parent = fair_os::Scratch::new().unwrap();
    let live_wt = wt_parent.path().join("live");
    let gone_wt = wt_parent.path().join("gone");
    git(
        main_dir.path(),
        [
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("-q"),
            OsStr::new("-b"),
            OsStr::new("wt-live"),
            live_wt.as_os_str(),
        ],
    );
    git(
        main_dir.path(),
        [
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("-q"),
            OsStr::new("-b"),
            OsStr::new("wt-gone"),
            gone_wt.as_os_str(),
        ],
    );
    Disk::remove_dir(&gone_wt).unwrap();

    let main_checkout = Checkout::holding(main_dir.path()).unwrap();
    let live_resolved = Disk::resolved(&live_wt).unwrap().unwrap();
    let all = main_checkout.all().unwrap();
    assert_eq!(all.first(), Some(main_checkout.main_root()));
    assert_eq!(all.len(), 2);
    assert_eq!(all[1], live_resolved);
}

#[test]
fn ref_storage_is_checked_before_object_format_when_both_are_unsupported() {
    let both = fair_os::Scratch::new().unwrap();
    git(both.path(), ["init", "-q"]);
    git(
        both.path(),
        [
            "config",
            "--file",
            ".git/config",
            "core.repositoryformatversion",
            "1",
        ],
    );
    git(
        both.path(),
        [
            "config",
            "--file",
            ".git/config",
            "extensions.refStorage",
            "reftable",
        ],
    );
    git(
        both.path(),
        [
            "config",
            "--file",
            ".git/config",
            "extensions.objectFormat",
            "sha256",
        ],
    );
    let err = Checkout::found(both.path()).unwrap_err();
    assert_eq!(err.failure(), Failure::GIT);
    assert!(err.to_string().contains("a reftable ref store"), "{err}");

    let sha256_only = fair_os::Scratch::new().unwrap();
    git(sha256_only.path(), ["init", "-q"]);
    git(
        sha256_only.path(),
        [
            "config",
            "--file",
            ".git/config",
            "core.repositoryformatversion",
            "1",
        ],
    );
    git(
        sha256_only.path(),
        [
            "config",
            "--file",
            ".git/config",
            "extensions.objectFormat",
            "sha256",
        ],
    );
    let err = Checkout::found(sha256_only.path()).unwrap_err();
    assert_eq!(err.failure(), Failure::GIT);
    assert!(err.to_string().contains("sha256 object ids"), "{err}");

    let wt_repo = committed_repo();
    let wt_parent = fair_os::Scratch::new().unwrap();
    let wt_path = wt_parent.path().join("sha256-linked");
    git(
        wt_repo.path(),
        [
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("-q"),
            OsStr::new("-b"),
            OsStr::new("wt-sha256"),
            wt_path.as_os_str(),
        ],
    );
    git(
        wt_repo.path(),
        [
            "config",
            "--file",
            ".git/config",
            "core.repositoryformatversion",
            "1",
        ],
    );
    git(
        wt_repo.path(),
        [
            "config",
            "--file",
            ".git/config",
            "extensions.objectFormat",
            "sha256",
        ],
    );
    let err = Checkout::found(&wt_path).unwrap_err();
    assert_eq!(err.failure(), Failure::GIT);
    assert!(err.to_string().contains("sha256 object ids"), "{err}");
}

#[test]
fn a_form_set_only_in_an_included_config_does_not_refuse_the_repository() {
    let dir = repo();
    let included = dir.path().join(".git/included");
    included
        .write_whole(&PlainText(
            "[extensions]\n\trefStorage = reftable\n".to_owned(),
        ))
        .unwrap();
    git(dir.path(), ["config", "include.path", "included"]);
    assert!(Checkout::found(dir.path()).unwrap().is_some());
}

#[test]
fn take_claim_preserves_existing_gitignore_and_refuses_missing_root() {
    let missing = fair_os::Scratch::new().unwrap();
    let absent = missing.path().join("does-not-exist");
    let err = take_claim(&absent).unwrap_err();
    assert_eq!(err.failure(), Failure::GIT);

    let dir = repo();
    let runtime = dir.path().join(".fairbanks");
    Disk::make_dir(&runtime).unwrap();
    let ignore = runtime.join(".gitignore");
    ignore
        .write_whole(&PlainText("# custom\n*\n".to_owned()))
        .unwrap();
    let claim = take_claim(dir.path()).unwrap().unwrap();
    assert_eq!(claim.root(), Checkout::holding(dir.path()).unwrap().root());
    let kept = Disk::read::<PlainText>(&ignore)
        .unwrap()
        .present()
        .unwrap()
        .unwrap();
    assert_eq!(kept.0, "# custom\n*\n");
}

#[test]
fn dead_process_with_restarting_record_never_counts_as_restarting_and_all_works_from_worktree() {
    let dir = committed_repo();
    let claim = take_claim(dir.path()).unwrap().unwrap();
    drop(claim);

    // Spawn a short-lived process, wait for it to exit, and write its dead PID with restarting=true.
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo $$"]);
    let end = Processes
        .wait(Run::new(cmd, Duration::from_secs(10)))
        .unwrap();
    assert!(end.succeeded());
    let dead_pid: u32 = end.printed().out().to_string().trim().parse().unwrap();
    let claim_file = dir.path().join(".fairbanks").join("claim");
    claim_file
        .write_whole(&PlainText(format!(
            "{{\"process\":{dead_pid},\"restarting\":true}}"
        )))
        .unwrap();
    let claimed = Claimed::of(dir.path()).expect("stale restarting record readable");
    assert!(!claimed.restarts());

    // Checkout::all called from a linked worktree still places main first.
    let wt_parent = fair_os::Scratch::new().unwrap();
    let wt = wt_parent.path().join("wt");
    git(
        dir.path(),
        [
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("-q"),
            OsStr::new("-b"),
            OsStr::new("wt-branch"),
            wt.as_os_str(),
        ],
    );
    let linked = Checkout::holding(&wt).unwrap();
    let all = linked.all().unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0], *linked.main_root());
    assert_eq!(all[1], *linked.root());
}

#[test]
fn a_mark_through_a_claim_whose_file_was_removed_fails_and_changes_no_later_claim() {
    let dir = fair_os::Scratch::new().unwrap();
    let old = take_claim(dir.path()).unwrap().expect("claim taken");
    Disk::remove_dir(&dir.path().join(".fairbanks")).unwrap();
    assert_eq!(mark_claim(&old, true).unwrap_err().failure(), Failure::GIT);
    assert_eq!(Claimed::of(dir.path()), None);

    let _new = take_claim(dir.path()).unwrap().expect("claim taken again");
    let said = Claimed::of(dir.path());
    assert!(mark_claim(&old, true).is_err());
    drop(old);
    assert_eq!(Claimed::of(dir.path()), said);
    assert!(Claimed::held(dir.path()));
}

#[test]
fn calls_on_one_checkout_and_refused_takes_leave_a_claim_as_it_was() {
    let one = fair_os::Scratch::new().unwrap();
    let other = fair_os::Scratch::new().unwrap();
    let kept = take_claim(one.path()).unwrap().expect("claim taken");
    mark_claim(&kept, true).unwrap();
    let said = Claimed::of(one.path());

    assert!(take_claim(one.path()).unwrap().is_none());
    let claim = take_claim(other.path()).unwrap().expect("claim taken");
    mark_claim(&claim, false).unwrap();
    drop(claim);

    assert_eq!(Claimed::of(one.path()), said);
    assert!(Claimed::held(one.path()));
    assert!(!Claimed::held(other.path()));
}

#[test]
fn a_take_of_a_missing_root_says_it_was_not_found() {
    let scratch = fair_os::Scratch::new().unwrap();
    let absent = scratch.path().join("absent");
    let err = take_claim(&absent).unwrap_err();
    assert!(err.to_string().ends_with(": entity not found"), "{err}");
    assert!(!Disk::exists(&absent));
}

#[test]
fn a_nested_worktree_whose_registration_is_gone_is_not_answered_by_the_outer_checkout() {
    let main_dir = committed_repo();
    let nested = main_dir.path().join("nested");
    git(
        main_dir.path(),
        [
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("-q"),
            OsStr::new("-b"),
            OsStr::new("wt-nested"),
            nested.as_os_str(),
        ],
    );
    let below = nested.join("below");
    Disk::make_dir(&below).unwrap();
    assert!(Checkout::found(&below).unwrap().is_some());

    Disk::remove_dir(&main_dir.path().join(".git/worktrees/nested")).unwrap();
    for dir in [&nested, &below] {
        let err = Checkout::found(dir).unwrap_err();
        assert_eq!(err.failure(), Failure::GIT);
    }
}

#[test]
fn a_nested_git_file_naming_a_missing_directory_is_not_answered_by_the_outer_checkout() {
    let outer = repo();
    let nested = outer.path().join("nested");
    Disk::make_dir(&nested).unwrap();
    nested
        .join(".git")
        .write_whole(&PlainText("gitdir: ../missing\n".to_owned()))
        .unwrap();
    let below = nested.join("below");
    Disk::make_dir(&below).unwrap();
    for dir in [&nested, &below] {
        let err = Checkout::found(dir).unwrap_err();
        assert_eq!(err.failure(), Failure::GIT);
    }
}

#[test]
fn claimed_held_tracks_live_claim_lock() {
    let dir = fair_os::Scratch::new().unwrap();
    assert!(!Claimed::held(dir.path()));
    let claim = take_claim(dir.path()).unwrap().expect("claim taken");
    assert!(Claimed::held(dir.path()));
    drop(claim);
    assert!(!Claimed::held(dir.path()));
}
