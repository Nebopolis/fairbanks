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

use crate::journal::Refs;
use crate::read::{Reader, TreeFiles, add_design, design_file, design_text};
use crate::repository::Earlier;
use crate::{
    CheckoutFollow, CodeCommit, CommitMessage, CommitText, DesignAtFinish, DesignCommit,
    DesignEnded, DesignFinished, DesignMerge, Diff, FileMode, Followed, JobHash, Laid, Landing,
    Mode, NewMessage, PathRule, ProjectCommit, ProjectError, ProjectFailed, ProjectRefused,
    ReadCommit, RefName, RefStep, Refusal, Repository, Settled, SharedDir, Snapshot, Took,
    TreeFile, ViewCommit,
};
use fair_ties::TiesTable;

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
    todo!()
}

/// Whether a person's copy of a file still holds git's conflict markers, read in place.
struct Marked(bool);

impl Format for Marked {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Marked, Fault> {
        todo!()
    }
}

/// The refs of the design main and the code main.
fn mains() -> (RefName, RefName) {
    todo!()
}

/// Whether `design` makes a project: any `.fair` file.
pub(crate) fn is_project(design: &Design) -> bool {
    todo!()
}

/// The commit HEAD is at, refused before the first commit.
pub(crate) fn head_of(git: &Git) -> Result<CommitId, ProjectError> {
    todo!()
}

/// The view of the code commit `code` with the design commit `design` laid
/// over it: a commit on `code` whose tree adds the design's files, fixed by
/// the pair.
pub(crate) fn view(
    git: &Git,
    code: &CodeCommit,
    design: &DesignCommit,
) -> Result<ViewCommit, ProjectError> {
    todo!()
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
        todo!()
    }

    /// The paths of both.
    fn with(mut self, other: Keep) -> Keep {
        todo!()
    }

    /// The rules that name what it keeps, each in the one form git access reads a rule.
    pub(crate) fn rules(&self) -> Vec<PathRule> {
        todo!()
    }

    /// The rules of the places it keeps.
    fn places(&self) -> impl Iterator<Item = PathRule> {
        todo!()
    }

    /// The same paths with only the places `tree` holds a file of, so that
    /// no exclude line hides a file the job has not written.
    fn written_in(&self, git: &Git, tree: &TreeId) -> Result<Keep, ProjectError> {
        todo!()
    }

    /// Adds a line for each of its rules to the local exclude file.
    fn exclude(&self, git: &GitWriter) -> Result<(), ProjectError> {
        todo!()
    }

    /// The outputs of a diff, then its local files.
    fn split(&self, diff: Diff) -> (Diff, Diff) {
        todo!()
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
    todo!()
}

/// What the committed design `design` keeps local beside the job branch's
/// files `tracked`, refused unless its settings say tooled.
fn committed(
    reader: &Reader,
    design: &DesignCommit,
    branch: &RefName,
    tracked: &BTreeMap<RepoPath, TreeFile>,
) -> Result<Keep, ProjectError> {
    todo!()
}

/// The design the checkout's untracked design files hold, with those files
/// as they were read, each once, when it is a project whose settings say
/// tooled: what a first start commits as the design main.
fn untracked_design(reader: &Reader) -> Result<Option<(Design, CheckoutFiles)>, ProjectError> {
    todo!()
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
        todo!()
    }
}

impl Prepared {
    /// Writes what the start needs, once every check of the start passed:
    /// its refs in one transaction, then the local exclude lines, and the
    /// checkout's laying of the job's design. Gives the view of the code main with
    /// the design main laid over it, as they were, which a checkout with no
    /// tip on record takes as its tip, or else the view the check read.
    pub(crate) fn take(self, git: &GitWriter) -> Result<ViewCommit, ProjectError> {
        todo!()
    }
}

/// The code commits that the design main's commits name. Their code is the
/// work of jobs the design main describes, such as a squash that finish
/// merged a job's design for, so no author's import claims it.
pub(crate) fn described(git: &Git) -> Result<BTreeSet<CodeCommit>, ProjectError> {
    todo!()
}

/// The message of a job branch commit, which says nothing of the design.
fn code_message(code: &Diff) -> NewMessage {
    todo!()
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
        todo!()
    }

    /// The commit the job's design branch is at.
    pub(crate) fn design_head(&self, git: &Git) -> Result<DesignCommit, ProjectError> {
        todo!()
    }

    /// The view of the code commit `code` with the job's design.
    pub(crate) fn view_of(&self, git: &Git, code: &CodeCommit) -> Result<ViewCommit, ProjectError> {
        todo!()
    }

    /// The view of `laid`'s pair, built once while the pair holds.
    pub(crate) fn view(&self, git: &Git, laid: Laid) -> Result<ViewCommit, ProjectError> {
        todo!()
    }

    /// The code commit and the design commit the view `read` lays together.
    pub(crate) fn split(git: &Git, read: &ViewCommit) -> Result<Laid, ProjectError> {
        todo!()
    }

    /// The commit and tree the job's design branch is at, and its local
    /// paths, as that design and the files of the code commit `code` say.
    fn design_at(
        &self,
        reader: &Reader,
        code: &CommitId,
    ) -> Result<(DesignCommit, TreeId, Keep), ProjectError> {
        todo!()
    }

    /// What the job keeps local now.
    pub(crate) fn keep_now(&self, reader: &Reader) -> Result<Keep, ProjectError> {
        todo!()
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
        todo!()
    }

    /// The local design files, the files of the places the design keeps, and
    /// the `shared` files, the checkout changed from the view `head`, which
    /// no commit holds.
    pub(crate) fn edited(
        repo: &Repository,
        head: &ViewCommit,
        shared: &[RepoPath],
    ) -> Result<Vec<RepoPath>, ProjectError> {
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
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
/// file; the ties table's copy only as a table it reads as. A copy that still holds markers holds the finish. The copies of a
/// merge that moved on stay beside the new ones, for the person to take
/// resolutions from.
fn resolved(
    git: &Git,
    resolve: &Path,
    pair: (Option<&CommitId>, &CommitId),
    tree: &TreeId,
    paths: &[RepoPath],
) -> Result<Settled, ProjectError> {
    todo!()
}

/// Each checkout's own record of the design tree git access last laid in
/// its local files, which goes with the checkout.
const LAID: RefName = fair_base::fixed!(RefName, "refs/worktree/fair/laid");

/// Where the repository keeps each checkout's laid tree from git's gc, by
/// the checkout's hash, since gc keeps no linked checkout's own refs.
pub(crate) const LAID_KEPT: RefName = fair_base::fixed!(RefName, "refs/fair/design/laid");

/// The ref that keeps the tree laid in the checkout whose hash is `job` from gc.
pub(crate) fn kept_laid(job: JobHash) -> RefName {
    todo!()
}

/// The design tree git access last laid in the local files of the checkout
/// `checkout` reads: the base of every merge into them, and none in a
/// checkout it laid none in.
fn laid_in(checkout: &Git) -> Result<Option<TreeId>, ProjectError> {
    todo!()
}

/// The record that git access laid `tree` in the local files of the
/// checkout `checkout` reads, as `(ref, target)` pairs for [`GitWriter::lay`].
fn lays_points(checkout: &Git, tree: &TreeId) -> [(RefName, fair_base::ObjectId); 2] {
    todo!()
}

/// The record that git access laid `tree` in the local files of the
/// checkout `checkout` reads, which moves in the step that lays them.
fn lays(checkout: &Git, tree: &TreeId) -> [RefMove; 2] {
    todo!()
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
        todo!()
    }

    /// The laying of `tree`, which the checkout's local files already hold.
    fn held(tree: TreeId) -> Laying {
        todo!()
    }

    /// The files it does not lay as the design holds them: those left, then the tables unsettled.
    fn refused(&self) -> Vec<RepoPath> {
        todo!()
    }

    /// Moves its files in the checkout `checkout` writes, then the record;
    /// gives the paths a person changed meanwhile, which stay as they are.
    fn lay(self, checkout: &GitWriter) -> Result<Followed, ProjectError> {
        todo!()
    }
}
