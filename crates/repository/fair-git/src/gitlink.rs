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
        self.held.as_ref().map_or(own, |held| &held.repo)
    }

    /// Its tree, in the repository that holds it; `None` where no directory is there.
    pub(crate) fn tree<'r>(
        &'r self,
        own: &'r gix::Repository,
    ) -> Result<Option<gix::Tree<'r>>, GitError> {
        (self.tree.as_ref())
            .map(|tree| find_tree(self.repo(own), tree))
            .transpose()
    }

    /// The file `name` in it, or `None` where no file is there.
    pub(crate) fn file(
        &self,
        own: &gix::Repository,
        name: &str,
    ) -> Result<Option<TreeFile>, GitError> {
        let Some(tree) = self.tree(own)? else {
            return Ok(None);
        };
        Ok(tree.find_entry(name).and_then(|entry| {
            Some(TreeFile {
                mode: FileMode::of_entry(entry.mode())?,
                blob: our_id(entry.oid()),
            })
        }))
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
    let mut at = Reached {
        held: None,
        tree: Some(tree.clone()),
    };
    // The top tree of the repository `at` reads in, and the steps from it.
    let mut top = tree.clone();
    let mut below: Vec<&str> = Vec::new();
    let mut walked: Vec<&str> = Vec::new();
    for step in dir.path_text().split('/').filter(|step| !step.is_empty()) {
        walked.push(step);
        below.push(step);
        let found = (at.tree(repo)?).and_then(|found| {
            let entry = found.find_entry(step)?;
            Some((entry.mode().kind(), entry.object_id()))
        });
        let Some((kind, id)) = found else {
            at.tree = None;
            return Ok(at);
        };
        match kind {
            EntryKind::Tree => at.tree = Some(our_id(&id)),
            EntryKind::Commit => {
                let submodule = RepoDir::named(&walked.join("/")).unwrap_or(RepoDir::TOP);
                let link = below.join("/");
                let Some((held, pinned)) = linked(at.repo(repo), &top, link.as_str().into(), id)?
                else {
                    return Err(GitError(Cause::Unheld {
                        submodule,
                        commit: our_id(&id),
                    }));
                };
                at = Reached {
                    held: Some(Submodule {
                        dir: submodule,
                        repo: held,
                    }),
                    tree: Some(pinned.clone()),
                };
                top = pinned;
                below.clear();
            }
            EntryKind::Blob | EntryKind::BlobExecutable | EntryKind::Link => {
                at.tree = None;
                return Ok(at);
            }
        }
    }
    Ok(at)
}

/// The repository of the submodule whose link at `link` in the top tree `top` of `repo` pins `commit`, with that commit's tree; `None` where no repository here holds the commit, as when the submodule is not initialized. Its repository is under the superproject's `modules`, or, for one git did not absorb, at its checkout.
pub(crate) fn linked(
    repo: &gix::Repository,
    top: &TreeId,
    link: &BStr,
    commit: gix::ObjectId,
) -> Result<Option<(gix::Repository, TreeId)>, GitError> {
    let name = module_name(repo, top, link)?;
    let name = gix::path::from_bstr(name.as_bstr()).map_err(failed("name a submodule"))?;
    let mut dirs = vec![
        repo.git_dir().join("modules").join(&name),
        repo.common_dir().join("modules").join(&name),
    ];
    if let Some(workdir) = repo.workdir() {
        let at = gix::path::from_bstr(link).map_err(failed("name a submodule"))?;
        dirs.push(workdir.join(at).join(".git"));
    }
    for dir in dirs {
        if Disk::facts(&dir)?.is_none() {
            continue;
        }
        let held = gix::open(dir).map_err(failed("open a submodule"))?;
        let tree = {
            let found =
                (held.try_find_object(commit)).map_err(failed("read a submodule's commit"))?;
            let Some(object) = found else { continue };
            let commit = object
                .try_into_commit()
                .map_err(failed("read a submodule's commit"))?;
            let tree = commit
                .tree_id()
                .map_err(failed("read a submodule's commit"))?;
            our_id(&tree)
        };
        return Ok(Some((held, tree)));
    }
    Ok(None)
}

/// The name the top tree `top` of `repo` gives the submodule at `link` in its `.gitmodules`, else `link` itself, the name git gives a submodule it adds.
fn module_name(repo: &gix::Repository, top: &TreeId, link: &BStr) -> Result<BString, GitError> {
    let found = find_tree(repo, top)?;
    let Some(entry) = found.find_entry(MODULES) else {
        return Ok(link.to_owned());
    };
    if entry.mode().kind() != EntryKind::Blob {
        return Ok(link.to_owned());
    }
    let object = entry.object().map_err(failed("read .gitmodules"))?;
    let modules =
        gix::submodule::File::from_bytes(&object.data, None, &gix::config::File::default())
            .map_err(failed("read .gitmodules"))?;
    Ok(modules
        .name_by_path(link)
        .map_or_else(|| link.to_owned(), ToOwned::to_owned))
}
