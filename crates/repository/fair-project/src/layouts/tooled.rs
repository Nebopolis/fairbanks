//! Tooled mode: the design stays local while the outputs go to a shared
//! repository the person does not own.
//!
//! The design files, the shared files and the layers' files are commits on
//! design branches: the design main, and one branch per job that starts from
//! it. The job branch holds only outputs. The host reads a view: the job
//! branch's commit with the job's design laid over it, a commit of its own
//! that the pair fixes. In the job's checkout the local files sit beside the
//! code, and the repository's local exclude file hides them from git. Git
//! access moves them as files git does not track, by the one rule it moves
//! every such file: a land and its undo, and a start's or a finish's
//! [`Laying`]. Each checkout records the design tree git access last laid in
//! its local files, in the step that lays them, and every merge into them
//! takes its base from that record. A merge of the design main and a job's
//! design, and a laying of the person's edits onto a design, are each one
//! three-way merge through the language.

use crate::error::{GitResult as _, io};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use fair_base::{
    BranchName, CommitId, ConflictMarker, DesignFile, DesignPath, FileOf, FolderPath, NamedPath,
    RepoDir, RepoEntry, RepoPath, Resolved, TreeId,
};
use fair_form::{Fault, Format, Raw};
use fair_git::{
    CheckoutFiles, FileEnding, FileMove, Git, GitWriter, Labels, Land, MarkerLabel, RefMove,
    ReflogReason,
};
use fair_lang::{Design, DesignFiles, DesignText};
use fair_os::{Disk, FileStream, WholeFile as _};

use crate::confirming::confirmed_path;
use crate::journal::Refs;
use crate::merging::merges_as_rows;
use crate::read::{Reader, TreeFiles, add_design, design_file, design_text};
use crate::repository::Earlier;
use crate::{
    CheckoutFollow, CodeCommit, CommitMessage, CommitText, DesignAtFinish, DesignCommit,
    DesignEnded, DesignFinished, DesignMerge, Diff, FileMode, Followed, JobHash, Laid, Landing,
    Mode, NewMessage, PathRule, ProjectCommit, ProjectError, ProjectFailed, ProjectRefused,
    ReadCommit, RefName, RefStep, Refusal, Repository, Settled, SharedDir, Snapshot, Took,
    TreeFile, ViewCommit,
};
use fair_ties::{ConfirmedTable, TiesTable};

/// What a reflog says of a move of the design branches.
const WHY: ReflogReason = fair_base::fixed!(ReflogReason, "fair: the local design");

/// The file-name ending of every design file.
const FAIR_EXT: FileEnding = fair_base::fixed!(FileEnding, DesignPath::EXTENSION);

/// The ref of the design branch every tooled job starts from and finish merges into.
const DESIGN_MAIN_REF: &str = "refs/fair/design/main";

/// The design branch every tooled job starts from and finish merges into.
pub(crate) const DESIGN_MAIN: RefName = fair_base::fixed!(RefName, DESIGN_MAIN_REF);

/// The code commit whose outputs the record on the design main describes.
const CODE_MAIN: RefName = fair_base::fixed!(RefName, "refs/fair/code/main");

/// Where each tooled job keeps its design branch.
pub(crate) const DESIGN_JOBS: RefName = fair_base::fixed!(RefName, "refs/fair/design/jobs");

/// The words a merge of the design main and a job's design names each side by.
const LABELS: Labels = Labels {
    base: fair_base::fixed!(MarkerLabel, "the design both started from"),
    ours: fair_base::fixed!(MarkerLabel, DESIGN_MAIN_REF),
    theirs: fair_base::fixed!(MarkerLabel, "the job's design"),
};

/// The words a laying's tables name each side by, where a link both changed stands between conflict markers.
const LAYING: Labels = Labels {
    base: fair_base::fixed!(MarkerLabel, "the design last laid here"),
    ours: fair_base::fixed!(MarkerLabel, "the design laid now"),
    theirs: fair_base::fixed!(MarkerLabel, "your edits"),
};

/// The design branch of the job `job`.
pub(crate) fn job_design(job: JobHash) -> RefName {
    DESIGN_JOBS.join(&RefStep::from(job.hash()))
}

/// Whether a person's copy of a file still holds git's conflict markers, read in place.
struct Marked(bool);

impl Format for Marked {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Marked, Fault> {
        Ok(Marked(ConflictMarker::held_in(raw)))
    }
}

/// The refs of the design main and the code main.
fn mains() -> (RefName, RefName) {
    (DESIGN_MAIN, CODE_MAIN)
}

/// Whether `design` makes a project: any `.fair` file.
pub(crate) fn is_project(design: &Design) -> bool {
    !design.files().is_empty()
}

/// The commit HEAD is at, refused before the first commit.
pub(crate) fn head_of(git: &Git) -> Result<CommitId, ProjectError> {
    git.head().git()?.committed().git()
}

/// The view of the code commit `code` with the design commit `design` laid
/// over it: a commit on `code` whose tree adds the design's files, fixed by
/// the pair.
pub(crate) fn view(
    git: &Git,
    code: &CodeCommit,
    design: &DesignCommit,
) -> Result<ViewCommit, ProjectError> {
    let files: Diff = (git
        .files(&git.tree_of(design.id()).git()?, &RepoDir::TOP)
        .git()?
        .into_iter())
    .map(|(path, file)| (path, Some(file)))
    .collect();
    let tree = git
        .write_tree(Some(&git.tree_of(code.id()).git()?), &files)
        .git()?;
    Ok(ProjectCommit::of(
        NewMessage::of_view(code, design)
            .commit_fixed(git, &tree, &[code.id()])
            .git()?,
    ))
}

/// The paths a tooled project keeps local: every design file, by its
/// extension, and the folders and places it names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Keep {
    dirs: Vec<RepoDir>,
    /// The places of the design's deliverables that ship no code.
    places: Vec<RepoEntry>,
}

impl Keep {
    /// What a design keeps local: every design file, the shared folder with
    /// the shared files and the layers' state, the design's tables and
    /// settings, and the place of each of its deliverables that ships no
    /// code, a page or a folder, when `tracked`, the job branch's files,
    /// holds no file of it. A place it holds a file of is checked in, an
    /// output like any code.
    pub(crate) fn of(design: &Design, tracked: &BTreeMap<RepoPath, TreeFile>) -> Keep {
        let mut keep = Keep {
            dirs: vec![SharedDir::at_top().dir()],
            places: Vec::new(),
        };
        if is_project(design) {
            keep.dirs.push(RepoPath::from(&DesignFile::IDS).dir());
            for place in design.deliverables().uncoded_entries() {
                if !tracked.keys().any(|path| place.covers(path)) {
                    keep.places.push(place);
                }
            }
        }
        keep
    }

    /// The paths of both.
    fn with(mut self, other: Keep) -> Keep {
        for dir in other.dirs {
            if !self.dirs.contains(&dir) {
                self.dirs.push(dir);
            }
        }
        for place in other.places {
            if !self.places.contains(&place) {
                self.places.push(place);
            }
        }
        self
    }

    /// The rules that name what it keeps, each in the one form git access reads a rule.
    pub(crate) fn rules(&self) -> Vec<PathRule> {
        let mut rules = vec![const { PathRule::ending(FAIR_EXT) }];
        rules.extend(self.dirs.iter().cloned().map(PathRule::dir));
        rules.extend(self.places());
        rules
    }

    /// The rules of the places it keeps.
    fn places(&self) -> impl Iterator<Item = PathRule> {
        self.places.iter().cloned().map(PathRule::entry)
    }

    /// The same paths with only the places `tree` holds a file of, so that
    /// no exclude line hides a file the job has not written.
    fn written_in(&self, git: &Git, tree: &TreeId) -> Result<Keep, ProjectError> {
        let files = TreeFiles::new(git.clone(), tree.clone());
        let mut places = Vec::new();
        for place in &self.places {
            if place.held_in(&files)? {
                places.push(place.clone());
            }
        }
        Ok(Keep {
            dirs: self.dirs.clone(),
            places,
        })
    }

    /// Adds a line for each of its rules to the local exclude file.
    fn exclude(&self, git: &GitWriter) -> Result<(), ProjectError> {
        git.exclude(&self.rules()).git()
    }

    /// The outputs of a diff, then its local files.
    fn split(&self, diff: Diff) -> (Diff, Diff) {
        let rules = self.rules();
        diff.into_iter()
            .partition(|(path, _)| !rules.iter().any(|rule| rule.holds(path)))
    }
}

/// A job's local design: its design branch, and the last view it built,
/// which a read of HEAD takes again while the pair holds.
#[derive(Clone, Debug)]
pub(crate) struct Local {
    pub(crate) design: RefName,
    last: Arc<Mutex<Option<(Laid, ViewCommit)>>>,
}

/// How a start lays out a tooled checkout, from the design it read.
enum Start {
    /// A job that ran in this repository before resumes at its design branch's commit, which its checkout lays as a [`Laying`] does.
    Resume {
        /// The commit the job's design branch is at.
        design: DesignCommit,
    },
    /// A new job branches its design from the design main's commit, which its checkout lays as a [`Laying`] does.
    Branch {
        /// The commit the design main is at.
        main: DesignCommit,
    },
    /// The first start in the repository commits the checkout's local files as the design main, which describes the code commit `code`.
    First {
        /// The code commit the new design main describes.
        code: CodeCommit,
        /// The untracked design files the open read, each once.
        files: CheckoutFiles,
    },
}

/// What opening a tooled checkout read, and nothing more: no object is
/// made until [`Opened::prepare`], and nothing is stored or moved until
/// [`Prepared::take`].
pub(crate) struct Opened {
    /// The job's local design.
    pub(crate) local: Local,
    /// What the project keeps local, as the job's design says.
    keep: Keep,
    /// How the start lays the checkout out.
    how: Start,
}

/// A start made ready for its check: the design commit the job's design
/// branch is at or starts at, the refs the start moves, and the view the
/// check reads. Its objects go where every read's go, so a start its
/// check refuses leaves the repository as it was.
pub(crate) struct Prepared {
    /// What the project keeps local, as the job's design says.
    keep: Keep,
    /// The commit the job's design branch is at, or starts at.
    design: DesignCommit,
    /// The refs the start moves, in one transaction.
    moves: Vec<RefMove>,
    /// How the checkout's local files take the job's design.
    laying: Laying,
    /// The view of HEAD's code with the job's design laid over it, which the check reads.
    pub(crate) view: ViewCommit,
}

/// What finish does with the job's design.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Finish {
    /// Merge it into the design main.
    Merge {
        /// The design main the merge is built on, if there is one.
        main: Option<DesignCommit>,
        /// The code commit the code main named when the merge was built.
        code_main: Option<CodeCommit>,
        /// The merge commit.
        commit: DesignCommit,
        /// The code commit the job's work landed as, which the merge names.
        code: CodeCommit,
        /// The code commit the job's record describes.
        carried: CodeCommit,
    },
    /// Drop the job's design edits.
    Drop,
    /// The job's design adds nothing to the design main.
    Nothing,
}

impl Finish {}

/// Opens the local design of the checkout at `root`, if its project keeps
/// one: the one rule of a checkout's layout, which an open and a start both
/// read, and a read alone. A design committed at HEAD makes the project
/// native. Otherwise the job's design branch, or else the design main, or
/// else an untracked design whose settings say tooled, makes it tooled. A
/// new job branches its design from the design main, and the first start in
/// a repository commits the checkout's local files as the design main. The
/// checkout then lays the job's design as a [`Laying`] does.
pub(crate) fn open(reader: &Reader, job: JobHash) -> Result<Option<Opened>, ProjectError> {
    let git = &reader.git;
    let Some(head) = git.head().git()?.commit else {
        return Ok(None);
    };
    let head_tree = git.tree_of(&head).git()?;
    let at_head = Snapshot::of(reader, head_tree.clone());
    if is_project(at_head.design()?) {
        // Settings that do not read lay nothing out; their reader refuses them where it reads them.
        if at_head
            .settings()
            .is_ok_and(|settings| settings.mode == Mode::Tooled)
        {
            return Err(ProjectRefused::TooledRootAtHead.into());
        }
        return Ok(None);
    }
    let name = job_design(job);
    let (design_main, _) = mains();
    let tracked = git.files(&head_tree, &RepoDir::TOP).git()?;
    let (keep, how) = match (
        git.ref_commit(&name).git()?,
        git.ref_commit(&design_main).git()?,
    ) {
        (Some(design), _) => {
            let design = ProjectCommit::of(design);
            let keep = committed(reader, &design, &name, &tracked)?;
            (keep, Start::Resume { design })
        }
        (None, Some(main)) => {
            let main = ProjectCommit::of(main);
            (
                committed(reader, &main, &design_main, &tracked)?,
                Start::Branch { main },
            )
        }
        (None, None) => {
            let Some((design, files)) = untracked_design(reader)? else {
                return Ok(None);
            };
            let code = ProjectCommit::of(head);
            (Keep::of(&design, &tracked), Start::First { code, files })
        }
    };
    let rules = keep.rules();
    let shared: Vec<RepoPath> = (tracked.into_keys())
        .filter(|path| rules.iter().any(|rule| rule.holds(path)))
        .collect();
    if !shared.is_empty() {
        return Err(ProjectRefused::LocalPathsTracked { paths: shared }.into());
    }
    Ok(Some(Opened {
        local: Local::new(name),
        keep,
        how,
    }))
}

/// What the committed design `design` keeps local beside the job branch's
/// files `tracked`, refused unless its settings say tooled.
fn committed(
    reader: &Reader,
    design: &DesignCommit,
    branch: &RefName,
    tracked: &BTreeMap<RepoPath, TreeFile>,
) -> Result<Keep, ProjectError> {
    let ours = Snapshot::of(reader, reader.git.tree_of(design.id()).git()?);
    if ours.settings()?.mode != Mode::Tooled {
        let branch = branch.clone();
        return Err(ProjectRefused::RootNotTooled { branch }.into());
    }
    Ok(Keep::of(ours.design()?, tracked))
}

/// The design the checkout's untracked design files hold, with those files
/// as they were read, each once, when it is a project whose settings say
/// tooled: what a first start commits as the design main.
fn untracked_design(reader: &Reader) -> Result<Option<(Design, CheckoutFiles)>, ProjectError> {
    let settings_file = RepoPath::from(&DesignFile::Settings);
    let rules = [
        const { PathRule::ending(FAIR_EXT) },
        PathRule::file(settings_file.clone()),
        PathRule::file(RepoPath::from(&DesignFile::IDS)),
    ];
    let read = reader.git.read_untracked(&rules).git()?;
    let mut files = DesignFiles::default();
    let mut settings = FileOf::Absent;
    for (path, file) in &read {
        if *path == settings_file {
            settings = reader.git.read(&file.blob).git()?;
        } else if let Some(design) = design_file(path)
            && let Some(text) = design_text(path, reader.git.read::<DesignText>(&file.blob).git()?)?
        {
            add_design(&mut files, &design, text);
        }
    }
    let design = reader.language.design(files);
    let settings = reader.language.settings(settings)?;
    if !is_project(&design) || settings.mode != Mode::Tooled {
        return Ok(None);
    }
    Ok(Some((design, read)))
}

impl Opened {
    /// Makes what the start's check reads, once the open found the layout:
    /// on a first start the design main's commit of every local file the
    /// checkout holds, its design files from the open's one read, with HEAD
    /// the code it describes; then the view of the code commit `code` with
    /// the job's design laid over it.
    pub(crate) fn prepare(
        self,
        reader: &Reader,
        code: &CodeCommit,
    ) -> Result<Prepared, ProjectError> {
        let git = &reader.git;
        let (design_main, code_main) = mains();
        let branch = |design: &DesignCommit| RefMove::Move {
            name: self.local.design.clone(),
            to: design.id().clone(),
            was: None,
        };
        // A start whose checkout does not take the job's design whole refuses before it writes anything.
        let laid = |design: &DesignCommit| -> Result<Laying, ProjectError> {
            let laying = Laying::of(reader, git, &git.tree_of(design.id()).git()?)?;
            let paths = laying.refused();
            if paths.is_empty() {
                return Ok(laying);
            }
            Err(match laid_in(git)? {
                Some(_) => ProjectRefused::Unfollowed { paths },
                None => ProjectRefused::Unlaid { paths },
            }
            .into())
        };
        let (design, moves, laying) = match self.how {
            Start::Resume { design } => {
                let laying = laid(&design)?;
                (design, Vec::new(), laying)
            }
            Start::Branch { main } => {
                let moves = vec![branch(&main)];
                let laying = laid(&main)?;
                (main, moves, laying)
            }
            Start::First {
                code: described,
                files,
            } => {
                let diff = git.store_untracked(files, &self.keep.rules()).git()?;
                let tree = git.write_tree(None, &diff).git()?;
                let message = NewMessage::new("Start the local design").with_code(&described, None);
                let design: DesignCommit =
                    ProjectCommit::of(message.commit(git, &tree, &[]).git()?);
                let main = RefMove::Move {
                    name: design_main,
                    to: design.id().clone(),
                    was: None,
                };
                let code_main = RefMove::Move {
                    was: git.ref_commit(&code_main).git()?,
                    name: code_main,
                    to: described.id().clone(),
                };
                let moves = vec![main, code_main, branch(&design)];
                // The design main is the checkout's own local files.
                (design, moves, Laying::held(tree))
            }
        };
        let laid = Laid {
            code: code.clone(),
            design: design.clone(),
        };
        let view = self.local.view(git, laid)?;
        Ok(Prepared {
            keep: self.keep,
            design,
            moves,
            laying,
            view,
        })
    }
}

impl Prepared {
    /// Writes what the start needs, once every check of the start passed:
    /// its refs in one transaction, then the local exclude lines, and the
    /// checkout's laying of the job's design. Gives the view of the code main with
    /// the design main laid over it, as they were, which a checkout with no
    /// tip on record takes as its tip, or else the view the check read.
    pub(crate) fn take(self, git: &GitWriter) -> Result<ViewCommit, ProjectError> {
        let (design_main, code_main) = mains();
        let start = match (
            git.ref_commit(&code_main).git()?,
            git.ref_commit(&design_main).git()?,
        ) {
            (Some(code), Some(main)) => {
                view(git, &ProjectCommit::of(code), &ProjectCommit::of(main))?
            }
            _ => self.view,
        };
        git.move_refs(&self.moves, WHY).git()?;
        let tree = git.tree_of(self.design.id()).git()?;
        self.keep.written_in(git, &tree)?.exclude(git)?;
        self.laying.lay(git)?;
        Ok(start)
    }
}

/// The code commits that the design main's commits name. Their code is the
/// work of jobs the design main describes, such as a squash that finish
/// merged a job's design for, so no author's import claims it.
pub(crate) fn described(git: &Git) -> Result<BTreeSet<CodeCommit>, ProjectError> {
    let (design_main, _) = mains();
    let Some(main) = git.ref_commit(&design_main).git()? else {
        return Ok(BTreeSet::new());
    };
    let mut code = BTreeSet::new();
    for logged in git.log::<CommitText, CommitMessage>(None, &main).git()? {
        code.extend(logged.message.code().iter().cloned());
    }
    Ok(code)
}

/// The message of a job branch commit, which says nothing of the design.
fn code_message(code: &Diff) -> NewMessage {
    let paths: Vec<&str> = code.keys().map(RepoPath::as_str).collect();
    if paths.len() <= 3 {
        NewMessage::new(&format!("Update {}", paths.join(", ")))
    } else {
        NewMessage::new(&format!("Update {} files", paths.len()))
    }
}

/// A land of a read commit onto a view, split as a tooled land makes it.
struct Planned {
    /// The outputs it changes, which land on the job branch.
    code: Diff,
    /// The local files it changes, which land on the job's design branch.
    local: Diff,
    /// The local files as git access moves them.
    files: Vec<FileMove>,
    /// What the files of the view and of the land keep local, together.
    keep: Keep,
    /// The land's files.
    tree: TreeId,
}

impl Local {
    /// The local design of the job whose design branch is `design`.
    pub(crate) fn new(design: RefName) -> Local {
        Local {
            design,
            last: Arc::default(),
        }
    }

    /// The commit the job's design branch is at.
    pub(crate) fn design_head(&self, git: &Git) -> Result<DesignCommit, ProjectError> {
        let head = git.ref_commit(&self.design).git()?;
        head.map(ProjectCommit::of)
            .ok_or_else(|| ProjectRefused::NoDesignBranch.into())
    }

    /// The view of the code commit `code` with the job's design.
    pub(crate) fn view_of(&self, git: &Git, code: &CodeCommit) -> Result<ViewCommit, ProjectError> {
        let laid = Laid {
            code: code.clone(),
            design: self.design_head(git)?,
        };
        self.view(git, laid)
    }

    /// The view of `laid`'s pair, built once while the pair holds.
    pub(crate) fn view(&self, git: &Git, laid: Laid) -> Result<ViewCommit, ProjectError> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((pair, read)) = last.as_ref()
            && *pair == laid
        {
            return Ok(read.clone());
        }
        let read = view(git, &laid.code, &laid.design)?;
        *last = Some((laid, read.clone()));
        Ok(read)
    }

    /// The code commit and the design commit the view `read` lays together.
    pub(crate) fn split(git: &Git, read: &ViewCommit) -> Result<Laid, ProjectError> {
        let not_a_view = || {
            ProjectError(ProjectFailed::NotAView {
                commit: read.clone(),
            })
        };
        let code = git.parent(read.id()).git()?.ok_or_else(not_a_view)?;
        let message = git.message::<CommitMessage>(read.id()).git()?;
        let design = message.design().cloned().ok_or_else(not_a_view)?;
        Ok(Laid {
            code: ProjectCommit::of(code),
            design,
        })
    }

    /// The commit and tree the job's design branch is at, and its local
    /// paths, as that design and the files of the code commit `code` say.
    fn design_at(
        &self,
        reader: &Reader,
        code: &CommitId,
    ) -> Result<(DesignCommit, TreeId, Keep), ProjectError> {
        let git = &reader.git;
        let design = self.design_head(git)?;
        let tree = git.tree_of(design.id()).git()?;
        let tracked = git.files(&git.tree_of(code).git()?, &RepoDir::TOP).git()?;
        let at = Snapshot::of(reader, tree.clone());
        let keep = Keep::of(at.design()?, &tracked);
        Ok((design, tree, keep))
    }

    /// What the job keeps local now.
    pub(crate) fn keep_now(&self, reader: &Reader) -> Result<Keep, ProjectError> {
        let head = head_of(&reader.git)?;
        self.design_at(reader, &head).map(|(_, _, keep)| keep)
    }

    /// Commits the job's local files on its design branch: those `paths`
    /// name, or else every one that differs from the branch. The branch moves
    /// only from the commit the files were read against.
    pub(crate) fn commit(
        &self,
        reader: &Reader,
        git: &GitWriter,
        message: Option<&CommitMessage>,
        paths: &[NamedPath],
    ) -> Result<DesignCommit, ProjectError> {
        let (design, tree, keep) = self.design_at(reader, &head_of(git)?)?;
        // Every file the design branch holds is local, with each untracked one the design keeps.
        let mut local: Vec<PathRule> = (git.files(&tree, &RepoDir::TOP).git()?.into_keys())
            .map(PathRule::file)
            .collect();
        local.extend(keep.rules());
        let asked: Vec<PathRule> = paths.iter().cloned().map(PathRule::named).collect();
        let diff = if asked.is_empty() {
            git.stored_edits(&tree, &[&local]).git()?
        } else {
            git.stored_edits(&tree, &[&asked, &local]).git()?
        };
        // A message that answers an event needs no file, as an empty git commit would carry it.
        if diff.is_empty() && !message.is_some_and(CommitMessage::answers_any) {
            return Err(ProjectRefused::NothingDiffers.into());
        }
        let names: Vec<&str> = diff.keys().map(RepoPath::as_str).collect();
        let message = match message {
            Some(message) => NewMessage::kept(message),
            None if names.is_empty() => NewMessage::new("Edit the answer"),
            None => NewMessage::new(&format!("Edit {}", names.join(", "))),
        };
        let tree = git.write_tree(Some(&tree), &diff).git()?;
        let next = message.commit(git, &tree, &[design.id()]).git()?;
        // The checkout's files hold the commit, so its record names it with the branch.
        let mut moves = vec![RefMove::Move {
            name: self.design.clone(),
            to: next.clone(),
            was: Some(design.id().clone()),
        }];
        moves.extend(lays(git, &tree));
        git.move_refs(&moves, WHY).git()?;
        Ok(ProjectCommit::of(next))
    }

    /// The local design files, the files of the places the design keeps, and
    /// the `shared` files, the checkout changed from the view `head`, which
    /// no commit holds.
    pub(crate) fn edited(
        repo: &Repository,
        head: &ViewCommit,
        shared: &[RepoPath],
    ) -> Result<Vec<RepoPath>, ProjectError> {
        let git = &repo.reader.git;
        let at = repo.at(head)?;
        let code = git.files(&repo.code_tree(head)?, &RepoDir::TOP).git()?;
        let kept = Keep::of(at.design()?, &code).written_in(git, at.tree())?;
        let mut within = vec![PathRule::dir(RepoDir::from(&FolderPath::top()))];
        within.extend(shared.iter().cloned().map(PathRule::file));
        within.extend(kept.places());
        git.edited(at.tree(), &within).git()
    }

    /// The land of `commit` onto the view `onto`, whose pair is `at`: the
    /// outputs it changes, its local files, and those files as git access
    /// moves them from the view's.
    fn planned(
        reader: &Reader,
        commit: &ReadCommit,
        onto: &ViewCommit,
        at: &Laid,
    ) -> Result<Planned, ProjectError> {
        let git = &reader.git;
        let (onto_tree, tree) = (
            git.tree_of(onto.id()).git()?,
            git.tree_of(commit.id()).git()?,
        );
        let tracked = git
            .files(&git.tree_of(at.code.id()).git()?, &RepoDir::TOP)
            .git()?;
        let keep_of = |tree: &TreeId| -> Result<Keep, ProjectError> {
            let files = Snapshot::of(reader, tree.clone());
            Ok(Keep::of(files.design()?, &tracked))
        };
        let keep = keep_of(&onto_tree)?.with(keep_of(&tree)?);
        let (mut code, mut local) = keep.split(git.diff(&onto_tree, &tree).git()?);
        // A file of a place the design no longer names is local still, as the design branch shows.
        let design_tree = git.tree_of(at.design.id()).git()?;
        for path in code.keys().cloned().collect::<Vec<_>>() {
            if git.file_at(&design_tree, &path).git()?.is_some()
                && let Some(file) = code.remove(&path)
            {
                local.insert(path, file);
            }
        }
        let mut files = Vec::new();
        for (path, now) in &local {
            files.push(FileMove {
                path: path.clone(),
                was: git.file_at(&onto_tree, path).git()?,
                earlier: Vec::new(),
                now: now.clone(),
            });
        }
        Ok(Planned {
            code,
            local,
            files,
            keep,
            tree,
        })
    }

    /// Lands `commit`, built on the view `onto`, as two commits: the outputs
    /// it changes on the job branch `branch`, and its local files on the
    /// job's design branch, whose message names the code commit. Git access
    /// lands the code commit with the local files as files git does not
    /// track, and moves the design branch and the `landed` mark of `refs`,
    /// which points at the view of the two, in the branch's transaction. The
    /// `next` mark names that view before, for [`Local::rest_moved`].
    pub(crate) fn land(
        &self,
        reader: &Reader,
        git: &GitWriter,
        branch: &BranchName,
        commit: &ReadCommit,
        onto: &ViewCommit,
        refs: &Refs,
    ) -> Result<Landing<ViewCommit>, ProjectError> {
        let head = git.head().git()?;
        let Some(code_head) = head.commit.filter(|_| head.branch.as_ref() == Some(branch)) else {
            return Ok(Landing::Stale);
        };
        let at = Laid {
            code: ProjectCommit::of(code_head),
            design: self.design_head(git)?,
        };
        if self.view(git, at.clone())? != *onto {
            return Ok(Landing::Stale);
        }
        let planned = Local::planned(reader, commit, onto, &at)?;
        let next = if planned.code.is_empty() {
            None
        } else {
            let tree = git
                .write_tree(Some(&git.tree_of(at.code.id()).git()?), &planned.code)
                .git()?;
            let message = code_message(&planned.code);
            Some(ProjectCommit::of(
                message.commit(git, &tree, &[at.code.id()]).git()?,
            ))
        };
        let code: CodeCommit = next.clone().unwrap_or_else(|| at.code.clone());
        let landed_as = NewMessage::kept(&git.message::<CommitMessage>(commit.id()).git()?)
            .with_code(&code, next.as_ref());
        let design_tree = git
            .write_tree(Some(&git.tree_of(at.design.id()).git()?), &planned.local)
            .git()?;
        let design = landed_as
            .commit(git, &design_tree, &[at.design.id()])
            .git()?;
        let laid = Laid {
            code: code.clone(),
            design: ProjectCommit::of(design.clone()),
        };
        let view = self.view(git, laid)?;
        let mut with = vec![
            RefMove::Move {
                name: self.design.clone(),
                to: design,
                was: Some(at.design.id().clone()),
            },
            RefMove::Point {
                name: refs.landed.clone(),
                to: view.id().object(),
            },
            RefMove::Delete {
                name: refs.next.clone(),
            },
        ];
        with.extend(lays(git, &design_tree));
        let next = RefMove::Point {
            name: refs.next.clone(),
            to: view.id().object(),
        };
        git.move_refs(&[next], crate::journal::WHY).git()?;
        let exclude = planned.keep.written_in(git, &planned.tree)?.rules();
        let moving = Land {
            change: code.id(),
            onto: at.code.id(),
            branch,
            files: &planned.files,
            exclude: &exclude,
            with: &with,
            why: crate::journal::WHY,
        };
        Ok(git.land(&moving).git()?.map(|()| view))
    }

    /// Whether a land of the view `next`, built on the view `onto`, moved its
    /// first ref, with the job branch now at `tip`; the refs of `refs` and the
    /// design branch that were left then move after it. A land that changes no
    /// code moves the design branch first.
    pub(crate) fn rest_moved(
        &self,
        git: &GitWriter,
        tip: &CommitId,
        next: &ViewCommit,
        onto: &ViewCommit,
        refs: &Refs,
    ) -> Result<bool, ProjectError> {
        let (now, was) = (Local::split(git, next)?, Local::split(git, onto)?);
        let design = self.design_head(git)?;
        let follows = git.is_ancestor(now.design.id(), design.id()).git()?;
        let begun = if now.code == was.code {
            follows
        } else {
            git.is_ancestor(now.code.id(), tip).git()?
        };
        if !begun {
            return Ok(false);
        }
        let mut moves = vec![RefMove::Point {
            name: refs.landed.clone(),
            to: next.id().object(),
        }];
        if !follows {
            moves.push(RefMove::Move {
                name: self.design.clone(),
                to: now.design.id().clone(),
                was: Some(was.design.id().clone()),
            });
        }
        // A design branch that went on since then has its own tree laid.
        if !follows || design == now.design {
            moves.extend(lays(git, &git.tree_of(now.design.id()).git()?));
        }
        moves.push(RefMove::Delete {
            name: refs.next.clone(),
        });
        git.move_refs(&moves, crate::journal::WHY).git()?;
        Ok(true)
    }

    /// Brings the checkout back from a land of `commit`, built on the view
    /// `onto`, that did not move, by the rule git access moved it: its
    /// outputs by git's two-way checkout, and each local file that holds what
    /// the land wrote back to `onto`'s. A refusal names a person's edits in
    /// the way.
    pub(crate) fn undo(
        reader: &Reader,
        git: &GitWriter,
        commit: &ReadCommit,
        onto: &ViewCommit,
    ) -> Result<Option<Refusal>, ProjectError> {
        let at = Local::split(git, onto)?;
        let planned = Local::planned(reader, commit, onto, &at)?;
        let code_tree = git
            .write_tree(Some(&git.tree_of(at.code.id()).git()?), &planned.code)
            .git()?;
        git.undo_land(&code_tree, at.code.id(), &planned.files)
            .git()
    }

    /// What finish does with the design of the job on `branch`, as `design`
    /// asks. A drop drops it. A merge needs the job's code on a default branch, and
    /// the job's design then merges into the design main in a commit that
    /// names that code commit, with the conflicts of a merge resolved in
    /// `resolve`. `carried` is the code commit the job's record describes,
    /// which the next job imports from.
    pub(crate) fn finish(
        &self,
        repo: &Repository,
        branch: &BranchName,
        design: DesignAtFinish,
        carried: &CodeCommit,
        resolve: &Path,
    ) -> Result<Finish, ProjectError> {
        let git = &repo.reader.git;
        let Some(job) = git.ref_commit(&self.design).git()? else {
            return Ok(Finish::Nothing);
        };
        match design {
            DesignAtFinish::Drop => return Ok(Finish::Drop),
            DesignAtFinish::Merge => {}
        }
        // The job branch, not HEAD, which may sit on the default branch by now.
        let Some(code) = repo.merged(&repo.tip_of(branch)?)? else {
            return Err(ProjectRefused::NotMerged {
                branch: branch.clone(),
                defaults: repo.defaults.names().to_vec(),
            }
            .into());
        };
        let (design_main, code_main) = mains();
        let main = git.ref_commit(&design_main).git()?;
        let at = |tree: TreeId| Snapshot::of(&repo.reader, tree);
        let empty = || git.write_tree(None, &Diff::new());
        // The first finish merges the job's design onto an empty main, so the main takes every table as a merge does.
        let (ours, base) = match &main {
            Some(main) if git.is_ancestor(&job, main).git()? => return Ok(Finish::Nothing),
            Some(main) => {
                let base = match git.merge_base(main, &job).git()? {
                    Some(base) => git.tree_of(&base).git()?,
                    None => empty().git()?,
                };
                (at(git.tree_of(main).git()?), at(base))
            }
            None => (at(empty().git()?), at(empty().git()?)),
        };
        let theirs = at(git.tree_of(&job).git()?);
        // A person resolves in copies what the merge does not take, which a later finish takes in place of git's merge of them.
        let brought = match ours.merged_as(LABELS, &base, &theirs, &Settled::default())? {
            Ok(brought) => brought,
            Err((first, merged)) => {
                let paths = first.paths();
                let pair = (main.as_ref(), &job);
                let resolved = resolved(git, resolve, pair, &merged, &paths)?;
                match ours.merged_as(LABELS, &base, &theirs, &resolved)? {
                    Ok(brought) => brought,
                    Err((why, _)) => {
                        return Err(ProjectRefused::Untaken {
                            paths: why.paths(),
                            resolve: resolve.to_path_buf(),
                        }
                        .into());
                    }
                }
            }
        };
        let tree = ours.tree_with(&brought)?;
        let parents: Vec<&CommitId> = main.iter().chain([&job]).collect();
        let message = NewMessage::new(&format!("Merge the design of {}", branch.as_str()))
            .with_code(&code, None);
        let commit = message.commit(git, &tree, &parents).git()?;
        Ok(Finish::Merge {
            main: main.map(ProjectCommit::of),
            code_main: git.ref_commit(&code_main).git()?.map(ProjectCommit::of),
            commit: ProjectCommit::of(commit),
            code,
            carried: carried.clone(),
        })
    }

    /// Does what finish chose with the job's design, which a merge whose
    /// refs already moved has done, and deletes the job's design branch in the
    /// same transaction. A design branch that holds a commit neither the finish
    /// read nor the design main holds refuses it. Then the job's own checkout, and the main
    /// checkout at `main` unless it runs another job, each lays the design
    /// main as a [`Laying`] does, when git access laid a design in it before;
    /// a dropped design leaves them so. A checkout git access laid nothing in
    /// holds only the person's own files, and its follow says it laid nothing.
    pub(crate) fn apply(
        &self,
        reader: &Reader,
        git: &GitWriter,
        main: &Resolved,
        finish: Finish,
    ) -> Result<DesignFinished, ProjectError> {
        let (design_main, code_main_ref) = mains();
        let main_at = git.ref_commit(&design_main).git()?;
        let job = git.ref_commit(&self.design).git()?;
        let main_holds = |commit: &CommitId| match &main_at {
            Some(at) => git.is_ancestor(commit, at).git(),
            None => Ok(false),
        };
        let mut moves = Vec::new();
        // The job's design as the finish read it. Its branch goes only from there, so a commit made since stays.
        let (end, read) = match finish {
            Finish::Merge {
                main,
                code_main,
                commit,
                code,
                carried,
            } => {
                // The design main may have moved on from a merge that an earlier apply moved it to.
                let applied = main_holds(commit.id())?;
                let was = code_main.map(|code| code.id().clone());
                if !applied {
                    moves.push(RefMove::Move {
                        name: design_main.clone(),
                        to: commit.id().clone(),
                        was: main.as_ref().map(|main| main.id().clone()),
                    });
                }
                if !applied || git.ref_commit(&code_main_ref).git()? == was {
                    moves.push(RefMove::Move {
                        name: code_main_ref.clone(),
                        to: carried.id().clone(),
                        was,
                    });
                }
                // The merge's parents are the design main it is built on, if there was one, then the job's design.
                let merged = git.parents(commit.id()).git()?.pop();
                (DesignEnded::merged(DesignMerge { commit, code }), merged)
            }
            Finish::Drop => (DesignEnded::DROPPED, job.clone()),
            Finish::Nothing => (DesignEnded::NOTHING, None),
        };
        if let Some(was) = job {
            // A restart gives a job whose design branch went one at the design main, which loses nothing.
            if read.as_ref() != Some(&was) && !main_holds(&was)? {
                return Err(ProjectRefused::JobDesignMoved.into());
            }
            moves.push(RefMove::DeleteFrom {
                name: self.design.clone(),
                was,
            });
        }
        git.move_refs_or(&moves, WHY, ProjectError::from_git, || {
            ProjectRefused::DesignMainMoved.into()
        })?;
        let mut follows = Vec::new();
        if let Some(design_main) = git.ref_commit(&mains().0).git()? {
            let to = git.tree_of(&design_main).git()?;
            let mut roots = vec![git.root().to_path_buf()];
            // A main checkout that runs another job keeps that job's design.
            let runs = git
                .ref_commit(&job_design(JobHash::of(main)))
                .git()?
                .is_some();
            if job_design(JobHash::of(main)) != self.design && !runs {
                roots.push(main.to_path_buf());
            }
            for root in roots {
                // The refs have moved, so a failure here is told and finish still ends the job.
                let took = (git.checkout(&root))
                    .map_err(ProjectError::from_git)
                    .and_then(|checkout| {
                        if laid_in(&checkout)?.is_none() {
                            return Ok(Took::UNLAID);
                        }
                        let laying = Laying::of(reader, &checkout, &to)?;
                        laying.lay(&checkout).map(Took::laid)
                    })
                    .unwrap_or_else(|err| Took::failed(fair_base::SaidFailure::of(&err)));
                follows.push(CheckoutFollow {
                    checkout: root,
                    took,
                });
            }
        }
        Ok(DesignFinished { end, follows })
    }
}

/// The file in a resolve directory that names the merge its copies are of.
const RESOLVING: &str = ".merging";

/// The merge a resolve directory's copies are of, as its `.merging` record holds it: the design main, none before the first finish, the job's design, and the paths in conflict.
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Merging {
    main: Option<CommitId>,
    job: CommitId,
    paths: Vec<RepoPath>,
}

/// The files at `paths` of the design merge of `pair`, the design main and
/// the job's design, which its merged tree `tree` does not take, once a
/// person resolved them in the directory `resolve`. The first finish writes
/// there a copy of each such file as the merge wrote it, with git's conflict
/// markers, and names the merge. A later finish of the same merge takes
/// each copy as the person left it, and a copy they removed removes its
/// file; a copy of the ties table or the confirmations only as a table it reads as. A copy that still holds markers, or a table that does not read, holds the finish. The copies of a
/// merge that moved on stay beside the new ones, for the person to take
/// resolutions from.
fn resolved(
    git: &Git,
    resolve: &Path,
    pair: (Option<&CommitId>, &CommitId),
    tree: &TreeId,
    paths: &[RepoPath],
) -> Result<Settled, ProjectError> {
    let merging = Merging {
        main: pair.0.cloned(),
        job: pair.1.clone(),
        paths: paths.to_vec(),
    };
    let record = resolve.join(RESOLVING);
    if record.read_record::<Merging>().ok().flatten().as_ref() != Some(&merging) {
        // Copies of each earlier merge stay for the person, since they may hold resolutions.
        let earlier = if Disk::exists(resolve) {
            let last = (Repository::earlier_resolves(resolve).into_iter())
                .map(|(set, _)| set)
                .max();
            let earlier = Repository::earlier_resolve(resolve, Earlier::after(last))
                .ok_or_else(|| io(resolve, &std::io::ErrorKind::InvalidInput.into()))?;
            Disk::rename(resolve, &earlier)?;
            Some(earlier)
        } else {
            None
        };
        for path in paths {
            let at = resolve.join(path.as_str());
            if let Some(file) = git.file_at(tree, path).git()? {
                if let Some(dir) = at.parent() {
                    Disk::make_dir(dir)?;
                }
                git.write_out(&file.blob, &at).git()?;
            }
        }
        Disk::make_dir(resolve)?;
        record.write_record(&merging)?;
        return Err(ProjectRefused::Conflicts {
            paths: paths.to_vec(),
            resolve: resolve.to_path_buf(),
            earlier,
        }
        .into());
    }
    let mut settled = Settled::default();
    let mut marked = Vec::new();
    for path in paths {
        let at = resolve.join(path.as_str());
        let blob = match FileStream::open(&at) {
            Ok(copy) => Some(git.write_file(copy).git()?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(io(&at, &err)),
        };
        let file = (blob.clone()).map(|blob| TreeFile {
            mode: FileMode::File,
            blob,
        });
        match settled.file(path.clone(), file) {
            Ok(()) if *path == confirmed_path() => {
                if let Some(blob) = &blob
                    && git.read::<ConfirmedTable>(blob).git()?.present().is_err()
                {
                    marked.push(path.clone());
                }
            }
            Ok(()) => {
                if let Some(blob) = &blob
                    && git
                        .read::<Marked>(blob)
                        .git()?
                        .present()
                        .ok()
                        .flatten()
                        .is_some_and(|Marked(held)| held)
                {
                    marked.push(path.clone());
                }
            }
            Err(ties) => match blob {
                None => settled.ties(TiesTable::default()),
                Some(blob) => match git.read::<TiesTable>(&blob).git()?.present() {
                    Ok(Some(table)) => settled.ties(table),
                    Ok(None) | Err(_) => marked.push(ties),
                },
            },
        }
    }
    if !marked.is_empty() {
        return Err(ProjectRefused::MarkersLeft {
            paths: marked,
            resolve: resolve.to_path_buf(),
        }
        .into());
    }
    Ok(settled)
}

/// Each checkout's own record of the design tree git access last laid in
/// its local files, which goes with the checkout.
const LAID: RefName = fair_base::fixed!(RefName, "refs/worktree/fair/laid");

/// Where the repository keeps each checkout's laid tree from git's gc, by
/// the checkout's hash, since gc keeps no linked checkout's own refs.
pub(crate) const LAID_KEPT: RefName = fair_base::fixed!(RefName, "refs/fair/design/laid");

/// The ref that keeps the tree laid in the checkout whose hash is `job` from gc.
pub(crate) fn kept_laid(job: JobHash) -> RefName {
    LAID_KEPT.join(&RefStep::from(job.hash()))
}

/// The design tree git access last laid in the local files of the checkout
/// `checkout` reads: the base of every merge into them, and none in a
/// checkout it laid none in.
fn laid_in(checkout: &Git) -> Result<Option<TreeId>, ProjectError> {
    checkout.ref_tree(&LAID).git()
}

/// The record that git access laid `tree` in the local files of the
/// checkout `checkout` reads, as `(ref, target)` pairs for [`GitWriter::lay`].
fn lays_points(checkout: &Git, tree: &TreeId) -> [(RefName, fair_base::ObjectId); 2] {
    let kept = kept_laid(JobHash::of(checkout.root()));
    [LAID, kept].map(|name| (name, tree.object()))
}

/// The record that git access laid `tree` in the local files of the
/// checkout `checkout` reads, which moves in the step that lays them.
fn lays(checkout: &Git, tree: &TreeId) -> [RefMove; 2] {
    lays_points(checkout, tree).map(|(name, to)| RefMove::Point { name, to })
}

/// The local files of one checkout as git access lays a design tree in
/// them, outside a land, and the tree its record names once they are laid:
/// the person's edits since the tree the record names, or since none, merged
/// onto the design by [`Snapshot::merged`], so their text and the keys either
/// side minted reach the checkout as the language takes them. A file the
/// person changed that the design did not change since keeps their text. A
/// file whose edit does not merge, or does not read, stays as the person
/// left it, and the record keeps its base for it, so the next laying tries
/// it again; it holds back no other file. Where any edit is not taken,
/// each table the person changed is written as its rows merge by
/// [`Snapshot::tables_merged`], never left, and the record names the
/// design's table, but a table the person left holding conflict markers or
/// an ids line that does not read, which stays as they left it. A file the
/// checkout lacks that the base held is a removal.
struct Laying {
    /// The files git access moves.
    files: Vec<FileMove>,
    /// The tree the record names once they moved.
    tree: TreeId,
    /// The files whose edits do not merge, which stay as they are.
    left: Vec<RepoPath>,
    /// The tables written with both sides' rows that the merge does not take: a link both changed, between conflict markers, or a key the language refuses.
    unsettled: Vec<RepoPath>,
}

impl Laying {
    /// The laying of the design tree `to` in the checkout `checkout` reads, a read alone.
    fn of(reader: &Reader, checkout: &Git, to: &TreeId) -> Result<Laying, ProjectError> {
        let git = &reader.git;
        let base = match laid_in(checkout)? {
            Some(base) if base == *to => return Ok(Laying::held(base)),
            Some(base) => base,
            None => git.write_tree(None, &Diff::new()).git()?,
        };
        let was = git.files(&base, &RepoDir::TOP).git()?;
        let now = git.files(to, &RepoDir::TOP).git()?;
        let mut local: Vec<PathRule> = (was.keys().chain(now.keys()).cloned())
            .map(PathRule::file)
            .collect();
        local.push(PathRule::ending(FAIR_EXT));
        let edits = checkout.stored_edits(&base, &[&local]).git()?;
        let (ours, laid) = (
            Snapshot::of(reader, to.clone()),
            Snapshot::of(reader, base.clone()),
        );
        let mut left: BTreeSet<RepoPath> = BTreeSet::new();
        let mut unsettled: BTreeSet<RepoPath> = BTreeSet::new();
        let merged = loop {
            let taken: Diff = (edits.iter())
                .filter(|(path, _)| !left.contains(*path))
                .map(|(path, file)| (path.clone(), file.clone()))
                .collect();
            let theirs = Snapshot::of(reader, git.write_tree(Some(&base), &taken).git()?);
            let why = match ours.merged(&laid, &theirs)? {
                Ok(edit) => break git.files(&ours.tree_with(&edit)?, &RepoDir::TOP).git()?,
                Err(why) => why.paths(),
            };
            if taken.is_empty() {
                return Err(ProjectRefused::Unfollowed { paths: why }.into());
            }
            // A refusal of files the person did not edit leaves every edit.
            let edited: Vec<RepoPath> = why
                .into_iter()
                .filter(|path| taken.contains_key(path))
                .collect();
            if edited.is_empty() {
                left.extend(taken.into_keys());
            } else {
                let tables = (edited.iter()).filter(|path| DesignFile::merges_as_rows(path));
                unsettled.extend(tables.cloned());
                left.extend(edited);
            }
        };
        let every_edit = left.is_empty();
        // A table is left only where it does not read and can hold no marks: where the merge did not take every edit, each other table the person changed is written as its rows merge.
        left.retain(|path| !merges_as_rows(path));
        let mut merged = merged;
        if !every_edit {
            let person = Snapshot::of(reader, git.write_tree(Some(&base), &edits).git()?);
            if ours.confirmed_merged(&laid, &person)?.is_err() {
                left.insert(confirmed_path());
            }
            let (rows, marked) = ours.tables_merged(LAYING, &laid, &person, &Settled::default())?;
            for (path, file) in (rows.into_iter()).filter(|(path, _)| edits.contains_key(path)) {
                match file {
                    Some(file) => merged.insert(path, file),
                    None => merged.remove(&path),
                };
            }
            unsettled.extend(marked);
        }
        let paths: BTreeSet<&RepoPath> = (was.keys())
            .chain(now.keys())
            .chain(merged.keys())
            .chain(edits.keys())
            .collect();
        let mut files = Vec::new();
        for path in paths {
            let edited = edits.get(path);
            if left.contains(path) || (edited.is_some() && was.get(path) == now.get(path)) {
                continue;
            }
            files.push(FileMove {
                path: path.clone(),
                was: None,
                earlier: (was.get(path).into_iter())
                    .chain(edited.and_then(Option::as_ref))
                    .map(|file| file.blob.clone())
                    .collect(),
                now: merged.get(path).cloned(),
            });
        }
        let tree = if left.is_empty() {
            to.clone()
        } else {
            let kept: Diff = (left.iter())
                .map(|path| (path.clone(), was.get(path).cloned()))
                .collect();
            git.write_tree(Some(to), &kept).git()?
        };
        Ok(Laying {
            files,
            tree,
            left: left.into_iter().collect(),
            unsettled: unsettled.into_iter().collect(),
        })
    }

    /// The laying of `tree`, which the checkout's local files already hold.
    fn held(tree: TreeId) -> Laying {
        Laying {
            files: Vec::new(),
            tree,
            left: Vec::new(),
            unsettled: Vec::new(),
        }
    }

    /// The files it does not lay as the design holds them: those left, then the tables unsettled.
    fn refused(&self) -> Vec<RepoPath> {
        self.left.iter().chain(&self.unsettled).cloned().collect()
    }

    /// Moves its files in the checkout `checkout` writes, then the record;
    /// gives the paths a person changed meanwhile, which stay as they are.
    fn lay(self, checkout: &GitWriter) -> Result<Followed, ProjectError> {
        let kept = checkout
            .lay(&self.files, &lays_points(checkout, &self.tree), WHY)
            .git()?;
        Ok(Followed {
            kept,
            left: self.left,
            unsettled: self.unsettled,
        })
    }
}
