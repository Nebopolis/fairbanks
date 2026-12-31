use fair_base::{InDeliverable, RepoDir, RepoPath, Unreadable};
use fair_lang::{KindError, LayerName};
use fair_project::ProjectError;
use fair_ties::TieRole;

use crate::{DeriveName, RowHead};

/// Every error a layer, or the contract's edge reading a target's kinds, returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerError(pub(crate) Laid);

/// Why a layer failed. Only this crate makes these cases, and the error reads them through its own methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Laid {
    /// The project does not read, such as a git read of the history.
    Project(ProjectError),
    /// A file does not read, a code file among them.
    Unreadable(Unreadable),
    /// A read of the design refuses.
    Language(Box<fair_lang::Error>),
    /// The kinds the targets declare do not read as the language takes them, or two share a name, a layer's name or a code.
    Kind(KindError),
    /// Two kinds of row take one head, or one head starts another: two targets', a target's and the engine's, or the host's and another.
    #[non_exhaustive]
    TwoRowHeads(RowHead),
    /// Two derives claim one file under a deliverable's folder.
    TwoDerives(DeriveName, DeriveName, InDeliverable),
    /// Two layers of one kind say they judge rows of the ties table of one role, which then has no one judge.
    TwoJudges(LayerName, LayerName, TieRole),
    /// Two layers say a run of them applies the suggested edit of rows of the kind with this head.
    #[non_exhaustive]
    TwoApply(RowHead),
    /// A layer applies the suggested edit of a kind of row its kind does not declare.
    AppliesUndeclared(LayerName, RowHead),
    /// A layer's worker may state rows of a role its positions may not write.
    StatesUnwritable(LayerName, TieRole),
    /// A kind keeps its deliverables' state in a folder another kind or one of the shared files takes.
    KeptTaken(RepoDir),
    /// A layer names as upstream a layer its kind does not run before it.
    Upstream(LayerName, LayerName),
    /// A layer declares `runs_docs` without `runs_checks` or while deferring doc lints.
    RunsDocsInvalid(LayerName),
    /// A position wrote a row of a role its layer neither writes nor judges.
    Unwritable(TieRole),
    /// The bytes a kind's indexer wrote do not read as a code index.
    Index(fair_code::CodeError),
    /// A file a layer wrote does not print from its form.
    Unprinted(std::io::ErrorKind),
    /// A file does not read as the form a layer reads it into, the reader's fault.
    Malformed(Option<RepoPath>, fair_base::Foreign),
    /// A program a position runs was ended by the machine, so it says nothing of what it was run on.
    Unanswered(String),
    /// A unit the layer stated waits on or follows a unit of a layer not upstream of its own.
    #[non_exhaustive]
    Downstream {
        /// The unit.
        unit: crate::UnitKey,
        /// The layer it names.
        layer: LayerName,
    },
    /// A unit or a part stands in two places of what the layer stated.
    StatedTwice(crate::UnitKey),
}

/// An input that does not read as a form a layer reads it into is the input's fault.
impl From<fair_form::Fault> for LayerError {
    fn from(fault: fair_form::Fault) -> LayerError {
        LayerError(Laid::Malformed(None, fair_base::Foreign::new(fault)))
    }
}

// What a layer's failures say, each layer and check cited and each error it wraps passed on.
fair_base::error!(LayerError(Laid): fair_lang::FindingCites {
    Laid::Project(error) => [source(error)],
    Laid::Unreadable(error) => [source(error)],
    Laid::Language(error) => [source(&**error)],
    Laid::Kind(error) => [source(error)],
    Laid::TwoRowHeads(head) => [
        "two kinds of row take the head `", text(head), "`, or one starts the other",
    ],
    Laid::TwoDerives(a, b, file) => [
        "derives `", text(a), "` and `", text(b), "` both derive `", text(file), "`",
    ],
    Laid::TwoJudges(a, b, role) => [
        "layers ", cite(a), " and ", cite(b), " of one kind both judge `", text(role), "` rows",
    ],
    Laid::TwoApply(head) => [
        "two layers apply the suggested edit of `", text(head), "` rows",
    ],
    Laid::AppliesUndeclared(layer, head) => [
        "layer ", cite(layer), " applies `", text(head), "` rows, which its kind does not declare",
    ],
    Laid::StatesUnwritable(layer, role) => [
        "layer ", cite(layer), " lets its worker state `", text(role),
        "` rows, which it neither writes nor judges",
    ],
    Laid::KeptTaken(folder) => [
        "the kept folder ", cite(folder), " is another kind's or a shared file's",
    ],
    Laid::Upstream(layer, up) => [
        "layer ", cite(layer), " names ", cite(up), " upstream, which its kind does not run before it",
    ],
    Laid::RunsDocsInvalid(layer) => [
        "layer ", cite(layer), " sets `runs_docs`, which requires `runs_checks` and `defers_doc_lints = false`",
    ],
    Laid::Unwritable(role) => [
        "the layer wrote a `", text(role), "` row, a role it may not write",
    ],
    Laid::Index(why) => [source(why)],
    Laid::Unprinted(kind) => ["a file the layer wrote does not print: ", text(kind)],
    Laid::Malformed(Some(path), why) => [cite(path), " does not read as its form: ", source(why)],
    Laid::Malformed(None, why) => ["a file does not read as its form: ", source(why)],
    Laid::Unanswered(why) => ["a run gave no answer: ", text(why)],
    Laid::Downstream { unit, layer } => [
        "the unit ", text(unit.as_str()), " waits on the layer ", cite(layer),
        ", which is not upstream of its own",
    ],
    Laid::StatedTwice(key) => [
        "the layer states ", text(key.as_str()), " in two places",
    ],
});

/// The project's, the file's or the language's own answer, the files' for a malformed file, a process failure for a broken code index, and the tool's own rule for every layer contract fault.
impl fair_base::Fails for LayerError {
    fn failure(&self) -> fair_base::Failure {
        match &self.0 {
            Laid::Project(error) => error.failure(),
            Laid::Unreadable(unread) => unread.failure(),
            Laid::Language(error) => error.failure(),
            Laid::Malformed(..) => fair_base::Failure::INVALID,
            Laid::Index(_) | Laid::Unanswered(_) => fair_base::Failure::PROCESS,
            Laid::Kind(_)
            | Laid::TwoRowHeads(_)
            | Laid::TwoDerives(..)
            | Laid::TwoJudges(..)
            | Laid::TwoApply(_)
            | Laid::AppliesUndeclared(..)
            | Laid::StatesUnwritable(..)
            | Laid::KeptTaken(_)
            | Laid::Upstream(..)
            | Laid::RunsDocsInvalid(_)
            | Laid::Unprinted(_)
            | Laid::Unwritable(_)
            | Laid::Downstream { .. }
            | Laid::StatedTwice(_) => fair_base::Failure::BROKEN,
        }
    }
}

impl LayerError {
    /// A run a position made that the machine ended, which `why` says, so it answers nothing.
    #[must_use]
    pub fn unanswered(why: String) -> LayerError {
        LayerError(Laid::Unanswered(why))
    }

    /// A file at `path` that does not read as its form, with the reader's fault `why`.
    #[must_use]
    pub fn malformed(
        path: RepoPath,
        why: impl std::error::Error + Send + Sync + 'static,
    ) -> LayerError {
        LayerError(Laid::Malformed(Some(path), fair_base::Foreign::new(why)))
    }

    /// The file at fault, where the failure names one.
    #[must_use]
    pub fn file(&self) -> Option<&RepoPath> {
        match &self.0 {
            Laid::Project(error) => error.file(),
            Laid::Unreadable(unread) => unread.file(),
            Laid::Malformed(path, _) => path.as_ref(),
            Laid::Language(_)
            | Laid::Kind(_)
            | Laid::TwoRowHeads(_)
            | Laid::TwoDerives(..)
            | Laid::TwoJudges(..)
            | Laid::TwoApply(_)
            | Laid::AppliesUndeclared(..)
            | Laid::StatesUnwritable(..)
            | Laid::KeptTaken(_)
            | Laid::Upstream(..)
            | Laid::RunsDocsInvalid(_)
            | Laid::Unprinted(_)
            | Laid::Unwritable(_)
            | Laid::Index(_)
            | Laid::Unanswered(_)
            | Laid::Downstream { .. }
            | Laid::StatedTwice(_) => None,
        }
    }
}

impl From<Unreadable> for LayerError {
    fn from(error: Unreadable) -> LayerError {
        LayerError(Laid::Unreadable(error))
    }
}

impl From<fair_lang::Error> for LayerError {
    fn from(error: fair_lang::Error) -> LayerError {
        LayerError(Laid::Language(Box::new(error)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_base::{Fails as _, Failure, RepoPath};

    #[test]
    fn layer_own_errors_are_broken_and_not_files_fault() {
        let own = [
            LayerError(Laid::Unwritable(TieRole::PAGE)),
            LayerError(Laid::TwoRowHeads(fair_base::fixed!(RowHead, "dup"))),
            LayerError(Laid::Unprinted(std::io::ErrorKind::Other)),
        ];
        for error in own {
            assert_eq!(error.failure(), Failure::BROKEN, "{error}");
            assert!(!error.failure().of_the_files(), "{error}");
        }
        let file = fair_base::fixed!(RepoPath, "Cargo.toml");
        let malformed = LayerError::malformed(file, std::io::Error::other("bad toml"));
        assert_eq!(malformed.failure(), Failure::INVALID);
        assert!(malformed.failure().of_the_files());
    }
}
