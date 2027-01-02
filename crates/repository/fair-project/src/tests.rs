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
    ProjectError, ProjectFailed, ProjectRefused, ReadCommit, Repository, Settled, TookAs, TreeFile,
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
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Ann")
        .env("GIT_AUTHOR_EMAIL", "ann@example.com")
        .env("GIT_COMMITTER_NAME", "Ann")
        .env("GIT_COMMITTER_EMAIL", "ann@example.com");
    let end = Processes
        .wait(Bounded::new(command, Duration::from_mins(1)))
        .unwrap();
    assert!(end.succeeded(), "git {args:?}: {end}");
    end.printed().out().to_string().trim().to_owned()
}

/// Unpacks a test landing verdict in one exhaustive match.
fn landing_end(landing: Landing<MovedLand>) -> Result<MovedLand, Box<crate::Refusal>> {
    match landing {
        Landing::Landed(moved) => Ok(moved),
        Landing::Refused(refusal) => Err(Box::new(refusal)),
        Landing::Stale => panic!("unexpected stale landing"),
        Landing::Unrestored(refusal) => panic!("unexpected unrestored landing: {refusal:?}"),
    }
}

/// Asserts that `run` landed as `expected`.
fn assert_run_landed(run: LandRun, expected: &MovedLand) {
    match run {
        LandRun::Land(landing) => assert_eq!(&landing_end(landing).unwrap(), expected),
        LandRun::Unmoved => panic!("expected landed, got unmoved"),
    }
}

/// The view a native land of `commit` gives, which is its own commit.
fn viewed(commit: &ReadCommit) -> ViewCommit {
    ProjectCommit::of(commit.id().clone())
}

/// The land of the change keyed `name` that moved the branch to `landed` from `onto`.
fn moved(name: &str, landed: &ViewCommit, onto: &ViewCommit) -> MovedLand {
    MovedLand {
        entry: JournalEntry::Land(key(name)),
        landed: landed.clone(),
        onto: onto.clone(),
    }
}

/// The text of the file at `path`.
fn read(path: &Path) -> String {
    let Some(Whole(text)) = Disk::read::<Whole>(path).unwrap().present().unwrap() else {
        panic!("{} is text", path.display());
    };
    text
}

/// The text of the file at `path` of `files`, none where there is none.
fn text_at(files: &dyn Files, path: &RepoPath) -> Option<String> {
    files
        .read_as::<Whole>(path)
        .unwrap()
        .present()
        .unwrap()
        .map(|Whole(text)| text)
}

/// Whether git in `dir`, run as a person would, succeeds.
fn git_ok(dir: &Path, args: &[&str]) -> bool {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir).args(args);
    Processes
        .wait(Bounded::new(command, Duration::from_mins(1)))
        .unwrap()
        .succeeded()
}

/// Writes `files` into the checkout at `dir`.
fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let at = dir.join(path);
        fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
        at.write_whole(&Whole((*text).to_owned())).unwrap();
    }
}

/// Writes `files` and commits them as a person.
fn commit(dir: &Path, files: &[(&str, &str)], message: &str) -> CommitId {
    write(dir, files);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
        .parse::<CommitId>()
        .unwrap()
}

/// A repository on `main` with one commit of `files`.
fn repo(files: &[(&str, &str)]) -> fair_os::Scratch {
    let dir = fair_os::Scratch::new().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["config", "user.name", "Ann"]);
    git(dir.path(), &["config", "user.email", "ann@example.com"]);
    commit(dir.path(), files, "Start");
    dir
}

/// The language loaded over the language's test kinds and the project's codes, and git access for these tests.
fn opening() -> Opening {
    Opening::over(fair_lang::fixture::kinds().unwrap(), caller()).unwrap()
}

/// Git access for these tests.
fn caller() -> GitCaller {
    GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_PROJECT_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_mins(1),
    }
}

/// A caller's reason to land: the one these tests land for.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::Variants)]
#[variants(spelled(what = "reason"))]
enum Why {
    Run,
}
use Why::Run;

fn path(text: &str) -> RepoPath {
    text.parse::<RepoPath>().unwrap()
}

/// A change as a caller numbers it, `c1`.
#[derive(Clone, Copy, fair_base::Numbered)]
#[numbered(prefix = "c", what = "change")]
struct Change(u64);

fn key(text: &str) -> LandKey {
    LandKey::of(&text.parse::<Change>().unwrap())
}

/// A file of `blob`.
fn file(blob: BlobId) -> TreeFile {
    TreeFile {
        mode: FileMode::File,
        blob,
    }
}

/// A commit of `onto`'s files with `changes` over them, landed for the reason [`Run`].
fn built(repo: &Repository, onto: &ProjectCommit<impl crate::Whole>, changes: &Diff) -> ReadCommit {
    let at = repo.at(onto).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "the repository's own test builds a tree as a caller would"
    )]
    let files = at.with(&at.from_person(changes).unwrap().unwrap()).unwrap();
    let message = NewMessage::new("Carry a change").cause(&Cause::reason(Run));
    repo.commit_of(&files, &[onto], &message).unwrap()
}

/// A change of `a.txt` built on `onto`, landed for the reason [`Run`].
fn change(repo: &Repository, onto: &ProjectCommit<impl crate::Whole>, text: &str) -> ReadCommit {
    let blob = repo.put(&Whole(text.to_owned())).unwrap();
    built(repo, onto, &Diff::from([(path("a.txt"), Some(file(blob)))]))
}

#[test]
fn a_land_moves_the_job_branch_and_the_journal_names_it() {
    let dir = repo(&[("a.txt", "a\n")]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let writer = repo.writer(&claim).unwrap();
    // HEAD is on a default branch, so the job takes the scratch branch.
    let scratch = "fair/scratch".parse::<BranchName>().unwrap();
    let branch = writer.job_branch().unwrap();
    assert_eq!(branch, scratch);
    assert_eq!(repo.head_on().unwrap().1, Some(scratch.clone()));

    let onto = repo.head().unwrap();
    let landed = change(&repo, &onto, "landed\n");
    let entry = JournalEntry::Land(key("c1"));
    let begun = writer.begin(entry, landed.clone(), onto.clone()).unwrap();
    let moved = moved("c1", &viewed(&landed), &onto);
    let landing = writer.land(begun, &branch).unwrap();
    assert_eq!(landing_end(landing).unwrap(), moved);
    writer.end_land(&moved).unwrap();
    assert_eq!(repo.head().unwrap().id(), landed.id());
    let text = read(&dir.path().join("a.txt"));
    assert_eq!(text, "landed\n");
    let marks = repo.marks().unwrap();
    assert_eq!(marks.landed.get(&key("c1")), Some(moved.landed()));
    assert_eq!(repo.landed_onto(&key("c1")).unwrap(), Some(onto.clone()));
    assert_eq!(
        repo.read_cause::<Why>(moved.landed()).unwrap(),
        Some(Cause::reason(Run))
    );

    // A person's commit after it is unread, and the host's own land is not.
    let person = commit(dir.path(), &[("b.txt", "b\n")], "An edit");
    let unread = repo.unread_since(&onto, &repo.head().unwrap()).unwrap();
    let ids: Vec<&CommitId> = unread.commits.iter().map(|c| c.commit.id()).collect();
    assert_eq!(ids, [&person]);
}

#[test]
fn a_land_that_moved_the_branch_is_read_back_after_a_restart_and_one_that_did_not_is_forgotten() {
    let dir = repo(&[("a.txt", "a\n")]);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let branch = "work".parse::<BranchName>().unwrap();
    let (onto, landed, stale) = {
        let repo = Repository::open(dir.path(), &opening()).unwrap();
        let claim = Repository::claim(dir.path()).unwrap().unwrap();
        let writer = repo.writer(&claim).unwrap();
        let onto = repo.head().unwrap();
        let landed = change(&repo, &onto, "landed\n");
        let entry = JournalEntry::Land(key("c1"));
        let begun = writer.begin(entry, landed.clone(), onto.clone()).unwrap();
        let moving = writer.land(begun, &branch).unwrap();
        assert_eq!(
            landing_end(moving).unwrap(),
            moved("c1", &viewed(&landed), &onto)
        );
        // The host ends before it follows the land, and a second land ends after git's checkout and before its refs move.
        let stale = change(&repo, &landed, "never\n");
        let entry = JournalEntry::Land(key("c2"));
        let begun = writer.begin(entry, stale.clone(), viewed(&landed));
        begun.unwrap();
        let trees = [landed.id().to_string(), stale.id().to_string()];
        git(dir.path(), &["read-tree", "-m", "-u", &trees[0], &trees[1]]);
        (onto, landed, stale)
    };
    let read = |path: &str| read(&dir.path().join(path));
    assert_eq!(read("a.txt"), "never\n");
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let writer = repo.writer(&claim).unwrap();
    // Asked about a land its refs do not name, the journal reads it unmoved and leaves the checkout.
    let other = writer.moved_already(JournalEntry::Land(key("c2")), &landed, &onto, &branch);
    assert_eq!(other.unwrap(), LandRun::Unmoved);
    assert_eq!(read("a.txt"), "never\n");
    let found = writer.moved_already(JournalEntry::Land(key("c1")), &landed, &onto, &branch);
    assert_run_landed(found.unwrap(), &moved("c1", &viewed(&landed), &onto));
    let lost = writer.moved_already(
        JournalEntry::Land(key("c2")),
        &stale,
        &viewed(&landed),
        &branch,
    );
    assert_eq!(lost.unwrap(), LandRun::Unmoved);
    // The checkout holds the files the second land was built on, as the branch does.
    assert_eq!(read("a.txt"), "landed\n");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    let keys = repo.marks().unwrap().keys;
    assert_eq!(keys, BTreeSet::from([key("c1")]));
}

#[test]
fn a_tooled_land_that_moved_both_branches_is_read_back_after_a_restart_and_one_that_did_not_is_forgotten()
 {
    let dir = repo(&[("a.txt", "a\n")]);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let root = "# fair 1.0\n";
    write(
        dir.path(),
        &[
            ("design/project.fair", root),
            ("design/meta/settings.toml", "mode = \"tooled\"\n"),
        ],
    );
    let branch = "work".parse::<BranchName>().unwrap();
    let design = |text: &str| format!("{root}const n: int = {text}\n");
    let (onto, landed, stale) = {
        let claim = Repository::claim(dir.path()).unwrap().unwrap();
        let started = Repository::start(&claim, &opening());
        let repo = started.unwrap().repository;
        let writer = repo.writer(&claim).unwrap();
        let onto = repo.head().unwrap();
        let landed = tooled_change(&repo, &onto, "landed\n", &design("1"));
        // A person's edit to a local file the land writes holds the land, and is kept.
        let mine = format!("{root}// mine\n");
        write(dir.path(), &[("design/project.fair", &mine)]);
        let begun = writer
            .begin(JournalEntry::Land(key("c0")), landed.clone(), onto.clone())
            .unwrap();
        let landing = writer.land(begun, &branch).unwrap();
        let refusal = landing_end(landing).unwrap_err();
        assert_eq!(refusal.paths(), &[path("design/project.fair")]);
        assert!(
            Plainly(&*refusal).to_string().contains("changed"),
            "{}",
            Plainly(&*refusal)
        );
        write(dir.path(), &[("design/project.fair", root)]);
        let begun = writer
            .begin(JournalEntry::Land(key("c1")), landed.clone(), onto.clone())
            .unwrap();
        let landing = writer.land(begun, &branch).unwrap();
        // The view of the two branches the land moved is HEAD's.
        let view = repo.head().unwrap();
        assert_eq!(landing_end(landing).unwrap(), moved("c1", &view, &onto));
        // A second land ends after it wrote its local file and before its refs move.
        let stale = tooled_change(&repo, &view, "landed\n", &design("2"));
        writer
            .begin(JournalEntry::Land(key("c2")), stale.clone(), view.clone())
            .unwrap();
        write(dir.path(), &[("design/project.fair", &design("2"))]);
        (onto, (landed, view), stale)
    };
    let (built, landed) = landed;
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    assert!(matches!(repo.layout, Layout::Tooled(_)));
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let writer = repo.writer(&claim).unwrap();
    let found =
        (writer.moved_already(JournalEntry::Land(key("c1")), &built, &onto, &branch)).unwrap();
    assert_run_landed(found, &moved("c1", &landed, &onto));
    assert_eq!(repo.head().unwrap(), landed);
    let lost = writer.moved_already(JournalEntry::Land(key("c2")), &stale, &landed, &branch);
    assert_eq!(lost.unwrap(), LandRun::Unmoved);
    // The local file the second land wrote goes back to the first land's.
    let local = read(&dir.path().join("design/project.fair"));
    assert_eq!(local, design("1"));
    let keys = repo.marks().unwrap().keys;
    assert_eq!(keys, BTreeSet::from([key("c1")]));
}

/// Runs a land of `commit` from `onto` on `work` as the change `c1`, or reads it back.
fn run_c1(repo: &Repository, claim: &Claim, find: bool, of: (&ReadCommit, &ViewCommit)) -> LandRun {
    let (entry, commit, onto) = (JournalEntry::Land(key("c1")), of.0.clone(), of.1.clone());
    let step = if find {
        JournalStep::Find {
            entry,
            commit,
            onto,
        }
    } else {
        JournalStep::Begin {
            entry,
            commit,
            onto,
        }
    };
    let branch = "work".parse::<BranchName>().unwrap();
    let writer = repo.writer(claim).unwrap();
    writer.run_land(step, &branch).unwrap()
}

#[test]
fn a_land_whose_host_ended_between_its_refs_is_read_back_as_landed_with_the_rest_moved() {
    // A native land moves its branch and then its mark.
    let dir = repo(&[("a.txt", "a\n")]);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let repo_at = Repository::open(dir.path(), &opening()).unwrap();
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let onto = repo_at.head().unwrap();
    let change = change(&repo_at, &onto, "landed\n");
    run_c1(&repo_at, &claim, false, (&change, &onto));
    let marks = format!("refs/fair/jobs/{}/changes/c1", repo_at.job());
    git(
        dir.path(),
        &["update-ref", "-d", &format!("{marks}/landed")],
    );
    let found = run_c1(&repo_at, &claim, true, (&change, &onto));
    assert_run_landed(found, &moved("c1", &viewed(&change), &onto));
    assert_eq!(read(&dir.path().join("a.txt")), "landed\n");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    assert!(repo_at.marks().unwrap().landed.contains_key(&key("c1")));

    // A tooled land moves the job branch, the design branch, its mark and the record of the design laid. One that changes no code starts at the design branch.
    for (code, first) in [("landed\n", "code"), ("a\n", "design")] {
        let dir = repo(&[("a.txt", "a\n")]);
        let at = dir.path();
        git(at, &["switch", "-q", "-c", "work"]);
        let root = "# fair 1.0\n";
        write(
            at,
            &[
                ("design/project.fair", root),
                ("design/meta/settings.toml", "mode = \"tooled\"\n"),
            ],
        );
        let claim = Repository::claim(at).unwrap().unwrap();
        let started = Repository::start(&claim, &opening());
        let repo = started.unwrap().repository;
        let onto = repo.head().unwrap();
        let text = format!("{root}const n: int = 1\n");
        let change = tooled_change(&repo, &onto, code, &text);
        let marks = format!("refs/fair/jobs/{}/changes/c1", repo.job());
        let design = format!("refs/fair/design/jobs/{}", repo.job());
        let laid = "refs/worktree/fair/laid";
        let refs = |names: &[&str]| -> Vec<String> {
            (names.iter())
                .map(|name| git(at, &["rev-parse", name]))
                .collect()
        };
        let before = refs(&[&design, laid]);
        run_c1(&repo, &claim, false, (&change, &onto));
        let view = repo.head().unwrap();
        let after = refs(&[&design, laid]);

        // The host ends after the first ref moved.
        let next = format!("{marks}/next");
        git(at, &["update-ref", &next, &view.id().to_string()]);
        git(at, &["update-ref", "-d", &format!("{marks}/landed")]);
        git(at, &["update-ref", laid, &before[1]]);
        if first == "code" {
            git(at, &["update-ref", &design, &before[0]]);
        }
        let found = run_c1(&repo, &claim, true, (&change, &onto));
        assert_run_landed(found, &moved("c1", &view, &onto));
        assert_eq!(refs(&[&design, laid]), after, "{first}");
        assert_eq!(repo.head().unwrap(), view);
        assert_eq!(read(&at.join("a.txt")), code);
        assert_eq!(read(&at.join("design/project.fair")), text);
        assert!(!git_ok(at, &["rev-parse", "-q", "--verify", &next]));

        // One that ended before the first ref moved goes back.
        git(at, &["update-ref", &next, &view.id().to_string()]);
        git(at, &["update-ref", "-d", &format!("{marks}/landed")]);
        git(at, &["update-ref", laid, &before[1]]);
        git(at, &["update-ref", &design, &before[0]]);
        git(at, &["update-ref", "refs/heads/work", "main"]);
        let found = run_c1(&repo, &claim, true, (&change, &onto));
        assert_eq!(found, LandRun::Unmoved, "{first}");
        assert_eq!(read(&at.join("a.txt")), "a\n");
        assert_eq!(read(&at.join("design/project.fair")), root);
        assert!(repo.marks().unwrap().keys.is_empty());
    }
}

/// A change built on the read commit `onto` that writes `code` to `a.txt` and `design` to the project's root file.
fn tooled_change(
    repo: &Repository,
    onto: &ProjectCommit<impl crate::Whole>,
    code: &str,
    design: &str,
) -> ReadCommit {
    let code = repo.put(&Whole(code.to_owned())).unwrap();
    let design = repo.put(&Whole(design.to_owned())).unwrap();
    let changes = Diff::from([
        (path("a.txt"), Some(file(code))),
        (path("design/project.fair"), Some(file(design))),
    ]);
    built(repo, onto, &changes)
}

/// What a repository stores: its refs, its object files and its local exclude file.
fn stored(dir: &Path) -> (String, Vec<std::path::PathBuf>, String) {
    let objects = Disk::files_under(&dir.join(".git/objects"), |_| false).unwrap();
    let exclude = (Disk::read::<Whole>(&dir.join(".git/info/exclude")).unwrap())
        .present()
        .unwrap()
        .map_or_else(String::new, |Whole(text)| text);
    (git(dir, &["for-each-ref"]), objects, exclude)
}

/// A command that compares with the design at the fork says why it cannot, and does not fail.
#[test]
fn a_fork_whose_design_does_not_read_is_no_base() {
    let dir = fair_os::Scratch::new().unwrap();
    let project = dir.path().join("design/project.fair");
    Disk::make_dir(project.parent().unwrap()).unwrap();
    let undecodable = Printout::read_bytes(&[0xff, 0xfe]).unwrap();
    project.write_whole(&undecodable).unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["add", "--all"]);
    git(
        dir.path(),
        &["commit", "-q", "-m", "A design that does not read"],
    );
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let reads = [("design/project.fair", "# fair 1.0\n")];
    commit(dir.path(), &reads, "A design that reads");
    let folder = Folder::read(&dir.path().join("design"), &opening()).unwrap();
    let why = folder.fork_before(&opening()).unwrap().err().unwrap();
    assert!(
        (why.to_string()).starts_with("the design at the fork does not read: "),
        "{why}"
    );
}

#[test]
fn a_hostless_open_of_a_tooled_checkout_and_a_read_through_a_worktree_write_nothing() {
    let dir = repo(&[("a.txt", "a\n")]);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    write(
        dir.path(),
        &[
            ("design/project.fair", "# fair 1.0\n"),
            ("design/meta/settings.toml", "mode = \"tooled\"\n"),
        ],
    );
    // Before the first start, the untracked design makes the checkout tooled, with no design branch yet;
    // reading the folder's fork base reports no base instead of refusing with NoDesignBranch.
    let before = stored(dir.path());
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    assert!(matches!(repo.layout, Layout::Tooled(_)));
    assert!(!repo.has_design_branch().unwrap());
    assert_eq!(stored(dir.path()), before);
    drop(repo);
    let folder = crate::Folder::read(&dir.path().join("design"), &opening()).unwrap();
    let base = folder.fork_before(&opening()).unwrap();
    assert_eq!(
        base.err().unwrap().to_string(),
        "no tooled job has started in this checkout"
    );

    // Once started, the design main and the job's design branch are there, and a read of HEAD views them.
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    Repository::start(&claim, &opening()).unwrap();
    drop(claim);
    write(dir.path(), &[("a.txt", "edited\n")]);
    commit(dir.path(), &[], "An edit");
    let beside = fair_os::Scratch::new().unwrap();
    let other = beside.path().join("other");
    let other_path = other.display().to_string();
    git(
        dir.path(),
        &["worktree", "add", "-q", "-b", "other", &other_path],
    );
    write(&other, &[("b.txt", "b\n")]);
    write(dir.path(), &[("a.txt", "standing\n")]);
    let before = stored(dir.path());
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let head = repo.head().unwrap();
    let design = repo
        .at(&head)
        .unwrap()
        .design()
        .unwrap()
        .files()
        .paths()
        .count();
    assert_eq!(design, 1);

    // The checkout as it stands and a worktree as it stands, and a check checkout of the tree such a read made.
    let local = repo.local_files().unwrap();
    let checkout = repo.checkout();
    let standing = checkout.standing(&local).unwrap();
    let text = text_at(&standing, &path("a.txt"));
    assert_eq!(text.as_deref(), Some("standing\n"));
    let slot = beside.path().join("slot");
    let on = checkout.head().unwrap().unwrap();
    checkout
        .write_checkout(&slot, standing.tree(), &on)
        .unwrap();
    let written = read(&slot.join("a.txt"));
    assert_eq!(written, "standing\n");
    let worktree = repo.worktree(&other).unwrap();
    let theirs = worktree.standing(&local).unwrap();
    assert_eq!(text_at(&theirs, &path("b.txt")).as_deref(), Some("b\n"));
    assert_eq!(stored(dir.path()), before);
}

#[test]
fn a_read_leaves_no_object_directory_once_a_writer_stores_its_objects() {
    let dir = repo(&[("a.txt", "a\n")]);
    // Git packs a file over this size where it adds it, unless told otherwise.
    git(dir.path(), &["config", "core.bigFileThreshold", "1k"]);
    let openings = dir.path().join(".git/fair-openings");
    let held = || -> Vec<std::path::PathBuf> {
        (fair_os::Disk::list(&openings).unwrap().unwrap().into_iter())
            .filter(|entry| Disk::is_folder(entry.path()))
            .map(|entry| entry.path().to_path_buf())
            .collect()
    };
    // A directory whose lock no process holds, as one that ended without removing it leaves.
    let left = openings.join("open-left");
    write(&left, &[("info/alternates", "")]);
    write(&openings, &[("open-left.held-dir", "")]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    assert!(!Disk::exists(&left));
    assert_eq!(held().len(), 1);

    let big = "big\n".repeat(1024);
    write(dir.path(), &[("big.txt", &big)]);
    let checkout = repo.checkout();
    let standing = checkout.standing(&repo.local_files().unwrap()).unwrap();
    assert_eq!(text_at(&standing, &path("big.txt")), Some(big));
    let blob = git(dir.path(), &["hash-object", "big.txt"]);
    let stored = || git_ok(dir.path(), &["cat-file", "-e", &blob]);
    assert!(!stored());
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let writer = repo.writer(&claim).unwrap();
    assert!(stored());
    assert_eq!(held(), Vec::<std::path::PathBuf>::new());
    drop(writer);
}

#[test]
fn a_writer_needs_the_claim_on_its_own_checkout() {
    let dir = repo(&[("a.txt", "a\n")]);
    let other = repo(&[("b.txt", "b\n")]);
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let elsewhere = Repository::open(other.path(), &opening()).unwrap();
    let refused = elsewhere.writer(&claim).map(|_| ());
    let refused = refused.unwrap_err();
    assert_eq!(refused.failure(), Failure::REFUSED);
}

/// A project file that declares two checks, one of them under the design check's name.
const PROJECT: &str = "# fair 1.0\ndeliver.check design { program = \"cargo\", args = [\"test\"] }\ndeliver.check test { program = \"cargo\", args = [\"test\", \"--workspace\"] }\n";

/// The tool's settings, with a model of a layer of the language's test kinds.
const SETTINGS: &str = "[models]\nskeleton = \"sonnet\"\n";

#[test]
fn a_design_checks_at_a_revision_with_its_settings_its_checks_and_its_ties() {
    let dir = repo(&[
        ("design/project.fair", PROJECT),
        ("design/meta/settings.toml", SETTINGS),
        (
            "design/meta/ties.tsv",
            "# fair-ties 1\na row that does not read\n",
        ),
    ]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let head = repo.head().unwrap();
    let at = repo.at(&head).unwrap();
    let settings = at.settings().unwrap();
    assert_eq!(settings.mode, Mode::Native);
    let models: Vec<String> = (settings.models.keys()).map(ToString::to_string).collect();
    assert_eq!(models, ["skeleton"]);
    let joined = at.at().unwrap();
    let named: Vec<String> = (joined.design().deliverables().checks().iter())
        .map(|c| c.name.to_string())
        .collect();
    assert_eq!(named, ["test"]);
    let checked = joined.design().check(joined.findings().unwrap());
    let codes: Vec<String> = (checked.findings().iter())
        .map(|found| found.key().code.to_string())
        .filter(|code| code.starts_with("deliver.") || code.starts_with("ties."))
        .collect();
    assert_eq!(codes, ["deliver.check", "ties.unread"]);
}

#[test]
fn ties_rows_of_a_deliverable_whose_via_line_fails_rest_on_that_error_alone() {
    let design =
        "# fair 1.0\nvia deliver.nosuch { path = \"pkg\" }\nconst a: int = 1\nconst b: int = 2\n";
    let dir = repo(&[("design/project.fair", design)]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let keyed_head = keyed(&repo, &repo.head().unwrap(), &[]);
    let ids = text_at(&repo.at(&keyed_head).unwrap(), &path("design/meta/ids.tsv")).unwrap();
    let id = |kind: &str, name: &str| {
        let mut rows = (ids.lines())
            .filter(|row| !row.starts_with('#'))
            .map(|row| row.split('\t').collect::<Vec<_>>());
        let row = rows.find(|row| row[1] == kind && row[4] == name);
        row.unwrap()[0].to_owned()
    };
    let file = format!("{}:src/lib.rs", id("via", ""));
    let rows = format!(
        "# fair-ties 1\n{}\t{file}\tA\tcarries\n{}\t{file}\tB\tcarries\n",
        id("const", "a"),
        id("const", "b")
    );
    let tied = keyed(&repo, &keyed_head, &[("design/meta/ties.tsv", &rows)]);
    let at = repo.at(&tied).unwrap();
    let joined = at.at().unwrap();
    let checked = joined.design().check(joined.findings().unwrap());
    let codes: Vec<String> = (checked.findings().iter())
        .map(|found| found.key().code.to_string())
        .collect();
    assert_eq!(codes, ["names.unresolved"]);
}

#[test]
fn ties_rows_of_a_deliverable_left_out_for_its_path_rest_on_the_path_error_alone() {
    let design = "# fair 1.0\nvia deliver.crate { path = \"../../elsewhere\" }\nconst a: int = 1\n";
    let dir = repo(&[("design/project.fair", design)]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let keyed_head = keyed(&repo, &repo.head().unwrap(), &[]);
    let ids = text_at(&repo.at(&keyed_head).unwrap(), &path("design/meta/ids.tsv")).unwrap();
    let id = |kind: &str, name: &str| {
        let mut rows = (ids.lines())
            .filter(|row| !row.starts_with('#'))
            .map(|row| row.split('\t').collect::<Vec<_>>());
        let row = rows.find(|row| row[1] == kind && row[4] == name);
        row.unwrap()[0].to_owned()
    };
    let file = format!("{}:src/lib.rs", id("via", ""));
    let rows = format!("# fair-ties 1\n{}\t{file}\tA\tcarries\n", id("const", "a"));
    let tied = keyed(&repo, &keyed_head, &[("design/meta/ties.tsv", &rows)]);
    let at = repo.at(&tied).unwrap();
    let joined = at.at().unwrap();
    let checked = joined.design().check(joined.findings().unwrap());
    let codes: Vec<String> = (checked.findings().iter())
        .map(|found| found.key().code.to_string())
        .collect();
    assert_eq!(codes, ["deliver.path"]);
}

/// A commit on `onto` of `files`, then one of the ids rows its design lacks.
fn keyed(
    repo: &Repository,
    onto: &ProjectCommit<impl crate::Whole>,
    files: &[(&str, &str)],
) -> ReadCommit {
    let diff: Diff = (files.iter())
        .map(|(at, text)| {
            (
                path(at),
                Some(file(repo.put(&Whole((*text).to_owned())).unwrap())),
            )
        })
        .collect();
    let written = built(repo, onto, &diff);
    let at = repo.at(&written).unwrap();
    let files = at.minted(None).unwrap().unwrap_or(at);
    let message = NewMessage::new("Carry a change").cause(&Cause::reason(Run));
    repo.commit_of(&files, &[&written], &message).unwrap()
}

#[test]
fn a_three_way_merge_keeps_the_keys_both_sides_minted_where_git_conflicts_on_their_rows() {
    let dir = repo(&[("design/project.fair", "# fair 1.0\n")]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let base = repo.head().unwrap();
    let ours = keyed(
        &repo,
        &base,
        &[("design/project.fair", "# fair 1.0\nconst a: int = 1\n")],
    );
    let theirs = keyed(
        &repo,
        &base,
        &[("design/other.fair", "# fair\nconst c: int = 2\n")],
    );
    let both = [ours.id().to_string(), theirs.id().to_string()];
    assert!(!git_ok(
        dir.path(),
        &["merge-tree", "--write-tree", &both[0], &both[1]]
    ));
    let ids = path("design/meta/ids.tsv");
    let base = repo.at(&base).unwrap();
    let [ours, theirs] = [&ours, &theirs].map(|commit| repo.at(commit).unwrap());
    let brought = ours.merged(&base, &theirs).unwrap().unwrap();
    let table = Whole::printed(brought.change().files()[&TextFile::Ids].as_ref().unwrap()).0;
    let keys = |text: &str| -> BTreeSet<String> {
        (text.lines())
            .filter_map(|row| row.split('\t').next())
            .map(str::to_owned)
            .collect()
    };
    let minted = [&ours, &theirs].map(|side| keys(&text_at(side, &ids).unwrap()));
    assert!(!minted[0].is_empty() && !minted[1].is_empty());
    let merged = keys(&table);
    assert!(minted.iter().all(|side| side.is_subset(&merged)), "{table}");
}

#[test]
fn a_merge_and_a_replay_keep_what_each_side_confirmed_but_a_node_both_confirmed_apart() {
    let dir = repo(&[("design/project.fair", "# fair 1.0\n")]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let table = |rows: &[&str]| format!("# fair-confirmed 1\n\n{}\n", rows.join("\n\n"));
    let confirmed = crate::confirmed_path();
    let side = |onto: &ReadCommit, rows: &[&str]| {
        keyed(&repo, onto, &[(confirmed.as_str(), &table(rows))])
    };
    let base = side(
        &repo.head().unwrap().into(),
        &["aaaaaaa1\t00000001", "aaaaaaa2\t00000002"],
    );
    let ours = side(
        &base,
        &[
            "aaaaaaa1\t0000000a",
            "aaaaaaa2\t00000002",
            "aaaaaaa3\t00000003",
        ],
    );
    let theirs = side(
        &base,
        &[
            "aaaaaaa1\t0000000b",
            "aaaaaaa2\t00000002",
            "aaaaaaa4\t00000004",
        ],
    );
    let both = [ours.id().to_string(), theirs.id().to_string()];
    assert!(!git_ok(
        dir.path(),
        &["merge-tree", "--write-tree", &both[0], &both[1]]
    ));
    let [base, ours, theirs] = [&base, &ours, &theirs].map(|commit| repo.at(commit).unwrap());
    let merged = ours.merged(&base, &theirs).unwrap().unwrap();
    let replayed = ours.replayed(&base, &theirs, &Settled::default());
    for edit in [merged, replayed.unwrap().unwrap()] {
        #[expect(
            clippy::disallowed_methods,
            reason = "the repository's own test builds a tree as a caller would"
        )]
        let brought = ours.with(&edit).unwrap();
        assert_eq!(
            text_at(&brought, &confirmed).unwrap(),
            table(&[
                "aaaaaaa2\t00000002",
                "aaaaaaa3\t00000003",
                "aaaaaaa4\t00000004"
            ])
        );
    }
}

#[test]
fn a_table_of_confirmations_that_does_not_read_reaches_no_other_tree_and_its_repair_does() {
    let dir = repo(&[("design/project.fair", "# fair 1.0\n")]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let confirmed = crate::confirmed_path();
    let one = Some("# fair-confirmed 1\n\naaaaaaa1\t00000001\n");
    let two = Some("# fair-confirmed 1\n\naaaaaaa1\t00000001\n\naaaaaaa2\t00000002\n");
    let added = Some("# fair-confirmed 1\n\naaaaaaa2\t00000002\n");
    let broken = Some("aaaaaaa1\n");
    let head: ReadCommit = repo.head().unwrap().into();
    let at = |text: Option<&str>| {
        let table = text.map(|text| file(repo.put(&Whole(text.to_owned())).unwrap()));
        repo.at(&built(
            &repo,
            &head,
            &Diff::from([(confirmed.clone(), table)]),
        ))
        .unwrap()
    };
    // The base, ours, theirs, and what a merge gives: none where it is a conflict.
    for (sides, merges) in [
        ([broken, broken, one], Some(one)),
        ([one, two, broken], None),
        ([one, broken, two], None),
        ([one, one, broken], None),
        ([one, one, None], Some(None)),
        ([one, two, None], Some(added)),
        ([None, None, one], Some(one)),
    ] {
        let [base, ours, theirs] = sides.map(at);
        let given = |edit: &crate::TreeEdit| {
            #[expect(
                clippy::disallowed_methods,
                reason = "the repository's own test builds a tree as a caller would"
            )]
            let brought = ours.with(edit).unwrap();
            text_at(&brought, &confirmed)
        };
        let merged = ours.merged(&base, &theirs).unwrap();
        assert_eq!(
            merged.as_ref().ok().map(given),
            merges.map(|text| text.map(str::to_owned)),
            "{sides:?}"
        );
        if let Err(why) = merged {
            assert_eq!(why.paths(), vec![confirmed.clone()], "{sides:?}");
        }
        let replayed = ours.replayed(&base, &theirs, &Settled::default());
        assert_eq!(
            given(&replayed.unwrap().unwrap()),
            merges.unwrap_or(sides[1]).map(str::to_owned),
            "{sides:?}"
        );
    }
}

#[test]
fn a_design_is_read_once_whatever_tree_holds_its_files_and_again_once_they_change() {
    let dir = repo(&[("design/project.fair", PROJECT), ("a.txt", "one")]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let head: ReadCommit = repo.head().unwrap().into();
    let read = |commit: &ReadCommit| repo.at(commit).unwrap().design().map(|_| ()).unwrap();
    read(&head);
    let outputs = change(&repo, &head, "two");
    read(&outputs);
    read(&head);
    assert_eq!(repo.designs_read(), 1);
    let blob = repo.put(&Whole("# fair 1.0\n".to_owned())).unwrap();
    let edited = built(
        &repo,
        &outputs,
        &Diff::from([(path("design/project.fair"), Some(file(blob)))]),
    );
    read(&edited);
    read(&outputs);
    assert_eq!(repo.designs_read(), 2);
}

#[test]
fn settings_that_name_a_layer_no_kind_gives_are_refused_at_their_line() {
    let dir = repo(&[
        ("design/project.fair", "# fair 1.0\n"),
        (
            "design/meta/settings.toml",
            "[models]\ndrafts = \"haiku\"\n",
        ),
    ]);
    let repo = Repository::open(dir.path(), &opening()).unwrap();
    let head = repo.head().unwrap();
    let refused = repo.at(&head).unwrap().settings().map(|_| ()).unwrap_err();
    assert!(
        matches!(
            refused,
            ProjectError(ProjectFailed::Settings { line: Some(2), .. })
        ),
        "{refused:?}"
    );
}

#[test]
fn adopting_a_native_project_reads_its_design_at_head() {
    let dir = repo(&[("design/project.fair", "# fair 1.0\n")]);
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let started = Repository::start(&claim, &opening()).unwrap();
    let head = started.repository.head().unwrap();
    assert_eq!(
        started
            .repository
            .at(&head)
            .unwrap()
            .settings()
            .unwrap()
            .mode,
        Mode::Native
    );
    assert!(matches!(started.repository.layout, Layout::Native));
    assert_eq!(started.first_tip, None);
    // The claim's runtime folder hides itself from git.
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

#[test]
fn adopting_a_tooled_project_keeps_its_design_local_and_a_land_splits_code_from_design() {
    let dir = repo(&[("a.txt", "a\n")]);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let root = "# fair 1.0\n";
    write(
        dir.path(),
        &[
            ("design/project.fair", root),
            ("design/meta/settings.toml", "mode = \"tooled\"\n"),
        ],
    );
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let started = Repository::start(&claim, &opening()).unwrap();
    let repo = started.repository;
    let head = repo.head().unwrap();
    assert_eq!(
        repo.at(&head).unwrap().settings().unwrap().mode,
        Mode::Tooled
    );
    assert!(matches!(repo.layout, Layout::Tooled(_)));
    assert!(started.first_tip.is_some());
    assert!(repo.design_tip().unwrap().is_some());
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");

    // A change of code and design lands each on its own branch.
    let writer = repo.writer(&claim).unwrap();
    let onto = repo.head().unwrap();
    let change = tooled_change(
        &repo,
        &onto,
        "landed\n",
        &format!("{root}const n: int = 1\n"),
    );
    let begun = writer
        .begin(JournalEntry::Land(key("c1")), change, onto.clone())
        .unwrap();
    let branch = "work".parse::<BranchName>().unwrap();
    let landing = writer.land(begun, &branch).unwrap();
    let view = repo.head().unwrap();
    assert_eq!(landing_end(landing).unwrap(), moved("c1", &view, &onto));
    let laid = repo.laid(&view).unwrap();
    let code_files = git(dir.path(), &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(code_files, "a.txt");
    assert_eq!(
        repo.read_cause::<Why>(&view).unwrap(),
        Some(Cause::reason(Run))
    );
    assert_eq!(repo.design_tip().unwrap(), Some(laid.design));
    let local = read(&dir.path().join("design/project.fair"));
    assert!(local.ends_with("const n: int = 1\n"), "{local}");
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
    write(
        dir,
        &[
            (
                "design/project.fair",
                "# fair 1.0\nvia deliver.suite { path = \"../suite\" }\n",
            ),
            ("design/meta/settings.toml", "mode = \"tooled\"\n"),
        ],
    );
}

/// The language over the suite kind alone, with git access for these tests.
fn suite_opening() -> Opening {
    let kinds = fair_lang::Kinds::new(vec![(&SUITE, Vec::new())]).unwrap();
    Opening::over(kinds, caller()).unwrap()
}

/// A tooled job started on `work` in a repository of `files`, whose design declares a suite on `suite/`.
fn suite_job(files: &[(&str, &str)]) -> (fair_os::Scratch, Repository, Claim) {
    let dir = repo(files);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    write_suite_design(dir.path());
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let repo = Repository::start(&claim, &suite_opening())
        .unwrap()
        .repository;
    (dir, repo, claim)
}

/// Lands `files` on `branch` as the change keyed `name`, built on HEAD's view; gives the view it landed as.
fn land_files(
    repo: &Repository,
    claim: &Claim,
    (branch, name): (&str, &str),
    files: &[(&str, &str)],
) -> ViewCommit {
    let writer = repo.writer(claim).unwrap();
    let onto = repo.head().unwrap();
    let change = keyed(repo, &onto, files);
    let begun = writer.begin(JournalEntry::Land(key(name)), change, onto.clone());
    let branch = branch.parse::<BranchName>().unwrap();
    let landing = writer.land(begun.unwrap(), &branch).unwrap();
    let view = repo.head().unwrap();
    assert_eq!(landing_end(landing).unwrap(), moved(name, &view, &onto));
    view
}

/// The paths the commit `commit` changed, as git in `dir` lists them.
fn changed_in(dir: &Path, commit: &str) -> BTreeSet<String> {
    let listed = git(dir, &["show", "--name-only", "--format=", commit]);
    listed.lines().map(str::to_owned).collect()
}

#[test]
fn a_tooled_land_keeps_a_covering_folder_the_job_branch_does_not_hold_off_the_code_branch() {
    let (dir, repo, claim) = suite_job(&[("a.txt", "a\n")]);
    let files = [
        ("a.txt", "landed\n"),
        ("suite/one.spec", "spec\n"),
        ("suite/two/rows.txt", "rows\n"),
    ];
    land_files(&repo, &claim, ("work", "c1"), &files);
    // The code commit holds the code alone, and the design commit the folder's files.
    let code_files = git(dir.path(), &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(code_files, "a.txt");
    let design = repo.design_tip().unwrap().unwrap();
    let design_files = changed_in(dir.path(), &design.id().to_string());
    let folder = ["suite/one.spec", "suite/two/rows.txt"].map(str::to_owned);
    assert!(
        design_files.is_superset(&BTreeSet::from(folder)),
        "{design_files:?}"
    );
    // The checkout holds the folder's files, which the local exclude file hides.
    assert_eq!(read(&dir.path().join("suite/one.spec")), "spec\n");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

#[test]
fn a_tooled_land_writes_a_covering_folder_the_job_branch_holds_a_file_of_as_an_output() {
    let (dir, repo, claim) = suite_job(&[("a.txt", "a\n"), ("suite/held.txt", "held\n")]);
    let files = [("a.txt", "landed\n"), ("suite/one.spec", "spec\n")];
    land_files(&repo, &claim, ("work", "c1"), &files);
    let code_files = git(dir.path(), &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(code_files, "a.txt\nsuite/one.spec");
    let design = repo.design_tip().unwrap().unwrap();
    let design_files = changed_in(dir.path(), &design.id().to_string());
    assert!(
        !design_files.iter().any(|path| path.starts_with("suite/")),
        "{design_files:?}"
    );
}

#[test]
fn an_unmoved_tooled_land_brings_a_kept_folders_file_back() {
    let (stale, landed) = {
        let (dir, repo, claim) = suite_job(&[("a.txt", "a\n")]);
        let landed = land_files(
            &repo,
            &claim,
            ("work", "c1"),
            &[("suite/one.spec", "one\n")],
        );
        // A second land ends after it wrote the folder's file and before its refs move.
        let stale = keyed(&repo, &landed, &[("suite/one.spec", "two\n")]);
        let writer = repo.writer(&claim).unwrap();
        writer
            .begin(JournalEntry::Land(key("c2")), stale.clone(), landed.clone())
            .unwrap();
        write(dir.path(), &[("suite/one.spec", "two\n")]);
        (stale, (dir, landed))
    };
    let (dir, landed) = landed;
    let repo = Repository::open(dir.path(), &suite_opening()).unwrap();
    let claim = Repository::claim(dir.path()).unwrap().unwrap();
    let writer = repo.writer(&claim).unwrap();
    let work = "work".parse::<BranchName>().unwrap();
    let lost = writer.moved_already(JournalEntry::Land(key("c2")), &stale, &landed, &work);
    assert_eq!(lost.unwrap(), LandRun::Unmoved);
    assert_eq!(read(&dir.path().join("suite/one.spec")), "one\n");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

#[test]
fn a_finish_refuses_an_uncommitted_edit_in_a_kept_folder_unless_it_drops_the_design() {
    let (dir, repo, claim) = suite_job(&[("a.txt", "a\n")]);
    let view = land_files(
        &repo,
        &claim,
        ("work", "c1"),
        &[("suite/one.spec", "one\n")],
    );
    write(dir.path(), &[("suite/one.spec", "mine\n")]);
    let branch = "work".parse::<BranchName>().unwrap();
    let refused = repo.may_finish(&branch, &view, DesignAtFinish::Merge, &[]);
    match refused {
        Err(ProjectError(ProjectFailed::Refused(ProjectRefused::UncommittedDesign { paths }))) => {
            assert_eq!(paths, [path("suite/one.spec")]);
        }
        other => panic!("{other:?}"),
    }
    let dropped = repo.may_finish(&branch, &view, DesignAtFinish::Drop, &[]);
    assert!(dropped.is_ok(), "{dropped:?}");
}

#[test]
fn a_finish_merges_a_kept_folder_into_the_design_main_and_the_next_job_lays_it_off_its_branch() {
    let dir = repo(&[("a.txt", "a\n")]);
    let main = &Disk::resolved(dir.path()).unwrap().unwrap();
    git(main, &["switch", "-q", "-c", "person"]);
    write_suite_design(main);
    let claim = Repository::claim(main).unwrap().unwrap();
    Repository::start(&claim, &suite_opening()).unwrap();
    drop(claim);
    let beside = fair_os::Scratch::new().unwrap();
    let worktree = |name: &str| {
        let at = beside.path().join(name);
        let at_path = at.display().to_string();
        let add = ["worktree", "add", "-q", "-b", name, &at_path, "main"];
        git(main, &add);
        at
    };
    // The first job lands the folder's files and finishes.
    let one = worktree("one");
    let claim = Repository::claim(&one).unwrap().unwrap();
    let repo = Repository::start(&claim, &suite_opening())
        .unwrap()
        .repository;
    land_files(
        &repo,
        &claim,
        ("one", "c1"),
        &[("suite/one.spec", "spec\n")],
    );
    let (carried, _) = repo.head_on().unwrap();
    let branch = "one".parse::<BranchName>().unwrap();
    let resolve = beside.path().join("resolve");
    let finish = repo.finish_design(&branch, DesignAtFinish::Merge, &carried, &resolve);
    let writer = repo.writer(&claim).unwrap();
    let finished = writer.apply_finish(main, finish.unwrap().unwrap()).unwrap();
    assert!(
        matches!(finished.end, DesignEnded(DesignOutcome::Merged(_))),
        "{finished:?}"
    );
    let merged = git(main, &["show", "refs/fair/design/main:suite/one.spec"]);
    assert_eq!(merged, "spec");
    // A second job starts from the design main with the folder laid, and its code branch holds none of it.
    let two = worktree("two");
    let claim = Repository::claim(&two).unwrap().unwrap();
    Repository::start(&claim, &suite_opening()).unwrap();
    assert_eq!(read(&two.join("suite/one.spec")), "spec\n");
    assert_eq!(git(&two, &["status", "--porcelain"]), "");
    assert_eq!(
        git(&two, &["ls-tree", "-r", "--name-only", "HEAD"]),
        "a.txt"
    );
}

/// A repository whose checkout started once and whose job on `one`, in a worktree, landed `suite/one.spec`: the repository's folder, the folder of the worktree and of the merge's copies, and the job.
fn finishing_job() -> (fair_os::Scratch, fair_os::Scratch, (Claim, Repository)) {
    let dir = repo(&[("a.txt", "a\n")]);
    let main = dir.path();
    git(main, &["switch", "-q", "-c", "person"]);
    write_suite_design(main);
    let claim = Repository::claim(main).unwrap().unwrap();
    Repository::start(&claim, &suite_opening()).unwrap();
    drop(claim);
    let beside = fair_os::Scratch::new().unwrap();
    let one = beside.path().join("one");
    let at_path = one.display().to_string();
    git(
        main,
        &["worktree", "add", "-q", "-b", "one", &at_path, "main"],
    );
    let claim = Repository::claim(&one).unwrap().unwrap();
    let started = Repository::start(&claim, &suite_opening()).unwrap();
    let repo = started.repository;
    let files = [("suite/one.spec", "spec\n")];
    land_files(&repo, &claim, ("one", "c1"), &files);
    (dir, beside, (claim, repo))
}

#[test]
fn a_finish_never_drops_a_design_commit_made_after_it_was_decided() {
    let (dir, beside, (claim, repo)) = finishing_job();
    let main = &Disk::resolved(dir.path()).unwrap().unwrap();
    let branch = "one".parse::<BranchName>().unwrap();
    let resolve = beside.path().join("resolve");
    let decide = || repo.decide_finish(&branch, DesignAtFinish::Merge, &[], &resolve);
    let writer = repo.writer(&claim).unwrap();
    let edit = |text: &str| {
        write(&beside.path().join("one"), &[("suite/one.spec", text)]);
        writer.commit_local(None, &[]).unwrap()
    };
    let refused = |finish| match writer.finish_job(finish, main, repo.job(), &resolve) {
        Err(ProjectError(ProjectFailed::Refused(refused))) => refused,
        other => panic!("{other:?}"),
    };
    let merged = || git(main, &["show", "refs/fair/design/main:suite/one.spec"]);
    let design = format!("refs/fair/design/jobs/{}", repo.job());

    let decided = decide().unwrap();
    let later = edit("a later edit\n");
    assert_eq!(refused(decided), ProjectRefused::JobDesignMoved);
    assert_eq!(
        git(main, &["rev-parse", &design]),
        later.id().to_string(),
        "the job's design branch stays"
    );
    // Decided again, the finish takes the commit, and a retry of an apply that ended after its refs moved goes on.
    let decided = decide().unwrap();
    let again = decided.clone();
    writer.apply_finish(main, decided.unwrap()).unwrap();
    assert_eq!(merged(), "a later edit");
    assert!(!git_ok(main, &["rev-parse", "-q", "--verify", &design]));
    writer
        .finish_job(again, main, repo.job(), &resolve)
        .unwrap();
}

#[test]
fn a_finish_whose_merge_the_design_main_moved_on_from_counts_as_applied() {
    let (dir, beside, (claim, repo)) = finishing_job();
    let main = &Disk::resolved(dir.path()).unwrap().unwrap();
    let branch = "one".parse::<BranchName>().unwrap();
    let resolve = beside.path().join("resolve");
    let finish = repo.decide_finish(&branch, DesignAtFinish::Merge, &[], &resolve);
    let finish = finish.unwrap();
    let writer = repo.writer(&claim).unwrap();
    writer.apply_finish(main, finish.clone().unwrap()).unwrap();
    // Another job's finish moves the design main on before this one is applied again.
    let design_main = "refs/fair/design/main";
    let tree = format!("{design_main}^{{tree}}");
    let next = git(
        main,
        &["commit-tree", &tree, "-p", design_main, "-m", "Next"],
    );
    git(main, &["update-ref", design_main, &next]);
    writer
        .finish_job(finish, main, repo.job(), &resolve)
        .unwrap();
    assert_eq!(git(main, &["rev-parse", design_main]), next);
}

#[test]
#[expect(clippy::too_many_lines, reason = "one story of three jobs")]
fn a_main_checkout_that_ran_a_code_only_job_keeps_another_jobs_design_when_a_third_finishes() {
    let dir = repo(&[("a.txt", "a\n")]);
    let main = &Disk::resolved(dir.path()).unwrap().unwrap();
    git(main, &["switch", "-q", "-c", "two"]);
    let root = "# fair 1.0\n";
    write(
        main,
        &[
            ("design/project.fair", root),
            ("design/meta/settings.toml", "mode = \"tooled\"\n"),
        ],
    );
    let beside = fair_os::Scratch::new().unwrap();
    let resolve = beside.path().join("resolve");
    // A job in a worktree lands a design edit with its keys and finishes.
    let job = |name: &str, files: &[(&str, &str)]| -> (ReadCommit, DesignFinished) {
        let at = beside.path().join(name);
        let at_path = at.display().to_string();
        git(
            main,
            &["worktree", "add", "-q", "-b", name, &at_path, "main"],
        );
        let claim = Repository::claim(&at).unwrap().unwrap();
        let started = Repository::start(&claim, &opening());
        let repo = started.unwrap().repository;
        let writer = repo.writer(&claim).unwrap();
        let onto = repo.head().unwrap();
        let change = keyed(&repo, &onto, files);
        let begun = writer
            .begin(JournalEntry::Land(key("c1")), change.clone(), onto.clone())
            .unwrap();
        let branch = name.parse::<BranchName>().unwrap();
        let landing = writer.land(begun, &branch).unwrap();
        let view = repo.head().unwrap();
        assert_eq!(landing_end(landing).unwrap(), moved("c1", &view, &onto));
        let (carried, _) = repo.head_on().unwrap();
        let finish = repo.finish_design(&branch, DesignAtFinish::Merge, &carried, &resolve);
        let finished = writer.apply_finish(main, finish.unwrap().unwrap()).unwrap();
        assert!(
            matches!(finished.end, DesignEnded(DesignOutcome::Merged(_))),
            "{finished:?}"
        );
        (change, finished)
    };

    // The second job runs in the main checkout, changes no design, and finishes after the first.
    let claim = Repository::claim(main).unwrap().unwrap();
    let started = Repository::start(&claim, &opening());
    let two = started.unwrap().repository;
    let (one, _) = job(
        "one",
        &[
            ("design/project.fair", "# fair 1.0\nconst a: int = 1\n"),
            (
                "design/meta/ties.tsv",
                "# fair-ties 1\n0000000a\tappcrate:src/a.rs\t\tplaces\thost\n",
            ),
        ],
    );
    let (carried, _) = two.head_on().unwrap();
    let branch = "two".parse::<BranchName>().unwrap();
    let finish = two.finish_design(&branch, DesignAtFinish::Merge, &carried, &resolve);
    let writer = two.writer(&claim).unwrap();
    let finished = writer.apply_finish(main, finish.unwrap().unwrap());
    assert_eq!(finished.unwrap().end, DesignEnded::NOTHING);
    drop(writer);
    drop(claim);
    let ties = "design/meta/ties.tsv";
    let table_rows = read(&main.join(ties));
    // The person edits a file the third job leaves alone, keys its new node, and half writes another.
    let mine = "# fair 1.0\nconst a: int = 1\nconst   mine: int = 3\n";
    let half = "# fair\nconst b: int =\n";
    let ids = path("design/meta/ids.tsv");
    let keyed_mine = keyed(&two, &one, &[("design/project.fair", mine)]);
    let my_rows = text_at(&two.at(&keyed_mine).unwrap(), &ids).unwrap();
    write(
        main,
        &[
            ("design/project.fair", mine),
            ("design/half.fair", half),
            ("design/meta/ids.tsv", &my_rows),
        ],
    );
    let (three, finished) = job(
        "three",
        &[("design/other.fair", "# fair\nconst c: int = 2\n")],
    );

    // The main checkout holds every job's text, the person's edit as written, the half written file alone, and the keys of every side.
    let took: Vec<_> = (finished.follows.iter())
        .filter_map(|following| match &following.took.0 {
            TookAs::Laid(laid) => Some((laid.left.clone(), laid.unsettled.clone())),
            _ => None,
        })
        .collect();
    assert!(
        took.contains(&(vec![path("design/half.fair")], Vec::new())),
        "{finished:?}"
    );
    assert_eq!(read(&main.join("design/project.fair")), mine);
    assert_eq!(read(&main.join("design/half.fair")), half);
    let other = read(&main.join("design/other.fair"));
    assert!(other.contains("const c: int = 2"), "{other}");
    let table = read(&main.join("design/meta/ids.tsv"));
    for side in [&one, &three, &keyed_mine] {
        let rows = text_at(&two.at(side).unwrap(), &ids).unwrap();
        assert!(
            rows.lines()
                .all(|row| table.lines().any(|line| line == row)),
            "{table}"
        );
    }

    // Confirmations that do not read stay as the person left them, and once they read, the rows of both sides reach them.
    let confirmed = "design/meta/confirmed.tsv";
    let compared = |rows: &[&str]| format!("# fair-confirmed 1\n\n{}\n", rows.join("\n\n"));
    let (theirs, own) = ("aaaaaaa1\t00000001", "aaaaaaa2\t00000002");
    write(main, &[(confirmed, "aaaaaaa2\n")]);
    let (_, finished) = job("compared", &[(confirmed, &compared(&[theirs]))]);
    let left = (finished.follows.iter()).any(
        |following| matches!(&following.took.0, TookAs::Laid(laid) if laid.left.contains(&path(confirmed)) && laid.unsettled.is_empty()),
    );
    assert!(left, "{finished:?}");
    assert_eq!(read(&main.join(confirmed)), "aaaaaaa2\n");
    write(main, &[(confirmed, &compared(&[own]))]);
    job(
        "again",
        &[("design/again.fair", "# fair\nconst e: int = 5\n")],
    );
    assert_eq!(read(&main.join(confirmed)), compared(&[theirs, own]));

    // A table the person left holding conflict markers stays as they left it, and the next laying lays every other file.
    let marked =
        |rows: &str| format!("<<<<<<< the design laid now\n{rows}=======\n>>>>>>> your edits\n");
    let (marked_ids, marked_ties) = (marked(&table), marked(&table_rows));
    write(main, &[(ids.as_str(), &marked_ids), (ties, &marked_ties)]);
    let (_, finished) = job(
        "four",
        &[("design/four.fair", "# fair\nconst d: int = 4\n")],
    );
    let unsettled = (finished.follows.iter()).any(
        |following| matches!(&following.took.0, TookAs::Laid(laid) if laid.unsettled == [ids.clone(), path(ties)]),
    );
    assert!(unsettled, "{finished:?}");
    assert_eq!(read(&main.join(ids.as_str())), marked_ids);
    assert_eq!(read(&main.join(ties)), marked_ties);
    assert!(Disk::exists(&main.join("design/four.fair")));
}

#[test]
fn a_finish_takes_a_resolved_copy_of_a_table_only_once_it_reads() {
    let dir = repo(&[("a.txt", "a\n")]);
    let main = &Disk::resolved(dir.path()).unwrap().unwrap();
    git(main, &["switch", "-q", "-c", "person"]);
    write(
        main,
        &[
            ("design/project.fair", "# fair 1.0\n"),
            ("design/meta/settings.toml", "mode = \"tooled\"\n"),
        ],
    );
    let claim = Repository::claim(main).unwrap().unwrap();
    Repository::start(&claim, &opening()).unwrap();
    drop(claim);
    let beside = fair_os::Scratch::new().unwrap();
    let resolve = beside.path().join("resolve");
    let ties = "design/meta/ties.tsv";
    let row = |recorder: &str| {
        format!("# fair-ties 1\n0000000a\tappcrate:src/a.rs\t\tplaces\t{recorder}\n")
    };
    let confirmed = "design/meta/confirmed.tsv";
    let compared = "# fair-confirmed 1\n\naaaaaaa1\t00000001\n";
    // Two jobs from one design each land their own row of one link, and one of them confirmations that do not read.
    let jobs = ["one", "two"].map(|name| {
        let at = beside.path().join(name);
        let at_path = at.display().to_string();
        let worktree = ["worktree", "add", "-q", "-b", name, &at_path];
        git(main, &[&worktree[..], &["main"]].concat());
        let claim = Repository::claim(&at).unwrap().unwrap();
        let started = Repository::start(&claim, &opening());
        let repo = started.unwrap().repository;
        let writer = repo.writer(&claim).unwrap();
        let onto = repo.head().unwrap();
        let (recorder, held) = if name == "one" {
            ("host", compared)
        } else {
            ("worker", "aaaaaaa1\n")
        };
        let files = [
            ("design/project.fair", "# fair 1.0\n"),
            (ties, &row(recorder)),
            (confirmed, held),
        ];
        let change = keyed(&repo, &onto, &files);
        let begun = writer.begin(JournalEntry::Land(key("c1")), change, onto.clone());
        let branch = name.parse::<BranchName>().unwrap();
        let landing = writer.land(begun.unwrap(), &branch).unwrap();
        let view = repo.head().unwrap();
        assert_eq!(landing_end(landing).unwrap(), moved("c1", &view, &onto));
        drop(writer);
        (claim, repo, branch)
    });
    let finish = |(claim, repo, branch): &(Claim, Repository, BranchName)| {
        let (carried, _) = repo.head_on().unwrap();
        let finish = repo
            .finish_design(branch, DesignAtFinish::Merge, &carried, &resolve)?
            .unwrap();
        repo.writer(claim).unwrap().apply_finish(main, finish)
    };
    let [one, two] = &jobs;
    assert!(matches!(
        finish(one).unwrap().end,
        DesignEnded(DesignOutcome::Merged(_))
    ));
    let refused = |result: Result<DesignFinished, ProjectError>| match result {
        Err(ProjectError(ProjectFailed::Refused(refused))) => refused,
        other => panic!("{other:?}"),
    };
    assert!(matches!(
        refused(finish(two)),
        ProjectRefused::Conflicts { .. }
    ));
    // A copy that keeps one side's row but the line between the sides holds the finish.
    let copy = resolve.join(ties);
    copy.write_whole(&Whole(format!("{}=======\n", row("worker"))))
        .unwrap();
    assert!(
        matches!(refused(finish(two)), ProjectRefused::MarkersLeft { paths, .. } if paths == [path(confirmed), path(ties)])
    );
    copy.write_whole(&Whole(row("worker"))).unwrap();
    assert!(
        matches!(refused(finish(two)), ProjectRefused::MarkersLeft { paths, .. } if paths == [path(confirmed)])
    );
    (resolve
        .join(confirmed)
        .write_whole(&Whole(compared.to_owned())))
    .unwrap();
    assert!(matches!(
        finish(two).unwrap().end,
        DesignEnded(DesignOutcome::Merged(_))
    ));
    let landed = git(main, &["show", &format!("refs/fair/design/main:{ties}")]);
    // The table lands as its writer writes it, at version 2.
    assert_eq!(
        landed,
        row("worker")
            .replace("# fair-ties 1", "# fair-ties 2")
            .trim_end()
    );
}

#[test]
fn machine_settings_come_from_the_checkout_then_the_main_checkout_then_the_defaults() {
    let (dir, main) = (
        fair_os::Scratch::new().unwrap(),
        fair_os::Scratch::new().unwrap(),
    );
    let caps = |root: &Path| Machine::read(root, main.path()).unwrap().worker_cap.get();
    assert_eq!(caps(dir.path()), 4);
    let write = |root: &Path, text: &str| {
        let runtime = RuntimeDir::of(root);
        fair_os::Disk::make_dir(runtime.path()).unwrap();
        (runtime.path().join(crate::machine::LOCAL))
            .write_whole(&Whole(text.to_owned()))
            .unwrap();
    };
    write(main.path(), "worker_cap = 6\n");
    assert_eq!(caps(dir.path()), 6);
    write(dir.path(), "\nworker_cap = 2\ncheck_timeout_secs = 90\n");
    assert_eq!(caps(dir.path()), 2);
    write(dir.path(), "\nworker_cap = 0\n");
    assert!(matches!(
        Machine::read(dir.path(), main.path()),
        Err(ProjectError(ProjectFailed::Settings { line: Some(2), .. }))
    ));
}

/// The language's test kinds of a crate and its workspace, which the lift declares folders of.
fn kinds() -> LiftKinds {
    LiftKinds::new(
        &fair_lang::fixture::CRATE,
        &fair_lang::fixture::TIES_ONLY,
        &fair_lang::fixture::WORKSPACE,
    )
    .unwrap()
}

#[test]
fn a_lift_into_a_design_fmt_would_rewrite_refuses_until_it_is_normalized() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[package]\nname = \"base\"\n"),
            ("src/lib.rs", "pub struct Path(pub u32);\n"),
            ("design/notes/notes.fair", "#fair\nrecord note{text:text}\n"),
        ],
    );
    let design = top.path().join("design");
    let folder = Folder::read(&design, &opening()).unwrap();
    let refused = folder.lift(
        &LiftScope::krate(RepoDir::TOP),
        LiftReach::Surface,
        kinds(),
        None,
    );
    let Err(ProjectError(ProjectFailed::LiftRefused { files: named })) = refused else {
        panic!("{refused:?}");
    };
    let normalized = folder.normalized().unwrap();
    assert_eq!(
        named,
        normalized.files().map(|(file, _)| file).collect::<Vec<_>>()
    );
    normalized.write(&design).unwrap();
    let folder = Folder::read(&design, &opening()).unwrap();
    assert!(folder.normalized().unwrap().is_empty());
    let added = folder
        .lift(
            &LiftScope::krate(RepoDir::TOP),
            LiftReach::Surface,
            kinds(),
            None,
        )
        .unwrap();
    let mut files = added.writes().files();
    assert!(files.any(|(file, _)| file.is_ties()), "{added:?}");
}

#[test]
fn normalized_sorts_ties_and_lift_refuses_unsorted_ties_naming_file() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("Cargo.toml", "[package]\nname = \"base\"\n"),
            ("src/lib.rs", "pub struct Path(pub u32);\n"),
            (
                "design/notes/notes.fair",
                "# fair\n\nrecord note { text: text }\n",
            ),
        ],
    );
    let design = top.path().join("design");
    // Normalize first so only ties.tsv will trigger normalization below.
    let folder = Folder::read(&design, &opening()).unwrap();
    folder.normalized().unwrap().write(&design).unwrap();
    // Write an unsorted ties.tsv with an out-of-order second row.
    let later = "0000000z\t00000001:src/lib.rs\tPath\tcarries\tworker";
    let earlier = "0000000a\t00000001:src/lib.rs\tPath\tcarries\thost";
    write(
        top.path(),
        &[(
            "design/meta/ties.tsv",
            &format!("# fair-ties 1\n{later}\n{earlier}\n"),
        )],
    );
    let folder = Folder::read(&design, &opening()).unwrap();
    let refused = folder.lift(
        &LiftScope::krate(RepoDir::TOP),
        LiftReach::Surface,
        kinds(),
        None,
    );
    let Err(ProjectError(ProjectFailed::LiftRefused { files: named })) = refused else {
        panic!("expected LiftRefused naming ties.tsv, got {refused:?}");
    };
    assert_eq!(named.len(), 1);
    assert!(named[0].is_ties());

    let normalized = folder.normalized().unwrap();
    normalized.write(&design).unwrap();
    let Whole(rewritten) = fair_os::Disk::read::<Whole>(&design.join("meta/ties.tsv"))
        .unwrap()
        .present()
        .unwrap()
        .unwrap();
    assert_eq!(rewritten, format!("# fair-ties 2\n{earlier}\n{later}\n"));

    let folder = Folder::read(&design, &opening()).unwrap();
    assert!(folder.normalized().unwrap().is_empty());
    let added = folder
        .lift(
            &LiftScope::krate(RepoDir::TOP),
            LiftReach::Surface,
            kinds(),
            None,
        )
        .unwrap();
    let mut files = added.writes().files();
    assert!(files.any(|(file, _)| file.is_ties()), "{added:?}");
}

#[test]
fn files_trait_object_from_code_files_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Box<dyn fair_base::Files>>();
}

#[test]
fn folder_and_snapshot_write_files_return_next_revision_with_changes() {
    use fair_base::{FileWrites, FilesWrite as _, PathChange};

    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[("design/notes/notes.fair", "#fair\nrecord note{text:text}\n")],
    );
    let design_dir = top.path().join("design");
    let folder = Folder::read(&design_dir, &opening()).unwrap();
    let normalized = folder.normalized().unwrap();
    let next_folder = folder.write(&normalized).unwrap();
    let folder_changes = next_folder.changes().unwrap();
    assert_eq!(
        folder_changes.get(&path("design/notes/notes.fair")),
        Some(PathChange::Changed)
    );
    assert_eq!(
        folder_changes.get(&path("design/meta/ids.tsv")),
        Some(PathChange::Added)
    );
    assert!(next_folder.normalized().unwrap().is_empty());

    let repo_dir = fair_os::Scratch::new().unwrap();
    let repo_files = &[("a.txt", "one\n"), ("b.txt", "two\n")];
    git(repo_dir.path(), &["init", "-b", "main"]);
    write(repo_dir.path(), repo_files);
    git(repo_dir.path(), &["add", "."]);
    git(repo_dir.path(), &["commit", "-m", "initial"]);
    let repo = Repository::open(repo_dir.path(), &opening()).unwrap();
    let head = repo.head_born().unwrap().unwrap();
    let snap0 = repo.at(&head).unwrap();
    assert!(snap0.changes().is_none());

    let mut writes = FileWrites::new();
    writes
        .write(path("a.txt"), &Whole("updated\n".to_owned()))
        .unwrap();
    writes
        .write(path("c.txt"), &Whole("three\n".to_owned()))
        .unwrap();
    writes.remove(path("b.txt"));
    let snap1 = snap0.write_files(&writes).unwrap();

    let changes = snap1.changes().unwrap();
    assert_eq!(changes.get(&path("a.txt")), Some(PathChange::Changed));
    assert_eq!(changes.get(&path("b.txt")), Some(PathChange::Removed));
    assert_eq!(changes.get(&path("c.txt")), Some(PathChange::Added));
    assert_eq!(snap1.changes_since(&snap0).unwrap(), *changes);
    assert_eq!(
        text_at(&snap1, &path("a.txt")).as_deref(),
        Some("updated\n")
    );
    assert_eq!(text_at(&snap1, &path("c.txt")).as_deref(), Some("three\n"));
    assert!(!snap1.is_file(&path("b.txt")).unwrap());
}

/// No layer, so no outline.
struct NoOutlines;

impl crate::Outlines for NoOutlines {
    fn outlines(
        &self,
        _: &crate::Folder,
        _: &BTreeSet<fair_base::PartKey>,
    ) -> Result<Vec<fair_base::Outlined>, fair_lang::FindingWords> {
        Ok(Vec::new())
    }
}

#[test]
fn shape_with_no_scope_reads_the_whole_design_and_diff_review_and_trace_answer() {
    let top = fair_os::Scratch::new().unwrap();
    write(
        top.path(),
        &[
            ("design/a/a.fair", "# fair\nrecord first { x: int }\n"),
            ("design/b/b.fair", "# fair\nrecord second { y: int }\n"),
        ],
    );
    let design = top.path().join("design");
    let open = opening();
    let folder = Folder::read(&design, &open).unwrap();
    folder.normalized().unwrap().write(&design).unwrap();
    let folder = Folder::read(&design, &open).unwrap();

    let answer_of = |op: crate::ToolOp| -> String {
        let call = crate::ToolCall { op };
        let said = folder.answer(&open, &call, false, &NoOutlines).unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        said.print(false, &mut out, &mut err).unwrap();
        let err = Whole::read_bytes(&err).unwrap().0;
        assert!(said.ok(), "{err}");
        assert!(err.is_empty(), "{err}");
        Whole::read_bytes(&out).unwrap().0
    };

    // Shape with no scope counts both folders; scoped to `a` counts only `a`.
    let whole = answer_of(crate::ToolOp::Shape {
        scope: None,
        list: None,
    });
    assert!(
        whole.contains("a/a.fair") && whole.contains("b/b.fair"),
        "{whole}"
    );
    let scoped = answer_of(crate::ToolOp::Shape {
        scope: Some("a".parse().unwrap()),
        list: None,
    });
    assert!(
        scoped.contains("a/a.fair") && !scoped.contains("b/b.fair"),
        "{scoped}"
    );

    // Trace carries the language's worded design steps alongside ids, ties and code.
    let traced = answer_of(crate::ToolOp::Trace {
        node: "a.first".parse().unwrap(),
    });
    assert!(
        traced.contains("ok design a.first: no rule reads it"),
        "{traced}"
    );
    assert!(
        traced.contains("ok ids a.first: it has a row in meta/ids.tsv"),
        "{traced}"
    );

    // Diff and review load the other design before asking.
    let other = fair_os::Scratch::new().unwrap();
    write(
        other.path(),
        &[
            ("design/a/a.fair", "# fair\nrecord first { x: text }\n"),
            ("design/b/b.fair", "# fair\nrecord second { y: int }\n"),
            ("design/meta/ids.tsv", &read(&design.join("meta/ids.tsv"))),
        ],
    );
    let diff = answer_of(crate::ToolOp::Diff {
        after: other.path().join("design"),
    });
    assert!(
        diff.contains("edited record a.first: record first { x: int } ⇒ record first { x: text }"),
        "{diff}"
    );
    let review = answer_of(crate::ToolOp::Review {
        names: vec!["a.first".parse().unwrap()],
        base: other.path().join("design"),
        code: None,
    });
    assert!(review.contains("# review brief"), "{review}");
    assert!(
        review
            .contains("edited record a.first: record first { x: text } ⇒ record first { x: int }"),
        "{review}"
    );
}

#[test]
fn a_poke_lists_what_nothing_notices_of_a_part_or_of_an_edit() {
    let top = fair_os::Scratch::new().unwrap();
    let held = "# fair\nfn held(n: int) → int = n + 1\n  rule adds must then result > n\n";
    write(
        top.path(),
        &[
            (
                "design/a/a.fair",
                "# fair\nfn loose(n: int) → bool = n ≥ 7\n",
            ),
            ("design/b/b.fair", held),
            ("before/b/b.fair", held),
        ],
    );
    let open = opening();
    let folder = Folder::read(&top.path().join("design"), &open).unwrap();
    let said = |call: &str| -> (bool, String) {
        let fair_form::Json(call) = fair_form::Json::read_bytes(call.as_bytes()).unwrap();
        let said = folder.answer(&open, &call, false, &NoOutlines).unwrap();
        (said.ok(), said.to_string())
    };

    let (ok, loose) = said(r#"{"op":"poke","scope":"a"}"#);
    assert!(ok && loose.contains("a.loose"), "{loose}");
    assert!(!loose.contains("b.held"), "{loose}");

    let base = top.path().join("before").display().to_string();
    let (ok, edit) = said(&format!(
        r#"{{"op":"poke","changed":true,"base":"{base}"}}"#
    ));
    assert!(ok && edit.contains("a.loose"), "{edit}");

    let (ok, both) = said(r#"{"op":"poke","scope":"a","changed":true}"#);
    assert!(!ok && both.contains("not both"), "{both}");
    let (ok, none) = said(r#"{"op":"poke","scope":"c"}"#);
    assert!(!ok && none.contains("`c` is no"), "{none}");

    write(top.path(), &[("design/c/c.fair", "# fair\nfn broken(\n")]);
    let folder = Folder::read(&top.path().join("design"), &open).unwrap();
    let whole = fair_form::Json::read_bytes(br#"{"op":"poke"}"#).unwrap().0;
    let said = folder.answer(&open, &whole, false, &NoOutlines).unwrap();
    assert!(!said.ok() && said.to_string().contains("c.fair"), "{said}");
}

#[test]
fn costs_list_each_budgeted_command_costliest_first() {
    let top = fair_os::Scratch::new().unwrap();
    let plans = "# fair\nuse std.cost\n\
        enum plan = free | paid\nenum sub_event = create_card | downgrade\nenum sub_state = open\n\
        const free_limit: int = 50\nconst paid_limit: int = ? where result > free_limit\n\
        record card { n: int, transactions: list[int] }\n\
        record account { state: sub_state, plan: plan, cards_this_month: list[card], \
          fixed_cards: (list[card] where length(self) ≤ 10) }\n\
        var acct: account\n\
        machine subscription over acct.state on sub_event initial open otherwise stay\n  \
          open on create_card\n    \
            | plan = free ∧ length(cards_this_month) < free_limit → stay do add_card\n    \
            | plan = paid ∧ length(cards_this_month) < paid_limit → stay do add_card\n  \
          open on downgrade\n    | plan = paid → stay do to_free\n\
        effect add_card writes cards_this_month\n  \
          rule r_add must then length(cards_this_month') = length(cards_this_month) + 1\n\
        effect to_free writes plan\n  rule r_free must then plan' = free\n\
        fn card_checks(a: account) → set[int]\n  \
          | _ when a.plan = free → (each c ∈ a.cards_this_month · count t ∈ c.transactions · t > 0)\n  \
          | else → {}\n  via cost.budget { within = account }\n\
        fn card_scan(a: account) → set[int]\n  \
          | _ when a.plan = free → (each c ∈ a.cards_this_month · c.n)\n  | else → {}\n  \
          via cost.budget { within = account }\n\
        fn fixed_count(a: account) → int = count c ∈ a.fixed_cards · c.n > 0\n  via cost.budget\n";
    let other = "# fair\nuse std.cost\nrecord bag { zs: list[int] }\n\
        fn deep(g: bag) → set[int] = each z ∈ g.zs · z\n  via cost.budget\n";
    write(
        top.path(),
        &[("design/a/a.fair", plans), ("design/b/b.fair", other)],
    );
    let design = top.path().join("design");
    let open = opening();
    let folder = Folder::read(&design, &open).unwrap();
    folder.normalized().unwrap().write(&design).unwrap();
    let folder = Folder::read(&design, &open).unwrap();
    let printed = |scope: Option<&str>, json: bool| -> Vec<String> {
        let scope = scope.map(|scope| scope.parse().unwrap());
        let call = crate::ToolCall {
            op: crate::ToolOp::Costs { scope },
        };
        let said = folder.answer(&open, &call, false, &NoOutlines).unwrap();
        let mut out = Vec::new();
        said.print(json, &mut out, &mut Vec::new()).unwrap();
        let out = Whole::read_bytes(&out).unwrap().0;
        out.lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    };
    let listed = printed(Some("a"), false);
    let commands: Vec<(&str, &str, &str)> = (listed.iter().skip(1))
        .filter_map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            matches!(words.get(5), Some(at) if at.starts_with("a/"))
                .then(|| (words[1], words[2], words[4]))
        })
        .collect();
    assert_eq!(
        commands,
        [
            ("regime", "2", "a.card_checks"),
            ("regime", "1", "a.card_scan"),
            ("in_budget", "0", "a.fixed_count"),
        ],
        "{listed:?}"
    );
    assert!(
        (listed.iter())
            .any(|line| line.starts_with("regime: `a.account.cards_this_month` at most 50")),
        "{listed:?}"
    );
    let node = printed(Some("b.deep"), false);
    assert!(
        matches!(&node[..], [_, one] if one.starts_with("1 over_budget 1 - b.deep b/b.fair:")),
        "{node:?}"
    );
    let [json] = &printed(Some("b"), true)[..] else {
        panic!("one line of JSON");
    };
    assert!(
        json.starts_with(
            r#"{"costs":[{"command":"b.deep","at":"b/b.fair:4","rank":1,"grade":"over_budget","unit":"rows","factor_count":1,"magnitude":null,"worst":"`b.bag.zs`","others":[],"regimes":[],"tolerated":[]}"#
        ),
        "{json}"
    );
}

#[test]
fn folder_fmt_follows_unnamed_transitions_from_head_and_drops_deleted_nodes() {
    let dir = fair_os::Scratch::new().unwrap();
    git(dir.path(), &["init", "-b", "main"]);
    let before = concat!(
        "# fair\n",
        "enum phase = idle | busy\n",
        "enum ev = go | stop\n",
        "record job { phase: phase }\n",
        "const obsolete: int = 1\n",
        "effect eff_a(n: int)\n",
        "effect eff_b(s: text)\n",
        "machine runner over job.phase on ev initial idle\n",
        "  idle on go → busy do eff_a(1)\n",
        "  busy on stop → idle do eff_b(\"ok\")\n",
    );
    write(dir.path(), &[("design/flow.fair", before)]);
    let design = dir.path().join("design");
    let open = opening();
    let folder = Folder::read(&design, &open).unwrap();
    folder.fmt().unwrap().unwrap().write(&design).unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "initial"]);

    let ids_before = read(&design.join("meta/ids.tsv"));
    let row_ids = |text: &str, kind: &str| -> Vec<String> {
        text.lines()
            .filter_map(|line| {
                let cells: Vec<&str> = line.split('\t').collect();
                (cells.get(1) == Some(&kind)).then(|| cells[0].to_owned())
            })
            .collect()
    };
    let trans_before = row_ids(&ids_before, "transition");
    let const_before = row_ids(&ids_before, "const");
    assert_eq!(trans_before.len(), 2, "{ids_before}");
    assert_eq!(const_before.len(), 1, "{ids_before}");

    // Edit both unnamed transitions and remove `obsolete` in one working-tree edit.
    let after = concat!(
        "# fair\n",
        "enum phase = idle | busy\n",
        "enum ev = go | stop\n",
        "record job { phase: phase }\n",
        "effect eff_a(n: int)\n",
        "effect eff_b(s: text)\n",
        "machine runner over job.phase on ev initial idle\n",
        "  idle on go → busy do eff_a(2)\n",
        "  busy on stop → idle do eff_b(\"done\")\n",
    );
    write(dir.path(), &[("design/flow.fair", after)]);
    let folder = Folder::read(&design, &open).unwrap();
    folder.fmt().unwrap().unwrap().write(&design).unwrap();

    let ids_after = read(&design.join("meta/ids.tsv"));
    assert_eq!(
        row_ids(&ids_after, "transition"),
        trans_before,
        "{ids_after}"
    );
    assert!(
        !ids_after.contains(&const_before[0]),
        "deleted const {} remained:\n{ids_after}",
        const_before[0]
    );
    let folder = Folder::read(&design, &open).unwrap();
    assert!(folder.fmt().unwrap().unwrap().is_empty());
}

#[test]
fn folder_fmt_gives_rows_in_doubt_away_only_where_no_file_names_them() {
    let dir = fair_os::Scratch::new().unwrap();
    git(dir.path(), &["init", "-b", "main"]);
    let of = |cases: &str| {
        format!(
            "# fair\nenum Kind = item | file | page\nfn weighs(kind: Kind) → int\n{cases}  | _ → 0\n"
        )
    };
    let before = of("  | Kind.item → 1\n  | Kind.file → 2\n");
    write(dir.path(), &[("design/kinds.fair", &before)]);
    let design = dir.path().join("design");
    let open = opening();
    let fmt = || {
        let folder = Folder::read(&design, &open).unwrap();
        let writes = folder.fmt().unwrap().unwrap();
        let doubts = folder.doubts_after(&writes).unwrap().len();
        writes.write(&design).unwrap();
        doubts
    };
    assert_eq!(fmt(), 0);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "initial"]);
    let ids = read(&design.join("meta/ids.tsv"));
    let cases: Vec<&str> = (ids.lines().filter(|line| line.contains("\tcase\t")))
        .filter_map(|line| line.split('\t').next())
        .collect();

    // Three cases stand where two stood, and a file names the rows of all that stood.
    let after = of("  | Kind.page → 5\n  | Kind.file → 6\n  | Kind.item → 7\n");
    let row = format!("findings at ^{} wait\n", cases.join(", ^"));
    write(
        dir.path(),
        &[("design/kinds.fair", &after), (".fair/notes", &row)],
    );
    assert_eq!(fmt(), 1);
    assert_eq!(read(&design.join("meta/ids.tsv")), ids);

    // With no file that names either, each case gets a row of its own.
    write(dir.path(), &[(".fair/notes", "nothing waits\n")]);
    assert_eq!(fmt(), 0);
    let after = read(&design.join("meta/ids.tsv"));
    let kept = cases.iter().filter(|case| after.contains(**case)).count();
    assert_eq!(kept, 1, "the case that stands keeps its row: {after}");
    assert_eq!(after.matches("\tcase\t").count(), 4, "{after}");
    assert_eq!(fmt(), 0);
}

#[test]
fn pinned_world_import_loads_world_contract_and_rejects_version_mismatch() {
    let dir = fair_os::Scratch::new().unwrap();
    let open = opening();

    // Upstream project exporting a `world/` contract and an internal `detail/` folder.
    write(
        dir.path(),
        &[
            ("upstream/design/project.fair", "# fair 1.0\n"),
            (
                "upstream/design/world/world.fair",
                "# fair 1.0\nuse std.observed { outside }\nuse std.world { owns }\n\
                 pub interface UpstreamApi\n  op Ping(int) → int\n\
                 pub component upstream\n  via outside { version = \"1.0\" }\n  via owns { paths = { \"upstream.lock\" } }\n",
            ),
            (
                "upstream/design/detail/internal.fair",
                "# fair 1.0\npub component secret_internal\n",
            ),
        ],
    );

    // Downstream project pinning upstream at exact version 1.0 and clobbering `upstream.lock`.
    write(
        dir.path(),
        &[
            (
                "downstream/design/meta/settings.toml",
                "[imports.upstream]\npath = \"../../upstream/design\"\nversion = \"1.0\"\n",
            ),
            (
                "downstream/design/project.fair",
                "# fair 1.0\nuse std.world { touches }\nuse extra.upstream.world { upstream, UpstreamApi }\n\
                 component app\n  via touches { paths = { \"upstream.lock\" } }\n\
                 flow app → upstream { UpstreamApi.Ping }\n",
            ),
        ],
    );

    let downstream_design = dir.path().join("downstream/design");
    let folder = Folder::read(&downstream_design, &open).unwrap();
    let at = folder.at().unwrap();
    let checked = at.design().check(Vec::new());
    let codes: Vec<String> = checked
        .findings()
        .iter()
        .map(|f| f.key().code.to_string())
        .collect();
    assert!(
        codes.iter().any(|c| c == "world.clobbers"),
        "expected world.clobbers against imported upstream contract, got: {codes:?}"
    );
    assert!(
        !codes
            .iter()
            .any(|c| c.starts_with("names.") && c != "names.no_row"),
        "unexpected name errors: {codes:?}"
    );

    // Pin mismatch must fail loudly on exact-match version check.
    write(
        dir.path(),
        &[(
            "downstream/design/meta/settings.toml",
            "[imports.upstream]\npath = \"../../upstream/design\"\nversion = \"2.0\"\n",
        )],
    );
    let Err(err) = Folder::read(&downstream_design, &open) else {
        panic!("expected version mismatch error");
    };
    let msg = err.to_string();
    assert!(
        msg.contains("expects `# fair 2.0`") && msg.contains("`# fair 1.0`"),
        "unexpected mismatch error: {msg}"
    );
}

#[test]
fn repository_open_loads_pinned_world_imports() {
    let dir = fair_os::Scratch::new().unwrap();
    let open = opening();
    write(
        dir.path(),
        &[
            ("upstream/design/project.fair", "# fair 1.0\n"),
            (
                "upstream/design/world/world.fair",
                "# fair 1.0\nuse std.observed { outside }\nuse std.world { owns }\n\
                 pub interface UpstreamApi\n  op Ping(int) → int\n\
                 pub component upstream\n  via outside { version = \"1.0\" }\n  via owns { paths = { \"upstream.lock\" } }\n",
            ),
            (
                "downstream/design/meta/settings.toml",
                "[imports.upstream]\npath = \"../../upstream/design\"\nversion = \"1.0\"\n",
            ),
            (
                "downstream/design/project.fair",
                "# fair 1.0\nuse std.world { touches }\nuse extra.upstream.world { upstream, UpstreamApi }\n\
                 component app\n  via touches { paths = { \"upstream.lock\" } }\n\
                 flow app → upstream { UpstreamApi.Ping }\n",
            ),
        ],
    );
    let repo_dir = dir.path().join("downstream");
    git(&repo_dir, &["init", "-q", "-b", "main"]);
    git(&repo_dir, &["add", "-A"]);
    git(&repo_dir, &["commit", "-q", "-m", "init"]);

    let repo = Repository::open(&repo_dir, &open).unwrap();
    let head = repo.head().unwrap();
    let snap = repo.at(&head).unwrap();
    let checked = snap.design().unwrap().check(Vec::new());
    let repo_codes: Vec<String> = checked
        .findings()
        .iter()
        .map(|f| f.key().code.to_string())
        .collect();
    assert!(
        repo_codes.iter().any(|c| c == "world.clobbers"),
        "Repository::open must see world.clobbers from imported contract, got: {repo_codes:?}"
    );
    assert!(
        !repo_codes
            .iter()
            .any(|c| c.starts_with("names.") && c != "names.no_row"),
        "Repository::open must resolve imported names cleanly, got: {repo_codes:?}"
    );
}

/// The project findings of the design at `design`, one line each.
fn project_findings(design: &Path, open: &Opening) -> Vec<String> {
    let folder = Folder::read(design, open).unwrap();
    let at = folder.at().unwrap();
    let placed = at.design().placed(at.findings().unwrap());
    placed.iter().map(ToString::to_string).collect()
}

#[test]
fn an_import_that_does_not_stand_is_found_where_the_design_rests_on_it() {
    let dir = fair_os::Scratch::new().unwrap();
    let open = opening();
    // `app` imports `rest`, which imports `team`.
    write(
        dir.path(),
        &[
            ("team/design/project.fair", "# fair 1.0\n"),
            (
                "team/design/size/size.fair",
                "# fair\npub type rota = int where 4 ≤ self ∧ self ≤ 6\n\
                 pub fn half(n: rota) → int = n - 3\n  rule two_at_least must then result ≥ 2\n",
            ),
            ("rest/design/project.fair", "# fair 1.0\n"),
            (
                "rest/design/meta/settings.toml",
                "[imports.team]\npath = \"../../team/design\"\nversion = \"1.0\"\n",
            ),
            (
                "rest/design/off/off.fair",
                "# fair\nuse extra.team.size { rota }\n\
                 pub fn spare(n: rota) → int = n - 4\n  rule never_empty must then result ≥ 1\n\
                 pub fn doubled(n: rota) → int = n + n\n  rule grows must then result ≥ n\n",
            ),
            ("app/design/project.fair", "# fair 1.0\n"),
            (
                "app/design/meta/settings.toml",
                "[imports.rest]\npath = \"../../rest/design\"\nversion = \"1.0\"\n",
            ),
        ],
    );
    for library in ["team/design", "rest/design"] {
        let library = dir.path().join(library);
        let folder = Folder::read(&library, &open).unwrap();
        folder.fmt().unwrap().unwrap().write(&library).unwrap();
    }
    let app = dir.path().join("app/design");
    let reading = |of: &str| {
        let text = format!(
            "# fair\nuse extra.rest.off {{ {of} }}\nfn twice(n: int where 4 ≤ self ∧ self ≤ 6) → int = {of}(n)\n"
        );
        write(dir.path(), &[("app/design/app.fair", text.as_str())]);
        project_findings(&app, &open)
    };
    assert_eq!(reading("doubled"), Vec::<String>::new());
    let broken = reading("spare");
    assert!(
        matches!(&broken[..], [one] if one.contains("project.import") && one.contains("off.spare.never_empty")),
        "{broken:?}"
    );

    // What an import rests on in its own import counts too.
    write(
        dir.path(),
        &[(
            "app/design/app.fair",
            "# fair\nuse extra.team.size { half }\nconst least: int = half(4)\n",
        )],
    );
    let below = project_findings(&app, &open);
    assert!(
        matches!(&below[..], [one] if one.contains("size.half.two_at_least")),
        "{below:?}"
    );

    write(
        dir.path(),
        &[(
            "team/design/meta/settings.toml",
            "[imports.app]\npath = \"../../app/design\"\nversion = \"1.0\"\n",
        )],
    );
    let Err(cycle) = Folder::read(&app, &open) else {
        panic!("a cycle of imports reads");
    };
    assert!(cycle.to_string().contains("closes a cycle"), "{cycle}");
}

#[test]
fn restore_paths_reverts_out_of_grant_files_and_keeps_in_grant_edits() {
    let dir = fair_os::Scratch::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    write(
        root,
        &[
            ("design/project.fair", "# fair 1.0\n"),
            ("tracked.txt", "original\n"),
            ("in_grant.txt", "before\n"),
        ],
    );
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "init"]);

    let claim = Repository::claim(root).unwrap().unwrap();
    let repo = Repository::start(&claim, &opening()).unwrap().repository;
    let head = repo.head().unwrap();
    let snap = repo.at(&head).unwrap();

    // Simulate a worker modifying an out-of-grant tracked file, creating an untracked file in a new nested folder,
    // creating an untracked file beside a sibling file in a shared folder, and modifying an in-grant file.
    write(
        root,
        &[
            ("tracked.txt", "clobbered\n"),
            ("stray/nested/extra.rs", "pub fn oops() {}\n"),
            ("shared/keep.rs", "pub fn stay() {}\n"),
            ("shared/extra.rs", "pub fn drop_me() {}\n"),
            ("in_grant.txt", "worker edit\n"),
        ],
    );

    snap.restore_paths(
        root,
        &[
            path("tracked.txt"),
            path("stray/nested/extra.rs"),
            path("shared/extra.rs"),
        ],
    )
    .unwrap();

    let tracked = fair_os::Disk::read::<Whole>(&root.join("tracked.txt"))
        .unwrap()
        .present()
        .unwrap()
        .unwrap();
    assert_eq!(tracked.0, "original\n");
    assert!(!fair_os::Disk::exists(&root.join("stray/nested/extra.rs")));
    assert!(!fair_os::Disk::exists(&root.join("stray")));
    assert!(!fair_os::Disk::exists(&root.join("shared/extra.rs")));
    assert!(
        fair_os::Disk::exists(&root.join("shared/keep.rs")),
        "restore_paths must never delete non-empty parent directories containing sibling files"
    );
    let kept = fair_os::Disk::read::<Whole>(&root.join("in_grant.txt"))
        .unwrap()
        .present()
        .unwrap()
        .unwrap();
    assert_eq!(kept.0, "worker edit\n");
}
