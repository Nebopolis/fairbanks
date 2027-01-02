//! What a failure and a refusal say to a person, each refusal with what the
//! person does next.

use std::fmt;

use crate::layouts::tooled::DESIGN_MAIN;
use crate::{
    CheckoutFollow, DesignEnded, DesignFinished, DesignMerge, DesignOutcome, Followed, GitError,
    ProjectError, ProjectFailed, ProjectRefused, SettingFault, Took, TookAs, Wanted,
};
use fair_base::{CallAgain, Fails as _, Failure, OwnWords as _, RepoPath, Unreadable};

/// A file of the project's own at `path` did not read or write.
pub(crate) fn io(path: &std::path::Path, err: &std::io::Error) -> ProjectError {
    ProjectError(ProjectFailed::Io {
        path: path.to_path_buf(),
        kind: err.kind(),
    })
}

/// A file that does not decode, a settings file that does not read, a design the language refuses, a lift that does not run and a row the lift does not tie are what the files or the caller gave; git's failure is git's; the disk's and an index that does not read the disk's; a name that names nothing is not found; a refusal and a review with no base a refusal; a read commit that is no view the tool's own rule.
impl fair_base::Fails for ProjectError {
    fn failure(&self) -> Failure {
        match &self.0 {
            ProjectFailed::Unreadable(why) => why.failure(),
            ProjectFailed::Unwritten(why) => why.failure(),
            ProjectFailed::Lift(why) => why.failure(),
            ProjectFailed::Unparsed(why) => why.failure(),
            ProjectFailed::NoDesign(why) => why.failure(),
            ProjectFailed::Import(why) => why.failure(),
            ProjectFailed::Language(_)
            | ProjectFailed::Settings { .. }
            | ProjectFailed::UserSettings { .. }
            | ProjectFailed::LiftRefused { .. }
            | ProjectFailed::Untied { .. } => Failure::INVALID,
            ProjectFailed::Git(why) => why.failure(),
            ProjectFailed::Io { .. } | ProjectFailed::Index { .. } => Failure::IO,
            ProjectFailed::NotAView { .. } => Failure::BROKEN,
            ProjectFailed::NotOnJob { .. }
            | ProjectFailed::NotCode { .. }
            | ProjectFailed::NoBranch { .. }
            | ProjectFailed::NoSuch { .. } => Failure::NOT_FOUND,
            ProjectFailed::Refused(_) => Failure::REFUSED,
        }
    }
}

impl ProjectError {
    /// The file at fault, where the failure names one: a file that does not decode, or a settings file that does not read.
    #[must_use]
    pub fn file(&self) -> Option<&RepoPath> {
        match &self.0 {
            ProjectFailed::Unreadable(why) => why.file(),
            ProjectFailed::Unwritten(why) => why.file(),
            ProjectFailed::Lift(why) => why.file(),
            ProjectFailed::Git(why) => why.file(),
            ProjectFailed::Import(why) => why.file(),
            ProjectFailed::Settings { file, .. } => Some(file),
            ProjectFailed::Language(_)
            | ProjectFailed::Io { .. }
            | ProjectFailed::UserSettings { .. }
            | ProjectFailed::NotAView { .. }
            | ProjectFailed::NotOnJob { .. }
            | ProjectFailed::NotCode { .. }
            | ProjectFailed::NoBranch { .. }
            | ProjectFailed::Refused(_)
            | ProjectFailed::NoSuch { .. }
            | ProjectFailed::NoDesign(_)
            | ProjectFailed::Index { .. }
            | ProjectFailed::LiftRefused { .. }
            | ProjectFailed::Unparsed(_)
            | ProjectFailed::Untied { .. } => None,
        }
    }

    /// The operation a person runs again once they act on it: a start's or a finish's refusal names its own, and no other failure names one.
    #[must_use]
    pub fn again(&self) -> Option<CallAgain> {
        match &self.0 {
            ProjectFailed::Refused(why) => why.again(),
            ProjectFailed::Git(_)
            | ProjectFailed::Language(_)
            | ProjectFailed::Import(_)
            | ProjectFailed::Unreadable(_)
            | ProjectFailed::Unwritten(_)
            | ProjectFailed::Io { .. }
            | ProjectFailed::Settings { .. }
            | ProjectFailed::UserSettings { .. }
            | ProjectFailed::NotAView { .. }
            | ProjectFailed::NotOnJob { .. }
            | ProjectFailed::NotCode { .. }
            | ProjectFailed::NoBranch { .. }
            | ProjectFailed::NoSuch { .. }
            | ProjectFailed::NoDesign(_)
            | ProjectFailed::Lift(_)
            | ProjectFailed::Index { .. }
            | ProjectFailed::LiftRefused { .. }
            | ProjectFailed::Unparsed(_)
            | ProjectFailed::Untied { .. } => None,
        }
    }
}

impl ProjectError {
    /// Git access's failure is the project's, and git access says whose it is and which file it names.
    pub(crate) fn from_git(why: GitError) -> ProjectError {
        ProjectError(ProjectFailed::Git(why))
    }

    /// A lift failure is the project's.
    pub(crate) fn from_lift(why: fair_lift::LiftError) -> ProjectError {
        ProjectError(ProjectFailed::Lift(why))
    }
}

/// Converts a `fair-git` result into a `fair-project` result without exposing `GitError` on `ProjectError`'s public `From` surface.
pub(crate) trait GitResult<T> {
    fn git(self) -> Result<T, ProjectError>;
}

impl<T> GitResult<T> for Result<T, GitError> {
    fn git(self) -> Result<T, ProjectError> {
        self.map_err(ProjectError::from_git)
    }
}

/// A file `fair-os` did not write or lock is one of the project's own files; this crate starts no program.
impl From<fair_os::OsError> for ProjectError {
    fn from(why: fair_os::OsError) -> ProjectError {
        ProjectError(ProjectFailed::Io {
            path: why.path().to_path_buf(),
            kind: why.io_kind(),
        })
    }
}

impl From<fair_lang::Error> for ProjectError {
    fn from(why: fair_lang::Error) -> ProjectError {
        ProjectError(ProjectFailed::Language(Box::new(why)))
    }
}

/// Wraps `fair_lang::ImportError` so [`ProjectFailed`] keeps `PartialEq` and `Eq`.
#[derive(Clone, Debug)]
pub(crate) struct ImportFault(Box<fair_lang::ImportError>);

impl ImportFault {
    pub(crate) fn failure(&self) -> Failure {
        self.0.failure()
    }

    pub(crate) fn file(&self) -> Option<&RepoPath> {
        self.0.file()
    }

    pub(crate) fn inner(&self) -> &fair_lang::ImportError {
        &self.0
    }
}

impl PartialEq for ImportFault {
    fn eq(&self, other: &Self) -> bool {
        self.0.failure() == other.0.failure()
            && self.0.file() == other.0.file()
            && self.0.line() == other.0.line()
            && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for ImportFault {}

impl From<fair_lang::ImportError> for ProjectError {
    fn from(why: fair_lang::ImportError) -> ProjectError {
        ProjectError(ProjectFailed::Import(ImportFault(Box::new(why))))
    }
}

/// A ties table that still holds conflict markers does not read, by the file's own fault.
impl From<fair_ties::Unresolved> for ProjectError {
    fn from(why: fair_ties::Unresolved) -> ProjectError {
        let ties = fair_base::RepoPath::from(&fair_base::DesignFile::Ties);
        ProjectError::from(Unreadable::undecodable(&ties, why.words()))
    }
}

impl From<ProjectRefused> for ProjectError {
    fn from(why: ProjectRefused) -> ProjectError {
        ProjectError(ProjectFailed::Refused(why))
    }
}

// The words of a project's failure, each citation shown as a reader opens it.
fair_base::error!(ProjectError(ProjectFailed): fair_lang::FindingCites {
    ProjectFailed::Git(why) => [source(why)],
    ProjectFailed::Language(why) => [source(why)],
    ProjectFailed::Import(why) => [source(why.inner())],
    ProjectFailed::Unreadable(why) => [source(why)],
    ProjectFailed::Unwritten(why) => [source(why)],
    ProjectFailed::Io { path, kind } => [text(path.display()), ": ", text(kind)],
    ProjectFailed::Settings { file, line: Some(line), why } => [cite(file), ":", text(line), ": ", source(why.as_ref())],
    ProjectFailed::Settings { file, line: None, why } => [cite(file), ": ", source(why.as_ref())],
    ProjectFailed::UserSettings { path, line: Some(line), why } => [text(path.display()), ":", text(line), ": ", source(why.as_ref())],
    ProjectFailed::UserSettings { path, line: None, why } => [text(path.display()), ": ", source(why.as_ref())],
    ProjectFailed::NotAView { commit } => ["commit ", cite(&commit.id), " is no view of the job's code and design, so it is no commit the host read"],
    ProjectFailed::NotOnJob { commit } => ["commit ", cite(commit), " is on neither the job branch nor its design branch"],
    ProjectFailed::NotCode { commit } => ["commit ", cite(commit), " is a view or a commit of a design branch, so it is no commit of the code"],
    ProjectFailed::NoBranch { branch } => ["no branch is named `", text(branch.as_str()), "`"],
    ProjectFailed::Refused(why) => [then(why)],
    ProjectFailed::NoSuch { words, wanted } => ["`", text(words), "` is no ", text(wanted)],
    ProjectFailed::NoDesign(why) => [source(why)],
    ProjectFailed::Lift(why) => ["the lift does not run: ", source(why)],
    ProjectFailed::Unparsed(why) => [source(why)],
    ProjectFailed::Index { path, said } => ["the index ", text(path.display()), " does not read: ", then(said)],
    ProjectFailed::LiftRefused { files } => [
        "the lift adds only to a design that fmt and the ties table's writer leave as it is, and they would rewrite ",
        each(files, ", ", |file| [cite(&RepoPath::from(file))]),
        ". `fairbanks lift DESIGN_DIR normalize` writes them so, and changes no other file",
    ],
    ProjectFailed::Untied { node, why: Some(why) } => ["the lift's row of ", cite(node), " does not stand: ", then(why)],
    ProjectFailed::Untied { node, why: None } => ["the lift's row of ", cite(node), " does not stand: no code deliverable of the design holds its item"],
});

// The words of a settings file's fault, after "is no" where a name is given.
fair_base::error!(SettingFault: fair_lang::FindingCites {
    SettingFault::Unread { said } => [then(said)],
    SettingFault::NoModel => ["a model's name is empty"],
    SettingFault::NoBranch(why) => [source(why)],
    SettingFault::NoLayer(why) => [source(why)],
    SettingFault::TooLarge { key, gib } => [text(key), " = ", text(gib), " is more bytes than this machine counts"],
    SettingFault::EmptyOrchestrator => ["`orchestrator` command starts with an empty program name"],
});

/// What a word was read as, after "is no".
impl fmt::Display for Wanted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Wanted::Node => "node of the design",
            Wanted::Folder => "folder of the design",
            Wanted::Region => "node or folder of the design",
            Wanted::CodeFile => "code file of a deliverable",
            Wanted::CodeItem => "item of the code file",
        })
    }
}

impl ProjectRefused {
    /// The operation a person runs again once they act on the refusal, none when it is no start's or finish's.
    pub(crate) fn again(&self) -> Option<CallAgain> {
        match self {
            ProjectRefused::DetachedHead | ProjectRefused::ScratchCheckedOut { .. } => {
                Some(CallAgain::Start)
            }
            ProjectRefused::UncommittedDesign { .. }
            | ProjectRefused::PushedNotMerged { .. }
            | ProjectRefused::MarkersLeft { .. }
            | ProjectRefused::Untaken { .. }
            | ProjectRefused::DesignMainMoved
            | ProjectRefused::JobDesignMoved => Some(CallAgain::Finish),
            ProjectRefused::NotMerged { .. } | ProjectRefused::Conflicts { .. } => {
                Some(CallAgain::FinishOrDrop)
            }
            ProjectRefused::NativeDesign
            | ProjectRefused::NoDesignBranch
            | ProjectRefused::NothingDiffers
            | ProjectRefused::NoLocalDesign
            | ProjectRefused::TooledRootAtHead
            | ProjectRefused::RootNotTooled { .. }
            | ProjectRefused::LocalPathsTracked { .. }
            | ProjectRefused::Unfollowed { .. }
            | ProjectRefused::Unlaid { .. } => None,
        }
    }
}

// The refusal's words: the checkout's fact and what a person does in it, short of running an operation again, which [`ProjectRefused::again`] states.
fair_base::words!(ProjectRefused: fair_lang::FindingCites {
    ProjectRefused::DetachedHead => ["HEAD is detached, so no branch is the job's. Switch to a branch"],
    ProjectRefused::ScratchCheckedOut { branch, scratch, at, exists: true } => [
        "this checkout is on the default branch `", text(branch.as_str()),
        "`, where a host never commits. The scratch branch `", text(scratch.as_str()),
        "` is checked out in `", text(at.display()),
        "`. Switch this checkout to a branch of its own with `git switch -c <branch>`",
    ],
    ProjectRefused::ScratchCheckedOut { branch, scratch, at, exists: false } => [
        "this checkout is on the default branch `", text(branch.as_str()),
        "`, where a host never commits. The scratch branch `", text(scratch.as_str()),
        "` is checked out in `", text(at.display()),
        "`. That checkout no longer exists. Run `git worktree prune`",
    ],
    ProjectRefused::NativeDesign => ["this project is native, so its design is committed with `git commit`"],
    ProjectRefused::NoDesignBranch => ["no tooled job has started in this checkout, so it has no design branch"],
    ProjectRefused::NothingDiffers => ["no local file differs from the job's design branch"],
    ProjectRefused::UncommittedDesign { paths } => [
        "the checkout holds design edits no commit holds: ",
        each(paths, ", ", |path| [cite(path)]),
        ". Commit them on the job's design branch or revert them",
    ],
    ProjectRefused::NoLocalDesign => ["the design is in the job's own commits, so there is no local design to drop"],
    ProjectRefused::PushedNotMerged { branch } => ["the tip of `", text(branch.as_str()), "` is pushed but on no default branch. Push the tip and merge it"],
    ProjectRefused::NotMerged { branch, defaults } if defaults.is_empty() => [
        "the code of `", text(branch.as_str()), "` is not on a default branch yet. Merge its pull request and update the default branch. If a squash of it was amended, merge the default branch into `", text(branch.as_str()), "`, commit `", text(branch.as_str()), "` to the squash's tree, and let the host read it",
    ],
    ProjectRefused::NotMerged { branch, defaults } => [
        "the code of `", text(branch.as_str()), "` is not on ",
        each(defaults, " or ", |name| [text(name.as_str())]),
        " yet. Merge its pull request and update the default branch. If a squash of it was amended, merge the default branch into `", text(branch.as_str()), "`, commit `", text(branch.as_str()), "` to the squash's tree, and let the host read it",
    ],
    ProjectRefused::Conflicts { paths, resolve, earlier: Some(earlier), .. } => [
        "merging the job's design into ", text(DESIGN_MAIN), " conflicts in ",
        each(paths, ", ", |path| [cite(path)]),
        ". Resolve the conflict markers in the copies under ", text(resolve.display()),
        ", where ", text(DESIGN_MAIN), "'s lines come first and the job's second, or remove a copy to remove its file. The copies of the earlier merge, which another finish or land moved on from, are now under ", text(earlier.display()), ".",
    ],
    ProjectRefused::Conflicts { paths, resolve, earlier: None, .. } => [
        "merging the job's design into ", text(DESIGN_MAIN), " conflicts in ",
        each(paths, ", ", |path| [cite(path)]),
        ". Resolve the conflict markers in the copies under ", text(resolve.display()),
        ", where ", text(DESIGN_MAIN), "'s lines come first and the job's second, or remove a copy to remove its file.",
    ],
    ProjectRefused::MarkersLeft { paths, resolve } => [
        "the copies of ", each(paths, ", ", |path| [cite(path)]),
        " under ", text(resolve.display()), " still hold conflict markers, or a table there does not read. Resolve them",
    ],
    ProjectRefused::Untaken { paths, resolve } => [
        "the copies of ", each(paths, ", ", |path| [cite(path)]),
        " under ", text(resolve.display()), " do not read as a design, or key a node the design keys already. Fix them",
    ],
    ProjectRefused::TooledRootAtHead => ["the design committed at HEAD sets mode tooled in its settings, but a tooled design is never committed on the job branch"],
    ProjectRefused::RootNotTooled { branch } => ["the design on ", text(branch), " does not set mode tooled. Add `mode = \"tooled\"` to its design/meta/settings.toml"],
    ProjectRefused::LocalPathsTracked { paths } => [
        "tooled mode keeps ", each(paths, ", ", |path| [cite(path)]),
        " local, but the job branch holds it. Move the design root to a directory the shared repository does not use",
    ],
    ProjectRefused::DesignMainMoved => [text(DESIGN_MAIN), " moved since the finish read it"],
    ProjectRefused::JobDesignMoved => ["the job's design branch holds a commit made since the finish read it"],
    ProjectRefused::Unfollowed { paths } => [
        "the checkout's own edits of ", each(paths, ", ", |path| [cite(path)]),
        " do not merge with the design laid in it, or do not read, so its local files stay as they were. Bring your edits onto that design's files by hand",
    ],
    ProjectRefused::Unlaid { paths } => [
        "git access never laid a design in this checkout, and its own copies of ", each(paths, ", ", |path| [cite(path)]),
        " differ from the job's design, so its local files stay as they were. Make them match the job's design, or move them aside",
    ],
});

// What became of a tooled job's design.
fair_base::words!(DesignEnded(DesignOutcome): fair_lang::FindingCites {
    DesignOutcome::Merged(DesignMerge { commit, .. }) => [
        "Merged the job's design into the design main as ", cite(commit.id()), ".",
    ],
    DesignOutcome::Dropped => ["Dropped the job's design edits."],
    DesignOutcome::Nothing => ["The job's design added nothing."],
});

// What one checkout did when a finish laid the design main.
fair_base::words!(CheckoutFollow: fair_lang::FindingCites {
    CheckoutFollow { checkout, took: Took(TookAs::Failed(why)) } => [
        text(checkout.display()), " did not take the design main: ", then(why),
    ],
    CheckoutFollow { checkout, took: Took(TookAs::Unlaid) } => [
        text(checkout.display()),
        " did not take the design main: git access never laid a design there, so its local files are yours alone and stay as they are.",
    ],
    CheckoutFollow { checkout, took: Took(TookAs::Laid(Followed { kept, left, unsettled })) } => [
        text(checkout.display()), " took the design main.",
        text(if left.is_empty() { "" } else { " Your edits of " }),
        each(left, ", ", |path| [cite(path)]),
        text(if left.is_empty() { "" } else { " do not merge or do not read, so they stay as you left them." }),
        text(if unsettled.is_empty() { "" } else { " " }),
        each(unsettled, ", ", |path| [cite(path)]),
        text(if unsettled.is_empty() { "" } else { " holds your rows and the design main's, and the merge does not take yours: choose between each link's rows marked as a conflict, or key a node as the design does." }),
        text(if kept.is_empty() { "" } else { " You changed " }),
        each(kept, ", ", |path| [cite(path)]),
        text(if kept.is_empty() { "" } else { " while it ran, so they stay." }),
    ],
});

// What a tooled finish did, in the project's words.
fair_base::words!(DesignFinished: fair_lang::FindingCites {
    DesignFinished { end, follows } if follows.is_empty() => [then(end)],
    DesignFinished { end, follows } => [
        then(end), " ", each(follows, " ", |follow| [then(follow)]),
    ],
});
