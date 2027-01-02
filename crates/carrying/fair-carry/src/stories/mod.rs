//! The engine's stories at its public interface, against real git in
//! temporary repositories and the stories' own target, driven by a host
//! that does what each answer says and nothing else: a design carried
//! through its plan, tiles, layers, a worker's seat and its checks to a land
//! and a settle; a person's edit read, followed and carried across a restart
//! that resumes the land under way, which the journal reads back unmoved, so
//! it is built again; a deliverable the design drops removed at a land, but
//! for what a person edited; a project adopted as it stands, its design and
//! code read as often whatever its size, and its pass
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
mod designing;
mod left_out;
mod note;
mod questioning;
mod recorded;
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
    Action, Carrying, CheckedFor, Checking, Decided, Decision, Engine, GivenIndex, Handed, Head,
    IndexSource, LayerWords, Next, Owe, ReaderStart, Rerun, Room, Row, Said, SavedCarrying,
    SavedParts, SeatId, SeatMove, SessionEnd, StageKey, Start, TaskHolder, TaskId, TaskStart, Tell,
    Verdict,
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
use fair_run::{CheckAsk, CheckOn, CheckResult, Checks, Hear, RunNumber};
use fair_ties::{CodeRole, TieRole, TieRows as _};
use note::{BATCH, COUNT, DECIDED, KEPT, LIB, LIST, LISTED, SUMMARY, StoryLayer};

/// The design every story with one deliverable starts from: one note deliverable and one node.
const PROJECT: &str =
    "# fair 1.0\nvia deliver.note { path = \"../notes\" }\nenum color = red | green\n";

/// The files of a design with `count` note deliverables, each in a folder of its own with a node, and of their outputs as they stand, `list` and `summary` in each, when given.
fn notes(count: usize, outputs: Option<(&str, &str)>) -> Vec<(String, String)> {
    let mut files = vec![(
        "design/project.fair".to_owned(),
        "# fair 1.0\nenum color = red | green\n".to_owned(),
    )];
    for at in 0..count {
        files.push((
            format!("design/part{at}/note.fair"),
            format!("# fair\nvia deliver.note {{ path = \"../notes{at}\" }}\nenum shade{at} = light | dark\n"),
        ));
        if let Some((list, summary)) = outputs {
            files.push((format!("notes{at}/{LIST}"), list.to_owned()));
            files.push((format!("notes{at}/{SUMMARY}"), summary.to_owned()));
        }
    }
    files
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

/// A run that exited with `code` and printed `out`.
fn ended(code: i32, out: &str) -> End {
    End::fake(
        By::Exit(Exit::Code(code)),
        Printed::fake(Emitted::whole(&Whole(out.to_owned())), Emitted::empty()),
    )
}

/// `text` as a worker sent it.
fn sent(text: &str) -> fair_base::SentWords {
    fair_base::SentWords::for_test(text)
}

/// Writes `text` whole to the file at `at`.
fn write(at: &Path, text: &str) {
    at.write_whole(&Whole(text.to_owned())).unwrap();
}

/// The plain words of each refusal.
fn refusals(refused: &[LayerWords]) -> Vec<String> {
    (refused.iter())
        .map(|said| fair_base::Plainly(said).to_string())
        .collect()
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
        let notes = note::StoryNotes {
            asks: None,
            sheet_room: None,
            back: true,
            tied: false,
            shapes: note::ShapeReads::default(),
            heard: note::Heard::default(),
            refusals: note::Refusals::default(),
            findings: note::Findings::Left,
        };
        Story::with(files, runs, notes)
    }

    /// Runs `read`, one engine read, and keeps the most times it read one stage's shape over one revision.
    fn measured<T>(&self, read: impl FnOnce() -> T) -> T {
        self.shapes.most();
        let read = read();
        self.most.set(self.most.get().max(self.shapes.most()));
        read
    }

    /// As [`Story::new`], with the target `notes`.
    fn with(files: &[(String, String)], runs: Vec<End>, notes: note::StoryNotes) -> Story {
        let shapes = notes.shapes.clone();
        let heard = notes.heard.clone();
        Story::with_target(files, runs, Box::new(notes), shapes, heard)
    }

    /// As [`Story::new`], with an explicit target and its read counters.
    fn with_target(
        files: &[(String, String)],
        runs: Vec<End>,
        target: Box<dyn fair_layer::Target>,
        shapes: note::ShapeReads,
        heard: note::Heard,
    ) -> Story {
        let queue = Mutex::new(VecDeque::from(runs));
        Story::with_target_script(files, target, shapes, heard, move |_| {
            queue
                .lock()
                .unwrap()
                .pop_front()
                .expect("a run the story scripts")
        })
    }

    /// As [`Story::with_target`], with a deterministic per-command runner closure.
    fn with_target_script(
        files: &[(String, String)],
        target: Box<dyn fair_layer::Target>,
        shapes: note::ShapeReads,
        heard: note::Heard,
        script: impl Fn(&fair_os::Run) -> End + Send + Sync + 'static,
    ) -> Story {
        let dir = fair_os::Scratch::new().unwrap();
        git(dir.path(), &["init", "-q", "-b", "main"]);
        git(dir.path(), &["config", "user.name", "Ann"]);
        git(dir.path(), &["config", "user.email", "ann@example.com"]);
        for (path, text) in files {
            let at = dir.path().join(path);
            fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
            write(&at, text);
        }
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-q", "-m", "Start"]);
        let index = GivenIndex::default();
        let engine = Engine::new(&[target])
            .unwrap()
            .indexed_by(IndexSource::Given(index.clone()));
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_CARRY_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(engine.kinds().clone(), caller).unwrap();
        let repo = Repository::open(dir.path(), &opening).unwrap();
        let runner = Arc::new(Scripted::new(move |run| {
            let end = script(run);
            if end.by().verdict().passed() {
                let args: Vec<&std::ffi::OsStr> = run.command().get_args().collect();
                if args.first().copied() == Some(std::ffi::OsStr::new("doc"))
                    && let Some(target_dir) = run
                        .command()
                        .get_envs()
                        .find_map(|(k, v)| (k == "CARGO_TARGET_DIR").then_some(v).flatten())
                {
                    let pkg = args
                        .windows(2)
                        .find_map(|w| {
                            (w[0] == "-p")
                                .then(|| {
                                    <fair_form::Whole as fair_form::Format>::read_os(w[1])
                                        .ok()
                                        .map(|p| p.0.replace('-', "_"))
                                })
                                .flatten()
                        })
                        .unwrap_or_else(|| "pkg".to_owned());
                    let idx = std::path::Path::new(target_dir)
                        .join("doc")
                        .join(pkg)
                        .join("index.html");
                    if let Some(parent) = idx.parent() {
                        let _ = fair_os::Disk::make_dir(parent);
                    }
                    let _ = idx.write_whole(&fair_form::Whole("<html>ok</html>".to_owned()));
                }
            }
            Ok(end)
        }));
        let checks = Checks::of(
            engine.design_check(),
            &repo,
            CheckLimits::default(),
            runner.clone(),
        );
        let claim = Repository::claim(dir.path()).unwrap().unwrap();
        let branch = repo.writer(&claim).unwrap().job_branch().unwrap();
        let story = Story {
            dir,
            engine,
            index,
            repo,
            runner,
            checks,
            branch,
            shapes,
            most: std::cell::Cell::new(0),
            heard,
            workers: (fair_os::Scratch::new().unwrap(), std::cell::Cell::new(0)),
        };
        story.key("Key the design", None);
        story
    }

    /// A repository whose design is [`PROJECT`].
    fn one(runs: Vec<End>) -> Story {
        Story::new(
            &[("design/project.fair".to_owned(), PROJECT.to_owned())],
            runs,
        )
    }

    /// Writes each file of `files`, or removes it for `None`, and commits as a person, the design keyed.
    fn edit(&self, files: &[(&str, Option<&str>)], message: &str) -> ViewCommit {
        let before = self.head();
        for (path, text) in files {
            let at = self.dir.path().join(path);
            match text {
                Some(text) => {
                    fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
                    write(&at, text);
                }
                None => fair_os::Disk::remove_file(&at).unwrap(),
            }
        }
        git(self.dir.path(), &["add", "-A"]);
        git(self.dir.path(), &["commit", "-q", "-m", message]);
        self.key(message, Some(&before))
    }

    /// Writes the ids table fmt gives the head's design, keeping the keys of the design at `since`, and commits it.
    fn key(&self, message: &str, since: Option<&ViewCommit>) -> ViewCommit {
        let head = self.head();
        let at = self.repo.at(&head).unwrap();
        let since = since.map(|since| self.repo.at(since).unwrap());
        let since = since.as_ref().and_then(|since| since.design().ok());
        let formatted = at.design().unwrap().fmt(since).unwrap();
        let design = fair_base::RepoDir::from(&fair_base::FolderPath::top());
        fair_project::DesignWrites::from(formatted)
            .write(&self.dir.path().join(design.path_text()))
            .unwrap();
        git(self.dir.path(), &["add", "-A"]);
        if !git(self.dir.path(), &["status", "--porcelain"]).is_empty() {
            git(
                self.dir.path(),
                &["commit", "-q", "-m", &format!("Key: {message}")],
            );
        }
        self.head()
    }

    /// Formats the checkout's design as a person's formatter does: each file as fmt writes it, and a row minted for each node no row keys, by the files as the person left them.
    fn format_checkout(&self) {
        let top = self.dir.path().join("design");
        let mut files = Vec::new();
        for path in fair_os::Disk::files_under(&top, |_| false).unwrap() {
            let name = path.strip_prefix(&top).unwrap().as_os_str();
            let file = fair_base::Spelt::<DesignFile>::of_os(name).unwrap();
            if file.as_text().is_some() {
                let text = fair_os::Disk::read::<fair_lang::DesignText>(&path).unwrap();
                files.push((file, text.present().unwrap().unwrap()));
            }
        }
        let kinds = self.engine.kinds().clone();
        let declarations = fair_lang::Declarations::new(kinds, Vec::new()).unwrap();
        let std = fair_lang::Std::load(&declarations).unwrap();
        let design = fair_lang::Design::load(&std, files.into_iter().collect());
        fair_project::DesignWrites::from(design.fmt(None).unwrap())
            .write(&top)
            .unwrap();
    }

    fn head(&self) -> ViewCommit {
        self.repo.head().unwrap()
    }

    /// The text of `path` in the tree `start`'s worker begins from.
    fn text_from(&self, start: &TaskStart, path: &RepoPath) -> Option<String> {
        read_text(&self.repo.at(&start.input).unwrap(), path)
    }

    /// The text `commit` holds at `path`.
    fn text(&self, commit: &ViewCommit, path: &RepoPath) -> Option<String> {
        let read = self
            .repo
            .at(commit)
            .unwrap()
            .read_as::<Whole>(path)
            .unwrap();
        read.present().unwrap().map(|Whole(text)| text)
    }

    /// The path of `file` in the notes deliverable's folder.
    fn notes(file: &InDeliverable) -> RepoPath {
        format!("notes/{file}").parse().unwrap()
    }

    /// The key of the notes deliverable at `commit`.
    fn notes_key(&self, commit: &ViewCommit) -> fair_base::NodeKey {
        let at = self.repo.at(commit).unwrap();
        let design = at.design().unwrap();
        let notes = design.deliverables().iter().next();
        notes.expect("the notes deliverable").key
    }

    /// The path of `file` in the part of the notes deliverable's `list` stage, which writes it.
    fn kept(&self, commit: &ViewCommit, file: &RepoPath) -> RepoPath {
        let notes = self.notes_key(commit);
        format!(".fair/{KEPT}/{notes}/list/{file}").parse().unwrap()
    }

    /// The file a worker of `stage` writes: its pass's batch, or its summary, in its deliverable's folder.
    fn file_of(&self, stage: &StageKey) -> RepoPath {
        let at = self.repo.at(&self.head()).unwrap();
        let design = at.design().unwrap();
        let deliverables = design.deliverables();
        let mut worked = (deliverables.of(&note::NOTE)).chain(deliverables.of(&note::DRAFT));
        let own = worked.find(|one| one.deliverable().key == stage.deliverable);
        let folder = own.unwrap().ships();
        let file = if stage.layer == StoryLayer::Pass.name() {
            &BATCH
        } else {
            &SUMMARY
        };
        format!("{folder}{file}").parse().unwrap()
    }

    /// The diff that writes `text` at `path`.
    fn writing(&self, path: RepoPath, text: &str) -> Diff {
        let file = TreeFile {
            mode: FileMode::File,
            blob: self.repo.put(&Whole(text.to_owned())).unwrap(),
        };
        Diff::from([(path, Some(file))])
    }

    /// A fresh worker worktree checked out at `start.input`.
    fn workspace(&self, start: &TaskStart) -> std::path::PathBuf {
        let (workers, count) = &self.workers;
        count.set(count.get() + 1);
        let dir = workers.path().join(count.get().to_string());
        let branch = format!("fair/worker-{}", count.get())
            .parse::<BranchName>()
            .unwrap();
        let claim = Repository::claim(self.dir.path()).unwrap().unwrap();
        let writer = self.repo.writer(&claim).unwrap();
        writer
            .reset_worktree(&dir, &branch, &start.input, &LocalFiles::default())
            .unwrap();
        dir
    }

    /// The workspace a worker of the task `start` names hands back, which `carrying` holds: a worktree of its input with `diff` written over it, as it stands, saying `summary`.
    fn handed(&self, carrying: &Carrying, start: &TaskStart, diff: Diff, summary: &str) -> Handed {
        let dir = self.workspace(start);
        for (path, file) in &diff {
            let at = dir.join(path.as_str());
            match file {
                Some(file) => {
                    fair_os::Disk::make_dir(at.parent().unwrap()).unwrap();
                    let Some(text) = self
                        .repo
                        .read::<Whole>(&file.blob)
                        .unwrap()
                        .present()
                        .unwrap()
                    else {
                        panic!("{} is text", file.blob);
                    };
                    at.write_whole(&text).unwrap();
                }
                None => fair_os::Disk::remove_file(&at).unwrap(),
            }
        }
        let worktree = self.repo.worktree(&dir).unwrap();
        let standing = worktree.standing(&LocalFiles::default()).unwrap();
        let over = (&start.input, &standing);
        Handed {
            on: CheckOn::standing(&self.repo, &dir, &LocalFiles::default()).unwrap(),
            kept: (carrying.handed_edits(&self.engine, &self.repo, start.task, over, &diff))
                .unwrap(),
            diff,
            originals: Diff::new(),
            submitted: Submitted {
                summary: sent(summary),
                ..Submitted::default()
            },
        }
    }

    /// Runs `ask` in the checks' pool to its result, as the host's check queue does.
    fn check(&self, ask: &CheckAsk) -> fair_run::CheckResult {
        let (tx, rx) = mpsc::channel();
        let hear = Hear::new(move |result| tx.send(result).unwrap());
        self.checks.start(ask, RunNumber::from(1), hear);
        rx.recv().unwrap()
    }

    /// The key of the node named `name` at the head.
    fn node(&self, name: &str) -> fair_base::NodeKey {
        let at = self.repo.at(&self.head()).unwrap();
        at.design()
            .unwrap()
            .resolve(&name.parse().unwrap())
            .unwrap()
    }

    /// The key of the source deliverable at the head.
    fn source(&self) -> fair_base::NodeKey {
        let at = self.repo.at(&self.head()).unwrap();
        let design = at.design().unwrap();
        let lib = fair_base::fixed!(RepoPath, "src/lib.rs");
        (design.deliverables().of(&note::SOURCE))
            .find(|source| source.ships().join(&fair_base::fixed!(RepoPath, "lib.rs")) == lib)
            .expect("the source deliverable")
            .deliverable()
            .key
    }

    /// The key of the one deliverable whose scope holds the node `node` at the head, which a row of no code of it speaks for.
    fn holder(&self, node: fair_base::NodeKey) -> fair_base::NodeKey {
        let at = self.repo.at(&self.head()).unwrap();
        let design = at.design().unwrap();
        let part = design.part(&fair_base::PartKey::Section(node)).unwrap();
        let holders: Vec<fair_base::NodeKey> = (design.deliverables().iter())
            .filter(|one| design.holds_part(one, part))
            .map(|one| one.key)
            .collect();
        let [holder] = holders[..] else {
            panic!("one deliverable holds {node}: {holders:?}");
        };
        holder
    }

    /// Commits, as a person, the table that ties `shade` to its function in `src/lib.rs`, and gives the commit.
    fn tie_shade(&self) -> ViewCommit {
        let row = format!(
            "# fair-ties 1\n{}\t{}:lib.rs\tshade\tcarries\tworker\n",
            self.node("shade"),
            self.source()
        );
        let ties = RepoPath::from(&DesignFile::Ties);
        self.edit(&[(ties.as_str(), Some(row.as_str()))], "Tie shade")
    }

    /// The rows of `node` the head's table holds, as lines.
    fn rows_of(&self, node: fair_base::NodeKey) -> Vec<String> {
        let tip = self.repo.at(&self.head()).unwrap();
        let table = tip.ties().unwrap();
        (table.of_node(node))
            .map(|(tie, _)| fair_base::Word::word(tie).to_string())
            .collect()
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
    /// Number of reads this host ran that took several imports at once.
    imports_read: usize,
    /// The failures the next judge and import reads give in place of their answers, in order.
    failing: VecDeque<crate::CarryError>,
    /// The trace of its settle.
    settles: recorded::Settles,
}

impl<'s> Host<'s> {
    /// A host started on `carrying` at the head, its job's first tip `first`, with room for two background workers.
    fn on(story: &'s Story, carrying: Carrying, first: &ViewCommit) -> Host<'s> {
        Host::failing_on(story, carrying, first, Vec::new())
    }

    /// As [`Host::on`], its first judge and import reads failing as `failing` says.
    fn failing_on(
        story: &'s Story,
        carrying: Carrying,
        first: &ViewCommit,
        failing: Vec<crate::CarryError>,
    ) -> Host<'s> {
        let mut host = Host {
            story,
            settles: recorded::Settles::of(&carrying),
            carrying,
            said: Vec::new(),
            asked: Vec::new(),
            working: BTreeMap::new(),
            verdicts: BTreeMap::new(),
            reader: None,
            freed: Vec::new(),
            reviews_opened: Vec::new(),
            supervisor_opens: 0,
            told: Vec::new(),
            held: None,
            holds: JobCommit::Change,
            steps: None,
            held_checks: None,
            checks_ran: 0,
            imports_read: 0,
            failing: failing.into(),
        };
        let head = Head::On(story.head());
        let room = Room::Background { cap: 2 };
        let fresh = (story.engine)
            .standing(&story.repo, Some(first.clone()))
            .unwrap();
        let next = (host.carrying.mover()).started(head, Some(fresh), room, false);
        host.go(next);
        host
    }

    /// A host started on a new job at the head.
    fn start(story: &'s Story) -> Host<'s> {
        Host::on(story, Carrying::default(), &story.head())
    }

    /// The host restarted on the state as it saves it.
    fn restarted(self) -> Host<'s> {
        let saved: BTreeMap<_, _> = (self.carrying.parts().into_iter())
            .map(|part| (part.key(), part.value()))
            .collect();
        let line = serde_json::to_vec(&saved).unwrap();
        let fair_form::Json(parts) = fair_form::Json::<SavedParts>::read_bytes(&line).unwrap();
        let mut read = SavedCarrying::default();
        read.apply(parts, &[]);
        let carrying = read.restore(&self.story.engine, &self.story.repo).unwrap();
        let host = Host::on(self.story, carrying, &self.story.head());
        assert!(
            !(host.said.iter()).any(|said| matches!(said, Said::Lost(_))),
            "{:?}",
            host.said
        );
        host
    }

    /// Does every action `next` and what follows it ask, until none is left.
    fn go(&mut self, next: Next) {
        let story = self.story;
        let engine = &story.engine;
        let mut queue: VecDeque<Action> = VecDeque::new();
        let mut pending = BTreeSet::new();
        self.settles.story_moved(&self.carrying);
        self.take(next, &mut queue, &mut pending);
        let mut ran = 0;
        while let Some(action) = queue.pop_front() {
            ran += 1;
            assert!(ran < 400, "the machine settles: {:?}", self.said);
            let next = match action {
                Action::Read(read) if self.steps.is_some() && read.kind() == ReadKind::STEP => {
                    pending.remove(&read.key());
                    if let Some(steps) = &mut self.steps
                        && !steps.iter().any(|held| held.key() == read.key())
                    {
                        steps.push(read);
                    }
                    continue;
                }
                Action::Read(read) => {
                    pending.remove(&read.key());
                    let imports = read.kind() == ReadKind::STEP && read.task().is_none();
                    self.imports_read += usize::from(imports);
                    let copy = self.carrying.clone();
                    let can_fail = imports || read.kind() == ReadKind::JUDGE;
                    let mut readout =
                        story.measured(|| read.run(&copy, engine, &story.repo, &story.checks));
                    if can_fail && let Some(error) = self.failing.pop_front() {
                        readout = readout.failed(error);
                    }
                    let came = readout.settle_event(&self.carrying);
                    let next = self.carrying.mover().took(readout);
                    self.settles.took(came, &self.carrying);
                    next
                }
                Action::Land(ask) => {
                    if let Some(held) = &mut self.held
                        && ask.kind().map(|k| k.0) == Some(self.holds)
                    {
                        held.push(ask);
                        continue;
                    }
                    let claim = Repository::claim(story.dir.path()).unwrap().unwrap();
                    let writer = story.repo.writer(&claim).unwrap();
                    let evidence = ask.settle_owes_rows();
                    let ran = ask.land(&writer, &story.branch);
                    let next = self.carrying.mover().landed(ran);
                    self.settles.landed(evidence, &self.carrying);
                    next
                }
                Action::Check(checking) => {
                    if let Some(held) = &mut self.held_checks {
                        held.push(checking);
                        continue;
                    }
                    for ask in checking.asks() {
                        self.checks_ran += 1;
                        let result = story.check(ask);
                        let next = self.checked(&checking, result);
                        self.take(next, &mut queue, &mut pending);
                    }
                    continue;
                }
                Action::Seat(effect) => {
                    self.seat(effect);
                    continue;
                }
                Action::Answers(_) => continue,
                Action::Head => {
                    let head = crate::Head::On(story.repo.head().unwrap());
                    let next = self.carrying.mover().seen(head);
                    self.settles.took(None, &self.carrying);
                    next
                }
            };
            self.take(next, &mut queue, &mut pending);
        }
    }

    /// What follows once `result` answers `checking`.
    fn checked(&mut self, checking: &Checking, result: CheckResult) -> Next {
        let of = checking.evidence();
        let came = self.carrying.settle_heard(of, &result);
        let next = self.carrying.mover().checked(of.clone(), result);
        self.settles.took(came, &self.carrying);
        next
    }

    /// Queues `next`'s actions, each read of a key once, and keeps what it said.
    fn take(
        &mut self,
        next: Next,
        queue: &mut VecDeque<Action>,
        pending: &mut BTreeSet<crate::ReadKey>,
    ) {
        let (actions, said) = next.into_parts();
        self.said.extend(said);
        for action in actions {
            if let Action::Read(read) = &action
                && !pending.insert(read.key())
            {
                continue;
            }
            queue.push_back(action);
        }
        self.asked = self.carrying.slot().decisions();
    }

    /// Does a session effect, as the runtime would: a verdict ends the worker's task unless it goes back.
    fn seat(&mut self, effect: SeatMove) {
        match effect {
            SeatMove::Open(Start::Task(start)) | SeatMove::Give(start) => {
                self.working.insert(start.task, start);
            }
            SeatMove::Open(Start::Reader(start)) => self.reader = Some(start),
            SeatMove::Open(Start::Reviewer(run)) => self.reviews_opened.push(run),
            SeatMove::Open(Start::Supervisor) => self.supervisor_opens += 1,
            SeatMove::Tell { to, tell } => {
                match (to, &tell) {
                    (TaskHolder::Seat(seat), Tell::Ended(_)) => {
                        self.working.retain(|_, start| start.seat != seat);
                    }
                    (TaskHolder::Seat(seat), Tell::Judged { verdict, .. }) => {
                        let task = (self.working.values())
                            .find(|start| start.seat == seat)
                            .map(|start| start.task);
                        if let Some(task) = task {
                            if !matches!(verdict, Verdict::SentBack { .. }) {
                                self.working.remove(&task);
                            }
                            self.verdicts.insert(task, verdict.clone());
                        }
                    }
                    (TaskHolder::Reader, Tell::Ended(_)) => self.reader = None,
                    _ => {}
                }
                self.told.push((to, tell));
            }
            SeatMove::Free(seat) => self.freed.push(seat),
        }
    }

    /// The watcher saw HEAD at the head.
    fn seen(&mut self) {
        let head = Head::On(self.story.head());
        let next = self.carrying.mover().seen(head);
        self.go(next);
    }

    /// Commits a person's edit, and the watcher sees it.
    fn edit(&mut self, files: &[(&str, Option<&str>)], message: &str) -> ViewCommit {
        let commit = self.story.edit(files, message);
        self.seen();
        commit
    }

    /// The reader, open, reads the edit as a technical change of the root design file.
    fn read(&mut self) {
        assert!(self.reader.is_some(), "a reader reads: {:?}", self.said);
        let given = Given {
            intent: sent("Change the design."),
            kinds: [(
                fair_base::fixed!(RepoPath, "design/project.fair"),
                EditKind::TechnicalChange,
            )]
            .into(),
            ..Given::default()
        };
        let (next, _) = (self.carrying.mover()).reading(given).unwrap();
        self.go(next);
        assert!(
            self.reader.is_none(),
            "the reading is taken: {:?}",
            self.said
        );
    }

    /// Commits a person's edit, which the reader reads and the follow follows.
    fn follow(&mut self, files: &[(&str, Option<&str>)], message: &str) -> ViewCommit {
        let commit = self.edit(files, message);
        self.read();
        commit
    }

    /// The task its seat works, of `layer`.
    fn working(&self, layer: &str) -> TaskStart {
        let tasks = self.tasks();
        (self.working.values())
            .find(|start| {
                (tasks.iter()).any(|(task, stage)| {
                    *task == start.task && stage.layer.name().as_str() == layer
                })
            })
            .unwrap_or_else(|| panic!("a task of {layer} works: {:?}", self.said))
            .clone()
    }

    /// Each task of the change in the slot, with its stage.
    fn tasks(&self) -> Vec<(TaskId, StageKey)> {
        let slot = self.carrying.slot();
        let change = slot.change().expect("a change is in the slot");
        (change.tasks().into_iter())
            .map(|view| (view.id, view.stage))
            .collect()
    }

    /// The stage of `task`.
    fn stage(&self, task: TaskId) -> StageKey {
        let tasks = self.tasks();
        let (_, stage) = tasks.into_iter().find(|(id, _)| *id == task).unwrap();
        stage
    }

    /// The answer to `start`'s worker handing back `diff` saying `summary` and stating `ties`: the move, and the read it asks, not yet run.
    fn handed(&mut self, start: &TaskStart, diff: Diff, ties: StatedTies) -> Next {
        let mut handed = (self.story).handed(&self.carrying, start, diff, "Wrote it.");
        handed.submitted.ties = ties;
        self.verdicts.remove(&start.task);
        (self.carrying.mover())
            .handed(start.task, handed)
            .unwrap()
            .0
    }

    /// `start`'s worker hands back `diff` and states `ties`; the verdict on it.
    fn hand(&mut self, start: &TaskStart, diff: Diff, ties: StatedTies) -> Verdict {
        let next = self.handed(start, diff, ties);
        self.go(next);
        self.verdict(start.task)
    }

    /// The last verdict `task`'s worker was told.
    fn verdict(&self, task: TaskId) -> Verdict {
        (self.verdicts.get(&task).cloned())
            .unwrap_or_else(|| panic!("{task} is judged: {:?}", self.said))
    }

    /// Runs a land the host held back, through the journal.
    fn land(&mut self, ask: crate::LandAsk) {
        let story = self.story;
        let ran = {
            let claim = Repository::claim(story.dir.path()).unwrap().unwrap();
            let writer = story.repo.writer(&claim).unwrap();
            ask.land(&writer, &story.branch)
        };
        let next = self.carrying.mover().landed(ran);
        self.go(next);
    }

    /// Runs the reads of tasks' steps and judges the host held back, and stops holding them.
    fn release_steps(&mut self) {
        let reads = self.steps.take().unwrap_or_default();
        let story = self.story;
        for read in reads {
            let copy = self.carrying.clone();
            let readout = read.run(&copy, &story.engine, &story.repo, &story.checks);
            let next = self.carrying.mover().took(readout);
            self.go(next);
        }
    }

    /// The change in the slot.
    fn change(&self) -> Option<crate::ChangeId> {
        self.carrying.slot().change().map(|change| change.id())
    }

    /// Hands back each working task's result of the change in the slot until it leaves the slot or none works: a carry back's with no change, every other's writing `text` as its file; each holds.
    fn work(&mut self, text: &str) {
        let change = self.change();
        while self.change() == change
            && let Some(start) = self.working.values().next().cloned()
        {
            let diff = if start.design.is_some() {
                Diff::new()
            } else {
                let file = self.story.file_of(&self.stage(start.task));
                self.story.writing(file, text)
            };
            let verdict = self.hand(&start, diff, StatedTies::default());
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }
    }

    /// As [`Host::work`], until a result is handed back that no verdict answers, since its task is stuck.
    fn work_to_stuck(&mut self, text: &str) {
        while let Some(start) = self.working.values().next().cloned() {
            let file = self.story.file_of(&self.stage(start.task));
            let diff = self.story.writing(file, text);
            let next = self.handed(&start, diff, StatedTies::default());
            self.go(next);
            if !self.verdicts.contains_key(&start.task) {
                break;
            }
        }
    }

    /// The kinds of commit that landed since the last call, each with what it landed as.
    fn landed(&mut self) -> Vec<(JobCommit, ViewCommit)> {
        let landed = (self.said.iter())
            .filter_map(|said| match said {
                Said::Landed { kind, at, .. } => Some((kind.0, at.clone())),
                _ => None,
            })
            .collect();
        self.said
            .retain(|said| !matches!(said, Said::Landed { .. }));
        landed
    }

    /// The kinds of commit that landed since the last call.
    fn landed_kinds(&mut self) -> Vec<JobCommit> {
        self.landed().into_iter().map(|(kind, _)| kind).collect()
    }

    /// Each change that began, in order.
    fn began(&self) -> Vec<crate::ChangeId> {
        (self.said.iter())
            .filter_map(|said| match said {
                Said::Began { change, .. } => Some(*change),
                _ => None,
            })
            .collect()
    }

    /// Every row the job's lands opened.
    fn opened(&self) -> Vec<Row> {
        (self.said.iter())
            .filter_map(|said| match said {
                Said::Opened(rows) => Some(rows.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }
}

#[test]
fn a_design_is_carried_through_its_layers_a_seat_and_its_checks_to_a_land_and_a_settle() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    let story = Story::new(
        &[("design/project.fair".to_owned(), project)],
        vec![
            ended(1, "notes/summary.txt:1: the summary is empty"),
            ended(0, "fine"),
            ended(0, "fine"),
        ],
    );
    // A new job's quiet tip owes a carry of what is stale: the list settles by its transform, and the summary takes a seat.
    let mut host = Host::start(&story);
    let began: Vec<String> = (host.said.iter())
        .find_map(|said| match said {
            Said::Began { tasks, .. } => Some(
                tasks
                    .iter()
                    .map(|view| view.stage.layer.to_string())
                    .collect(),
            ),
            _ => None,
        })
        .expect("a change began");
    assert_eq!(began, ["list", "summary"]);
    let start = host.working("summary");
    assert_eq!(
        start.model,
        crate::Model::of(None, Some(fair_base::Tier::LIGHT))
    );

    // The worker's own check fails in the file it writes, so the judge reuses that result and sends it back; once it passes (owed at submit time), the result holds.
    let empty = story.writing(Story::notes(&SUMMARY), "");
    let handed = story.handed(&host.carrying, &start, empty.clone(), "");
    let result = story.check(&handed.on.checks()[1]);
    let next = host
        .carrying
        .mover()
        .checked(CheckedFor::task(start.task), result);
    host.go(next);
    let Verdict::SentBack { refused } = host.hand(&start, empty, StatedTies::default()) else {
        panic!("a failing check sends the result back: {:?}", host.said);
    };
    let lines = refusals(&refused);
    assert!(
        lines.iter().any(|line| line.contains("notes/summary.txt")),
        "the worker's own check fails: {lines:?}"
    );
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // The land writes both outputs and the list's kept count, and leaves nothing stale; its settle runs the declared check, which passes, and settles the tip.
    let landed = host.landed();
    let [(JobCommit::Change, at)] = &landed[..] else {
        panic!("the change lands: {landed:?}");
    };
    assert_eq!(at, &story.head());
    assert_eq!(
        story.text(at, &Story::notes(&LIST)).as_deref(),
        Some("color\nnotes_check\n")
    );
    assert_eq!(
        story.text(at, &Story::notes(&SUMMARY)).as_deref(),
        Some("Two colors.\n")
    );
    assert_eq!(
        story.text(at, &story.kept(at, &COUNT)).as_deref(),
        Some("2")
    );
    let look = story
        .engine
        .look(&story.repo.at(at).unwrap(), Found::none())
        .unwrap();
    assert_eq!(look.stale(), []);
    assert_eq!(host.carrying.slot().settled(), Some(at));
}

#[test]
fn a_dropped_deliverable_is_removed_at_its_land_but_for_what_a_person_edited() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let landed_at = story.head();
    let count = story.kept(&landed_at, &COUNT);

    // A person edits the summary by hand and drops the deliverable from the design: the carry the edit owes has no task, and its land removes what the stage wrote.
    let design = PROJECT.replace("via deliver.note { path = \"../notes\" }\n", "");
    assert_ne!(design, PROJECT);
    host.follow(
        &[
            ("notes/summary.txt", Some("My own words.\n")),
            ("design/project.fair", Some(&design)),
        ],
        "Drop the notes",
    );
    assert!(host.landed_kinds().contains(&JobCommit::Change));
    let removed = story.head();
    assert_eq!(story.text(&removed, &Story::notes(&LIST)), None);
    assert_eq!(story.text(&removed, &count), None);
    assert_eq!(
        story.text(&removed, &Story::notes(&SUMMARY)).as_deref(),
        Some("My own words.\n")
    );
    let record = story
        .text(&removed, &fair_propagate::CarryRecord::path())
        .unwrap_or_default();
    assert!(!record.contains("/list"), "{record}");
}

#[test]
fn an_edit_is_read_followed_and_carried_across_a_restart_that_reads_its_land_back() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person adds a size; the carry the edit owes begins, and its worker writes the summary.
    host.follow(
        &[(
            "design/project.fair",
            Some(&format!("{PROJECT}enum size = small | large\n")),
        )],
        "Add a size",
    );
    host.held = Some(Vec::new());
    host.work("Two colors and two sizes.\n");

    // The land begins and the host ends before the journal moves it; a person's commit lands meanwhile.
    let held = host.held.take().unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(host.carrying.slot().phase().0, Phase::Running);
    assert!(host.carrying.slot().is_landing());
    story.edit(&[("README.md", Some("A readme.\n"))], "Add a readme");

    // The restart asks the journal of the land, which reads it unmoved, so the change builds again on the moved head and lands.
    let mut host = host.restarted();
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let landed_at = story.head();
    assert_eq!(
        story.text(&landed_at, &Story::notes(&LIST)).as_deref(),
        Some("color\nsize\n")
    );
    assert_eq!(
        story
            .text(&landed_at, &story.kept(&landed_at, &COUNT))
            .as_deref(),
        Some("2")
    );
    assert_eq!(
        story
            .text(&landed_at, &fair_base::fixed!(RepoPath, "README.md"))
            .as_deref(),
        Some("A readme.\n")
    );
    assert_eq!(host.carrying.slot().taken(), []);
}

/// Adopts a project of `count` note deliverables whose outputs stand, then runs the pass its import owes to its end, and gives how many designs the adoption read, how many code files it read, how many indexes it made, and the most times one engine read read one stage's shape over one revision.
fn adopt(count: usize) -> [u64; 4] {
    let mut files = notes(count, Some(("color\n", "Some colors.\n")));
    files.push((LIB.to_string(), "pub fn shade() {}\n".to_owned()));
    let story = Story::new(&files, Vec::new());
    let (designs, code) = (story.repo.designs_read(), story.repo.code_read());

    // The quiet tip owes an import of what stands, whose tasks run with no worker.
    let mut host = Host::start(&story);
    let tasks = (host.said.iter())
        .find_map(|said| match said {
            Said::Began { tasks, .. } => Some(tasks.len()),
            _ => None,
        })
        .unwrap();
    assert_eq!(tasks, 2 * count);
    assert_eq!(host.imports_read, 1);

    // The pass the import owes decides each folder's file with no worker and leaves each folder a batch, which its worker writes; then it ends.
    host.work("batch\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change, JobCommit::Change]);
    assert!(
        host.said
            .iter()
            .any(|said| matches!(said, Said::PassEnded(0))),
        "{:?}",
        host.said
    );
    let tip = story.head();
    let look = story
        .engine
        .look(&story.repo.at(&tip).unwrap(), Found::none())
        .unwrap();
    assert_eq!((look.stale(), look.adopted()), (Vec::new(), Vec::new()));
    for at in 0..count {
        let file = |name: &InDeliverable| format!("notes{at}/{name}").parse::<RepoPath>().unwrap();
        assert_eq!(
            story.text(&tip, &file(&DECIDED)).as_deref(),
            Some("decided\n")
        );
        assert_eq!(story.text(&tip, &file(&BATCH)).as_deref(), Some("batch\n"));
    }
    [
        story.repo.designs_read() - designs,
        story.repo.code_read() - code,
        story.index.made(),
        story.most.get(),
    ]
}

/// At 2 tasks and at 8, an adoption takes its imports by one read, reads its design once and no code file, never indexes its code, and each engine read reads a stage's shape once over each revision it reads.
#[test]
fn an_adoption_reads_its_design_once_and_no_code_at_any_size_and_its_pass_decides_what_it_left() {
    assert_eq!([adopt(1), adopt(4)], [[1, 0, 0, 1], [1, 0, 0, 1]]);
}

/// Deleting the carry record resets a repository for fresh adoption: `first_tip` stays at `head` even when later commits sit above the deletion commit.
#[test]
fn first_tip_stays_at_head_when_carry_record_was_deleted() {
    let files = notes(1, Some(("color\n", "Some colors.\n")));
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("batch\n");
    let carry = fair_propagate::CarryRecord::path();
    assert!(
        story
            .repo
            .at(&story.head())
            .unwrap()
            .blob(&carry)
            .unwrap()
            .is_some(),
        "adoption writes .fair/carry"
    );
    let _deleted = story.edit(&[(carry.as_str(), None)], "Drop stale carry");
    let head = story.edit(
        &[("notes0/extra.txt", Some("later commit\n"))],
        "Later work",
    );
    let tip = story.engine.first_tip(&story.repo, &head).unwrap();
    assert_eq!(tip, head);
}

/// Stepping back stops at a commit that did not itself change a lagging output, and stops at the last valid record if an older ancestor holds an unreadable legacy carry record.
#[test]
fn first_tip_only_steps_back_when_commit_changed_lagging_output_and_stops_before_legacy_record() {
    let files = notes(1, Some(("color\n", "Some colors.\n")));
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("batch\n");
    let carry = fair_propagate::CarryRecord::path();
    let carry_text = story.text(&story.head(), &carry).unwrap();

    // Hand-edit a carried output, then touch only the carry record in a later commit.
    let _hand_edit = story.edit(
        &[("notes0/color.txt", Some("hand edited\n"))],
        "Hand edit carried output",
    );
    let refreshed_carry = format!("{carry_text}\n");
    let carry_only = story.edit(
        &[(carry.as_str(), Some(refreshed_carry.as_str()))],
        "Touch carry record only",
    );
    // `carry_only` did not change `notes0/color.txt`, so `first_tip` stops at `carry_only`.
    assert_eq!(
        story.engine.first_tip(&story.repo, &carry_only).unwrap(),
        carry_only
    );

    // An ancestor with an unversioned legacy carry record must not fail `first_tip` when stepping back from a newer squashed commit.
    let legacy = carry_text.lines().skip(1).collect::<Vec<_>>().join("\n") + "\n";
    let _legacy_commit = story.edit(&[(carry.as_str(), Some(legacy.as_str()))], "Legacy carry");
    let squashed = story.edit(
        &[
            (carry.as_str(), Some(carry_text.as_str())),
            ("notes0/color.txt", Some("squashed edit\n")),
        ],
        "Squashed carry plus hand edit",
    );
    assert_eq!(
        story.engine.first_tip(&story.repo, &squashed).unwrap(),
        squashed
    );
}

#[test]
fn a_pass_ties_more_nodes_than_one_batch_holds_across_batches_and_asks_again_about_a_node_left_open()
 {
    const NAMES: [&str; 5] = ["alpha", "bravo", "charlie", "delta", "echo"];
    let enums = NAMES
        .map(|name| format!("enum {name} = yes | no\n"))
        .concat();
    let design = format!("# fair 1.0\nvia deliver.note {{ path = \"../notes\" }}\n{enums}");
    let files = [
        ("design/project.fair".to_owned(), design),
        (format!("notes/{LIST}"), NAMES.join("\n")),
        (format!("notes/{SUMMARY}"), "Five answers.\n".to_owned()),
    ];
    let notes = note::StoryNotes {
        asks: Some(2),
        sheet_room: None,
        back: true,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(&files, Vec::new(), notes);

    // The import adopts the notes, and the pass it owes asks about the five nodes, two to a batch. In the first round each worker ties every node its batch names but bravo; the pass asks about bravo again, and its worker ties it.
    let mut host = Host::start(&story);
    let first = host.change();
    let mut asked: Vec<(Option<crate::ChangeId>, Vec<&str>)> = Vec::new();
    for _ in 0..NAMES.len() {
        let Some(start) = host.working.values().next().cloned() else {
            break;
        };
        let brief = (host.carrying)
            .brief(&story.engine, &story.repo, start.task)
            .unwrap()
            .to_string();
        let named: Vec<&str> = (NAMES.into_iter())
            .filter(|name| brief.as_str().contains(name))
            .collect();
        let change = host.change();
        let ties = StatedTies {
            add: (named.iter())
                .filter(|name| change != first || **name != "bravo")
                .flat_map(|name| stating(name).add)
                .collect(),
            remove: Vec::new(),
        };
        asked.push((change, named));
        host.hand(&start, Diff::new(), ties);
    }
    let (mut on_first, mut later) = (Vec::new(), Vec::new());
    for (change, named) in asked {
        if change == first {
            on_first.push(named);
        } else {
            later.push(named);
        }
    }
    on_first.sort();
    let rounds = [on_first, later];
    assert_eq!(
        rounds,
        [
            vec![
                vec!["alpha", "bravo"],
                vec!["charlie", "delta"],
                vec!["echo"]
            ],
            vec![vec!["bravo"]],
        ]
    );
    assert!(host.change().is_none(), "the pass ends: {:?}", host.said);
    for name in NAMES {
        let node = story.node(name);
        assert_eq!(
            story.rows_of(node),
            [format!("{node}\t{}\t\tnone\tworker", story.holder(node))]
        );
    }
}

#[test]
fn two_pass_layers_stage_each_layers_batches_under_its_own_stage() {
    let files = [
        ("design/project.fair".to_owned(), PROJECT.to_owned()),
        (format!("notes/{LIST}"), "color\n".to_owned()),
        (format!("notes/{SUMMARY}"), "Colors.\n".to_owned()),
    ];
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let shapes = notes.shapes.clone();
    let heard = notes.heard.clone();
    let story = Story::with_target(
        &files,
        Vec::new(),
        Box::new(note::TwoPasses(notes)),
        shapes,
        heard,
    );
    let mut host = Host::start(&story);
    let mut staged_layers: Vec<String> =
        (host.carrying.slot().change().unwrap().tasks().into_iter())
            .map(|view| view.stage.layer.to_string())
            .collect();
    staged_layers.sort();
    assert_eq!(
        staged_layers,
        [
            StoryLayer::Pass.name().name().as_str(),
            StoryLayer::PassTwo.name().name().as_str()
        ]
    );
    while let Some(start) = host.working.values().next().cloned() {
        let stage = host.stage(start.task);
        let file = if stage.layer == StoryLayer::PassTwo.name() {
            format!("notes/{}", note::SECOND_BATCH)
        } else {
            format!("notes/{}", note::BATCH)
        };
        let diff = story.writing(file.parse().unwrap(), "done\n");
        host.hand(&start, diff, StatedTies::default());
    }
    assert!(
        host.change().is_none(),
        "both pass batches land: {:?}",
        host.said
    );
}

#[test]
fn a_failed_settle_is_written_again_once_and_a_pass_after_it_keeps_the_settled_seats() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    let failed = || ended(1, "notes/summary.txt:1: the summary leaves out green");
    let story = Story::new(
        &[("design/project.fair".to_owned(), project)],
        vec![
            ended(0, "fine"),
            failed(),
            ended(0, "fine"),
            failed(),
            ended(0, "fine"),
        ],
    );
    let mut host = Host::start(&story);
    host.work("Red.\n");

    // The settle's check fails in the summary, so the fix writes it again; the same failure then wakes nothing more.
    host.work("Red and green.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change, JobCommit::Change]);
    let fixed = story.head();
    assert_eq!(
        story.text(&fixed, &Story::notes(&SUMMARY)).as_deref(),
        Some("Red and green.\n")
    );
    assert!(
        (host.said.iter())
            .any(|said| matches!(said, Said::ChecksFailed { at, .. } if *at == fixed)),
        "{:?}",
        host.said
    );

    // A pass's change keeps the tiles the carry settled, so the summary's idle seat stays.
    host.freed.clear();
    let next = host.carrying.mover().owe(Owe::Pass).unwrap();
    host.go(next);
    assert_eq!(host.freed, []);
    host.work("batch\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn a_dropped_change_discards_its_results_and_lands_only_its_rows_and_a_refused_land_waits_on_a_person()
 {
    let story = Story::new(&notes(2, None), Vec::new());
    let mut host = Host::start(&story);
    assert_eq!(host.working.len(), 2);

    // A person drops the change while both summaries work: its land stops their seats, and discards every result, accepted ones included.
    let change = host.change().unwrap();
    let next = host
        .carrying
        .mover()
        .decided(Decided::Drop { change }, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    assert_eq!(host.working.len(), 0);
    assert_eq!(host.landed_kinds(), [JobCommit::Drop]);
    assert!(host.carrying.slot().change().is_none());
    let list: RepoPath = "notes0/list.txt".parse().unwrap();
    assert_eq!(story.text(&story.head(), &list), None);

    // A person asks a run, and a file in the way refuses its land; once it is gone, the person builds the land again.
    let run = Rerun::asked(
        fair_base::Speaker::Person,
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
    );
    let (_, next) = host.carrying.mover().run(run);
    host.go(next);
    let in_the_way = story.dir.path().join("notes0/summary.txt");
    fair_os::Disk::make_dir(in_the_way.parent().unwrap()).unwrap();
    write(&in_the_way, "My notes.\n");
    host.work("Light or dark.\n");
    assert!(
        (host.asked.iter()).any(|asked| matches!(asked, Decision::Conflict { .. })),
        "{:?}",
        host.said
    );
    assert_eq!(host.carrying.slot().phase().0, Phase::Conflicted);
    fair_os::Disk::remove_file(&in_the_way).unwrap();
    let change = host.change().unwrap();
    let next = host
        .carrying
        .mover()
        .decided(Decided::Rebuild { change }, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let summary: RepoPath = "notes0/summary.txt".parse().unwrap();
    assert_eq!(
        story.text(&story.head(), &summary).as_deref(),
        Some("Light or dark.\n")
    );
}

#[test]
fn a_close_of_outdated_rows_is_a_persons_choice_alone() {
    let story = Story::new(&notes(1, None), Vec::new());
    let mut host = Host::start(&story);
    let close = || Decided::CloseOutdated {
        rows: Vec::new(),
        why: fair_base::SentWords::default(),
    };
    let by_supervisor = host
        .carrying
        .mover()
        .decided(close(), fair_base::Speaker::Supervisor)
        .unwrap_err();
    assert_eq!(
        by_supervisor.found,
        crate::state::StateFound(StateFoundKind::PersonDecides)
    );
    let by_person = host
        .carrying
        .mover()
        .decided(close(), fair_base::Speaker::Person)
        .unwrap_err();
    assert_eq!(
        by_person.found,
        crate::state::StateFound(StateFoundKind::NoOutdated)
    );
}

#[test]
fn an_answer_to_an_unchanged_row_is_a_persons_choice_alone() {
    let story = Story::new(&notes(1, None), Vec::new());
    let mut host = Host::start(&story);
    let row = || "notes/a.md reported:disagreement".parse().unwrap();
    let why = fair_base::SentWords::default;
    let answers = || {
        [
            Decided::Agree {
                row: row(),
                why: why(),
            },
            Decided::Refuse {
                row: row(),
                why: why(),
            },
        ]
    };
    for answer in answers() {
        let by_supervisor = host
            .carrying
            .mover()
            .decided(answer, fair_base::Speaker::Supervisor)
            .unwrap_err();
        assert_eq!(
            by_supervisor.found,
            crate::state::StateFound(StateFoundKind::PersonDecides)
        );
    }
    for answer in answers() {
        let by_person = host
            .carrying
            .mover()
            .decided(answer, fair_base::Speaker::Person)
            .unwrap_err();
        assert_eq!(
            by_person.found,
            crate::state::StateFound(StateFoundKind::NoUnchanged)
        );
    }
}

/// A seat's session that could not launch.
fn refused_launch() -> SessionEnd {
    SessionEnd::Unlaunched {
        why: fair_base::SaidFailure::<FindingCites>::of(&fair_base::Unparsed::new(
            "launch", "refused",
        )),
    }
}

/// The decisions open for `task`'s stuck state, as the change's slot offers them.
fn stuck_offers(host: &Host<'_>, task: TaskId) -> Vec<Decided> {
    let decisions = host.carrying.slot().decisions();
    let stuck = (decisions.iter())
        .find(|decision| matches!(decision, Decision::Stuck { task: at, .. } if *at == task))
        .unwrap_or_else(|| panic!("{task} is stuck: {decisions:?}"));
    stuck.offers()
}

#[test]
fn a_change_ended_landing_what_it_accepted_lands_those_results_and_leaves_the_unfinished_task_owed()
{
    let story = Story::new(&notes(2, None), Vec::new());
    let mut host = Host::start(&story);
    let starts: Vec<TaskStart> = host.working.values().cloned().collect();
    let [done, stuck] = starts.as_slice() else {
        panic!("two summaries work: {starts:?}");
    };
    let done_file = story.file_of(&host.stage(done.task));
    let stuck_file = story.file_of(&host.stage(stuck.task));

    // One summary is accepted and the other's seat never launches, so it is stuck.
    let verdict = host.hand(
        done,
        story.writing(done_file.clone(), "Light or dark.\n"),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    let next =
        (host.carrying.mover()).session_ended(TaskHolder::Seat(stuck.seat), refused_launch());
    host.go(next);
    let change = host.change().unwrap();
    let offers = stuck_offers(&host, stuck.task);
    assert!(
        offers.contains(&Decided::LandAccepted { change }),
        "{offers:?}"
    );

    // A person lands what it accepted: the change ends, its land holds the accepted result alone, and the other summary stays owed, which the look carries again.
    let next = (host.carrying.mover())
        .decided(Decided::LandAccepted { change }, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    assert!(
        host.said
            .iter()
            .any(|said| matches!(said, Said::LandsAccepted(ended) if *ended == change)),
        "{:?}",
        host.said
    );
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    assert!(
        host.change().is_some_and(|next| next != change),
        "{:?}",
        host.change()
    );
    let head = story.head();
    assert_eq!(
        story.text(&head, &done_file).as_deref(),
        Some("Light or dark.\n")
    );
    assert_eq!(story.text(&head, &stuck_file), None);
    let look = (story
        .engine
        .look(&story.repo.at(&head).unwrap(), Found::none()))
    .unwrap();
    assert!(
        look.stale()
            .iter()
            .any(|output| output.as_file() == Some(&stuck_file)),
        "{:?}",
        look.stale()
    );
}

#[test]
fn a_carry_back_with_a_stuck_task_is_not_offered_to_land_what_it_accepted_and_refuses_it() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person edits the summary by hand, so its carry back runs; its worker's seat never launches.
    host.follow(&[("notes/summary.txt", Some("Two sizes.\n"))], "Edit");
    let start = host.working("summary");
    assert!(start.design.is_some(), "the summary carries back");
    let change = host.change().unwrap();
    let next =
        (host.carrying.mover()).session_ended(TaskHolder::Seat(start.seat), refused_launch());
    host.go(next);
    let offers = stuck_offers(&host, start.task);
    assert!(
        !offers
            .iter()
            .any(|offer| matches!(offer, Decided::LandAccepted { .. })),
        "{offers:?}"
    );

    // It lands whole, so the choice is refused all the same.
    let refused = (host.carrying.mover())
        .decided(Decided::LandAccepted { change }, fair_base::Speaker::Person)
        .unwrap_err();
    assert_eq!(
        refused.found,
        crate::state::StateFound(crate::state::StateFoundKind::LandsWhole)
    );
}

#[test]
fn a_change_whose_only_task_is_stuck_is_not_offered_to_land_what_it_accepted_and_refuses_it() {
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::times(1),
        findings: note::Findings::Left,
    };
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = Host::start(&story);
    let (change, task) = (host.asked.iter())
        .find_map(|decision| {
            if let Decision::Stuck { change, task, .. } = decision {
                Some((*change, *task))
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("a task is stuck: {:?}", host.asked));

    // No task of it has an accepted result, so drop is the choice that ends it.
    let offers = stuck_offers(&host, task);
    assert!(
        !offers
            .iter()
            .any(|offer| matches!(offer, Decided::LandAccepted { .. })),
        "{offers:?}"
    );
    let refused = (host.carrying.mover())
        .decided(Decided::LandAccepted { change }, fair_base::Speaker::Person)
        .unwrap_err();
    assert_eq!(
        refused.found,
        crate::state::StateFound(crate::state::StateFoundKind::NoneAccepted)
    );
}

#[test]
fn two_runs_owed_back_to_back_each_begin_once_in_order_as_the_change_each_call_names() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let carry = host.change().expect("the start's carry began");

    // Two calls each owe a run of the summary while the carry works, so neither run plans yet.
    let summary = "summary".parse::<fair_lang::LayerName>().unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let run = Rerun::asked(
            fair_base::Speaker::Person,
            vec![summary.clone()],
            Vec::new(),
            None,
            None,
            None,
        );
        let (owed, next) = host.carrying.mover().run(run);
        runs.push(owed);
        host.go(next);
    }
    assert_eq!(host.change(), Some(carry));

    // Once the carry lands, the first run begins, which only the first call names; the second begins once the first lands.
    host.work("Two colors.\n");
    let first = host.change().expect("the first run began");
    let slot = host.carrying.slot();
    assert_eq!(
        (slot.began_from(runs[0]), slot.began_from(runs[1])),
        (Some(first), None)
    );
    host.work("First.\n");
    let second = host.change().expect("the second run began");
    let slot = host.carrying.slot();
    assert_eq!(
        (slot.began_from(runs[0]), slot.began_from(runs[1])),
        (None, Some(second))
    );
    host.work("Second.\n");

    // Each run began once, in order after the carry, and each landed.
    assert_eq!(host.began(), [carry, first, second]);
    assert_eq!(host.landed_kinds(), [JobCommit::Change; 3]);
    assert!(host.change().is_none(), "{:?}", host.said);
}

#[test]
fn a_changes_rows_and_a_persons_stand_after_a_land_over_a_tip_that_moved() {
    let design = format!("{PROJECT}enum listed = a | b\nenum summed = c | d\n");
    let story = Story::new(&[("design/project.fair".to_owned(), design)], Vec::new());
    let mut host = Host::start(&story);
    let began = host.carrying.slot().change().unwrap().parent().clone();

    // While the summary works, a person ties `color` to no code and adds a readme, so the tip moves under the change.
    let (color, listed, summed) = (
        story.node("color"),
        story.node("listed"),
        story.node("summed"),
    );
    let (ties, row) = (
        RepoPath::from(&DesignFile::Ties),
        format!(
            "# fair-ties 1\n{color}\t{}\t\tnone\thost\n",
            story.holder(color)
        ),
    );
    host.edit(
        &[
            (ties.as_str(), Some(row.as_str())),
            ("README.md", Some("A readme.\n")),
        ],
        "Tie color",
    );

    // The summary ties `listed` and `summed` after the land, and every row stands on the moved tip with the person's.
    host.work("Two colors.\n");
    let landed = host.landed();
    let [(JobCommit::Change, at)] = &landed[..] else {
        panic!("the change lands: {landed:?}");
    };
    assert_ne!(at, &began);
    let tip = story.repo.at(&story.head()).unwrap();
    let table = tip.ties().unwrap();
    for node in [color, listed, summed] {
        assert!(
            table.of_node(node).next().is_some(),
            "{}",
            Whole::printed(table).0
        );
    }
    assert_eq!(
        story
            .text(&story.head(), &fair_base::fixed!(RepoPath, "README.md"))
            .as_deref(),
        Some("A readme.\n")
    );
}

#[test]
fn parallel_results_stand_side_by_side_and_a_kept_edit_outside_the_grant_never_reaches_the_tree() {
    let story = Story::new(&notes(2, None), Vec::new());
    let mut host = Host::start(&story);
    let mut working: Vec<TaskStart> = host.working.values().cloned().collect();
    let (second, first) = (working.pop().unwrap(), working.pop().unwrap());

    // The first result is handed back; before its judge runs, the second worker's session ends with an edit outside its grant in its worktree, which its task keeps.
    let file = story.file_of(&host.stage(first.task));
    let judging = host.handed(
        &first,
        story.writing(file, "Light or dark.\n"),
        StatedTies::default(),
    );
    let stray: RepoPath = "notes1/stray.txt".parse().unwrap();
    let at = story.repo.at(&second.input).unwrap();
    let written = at
        .from_person(&story.writing(stray.clone(), "mine\n"))
        .unwrap()
        .unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "the worker's workspace, as the host keeps it"
    )]
    let tree = at.with(&written).unwrap();
    let kept = story
        .repo
        .commit_of(
            &tree,
            &[&second.input],
            &fair_project::NewMessage::new("kept"),
        )
        .unwrap();
    let ended = SessionEnd::Relaunched {
        kept: Some(kept),
        model: None,
        by: None,
        why: None,
        ran: true,
    };
    let next = (host.carrying.mover()).session_ended(TaskHolder::Seat(second.seat), ended);
    host.go(next);

    // The second task's move leaves the first result standing; the next worker's tree holds no kept edit outside its grant, so its result holds.
    host.go(judging);
    assert!(matches!(host.verdict(first.task), Verdict::Holds { .. }));
    let resumed = (host.working.values())
        .find(|start| start.task == second.task)
        .cloned()
        .unwrap_or_else(|| panic!("the second task works again: {:?}", host.said));
    let tree = story.repo.at(&resumed.input).unwrap();
    assert_eq!(read_text(&tree, &stray), None);
    let file = story.file_of(&host.stage(second.task));
    let verdict = host.hand(
        &resumed,
        story.writing(file, "Light or dark.\n"),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

#[test]
fn two_judges_read_over_one_copy_and_taken_out_of_order_both_hold() {
    let story = Story::new(&notes(2, None), Vec::new());
    let mut host = Host::start(&story);
    let working: Vec<TaskStart> = host.working.values().cloned().collect();
    let [first, second] = &working[..] else {
        panic!("two workers work: {working:?}");
    };

    // Both workers hand back, and both judges are read over one copy of the state.
    let mut handed = Next::default();
    for start in [first, second] {
        let file = story.file_of(&host.stage(start.task));
        handed = host.handed(
            start,
            story.writing(file, "Light or dark.\n"),
            StatedTies::default(),
        );
    }
    let copy = host.carrying.clone();
    let mut readouts: BTreeMap<TaskId, crate::SlotReadout> = BTreeMap::new();
    for action in handed.into_parts().0 {
        if let Action::Read(read) = action
            && read.kind() == ReadKind::JUDGE
        {
            let task = read.task().unwrap();
            readouts.insert(
                task,
                read.run(&copy, &story.engine, &story.repo, &story.checks),
            );
        }
    }
    assert_eq!(readouts.len(), 2);

    // The second is taken first and holds; the first read what that accept moved, so it is not taken and asked again, its result still waiting in the state.
    let later = readouts.remove(&second.task).unwrap();
    let took_later = host.carrying.mover().took(later);
    let earlier = readouts.remove(&first.task).unwrap();
    let took_earlier = host.carrying.mover().took(earlier);
    let asked: Vec<(ReadKind, Option<TaskId>)> = (took_earlier.actions().iter())
        .filter_map(|action| match action {
            Action::Read(read) => Some((read.kind(), read.task())),
            _ => None,
        })
        .collect();
    assert!(
        asked.contains(&(ReadKind::JUDGE, Some(first.task))),
        "{asked:?}"
    );
    assert!(took_earlier.said().is_empty(), "{:?}", took_earlier.said());

    // The judge asked again holds too, and the change lands with both results.
    host.go(took_later);
    assert!(matches!(host.verdict(second.task), Verdict::Holds { .. }));
    assert!(matches!(host.verdict(first.task), Verdict::Holds { .. }));
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

/// A failure of the machine: no file is at fault, so a read that gives it is asked again once.
fn machine_fault(found: StateFoundKind) -> crate::CarryError {
    crate::CarryError(crate::error::Carried::Nothing(crate::StateFound(found)))
}

/// A failure of the files the read read.
fn files_fault() -> crate::CarryError {
    crate::CarryError(crate::error::Carried::Kept(Vec::new()))
}

/// How many times the engine said a task stuck.
fn stuck_said(host: &Host<'_>) -> usize {
    (host.said.iter())
        .filter(|said| matches!(said, Said::Stuck { .. }))
        .count()
}

/// The reason of the task's open stuck decision when it is a failed read.
fn failed_read_of(host: &Host<'_>) -> Option<(ReadKind, fair_base::SaidFailure<FindingCites>)> {
    host.asked.iter().find_map(|decision| match decision {
        Decision::Stuck {
            on: crate::StuckOn(StuckOnKind::Failed { read, why }),
            ..
        } => Some((*read, why.clone())),
        _ => None,
    })
}

/// A host that takes over what stands in `story`, its reads of the imports failing as `failing` says.
fn adopting(story: &Story, failing: Vec<crate::CarryError>) -> Host<'_> {
    Host::failing_on(story, Carrying::default(), &story.head(), failing)
}

#[test]
fn a_read_of_the_imports_that_fails_once_on_the_machines_fault_is_asked_again() {
    let story = Story::new(&notes(2, Some(("color\n", "Some colors.\n"))), Vec::new());
    let mut host = adopting(&story, vec![machine_fault(StateFoundKind::NoTask)]);
    assert_eq!(host.imports_read, 2);
    assert_eq!(stuck_said(&host), 0, "{:?}", host.said);
    assert_eq!(host.landed_kinds()[..1], [JobCommit::Change]);
}

/// No import is left waiting on a read that nothing asks again: each that was ready says why it is stuck, for somebody to decide.
#[test]
fn a_read_of_the_imports_that_fails_of_the_files_sticks_each_with_the_cause() {
    let story = Story::new(&notes(2, Some(("color\n", "Some colors.\n"))), Vec::new());
    let mut host = adopting(&story, vec![files_fault()]);
    assert_eq!(host.imports_read, 1);
    // The summary of each deliverable waits on its list.
    assert_eq!(stuck_said(&host), 2, "{:?}", host.said);
    let cause = fair_base::SaidFailure::of(&files_fault());
    assert_eq!(failed_read_of(&host), Some((ReadKind::STEP, cause)));
    assert_eq!(host.landed_kinds(), []);
}

#[test]
fn a_judge_read_that_fails_once_on_the_machines_fault_is_asked_again_and_the_task_is_judged() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.failing
        .push_back(machine_fault(StateFoundKind::NoTask));
    host.work("Two colors.\n");
    assert!(host.failing.is_empty());
    assert_eq!(stuck_said(&host), 0, "{:?}", host.said);
    assert!(host.asked.is_empty(), "{:?}", host.asked);
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn a_judge_read_that_fails_twice_sticks_its_task_once_with_the_second_failure() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let second = machine_fault(StateFoundKind::NoChange);
    host.failing
        .push_back(machine_fault(StateFoundKind::NoTask));
    host.failing.push_back(second.clone());
    host.work_to_stuck("Two colors.\n");
    assert_eq!(stuck_said(&host), 1, "{:?}", host.said);
    let said_stuck = (host.said.iter())
        .find_map(|said| match said {
            Said::Stuck {
                on: crate::StuckOn(StuckOnKind::Failed { read, why }),
                ..
            } => Some((*read, why.clone())),
            _ => None,
        })
        .expect("the stuck fact names the failed read");
    let cause = fair_base::SaidFailure::of(&second);
    assert_eq!(said_stuck, (ReadKind::JUDGE, cause.clone()));
    assert_eq!(failed_read_of(&host), Some((ReadKind::JUDGE, cause)));
}

#[test]
fn a_judge_read_that_fails_of_the_files_sticks_its_task_at_once_with_its_cause() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let fault = files_fault();
    host.failing.push_back(fault.clone());
    host.work_to_stuck("Two colors.\n");
    assert_eq!(stuck_said(&host), 1, "{:?}", host.said);
    assert_eq!(
        failed_read_of(&host),
        Some((ReadKind::JUDGE, fair_base::SaidFailure::of(&fault)))
    );
    let stuck = (host.said.iter())
        .find(|said| matches!(said, Said::Stuck { .. }))
        .unwrap();
    assert!(matches!(
        host.carrying.slot().opened_by(stuck),
        Some(Decision::Stuck { .. })
    ));
}

#[test]
fn a_task_its_judge_leaves_stuck_steps_again_on_a_retry() {
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::times(1),
        findings: note::Findings::Left,
    };
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = Host::start(&story);

    // The list's steps settle it and its judge refuses what they wrote, so with no worker to tell, the task is stuck and a person decides.
    let stuck = (host.asked.iter())
        .find_map(|decision| match decision {
            Decision::Stuck {
                change,
                task,
                on: crate::StuckOn(StuckOnKind::Judged(lacks)),
                ..
            } => Some((*change, *task, lacks.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the list is stuck: {:?}", host.asked));
    assert_eq!(refusals(&stuck.2), ["The list does not read."]);

    // A person runs it again: its steps run again, its judge takes their result, and the change lands.
    let retry = Decided::Retry {
        change: stuck.0,
        task: stuck.1,
        model: None,
    };
    let next = host
        .carrying
        .mover()
        .decided(retry, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    assert!(host.asked.is_empty(), "{:?}", host.asked);
}

/// The rows a worker states that tie the node named `node` to no code.
fn stating(node: &str) -> StatedTies {
    StatedTies {
        add: vec![StatedTie {
            node: node.parse().unwrap(),
            place: None,
            item: None,
            role: TieRole::NONE,
            reason: None,
        }],
        remove: Vec::new(),
    }
}

#[test]
fn rows_two_parallel_tasks_state_both_land() {
    let story = Story::new(&notes(2, None), Vec::new());
    let mut host = Host::start(&story);
    let working: Vec<TaskStart> = host.working.values().cloned().collect();

    // Each worker states a row; the second's input predates the first's accept.
    for (start, node) in working.iter().zip(["shade0", "shade1"]) {
        let file = story.file_of(&host.stage(start.task));
        let verdict = host.hand(
            start,
            story.writing(file, "Light or dark.\n"),
            stating(node),
        );
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
    // The unit whose input the other task's row moved is carried again, by a change of its own.
    assert_eq!(host.landed_kinds(), [JobCommit::Change, JobCommit::Change]);
    let tip = story.repo.at(&story.head()).unwrap();
    let design = tip.design().unwrap();
    let table = tip.ties().unwrap();
    for node in ["shade0", "shade1"] {
        let key = design
            .resolve(&node.parse::<fair_lang::NodeName>().unwrap())
            .unwrap();
        assert!(
            table.of_node(key).next().is_some(),
            "{}",
            Whole::printed(table).0
        );
    }
}

/// Carries [`PROJECT`] to a land, then has a person tie `color` to no code and change nothing else, which the reader reads and the follow follows, with `hold` the tasks' steps after it held back: the node.
fn color_tied(host: &mut Host<'_>, hold: bool) -> fair_base::NodeKey {
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let color = host.story.node("color");
    let row = format!(
        "# fair-ties 1\n{color}\t{}\t\tnone\tworker\n",
        host.story.holder(color)
    );
    let ties = RepoPath::from(&DesignFile::Ties);
    if hold {
        host.steps = Some(Vec::new());
    }
    host.follow(&[(ties.as_str(), Some(row.as_str()))], "Tie color");
    color
}

/// The change that runs, its tasks' steps held back, carries on the edit: its one task with a stale unit is the list's, the one unit that reads the rows `node`'s edit moved, briefed with the row; its end ends the edit.
fn carries_on(host: &mut Host<'_>, node: fair_base::NodeKey) {
    let slot = host.carrying.slot();
    let Some(change) = slot.change() else {
        panic!("the carry runs: {:?}", host.said);
    };
    let tasks = change.tasks();
    let stale: Vec<&crate::TaskView> = (tasks.iter())
        .filter(|view| view.why != [crate::TaskWhy::Follows])
        .collect();
    let [list] = stale[..] else {
        panic!("the moved rows stale only the list: {tasks:?}");
    };
    assert_eq!(
        (list.direction, list.stage.layer.name().as_str()),
        (crate::Direction::Carry, "list")
    );
    let brief = (host.carrying)
        .brief(&host.story.engine, &host.story.repo, list.id)
        .unwrap();
    let brief = brief.to_string();
    assert!(
        brief
            .as_str()
            .contains(&format!("+{node}\t{}\t\tnone", host.story.holder(node))),
        "{}",
        brief.as_str()
    );
    host.release_steps();
    host.work("Two colors.\n");
    assert!(host.carrying.slot().change().is_none(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().taken(), []);
}

#[test]
fn a_commit_that_edits_only_the_ties_table_carries_back_through_its_rows_units_and_carries_on_with_their_nodes()
 {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let color = color_tied(&mut host, false);

    // The summary judges rows of no code and its unit reads the node, so the edit's carry back is its one task, briefed with the row.
    let tasks = host.carrying.slot().change().unwrap().tasks();
    let [task] = &tasks[..] else {
        panic!("one task carries the edit back: {tasks:?}");
    };
    assert_eq!(
        (task.direction, task.stage.layer.name().as_str()),
        (crate::Direction::Back, "summary")
    );
    let brief = (host.carrying)
        .brief(&story.engine, &story.repo, task.id)
        .unwrap()
        .to_string();
    assert!(
        brief
            .as_str()
            .contains(&format!("+{color}\t{}\t\tnone", story.holder(color))),
        "{}",
        brief.as_str()
    );
    let start = host.working("summary");
    host.steps = Some(Vec::new());
    let verdict = host.hand(&start, Diff::new(), StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // The one forward carry the edit owes then carries the list, which reads the rows that moved, and nothing else.
    carries_on(&mut host, color);
}

#[test]
fn a_commit_that_edits_only_the_ties_table_where_no_unit_carries_back_carries_its_nodes_on_and_says_so()
 {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: false,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = Host::start(&story);
    let color = color_tied(&mut host, true);

    // No layer judges the rows, so the follow's row on the node lands as the job's own rows commit, and the edit owes the carry alone.
    assert!(host.landed_kinds().contains(&JobCommit::Rows));
    let opened = host.opened();
    assert!(
        opened.iter().any(|row| *row.at() == RowAt::Node(color)),
        "{opened:?}"
    );
    carries_on(&mut host, color);
}

#[test]
fn a_node_a_person_adds_with_no_ids_row_is_carried() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person adds `shade` and commits it with no row in the ids table: the job keys it in its own commit, and the edit is carried.
    let design = format!("{PROJECT}enum shade = light | dark\n");
    write(&story.dir.path().join("design/project.fair"), &design);
    git(story.dir.path(), &["commit", "-q", "-am", "Add shade"]);
    host.seen();
    host.read();
    assert!(host.change().is_some(), "{:?}", host.said);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Ids, JobCommit::Change]);
}

#[test]
fn a_land_of_the_ids_rows_git_refuses_waits_until_the_person_puts_their_edit_of_the_table_back() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // The checkout holds an edit of the ids table no commit holds when a person commits `shade` with no row in it: git refuses the ids land once, and the look waits.
    let ids = RepoPath::from(&DesignFile::Text(fair_base::TextFile::Ids));
    let table = story.text(&story.head(), &ids).unwrap();
    write(
        &story.dir.path().join(ids.as_str()),
        &format!("{table}# mine\n"),
    );
    let design = format!("{PROJECT}enum shade = light | dark\n");
    write(&story.dir.path().join("design/project.fair"), &design);
    let commit = ["commit", "-q", "-m", "Add shade", "design/project.fair"];
    git(story.dir.path(), &commit);
    host.seen();
    assert_eq!(refused_kinds(&host), [JobCommit::Ids], "{:?}", host.said);
    assert!(host.landed_kinds().is_empty(), "{:?}", host.said);
    let head = crate::Head::On(story.head());
    let slot = host.carrying.slot();
    assert!(slot.refused_moved(&head, story.dir.path()).is_none());
    assert_eq!(
        slot.stands(&head),
        crate::JobStands::Refused {
            kind: Some(crate::JobCommit(JobCommit::Ids)),
            paths: vec![ids.clone()],
        }
    );

    // The person puts the edit back, so the refused path moved on disk and the next look lands the ids rows and carries the edit.
    git(story.dir.path(), &["checkout", "--", ids.as_str()]);
    assert!(
        host.carrying
            .slot()
            .refused_moved(&head, story.dir.path())
            .is_some()
    );
    host.seen();
    assert!(
        host.carrying
            .slot()
            .refused_moved(&crate::Head::On(story.head()), story.dir.path())
            .is_none()
    );
    host.read();
    assert!(host.change().is_some(), "{:?}", host.said);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Ids, JobCommit::Change]);
}

#[test]
fn a_lands_part_saved_by_main_with_refused_at_loads_and_asks_the_look_once() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // Edit ids.tsv in the checkout and commit a new node without its ids row.
    let ids = RepoPath::from(&DesignFile::Text(fair_base::TextFile::Ids));
    let table = story.text(&story.head(), &ids).unwrap();
    write(
        &story.dir.path().join(ids.as_str()),
        &format!("{table}# mine\n"),
    );
    let design = format!("{PROJECT}enum shade = light | dark\n");
    write(&story.dir.path().join("design/project.fair"), &design);
    let commit = ["commit", "-q", "-m", "Add shade", "design/project.fair"];
    git(story.dir.path(), &commit);
    host.seen();
    assert_eq!(refused_kinds(&host), [JobCommit::Ids], "{:?}", host.said);

    // Replace the saved Lands part with main's exact RefusedAt shape (no `kind`, no `facts`).
    let at = story.head();
    let head = crate::Head::On(at.clone());
    let mut saved: BTreeMap<_, _> = (host.carrying.parts().into_iter())
        .map(|part| (part.key(), part.value()))
        .collect();
    saved.remove(&crate::StateKey::Lands);
    let base_json = serde_json::to_string(&saved).unwrap();
    let fair_form::Json(base_parts) =
        fair_form::Json::<SavedParts>::read_bytes(base_json.as_bytes()).unwrap();
    let legacy_lands = format!(
        r#"{{"lands":{{"Lands":{{"flight":{{"refused_at":{{"at":"{}","paths":["{}"]}}}},"owed":[]}}}}}}"#,
        at.id(),
        ids.as_str(),
    );
    let fair_form::Json(lands_part) =
        fair_form::Json::<SavedParts>::read_bytes(legacy_lands.as_bytes()).unwrap();

    let mut read = SavedCarrying::default();
    read.apply(base_parts, &[]);
    read.apply(lands_part, &[]);
    let restored = read.restore(&story.engine, &story.repo).unwrap();

    let stands = restored.slot().stands(&head);
    assert_eq!(
        stands,
        crate::JobStands::Refused {
            kind: None,
            paths: vec![ids.clone()],
        }
    );
    let words = fair_base::Plainly(&stands).to_string();
    assert!(
        words.contains("refused")
            && words.contains(ids.as_str())
            && words.contains("Put back")
            && words.contains("commit"),
        "expected status words to name refusal, path, and next action, got: {words}",
    );

    // With no recorded disk facts, refused_moved fires once on the first tick even while the file is unchanged.
    assert!(
        restored
            .slot()
            .refused_moved(&head, story.dir.path())
            .is_some()
    );

    // That look re-refuses over the still-dirty file and records kind + disk facts, so subsequent checks stay quiet until the file moves.
    host.carrying = restored;
    host.said.clear();
    host.seen();
    assert_eq!(refused_kinds(&host), [JobCommit::Ids], "{:?}", host.said);
    assert_eq!(
        host.carrying.slot().stands(&head),
        crate::JobStands::Refused {
            kind: Some(crate::JobCommit(JobCommit::Ids)),
            paths: vec![ids.clone()],
        }
    );
    assert!(
        host.carrying
            .slot()
            .refused_moved(&head, story.dir.path())
            .is_none()
    );

    git(story.dir.path(), &["checkout", "--", ids.as_str()]);
    assert!(
        host.carrying
            .slot()
            .refused_moved(&head, story.dir.path())
            .is_some()
    );
}

/// The kind of each land git refused, in order.
fn refused_kinds(host: &Host<'_>) -> Vec<JobCommit> {
    (host.said.iter())
        .filter_map(|said| match said {
            Said::Refused { kind, .. } => Some(kind.0),
            _ => None,
        })
        .collect()
}

#[test]
fn a_land_of_the_ids_rows_takes_the_rows_a_formatter_minted_into_the_checkout_for_the_nodes_a_commit_adds()
 {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person adds `shade`, their formatter writes the design and mints its row into the checkout's table, and they commit the `.fair` file alone.
    let project = story.dir.path().join("design/project.fair");
    write(&project, &format!("{PROJECT}enum shade =  light | dark\n"));
    story.format_checkout();
    let design = format!("{PROJECT}enum shade = light | dark\n");
    assert_eq!(
        fair_os::Disk::read::<Whole>(&project)
            .unwrap()
            .present()
            .unwrap(),
        Some(Whole(design))
    );
    let commit = ["commit", "-q", "-m", "Add shade", "design/project.fair"];
    git(story.dir.path(), &commit);
    let ids = RepoPath::from(&DesignFile::Text(fair_base::TextFile::Ids));
    let minted = fair_os::Disk::read::<Whole>(&story.dir.path().join(ids.as_str()));
    let minted = minted.unwrap().present().unwrap().unwrap().0;

    // The job lands those rows with the formatter's keys, and the edit is carried.
    host.seen();
    assert!(refused_kinds(&host).is_empty(), "{:?}", host.said);
    assert_eq!(story.text(&story.head(), &ids), Some(minted));
    assert_eq!(git(story.dir.path(), &["status", "--porcelain"]), "");
    host.read();
    assert!(host.change().is_some(), "{:?}", host.said);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Ids, JobCommit::Change]);
}

#[test]
fn a_land_of_the_ids_rows_takes_the_formatters_rows_where_the_commit_adds_a_node_it_did_not_key() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // The formatter mints `shade`'s row into the checkout, and the commit also adds `tone`, which no table keys.
    let project = story.dir.path().join("design/project.fair");
    write(&project, &format!("{PROJECT}enum shade =  light | dark\n"));
    story.format_checkout();
    let ids = RepoPath::from(&DesignFile::Text(fair_base::TextFile::Ids));
    let table = fair_os::Disk::read::<Whole>(&story.dir.path().join(ids.as_str()));
    let table = table.unwrap().present().unwrap().unwrap().0;
    let shade = table
        .lines()
        .find(|line| line.contains("\tshade\t"))
        .unwrap();
    let design = format!("{PROJECT}enum shade = light | dark\nenum tone = warm | cool\n");
    write(&project, &design);
    let commit = [
        "commit",
        "-q",
        "-m",
        "Add shade and tone",
        "design/project.fair",
    ];
    git(story.dir.path(), &commit);

    // The job lands the formatter's row with its key and keys `tone` after it, and git refuses neither.
    host.seen();
    assert!(refused_kinds(&host).is_empty(), "{:?}", host.said);
    let landed = story.text(&story.head(), &ids).unwrap();
    assert!(landed.lines().any(|line| line == shade), "{landed}");
    assert!(landed.contains("\ttone\t"), "{landed}");
    assert_eq!(git(story.dir.path(), &["status", "--porcelain"]), "");
    host.read();
    host.work("Two colors.\n");
    assert_eq!(
        host.landed_kinds(),
        [JobCommit::Ids, JobCommit::Ids, JobCommit::Change]
    );
}

#[test]
fn a_first_design_committed_without_the_table_its_formatter_wrote_lands_that_table() {
    let files = [("README.md".to_owned(), "A project.\n".to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);

    // A person writes the project's first design, their formatter writes the whole ids table, and they commit the `.fair` file alone.
    let project = story.dir.path().join("design/project.fair");
    fair_os::Disk::make_dir(project.parent().unwrap()).unwrap();
    write(&project, &PROJECT.replace("= red", "=  red"));
    story.format_checkout();
    git(story.dir.path(), &["add", "design/project.fair"]);
    git(story.dir.path(), &["commit", "-q", "-m", "Add the design"]);
    let ids = RepoPath::from(&DesignFile::Text(fair_base::TextFile::Ids));
    let table = fair_os::Disk::read::<Whole>(&story.dir.path().join(ids.as_str()));
    let table = table.unwrap().present().unwrap().unwrap().0;

    // The job lands that table as it stands, git refuses nothing, and the design is carried.
    host.seen();
    assert!(refused_kinds(&host).is_empty(), "{:?}", host.said);
    assert_eq!(story.text(&story.head(), &ids), Some(table));
    assert_eq!(git(story.dir.path(), &["status", "--porcelain"]), "");
    host.read();
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Ids, JobCommit::Change]);
}

/// A person commits `shade` alone over a checkout table their formatter minted for `nodes` and `edit` changed: git refuses the ids land once, and once they put the table back it lands and the edit is carried.
fn refused_once_over(nodes: &str, edit: impl FnOnce(&str) -> String) {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    let project = story.dir.path().join("design/project.fair");
    write(&project, &format!("{PROJECT}{nodes}"));
    story.format_checkout();
    let ids = story.dir.path().join("design/meta/ids.tsv");
    let table = fair_os::Disk::read::<Whole>(&ids)
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0;
    write(&ids, &edit(&table));
    write(&project, &format!("{PROJECT}enum shade = light | dark\n"));
    let commit = ["commit", "-q", "-m", "Add shade", "design/project.fair"];
    git(story.dir.path(), &commit);
    host.seen();
    assert_eq!(refused_kinds(&host), [JobCommit::Ids], "{:?}", host.said);
    assert!(host.landed_kinds().is_empty(), "{:?}", host.said);

    git(story.dir.path(), &["checkout", "--", "design/meta/ids.tsv"]);
    host.seen();
    host.read();
    assert!(host.change().is_some(), "{:?}", host.said);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Ids, JobCommit::Change]);
}

#[test]
fn a_land_of_the_ids_rows_is_refused_once_over_a_checkout_table_with_a_row_of_a_node_the_design_at_head_lacks()
 {
    refused_once_over(
        "enum shade = light | dark\nenum tone = warm | cool\n",
        str::to_owned,
    );
}

#[test]
fn a_land_of_the_ids_rows_is_refused_once_over_a_checkout_table_with_a_line_that_does_not_read() {
    refused_once_over("enum shade = light | dark\n", |table| {
        format!("{table}not a row\n")
    });
}

#[test]
fn two_layers_write_rows_of_one_role_that_one_judges_and_neither_wakes_on_the_others_rows() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: true,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = Host::start(&story);
    host.work("One color.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person adds `shade`, so the list, which lists the names, and the summary carry it.
    let design = format!("{PROJECT}enum shade = light | dark\n");
    host.follow(&[("design/project.fair", Some(&design))], "Add shade");

    // The summary ties `shade` to no code, which the list's unit would now read; the list writes rows of no code too, so the summary's rows wake none of its units.
    let list = (host.tasks().into_iter())
        .find(|(_, stage)| stage.layer.name().as_str() == "list")
        .map(|(task, _)| task)
        .unwrap();
    let start = host.working("summary");
    let before = host.said.len();
    let verdict = host.hand(
        &start,
        story.writing(Story::notes(&SUMMARY), "Two.\n"),
        stating("shade"),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    assert!(
        !(host.said[before..].iter())
            .any(|said| matches!(said, Said::Accepted(task) if *task == list)),
        "the summary's rows woke the list"
    );
    let shade = story.node("shade");
    assert_eq!(
        story.rows_of(shade),
        [format!("{shade}\t{}\t\tnone\tworker", story.holder(shade))]
    );

    // A person ties `color` to no code; of the two layers that write such rows, the summary judges them, so its unit alone carries the edit back.
    let tip = story.head();
    let color = story.node("color");
    let ties = RepoPath::from(&DesignFile::Ties);
    let table = story
        .text(&tip, &ties)
        .unwrap_or_else(|| "# fair-ties 1\n".to_owned());
    let edited = format!("{table}{color}\t{}\t\tnone\tworker\n", story.holder(color));
    host.follow(&[(ties.as_str(), Some(&edited))], "Tie color");
    let tasks = host.carrying.slot().change().unwrap().tasks();
    let [task] = &tasks[..] else {
        panic!("one task carries the edit back: {tasks:?}");
    };
    assert_eq!(
        (task.direction, task.stage.layer.name().as_str()),
        (crate::Direction::Back, "summary")
    );
}

#[test]
fn a_workers_row_of_a_role_its_layer_may_not_state_is_sent_back_to_it() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);

    // The summary's worker states rows of no code only, so a row that says code carries `color` comes back to its worker.
    let carries = StatedTies {
        add: vec![StatedTie {
            node: "color".parse().unwrap(),
            place: Some("lib.rs".parse().unwrap()),
            item: Some("shade".parse().unwrap()),
            role: TieRole::code(CodeRole::CARRIES),
            reason: None,
        }],
        remove: Vec::new(),
    };
    let start = host.working("summary");
    let verdict = host.hand(
        &start,
        story.writing(Story::notes(&SUMMARY), "Two colors.\n"),
        carries,
    );
    let Verdict::SentBack { refused } = verdict else {
        panic!("the row is refused: {verdict:?}");
    };
    assert_eq!(
        refusals(&refused),
        [
            "The row of color names the role `carries`, and your task may not state rows of that role."
        ]
    );
}

#[test]
fn a_result_sent_back_is_told_by_its_hand_back_and_kept_until_the_next_is_handed() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let carries = StatedTies {
        add: vec![StatedTie {
            node: "color".parse().unwrap(),
            place: Some("lib.rs".parse().unwrap()),
            item: Some("shade".parse().unwrap()),
            role: TieRole::code(CodeRole::CARRIES),
            reason: None,
        }],
        remove: Vec::new(),
    };
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, written.clone(), carries);
    assert!(matches!(verdict, Verdict::SentBack { .. }), "{verdict:?}");
    let (_, refusal) = host.told.last().cloned().unwrap();
    assert!(
        matches!(&refusal, Tell::Judged { of, .. } if *of == crate::HandBack::FIRST),
        "{refusal:?}"
    );
    assert_eq!(host.carrying.sent_back(start.seat), Some(refusal));
    let brief_after_send_back = fair_base::Plainly(
        &host
            .carrying
            .brief(&story.engine, &story.repo, start.task)
            .unwrap(),
    )
    .to_string();
    assert!(
        brief_after_send_back.contains("Last submit (Submit 1) was sent back with 1 refusal(s)"),
        "brief must expose full sent_back refusals:\n{brief_after_send_back}"
    );
    assert!(
        brief_after_send_back.contains("carries"),
        "brief must include the actual refusal text:\n{brief_after_send_back}"
    );

    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    let (_, accepted) = host.told.last().cloned().unwrap();
    let Tell::Judged { of, .. } = accepted else {
        panic!("the accept is told as a verdict: {accepted:?}");
    };
    assert_eq!(of.to_string(), "2");
    assert_eq!(host.carrying.sent_back(start.seat), None);
}

#[test]
fn relaunching_a_repeats_stuck_task_delivers_its_refusals_to_the_new_seat() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let carries = StatedTies {
        add: vec![StatedTie {
            node: "color".parse().unwrap(),
            place: Some("lib.rs".parse().unwrap()),
            item: Some("shade".parse().unwrap()),
            role: TieRole::code(CodeRole::CARRIES),
            reason: None,
        }],
        remove: Vec::new(),
    };
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let mut start = host.working("summary");
    let change = host.change().unwrap();
    let mut last_refused = None;
    for _ in 0..12 {
        let verdict = host.hand(&start, written.clone(), carries.clone());
        if let Verdict::SentBack { refused } = verdict {
            last_refused = Some(refused);
        }
        if host.asked.iter().any(|decision| {
            matches!(
                decision,
                Decision::Stuck {
                    task,
                    on: crate::StuckOn(StuckOnKind::Repeats(_)),
                    ..
                } if *task == start.task
            )
        }) {
            break;
        }
        start = host.working("summary");
    }
    let expected_refused = last_refused.expect("task sent back before sticking");
    assert!(
        host.asked.iter().any(|decision| matches!(
            decision,
            Decision::Stuck {
                task,
                on: crate::StuckOn(StuckOnKind::Repeats(_)),
                ..
            } if *task == start.task
        )),
        "task should stick on repeats: {:?}",
        host.asked
    );
    let next = host
        .carrying
        .mover()
        .decided(
            Decided::Retry {
                change,
                task: start.task,
                model: None,
            },
            fair_base::Speaker::Person,
        )
        .unwrap();
    host.go(next);
    let relaunched = host.working("summary");
    assert!(relaunched.kept, "relaunch should resume from kept edits");
    let sent = host
        .carrying
        .sent_back(relaunched.seat)
        .expect("relaunched seat must receive prior stuck refusal notes");
    assert!(
        matches!(&sent, Tell::Judged { verdict: Verdict::SentBack { refused }, .. } if *refused == expected_refused),
        "unexpected sent_back payload: {sent:?}"
    );
}

#[test]
fn a_judgement_that_takes_no_row_of_its_own_still_takes_each_stated_row_it_does_not_refuse() {
    let project = format!("{PROJECT}enum {LISTED} = yes | no\n");
    let story = Story::new(&[("design/project.fair".to_owned(), project)], Vec::new());
    let mut host = Host::start(&story);

    // The summary refuses the row of `listed`, which the list ties itself, so the result comes back to its worker with the summary's reason.
    let both = StatedTies {
        add: [stating("color").add, stating(LISTED).add].concat(),
        remove: Vec::new(),
    };
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let Verdict::SentBack { refused } = host.hand(&start, written.clone(), both) else {
        panic!("the row of listed is refused: {:?}", host.said);
    };
    assert_eq!(
        refusals(&refused),
        [format!(
            "The list ties {LISTED} itself: state no row of it."
        )]
    );

    // The summary takes no row of its own, and the engine takes the row its worker states of `color`, as the worker's.
    let verdict = host.hand(&start, written, stating("color"));
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let color = story.node("color");
    assert_eq!(
        story.rows_of(color),
        [format!("{color}\t{}\t\tnone\tworker", story.holder(color))]
    );
}

/// The function `src/lib.rs` holds at the start of a story with a source deliverable.
const SHADE: &str = "pub fn shade() -> u8 {\n    1\n}\n";

/// The files of a project of [`PROJECT`] and a source deliverable in `src`, whose node `shade` the function [`SHADE`] in its `lib.rs` carries.
fn sourced() -> Vec<(String, String)> {
    vec![
        ("design/project.fair".to_owned(), PROJECT.to_owned()),
        (
            "design/code/source.fair".to_owned(),
            "# fair\nvia deliver.source { path = \"../src\" }\nenum shade = light | dark\n"
                .to_owned(),
        ),
        ("src/lib.rs".to_owned(), SHADE.to_owned()),
    ]
}

#[test]
fn a_row_whose_code_left_with_no_word_where_opens_a_row_of_it() {
    let story = Story::new(&sourced(), Vec::new());
    let tied = story.tie_shade();

    // A person removes the function the row names, and nothing in the span holds it; the engine's row of it lands as the job's own rows commit.
    let other = "pub fn other() -> u8 {\n    2\n}\n";
    story.edit(&[("src/lib.rs", Some(other))], "Drop shade");
    let mut host = Host::on(&story, Carrying::default(), &tied);
    host.read();
    let shade = story.node("shade");
    let opened = host.opened();
    assert!(
        (opened.iter()).any(|row| *row.at() == RowAt::Node(shade)
            && (fair_base::Plainly(row.text()).to_string())
                .starts_with("The edit's commits moved the code")),
        "{opened:?}"
    );
}

#[test]
fn a_moved_row_met_on_a_moved_tip_sets_the_change_aside_and_leaves_a_persons_re_point_alone() {
    let story = Story::new(&sourced(), Vec::new());
    let start = story.tie_shade();
    let (shade, source) = (story.node("shade"), story.source());

    // A person moves the function to a file of its own, and the follow moves its row there in the change the edit begins.
    story.edit(
        &[("src/lib.rs", Some("")), ("src/shade.rs", Some(SHADE))],
        "Move shade",
    );
    let mut host = Host::on(&story, Carrying::default(), &start);
    host.held = Some(Vec::new());
    host.read();
    host.work("Two colors.\n");
    let held = host.held.take().unwrap();
    let kinds: Vec<Option<JobCommit>> = held.iter().map(|ask| ask.kind().map(|k| k.0)).collect();
    assert_eq!(kinds, [Some(JobCommit::Change)], "{:?}", host.said);

    // Before it lands, the person points the row at the whole file, so the land, stale, builds again, meets the person's row, and the change is set aside.
    let ties = RepoPath::from(&DesignFile::Ties);
    let mine = format!("{shade}\t{source}:shade.rs\t\tcarries\tworker\n");
    let mine_table = format!("# fair-ties 1\n{mine}");
    host.edit(
        &[(ties.as_str(), Some(mine_table.as_str()))],
        "Point shade at its file",
    );
    for ask in held {
        host.land(ask);
    }
    let met = (host.said.iter())
        .find_map(|said| match said {
            Said::Unbuilt {
                why: crate::Unbuilt(Unbuilt::Moved { paths, rows }),
                ..
            } => Some((paths.clone(), rows.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the person's row meets the change's: {:?}", host.said));
    assert_eq!(met.0, []);
    assert!(
        met.1.iter().any(|tie| tie.node() == Some(shade)),
        "{:?}",
        met.1
    );
    assert!(
        host.said
            .iter()
            .any(|said| matches!(said, Said::SetAside(_)))
    );

    // The person's commit is read next, and the person's row stands as they wrote it.
    host.read();
    host.work("Two colors.\n");
    assert_eq!(story.rows_of(shade), [mine.trim_end()]);
}

#[test]
fn a_held_after_land_change_survives_a_second_land_and_leaves_a_row_the_person_committed_since() {
    let design = format!("{PROJECT}enum listed = a | b\nenum summed = c | d\n");
    let story = Story::new(&[("design/project.fair".to_owned(), design)], Vec::new());
    let (color, listed, summed) = (
        story.node("color"),
        story.node("listed"),
        story.node("summed"),
    );
    let ties = RepoPath::from(&DesignFile::Ties);
    let colored = format!(
        "# fair-ties 1\n{color}\t{}\t\tnone\thost\n",
        story.holder(color)
    );
    story.edit(&[(ties.as_str(), Some(colored.as_str()))], "Tie color");
    let mut host = Host::start(&story);

    // The person's checkout holds an edit of the table, so the land holds back the rows the summary ties after it.
    let notes = story.notes_key(&story.head());
    let mine = format!("{summed}\t{notes}:{SUMMARY}\t\tplaces\tworker\t\tmine\n");
    let edited = format!("{colored}{mine}");
    write(&story.dir.path().join(ties.as_str()), &edited);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    assert_eq!(
        (story.rows_of(listed), story.rows_of(summed)),
        (vec![], vec![])
    );

    // A second land while the edit stays in the checkout holds them still.
    let summary = "summary".parse::<fair_lang::LayerName>().unwrap();
    let run = Rerun::asked(
        fair_base::Speaker::Person,
        vec![summary],
        Vec::new(),
        None,
        None,
        None,
    );
    let (_, next) = host.carrying.mover().run(run);
    host.go(next);
    host.work("Two colors again.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    assert_eq!(
        (story.rows_of(listed), story.rows_of(summed)),
        (vec![], vec![])
    );

    // Once the person commits the edit, the next land applies the held rows but the one of the link they wrote.
    host.follow(&[(ties.as_str(), Some(edited.as_str()))], "Tie summed");
    host.work("Two colors once more.\n");
    assert!(host.landed_kinds().contains(&JobCommit::Change));
    assert_eq!(story.rows_of(summed), [mine.trim_end()]);
    assert_eq!(
        story.rows_of(listed),
        [format!("{listed}\t{notes}:{LIST}\t\tplaces\thost")]
    );
}

#[test]
fn an_edit_and_a_removal_in_a_deliverable_nested_in_anothers_folder_reach_its_stages_alone() {
    let inner =
        "# fair\nvia deliver.note { path = \"../notes/inner\" }\nenum shade = light | dark\n";
    let files = [
        ("design/project.fair".to_owned(), PROJECT.to_owned()),
        ("design/inner/note.fair".to_owned(), inner.to_owned()),
    ];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("Words.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person edits the inner deliverable's summary and removes its list, both in the outer one's folder.
    let summary: RepoPath = "notes/inner/summary.txt".parse().unwrap();
    let list: RepoPath = "notes/inner/list.txt".parse().unwrap();
    story.heard.take();
    host.follow(
        &[
            (summary.as_str(), Some("My words.\n")),
            (list.as_str(), None),
        ],
        "Edit the inner notes",
    );

    // The edit carries back and the removal is written again; the carry back's land tells each stage of the inner deliverable of the edit, and the outer one's hear of neither.
    host.work("My words.\n");
    let edited = vec![summary.to_string()];
    let heard = story.heard.take();
    for told in [
        ("notes/inner/list".to_owned(), "land", edited.clone()),
        ("notes/inner/summary".to_owned(), "land", edited),
    ] {
        assert!(heard.contains(&told), "{told:?} in {heard:?}");
    }
    assert!(story.text(&story.head(), &list).is_some());
    assert!(
        heard
            .iter()
            .all(|(stage, _, _)| stage.starts_with("notes/inner/")),
        "{heard:?}"
    );
}

/// The sheet of `shade` and of `tone`, which one sheet deliverable states.
static SHADE_SHEET: RepoPath = fair_base::fixed!(RepoPath, "sheets/shade.txt");
static TONE_SHEET: RepoPath = fair_base::fixed!(RepoPath, "sheets/tone.txt");

/// The grant and reworked paths `task` sees in `host`.
fn task_grant(host: &Host<'_>, task: TaskId) -> (Vec<fair_base::RepoEntry>, Vec<RepoPath>) {
    let read = crate::state::StateRead::new(&host.carrying.state);
    let (context, slot) = crate::input::Context::of(&read, &host.story.repo, task).unwrap();
    let tree = host.story.repo.at(slot.accepted).unwrap();
    crate::input::with_input(
        &host.story.engine,
        (&slot.change.plan, slot.tasks),
        &context,
        &tree,
        task,
        |_, seen, _| {
            Ok((
                crate::task::grant_of(seen, None),
                seen.facts.reworks.iter().cloned().collect(),
            ))
        },
    )
    .unwrap()
}

#[test]
fn saved_hand_edits_keep_their_versions_and_require_at_least_one_blob() {
    let was = r#""1111111111111111111111111111111111111111""#;
    let now = r#""2222222222222222222222222222222222222222""#;
    let saved = |fields: &str| format!(r#"{{"path":"sheet.txt",{fields},"origin":"here"}}"#);
    for fields in [
        format!(r#""was":{was},"now":{now}"#),
        format!(r#""was":{was},"now":null"#),
        format!(r#""now":{now}"#),
    ] {
        let line = saved(&fields);
        let fair_form::Json(edit) =
            fair_form::Json::<crate::HandEdited>::read_bytes(line.as_bytes()).unwrap();
        assert_eq!(serde_json::to_string(&edit).unwrap(), line);
    }
    let neither = saved(r#""now":null"#);
    assert!(fair_form::Json::<crate::HandEdited>::read_bytes(neither.as_bytes()).is_err());
}

/// Carries each unit of a two-unit sheet deliverable on its own tile to a land, then queues a cascade whose `intent` reworks `SHADE_SHEET` alone.
fn sheet_cascade(story: &Story) -> Host<'_> {
    let mut host = Host::start(story);
    while let Some(start) = host.working.values().next().cloned() {
        let (grant, _) = task_grant(&host, start.task);
        let [entry] = grant.as_slice() else {
            panic!("each unit tile grants its own sheet: {grant:?}");
        };
        let path = entry.as_file().expect("sheet grant is a file");
        let text = if *path == SHADE_SHEET {
            "Light or dark.\n"
        } else {
            "Warm or cool.\n"
        };
        let verdict = host.hand(
            &start,
            story.writing(path.clone(), text),
            StatedTies::default(),
        );
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let base = story.head();
    let blob = story
        .repo
        .at(&base)
        .unwrap()
        .blob(&SHADE_SHEET)
        .unwrap()
        .unwrap();
    let intent = crate::change::Intent {
        path: SHADE_SHEET.clone(),
        was: Some(blob.clone()),
        now: blob,
    };
    host.carrying
        .state
        .edit
        .edit(&mut host.carrying.state.clock)
        .owed = Some(crate::Cascade {
        base,
        standing: crate::Standing::Carries,
        backs: Vec::new(),
        stands: BTreeSet::new(),
        carried: BTreeSet::new(),
        removed: Vec::new(),
        intent: vec![intent],
        blast: crate::change::Blast::Unjudged,
    });
    host
}

#[test]
fn a_cascades_reworks_stay_within_each_tasks_own_units() {
    let sheet = "# fair\nvia deliver.sheet { path = \"../sheets\" }\nenum shade = light | dark\nenum tone = warm | cool\n";
    let files = [
        ("design/project.fair".to_owned(), "# fair 1.0\n".to_owned()),
        ("design/part0/sheet.fair".to_owned(), sheet.to_owned()),
    ];
    let notes = note::StoryNotes {
        sheet_room: Some(1),
        ..note::StoryNotes::default()
    };
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = sheet_cascade(&story);
    let sheet = "# fair\nvia deliver.sheet { path = \"../sheets\" }\nenum shade = light | dark | grey\nenum tone = warm | cool | neutral\n";
    host.follow(
        &[("design/part0/sheet.fair", Some(sheet))],
        "Add a shade and a tone under a shade rework",
    );

    let working: Vec<TaskStart> = host.working.values().cloned().collect();
    assert_eq!(working.len(), 2, "two unit tasks work: {working:?}");
    let (mut saw_shade, mut saw_tone) = (false, false);
    for start in working {
        let (grant, reworks) = task_grant(&host, start.task);
        let files: Vec<_> = grant.iter().map(fair_base::RepoEntry::as_file).collect();
        if files == [Some(&SHADE_SHEET)] {
            saw_shade = true;
            assert_eq!(reworks.as_slice(), std::slice::from_ref(&SHADE_SHEET));
            let written = story.writing(SHADE_SHEET.clone(), "Light, dark or grey.\n");
            let verdict = host.hand(&start, written, StatedTies::default());
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        } else {
            saw_tone = true;
            assert_eq!(files, [Some(&TONE_SHEET)]);
            assert!(
                reworks.is_empty(),
                "tone does not see shade's rework: {reworks:?}"
            );
            let mut both = story.writing(SHADE_SHEET.clone(), "Reworked shade.\n");
            both.extend(story.writing(TONE_SHEET.clone(), "Warm, cool or neutral.\n"));
            let Verdict::SentBack { refused } = host.hand(&start, both, StatedTies::default())
            else {
                panic!(
                    "shade sheet lies outside the tone task's grant: {:?}",
                    host.said
                );
            };
            assert_eq!(
                refusals(&refused),
                [
                    "`sheets/shade.txt` lies outside what your task may write; the host reverted it in your worktree."
                ]
            );
            let written = story.writing(TONE_SHEET.clone(), "Warm, cool or neutral.\n");
            let verdict = host.hand(&start, written, StatedTies::default());
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }
    }
    assert!(saw_shade && saw_tone);
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn a_hand_edit_no_layer_carries_back_lands_with_its_row_in_one_rows_commit() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: false,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person edits the summary, which no layer carries back: one rows commit records the edit at the blob the follow read, with its row.
    let before = story.head();
    host.follow(&[("notes/summary.txt", Some("My words.\n"))], "My words");
    let landed = host.landed();
    let rows: Vec<&ViewCommit> = (landed.iter())
        .filter(|(kind, _)| *kind == JobCommit::Rows)
        .map(|(_, at)| at)
        .collect();
    let [rows] = rows[..] else {
        panic!("one rows commit lands: {landed:?}");
    };
    let record = story
        .text(rows, &fair_propagate::CarryRecord::path())
        .unwrap();
    let blob = story
        .repo
        .at(rows)
        .unwrap()
        .blob(&Story::notes(&SUMMARY))
        .unwrap()
        .unwrap();
    assert!(record.contains(&blob.to_string()), "{record}");
    let findings = story.text(rows, &fair_propagate::Rows::path()).unwrap();
    assert!(findings.contains("notes/summary.txt"), "{findings}");
    assert_ne!(rows, &before);
}

// A row whose text holds the language's mark sign and a cited path reads back unchanged from the rows file, save after save, and from the engine's saved state; a line with no teller cell is in no known form.
#[test]
fn a_row_reads_back_unchanged_from_the_rows_file_and_the_saved_state() {
    let line = "# fair-findings 1\nnotes/summary.txt\tmust-rewritten\tconcrete edit needed\tsee ⟦⟦ ⟦path notes/a.txt⟧ here, ⟦path notes/b.txt⟧⟦⟧ closed\tor ⟦⟦ there\t⟦layer docs⟧\n";
    let read = crate::RowsRead::read_bytes(line.as_bytes()).unwrap();
    assert!(read.bad.is_empty(), "{:?}", read.bad);
    let rows = read.rows;
    let texts: Vec<String> = (rows.iter())
        .map(|row| fair_base::Plainly(row.text()).to_string())
        .collect();
    assert_eq!(texts, ["see ⟦ `notes/a.txt` here, `notes/b.txt`⟧ closed"]);
    let mut saved = line.to_owned();
    for _ in 0..2 {
        let again = Whole::printed(&rows).0;
        assert_eq!(again, saved);
        let read = crate::RowsRead::read_bytes(again.as_bytes()).unwrap();
        assert_eq!(read.rows, rows, "{again}");
        saved = again;
    }
    let state = serde_json::to_vec(&rows).unwrap();
    let fair_form::Json(again) = fair_form::Json::<crate::Rows>::read_bytes(&state).unwrap();
    assert_eq!(again, rows);
    let untold =
        "# fair-findings 1\nnotes/summary.txt\tmust-rewritten\tconcrete edit needed\tsee\t\n";
    let read = crate::RowsRead::read_bytes(untold.as_bytes()).unwrap();
    assert_eq!((read.rows.iter().count(), read.bad.len()), (0, 1));
}

#[test]
fn a_cascade_a_persons_carry_back_set_off_waits_on_its_blast_until_a_person_continues_it() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(&files, Vec::new(), notes);
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person adds a size to the design and edits the summary by hand; the summary's carry back lands first.
    let design = format!("{PROJECT}enum size = small | large\n");
    host.follow(
        &[
            ("design/project.fair", Some(design.as_str())),
            ("notes/summary.txt", Some("Two colors and two sizes.\n")),
        ],
        "Add sizes",
    );
    let start = host.working("summary");
    assert!(start.design.is_some(), "the summary carries back");
    let verdict = host.hand(&start, Diff::new(), StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // The cascade it set off changes the design and runs tasks, so it waits on a person and no change begins.
    let Some(Decision::Blast {
        nodes,
        tasks,
        commits,
        backs,
    }) = host.asked.pop()
    else {
        panic!("the blast asks a person: {:?}", host.asked);
    };
    assert!(
        !nodes.is_empty() && !tasks.is_empty(),
        "{nodes:?} {tasks:?}"
    );
    assert!(
        !commits.is_empty() && backs.len() == 1,
        "{commits:?} {backs:?}"
    );
    assert_eq!(host.change(), None);
    assert_eq!(host.carrying.slot().decisions().len(), 1);

    // A person commits again while it waits, so the edit's commits grow.
    host.follow(&[("notes/more.txt", Some("More.\n"))], "Add notes");
    let grown = host.carrying.slot().decisions();
    let [Decision::Blast { commits: now, .. }] = grown.as_slice() else {
        panic!("the blast still waits: {grown:?}");
    };
    assert!(now.len() > commits.len(), "{now:?}");

    // An event that names another of its commits than the first opens the decision too, with both offers, since the slot holds one blast.
    let named = now.last().unwrap().clone();
    assert_ne!(named, now[0]);
    let opened = host
        .carrying
        .slot()
        .opened_by(&Said::BlastAsked { commit: named })
        .expect("the blast's event opens its decision");
    assert_eq!(
        opened.offers(),
        [
            Decided::Continue {
                commit: now[0].clone()
            },
            Decided::RevertEdit {
                commit: now[0].clone()
            }
        ]
    );

    // A person continues it, and its change begins.
    let next = host
        .carrying
        .mover()
        .decided(
            Decided::Continue {
                commit: now[0].clone(),
            },
            fair_base::Speaker::Person,
        )
        .unwrap();
    host.go(next);
    assert!(host.change().is_some(), "{:?}", host.said);
    assert_eq!(host.carrying.slot().decisions(), []);
}

#[test]
fn a_landed_change_is_undone_as_the_jobs_own_revert() {
    let story = Story::one(Vec::new());
    let start = story.head();
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    let landed = host.landed();
    let [(JobCommit::Change, _)] = &landed[..] else {
        panic!("the change lands: {landed:?}");
    };
    let change = host.began()[0];

    // The undo reverts what the land wrote, as the journal's revert of the change.
    let next = host.carrying.mover().owe(Owe::Undo(change)).unwrap();
    host.go(next);
    assert!(host.landed_kinds().contains(&JobCommit::Undo));
    let undone = story.head();
    assert_eq!(
        story.text(&undone, &Story::notes(&SUMMARY)),
        story.text(&start, &Story::notes(&SUMMARY))
    );
    let key = fair_project::LandKey::of(&change);
    assert!(story.repo.marks().unwrap().undone.contains(&key));

    // An undo of it again is refused as undone.
    let next = host.carrying.mover().owe(Owe::Undo(change)).unwrap();
    host.go(next);
    assert!(
        (host.said.iter()).any(|said| matches!(
            said,
            Said::Unbuilt {
                why: crate::Unbuilt(Unbuilt::Undone(_)),
                ..
            }
        )),
        "{:?}",
        host.said
    );
}

#[test]
fn an_override_of_a_landed_commit_runs_its_edit_again_or_names_what_to_undo() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    host.follow(
        &[(
            "design/project.fair",
            Some(&format!("{PROJECT}enum size = small | large\n")),
        )],
        "Add a size",
    );
    let taken = host.carrying.slot().taken();
    let Some(commit) = taken.first() else {
        panic!("the edit's commits are read: {:?}", host.said);
    };
    host.work("Two colors and two sizes.\n");
    host.landed_kinds();
    let carried = host.carrying.slot().settled().is_some();
    assert!(carried, "{:?}", host.said);

    // An override that reads the landed commit as standing runs nothing, and names the change that carried it to undo.
    let standing = Given {
        intent: sent("The size stands."),
        origins: [(commit.clone(), CommitOrigin::Upstream)].into(),
        ..Given::default()
    };
    let read = (host.carrying)
        .overriding(&story.repo, Some(commit.clone()), standing)
        .unwrap();
    let next = (host.carrying.mover()).owe(Owe::Override(read)).unwrap();
    let stands = next.said().iter().find_map(|said| match said {
        Said::Overridden(crate::Overrode::Stands { undo, .. }) => Some(undo.clone()),
        _ => None,
    });
    assert_eq!(stands.map(|undo| undo.len()), Some(1), "{:?}", next.said());
    host.go(next);

    // An override with another direction runs the landed edit's outputs again, which lands.
    let again = Given {
        intent: sent("Only one size."),
        ..Given::default()
    };
    let read = (host.carrying)
        .overriding(&story.repo, Some(commit.clone()), again)
        .unwrap();
    let next = (host.carrying.mover()).owe(Owe::Override(read)).unwrap();
    assert!(
        (next.said().iter())
            .any(|said| matches!(said, Said::Overridden(crate::Overrode::RunsAgain { .. }))),
        "{:?}",
        next.said()
    );
    host.go(next);
    host.work("One size.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn submit_check_timeout_sticks_task_instead_of_accepting() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    let timeout = || {
        End::fake(
            By::Bound {
                running: Vec::new(),
            },
            Printed::fake(
                Emitted::whole(&Whole("still running".to_owned())),
                Emitted::empty(),
            ),
        )
    };
    let story = Story::new(
        &[("design/project.fair".to_owned(), project)],
        (0..=crate::CHECK_RETRIES).map(|_| timeout()).collect(),
    );
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(
        matches!(verdict, Verdict::Stuck { .. }),
        "a timed-out check must stick the task instead of accepting: {verdict:?}"
    );
    assert_eq!(
        host.checks_ran,
        1 + crate::CHECK_RETRIES as usize,
        "a timed-out check must run 1 + CHECK_RETRIES times before sticking"
    );
    assert!(
        host.landed_kinds().is_empty(),
        "unverified work must not land after a timed-out check"
    );
}

#[test]
fn a_workers_own_run_with_no_verdict_does_not_answer_the_engines_later_ask() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    let story = Story::new(
        &[("design/project.fair".to_owned(), project)],
        // The engine's run for the task, and the one its settle asks for.
        vec![ended(0, "fine"), ended(0, "fine")],
    );
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    host.held_checks = Some(Vec::new());
    let next = host.handed(&start, written, StatedTies::default());
    host.go(next);
    let asked = host.held_checks.take().unwrap();
    let [checking] = &asked[..] else {
        panic!("the judge asks for the check the worker never ran: {asked:?}");
    };

    // The worker asked for the same check before it handed its work in, and that run ends only now.
    for ask in checking.asks() {
        let next = (host.carrying.mover()).checked(CheckedFor::task(start.task), ask.lost());
        host.go(next);
    }
    assert_eq!(host.checks_ran, 0);
    for ask in checking.asks() {
        let result = story.check(ask);
        let next = (host.carrying.mover()).checked(checking.evidence().clone(), result);
        host.go(next);
    }
    let verdict = host.verdict(start.task);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

/// A story whose project declares one check, its runs `runs`.
fn one_check(runs: Vec<End>) -> Story {
    Story::new(&results::checked(&[]), runs)
}

/// A run a person stopped.
fn stopped() -> End {
    End::fake(By::Stop, Printed::fake(Emitted::empty(), Emitted::empty()))
}

/// A run killed at its time limit.
fn timed_out() -> End {
    End::fake(
        By::Bound {
            running: Vec::new(),
        },
        Printed::fake(Emitted::empty(), Emitted::empty()),
    )
}

#[test]
fn a_workers_run_that_never_answered_is_run_anew_for_the_files_it_hands_in() {
    for unanswered in [stopped, timed_out] {
        run_anew_for_the_files_handed_in(unanswered());
    }
}

#[test]
fn a_check_that_times_out_for_the_worker_and_at_each_run_of_the_hand_in_says_what_happened() {
    let mut runs = vec![timed_out()];
    runs.extend((0..=crate::CHECK_RETRIES).map(|_| timed_out()));
    let story = one_check(runs);
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let handed = story.handed(&host.carrying, &start, written.clone(), "");
    let result = story.check(&handed.on.checks()[1]);
    let next = (host.carrying.mover()).checked(CheckedFor::task(start.task), result);
    host.go(next);

    let verdict = host.hand(&start, written, StatedTies::default());
    let Verdict::Stuck { refused } = &verdict else {
        panic!("{verdict:?}");
    };
    let said: String = (refused.iter())
        .map(|words| fair_base::Plainly(words).to_string())
        .collect();
    assert!(said.contains("ran out of time and was killed"), "{said}");
    assert!(!said.contains("no verdict"), "{said}");
    assert_eq!(host.checks_ran, 1 + crate::CHECK_RETRIES as usize);
}

/// The worker's own run ends as `unanswered`, and the engine's run of the same check passes the files handed in.
fn run_anew_for_the_files_handed_in(unanswered: End) {
    // The worker's run, the engine's own, and the one its settle asks for.
    let story = one_check(vec![unanswered, ended(0, "fine"), ended(0, "fine")]);
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let handed = story.handed(&host.carrying, &start, written.clone(), "");
    let result = story.check(&handed.on.checks()[1]);
    let next = (host.carrying.mover()).checked(CheckedFor::task(start.task), result);
    host.go(next);

    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

#[test]
fn a_workers_run_stopped_after_its_hand_in_does_not_answer_the_engines_ask() {
    // The worker's stopped run, the engine's own, and the one its settle asks for.
    let story = one_check(vec![stopped(), ended(0, "fine"), ended(0, "fine")]);
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let handed = story.handed(&host.carrying, &start, written.clone(), "");
    let late = story.check(&handed.on.checks()[1]);

    // The stop lands once the work is handed in, before the engine has asked for the check.
    let judging = host.handed(&start, written, StatedTies::default());
    let heard = (host.carrying.mover()).checked(CheckedFor::task(start.task), late);
    host.go(judging);
    host.go(heard);
    let verdict = host.verdict(start.task);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

#[test]
fn a_stopped_run_the_hand_in_asked_for_sticks_the_task_and_is_not_asked_again() {
    let story = one_check(vec![stopped()]);
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(matches!(verdict, Verdict::Stuck { .. }), "{verdict:?}");
    assert_eq!(host.checks_ran, 1);
}

#[test]
fn each_asked_check_on_a_task_gets_its_own_no_verdict_retry() {
    let project = format!(
        "{PROJECT}\
         deliver.check first_check {{ program = \"check-first\", args = [] }}\n\
         deliver.check second_check {{ program = \"check-second\", args = [] }}\n"
    );
    let timeout = || {
        End::fake(
            By::Bound {
                running: Vec::new(),
            },
            Printed::fake(
                Emitted::whole(&Whole("still running".to_owned())),
                Emitted::empty(),
            ),
        )
    };
    let story = Story::new(
        &[("design/project.fair".to_owned(), project)],
        vec![
            // First asked check times out once, then second asked check times out once;
            // each retries once and passes, followed by two settle checks passing.
            timeout(),
            timeout(),
            ended(0, "ok"),
            ended(0, "ok"),
            ended(0, "ok"),
            ended(0, "ok"),
        ],
    );
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(
        matches!(verdict, Verdict::Holds { .. }),
        "each asked check must get its own retry before accepting: {verdict:?}"
    );
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    assert!(
        host.checks_ran >= 4,
        "expected both checks to run twice on submit (plus settle), got {}",
        host.checks_ran
    );
}

#[test]
fn submit_check_failing_outside_grant_blocks_and_grows_owning_deliverable_then_sticks_on_repeat() {
    let mut files = notes(2, None);
    files[1]
        .1
        .push_str("deliver.check part0_check { program = \"check-part0\", args = [] }\n");
    let story = Story::with_target(
        &files,
        vec![
            // Initial carry: part0 summary submit + settle check.
            ended(0, "ok"),
            ended(0, "ok"),
            // Part0 change: first submit fails with an error in notes1/summary.txt (outside grant).
            ended(1, "notes1/summary.txt:1: upstream compile error"),
            // Unblocked part0/summary submits again after grown notes1/summary accepts; same error -> Stuck (no loop).
            ended(1, "notes1/summary.txt:1: still broken"),
        ],
        Box::new(note::OwnReadNotes(note::StoryNotes {
            findings: note::Findings::Taken,
            ..note::StoryNotes::default()
        })),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    host.work("One.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    let updated_part0 = "# fair\n\
        via deliver.note { path = \"../notes0\" }\n\
        enum shade0 = light | dark | mid\n\
        deliver.check part0_check { program = \"check-part0\", args = [] }\n";
    host.follow(
        &[("design/part0/note.fair", Some(updated_part0))],
        "Add mid shade to part0",
    );

    // First submit of part0/summary fails in notes1/summary.txt: must NOT accept, and must grow notes1/summary.
    let p0 = host.working("summary");
    let p0_file: RepoPath = "notes0/summary.txt".parse().unwrap();
    let verdict = host.hand(
        &p0,
        story.writing(p0_file.clone(), "Three shades.\n"),
        StatedTies::default(),
    );
    assert!(
        matches!(verdict, Verdict::SentBack { .. }),
        "first out-of-grant failure should block and send back while growing upstream: {verdict:?}"
    );
    assert!(host.landed_kinds().is_empty(), "blocked task must not land");

    // The grown upstream task (notes1/summary) now runs and accepts.
    let p1 = host.working("summary");
    assert_ne!(
        p1.task, p0.task,
        "grown upstream task must be distinct from blocked task"
    );
    let p1_file: RepoPath = "notes1/summary.txt".parse().unwrap();
    let p1_verdict = host.hand(
        &p1,
        story.writing(p1_file, "Fixed.\n"),
        StatedTies::default(),
    );
    assert!(
        matches!(p1_verdict, Verdict::Holds { .. }),
        "{p1_verdict:?}"
    );

    // Now part0/summary wakes up behind notes1/summary; hitting the same unowned path again must go Stuck (no loop).
    let p0_again = host.working("summary");
    assert_eq!(
        p0_again.task, p0.task,
        "blocked task must wake once upstream accepts"
    );
    let verdict2 = host.hand(
        &p0_again,
        story.writing(p0_file, "Three shades again.\n"),
        StatedTies::default(),
    );
    assert!(
        matches!(verdict2, Verdict::Stuck { .. }),
        "repeated out-of-grant failure after upstream grew once must stick: {verdict2:?}"
    );
    assert!(
        host.landed_kinds().is_empty(),
        "unverified task must never land"
    );
}

#[test]
fn blast_cascade_skips_preexisting_not_carried_units() {
    let files = notes(2, None);
    let story = Story::with_target(
        &files,
        Vec::new(),
        Box::new(note::OwnReadNotes(note::StoryNotes {
            back: true,
            ..note::StoryNotes::default()
        })),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // Pause before starting a scoped run for notes0 only, so the host doesn't auto-start c2 for notes1 while we work.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    let next = host
        .carrying
        .mover()
        .cancel()
        .expect("cancel initial carry");
    host.go(next);
    let (_, next) = host.carrying.mover().run(Rerun {
        paths: vec!["notes0".parse().unwrap()],
        ..Rerun::default()
    });
    host.go(next);
    let next = host.carrying.mover().pause(false);
    host.go(next);
    // Complete ONLY notes0's summary task (list already accepted deterministically), landing notes0 while notes1 remains NotCarried.
    let s0 = host.working("summary");
    let v0 = host.hand(
        &s0,
        story.writing("notes0/summary.txt".parse().unwrap(), "Two shades.\n"),
        StatedTies::default(),
    );
    assert!(matches!(v0, Verdict::Holds { .. }), "{v0:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // If the host auto-queued an uncarried change for notes1 after c2 landed, cancel it while paused so the hand edit triggers Back cleanly.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    if host.change().is_some() {
        let next = host.carrying.mover().cancel().expect("cancel notes1 carry");
        host.go(next);
    }

    // Hand-edit notes0/summary.txt while paused, then resume and read so its back-carry updates design/part0/note.fair.
    host.edit(
        &[("notes0/summary.txt", Some("Three shades.\n"))],
        "Hand edit notes0 summary",
    );
    let next = host.carrying.mover().pause(false);
    host.go(next);
    host.read();
    let back = host.working("summary");
    assert!(back.design.is_some(), "notes0 summary carries back");
    let updated_part0 =
        "# fair\nvia deliver.note { path = \"../notes0\" }\nenum shade0 = light | dark | mid\n";
    let diff = story.writing("design/part0/note.fair".parse().unwrap(), updated_part0);
    let verdict = host.hand(&back, diff, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // Blast asks about cascading part0 -> notes0/list, and must NOT pull in untouched pre-existing NotCarried notes1!
    let Some(Decision::Blast { tasks, .. }) = host.asked.pop() else {
        panic!("expected Blast decision after back-carry: {:?}", host.asked);
    };
    assert!(
        !tasks.is_empty(),
        "expected notes0/list to be planned in blast cascade"
    );
    assert!(
        tasks
            .iter()
            .all(|task| !task.why.contains(&fair_layer::TaskWhy::NotCarried)),
        "blast cascade must not pull in pre-existing NotCarried units: {tasks:?}"
    );
}

#[test]
fn direct_fair_edit_skips_preexisting_not_carried_units() {
    let files = notes(2, None);
    let story = Story::with_target(
        &files,
        Vec::new(),
        Box::new(note::OwnReadNotes(note::StoryNotes {
            back: true,
            ..note::StoryNotes::default()
        })),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // Pause, cancel the initial full carry, and carry ONLY notes0 so notes1 stays NotCarried.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    let next = host
        .carrying
        .mover()
        .cancel()
        .expect("cancel initial carry");
    host.go(next);
    let (_, next) = host.carrying.mover().run(Rerun {
        paths: vec!["notes0".parse().unwrap()],
        ..Rerun::default()
    });
    host.go(next);
    let next = host.carrying.mover().pause(false);
    host.go(next);
    let s0 = host.working("summary");
    let v0 = host.hand(
        &s0,
        story.writing("notes0/summary.txt".parse().unwrap(), "Two shades.\n"),
        StatedTies::default(),
    );
    assert!(matches!(v0, Verdict::Holds { .. }), "{v0:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // Pause and cancel any auto-queued carry for notes1 so we start from a settled notes0 with notes1 still NotCarried.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    if host.change().is_some() {
        let next = host.carrying.mover().cancel().expect("cancel notes1 carry");
        host.go(next);
    }

    // Directly hand-edit design/part0/note.fair and commit; only notes0 should wake, NOT untouched pre-existing NotCarried notes1.
    host.edit(
        &[(
            "design/part0/note.fair",
            Some("# fair\nvia deliver.note { path = \"../notes0\" }\nenum shade0 = light | dark | mid\n"),
        )],
        "Edit part0 design directly",
    );
    let next = host.carrying.mover().pause(false);
    host.go(next);
    host.read();
    let working_files: Vec<String> = host
        .working
        .values()
        .map(|start| story.file_of(&host.stage(start.task)).to_string())
        .collect();
    assert!(
        working_files.iter().any(|p| p.starts_with("notes0/")),
        "expected notes0 to wake on direct part0 design edit: {working_files:?}"
    );
    assert!(
        working_files.iter().all(|p| !p.starts_with("notes1/")),
        "direct edit of part0 must not pull in untouched pre-existing NotCarried notes1: {working_files:?}"
    );
}

#[test]
fn settle_keeps_heard_results_across_restart_and_runs_only_missing_checks() {
    let project = format!(
        "{PROJECT}\
deliver.check one {{ program = \"check-one\", args = [] }}\n\
deliver.check two {{ program = \"check-two\", args = [] }}\n"
    );
    let story = Story::new(
        &[("design/project.fair".to_owned(), project)],
        vec![
            // Submit checks for summary: one and two pass.
            ended(0, "one ok"),
            ended(0, "two ok"),
            // First settle after initial carry.
            ended(0, "one first settle"),
            ended(0, "two first settle"),
            // Second settle: `one` passes before restart; `two` runs after restart.
            ended(0, "one settle ok"),
            ended(0, "two settle ok"),
        ],
    );
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // Hold settle checks by running a fresh edit after the initial carry settles, or hold before the land finishes:
    // Edit an unrelated file so the tip moves and settles with checks held.
    let _ = host.landed();
    host.held_checks = Some(Vec::new());
    host.edit(&[("README.md", Some("Notes.\n"))], "Add readme");
    if host.reader.is_some() {
        let given = Given {
            intent: sent("Add a readme."),
            kinds: [(
                fair_base::fixed!(RepoPath, "README.md"),
                EditKind::TechnicalChange,
            )]
            .into(),
            ..Given::default()
        };
        let (next, _) = host.carrying.mover().reading(given).unwrap();
        host.go(next);
    }
    let held = host.held_checks.take().unwrap();
    assert_eq!(held.len(), 1, "one settle check batch held: {held:?}");
    let checking = &held[0];
    assert_eq!(checking.asks().len(), 3, "design, one, two");

    // Feed design and `one`, leaving `two` unheard, then restart.
    for ask in &checking.asks()[..2] {
        let next = host.checked(checking, story.check(ask));
        host.go(next);
    }
    assert!(host.carrying.slot().settled().is_none());

    // Restart: only the missing check (`two`) is asked, and settling finishes using the 4th scripted run.
    let saved: BTreeMap<_, _> = (host.carrying.parts().into_iter())
        .map(|part| (part.key(), part.value()))
        .collect();
    let line = serde_json::to_vec(&saved).unwrap();
    let fair_form::Json(parts) = fair_form::Json::<SavedParts>::read_bytes(&line).unwrap();
    let mut read = SavedCarrying::default();
    read.apply(parts, &[]);
    let carrying = read.restore(&story.engine, &story.repo).unwrap();

    let mut restarted = Host {
        story: &story,
        settles: recorded::Settles::of(&carrying),
        carrying,
        said: Vec::new(),
        asked: Vec::new(),
        working: BTreeMap::new(),
        verdicts: BTreeMap::new(),
        reader: None,
        freed: Vec::new(),
        reviews_opened: Vec::new(),
        supervisor_opens: 0,
        told: Vec::new(),
        held: None,
        holds: JobCommit::Change,
        steps: None,
        held_checks: Some(Vec::new()),
        checks_ran: 0,
        imports_read: 0,
        failing: VecDeque::new(),
    };
    let tip = Head::On(story.head());
    let next = (restarted.carrying.mover()).started(tip, None, Room::Background { cap: 2 }, false);
    restarted.go(next);
    let after_restart = restarted.held_checks.take().unwrap();
    assert_eq!(after_restart.len(), 1);
    let asked_names: Vec<String> = after_restart[0]
        .asks()
        .iter()
        .map(|ask| ask.check().to_string())
        .collect();
    assert_eq!(asked_names, ["two"]);

    // Deliver `two` and confirm the tip settles.
    let result = story.check(&after_restart[0].asks()[0]);
    let next = restarted.checked(&after_restart[0], result);
    restarted.go(next);
    assert_eq!(restarted.carrying.slot().settled(), Some(&story.head()));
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
    let story = Story::one(Vec::new());
    let head = story.head();
    let Story {
        dir,
        engine,
        repo,
        checks,
        ..
    } = story;
    ReadFixture {
        _dir: dir,
        carrying: Carrying::default(),
        engine,
        repo,
        checks,
        head,
    }
}

/// Fixture for `look::tests`: a `Carrying` with an active running change and a working task.
pub(crate) fn running_read_fixture() -> (ReadFixture, TaskId) {
    let story = Story::one(Vec::new());
    let host = Host::start(&story);
    let task = host.working("summary").task;
    let carrying = host.carrying;
    let head = story.head();
    let Story {
        dir,
        engine,
        repo,
        checks,
        ..
    } = story;
    (
        ReadFixture {
            _dir: dir,
            carrying,
            engine,
            repo,
            checks,
            head,
        },
        task,
    )
}

/// Measures the incremental saved bytes after a wake on a project with `count` note deliverables.
fn wake_save_bytes(count: usize) -> usize {
    let files = notes(count, Some(("color\n", "Colors.\n")));
    let notes_target = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: true,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(&files, Vec::new(), notes_target);
    let mut host = Host::start(&story);
    // Finish the initial import + chunked pass changes so the project is settled.
    while host.change().is_some() {
        host.work("batch\n");
    }
    assert!(host.change().is_none(), "initial import and pass settle");

    // Add a new enum `shade` to the design so every deliverable's summary carries it; list does not read `shade` yet (tied=true).
    let mut project = story
        .text(
            &story.head(),
            &fair_base::fixed!(RepoPath, "design/project.fair"),
        )
        .unwrap();
    project.push_str("enum shade = light | dark\n");
    host.follow(&[("design/project.fair", Some(&project))], "Add shade");

    // Record the last-written PartVersion of every state part before the wake.
    let saved_versions: BTreeMap<crate::StateKey, fair_base::PartVersion> = host
        .carrying
        .parts()
        .into_iter()
        .map(|part| (part.key(), part.version()))
        .collect();
    let tasks_before = host.carrying.slot().change().unwrap().tasks().len();

    // Hand back one summary task with a stated tie for `shade`, waking its deliverable's list task.
    let start = host.working("summary");
    let stage = host.stage(start.task);
    let file = story.file_of(&stage);
    let verdict = host.hand(
        &start,
        story.writing(file, "Two colors and shades.\n"),
        stating("shade"),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    let tasks_after = host.carrying.slot().change().unwrap().tasks().len();
    assert!(
        tasks_after > tasks_before,
        "summary result woke a list task: before={tasks_before}, after={tasks_after}"
    );

    // Serialize ONLY the parts whose version moved since `saved_versions` (the incremental save line).
    let moved: BTreeMap<_, _> = host
        .carrying
        .parts()
        .into_iter()
        .filter(|part| saved_versions.get(&part.key()).copied() != Some(part.version()))
        .map(|part| (part.key(), part.value()))
        .collect();
    assert!(!moved.is_empty(), "a wake moves at least one state part");
    serde_json::to_vec(&moved).unwrap().len()
}

#[test]
fn wake_save_bytes_grow_at_most_linearly_from_4_to_32_deliverables() {
    let at_4 = wake_save_bytes(4);
    let at_32 = wake_save_bytes(32);
    // 32 / 4 = 8x deliverables; linear growth means at most 8x bytes (and with per-task parts, near constant).
    assert!(
        at_32 <= at_4 * 8,
        "expected at most linear growth from 4 to 32 deliverables: at_4={at_4} bytes, at_32={at_32} bytes"
    );
}

#[test]
fn move_started_after_finish_resumes_cleanly_by_the_one_ended_flag() {
    let story = Story::new(&notes(1, Some(("color\n", "Colors.\n"))), Vec::new());
    let mut host = Host::start(&story);
    host.work("Colors.\n");
    let tip = host.carrying.slot().tip().unwrap().clone();
    assert_eq!(host.carrying.slot().ended(), None);

    let (dropped, next) = host.carrying.mover().finish().unwrap();
    assert_eq!(dropped, None);
    host.go(next);
    assert_eq!(host.carrying.slot().ended(), Some(&tip));
    assert_eq!(
        host.carrying.slot().stands(&Head::On(tip.clone())),
        crate::JobStands::Finished
    );

    // Restoring the saved state preserves the single ended flag before a new start.
    let saved_json = {
        let map: BTreeMap<_, _> = host
            .carrying
            .parts()
            .into_iter()
            .map(|part| (part.key(), part.value()))
            .collect();
        serde_json::to_vec(&map).unwrap()
    };
    let mut saved = SavedCarrying::default();
    let fair_form::Json(parts) = fair_form::Json::<SavedParts>::read_bytes(&saved_json).unwrap();
    saved.apply(parts, &[]);
    let mut restored = saved.restore(&story.engine, &story.repo).unwrap();
    assert_eq!(restored.slot().ended(), Some(&tip));
    assert_eq!(
        restored.slot().stands(&Head::On(tip.clone())),
        crate::JobStands::Finished
    );

    // Move::started clears the ended flag and carries new work cleanly.
    let next = restored.mover().started(
        Head::On(tip.clone()),
        None,
        Room::Background { cap: 2 },
        false,
    );
    host.carrying = restored;
    host.go(next);
    assert_eq!(host.carrying.slot().ended(), None);
    assert_ne!(
        host.carrying.slot().stands(&Head::On(tip.clone())),
        crate::JobStands::Finished
    );
    let mut project = story
        .text(
            &story.head(),
            &fair_base::fixed!(RepoPath, "design/project.fair"),
        )
        .unwrap();
    project.push_str("enum shade = light | dark\n");
    host.follow(&[("design/project.fair", Some(&project))], "Add shade");
    host.work("Colors and shades.\n");
    assert_eq!(host.carrying.slot().ended(), None);
    assert_eq!(
        host.carrying.slot().stands(&Head::On(story.head())),
        crate::JobStands::Settled
    );
}

#[test]
fn reviews_share_the_engines_room_and_the_supervisor_takes_none() {
    let story = Story::new(&notes(2, Some(("color\n", "Colors.\n"))), Vec::new());
    let mut host = Host::start(&story);
    host.work("Colors.\n");
    let tip = host.carrying.slot().tip().unwrap().clone();

    // Trigger two tasks in parallel; Room::Background { cap: 2 } fills both slots.
    let mut project = story
        .text(
            &story.head(),
            &fair_base::fixed!(RepoPath, "design/project.fair"),
        )
        .unwrap();
    project.push_str("enum shade = light | dark\n");
    host.follow(&[("design/project.fair", Some(&project))], "Add shade");
    assert_eq!(host.working.len(), 2);

    // With both room slots busy, the supervisor launches beside them, and a review waits for room.
    let next = host.carrying.mover().need_supervisor(Some(5));
    host.go(next);
    assert_eq!(
        host.carrying.slot().supervising().state(),
        SupervisorState::Launched
    );
    assert_eq!(host.supervisor_opens, 1);
    assert_eq!(host.working.len(), 2);

    let asked = host
        .carrying
        .slot()
        .reviews()
        .ask(
            &story.repo,
            crate::ReviewTarget::chosen(tip.clone()),
            &crate::ReviewStart::Next,
            42,
        )
        .unwrap();
    let crate::ReviewAsked::Launch(ask) = asked else {
        panic!("the work leaves a range to read: {asked:?}");
    };
    let (review_id, next) = host.carrying.mover().begin_review(ask);
    assert!(review_id.is_some());
    host.go(next);
    assert!(host.carrying.slot().reviews().running().is_none());
    assert!(host.carrying.slot().reviews().waiting().is_some());
    assert_eq!(host.reviews_opened, [] as [crate::ReviewRun; 0]);

    // Finishing one task frees one room slot, which the waiting review takes.
    let first = host.working.values().next().unwrap().clone();
    let stage = host.stage(first.task);
    let file = story.file_of(&stage);
    let verdict = host.hand(
        &first,
        story.writing(file, "Shaded.\n"),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(host.reviews_opened.len(), 1);
    assert_eq!(
        host.carrying.slot().reviews().running().map(|run| run.id),
        review_id
    );

    // State parts save and restore both Reviews and Supervising cleanly.
    let saved_json = {
        let map: BTreeMap<_, _> = host
            .carrying
            .parts()
            .into_iter()
            .map(|part| (part.key(), part.value()))
            .collect();
        serde_json::to_vec(&map).unwrap()
    };
    let mut saved = SavedCarrying::default();
    let fair_form::Json(parts) = fair_form::Json::<SavedParts>::read_bytes(&saved_json).unwrap();
    saved.apply(parts, &[]);
    let restored = saved.restore(&story.engine, &story.repo).unwrap();
    assert_eq!(restored.slot().supervising().heard(), Some(5));
    assert_eq!(
        restored.slot().reviews().running().map(|run| run.id),
        review_id
    );

    // Ending the review as finished advances the next-range watermark.
    let review = review_id.unwrap();
    let next = (host.carrying.mover())
        .review_ended(review, Some(crate::ReviewEnd::default()))
        .unwrap();
    host.go(next);
    assert!(host.carrying.slot().reviews().running().is_none());
    assert!(
        host.carrying
            .slot()
            .reviews()
            .read(&crate::ReviewTarget::chosen(tip.clone()))
    );
}

/// Hands back every working task in the current change, writing its granted file for `sheet` tasks and `story.file_of` for other tasks.
fn finish_change(host: &mut Host<'_>, text: &str) {
    let change = host.change();
    while host.change() == change
        && let Some(start) = host.working.values().next().cloned()
    {
        let stage = host.stage(start.task);
        let diff = if start.design.is_some() {
            Diff::new()
        } else if stage.layer.name().as_str() == "sheet" {
            let (grant, _) = task_grant(host, start.task);
            match grant.first().and_then(fair_base::RepoEntry::as_file) {
                Some(path) => host.story.writing(path.clone(), text),
                None => Diff::new(),
            }
        } else {
            host.story.writing(host.story.file_of(&stage), text)
        };
        let verdict = host.hand(&start, diff, StatedTies::default());
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
}

/// Runs a wake on one `note` deliverable in a project with `count` untouched `draft` deliverables and `count` `sheet` units/tiles (after `count - 1` `sheet` tasks have already closed), returning `[work_reads, tile_walks, task_walks]` for that single wake + step + judge + schedule cycle.
fn wake_change_cost(count: usize) -> [usize; 3] {
    let mut files = vec![
        (
            "design/project.fair".to_owned(),
            "# fair 1.0\nenum color = red | green\n".to_owned(),
        ),
        (
            "design/note/note.fair".to_owned(),
            "# fair\nvia deliver.note { path = \"../notes\" }\n".to_owned(),
        ),
        (format!("notes/{LIST}"), "color\n".to_owned()),
        (format!("notes/{SUMMARY}"), "Colors.\n".to_owned()),
    ];
    let mut sheet = "# fair\nvia deliver.sheet { path = \"../sheets\" }\n".to_owned();
    for at in 0..count {
        use std::fmt::Write as _;
        let _ = writeln!(sheet, "enum item{at} = a | b");
        files.push((format!("sheets/item{at}.txt"), "initial\n".to_owned()));
        files.push((
            format!("design/draft{at}/draft.fair"),
            format!(
                "# fair\nvia deliver.draft {{ path = \"../drafts{at}\" }}\nenum d{at} = x | y\n"
            ),
        ));
        files.push((format!("drafts{at}/{SUMMARY}"), "initial\n".to_owned()));
    }
    files.push(("design/sheets/sheet.fair".to_owned(), sheet));

    let notes_target = note::StoryNotes {
        sheet_room: Some(1),
        back: true,
        tied: true,
        ..Default::default()
    };
    let story = Story::with(&files, Vec::new(), notes_target);
    let mut host = Host::start(&story);
    while host.change().is_some() {
        finish_change(&mut host, "initial\n");
    }

    // Edit `color` (triggers 1 `note/summary` task) and every `item{at}` (triggers `count` `sheet` tasks), leaving all `count` `draft` deliverables untouched.
    let mut project = story
        .text(
            &story.head(),
            &fair_base::fixed!(RepoPath, "design/project.fair"),
        )
        .unwrap();
    project.push_str("enum shade = light | dark\n");
    let mut updated_sheet = "# fair\nvia deliver.sheet { path = \"../sheets\" }\n".to_owned();
    for at in 0..count {
        use std::fmt::Write as _;
        let _ = writeln!(updated_sheet, "enum item{at} = a | b | c");
    }
    host.follow(
        &[
            ("design/project.fair", Some(&project)),
            ("design/sheets/sheet.fair", Some(&updated_sheet)),
        ],
        "Add shade and update sheets",
    );

    // Finish `count - 1` `sheet` tasks so `count - 1` tasks are closed in `Tasks`, while 1 `sheet` task and 1 `note/summary` task remain open.
    for _ in 0..(count - 1) {
        let start = (host.working.values())
            .find(|start| host.stage(start.task).layer.name().as_str() == "sheet")
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "an open sheet task: working={:?}, said={:?}",
                    host.working, host.said
                )
            });
        let (grant, _) = task_grant(&host, start.task);
        let Some(path) = grant.first().and_then(fair_base::RepoEntry::as_file) else {
            panic!("sheet task grant holds its file: {grant:?}");
        };
        let verdict = host.hand(
            &start,
            story.writing(path.clone(), "updated\n"),
            StatedTies::default(),
        );
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }

    // Look up the target task before clearing counters so the measurement covers only the engine call.
    let start = host.working("summary");
    let stage = host.stage(start.task);
    let file = story.file_of(&stage);

    // Clear all counters right before the single measured wake.
    let _ = story.shapes.take_total();
    let _ = host.carrying.take_tile_walks();
    let _ = host.carrying.take_task_walks();

    // Hand back the 1 `note/summary` task with a stated tie for `shade`, waking only `note/list`.
    let verdict = host.hand(
        &start,
        story.writing(file, "Colors and shades.\n"),
        stating("shade"),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let work_reads = usize::try_from(story.shapes.take_total()).unwrap();
    let tile_walks = host.carrying.take_tile_walks();
    let task_walks = host.carrying.take_task_walks();
    assert!(work_reads > 0, "expected work() reads during wake");
    assert!(tile_walks > 0, "expected Plan::tiles_of lookup during wake");
    assert!(task_walks > 0, "expected indexed task queries during wake");
    [work_reads, tile_walks, task_walks]
}

/// Runs a one-node design edit on a `sheet` deliverable holding `count` nodes (one unit and one tile per node), returning `[work_reads, task_walks]` for `follow` + `plan` + `step` + `hand` + `land`.
fn sheet_edit_cost(count: usize) -> [usize; 2] {
    let mut design = "# fair 1.0\nvia deliver.sheet { path = \"../sheets\" }\n".to_owned();
    for at in 0..count {
        use std::fmt::Write as _;
        let _ = writeln!(design, "enum item{at} = a | b");
    }
    let notes_target = note::StoryNotes {
        asks: None,
        sheet_room: Some(1),
        back: true,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(
        &[("design/project.fair".to_owned(), design.clone())],
        Vec::new(),
        notes_target,
    );
    let mut host = Host::start(&story);
    while host.change().is_some() {
        finish_change(&mut host, "initial\n");
    }

    let _ = story.shapes.take_total();
    let _ = host.carrying.take_task_walks();

    let updated = design.replace("enum item0 = a | b\n", "enum item0 = a | b | c\n");
    host.follow(&[("design/project.fair", Some(&updated))], "Edit item0");
    let start = host.working("sheet");
    let verdict = host.hand(
        &start,
        story.writing("sheets/item0.txt".parse::<RepoPath>().unwrap(), "updated\n"),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert!(host.change().is_none());

    let work_reads = usize::try_from(story.shapes.take_total()).unwrap();
    let task_walks = host.carrying.take_task_walks();
    assert!(work_reads > 0, "expected work() read on the changed stage");
    [work_reads, task_walks]
}

#[test]
fn small_change_cost_stays_constant_as_untouched_units_and_tasks_grow() {
    assert_eq!(wake_change_cost(2), wake_change_cost(16));
    assert_eq!(sheet_edit_cost(2), sheet_edit_cost(16));
}

#[test]
fn works_before_reads_the_edits_start_once_across_follow_back_and_carry() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let color = color_tied(&mut host, false);

    // Follow and Back plan shared one read of the edit's start works.
    assert_eq!(story.engine.works_before_reads(), 1);

    let start = host.working("summary");
    host.steps = Some(Vec::new());
    let verdict = host.hand(&start, Diff::new(), StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // Forward Carry plan reused the cached start works with no second read.
    carries_on(&mut host, color);
    assert_eq!(story.engine.works_before_reads(), 1);
}

#[test]
fn an_accepted_task_records_its_units_from_the_work_at_its_input_when_the_plan_moves() {
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: true,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let story = Story::with(
        &[("design/project.fair".to_owned(), PROJECT.to_owned())],
        Vec::new(),
        notes,
    );
    let color = story.node("color");
    let ties = RepoPath::from(&DesignFile::Ties);
    story.edit(
        &[(
            ties.as_str(),
            Some(&format!(
                "# fair-ties 1\n{color}\t{}\t\tnone\thost\n",
                story.holder(color)
            )),
        )],
        "Tie color",
    );
    let mut host = Host::start(&story);

    // `list` already ran and was accepted at the change's input while `summary` works.
    let (list_task, list_stage) = host
        .tasks()
        .into_iter()
        .find(|(_, stage)| stage.layer.name().as_str() == "list")
        .expect("list task in change");
    let list_unit = {
        let slot = host.carrying.in_slot().unwrap();
        let unit = slot.change.plan.units_of(list_task, slot.tasks)[0].clone();
        fair_propagate::LayerUnit {
            stage: list_stage,
            unit,
        }
    };
    let expected = host
        .carrying
        .in_slot()
        .unwrap()
        .change
        .plan
        .works()
        .inputs(&list_unit)
        .expect("list unit digest at its input");

    // `summary` states an updated `none` row for `color`, moving `plan.works()` for `list` before the land.
    let start = host.working("summary");
    let updated_tie = StatedTies {
        add: vec![StatedTie {
            node: "color".parse().unwrap(),
            place: None,
            item: None,
            role: TieRole::NONE,
            reason: Some("changed".parse().unwrap()),
        }],
        remove: Vec::new(),
    };
    let verdict = host.hand(
        &start,
        story.writing(Story::notes(&SUMMARY), "Two colors.\n"),
        updated_tie,
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    // The change lands, and then a change of its own carries `list` again, whose input `summary`'s row moved.
    let landed = host.landed();
    assert_eq!(
        landed.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
        [JobCommit::Change, JobCommit::Change]
    );

    // The landed tree's work for `list` moved past `list`'s input, while the recorded digest equals `list`'s input work.
    let head = story.repo.at(&landed[0].1).unwrap();
    let landed_works =
        Engine::works(&story.engine.read(head.at().unwrap(), Found::none())).unwrap();
    let moved = landed_works
        .inputs(&list_unit)
        .expect("list unit digest at landed tree");
    assert_ne!(
        moved, expected,
        "summary's row moved list's work before land"
    );
    let record = fair_propagate::CarryRecord::at(&head, story.engine.layers()).unwrap();
    assert_eq!(record.part(&list_unit), Some(expected));
}

/// A task stuck twice on different reasons: only the second stuck fact opens the decision, which holds `why`.
fn only_the_last_stuck_fact_opens_the_decision(
    host: &Host<'_>,
    why: &fair_base::SaidFailure<FindingCites>,
) {
    let stuck: Vec<&Said> = (host.said.iter())
        .filter(|said| matches!(said, Said::Stuck { .. }))
        .collect();
    let slot = host.carrying.slot();
    assert_eq!(stuck.len(), 2, "{:?}", host.said);
    assert_eq!(slot.opened_by(stuck[0]), None);
    assert!(
        matches!(
            slot.opened_by(stuck[1]),
            Some(Decision::Stuck {
                on: crate::StuckOn(StuckOnKind::Unlaunched { why: open }),
                ..
            }) if open == *why
        ),
        "{:?}",
        host.said
    );
}

/// A summary worker ends after writing part of the summary.
fn stuck_with_saved_edits(story: &Story) -> (Host<'_>, TaskId) {
    let mut host = Host::start(story);
    let start1 = host.working("summary");

    let draft = StatedTies {
        add: vec![reloc_target::places_tie("color", "summary.txt")],
        remove: Vec::new(),
    };
    let next = host.carrying.mover().stage_ties(start1.task, draft);
    host.go(next);
    // First worker edits `notes/summary.txt` and exits, keeping its edits in `kept_commit`.
    let summary = Story::notes(&SUMMARY);
    let input_tree = story.repo.at(&start1.input).unwrap();
    let edited = crate::trees::moved(
        &input_tree,
        crate::trees::WrittenBy::Taken,
        &story.writing(summary, "Half-written summary.\n"),
    )
    .unwrap();
    let kept_commit = story
        .repo
        .commit_of(
            &edited,
            &[&start1.input],
            &fair_project::NewMessage::new("fair: kept edits"),
        )
        .unwrap();

    let ended_words: crate::LayerWords = fair_base::said!("exit 1 before init: no worktree");
    let next = host.carrying.mover().session_ended(
        TaskHolder::Seat(start1.seat),
        SessionEnd::Ended {
            kept: Some(kept_commit),
            why: Some(ended_words.clone()),
        },
    );
    host.go(next);
    // An ended session sticks the task on StuckOn::Ended with its runtime's words and waits for a decision.
    assert!(
        host.asked.iter().any(|decision| matches!(
            decision,
            Decision::Stuck {
                task,
                on: crate::StuckOn(StuckOnKind::Ended { why: Some(why) }),
                ..
            } if *task == start1.task && *why == ended_words
        )),
        "{:?}",
        host.asked
    );
    (host, start1.task)
}

#[test]
fn only_a_person_can_start_over_and_discard_saved_edits() {
    let story = Story::one(Vec::new());
    let (mut host, task) = stuck_with_saved_edits(&story);
    let offers = stuck_offers(&host, task);
    assert!(matches!(offers[0], Decided::Retry { .. }));
    let start_over = offers
        .into_iter()
        .find(|offer| matches!(offer, Decided::StartOver { .. }))
        .unwrap();
    let refused = host
        .carrying
        .mover()
        .decided(start_over.clone(), fair_base::Speaker::Supervisor)
        .unwrap_err();
    assert_eq!(
        refused.found,
        crate::state::StateFound(StateFoundKind::PersonDecides)
    );
    let next = host
        .carrying
        .mover()
        .decided(start_over, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    let start = host.working("summary");
    assert_eq!(host.carrying.draft(task), Some(&StatedTies::default()));
    assert!(!start.kept);
    assert_ne!(
        story.text_from(&start, &Story::notes(&SUMMARY)).as_deref(),
        Some("Half-written summary.\n")
    );
}

#[test]
fn retry_keeps_saved_edits_even_after_a_failed_launch() {
    let story = Story::one(Vec::new());
    let (mut host, stuck) = stuck_with_saved_edits(&story);
    let change = host.change().unwrap();
    let (summary, half) = (Story::notes(&SUMMARY), Some("Half-written summary.\n"));
    let next = host
        .carrying
        .mover()
        .decided(
            Decided::Retry {
                change,
                task: stuck,
                model: None,
            },
            fair_base::Speaker::Supervisor,
        )
        .unwrap();
    host.go(next);
    let start2 = host.working("summary");
    assert_eq!(story.text_from(&start2, &summary).as_deref(), half);
    assert_eq!(host.carrying.draft(stuck).unwrap().add.len(), 1);
    assert!(start2.kept);

    // Second seat fails to launch, leaving the task stuck.
    let refused =
        fair_base::SaidFailure::<FindingCites>::of(&fair_base::Unparsed::new("launch", "refused"));
    let next = host.carrying.mover().session_ended(
        TaskHolder::Seat(start2.seat),
        SessionEnd::Unlaunched {
            why: refused.clone(),
        },
    );
    host.go(next);
    assert!(
        host.asked.iter().any(|decision| matches!(
            decision,
            Decision::Stuck {
                task,
                on: crate::StuckOn(StuckOnKind::Unlaunched { why }),
                ..
            } if *task == stuck && *why == refused
        )),
        "{:?}",
        host.asked
    );
    only_the_last_stuck_fact_opens_the_decision(&host, &refused);

    // Relaunching starts the new seat from the worker's kept edits, not the change's accepted commit.
    let next = host
        .carrying
        .mover()
        .decided(
            Decided::Retry {
                change,
                task: stuck,
                model: None,
            },
            fair_base::Speaker::Person,
        )
        .unwrap();
    host.go(next);
    let start3 = host.working("summary");
    assert_eq!(story.text_from(&start3, &summary).as_deref(), half);
    assert!(start3.kept);
}

#[test]
fn reopening_a_saved_state_with_a_handed_result_does_not_restart_its_worker() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let start = host.working("summary");

    // Pause so handing back leaves the result waiting in the state without judging it yet.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    let next = host.handed(
        &start,
        story.writing(Story::notes(&SUMMARY), "Two colors.\n"),
        StatedTies::default(),
    );
    let (actions, _) = next.into_parts();
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Read(read) if read.kind() == ReadKind::JUDGE)),
        "paused host holds judge read"
    );

    // Save and restore the state, then start unpaused and inspect the returned actions directly.
    let saved: BTreeMap<_, _> = (host.carrying.parts().into_iter())
        .map(|part| (part.key(), part.value()))
        .collect();
    let line = serde_json::to_vec(&saved).unwrap();
    let fair_form::Json(parts) = fair_form::Json::<SavedParts>::read_bytes(&line).unwrap();
    let mut read = SavedCarrying::default();
    read.apply(parts, &[]);
    let mut carrying = read.restore(&story.engine, &story.repo).unwrap();

    let reopened = carrying.mover().started(
        Head::On(story.head()),
        None,
        Room::Background { cap: 2 },
        false,
    );
    let mut has_task_open = false;
    let mut has_judge = false;
    for action in reopened.actions() {
        match action {
            Action::Seat(SeatMove::Open(Start::Task(opened))) if opened.seat == start.seat => {
                has_task_open = true;
            }
            Action::Read(read) if read.kind() == ReadKind::JUDGE => has_judge = true,
            _ => {}
        }
    }
    assert!(
        !has_task_open,
        "reopen must not issue Start::Task for a seat whose result already waits"
    );
    assert!(has_judge, "reopen must still schedule the waiting judge");

    // Driving the reopened actions judges the waiting result and lands the change.
    let mut resumed = Host {
        story: &story,
        settles: recorded::Settles::of(&carrying),
        carrying,
        said: Vec::new(),
        asked: Vec::new(),
        working: BTreeMap::new(),
        verdicts: BTreeMap::new(),
        reader: None,
        freed: Vec::new(),
        reviews_opened: Vec::new(),
        supervisor_opens: 0,
        told: Vec::new(),
        held: None,
        holds: JobCommit::Change,
        steps: None,
        held_checks: None,
        checks_ran: 0,
        imports_read: 0,
        failing: VecDeque::new(),
    };
    resumed.go(reopened);
    assert_eq!(resumed.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn a_judge_of_a_handed_task_whose_seat_closed_runs_on_the_free_lane() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let start = host.working("summary");

    // Pause, hand back the result, then close the seat while the result waits.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    let _ = host.handed(
        &start,
        story.writing(Story::notes(&SUMMARY), "Two colors.\n"),
        StatedTies::default(),
    );
    let next = host.carrying.mover().session_ended(
        TaskHolder::Seat(start.seat),
        SessionEnd::Ended {
            kept: None,
            why: None,
        },
    );
    host.go(next);

    // Unpause: the judge read is scheduled on `ReadLane::Free` because its seat closed.
    let next = host.carrying.mover().pause(false);
    let judge_lanes: Vec<crate::ReadLane> = (next.actions().iter())
        .filter_map(|action| match action {
            Action::Read(read) if read.kind() == ReadKind::JUDGE => Some(read.lane(&host.carrying)),
            _ => None,
        })
        .collect();
    assert_eq!(judge_lanes, [crate::ReadLane::Free]);

    // Running it accepts the result and lands the change cleanly.
    host.go(next);
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

/// Three nested `DirDrafts` deliverables (`out`, `out/mid`, `out/mid/leaf`) that can overlap on shared paths.
fn nested_drafts_story() -> Story {
    let files = [
        ("design/project.fair".to_owned(), "# fair 1.0\n".to_owned()),
        (
            "design/d0/d0.fair".to_owned(),
            "# fair\nvia deliver.draft { path = \"../out\" }\nenum a = x | y\n".to_owned(),
        ),
        (
            "design/d1/d1.fair".to_owned(),
            "# fair\nvia deliver.draft { path = \"../out/mid\" }\nenum b = x | y\n".to_owned(),
        ),
        (
            "design/d2/d2.fair".to_owned(),
            "# fair\nvia deliver.draft { path = \"../out/mid/leaf\" }\nenum c = x | y\n".to_owned(),
        ),
    ];
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: false,
        tied: false,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let shapes = notes.shapes.clone();
    let heard = notes.heard.clone();
    Story::with_target(
        &files,
        Vec::new(),
        Box::new(note::DirDrafts(notes)),
        shapes,
        heard,
    )
}

/// Starts a fresh host on `story` with `cap` parallel worker seats.
fn start_with_cap(story: &Story, cap: usize) -> Host<'_> {
    let mut host = Host {
        story,
        settles: recorded::Settles::of(&Carrying::default()),
        carrying: Carrying::default(),
        said: Vec::new(),
        asked: Vec::new(),
        working: BTreeMap::new(),
        verdicts: BTreeMap::new(),
        reader: None,
        freed: Vec::new(),
        reviews_opened: Vec::new(),
        supervisor_opens: 0,
        told: Vec::new(),
        held: None,
        holds: JobCommit::Change,
        steps: None,
        held_checks: None,
        checks_ran: 0,
        imports_read: 0,
        failing: VecDeque::new(),
    };
    let tip = Head::On(story.head());
    let fresh = (story.engine)
        .standing(&story.repo, Some(story.head()))
        .unwrap();
    let next = (host.carrying.mover()).started(tip, Some(fresh), Room::Background { cap }, false);
    host.go(next);
    host
}

#[test]
fn a_restart_preserves_accept_order_for_overlap_rows_and_record_owners() {
    let story = nested_drafts_story();
    let mut host = start_with_cap(&story, 3);
    assert_eq!(
        host.working.len(),
        3,
        "all three nested drafts work in parallel"
    );

    let shared_file: RepoPath = "out/mid/leaf/summary.txt".parse().unwrap();
    let owned_file: RepoPath = "out/mid/summary.txt".parse().unwrap();

    // Partition into the two outer tasks (both grant `owned_file` and `shared_file`) and the leaf task.
    let mut outer: Vec<TaskStart> = Vec::new();
    let mut leaf: Option<TaskStart> = None;
    for start in host.working.values().cloned() {
        let (grant, _) = task_grant(&host, start.task);
        if grant.iter().any(|entry| entry.covers(&owned_file)) {
            outer.push(start);
        } else {
            leaf = Some(start);
        }
    }
    outer.sort_by_key(|start| start.task);
    assert_eq!(outer.len(), 2, "two outer tasks grant owned_file");
    let [earlier_id, later_id] = [outer[0].clone(), outer[1].clone()];
    let leaf = leaf.expect("one leaf task");
    assert!(earlier_id.task < later_id.task);
    let earlier_stage = host.stage(earlier_id.task);

    // Accept `later_id` FIRST, then `earlier_id` SECOND (out of task id order!).
    let mut diff_first = story.writing(shared_file.clone(), "from first accepted\n");
    diff_first.extend(story.writing(owned_file.clone(), "owned by first accepted\n"));
    let v_first = host.hand(&later_id, diff_first, StatedTies::default());
    assert!(matches!(v_first, Verdict::Holds { .. }), "{v_first:?}");

    let mut diff_second = story.writing(shared_file.clone(), "from second accepted\n");
    diff_second.extend(story.writing(owned_file.clone(), "owned by second accepted\n"));
    let v_second = host.hand(&earlier_id, diff_second, StatedTies::default());
    assert!(matches!(v_second, Verdict::Holds { .. }), "{v_second:?}");

    // Save and restore before accepting `leaf`, holding the land so we can inspect `leaf`'s overlap row.
    let mut host = host.restarted();
    host.held = Some(Vec::new());
    let leaf_after = host
        .working
        .get(&leaf.task)
        .cloned()
        .expect("leaf still works after restart");
    let v_leaf = host.hand(
        &leaf_after,
        story.writing(shared_file.clone(), "from leaf\n"),
        StatedTies::default(),
    );
    assert!(matches!(v_leaf, Verdict::Holds { .. }), "{v_leaf:?}");

    // The overlap row on `leaf` must name `earlier_stage` (accepted second), not `later_id`.
    let earlier_name = earlier_stage.to_string();
    let leaf_rows: Vec<String> = (host
        .carrying
        .in_slot()
        .unwrap()
        .run(leaf.task)
        .unwrap()
        .rows
        .iter())
    .map(|row| fair_base::Plainly(row.text()).to_string())
    .collect();
    assert!(
        leaf_rows
            .iter()
            .any(|text| text.starts_with(&earlier_name) && text.contains(&shared_file.to_string())),
        "overlap row should name later-accepted {earlier_name}, got: {leaf_rows:?}"
    );

    // Finish the held land and confirm `owned_file`'s record owner is also `earlier_stage` (accepted second).
    let asks = host.held.take().unwrap();
    assert_eq!(asks.len(), 1);
    host.land(asks.into_iter().next().unwrap());
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let head_snap = story.repo.at(&story.head()).unwrap();
    let record = fair_propagate::CarryRecord::at(&head_snap, story.engine.layers()).unwrap();
    let owner = record
        .outputs()
        .get(&owned_file)
        .and_then(|carried| carried.by())
        .map(fair_layer::engine::Stage::key);
    assert_eq!(owner, Some(earlier_stage));
}

#[test]
fn a_carry_back_of_a_hand_edited_output_fills_cascade_intent_and_fires_reworks() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person hand-edits `notes/summary.txt`, triggering `Ask::Back`.
    let summary_path = Story::notes(&SUMMARY);
    host.follow(
        &[(summary_path.as_str(), Some("Three colors now.\n"))],
        "Hand edit summary",
    );
    let back_start = host.working("summary");
    let updated_design = PROJECT.replace(
        "enum color = red | green",
        "enum color = red | green | blue",
    );
    let verdict = host.hand(
        &back_start,
        story.writing(
            fair_base::fixed!(RepoPath, "design/project.fair"),
            &updated_design,
        ),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // The carry-back land filled `Cascade::intent` with `notes/summary.txt` and paused on its blast decision.
    let owed = host
        .carrying
        .state
        .edit
        .owed
        .as_ref()
        .expect("cascade owed after carry-back");
    let intent_paths: Vec<RepoPath> = owed.intent.iter().map(|i| i.path.clone()).collect();
    assert_eq!(intent_paths, std::slice::from_ref(&summary_path));

    let commit = host
        .asked
        .iter()
        .find_map(|decision| match decision {
            Decision::Blast { commits, .. } => commits.first().cloned(),
            _ => None,
        })
        .expect("blast decision asked");
    let next = host
        .carrying
        .mover()
        .decided(Decided::Continue { commit }, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);

    // The cascade task rewriting `notes/summary.txt` sees it in `facts.reworks`.
    let cascade_start = host.working("summary");
    let (_, reworks) = task_grant(&host, cascade_start.task);
    assert_eq!(reworks, std::slice::from_ref(&summary_path));

    let verdict = host.hand(
        &cascade_start,
        story.writing(summary_path, "Three colors.\n"),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn a_lost_tie_opens_exactly_one_row_not_both_lost_row_and_ties_gone() {
    let story = Story::new(&sourced(), Vec::new());
    let tied = story.tie_shade();

    // Move/replace the function a tie names so no new place is certain; both `followed_since`
    // (producing `moves.asked`) and the head design check (producing `ties.gone`) see the gone tie.
    let other = "pub fn other() -> u8 {\n    2\n}\n";
    story.edit(&[("src/lib.rs", Some(other))], "Drop shade");
    let mut host = Host::on(&story, Carrying::default(), &tied);
    host.read();

    let shade = story.node("shade");
    let opened = host.opened();
    assert_eq!(
        opened.len(),
        1,
        "expected exactly one row for the lost tie, got {opened:?}"
    );
    assert_eq!(opened[0].at().node(), Some(shade));
    let text = fair_base::Plainly(opened[0].text()).to_string();
    assert!(
        text.starts_with("The edit's commits moved the code"),
        "expected lost-row text, got: {text}"
    );
}

#[test]
fn carry_back_worker_writing_ties_or_settings_refuses_naming_table_not_kept_folder() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person adds a `none` row on `color`, starting a `Direction::Back` task on `summary`.
    let tip = story.head();
    let color = story.node("color");
    let ties = RepoPath::from(&DesignFile::Ties);
    let table = story
        .text(&tip, &ties)
        .unwrap_or_else(|| "# fair-ties 1\n".to_owned());
    let edited = format!("{table}{color}\t{}\t\tnone\tworker\n", story.holder(color));
    host.follow(&[(ties.as_str(), Some(&edited))], "Tie color");

    let start = host.working("summary");
    let verdict = host.hand(
        &start,
        story.writing(ties.clone(), "corrupted\n"),
        StatedTies::default(),
    );
    let Verdict::SentBack { refused } = verdict else {
        panic!("expected SentBack for ties write, got {verdict:?}");
    };
    let text: Vec<String> = refused
        .iter()
        .map(|words| fair_base::Plainly(words).to_string())
        .collect();
    assert!(
        text.iter()
            .any(|line| line.contains("design/meta/ties.tsv")),
        "refusal should name ties table: {text:?}"
    );
    assert!(
        text.iter().all(|line| !line.contains("kept folder")),
        "refusal must not claim kept folder: {text:?}"
    );

    let settings = RepoPath::from(&DesignFile::Settings);
    let verdict = host.hand(
        &start,
        story.writing(settings.clone(), "model = \"bad\"\n"),
        StatedTies::default(),
    );
    let Verdict::SentBack { refused } = verdict else {
        panic!("expected SentBack for settings write, got {verdict:?}");
    };
    let text: Vec<String> = refused
        .iter()
        .map(|words| fair_base::Plainly(words).to_string())
        .collect();
    assert!(
        text.iter().any(|line| line.contains(settings.as_str())),
        "refusal should name settings file: {text:?}"
    );
    assert!(
        text.iter().all(|line| !line.contains("kept folder")),
        "refusal must not claim kept folder: {text:?}"
    );
}

#[test]
fn a_page_whose_path_is_left_out_is_not_removed_at_land() {
    let page_project =
        format!("{PROJECT}deliver.page guide {{ path = \"../guide.md\", covers = {{ color }} }}\n");
    let files = [("design/project.fair".to_owned(), page_project.clone())];
    let story = Story::new(&files, Vec::new());
    let guide_key = story.node("guide");
    let guide_path: RepoPath = "guide.md".parse().unwrap();
    let outline_path: RepoPath = format!(".fair/pages/{guide_key}/page/outline.md")
        .parse()
        .unwrap();

    let mut host = Host::start(&story);
    let mut safety = 0;
    while !host.working.is_empty() {
        safety += 1;
        assert!(safety < 10);
        let starts: Vec<TaskStart> = host.working.values().cloned().collect();
        for start in starts {
            let stage = host.stage(start.task);
            let diff = if stage.layer.name().as_str() == "page" {
                story.writing(guide_path.clone(), "# Guide\n\nColors.\n")
            } else {
                story.writing(story.file_of(&stage), "Two colors.\n")
            };
            let verdict = host.hand(&start, diff, StatedTies::default());
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }
    }
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let head = story.head();
    assert!(story.text(&head, &guide_path).is_some());
    assert!(story.text(&head, &outline_path).is_some());

    // Change the page's path to `.txt` so the language leaves it out, and add a node so a carry lands.
    let left_out = format!(
        "{}enum shade = light | dark\n",
        page_project.replace("../guide.md", "../guide.txt")
    );
    host.follow(
        &[("design/project.fair", Some(&left_out))],
        "Bad page path and new shade",
    );
    host.work("Two colors and shades.\n");
    assert!(
        host.landed_kinds().contains(&JobCommit::Change),
        "{:?}",
        host.said
    );

    let after = story.head();
    assert_eq!(
        story.text(&after, &guide_path).as_deref(),
        Some("# Guide\n\nColors.\n"),
        "left-out page file must not be removed"
    );
    assert!(
        story.text(&after, &outline_path).is_some(),
        "left-out page kept part must not be removed"
    );
}

#[test]
fn an_outline_edited_by_hand_on_a_moved_tip_stands_after_the_land() {
    let page_project =
        format!("{PROJECT}deliver.page guide {{ path = \"../guide.md\", covers = {{ color }} }}\n");
    let files = [("design/project.fair".to_owned(), page_project.clone())];
    let story = Story::new(&files, Vec::new());
    let guide_key = story.node("guide");
    let guide_path: RepoPath = "guide.md".parse().unwrap();
    let outline_path: RepoPath = format!(".fair/pages/{guide_key}/page/outline.md")
        .parse()
        .unwrap();

    // First carry writes guide.md and its after-land outline.
    let mut host = Host::start(&story);
    while !host.working.is_empty() {
        let starts: Vec<TaskStart> = host.working.values().cloned().collect();
        for start in starts {
            let stage = host.stage(start.task);
            let diff = if stage.layer.name().as_str() == "page" {
                story.writing(guide_path.clone(), "# Guide\n\nInitial.\n")
            } else {
                story.writing(story.file_of(&stage), "Initial.\n")
            };
            let verdict = host.hand(&start, diff, StatedTies::default());
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }
    }
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A design edit starts a second carry; hold its land commit before it runs.
    let updated = format!("{page_project}enum shade = light | dark\n");
    host.held = Some(Vec::new());
    host.follow(&[("design/project.fair", Some(&updated))], "Add shade");
    while !host.working.is_empty() {
        let starts: Vec<TaskStart> = host.working.values().cloned().collect();
        for start in starts {
            let stage = host.stage(start.task);
            let diff = if stage.layer.name().as_str() == "page" {
                story.writing(guide_path.clone(), "# Guide\n\nUpdated.\n")
            } else {
                story.writing(story.file_of(&stage), "Updated.\n")
            };
            let verdict = host.hand(&start, diff, StatedTies::default());
            assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
        }
    }
    let held = host.held.take().unwrap();
    assert_eq!(held.len(), 1, "one change land held: {:?}", host.said);

    // Before the change lands, a person edits the after-land outline file on the tip.
    let person_outline = "# Outline\n\nPerson hand edit on moved tip.\n";
    host.edit(
        &[(outline_path.as_str(), Some(person_outline))],
        "Edit outline on moved tip",
    );

    for ask in held {
        host.land(ask);
    }
    assert!(
        host.landed_kinds().contains(&JobCommit::Change),
        "land succeeds on moved tip: {:?}",
        host.said
    );
    let after = story.head();
    assert_eq!(
        story.text(&after, &outline_path).as_deref(),
        Some(person_outline),
        "person's hand edit to outline on moved tip must stand after land"
    );
    assert_eq!(
        story.text(&after, &guide_path).as_deref(),
        Some("# Guide\n\nUpdated.\n")
    );
}

#[test]
fn a_waiting_tasks_reads_after_a_wake_equal_a_fresh_plan_over_the_wakes_revision() {
    let files = [
        ("design/project.fair".to_owned(), PROJECT.to_owned()),
        (
            "design/draft/draft.fair".to_owned(),
            "# fair\nvia deliver.draft { path = \"../draft\" }\nenum topic = a | b\n".to_owned(),
        ),
    ];
    let notes = note::StoryNotes {
        asks: None,
        sheet_room: None,
        back: true,
        tied: true,
        shapes: note::ShapeReads::default(),
        heard: note::Heard::default(),
        refusals: note::Refusals::default(),
        findings: note::Findings::Left,
    };
    let (shapes, heard) = (notes.shapes.clone(), notes.heard.clone());
    let story = Story::with_target(
        &files,
        Vec::new(),
        Box::new(note::WakeReadsNotes(notes)),
        shapes,
        heard,
    );
    let mut host = Host::start(&story);

    // At plan time, `notes/summary.txt` is absent so `draft`'s `order` needs `Token::Content(notes/summary.txt)`.
    // Thus `draft` waits on `summary` while `summary` is working.
    let draft_id = host
        .tasks()
        .into_iter()
        .find(|(_, stage)| stage.layer.name().as_str() == "draft")
        .map(|(id, _)| id)
        .expect("draft task");
    assert!(
        !host.working.contains_key(&draft_id),
        "draft starts waiting on summary"
    );

    // Hold step reads so the woken `list` task does not immediately finish and land the change.
    host.steps = Some(Vec::new());
    let summary = host.working("summary");
    // `summary` writes `notes/summary.txt` and states a `none` row for `color`, waking `list`
    // over the merged commit where `notes/summary.txt` now exists (so `draft`'s `order` returns empty reads).
    let verdict = host.hand(
        &summary,
        story.writing(Story::notes(&SUMMARY), "Two colors.\n"),
        stating("color"),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // Compare the live plan's reads for `draft_id` against a fresh plan restored over the wake's revision (`slot.accepted`).
    let read = crate::state::StateRead::new(&host.carrying.state);
    let slot = read.in_slot_all().expect("change still running");
    let wake_snap = story.repo.at(slot.accepted).unwrap();
    let wake_at = story.engine.read(wake_snap.at().unwrap(), Found::none());
    let before_snap = story.repo.at(&slot.change.before).unwrap();
    let changes = wake_snap
        .design()
        .unwrap()
        .changes(before_snap.design().unwrap());
    let record = fair_propagate::CarryRecord::at(&wake_snap, story.engine.layers()).unwrap();
    let bytes = serde_json::to_vec(slot.change.plan.saved()).unwrap();
    let fair_form::Json(saved) =
        fair_form::Json::<fair_schedule::SavedPlan>::read_bytes(&bytes).unwrap();
    let rows = fair_ties::TiesEdit::new();
    let edited = fair_propagate::Edited::default();
    let ask = fair_schedule::PlanAsk {
        layers: story.engine.layers(),
        at: &wake_at,
        changes: &changes,
        record: &record,
        settled: &[],
        force: &BTreeSet::new(),
        only: None,
        edited: &edited,
        blocked: &BTreeSet::new(),
        scope: None,
        carried_back: &BTreeSet::new(),
        rows: &rows,
        was: None,
        behind: None,
        quiet_behind: false,
        upstream: false,
        reworks: &[],
        waits: &BTreeSet::new(),
    };
    let fresh = saved
        .restore(&ask, slot.tasks)
        .expect("fresh plan over wake revision");
    assert!(
        slot.change.plan.reads_match(&fresh, draft_id, slot.tasks),
        "waiting task reads after wake must equal fresh plan reads over wake revision"
    );
}

#[test]
fn a_report_for_a_task_whose_run_is_gone_does_not_tell_closes() {
    let story = Story::new(
        &[("design/project.fair".to_owned(), PROJECT.to_owned())],
        Vec::new(),
    );
    let mut host = Host::start(&story);
    let first = host.working.values().next().cloned().unwrap();
    let report = fair_project::Report::Open {
        targets: Vec::new(),
        at: fair_project::FindingAt::Neither,
        kind: fair_base::ReportKind::DISAGREEMENT,
        text: fair_project::NonBlankWords::try_from(sent("something disagrees")).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    let (next, _) = host.carrying.mover().reported(first.task, report).unwrap();
    let read = next
        .into_parts()
        .0
        .into_iter()
        .find_map(|action| {
            if let Action::Read(read) = action
                && read.kind() == fair_base::ReadKind::REPORT
            {
                Some(read)
            } else {
                None
            }
        })
        .expect("reported emits a report read");
    let copy = host.carrying.clone();
    let (task, report_read) = read
        .run(&copy, &story.engine, &story.repo, &story.checks)
        .into_report()
        .expect("report read succeeded");
    // Drop the task's run while the seat still exists so `report_taken` finds no run.
    host.carrying.state.tasks = crate::task::Tasks::default();
    let mut after = Next::default();
    host.carrying
        .take_report(&mut after, task, Some(report_read));
    let outcome = after
        .into_parts()
        .0
        .into_iter()
        .find_map(|action| {
            if let Action::Seat(SeatMove::Tell {
                tell: Tell::Reported(crate::ReportedFinding { outcome, .. }),
                ..
            }) = action
            {
                Some(outcome)
            } else {
                None
            }
        })
        .expect("take_report tells the seat");
    assert_ne!(outcome, crate::ReportOutcome::Closes);
    assert_eq!(outcome, crate::ReportOutcome::Gone);
}

#[test]
fn finishing_a_worker_with_a_departure_on_an_uncarried_edit_carries_it_on_the_decision() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // A person hand-edits `notes/summary.txt`, starting a carry back.
    let summary_path = Story::notes(&SUMMARY);
    host.follow(
        &[(summary_path.as_str(), Some("Three colors.\n"))],
        "Hand edit summary",
    );
    let back_start = host.working("summary");

    // The worker reports unsatisfiable on the edit, then hands back with a departure.
    let report = fair_project::Report::Open {
        targets: Vec::new(),
        at: fair_project::FindingAt::Neither,
        kind: fair_base::ReportKind::UNSATISFIABLE,
        text: fair_project::NonBlankWords::try_from(sent(
            "cannot satisfy blue without breaking the rule",
        ))
        .unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    let (next, _) = host
        .carrying
        .mover()
        .reported(back_start.task, report)
        .unwrap();
    host.go(next);

    let fair_form::Json(departure) = fair_form::Json::<fair_project::Departures>::read_bytes(
        br#"{"list":[{"node":"color","what":"kept blue out of the enum","mark":"direction"}]}"#,
    )
    .unwrap();
    let handed = Handed {
        on: CheckOn::over(&story.repo, &back_start.input, &story.head()).unwrap(),
        diff: Diff::new(),
        originals: Diff::new(),
        kept: None,
        submitted: Submitted {
            summary: sent("partial carry back"),
            ties: StatedTies::default(),
            departures: departure.clone(),
        },
    };
    let next = host
        .carrying
        .mover()
        .handed(back_start.task, handed)
        .unwrap()
        .0;
    host.go(next);

    // The uncarried decision remains open (not landed yet) and carries the worker's departure.
    let decisions = host.carrying.slot().decisions();
    let uncarried = decisions
        .iter()
        .find(|d| matches!(d, Decision::Uncarried { .. }))
        .expect("uncarried decision stays open");
    assert!(
        matches!(uncarried, Decision::Uncarried { departures, .. } if *departures == departure),
        "{uncarried:?}"
    );
    let shown = fair_base::Plainly(uncarried).to_string();
    assert!(
        shown.contains("kept blue out of the enum"),
        "decision words lack departure: {shown}"
    );
    assert!(
        shown.contains("cannot satisfy blue without breaking the rule"),
        "decision words lack row text: {shown}"
    );
}

#[test]
fn an_override_with_no_commit_while_no_edit_is_under_way_is_refused() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    let given = Given {
        intent: sent("override nothing"),
        origins: BTreeMap::new(),
        kinds: BTreeMap::new(),
        parts: Vec::new(),
        polish: fair_base::SentWords::default(),
    };
    let read = host.carrying.overriding(&story.repo, None, given).unwrap();
    let err = host.carrying.mover().owe(Owe::Override(read)).unwrap_err();
    assert_eq!(err.found.0, StateFoundKind::EditClean);
}

#[test]
fn a_carry_back_that_changes_no_design_file_updates_the_outputs_blob_in_the_record() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    let summary_path = Story::notes(&SUMMARY);
    host.follow(
        &[(summary_path.as_str(), Some("Two colors, reworded.\n"))],
        "Reword summary",
    );
    let edited_blob = story
        .repo
        .at(&story.head())
        .unwrap()
        .blob(&summary_path)
        .unwrap()
        .unwrap();

    // The carry-back worker changes no design file.
    let back_start = host.working("summary");
    let verdict = host.hand(&back_start, Diff::new(), StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // The carry record at HEAD holds the hand-edited output's new blob, not the old one.
    let head = story.head();
    let record =
        fair_propagate::CarryRecord::at(&story.repo.at(&head).unwrap(), story.engine.layers())
            .unwrap();
    assert_eq!(
        record
            .outputs()
            .get(&summary_path)
            .map(fair_propagate::CarriedOutput::blob),
        Some(&edited_blob)
    );
    let rows_text = story.text(&head, &fair_propagate::Rows::path()).unwrap();
    assert!(
        rows_text.contains("back-no-design-edit"),
        "expected supervisor notice row on zero-design-diff carry-back: {rows_text}"
    );
}

#[test]
fn a_task_check_that_gives_unheard_no_verdict_sticks_the_task_instead_of_looping() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    // No scripted check run causes the runner thread to panic and Hear::drop to deliver NoVerdict::Unheard.
    let story = Story::new(&[("design/project.fair".to_owned(), project)], Vec::new());
    let mut host = Host::start(&story);
    let start = host.working("summary");

    let diff = story.writing(Story::notes(&SUMMARY), "Red and green.\n");
    let next = host.handed(&start, diff, StatedTies::default());
    host.go(next);

    assert!(
        host.carrying.slot().decisions().iter().any(|decision| {
            matches!(
                decision,
                Decision::Stuck {
                    task,
                    on: crate::StuckOn(StuckOnKind::Judged(_)),
                    ..
                } if *task == start.task
            )
        }),
        "{:?}",
        host.carrying.slot().decisions()
    );
}

#[test]
fn a_declared_check_the_worker_never_ran_is_owed_at_submit_and_sends_back_when_failing() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    let story = Story::new(
        &[("design/project.fair".to_owned(), project)],
        vec![
            ended(1, "notes/summary.txt:1: empty summary"),
            ended(0, "fine"),
            ended(0, "fine"),
        ],
    );
    let mut host = Host::start(&story);
    let start = host.working("summary");
    // Hand back without ever running `notes_check` while working; the judge must owe the check
    // rather than treating an unrun check as passed, and send the result back when it fails.
    let empty = story.writing(Story::notes(&SUMMARY), "");
    let Verdict::SentBack { refused } = host.hand(&start, empty, StatedTies::default()) else {
        panic!(
            "an unrun failing check must send the worker back: {:?}",
            host.said
        );
    };
    let lines = refusals(&refused);
    assert!(
        lines.iter().any(|line| line.contains("notes/summary.txt")),
        "expected refusal naming notes/summary.txt: {lines:?}"
    );
    // Fixing the file and handing back runs the check again and lets the result hold.
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, written, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

#[test]
fn an_import_task_skips_submit_checks_even_when_failing() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    let story = Story::new(
        &[
            ("design/project.fair".to_owned(), project),
            (
                Story::notes(&SUMMARY).as_str().to_owned(),
                "Existing summary.\n".to_owned(),
            ),
        ],
        vec![ended(
            1,
            "notes/summary.txt:1: failing check on untouched import",
        )],
    );
    let host = Host::start(&story);
    assert!(
        !host
            .said
            .iter()
            .any(|said| matches!(said, Said::Stuck { .. })),
        "import must not get stuck on submit checks: {:?}",
        host.said
    );
    assert!(
        host.said
            .iter()
            .any(|said| matches!(said, Said::Landed { .. })),
        "import change must land: {:?}",
        host.said
    );
}

#[test]
fn an_adoption_records_fileless_upstream_units_and_real_input_hashes_so_a_one_constant_edit_stays_bounded()
 {
    let design = "\
# fair 1.0
via deliver.sheet { path = \"../sheets\" }
const c0: int = 1
const c1: int = 2
const c2: int = 3
const c3: int = 4
const c4: int = 5
const c5: int = 6
";
    let mut files = vec![("design/project.fair".to_owned(), design.to_owned())];
    for i in 0..6 {
        files.push((format!("sheets/c{i}.txt"), format!("c{i} = {}\n", i + 1)));
    }
    let notes = note::StoryNotes {
        sheet_room: Some(2),
        ..note::StoryNotes::default()
    };
    let shapes = notes.shapes.clone();
    let heard = notes.heard.clone();
    let story = Story::with_target(
        &files,
        Vec::new(),
        Box::new(note::PlacedSheets(notes)),
        shapes,
        heard,
    );

    // Adoption records both the existing sheet outputs and every fileless upstream `place` unit
    // with its real input hash (never the empty FNV-1a digest `cbf29ce484222325`).
    let mut host = Host::start(&story);
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    let tip = story.head();
    let look = story
        .engine
        .look(&story.repo.at(&tip).unwrap(), Found::none())
        .unwrap();
    assert_eq!((look.stale(), look.adopted()), (Vec::new(), Vec::new()));

    let carry_text = story
        .text(&tip, &fair_propagate::CarryRecord::path())
        .expect(".fair/carry written by adoption");
    let empty_fnv = fair_base::Digest::of(&[]).to_string();
    let part_lines: Vec<(&str, &str, &str)> = carry_text
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            (cells.first() == Some(&"part")).then(|| (cells[1], cells[2], cells[3]))
        })
        .collect();
    let place_parts: Vec<_> = part_lines
        .iter()
        .filter(|(stage, _, _)| stage.ends_with("/place"))
        .collect();
    let sheet_parts: Vec<_> = part_lines
        .iter()
        .filter(|(stage, _, _)| stage.ends_with("/sheet"))
        .collect();
    assert_eq!(
        place_parts.len(),
        6,
        "all 6 fileless place units must be recorded: {carry_text}"
    );
    assert_eq!(
        sheet_parts.len(),
        6,
        "all 6 sheet units must be recorded: {carry_text}"
    );
    for (stage, unit, digest) in &part_lines {
        assert_ne!(
            *digest, empty_fnv,
            "adopted unit {stage} {unit} must hold real input hash, not empty FNV-1a"
        );
    }

    // Editing one constant (`c0`) plans ONLY the tasks `c0` reaches (1 place tile + 1 sheet tile),
    // NOT all 3 place tiles / all 6 units.
    host.said.clear();
    let edited = design.replace("const c0: int = 1", "const c0: int = 99");
    host.follow(
        &[("design/project.fair", Some(&edited))],
        "Edit one constant",
    );
    let tasks = host.tasks();
    let place_tasks: Vec<_> = tasks
        .iter()
        .filter(|(_, stage)| stage.layer.name().as_str() == "place")
        .collect();
    let sheet_tasks: Vec<_> = tasks
        .iter()
        .filter(|(_, stage)| stage.layer.name().as_str() == "sheet")
        .collect();
    assert_eq!(
        place_tasks.len(),
        1,
        "one-constant edit must wake only the 1 place tile holding c0, not all 3: {tasks:?}"
    );
    assert_eq!(
        sheet_tasks.len(),
        1,
        "one-constant edit must wake only the 1 sheet tile holding c0: {tasks:?}"
    );
}

#[test]
fn a_refused_or_stale_decide_returns_refusal_and_records_no_choice() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);

    // Deciding a stale/wrong change returns a refusal and leaves decisions and state untouched.
    let before_decisions = host.carrying.slot().decisions();
    let before_parts: BTreeMap<_, _> = host
        .carrying
        .parts()
        .into_iter()
        .map(|part| (part.key(), part.version()))
        .collect();
    let stale_change: crate::ChangeId = "c99".parse().unwrap();
    let refused = host
        .carrying
        .mover()
        .decided(
            Decided::GoOn {
                change: stale_change,
                task: "t0".parse().unwrap(),
            },
            fair_base::Speaker::Person,
        )
        .unwrap_err();
    assert_eq!(refused.found.0, StateFoundKind::OtherChange(stale_change));
    assert_eq!(host.carrying.slot().decisions(), before_decisions);
    let after_parts: BTreeMap<_, _> = host
        .carrying
        .parts()
        .into_iter()
        .map(|part| (part.key(), part.version()))
        .collect();
    assert_eq!(after_parts, before_parts);
}

#[test]
fn a_restore_dropping_an_unresolved_tile_preserves_remaining_task_tiles() {
    let story = Story::one(Vec::new());
    let host = Host::start(&story);
    let before_views = host
        .carrying
        .slot()
        .change()
        .expect("running change")
        .tasks();
    assert!(before_views.len() >= 2, "{before_views:?}");

    let saved: BTreeMap<_, _> = (host.carrying.parts().into_iter())
        .map(|part| (part.key(), part.value()))
        .collect();
    let raw = serde_json::to_string(&saved).unwrap();
    let prefix = r#""tiles":{"Tiles":["#;
    assert!(raw.contains(prefix), "{raw}");
    let bogus = r#"{"key":"3k9m2x7q-missing-deadbeef","stage":"3k9m2x7q/missing","tile":{"parts":[],"bound":{"top":"3k9m2x7q/missing"}},"units":[],"inherits":null},"#;
    let patched = raw.replacen(prefix, &format!("{prefix}{bogus}"), 1);

    let fair_form::Json(parts) =
        fair_form::Json::<SavedParts>::read_bytes(patched.as_bytes()).unwrap();
    let mut read = SavedCarrying::default();
    read.apply(parts, &[]);
    let restored = read.restore(&story.engine, &story.repo).unwrap();
    let after_views = restored.slot().change().expect("restored change").tasks();
    assert_eq!(
        after_views
            .iter()
            .map(|v| (v.id, v.stage.clone(), v.tile.clone()))
            .collect::<Vec<_>>(),
        before_views
            .iter()
            .map(|v| (v.id, v.stage.clone(), v.tile.clone()))
            .collect::<Vec<_>>(),
    );
}

/// A pass whose worker ties a part of a node that had no tie lands rows alone. The node around the part stays current with its code, so nothing is owed for it.
#[test]
fn a_part_that_gets_its_first_tie_leaves_the_node_around_it_current() {
    let design = "# fair 1.0\nvia deliver.note { path = \"../notes\" }\nfn color(n: int) → int = n + 1\n  rule grows must then result > n\n";
    let files = [
        ("design/project.fair".to_owned(), design.to_owned()),
        (format!("notes/{LIST}"), "color\n".to_owned()),
        (format!("notes/{SUMMARY}"), "One color.\n".to_owned()),
    ];
    let notes = note::StoryNotes {
        asks: Some(2),
        ..note::StoryNotes::default()
    };
    let story = Story::with(&files, Vec::new(), notes);
    let both = [story.node("color"), story.node("color.grows")];
    let table = format!(
        "# fair-ties 1\n{}\t{}:{LIST}\t\tcarries\tworker\n",
        both[0],
        story.holder(both[0])
    );
    let ties = RepoPath::from(&DesignFile::Ties);
    story.edit(&[(ties.as_str(), Some(&table))], "Tie color");
    answered::look(&story, &["color"]);
    let lags = |node| -> Vec<bool> {
        let tip = story.repo.at(&story.head()).unwrap();
        let at = tip.at().unwrap();
        let rows = at.ties_at().unwrap().of_node(node);
        rows.map(|row| row.stamp().is_none() || row.lags())
            .collect()
    };

    let mut host = Host::start(&story);
    assert_eq!(lags(both[0]), [false]);
    let start = host.working.values().next().cloned().unwrap();
    let part = StatedTies {
        add: vec![StatedTie {
            node: "color.grows".parse().unwrap(),
            place: Some("list.txt".parse().unwrap()),
            item: None,
            role: TieRole::code(CodeRole::CARRIES),
            reason: None,
        }],
        remove: Vec::new(),
    };
    let verdict = host.hand(&start, Diff::new(), part);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(both.map(lags), [[false], [false]]);
    let tip = story.repo.at(&story.head()).unwrap();
    let compared = tip.at().unwrap().compared().unwrap();
    assert_eq!(compared.due(both[0]), None);
    assert!(host.change().is_none(), "nothing is owed: {:?}", host.said);
}

/// A pass holds no carry behind its batches over other deliverables: a tip that owes the carry of an output no carry wrote carries it before the pass's batch over the imported note, and the pass reads the tip again and goes on once the carry lands.
#[test]
fn a_pass_yields_to_the_carry_a_tip_owes_and_goes_on_after_it() {
    // The note's outputs stand, so the import adopts them and the pass leaves a batch over them; the page has none, so it owes its carry.
    let mut files = notes(1, Some(("color\n", "Some colors.\n")));
    files[0]
        .1
        .push_str("deliver.page guide { path = \"../guide.md\", covers = { color } }\n");
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    let whys = |host: &Host<'_>| -> Vec<Vec<crate::TaskWhy>> {
        (host.said.iter())
            .filter_map(|said| match said {
                Said::Began { tasks, .. } => {
                    let mut whys: Vec<crate::TaskWhy> = (tasks.iter())
                        .flat_map(|task| task.why.iter().copied())
                        .collect();
                    whys.dedup();
                    Some(whys)
                }
                _ => None,
            })
            .collect()
    };
    // The import, then what the pass decided with no worker, then the carry of the page ahead of the pass's batch.
    let began = whys(&host);
    assert_eq!(
        began,
        [
            vec![crate::TaskWhy::Import],
            Vec::new(),
            vec![crate::TaskWhy::NotCarried]
        ],
        "{began:?}"
    );
    let guide: RepoPath = "guide.md".parse().unwrap();
    for start in host.working.values().cloned().collect::<Vec<TaskStart>>() {
        let diff = story.writing(guide.clone(), "# Guide\n\nColors.\n");
        let verdict = host.hand(&start, diff, StatedTies::default());
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
    // The carry landed, so the pass read the tip again and runs its batch.
    let began = whys(&host);
    assert_eq!(began.len(), 4, "{began:?}");
    assert_eq!(began[3], [crate::TaskWhy::Pass]);
    host.work("batch\n");
    assert!(
        host.said
            .iter()
            .any(|said| matches!(said, Said::PassEnded(0))),
        "{:?}",
        host.said
    );
    let tip = story.head();
    let look = story
        .engine
        .look(&story.repo.at(&tip).unwrap(), Found::none())
        .unwrap();
    assert_eq!((look.stale(), look.adopted()), (Vec::new(), Vec::new()));
}

#[test]
fn a_pass_chunks_more_than_four_batches_across_changes() {
    let files = notes(6, Some(("color\n", "Colors.\n")));
    let story = Story::with(&files, Vec::new(), note::StoryNotes::default());
    let mut host = Host::start(&story);
    // Import adopts the 6 notes without workers, then the pass runs 6 batches in chunks of 4 + 2.
    assert_eq!(
        host.carrying
            .slot()
            .change()
            .expect("first pass chunk")
            .tasks()
            .len(),
        4
    );
    host.work("batch\n");
    assert_eq!(
        host.carrying
            .slot()
            .change()
            .expect("second pass chunk")
            .tasks()
            .len(),
        2
    );
    host.work("batch\n");
    assert!(host.change().is_none(), "pass settles after both chunks");
}

#[test]
fn an_unlaunched_reader_drops_reading_without_pausing_or_looping() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert!(host.carrying.slot().settled().is_some());

    let updated = format!("{PROJECT}enum shade = light | dark\n");
    host.edit(&[("design/project.fair", Some(&updated))], "Add shade");
    assert!(host.reader.is_some(), "reader should have been launched");
    host.reader = None;

    let next = host.carrying.mover().session_ended(
        TaskHolder::Reader,
        SessionEnd::Unlaunched {
            why: fair_base::SaidFailure::of(&fair_base::Unparsed::new("launch", "refused")),
        },
    );
    host.go(next);
    assert!(
        !host.carrying.slot().paused(),
        "unlaunched reader must leave the job unpaused"
    );
    assert!(
        host.reader.is_none(),
        "dropped reading must not immediately relaunch the failed reader"
    );
    assert!(
        host.said.iter().any(|said| matches!(
            said,
            Said::Failed { read, .. } if *read == fair_base::ReadKind::READER
        )),
        "dropped reading should report its reason: {:?}",
        host.said
    );
    assert!(
        host.said
            .iter()
            .any(|said| matches!(said, Said::ReadingDropped)),
        "dropped reading should say ReadingDropped: {:?}",
        host.said
    );
    let dropped_words = fair_base::Plainly(&Said::ReadingDropped).to_string();
    assert!(
        dropped_words.contains("Resume the job to read the commits again"),
        "{dropped_words}"
    );

    // Resuming at the same HEAD clears the spent look so the reading retries.
    let next = host.carrying.mover().pause(false);
    host.go(next);
    assert!(
        host.reader.is_some(),
        "resume should clear the spent look and retry reading at the same HEAD"
    );
}

#[test]
fn a_zero_edit_relaunch_refreshes_onto_accepted_tip_instead_of_stale_input() {
    let files = notes(2, None);
    let story = Story::with(&files, Vec::new(), note::StoryNotes::default());
    let mut host = Host::start(&story);

    let summaries: Vec<TaskStart> = host.working.values().cloned().collect();
    assert_eq!(summaries.len(), 2, "expected two summary tasks");
    let first = summaries[0].clone();
    let second = summaries[1].clone();

    // First summary task accepts and lands a new file, advancing `slot.accepted`.
    let first_path = host
        .carrying
        .task_grant(&story.engine, &story.repo, first.task)
        .unwrap()[0]
        .as_file()
        .unwrap()
        .clone();
    let verdict = host.hand(
        &first,
        story.writing(first_path.clone(), "Landed from first task.\n"),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // Second summary task stalls with ZERO edits (`kept: None`) and is relaunched.
    let next = host.carrying.mover().session_ended(
        TaskHolder::Seat(second.seat),
        SessionEnd::Relaunched {
            kept: None,
            model: None,
            by: None,
            why: None,
            ran: true,
        },
    );
    host.go(next);

    let relaunched = host
        .working
        .values()
        .find(|s| s.task == second.task)
        .expect("second task must relaunch on a new seat");
    assert!(!relaunched.kept, "zero-edit relaunch must not mark kept");
    assert_ne!(
        relaunched.input, second.input,
        "zero-edit relaunch must advance past stale input onto accepted tip"
    );
    let tree = story.repo.at(&relaunched.input).unwrap();
    assert!(
        tree.file(&first_path).unwrap().is_some(),
        "relaunched seat must see files accepted since the task first started"
    );
}

#[test]
fn a_root_declared_check_targeting_deliverable_path_is_owed_at_submit_and_refuses_failing_code() {
    let files = [
        (
            "design/project.fair".to_owned(),
            "# fair 1.0\ndeliver.check notes_gate { program = \"check-notes\", args = [\"--lint\", \"notes\"] }\n"
                .to_owned(),
        ),
        (
            "design/n/n.fair".to_owned(),
            "# fair\nvia deliver.note { path = \"../notes\" }\nenum color = red | green\n"
                .to_owned(),
        ),
    ];
    let story = Story::new(
        &files,
        vec![
            ended(1, "notes/summary.txt:1: lint failure in notes"),
            ended(0, "ok"),
            ended(0, "ok"),
        ],
    );
    let mut host = Host::start(&story);
    let start = host.working("summary");
    let bad = story.writing(Story::notes(&SUMMARY), "broken\n");
    let Verdict::SentBack { refused } = host.hand(&start, bad, StatedTies::default()) else {
        panic!("root-declared check targeting `notes` must refuse failing summary at submit");
    };
    let lines = refusals(&refused);
    assert!(
        lines.iter().any(|line| line.contains("notes/summary.txt")),
        "expected refusal naming notes/summary.txt: {lines:?}"
    );
    let good = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let verdict = host.hand(&start, good, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
}

#[test]
fn fresh_restore_skips_preexisting_behind_deliverables() {
    let files = notes(2, None);
    let story = Story::with_target(
        &files,
        Vec::new(),
        Box::new(note::OwnReadNotes(note::StoryNotes {
            back: true,
            ..note::StoryNotes::default()
        })),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // Pause, cancel the initial full carry, and carry ONLY notes0 so notes1 stays NotCarried.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    let next = host
        .carrying
        .mover()
        .cancel()
        .expect("cancel initial carry");
    host.go(next);
    let (_, next) = host.carrying.mover().run(Rerun {
        paths: vec!["notes0".parse().unwrap()],
        ..Rerun::default()
    });
    host.go(next);
    let next = host.carrying.mover().pause(false);
    host.go(next);
    let s0 = host.working("summary");
    let v0 = host.hand(
        &s0,
        story.writing("notes0/summary.txt".parse().unwrap(), "Two shades.\n"),
        StatedTies::default(),
    );
    assert!(matches!(v0, Verdict::Holds { .. }), "{v0:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);

    // Pause and cancel any auto-queued carry for notes1 so notes1 stays pre-existing NotCarried.
    let next = host.carrying.mover().pause(true);
    host.go(next);
    if host.change().is_some() {
        let next = host.carrying.mover().cancel().expect("cancel notes1 carry");
        host.go(next);
    }

    // Remove notes0/list.txt alongside a part0 design edit, which triggers Ask::Fresh; untouched pre-existing NotCarried notes1 must NOT wake.
    let list0: RepoPath = "notes0/list.txt".parse().unwrap();
    host.edit(
        &[
            (list0.as_str(), None),
            (
                "design/part0/note.fair",
                Some("# fair\nvia deliver.note { path = \"../notes0\" }\nenum shade0 = light | dark | mid\n"),
            ),
        ],
        "Remove notes0 list and edit part0",
    );
    let next = host.carrying.mover().pause(false);
    host.go(next);
    host.read();
    let working_files: Vec<String> = host
        .working
        .values()
        .map(|start| story.file_of(&host.stage(start.task)).to_string())
        .collect();
    assert!(
        working_files.iter().any(|p| p.starts_with("notes0/")),
        "expected notes0 to wake on Ask::Fresh with part0 edit: {working_files:?}"
    );
    assert!(
        working_files.iter().all(|p| !p.starts_with("notes1/")),
        "fresh restore of notes0 must not wake untouched pre-existing NotCarried notes1: {working_files:?}"
    );
}

#[test]
fn resume_clears_only_a_dropped_readings_spent_look() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert!(host.carrying.slot().settled().is_some());

    let updated = format!("{PROJECT}enum shade = light | dark\n");
    let head = story.edit(&[("design/project.fair", Some(&updated))], "Add shade");

    let next = host.carrying.mover().seen(Head::On(head));
    let (actions, _) = next.into_parts();
    let look = actions
        .into_iter()
        .find_map(|action| match action {
            Action::Read(read) if read.kind() == ReadKind::LOOK => Some(read),
            _ => None,
        })
        .expect("seen at a new head should ask a Look read");
    let readout = look
        .run(&host.carrying, &story.engine, &story.repo, &story.checks)
        .failed(crate::CarryError(crate::error::Carried::NoIndex(
            fair_base::fixed!(fair_lang::KindName, "code"),
        )));
    let next = host.carrying.mover().took(readout);
    assert!(
        !next
            .actions()
            .iter()
            .any(|action| matches!(action, Action::Read(read) if read.kind() == ReadKind::LOOK)),
        "a failed Look read should stay spent at the same HEAD"
    );

    let next = host.carrying.mover().pause(false);
    assert!(
        !next
            .actions()
            .iter()
            .any(|action| matches!(action, Action::Read(read) if read.kind() == ReadKind::LOOK)),
        "pause(false) must not clear a spent Look that did not come from a dropped reading"
    );
}

#[test]
fn relaunch_reading_leaves_free_slot_unmoved_and_ended_reader_keeps_returned_reading() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    assert!(host.carrying.slot().settled().is_some());

    // On a free slot, relaunch_reading must not edit the slot or advance its version.
    let before = host.carrying.state.at(crate::StateKey::Slot);
    let _ = host.carrying.mover().session_ended(
        TaskHolder::Reader,
        SessionEnd::Relaunched {
            kept: None,
            model: None,
            by: None,
            why: None,
            ran: true,
        },
    );
    assert_eq!(host.carrying.state.at(crate::StateKey::Slot), before);

    // Start a reading, have the reader return it, then end the reader session before ReadAsk::Reading runs.
    let updated = format!("{PROJECT}enum shade = light | dark\n");
    host.edit(&[("design/project.fair", Some(&updated))], "Add shade");
    assert!(host.reader.is_some());
    let given = Given {
        kinds: BTreeMap::from([(
            fair_base::fixed!(RepoPath, "design/project.fair"),
            EditKind::TechnicalChange,
        )]),
        origins: BTreeMap::new(),
        intent: sent("Add shade"),
        polish: fair_base::SentWords::default(),
        parts: Vec::new(),
    };
    let _ = host.carrying.mover().reading(given).unwrap();
    host.reader = None;
    host.said.clear();

    let next = host.carrying.mover().session_ended(
        TaskHolder::Reader,
        SessionEnd::Ended {
            kept: None,
            why: None,
        },
    );
    assert!(
        host.carrying.slot().reading(),
        "ending reader session after returning its reading must not drop the reading"
    );
    host.go(next);
    assert!(
        !host
            .said
            .iter()
            .any(|said| matches!(said, Said::ReadingDropped | Said::Failed { .. })),
        "returned reading should be taken rather than dropped: {:?}",
        host.said
    );
    assert!(
        host.carrying.slot().change().is_some(),
        "returned reading should advance to planning a change"
    );
}

#[test]
fn saved_task_state_without_new_bound_counts_still_loads() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let host = Host::start(&story);
    let start = host.working("summary");

    // Serialize a live TaskRun, replace the new bound counters with legacy `repeats` only,
    // and verify it still deserializes cleanly with defaults.
    let run = host.carrying.state.tasks.get(start.task).unwrap();
    let json = serde_json::to_string(run).unwrap();
    assert!(json.contains("\"send_backs\":0"));
    assert!(json.contains("\"reblocks\":0"));
    assert!(json.contains("\"escalated_tier\":null"));
    assert!(json.contains("\"escalations\":0"));
    assert!(json.contains("\"check_retries\":{}"));
    let stripped = json
        .replace("\"draft\":{\"add\":[],\"remove\":[]},", "")
        .replace("\"send_backs\":0,", "\"repeats\":null,")
        .replace("\"reblocks\":0,", "")
        .replace("\"escalated_tier\":null,", "")
        .replace("\"escalations\":0,", "")
        .replace(",\"check_retries\":{}", "");
    let fair_form::Json(restored) =
        fair_form::Json::<crate::task::TaskRun>::read_bytes(stripped.as_bytes()).unwrap();
    assert_eq!(restored, *run);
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
            let folder = own.ships().clone();
            let tree = over.kept_of(&fair_base::fixed!(LayerName, "skeleton"));
            let nodes: Vec<NodeKey> = over
                .nodes()
                .filter_map(|p| {
                    let n = p.as_node()?;
                    (!over.design().deliverables().declares(&n.key)).then_some(n.key)
                })
                .collect();
            let mut placed: BTreeMap<InDeliverable, Vec<NodeKey>> = BTreeMap::new();
            for row in over.rows()? {
                let tie = row.tie();
                if tie.role() == TieRole::code(CodeRole::PLACES)
                    && let (Some(node), Some(file)) = (tie.node(), tie.file())
                {
                    placed.entry(file.path.clone()).or_default().push(node);
                }
            }
            Ok(Self {
                folder,
                tree,
                nodes,
                placed,
            })
        }
    }

    struct MapLayer(LayerFacts);
    impl Layer for MapLayer {
        type Shape = RelocShape;
        type Form = CodeFolder;
        type Rule = Covering;
        fn facts(&self) -> &LayerFacts {
            &self.0
        }
        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<RelocShape, LayerError> {
            RelocShape::of(over, own)
        }
        fn units(&self, _: &Over<'_>, shape: &RelocShape, units: &mut Units) {
            for &node in &shape.nodes {
                let is_placed = shape.placed.values().any(|ns| ns.contains(&node));
                let how = if is_placed {
                    PartRead::Presence
                } else {
                    PartRead::Content
                };
                units
                    .unit(UnitKey::of_part(&PartKey::Section(node)))
                    .read(PartKey::Section(node), how);
            }
        }
        fn steps(&self, d: Direction) -> Steps<'_, RelocShape> {
            if d.is_carry() {
                Steps::judgement()
            } else {
                Steps::none()
            }
        }
        fn brief(&self, task: &TaskOver<'_, RelocShape>) -> Result<BriefText, LayerError> {
            let mut b = task.new_brief();
            b.push(fair_base::CitedText::from("Place nodes."));
            Ok(b)
        }
        fn at_land(
            &self,
            land: &LandOver<'_, RelocShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            for &node in &land.shape().nodes {
                out.count_carried(UnitKey::of_part(&PartKey::Section(node)));
            }
            Ok(())
        }
        fn tasks(&self) -> Option<&dyn RunsTasks<RelocShape>> {
            Some(self)
        }
    }
    impl RunsTasks<RelocShape> for MapLayer {}

    struct SkelLayer(LayerFacts);
    impl Layer for SkelLayer {
        type Shape = RelocShape;
        type Form = CodeFolder;
        type Rule = Covering;
        fn facts(&self) -> &LayerFacts {
            &self.0
        }
        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<RelocShape, LayerError> {
            RelocShape::of(over, own)
        }
        fn units(&self, _: &Over<'_>, shape: &RelocShape, units: &mut Units) {
            for (file, nodes) in &shape.placed {
                let unit = units.unit(UnitKey::of_file(file));
                unit.write(RepoEntry::File(file.under(&shape.tree)));
                for &node in nodes {
                    unit.read(PartKey::Section(node), PartRead::Presence);
                    unit.wait_on(
                        fair_base::fixed!(LayerName, "module_map"),
                        UnitKey::of_part(&PartKey::Section(node)),
                    );
                }
            }
        }
        fn steps(&self, d: Direction) -> Steps<'_, RelocShape> {
            if d.is_carry() {
                Steps::judgement()
            } else {
                Steps::none()
            }
        }
        fn brief(&self, task: &TaskOver<'_, RelocShape>) -> Result<BriefText, LayerError> {
            let mut b = task.new_brief();
            b.push(fair_base::CitedText::from("Write skeleton copies."));
            Ok(b)
        }
        fn at_land(
            &self,
            land: &LandOver<'_, RelocShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            for key in land.facts().tasked {
                out.count_carried(key.clone());
            }
            Ok(())
        }
        fn tasks(&self) -> Option<&dyn RunsTasks<RelocShape>> {
            Some(self)
        }
    }
    impl RunsTasks<RelocShape> for SkelLayer {}

    struct BodyLayer(LayerFacts);
    impl Layer for BodyLayer {
        type Shape = RelocShape;
        type Form = CodeFolder;
        type Rule = Covering;
        fn facts(&self) -> &LayerFacts {
            &self.0
        }
        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<RelocShape, LayerError> {
            RelocShape::of(over, own)
        }
        fn units(&self, _: &Over<'_>, shape: &RelocShape, units: &mut Units) {
            let manifest = fair_base::fixed!(InDeliverable, "Cargo.toml");
            let manifest_unit = units.unit(UnitKey::of_file(&manifest));
            manifest_unit.write(RepoEntry::File(manifest.under(&shape.folder)));
            for &node in &shape.nodes {
                manifest_unit.wait_on(
                    fair_base::fixed!(LayerName, "module_map"),
                    UnitKey::of_part(&PartKey::Section(node)),
                );
            }
            for (file, nodes) in &shape.placed {
                let key = UnitKey::of_file(file);
                let unit = units.unit(key.clone());
                unit.write(RepoEntry::File(file.under(&shape.folder)));
                unit.wait_on(fair_base::fixed!(LayerName, "skeleton"), key);
                for &node in nodes {
                    unit.read(PartKey::Section(node), PartRead::Content);
                }
            }
        }
        fn steps(&self, d: Direction) -> Steps<'_, RelocShape> {
            if d.is_carry() {
                Steps::judgement()
            } else {
                Steps::none()
            }
        }
        fn brief(&self, task: &TaskOver<'_, RelocShape>) -> Result<BriefText, LayerError> {
            let mut b = task.new_brief();
            b.push(fair_base::CitedText::from("Write bodies."));
            Ok(b)
        }
        fn at_land(
            &self,
            land: &LandOver<'_, RelocShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            for key in land.facts().tasked {
                out.count_carried(key.clone());
            }
            Ok(())
        }
        fn tasks(&self) -> Option<&dyn RunsTasks<RelocShape>> {
            Some(self)
        }
    }
    impl RunsTasks<RelocShape> for BodyLayer {}

    pub(super) struct RelocTarget;
    impl Target for RelocTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let places = TieRole::code(CodeRole::PLACES);
            let carries = TieRole::code(CodeRole::CARRIES);

            let mut map = LayerFacts::new(fair_base::fixed!(LayerName, "module_map"));
            map.tier = Some(Tier::STANDARD);
            map.rows.reads = BTreeSet::from([places, carries, TieRole::NONE]);
            map.rows.judges = BTreeSet::from([places]);
            map.rows.writes = BTreeSet::from([TieRole::NONE]);
            map.rows.states = BTreeSet::from([places, TieRole::NONE]);
            map.result_wakes = ResultWakes::UnlessStanding;
            map.rows_wake_as = TaskWhy::Decided;

            let mut skel = LayerFacts::new(fair_base::fixed!(LayerName, "skeleton"));
            skel.tier = Some(Tier::STANDARD);
            skel.upstream = vec![fair_base::fixed!(LayerName, "module_map")];
            skel.rows.reads = BTreeSet::from([places, carries]);
            skel.rows.writes = BTreeSet::from([places, carries]);
            skel.rows.states = BTreeSet::from([places, carries]);
            skel.result_wakes = ResultWakes::UnlessStanding;

            let mut body = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            body.tier = Some(Tier::STANDARD);
            body.upstream = vec![fair_base::fixed!(LayerName, "skeleton")];
            body.rows.reads = BTreeSet::from([places, carries]);
            body.rows.judges = BTreeSet::from([carries, TieRole::NONE]);
            body.rows.states = BTreeSet::from([carries, TieRole::NONE]);
            body.result_wakes = ResultWakes::UnlessStanding;

            vec![
                TargetKind {
                    decl: &RELOC_KIND,
                    layers: vec![
                        Box::new(MapLayer(map)),
                        Box::new(SkelLayer(skel)),
                        Box::new(BodyLayer(body)),
                    ],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
        }
    }

    pub(super) fn places_tie(node: &str, file: &str) -> fair_project::StatedTie {
        fair_project::StatedTie {
            node: node.parse().unwrap(),
            place: Some(file.parse().unwrap()),
            item: None,
            role: TieRole::code(CodeRole::PLACES),
            reason: None,
        }
    }
}

#[test]
fn skeleton_places_relocation_wakes_bodies_with_zero_module_map_cycle() {
    let design = "# fair 1.0\nvia deliver.reloc { path = \"../pkg\" }\nenum alpha = one | two\nenum beta = red | blue\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(reloc_target::RelocTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // 1. module_map places alpha -> a.rs and beta -> b.rs.
    assert!(host.change().is_some(), "said: {:?}", host.said);
    let map_start = host.working("module_map");
    let map_ties = StatedTies {
        add: vec![
            reloc_target::places_tie("alpha", "a.rs"),
            reloc_target::places_tie("beta", "b.rs"),
        ],
        remove: Vec::new(),
    };
    let verdict = host.hand(&map_start, Diff::new(), map_ties);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // 2. module_map wakes skeleton, which relocates beta -> a.rs.
    let skel_start = host.working("skeleton");
    let deliv = story.notes_key(&story.head());
    let skel_a: RepoPath = format!(".fair/layers/{deliv}/skeleton/a.rs")
        .parse()
        .unwrap();
    let skel_b: RepoPath = format!(".fair/layers/{deliv}/skeleton/b.rs")
        .parse()
        .unwrap();
    let mut skel_diff = story.writing(skel_a, "pub enum Alpha {}\npub enum Beta {}\n");
    skel_diff.extend(story.writing(skel_b, "// empty\n"));
    let skel_ties = StatedTies {
        add: vec![reloc_target::places_tie("beta", "a.rs")],
        remove: vec![reloc_target::places_tie("beta", "b.rs")],
    };
    let verdict = host.hand(&skel_start, skel_diff, skel_ties);
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // 3. CRITICAL: module_map MUST NOT be re-woken, and skeleton MUST NOT wake itself.
    let all_tasks = host.tasks();
    let count_layer = |name: &str| {
        all_tasks
            .iter()
            .filter(|(_, s)| s.layer.name().as_str() == name)
            .count()
    };
    assert_eq!(
        count_layer("module_map"),
        1,
        "skeleton relocating a places row must NOT wake module_map: {all_tasks:?}"
    );
    assert_eq!(
        count_layer("skeleton"),
        1,
        "skeleton relocating a places row must NOT wake itself: {all_tasks:?}"
    );

    // 4. bodies runs for Cargo.toml and pkg/a.rs; change lands cleanly with zero follow-up cycle.
    let mut bodies_granted: BTreeSet<String> = BTreeSet::new();
    while host.change().is_some() {
        let body_start = host.working("bodies");
        let (grant, _) = task_grant(&host, body_start.task);
        let mut body_diff = Diff::new();
        for path in grant.iter().filter_map(fair_base::RepoEntry::as_file) {
            bodies_granted.insert(path.to_string());
            let content = if path.as_str().ends_with("Cargo.toml") {
                "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\n"
            } else {
                "pub enum Alpha {}\npub enum Beta {}\n"
            };
            body_diff.extend(story.writing(path.clone(), content));
        }
        let verdict = host.hand(&body_start, body_diff, StatedTies::default());
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
    assert!(
        bodies_granted.contains("pkg/a.rs"),
        "expected pkg/a.rs in bodies grants: {bodies_granted:?}"
    );
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
    assert!(
        host.change().is_none(),
        "expected zero follow-up wake cycle"
    );
    let beta = story.node("beta");
    assert_eq!(
        story.rows_of(beta),
        [format!("{beta}\t{deliv}:a.rs\t\tplaces\tworker")]
    );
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
            let mut files = Vec::new();
            for part in over.nodes() {
                if let Some(node) = part.as_node()
                    && node.parent.is_none()
                    && !over.design().deliverables().declares(&node.key)
                    && let Ok(file) = format!("src/{}.rs", node.name()).parse::<InDeliverable>()
                {
                    files.push((file, node.key));
                }
            }
            SeamShape {
                folder: own.ships().clone(),
                files,
            }
        }
    }

    struct SeamLayer {
        facts: LayerFacts,
        c_grants_a: bool,
    }

    impl SeamLayer {
        fn new(facts: LayerFacts) -> Self {
            Self {
                facts,
                c_grants_a: false,
            }
        }
    }

    impl Layer for SeamLayer {
        type Shape = SeamShape;
        type Form = CodeFolder;
        type Rule = Covering;

        fn facts(&self) -> &LayerFacts {
            &self.facts
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            Ok(SeamShape::of(over, own))
        }

        fn units(&self, over: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            for (file, node) in &shape.files {
                let key = UnitKey::of_file(file);
                let out_path = if self.facts.states_in_kept {
                    file.under(over.kept())
                } else {
                    file.under(&shape.folder)
                };
                let unit = units
                    .unit(key)
                    .write(RepoEntry::File(out_path))
                    .read(PartKey::Section(*node), PartRead::Content);
                if self.c_grants_a && file.to_string() == "src/c.rs" {
                    let a_rel: InDeliverable = "src/a.rs".parse().unwrap();
                    unit.grant(RepoEntry::File(a_rel.under(&shape.folder)));
                }
            }
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            if d.is_carry() {
                Steps::judgement()
            } else {
                Steps::none()
            }
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            let mut b = task.new_brief();
            b.push(fair_base::CitedText::from("Implement tile."));
            Ok(b)
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            for key in land.facts().tasked {
                out.count_carried(key.clone());
            }
            Ok(())
        }

        fn accept(
            &self,
            _task: &TaskOver<'_, SeamShape>,
            offered: &fair_layer::Offered<'_>,
            out: &mut Writing<'_, fair_layer::Accepting>,
        ) -> Result<(), LayerError> {
            use fair_base::FilesAs as _;
            for path in offered.changed().paths() {
                let Ok(read) = offered.files().read_as::<fair_form::Whole>(path) else {
                    continue;
                };
                let Ok(Some(whole)) = read.present() else {
                    continue;
                };
                if whole.0.contains("// reject-accept") {
                    out.refuse(fair_base::CitedText::from("rejected by SeamLayer::accept"));
                }
            }
            Ok(())
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            Some(self)
        }
    }

    impl RunsTasks<SeamShape> for SeamLayer {
        fn order(
            &self,
            over: &Over<'_>,
            shape: &SeamShape,
            facts: &fair_layer::OrderFacts<'_>,
        ) -> Result<BTreeMap<UnitKey, fair_layer::Reads>, LayerError> {
            use fair_base::FilesAs as _;
            let mut out = BTreeMap::new();
            for (file, _) in &shape.files {
                let unit = UnitKey::of_file(file);
                if !facts.units.contains(&unit) {
                    continue;
                }
                let path = file.under(&shape.folder);
                let Ok(read) = over.files().read_as::<fair_form::Whole>(&path) else {
                    continue;
                };
                let Ok(Some(whole)) = read.present() else {
                    continue;
                };
                let mut needs = BTreeSet::new();
                for line in whole.0.lines() {
                    if let Some(dep) = line.strip_prefix("// depends:") {
                        let dep = dep.trim();
                        if let Ok(rel) = format!("src/{dep}.rs").parse::<InDeliverable>() {
                            needs.insert(fair_layer::Token::Content(rel.under(&shape.folder)));
                        }
                    }
                }
                if !needs.is_empty() {
                    out.insert(
                        unit,
                        fair_layer::Reads {
                            gives: BTreeSet::new(),
                            needs,
                        },
                    );
                }
            }
            Ok(out)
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
            &self.facts
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            let mut files = Vec::new();
            for part in over.nodes() {
                if let Some(node) = part.as_node()
                    && node.parent.is_none()
                    && !over.design().deliverables().declares(&node.key)
                    && node.name().to_string() == self.node_name
                    && let Ok(file) =
                        format!("{}/{}.rs", self.dir, node.name()).parse::<InDeliverable>()
                {
                    files.push((file, node.key));
                }
            }
            Ok(SeamShape {
                folder: own.ships().clone(),
                files,
            })
        }

        fn units(&self, _: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            for (file, node) in &shape.files {
                let key = UnitKey::of_file(file);
                units
                    .unit(key)
                    .write(RepoEntry::File(file.under(&shape.folder)))
                    .read(PartKey::Section(*node), PartRead::Content);
            }
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            if d.is_carry() {
                Steps::judgement()
            } else {
                Steps::none()
            }
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            let mut b = task.new_brief();
            b.push(fair_base::CitedText::from("Implement layer."));
            Ok(b)
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            for key in land.facts().tasked {
                out.count_carried(key.clone());
            }
            Ok(())
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            Some(self)
        }
    }

    impl RunsTasks<SeamShape> for CrossLayer {}

    pub(super) struct CrossLayerTarget;

    impl Target for CrossLayerTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let mut up = LayerFacts::new(fair_base::fixed!(LayerName, "upstream"));
            up.tier = Some(Tier::STANDARD);
            up.room = 1;
            up.task_room = 1;
            up.takes_findings = true;
            up.result_wakes = ResultWakes::UnlessStanding;

            let mut down = LayerFacts::new(fair_base::fixed!(LayerName, "downstream"));
            down.tier = Some(Tier::STANDARD);
            down.room = 1;
            down.task_room = 1;
            down.takes_findings = true;
            down.result_wakes = ResultWakes::UnlessStanding;

            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![
                        Box::new(CrossLayer {
                            facts: up,
                            dir: "up",
                            node_name: "a",
                        }),
                        Box::new(CrossLayer {
                            facts: down,
                            dir: "down",
                            node_name: "b",
                        }),
                    ],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
        }
    }

    pub(super) struct SeamTarget;

    impl Target for SeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let mut layer = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            layer.tier = Some(Tier::STANDARD);
            layer.room = 1;
            layer.task_room = 1;
            layer.takes_findings = true;
            layer.result_wakes = ResultWakes::UnlessStanding;
            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![Box::new(SeamLayer::new(layer))],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
        }
    }

    pub(super) struct CheckedSeamTarget;

    impl Target for CheckedSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let mut layer = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            layer.tier = Some(Tier::STANDARD);
            layer.room = 1;
            layer.task_room = 1;
            layer.takes_findings = true;
            layer.runs_checks = true;
            layer.result_wakes = ResultWakes::UnlessStanding;
            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![Box::new(SeamLayer::new(layer))],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
        }
    }

    /// Bodies over a crate cut into tiles of `room` files that each task writes whole, with the crate's compile check.
    pub(super) struct CompiledTilesSeamTarget {
        pub(super) room: usize,
    }

    impl Target for CompiledTilesSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let mut layer = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            layer.tier = Some(Tier::STANDARD);
            layer.room = self.room;
            layer.task_room = self.room;
            layer.takes_findings = true;
            layer.runs_checks = true;
            layer.runs_compile = true;
            layer.result_wakes = ResultWakes::UnlessStanding;
            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![Box::new(SeamLayer::new(layer))],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
        }
    }

    pub(super) struct ExtraGrantSeamTarget;

    impl Target for ExtraGrantSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let mut layer = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            layer.tier = Some(Tier::STANDARD);
            layer.room = 1;
            layer.task_room = 1;
            layer.takes_findings = true;
            layer.result_wakes = ResultWakes::UnlessStanding;
            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![Box::new(SeamLayer {
                        facts: layer,
                        c_grants_a: true,
                    })],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
        }
    }

    pub(super) struct KeptMultiUnitSeamTarget;

    impl KeptMultiUnitSeamTarget {
        fn build_kinds(runs_compile: bool) -> Vec<AnyKind> {
            let mut skeleton = LayerFacts::new(fair_base::fixed!(LayerName, "skeleton"));
            skeleton.tier = Some(Tier::STANDARD);
            skeleton.room = 2;
            skeleton.task_room = 2;
            skeleton.runs_compile = runs_compile;
            skeleton.takes_findings = true;
            skeleton.states_in_kept = true;
            skeleton.result_wakes = ResultWakes::UnlessStanding;

            let mut bodies = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            bodies.tier = Some(Tier::STANDARD);
            bodies.upstream = vec![fair_base::fixed!(LayerName, "skeleton")];
            bodies.room = 3;
            bodies.task_room = 3;
            bodies.takes_findings = true;
            bodies.result_wakes = ResultWakes::UnlessStanding;
            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![
                        Box::new(SeamLayer::new(skeleton)),
                        Box::new(SeamLayer::new(bodies)),
                    ],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
        }
    }

    impl Target for KeptMultiUnitSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            Self::build_kinds(false)
        }
    }

    pub(super) struct KeptCompileSeamTarget;

    impl Target for KeptCompileSeamTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            KeptMultiUnitSeamTarget::build_kinds(true)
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
            &self.facts
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            Ok(SeamShape::of(over, own))
        }

        fn units(&self, over: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            use fair_base::FilesAs as _;
            let skel_dir: fair_base::RepoDir =
                format!(".fair/layers/{}/skeleton/", over.deliverable().key)
                    .parse()
                    .unwrap();
            for (file, node) in &shape.files {
                let key = UnitKey::of_file(file);
                let out_path = if self.facts.states_in_kept {
                    file.under(over.kept())
                } else {
                    file.under(&shape.folder)
                };
                let unit = units.unit(key.clone()).write(RepoEntry::File(out_path));
                if self.reads_design {
                    unit.read(PartKey::Section(*node), PartRead::Content);
                }
                if self.wait_on_skeleton {
                    let kept_path = file.under(&skel_dir);
                    let content = over
                        .files()
                        .read_as::<fair_form::Whole>(&kept_path)
                        .ok()
                        .and_then(|r| r.present().ok().flatten())
                        .map_or_default(|w| w.0);
                    unit.wait_on(fair_base::fixed!(LayerName, "skeleton"), key)
                        .stale_on(&fair_base::Digest::of(content.as_bytes()));
                }
            }
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            if d.is_carry() {
                Steps::judgement()
            } else {
                Steps::none()
            }
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            let mut b = task.new_brief();
            b.push(fair_base::CitedText::from("Implement ordered tile."));
            Ok(b)
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            for key in land.facts().tasked {
                out.count_carried(key.clone());
            }
            Ok(())
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            Some(self)
        }
    }

    impl RunsTasks<SeamShape> for OrderedSeamLayer {
        fn order(
            &self,
            over: &Over<'_>,
            shape: &SeamShape,
            facts: &fair_layer::OrderFacts<'_>,
        ) -> Result<BTreeMap<UnitKey, fair_layer::Reads>, LayerError> {
            let skel_dir: fair_base::RepoDir =
                format!(".fair/layers/{}/skeleton/", over.deliverable().key)
                    .parse()
                    .unwrap();
            let mut out = BTreeMap::new();
            for (file, _) in &shape.files {
                let unit = UnitKey::of_file(file);
                if !facts.units.contains(&unit) {
                    continue;
                }
                let tok = fair_layer::Token::Content(file.under(&skel_dir));
                let reads = if self.facts.states_in_kept {
                    fair_layer::Reads {
                        gives: BTreeSet::from([tok]),
                        needs: BTreeSet::new(),
                    }
                } else {
                    fair_layer::Reads {
                        gives: BTreeSet::new(),
                        needs: BTreeSet::from([tok]),
                    }
                };
                out.insert(unit, reads);
            }
            Ok(out)
        }
    }

    pub(super) struct OrderedSkeletonBodiesTarget;

    impl Target for OrderedSkeletonBodiesTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let mut skeleton = LayerFacts::new(fair_base::fixed!(LayerName, "skeleton"));
            skeleton.tier = Some(Tier::STANDARD);
            skeleton.room = 2;
            skeleton.task_room = 2;
            skeleton.runs_compile = true;
            skeleton.takes_findings = true;
            skeleton.states_in_kept = true;
            skeleton.result_wakes = ResultWakes::UnlessStanding;

            let mut bodies = LayerFacts::new(fair_base::fixed!(LayerName, "bodies"));
            bodies.tier = Some(Tier::STANDARD);
            bodies.upstream = vec![fair_base::fixed!(LayerName, "skeleton")];
            bodies.room = 3;
            bodies.task_room = 3;
            bodies.takes_findings = true;
            bodies.result_wakes = ResultWakes::UnlessStanding;

            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![
                        Box::new(OrderedSeamLayer {
                            facts: skeleton,
                            wait_on_skeleton: false,
                            reads_design: true,
                        }),
                        Box::new(OrderedSeamLayer {
                            facts: bodies,
                            wait_on_skeleton: true,
                            reads_design: false,
                        }),
                    ],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
            ]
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
            &self.0
        }

        fn shape(
            &self,
            over: &Over<'_>,
            own: DeliverableOf<'_, CodeFolder, Covering>,
        ) -> Result<SeamShape, LayerError> {
            Ok(SeamShape::of(over, own))
        }

        fn units(&self, _: &Over<'_>, shape: &SeamShape, units: &mut Units) {
            let unit = units.unit("suite".parse().unwrap());
            unit.write(RepoEntry::Dir(fair_base::fixed!(RepoDir, "pkg/tests")));
            for (_, node) in &shape.files {
                unit.read(PartKey::Section(*node), PartRead::Content);
            }
        }

        fn steps(&self, d: Direction) -> Steps<'_, SeamShape> {
            if d.is_carry() {
                Steps::judgement()
            } else {
                Steps::none()
            }
        }

        fn brief(&self, task: &TaskOver<'_, SeamShape>) -> Result<BriefText, LayerError> {
            let mut b = task.new_brief();
            b.push(fair_base::CitedText::from("Test the crate."));
            Ok(b)
        }

        fn at_land(
            &self,
            land: &LandOver<'_, SeamShape>,
            out: &mut Writing<'_, AtLanding>,
        ) -> Result<(), LayerError> {
            for key in land.facts().tasked {
                out.count_carried(key.clone());
            }
            Ok(())
        }

        fn tasks(&self) -> Option<&dyn RunsTasks<SeamShape>> {
            Some(self)
        }
    }

    impl RunsTasks<SeamShape> for SuiteLayer {}

    /// The `seam` kind's bodies beside a `suite` kind whose one unit writes the crate's `tests/`.
    pub(super) struct SuiteOverBodiesTarget;

    impl Target for SuiteOverBodiesTarget {
        fn kinds(&self) -> Vec<AnyKind> {
            let facts = |name: LayerName| {
                let mut facts = LayerFacts::new(name);
                facts.tier = Some(Tier::STANDARD);
                facts.room = 1;
                facts.task_room = 1;
                facts.takes_findings = true;
                facts.result_wakes = ResultWakes::UnlessStanding;
                facts
            };
            vec![
                TargetKind {
                    decl: &SEAM_KIND,
                    layers: vec![Box::new(SeamLayer::new(facts(fair_base::fixed!(
                        LayerName, "bodies"
                    ))))],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "layers"),
                }
                .into_any(),
                TargetKind {
                    decl: &SUITE_KIND,
                    layers: vec![Box::new(SuiteLayer(facts(fair_base::fixed!(
                        LayerName, "adapters"
                    ))))],
                    rows: Vec::new(),
                    indexer: None,
                    kept: fair_base::fixed!(Name, "suite"),
                }
                .into_any(),
            ]
        }
    }
}

fn seam_report(
    path: &str,
    text: &str,
    suggested: &str,
) -> fair_project::Report<fair_propagate::RowId> {
    seam_report_for(path, text, suggested, &[])
}

fn seam_report_for(
    path: &str,
    text: &str,
    suggested: &str,
    targets: &[&str],
) -> fair_project::Report<fair_propagate::RowId> {
    fair_project::Report::Open {
        targets: targets.iter().map(|path| path.parse().unwrap()).collect(),
        at: path.parse().unwrap(),
        kind: fair_base::ReportKind::CONCRETE_EDIT_NEEDED,
        text: fair_project::NonBlankWords::try_from(sent(text)).unwrap(),
        suggested: sent(suggested),
    }
}

fn read_text(snap: &fair_project::Snapshot<'_>, path: &RepoPath) -> Option<String> {
    use fair_base::FilesAs as _;
    snap.read_as::<fair_form::Whole>(path)
        .unwrap()
        .present()
        .unwrap()
        .map(|w| w.0)
}

fn landed_row_texts(story: &Story) -> Vec<String> {
    crate::Rows::at(&story.repo.at(&story.head()).unwrap())
        .unwrap()
        .rows
        .iter()
        .map(|row| fair_base::Plainly(row.text()).to_string())
        .collect()
}

fn report_seam(host: &mut Host<'_>, task: TaskId, path: &str, text: &str, suggested: &str) {
    report_seam_for(host, task, path, text, suggested, &[]);
}

fn report_seam_for(
    host: &mut Host<'_>,
    task: TaskId,
    path: &str,
    text: &str,
    suggested: &str,
    targets: &[&str],
) {
    let (next, _) = host
        .carrying
        .mover()
        .reported(task, seam_report_for(path, text, suggested, targets))
        .unwrap();
    host.go(next);
}

fn working_for_path(host: &Host<'_>, target: &str) -> TaskStart {
    host.working
        .values()
        .find(|start| {
            let (grant, _) = task_grant(host, start.task);
            grant
                .iter()
                .filter_map(fair_base::RepoEntry::as_file)
                .any(|p| p.as_str() == target)
        })
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "no active worker holding {target}; active: {:?}",
                host.working.keys().collect::<Vec<_>>()
            )
        })
}

fn verify_seam_needed_open_owner() {
    // Sub-case A: owner tile (`pkg/src/a.rs`) is STILL OPEN when requester (`pkg/src/b.rs`)
    // reports `CONCRETE_EDIT_NEEDED` and submits a partial workaround without any compile error.
    let design_open =
        "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story_open = Story::with_target(
        &[("design/project.fair".to_owned(), design_open.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story_open);
    let owner = working_for_path(&host, "pkg/src/a.rs");
    let req = working_for_path(&host, "pkg/src/b.rs");

    let (next, _) = host
        .carrying
        .mover()
        .reported(
            req.task,
            seam_report(
                "pkg/src/a.rs",
                "expose pub(super) const TIES_HEADER in src/a.rs",
                "pub(super) const TIES_HEADER: &str = \"h\";",
            ),
        )
        .unwrap();
    host.go(next);

    // Requester hands back WITH a temporary workaround edit and ZERO compile error.
    let partial_diff = story_open.writing(
        fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
        "// temporary workaround\n",
    );
    let verdict = host.hand(&req, partial_diff, StatedTies::default());
    assert!(
        matches!(verdict, Verdict::SentBack { .. }),
        "expected requester to be parked (SentBack/SetAside), got: {verdict:?}"
    );
    let req_run = host.carrying.state.tasks.get(req.task).unwrap();
    assert!(
        matches!(req_run.state(), crate::task::TaskState::Waiting),
        "requester must be parked in Waiting, got: {:?}",
        req_run.state()
    );
    assert!(
        req_run.handed().is_none(),
        "the parked result is no longer judged"
    );
    assert!(
        host.carrying.state.seats.of_task(req.task).is_none(),
        "requester seat must be freed while parked"
    );
    assert!(
        fair_schedule::PlanTasks::graph(&host.carrying.state.tasks).waits_on(req.task, owner.task),
        "requester must wait on owner in plan graph"
    );

    // Owner brief carries the exact seam request text and suggested edit.
    let owner_brief = host
        .carrying
        .brief(&story_open.engine, &story_open.repo, owner.task)
        .unwrap()
        .to_string();
    assert!(
        owner_brief.contains("expose pub(super) const TIES_HEADER in src/a.rs")
            && owner_brief.contains("TIES_HEADER: &str"),
        "owner brief missing seam request:\n{owner_brief}"
    );

    // Owner lands the requested seam.
    let owner_diff = story_open.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub(super) const TIES_HEADER: &str = \"h\";\n",
    );
    let verdict = host.hand(&owner, owner_diff, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    // Requester resumes over owner's landed seam with its own edits kept, and its brief says the workaround is its to remove.
    let resumed = working_for_path(&host, "pkg/src/b.rs");
    assert_eq!(resumed.task, req.task);
    let resumed_tree = story_open.repo.at(&resumed.input).unwrap();
    assert_eq!(
        read_text(&resumed_tree, &fair_base::fixed!(RepoPath, "pkg/src/a.rs")).as_deref(),
        Some("pub(super) const TIES_HEADER: &str = \"h\";\n"),
        "resumed requester must see owner's landed seam"
    );
    assert_eq!(
        read_text(&resumed_tree, &fair_base::fixed!(RepoPath, "pkg/src/b.rs")).as_deref(),
        Some("// temporary workaround\n"),
    );
    let resumed_brief = (host.carrying)
        .brief(&story_open.engine, &story_open.repo, req.task)
        .unwrap()
        .to_string();
    assert!(
        resumed_brief.contains(KEPT_BEFORE_WAITING) && resumed_brief.contains("yours to remove"),
        "{resumed_brief}"
    );

    let final_diff = story_open.writing(
        fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
        "use super::a::TIES_HEADER;\n",
    );
    let verdict = host.hand(&resumed, final_diff, StatedTies::default());
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

fn verify_seam_needed_settled_owner() {
    // Sub-case B: owner tile (`pkg/src/a.rs`) ALREADY SETTLED earlier in the same change.
    let design_settled =
        "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story_settled = Story::with_target(
        &[("design/project.fair".to_owned(), design_settled.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story_settled);
    let owner_first = working_for_path(&host, "pkg/src/a.rs");
    let req_b = working_for_path(&host, "pkg/src/b.rs");

    // Owner settles FIRST.
    let v = host.hand(
        &owner_first,
        story_settled.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// initial\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert!(matches!(
        host.carrying.state.tasks.state(owner_first.task),
        Some(crate::task::TaskState::Accepted)
    ));

    // Requester now requests a seam on the ALREADY-SETTLED owner file + submits partial edit.
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            req_b.task,
            seam_report(
                "pkg/src/a.rs",
                "add pub(super) fn get() in src/a.rs",
                "pub(super) fn get() -> usize { 1 }",
            ),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(
        &req_b,
        story_settled.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "// stale partial edit\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::SentBack { .. }), "{v:?}");
    assert!(matches!(
        host.carrying.state.tasks.state(req_b.task),
        Some(crate::task::TaskState::Waiting)
    ));
    let owner_reopened = working_for_path(&host, "pkg/src/a.rs");
    assert_ne!(owner_reopened.task, owner_first.task);
    assert!(
        fair_schedule::PlanTasks::graph(&host.carrying.state.tasks)
            .waits_on(req_b.task, owner_reopened.task)
    );
    let reopened_brief = host
        .carrying
        .brief(
            &story_settled.engine,
            &story_settled.repo,
            owner_reopened.task,
        )
        .unwrap()
        .to_string();
    assert!(
        reopened_brief.contains("add pub(super) fn get() in src/a.rs"),
        "{reopened_brief}"
    );

    // Re-opened owner lands the seam; requester resumes on top of it cleanly.
    let v = host.hand(
        &owner_reopened,
        story_settled.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "pub(super) fn get() -> usize { 1 }\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    let resumed_b = working_for_path(&host, "pkg/src/b.rs");
    assert_eq!(resumed_b.task, req_b.task);
    let resumed_tree = story_settled.repo.at(&resumed_b.input).unwrap();
    assert_eq!(
        read_text(&resumed_tree, &fair_base::fixed!(RepoPath, "pkg/src/a.rs")).as_deref(),
        Some("pub(super) fn get() -> usize { 1 }\n")
    );
    assert_eq!(
        read_text(&resumed_tree, &fair_base::fixed!(RepoPath, "pkg/src/b.rs")).as_deref(),
        Some("// stale partial edit\n")
    );
    let v = host.hand(
        &resumed_b,
        story_settled.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub fn use_get() -> usize { super::a::get() }\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn a_suites_finding_on_a_body_it_may_not_change_wakes_the_body_and_keeps_its_test() {
    let design = "# fair 1.0\ndeliver.seam pkg { path = \"../pkg\", covers = { a } }\ndeliver.suite chk { path = \"../chk\", covers = { a } }\nenum a = one\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SuiteOverBodiesTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let body = host.working("bodies");
    let v = host.hand(
        &body,
        story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// a v0\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    // The suite's test fails on the body as built, and the body breaks the statement it names.
    let suite = host.working("adapters");
    let fault = "`one_is_torn` of `tests/t.rs` fails on the crate as built, and its row names `branch:a.one@0.0`, which the body breaks";
    report_seam(&mut host, suite.task, "pkg/src/a.rs", fault, "");
    let test = fair_base::fixed!(RepoPath, "pkg/tests/t.rs");
    let v = host.hand(
        &suite,
        story.writing(test.clone(), "#[test]\nfn one_is_torn() {}\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::SentBack { .. }), "{v:?}");
    assert!(matches!(
        host.carrying.state.tasks.state(suite.task),
        Some(crate::task::TaskState::Waiting)
    ));

    let woken = host.working("bodies");
    assert_ne!(woken.task, body.task, "the body's task is woken again");
    let brief = (host.carrying)
        .brief(&story.engine, &story.repo, woken.task)
        .unwrap()
        .to_string();
    assert!(brief.contains("one_is_torn"), "{brief}");
    let v = host.hand(
        &woken,
        story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// a v1\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    // The test stands in the tree the suite goes on from, as its worker wrote it.
    let resumed = host.working("adapters");
    assert_eq!(resumed.task, suite.task);
    let tree = story.repo.at(&resumed.input).unwrap();
    assert_eq!(
        read_text(&tree, &test).as_deref(),
        Some("#[test]\nfn one_is_torn() {}\n")
    );
    assert_eq!(
        read_text(&tree, &fair_base::fixed!(RepoPath, "pkg/src/a.rs")).as_deref(),
        Some("// a v1\n")
    );
    let v = host.hand(&resumed, Diff::new(), StatedTies::default());
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert_eq!(
        story.text(&story.head(), &test).as_deref(),
        Some("#[test]\nfn one_is_torn() {}\n")
    );
}

#[test]
fn kept_edits_come_back_over_a_landing_and_name_each_file_both_changed() {
    let story = Story::new(&notes(1, None), Vec::new());
    let host = Host::start(&story);
    let start = host.working.values().next().cloned().unwrap();
    let file = story.file_of(&host.stage(start.task));
    let (both, mine, landed, stray): (RepoPath, RepoPath, RepoPath, RepoPath) = (
        file.clone(),
        format!("{file}.more").parse().unwrap(),
        "notes0/landed.txt".parse().unwrap(),
        "elsewhere/stray.txt".parse().unwrap(),
    );
    let commit = |on: &fair_project::ReadCommit, files: &[(&RepoPath, Option<&str>)]| {
        let at = story.repo.at(on).unwrap();
        let diff: Diff = (files.iter())
            .map(|(path, text)| {
                let file = text.map(|text| TreeFile {
                    mode: FileMode::File,
                    blob: story.repo.put(&Whole(text.to_owned())).unwrap(),
                });
                ((*path).clone(), file)
            })
            .collect();
        let written = at.from_person(&diff).unwrap().unwrap();
        #[expect(clippy::disallowed_methods, reason = "a tree the test builds")]
        let tree = at.with(&written).unwrap();
        (story.repo)
            .commit_of(&tree, &[on], &fair_project::NewMessage::new("test"))
            .unwrap()
    };
    let base = start.input.clone();
    let kept = commit(
        &base,
        &[
            (&both, Some("mine\n")),
            (&mine, Some("mine\n")),
            (&stray, Some("stray\n")),
        ],
    );
    let onto = commit(
        &base,
        &[(&both, Some("landed\n")), (&landed, Some("landed\n"))],
    );
    let grant = [fair_base::RepoEntry::Dir("notes0/".parse().unwrap())];
    let by = crate::trees::WrittenBy::Person;
    let over = crate::kept::KeptOver::of(&story.repo, Some((&base, &kept)), &onto, &grant, by)
        .unwrap()
        .unwrap();
    let tree = story.repo.at(over.commit()).unwrap();
    assert_eq!(read_text(&tree, &both).as_deref(), Some("landed\n"));
    assert_eq!(read_text(&tree, &mine).as_deref(), Some("mine\n"));
    assert_eq!(read_text(&tree, &landed).as_deref(), Some("landed\n"));
    assert_eq!(read_text(&tree, &stray), None);
    let words = fair_base::Plainly(&crate::kept::kept_words(over.met())).to_string();
    assert!(words.contains(KEPT_BEFORE_WAITING), "{words}");
    assert!(
        words.contains(&format!("`{both}`")) && !words.contains(&format!("`{mine}`")),
        "{words}"
    );
}

#[test]
fn cross_tile_seam_needed_parks_requester_wakes_owner_and_resumes_cleanly() {
    verify_seam_needed_open_owner();
    verify_seam_needed_settled_owner();
}

fn report_kept_seam_findings(
    host: &mut Host<'_>,
    tile_c: TaskId,
    deliv: fair_base::NodeKey,
    kept_a: &RepoPath,
) {
    for (at, text, suggested, targets) in [
        (
            "src/a.rs".to_owned(),
            "Consumer requires lifetime parameter on `A<'a>`.".to_owned(),
            "Add `'a` to `A`.",
            vec![],
        ),
        (
            format!("^{deliv}"),
            format!("Also add `B::CONST` in src/b.rs alongside `{kept_a}`."),
            "Update src/b.rs.",
            vec!["pkg/src/b.rs".parse().unwrap(), kept_a.clone()],
        ),
    ] {
        let (next, _) = host
            .carrying
            .mover()
            .reported(
                tile_c,
                fair_project::Report::Open {
                    targets,
                    at: at.parse().unwrap(),
                    kind: fair_base::ReportKind::CONCRETE_EDIT_NEEDED,
                    text: fair_project::NonBlankWords::try_from(sent(&text)).unwrap(),
                    suggested: sent(suggested),
                },
            )
            .unwrap();
        host.go(next);
    }
    let spurious_bodies_found: Vec<_> = host
        .carrying
        .state
        .tasks
        .iter()
        .filter(|(_, run)| {
            host.carrying
                .state
                .slot
                .change()
                .unwrap()
                .plan
                .task_tile(run.entry())
                .is_some_and(|tile| tile.stage().layer.name().to_string() == "bodies")
                && run.entry().why().contains(&fair_layer::TaskWhy::Found)
        })
        .map(|(id, _)| id)
        .collect();
    assert!(
        spurious_bodies_found.is_empty(),
        "states_in_kept skeleton seam findings must not mint spurious bodies Found tasks: {spurious_bodies_found:?}"
    );
}

fn assert_reopened_kept_tile(host: &Host<'_>, story: &Story, reopened: TaskId) {
    let stale_units: Vec<String> = host
        .carrying
        .state
        .tasks
        .get(reopened)
        .unwrap()
        .entry()
        .facts(&[], &[])
        .stale
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        stale_units.iter().any(|u| u == "src/a.rs") && stale_units.iter().any(|u| u == "src/b.rs"),
        "reopened sibling tile must aggregate both cited units in stale: {stale_units:?}"
    );
    let reopened_brief = host
        .carrying
        .brief(&story.engine, &story.repo, reopened)
        .unwrap()
        .to_string();
    assert!(
        reopened_brief.contains("Consumer requires lifetime parameter on `A<'a>`.")
            && reopened_brief.contains("Also add `B::CONST` in src/b.rs"),
        "reopened sibling brief must contain both blocked notes:\n{reopened_brief}"
    );
}

#[test]
fn states_in_kept_seam_finding_wakes_all_cited_units_on_settled_sibling_tile() {
    // Models multi-tile skeleton: Tile 1 owns kept copies `src/a.rs` + `src/b.rs` (room = 2),
    // Tile 2 owns kept copy `src/c.rs`. Tile 1 settles first; Tile 2 reports findings citing
    // crate-relative `at = "src/a.rs"` and prose `src/b.rs` + `.fair/layers/.../src/a.rs`.
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::KeptMultiUnitSeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let deliv = story
        .repo
        .at(&story.repo.head().unwrap())
        .unwrap()
        .design()
        .unwrap()
        .deliverables()
        .iter()
        .next()
        .unwrap()
        .key;
    let kept_a: RepoPath = format!(".fair/layers/{deliv}/skeleton/src/a.rs")
        .parse()
        .unwrap();
    let kept_b: RepoPath = format!(".fair/layers/{deliv}/skeleton/src/b.rs")
        .parse()
        .unwrap();
    let kept_c: RepoPath = format!(".fair/layers/{deliv}/skeleton/src/c.rs")
        .parse()
        .unwrap();

    let tile_ab = working_for_path(&host, kept_a.as_str());
    let tile_c = working_for_path(&host, kept_c.as_str());
    assert_ne!(tile_ab.task, tile_c.task);

    let mut initial = story.writing(kept_a.clone(), "pub struct A;\n");
    initial.extend(story.writing(kept_b.clone(), "pub struct B;\n"));
    let v = host.hand(&tile_ab, initial, StatedTies::default());
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    report_kept_seam_findings(&mut host, tile_c.task, deliv, &kept_a);
    let v = host.hand(
        &tile_c,
        story.writing(kept_c.clone(), "// partial\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::SentBack { .. }), "{v:?}");
    assert!(matches!(
        host.carrying.state.tasks.state(tile_c.task),
        Some(crate::task::TaskState::Waiting)
    ));

    let reopened = working_for_path(&host, kept_a.as_str());
    assert_reopened_kept_tile(&host, &story, reopened.task);

    let mut updated = story.writing(kept_a.clone(), "pub struct A<'a>(pub &'a str);\n");
    updated.extend(story.writing(
        kept_b.clone(),
        "pub struct B; impl B { pub const CONST: usize = 1; }\n",
    ));
    let v = host.hand(&reopened, updated, StatedTies::default());
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    let resumed_c = working_for_path(&host, kept_c.as_str());
    assert_eq!(resumed_c.task, tile_c.task);
    let v = host.hand(
        &resumed_c,
        story.writing(kept_c, "pub use crate::{a::A, b::B};\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    let bodies_task = working_for_path(&host, "pkg/src/a.rs");
    let mut bodies_diff = story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        "pub struct A<'a>(pub &'a str);\n",
    );
    bodies_diff.extend(story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
        "pub struct B; impl B { pub const CONST: usize = 1; }\n",
    ));
    bodies_diff.extend(story.writing(
        fair_base::fixed!(RepoPath, "pkg/src/c.rs"),
        "pub use crate::{a::A, b::B};\n",
    ));
    let v = host.hand(&bodies_task, bodies_diff, StatedTies::default());
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

fn report_cross_deliverable_noise(
    host: &mut Host<'_>,
    tile_other: TaskId,
    other_deliv: fair_base::NodeKey,
    other_kept_a: &RepoPath,
) {
    for (at, msg) in [
        (".", "Other whole note for src/a.rs."),
        (&format!("^{other_deliv}"), "Other node note for src/a.rs."),
        ("src/a.rs", "Other bare relative note."),
        (other_kept_a.as_str(), "Other kept note for src/a.rs."),
    ] {
        let (next, _) = host
            .carrying
            .mover()
            .reported(
                tile_other,
                seam_report_for(at, msg, "", &["other/src/a.rs"]),
            )
            .unwrap();
        host.go(next);
    }
}

fn assert_resumed_kept_sibling_brief(resumed_brief: &str) {
    assert!(
        resumed_brief.contains("Exact borrowed signatures for src/a.rs and src/b.rs."),
        "waiting states_in_kept sibling brief must receive explicitly targeted seam finding:\n{resumed_brief}"
    );
    for forbidden in [
        "Cross-tile seam requested by",
        "External consumer note for src/a.rs.",
        "Other whole note for src/a.rs.",
        "Other node note for src/a.rs.",
        "Other bare relative note.",
        "Other kept note for src/a.rs.",
        "Sibling tiles in this stage are still open",
    ] {
        assert!(
            !resumed_brief.contains(forbidden),
            "resumed brief must exclude `{forbidden}`:\n{resumed_brief}"
        );
    }
}

fn kept_sibling_story() -> Story {
    let design_pkg = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let design_other = "# fair\nvia deliver.seam { path = \"../other\" }\nenum a = ext\n";
    Story::with_target(
        &[
            ("design/project.fair".to_owned(), design_pkg.to_owned()),
            (
                "design/other/other.fair".to_owned(),
                design_other.to_owned(),
            ),
        ],
        Vec::new(),
        Box::new(seam_target::KeptCompileSeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    )
}

#[test]
fn states_in_kept_reported_seam_finding_reaches_waiting_sibling_brief() {
    let story = kept_sibling_story();
    let mut host = start_with_cap(&story, 6);
    let head = story.repo.at(&story.repo.head().unwrap()).unwrap();
    let delivs: Vec<_> = head.design().unwrap().deliverables().iter().collect();
    let pkg_deliv = delivs
        .iter()
        .find(|d| d.entry().to_string().trim_end_matches('/') == "pkg")
        .unwrap()
        .key;
    let other_deliv = delivs
        .iter()
        .find(|d| d.entry().to_string().trim_end_matches('/') == "other")
        .unwrap()
        .key;
    let kept_a: RepoPath = format!(".fair/layers/{pkg_deliv}/skeleton/src/a.rs")
        .parse()
        .unwrap();
    let kept_c: RepoPath = format!(".fair/layers/{pkg_deliv}/skeleton/src/c.rs")
        .parse()
        .unwrap();
    let other_kept_a: RepoPath = format!(".fair/layers/{other_deliv}/skeleton/src/other.a.rs")
        .parse()
        .unwrap();

    let tile_ab = working_for_path(&host, kept_a.as_str());
    let tile_c = working_for_path(&host, kept_c.as_str());
    let tile_other = working_for_path(&host, other_kept_a.as_str());
    assert_ne!(tile_ab.task, tile_c.task);

    let open_c_brief = host
        .carrying
        .brief(&story.engine, &story.repo, tile_c.task)
        .unwrap()
        .to_string();
    assert!(
        open_c_brief.contains("Sibling tiles in this stage are still open"),
        "compile-only sibling brief must note deferred checks:\n{open_c_brief}"
    );

    let (next, _) = host
        .carrying
        .mover()
        .reported(
            tile_ab.task,
            seam_report_for(
                ".",
                "Need crate root `src/c.rs` first.",
                "",
                &["pkg/src/c.rs"],
            ),
        )
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&tile_ab, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    report_cross_deliverable_noise(&mut host, tile_other.task, other_deliv, &other_kept_a);

    for (at, msg, targets) in [
        (
            "pkg/src/c.rs",
            "Exact borrowed signatures for src/a.rs and src/b.rs.",
            &["pkg/src/a.rs", "pkg/src/b.rs"][..],
        ),
        (
            "other/src/a.rs",
            "External consumer note for src/a.rs.",
            &[],
        ),
    ] {
        let (next, _) = host
            .carrying
            .mover()
            .reported(tile_c.task, seam_report_for(at, msg, "", targets))
            .unwrap();
        host.go(next);
    }

    assert!(matches!(
        host.hand(
            &tile_c,
            story.writing(kept_c, "pub mod a; pub mod b;\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let resumed_ab = working_for_path(&host, kept_a.as_str());
    assert_eq!(resumed_ab.task, tile_ab.task);
    let resumed_brief = host
        .carrying
        .brief(&story.engine, &story.repo, resumed_ab.task)
        .unwrap()
        .to_string();
    assert_resumed_kept_sibling_brief(&resumed_brief);
}

#[test]
fn rows_of_dedups_matching_targets_and_ignores_paths_in_prose() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::KeptMultiUnitSeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let pkg_deliv = story
        .repo
        .at(&story.repo.head().unwrap())
        .unwrap()
        .design()
        .unwrap()
        .deliverables()
        .iter()
        .next()
        .unwrap()
        .key;
    let kept_a: RepoPath = format!(".fair/layers/{pkg_deliv}/skeleton/src/a.rs")
        .parse()
        .unwrap();
    let kept_c: RepoPath = format!(".fair/layers/{pkg_deliv}/skeleton/src/c.rs")
        .parse()
        .unwrap();
    let tile_ab = working_for_path(&host, kept_a.as_str());
    let tile_c = working_for_path(&host, kept_c.as_str());

    // Neither message addresses a. A path in prose alone cannot wake its owner.
    for msg in [
        "Stale note citing src/a.rs.",
        "Superseding note for src/c.rs only.",
    ] {
        report_seam(&mut host, tile_c.task, "pkg/src/c.rs", msg, "");
    }
    let brief = |host: &Host<'_>, task| {
        host.carrying
            .brief(&story.engine, &story.repo, task)
            .unwrap()
            .to_string()
    };
    let brief_ab = brief(&host, tile_ab.task);
    assert!(
        !brief_ab.contains("Stale note") && !brief_ab.contains("Superseding note"),
        "{brief_ab}"
    );

    // Repeated reports with the same explicit targets replace the earlier instructions.
    for msg in ["Superseded request for a.", "Revised request for a."] {
        report_seam_for(
            &mut host,
            tile_c.task,
            "pkg/src/c.rs",
            msg,
            "",
            &["pkg/src/a.rs"],
        );
    }
    let revised = brief(&host, tile_ab.task);
    assert!(
        revised.contains("Revised request") && !revised.contains("Superseded request"),
        "{revised}"
    );
}

fn verify_direct_seam_to_a_waiting_owner() {
    // Sub-case A: A asks B, then B asks A, which waits on B.
    let design_ab =
        "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story_ab = Story::with_target(
        &[("design/project.fair".to_owned(), design_ab.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story_ab);
    let task_a = working_for_path(&host, "pkg/src/a.rs");
    let task_b = working_for_path(&host, "pkg/src/b.rs");

    let (next, _) = host
        .carrying
        .mover()
        .reported(
            task_a.task,
            seam_report("pkg/src/b.rs", "need seam in b", ""),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(&task_a, Diff::new(), StatedTies::default());
    assert!(matches!(v, Verdict::SentBack { .. }), "{v:?}");

    // B's seam in A asks nothing of the plan: A already waits on B, so A reads the row once it resumes.
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            task_b.task,
            seam_report("pkg/src/a.rs", "need seam in a", ""),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(&task_b, Diff::new(), StatedTies::default());
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    let task_a = working_for_path(&host, "pkg/src/a.rs");
    let brief_a = host
        .carrying
        .brief(&story_ab.engine, &story_ab.repo, task_a.task)
        .unwrap()
        .to_string();
    assert!(
        brief_a.contains("need seam in a"),
        "waiting owner brief must carry sibling seam row:\n{brief_a}"
    );
    let v = host.hand(
        &task_a,
        story_ab.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// seam\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    let landed_rows = landed_row_texts(&story_ab);
    assert!(
        !landed_rows.iter().any(|row| row.contains("need seam in a")),
        "resolved sibling seam row must be cleared before land: {landed_rows:?}"
    );
}

fn verify_transitive_seam_to_a_waiting_owner() {
    // Sub-case B: A asks B, B asks C, then C asks A, which waits on C through B.
    let design_abc = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story_abc = Story::with_target(
        &[("design/project.fair".to_owned(), design_abc.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story_abc);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_b = working_for_path(&host, "pkg/src/b.rs");

    // A -> B (parking A frees a seat so C starts).
    let (next, _) = host
        .carrying
        .mover()
        .reported(t_a.task, seam_report("pkg/src/b.rs", "need seam in b", ""))
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&t_a, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // B -> C
    let (next, _) = host
        .carrying
        .mover()
        .reported(t_b.task, seam_report("pkg/src/c.rs", "need seam in c", ""))
        .unwrap();
    host.go(next);
    assert!(matches!(
        host.hand(&t_b, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // C's seam in A would close A -> B -> C -> A: A waits on C through B, so C holds and A reads the row when its turn comes.
    let t_c = working_for_path(&host, "pkg/src/c.rs");
    let (next, _) = host
        .carrying
        .mover()
        .reported(t_c.task, seam_report("pkg/src/a.rs", "need seam in a", ""))
        .unwrap();
    host.go(next);
    let v = host.hand(&t_c, Diff::new(), StatedTies::default());
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    for file in ["pkg/src/b.rs", "pkg/src/a.rs"] {
        let task = working_for_path(&host, file);
        if file == "pkg/src/a.rs" {
            let brief_a = host
                .carrying
                .brief(&story_abc.engine, &story_abc.repo, task.task)
                .unwrap()
                .to_string();
            assert!(
                brief_a.contains("need seam in a"),
                "transitively waiting owner brief must carry sibling seam row:\n{brief_a}"
            );
        }
        let v = host.hand(
            &task,
            story_abc.writing(file.parse().unwrap(), "// seam\n"),
            StatedTies::default(),
        );
        assert!(matches!(v, Verdict::Holds { .. }), "{file}: {v:?}");
    }
    let landed_rows = landed_row_texts(&story_abc);
    assert!(
        !landed_rows.iter().any(|row| row.contains("need seam in a")),
        "resolved transitive sibling seam row must be cleared before land: {landed_rows:?}"
    );
}

/// A seam asked of a tile that already waits on the asker, directly or through tasks between, blocks nothing: the asker's result holds, and the owner reads the row when its turn comes.
#[test]
fn a_seam_asked_of_a_tile_that_waits_on_the_asker_blocks_nothing_and_its_row_reaches_the_owner() {
    verify_direct_seam_to_a_waiting_owner();
    verify_transitive_seam_to_a_waiting_owner();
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
    let code = (run.command().get_current_dir()).map(|crate_dir| crate_dir.join("src/code.rs"));
    let edited = code
        .and_then(|path| fair_os::Disk::read::<fair_form::Whole>(&path).ok())
        .and_then(|read| read.present().ok().flatten())
        .is_some_and(|whole| whole.0.contains("pub(crate) enum LinkShape"));
    if edited {
        return ended(0, "");
    }
    ended(
        101,
        "error[E0603]: enum `LinkShape` is private\n --> src/ties.rs:21:11\n  |\n21 | use code::LinkShape;\n  |           ^^^^^^^^^ private enum\n\nerror[E0423]: cannot initialize a tuple struct which contains private fields\n   --> src/table.rs:296:19\n    |\n296 |             link: Link(shape),\n    |                   ^^^^\n\nerror: could not compile `pkg` (lib) due to 2 previous errors\n",
    )
}

/// A story over the crate `modules` lay out, each module's skeleton reading the modules named beside it, whose bodies tiles hold `room` files each and whose compile check is [`replayed_compile`].
fn compiled_tiles_story(modules: &[(&str, &[&str])], room: usize) -> Story {
    let mut files = vec![
        (
            "design/project.fair".to_owned(),
            std::iter::once("# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\n".to_owned())
                .chain((modules.iter()).map(|(module, _)| format!("enum {module} = one\n")))
                .collect(),
        ),
        (
            "pkg/Cargo.toml".to_owned(),
            "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".to_owned(),
        ),
    ];
    for (module, reads) in modules {
        let text = (reads.iter())
            .map(|read| format!("// depends: {read}"))
            .collect::<Vec<_>>()
            .join("\n");
        files.push((format!("pkg/src/{module}.rs"), text));
    }
    Story::with_target_script(
        &files,
        Box::new(seam_target::CompiledTilesSeamTarget { room }),
        note::ShapeReads::default(),
        note::Heard::default(),
        replayed_compile,
    )
}

/// Hands back each working task's result until none works, each writing `// done` over the first file of its grant but `code.rs`; each holds.
fn finish_compiled_tiles(story: &Story, host: &mut Host<'_>) {
    while let Some(start) = host.working.values().next().cloned() {
        let (grant, _) = task_grant(host, start.task);
        let file = (grant.iter())
            .filter_map(fair_base::RepoEntry::as_file)
            .find(|path| path.as_str() != "pkg/src/code.rs")
            .unwrap_or_else(|| panic!("{} writes a file: {grant:?}", start.task))
            .clone();
        let verdict = host.hand(
            &start,
            story.writing(file, "// done\n"),
            StatedTies::default(),
        );
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
}

/// A replay of a bodies job whose reader needed an edit in a file of the owner's tile, which waits on the reader. Its plan cut the crate into two tiles whose files read each other's types, so the tile of `code.rs` waits on the tile of `table.rs`; that reader files a `concrete edit needed` finding on `code.rs` and hands back files that compile only once `code.rs` makes `Link`'s shape crate-visible. The reader parks on its kept edits, a task of the owner's tile writes `code.rs` ahead of it with the finding in its brief, the reader then lands, and the change lands.
#[test]
fn a_reader_whose_check_needs_an_edit_in_a_waiting_owners_file_gets_it_within_the_change() {
    let story = compiled_tiles_story(&REPLAYED_MODULES, 8);
    let mut host = Host::start(&story);
    let owner = reader_lands_after_the_owners_edit(&story, &mut host);
    let (grant, _) = task_grant(&host, owner);
    assert!(
        (grant.iter()).any(|entry| entry
            .as_file()
            .is_some_and(|p| p.as_str() == "pkg/src/at.rs")),
        "the task ahead is of the owner's tile: {grant:?}"
    );
    finish_compiled_tiles(&story, &mut host);
    assert!(host.change().is_none(), "the change lands: {:?}", host.said);
}

/// A waiting owner task that holds only the file a reader asks an edit of runs ahead of the reader whole, and no task is added.
#[test]
fn a_waiting_owner_task_that_holds_only_the_asked_file_runs_ahead_of_the_reader_whole() {
    let story = compiled_tiles_story(
        &[
            ("code", &["table"]),
            ("table", &["code"]),
            ("ties", &["table"]),
        ],
        1,
    );
    let mut host = Host::start(&story);
    let tasks = host.carrying.state.tasks.len();
    reader_lands_after_the_owners_edit(&story, &mut host);
    assert_eq!(host.carrying.state.tasks.len(), tasks, "no task is added");
    finish_compiled_tiles(&story, &mut host);
    assert!(host.change().is_none(), "the change lands: {:?}", host.said);
}

/// The reader of `table.rs` files the replayed finding on `code.rs`, whose owner waits on it, and hands back what it may write of `table.rs` and `ties.rs`, which compile only once `code.rs` makes `Link`'s shape crate-visible: it parks on its kept edits, a task that writes `code.rs` runs ahead of it with the finding in its brief, and the reader then lands on its kept edits. Gives the task that ran ahead.
fn reader_lands_after_the_owners_edit(story: &Story, host: &mut Host<'_>) -> TaskId {
    let reader = working_for_path(host, "pkg/src/table.rs");
    assert_eq!(
        (host.working.keys().copied().collect::<Vec<_>>()),
        [reader.task],
        "the owner's tile waits on the reader's"
    );
    let (grant, _) = task_grant(host, reader.task);
    let grants = |path: &str| {
        (grant.iter()).any(|entry| entry.as_file().is_some_and(|p| p.as_str() == path))
    };
    assert!(
        !grants("pkg/src/code.rs"),
        "the reader may not write the owner's file: {grant:?}"
    );

    report_seam_for(
        host,
        reader.task,
        "pkg/src/code.rs",
        REPLAYED_FINDING,
        REPLAYED_SUGGESTED,
        &["pkg/src/code.rs"],
    );
    let mut wrote = Diff::new();
    for (path, text) in [
        (
            "pkg/src/table.rs",
            "// depends: ties\nuse super::code::{Link, LinkShape};\n",
        ),
        (
            "pkg/src/ties.rs",
            "// depends: table\nuse code::LinkShape;\n",
        ),
    ] {
        if grants(path) {
            wrote.extend(story.writing(path.parse().unwrap(), text));
        }
    }
    let first = host.hand(&reader, wrote, StatedTies::default());
    let owner = (host.working.values())
        .find(|start| start.task != reader.task)
        .cloned()
        .unwrap_or_else(|| {
            panic!("the owner's tile waits while the reader is sent back with the same input: {first:?}")
        });
    let (owner_grant, _) = task_grant(host, owner.task);
    assert!(
        (owner_grant.iter()).any(|entry| entry
            .as_file()
            .is_some_and(|p| p.as_str() == "pkg/src/code.rs")),
        "a task of the owner's tile writes the owner's file: {owner_grant:?}"
    );
    let brief = (host.carrying)
        .brief(&story.engine, &story.repo, owner.task)
        .unwrap()
        .to_string();
    assert!(
        brief.contains("pub struct Link(pub(crate) LinkShape);"),
        "the owner's brief carries the edit the reader asked for:\n{brief}"
    );

    let edited = host.hand(
        &owner,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/code.rs"),
            "pub(crate) enum LinkShape {}\npub struct Link(pub(crate) LinkShape);\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(edited, Verdict::Holds { .. }), "{edited:?}");

    let resumed = working_for_path(host, "pkg/src/table.rs");
    assert_eq!(resumed.task, reader.task, "the reader resumes");
    assert!(resumed.kept, "the reader resumes on its kept edits");
    let landed = host.hand(&resumed, Diff::new(), StatedTies::default());
    assert!(
        matches!(landed, Verdict::Holds { .. }),
        "the reader's kept edits compile once the owner's edit landed: {landed:?}"
    );
    owner.task
}

#[test]
fn a_task_parked_again_with_nothing_new_still_holds_its_kept_edits() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let (owned, own) = (
        fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
        fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
    );
    let mine = "// the requester's edit\n";
    let answers = working_for_path(&host, owned.as_str());
    let v = host.hand(
        &answers,
        story.writing(owned.clone(), "// round 0\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    // The first hand-back writes the edit, the second changes nothing over it; each asks a seam.
    let mut held = Vec::new();
    for (round, diff) in [(1, story.writing(own.clone(), mine)), (2, Diff::new())] {
        let req = working_for_path(&host, own.as_str());
        assert_eq!(req.kept, round == 2, "round {round} starts from kept edits");
        report_seam(
            &mut host,
            req.task,
            owned.as_str(),
            &format!("need seam round {round}"),
            "",
        );
        let v = host.hand(&req, diff, StatedTies::default());
        assert!(matches!(v, Verdict::SentBack { .. }), "{v:?}");
        let run = host.carrying.state.tasks.get(req.task).unwrap();
        assert!(
            matches!(run.state(), crate::task::TaskState::Waiting),
            "round {round} parks the requester: {:?}",
            run.state()
        );

        let answers = working_for_path(&host, owned.as_str());
        let v = host.hand(
            &answers,
            story.writing(owned.clone(), &format!("// round {round}\n")),
            StatedTies::default(),
        );
        assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
        let resumed = working_for_path(&host, own.as_str());
        assert_eq!(resumed.task, req.task);
        let tree = story.repo.at(&resumed.input).unwrap();
        held.push((round, resumed.kept, read_text(&tree, &own)));
    }
    assert_eq!(
        held,
        [
            (1, true, Some(mine.to_owned())),
            (2, true, Some(mine.to_owned())),
        ],
        "each round's (round, resumed from kept edits, its file)"
    );
}

/// Retries the one stuck task of `host` from its saved edits: whether its next worker starts from kept edits, and the summary it starts with.
fn retried_from_saved_edits(host: &mut Host<'_>, story: &Story) -> (bool, Option<String>) {
    let (change, task) = (host.asked.iter())
        .find_map(|decision| match decision {
            Decision::Stuck { change, task, .. } => Some((*change, *task)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the task is stuck: {:?}", host.asked));
    let retry = Decided::Retry {
        change,
        task,
        model: None,
    };
    let next = (host.carrying.mover())
        .decided(retry, fair_base::Speaker::Person)
        .unwrap();
    host.go(next);
    let start = host.working("summary");
    assert_eq!(start.task, task);
    (start.kept, story.text_from(&start, &Story::notes(&SUMMARY)))
}

#[test]
fn a_handed_result_whose_check_the_machine_loses_twice_is_kept_for_a_retry() {
    let project =
        format!("{PROJECT}deliver.check notes_check {{ program = \"check-notes\", args = [] }}\n");
    let story = Story::new(&[("design/project.fair".to_owned(), project)], Vec::new());
    let mut host = Host::start(&story);
    let start = host.working("summary");
    assert!(!start.kept);
    host.held_checks = Some(Vec::new());
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let next = host.handed(&start, written, StatedTies::default());
    host.go(next);
    for _ in 0..=crate::CHECK_RETRIES {
        let asked = host.held_checks.replace(Vec::new()).unwrap();
        let [checking] = &asked[..] else {
            panic!("the engine asks for one check: {asked:?}");
        };
        for ask in checking.asks() {
            let next = (host.carrying.mover()).checked(checking.evidence().clone(), ask.lost());
            host.go(next);
        }
    }
    assert_eq!(stuck_said(&host), 1, "{:?}", host.said);
    assert_eq!(
        retried_from_saved_edits(&mut host, &story),
        (true, Some("Two colors.\n".to_owned())),
        "(the next worker starts from kept edits, its summary)"
    );
}

#[test]
fn a_handed_result_whose_judge_read_fails_twice_is_kept_for_a_retry() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let start = host.working("summary");
    assert!(!start.kept);
    for found in [StateFoundKind::NoTask, StateFoundKind::NoChange] {
        host.failing.push_back(machine_fault(found));
    }
    let written = story.writing(Story::notes(&SUMMARY), "Two colors.\n");
    let next = host.handed(&start, written, StatedTies::default());
    host.go(next);
    assert_eq!(stuck_said(&host), 1, "{:?}", host.said);
    assert_eq!(
        retried_from_saved_edits(&mut host, &story),
        (true, Some("Two colors.\n".to_owned())),
        "(the next worker starts from kept edits, its summary)"
    );
}

#[test]
fn a_chosen_review_of_a_running_change_leaves_the_next_range_where_it_was() {
    let story = Story::new(&notes(2, Some(("color\n", "Colors.\n"))), Vec::new());
    let mut host = Host::start(&story);
    host.work("Colors.\n");
    let tip = host.carrying.slot().tip().unwrap().clone();

    // A second change runs, with one of its two results accepted.
    let mut project = story
        .text(
            &story.head(),
            &fair_base::fixed!(RepoPath, "design/project.fair"),
        )
        .unwrap();
    project.push_str("enum shade = light | dark\n");
    host.follow(&[("design/project.fair", Some(&project))], "Add shade");
    let first = host.working.values().next().unwrap().clone();
    let file = story.file_of(&host.stage(first.task));
    let verdict = host.hand(
        &first,
        story.writing(file, "Shaded.\n"),
        StatedTies::default(),
    );
    assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");

    let ask = |host: &Host<'_>, start: &crate::ReviewStart| {
        let slot = host.carrying.slot();
        assert!(slot.change().is_some(), "the change still runs");
        let target = crate::ReviewTarget::now(&slot).unwrap();
        (slot.reviews())
            .ask(&story.repo, target, start, 42)
            .unwrap()
    };
    // No review has read the job yet, so the next range reads all of it.
    let before = ask(&host, &crate::ReviewStart::Next);
    assert!(
        matches!(before, crate::ReviewAsked::Launch(_)),
        "{before:?}"
    );

    // A chosen review reads the running change alone, from the landed tip.
    let from_tip = crate::ReviewStart::Chosen(Some(tip));
    let crate::ReviewAsked::Launch(chosen) = ask(&host, &from_tip) else {
        panic!("the accepted result leaves a range to read");
    };
    let (review, next) = host.carrying.mover().begin_review(chosen);
    host.go(next);
    let review = review.unwrap();
    assert_eq!(
        (host.carrying.slot().reviews().running()).map(|run| run.id),
        Some(review)
    );
    let next = (host.carrying.mover())
        .review_ended(review, Some(crate::ReviewEnd::default()))
        .unwrap();
    host.go(next);

    assert_eq!(ask(&host, &crate::ReviewStart::Next), before);
}

#[test]
fn a_reader_refused_room_opens_once_the_review_ends() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    let tip = host.carrying.slot().tip().unwrap().clone();
    host.carrying.live.room = Some(Room::Background { cap: 1 });
    let asked = (host.carrying.slot().reviews())
        .ask(
            &story.repo,
            crate::ReviewTarget::chosen(tip),
            &crate::ReviewStart::Next,
            42,
        )
        .unwrap();
    let crate::ReviewAsked::Launch(ask) = asked else {
        panic!("{asked:?}")
    };
    let (id, next) = host.carrying.mover().begin_review(ask);
    host.go(next);
    assert!(host.carrying.slot().reviews().running().is_some());
    let updated = format!("{PROJECT}enum shade = light | dark\n");
    host.edit(&[("design/project.fair", Some(&updated))], "Add shade");
    assert!(
        host.carrying.slot().reading(),
        "the span waits for its reader"
    );
    assert!(host.reader.is_none(), "the room is full");
    let next = (host.carrying.mover())
        .review_ended(id.unwrap(), Some(crate::ReviewEnd::default()))
        .unwrap();
    host.go(next);
    assert!(host.carrying.slot().reviews().running().is_none());
    assert!(
        host.reader.is_some(),
        "the reader opens once the room frees"
    );
}

#[test]
fn a_run_whose_input_git_lost_is_owed_again() {
    let story = Story::new(&notes(2, Some(("color\n", "Colors.\n"))), Vec::new());
    let mut host = Host::start(&story);
    let file: RepoPath = "notes0/summary.txt".parse().unwrap();
    host.work("Colors.\n");
    assert!(host.change().is_none());
    let (id, next) = (host.carrying.mover()).run(crate::Rerun::of_paths(
        vec![file],
        crate::RunNote::FindingsMoved,
    ));
    host.go(next);
    assert!(
        host.carrying.slot().began_from(id).is_some(),
        "the run began: {:?}",
        host.said
    );
    let input = match &*host.carrying.state.slot {
        crate::slot::Slot::Running(change) => change.input.id().to_string(),
        _ => panic!("runs"),
    };
    let saved: BTreeMap<_, _> = (host.carrying.parts().into_iter())
        .map(|part| (part.key(), part.value()))
        .collect();
    let line = serde_json::to_string(&saved)
        .unwrap()
        .replace(&input, &"f".repeat(input.len()));
    let fair_form::Json(parts) =
        fair_form::Json::<SavedParts>::read_bytes(line.as_bytes()).unwrap();
    let mut read = SavedCarrying::default();
    read.apply(parts, &[]);
    let carrying = read.restore(&story.engine, &story.repo).unwrap();
    let host = Host::on(&story, carrying, &story.head());
    assert!(host.said.iter().any(|said| matches!(said, Said::Lost(_))));
    assert!(
        host.change().is_some(),
        "the call's run is owed again: {:?}",
        host.said
    );
}

#[test]
fn a_change_whose_land_runs_is_not_set_aside() {
    let story = Story::new(&notes(2, Some(("color\n", "Colors.\n"))), Vec::new());
    let mut host = Host::start(&story);
    host.work("Colors.\n");
    let mut project = story
        .text(
            &story.head(),
            &fair_base::fixed!(RepoPath, "design/project.fair"),
        )
        .unwrap();
    project.push_str("enum shade = light | dark\n");
    host.follow(&[("design/project.fair", Some(&project))], "Add shade");
    let next = host.carrying.mover().seen(Head::Off);
    host.go(next);
    let starts: Vec<_> = host.working.values().cloned().collect();
    assert_eq!(starts.len(), 2);
    let mut files = Vec::new();
    for start in &starts {
        let stage = host.stage(start.task);
        let file = story.file_of(&stage);
        files.push(file.to_string());
        let text = if files.len() == 1 {
            "Colors.\n"
        } else {
            "Shaded.\n"
        };
        let verdict = host.hand(start, story.writing(file, text), StatedTies::default());
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
    while let Some(start) = host.working.values().next().cloned() {
        let stage = host.stage(start.task);
        let file = story.file_of(&stage);
        host.hand(
            &start,
            story.writing(file, "Shaded.\n"),
            StatedTies::default(),
        );
    }
    let change = host.change().expect("done, and HEAD is off the branch");
    let head = story.edit(&[(files[0].as_str(), Some("By hand.\n"))], "Words by hand");
    let next = host.carrying.mover().seen(Head::On(head));
    let (actions, _) = next.into_parts();
    let copy = host.carrying.clone();
    let mut build = None;
    let mut under = None;
    for action in actions {
        if let Action::Read(read) = action {
            let kind = read.kind();
            let out = read.run(&copy, &story.engine, &story.repo, &story.checks);
            if kind == ReadKind::UNDER {
                under = Some(out);
            } else if kind == ReadKind::BUILD {
                build = Some(out);
            }
        }
    }
    let (Some(build), Some(under)) = (build, under) else {
        panic!("both reads are asked at once")
    };
    let next = host.carrying.mover().took(build);
    assert!(
        host.carrying.state.lands.lands_change(),
        "the land began: {next:?}"
    );
    let (_, said) = host.carrying.mover().took(under).into_parts();
    assert_eq!(
        host.change(),
        Some(change),
        "a landing change stays: {said:?}"
    );
}

/// In the person's own session, a later change whose last tile keeps the only seat still starts its first task.
#[test]
fn a_session_of_one_seat_starts_the_next_change() {
    let story = nested_drafts_story();
    let mut host = start_with_cap(&story, 1);
    host.carrying.live.room = Some(Room::Here { cap: 1 });
    let mut handed = 0;
    while let Some(start) = host.working.values().next().cloned() {
        handed += 1;
        assert!(handed < 9, "{:?}", host.said);
        let (grant, _) = task_grant(&host, start.task);
        let own: RepoPath = [
            "out/summary.txt",
            "out/mid/summary.txt",
            "out/mid/leaf/summary.txt",
        ]
        .into_iter()
        .map(|path| path.parse::<RepoPath>().unwrap())
        .find(|path| grant.iter().any(|entry| entry.covers(path)))
        .unwrap();
        let verdict = host.hand(&start, story.writing(own, "one\n"), StatedTies::default());
        assert!(matches!(verdict, Verdict::Holds { .. }), "{verdict:?}");
    }
    host.edit(
        &[
            ("design/d0/d0.fair", Some("# fair\nvia deliver.draft { path = \"../out\" }\nenum a = x | y | z\n")),
            ("design/d1/d1.fair", Some("# fair\nvia deliver.draft { path = \"../out/mid\" }\nenum b = x | y | z\n")),
            ("design/d2/d2.fair", Some("# fair\nvia deliver.draft { path = \"../out/mid/leaf\" }\nenum c = x | y | z\n")),
        ],
        "Add a value",
    );
    if host.reader.is_some() {
        host.read();
    }
    for _ in 0..3 {
        host.seen();
    }
    assert!(
        !host.working.is_empty(),
        "a task works in the second change"
    );
}

#[test]
fn an_answer_that_unsettles_the_tip_drops_the_settle_commit_owed_before_it() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    let tip = host.carrying.slot().tip().unwrap().clone();
    let path = Story::notes(&SUMMARY);

    // The settle's checks passed and its commit is owed, beside an output that departs.
    host.carrying
        .owe_own(crate::job::BuildOf::settle(tip, Vec::new()));
    let state = &mut host.carrying.state;
    (state.work.edit(&mut state.clock).departs).insert(path.clone(), fair_base::said!("departs"));
    let next = (host.carrying.mover())
        .decided(Decided::FollowAgain { path }, fair_base::Speaker::Person)
        .unwrap();

    assert_eq!(host.carrying.state.lands.owed, []);
    let (actions, _) = next.into_parts();
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Read(read) if read.kind() == ReadKind::BUILD)),
        "{actions:?}"
    );
}

#[test]
fn a_build_read_before_a_finish_lands_nothing_after_it() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    host.work("Two colors.\n");
    let change = host.began()[0];
    let next = host.carrying.mover().owe(Owe::Undo(change)).unwrap();
    let (actions, _) = next.into_parts();
    let read = (actions.into_iter())
        .find_map(|action| match action {
            Action::Read(read) if read.kind() == ReadKind::BUILD => Some(read),
            _ => None,
        })
        .expect("the undo is built");
    let copy = host.carrying.clone();
    let readout = read.run(&copy, &story.engine, &story.repo, &story.checks);

    let _ = host.carrying.mover().finish().unwrap();
    let (actions, _) = host.carrying.mover().took(readout).into_parts();
    assert!(
        !(actions.iter()).any(|action| matches!(action, Action::Land(_))),
        "{actions:?}"
    );
}

#[test]
fn a_build_that_changes_nothing_leaves_a_refused_land_refused() {
    let story = Story::one(Vec::new());
    let mut host = Host::start(&story);
    let input = host.working.values().next().unwrap().input.clone();
    let head = story.head();
    let state = &mut host.carrying.state;
    let refused = crate::job::Flight::RefusedAt {
        at: head.clone(),
        kind: Some(crate::JobCommit(JobCommit::Rows)),
        paths: vec![Story::notes(&SUMMARY)],
        facts: None,
    };
    state.lands.edit(&mut state.clock).flight = refused.clone();

    let unchanged = crate::job::Built {
        commit: input,
        onto: head,
        unchanged: true,
        leaving: crate::job::Leaving::Ids,
        opened: Vec::new(),
        closed: Vec::new(),
        owed: None,
    };
    host.carrying.begin_land(&mut Next::default(), unchanged);
    assert_eq!(host.carrying.state.lands.flight, refused);
}

#[test]
fn cross_tile_reblock_cap_bounds_negotiation() {
    assert_eq!(crate::task::UPSTREAM_BLOCKS, 6);
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // Owner settles first so every round cleanly re-opens owner and resumes requester.
    let owner0 = working_for_path(&host, "pkg/src/a.rs");
    let v = host.hand(
        &owner0,
        story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// round 0\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    // 6 allowed negotiation rounds (1..=UPSTREAM_BLOCKS).
    for round in 1..=crate::task::UPSTREAM_BLOCKS {
        let req = working_for_path(&host, "pkg/src/b.rs");
        let (next, _) = host
            .carrying
            .mover()
            .reported(
                req.task,
                seam_report("pkg/src/a.rs", &format!("need seam round {round}"), ""),
            )
            .unwrap();
        host.go(next);
        let v = host.hand(&req, Diff::new(), StatedTies::default());
        assert!(
            matches!(v, Verdict::SentBack { .. }),
            "round {round} should park requester, got {v:?}"
        );

        let owner = working_for_path(&host, "pkg/src/a.rs");
        let v = host.hand(
            &owner,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
                &format!("// round {round}\n"),
            ),
            StatedTies::default(),
        );
        assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    }

    // 7th seam request exceeds UPSTREAM_BLOCKS = 6 and escalates cleanly to Verdict::Stuck.
    let req_final = working_for_path(&host, "pkg/src/b.rs");
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            req_final.task,
            seam_report("pkg/src/a.rs", "need seam round 7", ""),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(&req_final, Diff::new(), StatedTies::default());
    match &v {
        Verdict::Stuck { refused } => {
            let joined: String = refused
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains("`pkg/src/a.rs` are still open after 6 rounds")
                    && joined.contains("The design decides which side changes")
                    && joined.contains("need seam round 7"),
                "expected cap diagnostic, got: {joined}"
            );
        }
        other => panic!("expected Verdict::Stuck after exceeding UPSTREAM_BLOCKS=6, got {other:?}"),
    }
}

#[test]
fn cross_tile_settled_owner_structural_cycle_sticks_with_zero_orphans() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let owner = working_for_path(&host, "pkg/src/a.rs");
    let req = working_for_path(&host, "pkg/src/b.rs");

    // Owner writes a file that structurally depends on requester's file (`// depends: b`) and settles.
    let v = host.hand(
        &owner,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() {}\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert!(matches!(
        host.carrying.state.tasks.state(owner.task),
        Some(crate::task::TaskState::Accepted)
    ));
    let tasks_before = host.carrying.state.tasks.len();

    // Requester now requests a seam on the already-settled owner; waking owner would structurally
    // wait on requester (`owner -> req` via Token::Content), closing a cycle BEFORE any grow.
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            req.task,
            seam_report("pkg/src/a.rs", "need seam on settled owner a", ""),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(&req, Diff::new(), StatedTies::default());
    match &v {
        Verdict::Stuck { refused } => {
            let joined: String = refused
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains("dependency cycle") && joined.contains(&req.task.to_string()),
                "expected structural cycle diagnostic naming requester, got: {joined}"
            );
        }
        other => panic!("expected Verdict::Stuck on settled-owner structural cycle, got {other:?}"),
    }
    assert_eq!(
        host.carrying.state.tasks.len(),
        tasks_before,
        "pre-checked structural cycle must leave zero orphaned newly-minted tasks in the plan"
    );
    assert_eq!(
        host.carrying.state.tasks.get(req.task).unwrap().reblocks(),
        0,
        "pre-checked structural cycle must not increment requester reblocks"
    );
}

#[test]
fn cross_tile_settled_owner_structural_cycle_with_passing_edits_lands_first_and_wakes_owner_after()
{
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let owner = working_for_path(&host, "pkg/src/a.rs");
    let req = working_for_path(&host, "pkg/src/b.rs");

    // Owner writes a file that structurally depends on requester's file (`// depends: b`) and settles.
    let v = host.hand(
        &owner,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() {}\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    // Requester lands real passing edits exporting a seam AND files a follow-up finding for the
    // structurally downstream owner (`pkg/src/a.rs`). Because requester passes cleanly, it must
    // land first (no cycle deadlock) and wake owner afterward so owner sees the landed export.
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            req.task,
            seam_report(
                "pkg/src/a.rs",
                "helper is now pub(super) in src/b.rs; drop workaround in src/a.rs",
                "call super::b::helper()",
            ),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(
        &req,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub(super) fn helper() -> usize { 1 }\n",
        ),
        StatedTies::default(),
    );
    assert!(
        matches!(v, Verdict::Holds { .. }),
        "passing requester with follow-up note on structurally downstream owner must land first, got {v:?}"
    );

    let owner_after = working_for_path(&host, "pkg/src/a.rs");
    assert_ne!(owner_after.task, owner.task);
    let after_tree = story.repo.at(&owner_after.input).unwrap();
    assert_eq!(
        read_text(&after_tree, &fair_base::fixed!(RepoPath, "pkg/src/b.rs")).as_deref(),
        Some("pub(super) fn helper() -> usize { 1 }\n"),
        "woken owner must see requester's landed export"
    );
    let brief = host
        .carrying
        .brief(&story.engine, &story.repo, owner_after.task)
        .unwrap()
        .to_string();
    assert!(
        brief.contains("helper is now pub(super) in src/b.rs"),
        "woken owner brief must include requester's follow-up finding:\n{brief}"
    );

    let v = host.hand(
        &owner_after,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() -> usize { super::b::helper() }\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert!(host.change().is_none());
    let landed_rows = landed_row_texts(&story);
    assert!(
        landed_rows.is_empty(),
        "resolved deferred-cycle sibling seam row must not leak into landed findings: {landed_rows:?}"
    );
}

#[test]
fn consumed_sibling_seam_row_waits_for_all_open_same_stage_owners() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_b = working_for_path(&host, "pkg/src/b.rs");
    let t_c = working_for_path(&host, "pkg/src/c.rs");

    // Both `a` and `b` park waiting on `c`.
    for (task, msg) in [
        (&t_a, "a needs helper in pkg/src/c.rs"),
        (&t_b, "b needs helper in pkg/src/c.rs"),
    ] {
        report_seam(&mut host, task.task, "pkg/src/c.rs", msg, "");
        assert!(matches!(
            host.hand(task, Diff::new(), StatedTies::default()),
            Verdict::SentBack { .. }
        ));
    }

    // `c` reports one seam row citing BOTH waiting siblings `pkg/src/a.rs` and `pkg/src/b.rs`.
    let shared_msg = "use new helper in pkg/src/a.rs and pkg/src/b.rs";
    report_seam_for(
        &mut host,
        t_c.task,
        "pkg/src/a.rs",
        shared_msg,
        "Update pkg/src/a.rs and pkg/src/b.rs",
        &["pkg/src/b.rs"],
    );
    assert!(matches!(
        host.hand(
            &t_c,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/c.rs"),
                "pub(super) fn helper() {}\n"
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let resumed_a = working_for_path(&host, "pkg/src/a.rs");
    let resumed_b = working_for_path(&host, "pkg/src/b.rs");
    for task in [resumed_a.task, resumed_b.task] {
        let brief = host
            .carrying
            .brief(&story.engine, &story.repo, task)
            .unwrap()
            .to_string();
        assert!(brief.contains(shared_msg), "{brief}");
    }

    // Accepting `a` while `b` is still open must retain `c`'s row for `b`.
    assert!(matches!(
        host.hand(
            &resumed_a,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
                "// updated a\n"
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(
        host.carrying
            .state
            .tasks
            .reported_rows()
            .any(|(reporter, row)| reporter == t_c.task
                && fair_base::Plainly(row.text())
                    .to_string()
                    .contains(shared_msg)),
        "row must remain while second same-stage owner is still open"
    );
    let brief_b_after_a = host
        .carrying
        .brief(&story.engine, &story.repo, resumed_b.task)
        .unwrap()
        .to_string();
    assert!(brief_b_after_a.contains(shared_msg), "{brief_b_after_a}");

    // Accepting `b` clears the row completely so nothing leaks into opened findings.
    assert!(matches!(
        host.hand(
            &resumed_b,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
                "// updated b\n"
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    let landed_rows = landed_row_texts(&story);
    assert!(
        landed_rows.is_empty(),
        "row must be cleared before land once all same-stage owners accept: {landed_rows:?}"
    );
}

#[test]
fn open_reporter_seam_row_is_not_dropped_when_parallel_sibling_accepts_first() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum c = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_c = working_for_path(&host, "pkg/src/c.rs");

    // `c` reports a seam citing `pkg/src/a.rs` while `c` is still working.
    let seam_msg = "expose pub(super) fn needed_by_c in pkg/src/a.rs";
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            t_c.task,
            seam_report("pkg/src/a.rs", seam_msg, "pub(super) fn needed_by_c() {}"),
        )
        .unwrap();
    host.go(next);

    // Parallel sibling `a` accepts work built from its pre-report brief. That accept must NOT clear
    // `c`'s unjudged seam row.
    assert!(matches!(
        host.hand(
            &t_a,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// pre-seam\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(
        host.carrying
            .state
            .tasks
            .reported_rows()
            .any(|(reporter, row)| reporter == t_c.task
                && fair_base::Plainly(row.text())
                    .to_string()
                    .contains(seam_msg)),
        "open reporter's seam row must survive parallel sibling accept"
    );

    // When `c` submits, `sibling_seam_block` still sees the row, parks `c`, and wakes a fresh `a`.
    assert!(matches!(
        host.hand(
            &t_c,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/c.rs"), "// partial\n"),
            StatedTies::default(),
        ),
        Verdict::SentBack { .. }
    ));
    let woken_a = working_for_path(&host, "pkg/src/a.rs");
    assert_ne!(woken_a.task, t_a.task);
    let woken_brief = host
        .carrying
        .brief(&story.engine, &story.repo, woken_a.task)
        .unwrap()
        .to_string();
    assert!(woken_brief.contains(seam_msg), "{woken_brief}");

    assert!(matches!(
        host.hand(
            &woken_a,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
                "pub(super) fn needed_by_c() {}\n"
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let resumed_c = working_for_path(&host, "pkg/src/c.rs");
    assert_eq!(resumed_c.task, t_c.task);
    assert!(matches!(
        host.hand(
            &resumed_c,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/c.rs"),
                "pub fn c() { super::a::needed_by_c(); }\n"
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    assert_eq!(landed_row_texts(&story), Vec::<String>::new());
}

#[test]
fn same_place_mixed_then_pure_seam_reports_do_not_drop_mixed_row_on_accept() {
    let design_pkg =
        "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum c = two\n";
    let design_other = "# fair\nvia deliver.seam { path = \"../other\" }\nenum a = ext\n";
    let story = Story::with_target(
        &[
            ("design/project.fair".to_owned(), design_pkg.to_owned()),
            (
                "design/other/other.fair".to_owned(),
                design_other.to_owned(),
            ),
        ],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_c = working_for_path(&host, "pkg/src/c.rs");

    // `a` parks waiting on `c`.
    report_seam(&mut host, t_a.task, "pkg/src/c.rs", "need helper in c", "");
    assert!(matches!(
        host.hand(&t_a, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // `c` files a mixed row (citing external `other/src/other.a.rs`) and then a pure sibling row at
    // the SAME place (`pkg/src/a.rs`), sharing one RowId.
    let mixed_msg = "align pkg/src/a.rs with external other/src/other.a.rs";
    let pure_msg = "call super::c::helper() from pkg/src/a.rs";
    report_seam_for(
        &mut host,
        t_c.task,
        "pkg/src/a.rs",
        mixed_msg,
        "",
        &["other/src/other.a.rs"],
    );
    report_seam(&mut host, t_c.task, "pkg/src/a.rs", pure_msg, "");
    assert!(matches!(
        host.hand(
            &t_c,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/c.rs"),
                "pub(super) fn helper() {}\n"
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    // Finish `a` and `other/src/other.a.rs` so the change lands. The shared RowId must survive so
    // the mixed external finding still lands.
    let resumed_a = working_for_path(&host, "pkg/src/a.rs");
    assert!(matches!(
        host.hand(
            &resumed_a,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// a\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let other_a = working_for_path(&host, "other/src/other.a.rs");
    assert!(matches!(
        host.hand(
            &other_a,
            story.writing(
                fair_base::fixed!(RepoPath, "other/src/other.a.rs"),
                "// other\n"
            ),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    // The explicit external target wakes a follow-up because the first worker
    // was seated before either report. The sibling-only report must not hide it.
    let follow = working_for_path(&host, "other/src/other.a.rs");
    assert_ne!(follow.task, other_a.task);
    let brief = host
        .carrying
        .brief(&story.engine, &story.repo, follow.task)
        .unwrap()
        .to_string();
    assert!(
        brief.contains(mixed_msg) && !brief.contains(pure_msg),
        "{brief}"
    );
    assert!(matches!(
        host.hand(&follow, Diff::new(), StatedTies::default()),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        landed.iter().any(|text| text.contains(mixed_msg)),
        "shared RowId with mixed external report must still land: {landed:?}"
    );
}

#[test]
fn states_in_kept_sibling_seam_clears_pure_same_stage_row_and_retains_external_target() {
    let story = kept_sibling_story();
    let mut host = start_with_cap(&story, 6);
    let head = story.repo.at(&story.repo.head().unwrap()).unwrap();
    let pkg_deliv = head
        .design()
        .unwrap()
        .deliverables()
        .iter()
        .find(|d| d.entry().to_string().trim_end_matches('/') == "pkg")
        .unwrap()
        .key;
    let kept = |file: &str| -> RepoPath {
        format!(".fair/layers/{pkg_deliv}/skeleton/{file}")
            .parse()
            .unwrap()
    };
    let (kept_a, kept_b, kept_c) = (kept("src/a.rs"), kept("src/b.rs"), kept("src/c.rs"));

    let tile_ab = working_for_path(&host, kept_a.as_str());
    let tile_c = working_for_path(&host, kept_c.as_str());

    // `tile_ab` parks waiting on `tile_c`.
    report_seam_for(
        &mut host,
        tile_ab.task,
        ".",
        "Need crate root `src/c.rs` first.",
        "",
        &["pkg/src/c.rs"],
    );
    assert!(matches!(
        host.hand(&tile_ab, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // `tile_c` reports a pure same-stage sibling seam AND a mixed-target seam citing `other/src/a.rs`.
    let pure_msg = "Exact borrowed signatures for src/a.rs and src/b.rs.";
    let mixed_msg = "Align pkg/src/a.rs with external other/src/a.rs.";
    report_seam_for(
        &mut host,
        tile_c.task,
        "pkg/src/c.rs",
        pure_msg,
        "",
        &["pkg/src/a.rs", "pkg/src/b.rs"],
    );
    report_seam_for(
        &mut host,
        tile_c.task,
        "pkg/src/a.rs",
        mixed_msg,
        "",
        &["other/src/a.rs"],
    );
    assert!(matches!(
        host.hand(
            &tile_c,
            story.writing(kept_c, "pub mod a; pub mod b;\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let resumed_ab = working_for_path(&host, kept_a.as_str());
    let brief_ab = host
        .carrying
        .brief(&story.engine, &story.repo, resumed_ab.task)
        .unwrap()
        .to_string();
    assert!(
        brief_ab.contains(pure_msg) && brief_ab.contains(mixed_msg),
        "{brief_ab}"
    );

    // Accepting `tile_ab` clears the pure same-stage skeleton row and keeps the mixed external row.
    let mut ab_diff = story.writing(kept_a, "pub struct A;\n");
    ab_diff.extend(story.writing(kept_b, "pub struct B;\n"));
    assert!(matches!(
        host.hand(&resumed_ab, ab_diff, StatedTies::default()),
        Verdict::Holds { .. }
    ));
    let remaining: Vec<String> = host
        .carrying
        .state
        .tasks
        .reported_rows()
        .filter(|(reporter, _)| *reporter == tile_c.task)
        .map(|(_, row)| fair_base::Plainly(row.text()).to_string())
        .collect();
    assert!(
        !remaining.iter().any(|text| text.contains(pure_msg)),
        "pure states_in_kept sibling seam must be cleared on accept: {remaining:?}"
    );
    assert!(
        remaining.iter().any(|text| text.contains(mixed_msg)),
        "row also citing another deliverable must remain open: {remaining:?}"
    );

    // Downstream `bodies` must not see the cleared `skeleton` sibling seam row.
    let bodies_task = working_for_path(&host, "pkg/src/a.rs");
    let bodies_brief = host
        .carrying
        .brief(&story.engine, &story.repo, bodies_task.task)
        .unwrap()
        .to_string();
    assert!(
        !bodies_brief.contains(pure_msg),
        "downstream bodies brief must not receive cleared skeleton seam row:\n{bodies_brief}"
    );
}

#[test]
fn cross_tile_settled_owner_structural_cycle_with_failing_edits_sends_back_with_cycle_and_recovers()
{
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let owner = working_for_path(&host, "pkg/src/a.rs");
    let req = working_for_path(&host, "pkg/src/b.rs");

    let v = host.hand(
        &owner,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() {}\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    let tasks_before = host.carrying.state.tasks.len();

    let (next, _) = host
        .carrying
        .mover()
        .reported(
            req.task,
            seam_report("pkg/src/a.rs", "need seam on settled owner a", ""),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(
        &req,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "// reject-accept\npub(super) fn helper() -> usize { 1 }\n",
        ),
        StatedTies::default(),
    );
    match &v {
        Verdict::SentBack { refused } => {
            let joined: String = refused
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains("dependency cycle")
                    && joined.contains("fix the errors below")
                    && !joined.contains("resolve the mutual dependency manually")
                    && joined.contains("rejected by SeamLayer::accept"),
                "expected deferred-cycle send-back and accept refusal on failing cyclic edit, got: {joined}"
            );
        }
        other => panic!("expected Verdict::SentBack on failing cyclic edit, got {other:?}"),
    }
    assert_eq!(
        host.carrying.state.tasks.len(),
        tasks_before,
        "failing cyclic edit must leave zero orphaned tasks"
    );
    assert_eq!(
        host.carrying.state.tasks.get(req.task).unwrap().reblocks(),
        0,
        "failing cyclic edit must not increment reblocks"
    );
    assert!(
        matches!(
            host.carrying.state.tasks.state(req.task),
            Some(crate::task::TaskState::Working { .. })
        ),
        "failing cyclic edit must keep requester working for retry"
    );

    // Worker fixes the accept failure on the next turn; requester now lands first and wakes owner.
    let v = host.hand(
        &req,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub(super) fn helper() -> usize { 1 }\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    let owner_after = working_for_path(&host, "pkg/src/a.rs");
    assert_ne!(owner_after.task, owner.task);
}

#[test]
fn cross_tile_settled_owner_structural_cycle_relaunched_on_kept_edits_lands_and_wakes_owner() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let owner = working_for_path(&host, "pkg/src/a.rs");
    let req = working_for_path(&host, "pkg/src/b.rs");

    let v = host.hand(
        &owner,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() {}\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    // Requester saves its valid edit on `b.rs` into a kept commit as its session ends, then
    // reports the seam finding on settled owner `a.rs` and relaunches on `kept`.
    let input_tree = story.repo.at(&req.input).unwrap();
    let edited = crate::trees::moved(
        &input_tree,
        crate::trees::WrittenBy::Taken,
        &story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub(super) fn helper() -> usize { 1 }\n",
        ),
    )
    .unwrap();
    let kept_commit = story
        .repo
        .commit_of(
            &edited,
            &[&req.input],
            &fair_project::NewMessage::new("fair: kept edits"),
        )
        .unwrap();

    let (next, _) = host
        .carrying
        .mover()
        .reported(
            req.task,
            seam_report(
                "pkg/src/a.rs",
                "helper is now pub(super) in src/b.rs",
                "call super::b::helper()",
            ),
        )
        .unwrap();
    host.go(next);

    let next = host.carrying.mover().session_ended(
        TaskHolder::Seat(req.seat),
        SessionEnd::Ended {
            kept: Some(kept_commit),
            why: Some(fair_base::said!("seat dropped")),
        },
    );
    host.go(next);
    let change = host.change().unwrap();
    let next = host
        .carrying
        .mover()
        .decided(
            Decided::Retry {
                change,
                task: req.task,
                model: None,
            },
            fair_base::Speaker::Person,
        )
        .unwrap();
    host.go(next);
    let resumed = working_for_path(&host, "pkg/src/b.rs");
    assert_eq!(resumed.task, req.task);
    let resumed_tree = story.repo.at(&resumed.input).unwrap();
    assert_eq!(
        read_text(&resumed_tree, &fair_base::fixed!(RepoPath, "pkg/src/b.rs")).as_deref(),
        Some("pub(super) fn helper() -> usize { 1 }\n"),
        "the kept edits come back over the landing"
    );
    assert!(resumed.kept);

    // Resumed worker hands back `Diff::new()` because the kept commit already holds `b.rs`.
    // Because the built result over `base` is non-empty, it must land and wake owner afterward.
    let v = host.hand(&resumed, Diff::new(), StatedTies::default());
    assert!(
        matches!(v, Verdict::Holds { .. }),
        "relaunched requester handing Diff::new() over kept edits must land first, got {v:?}"
    );
    let owner_after = working_for_path(&host, "pkg/src/a.rs");
    assert_ne!(owner_after.task, owner.task);
    let after_tree = story.repo.at(&owner_after.input).unwrap();
    assert_eq!(
        read_text(&after_tree, &fair_base::fixed!(RepoPath, "pkg/src/b.rs")).as_deref(),
        Some("pub(super) fn helper() -> usize { 1 }\n")
    );
}

#[test]
fn same_deliverable_cross_layer_finding_routes_via_finding_growth_not_seam_block() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::CrossLayerTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);

    // Settle initial change so both layers (`up/a.rs` and `down/b.rs`) are clean.
    let up0 = working_for_path(&host, "pkg/up/a.rs");
    let down0 = working_for_path(&host, "pkg/down/b.rs");
    assert!(matches!(
        host.hand(
            &up0,
            story.writing(fair_base::fixed!(RepoPath, "pkg/up/a.rs"), "// up v0\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(matches!(
        host.hand(
            &down0,
            story.writing(fair_base::fixed!(RepoPath, "pkg/down/b.rs"), "// down v0\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());

    // Edit only `enum a` so ONLY the `upstream` layer (`pkg/up/a.rs`) wakes.
    let updated = design.replace("enum a = one", "enum a = one | two");
    host.follow(&[("design/project.fair", Some(&updated))], "Edit a only");
    let up1 = working_for_path(&host, "pkg/up/a.rs");
    assert_eq!(host.working.len(), 1);

    // Upstream emits CONCRETE_EDIT_NEEDED targeting a downstream layer file (`pkg/down/b.rs`) on
    // the SAME deliverable. Because they are different layers (`stage != own_tile.stage()`),
    // upstream must NOT be parked by sibling_seam_block; it must land and wake downstream via
    // normal finding_growth.
    let (next, _) = host
        .carrying
        .mover()
        .reported(
            up1.task,
            seam_report("pkg/down/b.rs", "update downstream b for new variant", ""),
        )
        .unwrap();
    host.go(next);
    let v = host.hand(
        &up1,
        story.writing(fair_base::fixed!(RepoPath, "pkg/up/a.rs"), "// up v1\n"),
        StatedTies::default(),
    );
    assert!(
        matches!(v, Verdict::Holds { .. }),
        "cross-layer finding on same deliverable must route via finding_growth and let upstream land, got {v:?}"
    );

    // Downstream layer tile wakes via finding_growth and settles cleanly.
    let down1 = working_for_path(&host, "pkg/down/b.rs");
    let v = host.hand(
        &down1,
        story.writing(fair_base::fixed!(RepoPath, "pkg/down/b.rs"), "// down v1\n"),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed
            .iter()
            .any(|text| text.contains("update downstream b for new variant")),
        "resolved cross-layer same-deliverable finding must be cleared before land: {landed:?}"
    );
}

#[test]
fn skeleton_own_path_finding_clears_when_downstream_bodies_accepts() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::OrderedSkeletonBodiesTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 6);
    let head = story.repo.at(&story.repo.head().unwrap()).unwrap();
    let pkg_deliv = head
        .design()
        .unwrap()
        .deliverables()
        .iter()
        .find(|d| d.entry().to_string().trim_end_matches('/') == "pkg")
        .unwrap()
        .key;
    let kept = |file: &str| -> RepoPath {
        format!(".fair/layers/{pkg_deliv}/skeleton/{file}")
            .parse()
            .unwrap()
    };
    let (kept_a, kept_b, kept_c) = (kept("src/a.rs"), kept("src/b.rs"), kept("src/c.rs"));

    let tile_ab = working_for_path(&host, kept_a.as_str());
    let tile_c = working_for_path(&host, kept_c.as_str());

    // `skeleton` tile_c files a CONCRETE_EDIT_NEEDED row at deliverable path `pkg/src/c.rs`
    // without naming any sibling file path (the `e15` pattern); downstream `bodies` owns `pkg/src/c.rs`.
    let msg = "bodies must implement full module layout for pkg/src/c.rs";
    report_seam(&mut host, tile_c.task, "pkg/src/c.rs", msg, "");
    assert!(matches!(
        host.hand(
            &tile_c,
            story.writing(kept_c, "pub mod a; pub mod b;\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let mut ab_diff = story.writing(kept_a, "pub struct A;\n");
    ab_diff.extend(story.writing(kept_b, "pub struct B;\n"));
    assert!(matches!(
        host.hand(&tile_ab, ab_diff, StatedTies::default()),
        Verdict::Holds { .. }
    ));

    // Finish every downstream `bodies` tile; assert `c.rs` sees `msg` in its brief and settles
    // `tile_c`'s pending finding before land.
    let mut saw_msg_in_bodies = false;
    while let Some(seat) = host.working.values().next().cloned() {
        let grants = host
            .carrying
            .task_grant(&story.engine, &story.repo, seat.task)
            .unwrap();
        let brief = host
            .carrying
            .brief(&story.engine, &story.repo, seat.task)
            .unwrap()
            .to_string();
        let mut diff = Diff::new();
        for entry in &grants {
            if let fair_base::RepoEntry::File(rp) = entry {
                if rp.as_str() == "pkg/src/c.rs" && brief.contains(msg) {
                    saw_msg_in_bodies = true;
                }
                diff.extend(story.writing(rp.clone(), "// bodies done\n"));
            }
        }
        assert!(matches!(
            host.hand(&seat, diff, StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }
    assert!(
        saw_msg_in_bodies,
        "downstream bodies tile for pkg/src/c.rs must receive skeleton's finding in its brief"
    );
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed.iter().any(|text| text.contains(msg)),
        "skeleton finding on deliverable path must clear once downstream bodies accepts: {landed:?}"
    );
}

#[test]
fn mixed_waiting_and_blocking_sibling_seams_preserve_waiting_row_across_park() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_b = working_for_path(&host, "pkg/src/b.rs");

    // B parks waiting on A first.
    report_seam(&mut host, t_b.task, "pkg/src/a.rs", "need a first", "");
    assert!(matches!(
        host.hand(&t_b, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // A now reports TWO sibling seam rows: one for waiting owner B (downstream) and one for C
    // (upstream). Parking A on C must consume ONLY C's row and keep B's row until A accepts.
    let msg_b = "waiting-owner seam for pkg/src/b.rs";
    let msg_c = "blocking-owner seam for pkg/src/c.rs";
    report_seam(&mut host, t_a.task, "pkg/src/b.rs", msg_b, "");
    report_seam(&mut host, t_a.task, "pkg/src/c.rs", msg_c, "");
    assert!(matches!(
        host.hand(&t_a, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // C finishes, seeing ONLY msg_c (not msg_b) in its brief; A resumes and accepts.
    let t_c = working_for_path(&host, "pkg/src/c.rs");
    let brief_c = host
        .carrying
        .brief(&story.engine, &story.repo, t_c.task)
        .unwrap()
        .to_string();
    assert!(brief_c.contains(msg_c), "C must see msg_c:\n{brief_c}");
    assert!(!brief_c.contains(msg_b), "C must not see msg_b:\n{brief_c}");
    assert!(matches!(
        host.hand(
            &t_c,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/c.rs"), "// c\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let resumed_a = working_for_path(&host, "pkg/src/a.rs");
    assert!(matches!(
        host.hand(
            &resumed_a,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// a\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    // Resumed B MUST still receive msg_b in its brief, and once B accepts, msg_b clears before land.
    let resumed_b = working_for_path(&host, "pkg/src/b.rs");
    let brief_b = host
        .carrying
        .brief(&story.engine, &story.repo, resumed_b.task)
        .unwrap()
        .to_string();
    assert!(
        brief_b.contains(msg_b),
        "waiting owner B must still receive preserved seam row:\n{brief_b}"
    );
    assert!(matches!(
        host.hand(
            &resumed_b,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/b.rs"), "// b\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed
            .iter()
            .any(|text| text.contains(msg_b) || text.contains(msg_c)),
        "both sibling seam rows must be cleared before land: {landed:?}"
    );
}

#[test]
fn parallel_cross_layer_pre_report_accept_does_not_clear_pending_finding() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::CrossLayerTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let up0 = working_for_path(&host, "pkg/up/a.rs");
    let down0 = working_for_path(&host, "pkg/down/b.rs");

    // Both `up0` and `down0` are concurrently Working (down0 already built its brief before up0
    // reports). `up0` files two findings:
    //  1) direct at `pkg/down/b.rs` (wakes `down1` waiting on `up0`),
    //  2) prose-only at `pkg/up/a.rs` citing `pkg/down/b.rs` (wakes nothing).
    let msg_direct = "direct finding after down0 started";
    let msg_prose = "prose finding mentioning pkg/down/b.rs after down0 started";
    report_seam(&mut host, up0.task, "pkg/down/b.rs", msg_direct, "");
    report_seam(&mut host, up0.task, "pkg/up/a.rs", msg_prose, "");
    assert!(matches!(
        host.hand(
            &up0,
            story.writing(fair_base::fixed!(RepoPath, "pkg/up/a.rs"), "// up\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    // `down0` finishes its pre-report work and accepts. Because `down0` was seated BEFORE `up0`
    // reported, `down0` MUST NOT clear `msg_direct` (nor `msg_prose`).
    assert!(matches!(
        host.hand(
            &down0,
            story.writing(fair_base::fixed!(RepoPath, "pkg/down/b.rs"), "// down0\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(
        !host
            .carrying
            .state
            .tasks
            .get(up0.task)
            .unwrap()
            .pending_seam_rows
            .is_empty(),
        "pre-report down0 accept must not clear up0's pending seam row before woken down1 runs"
    );

    // Woken `down1` now runs, MUST see `msg_direct` in its brief, and clears it on accept;
    // `msg_prose` was never routed to a woken follow-up and MUST stay unless seen by `down1`.
    let down1 = working_for_path(&host, "pkg/down/b.rs");
    let brief_down1 = host
        .carrying
        .brief(&story.engine, &story.repo, down1.task)
        .unwrap()
        .to_string();
    assert!(
        brief_down1.contains(msg_direct) && !brief_down1.contains(msg_prose),
        "woken down1 must still receive msg_direct after pre-report down0 accepted:\n{brief_down1}"
    );
    assert!(matches!(
        host.hand(
            &down1,
            story.writing(fair_base::fixed!(RepoPath, "pkg/down/b.rs"), "// down1\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed.iter().any(|text| text.contains(msg_direct)),
        "msg_direct must clear once woken down1 accepts: {landed:?}"
    );
}

#[test]
fn incremental_follow_skeleton_finding_clears_when_growth_woken_bodies_accepts() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::OrderedSkeletonBodiesTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 6);
    // Settle initial build cleanly.
    while let Some(seat) = host.working.values().next().cloned() {
        let grants = host
            .carrying
            .task_grant(&story.engine, &story.repo, seat.task)
            .unwrap();
        let mut diff = Diff::new();
        for entry in &grants {
            if let fair_base::RepoEntry::File(rp) = entry {
                diff.extend(story.writing(rp.clone(), "// init\n"));
            }
        }
        assert!(matches!(
            host.hand(&seat, diff, StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }
    assert!(host.change().is_none());

    // Incremental follow editing `enum c` wakes ONLY `skeleton` tile_c initially (downstream
    // `bodies` is woken in accept-time `growth` when `skeleton` accepts).
    let updated = design.replace("enum c = three", "enum c = three | four");
    host.follow(&[("design/project.fair", Some(&updated))], "Edit c");
    let head = story.repo.at(&story.repo.head().unwrap()).unwrap();
    let pkg_deliv = head
        .design()
        .unwrap()
        .deliverables()
        .iter()
        .find(|d| d.entry().to_string().trim_end_matches('/') == "pkg")
        .unwrap()
        .key;
    let kept_c: RepoPath = format!(".fair/layers/{pkg_deliv}/skeleton/src/c.rs")
        .parse()
        .unwrap();
    let skel_c = working_for_path(&host, kept_c.as_str());
    let msg = "incremental skeleton finding for growth-woken bodies pkg/src/c.rs";
    report_seam(&mut host, skel_c.task, "pkg/src/c.rs", msg, "");
    assert!(matches!(
        host.hand(
            &skel_c,
            story.writing(kept_c, "// skel v2\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let mut saw_msg = false;
    while let Some(seat) = host.working.values().next().cloned() {
        let brief = host
            .carrying
            .brief(&story.engine, &story.repo, seat.task)
            .unwrap()
            .to_string();
        if brief.contains(msg) {
            saw_msg = true;
        }
        let grants = host
            .carrying
            .task_grant(&story.engine, &story.repo, seat.task)
            .unwrap();
        let mut diff = Diff::new();
        for entry in &grants {
            if let fair_base::RepoEntry::File(rp) = entry {
                diff.extend(story.writing(rp.clone(), "// bodies v2\n"));
            }
        }
        assert!(matches!(
            host.hand(&seat, diff, StatedTies::default()),
            Verdict::Holds { .. }
        ));
    }
    assert!(
        saw_msg,
        "growth-woken bodies tile must see skeleton's finding"
    );
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed.iter().any(|text| text.contains(msg)),
        "incremental skeleton finding must clear when growth-woken bodies accepts: {landed:?}"
    );
}

#[test]
fn mixed_waiting_and_blocking_sibling_seams_sharing_row_id_preserve_waiting_row() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_b = working_for_path(&host, "pkg/src/b.rs");

    report_seam(&mut host, t_b.task, "pkg/src/a.rs", "need a first", "");
    assert!(matches!(
        host.hand(&t_b, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // Both rows use the SAME `at` (`pkg/src/a.rs`), so they share one `RowId`: one cites waiting
    // owner B and the other cites blocking owner C.
    let msg_b = "same-row-id seam for waiting pkg/src/b.rs";
    let msg_c = "same-row-id seam for blocking pkg/src/c.rs";
    report_seam_for(
        &mut host,
        t_a.task,
        "pkg/src/a.rs",
        msg_b,
        "",
        &["pkg/src/b.rs"],
    );
    report_seam_for(
        &mut host,
        t_a.task,
        "pkg/src/a.rs",
        msg_c,
        "",
        &["pkg/src/c.rs"],
    );
    assert!(matches!(
        host.hand(&t_a, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    let t_c = working_for_path(&host, "pkg/src/c.rs");
    assert!(matches!(
        host.hand(
            &t_c,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/c.rs"), "// c\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    let resumed_a = working_for_path(&host, "pkg/src/a.rs");
    assert!(matches!(
        host.hand(
            &resumed_a,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// a\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    let resumed_b = working_for_path(&host, "pkg/src/b.rs");
    let brief_b = host
        .carrying
        .brief(&story.engine, &story.repo, resumed_b.task)
        .unwrap()
        .to_string();
    assert!(
        brief_b.contains(msg_b),
        "waiting row sharing RowId with consumed blocking row must survive park:\n{brief_b}"
    );
    assert!(matches!(
        host.hand(
            &resumed_b,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/b.rs"), "// b\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed
            .iter()
            .any(|text| text.contains(msg_b) || text.contains(msg_c)),
        "both same-RowId seam rows must clear before land: {landed:?}"
    );
}

#[test]
fn single_row_citing_waiting_and_blocking_siblings_notifies_both_without_reblock_loop() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::SeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_b = working_for_path(&host, "pkg/src/b.rs");

    report_seam(&mut host, t_b.task, "pkg/src/a.rs", "need a first", "");
    assert!(matches!(
        host.hand(&t_b, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // One single row cites BOTH waiting B (`pkg/src/b.rs`) and blocking C (`pkg/src/c.rs`).
    let msg_both = "joint seam touching pkg/src/b.rs and pkg/src/c.rs";
    report_seam_for(
        &mut host,
        t_a.task,
        "pkg/src/c.rs",
        msg_both,
        "",
        &["pkg/src/b.rs"],
    );
    assert!(matches!(
        host.hand(&t_a, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    let t_c = working_for_path(&host, "pkg/src/c.rs");
    let brief_c = host
        .carrying
        .brief(&story.engine, &story.repo, t_c.task)
        .unwrap()
        .to_string();
    assert!(
        brief_c.contains(msg_both),
        "C must see joint seam:\n{brief_c}"
    );
    assert!(matches!(
        host.hand(
            &t_c,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/c.rs"), "// c\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    // A resumes and accepts cleanly without re-blocking on C.
    let resumed_a = working_for_path(&host, "pkg/src/a.rs");
    assert!(matches!(
        host.hand(
            &resumed_a,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// a\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    // B resumes and MUST also see `msg_both` in its brief (via forwarded blocked_note).
    let resumed_b = working_for_path(&host, "pkg/src/b.rs");
    let brief_b = host
        .carrying
        .brief(&story.engine, &story.repo, resumed_b.task)
        .unwrap()
        .to_string();
    assert!(
        brief_b.contains(msg_both),
        "waiting B must also receive joint seam note:\n{brief_b}"
    );
    assert!(matches!(
        host.hand(
            &resumed_b,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/b.rs"), "// b\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed.iter().any(|text| text.contains(msg_both)),
        "joint seam row must not leak to landed findings: {landed:?}"
    );
}

#[test]
fn extra_grant_accept_does_not_clear_sibling_pending_seam_row() {
    let design = "# fair 1.0\nvia deliver.seam { path = \"../pkg\" }\nenum a = one\nenum b = two\nenum c = three\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        Vec::new(),
        Box::new(seam_target::ExtraGrantSeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = start_with_cap(&story, 4);
    let t_a = working_for_path(&host, "pkg/src/a.rs");
    let t_b = working_for_path(&host, "pkg/src/b.rs");

    // A parks waiting on B first.
    report_seam(&mut host, t_a.task, "pkg/src/b.rs", "need b first", "");
    assert!(matches!(
        host.hand(&t_a, Diff::new(), StatedTies::default()),
        Verdict::SentBack { .. }
    ));

    // B reports a seam row targeting `pkg/src/a.rs` (owned by waiting A) and accepts, recording
    // `pending_seam_rows` on `pkg/src/a.rs`.
    let msg_a = "seam row waiting specifically for pkg/src/a.rs owner";
    report_seam(&mut host, t_b.task, "pkg/src/a.rs", msg_a, "");
    assert!(matches!(
        host.hand(
            &t_b,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/b.rs"), "// b\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));

    // C has `pkg/src/a.rs` in `extra_grants` only (like `bodies` crate root `src/lib.rs`).
    // C accepting MUST NOT clear B's pending seam row waiting on A!
    let t_c = working_for_path(&host, "pkg/src/c.rs");
    assert!(matches!(
        host.hand(
            &t_c,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/c.rs"), "// c\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(
        !host
            .carrying
            .state
            .tasks
            .get(t_b.task)
            .unwrap()
            .pending_seam_rows
            .is_empty(),
        "extra_grants-only acceptor C must not clear B's pending seam row waiting on A"
    );

    // Resumed A sees `msg_a` in its brief and clears it on accept.
    let resumed_a = working_for_path(&host, "pkg/src/a.rs");
    let brief_a = host
        .carrying
        .brief(&story.engine, &story.repo, resumed_a.task)
        .unwrap()
        .to_string();
    assert!(
        brief_a.contains(msg_a),
        "owner A must still see msg_a after extra_grant C accepted:\n{brief_a}"
    );
    assert!(matches!(
        host.hand(
            &resumed_a,
            story.writing(fair_base::fixed!(RepoPath, "pkg/src/a.rs"), "// a\n"),
            StatedTies::default(),
        ),
        Verdict::Holds { .. }
    ));
    assert!(host.change().is_none());
    let landed = landed_row_texts(&story);
    assert!(
        !landed.iter().any(|text| text.contains(msg_a)),
        "seam row must clear once true owner A accepts: {landed:?}"
    );
}

#[test]
fn cyclic_unowned_check_failure_defers_to_downstream_sibling_and_passes_diagnostics() {
    let design = "# fair 1.0\n\
        via deliver.seam { path = \"../pkg\" }\n\
        deliver.check pkg_lint { program = \"check-pkg\", args = [] }\n\
        enum a = one\n\
        enum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        vec![
            // b's submit check fails ONLY in settled downstream sibling `pkg/src/a.rs`.
            ended(1, "pkg/src/a.rs:1: clippy::single_match_else in a"),
            // Woken downstream sibling a's submit check passes.
            ended(0, "ok"),
            // Settle check passes.
            ended(0, "ok"),
        ],
        Box::new(seam_target::CheckedSeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let owner = working_for_path(&host, "pkg/src/a.rs");
    let req = working_for_path(&host, "pkg/src/b.rs");

    // Downstream sibling `a.rs` structurally depends on `b.rs` and settles first while `b.rs` is
    // still open (so deliverable checks defer during `a.rs`'s first submit).
    let v = host.hand(
        &owner,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() {}\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    // Now `b.rs` submits clean edits; the declared check fails only in `pkg/src/a.rs` (unowned by
    // `b.rs`). Because waking `a.rs` before `b.rs` would close a cycle, `b.rs` must accept its own
    // edits first and wake `a.rs` afterward with the unowned check diagnostic in `a.rs`'s brief.
    let v = host.hand(
        &req,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub fn b() -> usize { 1 }\n",
        ),
        StatedTies::default(),
    );
    assert!(
        matches!(v, Verdict::Holds { .. }),
        "clean edits with cyclic unowned check failure must land first and wake sibling: {v:?}"
    );

    let owner_after = working_for_path(&host, "pkg/src/a.rs");
    assert_ne!(
        owner_after.task, owner.task,
        "downstream sibling must wake on a fresh task after requester accepts"
    );
    let brief_a = host
        .carrying
        .brief(&story.engine, &story.repo, owner_after.task)
        .unwrap()
        .to_string();
    assert!(
        brief_a.contains("clippy::single_match_else"),
        "woken downstream sibling brief must carry deferred unowned check failure:\n{brief_a}"
    );

    let v = host.hand(
        &owner_after,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() -> usize { 1 }\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    assert!(
        host.change().is_none(),
        "change must land once sibling fixes lint"
    );
    assert_eq!(host.landed_kinds(), [JobCommit::Change]);
}

#[test]
fn cyclic_unowned_check_failure_with_uncovered_path_sticks() {
    let design = "# fair 1.0\n\
        via deliver.seam { path = \"../pkg\" }\n\
        deliver.check pkg_lint { program = \"check-pkg\", args = [] }\n\
        enum a = one\n\
        enum b = two\n";
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        vec![
            // Fails on both downstream sibling `pkg/src/a.rs` and an uncovered path outside any tile.
            ended(
                1,
                "pkg/src/a.rs:1: clippy::single_match_else\noutside/unknown.rs:1: orphan error",
            ),
        ],
        Box::new(seam_target::CheckedSeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let owner = working_for_path(&host, "pkg/src/a.rs");
    let req = working_for_path(&host, "pkg/src/b.rs");

    let v = host.hand(
        &owner,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() {}\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");
    let tasks_before = host.carrying.state.tasks.len();

    let v = host.hand(
        &req,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "pub fn b() -> usize { 1 }\n",
        ),
        StatedTies::default(),
    );
    match &v {
        Verdict::Stuck { refused } => {
            let joined: String = refused
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains("dependency cycle"),
                "uncovered unowned path must still stick on cycle: {joined}"
            );
        }
        other => panic!(
            "expected Verdict::Stuck when an unowned path has no sibling owner, got {other:?}"
        ),
    }
    assert_eq!(
        host.carrying.state.tasks.len(),
        tasks_before,
        "failed deferral must leave zero newly minted tasks"
    );
}

#[test]
fn cyclic_unowned_check_deferral_caps_at_upstream_blocks_without_looping() {
    let design = "# fair 1.0\n\
        via deliver.seam { path = \"../pkg\" }\n\
        deliver.check pkg_lint { program = \"check-pkg\", args = [] }\n\
        enum a = one\n\
        enum b = two\n";
    let cap = crate::task::UPSTREAM_BLOCKS as usize;
    // Mutual cycle: every round bounces between b failing in a.rs and a failing in b.rs,
    // until a's tile reaches UPSTREAM_BLOCKS Found wakes and b sticks instead of looping.
    let mut results = Vec::new();
    for round in 0..cap {
        results.push(ended(
            1,
            &format!("pkg/src/a.rs:1: lint round {round} in a"),
        ));
        results.push(ended(
            1,
            &format!("pkg/src/b.rs:1: lint round {round} in b"),
        ));
    }
    results.push(ended(1, "pkg/src/a.rs:1: lint past cap in a"));
    let story = Story::with_target(
        &[("design/project.fair".to_owned(), design.to_owned())],
        results,
        Box::new(seam_target::CheckedSeamTarget),
        note::ShapeReads::default(),
        note::Heard::default(),
    );
    let mut host = Host::start(&story);
    let first_a = working_for_path(&host, "pkg/src/a.rs");
    let first_b = working_for_path(&host, "pkg/src/b.rs");

    // Establish mutual dependency (`a` depends on `b`, `b` depends on `a`).
    let v = host.hand(
        &first_a,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
            "// depends: b\npub fn a() -> usize { 0 }\n",
        ),
        StatedTies::default(),
    );
    assert!(matches!(v, Verdict::Holds { .. }), "{v:?}");

    let mut cur_b = first_b;
    for round in 0..cap {
        let v_b = host.hand(
            &cur_b,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
                &format!("// depends: a\npub fn b() -> usize {{ {round} }}\n"),
            ),
            StatedTies::default(),
        );
        assert!(
            matches!(v_b, Verdict::Holds { .. }),
            "round {round} b should defer to a: {v_b:?}"
        );
        let cur_a = working_for_path(&host, "pkg/src/a.rs");
        let v_a = host.hand(
            &cur_a,
            story.writing(
                fair_base::fixed!(RepoPath, "pkg/src/a.rs"),
                &format!("// depends: b\npub fn a() -> usize {{ {} }}\n", round + 1),
            ),
            StatedTies::default(),
        );
        assert!(
            matches!(v_a, Verdict::Holds { .. }),
            "round {round} a should defer to b: {v_a:?}"
        );
        cur_b = working_for_path(&host, "pkg/src/b.rs");
    }

    // Tile `a` now has UPSTREAM_BLOCKS Found tasks; the next cyclic unowned deferral must stick
    // without minting any additional task.
    let tasks_before = host.carrying.state.tasks.len();
    let v_stuck = host.hand(
        &cur_b,
        story.writing(
            fair_base::fixed!(RepoPath, "pkg/src/b.rs"),
            "// depends: a\npub fn b() -> usize { 999 }\n",
        ),
        StatedTies::default(),
    );
    match &v_stuck {
        Verdict::Stuck { refused } => {
            let joined: String = refused
                .iter()
                .map(|w| fair_base::Plainly(w).to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains("dependency cycle"),
                "expected cycle stick once UPSTREAM_BLOCKS Found cap is hit, got: {joined}"
            );
        }
        other => panic!("expected Verdict::Stuck after hitting UPSTREAM_BLOCKS cap, got {other:?}"),
    }
    assert_eq!(
        host.carrying.state.tasks.len(),
        tasks_before,
        "hitting cap must leave zero newly minted tasks"
    );
}

/// Replay real reports through the worker protocol. Check file routing against a
/// scratch tree, without interpreting paths from prose or writing historical files.
#[test]
#[ignore = "scripts/replay-toolbox supplies captured worker requests"]
fn replay_worker_findings() {
    use fair_base::Word as _;
    use fair_form::Json;
    use fair_os::{Disk, Env};
    use fair_project::Report;

    #[derive(serde::Deserialize, serde::Serialize)]
    struct Original {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<String>,
        #[serde(flatten)]
        fields: BTreeMap<String, String>,
    }
    let Whole(path) = Env::read::<Whole>("FAIR_TOOLBOX_REPLAY")
        .present()
        .unwrap()
        .unwrap();
    let Json(cases) = Disk::read::<Json<Vec<Original>>>(Path::new(&path))
        .unwrap()
        .present()
        .unwrap()
        .unwrap();
    assert!(!cases.is_empty());
    // The v37 reporter named the crate directory once. Represent it with a
    // known file. Never create paths supplied by a recording.
    let file = "crates/code/fair-ties/src/lib.rs";
    let story = Story::new(
        &[
            ("design/project.fair".to_owned(), PROJECT.to_owned()),
            (file.to_owned(), String::new()),
        ],
        Vec::new(),
    );
    let head = story.repo.head().unwrap();
    let tree = story.repo.at(&head).unwrap();
    let project = tree.at().unwrap();
    for (index, original) in cases.into_iter().enumerate() {
        let bytes = serde_json::to_vec(&original).unwrap();
        let Json(report) = Json::<Report<crate::RowId>>::read_bytes(&bytes).unwrap();
        let raw = original.fields;
        assert_eq!(
            Json::<Report<crate::RowId>>::read_bytes(&serde_json::to_vec(&report).unwrap())
                .unwrap()
                .0,
            report
        );
        if let Report::Close { key, reason } = &report {
            assert_eq!(key.to_string(), raw["closes"]);
            assert_eq!(reason.to_string(), raw["text"]);
        }
        let Report::Open {
            at,
            targets,
            kind,
            text,
            suggested,
        } = report
        else {
            continue;
        };
        let name = at.word().to_string();
        assert_eq!(name, raw["node"], "report {index}");
        assert_eq!(text.to_string(), raw["text"]);
        assert_eq!(kind.word().to_string(), raw["kind"]);
        assert_eq!(
            suggested.to_string(),
            raw.get("suggested").map_or("", String::as_str)
        );
        assert_eq!(
            targets.iter().map(ToString::to_string).collect::<Vec<_>>(),
            original.targets
        );
        if !kind.concrete_edit() || (name != "." && !name.contains('/')) {
            continue;
        }
        let selected = crate::task::name_place(&project, at.place(), kind, &targets).unwrap();
        if (name == "." && targets.is_empty()) || file.starts_with(&format!("{name}/")) {
            assert!(selected.is_err(), "report {index} needs an explicit file");
            let target = file.parse().unwrap();
            assert!(
                crate::task::name_place(&project, None, kind, &[target])
                    .unwrap()
                    .is_ok()
            );
        } else if name == "." {
            assert_eq!(selected.unwrap(), RowAt::Nothing);
        } else {
            assert_eq!(selected.unwrap(), RowAt::Path(name.parse().unwrap()));
        }
    }
}

#[test]
fn a_findings_number_is_not_given_again_after_unread_findings_are_dropped() {
    let files = [("design/project.fair".to_owned(), PROJECT.to_owned())];
    let story = Story::new(&files, Vec::new());
    let mut host = Host::start(&story);
    let task = host.working("summary").task;
    let report = || fair_project::Report::Open {
        targets: Vec::new(),
        at: fair_project::FindingAt::Neither,
        kind: fair_base::ReportKind::DISAGREEMENT,
        text: fair_project::NonBlankWords::try_from(sent("something disagrees")).unwrap(),
        suggested: fair_base::SentWords::default(),
    };
    let reported = |host: &mut Host<'_>| {
        let (_, of) = host.carrying.mover().reported(task, report()).unwrap();
        of.to_string()
    };
    assert_eq!(reported(&mut host), "1");
    assert_eq!(reported(&mut host), "2");
    let state = &mut host.carrying.state;
    state.tasks.update(task, &mut state.clock, |run| {
        let works = run.state().clone();
        run.enter(crate::TaskState::Waiting);
        run.enter(works);
    });
    assert_eq!(reported(&mut host), "3");
}

#[test]
fn a_limited_hosts_recheck_keeps_the_rows_of_what_it_leaves_out() {
    let mut files = notes(2, None);
    files.push(("unchecked.txt".to_owned(), "wrong\n".to_owned()));
    let story = Story::new(&files, Vec::new());
    let head = story.head();
    let tree = story.repo.at(&head).unwrap();
    let run = story
        .engine
        .design_check()
        .check(tree.at().unwrap())
        .unwrap();
    let open = fair_propagate::Rows::from(
        (run.findings().unwrap().iter())
            .filter_map(fair_propagate::Row::found)
            .collect::<Vec<_>>(),
    );
    assert_eq!(open.iter().count(), 2, "{open:?}");
    let words = vec!["part0".to_owned()];
    let limited =
        (story.engine.clone()).with_active(Some(&crate::Active::try_from(words).unwrap()));
    let run = limited.design_check().check(tree.at().unwrap()).unwrap();
    assert_eq!(run.findings().unwrap().iter().count(), 1);
    let now = limited
        .recheck(
            &story.repo,
            (&head, &run),
            &fair_propagate::CarryRecord::at(&tree, limited.layers()).unwrap(),
            &open,
            fair_layer::Found::none(),
        )
        .unwrap();
    assert!(
        open.iter().all(|row| now.get(&row.id()).is_some()),
        "{now:?}"
    );
}
