//! A branch moved onto a commit in the checkout that has it: the checks
//! that refuse a land over a person's edits, git's two-way checkout of the
//! tracked files, the files git does not track moved beside it and the
//! exclude lines that hide them, then one ref transaction with the refs the
//! caller moves. A land that does not end with its refs moved brings the
//! checkout back by the same rule it moved it, and a person's edits stay
//! through every step.

use std::collections::{BTreeMap, BTreeSet};

use crate::checkout::{CheckoutIo, ExcludeFile};
use crate::objects::{file_at, head, move_refs};
use crate::store::{Repo, facts, gix_id};
use crate::trees::{diff, write_tree};
use crate::walk::Walk;
use crate::{
    Cause, Diff, FileMove, GitError, GitWriter, Land, Landing, PathRule, RefMove, RefMoveEnd,
    RefName, Refusal, Refuser, TreeFile, Unmoved,
};
use fair_base::{CommitId, NamedPath, RepoPath, TreeId};

/// What a land wrote to the checkout before its refs moved, which its
/// restore takes back: how far git got with the tracked files, each file git
/// does not track it wrote, and each line it added to the local exclude file.
#[derive(Default)]
struct LandWrites {
    tracked: Tracked,
    files: Vec<FileMove>,
    lines: Vec<String>,
}

/// How far git's two-way checkout got.
#[derive(Default)]
enum Tracked {
    /// It did not run.
    #[default]
    Unmoved,
    /// It failed, so it may have written some files and left the index as it was: what the checkout held of each file it could write.
    Cut(BTreeMap<RepoPath, Option<TreeFile>>),
    /// It moved every file, over those a person had brought.
    Moved(Vec<Brought>),
}

/// What a checkout holds before git's two-way checkout runs.
struct Before {
    /// Each path a person brought to what the checkout leaves there.
    brought: Vec<Brought>,
    /// Each file a person deleted without staging where the checkout would write it back.
    gone: Vec<RepoPath>,
    /// The checkout's file at each path whose index entry the checkout may move.
    files: BTreeMap<RepoPath, Option<TreeFile>>,
}

/// The files a two-way checkout that did not end left otherwise than they were.
#[derive(Default)]
struct HalfMoved {
    /// Each file that holds what git was writing, or that git took away, with what goes back there.
    back: Vec<(RepoPath, Option<TreeFile>)>,
    /// Each file that holds neither, which git was writing when it ended or a person wrote.
    unknown: Vec<RepoPath>,
}

/// A path of a two-way checkout that a person brought to what the checkout leaves there, in the index or, over the index entry of the tree it moves from, in the checkout, a file gone where it removes one among them. That is no edit, so it is staged as the checkout leaves it first, and git touches no file there.
struct Brought {
    path: RepoPath,
    /// The file of the tree the checkout moves from.
    was: Option<TreeFile>,
    /// The index entry it had, none for a file the index did not hold.
    had: Option<TreeFile>,
    /// What the checkout leaves there.
    now: Option<TreeFile>,
}

impl GitWriter {
    /// Makes `land` when HEAD is on its branch at its `onto`. It is refused when a file the index does not hold sits where the change writes, but for one that holds what the change writes already, or a person edited a file of `land.files`, as [`FileMove`] says. So it is when the index holds a file of neither commit under a path the change writes or where it needs a folder, or a person deleted a file the change writes. Else git's two-way checkout moves the tracked files and refuses over a person's edit; a file that is the change's already, in the index or over an index entry that holds `onto`'s or none where `onto` has no file, is no edit. The files git does not track move, the local exclude file gains the lines of `land.exclude` it lacks, and the branch moves only while it holds `onto`, in one ref transaction with `land.with`. A file of `land.files` a person edits while the land runs stays as they left it. When any of that fails, or the transaction does not move, the checkout goes back by [`GitWriter::undo_land`]'s rule, so it holds `onto`'s files with the person's own edits, a file they had brought to the change's content among them, staged as they had it, and the exclude file loses the lines the land added; when git refuses that, or git ended part way and left a file that holds neither what it did nor what the land writes, the land is unrestored, and the lines stay with the files they hide.
    ///
    /// # Errors
    /// When git or a file fails other than by refusing, a run past the caller's bound among it, once the checkout is back, the files a git that failed part way had written among it. An error that names the branch as a ref that moved and did not go back leaves the change's files beside it. An error from bringing the checkout back leaves the land begun, for [`GitWriter::undo_land`] to settle.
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
        if let Some(refusal) = self.in_the_way(&repo, &mut checkout, &tracked)? {
            return Ok(Landing::Refused(refusal));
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
            // The files belong beside the branch, so they stay where it stays.
            Err(Unmoved::Failed(failed)) if failed.left_moved(&RefName::branch(land.branch)) => {
                Err(failed)
            }
            Err(why) => self.restore(&repo, &to, land, &tracked, &written, why),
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
        // Two trees with the same files may still link a submodule at other commits, which the index holds.
        if from != to {
            let before = (self.before(repo, from, tracked)).map_err(Unmoved::Failed)?;
            if !before.gone.is_empty() {
                return Ok(Some(Refusal {
                    paths: before.gone,
                    by: Refuser::Edited,
                }));
            }
            match self.two_way(repo, [from, to], tracked, &before.brought) {
                Ok(None) => written.tracked = Tracked::Moved(before.brought),
                Ok(Some(refusal)) => return Ok(Some(refusal)),
                Err(failed) => {
                    written.tracked = Tracked::Cut(before.files);
                    return Err(Unmoved::Failed(failed));
                }
            }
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
    /// files, which differ by `changes`, from the tree `to`, and the files git
    /// does not track and the exclude lines it `written`, and gives how the
    /// land ended for `why`.
    fn restore(
        &self,
        repo: &Repo<'_>,
        to: &TreeId,
        land: &Land<'_>,
        changes: &Diff,
        written: &LandWrites,
        why: Unmoved,
    ) -> Result<Landing, GitError> {
        let refusal = match &written.tracked {
            Tracked::Unmoved => None,
            Tracked::Cut(before) => {
                let half = self.half_moved(repo, before, changes)?;
                if half.unknown.is_empty() {
                    self.put_back(repo, &half)?;
                    None
                } else {
                    Some(Refusal {
                        paths: half.unknown,
                        by: Refuser::Edited,
                    })
                }
            }
            Tracked::Moved(brought) => {
                // A path the person had brought to the land's content is theirs again, as an edit over `onto`, so the undo leaves it, and its index entry goes back after.
                stage(repo, brought.iter().map(|each| (&each.path, &each.was)))?;
                let refusal = self.undo_tracked(repo, to, &facts(repo, land.onto)?.tree)?;
                let staged = brought.iter().filter(|each| each.had != each.was);
                stage(repo, staged.map(|each| (&each.path, &each.had)))?;
                refusal
            }
        };
        if let Some(refusal) = refusal {
            return Ok(Landing::Unrestored(refusal));
        }
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        for file in &written.files {
            self.moved(&mut checkout, &file.undone())?;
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

    /// Brings the checkout from a land of the tree `change` with `files` back to `onto`, by the rule the land moved them: git's two-way checkout of the tracked files and index, keeping a person's own edits, then each file of `files` that holds what the land wrote goes back to what it was; HEAD is not moved. When git refuses over a person's edits, or a file the index does not hold sits where a file goes back, those files stay and the refusal names them. A git that was killed in the land's checkout leaves files written over an index that never moved, so each file there that holds the land's content, or is gone, goes back too, and beside one of those a file that holds anything else is refused, since git may have written half of it. A restart cannot tell which files the land wrote, so a file of `files`, or a file of the two-way checkout, a person had already brought to the land's content goes back too, one the index did not hold removed, and the exclude lines the land added stay.
    ///
    /// # Errors
    /// When git fails other than by refusing, a run past the caller's bound among it.
    pub fn undo_land(
        &self,
        change: &TreeId,
        onto: &CommitId,
        files: &[FileMove],
    ) -> Result<Option<Refusal>, GitError> {
        let repo = self.local();
        let back = facts(&repo, onto)?.tree;
        let changes = diff(&repo, &back, change)?;
        let mut before = BTreeMap::new();
        let checkout = CheckoutIo::of(&self.root, &repo)?;
        for path in changes.keys() {
            let had = file_at(&repo, &back, path)?;
            if checkout.staged(path) == had {
                before.insert(path.clone(), had);
            }
        }
        drop(checkout);
        let half = self.half_moved(&repo, &before, &changes)?;
        if !half.back.is_empty() && !half.unknown.is_empty() {
            return Ok(Some(Refusal {
                paths: half.unknown,
                by: Refuser::Edited,
            }));
        }
        // These go first, since git's checkout refuses over a file it added itself before it was killed.
        self.put_back(&repo, &half)?;
        if let Some(refusal) = self.undo_tracked(&repo, change, &back)? {
            return Ok(Some(refusal));
        }
        let mut checkout = CheckoutIo::of(&self.root, &repo)?;
        for file in files {
            self.moved(&mut checkout, &file.undone())?;
        }
        Ok(None)
    }

    /// Brings the tracked files and the index from the tree `change` back to the tree `back`, or gives why nothing moved.
    fn undo_tracked(
        &self,
        repo: &Repo<'_>,
        change: &TreeId,
        back: &TreeId,
    ) -> Result<Option<Refusal>, GitError> {
        if change == back {
            return Ok(None);
        }
        let changes = diff(repo, change, back)?;
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        if let Some(refusal) = self.in_the_way(repo, &mut checkout, &changes)? {
            return Ok(Some(refusal));
        }
        drop(checkout);
        let before = self.before(repo, change, &changes)?;
        self.two_way(repo, [change, back], &changes, &before.brought)
    }

    /// The files of a two-way checkout that wrote `changes` and did not end which hold otherwise than `before` says they did.
    fn half_moved(
        &self,
        repo: &gix::Repository,
        before: &BTreeMap<RepoPath, Option<TreeFile>>,
        changes: &Diff,
    ) -> Result<HalfMoved, GitError> {
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        let mut half = HalfMoved::default();
        for (path, was) in before {
            let now = checkout.file(path)?;
            if now == *was {
                continue;
            }
            if now.is_none() || changes.get(path) == Some(&now) {
                half.back.push((path.clone(), was.clone()));
            } else {
                half.unknown.push(path.clone());
            }
        }
        Ok(half)
    }

    /// Puts each file of `half` back, those that go first, since one may sit where another needs a folder.
    fn put_back(&self, repo: &gix::Repository, half: &HalfMoved) -> Result<(), GitError> {
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        let (gone, written): (Vec<_>, Vec<_>) =
            half.back.iter().partition(|(_, was)| was.is_none());
        for (path, was) in gone.into_iter().chain(written) {
            self.write(&mut checkout, path, was.as_ref())?;
        }
        Ok(())
    }

    /// Git's two-way checkout from the tree `from` to the tree `to`, whose
    /// files differ by `changes`. Each file of `brought` is no edit, as
    /// [`Brought`] says, and is staged as `to`'s first, and git reads `from`
    /// as if it held `to`'s file there too, since it refuses over a file that
    /// it is to take away and the index does not hold. A refusal names the
    /// paths among them a person changed, every entry staged put back. A
    /// failure that names no such path is git's failure, which can leave some
    /// files written and the index as it was.
    fn two_way(
        &self,
        repo: &Repo<'_>,
        [from, to]: [&TreeId; 2],
        changes: &Diff,
        brought: &[Brought],
    ) -> Result<Option<Refusal>, GitError> {
        let there = (brought.iter())
            .map(|each| (each.path.clone(), each.now.clone()))
            .collect();
        let read = write_tree(repo, Some(&gix_id(from)), &there)?;
        let unstaged = || brought.iter().filter(|each| each.had != each.now);
        stage(repo, unstaged().map(|each| (&each.path, &each.now)))?;
        // A path with no stat data reads as an edit to the checkout.
        let _ = repo.run(&["update-index", "-q", "--refresh"]);
        let (from_hex, to_hex) = (read.to_string(), to.to_string());
        let Err(failed) = repo.run(&["read-tree", "-m", "-u", &from_hex, &to_hex]) else {
            return Ok(None);
        };
        let unstaged = stage(repo, unstaged().map(|each| (&each.path, &each.had)));
        // Only git's own exit can be a refusal; a run killed at its bound is late.
        let GitError(Cause::Ran { end, .. }) = &failed else {
            return Err(failed);
        };
        if !end.by().exited() {
            return Err(failed);
        }
        unstaged?;
        let paths = self.changed_by_person(repo, from, changes)?;
        if paths.is_empty() {
            return Err(failed);
        }
        Ok(Some(Refusal {
            paths,
            by: Refuser::Checkout(end.printed().clone()),
        }))
    }

    /// What the checkout holds of the files of `changes`, which git is to move from the tree `was`.
    fn before(
        &self,
        repo: &gix::Repository,
        was: &TreeId,
        changes: &Diff,
    ) -> Result<Before, GitError> {
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        let mut before = Before {
            brought: Vec::new(),
            gone: Vec::new(),
            files: BTreeMap::new(),
        };
        for (path, now) in changes {
            let was = file_at(repo, was, path)?;
            let had = checkout.staged(path);
            let moves = had == was;
            if !moves && had != *now {
                continue;
            }
            let held = checkout.file(path)?;
            if held == *now || !moves {
                before.brought.push(Brought {
                    path: path.clone(),
                    was,
                    had,
                    now: now.clone(),
                });
            } else if moves && had.is_some() && held.is_none() && !checkout.is_skipped(path) {
                before.gone.push(path.clone());
            }
            if moves {
                before.files.insert(path.clone(), held);
            }
        }
        Ok(before)
    }

    /// The paths of `changes` git's two-way checkout from the tree `was` refuses over: one staged as neither tree has it, and one staged as `was` has it whose file is there and holds what neither tree does.
    fn changed_by_person(
        &self,
        repo: &gix::Repository,
        was: &TreeId,
        changes: &Diff,
    ) -> Result<Vec<RepoPath>, GitError> {
        let mut checkout = CheckoutIo::of(&self.root, repo)?;
        let mut paths = Vec::new();
        for (path, to) in changes {
            let staged = checkout.staged(path);
            if staged == *to {
                continue;
            }
            let was = file_at(repo, was, path)?;
            let now = checkout.file(path)?;
            if staged != was || !(now.is_none() || now == was || now == *to) {
                paths.push(path.clone());
            }
        }
        Ok(paths)
    }

    /// The refusal over the files that writing `changes` would replace: one
    /// the index holds beside them, as [`staged_in_the_way`] says, or one it
    /// does not hold, at a written path unless it holds what is written,
    /// under a folder there, or where a written path needs a folder. Git's
    /// two-way checkout overwrites such a file when an ignore rule names it,
    /// so it is refused here first.
    fn in_the_way(
        &self,
        repo: &gix::Repository,
        checkout: &mut CheckoutIo<'_>,
        changes: &Diff,
    ) -> Result<Option<Refusal>, GitError> {
        let staged = staged_in_the_way(checkout, changes);
        if !staged.is_empty() {
            return Ok(Some(Refusal {
                paths: staged,
                by: Refuser::Edited,
            }));
        }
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
        let mut paths = Vec::new();
        for file in outside {
            // A file in the way lies at a written path or under it, or at a folder a written path needs.
            let named = (written.iter()).any(|path| {
                NamedPath::from((*path).clone()).covers(&file)
                    || NamedPath::from(file.clone()).covers(path)
            });
            let holds = |now: &Option<TreeFile>| now.is_some() && changes.get(&file) == Some(now);
            if named && !holds(&checkout.file(&file)?) {
                paths.push(file);
            }
        }
        Ok((!paths.is_empty()).then_some(Refusal {
            paths,
            by: Refuser::InTheWay,
        }))
    }
}

/// The files the index holds that neither tree of `changes` does, under a path the change writes or where a written path needs a folder. Git takes such a file away with the folder or for it, and says nothing.
pub(crate) fn staged_in_the_way(checkout: &CheckoutIo<'_>, changes: &Diff) -> Vec<RepoPath> {
    let mut written: BTreeSet<NamedPath> = BTreeSet::new();
    let mut folders: BTreeSet<NamedPath> = BTreeSet::new();
    for (path, _) in changes.iter().filter(|(_, file)| file.is_some()) {
        written.insert(NamedPath::from(path.clone()));
        folders.extend(path.above());
    }
    if written.is_empty() {
        return Vec::new();
    }
    (checkout.staged_files())
        .filter(|path| !changes.contains_key(path))
        .filter(|path| {
            folders.contains(&NamedPath::from(path.clone()))
                || path.above().any(|above| written.contains(&above))
        })
        .collect()
}

/// Sets the index entry of each path of `entries` in `repo` to its file, or takes it out for none, leaving the checkout's files as they are.
fn stage<'e>(
    repo: &Repo<'_>,
    entries: impl IntoIterator<Item = (&'e RepoPath, &'e Option<TreeFile>)>,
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
