//! The host driven through the fake backend over a real git repository.
//! Git is the boundary here, so each test makes a small temporary repo.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

mod common;

use common::cargo::CannedCargo;
use common::{
    Began as _, DryRuns as _, FakeBackend, Plain as _, Shows as _, Spelled, Taken, TestHost,
    check_call, check_result_from_wire, excerpt, page, sent, texts, tool_words, worker_check,
};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use fair_agent::{Access, Backend, Fake, SessionId, SessionState};
use fair_base::{
    CallAgain, EditKind, Fails as _, Failure, JobHash, Plainly, RepoPath, ReportKind, RuntimeDir,
};
use fair_carry::{
    Decided, Decision, GivenIndex, IndexSource, JobStands, RowId, Said, TaskEnded, TaskId,
    TaskState, Tell, Verdict,
};
use fair_host::{Host, SlowKind, SlowWork, StateEdit};
use fair_os::{Disk, FileLock};
use fair_project::{DesignFinished, NonBlankWords, Report, Repository};
use fair_protocol::calls::{self, HostCall as _};
use fair_protocol::events::{
    Event, EventChoice, Fact, FeedItem, HostOp, Ruled, Ruling, Stall, Told,
};
use fair_protocol::statements::{ReviewEnd, ReviewOf, ReviewRange};
use fair_protocol::views::{
    Brief, CheckReply, Details, EventWaits, NextStep, ReviewBrief, ReviewReply, Reviewing,
};
use fair_protocol::{
    CallRefused, Caller, Error, EventId, Home, HostLock, HostMode, Hosts as _, OnDisk, Returns,
    Role, Service, UserDir,
};

/// An empty code index in place of rust-analyzer's.
fn given() -> IndexSource {
    IndexSource::Given(GivenIndex::default())
}

const ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\n";

/// The tool's settings file.
const SETTINGS: &str = "design/meta/settings.toml";

/// The tool's settings of a tooled project.
const TOOLED: &str = "mode = \"tooled\"\n";

/// The `notes` page, the one output the tests' design declares.
const PAGE: &str = common::PAGE;

/// The `notes` folder: its intent, saying `name`, and the one node the page
/// states.
fn notes(name: &str) -> String {
    format!("# fair\nrecord note {{ text: text = \"{name}\" }}\n")
}

/// Where the tests' repositories go: the build's own temporary directory,
/// so a run that is killed leaves nothing in the system's.
fn scratch_dir() -> &'static Path {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
}

/// Who `caller`, working in `cwd`, is among the job checkouts `jobs`, as a user directory that links them finds it.
fn home_among(caller: &Caller, cwd: &Path, jobs: &[PathBuf]) -> Home {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = scratch_dir().join(format!("fair-user-{}-{n}", std::process::id()));
    let user = UserDir::at(dir.clone());
    for job in jobs {
        user.note(&Disk::resolved(job).unwrap().unwrap()).unwrap();
    }
    let home = user.home(caller, cwd);
    let _ = fair_os::Disk::remove_dir(&dir);
    home
}

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        Self::on_branch(name, "main")
    }

    fn on_branch(name: &str, branch: &str) -> Self {
        Self::with(name, branch, "design/root.fair", ROOT)
    }

    /// A shared repository that holds no design. It tracks the page, so a
    /// tooled job writes the page on its branch rather than as a generated doc.
    fn shared(name: &str) -> Self {
        let repo = Self::with(name, "main", "README.md", "Shared.\n");
        repo.write(PAGE, "# Notes\n\n## notes\n");
        repo.git(&["add", "--all"]);
        repo.git(&["commit", "--quiet", "--amend", "--no-edit"]);
        repo
    }

    fn with(name: &str, branch: &str, path: &str, text: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = scratch_dir().join(format!("fair-host-it-{name}-{}-{n}", std::process::id()));
        let _ = fair_os::Disk::remove_dir(&dir);
        fair_os::Disk::make_dir(&dir).unwrap();
        // Match the resolved repository root even when Cargo's temporary path includes "..".
        let repo = Self(Disk::real(&dir));
        repo.git(&["init", "--quiet", "-b", branch]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.write(path, text);
        repo.git(&["add", "--all"]);
        repo.git(&["commit", "--quiet", "-m", "Start"]);
        repo
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn git(&self, args: &[&str]) -> String {
        common::git_in(&self.0, args)
    }

    fn write(&self, path: &str, text: &str) {
        common::write_design(&self.0, path, text);
    }

    /// Writes `root` as the design's root file, with the settings of a tooled project.
    fn write_tooled(&self, root: &str) {
        self.write("design/root.fair", root);
        self.write(SETTINGS, TOOLED);
    }

    fn read(&self, path: &str) -> String {
        common::text_of(self.0.join(path)).unwrap()
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        start_in(&self.0, backend)
    }
}

/// A host of the checkout `root` on `backend`'s sessions, which looks at HEAD once it started, as a session's start of its host does, and has run what that left due.
fn start_in(root: &Path, backend: &FakeBackend) -> TestHost {
    let host = started_in(root, backend);
    host.drained();
    host
}

/// A host of the checkout `root` on `backend`'s sessions, which looks at HEAD once it started, with what that left due still running.
fn started_in(root: &Path, backend: &FakeBackend) -> TestHost {
    started_with(root, backend, common::options(backend.index(), false))
}

/// [`started_in`], the host started with `options`.
fn started_with(root: &Path, backend: &FakeBackend, options: fair_host::Options) -> TestHost {
    let host = common::background(root, backend, options).unwrap();
    host.poke();
    TestHost::new(host, root)
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fair_os::Disk::remove_dir(&self.0);
    }
}

/// Renders one feed item to plain text for assertions.
fn render_feed_item(item: &FeedItem) -> String {
    match item {
        FeedItem::Raised(event) => common::event_text(event),
        FeedItem::Worker(told) => common::render_told(told),
        FeedItem::Unsaved(err) => format!("unsaved: {}", Plainly(err)),
    }
}

/// Each line the feed holds now, rendered plainly.
fn lines(feed: &Receiver<FeedItem>) -> Vec<String> {
    feed.try_iter()
        .map(|item| render_feed_item(&item))
        .collect()
}

/// Each raised event the feed holds now.
fn feed_events(feed: &Receiver<FeedItem>) -> Vec<Event> {
    feed.try_iter()
        .filter_map(|item| match item {
            FeedItem::Raised(event) => Some(event),
            _ => None,
        })
        .collect()
}

/// Drains every check and slow lane on `host`, then reads the settled or checks-failed event from `feed`.
fn settled_on_feed(host: &Host, feed: &Receiver<FeedItem>) -> Event {
    host.drained();
    feed_events(feed)
        .into_iter()
        .find(|event| {
            matches!(
                event.fact(),
                Fact::Engine(Said::Settled(_) | Said::ChecksFailed { .. })
            )
        })
        .expect("a settled or checks-failed event on the feed")
}

/// Whether `fact` records a host stall, host fault, or engine stuck/unbuilt/failed condition.
fn is_stuck_fact(fact: &Fact) -> bool {
    matches!(
        fact,
        Fact::Stalled { .. }
            | Fact::Faulted { .. }
            | Fact::Engine(
                Said::Stuck { .. }
                    | Said::Unbuilt { .. }
                    | Said::LandFailed(_)
                    | Said::Failed { .. }
            )
    )
}

/// Non-blank words built from a test string.
fn non_blank(text: &str) -> NonBlankWords {
    NonBlankWords::try_from(sent(text)).unwrap()
}

/// Whether `design` reports a merged design.
fn design_merged(design: Option<&DesignFinished>) -> bool {
    design.is_some_and(|d| Plainly(&d.end).to_string().starts_with("Merged "))
}

/// Fetches a reviewer's typed review brief.
fn review_brief(host: &TestHost, reviewer: &SessionId) -> ReviewBrief {
    match host
        .brief(&Caller::worker(reviewer), calls::Brief {})
        .unwrap()
    {
        Brief::Review(review) => review,
        other @ Brief::Task(_) => panic!("expected review brief, got {other:?}"),
    }
}

/// Each worker's workspace, by its launch.
fn workspace(repo: &Repo, backend: &FakeBackend, worker: &SessionId) -> PathBuf {
    let (_, launch, _) = backend
        .launched()
        .into_iter()
        .find(|(id, _, _)| id == worker)
        .unwrap();
    backend.worktree(repo.path(), launch.name())
}

/// Writes the page in a worker's workspace with `text` as its prose.
fn write_outputs(repo: &Repo, backend: &FakeBackend, worker: &SessionId, text: &str) {
    common::write_page(&workspace(repo, backend, worker), text);
}

/// Writes the page in a worker's workspace, hands it back, and gives what the worker's feed told it by then.
fn hand_back(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    worker: &SessionId,
    text: &str,
) -> Vec<Told> {
    write_outputs(repo, backend, worker, text);
    common::told(&*host.arc(), worker, || {
        let done = finished_call(&host.arc(), worker);
        host.drained();
        done
    })
    .unwrap()
}

/// Has `worker` call submit with no rows, and gives the reply.
fn finished_call(host: &Host, worker: &SessionId) -> Result<fair_carry::HandBack, Error> {
    host.submit(
        &Caller::worker(worker),
        calls::Submit {
            summary: sent("finished"),
            ..calls::Submit::default()
        },
    )
}

/// Writes the page in a worker's workspace and submits it.
fn finish(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    worker: &SessionId,
    text: &str,
) -> Taken {
    write_outputs(repo, backend, worker, text);
    host.done(worker, "finished").unwrap()
}

#[test]
fn design_edits_land_as_one_commit_per_change_on_the_scratch_branch() {
    let repo = Repo::new("land");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    assert_eq!(repo.git(&["branch", "--show-current"]), "fair/scratch");
    let feed = host.feed(&Caller::default());

    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let launched = backend.launched();
    assert_eq!(launched.len(), 1, "one tile holds the page");
    let (worker, launch, _) = &launched[0];
    // A worker's tools are its returns' fixed set, so a forward task's session lists the design tool too, and the host refuses its call.
    assert!(tool_words(launch).contains(&"design"));
    assert!(host.holds(&Caller::worker(worker)));
    assert!(!host.holds(&Caller::worker(&"someone".parse::<SessionId>().unwrap())));

    // The brief resets the workspace to the task input.
    let brief = host
        .brief(&Caller::worker(worker), calls::Brief {})
        .unwrap();
    assert!(common::heard(&brief).contains("was reset"));
    let dir = workspace(&repo, &backend, worker);
    assert!(!Disk::exists(&dir.join(PAGE)));

    // The Stop hook sends an unsubmitted worker back once, and a second stop relaunches it.
    assert!(
        host.turn_ends(&Caller::worker(worker), calls::TurnEnds {})
            .is_some()
    );
    assert_eq!(
        host.turn_ends(&Caller::worker(worker), calls::TurnEnds {}),
        None
    );
    host.arc().drained();
    let second = backend.launched()[1].0.clone();
    host.brief(&Caller::worker(&second), calls::Brief {})
        .unwrap();

    assert_eq!(
        finish(&repo, &backend, &host, &second, "first\n"),
        Taken::default()
    );

    // The change landed: outputs and record in one commit on the design edit.
    let landed = repo.git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(landed.starts_with("Carry design change c1"));
    for path in [PAGE, ".fair/carry"] {
        assert!(landed.contains(path), "{path} missing from {landed}");
    }
    assert_eq!(repo.read(PAGE), page("first\n"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert!(
        (repo.read(".fair/carry").lines())
            .any(|line| line.starts_with("part\t") && line.contains("/document\t"))
    );
    let told = feed_events(&feed);
    assert!(
        told.iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Settled(_)))),
        "{told:?}"
    );
    assert!(
        !told
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Landed { .. }))),
        "{told:?}"
    );

    // A second edit reuses the tile's worker, and only its stale section runs.
    let second_dir = workspace(&repo, &backend, &second);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert_eq!(backend.launched().len(), 2);
    assert_eq!(backend.woken().len(), 1);
    let brief = host
        .brief(&Caller::worker(&second), calls::Brief {})
        .unwrap();
    assert!(!brief.as_str().contains("its head"), "{}", brief.as_str());
    assert_eq!(repo_file(&second_dir, PAGE), page("first\n"));
    assert_eq!(
        finish(&repo, &backend, &host, &second, "second\n"),
        Taken::default()
    );
    assert_eq!(repo.read(PAGE), page("second\n"));

    // Undo reverts the change's commit.
    host.undo(calls::Undo {
        change: common::from_text("c2"),
    })
    .unwrap();
    assert_eq!(repo.read(PAGE), page("first\n"));
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

/// A host whose slow work of `kinds` waits until the test runs it, and that work, with the lands of its first settle run.
fn start_holding(repo: &Repo, backend: &FakeBackend, kinds: &[SlowKind]) -> (TestHost, SlowWork) {
    let slow = SlowWork::holding(kinds);
    let options = common::queued(backend.index(), false, slow.clone());
    let host = common::background(repo.path(), backend, options).unwrap();
    host.poke();
    host.drained();
    let host = TestHost::new(host, repo.path());
    run_held(&host, &slow, SlowKind::Land);
    (host, slow)
}

/// Runs each held piece of `kind`, and what each leaves due, until none waits.
fn run_held(host: &TestHost, slow: &SlowWork, kind: SlowKind) {
    while slow.finish(kind) {
        host.drained();
    }
}

/// A land moves the branch only from the commit it was read at: when another
/// commit arrives while the land waits to run, the land does not move, reads
/// HEAD, and the change lands again on top of the new commit, with no conflict.
#[test]
fn a_commit_that_arrives_while_a_change_lands_stays_under_it() {
    let repo = Repo::new("arrives");
    let backend = FakeBackend::new();
    let (host, slow) = start_holding(&repo, &backend, &[SlowKind::Land]);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "one\ntwo\nthree\n");
    run_held(&host, &slow, SlowKind::Land);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    // The follow's rows land before the change plans.
    run_held(&host, &slow, SlowKind::Land);
    host.read();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "ONE\ntwo\nthree\n"),
        Taken::default()
    );
    // Another commit moves the branch while the change's land waits to run.
    assert_eq!(slow.waiting(), [SlowKind::Land]);
    let other = repo.git(&["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "Other"]);
    repo.git(&["update-ref", "refs/heads/fair/scratch", &other]);
    run_held(&host, &slow, SlowKind::Land);
    assert!(
        host.events(calls::Events { since: None })
            .iter()
            .all(|e| !matches!(e.fact(), Fact::Engine(Said::Conflicted(_))))
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), other);
    assert!(repo.git(&["log", "--format=%s", "-1"]).contains("c2"));
    assert_eq!(
        repo.git(&["show", "HEAD:docs/notes.md"]),
        page("ONE\ntwo\nthree")
    );
    assert_eq!(repo.read(PAGE), page("ONE\ntwo\nthree\n"));
}

#[test]
fn a_dirty_file_a_land_writes_becomes_a_conflict_and_retry_lands_the_change() {
    let repo = Repo::new("conflict");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    // The user leaves an uncommitted edit in an output of the change.
    repo.write(PAGE, &page("mine\n"));
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "theirs\n"),
        Taken::default()
    );
    let _conflict_event = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Conflicted(_))));
    let (change, paths) = host
        .status(calls::Status {})
        .slot
        .decisions
        .into_iter()
        .find_map(|d| match d {
            Decision::Conflict { change, paths } => Some((change, paths)),
            _ => None,
        })
        .expect("a conflict decision");
    assert!(paths.iter().any(|p| p.to_string() == PAGE), "{paths:?}");
    // Once the user moves their edit away, a rebuild lands the change.
    repo.git(&["checkout", "--", PAGE]);
    host.decide_engine(Decided::Rebuild { change }).unwrap();
    assert_eq!(repo.read(PAGE), page("theirs\n"));
}

#[test]
fn an_ignored_file_a_land_would_add_becomes_a_conflict_and_keeps_its_content() {
    let repo = Repo::new("ignored");
    let outline = format!(
        ".fair/docs/{}/document/outline.md",
        common::id_of(&repo.0, "notes_guide")
    );
    repo.write(".gitignore", &format!("{outline}\n"));
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "--quiet", "-m", "Ignore"]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write(&outline, "mine\n");
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");
    let _conflict_event = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Conflicted(_))));
    let paths = host
        .status(calls::Status {})
        .slot
        .decisions
        .into_iter()
        .find_map(|d| match d {
            Decision::Conflict { paths, .. } => Some(paths),
            _ => None,
        })
        .expect("a conflict decision");
    assert!(paths.iter().any(|p| p.to_string() == outline), "{paths:?}");
    assert_eq!(repo.read(&outline), "mine\n");
}

#[test]
fn a_repository_on_master_moves_to_the_scratch_branch() {
    let repo = Repo::on_branch("master", "master");
    let _host = repo.start(&FakeBackend::new());
    assert_eq!(repo.git(&["branch", "--show-current"]), "fair/scratch");
}

#[test]
fn a_repository_on_main_moves_to_the_settings_scratch_branch() {
    let repo = Repo::new("custom-scratch");
    repo.write("design/meta/settings.toml", "scratch_branch = \"other\"\n");
    common::commit_all(repo.path());
    let _host = repo.start(&FakeBackend::new());
    assert_eq!(repo.git(&["branch", "--show-current"]), "other");
}

#[test]
fn a_repository_on_another_branch_stays_on_it() {
    let repo = Repo::on_branch("feature", "feature");
    let _host = repo.start(&FakeBackend::new());
    assert_eq!(repo.git(&["branch", "--show-current"]), "feature");
}

#[test]
fn a_checkout_on_main_refuses_to_start_while_another_has_the_scratch_branch() {
    let repo = Repo::new("scratch-taken");
    let _host = repo.start(&FakeBackend::new());
    let job = Job(repo.path().with_extension("main"));
    worktree_add(&repo, None, &job.0, Some("main"));
    let options = common::options(IndexSource::default(), false);
    let Err(err) = common::background(&job.0, &FakeBackend::new(), options) else {
        panic!("a second checkout took the scratch branch");
    };
    let text = err.to_string();
    let main = fair_os::Disk::resolved(repo.path()).unwrap().unwrap();
    assert!(
        text.contains(&format!(
            "`fair/scratch` is checked out in `{}`",
            main.display()
        )),
        "{text}"
    );
    assert_eq!(
        common::git_in(&job.0, &["branch", "--show-current"]),
        "main"
    );
}

/// Adds a linked worktree of `repo` at `dir`, on a new `branch` when one is given, from `start` or HEAD.
fn worktree_add(repo: &Repo, branch: Option<&str>, dir: &Path, start: Option<&str>) {
    let mut args: Vec<&OsStr> = ["worktree", "add", "--quiet"].map(OsStr::new).to_vec();
    if let Some(branch) = branch {
        args.extend([OsStr::new("-b"), OsStr::new(branch)]);
    }
    args.push(dir.as_os_str());
    args.extend(start.map(OsStr::new));
    common::git_os(repo.path(), &args);
}

/// A linked worktree of a repository on its own branch, removed on drop.
struct Job(PathBuf);

impl Job {
    fn add(repo: &Repo, branch: &str) -> Self {
        let dir = repo.path().with_extension(branch);
        let _ = fair_os::Disk::remove_dir(&dir);
        worktree_add(repo, Some(branch), &dir, None);
        Self(dir)
    }

    fn write(&self, path: &str, text: &str) {
        common::write_design(&self.0, path, text);
    }

    fn start(&self, backend: &FakeBackend) -> TestHost {
        start_in(&self.0, backend)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = fair_os::Disk::remove_dir(&self.0);
    }
}

#[test]
fn hosts_in_two_job_checkouts_land_on_their_own_branches_with_their_own_workers() {
    let repo = Repo::new("jobs");
    let (one, two) = (Job::add(&repo, "job1"), Job::add(&repo, "job2"));
    let backend = FakeBackend::new();
    let hosts = [one.start(&backend), two.start(&backend)];
    for (job, host) in [&one, &two].into_iter().zip(&hosts) {
        job.write("design/notes/pub.fair", &notes("notes"));
        host.poke();
    }
    let launched = backend.launched();
    assert_eq!(launched.len(), 2, "one worker per job for the same tile");
    let (first, second) = (&launched[0], &launched[1]);
    assert_ne!(first.1.name(), second.1.name());
    assert_eq!(first.2.start(), one.0);
    assert_eq!(second.2.start(), two.0);
    let checkouts = [one.0.clone(), two.0.clone()];
    for ((worker, launch, _), (job, host)) in
        launched.iter().zip([&one, &two].into_iter().zip(&hosts))
    {
        host.brief(&Caller::worker(worker), calls::Brief {})
            .unwrap();
        // A worker finds its host by its id and its launch name, not by its directory.
        let caller = Caller::launched(worker, launch.name());
        let found = home_among(&caller, Path::new("/"), &checkouts);
        assert_eq!(
            found.root().map(|at| at.as_os_str()),
            Some(job.0.as_os_str()),
            "{found:?}"
        );
        assert_eq!(
            finish(&repo, &backend, host, worker, "done\n"),
            Taken::default()
        );
    }
    for branch in ["job1", "job2"] {
        let subject = repo.git(&["log", "--format=%s", "-1", branch]);
        assert!(subject.starts_with("Carry design change c1"), "{subject}");
    }
    assert_eq!(repo.git(&["log", "--format=%s", "-1", "main"]), "Start");
    let person = home_among(&Caller::default(), &one.0, &[]);
    assert_eq!(
        person.root().map(|at| at.as_os_str()),
        Some(one.0.as_os_str())
    );
}

#[test]
fn a_starting_host_keeps_the_workers_of_a_removed_job_checkout() {
    let repo = Repo::new("keep");
    let job = Job::add(&repo, "job1");
    let backend = FakeBackend::new();
    let host = job.start(&backend);
    job.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    drop(host);
    // No checkout has the job's hash once its checkout is gone.
    fair_os::Disk::remove_dir(&job.0).unwrap();

    let _host = repo.start(&backend);
    assert_eq!(removed_workers(&backend), []);
    assert!(Disk::exists(&dir));
}

#[test]
fn orphans_lists_a_removed_jobs_refs_and_removes_them_on_request() {
    let repo = Repo::new("orphans");
    let (gone, kept) = (Job::add(&repo, "job1"), Job::add(&repo, "job2"));
    let backend = FakeBackend::new();
    let hosts = [gone.start(&backend), kept.start(&backend)];
    for (job, host) in [&gone, &kept].into_iter().zip(&hosts) {
        job.write("design/notes/pub.fair", &notes("notes"));
        host.poke();
    }
    let job = JobHash::of(&Disk::resolved(&gone.0).unwrap().unwrap());
    let live = JobHash::of(&Disk::resolved(&kept.0).unwrap().unwrap());
    drop(hosts);
    fair_os::Disk::remove_dir(&gone.0).unwrap();
    // Tooled jobs' design branches.
    for of in [&job, &live] {
        repo.git(&["update-ref", &format!("refs/fair/design/jobs/{of}"), "HEAD"]);
    }

    let jobs = common::jobs(&backend);
    let found = jobs.orphans(repo.path()).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    let shown = found[0].to_string();
    assert!(shown.starts_with(&format!("job {job}: ")), "{shown}");
    assert!(shown.contains("its design branch among them"), "{shown}");
    assert!(matches!(
        jobs.remove(repo.path(), live).map_err(Error::from),
        Err(Error::Refused(_))
    ));

    jobs.remove(repo.path(), job).unwrap();
    let refs = |prefix: &str| repo.git(&["for-each-ref", prefix]);
    assert_eq!(refs(&format!("refs/fair/jobs/{job}/")), "");
    assert_eq!(refs(&format!("refs/fair/design/jobs/{job}")), "");
    assert_ne!(refs(&format!("refs/fair/design/jobs/{live}")), "");
    assert_eq!(jobs.orphans(repo.path()).unwrap(), Vec::new());
}

#[test]
fn finish_on_a_host_that_never_resumed_retires_the_parked_workers_unwoken_and_unparks_the_job() {
    let repo = Repo::new("parkedfinish");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    drop(host);
    let claim = fair_project::Repository::claim(repo.path())
        .unwrap()
        .unwrap();
    OnDisk.park(&claim, std::slice::from_ref(&worker)).unwrap();
    drop(claim);
    backend.set_state(&worker, SessionState::Stopped);
    let options = common::options(backend.index(), true);
    let host = common::background(repo.path(), &backend, options).unwrap();
    // A watcher's cut before finish wakes no parked worker.
    host.poke();
    assert_eq!(backend.resumed(), []);
    host.finish(common::MERGE).unwrap();
    assert_eq!(backend.resumed(), []);
    assert_eq!(removed_workers(&backend), [worker]);
    assert!(!matches!(
        OnDisk.standing(repo.path(), Caller::default()),
        fair_protocol::JobStanding::Parked
    ));
}

#[test]
fn finish_retires_only_this_jobs_workers_and_stops_the_host() {
    let repo = Repo::new("finish");
    let job = Job::add(&repo, "job1");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let other = job.start(&backend);
    job.write("design/notes/pub.fair", &notes("notes"));
    other.poke();
    let theirs = backend.launched()[1].0.clone();
    other
        .brief(&Caller::worker(&theirs), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::default());

    let finished = host.finish(common::MERGE).unwrap();
    assert!(finished.retired.contains(&worker), "{finished:?}");
    assert_eq!(
        finished.dropped.as_ref().map(Spelled::spelled).as_deref(),
        Some("c1")
    );
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert!(
        backend.forgotten().contains(&Disk::real(repo.path())),
        "finish must ask backend to forget the finished job's checkout: {:?}",
        backend.forgotten()
    );
    assert!(!Disk::exists(&workspace(&repo, &backend, &worker)));
    assert!(Disk::exists(&workspace(&repo, &backend, &theirs)));
    // Only the other job keeps refs.
    let theirs_refs = format!(
        "refs/fair/jobs/{}/",
        JobHash::of(&Disk::resolved(&job.0).unwrap().unwrap())
    );
    for line in repo
        .git(&["for-each-ref", "--format=%(refname)", "refs/fair/jobs/"])
        .lines()
    {
        assert!(line.starts_with(&theirs_refs), "{line}");
    }
    // Every feed ends, and the host starts nothing more.
    assert_eq!(feed.try_recv(), Err(TryRecvError::Disconnected));
    assert_eq!(
        host.feed(&Caller::default()).try_recv(),
        Err(TryRecvError::Disconnected)
    );
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert!(host.run(&[], &[], None).is_err());
    assert_eq!(backend.launched().len(), 2);
    // The checkout is free for the next host while the old one winds down.
    assert!(
        common::background(
            repo.path(),
            &backend,
            common::options(backend.index(), false),
        )
        .is_ok()
    );
}

#[test]
fn a_host_after_finish_numbers_its_changes_from_c1() {
    let repo = Repo::new("renumber");
    let backend = FakeBackend::new();
    let (host, _) = one_worker(&repo, &backend);
    let finished = host.finish(common::MERGE).unwrap();
    assert_eq!(
        finished.dropped.as_ref().map(Spelled::spelled).as_deref(),
        Some("c1")
    );
    drop(host);
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c1"
    );
}

#[test]
fn a_next_start_after_finish_keeps_events_past_the_old_newest_seq_and_nothing_else() {
    let repo = Repo::new("finishlog");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let newest = host
        .events(calls::Events { since: None })
        .last()
        .unwrap()
        .id();
    assert!(newest > EventId::FIRST);
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = repo.start(&backend);
    // The newest event of the job that finished (its Ended fact) is the oldest kept; the new job's first look settles after it.
    let kept = host.events(calls::Events { since: None });
    assert_eq!(kept[0].id(), newest.next(), "{kept:?}");
    assert!(
        matches!(kept[0].fact(), Fact::Engine(Said::Ended { .. })),
        "{kept:?}"
    );
    assert!(
        kept[1..].iter().all(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Settled(_) | Said::Unchanged(_))
        )),
        "{kept:?}"
    );
    assert_eq!(host.status(calls::Status {}).open, [] as [EventId; 0]);
    // An undo of a change the finished job landed reverts nothing, and says so.
    host.undo(calls::Undo {
        change: common::from_text("c1"),
    })
    .unwrap();
    host.look();
    let said = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Unbuilt { .. })));
    assert!(common::event_text(&said).contains("c1"), "{said:?}");
    assert_eq!(repo.git(&["log", "--format=%s"]).matches("Undo").count(), 0);

    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c1"
    );
    let worker = backend.launched().last().unwrap().0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "again\n");
    let next = host.events(calls::Events {
        since: Some(newest),
    });
    assert!(next[0].id() > newest, "{next:?}");
    assert!(
        next.iter().any(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == "c1"
        )),
        "{next:?}"
    );
}

/// Starts a host, then lands one change with its worker's output.
fn landed_once(repo: &Repo, backend: &FakeBackend) -> TestHost {
    let (host, worker) = one_worker(repo, backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(repo, backend, &host, &worker, "first\n"),
        Taken::default()
    );
    host
}

#[test]
fn undo_commits_only_on_the_scratch_branch_and_once_per_change() {
    let repo = Repo::new("undo");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    repo.git(&["switch", "--quiet", "main"]);
    host.look();
    // Undo replies at its move; its revert waits while HEAD is off the job branch.
    let undo = || {
        host.undo(calls::Undo {
            change: common::from_text("c1"),
        })
        .unwrap();
    };
    undo();
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "Start");
    repo.git(&["switch", "--quiet", "fair/scratch"]);
    host.look();
    let log = repo.git(&["log", "--format=%s"]);
    assert_eq!(log.matches("Undo c1").count(), 1, "{log}");
    // A second undo of the same change reverts nothing, and says so.
    undo();
    let log = repo.git(&["log", "--format=%s"]);
    assert_eq!(log.matches("Undo c1").count(), 1, "{log}");
    let said = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Unbuilt { .. })));
    assert!(common::event_text(&said).contains("c1"), "{said:?}");
}

#[test]
fn a_change_waits_with_an_event_while_head_is_off_the_scratch_branch() {
    let repo = Repo::new("offbranch");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    repo.git(&["switch", "--quiet", "-c", "side"]);
    host.look();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    // The change waits while HEAD is off the job branch, and status says so.
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::OffBranch
    );
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "Edit");
    repo.git(&["switch", "--quiet", "fair/scratch"]);
    host.look();
    assert!(
        repo.git(&["log", "--format=%s", "-1"])
            .starts_with("Carry design change c1"),
        "the change lands on the scratch branch"
    );
    assert_eq!(repo.git(&["log", "--format=%s", "-1", "side"]), "Edit");
}

/// A change whose land waits while HEAD is off the job branch waits over a
/// restart, and lands once the new host sees HEAD back on the branch.
#[test]
fn a_restarted_host_lands_a_change_that_waited_off_the_branch() {
    let repo = Repo::new("heldrestart");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    repo.git(&["switch", "--quiet", "-c", "side"]);
    host.look();
    finish(&repo, &backend, &host, &worker, "first\n");
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "Edit");
    drop(host);

    repo.git(&["switch", "--quiet", "fair/scratch"]);
    let host = repo.start(&backend);
    assert!(
        repo.git(&["log", "--format=%s", "-1"])
            .starts_with("Carry design change c1")
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.read(PAGE), page("first\n"));
}

#[test]
fn run_is_refused_while_the_host_is_paused() {
    let repo = Repo::new("pausedrun");
    let host = repo.start(&FakeBackend::new());
    host.pause(calls::Pause {});
    repo.write("design/notes/pub.fair", &notes("paused"));
    host.poke();
    assert!(matches!(host.run(&[], &[], None), Err(Error::Invalid(_))));
    assert_eq!(
        host.run(&["document".into()], &[], None).unwrap(),
        fair_protocol::views::Ran::Waits
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

#[test]
fn a_paused_host_launches_no_worker_until_it_resumes() {
    let repo = Repo::new("pausedlaunch");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.pause(calls::Pause {});
    backend.set_state(&worker, SessionState::Stopped);
    host.observe_workers().unwrap();
    // The host relaunches the ended worker's task into NeedsSeat, and while paused launches no worker.
    host.observe_workers().unwrap();
    host.poke();
    assert_eq!(backend.launched().len(), 1);
    host.resume();
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_pause_holds_a_taken_tasks_result_until_resume() {
    let repo = Repo::new("pauseddone");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.pause(calls::Pause {});
    // The result waits unjudged while the job is paused, so the worker hears no verdict yet.
    assert_eq!(hand_back(&repo, &backend, &host, &worker, "first\n"), []);
    assert!(host.status(calls::Status {}).slot.change.is_some());

    host.resume();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(
        repo.git(&["log", "--format=%s", "-1"])
            .starts_with("Carry design change c1")
    );
}

#[test]
fn a_pause_holds_a_land_of_an_accepted_change_until_resume() {
    let repo = Repo::new("pausedland");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    repo.git(&["switch", "--quiet", "-c", "side"]);
    host.look();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    host.pause(calls::Pause {});
    repo.git(&["switch", "--quiet", "fair/scratch"]);
    host.look();
    assert!(host.status(calls::Status {}).slot.change.is_some());
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "Edit");

    host.resume();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(
        repo.git(&["log", "--format=%s", "-1"])
            .starts_with("Carry design change c1")
    );
    assert_eq!(repo.read(PAGE), page("first\n"));
}

#[test]
fn a_pause_holds_a_land_of_a_dropped_change_until_resume() {
    let repo = Repo::new("pauseddrop");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let report = Report::Open {
        targets: Vec::new(),
        at: PAGE.parse().unwrap(),
        kind: ReportKind::MAJOR,
        text: non_blank("Needs a choice."),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report })
        .unwrap();
    let change = host.status(calls::Status {}).slot.change.unwrap().id;
    host.pause(calls::Pause {});
    backend.set_state(&worker, SessionState::Stopped);
    host.observe_workers().unwrap();
    host.decide_engine(Decided::Drop { change }).unwrap();
    host.poke();
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .map(|running| running.id),
        Some(change)
    );
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "Edit");

    host.resume();
    assert_ne!(
        host.status(calls::Status {})
            .slot
            .change
            .map(|running| running.id),
        Some(change)
    );
    assert_ne!(repo.git(&["log", "--format=%s", "-1"]), "Edit");
    assert!(
        host.rows(0)
            .rows
            .iter()
            .any(|row| Plainly(row.text()).to_string().contains("Needs a choice."))
    );
}

#[test]
fn a_host_that_starts_running_accepts_a_result_held_before_it_stopped() {
    let repo = Repo::new("heldrestart");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.pause(calls::Pause {});
    assert_eq!(hand_back(&repo, &backend, &host, &worker, "first\n"), []);
    drop(host);

    let host = repo.start(&backend);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert!(
        repo.git(&["log", "--format=%s", "-1"])
            .starts_with("Carry design change c1")
    );
}

#[test]
fn the_host_is_quiet_between_worker_calls_while_a_change_runs() {
    let repo = Repo::new("quiet");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    let mut ran = 0;
    assert!(host.quiet(&mut || ran += 1));
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert!(host.quiet(&mut || ran += 1));
    assert_eq!(ran, 2);
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c1"
    );
}

#[test]
fn a_restarted_host_goes_on_with_its_change_and_keeps_its_event_ids() {
    let repo = Repo::new("restart");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::default());
    // The event log cannot be written, so the question waits in the state file and the feed says why.
    let log = RuntimeDir::of(repo.path()).path().join("events.jsonl");
    let written = common::text_of(&log).unwrap_or_default();
    let _ = fair_os::Disk::remove_file(&log);
    fair_os::Disk::make_dir(&log).unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    let items: Vec<FeedItem> = feed.try_iter().collect();
    assert!(
        items
            .iter()
            .any(|item| matches!(item, FeedItem::Unsaved(_))),
        "{items:?}"
    );
    fair_os::Disk::remove_dir(&log).unwrap();
    common::write(&log, &written);
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c1"
    );

    // The new host appends the question once and goes on with c1 on the same worker, which still waits on its answer.
    let dir = workspace(&repo, &backend, &worker);
    common::write_page(&dir, "half\n");
    drop(host);
    let host = repo.start(&backend);
    let asked: Vec<Event> = (host.events(calls::Events { since: None }).into_iter())
        .filter(|e| matches!(e.fact(), Fact::Asked(_)))
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].id(), question);
    host.poke();
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c1"
    );
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    host.answer(question, "notes").unwrap();
    let brief = common::heard(
        &host
            .brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap(),
    );
    let answered = format!("{question}: Which name?\n  Answer: notes");
    assert!(brief.contains(&answered), "{brief}");
    assert!(!brief.contains("was reset"), "{brief}");
    assert_eq!(repo_file(&dir, PAGE), page("half\n"));
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    assert_eq!(backend.launched().len(), 1);
}

#[test]
fn attention_with_no_host_says_why_a_saved_state_does_not_read() {
    let repo = Repo::new("attentionunread");
    let backend = FakeBackend::new();
    drop(landed_once(&repo, &backend));
    let state = RuntimeDir::of(repo.path()).path().join("state.jsonl");
    common::write(&state, "{\"version\":2}\n");

    let out = common::jobs(&backend)
        .attention(repo.path())
        .unwrap()
        .to_string();
    assert!(out.contains("saved state does not read"), "{out}");
    assert!(out.contains("its version is 2"), "{out}");
    // Asking moves nothing: the file stays where it was.
    assert!(Disk::exists(&state));
}

#[test]
fn attention_and_why_say_what_of_the_job_they_could_not_read() {
    let repo = Repo::new("attentionunrestored");
    let backend = FakeBackend::new();
    drop(one_worker(&repo, &backend));
    let jobs = common::jobs(&backend);
    let attention = || jobs.attention(repo.path()).unwrap();
    let why = || {
        let line = std::num::NonZeroUsize::MIN;
        let at = "design/notes/pub.fair".parse().unwrap();
        jobs.why(repo.path(), &at, line).unwrap()
    };
    assert!(attention().is_whole() && why().is_whole());

    // The state reads, and its change came from a commit this repository does not hold.
    let state = RuntimeDir::of(repo.path()).path().join("state.jsonl");
    let saved = common::text_of(&state).unwrap();
    let before = repo.git(&["rev-parse", "HEAD~1"]);
    common::write(&state, &saved.replace(&before, &"1".repeat(40)));
    for (whole, out) in [
        (attention().is_whole(), attention().to_string()),
        (why().is_whole(), why().to_string()),
    ] {
        assert!(!whole && out.contains("does not restore"), "{out}");
        assert!(!out.contains("Nothing waits on you"), "{out}");
    }
    common::write(&state, &saved);

    // A line of the rows file that reads as no row is said.
    repo.write(".fair/findings", "# fair-findings 1\nno row\n");
    repo.git(&["add", ".fair/findings"]);
    repo.git(&["commit", "--quiet", "-m", "Break the rows"]);
    let out = attention().to_string();
    assert!(!attention().is_whole() && out.contains("no row"), "{out}");
}

#[test]
fn attention_fails_when_a_part_of_the_job_does_not_read() {
    let repo = Repo::new("attentionexit");
    let passed = || {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_fairbanks"));
        command.arg("attention").current_dir(repo.path());
        !common::ran(command).by().verdict().failed()
    };
    assert!(passed());
    let runtime = RuntimeDir::of(repo.path());
    Disk::make_dir(runtime.path()).unwrap();
    common::write(runtime.path().join("state.jsonl"), "{\"version\":2}\n");
    assert!(!passed());
}

#[test]
fn attention_reads_what_waits_on_a_person_from_saved_state_with_no_host() {
    let repo = Repo::new("attention");
    let rows = "# fair-findings 1\n^n1n1n1n1\treported:disagreement\tdisagreement\tThe design and the code differ.\t\t⟦sender sent⟧\nnotes.txt\thand-edit\tconcrete edit needed\tnotes.txt was edited by hand.\tSay the same in the design.\t⟦crate fair_carry⟧\n";
    repo.write(".fair/findings", rows);
    repo.git(&["add", ".fair/findings"]);
    repo.git(&["commit", "--quiet", "-m", "Note rows"]);
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let first = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which title?"),
            },
        )
        .unwrap();
    host.answer(first, "notes").unwrap();
    let first_ruling = last_matching(&host, |f| matches!(f, Fact::Ruled(_))).id();
    let second = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which title, again?"),
            },
        )
        .unwrap();
    host.arc()
        .answer(
            &Caller::worker(&"test".parse::<SessionId>().unwrap()),
            calls::Answer {
                id: second,
                text: sent("memo"),
                reverses: Some(first_ruling),
            },
        )
        .unwrap();
    let second_ruling = last_matching(&host, |f| matches!(f, Fact::Ruled(_))).id();
    let open = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    drop(host);

    let out = common::jobs(&backend)
        .attention(repo.path())
        .unwrap()
        .to_string();
    let at = |text: &str| out.find(text).unwrap_or_else(|| panic!("{text}: {out}"));
    assert!(at("Needs an edit on a concrete layer:\n- notes.txt hand-edit") < at("Open decisions"));
    assert!(
        at(&format!(
            "Open decisions and questions:\n- {open}: question ("
        )) < at("Which name?")
    );
    assert!(at("Which name?") < at("Open findings:"));
    assert!(at("Open findings:") < at("- ^n1n1n1n1 reported:disagreement"));
    assert!(
        at("- ^n1n1n1n1 reported:disagreement")
            < at("Holds the job from settling:\n- c1 holds the change slot.")
    );
    // A reversal names the later decision and the one it overruled.
    let later = at(&format!(
        "Reversed decisions:\n- {second_ruling}: a person ruled (answered {second}: memo), reversing {first_ruling}"
    ));
    let overruled = at(&format!(
        "\n  {first_ruling}: a person ruled (answered {first}: notes)"
    ));
    assert!(at("Holds the job from settling:") < later && later < overruled);
    assert!(out.ends_with("even while a change runs.\n"), "{out}");
}

#[test]
fn why_walks_blame_from_a_line_to_the_edit_it_carried_and_the_answers_on_its_change() {
    let repo = Repo::new("why");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    host.answer(question, "notes").unwrap();
    let ruling = last_matching(&host, |f| matches!(f, Fact::Ruled(_))).id();
    finish(&repo, &backend, &host, &worker, "first\n");
    let edit = repo.git(&["log", "--format=%H", "-1", "--grep=^Edit$"]);
    drop(host);

    let out = common::jobs(&backend)
        .why(
            repo.path(),
            &PAGE.parse().unwrap(),
            std::num::NonZeroUsize::new(5).unwrap(),
        )
        .unwrap()
        .to_string();
    assert!(
        out.starts_with("docs/notes.md:5 `first` comes from "),
        "{out}"
    );
    assert!(out.contains("Carry design change c1"), "{out}");
    assert!(
        out.contains(&format!(
            "its cause is: {edit}.\n\n{}:\nEdit\n",
            &edit[..10]
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!(
            "Decisions behind it:\n- {ruling}: a person ruled (answered {question}: notes)\n"
        )),
        "{out}"
    );
}

#[test]
fn a_host_that_ended_after_its_change_moved_the_branch_records_the_land_once() {
    let repo = Repo::new("landkill");
    let backend = FakeBackend::new();
    let (host, slow) = start_holding(&repo, &backend, &[SlowKind::Land]);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    // The host ends with its land saved as begun, and the land then moves the branch with no host to hear it.
    let onto = repo.git(&["rev-parse", "HEAD"]);
    drop(host);
    assert!(slow.finish(SlowKind::Land));
    drop(slow);
    let landed = repo.git(&["rev-parse", "HEAD"]);
    assert_ne!(landed, onto);

    // The new host finds c1 on the branch, records it and lands nothing again.
    let host = repo.start(&backend);
    host.poke();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), landed);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let events = host.events(calls::Events { since: None });
    assert!(
        events
            .iter()
            .all(|e| !matches!(e.fact(), Fact::Engine(Said::Moved { .. }))),
        "{events:?}"
    );
    assert!(matches!(
        last_matching(&host, |f| matches!(f, Fact::Engine(Said::Landed { .. }))).fact(),
        Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == "c1"
    ));
    assert_eq!(landed_ref(&repo, "c1"), Some(landed));
    assert_eq!(repo.read(PAGE), page("first\n"));
}

/// The commit the ref of change `id` says it landed at, in the repository's
/// one job with change refs.
fn landed_ref(repo: &Repo, id: &str) -> Option<String> {
    landed_mark(repo, id).map(|(_, commit)| commit)
}

/// The name of the ref that marks change `id` landed, with the commit it names.
fn landed_mark(repo: &Repo, id: &str) -> Option<(String, String)> {
    let refs = repo.git(&[
        "for-each-ref",
        "--format=%(refname) %(objectname)",
        "refs/fair/jobs/",
    ]);
    let end = format!("/changes/{id}/landed");
    refs.lines().find_map(|line| {
        let (name, commit) = line.split_once(' ')?;
        name.ends_with(&end)
            .then(|| (name.to_owned(), commit.to_owned()))
    })
}

/// Moves back what the one ref transaction of change `id`'s land moved, as a host that ended after the land wrote its files and index and before that transaction leaves them: each ref of `moves` to its commit, and the landed mark gone.
fn unland(repo: &Repo, id: &str, moves: &[(&str, &str)]) {
    for (name, to) in moves {
        repo.git(&["update-ref", name, to]);
    }
    let (mark, _) = landed_mark(repo, id).expect("the land marked its change");
    repo.git(&["update-ref", "-d", &mark]);
}

/// The tree of `commit`.
fn tree_at(repo: &Repo, commit: &str) -> String {
    repo.git(&["rev-parse", &format!("{commit}^{{tree}}")])
}

/// Asserts that a restarted host landed change `id` on `onto` once, at the
/// tree of `built`, set nothing aside and left the checkout and index clean.
fn assert_landed_once(repo: &Repo, host: &TestHost, id: &str, onto: &str, built: &str) {
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let events = host.events(calls::Events { since: None });
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(
                e.fact(),
                Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == id
            ))
            .count(),
        1,
        "{events:?}"
    );
    assert!(
        events.iter().all(|e| !matches!(
            e.fact(),
            Fact::Engine(Said::SetAside(_) | Said::Moved { .. } | Said::Conflicted(_))
        )),
        "{events:?}"
    );
    assert!(landed_ref(repo, id).is_some());
    assert_eq!(repo.git(&["rev-parse", "HEAD^"]), onto);
    assert_eq!(tree_at(repo, "HEAD"), tree_at(repo, built));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_host_that_ended_between_its_lands_read_tree_and_update_ref_lands_once() {
    let repo = Repo::new("landwindow");
    let backend = FakeBackend::new();
    let (host, slow) = start_holding(&repo, &backend, &[SlowKind::Land]);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let onto = repo.git(&["rev-parse", "HEAD"]);
    finish(&repo, &backend, &host, &worker, "first\n");
    drop(host);
    // The land wrote its files and the index, and the host ended before the branch moved.
    assert!(slow.finish(SlowKind::Land));
    drop(slow);
    let built = repo.git(&["rev-parse", "HEAD"]);
    unland(&repo, "c1", &[("refs/heads/fair/scratch", &onto)]);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), onto);
    assert_eq!(repo.git(&["write-tree"]), tree_at(&repo, &built));

    // A look, since `poke` would commit what read-tree left as if a person wrote it.
    let host = repo.start(&backend);
    host.look();
    assert_landed_once(&repo, &host, "c1", &onto, &built);
    assert_eq!(repo.read(PAGE), page("first\n"));
}

#[test]
fn a_tooled_host_that_ended_between_its_lands_read_tree_and_update_ref_lands_once() {
    const BRANCH: &str = "refs/heads/job1";
    let (repo, backend, host, worker, slow) = tooled_second_change_held("tooledlandwindow");
    let design = job_design(&repo);
    let (onto, design_onto) = (repo.git(&["rev-parse", BRANCH]), design_head(&repo));
    slow.hold(SlowKind::Land);
    finish(&repo, &backend, &host, &worker, "second\n");
    drop(host);
    // The land wrote its files, the local record and the index, and the host ended before its refs moved.
    assert!(slow.finish(SlowKind::Land));
    drop(slow);
    let (built, design_built) = (repo.git(&["rev-parse", BRANCH]), design_head(&repo));
    let carry = repo.read(".fair/carry");
    unland(&repo, "c3", &[(BRANCH, &onto), (&design, &design_onto)]);
    assert_eq!(repo.git(&["rev-parse", BRANCH]), onto);
    assert_eq!(design_head(&repo), design_onto);
    assert_eq!(repo.git(&["write-tree"]), tree_at(&repo, &built));

    let host = repo.start(&backend);
    host.look();
    assert_landed_once(&repo, &host, "c3", &onto, &built);
    assert_eq!(repo.git(&["rev-parse", &format!("{design}^")]), design_onto);
    assert_eq!(tree_at(&repo, &design), tree_at(&repo, &design_built));
    assert_eq!(repo.read(PAGE), page("second\n"));
    assert_eq!(repo.read(".fair/carry"), carry);
}

#[test]
fn a_change_whose_land_moved_the_branch_stays_landed_when_its_state_does_not_read() {
    let repo = Repo::new("unreadland");
    let backend = FakeBackend::new();
    let (host, slow) = start_holding(&repo, &backend, &[SlowKind::Land]);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    drop(host);
    assert!(slow.finish(SlowKind::Land));
    drop(slow);
    let landed = repo.git(&["rev-parse", "HEAD"]);
    // A later build reads the engine's slot in another shape.
    unreadable_state(&repo);

    // The land moved the branch, so nothing waits in the journal: the start says why it starts again, and the landed record holds.
    let host = repo.start(&backend);
    let stuck = common::event_text(&last_matching(&host, |f| {
        matches!(
            f,
            Fact::Faulted {
                op: HostOp::Restore,
                ..
            }
        )
    }));
    assert!(stuck.contains("state"), "{stuck}");
    host.look();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), landed);
}

/// Saves a line in the job's state file whose engine slot no build reads, as a later build that saved its slot in another shape leaves.
fn unreadable_state(repo: &Repo) {
    let state = RuntimeDir::of(repo.path()).path().join("state.jsonl");
    let mut text = common::text_of(&state).unwrap();
    text.push_str("{\"version\":3,\"parts\":{\"slot\":\"another shape\"}}\n");
    common::write(&state, &text);
}

#[test]
fn a_finish_a_crash_split_ends_the_job_at_the_next_start() {
    let repo = Repo::new("endsplit");
    let backend = FakeBackend::new();
    drop(landed_once(&repo, &backend));
    // A host that saved its finish and ended before the finish's effects ran.
    StateEdit::Finishing.apply(repo.path()).unwrap();
    let host = repo.start(&backend);
    host.drained();
    assert_eq!(
        host.feed(&Caller::default()).try_recv(),
        Err(TryRecvError::Disconnected)
    );
    assert!(host.run(&[], &[], None).is_err());
}

#[test]
fn a_state_file_whose_event_lines_do_not_read_is_set_aside_as_it_names_no_version() {
    let repo = Repo::new("outboxunread");
    let backend = FakeBackend::new();
    drop(landed_once(&repo, &backend));
    let runtime = RuntimeDir::of(repo.path());
    let state = runtime.path().join("state.jsonl");
    let text = common::text_of(&state).unwrap();
    common::write(&state, &format!("{{\"outbox\":\"another shape\"}}\n{text}"));
    drop(repo.start(&backend));
    assert!(Disk::exists(&runtime.path().join("state.v0.jsonl")));
}

#[test]
fn an_event_log_of_another_build_is_set_aside_with_its_state_and_the_job_starts() {
    let repo = Repo::new("eventsunread");
    let backend = FakeBackend::new();
    drop(landed_once(&repo, &backend));
    let runtime = RuntimeDir::of(repo.path());
    let log = runtime.path().join("events.jsonl");
    let text = common::text_of(&log).unwrap();
    common::write(
        &log,
        &format!("{text}{{\"n\":999,\"line\":\"another shape\"}}\n"),
    );
    drop(repo.start(&backend));
    // The fresh log opens with the host saying it set the pair aside, naming both files, under the version this build's state names.
    let now = common::text_of(&log).unwrap_or_default();
    let first = now.lines().next().unwrap_or_default();
    assert!(first.contains("set them aside"), "{now}");
    for stem in ["state.v", "events.v"] {
        let at = first
            .find(stem)
            .unwrap_or_else(|| panic!("{stem}: {first}"));
        let name: String = first[at..].chars().take_while(|c| *c != ' ').collect();
        assert!(Disk::exists(&runtime.path().join(&name)), "{name}");
    }
}

#[test]
fn state_files_of_another_version_are_set_aside_each_under_its_own_name() {
    let repo = Repo::new("statever");
    let backend = FakeBackend::new();
    drop(landed_once(&repo, &backend));
    let runtime = RuntimeDir::of(repo.path());
    let state = runtime.path().join("state.jsonl");
    for (bad, name) in [
        ("{\"version\":2}\n", "state.v2.jsonl"),
        ("{\"version\":2}\n", "state.v2.1.jsonl"),
        ("{}\n", "state.v0.jsonl"),
    ] {
        common::write(&state, bad);
        drop(repo.start(&backend));
        assert!(Disk::exists(&runtime.path().join(name)), "{name}");
    }
}

#[test]
fn a_tooled_host_that_ended_after_its_land_finds_it_under_a_later_commit() {
    let (repo, backend, host, worker, slow) = tooled_second_change_held("tooledlandkill");
    slow.hold(SlowKind::Land);
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "second\n"),
        Taken::default()
    );
    // The host ends with its land saved as begun, and the land then moves both branches with no host to hear it.
    drop(host);
    assert!(slow.finish(SlowKind::Land));
    drop(slow);
    let design = design_head(&repo);
    // A commit lands on the job branch before the next start.
    ann_commits(&repo, &[("README.md", "Ann's notes.\n")]);

    let host = repo.start(&backend);
    let landed = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Landed { .. })));
    assert!(
        matches!(
            landed.fact(),
            Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == "c3"
        ),
        "{landed:?}"
    );
    let events = host.events(calls::Events { since: None });
    assert!(
        events
            .iter()
            .all(|e| !matches!(e.fact(), Fact::Engine(Said::Moved { .. }))),
        "{events:?}"
    );
    assert!(landed_ref(&repo, "c3").is_some());
    assert_eq!(design_head(&repo), design);
}

#[test]
fn a_host_that_ended_while_its_land_left_a_cascade_leaves_it_once() {
    const GUIDE: &str = "guide.md";
    let repo = Repo::shared("tooledleave");
    repo.git(&["switch", "--quiet", "-c", "job1"]);
    // A document, since a worker carries a hand edit to one back.
    let root = "# fair\ndeliver.page guide { path = \"../guide.md\", reach = internals, polish = false, covers = { notes } }\n";
    repo.write("design/root.fair", root);
    repo.write(SETTINGS, TOOLED);
    let notes = "# fair\nsection notes\nconst note_label: text = \"Notes.\"\n";
    repo.write("design/notes.fair", notes);
    let backend = FakeBackend::new();
    let slow = SlowWork::in_order();
    let options = common::queued(backend.index(), false, slow.clone());
    let host = TestHost::new(
        common::background(repo.path(), &backend, options).unwrap(),
        repo.path(),
    );
    let notes = notes.replace("Notes.", "The notes.");
    repo.write("design/notes.fair", &notes);
    host.poke();
    let written = "# Guide\n\nThe guide.\n\n## Notes\n\nThe notes.\n";
    for (worker, _, _) in backend.launched() {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        common::write(workspace(&repo, &backend, &worker).join(GUIDE), written);
        assert_eq!(host.done(&worker, "guide").unwrap(), Taken::default());
    }
    // A hand edit of the page carries back, and its land leaves the edit's cascade; the host ends while that land runs.
    repo.write(GUIDE, &written.replace("The notes.", "Short notes."));
    host.poke();
    slow.hold(SlowKind::Land);
    let (back, _, _) = backend
        .launched()
        .into_iter()
        .find(|(id, _, _)| {
            host.status(calls::Status {})
                .crew
                .iter()
                .any(|w| w.session == *id && w.task.is_some())
        })
        .expect("a document worker");
    // Its brief says its worker may call the design tool.
    let brief = common::heard(&host.brief(&Caller::worker(&back), calls::Brief {}).unwrap());
    assert!(brief.contains("call the design tool"), "{brief}");
    common::write(
        workspace(&repo, &backend, &back).join("design/notes.fair"),
        &notes.replace("The notes.", "Short notes."),
    );
    assert_eq!(host.done(&back, "short").unwrap(), Taken::default());
    drop(host);
    assert!(slow.finish(SlowKind::Land));
    drop(slow);

    let host = repo.start(&backend);
    host.poke();
    let landed = host
        .events(calls::Events { since: None })
        .into_iter()
        .filter(|e| {
            matches!(
                e.fact(),
                Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == "c2"
            )
        })
        .count();
    assert_eq!(landed, 1);
}

/// The refs the job's journal keeps for its changes, as `refname` lines.
fn change_refs(repo: &Repo) -> Vec<String> {
    let refs = repo.git(&["for-each-ref", "--format=%(refname)", "refs/fair/jobs/"]);
    refs.lines()
        .filter(|name| name.contains("/changes/"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_saved_state_a_new_build_cannot_read_is_set_aside_and_the_job_starts_from_git_and_says_why_once()
 {
    let repo = Repo::new("unread");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert!(host.status(calls::Status {}).slot.change.is_some());
    drop(host);
    // A land the old state began, which never moved the branch, leaves its marks in the journal.
    let landed = change_refs(&repo);
    let begun = landed[0].replace("/c1/", "/c9/");
    let begun_land = begun.rsplit_once('/').unwrap().0.to_owned();
    for mark in ["land", "onto"] {
        repo.git(&["update-ref", &format!("{begun_land}/{mark}"), "HEAD"]);
    }
    // A later build reads the engine's slot in another shape.
    unreadable_state(&repo);

    let host = repo.start(&backend);
    let runtime = RuntimeDir::of(repo.path());
    assert!(Disk::exists(&runtime.path().join("state.v9.jsonl")));
    // The host says once that it set the file aside, naming the file.
    let events = host.events(calls::Events { since: None });
    let said: Vec<&Event> = (events.iter())
        .filter(|e| common::event_text(e).contains("state.v9.jsonl"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    // The begun land's marks are gone, and the landed change's stay.
    let marks = change_refs(&repo);
    assert!(marks.iter().all(|name| !name.contains("/c9/")), "{marks:?}");
    assert_eq!(marks, landed);
    // The design edit it carried is past the last carried tip, so it runs again.
    host.poke();
    assert!(host.status(calls::Status {}).slot.change.is_some());
    // The state file was written whole again, so the next start reads it.
    drop(host);
    let host = repo.start(&backend);
    assert!(host.status(calls::Status {}).slot.change.is_some());
}

/// Raises a `Stall::Unreadable` notice on `worker` without losing its worktree by temporarily hiding `.git` during `submit`.
fn stall_unreadable(
    repo: &Repo,
    backend: &FakeBackend,
    host: &TestHost,
    worker: &SessionId,
) -> Event {
    let dir = workspace(repo, backend, worker);
    let git = dir.join(".git");
    let aside = dir.join(".git-aside");
    Disk::rename(&git, &aside).unwrap();
    let refused = host.arc().submit(
        &Caller::worker(worker),
        calls::Submit {
            summary: sent("unreadable"),
            ..calls::Submit::default()
        },
    );
    Disk::rename(&aside, &git).unwrap();
    assert!(refused.is_err(), "submit with hidden .git should fail");
    host.arc().drained();
    last_matching(host, is_stuck_fact)
}

#[test]
fn a_stuck_choice_whose_task_moved_on_is_closed() {
    let repo = Repo::new("stale");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let stuck = stall_unreadable(&repo, &backend, &host, &worker);
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    // The task is accepted, so the event's choices no longer apply.
    assert!(!host.event_waits(&stuck.id().to_string()).is_open());
    assert!(matches!(
        host.decide(stuck.id(), "relaunch"),
        Err(Error::NotFound { .. })
    ));
}

#[test]
fn a_worker_whose_runtime_runs_it_where_the_host_makes_the_worktree_starts_in_it_at_its_tasks_input()
 {
    let repo = Repo::new("callerworktree");
    let backend = FakeBackend::in_caller_worktrees();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let (_, launch, workdir) = backend.launched()[0].clone();
    let dir = RuntimeDir::of(repo.path())
        .path()
        .join("clones")
        .join(launch.name().as_str());
    // The host made the worktree before the launch, on a branch of its own, and the session starts in it.
    assert!(!workdir.worktree());
    assert_eq!(workdir.start(), dir);
    assert!(repo_file(&dir, "design/notes/pub.fair").contains("notes"));
    assert_eq!(backend.branch(repo.path(), launch.name()), None);
}

#[test]
fn brief_resets_a_worktree_the_runtime_made_from_another_commit() {
    let repo = Repo::new("baseref");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let (worker, launch, _) = backend.launched()[0].clone();
    // The runtime made the worktree on its own branch from the default branch, and a file is left over in it.
    let dir = workspace(&repo, &backend, &worker);
    let branch = backend.branch(repo.path(), launch.name()).unwrap();
    worktree_add(&repo, Some(branch.as_str()), &dir, Some("main"));
    common::write(dir.join("left.txt"), "old");

    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(common::heard(&brief).matches("was reset").count(), 1);
    assert!(repo_file(&dir, "design/notes/pub.fair").contains("notes"));
    assert!(!Disk::exists(&dir.join(PAGE)));
    assert!(!Disk::exists(&dir.join("left.txt")));
    // A second brief for the same task keeps the worker's edits.
    common::write_page(&dir, "mine");
    assert!(
        !common::heard(
            &host
                .brief(&Caller::worker(&worker), calls::Brief {})
                .unwrap()
        )
        .contains("was reset")
    );
    assert_eq!(repo_file(&dir, PAGE), page("mine"));
}

#[test]
fn a_second_host_on_the_same_project_is_refused() {
    let repo = Repo::new("lock");
    let backend = FakeBackend::new();
    let _host = repo.start(&backend);
    let again = common::background(
        repo.path(),
        &backend,
        common::options(backend.index(), false),
    );
    assert!(matches!(again.map_err(Error::from), Err(Error::Refused(_))));
}

fn repo_file(dir: &Path, path: &str) -> String {
    common::text_of(dir.join(path)).unwrap()
}

/// The last event whose fact matches `pred`.
fn last_matching(host: &TestHost, pred: impl Fn(&Fact) -> bool) -> Event {
    let events = host.events(calls::Events { since: None });
    let found = events.iter().rfind(|e| pred(e.fact())).cloned();
    found.unwrap_or_else(|| panic!("no matching event in {events:#?}"))
}

/// The host's own stall events that still wait, as status lists them.
fn open_stalls(host: &TestHost) -> Vec<EventId> {
    let open = host.status(calls::Status {}).open;
    (open.into_iter())
        .filter(|id| !host.event_choices(&id.to_string()).is_empty())
        .collect()
}

/// Starts a host and cuts one change, returning its worker.
fn one_worker(repo: &Repo, backend: &FakeBackend) -> (TestHost, SessionId) {
    let host = repo.start(backend);
    worker_on(repo, backend, host)
}

/// [`one_worker`] on a host whose worker's check call waits `wait` for its run to end.
fn one_worker_waiting(repo: &Repo, backend: &FakeBackend, wait: Duration) -> (TestHost, SessionId) {
    let mut options = common::options(backend.index(), false);
    options.testing.check_wait = wait;
    let host = started_with(repo.path(), backend, options);
    host.drained();
    worker_on(repo, backend, host)
}

/// `host` once a change launched its one worker.
fn worker_on(repo: &Repo, backend: &FakeBackend, host: TestHost) -> (TestHost, SessionId) {
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    (host, worker)
}

#[test]
fn a_worker_waiting_on_an_answer_may_stop_and_is_woken_with_one_line() {
    let repo = Repo::new("ask");
    let backend = FakeBackend::new();
    let (host, first) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&first), calls::Brief {})
        .unwrap();
    assert!(
        host.turn_ends(&Caller::worker(&first), calls::TurnEnds {})
            .is_some()
    );
    assert_eq!(
        host.turn_ends(&Caller::worker(&first), calls::TurnEnds {}),
        None
    );
    host.arc().drained();
    let worker = backend.launched()[1].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    let feed = host.feed(&Caller::worker(&worker));
    host.answer(question, "Use notes.\nKeep it short.").unwrap();
    // The line travels on the worker's feed alone, and the wake only makes sure the session runs to hear it.
    let items: Vec<FeedItem> = feed.try_iter().collect();
    assert_eq!(
        items,
        [FeedItem::Worker(Told::Ruled(Ruling::Answered {
            event: question,
            text: sent("Use notes.\nKeep it short."),
        }))]
    );
    assert!(backend.woken().contains(&worker));
    // Woken again, the worker is sent back once more if it stops without done.
    assert!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
            .is_some()
    );
    let brief = common::heard(
        &host
            .brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap(),
    );
    assert!(brief.contains("Use notes.\nKeep it short."), "{brief}");
    assert!(!brief.contains("was reset"));
}

#[test]
fn an_answer_reaches_the_worker_that_asked_though_another_seat_stands_on_its_tile() {
    let repo = Repo::new("twoseats");
    let backend = FakeBackend::new();
    let (host, kept) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&kept), calls::Brief {}).unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &kept, "first\n"),
        Taken::default()
    );
    backend.set_state(&kept, SessionState::Idle);
    host.observe_workers().unwrap();
    // A run on another model opens a second seat on the tile, and the first seat keeps its session.
    host.run_with(&common::ask(r#"{"layers":["document"],"model":"opus"}"#).unwrap())
        .unwrap();
    let asker = backend.launched()[1].0.clone();
    let crew = host.status(calls::Status {}).crew;
    let tile_of =
        |id: &SessionId| (crew.iter().find(|on| on.session == *id)).and_then(|on| on.tile.clone());
    assert!(tile_of(&kept).is_some());
    assert_eq!(tile_of(&kept), tile_of(&asker));
    assert!(kept < asker, "the kept session comes first in the crew");

    host.brief(&Caller::worker(&asker), calls::Brief {})
        .unwrap();
    let question = host
        .ask(
            &Caller::worker(&asker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    let kept_feed = host.feed(&Caller::worker(&kept));
    let asker_feed = host.feed(&Caller::worker(&asker));
    let woken = backend.woken().len();
    host.answer(question, "notes").unwrap();
    assert_eq!(
        asker_feed.try_iter().collect::<Vec<FeedItem>>(),
        [FeedItem::Worker(Told::Ruled(Ruling::Answered {
            event: question,
            text: sent("notes"),
        }))]
    );
    assert_eq!(kept_feed.try_iter().collect::<Vec<FeedItem>>(), []);
    assert_eq!(backend.woken()[woken..], [asker]);
}

#[test]
fn a_worker_that_reads_its_task_in_the_turn_it_was_told_is_pushed_on_and_then_relaunched() {
    let repo = Repo::new("heardinturn");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    // Its server lists its tools while its launch's turn runs, so that turn is told its task and reads it.
    host.roles(&Caller::worker(&worker), calls::Tools {})
        .unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        Some(Told::Unreturned(Returns::Result))
    );
    // It stops again with its task in hand, and the host relaunches it.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    host.arc().drained();
    assert_eq!(backend.launched().len(), 2);
    assert_eq!(removed_workers(&backend), [worker]);
}

#[test]
fn a_persons_wait_holds_the_change_until_a_later_answer_moves_it_on() {
    let repo = Repo::new("wait");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Carry it up, or wait?"),
            },
        )
        .unwrap();
    let woken = backend.woken().len();
    host.decide(question, "wait").unwrap();
    let status = host.status(calls::Status {});
    assert_eq!(status.asked, Some(question));
    assert!(status.open.contains(&question));
    assert_eq!(backend.woken().len(), woken);
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    assert_eq!(stuck_events(&host), Vec::new());

    let feed = host.feed(&Caller::worker(&worker));
    host.answer(question, "Carry it up.").unwrap();
    let status = host.status(calls::Status {});
    assert_eq!(status.asked, None);
    assert_eq!(status.slot.stands, JobStands::Working);
    let items: Vec<FeedItem> = feed.try_iter().collect();
    assert_eq!(
        items,
        [FeedItem::Worker(Told::Ruled(Ruling::Answered {
            event: question,
            text: sent("Carry it up."),
        }))]
    );
    assert_eq!(backend.woken().len(), woken + 1);
}

#[test]
fn a_blocked_worker_relaunches_unless_waiting_on_its_own_ask() {
    let repo = Repo::new("unblocked");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    // A worker that waits on its own question is not relaunched while blocked.
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    backend.set_state(&worker, SessionState::Blocked);
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(stuck_events(&host), [] as [Event; 0]);

    // Once the answer comes, a worker still blocked is relaunched by the host.
    host.answer(question, "notes").unwrap();
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 2);
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
}

/// The workers removed so far, readers left out.
fn removed_workers(backend: &FakeBackend) -> Vec<SessionId> {
    let workers: Vec<SessionId> = backend
        .launched()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    (Fake::removed(backend).into_iter())
        .filter(|id| workers.contains(id))
        .collect()
}

/// What a woken worker that has not handed its task back hears on its feed.
fn unreturned() -> String {
    common::render_told(&Told::Unreturned(Returns::Result))
}

/// The stuck/stall/fault events raised so far.
fn stuck_events(host: &Host) -> Vec<Event> {
    host.events(calls::Events { since: None })
        .into_iter()
        .filter(|e| is_stuck_fact(e.fact()))
        .collect()
}

#[test]
fn a_worker_stopped_at_a_limit_relaunches_and_a_stalled_worker_can_be_woken_or_relaunched_on_a_model()
 {
    let repo = Repo::new("limit");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write_page(&dir, "half done\n");
    // A turn a limit ended reads as idle, and after two passes the host relaunches with kept edits.
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 1);
    host.observe_workers().unwrap();
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    let second = backend.launched()[1].0.clone();
    let brief = common::heard(
        &host
            .brief(&Caller::worker(&second), calls::Brief {})
            .unwrap(),
    );
    assert!(brief.contains("previous worker"), "{brief}");
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &second), PAGE),
        page("half done\n")
    );

    // An unreadable hand-back raises a stall a person can wake or relaunch on a model.
    let _ = stall_unreadable(&repo, &backend, &host, &second);
    let raised = stuck_events(&host);
    assert_eq!(raised.len(), 1);
    assert_eq!(
        host.event_choices(&raised[0].id().to_string()),
        ["wake", "relaunch"]
    );

    let feed = host.feed(&Caller::worker(&second));
    // A woken session keeps its model, so a wake names none on the wire.
    assert!(
        <fair_form::Json<EventChoice> as fair_form::Format>::read_bytes(
            br#"{"wake":{"model":"opus"}}"#
        )
        .is_err()
    );
    host.decide(raised[0].id(), "wake").unwrap();
    let woken = lines(&feed).pop().unwrap();
    assert!(
        woken.starts_with("Your last call of submit was refused:")
            && woken.contains("is no checkout"),
        "{woken}"
    );
    let _ = stall_unreadable(&repo, &backend, &host, &second);
    let raised = stuck_events(&host);
    assert_eq!(raised.len(), 2);

    host.decide_on(raised[1].id(), "relaunch", Some("opus"))
        .unwrap();
    assert_eq!(removed_workers(&backend), [worker.clone(), second.clone()]);
    let third = backend.launched()[2].0.clone();
    let model = backend.launched()[2].1.model().cloned();
    assert_eq!(
        model.as_ref().map(ToString::to_string).as_deref(),
        Some("opus")
    );
    let brief = common::heard(
        &host
            .brief(&Caller::worker(&third), calls::Brief {})
            .unwrap(),
    );
    assert!(brief.contains("previous worker"), "{brief}");
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &third), PAGE),
        page("half done\n")
    );
}

/// The usage limit of the login `/logins/first` that refused a turn, as its runtime reads it, which resets at `resets`.
fn login_limit(resets: std::time::SystemTime) -> fair_agent::Limit {
    fair_agent::Limit {
        login: PathBuf::from("/logins/first"),
        said: fair_base::said!("You've hit your 5-hour limit · resets 1:30pm"),
        resets,
    }
}

/// A limit that resets in an hour, and one whose reset passed.
fn held_and_reset() -> (fair_agent::Limit, fair_agent::Limit) {
    let now = std::time::SystemTime::now();
    let hour = Duration::from_secs(3600);
    (login_limit(now + hour), login_limit(now - hour))
}

/// Each event the host recorded of a turn that ended on its login's usage limit.
fn limited_events(host: &Host) -> Vec<Event> {
    (host.events(calls::Events { since: None }).into_iter())
        .filter(|event| matches!(event.fact(), Fact::Limited { .. }))
        .collect()
}

#[test]
fn a_worker_stopped_by_its_logins_usage_limit_waits_for_the_reset_and_goes_on_in_its_session() {
    let repo = Repo::new("usagelimit");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));
    let woken = backend.woken().len();
    // The turn's only reply is the login's limit, and the session sits idle with its task.
    let (held, reset) = held_and_reset();
    backend.limit(&worker, Some(held.clone()));
    backend.set_state(&worker, SessionState::Idle);
    for _ in 0..4 {
        host.observe_workers().unwrap();
    }
    let limited = limited_events(&host);
    assert_eq!(limited.len(), 1, "{limited:?}");
    assert!(
        matches!(limited[0].fact(), Fact::Limited { worker: who, limit } if *who == worker && *limit == held),
        "{limited:?}"
    );
    let words = Plainly(&limited[0]).to_string();
    assert!(
        words.contains("usage limit of login /logins/first")
            && words.contains("5-hour limit · resets 1:30pm"),
        "{words}"
    );
    assert_eq!(stuck_events(&host), [] as [Event; 0]);
    assert_eq!(
        host.status(calls::Status {}).slot.decisions,
        [] as [Decision; 0]
    );
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(removed_workers(&backend), []);
    assert_eq!(backend.woken().len(), woken);

    // Once the limit resets, the same session is woken to go on with its task, and hands it back.
    backend.limit(&worker, Some(reset));
    host.observe_workers().unwrap();
    assert_eq!(backend.woken()[woken..], *std::slice::from_ref(&worker));
    assert_eq!(lines(&feed).last(), Some(&unreturned()));
    backend.limit(&worker, None);
    backend.set_state(&worker, SessionState::Working);
    host.observe_workers().unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(limited_events(&host).len(), 1);
    assert_eq!(stuck_events(&host), [] as [Event; 0]);
}

#[test]
fn a_session_launched_while_a_worker_waits_on_its_logins_usage_limit_waits_for_the_reset() {
    let repo = Repo::new("usagelimitheld");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    // A question opens an event the job's supervisor launches for, on the same login.
    host.ask(
        &Caller::worker(&worker),
        calls::Ask {
            question: sent("Which name?"),
        },
    )
    .unwrap();
    let (held, reset) = held_and_reset();
    backend.limit(&worker, Some(held));
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers().unwrap();
    host.observe_workers().unwrap();
    assert_eq!(limited_events(&host).len(), 1);
    assert_eq!(backend.supervisors().len(), 0);
    assert_eq!(backend.launched().len(), 1);

    // A host started again during the hold keeps the launch held.
    drop(host);
    let host = repo.start(&backend);
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 0);

    // At the reset the held launch runs, and the worker, which waits on its question, is not pushed on.
    let woken = backend.woken().len();
    backend.limit(&worker, Some(reset));
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 1);
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(backend.woken().len(), woken);
}

#[test]
fn a_task_held_on_a_usage_limit_relaunches_at_once_on_a_host_whose_login_lists_none_of_its_sessions()
 {
    let repo = Repo::new("usagelimitother");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let (held, _) = held_and_reset();
    backend.limit(&worker, Some(held));
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers().unwrap();
    assert_eq!(limited_events(&host).len(), 1);
    assert_eq!(backend.launched().len(), 1);

    // A host started again on another login lists none of the first login's sessions, so the task goes on in a new seat before the reset.
    drop(host);
    backend.lose(&worker);
    let host = repo.start(&backend);
    host.observe_workers().unwrap();
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 2);
    assert_eq!(
        host.status(calls::Status {}).slot.decisions,
        [] as [Decision; 0]
    );
    let second = backend.launched()[1].0.clone();
    host.brief(&Caller::worker(&second), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &second, "first\n"),
        Taken::default()
    );
}

#[test]
fn a_clean_job_launches_no_supervisor() {
    let repo = Repo::new("cleanjob");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let feed = host.feed(&Caller::default());
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "second\n");
    host.resume();
    host.observe_workers().unwrap();
    let landed = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Landed { .. })));
    assert!(!landed.reaches(fair_base::Speaker::Supervisor));
    let settled = settled_on_feed(&host, &feed);
    assert!(
        matches!(settled.fact(), Fact::Engine(Said::Settled(_))),
        "{settled:?}"
    );
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 0);
}

#[test]
fn a_supervisor_launches_on_the_first_event_that_needs_it_and_again_once_it_is_lost() {
    let repo = Repo::new("supervisor");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::default());
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    assert_eq!(backend.supervisors().len(), 0);
    host.observe_workers().unwrap();
    let launched = backend.supervisors();
    assert_eq!(launched.len(), 1);
    let (first, launch, workdir) = &launched[0];
    assert_eq!(launch.access(), Access::EditsCheckout);
    assert!(
        launch.name().to_string().ends_with("-supervisor"),
        "{}",
        launch.name()
    );
    assert_eq!(
        fair_os::Disk::resolved(workdir.start()).unwrap().unwrap(),
        fair_os::Disk::resolved(repo.path()).unwrap().unwrap()
    );
    assert_eq!(launch.prompt(), "Follow your session start instructions.");
    // The job's record lists it as the job's supervisor, and the host holds it in no seat.
    let supervisor = home_among(
        &Caller::launched(first, launch.name()),
        repo.path(),
        &[repo.path().to_path_buf()],
    );
    assert!(supervisor.is_supervisor());
    assert!(!host.holds(&Caller::worker(first)));
    // It may decide and answer, and does no task itself.
    assert!(tool_words(launch).contains(&"decide"));
    assert!(!tool_words(launch).contains(&"submit"));

    // The person hears of the question at once, and it reaches the supervisor too.
    let told = feed_events(&feed);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].id(), question);
    assert!(
        matches!(told[0].fact(), Fact::Asked(q) if q.question.to_string() == "Which name?"),
        "{told:?}"
    );
    assert!(told[0].reaches(fair_base::Speaker::Supervisor));
    host.observe_workers().unwrap();
    host.answer(question, "notes").unwrap();

    // A supervisor lost with no event waiting is replaced by the next that needs one.
    backend.set_state(first, SessionState::Stopped);
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 1);
    host.ask(
        &Caller::worker(&worker),
        calls::Ask {
            question: sent("Which file?"),
        },
    )
    .unwrap();
    host.observe_workers().unwrap();
    let launched = backend.supervisors();
    assert_eq!(launched.len(), 2);
    assert!(!backend.observe().unwrap().iter().any(|o| o.id == *first));

    // A replacement lost before any pass saw it run waits on a person's relaunch.
    backend.lose(&launched[1].0);
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 2);
    let held: Vec<Event> = stuck_events(&host)
        .into_iter()
        .filter(|e| host.event_choices(&e.id().to_string()) == ["relaunch"])
        .collect();
    assert_eq!(held.len(), 1);
    host.decide(held[0].id(), "relaunch").unwrap();
    host.ask(
        &Caller::worker(&worker),
        calls::Ask {
            question: sent("Which line?"),
        },
    )
    .unwrap();
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 3);
}

#[test]
fn a_supervisors_turn_is_held_while_open_questions_wait_until_answered_or_person_waits() {
    let repo = Repo::new("supervisor-hold");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let q1 = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    host.observe_workers().unwrap();
    let launched = backend.supervisors();
    assert_eq!(launched.len(), 1);
    let (sup_id, launch, _) = &launched[0];
    let sup = Caller::launched(sup_id, launch.name());

    // Open question holds the supervisor's turn, never a person's turn.
    assert_eq!(
        host.turn_ends(&sup, calls::TurnEnds {}),
        Some(Told::SupervisorOpen(vec![q1]))
    );
    assert_eq!(host.turn_ends(&Caller::default(), calls::TurnEnds {}), None);

    // Once the supervisor answers the question, its turn ends cleanly.
    Service::answer(
        &*host,
        &sup,
        calls::Answer {
            id: q1,
            text: sent("Use notes."),
            reverses: None,
        },
    )
    .unwrap();
    assert_eq!(host.turn_ends(&sup, calls::TurnEnds {}), None);

    // When a person explicitly chooses `wait`, the question belongs to the person.
    let q2 = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Hold for review?"),
            },
        )
        .unwrap();
    assert_eq!(
        host.turn_ends(&sup, calls::TurnEnds {}),
        Some(Told::SupervisorOpen(vec![q2]))
    );
    host.decide(q2, "wait").unwrap();
    assert_eq!(host.turn_ends(&sup, calls::TurnEnds {}), None);

    // Repeatedly ignoring the same unresolved question caps at 5 holds and faults once to the person.
    let q3 = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Unanswered loop test?"),
            },
        )
        .unwrap();
    for _ in 0..5 {
        assert_eq!(
            host.turn_ends(&sup, calls::TurnEnds {}),
            Some(Told::SupervisorOpen(vec![q3]))
        );
    }
    assert_eq!(host.turn_ends(&sup, calls::TurnEnds {}), None);
    assert_eq!(host.turn_ends(&sup, calls::TurnEnds {}), None);
    let faults: Vec<_> = host
        .events(calls::Events { since: Some(q3) })
        .into_iter()
        .filter(|e| {
            matches!(
                e.fact(),
                Fact::Faulted {
                    op: fair_protocol::events::HostOp::Supervisor { held: false },
                    ..
                }
            )
        })
        .collect();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(!faults[0].reaches(fair_base::Speaker::Supervisor));
}

#[test]
fn a_supervisors_turn_hold_refuses_wait_matches_unbound_and_resets_when_open_set_changes() {
    let repo = Repo::new("supervisor-hold-edges");
    let backend = FakeBackend::new();
    let (host, slow) = start_holding(&repo, &backend, &[]);
    let (host, worker) = worker_on(&repo, &backend, host);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    // Hold the supervisor launch so it stays unbound (matched by launch name).
    slow.hold(SlowKind::Launch);
    let q1 = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which file?"),
            },
        )
        .unwrap();
    host.observe_workers().unwrap();
    assert_eq!(slow.waiting(), [SlowKind::Launch]);
    let job = JobHash::of(&Disk::resolved(repo.path()).unwrap().unwrap());
    let sup_name = format!("fair-{job}-supervisor").parse().unwrap();
    let unbound_id: SessionId = "sup-unbound".parse().unwrap();
    let unbound_sup = Caller::launched(&unbound_id, &sup_name);
    assert_eq!(
        host.turn_ends(&unbound_sup, calls::TurnEnds {}),
        Some(Told::SupervisorOpen(vec![q1]))
    );

    // Finish the supervisor launch and bind its runtime id.
    run_held(&host, &slow, SlowKind::Launch);
    let (sup_id, launch, _) = &backend.supervisors()[0];
    let sup = Caller::launched(sup_id, launch.name());

    // Supervisor cannot choose `wait` on an open question: refused with PersonChoice and status.asked stays None.
    let wait_refused = Service::decide(
        &*host,
        &sup,
        calls::Decide {
            decides: calls::Decides::Event {
                id: q1,
                choice: EventChoice::Wait,
            },
            why: "waiting".to_owned().try_into().unwrap(),
            reverses: None,
        },
    );
    assert_eq!(
        wait_refused,
        Err(Error::Refused(CallRefused::PersonChoice {
            event: q1,
            choice: EventChoice::Wait,
        }))
    );
    assert_eq!(host.status(calls::Status {}).asked, None);
    assert_eq!(
        host.turn_ends(&sup, calls::TurnEnds {}),
        Some(Told::SupervisorOpen(vec![q1]))
    );

    // Pausing releases the supervisor's turn; resuming holds it again.
    host.pause(calls::Pause {});
    assert_eq!(host.turn_ends(&sup, calls::TurnEnds {}), None);
    host.resume();

    // 4 consecutive holds on [q1], then a second question changes the set to [q1, q2] and resets the cap.
    for _ in 0..4 {
        assert_eq!(
            host.turn_ends(&sup, calls::TurnEnds {}),
            Some(Told::SupervisorOpen(vec![q1]))
        );
    }
    let q2 = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which section?"),
            },
        )
        .unwrap();
    for _ in 0..5 {
        assert_eq!(
            host.turn_ends(&sup, calls::TurnEnds {}),
            Some(Told::SupervisorOpen(vec![q1, q2]))
        );
    }

    // Answer both so no open question remains.
    for q in [q1, q2] {
        Service::answer(
            &*host,
            &sup,
            calls::Answer {
                id: q,
                text: sent("Answered."),
                reverses: None,
            },
        )
        .unwrap();
    }
    assert_eq!(host.turn_ends(&sup, calls::TurnEnds {}), None);
}

#[test]
fn a_supervisors_turn_holds_on_stuck_task() {
    let repo = Repo::new("supervisor-stuck-hold");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let q = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Wake supervisor"),
            },
        )
        .unwrap();
    host.observe_workers().unwrap();
    let (sup_id, launch, _) = &backend.supervisors()[0];
    let sup = Caller::launched(sup_id, launch.name());
    host.answer(q, "ok").unwrap();
    assert_eq!(host.turn_ends(&sup, calls::TurnEnds {}), None);

    // A blocked worker's relaunches fail to launch, which exhausts host relaunches and opens a Said::Stuck event that holds the supervisor.
    backend.fail_launches(fair_carry::HOST_RELAUNCHES as usize);
    backend.set_state(&worker, SessionState::Blocked);
    host.observe_workers().unwrap();
    let open_ids: Vec<EventId> = (stuck_events(&host).into_iter())
        .filter(|e| matches!(e.fact(), Fact::Engine(Said::Stuck { .. })))
        .map(|e| e.id())
        .collect();
    assert!(!open_ids.is_empty(), "expected open stuck event");
    assert_eq!(
        host.turn_ends(&sup, calls::TurnEnds {}),
        Some(Told::SupervisorOpen(open_ids))
    );
}

#[test]
fn a_restarted_host_tells_its_live_supervisor_the_events_still_open_when_its_feed_connects() {
    let repo = Repo::new("supervisor-restart");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let q = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    host.observe_workers().unwrap();
    let (sup_id, launch, _) = backend.supervisors()[0].clone();
    let sup = Caller::launched(&sup_id, launch.name());
    host.observe_workers().unwrap();

    // The supervisor spends its turn-end holds on the question and waits between turns.
    while host.turn_ends(&sup, calls::TurnEnds {}).is_some() {}
    backend.set_state(&sup_id, SessionState::Idle);
    drop(host);

    // The restarted host keeps the live supervisor, and tells it the open question as its feed connects.
    let host = repo.start(&backend);
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 1);
    let feed = host.feed(&sup);
    let told: Vec<Told> = (feed.try_iter())
        .filter_map(|item| match item {
            FeedItem::Worker(told) => Some(told),
            _ => None,
        })
        .collect();
    assert_eq!(told, [Told::SupervisorOpen(vec![q])]);
}

#[test]
#[expect(clippy::too_many_lines, reason = "one story, each call a struct")]
fn a_settled_tip_launches_no_reviewer_and_one_asked_for_reads_a_checkout_of_the_tip_with_a_small_input()
 {
    let repo = Repo::new("reviewed");
    let backend = FakeBackend::new();
    repo.write("design/notes/pub.fair", &notes("notes"));
    let node = format!("^{}", common::id_of(repo.path(), "note"));
    let older = format!(
        "{node}\treported:review-unsatisfiable\tunsatisfiable\tAn older review's text.\t\t⟦sender sent⟧"
    );
    repo.write(".fair/findings", &format!("# fair-findings 1\n{older}\n"));
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    // A later answer that names the earlier ruling reverses it.
    let first = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    host.answer(first, "notes").unwrap();
    let first_ruling = last_matching(&host, |f| matches!(f, Fact::Ruled(_))).id();
    let second = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name, again?"),
            },
        )
        .unwrap();
    host.arc()
        .answer(
            &Caller::worker(&"test".parse::<SessionId>().unwrap()),
            calls::Answer {
                id: second,
                text: sent("memo"),
                reverses: Some(first_ruling),
            },
        )
        .unwrap();
    let second_ruling = last_matching(&host, |f| matches!(f, Fact::Ruled(_))).id();
    write_outputs(&repo, &backend, &worker, "first\n");
    host.done(&worker, "finished").unwrap();
    host.drained();
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );

    // The settle and the observe pass after it launch no reviewer.
    host.observe_workers().unwrap();
    assert_eq!(backend.reviewers().len(), 0);

    // The supervisor's call launches one.
    let asked = ask_next(&host);
    let reviewers = backend.reviewers();
    assert_eq!(reviewers.len(), 1, "{asked:?}");
    let (reviewer, launch, workdir) = &reviewers[0];
    assert_eq!(tool_words(launch), ["brief", "finding", "reviewed"]);
    // Its checkout holds the tip, no worker moves it, and the job's record finds its host by its launch.
    let checkout = workdir.start().to_path_buf();
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let held = common::git_in(&checkout, &["rev-parse", "HEAD"]);
    assert_eq!(held, tip);
    let caller = Caller::launched(reviewer, launch.name());
    let found = home_among(&caller, Path::new("/"), &[repo.path().to_path_buf()]);
    assert_eq!(
        found.root().map(|at| at.as_os_str()),
        Some(repo.path().as_os_str()),
        "{found:?}"
    );
    // Its inputs arrive through brief, with no input directory on disk.
    assert!(launch.reads().is_none());
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    let brief = host
        .brief(&Caller::worker(reviewer), calls::Brief {})
        .unwrap();
    let Brief::Review(review) = &brief else {
        panic!("expected review brief, got {brief:?}");
    };
    assert_eq!(review.running, None);
    // The person's commit message and no message the host wrote.
    let messages: Vec<String> = review.messages.iter().map(ToString::to_string).collect();
    assert!(messages.iter().any(|m| m.trim() == "Edit"), "{messages:?}");
    assert!(
        !messages.iter().any(|m| m.contains("Fair-Cause")),
        "{messages:?}"
    );
    // The first range runs from the job's fork, and the stat names what changed in it.
    let fork = repo.git(&["merge-base", "HEAD", "main"]);
    assert_eq!(newest_range(&host, &backend), format!("{fork}..{tip}"));
    let changed: Vec<String> = review.changed.iter().map(|s| s.path.to_string()).collect();
    assert!(
        changed.iter().any(|p| p == "design/notes/pub.fair"),
        "{changed:?}"
    );
    assert!(
        !changed.iter().any(|p| p == "design/root.fair"),
        "{changed:?}"
    );
    // Each decision with its reversal.
    assert!(
        review.decisions.iter().any(|e| {
            e.id() == first_ruling
                && matches!(
                    e.fact(),
                    Fact::Ruled(Ruled {
                        made: Ruling::Answered { event, .. },
                        reverses: None,
                        ..
                    }) if *event == first
                )
        }),
        "{:?}",
        review.decisions
    );
    assert!(
        review.decisions.iter().any(|e| {
            e.id() == second_ruling
                && matches!(
                    e.fact(),
                    Fact::Ruled(Ruled {
                        made: Ruling::Answered { event, .. },
                        reverses: Some(rev),
                        ..
                    }) if *event == second && *rev == first_ruling
                )
        }),
        "{:?}",
        review.decisions
    );
    // The open rows in the brief include the older row.
    assert!(
        review.rows.iter().any(|r| r.id().to_string()
            == format!("{node} reported:review-unsatisfiable")
            && Plainly(r.text()).to_string() == "An older review's text."),
        "{:?}",
        review.rows
    );
    let rendered = common::heard(&brief);
    assert!(rendered.contains("An older review's text."), "{rendered}");

    // Its finding on that node and kind replaces the row's text, and the tip
    // that changes only that row settles under the same event, with no second reviewer.
    let row = Report::Open {
        targets: Vec::new(),
        at: "note".parse().unwrap(),
        kind: ReportKind::UNSATISFIABLE,
        text: non_blank("The answer memo reverses notes, but the diff names notes."),
        suggested: fair_base::SentWords::default(),
    };
    // A finding placed on a folder is refused, so a row's path names a file.
    let on_folder = Report::Open {
        targets: Vec::new(),
        at: "design/notes".parse().unwrap(),
        kind: ReportKind::MAJOR,
        text: non_blank("The notes folder reverses notes."),
        suggested: fair_base::SentWords::default(),
    };
    let refused = (host.arc())
        .finding(
            &Caller::worker(reviewer),
            calls::Finding { report: on_folder },
        )
        .unwrap_err();
    assert!(
        refused.to_string().contains("design/notes") && refused.to_string().contains("is a folder"),
        "{refused}"
    );
    for (kind, targets, expected) in [
        (
            ReportKind::CONCRETE_EDIT_NEEDED,
            vec![],
            "needs a node or file",
        ),
        (
            ReportKind::CONCRETE_EDIT_NEEDED,
            vec!["design/notes".parse().unwrap()],
            "is a folder",
        ),
        (
            ReportKind::MAJOR,
            vec!["src/lib.rs".parse().unwrap()],
            "only for concrete edit needed",
        ),
    ] {
        let report = Report::Open {
            targets,
            at: ".".parse().unwrap(),
            kind,
            text: non_blank("Edit src/lib.rs"),
            suggested: fair_base::SentWords::default(),
        };
        let refused = host
            .arc()
            .finding(&Caller::worker(reviewer), calls::Finding { report })
            .unwrap_err();
        assert!(refused.to_string().contains(expected), "{refused}");
    }
    host.arc()
        .finding(
            &Caller::worker(reviewer),
            calls::Finding {
                report: row.clone(),
            },
        )
        .unwrap();
    host.look();
    let findings = repo.read(".fair/findings");
    let (said, record) = findings.trim_end().rsplit_once('\t').unwrap();
    assert_eq!(
        said,
        format!(
            "# fair-findings 1\n{node}\treported:review-unsatisfiable\tunsatisfiable\tAn older review's text. The answer memo reverses notes, but the diff names notes.\t\t⟦sender sent⟧"
        )
    );
    // No code is tied to the node, so the row keeps what the design says of it.
    assert!(record.starts_with("design:"), "{record}");
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    assert_eq!(backend.reviewers().len(), 1);

    // Once it ends its review, it is removed with its checkout, and is not lost.
    host.arc()
        .reviewed(&Caller::worker(reviewer), reviewed_with(&[]))
        .unwrap();
    host.observe_workers().unwrap();
    assert!(!Disk::exists(&checkout));
    assert_eq!(
        repo.git(&["branch", "--list", "worktree-fair-*-review"]),
        ""
    );
    assert!(!backend.observe().unwrap().iter().any(|o| o.id == *reviewer));
    let events = host.events(calls::Events { since: None });
    assert!(
        !events.iter().any(|e| is_stuck_fact(e.fact())),
        "{events:?}"
    );
    assert_eq!(backend.reviewers().len(), 1);
}

#[test]
fn the_supervisor_launches_one_reviewer_of_a_running_change_per_state() {
    let repo = Repo::new("drift-review");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    // Each page is its own tile, so the change has three tasks, one per page.
    let shelf = "deliver.page shelf_guide { path = \"../docs/shelf.md\", reach = internals, polish = false, covers = { shelf } }\n";
    repo.write("design/root.fair", &format!("{ROOT}{DOOR_DOC}{shelf}"));
    for folder in ["notes", "door", "shelf"] {
        repo.write(&format!("design/{folder}/pub.fair"), &many(folder));
    }
    let row = "design/notes/pub.fair reported:review-disagreement";
    repo.write(
        ".fair/findings",
        "# fair-findings 1\ndesign/notes/pub.fair\treported:review-disagreement\tdisagreement\tA row.\t\t⟦sender sent⟧\n",
    );
    host.poke();
    let launched = backend.launched();
    assert_eq!(launched.len(), 3);
    // Submits a worker's one page with `text` as its prose and returns the page's path.
    let submit = |worker: &SessionId, text: &str| {
        let brief = host
            .brief(&Caller::worker(worker), calls::Brief {})
            .unwrap()
            .as_str();
        let (path, heading) = [
            ("docs/notes.md", "Notes"),
            ("docs/door.md", "Door"),
            ("docs/shelf.md", "Shelf"),
        ]
        .into_iter()
        .find(|(path, _)| brief.contains(&format!("in `{path}`")))
        .unwrap();
        let at = workspace(&repo, &backend, worker).join(path);
        fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
        common::write(at, &format!("# {heading}\n\n## {heading}\n\n{text}"));
        assert_eq!(host.done(worker, "finished").unwrap(), Taken::default());
        path
    };
    // Launches a reviewer on the supervisor's call, checks its checkout holds
    // the result in `path`, and ends it. It closes no row, since nothing it read has landed.
    let review = |path: &str, text: &str| {
        let before = backend.reviewers().len();
        host.arc()
            .review(calls::Review {
                of: ReviewOf::Reviewer(ReviewRange::Next),
            })
            .unwrap();
        let reviewers = backend.reviewers();
        assert_eq!(reviewers.len(), before + 1);
        let (reviewer, _, workdir) = &reviewers[before];
        assert!(
            common::text_of(workdir.start().join(path))
                .unwrap()
                .ends_with(text)
        );
        let brief = review_brief(&host, reviewer);
        assert_eq!(
            brief.running.as_ref().map(Spelled::spelled).as_deref(),
            Some("c1")
        );
        let close = reviewed_with(&[(row, "Fixed.")]);
        assert!(
            host.arc()
                .reviewed(&Caller::worker(reviewer), close)
                .is_err()
        );
        host.arc()
            .reviewed(&Caller::worker(reviewer), reviewed_with(&[]))
            .unwrap();
        host.observe_workers().unwrap();
    };

    let first = submit(&launched[0].0, "first result\n");
    review(first, "first result\n");

    // Nothing was accepted since, so the same state gets no second reviewer.
    let count = backend.reviewers().len();
    host.arc()
        .review(calls::Review {
            of: ReviewOf::Reviewer(ReviewRange::Next),
        })
        .unwrap();
    assert_eq!(backend.reviewers().len(), count);

    // A second accepted result is a new state.
    let second = submit(&launched[1].0, "second result\n");
    review(second, "second result\n");
}

#[test]
fn a_worker_that_lost_its_session_is_relaunched_with_kept_edits() {
    let repo = Repo::new("delisted");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write_page(&dir, "half done\n");
    backend.lose(&worker);
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 1);
    host.observe_workers().unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    let second = backend.launched()[1].0.clone();
    host.brief(&Caller::worker(&second), calls::Brief {})
        .unwrap();
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &second), PAGE),
        page("half done\n")
    );
    assert_eq!(
        finish(&repo, &backend, &host, &second, "first\n"),
        Taken::default()
    );
    assert!(matches!(
        last_matching(&host, |f| matches!(f, Fact::Engine(Said::Landed { .. }))).fact(),
        Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == "c1"
    ));

    // With its worktree gone too, the session stays unretired and sticks for a person; their relaunch takes a new seat, so a new name.
    let repo = Repo::new("treegone");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    fair_os::Disk::remove_dir(&workspace(&repo, &backend, &worker)).unwrap();
    backend.lose(&worker);
    host.observe_workers().unwrap();
    host.observe_workers().unwrap();
    assert_eq!(removed_workers(&backend), []);
    assert_eq!(backend.launched().len(), 1);
    let retry = ended_retry_offer(&host).expect("unkept edits stick the task for a person");
    host.decide_engine(retry).unwrap();
    let launched = backend.launched();
    assert_ne!(launched[1].1.name(), launched[0].1.name());
    host.brief(&Caller::worker(&(launched[1].0)), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &launched[1].0, "first\n"),
        Taken::default()
    );
}

#[test]
fn a_worker_waiting_or_idle_only_briefly_raises_no_stuck() {
    let repo = Repo::new("notstuck");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let passes = |worker: &SessionId, state, n| {
        backend.set_state(worker, state);
        for _ in 0..n {
            host.observe_workers().unwrap();
        }
    };
    // Idle between passes of work, it never reads idle twice in a row.
    for _ in 0..3 {
        passes(&worker, SessionState::Idle, 1);
        passes(&worker, SessionState::Working, 1);
    }
    assert_eq!(stuck_events(&host).len(), 0);
    assert_eq!(backend.launched().len(), 1);

    // A worker that waits on its own question waits on the user.
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    passes(&worker, SessionState::Idle, 3);
    assert_eq!(stuck_events(&host).len(), 0);
    assert_eq!(backend.launched().len(), 1);
    // The answer gives it the passes it needs to wake.
    host.answer(question, "notes").unwrap();
    passes(&worker, SessionState::Idle, 1);
    assert_eq!(stuck_events(&host).len(), 0);
    assert_eq!(backend.launched().len(), 1);
    passes(&worker, SessionState::Working, 1);

    // A worker that holds no task owes nothing, even with its session gone.
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    passes(&worker, SessionState::Idle, 3);
    backend.lose(&worker);
    host.observe_workers().unwrap();
    host.observe_workers().unwrap();
    assert_eq!(stuck_events(&host).len(), 0);
}

/// Sets the state `observe` reports for a worker and runs `n` observe passes.
fn read_as(
    host: &TestHost,
    backend: &FakeBackend,
    worker: &SessionId,
    state: SessionState,
    n: usize,
) {
    backend.set_state(worker, state);
    for _ in 0..n {
        host.observe_workers().unwrap();
    }
}

#[test]
fn one_stall_raises_one_stuck_event_and_relaunch_closes_it() {
    let repo = Repo::new("onestall");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let first_stall = stall_unreadable(&repo, &backend, &host, &worker);
    // Raising another stall while one is open keeps the single open event.
    let _ = stall_unreadable(&repo, &backend, &host, &worker);
    let raised = stuck_events(&host);
    assert_eq!(raised.len(), 1);
    assert!(host.event_waits(&first_stall.id().to_string()).is_open());
    // Back at work, the event closes, and a later stall raises a new one.
    read_as(&host, &backend, &worker, SessionState::Working, 1);
    assert!(!host.event_waits(&first_stall.id().to_string()).is_open());
    let _ = stall_unreadable(&repo, &backend, &host, &worker);
    let raised = stuck_events(&host);
    assert_eq!(raised.len(), 2);
    // An ended worker closes any open stall event and is relaunched by the host.
    read_as(&host, &backend, &worker, SessionState::Stopped, 1);
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert!(matches!(
        host.decide(raised[1].id(), "wake"),
        Err(Error::NotFound { .. })
    ));
    assert_eq!(host.status(calls::Status {}).open, Vec::<EventId>::new());

    // A worker with an open stall event that cannot be woken is relaunched, closing that stall.
    let second = backend.launched()[1].0.clone();
    host.brief(&Caller::worker(&second), calls::Brief {})
        .unwrap();
    let open = stall_unreadable(&repo, &backend, &host, &second);
    let question = host
        .ask(
            &Caller::worker(&second),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    backend.lose(&second);
    host.answer(question, "notes").unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert!(!host.event_waits(&open.id().to_string()).is_open());
    assert_eq!(backend.launched().len(), 3);
}

#[test]
fn toolbox_retires_unusable_free_sessions_without_asking_the_supervisor() {
    let free_worker = |name: &str| {
        let repo = Repo::new(name);
        let backend = FakeBackend::new();
        let (host, worker) = one_worker(&repo, &backend);
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        assert_eq!(
            finish(&repo, &backend, &host, &worker, "first\n"),
            Taken::default()
        );
        (repo, backend, host, worker)
    };

    for (name, state) in [
        ("blockfree", SessionState::Blocked),
        ("stopfree", SessionState::Stopped),
        ("failfree", SessionState::Failed),
    ] {
        let (_repo, backend, host, worker) = free_worker(name);
        read_as(&host, &backend, &worker, state, 1);
        assert_eq!(removed_workers(&backend), [worker]);
        assert_eq!(stuck_events(&host), [] as [Event; 0]);
    }

    // A later task uses a fresh session and can still raise its own stall.
    let (repo, backend, host, previous) = free_worker("taskless");
    read_as(&host, &backend, &previous, SessionState::Blocked, 1);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    let worker = backend.launched().last().unwrap().0.clone();
    assert_ne!(worker, previous);
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let _ = stall_unreadable(&repo, &backend, &host, &worker);
    let raised = stuck_events(&host);
    assert_eq!(raised.len(), 1);
    assert_eq!(
        host.event_choices(&raised[0].id().to_string()),
        ["wake", "relaunch"]
    );
}

#[test]
fn new_work_for_a_worker_whose_feed_is_away_waits_for_the_feed_and_relaunches_if_unfed() {
    // Part 1: an unfed worker waits one idle pass, relaunches through the host bound, and sticks with Stall::Unfed (not Stall::Idle).
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("undelivered");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    // It ends its turn once its result is taken, so new work goes to its feed.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();

    let mut current = worker;
    for attempt in 0..=limit {
        if attempt > 0 {
            // Listing tools queues Told::NewTask onto the absent feed without delivering it.
            host.roles(&Caller::worker(&current), calls::Tools {})
                .unwrap();
        }
        backend.set_state(&current, SessionState::Idle);
        // One idle pass leaves the worker in place so its feed can still collect the queued task.
        host.observe_workers().unwrap();
        assert_eq!(backend.launched().len(), attempt + 1);
        // A second consecutive idle pass while still unfed relaunches or sticks on the final attempt.
        host.observe_workers().unwrap();
        if attempt < limit {
            assert_eq!(
                backend.launched().len(),
                attempt + 2,
                "attempt {attempt} status: {:?}",
                host.status(calls::Status {})
            );
            assert_eq!(open_stalls(&host), Vec::<EventId>::new());
            current = backend.launched()[attempt + 1].0.clone();
        }
    }
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    let text = Plainly(&decisions[0]).to_string();
    assert!(
        text.contains("idle and did not take new work from its feed"),
        "expected Stall::Unfed reason, got: {text}"
    );

    // Part 2: taking the queued task off the feed switches an idle worker's reason to Stall::Idle.
    let repo = Repo::new("deliveredidle");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 1);
    let feed = host.feed(&Caller::worker(&worker));
    assert_eq!(lines(&feed), [common::render_told(&Told::NewTask)]);
    drop(feed);

    let mut current = worker;
    for attempt in 0..=limit {
        if attempt > 0 {
            host.roles(&Caller::worker(&current), calls::Tools {})
                .unwrap();
            let feed = host.feed(&Caller::worker(&current));
            assert_eq!(lines(&feed), [common::render_told(&Told::NewTask)]);
            drop(feed);
            backend.set_state(&current, SessionState::Idle);
            host.observe_workers().unwrap();
        }
        host.observe_workers().unwrap();
        if attempt < limit {
            current = backend.launched()[attempt + 1].0.clone();
        }
    }
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    let text = Plainly(&decisions[0]).to_string();
    assert!(
        text.contains("idle while holding a task"),
        "expected Stall::Idle reason once feed took NewTask, got: {text}"
    );
}

#[test]
fn a_blocked_or_stopped_workers_task_is_relaunched_and_never_dropped() {
    let repo = Repo::new("stuck");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write_page(&dir, "half done\n");
    backend.set_state(&worker, SessionState::Blocked);
    host.observe_workers().unwrap();
    // Relaunch 1 of HOST_RELAUNCHES: host relaunches the blocked worker automatically with kept edits.
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    let second = backend.launched()[1].0.clone();
    assert!(!host.holds(&Caller::worker(&worker)));
    let brief = common::heard(
        &host
            .brief(&Caller::worker(&second), calls::Brief {})
            .unwrap(),
    );
    assert!(brief.contains("previous worker"), "{brief}");
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &second), PAGE),
        page("half done\n")
    );

    // Relaunch 2 of HOST_RELAUNCHES: host relaunches the stopped worker automatically with kept edits.
    let second_dir = workspace(&repo, &backend, &second);
    common::write_page(&second_dir, "more done\n");
    backend.set_state(&second, SessionState::Stopped);
    host.observe_workers().unwrap();
    assert_eq!(removed_workers(&backend), [worker.clone(), second.clone()]);
    assert!(!Disk::exists(&second_dir));
    let third = backend.launched()[2].0.clone();
    host.brief(&Caller::worker(&third), calls::Brief {})
        .unwrap();
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &third), PAGE),
        page("more done\n")
    );

    // Past HOST_RELAUNCHES: stopping sticks the task with Decision::Stuck for a person.
    let third_dir = workspace(&repo, &backend, &third);
    common::write_page(&third_dir, "even more\n");
    backend.set_state(&third, SessionState::Stopped);
    host.observe_workers().unwrap();
    let open = host.status(calls::Status {}).open;
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(
        host.event_waits(&open[0].to_string()),
        EventWaits::Decision(decisions[0].clone())
    );
    assert_eq!(backend.launched().len(), 3, "no relaunch until decided");
    assert_eq!(
        removed_workers(&backend),
        [worker.clone(), second.clone(), third.clone()]
    );
    assert!(!Disk::exists(&third_dir));
    let retry = ended_retry_offer(&host).expect("engine Decision::Stuck raised after host bound");
    assert!(host.status(calls::Status {}).slot.change.is_some());
    host.decide_engine(retry).unwrap();
    let fourth = backend.launched()[3].0.clone();
    host.brief(&Caller::worker(&fourth), calls::Brief {})
        .unwrap();
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &fourth), PAGE),
        page("even more\n")
    );
    assert_eq!(
        finish(&repo, &backend, &host, &fourth, "first\n"),
        Taken::default()
    );
    let events = host.events(calls::Events { since: None });
    let landed = (events.iter().rev())
        .find_map(|e| e.fact().landed_change())
        .expect("a landed change");
    assert_eq!(landed.0.spelled(), "c1");
    assert!(
        (repo.read(".fair/carry").lines())
            .any(|line| line.starts_with("part\t") && line.contains("/document\t"))
    );
}

#[test]
fn an_ended_worker_whose_edits_cannot_be_kept_stays_for_its_relaunch() {
    // Allowed (host relaunch) path: unkept edits leave the worktree unretired and stick the task with the reason.
    let repo = Repo::new("unkept");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    // With its worktree gone, nothing of the worker's edits can be read.
    fair_os::Disk::remove_dir(&workspace(&repo, &backend, &worker)).unwrap();
    backend.set_state(&worker, SessionState::Stopped);
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(removed_workers(&backend), []);
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert!(ended_retry_offer(&host).is_some(), "{decisions:?}");
    assert!(
        Plainly(&decisions[0])
            .to_string()
            .contains("worktree edits could not be read"),
        "{}",
        Plainly(&decisions[0])
    );
    // A later pass still lists its session, and with its record gone it raises nothing more.
    host.observe_workers().unwrap();
    assert_eq!(host.status(calls::Status {}).slot.decisions.len(), 1);

    // Blocked (close_holder allowed) path: unkept edits stop the session, keep the worktree, and stick the task.
    let repo = Repo::new("unkeptblocked");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write_page(&dir, "unsaved\n");
    fair_os::Disk::remove_file(&dir.join(".git")).unwrap();
    backend.set_state(&worker, SessionState::Blocked);
    host.observe_workers().unwrap();
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(removed_workers(&backend), []);
    assert_eq!(
        backend
            .observe()
            .unwrap()
            .into_iter()
            .find(|seen| seen.id == worker)
            .map(|seen| seen.state),
        Some(SessionState::Stopped)
    );
    assert!(Disk::exists(&dir));
    assert_eq!(repo_file(&dir, PAGE), page("unsaved\n"));
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert!(ended_retry_offer(&host).is_some(), "{decisions:?}");
    assert!(
        Plainly(&decisions[0])
            .to_string()
            .contains("worktree edits could not be read"),
        "{}",
        Plainly(&decisions[0])
    );

    // Exhausted path: prior relaunched workers were retired, and the unkept one stays unretired.
    let repo = Repo::new("unkeptexhausted");
    let backend = FakeBackend::new();
    let (host, mut worker) = one_worker(&repo, &backend);
    let mut prior = Vec::new();
    for attempt in 0..fair_carry::HOST_RELAUNCHES as usize {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        prior.push(worker.clone());
        backend.set_state(&worker, SessionState::Stopped);
        host.observe_workers().unwrap();
        worker = backend.launched()[attempt + 1].0.clone();
    }
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    fair_os::Disk::remove_dir(&workspace(&repo, &backend, &worker)).unwrap();
    backend.set_state(&worker, SessionState::Stopped);
    host.observe_workers().unwrap();
    assert!(
        ended_retry_offer(&host).is_some(),
        "{:?}",
        host.status(calls::Status {}).slot.decisions
    );
    assert_eq!(removed_workers(&backend), prior);
    host.observe_workers().unwrap();
    assert_eq!(host.status(calls::Status {}).slot.decisions.len(), 1);
}

#[test]
fn a_worker_that_stops_twice_without_done_raises_stuck_and_can_be_woken() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("stall");
    let backend = FakeBackend::new();
    let (host, mut worker) = one_worker(&repo, &backend);
    for attempt in 0..=limit {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        assert!(
            host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
                .is_some()
        );
        assert_eq!(
            host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
            None
        );
        host.arc().drained();
        if attempt < limit {
            assert_eq!(open_stalls(&host), Vec::<EventId>::new());
            assert_eq!(backend.launched().len(), attempt + 2);
            worker = backend.launched()[attempt + 1].0.clone();
        }
    }
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    let text = Plainly(&decisions[0]).to_string();
    assert!(
        text.contains("ended two turns without handing its task back"),
        "expected Stall::Undone reason, got: {text}"
    );
}

#[test]
fn a_launch_that_failed_is_no_session_that_ended_without_a_submit() {
    let repo = Repo::new("failedlaunch");
    let backend = FakeBackend::new();
    let (host, first) = one_worker(&repo, &backend);
    let stops = |worker: &SessionId| {
        host.brief(&Caller::worker(worker), calls::Brief {})
            .unwrap();
        let _ = host.turn_ends(&Caller::worker(worker), calls::TurnEnds {});
        let _ = host.turn_ends(&Caller::worker(worker), calls::TurnEnds {});
        host.arc().drained();
        host.read();
    };

    // The first session stops twice, and its relaunch fails to launch, so the host relaunches once more.
    backend.fail_launches(1);
    stops(&first);
    assert_eq!(backend.failed_launches(), 1);
    let second = backend.launched().last().unwrap().0.clone();
    assert_ne!(second, first);

    // Two sessions ran, so the host's bound sticks the task as a session that ended, which the supervisor may retry.
    stops(&second);
    let (decision, event) = (host.status(calls::Status {}).slot.decisions.into_iter())
        .find(|decision| matches!(decision, Decision::Stuck { .. }))
        .zip(
            (host.events(calls::Events { since: None }).into_iter())
                .rfind(|event| matches!(event.fact(), Fact::Engine(Said::Stuck { .. }))),
        )
        .expect("the task sticks");
    let text = Plainly(&decision).to_string();
    assert!(text.contains("session ended"), "{text}");
    assert!(!text.contains("without a submit"), "{text}");
    assert!(event.reaches(fair_base::Speaker::Supervisor), "{event:?}");
}

/// The longest a working session of a fake that measures progress may show none.
const BOUND: Duration = Duration::from_mins(15);
/// Well within the bound.
const MINUTE: Duration = Duration::from_mins(1);
/// Well past the bound.
const HOUR: Duration = Duration::from_hours(1);

#[test]
fn a_worker_working_with_no_progress_past_the_bound_is_relaunched_by_the_host() {
    let repo = Repo::new("hung");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let start = Instant::now();
    backend.progress(&worker);
    host.observe_workers_at(start).unwrap();
    host.observe_workers_at(start + MINUTE).unwrap();
    assert_eq!(stuck_events(&host), [] as [Event; 0]);

    host.observe_workers_at(start + HOUR).unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_worker_read_by_turns_as_idle_and_working_with_no_progress_is_relaunched() {
    let repo = Repo::new("flipping");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    backend.progress(&worker);
    let start = Instant::now();
    // Its runtime lists it working now and then while it waits on its feed, and its usage never moves.
    for (pass, state) in [
        SessionState::Idle,
        SessionState::Working,
        SessionState::Idle,
        SessionState::Working,
    ]
    .into_iter()
    .enumerate()
    {
        backend.set_state(&worker, state);
        host.observe_workers_at(start + MINUTE * u32::try_from(pass).unwrap())
            .unwrap();
    }
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_worker_that_moves_between_idle_readings_is_left_alone() {
    let repo = Repo::new("moving");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let start = Instant::now();
    for round in 0..4 {
        backend.set_state(&worker, SessionState::Idle);
        host.observe_workers_at(start + MINUTE * (2 * round))
            .unwrap();
        backend.progress(&worker);
        backend.set_state(&worker, SessionState::Working);
        host.observe_workers_at(start + MINUTE * (2 * round + 1))
            .unwrap();
    }
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(stuck_events(&host), [] as [Event; 0]);
}

#[test]
fn a_worker_whose_progress_moves_is_not_raised_however_long_its_turn_runs() {
    let repo = Repo::new("progressing");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let start = Instant::now();
    for hours in 0..4 {
        backend.progress(&worker);
        host.observe_workers_at(start + hours * HOUR).unwrap();
    }
    host.observe_workers_at(start + 3 * HOUR + MINUTE).unwrap();
    assert_eq!(stuck_events(&host), [] as [Event; 0]);
}

#[test]
fn an_unreadable_stall_closes_when_host_relaunches_a_hung_worker() {
    let repo = Repo::new("undonehung");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    backend.progress(&worker);
    let stalled = stall_unreadable(&repo, &backend, &host, &worker);
    assert!(
        matches!(
            stalled.fact(),
            Fact::Stalled {
                stall: Stall::Unreadable,
                ..
            }
        ),
        "{stalled:?}"
    );
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    assert_eq!(open_stalls(&host), [stalled.id()]);
    // Once silent past the bound, the host relaunches the worker and closes the stall notice it answered.
    host.observe_workers_at(start + HOUR).unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert!(!host.event_waits(&stalled.id().to_string()).is_open());
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_worker_its_runtime_cannot_measure_is_never_raised_as_hung_and_working_closes_its_stall() {
    let repo = Repo::new("unmeasured");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    host.observe_workers_at(start + HOUR).unwrap();
    assert_eq!(stuck_events(&host), [] as [Event; 0]);

    let stalled = stall_unreadable(&repo, &backend, &host, &worker);
    host.observe_workers_at(start + 2 * HOUR).unwrap();
    assert!(!host.event_waits(&stalled.id().to_string()).is_open());
    assert_eq!(stuck_events(&host).len(), 1);
}

#[test]
fn a_worker_given_its_next_task_after_a_long_idle_gets_the_whole_bound_again() {
    let repo = Repo::new("idlegiven");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    backend.progress(&worker);
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers_at(start + HOUR).unwrap();

    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert_eq!(backend.launched().len(), 1);
    backend.set_state(&worker, SessionState::Working);
    host.observe_workers_at(start + HOUR + MINUTE).unwrap();
    assert_eq!(stuck_events(&host), [] as [Event; 0]);
}

#[test]
fn a_worker_working_with_no_usage_reading_on_a_runtime_that_measures_is_relaunched_as_hung() {
    let repo = Repo::new("noreading");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    host.observe_workers_at(start + MINUTE).unwrap();
    assert_eq!(backend.launched().len(), 1);
    host.observe_workers_at(start + HOUR).unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_worker_blocked_past_the_bound_then_answered_and_working_is_not_raised_on_its_next_pass() {
    let repo = Repo::new("blockedlong");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    backend.progress(&worker);
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    backend.set_state(&worker, SessionState::Blocked);
    host.observe_workers_at(start + MINUTE).unwrap();
    host.observe_workers_at(start + HOUR).unwrap();

    host.answer(question, "notes").unwrap();
    backend.set_state(&worker, SessionState::Working);
    host.observe_workers_at(start + HOUR + MINUTE).unwrap();
    assert_eq!(stuck_events(&host), [] as [Event; 0]);
}

/// One observe pass of the host as of `now`, which leaves a reader its reading, where the test host's pass would hand it one.
fn host_observes(host: &TestHost, now: Instant) {
    host.arc().observe_workers_at(now).unwrap();
}

/// A host on `backend`, which measures progress, whose reader of an edit read its brief and showed no progress from `start` past the bound, triggering a host relaunch.
fn hung_reader(repo: &Repo, backend: &FakeBackend, start: Instant) -> (TestHost, SessionId) {
    backend.measure_progress(BOUND);
    let host = repo.start(backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(repo, "Name the notes");
    host.arc().poke();
    let (reader, _) = reader_brief(&host);
    host_observes(&host, start);
    host_observes(&host, start + MINUTE);
    assert_eq!(backend.readers().len(), 1);
    host_observes(&host, start + HOUR);
    (host, reader)
}

#[test]
fn a_reader_reading_with_no_progress_past_the_bound_is_relaunched_and_reads_the_edit_into_a_plan() {
    let repo = Repo::new("hungreader");
    let backend = FakeBackend::new();
    let start = Instant::now();
    let (host, reader) = hung_reader(&repo, &backend, start);
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert!(Fake::removed(&backend).contains(&reader));
    assert_eq!(backend.readers().len(), 2);

    // The replacement reader returns its reading and the plan launches its worker.
    host.read();
    assert_eq!(backend.launched().len(), 1);
}

#[test]
fn a_reader_past_relaunch_bound_drops_the_reading_without_pausing() {
    let repo = Repo::new("hungreaderdrop");
    let backend = FakeBackend::new();
    let start = Instant::now();
    let (host, _) = hung_reader(&repo, &backend, start);
    let mut now = start + HOUR + MINUTE;
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    for attempt in 1..=limit {
        let reader = backend.readers()[attempt].0.clone();
        host.brief(&Caller::worker(&reader), calls::Brief {})
            .unwrap();
        host_observes(&host, now);
        now += HOUR;
        host_observes(&host, now);
        now += MINUTE;
    }
    assert_eq!(backend.readers().len(), limit + 1);
    assert!(!host.status(calls::Status {}).slot.paused);
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    let events = host.events(calls::Events { since: None });
    assert!(
        events
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::ReadingDropped))),
        "expected ReadingDropped after reader relaunch bound: {events:?}"
    );
    assert!(
        events.iter().any(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Failed { read, error })
                if *read == fair_base::ReadKind::READER
                    && Plainly(error).to_string().contains("working with no progress")
        )),
        "expected reader failure reason after reader relaunch bound: {events:?}"
    );
}

#[test]
fn a_reader_that_cannot_be_woken_relaunches_up_to_bound_then_drops_reading() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("unwokenreader");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    host.arc().poke();
    host.arc().drained();
    for attempt in 0..=limit {
        let reader = backend.readers()[attempt].0.clone();
        host.brief(&Caller::worker(&reader), calls::Brief {})
            .unwrap();
        // Lose the reader before returning a refused reading so Tell::Refused triggers unwoken(.., false).
        backend.lose(&reader);
        host.arc()
            .reading(
                &Caller::worker(&reader),
                calls::Reading {
                    given: fair_project::Given {
                        kinds: std::collections::BTreeMap::new(),
                        origins: std::collections::BTreeMap::new(),
                        intent: sent("empty kinds"),
                        polish: fair_base::SentWords::default(),
                        parts: Vec::new(),
                    },
                },
            )
            .unwrap();
        host.arc().drained();
        if attempt < limit {
            assert_eq!(backend.readers().len(), attempt + 2);
            assert_eq!(open_stalls(&host), Vec::<EventId>::new());
        }
    }
    assert_eq!(backend.readers().len(), limit + 1);
    assert!(!host.status(calls::Status {}).slot.paused);
    let events = host.events(calls::Events { since: None });
    assert!(
        events
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::ReadingDropped))),
        "expected ReadingDropped: {events:?}"
    );
    assert!(
        events.iter().any(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Failed { read, error })
                if *read == fair_base::ReadKind::READER
                    && Plainly(error).to_string().contains("session could not be woken")
        )),
        "expected Stall::Unwoken reader reason: {events:?}"
    );
}

#[test]
fn a_job_left_owing_work_with_nothing_running_raises_a_fault() {
    let repo = Repo::new("idleowing");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let raw = host.arc();
    let idle = |host: &Host| {
        (host.events(calls::Events { since: None }).iter())
            .filter(|event| {
                matches!(
                    event.fact(),
                    Fact::Faulted {
                        op: HostOp::Carry,
                        ..
                    }
                )
            })
            .map(common::event_text)
            .collect::<Vec<_>>()
    };
    // A paused job holds its commits for a resume, which is no fault.
    raw.pause(calls::Pause {});
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    raw.poke();
    raw.drained();
    raw.observe_workers().unwrap();
    raw.drained();
    assert_eq!(idle(&raw), Vec::<String>::new());
    raw.resume(calls::Resume {});
    raw.drained();
    // Each reader idles on its reading until the host drops it.
    while let Some(reader) = raw.status(calls::Status {}).reading {
        backend.set_state(&reader, SessionState::Idle);
        raw.observe_workers().unwrap();
        raw.drained();
    }
    assert_eq!(idle(&raw), Vec::<String>::new());
    raw.observe_workers().unwrap();
    raw.drained();
    let raised = idle(&raw);
    assert_eq!(raised.len(), 1, "{raised:?}");
    assert!(raised[0].contains("queued"), "{raised:?}");
    raw.observe_workers().unwrap();
    raw.drained();
    assert_eq!(idle(&raw), raised);
    // Resumed, the job reads the commits again, and its reader holds a reading.
    raw.resume(calls::Resume {});
    raw.drained();
    assert!(raw.status(calls::Status {}).reading.is_some());
    raw.observe_workers().unwrap();
    raw.drained();
    assert_eq!(idle(&raw), raised);
}

/// Runs `program` with `args`, failing the test unless it succeeds.
fn runs(program: &str, args: &[&str]) {
    let mut command = Command::new(program);
    command.args(args);
    assert!(common::ran(command).succeeded(), "{program} {args:?}");
}

/// A named pipe in the scratch folder, `name` unique among the tests: its reader waits until the test writes it.
fn fifo(name: &str) -> String {
    let path = scratch_dir().join(format!("fifo-{}-{name}", std::process::id()));
    let _ = fair_os::Disk::remove_file(&path);
    let path = path.display().to_string();
    runs("mkfifo", &[&path]);
    path
}

#[test]
fn a_supervisor_waiting_on_its_own_check_past_the_bound_is_not_replaced() {
    let repo = Repo::new("supervisorcheck");
    // The check says it runs on one pipe, then waits on another until the test releases it.
    let (started, release) = (fifo("started"), fifo("release"));
    repo.write(
        "design/root.fair",
        &format!(
            "{ROOT}deliver.check held {{ program = \"sh\", args = [\"-c\", \"echo > {started} && cat {release}\"] }}\n"
        ),
    );
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.ask(
        &Caller::worker(&worker),
        calls::Ask {
            question: sent("Which name?"),
        },
    )
    .unwrap();
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    let (supervisor, launch, _) = backend.supervisors()[0].clone();
    let checking = {
        let (host, caller) = (host.arc(), Caller::launched(&supervisor, launch.name()));
        std::thread::spawn(move || host.check(&caller, check_call("held")))
    };
    runs("cat", &[&started]);
    host.observe_workers_at(start + MINUTE).unwrap();
    // Past the session's bound, and within the 21 minutes a step of a check may take: past those the call may end as one on a check that stands still.
    host.observe_workers_at(start + 19 * MINUTE).unwrap();
    assert_eq!(backend.supervisors().len(), 1);

    runs("sh", &["-c", &format!(": > {release}")]);
    checking.join().unwrap().unwrap();
    host.observe_workers_at(start + 2 * HOUR).unwrap();
    assert_eq!(backend.supervisors().len(), 1);
}

#[test]
fn a_supervisor_working_with_no_progress_past_the_bound_is_replaced_by_a_new_one_on_the_event_it_left_open()
 {
    let repo = Repo::new("hungsupervisor");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    let first = backend.supervisors()[0].0.clone();
    host.observe_workers_at(start + MINUTE).unwrap();
    assert_eq!(backend.supervisors().len(), 1);

    host.observe_workers_at(start + HOUR).unwrap();
    assert!(Fake::removed(&backend).contains(&first));
    assert_eq!(backend.supervisors().len(), 2);
    assert!(host.event_waits(&question.to_string()).is_open());
}

#[test]
fn a_reviewer_working_with_no_progress_past_the_bound_ends_its_review_unfinished_so_the_next_call_reads_its_range_again()
 {
    let repo = Repo::new("hungreviewer");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let host = repo.start(&backend);
    settle_on(&repo, &backend, &host, "First.");
    let reviewer = launch_next(&host);
    let range = newest_range(&host, &backend);
    let start = Instant::now();
    host.observe_workers_at(start).unwrap();
    host.observe_workers_at(start + MINUTE).unwrap();
    let running = host.status(calls::Status {}).reviewer.map(|r| r.id);
    assert_eq!(running.as_ref(), Some(&reviewer));

    host.observe_workers_at(start + HOUR).unwrap();
    assert_eq!(host.status(calls::Status {}).reviewer.map(|r| r.id), None);
    assert!(Fake::removed(&backend).contains(&reviewer));
    assert_ne!(launch_next(&host), reviewer);
    assert_eq!(newest_range(&host, &backend), range);
}

/// The fullest a session's context may be, in tokens, for a fake that bounds it to take a new task.
const FULLEST: u64 = 1_000;

/// A host whose fake bounds a session's context at [`FULLEST`], with one worker that read its brief and whose context the last observe pass read as `context`.
fn one_filled_worker(repo: &Repo, backend: &FakeBackend, context: u64) -> (TestHost, SessionId) {
    backend.bound_context(FULLEST);
    let (host, worker) = one_worker(repo, backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    backend.fill(&worker, context);
    host.observe_workers().unwrap();
    (host, worker)
}

/// Finishes `worker`'s task, and has a second change give its seat the next.
fn second_task(repo: &Repo, backend: &FakeBackend, host: &TestHost, worker: &SessionId) {
    assert_eq!(
        finish(repo, backend, host, worker, "first\n"),
        Taken::default()
    );
    backend.set_state(worker, SessionState::Idle);
    host.observe_workers().unwrap();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
}

#[test]
fn toolbox_retires_a_full_session_only_after_its_task_is_done() {
    let repo = Repo::new("fullfree");
    let backend = FakeBackend::new();
    let (host, worker) = one_filled_worker(&repo, &backend, FULLEST + 1);
    read_as(&host, &backend, &worker, SessionState::Idle, 1);
    assert_eq!(removed_workers(&backend), Vec::<SessionId>::new());
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    read_as(&host, &backend, &worker, SessionState::Idle, 1);
    assert_eq!(removed_workers(&backend), [worker]);
    assert_eq!(stuck_events(&host), [] as [Event; 0]);
}

#[test]
fn a_seat_whose_session_context_is_past_the_bound_takes_its_next_task_on_a_new_session() {
    let repo = Repo::new("fullcontext");
    let backend = FakeBackend::new();
    let (host, worker) = one_filled_worker(&repo, &backend, FULLEST + 1);
    let woken = backend.woken().len();
    second_task(&repo, &backend, &host, &worker);
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert_eq!(backend.woken().len(), woken);
    let launched = backend.launched();
    assert_eq!(launched.len(), 2);
    assert!(host.holds(&Caller::worker(&launched[1].0)));
}

#[test]
fn a_seat_whose_session_context_is_within_the_bound_wakes_it_for_its_next_task() {
    let repo = Repo::new("roomycontext");
    let backend = FakeBackend::new();
    let (host, worker) = one_filled_worker(&repo, &backend, FULLEST);
    second_task(&repo, &backend, &host, &worker);
    assert_eq!(removed_workers(&backend), Vec::<SessionId>::new());
    assert_eq!(backend.woken().last(), Some(&worker));
    assert_eq!(backend.launched().len(), 1);
}

#[test]
fn a_seat_whose_session_context_is_past_the_bound_keeps_it_when_it_opens_again_for_the_task_it_holds()
 {
    let repo = Repo::new("fullreopen");
    let backend = FakeBackend::new();
    let (host, worker) = one_filled_worker(&repo, &backend, FULLEST + 1);
    host.pause(calls::Pause {});
    host.resume();
    assert_eq!(removed_workers(&backend), Vec::<SessionId>::new());
    assert_eq!(backend.woken().last(), Some(&worker));
    assert_eq!(backend.launched().len(), 1);
}

/// A worker's server can list its tools before the launch gives back the session's id: the host holds the session by the id it gives, and the launch's end keeps it.
#[test]
fn a_worker_that_lists_its_tools_while_its_launch_runs_is_held() {
    let repo = Repo::new("launching");
    let backend = FakeBackend::new();
    let (host, slow) = start_holding(&repo, &backend, &[SlowKind::Launch]);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    assert_eq!(slow.waiting(), [SlowKind::Launch]);
    let job = JobHash::of(&Disk::resolved(repo.path()).unwrap().unwrap());
    // The edit's reader launches first, with the id the fake gives its first launch.
    let name = format!("fair-{job}-reader1").parse().unwrap();
    let id: SessionId = "fake-1".parse().unwrap();
    let caller = Caller::launched(&id, &name);
    assert!(!host.holds(&caller));
    assert_eq!(
        host.roles(&caller, calls::Tools {}).unwrap(),
        [Role::Works(Returns::Read)]
    );
    assert!(host.holds(&caller));
    run_held(&host, &slow, SlowKind::Launch);
    let launched = backend.readers();
    assert_eq!((&launched[0].0, launched[0].1.name()), (&id, &name));
    assert!(host.holds(&caller));
    host.brief(&caller, calls::Brief {}).unwrap();
}

/// A launched worker gets its task's line once its server lists its tools, and only then is sent back; repeated unbriefed stops route through host relaunch before sticking with `Stall::Unbriefed`.
#[test]
fn a_launched_worker_gets_its_task_once_seated_and_only_then_is_sent_back() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("unbriefed");
    let backend = FakeBackend::new();
    let (host, mut worker) = one_worker(&repo, &backend);
    let feed = host.feed(&Caller::worker(&worker));
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    assert_eq!(lines(&feed), Vec::<String>::new());
    assert_eq!(stuck_events(&host), [] as [Event; 0]);

    host.roles(&Caller::worker(&worker), calls::Tools {})
        .unwrap();
    assert_eq!(lines(&feed), [common::render_told(&Told::NewTask)]);
    // A later list, as after a brief, feeds nothing more.
    host.roles(&Caller::worker(&worker), calls::Tools {})
        .unwrap();
    assert_eq!(lines(&feed), Vec::<String>::new());
    for attempt in 0..=limit {
        if attempt > 0 {
            assert_eq!(
                host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
                None
            );
            host.roles(&Caller::worker(&worker), calls::Tools {})
                .unwrap();
        }
        assert_eq!(
            host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
            Some(Told::Unreturned(Returns::Result))
        );
        assert_eq!(
            host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
            None
        );
        host.arc().drained();
        if attempt < limit {
            assert_eq!(open_stalls(&host), Vec::<EventId>::new());
            assert_eq!(backend.launched().len(), attempt + 2);
            worker = backend.launched()[attempt + 1].0.clone();
        }
    }
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    let text = Plainly(&decisions[0]).to_string();
    assert!(
        text.contains("ended two turns without reading its brief"),
        "expected Stall::Unbriefed reason, got: {text}"
    );
}

/// A result diffed from the last task's tree against this task's input could reverse landed work.
#[test]
fn a_done_repeated_after_the_next_task_is_given_refuses_and_the_task_stays_working() {
    let repo = Repo::new("repeatdone");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    // A commit during the task gives the worker its next task once this result lands.
    repo.write("design/notes/pub.fair", &notes("notes2"));
    common::commit_all(repo.path());
    finish(&repo, &backend, &host, &worker, "first\n");
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    assert_eq!(running.spelled(), "c2");
    let head = repo.git(&["rev-parse", "HEAD"]);

    // It stops as the reply told it, with no nudge to call done.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    let refused = host.arc().submit(
        &Caller::worker(&worker),
        calls::Submit {
            summary: sent("finished"),
            ..calls::Submit::default()
        },
    );
    assert!(
        matches!(&refused, Err(Error::Refused(CallRefused::NotBriefed))),
        "{refused:?}"
    );
    let (change, _) = host.change_shown(&running.spelled()).unwrap();
    assert!(
        matches!(change.tasks[0].state, TaskState::Working { .. }),
        "{:?}",
        change.tasks[0].state
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);

    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
            .is_some()
    );
    finish(&repo, &backend, &host, &worker, "second\n");
    assert_eq!(repo.read(PAGE), page("second\n"));
}

#[test]
fn a_worker_that_cannot_be_woken_is_retired_before_its_replacement_launches() {
    let repo = Repo::new("unwakeable");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    backend.lose(&worker);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
    assert_eq!(backend.launched().len(), 2);
    let on_tiles = host.status(calls::Status {}).crew;
    assert_eq!(on_tiles.len(), 1);
}

#[test]
fn an_answer_for_a_worker_that_cannot_be_woken_raises_stuck() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("lost");
    let backend = FakeBackend::new();
    let (host, mut worker) = one_worker(&repo, &backend);
    for attempt in 0..=limit {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        let question = host
            .ask(
                &Caller::worker(&worker),
                calls::Ask {
                    question: sent("Which name?"),
                },
            )
            .unwrap();
        backend.lose(&worker);
        host.answer(question, "notes").unwrap();
        if attempt < limit {
            assert_eq!(open_stalls(&host), Vec::<EventId>::new());
            assert_eq!(backend.launched().len(), attempt + 2);
            worker = backend.launched()[attempt + 1].0.clone();
        }
    }
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    let text = Plainly(&decisions[0]).to_string();
    assert!(
        text.contains("session could not be woken"),
        "expected Stall::Unwoken reason, got: {text}"
    );
}

#[test]
fn a_line_a_closed_feed_did_not_print_waits_for_the_next_feed() {
    let repo = Repo::new("feedgone");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let role = Caller::worker(&worker);
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    let first = host.feed(&role);
    host.answer(question, "notes").unwrap();
    let item = first.recv().unwrap();
    let line = render_feed_item(&item);
    host.feed_closed(&role, first, Some(item));
    assert_eq!(lines(&host.feed(&role)), [line]);
}

/// Asks and answers a question per entry of `answers`, and gives the line each tells the worker.
fn answered(host: &TestHost, worker: &SessionId, answers: &[&str]) -> Vec<String> {
    answers
        .iter()
        .map(|answer| {
            let question = host
                .ask(
                    &Caller::worker(worker),
                    calls::Ask {
                        question: sent("Which name?"),
                    },
                )
                .unwrap();
            host.answer(question, answer).unwrap();
            common::render_told(&Told::Ruled(Ruling::Answered {
                event: question,
                text: sent(answer),
            }))
        })
        .collect()
}

#[test]
fn a_closed_feeds_queued_lines_reach_the_next_feed_in_the_order_told() {
    let repo = Repo::new("feedqueue");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let role = Caller::worker(&worker);
    let first = host.feed(&role);
    let mut told = answered(&host, &worker, &["one", "two", "three"]);
    let item = first.recv().unwrap();
    host.feed_closed(&role, first, Some(item));
    told.extend(answered(&host, &worker, &["four"]));
    assert_eq!(lines(&host.feed(&role)), told);
}

#[test]
fn a_feed_closed_with_no_unprinted_line_keeps_its_queued_lines() {
    let repo = Repo::new("feedunread");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let role = Caller::worker(&worker);
    let first = host.feed(&role);
    let told = answered(&host, &worker, &["one", "two"]);
    host.feed_closed(&role, first, None);
    assert_eq!(lines(&host.feed(&role)), told);
}

#[test]
fn an_old_feed_closing_under_a_newer_one_gives_it_its_queued_lines() {
    let repo = Repo::new("feedunder");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let role = Caller::worker(&worker);
    let old = host.feed(&role);
    let told = answered(&host, &worker, &["one", "two"]);
    let new = host.feed(&role);
    let item = old.recv().unwrap();
    host.feed_closed(&role, old, Some(item));
    assert_eq!(lines(&new), told);
}

#[test]
fn a_newer_feed_closing_first_leaves_the_older_lines_ahead_of_its_own() {
    let repo = Repo::new("feedorder");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let role = Caller::worker(&worker);
    let old = host.feed(&role);
    let mut told = answered(&host, &worker, &["one"]);
    let new = host.feed(&role);
    told.extend(answered(&host, &worker, &["two"]));
    host.feed_closed(&role, new, None);
    host.feed_closed(&role, old, None);
    assert_eq!(lines(&host.feed(&role)), told);
}

#[test]
fn a_restarted_workers_new_feed_prints_its_new_work_once() {
    let repo = Repo::new("refeed");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    // It ends its turn once its result is taken, so new work reaches it on its feed.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    let role = Caller::worker(&worker);
    // The session restarted, and the host has not yet written to the old feed, so it has not seen it go.
    let old = host.feed(&role);
    let new = host.feed(&role);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    let unsent = old.try_recv().ok();
    host.feed_closed(&role, old, unsent);
    assert_eq!(lines(&new), [common::render_told(&Told::NewTask)]);
}

#[test]
fn a_new_host_tells_each_worker_at_work_again_as_a_line_it_handed_may_be_lost() {
    let repo = Repo::new("handed");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    let role = Caller::worker(&worker);
    // The feed took the new work line, and the host ended before the socket wrote it.
    let handed = host.feed(&role);
    drop(host);
    drop(handed);
    let host = repo.start(&backend);
    host.look();
    assert_eq!(
        lines(&host.feed(&role)),
        [common::render_told(&Told::NewTask)]
    );
}

// No later pass moves a working task, so a job stopped between its start and its launch would hang.
#[test]
fn a_task_saved_working_before_its_worker_launched_gets_one_at_the_next_start() {
    let repo = Repo::new("unlaunched");
    let backend = FakeBackend::new();
    drop(one_worker(&repo, &backend));
    // The task's seat holds it, and no session of the host's is bound to the seat.
    StateEdit::Unbound.apply(repo.path()).unwrap();
    let host = repo.start(&backend);
    host.poke();
    assert_eq!(backend.launched().len(), 2);
}

/// A design whose name `dup` is declared twice.
const DUP: &str = "# fair\nenum dup = a\nenum dup = b\n";
const NOTES_OK: &str = "# fair\nenum st = a | b\n";
const DOOR_OK: &str = "# fair\nenum other = p | q\n";
const DOOR_NAMES: &str = "# fair\nenum other = p | q\nenum other = r\n";

/// A repository at a commit that holds the root, `notes` and `door`.
fn two_designs(name: &str, notes: &str, door: &str) -> Repo {
    let repo = Repo::new(name);
    repo.write("design/notes.fair", notes);
    repo.write("design/door.fair", door);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Two designs"]);
    repo
}

/// The diff that writes `path` as `text`, leaving the checkout as it was.
fn diff_of(repo: &Repo, path: &str, text: &str) -> String {
    let was = repo.read(path);
    repo.write(path, text);
    let diff = repo.git(&["diff", "--src-prefix=a/", "--dst-prefix=b/", "--", "design"]);
    repo.write(path, &was);
    format!("{diff}\n")
}

const NOTES_MACHINE: &str = "# fair\nenum st = a | b\nenum ev = go\nrecord r { st: st }\nmachine m over r.st on ev initial a otherwise refuse\n  a on go → b\n";

/// A review compares whole lists: fixing an error names no finding it stood
/// in front of, and adding one hides no finding of a later kind.
#[test]
fn a_review_lists_only_new_findings_whatever_error_stands_in_front() {
    let repo = two_designs("review-fix", NOTES_MACHINE, DOOR_NAMES);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let diff = diff_of(&repo, "design/door.fair", DOOR_OK);
    let review = host
        .review(calls::Review {
            of: ReviewOf::Diff(common::patch(&diff)),
        })
        .unwrap()
        .dry();
    assert_eq!(texts(&review.findings), Vec::<String>::new());

    let repo = two_designs("review-add", NOTES_OK, DOOR_OK);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let added = format!("{NOTES_MACHINE}enum dup = c\nenum dup = d\n");
    let review = host
        .review(calls::Review {
            of: ReviewOf::Diff(common::patch(&diff_of(&repo, "design/notes.fair", &added))),
        })
        .unwrap()
        .dry();
    let mut found = texts(&review.findings);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            "error[names.twice] notes.fair:8 `dup`: `dup` is declared twice: the enum `dup` has the name already",
            "note[flows.unbrought] notes.fair:5 `m`: nothing brings `ev.go`: no flow from the outside, send or timer raises it, and it carries no `via observed`",
            "warning[machines.dead_end] notes.fair:5 `m`: `st.b` is no terminal state, and no transition leaves it",
        ]
    );
}

#[test]
fn a_page_removed_by_hand_is_written_again_as_it_was_carried_with_no_worker() {
    let repo = Repo::new("drift");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let workers = backend.launched().len();
    let carried = repo.read(PAGE);

    // The document layer takes no removal back, so the removed page is written again.
    fair_os::Disk::remove_file(&repo.path().join(PAGE)).unwrap();
    repo.git(&["commit", "--quiet", "-am", "Remove the page by hand"]);
    host.poke();
    host.arc().drained();

    assert_eq!(repo.read(PAGE), carried);
    let subject = repo.git(&["log", "--format=%s", "-1"]);
    assert!(
        subject.starts_with("Write removed outputs again"),
        "{subject}"
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(backend.launched().len(), workers);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_fair_file_outside_the_design_directory_is_no_change() {
    let repo = Repo::new("outside");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write(
        "examples/other.fair",
        "# fair\n# TODO convert [old-parse]: expected a name, at `{`\n# old: enum {\n",
    );
    repo.write("loose.fair", &notes("loose"));
    host.poke();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(backend.launched().len(), 0);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    assert!(host.status(calls::Status {}).slot.change.is_some());
}

/// Commits `files` on the checked-out branch as another author, as a pull
/// brings them.
fn ann_commits(repo: &Repo, files: &[(&str, &str)]) {
    for (path, text) in files {
        repo.write(path, text);
        repo.git(&["add", path, "design"]);
    }
    commit_as_ann(repo);
}

/// Ann removes the page in a commit, an edit no layer carries back.
fn ann_removes_the_page(repo: &Repo) {
    repo.git(&["rm", "--quiet", PAGE]);
    commit_as_ann(repo);
}

/// Commits what is staged as Ann, an upstream author.
fn commit_as_ann(repo: &Repo) {
    repo.git(&[
        "-c",
        "user.name=Ann",
        "-c",
        "user.email=ann@example.com",
        "commit",
        "--quiet",
        "-m",
        "Ann's work",
    ]);
}

#[test]
fn commits_that_move_the_branch_under_a_change_land_first_and_the_change_runs_again_on_top() {
    let repo = Repo::new("moved");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let ann = {
        ann_removes_the_page(&repo);
        repo.git(&["rev-parse", "HEAD"])
    };
    let before = host.events(calls::Events { since: None }).len();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "second\n"),
        Taken::default()
    );
    let told = &host.events(calls::Events { since: None })[before..];
    let moved_at = told
        .iter()
        .position(|e| {
            matches!(
                e.fact(),
                Fact::Engine(Said::Moved { change, paths, .. })
                    if change.spelled() == "c2" && paths.iter().any(|p| p.to_string() == PAGE)
            )
        })
        .unwrap_or_else(|| panic!("no Moved event in {told:?}"));
    // Ann's commit stands under the work that follows, with no question.
    assert!(
        matches!(
            told.get(moved_at + 1).map(Event::fact),
            Some(Fact::Engine(Said::SetAside(change))) if change.spelled() == "c2"
        ),
        "{told:?}"
    );
    assert!(
        repo.git(&["rev-list", "HEAD"]).lines().any(|c| c == ann),
        "{ann}"
    );

    // The design edit c2 carried runs again on top of it, with no stop.
    drain_until_carry(&repo, &backend, &host, "second\n");
    assert_eq!(repo.read(PAGE), page("second\n"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

/// The worker of the running change's first task, none when no change runs.
fn task_worker(host: &TestHost) -> Option<SessionId> {
    let change = host.status(calls::Status {}).slot.change?;
    let (shown, seated) = host.change_shown(&change.id.spelled()).unwrap();
    let first = shown.tasks.first()?.id;
    seated
        .into_iter()
        .find(|(task, _)| *task == first)
        .map(|(_, worker)| worker)
}

/// Finishes each change that runs, writing `text` as the page, until none runs; gives the last worker.
fn drain_until_carry(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) -> SessionId {
    let mut last = task_worker(host).expect("a change runs");
    while let Some(worker) = task_worker(host) {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        let _ = finish(repo, backend, host, &worker, text);
        last = worker;
    }
    last
}

#[test]
fn commits_that_change_what_a_running_change_writes_set_it_aside_at_once() {
    let repo = Repo::new("movedearly");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    let feed = host.feed(&Caller::worker(&worker));
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let before = host.events(calls::Events { since: None }).len();
    ann_removes_the_page(&repo);
    let ann = repo.git(&["rev-parse", "HEAD"]);

    // A land would drop Ann's work, so the host logs it and sets c2 aside with no one woken.
    host.poke();
    let told = &host.events(calls::Events { since: None })[before..];
    assert!(
        matches!(
            told[0].fact(),
            Fact::Engine(Said::Moved { change, paths, .. })
                if change.spelled() == "c2" && paths.iter().any(|p| p.to_string() == PAGE)
        ),
        "{told:?}"
    );
    assert!(
        matches!(told[1].fact(), Fact::Engine(Said::SetAside(change)) if change.spelled() == "c2"),
        "{told:?}"
    );
    let worker_items: Vec<FeedItem> = feed.try_iter().collect();
    assert!(
        worker_items.iter().any(|item| matches!(
            item,
            FeedItem::Worker(Told::Engine(Tell::Ended(TaskEnded::SetAside)))
        )),
        "{worker_items:?}"
    );
    assert_eq!(backend.supervisors().len(), 0);

    // Ann's commit stands, and the design edit runs again on top of it.
    assert!(
        repo.git(&["rev-list", "HEAD"]).lines().any(|c| c == ann),
        "{ann}"
    );
    drain_until_carry(&repo, &backend, &host, "second\n");
    assert_eq!(repo.read(PAGE), page("second\n"));
}

#[test]
fn a_paused_host_tells_of_a_moved_branch_once_it_resumes() {
    let repo = Repo::new("movedpaused");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.pause(calls::Pause {});
    ann_commits(&repo, &[(PAGE, page("ann\n").as_str())]);
    let before = host.events(calls::Events { since: None }).len();
    host.poke();
    assert_eq!(host.events(calls::Events { since: None }).len(), before);
    host.resume();
    let told = &host.events(calls::Events { since: None })[before..];
    assert!(
        matches!(told[0].fact(), Fact::Engine(Said::Moved { change, .. }) if change.spelled() == "c2"),
        "{told:?}"
    );
    assert!(
        matches!(told[1].fact(), Fact::Engine(Said::SetAside(_))),
        "{told:?}"
    );
}

#[test]
fn an_extended_commit_is_in_later_briefs_and_its_reading_runs_after_the_land() {
    let repo = Repo::new("extended");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    ann_commits(&repo, &[("README.md", "Ann's notes.\n")]);
    let ann = repo.git(&["rev-parse", "HEAD"]);
    host.poke();
    let told = host
        .events(calls::Events { since: None })
        .last()
        .cloned()
        .unwrap();
    assert!(
        matches!(told.fact(), Fact::Engine(Said::Moved { paths, .. }) if paths.is_empty()),
        "{told:?}"
    );

    host.extend(calls::Extend {}).unwrap();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains(&format!("code:{ann} by Ann")), "{brief}");
    assert!(brief.contains("+Ann's notes."), "{brief}");

    // The change lands on top of Ann's commit, and only then does a reader take it.
    write_outputs(&repo, &backend, &worker, "second\n");
    host.arc()
        .submit(
            &Caller::worker(&worker),
            calls::Submit {
                summary: sent("finished"),
                ..calls::Submit::default()
            },
        )
        .unwrap();
    host.drained();
    let subject = repo.git(&["log", "--format=%s", "-1"]);
    assert!(subject.starts_with("Carry design change c2"), "{subject}");
    assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), ann);
    let reader = host.status(calls::Status {}).reading.unwrap();
    let read = host
        .brief(&Caller::worker(&reader), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(read.contains(&format!("code:{ann} by Ann")), "{read}");
}

#[test]
fn commits_that_change_what_a_running_change_writes_refuse_extend() {
    let repo = Repo::new("extendoverlap");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    ann_commits(&repo, &[(PAGE, page("ann\n").as_str())]);
    host.poke();
    let err = host.extend(calls::Extend {}).unwrap_err().to_string();
    assert!(err.contains("touched `docs/notes.md`"), "{err}");
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(!brief.contains("by Ann"), "{brief}");
}

#[test]
fn a_review_says_a_running_change_runs_again_on_top_of_what_it_would_bring() {
    let repo = Repo::new("reviewagain");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let diff = "diff --git a/docs/notes.md b/docs/notes.md\n--- a/docs/notes.md\n+++ b/docs/notes.md\n@@ -5 +5 @@\n-first\n+ann\n";
    let review = host
        .review(calls::Review {
            of: ReviewOf::Diff(common::patch(diff)),
        })
        .unwrap()
        .dry();
    assert_eq!(
        review.runs_again,
        ["docs/notes.md".parse::<RepoPath>().unwrap()],
        "{review:?}"
    );
    let elsewhere = "diff --git a/README.md b/README.md\nnew file mode 100644\n--- /dev/null\n+++ b/README.md\n@@ -0,0 +1 @@\n+Ann's notes.\n";
    let review = host
        .review(calls::Review {
            of: ReviewOf::Diff(common::patch(elsewhere)),
        })
        .unwrap()
        .dry();
    assert!(review.runs_again.is_empty(), "{review:?}");
}

#[test]
fn a_tooled_host_tells_of_commits_that_move_its_branch_under_a_change() {
    let (repo, _backend, host, _worker) = tooled_second_change("tooledmoved");
    let before = host.events(calls::Events { since: None }).len();
    ann_commits(&repo, &[(PAGE, page("ann\n").as_str())]);
    host.look();
    let events = host.events(calls::Events { since: None });
    let told = &events[before];
    assert!(
        matches!(
            told.fact(),
            Fact::Engine(Said::Moved { change, paths, .. })
                if change.spelled() == "c3" && paths.iter().any(|p| p.to_string() == PAGE)
        ),
        "{told:?}"
    );

    // The host sets the change aside rather than drop Ann's work.
    let aside: Vec<_> = events[before..]
        .iter()
        .filter(|e| matches!(e.fact(), Fact::Engine(Said::SetAside(c)) if c.spelled() == "c3"))
        .collect();
    assert_eq!(aside.len(), 1, "{aside:?}");
}

#[test]
fn a_commit_that_changes_nothing_a_running_change_writes_stays_under_it() {
    let repo = Repo::new("movedelsewhere");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    ann_commits(&repo, &[("README.md", "Ann's notes.\n")]);
    let ann = repo.git(&["rev-parse", "HEAD"]);
    host.poke();
    let status = host.status(calls::Status {});
    let running = &status.slot.change.as_ref().unwrap();
    assert_eq!(running.id.spelled(), "c2");
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "second\n"),
        Taken::default()
    );
    let subject = repo.git(&["log", "--format=%s", "-1"]);
    assert!(subject.starts_with("Carry design change c2"), "{subject}");
    assert!(repo.git(&["rev-list", "HEAD"]).contains(&ann));
}

#[test]
fn a_run_the_jobs_supervisor_asks_for_tells_a_person_when_it_lands() {
    let repo = Repo::new("supervisorrun");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    host.observe_workers().unwrap();
    let (supervisor, launch, _) = backend.supervisors()[0].clone();
    host.answer(question, "notes").unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");
    let feed = host.feed(&Caller::default());

    let echo = common::ask(r#"{"layers":["document"]}"#).unwrap();
    let run = host
        .arc()
        .run(
            &Caller::launched(&supervisor, launch.name()),
            calls::RunCarry { ask: echo },
        )
        .unwrap()
        .began();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "again\n");
    let subject = repo.git(&["log", "--format=%s", "-1"]);
    assert_eq!(subject, format!("Write outputs again in {}", run.spelled()));
    let told = feed_events(&feed);
    assert!(
        told.iter().any(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Landed { change: Some(c), .. }) if *c == run
        )),
        "{told:?}"
    );

    // A person's own run needs no line.
    host.run(&["document".into()], &[], None).unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "once more\n");
    let told = feed_events(&feed);
    assert!(
        !told
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Landed { .. }))),
        "{told:?}"
    );
}

#[test]
fn a_run_set_aside_by_commits_that_move_the_branch_runs_again_on_top() {
    let repo = Repo::new("movedrun");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    assert_eq!(
        host.run(&["document".into()], &[], None)
            .unwrap()
            .began()
            .spelled(),
        "c2"
    );
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    ann_removes_the_page(&repo);
    host.poke();
    let aside = last_matching(&host, |f| matches!(f, Fact::Engine(Said::SetAside(_))));
    assert!(
        matches!(aside.fact(), Fact::Engine(Said::SetAside(c)) if c.spelled() == "c2"),
        "{aside:?}"
    );

    // The run starts again on top of Ann's commit, and writes the page.
    while let Some(worker) = task_worker(&host) {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        finish(&repo, &backend, &host, &worker, "again\n");
    }
    assert_eq!(repo.read(PAGE), page("again\n"));
}

#[test]
fn a_run_cancelled_over_commits_that_change_what_it_writes_runs_again() {
    let repo = Repo::new("cancelmovedrun");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    assert_eq!(
        host.run(&["document".into()], &[], None)
            .unwrap()
            .began()
            .spelled(),
        "c2"
    );
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    ann_commits(&repo, &[(PAGE, page("ann\n").as_str())]);
    host.cancel(calls::Cancel {}).unwrap();
    // The watcher sees Ann's commit.
    host.arc().poke();
    let (reader, _) = reader_brief(&host);
    host.arc()
        .reading(
            &Caller::worker(&reader),
            calls::Reading {
                given: common::reading("Ann's notes.", &[(PAGE, EditKind::TechnicalChange)]),
            },
        )
        .unwrap();

    // The run starts again on top of Ann's commit, rather than end.
    host.drained();
    let running = host.status(calls::Status {}).slot.change.unwrap().id;
    let (shown, _) = host.change_shown(&running.spelled()).unwrap();
    let layers: Vec<String> = (shown.tasks.iter())
        .map(|t| common::layer_of(&t.stage))
        .collect();
    assert_eq!(layers, ["document"], "{shown:?}");
}

#[test]
fn a_run_whose_paths_do_not_resolve_is_refused_at_its_call_and_lets_the_cut_go_on() {
    let repo = Repo::new("lostrun");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    // A run names a path no commit holds.
    let refused = host
        .run(&[], &["docs/gone.md".to_owned()], None)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("no layer writes docs/gone.md"),
        "{refused}"
    );
    host.poke();
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    // Nothing was owed, so no plan drops the run later.
    let unplanned = host
        .events(calls::Events { since: None })
        .iter()
        .filter(|e| matches!(e.fact(), Fact::Engine(Said::Unplanned(_))))
        .count();
    assert_eq!(unplanned, 0);
    // The next design edit cuts as usual.
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    assert!(host.status(calls::Status {}).slot.change.is_some());
}

#[test]
fn a_design_edit_the_user_commits_cascades_too() {
    let repo = Repo::new("owncascade");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    let worker = backend.launched()[0].0.clone();
    repo.write("design/notes/pub.fair", &notes("mine"));
    repo.git(&["commit", "--quiet", "-am", "Rename the notes"]);
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "mine\n"),
        Taken::default()
    );
    let subject = repo.git(&["log", "--format=%s", "-1"]);
    assert!(subject.starts_with("Carry design change c2"), "{subject}");
    assert_eq!(repo.read(PAGE), page("mine\n"));
}

// A finish must not lose the edit of the change it drops.
#[test]
fn the_next_job_carries_the_edit_of_the_change_a_finish_dropped() {
    let repo = Repo::new("owedcascade");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    repo.write("design/notes/pub.fair", &notes("mine"));
    repo.git(&["commit", "--quiet", "-am", "Rename the notes"]);
    host.poke();
    let finished = host.finish(common::MERGE).unwrap();
    assert_eq!(
        finished.dropped.as_ref().map(Spelled::spelled).as_deref(),
        Some("c2")
    );
    drop(host);

    let host = repo.start(&backend);
    host.poke();
    let worker = task_worker(&host).expect("the dropped edit runs again");
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "mine\n"),
        Taken::default()
    );
    assert_eq!(repo.read(PAGE), page("mine\n"));
}

#[test]
fn a_review_reports_what_a_branch_or_a_diff_would_bring_and_applies_nothing() {
    let repo = Repo::new("review");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    repo.git(&["switch", "--quiet", "-c", "ann"]);
    ann_commits(
        &repo,
        &[
            (PAGE, page("ann\n").as_str()),
            ("tools/gen.rs", "fn main() {}\n"),
        ],
    );
    repo.git(&["update-ref", "refs/remotes/origin/main", "ann"]);
    repo.git(&["switch", "--quiet", "fair/scratch"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    let refs = repo.git(&["for-each-ref"]);
    let events = host.events(calls::Events { since: None }).len();

    let report = host
        .review(calls::Review {
            of: ReviewOf::Rev(common::from_text("ann")),
        })
        .unwrap()
        .dry();
    assert_eq!(report.rewrites[0].0.to_string(), PAGE);

    // The same work as a diff.
    let diff = repo.git(&[
        "diff",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "fair/scratch",
        "ann",
    ]);
    let report = host
        .review(calls::Review {
            of: ReviewOf::Diff(common::patch(&format!("{diff}\n"))),
        })
        .unwrap()
        .dry();
    assert_eq!(report.rewrites[0].0.to_string(), PAGE);

    // Nothing is applied: no commit, ref, file, change or event.
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(repo.git(&["for-each-ref"]), refs);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(host.events(calls::Events { since: None }).len(), events);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
}

const TOOLED_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\n";

/// The commit of the one job design branch of a repository.
fn design_head(repo: &Repo) -> String {
    repo.git(&["rev-parse", &job_design(repo)])
}

/// The one job design branch of a repository.
fn job_design(repo: &Repo) -> String {
    repo.git(&[
        "for-each-ref",
        "--format=%(refname)",
        "refs/fair/design/jobs/",
    ])
}

/// A tooled host whose second change, which writes the local carry record,
/// runs on its worker.
fn tooled_second_change(name: &str) -> (Repo, FakeBackend, TestHost, SessionId) {
    let (repo, backend, host, worker, _) = tooled_second_change_held(name);
    (repo, backend, host, worker)
}

/// A tooled host whose second change runs on its worker, with the slow work it runs, which a test may hold from then on.
fn tooled_second_change_held(name: &str) -> (Repo, FakeBackend, TestHost, SessionId, SlowWork) {
    let repo = Repo::shared(name);
    repo.git(&["switch", "--quiet", "-c", "job1"]);
    repo.write_tooled(TOOLED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    // The first carry, at the start, imports the page the branch tracks, with no worker.
    let (host, slow) = start_holding(&repo, &backend, &[]);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");
    repo.write("design/notes/pub.fair", &notes("Notes."));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    (repo, backend, host, worker, slow)
}

#[test]
fn a_tooled_change_whose_design_branch_cannot_move_lands_neither_half() {
    let (repo, backend, host, worker) = tooled_second_change("tooledhalf");
    let (code, design) = (repo.git(&["rev-parse", "job1"]), design_head(&repo));
    let carry = repo.read(".fair/carry");
    // Another process holds the lock of the job's design branch, so git refuses the land's one ref transaction.
    let lock = repo.path().join(format!(".git/{}.lock", job_design(&repo)));
    common::write(&lock, "");
    finish(&repo, &backend, &host, &worker, "second\n");
    let failed = last_matching(&host, is_stuck_fact);
    assert!(common::event_text(&failed).contains("land"), "{failed:?}");
    assert_eq!(repo.git(&["rev-parse", "job1"]), code);
    assert_eq!(design_head(&repo), design);
    assert_eq!(repo.read(".fair/carry"), carry);
    assert_eq!(repo.read(PAGE), page("first\n"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    // Once the lock goes, the next look reads the journal and lands both halves.
    fair_os::Disk::remove_file(&lock).unwrap();
    host.look();
    assert!(matches!(
        last_matching(&host, |f| matches!(f, Fact::Engine(Said::Landed { .. }))).fact(),
        Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == "c3"
    ));
    assert_ne!(design_head(&repo), design);
    assert_eq!(repo.read(PAGE), page("second\n"));
}

#[test]
fn a_tooled_local_file_removed_while_the_host_was_stopped_stays_removed() {
    let (repo, backend, host, worker) = tooled_second_change("tooledgone");
    finish(&repo, &backend, &host, &worker, "second\n");
    drop(host);
    fair_os::Disk::remove_file(&repo.path().join(".fair/carry")).unwrap();
    let host = repo.start(&backend);
    assert!(!Disk::exists(&repo.path().join(".fair/carry")));
    assert!(Disk::exists(&repo.path().join("design/notes/pub.fair")));
    drop(host);
}

#[test]
fn a_tooled_checkout_with_no_tip_on_record_takes_the_local_files_it_lacks() {
    let (repo, backend, host, worker) = tooled_second_change("toolednotip");
    finish(&repo, &backend, &host, &worker, "second\n");
    let carry = repo.git(&["show", &format!("{}:.fair/carry", job_design(&repo))]);
    drop(host);
    // The job's design branch stays, but nothing records that this checkout ran the job or what was laid in it.
    StateEdit::NoTip.apply(repo.path()).unwrap();
    repo.git(&["update-ref", "-d", "refs/worktree/fair/laid"]);
    fair_os::Disk::remove_file(&repo.path().join(".fair/carry")).unwrap();
    repo.write("other.txt", "Mine.\n");
    let mine = commit(&repo, "Add a file");
    let host = repo.start(&backend);
    assert_eq!(repo.read(".fair/carry").trim_end(), carry);
    // The host takes the job's newest landed point as its tip, so it reads only the person's commit past the last land.
    let (_, brief) = reader_brief(&host);
    let read: Vec<String> = (brief.lines())
        .filter_map(|line| line.strip_prefix("- ")?.split_once(':')?.1.split_once(' '))
        .map(|(id, _)| id.to_owned())
        .collect();
    assert_eq!(read, [mine], "{brief}");
    drop(host);
}

/// Whether each commit up to `head` that the host updated the open rows in opens or closes them, the oldest first.
fn rows_commits(repo: &Repo, head: &str) -> Vec<&'static str> {
    let commits = repo.git(&[
        "log",
        "--reverse",
        "--format=%H",
        "--grep=^Update the open rows$",
        head,
    ]);
    (commits.lines())
        .map(|commit| {
            let closes = repo.git(&["log", "-1", "--format=%b", commit]);
            if closes.contains("Close ") {
                "closes"
            } else {
                "opens"
            }
        })
        .collect()
}

#[test]
fn a_tooled_host_with_no_state_file_stands_where_its_lands_and_writes_left_the_job() {
    let (repo, backend, host, worker) = tooled_second_change("tooledfresh");
    // The land carries the person's design commit made before it.
    finish(&repo, &backend, &host, &worker, "second\n");
    host.look();
    // A person removes the page, and the host writes after its land: the open rows, then the page again, as commits of its own on the design branch.
    ann_removes_the_page(&repo);
    host.poke();
    host.arc().drained();
    assert_eq!(rows_commits(&repo, &job_design(&repo)), ["opens"]);
    drop(host);
    let design = design_head(&repo);
    fair_os::Disk::remove_file(&RuntimeDir::of(repo.path()).path().join("state.jsonl")).unwrap();

    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    // Nothing is unread, no blast is asked, and no row says the host's own writes were a hand edit.
    assert_eq!(host.status(calls::Status {}).reading, None);
    let events = host.events(calls::Events { since: None });
    assert!(!events.iter().any(TestHost::is_blast_event), "{events:#?}");
    assert!(
        !events
            .iter()
            .any(|e| common::event_text(e).contains("hand-edit")),
        "{events:#?}"
    );
    // The job settles where it stood.
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(design_head(&repo), design);
    // A new person's commit begins a change past the landed ones.
    repo.write("design/notes/pub.fair", &notes("Notes again."));
    host.poke();
    let change = host.status(calls::Status {}).slot.change;
    assert_eq!(change.map(|c| c.id.spelled()), Some("c5".to_owned()));
}

#[test]
fn a_native_host_with_no_state_file_stands_at_its_newest_land() {
    let repo = Repo::new("nativefresh");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    // A person removes the page, and the host answers in commits of its own after its land: the open rows, then the page again.
    ann_removes_the_page(&repo);
    host.poke();
    host.arc().drained();
    assert_eq!(rows_commits(&repo, "HEAD"), ["opens", "closes"]);
    let written = repo.git(&["rev-parse", "HEAD"]);
    drop(host);
    fair_os::Disk::remove_file(&RuntimeDir::of(repo.path()).path().join("state.jsonl")).unwrap();

    let host = repo.start(&backend);
    host.poke();
    host.arc().drained();
    // The fresh host stands at its newest land: nothing is unread, no change begins, and it writes nothing.
    assert_eq!(host.status(calls::Status {}).reading, None);
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), written);
    drop(host);
}

#[test]
fn a_tooled_start_that_is_refused_writes_no_design_branch_or_exclude() {
    let repo = Repo::shared("tooledrefused");
    repo.git(&["switch", "--quiet", "--detach"]);
    repo.write_tooled(TOOLED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let options = common::options(IndexSource::default(), false);
    let backend = FakeBackend::new();
    let refused = common::background(repo.path(), &backend, options);
    assert!(matches!(
        refused.map_err(Error::from),
        Err(Error::Refused(_))
    ));
    assert_eq!(repo.git(&["for-each-ref", "refs/fair/"]), "");
    assert!(!repo.read(".git/info/exclude").contains("*.fair"));
}

#[test]
fn a_tooled_design_merge_that_conflicts_at_finish_finishes_once_its_copies_are_resolved() {
    let repo = Repo::shared("tooledconflict");
    let one = Job::add(&repo, "job1");
    one.write("design/root.fair", TOOLED_ROOT);
    one.write(SETTINGS, TOOLED);
    one.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    let first = one.start(&backend);
    let two = Job::add(&repo, "job2");
    let second = two.start(&backend);
    assert_eq!(repo_file(&two.0, "design/notes/pub.fair"), notes("notes"));
    // Both jobs change the same line of the design.
    for (job, host, name) in [(&one, &first, "one"), (&two, &second, "two")] {
        let launched = backend.launched().len();
        // The first carry imports the page the branch tracks, with no worker.
        host.poke();
        job.write("design/notes/pub.fair", &notes(name));
        host.poke();
        for (worker, _, _) in backend.launched().split_off(launched) {
            host.brief(&Caller::worker(&worker), calls::Brief {})
                .unwrap();
            let text = format!("{name}\n");
            assert_eq!(
                finish(&repo, &backend, host, &worker, &text),
                Taken::default()
            );
        }
    }
    squash(&repo, "job1", &[]);
    first.finish(common::MERGE).unwrap();
    squash(&repo, "job2", &[]);
    let main = repo.git(&["rev-parse", "refs/fair/design/main"]);
    let held = second.finish(common::MERGE).unwrap_err().to_string();
    assert!(held.contains("conflicts in"), "{held}");
    let resolve = RuntimeDir::of(&two.0).path().join("design-merge");
    assert!(repo_file(&resolve, "design/notes/pub.fair").contains("<<<<<<< "));
    let held = second.finish(common::MERGE).unwrap_err().to_string();
    assert!(held.contains("still hold conflict markers"), "{held}");
    assert_eq!(repo.git(&["rev-parse", "refs/fair/design/main"]), main);

    // Another finish moves the design main while the user resolves, so the copies are written again and the user's work stays.
    common::write(resolve.join("design/notes/pub.fair"), "mine\n");
    let tree = format!("{main}^{{tree}}");
    let moved = repo.git(&["commit-tree", &tree, "-p", &main, "-m", "Another"]);
    repo.git(&["update-ref", "refs/fair/design/main", &moved]);
    let held = second.finish(common::MERGE).unwrap_err().to_string();
    assert!(held.contains("design-merge.earlier1"), "{held}");
    let earlier = RuntimeDir::of(&two.0).path().join("design-merge.earlier1");
    assert_eq!(repo_file(&earlier, "design/notes/pub.fair"), "mine\n");
    let copy = repo_file(&resolve, "design/notes/pub.fair");
    assert!(copy.contains("<<<<<<< refs/fair/design/main\n"), "{copy}");
    assert!(copy.contains(">>>>>>> the job's design\n"), "{copy}");

    // A second move keeps the copies of each earlier merge.
    common::write(resolve.join("design/notes/pub.fair"), "mine again\n");
    let again = repo.git(&["commit-tree", &tree, "-p", &moved, "-m", "Again"]);
    repo.git(&["update-ref", "refs/fair/design/main", &again]);
    let held = second.finish(common::MERGE).unwrap_err().to_string();
    assert!(held.contains("design-merge.earlier2"), "{held}");
    let earlier_2 = RuntimeDir::of(&two.0).path().join("design-merge.earlier2");
    assert_eq!(repo_file(&earlier, "design/notes/pub.fair"), "mine\n");
    assert_eq!(
        repo_file(&earlier_2, "design/notes/pub.fair"),
        "mine again\n"
    );
    let main = again;

    // The user takes the job's side of each conflict.
    let job = job_design(&repo);
    for path in repo.git(&["ls-tree", "-r", "--name-only", &job]).lines() {
        if Disk::exists(&resolve.join(path)) {
            let theirs = repo.git(&["show", &format!("{job}:{path}")]);
            common::write(resolve.join(path), &format!("{theirs}\n"));
        }
    }
    let text = second.finish(common::MERGE).unwrap();
    assert!(design_merged(text.design.as_ref()), "{text:?}");
    assert_eq!(repo.git(&["rev-parse", "refs/fair/design/main^1"]), main);
    assert_eq!(
        repo.git(&["show", "refs/fair/design/main:design/notes/pub.fair"]),
        notes("two").trim_end()
    );
    assert!(!Disk::exists(&resolve));
    assert!(!Disk::exists(&earlier));
    assert!(!Disk::exists(&earlier_2));
}

#[test]
fn finish_finds_a_tooled_jobs_code_rebased_with_other_commits_between() {
    let (repo, backend, host, worker) = tooled_second_change("tooledrebase");
    finish(&repo, &backend, &host, &worker, "second\n");
    let commits = repo.git(&["rev-list", "--reverse", "main..job1"]);
    assert_eq!(commits.lines().count(), 2);
    // The forge replays each of the job's commits on main, and Ann's commit lands between them.
    let main = Job(repo.path().with_extension("main"));
    worktree_add(&repo, None, &main.0, Some("main"));
    let mut picks = commits.lines();
    common::git_in(&main.0, &["cherry-pick", picks.next().unwrap()]);
    common::write(main.0.join("README.md"), "Ann's notes.\n");
    common::git_in(&main.0, &["commit", "--quiet", "-am", "Ann's work"]);
    common::git_in(&main.0, &["cherry-pick", picks.next().unwrap()]);
    let replayed = common::git_in(&main.0, &["rev-parse", "HEAD"]);
    let text = host.finish(common::MERGE).unwrap();
    assert!(design_merged(text.design.as_ref()), "{text:?}");
    let merged = repo.git(&["log", "-1", "--format=%B", "refs/fair/design/main"]);
    assert!(
        merged.ends_with(&format!("Fair-Code: {replayed}")),
        "{merged}"
    );
}

/// A tooled job whose squash on main was amended to leave out the page.
/// Finish refuses until the job merges main and commits to the squash's tree,
/// which it has done on return. Returns the squash.
fn tooled_job_at_an_amended_squash(name: &str) -> (Repo, TestHost, String) {
    // Only the job tracks the page, so a squash that leaves it out deletes nothing main holds.
    let repo = Repo::shared(name);
    repo.git(&["rm", "--quiet", PAGE]);
    repo.git(&["commit", "--quiet", "--amend", "--no-edit"]);
    repo.git(&["switch", "--quiet", "-c", "job1"]);
    repo.write(PAGE, "# Notes\n\n## notes\n");
    repo.git(&["add", PAGE]);
    repo.git(&["commit", "--quiet", "-m", "Track the page"]);
    repo.write_tooled(TOOLED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    // The first carry imports the page the branch tracks, with no worker.
    host.poke();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");

    repo.git(&["rm", "--quiet", "--cached", PAGE]);
    let tree = repo.git(&["write-tree"]);
    repo.git(&["reset", "--quiet"]);
    let squash = repo.git(&["commit-tree", &tree, "-p", "main", "-m", "Squash"]);
    repo.git(&["update-ref", "refs/heads/main", &squash]);
    assert!(matches!(
        host.finish(common::MERGE),
        Err(Error::Refused { .. })
    ));

    repo.git(&["merge", "--quiet", "--no-edit", "main"]);
    assert_eq!(repo.read(PAGE), page("first\n"), "the merge keeps it");
    assert!(matches!(
        host.finish(common::MERGE),
        Err(Error::Refused { .. })
    ));
    repo.git(&["rm", "--quiet", PAGE]);
    repo.git(&["commit", "--quiet", "-m", "Take the squash's tree"]);
    assert_eq!(repo.git(&["rev-parse", "job1^{tree}"]), tree);
    (repo, host, squash)
}

#[test]
fn finish_finds_a_tooled_jobs_code_by_the_tree_of_its_amended_squash() {
    let (repo, host, squash) = tooled_job_at_an_amended_squash("tooledamended");
    host.poke();
    let text = host.finish(common::MERGE).unwrap();
    assert!(design_merged(text.design.as_ref()), "{text:?}");
    let merged = repo.git(&["log", "-1", "--format=%B", "refs/fair/design/main"]);
    assert!(
        merged.ends_with(&format!("Fair-Code: {squash}")),
        "{merged}"
    );
    // The record describes the commit the host read, so the next job does not read it again.
    assert_eq!(
        repo.git(&["rev-parse", "refs/fair/code/main"]),
        repo.git(&["rev-parse", "job1"])
    );
}

#[test]
fn finish_refuses_a_tooled_job_with_later_work_on_its_amended_squash() {
    let (repo, host, _) = tooled_job_at_an_amended_squash("tooledlater");
    let main = repo.git(&["rev-parse", "refs/fair/design/main"]);
    repo.write("later.txt", "later\n");
    repo.git(&["add", "later.txt"]);
    repo.git(&["commit", "--quiet", "-m", "Later work"]);
    let held = host.finish(common::MERGE).unwrap_err().to_string();
    assert!(held.contains("is not on"), "{held}");
    assert_eq!(repo.git(&["rev-parse", "refs/fair/design/main"]), main);
}

#[test]
fn a_tooled_job_whose_code_is_on_no_default_branch_does_not_finish_and_carries_on() {
    let (repo, backend, host, worker) = tooled_second_change("tooledlocalonly");
    let main = repo.git(&["rev-parse", "refs/fair/design/main"]);
    let design = job_design(&repo);
    let held = host.finish(common::MERGE).unwrap_err().to_string();
    assert!(held.contains("is not on"), "{held}");
    assert_eq!(repo.git(&["rev-parse", "refs/fair/design/main"]), main);
    assert_eq!(job_design(&repo), design);
    // The host still serves the job, so the running change lands and the branch stays current.
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "second\n"),
        Taken::default()
    );
    assert_eq!(repo.read(PAGE), page("second\n"));
    assert_eq!(repo.git(&["rev-list", "--count", "main..job1"]), "2");
}

#[test]
fn a_restart_applies_the_tooled_finish_it_saved_and_keeps_the_jobs_refs_while_it_cannot() {
    let (repo, backend, host, _) = tooled_second_change("tooledrestartfinish");
    let carried = repo.git(&["rev-parse", "job1"]);
    let tree = repo.git(&["rev-parse", "job1^{tree}"]);
    let squash = repo.git(&["commit-tree", &tree, "-p", "main", "-m", "Squash"]);
    repo.git(&["update-ref", "refs/heads/main", &squash]);
    let (main, design) = (
        repo.git(&["rev-parse", "refs/fair/design/main"]),
        job_design(&repo),
    );
    // Another process holds the design main's lock, so the finish decides its merge and cannot apply it.
    let lock = repo.path().join(".git/refs/fair/design/main.lock");
    common::write(&lock, "");
    assert!(host.finish(common::MERGE).is_err());
    drop(host);
    // Later work leaves the job's code on no default branch, so no finish could be decided again.
    repo.write("later.txt", "Later.\n");
    repo.git(&["add", "later.txt"]);
    repo.git(&["commit", "--quiet", "-m", "Later work"]);

    // A restart applies the merge the finish saved; while it cannot, the finish is stuck and the job keeps its refs.
    let host = repo.start(&backend);
    let stuck = last_matching(&host, |f| {
        matches!(
            f,
            Fact::Faulted {
                op: HostOp::Finish,
                ..
            }
        )
    });
    assert!(
        common::event_text(&stuck).contains("finishing job failed"),
        "{stuck:?}"
    );
    assert_eq!(repo.git(&["rev-parse", "refs/fair/design/main"]), main);
    assert_eq!(job_design(&repo), design);
    drop(host);
    // The job's design branch is held, and it goes with the move of the mains, so none of them moves.
    fair_os::Disk::remove_file(&lock).unwrap();
    let held = repo.path().join(format!(".git/{design}.lock"));
    common::write(&held, "");
    drop(repo.start(&backend));
    assert_eq!(repo.git(&["rev-parse", "refs/fair/design/main"]), main);
    assert_eq!(job_design(&repo), design);
    // With the branch free, a restart moves the mains and ends the job.
    fair_os::Disk::remove_file(&held).unwrap();
    drop(repo.start(&backend));
    let merged = repo.git(&["log", "-1", "--format=%B", "refs/fair/design/main"]);
    assert!(
        merged.ends_with(&format!("Fair-Code: {squash}")),
        "{merged}"
    );
    assert_eq!(repo.git(&["rev-parse", "refs/fair/code/main"]), carried);
    assert_eq!(job_design(&repo), "");
}

#[test]
fn a_saved_finish_refused_over_a_later_design_commit_leaves_the_host_up_for_the_next_finish() {
    let (repo, backend, host, _) = tooled_second_change("tooledlaterdesign");
    let tree = repo.git(&["rev-parse", "job1^{tree}"]);
    let squash = repo.git(&["commit-tree", &tree, "-p", "main", "-m", "Squash"]);
    repo.git(&["update-ref", "refs/heads/main", &squash]);
    let main = repo.git(&["rev-parse", "refs/fair/design/main"]);
    let design = job_design(&repo);
    // The finish decides its merge and cannot apply it, and the job's design gains a commit before a restart does.
    let lock = repo.path().join(".git/refs/fair/design/main.lock");
    common::write(&lock, "");
    assert!(host.finish(common::MERGE).is_err());
    drop(host);
    fair_os::Disk::remove_file(&lock).unwrap();
    let tree = repo.git(&["rev-parse", &format!("{design}^{{tree}}")]);
    let later = repo.git(&["commit-tree", &tree, "-p", &design, "-m", "Later design"]);
    repo.git(&["update-ref", &design, &later]);

    let host = repo.start(&backend);
    let (tell, ended) = std::sync::mpsc::channel();
    host.on_end(Box::new(move |finished| {
        let _ = tell.send(finished);
    }));
    let stuck = last_matching(&host, |f| {
        matches!(
            f,
            Fact::Faulted {
                op: HostOp::Finish,
                ..
            }
        )
    });
    let why = common::event_text(&stuck);
    assert!(
        why.contains("a commit made since the finish read it"),
        "{why}"
    );
    assert_eq!(repo.git(&["rev-parse", "refs/fair/design/main"]), main);
    assert_eq!(repo.git(&["rev-parse", &design]), later);
    assert_eq!(ended.try_recv(), Err(TryRecvError::Empty), "the host is up");

    host.finish(common::MERGE).unwrap();
    assert_eq!(ended.recv_timeout(common::BOUND), Ok(true));
    repo.git(&[
        "merge-base",
        "--is-ancestor",
        &later,
        "refs/fair/design/main",
    ]);
    assert_eq!(job_design(&repo), "");
}

#[test]
fn a_tooled_jobs_findings_stay_on_its_design_branch() {
    let repo = Repo::shared("toolfindings");
    repo.git(&["switch", "--quiet", "-c", "job1"]);
    repo.write_tooled(TOOLED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let code = repo.git(&["rev-parse", "job1"]);

    repo.write("design/notes.fair", DUP);
    host.poke();
    assert_eq!(host.status(calls::Status {}).findings.total, 1);
    assert_eq!(repo.git(&["rev-parse", "job1"]), code);
    let design = job_design(&repo);
    let files = repo.git(&["ls-tree", "-r", "--name-only", &design]);
    assert!(files.contains(".fair/findings"), "{files}");
    assert!(
        repo.read(".fair/findings")
            .contains("`dup` is declared twice")
    );
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
#[expect(clippy::too_many_lines, reason = "one story, each call a struct")]
fn a_tooled_job_keeps_its_design_local_and_finish_merges_it_after_a_squash() {
    let repo = Repo::shared("tooled");
    repo.git(&["switch", "--quiet", "-c", "job1"]);
    repo.write_tooled(TOOLED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    // The first start commits the local files as the design main, and git no longer sees them.
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", "refs/fair/design/main"]),
        "design/meta/ids.tsv\ndesign/meta/settings.toml\ndesign/notes/pub.fair\ndesign/root.fair"
    );
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    // The first carry imports the page the branch tracks, with no worker.
    host.poke();

    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    // The job branch commit holds only outputs, and the design commit names it.
    assert_eq!(
        repo.git(&["show", "--name-only", "--format=%s", "job1"]),
        "Update docs/notes.md\n\ndocs/notes.md"
    );
    let design = job_design(&repo);
    let message = repo.git(&["log", "-1", "--format=%B", &design]);
    assert!(message.starts_with("Carry design change c2"), "{message}");
    let job_head = repo.git(&["rev-parse", "job1"]);
    // The landed event names the view commit laying both commits together.
    let landed = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Landed { .. })));
    let Fact::Engine(Said::Landed { at, .. }) = landed.fact() else {
        panic!("expected landed event: {landed:?}");
    };
    let view = at.to_string();
    assert_eq!(repo.git(&["rev-parse", &format!("{view}^")]), job_head);
    assert!(
        repo.git(&["log", "-1", "--format=%B", &view])
            .contains(&design_head(&repo)),
        "{landed:?}"
    );
    assert!(
        message.contains(&format!("Fair-Code: {job_head}")),
        "{message}"
    );
    let files = repo.git(&["ls-tree", "-r", "--name-only", &design]);
    let guide = common::id_of(&repo.0, "notes_guide");
    assert_eq!(
        files,
        format!(
            ".fair/carry\n.fair/docs/{guide}/document/outline.md\ndesign/meta/ids.tsv\ndesign/meta/settings.toml\ndesign/meta/ties.tsv\ndesign/notes/pub.fair\ndesign/root.fair"
        )
    );
    assert_eq!(repo.read(PAGE), page("first\n"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    // Undo reverts what the change landed, and the design edit, its own commit, stays.
    repo.write("design/notes/pub.fair", &notes("notes3"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "second\n"),
        Taken::default()
    );
    assert_eq!(repo.read(PAGE), page("second\n"));
    host.undo(calls::Undo {
        change: common::from_text("c3"),
    })
    .unwrap();
    assert_eq!(repo.read(PAGE), page("first\n"));
    assert_eq!(repo.read("design/notes/pub.fair"), notes("notes3"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    let design = job_design(&repo);
    let subject = repo.git(&["log", "-1", "--format=%s", &design]);
    assert_eq!(subject, "Undo c3");
    let job_head = repo.git(&["rev-parse", "job1"]);

    // Finish waits for local edits no commit holds, and for the job's code on the default branch.
    repo.write("design/notes/pub.fair", &notes("notes4"));
    let held = host.finish(common::MERGE).unwrap_err().to_string();
    assert!(
        held.contains("design edits no commit holds:") && held.contains("`design/notes/pub.fair`"),
        "{held}"
    );
    repo.write("design/notes/pub.fair", &notes("notes3"));
    repo.write(
        ".fair/findings",
        "# fair-findings 1\ndesign/notes/pub.fair\tx:y\tdisagreement\tA row no commit holds.\t\n",
    );
    let held = host.finish(common::MERGE).unwrap_err().to_string();
    assert!(held.contains("no commit holds: `.fair/findings`"), "{held}");
    fair_os::Disk::remove_file(&repo.path().join(".fair/findings")).unwrap();
    assert!(matches!(
        host.finish(common::MERGE),
        Err(Error::Refused { .. })
    ));
    let tree = repo.git(&["rev-parse", "job1^{tree}"]);
    let squash = repo.git(&["commit-tree", &tree, "-p", "main", "-m", "Squash"]);
    repo.git(&["update-ref", "refs/heads/main", &squash]);
    let text = host.finish(common::MERGE).unwrap();
    assert!(design_merged(text.design.as_ref()), "{text:?}");
    let merged = repo.git(&["log", "-1", "--format=%B", "refs/fair/design/main"]);
    assert!(
        merged.ends_with(&format!("Fair-Code: {squash}")),
        "{merged}"
    );
    assert_eq!(repo.git(&["rev-parse", "refs/fair/code/main"]), job_head);
    assert_eq!(job_design(&repo), "");
    drop(host);
    a_second_tooled_job_starts_from_the_merged_design(&repo, &backend);
}

/// A second job starts from the merged design, and leaves another author's
/// commit on its branch as it is.
fn a_second_tooled_job_starts_from_the_merged_design(repo: &Repo, backend: &FakeBackend) {
    let job = Job(repo.path().with_extension("job2"));
    let dir = &job.0;
    worktree_add(repo, Some("job2"), dir, Some("main"));
    job.write("README.md", "Ann's notes.\n");
    common::git_in(dir, &["rm", "--quiet", PAGE]);
    common::git_in(dir, &["add", "README.md"]);
    common::git_in(
        dir,
        &[
            "-c",
            "user.name=Ann",
            "-c",
            "user.email=ann@example.com",
            "commit",
            "--quiet",
            "-m",
            "Ann's work",
        ],
    );
    let second = job.start(backend);
    assert_eq!(repo_file(&job.0, "design/notes/pub.fair"), notes("notes3"));
    assert_eq!(common::git_in(dir, &["status", "--porcelain"]), "");
    second.poke();
    assert_eq!(
        common::git_in(dir, &["log", "-1", "--format=%s"]),
        "Ann's work"
    );
}

/// A tooled root whose checks read the worker's files and write into a
/// local directory and into the outputs' directory, which the repository
/// does not ignore.
const TOOLED_CHECKED_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\ndeliver.check build { program = \"cp\", args = [\"-r\", \"docs\", \"layers\"] }\ndeliver.check log { program = \"sh\", args = [\"-c\", \"mkdir -p docs && cp design/root.fair docs/check.log\"] }\n";

#[test]
fn a_tooled_job_in_a_worktree_keeps_check_output_and_its_squash_out_and_leaves_the_main_checkouts_own_copy()
 {
    let repo = Repo::shared("tooledwt");
    // The fake runtime makes its worktrees in the main checkout, which a person's ignore rules keep out of status.
    common::write(repo.path().join(".git/info/exclude"), ".fake/\n");
    // The main checkout holds a copy of the design, as the user wrote it before the first job.
    repo.write_tooled(TOOLED_CHECKED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let job = Job::add(&repo, "job1");
    job.write("design/root.fair", TOOLED_CHECKED_ROOT);
    job.write(SETTINGS, TOOLED);
    job.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    let host = job.start(&backend);

    // The checks see the worker's files, and what they write never reaches its worktree.
    job.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    for (worker, _, _) in backend.launched() {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        for check in ["build", "log"] {
            let result = worker_check(&host, &worker, check_call(check));
            assert!(result.outcome().passed(), "{result:?}");
        }
        let workspace = workspace(&repo, &backend, &worker);
        assert!(!Disk::exists(&workspace.join("layers")));
        assert!(!Disk::exists(&workspace.join("docs/check.log")));
        assert_eq!(
            finish(&repo, &backend, &host, &worker, LINES),
            Taken::default()
        );
    }
    assert_eq!(
        repo.git(&["show", "--name-only", "--format=%s", "job1"]),
        "Update docs/notes.md\n\ndocs/notes.md"
    );
    let design = job_design(&repo);
    let files = repo.git(&["ls-tree", "-r", "--name-only", &design]);
    let guide = common::id_of(&repo.0, "notes_guide");
    assert_eq!(
        files,
        format!(
            ".fair/carry\n.fair/docs/{guide}/document/outline.md\ndesign/meta/ids.tsv\ndesign/meta/settings.toml\ndesign/meta/ties.tsv\ndesign/notes/pub.fair\ndesign/root.fair"
        )
    );
    assert_eq!(common::git_in(&job.0, &["status", "--porcelain"]), "");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    // Ann's pull request merges first, then the job's squash, made on the forge under another email.
    ann_commits(&repo, &[("README.md", "Ann's notes.\n")]);
    squash(&repo, "job1", &[]);
    // The main checkout's copy is the user's own, which git access never laid, so the job's design leaves it as they wrote it.
    repo.write(
        "design/root.fair",
        &format!("{TOOLED_CHECKED_ROOT}const mine: int = 1\n"),
    );
    let ids = repo.path().join("design/meta/ids.tsv");
    let table = common::text_of(&ids);
    let text = host.finish(common::MERGE).unwrap();
    assert!(design_merged(text.design.as_ref()), "{text:?}");
    // Only the job's own checkout takes the design main, and the finish says the main checkout laid nothing.
    let [own, main] = text.design.as_ref().unwrap().follows.as_slice() else {
        panic!("{text:?}");
    };
    assert!(
        Plainly(own).to_string().ends_with("took the design main."),
        "{}",
        Plainly(own)
    );
    assert!(
        Plainly(main)
            .to_string()
            .contains("git access never laid a design there"),
        "{}",
        Plainly(main)
    );
    assert!(repo.read("design/root.fair").contains("const mine"));
    assert_eq!(common::text_of(&ids), table);
    assert_eq!(repo.read("design/notes/pub.fair"), notes("notes"));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    drop(host);

    // The next job imports neither Ann's README nor the squash, which the merged record describes.
    let next = Job(repo.path().with_extension("job2"));
    worktree_add(&repo, Some("job2"), &next.0, Some("main"));
    let second = next.start(&backend);
    second.poke();
    assert_eq!(second.status(calls::Status {}).slot.change, None);
    let merged = repo.git(&["rev-parse", "refs/fair/design/main"]);
    assert_eq!(design_head(&repo), merged);
    assert!(!repo_file(&next.0, ".fair/carry").contains("author:"));

    // Ann changes the first line before the job's squash, which merges around her change.
    next.write("design/notes/pub.fair", &notes("notes3"));
    let launched = backend.launched().len();
    second.poke();
    for (worker, _, _) in backend.launched().split_off(launched) {
        second
            .brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        let last = LINES.replace("7\n", "seven\n");
        assert_eq!(
            finish(&repo, &backend, &second, &worker, &last),
            Taken::default()
        );
    }
    let ann = LINES.replace("1\n", "one\n");
    ann_commits(&repo, &[(PAGE, page(&ann).as_str())]);
    let both = ann.replace("7\n", "seven\n");
    squash(&repo, "job2", &[(PAGE, page(&both).as_str())]);
    second.finish(common::MERGE).unwrap();
}

/// A root whose checks run git and read an ignored file.
const GIT_CHECKED_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\ndeliver.check status { program = \"git\", args = [\"status\", \"--porcelain\", \"--untracked-files=all\"] }\ndeliver.check env { program = \"cat\", args = [\".env\"] }\n";

#[test]
fn checks_a_root_gains_after_start_run_git_on_the_workers_files_and_read_its_included_files() {
    let repo = Repo::shared("gitcheck");
    // The page is new, so a worker writes it rather than an import keeping it.
    repo.git(&["rm", "--quiet", PAGE]);
    repo.write(".gitignore", ".env\n");
    repo.write(".worktreeinclude", ".env\n");
    repo.git(&["add", ".gitignore", ".worktreeinclude"]);
    repo.git(&["commit", "--quiet", "-m", "Ignore .env"]);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);

    // The root is untracked at start, so the host takes its checks from the change.
    repo.write("design/root.fair", GIT_CHECKED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let launched = backend.launched();
    assert_ne!(launched.len(), 0);
    for (worker, _, _) in launched {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        let workspace = workspace(&repo, &backend, &worker);
        // Claude Code copies the files .worktreeinclude names into each worktree.
        common::write(workspace.join(".env"), "KEY=1\n");
        common::write_page(&workspace, LINES);
        let status = common::git_in(
            &workspace,
            &["status", "--porcelain", "--untracked-files=all"],
        );
        assert_ne!(status, "");
        let result = worker_check(&host, &worker, check_call("status"));
        assert!(
            result.outcome().passed() && excerpt(&result) == status,
            "{result:?} against {status}"
        );
        let result = worker_check(&host, &worker, check_call("env"));
        assert!(
            result.outcome().passed() && excerpt(&result) == "KEY=1",
            "{result:?}"
        );
        assert_eq!(host.done(&worker, "finished").unwrap(), Taken::default());
    }
}

#[test]
fn checks_of_two_worktrees_take_one_check_checkout_in_turn_and_finish_removes_the_pool() {
    let repo = Repo::shared("checkpool");
    repo.git(&["rm", "--quiet", PAGE]);
    repo.git(&["commit", "--quiet", "-m", "No page"]);
    let git_dir = PathBuf::from(repo.git(&["rev-parse", "--absolute-git-dir"]));
    let backend = FakeBackend::new();
    let host = repo.start(&backend);

    repo.write(
        "design/root.fair",
        &format!("{ROOT}deliver.check `where` {{ program = \"pwd\", args = [] }}\n"),
    );
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.poke();
    let (worker, _, _) = backend.launched().remove(0);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    // A worker's worktree and then the job's checkout are checked in the same slot.
    let pool = git_dir.join("fair-check-pool");
    for asks in [Some(&worker), None] {
        let result = if let Some(worker) = asks {
            worker_check(&host, worker, check_call("where"))
        } else {
            let reply = host.check(&Caller::default(), check_call("where")).unwrap();
            check_result_from_wire(&common::wire(&reply))
                .unwrap_or_else(|| panic!("expected Ran for person caller: {reply:?}"))
        };
        assert!(
            result.outcome().passed() && Path::new(&excerpt(&result)) == pool.join("0"),
            "{result:?}"
        );
    }
    host.finish(common::MERGE).unwrap();
    assert!(!Disk::exists(&pool));
}

/// A line that arrives after `done` costs the worker one refused call.
#[test]
fn a_worker_that_holds_no_task_is_refused_a_check() {
    let repo = Repo::new("notaskcheck");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, LINES),
        Taken::default()
    );
    let reply = host.check(&Caller::worker(&worker), check_call("design"));
    assert!(matches!(reply, Err(Error::Refused { .. })), "{reply:?}");
}

#[test]
fn a_workers_design_check_reads_the_design_and_code_in_its_workspace() {
    let repo = Repo::new("designcheck");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write(dir.join(SETTINGS), "idle = 3\n");
    let result = worker_check(&host, &worker, check_call("design"));
    assert!(
        result.outcome().failed()
            && excerpt(&result).contains("`design/meta/settings.toml`:1")
            && excerpt(&result).contains("idle"),
        "{result:?}"
    );
    fair_os::Disk::remove_file(&dir.join(SETTINGS)).unwrap();
    // The tie and the test it names exist only in the workspace.
    common::write_design(
        &dir,
        "design/root.fair",
        &format!("{ROOT}via deliver.code {{ path = \"../app\" }}\n"),
    );
    let rule = "# fair\nconst kept_limit: int = 1\nrule kept must then kept_limit > 0\n";
    common::write_design(&dir, "design/kept.fair", rule);
    let id = common::id_of(&dir, "kept");
    let app = common::deliverable_id(&dir);
    let row = format!("# fair-ties 1\n{id}\t{app}:tests/kept.rs\tkept\ttests\tworker\n");
    common::write(dir.join("design/meta/ties.tsv"), &row);
    fair_os::Disk::make_dir(&dir.join("app/tests")).unwrap();
    common::write(dir.join("app/Cargo.toml"), "[package]\nname = \"app\"\n");
    common::write(dir.join("app/tests/kept.rs"), "#[test]\nfn kept() {}\n");
    let result = worker_check(&host, &worker, check_call("design"));
    assert!(result.outcome().passed(), "{result:?}");
}

/// The doc line of a second document, `door_guide`, which covers the folder `door`.
const DOOR_DOC: &str = "deliver.page door_guide { path = \"../docs/door.md\", reach = internals, polish = false, covers = { door } }\n";

/// A folder `name` of more nodes than half a document tile holds, so each
/// page that covers one is a tile of its own.
fn many(name: &str) -> String {
    let mut text = "# fair\n".to_owned();
    for i in 0..1100 {
        let _ = writeln!(text, "enum {name}_{i} = a");
    }
    text
}

/// Writes the page `brief` names in `dir`, the notes page or the door page,
/// with `text` as its prose, and submits the task under way.
fn submit_named(host: &Host, dir: &Path, brief: &str, text: &str) {
    if brief.contains("in `docs/door.md`") {
        fair_os::Disk::make_dir(&dir.join("docs")).unwrap();
        common::write(
            dir.join("docs/door.md"),
            &format!("# Door\n\n## Door\n\n{text}"),
        );
        return submit(host);
    }
    submit_in(host, dir, text);
}

/// Writes the page in `dir` and submits the task under way.
fn submit_in(host: &Host, dir: &Path, text: &str) {
    common::write_page(dir, text);
    submit(host);
}

/// Submits the task under way and waits for the owner's drain so any land finishes before the caller reads state or drops the host.
fn submit(host: &Host) {
    host.submit(
        &Caller::default(),
        calls::Submit {
            summary: sent("finished"),
            ..calls::Submit::default()
        },
    )
    .unwrap();
    host.drained();
}

/// The task and workspace a step gives, past any reading, which it returns.
fn task(host: &Host) -> (TaskId, PathBuf, String) {
    loop {
        match host.step(calls::Step {}).unwrap().next {
            NextStep::Task { task: None, .. } => {
                let notes = ("design/notes/pub.fair", EditKind::Instructions);
                host.reading(
                    &Caller::default(),
                    calls::Reading {
                        given: common::reading("The test's edit.", &[notes]),
                    },
                )
                .unwrap();
            }
            NextStep::Task {
                task: Some(task),
                workspace,
                brief,
            } => return (task, workspace, common::heard(&brief)),
            other => panic!("expected a task, got {other:?}"),
        }
    }
}

#[test]
fn settled_does_not_fire_while_a_commit_is_unread() {
    let repo = Repo::new("settleunread");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let settled = |host: &TestHost| {
        let events = host.events(calls::Events { since: None });
        events
            .iter()
            .filter(|e| matches!(e.fact(), Fact::Engine(Said::Settled(_))))
            .count()
    };

    // A commit that arrives while the change runs waits behind it.
    repo.write("README.md", "Notes.\n");
    repo.git(&["add", "README.md"]);
    repo.git(&["commit", "--quiet", "-m", "Notes"]);
    assert_eq!(host.status(calls::Status {}).slot.stands, JobStands::Queued);
    // The watcher sees the commit.
    host.arc().poke();
    let before = settled(&host);

    // The land closes the change and the reader takes the commit, so nothing settles.
    write_outputs(&repo, &backend, &worker, "first\n");
    let taken = common::taken(&*host.arc(), &worker, || {
        let done = finished_call(&host.arc(), &worker);
        host.drained();
        done
    });
    assert_eq!(taken.unwrap(), Taken::default());
    assert!(matches!(
        last_matching(&host, |f| matches!(f, Fact::Engine(Said::Landed { .. }))).fact(),
        Fact::Engine(Said::Landed { change: Some(c), .. }) if c.spelled() == "c1"
    ));
    // The commit touches nothing the job carries, so its read leaves nothing to do, and the job settles once, at the tip.
    host.read();
    assert_eq!(settled(&host), before + 1);
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    let head = repo.git(&["rev-parse", "HEAD"]);
    let event = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Settled(_))));
    assert!(
        common::event_text(&event).contains(&head[..10]),
        "{event:?}"
    );
}

/// Finishes each change that runs, writing `text` as the page.
fn drain(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) {
    while let Some(worker) = task_worker(host) {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        let _ = finish(repo, backend, host, &worker, text);
    }
}

/// The ids of the open rows.
fn open_rows(host: &TestHost) -> Vec<RowId> {
    host.rows(0).rows.into_iter().map(|row| row.id()).collect()
}

// The open rows are what a person reads of a job's faults, so they must outlive the job and close once fixed.
#[test]
fn a_finding_outlives_its_job_and_a_merge_that_fixes_it_closes_it() {
    let repo = Repo::new("outlives");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    repo.write("design/notes/faults.fair", DUP);
    host.poke();
    drain(&repo, &backend, &host, "second\n");
    let open = open_rows(&host);
    assert_ne!(open, Vec::new());
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = repo.start(&backend);
    host.poke();
    assert_eq!(open_rows(&host), open);

    repo.git(&["switch", "--quiet", "-c", "fix"]);
    repo.write("design/notes/faults.fair", NOTES_OK);
    repo.git(&["add", "--all", "design"]);
    repo.git(&["commit", "--quiet", "-m", "Fix the notes"]);
    repo.git(&["switch", "--quiet", "fair/scratch"]);
    repo.git(&["merge", "--quiet", "--no-ff", "--no-edit", "fix"]);
    host.look();
    drain(&repo, &backend, &host, "third\n");
    let still = open_rows(&host);
    assert!(still.iter().all(|row| !open.contains(row)), "{still:?}");
}

// A rows file a person left unreadable must not lose the rows the job opens.
#[test]
fn a_row_the_file_cannot_take_waits_and_lands_once_the_file_reads() {
    let repo = Repo::new("waits");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    repo.write(".fair/findings", "<<<<<<< HEAD\n");
    common::commit_all(repo.path());
    host.poke();
    repo.write("design/notes/faults.fair", DUP);
    host.poke();
    drain(&repo, &backend, &host, "second\n");

    repo.write(".fair/findings", "");
    common::commit_all(repo.path());
    host.poke();
    drain(&repo, &backend, &host, "second\n");
    assert_ne!(open_rows(&host), Vec::new());
    assert!(repo.read(".fair/findings").contains("check:"));
}

#[test]
fn a_commit_during_the_settle_checks_drops_the_event() {
    let repo = Repo::with(
        "settlecheck",
        "main",
        "design/root.fair",
        "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\ndeliver.check held { program = \"sh\", args = [\"held.sh\"] }\n",
    );
    // A run holds while the test holds the lock, and passes at once after.
    let lock = repo.path().join(".git/held.lock");
    let holding = FileLock::take(&lock, std::time::Duration::ZERO)
        .unwrap()
        .unwrap();
    repo.write(
        "held.sh",
        &format!(
            "python3 -c 'import fcntl, sys; f = open(sys.argv[1], \"r+\"); fcntl.flock(f, fcntl.LOCK_EX)' '{}'\n",
            lock.display()
        ),
    );
    common::commit_all(repo.path());
    let backend = FakeBackend::new();
    let host = started_in(repo.path(), &backend);
    let feed = host.feed(&Caller::default());

    // A look that waited for the settle would wait on the held check.
    host.arc().poke();
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Checking
    );
    repo.write("design/notes/pub.fair", &notes("notes"));
    repo.git(&["add", "design"]);
    repo.git(&["commit", "--quiet", "-m", "Notes"]);
    assert_eq!(host.status(calls::Status {}).slot.stands, JobStands::Queued);
    // The watcher sees the commit while the checks run.
    host.arc().poke();

    drop(holding);

    // The first event is about the tip after the commit carries, never the one the held check ran on.
    host.look();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    let event = settled_on_feed(&host, &feed);
    let head = repo.git(&["rev-parse", "HEAD"]);
    let Fact::Engine(Said::Settled(tip)) = event.fact() else {
        panic!("expected clean settle, got {event:?}");
    };
    assert_eq!(common::wire(tip), head.as_str());
    let events = host.events(calls::Events { since: None });
    let settled = events.iter().filter(|e| {
        matches!(
            e.fact(),
            Fact::Engine(Said::Settled(_) | Said::ChecksFailed { .. })
        )
    });
    assert_eq!(settled.count(), 1, "{events:?}");
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
}

#[test]
fn a_session_steps_through_every_task_in_one_worktree_until_settled() {
    let repo = Repo::new("insession");
    let backend = FakeBackend::new();
    let host = common::in_session(repo.path(), backend.index()).unwrap();
    assert_eq!(
        host.step(calls::Step {}).unwrap().next,
        NextStep::Stands {
            stands: JobStands::Settled,
            asked: None,
        }
    );

    // Each page is its own tile, so the change has two tasks, which the session does in turn.
    repo.write("design/root.fair", &format!("{ROOT}{DOOR_DOC}"));
    repo.write("design/notes/pub.fair", &many("notes"));
    repo.write("design/door/pub.fair", &many("door"));
    common::commit_all(repo.path());
    let (first, dir, brief) = task(&host);
    assert!(
        first.to_string().starts_with('t') && brief.contains("was reset"),
        "{first}: {brief}"
    );
    assert!(brief.contains("The test's edit."), "{brief}");
    // A step while the task is under way gives the same task and keeps its work.
    common::write(dir.join("kept.txt"), "kept");
    assert_eq!(task(&host).0, first);
    assert!(Disk::exists(&dir.join("kept.txt")));
    fair_os::Disk::remove_file(&dir.join("kept.txt")).unwrap();
    submit_named(&host, &dir, &brief, "first\n");
    // The next task takes no submit before a step briefs it.
    assert!(matches!(
        host.submit(
            &Caller::default(),
            calls::Submit {
                summary: sent("finished"),
                ..calls::Submit::default()
            },
        ),
        Err(Error::Refused { .. })
    ));
    let (second, again, brief) = task(&host);
    assert!(
        second.to_string().starts_with('t') && second != first,
        "{second}"
    );
    assert_eq!(again, dir);
    assert!(brief.contains("was reset"), "{brief}");
    submit_named(&host, &dir, &brief, "second\n");

    let step = host.step(calls::Step {}).unwrap();
    assert_eq!(
        step.next,
        NextStep::Stands {
            stands: JobStands::Settled,
            asked: None,
        }
    );
    assert!(
        step.events
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Settled(_))))
    );
    assert!(
        host.step(calls::Step {}).unwrap().events.is_empty(),
        "each event once"
    );
    let subject = repo.git(&["log", "--format=%s", "-1"]);
    assert_eq!(subject, "Carry design change c1");
    // One seat at a time, always in the same worktree, which finish removes.
    assert!(Disk::exists(&dir));
    host.finish(common::MERGE).unwrap();
    assert!(!Disk::exists(&dir));
}

#[test]
fn a_scoped_run_in_the_session_writes_its_output_again() {
    let repo = Repo::new("insessionrun");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    host.finish(common::MERGE).unwrap();
    drop(host);
    let host = common::in_session(repo.path(), backend.index()).unwrap();
    assert_eq!(
        host.run(
            &Caller::worker(&"a-person".parse::<SessionId>().unwrap()),
            calls::RunCarry {
                ask: common::ask(&format!(r#"{{"paths":[{PAGE:?}]}}"#)).unwrap(),
            }
        )
        .unwrap()
        .began()
        .spelled(),
        "c1"
    );
    let (task_id, dir, _) = task(&host);
    assert_eq!(task_id.to_string(), "t0");
    submit_in(&host, &dir, "root again\n");
    assert_eq!(
        host.step(calls::Step {}).unwrap().next,
        NextStep::Stands {
            stands: JobStands::Settled,
            asked: None,
        }
    );
    assert_eq!(repo.read(PAGE), page("root again\n"));
}

#[test]
fn a_host_with_background_workers_refuses_step() {
    let repo = Repo::new("nostep");
    let host = repo.start(&FakeBackend::new());
    assert!(matches!(
        host.step(calls::Step {}),
        Err(Error::Refused { .. })
    ));
    assert!(matches!(
        host.brief(&Caller::default(), calls::Brief {}),
        Err(Error::Refused { .. })
    ));
}

#[test]
fn a_restarted_session_job_reports_what_landed_after_the_last_step() {
    let repo = Repo::new("insessionrestart");
    let host = common::in_session(repo.path(), given()).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let (_, dir, _) = task(&host);
    // The change lands as the session submits its one task, before any step reports it.
    submit_in(&host, &dir, "first\n");
    drop(host);

    let host = common::in_session(repo.path(), given()).unwrap();
    let step = host.step(calls::Step {}).unwrap();
    assert_eq!(
        step.next,
        NextStep::Stands {
            stands: JobStands::Settled,
            asked: None,
        }
    );
    assert!(
        step.events
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Settled(_))))
    );
}

/// What the job tells the holder of the serving seat's task, a result sent back with what it lacks, reaches the serving session at its next step, once.
#[test]
fn a_serving_sessions_result_sent_back_is_told_at_its_next_step() {
    let repo = Repo::new("insessionsentback");
    let host = common::in_session(repo.path(), given()).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let (_, dir, _) = task(&host);
    common::write(dir.join("stray.txt"), "landed\n");
    submit_in(&host, &dir, "first\n");
    let first = host.step(calls::Step {}).unwrap().told;
    assert!(
        first.iter().any(|told| matches!(
            told,
            Told::Engine(Tell::Judged {
                verdict: Verdict::SentBack { .. },
                ..
            })
        ) && common::render_told(told).contains("stray.txt")),
        "{first:?}"
    );
    assert_eq!(host.step(calls::Step {}).unwrap().told, Vec::<Told>::new());
}

/// A decide and an undo settle the job twice with no step between, and the next
/// step still reports each event since the last one, once.
#[test]
fn a_step_reports_every_event_after_two_settled_events_since_the_last_step() {
    let repo = Repo::new("insessiontwosettled");
    let host = common::in_session(repo.path(), given()).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let (_, dir, _) = task(&host);
    submit_in(&host, &dir, "first\n");
    assert_eq!(
        host.step(calls::Step {}).unwrap().next,
        NextStep::Stands {
            stands: JobStands::Settled,
            asked: None,
        }
    );

    repo.write("design/notes/pub.fair", &notes("Edited."));
    common::commit_all(repo.path());
    let (_, dir, _) = task(&host);
    let stepped = host
        .events(calls::Events { since: None })
        .last()
        .unwrap()
        .id()
        .seq();
    submit_in(&host, &dir, "second\n");
    host.undo(calls::Undo {
        change: common::from_text("c2"),
    })
    .unwrap();
    host.resume(calls::Resume {});

    let step = host.step(calls::Step {}).unwrap();
    let settled = step
        .events
        .iter()
        .filter(|e| matches!(e.fact(), Fact::Engine(Said::Settled(_))));
    assert_eq!(settled.count(), 2, "{:?}", step.events);
    let seqs: Vec<u64> = step.events.iter().map(|e| e.id().seq()).collect();
    let newest = host
        .events(calls::Events { since: None })
        .last()
        .unwrap()
        .id()
        .seq();
    assert_eq!(seqs, (stepped + 1..=newest).collect::<Vec<u64>>());
    assert!(
        host.step(calls::Step {}).unwrap().events.is_empty(),
        "each event once"
    );
}

#[test]
fn a_seat_that_holds_a_task_raises_no_stuck_though_no_session_lists_it() {
    let repo = Repo::new("seatquiet");
    let host = common::in_session(repo.path(), given()).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let _ = task(&host);
    host.observe_workers().unwrap();
    host.observe_workers().unwrap();
    assert_eq!(stuck_events(&host).len(), 0);
}

#[test]
fn a_job_keeps_the_way_it_runs_its_tasks_until_it_finishes() {
    let refused = |started: Result<Arc<Host>, fair_host::Error>| {
        let crossed = started.map_err(Error::from);
        assert!(
            matches!(
                &crossed,
                Err(Error::Refused(fair_protocol::CallRefused::ModeRan(_)))
            ),
            "{:?}",
            crossed.err()
        );
    };
    // A job with background workers on record refuses to start in a session.
    let repo = Repo::new("nosession");
    let (host, _) = one_worker(&repo, &FakeBackend::new());
    drop(host);
    refused(common::in_session(repo.path(), given()));

    // A job with a seat on record refuses to start with background workers or in external mode.
    let repo = Repo::new("nobackground");
    let host = common::in_session(repo.path(), given()).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    task(&host);
    drop(host);
    let options = common::options(IndexSource::default(), false);
    refused(common::background(
        repo.path(),
        &FakeBackend::new(),
        options,
    ));
    let ext_options = common::options(IndexSource::default(), false);
    refused(common::external(repo.path(), ext_options));

    // A job started in external mode refuses to start with background workers or in a session.
    let repo = Repo::new("noexternal");
    let host =
        common::external(repo.path(), common::options(IndexSource::default(), false)).unwrap();
    // The commit below needs the checkout's index, which the first look may hold.
    host.poke();
    host.drained();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    host.poke();
    let _ = host
        .poll(calls::Poll {
            since: None,
            wait_secs: Some(1),
        })
        .unwrap();
    drop(host);
    refused(common::in_session(repo.path(), given()));
    refused(common::background(
        repo.path(),
        &FakeBackend::new(),
        common::options(IndexSource::default(), false),
    ));
}

/// A root whose one check fails on what the worker wrote.
const FAILING_ROOT: &str = "# fair\ndeliver.page notes_guide { path = \"../docs/notes.md\", reach = internals, polish = false, covers = { notes } }\ndeliver.check fixed { program = \"grep\", args = [\"-q\", \"fixed\", \"docs/notes.md\"] }\n";

#[test]
fn a_result_whose_check_fails_lands_and_settled_lists_it() {
    let repo = Repo::with("failingcheck", "main", "design/root.fair", FAILING_ROOT);
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    let feed = host.feed(&Caller::default());
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    assert_eq!(repo.read(PAGE), page("first\n"));

    settled_on_feed(&host, &feed);
    let event = last_matching(&host, |f| {
        matches!(f, Fact::Engine(Said::ChecksFailed { .. }))
    });
    let Fact::Engine(Said::ChecksFailed { failed, .. }) = event.fact() else {
        panic!("expected ChecksFailed, got {event:?}");
    };
    assert!(
        failed
            .iter()
            .any(|check| common::wire(&check.check()) == "fixed" && check.outcome().failed()),
        "{failed:?}"
    );
    assert!(
        common::event_text(&event).contains("fixed did not pass"),
        "{event:?}"
    );
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 1);
}

#[test]
fn a_check_that_fails_before_the_first_change_launches_no_supervisor() {
    let repo = Repo::with("failingfirst", "main", "design/root.fair", FAILING_ROOT);
    let backend = FakeBackend::new();
    let options = common::options(backend.index(), false);
    let host = TestHost::new(
        common::background(repo.path(), &backend, options).unwrap(),
        repo.path(),
    );
    let feed = host.feed(&Caller::default());
    host.poke();
    let settled = common::event_text(&settled_on_feed(&host, &feed));
    assert!(
        settled.contains("fixed") && settled.contains("did not pass"),
        "{settled}"
    );
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 0);
}

// An edit a worker cannot meet must still settle, with what the worker tried shown to a person.
#[test]
fn an_edit_a_worker_cannot_meet_reaches_settled_with_the_result_shown() {
    let repo = Repo::new("notice");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let report = |text: &str| {
        let report = Report::Open {
            targets: Vec::new(),
            at: PAGE.parse().unwrap(),
            kind: ReportKind::UNSATISFIABLE,
            text: non_blank(text),
            suggested: sent("Drop the name."),
        };
        host.arc()
            .finding(&Caller::worker(&worker), calls::Finding { report })
    };
    report("A first try.").unwrap();
    report("Tried an empty page, which fails the design.").unwrap();
    // A design edit's carry backs no hand edit of a person's, so its row asks the person nothing.
    host.arc().drained();
    let open = host.status(calls::Status {}).open;
    assert!(open.is_empty(), "{open:?}");
    finish(&repo, &backend, &host, &worker, "first\n");
    host.read();

    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    let rows = host.rows(0).rows;
    let row = (rows.iter())
        .find(|row| row.kind().to_string() == "unsatisfiable")
        .unwrap_or_else(|| panic!("{rows:?}"));
    assert_eq!(
        Plainly(row.text()).to_string(),
        "A first try. Tried an empty page, which fails the design."
    );
    assert_eq!(Plainly(row.suggested()).to_string(), "Drop the name.");
}

// Nothing else reads the log's bytes or a settled event whose tip is gone.
#[test]
fn a_settled_event_saves_no_rows_and_a_lost_tip_shows_none() {
    let repo = Repo::new("losttip");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    host.read();
    let event = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Settled(_))));
    let shown = host.event_shown(&event.id().to_string());
    let Fact::Engine(Said::Settled(tip)) = shown.fact() else {
        panic!("expected Settled, got {shown:?}");
    };
    let tip = common::wire(tip);
    let log = RuntimeDir::of(repo.path()).path().join("events.jsonl");
    let saved = common::text_of(&log).unwrap();
    assert!(!saved.contains("\"findings\""), "{saved}");

    // A tip that is gone still shows, by its token.
    drop(host);
    let lost = "a".repeat(40);
    common::write(&log, &saved.replace(&tip, &lost));
    let host = repo.start(&backend);
    let shown = host.event_shown(&event.id().to_string());
    let Fact::Engine(Said::Settled(tip)) = shown.fact() else {
        panic!("expected Settled, got {shown:?}");
    };
    assert_eq!(common::wire(tip), lost.as_str());
}

/// A design whose one step may break its one rule, which is only a step warning.
const STEP_WARNING: &str = "# fair\nenum power = off | `on`\nenum press = flip\nrecord lamp { power: power, lit: bool }\nmachine lamps over lamp.power on press initial off otherwise refuse\n  off on flip → `on`\n  `on` on flip → off\n  rule lit_when_on should when power = `on` then lit\n";

#[test]
fn a_step_warning_fails_the_settle_and_its_row_lands_once() {
    let repo = Repo::with("stepwarning", "main", "design/root.fair", ROOT);
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes.fair", STEP_WARNING);
    host.poke();
    for (worker, _, _) in backend.launched() {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        finish(&repo, &backend, &host, &worker, "first\n");
    }
    host.poke();

    let event = last_matching(&host, |f| {
        matches!(f, Fact::Engine(Said::ChecksFailed { .. }))
    });
    let Fact::Engine(Said::ChecksFailed { failed, .. }) = event.fact() else {
        panic!("expected ChecksFailed, got {event:?}");
    };
    let design = &failed[0];
    assert_eq!(common::wire(&design.check()), "design");
    // A warning fails the design check.
    assert!(design.outcome().failed());
    let summary = common::event_text(&event);
    assert!(summary.contains("design did not pass"), "{summary}");
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 0);

    let head = repo.git(&["rev-parse", "HEAD"]);
    host.poke();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    let rows = repo.read(".fair/findings");
    assert_eq!(rows.matches("warning[steps.breaks]").count(), 1, "{rows}");
    assert_eq!(
        last_matching(&host, |f| {
            matches!(f, Fact::Engine(Said::ChecksFailed { .. }))
        })
        .id(),
        event.id()
    );
}

/// A reported row on a design node reaches a later task that carries a change
/// of the node, and that task's worker closes it with its land.
#[test]
fn a_carry_lists_a_reported_row_on_a_node_it_changes_and_its_worker_closes_it() {
    let repo = Repo::new("closerow");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/note.fair", &note("Zero."));
    let id = common::id_of(repo.path(), "note");
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let report = |worker: &SessionId, report: Report<RowId>| {
        host.arc()
            .finding(&Caller::worker(worker), calls::Finding { report })
    };
    let open = |at: &str, text: &str| Report::Open {
        targets: Vec::new(),
        at: at.parse().unwrap(),
        kind: ReportKind::DISAGREEMENT,
        text: non_blank(text),
        suggested: fair_base::SentWords::default(),
    };
    let said = "The note says too little.";
    report(&worker, open("note", said)).unwrap();
    report(&worker, open(PAGE, "The page is short.")).unwrap();
    finish(&repo, &backend, &host, &worker, "Zero.\n");
    assert!(repo.read(".fair/findings").contains(said));

    repo.write("design/notes/note.fair", &note("One."));
    host.poke();
    let worker = backend.launched().last().unwrap().0.clone();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    let key = format!("^{id} reported:disagreement");
    assert!(brief.contains(&format!("- row `{key}`: {said}")), "{brief}");
    let close = |key: &str| {
        report(
            &worker,
            Report::Close {
                key: common::from_text(key),
                reason: non_blank("The note now says enough."),
            },
        )
    };
    close(&key).unwrap();
    assert!(repo.read(".fair/findings").contains(said));

    finish(&repo, &backend, &host, &worker, "One.\n");
    assert!(!repo.read(".fair/findings").contains(said));
    // The page's row stays open, listed apart as outdated since the change rewrote the page, beside the design check's own rows.
    let page = host.rows(0);
    assert!(
        (page.rows.iter()).all(|row| row.id().to_string().contains(" check:")),
        "{:?}",
        page.rows
    );
    let rows = page.outdated;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].at().to_string(), PAGE);
}

#[test]
fn a_result_outside_its_grant_is_sent_back_until_the_stray_file_goes() {
    let repo = Repo::new("outsidegrant");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write(dir.join("stray.txt"), "landed\n");
    write_outputs(&repo, &backend, &worker, "first\n");
    let refused = host.done(&worker, "finished").unwrap_err().to_string();
    assert!(refused.contains("stray.txt"), "{refused}");
    assert!(!Disk::exists(&repo.path().join("stray.txt")));
    assert_eq!(repo.git(&["ls-files", "docs"]), "");

    fair_os::Disk::remove_file(&dir.join("stray.txt")).unwrap();
    assert_eq!(host.done(&worker, "finished").unwrap(), Taken::default());
    assert_eq!(repo.read(PAGE), page("first\n"));
}

/// Submits the task under way and gives the hand-back it took with what the feed told by the time the engine judged it.
fn hand_again(host: &TestHost, worker: &SessionId) -> (fair_carry::HandBack, Vec<Told>) {
    let mut handed = None;
    let heard = common::told(&*host.arc(), worker, || {
        let of = finished_call(&host.arc(), worker)?;
        host.drained();
        handed = Some(of);
        Ok(())
    })
    .unwrap();
    (handed.unwrap(), heard)
}

#[test]
fn a_worker_hears_each_verdict_with_its_hand_back_and_a_refusal_told_in_its_turn_is_not_sent_back_again()
 {
    let repo = Repo::new("handbacks");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    let caller = Caller::worker(&worker);
    host.brief(&caller, calls::Brief {}).unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write(dir.join("stray.txt"), "landed\n");
    write_outputs(&repo, &backend, &worker, "first\n");
    let (first, heard) = hand_again(&host, &worker);
    assert_eq!(first.to_string(), "1");
    let refusal = heard.last().cloned().unwrap();
    let said = common::render_told(&refusal);
    assert!(
        said.starts_with("Submit 1: sent back") && said.contains("stray.txt"),
        "{said}"
    );
    // The refusal was told in the turn that handed back, so that turn's end says nothing and the feed's line wakes the next turn: it is not told that nothing was submitted, nor stalled.
    assert_eq!(host.turn_ends(&caller, calls::TurnEnds {}), None);
    assert_eq!(stuck_events(&host).len(), 0);

    fair_os::Disk::remove_file(&dir.join("stray.txt")).unwrap();
    let (second, heard) = hand_again(&host, &worker);
    assert_eq!(second.to_string(), "2");
    assert_eq!(
        heard.last(),
        Some(&Told::Engine(Tell::Judged {
            of: second,
            verdict: Verdict::Holds { advice: Vec::new() },
        }))
    );
}

#[test]
fn a_question_closes_when_its_asking_task_is_accepted_and_no_question_follows() {
    let repo = Repo::new("askclosed");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    let caller = Caller::worker(&worker);
    host.brief(&caller, calls::Brief {}).unwrap();
    let question = host
        .ask(
            &caller,
            calls::Ask {
                question: sent("Which title?"),
            },
        )
        .unwrap();
    assert!(host.status(calls::Status {}).open.contains(&question));
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "first\n"),
        Taken::default()
    );
    assert!(!host.status(calls::Status {}).open.contains(&question));
    let late = host
        .ask(
            &caller,
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap_err();
    assert_eq!(
        late.to_string(),
        Error::from(CallRefused::Unheld).to_string()
    );
    assert_eq!(host.status(calls::Status {}).open, Vec::<EventId>::new());
}

#[test]
fn a_result_that_edits_the_design_is_sent_back_and_lands_once_undone() {
    let repo = Repo::new("designedit");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    write_outputs(&repo, &backend, &worker, "first\n");
    let dir = workspace(&repo, &backend, &worker);
    let design = dir.join("design/notes/pub.fair");
    let was = common::text_of(&design).unwrap();
    common::write(&design, "not compact\n");
    let refused = host.done(&worker, "first").unwrap_err().to_string();
    assert!(refused.contains("design/notes/pub.fair"), "{refused}");
    assert_eq!(repo.git(&["ls-files", "docs"]), "");
    assert_eq!(stuck_events(&host).len(), 0);

    common::write(&design, &was);
    assert_eq!(host.done(&worker, "fixed").unwrap(), Taken::default());
    assert_eq!(repo.read(PAGE), page("first\n"));
}

/// The text every worker writes in the first job: one number per line.
const LINES: &str = "1\n2\n3\n4\n5\n6\n7\n";

/// Squash-merges the outputs of `branch` onto the main checkout's branch,
/// as a forge does under the user's name and another email, with `merged`
/// as the files the merge wrote around other commits.
fn squash(repo: &Repo, branch: &str, merged: &[(&str, &str)]) {
    repo.git(&["checkout", branch, "--", "docs"]);
    for (path, text) in merged {
        repo.write(path, text);
        repo.git(&["add", path]);
    }
    repo.git(&[
        "-c",
        "user.email=test@users.noreply.example.com",
        "commit",
        "--quiet",
        "-m",
        "Squash",
    ]);
}

/// The reader's worker and the brief it holds, once a reading began.
fn reader_brief(host: &TestHost) -> (SessionId, String) {
    // The reader launches as work of its own, after the look that began the reading.
    host.arc().drained();
    let reader = (host.status(calls::Status {}).reading).expect("a reader with a task");
    let brief = host
        .arc()
        .brief(&Caller::worker(&reader), calls::Brief {})
        .unwrap()
        .as_str();
    (reader, brief)
}

/// Commits what the test wrote, with no look at it yet.
fn commit(repo: &Repo, message: &str) -> String {
    repo.git(&["add", "--all"]);
    repo.git(&["commit", "--quiet", "-m", message]);
    repo.git(&["rev-parse", "HEAD"])
}

#[test]
fn a_commit_is_read_and_an_uncommitted_file_is_not() {
    let repo = Repo::new("pickup");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    host.arc().poke();
    assert!(
        backend.readers().is_empty(),
        "an uncommitted file is nothing"
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    let edit = commit(&repo, "Name the notes");
    assert_eq!(unread(&host), std::slice::from_ref(&edit));
    host.arc().poke();
    host.arc().drained();
    assert_eq!(backend.readers().len(), 1);
    assert!(backend.launched().is_empty(), "no plan before the reading");
    let words = tool_words(&backend.readers()[0].1);
    assert!(words.contains(&"reading"));
    assert!(!words.contains(&"check"));
    let (reader, brief) = reader_brief(&host);
    assert!(brief.contains(&format!("code:{edit} by Test")), "{brief}");
    assert!(brief.contains("Name the notes"), "{brief}");
    assert!(brief.contains("design/notes/pub.fair"), "{brief}");
    assert_eq!(unread(&host), Vec::<String>::new());

    host.arc()
        .reading(
            &Caller::worker(&reader),
            calls::Reading {
                given: common::reading(
                    "Notes get a name.",
                    &[("design/notes/pub.fair", EditKind::Instructions)],
                ),
            },
        )
        .unwrap();
    host.arc().drained();
    let worker = backend.launched()[0].0.clone();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("It means: Notes get a name."), "{brief}");
}

#[test]
fn a_look_that_ends_after_a_newer_one_was_handed_out_drops_and_the_newer_reads_every_commit() {
    let repo = Repo::new("lookorder");
    let backend = FakeBackend::new();
    let slow = SlowWork::holding(&[SlowKind::Read(fair_base::ReadKind::LOOK)]);
    let options = common::queued(backend.index(), false, slow.clone());
    let host = common::background(repo.path(), &backend, options).unwrap();
    host.drained();
    while slow.finish(SlowKind::Read(fair_base::ReadKind::LOOK)) {
        host.drained();
    }
    // A poke's reply waits on the look the test holds, so the test reads it later.
    let poke = || {
        let poked = host.poke_sent().unwrap();
        host.drained();
        poked
    };

    repo.write("design/notes/pub.fair", &notes("notes"));
    let first = commit(&repo, "Name the notes");
    let older = poke();
    assert_eq!(slow.waiting(), [SlowKind::Read(fair_base::ReadKind::LOOK)]);
    repo.write("design/notes/pub.fair", &notes("notes again"));
    let second = commit(&repo, "Name them again");
    let newer = poke();

    // The older look ends after the newer one was handed out.
    assert!(slow.finish(SlowKind::Read(fair_base::ReadKind::LOOK)));
    host.drained();
    older.recv().unwrap();
    assert!(
        backend.readers().is_empty(),
        "the replaced look's read drops"
    );
    assert_eq!(slow.waiting(), [SlowKind::Read(fair_base::ReadKind::LOOK)]);
    assert!(slow.finish(SlowKind::Read(fair_base::ReadKind::LOOK)));
    host.drained();
    newer.recv().unwrap();

    assert_eq!(backend.readers().len(), 1);
    let host = TestHost::new(host, repo.path());
    let (_, brief) = reader_brief(&host);
    assert!(brief.contains(&format!("code:{first}")), "{brief}");
    assert!(brief.contains(&format!("code:{second}")), "{brief}");
}

#[test]
fn origin_facts_reach_the_reader_and_a_merge_reads_as_here() {
    let repo = Repo::new("origins");
    let backend = FakeBackend::new();
    repo.write("shared.txt", "one\n");
    let start = commit(&repo, "Share a file");
    // Each side of the merge changes the file, and the merge resolves them.
    repo.git(&["switch", "--quiet", "-c", "upstream"]);
    ann_commits(&repo, &[("shared.txt", "ann\n")]);
    let ann = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["update-ref", "refs/remotes/origin/main", &ann]);
    repo.git(&["switch", "--quiet", "main"]);
    repo.write("local.txt", "unpushed\n");
    let unpushed = commit(&repo, "Unpushed");
    repo.git(&["switch", "--quiet", "-c", "job", &start]);
    let host = repo.start(&backend);
    repo.write("shared.txt", "mine\n");
    let mine = commit(&repo, "Mine");
    repo.git(&["merge", "--no-commit", "--quiet", "main"]);
    commit(&repo, "Take main");
    let mut merging = Command::new("git");
    merging
        .arg("-C")
        .arg(repo.path())
        .args(["merge", "--no-edit", &ann]);
    assert!(!common::ran(merging).succeeded(), "the merge conflicts");
    repo.write("shared.txt", "resolved\n");
    let merge = commit(&repo, "Merge upstream");

    host.arc().poke();
    let (reader, brief) = reader_brief(&host);
    let part = |commit: &str| {
        let (_, rest) = brief
            .split_once(&format!("code:{commit} by "))
            .unwrap_or_else(|| panic!("{commit} is not in {brief}"));
        rest.lines().next().unwrap().to_owned()
    };
    assert!(
        part(&ann).contains("origin's default branch reaches it"),
        "{brief}"
    );
    assert!(
        part(&unpushed).contains("only a local default branch reaches it"),
        "{brief}"
    );
    assert!(
        part(&mine).contains("no default branch reaches it"),
        "{brief}"
    );
    let merged = part(&merge);
    assert!(merged.contains("Merge upstream"), "{merged}");
    assert!(merged.contains("shared.txt"), "{merged}");
    host.arc()
        .reading(
            &Caller::worker(&reader),
            calls::Reading {
                given: common::reading("A merge.", &[("shared.txt", EditKind::TechnicalChange)]),
            },
        )
        .unwrap();
}

#[test]
fn an_override_recomputes_an_edit_whether_it_is_running_or_already_landed() {
    let repo = Repo::new("override");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let first = commit(&repo, "Name the notes");
    host.arc().poke();
    host.arc().drained();
    assert_eq!(backend.readers().len(), 1);

    // In a reading, the override stands in for the reader, and the change starts from it.
    host.override_reading(calls::Override {
        commit: None,
        reading: common::reading("A person says what it means.", &[]),
    })
    .unwrap();
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c1"
    );
    let worker = backend.launched()[0].0.clone();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("A person says what it means."), "{brief}");

    // In a run of tasks, it cancels the tasks and they start again from it.
    host.override_reading(calls::Override {
        commit: Some(common::from_text(&first)),
        reading: common::reading("It means something else.", &[]),
    })
    .unwrap();
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c2"
    );
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("It means something else."), "{brief}");
    assert!(!brief.contains("A person says what it means."), "{brief}");
    finish(&repo, &backend, &host, &worker, "first\n");
    let carried = common::text_of(repo.path().join(".fair/carry")).unwrap();

    // Landed, nothing reads as stale, and the edit still runs again with the override as its direction.
    assert!(
        host.status(calls::Status {}).slot.stale.is_empty(),
        "{:?}",
        host.status(calls::Status {}).slot.stale
    );
    let last_word = common::reading("It means a third thing.", &[]);
    host.override_reading(calls::Override {
        commit: Some(common::from_text(&first)),
        reading: last_word.clone(),
    })
    .unwrap();
    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c3"
    );
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("It means a third thing."), "{brief}");
    finish(&repo, &backend, &host, &worker, "third\n");
    assert_eq!(repo.read(PAGE), page("third\n"));
    assert_ne!(
        common::text_of(repo.path().join(".fair/carry")).unwrap(),
        carried
    );
    assert!(matches!(
        host.override_reading(calls::Override {
            commit: Some(common::from_text("HEAD~99")),
            reading: last_word,
        }),
        Err(err) if err.failure() == Failure::GIT || err.failure() == Failure::NOT_FOUND
    ));
    assert!(matches!(
        host.cancel(calls::Cancel {}),
        Err(Error::Refused { .. })
    ));
}

// A person's stated reading would otherwise be silently replaced by a reader's.
#[test]
#[ignore = "its cancel can reach the host before the poke's work settles"]
fn an_override_stands_through_a_later_set_aside_and_a_restart_until_its_commit_lands() {
    let repo = Repo::new("overridestays");
    let backend = FakeBackend::new();
    let host = landed_once(&repo, &backend);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    let edit = commit(&repo, "Rename the notes");
    host.arc().poke();
    host.arc().drained();
    host.override_reading(calls::Override {
        commit: None,
        reading: common::reading("A person says what it means.", &[]),
    })
    .unwrap();
    let worker = task_worker(&host).expect("a change runs");
    assert!(
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap()
            .as_str()
            .contains("A person says")
    );

    // A cancel over a person's commit sets the change aside, and the reader reads that commit alone.
    fair_os::Disk::remove_file(&repo.path().join(PAGE)).unwrap();
    let mine = commit(&repo, "Remove the notes by hand");
    host.arc().poke();
    host.cancel(calls::Cancel {}).unwrap();
    let (reader, brief) = reader_brief(&host);
    assert!(brief.contains(&format!("code:{mine}")), "{brief}");
    assert!(!brief.contains(&format!("code:{edit}")), "{brief}");

    drop(host);
    let host = repo.start(&backend);
    host.arc().poke();
    host.arc()
        .reading(
            &Caller::worker(&reader),
            calls::Reading {
                given: common::reading(
                    "The notes by hand.",
                    &[("design/notes/pub.fair", EditKind::Instructions)],
                ),
            },
        )
        .unwrap();
    host.arc().drained();
    let brief = host
        .brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap()
        .as_str();
    assert!(brief.contains("A person says"), "{brief}");

    // Once the edit lands, its override is gone.
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "second\n"),
        Taken::default()
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    drop(host);
    // A start writes the saved state whole, which holds no override once its commit landed.
    let host = repo.start(&backend);
    host.poke();
    drop(host);
    let saved = common::text_of(RuntimeDir::of(repo.path()).path().join("state.jsonl")).unwrap();
    assert!(!saved.contains("A person says"), "{saved}");
}

// A person's edit amended into a landed commit has no commit to read, so it would otherwise go unseen.
#[test]
fn an_edit_amended_into_a_landed_commit_raises_a_finding_and_run_carries_it() {
    let repo = Repo::new("amended");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");

    repo.write("design/notes/pub.fair", &notes("notes2"));
    repo.git(&["add", "design/notes/pub.fair", "design/meta/ids.tsv"]);
    repo.git(&["commit", "--quiet", "--amend", "--no-edit"]);
    host.poke();
    assert_eq!(backend.readers().len(), 1, "no commit to read");
    let found = last_matching(&host, |f| matches!(f, Fact::Engine(Said::Stale(_))));
    assert!(common::event_text(&found).contains(PAGE), "{found:?}");

    // It raises once per output.
    host.poke();
    assert_eq!(
        last_matching(&host, |f| matches!(f, Fact::Engine(Said::Stale(_)))).id(),
        found.id()
    );

    host.run(&[], &[PAGE.to_owned()], None).unwrap();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "second\n");
    assert_eq!(repo.read(PAGE), page("second\n"));
    assert!(
        host.status(calls::Status {}).slot.stale.is_empty(),
        "{:?}",
        host.status(calls::Status {}).slot.stale
    );
}

#[test]
fn commit_writes_local_files_to_the_design_branch_the_host_reads_them_and_native_refuses() {
    let repo = Repo::shared("localcommit");
    repo.git(&["switch", "--quiet", "-c", "job1"]);
    repo.write_tooled(TOOLED_ROOT);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    let options = common::options(backend.index(), false);
    let (served, _socket) = common::served(repo.path(), &backend, options);
    let host = TestHost::new(served, repo.path());
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.arc().poke();
    host.arc().drained();
    assert!(
        backend.readers().is_empty(),
        "git ignores the file, and the host too"
    );
    let code = repo.git(&["rev-parse", "HEAD"]);
    let before = design_head(&repo);

    let names = [
        fair_base::NamedPath::from(
            "design/notes/pub.fair"
                .parse::<fair_base::RepoPath>()
                .unwrap(),
        ),
        fair_base::NamedPath::from(
            "design/meta/ids.tsv"
                .parse::<fair_base::RepoPath>()
                .unwrap(),
        ),
    ];
    let committed = common::jobs(&FakeBackend::new())
        .commit(repo.path(), Some(&"Rename".parse().unwrap()), &names)
        .unwrap();
    let design = job_design(&repo);
    assert_eq!(
        committed.to_string(),
        format!("design:{}", design_head(&repo))
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), code, "no code moved");
    assert_eq!(repo.git(&["log", "-1", "--format=%s", &design]), "Rename");
    assert_eq!(repo.git(&["rev-parse", &format!("{design}~1")]), before);

    host.arc().poke();
    host.arc().drained();
    assert_eq!(backend.readers().len(), 1);
    let (_, brief) = reader_brief(&host);
    assert!(brief.contains("Rename"), "{brief}");
    assert!(brief.contains("design/notes/pub.fair"), "{brief}");

    let refused = common::jobs(&FakeBackend::new())
        .commit(repo.path(), None, &[])
        .map_err(Error::from);
    assert!(
        matches!(refused, Err(Error::Refused(_))),
        "nothing differs: {refused:?}"
    );

    let native = Repo::new("nativecommit");
    let options = common::options(IndexSource::default(), false);
    let _host = common::served(native.path(), &FakeBackend::new(), options);
    native.write("design/notes/pub.fair", &notes("notes"));
    let refused = common::jobs(&FakeBackend::new()).commit(native.path(), None, &[]);
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("git commit"), "{why}");
}

#[test]
fn a_landed_commit_names_its_cause_and_is_not_read_again() {
    let repo = Repo::new("cause");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    let edit = commit(&repo, "Name the notes");
    host.poke();
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");

    let message = repo.git(&["log", "-1", "--format=%B"]);
    assert!(message.starts_with("Carry design change c1"), "{message}");
    assert!(
        message.contains("Read as here, technical change: The test's edit."),
        "{message}"
    );
    assert!(
        message.contains(&format!("Fair-Cause: {edit}")),
        "{message}"
    );

    let tip = repo.git(&["rev-parse", "HEAD"]);
    host.look();
    assert_eq!(backend.readers().len(), 1, "one reading of the one edit");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_eq!(unread(&host), Vec::<String>::new());

    // Under a later commit, it still reads as the host's own: only the later commit is read.
    repo.write("design/notes/pub.fair", &notes("notes2"));
    let later = commit(&repo, "Rename the notes");
    repo.git(&["revert", "--no-edit", "HEAD"]);
    let unread = unread(&host);
    assert_eq!(unread.len(), 2, "{unread:?}");
    assert_eq!(unread[0], later);
    assert!(!unread.contains(&tip));
}

#[test]
fn a_reading_of_commits_that_cancel_out_names_no_kinds() {
    let repo = Repo::new("cancels");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    repo.git(&["revert", "--no-edit", "HEAD"]);
    host.arc().poke();
    let (reader, _) = reader_brief(&host);
    host.arc()
        .reading(
            &Caller::worker(&reader),
            calls::Reading {
                given: common::reading("Nothing changed in the end.", &[]),
            },
        )
        .unwrap();
    assert!(backend.launched().is_empty(), "nothing is left to carry");
}

#[test]
fn a_plan_does_not_start_while_a_commit_is_unread_and_it_builds_on_head() {
    let repo = Repo::new("order");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    host.arc().poke();
    let (reader, _) = reader_brief(&host);

    // A commit that arrives during the reading stays unread, and the finished reading is kept.
    repo.write("design/notes/pub.fair", &notes("notes2"));
    let later = commit(&repo, "Rename the notes");
    assert_eq!(unread(&host), std::slice::from_ref(&later));
    // The watcher sees the commit while the reader reads.
    host.arc().poke();
    host.arc()
        .reading(
            &Caller::worker(&reader),
            calls::Reading {
                given: common::reading(
                    "The first span.",
                    &[("design/notes/pub.fair", EditKind::Instructions)],
                ),
            },
        )
        .unwrap();
    host.arc().drained();
    assert!(backend.launched().is_empty(), "the next span is read first");
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    let (reader, brief) = reader_brief(&host);
    assert!(brief.contains(&later), "{brief}");
    host.arc()
        .reading(
            &Caller::worker(&reader),
            calls::Reading {
                given: common::reading(
                    "The second span.",
                    &[("design/notes/pub.fair", EditKind::Instructions)],
                ),
            },
        )
        .unwrap();
    host.arc().drained();

    assert_eq!(
        host.status(calls::Status {})
            .slot
            .change
            .as_ref()
            .unwrap()
            .id
            .spelled(),
        "c1"
    );
    let worker = backend.launched()[0].0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    finish(&repo, &backend, &host, &worker, "first\n");
    assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), later);
}

/// A reviewer's end call that closes the rows `closes` names, with their reasons.
fn reviewed_with(closes: &[(&str, &str)]) -> calls::Reviewed {
    calls::Reviewed {
        end: ReviewEnd {
            closes: closes
                .iter()
                .map(|(key, reason)| (common::from_text(key), non_blank(reason)))
                .collect(),
            ..ReviewEnd::default()
        },
    }
}

/// The supervisor's call for a review of the next range.
fn ask_next(host: &TestHost) -> ReviewReply {
    host.arc()
        .review(calls::Review {
            of: ReviewOf::Reviewer(ReviewRange::Next),
        })
        .unwrap()
}

/// The reviewer the supervisor's call for the next range launched.
fn launch_next(host: &TestHost) -> SessionId {
    match ask_next(host) {
        ReviewReply::Reviewer(Reviewing::Launched { reviewer, .. }) => reviewer,
        other => panic!("the call launched no reviewer: {other:?}"),
    }
}

/// The `from..tip` the newest reviewer's brief says it covers.
fn newest_range(host: &TestHost, backend: &FakeBackend) -> String {
    let reviewer = backend.reviewers().last().unwrap().0.clone();
    let brief = review_brief(host, &reviewer);
    format!("{}..{}", common::wire(&brief.from), common::wire(&brief.to))
}

/// The `notes` folder's one node, `note`, which says `text`.
fn note(text: &str) -> String {
    format!("# fair\nconst note: text = \"{text}\"\n")
}

/// Edits the design so that a change writes `text`, and lands it, which settles the job.
fn settle_on(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str) {
    settle_as(repo, backend, host, text, &JobStands::Settled);
}

/// As [`settle_on`], with the job standing as `stands` once the change lands.
fn settle_as(repo: &Repo, backend: &FakeBackend, host: &TestHost, text: &str, stands: &JobStands) {
    repo.write("design/notes/note.fair", &note(text));
    host.poke();
    let worker = backend.launched().last().unwrap().0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    write_outputs(repo, backend, &worker, &format!("{text}\n"));
    host.arc()
        .submit(
            &Caller::worker(&worker),
            calls::Submit {
                summary: sent("finished"),
                ..calls::Submit::default()
            },
        )
        .unwrap();
    host.drained();
    assert_eq!(host.status(calls::Status {}).slot.stands, *stands);
}

#[test]
fn a_job_whose_net_diff_holds_only_rows_gets_no_reviewer() {
    let repo = Repo::new("rows-only");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    repo.write(
        ".fair/findings",
        "# fair-findings 1\n^n\treported:major\tmajor\tA row.\t\t⟦sender sent⟧\n",
    );
    host.poke();
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    let asked = ask_next(&host);
    assert!(
        matches!(&asked, ReviewReply::Reviewer(Reviewing::Read { .. })),
        "{asked:?}"
    );
    assert_eq!(backend.reviewers().len(), 0);
}

#[test]
fn status_counts_the_open_rows_and_show_pages_them_to_a_stated_end() {
    let repo = Repo::new("rows-page");
    let backend = FakeBackend::new();
    let mut file =
        "# fair-findings 1\n^aaaaaaaa\treview:major\tmajor\tA major row.\t\t⟦sender sent⟧\nnot a row\n".to_owned();
    for i in 0..59 {
        writeln!(
            file,
            "^b00000{i:02}\treported:not-carried\tnot carried\tRow {i}.\t\t⟦sender sent⟧"
        )
        .unwrap();
    }
    repo.write(".fair/findings", &file);
    repo.git(&["add", ".fair/findings"]);
    repo.git(&["commit", "--quiet", "-m", "Note rows"]);
    let host = repo.start(&backend);
    host.poke();

    // A line that does not read is no row.
    let counts = host.status(calls::Status {}).findings;
    assert_eq!(counts.total, 60, "{counts:?}");
    let kind = |word: &str| {
        (counts.kinds.iter())
            .find(|(kind, _)| common::wire(*kind) == word)
            .map(|(_, n)| *n)
    };
    assert_eq!(kind("major"), Some(1), "{counts:?}");
    assert_eq!(kind("not carried"), Some(59), "{counts:?}");
    let major: Vec<String> = counts.major.iter().map(common::wire).collect();
    assert_eq!(major, ["^aaaaaaaa review:major"]);

    // Each page states the total, and the last names no next page.
    let mut rows = Vec::new();
    let mut next = Some(0);
    let mut pages = 0;
    while let Some(from) = next {
        let page = host.rows(from);
        assert_eq!(page.total, 60);
        rows.extend(page.rows);
        next = page.next;
        pages += 1;
    }
    assert_eq!(pages, 2);
    assert_eq!(rows.len(), 60);
    let past = host.rows(100);
    assert!(past.rows.is_empty() && past.next.is_none());
}

#[test]
fn a_reviewer_reads_the_rows_on_its_range_and_a_whole_review_reads_every_row() {
    let repo = Repo::new("review-input");
    let backend = FakeBackend::new();
    repo.write("design/notes/note.fair", &note("Zero."));
    let id = common::id_of(repo.path(), "note");
    let changed_node =
        format!("^{id}\treported:unsatisfiable\tunsatisfiable\tA changed node.\t\t⟦sender sent⟧\n");
    let on = [
        changed_node.as_str(),
        ".\treported:review-disagreement\tdisagreement\tA review's row on no place.\t\t⟦sender sent⟧\n",
        "design/notes/note.fair\treported:disagreement\tdisagreement\tA changed path.\t\t⟦sender sent⟧\n",
    ];
    let off = [
        "^aaaaaaaa\treported:disagreement\tdisagreement\tAnother anchor.\t\t⟦sender sent⟧\n",
        "elsewhere.rs\treported:disagreement\tdisagreement\tAnother path.\t\t⟦sender sent⟧\n",
    ];
    let on_ids = [
        format!("^{id} reported:unsatisfiable"),
        ". reported:review-disagreement".to_string(),
        "design/notes/note.fair reported:disagreement".to_string(),
    ];
    let off_ids = [
        "^aaaaaaaa reported:disagreement",
        "elsewhere.rs reported:disagreement",
    ];
    repo.write(
        ".fair/findings",
        &format!("# fair-findings 1\n{}{}", on.concat(), off.concat()),
    );
    let host = repo.start(&backend);
    settle_on(&repo, &backend, &host, "First.");
    ask_next(&host);

    // The reviewer reads each row on the range through its brief.
    let first_reviewer = backend.reviewers().last().unwrap().0.clone();
    let brief = review_brief(&host, &first_reviewer);
    let row_ids: Vec<String> = brief.rows.iter().map(|r| r.id().to_string()).collect();
    assert!(on_ids.iter().all(|id| row_ids.contains(id)), "{row_ids:?}");
    assert!(
        !off_ids.iter().any(|id| row_ids.iter().any(|r| r == id)),
        "{row_ids:?}"
    );
    let changed: Vec<String> = brief.changed.iter().map(|s| s.path.to_string()).collect();
    assert!(
        changed.iter().any(|p| p == "design/notes/note.fair"),
        "{changed:?}"
    );
    for left_out in [".fair/carry", ".fair/findings"] {
        assert!(!changed.iter().any(|p| p == left_out), "{changed:?}");
    }

    // A row it was not shown stays when the review ends.
    host.arc()
        .reviewed(&Caller::worker(&first_reviewer), reviewed_with(&[]))
        .unwrap();
    host.observe_workers().unwrap();
    assert!(
        off.iter()
            .all(|row| repo.read(".fair/findings").contains(row))
    );

    host.arc()
        .review(calls::Review {
            of: ReviewOf::Reviewer(ReviewRange::Between {
                from: None,
                to: None,
            }),
        })
        .unwrap();
    let second_reviewer = backend.reviewers().last().unwrap().0.clone();
    let all = review_brief(&host, &second_reviewer);
    let all_ids: Vec<String> = all.rows.iter().map(|r| r.id().to_string()).collect();
    assert!(on_ids.iter().all(|id| all_ids.contains(id)), "{all_ids:?}");
    assert!(
        off_ids.iter().all(|id| all_ids.iter().any(|r| r == id)),
        "{all_ids:?}"
    );
}

#[test]
fn one_reviewer_runs_at_a_time_and_each_next_range_starts_at_the_last_tip_a_finished_review_read() {
    let repo = Repo::new("one-reviewer");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let newest = || backend.reviewers().last().unwrap().0.clone();
    let head = || repo.git(&["rev-parse", "HEAD"]);

    // Settles during a review start no second reviewer, and status names the one that runs.
    settle_on(&repo, &backend, &host, "First.");
    let first_tip = head();
    ask_next(&host);
    settle_on(&repo, &backend, &host, "Second.");
    settle_on(&repo, &backend, &host, "Third.");
    host.observe_workers().unwrap();
    assert_eq!(backend.reviewers().len(), 1);
    let first = newest();
    assert_eq!(host.status(calls::Status {}).reviewer.unwrap().id, first);

    // A call for a review while one runs launches none and names the one that runs.
    let call = ask_next(&host);
    assert!(
        matches!(&call, ReviewReply::Reviewer(Reviewing::Running { reviewer, .. }) if *reviewer == first),
        "{call:?}"
    );
    assert_eq!(backend.reviewers().len(), 1);

    // Its end starts nothing, and the next call launches the next range.
    host.arc()
        .reviewed(&Caller::worker(&first), reviewed_with(&[]))
        .unwrap();
    host.observe_workers().unwrap();
    assert_eq!(backend.reviewers().len(), 1);
    ask_next(&host);
    assert_eq!(backend.reviewers().len(), 2);
    // The tips that settled during the first review fall in the second's range.
    let third_tip = head();
    assert_eq!(
        newest_range(&host, &backend),
        format!("{first_tip}..{third_tip}")
    );

    // A reviewer lost before its end leaves the last read tip, so the next range starts there again.
    let second = newest();
    settle_on(&repo, &backend, &host, "Fourth.");
    backend.set_state(&second, SessionState::Stopped);
    host.observe_workers().unwrap();
    assert_eq!(backend.reviewers().len(), 2);
    ask_next(&host);
    assert_eq!(backend.reviewers().len(), 3);
    assert_eq!(
        newest_range(&host, &backend),
        format!("{first_tip}..{}", head())
    );
}

#[test]
fn the_supervisor_reviews_a_chosen_range_or_the_whole_job_and_only_a_next_review_moves_the_next() {
    let repo = Repo::new("review-range");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let head = || repo.git(&["rev-parse", "HEAD"]);
    let finish_newest = || {
        let id = backend.reviewers().last().unwrap().0.clone();
        host.arc()
            .reviewed(&Caller::worker(&id), reviewed_with(&[]))
            .unwrap();
        host.observe_workers().unwrap();
    };
    settle_on(&repo, &backend, &host, "First.");
    ask_next(&host);
    let (fork, first) = (repo.git(&["merge-base", "HEAD", "main"]), head());
    finish_newest();

    // The whole job from its fork, though a review already read it all.
    let whole = ReviewRange::Between {
        from: None,
        to: None,
    };
    host.arc()
        .review(calls::Review {
            of: ReviewOf::Reviewer(whole.clone()),
        })
        .unwrap();
    assert_eq!(newest_range(&host, &backend), format!("{fork}..{first}"));
    finish_newest();

    // A chosen range, and the next review of the next range starts where the last one read.
    let chosen = ReviewRange::Between {
        from: Some(common::from_text(&fork)),
        to: Some(common::from_text(&first)),
    };
    host.arc()
        .review(calls::Review {
            of: ReviewOf::Reviewer(chosen.clone()),
        })
        .unwrap();
    assert_eq!(newest_range(&host, &backend), format!("{fork}..{first}"));
    finish_newest();
    settle_on(&repo, &backend, &host, "Second.");
    ask_next(&host);
    assert_eq!(
        newest_range(&host, &backend),
        format!("{first}..{}", head())
    );
}

#[test]
fn a_reviewer_closes_the_rows_it_names_with_a_reason_and_no_major_row() {
    let repo = Repo::new("review-rows");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let report = |reviewer: &SessionId, node: &str, kind, text: &str| {
        let row = Report::Open {
            targets: Vec::new(),
            at: node.parse().unwrap(),
            kind,
            text: non_blank(text),
            suggested: fair_base::SentWords::default(),
        };
        host.arc()
            .finding(
                &Caller::worker(reviewer),
                calls::Finding {
                    report: row.clone(),
                },
            )
            .unwrap();
    };
    let end = |reviewer: &SessionId, closes: &[(&str, &str)]| {
        host.arc()
            .reviewed(&Caller::worker(reviewer), reviewed_with(closes))
            .unwrap();
        host.observe_workers().unwrap();
    };
    let rows = || repo.read(".fair/findings");
    let raised = || {
        host.events(calls::Events { since: None })
            .iter()
            .filter_map(|e| match e.fact() {
                Fact::Engine(Said::Opened(opened)) => Some(opened.len()),
                Fact::Reviewed { row: Some(_), .. } => Some(1),
                _ => None,
            })
            .sum::<usize>()
    };

    settle_on(&repo, &backend, &host, "First.");
    let first = launch_next(&host);
    let note = format!("^{}", common::id_of(repo.path(), "note"));
    report(&first, "note", ReportKind::MAJOR, "Major.");
    report(&first, "note", ReportKind::DISAGREEMENT, "Stale.");
    report(&first, "src/holds.rs", ReportKind::DISAGREEMENT, "Holds.");
    end(&first, &[]);
    assert_eq!(raised(), 3);
    assert!(rows().contains("Stale."), "{}", rows());

    // A row that arrives by commit after that review stays, as does a worker's.
    let later =
        "^aaaaaaaa\treported:review-disagreement\tdisagreement\tBy commit.\t\t⟦sender sent⟧\n";
    let worker_row =
        "^bbbbbbbb\treported:disagreement\tdisagreement\tA worker's.\t\t⟦sender sent⟧\n";
    repo.write(".fair/findings", &format!("{}{later}{worker_row}", rows()));
    host.poke();
    host.observe_workers().unwrap();
    assert!(rows().contains("By commit."), "{}", rows());
    assert_eq!(backend.reviewers().len(), 1);

    // A major row is refused, and the review goes on.
    settle_as(&repo, &backend, &host, "Second.", &JobStands::Owing);
    let second = launch_next(&host);
    let major = format!("{note} reported:review-major");
    let major = reviewed_with(&[(major.as_str(), "It went.")]);
    assert!(
        host.arc()
            .reviewed(&Caller::worker(&second), major)
            .is_err()
    );
    assert!(host.status(calls::Status {}).reviewer.is_some());

    // While the host is paused the call fails and the rows stay.
    let stale = format!("{note} reported:review-disagreement");
    let closes = [
        (stale.as_str(), "The name is right now."),
        (
            "^aaaaaaaa reported:review-disagreement",
            "Fixed by the second commit.",
        ),
    ];
    host.pause(calls::Pause {});
    let call = reviewed_with(&closes);
    assert!(host.arc().reviewed(&Caller::worker(&second), call).is_err());
    assert!(rows().contains("Stale."), "{}", rows());
    host.resume();

    // The rows it names close, with its reason in the commit that removes them.
    end(&second, &closes);
    let after = rows();
    for gone in ["Stale.", "By commit."] {
        assert!(!after.contains(gone), "{after}");
    }
    for kept in ["Major.", "Holds.", "A worker's."] {
        assert!(after.contains(kept), "{after}");
    }
    let message = repo.git(&["log", "-1", "--format=%B", "--", ".fair/findings"]);
    assert!(
        message.contains(&format!("Close {stale}: The name is right now.")),
        "{message}"
    );

    // Finish stops the reviewer that runs, removes its checkout and ends the record.
    settle_as(&repo, &backend, &host, "Third.", &JobStands::Owing);
    ask_next(&host);
    let (third, _, workdir) = backend.reviewers().last().unwrap().clone();
    host.finish(common::MERGE).unwrap();
    assert!(!backend.observe().unwrap().iter().any(|o| o.id == third));
    assert!(!Disk::exists(workdir.start()));
    assert!(!Disk::exists(
        &RuntimeDir::of(repo.path()).path().join("reviewed.json")
    ));
}

/// The commits on the job branch no reading has taken, oldest first, each by its object name without its line.
fn unread(host: &Host) -> Vec<String> {
    let status = host.status(calls::Status {});
    (status.unread.iter())
        .map(|commit| {
            let spelled = commit.spelled();
            let (_, id) = spelled.split_once(':').unwrap_or(("", &spelled));
            id.to_owned()
        })
        .collect()
}

#[test]
fn checkout_claim_and_refusals_cross_the_protocol_with_failure_refused_and_repository_words() {
    // Detached HEAD refuses start with Failure::REFUSED, CallAgain::Start, and the repository's words.
    let detached = Repo::new("ml5401-detached");
    detached.git(&["switch", "--quiet", "--detach"]);
    let claim = Repository::claim(detached.path()).unwrap().unwrap();
    let lock = HostLock::bind(Arc::new(claim)).unwrap().unwrap();
    let jobs = common::jobs(&FakeBackend::new());
    let Err(err) = jobs.start(
        lock,
        fair_protocol::StartAsk {
            mode: Some(HostMode::Background),
            deliverables: None,
        },
        false,
    ) else {
        panic!("start on detached HEAD succeeded");
    };
    assert_eq!(err.failure(), Failure::REFUSED, "{err:?}");
    let text = err.to_string();
    match &err {
        Error::Refused(CallRefused::Checkout {
            said,
            again: Some(CallAgain::Start),
        }) => {
            let repo_words = Plainly(said).to_string();
            assert!(repo_words.contains("HEAD is detached"), "{repo_words}");
        }
        other => panic!("expected Checkout start refusal, got {other:?}"),
    }
    assert!(text.contains("Then call start again"), "{text}");

    // A held checkout claim refuses a second claim, a second host start, and hostless commit.
    let claimed = Repo::new("ml5401-claim");
    let held_claim = Repository::claim(claimed.path()).unwrap().unwrap();
    assert!(Repository::claim(claimed.path()).unwrap().is_none());
    let backend = FakeBackend::new();
    let Err(err) = common::background(
        claimed.path(),
        &backend,
        common::options(backend.index(), false),
    ) else {
        panic!("second host started while claim was held");
    };
    let crossed = Error::from(err);
    assert_eq!(crossed.failure(), Failure::REFUSED, "{crossed:?}");
    assert!(matches!(crossed, Error::Refused(CallRefused::MainHeld)));
    let err = jobs.commit(claimed.path(), None, &[]).unwrap_err();
    let crossed = Error::from(err);
    assert_eq!(crossed.failure(), Failure::REFUSED, "{crossed:?}");
    assert!(matches!(crossed, Error::Refused(CallRefused::NoSocket)));
    drop(held_claim);

    // Checkout refusals during finish cross the protocol socket as CallRefused::Checkout.
    let tooled = Repo::shared("ml5401-tooled");
    tooled.git(&["switch", "--quiet", "-c", "job1"]);
    tooled.write_tooled(TOOLED_ROOT);
    tooled.write("design/notes/pub.fair", &notes("notes"));
    let backend = FakeBackend::new();
    let options = common::options(backend.index(), false);
    let (_served, _socket) = common::served(tooled.path(), &backend, options);
    let fair_protocol::JobStanding::Served(client) =
        OnDisk.standing(tooled.path(), Caller::default())
    else {
        panic!("expected served job socket");
    };
    let conn = calls::Connection::Socket(client);

    // Uncommitted design edit: Finish refusal without drop option.
    tooled.write("design/notes/pub.fair", &notes("notes2"));
    let err = common::MERGE.on(&conn).unwrap_err();
    assert_eq!(err.failure(), Failure::REFUSED, "{err:?}");
    let text = err.to_string();
    match &err {
        Error::Refused(CallRefused::Checkout {
            said,
            again: Some(CallAgain::Finish),
        }) => {
            let repo_words = Plainly(said).to_string();
            assert!(
                repo_words.contains("design edits no commit holds"),
                "{repo_words}"
            );
        }
        other => panic!("expected Checkout finish refusal, got {other:?}"),
    }
    assert!(text.contains("Then call finish again"), "{text}");
    assert!(!text.contains("design drop"), "{text}");

    // Code branch ahead of default branch: FinishOrDrop refusal.
    tooled.write("design/notes/pub.fair", &notes("notes"));
    tooled.write("extra.txt", "ahead\n");
    tooled.git(&["add", "extra.txt"]);
    tooled.git(&["commit", "--quiet", "-m", "Ahead of main"]);
    let err = common::MERGE.on(&conn).unwrap_err();
    assert_eq!(err.failure(), Failure::REFUSED, "{err:?}");
    let text = err.to_string();
    match &err {
        Error::Refused(CallRefused::Checkout {
            said,
            again: Some(CallAgain::FinishOrDrop),
        }) => {
            let repo_words = Plainly(said).to_string();
            assert!(repo_words.contains("is not on"), "{repo_words}");
        }
        other => panic!("expected Checkout finish-or-drop refusal, got {other:?}"),
    }
    assert!(text.contains("design drop"), "{text}");
}

#[test]
fn review_and_supervisor_state_survive_restart_without_manual_kept() {
    let repo = Repo::new("restartreview");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    // Launch a supervisor on an open question, then lose it before any pass sees it run so it becomes Held.
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which title?"),
            },
        )
        .unwrap();
    host.observe_workers().unwrap();
    let supervisors = backend.supervisors();
    assert_eq!(supervisors.len(), 1);
    backend.lose(&supervisors[0].0);
    host.observe_workers().unwrap();
    let held_event = stuck_events(&host)
        .into_iter()
        .find(|e| host.event_choices(&e.id().to_string()) == ["relaunch"])
        .unwrap()
        .id();

    // Answer the question, finish the change, settle, and finish the reviewer so the review watermark advances.
    host.answer(question, "notes").unwrap();
    write_outputs(&repo, &backend, &worker, "first\n");
    host.done(&worker, "finished").unwrap();
    host.drained();
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    let first_reviewer = launch_next(&host);
    host.arc()
        .reviewed(&Caller::worker(&first_reviewer), reviewed_with(&[]))
        .unwrap();
    host.drained();
    assert!(host.status(calls::Status {}).reviewer.is_none());

    // Restart: both the finished review watermark and the held supervisor persist without manual kept() calls.
    drop(host);
    let host = repo.start(&backend);
    host.observe_workers().unwrap();
    assert_eq!(backend.reviewers().len(), 1);
    assert_eq!(backend.supervisors().len(), 1);
    let reply = host
        .arc()
        .review(calls::Review {
            of: ReviewOf::Reviewer(ReviewRange::Next),
        })
        .unwrap();
    assert!(
        matches!(
            reply,
            fair_protocol::views::ReviewReply::Reviewer(
                fair_protocol::views::Reviewing::Read { .. }
            )
        ),
        "{reply:?}"
    );

    // Releasing the persisted held supervisor allows a new supervisor on the next event; settle a second review.
    host.decide(held_event, "relaunch").unwrap();
    repo.write("design/notes/pub.fair", &notes("notes2"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    write_outputs(&repo, &backend, &worker, "second\n");
    host.done(&worker, "finished").unwrap();
    host.drained();
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );
    let second_reviewer = launch_next(&host);
    assert_eq!(
        host.status(calls::Status {})
            .reviewer
            .as_ref()
            .map(|r| &r.id),
        Some(&second_reviewer)
    );

    // Restarting while a review is actively running preserves the running review state too.
    drop(host);
    let host = repo.start(&backend);
    assert_eq!(
        host.status(calls::Status {})
            .reviewer
            .as_ref()
            .map(|r| &r.id),
        Some(&second_reviewer)
    );
    repo.write("design/notes/pub.fair", &notes("notes3"));
    host.poke();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.ask(
        &Caller::worker(&worker),
        calls::Ask {
            question: sent("Confirm?"),
        },
    )
    .unwrap();
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 2);
}

#[test]
fn finished_job_reads_as_ended_across_restart_through_the_one_flag() {
    let (repo, backend, host, _) = tooled_second_change("endedrestart");
    let tree = repo.git(&["rev-parse", "job1^{tree}"]);
    let squash = repo.git(&["commit-tree", &tree, "-p", "main", "-m", "Squash"]);
    repo.git(&["update-ref", "refs/heads/main", &squash]);

    // Hold the design main lock so finish saves the engine's ended flag and Life::finishing, then fails before branch cleanup removes state.jsonl.
    let lock = repo.path().join(".git/refs/fair/design/main.lock");
    common::write(&lock, "");
    assert!(host.finish(common::MERGE).is_err());
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Finished
    );
    drop(host);

    // Restart while finish is held: before branch cleanup runs, the restarted host reads as ended through the engine's single ended flag.
    fair_os::Disk::remove_file(&lock).unwrap();
    let (host, slow) = start_holding(&repo, &backend, &[SlowKind::Finish]);
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Finished
    );

    // Completing the held finish stops the host and keeps the job reading as ended.
    run_held(&host, &slow, SlowKind::Finish);
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Finished
    );
    assert_eq!(
        host.feed(&Caller::default()).try_recv(),
        Err(TryRecvError::Disconnected)
    );
    assert!(host.run(&[], &[], None).is_err());
}

/// The retry offer of an open `Decision::Stuck` raised by an ended session, or by sessions in a row that ended without a submit.
fn ended_retry_offer(host: &TestHost) -> Option<Decided> {
    let decision = (host.status(calls::Status {}).slot.decisions.into_iter()).find(|d| {
        let text = Plainly(d).to_string();
        text.contains("session ended") || text.contains("ended without a submit")
    })?;
    decision
        .offers()
        .into_iter()
        .find(|offer| matches!(offer, Decided::Retry { .. }))
}

#[test]
fn a_worker_killed_mid_task_is_relaunched_with_kept_edits_before_any_person_acts() {
    let repo = Repo::new("killedmidtask");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write_page(&dir, "saved before kill\n");

    // Kill the worker mid-task; the host relaunches it automatically with its kept edits and no open stall event.
    backend.set_state(&worker, SessionState::Failed);
    host.observe_workers().unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(backend.launched().len(), 2);

    let second = backend.launched()[1].0.clone();
    let brief = common::heard(
        &host
            .brief(&Caller::worker(&second), calls::Brief {})
            .unwrap(),
    );
    assert!(brief.contains("previous worker"), "{brief}");
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &second), PAGE),
        page("saved before kill\n")
    );
}

#[test]
fn a_worker_whose_session_failed_with_words_is_stuck_with_them_and_its_event_shows_the_open_decision()
 {
    let repo = Repo::new("failedwords");
    let backend = FakeBackend::new();
    let (host, mut worker) = one_worker(&repo, &backend);
    let why = "exit 1 before init: no room for a worktree";
    for attempt in 0..=fair_carry::HOST_RELAUNCHES as usize {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        backend.fail(&worker, fair_base::said!(why));
        host.observe_workers().unwrap();
        if attempt < fair_carry::HOST_RELAUNCHES as usize {
            worker = backend.launched()[attempt + 1].0.clone();
        }
    }

    // After exhausting host relaunches, the stuck event records the runtime's words, and `show` gives the engine's open decision.
    let stuck = (host.events(calls::Events { since: None }).into_iter())
        .rfind(|e| {
            matches!(
                host.event_waits(&e.id().to_string()),
                EventWaits::Decision(_)
            )
        })
        .unwrap();
    let id = stuck.id().to_string();
    let EventWaits::Decision(decision) = host.event_waits(&id) else {
        panic!("the stuck decision is open");
    };
    assert!(Plainly(&decision).to_string().contains(why), "{decision:?}");

    // Once the person decides it, the event waits on nothing.
    let retry = ended_retry_offer(&host).expect("the engine offers a retry");
    host.decide_engine(retry).unwrap();
    assert_eq!(host.event_waits(&id), EventWaits::Nothing);
}

#[test]
fn an_event_whose_task_is_stuck_shows_open_with_the_stuck_decisions_offers_and_closed_once_decided()
{
    let repo = Repo::new("stuckoffers");
    let backend = FakeBackend::new();
    let (host, mut worker) = one_worker(&repo, &backend);
    for attempt in 0..=fair_carry::HOST_RELAUNCHES as usize {
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        backend.fail(&worker, fair_base::said!("exit 1 before init: no room"));
        host.observe_workers().unwrap();
        if attempt < fair_carry::HOST_RELAUNCHES as usize {
            worker = backend.launched()[attempt + 1].0.clone();
        }
    }

    let stuck = (host.events(calls::Events { since: None }).into_iter())
        .rfind(|e| {
            matches!(
                host.event_waits(&e.id().to_string()),
                EventWaits::Decision(_)
            )
        })
        .unwrap();
    let id = stuck.id().to_string();
    let shows = || {
        let Details::Event { waits, decides, .. } = host.shown(&id).unwrap() else {
            panic!("show {id} gave no event");
        };
        (waits, decides)
    };
    let (waits, decides) = shows();
    let EventWaits::Decision(decision) = &waits else {
        panic!("the stuck decision is open");
    };
    let engine: Vec<Decided> = decision.offers();
    assert!(engine.len() >= 3, "{engine:?}");
    let as_engine: Vec<calls::Decides> = engine.into_iter().map(calls::Decides::Engine).collect();
    assert!(waits.is_open());
    assert_eq!(*decides, as_engine);
    // Status reads the same answer.
    assert!(host.status(calls::Status {}).open.contains(&stuck.id()));

    let retry = ended_retry_offer(&host).expect("the engine offers a retry");
    host.decide_engine(retry).unwrap();
    let (waits, decides) = shows();
    assert!(!waits.is_open());
    assert!(decides.is_empty(), "{decides:?}");
    assert!(!host.status(calls::Status {}).open.contains(&stuck.id()));
}

#[test]
fn a_workers_check_answers_queued_at_once_and_sends_the_result_on_its_feed() {
    let repo = Repo::new("queuedcheck");
    repo.write(
        "design/root.fair",
        &format!("{ROOT}deliver.check slow {{ program = \"sleep\", args = [\"2\"] }}\n"),
    );
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));

    let started = std::time::Instant::now();
    let reply = host
        .check(&Caller::worker(&worker), check_call("slow"))
        .unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "check blocked for {:?}",
        started.elapsed()
    );
    assert!(
        common::wire(&reply).contains("\"queued\""),
        "expected immediate Queued reply: {reply:?}"
    );

    // While the queued check is running, the worker can end its turn and sit idle waiting on the feed without being sent back or stalled.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers().unwrap();
    host.observe_workers().unwrap();
    assert_eq!(stuck_events(&host).len(), 0);

    let done = loop {
        let item = feed
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("did not receive CheckEnded on feed");
        if let Some(result) = check_result_from_wire(&common::wire(&item)) {
            break result;
        }
    };
    assert!(done.outcome().passed());

    // Once the check ends and wakes the worker, ending a turn with no queued check sends it back normally.
    assert!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
            .is_some()
    );
}

#[test]
fn a_workers_check_that_ends_within_the_wait_answers_with_its_result_and_its_feed_says_nothing_of_it()
 {
    let repo = Repo::new("waitedcheck");
    repo.write(
        "design/root.fair",
        &format!("{ROOT}deliver.check fmt {{ program = \"echo\", args = [\"fmt-ran\"] }}\n"),
    );
    let backend = FakeBackend::new();
    // The wait outlasts any run of `echo`, and the call returns when the run ends.
    let (host, worker) = one_worker_waiting(&repo, &backend, Duration::from_secs(60));
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));

    let reply = host
        .check(&Caller::worker(&worker), check_call("fmt"))
        .unwrap();
    let CheckReply::Ran { result, .. } = &reply else {
        panic!("expected the result on the call: {reply:?}");
    };
    assert!(result.outcome().passed(), "{result:?}");

    // The worker waits on no run and was told nothing, so a turn that ends is sent back.
    assert!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
            .is_some()
    );
    host.drained();
    let told: Vec<FeedItem> = feed.try_iter().collect();
    assert!(
        !told
            .iter()
            .any(|item| matches!(item, FeedItem::Worker(Told::CheckEnded(_)))),
        "{told:?}"
    );
    // The task keeps the result as evidence in the saved state.
    let state = common::text_of(RuntimeDir::of(repo.path()).path().join("state.jsonl")).unwrap();
    assert!(state.contains("fmt-ran"), "{state}");
}

#[test]
fn a_workers_check_that_outlasts_the_wait_answers_queued_and_its_result_reaches_its_feed() {
    let repo = Repo::new("outlastingcheck");
    // The check reads a pipe until the test writes it, so it outlasts the call's wait.
    let release = fifo("outlasts");
    repo.write(
        "design/root.fair",
        &format!("{ROOT}deliver.check test {{ program = \"cat\", args = [\"{release}\"] }}\n"),
    );
    let backend = FakeBackend::new();
    let (host, worker) = one_worker_waiting(&repo, &backend, Duration::from_millis(50));
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));

    let reply = host
        .check(&Caller::worker(&worker), check_call("test"))
        .unwrap();
    assert!(matches!(reply, CheckReply::Queued(_)), "{reply:?}");

    runs("sh", &["-c", &format!(": > {release}")]);
    let result = loop {
        let item = feed
            .recv_timeout(Duration::from_secs(10))
            .expect("did not receive CheckEnded on feed");
        if let FeedItem::Worker(Told::CheckEnded(CheckReply::Ran { result, .. })) = item {
            break result;
        }
    };
    assert!(result.outcome().passed(), "{result:?}");
}

#[test]
fn a_fast_check_that_ends_before_turn_ends_still_lets_the_worker_end_its_turn_once() {
    let repo = Repo::new("fastcheck");
    repo.write(
        "design/root.fair",
        &format!("{ROOT}deliver.check fast {{ program = \"true\", args = [] }}\n"),
    );
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));

    let reply = host
        .check(&Caller::worker(&worker), check_call("fast"))
        .unwrap();
    assert!(
        common::wire(&reply).contains("\"queued\""),
        "expected immediate Queued reply: {reply:?}"
    );

    // Wait for the fast check to finish and post to the feed BEFORE the worker ends its turn.
    let done = loop {
        let item = feed
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("did not receive CheckEnded on feed");
        if let Some(result) = check_result_from_wire(&common::wire(&item)) {
            break result;
        }
    };
    assert!(done.outcome().passed());

    // Ending the turn that queued the check must still be allowed once so the feed result can wake the next turn.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );

    // On the next turn, with no new queued check and no submit, ending the turn sends the worker back normally.
    assert!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
            .is_some()
    );
}

#[test]
fn a_worker_whose_check_results_wait_on_its_feed_at_turn_end_is_not_stalled_until_none_is_pending()
{
    let repo = Repo::new("waitingresults");
    repo.write(
        "design/root.fair",
        &format!(
            "{ROOT}deliver.check first {{ program = \"sleep\", args = [\"1\"] }}\ndeliver.check second {{ program = \"sleep\", args = [\"2\"] }}\n"
        ),
    );
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));
    for name in ["first", "second"] {
        host.check(&Caller::worker(&worker), check_call(name))
            .unwrap();
    }
    // It ends the turn that queued them to wait on its feed.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    // The first result wakes it; the second ends while that turn runs, so it waits on the feed.
    let mut heard = 0;
    while heard < 2 {
        let item = feed
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("did not receive CheckEnded on feed");
        if matches!(item, FeedItem::Worker(Told::CheckEnded(_))) {
            heard += 1;
        }
    }
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    assert_eq!(backend.launched().len(), 1);
    // With nothing pending, a turn that ends sends it back, and the next relaunches it.
    assert!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
            .is_some()
    );
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    host.arc().drained();
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_worker_whose_question_is_answered_before_its_turn_ends_is_not_sent_back_or_stalled() {
    let repo = Repo::new("answeredinturn");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();
    host.answer(question, "Use notes.").unwrap();
    // The answer was told in the turn that asked, so that turn's end is not sent back.
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    assert_eq!(backend.launched().len(), 1);
    // The next turn, with nothing pending, is sent back, and the one after relaunches it.
    assert!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {})
            .is_some()
    );
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    host.arc().drained();
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_workers_declared_check_runs_with_the_machines_check_environment_and_a_bare_name_is_refused_naming_it()
 {
    let repo = Repo::new("checkenv");
    repo.write(
        ".fairbanks/local.toml",
        "[cache_env]\nFAIR_CHECK_ENV = \"set\"\n",
    );
    repo.write(
        "design/root.fair",
        &format!(
            "{ROOT}deliver.check env_set {{ program = \"sh\", args = [\"-c\", \"test \\\"$FAIR_CHECK_ENV\\\" = set\"] }}\n"
        ),
    );
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    let result = worker_check(&host, &worker, check_call("env_set"));
    assert!(result.outcome().passed(), "{result:?}");

    let refused = host
        .check(&Caller::worker(&worker), check_call("test"))
        .unwrap_err();
    let words = format!("{refused}");
    assert!(
        words.contains("declares no check") && words.contains("env_set"),
        "{words}"
    );
}

#[test]
fn a_restarted_host_whose_state_file_was_set_aside_retires_the_sessions_of_the_old_file() {
    let repo = Repo::new("orphanseat");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    drop(host);
    // The engine's saved parts do not read, so the file is set aside while its host line still names the crew.
    unreadable_state(&repo);

    let host = repo.start(&backend);
    host.arc().drained();
    assert!(
        host.status(calls::Status {})
            .crew
            .iter()
            .all(|member| member.session != worker),
        "session {worker} remained in crew: {:?}",
        host.status(calls::Status {}).crew
    );
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
}

#[test]
fn a_stuck_check_raises_an_event_and_stop_kills_it_for_waiting_workers() {
    let repo = Repo::new("stuckcheck");
    repo.write(
        "design/root.fair",
        &format!(
            "{ROOT}deliver.check slow {{ program = \"sh\", args = [\"-c\", \"if [ -f .hang ]; then sleep 60; fi\"] }}\n"
        ),
    );
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));

    // Run 1 finishes quickly and establishes the usual passing time for `slow`.
    let _ = host
        .check(&Caller::worker(&worker), check_call("slow"))
        .unwrap();
    let first = loop {
        let item = feed
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("did not receive first CheckEnded on feed");
        if let Some(result) = check_result_from_wire(&common::wire(&item)) {
            break result;
        }
    };
    assert!(first.outcome().passed());

    // Write `.hang` in the worker's worktree so run 2 blocks in `sleep 60`.
    let dir = workspace(&repo, &backend, &worker);
    common::write(dir.join(".hang"), "");
    let _ = host
        .check(&Caller::worker(&worker), check_call("slow"))
        .unwrap();

    // Wait until run 2 is observed as stuck when observed 10 minutes ahead.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let stuck_event = loop {
        host.arc()
            .observe_checks_at(std::time::Instant::now() + std::time::Duration::from_secs(600))
            .unwrap();
        let found = host
            .events(calls::Events { since: None })
            .into_iter()
            .find(|e| e.fact().stuck_check().is_some());
        if let Some(event) = found {
            break event.id();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "stuck-check event was not raised"
        );
        std::thread::sleep(std::time::Duration::from_millis(25));
    };
    assert!(
        host.status(calls::Status {}).open.contains(&stuck_event),
        "stuck-check event should be open"
    );

    // Choosing `stop` kills that check run, closes the event, and tells the waiting worker.
    host.decide_event(stuck_event, EventChoice::Stop).unwrap();
    assert!(
        !host.status(calls::Status {}).open.contains(&stuck_event),
        "stuck-check event should close after stop"
    );
    let second = loop {
        let item = feed
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("did not receive stopped CheckEnded on feed");
        if let Some(result) = check_result_from_wire(&common::wire(&item)) {
            break result;
        }
    };
    assert_eq!(
        second.outcome().no_verdict(),
        Some(fair_base::NoVerdict::Stopped)
    );
}

/// Holds the build folder the jobs of `repo`'s repository share, as a build of another job does.
fn build_folder_held(repo: &Repo) -> fair_os::FileLock {
    let target = repo.path().join(".git/fair-target");
    fair_os::Disk::make_dir(&target).unwrap();
    fair_os::FileLock::take(&target.join("fair-built"), Duration::ZERO)
        .unwrap()
        .unwrap()
}

/// A repository whose check `built` builds in the shared folder.
fn building(name: &str) -> Repo {
    let repo = Repo::new(name);
    repo.write(
        "design/root.fair",
        &format!("{ROOT}deliver.check built {{ program = \"cargo\", args = [\"check\"] }}\n"),
    );
    repo
}

/// The open event about a check that waits to run, once an observe pass past every bound of a check raised it; one raised while the check still set up closes again as it gets on.
fn standing_check(host: &Host) -> Event {
    let until = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let now = std::time::Instant::now();
        host.observe_checks_at(now + Duration::from_hours(1))
            .unwrap();
        if let Some(event) = open_check(host)
            && (fair_base::Plainly(&event).to_string()).contains("has yet to run")
        {
            return event;
        }
        host.observe_checks_at(now).unwrap();
        assert_eq!(open_check(host), None);
        assert!(std::time::Instant::now() < until, "no event was raised");
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// The open event about a check.
fn open_check(host: &Host) -> Option<Event> {
    let open = host.status(calls::Status {}).open;
    (host.events(calls::Events { since: None }).into_iter())
        .find(|event| event.fact().stuck_check().is_some() && open.contains(&event.id()))
}

/// The result of the next check that ended for the session on `feed`.
fn check_ended(feed: &std::sync::mpsc::Receiver<FeedItem>) -> fair_run::CheckResult {
    loop {
        let item = feed.recv_timeout(Duration::from_secs(20)).unwrap();
        if let FeedItem::Worker(Told::CheckEnded(CheckReply::Ran { result, .. })) = item {
            return result;
        }
    }
}

#[test]
fn a_check_that_waits_behind_a_build_that_stands_still_is_raised_and_can_be_stopped() {
    let repo = building("waitingcheck");
    let held = build_folder_held(&repo);
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));
    let ask = || {
        let reply = host
            .check(&Caller::worker(&worker), check_call("built"))
            .unwrap();
        assert!(matches!(reply, CheckReply::Queued(_)), "{reply:?}");
        assert_eq!(
            host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
            None
        );
        backend.set_state(&worker, SessionState::Idle);
    };

    // While it only waits its turn, nobody hears of it and its worker is left alone.
    ask();
    for _ in 0..3 {
        host.observe_workers().unwrap();
    }
    assert_eq!(open_check(&host), None);
    assert_eq!(stuck_events(&host), []);

    let event = standing_check(&host);
    // The event is about the check, and the worker is not raised as stalled.
    assert_eq!(open_stalls(&host), [event.id()]);
    host.decide_event(event.id(), EventChoice::Stop).unwrap();
    assert_eq!(open_check(&host), None);
    assert_eq!(
        check_ended(&feed).outcome().no_verdict(),
        Some(fair_base::NoVerdict::Stopped)
    );

    // Once what it waits behind lets go it runs, and its event closes.
    ask();
    standing_check(&host);
    drop(held);
    assert!(check_ended(&feed).outcome().passed());
    host.observe_workers().unwrap();
    assert_eq!(open_check(&host), None);
}

#[test]
fn the_open_event_of_a_check_says_why_it_stands_still_now() {
    let repo = building("changedreason");
    let backend = FakeBackend::new();
    let mut options = common::options(backend.index(), false);
    // The first build passes at once, and the next hangs until the test is over.
    let (over, hung) = std::sync::mpsc::channel::<()>();
    let (hung, built) = (std::sync::Mutex::new(hung), AtomicUsize::new(0));
    options.check_runner = CannedCargo::ending(move |_| {
        if built.fetch_add(1, Ordering::Relaxed) > 0 {
            let _ = hung.lock().unwrap().recv();
        }
        None
    });
    let host = started_with(repo.path(), &backend, options);
    host.drained();
    let (host, worker) = worker_on(&repo, &backend, host);
    // Dropped before the host, whose end waits for its checks.
    let over = over;
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let ask = || {
        host.check(&Caller::worker(&worker), check_call("built"))
            .unwrap();
    };
    let until = std::time::Instant::now() + Duration::from_secs(20);
    let checks_come_to = |stand: &dyn Fn(&[fair_run::CheckStatus]) -> bool| {
        while !stand(&host.status(calls::Status {}).checks) {
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    // It passes once, so how long it usually takes is known.
    let feed = host.feed(&Caller::worker(&worker));
    ask();
    let passes = check_ended(&feed);
    assert!(passes.outcome().passed(), "{passes:?}");
    let held = build_folder_held(&repo);
    ask();
    let waits = standing_check(&host);

    // It gets the folder and hangs in its own work, and no look comes between.
    drop(held);
    checks_come_to(&|checks| format!("{checks:?}").contains("Running"));
    let look = || {
        let later = std::time::Instant::now() + Duration::from_mins(10);
        host.observe_checks_at(later).unwrap();
        open_check(&host).unwrap()
    };
    let hangs = look();
    let said = fair_base::Plainly(&hangs).to_string();
    assert!(said.contains("far past its usual"), "{said}");
    assert_ne!(hangs.id(), waits.id());
    assert_eq!(open_stalls(&host), [hangs.id()]);
    // A look that finds the same raises nothing anew.
    assert_eq!(look().id(), hangs.id());
    host.decide_event(hangs.id(), EventChoice::Stop).unwrap();
    drop(over);
}

#[test]
fn a_worker_that_asks_again_for_a_check_under_way_hears_its_end_once() {
    let repo = building("askedagain");
    let held = build_folder_held(&repo);
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let feed = host.feed(&Caller::worker(&worker));
    for _ in 0..2 {
        let reply = host
            .check(&Caller::worker(&worker), check_call("built"))
            .unwrap();
        assert!(matches!(reply, CheckReply::Queued(_)), "{reply:?}");
    }

    drop(held);
    assert!(check_ended(&feed).outcome().passed());
    // Both asks heard the end in one go, so a second line would be there at once.
    while let Ok(item) = feed.recv_timeout(Duration::from_millis(500)) {
        assert!(
            !matches!(item, FeedItem::Worker(Told::CheckEnded(_))),
            "{item:?}"
        );
    }
}

#[test]
fn a_worker_whose_check_ended_with_its_host_hears_so_from_the_next() {
    let repo = building("lostcheck");
    let _held = build_folder_held(&repo);
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    for _ in 0..2 {
        host.check(&Caller::worker(&worker), check_call("built"))
            .unwrap();
    }
    assert_eq!(
        host.turn_ends(&Caller::worker(&worker), calls::TurnEnds {}),
        None
    );
    standing_check(&host);

    drop(host);
    let host = repo.start(&backend);
    // The event was about a run of the host before, whose number a run of this one takes.
    assert_eq!(open_check(&host), None);
    let feed = host.feed(&Caller::worker(&worker));
    assert_eq!(
        check_ended(&feed).outcome().no_verdict(),
        Some(fair_base::NoVerdict::Unheard)
    );
    // It asked twice for one check, which it hears of once.
    host.drained();
    assert!(!(feed.try_iter()).any(|item| matches!(item, FeedItem::Worker(Told::CheckEnded(_)))));
}

#[test]
fn a_call_that_waits_on_a_check_that_stands_still_says_so_once_and_the_next_waits_on() {
    let repo = building("callwaits");
    let held = build_folder_held(&repo);
    let host = common::in_session(repo.path(), given()).unwrap();
    std::thread::scope(|scope| {
        let call = || host.check(&Caller::default(), check_call("built"));
        let first = scope.spawn(call);
        let event = standing_check(&host);
        let halted = first.join().unwrap().unwrap_err();
        assert!(
            (halted.to_string()).contains("Its run goes on"),
            "{halted:?}"
        );
        assert_eq!(open_check(&host).map(|open| open.id()), Some(event.id()));

        // The next call finds it standing still, and outlasts a look of the call at it.
        let second = scope.spawn(call);
        let asked = std::time::Instant::now();
        while asked.elapsed() < Duration::from_millis(1500) {
            assert!(!second.is_finished());
            std::thread::sleep(Duration::from_millis(25));
        }
        drop(held);
        let CheckReply::Ran { result, .. } = second.join().unwrap().unwrap() else {
            panic!("the call was answered before its run ended");
        };
        assert!(result.outcome().passed(), "{result:?}");
    });
}

#[test]
fn forward_worker_and_reviewer_can_read_design_but_not_edit() {
    use fair_form::{Format as _, Json};

    let parse_call = |json: &str| {
        let Json(call) = Json::<fair_project::ToolCall>::read_bytes(json.as_bytes()).unwrap();
        calls::Design { call }
    };

    let repo = Repo::new("design-read");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    // A seated forward worker can read the design and ties on demand.
    let shown = fair_base::Plainly(
        &host
            .design(&Caller::worker(&worker), parse_call(r#"{"op":"shape"}"#))
            .unwrap(),
    )
    .to_string();
    assert!(
        shown.contains("notes"),
        "expected forward worker design read to return design shape: {shown}"
    );

    // Non-preview edits are refused on read-only DesignAccess::Reads.
    let refused = fair_base::Plainly(
        &host
            .design(
                &Caller::worker(&worker),
                parse_call(r#"{"op":"rename","node":"notes.note","to":"other"}"#),
            )
            .unwrap(),
    )
    .to_string();
    assert!(
        refused.contains("takes no edit"),
        "expected non-preview edit to be refused for forward worker: {refused}"
    );

    // An active reviewer also has read-only access to the design tool.
    write_outputs(&repo, &backend, &worker, "Note.\n");
    host.arc()
        .submit(
            &Caller::worker(&worker),
            calls::Submit {
                summary: sent("finished"),
                ..calls::Submit::default()
            },
        )
        .unwrap();
    host.drained();
    ask_next(&host);
    let reviewer = backend.reviewers()[0].0.clone();
    let rev_shown = fair_base::Plainly(
        &host
            .design(&Caller::worker(&reviewer), parse_call(r#"{"op":"shape"}"#))
            .unwrap(),
    )
    .to_string();
    assert!(
        rev_shown.contains("notes"),
        "expected reviewer design read to return design shape: {rev_shown}"
    );
    let rev_refused = fair_base::Plainly(
        &host
            .design(
                &Caller::worker(&reviewer),
                parse_call(r#"{"op":"rename","node":"notes.note","to":"other"}"#),
            )
            .unwrap(),
    )
    .to_string();
    assert!(
        rev_refused.contains("takes no edit"),
        "expected non-preview edit to be refused for reviewer: {rev_refused}"
    );
}

/// Waits up to `limit` for the next raised event on `feed` matching `want`.
fn wait_for_event(
    feed: &Receiver<FeedItem>,
    limit: Duration,
    want: impl Fn(&Fact) -> bool,
) -> Event {
    let deadline = Instant::now() + limit;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "timed out waiting for event on feed");
        match feed.recv_timeout(left) {
            Ok(FeedItem::Raised(event)) if want(event.fact()) => return event,
            Ok(_) => {}
            Err(err) => panic!("feed ended while waiting for event: {err}"),
        }
    }
}

/// Starts a watched host, settles its initial note, edits the design's `meta/ids.tsv`
/// in the checkout, commits a new node without its ids row, and returns once
/// git has refused the ids land.
fn start_refused_ids_watch(name: &str) -> (Repo, FakeBackend, TestHost, Event) {
    let repo = Repo::new(name);
    let backend = FakeBackend::new();
    let mut options = common::options(backend.index(), false);
    options.testing.watch = true;
    let host = started_with(repo.path(), &backend, options);
    host.drained();
    let (host, worker) = worker_on(&repo, &backend, host);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "Note.\n"),
        Taken::default()
    );
    assert_eq!(
        host.status(calls::Status {}).slot.stands,
        JobStands::Settled
    );

    let feed = host.feed(&Caller::default());
    let _ = lines(&feed);

    // An uncommitted edit of the ids table sits in the checkout when a person
    // commits a new node without its ids row: git refuses the ids land.
    let ids = "design/meta/ids.tsv";
    let table = repo.read(ids);
    common::write(repo.path().join(ids), &format!("{table}# mine\n"));
    common::write(
        repo.path().join("design/notes/pub.fair"),
        &format!("{}enum shade = light | dark\n", notes("notes")),
    );
    repo.git(&[
        "commit",
        "--quiet",
        "-m",
        "Add shade",
        "design/notes/pub.fair",
    ]);

    let refused = wait_for_event(&feed, Duration::from_secs(5), |fact| {
        matches!(fact, Fact::Engine(Said::Refused { .. }))
    });
    (repo, backend, host, refused)
}

/// A refused land of the ids rows names the refusal, its kind and its path in
/// the job's status; once the person puts the refused file back in the
/// checkout, the watcher asks the look again and the ids rows land with no
/// further call.
#[test]
fn a_refused_ids_land_shows_in_status_and_lands_once_the_checkout_path_is_put_back() {
    let ids = "design/meta/ids.tsv";
    let (repo, _backend, host, refused) = start_refused_ids_watch("refused-ids-watch");

    let status = host.status(calls::Status {});
    assert!(
        matches!(
            &status.slot.stands,
            JobStands::Refused { kind: Some(kind), paths }
                if Plainly(kind).to_string() == "ids"
                    && paths == &[ids.parse::<RepoPath>().unwrap()]
        ),
        "expected JobStands::Refused for ids over {ids}, got: {:?}",
        status.slot.stands,
    );
    let stands = Plainly(&status.slot.stands).to_string();
    assert!(
        stands.contains("refused")
            && stands.contains("ids")
            && stands.contains(ids)
            && stands.contains("Put back")
            && stands.contains("commit"),
        "expected status to name the refused ids land, its path and next action, got: {stands}",
    );

    // The person puts the refused file back in the checkout: with no further
    // call to the host, the watcher asks the look again and the ids rows land.
    let before_head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "--", ids]);

    let deadline = Instant::now() + Duration::from_secs(5);
    while repo.git(&["rev-parse", "HEAD"]) == before_head {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for ids land after restoring checkout path; status={:?}",
            host.status(calls::Status {}).slot.stands,
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    host.drained();
    let after = host.events(calls::Events {
        since: Some(refused.id()),
    });
    assert!(
        after.iter().any(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Landed { kind, .. }) if Plainly(kind).to_string() == "ids"
        )),
        "expected ids land event after restoring checkout path: {after:?}",
    );
    assert!(
        !after
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Refused { .. }))),
        "unexpected second refusal before landing: {after:?}",
    );
    assert!(
        !matches!(
            host.status(calls::Status {}).slot.stands,
            JobStands::Refused { .. }
        ),
        "status still reports refusal after ids landed",
    );
    let landed_ids = repo.git(&["show", &format!("HEAD:{ids}")]);
    assert!(
        landed_ids.contains("\tshade\t"),
        "expected minted shade row in landed ids.tsv, got:\n{landed_ids}",
    );
}

/// A refused ids land saved with its disk baseline stays quiet across a restart
/// while the checkout edit remains, and once the file is put back while the
/// host is down (before the first tick after restart), the watcher sees the
/// change on the first tick and lands the ids rows with no manual poke.
#[test]
fn a_refused_ids_land_lands_after_restart_when_put_back_before_first_tick() {
    let ids = "design/meta/ids.tsv";
    let (repo, backend, host, refused) = start_refused_ids_watch("refused-ids-restart-watch");
    host.drained();
    drop(host);

    // Restart with the dirty file still in place: the saved baseline matches
    // disk, so no second refusal happens and status stays Refused.
    let mut options = common::options(backend.index(), false);
    options.testing.watch = true;
    let host = started_with(repo.path(), &backend, options);
    host.drained();
    assert!(
        matches!(
            &host.status(calls::Status {}).slot.stands,
            JobStands::Refused { kind: Some(kind), paths }
                if Plainly(kind).to_string() == "ids"
                    && paths == &[ids.parse::<RepoPath>().unwrap()]
        ),
        "expected refusal to persist across restart while file stays dirty, got: {:?}",
        host.status(calls::Status {}).slot.stands,
    );
    let between = host.events(calls::Events {
        since: Some(refused.id()),
    });
    assert!(
        !between
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Refused { .. }))),
        "unexpected second refusal on restart with unchanged dirty file: {between:?}",
    );
    drop(host);

    // Put the file back while the host is down, then restart with watch enabled
    // and no manual poke: the first watcher tick sees the change against the
    // saved baseline and lands the ids rows.
    let before_head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "--", ids]);
    let mut options = common::options(backend.index(), false);
    options.testing.watch = true;
    let host = common::background(repo.path(), &backend, options).unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    while repo.git(&["rev-parse", "HEAD"]) == before_head {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for ids land after restart with restored checkout path; status={:?}",
            host.status(calls::Status {}).slot.stands,
        );
        std::thread::sleep(Duration::from_millis(25));
    }
    host.drained();
    let after = host.events(calls::Events {
        since: Some(refused.id()),
    });
    assert!(
        after.iter().any(|e| matches!(
            e.fact(),
            Fact::Engine(Said::Landed { kind, .. }) if Plainly(kind).to_string() == "ids"
        )),
        "expected ids land event after restart with restored checkout path: {after:?}",
    );
    assert!(
        !after
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::Refused { .. }))),
        "unexpected second refusal after restoring checkout path while host was down: {after:?}",
    );
    assert!(
        !matches!(
            host.status(calls::Status {}).slot.stands,
            JobStands::Refused { .. }
        ),
        "status still reports refusal after ids landed",
    );
    let landed_ids = repo.git(&["show", &format!("HEAD:{ids}")]);
    assert!(
        landed_ids.contains("\tshade\t"),
        "expected minted shade row in landed ids.tsv, got:\n{landed_ids}",
    );
}

#[test]
fn a_silent_worker_past_bound_is_relaunched_and_accepted_when_second_submits() {
    let repo = Repo::new("autorelaunchsilent");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, first) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&first), calls::Brief {})
        .unwrap();
    common::write_page(&workspace(&repo, &backend, &first), "half done\n");

    let start = Instant::now();
    backend.progress(&first);
    host.observe_workers_at(start).unwrap();
    host.observe_workers_at(start + MINUTE).unwrap();
    assert_eq!(backend.launched().len(), 1);

    // Going silent past the bound relaunches the worker automatically with kept edits and no open stall notice.
    host.observe_workers_at(start + HOUR).unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&first));
    assert_eq!(backend.launched().len(), 2);

    let second = backend.launched()[1].0.clone();
    let brief = common::heard(
        &host
            .brief(&Caller::worker(&second), calls::Brief {})
            .unwrap(),
    );
    assert!(brief.contains("previous worker"), "{brief}");
    assert_eq!(
        repo_file(&workspace(&repo, &backend, &second), PAGE),
        page("half done\n")
    );
    assert_eq!(
        finish(&repo, &backend, &host, &second, "finished\n"),
        Taken::default()
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);
    assert_eq!(repo.read(PAGE), page("finished\n"));
}

#[test]
fn a_silent_worker_past_relaunch_bound_sticks_task_for_a_person() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("autorelaunchbound");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, _) = one_worker(&repo, &backend);

    let mut now = Instant::now();
    for attempt in 0..=limit {
        let worker = backend.launched()[attempt].0.clone();
        host.brief(&Caller::worker(&worker), calls::Brief {})
            .unwrap();
        backend.progress(&worker);
        host.observe_workers_at(now).unwrap();
        now += HOUR;
        host.observe_workers_at(now).unwrap();
        if attempt < limit {
            assert_eq!(
                backend.launched().len(),
                attempt + 2,
                "expected host relaunch {} of {limit}",
                attempt + 1
            );
            assert_eq!(
                host.status(calls::Status {}).slot.decisions,
                [] as [Decision; 0]
            );
        }
        now += MINUTE;
    }

    // After HOST_RELAUNCHES host relaunches, the next stall sticks the task for a person with the reason.
    assert_eq!(backend.launched().len(), limit + 1);
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    assert!(
        matches!(&decisions[0], Decision::Stuck { .. }),
        "expected Decision::Stuck, got {decisions:?}"
    );
    assert!(
        Plainly(&decisions[0])
            .to_string()
            .contains("working with no progress"),
        "{:?}",
        Plainly(&decisions[0]).to_string()
    );
}

#[test]
fn a_worker_waiting_on_an_ask_is_not_relaunched_until_answered() {
    let repo = Repo::new("asknorelaunch");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let question = host
        .ask(
            &Caller::worker(&worker),
            calls::Ask {
                question: sent("Which name?"),
            },
        )
        .unwrap();

    let start = Instant::now();
    backend.progress(&worker);
    host.observe_workers_at(start).unwrap();
    host.observe_workers_at(start + HOUR).unwrap();
    backend.set_state(&worker, SessionState::Blocked);
    host.observe_workers_at(start + 2 * HOUR).unwrap();
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers_at(start + 2 * HOUR + MINUTE).unwrap();
    host.observe_workers_at(start + 2 * HOUR + 2 * MINUTE)
        .unwrap();
    assert_eq!(backend.launched().len(), 1);
    assert_eq!(removed_workers(&backend), Vec::<SessionId>::new());

    // Once answered, the worker is no longer waiting on a person and a silent hang relaunches it.
    host.answer(question, "notes").unwrap();
    backend.set_state(&worker, SessionState::Working);
    host.observe_workers_at(start + 3 * HOUR).unwrap();
    host.observe_workers_at(start + 4 * HOUR).unwrap();
    assert_eq!(backend.launched().len(), 2);
    assert_eq!(removed_workers(&backend), std::slice::from_ref(&worker));
}

#[test]
fn a_reader_that_never_launched_leaves_job_unpaused() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("unlaunchedreaderunpaused");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    backend.fail_launches(limit + 10);

    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    host.arc().poke();
    host.arc().drained();

    let status = host.status(calls::Status {});
    assert!(
        !status.slot.paused,
        "reader launch failure must not pause the job"
    );
    assert_eq!(backend.failed_launches(), limit + 1);
    assert!(backend.readers().is_empty());
    let events = host.events(calls::Events { since: None });
    let faults = events
        .iter()
        .filter(|e| {
            matches!(
                e.fact(),
                Fact::Faulted {
                    op: HostOp::Session,
                    ..
                }
            )
        })
        .count();
    assert_eq!(
        faults,
        limit + 1,
        "every launch failure (including on allowed relaunches) must be recorded: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e.fact(), Fact::Engine(Said::ReadingDropped))),
        "expected ReadingDropped event, got {events:?}"
    );

    // Resuming at the same HEAD clears the spent look so a person can retry reading.
    backend.fail_launches(0);
    host.resume();
    assert_eq!(backend.readers().len(), 1);
    host.read();
    assert_eq!(backend.launched().len(), 1);
}

#[test]
fn a_worker_that_reported_uncarried_is_not_relaunched() {
    let repo = Repo::new("uncarriednorelaunch");
    let backend = FakeBackend::new();
    backend.measure_progress(BOUND);
    let (host, first) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&first), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &first, "first\n"),
        Taken::default()
    );

    // A person hand-edits the page, starting a carry back.
    repo.write(PAGE, &page("hand edit\n"));
    commit(&repo, "Hand edit page");
    host.poke();
    let before = backend.launched().len();
    let worker = backend.launched().last().unwrap().0.clone();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();

    // The worker reports that the edit cannot be carried, opening Decision::Uncarried.
    let report = Report::Open {
        targets: Vec::new(),
        at: PAGE.parse().unwrap(),
        kind: ReportKind::UNSATISFIABLE,
        text: non_blank("cannot carry the hand edit"),
        suggested: sent("Revert or let it give way."),
    };
    host.arc()
        .finding(&Caller::worker(&worker), calls::Finding { report })
        .unwrap();
    host.arc().drained();
    let decisions = host.status(calls::Status {}).slot.decisions;
    let go_on = decisions
        .iter()
        .find(|d| matches!(d, Decision::Uncarried { .. }))
        .expect("Decision::Uncarried is open")
        .offers()
        .into_iter()
        .find(|offer| matches!(offer, Decided::GoOn { .. }))
        .expect("Uncarried offers GoOn");

    // Silent past bound, blocked, and idle do not relaunch a worker waiting on Decision::Uncarried.
    let start = Instant::now();
    backend.progress(&worker);
    host.observe_workers_at(start).unwrap();
    host.observe_workers_at(start + HOUR).unwrap();
    backend.set_state(&worker, SessionState::Blocked);
    host.observe_workers_at(start + 2 * HOUR).unwrap();
    backend.set_state(&worker, SessionState::Idle);
    host.observe_workers_at(start + 2 * HOUR + MINUTE).unwrap();
    host.observe_workers_at(start + 2 * HOUR + 2 * MINUTE)
        .unwrap();
    assert_eq!(backend.launched().len(), before);
    assert!(
        host.status(calls::Status {})
            .slot
            .decisions
            .iter()
            .any(|d| matches!(d, Decision::Uncarried { .. }))
    );

    // Once the person lets the edit give way, going silent past the bound relaunches the worker.
    host.decide_engine(go_on).unwrap();
    backend.set_state(&worker, SessionState::Working);
    host.observe_workers_at(start + 3 * HOUR).unwrap();
    host.observe_workers_at(start + 4 * HOUR).unwrap();
    assert_eq!(backend.launched().len(), before + 1);
}

#[test]
fn a_worker_launch_failure_records_each_attempts_fault_before_sticking() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("workerlaunchfaults");
    // Commit the design before starting the host so planning starts directly with no reader launch.
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    let backend = FakeBackend::new();
    backend.fail_launches(limit + 10);
    let host = repo.start(&backend);
    host.arc().drained();

    assert_eq!(backend.failed_launches(), limit + 1);
    assert!(backend.launched().is_empty());
    let events = host.events(calls::Events { since: None });
    let faults = events
        .iter()
        .filter(|e| {
            matches!(
                e.fact(),
                Fact::Faulted {
                    op: HostOp::Session,
                    ..
                }
            )
        })
        .count();
    assert_eq!(
        faults,
        limit + 1,
        "expected one session fault per failed launch attempt: {events:?}"
    );
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    assert!(matches!(&decisions[0], Decision::Stuck { .. }));
}

#[test]
fn a_handed_task_whose_session_disappears_raises_ended_stall_and_retires_on_relaunch() {
    let repo = Repo::new("handedgone");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    assert!(Disk::exists(&dir));

    // Pause before submit so the task stays in Handed while its session disappears.
    host.pause(calls::Pause {});
    host.arc()
        .submit(
            &Caller::worker(&worker),
            calls::Submit {
                summary: sent("empty handback"),
                ..calls::Submit::default()
            },
        )
        .unwrap();
    host.arc().drained();
    assert_eq!(host.status(calls::Status {}).crew.len(), 1);

    backend.lose(&worker);
    host.observe_workers().unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(host.status(calls::Status {}).crew.len(), 1);

    host.observe_workers().unwrap();
    let stalls = open_stalls(&host);
    assert_eq!(
        stalls.len(),
        1,
        "vanished session holding a Handed task must raise Stall::Ended for a person"
    );
    let stall_id = stalls[0];
    let event = host
        .events(calls::Events { since: None })
        .into_iter()
        .find(|e| e.id() == stall_id)
        .expect("open stall event");
    assert!(
        matches!(
            event.fact(),
            Fact::Stalled { worker: who, stall: Stall::Ended } if *who == worker
        ),
        "{event:?}"
    );
    assert_eq!(
        host.status(calls::Status {}).slot.decisions,
        [] as [Decision; 0]
    );
    assert_eq!(host.status(calls::Status {}).crew.len(), 1);
    assert_eq!(removed_workers(&backend), []);

    // Person chooses relaunch on the stall: the seat closes and the session and its runtime record retire.
    host.decide_event(stall_id, EventChoice::Relaunch { model: None })
        .unwrap();
    assert_eq!(open_stalls(&host), Vec::<EventId>::new());
    assert_eq!(host.status(calls::Status {}).crew.len(), 0);
    assert_eq!(removed_workers(&backend), [worker]);
    assert!(!Disk::exists(&dir));

    // Resuming runs the judge; the empty submission is sent back and launches a replacement worker.
    host.resume();
    assert_eq!(backend.launched().len(), 2);
}

#[test]
fn a_task_that_loses_its_worker_on_assignment_sticks_after_relaunch_bound() {
    let limit = fair_carry::HOST_RELAUNCHES as usize;
    let repo = Repo::new("lostassign");
    let backend = FakeBackend::new();
    let (host, first) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&first), calls::Brief {})
        .unwrap();
    assert_eq!(
        finish(&repo, &backend, &host, &first, "first\n"),
        Taken::default()
    );
    assert_eq!(host.status(calls::Status {}).slot.change, None);

    // Lose the idle seat session before a second change assigns it, so Effect::Wake(for_task: true) fails
    // and triggers working -> needs_worker via Owner::unwoken; then lose each replacement worker until past the bound.
    backend.lose(&first);
    repo.write("design/notes/pub.fair", &notes("notes2"));
    common::commit_all(repo.path());
    host.arc().poke();
    host.arc().drained();
    // Reader reads the edit and plans the second change; handle reader cleanly.
    let reader = backend.readers().last().unwrap().0.clone();
    host.brief(&Caller::worker(&reader), calls::Brief {})
        .unwrap();
    host.reading(
        &Caller::worker(&reader),
        calls::Reading {
            given: fair_project::Given {
                kinds: std::collections::BTreeMap::from([(
                    fair_base::fixed!(RepoPath, "design/notes/pub.fair"),
                    fair_base::EditKind::TechnicalChange,
                )]),
                origins: std::collections::BTreeMap::new(),
                intent: sent("Rename note"),
                polish: fair_base::SentWords::default(),
                parts: Vec::new(),
            },
        },
    )
    .unwrap();
    host.arc().drained();

    // Assignment wake failed once (relaunch #1 of HOST_RELAUNCHES), launching a fresh worker.
    assert_eq!(
        host.status(calls::Status {}).slot.decisions,
        [] as [Decision; 0]
    );
    assert_eq!(backend.launched().len(), 2);

    // Losing the remaining launches up to and past HOST_RELAUNCHES sticks the task for a person.
    for attempt in 1..=limit {
        let worker = backend.launched()[attempt].0.clone();
        backend.set_state(&worker, SessionState::Stopped);
        host.observe_workers().unwrap();
        if attempt < limit {
            assert_eq!(backend.launched().len(), attempt + 2);
            assert_eq!(
                host.status(calls::Status {}).slot.decisions,
                [] as [Decision; 0]
            );
        }
    }

    assert_eq!(backend.launched().len(), limit + 1);
    let decisions = host.status(calls::Status {}).slot.decisions;
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    assert!(
        matches!(&decisions[0], Decision::Stuck { .. }),
        "expected Decision::Stuck after exhausting lost-worker bound, got {decisions:?}"
    );
}

#[test]
fn toolbox_diagnostic_is_bound_to_the_checked_workspace() {
    let repo = Repo::new("diagnostic");
    repo.write(
        "design/root.fair",
        &format!("{ROOT}deliver.check gate {{ program = \"sh\", args = [\"-c\", \"if grep -q fixed docs/notes.md; then exit 0; fi; echo src/api.rs:1: wrong; exit 1\"] }}\n"),
    );
    let backend = FakeBackend::new();
    let (host, worker) = one_worker_waiting(&repo, &backend, Duration::from_secs(60));
    let caller = Caller::worker(&worker);
    host.brief(&caller, calls::Brief {}).unwrap();
    write_outputs(&repo, &backend, &worker, "old\n");
    let diagnostic = || {
        let reply = host.check(&caller, check_call("gate")).unwrap();
        let CheckReply::Ran { result, .. } = reply else {
            panic!("check did not finish")
        };
        let (reference, file) = result.diagnostics().next().expect("gate named src/api.rs");
        assert_eq!(file.as_str(), "src/api.rs");
        calls::Finding {
            report: Report::Diagnostic {
                evidence: reference.parse().unwrap(),
                text: non_blank("Correct the API."),
            },
        }
    };
    let previous = diagnostic();
    host.drained();
    let pending = host
        .arc()
        .ties(
            &caller,
            calls::Ties {
                pending: true,
                ..Default::default()
            },
        )
        .unwrap();
    let Report::Diagnostic { evidence, .. } = &previous.report else {
        unreachable!()
    };
    assert!(
        pending.contains(&format!("src/api.rs evidence {evidence}")),
        "{pending}"
    );
    write_outputs(&repo, &backend, &worker, "changed\n");
    let err = host.finding(&caller, previous).unwrap_err().to_string();
    assert!(err.contains("matching failed check"), "{err}");
    host.finding(&caller, diagnostic()).unwrap();
    host.drained();
    assert_eq!(
        finish(&repo, &backend, &host, &worker, "fixed\n"),
        Taken::default()
    );
    host.drained();
    let log = repo.git(&["log", "--format=%B"]);
    assert!(
        log.contains("Resolve diagnostics after passing checks"),
        "{log}"
    );
    assert!(log.contains("Close src/api.rs diagnostic:gate-"), "{log}");
    let resolved = repo.git(&[
        "log",
        "-1",
        "--format=%H",
        "--grep=Resolve diagnostics after passing checks",
    ]);
    // The rows it closes are no part of the subject.
    assert_eq!(
        repo.git(&["log", "-1", "--format=%s", resolved.trim()])
            .trim(),
        "Resolve diagnostics after passing checks"
    );
    let before = repo.git(&["show", &format!("{}^:.fair/findings", resolved.trim())]);
    assert!(before.contains("Correct the API."), "{before}");
    assert!(
        !open_rows(&host)
            .iter()
            .any(|row| row.to_string().contains("diagnostic:gate-"))
    );
}

/// `worker` asks `text`.
fn asks(host: &TestHost, worker: &SessionId, text: &str) -> EventId {
    let question = sent(text);
    host.ask(&Caller::worker(worker), calls::Ask { question })
        .unwrap()
}

#[test]
fn a_turn_told_two_lines_ends_as_one_told_a_single_line() {
    let repo = Repo::new("toldtwice");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    let role = Caller::worker(&worker);
    host.brief(&role, calls::Brief {}).unwrap();
    let questions = ["Which name?", "Which place?"].map(|text| asks(&host, &worker, text));
    for question in questions {
        host.answer(question, "notes").unwrap();
    }
    // Both lines are still to be read, so the turn's end lets the worker go to read them.
    assert_eq!(host.turn_ends(&role, calls::TurnEnds {}), None);
}

/// A worker that asked and whose session then stopped, which leaves its task stuck for a person.
fn asker_gone(repo: &Repo, backend: &FakeBackend) -> (TestHost, EventId, SessionId) {
    let (host, asker) = one_worker(repo, backend);
    host.brief(&Caller::worker(&asker), calls::Brief {})
        .unwrap();
    let question = asks(&host, &asker, "Which name?");
    assert_eq!(
        host.turn_ends(&Caller::worker(&asker), calls::TurnEnds {}),
        None
    );
    backend.set_state(&asker, SessionState::Stopped);
    host.observe_workers().unwrap();
    (host, question, asker)
}

/// The worker a person's retry gives the stuck task to, with the brief it first read.
fn retried(host: &TestHost, backend: &FakeBackend) -> (SessionId, String) {
    let retry = ended_retry_offer(host).expect("the task asks a person");
    host.decide_engine(retry).unwrap();
    host.arc().drained();
    let heir = backend.launched().last().unwrap().0.clone();
    let brief = common::heard(&host.brief(&Caller::worker(&heir), calls::Brief {}).unwrap());
    (heir, brief)
}

/// Asserts that `heir`, whose first brief was `brief`, was shown the open `question`, is pushed on as it stops, and hears the answer.
fn hears_the_question_it_took_over(
    host: &TestHost,
    question: EventId,
    heir: &SessionId,
    brief: &str,
) {
    assert!(brief.contains("Which name?"), "{brief}");
    assert!(brief.contains("Not answered yet"), "{brief}");
    let role = Caller::worker(heir);
    assert_eq!(
        host.turn_ends(&role, calls::TurnEnds {}),
        Some(Told::Unreturned(Returns::Result))
    );
    let feed = host.feed(&role);
    let _ = lines(&feed);
    host.answer(question, "Use notes.").unwrap();
    let heard = lines(&feed);
    assert!(
        heard.iter().any(|line| line.contains("Use notes.")),
        "{heard:?}"
    );
}

#[test]
fn a_worker_a_person_retried_onto_the_task_hears_the_answer_to_its_open_question() {
    let repo = Repo::new("takenover");
    let backend = FakeBackend::new();
    let (host, question, asker) = asker_gone(&repo, &backend);
    let (heir, brief) = retried(&host, &backend);
    assert_ne!(heir, asker);
    hears_the_question_it_took_over(&host, question, &heir, &brief);
}

#[test]
fn a_worker_a_person_relaunched_onto_the_task_hears_the_answer_to_its_open_question() {
    let repo = Repo::new("relaunchedasker");
    let backend = FakeBackend::new();
    let (host, asker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&asker), calls::Brief {})
        .unwrap();
    let question = asks(&host, &asker, "Which name?");
    let stall = stall_unreadable(&repo, &backend, &host, &asker);
    host.decide(stall.id(), "relaunch").unwrap();
    host.arc().drained();
    let heir = backend.launched().last().unwrap().0.clone();
    assert_ne!(heir, asker);
    let brief = common::heard(&host.brief(&Caller::worker(&heir), calls::Brief {}).unwrap());
    hears_the_question_it_took_over(&host, question, &heir, &brief);
}

#[test]
fn a_worker_that_took_over_a_task_with_an_open_question_stalls_as_any_other() {
    let repo = Repo::new("takenidle");
    let backend = FakeBackend::new();
    let (host, question, _) = asker_gone(&repo, &backend);
    let (heir, _) = retried(&host, &backend);
    let launched = backend.launched().len();
    read_as(&host, &backend, &heir, SessionState::Idle, 2);
    assert_eq!(backend.launched().len(), launched + 1);
    assert!(host.event_waits(&question.to_string()).is_open());
}

#[test]
fn an_answer_given_while_no_worker_holds_the_task_is_in_the_next_workers_first_brief() {
    let repo = Repo::new("answeredunheld");
    let backend = FakeBackend::new();
    let (host, question, _) = asker_gone(&repo, &backend);
    host.answer(question, "Use notes.").unwrap();
    let (_, brief) = retried(&host, &backend);
    for said in ["Which name?", "Use notes."] {
        assert!(brief.contains(said), "{said}: {brief}");
    }
}

#[test]
fn a_question_closes_once_the_worker_that_took_over_its_task_hands_it_back() {
    let repo = Repo::new("takenfinished");
    let backend = FakeBackend::new();
    let (host, question, _) = asker_gone(&repo, &backend);
    let (heir, _) = retried(&host, &backend);
    assert_eq!(
        finish(&repo, &backend, &host, &heir, "done\n"),
        Taken::default()
    );
    host.drained();
    assert!(!host.status(calls::Status {}).open.contains(&question));
}

#[test]
fn a_question_closes_with_its_dropped_change_and_no_longer_holds_the_supervisors_turn() {
    let repo = Repo::new("droppedquestion");
    let backend = FakeBackend::new();
    let (host, question, _) = asker_gone(&repo, &backend);
    let (id, launch, _) = backend.supervisors()[0].clone();
    let supervisor = Caller::launched(&id, launch.name());
    let held = host.turn_ends(&supervisor, calls::TurnEnds {});
    assert!(
        matches!(&held, Some(Told::SupervisorOpen(open)) if open.contains(&question)),
        "{held:?}"
    );

    let drops = (host.status(calls::Status {}).slot.decisions.iter())
        .flat_map(Decision::offers)
        .find(|offer| matches!(offer, Decided::Drop { .. }))
        .expect("a stuck task offers to drop its change");
    host.decide_engine(drops).unwrap();
    host.arc().drained();
    assert!(!host.status(calls::Status {}).open.contains(&question));
    assert_eq!(host.turn_ends(&supervisor, calls::TurnEnds {}), None);
}

/// A host whose newest settled range `launch_next` gave a reviewer that listed its tools and read its brief.
fn one_reviewer(repo: &Repo, backend: &FakeBackend) -> (TestHost, SessionId) {
    let host = repo.start(backend);
    settle_on(repo, backend, &host, "First.");
    let reviewer = launch_next(&host);
    host.roles(&Caller::worker(&reviewer), calls::Tools {})
        .unwrap();
    review_brief(&host, &reviewer);
    (host, reviewer)
}

/// The reviewer that runs.
fn reviewing(host: &TestHost) -> Option<SessionId> {
    host.status(calls::Status {})
        .reviewer
        .map(|status| status.id)
}

/// The stalls raised about `worker`, oldest first.
fn stalls_of(host: &TestHost, worker: &SessionId) -> Vec<Stall> {
    (host.events(calls::Events { since: None }).iter())
        .filter_map(|event| match event.fact() {
            Fact::Stalled { worker: who, stall } if who == worker => Some(*stall),
            _ => None,
        })
        .collect()
}

#[test]
fn a_reviewer_that_stops_without_its_review_is_sent_back_once_then_its_review_ends() {
    let repo = Repo::new("stoppedreviewer");
    let backend = FakeBackend::new();
    let (host, reviewer) = one_reviewer(&repo, &backend);
    let start = |range: String| range.split_once("..").map(|(from, _)| from.to_owned());
    let range = start(newest_range(&host, &backend));
    let role = Caller::worker(&reviewer);
    let row = Report::Open {
        targets: Vec::new(),
        at: "note".parse().unwrap(),
        kind: ReportKind::UNSATISFIABLE,
        text: non_blank("The note says nothing."),
        suggested: fair_base::SentWords::default(),
    };
    host.arc()
        .finding(&role, calls::Finding { report: row })
        .unwrap();
    host.drained();
    let rows = open_rows(&host);
    assert_eq!(rows.len(), 1);

    assert_eq!(
        host.turn_ends(&role, calls::TurnEnds {}),
        Some(Told::Unreturned(Returns::Review))
    );
    assert_eq!(reviewing(&host).as_ref(), Some(&reviewer));
    let person = host.feed(&Caller::default());
    assert_eq!(host.turn_ends(&role, calls::TurnEnds {}), None);
    host.drained();
    assert_eq!(reviewing(&host), None);
    assert!(Fake::removed(&backend).contains(&reviewer));
    assert_eq!(stalls_of(&host, &reviewer), [Stall::Undone]);
    let heard = feed_events(&person);
    assert!(
        (heard.iter()).any(|event| matches!(event.fact(), Fact::Stalled { .. })),
        "{heard:?}"
    );
    assert_eq!(open_rows(&host), rows);
    assert_ne!(launch_next(&host), reviewer);
    assert_eq!(start(newest_range(&host, &backend)), range);
}

#[test]
fn an_idle_reviewer_has_as_many_passes_as_a_worker_and_then_its_review_ends() {
    let repo = Repo::new("idlereviewer");
    let backend = FakeBackend::new();
    let (host, reviewer) = one_reviewer(&repo, &backend);
    read_as(&host, &backend, &reviewer, SessionState::Idle, 1);
    assert_eq!(reviewing(&host).as_ref(), Some(&reviewer));
    read_as(&host, &backend, &reviewer, SessionState::Idle, 1);
    assert_eq!(reviewing(&host), None);
    assert_eq!(stalls_of(&host, &reviewer), [Stall::Idle]);
}

#[test]
fn a_blocked_reviewer_ends_its_review_and_an_event_says_why() {
    let repo = Repo::new("blockedreviewer");
    let backend = FakeBackend::new();
    let (host, reviewer) = one_reviewer(&repo, &backend);
    read_as(&host, &backend, &reviewer, SessionState::Blocked, 1);
    assert_eq!(reviewing(&host), None);
    assert_eq!(stalls_of(&host, &reviewer), [Stall::Blocked]);
}

#[test]
fn a_paused_reviewer_is_left_alone_and_is_told_what_it_owes_after_the_resume() {
    let repo = Repo::new("pausedreviewer");
    let backend = FakeBackend::new();
    let (host, reviewer) = one_reviewer(&repo, &backend);
    let role = Caller::worker(&reviewer);
    let feed = host.feed(&role);
    let _ = lines(&feed);
    host.pause(calls::Pause {});
    assert_eq!(host.turn_ends(&role, calls::TurnEnds {}), None);
    read_as(&host, &backend, &reviewer, SessionState::Idle, 4);
    read_as(&host, &backend, &reviewer, SessionState::Blocked, 1);
    assert_eq!(reviewing(&host).as_ref(), Some(&reviewer));
    assert_eq!(stalls_of(&host, &reviewer), []);
    assert_eq!(lines(&feed), [] as [String; 0]);

    host.resume();
    read_as(&host, &backend, &reviewer, SessionState::Idle, 2);
    assert_eq!(
        lines(&feed),
        [common::render_told(&Told::Unreturned(Returns::Review))]
    );
    assert_eq!(reviewing(&host).as_ref(), Some(&reviewer));
    read_as(&host, &backend, &reviewer, SessionState::Idle, 2);
    assert_eq!(reviewing(&host), None);
    assert_eq!(stalls_of(&host, &reviewer), [Stall::Idle]);
}

#[test]
fn a_worker_whose_wake_fails_on_a_resume_leaves_its_edits_to_the_next() {
    let repo = Repo::new("failedwake");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    common::write_page(&workspace(&repo, &backend, &worker), "half done\n");
    host.pause(calls::Pause {});
    backend.lose(&worker);
    host.resume();
    host.arc().drained();
    let second = backend.launched().last().unwrap().0.clone();
    assert_ne!(second, worker, "another session took the task");
    host.brief(&Caller::worker(&second), calls::Brief {})
        .unwrap();
    let page = common::text_of(workspace(&repo, &backend, &second).join(PAGE)).unwrap();
    assert!(page.contains("half done"), "{page}");
}

#[test]
fn a_new_file_a_worker_staged_past_an_ignore_rule_outlives_its_failed_wake() {
    let repo = Repo::new("failedwakestaged");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    let dir = workspace(&repo, &backend, &worker);
    common::write(repo.path().join(".git/info/exclude"), &format!("/{PAGE}\n"));
    common::write_page(&dir, "half done\n");
    common::git_in(&dir, &["add", "--force", PAGE]);
    host.pause(calls::Pause {});
    backend.lose(&worker);
    host.resume();
    host.arc().drained();
    let second = backend.launched().last().unwrap().0.clone();
    assert_ne!(second, worker, "another session took the task");
    host.brief(&Caller::worker(&second), calls::Brief {})
        .unwrap();
    let page = common::text_of(workspace(&repo, &backend, &second).join(PAGE)).unwrap();
    assert!(page.contains("half done"), "{page}");
}

#[test]
fn a_blocked_worker_whose_task_is_handed_back_raises_one_stall_that_stays_open() {
    let repo = Repo::new("blockedhanded");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.pause(calls::Pause {});
    host.arc()
        .submit(
            &Caller::worker(&worker),
            calls::Submit {
                summary: sent("empty handback"),
                ..calls::Submit::default()
            },
        )
        .unwrap();
    host.arc().drained();
    backend.set_state(&worker, SessionState::Blocked);
    for _ in 0..3 {
        host.observe_workers().unwrap();
        assert_eq!(
            (stuck_events(&host).len(), open_stalls(&host).len()),
            (1, 1)
        );
    }
    host.decide(open_stalls(&host)[0], "relaunch").unwrap();
    host.arc().drained();
    assert_eq!(removed_workers(&backend), [worker]);
}

#[test]
fn a_supervisor_that_cannot_launch_waits_on_a_persons_relaunch() {
    let repo = Repo::new("supervisor-unlaunched");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    host.ask(
        &Caller::worker(&worker),
        calls::Ask {
            question: sent("Which name?"),
        },
    )
    .unwrap();
    backend.fail_launches(9);
    for _ in 0..3 {
        host.observe_workers().unwrap();
    }
    assert_eq!(backend.failed_launches(), 1, "one launch, and no other");
    let held: Vec<EventId> = (open_stalls(&host).into_iter())
        .filter(|id| host.event_choices(&id.to_string()) == ["relaunch"])
        .collect();
    assert_eq!(held.len(), 1);
    backend.fail_launches(0);
    host.decide(held[0], "relaunch").unwrap();
    host.observe_workers().unwrap();
    assert_eq!(backend.supervisors().len(), 1);
}

#[test]
fn work_waits_for_the_save_of_the_move_that_asked_it() {
    let repo = Repo::new("unsavedwork");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    let state = RuntimeDir::of(repo.path()).path().join("state.jsonl");
    let written = common::text_of(&state).unwrap();
    fair_os::Disk::remove_file(&state).unwrap();
    fair_os::Disk::make_dir(&state).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let _ = host.arc().poke_sent();
    // Each step of the work that no save holds back asks the next, up to the launch.
    for _ in 0..40 {
        let _ = host.status(calls::Status {});
        std::thread::sleep(Duration::from_millis(25));
    }
    let reading = host.status(calls::Status {}).reading;
    assert_eq!(reading, None, "no saved state names the reader");
    host.pause(calls::Pause {});
    fair_os::Disk::remove_dir(&state).unwrap();
    common::write(&state, &written);
    host.resume();
    host.poke();
    assert_eq!(backend.launched().len(), 1);
}

#[test]
fn work_that_panics_ends_the_host_and_a_start_goes_on() {
    let repo = Repo::new("panickedwork");
    let backend = FakeBackend::new();
    let host = repo.start(&backend);
    backend.panic_launch();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let _ = host.arc().poke_sent();
    host.arc().drained();
    assert!(host.observe_workers().is_err(), "the host ended");
    drop(host);
    let host = repo.start(&backend);
    host.poke();
    let faults: Vec<String> = (host.events(calls::Events { since: None }).iter())
        .filter(|event| matches!(event.fact(), Fact::Faulted { .. }))
        .map(common::event_text)
        .collect();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].contains("launch panicked"), "{faults:?}");
    assert_eq!(backend.launched().len(), 1, "the task's session launched");
}

#[test]
fn a_launch_the_crew_does_not_list_works_no_task_of_the_serving_session() {
    let repo = Repo::new("unlistedlaunch");
    let backend = FakeBackend::new();
    let host = common::in_session(repo.path(), backend.index()).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let _ = task(&host);
    let unlisted = Caller::launched(
        &"gone".parse().unwrap(),
        &"fair-0a1b2c3d-s9".parse().unwrap(),
    );
    assert!(host.brief(&unlisted, calls::Brief {}).is_err());
    host.brief(&Caller::default(), calls::Brief {}).unwrap();
}

/// A host that holds each slow read of `held` for the test, once its one reader read its brief.
fn reader_held(
    repo: &Repo,
    backend: &FakeBackend,
    held: &[SlowKind],
) -> (TestHost, SlowWork, SessionId) {
    let slow = SlowWork::holding(held);
    let options = common::queued(backend.index(), false, slow.clone());
    let host = started_with(repo.path(), backend, options);
    host.drained();
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(repo, "Name the notes");
    host.arc().poke();
    let (reader, _) = reader_brief(&host);
    listens(&host, &reader);
    (host, slow, reader)
}

/// The session of `reader` lists its tools, so its turns are answered.
fn listens(host: &TestHost, reader: &SessionId) {
    host.roles(&Caller::worker(reader), calls::Tools {})
        .unwrap();
}

/// The check of a reading, as slow work a test holds.
const CHECKS_READING: SlowKind = SlowKind::Read(fair_base::ReadKind::READING);

/// Sets the state `observe` reports for `worker` and runs `n` observe passes, each with no reading handed in by the test host.
fn passes(
    host: &TestHost,
    backend: &FakeBackend,
    worker: &SessionId,
    state: SessionState,
    n: usize,
) {
    backend.set_state(worker, state);
    for _ in 0..n {
        host.arc().observe_workers().unwrap();
        host.drained();
    }
}

/// Hands in a reading that gives no kinds, which its check refuses, and gives its number.
fn hand_no_kinds(host: &TestHost, reader: &SessionId) -> String {
    let given = common::reading("Nothing changed.", &[]);
    let of = (host.arc())
        .reading(&Caller::worker(reader), calls::Reading { given })
        .unwrap();
    host.drained();
    of.to_string()
}

/// The line that refuses reading `of` for giving no kinds.
fn no_kinds_refused(of: u32) -> String {
    format!(
        "Reading {of} refused: the reading gives no kinds, while the span changes files. If it is your newest, fix it and call reading again."
    )
}

/// The line the end of the turn of `worker` answers with.
fn turn_end(host: &TestHost, worker: &SessionId) -> Option<String> {
    (host.turn_ends(&Caller::worker(worker), calls::TurnEnds {}))
        .map(|told| common::render_told(&told))
}

#[test]
fn a_reader_hears_each_refusal_by_number_and_is_left_alone_while_one_is_judged() {
    let repo = Repo::new("readerrefused");
    let backend = FakeBackend::new();
    let (host, slow, reader) = reader_held(&repo, &backend, &[CHECKS_READING]);
    let feed = host.feed(&Caller::worker(&reader));
    let _ = lines(&feed);
    assert_eq!(hand_no_kinds(&host, &reader), "1");
    // Judged: the end of its turn says nothing, however often it stops or is found idle.
    assert_eq!(turn_end(&host, &reader), None);
    assert_eq!(turn_end(&host, &reader), None);
    passes(&host, &backend, &reader, SessionState::Idle, 4);
    passes(&host, &backend, &reader, SessionState::Working, 1);
    assert_eq!(removed_workers(&backend), []);
    assert_eq!(lines(&feed), [] as [String; 0]);

    run_held(&host, &slow, CHECKS_READING);
    assert_eq!(lines(&feed), [no_kinds_refused(1)]);
    // The line woke it between turns, and its end without a reading repeats it.
    assert_eq!(turn_end(&host, &reader), Some(no_kinds_refused(1)));

    assert_eq!(hand_no_kinds(&host, &reader), "2");
    assert_eq!(turn_end(&host, &reader), None);
    assert_eq!(turn_end(&host, &reader), None);
    run_held(&host, &slow, CHECKS_READING);
    assert_eq!(turn_end(&host, &reader), Some(no_kinds_refused(2)));

    // A second stop relaunches: the new reader got no refusal, and counts on.
    assert_eq!(turn_end(&host, &reader), None);
    host.drained();
    let (next, _) = reader_brief(&host);
    listens(&host, &next);
    assert_ne!(next, reader);
    assert_eq!(
        turn_end(&host, &next),
        Some(common::render_told(&Told::Unreturned(Returns::Read)))
    );
    let feed = host.feed(&Caller::worker(&next));
    let _ = lines(&feed);
    assert_eq!(hand_no_kinds(&host, &next), "3");
    // A reading that arrives while one is judged alone gets a verdict.
    assert_eq!(hand_no_kinds(&host, &next), "4");
    run_held(&host, &slow, CHECKS_READING);
    assert_eq!(lines(&feed), [no_kinds_refused(4)]);
}

#[test]
fn a_reader_opened_after_a_refusal_no_reader_heard_is_not_told_it() {
    let repo = Repo::new("readergone");
    let backend = FakeBackend::new();
    let (host, slow, reader) = reader_held(&repo, &backend, &[CHECKS_READING]);
    assert_eq!(hand_no_kinds(&host, &reader), "1");
    backend.lose(&reader);
    host.arc().observe_workers().unwrap();
    host.drained();
    run_held(&host, &slow, CHECKS_READING);
    let (next, _) = reader_brief(&host);
    listens(&host, &next);
    assert_ne!(next, reader);
    assert_eq!(
        turn_end(&host, &next),
        Some(common::render_told(&Told::Unreturned(Returns::Read)))
    );
    assert_eq!(hand_no_kinds(&host, &next), "2");
}

/// Hands in a reading whose check then fails, as git's objects are gone while it runs.
fn hand_to_a_failing_check(repo: &Repo, host: &TestHost, slow: &SlowWork, reader: &SessionId) {
    let notes = ("design/notes/pub.fair", EditKind::Instructions);
    let given = common::reading("Notes get a name.", &[notes]);
    (host.arc())
        .reading(&Caller::worker(reader), calls::Reading { given })
        .unwrap();
    host.drained();
    let objects = repo.path().join(".git/objects");
    let aside = repo.path().join(".git/objects-aside");
    Disk::rename(&objects, &aside).unwrap();
    run_held(host, slow, CHECKS_READING);
    Disk::rename(&aside, &objects).unwrap();
    assert!(
        (host.events(calls::Events { since: None }).iter()).any(|event| matches!(
            event.fact(),
            Fact::Engine(Said::Failed { read, .. }) if *read == fair_base::ReadKind::READING
        )),
        "the check did not fail"
    );
}

#[test]
fn a_reader_whose_check_failed_is_let_go_and_the_check_asked_again() {
    let repo = Repo::new("readercheckfails");
    let backend = FakeBackend::new();
    let (host, slow, reader) = reader_held(&repo, &backend, &[CHECKS_READING]);
    hand_to_a_failing_check(&repo, &host, &slow, &reader);
    assert_eq!(turn_end(&host, &reader), None);
    passes(&host, &backend, &reader, SessionState::Idle, 2);
    assert!(Fake::removed(&backend).contains(&reader));
    assert!(slow.finish(CHECKS_READING), "the check is asked again");
}

#[test]
fn a_lifted_limit_asks_a_failed_check_again_and_tells_its_reader_nothing() {
    let repo = Repo::new("readercheckagain");
    let backend = FakeBackend::new();
    let (host, slow, reader) = reader_held(&repo, &backend, &[CHECKS_READING]);
    hand_to_a_failing_check(&repo, &host, &slow, &reader);
    let feed = host.feed(&Caller::worker(&reader));
    let _ = lines(&feed);
    lift_a_limit(&host, &backend, &reader);
    assert_eq!(lines(&feed), [] as [String; 0]);
    assert!(slow.finish(CHECKS_READING), "the check is not asked again");
    host.drained();
    assert_eq!(
        lines(&feed),
        [common::render_told(&Told::Engine(Tell::Ended(
            TaskEnded::Done
        )))]
    );
}

/// Ends the usage limit `worker` waits on, which the next pass finds lifted.
fn lift_a_limit(host: &TestHost, backend: &FakeBackend, worker: &SessionId) {
    let (held, reset) = held_and_reset();
    backend.limit(worker, Some(held));
    passes(host, backend, worker, SessionState::Idle, 1);
    backend.limit(worker, Some(reset));
    passes(host, backend, worker, SessionState::Idle, 1);
}

#[test]
fn a_lifted_limit_repeats_a_readers_refusal() {
    let repo = Repo::new("readerlimit");
    let backend = FakeBackend::new();
    let (host, _, reader) = reader_held(&repo, &backend, &[]);
    let feed = host.feed(&Caller::worker(&reader));
    assert_eq!(hand_no_kinds(&host, &reader), "1");
    let _ = lines(&feed);
    lift_a_limit(&host, &backend, &reader);
    assert_eq!(lines(&feed), [no_kinds_refused(1)]);
}

#[test]
fn a_line_that_says_nothing_was_returned_goes_as_the_reading_arrives() {
    let repo = Repo::new("readerstale");
    let backend = FakeBackend::new();
    let (host, _, reader) = reader_held(&repo, &backend, &[CHECKS_READING]);
    lift_a_limit(&host, &backend, &reader);
    assert_eq!(hand_no_kinds(&host, &reader), "1");
    let unreturned = common::render_told(&Told::Unreturned(Returns::Read));
    let heard = lines(&host.feed(&Caller::worker(&reader)));
    assert!(!heard.contains(&unreturned), "{heard:?}");
}

#[test]
fn a_reading_refused_in_the_call_is_repeated_unless_an_earlier_one_is_being_judged() {
    let repo = Repo::new("readercall");
    let backend = FakeBackend::new();
    let (host, slow, reader) = reader_held(&repo, &backend, &[CHECKS_READING]);
    let role = Caller::worker(&reader);
    let unresolved = || {
        let mut given = common::reading("Nothing changed.", &[]);
        let commit = "code:0000000000000000000000000000000000000000";
        (given.origins).insert(commit.parse().unwrap(), fair_base::CommitOrigin::Here);
        calls::Reading { given }
    };
    assert!(host.arc().reading(&role, unresolved()).is_err());
    host.drained();
    let said = turn_end(&host, &reader).unwrap();
    assert!(
        said.starts_with("Your last call of reading was refused:"),
        "{said}"
    );

    assert_eq!(hand_no_kinds(&host, &reader), "1");
    assert!(host.arc().reading(&role, unresolved()).is_err());
    run_held(&host, &slow, CHECKS_READING);
    assert_eq!(turn_end(&host, &reader), None);
    assert_eq!(turn_end(&host, &reader), Some(no_kinds_refused(1)));
}

#[test]
fn a_reviewer_whose_end_was_refused_in_the_call_hears_why() {
    let repo = Repo::new("reviewercall");
    let backend = FakeBackend::new();
    let (host, reviewer) = one_reviewer(&repo, &backend);
    let role = Caller::worker(&reviewer);
    host.pause(calls::Pause {});
    let end = calls::Reviewed {
        end: ReviewEnd::default(),
    };
    assert!(host.arc().reviewed(&role, end).is_err());
    host.resume();
    let said = turn_end(&host, &reviewer).unwrap();
    assert!(
        said.starts_with("Your last call of reviewed was refused:"),
        "{said}"
    );
}

#[test]
fn a_worker_woken_or_let_off_a_limit_hears_the_newest_refusal_of_its_result() {
    let repo = Repo::new("workerrefused");
    let backend = FakeBackend::new();
    let (host, worker) = one_worker(&repo, &backend);
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    write_outputs(&repo, &backend, &worker, "first\n");
    let stuck = stall_unreadable(&repo, &backend, &host, &worker);
    // The refused call is saved with the crew, so a host started again still repeats it.
    drop(host);
    let host = repo.start(&backend);
    let said = turn_end(&host, &worker).unwrap();
    assert!(
        said.starts_with("Your last call of submit was refused:"),
        "{said}"
    );
    let dir = workspace(&repo, &backend, &worker);
    common::write(dir.join("stray.txt"), "landed\n");
    let (of, _) = hand_again(&host, &worker);
    assert_eq!(of.to_string(), "1");
    let feed = host.feed(&Caller::worker(&worker));
    let _ = lines(&feed);
    host.decide(stuck.id(), "wake").unwrap();
    let woken = lines(&feed);
    assert!(woken[0].starts_with("Submit 1: sent back"), "{woken:?}");
    lift_a_limit(&host, &backend, &worker);
    let lifted = lines(&feed);
    assert!(lifted[0].starts_with("Submit 1: sent back"), "{lifted:?}");
}

#[test]
fn a_persons_wake_of_a_worker_being_judged_tells_it_nothing() {
    let repo = Repo::new("wakejudged");
    let backend = FakeBackend::new();
    let judges = SlowKind::Read(fair_base::ReadKind::JUDGE);
    let slow = SlowWork::holding(&[judges]);
    let options = common::queued(backend.index(), false, slow);
    let host = started_with(repo.path(), &backend, options);
    host.drained();
    let (host, worker) = worker_on(&repo, &backend, host);
    host.drained();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    write_outputs(&repo, &backend, &worker, "first\n");
    let stuck = stall_unreadable(&repo, &backend, &host, &worker);
    let _ = finished_call(&host.arc(), &worker).unwrap();
    host.drained();
    let feed = host.feed(&Caller::worker(&worker));
    let _ = lines(&feed);
    let woken = backend.woken().len();
    host.decide(stuck.id(), "wake").unwrap();
    assert_eq!(backend.woken().len(), woken + 1);
    assert_eq!(lines(&feed), [] as [String; 0]);
}

#[test]
fn a_finding_is_refused_by_its_number_after_a_second_was_reported() {
    let repo = Repo::new("findingnumber");
    let backend = FakeBackend::new();
    let reports = SlowKind::Read(fair_base::ReadKind::REPORT);
    let slow = SlowWork::holding(&[reports]);
    let options = common::queued(backend.index(), false, slow.clone());
    let host = started_with(repo.path(), &backend, options);
    host.drained();
    let (host, worker) = worker_on(&repo, &backend, host);
    host.drained();
    let role = Caller::worker(&worker);
    host.brief(&role, calls::Brief {}).unwrap();
    let report = |targets: &[&str]| calls::Finding {
        report: Report::Open {
            targets: targets.iter().map(|t| t.parse().unwrap()).collect(),
            at: "note".parse().unwrap(),
            kind: ReportKind::UNSATISFIABLE,
            text: non_blank("The note says nothing."),
            suggested: fair_base::SentWords::default(),
        },
    };
    let feed = host.feed(&role);
    let _ = lines(&feed);
    let numbered = |call| {
        let of = host.arc().finding(&role, call).unwrap().unwrap();
        host.drained();
        of.to_string()
    };
    assert_eq!(numbered(report(&["design/notes/pub.fair"])), "1");
    assert_eq!(numbered(report(&[])), "2");
    run_held(&host, &slow, reports);
    let heard = lines(&feed);
    assert!(heard[0].starts_with("Finding 1 refused: "), "{heard:?}");
    assert!(heard[1].starts_with("Finding 2 saved as `"), "{heard:?}");
}

#[test]
fn a_serving_sessions_refused_reading_is_told_by_its_number_at_its_next_step() {
    let repo = Repo::new("insessionrefused");
    let host = common::in_session(repo.path(), given()).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    let next = host.step(calls::Step {}).unwrap().next;
    assert!(
        matches!(next, NextStep::Task { task: None, .. }),
        "{next:?}"
    );
    let given = common::reading("Nothing changed.", &[]);
    host.reading(&Caller::default(), calls::Reading { given })
        .unwrap();
    let told = host.step(calls::Step {}).unwrap().told;
    let lines: Vec<String> = told.iter().map(common::render_told).collect();
    assert_eq!(lines, [no_kinds_refused(1)]);
}

#[test]
fn a_call_refused_while_a_result_is_judged_leaves_that_result_to_its_verdict() {
    let repo = Repo::new("judgedcall");
    let backend = FakeBackend::new();
    let judges = SlowKind::Read(fair_base::ReadKind::JUDGE);
    let slow = SlowWork::holding(&[judges]);
    let options = common::queued(backend.index(), false, slow.clone());
    let host = started_with(repo.path(), &backend, options);
    host.drained();
    let (host, worker) = worker_on(&repo, &backend, host);
    host.drained();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    write_outputs(&repo, &backend, &worker, "first\n");
    let dir = workspace(&repo, &backend, &worker);
    common::write(dir.join("stray.txt"), "landed\n");
    let _ = finished_call(&host.arc(), &worker).unwrap();
    host.drained();
    assert!(finished_call(&host.arc(), &worker).is_err());
    run_held(&host, &slow, judges);
    assert_eq!(turn_end(&host, &worker), None);
    let said = turn_end(&host, &worker).unwrap();
    assert!(said.starts_with("Submit 1: sent back"), "{said}");
}

#[test]
fn a_reading_whose_arguments_do_not_read_is_what_the_end_of_the_turn_says() {
    let repo = Repo::new("unreadargs");
    let backend = FakeBackend::new();
    let (served, _socket) = common::served(
        repo.path(),
        &backend,
        common::options(backend.index(), false),
    );
    served.poke();
    let host = TestHost::new(served, repo.path());
    host.arc().drained();
    repo.write("design/notes/pub.fair", &notes("notes"));
    commit(&repo, "Name the notes");
    host.arc().poke();
    let (reader, _) = reader_brief(&host);
    listens(&host, &reader);
    // An older refusal, which the newer one replaces.
    let mut given = common::reading("Nothing changed.", &[]);
    let commit = "code:0000000000000000000000000000000000000000";
    (given.origins).insert(commit.parse().unwrap(), fair_base::CommitOrigin::Here);
    let older = (host.arc()).reading(&Caller::worker(&reader), calls::Reading { given });
    assert!(older.is_err());

    let user = scratch_dir().join(format!("fair-user-unread-{}", std::process::id()));
    let user = UserDir::at(user);
    user.note(&Disk::resolved(repo.path()).unwrap().unwrap())
        .unwrap();
    let plugin = fair_mcp::Plugin::new(
        Arc::new(fair_agent::FakeSession::new(Some(reader.clone()), None)),
        user,
        Arc::new(common::jobs(&backend)),
        common::said("arm the feed"),
    );
    let call = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"reading","arguments":{"intent":1}}}"#;
    let input = std::io::Cursor::new(format!("{call}\n"));
    let mut replies = Vec::new();
    plugin
        .serve(
            repo.path(),
            None,
            fair_os::WakingLines::over(input),
            &mut replies,
        )
        .unwrap();
    let failed = br#""isError":true"#;
    assert!(
        replies.windows(failed.len()).any(|part| part == failed),
        "the call was not refused"
    );

    let said = turn_end(&host, &reader).unwrap();
    assert!(
        said.starts_with("Your last call of reading was refused: invalid:")
            && !said.contains("0000000"),
        "{said}"
    );
}

/// Returns once `slow` holds `count` pieces.
fn holds_pieces(slow: &SlowWork, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while slow.waiting().len() < count {
        assert!(Instant::now() < deadline, "{:?}", slow.waiting());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_call_refused_after_a_parallel_one_was_taken_leaves_that_one_to_its_verdict() {
    let repo = Repo::new("parallelcalls");
    let backend = FakeBackend::new();
    let judges = SlowKind::Read(fair_base::ReadKind::JUDGE);
    let slow = SlowWork::holding(&[SlowKind::HandIn, judges]);
    let options = common::queued(backend.index(), false, slow.clone());
    let host = started_with(repo.path(), &backend, options);
    host.drained();
    let (host, worker) = worker_on(&repo, &backend, host);
    host.drained();
    host.brief(&Caller::worker(&worker), calls::Brief {})
        .unwrap();
    write_outputs(&repo, &backend, &worker, "first\n");
    let dir = workspace(&repo, &backend, &worker);
    common::write(dir.join("stray.txt"), "landed\n");
    let submit = || {
        let (host, worker) = (host.arc(), worker.clone());
        std::thread::spawn(move || finished_call(&host, &worker))
    };
    let first = submit();
    holds_pieces(&slow, 1);
    let second = submit();
    holds_pieces(&slow, 2);
    assert!(slow.finish(SlowKind::HandIn));
    assert!(slow.finish(SlowKind::HandIn));
    assert!(first.join().unwrap().is_ok());
    assert!(second.join().unwrap().is_err());
    run_held(&host, &slow, judges);
    assert_eq!(turn_end(&host, &worker), None);
    let said = turn_end(&host, &worker).unwrap();
    assert!(said.starts_with("Submit 1: sent back"), "{said}");
}

/// The pages of two designs, `notes` and `door`, each a deliverable, with a check of the door's that holds its design as first written.
fn two_pages(name: &str) -> (Repo, Arc<Host>) {
    let repo = Repo::new(name);
    let host = common::in_session(repo.path(), given()).unwrap();
    repo.write("design/root.fair", &format!("{ROOT}{DOOR_DOC}"));
    repo.write("design/notes/pub.fair", &notes("notes"));
    repo.write("design/door/pub.fair", &door("door"));
    common::commit_all(repo.path());
    (repo, host)
}

/// The `door` folder, its one node saying `name`, and a check that holds it says `door`.
fn door(name: &str) -> String {
    format!(
        "# fair\nrecord gate {{ text: text = \"{name}\" }}\ndeliver.check shut {{ program = \"grep\", args = [\"-q\", \"= .door.\", \"design/door/pub.fair\"] }}\n"
    )
}

/// Does every task `host` gives, writing `text` in each page, until the job settles, and gives how many of them wrote the notes and the door.
fn carry_all(host: &Host, text: &str) -> (usize, usize) {
    let mut wrote = (0, 0);
    loop {
        match host.step(calls::Step {}).unwrap().next {
            NextStep::Stands { stands, .. } => {
                assert_eq!(stands, JobStands::Settled);
                return wrote;
            }
            NextStep::Task { task: None, .. } => {
                let kinds = [("design/notes/pub.fair", EditKind::Instructions)];
                let given = common::reading("The test's edit.", &kinds);
                host.reading(&Caller::default(), calls::Reading { given })
                    .unwrap();
            }
            NextStep::Task {
                workspace, brief, ..
            } => {
                let brief = common::heard(&brief);
                if brief.contains("in `docs/door.md`") {
                    wrote.1 += 1;
                } else {
                    wrote.0 += 1;
                }
                submit_named(host, &workspace, &brief, text);
            }
        }
    }
}

/// What the checkout at HEAD holds of the door: its page, and each line of the carried state that names it.
fn door_carried(repo: &Repo) -> String {
    let kept = repo.git(&["grep", "--no-color", "-e", "door", "HEAD", "--", ".fair"]);
    let page = repo.git(&["show", "HEAD:docs/door.md"]);
    let lines: Vec<&str> = (kept.lines())
        .map(|line| line.trim_start_matches(|c| c != ':'))
        .collect();
    format!("{page}\n{}", lines.join("\n"))
}

#[test]
fn what_a_limited_host_leaves_out_keeps_its_outputs_and_its_record_and_stays_owed() {
    let (repo, host) = two_pages("limited");
    assert_eq!(carry_all(&host, "first\n"), (1, 1));
    host.finish(common::MERGE).unwrap();
    drop(host);
    let before = door_carried(&repo);
    assert!(before.contains("first"), "{before}");

    let host = common::in_session_on(repo.path(), given(), &["notes_guide"]).unwrap();
    repo.write("design/notes/pub.fair", &notes("jottings"));
    repo.write("design/door/pub.fair", &door("hatch"));
    common::commit_all(repo.path());
    // It settles though the door's check fails, which is no check of its deliverables.
    assert_eq!(carry_all(&host, "second\n"), (1, 0));
    assert!(
        repo.git(&["show", &format!("HEAD:{PAGE}")])
            .contains("second")
    );
    assert_eq!(door_carried(&repo), before);
    let status = host.status(calls::Status {});
    assert_eq!(
        status.deliverables.map(|active| active.to_string()),
        Some("notes_guide".to_owned())
    );
    let ran = host
        .check(&Caller::default(), check_call("design"))
        .unwrap();
    let CheckReply::Ran { result, .. } = ran else {
        panic!("the design check ran: {ran:?}");
    };
    let said = excerpt(&result);
    assert!(
        said.contains("Checked for the deliverables notes_guide alone."),
        "{said}"
    );
    host.finish(common::MERGE).unwrap();
    drop(host);

    // A full host owes the door with no new commit, and owes the notes nothing.
    let host = common::in_session(repo.path(), given()).unwrap();
    let (_, workspace, brief) = task(&host);
    assert!(brief.contains("in `docs/door.md`"), "{brief}");
    submit_named(&host, &workspace, &brief, "third\n");
    assert!(matches!(
        host.step(calls::Step {}).unwrap().next,
        NextStep::Stands { .. }
    ));
}

#[test]
fn a_limited_host_reads_an_edit_of_what_it_leaves_out_with_no_reader() {
    let (repo, host) = two_pages("limitedread");
    assert_eq!(carry_all(&host, "first\n"), (1, 1));
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = common::in_session_on(repo.path(), given(), &["notes_guide"]).unwrap();
    repo.write("docs/door.md", "# Door\n\n## Door\n\nby hand\n");
    common::commit_all(repo.path());
    // The step gives neither a reading nor a task.
    let next = host.step(calls::Step {}).unwrap().next;
    assert!(
        matches!(
            next,
            NextStep::Stands {
                stands: JobStands::Settled,
                ..
            }
        ),
        "{next:?}"
    );
    assert_eq!(
        host.status(calls::Status {}).unread,
        Vec::<fair_project::OnLine>::new()
    );
}

#[test]
fn a_start_on_a_line_with_no_row_yet_says_to_format_the_design() {
    let repo = Repo::new("newline");
    repo.write("design/notes/pub.fair", &notes("notes"));
    let line =
        "# fair\nvia deliver.design { path = \"..\", about = \"Notes that somebody keeps.\" }\n";
    common::write(repo.path().join("design/asked.fair"), line);
    repo.git(&["add", "--all"]);
    repo.git(&["commit", "--quiet", "-m", "Have the design questioned"]);
    let started = common::in_session_on(repo.path(), given(), &["design"]);
    let refused = started.map_err(Error::from).err().unwrap().to_string();
    assert!(refused.contains("`fairbanks design fmt`"), "{refused}");

    repo.write("design/asked.fair", line);
    repo.git(&["add", "--all"]);
    repo.git(&["commit", "--quiet", "-m", "Give the line its row"]);
    let host = common::in_session_on(repo.path(), given(), &["design"]).unwrap();
    let ask = common::ask(r#"{"layers":["critique"]}"#).unwrap();
    host.run(&Caller::default(), calls::RunCarry { ask })
        .unwrap();
}

#[test]
fn a_start_refuses_a_word_that_names_nothing_and_a_job_keeps_the_deliverables_it_ran_on() {
    let repo = Repo::new("refusedwords");
    repo.write("design/notes/pub.fair", &notes("notes"));
    repo.git(&["add", "--all"]);
    repo.git(&["commit", "--quiet", "-m", "The notes"]);
    let branch = || repo.git(&["branch", "--show-current"]);
    let words = |started: Result<Arc<Host>, fair_host::Error>| {
        let crossed = started.map_err(Error::from);
        match crossed {
            Err(Error::Refused(refused)) => refused,
            other => panic!("expected a refusal, got {:?}", other.err()),
        }
    };
    let refused = words(common::in_session_on(repo.path(), given(), &["no.such"]));
    let CallRefused::NamesNoDeliverable {
        word,
        kinds,
        deliverables,
    } = refused
    else {
        panic!("{refused:?}");
    };
    assert_eq!(word, "no.such");
    assert_eq!(kinds, ["page"]);
    assert_eq!(deliverables, ["notes_guide"]);
    // A kind that the design has no deliverable of leaves a host nothing to do.
    let refused = words(common::in_session_on(
        repo.path(),
        given(),
        &["page", "design"],
    ));
    assert!(
        matches!(&refused, CallRefused::NamesNoDeliverable { word, .. } if word == "design"),
        "{refused:?}"
    );
    assert_eq!(branch(), "main", "a refused start starts nothing");

    let host = common::in_session_on(repo.path(), given(), &["page"]).unwrap();
    repo.write("design/notes/pub.fair", &notes("notes"));
    common::commit_all(repo.path());
    task(&host);
    drop(host);
    let refused = words(common::in_session_on(
        repo.path(),
        given(),
        &["notes_guide"],
    ));
    let CallRefused::DeliverablesRan(ran_on) = &refused else {
        panic!("{refused:?}");
    };
    assert_eq!(
        ran_on.as_ref().map(ToString::to_string),
        Some("page".to_owned())
    );
    // A start that names none takes the job's own.
    let host = common::in_session(repo.path(), given()).unwrap();
    let kept = host.status(calls::Status {}).deliverables;
    assert_eq!(
        kept.map(|active| active.to_string()),
        Some("page".to_owned())
    );
}

#[test]
fn a_limited_host_asks_a_reader_for_an_edit_of_what_it_works_on() {
    let (repo, host) = two_pages("limitedowned");
    assert_eq!(carry_all(&host, "first\n"), (1, 1));
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = common::in_session_on(repo.path(), given(), &["notes_guide"]).unwrap();
    repo.write(PAGE, &page("by hand\n"));
    common::commit_all(repo.path());
    let next = host.step(calls::Step {}).unwrap().next;
    assert!(
        matches!(next, NextStep::Task { task: None, .. }),
        "{next:?}"
    );
}

#[test]
fn a_hand_edit_a_limited_host_leaves_out_is_taken_by_the_next_host_that_works_on_it() {
    let (repo, host) = two_pages("leftoutedit");
    assert_eq!(carry_all(&host, "first\n"), (1, 1));
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = common::in_session_on(repo.path(), given(), &["notes_guide"]).unwrap();
    repo.write("docs/door.md", "# Door\n\n## Door\n\nby hand\n");
    common::commit_all(repo.path());
    assert!(matches!(
        host.step(calls::Step {}).unwrap().next,
        NextStep::Stands { .. }
    ));
    // The limited host lands after the edit, which moves the carry record past it.
    repo.write("design/notes/pub.fair", &notes("jottings"));
    common::commit_all(repo.path());
    assert_eq!(carry_all(&host, "second\n"), (1, 0));
    assert!(repo.read(".fair/findings").contains("left-out-edit"));
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = common::in_session(repo.path(), given()).unwrap();
    let next = host.step(calls::Step {}).unwrap().next;
    let NextStep::Task { brief, .. } = next else {
        panic!("the edit is owed: {next:?}");
    };
    let brief = common::heard(&brief);
    assert!(brief.contains("docs/door.md"), "{brief}");
}

#[test]
fn a_hand_edit_a_limited_host_leaves_out_of_a_tooled_project_is_taken_once_its_branch_merged() {
    const DOOR: &str = "docs/door.md";
    let repo = Repo::shared("tooledleftout");
    repo.write(DOOR, "# Door\n\n## Door\n\nfirst\n");
    repo.git(&["add", "--all"]);
    repo.git(&["commit", "--quiet", "-m", "Add the door"]);
    let one = Job::add(&repo, "job1");
    one.write("design/root.fair", &format!("{ROOT}{DOOR_DOC}"));
    one.write(SETTINGS, TOOLED);
    one.write("design/notes/pub.fair", &notes("notes"));
    one.write("design/door/pub.fair", &door("door"));
    let host = common::in_session(&one.0, given()).unwrap();
    carry_all(&host, "first\n");
    host.finish(common::MERGE).unwrap();
    drop(host);

    let two = Job::add(&repo, "job2");
    let host = common::in_session_on(&two.0, given(), &["notes_guide"]).unwrap();
    two.write(DOOR, "# Door\n\n## Door\n\nby hand\n");
    common::git_in(
        &two.0,
        &["commit", "--quiet", "--all", "-m", "Edit the door"],
    );
    two.write("design/notes/pub.fair", &notes("jottings"));
    let all = calls::Commit {
        message: None,
        paths: Vec::new(),
    };
    host.commit(all).unwrap();
    assert_eq!(carry_all(&host, "second\n"), (1, 0));
    assert!(repo_file(&two.0, ".fair/findings").contains("left-out-edit:"));
    squash(&repo, "job2", &[]);
    host.finish(common::MERGE).unwrap();
    drop(host);

    let three = Job::add(&repo, "job3");
    let host = common::in_session(&three.0, given()).unwrap();
    let next = host.step(calls::Step {}).unwrap().next;
    let NextStep::Task { brief, .. } = next else {
        panic!("the edit is owed: {next:?}");
    };
    let brief = common::heard(&brief);
    assert!(brief.contains(DOOR), "{brief}");
}

#[test]
fn a_limited_host_whose_word_a_rename_orphans_fails_its_design_check() {
    let (repo, host) = two_pages("orphaned");
    assert_eq!(carry_all(&host, "first\n"), (1, 1));
    host.finish(common::MERGE).unwrap();
    drop(host);

    let host = common::in_session_on(repo.path(), given(), &["notes_guide"]).unwrap();
    let renamed = format!("{ROOT}{DOOR_DOC}").replace("notes_guide", "jotter_guide");
    repo.write("design/root.fair", &renamed);
    common::commit_all(repo.path());
    let ran = host
        .check(&Caller::default(), check_call("design"))
        .unwrap();
    let CheckReply::Ran { result, .. } = ran else {
        panic!("the design check ran: {ran:?}");
    };
    let said = excerpt(&result);
    assert!(
        said.contains("`notes_guide` names no deliverable"),
        "{said}"
    );
}
