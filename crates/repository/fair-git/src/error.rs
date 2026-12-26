//! What a git failure and a refusal say to a person, and what a refusal and
//! a land's end hold.

use crate::{Cause, GitError, Landing, PatchFault, PatchFaultKind, RefName, Refusal, Refuser};
use fair_base::{Cited, Fails, Failure, OwnWords as _, RepoDir, RepoPath, Unreadable};

impl GitError {
    /// The file at fault, where a file that is there does not decode.
    #[must_use]
    pub fn file(&self) -> Option<&RepoPath> {
        match &self.0 {
            Cause::Unreadable(why) => why.file(),
            Cause::Ran { .. }
            | Cause::Start { .. }
            | Cause::Store { .. }
            | Cause::FilterDelayed { .. }
            | Cause::Unanswered { .. }
            | Cause::Io { .. }
            | Cause::NoCommit { .. }
            | Cause::Missing { .. }
            | Cause::Checkout(_)
            | Cause::WrongKind { .. }
            | Cause::PatchRefused(_)
            | Cause::NoIdentity
            | Cause::NoLine { .. }
            | Cause::RefMoved { .. }
            | Cause::PartMoved { .. }
            | Cause::StagedInTheWay { .. }
            | Cause::ClaimElsewhere { .. }
            | Cause::WorktreeInside { .. }
            | Cause::Unheld { .. } => None,
        }
    }

    /// Whether it left the ref `name` moved, where a transaction failed part way and could not go back.
    pub(crate) fn left_moved(&self, name: &RefName) -> bool {
        matches!(&self.0, Cause::PartMoved { refs, .. } if refs.contains(name))
    }

    /// The read of the file at `path` that failed so, as a revision's files state it: a submodule the checkout does not hold is the files' own state, and every other failure git's.
    #[must_use]
    pub fn unread(self, path: &RepoPath) -> Unreadable {
        match &self.0 {
            Cause::Unheld { submodule, .. } => Unreadable::unheld(submodule, self.words()),
            Cause::Ran { .. }
            | Cause::Start { .. }
            | Cause::Store { .. }
            | Cause::FilterDelayed { .. }
            | Cause::Unanswered { .. }
            | Cause::Io { .. }
            | Cause::NoCommit { .. }
            | Cause::Missing { .. }
            | Cause::Checkout(_)
            | Cause::WrongKind { .. }
            | Cause::PatchRefused(_)
            | Cause::NoIdentity
            | Cause::Unreadable(_)
            | Cause::NoLine { .. }
            | Cause::RefMoved { .. }
            | Cause::PartMoved { .. }
            | Cause::StagedInTheWay { .. }
            | Cause::ClaimElsewhere { .. }
            | Cause::WorktreeInside { .. } => {
                Unreadable::unread(path, self.failure(), self.words())
            }
        }
    }

    /// The listing of the files under `dir` that failed so, as [`GitError::unread`] states a read.
    #[must_use]
    pub fn unlisted(self, dir: &RepoDir) -> Unreadable {
        match &self.0 {
            Cause::Unheld { submodule, .. } => Unreadable::unheld(submodule, self.words()),
            Cause::Ran { .. }
            | Cause::Start { .. }
            | Cause::Store { .. }
            | Cause::FilterDelayed { .. }
            | Cause::Unanswered { .. }
            | Cause::Io { .. }
            | Cause::NoCommit { .. }
            | Cause::Missing { .. }
            | Cause::Checkout(_)
            | Cause::WrongKind { .. }
            | Cause::PatchRefused(_)
            | Cause::NoIdentity
            | Cause::Unreadable(_)
            | Cause::NoLine { .. }
            | Cause::RefMoved { .. }
            | Cause::PartMoved { .. }
            | Cause::StagedInTheWay { .. }
            | Cause::ClaimElsewhere { .. }
            | Cause::WorktreeInside { .. } => {
                Unreadable::listing(dir, self.failure(), self.words())
            }
        }
    }
}

/// A file that does not decode and a submodule the checkout does not hold are what the files gave, and a checkout not found is as the checkout's error says; a claim on another checkout, a ref that moved and a staged file in the way are the state's refusals; every other failure is git's.
impl Fails for GitError {
    fn failure(&self) -> Failure {
        match &self.0 {
            Cause::Unreadable(why) => why.failure(),
            Cause::Checkout(why) => why.failure(),
            Cause::ClaimElsewhere { .. }
            | Cause::WorktreeInside { .. }
            | Cause::RefMoved { .. }
            | Cause::StagedInTheWay { .. } => Failure::REFUSED,
            Cause::Unheld { .. } => Failure::INVALID,
            Cause::Ran { .. }
            | Cause::Start { .. }
            | Cause::Store { .. }
            | Cause::FilterDelayed { .. }
            | Cause::Unanswered { .. }
            | Cause::Io { .. }
            | Cause::NoCommit { .. }
            | Cause::Missing { .. }
            | Cause::WrongKind { .. }
            | Cause::PatchRefused(_)
            | Cause::NoIdentity
            | Cause::PartMoved { .. }
            | Cause::NoLine { .. } => Failure::GIT,
        }
    }
}

/// A land refusal is git's.
impl Fails for Refusal {
    fn failure(&self) -> Failure {
        Failure::GIT
    }
}

// What git's failures say, each file cited and each failure it wraps passed on.
fair_base::error!(GitError(Cause): Cited {
    Cause::Ran { args, end } if end.succeeded() => [
        "git ", text(args), " printed more than a run keeps, so its answer is not whole",
    ],
    Cause::Ran { args, end } => ["git ", text(args), ": ", text(end)],
    Cause::Start { kind } => ["git did not start: ", text(kind)],
    Cause::Store { what, said } => [text(what), ": ", source(said)],
    Cause::FilterDelayed { path } => [
        "a filter delayed its answer for ", cite(path), ", which is written whole",
    ],
    Cause::Unanswered { args, printed } => [
        "git ", text(args), " printed `", then(printed), "`, which is not its answer",
    ],
    Cause::Io { path, kind } => [text(path.display()), ": ", text(kind)],
    Cause::NoCommit { rev } => ["no commit is named `", text(rev), "`"],
    Cause::Missing { object } => ["the repository holds no object ", text(object)],
    Cause::Checkout(why) => [source(why)],
    Cause::WrongKind { name, wanted } => [text(name), " holds no ", text(wanted)],
    Cause::PatchRefused(why) => ["the patch does not apply: ", source(why)],
    Cause::NoIdentity => ["the repository's config names no author; set user.name and user.email"],
    Cause::Unreadable(why) => [source(why)],
    Cause::NoLine { path, line } => [cite(path), " has no line ", text(line)],
    Cause::RefMoved { name } => ["ref ", text(name), " moved before it could be updated"],
    Cause::PartMoved { refs, said } => [
        each(refs, ", ", |name| [text(name)]),
        " moved and could not go back after the rest of the refs did not move: ", source(said),
    ],
    Cause::StagedInTheWay { paths } => [
        "the index holds ", each(paths, ", ", |path| [cite(path)]),
        " where the branch has a file or a folder of its own",
    ],
    Cause::ClaimElsewhere { claimed } => [
        "the claim given is on the checkout ", text(claimed.display()), ", not this one",
    ],
    Cause::WorktreeInside { inside } => [
        "the worktree ", text(inside.display()), " stands inside it and would be removed with it",
    ],
    Cause::Unheld { submodule, commit } => [
        "the submodule ", cite(submodule), " is not here: its link pins the commit ", cite(commit),
        ", which no repository here holds; `git submodule update --init ", text(submodule.path_text()),
        "` fetches it",
    ],
});

// Why a person's patch does not apply, each file cited.
fair_base::error!(PatchFault(PatchFaultKind): Cited {
    PatchFaultKind::Unread { said } => ["it does not read: ", source(said)],
    PatchFaultKind::NoPath(why) => [source(why)],
    PatchFaultKind::Binary { path } => [cite(path), "'s patch is binary"],
    PatchFaultKind::Undecodable(why) => [source(why)],
    PatchFaultKind::Unapplied { path, said } => [cite(path), ": ", source(said)],
});

// Its refusal of a land, each path in its way cited, and what git printed when its checkout refused.
fair_base::words!(Refusal: Cited {
    Refusal { by: Refuser::InTheWay, paths } => [
        "the checkout holds ", each(paths, ", ", |path| [cite(path)]), " outside the index",
    ],
    Refusal { by: Refuser::Edited, paths } => [
        "the checkout changed ", each(paths, ", ", |path| [cite(path)]),
    ],
    Refusal { by: Refuser::Checkout(printed), paths } => [
        "git's checkout refused over ", each(paths, ", ", |path| [cite(path)]), ": ", then(printed.err()),
    ],
});

/// A program that did not start is git's; every other failure `fair-os` gives is a file's.
impl From<fair_os::OsError> for GitError {
    fn from(why: fair_os::OsError) -> GitError {
        let kind = why.io_kind();
        GitError(if why.failure() == Failure::PROCESS {
            Cause::Start { kind }
        } else {
            Cause::Io {
                path: why.path().to_path_buf(),
                kind,
            }
        })
    }
}

impl From<fair_checkout::CheckoutError> for GitError {
    fn from(why: fair_checkout::CheckoutError) -> GitError {
        GitError(Cause::Checkout(why))
    }
}

impl Refusal {
    /// The paths in the way.
    #[must_use]
    pub fn paths(&self) -> &[RepoPath] {
        &self.paths
    }
}

impl<T> Landing<T> {
    /// The same end, its land read as `U`.
    pub fn map<U>(self, read: impl FnOnce(T) -> U) -> Landing<U> {
        match self {
            Landing::Landed(landed) => Landing::Landed(read(landed)),
            Landing::Refused(refusal) => Landing::Refused(refusal),
            Landing::Stale => Landing::Stale,
            Landing::Unrestored(unrestored) => Landing::Unrestored(unrestored),
        }
    }

    /// Whether the land is over with nothing moved, refused or stale, so the checkout holds the files it was built on.
    #[must_use]
    pub fn ended_unmoved(&self) -> bool {
        matches!(self, Landing::Refused(_) | Landing::Stale)
    }
}

/// The parts of the land that moved; an end that moved nothing has none.
impl<P, T: fair_base::Parts<P>> fair_base::Parts<P> for Landing<T> {
    fn parts(&self, each: &mut dyn FnMut(P)) {
        match self {
            Landing::Landed(landed) => landed.parts(each),
            Landing::Refused(_) | Landing::Stale | Landing::Unrestored(_) => {}
        }
    }
}
