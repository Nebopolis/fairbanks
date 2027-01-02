//! A project in a repository: its two layouts, native and tooled, the
//! files and design at a revision, the tool's settings read typed from
//! the design's `meta/settings.toml` and this machine's from the runtime folder,
//! its commit message format, the job's land journal, the join of design, deliverables, ties and code that
//! views and the design check read, and the project's own findings of a
//! revision. A project's deliverables and checks are design, read through
//! `fair-lang` over the kinds of the targets in use. It holds no job state,
//! runs no layer and joins no check: the layers in use reach it only through
//! those kinds.
//!
//! A commit of the project is one of three kinds, and only this crate makes
//! one: a [`ReadCommit`] holds the project's whole files, a [`CodeCommit`]
//! is a commit of the job branch, and a [`DesignCommit`] one of the job's
//! design. Natively the three are one commit; in tooled mode a read commit
//! is a view that lays a design commit over a code commit. The layout is
//! the one place that turns one kind into another (`Repository::read_of`,
//! `Repository::laid`). A read of history takes the kind it walks, so a
//! raw read of a view does not compile.
//!
//! A [`Writer`] borrows the repository and the claim on its checkout, and
//! the writes are its methods. A land is git access's `fair_git` land in
//! both layouts: in tooled mode the job's local files move with it as files
//! git does not track, so one land refuses, moves and undoes for both, and
//! a [`Refusal`] is always git access's. A land's `landed` mark moves in the
//! same ref transaction as the branch, so a restart reads a begun land back
//! from refs alone. What the project's caller lands for is the caller's: a
//! cause trailer holds the commits a reading read or a reason of the
//! caller's type, and this crate keeps the trailer's format. The values this
//! crate gives git and names nowhere else, a caller's folders among them,
//! come from the caller's [`Opening`]. A [`Writer`] is made under git
//! access's [`Claim`] on the checkout, and the runtime folder is
//! foundation's `fair_base::RuntimeDir`.
//!
//! The methods of each type sit in the module of what they do: `repository`
//! opens and starts a repository and reads its read commits, `layouts`
//! converts between the kinds, `history` walks a line, `writer` and `journal`
//! write, `snapshot`, `worktree` and `folder` read files, and `ask`
//! and `check` read the join. `scratch` makes and lists scratch spaces, and
//! `promote` takes their nodes into a project's design.

#![deny(
    dead_code,
    unreachable_pub,
    unnameable_types,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]

use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clap::{Subcommand, ValueEnum};
use fair_base::{
    BranchName, Cell, CommitId, DesignPath, FieldsSchema, JobHash, ModelName, Name, NodeKey,
    RepoPath, RuntimeDir, Unreadable,
};
use serde::Deserialize;

/// The design tool's reads that join the design with its ties and code, and the text the tool prints of each.
mod account;
mod ask;
/// The project's own findings of a revision: the declared checks' names, the ties table, and a file that does not read.
mod check;
/// A commit of the project of one kind: its id, its text and its saved form.
mod commit;
mod confirming;
/// The typed writes of a tree, and what a worker's files are read as.
mod edits;
/// What a failure and a refusal say to a person.
mod error;
/// A project read from a design folder on disk that is no repository.
mod folder;
/// A line's history: its commits, and what one commit of a line changed by its own diff.
mod history;
/// The ids and names of the project with one parse each: a job, a land's key, a check and a model.
mod ids;
/// Pinned cross-project world-contract imports declared in the design's `meta/settings.toml`.
mod imports;
/// The land journal: the refs a land writes, the move with its `landed` mark, and the read-back after a restart.
mod journal;
/// The two layouts, and the conversions between the kinds of commit.
mod layouts;
/// This machine's settings, read from the runtime folder.
mod machine;
/// Git's merge of a design's tables by row, and the config that has git run it.
mod merging;
/// Commit messages as a stored format, with their trailers read once.
mod message;
/// The small changes of a design that nothing it claims notices.
mod poke;
/// Named nodes of a scratch space taken into a project's design.
mod promote;
/// What a project's files are read over, and the facts read of one set of files once each.
mod read;
/// A repository opened or started, and its reads of read commits and of a checkout.
mod repository;
/// The design tool's answer and its refusals, as text and as JSON, and the one write of a design folder's files.
mod said;
/// Design projects that ship nothing, made beside the projects they reason over.
mod scratch;
/// The tool's own settings, read typed at the edge.
mod settings;
/// The shared folder beside the design, its one owner.
mod shared;
/// The project as one tree holds it.
mod snapshot;
/// What a worker or a person states, which the protocol and the engine both name.
mod stated;
/// Cross-deliverable design surface projection with live upstream tied signatures and downstream caller examples.
mod surface;
#[cfg(test)]
mod tests;
/// The ties table as the join reads it.
mod ties;
/// The design tool's words read into a typed request, and how the command line reads a compare's candidates.
mod tool;
/// The design tool's writes of the ties table.
mod tying;
/// A checkout of the repository: its files as they stand, and a check checkout written from a tree.
mod worktree;
/// The writes of a job's checkout, each under its claim.
mod writer;

pub use edits::Stored;
pub use edits::WorkerEdit;
pub use edits::{TreeEdit, UntakenWrite};
pub use fair_checkout::Claim;
pub(crate) use fair_git::{Defaults, GitError, RefName, RefStep};
pub use fair_git::{
    Diff, DiffText, EnvMark, FileMode, GitCaller, Identity, Landing, Patch, PathRule, Refusal, Rev,
    Stat, TreeFile,
};

pub use confirming::{Compared, Due, confirmed_path};
pub(crate) use confirming::{ConfirmArgs, Confirmed, Stale, Uncompared};
pub use folder::{DesignWrites, FolderLift, IndexFile, NoBase};
pub use machine::OrchestratorCommand;
pub use merging::{
    MergeOf, MergeSetup, MergedTable, TableMerge, keep_merging_by_row, merge_by_row, merge_table,
    merges_as_rows,
};
pub use message::CommitText;
pub use message::{AnswerTrailer, NewMessage};
pub(crate) use poke::PokeArgs;
pub use promote::{Promoted, Promoting};
pub(crate) use said::Overlay;
pub use said::{ToolRefused, ToolSaid};
pub use scratch::{
    HeldCodebase, HostStands, ListedScratch, MadeScratch, NewScratch, ScratchRefused,
};
pub use stated::{
    Departures, DesignAtFinish, FindingAt, Given, NonBlankWords, Report, StatedTie, StatedTies,
    Submitted,
};
pub use tool::Outlines;
pub(crate) use tool::{EditCall, NamedCodeFile, NamedScope, SettleRow};
pub(crate) use tying::{TieArgs, TieRefused, TiesChanged};

use fair_lang::{DoubtedTarget, EditRequest, LayerName, NodeName, Std, TopicWord};
pub use fair_lift::{LeftOut, LiftKinds, LiftReach, LiftScope, ModulePath};
use fair_ties::{CodeDeliverable, TiesTable};

/// The codes of the `project` kind, which the project states of its declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, fair_base::Codes)]
#[codes(word = "project")]
pub(crate) enum ProjectCode {
    /// A file of the project that a layer reads does not read, so the layer states nothing of its deliverable.
    #[codes(code = "unread", severity = Error)]
    Unread,
    /// What the design rests on in a project it imports does not stand in that project's own check.
    #[codes(code = "import", severity = Error)]
    Import,
}

#[derive(Clone, Debug, PartialEq, Eq, fair_base::Is)]
#[is(on = ProjectError)]
pub(crate) enum ProjectFailed {
    /// Git access failed or refused: git failed, a file it read does not decode, no repository holds a directory, or a writer's claim is on another checkout, as git access's error answers.
    Git(GitError),
    /// The language refuses a read of the design: a name that names no node, or a view or query it does not answer.
    Language(Box<fair_lang::Error>),
    /// A file is there and does not read, a file whose text is not UTF-8 among them, whether a tree or a folder on disk holds it.
    #[is(built(from))]
    Unreadable(Unreadable),
    /// A file did not print, write, remove or commit on the files pathway.
    #[is(built(from))]
    Unwritten(fair_base::Unwritten),
    /// A file of the project's own, outside git, did not read or write: a settings file, a folder walked, a resolve copy, the runtime folder, the claim's lock.
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        kind: std::io::ErrorKind,
    },
    /// A settings file does not read: the design's `meta/settings.toml`, or this machine's settings in the runtime folder.
    Settings {
        /// The file, from the checkout's root.
        file: RepoPath,
        /// The line, when the reader names one.
        line: Option<usize>,
        /// Why.
        why: Box<SettingFault>,
    },
    /// A user-level settings file outside any checkout does not read.
    UserSettings {
        /// The file's filesystem path.
        path: PathBuf,
        /// The line, when the reader names one.
        line: Option<usize>,
        /// Why.
        why: Box<SettingFault>,
    },
    /// In tooled mode, a view read back from a saved id is no view of a code commit and a design commit.
    NotAView {
        /// The commit.
        commit: ViewCommit,
    },
    /// A commit is on neither the job branch nor its design branch: neither tip reaches it.
    NotOnJob {
        /// The commit.
        commit: CommitId,
    },
    /// In tooled mode, a revision names a view or a commit of a design branch, which is no commit of the code.
    NotCode {
        /// The commit.
        commit: CommitId,
    },
    /// No branch has the name.
    NoBranch {
        /// The branch.
        branch: BranchName,
    },
    /// The repository refuses what was asked, as the person must act on it.
    Refused(ProjectRefused),
    /// The design tool's words name nothing the operation takes.
    NoSuch {
        /// The words.
        words: String,
        /// What the operation reads them as.
        wanted: Wanted,
    },
    /// The folder given as a design folder holds no design.
    #[is(built(from))]
    NoDesign(fair_lang::NoDesign),
    /// A lift does not run.
    Lift(fair_lift::LiftError),
    /// A caller's argument does not read as what the operation takes.
    #[is(built(from))]
    Unparsed(fair_base::Unparsed),
    /// The index of the code a lift is given does not read as its kind.
    Index {
        /// The index's file.
        path: PathBuf,
        /// What its reader said.
        said: fair_base::CitedText<fair_base::Cited>,
    },
    /// A lift adds only to a design that fmt and the ties table's writer
    /// leave as it is, and they would rewrite these files, which
    /// [`Folder::normalized`] writes.
    LiftRefused {
        /// The files they would rewrite.
        files: Vec<fair_base::DesignFile>,
    },
    /// A row a lift states does not stand against the design it wrote.
    Untied {
        /// The node the row ties.
        node: fair_base::NodePath,
        /// Why the row does not stand; none where no deliverable of the design holds its code.
        why: Option<fair_ties::Fallen>,
    },
}

/// Every error fair-project returns. A caller asks it whose failure it is (`Fails::failure`), the file at fault ([`ProjectError::file`]), and what a person runs again once they act on it ([`ProjectError::again`]).
#[derive(Clone, Debug)]
pub struct ProjectError(pub(crate) ProjectFailed);

/// Why a settings file does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SettingFault {
    /// The TOML reader refuses it: an unknown key, a value of another type, or text that is no TOML, as the reader says.
    #[non_exhaustive]
    Unread {
        /// What the reader said.
        said: fair_base::CitedText<fair_base::Uncited>,
    },
    /// A model's name is empty.
    NoModel,
    /// A branch name git does not take, as written.
    #[non_exhaustive]
    NoBranch(fair_base::Unparsed),
    /// A layer no kind in use gives, as written.
    #[non_exhaustive]
    NoLayer(fair_base::Unparsed),
    /// A size in GiB holds more bytes than this machine counts.
    #[non_exhaustive]
    TooLarge {
        /// The key.
        key: &'static str,
        /// The size as written.
        gib: u64,
    },
    /// An import alias in `[imports.<name>]` is not a valid `.fair` identifier.
    #[non_exhaustive]
    NoImportName(fair_base::Unparsed),
    /// An import path in `[imports.<name>]` is empty.
    NoImportPath,
    /// An import version pin in `[imports.<name>]` is not `MAJOR.MINOR`.
    #[non_exhaustive]
    NoImportVersion(fair_base::Unparsed),
    /// The imported project's `project.fair` language version does not exact-match the pinned `version`.
    #[non_exhaustive]
    ImportVersionMismatch {
        /// The import alias.
        alias: fair_base::Name,
        /// The pinned version in `settings.toml`.
        expected: fair_lang::LanguageVersion,
        /// What the imported `project.fair` declared (or `"missing"`).
        found: String,
    },
    /// An imported project imports, through others or itself, the project that imports it.
    #[non_exhaustive]
    ImportCycle {
        /// The import that closes the cycle.
        alias: fair_base::Name,
    },
    /// Two imported projects share one name, or one project has two names.
    #[non_exhaustive]
    ImportClash {
        /// The import alias.
        alias: fair_base::Name,
        /// The folder it names.
        path: PathBuf,
        /// The name an import read before it gives.
        held: fair_base::Name,
        /// The folder that import names.
        held_path: PathBuf,
    },
    /// The `orchestrator` command begins with an empty program name.
    EmptyOrchestrator,
}

/// What the design tool reads a word as, which a word that names nothing is refused for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// A node of the design.
    Node,
    /// A folder of the design.
    Folder,
    /// A node or a folder of the design.
    Region,
    /// A code file of a deliverable.
    CodeFile,
    /// An item of a code file.
    CodeItem,
}

/// What the repository refuses, each with what a person needs to act on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProjectRefused {
    /// HEAD is detached, so no job branch is known.
    DetachedHead,
    /// HEAD is on a default branch, and the scratch branch is checked out elsewhere.
    #[non_exhaustive]
    ScratchCheckedOut {
        /// The default branch HEAD is on.
        branch: BranchName,
        /// The scratch branch.
        scratch: BranchName,
        /// The checkout that has it.
        at: PathBuf,
        /// The scratch branch exists already.
        exists: bool,
    },
    /// The project is native, so its design is committed with git.
    NativeDesign,
    /// No tooled job has started in this checkout, so it has no design branch.
    NoDesignBranch,
    /// No local file differs from the job's design branch.
    NothingDiffers,
    /// The checkout holds design edits no commit holds.
    UncommittedDesign {
        /// The design files edited.
        paths: Vec<RepoPath>,
    },
    /// The design is in the job's own commits, so there is no local design to drop.
    NoLocalDesign,
    /// The branch's tip is pushed but on no default branch.
    PushedNotMerged {
        /// The branch.
        branch: BranchName,
    },
    /// The job's code is on no default branch yet.
    NotMerged {
        /// The job branch.
        branch: BranchName,
        /// The default branches looked at.
        defaults: Vec<BranchName>,
    },
    /// Merging the job's design into the design main conflicts.
    #[non_exhaustive]
    Conflicts {
        /// The paths that conflict.
        paths: Vec<RepoPath>,
        /// Where the copies to resolve are.
        resolve: PathBuf,
        /// An earlier resolve's copies, still there.
        earlier: Option<PathBuf>,
    },
    /// Resolved copies under `resolve` still hold conflict markers.
    #[non_exhaustive]
    MarkersLeft {
        /// The copies with markers.
        paths: Vec<RepoPath>,
        /// Where they are.
        resolve: PathBuf,
    },
    /// Resolved copies under `resolve` do not read as the language reads a design, or key a node by a key that was not minted for it.
    #[non_exhaustive]
    Untaken {
        /// The copies the language does not take.
        paths: Vec<RepoPath>,
        /// Where they are.
        resolve: PathBuf,
    },
    /// The design root committed at HEAD sets mode tooled.
    TooledRootAtHead,
    /// The design root on the job's design branch does not set mode tooled.
    RootNotTooled {
        /// The design branch.
        branch: RefName,
    },
    /// The job branch holds paths tooled mode keeps local.
    LocalPathsTracked {
        /// The paths.
        paths: Vec<RepoPath>,
    },
    /// The design main moved since the finish read it.
    DesignMainMoved,
    /// The job's design branch holds a commit the finish did not read, so the finish would lose it.
    JobDesignMoved,
    /// The checkout's own edits of these files do not merge with the design laid in it, or do not read, so a start writes nothing.
    #[non_exhaustive]
    Unfollowed {
        /// The files that conflict, or that the language does not take.
        paths: Vec<RepoPath>,
    },
    /// Git access never laid a design in the checkout, and its own copies of these files differ from the job's design, so a start writes nothing.
    #[non_exhaustive]
    Unlaid {
        /// The files.
        paths: Vec<RepoPath>,
    },
}

/// Where the project's design lives, read as its word in the settings file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    /// The design is committed with the code.
    #[default]
    Native,
    /// The design stays on a local design branch beside a shared repository.
    Tooled,
}

/// What a caller opens a repository or a design folder with: the language designs are read over, loaded over the kinds of the targets in use and the codes of the project's own findings, and what git access is given for the caller.
#[derive(Clone)]
pub struct Opening {
    std: Std,
    /// What decides the goals of each design, and tries its small changes.
    each: fair_lang::EachBelow,
    /// The folders it leaves out are the caller's, and the runtime folder hides itself.
    caller: GitCaller,
}

/// The shared folder of a project: the files every clone shares beside the design, each named under it by the crate that keeps it, as the carry record, the open rows and a target's own state, which tooled mode keeps local. Only this value names the folder's files; its place is fair-base's `KeptFolder::Shared`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedDir(fair_base::RepoDir);

/// What a commit of the project is to its layout. Only this crate gives a kind.
pub trait CommitKind: commit::Sealed {}

/// A kind of commit that holds the project's whole files, which a read of its files takes: a read commit or a view.
pub trait Whole: CommitKind {}

/// A kind of commit a branch holds, whose history is a line's and whose own diff is one change: the job branch's or the design branch's.
pub trait Line: CommitKind {}

/// The kinds of commit of a project.
pub mod kind {
    /// The project's whole files: natively a commit of the job branch, in tooled mode a view that lays a design commit over a code commit, or a commit built on one.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Read {}

    /// The project's whole files as a read gives them: natively a commit of the job branch, in tooled mode a view that lays a design commit over a code commit.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum View {}

    /// A commit of the job branch, as git and a person's checkout hold it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum CodeLine {}

    /// A commit of the job's design: natively of the job branch, in tooled mode of the job's design branch.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum DesignLine {}
}

/// A commit of the project, of the kind `K` its layout gives it; made only by this crate's reads and conversions, and read back from saved state, where it is saved as its id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::SavedWord)]
pub struct ProjectCommit<K> {
    id: CommitId,
    kind: PhantomData<K>,
}

/// A commit of the project's whole files, which the host reads, builds on and lands: a view, or a commit built on one.
pub type ReadCommit = ProjectCommit<kind::Read>;

/// A commit of the project's whole files that a read gave: `Repository::head`, `Repository::read_of`, `MovedLand::landed`, `Started::first_tip` or a fork of one. In tooled mode it lays a design commit over a code commit, which `Repository::laid` splits; a commit built on a view is no view until it lands, and no read commit narrows to one.
pub type ViewCommit = ProjectCommit<kind::View>;

/// A commit of the job branch.
pub type CodeCommit = ProjectCommit<kind::CodeLine>;

/// A commit of the job's design.
pub type DesignCommit = ProjectCommit<kind::DesignLine>;

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Variants, fair_base::Is,
)]
#[variants(crate_tag, spelled(sep = ":", what = "commit of a line"))]
#[is(on = OnLine, forward(Word, FromStr(err = fair_base::Unparsed)))]
pub(crate) enum LineOf {
    /// A commit of the job branch.
    Code(CodeCommit),
    /// A commit of the job's design branch.
    Design(DesignCommit),
}

/// A commit of one of the job's lines, whose own diff is one change: of the job branch, or in tooled mode of the design branch. A commit is of a line when the line's tip reaches it. Natively every such commit is a code commit. It shows, and is saved and sent, as its line and its id, `code:<id>` or `design:<id>`, which a brief names it by; text a worker names it back with is read as a [`NamedLine`], which only [`Repository::read_line`] makes one of, once it checks the line reaches it. A caller makes one from either commit, and asks the repository whether a laying reaches it ([`Repository::laid_reaches`]) and how far the default branches reach it ([`Repository::reach`]).
#[derive(Clone, Debug, PartialOrd, Ord, Hash, fair_base::TextSchema)]
pub struct OnLine(pub(crate) LineOf);

/// A commit of one of the job's lines as a worker names it back, `code:<id>` or `design:<id>`: its form is read, and whether its line reaches it is not, which only [`Repository::read_line`] checks.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::SavedWord, fair_base::TextSchema,
)]
pub struct NamedLine(OnLine);

/// A commit of a line, or a value that names one, which a read of one commit's own change takes.
pub trait Lined: commit::Sealed {
    /// The commit, as git holds it.
    fn id(&self) -> &CommitId;
}

/// The code commit and the design commit a read commit lays together; natively the read commit itself, as both.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct Laid {
    /// The code commit.
    pub code: CodeCommit,
    /// The design commit.
    pub design: DesignCommit,
}

/// An import of another project's design, declared under `[imports.<name>]` in the design's `meta/settings.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectImport {
    /// Path to the imported project's design folder (relative to this design folder, or absolute).
    pub path: PathBuf,
    /// Exact language version the imported project's `project.fair` must declare.
    pub version: fair_lang::LanguageVersion,
}

/// The tool's own settings, read typed from the design's `meta/settings.toml`, which every clone shares and the design carries in both layouts: where the design lives, the scratch branch, whether a settled host works on the design, whether the project's checks read the design, each layer's model, the reader's model, and the projects it imports. The file's keys are `mode`, `scratch_branch`, `tend_design`, `checks_read_design`, `model_reader`, `models`, and `imports`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Where the design lives.
    pub(crate) mode: Mode,
    /// The branch a host commits on when HEAD is on a default branch.
    pub(crate) scratch_branch: BranchName,
    /// Whether a host whose tip is settled works on the design by itself.
    pub tends_design: bool,
    /// Whether a program of the project's own checks may read the design folder; [`Snapshot::for_checks`] leaves the folder out where none does.
    pub(crate) checks_read_design: bool,
    /// The model each layer runs on, where the settings name one, by a layer of the kinds in use.
    pub models: BTreeMap<LayerName, ModelName>,
    /// The model the reader of an edit runs on, where the settings name one; the reader is the engine's own role, no layer of a kind.
    pub reader_model: Option<ModelName>,
    /// The projects imported, each under `extra.<alias>`.
    pub imports: BTreeMap<fair_base::Name, ProjectImport>,
}

/// What this machine sets for a project, from the runtime folder's `local.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// The most workers that hold a task at once.
    pub worker_cap: NonZeroUsize,
    /// What it sets for the project's checks.
    pub checks: CheckLimits,
}

/// What this machine sets for a project's checks, read once with the rest of its settings: how many run at once, the command each runs under, the environment each gets, how long one may run, and the most bytes a shared build target holds before a check empties it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckLimits {
    concurrency: NonZeroUsize,
    wrapper: Vec<String>,
    env: Vec<(String, String)>,
    timeout: Duration,
    target_cap: u64,
}

/// A commit's message, with its trailers read once: the text a person or a caller wrote, the cause of a land, a person's answers, and the trailers this crate writes to tie a design commit or a view to its code. It travels as its text and is read again where it arrives.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord, fair_base::TextSchema)]
pub struct CommitMessage {
    text: String,
    /// The cause trailer's value, of the carried text on a design commit.
    cause: Option<String>,
    /// Each answer trailer's value.
    answers: Vec<String>,
    code: Vec<CodeCommit>,
    landed: Vec<CodeCommit>,
    design: Option<DesignCommit>,
}

#[derive(Clone, Debug, PartialEq, Eq, fair_base::Variants, fair_base::Is)]
#[variants(spelled(untagged, what = "cause"))]
#[is(on = Cause, forward(Word, FromStr(err = fair_base::Unparsed)))]
pub(crate) enum Caused<R> {
    /// The commits a reading read, by their whole ids apart by spaces.
    #[is(built)]
    Read(fair_base::Separated<CommitId, ' '>),
    /// A reason of the caller's.
    #[is(built)]
    Reason(R),
    /// A value that is neither, kept as written.
    #[is(built = "pub(crate)")]
    Unknown(CommitText),
}

/// The value of a `Fair-Cause` trailer: why a commit was landed. The caller's reasons are its type `R`, spelled as it displays and read as it parses. It shows as its payload's text, and reads as the first variant whose payload reads it, so a value that is no list of ids and no reason is kept as written.
#[derive(Clone, Debug)]
pub struct Cause<R>(pub(crate) Caused<R>);

/// One answer a `Fair-Answer` trailer gives to an event of the caller's type `E`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventAnswer<E> {
    /// The event.
    pub event: E,
    /// The choice, or a question's answer, as the person wrote it: that person's words.
    pub choice: fair_base::SentWords,
}

/// A commit as a line's history holds it, its message read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logged<C> {
    /// The commit.
    pub commit: C,
    /// Its author's name.
    pub author: CommitText,
    /// It has more than one parent.
    pub(crate) merge: bool,
    /// Its message.
    pub message: CommitMessage,
}

/// The commit a line of a checkout's file comes from, with the land that made it. Its serde form is what a person's `--json` reads; nothing reads it back.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(bound(serialize = "R: fair_base::Word"))]
pub struct Blamed<R> {
    /// The commit that last changed the line: of the job branch, or for a tooled job's local file of its design branch.
    pub commit: OnLine,
    /// The line's text.
    pub text: CommitText,
    /// The commit's message.
    pub message: CommitMessage,
    /// The commit that records the land of that change: itself, or in tooled mode the design commit that names it.
    pub landed: OnLine,
    /// The cause the land carries, if any.
    pub cause: Option<Cause<R>>,
}

impl<R> Blamed<R> {
    /// The views of its commit and of the commit that records its land, each a commit of the job branch whose view `repository` reads.
    #[must_use]
    pub fn read_commits(&self, repository: &Repository) -> Vec<ViewCommit> {
        ([&self.commit, &self.landed].into_iter())
            .filter_map(|line| match &line.0 {
                LineOf::Code(code) => repository.read_of(code).ok(),
                LineOf::Design(_) => None,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, fair_base::Is)]
#[is(on = DefaultReach)]
pub(crate) enum DefaultsReaching {
    /// Origin's copy reaches it.
    #[is(built = "pub(crate)")]
    Origin,
    /// Only a local default reaches it.
    #[is(built = "pub(crate)")]
    LocalDefault,
    /// No default reaches it.
    #[is(built = "pub(crate)")]
    Neither,
}

/// Which copies of the default branches reach a commit.
#[derive(Clone, Copy, Debug)]
pub struct DefaultReach(pub(crate) DefaultsReaching);

impl DefaultReach {
    /// The normal origin a commit with this reach has: upstream when origin's default branch reaches it, else here.
    #[must_use]
    pub fn normal_origin(&self) -> fair_base::CommitOrigin {
        match self.0 {
            DefaultsReaching::Origin => fair_base::CommitOrigin::Upstream,
            DefaultsReaching::LocalDefault | DefaultsReaching::Neither => {
                fair_base::CommitOrigin::Here
            }
        }
    }
}

impl std::fmt::Display for DefaultReach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            DefaultsReaching::Origin => "origin's default branch reaches it",
            DefaultsReaching::LocalDefault => "only a local default branch reaches it",
            DefaultsReaching::Neither => "no default branch reaches it",
        })
    }
}

/// A commit a rebase rewrote, from a merge base to an old tip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Old {
    /// The commit.
    pub(crate) commit: CodeCommit,
    /// Its subject.
    pub(crate) subject: String,
}

/// The commits past a tip that the host did not land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unlanded {
    /// The unread commits, those of the design branch first, each line's oldest first.
    pub commits: Vec<Logged<OnLine>>,
    /// The commits of the tip's line a rewrite left behind.
    pub(crate) old: Vec<Old>,
    /// The branch went behind the tip while the job's design, kept apart, stays ahead.
    pub(crate) design_ahead: bool,
}

/// The refs one job keeps, and whether a tooled job's design branch is among them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobRefs {
    refs: Vec<RefName>,
    design: bool,
}

/// The paths a checkout keeps that git does not track, as the job's design and HEAD say now; none natively.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalFiles(Vec<PathRule>);

/// Why a three-way merge of two trees' changes takes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unmerged {
    /// Git's merge of the lines of these files conflicts.
    Conflicts(Vec<RepoPath>),
    /// The language takes none of the merged design text.
    Untaken(UntakenWrite),
}

/// What finishing a tooled job does with its design, which only [`Repository::decide_finish`] makes, or a read of the saved state it was saved in gives back, and the writer of the same layout applies.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(transparent)]
pub struct DesignFinish {
    finish: layouts::Finish,
}

/// What a tooled finish did: what became of the job's design, and how each checkout that took the design main laid it. The protocol carries it in `finish`'s reply.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct DesignFinished {
    /// What became of the job's design.
    pub end: DesignEnded,
    /// The job's own checkout, and the main checkout when it runs no other job, each that git access laid a design in before.
    pub follows: Vec<CheckoutFollow>,
}

#[derive(Clone, Debug, PartialEq, Eq, fair_base::Is, serde::Serialize, Deserialize)]
#[is(on = DesignEnded)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DesignOutcome {
    /// The design merged into the design main.
    #[is(built = "pub(crate)")]
    Merged(DesignMerge),
    /// The job's design edits were dropped.
    #[is(built = "pub(crate)")]
    Dropped,
    /// The job's design added nothing.
    #[is(built = "pub(crate)")]
    Nothing,
}

/// What became of a tooled job's design.
#[derive(Clone, Debug, serde::Serialize, Deserialize)]
#[serde(transparent)]
pub struct DesignEnded(pub(crate) DesignOutcome);

/// A design that merged into the design main.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub(crate) struct DesignMerge {
    /// The merge commit on the design main.
    pub(crate) commit: DesignCommit,
    /// The code commit it is for.
    pub(crate) code: CodeCommit,
}

/// One checkout's laying of the design main after a finish.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct CheckoutFollow {
    /// The checkout's root.
    pub checkout: PathBuf,
    /// What it laid, or why it laid nothing.
    pub took: Took,
}

#[derive(Clone, Debug, PartialEq, Eq, fair_base::Is, serde::Serialize, Deserialize)]
#[is(on = Took)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TookAs {
    /// It laid the design main, keeping of the person's files what [`Followed`] says.
    #[is(built = "pub(crate)")]
    Laid(Followed),
    /// Git access never laid a design in it, so it holds only the person's own files and laid nothing.
    #[is(built = "pub(crate)")]
    Unlaid,
    /// It laid nothing, for this reason: the error's kind and words.
    #[is(built = "pub(crate)")]
    Failed(fair_base::SaidFailure<fair_lang::FindingCites>),
}

/// What one checkout did when a finish laid the design main.
#[derive(Clone, Debug, serde::Serialize, Deserialize)]
#[serde(transparent)]
pub struct Took(pub(crate) TookAs);

/// What a checkout's local files kept of the person's when git access laid a design in them.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
pub(crate) struct Followed {
    /// The files a person changed while the laying ran, which stay as they are.
    pub(crate) kept: Vec<RepoPath>,
    /// The files whose edits do not merge or do not read, which stay as the person left them until a later laying takes them.
    pub(crate) left: Vec<RepoPath>,
    /// The tables written with both sides' rows whose edits the merge does not take: a link both sides changed, which stands between conflict markers for the person to choose, or a key the language refuses.
    pub(crate) unsettled: Vec<RepoPath>,
}

/// A land's key in the journal, which the caller spells, such as a change's id: one step of a ref's name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LandKey(fair_git::RefStep);

/// What a land lands, which names where the journal keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JournalEntry {
    /// The land of the change `key` names.
    Land(LandKey),
    /// The revert of the landed change `key` names.
    Revert(LandKey),
    /// A commit of the job's own, such as the open rows.
    Own,
}

/// What the job's change refs say, read once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// The landed changes, with the commits they landed as.
    pub landed: BTreeMap<LandKey, ViewCommit>,
    /// The changes whose revert landed.
    pub undone: BTreeSet<LandKey>,
    /// Every change with a ref, landed or not.
    pub(crate) keys: BTreeSet<LandKey>,
}

/// A land whose refs are written: the commit it moves the branch to, and the commit it is built on.
#[derive(Debug)]
pub(crate) struct BegunLand {
    entry: JournalEntry,
    commit: ReadCommit,
    onto: ViewCommit,
}

/// One step of the land journal, which [`Writer::run_land`] runs: the begin and move of the land of `entry` from `onto` to `commit`, or the read back of such a land. [`Writer::end_land`] ends a land that moved.
#[derive(Clone, Debug)]
pub enum JournalStep {
    /// Begin the land and move the branch, reading it back when git fails.
    Begin {
        /// The journal entry it lands for.
        entry: JournalEntry,
        /// The commit it moves the branch to.
        commit: ReadCommit,
        /// The view it is built on.
        onto: ViewCommit,
    },
    /// Read back a land that began.
    Find {
        /// The journal entry it landed for.
        entry: JournalEntry,
        /// The commit it moves the branch to.
        commit: ReadCommit,
        /// The view it is built on.
        onto: ViewCommit,
    },
}

/// What a step of the land journal gave: the land's end, or that nothing moved.
#[derive(Debug, PartialEq, Eq)]
pub enum LandRun {
    /// The land ended as git ended it, or as the journal reads it back.
    Land(Landing<MovedLand>),
    /// Nothing moved, and the checkout holds the files it was built on; or the refs name no such land.
    Unmoved,
}

/// A span of commits from one snapshot to a later one, followed: the files it changed, each file git finds renamed, and what it did with the code the later snapshot's tie rows name.
pub struct FollowedSpan {
    diff: Diff,
    renames: Vec<fair_base::Rename>,
    moves: fair_ties::Moves,
}

/// Files a caller gives in place of a three-way merge's own: files by their blobs, and the ties table only as a table its text read as, which holds no conflict markers. Only [`Settled::file`] and a finish's read of a person's resolved copies fill one.
#[derive(Default)]
pub struct Settled {
    files: Diff,
    ties: Option<TiesTable>,
}

/// What reversing commits onto a read commit gave.
pub enum Reversed<'r> {
    /// The files with every commit reversed.
    Clean(Snapshot<'r>),
    /// Reversing `commit` conflicts with what is there at `paths`.
    Conflicts {
        /// The commit whose reverse conflicted.
        commit: OnLine,
        /// The paths that conflicted.
        paths: Vec<RepoPath>,
    },
    /// The commit is no longer on its line.
    Gone(OnLine),
}

/// A land that moved the branch, found as it moved or read back after a host ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovedLand {
    entry: JournalEntry,
    landed: ViewCommit,
    onto: ViewCommit,
}

/// What writes a job's refs, its worktrees and its checkout: the repository with the claim on its own checkout, so no other process writes it meanwhile.
#[derive(Clone, Debug)]
pub struct Writer<'r> {
    repository: &'r Repository,
    /// Git access that writes, which only this value holds.
    git: fair_git::GitWriter,
    /// The claim it is made under, borrowed while it writes.
    claim: PhantomData<&'r Claim>,
}

/// What a host's start gives: the repository, and the commit a job with no tip on record reads from, where the layout knows one.
#[derive(Debug)]
pub struct Started {
    /// The repository.
    pub repository: Repository,
    /// In tooled mode, the view of the code main and the design main, or of HEAD and the design a first start commits; natively none, since the engine reads it from its record.
    pub first_tip: Option<ViewCommit>,
}

/// A repository a project lives in: git, its layout, its job, and what it reads designs over. A copy shares what the first reads, as a thread that reads it apart from its owner holds it.
#[derive(Clone, Debug)]
pub struct Repository {
    root: PathBuf,
    job: JobHash,
    reader: read::Reader,
    defaults: Defaults,
    layout: layouts::Layout,
}

/// A checkout of the repository: the job's, a worker's, or one a check reads.
#[derive(Clone, Debug, fair_base::Leaf)]
pub struct Worktree {
    dir: PathBuf,
    /// The checkout's git and the language its designs read over.
    reader: read::Reader,
}

/// The project as one tree holds it: its files read lazily, and its design, ties table and settings each read once.
pub struct Snapshot<'r> {
    /// The git of the checkout it was read through.
    reader: &'r read::Reader,
    /// The tree's files, which its facts and its reading of its code read too.
    files: Arc<read::TreeFiles>,
    /// The tree's facts, which every snapshot of the tree holds while one does.
    facts: Arc<read::Facts>,
}

/// A project read from a design folder on disk, in a repository or outside one, such as an example: the folder's files under the design folder, and the code read from the repository's top.
pub struct Folder {
    /// The design folder, its path made canonical.
    dir: PathBuf,
    /// The directory its repository paths start from.
    top: Option<PathBuf>,
    /// Where the design folder lies under `top`.
    home: fair_base::DesignHome,
    /// The folder's files on the files pathway, which its facts and its reading of its code read too.
    files: Arc<folder::FolderFiles>,
    opening: Opening,
    language: read::Language,
    facts: read::Facts,
}

/// A design with its settings, its deliverables whose places are code files or headings, its ties table and code, all of one revision: the join views, layers and the design check read. Only a [`Snapshot`] or a [`Folder`] makes one.
pub struct ProjectAt<'a> {
    design: &'a fair_lang::Design,
    /// The language the design is read over, with the projects it imports.
    language: &'a read::Language,
    settings: &'a Settings,
    code: &'a [CodeDeliverable],
    /// The page of each deliverable whose places are headings.
    pages: &'a BTreeMap<NodeKey, RepoPath>,
    /// The folder of each plain-folder deliverable (such as `deliver.verify`).
    folders: &'a BTreeMap<NodeKey, fair_base::RepoDir>,
    /// The keys of the deliverables the design declares and leaves out, whose errors the design states.
    unplaced: &'a BTreeSet<NodeKey>,
    ties: &'a TiesTable,
    /// The one reading of the revision's code, which holds its files.
    reading: &'a fair_code::CodeFiles,
    /// The ties read against the design and the code, once when first asked.
    ties_at: &'a read::TiesRead,
    /// The tree's files through git, which know its submodules; none for a folder on disk.
    tree: Option<&'a read::TreeFiles>,
}

/// An operation of the design tool over a project's design folder, stated once for the command line, the MCP tool and the brief. A NODE is a name qualified from the design folder, such as jobs.job or jobs.runners.Node.Start, or an id. A FILE is a path under the design folder.
#[derive(Clone, Debug, Subcommand, serde::Serialize, Deserialize, FieldsSchema)]
#[command(rename_all = "snake_case")]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum ToolOp {
    /// The node as stored, its id, its attributes in effect with their sources, and its catalog entry.
    Show {
        /// The node.
        node: NodeName,
    },
    /// Every place that names the node, prose references included.
    Refs {
        /// The node.
        node: NodeName,
    },
    /// The node's rows in meta/ties.tsv, each led by `line N: ` where
    /// its item stands and has a line.
    Ties {
        /// The node.
        node: NodeName,
    },
    /// Says that someone compared a node with its code and it still holds: records each item its ties name as it stands now, and that the whole node was compared, which a host asks nobody again until either changes. With a file or --all, records only the items.
    Confirm {
        /// The ties.
        #[command(flatten)]
        #[serde(flatten)]
        words: ConfirmArgs,
    },
    /// Each node that nobody compared with its code since one of the two changed, or with a tied item that changed since its tie was confirmed or is gone, with the rules that rest on it, most rested-on first. A node someone confirmed since is left out.
    Stale,
    /// The nodes tied to a code file, such as jobs:src/lib.rs, or to one item of it.
    CodeTies {
        /// The code file as a row writes it, with or without its root.
        file: NamedCodeFile,
        /// One item of the file.
        item: Option<Cell>,
    },
    /// Ties a node to a code file or item in meta/ties.tsv, or with --from the rows of a file, all or none.
    Tie {
        /// The row, or the rows' file.
        #[command(flatten)]
        #[serde(flatten)]
        words: TieArgs,
    },
    /// Removes a node's code rows to a file, or only those of one item.
    Untie {
        /// The node.
        node: NodeName,
        /// The code file, as `code_ties` reads it.
        file: NamedCodeFile,
        /// One item of the file.
        item: Option<Cell>,
    },
    /// A folder's pub.fair entries, each with its node.
    Interface {
        /// The folder, or a dot for the design folder itself.
        folder: NamedScope,
    },
    /// What the code readers find at each of the node's code ties.
    Facts {
        /// The node.
        node: NodeName,
    },
    /// The ops the component's flows grant it, each with its access scope and refusal condition.
    Grants {
        /// The component.
        component: NodeName,
    },
    /// Counts of how connected the design is and how much of it is prose, each with its whole, and the prose by file.
    Shape {
        /// Count the node and its members, or a folder's files. Default: the whole design.
        #[arg(long)]
        #[serde(default)]
        scope: Option<NamedScope>,
        /// The count whose leaf nodes to list, one per line with `file:line`: `off_path` or `unreferenced`.
        #[arg(long, value_parser = tool::listed_words())]
        #[serde(default)]
        list: Option<fair_lang::Listed>,
    },
    /// Each function and op via `cost.budget`, costliest first: its rank, its grade (blowup, `over_budget`, rate, unfinished, regime, outlives, tolerated, `in_budget` or unweighed), and of the worst product whose judgment sets that grade, how many factors it multiplies, the order of magnitude its hints state, `file:line`, its factors with their powers and the state it is read in, each regime it rests on and why each tolerance that accepts it does; below it, the worst product against its budget of each other measure, rows or calls, with the function each call is a call of.
    Costs {
        /// Only the commands under the node, or in a folder and the folders in it. Default: the whole design.
        #[arg(long)]
        #[serde(default)]
        scope: Option<NamedScope>,
    },
    /// Counts of the expressions the typechecker gives no type or asks no type of, by why.
    Untyped {
        /// Each of them, one per line with `file:line` and why, not the counts.
        #[arg(long)]
        #[serde(default)]
        list: bool,
    },
    /// Makes each small change of the design in turn, and lists those that no rule or type notices. Nothing the design claims rests on what such a change changes. Rules and attributes are not changed. Name a node or a folder, since a whole large design takes minutes.
    Poke {
        /// What to change.
        #[command(flatten)]
        #[serde(flatten)]
        words: PokeArgs,
    },
    /// The semantic diff by id to the design in another directory: renames, moves, edits, members, attributes.
    Diff {
        /// The design directory to compare with.
        after: PathBuf,
    },
    /// Which nodes a change left saying what they said: `same` where only names in it changed or the check shows old and new equal for every input, else `look` with why, `new` or `gone`. A tie of a node that says the same stays current. A node someone confirmed since is `compared`. It also names each code item that went from one node to another, `moved`, and each that no row ties any more, `lost`, which fails it.
    Same {
        /// The design directory before the change. Default: the design where the branch forked.
        #[arg(long)]
        #[serde(default)]
        base: Option<PathBuf>,
    },
    /// Every hole, debt and question, the most reached first.
    Open,
    /// The node followed from intent to rule to code to test to evidence, each break marked.
    Trace {
        /// The node.
        node: NodeName,
    },
    /// The step check's clauses and model for a rule, with reasons for breaking, undecided, or faulted rows.
    Explain {
        /// The rule.
        rule: NodeName,
        /// Per-goal solver work budget override (default 20000000).
        #[arg(long = "work-limit")]
        #[serde(default)]
        work_limit: Option<NonZeroU64>,
        /// Per-start progress timeline point budget override (default 2048).
        #[arg(long = "timeline-limit")]
        #[serde(default)]
        timeline_limit: Option<NonZeroUsize>,
    },
    /// Profile prover work, passes, theories, axioms, and timeline points across a design or one goal/folder filter.
    Profile {
        /// Optional substring filter on file location or node path (e.g. `language.ties` or `r_edit_between_restamp`).
        #[serde(default)]
        filter: Option<String>,
        /// Maximum number of ranked goals to display (default 20; ignored with `--all`).
        #[arg(long, default_value_t = 20)]
        #[serde(default = "default_profile_top")]
        top: usize,
        /// Print every matched goal instead of only the top N.
        #[arg(long)]
        #[serde(default)]
        all: bool,
        /// Show only undecided or faulted goals.
        #[arg(long)]
        #[serde(default)]
        undecided: bool,
        /// Show detailed attempt/source traces for goals taking at least this many milliseconds.
        #[arg(long = "min-ms", default_value_t = 250)]
        #[serde(default = "default_profile_min_ms")]
        min_ms: u64,
        /// Per-goal solver work budget override (default 20000000).
        #[arg(long = "work-limit")]
        #[serde(default)]
        work_limit: Option<NonZeroU64>,
        /// Per-start progress timeline point budget override (default 2048).
        #[arg(long = "timeline-limit")]
        #[serde(default)]
        timeline_limit: Option<NonZeroUsize>,
    },
    /// The nodes as one reader receives them.
    Render {
        /// The nodes, and for the doc view, folders too.
        names: Vec<NodeName>,
        /// The reader.
        #[arg(long)]
        view: ViewName,
        /// A code file whose tied nodes render too.
        #[arg(long)]
        code: Option<NamedCodeFile>,
    },
    /// The nodes as a reviewer receives them, compared against the design directory before the change.
    Review {
        /// The nodes.
        names: Vec<NodeName>,
        /// The design directory before the change.
        #[arg(long)]
        base: PathBuf,
        /// A code file whose tied nodes render too.
        #[arg(long)]
        code: Option<NamedCodeFile>,
    },
    /// Folders' exports rendered as a view.
    RenderInterface {
        /// The folders, or a dot for the design folder itself.
        folders: Vec<NamedScope>,
    },
    /// Makes an edit in memory, and lists the nodes, rules, ties and code tiles it reaches; with base and no edit, the same for the change from the design there, with the findings it adds and clears.
    Reach {
        /// The edit.
        #[command(subcommand)]
        edit: Option<EditOp>,
        /// The design directory before a change made by hand.
        #[arg(long)]
        base: Option<PathBuf>,
    },
    /// Makes each candidate edit in memory, and lists for each its findings, reach and code tiles.
    Compare {
        /// The candidate edits, on the command line split by --or.
        #[command(flatten)]
        candidates: Candidates,
    },
    /// A part of the language reference: the index with no topic, else grammar, kinds, std, or a std module such as std.store or std.deliver.
    #[command(hide = true)]
    Reference {
        /// The topic.
        topic: Option<TopicWord>,
    },
    /// An edit of the design.
    #[command(flatten)]
    #[serde(untagged)]
    Edit(EditCall),
}

const fn default_profile_top() -> usize {
    20
}

const fn default_profile_min_ms() -> u64 {
    250
}

/// An edit of the design. It writes only when its check adds no error.
#[derive(Clone, Debug, Subcommand, serde::Serialize, Deserialize, FieldsSchema)]
#[command(rename_all = "snake_case")]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum EditOp {
    /// Puts a value into the node's hole; a const named by no other folder is inlined, while one another folder names keeps its declaration.
    Resolve {
        /// The node.
        node: NodeName,
        /// The value as written.
        value: String,
    },
    /// Writes a new value for a const that holds one.
    Set {
        /// The const.
        node: NodeName,
        /// The value as written.
        value: String,
    },
    /// Renames the node and every reference to it.
    Rename {
        /// The node.
        node: NodeName,
        /// The new name.
        #[schemars(with = "String")]
        to: Name,
    },
    /// Moves a top-level node to the end of a file, spelling references for where it is.
    Move {
        /// The node.
        node: NodeName,
        /// The file.
        #[schemars(with = "String")]
        to: DesignPath,
    },
    /// Moves a section and its nodes to a file.
    SplitFile {
        /// The section.
        section: NodeName,
        /// The file.
        #[schemars(with = "String")]
        to: DesignPath,
    },
    /// Starts a new section at a node inside a section.
    SplitAt {
        /// The section.
        section: NodeName,
        /// The node the new section starts at.
        at: NodeName,
        /// The new section's name.
        #[schemars(with = "String")]
        name: Name,
    },
    /// Moves every node of a file to the end of another and removes the file.
    MergeFiles {
        /// The file.
        #[schemars(with = "String")]
        from: DesignPath,
        /// The file it merges into.
        #[schemars(with = "String")]
        into: DesignPath,
    },
    /// Moves a section's nodes after another's and removes its line.
    MergeSections {
        /// The section.
        from: NodeName,
        /// The section it merges into.
        into: NodeName,
    },
    /// Marks the node pub and writes its pub.fair entry.
    Export {
        /// The node.
        node: NodeName,
    },
    /// Takes the mark and the entry away, and lists the importers it breaks.
    Unexport {
        /// The node.
        node: NodeName,
    },
    /// Adds a field or variant, such as 'retries: int = 0', and lists what reads the node.
    Add {
        /// The record or enum.
        node: NodeName,
        /// The member as it is written.
        member: String,
    },
    /// Settles a doubted node's row in meta/ids.tsv by pairing it with an existing row key or minting a fresh row.
    Settle {
        /// The doubted node: `FILE:LINE` under the design folder (such as a/x.fair:9), or the node's path or name.
        node: DoubtedTarget,
        /// The existing row key in meta/ids.tsv to pair the node with, or `fresh` to mint a new row.
        row: SettleRow,
    },
}

/// The reader a render is for.
#[derive(Clone, Copy, Debug, ValueEnum, serde::Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ViewName {
    /// The design as written.
    Design,
    /// The design with each node's mark and attributes.
    Annotated,
    /// A code task's view.
    Tile,
    /// The sections of each page's outline that state the nodes, or a folder's own lines, as the land writes them; a page's own node names every section.
    Doc,
}

/// The candidate edits of a compare. The command line gives them as one run of words, each edit after the first behind `--or`.
#[derive(Clone, Debug, serde::Serialize, Deserialize, FieldsSchema)]
#[serde(transparent)]
pub(crate) struct Candidates(pub(crate) Vec<EditOp>);

/// A call of the design tool, as the MCP tool takes it and the command line builds it.
#[derive(Clone, serde::Serialize, Deserialize)]
#[serde(transparent)]
pub struct ToolCall {
    /// The operation.
    pub(crate) op: ToolOp,
}

impl ToolCall {
    /// The refusal of a worker's call that records a comparison, which only the host does; none for any other call.
    #[must_use]
    pub fn left_to_the_host(&self) -> Option<ToolSaid> {
        matches!(self.op, ToolOp::Confirm { .. }).then(|| ToolRefused::HOST_CONFIRMS.into())
    }
}

/// A place a worker or a reviewer names in words, read once where they give them: the node they spell by the language's one reader and the repository path they spell, either or both, which a reader resolves against a design and its files. Words that are empty do not read. It travels as its words and is read again where it arrives.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord)]
pub struct NamedPlace {
    words: String,
    node: Option<fair_lang::NodeName>,
    path: Option<fair_base::NamedPath>,
}

impl NamedPlace {
    /// The mark that starts a comment line of the rows file, which no place's words start with, so `FromStr` refuses them.
    pub const COMMENT: char = '#';
}

/// What the design tool's words ask of a project, read once over its design by [`ProjectAt::read`].
#[derive(Clone, Debug)]
pub(crate) enum Asked {
    /// A read of the design and what ties it.
    Read(ProjectQuery),
    /// Rows to add to the ties table.
    Tie(TieArgs),
    /// Ties to confirm.
    Confirm(ConfirmArgs),
    /// The nodes to look at again.
    Stale,
    /// The nodes a change since `base`, or since the branch forked, left saying what they said.
    Same(Option<PathBuf>),
    /// The small changes of the design that nothing notices.
    Poke(PokeArgs),
    /// Code rows to remove from the ties table.
    Untie {
        /// The node.
        node: NodeKey,
        /// The file.
        file: fair_ties::FileAt,
        /// One item of it.
        item: Option<Cell>,
    },
    /// An edit of the design.
    Edit {
        /// The edit.
        request: EditRequest,
        /// Show its diff and write nothing.
        preview: bool,
    },
    /// What an edit reaches, or with no edit, the change from the design in the folder `base`.
    Reach {
        /// The edit.
        edit: Option<EditRequest>,
        /// The folder of the design before a change made by hand.
        base: Option<PathBuf>,
    },
    /// Each candidate edit, with its findings, reach and code tiles.
    Compare(Vec<EditRequest>),
    /// A part of the language reference, by the topic the language reads; the index when none.
    Reference(Option<TopicWord>),
    /// The outline sections that state each part, with the part as a person named it.
    Outline(Vec<(fair_base::PartKey, String)>),
    /// What each budgeted command in a region reads, all of the design when none.
    Costs(Option<fair_lang::Region>),
}

/// A read of the design tool that reads ties or code beside the design's own reads. Another design it reads is a design the caller loaded. The project's own reads hold the node each word named when [`ProjectAt::read`] resolved it, so none is resolved again.
#[derive(Clone, Debug)]
pub(crate) enum ProjectQuery {
    /// A read of the design alone.
    Design(fair_lang::Query),
    /// The rows that tie a node.
    Ties(NodeKey),
    /// The nodes tied to a code file, or to one item of it.
    CodeTies(fair_ties::CodeAt),
    /// What the code tied to a node states.
    Facts(NodeKey),
    /// How a node is carried, step by step.
    Trace(NodeKey),
    /// Nodes rendered with the nodes tied to a code file.
    RenderCode {
        /// The nodes.
        nodes: Vec<NodeKey>,
        /// How they render.
        view: fair_lang::View,
        /// The code file.
        file: fair_ties::FileAt,
    },
}

/// What a read of the design tool answers. Its `Display` is the text the tool prints, and it is sent as that phrase. Only this crate's reads make one, of the language's, the ties' and the code's values.
#[derive(Clone, Debug, fair_base::SaidPhrase)]
pub(crate) enum ProjectAnswer {
    /// The design's own answer.
    Design(fair_lang::ReadAnswer),
    /// A node's rows.
    Ties {
        /// The node.
        node: fair_lang::NodeAt,
        /// Its rows.
        rows: Vec<RowAtLine<fair_ties::Tie>>,
    },
    /// The nodes a code file ties.
    CodeTies(Vec<RowAtLine<TieLine>>),
    /// What a node's code states.
    Facts {
        /// The node.
        node: fair_lang::NodeAt,
        /// What each item states.
        items: Vec<Fact>,
    },
    /// A node's carry, step by step.
    Trace {
        /// The node.
        node: fair_lang::NodeAt,
        /// Its steps.
        steps: Vec<TraceStep>,
    },
    /// The outline sections that state the parts asked.
    Outlines {
        /// Each outline with a section that states one.
        outlines: Vec<fair_base::Outlined>,
        /// Each part asked that no outline states, as a person named it.
        unstated: Vec<String>,
    },
}

/// A row a view shows, with the line its item's name is on.
#[derive(Clone, Debug)]
pub(crate) struct RowAtLine<R> {
    /// The row.
    pub(crate) row: R,
    /// The line of the item it names, where it names one that stands and has a line.
    pub(crate) line: Option<std::num::NonZeroU32>,
}

/// A node and the link that ties it.
#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct TieLine {
    /// The node.
    pub(crate) node: fair_lang::NodeAt,
    /// The link.
    pub(crate) link: fair_ties::Link,
}

/// What one item of a node's code states.
#[derive(Clone, Debug)]
pub(crate) struct Fact {
    /// The row's link.
    pub(crate) link: fair_ties::Link,
    /// What it states.
    pub(crate) facts: fair_ties::CodeFacts,
}

/// The stages a trace walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TraceStage {
    /// The design node.
    Design,
    /// The ids table.
    Ids,
    /// The ties table.
    Ties,
    /// The code.
    Code,
}

/// One step of a node's trace, which only this crate's trace makes, so its words are the trace's.
#[derive(Clone, Debug)]
pub(crate) struct TraceStep {
    /// The step holds.
    pub(crate) holds: bool,
    /// Its stage.
    pub(crate) stage: TraceStage,
    /// What it is about.
    pub(crate) subject: String,
    /// What it found.
    pub(crate) what: String,
}

/// What a change between two designs reaches, with the rows that tie it and the code files they name.
#[derive(serde::Serialize)]
pub(crate) struct ProjectReach {
    /// What the design change reaches.
    pub(crate) design: fair_lang::EditReach,
    /// The rows that tie it.
    pub(crate) ties: Vec<TieLine>,
    /// The code files they name.
    pub(crate) files: Vec<fair_ties::FileAt>,
}
