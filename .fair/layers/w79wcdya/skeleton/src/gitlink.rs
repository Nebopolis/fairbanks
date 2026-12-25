//! A tree's directories as its submodules' links reach them: a path that
//! runs through a link reads on in the submodule's own repository, in the
//! tree of the commit the link pins, so a file under a submodule reads as
//! one of the tree's own.

use gix::bstr::{BStr, BString, ByteSlice as _};
use gix::objs::tree::EntryKind;

use crate::store::{failed, find_tree, our_id};
use crate::{Cause, FileMode, GitError, TreeFile};
use fair_base::{RepoDir, TreeId};
use fair_os::Disk;

/// The file in a tree's top that names each submodule by its path.
const MODULES: &str = ".gitmodules";

/// A submodule a directory lies in: its directory from the tree's top, and its repository.
pub(crate) struct Submodule {
    pub(crate) dir: RepoDir,
    repo: gix::Repository,
}

/// A directory of a tree as its path reaches it: the submodule it lies in, and its tree in the repository that holds its objects, the one read or that submodule's.
pub(crate) struct Reached {
    /// The submodule the path runs into, the innermost where submodules nest; none where it stays in the repository read.
    pub(crate) held: Option<Submodule>,
    /// The directory's tree; none where no directory is there.
    tree: Option<TreeId>,
}

impl Reached {
    /// The repository that holds its objects: `own`, or the submodule's it lies in.
    pub(crate) fn repo<'r>(&'r self, own: &'r gix::Repository) -> &'r gix::Repository {
        todo!()
    }

    /// Its tree, in the repository that holds it; `None` where no directory is there.
    pub(crate) fn tree<'r>(
        &'r self,
        own: &'r gix::Repository,
    ) -> Result<Option<gix::Tree<'r>>, GitError> {
        todo!()
    }

    /// The file `name` in it, or `None` where no file is there.
    pub(crate) fn file(
        &self,
        own: &gix::Repository,
        name: &str,
    ) -> Result<Option<TreeFile>, GitError> {
        todo!()
    }
}

/// The directory `dir` of `tree` in `repo`, each submodule's link on its way read on in that submodule's repository, in the tree of the commit the link pins. It names the submodule the path runs into even where no directory is there.
///
/// # Errors
/// When git fails, or a link on the way pins a commit no repository here holds, which [`Cause::Unheld`] names.
pub(crate) fn reach(
    repo: &gix::Repository,
    tree: &TreeId,
    dir: &RepoDir,
) -> Result<Reached, GitError> {
    todo!()
}

/// The repository of the submodule whose link at `link` in the top tree `top` of `repo` pins `commit`, with that commit's tree; `None` where no repository here holds the commit, as when the submodule is not initialized. Its repository is under the superproject's `modules`, or, for one git did not absorb, at its checkout.
fn linked(
    repo: &gix::Repository,
    top: &TreeId,
    link: &BStr,
    commit: gix::ObjectId,
) -> Result<Option<(gix::Repository, TreeId)>, GitError> {
    todo!()
}

/// The name the top tree `top` of `repo` gives the submodule at `link` in its `.gitmodules`, else `link` itself, the name git gives a submodule it adds.
fn module_name(repo: &gix::Repository, top: &TreeId, link: &BStr) -> Result<BString, GitError> {
    todo!()
}
