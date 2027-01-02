//! Worktrees made, reset and removed, and a check checkout written from a
//! tree: a directory that holds the tree's files as a checkout of this
//! repository, its own git directory beside it.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use fair_os::{Disk, WholeFile as _};
use gix::bstr::ByteSlice as _;

use crate::form::Written;
use crate::gitlink::linked;
use crate::objects::ref_commit;
use crate::run::{GitRun, run_beside};
use crate::store::{Repo, failed};
use crate::walk::Walk;
use crate::{Cause, Git, GitError, GitWriter, PathRule, RefName};
use fair_base::{BranchName, CommitId, RepoPath, TreeId};
use fair_checkout::Checkout;

/// Makes a directory unless it is there.
fn create_dir(dir: &Path) -> Result<(), GitError> {
    Ok(Disk::make_dir(dir)?)
}

/// Removes the lock beside an index of a check checkout's. Only one write
/// runs in a check checkout at a time, so a lock is left from a git that was
/// killed.
fn remove_lock(index: &Path) -> Result<(), GitError> {
    let mut lock = index.as_os_str().to_owned();
    lock.push(".lock");
    Ok(Disk::remove_file(&PathBuf::from(lock))?)
}

/// Writes `text` whole to the file at `path`.
fn write(path: &Path, text: &[u8]) -> Result<(), GitError> {
    Ok(path.write_whole(&Written(text))?)
}

/// The arguments that remove the worktree at `dir`, or its entry alone where its folder went.
fn remove_args(dir: &Path) -> [&OsStr; 4] {
    [
        "worktree".as_ref(),
        "remove".as_ref(),
        "--force".as_ref(),
        dir.as_os_str(),
    ]
}

/// A line of a git directory's file that names `path`.
fn line(head: &str, path: &Path) -> Result<Vec<u8>, GitError> {
    let mut text = head.as_bytes().to_vec();
    text.extend_from_slice(
        gix::path::into_bstr(path)
            .map_err(failed("name a path"))?
            .as_ref(),
    );
    text.push(b'\n');
    Ok(text)
}

/// The setting under which git writes each file of a tree, also where the repository's own checkout leaves some out.
const EVERY_FILE: [&str; 2] = ["-c", "core.sparseCheckout=false"];

impl GitWriter {
    /// Makes `dir` a worktree on `branch` at `commit` with each of its files and those of its submodules, adding or resetting it; ignored files stay but for those `local` names.
    ///
    /// # Errors
    /// When another claim is held on the worktree, or git or a removal fails.
    pub fn reset_worktree(
        &self,
        dir: &Path,
        branch: &BranchName,
        commit: &CommitId,
        local: &[PathRule],
    ) -> Result<(), GitError> {
        self.reaches(dir)?;
        self.write_worktree(dir, branch, commit, local)?;
        self.fill_submodules(dir, commit)
    }

    /// [`GitWriter::reset_worktree`], with the folder of each submodule as git leaves it.
    fn write_worktree(
        &self,
        dir: &Path,
        branch: &BranchName,
        commit: &CommitId,
        local: &[PathRule],
    ) -> Result<(), GitError> {
        let commit = commit.to_string();
        let [set, every_file] = EVERY_FILE;
        if Disk::exists(&dir.join(".git")) {
            let tree = self.checkout(dir)?;
            let repo = tree.local();
            repo.run(&["clean", "--quiet", "-fd"])?;
            let branch = branch.as_str();
            repo.run(&[
                set, every_file, "checkout", "--quiet", "-f", "-B", branch, &commit,
            ])?;
            repo.run(&[set, every_file, "reset", "--quiet", "--hard", &commit])?;
            repo.run(&["clean", "--quiet", "-fd"])?;
            // Clean leaves the ignored files, and the local exclude file hides local ones.
            for path in tree.walk(&repo, Walk::Untracked(local))? {
                Disk::remove_file(&dir.join(path.as_str()))?;
            }
            return Ok(());
        }
        if !Disk::exists(dir) {
            // The entry of a worktree whose folder went still holds the branch, and there may be none.
            let _ = self.local().run(&remove_args(dir));
        }
        let args: [&OsStr; 9] = [
            set.as_ref(),
            every_file.as_ref(),
            "worktree".as_ref(),
            "add".as_ref(),
            "--quiet".as_ref(),
            "-B".as_ref(),
            branch.as_str().as_ref(),
            dir.as_os_str(),
            commit.as_ref(),
        ];
        self.local().run(&args)?;
        Ok(())
    }

    /// Writes into the folder of each submodule of the worktree at `dir`, which git leaves empty there, the files of the commit that `commit` pins it at, and nothing else; the folder of one that no repository here holds stays empty. The folder gets no git directory, so git in the worktree shows no edit of it.
    fn fill_submodules(&self, dir: &Path, commit: &CommitId) -> Result<(), GitError> {
        let made = self.checkout(dir)?;
        let links: Vec<_> = {
            let index = (made.local().index_or_empty()).map_err(failed("read the index"))?;
            (index.entries().iter())
                .filter(|entry| entry.mode == gix::index::entry::Mode::COMMIT)
                .map(|entry| (entry.path(&index).to_owned(), entry.id))
                .collect()
        };
        let top = self.tree_of(commit)?;
        let repo = self.local();
        for (link, pinned) in links {
            let at = gix::path::from_bstr(link.as_bstr()).map_err(failed("name a submodule"))?;
            let folder = made.root().join(&at);
            Disk::ensure_no_symlink_components(made.root(), &folder)?;
            let index = sidecar_path(&made.git_dir().join("filled").join(&at), ".index");
            if let Some((held, tree)) = linked(&repo, &top, link.as_bstr(), pinned)? {
                self.fill(&folder, &Disk::real(held.git_dir()), &tree, &index)?;
            } else {
                Disk::remove_dir(&folder)?;
                Disk::remove_file(&index)?;
                create_dir(&folder)?;
            }
        }
        Ok(())
    }

    /// Brings the folder `dir` to the files of `tree`, of the repository whose git directory is `of`, by the index file `index`.
    fn fill(&self, dir: &Path, of: &Path, tree: &TreeId, index: &Path) -> Result<(), GitError> {
        create_dir(dir)?;
        if let Some(beside) = index.parent() {
            create_dir(beside)?;
        }
        remove_lock(index)?;
        let (mut git_dir, mut work_tree) =
            (OsString::from("--git-dir="), OsString::from("--work-tree="));
        git_dir.push(of);
        work_tree.push(dir);
        let (tree, [set, every_file]) = (tree.to_string(), EVERY_FILE);
        let read = ["read-tree", "--reset", "-u", tree.as_str()];
        for args in [&read[..], &["clean", "--quiet", "-ffdx"]] {
            let mut run: Vec<&OsStr> =
                vec![set.as_ref(), every_file.as_ref(), &git_dir, &work_tree];
            run.extend(args.iter().map(OsStr::new));
            run_beside(GitRun::new(dir, &run).on_index(index), &self.caller)?;
        }
        Ok(())
    }

    /// Removes a worktree and its branch.
    ///
    /// # Errors
    /// When another claim is held on the worktree or another worktree stands inside it, and both then stay, or git fails and the directory or the branch is still there.
    pub fn remove_worktree(&self, dir: &Path, branch: &BranchName) -> Result<(), GitError> {
        self.reaches(dir)?;
        let real = Disk::real(dir);
        let inside = (Checkout::holding(self.root())?.all()?.into_iter())
            .find(|root| **root != *real && root.starts_with(&real));
        if let Some(inside) = inside {
            return Err(GitError(Cause::WorktreeInside {
                inside: inside.to_path_buf(),
            }));
        }
        let path = dir.as_os_str();
        let repo = self.local();
        let _ = repo.run(&["worktree".as_ref(), "unlock".as_ref(), path]);
        let removed = repo.run(&remove_args(dir));
        // With the directory gone, this only frees the entry that holds the branch and name, which may be gone too.
        if Disk::exists(dir) {
            removed?;
        }
        if ref_commit(&repo, &RefName::branch(branch))?.is_some() {
            repo.run(&["branch", "-D", branch.as_str()])?;
        }
        Ok(())
    }
}

/// Appends `suffix` to `dir`'s file name without replacing any existing extension.
fn sidecar_path(dir: &Path, suffix: &str) -> std::path::PathBuf {
    let mut name = dir.as_os_str().to_os_string();
    name.push(suffix);
    std::path::PathBuf::from(name)
}

impl Git {
    /// Brings the directory `dir`, whose parent the caller made, to `tree` as a checkout of this repository on `head`, with its own index and git directory beside it, and writes nothing of the repository: files the tree changes or removes are written or removed, files it does not hold are cleaned but for ignored ones, and git run in `dir` shows the tree's changes over `head`. It reads the objects this handle made too.
    ///
    /// # Errors
    /// When git or a file write fails.
    pub fn write_checkout(
        &self,
        dir: &Path,
        tree: &TreeId,
        head: &CommitId,
    ) -> Result<(), GitError> {
        create_dir(dir)?;
        let index = sidecar_path(dir, ".index");
        remove_lock(&index)?;
        let mut work_tree = OsString::from("--work-tree=");
        work_tree.push(dir);
        let tree = tree.to_string();
        // A reset overwrites a file a check wrote where the tree now has one of its own.
        let [set, every_file] = EVERY_FILE;
        let read: [&OsStr; 7] = [
            set.as_ref(),
            every_file.as_ref(),
            &work_tree,
            "read-tree".as_ref(),
            "--reset".as_ref(),
            "-u".as_ref(),
            tree.as_ref(),
        ];
        let repo = self.local();
        repo.run_as(GitRun::new(&self.root, &read).on_index(&index))?;
        // A file a killed write or a check left must not become part of the next tree. Ignored files, such as a build's, stay.
        let clean: [&OsStr; 3] = [&work_tree, "clean".as_ref(), "-fd".as_ref()];
        repo.run_as(GitRun::new(&self.root, &clean).on_index(&index))?;
        self.link_checkout(&repo, dir, head)
    }

    /// Makes the directory `dir` a checkout of this repository on `head`,
    /// whose index holds `head`'s tree, so the files a tree changes show as
    /// unstaged edits. Its git directory sits beside it, and git lists no
    /// worktree for it.
    fn link_checkout(&self, repo: &Repo<'_>, dir: &Path, head: &CommitId) -> Result<(), GitError> {
        let git_dir = sidecar_path(dir, ".git");
        create_dir(&git_dir)?;
        write(&git_dir.join("commondir"), &line("", &self.common_dir())?)?;
        write(&git_dir.join("HEAD"), format!("{head}\n").as_bytes())?;
        write(&dir.join(".git"), &line("gitdir: ", &git_dir)?)?;
        remove_lock(&git_dir.join("index"))?;
        // Without -u the files stay, and entries that match keep their stat data.
        let head = head.to_string();
        repo.run_as(GitRun::new(dir, &["read-tree", "--reset", head.as_str()]))?;
        Ok(())
    }

    /// The ignored untracked files of this checkout that the patterns in the file `patterns` name.
    ///
    /// # Errors
    /// When the checkout or the file does not read.
    pub fn ignored(&self, patterns: &RepoPath) -> Result<Vec<RepoPath>, GitError> {
        self.walk(&self.local(), Walk::IgnoredBy(patterns))
    }
}
