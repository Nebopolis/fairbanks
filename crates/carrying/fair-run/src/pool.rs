use std::path::{Path, PathBuf};

use fair_base::{Digest, Files as _, RepoEntry, RepoPath, TreeId};
use fair_form::Json;
use fair_os::{Disk, FileStream, WholeFile as _, WorkingTree};

use crate::RunError;
use crate::error::io;
use fair_project::{ProjectCommit, ProjectError, Repository, Snapshot, Worktree};

/// The file of a checkout that names the ignored files a stage copies into a slot.
const WORKTREE_INCLUDE: &str = ".worktreeinclude";
/// The pool's folder in its checkout's own git directory.
const POOL: &str = "fair-check-pool";
/// The extension of the list, beside a slot, of the files its last stage copied in.
const COPIED: &str = "copied";
/// The shared build target's folder in the common git directory.
const TARGET: &str = "fair-target";

/// The checkouts a job's checks run in, and the shared build target.
#[derive(Clone, Debug)]
pub(crate) struct Pool {
    dir: PathBuf,
    target: PathBuf,
}

impl Pool {
    /// The pool of the checkout `repository` runs from, in that checkout's own git directory, with the shared build target in the common git directory.
    pub(crate) fn of(repository: &Repository) -> Pool {
        Pool {
            dir: repository.checkout().git_dir().join(POOL),
            target: repository.common_dir().join(TARGET),
        }
    }

    /// The directory of slot `slot`.
    pub(crate) fn slot(&self, slot: usize) -> PathBuf {
        self.dir.join(slot.to_string())
    }

    /// Removes every slot checkout; the shared build target stays for the repository's next job.
    pub(crate) fn remove(&self) -> Result<(), RunError> {
        Ok(Disk::remove_dir(&self.dir)?)
    }

    /// The shared build target.
    pub(crate) fn target(&self) -> &Path {
        &self.target
    }

    /// Brings the slot checkout `slot` to `tree` on `commit`, read through `worktree`: files the tree changes or removes are written or removed and the rest stay, so a check's build output is reused; a file a killed stage or a check left goes, ignored files such as `target` stay; the ignored files the checkout's `.worktreeinclude` names are copied in from it, and the files of the tree's `ephemeral` entries from the job's checkout `job`, as they stand; one an earlier stage copied in that this one does not goes; and git run in the slot sees the repository as that checkout does.
    ///
    /// # Errors
    /// When git or a write fails.
    pub(crate) fn stage(
        &self,
        slot: &Path,
        worktree: &Worktree,
        (job, ephemeral): (&Worktree, &[RepoEntry]),
        snapshot: &Snapshot<'_>,
        commit: &ProjectCommit<impl fair_project::Whole>,
    ) -> Result<Staged, RunError> {
        Disk::make_dir(&self.dir)?;
        let tree = snapshot.tree();
        let list = slot.with_extension(COPIED);
        let copied = Disk::read::<Json<Vec<RepoPath>>>(&list).map_err(io(&list))?;
        // A slot whose copied files nobody listed may hold any, so it starts anew.
        let copied = if let Ok(Some(Json(copied))) = copied.present() {
            copied
        } else {
            Disk::remove_dir(slot)?;
            Vec::new()
        };
        worktree.write_checkout(slot, tree, commit.id())?;
        let included = Included::of(worktree, job, ephemeral)?;
        included.remove_stale(slot, copied, ephemeral, snapshot)?;
        // The list goes before the copies, so a stage killed among them leaves none unlisted.
        let names: Vec<&RepoPath> = included.files.iter().map(|(path, _)| path).collect();
        list.as_path().write_whole(&Json(names))?;
        for (path, from) in &included.files {
            let mut moved = FileStream::open(from).map_err(io(from))?;
            let to = slot.join(path.as_str());
            Disk::ensure_no_symlink_components(slot, &to)?;
            if let Some(dir) = to.parent() {
                Disk::make_dir(dir)?;
            }
            to.as_path().copy_whole(&mut moved)?;
            // An adapter in an ephemeral entry is a program, so it keeps the mode it has (without copying a symlink's 0o777 lstat mode).
            if let Some(facts) = Disk::facts(from)? {
                if facts.target().is_none() {
                    Disk::set_mode(&to, facts.mode())?;
                } else {
                    let _ = Disk::mark_shebang_executable(&to)?;
                }
            }
        }
        Ok(Staged { tree: tree.clone() })
    }
}

/// A slot checkout as a stage left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Staged {
    /// The tree it holds.
    pub(crate) tree: TreeId,
}

/// The files a stage copies in, each with where it is copied from: the ignored files `.worktreeinclude` names, from the checkout it runs on, and the files of the tree's ephemeral entries, from the job's checkout alone. A digest of their paths and bytes keys a kept result beside the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Included {
    /// Each path in the slot and the file it is copied from.
    pub(crate) files: Vec<(RepoPath, PathBuf)>,
    /// The digest of each path and its bytes.
    pub(crate) digest: Digest,
}

/// The digest of the included file at `path`, as it stands.
fn included_file(path: &Path) -> Result<Digest, RunError> {
    let read = Disk::read::<Digest>(path).map_err(io(path))?;
    Ok(read
        .present()
        .ok()
        .flatten()
        .unwrap_or_else(|| Digest::of(&[])))
}

impl Included {
    /// Removes from `slot` each file of `copied`, which an earlier stage copied in, and each under the `ephemeral` entries, that this stage does not copy and the tree does not hold: git keeps ignored files on slot reuse.
    fn remove_stale(
        &self,
        slot: &Path,
        copied: Vec<RepoPath>,
        ephemeral: &[RepoEntry],
        snapshot: &Snapshot<'_>,
    ) -> Result<(), RunError> {
        let tree = WorkingTree::at(slot.to_path_buf());
        let mut held = copied;
        for entry in ephemeral {
            held.extend(entry.files_in(&tree).map_err(ProjectError::from)?);
        }
        for path in held {
            if self
                .files
                .binary_search_by(|(name, _)| name.cmp(&path))
                .is_ok()
                || snapshot.is_file(&path).map_err(ProjectError::from)?
                || path.as_str() == ".git"
            {
                continue;
            }
            let parent = slot.join(path.dir().path_text());
            if let Some(real) = Disk::resolved(&parent)?
                && *real == Disk::real(slot).join(path.dir().path_text())
            {
                Disk::remove_file(&parent.join(path.file_name()))?;
            }
        }
        Ok(())
    }

    /// The ignored files `worktree`'s `.worktreeinclude` names, and the files of each of `ephemeral` in the job's checkout `job`: a folder gives its files and a file itself.
    pub(crate) fn of(
        worktree: &Worktree,
        job: &Worktree,
        ephemeral: &[RepoEntry],
    ) -> Result<Included, RunError> {
        let patterns = fair_base::fixed!(RepoPath, WORKTREE_INCLUDE);
        let named = worktree.dir().join(WORKTREE_INCLUDE);
        let mut files: Vec<(RepoPath, PathBuf)> = if Disk::is_file(&named) {
            (worktree.ignored(&patterns)?.into_iter())
                .map(|path| {
                    let from = worktree.dir().join(path.as_str());
                    (path, from)
                })
                .collect()
        } else {
            Vec::new()
        };
        let tree = WorkingTree::at(job.dir().to_path_buf());
        for entry in ephemeral {
            let found = (entry.files_in(&tree)).map_err(ProjectError::from)?;
            for path in found {
                if !files.iter().any(|(kept, _)| *kept == path) {
                    let from = job.dir().join(path.as_str());
                    files.push((path, from));
                }
            }
        }
        files.sort();
        let mut all = Vec::new();
        for (path, from) in &files {
            all.extend_from_slice(path.as_str().as_bytes());
            all.push(0);
            all.extend(included_file(from)?.bits().to_be_bytes());
            all.push(0);
        }
        Ok(Included {
            files,
            digest: Digest::of(&all),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::process::Command;
    use std::time::Duration;

    use fair_form::Whole;
    use fair_layer::engine::InUse;
    use fair_os::{Processes, Run, Runner as _, Scratch};
    use fair_project::{GitCaller, Identity, Opening};

    /// A repository in `dir` with one commit, whose git leaves out what `ignored` names.
    fn repo_at(dir: &Path, ignored: &str) -> (Repository, fair_project::ViewCommit) {
        let design = dir.join("design/project.fair");
        Disk::make_dir(design.parent().unwrap()).unwrap();
        design
            .write_whole(&Whole("# fair 1.0\n".to_owned()))
            .unwrap();
        dir.join(".gitignore")
            .write_whole(&Whole(ignored.to_owned()))
            .unwrap();
        let git = |args: &[&str]| {
            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(dir).args(args);
            for (k, v) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
                cmd.env(format!("GIT_AUTHOR_{k}"), v);
                cmd.env(format!("GIT_COMMITTER_{k}"), v);
            }
            let end = Processes
                .wait(Run::new(cmd, Duration::from_secs(30)))
                .unwrap();
            assert!(end.succeeded(), "git {args:?}: {}", end.printed().err());
        };
        git(&["init", "--quiet", "-b", "main"]);
        git(&["add", "--all"]);
        git(&["commit", "--quiet", "-m", "Start"]);
        let in_use = InUse::new(Vec::new(), Vec::new(), &[], &[]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_RUN_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        let repo = Repository::open(dir, &opening).unwrap();
        let head = repo.head().unwrap();
        (repo, head)
    }

    #[test]
    fn a_slot_holds_no_ignored_file_the_checkout_no_longer_names() {
        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        let (repo, head) = repo_at(dir, "/.env\n/keys/\n/target/\n/.worktreeinclude\n");
        let write = |path: &Path, text: &str| {
            Disk::make_dir(path.parent().unwrap()).unwrap();
            path.write_whole(&Whole(text.to_owned())).unwrap();
        };
        let named = dir.join(".worktreeinclude");
        write(&named, ".env\nkeys/\n");
        write(&dir.join(".env"), "a");
        write(&dir.join("keys/one"), "b");

        let checkout = repo.checkout();
        let slots = Scratch::new().unwrap();
        let slot = slots.path().join("0");
        let snapshot = repo.at(&head).unwrap();
        let holds = |paths: [&str; 3]| {
            Pool::of(&repo)
                .stage(&slot, &checkout, (&checkout, &[]), &snapshot, &head)
                .unwrap();
            paths.map(|path| Disk::is_file(&slot.join(path)))
        };
        let paths = [".env", "keys/one", "target/built"];
        assert_eq!(holds(paths), [true, true, false]);
        // What a check built stays, so the next one reuses it.
        write(&slot.join("target/built"), "c");
        Disk::remove_file(&dir.join(".env")).unwrap();
        assert_eq!(holds(paths), [false, true, true]);
        // A file is no longer named once its pattern goes either.
        Disk::remove_file(&named).unwrap();
        assert_eq!(holds(paths), [false, false, true]);
    }

    #[test]
    fn an_ephemeral_folders_file_reaches_a_staged_slot_and_changing_it_changes_the_key() {
        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        let (repo, head) = repo_at(dir, "/.fair/model/\n");
        let adapter = dir.join(".fair/model/adapter.sh");
        Disk::make_dir(adapter.parent().unwrap()).unwrap();
        adapter.write_whole(&Whole("one".to_owned())).unwrap();

        let checkout = repo.checkout();
        let folders = vec![RepoEntry::Dir(".fair/model/".parse().unwrap())];
        let before = Included::of(&checkout, &checkout, &folders).unwrap();
        assert_eq!(before.files.len(), 1);
        let none = Included::of(&checkout, &checkout, &[]).unwrap();
        assert_eq!(none.files, Vec::<(RepoPath, PathBuf)>::new());

        let slots = Scratch::new().unwrap();
        let slot = slots.path().join("0");
        let snapshot = repo.at(&head).unwrap();
        let restage = || {
            Pool::of(&repo)
                .stage(&slot, &checkout, (&checkout, &folders), &snapshot, &head)
                .unwrap()
        };
        restage();
        let staged = Disk::read::<Whole>(&slot.join(".fair/model/adapter.sh")).unwrap();
        assert_eq!(
            staged.present().ok().flatten(),
            Some(Whole("one".to_owned()))
        );

        adapter.write_whole(&Whole("two".to_owned())).unwrap();
        let after = Included::of(&checkout, &checkout, &folders).unwrap();
        assert_ne!(before.digest, after.digest);

        let probe = dir.join(".fair/model/probes/tool.toml");
        Disk::make_dir(probe.parent().unwrap()).unwrap();
        probe
            .write_whole(&Whole("name = 'tool'\n".to_owned()))
            .unwrap();
        restage();
        let staged = slot.join(".fair/model/probes/tool.toml");
        assert!(Disk::is_file(&staged));
        Disk::remove_file(&probe).unwrap();
        restage();
        assert!(!Disk::is_file(&staged));
        assert!(Disk::is_file(&slot.join(".fair/model/adapter.sh")));
    }
}
