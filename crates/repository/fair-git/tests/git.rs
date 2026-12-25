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
    GitCaller {
        mark: fair_base::fixed!(EnvMark, "FAIR_GIT_TEST"),
        identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
        leaves_out: Vec::new(),
        bound: Duration::from_mins(1),
    }
}

/// The repository that holds `dir`, opened for a caller of these tests.
fn open(dir: &Path) -> Git {
    Git::open(dir, caller()).unwrap()
}

/// The writer of the repository that holds `dir`, made under the claim on its checkout.
fn writer(dir: &Path) -> GitWriter {
    let claim = take_claim(dir).unwrap().unwrap();
    open(dir).writer(&claim).unwrap()
}

/// The commit `rev` names.
fn at(git: &Git, rev: &str) -> CommitId {
    git.resolve(&rev.parse::<Rev>().unwrap()).unwrap()
}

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
        .wait(Run::new(command, Duration::from_mins(1)))
        .unwrap();
    assert!(end.succeeded(), "git {args:?}: {end}");
    end.printed().out().to_string().trim().to_owned()
}

/// The text of the file at `path`, which the test or git wrote.
fn text(path: &Path) -> String {
    let Some(Whole(text)) = Disk::read::<Whole>(path).unwrap().present().unwrap() else {
        panic!("{} is text", path.display());
    };
    text
}

/// `text` stored as a blob.
fn blob_of(git: &Git, text: &str) -> BlobId {
    git.write_blob(&Whole(text.to_owned())).unwrap()
}

/// The text of `blob`.
fn blob_text(git: &Git, blob: &BlobId) -> String {
    let Some(Whole(text)) = git.read::<Whole>(blob).unwrap().present().unwrap() else {
        panic!("{blob} is text");
    };
    text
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

/// Writes `files` and commits them as a person.
fn commit(dir: &Path, files: &[(&str, &str)], message: &str) -> CommitId {
    for (path, text) in files {
        let at = dir.join(path);
        Disk::make_dir(at.parent().unwrap()).unwrap();
        fair_os::WholeFile::write_whole(Path::new(&at), &Whole(String::from(*text))).unwrap();
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
        .parse::<CommitId>()
        .unwrap()
}

fn path(text: &str) -> RepoPath {
    text.parse::<RepoPath>().unwrap()
}

fn branch(name: &str) -> BranchName {
    name.parse::<BranchName>().unwrap()
}

fn file(blob: &fair_base::BlobId) -> TreeFile {
    TreeFile {
        mode: FileMode::File,
        blob: blob.clone(),
    }
}

/// A commit of `onto`'s files with `changes` over them.
fn change(git: &Git, onto: &CommitId, changes: &Diff) -> CommitId {
    let tree = git
        .write_tree(Some(&git.tree_of(onto).unwrap()), changes)
        .unwrap();
    git.commit_tree(&tree, &[onto], &Whole("Land".to_owned()))
        .unwrap()
}

/// Who refused a land, classified from the refusal's words.
fn refuser_of(refusal: &Refusal) -> &'static str {
    let words = fair_base::Plainly(refusal).to_string();
    if words.contains("outside the index") {
        "in the way"
    } else if words.starts_with("the checkout changed ") {
        "edited"
    } else if words.starts_with("git's checkout refused over ") {
        "checkout"
    } else {
        panic!("unexpected refusal: {words}")
    }
}

/// Which end a land had, by name, with the paths and refuser of a refused or unrestored end.
fn end_of(landing: &Landing<()>) -> (&'static str, Option<(&[RepoPath], &'static str)>) {
    match landing {
        Landing::Landed(()) => ("landed", None),
        Landing::Refused(refusal) => ("refused", Some((refusal.paths(), refuser_of(refusal)))),
        Landing::Stale => ("stale", None),
        Landing::Unrestored(refusal) => {
            ("unrestored", Some((refusal.paths(), refuser_of(refusal))))
        }
    }
}

#[test]
fn a_tree_written_from_a_diff_reads_back_and_a_fixed_commit_is_the_same_each_time() {
    let dir = repo(&[("a.txt", "a\n")]);
    let git = open(dir.path());
    let blob = blob_of(&git, "hello\n");
    let run = TreeFile {
        mode: FileMode::Executable,
        blob: blob.clone(),
    };
    let changes = Diff::from([
        (path("docs/b.md"), Some(file(&blob))),
        (path("run.sh"), Some(run.clone())),
    ]);
    let head = at(&git, "HEAD");
    let tree = git
        .write_tree(Some(&git.tree_of(&head).unwrap()), &changes)
        .unwrap();
    let docs = git
        .files(&tree, &fair_base::fixed!(RepoDir, "docs"))
        .unwrap();
    assert_eq!(docs, BTreeMap::from([(path("docs/b.md"), file(&blob))]));
    assert_eq!(git.file_at(&tree, &path("run.sh")).unwrap(), Some(run));
    assert_eq!(git.file_at(&tree, &path("docs")).unwrap(), None);
    assert_eq!(blob_text(&git, &blob), "hello\n");

    let removed = Diff::from([(path("a.txt"), None)]);
    let without = git.write_tree(Some(&tree), &removed).unwrap();
    assert_eq!(git.diff(&tree, &without).unwrap(), removed);

    let view = Whole("A view".to_owned());
    let fixed = git.commit_tree_fixed(&tree, &[&head], &view).unwrap();
    assert_eq!(
        git.commit_tree_fixed(&tree, &[&head], &view).unwrap(),
        fixed
    );
    assert_eq!(git.tree_of(&fixed).unwrap(), tree);
    assert_eq!(git.message::<Whole>(&fixed).unwrap().0, "A view");
}

#[test]
fn a_move_whose_ref_another_writer_moved_is_refused_and_moves_nothing() {
    let dir = repo(&[("a.txt", "a\n")]);
    let first = at(&open(dir.path()), "HEAD");
    let second = commit(dir.path(), &[("a.txt", "b\n")], "Second");
    let git = writer(dir.path());
    let name = |text: &str| text.parse::<RefName>().unwrap();
    let held: ObjectId = blob_of(&git, "held").object();
    let start = [
        RefMove::Move {
            name: name("refs/fair/x"),
            to: first.clone(),
            was: None,
        },
        RefMove::Point {
            name: name("refs/fair/held/one"),
            to: held.clone(),
        },
    ];
    git.move_refs(&start, fair_base::fixed!(ReflogReason, "test: start"))
        .unwrap();
    // Re-running a move whose refs already hold their targets counts as moved even when `was` no longer matches.
    let retry = [
        RefMove::Move {
            name: name("refs/fair/x"),
            to: first.clone(),
            was: Some(second.clone()),
        },
        RefMove::Point {
            name: name("refs/fair/held/one"),
            to: held.clone(),
        },
    ];
    git.move_refs(&retry, fair_base::fixed!(ReflogReason, "test: retry"))
        .unwrap();
    // A transaction where only one ref is at its target still refuses and moves nothing.
    let partial = git
        .move_refs(
            &[
                RefMove::Move {
                    name: name("refs/fair/x"),
                    to: first.clone(),
                    was: Some(second.clone()),
                },
                RefMove::Move {
                    name: name("refs/fair/y"),
                    to: second.clone(),
                    was: None,
                },
            ],
            fair_base::fixed!(ReflogReason, "test: partial"),
        )
        .unwrap_err();
    assert_eq!(partial.failure(), Failure::REFUSED);
    assert_eq!(git.ref_commit(&name("refs/fair/y")).unwrap(), None);
    let raced = git.move_refs_or(
        &[RefMove::Move {
            name: name("refs/fair/x"),
            to: second.clone(),
            was: Some(second.clone()),
        }],
        fair_base::fixed!(ReflogReason, "test: raced"),
        |_| "git",
        || "stale",
    );
    assert_eq!(raced, Err("stale"));
    assert_eq!(git.ref_commit(&name("refs/fair/x")).unwrap(), Some(first));
    let refs = git.refs::<oid::Object>(&name("refs/fair/held")).unwrap();
    let read: Vec<_> = refs
        .into_iter()
        .map(|each| (each.steps, each.object))
        .collect();
    assert_eq!(read, [(vec!["one".parse::<RefStep>().unwrap()], held)]);
}

#[test]
fn a_land_moves_its_files_beside_the_branch_and_refuses_over_a_persons_edit() {
    let dir = repo(&[("a.txt", "a\n")]);
    let git = writer(dir.path());
    let onto = at(&git, "HEAD");
    let landed = blob_of(&git, "landed\n");
    let change = change(
        &git,
        &onto,
        &Diff::from([(path("a.txt"), Some(file(&landed)))]),
    );
    let main = branch("main");
    // A file git does not track, which the land moves from no file to a page.
    let page = blob_of(&git, "page\n");
    let files = [FileMove {
        path: path("local/page.md"),
        was: None,
        earlier: Vec::new(),
        now: Some(file(&page)),
    }];
    let mark = [RefMove::Point {
        name: "refs/fair/landed".parse::<RefName>().unwrap(),
        to: change.object(),
    }];
    let land = Land {
        change: &change,
        onto: &onto,
        branch: &main,
        files: &files,
        exclude: &[],
        with: &mark,
        why: fair_base::fixed!(ReflogReason, "test: land"),
    };

    Disk::make_dir(&dir.path().join("local")).unwrap();
    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("local/page.md")),
        &Whole(String::from("mine\n")),
    )
    .unwrap();
    let landing = git.land(&land).unwrap();
    let in_the_way = [path("local/page.md")];
    let refused = Some((&in_the_way[..], "edited"));
    assert_eq!(end_of(&landing), ("refused", refused));
    Disk::remove_file(&dir.path().join("local/page.md")).unwrap();

    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("a.txt")),
        &Whole(String::from("edited\n")),
    )
    .unwrap();
    let landing = git.land(&land).unwrap();
    let (end, refused) = end_of(&landing);
    assert_eq!(end, "refused");
    let refused = refused.expect("a refused land names its refusal");
    assert_eq!(refused, (&[path("a.txt")][..], "checkout"));
    assert_eq!(at(&git, "HEAD"), onto);

    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("a.txt")),
        &Whole(String::from("a\n")),
    )
    .unwrap();
    assert_eq!(git.land(&land).unwrap(), Landing::Landed(()));
    let head = git.head().unwrap();
    assert_eq!(
        (head.commit, head.branch),
        (Some(change.clone()), Some(main.clone()))
    );
    let read = |at: &str| text(&dir.path().join(at));
    assert_eq!(
        (read("a.txt"), read("local/page.md")),
        ("landed\n".to_owned(), "page\n".to_owned())
    );
    let marked = git.ref_commit(&"refs/fair/landed".parse::<RefName>().unwrap());
    assert_eq!(marked.unwrap(), Some(change.clone()));

    // A land built on a commit the branch has left moves nothing.
    assert_eq!(git.land(&land).unwrap(), Landing::Stale);
    // Its undo puts the files back by the rule the land moved them.
    let tree = git.tree_of(&change).unwrap();
    assert_eq!(git.undo_land(&tree, &onto, &files).unwrap(), None);
    assert_eq!(read("a.txt"), "a\n");
    assert!(!Disk::exists(&dir.path().join("local/page.md")));
}

#[test]
fn a_tracked_file_a_person_brought_to_what_a_land_writes_is_no_edit_but_over_another_index_entry() {
    let dir = repo(&[("a.txt", "a\n")]);
    let writer = writer(dir.path());
    let onto = at(&writer, "HEAD");
    let landed = blob_of(&writer, "landed\n");
    let change = change(
        &writer,
        &onto,
        &Diff::from([(path("a.txt"), Some(file(&landed)))]),
    );
    let main = branch("main");
    let land = |with: &[RefMove]| {
        writer
            .land(&Land {
                change: &change,
                onto: &onto,
                branch: &main,
                files: &[],
                exclude: &[],
                with,
                why: fair_base::fixed!(ReflogReason, "test: land"),
            })
            .unwrap()
    };
    let write = |text: &str| {
        let at = dir.path().join("a.txt");
        fair_os::WholeFile::write_whole(Path::new(&at), &Whole(text.to_owned())).unwrap();
    };
    // The paths the index holds otherwise than HEAD, and the checkout otherwise than the index.
    let status = || {
        let staged = git(dir.path(), &["diff", "--cached", "--name-only"]);
        (staged, git(dir.path(), &["diff", "--name-only"]))
    };
    let a = || "a.txt".to_owned();

    // The checkout holds what the land writes, over an index entry the person staged otherwise: refused as any edit.
    write("other\n");
    git(dir.path(), &["add", "a.txt"]);
    write("landed\n");
    let refused = Some((&[path("a.txt")][..], "checkout"));
    assert_eq!(end_of(&land(&[])), ("refused", refused));
    assert_eq!(status(), (a(), a()));
    git(dir.path(), &["reset", "-q", "a.txt"]);

    // A land whose refs do not move leaves the person's file and the index as they were.
    let stale = [RefMove::Move {
        name: "refs/fair/x".parse::<RefName>().unwrap(),
        to: change.clone(),
        was: Some(onto.clone()),
    }];
    assert_eq!(land(&stale), Landing::Stale);
    assert_eq!(
        (at(&writer, "HEAD"), status()),
        (onto.clone(), (String::new(), a()))
    );
    assert_eq!(text(&dir.path().join("a.txt")), "landed\n");

    // Over the index entry HEAD holds, it lands, and the checkout is clean.
    assert_eq!(land(&[]), Landing::Landed(()));
    let clean = (String::new(), String::new());
    assert_eq!((at(&writer, "HEAD"), status()), (change.clone(), clean));
    assert_eq!(text(&dir.path().join("a.txt")), "landed\n");
}

#[test]
fn a_file_the_index_does_not_hold_that_a_person_brought_to_what_a_land_adds_is_no_edit() {
    let dir = repo(&[("a.txt", "a\n")]);
    let writer = writer(dir.path());
    let onto = at(&writer, "HEAD");
    let (landed, new) = (blob_of(&writer, "landed\n"), blob_of(&writer, "new\n"));
    let changes = Diff::from([
        (path("a.txt"), Some(file(&landed))),
        (path("b.txt"), Some(file(&new))),
    ]);
    let change = change(&writer, &onto, &changes);
    let main = branch("main");
    let land = |with: &[RefMove]| {
        writer
            .land(&Land {
                change: &change,
                onto: &onto,
                branch: &main,
                files: &[],
                exclude: &[],
                with,
                why: fair_base::fixed!(ReflogReason, "test: land"),
            })
            .unwrap()
    };
    let write = |at: &str, text: &str| {
        let at = dir.path().join(at);
        fair_os::WholeFile::write_whole(Path::new(&at), &Whole(text.to_owned())).unwrap();
    };
    let status = || git(dir.path(), &["status", "--porcelain"]);

    // A file of other content is in the way, as before.
    write("b.txt", "other\n");
    let in_the_way = Some((&[path("b.txt")][..], "in the way"));
    assert_eq!(end_of(&land(&[])), ("refused", in_the_way));

    // Over a person's edit of another file, the land is refused and the brought file stays untracked as it was.
    write("b.txt", "new\n");
    write("a.txt", "mine\n");
    let edited = Some((&[path("a.txt")][..], "checkout"));
    assert_eq!(end_of(&land(&[])), ("refused", edited));
    assert_eq!(status(), "M a.txt\n?? b.txt");
    write("a.txt", "a\n");

    // A land whose refs do not move leaves the file in place and untracked.
    let stale = [RefMove::Move {
        name: "refs/fair/x".parse::<RefName>().unwrap(),
        to: change.clone(),
        was: Some(onto.clone()),
    }];
    assert_eq!(land(&stale), Landing::Stale);
    assert_eq!(
        (at(&writer, "HEAD"), status()),
        (onto.clone(), "?? b.txt".to_owned())
    );
    assert_eq!(text(&dir.path().join("b.txt")), "new\n");

    // It lands, and the checkout is clean.
    assert_eq!(land(&[]), Landing::Landed(()));
    assert_eq!(
        (at(&writer, "HEAD"), status()),
        (change.clone(), String::new())
    );
}

/// The end of a land of `change` onto `onto` on `main`, which moves the refs `with` too.
fn landing(
    writer: &GitWriter,
    change: &CommitId,
    onto: &CommitId,
    with: &[RefMove],
) -> Result<Landing, fair_git::GitError> {
    writer.land(&Land {
        change,
        onto,
        branch: &branch("main"),
        files: &[],
        exclude: &[],
        with,
        why: fair_base::fixed!(ReflogReason, "test: land"),
    })
}

/// Writes `text` at `at` under `dir`, as a person would.
fn write(dir: &Path, at: &str, text: &str) {
    fair_os::WholeFile::write_whole(Path::new(&dir.join(at)), &Whole(text.to_owned())).unwrap();
}

#[test]
fn a_land_and_its_undo_move_a_files_mode() {
    let dir = repo(&[("run", "x\n")]);
    let writer = writer(dir.path());
    let onto = at(&writer, "HEAD");
    let runs = TreeFile {
        mode: FileMode::Executable,
        blob: blob_of(&writer, "x\n"),
    };
    let change = change(&writer, &onto, &Diff::from([(path("run"), Some(runs))]));
    let is_executable = || {
        let facts = Disk::facts(&dir.path().join("run")).unwrap().unwrap();
        facts.mode() & 0o111 != 0
    };
    let landed = landing(&writer, &change, &onto, &[]).unwrap();
    assert_eq!(landed, Landing::Landed(()));
    assert!(is_executable());
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");

    let tree = writer.tree_of(&change).unwrap();
    assert_eq!(writer.undo_land(&tree, &onto, &[]).unwrap(), None);
    assert!(!is_executable());
}

#[test]
fn a_land_whose_git_ends_part_way_leaves_the_checkout_as_it_was() {
    // The filter that writes the second file fails, or kills git, whose lock then stays.
    for (ends, locked) in [("exit 1", false), ("kill -9 $PPID", true)] {
        let dir = repo(&[
            (".gitattributes", "*.slow filter=ends\n"),
            ("a.txt", "one\n"),
            ("gone.txt", "gone\n"),
            ("mine.txt", "one\n"),
            ("z.slow", "one\n"),
        ]);
        let smudge = format!("read line; if [ $line = land ]; then {ends}; fi; echo $line");
        git(dir.path(), &["config", "filter.ends.smudge", &smudge]);
        git(dir.path(), &["config", "filter.ends.required", "true"]);
        git(dir.path(), &["config", "filter.ends.clean", "cat"]);
        let writer = writer(dir.path());
        let onto = at(&writer, "HEAD");
        let land = file(&blob_of(&writer, "land\n"));
        let changes = Diff::from([
            (path("a.txt"), Some(land.clone())),
            (path("gone.txt"), None),
            (path("mine.txt"), Some(land.clone())),
            (path("new.txt"), Some(land.clone())),
            (path("z.slow"), Some(land)),
        ]);
        let change = change(&writer, &onto, &changes);
        // A file the person brought to the land's content stays theirs.
        write(dir.path(), "mine.txt", "land\n");

        assert!(landing(&writer, &change, &onto, &[]).is_err(), "{ends}");
        assert_eq!(at(&writer, "HEAD"), onto);
        let read = |at: &str| text(&dir.path().join(at));
        assert_eq!(
            ["a.txt", "gone.txt", "mine.txt", "z.slow"].map(read),
            ["one\n", "gone\n", "land\n", "one\n"],
            "{ends}"
        );
        assert!(!Disk::exists(&dir.path().join("new.txt")));
        assert_eq!(Disk::exists(&dir.path().join(".git/index.lock")), locked);
    }
}

#[test]
fn an_undo_brings_back_the_files_a_killed_git_wrote_over_an_index_that_never_moved() {
    let dir = repo(&[("a.txt", "one\n"), ("b.txt", "one\n"), ("c.txt", "one\n")]);
    let writer = writer(dir.path());
    let onto = at(&writer, "HEAD");
    let land = file(&blob_of(&writer, "land\n"));
    let changes =
        ["a.txt", "b.txt", "c.txt", "new.txt"].map(|name| (path(name), Some(land.clone())));
    let change = change(&writer, &onto, &Diff::from(changes));
    let tree = writer.tree_of(&change).unwrap();
    let undo = || writer.undo_land(&tree, &onto, &[]);
    let read = |at: &str| text(&dir.path().join(at));

    // An edit over an index that holds `onto` stays, and nothing else moved.
    write(dir.path(), "c.txt", "mine\n");
    assert_eq!(undo().unwrap(), None);
    assert_eq!(read("c.txt"), "mine\n");

    // Git wrote two files and took a third away before it was killed. A file that holds neither content is half of what it wrote, or the person's.
    write(dir.path(), "a.txt", "land\n");
    write(dir.path(), "new.txt", "land\n");
    Disk::remove_file(&dir.path().join("b.txt")).unwrap();
    let refusal = undo().unwrap().unwrap();
    assert_eq!(refusal.paths(), [path("c.txt")]);
    assert_eq!(read("a.txt"), "land\n");

    // Its lock stays, so git takes no index until a person removes it.
    let lock = dir.path().join(".git/index.lock");
    write(dir.path(), "c.txt", "one\n");
    write(dir.path(), ".git/index.lock", "");
    assert!(undo().is_err());
    Disk::remove_file(&lock).unwrap();
    assert_eq!(undo().unwrap(), None);
    assert_eq!(["a.txt", "b.txt", "c.txt"].map(read), ["one\n"; 3]);
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

#[test]
fn no_undo_and_no_switch_writes_over_a_file_an_ignore_rule_hides() {
    let dir = repo(&[(".gitignore", "x.log\n"), ("a.txt", "a\n")]);
    git(dir.path(), &["switch", "-q", "-c", "plain"]);
    git(dir.path(), &["switch", "-q", "main"]);
    write(dir.path(), "x.log", "tracked\n");
    git(dir.path(), &["add", "-f", "x.log"]);
    let onto = commit(dir.path(), &[("local.txt", "theirs\n")], "Track");
    let writer = writer(dir.path());
    let change = change(&writer, &onto, &Diff::from([(path("x.log"), None)]));
    let landed = landing(&writer, &change, &onto, &[]).unwrap();
    assert_eq!(landed, Landing::Landed(()));
    write(dir.path(), "x.log", "mine\n");
    let tree = writer.tree_of(&change).unwrap();
    let refusal = writer.undo_land(&tree, &onto, &[]).unwrap().unwrap();
    assert_eq!(refuser_of(&refusal), "in the way");
    assert_eq!(refusal.paths(), [path("x.log")]);
    assert_eq!(text(&dir.path().join("x.log")), "mine\n");

    // One line hides a file of the repository's, one a file of the checkout's own exclude file.
    git(dir.path(), &["branch", "tracks", &onto.to_string()]);
    writer.switch(&branch("plain")).unwrap();
    let to_tracks = || writer.switch(&branch("tracks"));
    assert!(to_tracks().is_err());
    assert_eq!(text(&dir.path().join("x.log")), "mine\n");
    Disk::remove_file(&dir.path().join("x.log")).unwrap();
    let local = [PathRule::file(path("local.txt"))];
    writer.exclude(&local).unwrap();
    write(dir.path(), "local.txt", "mine\n");
    assert!(to_tracks().is_err());
    assert_eq!(text(&dir.path().join("local.txt")), "mine\n");
    Disk::remove_file(&dir.path().join("local.txt")).unwrap();
    to_tracks().unwrap();
}

#[test]
fn a_checkout_file_reads_as_git_stores_it_through_the_filters() {
    let dir = repo(&[
        (".gitattributes", "*.txt text eol=crlf\n"),
        ("a.txt", "one\n"),
    ]);
    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("b.txt")),
        &Whole(String::from("two\r\n")),
    )
    .unwrap();
    let git = open(dir.path());
    let stored = git.snapshot(&[]).unwrap();
    let held = git.file_at(&stored, &path("b.txt")).unwrap();
    let b = [PathRule::file(path("b.txt"))];
    let edits = git.store_untracked(CheckoutFiles::default(), &b).unwrap();
    assert_eq!(edits.get(&path("b.txt")), Some(&held));
    assert_eq!(blob_text(&git, &held.unwrap().blob), "two\n");
    let all = [PathRule::file(path("a.txt")), PathRule::file(path("b.txt"))];
    assert_eq!(git.edited(&stored, &all).unwrap(), Vec::<RepoPath>::new());
}

#[test]
fn a_merge_names_its_conflicts_and_a_squash_is_found_where_it_merged() {
    let dir = repo(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let work = commit(dir.path(), &[("a.txt", "work\n")], "Work");
    git(dir.path(), &["switch", "-q", "main"]);
    let other = commit(dir.path(), &[("a.txt", "other\n")], "Other");
    let git_at = open(dir.path());
    let labels = Labels {
        base: fair_base::fixed!(MarkerLabel, "base"),
        ours: fair_base::fixed!(MarkerLabel, "main"),
        theirs: fair_base::fixed!(MarkerLabel, "work"),
    };
    let base = git_at.merge_base(&other, &work).unwrap().unwrap();
    let [base, ours, theirs] = [&base, &other, &work].map(|commit| git_at.tree_of(commit).unwrap());
    let merged = git_at.merge(&base, &ours, &theirs, labels).unwrap();
    assert_eq!(merged.conflicting(), [path("a.txt")]);
    let marked = git_at
        .file_at(merged.tree(), &path("a.txt"))
        .unwrap()
        .unwrap();
    let text = blob_text(&git_at, &marked.blob);
    assert!(
        text.contains("<<<<<<< main\n") && text.contains(">>>>>>> work\n"),
        "{text}"
    );

    // The person squashes the work onto main by hand, resolving it as the work.
    git(dir.path(), &["reset", "-q", "--hard", "HEAD~1"]);
    let squash = commit(dir.path(), &[("a.txt", "work\n")], "Squash work");
    assert_eq!(
        git_at.merged_at(&work, &squash).unwrap(),
        Some(squash.clone())
    );
    assert!(git_at.is_ancestor(&squash, &squash).unwrap());
    assert!(!git_at.is_ancestor(&work, &squash).unwrap());
}

#[test]
fn the_log_reads_each_commit_its_paths_and_its_renames_as_paths() {
    let dir = repo(&[("a.txt", "one\ntwo\nthree\nfour\n"), ("café.txt", "x\n")]);
    // A person's config that changes what git prints for people changes no read.
    git(dir.path(), &["config", "log.showSignature", "true"]);
    git(dir.path(), &["config", "core.quotePath", "true"]);
    git(dir.path(), &["config", "diff.renames", "false"]);
    let start = at(&open(dir.path()), "HEAD");
    Disk::make_dir(&dir.path().join("src")).unwrap();
    git(dir.path(), &["mv", "a.txt", "src/b.txt"]);
    git(dir.path(), &["mv", "café.txt", "thé.txt"]);
    let moved = commit(
        dir.path(),
        &[
            ("c.txt", "c\n"),
            ("src/b.txt", "one\ntwo\nthree\nfour\nfive\n"),
        ],
        "Move a\n\nWith a body.",
    );
    let git_at = open(dir.path());
    let logged = git_at.log::<Whole, Whole>(Some(&start), &moved).unwrap();
    let read: Vec<(&str, &str, bool)> = (logged.iter())
        .map(|one| (one.message.0.as_str(), one.author.0.as_str(), one.merge))
        .collect();
    assert_eq!(read, [("Move a\n\nWith a body.", "Ann", false)]);
    let paths = git_at.paths_of(&moved).unwrap();
    let all = ["a.txt", "c.txt", "café.txt", "src/b.txt", "thé.txt"];
    assert_eq!(paths, all.map(path));
    let trees = (
        git_at.tree_of(&start).unwrap(),
        git_at.tree_of(&moved).unwrap(),
    );
    let renames: Vec<(String, String)> = (git_at.renames(&trees.0, &trees.1).unwrap().iter())
        .map(|rename| (rename.from.to_string(), rename.to.to_string()))
        .collect();
    let wanted = [("a.txt", "src/b.txt"), ("café.txt", "thé.txt")];
    assert_eq!(renames, wanted.map(|(a, b)| (a.to_owned(), b.to_owned())));
    let without = [PathRule::file(path("c.txt"))];
    let counted: Vec<(String, Option<usize>, Option<usize>)> = (git_at
        .stat(&trees.0, &trees.1, &without))
    .unwrap()
    .into_iter()
    .map(|stat| (stat.path.to_string(), stat.added, stat.removed))
    .collect();
    let wanted = [
        ("src/b.txt", Some(1), Some(0)),
        ("thé.txt", Some(0), Some(0)),
    ];
    assert_eq!(counted, wanted.map(|(path, a, r)| (path.to_owned(), a, r)));
    assert_eq!(
        git_at.path_commits(&moved, &path("thé.txt"), 5).unwrap(),
        [moved]
    );
}

#[test]
fn a_persons_patch_and_a_patch_this_writes_apply_to_the_tree_they_were_made_from() {
    let dir = repo(&[("a.txt", "one\ntwo\n"), ("gone.txt", "gone\n")]);
    let base = at(&open(dir.path()), "HEAD");
    git(dir.path(), &["rm", "-q", "gone.txt"]);
    let edited = commit(
        dir.path(),
        &[("a.txt", "one\nTWO\nthree"), ("new/b.txt", "b\n")],
        "Edit",
    );
    let git_at = open(dir.path());
    let trees = (
        git_at.tree_of(&base).unwrap(),
        git_at.tree_of(&edited).unwrap(),
    );
    // A person's patch, with git's own prefixes or none.
    let (from, to) = (base.to_string(), edited.to_string());
    for prefix in ["diff.noprefix=false", "diff.noprefix=true"] {
        let written = git(dir.path(), &["-c", prefix, "diff", &from, &to]);
        let patch = Patch::read_bytes(format!("{written}\n").as_bytes()).unwrap();
        let applied = git_at.apply_patch(&trees.0, &patch);
        assert_eq!(applied.unwrap(), trees.1, "{prefix}");
    }
    let ours = git_at.patch_trees(&trees.0, &trees.1).unwrap().to_string();
    assert!(
        ours.contains("+three\n\\ No newline at end of file\n"),
        "{ours}"
    );
    let ours = Patch::read_bytes(ours.as_bytes()).unwrap();
    assert_eq!(git_at.apply_patch(&trees.0, &ours).unwrap(), trees.1);
}

/// Applies a person's patch of what `edit` commits over `base`, made with each kind of prefix, and compares the tree it makes with the edit's.
fn repatched(base: &[(&str, &str)], edit: impl Fn(&Path)) {
    let dir = repo(base);
    let from = at(&open(dir.path()), "HEAD");
    edit(dir.path());
    let git_at = open(dir.path());
    let to = at(&git_at, "HEAD");
    let trees = [&from, &to].map(|commit| git_at.tree_of(commit).unwrap());
    let (from, to) = (from.to_string(), to.to_string());
    for prefix in [
        "diff.noprefix=false",
        "diff.noprefix=true",
        "diff.mnemonicPrefix=true",
    ] {
        let written = git(dir.path(), &["-c", prefix, "diff", "-M", &from, &to]);
        let patch = Patch::read_bytes(format!("{written}\n").as_bytes()).unwrap();
        let applied = git_at.apply_patch(&trees[0], &patch);
        assert_eq!(applied.unwrap(), trees[1], "{prefix}: {written}");
    }
}

#[test]
fn a_patch_changes_the_files_its_header_names_whatever_prefixes_it_was_made_with() {
    // Folders named as git's own prefixes are.
    repatched(
        &[("a/foo", "same\n"), ("foo", "same\n"), ("z", "z\n")],
        |dir| {
            Disk::remove_file(&dir.join("a/foo")).unwrap();
            commit(dir, &[], "Remove");
        },
    );
    repatched(&[("z", "z\n")], |dir| {
        git(dir, &["mv", "z", "y"]);
        commit(dir, &[("b/new", "n\n"), ("b/empty", "")], "More");
    });
    repatched(&[("a/x", "one\ntwo\nthree\n"), ("x", "x\n")], |dir| {
        Disk::make_dir(&dir.join("b")).unwrap();
        git(dir, &["mv", "a/x", "b/y"]);
        git(dir, &["update-index", "--chmod=+x", "x"]);
        git(dir, &["commit", "-q", "-m", "Move"]);
        git(dir, &["checkout", "-q", "--", "."]);
    });
    // A folder that becomes a file, and a file that becomes a folder.
    repatched(&[("d/x", "x\n"), ("e", "e\n")], |dir| {
        git(dir, &["rm", "-q", "d/x", "e"]);
        commit(dir, &[("d", "d\n"), ("e/y", "y\n")], "Swap");
    });
}

#[test]
fn a_patch_replaces_no_file_it_does_not_name_and_reads_none_that_is_not_there() {
    let dir = repo(&[("new", "a person's\n"), ("dir/x", "x\n")]);
    let git_at = open(dir.path());
    let tree = git_at.tree_of(&at(&git_at, "HEAD")).unwrap();
    let applied = |patch: &str| {
        let patch = Patch::read_bytes(patch.as_bytes()).unwrap();
        git_at.apply_patch(&tree, &patch)
    };
    let create = |path: &str| {
        format!(
            "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1 @@\n+other\n"
        )
    };
    for path in ["new", "dir", "new/below"] {
        assert!(applied(&create(path)).is_err(), "{path} is taken");
    }
    let onto_new =
        "diff --git a/dir/x b/new\nsimilarity index 100%\nrename from dir/x\nrename to new\n";
    assert!(applied(onto_new).is_err());
    let gone =
        "diff --git a/gone b/there\nsimilarity index 100%\nrename from gone\nrename to there\n";
    assert!(applied(gone).is_err());
    assert!(applied(&create("free")).is_ok());

    // A name another file of the patch gives up is free, wherever the patch says so.
    let shifted = "diff --git a/dir/x b/new\nsimilarity index 100%\nrename from dir/x\nrename to new\ndiff --git a/new b/old\nsimilarity index 100%\nrename from new\nrename to old\n";
    let shifted = applied(shifted).unwrap();
    let held = |name: &str| {
        let file = git_at.file_at(&shifted, &path(name)).unwrap()?;
        Some(blob_text(&git_at, &file.blob))
    };
    assert_eq!(
        ["new", "old", "dir/x"].map(held),
        [
            Some("x\n".to_owned()),
            Some("a person's\n".to_owned()),
            None
        ]
    );
}

#[test]
fn a_removed_worktree_whose_branch_stays_is_an_error() {
    let dir = repo(&[("a.txt", "a\n")]);
    let work = fair_os::Scratch::new().unwrap();
    let writer = writer(dir.path());
    let (head, job) = (at(&writer, "HEAD"), branch("job"));
    let (first, other) = (work.path().join("first"), work.path().join("other"));
    writer.reset_worktree(&first, &job, &head, &[]).unwrap();
    git(&first, &["switch", "-q", "--detach"]);
    let other_dir = other.display().to_string();
    git(dir.path(), &["worktree", "add", "-q", &other_dir, "job"]);
    assert!(writer.remove_worktree(&first, &job).is_err());
    assert!(!Disk::exists(&first));

    // The rest goes when it is asked again, and a branch that is gone already is no error.
    writer.remove_worktree(&other, &job).unwrap();
    assert_eq!(writer.ref_commit(&RefName::branch(&job)).unwrap(), None);
    writer.remove_worktree(&other, &job).unwrap();
}

#[test]
fn a_snapshot_takes_untracked_files_and_the_local_ones_the_exclude_file_hides() {
    let dir = repo(&[(".gitignore", "*.log\n"), ("a.txt", "a\n")]);
    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("new.txt")),
        &Whole(String::from("new\n")),
    )
    .unwrap();
    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("build.log")),
        &Whole(String::from("log\n")),
    )
    .unwrap();
    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("kept.fair")),
        &Whole(String::from("kept\n")),
    )
    .unwrap();
    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("[draft].md")),
        &Whole(String::from("draft\n")),
    )
    .unwrap();
    fair_os::WholeFile::write_whole(
        Path::new(&dir.path().join("a.txt")),
        &Whole(String::from("edited\n")),
    )
    .unwrap();
    let git_at = writer(dir.path());
    let local = [
        PathRule::ending(fair_base::fixed!(FileEnding, ".fair")),
        PathRule::file(path("[draft].md")),
    ];
    git_at.exclude(&local).unwrap();
    git_at.exclude(&local).unwrap();
    let names = |local: &[PathRule]| -> Vec<String> {
        let tree = git_at.snapshot(local).unwrap();
        (git_at.files(&tree, &RepoDir::TOP).unwrap().into_keys())
            .map(|path| path.to_string())
            .collect()
    };
    assert_eq!(names(&[]), [".gitignore", "a.txt", "new.txt"]);
    assert_eq!(
        names(&local),
        [".gitignore", "[draft].md", "a.txt", "kept.fair", "new.txt"]
    );
    let exclude = text(&dir.path().join(".git/info/exclude"));
    assert_eq!(exclude.lines().filter(|l| *l == "*.fair").count(), 1);
    // The checkout's index is untouched.
    assert_eq!(git(dir.path(), &["diff", "--cached", "--name-only"]), "");
}

#[test]
fn merged_at_counts_a_root_commits_change_in_a_merged_orphan_history() {
    let dir = repo(&[("a.txt", "a\n")]);
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let work = commit(dir.path(), &[("orphan.txt", "from orphan\n")], "Add orphan");

    // Create an unrelated orphan root commit carrying the same added file.
    git(dir.path(), &["switch", "-q", "--orphan", "orphan"]);
    let orphan_root = commit(
        dir.path(),
        &[("orphan.txt", "from orphan\n")],
        "Orphan root",
    );

    // Advance main with another file and merge the orphan history into main.
    git(dir.path(), &["switch", "-q", "main"]);
    let _other = commit(dir.path(), &[("b.txt", "b\n")], "Other on main");
    git(
        dir.path(),
        &[
            "merge",
            "-q",
            "--allow-unrelated-histories",
            "-m",
            "Merge orphan",
            "orphan",
        ],
    );
    let git_at = open(dir.path());
    let target = at(&git_at, "HEAD");

    assert_eq!(git_at.merged_at(&work, &target).unwrap(), Some(orphan_root));
}
