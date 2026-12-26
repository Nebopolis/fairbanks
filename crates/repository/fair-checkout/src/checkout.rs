use std::path::{Path, PathBuf};

use fair_base::Resolved;
use fair_os::Disk;

use crate::CheckoutError;

/// A working tree of a git repository, either the main one or a linked worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    root: Resolved,
    main: Resolved,
    whole: Resolved,
}

impl Checkout {
    /// Finds the checkout that holds `dir`.
    ///
    /// # Errors
    ///
    /// Fails if no repository with a work tree holds `dir`. This includes a bare repository.
    ///
    /// Also fails if the repository does not open or its main repository cannot be read. A repository that stores refs other than as files, or uses object ids other than SHA-1, is rejected. Only the repository's own config is consulted for this, not included files.
    ///
    /// A broken `.git` file between `dir` and the work tree found, such as that of a nested worktree whose registration is gone, is an error. The outer checkout does not answer for it.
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

    /// Like [`holding`](Checkout::holding), but returns `None` where no repository with a work tree holds `dir`.
    ///
    /// # Errors
    ///
    /// Fails as [`holding`](Checkout::holding) does in every other case, so a broken repository is not mistaken for none.
    ///
    /// # Examples
    ///
    /// ```
    /// use fair_checkout::Checkout;
    ///
    /// let dir = fair_os::Scratch::new()?;
    /// assert_eq!(Checkout::found(dir.path())?, None);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn found(dir: &Path) -> Result<Option<Checkout>, CheckoutError> {
        match Checkout::holding(dir) {
            Ok(found) => Ok(Some(found)),
            Err(why) if why.is_outside() => Ok(None),
            Err(why) => Err(why),
        }
    }

    /// Finds the checkout that holds `dir` and requires it to belong to the repository at `main`, as given by [`main_root`](Checkout::main_root).
    ///
    /// # Errors
    ///
    /// Fails as [`holding`](Checkout::holding) does, or if the checkout found belongs to another repository.
    pub fn holding_of(main: &Resolved, dir: &Path) -> Result<Checkout, CheckoutError> {
        let found = Checkout::holding(dir)?;
        if found.main == *main {
            Ok(found)
        } else {
            Err(CheckoutError::elsewhere(dir))
        }
    }

    /// The top directory of this working tree.
    #[must_use]
    pub fn root(&self) -> &Resolved {
        &self.root
    }

    /// The directory that identifies the repository across all its checkouts.
    ///
    /// This is the parent of the shared git directory if that is named `.git`, and the shared git directory itself otherwise. It is not necessarily a working tree.
    #[must_use]
    pub fn main_root(&self) -> &Resolved {
        &self.main
    }

    /// The root to use for a write that concerns the whole repository.
    ///
    /// This is [`main_root`](Checkout::main_root), except that it is [`root`](Checkout::root) if the main repository has no work tree, as when it is bare.
    #[must_use]
    pub fn whole_write_root(&self) -> &Resolved {
        &self.whole
    }

    /// The roots of the repository's working trees: the main one first, if there is one, then the linked worktrees.
    ///
    /// A linked worktree whose directory cannot be resolved, for example because it was deleted, is left out.
    ///
    /// # Errors
    ///
    /// Fails if the repository no longer opens from this checkout, its worktrees do not list, or the main work tree is missing.
    pub fn all(&self) -> Result<Vec<Resolved>, CheckoutError> {
        // Discover from `root`, since `main` need not be a directory that discovery can open.
        let repo = (discover(&self.root)?.main_repo())
            .map_err(|why| CheckoutError::worktrees(&self.main, why))?;
        let mut found = match repo.workdir() {
            Some(_) => vec![workdir(&repo, &self.main)?],
            None => Vec::new(),
        };
        let linked = (repo.worktrees()).map_err(|why| CheckoutError::worktrees(&self.main, why))?;
        for linked in linked {
            if let Ok(base) = linked.base()
                && let Ok(Some(base)) = Disk::resolved(&base)
            {
                found.push(base);
            }
        }
        Ok(found)
    }
}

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

fn discover(dir: &Path) -> Result<gix::Repository, CheckoutError> {
    let repo = match gix::discover(dir) {
        Ok(repo) => repo,
        Err(why) => return Err(unopened(dir, why)),
    };
    if let Some(entry) = passed_over(&repo, dir) {
        let said = std::io::Error::other("not a git repository");
        return Err(CheckoutError::unopened(&entry, said));
    }
    if let Some(form) = form_at(repo.common_dir()) {
        return Err(CheckoutError::unsupported(repo.git_dir(), form));
    }
    Ok(repo)
}

fn passed_over(repo: &gix::Repository, dir: &Path) -> Option<PathBuf> {
    let dir = Disk::real(dir);
    let git_dir = Disk::real(repo.git_dir());
    let set_apart = repo.git_dir() == repo.common_dir()
        && local_config(repo.common_dir())
            .is_some_and(|config| config.string("core.worktree").is_some());
    // A git directory, or a work tree set by `core.worktree`, need not stand below the `.git` entry that led to it.
    if set_apart || dir.starts_with(&git_dir) {
        return None;
    }
    let workdir = repo.workdir().map(Disk::real);
    dir.ancestors()
        .take_while(|at| workdir.as_deref() != Some(*at))
        .map(|at| at.join(".git"))
        .find(|entry| Disk::is_file(entry))
        // A `.git` file that names the repository found was followed, not skipped, as when it leads to a bare one.
        .filter(|entry| {
            !gix::discover::path::from_gitdir_file(entry)
                .is_ok_and(|named| Disk::real(&named) == git_dir)
        })
}

fn local_config(common_dir: &Path) -> Option<gix::config::File> {
    // Not gix's merged config, which also reads system, global, environment and included values.
    gix::config::File::from_path_no_includes(common_dir.join("config"), gix::config::Source::Local)
        .ok()
}

fn form_at(common_dir: &Path) -> Option<fair_base::CitedText<fair_base::Uncited>> {
    let config = local_config(common_dir)?;
    unsupported_form(
        config.string("extensions.refStorage"),
        config.string("extensions.objectFormat"),
    )
}

fn unopened(dir: &Path, why: gix::Error) -> CheckoutError {
    // Opening can fail on an unsupported object format before gix exposes the config, so find the common directory by hand.
    let Ok((found, _)) = gix::discover::upwards(dir) else {
        return CheckoutError::no_repository(dir);
    };
    let (git_dir, _) = found.into_repository_and_work_tree_directories();
    let common_dir = match gix::discover::path::from_plain_file(&git_dir.join("commondir")) {
        Some(Ok(common)) => git_dir.join(common),
        _ => git_dir.clone(),
    };
    if let Some(form) = form_at(&common_dir) {
        return CheckoutError::unsupported(&git_dir, form);
    }
    CheckoutError::unopened(&git_dir, why)
}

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
