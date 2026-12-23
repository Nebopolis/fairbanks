//! A branch moved onto a commit in the checkout that has it: the checks
//! that refuse a land over a person's edits, git's two-way checkout of the
//! tracked files, the files git does not track moved beside it and the
//! exclude lines that hide them, then one ref transaction with the refs the
//! caller moves. A land that does not end with its refs moved brings the
//! checkout back by the same rule it moved it, and a person's edits stay
//! through every step.

use std::collections::BTreeSet;

use crate::checkout::{CheckoutIo, ExcludeFile};
use crate::objects::{file_at, head, move_refs};
use crate::store::{Repo, facts};
use crate::trees::diff;
use crate::walk::Walk;
use crate::{
    Cause, Diff, FileMove, GitError, GitWriter, Land, Landing, PathRule, RefMove, RefMoveEnd,
    RefName, Refusal, Refuser, TreeFile, Unmoved,
};
use fair_base::{CommitId, NamedPath, RepoPath, TreeId};

/// What a land wrote to the checkout before its refs moved, which its
/// restore takes back: whether it moved the tracked files, each file a
/// person had brought to what it writes, each file git does not track it
/// wrote, and each line it added to the local exclude file.
#[derive(Default)]
struct LandWrites {
    tracked: bool,
    brought: Vec<Brought>,
    files: Vec<FileMove>,
    lines: Vec<String>,
}

/// A file of a two-way checkout whose checkout content is what the checkout writes already, over the index entry the tree it moves from holds, or over none where that tree has no file: no edit, so it is staged as what is written first.
struct Brought {
    path: RepoPath,
    /// The index entry it had, none for a file the index did not hold.
    had: Option<TreeFile>,
    /// What the checkout writes, which it holds.
    now: TreeFile,
}

impl GitWriter {
    /// Makes `land` when HEAD is on its branch at its `onto`. It is refused when a file the index does not hold sits where the change writes, but for one that holds what the change writes already, or a person edited a file of `land.files`, as [`FileMove`] says. Else git's two-way checkout moves the tracked files and refuses over a person's edit; a file whose checkout content is the change's already, over an index entry that holds `onto`'s or none where `onto` has no file, is no edit. The files git does not track move, the local exclude file gains the lines of `land.exclude` it lacks, and the branch moves only while it holds `onto`, in one ref transaction with `land.with`. A file of `land.files` a person edits while the land runs stays as they left it. When any of that fails, or the transaction does not move, the checkout goes back by [`GitWriter::undo_land`]'s rule, so it holds `onto`'s files with the person's own edits, a file they had brought to the change's content among them, untracked again where the index did not hold it, and the exclude file loses the lines the land added; when git refuses that, the land is unrestored, and the lines stay with the files they hide.
    ///
    /// # Errors
    /// When git or a file fails other than by refusing, a run past the caller's bound among it, once the checkout is back. An error from bringing the checkout back leaves the land begun, for [`GitWriter::undo_land`] to settle.
    pub fn land(&self, land: &Land<'_>) -> Result<Landing, GitError> {
        let repo = self.local();
        let at = head(&repo)?;
        if at.branch.as_ref() != Some(land.branch) || at.commit.as_ref() != Some(land.onto) {
            return Ok(Landing::Stale);
        }
        let from = facts(&repo, land.onto)?.tree;
        let to = facts(&repo, land.change)?.tree;
        let tracked = diff(&repo, &from, &to)?;
        let mut checkout = CheckoutIo::of(&self.root, &repo)?;
        let mut in_the_way = Vec::new();
        for path in self.in_the_way(&repo, &checkout, &tracked)? {
            let now = tracked.get(&path).cloned().flatten().map(|file| file.blob);
            if now.is_none() || checkout.blob(&path)? != now {
                in_the_way.push(path);
            }
        }
        if !in_the_way.is_empty() {
            return Ok(Landing::Refused(Refusal {
                paths: in_the_way,
                by: Refuser::InTheWay,
            }));
        }
        let mut edited = Vec::new();
        for file in land.files {
            if file.held(checkout.blob(&file.path)?.as_ref()).edited() {
                edited.push(file.path.clone());
            }
        }
        if !edited.is_empty() {
            return Ok(Landing::Refused(Refusal {
                paths: edited,
                by: Refuser::Edited,
            }));
        }
        drop(checkout);
        let mut written = LandWrites::default();
        match self.moving(&repo, land, [&from, &to], &tracked, &mut written) {
            Ok(None) => Ok(Landing::Landed(())),
            Ok(Some(refusal)) => Ok(Landing::Refused(refusal)),
            Err(why) => self.restore(&repo, &to, land, &written, why),
        }
    }

    /// The steps of a land that change the checkout, from the tree `from`
    /// to the tree `to`, which differ by `tracked`, each change kept in
    /// `written`: git's two-way checkout, which refuses over a person's
    /// edits before it writes, the files git does not track, the exclude
    /// lines, and the refs. A step that fails is why the land did not
    /// move, and [`GitWriter::land`] restores from it.
    fn moving(
        &self,
        repo: &Repo<'_>,
        land: &Land<'_>,
        [from, to]: [&TreeId; 2],
        tracked: &Diff,
        written: &mut LandWrites,
    ) -> Result<Option<Refusal>, Unmoved> {
        if !tracked.is_empty() {
            match (self.two_way(repo, from, to, tracked)).map_err(Unmoved::Failed)? {
                Ok(brought) => written.brought = brought,
                Err(refusal) => return Ok(Some(refusal)),
            }
            written.tracked = true;
        }
        // Each file written, so the files a person edits meanwhile stay out of the restore.
        let mut checkout = CheckoutIo::of(&self.root, repo).map_err(Unmoved::Failed)?;
        for file in land.files {
            if self
                .moved(&mut checkout, file)
                .map_err(Unmoved::Failed)?
                .was()
            {
                written.files.push(file.clone());
            }
        }
        drop(checkout);
        written.lines = (ExcludeFile::of(self).add(land.exclude)).map_err(Unmoved::Failed)?;
        let mut refs = vec![RefMove::Move {
            name: RefName::branch(land.branch),
            to: land.change.clone(),
            was: Some(land.onto.clone()),
        }];
        refs.extend_from_slice(land.with);
        match move_refs(self, repo, &refs, land.why) {
            Ok(RefMoveEnd::Moved) => Ok(None),
            Ok(RefMoveEnd::Stale(_)) => Err(Unmoved::Stale),
            Err(other) => Err(Unmoved::Failed(other)),
        }
    }

    /// Brings the checkout back from a land that did not move, its tracked
    /// files from the tree `to`, and the files git does not track and the
    /// exclude lines it `written`, and gives how the land ended for `why`.
    fn restore(
        &self,
        repo: &Repo<'_>,
        to: &TreeId,
        land: &Land<'_>,
        written: &LandWrites,
        why: Unmoved,
    ) -> Result<Landing, GitError> {
        // A tracked file the person had brought to the land's content is theirs again, as an edit over `onto`, so the undo leaves it.
        let (tracked, untracked): (Vec<&Brought>, Vec<&Brought>) =
            (written.brought.iter()).partition(|brought| brought.had.is_some());
        stage(
            repo,
            tracked
                .iter()
                .map(|brought| (&brought.path, brought.had.as_ref())),
        )?;
        if written.tracked || !written.files.is_empty() {
            let undo_from = if written.tracked {
                to.clone()
            } else {
                facts(repo, land.onto)?.tree
            };
            if let Some(refusal) = self.undo(repo, &undo_from, land.onto, &written.files)? {
                return Ok(Landing::Unrestored(refusal));
            }
        }
        // The undo takes away a file the index did not hold, which goes back as the person had it.
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        for brought in untracked {
            let file = FileMove {
                path: brought.path.clone(),
                was: None,
                earlier: Vec::new(),
                now: Some(brought.now.clone()),
            };
            self.moved(&mut checkout, &file)?;
        }
        drop(checkout);
        if !written.lines.is_empty() {
            ExcludeFile::of(self).remove(&written.lines)?;
        }
        match why {
            Unmoved::Stale => Ok(Landing::Stale),
            Unmoved::Failed(failed) => Err(failed),
        }
    }

    /// Brings the checkout from a land of the tree `change` with `files` back to `onto`, by the rule the land moved them: git's two-way checkout of the tracked files and index, keeping a person's own edits, then each file of `files` that holds what the land wrote goes back to what it was; HEAD is not moved. When git refuses over a person's edits, nothing moves and the refusal names them. A restart cannot tell which files the land wrote, so a file of `files`, or a file of the two-way checkout, a person had already brought to the land's content goes back too, one the index did not hold removed, and the exclude lines the land added stay.
    ///
    /// # Errors
    /// When git fails other than by refusing, a run past the caller's bound among it.
    pub fn undo_land(
        &self,
        change: &TreeId,
        onto: &CommitId,
        files: &[FileMove],
    ) -> Result<Option<Refusal>, GitError> {
        self.undo(&self.local(), change, onto, files)
    }

    /// [`GitWriter::undo_land`] in `repo`.
    fn undo(
        &self,
        repo: &Repo<'_>,
        change: &TreeId,
        onto: &CommitId,
        files: &[FileMove],
    ) -> Result<Option<Refusal>, GitError> {
        let back = facts(repo, onto)?.tree;
        let tracked = diff(repo, change, &back)?;
        if !tracked.is_empty()
            && let Err(refusal) = self.two_way(repo, change, &back, &tracked)?
        {
            return Ok(Some(refusal));
        }
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        for file in files {
            self.moved(&mut checkout, &file.undone())?;
        }
        Ok(None)
    }

    /// Git's two-way checkout from the tree `from` to the tree `to`, whose
    /// files differ by `changes`. Each file a person brought to `to`'s
    /// content is no edit, as [`Brought`] says: it is staged as `to`'s
    /// first, and given back. A refusal names the paths among them a person
    /// changed, every entry staged put back. A failure that names no such
    /// path is git's failure.
    fn two_way(
        &self,
        repo: &Repo<'_>,
        from: &TreeId,
        to: &TreeId,
        changes: &Diff,
    ) -> Result<Result<Vec<Brought>, Refusal>, GitError> {
        let brought = self.brought(repo, from, changes)?;
        stage(
            repo,
            (brought.iter()).map(|each| (&each.path, Some(&each.now))),
        )?;
        // A path with no stat data reads as an edit to the checkout.
        let _ = repo.run(&["update-index", "-q", "--refresh"]);
        let (from_hex, to_hex) = (from.to_string(), to.to_string());
        let Err(failed) = repo.run(&["read-tree", "-m", "-u", &from_hex, &to_hex]) else {
            return Ok(Ok(brought));
        };
        stage(
            repo,
            (brought.iter()).map(|each| (&each.path, each.had.as_ref())),
        )?;
        // Only git's own exit can be a refusal; a run killed at its bound is late.
        let GitError(Cause::Ran { end, .. }) = &failed else {
            return Err(failed);
        };
        if !end.by().exited() {
            return Err(failed);
        }
        let mut paths = self.changed_by_person(repo, from, changes)?;
        paths.retain(|path| !brought.iter().any(|each| each.path == *path));
        if paths.is_empty() {
            return Err(failed);
        }
        Ok(Err(Refusal {
            paths,
            by: Refuser::Checkout(end.printed().clone()),
        }))
    }

    /// Each file of `changes` a person brought to its new content over what the tree `was` holds, as [`Brought`] says.
    fn brought(
        &self,
        repo: &gix::Repository,
        was: &TreeId,
        changes: &Diff,
    ) -> Result<Vec<Brought>, GitError> {
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        let mut brought = Vec::new();
        for (path, now) in changes {
            let Some(now) = now else {
                continue;
            };
            let had = file_at(repo, was, path)?;
            if checkout.staged(path) == had.as_ref().map(|had| had.blob.clone())
                && checkout.blob(path)?.as_ref() == Some(&now.blob)
            {
                brought.push(Brought {
                    path: path.clone(),
                    had,
                    now: now.clone(),
                });
            }
        }
        Ok(brought)
    }

    /// The paths of `changes` whose index entry or checkout file differs from the tree `was`.
    fn changed_by_person(
        &self,
        repo: &gix::Repository,
        was: &TreeId,
        changes: &Diff,
    ) -> Result<Vec<RepoPath>, GitError> {
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        let mut paths = Vec::new();
        for path in changes.keys() {
            let held = file_at(repo, was, path)?.map(|file| file.blob);
            let staged = checkout.staged(path);
            if staged != held || checkout.blob(path)? != staged {
                paths.push(path.clone());
            }
        }
        Ok(paths)
    }

    /// The files the index does not hold that writing `changes` would
    /// replace: at a written path, under a folder there, or where a written
    /// path needs a folder. Git's two-way checkout overwrites such a file
    /// when an ignore rule names it, so it is refused here first.
    fn in_the_way(
        &self,
        repo: &gix::Repository,
        checkout: &CheckoutIo<'_>,
        changes: &Diff,
    ) -> Result<Vec<RepoPath>, GitError> {
        let tracked = checkout.tracked();
        let written: Vec<&RepoPath> = (changes.iter())
            .filter(|(path, file)| file.is_some() && !tracked.contains(path.as_str().as_bytes()))
            .map(|(path, _)| path)
            .collect();
        let mut named: BTreeSet<NamedPath> = BTreeSet::new();
        for path in &written {
            named.insert(NamedPath::from((*path).clone()));
            named.extend(path.above());
        }
        let rules: Vec<PathRule> = named.into_iter().map(PathRule::named).collect();
        let outside = self.walk(repo, Walk::OutsideIndex(&rules))?;
        // A file in the way lies at a written path or under it, or at a folder a written path needs.
        Ok(outside
            .into_iter()
            .filter(|file| {
                (written.iter()).any(|path| {
                    NamedPath::from((*path).clone()).covers(file)
                        || NamedPath::from(file.clone()).covers(path)
                })
            })
            .collect())
    }
}

/// Sets the index entry of each path of `entries` in `repo` to its file, or takes it out for none, leaving the checkout's files as they are.
fn stage<'e>(
    repo: &Repo<'_>,
    entries: impl IntoIterator<Item = (&'e RepoPath, Option<&'e TreeFile>)>,
) -> Result<(), GitError> {
    for (path, file) in entries {
        match file {
            Some(file) => {
                let entry = format!("{},{},{}", file.mode.git(), file.blob, path.as_str());
                repo.run(&["update-index", "--add", "--cacheinfo", &entry])?;
            }
            None => {
                repo.run(&["update-index", "--force-remove", "--", path.as_str()])?;
            }
        }
    }
    Ok(())
}
