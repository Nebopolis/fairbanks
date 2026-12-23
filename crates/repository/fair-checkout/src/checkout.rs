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
        let repo = discover(dir)?;
        let none = || CheckoutError::no_repository(dir);
        let main = Disk::resolved(&main_of(Disk::real(repo.common_dir())))?.ok_or_else(none)?;
        let root = workdir(&repo, dir)?;
        let bare = (repo.main_repo())
            .map_err(|why| CheckoutError::worktrees(&main, why))?
            .workdir()
            .is_none();
        Ok(Checkout {
            whole: if bare { root.clone() } else { main.clone() },
            root,
            main,
        })
    }

    /// The checkout that holds `dir`, or none when no repository holds it.
    ///
    /// # Errors
    /// As [`Checkout::holding`], but for a directory no repository holds.
    pub fn found(dir: &Path) -> Result<Option<Checkout>, CheckoutError> {
        match Checkout::holding(dir) {
            Ok(found) => Ok(Some(found)),
            Err(why) if why.is_outside() => Ok(None),
            Err(why) => Err(why),
        }
    }

    /// The checkout that holds `dir`, when it is a checkout of the repository whose main checkout is `main`.
    ///
    /// # Errors
    /// As [`Checkout::holding`], or when the checkout is another repository's.
    pub fn holding_of(main: &Resolved, dir: &Path) -> Result<Checkout, CheckoutError> {
        let found = Checkout::holding(dir)?;
        if found.main == *main {
            Ok(found)
        } else {
            Err(CheckoutError::elsewhere(dir))
        }
    }

    /// Its root.
    #[must_use]
    pub fn root(&self) -> &Resolved {
        &self.root
    }

    /// The root of its repository's main checkout: the folder that holds the shared git directory as `.git`, or that directory itself for a bare one.
    #[must_use]
    pub fn main_root(&self) -> &Resolved {
        &self.main
    }

    /// The checkout a write over the whole repository, such as a removal of a job's refs, claims: the main checkout, or, for a bare repository, which has none, this one.
    #[must_use]
    pub fn whole_write_root(&self) -> &Resolved {
        &self.whole
    }

    /// The root of every checkout of its repository whose folder is there, the main checkout's first.
    ///
    /// # Errors
    /// When the shared git directory does not open, or its worktrees do not list.
    pub fn all(&self) -> Result<Vec<Resolved>, CheckoutError> {
        // The shared directory, not the main root, since a bare one named `.git` is found from no folder.
        let repo = (discover(&self.root)?.main_repo())
            .map_err(|why| CheckoutError::worktrees(&self.main, why))?;
        let mut found = match repo.workdir() {
            Some(_) => vec![workdir(&repo, &self.main)?],
            None => Vec::new(),
        };
        let linked = (repo.worktrees()).map_err(|why| CheckoutError::worktrees(&self.main, why))?;
        for linked in linked {
            // A worktree whose directory is gone is no checkout.
            if let Ok(base) = linked.base()
                && let Ok(Some(base)) = Disk::resolved(&base)
            {
                found.push(base);
            }
        }
        Ok(found)
    }
}

/// The unsupported repository format description, checking `extensions.refStorage`
/// before `extensions.objectFormat`.
fn unsupported_form(
    refs: Option<gix::bstr::BString>,
    hash: Option<gix::bstr::BString>,
) -> Option<fair_base::CitedText<fair_base::Uncited>> {
    match (refs, hash) {
        (Some(refs), _) if !refs.eq_ignore_ascii_case(b"files") => {
            Some(fair_base::CitedText::from(&format!("a {refs} ref store")))
        }
        (_, Some(hash)) if !hash.eq_ignore_ascii_case(b"sha1") => {
            Some(fair_base::CitedText::from(&format!("{hash} object ids")))
        }
        _ => None,
    }
}

/// The repository that holds `dir`, refused when gix would misread it: a ref
/// store other than files, or objects hashed other than by SHA-1. A git
/// directory found above `dir` that does not open is git's failure, not the
/// absence of a repository.
fn discover(dir: &Path) -> Result<gix::Repository, CheckoutError> {
    let repo = match gix::discover(dir) {
        Ok(repo) => repo,
        Err(why) => return Err(unopened(dir, why)),
    };
    let config = repo.config_snapshot();
    if let Some(form) = unsupported_form(
        config.string("extensions.refStorage"),
        config.string("extensions.objectFormat"),
    ) {
        return Err(CheckoutError::unsupported(repo.git_dir(), form));
    }
    Ok(repo)
}

/// Why the repository that holds `dir` did not open, as gix said `why`: no git directory above `dir`, a form gix does not read, or a git directory that did not open.
fn unopened(dir: &Path, why: gix::Error) -> CheckoutError {
    let Ok((found, _)) = gix::discover::upwards(dir) else {
        return CheckoutError::no_repository(dir);
    };
    let (git_dir, _) = found.into_repository_and_work_tree_directories();
    // gix fails to open a repository whose objects it does not hash before its config is reachable, so the local config is read here.
    let config_dir = match gix::discover::path::from_plain_file(&git_dir.join("commondir")) {
        Some(Ok(common)) => git_dir.join(common),
        _ => git_dir.clone(),
    };
    if let Ok(config) = gix::config::File::from_path_no_includes(
        config_dir.join("config"),
        gix::config::Source::Local,
    ) && let Some(form) = unsupported_form(
        config.string("extensions.refStorage"),
        config.string("extensions.objectFormat"),
    ) {
        return CheckoutError::unsupported(&git_dir, form);
    }
    CheckoutError::unopened(&git_dir, why)
}

/// The main checkout's root of the repository whose shared git directory is `common`.
fn main_of(common: PathBuf) -> PathBuf {
    match common.parent() {
        Some(parent)
            if !parent.as_os_str().is_empty()
                && common.file_name().is_some_and(|name| name == ".git") =>
        {
            parent.to_path_buf()
        }
        _ => common,
    }
}

/// The checkout's root of `repo`, which a repository with no checkout lacks.
fn workdir(repo: &gix::Repository, dir: &Path) -> Result<Resolved, CheckoutError> {
    let none = || CheckoutError::no_repository(dir);
    let root = repo.workdir().ok_or_else(none)?;
    Disk::resolved(root)?.ok_or_else(none)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_of_strips_dot_git_only_with_non_empty_parent() {
        assert_eq!(main_of(PathBuf::from(".git")), PathBuf::from(".git"));
        assert_eq!(
            main_of(PathBuf::from("/tmp/repo/.git")),
            PathBuf::from("/tmp/repo")
        );
    }
}
