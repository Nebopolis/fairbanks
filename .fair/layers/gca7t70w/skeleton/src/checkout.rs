//! The checkout that holds a folder, its repository refused when gix would
//! misread it, and the other checkouts of its repository.

use std::path::{Path, PathBuf};

use fair_base::Resolved;
use fair_os::Disk;

use crate::CheckoutError;

/// The checkout that holds a folder: its root, and the root of its repository's main checkout. Git access opens the repository at its root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    root: Resolved,
    main: Resolved,
    /// The checkout a write over the whole repository claims.
    whole: Resolved,
}

impl Checkout {
    /// The checkout that holds `dir`.
    ///
    /// # Errors
    /// When no checkout holds `dir`, an unsupported-form error when its repository keeps its refs or hashes its objects in a form gix does not read, or a git error when a git directory above `dir` does not open.
    pub fn holding(dir: &Path) -> Result<Checkout, CheckoutError> {
        todo!()
    }

    /// The checkout that holds `dir`, or none when no repository holds it.
    ///
    /// # Errors
    /// As [`Checkout::holding`], but for a directory no repository holds.
    pub fn found(dir: &Path) -> Result<Option<Checkout>, CheckoutError> {
        todo!()
    }

    /// The checkout that holds `dir`, when it is a checkout of the repository whose main checkout is `main`.
    ///
    /// # Errors
    /// As [`Checkout::holding`], or when the checkout is another repository's.
    pub fn holding_of(main: &Resolved, dir: &Path) -> Result<Checkout, CheckoutError> {
        todo!()
    }

    /// Its root.
    #[must_use]
    pub fn root(&self) -> &Resolved {
        todo!()
    }

    /// The root of its repository's main checkout: the folder that holds the shared git directory as `.git`, or that directory itself for a bare one.
    #[must_use]
    pub fn main_root(&self) -> &Resolved {
        todo!()
    }

    /// The checkout a write over the whole repository, such as a removal of a job's refs, claims: the main checkout, or, for a bare repository, which has none, this one.
    #[must_use]
    pub fn whole_write_root(&self) -> &Resolved {
        todo!()
    }

    /// The root of every checkout of its repository whose folder is there, the main checkout's first.
    ///
    /// # Errors
    /// When the shared git directory does not open, or its worktrees do not list.
    pub fn all(&self) -> Result<Vec<Resolved>, CheckoutError> {
        todo!()
    }
}

/// The unsupported repository format description, checking `extensions.refStorage`
/// before `extensions.objectFormat`.
fn unsupported_form(
    refs: Option<gix::bstr::BString>,
    hash: Option<gix::bstr::BString>,
) -> Option<fair_base::CitedText<fair_base::Uncited>> {
    todo!()
}

/// The repository that holds `dir`, refused when gix would misread it: a ref
/// store other than files, or objects hashed other than by SHA-1. A git
/// directory found above `dir` that does not open is git's failure, not the
/// absence of a repository.
fn discover(dir: &Path) -> Result<gix::Repository, CheckoutError> {
    todo!()
}

/// Why the repository that holds `dir` did not open, as gix said `why`: no git directory above `dir`, a form gix does not read, or a git directory that did not open.
fn unopened(dir: &Path, why: gix::Error) -> CheckoutError {
    todo!()
}

/// The main checkout's root of the repository whose shared git directory is `common`.
fn main_of(common: PathBuf) -> PathBuf {
    todo!()
}

/// The checkout's root of `repo`, which a repository with no checkout lacks.
fn workdir(repo: &gix::Repository, dir: &Path) -> Result<Resolved, CheckoutError> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_of_strips_dot_git_only_with_non_empty_parent() {
        todo!()
    }
}
