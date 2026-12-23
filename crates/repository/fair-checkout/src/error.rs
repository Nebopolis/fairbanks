//! Why a checkout is not found or a claim is not taken.

use std::path::{Path, PathBuf};

/// Why a checkout is not found or a claim is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutError(Cause);

/// Why a checkout is not found or a claim is not taken, each case made only here.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cause {
    /// No repository holds the directory.
    NoRepository {
        /// The directory.
        dir: PathBuf,
    },
    /// A checkout holds the directory, and it is another repository's.
    Elsewhere {
        /// The directory.
        dir: PathBuf,
    },
    /// The repository keeps its refs or hashes its objects in a form gix does not read, such as a reftable ref store.
    Unsupported {
        /// The repository's git directory.
        dir: PathBuf,
        /// The form, as the reader names it.
        form: fair_base::CitedText<fair_base::Uncited>,
    },
    /// A git directory holds the directory asked, and it did not open, such as while its config is being written.
    Unopened {
        /// The git directory.
        dir: PathBuf,
        /// What gix said.
        said: fair_base::Foreign,
    },
    /// The worktrees of the main checkout at the directory did not list.
    Worktrees {
        /// The main checkout.
        dir: PathBuf,
        /// What gix said.
        said: fair_base::Foreign,
    },
    /// A file of the claim did not read or write.
    Io {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        kind: std::io::ErrorKind,
    },
}

// Why a checkout is not found or a claim is not taken, each path written plainly.
fair_base::error!(CheckoutError(Cause): fair_base::Cited {
    Cause::NoRepository { dir } => [text(dir.display()), " is not inside a git repository"],
    Cause::Elsewhere { dir } => [text(dir.display()), " is a checkout of another repository"],
    Cause::Unsupported { dir, form } => [
        "the repository at ", text(dir.display()), " keeps its refs or objects as ",
        then(form), ", which this tool does not read",
    ],
    Cause::Unopened { dir, said } => [
        "the repository at ", text(dir.display()), " does not open: ", source(said),
    ],
    Cause::Worktrees { dir, said } => [
        "the worktrees of ", text(dir.display()), " do not list: ", source(said),
    ],
    Cause::Io { path, kind } => [text(path.display()), ": ", text(kind)],
});

impl CheckoutError {
    pub(crate) fn no_repository(dir: &Path) -> CheckoutError {
        CheckoutError(Cause::NoRepository {
            dir: dir.to_path_buf(),
        })
    }

    pub(crate) fn elsewhere(dir: &Path) -> CheckoutError {
        CheckoutError(Cause::Elsewhere {
            dir: dir.to_path_buf(),
        })
    }

    pub(crate) fn unsupported(
        dir: &Path,
        form: fair_base::CitedText<fair_base::Uncited>,
    ) -> CheckoutError {
        CheckoutError(Cause::Unsupported {
            dir: dir.to_path_buf(),
            form,
        })
    }

    pub(crate) fn unopened(
        dir: &Path,
        said: impl std::error::Error + Send + Sync + 'static,
    ) -> CheckoutError {
        CheckoutError(Cause::Unopened {
            dir: dir.to_path_buf(),
            said: fair_base::Foreign::new(said),
        })
    }

    pub(crate) fn worktrees(
        dir: &Path,
        said: impl std::error::Error + Send + Sync + 'static,
    ) -> CheckoutError {
        CheckoutError(Cause::Worktrees {
            dir: dir.to_path_buf(),
            said: fair_base::Foreign::new(said),
        })
    }

    pub(crate) fn io(path: &Path, kind: std::io::ErrorKind) -> CheckoutError {
        CheckoutError(Cause::Io {
            path: path.to_path_buf(),
            kind,
        })
    }

    /// Whether no repository holds the directory asked.
    pub(crate) fn is_outside(&self) -> bool {
        matches!(self.0, Cause::NoRepository { .. })
    }
}

/// A directory no repository holds names nothing, and every other failure is git's.
impl fair_base::Fails for CheckoutError {
    fn failure(&self) -> fair_base::Failure {
        match &self.0 {
            Cause::NoRepository { .. } => fair_base::Failure::NOT_FOUND,
            Cause::Elsewhere { .. }
            | Cause::Unsupported { .. }
            | Cause::Unopened { .. }
            | Cause::Worktrees { .. }
            | Cause::Io { .. } => fair_base::Failure::GIT,
        }
    }
}

/// Every failure `fair-os` gives a claim is a file's; a claim starts no program.
impl From<fair_os::OsError> for CheckoutError {
    fn from(why: fair_os::OsError) -> CheckoutError {
        CheckoutError::io(why.path(), why.io_kind())
    }
}
